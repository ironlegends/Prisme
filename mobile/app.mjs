// App du téléphone : écrans, animations et gestes. La liaison avec le PC vit dans app-link.mjs,
// la structure des écrans dans app-frame.mjs et l’outillage dans app-kit.mjs.
import {link,start,act,light,refresh,signIn,leave,pair,cancelPair,claim,scan,stopScan,confirm,createKey,canSign,canEnroll} from './app-link.mjs';
import {$,Reel,T,fr,html,icon,logo,many,mark,pct,put,say,setFrench,still,wait} from './app-kit.mjs';
import {range,shell} from './app-frame.mjs';
import {PROFILE_DO,confirmSheet,every,nameLeft,nameSheet,named,profileSheet,profiles} from './app-profiles.mjs';
import {RULE_DO,automations,grab,leaving,menuSheet,readRules,reopen,ruleEditor,settled,stepSheet,typed} from './app-rules.mjs';
import {PAGES,gestures,monitor,play as reveal,read as readUsage} from './app-usage.mjs';
import {CURVE_DO,curveEditor,drag,leaveCurve,mini,reopenCurve,tryAt} from './app-curves.mjs';

const app=$('app');
export const EX='cubic-bezier(.16,1,.3,1)', IO='cubic-bezier(.76,0,.24,1)', OUT='cubic-bezier(.55,.055,.675,.19)';

// ---------- État de l’écran. S est le dernier état reçu du PC ----------
const TABS=['studio','effets','appareils','systeme','plus'];
export const ui={phase:'',tab:'studio',stack:[],cat:'all',q:'',page:0,seg:'mon',shuffle:false,scene:-1,detail:-1,dev:'',fan:0,prof:-1,sheet:''};
export let S, cat, profs, loop, sys;
let phones;
export const held=new Map();
const hold=(key,value,ms=Infinity)=>held.set(key,{value,until:performance.now()+ms});
// Une valeur réglée ici reste affichée tant que le doigt la tient, puis le temps que le PC la reprenne.
let pressed;
export function val(key,fallback){
  const h=held.get(key);
  if(h&&(performance.now()<=h.until||pressed?.key()===key))return h.value;
  held.delete(key);
  return fallback;
}
export const current=()=>ui.stack.at(-1)||(link.phase==='open'?ui.tab:link.phase==='pair'?'pair':'door');
export const screen=name=>$('s-'+name);

function build(){
  document.documentElement.lang=T('en','fr');
  put(app,shell());
  for(const sheet of app.querySelectorAll('.sheet'))dragToClose(sheet);
  $('q').value=ui.q;
  ui.scene=-1;ui.sheet='';toastUp=false;
}

// ---------- Reçus : ambre à l’envoi, menthe quand le PC a pris en charge, rose avec le motif ----------
let toastUp=false, toastEnd, toastAt=0, turn=0;
export function toast(text,state='ok'){
  const el=$('toast');
  el.className=`toast ${state}${ui.sheet?' up':''}`;
  el.lastElementChild.textContent=text;
  clearTimeout(toastEnd);
  if(state==='sent')toastAt=performance.now();
  if(!toastUp)el.animate([{transform:'translate(-50%,16px)',opacity:0},{transform:'translate(-50%,0)',opacity:1}],{duration:still.matches?1:420,easing:EX,fill:'forwards'});
  toastUp=true;
  toastEnd=setTimeout(fade,state==='sent'?9000:state==='bad'?4500:1500);
}
export function fade(){
  if(!toastUp)return;
  toastUp=false;
  clearTimeout(toastEnd);
  $('toast').animate([{transform:'translate(-50%,0)',opacity:1},{transform:'translate(-50%,10px)',opacity:0}],{duration:still.matches?1:260,easing:OUT,fill:'forwards'});
}
export const failure=error=>error.status===409?T('The PC is busy. Close any Prisme message open there, then try again.','Le PC est occupé. Ferme le message de Prisme s’il y en a un à l’écran, puis réessaie.'):
  T('Not confirmed. Check the PC and try again.','Demande non confirmée. Vérifie le PC et réessaie.');
export async function ask(label,job,{key,value,done}={}){
  const mine=++turn;
  if(key)hold(key,value);
  toast(T('Sending: ','Envoi : ')+label,'sent');
  render();
  try{
    const reply=await job;
    // Sans réponse : un geste plus récent a pris la place, ou la session est close.
    if(!reply){if(mine===turn)fade();return;}
    if(key&&held.has(key))held.get(key).until=reply.refused?0:performance.now()+1200;
    if(reply.refused){toast(reply.refused,'bad');return;}
    await wait(Math.max(0,toastAt+350-performance.now()));
    if(mine===turn)toast(done||T('Taken by the PC','Pris en charge par le PC'));
    return reply;
  }catch(error){
    held.delete(key);
    toast(failure(error),'bad');
  }finally{render();}
}
export const read=kind=>act({kind},{key:'read:'+kind,patient:false}).catch(()=>{});

// ---------- Navigation ----------
const marks=el=>[...el.querySelectorAll('[data-st]')].filter(e=>e.offsetParent);
function stagger(root){
  if(still.matches)return;
  marks(root).forEach((el,i)=>el.animate([{opacity:0,transform:'translateY(14px)'},{opacity:1,transform:'none'}],{duration:520,delay:90+Math.min(i,8)*55,easing:EX,fill:'backwards'}));
}
function settle(){
  const now=current();
  for(const el of app.querySelectorAll('.scr'))el.inert=el.id!=='s-'+now||!!ui.sheet;
  $('tabs').inert=!!ui.sheet||now==='pair';
  app.classList.toggle('solo',link.phase!=='open'||now==='pair');
  for(const b of $('tabs').querySelectorAll('button'))b.dataset.v===ui.tab?b.setAttribute('aria-current','page'):b.removeAttribute('aria-current');
  $('ind').style.transform=`translateX(${TABS.indexOf(ui.tab)*100}%)`;
}
function base(name){
  closeStack();
  for(const el of app.querySelectorAll('.scr'))el.classList.toggle('act',el.id==='s-'+name);
  settle();
}
function showTab(name){
  if(ui.stack.length)closeStack();
  const from=ui.tab, a=screen(from), b=screen(name);
  if(from===name){settle();entered();b.scrollTo({top:0,behavior:still.matches?'auto':'smooth'});return;}
  const dir=TABS.indexOf(name)>TABS.indexOf(from)?1:-1;
  ui.tab=name;
  a.animate([{opacity:1,transform:'none'},{opacity:0,transform:still.matches?'none':`translateX(${-dir*18}px)`}],{duration:still.matches?120:200,easing:OUT}).onfinish=()=>{if(ui.tab!==from)a.classList.remove('act');};
  b.classList.add('act');
  b.scrollTop=0;
  settle();entered();
  b.animate([{opacity:0,transform:still.matches?'none':`translateX(${dir*26}px)`},{opacity:1,transform:'none'}],{duration:still.matches?160:420,easing:EX,delay:still.matches?0:60,fill:'backwards'});
  stagger(b);
}
// La vignette d’un effet s’agrandit jusqu’à l’image du détail, et l’inverse au retour.
function morph(from){
  const a=from.getBoundingClientRect(), b=$('dHero').getBoundingClientRect();
  return `translate(${a.left-b.left}px,${a.top-b.top}px) scale(${a.width/b.width},${a.height/b.height})`;
}
let origin;
export function push(name,from){
  if(ui.stack.includes(name))return;
  const under=screen(current()), el=screen(name);
  ui.stack.push(name);
  el.classList.add('act');
  el.scrollTop=0;
  origin=from;
  settle();entered();
  if(still.matches)el.animate([{opacity:0},{opacity:1}],{duration:160});
  else if(from){
    el.animate([{backgroundColor:'rgba(7,12,17,0)'},{backgroundColor:'rgba(7,12,17,1)'}],{duration:300,easing:'ease'});
    $('dHero').animate([{transform:morph(from),borderRadius:'16px'},{transform:'none',borderRadius:'22px'}],{duration:560,easing:EX});
  }else{
    el.animate([{transform:'translateX(100%)'},{transform:'none'}],{duration:460,easing:EX});
    under.animate([{transform:'none',opacity:1},{transform:'translateX(-28%)',opacity:.4}],{duration:460,easing:EX});
  }
  for(const r of el.querySelectorAll('.rise')){r.style.animation='none';r.offsetWidth;r.style.animation='';}
}
export function pop(){
  const name=ui.stack.pop();
  if(!name)return;
  const el=screen(name), under=screen(current());
  const gone=()=>{if(!ui.stack.includes(name))el.classList.remove('act');};
  settle();entered();
  if(still.matches)el.animate([{opacity:1},{opacity:0}],{duration:120}).onfinish=gone;
  else if(name==='detail'&&origin?.isConnected){
    el.animate([{opacity:1},{opacity:0}],{duration:340,easing:'ease',delay:80,fill:'forwards'}).onfinish=event=>{gone();event.target.cancel();};
    $('dHero').animate([{transform:'none'},{transform:morph(origin)}],{duration:380,easing:IO});
  }else{
    el.animate([{transform:'none'},{transform:'translateX(100%)'}],{duration:320,easing:IO,fill:'forwards'}).onfinish=event=>{gone();event.target.cancel();};
    under.animate([{transform:'translateX(-28%)',opacity:.4},{transform:'none',opacity:1}],{duration:320,easing:IO});
  }
}
function closeStack(){for(const name of ui.stack.splice(0))screen(name).classList.remove('act');}

