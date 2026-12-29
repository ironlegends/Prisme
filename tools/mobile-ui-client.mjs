// Script de la page du pilote surveillé, intégré à Prisme par src/mobile_studio.rs. Pas une commande.
// Served only by Rust and the lab fixture. Proofs stay in memory.
const $=id=>document.getElementById(id), result=$('pair-result'), code=$('pair-code'), invite=$('invite');
const studio=document.body.hasAttribute('data-studio-pilot');
const remote=studio&&document.body.hasAttribute('data-studio-remote');
const client=await import(remote?'./studio-remote.mjs':'./preview.mjs');
const readOnly=studio||document.body.hasAttribute('data-readonly-lab');
const check=$('lab-check'), cancel=$('lab-cancel'), consent=$('pair-form').querySelector('button');
const practiceButton=$('lab-practice'), start=$('lab-start'), clock=$('lab-clock');
const shelf=$('catalogue'), listing=$('catalogue-list'), earlier=$('catalogue-back'), later=$('catalogue-next');
const scanButton=$('pair-scan'), manualButton=$('pair-manual'), camera=$('invite-camera'), scanNote=$('scan-note');
const dialog=camera.closest('dialog'), canScan=studio&&!!navigator.mediaDevices?.getUserMedia;
let scanner, manual=false, details='';
const scanMessage=text=>{scanNote.textContent=text;scanNote.hidden=!text;};
function stopScan(){scanner?.abort();scanMessage('');}
const pageLabel=$('catalogue-page');
const prefix='/api/mobile/token-lab/v1/', hex=s=>typeof s==='string'&&/^[a-f0-9]{64}$/.test(s);
const validSample=s=>studio&&s===null||(remote?client.studioStatus(s):s&&client.demo.effects.some(e=>e.index===s.scene)&&
  Number.isInteger(s.brightness)&&s.brightness>=0&&s.brightness<=100&&typeof s.paused==='boolean');
// Une page du catalogue Studio : au plus 40 effets, chacun réduit à son identifiant public et à son nom.
const entry=e=>Number.isInteger(e?.index)&&typeof e.name==='string'&&
  (Object.keys(e).length===2||Object.keys(e).length===3&&remote&&(e.thumbnail===null||client.validThumbnail(e.thumbnail)));
const listed=(reply,page)=>Array.isArray(reply.effects)&&reply.effects.length<=40&&reply.effects.every(entry)&&
  (reply.next===null||reply.next===page+1);
const [mode,readAction]=remote?['Private PC connection','Read PC state']:
  studio?['Read-only · Studio preview','Read studio preview']:
  readOnly?['Read-only pilot · Sample lighting','Read sample status']:['Loopback lab · Simulated lighting only','Check session'];
const fresh=' Start a fresh session on the PC.';
const copy={
  idle:canScan?'Scan the invitation shown in Studio without leaving Safari.':
    'Open the one-time invitation on your PC. Both devices must stay on the same private network.',
  pending:'Enter the six digits on your PC, then check approval here.',
  paired:remote?'This PC approved the session.':studio?'Read-only studio preview. No hardware connected.':'Sample access only. No hardware connected.',
  invalid:'Check the eight groups from your PC. Invitations expire after two minutes.',
  cancelled:'Forgotten here. Cancel on the PC before starting a new session.',
  stale:'This view expired.'+fresh,
  unpaired:readOnly?'Read refused (401): access expired or was revoked.':
    'Simulated access expired or was revoked. Request a new invitation.',
  offline:'Browser reports a network change. This view was cleared.'+fresh,
  unavailable:'No usable reply. Check your private connection and start a fresh session on the PC.',
  uncertain:'Change not confirmed. Read the latest sample before changing it again.',
};
const initial=studio?null:client.demo.status, sampleAccess=readOnly?'Read-only':'Simulated';
let phase='idle', lease='', lightingLease='', sample=initial, comparison='', practice, flight, readBy=0, expiryTimer, catalogue, canSelect;
const inSession=()=>['paired','uncertain'].includes(phase);
const canPractice=()=>!remote&&readOnly&&phase==='paired';
const browse=(page,query)=>exchange('effects',query?{page,query}:{page});
const remoteView=remote?client.mountStudioRemote({
  send:command=>exchange('lighting',command),
  refresh:()=>exchange('status'),
  browse,
  monitor:()=>exchange('monitor'),
  disconnect:()=>exchange('forget'),
}):null;
if(remote){
  $('status').disabled=false;$('fallback').hidden=true;
  document.querySelector('meta[name="theme-color"]').content='#0d0e12';
  $('status').onclick=()=>dialog.showModal();
  $('done').onclick=()=>dialog.close();
}
$('lab-panel').hidden=false;
$('overview').querySelector('p').textContent=remote?'Connect to this PC. Approve reading or lighting on the desktop.':
  studio?'Read the studio preview. Hardware cannot be controlled.':
  'Pair with a private simulator. No desktop service or hardware is connected.';
