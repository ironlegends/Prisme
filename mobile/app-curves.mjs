// Courbes de ventilation : l’éditeur au doigt, et ce que chaque sortie ferait. Rien ne part avant « Appliquer ».
// app.mjs et ce fichier s’importent l’un l’autre : ici, rien ne s’exécute avant le premier affichage.
import {$,T,html,icon,pct,put,say,still} from './app-kit.mjs';
import {link} from './app-link.mjs';
import {EX,PROBE,S,current,engine,fade,failure,push,render,screen,setRange,sys,toast} from './app.mjs';
import {confirmThen} from './app-profiles.mjs';

// La courbe ouverte. « was » vient du PC, « points » est le brouillon ; « shown » et « ghost » sont les tracés en mouvement.
let curve;
let sending=false, holding, long=false;
const same=(a,b)=>JSON.stringify(a)===JSON.stringify(b), copy=p=>p.map(x=>[...x]);
const pulse=(el,frames,duration=420)=>{if(el&&!still.matches)el.animate(frames,{duration,easing:EX});};
const changed=()=>!!curve&&!same(curve.points,curve.was);
const editable=()=>S.writable&&!!sys?.cooling?.ready&&!sending&&!link.offline;

// ---------- Calculs recopiés du moteur, qui refait chacun de ces contrôles ----------
/** Le PC refuse un point hors de ces bornes. Le dernier reste à 100 % dès 80 °C. */
function bounds(i){
  const p=curve.points;
  return [i?[p[i-1][0]+1,p[i-1][1]]:[20,curve.floor],[p[i+1][0]-1,p[i+1][1]]];
}
function speedAt(p,t){
  for(let i=1;i<p.length;i++){const [x,a]=p[i-1],[y,b]=p[i];if(t<=y)return a+(b-a)*Math.max(0,t-x)/(y-x);}
  return 100;
}
/** Vitesse visée par une sortie, hors délais et montée progressive. */
function aim(o,p,t){
  if(t>=80)return 100;
  if(o.manual!==null)return o.manual;
  // La carte mère commande par pas de 1/255, arrondis vers le bas. La carte graphique, en pour cent entiers.
  const raw=speedAt(p,t), v=Math.max(Math.round(o.approx?raw:Math.floor(raw*2.55)/2.55),o.stop?0:o.min);
  return v<o.stop?0:v;
}

// ---------- Tracé ----------
const X=t=>34+(t-20)*296/70, Y=v=>252-v*2.36;
const trace=p=>[[20,p[0][1]],...p,[90,100]].map(([t,v],i)=>`${i?'L':'M'}${X(t).toFixed(1)} ${Y(v).toFixed(1)}`).join('');
export const mini=p=>html`<svg class="mini1" viewBox="34 10 296 248" preserveAspectRatio="none" aria-hidden="true"><path d="${trace(p)}" vector-effect="non-scaling-stroke"/></svg>`;
function draw(){
  if(!curve||!$('cvLine'))return;
  const p=curve.shown, t=curve.temp??curve.now, last=p.length-1, [lo,hi]=bounds(curve.at), box=$('cvBox');
  $('cvGhost').setAttribute('d',trace(curve.ghost));
  $('cvLine').setAttribute('d',trace(p));
  $('cvArea').setAttribute('d',`${trace(p)}L${X(90)} ${Y(0)}L${X(20)} ${Y(0)}Z`);
  [...$('cvPts').children].forEach((el,i)=>{el.setAttribute('transform',`translate(${X(p[i][0])} ${Y(p[i][1])})`);el.classList.toggle('on',i===curve.at&&i<last);});
  for(const [name,v] of [['x',X(lo[0])],['y',Y(hi[1])],['width',X(hi[0])-X(lo[0])],['height',Y(lo[1])-Y(hi[1])]])box.setAttribute(name,Math.max(0,v));
  $('cvAt').setAttribute('transform',`translate(${X(t)} 0)`);
  $('cvAtP').setAttribute('cy',Y(speedAt(p,t)));
}
/** Un tracé rejoint sa nouvelle forme au lieu de sauter. */
function glide(which,to){
  const mine=curve, from=copy(mine[which]), t0=performance.now(), turn=mine[which+'T']=(mine[which+'T']||0)+1;
  if(still.matches){mine[which]=copy(to);draw();return;}
  requestAnimationFrame(function move(now){
    if(curve!==mine||turn!==mine[which+'T'])return;
    const f=1-(1-Math.min(1,Math.max(0,(now-t0)/460)))**4;
    mine[which]=to.map((p,i)=>p.map((v,k)=>from[i][k]+(v-from[i][k])*f));
    draw();
    if(f<1)requestAnimationFrame(move);
  });
}

