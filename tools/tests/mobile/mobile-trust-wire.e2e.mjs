// Windows only. Run: node tools/tests/mobile/mobile-trust-wire.e2e.mjs <test-exe> <sha256> --product
// Local TLS, private synthetic authority, Chrome virtual authenticators, no Studio outputs.
// Add --serve-preflight for the HTTPS manifest check, or --product for the real embedded UI. Set PRISME_TRUST_ENGINE=webkit with an isolated PLAYWRIGHT_BROWSERS_PATH to use the fixture signer.
import assert from 'node:assert/strict';
import {execFileSync,spawn} from 'node:child_process';
import {createHash,randomUUID,X509Certificate} from 'node:crypto';
import {once} from 'node:events';
import {createReadStream} from 'node:fs';
import {mkdir,mkdtemp,readFile,realpath,rm} from 'node:fs/promises';
import {createServer as createHttp,request} from 'node:http';
import {Agent as HttpsAgent,createServer as createTls,get as httpsGet} from 'node:https';
import {connect} from 'node:net';
import {tmpdir} from 'node:os';
import {dirname,join,resolve} from 'node:path';
import {createInterface} from 'node:readline';
import {setTimeout as wait} from 'node:timers/promises';
import {connect as tlsConnect} from 'node:tls';
import {pathToFileURL} from 'node:url';

const host='127.0.0.1', rp='mobile.fixture.ts.net', authority=rp+':10443', origin='https://'+authority;
const prefix='/api/trust/v1/', test='mobile_trust::wire::trusted_wire_browser_fixture';
const [executable,digest,mode]=process.argv.slice(2);
const serveOnly=mode==='--serve-preflight', product=mode==='--product';
const engine=process.env.PRISME_TRUST_ENGINE??'chromium', webkitMode=engine==='webkit';
const nativeArm=product&&process.env.PRISME_TRUST_NATIVE_ARM==='1';
const studio=product&&process.env.PRISME_TRUST_STUDIO_FIXTURE==='1';
const rgb=product&&process.env.PRISME_TRUST_RGB_FIXTURE==='1';
const thermals=studio&&process.env.PRISME_TRUST_THERMAL_FIXTURE==='1';
const [storageKey,otherKey]=studio?['prisme-trust-studio-grant','prisme-trust-grant']:['prisme-trust-grant','prisme-trust-studio-grant'];
const otherId='ac000000-0000-4000-8000-00000000f00d';
let step='verify exact Windows test artifact';
const checkStatus=(name,actual,expected)=>{
  if(actual!==expected)throw Object.assign(new Error('Fixture status mismatch'),{qa:name+': expected '+expected+', got '+Number(actual)});
};
const proof=value=>{assert.ok(typeof value==='string'&&/^[a-f0-9]{64}$/.test(value));return value;};

