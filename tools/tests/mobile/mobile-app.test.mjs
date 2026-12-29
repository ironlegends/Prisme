import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {createRequire} from 'node:module';
import {dirname,join} from 'node:path';
import test from 'node:test';
import {pathToFileURL} from 'node:url';
import {fakePc,OTHER,PHONE} from './mobile-app-fixture.mjs';

// Offline phone app checks with the PC content security policy. The wire suite checks real grants.
const origin='https://app.fixture.invalid', NIL='00000000-0000-0000-0000-000000000000', invite='abcd1234'.repeat(8);
const file=name=>readFile(new URL('../../../'+name,import.meta.url));
const pw=process.env.PRISME_MOBILE_LAB_PLAYWRIGHT??(process.env.APPDATA&&join(process.env.APPDATA,'npm/node_modules/playwright/index.mjs'));
const engine=process.env.PRISME_MOBILE_QR_ENGINE??'webkit';
const TYPE={html:'text/html; charset=utf-8',css:'text/css',mjs:'text/javascript',svg:'image/svg+xml',png:'image/png',webmanifest:'application/manifest+json'};
const COOKIE='__Secure-PrismeLights=ab.fixture';

test('phone app', {skip:!pw}, async t=>{
  const studio=String(await file('src/mobile_studio.rs')), csp=/const CSP: &str = "([^"]+)"/.exec(studio)[1];
  // Files without a Prisme route return 404 here too. Exclude routes from the legacy controller.
  const routes=/fn shared_asset[^]*?\n}/.exec(studio)[0]+await file('src/mobile_trust/server.rs');
  const Encoder=createRequire(import.meta.url)(join(dirname(process.execPath),process.platform==='win32'?'':'../lib','node_modules/npm/node_modules/qrcode-terminal/vendor/QRCode/index.js'));
  const qr=new Encoder(-1,0);
  qr.addData('PRISME1 '+origin.toUpperCase()+' '+invite.toUpperCase());
  qr.make();
  const browser=await (await import(pathToFileURL(pw).href))[engine].launch({headless:true});
  t.after(()=>browser.close());

  // `saved` supplies a stored session. `on` can respond in place of the simulated PC.
  async function phone(t,{width=390,height=760,locale='fr-CA',saved=true,store={},on,userAgent,reducedMotion='reduce'}={}){
    const context=await browser.newContext({locale,userAgent,reducedMotion,viewport:{width,height},isMobile:true,hasTouch:true,serviceWorkers:'block'});
    t.after(()=>context.close());
    const page=await context.newPage(), pc=fakePc(), errors=[];
    page.setDefaultTimeout(4000);
    page.on('pageerror',error=>errors.push(error.message));
    t.after(()=>assert.deepEqual(errors,[]));
    const cookie=()=>({'Set-Cookie':COOKIE+'; Secure; HttpOnly; SameSite=Strict; Path=/api/trust/v1/lights'});
    if(saved)await context.addCookies([{name:COOKIE.split('=')[0],value:'ab.fixture',domain:'app.fixture.invalid',path:'/api/trust/v1/lights',secure:true,httpOnly:true,sameSite:'Strict'}]);
    await page.route('**/*',async route=>{
      const request=route.request(), url=new URL(request.url()), path=url.pathname;
      if(url.origin!==origin)return route.abort();
      if(!path.startsWith('/api/trust/v1/')){
        if(!routes.includes(`"${path}"`))return route.fulfill({status:404,body:''});
        const name=path==='/'?'app.html':path.slice(1);
        try{return route.fulfill({contentType:TYPE[name.split('.').pop()],headers:{'Content-Security-Policy':csp},body:await file('mobile/'+name)});}
        catch{return route.fulfill({status:404,body:''});}
      }
      const op=path.slice('/api/trust/v1/'.length), body=request.postDataJSON(), headers=await request.allHeaders();
      pc.calls.push({op,body,bearer:headers.authorization});
      const send=(status,json,headers={})=>route.fulfill({status,json,headers});
      const proof=c=>({'Prisme-Token':c.repeat(64)});
      if(await on?.({op,body,send,proof,pc,cookie}))return;
      const known=(await context.cookies(origin+'/api/trust/v1/lights')).length>0||headers.authorization;
      if(op==='lights'||op==='lights/app')return known?send(...pc.answer(op,body)):send(401,{});
      if(op==='lights/leave'){await context.clearCookies();return send(200,{});}
      if(op==='claim')return send(202,{code:'012345',expiresInMs:120000},proof('a'));
      if(op==='confirm')return send(200,{},proof('b'));
      if(op==='enroll')return send(200,{id:PHONE,options:{publicKey:{}}});
      if(op==='register')return send(202,{});
      // Like the PC, return the ID only when a device lookup was necessary.
      if(op==='begin')return send(200,{...(body.id===NIL&&{id:PHONE}),ceremony:'test',options:{publicKey:{}}});
      if(op==='finish')return send(200,{id:body.id,state:'trusted',access:'lighting',remembered:true},cookie());
      return route.abort();
    });
    await page.addInitScript(({store,bits})=>{
      if(!sessionStorage.getItem('ready')){for(const [k,v] of Object.entries(store))localStorage.setItem(k,v);sessionStorage.setItem('ready','1');}
      class Credential{static parseCreationOptionsFromJSON(v){return v;}static parseRequestOptionsFromJSON(v){return v;}toJSON(){return {};}}
      Object.defineProperty(window,'PublicKeyCredential',{value:Credential});
      Object.defineProperty(navigator,'maxTouchPoints',{value:5});
      Object.defineProperty(navigator,'credentials',{value:{get:async()=>new Credential(),create:async()=>new Credential()}});
      // Supply an image in place of the camera. The real reader checks the origin and decodes the QR code.
      const frame=document.createElement('canvas'), size=bits.length+8;
      frame.width=frame.height=size*8;
      const ctx=frame.getContext('2d');
      ctx.fillStyle='white';ctx.fillRect(0,0,frame.width,frame.height);ctx.fillStyle='black';
      bits.forEach((row,y)=>row.forEach((dark,x)=>{if(dark)ctx.fillRect((x+4)*8,(y+4)*8,8,8);}));
      const draw=CanvasRenderingContext2D.prototype.drawImage;
      CanvasRenderingContext2D.prototype.drawImage=function(image,...args){return draw.call(this,image instanceof HTMLVideoElement?frame:image,...args);};
      Object.defineProperties(HTMLVideoElement.prototype,{srcObject:{writable:true,value:null},videoWidth:{value:frame.width},videoHeight:{value:frame.height},readyState:{value:2}});
      Object.defineProperty(navigator,'mediaDevices',{value:{async getUserMedia(){
        if(!window.granted)throw new DOMException('Denied','NotAllowedError');
        return {getTracks:()=>[{stop(){window.stopped=true;}}]};
      }}});
    },{store,bits:qr.modules});
    await page.goto(origin);
    const tap=(name,role='button')=>page.getByRole(role,{name,exact:true}).first().click();
    const sent=kind=>pc.calls.filter(c=>c.body.do?.kind===kind).map(c=>c.body.do);
    const fits=()=>page.evaluate(()=>[...document.querySelectorAll('.scr.act,.sheet.on')].every(e=>e.scrollWidth<=e.clientWidth)&&document.documentElement.scrollWidth<=innerWidth);
    return {page,pc,tap,sent,fits};
  }

  await t.test('RGB previews produce identical bytes with and without direct decoding',async t=>{
    const {page}=await phone(t);
    const result=await page.evaluate(async()=>{
      const {Reel}=await import('/app-kit.mjs');
      const meta={w:1,h:1,count:2,step:.2}, read=()=>[...new Reel(meta,'AH///4AA').px];
      const native=Uint8Array.fromBase64, decode=window.atob;
      try{
        if(native)window.atob=()=>{throw Error('Unexpected intermediate string conversion');};
        const direct=read();
        window.atob=decode;
        const errors=()=>['!', 'AA=='].map(data=>{
          try{new Reel(meta,data);}catch(error){return [error.name,error.message];}
        });
        const directErrors=errors();
        Uint8Array.fromBase64=undefined;
        return {direct,fallback:read(),directErrors,fallbackErrors:errors()};
      }finally{
        window.atob=decode;
        Uint8Array.fromBase64=native;
      }
    });
    const expected=[0,127,255,255,128,0];
    assert.deepEqual(result.direct,expected);
    assert.deepEqual(result.fallback,expected);
    assert.deepEqual(result.directErrors,result.fallbackErrors);
    assert.equal(result.directErrors[0][0],'InvalidCharacterError');
    assert.equal(result.directErrors[1][1],'Invalid frames');
  });

  await t.test('resume without Face ID and check that each screen fits the viewport',async t=>{
    for(const [width,height] of [[320,568],[390,844],[820,1180]]){
      const {page,pc,tap,fits}=await phone(t,{width,height});
      await page.getByRole('heading',{name:'Aurore boréale'}).waitFor();
      assert.equal(pc.calls[0].body.id,NIL);
      assert.ok(!pc.calls.some(c=>c.op==='begin'));
      assert.ok(await fits(),'studio '+width);
      const nav=page.getByRole('navigation');
      for(const [name,wanted] of [['Effets','Ambiance écran'],['Appareils','Synchronisé'],['Système','Processeur'],['Plus','Téléphones de confiance']]){
        await nav.getByRole('button',{name}).click();
        await page.getByText(wanted).first().waitFor();
        assert.ok(await fits(),name+' '+width);
      }
      for(const [name,wanted] of [[/^Automatismes/,'Fin de journée'],[/^Téléphones de confiance/,'iPad'],[/^Appairer/,'Ajouter un autre appareil']]){
        await page.getByRole('button',{name}).click();
        await page.getByText(wanted).first().waitFor();
        assert.ok(await fits(),name+' '+width);
        await page.keyboard.press('Escape');
      }
    }
  });

  await t.test('retry a rejected gesture once the pending change completes without sending duplicates',async t=>{
    let busy=2;
    const {page,pc,tap}=await phone(t,{on:({op,body,send})=>op==='lights'&&'on' in body&&busy-->0?send(409,{}).then(()=>true):false});
    await page.getByRole('navigation').getByRole('button',{name:'Appareils'}).click();
    const all=page.getByRole('switch',{name:'Tout l’éclairage'});
    await all.click();
    await page.getByRole('switch',{name:'Tout l’éclairage',checked:false}).waitFor();
    await page.getByText('Pris en charge par le PC').waitFor();
    assert.deepEqual(pc.calls.filter(c=>'on' in c.body).map(c=>c.body.on),[false,false,false]);
    assert.equal(pc.state.on,false);
    assert.ok(await page.getByText('Indisponible. Connecte OpenRGB sur le PC.').isVisible());
    assert.ok(await page.getByRole('switch',{name:'Carte graphique'}).isDisabled());
  });

  await t.test('adjust a multi-zone device as a whole or by zone',async t=>{
    const {page,pc,tap,fits}=await phone(t,{width:320});
    await page.getByRole('navigation').getByRole('button',{name:'Appareils'}).click();
    await page.getByText('3 zones · 36 LED').waitFor();
    assert.equal(await page.getByText('Wi-Fi · 1 zone').count(),1);
    await page.getByRole('switch',{name:'Ventilateurs'}).click();
    await page.getByRole('switch',{name:'Ventilateurs',checked:false}).waitFor();
    await page.getByRole('button',{name:/^Ventilateurs/}).click();
    const sheet=page.locator('#b-appareil');
    await sheet.getByRole('button',{name:'2',exact:true}).click();
    await page.getByRole('heading',{name:'Ventilateurs · 2'}).waitFor();
    assert.ok(await fits());
    await sheet.getByRole('switch').click();
    await sheet.getByRole('switch',{checked:true}).waitFor();
    await page.keyboard.press('Escape');
    await page.getByText('1 sur 3').waitFor();
    assert.deepEqual(pc.calls.filter(c=>'on' in c.body).map(c=>[c.body.device,c.body.on]),[['argb',false],['argb2',true]]);
  });

  await t.test('handle a stale ID and a busy PC after passkey use, then sign out',async t=>{
    let busy=0;
    const {page,pc,tap}=await phone(t,{saved:false,store:{'prisme-trust-lights-grant':OTHER},on:({op,body,send})=>{
      if(op==='finish')busy=1;
      const code=op==='begin'&&body.id===OTHER?401:op==='lights'&&busy-->0?409:0;
      return code&&send(code,{}).then(()=>true);
    }});
    await tap('Utiliser ma clé d’accès');
    // Use the passkey once and wait for the PC without prompting again.
    await page.getByText('PC inaccessible. Nouvelle tentative…').waitFor();
    await page.getByRole('heading',{name:'Aurore boréale'}).waitFor();
    assert.deepEqual(pc.calls.filter(c=>c.op!=='lights/app').slice(0,6).map(c=>[c.op,c.body.id]),[['lights',NIL],['begin',OTHER],['begin',NIL],['finish',PHONE],['lights',NIL],['lights',NIL]]);
    assert.equal(await page.evaluate(()=>localStorage.getItem('prisme-trust-lights-grant')),PHONE);
    await page.reload();
    await page.getByRole('heading',{name:'Aurore boréale'}).waitFor();
    await page.getByRole('button',{name:'Studio PC'}).click();
    await tap('Quitter cette session');
    await page.getByText('Déconnecté').waitFor();
    assert.ok(pc.calls.some(c=>c.op==='lights/leave'));
  });

  await t.test('pair after camera denial, scan the QR code, wait for the PC, create a passkey and get approval',async t=>{
    let waits=1;
    // Safari on iPad identifies itself as a Mac.
    const {page,pc,tap}=await phone(t,{saved:false,width:320,height:568,userAgent:'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)',on:({op,send})=>op==='confirm'&&waits-->0?send(202,{}).then(()=>true):false});
    await tap('Associer ce téléphone');
    await tap('Scanner le QR');
    await page.getByText('Caméra indisponible. Saisis l’invitation ci-dessous.').waitFor();
    assert.ok(await page.getByLabel('Invitation à usage unique').isVisible());
    await page.evaluate(()=>{window.granted=true;});
    await tap('Scanner le QR');
    await page.getByRole('heading',{name:'Saisis ce code sur le PC'}).waitFor();
    assert.ok(await page.evaluate(()=>window.stopped));
    assert.deepEqual(pc.calls.find(c=>c.op==='claim').body,{invite});
    assert.equal(await page.locator('.code').textContent(),'012345');
    await tap('J’ai saisi le code sur le PC');
    await page.getByText('En attente de ta confirmation sur le PC.').waitFor();
    await tap('J’ai saisi le code sur le PC');
    await tap('Créer la clé d’accès');
    await page.getByRole('heading',{name:'Approuve sur le PC'}).waitFor();
    assert.deepEqual(pc.calls.find(c=>c.op==='enroll').body,{name:'iPad'});
    assert.equal(await page.evaluate(()=>localStorage.getItem('prisme-trust-lights-grant-pending')),PHONE);
    await page.reload();
    await page.getByText('Approuve ce téléphone sur le PC, puis connecte-toi.').waitFor();
    await tap('Utiliser ma clé d’accès');
    await page.getByRole('heading',{name:'Téléphone approuvé'}).waitFor();
    assert.equal(await page.evaluate(()=>localStorage.getItem('prisme-trust-lights-grant-pending')),null);
    await tap('Ouvrir le studio');
    await page.getByRole('heading',{name:'Aurore boréale'}).waitFor();
  });

  await t.test('pair again, replace the old passkey and show one message per failure',async t=>{
    let status=401;
    const {page,pc,tap}=await phone(t,{userAgent:'Mozilla/5.0 (iPhone; CPU iPhone OS 18_5 like Mac OS X)',on:({op,send})=>op==='register'?send(status,{}).then(()=>true):false});
    await tap('Plus');
    await page.locator('[data-v=pair]').click();
    await tap('Réassocier ce téléphone');
    await page.getByText('Saisir l’invitation à la main').click();
    await page.getByLabel('Invitation à usage unique').fill(invite);
    await tap('Utiliser l’invitation');
    await tap('J’ai saisi le code sur le PC');
    await page.getByRole('heading',{name:'Crée ta clé d’accès'}).waitFor();
    assert.deepEqual(pc.calls.slice(-2).map(c=>[c.op,c.body.do||c.body]),[['lights/app',{kind:'relink'}],['enroll',{name:'iPhone'}]]);
    const create=async text=>{await tap('Créer la clé d’accès');await page.getByText(text).waitFor();};
    const registered=()=>pc.calls.filter(c=>c.op==='register').length;
    await create('Délai dépassé ou invitation annulée.');
    status=400;
    await create('Demande non confirmée.');
    await page.evaluate(()=>{navigator.credentials.create=async()=>{throw new DOMException('','InvalidStateError');};});
    await create('Ce téléphone a déjà une clé pour ce PC.');
    await page.evaluate(()=>{const now=Date.now;Date.now=()=>now()+60000;});
    await create('Délai dépassé ou invitation annulée.');
    assert.equal(registered(),2);
    await tap('Annuler');
    await page.getByRole('heading',{name:'Plus',exact:true}).waitFor();
  });

  await t.test('enter an invitation manually and cancel',async t=>{
    const {page,pc,tap}=await phone(t,{saved:false});
    await tap('Associer ce téléphone');
    await page.getByText('Saisir l’invitation à la main').click();
    await page.getByLabel('Invitation à usage unique').fill('faux');
    await tap('Utiliser l’invitation');
    await page.getByText('Invitation non reconnue. Vérifie-la et réessaie.').waitFor();
    assert.ok(!pc.calls.some(c=>c.op==='claim'));
    await page.getByLabel('Invitation à usage unique').fill(invite.match(/.{8}/g).join(' ').toUpperCase());
    await tap('Utiliser l’invitation');
    await page.getByRole('heading',{name:'Saisis ce code sur le PC'}).waitFor();
    await tap('Annuler');
    await page.getByRole('button',{name:'Associer ce téléphone'}).waitFor();
  });

  await t.test('a read-only grant limits session duration and disables controls',async t=>{
    const {page,pc,tap}=await phone(t,{saved:false,on:({op,send,proof,pc})=>{
      pc.state.writable=false;
      if(op==='begin')return send(200,{id:NIL,ceremony:'test',options:{publicKey:{}}}).then(()=>true);
      return op==='finish'?send(200,{id:PHONE,state:'trusted',access:'read',readForMs:4000},proof('c')).then(()=>true):false;
    }});
    await tap('Utiliser ma clé d’accès');
    await page.getByRole('heading',{name:'Aurore boréale'}).waitFor();
    assert.ok(await page.getByText('Lecture seule').first().isVisible());
    assert.ok(await page.getByRole('slider',{name:'Luminosité globale'}).isDisabled());
    const read=pc.calls.filter(c=>c.op==='lights').at(-1);
    assert.equal(read.body.id,PHONE);
    assert.equal(read.bearer,'Bearer '+'c'.repeat(64));
    await tap('Plus');
    await page.getByRole('button',{name:/^Automatismes/}).click();
    await page.getByText('Fin de journée').waitFor();
    assert.deepEqual(await page.locator('#s-automatismes [data-w]:enabled').count(),0);
    await page.getByText('Session terminée. Reconnecte-toi.').waitFor();
  });

  await t.test('find, play and adjust an effect',async t=>{
    const {page,pc,tap,sent}=await phone(t);
    await page.getByRole('navigation').getByRole('button',{name:'Effets'}).click();
    await page.getByRole('searchbox').fill('degrade');
    await page.locator('#fxg').getByRole('button',{name:/Dégradé/}).click();
    await page.getByRole('heading',{name:'Dégradé'}).waitFor();
    await tap('Lire et régler');
    await page.getByRole('heading',{name:'Réglages de l’effet'}).waitFor();
    await page.getByRole('button',{name:'Verticale'}).waitFor();
    assert.equal(await page.getByRole('slider',{name:'Vitesse'}).count(),0);
    await tap('Couleur B #f62e0a');
    await tap('Verticale');
    await tap('Glace');
    await page.getByRole('button',{name:'Glace',pressed:true}).waitFor();
    await page.waitForFunction(()=>document.getElementById('toast').classList.contains('ok'));
    assert.deepEqual(sent('effect'),[{kind:'effect',scene:3}]);
    assert.deepEqual(sent('color'),[{kind:'color',slot:1,value:'#f62e0a'}]);
    assert.deepEqual(sent('orientation'),[{kind:'orientation',vertical:true}]);
    assert.deepEqual(pc.state.look.colors,['#92e1ff','#ef8ecb']);
    await page.keyboard.press('Escape');
    const slider=page.getByRole('slider',{name:'Luminosité globale'});
    await slider.scrollIntoViewIfNeeded();
    // A touch on the thumb must reach the slider.
    assert.equal(await page.evaluate(()=>{const r=document.querySelector('#briR .th').getBoundingClientRect();return document.elementFromPoint(r.x+r.width/2,r.y+r.height/2).id;}),'bri');
    await slider.focus();
    await slider.press('ArrowLeft');
    await slider.press('ArrowLeft');
    await page.waitForFunction(()=>document.getElementById('toast').textContent==='Pris en charge par le PC');
    assert.equal(pc.state.brightness,78);
  });

  await t.test('create, copy, rename, replace, remove and play profiles in sequence',async t=>{
    const {page,pc,tap,sent,fits}=await phone(t,{width:320});
    const open=async name=>{await tap(`Modifier le profil ${name}`);await page.getByRole('heading',{name,exact:true}).waitFor();};
    const save=async(button,name,done)=>{await page.getByRole('textbox',{name:'Nom'}).fill(name);assert.ok(await fits());await tap(button);await page.getByText(done).waitFor();};
    await tap('Tout voir');
    await page.getByRole('button',{name:/^Ambiance en cours/}).click();
    await page.getByRole('textbox',{name:'Nom'}).fill('  ');
    assert.ok(await page.getByRole('button',{name:'Enregistrer',exact:true}).isDisabled());
    await save('Enregistrer','Mer','Profil Mer enregistré');
    await open('Mer');
    assert.ok(await page.getByRole('button',{name:/^Remplacer par/}).isDisabled());
    await page.keyboard.press('Escape');
    await open('Soirée');
    assert.ok(await fits());
    await tap('Dupliquer');
    assert.equal(await page.getByRole('textbox',{name:'Nom'}).inputValue(),'Soirée 2');
    await save('Créer la copie','Nuit','Profil Nuit enregistré');
    await open('Nuit');
    await page.getByRole('switch',{name:/^Dans la lecture automatique/}).click();
    await page.getByRole('switch',{name:/^Dans la lecture automatique/,checked:false}).waitFor();
    await page.keyboard.press('Escape');
    await open('Jeu');
    await tap('Renommer');
    await save('Renommer','Arcade','Profil renommé « Arcade »');
    await open('Soirée');
    await page.getByRole('button',{name:/^Remplacer par/}).click();
    await page.getByText('Utilisé par : Fin de journée.').waitFor();
    assert.ok(await fits());
    await tap('Garder');
    await tap('Retirer ce profil');
    await page.getByText('Prisme démarrera avec son aperçu d’origine.').waitFor();
    // The PC changes the profile during confirmation. Keep it and refresh the list.
    Object.assign(pc.profiles[0],{was:'pc',name:'Veille'});
    await tap('Retirer');
    await page.getByText('Ce profil vient de changer sur le PC.').waitFor();
    await open('Veille');
    await tap('Retirer ce profil');
    await tap('Retirer');
    await page.getByText('Profil Veille retiré').waitFor();
    assert.deepEqual(pc.profiles.map(p=>p.name),['Mer','Nuit','Arcade']);
    assert.deepEqual(sent('library').map(d=>[d.of?.slot,d.edit.kind]),[[undefined,'new'],[0,'new'],[2,'include'],[4,'rename'],[0,'remove'],[0,'remove']]);
    await page.getByText('Toutes les 37 s').waitFor();
    const every=page.getByRole('slider',{name:'Intervalle'});
    await every.focus();
    await every.press('ArrowRight');
    await page.getByText('Toutes les 1 min').waitFor();
    await tap('Lire les profils');
    await page.getByText('En marche').waitFor();
    pc.profiles.length=0;
    await tap('Arrêter la lecture');
    await tap('Lecture');
    await page.getByText('« Lecture » appliqué, pas encore enregistré').waitFor();
    assert.deepEqual(sent('library').slice(6).map(d=>d.edit),[{kind:'every',seconds:60},{kind:'play',on:true},{kind:'play',on:false},{kind:'example',index:1}]);
  });

  await t.test('refresh stale cooling data and show the reason returned by the PC',async t=>{
    const {page,pc,tap,sent}=await phone(t);
    await page.getByRole('navigation').getByRole('button',{name:'Système'}).click();
    await tap('Cooling');
    await page.getByRole('button',{name:/^Pompe/}).click();
    pc.system.cooling.base='00000000000000aa';
    await tap('Manuel');
    await page.getByText('Appliqué par le moteur').waitFor();
    assert.deepEqual(sent('cooling').map(d=>d.change),Array(sent('cooling').length).fill({kind:'manual',output:3,value:31}));
    assert.equal(sent('cooling').at(-1).base,'00000000000000aa');
    assert.equal(await page.getByRole('slider',{name:'Consigne de la sortie'}).getAttribute('min'),'30');
    pc.refuse='Contrôle indisponible.';
    await tap('Auto');
    await page.getByText('Contrôle indisponible.').waitFor();
    // The PC translates each reason into the language specified in the request.
    assert.ok(pc.calls.every(c=>c.body.lang==='fr-CA'));
  });

  await t.test('drag a curve point, apply, undo and keep the local curve after a conflict',async t=>{
    let lose=false;
    const {page,pc,tap,sent,fits}=await phone(t,{width:320,on:({op,body,send,pc})=>lose&&body.do?.kind==='cooling'?(lose=false,pc.answer(op,body),send(409,{}).then(()=>true)):false});
    const groups=pc.system.cooling.curves, old=groups[0].points, speed=page.locator('#cvY'), where=page.locator('#cvX');
    const drag=async(n,x,y)=>{
      const r=await page.locator('.pt .dot').nth(n).boundingBox(), a=r.x+r.width/2, b=r.y+r.height/2;
      await page.mouse.move(a,b);await page.mouse.down();await page.mouse.move(a+x,b+y,{steps:5});await page.mouse.up();
    };
    const open=async name=>{await page.getByRole('button',{name:'Modifier la courbe '+name}).click();await page.getByRole('heading',{name:'Courbe '+name}).waitFor();};
    await page.getByRole('navigation').getByRole('button',{name:'Système'}).click();
    await tap('Cooling');
    assert.ok(await fits());
    await open('Boîtier');
    await page.getByText('Fais glisser un point. Rien ne part avant « Appliquer ».').waitFor();
    // Dragging stops at the next point’s speed and temperature.
    await drag(1,200,-200);
    assert.deepEqual([await where.textContent(),await speed.textContent()],['59 °C','55 %']);
    assert.ok(await page.getByRole('button',{name:'Vitesse : plus'}).isDisabled());
    await page.getByText('Plus frais, mais plus bruyant.').waitFor();
    await tap('Température : moins');
    await tap('Point précédent');
    await page.getByText('Point 1 sur 4').waitFor();
    // Respect the group minimum speed and keep the last point fixed.
    await drag(0,0,200);
    assert.equal(await speed.textContent(),'35 %');
    await drag(4,-60,60);
    await page.getByRole('slider',{name:'Température à essayer'}).fill('58');
    await page.locator('#cvFans').getByText('53 % avant').first().waitFor();
    assert.ok(await fits());
    assert.equal(sent('cooling').length,0);
    await page.getByRole('navigation').getByRole('button',{name:'Studio'}).click();
    await page.getByText('Abandonner tes changements ?').waitFor();
    await tap('Continuer');
    const mine=[[40,35],[58,55],[60,55],[70,70],[80,100]];
    await tap('Appliquer');
    await page.getByText('Appliqué et confirmé par le moteur').waitFor();
    assert.deepEqual(sent('cooling').at(-1).change,{kind:'points',curve:0,was:old,points:mine});
    assert.deepEqual(groups[0].points,mine);
    await page.getByRole('button',{name:/^Annuler la dernière modification/}).click();
    await page.getByText('Courbe d’avant remise en place').waitFor();
    assert.deepEqual(groups[0].points,old);
    // The response was lost, but the PC received the curve. No conflict should appear.
    await tap('Vitesse : plus');
    lose=true;
    await tap('Appliquer');
    await page.getByText('Appliqué et confirmé par le moteur').waitFor();
    assert.equal(groups[0].points[0][1],36);
    // If the PC changes the curve during editing, wait for a choice before overwriting it.
    await tap('Vitesse : plus');
    groups[0].points=old;
    await tap('Appliquer');
    await page.getByText('Cette courbe a changé sur le PC').waitFor();
    assert.deepEqual(groups[0].points,old);
    await tap('Garder le mien');
    await tap('Appliquer');
    await page.getByText('Appliqué et confirmé par le moteur').waitFor();
    assert.equal(groups[0].points[0][1],37);
    await page.getByRole('button',{name:/^Courbe d’origine/}).click();
    await page.getByText('Plus silencieux, mais plus chaud.').waitFor();
    await tap('Rétablir');
    await page.locator('.back:visible').click();
    await page.getByRole('heading',{name:'Courbes et sources'}).waitFor();
    assert.equal(groups[0].points[0][1],37);
  });

  await t.test('handle read-only curves, calibration in progress and language changes',async t=>{
    const {page,pc,tap,sent}=await phone(t), c=pc.system.cooling;
    await page.getByRole('navigation').getByRole('button',{name:'Système'}).click();
    await tap('Cooling');
    await page.getByRole('button',{name:'Modifier la courbe RTX 3080'}).click();
    await page.getByText('Point 3 sur 7').waitFor();
    await tap('Vitesse : plus');
    // Keep the draft during calibration and across language changes.
    Object.assign(c,{ready:false,busy:true});
    await page.getByText('Étalonnage en cours sur le PC. La courbe se modifie de nouveau dès qu’il est fini.').waitFor();
    assert.ok(await page.getByRole('button',{name:'Appliquer'}).isDisabled());
    Object.assign(c,{live:false,busy:false});
    await page.getByText('La dernière courbe lue sur le PC.').waitFor();
    pc.state.pc.lang='en';
    Object.assign(c,{live:true,ready:true});
    await page.getByRole('heading',{name:'RTX 3080 curve'}).waitFor();
    await tap('Apply');
    await page.getByText('Applied and confirmed by the engine').waitFor();
    assert.deepEqual(c.curves[2].points[2],[50,51]);
    const n=sent('cooling').length;
    pc.state.writable=false;
    await page.getByText('The curve in place, as the PC applies it.').waitFor({timeout:9000});
    const r=await page.locator('.pt .dot').nth(2).boundingBox();
    await page.mouse.move(r.x+9,r.y+9);await page.mouse.down();await page.mouse.move(r.x+9,r.y-40,{steps:4});await page.mouse.up();
    assert.ok(await page.locator('#cvPoint').isHidden()&&await page.locator('#cvMore').isHidden());
    assert.equal(sent('cooling').length,n);
    assert.deepEqual(c.curves[2].points[2],[50,51]);
  });

  for(const [kind,option,confirm] of [['rename','Renommer','Renommer'],['drop','Supprimer la couche','Supprimer']]){
    await t.test(`layer ${kind} keeps the original target and version after a refresh`,async t=>{
      const {page,pc,tap,sent}=await phone(t);
      await tap('Plus');
      await page.getByRole('button',{name:/^Automatismes/}).click();
      await tap('Gérer');
      await tap(option);
      if(kind==='rename')await page.getByRole('textbox',{name:'Nom'}).fill('Portable');
      else await page.getByText('Supprimer « Soirée » ?').waitFor();
      const {was}=pc.rules.layers[0];
      pc.rules.layers[0].was='changed';
      pc.rules.layer=1;
      await page.locator('#layers [data-v="1"][aria-pressed="true"]').waitFor({state:'attached',timeout:8000});
      await tap(confirm);
      await page.getByText('Ces règles viennent de changer sur le PC.').waitFor();
      assert.deepEqual(sent('macros').map(d=>[d.edit.kind,d.of]),[[kind,{layer:0,was}]]);
      assert.deepEqual(pc.rules.layers.map(b=>b.name),['Soirée','Couche 2']);
    });
  }

  await t.test('create a rule, edit steps, keep the draft after a conflict, copy and delete the rule',async t=>{
    const {page,pc,tap,sent,fits}=await phone(t,{width:320});
    const macros=()=>sent('macros').map(d=>[d.of?.layer,d.of?.rule,d.edit.kind]), saved=()=>sent('macros').at(-1).edit.rule;
    const edit=async n=>{await page.locator(`[data-rule="${n}"] [data-do=rule]`).click();await page.getByRole('heading',{name:'Modifier la règle'}).waitFor();};
    await tap('Plus');
    await page.getByRole('button',{name:/^Automatismes/}).click();
    await page.getByText('après 1,5 s · si compteur B ≥ 60 et lecture auto à l’arrêt').waitFor();
    await tap('Nouvelle règle');
    await page.getByRole('button',{name:/^Changer de scène le soir/}).click();
    await page.getByLabel('Tous les jours à').fill('07:15');
    await page.getByRole('button',{name:/Scène suivante/}).click();
    await tap('Luminosité');
    await page.getByRole('slider',{name:'Luminosité',exact:true}).fill('40');
    await page.getByRole('slider',{name:'Attente avant l’étape'}).fill('3');
    await tap('Condition et compteur');
    await page.getByRole('combobox',{name:'Condition',exact:true}).selectOption('BrightnessAtLeast');
    // The PC rejects zero. Keep the stored value within its limits.
    await page.getByRole('textbox',{name:'Valeur',exact:true}).fill('0');
    await page.getByRole('combobox',{name:'Lien avec une seconde condition'}).selectOption('Or');
    await page.getByRole('combobox',{name:'Changement'}).selectOption('Set');
    await page.getByRole('textbox',{name:'Valeur du compteur'}).fill('250');
    assert.ok(await fits());
    await tap('Terminé');
    await page.getByRole('textbox',{name:'Nom'}).fill(' Matin ');
    await tap('Un passage de plus');
    assert.ok(await fits());
    await tap('Enregistrer');
    await page.getByText('Règle enregistrée').waitFor();
    assert.deepEqual(saved(),{name:'Matin',trigger:'Clock',value:'07:15',action:{Level:40},enabled:true,
      program:{repeat:2,delay_ms:1500,condition:{BrightnessAtLeast:1},variable:'A',join:{Or:'PlaylistOn'},counter:{Set:100},then:[]}});
    // Reopening a rule without editing it triggers neither a save nor a prompt on return.
    await edit(0);
    assert.ok(await page.getByRole('button',{name:'Enregistrer',exact:true}).isDisabled());
    await tap('Automatismes');
    await edit(0);
    await tap('Ajouter une étape');
    await tap('Lecture');
    await tap('Mettre en pause');
    await tap('Terminé');
    await tap('Enregistrer');
    await page.getByRole('alert').getByText('La pause doit être la dernière étape, avec un seul passage.').waitFor();
    await tap('Un passage de moins');
    await page.getByRole('alert').waitFor({state:'hidden'});
    await tap('Automatismes');
    await page.getByText('Abandonner tes changements ?').waitFor();
    await tap('Continuer');
    // If the PC changes the rule during editing, wait for a choice before overwriting it.
    pc.rules.layers[0].rules[0]={id:0,was:'pc',rule:{trigger:'Clock',value:'21:00',action:'Next',enabled:true}};
    await tap('Enregistrer');
    await page.getByText('Version du PC : 21:00 · tous les jours, Scène suivante. Rien n’a été écrasé.').waitFor();
    assert.equal(pc.rules.layers[0].rules[0].was,'pc');
    await tap('Garder la mienne');
    await tap('Enregistrer');
    await page.getByRole('heading',{name:'Modifier la règle'}).waitFor({state:'hidden'});
    assert.deepEqual([saved().program.then.map(s=>s.action),saved().program.repeat],[[{Level:35},'Pause'],1]);
    await edit(1);
    await page.getByRole('button',{name:/^Dupliquer cette règle/}).click();
    await page.getByRole('heading',{name:'Nouvelle règle'}).waitFor();
    await tap('Enregistrer');
    await page.getByRole('alert').getByText('Cette couche a déjà cette règle.').waitFor();
    await page.locator('#rgWhen button').click();
    await page.getByRole('button',{name:/^Lancement/}).click();
    await page.getByRole('textbox',{name:'Appli'}).fill('Jeu.exe');
    await tap('Enregistrer');
    await page.getByText('Lancement de Jeu.exe').waitFor();
    await edit(1);
    await tap('Supprimer la règle');
    await tap('Supprimer');
    await page.getByText('Règle supprimée').waitFor();
    assert.deepEqual(macros(),[[0,undefined,'save'],[0,0,'save'],[0,0,'save'],[0,undefined,'save'],[0,1,'remove']]);
    assert.deepEqual(pc.rules.layers[0].rules.map(r=>[r.rule.trigger,r.rule.enabled]),[['Clock',true],['Clock',true],['Start',false]]);
  });

  await t.test('drag a rule step, then select, create, rename and delete a layer',async t=>{
    const {page,pc,tap,sent,fits}=await phone(t);
    await tap('Plus');
    await page.getByRole('button',{name:/^Automatismes/}).click();
    await page.locator('[data-rule="0"] [data-do=rule]').click();
    await page.getByRole('heading',{name:'Modifier la règle'}).waitFor();
    const at=async n=>{const r=await page.locator('[data-grip]').nth(n).boundingBox();return [r.x+r.width/2,r.y+r.height/2];};
    await page.mouse.move(...await at(0));
    await page.mouse.down();
    await page.mouse.move(...await at(1),{steps:6});
    await page.mouse.up();
    assert.deepEqual(await page.locator('#rgSteps b').allTextContents(),['Luminosité 35 %','Profil Soirée']);
    await tap('Automatismes');
    await tap('Abandonner');
    assert.equal(sent('macros').length,0);
    await page.getByRole('switch',{name:/^Activer pour la session/}).click();
    await page.getByRole('switch',{name:/^Activer pour la session/,checked:true}).waitFor();
    await page.getByRole('switch',{name:/^Règle Après 10 min/}).click();
    await page.getByRole('switch',{name:/^Règle Après 10 min/,checked:true}).waitFor();
    await page.getByText('La modification a coupé les automatismes, comme sur le PC.').waitFor();
    await tap('Réactiver');
    await page.getByRole('switch',{name:/^Activer pour la session/,checked:true}).waitFor();
    await tap('Couche 2 · 0');
    await page.getByText('Couche en réserve : ses règles ne jouent pas.').waitFor();
    assert.equal(await page.getByRole('button',{name:'Nouvelle règle'}).count(),0);
    await tap('L’utiliser');
    await page.getByText('Aucune règle dans cette couche').waitFor();
    await tap('Nouvelle');
    await page.getByRole('textbox',{name:'Nom'}).fill('Secteur');
    await page.getByRole('button',{name:/^Alimentation/}).click();
    await page.getByRole('button',{name:/^Alimentation/,pressed:true}).waitFor();
    assert.equal(await page.getByRole('textbox',{name:'Nom'}).inputValue(),'Secteur');
    assert.ok(await fits());
    await tap('Créer');
    await page.getByText('Passage sur batterie').waitFor();
    await tap('Gérer');
    await tap('Renommer');
    await page.getByRole('textbox',{name:'Nom'}).fill('Portable');
    await tap('Renommer');
    await page.getByRole('button',{name:'Portable · 1'}).waitFor();
    await tap('Gérer');
    await tap('Supprimer la couche');
    await page.getByText('La couche et sa règle disparaissent du PC.').waitFor();
    await tap('Supprimer');
    await page.getByText('Couche supprimée').waitFor();
    assert.deepEqual(sent('macros').map(d=>[d.of?.layer,d.edit.kind]),[[0,'enable'],[1,'use'],[undefined,'create'],[2,'rename'],[2,'drop']]);
    assert.deepEqual([pc.rules.layers.map(b=>b.name),pc.rules.layer],[['Soirée','Couche 2'],1]);
    // Restore the draft when the app renders in another language.
    await page.getByRole('button',{name:/^Changer de scène le soir/}).click();
    await page.getByRole('textbox',{name:'Nom'}).fill('Brouillon');
    pc.state.pc.lang='en';
    await page.getByRole('heading',{name:'New rule'}).waitFor();
    assert.equal(await page.getByRole('textbox',{name:'Name'}).inputValue(),'Brouillon');
  });

  await t.test('the banner distinguishes a locked PC from a screen that is off',async t=>{
    const {page,pc,fits}=await phone(t,{width:320}), bar=page.locator('.scr.act [data-ban]');
    await page.locator('#pcName').getByText('Studio PC').waitFor();
    assert.ok(await bar.isHidden());
    for(const [state,text] of [[{dark:true},'Écran du PC éteint : '],[{locked:true,dark:false},'PC verrouillé : '],[{pc:{...pc.state.pc,lang:'en'}},'PC locked: '],[{locked:false,dark:true},'PC screen off: ']]){
      Object.assign(pc.state,state);
      await bar.filter({hasText:text}).waitFor({timeout:9000});
      assert.ok(await fits(),text);
    }
    pc.state.dark=false;
    await bar.waitFor({state:'hidden',timeout:9000});
  });

  await t.test('trace resource usage to a process in real time or at a past peak',async t=>{
    const {page,pc,tap,fits}=await phone(t,{width:320});
    const first=page.locator('#uList .ap').first(), rows=n=>page.waitForFunction(n=>document.querySelectorAll('#uList .ap').length===n,n);
    await page.getByRole('navigation').getByRole('button',{name:'Système'}).click();
    await page.getByRole('button',{name:/^Toutes les applications 34 applications et services, 35 processus/}).waitFor();
    assert.match(await page.getByRole('button',{name:/^Température GPU/}).textContent(),/Suit le GPU/);
    await page.getByRole('button',{name:/^Processeur.*Rendu 3D/}).click();
    await rows(20);
    assert.match(await first.textContent(),/Rendu 3DAtelier · 2 processus62 %/);
    // Treat app names as plain text, never as markup.
    assert.equal(await page.locator('#uList').getByText('Navigateur <b>').count(),1);
    await tap('Montrer les 34');
    await rows(34);
    await tap('Ouvertes');
    await rows(2);
    await tap('Tout');
    await rows(34);
    // Tap a peak to see the list at that instant, then return to live data.
    const box=await page.locator('#uCurve').boundingBox();
    await page.mouse.click(box.x+box.width*49/89,box.y+20);
    await page.getByText(/^Figé, il y a 4\d s$/).waitFor();
    await page.waitForFunction(()=>/Antivirus.*90 %/.test(document.querySelector('#uList .ap').textContent));
    assert.equal(pc.calls.filter(c=>c.body.do?.kind==='apps').at(-1).body.do.at,pc.usage.peak);
    assert.ok(await fits());
    await tap('Direct');
    await page.waitForFunction(()=>/Rendu 3D/.test(document.querySelector('#uList .ap').textContent));
    await first.click();
    await page.getByText(/^Lancée depuis le bureau de Windows. Démarrée /).waitFor();
    await page.getByText('Valide, Atelier').waitFor();
    assert.ok(await fits());
    await page.getByRole('button',{name:/^calcul.exe/}).click();
    await page.getByText('rendu.exe (110)').waitFor();
    assert.ok(await fits());
    pc.usage.all.shift();
    await page.getByText('Il est terminé. Voici son dernier relevé.').waitFor();
    await page.keyboard.press('Escape');
    await page.getByText('Elle ne tourne plus. Voici son dernier relevé.').waitFor();
    // Viewing data sends no commands.
    assert.ok(pc.calls.filter(c=>c.op==='lights/app').every(c=>['catalogue','frames','profiles','system','apps','app','icons'].includes(c.body.do.kind)));
  });

  await t.test('test and stop automations, then confirm revocation',async t=>{
    const {page,pc,tap,sent}=await phone(t);
    await page.getByRole('navigation').getByRole('button',{name:'Plus'}).click();
    await page.getByRole('button',{name:/^Automatismes/}).click();
    const testing=page.getByRole('button',{name:'Tester'}).first();
    await testing.waitFor();
    assert.ok(await testing.isDisabled());
    await page.getByRole('switch',{name:/^Activer pour la session/}).click();
    await page.waitForFunction(()=>!document.querySelector('[data-do=test]').disabled);
    await testing.click();
    await page.locator('.steps .now').waitFor();
    await tap('Arrêter');
    await page.getByText('Étapes en attente annulées').waitFor();
    assert.deepEqual([sent('session'),sent('test'),sent('halt')],[[{kind:'session',on:true}],[{kind:'test',rule:0}],[{kind:'halt'}]]);
    await tap('Plus');
    await page.getByRole('button',{name:/^Téléphones de confiance/}).click();
    await page.getByText('Ce téléphone · éclairage et état du PC · sans expiration').waitFor();
    assert.match(await page.locator(`[data-phone="${OTHER}"] small`).textContent(),/^Lecture seule · approuvé le .+ · vu il y a 2 h · expire dans 10 j$/);
    await tap('Révoquer');
    assert.equal(sent('revoke').length,0);
    await tap('Confirmer');
    await page.getByText('Révoqué sur le PC').waitFor();
    assert.deepEqual(sent('revoke'),[{kind:'revoke',phone:OTHER}]);
    assert.equal(await page.getByText('iPad').count(),0);
  });

  await t.test('keep the last state visible and indicate when the PC disconnects and reconnects',async t=>{
    let down=false;
    const {page}=await phone(t,{on:async({op,send})=>{if(!down||!op.startsWith('lights'))return false;await send(503,{});return true;}});
    await page.getByRole('heading',{name:'Aurore boréale'}).waitFor();
    down=true;
    await page.getByText('PC inaccessible. Nouvelle tentative…').first().waitFor({timeout:6000});
    assert.ok(await page.getByRole('heading',{name:'Aurore boréale'}).isVisible());
    down=false;
    await page.getByText('PC inaccessible. Nouvelle tentative…').first().waitFor({state:'hidden',timeout:6000});
  });
});
