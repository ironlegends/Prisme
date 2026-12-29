// Structure des écrans de l’app : balises seulement. app.mjs les remplit et y attache les gestes.
import {T,html,icon,logo} from './app-kit.mjs';
import {screens} from './app-usage.mjs';

export const range=(id,label,min=0,max=100)=>html`<div class="rng" id="${id}R"><input type="range" id="${id}" data-w min="${min}" max="${max}" aria-label="${label}"><div class="tr"><div class="fi"></div></div><div class="th"></div></div>`;
export const field=(id,label,max=32,more='')=>html`<label class="inp"><span>${label}</span><input id="${id}" type="text" maxlength="${max}" autocomplete="off" autocorrect="off" spellcheck="false" enterkeyhint="done" ${more}><em id="${id}N"></em></label>`;
const banner=html`<div class="ro" data-ban hidden role="status"><i class="live"></i><span></span></div>`;
const backTo=text=>html`<div class="top"><button class="back" data-do="back">${icon('back')}<span>${text}</span></button></div>`;
// data-nudge : 0 pour la température, 1 pour la vitesse, dans l’ordre d’un point.
const nudger=(k,label,id)=>html`<div class="stp" role="group" aria-label="${label}"><button class="press" data-nudge="${k}" data-v="-1" aria-label="${T(`${label}: less`,`${label} : moins`)}">${icon('minus')}</button><b id="${id}"></b><button class="press" data-nudge="${k}" data-v="1" aria-label="${T(`${label}: more`,`${label} : plus`)}">${icon('add')}</button></div>`;
const row=(go,shape,title,id)=>html`<button class="li" data-do="${go==='langue'?'langue':'go'}" data-v="${go}"><span class="ic">${icon(shape)}</span><span>${title}<small id="${id}"></small></span>${icon('go','chev')}</button>`;
export const shell=()=>html`
<div class="amb" aria-hidden="true"></div>
<div class="toast" id="toast" role="status" aria-live="polite"><i></i><span></span></div>
<main class="views" id="views">
  <section class="scr" id="s-door" aria-label="${T('Connection','Connexion')}"><div class="pair door" id="door"></div></section>
  <section class="scr" id="s-studio" aria-label="Studio">
    <div class="top" data-st><h1 class="logo">${logo()}Prisme</h1><button class="pc press" data-do="go" data-v="telephones"><i class="live" id="pcDot"></i><span id="pcName"></span></button></div>
    ${banner}
    <div class="hero" id="hero" data-st><canvas class="old" id="hOld" aria-hidden="true"></canvas><canvas class="new" id="hNew" aria-hidden="true"></canvas><div class="edge" id="edge" aria-hidden="true"><i></i><i></i><i></i></div>
      <button class="fav press" id="fav" data-do="fav" data-w aria-label="${T('Favorite','Favori')}">${icon('star')}</button>
      <div class="cap"><h2 class="nm"><span id="hName"></span></h2><div class="meta"><i class="live" id="hDot"></i><span id="hMeta"></span></div></div></div>
    <div class="trans" data-st><button class="tb press" data-do="nav" data-v="previous" data-w aria-label="${T('Previous effect','Effet précédent')}">${icon('prev')}</button><button class="tb play press" id="pause" data-do="pause" data-w><svg viewBox="0 0 24 24" aria-hidden="true"><path id="pIcon"/></svg></button><button class="tb press" data-do="nav" data-v="next" data-w aria-label="${T('Next effect','Effet suivant')}">${icon('next')}</button><button class="tb shuf press" id="shuf" data-do="shuffle" data-w aria-pressed="false" aria-label="${T('Shuffle','Effet au hasard')}">${icon('shuffle')}</button></div>
    <div class="lum" data-st><div class="row"><label for="bri">${T('Global brightness','Luminosité globale')}</label><span class="roll" id="roll" aria-hidden="true"></span></div>${range('bri',T('Global brightness','Luminosité globale'))}</div>
    <div class="row2" data-st><button class="tile press" data-do="sheet" data-v="reglages">${icon('tune')}<span><b>${T('Settings','Réglages')}</b><small id="tSet"></small></span></button><button class="tile press" data-do="tab" data-v="appareils">${icon('appareils')}<span><b>${T('Devices','Appareils')}</b><small id="tDev"></small></span></button></div>
    <div class="sec" data-st><h3>${T('Saved profiles','Profils enregistrés')}</h3><button data-do="go" data-v="profils" id="profAll">${T('See all','Tout voir')}</button></div>
    <div class="hs" id="profs" data-st></div>
    <div class="sec" data-st><h3>${T('Recent','Récents')}</h3><button data-do="tab" data-v="effets">${T('Catalog','Catalogue')}</button></div>
    <div class="grid" id="recents" data-st></div>
  </section>
  <section class="scr" id="s-effets" aria-label="${T('Effects','Effets')}">
    <div class="top" data-st><h2>${T('Effects','Effets')}</h2><span class="small" id="fxCount" role="status"></span></div>${banner}
    <label class="srch" data-st>${icon('find')}<input id="q" type="search" enterkeyhint="search" maxlength="64" placeholder="${T('Search effects','Chercher un effet')}" aria-label="${T('Search effects','Chercher un effet')}" autocomplete="off" autocorrect="off" spellcheck="false"></label>
    <div class="chips" id="cats" data-st></div>
    <div class="grid" id="fxg"></div>
    <p class="empty" id="fxEmpty" hidden></p>
    <div class="pager" id="pager"><button data-do="page" data-v="-1" id="pgPrev">${T('Previous','Précédente')}</button><span id="pgTxt"></span><button data-do="page" data-v="1" id="pgNext">${T('Next','Suivante')}</button></div>
  </section>
  <section class="scr" id="s-appareils" aria-label="${T('Devices','Appareils')}">
    <div class="top" data-st><h2>${T('Devices','Appareils')}</h2><span class="small" id="dvCount"></span></div>${banner}
    <div class="sync" data-st>
      <div class="st"><div class="bd" id="syBd">${icon('sync')}</div><div><b id="syT"></b><small id="syS"></small></div></div>
      <div class="bt" id="syB"></div>
      <div class="all"><span id="allL">${T('All lighting','Tout l’éclairage')}</span><button class="sw" id="all" role="switch" data-do="all" data-w aria-labelledby="allL"></button></div>
    </div>
    <div class="sec" data-st><h3>${T('Outputs','Sorties')}</h3><button data-do="identify" data-w>${T('Identify','Identifier')}</button></div>
    <div id="devs"></div>
    <p class="note">${T('Each row shows the colors its device receives.','Les couleurs de chaque ligne suivent la partie de l’image que l’appareil reçoit.')}</p>
  </section>
  <section class="scr" id="s-systeme" aria-label="${T('System','Système')}">
    <div class="top" data-st><h2>${T('System','Système')}</h2><span class="small" id="sysAt"></span></div>${banner}
    <div class="seg" id="seg" data-st><span class="k"></span><button data-do="seg" data-v="mon">${T('Monitor','Moniteur')}</button><button data-do="seg" data-v="fan">Cooling</button></div>
    <div id="pMon"><div class="kpis" id="kpis"></div>
      <button class="li solo" data-st data-do="metric" data-v="cpu"><span class="ic">${icon('list')}</span><span>${T('All applications','Toutes les applications')}<small id="uTotal"></small></span>${icon('go','chev')}</button>
      <div class="chart" data-st><h4><span>${T('GPU temperature · 90 s','Température GPU · 90 s')}</span><b id="gpuNow"></b></h4><svg id="spark" viewBox="0 0 320 130" preserveAspectRatio="none" role="img" aria-label="${T('GPU temperature curve','Courbe de température GPU')}"></svg></div>
      <p class="note" id="sysNote"></p></div>
    <div id="pFan" hidden><div class="fst" data-st><i class="live" id="fanDot"></i><span><b>Prisme Cooling</b><small id="fanSt" role="status"></small></span></div>
      <div id="fanAll"><div class="fans" id="fans"></div><h4 class="sh4">${T('Curves and sources','Courbes et sources')}</h4><div class="grps" id="grps"></div></div>
      <p class="note">${T('From 80 °C the curve takes over again, even in manual. Calibration stays on the PC.','Dès 80 °C, la courbe reprend la main, même en manuel. L’étalonnage reste sur le PC.')}</p></div>
  </section>
  <section class="scr" id="s-plus" aria-label="${T('More','Plus')}">
    <div class="top" data-st><h2>${T('More','Plus')}</h2></div>${banner}
    <div class="list" data-st>
      ${row('automatismes','clock',T('Automations','Automatismes'),'plAuto')}
      ${row('telephones','phone',T('Trusted phones','Téléphones de confiance'),'plTel')}
      ${row('langue','globe',T('Language','Langue'),'plLang')}
      ${row('pair','code',T('Pair a phone','Appairer un téléphone'),'plPair')}
    </div>
    <p class="note" id="plNote"></p>
  </section>
  <section class="scr push" id="s-detail" aria-label="${T('Effect','Effet')}">
    ${backTo('')}
    <div class="dhero" id="dHero"><canvas id="dCv" aria-hidden="true"></canvas><button class="fav press" id="dFav" data-do="fav" data-v="detail" data-w aria-label="${T('Favorite','Favori')}">${icon('star')}</button></div>
    <h2 class="dnm rise" id="dName"></h2><div class="dsub rise" id="dSub"></div>
    <div class="acts rise"><button class="btn pri press" data-do="play" data-w>${icon('play')}${T('Play','Lire')}</button><button class="btn sec2 press" data-do="play" data-v="edit" data-w>${T('Play and adjust','Lire et régler')}</button></div>
    <div class="sec rise"><h3>${T('What you can adjust','Ce que tu peux régler')}</h3></div>
    <div class="params rise" id="dParams"></div><p class="note rise" id="dNote"></p>
  </section>
  <section class="scr push" id="s-profils" aria-label="${T('Saved profiles','Profils enregistrés')}">${backTo('Studio')}<h2 class="ttl">${T('Saved profiles','Profils enregistrés')}</h2>${banner}
    <div id="pfNew"></div><div class="grid" id="profGrid"></div><div id="pfEmpty"></div><div id="pfLoop"></div>
    <p class="note">${T('Importing or exporting a profile file stays on the PC.','Importer ou exporter un fichier de profil se fait toujours sur le PC.')}</p></section>
  <section class="scr push" id="s-automatismes" aria-label="${T('Automations','Automatismes')}">${backTo(T('More','Plus'))}<h2 class="ttl">${T('Automations','Automatismes')}</h2>${banner}
    <div class="list"><div class="li two"><span id="auL">${T('Enable for this session','Activer pour la session')}<small>${T('Turns off when Prisme restarts','Se coupe au redémarrage de Prisme')}</small></span><button class="sw" id="auSess" role="switch" data-do="session" data-w aria-labelledby="auL"></button></div></div>
    <div id="auCut"></div>
    <div class="sec tight"><h3>${T('Layers','Couches')}</h3><button data-do="layerNew" data-w id="auNew">${T('New','Nouvelle')}</button></div>
    <div class="chips flat" id="layers"></div><div id="auHead"></div><div id="rules"></div><div id="auAdd"></div>
    <p class="note">${T('Turn automations on for the session to test a rule. A test plays the steps right away and can affect outputs that are already on. Combining, importing and exporting layers stays on the PC.','Active les automatismes pour la session avant de tester une règle. Un test joue les étapes tout de suite et peut toucher les sorties déjà actives. Combiner, importer et exporter des couches se fait toujours sur le PC.')}</p></section>
  <section class="scr push" id="s-regle" aria-label="${T('Rule','Règle')}"><div class="top"><button class="back" data-do="back">${icon('back')}<span>${T('Automations','Automatismes')}</span></button><button class="btn pri sm press" id="rgSave" data-do="ruleSave">${T('Save','Enregistrer')}</button></div>
    <h2 class="ttl" id="rgTtl"></h2>${banner}<div class="er2" id="rgErr" role="alert" hidden></div>
    ${field('rgName',T('Name','Nom'))}
    <div class="sec"><h3>${T('When','Quand')}</h3></div><div class="list" id="rgWhen"></div><div class="fld gap" id="rgValue"></div>
    <div class="sec"><h3>${T('Then','Alors')}</h3><span class="small" id="rgCount"></span></div><ol class="stl" id="rgSteps"></ol>
    <button class="btn sec2 press wide gap" id="rgAdd" data-do="stepNew">${icon('add')}${T('Add a step','Ajouter une étape')}</button>
    <div class="fld gap"><div><span class="l">${T('Passes','Passages')}</span><div class="stp" role="group" aria-label="${T('Passes','Passages')}"><button class="press" id="rgLess" data-do="passes" data-v="-1" aria-label="${T('One pass less','Un passage de moins')}">${icon('minus')}</button><b id="rgRep" role="status"></b><button class="press" id="rgMore" data-do="passes" data-v="1" aria-label="${T('One more pass','Un passage de plus')}">${icon('add')}</button></div></div></div>
    <p class="note" id="rgNote"></p><div id="rgEnd"></div></section>
  <section class="scr push" id="s-courbe" aria-label="${T('Fan curve','Courbe de ventilation')}"><div class="top"><button class="back" data-do="back">${icon('back')}<span>Cooling</span></button><span class="small" id="cvNow"></span></div>
    <h2 class="ttl" id="cvTtl"></h2>${banner}<div id="cvStop"></div>
    <div class="cv" id="cv"><svg id="cvSvg" viewBox="0 0 340 286" role="img" aria-label="${T('Speed for each temperature','Vitesse selon la température')}"></svg><div class="bub" id="cvBub" aria-hidden="true"></div></div>
    <p class="note mid" id="cvSay" role="status"></p>
    <div class="fld gap" id="cvPoint"><div><button class="chip sq press" data-do="cvAt" data-v="-1" aria-label="${T('Previous point','Point précédent')}">${icon('back')}</button><span class="l mid" id="cvWho" role="status"></span><button class="chip sq press" data-do="cvAt" data-v="1" aria-label="${T('Next point','Point suivant')}">${icon('go')}</button></div>
      <div><span class="l">${T('Temperature','Température')}</span>${nudger(0,T('Temperature','Température'),'cvX')}</div><div><span class="l">${T('Speed','Vitesse')}</span>${nudger(1,T('Speed','Vitesse'),'cvY')}</div></div>
    <div class="sec"><h3>${T('What it does','Ce que ça donne')}</h3><button data-do="cvLive" id="cvLive">${T('Now','Maintenant')}</button></div>
    <div class="fld"><div><span class="l">${T('At','À')} <b id="cvT"></b></span><div class="mini long">${range('cvTemp',T('Temperature to try','Température à essayer'),20,90)}</div></div></div>
    <div class="efs" id="cvFans"></div><div class="list gap" id="cvMore"></div>
    <p class="note">${T('From 80 °C, the curve always gives 100%, even in manual. The pump and the radiator never go below 30%. Calibration stays on the PC.','Dès 80 °C, la courbe donne toujours 100 %, même en manuel. La pompe et le radiateur ne descendent jamais sous 30 %. L’étalonnage reste sur le PC.')}</p>
    <div class="cvbar" id="cvBar"><span id="cvBarT"></span><button class="btn sec2 sm press" data-do="cvReset" id="cvBack">${T('Reset','Rétablir')}</button><button class="btn pri sm press" data-do="cvApply" id="cvGo"></button></div></section>
  <section class="scr push" id="s-telephones" aria-label="${T('Trusted phones','Téléphones de confiance')}">${backTo(T('Back','Retour'))}<h2 class="ttl">Session</h2>${banner}
    <div class="sync"><div class="st"><div class="bd" id="seBd">${icon('screen')}</div><div><b id="seN"></b><small id="seS"></small></div></div></div>
    <div class="sec"><h3>${T('Approved phones','Téléphones approuvés')}</h3></div><div class="list" id="phones"></div>
    <button class="btn dng press wide gap" data-do="leave">${T('Leave this session','Quitter cette session')}</button>
    <p class="note">${T('Leaving signs this phone out. Revoking cuts off commands from the next one; a command the PC already received cannot be recalled.','Quitter déconnecte ce téléphone. Révoquer coupe les commandes au prochain envoi : une commande déjà reçue par le PC ne peut pas être rappelée.')}</p></section>
  ${screens(banner)}
  <section class="scr push" id="s-pair" aria-label="${T('Pairing','Appairage')}"><div class="top"><button class="back" data-do="unpair">${icon('back')}<span id="pBack"></span></button><span class="small" id="pStep"></span></div><div class="pair" id="pairBody"></div><p class="msg" id="pMsg" role="status"></p><div class="dots3" id="pDots" aria-hidden="true"><i></i><i></i><i></i></div><div class="stack" id="pAct"></div></section>
</main>
<nav class="tabs" id="tabs" aria-label="Sections"><div><span class="ind" id="ind" aria-hidden="true"></span>${[['studio','Studio'],['effets',T('Effects','Effets')],['appareils',T('Devices','Appareils')],['systeme',T('System','Système')],['plus',T('More','Plus')]].map(([name,label])=>html`<button data-do="tab" data-v="${name}">${icon(name)}${label}</button>`)}</div></nav>
<div class="scrim" id="scrim" data-do="unsheet"></div>
${['reglages','appareil','fan','profil','menu','etape','nom','confirme'].map(name=>html`<div class="sheet" id="sh-${name}" role="dialog" aria-modal="true" aria-labelledby="t-${name}"><div class="gh"><div class="grab"></div><h3 id="t-${name}" tabindex="-1"></h3><p class="sub" id="u-${name}"></p></div><div id="b-${name}"></div></div>`)}`;
