// Automatismes : les couches, leurs règles et l’éditeur d’une règle.
// app.mjs et ce fichier s’importent l’un l’autre : ici, rien ne s’exécute avant le premier affichage.
import {$,T,html,icon,many,mark,pct,put,say,still,wait} from './app-kit.mjs';
import {act} from './app-link.mjs';
import {field,range} from './app-frame.mjs';
import {EX,S,ask,cat,closeSheet,current,effect,held,openSheet,plain,pop,profs,push,read,render,screen,setRange,thumbs,tick,toast,val,wake} from './app.mjs';
import {confirmThen,fresh,longer,nameThen,swap} from './app-profiles.mjs';

let auto;           // ce que le PC a enregistré, relu toutes les trois secondes
let draft;          // la règle ouverte dans l’éditeur : rien ne part avant « Enregistrer »
let seen=-1;        // couche affichée, -1 pour celle en cours
let cut=false, sending=false, menu, model='';
let at=0, deep=false, find='', first=-1;    // étape ouverte et sa recherche de scène
const pulse=(el,frames,duration=420)=>{if(el&&!still.matches)el.animate(frames,{duration,easing:EX});};

// ---------- Une règle telle que le PC l’enregistre, et telle que l’éditeur la manipule ----------
// Une valeur est un mot seul (« Next ») ou un mot avec sa donnée ({Level:40}).
const tag=v=>typeof v==='string'?v:Object.keys(v)[0], num=v=>typeof v==='string'?0:Object.values(v)[0];
const second=s=>s.join&&num(s.join);
const HALF={BelowHalf:{BrightnessBelow:50},AtLeastHalf:{BrightnessAtLeast:50}}, plainIf=c=>HALF[c]||c;
const blank=action=>({action,delay_ms:0,condition:'Always',join:null,counter:null,variable:'A'});
const step=s=>({...blank(),...s,condition:plainIf(s.condition||'Always'),join:s.join?{[tag(s.join)]:plainIf(num(s.join))}:null});
const open=({name='',trigger,value,action,enabled,program:{repeat=1,then=[],...rest}={}})=>({name,trigger,value,enabled,repeat,steps:[{action,...rest},...then].map(step)});
const bare=({join,counter,...s})=>({...s,...(join&&{join}),...(counter&&{counter})});
function pack({name,trigger,value,enabled,repeat,steps}){
  const [{action,...rest},...then]=steps.map(bare);
  return {...(name&&{name}),trigger,value,action,enabled,program:{repeat,...rest,then}};
}
const core=({name,trigger,value,enabled,repeat,steps})=>structuredClone({name,trigger,value,enabled,repeat,steps});

export async function readRules(){
  const r=await read('rules');
  if(Array.isArray(r?.layers)){auto={...r,layers:r.layers.map(b=>({...b,rules:b.rules.map(({rule,...x})=>({...x,...open(rule)}))}))};S.rules.active=r.active;render();}
  return auto?.running?500:3000;
}
/** Une modification à la fois. Tout est relu ensuite, même après un refus : les règles ont pu changer sur le PC. */
async function change(text,edit,{layer=auto.layer,rule,was,...more}={}){
  if(sending)return;
  sending=true;
  const live=val('session',S.rules.active), of=edit.kind==='create'?undefined:{layer,rule:rule?.id,was:was||(rule||auto.layers[layer]).was};
  try{
    const r=await ask(text,act({kind:'macros',of,edit}),more);
    if(r){held.delete('session');cut||=live;}
    await readRules();
    return r;
  }finally{sending=false;render();}
}

// ---------- Mots communs ----------
const APPS=['Foreground','Start','Exit'], TIMES=['Idle','Resume'];
const sample=()=>T('game.exe','jeu.exe');
const WHEN=()=>[['Foreground','window',T('In front','Premier plan'),T('When an app comes to the front','Quand une appli passe devant'),''],['Start','play',T('Opening','Lancement'),T('When an app opens','Quand une appli s’ouvre'),''],
  ['Exit','exit',T('Closing','Fermeture'),T('When an app closes','Quand une appli se ferme'),''],['Idle','moon',T('Idle','Inactivité'),T('After a while without keyboard or mouse','Après un temps sans clavier ni souris'),'600'],
  ['Resume','keyboard',T('Back at the keyboard','Retour au clavier'),T('When you come back after a break','Quand tu reviens après une absence'),'600'],['Clock','clock',T('Local time','Heure locale'),T('Every day, at the PC’s time','Chaque jour, à l’heure du PC'),'18:30'],
  ['Shortcut','key',T('Shortcut','Raccourci'),T('Ctrl + Alt and a key, on the PC’s keyboard','Ctrl + Alt et une touche, au clavier du PC'),'1'],['Power','plug',T('Power supply','Alimentation'),T('When the PC switches to mains or battery','Quand le PC passe sur secteur ou batterie'),'DC'],
  ['BatteryBelow','battery',T('Low battery','Batterie faible'),T('When the charge drops below a threshold','Quand la charge passe sous un seuil'),'20']];
const whenText=({trigger,value:v})=>({Foreground:()=>T(`${v||'An app'} in front`,`${v||'Une appli'} au premier plan`),Start:()=>T(`${v||'An app'} opens`,`Lancement ${v?'de '+v:'d’une appli'}`),Exit:()=>T(`${v||'An app'} closes`,`Fermeture ${v?'de '+v:'d’une appli'}`),
  Idle:()=>T(`After ${longer(v)} idle`,`Après ${longer(v)} sans activité`),Resume:()=>T(`Back after ${longer(v)}`,`Retour après ${longer(v)} d’absence`),Clock:()=>T(`${v||'Time'} · every day`,`${v||'Heure'} · tous les jours`),Shortcut:()=>`Ctrl + Alt + ${v}`,
  Power:()=>v==='AC'?T('Switch to mains','Passage sur secteur'):T('Switch to battery','Passage sur batterie'),BatteryBelow:()=>T(`Battery below ${v}%`,`Batterie sous ${v} %`)})[trigger]();
