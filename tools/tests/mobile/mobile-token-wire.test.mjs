// Opt-in transport QA. Temporary TLS proxy and HTTP adapter over simulated status.
import assert from 'node:assert/strict';
import {spawn,spawnSync} from 'node:child_process';
import {randomBytes} from 'node:crypto';
import {once} from 'node:events';
import {createServer as plainServer, request as plainRequest} from 'node:http';
import {createServer as tlsServer, request as tlsRequest} from 'node:https';
import test from 'node:test';
import {createSecureContext} from 'node:tls';
import {createTokenLab} from './mobile-token-lab.mjs';
import {nativeLab,rustFixture,superviseFixture} from './mobile-token-rust-fixture.mjs';
import jsonFixture from './mobile-token-json-fixture.json' with {type:'json'};

import {hostname,base,hopName,limits,gate,limitServer,listen,stop,roundTrip,reply,testTls} from './mobile-token-http-fixture.mjs';

const directory=process.env.PRISME_MOBILE_LAB_TLS_DIR;
const worker=process.env.PRISME_MOBILE_RUST_FIXTURE_EXE;
const native=process.env.PRISME_MOBILE_NATIVE_LAB_EXE;

test('mock claim, confirmation and status traverse exact TLS and private HTTP ingress', {
  skip:!directory, timeout:8000,
}, async t=>{
  const oversized=superviseFixture(spawn(process.execPath,['-e',"process.stdout.write('x'.repeat(32769)); setInterval(()=>{},1000)"],
    {env:{SystemRoot:process.env.SystemRoot},windowsHide:true,stdio:['pipe','pipe','ignore']}));
  try {await assert.rejects(oversized.issue(), /stdout exceeds frame limit/);}
  finally {assert.equal(await oversized.close(),false);}
  assert.ok(!native || !worker,'Select only one Rust test backend');
  if(native) {
    const dormant=spawnSync(native,[],{env:{SystemRoot:process.env.SystemRoot},stdio:'ignore',
      windowsHide:true,timeout:1000});
    assert.equal(dormant.status,2);
  }
  const {cert,key}=await testTls(directory);
  const context=createSecureContext({cert,key,minVersion:'TLSv1.2'});
  let sniRejected=0, backendCalls=0, landingCalls=0, nativeClosed=false, edge, backend, lab;
  const proxy=limitServer(tlsServer({...limits,cert,key,minVersion:'TLSv1.2',handshakeTimeout:1500,
    SNICallback(name,done) {
      if(name===hostname) return done(null,context);
      sniRejected++;
      done(new Error('TLS name not accepted'));
    },
  },(req,res)=>edge?edge(req,res):reply(res,503)));
  t.after(async()=>{await stop(proxy); if(backend) await stop(backend); if(lab?.close && !nativeClosed) assert.ok(await lab.close());});
  const port=await listen(proxy), authority=hostname+':'+port, origin='https://'+authority;
  lab=native?nativeLab(native,origin):worker?rustFixture(worker,origin):createTokenLab({origin,publicOrigins:['https://'+hostname+':10000']});
  assert.ok(lab);
  let inner;
  if(native) {
    inner=await lab.port();
    assert.ok(Number.isInteger(inner.port) && inner.port>0 && inner.port!==10443 && inner.port!==port);
    assert.ok(typeof inner.hop==='string' && /^[a-f0-9]{64}$/.test(inner.hop));
    const landing=await roundTrip(plainRequest,{host:'127.0.0.1',port:inner.port,agent:false,method:'GET',path:'/',
      headers:{Host:authority,[hopName]:inner.hop,Cookie:'unrelated=initial-page-fixture'}},'');
    assert.equal(landing.status,200);
    assert.ok(landing.body.includes('Read-only sample') && !landing.body.includes('initial-page-fixture'));
    assert.equal(landing.headers['cache-control'],'no-store');
    assert.ok(!('set-cookie' in landing.headers));
  } else {
    const hopProof=randomBytes(32);
    backend=limitServer(plainServer(limits,gate(origin,false,request=>lab.handle(request),hopProof)));
    inner={port:await listen(backend),hop:hopProof.toString('hex')};
  }
  const innerPort=inner.port;
  const retained=new Set(['host','origin','authorization','content-type','content-length']);
  edge=gate(origin,true,request=>{
    if(request.method==='GET') landingCalls++; else backendCalls++;
    return roundTrip(plainRequest,{
      host:'127.0.0.1',port:innerPort,agent:false,path:request.path,method:request.method,
      // Preserve actual Host including the TLS port, and Origin; never synthesize forwarding identity.
      headers:{...Object.fromEntries(request.headers.filter(([name])=>retained.has(name))),[hopName]:inner.hop},
    },request.body);
  },undefined,Boolean(native));

  const send=(action,{proof,method='POST',body=jsonFixture.empty,extra={},servername=hostname}={})=>
    roundTrip(tlsRequest,{host:'127.0.0.1',port,servername,ca:cert,agent:false,method,path:base+action,
      headers:{Host:authority,Origin:origin,'Content-Type':'application/json','Content-Length':Buffer.byteLength(body),
        ...(proof?{Authorization:'Bearer '+proof}:{}),...extra},
    },body);

  if(native) {
    const loadPage=({host=authority,servername=hostname,cookie}={})=>
      roundTrip(tlsRequest,{host:'127.0.0.1',port,servername,ca:cert,agent:false,method:'GET',path:'/',
        headers:{Host:host,...(cookie?{Cookie:cookie}:{})}},'');
    const page=await loadPage(), withCookie=await loadPage({cookie:'unrelated=tls-landing-fixture'});
    for(const result of [page,withCookie]){
      assert.equal(result.status,200,'Anonymous landing page must traverse TLS');
      assert.equal(result.headers['content-type'],'text/html; charset=utf-8');
      assert.equal(result.headers['cache-control'],'no-store');
      assert.equal(result.headers['referrer-policy'],'no-referrer');
      assert.match(result.headers['content-security-policy'],/frame-ancestors 'none'/);
      assert.ok(['set-cookie','location','access-control-allow-origin','prisme-token'].every(key=>!(key in result.headers)));
    }
    assert.ok(page.body.includes('Read-only sample') && !page.body.includes('tls-landing-fixture') &&
      withCookie.body===page.body,'Landing bodies must not vary with cookies');
    assert.equal((await loadPage({host:hostname})).status,403);
    await assert.rejects(loadPage({servername:'wrong.wire-test.ts.net'}));
    assert.equal(sniRejected,1);
    assert.equal(landingCalls,2);
    t.diagnostic('Native TLS landing: 2 identical 200, 1 bad Host rejected, 1 bad SNI rejected; no Cookie forwarded or returned');
  }

  const invitation=await lab.issue();
  assert.ok(typeof invitation==='string');
  const body=jsonFixture.claim.replace('@NIBBLE@',invitation.charCodeAt(0).toString(16)).replace('@TAIL@',invitation.slice(1));
  const pending=await send('claim',{body});
  assert.equal(pending.status,202);
  assert.ok(await lab.approve(pending.body.code));
  const active=await send('confirm',{proof:pending.headers['prisme-token']});
  assert.equal(active.status,200);
  const proof=active.headers['prisme-token'];
  assert.ok(typeof proof==='string');
  for(const [options,status] of [
    [{extra:{Origin:'null'}},403], [{extra:{Host:hostname}},403],
    [{extra:{'X-Forwarded-Host':authority}},403], [{extra:{Cookie:'unrelated=t'}},403],
    [{extra:{[hopName]:'0'.repeat(64)}},403],
    [{method:'GET'},405], [{extra:{'Content-Type':'text/plain'}},400], [{body:' '.repeat(97)},413],
  ]) assert.equal((await send('status',{proof,...options})).status,status);
  await assert.rejects(send('status',{proof,servername:'wrong.wire-test.ts.net'}));
  assert.equal(sniRejected,native?2:1);
  await assert.rejects(send('status',{proof,extra:{'X-Filler':'x'.repeat(4600)}}));
  assert.equal((await send('status?redirect=ignored',{proof})).status,404);
  for(const direct of [{},{[hopName]:'0'.repeat(64)}]){
    assert.equal((await roundTrip(plainRequest,{host:'127.0.0.1',port:innerPort,agent:false,method:'POST',
      path:base+'status',headers:{Host:authority,Origin:origin,Authorization:'Bearer '+proof,
        'Content-Type':'application/json','Content-Length':2,...direct},
    },'{}')).status,403);
  }

  if(native) {
    const deniedCookie=await roundTrip(plainRequest,{host:'127.0.0.1',port:innerPort,agent:false,method:'POST',
      path:base+'status',headers:{Host:authority,Origin:origin,Authorization:'Bearer '+proof,
        Cookie:'unrelated=post-fixture',[hopName]:inner.hop,'Content-Type':'application/json','Content-Length':2},
    },'{}');
    assert.equal(deniedCookie.status,403);
  }
  const samples=[];
  for(let i=0;i<24;i++){
    const begin=performance.now(), result=await send('status',{proof});
    samples.push(performance.now()-begin);
    assert.equal(result.status,200);
    assert.equal(result.body.source,'mock');
    assert.equal(result.headers['cache-control'],'no-store');
    assert.match(result.headers['content-security-policy'],/frame-ancestors 'none'/);
    assert.ok(['set-cookie','location','access-control-allow-origin','prisme-token'].every(key=>!(key in result.headers)));
  }
  await lab.revoke();
  assert.equal((await send('status',{proof})).status,401);
  assert.equal(backendCalls,27);
  if(worker) assert.equal(lab.replies(),30);
  if(native) {
    assert.equal(lab.replies(),4);
    const stalled=plainRequest({host:'127.0.0.1',port:innerPort,agent:false,method:'POST',path:base+'status',
      headers:{Host:authority,Origin:origin,Authorization:'Bearer '+proof,[hopName]:inner.hop,
        'Content-Type':'application/json','Content-Length':2,Expect:'100-continue'}});
    let completed=false;
    stalled.on('response',res=>{completed=true;res.resume();});
    stalled.on('error',()=>{}); // EOF cancels this incomplete request.
    stalled.setTimeout(1200,()=>stalled.destroy(new Error('Stalled request timeout')));
    const continued=once(stalled,'continue');
    const disconnected=new Promise(resolve=>stalled.once('close',resolve));
    try {
      stalled.flushHeaders();
      await continued; // Hyper has accepted the headers and begun to read.
      await new Promise((resolve,reject)=>stalled.write('{',error=>error?reject(error):resolve()));
      const start=performance.now();
      const normalExit=await lab.close();
      nativeClosed=true;
      await disconnected;
      const elapsed=performance.now()-start;
      assert.ok(normalExit && !completed && elapsed<1000);
      t.diagnostic('Native EOF cancelled incomplete body and exited in '+elapsed.toFixed(2)+' ms');
    } finally { stalled.destroy(); }
  }
  samples.sort((a,b)=>a-b);
  t.diagnostic('TLS→HTTP loopback '+(native?'native Hyper + Rust':worker?'Rust':'JS')+', n=24, HTTP calls='+backendCalls+
    ', p50='+((samples[11]+samples[12])/2).toFixed(2)+' ms p95='+samples[22].toFixed(2)+' ms');
});