// ---------- Écran ----------
export function curveEditor(){
  const c=sys?.cooling;
  if(!curve||!c)return;
  const g=c.curves[curve.k];
  // Une retouche faite sur le PC s’affiche d’elle-même, sauf si un brouillon attend.
  if(c.live){
    Object.assign(curve,{now:g.temp,source:g.source,floor:g.floor,origin:g.origin,before:g.before});
    if(!sending&&!same(g.points,curve.was)&&(!changed()||same(g.points,curve.points))){curve.was=g.points;curve.points=copy(g.points);glide('shown',g.points);glide('ghost',g.points);}
  }
  const p=curve.points, was=curve.was, i=curve.at, last=p.length-1, can=editable(), t=curve.temp??curve.now, dirty=changed();
  say($('cvTtl'),T(`${g.name} curve`,`Courbe ${g.name}`));
  say($('cvNow'),`${T('Sensor','Sonde')} ${PROBE[curve.source]} · ${curve.now} °C`);
  const stop=!c.live?T('The engine is stopped: start it on the PC.','Le moteur est arrêté : démarre-le sur le PC.'):c.busy?T('Calibration in progress on the PC. The curve can be edited again once it ends.','Étalonnage en cours sur le PC. La courbe se modifie de nouveau dès qu’il est fini.'):'';
  put($('cvStop'),stop&&html`<div class="ro">${icon('alert')}<span>${stop}</span></div>`);
  $('cvSvg').setAttribute('class','c'+curve.k);
  put($('cvSvg'),html`<rect class="hot" x="${X(80)}" y="${Y(100)}" width="${X(90)-X(80)}" height="${Y(0)-Y(100)}"/>
    ${[0,25,50,75,100].map(v=>html`<line x1="34" x2="330" y1="${Y(v)}" y2="${Y(v)}"/><text x="28" y="${Y(v)+4}" text-anchor="end">${v}</text>`)}
    ${[20,40,60,80].map(v=>html`<line x1="${X(v)}" x2="${X(v)}" y1="${Y(100)}" y2="${Y(0)}"/><text x="${X(v)}" y="272" text-anchor="middle">${v} °C</text>`)}
    <rect class="box" id="cvBox" rx="4"/><path class="area" id="cvArea"/><path class="ghost" id="cvGhost"/><path class="line" id="cvLine" pathLength="1"/>
    <g id="cvAt"><line class="at" x1="0" x2="0" y1="${Y(100)}" y2="${Y(0)}"/><circle class="atp" id="cvAtP" r="5"/></g>
    <g id="cvPts">${p.map((_,k)=>html`<g class="${k===last?'pt end':'pt'}"><g><circle class="halo" r="17"/><circle class="dot" r="${k===last?6:9}"/></g></g>`)}</g>`);
  draw();
  $('cv').classList.toggle('off',!can);
  $('cvPoint').hidden=$('cvMore').hidden=!S.writable;
  const [lo,hi]=bounds(i);
  say($('cvWho'),T(`Point ${i+1} of ${last}`,`Point ${i+1} sur ${last}`));
  say($('cvX'),`${p[i][0]} °C`);say($('cvY'),pct(p[i][1]));
  for(const b of $('cvPoint').querySelectorAll('[data-nudge]')){const k=+b.dataset.nudge;b.disabled=!can||(+b.dataset.v<0?p[i][k]<=lo[k]:p[i][k]>=hi[k]);}
  const gaps=Array.from({length:60},(_,k)=>speedAt(p,20+k)-speedAt(was,20+k)), more=gaps.some(x=>x>.5), less=gaps.some(x=>x<-.5);
  say($('cvSay'),!c.live?T('The last curve read from the PC.','La dernière courbe lue sur le PC.'):!S.writable||!c.ready?T('The curve in place, as the PC applies it.','La courbe en place, telle que le PC l’applique.'):!dirty?T('Drag a point. Nothing is sent before “Apply”.','Fais glisser un point. Rien ne part avant « Appliquer ».'):
    more&&less?T('Slower in places, faster in others.','Plus lent par endroits, plus rapide ailleurs.'):less?T('Quieter, but hotter.','Plus silencieux, mais plus chaud.'):more?T('Cooler, but louder.','Plus frais, mais plus bruyant.'):T('Almost no change.','Presque aucun changement.'));
  setRange('cvTemp',t,`${t} °C`);say($('cvT'),`${t} °C`);$('cvLive').hidden=curve.temp===undefined;
  const list=c.outputs.map((o,n)=>({...o,n})).filter(o=>o.curve===curve.k), word=v=>v?pct(v):T('stopped','à l’arrêt');
  put($('cvFans'),list.length?list.map(o=>html`<div class="ef c${curve.k}"><span class="ro1">${icon(o.n===3?'pump':'fan','rot')}</span><span><b>${o.name}</b><small></small></span><em></em><i class="bar1"><i></i><s></s></i></div>`):html`<p class="empty">${T('No output follows this curve.','Aucune sortie ne suit cette courbe.')}</p>`);
  list.forEach((o,k)=>{
    const el=$('cvFans').children[k], a=aim(o,was,t), b=aim(o,p,t), rot=el.querySelector('.rot'), time=Math.round((3.4-b*.03)*5)/5;
    say(el.querySelector('small'),o.manual!==null?t<80?T('Manual: the curve does not change it','En manuel : la courbe n’y touche pas'):T('Manual, but 100% from 80 °C','En manuel, mais 100 % dès 80 °C'):b>=o.stop&&b<o.start?T(`If it already spins: starts at ${o.start}%`,`S’il tourne déjà : démarre à ${o.start} %`):
      !dirty?T('Speed with this curve','Vitesse avec cette courbe'):a===b?T('Same as before','Comme avant'):T(`${word(a)} before`,`${word(a)} avant`));
    say(el.querySelector('em'),word(b));
    el.classList.toggle('chg',a!==b);el.classList.toggle('still',!b);
    el.querySelector('.bar1 i').style.width=b+'%';el.querySelector('.bar1 s').style.left=a+'%';
    if(+rot.dataset.t!==time){rot.dataset.t=time;rot.style.animationDuration=time+'s';}
  });
  put($('cvMore'),html`${curve.before&&!dirty&&html`<button class="li" data-do="cvUndo"><span class="ic">${icon('undo')}</span><span>${T('Undo the last change','Annuler la dernière modification')}<small>${T('Puts the previous curve back right away','Remet tout de suite la courbe d’avant')}</small></span></button>`}<button class="li" data-do="cvOrigin"><span class="ic">${icon('sync')}</span><span>${T('Original curve','Courbe d’origine')}<small>${same(p,curve.origin)?T('Already this one','C’est déjà elle'):T('Shown first, nothing is sent','La montre d’abord, sans rien envoyer')}</small></span></button>`);
  for(const b of $('cvMore').children)b.disabled=!can||b.dataset.do==='cvOrigin'&&same(p,curve.origin);
  const n=p.filter((x,k)=>!same(x,was[k])).length;
  $('cvBar').classList.toggle('on',dirty);$('cvBar').inert=!dirty;
  if(n)say($('cvBarT'),T(`${n} point${n>1?'s':''} changed`,`${n} point${n>1?'s changés':' changé'}`));
  say($('cvGo'),sending?T('Sending…','Envoi…'):T('Apply','Appliquer'));$('cvGo').disabled=$('cvBack').disabled=!can;
}
export const tryAt=t=>{curve.temp=t;render();};
/** Un brouillon ne se perd jamais sans prévenir. Une courbe déjà envoyée n’est plus un brouillon. */
export function leaveCurve(next){
  const go=()=>{curve=undefined;next();};
  if(current()!=='courbe'||sending||!changed()){if(current()==='courbe')go();else next();return;}
  confirmThen({title:T('Discard your changes?','Abandonner tes changements ?'),text:T('Nothing was sent: the fans keep the curve in place.','Rien n’a été envoyé : les ventilateurs gardent la courbe en place.'),no:T('Keep editing','Continuer'),yes:T('Discard','Abandonner'),body:'',run:go});
}
/** Après une coupure ou un changement de langue, le brouillon se rouvre. */
export const reopenCurve=()=>{if(changed())push('courbe');};