// ---------- Feuilles, avec glisser pour fermer ----------
let opener;
export function openSheet(name){
  const el=$('sh-'+name);
  opener=document.activeElement;
  ui.sheet=name;
  render();
  $('toast').classList.add('up');
  el.classList.add('on');
  el.scrollTop=0;
  $('scrim').classList.add('on');
  settle();
  el.animate([{transform:'translateY(105%)'},{transform:'none'}],{duration:still.matches?1:460,easing:EX,fill:'forwards'});
  $('t-'+name).focus({preventScroll:true});
}
export function closeSheet(from='none'){
  if(!ui.sheet)return;
  const el=$('sh-'+ui.sheet), name=ui.sheet;
  ui.sheet='';
  $('scrim').classList.remove('on');
  settle();
  el.animate([{transform:from},{transform:'translateY(105%)'}],{duration:still.matches?1:280,easing:OUT,fill:'forwards'}).onfinish=()=>{if(ui.sheet!==name)el.classList.remove('on');};
  if(opener?.isConnected)opener.focus({preventScroll:true});
}
function dragToClose(sheet){
  const head=sheet.querySelector('.gh');
  let y0, dy=0;
  head.addEventListener('pointerdown',event=>{y0=event.clientY;dy=0;head.setPointerCapture(event.pointerId);});
  head.addEventListener('pointermove',event=>{
    if(y0===undefined)return;
    dy=Math.max(0,event.clientY-y0);
    sheet.getAnimations().forEach(a=>a.cancel());
    sheet.style.transform=`translateY(${dy}px)`;
  });
  const end=()=>{
    if(y0===undefined)return;
    y0=undefined;
    sheet.style.transform='';
    if(dy>90)closeSheet(`translateY(${dy}px)`);
    else sheet.animate([{transform:`translateY(${dy}px)`},{transform:'none'}],{duration:320,easing:EX,fill:'forwards'});
  };
  head.addEventListener('pointerup',end);
  head.addEventListener('pointercancel',end);
}

// ---------- Aperçus calculés par le moteur du PC ----------
const reels=new Map(), asked=new Set();
let hero, heroKey='', heroTime=0, heroFrom=0, heroNext, big, bigFor=-1, clock=0, touched=0;
const view={kind:'frames',scenes:[],w:40,h:25,count:21};
export function thumbs(kind,list){
  const missing=list.filter(i=>!reels.has(kind+i)&&!asked.has(kind+i));
  for(let n=0;n<missing.length;n+=10){
    const batch=missing.slice(n,n+10);
    batch.forEach(i=>asked.add(kind+i));
    act({kind:'frames',scenes:kind==='i'?batch:[],slots:kind==='i'?[]:batch,w:12,h:6,count:16},{low:true}).then(r=>{
      r?.frames.forEach((data,k)=>reels.set(kind+batch[k],new Reel(r,data)));
      wake();
    }).catch(()=>{}).finally(()=>batch.forEach(i=>asked.delete(kind+i)));
  }
}
async function loadHero(){
  const l=S.look, moves=l.animated&&l.speed>0;
  // Pendant un réglage de vitesse, la séquence en cours accélère ou ralentit simplement.
  const speed=held.has('speed')&&hero?.speed&&moves?hero.speed:l.speed;
  const key=JSON.stringify([l.scene,l.colors,l.vertical,l.visual,l.cold,l.hot,moves&&speed]);
  if(key===heroKey)return;
  heroKey=key;
  const refract=ui.scene!==l.scene;
  ui.scene=l.scene;
  try{
    const r=await act({...view,count:moves?view.count:1},{key:'hero'});
    if(!r||key!==heroKey)return;
    const next=new Reel(r,r.frames[0],speed);
    if(hero)unveil(refract);
    hero=next;heroTime=heroFrom=0;heroNext=undefined;
    reels.set('n',next);
    wake();
  }catch{if(key===heroKey)heroKey='';}
}
// La suite du rendu arrive avant la fin de la séquence : le mouvement continue comme sur les LED.
// Après une minute sans toucher l’écran, l’app garde la séquence reçue et ne demande plus rien.
function follow(){
  if(heroNext||!hero.span||heroTime<hero.span*.4||performance.now()-touched>60000)return;
  const key=heroKey, from=heroFrom+hero.span, speed=hero.speed, mine=heroNext={};
  act({...view,from},{key:'follow',low:true}).then(r=>{
    if(r&&key===heroKey&&mine===heroNext)heroNext={reel:new Reel(r,r.frames[0],speed),from};
  }).catch(()=>{});
}
function heroStep(dt){
  if(!still.matches&&!resting()&&hero.speed)heroTime+=dt*val('speed',S.look.speed)/hero.speed;
  if(heroNext?.reel&&heroTime>=hero.span&&heroTime<hero.span*1.2){
    heroTime-=hero.span;
    hero=heroNext.reel;heroFrom=heroNext.from;heroNext=undefined;
  }
  if(!still.matches&&!resting())follow();
  hero.draw($('hNew'),heroTime,val('on',S.on)?.15+.85*val('bri',S.brightness)/100:.3);
}
// Le nouveau rendu se dévoile derrière un bord en biais qui porte les trois traits du logo.
// Une simple retouche se fond dans l’image d’avant.
function unveil(refract){
  const fresh=$('hNew'), old=$('hOld');
  if(!fresh.width)return;
  old.width=fresh.width;old.height=fresh.height;
  old.getContext('2d').drawImage(fresh,0,0);
  if(still.matches||current()!=='studio')return;
  if(!refract){fresh.animate([{opacity:0},{opacity:1}],{duration:450,easing:'ease'});return;}
  const w=$('hero').clientWidth, how={duration:900,easing:EX};
  fresh.animate([{clipPath:'polygon(-20% 0,-20% 0,-40% 100%,-40% 100%)'},{clipPath:'polygon(-20% 0,140% 0,120% 100%,-40% 100%)'}],how);
  $('edge').animate([{transform:'translateX(-60px) skewX(-18deg)',opacity:1},{transform:`translateX(${w*.45}px) skewX(-18deg)`,opacity:1,offset:.55},{transform:`translateX(${w+60}px) skewX(-18deg)`,opacity:0}],how);
  $('hero').animate([{transform:'scale(.985)'},{transform:'none'}],{duration:600,easing:EX});
}
// Trente images par seconde, seulement quand un aperçu est à l’écran.
let running=false, last=0;
const lively=()=>!document.hidden&&link.phase==='open'&&['studio','effets','detail','profils','regle'].includes(current());
export function wake(){last=0;if(!running&&lively()){running=true;requestAnimationFrame(frame);}}
function frame(now){
  if(!lively()){running=false;return;}
  if(now-last>=32){
    const dt=last?Math.min(.1,(now-last)/1000):0, page=current();
    last=now;
    if(!still.matches)clock+=dt;
    if(hero&&S&&page==='studio')heroStep(dt);
    if(page==='detail'){
      const reel=bigFor===ui.detail&&big||reels.get('i'+ui.detail);
      reel?.draw($('dCv'),clock*.8);
    }
    for(const canvas of app.querySelectorAll(`#s-${page} canvas[data-i],.sheet.on canvas[data-i]`))reels.get(canvas.dataset.i)?.draw(canvas,clock*.6);
    if(still.matches){running=false;return;}
  }
  requestAnimationFrame(frame);
}
const resting=()=>val('freeze',S.look.frozen)||S.sync.state==='paused';

