// Profils enregistrés : la liste, la fiche d’un profil et la lecture automatique. Porte aussi les feuilles « nom » et « confirmer ».
// app.mjs et ce fichier s’importent l’un l’autre : ici, rien ne s’exécute avant le premier affichage.
import {$,T,html,icon,many,mark,pct,put,say,still} from './app-kit.mjs';
import {act} from './app-link.mjs';
import {field,range} from './app-frame.mjs';
import {EX,OUT,S,ask,closeSheet,loop,openSheet,profile,profs,readProfiles,setRange,thumbs,ui,val,wake} from './app.mjs';

const EVERY=[5,10,15,20,30,45,60,90,120,180,300,600,900,1800,3600];
export const longer=s=>s<60?`${+s} s`:s%3600===0?`${s/3600} h`:s%60===0&&s<3600?`${s/60} min`:s<3600?`${Math.floor(s/60)} min ${s%60} s`:`${Math.floor(s/3600)} h ${Math.floor(s%3600/60)} min`;
const EXAMPLES=()=>[T('Cinema','Cinéma'),T('Reading','Lecture'),T('Evening','Soirée')];
const shown=()=>profs?.find(p=>p.slot===ui.prof);
const same=p=>S.look.saved.includes(p.slot);
const now=()=>`${S.scene} · ${pct(S.brightness)}`;
export const swap=name=>{closeSheet();openSheet(name);};

export function profiles(){
  put($('pfNew'),html`<button class="scene1 press" data-do="pfNew" data-w><canvas data-i="n" aria-hidden="true"></canvas><span><small>${T('Current look','Ambiance en cours')}</small><b>${S.scene}</b><small>${pct(S.brightness)}</small></span><em>${icon('add')}${T('Save','Enregistrer')}</em></button>`);
  if(!profs)return;
  const tag=(on,shape,name)=>on&&html`<i role="img" aria-label="${name}">${icon(shape)}</i>`;
  if(put($('profGrid'),profs.map(p=>html`<div class="pf" data-slot="${p.slot}">${profile(p,'fx')}<span class="tags">${tag(p.start,'power',T('At startup','Au démarrage'))}${tag(p.loop,'loop',T('In auto play','Dans la lecture automatique'))}</span><button class="dots press" data-do="pf" data-v="${p.slot}" data-w aria-label="${T(`Edit profile ${p.name}`,`Modifier le profil ${p.name}`)}">${icon('plus')}</button></div>`)))wake();
  profs.forEach((p,k)=>$('profGrid').children[k].firstElementChild.classList.toggle('cur',same(p)));
  thumbs('s',profs.map(p=>p.slot));
  put($('pfEmpty'),profs.length?'':html`<div class="void">${icon('studio')}<b>${T('No profile yet','Aucun profil pour l’instant')}</b><p>${T('Save the current look, or start from an example: it applies right away, and you save it if you like it.','Enregistre l’ambiance en cours, ou pars d’un exemple : il s’applique tout de suite, et tu l’enregistres s’il te plaît.')}</p></div><div class="acts three">${EXAMPLES().map((name,k)=>html`<button class="btn sec2 press" data-do="example" data-v="${k}" data-w>${name}</button>`)}</div>`);
  const list=profs.filter(p=>p.loop), on=val('loop',loop.on), text=T('Interval','Intervalle');
  put($('pfLoop'),profs.length>0&&html`<div class="sec"><h3>${T('Auto play','Lecture automatique')}</h3></div><div class="sync"><div class="st"><div class="${on?'bd':'bd z'}">${icon('loop')}</div><div><b>${on?T('Playing','En marche'):T('Stopped','Arrêtée')}</b><small>${list.length?`${many(list.length,'profile','profil')} · ${list.map(p=>p.name).join(', ')}`:T('No profile included','Aucun profil inclus')}</small></div></div>
    <div class="bt"><button class="btn sec2 press" data-do="loopOn" data-w="${list.length||on?'':'off'}">${on?T('Stop playing','Arrêter la lecture'):T('Play the profiles','Lire les profils')}</button></div>
    <div class="all"><span>${T('Every','Toutes les')} <b id="lpV"></b></span><div class="mini">${range('lpEvery',text,0,EVERY.length-1)}</div></div>
    <div class="all"><span id="lpL">${T('Random order','Ordre aléatoire')}</span><button class="sw" id="lpMix" role="switch" data-do="loopMix" data-w aria-labelledby="lpL"></button></div></div>`);
  if(!profs.length)return;
  // Le PC accepte toute durée de 5 s à 1 h : la sienne s’affiche telle quelle tant que le curseur n’a pas bougé.
  const near=EVERY.findIndex(s=>s>=loop.every), at=val('lpEvery',near), every=longer(at===near?loop.every:EVERY[at]);
  setRange('lpEvery',at,every);say($('lpV'),every);
  mark($('lpMix'),'aria-checked',val('lpMix',loop.shuffle));
}
export const every={key:()=>'lpEvery',text:v=>longer(EVERY[v]),name:()=>T('interval','intervalle'),
  send:v=>act({kind:'library',edit:{kind:'every',seconds:EVERY[v]}},{key:'lpEvery'}).then(r=>{if(r&&!r.refused)loop.every=EVERY[v];return r;})};