// ---------- Doigt : un point se déplace, ailleurs on lit une autre température ----------
function move(at){
  const p=curve.points, [lo,hi]=bounds(curve.at), next=at.map((v,k)=>Math.max(lo[k],Math.min(hi[k],Math.round(v))));
  if(same(next,p[curve.at]))return;
  p[curve.at]=next;
  curve.shownT=(curve.shownT||0)+1;curve.shown=copy(p);
  render();
}
function bubble(on){
  const el=$('cvBub'), [t,v]=curve.points[curve.at], wide=$('cv').clientWidth, w=wide/340;
  el.classList.toggle('on',on);
  if(!on)return;
  say(el,`${t} °C · ${pct(v)}`);
  el.style.left=Math.max(56,Math.min(wide-56,X(t)*w))+'px';
  el.style.top=Y(v)*w+(v>78?50:-50)+'px';
}
const place=e=>{const r=$('cv').getBoundingClientRect();return [(e.clientX-r.left)*340/r.width,(e.clientY-r.top)*340/r.width];};
function nearest(e){
  const [x,y]=place(e), [far,i]=curve.points.slice(0,-1).map(([t,v],i)=>[Math.hypot(X(t)-x,Y(v)-y),i]).sort((a,b)=>a[0]-b[0])[0];
  return editable()&&far<36?i:-1;
}
function reach(event){
  const box=event.target.closest?.('#cv');
  if(!box||!curve||!event.isPrimary)return;
  const [x,y]=place(event), found=nearest(event), grab=found>=0;
  let slid=false, gap;
  if(grab){
    box.setPointerCapture(event.pointerId);
    curve.at=found;
    const [t,v]=curve.points[found];
    gap=[X(t)-x,Y(v)-y];
    box.classList.add('hold');render();bubble(true);
  }
  const follow=e=>{
    if(!curve)return;
    const [a,b]=place(e);
    if(grab){move([(a+gap[0]-34)*70/296+20,(252-b-gap[1])/2.36]);bubble(true);}
    else if(e.type==='pointerup'||slid||Math.abs(a-x)>7){slid=true;tryAt(Math.max(20,Math.min(90,Math.round((a-34)*70/296+20))));}
  };
  const end=e=>{
    box.removeEventListener('pointermove',follow);
    for(const name of ['pointerup','pointercancel'])box.removeEventListener(name,end);
    box.classList.remove('hold');
    if(grab){if(curve)bubble(false);}
    else if(e.type==='pointerup')follow(e);
  };
  box.addEventListener('pointermove',follow);
  for(const name of ['pointerup','pointercancel'])box.addEventListener(name,end);
}
const nudge=b=>{const at=[...curve.points[curve.at]];at[+b.dataset.nudge]+=+b.dataset.v;move(at);};
export function drag(app){
  app.addEventListener('pointerdown',reach);
  // Sur iPhone, un doigt posé près d’un point ne fait pas défiler la page.
  app.addEventListener('touchstart',event=>{if(curve&&event.target.closest?.('#cv')&&nearest(event.touches[0])>=0)event.preventDefault();},{passive:false});
  // Un appui avance d’un cran, un appui long continue.
  app.addEventListener('pointerdown',event=>{
    const b=event.target.closest('[data-nudge]');
    if(!b||b.disabled)return;
    long=false;
    clearInterval(holding);
    let rest=6;
    holding=setInterval(()=>{if(rest-->0)return;long=true;if(!curve||b.disabled||!b.isConnected)clearInterval(holding);else nudge(b);},70);
  });
  for(const name of ['pointerup','pointercancel'])document.addEventListener(name,()=>clearInterval(holding));
  app.addEventListener('click',event=>{
    const b=event.target.closest('[data-nudge]');
    if(b&&!b.disabled&&!long)nudge(b);
    long=false;
  });
}