const title=r=>r.name||whenText(r);
const usable=()=>(profs||[]).filter(p=>!p.manual);
const gone=a=>tag(a)==='Saved'&&!!profs&&!usable().some(p=>p.slot===num(a));
const MEDIA=()=>[T('Play or pause media','Lecture ou pause média'),T('Previous track','Piste précédente'),T('Next track','Piste suivante'),T('Mute or unmute','Couper ou rétablir le son')];
const doText=a=>({Scene:v=>effect(v)?.n||T(`Effect ${v}`,`Scène ${v}`),Saved:v=>gone(a)?T('Removed profile','Profil retiré'):`${T('Profile','Profil')} ${profs?.find(p=>p.slot===v).name||''}`,Level:v=>`${T('Brightness','Luminosité')} ${pct(v)}`,Media:v=>MEDIA()[v],
  Next:()=>T('Next effect','Scène suivante'),Previous:()=>T('Previous effect','Scène précédente'),TogglePlaylist:()=>T('Toggle auto play','Alterner la lecture des profils'),Pause:()=>T('Pause','Mettre en pause')})[tag(a)](num(a));
const COND=()=>[['Always',T('Always','Toujours')],['PlaylistOn',T('Auto play is on','Lecture auto en marche')],['PlaylistOff',T('Auto play is off','Lecture auto à l’arrêt')],['BrightnessBelow',T('Brightness below…','Luminosité sous…')],['BrightnessAtLeast',T('Brightness at least…','Luminosité d’au moins…')],
  ['CounterBelow',T('Counter below…','Compteur sous…')],['CounterAtLeast',T('Counter at least…','Compteur d’au moins…')],['Pass',T('Only on pass…','Seulement au passage…')]];
const condText=(c,x)=>({Always:()=>T('always','toujours'),PlaylistOn:()=>T('auto play is on','lecture auto en marche'),PlaylistOff:()=>T('auto play is off','lecture auto à l’arrêt'),BrightnessBelow:v=>`${T('brightness','luminosité')} < ${pct(v)}`,BrightnessAtLeast:v=>`${T('brightness','luminosité')} ≥ ${pct(v)}`,
  CounterBelow:v=>`${T('counter','compteur')} ${x} < ${v}`,CounterAtLeast:v=>`${T('counter','compteur')} ${x} ≥ ${v}`,Pass:v=>`${T('pass','passage')} ${v}`})[tag(c)](num(c));
const ifText=s=>s.condition==='Always'&&!s.join?'':`${T('if','si')} ${condText(s.condition,s.variable)}${s.join?` ${tag(s.join)==='And'?T('and','et'):T('or','ou')} ${condText(second(s),s.variable)}`:''}`;
const countText=s=>s.counter?`${T('counter','compteur')} ${s.variable} ${{Increment:'+ 1',Decrement:'− 1',Brightness:T('= brightness','= luminosité')}[tag(s.counter)]||`= ${num(s.counter)}`}`:'';
const seconds=ms=>T(`${ms/1000} s`,`${String(ms/1000).replace('.',',')} s`);
const notes=s=>[s.delay_ms>0&&`${T('after','après')} ${seconds(s.delay_ms)}`,ifText(s),countText(s)].filter(Boolean).join(' · ');
const base=(trigger,value,action)=>({name:'',trigger,value,enabled:true,repeat:1,steps:[blank(action)]});
const MODELS=()=>[['clock',T('Change effect in the evening','Changer de scène le soir'),T('18:30, next effect','18:30, scène suivante'),()=>base('Clock','18:30','Next')],['moon',T('Dim the lights','Réduire l’intensité'),T('After 10 min idle, 30%','Après 10 min sans activité, 30 %'),()=>base('Idle','600',{Level:30})],
  ['key',T('Go to the next effect','Passer à la scène suivante'),'Ctrl + Alt + 1',()=>base('Shortcut','1','Next')]];
const LAYERS=()=>[['',T('Empty','Vide'),T('You add the rules one by one','Tu ajoutes les règles une par une')],['0',T('Power supply','Alimentation'),T('30% on battery, 75% on mains','30 % sur batterie, 75 % sur secteur')],
  ['1',T('Idle','Inactivité'),T('20% after 10 min, 80% on return','20 % après 10 min, 80 % au retour')],['2',T('Local time','Heure locale'),T('One profile at 08:00, another at 18:30','Un profil à 8 h, un autre à 18 h 30')]];

