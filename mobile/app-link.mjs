// Liaison avec le PC : session mémorisée, file des demandes, appairage. Aucun affichage ici.
const GRANT='prisme-trust-lights-grant', DRAFT=GRANT+'-pending', NIL='00000000-0000-0000-0000-000000000000';
const COOKIE_OPS=['finish','lights','lights/app','lights/leave'];
const uuid=/^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i;
const proofValue=v=>typeof v==='string'&&/^[0-9a-f]{64}$/.test(v);
const pk=window.PublicKeyCredential;
export const canSign=window.isSecureContext&&typeof navigator.credentials?.get==='function'&&
  typeof pk?.parseRequestOptionsFromJSON==='function'&&typeof pk.prototype?.toJSON==='function';
export const canEnroll=canSign&&typeof navigator.credentials?.create==='function'&&typeof pk.parseCreationOptionsFromJSON==='function';

// phase : connecting, door, pair, open. note : clé du message à afficher.
// step de l’appairage : 1 invitation, 2 code, 3 clé d’accès, 4 approbation sur le PC.
export const link={phase:'connecting',note:'connecting',busy:false,offline:false,step:0,code:'',until:0,pending:false,fresh:false};
let changed=()=>{}, received=()=>{}, pace=()=>3000;
let id='', token='', epoch=0, lease, retry, pendingId='', proof='', candidate, stopper;
const jobs=[], quiet=[];
let running=false, timer, pollAt=0;

try{
  id=localStorage.getItem(GRANT)||localStorage.getItem('prisme-trust-grant')||'';
  const draft=localStorage.getItem(DRAFT);
  if(uuid.test(draft)&&draft!==id)pendingId=draft;
}catch{}

const wait=ms=>new Promise(next=>setTimeout(next,ms));
const set=patch=>{Object.assign(link,patch);changed();};

async function post(op,body,bearer=''){
  const headers={'Content-Type':'application/json'};
  if(bearer)headers.Authorization='Bearer '+bearer;
  const r=await fetch(new URL('/api/trust/v1/'+op,location.origin),{method:'POST',body:JSON.stringify(body),headers,
    mode:'cors',credentials:COOKIE_OPS.includes(op)?'same-origin':'omit',cache:'no-store',redirect:'error',
    referrerPolicy:'no-referrer',signal:AbortSignal.timeout(8000)});
  if(!r.ok)throw Object.assign(new Error('Request refused'),{status:r.status});
  return [r.status===204?null:await r.json(),r.headers.get('Prisme-Token'),r.status];
}

