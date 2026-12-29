// Qui utilise le PC : l’onglet Moniteur, puis une mesure, une application, un processus. Lecture seule.
import {act} from './app-link.mjs';
import {$,T,html,icon,mark,pct,put,say,still} from './app-kit.mjs';

const EX='cubic-bezier(.16,1,.3,1)', SIDE=48;
// `at` : l’instant figé, en secondes. Sans lui, tout suit le direct.
const use={sort:'cpu',group:null,at:null,all:false,app:0,process:null,heat:''};
let list, one, proc, seed;
export const play={intro:false};

// ---------- Textes ----------
const SORTS=()=>[['cpu',T('Processor','Processeur')],['ram',T('Memory','Mémoire')],['gpu','GPU'],['vram',T('Video memory','Mémoire vidéo')],['io',T('Reads and writes','Lecture et écriture')]];
const GROUPS=()=>[['',T('All','Tout')],['open',T('Open','Ouvertes')],['background',T('Background','Arrière-plan')],['windows','Windows']];
const KIND=()=>({open:T('Open application','Application ouverte'),background:T('In the background','En arrière-plan'),windows:T('Part of Windows','Partie de Windows')});
const NONE=()=>T('Not available','Non disponible');
const rank=sort=>SORTS().findIndex(([k])=>k===sort);
const num=(v,d)=>v.toLocaleString(T('en','fr'),{minimumFractionDigits:d,maximumFractionDigits:d});
const tenth=v=>num(v,v>0&&v<9.95?1:0);
const memory=mib=>mib>=1000?num(mib/1024,1)+T(' GiB',' Gio'):tenth(mib)+T(' MiB',' Mio');
const rate=kib=>tenth(Math.round(kib/102.4)/10)+T(' MiB/s',' Mio/s');
// Mémoire vidéo : Windows compte plusieurs fois les images partagées, d’où le « ≈ ».
const FORMAT=[v=>pct(tenth(v/10)),v=>memory(v/1024),v=>pct(tenth(v/10)),v=>v<1024?memory(0):'≈ '+memory(v/1024),rate];
const show=(k,v,none=NONE())=>Number.isFinite(v)?FORMAT[k](v):none;
const maker=a=>a.p||T('Publisher not given','Éditeur non indiqué');
const count=n=>n+' '+T(n===1?'process':'processes','processus');
const moment=ms=>{
  const t=new Date(ms), lang=T('en','fr'), hour=t.toLocaleTimeString(lang,{hour:'2-digit',minute:'2-digit'});
  if(t.toDateString()===new Date().toDateString())return T(`today at ${hour}`,`aujourd’hui à ${hour}`);
  const day=t.toLocaleDateString(lang,{day:'numeric',month:'long'});
  return T(`${day} at ${hour}`,`le ${day} à ${hour}`);
};
const started=ms=>{const text=Number.isFinite(ms)?moment(ms):NONE();return text[0].toUpperCase()+text.slice(1);};
const parent=(by,process)=>({
  boot:T('Windows, when the PC started','Windows, au démarrage du PC'),login:T('Windows, when the session opened','Windows, à l’ouverture de session'),
  closed:T('Not available, that program is closed','Non disponible, ce programme est fermé'),
  desktop:`${T('Windows desktop','Bureau de Windows')} (${by.f})`,windows:`Windows (${by.f})`,
})[by.kind]||(process?`${by.f} (${by.pid})`:by.n===by.f?by.f:`${by.n} (${by.f})`);
function lead(a){
  const {by,since}=a.from, part=a.k==='windows', origin={
    boot:T('Part of Windows, started with the PC.','Partie de Windows, lancée au démarrage du PC.'),
    login:T('Part of Windows, started when your session opened.','Partie de Windows, lancée à l’ouverture de ta session.'),
    closed:T('The program that started it is closed. Windows no longer says which one.','Le programme qui l’a lancée est fermé. Windows ne dit plus lequel.'),
    desktop:T('Started from the Windows desktop.','Lancée depuis le bureau de Windows.'),
    windows:part?T('Part of Windows, started by Windows itself.','Partie de Windows, lancée par Windows lui-même.'):T('Started by Windows itself.','Lancée par Windows lui-même.'),
  }[by.kind]||T(`Started by ${by.n}.`,`Lancée par ${by.n}.`);
  return origin+(Number.isFinite(since)&&by.kind!=='boot'?' '+T(`Running since ${moment(since)}.`,`Démarrée ${moment(since)}.`):'');
}