// ---------- Studio ----------
function roll(el,value){
  const text=String(value);
  if(el.dataset.n!==String(text.length)){
    put(el,html`${[...text].map(()=>html`<span class="c">${[...'0123456789'].map(d=>html`<span>${d}</span>`)}</span>`)}<em>%</em>`);
    el.dataset.n=text.length;
  }
  el.querySelectorAll('.c').forEach((c,i)=>{c.style.transform=`translateY(${-text[i]}em)`;});
}
export function setRange(id,value,text=pct(value)){
  const input=$(id);
  if(!input)return;
  if(+input.value!==value)input.value=value;
  input.parentElement.style.setProperty('--v',(value-input.min)/(input.max-input.min));
  mark(input,'aria-valuetext',text);
}
export const effect=i=>cat?.effects.find(e=>e.i===i);
const style=e=>`${cat.series[e.s]} · ${LOCAL[e.p]?T('live','en direct'):e.a?T('animated','animé'):T('still','fixe')}`;
const LOCAL=[,()=>T('PC screen','Écran du PC'),()=>T('PC GPU','GPU du PC'),()=>T('PC sound','Son du PC')];
const card=e=>html`<button class="fx press" data-do="fx" data-v="${e.i}"><canvas data-i="i${e.i}" aria-hidden="true"></canvas>${LOCAL[e.p]&&html`<em class="lk">${LOCAL[e.p]()}</em>`}<span>${e.n}</span><small>${style(e)}</small></button>`;
export const profile=(p,cls)=>html`<button class="${cls} press" data-do="profile" data-v="${p.slot}" data-w><canvas data-i="s${p.slot}" aria-hidden="true"></canvas><span>${p.name}</span><small>${p.scene} · ${pct(p.level)}</small></button>`;
const RECENT='prisme-app-recents';
let recents=[];
try{recents=JSON.parse(localStorage.getItem(RECENT))||[];}catch{}
if(!Array.isArray(recents))recents=[];
function remember(i){
  recents=[i,...recents.filter(x=>x!==i)].slice(0,8);
  try{localStorage.setItem(RECENT,JSON.stringify(recents));}catch{}
}
function studio(){
  const l=S.look, name=$('hName');
  say($('pcName'),S.pc.name);
  $('pcDot').className=link.offline?'live off':'live';
  app.style.setProperty('--ca',l.colors[0]);
  app.style.setProperty('--cb',l.colors[1]||l.colors[0]);
  if(name.textContent!==S.scene){
    name.textContent=S.scene||T('No active scene','Aucune scène active');
    if(!still.matches&&ui.scene>=0)name.animate([{transform:'translateY(105%)'},{transform:'none'}],{duration:700,easing:EX,delay:160,fill:'backwards'});
  }
  if(recents[0]!==l.scene)remember(l.scene);
  loadHero();
  const paused=S.sync.state==='paused', frozen=val('freeze',l.frozen), n=S.sync.outputs;
  const motion=paused?T('Paused','En pause'):frozen?T('Frozen','Image figée'):!l.animated&&!l.source?T('Still image','Image fixe'):l.fps?l.fps+T(' fps',' i/s'):T('Live','En direct');
  const where=n?T(`output on ${many(n,'device','')}`,`sortie active sur ${many(n,'','appareil')}`):T('manual light','lampe réglée à part');
  say($('hMeta'),val('on',S.on)?`${motion} · ${where}`:T('Lighting off','Éclairage éteint'));
  $('hDot').className=link.offline||paused||frozen?'live off':val('on',S.on)?'live':'live no';
  mark($('fav'),'aria-pressed',val('fav:'+l.scene,l.favorite));
  const rest=paused||frozen, path=rest?'M7 4v16l13-8Z':'M7 5h3.5v14H7zM13.5 5H17v14h-3.5z', sign=$('pIcon');
  if(sign.getAttribute('d')!==path){
    const first=!sign.hasAttribute('d');
    sign.setAttribute('d',path);
    if(!first)sign.parentElement.animate([{transform:'scale(.6) rotate(-30deg)',opacity:.3},{transform:'none',opacity:1}],{duration:still.matches?1:360,easing:EX});
  }
  mark($('pause'),'aria-label',rest?T('Resume','Reprendre'):T('Pause','Mettre en pause'));
  mark($('shuf'),'aria-pressed',ui.shuffle);
  const level=val('bri',S.brightness);
  setRange('bri',level);roll($('roll'),level);
  const first=l.params[0];
  say($('tSet'),first==='speed'?`${T('Speed','Vitesse')} ${pct(val('speed',l.speed))}`:l.params.slice(0,2).map(label).join(', '));
  const lit=S.devices.filter(d=>d.on).length;
  say($('tDev'),T(`${lit} of ${S.devices.length} on`,`${lit} sur ${S.devices.length} allumés`));
  if(profs){
    put($('profs'),profs.length?profs.map(p=>profile(p,'prof')):html`<p class="note">${T('No profile yet. Tap “See all” to create the first one.','Aucun profil pour l’instant. Touche « Tout voir » pour créer le premier.')}</p>`);
    thumbs('s',profs.map(p=>p.slot));
  }
  if(cat){
    const spare=cat.effects.filter(e=>e.f||e.a).sort((a,b)=>b.f-a.f).map(e=>e.i);
    const list=[...new Set([...recents,...spare])].map(effect).filter(Boolean).slice(0,4);
    put($('recents'),list.map(card));
    thumbs('i',list.map(e=>e.i));
  }
  markCurrent();
}
function markCurrent(){for(const el of app.querySelectorAll('.fx[data-do=fx]'))el.classList.toggle('cur',+el.dataset.v===S?.look.scene);}

// ---------- Effets ----------
export const plain=text=>text.normalize('NFD').replace(/\p{M}/gu,'').toLowerCase();
const isFav=e=>val('fav:'+e.i,e.i===S.look.scene?S.look.favorite:e.f);
function effects(fresh){
  if(!cat){say($('fxCount'),T('Loading…','Lecture du catalogue…'));$('pager').hidden=true;return;}
  const q=plain(ui.q.trim());
  const list=cat.effects.filter(e=>(!q||plain(e.n).includes(q))&&
    (ui.cat==='all'||(ui.cat==='fav'?isFav(e):ui.cat==='anim'?e.a:ui.cat==='still'?!e.a:e.s===+ui.cat)));
  const pages=Math.max(1,Math.ceil(list.length/40));
  ui.page=Math.min(ui.page,pages-1);
  const page=list.slice(ui.page*40,ui.page*40+40);
  const chips=[['all',T('All','Toutes')],['fav',T('Favorites','Favoris')],['anim',T('Animated','Animées')],['still',T('Still','Fixes')],
    ...cat.series.map((name,i)=>[String(i),name]).slice(1)];
  if(put($('cats'),chips.map(([v,name])=>html`<button class="chip" data-do="cat" data-v="${v}">${name}</button>`)))fresh=true;
  for(const el of $('cats').children)mark(el,'aria-pressed',el.dataset.v===ui.cat);
  say($('fxCount'),many(list.length,'effect','effet'));
  const changed=put($('fxg'),page.map(card));
  $('fxEmpty').hidden=list.length>0;
  say($('fxEmpty'),q||ui.cat!=='fav'?T('No matching effect.','Aucune scène trouvée.'):T('No favorite yet. Tap the star on an effect.','Aucun favori pour l’instant. Touche l’étoile d’un effet.'));
  $('pager').hidden=pages<2;
  say($('pgTxt'),T(`Page ${ui.page+1} of ${pages}`,`Page ${ui.page+1} sur ${pages}`));
  $('pgPrev').disabled=!ui.page;$('pgNext').disabled=ui.page>=pages-1;
  thumbs('i',page.map(e=>e.i));
  markCurrent();
  if(changed)wake();
  if(changed&&fresh&&!still.matches)[...$('fxg').children].forEach((c,i)=>c.animate([{opacity:0,transform:'translateY(16px) scale(.97)'},{opacity:1,transform:'none'}],{duration:480,delay:Math.min(i,10)*40,easing:EX,fill:'backwards'}));
}
const label=name=>({speed:T('Speed','Vitesse'),a:T('Color A','Couleur A'),b:T('Color B','Couleur B'),palette:'Palette',orientation:'Direction',
  display:T('Source screen','Écran source'),smoothing:T('LED smoothing','Lissage LED'),blur:T('LED blur','Flou des LED'),
  cold:T('Cold threshold','Seuil froid'),hot:T('Hot threshold','Seuil chaud'),visual:T('Visualizer','Visualiseur')})[name]||name;
function detail(){
  const e=effect(ui.detail);
  if(!e)return;
  say(screen('detail').querySelector('.back span'),ui.tab==='studio'?'Studio':T('Effects','Effets'));
  say($('dName'),e.n);say($('dSub'),style(e));
  put($('dParams'),cat.params[e.p].map(name=>html`<span>${label(name)}</span>`));
  mark($('dFav'),'aria-pressed',isFav(e));
  say($('dNote'),e.p===1?T('This preview is an example. The PC never sends its screen to the phone.','Cet aperçu est un exemple : le PC n’envoie jamais l’image de son écran au téléphone.'):
    e.p===3?T('This preview is an example. The PC listens to its own audio output, never a microphone.','Cet aperçu est un exemple : le PC écoute sa propre sortie audio, jamais un micro.'):
    e.p===2?T('This preview is an example. The color follows the GPU temperature of the PC.','Cet aperçu est un exemple : la couleur suit la température du GPU du PC.'):
    T('The preview comes from the same engine as the PC gallery.','L’aperçu vient du même moteur que la galerie du PC, jamais d’une capture d’écran.'));
}
async function openDetail(i,from){
  ui.detail=i;
  detail();
  push('detail',from);
  if(bigFor===i)return;
  const e=effect(i);
  const r=await act({kind:'frames',scenes:[i],w:32,h:24,count:e.a?21:1},{key:'detail'}).catch(()=>{});
  if(r&&ui.detail===i){big=new Reel(r,r.frames[0]);bigFor=i;wake();}
}

