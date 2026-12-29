const byId=id=>document.getElementById(id), $=name=>byId('remote-'+name);
const element=(tag,textContent='')=>Object.assign(document.createElement(tag),{textContent});
const supported=(list,valid)=>Array.isArray(list)?list.filter(valid).slice(0,32):[];
const level=(n,max=100)=>Number.isInteger(n)&&n>=0&&n<=max;
const colorValue=rgb=>Array.isArray(rgb)&&rgb.length===3&&rgb.every(n=>level(n,255));
export const validThumbnail=s=>typeof s==='string'&&s.length===288&&!/[^A-Za-z0-9+/]/.test(s);
function thumbnail(encoded) {
  if(!validThumbnail(encoded))return null;
  const canvas=document.createElement('canvas');
  canvas.width=12;canvas.height=6;
  const ctx=canvas.getContext('2d',{alpha:false});
  if(!ctx)return null;
  const raw=atob(encoded), frame=ctx.createImageData(12,6);
  for(let i=0,channel=0;i<frame.data.length;i++)frame.data[i]=i%4===3?255:raw.charCodeAt(channel++);
  ctx.putImageData(frame,0,0);
  return canvas;
}
export const studioStatus=s=>s&&Number.isSafeInteger(s.scene)&&s.scene>=0
  &&level(s.brightness)&&typeof s.paused==='boolean';
export const lightingStatus=s=>studioStatus(s)&&level(s.speed)&&typeof s.power==='boolean'
  &&['preview','active'].includes(s.output)&&colorValue(s.color??s.colors?.[0]);
const isPreview=s=>studioStatus(s)&&s.output==='preview';
const hex=rgb=>'#'+rgb.map(n=>n.toString(16).padStart(2,'0')).join('');
const device=d=>typeof d?.id==='string'&&d.id.length>0&&d.id.length<=64
  &&typeof d.name==='string'&&typeof d.kind==='string'&&level(d.brightness)&&typeof d.active==='boolean';
const metric=[['CPU','cpuPct','%'],['Memory','ramPct','%'],['GPU','gpuPct','%'],['Network ↓','networkRxBps',' B/s'],
  ['Network ↑','networkTxBps',' B/s'],['Disk read','diskReadBps',' B/s'],['Disk write','diskWriteBps',' B/s']];
const sensors=[['CPU temperature','cpuTempC',' °C'],['GPU temperature','gpuTempC',' °C']];
const cooling=[metric[0], ...sensors, ['CPU fan','cpuFanRpm',' RPM'], ['Fastest case fan','caseFanMaxRpm',' RPM'], ['Pump','pumpRpm',' RPM']];
function readouts(id,spec,data,showMissing=false) {
  const box=$(id), rows=spec.flatMap(([name,key,unit])=>{
    const value=data?.[key], valid=Number.isFinite(value);
    return valid||showMissing?[element('dt',name),element('dd',valid?value+unit:'Unavailable')]:[];
  });
  box.replaceChildren(...rows);
  box.hidden=!rows.length;
}

