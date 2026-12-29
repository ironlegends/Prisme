// Simulate the PC responses from `lights` and `lights/app` for the phone app without hardware.
export const PHONE='ab000000-0000-4000-8000-000000000001', OTHER='ab000000-0000-4000-8000-000000000002';
const PARAMS=[['speed','a','b','palette','orientation'],['display','smoothing','blur'],['cold','hot','a','b','palette'],
  ['visual','speed','a','b','palette','orientation'],['a'],['speed','a','b','palette'],['a','b','palette','orientation']];
const SERIES=['Toutes les collections','Essentiels','Lumières','Illustrations','Paysages','Ciel et espace','Géométrie','Mécanismes','Monde vivant','Atelier'];
const NAMES=[['Ambiance écran',1,false,1],['Aurore boréale',1,true,0],['Arc-en-ciel',1,true,0],['Dégradé',1,false,6],['Couleur fixe',1,false,4],
  ['Respiration',1,true,5],['Néon',1,true,0],['Audio',1,true,3],['Température GPU',1,false,2],['Braises',2,true,0],['Marée',4,true,0],['Constellation',5,true,0]];
// Original curves and minimum speed for each group.
const CURVES=[[[40,35],[50,45],[60,55],[70,70],[80,100]],[[40,30],[50,40],[60,55],[70,75],[80,100]],[[30,0],[40,30],[50,50],[60,60],[65,70],[70,80],[75,90],[80,100]]], LOW=[35,30,0];
const hex=n=>'#'+(n&0xffffff).toString(16).padStart(6,'0');
const color=i=>hex(0x17f4b7+i*0x2b4d19);

export function catalogue(count=60){
  const effects=Array.from({length:count},(_,i)=>{
    const [n,s,a,p]=NAMES[i]||[`Scène ${i}`,2+i%8,i%5>0,0];
    return {i,n,s,a,p,f:i===2};
  });
  return {effects,params:PARAMS,series:SERIES,palettes:[{name:'Glace',colors:['#92e1ff','#ef8ecb']},{name:'Feu',colors:['#f62e0a','#ffdb5e']}],
    visuals:Array.from({length:24},(_,i)=>`Rendu ${i+1}`)};
}
function frames({scenes,slots=[],w,h,count}){
  const list=scenes.length||slots.length?[...scenes,...slots]:[1];
  return {w,h,count,step:.2,frames:list.map(i=>{
    const px=Buffer.alloc(w*h*count*3);
    for(let t=0,o=0;t<count;t++)for(let y=0;y<h;y++)for(let x=0;x<w;x++){
      const v=Math.round(127+120*Math.sin((x/w+t/count)*6.283+y/h*2));
      px[o++]=v*(i%3+1)/3;px[o++]=255-v;px[o++]=(40+i*37)%256;
    }
    return px.toString('base64');
  })};
}

// Mock apps. A different app led resource usage 40 seconds ago.
function fakeUsage(){
  const file=(f,by={kind:'desktop',n:'Explorateur Windows',f:'explorer.exe',pid:900})=>({by,since:Date.now()-3600e3,path:'C:\\Atelier\\'+f});
  const one=(id,n,p,k,v,files)=>({id,n,p,k,v,c:files.length,files});
  const all=[
    one(11,'Rendu 3D','Atelier','open',[620,2900*1024,20,430*1024,4096],['rendu.exe','calcul.exe']),
    one(12,'Navigateur <b>','Web','open',[31,5200*1024,12,610*1024,900],['web.exe']),
    one(13,'aide.exe','','background',[7,58*1024,0,0,null],['aide.exe']),
    one(14,'Antivirus','Microsoft Corporation','windows',[4,265*1024,0,0,500],['garde.exe']),
    ...Array.from({length:30},(_,i)=>one(100+i,'Service '+i,'Microsoft Corporation','windows',[0,9000+i,0,0,0],['svchost.exe'])),
  ];
  const now=Math.floor(Date.now()/1000), peak=now-40, SORT=['cpu','ram','gpu','vram','io'];
  const at=t=>all.map(a=>({...a,v:t===peak&&a.id===14?[900,...a.v.slice(1)]:a.v}));
  const known=t=>!t||t>now-90;
  const row=({files,...a})=>a;
  const pids=a=>a.files.map((f,i)=>({pid:a.id*10+i,f,v:a.v.map(v=>v===null?null:Math.round(v/a.files.length)),w:!i&&a.k==='open',s:a.k==='windows'?['Un service']:[]}));
  const best=k=>{const a=at().sort((x,y)=>y.v[k]-x.v[k])[0];return {id:a.id,n:a.n};};
  return {
    now,peak,all,
    top:()=>({apps:all.length,processes:all.reduce((n,a)=>n+a.c,0),cpu:best(0),ram:best(1),gpu:best(2),vram:best(3)}),
    apps(d){
      const k=SORT.indexOf(d.sort), curve=Array.from({length:90},(_,i)=>[now-89+i,d.sort==='io'?null:now-89+i===peak?95:30]);
      if(!known(d.at))return {at:d.at,now,curve};
      const list=at(d.at).filter(a=>!d.group||a.k===d.group).sort((x,y)=>(y.v[k]??-1)-(x.v[k]??-1));
      return {at:d.at,now,curve,count:list.length,apps:list.slice(0,d.all?999:20).map(row),total:{pct:30,io:6000,shared:5400,used:16000,of:32588}};
    },
    app(d){
      const a=known(d.at)&&at(d.at).find(a=>a.id===d.id);
      if(!a)return {app:null,at:d.at,now};
      const processes=pids(a), p=processes.find(p=>p.pid===d.process);
      return {at:d.at,now,app:{...row(a),from:file(a.files[0]),account:a.k==='windows'?null:'mine',signature:a.p?{state:'valid',by:a.p}:{state:'missing',by:null},processes,
        process:p?{...p,t:24,from:file(p.f,{kind:'program',n:a.n,f:a.files[0],pid:a.id*10})}:null}};
    },
    icons:d=>({side:48,icons:Object.fromEntries(d.apps.filter(id=>id!==12).map(id=>[id,id===13?null:Buffer.alloc(48*48*4,id).toString('base64')]))}),
  };
}