function worker(exe,dir,local,vault) {
  const child=spawn(exe,[test,'--exact','--ignored','--nocapture','--test-threads=1'],{
    cwd:dir,windowsHide:true,stdio:['pipe','pipe','pipe'],
    env:{SystemRoot:process.env.SystemRoot,WINDIR:process.env.WINDIR,
      LOCALAPPDATA:local,TEMP:dir,TMP:dir,PRISME_TRUST_WIRE_FIXTURE:'1',PRISME_TRUST_LAB_DIR:vault,
      ...(nativeArm&&{PRISME_TRUST_NATIVE_ARM:'1'}),...(studio&&{PRISME_TRUST_STUDIO_FIXTURE:'1'}),...(rgb&&{PRISME_TRUST_RGB_FIXTURE:'1'})},
  });
  const ended=Promise.race([once(child,'close').then(([code])=>code),once(child,'error').then(()=>-1)]).catch(()=>-1);
  const lines=createInterface({input:child.stdout,crlfDelay:Infinity}), entries=[];
  child.stderr.resume();child.stdin.on('error',()=>{}); // Never print Rust stdout, stderr or browser data.
  lines.on('line',line=>{
    const match=/\bPRISME_TRUST_(READY|LOCAL|BLOCKED|STOPPED)(?: (\{.*\}))?$/.exec(line);
    if(match)try{entries.push([match[1],match[2]?JSON.parse(match[2]):{}]);}catch{entries.push(['invalid']);}
  });
  async function receive(kind){
    for(let i=0;i<300;i++){
      assert.ok(!entries.some(([name])=>name==='invalid'||kind==='BLOCKED'&&name==='READY'));
      const blocked=entries.find(([name])=>name==='BLOCKED')?.[1];
      if(blocked&&kind!=='BLOCKED')throw Object.assign(Error('Fixture blocked'),{qa:
        blocked.desktop==='inactive'?'native Windows desktop unavailable (display='+String(blocked.display)+', unlocked='+!!blocked.unlocked+')':'local readiness refused'});
      const j=entries.findIndex(([name])=>name===kind);
      if(j>=0)return entries.splice(j,1)[0][1];
      if(child.exitCode!==null&&i>4)break;
      await wait(25);
    }
    throw Object.assign(new Error('Rust receipt absent'),{qa:'missing '+kind});
  }
  return {receive, pending:kind=>entries.some(([name])=>name===kind), async local(op,body={},expected=200){
    child.stdin.write(JSON.stringify({op,...body})+'\n');
    const reply=await receive('LOCAL');checkStatus(op,reply.status,expected);return reply;
  }, async close(){
    child.stdin.end();
    const result=await Promise.race([ended,wait(4500,null,{ref:false})]);
    if(result===null){child.kill();await ended;throw Error('Fixture required forced cleanup');}
    lines.close();assert.equal(result,0);
  }};
}

async function listen(server,closers) {
  const sockets=new Set();
  server.on('connection',s=>{sockets.add(s);s.once('close',()=>sockets.delete(s));});
  closers.push(async()=>{for(const s of sockets)s.destroy();if(server.listening)await new Promise(ok=>server.close(ok));});
  server.listen(0,host);await once(server,'listening');
  const {address,port}=server.address();
  assert.equal(address,host);assert.notEqual(port,10443);return port;
}
function closed(port){
  return new Promise(ok=>{
    const s=connect(port,host), inconclusive=()=>{s.destroy();ok(false);};
    s.setTimeout(750,inconclusive);s.once('connect',inconclusive);
    s.once('error',error=>ok(error.code==='ECONNREFUSED'));
  });
}

const configPort=10443, plannedPort=39187;
function serveSnapshot(port){
  return {TCP:{8443:{HTTPS:true}},Web:{[rp+':8443']:{Handlers:{'/':{Text:'other service'}}}},
    AllowFunnel:{[rp+':8443']:true},Foreground:{fixture:{
      TCP:{[configPort]:{HTTPS:true}},
      Web:{[authority]:{Handlers:{'/':{Proxy:'http://'+host+':'+port}}}},
    }}};
}

// Only the synthetic node snapshot is checked; no live Serve, ACL, peer or identity is proven.
// Format: https://github.com/tailscale/tailscale/blob/main/ipn/serve.go#L48-L76
function withCheckedServe(raw,backendPort,activate){
  const reject=()=>{throw Error('Unqualified synthetic Serve configuration');};
  const record=v=>v!==null&&typeof v==='object'&&!Array.isArray(v);
  const atPort=key=>key.includes(':')&&Number(key.slice(key.lastIndexOf(':')+1))===configPort;
  let config;try{config=JSON.parse(raw);}catch{reject();}
  if(!record(config)||config.Foreground!==undefined&&!record(config.Foreground)||
    !Number.isInteger(backendPort)||backendPort<=1024||backendPort>=65536||backendPort===configPort)reject();
  let matches=0;
  for(const part of [config,...Object.values(config.Foreground??{})]){
    if(!record(part)||part!==config&&part.Foreground!==undefined||
      ['TCP','Web','AllowFunnel'].some(key=>part[key]!==undefined&&!record(part[key])))reject();
    if(Object.keys(part.TCP??{}).some(key=>{
      const p=Number(key);
      return !Number.isInteger(p)||p<1||p>65535||String(p)!==key;
    }))reject();
    if(Object.entries(part.AllowFunnel??{}).some(([key,value])=>atPort(key)&&value!==false))reject();
    const names=Object.keys(part.Web??{}).filter(atPort), tcp=part.TCP?.[configPort];
    if(!names.length&&tcp===undefined)continue;
    const handlers=part.Web?.[authority]?.Handlers, root=handlers?.['/'];
    if(names.length!==1||names[0]!==authority||!record(tcp)||Object.keys(tcp).length!==1||tcp.HTTPS!==true||
      !record(handlers)||Object.keys(handlers).length!==1||!record(root)||Object.keys(root).length!==1||
      root.Proxy!=='http://'+host+':'+backendPort)reject();
    matches++;
  }
  if(matches!==1)reject();
  return activate();
}

