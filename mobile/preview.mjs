import {demo, preview} from './contract/index.mjs';
import {renderer} from './light.mjs';
export {demo, preview};

const $ = selector => document.querySelector(selector);
const {effects, presets} = demo;
const light = $('#light'), level = $('#brightness'), search = $('#search');
const pause = $('#pause'), details = $('#connection');
const motion = matchMedia('(prefers-reduced-motion: reduce)');
const draw = renderer(light);
const loopbackLab = document.body.hasAttribute('data-loopback-lab');
const readOnlyLab = document.body.hasAttribute('data-readonly-lab');
let state = demo, time = 7.2, timer, visible = false, labControl;
function choose(change) {
  if(loopbackLab) labControl?.(change);
  else update(change);
}

function button(parent, label, onClick) {
  const el = document.createElement('button');
  el.textContent = label;
  el.onclick = onClick;
  $(parent).append(el);
  return el;
}

const tiles = effects.map(({index, name}) => {
  const tile = button('#effects', name, () => choose({scene: index}));
  const swatch = document.createElement('canvas');
  swatch.width = 144;
  swatch.height = 67;
  swatch.setAttribute('aria-hidden', 'true');
  renderer(swatch)(index, time);
  tile.prepend(swatch);
  return tile;
});
const choices = presets.map(({name, scene, brightness}) => {
  const el = button('#presets', name, () => choose({scene, brightness}));
  el.style.setProperty('--swatch', {9: '#10ebe2', 6: '#ff73bd', 8: '#ff924d'}[scene]);
  return el;
});

function animate() {
  clearInterval(timer);
  if ($('main').hidden || !visible || document.hidden || details.open || (readOnlyLab && !labControl) || state.status.paused || !state.status.brightness || motion.matches) return;
  timer = setInterval(() => {
    time += 1 / 15;
    draw(state.status.scene, time);
  }, 1000 / 15);
}

function update(change) {
  const last = state.status;
  if (change) state = preview(state, change);
  const {scene, brightness, paused} = state.status;
  if (!change || last.scene !== scene) {
    draw(scene, time);
    $('#current').textContent = effects.find(effect => effect.index === scene).name;
    tiles.forEach((tile, i) => tile.setAttribute('aria-pressed', effects[i].index === scene));
  }
  choices.forEach((el, i) => el.setAttribute('aria-pressed',
    presets[i].scene === scene && presets[i].brightness === brightness));
  const percent = brightness + '%';
  light.style.opacity = brightness / 100;
  level.value = brightness;
  level.setAttribute('aria-valuetext', percent);
  level.style.setProperty('--value', percent);
  $('#level').textContent = percent;
  if (!change || last.paused !== paused || (brightness === 0) !== (last.brightness === 0)) {
    $('#state').textContent = !brightness ? 'Zero brightness' : motion.matches ? 'Reduced motion' : paused ? 'Preview paused' : 'Preview only';
    pause.hidden = motion.matches || (readOnlyLab && !labControl);
    pause.setAttribute('aria-label', paused ? 'Play preview' : 'Pause preview');
    $('#symbol').setAttribute('d', paused ? 'M6 4L20 12L6 20Z' : 'M6 5h4v14H6zM14 5h4v14h-4z');
    animate();
  }
}

function filter() {
  const query = search.value.trim().toLowerCase();
  let count = 0;
  tiles.forEach((tile, i) => {
    tile.hidden = !effects[i].name.toLowerCase().includes(query);
    if (!tile.hidden) count++;
  });
  $('#count').textContent = query ? count + ' of ' + effects.length : String(count);
  $('#empty').hidden = count !== 0;
}

function step(delta) {
  const i = effects.findIndex(e => e.index === state.status.scene);
  choose({scene: effects[(i + delta + effects.length) % effects.length].index});
}

for (const [key, label] of Object.entries({layouts: 'Layouts', monitoring: 'Monitoring', cooling: 'Cooling', macros: 'Macros', lcd: 'LCD'})) {
  if (demo.capabilities[key] !== 'blocked') continue;
  const term = document.createElement('dt'), value = document.createElement('dd');
  term.textContent = label;
  value.textContent = 'Unavailable';
  details.querySelector('#overview dl').append(term, value);
}
$('#back').onclick = () => step(-1);
$('#next').onclick = () => step(1);
pause.onclick = () => choose({paused: !state.status.paused});
level.oninput = () => { if(!loopbackLab) choose({brightness: level.valueAsNumber}); };
level.onchange = () => { if(loopbackLab) choose({brightness: level.valueAsNumber}); };
search.oninput = filter;
$('#reset').onclick = () => { search.value = ''; filter(); search.focus(); };
$('#status').onclick = () => { details.showModal(); animate(); };
$('#done').onclick = () => details.close();
details.onclose = animate;
document.onvisibilitychange = animate;
motion.onchange = () => update();
new IntersectionObserver(([entry]) => {
  visible = entry.isIntersecting;
  animate();
}).observe(light);
filter();
update();
$('#status').disabled = false;
$('#fallback').hidden = true;
$('main').hidden = readOnlyLab;
// Only the separate loopback fixture stamps this mode and loads its client.
export function showLabPreview(control,status,busy=false) {
  if(!loopbackLab)return;
  labControl=control;
  for(const el of [...tiles,...choices,level,pause,$('#back'),$('#next')]){
    el.disabled=busy||!control;
    if(readOnlyLab&&[level,$('#back'),$('#next')].includes(el))el.hidden=!control;
  }
  if(readOnlyLab)for(const id of ['presets-title','effects-title']) $('#'+id).parentElement.hidden=!control;
  if(!control&&search.value){search.value='';filter();}
  if(!status){
    state=demo;
    clearInterval(timer);
    light.getContext('2d').clearRect(0,0,light.width,light.height);
    for(const id of ['current','state','level'])$('#'+id).textContent='';
    return;
  }
  state={...demo,status};
  update();
}
if(loopbackLab)showLabPreview(null,demo.status);
else import('./pairing.mjs').then(({mountPairing})=>mountPairing(details, animate));
