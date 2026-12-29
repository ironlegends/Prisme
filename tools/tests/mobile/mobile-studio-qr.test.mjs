import assert from 'node:assert/strict';
import {once} from 'node:events';
import {readFile} from 'node:fs/promises';
import {createSecureServer} from 'node:http2';
import {createRequire} from 'node:module';
import {dirname,join} from 'node:path';
import {pathToFileURL} from 'node:url';
import test from 'node:test';
import {testTls} from './mobile-token-http-fixture.mjs';
import {labAssets} from './mobile-ui-loopback.mjs';

const {PRISME_MOBILE_LAB_TLS_DIR:tls,PRISME_MOBILE_LAB_PLAYWRIGHT:pw,PRISME_MOBILE_LAB_CHROME:chrome,
  PRISME_MOBILE_QR_ENGINE:engine='chromium'}=process.env;

// In-memory camera with a generated, synthetic invitation. All requests stay inside the harness.
test('Studio scan claims once, then prompts for PC approval without retaining the invitation', {
  skip:!tls||!pw||(engine==='chromium'&&!chrome), timeout:18000,
},async t=>{
  const {cert,key}=await testTls(tls);
  const server=createSecureServer({key,cert,allowHTTP1:true});
  const Select=(await import(pathToFileURL(pw).href))[engine];
  const browser=await Select.launch({headless:true,...(engine==='chromium'?{
    executablePath:chrome,args:['--host-resolver-rules=EXCLUDE 127.0.0.1, MAP * ~NOTFOUND','--disable-background-networking','--no-proxy-server'],
  }:{})});
  t.after(async()=>{try{await browser.close();}finally{await new Promise(resolve=>server.close(resolve));}});
  server.listen(0,'127.0.0.1');await once(server,'listening');
  const origin='https://127.0.0.1:'+server.address().port, invite='21a3bc45'.repeat(8);
  // Only this disposable browser ignores the synthetic TLS certificate; no system trust change.
  const ctx=await browser.newContext({viewport:{width:390,height:844},hasTouch:true,serviceWorkers:'block',ignoreHTTPSErrors:true});
  await ctx.route('**/*',r=>new URL(r.request().url()).origin===origin?r.continue():r.abort());
  const Encoder=createRequire(import.meta.url)(join(dirname(process.execPath),'node_modules/npm/node_modules/qrcode-terminal/vendor/QRCode/index.js'));
  const qr=(authority)=>{
    const image=new Encoder(-1,0);
    image.addData('PRISME1 '+authority.toUpperCase()+' '+invite.toUpperCase());
    image.make();
    return image.modules;
  };
  await ctx.addInitScript(({first,second})=>{
    const tracks=[];
    window.scanTracks=tracks;
    // The Windows WebKit fixture has no media capture. Its canvas and QR decoder are still real.
    const synthetic=!HTMLCanvasElement.prototype.captureStream;
    if(synthetic){
      const video=HTMLVideoElement.prototype, draw=CanvasRenderingContext2D.prototype.drawImage;
      Object.defineProperties(video,{
        srcObject:{get(){return this.source??null;},set(stream){this.source=stream;}},
        videoWidth:{get(){return this.source?.canvas.width??0;}},
        videoHeight:{get(){return this.source?.canvas.height??0;}},readyState:{get(){return this.source?2:0;}},
      });
      CanvasRenderingContext2D.prototype.drawImage=function(source,...args){
        return draw.call(this,source instanceof HTMLVideoElement?source.srcObject.canvas:source,...args);
      };
    }
    const getUserMedia=async ()=>{
      if(window.deferCamera)await new Promise(resolve=>window.allowCamera=resolve);
      const canvas=document.createElement('canvas'), p=canvas.getContext('2d');
      canvas.width=640;canvas.height=480;
      const draw=document.createElement('canvas'), qr=draw.getContext('2d');
      const fake={readyState:'live',stop(){this.readyState='ended';}};
      const stream=synthetic?{canvas,getVideoTracks:()=>[fake],getTracks:()=>[fake]}:canvas.captureStream(12);
      const track=stream.getVideoTracks()[0];
      tracks.push(track);
      const timer=setInterval(()=>{
        if(track.readyState==='ended'){clearInterval(timer);return;}
        const bits=window.exactOrigin?second:first;
        draw.width=draw.height=(bits.length+8)*8;
        qr.fillStyle='#ebe5d9';qr.fillRect(0,0,draw.width,draw.height);
        qr.fillStyle='#332f2d';
        bits.forEach((row,y)=>row.forEach((dark,x)=>{if(dark)qr.fillRect((x+4)*8,(y+4)*8,8,8);}));
        // Camera view of a dim display, with off-centre aim, angle, smaller modules and blur.
        p.fillStyle='#9e9388';p.fillRect(0,0,640,480);
        p.save();p.translate(294,224);p.rotate(0.13);p.scale(1,0.86);
        p.filter='blur(0.6px)';p.drawImage(draw,-104,-104,208,208);p.restore();
      },60);
      return stream;
    };
    if(navigator.mediaDevices)navigator.mediaDevices.getUserMedia=getUserMedia;
    else Object.defineProperty(navigator,'mediaDevices',{value:{getUserMedia}});
  },{first:qr('https://unlike.fixture.ts.net:10443'),second:qr(origin)});
  const rust=await readFile(new URL('../../../src/mobile_studio.rs',import.meta.url),'utf8');
  const csp=/const CSP: &str = "([^"]+)";/.exec(rust)?.[1];
  assert.ok(csp,'The fixture must use the actual Studio CSP header');
  const files=await labAssets(true,{studio:true,csp});
  const calls=[],assets=[]; let reject=false;
  server.on('request',async (req,res)=>{
    const path=req.url.slice(1);
    const send=(status,headers,body)=>res.writeHead(status,headers).end(body);
    try {
      if(req.method==='POST'){
        // This must be a real browser Origin on the wire, not Playwright fulfilling the request.
        if(req.headers.origin!==origin||req.headers.referer||req.headers.cookie||req.headers.authorization)
          return send(403,{},'origin policy refused');
        let body='',size=0;for await(const chunk of req){
          if((size+=chunk.length)>96)return send(413,{},'fixture body too large');
          body+=chunk;
        }
        if(path!=='api/mobile/token-lab/v1/claim'||body!==JSON.stringify({invite})||
           req.headers['content-type']!=='application/json')return send(400,{},'unexpected request');
        calls.push(path);
        if(reject)return send(503,{},'fixture transport refusal');
        return send(202,{'content-type':'application/json','Prisme-Token':'c'.repeat(64)},
          JSON.stringify({version:1,state:'pending',code:'246810'}));
      }
      if(req.method!=='GET')return send(405,{},'fixture method refused');
      assets.push(path);
      const file=files.get(req.url);
      if(!file)return send(404,{},'fixture asset unavailable');
      send(200,path?file.headers:{...file.headers,'referrer-policy':'no-referrer'},file.bytes);
    }catch{send(404,{},'fixture asset unavailable');}
  });
  const page=await ctx.newPage();
  page.setDefaultTimeout(4500);
  await page.clock.install();
  await page.goto(origin);
  await page.locator('#lab-start').click();
  assert.ok(!(await page.locator('#invite').isVisible()),'Manual entry should not compete with scan');
  await page.getByRole('button',{name:'Enter invitation manually'}).click();
  assert.ok(await page.locator('#invite').isVisible());
  assert.ok(!assets.includes('vendor/qr-decoder.mjs'));
  assert.equal(await page.evaluate(()=>window.scanTracks.length),0);
  await page.getByRole('button',{name:'Scan invitation QR'}).click();
  await page.waitForFunction(()=>document.querySelector('video').readyState>=2);
  // A camera can be working without having read any eligible invitation.
  await page.waitForTimeout(500);
  await page.clock.fastForward(30050);
  await page.getByText(/No matching QR read/).waitFor();
  await page.waitForFunction(()=>scanTracks[0].readyState==='ended');
  assert.deepEqual(calls,[]);
  await page.evaluate(()=>{window.exactOrigin=window.deferCamera=true;});
  await page.getByRole('button',{name:'Scan invitation QR'}).click();
  await page.waitForFunction(()=>!!window.allowCamera);
  assert.match(await page.locator('#scan-note').textContent(),/Opening the camera/);
  await page.locator('#done').click();
  await page.locator('#lab-start').click();
  await page.getByRole('button',{name:'Scan invitation QR'}).waitFor();
  assert.ok(await page.getByRole('button',{name:'Scan invitation QR'}).isDisabled());
  await page.evaluate(()=>{window.deferCamera=false;window.allowCamera();});
  await page.waitForFunction(()=>scanTracks[1]?.readyState==='ended');
  assert.deepEqual(calls,[]);
  reject=true;
  await page.getByRole('button',{name:'Scan invitation QR'}).click();
  await page.locator('#pair-result[data-phase="unavailable"]').waitFor();
  assert.match(await page.locator('#pair-result').textContent(),/Invitation request.*HTTP 503/);
  reject=false;
  await page.getByRole('button',{name:'Enter invitation manually'}).click();
  await page.locator('#invite').fill(invite);
  await page.locator('#invite').press('Enter');
  await page.locator('#pair-result[data-phase="pending"]').waitFor();
  assert.match(await page.locator('#pair-result').textContent(),/Enter the six digits/);
  assert.match(await page.locator('#pair-code').textContent(),/246810/);
  assert.deepEqual(calls,Array(2).fill('api/mobile/token-lab/v1/claim'));
  assert.ok(await page.evaluate(()=>scanTracks.length===3&&scanTracks.every(track=>track.readyState==='ended')&&
    !localStorage.length&&!sessionStorage.length&&!location.hash&&!document.querySelector('video').srcObject));
  assert.equal((await ctx.cookies()).length,0);
  await page.reload();
  await page.locator('#lab-start').waitFor();
  assert.equal(calls.length,2);
});