// ---------- Icônes : dessinées par Windows, relues en pixels. Une lettre en attendant ----------
const pictures=new Map(), later=new Map(), missing=new Set();
function face(el,a){
  const known=pictures.get(a.id);
  if(known===undefined)missing.add(a.id);
  if(put(el,known?html`<canvas class="ai" width="${SIDE}" height="${SIDE}" data-p="${a.id}" aria-hidden="true"></canvas>`:html`<span class="ai none" aria-hidden="true">${[...a.n][0]?.toUpperCase()}</span>`)&&known)
    el.firstElementChild.getContext('2d').putImageData(known,0,0);
}
async function icons(){
  const now=performance.now(), apps=[...missing].filter(id=>!(later.get(id)>now)).slice(0,12);
  missing.clear();
  if(!apps.length)return;
  for(const id of apps)later.set(id,now+3000);
  const r=await ask({kind:'icons',apps});
  if(r?.side!==SIDE)return;
  for(const [id,data] of Object.entries(r.icons)){
    const px=data&&Uint8ClampedArray.from(atob(data),c=>c.charCodeAt(0));
    pictures.set(+id,px?.length===SIDE*SIDE*4?new ImageData(px,SIDE):null);
  }
}

// ---------- Lectures. Une réponse qui ne correspond plus à la demande est ignorée ----------
const ask=body=>act(body,{key:'read:'+body.kind,patient:false}).catch(()=>{});
const WISH={
  mesure:()=>({kind:'apps',sort:use.sort,group:use.group,at:use.at,all:use.all}),
  application:()=>({kind:'app',id:use.app,at:use.at}),
  processus:()=>({kind:'app',id:use.app,process:use.process,at:use.at}),
};
export async function read(page){
  if(WISH[page]){
    const wish=JSON.stringify(WISH[page]()), r=await ask(JSON.parse(wish));
    if(!r||wish!==JSON.stringify(WISH[page]()))return;
    if(page==='mesure'){
      // Un instant figé reste lisible après avoir quitté la courbe du PC.
      const kept=use.at&&!r.apps&&list?.wish===wish?list:r;
      list={wish,sort:use.sort,now:r.now,curve:r.curve||[],apps:kept.apps,total:kept.total,count:kept.count};
    }else if(use.at&&!r.app&&one?.wish===wish&&!one.gone)one.now=r.now;
    else{
      // Fermée depuis : garder ce qu’on en savait, et le dire.
      const same=one?.id===use.app&&one;
      one={...(r.app||same),id:use.app,wish,gone:!r.app,now:r.now};
      if(r.app?.process)proc=r.app.process;
      one.lost=page==='processus'&&!r.app?.process;
    }
    PAGES[page]();
  }
  await icons();
}

