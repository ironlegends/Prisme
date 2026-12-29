// Private test worker adapter. Never open a socket or print a reply here.
import {spawn} from 'node:child_process';

const limit=32768;
export function superviseFixture(child) {
  const exited=new Promise(resolve=>child.once('close',resolve));
  let waiting=null, replies=0, stopped=false, buffer=Buffer.alloc(0);
  function settle(error,result) {
    const waiter=waiting;
    waiting=null;
    if(!waiter) return;
    clearTimeout(waiter.timer);
    if(error) waiter.reject(new Error(error));
    else waiter.resolve(result);
  }
  function abort(reason) {
    if(stopped) return;
    stopped=true;
    settle(reason);
    child.kill();
  }
  child.stdout.on('data',chunk=>{
    for(let start=0; !stopped && start<chunk.length;){
      const end=chunk.indexOf(10,start), piece=chunk.subarray(start,end<0?chunk.length:end);
      if(buffer.length+piece.length>limit) return abort('Fixture stdout exceeds frame limit');
      buffer=Buffer.concat([buffer,piece]);
      if(end<0) return;
      const line=buffer.toString('utf8');
      buffer=Buffer.alloc(0);
      start=end+1;
      if(!line.startsWith('PRISME_WIRE ')) continue;
      try {
        const result=JSON.parse(line.slice(12));
        replies++;
        settle(null,result);
      } catch { abort('Invalid fixture reply'); }
    }
  });
  child.stdout.on('error',()=>abort('Fixture stdout closed'));
  child.stdin.on('error',()=>abort('Fixture stdin closed'));
  child.once('error',()=>{stopped=true;settle('Fixture start failed');});
  child.once('exit',()=>{stopped=true;settle('Fixture exited');});
  function call(args) {
    if(waiting || stopped) return Promise.reject(new Error('Fixture busy or stopped'));
    const frame=JSON.stringify(args)+'\n';
    if(Buffer.byteLength(frame)>limit) return Promise.reject(new Error('Fixture input exceeds frame limit'));
    return new Promise((resolve,reject)=>{
      waiting={resolve,reject,timer:setTimeout(()=>abort('Fixture timeout'),2000)};
      child.stdin.write(frame);
    });
  }
  return {
    port:()=>call({op:'port'}),
    issue:()=>call({op:'issue'}),
    approve:code=>call({op:'approve',code}),
    revoke:()=>call({op:'revoke'}),
    handle:({method,path,headers,body})=>call({op:'request',method,path,headers,body}),
    replies:()=>replies,
    async close() {
      stopped=true;
      child.stdin.end();
      const timer=setTimeout(()=>child.kill(),1500);
      try {return (await exited)===0;} finally {clearTimeout(timer);}
    },
  };
}

export function nativeLab(executable,origin) {
  return superviseFixture(spawn(executable,['--enable-mock',origin],{env:{SystemRoot:process.env.SystemRoot},
    stdio:['pipe','pipe','ignore'],windowsHide:true}));
}

export function rustFixture(executable,origin) {
  return superviseFixture(spawn(executable,['--ignored','--exact','mobile_pairing::wire_fixture::rust_tls_worker',
    '--nocapture','--quiet','--test-threads=1'],{env:{SystemRoot:process.env.SystemRoot,PRISME_MOBILE_RUST_ORIGIN:origin},
    stdio:['pipe','pipe','ignore'],windowsHide:true}));
}