// ---------- Envoi ----------
// La courbe a changé sur le PC pendant la retouche. Rien n’a été écrasé : c’est toi qui choisis laquelle garder.
function conflict(now){
  curve.was=now;glide('ghost',now);fade();
  confirmThen({title:T('This curve changed on the PC','Cette courbe a changé sur le PC'),text:T('Your curve is still here, and the PC’s shows as a dotted line. Nothing was overwritten.','Ton tracé est toujours là, et celui du PC s’affiche en pointillés. Rien n’a été écrasé.'),
    no:T('Keep mine','Garder le mien'),yes:T('Take the PC’s','Celui du PC'),soft:true,body:'',run(){curve.points=copy(now);glide('shown',now);render();}});
}
/** Envoie la courbe entière, puis attend que le moteur la confirme. */
async function send(points,done){
  if(sending)return;
  sending=true;
  const mine=curve, {k,was}=mine, now=()=>sys.cooling.curves[k].points;
  toast(T(`Sending: ${sys.cooling.curves[k].name} curve`,`Envoi : courbe ${sys.cooling.curves[k].name}`),'sent');
  render();
  try{
    const other=()=>!same(now(),was), ok=await engine({kind:'points',curve:k,was,points},{done,stop:other});
    if(curve!==mine)return;
    // Première réponse perdue en route : le PC a déjà cette courbe, ce n’est pas un conflit.
    const kept=ok===null&&same(now(),points);
    if(kept)toast(done);
    if(ok||kept){
      mine.was=points;mine.points=copy(points);
      glide('ghost',points);glide('shown',points);
      pulse($('cv'),[{boxShadow:'0 0 0 2px #88eacd'},{boxShadow:'0 0 0 2px rgba(136,234,205,0)'}],1300);
    }else if(ok===null)conflict(now());
  }catch(error){toast(failure(error),'bad');}
  finally{sending=false;render();}
}
const show=points=>{curve.points=copy(points);glide('shown',points);render();};
export const CURVE_DO={
  points(v){
    const g=sys.cooling.curves[v];
    curve={k:+v,was:g.points,points:copy(g.points),shown:copy(g.points),ghost:copy(g.points),at:Math.min(2,g.points.length-2),floor:g.floor};
    push('courbe');
    pulse($('cvLine'),[{strokeDasharray:'1 1',strokeDashoffset:1},{strokeDasharray:'1 1',strokeDashoffset:0}],1000);
    if(!still.matches)[...$('cvPts').children].forEach((el,i)=>el.firstElementChild.animate([{opacity:0,transform:'scale(.2)'},{opacity:1,transform:'none'}],{duration:420,delay:260+i*70,easing:EX,fill:'backwards'}));
  },
  cvAt(v){const n=curve.points.length-1;curve.at=(curve.at+ +v+n)%n;render();pulse($('cvPts').children[curve.at].firstElementChild,[{transform:'scale(1.5)'},{transform:'none'}]);},
  cvLive(){tryAt(undefined);},
  cvReset(){show(curve.was);},
  cvOrigin(){show(curve.origin);},
  cvApply(){send(copy(curve.points),T('Applied and confirmed by the engine','Appliqué et confirmé par le moteur'));},
  cvUndo(){send(copy(curve.before),T('Previous curve back in place','Courbe d’avant remise en place'));},
};