// ---------- Écrans ----------
const top=(id,label='')=>html`<div class="top"><button class="back" data-do="back">${icon('back')}<span id="${id}">${label}</span></button><button class="pill press" data-do="hold"></button></div>`;
export const screens=banner=>html`
  <section class="scr push" id="s-mesure" aria-label="${T('Who is using it','Qui l’utilise')}">${top('uBack',T('System','Système'))}${banner}
    <div class="chips" id="uSorts"></div>
    <div class="chart touch"><h4><span id="uName"></span><b id="uNow"></b></h4><div class="cv" id="uCurve"><svg viewBox="0 0 320 84" preserveAspectRatio="none" aria-hidden="true"><path class="are"/><path class="lin" vector-effect="non-scaling-stroke"/></svg><i class="cur" id="uCur" hidden></i></div></div>
    <p class="note" id="uHint"></p>
    <div class="sec"><h3>${T('Who is using it','Qui l’utilise')}</h3><span class="small" id="uWhen"></span></div>
    <p class="ro" id="uWarn" hidden></p>
    <div class="chips" id="uGroups"></div>
    <div class="list" id="uList"></div><p class="empty" id="uEmpty" hidden></p>
    <button class="btn sec2 press wide gap" id="uAll" data-do="everything" hidden></button>
    <p class="note" id="uNote"></p></section>
  <section class="scr push" id="s-application" aria-label="Application">${top('aBack')}${banner}
    <div class="hd"><span class="pic" id="aPic"></span><div><h2 id="aName"></h2><p id="aKind"></p></div></div><p class="lead" id="aLead"></p>
    <div class="kpis five" id="aFive"></div>
    <div class="sec"><h3>${T('Where it comes from','D’où elle vient')}</h3></div><dl class="facts" id="aFacts"></dl>
    <div class="sec"><h3 id="aCount"></h3><span class="small">${T('Tap for details','Touche pour le détail')}</span></div><div class="list" id="aList"></div>
    <p class="note">${T('Windows gives no temperature, no watts and no internet traffic for a single application.','Windows ne donne ni la température, ni les watts, ni le débit internet d’une application.')}</p></section>
  <section class="scr push" id="s-processus" aria-label="${T('Process','Processus')}">${top('pBackTo')}${banner}
    <div class="hd"><span class="pic" id="oPic"></span><div><h2 id="oName"></h2><p id="oKind"></p></div></div><p class="lead" id="oLead" hidden></p>
    <div class="kpis five" id="oFive"></div>
    <div class="sec"><h3>${T('What Windows says','Ce que Windows en dit')}</h3></div><dl class="facts" id="oFacts"></dl>
    <p class="note">${T('Prisme does not read the command line: it can hold a password or a key.','Prisme ne lit pas la ligne de commande : elle peut contenir un mot de passe ou une clé.')}</p></section>`;

const chips=(what,choices,on)=>choices.map(([v,label])=>html`<button class="chip" data-do="${what}" data-v="${v}" aria-pressed="${v===on}">${label}</button>`);
// Liste tenue par clé : les lignes glissent à leur nouvelle place au lieu de sauter.
function rows(el,items,key,make,fill){
  const old=new Map([...el.children].map(c=>[c.dataset.key,c])), was=new Map([...old].map(([k,c])=>[k,c.offsetTop]));
  items.forEach((item,i)=>{
    const k=String(item[key]);
    let row=old.get(k);
    if(!row){const box=document.createElement('div');put(box,make(item));row=box.firstElementChild;row.dataset.key=k;}
    old.delete(k);
    if(el.children[i]!==row)el.insertBefore(row,el.children[i]||null);
    fill(row,item);
  });
  for(const row of old.values())row.remove();
  if(still.matches)return;
  for(const row of el.children){
    const dy=was.has(row.dataset.key)?was.get(row.dataset.key)-row.offsetTop:0;
    if(dy)row.animate([{transform:`translateY(${dy}px)`},{transform:'none'}],{duration:420,easing:EX});
  }
}
const pill=page=>put($('s-'+page).querySelector('.pill'),use.at?html`${icon('play')}${T('Live','Direct')}`:html`${icon('hold')}${T('Hold','Figer')}`);
const age=now=>Math.max(0,(now||0)-use.at);

