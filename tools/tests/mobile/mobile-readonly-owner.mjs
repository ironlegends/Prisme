// Manually opened by the owner in the local Windows Terminal. Never a web owner API.
import {createHash} from 'node:crypto';
import {readFile,stat} from 'node:fs/promises';
import {createInterface} from 'node:readline/promises';
import {pathToFileURL} from 'node:url';
import {readdirSync,readFileSync} from 'node:fs';
import {createRequire} from 'node:module';
import {dirname,join} from 'node:path';
import {openUiLab,privateOrigin} from './mobile-ui-loopback.mjs';

const nativeSha='671a1048d2eed57f0e97ac3c67c1a9890bce4312d2ab867971c344ea7c7ace17';
const clear='\x1b[2J\x1b[H';

// Optional PC-only navigation, never a bearer, code, fragment or invitation.
// Use the exact bundled npm encoder (qrcode-terminal 0.12.0), not a PATH lookup.
export function navigation(origin,{columns,rows}) {
  if(!privateOrigin(origin))return '';
  try {
    const dir=join(dirname(process.execPath),'node_modules/npm/node_modules/qrcode-terminal/vendor/QRCode');
    const hash=createHash('sha256');
    for(const name of readdirSync(dir).sort())hash.update(name).update(readFileSync(join(dir,name)));
    if(hash.digest('hex')!=='eb64424d9433ad6c27ed7bdbcc01ee6c74e4c705d9c3d3ab08ca3b133dc19b6d')return '';
    const QR=createRequire(import.meta.url)(join(dir,'index.js')), qr=new QR(-1,0);
    qr.addData(origin);qr.make();
    const size=qr.getModuleCount()+8; // Four white cells each side; two rows per terminal line.
    if(!(columns>=Math.max(78,size+1)&&rows>=Math.ceil(size/2)+9+Math.floor((origin.length+31)/columns)))return '';
    const dark=(y,x)=>Number(qr.modules[y-4]?.[x-4]===true);
    return Array.from({length:Math.ceil(size/2)},(_,y)=>'\x1b[38;2;255;255;255;48;2;0;0;0m'+
      Array.from({length:size},(_,x)=>'█▀▄ '[dark(2*y,x)*2+dark(2*y+1,x)]).join('')+'\x1b[0m').join('\n');
  }catch{return '';} // The approved URL still works if npm or the terminal changes.
}

export async function runOwner(lab,{draw,ask,qr=''}) {
  const cancel='\nType q or press Ctrl+C to stop. ';
  let revoked=false;
  try {
    draw('Prisme | Read-only lighting sample\nLocal target port: '+lab.port+
      '\nShare only the port with the operator, never the invitation or code.'+
      (privateOrigin(lab.origin)?'\nPrivate page (after approval): '+lab.origin:'')+
      (qr?'\nOr scan to open the same page:\n'+qr:''));
    if(await ask('\nPress Enter only once the private page is open on your iPhone.'+cancel)!=='')return false;
    {
      const invite=await lab.issue();
      if(typeof invite!=='string'||!/^[a-f0-9]{64}$/.test(invite))return false;
      draw('One-use invitation (120 seconds). Enter on your iPhone:\n'+invite.match(/.{8}/g).join(' '));
      if(await ask('\nPress Enter to hide the invitation.'+cancel)!=='')return false;
    }
    draw('Approve read-only sample access on your PC');
    const code=await ask('\nType the six digits shown on your iPhone, or q to stop: ');
    if(!/^\d{6}$/.test(code)||!await lab.approve(code))return false;
    draw('\nApproved. Tap Check owner approval on your iPhone, then read the sample.');
    const action=await ask('\nType r to revoke and check refusal, or Enter/q to close now. ',undefined,lab.sessions);
    if(action!=='r')return action===''||action==='q';
    await lab.revoke();
    revoked=true;
    draw('Revoked. Tap Read sample status on your iPhone now to check for HTTP 401.');
    const end=await ask('\nPress Enter/q to close. This check closes automatically within 20 seconds. ',20000);
    return end===''||end==='q';
  } finally {
    draw('');
    if(!revoked)try {await lab.revoke();} catch {} // A closing worker cannot retain the session.
    if(!await lab.close())throw new Error('Pilot worker did not close cleanly');
  }
}

async function main(args) {
  const [arm,readOnlyOrigin,executable]=args;
  const {stdin,stdout,env}=process;
  if(args.length!==3||arm!=='--arm-readonly'||process.platform!=='win32'||
      !env.WT_SESSION||!stdin.isTTY||!stdout.isTTY) {
    process.stderr.write('Open this pilot manually in a local Windows Terminal on your PC after approval.\n');
    return 2;
  }
  if((await stat(executable)).size!==1745920||
      createHash('sha256').update(await readFile(executable)).digest('hex')!==nativeSha)
    throw new Error('Unverified lab binary');
  const stop=new AbortController();
  const cancel=()=>stop.abort();
  const timer=setTimeout(cancel,240000);
  const terminal=createInterface({input:stdin,output:stdout,terminal:true,historySize:0});
  terminal.once('SIGINT',cancel);
  terminal.once('close',cancel);
  process.once('SIGTERM',cancel);
  let lab;
  stdout.write('\x1b[?1049h'+clear);
  try {
    const qr=navigation(readOnlyOrigin,stdout);
    lab=await openUiLab({executable,readOnlyOrigin});
    return await runOwner(lab,{qr,
      draw:text=>stdout.write(clear+text+'\n'),
      ask:async(prompt,limit,sessions)=>{
        const short=limit===undefined?null:AbortSignal.timeout(limit);
        const signal=short?AbortSignal.any([stop.signal,short]):stop.signal;
        // Display grants, not online devices. No network poll or extra owner API.
        let shown;
        const count=()=>{
          const n=sessions();
          if(n!==shown)stdout.write('\x1b7\x1b[1;1HActive sample sessions: '+n+'/1\x1b8');
          shown=n;
        };
        const refresh=sessions&&setInterval(count,1000);
        try{if(sessions)count();return await terminal.question(prompt,{signal});}
        catch(error){
          if(short?.aborted&&!stop.signal.aborted)return ''; // Normal end of the witness interval.
          throw error;
        }finally{clearInterval(refresh);}
      },
    })?0:1;
  } finally {
    clearTimeout(timer);
    process.off('SIGTERM',cancel);
    terminal.close();
    stdout.write(clear+'\x1b[?1049l');
    if(lab)await lab.close();
  }
}

if(process.argv[1]&&pathToFileURL(process.argv[1]).href===import.meta.url) {
  try {process.exitCode=await main(process.argv.slice(2));}
  catch {process.stderr.write('Read-only pilot stopped. Do not leave the temporary route open.\n');process.exitCode=1;}
}