// ---------- Réglages de l’effet ----------
const SWATCH=['#17f4b7','#7b27fa','#ffc377','#ef8ecb','#8dd9ff','#f62e0a'];
const slider=(name,min,max)=>html`<div><span class="l">${label(name)}<b id="v-${name}"></b></span><div class="mini">${range(name,label(name),min,max)}</div></div>`;
const swatches=slot=>html`<div><span class="l">${label(slot?'b':'a')}</span><div class="sws" role="group" aria-label="${label(slot?'b':'a')}">${SWATCH.map(c=>html`<button class="swc press" data-do="color" data-slot="${slot}" data-c="${c}" data-w aria-label="${label(slot?'b':'a')} ${c}"></button>`)}<label class="swc any" data-any="${slot}"><input type="color" data-slot="${slot}" data-w aria-label="${T('Another color','Autre couleur')}"></label></div></div>`;
const chooser={
  speed:()=>slider('speed',0,100),smoothing:()=>slider('smoothing',0,100),blur:()=>slider('blur',0,20),
  cold:()=>slider('cold',0,119),hot:()=>slider('hot',1,120),a:()=>swatches(0),b:()=>swatches(1),
  palette:()=>cat&&html`<div class="col"><span class="l">Palette</span><div class="pals">${cat.palettes.map((p,i)=>html`<button class="pal press" data-do="palette" data-v="${i}" data-a="${p.colors[0]}" data-b="${p.colors[1]}" data-w><i></i>${p.name}</button>`)}</div></div>`,
  orientation:()=>html`<div><span class="l">Direction</span><div class="sws"><button class="chip" data-do="direction" data-v="h" data-w>${T('Horizontal','Horizontale')}</button><button class="chip" data-do="direction" data-v="v" data-w>${T('Vertical','Verticale')}</button></div></div>`,
  display:()=>S.look.displays>0&&html`<div><span class="l">${label('display')}</span><div class="sws">${Array.from({length:S.look.displays},(_,i)=>html`<button class="chip" data-do="display" data-v="${i}" data-w>${i+1}</button>`)}</div></div>`,
  visual:()=>cat&&html`<div><label class="l" for="visual">${label('visual')}</label><select class="pick" id="visual" data-w>${cat.visuals.map((name,i)=>html`<option value="${i}">${name}</option>`)}</select></div>`,
};
function settings(){
  const l=S.look, on=val('on',S.on), body=$('b-reglages');
  say($('t-reglages'),T('Effect settings','Réglages de l’effet'));
  say($('u-reglages'),`${S.scene} · ${T('only this effect’s own settings appear','seuls ses réglages natifs apparaissent')}`);
  put(body,html`<div class="fld">${l.params.map(name=>chooser[name]?.())}</div><button class="btn sec2 press wide" data-do="all" data-w id="power"></button>
    <p class="note">${T('Turning off cuts the lighting, not the computer. Nothing is saved to a profile.','Éteindre coupe l’éclairage, pas l’ordinateur. Rien n’est enregistré dans un profil.')}</p>`);
  say($('power'),on?T('Turn lighting off','Éteindre l’éclairage'):T('Turn lighting on','Rallumer l’éclairage'));
  for(const name of ['speed','smoothing','blur','cold','hot'])if(l.params.includes(name)){
    const v=val(name,l[name]??0), text=name==='blur'?String(v):name==='cold'||name==='hot'?v+' °C':pct(v);
    setRange(name,v,text);say($('v-'+name),text);
  }
  for(const el of body.querySelectorAll('.swc[data-c]')){
    el.style.setProperty('--c',el.dataset.c);
    mark(el,'aria-pressed',val('c'+el.dataset.slot,l.colors[el.dataset.slot])===el.dataset.c);
  }
  for(const el of body.querySelectorAll('.any')){
    const color=val('c'+el.dataset.any,l.colors[el.dataset.any]), own=!SWATCH.includes(color);
    mark(el,'aria-pressed',own);
    el.style.background=own?color:'';
    if(document.activeElement!==el.firstElementChild)el.firstElementChild.value=color;
  }
  for(const el of body.querySelectorAll('.pal')){
    el.style.setProperty('--a',el.dataset.a);el.style.setProperty('--b',el.dataset.b);
    mark(el,'aria-pressed',+el.dataset.v===val('palette',l.palette));
  }
  const vertical=val('vertical',l.vertical), display=val('display',l.display);
  for(const el of body.querySelectorAll('[data-do=direction]'))mark(el,'aria-pressed',(el.dataset.v==='v')===vertical);
  for(const el of body.querySelectorAll('[data-do=display]'))mark(el,'aria-pressed',+el.dataset.v===display);
  const visual=$('visual');
  if(visual&&document.activeElement!==visual)visual.value=val('visual',l.visual);
}

// ---------- Appareils ----------
const NEEDS_RGB=['ram','ram89','ram91','gpu'];
// Un appareil à plusieurs zones porte leur liste. Le téléphone vise l’appareil entier ou une seule zone.
const find=id=>S.devices.flatMap(d=>[d,...d.zones||[]]).find(d=>d.id===id);
const zones=d=>many(d.zones?.length||1,'zone','zone');
const absent=d=>!NEEDS_RGB.includes(d.id)?T('Unavailable','Indisponible'):d.source==='SMBus'?T('Unavailable. Select the RAM on the PC.','Indisponible. Sélectionne la RAM sur le PC.'):T('Unavailable. Connect OpenRGB on the PC.','Indisponible. Connecte OpenRGB sur le PC.');
const clockText=s=>{
  const d=new Date(s*1000), time=fr?`${d.getHours()} h ${String(d.getMinutes()).padStart(2,'0')}`:d.toLocaleTimeString([],{hour:'numeric',minute:'2-digit'});
  return d.toDateString()===new Date().toDateString()?time:`${d.toLocaleDateString(fr?'fr-CA':'en',{day:'numeric',month:'short'})}, ${time}`;
};
function devices(){
  const y=S.sync, state=y.state;
  say($('dvCount'),`${many(y.zones,'zone','zone')} · ${y.leds} LED`);
  $('syBd').className=state==='on'?'bd':state==='paused'?'bd p':'bd z';
  say($('syT'),state==='on'?T('In sync','Synchronisé'):state==='paused'?T('Paused','En pause'):T('Stopped','Arrêté'));
  say($('syS'),state==='on'?`${y.since?T(`Since ${clockText(y.since)}`,`Depuis ${clockText(y.since)}`)+' · ':''}${many(y.outputs,'output','sortie')}`:
    state==='paused'?T('Capture and outputs suspended','Capture et sorties suspendues'):T('No output is open','Aucune sortie ouverte'));
  put($('syB'),state==='off'?html`<button class="btn sec2 press" data-do="sync" data-v="start" data-w>${T('Start','Démarrer')}</button>`:
    html`<button class="btn sec2 press" data-do="sync" data-v="${state==='on'?'pause':'resume'}" data-w>${state==='on'?'Pause':T('Resume','Reprendre')}</button><button class="btn dng press" data-do="sync" data-v="stop" data-w>${T('Stop','Arrêter')}</button>`);
  mark($('all'),'aria-checked',val('on',S.on));
  put($('devs'),S.devices.length?S.devices.map(d=>html`<div class="dev" data-st data-id="${d.id}"><button class="go" data-do="dev" data-v="${d.id}"><span class="ic">${icon(d.kind)}</span><span><b>${d.name}</b><small>${!d.available?absent(d):d.source==='USB'&&d.leds?`${zones(d)} · ${d.leds} LED`:`${d.source} · ${zones(d)}`}</small><span class="leds">${Array.from({length:16},()=>html`<i></i>`)}</span></span></button><span class="rt"><span class="pct"></span><button class="sw" role="switch" data-do="power" data-v="${d.id}" data-w="${d.available?'':'off'}" aria-label="${d.name}"></button></span></div>`):
    html`<p class="empty">${T('No device available','Aucun appareil disponible')}</p>`);
  for(const d of S.devices){
    const el=$('devs').querySelector(`[data-id="${CSS.escape(d.id)}"]`), on=val('d:'+d.id,d.on), parts=d.zones||[];
    const lit=parts.filter(z=>z.on).length, mixed=parts.some(z=>z.brightness!==d.brightness);
    el.classList.toggle('off',!on);el.classList.toggle('gone',!d.available);el.classList.toggle('mark',!!S.identify&&[d,...parts].some(z=>z.id===S.identify));
    say(el.querySelector('.pct'),!on?T('Off','Éteint'):lit&&lit<parts.length?T(`${lit} of ${parts.length}`,`${lit} sur ${parts.length}`):(mixed?'≈ ':'')+pct(val('b:'+d.id,d.brightness)));
    mark(el.querySelector('.sw'),'aria-checked',on);
    const colors=on&&d.colors?d.colors.match(/.{6}/g)||[]:[];
    el.querySelectorAll('.leds i').forEach((led,i)=>{led.style.backgroundColor=colors.length?'#'+colors[Math.floor(i*colors.length/16)]:'';});
  }
}
function device(){
  const d=find(ui.dev);
  if(!d){closeSheet();return;}
  const whole=S.devices.find(x=>x===d||x.zones?.includes(d)), several=whole.zones?.length>1;
  const on=val('d:'+d.id,d.on), only=S.only===d.id, name=T(`Brightness of ${d.name}`,`Luminosité de ${d.name}`);
  say($('t-appareil'),d.name);
  say($('u-appareil'),d.available?`${d.source} · ${zones(d)}${d.leds?` · ${d.leds} LED`:''}`:absent(d));
  put($('b-appareil'),html`<div class="fld">${several&&html`<div class="col"><span class="l">Zone</span><div class="pals">${[whole,...whole.zones].map(z=>html`<button class="chip" data-do="zone" data-v="${z.id}">${z===whole?T('All','Toutes'):z.name.slice(whole.name.length+3)}</button>`)}</div></div>`}
      <div><span class="l">${T('Brightness','Luminosité')}<b id="v-dev"></b></span><div class="mini">${range('dev',name)}</div></div>
      <div><span class="l">${T('Output','Sortie')}</span><span class="small" id="dvOut"></span>${several&&html`<button class="sw" id="dvOn" role="switch" data-do="power" data-v="${d.id}" data-w="${d.available?'':'off'}" aria-label="${d.name}"></button>`}</div></div>
    ${d.id==='govee'&&html`<div class="acts"><button class="btn sec2 press" data-do="lamp" data-v="1" data-w>${T('Turn on','Allumer')}</button><button class="btn sec2 press" data-do="lamp" data-v="" data-w>${T('Turn off','Éteindre')}</button></div>`}
    <div class="acts"><button class="btn sec2 press" data-do="identify" data-v="${d.id}" data-w="${d.active?'':'off'}">${T('Identify','Identifier')}</button><button class="btn sec2 press" id="only" data-do="only" data-w="${d.active?'':'off'}"></button></div>
    <p class="note">${T('Identify shows white at 25% for 4 s. Isolate turns the others off, then brings them back.','Identifier montre du blanc à 25 % pendant 4 s. Isoler éteint les autres appareils, puis les rallume quand tu veux.')}</p>`);
  if(several){
    mark($('dvOn'),'aria-checked',on);
    for(const el of $('b-appareil').querySelectorAll('[data-do=zone]'))mark(el,'aria-pressed',el.dataset.v===d.id);
  }
  const level=val('b:'+d.id,on?d.brightness:0);
  setRange('dev',level);say($('v-dev'),pct(level));
  $('dev').dataset.w=d.available?'':'off';
  say($('dvOut'),!d.available?absent(d):S.identify===d.id?T('Locating…','Repérage en cours…'):on?T('On','Allumée'):d.active?T('Open, light off','Ouverte, lumière éteinte'):T('Closed: turning it on opens it','Fermée : l’allumer l’ouvre'));
  say($('only'),only?T('Bring others back','Rallumer les autres'):T('Isolate','Isoler'));
}