function mesure(){
  const names=Object.fromEntries(SORTS()), {sort}=use, k=rank(sort);
  $('s-mesure').dataset.m=sort;
  pill('mesure');
  put($('uSorts'),chips('sort',SORTS(),sort));
  put($('uGroups'),chips('group',GROUPS(),use.group||''));
  const now=list?.now, bare=sort==='io';
  $('uCurve').hidden=$('uHint').hidden=bare;
  say($('uHint'),use.at?T('The list is held at that moment. Tap “Live” to come back.','Liste figée à cet instant. Touche « Direct » pour revenir.'):T('Put your finger on a peak to see who caused it.','Pose le doigt sur un pic pour voir qui l’a causé.'));
  const spot=use.at&&now?(use.at-now+89)/89:-1;
  $('uCur').hidden=!(spot>=0);
  if(spot>=0)$('uCur').style.left=Math.min(1,spot)*100+'%';
  say($('uWhen'),!use.at?T('Live','En direct'):age(now)?T(`Held, ${age(now)} s ago`,`Figé, il y a ${age(now)} s`):T('Held just now','Figé à l’instant'));
  const heat={gpuTemp:T('Windows does not say how many degrees come from each application. Here is what keeps the GPU busy.','Windows ne dit pas combien de degrés viennent de chaque application. Voici qui fait travailler le GPU.'),
    gpuPower:T('Windows does not say how many watts go to each application. Here is what keeps the GPU busy.','Windows ne dit pas combien de watts vont à chaque application. Voici qui fait travailler le GPU.')}[use.heat];
  $('uWarn').hidden=!heat;
  say($('uWarn'),heat||'');
  // Pendant un changement de mesure, garder l’ancienne liste entière plutôt qu’un mélange.
  if(list&&list.sort!==sort)return;
  const total=list?.total, found=list?.apps, of=total?.of*1024;
  say($('uName'),`${names[sort]} · ${use.at&&!bare&&age(now)?T(`${age(now)} s ago`,`il y a ${age(now)} s`):bare?T('all together','au total'):'90 s'}`);
  say($('uNow'),!total?'–':sort==='io'?show(k,total.io,'–'):sort==='ram'||sort==='vram'?Number.isFinite(total.used)?`${memory(total.used)} ${T('of','sur')} ${memory(total.of)}`:'–':Number.isFinite(total.pct)?pct(total.pct):'–');
  if(!bare)trace(list?.curve||[],now);
  $('uEmpty').hidden=!!found?.length;
  say($('uEmpty'),!list?T('Reading…','Lecture en cours…'):!found?use.at?T('That moment is no longer in memory.','Cet instant n’est plus en mémoire.'):T('Waiting for the first reading.','En attente du premier relevé.'):T('Nothing here right now.','Rien ici pour le moment.'));
  const share=v=>Math.min(1,Math.max(0,sort==='ram'||sort==='vram'?v/of:sort==='io'?v/61440:v/1000))||0;
  rows($('uList'),found||[],'id',a=>html`<button class="ap" data-do="app" data-v="${a.id}"><span class="pic"></span><span class="nm"><b>${a.n}</b><small></small></span><span class="v"></span><i class="br"><i></i></i></button>`,(row,a)=>{
    face(row.firstElementChild,a);
    say(row.querySelector('small'),`${maker(a)} · ${count(a.c)}`);
    say(row.querySelector('.v'),show(k,a.v[k],'–'));
    row.querySelector('.br>i').style.width=share(a.v[k])*100+'%';
  });
  $('uAll').hidden=!(list?.count>found?.length);
  say($('uAll'),T(`Show all ${list?.count}`,`Montrer les ${list?.count}`));
  const shared=Number.isFinite(total?.shared)?T(` Another ${memory(total.shared)} is shared, compressed or held by the kernel: Windows assigns it to no one.`,` ${memory(total.shared)} de plus sont partagés, compressés ou pris par le noyau : Windows ne les attribue à personne.`):'';
  say($('uNote'),{cpu:T('Share of the whole processor, all cores included. Task Manager often shows more, because it also counts the extra speed of turbo.','Part du processeur entier, tous cœurs compris. Le Gestionnaire des tâches affiche souvent plus, car il compte aussi l’accélération du turbo.'),
    ram:T('Memory set aside for each application.','Mémoire réservée à chaque application.')+shared,
    gpu:T('The total comes from NVIDIA and the shares from Windows. They do not always add up.','Le total vient de NVIDIA, la part de chaque application vient de Windows. Les deux ne s’additionnent pas toujours.'),
    vram:T('Approximate: Windows counts images shared between applications several times.','Valeur approchée : Windows compte plusieurs fois les images partagées entre applications.'),
    io:T('Files, devices and part of the network together. Windows does not split them without administrator rights.','Fichiers, périphériques et une partie du réseau, ensemble. Windows ne les sépare pas sans droits d’administrateur.')}[sort]);
}
function trace(curve,now){
  let line='', area='', x=0, before;
  for(const [t,v] of curve){
    const at=(t-now+89)*320/89;
    if(!Number.isFinite(v)||at<0){if(before)area+=`L${x} 84Z`;before=0;continue;}
    // Un trou dans les relevés reste un trou : ne pas relier deux points éloignés.
    const joined=before&&t-before<=3, y=(84-Math.min(1,v/100)*80).toFixed(1);
    if(before&&!joined)area+=`L${x} 84Z`;
    x=at.toFixed(1);
    line+=`${joined?'L':'M'}${x} ${y}`;
    area+=joined?`L${x} ${y}`:`M${x} 84L${x} ${y}`;
    before=t;
  }
  const [fill,stroke]=$('uCurve').querySelectorAll('path');
  mark(fill,'d',before?area+`L${x} 84Z`:area);
  mark(stroke,'d',line);
}