function checkBeforeLaunch(){
  const branch=s=>s.Foreground.fixture;
  const handler=s=>branch(s).Web[authority].Handlers['/'];
  const rejected=[
    s=>{s.AllowFunnel[authority]=true;},
    s=>{branch(s).AllowFunnel={[authority]:true};},
    s=>{branch(s).TCP[configPort]={HTTP:true};},
    s=>{s.TCP['08443']=s.TCP['8443'];delete s.TCP['8443'];},
    s=>{branch(s).Web[rp+':443']=branch(s).Web[authority];delete branch(s).Web[authority];},
    s=>{handler(s).Proxy='http://localhost:'+plannedPort;},
    s=>{handler(s).Proxy='http://'+host+':'+(plannedPort+1);},
    s=>{branch(s).Web[authority].Handlers['/other']={Text:'fixture'};},
    s=>{s.Foreground.duplicate=branch(s);},
  ];
  let attempts=0;
  for(const change of rejected){
    const snapshot=serveSnapshot(plannedPort);change(snapshot);
    assert.throws(()=>withCheckedServe(JSON.stringify(snapshot),plannedPort,()=>attempts++),
      {message:'Unqualified synthetic Serve configuration'});
  }
  assert.equal(attempts,0);
  assert.equal(withCheckedServe(JSON.stringify(serveSnapshot(plannedPort)),plannedPort,()=>true),true);
  return rejected.length;
}

async function httpsHello(proxyPort,cert){
  const signal=AbortSignal.timeout(8000);
  const tunnel=request({hostname:host,port:proxyPort,method:'CONNECT',path:authority,signal});
  const connected=once(tunnel,'connect');tunnel.end();
  const [reply,socket,head]=await connected;
  const agent=new HttpsAgent({keepAlive:false});
  try{
    assert.equal(reply.statusCode,200);assert.equal(head.length,0);
    agent.createConnection=()=>tlsConnect({socket,servername:rp,ca:cert,rejectUnauthorized:true});
    const [page]=await once(httpsGet(origin,{agent,signal}),'response');
    assert.equal(page.statusCode,200);assert.equal(page.socket.authorized,true);
    assert.match(page.headers['content-type'],/^text\/html\b/);
    let body='';for await(const data of page){body+=data;assert.ok(body.length<=65536);}
    assert.match(body,/src="\/trust-client\.mjs"/);
  }finally{agent.destroy();socket.destroy();}
}

