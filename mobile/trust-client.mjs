import {mountStudioRemote,studioStatus} from './studio-remote.mjs';

document.body.dataset.studioRemote="";
const $=id=>document.getElementById(id);
const studio=document.body.dataset.trustedTarget==='studio';
const key=studio?'prisme-trust-studio-grant':'prisme-trust-grant';
const french=/^fr(?:-|$)/i.test(navigator.language);
const tr=(en,fr)=>french?fr:en;
const title=studio?tr('Trusted Studio · No hardware output','Studio privé · Aucune sortie matérielle'):tr('Trusted preview','Aperçu privé');
const pk=window.PublicKeyCredential;
const canSign=window.isSecureContext&&typeof navigator.credentials?.get==='function'&&
  typeof pk?.parseRequestOptionsFromJSON==='function'&&typeof pk.prototype?.toJSON==='function';
const canEnroll=canSign&&typeof navigator.credentials?.create==='function'&&typeof pk.parseCreationOptionsFromJSON==='function';
const unsupported=tr('Passkey support is incomplete. Use an updated browser over HTTPS.',
  'La prise en charge de la clé d’accès est incomplète. Utilisez un navigateur à jour en HTTPS.');
const uuid=/^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i;
const proofValue=value=>typeof value==='string'&&/^[0-9a-f]{64}$/.test(value);
const panel=$('lab-panel'), sign=$('lab-start'), note=$('lab-message');
const back=$('catalogue-back'), next=$('catalogue-next');
const rgb=$('trusted-rgb'), rgbLevel=$('trusted-rgb-level'), rgbSubmit=rgb.querySelector('button');
let invitationProof="", candidate, pendingId, cameraRun, passkeyRun, enrollmentStep=0;
let id='', token='', writable=false, rgbAllowed=false, status, catalogue, page=0, query='', busy=false, blocked=false, timer, epoch=0;
panel.classList.add('trust');
panel.lang=french?'fr':'en';
// A pending selector never replaces a previously verified one. Neither is a credential.
const draftKey=key+'-pending';
const awaitingApproval=tr('Approve this phone on the PC, then sign in.','Approuvez ce téléphone sur le PC, puis connectez-vous.');
try{
  id=localStorage.getItem(key)||'';
  const draft=localStorage.getItem(draftKey);
  if(uuid.test(draft)&&draft!==id){
    pendingId=draft;
    note.textContent=awaitingApproval;
  }
}catch{}
function discardDraft(){
  try{if(pendingId&&localStorage.getItem(draftKey)===pendingId)localStorage.removeItem(draftKey);}catch{}
  pendingId=undefined;
}
const grantLabel=tr('Approved grant ID','Identifiant approuvé');
const input=Object.assign(document.createElement('input'),{value:id,placeholder:grantLabel,autocapitalize:'none',spellcheck:false,maxLength:36,autocomplete:'off'});
input.setAttribute('aria-label',grantLabel);
panel.insertBefore(input,sign);
panel.hidden=false; $('fallback').hidden=true; $('lab-mode').textContent=title;
sign.textContent=tr('Sign in with passkey','Se connecter avec une clé d’accès');