export function fakePc(){
  const cat=catalogue();
  const device=(id,name,kind,source,leds,more={})=>({id,name,on:true,brightness:100,available:true,kind,source,active:true,leds,colors:'17f4b7'.repeat(8)+'7b27fa'.repeat(8),...more});
  const fans=[1,2,3].map(i=>device('argb'+i,'Ventilateurs · '+i,'fan','USB',12));
  const state={id:PHONE,scene:'Aurore boréale',brightness:80,on:true,writable:true,pending:false,locked:false,dark:false,failed:false,only:null,identify:null,
    devices:[device('govee','Govee · Neon Rope Light','rope','Wi-Fi',42),device('keyboard','Clavier','keyboard','USB',104),device('pad','Tapis','pad','USB',15,{brightness:60}),
      device('argb','Ventilateurs','fan','USB',36,{zones:fans}),device('gpu','Carte graphique','gpu','OpenRGB',null,{on:false,available:false,active:false,colors:null})],
    sync:{state:'on',since:Math.floor(Date.now()/1000)-7200,outputs:4,zones:6,leds:197},
    look:{scene:1,animated:true,speed:50,colors:['#17f4b7','#7b27fa'],vertical:false,palette:null,params:PARAMS[0],frozen:false,fps:60,source:null,
      favorite:false,display:null,displays:null,smoothing:null,blur:null,cold:35,hot:80,visual:0},
    rules:{active:false,running:false,name:'Soirée',count:1},pc:{name:'Studio PC',lang:'fr',chosen:false,version:'0.7.0'}};
  const system={age:0,limit:80,over:false,kpis:{cpu:23,ram:41,gpu:57,gpuTemp:62,gpuPower:214,vram:38},prisme:{cpuTenths:3,ramMib:71},
    history:Array.from({length:90},(_,i)=>i<8?null:Math.round(60+4*Math.sin(i/9))),
    cooling:{base:'0000000000000001',live:true,ready:true,busy:false,saving:false,failed:false,cpu:41,gpu:33,
      outputs:[['2F + 1R',36,756,false,0,35,0,0],['1B + 2S',0,0,false,0,36,42,36],['Radiateur',31,899,false,1,30,0,0],['Pompe',31,1736,false,1,30,0,0],['RTX 3080 · 3',0,0,true,2,36,45,36],['RTX 3080 · 2+1',40,1240,true,2,36,45,36]]
        .map(([name,duty,rpm,approx,curve,min,start,stop])=>({name,duty,rpm,approx,manual:null,curve,min,start,stop})),
      curves:[['Boîtier','cpu',41],['AiO','cpu',41],['RTX 3080','gpu',33]].map(([name,source,temp],i)=>({name,source,temp,points:CURVES[i],before:null,origin:CURVES[i],floor:LOW[i]}))}};
  const usage=fakeUsage();
  const rules={active:false,invalid:false,layer:0,layers:[{name:'Soirée',was:'l0',rules:[
    {id:0,was:'r0',rule:{name:'Fin de journée',trigger:'Clock',value:'18:30',action:{Saved:0},enabled:true,program:{repeat:2,delay_ms:0,condition:'Always',counter:'Brightness',variable:'B',
      then:[{action:{Level:35},delay_ms:1500,condition:{CounterAtLeast:60},join:{And:'PlaylistOff'},variable:'B'}]}}},
    {id:1,was:'r1',rule:{trigger:'Idle',value:'600',action:{Level:15},enabled:false}}]},{name:'Couche 2',was:'l1',rules:[]}],running:null};
  const phones=[{id:PHONE,name:'iPhone',self:true,approved:1766188800,seen:0,control:true,expires:null},{id:OTHER,name:'iPad',self:false,approved:1766275200,seen:7300,control:false,expires:Math.floor(Date.now()/1000)+10.5*86400}];
  const profiles=[{slot:0,was:'a',name:'Soirée',scene:'Aurore boréale',i:1,level:60,colors:['#17f4b7','#7b27fa'],loop:true,start:true,manual:false,rules:['Fin de journée']},
    {slot:4,was:'b',name:'Jeu',scene:'Néon',i:6,level:100,colors:['#ff28aa','#28e6ff'],loop:false,start:false,manual:false,rules:[]}], loop={on:false,every:37,shuffle:false};
  let stamps=0;
  const pc={state,system,usage,rules,phones,profiles,loop,cat,calls:[],frames};
  const play=i=>{
    const e=cat.effects.find(x=>x.i===i), l=state.look;
    state.scene=e.n;
    Object.assign(l,{scene:i,animated:e.a,params:PARAMS[e.p],favorite:e.f,frozen:false,colors:PARAMS[e.p].includes('a')?[color(i),color(i+7)]:['#8dd9ff','#ef8ecb'],
      source:[null,'screen','gpu','audio'][e.p]||null,displays:e.p===1?2:null,display:e.p===1?0:null,smoothing:e.p===1?40:null,blur:e.p===1?4:null});
  };
  // Like the PC, the fixture supports targeting a whole device or individual zones.
  const every=()=>state.devices.flatMap(d=>d.zones||[d]).filter(x=>x.available);
  const aim=id=>{const d=state.devices.find(x=>x.id===id);return d?d.zones||[d]:every().filter(z=>z.id===id);};
  const lit=(list,on)=>{
    for(const d of list){d.on=on;if(on)d.active=true;d.colors=on?'17f4b7'.repeat(16):null;}
    for(const d of state.devices)if(d.zones)Object.assign(d,{on:d.zones.some(z=>z.on),brightness:Math.floor(d.zones.reduce((n,z)=>n+z.brightness,0)/d.zones.length),
      colors:d.zones.some(z=>z.on)?d.zones.map(z=>z.on?'17f4b7':'000000').join(''):null});
    state.on=state.devices.some(x=>x.on);
  };
  const edit={
    effect:d=>play(d.scene),
    navigate:d=>play(d.to==='previous'?(state.look.scene+cat.effects.length-1)%cat.effects.length:d.to==='next'?(state.look.scene+1)%cat.effects.length:(state.look.scene+5)%cat.effects.length),
    freeze:d=>{state.look.frozen=d.on;},tune:d=>{state.look[d.name]=d.value;},color:d=>{state.look.colors[d.slot]=d.value;state.look.palette=null;},
    palette:d=>{state.look.palette=d.value;state.look.colors=[...cat.palettes[d.value].colors];},orientation:d=>{state.look.vertical=d.vertical;},
    favorite:d=>{const e=cat.effects.find(x=>x.i===d.scene);e.f=d.on;if(d.scene===state.look.scene)state.look.favorite=d.on;},
    profile:d=>{const p=profiles.find(x=>x.slot===d.slot);play(p.i);state.brightness=p.level;state.look.colors=[...p.colors];},
    identify:d=>{state.identify=d.device||'keyboard';},only:d=>{state.only=d.device||null;lit(every(),!d.device);if(d.device)lit(aim(d.device),true);},
    sync:d=>{state.sync.state={start:'on',resume:'on',pause:'paused',stop:'off'}[d.to];const on=state.sync.state==='on';lit(every(),on);for(const x of [...every(),...state.devices])x.active=on&&x.available;state.sync.outputs=on?4:0;state.sync.since=on?Math.floor(Date.now()/1000):null;},
    library:({of,edit:e})=>{
      const p=of&&profiles.find(x=>x.slot===of.slot), was='w'+stamps++, now=()=>({was,scene:state.scene,i:state.look.scene,level:state.brightness,colors:[...state.look.colors]});
      if(of&&p?.was!==of.was)return 'Ce profil vient de changer sur le PC.';
      const slot=[0,1,2,3,4,5,6].find(n=>!profiles.some(x=>x.slot===n));
      ({new(){profiles.push({loop:true,manual:false,...(p||now()),slot,was,name:e.name,start:false,rules:[]});profiles.sort((a,b)=>a.slot-b.slot);},
        rename(){p.name=e.name;p.was=was;},replace(){Object.assign(p,now());loop.on=false;},remove(){profiles.splice(profiles.indexOf(p),1);loop.on=false;},
        include(){p.loop=e.on;},startup(){for(const x of profiles)x.start=e.on&&x===p;},example(){play([0,4,1][e.index]);},
        play(){loop.on=e.on;},every(){loop.every=e.seconds;},shuffle(){loop.shuffle=e.on;}})[e.kind]();
    },
    macros:({of,edit:e})=>{
      const was='m'+stamps++, book=of&&rules.layers[of.layer], seen=of?.rule===undefined?book:book?.rules.find(r=>r.id===of.rule);
      if(of&&seen?.was!==of.was)return 'Ces règles viennent de changer sur le PC.';
      ({save(){of.rule===undefined?book.rules.push({id:book.rules.length,was,rule:e.rule}):Object.assign(seen,{was,rule:{...e.rule,enabled:seen.rule.enabled}});},
        enable(){seen.rule.enabled=e.on;seen.was=was;},remove(){book.rules.splice(of.rule,1);book.rules.forEach((r,i)=>{r.id=i;});},
        create(){const n=rules.layer=rules.layers.length;rules.layers.push({name:e.name||`Couche ${n+1}`,was,rules:e.preset===null?[]:[{id:0,was,rule:{trigger:'Power',value:'DC',action:{Level:30},enabled:false}}]});},
        use(){rules.layer=of.layer;},rename(){book.name=e.name;},drop(){rules.layers.splice(of.layer,1);rules.layer=Math.max(0,of.layer-1);}})[e.kind]();
      if(book)book.was=was;
      // Any edit disables automations, as on the PC.
      state.rules.active=rules.active=false;
    },
    session:d=>{state.rules.active=rules.active=d.on;},test:d=>{rules.running={rule:d.rule,step:0,steps:2,left:1};},halt:()=>{rules.running=null;},
    cooling:({base,change:c})=>{
      const k=system.cooling;
      if(base!==k.base)return 409;
      if(c.kind==='points'){
        const g=k.curves[c.curve];
        if(String(g.points)!==String(c.was))return 409;
        g.before=String(g.before)===String(c.points)?null:g.points;
        g.points=c.points;
        return;
      }
      if(c.kind==='auto')k.outputs[c.output].manual=null;
      if(c.kind==='manual')k.outputs[c.output].manual=k.outputs[c.output].duty=c.value;
      if(c.kind==='curve')k.outputs[c.output].curve=c.curve;
      if(c.kind==='probe')k.curves[c.curve].source=c.source;
      k.base=String(+k.base+1).padStart(16,'0');
    },
  };
  // Return [status, body] like the PC route. Set pc.refuse to simulate a desktop refusal.
  pc.answer=(op,body)=>{
    if(op==='lights'){
      const list=body.device?aim(body.device):every();
      if(body.brightness!==undefined){if(body.device){if(body.brightness)for(const d of list)d.brightness=body.brightness;lit(list,body.brightness>0);}else state.brightness=body.brightness;}
      if(body.on!==undefined)lit(list,body.on);
      return [200,state];
    }
    const d=body.do;
    if(d.kind==='catalogue')return [200,{...cat,id:PHONE}];
    if(d.kind==='frames')return [200,{...pc.frames(d,state),id:PHONE}];
    if(d.kind==='profiles')return [200,{profiles,loop,id:PHONE}];
    if(d.kind==='system')return [200,{...system,top:usage.top(),id:PHONE}];
    if(usage[d.kind])return [200,{...usage[d.kind](d),id:PHONE}];
    if(d.kind==='rules')return [200,{...rules,id:PHONE}];
    if(d.kind==='relink')return [200,{id:PHONE}];
    // Read-only sessions can only make these requests, as on the PC.
    if(!state.writable&&!['catalogue','frames','profiles','system','rules'].includes(d.kind))return [401,{}];
    if(d.kind==='revoke')phones.splice(phones.findIndex(p=>p.id===d.phone),1);
    if(d.kind==='phones'||d.kind==='revoke')return [200,{phones,id:PHONE}];
    if(pc.refuse)return [200,{state,refused:pc.refuse,id:PHONE}];
    const no=edit[d.kind](d);
    return no>0?[no,{}]:[200,{state,refused:no||null,id:PHONE}];
  };
  // Match slots against the current scene at response time, as on the PC.
  Object.defineProperty(state.look,'saved',{enumerable:true,get:()=>profiles.filter(p=>p.i===state.look.scene&&p.level===state.brightness&&String(p.colors)===String(state.look.colors)).map(p=>p.slot)});
  return pc;
}