const facts=(el,all)=>put(el,all.map(([name,value])=>html`<div><dt>${name}</dt><dd class="${value===NONE()?'na':''}">${value}</dd></div>`));
function measures(el,v){
  put(el,SORTS().map(([,name])=>html`<div><small>${name}</small><b></b></div>`));
  [...el.children].forEach((c,k)=>{say(c.lastElementChild,show(k,v?.[k]));c.classList.toggle('na',!Number.isFinite(v?.[k]));});
}
function application(){
  pill('application');
  const names=Object.fromEntries(SORTS()), a=one?.id===use.app&&one.n?one:seed, whole=a?.from;
  say($('aBack'),list?names[use.sort]:T('System','Système'));
  if(!a)return;
  face($('aPic'),a);
  say($('aName'),a.n);
  put($('aKind'),html`${maker(a)}<br>${KIND()[a.k]}`);
  const gone=one?.id===use.app&&one.gone;
  say($('aLead'),gone?use.at?T('It was not running at that moment, or that moment is no longer in memory.','Elle ne tournait pas à cet instant, ou cet instant n’est plus en mémoire.'):T('It is no longer running. Here is its last reading.','Elle ne tourne plus. Voici son dernier relevé.'):whole?lead(a):T('Reading…','Lecture en cours…'));
  measures($('aFive'),gone&&use.at?null:a.v);
  say($('aCount'),a.c>1?count(a.c):T('Its process','Son processus'));
  if(!whole){put($('aFacts'),'');rows($('aList'),[],'pid');return;}
  const s=a.signature;
  facts($('aFacts'),[[T('Started by','Lancée par'),parent(a.from.by)],[T('Started','Démarrée'),started(a.from.since)],[T('File','Fichier'),a.from.path||NONE()],
    ['Signature',{checking:T('Checking…','Vérification…'),valid:T(`Valid, ${s.by}`,`Valide, ${s.by}`),invalid:T('Not valid','Non valide'),missing:T('No signature','Aucune signature')}[s.state]||NONE()],
    [T('Account','Compte'),{mine:T('Yours','Le tien'),system:T('Windows system account','Compte système de Windows'),other:T('Another account','Un autre compte')}[a.account]||NONE()]]);
  const k=use.sort==='io'?0:rank(use.sort), order=[...a.processes].sort((x,y)=>(y.v[k]??-1)-(x.v[k]??-1));
  rows($('aList'),order,'pid',p=>html`<button class="ap pr" data-do="process" data-v="${p.pid}"><span class="nm"><b>${p.f}</b><small></small></span><span class="v"></span>${icon('go','chev')}</button>`,(row,p)=>{
    say(row.querySelector('small'),`${p.s.join(', ')||(p.w?T('Visible window','Fenêtre visible'):T('No window','Sans fenêtre'))} · ${T('no.','n°')} ${p.pid}`);
    say(row.querySelector('.v'),show(k,p.v[k],'–'));
  });
}
function processus(){
  pill('processus');
  const a=one?.id===use.app&&one, p=proc?.pid===use.process?proc:a&&a.processes?.find(x=>x.pid===use.process);
  if(!a||!p)return;
  say($('pBackTo'),a.n);
  face($('oPic'),a);
  say($('oName'),p.f);
  say($('oKind'),T(`Process of ${a.n}`,`Processus de ${a.n}`));
  $('oLead').hidden=!a.lost;
  say($('oLead'),use.at?T('It was not running at that moment, or that moment is no longer in memory.','Il ne tournait pas à cet instant, ou cet instant n’est plus en mémoire.'):T('It has ended. Here is its last reading.','Il est terminé. Voici son dernier relevé.'));
  measures($('oFive'),a.lost&&use.at?null:p.v);
  if(p.from)facts($('oFacts'),[[T('Number (PID)','Numéro (PID)'),p.pid],[T('Window','Fenêtre'),p.w?T('Yes, visible','Oui, visible'):T('None','Aucune')],[T('Started by','Lancé par'),parent(p.from.by,true)],[T('Started','Démarré'),started(p.from.since)],
    [T('Threads','Fils d’exécution'),p.t],[T('File','Fichier'),p.from.path||NONE()],...p.s.length?[['Services',p.s.join(', ')]]:[]]);
}
export const PAGES={mesure,application,processus};