export function profileSheet(){
  const p=shown();
  if(!p){closeSheet();return;}
  const line=(id,name,text)=>html`<div class="li two"><span id="${id}L">${name}<small>${p.manual?T('The PC sound stays manual','Le son du PC reste manuel'):text}</small></span><button class="sw" id="${id}" role="switch" data-do="${id}" data-w="${p.manual?'off':''}" aria-labelledby="${id}L"></button></div>`;
  say($('t-profil'),p.name);say($('u-profil'),`${p.scene} · ${pct(p.level)}`);
  if(put($('b-profil'),html`<canvas class="pv" data-i="s${p.slot}" aria-hidden="true"></canvas>
    <div class="acts"><button class="btn pri press" data-do="profile" data-v="${p.slot}" data-w>${icon('play')}${T('Apply','Appliquer')}</button><button class="btn sec2 press" data-do="pfCopy" data-w>${icon('copy')}${T('Duplicate','Dupliquer')}</button></div>
    <div class="list"><button class="li" data-do="pfName" data-w><span class="ic">${icon('edit')}</span><span>${T('Rename','Renommer')}</span>${icon('go','chev')}</button>
      <button class="li" data-do="pfSet" data-w="${same(p)?'off':''}"><span class="ic">${icon('sync')}</span><span>${T('Replace with the current look','Remplacer par l’ambiance en cours')}<small>${same(p)?T('Already identical','Déjà identique'):now()}</small></span>${icon('go','chev')}</button></div>
    <div class="list gap">${line('pfAuto',T('In auto play','Dans la lecture automatique'),T('Plays in turn with the others','Joué à son tour avec les autres'))}
      ${line('pfStart',T('When Prisme starts','Au démarrage de Prisme'),T('The look appears, no output turns on','L’ambiance s’affiche, sans allumer les sorties'))}</div>
    <div class="list gap"><button class="li red" data-do="pfDrop" data-w><span class="ic">${icon('trash')}</span><span>${T('Remove this profile','Retirer ce profil')}</span></button></div>`))wake();
  mark($('pfAuto'),'aria-checked',val('pfAuto',p.loop));
  mark($('pfStart'),'aria-checked',val('pfStart',p.start));
}

// ---------- Deux feuilles communes : saisir un nom, confirmer une perte ----------
let naming, asking;
export function nameThen(options){
  naming=options;
  swap('nom');
  $('nmIn').value=options.value||'';
  nameLeft();
  $('nmIn').focus({preventScroll:true});
  wake();
}
export function nameSheet(){
  say($('t-nom'),naming.title);say($('u-nom'),naming.sub||'');
  put($('b-nom'),html`<form id="nameForm">${naming.top}${field('nmIn',T('Name','Nom'))}<div class="acts"><button type="button" class="btn sec2 press" data-do="unname">${T('Cancel','Annuler')}</button><button class="btn pri press" type="submit" id="nmOk">${naming.yes}</button></div></form>${naming.more?.()}`);
  $('nmIn').placeholder=naming.hint||'';
}
export function nameLeft(){
  const text=$('nmIn').value;
  say($('nmInN'),`${text.length}/32`);
  // Avec un nom proposé, le champ peut rester vide.
  $('nmOk').disabled=!text.trim()&&!naming.hint;
}
export function named(){
  const name=$('nmIn').value.trim();
  closeSheet();
  if(name||naming.hint)naming.run(name);
}
export const confirmThen=options=>{asking=options;swap('confirme');wake();};
export function confirmSheet(){
  say($('t-confirme'),asking.title);say($('u-confirme'),asking.text);
  put($('b-confirme'),html`${asking.body}<div class="acts"><button class="btn sec2 press" data-do="unsure">${asking.no||T('Keep','Garder')}</button><button class="btn ${asking.soft?'pri':'dng full'} press" data-do="sure">${asking.yes}</button></div>`);
}

