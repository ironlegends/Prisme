// Run: node tools/tests/mobile/mobile-trust-presentation.e2e.mjs <test-exe> <sha256>
// A read-only presentation with real Rust DTOs and the existing view. No server or browser profile is shared.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {createInterface} from 'node:readline';
import {setTimeout as sleep} from 'node:timers/promises';
import {createHash} from 'node:crypto';
import {createReadStream} from 'node:fs';
import {mkdtemp,readFile,realpath,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {dirname,join,resolve} from 'node:path';
import {pathToFileURL} from 'node:url';

const [executable,expected]=process.argv.slice(2);
assert.ok(process.platform==='win32'&&executable&&/^[a-f0-9]{64}$/i.test(expected??''));
const exe=resolve(executable), hash=createHash('sha256');
for await(const chunk of createReadStream(exe))hash.update(chunk);
assert.equal(hash.digest('hex'),expected.toLowerCase());

const root=await realpath(tmpdir()), temp=await realpath(await mkdtemp(join(root,'PrismePresentation-')));
assert.equal(dirname(temp),root);
const env={SystemRoot:process.env.SystemRoot,WINDIR:process.env.WINDIR,
  TEMP:temp,TMP:temp,LOCALAPPDATA:temp,PRISME_TRUST_PRESENTATION_FIXTURE:'1'};
function nativeFixture(){
  const child=spawn(exe,['runtime::mobile::tests::local_public_presentation_fixture','--exact','--ignored','--nocapture'],
    {env,windowsHide:true,cwd:temp,stdio:['pipe','pipe','pipe']});
  const done=once(child,'close').then(([code])=>code).catch(()=>-1);
  const stream=createInterface({input:child.stdout,crlfDelay:Infinity}), receipts=[];
  child.stderr.resume();child.stdin.on('error',()=>{});
  let pending=false,failed=false;
  stream.on('line',line=>{
    if(!failed&&line.startsWith('PRISME_PRESENTATION ')){
      try{receipts.push(JSON.parse(line.slice('PRISME_PRESENTATION '.length)));}catch{receipts.push(null);}
    }
  });
  return {async call(request,attempts=300){
    assert.ok(!failed,'Fixture closed after an uncertain reply');
    assert.ok(!pending,'fixture requests are serial');
    pending=true;
    try{
      child.stdin.write(JSON.stringify(request)+'\n');
      for(let i=0;i<attempts&&child.exitCode===null;i++){
        if(receipts.length){const reply=receipts.shift();assert.ok(reply);return reply;}
        await sleep(20);
      }
      throw new Error('No native preview reply');
    }catch(error){
      failed=true;receipts.length=0;child.stdin.end();
      throw error;
    }finally{pending=false;}
  },async close(){
    child.stdin.end();
    const result=await Promise.race([done,sleep(4500,null,{ref:false})]);
    if(result===null){child.kill();await done;throw Error('Fixture required forced cleanup');}
    stream.close();assert.equal(result,0);
  }};
}

const asset=path=>readFile(new URL('../../../mobile/'+path,import.meta.url));
const mime={'/':'text/html','/preview.css':'text/css','/prisme.svg':'image/svg+xml','/studio-remote.mjs':'text/javascript'};
const origin='https://studio-presentation.invalid';
let browser,host,stage='native projection',rejected=0,scriptError=0,edits=0;
try{
  host=nativeFixture();
  const call=op=>host.call({op}), catalogue=(page,query)=>host.call({op:'catalogue',page,query});
  const state=await call('read'), initial=await catalogue(0,'');
  assert.equal(state.status.scene,9);assert.equal(state.status.speed,63);
  assert.equal(state.previewSpeedAllowed,false);assert.equal(initial.effects.length,40);
  assert.equal(state.status.output,'preview');
  for(const key of ['devices','fps','power','token','origin'])assert.ok(!(key in state.status));
  assert.equal((await host.call({op:'speed',scene:9,value:17})).code,401);
  {
    stage='open disposable client without network';
    const playwright=process.env.PRISME_MOBILE_LAB_PLAYWRIGHT||join(process.env.APPDATA,'npm','node_modules','playwright','index.mjs');
    const {chromium}=await import(pathToFileURL(playwright).href);
    process.env.TEMP=process.env.TMP=temp;
    browser=await chromium.launch({headless:true,executablePath:join(process.env.ProgramFiles,'Google','Chrome','Application','chrome.exe'),
      args:['--disable-background-networking','--host-resolver-rules=MAP * ~NOTFOUND','--no-proxy-server']});
    const context=await browser.newContext({viewport:{width:390,height:844},isMobile:true,hasTouch:true,serviceWorkers:'block'});
    // Reuse the Studio skin only. Do not set data-studio-pilot or load a transport script.
    const html=(await asset('index.html')).toString('utf8').replace('<body>','<body data-studio-remote>')
      .replace(/<script type="module" src="preview\.mjs"><\/script>|<link rel="manifest"[^>]*>/g,'');
    await context.route('**/*',async route=>{
      const url=new URL(route.request().url());
      if(url.origin!==origin||url.search||route.request().method()!=='GET'||!Object.hasOwn(mime,url.pathname)){
        rejected++;return route.abort();
      }
      return route.fulfill({status:200,contentType:mime[url.pathname],
        body:url.pathname==='/'?html:await asset(url.pathname.slice(1))});
    });
    const page=await context.newPage();page.setDefaultTimeout(8000);
    page.on('pageerror',()=>scriptError++);
    const text=(id,part)=>page.waitForFunction(([id,part])=>document.getElementById(id).textContent.includes(part),[id,part]);
    await page.goto(origin,{timeout:8000});
    assert.equal(await page.locator('#studio-remote').isHidden(),true);
    await page.exposeFunction('getFixturePage',(index,query)=>catalogue(index,query));
    await page.exposeFunction('readFixture',()=>call('read'));
    await page.exposeFunction('editFixtureSpeed',(scene,value)=>{
      edits++;return host.call({op:'speed',scene,value});
    });
    await page.evaluate(async ({state,initial})=>{
      const {mountStudioRemote}=await import('/studio-remote.mjs');
      const by=id=>document.getElementById(id);
      document.querySelector('main').hidden=true;
      by('fallback').hidden=true;
      let current=initial,shown=state,busy=false;
      const paint=(data,paired=!!data,note='')=>{
        shown=paired?data:null;
        view.paint({...data,paired,waiting:false,writable:true,busy,canSelect:true,catalogue:current,note});
      };
      window.paintFixturePreview=paint;
      const render=entry=>{
        current=entry;by('catalogue').hidden=!entry;
        view.setCatalogue(entry?.effects);
        by('catalogue-page').textContent=entry?'Page '+(entry.index+1):'';
        by('catalogue-back').disabled=!entry?.index;
        by('catalogue-next').disabled=entry?.next==null;
      };
      const transact=async work=>{
        if(!shown||busy)return;
        const prior=shown;
        busy=true;paint(prior);
        let update;
        try{update=await work(prior);}
        catch{update={data:{...prior,previewSpeedAllowed:false},note:'Refresh to confirm the preview.'};}
        finally{busy=false;}
        if(shown!==prior)return; // A closed or superseded view never receives a late reply.
        if(update.page)render(update.page);
        paint(update.data,true,update.note);
      };
      const browse=(page,query)=>transact(async data=>({data,page:await window.getFixturePage(page,query)}));
      const view=mountStudioRemote({presentation:true,browse,
        refresh:()=>transact(async()=>({data:await window.readFixture()})),
        adjustPreviewSpeed:(scene,value)=>transact(async()=>{
          const result=await window.editFixtureSpeed(scene,value), data=await window.readFixture();
          const confirmed=result.code===200&&result.status.scene===scene&&result.status.speed===value
            &&data.status.scene===scene&&data.status.speed===value&&data.previewSpeedAllowed;
          return {data,note:confirmed?'Speed confirmed by Studio.':'Speed change refused.'};
        }),
        disconnect:()=>{render(null);paint(shown,false);}});
      by('catalogue-back').onclick=()=>browse(current.index-1,current.query);
      by('catalogue-next').onclick=()=>browse(current.next,current.query);
      render(initial);paint(state);
    }, {state,initial});
    stage='trust presentation capabilities and native fields';
    assert.match(await page.locator('#remote-connection').textContent(),/Local preview.*Read only/i);
    for(const selector of ['#remote-power','#remote-pause','[data-remote-direction]','#remote-monitor','#remote-devices','#remote-play','#remote-edit']){
      for(const control of await page.locator(selector).all())assert.equal(await control.isHidden(),true,selector);
    }
    assert.match(await page.locator('#remote-current').textContent(),/Tide/i);
    await page.locator('#remote-effect-settings').click();
    assert.equal(await page.locator('#remote-speed').inputValue(),'63');
    assert.equal(await page.locator('#remote-speed').isDisabled(),true);
    assert.equal(await page.locator('#remote-other-color').isDisabled(),true);
    await page.locator('#remote-settings-done').click();
    await page.locator('#catalogue-next').click();
    await page.waitForFunction(text=>document.getElementById('catalogue-page').textContent===text,'Page 2');
    const hex='#'+state.status.colors[0].map(n=>n.toString(16).padStart(2,'0')).join('');
    assert.equal(await page.locator('#remote-effect-settings .remote-swatch svg rect').getAttribute('fill'),hex);
    await page.locator('#catalogue-back').click();
    await page.waitForFunction(text=>document.getElementById('catalogue-page').textContent===text,'Page 1');
    stage='native catalogue result, including other effects that match the query';
    const matches=(await catalogue(0,'tide')).effects.map(e=>e.name);
    assert.ok(matches.includes('Tide')&&matches.length<40);
    await page.locator('#remote-search').fill('tide');
    await page.locator('#remote-search').press('Enter');
    await page.waitForFunction(names=>JSON.stringify([...document.querySelectorAll('#catalogue-list li')]
      .map(row=>row.textContent))===JSON.stringify(names),matches);
    stage='empty native catalogue and reset';
    const search=page.locator('#remote-search');
    await search.fill('No such Prisme effect 8701');
    await search.press('Enter');
    await page.waitForFunction(()=>!document.getElementById('remote-search').disabled&&!document.querySelector('#catalogue-list li'));
    assert.equal(await page.locator('#catalogue-page').textContent(),'No matching effects');
    const reset=page.getByRole('button',{name:'Show all effects'});
    await reset.click();
    await page.waitForFunction(()=>document.querySelectorAll('#catalogue-list li').length===40&&document.activeElement.id==='remote-search');
    assert.equal(await search.inputValue(),'');
    assert.equal(await reset.isVisible(),false);
    stage='explicit scope and scoped speed control, with a fresh readback';
    const speed=page.locator('#remote-speed');
    const change=n=>speed.evaluate((input,value)=>{
      input.value=String(value);
      for(const name of ['input','change'])input.dispatchEvent(new Event(name,{bubbles:true}));
    },n);
    await change(8);assert.equal(edits,0);
    assert.equal((await call('allow-speed')).code,200);
    await page.locator('#remote-refresh').click();
    await text('remote-connection','Speed only');
    assert.equal((await host.call({op:'speed',scene:4,value:14})).code,409);
    await page.locator('#remote-effect-settings').click();
    assert.equal(await speed.isEnabled(),true);
    assert.equal(await page.locator('#remote-brightness').isDisabled(),true);
    await change(42);
    await text('remote-settings-note','Speed confirmed by Studio.');
    assert.equal((await call('read')).status.speed,42);
    stage='revocation while the same preview control is still displayed';
    assert.equal((await call('revoke')).code,200);
    assert.equal((await call('allow-speed')).code,409);
    await change(11);
    await text('remote-settings-note','Speed change refused.');
    assert.equal((await call('read')).status.speed,42);
    assert.equal(await speed.isDisabled(),true);
    await change(1);assert.equal(edits,2);
    await page.locator('#remote-settings-done').click();
    stage='effect-dependent controls and stale-state removal';
    assert.equal((await call('solid')).code,200);
    await page.locator('#remote-refresh').click();
    await text('remote-current','Solid');
    await page.locator('#remote-effect-settings').click();
    assert.match(await page.locator('#remote-current').textContent(),/Solid/i);
    assert.equal(await page.locator('#remote-speed').isHidden(),true,'Solid has no speed control');
    assert.equal(await page.locator('#remote-other-color').isHidden(),true,'Solid has one RGB slot');
    await page.locator('#remote-settings-done').click();
    const solid=await call('read');
    await page.evaluate(sample=>window.paintFixturePreview({...sample,status:{...sample.status,output:'active',fps:999}}),solid);
    assert.equal(await page.locator('#remote-output').textContent(),'No preview state');
    assert.equal(await page.locator('#remote-fps').isHidden(),true,'unavailable FPS stays hidden');
    assert.equal(await page.locator('#remote-effect-settings').isDisabled(),true);
    await page.evaluate(sample=>window.paintFixturePreview(sample),solid);
    assert.match(await page.locator('#remote-current').textContent(),/Solid/i);
    await page.locator('#remote-disconnect').click();
    assert.equal(await page.locator('#remote-current').textContent(),'Current effect');
    assert.equal(await page.locator('#remote-dashboard').isHidden(),true);
    assert.equal(await page.locator('#catalogue-list li').count(),0);
    assert.equal(rejected+scriptError,0);
  }
  stage='ambiguous pipe reply does not become the next authoritative read';
  await assert.rejects(host.call({op:'read'},0),{message:'No native preview reply'});
  await assert.rejects(host.call({op:'read'}),{message:'Fixture closed after an uncertain reply'});
  console.log('Local preview: native catalogue and state; one scoped speed edit, authoritative readback, revocation, and no network fallbacks.');
}catch(error){
  console.error('Public presentation QA stopped at '+stage+' ('+error.message+').');process.exitCode=1;
}finally{
  try {await browser?.close();}
  finally {
    try{await host?.close();}
    finally{assert.equal(await realpath(temp),temp);assert.equal(dirname(temp),root);await rm(temp,{recursive:true});}
  }
}
