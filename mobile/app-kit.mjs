// Outillage de l’app : langue, texte échappé, icônes et aperçus animés. Aucun état d’écran ici.
export const $=id=>document.getElementById(id);
export const still=matchMedia('(prefers-reduced-motion: reduce)');
export const wait=ms=>new Promise(next=>setTimeout(next,ms));
export let fr=/^fr\b/i.test(navigator.language);
export const setFrench=on=>{fr=on;};
export const T=(en,text)=>fr?text:en;
export const pct=v=>v+T('%',' %');
export const many=(n,en,text)=>n+' '+T(n===1?en:en+'s',n<2?text:text+'s');

// ---------- Rendu : tout texte venu du PC est échappé ----------
class Html{constructor(text){this.text=text;}}
const flat=v=>v instanceof Html?v.text:Array.isArray(v)?v.map(flat).join(''):v===undefined||v===null||v===false?'':
  String(v).replace(/[&<>"']/g,c=>`&#${c.charCodeAt(0)};`);
export const html=(parts,...values)=>new Html(String.raw({raw:parts},...values.map(flat)));
const shown=new WeakMap();
// Ne toucher au document que si le contenu change : le focus et les animations en cours restent.
export function put(el,content){
  const text=flat(content);
  if(shown.get(el)===text)return false;
  shown.set(el,text);
  el.innerHTML=text;
  return true;
}
export const say=(el,text)=>{if(el.textContent!==String(text))el.textContent=text;};
export const mark=(el,name,on)=>{const v=String(on);if(el.getAttribute(name)!==v)el.setAttribute(name,v);};

const SHAPE={
  back:'<path d="m15 6-6 6 6 6"/>',go:'<path d="m9 6 6 6-6 6"/>',
  star:'<path d="m12 3 2.7 5.6 6.1.9-4.4 4.3 1 6.1L12 17l-5.4 2.9 1-6.1-4.4-4.3 6.1-.9Z"/>',
  prev:'<path d="M5 5v14M19 5 8 12l11 7Z"/>',next:'<path d="M19 5v14M5 5l11 7-11 7Z"/>',
  shuffle:'<path d="M3 6h3c5 0 7 12 12 12h3m-4-4 4 4-4 4M3 18h3c5 0 7-12 12-12h3m-4-4 4 4-4 4"/>',
  tune:'<path d="M4 7h10M18 7h2M4 17h4M12 17h8"/><circle cx="16" cy="7" r="2"/><circle cx="10" cy="17" r="2"/>',
  find:'<circle cx="10.5" cy="10.5" r="7"/><path d="m16 16 5 5"/>',play:'<path d="M7 4v16l13-8Z"/>',
  hold:'<path d="M8 5v14M16 5v14"/>',list:'<path d="M8 6h12M8 12h12M8 18h12M4 6h.01M4 12h.01M4 18h.01"/>',
  sync:'<path d="M4 12a8 8 0 0 1 14-5.3M20 12a8 8 0 0 1-14 5.3M18 3v4h-4M6 21v-4h4"/>',
  studio:'<circle cx="12" cy="12" r="4"/><path d="M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5"/>',
  effets:'<rect x="3" y="3" width="7" height="7" rx="2"/><rect x="14" y="3" width="7" height="7" rx="2"/><rect x="3" y="14" width="7" height="7" rx="2"/><rect x="14" y="14" width="7" height="7" rx="2"/>',
  appareils:'<rect x="3" y="6" width="18" height="12" rx="2"/><path d="M7 10h.01M11 10h.01M15 10h.01M7 14h10"/>',
  systeme:'<path d="M3 12h4l3-8 4 16 3-8h4"/>',
  plus:'<circle cx="5" cy="12" r="1.4"/><circle cx="12" cy="12" r="1.4"/><circle cx="19" cy="12" r="1.4"/>',
  clock:'<circle cx="12" cy="12" r="8"/><path d="M12 8v4l3 2"/>',phone:'<rect x="7" y="2" width="10" height="20" rx="2"/><path d="M11 18h2"/>',
  globe:'<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18"/>',
  code:'<path d="M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h2v2h-2zM18 18h2v2h-2z"/>',
  screen:'<rect x="2" y="4" width="20" height="13" rx="2"/><path d="M8 21h8m-4 0v-4"/>',
  face:'<path d="M7 3H5a2 2 0 0 0-2 2v2M17 3h2a2 2 0 0 1 2 2v2M7 21H5a2 2 0 0 1-2-2v-2M17 21h2a2 2 0 0 0 2-2v-2M9 9v1M15 9v1M12 9v4h-1M9 16c2 1.5 4 1.5 6 0"/>',
  gpu:'<rect x="2" y="7" width="20" height="10" rx="2"/><circle cx="9" cy="12" r="2.5"/><circle cx="16" cy="12" r="2.5"/>',
  ram:'<rect x="3" y="8" width="18" height="8" rx="1"/><path d="M7 16v3M11 16v3M15 16v3M19 16v3"/>',
  fan:'<circle cx="12" cy="12" r="2"/><path d="M12 10c0-4 1-7 4-7s2 5-4 7M14 12c4 0 7 1 7 4s-5 2-7-4M12 14c0 4-1 7-4 7s-2-5 4-7M10 12c-4 0-7-1-7-4s5-2 7 4"/>',
  pump:'<path d="M8 4h8l2 6-6 10-6-10Z"/>',pad:'<rect x="3" y="5" width="18" height="14" rx="3"/><path d="M7 15h10"/>',
  base:'<path d="M4 17h16M6 17l2-9h8l2 9"/>',rope:'<path d="M3 15c3-8 6 5 9-2s6 1 9-4"/>',
  add:'<path d="M12 5v14M5 12h14"/>',edit:'<path d="M4 20h4L19 9l-4-4L4 16Z"/>',
  copy:'<rect x="8" y="8" width="12" height="12" rx="2.5"/><path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2"/>',
  trash:'<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v5M14 11v5"/>',power:'<path d="M12 3v9M6.5 7a8 8 0 1 0 11 0"/>',
  loop:'<path d="M4 11a5 5 0 0 1 5-5h9m-3-3 3 3-3 3M20 13a5 5 0 0 1-5 5H6m3 3-3-3 3-3"/>',
  undo:'<path d="M8 5 4 9l4 4M4 9h10.5a5.5 5.5 0 0 1 0 11H9"/>',minus:'<path d="M5 12h14"/>',check:'<path d="m5 12.5 4.5 4.5L19 7"/>',grip:'<path d="M5 9h14M5 15h14"/>',alert:'<path d="M12 4 2.8 19.5h18.4Z"/><path d="M12 10v4M12 16.8v.1"/>',
  window:'<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M3 9.5h18"/>',exit:'<path d="M14 4H5v16h9M10 12h11m-4-4 4 4-4 4"/>',moon:'<path d="M20 14.5A8.5 8.5 0 0 1 9.5 4a8.5 8.5 0 1 0 10.5 10.5Z"/>',
  key:'<rect x="3" y="6" width="18" height="12" rx="2.5"/><path d="M8 14h8M7.5 10h.01M12 10h.01M16.5 10h.01"/>',plug:'<path d="M9 3v5M15 3v5M6 8h12v3a6 6 0 0 1-12 0ZM12 17v4"/>',battery:'<rect x="2.5" y="8" width="16" height="8" rx="2"/><path d="M21.5 11v2M6 11v2"/>',
  board:'<rect x="4" y="4" width="16" height="16" rx="2"/><path d="M9 9h6v6H9zM4 9h2M4 14h2M18 9h2M18 14h2"/>',
};
SHAPE.keyboard=SHAPE.appareils;
export const icon=(name,cls='')=>new Html(`<svg class="i ${cls}" viewBox="0 0 24 24" aria-hidden="true">${SHAPE[name]||SHAPE.board}</svg>`);
const LOGO='<g transform="translate(2 2)"><path stroke="#92e1ff" d="M1 28 13 5l6 13-4 8" pathLength="80"/><path stroke="#f4f8ff" d="M7 28 19 5l6 13-4 8" pathLength="80"/><path stroke="#ef8ecb" d="M13 28 25 5l6 13-4 8" pathLength="80"/></g>';
export const logo=(cls='',w=3)=>new Html(`<svg class="${cls}" viewBox="0 0 36 36" fill="none" stroke-width="${w}" stroke-linejoin="round" aria-hidden="true">${LOGO}</svg>`);

// ---------- Aperçu calculé par le moteur du PC ----------
function decodePixels(data){
  if(typeof Uint8Array.fromBase64==='function'&&typeof data==='string'){
    try{return Uint8Array.fromBase64(data);}
    catch(error){if(error.name!=='SyntaxError')throw error;}
  }
  // Anciens navigateurs et même erreur d’atob pour les données mal formées.
  return Uint8Array.from(atob(data),c=>c.charCodeAt(0));
}
export class Reel{
  constructor({w,h,count,step},data,speed=50){
    const px=decodePixels(data), size=w*h*3;
    if(px.length!==size*count||!(step>0))throw Error('Invalid frames');
    Object.assign(this,{w,h,count,step,px,size,speed,span:(count-1)*step});
  }
  // Au-delà de sa durée, la séquence repart à rebours : aucun saut, aucune image fondue.
  draw(canvas,time,light=1){
    const {w,h,px,size,span}=this;
    if(canvas.width!==w||canvas.height!==h||!canvas.image){
      canvas.width=w;canvas.height=h;
      canvas.image=canvas.getContext('2d').createImageData(w,h);
      canvas.image.data.fill(255);
    }
    const back=span&&time%(2*span), at=(back>span?2*span-back:back)/this.step;
    const i=Math.max(0,Math.min(Math.floor(at),this.count-2)), f=at-i, a=i*size, b=span?a+size:a, out=canvas.image.data;
    for(let k=0,o=0;k<size;k+=3,o+=4)for(let c=0;c<3;c++){
      const v=px[a+k+c];
      out[o+c]=(v+(px[b+k+c]-v)*f)*light;
    }
    canvas.getContext('2d').putImageData(canvas.image,0,0);
  }
}