// ---------- Système ----------
let arcs=false;
export const PROBE={cpu:'CPU',gpu:'GPU',max:'Max'};
const spin=(o,i)=>o.duty>0?`${o.approx?'≈ ':''}${o.rpm} ${T('rpm','tr/min')}`:T('stopped','à l’arrêt');
function cooling(){
  const c=sys?.cooling, live=!!c?.live;
  $('fanDot').className=!c||c.failed||!live||c.saving||c.busy?'live off':'live';
  say($('fanSt'),!sys?T('Reading…','Lecture en cours…'):!c?T('Works with very few PCs for now, more in development','Fonctionne avec très peu de PC pour l’instant, la suite est en développement'):!live?T('Engine stopped: start it on the PC','Moteur arrêté : démarre-le sur le PC'):
    c.failed?T('Not confirmed. Check the PC.','Demande non confirmée. Vérifie le PC.'):c.saving?T('Applying…','Application en cours…'):c.busy?T('Calibration in progress on the PC','Étalonnage en cours sur le PC'):
    `${T('Applied and saved','Appliqué et enregistré')} · CPU ${c.cpu} °C · GPU ${c.gpu} °C`);
  $('fanAll').hidden=!live;
  if(!live)return;
  const built=put($('fans'),c.outputs.map((o,i)=>html`<button class="fan press" data-st data-do="fan" data-v="${i}"><span class="gw"><svg class="g" viewBox="0 0 100 70" aria-hidden="true"><path d="M15 62a40 40 0 1 1 70 0" pathLength="1"/><path class="arc" d="M15 62a40 40 0 1 1 70 0" pathLength="1"/></svg>${icon(o.min===30&&i===3?'pump':'fan','rot')}</span><b>${o.name}</b><small></small><span class="md"></span></button>`));
  if(built)stagger($('fans'));
  c.outputs.forEach((o,i)=>{
    const el=$('fans').children[i], arc=el.querySelector('.arc'), rot=el.querySelector('.rot'), manual=o.manual!==null;
    el.classList.toggle('still',!(o.duty>0));
    el.querySelector('.gw').className='gw c'+o.curve;
    const left=1-o.duty/100;
    if(arcs&&!still.matches)arc.animate([{strokeDashoffset:1},{strokeDashoffset:left}],{duration:1000,delay:120+i*60,easing:EX,fill:'backwards'});
    arc.style.strokeDashoffset=left;
    // Garder la même durée tant que la vitesse bouge peu : la rotation ne saute pas.
    const turnTime=o.rpm>0?Math.min(4,Math.max(.3,900/o.rpm)):2, before=+rot.dataset.t||0;
    if(Math.abs(turnTime-before)>before*.15){rot.dataset.t=turnTime;rot.style.animationDuration=turnTime+'s';}
    say(el.querySelector('small'),`${pct(o.duty)} · ${spin(o,i)}`);
    const mode=el.querySelector('.md');
    mode.className=manual?'md m':'md';
    say(mode,manual?T('Manual','Manuel'):'Auto · '+c.curves[o.curve].name);
  });
  arcs=false;
  put($('grps'),c.curves.map((g,k)=>html`<div class="grp c${k}"><i></i><b>${g.name}</b><em></em><button class="chip" data-do="probe" data-v="${k}" data-w="${c.ready?'':'off'}" aria-label="${T(`Change the sensor of ${g.name}`,`Changer la sonde de ${g.name}`)}">${T('Sensor','Sonde')} ${PROBE[g.source]}</button>
    <button class="edt press" data-do="points" data-v="${k}" aria-label="${S.writable?T(`Edit the ${g.name} curve`,`Modifier la courbe ${g.name}`):T(`See the ${g.name} curve`,`Voir la courbe ${g.name}`)}">${mini(g.points)}<span>${S.writable?T('Edit','Modifier'):T('See','Voir')}${icon('go')}</span></button></div>`));
  c.curves.forEach((g,k)=>say($('grps').children[k].querySelector('em'),`${g.temp} °C`));
}
function fan(){
  const c=sys?.cooling, o=c?.outputs[ui.fan];
  if(!o||!c.live){closeSheet();return;}
  const manual=val('mode'+ui.fan,o.manual!==null), min=o.min;
  say($('t-fan'),o.name);
  say($('u-fan'),`${pct(o.duty)} · ${spin(o)} · ${ui.fan<4?T('motherboard','carte mère'):T('graphics card','carte graphique')}`);
  put($('b-fan'),html`<div class="fld"><div><span class="l">Mode</span><div class="sws"><button class="chip" data-do="mode" data-v="auto">Auto</button><button class="chip" data-do="mode" data-v="manual">${T('Manual','Manuel')}</button></div></div>
      ${manual?html`<div><span class="l">${T('Target','Consigne')}<b id="v-duty"></b></span><div class="mini">${range('duty',T('Output target','Consigne de la sortie'),min,100)}</div></div>`:
      html`<div class="col"><span class="l">${T('Curve','Courbe')}</span><div class="pals">${c.curves.map((g,k)=>html`<button class="chip" data-do="curve" data-v="${k}">${g.name}</button>`)}</div></div>`}</div>
    <p class="note" id="fanNote"></p>`);
  for(const el of $('b-fan').querySelectorAll('.chip,input'))el.dataset.w=c.ready?'':'off';
  for(const el of $('b-fan').querySelectorAll('[data-do=mode]'))mark(el,'aria-pressed',(el.dataset.v==='manual')===manual);
  for(const el of $('b-fan').querySelectorAll('[data-do=curve]'))mark(el,'aria-pressed',+el.dataset.v===val('curve'+ui.fan,o.curve));
  if(manual){const v=val('duty'+ui.fan,o.manual??Math.max(o.duty,min));setRange('duty',v);say($('v-duty'),pct(v));}
  say($('fanNote'),(o.stop>0?T(`Starts at ${o.start}%, stops at ${o.stop}%.`,`Démarrage ${o.start} % · arrêt ${o.stop} %.`):T(`Minimum ${min}%: this output never stops.`,`Minimum ${min} % : cette sortie ne s’arrête jamais.`))+
    ' '+(c.ready?T('The engine confirms each command.','Le moteur confirme chaque consigne.'):c.saving?T('Applying…','Application en cours…'):T('Controls are paused on the PC.','Réglages indisponibles pour l’instant sur le PC.')));
}
// Le moteur vérifie que le réglage part de l’état affiché. Sinon l’app relit puis renvoie le même geste.
async function cool(change,label,key,value){
  hold(key,value);
  toast(T('Sending: ','Envoi : ')+label,'sent');
  render();
  try{await engine(change);}
  catch(error){toast(failure(error),'bad');}
  finally{held.delete(key);render();}
}
/** Vrai quand le moteur a confirmé. Nul quand « stop » juge, après une relecture, que renvoyer écraserait autre chose. */
export async function engine(change,{done,stop}={}){
  let reply;
  for(let tries=0;!reply;tries++){
    try{
      reply=await act({kind:'cooling',base:sys.cooling.base,change},{patient:false});
      if(!reply)return false;
    }catch(error){
      if(error.status!==409||tries>2)throw error;
      await wait(200);
      await readSystem();
      if(!sys?.cooling?.live)throw error;
      if(stop?.())return null;
    }
  }
  if(reply.refused){toast(reply.refused,'bad');return false;}
  for(let i=0;i<15&&link.phase==='open';i++){
    await readSystem();
    if(sys?.cooling?.failed){toast(T('The engine did not confirm. Check the PC.','Le moteur n’a pas confirmé. Vérifie le PC.'),'bad');return false;}
    if(sys?.cooling&&!sys.cooling.saving){toast(done||T('Applied by the engine','Appliqué par le moteur'));return true;}
    await wait(300);
  }
  toast(T('Sent, but the engine has not confirmed yet.','Envoyé, mais le moteur n’a pas encore confirmé.'),'bad');
  return false;
}
async function readSystem(){
  const r=await read('system');
  if(r?.kpis&&Array.isArray(r.history))sys={...r,at:Date.now()};
  render();
}