const level=v=>Number.isFinite(v)&&v>=0&&v<=100;
function checked(s){
  const ok=s&&typeof s.scene==='string'&&typeof s.on==='boolean'&&typeof s.writable==='boolean'&&level(s.brightness)&&
    Array.isArray(s.devices)&&s.devices.every(d=>typeof d.id==='string'&&typeof d.name==='string'&&
      typeof d.on==='boolean'&&typeof d.available==='boolean'&&level(d.brightness))&&
    s.look&&Number.isInteger(s.look.scene)&&Array.isArray(s.look.params)&&Array.isArray(s.look.colors)&&
    s.look.colors.every(c=>/^#[0-9a-f]{6}$/.test(c))&&typeof s.sync?.state==='string'&&typeof s.pc?.name==='string';
  if(!ok)throw Error('Invalid lighting state');
  return s;
}
function accept(value){
  const state=checked(value);
  pollAt=performance.now()+(state.pending?400:pace(state));
  link.offline=false;
  // Une erreur d’affichage ne doit pas passer pour une coupure du PC.
  try{received(state);}catch(error){setTimeout(()=>{throw error;});}
}

// ---------- File : une demande à la fois, les gestes passent avant les lectures et les vignettes ----------
function submit(op,body,{key,low=false,patient=true}={}){
  return new Promise((done,fail)=>{
    const list=low?quiet:jobs;
    const old=key?list.findIndex(j=>j.key===key):-1;
    // Un geste plus récent sur le même réglage remplace celui qui attendait encore.
    if(old>=0)list.splice(old,1)[0].done();
    list.push({op,body,key,done,fail,low,patient,at:Date.now()});
    pump();
  });
}
export const act=(action,options)=>submit('lights/app',{do:action},options);
export const light=(patch,options)=>submit('lights',patch,options);
export function refresh(){pollAt=0;pump();}
export const idle=()=>!jobs.length;

async function pump(){
  if(running||link.phase!=='open')return;
  running=true;
  clearTimeout(timer);
  const current=epoch, live=()=>current===epoch;
  while(live()){
    const job=jobs.shift();
    // Un geste fait juste avant de verrouiller le téléphone part encore, mais pas des heures plus tard.
    if(job)await(Date.now()-job.at>10000?job.done():perform(job,live));
    else if(document.hidden)break;
    else if(performance.now()>=pollAt)await perform({op:'lights',body:{},patient:false,done(){},fail(){}},live);
    else if(quiet.length)await perform(quiet.shift(),live);
    else break;
  }
  if(!live())return;
  running=false;
  if(!document.hidden)timer=setTimeout(pump,Math.max(30,pollAt-performance.now()));
}
async function perform(job,live){
  for(let tries=0;;tries++){
    try{
      const [data]=await post(job.op,{id,...job.body,lang:navigator.language},token);
      if(!live())return;
      if(job.op==='lights')accept(data);
      else if(data.state)accept(data.state);
      job.done(data);
      return;
    }catch(error){
      if(!live())return;
      if(error.status===401){end('ended');return;}
      if(error.status===409){
        // Le PC applique encore la demande d’avant, ou un de ses dialogues est ouvert.
        if(job.low&&Date.now()-job.at<30000){
          quiet.push(job);
          await wait(250);
          return;
        }
        if(job.patient&&Date.now()-job.at<7000){
          await wait(150+Math.min(tries,6)*60);
          if(!live())return;
          if(job.key&&jobs.some(j=>j.key===job.key)){job.done();return;}
          continue;
        }
        pollAt=performance.now()+400;
      }else{
        // Sans réponse valable, l’affichage garde le dernier état connu et le dit.
        if(!link.offline&&!(error.status<500))set({offline:true});
        pollAt=performance.now()+3000;
      }
      job.fail(error);
      return;
    }
  }
}

// ---------- Session ----------
function drop(){
  epoch++;
  clearTimeout(timer);clearTimeout(retry);clearTimeout(lease);
  for(const job of [...jobs.splice(0),...quiet.splice(0)])job.done();
  running=false;token='';link.offline=false;link.busy=false;
  stopper?.abort();stopper=undefined;
}
function forgetPairing(){proof='';candidate=undefined;link.code='';link.until=0;link.step=0;}
function end(note){
  drop();forgetPairing();
  set({phase:'door',note:pendingId?'approve':note,pending:!!pendingId});
}
function enter(state,grant){
  id=grant;
  try{localStorage.setItem(GRANT,id);}catch{}
  link.phase='open';link.note='';link.busy=false;
  accept(state);
  changed();
  pump();
}
async function open(selected,bearer){
  const [state]=await post('lights',{id:selected,lang:navigator.language},bearer);
  checked(state);
  if(!uuid.test(state.id)||state.id===NIL||selected!==NIL&&state.id!==selected)throw Error('Invalid grant');
  return state;
}
async function restore(){
  const current=++epoch, live=()=>current===epoch;
  clearTimeout(retry);
  link.busy=true;
  try{
    const state=await open(NIL,'');
    if(live())enter(state,state.id);
  }catch(error){
    if(!live())return;
    link.busy=false;
    if(error.status===401)set({phase:'door',note:pendingId?'approve':id?'again':'welcome',pending:!!pendingId});
    else{
      set({phase:'connecting',note:'unreachable'});
      retry=setTimeout(resume,3000);
    }
  }
}
function resume(){
  if(document.hidden||link.busy)return;
  if(link.phase==='connecting')restore();
  else if(link.phase==='open')refresh();
}
export function start(handlers){
  ({changed,received,pace}=handlers);
  document.addEventListener('visibilitychange',()=>document.hidden?clearTimeout(timer):resume());
  window.addEventListener('pageshow',event=>{if(event.persisted)resume();});
  window.addEventListener('online',resume);
  restore();
}

// Une étape à la fois. Une réponse arrivée après une annulation est ignorée.
async function run(task,conflict='refused'){
  if(link.busy)return;
  const current=epoch, live=()=>current===epoch;
  set({busy:true,note:''});
  try{await task(live);}
  catch(error){
    if(live())link.note=error.status===409?conflict:error.name==='NotAllowedError'||error.name==='AbortError'?'cancelled':
      error.name==='InvalidStateError'?'known':error.status===401&&link.step===3?'late':error.status===403?'locked':'refused';
  }finally{if(live())set({busy:false});}
}
async function credential(call){
  const run=stopper=new AbortController();
  try{return await call(run.signal);}finally{if(stopper===run)stopper=undefined;}
}

export const signIn=()=>run(async live=>{
  let selected=pendingId||(uuid.test(id)?id:NIL);
  const [challenge]=await post('begin',{id:selected}).catch(error=>{
    // Identifiant périmé : laisser le PC retrouver l’appareil.
    if(pendingId||selected===NIL||error.status!==401)throw error;
    selected=NIL;
    return post('begin',{id:NIL});
  });
  if(!live())return;
  // Le PC ne nomme l’appareil que s’il l’a cherché lui-même.
  if(selected===NIL)selected=challenge.id;
  if(!uuid.test(selected))throw Error('Invalid grant');
  const answer=await credential(signal=>navigator.credentials.get({signal,
    publicKey:pk.parseRequestOptionsFromJSON(challenge.options.publicKey)}));
  if(!live()||!answer)return;
  const [session,bearer]=await post('finish',{id:selected,ceremony:challenge.ceremony,credential:answer.toJSON()});
  if(!live())return;
  if(session.state!=='trusted')throw Error('Invalid session');
  link.fresh=!!pendingId;
  // La session est mémorisée : l’ouvrir comme au lancement, qui réessaie sans Face ID si le PC est occupé.
  if(session.remembered===true){id=session.id;discard();return restore();}
  // Accord sans droit d’éclairage : lecture seule pendant 90 s.
  if(!proofValue(bearer)||!Number.isFinite(session.readForMs)||session.readForMs<=0)throw Error('Invalid lease');
  if(selected===NIL){
    if(!uuid.test(session.id)||session.id===NIL)throw Error('Invalid grant');
    selected=session.id;
  }
  const until=performance.now()+Math.min(90000,session.readForMs);
  const state=await open(selected,bearer);
  if(!live())return;
  discard();
  token=bearer;
  lease=setTimeout(()=>end('expired'),until-performance.now());
  enter(state,selected);
});

export async function leave(){
  const bearer=token, grant=id;
  let note='left';
  // Sans réponse du PC, la session mémorisée existe peut-être encore : ne pas annoncer le contraire.
  try{await post(bearer?'leave':'lights/leave',{id:grant},bearer);}catch(error){if(error.status!==401)note='refused';}
  end(note);
}

// ---------- Appairage ----------
function discard(){
  try{if(pendingId&&localStorage.getItem(DRAFT)===pendingId)localStorage.removeItem(DRAFT);}catch{}
  pendingId='';link.pending=false;
}
export function pair(){drop();forgetPairing();set({phase:'pair',step:1,note:''});}
// Un téléphone déjà approuvé retrouve sa session, un nouveau revient à l’accueil.
export function cancelPair(){drop();discard();forgetPairing();set({phase:'connecting',note:'connecting'});restore();}

export const claim=value=>run(async live=>{
  const invite=value.trim().toLowerCase().replace(/ /g,'');
  if(!/^[0-9a-f]{64}$/.test(invite)){link.note='invalid';return;}
  const [data,next]=await post('claim',{invite});
  if(!live())return;
  if(!/^\d{6}$/.test(data.code)||!proofValue(next))throw Error('Invalid comparison');
  proof=next;
  Object.assign(link,{code:data.code,step:2,until:Number.isFinite(data.expiresInMs)?Date.now()+data.expiresInMs:0});
},'restart');

export async function scan(camera,frameReady){
  const run=stopper=new AbortController();
  const limit=setTimeout(()=>run.abort(),30000);
  const current=epoch;
  try{
    const {scanInvitation}=await import('./scan-invitation.mjs');
    const value=await scanInvitation(camera,location.origin,run.signal,frameReady);
    if(current!==epoch||link.step!==1)return;
    if(value)await claim(value);
    else set({note:'unread'});
  }catch{if(current===epoch&&link.step===1)set({note:'nocamera'});}
  finally{clearTimeout(limit);if(stopper===run)stopper=undefined;}
}
export const stopScan=()=>stopper?.abort();

export const confirm=()=>run(async live=>{
  const [,next,status]=await post('confirm',{},proof);
  if(!live())return;
  if(status===202){link.note='waiting';return;}
  if(status!==200||!proofValue(next)||next===proof)throw Error('Invalid pairing');
  proof=next;
  link.step=3;
  await prepare(live);
},'restart');

async function prepare(live){
  // Un iPhone écrit aussi « Mac OS X », et un iPad peut se présenter comme un Mac : l’iPhone passe en premier.
  const {userAgent,maxTouchPoints}=navigator;
  const name=/iPhone/.test(userAgent)?'iPhone':/iPad/.test(userAgent)||/Mac/.test(userAgent)&&maxTouchPoints>1?'iPad':undefined;
  // Un téléphone connecté le prouve par sa session : sa nouvelle clé remplacera l’ancienne.
  if(id)await post('lights/app',{id:NIL,do:{kind:'relink'}}).catch(()=>{});
  if(!live())return;
  const [data]=await post('enroll',name?{name}:{},proof);
  if(!live())return;
  if(!uuid.test(data.id))throw Error('Invalid candidate');
  candidate={id:data.id,until:Math.min(Date.now()+(data.options.publicKey.timeout||60000),link.until||Infinity),publicKey:pk.parseCreationOptionsFromJSON(data.options.publicKey)};
}
export const createKey=()=>run(async live=>{
  if(!candidate)return prepare(live);
  // Trop tard, le PC refuserait la clé : ne pas en laisser une inutile sur le téléphone.
  if(Date.now()>=candidate.until){link.note='late';return;}
  const made=await credential(signal=>navigator.credentials.create({publicKey:candidate.publicKey,signal}));
  if(!live()||!made)return;
  const [,,status]=await post('register',{id:candidate.id,credential:made.toJSON()},proof);
  if(!live())return;
  if(status!==202)throw Error('Registration not confirmed');
  // La réponse 202 ne fait qu’attendre l’accord du PC : garder l’ancien identifiant jusqu’à la connexion.
  pendingId=candidate.id;
  let note='approve';
  try{localStorage.setItem(DRAFT,pendingId);}catch{note='keep';}
  forgetPairing();
  Object.assign(link,{pending:true,phase:'pair',step:4,note});
},'restart');
