// Studio pilot only. Decode a bounded camera frame locally; no URL, photo or clipboard.
import {decodeQR} from './vendor/qr-decoder.mjs';

export async function scanInvitation(camera,origin,signal,frameReady) {
  if(signal.aborted||document.hidden)return null;
  const canvas=document.createElement('canvas'), size=480;
  canvas.width=canvas.height=size;
  const ctx=canvas.getContext('2d',{willReadFrequently:true});
  if(!ctx)return null;
  const stream=await navigator.mediaDevices.getUserMedia({
    audio:false,video:{facingMode:'environment',width:{ideal:960},height:{ideal:720}},
  });
  const stop=()=>{
    for(const track of stream.getTracks())track.stop();
    camera.srcObject=null;
    camera.hidden=true;
  };
  try {
    if(signal.aborted||document.hidden)return null;
    signal.addEventListener('abort',stop,{once:true});
    camera.muted=true;
    camera.srcObject=stream;
    camera.hidden=false;
    // Safari may decline autoplay while the preview is still hidden.
    void camera.play().catch(()=>{});
    const prefix='PRISME1 '+origin.toUpperCase()+' ';
    while(!signal.aborted&&!document.hidden) {
      const w=camera.videoWidth,h=camera.videoHeight,side=Math.min(w,h);
      if(side&&camera.readyState>=2) {
        frameReady?.();frameReady=undefined;
        ctx.drawImage(camera,(w-side)/2,(h-side)/2,side,side,0,0,size,size);
        const image=ctx.getImageData(0,0,size,size);
        let value;
        try{value=decodeQR(image);}catch{}finally{image.data.fill(0);}
        if(value?.startsWith(prefix)&&/^[A-F0-9]{64}$/.test(value.slice(prefix.length)))return value.slice(prefix.length).toLowerCase();
      }
      await new Promise(next=>setTimeout(next,160));
    }
    return null;
  } finally {
    signal.removeEventListener('abort',stop);
    stop();
    canvas.width=0;
  }
}