// ---------- Plus, téléphones ----------
function more(){
  const layer=T('Layer','Couche');
  say($('plAuto'),`${S.rules.name.startsWith(layer)?'':layer+' '}${S.rules.name} · ${many(S.rules.count,'rule','règle')}${S.rules.active?T(' · on',' · actifs'):''}`);
  say($('plTel'),phones?`${phones.length} ${phones.length>1?T('approved','approuvés'):T('approved','approuvé')}`:T('Access list','Liste des accès'));
  let name=S.pc.lang;
  try{name=new Intl.DisplayNames([T('en','fr')],{type:'language'}).of(name);}catch{}
  say($('plLang'),`${name[0].toUpperCase()+name.slice(1)}, ${S.pc.chosen?T('like the PC','comme le PC'):T('like this phone','comme ce téléphone')}`);
  say($('plPair'),T('QR, six-digit code, passkey','QR, code à six chiffres, clé d’accès'));
  say($('plNote'),T(`Prisme stays local: no account, no cloud. This phone only talks to the approved PC. Version ${S.pc.version}.`,`Prisme reste local : aucun compte, aucun nuage. Le téléphone ne parle qu’au PC approuvé. Version ${S.pc.version}.`));
}
const ago=s=>s<60?T('seen just now','vu à l’instant'):s<3600?T(`seen ${Math.floor(s/60)} min ago`,`vu il y a ${Math.floor(s/60)} min`):s<86400?T(`seen ${Math.floor(s/3600)} h ago`,`vu il y a ${Math.floor(s/3600)} h`):T(`seen ${Math.floor(s/86400)} d ago`,`vu il y a ${Math.floor(s/86400)} j`);
// Un accès à l’éclairage dure jusqu’à sa révocation, un accès en lecture seule trente jours.
const term=s=>{
  if(!s)return T('no end date','sans expiration');
  const h=Math.max(1,Math.ceil((s-Date.now()/1000)/3600)), d=Math.floor(h/24);
  return d?T(`expires in ${d} d`,`expire dans ${d} j`):T(`expires in ${h} h`,`expire dans ${h} h`);
};
const day=s=>new Date(s*1000).toLocaleDateString(fr?'fr-CA':'en',{day:'numeric',month:'short'});
let sure='', sureEnd;
function sessions(){
  say($('seN'),S.pc.name);
  $('seBd').className=link.offline?'bd p':'bd';
  say($('seS'),`${S.writable?T('Lighting and PC status','Éclairage et état du PC'):T('Read only','Lecture seule')} · ${T('private Tailscale link','lien privé Tailscale')}`);
  put($('phones'),phones?[...phones].sort((a,b)=>b.self-a.self).map(p=>html`<div class="li" data-phone="${p.id}"><span class="ic">${icon('phone')}</span><span>${p.name}<small>${[p.self?T('This phone','Ce téléphone'):p.control?T('Lighting and PC status','Éclairage et état du PC'):T('Read only','Lecture seule'),
    ...p.self?[p.control?T('lighting and PC status','éclairage et état du PC'):T('read only','lecture seule'),term(p.expires)]:
      [T(`approved ${day(p.approved)}`,`approuvé le ${day(p.approved)}`),p.seen===null?T('not seen since Prisme started','pas vu depuis le lancement de Prisme'):ago(p.seen),p.expires&&term(p.expires)]].filter(Boolean).join(' · ')}</small></span>${p.self?html`<span class="small">${T('Active','Actif')}</span>`:html`<button class="chip red" data-do="revoke" data-v="${p.id}" data-w>${sure===p.id?T('Confirm','Confirmer'):T('Revoke','Révoquer')}</button>`}</div>`):
    html`<p class="empty">${S.writable?T('Reading…','Lecture en cours…'):T('The list shows on the PC and on a phone approved for lighting.','La liste s’affiche sur le PC et sur un téléphone approuvé pour l’éclairage.')}</p>`);
}

// ---------- Connexion et appairage ----------
const NOTE=()=>({
  connecting:T('Connecting to the PC…','Connexion au PC…'),
  unreachable:T('PC unreachable. Trying again…','PC inaccessible. Nouvelle tentative…'),
  welcome:T('Pair this phone with Prisme on your PC, or use an existing passkey.','Associe ce téléphone à Prisme sur ton PC, ou utilise une clé d’accès existante.'),
  again:T('Sign in again.','Reconnecte-toi.'),
  approve:T('Approve this phone on the PC, then sign in.','Approuve ce téléphone sur le PC, puis connecte-toi.'),
  keep:T('Keep this page open until you sign in.','Garde cette page ouverte jusqu’à la connexion.'),
  ended:T('Access ended. Sign in again.','Accès terminé. Reconnecte-toi.'),
  expired:T('Session over. Sign in again.','Session terminée. Reconnecte-toi.'),
  left:T('Signed out','Déconnecté'),
  cancelled:T('Request cancelled.','Demande annulée.'),
  locked:T('Unlock the PC and try again.','Déverrouille le PC, puis réessaie.'),
  refused:T('Not confirmed. Check the PC and try again.','Demande non confirmée. Vérifie le PC et réessaie.'),
  known:T('This phone already has a key for this PC. Cancel and sign in with it, or revoke it on the PC first.','Ce téléphone a déjà une clé pour ce PC. Annule et connecte-toi avec elle, ou révoque-la d’abord sur le PC.'),
  late:T('Time ran out or the invitation was cancelled. Create a new one on the PC.','Délai dépassé ou invitation annulée. Crées-en une nouvelle sur le PC.'),
  restart:T('Cancel this invitation on the PC and create a new one.','Annule cette invitation sur le PC et crées-en une nouvelle.'),
  invalid:T('Invitation not recognized. Check it and try again.','Invitation non reconnue. Vérifie-la et réessaie.'),
  unread:T('No invitation found. Aim at the second QR on the PC, or type it in.','Aucune invitation lue. Vise le deuxième QR du PC, ou saisis l’invitation.'),
  nocamera:T('Camera unavailable. Type the invitation below.','Caméra indisponible. Saisis l’invitation ci-dessous.'),
  waiting:T('Waiting for your confirmation on the PC.','En attente de ta confirmation sur le PC.'),
}[link.note]||'');
const BAD=['refused','known','late','restart','invalid','unread','nocamera','locked'];
function door(){
  const open=link.phase==='door';
  put($('door'),html`${logo('big'+(open?'':' busy'),2.6)}<h2>Prisme</h2><p id="doorMsg" role="status"></p>${open&&html`<div class="stack">
    <button class="btn pri press" data-do="signin" ${canSign?'':'disabled'}>${T('Use my passkey','Utiliser ma clé d’accès')}</button>
    <button class="btn sec2 press" data-do="pair" ${canEnroll?'':'disabled'}>${T('Pair this phone','Associer ce téléphone')}</button>
    ${!canEnroll&&html`<p class="small">${T('Passkey support is incomplete here. Open this page in Safari, over its private address.','La prise en charge de la clé d’accès est incomplète ici. Ouvre cette page dans Safari, à son adresse privée.')}</p>`}</div>`}`);
  say($('doorMsg'),NOTE());
  for(const b of $('door').querySelectorAll('.btn'))b.disabled=link.busy||!canSign||b.dataset.do==='pair'&&!canEnroll;
}
let pairKey='', scanning=false;
function pairing(){
  const step=link.phase==='pair'?link.step:link.fresh?5:0, body=$('pairBody');
  say($('pBack'),step===0?T('More','Plus'):step===5?'Studio':T('Cancel','Annuler'));
  say($('pStep'),step===0?'':step===5?T('Done','Terminé'):T(`Step ${Math.min(step,3)} of 3`,`Étape ${Math.min(step,3)} sur 3`));
  $('pDots').hidden=!step;
  [...$('pDots').children].forEach((d,i)=>d.classList.toggle('on',i===Math.min(step,3)-1));
  const views=[
    ()=>html`<h2>${T('Add another device','Ajouter un autre appareil')}</h2><p>${T('A second phone or an iPad follows the same three steps.','Un deuxième téléphone ou un iPad suit les trois mêmes étapes.')}</p><ol class="guide">
      <li>${T('On the PC, open Settings, “Trusted phones”, then “Invite · Lighting”.','Sur le PC, ouvre Paramètres, « Téléphones approuvés », puis « Inviter · éclairage ».')}</li>
      <li>${T('With the other device, scan the first QR to open Prisme, then choose “Pair this phone” and scan the second one.','Avec l’autre appareil, scanne le premier QR pour ouvrir Prisme, puis choisis « Associer ce téléphone » et scanne le deuxième.')}</li>
      <li>${T('Type its six-digit code on the PC, create the passkey, then approve it on the PC.','Saisis son code à six chiffres sur le PC, crée la clé d’accès, puis approuve-le sur le PC.')}</li></ol>`,
    ()=>html`<div class="vf" id="vf"><span class="co"></span><span class="co"></span><span class="co"></span><span class="co"></span><svg class="qr" viewBox="0 0 24 24" aria-hidden="true"><path d="M2 2h7v7H2zM15 2h7v7h-7zM2 15h7v7H2zM11 2h2v3h-2zM11 7h2v4h-2zM2 11h4v2H2zM8 11h3v2H8zM15 11h3v2h-3zM20 11h2v4h-2zM13 13h2v3h-2zM17 15h2v2h-2zM11 17h2v5h-2zM15 19h3v3h-3zM20 18h2v4h-2z"/></svg><video id="cam" aria-label="${T('Camera','Caméra')}" autoplay muted playsinline hidden></video><div class="scan"></div></div>
      <h2>${T('Scan the QR on the PC','Scanne le QR du PC')}</h2><p>${T('In Prisme on the PC, open “Trusted phones”, choose “Invite · Lighting”, then aim at the second QR.','Ouvre « Téléphones approuvés » dans Prisme sur le PC, choisis « Inviter · éclairage », puis vise le deuxième QR.')}</p>
      <details class="manual" id="manual"><summary>${T('Type the invitation instead','Saisir l’invitation à la main')}</summary><form id="inviteForm"><input id="invite" type="password" maxlength="96" autocomplete="off" autocapitalize="off" autocorrect="off" spellcheck="false" aria-label="${T('One-use invitation','Invitation à usage unique')}"><button class="btn sec2 press wide" type="submit">${T('Use this invitation','Utiliser l’invitation')}</button></form></details>`,
    ()=>html`<h2>${T('Type this code on the PC','Saisis ce code sur le PC')}</h2><p>${T('Prisme asks for it on the PC. It proves that this phone is yours.','Prisme le demande sur le PC. Il prouve que c’est bien ce téléphone.')}</p><div class="code" role="img" aria-label="${T('Code','Code')} ${[...link.code].join(' ')}">${[...link.code].map(d=>html`<b>${d}</b>`)}</div><p class="small" id="pLeft"></p>`,
    ()=>html`<div class="fid">${icon('face')}</div><h2>${T('Create your passkey','Crée ta clé d’accès')}</h2><p>${T('Face ID saves a key for this PC only. No password.','Face ID enregistre une clé pour ce PC seulement. Aucun mot de passe.')}</p>`,
    ()=>html`<div class="fid">${icon('screen')}</div><h2>${T('Approve it on the PC','Approuve sur le PC')}</h2><p>${T('Choose “Approve this phone” in Prisme on the PC, then sign in here.','Choisis « Approuver ce téléphone » dans Prisme sur le PC, puis connecte-toi ici.')}</p>`,
    ()=>html`${logo('big',2.6)}<div class="beams" aria-hidden="true"><i></i><i></i><i></i></div><h2>${T('Phone approved','Téléphone approuvé')}</h2><p>${T('Lighting and PC status, for this phone.','Éclairage et état du PC, pour ce téléphone.')}</p>`,
  ];
  const buttons=[
    ()=>html`<button class="btn sec2 press" data-do="pair">${T('Pair this phone again','Réassocier ce téléphone')}</button>`,
    ()=>html`<button class="btn pri press" data-do="scan">${scanning?T('Stop scanning','Arrêter le scan'):T('Scan the QR','Scanner le QR')}</button>`,
    ()=>html`<button class="btn pri press" data-do="confirm">${T('I typed the code on the PC','J’ai saisi le code sur le PC')}</button>`,
    ()=>html`<button class="btn pri press" data-do="key">${T('Create the passkey','Créer la clé d’accès')}</button>`,
    ()=>html`<button class="btn pri press" data-do="signin">${T('Use my passkey','Utiliser ma clé d’accès')}</button>`,
    ()=>html`<button class="btn pri press" data-do="unpair">${T('Open the studio','Ouvrir le studio')}</button>`,
  ];
  const key=step+link.code;
  put(body,views[step]());
  if(key!==pairKey){
    pairKey=key;
    if(!still.matches)body.animate([{opacity:0,transform:'translateY(12px)'},{opacity:1,transform:'none'}],{duration:480,easing:EX});
  }
  put($('pAct'),buttons[step]());
  if(step)for(const b of screen('pair').querySelectorAll('.btn'))b.disabled=link.busy&&b.dataset.do!=='scan';
  const text=step===4&&link.note==='approve'||step===5||!step?'':NOTE();
  say($('pMsg'),text);
  $('pMsg').classList.toggle('er',BAD.includes(link.note));
  if(link.note==='nocamera'&&$('manual'))$('manual').open=true;
  countdown();
}
let countEnd;
function countdown(){
  clearTimeout(countEnd);
  const el=$('pLeft');
  if(!el||!link.until)return;
  const left=Math.max(0,Math.round((link.until-Date.now())/1000)), m=Math.floor(left/60), s=left%60;
  say(el,left?T(`The invitation expires in ${m} min ${s} s.`,`L’invitation expire dans ${m?m+' min ':''}${s} s.`):T('This invitation has expired. Cancel, then create a new one on the PC.','Cette invitation a expiré. Annule, puis crées-en une nouvelle sur le PC.'));
  if(left)countEnd=setTimeout(countdown,1000);
}