$('pair-form').querySelector('label').textContent=remote?'One-time PC invitation':'Test invitation';
consent.textContent=remote?'Request PC access':readOnly?'Request sample access':'Request simulated access';
$('pair-hint').textContent='Enter eight groups of eight characters. Spaces between groups are optional.';
for(const id of ['pair-pc','pair-guide','pair-start'])$(id).hidden=true;
if(readOnly)$('level').removeAttribute('aria-hidden');
$('pair-test').hidden=false;
$('pair-test').setAttribute('aria-label',remote?'Private PC pairing':'Private simulator pairing');

function paint() {
  const pending=phase==='pending', paired=phase==='paired', uncertain=phase==='uncertain', connected=inSession(), busy=!!flight;
  const studioView=studio&&paired&&!practice, noScene=studioView&&!sample;
  const label=paired?(lightingLease?'Lighting':sampleAccess):pending?'Pending':uncertain?'Check status':'Not paired';
  $('connection-label').textContent=$('overview').querySelector('dd').textContent=label;
  check.hidden=!pending&&!connected;
  $('pair-open').textContent=start.textContent=paired?'Session details':check.hidden?'Pair this phone':'Check request';
  $('details').textContent=remote?'PC connection':paired?'Sample access':'Private simulator';
  result.dataset.phase=phase;
  const note=busy?'Waiting for the PC…':details;
  result.textContent=note||copy[phase];
  code.hidden=!pending;
  code.textContent=pending?'Match this request code: '+comparison:'';
  check.textContent=pending?'Check owner approval':uncertain&&!remote?'Read latest sample':readAction;
  check.disabled=consent.disabled=invite.disabled=practiceButton.disabled=manualButton.disabled=busy;
  cancel.hidden=check.hidden&&!busy;
  cancel.textContent=connected?'Forget this session':'Cancel pairing';
  $('pair-form').hidden=!check.hidden||canScan&&!manual;
  scanButton.hidden=!canScan||!check.hidden;
  manualButton.hidden=scanButton.hidden||manual;
  scanButton.disabled=busy||!!scanner?.signal.aborted;
  scanButton.textContent=scanner?.signal.aborted===false?'Stop camera':'Scan invitation QR';
  $('lab-mode').textContent=practice?'Local simulation · No commands sent':mode;
  $('lab-message').textContent=noScene?'No supported preview scene available. Read again after choosing one of the eight preview effects on the PC.':paired&&!busy?'':result.textContent;
  start.hidden=paired;
  practiceButton.hidden=!canPractice();
  shelf.hidden=!(remote?connected:studioView&&catalogue);
  const pagingBlocked=shelf.hidden||remote&&busy;
  earlier.disabled=pagingBlocked||!catalogue?.index;
  later.disabled=pagingBlocked||catalogue?.next==null;
  if(readOnly)document.querySelector('main').hidden=remote||!paired||noScene;
  if(remoteView){
    $('lab-panel').hidden=connected;
    return remoteView.paint({status:sample,paired:connected,waiting:pending,writable:!!lightingLease,blocked:uncertain,busy,canSelect,catalogue,
      note:note||(paired&&!lightingLease?'Read-only access. Allow lighting on the PC to make changes.':'')});
  }
  practiceButton.textContent=practice?'Return to sample status':'Try lighting on this device';
  client.showLabPreview(practice?(change=>{if(!expired()){practice=client.preview(practice,change);paint();}}):
    !readOnly&&paired?(change=>exchange('preview',change)):null,practice?.status??sample,busy);
}
function setCatalogue(page) {
  catalogue=page;
  const effects=page?.effects??[];
  if(remoteView)remoteView.setCatalogue(effects);
  else listing.replaceChildren(...effects.map(({name})=>Object.assign(document.createElement('li'),{textContent:name})));
  const label=!page?'':remote&&!effects.length?'No matching effects':'Page '+(page.index+1);
  if(pageLabel.textContent!==label)pageLabel.textContent=label;
}
function reset(next,note='') {
  clearTimeout(expiryTimer);readBy=0;clock.textContent='';
  details=note;phase=next;lease=lightingLease=comparison='';sample=initial;practice=canSelect=undefined;
  setCatalogue(null);
  remoteView?.setMetrics(null);
}
function drop(next) {
  stopScan();
  const active=flight;flight=undefined;active?.abort();
  invite.value='';reset(next);paint();
}
function expired() {
  if(!readBy||performance.now()<readBy)return false;
  drop('stale');return true;
}
function tick() {
  if(expired())return;
  const left=readBy-performance.now(), seconds=Math.max(0,Math.ceil(left/1000));
  if(!remote)clock.textContent=Math.floor(seconds/60)+':'+String(seconds%60).padStart(2,'0')+' left';
  expiryTimer=setTimeout(tick,remote?left:Math.min(1000,left));
}
function acceptReadTime(op,started,remaining) {
  if(!Number.isInteger(remaining)||remaining<1||remaining>90000)return false;
  // Request time, not arrival time, conservatively bounds the displayed sample.
  const deadline=started+remaining;
  readBy=op==='confirm'?deadline:Math.min(readBy,deadline);
  if(!(readBy>performance.now()))return false;
  clearTimeout(expiryTimer);tick();
  return readBy>0;
}
const stepName={claim:'Invitation request',confirm:'Owner approval',status:'Studio preview',effects:'Effect catalogue',monitor:'PC monitoring'};
function failed(op,status,timedOut=false) {
  if(op==='lighting'){
    phase='uncertain';details='Change not confirmed. Refresh PC state before trying again.';
    return;
  }
  if(op==='forget')return reset('unavailable','Cleared on this phone. Revoke the session on your PC to finish.');
  const reason=timedOut?'timed out':status?'returned an unusable reply (HTTP '+status+')':'could not reach the PC';
  reset('unavailable',studio?(stepName[op]??'Request')+' '+reason+'.'+fresh:'');
}
function confirms(command,status) {
  const {kind,value,index,on,paused,slot,rgb,vertical,scene}=command;
  if(scene!==undefined&&status.scene!==scene)return false;
  switch(kind){
    case 'brightness':case 'speed':return status[kind]===value;
    case 'palette':return status.palette===index;
    case 'device-brightness':return status.devices?.find(d=>d.id===command.id)?.brightness===value;
    case 'effect':return status.scene===index;
    case 'power':return status.power===on;
    case 'pause':return status.paused===paused;
    case 'orientation':return status.vertical===vertical;
    case 'color':return (status.colors?.[slot]??(!slot?status.color:null))?.join()===rgb.join();
    case 'navigate':return true; // The PC chooses the resulting effect from its own catalogue.
    default:return false;
  }
}
const noControl=()=>!remoteView||!lightingLease||phase!=='paired';
const noRead=()=>remote&&!inSession();
const blocked={__proto__:null,lighting:noControl,monitor:noControl,effects:noRead,status:noRead,forget:()=>!remoteView||!lease||!inSession()};
const validRead=({access,status})=>(!remote||access===(lightingLease?'lighting':'read'))&&validSample(status);
const payload={
  __proto__:null, status:validRead, preview:validRead,
  lighting:({access,status},body)=>access==='lighting'&&client.lightingStatus(status)&&confirms(body,status),
  monitor:({access,metrics})=>access==='lighting'&&metrics&&typeof metrics==='object'&&!Array.isArray(metrics),
  effects:(reply,body)=>studio&&listed(reply,body.page),
  confirm:({access,status},_,credential,control)=>hex(credential)&&credential!==lease&&validSample(status)&&
    (!remote||(access==='read'&&control===null)||(access==='lighting'&&hex(control)&&control!==credential&&control!==lease)),
};
function receive(op,body,started,status,reply,credential,control) {
  const claim=op==='claim', confirm=op==='confirm';
  if(op==='forget')return status===401||status===200&&reply.version===1&&reply.state==='unpaired'&&credential===null&&control===null
    ?reset('cancelled','This phone is disconnected.'):failed(op);
  if(status===401)return reset(claim?'invalid':'unpaired');
  if(reply.version!==1||control!==null&&!(remote&&confirm))return failed(op,status);
  if(status===202&&reply.state==='pending'&&typeof reply.code==='string'&&/^\d{6}$/.test(reply.code)&&
      (claim?hex(credential):confirm&&credential===null&&reply.code===comparison)){
    if(claim){
      lease=credential;
      expiryTimer=setTimeout(()=>drop('stale'),120000-(performance.now()-started));
    }
    comparison=reply.code;phase='pending';
    return;
  }
  if(status!==200||reply.state!=='paired'||reply.source!==(studio?'studio':'mock')||!confirm&&credential!==null||
    !payload[op]?.(reply,body,credential,control))return failed(op,status);
  if(readOnly&&!acceptReadTime(op,started,reply.readForMs))return reset('stale');
  if(op==='effects')return setCatalogue({index:body.page,query:body.query,next:reply.next,effects:reply.effects});
  if(op==='monitor'){remoteView.setMetrics(reply.metrics);details='Monitoring read from the PC.';return;}
  if(confirm){
    if(!readOnly)clearTimeout(expiryTimer);
    lease=credential;lightingLease=control??'';
  }
  sample=reply.status;canSelect=reply.canSelect;
  if(op==='lighting'){details='Confirmed by the PC.';return true;}
  phase='paired';
}
async function exchange(op,body={}) {
  if(expired()||flight||blocked[op]?.())return false;
  const request=JSON.stringify(body);
  if(remote&&op==='effects'&&body.query){
    const utf8=new TextEncoder();
    if(utf8.encode(body.query).length>64||utf8.encode(request).length>96){
      details='Search is too long. Try a shorter effect name.';paint();return false;
    }
  }
  details='';
  // The controller identifies the request generation, even after a cancellation and a new claim.
  const started=performance.now(), controller=flight=new AbortController();
  const timeout=setTimeout(()=>controller.abort(),8000);
  const timedOut=()=>controller.signal.aborted||performance.now()-started>=8000;
  paint();
  const headers={'Content-Type':'application/json'};
  if(op!=='claim')headers.Authorization='Bearer '+(op==='lighting'?lightingLease:lease);
  let status;
  try {
    const target=new URL(prefix+op,location.origin);
    if(target.origin!==location.origin||!target.pathname.startsWith(prefix)||target.search||target.hash)
      throw new TypeError('Invalid local mobile route');
    // WebKit needs cors mode to send the native Origin without a Referer. The URL and redirects remain restricted.
    const response=await fetch(target,{signal:controller.signal,method:'POST',mode:'cors',credentials:'omit',
      redirect:'error',referrerPolicy:'no-referrer',cache:'no-store',headers,body:request});
    status=response.status;
    const reply=await response.json(), credential=response.headers.get('Prisme-Token');
    const control=response.headers.get('Prisme-Lighting-Token');
    if(flight!==controller||expired())return;
    if(timedOut())throw new Error('Timeout');
    return receive(op,body,started,status,reply,credential,control)===true;
  } catch {
    if(flight===controller){
      if(op==='preview')phase='uncertain'; // Only a fresh read can unlock changes.
      else failed(op,status,timedOut());
    }
    return false;
  } finally {
    clearTimeout(timeout);
    if(flight===controller){flight=undefined;paint();}
  }
}

