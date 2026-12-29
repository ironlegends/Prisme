// Uses only a preinstalled Playwright/Chrome and a disposable TLS origin.
import assert from 'node:assert/strict';
import {createHash,X509Certificate} from 'node:crypto';
import {writeFile} from 'node:fs/promises';
import {request as httpRequest} from 'node:http';
import {request as tlsRequest} from 'node:https';
import {setTimeout as delay} from 'node:timers/promises';
import {pathToFileURL} from 'node:url';
import test from 'node:test';
import {runOwner} from './mobile-readonly-owner.mjs';
import {openUiLab} from './mobile-ui-loopback.mjs';
import {roundTrip,testTls} from './mobile-token-http-fixture.mjs';

const {PRISME_MOBILE_LAB_TLS_DIR:tls,PRISME_MOBILE_NATIVE_LAB_EXE:executable,
  PRISME_MOBILE_LAB_PLAYWRIGHT:playwright,PRISME_MOBILE_LAB_CHROME:chrome,
  PRISME_MOBILE_BROWSER_EXPIRY:expiry,PRISME_MOBILE_UI_EVIDENCE:evidence}=process.env;
const base='/api/mobile/token-lab/v1/';

test('mobile keyboard flow uses Rust pairing before simulated effects', {
  skip:!(tls&&executable&&playwright&&chrome), timeout:155000,
}, async t=>{
  const {cert,key}=await testTls(tls);
  const {chromium}=await import(pathToFileURL(playwright).href);
  const spki=createHash('sha256').update(new X509Certificate(cert).publicKey.export({type:'spki',format:'der'})).digest('base64');
  let tick=0, atClock;
  const lab=await openUiLab({cert,key,executable,now:()=>{
    const step=atClock;atClock=undefined;step?.();return tick;
  }});
  const authority=new URL(lab.origin);
  const postFixture=(token,patch,{host=authority.host,origin=lab.origin,path=base+'preview'}={})=>{
    const body=JSON.stringify(patch);
    return roundTrip(tlsRequest,{host:'127.0.0.1',port:authority.port,servername:authority.hostname,
      ca:cert,agent:false,method:'POST',path,headers:{Host:host,Origin:origin,
        Authorization:'Bearer '+token,'Content-Type':'application/json','Content-Length':Buffer.byteLength(body)}},body);
  };
  let browser;
  t.after(async()=>{try{await browser?.close();}finally{assert.ok(await lab.close());}});
  const expired=expiry==='1'?await lab.issue():null;
  if(expiry==='1'){assert.ok(typeof expired==='string'&&expired.length===64);await delay(120250);}
  browser=await chromium.launch({executablePath:chrome,headless:true,args:[
    '--host-resolver-rules=MAP prisme.wire-test.ts.net 127.0.0.1, MAP * ~NOTFOUND',
    '--ignore-certificate-errors-spki-list='+spki,'--disable-background-networking','--no-proxy-server',
  ]});
  const ctx=await browser.newContext({viewport:{width:390,height:844},deviceScaleFactor:1,
    isMobile:true,hasTouch:true,serviceWorkers:'block'});
  let external=0,errors=0,assetErrors=0,fixtures=0;
  await ctx.route('**/*',r=>{
    if(/\/pairing(?:-fixture)?\.mjs$/.test(r.request().url()))fixtures++;
    if(new URL(r.request().url()).origin===lab.origin)return r.continue();
    external++;return r.abort();
  });
  const page=await ctx.newPage();
  page.setDefaultTimeout(5000);
  page.on('pageerror',()=>errors++);
  page.on('console',event=>{if(event.type()==='error'&&!/Failed to load resource.*\b401\b/i.test(event.text())) errors++;});
  page.on('response',res=>{if(!new URL(res.url()).pathname.startsWith(base)&&res.status()!==200)assetErrors++;});
  const landing=await page.goto(lab.origin);
  assert.equal(landing?.status(),200,'Local HTTPS must serve the actual mobile UI');
  assert.equal(await page.title(),'Prisme · Lighting lab');
  await page.locator('main').waitFor({state:'visible'});
  assert.ok(await page.locator('#brightness').isDisabled());
  async function unauthenticated(body){return page.evaluate(async ({path,body})=>(await fetch(path,{
    method:'POST',credentials:'omit',mode:'same-origin',redirect:'error',referrer:'',referrerPolicy:'same-origin',
    headers:{'Content-Type':'application/json'},body:JSON.stringify(body),
  })).status,{path:base+'preview',body});}
  for(const body of [{scene:6},{brightness:45},{paused:true}])assert.equal(await unauthenticated(body),401);
  const phase=(name,view=page)=>view.waitForFunction(v=>document.querySelector('#pair-result').dataset.phase===v,name);
  const enter=async(view,value)=>{
    const field=view.getByLabel('Test invitation');
    await field.waitFor({state:'visible'});
    await field.fill(value);await field.press('Enter');
  };
  const press=async(view,url,control,key,expected,message)=>{
    const response=view.waitForResponse(res=>res.url()===url);
    await control.press(key);
    const reply=await response;
    assert.equal(reply.status(),expected,message);
    return reply;
  };
  const check=(view,origin,action,expected)=>press(view,origin+base+action,view.locator('#lab-check'),'Enter',expected);
  const change=(control,key,expected=200,message)=>press(page,lab.origin+base+'preview',control,key,expected,message);
  const displayedCode=async(view)=>{
    const code=/\b\d{6}\b/.exec(await view.locator('#pair-code').textContent())?.[0];
    assert.ok(code,'The phone must display the comparison code');
    return code;
  };
  async function pair(first=false) {
    await page.locator('#status').press('Enter');
    await page.locator('#pair-open').press('Enter');
    if(first&&expired){await enter(page,expired);await phase('invalid');}
    const invite=await lab.issue();
    assert.ok(typeof invite==='string');
    await enter(page,invite);
    await phase('pending');
    const code=await displayedCode(page);
    if(first) {
      const wrong=(code[0]==='0'?'1':'0')+code.slice(1);
      assert.equal(await lab.approve(wrong),false);
      await check(page,lab.origin,'confirm',202);
      await page.waitForFunction(()=>!document.getElementById('lab-check').disabled);
      await phase('pending');
    }
    assert.ok(await lab.approve(code));
    const response=await check(page,lab.origin,'confirm',200);
    await phase('paired');
    await page.locator('#done').press('Enter');
    return response;
  }
  const token=await (await pair(true)).headerValue('prisme-token');
  assert.ok(typeof token==='string'&&/^[a-f0-9]{64}$/.test(token));
  assert.equal(await page.locator('#status').innerText(),'Simulated');
  assert.equal(lab.sessions(),1);
  const before=lab.counts();
  for(const [target,status] of [
    [{origin:'https://other.wire-test.ts.net'},403],
    [{host:authority.hostname},403],
    [{path:base+'not-allowed'},404],
  ]) assert.equal((await postFixture(token,{brightness:15},target)).status,status);
  assert.deepEqual(lab.counts(),before,'Invalid origin or destination never reaches Rust auth');
  const outOfRange=[{scene:999},{brightness:-1},{brightness:101},{brightness:0.5},
    {paused:'yes'},{scene:6,paused:true},{unknown:true}];
  for(const value of outOfRange) assert.equal((await postFixture(token,value)).status,400);
  assert.deepEqual(lab.counts(),{authChecks:before.authChecks+outOfRange.length,applied:0});
  // A lost command reply gives no licence to retry. Require an explicit status read.
  await page.route('**/v1/preview',r=>r.fulfill({body:'invalid'}),{times:1});
  await page.locator('#next').press('Enter');
  await phase('uncertain');
  assert.ok(await page.locator('#next').isDisabled());
  await page.locator('#lab-start').press('Enter');
  await page.locator('#lab-check').press('Enter');
  await phase('paired');
  await page.locator('#done').press('Enter');
  assert.equal(lab.counts().applied,0);
  await change(page.getByRole('button',{name:'Neon',exact:true}),'Enter');
  await page.waitForFunction(()=>document.querySelector('#current').textContent==='Neon');
  await change(page.locator('#brightness'),'End');
  await page.waitForFunction(()=>document.querySelector('#level').textContent==='100%');
  atClock=()=>{tick=299999;};
  await change(page.locator('#pause'),'Enter');
  await page.waitForFunction(()=>document.querySelector('#pause').getAttribute('aria-label')==='Play preview');
  assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
  const photo=await page.screenshot();
  if(evidence)await writeFile(evidence,photo,{flag:'wx'});
  await page.setViewportSize({width:820,height:720});
  assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
  const beforeRevoke=lab.counts();
  let revocation;
  atClock=()=>{revocation=lab.revoke();}; // The Rust check has replied, before the sample commit.
  await change(page.locator('#pause'),'Enter',401,'Revocation at the commit boundary must refuse the action');
  assert.ok(revocation);await revocation;
  await phase('unpaired');
  assert.ok(await page.locator('#brightness').isDisabled());
  assert.equal(await unauthenticated({scene:9}),401);
  assert.deepEqual(lab.counts(),{authChecks:beforeRevoke.authChecks+2,applied:3});
  const beforeReload=lab.counts();
  let implicit=0;
  const countApi=request=>{if(request.url().startsWith(lab.origin+base))implicit++;};
  page.on('request',countApi);
  await page.goto('about:blank');
  await page.goBack();
  await page.locator('main').waitFor({state:'visible'});
  assert.ok(await page.locator('#brightness').isDisabled());
  assert.ok(await page.evaluate(()=>!localStorage.length&&!sessionStorage.length&&!location.hash));
  assert.equal((await ctx.cookies()).length,0);
  page.off('request',countApi);
  assert.equal(implicit,0,'Returning to the page must not send an implicit session request');
  assert.deepEqual(lab.counts(),beforeReload);
  const afterReload=await (await pair()).headerValue('prisme-token');
  assert.ok(typeof afterReload==='string'&&afterReload!==token);
  atClock=()=>{tick=300000;}; // At or after the deadline, even though Rust approved.
  await change(page.locator('#brightness'),'End',401,'Expiry at the commit boundary must refuse the action');
  assert.equal(tick,300000);
  await phase('unpaired');
  assert.deepEqual(lab.counts(),{authChecks:beforeReload.authChecks+1,applied:3});
  assert.ok(await page.locator('#brightness').isDisabled());
  assert.equal(external+fixtures,0);
  assert.equal(errors,0);
  assert.equal(assetErrors,0);
  assert.ok(await lab.close());
  await assert.rejects(page.reload({timeout:3000}),/ERR_CONNECTION_REFUSED/);
  let readOnly=await openUiLab({cert,key,executable,readOnly:true});
  t.after(async()=>assert.ok(await readOnly.close()));
  const view=await browser.newPage({viewport:{width:1280,height:800},serviceWorkers:'block'});
  view.setDefaultTimeout(5000);
  await view.clock.install();
  await view.route('**/*',r=>{
    if(new URL(r.request().url()).origin===readOnly.origin)return r.continue();
    external++;return r.abort();
  });
  view.on('pageerror',()=>errors++);
  await view.goto(readOnly.origin);
  await view.getByText('Read-only pilot · Sample lighting', {exact:true}).waitFor({state:'visible'});
  assert.ok(!(await view.locator('main').isVisible()),'Unauthenticated landing must not reveal the sample');
  assert.ok(await view.locator('main').evaluate(el=>el.hidden),'The unauthenticated sample is hidden even without CSS');
  await view.locator('#status').press('Enter');
  await view.locator('#pair-open').press('Enter');
  let posts=0;
  const count=request=>{if(request.method()==='POST')posts++;};
  const read=(action,expected)=>check(view,readOnly.origin,action,expected);
  let ownerText='', step=0;
  assert.ok(await runOwner(readOnly,{draw:text=>{ownerText=text;},ask:async(_prompt,limit)=>{
    if(++step===1)return '';
    if(step===2){
      const groups=ownerText.match(/\b[a-f0-9]{8}\b/g);
      assert.ok(groups?.length===8);
      await enter(view,groups.join(' '));
      assert.equal(readOnly.sessions(),0);
      await phase('pending',view);
      await read('confirm',202);
      await view.waitForFunction(()=>!document.getElementById('lab-check').disabled);
      return '';
    }
    if(step===3){
      assert.ok(!/\b[a-f0-9]{8}\b/.test(ownerText));
      return displayedCode(view);
    }
    if(step===5){
      assert.equal(limit,20000);
      assert.equal(readOnly.sessions(),0);
      await view.locator('#status').press('Enter');
      await read('status',401);
      await phase('unpaired',view);
      assert.ok(await view.locator('#connection').getByText('Read refused (401)',{exact:false}).isVisible());
      assert.ok(await view.locator('main').evaluate(el=>el.hidden));
      return '';
    }
    assert.equal(step,4);
    await read('confirm',200);
    await phase('paired',view);
    assert.equal(readOnly.sessions(),1);
    await read('status',200);
    await view.locator('#done').press('Enter');
    assert.equal(await view.locator('#status').innerText(),'Read-only');
    assert.match(await view.locator('#lab-clock').innerText(),/1:[0-3]\d/);
    assert.ok(await view.getByText('Hardware discovery off · Cooling unavailable',{exact:true}).isVisible());
    assert.ok(await view.getByText('Northern lights',{exact:true}).first().isVisible());
    await view.locator('link[rel="stylesheet"]').evaluate(el=>{el.disabled=true;});
    for(const selector of ['#back','#next','#pause','#brightness','#presets','#effects','#catalogue'])
      assert.ok(!(await view.locator(selector).isVisible()),'Read-only view must not show '+selector+' without CSS');
    await view.locator('link[rel="stylesheet"]').evaluate(el=>{el.disabled=false;});
    assert.ok(await view.getByText('65%',{exact:true}).isVisible());
    const image=()=>view.locator('#light').evaluate(el=>el.toDataURL());
    const still=await image();await view.clock.fastForward(500);
    assert.equal(await image(),still,'Reading a sample must not run the preview animation');
    await view.setViewportSize({width:320,height:568});
    const fits=()=>view.evaluate(()=>document.documentElement.scrollWidth<=innerWidth);
    assert.ok(await fits());
    await view.setViewportSize({width:390,height:844});
    view.on('request',count);
    await view.locator('#lab-practice').press('Enter');
    assert.ok(await view.getByText('Local simulation · No commands sent',{exact:true}).isVisible());
    await view.locator('#search').fill('missing');
    assert.ok(await view.locator('#empty').isVisible());
    await view.locator('#reset').press('Enter');
    await view.locator('#back').press('Enter');
    assert.equal(await view.locator('#current').textContent(),'Orbit');
    await view.locator('#next').press('Enter');
    await view.locator('#search').fill('embers');
    await view.getByRole('button',{name:'Embers',exact:true}).press('Enter');
    assert.equal(await view.locator('#effects button:visible').count(),1);
    await view.locator('#search').fill('');
    await view.getByRole('button',{name:'Focus',exact:true}).press('Enter');
    await view.locator('#brightness').press('End');
    await view.locator('#pause').press('Enter');
    assert.equal(await view.locator('#current').textContent(),'Tide');
    assert.ok(await fits());
    await view.setViewportSize({width:844,height:390});
    assert.ok(await fits());
    assert.equal(await view.locator('#level').textContent(),'100%');
    assert.equal(await view.locator('#pause').getAttribute('aria-label'),'Play preview');
    await view.locator('#lab-practice').press('Enter');
    assert.equal(await view.locator('#current').textContent(),'Northern lights');
    assert.equal(await view.locator('#level').textContent(),'65%');
    assert.ok(!(await view.locator('#brightness').isVisible()));
    view.off('request',count);
    assert.equal(posts,0);
    assert.ok(await view.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
    return 'r';
  }}));
  await assert.rejects(view.reload({timeout:3000}),/ERR_CONNECTION_REFUSED/);
  // Separate offline lifecycle fixture, not another invitation in the owner's pilot.
  readOnly=await openUiLab({cert,key,executable,readOnly:true});
  await view.goto(readOnly.origin);
  await view.getByText('Read-only pilot · Sample lighting',{exact:true}).waitFor({state:'visible'});
  await view.locator('#status').press('Enter');
  await view.locator('#pair-open').press('Enter');
  await enter(view,await readOnly.issue());
  await phase('pending',view);
  await view.locator('#lab-cancel').press('Enter');
  await phase('cancelled',view);
  assert.ok(!(await view.locator('#pair-code').isVisible())&&!(await view.locator('main').isVisible()));
  await readOnly.revoke();
  await enter(view,await readOnly.issue());
  await phase('pending',view);
  await view.clock.fastForward(120000);
  await phase('stale',view);
  assert.equal(await view.locator('#pair-code').textContent(),'');
  await readOnly.revoke();
  const pairLifecycle=async()=>{
    if(!(await view.locator('#connection').isVisible()))await view.locator('#status').press('Enter');
    await enter(view,await readOnly.issue());
    await phase('pending',view);
    assert.ok(await readOnly.approve(await displayedCode(view)));
    await read('confirm',200);
    await phase('paired',view);
    await view.locator('#done').press('Enter');
  };
  const checkStale=async(expected='stale')=>{
    await phase(expected,view);
    assert.ok(await view.locator('main').evaluate(el=>el.hidden));
    assert.ok(!(await view.locator('#lab-practice').isVisible()));
    assert.equal(await readOnly.issue(),null,'A stale view clears while the native session is still valid');
    view.off('request',count);
    assert.equal(posts,0);
  };
  await pairLifecycle();
  for(const event of ['pageshow','visibilitychange','offline']){
    view.on('request',count);
    await view.evaluate(name=>{
      if(name==='pageshow')window.dispatchEvent(new PageTransitionEvent(name,{persisted:true}));
      else (name==='offline'?window:document).dispatchEvent(new Event(name));
    },event);
    await checkStale(event==='offline'?'offline':'stale');
    await readOnly.revoke();
    await pairLifecycle();
  }
  // A stalled reply and a late success cannot revive the discarded session.
  const {promise:ready,resolve:received}=Promise.withResolvers();
  const {promise:held,resolve:resume}=Promise.withResolvers();
  await view.route('**/v1/status',async route=>{
    received();await held;
    await route.fulfill({json:{version:1,state:'paired',source:'mock',readForMs:90000,
      status:{scene:1,brightness:65,paused:false}}}).catch(()=>{});
  },{times:1});
  await view.locator('#status').press('Enter');
  await view.locator('#lab-check').press('Enter');
  await view.waitForFunction(()=>document.getElementById('lab-check').disabled);
  await ready;await view.clock.fastForward(8100);
  await phase('unavailable',view);
  assert.ok(await view.locator('main').isHidden());
  assert.ok(await view.locator('#lab-check').isHidden());
  resume();
  await readOnly.revoke();
  await pairLifecycle();
  await view.clock.fastForward(45000);
  await view.locator('#status').press('Enter');
  await read('status',200);
  await phase('paired',view);
  await view.locator('#done').press('Enter');
  await view.locator('#lab-practice').press('Enter');
  view.on('request',count);
  await view.clock.fastForward(45000);
  await checkStale();
  assert.equal(external,0);
  assert.equal(errors,0);
  await view.close();
  assert.ok(await readOnly.close());
  t.diagnostic('Rust auth + simulated controls: invitation expiry='+(expired?'real TTL':'not waited')+
    ', 3 invalid origin/destinations, 7 invalid patches, revoke and deadline at commit refused, 3 changes only, 390/820px, no external requests; screenshot sha256='+createHash('sha256').update(photo).digest('hex'));
  t.diagnostic('320/390/844/1280px: stalled read and offline reset, explicit recovery only; owner revocation gives HTTP 401 while open, explicit stop refuses connection; separate lifecycle fixture clears a server-valid view, local practice zero POST');
});

test('read-only handoff rejects writes and implicit caller identity', {skip:!(tls&&executable),timeout:8000},async t=>{
  const origin='https://mobile.fixture.ts.net:10443', host=new URL(origin).host;
  let tick=0;
  for(const wrong of [origin+'\n',origin.replace(':10443',':10000')])
    await assert.rejects(openUiLab({executable,readOnlyOrigin:wrong}),/exact approved/);
  const lab=await openUiLab({executable,readOnlyOrigin:origin,now:()=>tick});
  t.after(async()=>assert.ok(await lab.close()));
  assert.equal(lab.origin,origin);
  assert.ok(lab.port>0&&lab.port!==10443);
  const post=(action,proof,body='{}',extra={})=>roundTrip(httpRequest,{host:'127.0.0.1',port:lab.port,agent:false,
    method:'POST',path:base+action,headers:{Host:host,Origin:origin,'Content-Type':'application/json',
      'Content-Length':Buffer.byteLength(body),...(proof?{Authorization:'Bearer '+proof}:{}),...extra}},body);
  const metadata={'Tailscale-User-Login':'fixture@example.invalid','X-Forwarded-Proto':'https'};
  assert.equal((await post('status',null,'{}',metadata)).status,401);
  assert.equal((await post('status',null,'{}',{Host:'localhost'})).status,403);
  assert.equal((await post('status',null,'{}',{Origin:'null'})).status,403);
  const pending=await post('claim',null,JSON.stringify({invite:await lab.issue()}),metadata);
  assert.equal(pending.status,202);
  assert.ok(await lab.approve(pending.body.code));
  const pair=await post('confirm',pending.headers['prisme-token'],'{}',metadata);
  assert.equal(pair.status,200);
  const proof=pair.headers['prisme-token'];
  assert.ok(typeof proof==='string');
  assert.equal((await post('preview',proof,'{"brightness":100}',metadata)).status,404);
  assert.equal((await post('cooling',proof,'{}',metadata)).status,404);
  assert.equal((await post('effects',proof,'{"page":0}',metadata)).status,404);
  assert.equal((await post('status',proof,'{}',{Cookie:'fixture=ignored'})).status,403);
  tick=89999;
  const sample=await post('status',proof,'{}',metadata);
  assert.equal(sample.status,200);
  assert.equal(sample.body.readForMs,1);
  assert.deepEqual(sample.body.status,{scene:1,brightness:65,paused:false});
  assert.equal(sample.headers['cache-control'],'no-store');
  assert.ok(!('set-cookie' in sample.headers)&&!('prisme-token' in sample.headers));
  assert.equal(lab.sessions(),1);
  tick=90000;
  assert.equal(lab.sessions(),0);
  assert.equal((await post('status',proof,'{}',metadata)).status,401);
  assert.deepEqual(lab.counts(),{authChecks:0,applied:0});
  assert.ok(await lab.close());
  await assert.rejects(post('status',proof),/ECONNREFUSED/);
  t.diagnostic('Synthetic Host fixed; headers do not authorize; no write route; 90 s read session cutoff (controlled clock)');
});