export function mountStudioRemote({send,refresh,browse,monitor,disconnect,presentation=false,adjustPreviewSpeed,trusted=false}) {
  const root=byId('studio-remote'), shelf=byId('catalogue'), pane=$('effects'), list=byId('catalogue-list');
  const search=$('search'), form=$('search-form'), settings=$('settings');
  const power=$('power'), pause=$('pause'), play=$('play'), edit=$('edit');
  const orientation=$('orientation'), colors=[$('color'),$('other-color')];
  const palette=$('palette'), effectSettings=$('effect-settings'), metricsRefresh=$('metrics-refresh');
  const swatch=effectSettings.querySelector('.remote-swatch'), solid=swatch.firstElementChild;
  const steps=[...root.querySelectorAll('[data-remote-direction]')], deviceList=$('device-list');
  const deviceSettings=$('device-settings'), deviceInput=$('device-level'), devicePct=$('device-percent');
  const sliders=[[$('brightness'),$('level'),'brightness'],[$('speed'),$('rate'),'speed']];
  const picker=$('effect-choice'), reset=byId('catalogue-reset'), pageLabel=byId('catalogue-page');
  let snapshot, selected, selectedDevice, allowed=false, canPlay=false, deviceKeys='', paletteKey='', sampled;
  let previewScene, previewSpeed, speedAllowed=false, passiveThermals=false;
  const deviceRows=new Map();
  const currentDevice=()=>snapshot?.devices?.find?.(d=>d.id===selectedDevice);
  const canNavigate=direction=>allowed&&(direction==='random'||snapshot[direction==='previous'?'canPrevious':'canNext']===true);
  const editEffect=(kind,data)=>allowed&&send({kind,scene:snapshot.scene,...data});
  if(trusted)power.hidden=true;
  pane.append(shelf);
  list.before(form,picker);
  byId('catalogue-title').firstChild.textContent='Effects ';
  if(presentation){
    power.hidden=play.hidden=edit.hidden=pause.parentElement.hidden=true;
    $('devices').hidden=$('monitor').hidden=true;
    root.querySelector('.remote-pc strong').textContent='Prisme';
    $('pc-title').textContent='Local preview';
    $('connection').textContent='Local preview · Read only';
    $('disconnect').textContent='Close preview';
  }
  root.hidden=false;
  function select(effect) {
    selected=effect;
    picker.hidden=!effect;
    $('effect-name').textContent=effect?.name??'';
    play.disabled=edit.disabled=!canPlay||!effect;
  }
  function renderDevices(data) {
    const entries=supported(data,device), available=Array.isArray(data);
    $('devices').hidden=!available;
    $('device-count').textContent=entries.length?String(entries.length):'';
    const keys=JSON.stringify(entries.map(({id,name})=>[id,name]));
    if(keys!==deviceKeys){
      deviceKeys=keys;deviceRows.clear();
      deviceList.replaceChildren(...entries.map(d=>{
        const row=element('button'), name=element('strong'), out=element('span');
        row.onclick=()=>{selectedDevice=d.id;paintDevice();deviceSettings.showModal();};
        row.append(name,out);deviceRows.set(d.id,{name,out});return row;
      }));
      if(!entries.length&&available)deviceList.textContent='No supported devices reported by the PC.';
    }
    for(const d of entries) {
      const {name,out}=deviceRows.get(d.id);
      name.textContent=d.name+(d.active?'':' · Inactive');
      out.textContent=d.brightness+'%';
    }
  }
  function paintDevice(data=currentDevice()) {
    if(!data){if(deviceSettings.open)deviceSettings.close();return;}
    $('device-name').textContent=data.name;
    deviceInput.disabled=!allowed||!data.active;deviceInput.value=data.brightness;
    devicePct.textContent=data.brightness+'%';
  }
  function paintPlayer(catalogue,hasLighting,studioTarget,blocked) {
    const status=snapshot, current=status&&catalogue?.effects.find(e=>e.index===status.scene);
    $('current').textContent=status?.sceneName??current?.name??(status?`Effect #${status.scene}`:'Current effect');
    $('output').textContent=presentation?(status?'Isolated preview · No hardware output':'No preview state'):
      !status?(canPlay?'Choose a public effect':'No confirmed PC state'):blocked?'Last confirmed PC state':
      studioTarget?'Studio · No hardware output':!hasLighting?'PC state · Read only':status.output==='active'?'PC · Outputs active':'PC · Preview only';
    const fps=!presentation&&Number.isFinite(status?.fps)&&status.fps>=0?Math.round(status.fps)+' fps':'';
    $('fps').hidden=!fps;$('fps').textContent=fps;
    const art=status?.thumbnail??current?.thumbnail;
    if(art!==sampled){sampled=art;swatch.replaceChildren(thumbnail(art)??solid);}
    const rgb=status?.color??status?.colors?.[0];
    solid.firstElementChild.setAttribute('fill',(presentation?colorValue(rgb):hasLighting)?hex(rgb):'#6d59a5');
  }
  function paintParameters(status) {
    const params=status?.parameters;
    orientation.hidden=typeof status?.vertical!=='boolean'||!!params&&params.orientation!==true;
    orientation.textContent=presentation?(status?.vertical?'Vertical direction':'Horizontal direction'):
      status?.vertical?'Use horizontal direction':'Use vertical direction';
    const palettes=supported(params?.palettes,p=>Number.isSafeInteger(p?.index)&&p.index>=0&&typeof p.name==='string');
    const key=JSON.stringify(palettes);
    if(key!==paletteKey){
      paletteKey=key;
      palette.replaceChildren(new Option('Custom colors',''),...palettes.map(({name,index})=>new Option(name,String(index))));
      palette.options[0].disabled=true;
    }
    $('palette-row').hidden=!palettes.length;
    palette.disabled=!allowed||!palettes.length;
    palette.value=String(status?.palette??'');
    colors.forEach((el,slot)=>{
      const rgb=status?.colors?.[slot]??(!slot?status?.color:null);
      const shown=colorValue(rgb)&&(!params||slot<params.colorCount);
      el.closest('label').hidden=!shown;
      el.disabled=!allowed||!shown;
      if(shown)el.value=hex(rgb);
    });
    for(const [input,out,key] of sliders) {
      if(key==='speed')input.closest('label').hidden=!!params&&params.speed!==true;
      input.disabled=!allowed&&!(key==='speed'&&speedAllowed);
      const value=status?.[key], shown=level(value);
      if(shown)input.value=value;
      out.textContent=shown?value+'%':'–';
    }
  }
  $('refresh').onclick=refresh;
  $('disconnect').onclick=disconnect;
  metricsRefresh.onclick=presentation?null:monitor;
  effectSettings.onclick=()=>settings.showModal();
  $('settings-done').onclick=()=>settings.close();
  $('device-done').onclick=()=>deviceSettings.close();
  deviceInput.oninput=()=>{devicePct.textContent=deviceInput.value+'%';};
  deviceInput.onchange=()=>{if(allowed&&currentDevice()?.active&&level(deviceInput.valueAsNumber))send({kind:'device-brightness',id:selectedDevice,value:deviceInput.valueAsNumber});};
  power.onclick=()=>{if(allowed&&!trusted)send({kind:'power',on:!snapshot.power});};
  pause.onclick=()=>{if(allowed)send({kind:'pause',paused:!snapshot.paused});};
  orientation.onclick=()=>editEffect('orientation',{vertical:!snapshot?.vertical});
  palette.onchange=()=>{if(palette.value!=='')editEffect('palette',{index:Number(palette.value)});};
  steps.forEach(el=>el.onclick=()=>{
    const direction=el.dataset.remoteDirection;
    if(canNavigate(direction))send({kind:'navigate',direction});
  });
  for(const [input,out,kind] of sliders) {
    input.oninput=presentation?null:()=>{out.textContent=input.value+'%';};
    input.onchange=async()=>{
      const value=input.valueAsNumber;
      if(presentation){
        if(kind!=='speed')return;
        if(level(previewSpeed))input.value=previewSpeed;
        if(!speedAllowed||!level(value)||value===previewSpeed)return;
        input.disabled=true;speedAllowed=false;
        try{await adjustPreviewSpeed(previewScene,value);}catch{/* Wait for an authoritative paint. */}
      }else if(allowed&&level(value))kind==='speed'?editEffect(kind,{value}):send({kind,value});
    };
  }
  colors.forEach((input,slot)=>input.onchange=()=>{
    if(/^#[0-9a-f]{6}$/i.test(input.value))editEffect('color',{slot,rgb:input.value.slice(1).match(/../g).map(n=>parseInt(n,16))});
  });
  for(const button of [play,edit])button.onclick=async()=>{
    if(!canPlay||!selected||!await send({kind:'effect',index:selected.index}))return;
    select(null);
    if(button===edit)settings.showModal();
    else effectSettings.focus();
  };
  form.onsubmit=e=>{e.preventDefault();browse(0,search.value.trim());};
  reset.onclick=async()=>{search.value='';await browse(0,'');if(!search.disabled)search.focus();};
  return {
    setCatalogue(effects=[]) {
      select(null);
      list.replaceChildren(...effects.map(effect=>{
        const item=element('li'), button=element('button'), tile=thumbnail(effect.thumbnail);
        if(tile){button.className='remote-effect-tile';tile.setAttribute('aria-hidden','true');button.append(tile);}
        button.append(element('span',effect.name));
        button.onclick=()=>select(effect);
        item.append(button);return item;
      }));
    },
    setThermals(data) {
      passiveThermals=trusted&&data!==undefined;
      $('thermal-note').hidden=!passiveThermals;
      readouts('sensors',passiveThermals?cooling:[],data,true);
    },
    setMetrics(data) {
      if(presentation)return;
      readouts('metrics',metric,data);
      readouts('sensors',sensors,data);
      metricsRefresh.textContent=data?'Refresh metrics':'Read metrics';
    },
    paint({status,paired,waiting,writable,blocked,busy,note,canSelect,catalogue,targetedRgb=false,previewSpeedAllowed=false}) {
      if(presentation&&(!paired||!isPreview(status))){
        status=null;
        if(settings.open)settings.close();
      }
      if(!presentation&&!trusted&&status!==snapshot)renderDevices(status?.devices);
      snapshot=status;
      const hasLighting=trusted?isPreview(status)&&level(status.speed)&&colorValue(status.colors?.[0]):lightingStatus(status);
      const canRead=paired&&!busy, inactive=!canRead||blocked, canWrite=!inactive&&!presentation&&writable;
      allowed=canWrite&&hasLighting&&canSelect!==false;
      canPlay=canWrite&&(canSelect??hasLighting)===true;
      $('dashboard').hidden=$('refresh').hidden=!paired;
      $('disconnect').hidden=!paired||presentation&&typeof disconnect!=='function';
      const studioTarget=trusted&&status?.target==='studio';
      if(presentation){
        previewScene=status?.scene;previewSpeed=status?.speed;
        const scoped=presentation===true&&paired===true&&previewSpeedAllowed===true&&
          status?.parameters?.speed===true&&level(previewSpeed)&&typeof adjustPreviewSpeed==='function';
        speedAllowed=scoped&&!inactive;
        $('connection').textContent=scoped?'Local preview · Speed only':'Local preview · Read only';
      }else{
        $('pc-title').textContent=paired?'This PC':'Your PCs';
        const access=targetedRgb?(writable?'Lighting + approved RGB':'Approved RGB only'):
          writable?(studioTarget?'Studio controls':'Lighting'):'Read only';
        $('connection').textContent=waiting?'Waiting for PC approval':!paired?'Not paired':blocked?'Refresh required':'Connected · '+access;
      }
      paintPlayer(catalogue,hasLighting,studioTarget,blocked);
      $('command').textContent=$('settings-note').textContent=$('device-note').textContent=note||'';
      $('monitor').hidden=presentation||!paired||(trusted?!passiveThermals:!writable);
      metricsRefresh.hidden=trusted;
      metricsRefresh.disabled=inactive;
      if(!presentation)paintDevice();
      $('refresh').disabled=search.disabled=form.querySelector('button').disabled=reset.disabled=!canRead;
      reset.hidden=!paired||catalogue?.effects?.length!==0;
      if(!reset.hidden&&pageLabel.textContent!=='No matching effects')pageLabel.textContent='No matching effects';
      effectSettings.disabled=!paired||!status;
      power.textContent=hasLighting&&!status.power?'Turn lighting on':'Turn lighting off';
      pause.textContent=status?.paused?'Resume':'Pause';
      power.disabled=pause.disabled=orientation.disabled=!allowed;
      steps.forEach(el=>{el.disabled=!canNavigate(el.dataset.remoteDirection);});
      paintParameters(status);
      play.disabled=edit.disabled=!canPlay||!selected;
      if(!paired){search.value='';if(settings.open)settings.close();}
    },
  };
}