// Les profils sont relus même après un refus : ils ont pu changer sur le PC.
async function change(text,edit,{p,leave,...more}={}){
  const r=await ask(text,act({kind:'library',of:p&&{slot:p.slot,was:p.was},edit}),more);
  if(r)await leave?.();
  await readProfiles();
  return r;
}
const cardOf=p=>$('profGrid').querySelector(`[data-slot="${p?.slot}"]`);
async function add(name,p){
  const before=profs.map(x=>x.slot);
  if(!await change(name,{kind:'new',name},{p,done:T(`Profile ${name} saved`,`Profil ${name} enregistré`)}))return;
  const card=cardOf(profs.find(x=>!before.includes(x.slot)));
  if(!card)return;
  card.scrollIntoView({block:'nearest',behavior:still.matches?'auto':'smooth'});
  if(!still.matches)card.animate([{opacity:0,transform:'scale(.8) translateY(18px)'},{opacity:1,transform:'none'}],{duration:620,easing:EX});
}
export function fresh(name,taken){
  const root=name.replace(/ \d+$/,'').slice(0,28);
  let n=2;
  while(taken.includes(`${root} ${n}`))n++;
  return `${root} ${n}`;
}
// La lecture automatique s’arrête comme sur le PC quand un profil est remplacé ou retiré.
const halts=()=>loop.on&&T('Auto play will stop.','La lecture automatique s’arrêtera.');
const by=p=>p.rules.length>0&&T(`Used by: ${p.rules.join(', ')}.`,`Utilisé par : ${p.rules.join(', ')}.`);
const lines=list=>list.filter(Boolean).join(' ');
export const PROFILE_DO={
  unname(){naming.from?swap(naming.from):closeSheet();},
  unsure(){const {from,other}=asking;from?swap(from):closeSheet();other?.();},
  sure(){closeSheet();asking.run();},
  pf(v){ui.prof=+v;openSheet('profil');},
  pfNew(){nameThen({title:T('New profile','Nouveau profil'),sub:now(),value:S.scene.slice(0,32),yes:T('Save','Enregistrer'),top:html`<canvas class="pv" data-i="n" aria-hidden="true"></canvas>`,run:name=>add(name)});},
  pfCopy(){const p=shown();nameThen({title:T(`Duplicate “${p.name}”`,`Dupliquer « ${p.name} »`),sub:T('The copy is independent of the original','La copie est indépendante de l’original'),value:fresh(p.name,profs.map(x=>x.name)),yes:T('Create the copy','Créer la copie'),from:'profil',run:name=>add(name,p)});},
  pfName(){const p=shown();nameThen({title:T('Rename the profile','Renommer le profil'),sub:lines([by(p)]),value:p.name,yes:T('Rename','Renommer'),from:'profil',
    run:name=>name!==p.name&&change(T('new name','nouveau nom'),{kind:'rename',name},{p,done:T(`Profile renamed “${name}”`,`Profil renommé « ${name} »`)})});},
  pfSet(){
    const p=shown();
    confirmThen({title:T(`Replace “${p.name}”?`,`Remplacer « ${p.name} » ?`),yes:T('Replace','Remplacer'),from:'profil',
      text:lines([T('Its current content is lost: this cannot be undone.','L’ancien contenu est perdu : cette action ne s’annule pas.'),halts(),by(p),
        p.rules.length>0&&T('The new content will play there too.','Le nouveau contenu y sera joué aussi.')]),
      body:html`<div class="duo"><span><canvas data-i="s${p.slot}" aria-hidden="true"></canvas><b>${T('Before','Avant')}</b><small>${p.scene} · ${pct(p.level)}</small></span>${icon('go')}<span><canvas data-i="n" aria-hidden="true"></canvas><b>${T('After','Après')}</b><small>${now()}</small></span></div>`,
      run:()=>change(p.name,{kind:'replace'},{p,done:T(`Profile ${p.name} replaced`,`Profil ${p.name} remplacé`)})});
  },
  pfDrop(){
    const p=shown();
    confirmThen({title:T(`Remove “${p.name}”?`,`Retirer « ${p.name} » ?`),yes:T('Remove','Retirer'),from:'profil',body:'',
      text:lines([T('This cannot be undone.','Cette action ne s’annule pas.'),halts(),
        p.start&&T('Prisme will start with its original look.','Prisme démarrera avec son aperçu d’origine.'),by(p),
        p.rules.length>0&&T('That rule layer will not turn on until you choose another profile in it.','Cette couche de règles ne s’activera plus tant que tu n’y auras pas choisi un autre profil.')]),
      run:()=>change(T(`removal of ${p.name}`,`retrait de ${p.name}`),{kind:'remove'},{p,done:T(`Profile ${p.name} removed`,`Profil ${p.name} retiré`),
        leave:()=>!still.matches&&cardOf(p)?.animate([{opacity:1,transform:'none'},{opacity:0,transform:'scale(.86)'}],{duration:240,easing:OUT,fill:'forwards'}).finished})});
  },
  pfAuto(){const p=shown(), on=!val('pfAuto',p.loop);change(on?T('added to auto play','ajout à la lecture automatique'):T('removed from auto play','retrait de la lecture automatique'),{kind:'include',on},{p,key:'pfAuto',value:on});},
  pfStart(){const p=shown(), on=!val('pfStart',p.start);change(on?T(`${p.name} at startup`,`${p.name} au démarrage`):T('original look at startup','aperçu d’origine au démarrage'),{kind:'startup',on},{p,key:'pfStart',value:on});},
  example(v){const name=EXAMPLES()[v];change(name,{kind:'example',index:+v},{done:T(`“${name}” applied, not saved yet`,`« ${name} » appliqué, pas encore enregistré`)});},
  loopOn(){const on=!val('loop',loop.on);change(on?T('auto play','lecture automatique'):T('stop auto play','arrêt de la lecture'),{kind:'play',on},{key:'loop',value:on});},
  loopMix(){const on=!val('lpMix',loop.shuffle);change(on?T('random order','ordre aléatoire'):T('list order','ordre de la liste'),{kind:'shuffle',on},{key:'lpMix',value:on});},
};
