// Shared HTTP/TLS test adapter. Only synthetic, ephemeral loopback.
import {timingSafeEqual} from 'node:crypto';
import {readFile} from 'node:fs/promises';
import {join} from 'node:path';

export async function testTls(directory) {
  const [cert,key]=await Promise.all(['cert.pem','key.pem'].map(name=>readFile(join(directory,name))));
  return {cert,key};
}

const hostname='prisme.wire-test.ts.net', base='/api/mobile/token-lab/v1/';
const hopName='prisme-lab-hop';
const limits={maxHeaderSize:4096, headersTimeout:1000, requestTimeout:2000, connectionsCheckingInterval:200};
const headers=Object.freeze({
  'content-type':'application/json', 'cache-control':'no-store', 'connection':'close',
  'content-security-policy':"default-src 'none'; frame-ancestors 'none'",
  'cross-origin-resource-policy':'same-origin', 'x-content-type-options':'nosniff',
});
function reply(res,status,body={version:1,state:'unavailable'},token) {
  if(!res.destroyed) res.writeHead(status,token?{...headers,'prisme-token':token}:headers).end(JSON.stringify(body));
}
function limitServer(server) {
  server.maxConnections=4;
  server.maxRequestsPerSocket=1;
  server.setTimeout(1500,socket=>socket.destroy());
  server.on('checkContinue',(_req,res)=>reply(res,417));
  server.on('checkExpectation',(_req,res)=>reply(res,417));
  server.on('clientError',(_error,socket)=>socket.destroy());
  return server;
}
async function listen(server) {
  await new Promise((resolve,reject)=>server.once('error',reject).listen(0,'127.0.0.1',resolve));
  return server.address().port;
}
function stop(server) {
  return new Promise(resolve=>{server.close(resolve);server.closeAllConnections();});
}
async function read(stream,limit) {
  const chunks=[];
  let bytes=0;
  for await(const chunk of stream) {
    bytes+=chunk.length;
    if(bytes>limit) throw new Error('Lab frame exceeds limit');
    chunks.push(chunk);
  }
  return new TextDecoder('utf-8',{fatal:true,ignoreBOM:true}).decode(Buffer.concat(chunks,bytes));
}

function gate(origin, correctTlsName, dispatch, hopProof, nativeLanding=false, assets, readOnly=false) {
  const authority=new URL(origin).host;
  let remaining=64;
  return async(req,res)=>{
    if(--remaining<0) return reply(res,429);
    if(req.socket.remoteAddress!=='127.0.0.1' || correctTlsName && req.socket.servername!==hostname)
      return reply(res,403);
    const landing=nativeLanding && req.method==='GET' && req.url==='/';
    const asset=req.method==='GET' && assets?.get(req.url);
    const raw=req.rawHeaders, pairs=[];
    if(raw.length>128) return reply(res,431);
    for(let i=0;i<raw.length;i+=2){
      // The plain pilot treats even loopback callers as untrusted. Metadata is never a credential.
      if(/^(?:forwarded$|x-forwarded-|x-real-ip$|tailscale-)/i.test(raw[i])) {
        if(readOnly)continue;
        return reply(res,403);
      }
      const name=raw[i].toLowerCase();
      if(!(landing||asset) || name!=='cookie') pairs.push([name,raw[i+1]]);
    }
    const exactly=key=>{
      const values=pairs.filter(([name])=>name===key);
      return values.length===1?values[0][1]:null;
    };
    if(hopProof) {
      const hop=exactly(hopName);
      if(typeof hop!=='string' || hop.length!==64 || !/^[a-f0-9]+$/.test(hop) ||
        !timingSafeEqual(hopProof,Buffer.from(hop,'hex'))) return reply(res,403);
    } else if(pairs.some(([name])=>name===hopName)) return reply(res,403);
    const host=exactly('host');
    if(host!==authority) return reply(res,403);
    if((asset||landing) && pairs.some(([name])=>['authorization','content-length','transfer-encoding'].includes(name)))
      return reply(res,400);
    if(asset) {
      if(!res.destroyed)res.writeHead(200,{...headers,...asset.headers}).end(asset.bytes);
      return;
    }
    if(landing) {
      try {
        const page=await dispatch({method:'GET',path:'/',headers:[['host',host]],body:''});
        const h=page.headers;
        if(page.status!==200 || typeof page.body!=='string' || h['content-type']!=='text/html; charset=utf-8' ||
          h['cache-control']!=='no-store') return reply(res,503);
        const keep=['content-type','content-security-policy','referrer-policy'];
        if(!res.destroyed) res.writeHead(200,{...headers,...Object.fromEntries(keep.map(name=>[name,h[name]]))}).end(page.body);
      } catch { reply(res,503); }
      return;
    }
    if(exactly('origin')!==origin || req.headers.cookie!==undefined) return reply(res,403);
    if(req.method!=='POST') return reply(res,405);
    if(!(assets && !readOnly && req.url===base+'preview') && !['claim','confirm','status'].some(action=>req.url===base+action)) return reply(res,404);
    if(exactly('content-type')!=='application/json' || req.headers['transfer-encoding']!==undefined)
      return reply(res,400);
    if(req.headers.authorization!==undefined && !exactly('authorization')) return reply(res,401);
    const rawSize=exactly('content-length');
    if(!rawSize || !/^[0-9]+$/.test(rawSize)) return reply(res,411);
    const size=Number(rawSize);
    if(size>96) return reply(res,413);
    let body;
    try { body=await read(req,size); } catch { return reply(res,400); }
    if(Buffer.byteLength(body)!==size) return reply(res,400);
    try {
      const result=await dispatch({peer:req.socket.remoteAddress,method:req.method,path:req.url,headers:pairs.filter(([name])=>name!==hopName),body});
      if(![200,202,400,401,403,404,405,503].includes(result.status)) return reply(res,503);
      reply(res,result.status,result.body,result.headers['prisme-token']);
    } catch { reply(res,503); }
  };
}

function roundTrip(request,options,body) {
  return new Promise((resolve,reject)=>{
    const req=request(options,async res=>{
      try {const raw=await read(res,2048);resolve({status:res.statusCode,headers:res.headers,
        body:res.headers['content-type']?.startsWith('application/json')?JSON.parse(raw):raw});}
      catch {reject(new Error('Invalid lab reply'));}
    });
    req.once('error',reject);
    req.setTimeout(3000,()=>req.destroy(new Error('Lab timeout')));
    req.end(body);
  });
}

export {hostname,base,hopName,limits,gate,limitServer,listen,stop,roundTrip,reply};