// ---------- Rendu de l’écran en cours ----------
function banners(){
  const text=link.offline?T('PC unreachable. Trying again…','PC inaccessible. Nouvelle tentative…'):S.failed?T('Check the lighting outputs on the PC.','Vérifie les sorties d’éclairage sur le PC.'):
    S.locked?T('PC locked: your lights and your rules still work. Screen ambience and audio wait for it to be unlocked.','PC verrouillé : tes lumières et tes règles répondent. L’ambiance écran et l’audio attendent le déverrouillage.'):
    S.dark?T('PC screen off: your lights and your rules still work. Screen ambience and audio wait for it to wake up.','Écran du PC éteint : tes lumières et tes règles répondent. L’ambiance écran et l’audio attendent son réveil.'):
    !S.writable?T('Read only','Lecture seule'):'';
  for(const el of app.querySelectorAll('[data-ban]')){el.hidden=!text;say(el.lastElementChild,text);}
}
export function render(){
  if(link.phase==='pair'||current()==='pair')pairing();
  else if(link.phase!=='open')door();
  if(!S||link.phase!=='open')return;
  banners();
  const page=current();
  ({studio,effets:effects,appareils:devices,systeme:()=>ui.seg==='mon'?monitor(sys):cooling(),plus:more,detail,automatismes:automations,regle:ruleEditor,courbe:curveEditor,telephones:sessions,profils:profiles,...PAGES})[page]?.();
  if(page!=='studio')loadHero();
  ({reglages:settings,appareil:device,fan,profil:profileSheet,menu:menuSheet,etape:stepSheet,nom:nameSheet,confirme:confirmSheet})[ui.sheet]?.();
  for(const el of app.querySelectorAll('[data-w]'))el.disabled=!S.writable||el.dataset.w==='off';
}
export async function readProfiles(){
  const r=await read('profiles');
  if(!Array.isArray(r?.profiles))return;
  const kept=r.profiles.map(p=>p.slot+p.was);
  for(const p of profs||[])if(!kept.includes(p.slot+p.was))reels.delete('s'+p.slot);
  profs=r.profiles;loop=r.loop;
  render();wake();
}
// Lectures propres à l’écran ouvert. Rien ne tourne quand l’app est en arrière-plan.
let beat, beats=0, busy=false;
export async function tick(){
  clearTimeout(beat);
  const mine=++beats, page=current();
  if(link.phase!=='open'||document.hidden)return;
  let next=0;
  if(page==='systeme'||page==='courbe'||PAGES[page]){
    if(!PAGES[page])await readSystem();
    await readUsage(page);
    render();
    next=1000;
  }
  else if(page==='automatismes'){if(!busy)await readProfiles();next=await readRules();busy=next<1000;}
  else if(page==='telephones'||page==='plus'){
    // Le PC ne montre pas les accès à un téléphone en lecture seule : la demander fermerait sa session.
    const r=S.writable&&await read('phones');
    if(Array.isArray(r?.phones)){phones=r.phones;render();}
    next=page==='plus'?0:5000;
  }else if(['studio','profils','regle'].includes(page)){await readProfiles();next=15000;}
  if(next&&mine===beats)beat=setTimeout(tick,next);
}
function entered(){
  const page=current();
  reveal.intro=arcs=page==='systeme';
  render();wake();tick();refresh();
}
let opening=false;
async function catalogue(){
  if(opening)return;
  opening=true;
  const lang=S.pc.lang, r=await act({kind:'catalogue'},{key:'read:catalogue'}).catch(()=>{});
  opening=false;
  if(Array.isArray(r?.effects)&&lang===S?.pc.lang){cat=r;render();wake();}
}

// ---------- Ce que la liaison annonce ----------
function received(state){
  const lang=state.pc.lang, before=S?.pc.lang;
  S=state;
  // Le PC traduit les noms : une autre langue fait tout relire.
  if(before&&before!==lang)cat=profs=undefined;
  if(fr!==(lang==='fr')){setFrench(lang==='fr');build();segment();ui.phase='';changed();}
  if(cat)for(const e of cat.effects)if(e.i===state.look.scene)e.f=state.look.favorite;
  if(ui.phase!=='open')return;
  if(!cat)catalogue();
  render();
}
function changed(){
  const phase=link.phase;
  if(phase!==ui.phase){
    ui.phase=phase;
    held.clear();
    closeSheet();
    scanning=false;
    if(phase==='open'){
      base(ui.tab);
      if(!cat)catalogue();
      if(link.fresh){push('pair');toast(T(`Key saved for ${S.pc.name}`,`Clé enregistrée pour ${S.pc.name}`));}
      else{entered();stagger(screen(ui.tab));reopen();reopenCurve();}
    }else{
      if(phase!=='connecting')S=undefined;
      base(phase==='pair'?'pair':'door');
    }
  }
  render();
}

