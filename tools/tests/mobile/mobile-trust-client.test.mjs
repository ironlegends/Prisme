import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {createRequire} from 'node:module';
import {dirname,join} from 'node:path';
import test from 'node:test';
import {pathToFileURL} from 'node:url';

// Offline UI checks. The separate wire suite verifies real grants and WebAuthn.
const origin='https://trust.fixture.invalid', key='prisme-trust-grant';
const old='ab000000-0000-4000-8000-000000000001', pending='ab000000-0000-4000-8000-000000000002';
const invite='abcd1234'.repeat(8), asset=file=>readFile(new URL('../../../mobile/'+file,import.meta.url));
const pw=process.env.PRISME_MOBILE_LAB_PLAYWRIGHT??(process.env.APPDATA&&join(process.env.APPDATA,'npm/node_modules/playwright/index.mjs'));
const engine=process.env.PRISME_MOBILE_QR_ENGINE??'webkit';

test('trusted phone pairing', {skip:!pw}, async t=>{
  const Encoder=createRequire(import.meta.url)(join(dirname(process.execPath),process.platform==='win32'?'':'../lib','node_modules/npm/node_modules/qrcode-terminal/vendor/QRCode/index.js'));
  const qr=new Encoder(-1,0);
  qr.addData('PRISME1 '+origin.toUpperCase()+' '+invite.toUpperCase());
  qr.make();
  const html=(await asset('index.html')).toString().replace("connect-src 'none'","connect-src 'self'")
    .replace(/<link rel="manifest"[^>]*>/,'').replace('src="preview.mjs"','src="trust-client.mjs"');
  const browser=await (await import(pathToFileURL(pw).href))[engine].launch({headless:true});
  t.after(()=>browser.close());
  async function phone(t,width,{locale='en-US',supported=true,retry=false,switched=false}={}){
    const page=await browser.newPage({locale,viewport:{width,height:700},isMobile:true,hasTouch:true,serviceWorkers:'block'});
    t.after(()=>page.close());
    page.setDefaultTimeout(3000);
    const calls=[];
    await page.route('**/*',async route=>{
      const request=route.request(),url=new URL(request.url()),path=url.pathname;
      if(url.origin!==origin)return route.abort();
      if(path==='/')return route.fulfill({contentType:'text/html',body:html});
      if(['/preview.css','/prisme.svg','/trust-client.mjs','/studio-remote.mjs','/scan-invitation.mjs','/vendor/qr-decoder.mjs'].includes(path)){
        return route.fulfill({contentType:path.endsWith('.mjs')?'text/javascript':path.endsWith('.css')?'text/css':'image/svg+xml',body:await asset(path.slice(1))});
      }
      if(!path.startsWith('/api/trust/v1/')||request.method()!=='POST')return route.abort();
      const op=path.split('/').pop(),data=request.postDataJSON();
      calls.push({op,data});
      const respond=(json,status=200,proof)=>route.fulfill({status,json,headers:proof?{'Prisme-Token':proof.repeat(64)}:{}});
      switch(op){
        case 'claim':return respond({code:'012345'},200,'a');
        case 'confirm':return retry&&calls.filter(c=>c.op==='confirm').length===1?respond({},202):respond({},200,'b');
        case 'enroll':return retry&&calls.filter(c=>c.op==='enroll').length===1?respond({},503):respond({id:pending,options:{publicKey:{}}});
        case 'register':return respond({},202);
        case 'begin':return respond({ceremony:'test',options:{publicKey:{}}});
        case 'finish':return !switched&&calls.filter(c=>c.op==='finish').length===1?respond({},401):
          respond({state:'trusted',access:'read',readForMs:60000},200,'c');
        case 'read':return respond({status:{target:switched?'studio':undefined,output:'preview',scene:1,brightness:5,paused:false}});
        case 'effects':return respond({effects:[]});
        case 'leave':return respond({});
        default:return route.abort();
      }
    });
    await page.addInitScript(({key,old,bits,supported})=>{
      if(!localStorage.getItem(key))localStorage.setItem(key,old);
      if(!supported){Object.defineProperty(window,'PublicKeyCredential',{value:undefined});return;}
      class Credential {
        static parseCreationOptionsFromJSON(value){return value;}
        static parseRequestOptionsFromJSON(value){return value;}
        toJSON(){return {};}
      }
      Object.defineProperty(window,'PublicKeyCredential',{value:Credential});
      Object.defineProperty(navigator,'credentials',{value:{get:async()=>new Credential(),create:async()=>new Credential()}});
      // Supply pixels at the video boundary. The production scanner checks the origin and decodes the image.
      const frame=document.createElement('canvas'),size=bits.length+8;
      frame.width=frame.height=size*8;
      const ctx=frame.getContext('2d');
      ctx.fillStyle='white';ctx.fillRect(0,0,frame.width,frame.height);ctx.fillStyle='black';
      bits.forEach((row,y)=>row.forEach((dark,x)=>{if(dark)ctx.fillRect((x+4)*8,(y+4)*8,8,8);}));
      const draw=CanvasRenderingContext2D.prototype.drawImage;
      CanvasRenderingContext2D.prototype.drawImage=function(image,...args){
        return draw.call(this,image instanceof HTMLVideoElement?frame:image,...args);
      };
      Object.defineProperties(HTMLVideoElement.prototype,{
        srcObject:{writable:true,value:null},videoWidth:{value:frame.width},videoHeight:{value:frame.height},readyState:{get(){return window.ready?2:0;}},
      });
      Object.defineProperty(navigator,'mediaDevices',{value:{async getUserMedia(){
        if(!window.granted)throw new DOMException('Denied','NotAllowedError');
        return {getTracks:()=>[{stop(){window.stopped=true;}}]};
      }}});
    },{key,old,bits:qr.modules,supported});
    await page.goto(origin);
    await page.locator('#lab-panel').waitFor();
    const click=name=>page.getByRole('button',{name,exact:true}).click();
    const stored=()=>page.evaluate(()=>Object.entries(localStorage));
    return {page,click,calls,stored};
  }
  for(const width of [320,390]){
    await t.test('camera refusal, manual entry and QR at '+width,async t=>{
      const {page,click,calls}=await phone(t,width);
      await click('Add approved phone');
      await click('Scan invitation QR');
      await page.locator('#lab-message').filter({hasText:/^Camera unavailable/}).waitFor();
      const input=page.getByLabel('Invitation from Prisme');
      assert.ok(await input.isEnabled());
      assert.ok(await input.evaluate(el=>parseFloat(getComputedStyle(el).fontSize)>=16&&el.getBoundingClientRect().height>=44));
      assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
      await input.fill(invite);await click('Use invitation');
      await page.getByText(/012345/).waitFor();
      await click('Cancel enrollment');await click('Add approved phone');
      await page.evaluate(()=>window.granted=true);
      await click('Scan invitation QR');
      const video=page.locator('#lab-panel video');
      await video.waitFor();
      assert.ok(await video.evaluate(el=>el.playsInline&&el.muted&&el.getBoundingClientRect().right<=innerWidth));
      await page.evaluate(()=>window.ready=true);
      await page.getByText(/012345/).waitFor();
      assert.equal(await page.evaluate(()=>window.stopped),true);
      assert.deepEqual(calls,Array(2).fill({op:'claim',data:{invite}}));
    });
  }
  for(const denied of [false,true]){
    await t.test('pending grant, refusal, cancellation and reconnect with storage '+(denied?'blocked':'enabled'),async t=>{
      const {page,click,stored,calls}=await phone(t,320);
      const grant=page.getByLabel('Approved grant ID');
      if(denied)await page.evaluate(()=>Storage.prototype.setItem=()=>{throw new DOMException('Full','QuotaExceededError');});
      async function enroll(){
        await click('Add approved phone');
        await page.getByLabel('Invitation from Prisme').fill(invite);
        await click('Use invitation');await click('The code was confirmed on the PC');
        await click('Create passkey');
        await page.getByText(/^Approve this phone on the PC/).first().waitFor();
        const snapshot=Object.fromEntries(await stored());
        assert.equal(snapshot[key],old);
        assert.equal(snapshot[key+'-pending'],denied?undefined:pending);
        assert.equal(await grant.inputValue(),old);
      }
      await enroll();
      await click('Sign in with passkey');
      await page.locator('#lab-message').filter({hasText:/Request not confirmed/}).waitFor();
      assert.equal(Object.fromEntries(await stored())[key],old);
      await click('Cancel enrollment');
      assert.deepEqual(await stored(),[[key,old]]);
      assert.equal(await grant.inputValue(),old);
      await enroll();
      if(!denied){
        await page.reload();
        await page.getByText(/^Approve this phone on the PC/).first().waitFor();
      }
      await click('Sign in with passkey');
      await page.locator('#remote-refresh').waitFor();
      assert.deepEqual(calls.filter(c=>c.op==='begin').map(c=>c.data.id),[pending,pending]);
      assert.deepEqual(await stored(),[[key,denied?old:pending]]);
      if(denied)await page.locator('#remote-command').filter({hasText:/not saved/}).waitFor();
      await page.locator('#remote-disconnect').click();
      assert.equal(await grant.inputValue(),pending);
      await page.reload();
      assert.equal(await grant.inputValue(),denied?old:pending);
    });
  }
  await t.test('a stale preview tab cannot replace the approved phone with a Studio grant',async t=>{
    const {page,click,stored,calls}=await phone(t,390,{switched:true});
    await page.getByLabel('Approved grant ID').fill(pending);
    await click('Sign in with passkey');
    await page.locator('#lab-message').filter({hasText:/not confirmed/}).waitFor();
    assert.deepEqual(await stored(),[[key,old]]);
    assert.equal(await page.locator('#remote-dashboard').isVisible(),false);
    assert.deepEqual(calls.map(c=>c.op),['begin','finish','read']);
  });
  await t.test('French, wait for comparison and retry a failed preparation without another claim',async t=>{
    const {page,click,calls,stored}=await phone(t,320,{locale:'fr-CA',retry:true});
    await click('Ajouter ce téléphone');
    await page.getByLabel('Invitation de Prisme').fill(invite);
    await click('Utiliser l’invitation');
    await click('J’ai confirmé le code sur le PC');
    await page.locator('#lab-message').filter({hasText:/En attente/}).waitFor();
    assert.deepEqual(calls.map(c=>c.op),['claim','confirm']);
    await click('J’ai confirmé le code sur le PC');
    await click('Préparer la clé d’accès');
    await page.getByRole('button',{name:'Créer la clé d’accès'}).waitFor();
    assert.deepEqual(calls.map(c=>c.op),['claim','confirm','confirm','enroll','enroll']);
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
    await click('Annuler l’ajout');
    assert.deepEqual(await stored(),[[key,old]]);
  });
  await t.test('French, WebAuthn missing, no enrollment request',async t=>{
    const {page,calls}=await phone(t,320,{locale:'fr-CA',supported:false});
    assert.match(await page.locator('#lab-message').textContent(),/clé d’accès/);
    assert.ok(await page.locator('#lab-start').isDisabled());
    assert.ok(await page.getByRole('button',{name:'Ajouter ce téléphone'}).isDisabled());
    assert.deepEqual(calls,[]);
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
  });
});