// ---------- L’onglet Moniteur ----------
let counting=false;
const KPI=()=>[['cpu',T('Processor','Processeur'),'%'],['ram',T('Memory','Mémoire'),'%'],['gpu','GPU','%'],['gpuTemp',T('GPU temperature','Température GPU'),'°C'],['gpuPower',T('GPU power','Puissance GPU'),'W'],['vram',T('Video memory','Mémoire vidéo'),'%']];
export function monitor(sys){
  use.at=null;
  use.all=false;
  put($('kpis'),KPI().map(([key,name,unit])=>html`<button data-st data-do="metric" data-v="${key}"><small>${name}</small><b>–</b><em>${unit}</em><span class="who"></span></button>`));
  if(!sys){say($('sysAt'),T('Reading…','Lecture en cours…'));return;}
  const age=sys.age===null?null:sys.age+Math.floor((Date.now()-sys.at)/1000), fresh=age!==null&&age<=5;
  say($('sysAt'),age===null?T('Reading…','Lecture en cours…'):age<3?T('Just read','Lecture à l’instant'):T(`Read ${age} s ago`,`Lecture il y a ${age} s`));
  const cells=[...$('kpis').children];
  const write=share=>{for(const el of cells){const v=sys.kpis[el.dataset.v];say(el.children[1],Number.isFinite(v)?Math.round(v*share):'–');}};
  cells[3].classList.toggle('hot',sys.over);
  for(const el of cells){
    const key=el.dataset.v, who=el.lastElementChild, a=sys.top?.[key];
    if(key==='gpuTemp'||key==='gpuPower')put(who,html`<span class="dim">${T('Follows the GPU','Suit le GPU')}</span>`);
    else{put(who,a&&html`<span class="pic"></span><span>${a.n}</span>`);if(a)face(who.firstElementChild,a);}
  }
  say($('uTotal'),sys.top?T(`${sys.top.apps} applications and services, ${count(sys.top.processes)}`,`${sys.top.apps} applications et services, ${count(sys.top.processes)}`):T('Reading…','Lecture en cours…'));
  if(play.intro&&fresh){
    play.intro=false;
    if(!still.matches){
      counting=true;
      const t0=performance.now();
      requestAnimationFrame(function step(now){
        const p=Math.min(1,Math.max(0,(now-t0)/900));
        write(1-(1-p)**4);
        if(p<1&&!$('s-systeme').inert)requestAnimationFrame(step);else{counting=false;write(1);}
      });
    }
    spark(sys,true);
  }else spark(sys,false);
  if(!counting)write(1);
  const {cpuTenths,ramMib}=sys.prisme, known=Number.isFinite(cpuTenths)&&Number.isFinite(ramMib);
  say($('sysNote'),T(`Alert at ${sys.limit} °C, ${sys.over?'reached':'not reached'}.`,`Seuil d’alerte ${sys.limit} °C, ${sys.over?'atteint':'non atteint'}.`)+
    (known?' '+T(`Prisme uses ${cpuTenths/10}% of the processor and ${ramMib} MiB on the PC.`,`Prisme utilise ${String(cpuTenths/10).replace('.',',')} % du processeur et ${ramMib} Mio sur le PC.`):''));
}
function spark(sys,first){
  const all=sys.history, real=all.filter(Number.isFinite), limit=sys.limit;
  say($('gpuNow'),Number.isFinite(sys.kpis.gpuTemp)?sys.kpis.gpuTemp+' °C':'–');
  const low=Math.min(50,...real)-5, high=Math.max(limit,...real)+5, y=v=>(130-(v-low)/(high-low)*122).toFixed(1);
  let line='', area='', from=-1;
  all.forEach((v,i)=>{
    const x=((90-all.length+i)*320/89).toFixed(1);
    if(!Number.isFinite(v)){from=-1;return;}
    line+=`${from<0?'M':'L'}${x} ${y(v)}`;
    area+=from<0?`M${x} 130L${x} ${y(v)}`:`L${x} ${y(v)}`;
    if(i===all.length-1||!Number.isFinite(all[i+1]))area+=`L${x} 130Z`;
    from=i;
  });
  put($('spark'),html`<line class="lim" x1="0" x2="320" y1="${y(limit)}" y2="${y(limit)}" vector-effect="non-scaling-stroke"/><path class="are" d="${area}"/><path class="lin" d="${line}" vector-effect="non-scaling-stroke" pathLength="1"/>`);
  if(first&&!still.matches)$('spark').lastElementChild.animate([{strokeDasharray:'1 1',strokeDashoffset:1},{strokeDasharray:'1 1',strokeDashoffset:0}],{duration:1100,easing:EX});
}

