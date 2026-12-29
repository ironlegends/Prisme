// Local QA only: no desktop, device API or real Serve connection.
import {createServer} from 'node:https';
import {createServer as plainServer,request} from 'node:http';
import {readFile} from 'node:fs/promises';
import {createSecureContext} from 'node:tls';
import {demo,preview} from '../../../mobile/contract/index.mjs';
import {nativeLab} from './mobile-token-rust-fixture.mjs';
import {hostname,base,hopName,limits,gate,limitServer,listen,stop,roundTrip,reply} from './mobile-token-http-fixture.mjs';

const htmlCsp="default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; connect-src 'self'; "+
  "base-uri 'none'; frame-ancestors 'none'; form-action 'none'; object-src 'none'; worker-src 'none'";
const script='text/javascript; charset=utf-8';
const response=(bytes,mime,csp)=>({bytes,headers:{'content-type':mime,...(csp?{'content-security-policy':csp}:{})}});
export async function labAssets(readOnly,{studio=false,csp=htmlCsp}={}) {
  const asset=path=>readFile(new URL('../../../mobile/'+path,import.meta.url));
  let html=(await asset('index.html')).toString('utf8');
  for(const [from,to] of [
    ['connect-src \'none\'',"connect-src 'self'"],
    ['<body>',`<body data-loopback-lab${readOnly?' data-readonly-lab':''}${studio?' data-studio-pilot':''}>`],
    ['<link rel="manifest" href="manifest.webmanifest">',''],
    ['src="preview.mjs"','src="/lab-client.mjs"'],
    ...studio?[]:[['<title>Prisme · Local preview</title>',readOnly?'<title>Prisme · Read-only pilot</title>':'<title>Prisme · Lighting lab</title>']],
  ]) {
    if(!html.includes(from))throw new Error('Preview entry drifted');
    html=html.replace(from,to);
  }
  const files=new Map([['/',response(html,'text/html; charset=utf-8',csp)],
    ['/lab-client.mjs',response(await readFile(new URL('../../mobile-ui-client.mjs',import.meta.url)),script)]]);
  for(const f of ['preview.mjs','light.mjs','contract/index.mjs','preview.css','prisme.svg',
    ...studio?['scan-invitation.mjs','vendor/qr-decoder.mjs']:[]])
    files.set('/'+f,response(await asset(f),f.endsWith('.mjs')?script:f.endsWith('.css')?'text/css; charset=utf-8':'image/svg+xml'));
  return files;
}

const refuse=(status=400)=>({status,body:{version:1,state:status===401?'unpaired':'unavailable'},headers:{}});
export const privateOrigin=s=>typeof s==='string'&&/^https:\/\/[a-z0-9-]{1,63}\.[a-z0-9-]{1,63}\.ts\.net:10443$/.test(s)&&
  s===new URL(s).origin;
export async function openUiLab({cert,key,executable,now=()=>performance.now(),readOnly=false,readOnlyOrigin}) {
  const plain=readOnlyOrigin!==undefined;
  if(plain&&!privateOrigin(readOnlyOrigin))
    throw new Error('An exact approved private HTTPS authority is required');
  readOnly=plain||readOnly===true;
  const files=await labAssets(readOnly);
  let worker,edge,closing,timer,tail=Promise.resolve(),sample=demo,authChecks=0,applied=0;
  let generation=0, activeGeneration=-1, sessionUntil=0;
  const serial=fn=>{const done=tail.then(fn);tail=done.catch(()=>{});return done;};
  const receive=(req,res)=>edge?edge(req,res):reply(res,503);
  const context=plain?null:createSecureContext({cert,key,minVersion:'TLSv1.2'});
  const server=limitServer(plain?plainServer(limits,receive):createServer({
    ...limits,cert,key,minVersion:'TLSv1.2',handshakeTimeout:1500,
    SNICallback(name,done){if(name===hostname)done(null,context);else done(new Error('Lab SNI mismatch'));},
  },receive));
  server.maxConnections=8; // One phone page may fetch several same-origin modules concurrently.
  const close=()=>closing??=(async()=>{
    clearTimeout(timer);
    await stop(server);
    return !worker||await worker.close();
  })();
  try {
    const port=await listen(server), local='https://'+hostname+':'+port, origin=readOnlyOrigin??local;
    if(port===10443)throw new Error('Reserved port');
    // Conservative monotonic deadline starts before the child, whose own cap is five minutes.
    const until=now()+(readOnly?240000:300000);
    worker=nativeLab(executable,local);
    const inner=await worker.port();
    if(!Number.isInteger(inner.port)||inner.port<=0||[10443,port].includes(inner.port)||
       !/^[a-f0-9]{64}$/.test(inner.hop??''))throw new Error('Invalid private lab bootstrap');
    const dispatch=async(r,admitted)=>{
      const control=r.path===base+'preview', body=control?'{}':r.body;
      const headers=Object.fromEntries(r.headers.filter(([k])=>['host','origin','authorization','content-type'].includes(k)));
      // Only after the external gate: address the private, synthetic Rust audience explicitly.
      if(plain){headers.host=new URL(local).host;headers.origin=local;}
      const result=await roundTrip(request,{host:'127.0.0.1',port:inner.port,agent:false,method:'POST',
        path:control?base+'status':r.path,headers:{...headers,'content-length':Buffer.byteLength(body),[hopName]:inner.hop}},body);
      if(control)authChecks++;
      if(result.status!==200)return result;
      if(result.body?.version!==1||result.body?.state!=='paired'||result.body?.source!=='mock')return refuse(503);
      let next=sample;
      if(control) {
        let patch;
        try{patch=JSON.parse(r.body);}catch{return refuse();}
        if(JSON.stringify(patch)!==r.body)return refuse();
        next=preview(sample,patch);
        if(next===sample)return refuse();
      }
      // No await between this final in-process check and the synthetic mutation.
      const current=now();
      if(!(current<until)||admitted!==generation||closing)return refuse(401);
      if(r.path===base+'confirm'){
        activeGeneration=admitted;
        sessionUntil=readOnly?Math.min(until,current+90000):until;
      }
      else if(activeGeneration!==admitted||!(current<sessionUntil))return refuse(401);
      if(control){sample=next;applied++;}
      const readForMs=Math.floor(sessionUntil-current);
      if(readOnly&&readForMs<1)return refuse(401);
      return {...result,body:{...result.body,status:sample.status,...(readOnly?{readForMs}:{})}};
    };
    edge=gate(origin,!plain,r=>{
      const admitted=generation;
      return serial(()=>dispatch(r,admitted));
    },undefined,false,files,readOnly);
    if(readOnly)timer=setTimeout(()=>{void close().catch(()=>{});},Math.max(0,until-now()));
    return {origin,port,close,counts:()=>({authChecks,applied}),
      // An unexpired grant, not a heartbeat or proof that a tab is still open.
      sessions:()=>Number(!closing&&activeGeneration===generation&&now()<sessionUntil),
      issue:()=>serial(async()=>{const invite=await worker.issue();if(invite)sample=demo;return invite;}),
      approve:code=>serial(()=>worker.approve(code)),
      revoke:()=>{
        generation++; // Invalidate immediately, even while the Rust reply is in flight.
        return serial(async()=>{await worker.revoke();sample=demo;});
      }};
  } catch(error) {await close();throw error;}
}