// ---------- Gestes ----------
const tune=(name,value)=>act({kind:'tune',name,value},{key:name});
const paint=(slot,value)=>act({kind:'color',slot:+slot,value},{key:'c'+slot});
const quiet=job=>job.catch(()=>{});
const dv=()=>find(ui.dev)?.name;
// Curseurs. « live » suit le doigt ; les autres partent au relâchement.
const KNOB={
  bri:{key:()=>'bri',live:true,send:v=>light({brightness:v},{key:'bri'}),name:()=>T('brightness','luminosité')},
  speed:{key:()=>'speed',live:true,send:v=>tune('speed',v),name:()=>T('speed','vitesse')},
  smoothing:{key:()=>'smoothing',send:v=>tune('smoothing',v),name:()=>T('LED smoothing','lissage LED')},
  blur:{key:()=>'blur',send:v=>tune('blur',v),name:()=>T('LED blur','flou des LED')},
  cold:{key:()=>'cold',fix:v=>Math.min(v,val('hot',S.look.hot)-1),send:v=>tune('cold',v),name:()=>T('cold threshold','seuil froid')},
  hot:{key:()=>'hot',fix:v=>Math.max(v,val('cold',S.look.cold)+1),send:v=>tune('hot',v),name:()=>T('hot threshold','seuil chaud')},
  dev:{key:()=>'b:'+ui.dev,send:v=>light({brightness:v,device:ui.dev},{key:'b:'+ui.dev}),name:dv},
  duty:{key:()=>'duty'+ui.fan},
  lpEvery:every,
};
app.addEventListener('input',event=>{
  const el=event.target, knob=KNOB[el.id];
  if(knob){
    const v=knob.fix?.(+el.value)??+el.value;
    // Revenir à la valeur de départ ne déclenche pas « change » : l’attente a donc une fin.
    hold(knob.key(),v,2500);
    render();
    if(knob.live)quiet(knob.send(v));
  }else if(el.type==='color'){hold('c'+el.dataset.slot,el.value,2500);render();quiet(paint(el.dataset.slot,el.value));}
  else if(el.id==='nmIn')nameLeft();
  else if(el.id==='cvTemp')tryAt(+el.value);
  else if(el.id==='q'){ui.q=el.value;ui.page=0;effects();}
  else typed(el);
});
app.addEventListener('focusout',event=>settled(event.target));
app.addEventListener('pointerdown',grab);
drag(app);
app.addEventListener('change',event=>{
  const el=event.target, knob=KNOB[el.id];
  if(el.id==='duty'){const i=ui.fan, v=+el.value;cool({kind:'manual',output:i,value:v},T(`${sys.cooling.outputs[i].name} at ${v}%`,`${sys.cooling.outputs[i].name} à ${v} %`),'duty'+i,v);}
  else if(knob){const v=knob.fix?.(+el.value)??+el.value;ask(`${knob.name()} ${knob.text?.(v)??pct(v)}`,knob.send(v),{key:knob.key(),value:v});}
  else if(el.type==='color')ask(label(el.dataset.slot==='0'?'a':'b').toLowerCase(),paint(el.dataset.slot,el.value),{key:'c'+el.dataset.slot,value:el.value});
  else if(el.id==='visual'){const v=+el.value;ask(cat.visuals[v],tune('visual',v),{key:'visual',value:v});el.blur();}
});
app.addEventListener('submit',event=>{
  event.preventDefault();
  if(event.target.id==='inviteForm'){const value=$('invite').value;$('invite').value='';stopScan();claim(value);}
  else if(event.target.id==='nameForm')named();
  document.activeElement?.blur();
});
const away=next=>leaving(()=>leaveCurve(next));
const DO={
  ...PROFILE_DO,...RULE_DO,...CURVE_DO,
  ...gestures({open:push,turn(){render();tick();}}),
  tab:v=>away(()=>showTab(v)),back:()=>away(pop),sheet:openSheet,unsheet:()=>closeSheet(),
  go(v){push(v);},
  langue(){toast(S.pc.chosen?T('Language: follows the PC','Langue : suit le PC'):T('Language: follows this phone until the PC chooses one','Langue : suit ce téléphone tant que le PC n’en choisit pas'));},
  fav(v){
    const i=v==='detail'?ui.detail:S.look.scene, on=!(v==='detail'?isFav(effect(i)):val('fav:'+i,S.look.favorite)), el=$(v==='detail'?'dFav':'fav');
    if(on&&!still.matches)el.animate([{transform:'scale(1)'},{transform:'scale(1.25)'},{transform:'scale(1)'}],{duration:420,easing:EX});
    ask(on?T('added to favorites','ajout aux favoris'):T('removed from favorites','retrait des favoris'),act({kind:'favorite',scene:i,on},{key:'fav:'+i}),{key:'fav:'+i,value:on}).then(r=>{const e=r&&effect(i);if(e){e.f=on;render();}});
  },
  nav(v){const to=v==='next'&&ui.shuffle?'shuffle':v;ask(to==='previous'?T('previous effect','effet précédent'):to==='next'?T('next effect','effet suivant'):T('random effect','effet au hasard'),act({kind:'navigate',to}));},
  shuffle(){ui.shuffle=!ui.shuffle;render();if(ui.shuffle)DO.nav('shuffle');},
  pause(){
    if(S.sync.state==='paused'){DO.sync('resume');return;}
    const on=!val('freeze',S.look.frozen);
    ask(on?'pause':T('resume','reprise'),act({kind:'freeze',on},{key:'freeze'}),{key:'freeze',value:on});
  },
  all(){const on=!val('on',S.on);ask(on?T('lighting on','allumage'):T('lighting off','extinction'),light({on},{key:'on'}),{key:'on',value:on});},
  power(v){const d=find(v), on=!val('d:'+v,d.on);ask(`${d.name} ${on?T('on','allumé'):T('off','éteint')}`,light({on,device:v},{key:'d:'+v}),{key:'d:'+v,value:on});},
  lamp(v){const on=!!v;ask(`${dv()} ${on?T('on','allumé'):T('off','éteint')}`,light({on,device:ui.dev},{key:'d:'+ui.dev}),{key:'d:'+ui.dev,value:on});},
  dev(v){ui.dev=v;openSheet('appareil');},
  zone(v){ui.dev=v;render();},
  identify(v){const d=find(v);ask(d?T(`identify ${d.name}`,`repérage de ${d.name}`):T('identify each device','repérage de chaque appareil'),act({kind:'identify',device:v||null}),{done:T('Locating: 4 s at 25%','Repérage : 4 s à 25 % par appareil')});},
  only(){const back=S.only===ui.dev;ask(back?T('others back on','retour des autres appareils'):T(`${dv()} alone`,`${dv()} seul`),act({kind:'only',device:back?null:ui.dev}));},
  sync(v){ask({start:T('start sync','démarrage de la synchro'),pause:T('pause sync','pause de la synchro'),resume:T('resume sync','reprise de la synchro'),stop:T('stop sync','arrêt de la synchro')}[v],act({kind:'sync',to:v},{key:'sync'}));},
  fx(v,el){openDetail(+v,el.querySelector('canvas'));},
  async play(v){
    ask(effect(ui.detail).n,act({kind:'effect',scene:ui.detail},{key:'effect'}));
    pop();
    await wait(still.matches?0:340);
    if(ui.tab!=='studio')showTab('studio');
    if(v==='edit'){await wait(still.matches?0:420);if(current()==='studio')openSheet('reglages');}
  },
  profile(v){closeSheet();const p=profs.find(x=>x.slot===+v);ask(p.name,act({kind:'profile',slot:p.slot},{key:'effect'}),{done:T(`Profile ${p.name} applied`,`Profil ${p.name} appliqué`)});},
  cat(v){ui.cat=v;ui.page=0;effects(true);},
  page(v){ui.page+=+v;effects(true);screen('effets').scrollTo({top:0,behavior:still.matches?'auto':'smooth'});},
  color(v,el){const slot=el.dataset.slot, color=el.dataset.c;ask(label(slot==='0'?'a':'b').toLowerCase(),paint(slot,color),{key:'c'+slot,value:color});},
  palette(v){held.delete('c0');held.delete('c1');ask(`palette ${cat.palettes[v].name}`,act({kind:'palette',value:+v},{key:'palette'}),{key:'palette',value:+v});},
  direction(v){const vertical=v==='v';ask('direction',act({kind:'orientation',vertical},{key:'vertical'}),{key:'vertical',value:vertical});},
  display(v){ask(T(`screen ${+v+1}`,`écran ${+v+1}`),tune('display',+v),{key:'display',value:+v});},
  seg(v){if(ui.seg!==v){ui.seg=v;segment();entered();stagger($(v==='mon'?'pMon':'pFan'));}},
  fan(v){ui.fan=+v;openSheet('fan');},
  mode(v){
    const i=ui.fan, o=sys.cooling.outputs[i], on=v==='manual';
    if(on===(o.manual!==null))return;
    const value=Math.max(o.duty,o.min);
    cool(on?{kind:'manual',output:i,value}:{kind:'auto',output:i},on?T(`${o.name} manual at ${value}%`,`${o.name} en manuel à ${value} %`):T(`${o.name} auto`,`${o.name} en auto`),'mode'+i,on);
  },
  curve(v){const i=ui.fan, c=sys.cooling;cool({kind:'curve',output:i,curve:+v},T(`${c.outputs[i].name} on ${c.curves[v].name}`,`${c.outputs[i].name} sur la courbe ${c.curves[v].name}`),'curve'+i,+v);},
  probe(v){const g=sys.cooling.curves[v], list=Object.keys(PROBE), source=list[(list.indexOf(g.source)+1)%3];cool({kind:'probe',curve:+v,source},T(`${g.name} sensor: ${PROBE[source]}`,`sonde ${g.name} : ${source==='max'?'max (CPU, GPU)':PROBE[source]}`),'probe'+v,source);},
  async revoke(v,el){
    clearTimeout(sureEnd);
    if(sure!==v){sure=v;render();sureEnd=setTimeout(()=>{sure='';if(current()==='telephones')render();},4000);return;}
    sure='';
    const item=el.closest('.li'), r=await ask(T('revoke','révocation'),act({kind:'revoke',phone:v}),{done:T('Revoked on the PC','Révoqué sur le PC')});
    if(!r?.phones)return;
    if(!still.matches&&item.isConnected)await item.animate([{opacity:1,transform:'none'},{opacity:0,transform:'translateX(40px)'}],{duration:320,easing:OUT,fill:'forwards'}).finished;
    phones=r.phones;render();
  },
  leave(){leave();},signin(){signIn();},pair(){pair();},confirm(){confirm();},key(){createKey();},
  unpair(){if(link.phase==='pair'){stopScan();cancelPair();}else{const fresh=link.fresh;link.fresh=false;pop();if(fresh&&ui.tab!=='studio')showTab('studio');}},
  async scan(){
    if(scanning){stopScan();return;}
    scanning=true;pairing();
    await scan($('cam'),()=>$('vf')?.classList.add('on'));
    scanning=false;
    $('vf')?.classList.remove('on');
    render();
  },
};
app.addEventListener('click',event=>{
  const el=event.target.closest('[data-do]');
  if(el&&!el.disabled)DO[el.dataset.do]?.(el.dataset.v,el);
});
document.addEventListener('keydown',event=>{if(event.key==='Escape')ui.sheet?closeSheet():ui.stack.length&&DO[current()==='pair'?'unpair':'back']();});
document.addEventListener('visibilitychange',()=>{if(document.hidden){clearTimeout(beat);stopScan();}else{touched=performance.now();wake();tick();}});
app.addEventListener('pointerdown',event=>{touched=performance.now();pressed=KNOB[event.target.id];},{passive:true});
for(const name of ['pointerup','pointercancel'])app.addEventListener(name,()=>{pressed=undefined;},{passive:true});
still.addEventListener('change',wake);
function segment(){
  $('seg').classList.toggle('b',ui.seg==='fan');
  for(const b of $('seg').querySelectorAll('button'))mark(b,'aria-pressed',b.dataset.v===ui.seg);
  $('pMon').hidden=ui.seg!=='mon';$('pFan').hidden=ui.seg!=='fan';
}

build();
segment();
start({changed,received,pace:state=>current()==='appareils'||state.identify?1000:3000});
