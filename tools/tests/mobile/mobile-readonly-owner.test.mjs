import assert from 'node:assert/strict';
import test from 'node:test';

test('visible owner flow issues once, requires an explicit match, and always closes',async()=>{
  const module=await import('./mobile-readonly-owner.mjs').catch(()=>null);
  assert.ok(typeof module?.runOwner==='function','The offline owner controller must be available');
  const origin='https://mobile.fixture.ts.net:10443';
  const qr=module.navigation(origin,{columns:80,rows:30});
  if(process.env.PRISME_MOBILE_LAB_CHROME)assert.equal(qr.split('\n').length,19);
  for(const wrong of [origin+'/?invite=unsafe',origin+'#unsafe',origin.replace('10443','10000')])
    assert.equal(module.navigation(wrong,{columns:90,rows:40}),'');
  assert.equal(module.navigation(origin,{columns:32,rows:24}),'');
  const invite='a'.repeat(8)+'b'.repeat(8)+'c'.repeat(8)+'d'.repeat(8)+'e'.repeat(8)+'f'.repeat(24);
  for(const [answers,hit,result] of [
    [['','','125480','r',''],true,true],
    [['','','125480','r',new Error('Terminal closed')],true,null],
    [['','','125480','q'],true,true],
    [['','','125481'],true,false],
    [['','','q'],false,false],
    [['q'],false,false],
    [['','q'],false,false],
    [['','',new Error('Terminal closed')],false,null],
  ]) {
    const events=[], prompts=[];
    const lab={port:54321,origin,sessions:()=>1,issue:async()=>{events.push('issue');return invite;},
      approve:async code=>{events.push('approve');return code==='125480';},
      revoke:async()=>{events.push('revoke');},close:async()=>{events.push('close');return true;}};
    let text='';
    const handled=module.runOwner(lab,{
      draw:line=>{text=line;},ask:async (prompt,limit,sessions)=>{
        assert.equal(sessions?.(),events.includes('approve')&&!events.includes('revoke')?1:undefined);
        prompts.push({text,prompt,limit,events:[...events]});
        const next=answers.shift();
        if(next instanceof Error)throw next;
        return next;
      },
    });
    if(result===null)await assert.rejects(handled,/Terminal closed/);
    else assert.equal(await handled,result);
    assert.equal(answers.length,0);
    assert.ok(prompts[0].text.includes(origin),'The owner must have a camera-free way to open the same origin');
    assert.ok(prompts.slice(1).every(({text})=>!text.includes(origin)));
    assert.deepEqual(events.slice(-2),['revoke','close']);
    assert.equal(events.filter(event=>event==='revoke').length,1);
    const hold=prompts.find(({limit})=>limit!==undefined);
    if(prompts.length===5){
      assert.equal(hold?.limit,20000);
      assert.deepEqual(hold.events,['issue','approve','revoke']);
    }else assert.equal(hold,undefined);
    assert.equal(events.filter(e=>e==='issue').length,prompts.length>1?1:0);
    assert.equal(events.includes('approve'),hit);
    assert.equal(prompts.filter(({text})=>text.includes('aaaaaaaabbbbbbbb')).length,0);
    assert.equal(prompts.filter(({text})=>text.includes('aaaaaaaa bbbbbbbb')).length,prompts.length>1?1:0);
    assert.ok(prompts.every(({prompt})=>!prompt.includes(invite)));
  }
});