/** Motif de refus avant l’envoi, ou rien. Le PC refait chacun de ces contrôles. */
function fault(r,book,id){
  const v=r.value, n=r.steps.length, [one]=r.steps, uses=(s,k)=>[s.condition,second(s)].some(c=>c&&tag(c)===k&&num(c)>r.repeat);
  if(APPS.includes(r.trigger)&&!/^[^\\/:*?"<>|\p{Cc}]{1,251}\.exe$/iu.test(v))return T('Give the name of the app, for example game.exe.','Donne le nom de l’appli, par exemple jeu.exe.');
  if(TIMES.includes(r.trigger)&&!(+v>=1&&+v<=2147483))return T('Choose a duration of at least one second.','Choisis une durée d’au moins une seconde.');
  if(r.trigger==='Clock'&&!/^([01]\d|2[0-3]):[0-5]\d$/.test(v))return T('Choose a time.','Choisis une heure.');
  if(r.steps.some(s=>gone(s.action)))return T('A profile of this rule no longer exists. Choose another one.','Un profil de cette règle n’existe plus. Choisis-en un autre.');
  if(r.steps.some((s,i)=>s.action==='Pause'&&(i<n-1||r.repeat>1)))return T('The pause must be the last step, with a single pass.','La pause doit être la dernière étape, avec un seul passage.');
  if(r.steps.some(s=>tag(s.action)==='Media')&&(r.trigger!=='Shortcut'||n>1||r.repeat>1||notes(one)))return T('A media key needs a shortcut and a single step, with no wait and no condition.','Une touche média demande un raccourci et une seule étape, sans attente ni condition.');
  if(r.steps.some(s=>uses(s,'Pass')))return T('A step waits for a pass that does not exist.','Une étape attend un passage qui n’existe pas.');
  if(n*r.repeat>256)return T('Too many steps once repeated: 256 at most.','Trop d’étapes une fois répétées : 256 au plus.');
  if(r.steps.reduce((t,s)=>t+s.delay_ms,0)*r.repeat>600000)return T('The waits exceed 10 minutes in total.','Les attentes dépassent 10 minutes au total.');
  const same=x=>JSON.stringify([x.trigger,x.value.toLowerCase(),x.repeat,x.steps]);
  return book.rules.some(x=>x.id!==id&&same(x)===same(r))?T('This layer already has this rule. Change the trigger or a step.','Cette couche a déjà cette règle. Change le déclencheur ou une étape.'):'';
}

// ---------- Liste : une couche en cours, les autres en réserve ----------
const shown=()=>auto.layers[seen]?seen:auto.layer;
const here=()=>auto.layers[auto.layer], ruleOf=v=>here().rules.find(r=>r.id===+v);
export function automations(){
  const active=val('session',S.rules.active), ready=auto&&!auto.invalid;
  mark($('auSess'),'aria-checked',active);
  put($('auCut'),cut&&!active&&html`<div class="ro cut">${icon('alert')}<span>${T('The change turned automations off, like on the PC.','La modification a coupé les automatismes, comme sur le PC.')}</span><button class="chip press" data-do="session" data-w>${T('Turn on','Réactiver')}</button></div>`);
  $('auNew').hidden=!ready;
  if(!ready){
    for(const id of ['layers','auHead','auAdd'])put($(id),'');
    put($('rules'),auto?html`<div class="ro">${T('The rules on the PC are unreadable. Check them there.','Les règles du PC sont illisibles. Vérifie-les sur le PC.')}</div>`:html`<p class="empty">${T('Reading…','Lecture en cours…')}</p>`);
    return;
  }
  const now=shown(), mine=now===auto.layer, book=auto.layers[now], run=mine&&auto.running;
  put($('layers'),auto.layers.map((b,i)=>html`<button class="chip" data-do="layer" data-v="${i}">${i===auto.layer&&html`<i class="live"></i>`}${b.name} · ${b.rules.length}</button>`));
  for(const el of $('layers').children){mark(el,'aria-pressed',+el.dataset.v===now);el.querySelector('.live')?.classList.toggle('no',!active);}
  put($('auHead'),mine?html`<div class="lay"><span class="small">${T('Current layer','Couche en cours')}</span><button class="chip press" data-do="layerMenu" data-w>${T('Manage','Gérer')}</button></div>`:
    html`<div class="ro cut"><span>${T('Spare layer: its rules do not play.','Couche en réserve : ses règles ne jouent pas.')}</span><button class="chip press" data-do="layerUse" data-v="${now}" data-w>${T('Use it','L’utiliser')}</button></div>`);
  put($('rules'),book.rules.map(r=>html`<div class="rule${mine?'':' idle'}" data-rule="${r.id}"><div class="h"><span><b>${title(r)}</b><small>${[r.name&&whenText(r),r.repeat>1&&T(`${r.repeat} passes`,`${r.repeat} passages`)].filter(Boolean).join(' · ')}</small></span>${mine&&html`<button class="sw" role="switch" data-do="ruleOn" data-v="${r.id}" data-w aria-label="${T('Rule','Règle')} ${title(r)}"></button>`}</div>
      <ol class="steps">${r.steps.slice(0,4).map((s,i)=>html`<li><i>${i+1}</i><span><span class="${gone(s.action)?'bad':''}">${doText(s.action)}</span>${notes(s)&&html`<small>${notes(s)}</small>`}</span></li>`)}${r.steps.length>4&&html`<li><i>…</i><span>${T(`${r.steps.length-4} more`,`et ${many(r.steps.length-4,'','autre')}`)}</span></li>`}</ol>
      ${mine&&html`<div class="run"><i></i></div><div class="bt"><button class="press" data-do="test" data-v="${r.id}" data-w="${active&&r.enabled?'':'off'}">${T('Test','Tester')}</button><button class="press" data-do="halt" data-w="${active?'':'off'}">${T('Stop','Arrêter')}</button><button class="press" data-do="rule" data-v="${r.id}" data-w>${T('Edit','Modifier')}</button></div>`}</div>`));
  book.rules.forEach((r,k)=>{
    const el=$('rules').children[k], playing=run&&run.rule===r.id, sw=el.querySelector('.sw'), bar=el.querySelector('.run i');
    if(sw)mark(sw,'aria-checked',val('rule'+r.id,r.enabled));
    if(bar)bar.style.width=playing?`${Math.max(6,run.step/run.steps*100)}%`:'0%';
    el.querySelectorAll('.steps li').forEach((li,i)=>li.classList.toggle('now',!!playing&&i===Math.min(run.step,4)));
  });
  put($('auAdd'),mine&&(book.rules.length?html`<button class="btn sec2 press wide gap" data-do="ruleNew" data-w>${icon('add')}${T('New rule','Nouvelle règle')}</button>`:
    html`<div class="void">${icon('clock')}<b>${T('No rule in this layer','Aucune règle dans cette couche')}</b><p>${T('Start from a template: you can change everything before saving.','Pars d’un modèle : tu pourras tout changer avant d’enregistrer.')}</p></div><div class="list">${MODELS().map(([shape,name,text],k)=>html`<button class="li" data-do="ruleFrom" data-v="${k}" data-w><span class="ic">${icon(shape)}</span><span>${name}<small>${text}</small></span>${icon('go','chev')}</button>`)}<button class="li" data-do="ruleFrom" data-w><span class="ic">${icon('add')}</span><span>${T('Empty rule','Règle vide')}</span>${icon('go','chev')}</button></div>`));
}
const menuThen=options=>{menu=options;swap('menu');};
export function menuSheet(){
  say($('t-menu'),menu.title);say($('u-menu'),menu.sub||'');
  put($('b-menu'),html`<div class="list">${menu.rows.map((r,i)=>html`<button class="li${r.red?' red':''}" data-do="pick" data-v="${i}" ${r.off&&'disabled'}><span class="ic">${icon(r.icon)}</span><span>${r.name}${r.text&&html`<small>${r.text}</small>`}</span>${r.on&&icon('check','ok')}</button>`)}</div>`);
}

// ---------- Éditeur d’une règle ----------
const KEYS=[...'123456789',...Array.from({length:11},(_,i)=>'F'+(i+1))];
const app=()=>html`<div class="bare">${field('rgApp',T('App','Appli'),255,html`placeholder="${sample()}" autocapitalize="none"`)}<p class="note">${T('The exact name of the program, with .exe. To see it, tap the app in System, “All applications”.','Le nom exact du programme, avec .exe. Pour le voir, touche l’appli dans Système, « Toutes les applications ».')}</p></div>`;
const time=()=>html`<div><label class="l" for="rgSec">${T('Duration in seconds','Durée en secondes')}</label><input class="num" id="rgSec" inputmode="numeric" pattern="[0-9]*" maxlength="7"></div><div class="col"><div class="pals">${[60,300,600,1800,3600].map(s=>html`<button class="chip" data-do="setValue" data-v="${s}">${longer(s)}</button>`)}</div></div>`;
const VALUE={Foreground:app,Start:app,Exit:app,Idle:time,Resume:time,
  Clock:()=>html`<div><label class="l" for="rgTime">${T('Every day at','Tous les jours à')}</label><input type="time" class="num time" id="rgTime"></div>`,
  Shortcut:()=>html`<div class="col"><span class="l">Ctrl + Alt +</span><div class="keys">${KEYS.map(k=>html`<button class="chip" data-do="setValue" data-v="${k}">${k}</button>`)}</div></div>`,
  Power:()=>html`<div><span class="l">${T('When the PC switches to','Quand le PC passe sur')}</span><div class="sws"><button class="chip" data-do="setValue" data-v="AC">${T('Mains','Secteur')}</button><button class="chip" data-do="setValue" data-v="DC">${T('Battery','Batterie')}</button></div></div>`,
  BatteryBelow:()=>html`<div><span class="l">${T('Below','Sous')}<b id="rgBatV"></b></span><div class="mini">${range('rgBat',T('Battery threshold','Seuil de batterie'),1,100)}</div></div>`};
const fill=(id,v)=>{const el=$(id);if(el&&document.activeElement!==el&&el.value!==String(v))el.value=v;};
const touched=()=>draft.start!==JSON.stringify(draft.rule);
const step0=()=>draft?.rule.steps[at];
function openRule(rule,id=null){
  const kept=core(rule);
  draft={layer:auto.layer,id,was:id===null?here().was:rule.was,count:here().rules.length,start:JSON.stringify(kept),rule:kept,err:''};
}
export function ruleEditor(){
  if(!draft)return;
  const r=draft.rule, [,shape,name,text]=WHEN().find(w=>w[0]===r.trigger), n=r.steps.length;
  screen('regle').classList.toggle('busy',sending);
  say($('rgTtl'),draft.id===null?T('New rule','Nouvelle règle'):T('Edit rule','Modifier la règle'));
  $('rgSave').disabled=sending||draft.id!==null&&!touched();
  $('rgErr').hidden=!draft.err;say($('rgErr'),draft.err);
  $('rgName').placeholder=whenText(r);
  fill('rgName',r.name);say($('rgNameN'),`${r.name.length}/32`);
  put($('rgWhen'),html`<button class="li" data-do="when"><span class="ic">${icon(shape)}</span><span>${name}<small>${text}</small></span>${icon('go','chev')}</button>`);
  if(put($('rgValue'),VALUE[r.trigger]()))pulse($('rgValue'),[{opacity:0,transform:'translateY(-8px)'},{opacity:1,transform:'none'}]);
  for(const id of ['rgApp','rgSec','rgTime'])fill(id,r.value);
  if($('rgBat')){setRange('rgBat',+r.value);say($('rgBatV'),pct(r.value));}
  for(const el of $('rgValue').querySelectorAll('[data-do=setValue]'))mark(el,'aria-pressed',el.dataset.v===r.value);
  say($('rgCount'),T(`${n} of 32`,`${n} sur 32`));
  put($('rgSteps'),r.steps.map((s,i)=>html`<li class="stp1"><button class="go" data-do="step" data-v="${i}"><i>${i+1}</i><span><b class="${gone(s.action)?'bad':''}">${doText(s.action)}</b><small>${notes(s)||T('right away','tout de suite')}</small></span></button><span class="grip" data-grip aria-hidden="true">${icon('grip')}</span></li>`));
  $('rgAdd').disabled=n>=32;
  say($('rgRep'),r.repeat);$('rgLess').disabled=r.repeat<2;$('rgMore').disabled=r.repeat>15;
  const pause=Math.round(r.steps.reduce((t,s)=>t+s.delay_ms,0)*r.repeat/1000);
  say($('rgNote'),`${many(n*r.repeat,'step','étape')} ${T('in total','au total')}${pause?T(`, with ${longer(pause)} of waiting`,`, avec ${longer(pause)} d’attente`):''}. ${T('Saving turns automations off: one tap turns them on again.','Enregistrer coupe les automatismes : tu les réactives d’un geste.')}`);
  put($('rgEnd'),draft.id!==null&&html`<div class="list gap"><button class="li" data-do="ruleCopy"><span class="ic">${icon('copy')}</span><span>${T('Duplicate this rule','Dupliquer cette règle')}<small>${T('The copy opens here, to change before saving','La copie s’ouvre ici, à changer avant d’enregistrer')}</small></span></button><button class="li red" data-do="ruleDrop"><span class="ic">${icon('trash')}</span><span>${T('Delete the rule','Supprimer la règle')}</span></button></div>`);
}
/** Toute retouche passe ici : l’erreur affichée se met à jour en même temps. */
function touch(){
  if(draft.err)draft.err=fault(draft.rule,auto.layers[draft.layer]||here(),draft.id);
  render();
}
/** Un brouillon ne se perd jamais sans prévenir. */
export function leaving(next){
  if(sending&&current()==='regle')return;
  if(current()!=='regle'||!draft||!touched()){next();return;}
  confirmThen({title:T('Discard your changes?','Abandonner tes changements ?'),text:T('Nothing was sent: the rule stays as it is on the PC.','Rien n’a été envoyé : la règle reste comme sur le PC.'),no:T('Keep editing','Continuer'),yes:T('Discard','Abandonner'),body:'',run(){draft=undefined;next();}});
}
/** Après une coupure ou un changement de langue, la règle en cours de retouche se rouvre. */
export const reopen=()=>{if(draft&&touched()){push('automatismes');push('regle');}};
// Les règles ont changé sur le PC pendant la retouche. Rien n’a été écrasé : le brouillon retrouve sa règle, ou s’ajoute comme nouvelle.
function conflict(){
  const book=auto.layers[draft.layer], same=book?.rules.find(r=>r.was===draft.was), now=book?.rules.length===draft.count&&book.rules.find(r=>r.id===draft.id);
  if(draft.id!==null&&same)draft.id=same.id;
  else if(draft.id!==null&&now){
    Object.assign(draft,{was:now.was,start:JSON.stringify(core(now))});
    confirmThen({title:T('This rule changed on the PC','Cette règle a changé sur le PC'),text:T(`Version on the PC: ${[title(now),...now.steps.map(s=>doText(s.action))].join(', ')}. Nothing was overwritten.`,`Version du PC : ${[title(now),...now.steps.map(s=>doText(s.action))].join(', ')}. Rien n’a été écrasé.`),
      no:T('Keep mine','Garder la mienne'),yes:T('Take the PC’s','Celle du PC'),soft:true,body:'',other(){toast(T('Your changes are here. Tap Save.','Tes changements sont là. Touche Enregistrer.'));},run(){draft.rule=core(now);render();}});
  }else{
    if(draft.id!==null)toast(T('This rule is no longer on the PC. Save to add it again.','Cette règle n’est plus sur le PC. Enregistre pour l’ajouter de nouveau.'),'bad');
    if(!book)draft.layer=auto.layer;
    Object.assign(draft,{id:null,was:auto.layers[draft.layer].was});
  }
  render();
}

// ---------- Une étape ----------
const KINDS=()=>[['scene',T('Effect','Scène')],['profil',T('Profile','Profil')],['lum',T('Brightness','Luminosité')],['liste',T('Playback','Lecture')],['media',T('Media','Média')]];
const kindOf=a=>({Scene:'scene',Next:'scene',Previous:'scene',Saved:'profil',Level:'lum',Media:'media'})[tag(a)]||'liste';
const chip=(a,name)=>html`<button class="chip" data-do="stAct" data-v="${JSON.stringify(a)}">${name}</button>`;
const tile=(a,key,name)=>html`<button class="prof press" data-do="stAct" data-v="${JSON.stringify(a)}"><canvas data-i="${key}" aria-hidden="true"></canvas><span>${name}</span></button>`;
const choose=(id,name,list)=>html`<select class="pick" id="${id}" aria-label="${name}">${list.map(([v,text])=>html`<option value="${v}">${text}</option>`)}</select>`;
const number=(id,name)=>html`<input class="num" id="${id}" inputmode="numeric" pattern="[0-9]*" maxlength="3" aria-label="${name}">`;
const most=k=>k==='Pass'?16:/^(Counter|Brightness)(Below|AtLeast)$/.test(k)?100:0;
const PICK={
  scene:()=>html`<div class="chips flat">${chip('Next',T('Next','Suivante'))}${chip('Previous',T('Previous','Précédente'))}</div><label class="srch">${icon('find')}<input id="stFind" type="search" maxlength="64" placeholder="${T('Search effects','Chercher une scène')}" aria-label="${T('Search effects','Chercher une scène')}" autocomplete="off" autocorrect="off" spellcheck="false"></label><div class="hs in" id="stList"></div>`,
  profil:()=>html`<div class="hs in">${usable().map(p=>tile({Saved:p.slot},'s'+p.slot,p.name))}</div>`,
  lum:()=>html`<div class="fld"><div><span class="l">${T('Set to','Régler à')}<b id="stLevelV"></b></span><div class="mini">${range('stLevel',T('Brightness','Luminosité'))}</div></div></div>`,
  liste:()=>html`<div class="chips flat">${chip('TogglePlaylist',T('Toggle auto play','Alterner la lecture des profils'))}${chip('Pause',T('Pause','Mettre en pause'))}</div><p class="note">${T('The pause goes in the last step, with a single pass.','La pause se place en dernière étape, avec un seul passage.')}</p>`,
  media:()=>html`<div class="chips flat wrap">${MEDIA().map((name,k)=>chip({Media:k},name))}</div><p class="note">${T('A media key plays alone, from a shortcut: no other step, no wait, no condition.','Une touche média se joue seule, avec un raccourci : ni autre étape, ni attente, ni condition.')}</p>`,
};
export function stepSheet(){
  const s=step0();
  if(!s){closeSheet();return;}
  const kind=kindOf(s.action), n=draft.rule.steps.length, body=$('b-etape'), k1=tag(s.condition), more=second(s), k2=more&&tag(more);
  say($('t-etape'),T(`Step ${at+1}`,`Étape ${at+1}`));
  say($('u-etape'),notes(s)||T('right away','tout de suite'));
  put(body,html`<div class="big1" id="stSay"></div><div class="chips flat five">${KINDS().map(([v,name])=>html`<button class="chip" data-do="stKind" data-v="${v}">${name}</button>`)}</div><div id="stPick"></div>
    <div class="fld gap"><div><span class="l">${T('Wait before','Attendre avant')}<b id="stDelayV"></b></span><div class="mini">${range('stDelay',T('Wait before the step','Attente avant l’étape'),0,120)}</div></div></div>
    <button class="deep" data-do="deep" aria-expanded="${deep}">${T('Condition and counter','Condition et compteur')}${icon('go','chev')}</button>
    ${deep&&html`<div class="fld"><div class="col"><span class="l">${T('Play this step','Jouer cette étape')}</span><span class="cond">${choose('stIf',T('Condition','Condition'),COND())}${most(k1)>0&&number('stIfN',T('Value','Valeur'))}</span>
      <span class="cond">${choose('stJoin',T('Link with a second condition','Lien avec une seconde condition'),[['',T('No other condition','Sans autre condition')],['And',T('And if','Et si')],['Or',T('Or if','Ou si')]])}${more&&html`${choose('stIf2',T('Second condition','Seconde condition'),COND())}${most(k2)>0&&number('stIf2N',T('Second value','Seconde valeur'))}`}</span></div>
      <div class="col"><span class="l">${T('Counter','Compteur')}</span><span class="cond">${choose('stVar',T('Counter letter','Lettre du compteur'),[...'ABCD'].map(x=>[x,x]))}${choose('stCount',T('Change','Changement'),[['',T('No change','Ne change pas')],['Increment','+ 1'],['Decrement','− 1'],['Set',T('Set to…','Mettre à…')],['Brightness',T('= brightness','= luminosité')]])}${s.counter&&tag(s.counter)==='Set'&&number('stCountN',T('Counter value','Valeur du compteur'))}</span></div></div><p class="note">${T('Counters are shared by the rules of the session, from 0 to 100. Turning automations off resets them.','Les compteurs sont communs aux règles de la session, de 0 à 100. Couper les automatismes les remet à zéro.')}</p>`}
    <div class="acts three gap"><button class="btn sec2 press" data-do="stMove" data-v="-1" ${at<1&&'disabled'}>${T('Move up','Monter')}</button><button class="btn sec2 press" data-do="stMove" data-v="1" ${at>n-2&&'disabled'}>${T('Move down','Descendre')}</button><button class="btn dng press" data-do="stDrop" ${n<2&&'disabled'}>${T('Remove','Retirer')}</button></div>
    <button class="btn pri press wide" data-do="unsheet">${T('Done','Terminé')}</button>`);
  say($('stSay'),doText(s.action));$('stSay').classList.toggle('bad',gone(s.action));
  for(const el of body.querySelectorAll('[data-do=stKind]'))mark(el,'aria-pressed',el.dataset.v===kind);
  if(put($('stPick'),PICK[kind]())){pulse($('stPick'),[{opacity:0,transform:'translateY(8px)'},{opacity:1,transform:'none'}],320);wake();}
  if(kind==='scene'){
    // Trente vignettes au plus, la scène choisie et les favoris d’abord : la recherche atteint toutes les autres.
    const q=plain(find.trim()), all=(cat?.effects||[]).filter(e=>e.p!==3&&plain(e.n).includes(q)).sort((a,b)=>(b.i===first)-(a.i===first)||b.f-a.f), list=all.slice(0,30);
    fill('stFind',find);
    if(put($('stList'),list.length?list.map(e=>tile({Scene:e.i},'i'+e.i,e.n)):html`<p class="empty">${T('No matching effect.','Aucune scène trouvée.')}</p>`))wake();
    thumbs('i',list.map(e=>e.i));
  }else if(kind==='profil')thumbs('s',usable().map(p=>p.slot));
  else if(kind==='lum'){setRange('stLevel',num(s.action));say($('stLevelV'),pct(num(s.action)));}
  for(const el of $('stPick').querySelectorAll('[data-do=stAct]'))mark(el,'aria-pressed',el.dataset.v===JSON.stringify(s.action));
  setRange('stDelay',s.delay_ms/500,seconds(s.delay_ms));say($('stDelayV'),seconds(s.delay_ms));
  if(!deep)return;
  fill('stIf',k1);fill('stIfN',num(s.condition));fill('stJoin',s.join?tag(s.join):'');
  if(more){fill('stIf2',k2);fill('stIf2N',num(more));}
  fill('stVar',s.variable);fill('stCount',s.counter?tag(s.counter):'');fill('stCountN',s.counter?num(s.counter):0);
}

// ---------- Champs du brouillon ----------
const cond=k=>most(k)?{[k]:k.startsWith('Brightness')?50:1}:k;
const digits=el=>+(el.value=el.value.replace(/\D/g,''));
const limited=(el,c)=>({[tag(c)]:Math.max(1,Math.min(most(tag(c)),digits(el)))});
const FIELD={
  rgName(el){draft.rule.name=el.value;},rgApp(el){draft.rule.value=el.value.trim();},rgTime(el){draft.rule.value=el.value;},rgBat(el){draft.rule.value=el.value;},
  rgSec(el){const n=digits(el);draft.rule.value=n?String(n):'';},
  stLevel(el,s){s.action={Level:+el.value};},stDelay(el,s){s.delay_ms=el.value*500;},
  stIf(el,s){s.condition=cond(el.value);},stIfN(el,s){s.condition=limited(el,s.condition);},
  stJoin(el,s){s.join=el.value?{[el.value]:second(s)||'PlaylistOn'}:null;},
  stIf2(el,s){s.join={[tag(s.join)]:cond(el.value)};},stIf2N(el,s){s.join={[tag(s.join)]:limited(el,second(s))};},
  stVar(el,s){s.variable=el.value;},stCount(el,s){s.counter=el.value==='Set'?{Set:0}:el.value||null;},stCountN(el,s){s.counter={Set:Math.min(100,digits(el))};},
};
export function typed(el){
  if(el.id==='stFind'){find=el.value;render();}
  else if(draft&&FIELD[el.id]){FIELD[el.id](el,step0());touch();}
}
/** Après la saisie, le champ reprend la valeur retenue. */
export const settled=el=>{if(FIELD[el.id])setTimeout(render);};
/** Glisser une étape change l’ordre. Le doigt porte la carte, les autres s’écartent. */
export function grab(event){
  const grip=event.target.closest?.('[data-grip]');
  if(!grip||!draft||!event.isPrimary)return;
  event.preventDefault();
  const li=grip.closest('li'), all=[...li.parentElement.children], from=all.indexOf(li), box=screen('regle'), y0=event.clientY, s0=box.scrollTop, size=li.offsetHeight+8;
  let to=from, dy=0;
  grip.setPointerCapture(event.pointerId);
  li.classList.add('drag');
  const move=e=>{
    const r=box.getBoundingClientRect();
    if(e.clientY>r.bottom-70)box.scrollTop+=9;else if(e.clientY<r.top+90)box.scrollTop-=9;
    dy=Math.max(-from*size-14,Math.min((all.length-1-from)*size+14,e.clientY-y0+box.scrollTop-s0));
    to=Math.max(0,Math.min(all.length-1,Math.round(from+dy/size)));
    li.style.transform=`translateY(${dy}px) scale(1.02)`;
    all.forEach((el,i)=>{if(el!==li)el.style.transform=`translateY(${i>from&&i<=to?-size:i<from&&i>=to?size:0}px)`;});
  };
  const end=e=>{
    grip.removeEventListener('pointermove',move);
    for(const name of ['pointerup','pointercancel'])grip.removeEventListener(name,end);
    for(const el of all){el.style.transform='';el.classList.remove('drag');}
    if(e.type==='pointercancel'||to===from||!draft)return;
    const list=draft.rule.steps;
    list.splice(to,0,...list.splice(from,1));
    touch();
    pulse($('rgSteps').children[to],[{transform:`translateY(${dy-(to-from)*size}px) scale(1.02)`},{transform:'none'}],320);
  };
  grip.addEventListener('pointermove',move);
  for(const name of ['pointerup','pointercancel'])grip.addEventListener(name,end);
}

// ---------- Gestes ----------
export const RULE_DO={
  session(){const on=!val('session',S.rules.active);cut=false;ask(on?T('automations on','automatismes activés'):T('automations off','automatismes coupés'),act({kind:'session',on},{key:'session'}),{key:'session',value:on}).then(tick);},
  test(v){ask(T(`test of ${title(ruleOf(v))}`,`test de ${title(ruleOf(v))}`),act({kind:'test',rule:+v}),{done:T('The PC plays the steps','Le PC joue les étapes')}).then(tick);},
  halt(){ask(T('stop the steps','arrêt des étapes'),act({kind:'halt'}),{done:T('Pending steps cancelled','Étapes en attente annulées')}).then(tick);},
  pick(v){const row=menu.rows[v];closeSheet();row.run();},
  layer(v){
    if(+v===shown())return;
    const side=+v>shown()?26:-26;
    seen=+v;render();
    for(const id of ['auHead','rules','auAdd'])pulse($(id),[{opacity:0,transform:`translateX(${side}px)`},{opacity:1,transform:'none'}],380);
  },
  layerUse(v){const {name}=auto.layers[v];change(T(`layer ${name}`,`couche ${name}`),{kind:'use'},{layer:+v,done:T(`“${name}” in use`,`« ${name} » en cours`)}).then(r=>{if(r){seen=-1;render();}});},
  layerNew(){
    model='';
    nameThen({title:T('New layer','Nouvelle couche'),sub:T('A group of rules. Only one layer is used at a time.','Un groupe de règles. Une seule couche sert à la fois.'),hint:`${T('Layer','Couche')} ${auto.layers.length+1}`,yes:T('Create','Créer'),
      more:()=>html`<h4 class="sh4">${T('Start from','Partir de')}</h4><div class="list">${LAYERS().map(([v,name,text])=>html`<button class="li two rad" data-do="model" data-v="${v}" aria-pressed="${!v}"><span>${name}<small>${text}</small></span>${icon('check','ok')}</button>`)}</div><p class="note">${T('The rules of a template arrive switched off. The new layer becomes the current one.','Les règles d’un modèle arrivent coupées. La nouvelle couche devient la couche en cours.')}</p>`,
      run:name=>change(T('new layer','nouvelle couche'),{kind:'create',name,preset:model===''?null:+model},{done:T('Layer created','Couche créée')}).then(r=>{if(r){seen=-1;render();}})});
  },
  // Le choix se marque sur place : refaire la feuille effacerait le nom déjà saisi.
  model(v){model=v;for(const el of $('b-nom').querySelectorAll('[data-do=model]'))mark(el,'aria-pressed',el.dataset.v===v);},
  layerMenu(){
    const layer=auto.layer, {name,rules,was}=here(), n=rules.length, last=auto.layers.length<2;
    menuThen({title:name,sub:many(n,'rule','règle'),rows:[
      {icon:'edit',name:T('Rename','Renommer'),run:()=>nameThen({title:T('Rename the layer','Renommer la couche'),value:name,yes:T('Rename','Renommer'),run:text=>text!==name&&change(T('new name','nouveau nom'),{kind:'rename',name:text},{layer,was,done:T(`Layer renamed “${text}”`,`Couche renommée « ${text} »`)})})},
      {icon:'trash',name:T('Delete the layer','Supprimer la couche'),text:last&&T('Keep at least one layer','Garde au moins une couche'),red:true,off:last,run:()=>confirmThen({title:T(`Delete “${name}”?`,`Supprimer « ${name} » ?`),yes:T('Delete','Supprimer'),body:'',
        text:T(`The layer and its rules (${n}) leave the PC. This cannot be undone.`,`${n>1?`La couche et ses ${n} règles disparaissent`:n?'La couche et sa règle disparaissent':'La couche disparaît'} du PC. Cette action ne s’annule pas.`),run:()=>change(T('delete the layer','suppression de la couche'),{kind:'drop'},{layer,was,done:T('Layer deleted','Couche supprimée')})})}]});
  },
  ruleOn(v){const rule=ruleOf(v), on=!val('rule'+v,rule.enabled);change(on?T(`${title(rule)} on`,`${title(rule)} activée`):T(`${title(rule)} off`,`${title(rule)} coupée`),{kind:'enable',on},{rule,key:'rule'+v,value:on});},
  rule(v){openRule(ruleOf(v),+v);push('regle');},
  ruleNew(){menuThen({title:T('New rule','Nouvelle règle'),sub:T('You can change everything before saving','Tu pourras tout changer avant d’enregistrer'),rows:[{icon:'add',name:T('Empty rule','Règle vide'),run:()=>RULE_DO.ruleFrom()},...MODELS().map(([shape,name,text],k)=>({icon:shape,name,text,run:()=>RULE_DO.ruleFrom(k)}))]});},
  ruleFrom(v){openRule(MODELS()[v]?.[3]()||base('Clock','20:00',{Level:50}));push('regle');},
  when(){menuThen({title:T('When should this rule play?','Quand jouer cette règle ?'),rows:WHEN().map(([k,shape,name,text,value])=>({icon:shape,name,text,on:draft.rule.trigger===k,run(){
    const r=draft.rule;
    // Le nom d’une appli ou une durée reste valable d’un déclencheur à l’autre.
    if(r.trigger!==k&&![APPS,TIMES].some(kin=>kin.includes(k)&&kin.includes(r.trigger)))r.value=value;
    r.trigger=k;touch();
  }}))});},
  setValue(v){draft.rule.value=v;touch();},
  passes(v){draft.rule.repeat+=+v;touch();},
  step(v){at=+v;find='';const s=step0();first=tag(s.action)==='Scene'?num(s.action):-1;deep=s.condition!=='Always'||!!s.join||!!s.counter;openSheet('etape');wake();},
  stepNew(){draft.rule.steps.push(blank('Next'));touch();RULE_DO.step(draft.rule.steps.length-1);},
  stKind(v){
    const s=step0(), [p]=usable();
    if(kindOf(s.action)===v)return;
    if(v==='profil'&&!p){toast(T('Save a profile first','Enregistre d’abord un profil'),'bad');return;}
    s.action={scene:'Next',profil:{Saved:p?.slot},lum:{Level:50},liste:'TogglePlaylist',media:{Media:0}}[v];
    touch();
  },
  stAct(v){step0().action=JSON.parse(v);touch();},
  deep(){deep=!deep;render();},
  stMove(v){const list=draft.rule.steps, to=at+ +v;[list[at],list[to]]=[list[to],list[at]];at=to;touch();},
  stDrop(){draft.rule.steps.splice(at,1);closeSheet();touch();},
  ruleCopy(){
    const copy=()=>{
      const rule=core(draft.rule);
      if(rule.name)rule.name=fresh(rule.name,here().rules.map(r=>r.name));
      openRule(rule);render();
      screen('regle').scrollTo({top:0});
      pulse(screen('regle'),[{transform:'translateX(40px)',opacity:.3},{transform:'none',opacity:1}]);
      toast(T('Copy ready: change the trigger or a step','Copie prête : change le déclencheur ou une étape'));
    };
    if(!touched()){copy();return;}
    confirmThen({title:T('Duplicate with your changes?','Dupliquer avec tes changements ?'),text:T('The original rule stays as it is on the PC. Your changes go into the copy.','La règle d’origine reste comme sur le PC. Tes changements vont dans la copie.'),no:T('Keep editing','Continuer'),yes:T('Duplicate','Dupliquer'),soft:true,body:'',run:copy});
  },
  ruleDrop(){
    const {layer,id,was,start}=draft, name=title(JSON.parse(start));
    confirmThen({title:T(`Delete “${name}”?`,`Supprimer « ${name} » ?`),text:T('The rule leaves the PC. This cannot be undone.','La règle disparaît du PC. Cette action ne s’annule pas.'),yes:T('Delete','Supprimer'),body:'',
      run:()=>change(T('delete the rule','suppression de la règle'),{kind:'remove'},{layer,rule:{id},was,done:T('Rule deleted','Règle supprimée')}).then(r=>{
        if(!r)conflict();
        else{draft=undefined;if(current()==='regle')pop();}
      })});
  },
  async ruleSave(){
    document.activeElement?.blur();
    const r=draft.rule;
    r.name=r.name.replace(/[\p{Cc}\u202a-\u202e\u2066-\u2069]/gu,'').trim();
    draft.err=fault(r,auto.layers[draft.layer]||here(),draft.id);
    render();
    if(draft.err){
      screen('regle').scrollTo({top:0,behavior:still.matches?'auto':'smooth'});
      pulse($('rgErr'),[{transform:'none'},{transform:'translateX(-7px)'},{transform:'translateX(6px)'},{transform:'translateX(-4px)'},{transform:'none'}],380);
      return;
    }
    const {layer,id,was}=draft;
    if(!await change(T('rule','règle'),{kind:'save',rule:pack(r)},{layer,rule:{id:id??undefined},was,done:T('Rule saved','Règle enregistrée')})){if(draft&&auto)conflict();return;}
    draft=undefined;
    if(current()!=='regle')return;
    pop();
    await wait(still.matches?0:340);
    const card=id===null?$('rules').lastElementChild:$('rules').querySelector(`[data-rule="${id}"]`);
    card?.scrollIntoView({block:'nearest'});
    pulse(card,[{boxShadow:'0 0 0 2px #88eacd'},{boxShadow:'0 0 0 2px rgba(136,234,205,0)'}],1400);
  },
};