async function post(op,body,proof=''){
  const headers={'Content-Type':'application/json'};
  if(proof)headers.Authorization='Bearer '+proof;
  const url=new URL('/api/trust/v1/'+op,location.origin);
  const r=await fetch(url,{method:'POST',body:JSON.stringify(body),headers,
    mode:'cors',credentials:'omit',cache:'no-store',redirect:'error',referrerPolicy:'no-referrer',
    signal:AbortSignal.timeout(8000)});
  if(!r.ok)throw Object.assign(new Error('Request refused'),{status:r.status});
  return [await r.json(),r.headers.get('Prisme-Token'),r.status];
}
const button=(text,action)=>Object.assign(document.createElement('button'),{textContent:text,onclick:action});
const invitationLabel=tr('Invitation from Prisme','Invitation de Prisme');
const invitation=Object.assign(document.createElement('input'),{
  type:'password',placeholder:invitationLabel,maxLength:80,autocomplete:'off',spellcheck:false,
});
invitation.setAttribute('aria-label',invitationLabel);
const code=document.createElement('p');
code.setAttribute('aria-live','polite');
const camera=Object.assign(document.createElement('video'),{playsInline:true,hidden:true});
const startPair=button(tr('Add approved phone','Ajouter ce téléphone'),()=>{enrollmentStep=1;note.textContent=tr('Scan the invitation QR on your PC (step 2), or enter the invitation below.','Scannez le deuxième code QR sur le PC ou saisissez l’invitation.');paint();});
const claim=button(tr('Use invitation','Utiliser l’invitation'),()=>run(async live=>{
  const value=invitation.value.trim().toLowerCase().replace(/ /g,'');
  invitation.value='';
  await claimInvite(value,live);
}));
async function claimInvite(value,live){
  if(!/^[0-9a-f]{64}$/.test(value))throw Error('Invalid invitation');
  const [data,proof]=await post('claim',{invite:value});
  if(!live())return;
  if(!/^\d{6}$/.test(data.code)||!proofValue(proof))throw Error('Invalid comparison');
  invitationProof=proof;code.textContent=tr('Enter this code on the PC: ','Saisissez ce code sur le PC : ')+data.code;enrollmentStep=2;
}
const scan=button(tr('Scan invitation QR','Scanner le code QR d’invitation'),()=>run(async live=>{
  const run=new AbortController();
  cameraRun=run;
  const timeout=setTimeout(()=>run.abort(),30000);
  try{
    const {scanInvitation}=await import('./scan-invitation.mjs');
    let value;
    try{value=await scanInvitation(camera,location.origin,run.signal);}
    catch{if(live())note.textContent=tr('Camera unavailable. Enter the invitation below.','Caméra indisponible. Saisissez l’invitation ci-dessous.');return;}
    if(!live())return;
    if(value)await claimInvite(value,live);
    else note.textContent=tr('No invitation read. Try the second QR, or enter the invitation below.','Invitation non reconnue. Réessayez le deuxième code QR ou saisissez l’invitation.');
  }finally{clearTimeout(timeout);if(cameraRun===run)cameraRun=undefined;}
}));
const confirm=button(tr('The code was confirmed on the PC','J’ai confirmé le code sur le PC'),()=>run(async live=>{
  const [,proof,status]=await post('confirm',{},invitationProof);
  if(!live())return;
  if(status===202){note.textContent=tr('Waiting for your confirmation on the PC.','En attente de votre confirmation sur le PC.');return;}
  if(status!==200||!proofValue(proof)||proof===invitationProof)throw Error('Invalid pairing');
  invitationProof=proof;code.textContent='';
  enrollmentStep=3;
  await preparePasskey(live);
}));
const prepare=button(tr('Prepare this passkey','Préparer la clé d’accès'),()=>run(preparePasskey));
async function preparePasskey(live){
  const [data]=await post('enroll',{},invitationProof);
  if(!live())return;
  if(!uuid.test(data.id))throw Error('Invalid candidate');
  candidate={id:data.id,publicKey:PublicKeyCredential.parseCreationOptionsFromJSON(data.options.publicKey)};
  enrollmentStep=4;
}
const register=button(tr('Create passkey','Créer la clé d’accès'),()=>run(async live=>{
  const run=new AbortController();passkeyRun=run;
  try{
    const credential=await navigator.credentials.create({publicKey:candidate.publicKey,signal:run.signal});
    if(!live()||!credential)return;
    const [,,status]=await post('register',{id:candidate.id,credential:credential.toJSON()},invitationProof);
    if(!live())return;
    if(status!==202)throw Error('Registration not confirmed');
    // A 202 only queues approval. Keep the previous selector until a verified sign-in.
    const selected=candidate.id;
    resetEnrollment();
    pendingId=selected;
    note.textContent=awaitingApproval;
    try{localStorage.setItem(draftKey,selected);}catch{
      note.textContent+=' '+tr('Keep this tab open until you sign in.','Gardez cet onglet ouvert jusqu’à la connexion.');
    }
  }catch(error){if(live())resetEnrollment();throw error;}finally{if(passkeyRun===run)passkeyRun=undefined;}
}));
const cancel=button(tr('Cancel enrollment','Annuler l’ajout'),()=>{discardDraft();clear();});
panel.append(startPair,scan,camera,invitation,claim,code,confirm,prepare,register,cancel);
cancel.className='trust-secondary';
claim.className='trust-secondary';
function resetEnrollment(){
  cameraRun?.abort();passkeyRun?.abort();
  invitationProof='';candidate=undefined;enrollmentStep=0;
  invitation.value='';code.textContent='';
}
function paint(){
  panel.hidden=!!token;
  $('studio-remote').hidden=!token;
  sign.hidden=enrollmentStep!==0;
  input.hidden=startPair.hidden=!!pendingId||sign.hidden;
  input.disabled=busy;
  if(!canEnroll&&!token)note.textContent=unsupported;
  invitation.hidden=claim.hidden=scan.hidden=enrollmentStep!==1;
  code.hidden=confirm.hidden=enrollmentStep!==2;
  prepare.hidden=enrollmentStep!==3;
  register.hidden=enrollmentStep!==4;
  cancel.hidden=!enrollmentStep&&!pendingId;
  for(const control of [claim,scan,confirm,prepare,register])control.disabled=busy;
  sign.disabled=busy||!canSign;
  startPair.disabled=busy||!canEnroll;
  $('catalogue').hidden=!token||!catalogue;
  back.disabled=busy||page===0;
  next.disabled=busy||catalogue?.next==null;
  rgb.hidden=!token||!rgbAllowed;
  rgbLevel.disabled=rgbSubmit.disabled=busy||blocked;
  $('connection-label').textContent=rgbAllowed?'Approved RGB zone':title;
  remote.paint({status,paired:!!token,writable,busy,blocked,catalogue,targetedRgb:rgbAllowed,note:note.textContent});
}
function clear(message=tr('Signed out','Déconnecté')){
  epoch++; clearTimeout(timer); resetEnrollment();
  token=''; writable=rgbAllowed=false; rgb.reset(); status=catalogue=undefined; page=0; query=''; busy=false; blocked=false;
  remote.setCatalogue();
  remote.setThermals();
  note.textContent=pendingId?awaitingApproval:message;paint();
}
async function run(task,conflict=tr('Preview changed. Refresh before editing.','Aperçu modifié. Actualisez avant de continuer.')){
  if(busy||document.hidden)return false;
  const current=epoch;
  const live=()=>current===epoch;
  busy=true;note.textContent='';paint();
  try{await task(live);return live();}
  catch(error){
    if(live()){
      if(token&&error.status===401)clear(tr('Access ended. Sign in again.','Accès terminé. Reconnectez-vous.'));
      else if(!token&&error.status===409&&enrollmentStep){
        note.textContent=tr('Cancel this invitation on the PC and start a new one.','Annulez cette invitation sur le PC et créez-en une nouvelle.');
      }else { blocked=!!token; note.textContent=error.status===409?conflict:
        tr('Request not confirmed. Check the PC and try again.','Demande non confirmée. Vérifiez le PC et réessayez.'); }
    }
    return false;
  }finally{if(live()){busy=false;paint();}}
}
function confirmed(value){
  if(!studioStatus(value)||value.output!=='preview'||value.target!==(studio?'studio':undefined))throw Error('Invalid target');
  return value;
}
async function read(live,selected=id,proof=token){
  const [data]=await post('read',{id:selected},proof);
  if(live()){
    status=confirmed(data.status); blocked=false;
    remote.setThermals(studio?data.thermals:undefined);
    rgbAllowed=data.targetedRgb?.authorized===true;
    if(!rgbAllowed)rgb.reset();
  }
}
async function browse(p,q,live){
  while(new TextEncoder().encode(q).length>64)q=q.slice(0,-1);
  const [data]=await post('effects',{id,page:p,query:q},token);
  if(!live())return;
  if(!Array.isArray(data.effects))throw Error('Invalid catalogue');
  page=p;query=q;catalogue=data;
  $('catalogue-page').textContent='Page '+(page+1);
  remote.setCatalogue(data.effects);
}
const remote=mountStudioRemote({trusted:true,refresh:()=>run(read),
  browse:(p,q)=>run(live=>browse(p,q,live)),
  send:action=>token&&writable&&!blocked&&run(async live=>{
    const [value]=await post('light',{id,action},token);
    if(live())status=confirmed(value);
  }),
  disconnect:()=>{
    const proof=token, grant=id;
    clear();
    if(proof)post('leave',{id:grant},proof).catch(()=>{});
  },
});
rgb.onsubmit=event=>{
  event.preventDefault();
  const value=rgbLevel.valueAsNumber;
  if(!token||!rgbAllowed||blocked||!Number.isInteger(value)||value<0||value>100)return;
  run(async live=>{
    try{
      const [receipt]=await post('rgb-brightness',{id,value},token);
      if(!live())return;
      if(receipt.output!=='targeted-rgb'||typeof receipt.staged!=='boolean')throw Error('Invalid RGB receipt');
      note.textContent=receipt.staged?'Brightness queued on the PC. LED output not verified.':
        'No new brightness change was queued.';
    }catch(error){
      if(!live())return;
      rgbAllowed=false;rgb.reset();
      if(error.status!==401)throw error;
      note.textContent='RGB approval ended. Refresh to check PC access.';
    }
  },'RGB request not confirmed. Refresh to check PC approval.');
};
back.onclick=()=>run(live=>browse(page-1,query,live));
next.onclick=()=>run(live=>browse(catalogue.next,query,live));
sign.onclick=()=>run(async live=>{
  const selected=pendingId||input.value.trim();
  if(!uuid.test(selected))throw Error('Invalid grant');
  const [challenge]=await post('begin',{id:selected});
  if(!live())return;
  const authorization=new AbortController();passkeyRun=authorization;
  let credential;
  try {
    credential=await navigator.credentials.get({publicKey:
      PublicKeyCredential.parseRequestOptionsFromJSON(challenge.options.publicKey),signal:authorization.signal});
  } finally {if(passkeyRun===authorization)passkeyRun=undefined;}
  if(!live()||!credential)return;
  const [session,proof]=await post('finish',{id:selected,ceremony:challenge.ceremony,credential:credential.toJSON()});
  if(!live())return;
  if(session.state!=='trusted'||!['read','lighting'].includes(session.access)||
    !Number.isFinite(session.readForMs)||session.readForMs<=0||!proofValue(proof))throw Error('Invalid lease');
  // Both modes share one origin. Read the authenticated target before
  // committing the selector or exposing any controls in a stale tab.
  const until=performance.now()+Math.min(90000,session.readForMs);
  await read(live,selected,proof);
  if(!live())return;
  if(performance.now()>=until){clear();return;}
  resetEnrollment();
  discardDraft();
  input.value=id=selected;token=proof;writable=session.access==='lighting';
  try{localStorage.setItem(key,id);}catch{
    note.textContent=tr('Grant ID not saved. Copy it after signing out, before closing this page.',
      'Identifiant non enregistré. Copiez-le après déconnexion avant de fermer cette page.');
  }
  timer=setTimeout(()=>clear(tr('Session ended. Sign in again.','Session terminée. Reconnectez-vous.')),until-performance.now());
  if(live())await browse(0,'',live);
});
document.addEventListener('visibilitychange',()=>{if(document.hidden&&(token||enrollmentStep||busy))clear();});
window.addEventListener('pagehide',()=>clear());
paint();