start.onclick=()=>{$('status').click();$('pair-open').click();};
$('pair-open').onclick=()=>{
  $('overview').hidden=true;$('pairing').hidden=false;
  $('details').focus();
};
$('pair-form').onsubmit=event=>{
  event.preventDefault();
  stopScan();
  const value=invite.value.trim().toLowerCase().replace(/ /g,'');
  invite.value='';
  if(hex(value))exchange('claim',{invite:value});
  else {reset('invalid');paint();invite.focus();}
};
manualButton.onclick=()=>{stopScan();manual=true;paint();invite.focus();};
scanButton.onclick=async()=>{
  if(scanner)return stopScan();
  if(scanButton.hidden||flight)return;
  const run=scanner=new AbortController();
  run.signal.addEventListener('abort',paint,{once:true});
  const timeout=setTimeout(()=>{
    scanMessage(camera.readyState>=2?'No matching QR read. Move closer or enter the invitation manually.':
      'The camera did not start. Check Safari camera permission or enter the invitation manually.');
    run.abort();
  },30000);
  manual=false;invite.value='';reset('idle');
  scanMessage('Opening the camera…');paint();
  let value;
  try {
    const {scanInvitation}=await import('./scan-invitation.mjs');
    value=await scanInvitation(camera,location.origin,run.signal,()=>{
      scanMessage('Aim at the invitation QR on your PC. Move closer so the whole square fills the preview.');
    });
  } catch {
    if(!run.signal.aborted)scanMessage('Scanner or camera unavailable. Enter the invitation manually.');
  } finally {
    clearTimeout(timeout);
    scanner=undefined;
    paint();
  }
  if(value&&!run.signal.aborted&&dialog.open&&!document.hidden){
    scanMessage('');exchange('claim',{invite:value});
  }
};
dialog.addEventListener('close',stopScan);
check.onclick=async()=>{
  if(practice){practice=undefined;paint();}
  await exchange(phase==='pending'?'confirm':'status');
  // Première page du catalogue après la première lecture réussie ; ensuite, seulement sur demande.
  if(studio&&phase==='paired'&&!catalogue)browse(0);
};
cancel.onclick=()=>{
  if(remote&&inSession()){exchange('forget');return;}
  drop('cancelled');invite.focus();
};
// Une lecture explicite par page ; à la borne, le focus clavier passe au bouton encore actif.
for(const [button,other,target] of [[earlier,later,()=>catalogue.index-1],[later,earlier,()=>catalogue.next]])button.onclick=async()=>{
  if(button.disabled||!catalogue)return;
  const focused=document.activeElement===button;
  await browse(target(),catalogue.query);
  if(focused&&button.disabled&&!other.disabled&&!shelf.hidden)other.focus();
};
practiceButton.onclick=()=>{
  if(!canPractice()||flight||expired())return;
  practice=practice?undefined:{...client.demo,status:sample??client.demo.status};paint();
};
window.addEventListener('offline',()=>drop('offline'));
window.addEventListener('pagehide',()=>drop(readOnly?'stale':'idle'));
window.addEventListener('pageshow',event=>{if(event.persisted)drop('stale');});
document.addEventListener('visibilitychange',()=>{
  if(document.hidden)scanner?.abort();
  if(lease||invite.value||flight)drop('stale');
});
paint();