// ---------- Gestes. `open` montre un écran, `turn` redessine puis relit ----------
export function gestures({open,turn}){
  const sort=v=>{
    use.heat=v==='gpuTemp'||v==='gpuPower'?v:'';
    use.sort=use.heat?'gpu':v;
  };
  // Le doigt sur la courbe choisit le relevé le plus proche.
  const pick=event=>{
    const r=$('uCurve').getBoundingClientRect(), goal=list?.now-89+Math.min(1,Math.max(0,(event.clientX-r.left)/r.width))*89;
    const [at]=list?.curve.reduce((a,b)=>Math.abs(b[0]-goal)<Math.abs(a[0]-goal)?b:a,[Infinity])||[];
    if(Number.isFinite(at)&&at!==use.at){use.at=at;turn();}
  };
  let held;
  const app=$('app');
  app.addEventListener('pointerdown',event=>{const el=event.target.closest('#uCurve');if(el){held=event.pointerId;el.setPointerCapture(held);pick(event);}});
  app.addEventListener('pointermove',event=>{if(event.pointerId===held)pick(event);});
  for(const name of ['pointerup','pointercancel'])app.addEventListener(name,()=>{held=undefined;});
  return {
    metric(v){sort(v);use.group=null;list=undefined;open('mesure');},
    everything(){use.all=true;turn();},
    sort(v){sort(v);turn();},
    group(v){use.group=v||null;turn();},
    hold(){use.at=use.at?null:(list?.now&&one?.now?Math.max(list.now,one.now):list?.now||one?.now)||null;turn();},
    app(v){use.app=+v;use.process=null;seed=list?.apps?.find(a=>a.id===use.app);if(one?.id!==use.app)one=undefined;open('application');},
    process(v){use.process=+v;open('processus');},
  };
}