async function main(){
  step='preflight: refuse invalid snapshots before starting the Rust worker or relay';
  assert.ok((serveOnly||product)&&!(studio&&nativeArm));
  assert.ok(engine==='chromium'||product&&webkitMode&&process.env.PLAYWRIGHT_BROWSERS_PATH);
  const refused=checkBeforeLaunch();
  const checked=(p,fn)=>withCheckedServe(JSON.stringify(serveSnapshot(p)),p,fn);
  step='verify exact Windows test artifact';
  assert.ok(process.platform==='win32'&&executable&&/^[a-f0-9]{64}$/i.test(digest??''));
  const exe=resolve(executable), hash=createHash('sha256');
  for await(const bytes of createReadStream(exe))hash.update(bytes);
  assert.equal(hash.digest('hex'),digest.toLowerCase());
  const parent=await realpath(tmpdir()), dir=await realpath(await mkdtemp(join(parent,'PrismeTrustWire-')));
  assert.equal(dirname(dir),parent);
  const local=join(dir,'local'), vault=join(local,'prisme-trust-wire-vault'), closers=[];
  let browser,child,port=0,offOrigin=0,badHeaders=0;
  async function boot(){
    child=checked(plannedPort,()=>worker(exe,dir,local,vault));
    assert.ok(!child.pending('READY'));
    const armed=await child.local('arm');
    if(nativeArm&&armed.desktop!=='native')throw Object.assign(Error('Native Arm absent'),{qa:'native Windows arm not exercised'});
    const {port:p}=await child.receive('READY');
    checked(p,()=>{port=p;});
  }
  async function stop(){
    await child.local('stop');await child.receive('STOPPED');await child.close();child=null;
    const previous=port;port=0;assert.ok(await closed(previous));
  }
  try{
    step='private HTTPS and virtual browser setup';
    await mkdir(local);await mkdir(vault);
    // Playwright's transient user-data directories also belong to this disposable root.
    process.env.TMP=process.env.TEMP=dir;
    const keyPath=join(dir,'key.pem'),certPath=join(dir,'cert.pem');
    const openssl=join(process.env.ProgramFiles,'Git','usr','bin','openssl.exe');
    execFileSync(openssl,['req','-x509','-newkey','rsa:2048','-sha256','-nodes','-days','1','-subj','/CN='+rp,
      '-addext','subjectAltName=DNS:'+rp,'-keyout',keyPath,'-out',certPath],{windowsHide:true,stdio:'ignore'});
    const [key,cert]=await Promise.all([readFile(keyPath),readFile(certPath)]);
    step='exact synthetic private authority and IPv4 loopback backend';
    await boot(); // No TLS relay before the actual bound port passes the synthetic manifest.
    const relay=createTls({key,cert},(req,res)=>{
      const post=req.method==='POST'&&req.url.startsWith(prefix);
      if(req.headers.host!==authority||req.socket.servername!==rp||
        (post&&(req.headers.origin!==origin||req.headers.referer||req.headers.cookie))){
        badHeaders++;res.writeHead(403).end();return;
      }
      const asset=['/preview.css','/prisme.svg','/trust-client.mjs','/studio-remote.mjs','/scan-invitation.mjs','/vendor/qr-decoder.mjs'].includes(req.url);
      if(!post&&!(req.method==='GET'&&(req.url==='/'||asset))){badHeaders++;res.writeHead(404).end();return;}
      if(!port){res.writeHead(503).end();return;}
      const upstream=request({hostname:host,port,path:req.url,method:req.method,headers:req.headers,agent:false},incoming=>{
        res.writeHead(incoming.statusCode,incoming.headers);incoming.pipe(res);
      });
      upstream.on('error',()=>{if(!res.headersSent)res.writeHead(502);res.end();});req.pipe(upstream);
    });
    const tlsPort=await listen(relay,closers), proxy=createHttp((_req,res)=>res.writeHead(403).end());
    proxy.on('connect',(req,down,head)=>{
      if(req.url!==authority){down.end('HTTP/1.1 403 Forbidden\r\nConnection: close\r\n\r\n');return;}
      const up=connect(tlsPort,host,()=>{
        down.write('HTTP/1.1 200 Connection Established\r\n\r\n');
        if(head.length)up.write(head);
        down.pipe(up).pipe(down);
      });
      up.on('error',()=>down.destroy());up.on('close',()=>down.destroy());
      down.on('error',()=>up.destroy());down.on('close',()=>up.destroy());
    });
    const proxyPort=await listen(proxy,closers);
    step='certificate-checked HTTPS through CONNECT to exact Rust worker';
    await httpsHello(proxyPort,cert);
    assert.equal(badHeaders,0);
    if(serveOnly){
      await stop();
      return 'Serve preflight: '+refused+' invalid snapshots refused before spawn; exact synthetic private route reached Rust over TLS; all fixtures closed.';
    }
    const pin=createHash('sha256').update(new X509Certificate(cert).publicKey.export({type:'spki',format:'der'})).digest('base64');
    step='open disposable client';
    const playwright=process.env.PRISME_MOBILE_LAB_PLAYWRIGHT||join(process.env.APPDATA,'npm','node_modules','playwright','index.mjs');
    const {chromium,webkit}=await import(pathToFileURL(playwright).href);
    if(webkitMode){
      const cache=await realpath(process.env.PLAYWRIGHT_BROWSERS_PATH);
      const executable=await realpath(webkit.executablePath());
      assert.ok(executable.toLowerCase().startsWith(cache.toLowerCase()+'\\'));
    }
    browser=webkitMode?await webkit.launch({headless:true,proxy:{server:'http://'+host+':'+proxyPort}}):
      await chromium.launch({headless:true,executablePath:join(process.env.ProgramFiles,'Google','Chrome','Application','chrome.exe'),
      proxy:{server:'http://'+host+':'+proxyPort},args:['--disable-background-networking',
        '--host-resolver-rules=EXCLUDE 127.0.0.1, MAP * ~NOTFOUND','--ignore-certificate-errors-spki-list='+pin]});
    async function device(slot=0){
      // Node independently verifies the ephemeral CA/name above; the WebKit context has no installed root.
      const context=await browser.newContext({serviceWorkers:'block',ignoreHTTPSErrors:webkitMode,
        locale:'en-US',viewport:{width:slot===0?320:390,height:844},hasTouch:true});
      await context.route('**/*',r=>{
        if(new URL(r.request().url()).origin===origin)return r.continue();
        offOrigin++;return r.abort();
      });
      const page=await context.newPage();
      await page.addInitScript(({origin,otherKey,otherId})=>{
        if(location.origin===origin)localStorage.setItem(otherKey,otherId);
      },{origin,otherKey,otherId});
      if(webkitMode){
        // Only the authenticator boundary is substituted; fetch, Origin and the server verifier are real.
        await page.exposeFunction('__fixtureCredential',async (kind,options)=>
          (await child.local('credential',{kind,slot,options})).credential);
        await page.addInitScript(()=>{
          const pk=window.PublicKeyCredential=class {
            constructor(result){this.result=result;}
            toJSON(){return this.result;}
          };
          for(const name of ['parseCreationOptionsFromJSON','parseRequestOptionsFromJSON']){
            Object.defineProperty(pk,name,{configurable:true,value:publicKey=>({publicKey})});
          }
          if(!navigator.credentials)Object.defineProperty(navigator,'credentials',{value:{}});
          for(const kind of ['create','get']){
            Object.defineProperty(navigator.credentials,kind,{configurable:true,value:async ({publicKey,signal})=>{
              signal?.throwIfAborted();
              const result=await window.__fixtureCredential(kind,publicKey);
              signal?.throwIfAborted();
              return new pk(result);
            }});
          }
        });
      }else{
        const cdp=await context.newCDPSession(page);
        await cdp.send('WebAuthn.enable',{enableUI:false});
        await cdp.send('WebAuthn.addVirtualAuthenticator',{options:{protocol:'ctap2',transport:'internal',
          hasResidentKey:true,hasUserVerification:true,isUserVerified:true,automaticPresenceSimulation:true}});
      }
      checkStatus('landing',(await page.goto(origin,{timeout:8000}))?.status(),200);
      assert.ok(await page.evaluate(virtual=>isSecureContext&&(virtual||typeof PublicKeyCredential.prototype.toJSON==='function'),webkitMode));
      return page;
    }
    async function post(page,op,body={},expected=200,token){
      const reply=await page.evaluate(async ({path,body,token})=>{
        const headers={'Content-Type':'application/json'};
        if(token)headers.Authorization='Bearer '+token;
        const r=await fetch(path,{method:'POST',mode:'cors',redirect:'error',credentials:'omit',cache:'no-store',
          referrerPolicy:'no-referrer',signal:AbortSignal.timeout(8000),headers,body:JSON.stringify(body)});
        return {status:r.status,body:await r.json(),token:r.headers.get('Prisme-Token')};
      },{path:prefix+op,body,token});
      checkStatus(op,reply.status,expected);return reply;
    }
    step='embedded product approval and passkey';
    const click=(page,name)=>page.getByRole('button',{name,exact:true}).click({timeout:8000});
    async function enrollProduct(scope,slot){
      const page=await device(slot), grant=page.getByRole('textbox',{name:'Approved grant ID'});
      await grant.waitFor({state:'visible'});
      checkStatus('the other mode’s ID is never selected',Number(await grant.inputValue()===''),1);
      assert.equal(await page.locator('#lab-mode').textContent(),studio?'Trusted Studio · No hardware output':'Trusted preview');
      const {invite}=await child.local('invite',{scope});
      await click(page,'Add approved phone');
      if(slot===0){
        await page.evaluate(()=>{
          const media=navigator.mediaDevices??{};
          if(!navigator.mediaDevices)Object.defineProperty(navigator,'mediaDevices',{value:media});
          Object.defineProperty(media,'getUserMedia',{value:()=>Promise.reject(new DOMException('Fixture refusal','NotAllowedError'))});
        });
        await click(page,'Scan invitation QR');
        const message=page.locator('#lab-message').filter({hasText:/Camera unavailable|Request not confirmed/});
        await message.waitFor({timeout:3000});
        checkStatus('camera refusal offers manual entry',Number((await message.textContent()).startsWith('Camera unavailable.')),1);
        assert.ok(await page.getByLabel('Invitation from Prisme').isEnabled());
      }
      await page.getByLabel('Invitation from Prisme').fill(proof(invite));
      await click(page,'Use invitation');
      const displayed=await page.getByText(/^Enter this code on the PC: \d{6}$/).textContent({timeout:8000});
      const code=/\d{6}$/.exec(displayed)?.[0];assert.ok(code);
      await child.local('compare',{code});
      await click(page,'The code was confirmed on the PC');
      step='register virtual phone';
      const [id]=await Promise.all([
        page.waitForRequest(origin+prefix+'register',{timeout:8000}).then(r=>r.postDataJSON().id),
        click(page,'Create passkey'),
      ]);
      await page.locator('#lab-message').filter({hasText:'Approve this phone on the PC, then sign in.'}).waitFor({timeout:8000});
      step='pending phone does not replace the persisted grant';
      assert.ok(await grant.isHidden());
      assert.equal(await page.getByLabel('Approved grant ID').inputValue(), '');
      assert.equal(await page.evaluate(key=>localStorage.getItem(key),storageKey),null);
      assert.match(id,/^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i);
      await child.local('approve',{id});
      if(slot===0){
        step='reload after PC approval and before first sign-in';
        checkStatus('pending grant reload',(await page.reload({timeout:8000}))?.status(),200);
        await page.locator('#lab-message').filter({hasText:'Approve this phone on the PC'}).waitFor({timeout:8000});
        assert.ok(await grant.isHidden());
      }
      return {page,id};
    }
    const editPhone=await enrollProduct('lighting',0), readPhone=await enrollProduct('read',1);
    const {page,id}=editPhone;assert.notEqual(id,readPhone.id);
    async function signProduct(target,label){
      await target.bringToFront();
      const [result]=await Promise.all([
        target.waitForResponse(r=>r.url()===origin+prefix+'finish',{timeout:8000}),click(target,'Sign in with passkey'),
      ]);
      checkStatus('product sign-in',result.status(),200);
      await target.locator('#remote-connection').filter({hasText:label}).waitFor({timeout:8000});
      await target.locator('#remote-refresh').waitFor({state:'visible',timeout:8000});
      return proof(await result.headerValue('prisme-token'));
    }
    const reader=readPhone.page; let readToken=await signProduct(reader,'Connected · Read only');
    assert.ok(await reader.locator('#remote-dashboard').isVisible());
    for(const control of ['remote-brightness','remote-speed'])assert.ok(await reader.locator('#'+control).isDisabled());
    await post(reader,'light',{id:readPhone.id,action:{kind:'brightness',value:63}},401,readToken);
    if(thermals){
      step='thermal readings start hidden and require an explicit owner click';
      const tile=reader.locator('#remote-monitor');
      assert.ok(!await tile.isVisible());
      await child.local('thermals',{id:readPhone.id});
      async function refreshThermals(){
        const [reply]=await Promise.all([
          reader.waitForResponse(r=>r.url()===origin+prefix+'read',{timeout:8000}),click(reader,'Refresh'),
        ]);
        checkStatus('passive sample read',reply.status(),200);
        return (await reply.json()).thermals;
      }
      const values=await refreshThermals();
      checkStatus('only explicit lease opt-in projects the passive readings',Number(values?.cpuFanRpm===0),1);
      assert.deepEqual(values,{cpuPct:25,cpuTempC:null,gpuTempC:null,cpuFanRpm:0,caseFanMaxRpm:null,pumpRpm:null});
      await tile.getByText('0 RPM',{exact:true}).waitFor();
      await child.local('thermals',{});
      assert.deepEqual(await refreshThermals(),Object.fromEntries(Object.keys(values).map(key=>[key,null])));
      await tile.getByText('Unavailable',{exact:true}).first().waitFor();
      await reader.reload({timeout:8000});
      readToken=await signProduct(reader,'Connected · Read only');
      assert.ok(!await tile.isVisible());
    }
    const rgbControl=reader.getByRole('spinbutton',{name:'Approved RGB brightness (%)'});
    assert.ok(!await rgbControl.isVisible());
    if(process.env.PRISME_TRUST_RGB_FIXTURE==='1'){
      step='locally authorize the exact read-only phone and use its RGB brightness control';
      assert.equal((await post(reader,'read',{id:readPhone.id},200,readToken)).body.targetedRgb,undefined);
      await child.local('approve-rgb',{id:readPhone.id});
      await click(reader,'Refresh');
      await rgbControl.waitFor({state:'visible',timeout:3000}).catch(()=>{
        checkStatus('authorized phone sees the dedicated control',0,1);
      });
      assert.equal(await reader.locator('#remote-connection').textContent(),'Connected · Approved RGB only');
      step='render dedicated keyboard control at a narrow viewport';
      await reader.setViewportSize({width:320,height:760});
      const bounds=await rgbControl.boundingBox();
      assert.ok(bounds?.x>=0&&bounds.x+bounds.width<=320&&bounds.height>=44);
      assert.equal(await rgbControl.inputValue(),'');
      await rgbControl.fill('50');
      const [staged]=await Promise.all([
        reader.waitForResponse(r=>r.url()===origin+prefix+'rgb-brightness',{timeout:8000}),
        click(reader,'Set RGB brightness'),
      ]);
      checkStatus('browser stages one RGB change',staged.status(),200);
      assert.deepEqual(staged.request().postDataJSON(),{id:readPhone.id,value:50});
      assert.deepEqual(await staged.json(),{output:'targeted-rgb',staged:true});
      step='render staged receipt and capture one synthetic RGB handoff';
      await reader.locator('#remote-command').filter({hasText:/^Brightness queued on the PC. LED output not verified\.$/}).waitFor({timeout:3000});
      let proof;
      for(let i=0;i<20;i++){
        proof=await child.local('rgb-proof');
        if(proof.writes)break;
        await wait(25);
      }
      assert.deepEqual([proof?.writes,proof?.otherWrites,proof?.pixel],[1,0,80]);
      step='isolated RGB refusal preserves the authenticated reader';
      await reader.route(origin+prefix+'rgb-brightness',route=>route.fulfill({status:401,json:{}}),{times:1});
      await click(reader,'Set RGB brightness');
      await reader.locator('#remote-command').filter({hasText:/^RGB approval ended\./}).waitFor({timeout:3000});
      assert.ok(!await rgbControl.isVisible());
      const [refreshed]=await Promise.all([
        reader.waitForResponse(r=>r.url()===origin+prefix+'read',{timeout:8000}),click(reader,'Refresh'),
      ]);
      checkStatus('read remains authenticated after an isolated RGB refusal',refreshed.status(),200);
      await reader.reload({timeout:8000});
      readToken=await signProduct(reader,'Connected · Read only');
      assert.ok(!await rgbControl.isVisible());
    }
    const signEditor=()=>signProduct(page,studio?'Connected · Studio controls':'Connected · Lighting');
    step='lighting sign-in';
    const token=await signEditor(), control=page.locator('#remote-brightness');
    const limited=(await post(page,'read',{id},200,token)).body;
    assert.equal(limited.targetedRgb,undefined);
    assert.equal(limited.thermals,undefined);
    step='embedded catalogue search and selection';
    await page.locator('#catalogue-list button').first().waitFor({timeout:8000});
    const search=page.locator('#remote-search');
    await search.fill('Tide');
    const [searched]=await Promise.all([
      page.waitForResponse(r=>r.url()===origin+prefix+'effects',{timeout:8000}),search.press('Enter'),
    ]);
    checkStatus('product catalogue search',searched.status(),200);
    await page.locator('#catalogue-list').getByRole('button',{name:'Tide',exact:true}).click({timeout:8000});
    assert.ok(await page.locator('#remote-play').isEnabled());
    step='embedded preview controls and permission boundaries';
    await page.locator('#remote-effect-settings').click({timeout:8000});
    await control.waitFor({state:'visible',timeout:8000});
    for(const name of ['remote-devices','remote-monitor','remote-power'])assert.ok(!await page.locator('#'+name).isVisible());
    const [editResult]=await Promise.all([
      page.waitForResponse(r=>r.url()===origin+prefix+'light',{timeout:8000}),
      control.fill('63'),
    ]);
    checkStatus('product brightness',editResult.status(),200);
    await page.locator('#remote-level').filter({hasText:'63%'}).waitFor({timeout:8000});
    const preview=(await post(page,'read',{id},200,token)).body.status;
    assert.equal(preview.brightness,63);assert.equal(preview.output,'preview');
    assert.equal(preview.target,studio?'studio':undefined);
    assert.equal(await page.locator('#remote-output').textContent(),studio?'Studio · No hardware output':'PC · Preview only');
    assert.ok(!('devices' in preview)&&!('metrics' in preview));
    await post(page,'light',{id,action:{kind:'speed',scene:preview.scene===9?1:9,value:21}},409,token);
    await post(page,'light',{id,action:{kind:'device-brightness',id:'keyboard',value:40}},400,token);
    assert.deepEqual(await page.evaluate(()=>({stored:Object.entries(localStorage).sort(),session:sessionStorage.length})),
      {stored:[[storageKey,id],[otherKey,otherId]].sort(),session:0});
    assert.equal((await page.context().cookies()).length,0);
    await page.locator('#remote-settings-done').click({timeout:8000});
    step='embedded disconnect, owner revocation and Stop';
    const [left]=await Promise.all([
      page.waitForResponse(r=>r.url()===origin+prefix+'leave',{timeout:8000}),
      page.locator('#remote-disconnect').click({timeout:8000}),
    ]);
    checkStatus('product disconnect',left.status(),200);
    await post(page,'read',{id},401,token);
    await page.reload({timeout:8000});
    await page.locator('#lab-start').waitFor({state:'visible',timeout:8000});
    await post(page,'read',{id},401);
    const nextToken=await signEditor();assert.ok(nextToken!==token);
    async function refusedRefresh(target,label){
      const [result]=await Promise.all([
        target.waitForResponse(r=>r.url()===origin+prefix+'read',{timeout:8000}),
        target.locator('#remote-refresh').click({timeout:8000}),
      ]);
      checkStatus(label,result.status(),401);
      await target.locator('#lab-start').waitFor({state:'visible',timeout:8000});
    }
    await child.local('revoke',{id});
    await refusedRefresh(page,'product owner revocation');
    await post(reader,'read',{id:readPhone.id},200,readToken);
    if(!nativeArm){
      await child.local('expire');
      await refusedRefresh(reader,'product lease expiry');
    }
    assert.equal((await reader.context().cookies()).length,0);
    assert.equal(offOrigin+badHeaders,0);await stop();
    return 'Product UI ('+engine+(webkitMode?', fixture signer':'')+'): isolated '+(rgb?'targeted RGB (one captured report, none from sibling)':thermals?'Studio + passive thermal snapshot':studio?'Studio':'preview')+'; read/edit grants, brightness, disconnect, '+(nativeArm?'native Windows Arm':'lease expiry')+', revoke and Stop; fixtures closed.';
  }finally{
    try {await browser?.close();}
    finally {
      try {for(const close of closers.reverse())await close();}
      finally {
        try {await child?.close();}
        finally {assert.equal(await realpath(dir),dir);assert.equal(dirname(dir),parent);await rm(dir,{recursive:true});}
      }
    }
  }
}
main().then(receipt=>console.log(receipt)).catch(error=>{
  console.error('Trusted-phone wire QA stopped at '+step+' ('+(error.qa??error.name)+').');process.exitCode=1;
});
