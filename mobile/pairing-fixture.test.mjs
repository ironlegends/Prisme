import {test} from 'node:test';
import assert from 'node:assert/strict';
import {createTestPc, extractInvite} from './pairing-fixture.mjs';

test('adhere to the read-only mock contract without retaining or replaying invitations', () => {
  const pc = createTestPc();
  const invite = pc.issue();
  assert.match(invite, /^[a-f0-9]{64}$/);
  assert.equal(pc.request('status').status, 401);
  assert.equal(pc.request('claim', {invite:'invalid'}).status, 401);
  const pending = pc.request('claim', {invite});
  assert.equal(pending.status, 202);
  assert.match(pending.body.code, /^\d{6}$/);
  assert.deepEqual(pc.request('confirm'), pending);
  assert.equal(JSON.stringify(pending).includes(invite), false);
  assert.equal(pc.request('claim', {invite}).status, 401);
  assert.equal(pc.issue(), null);
  assert.equal(pc.approve(''), false);
  assert.equal(pc.approve(pending.body.code), true);
  assert.equal(pc.request('status').status, 401);
  assert.equal(pc.request('confirm').status, 200);
  assert.equal(pc.request('confirm').status, 401);
  assert.deepEqual(pc.request('status'), {status:200, body:{
    version:1, state:'paired', source:'mock', status:{scene:1, brightness:65, paused:false}
  }});
  assert.equal(pc.request('control', {level:0}).status, 404);
  pc.revoke();
  assert.equal(pc.current(), 'revoked');
  assert.equal(pc.request('confirm').status, 401);
  assert.equal(pc.request('claim', {invite}).status, 401);
});

test('drop expired or interrupted invitations; accept only bounded, exact-origin QR links', () => {
  let clock = 1;
  const pc = createTestPc(() => clock);
  const invite = pc.issue();
  clock += 119_999;
  const waiting = pc.request('claim', {invite});
  assert.equal(waiting.status, 202);
  assert.equal(pc.deadline(), clock + 120_000);
  clock = pc.deadline();
  assert.equal(pc.approve(waiting.body.code), false);
  assert.equal(pc.current(), 'expired');
  assert.equal(pc.request('confirm').status, 401);
  const later = pc.issue();
  pc.setReady(true, false);
  assert.equal(pc.issue(), null);
  pc.setReady(true, true);
  assert.equal(pc.request('claim', {invite:later}).status, 401);
  const another = pc.request('claim', {invite:pc.issue()});
  const wrong = another.body.code === '000000' ? '000001' : '000000';
  for (let i = 0; i < 3; i++) assert.equal(pc.approve(wrong), false);
  assert.equal(pc.approve(another.body.code), false);
  assert.equal(pc.current(), 'declined');
  const retry = pc.request('claim', {invite:pc.issue()});
  assert.equal(pc.approve(retry.body.code), true);
  assert.equal(pc.request('confirm').status, 200);
  assert.equal(pc.deadline(), clock + 3_600_000);
  clock = pc.deadline();
  assert.equal(pc.request('status').status, 401);
  assert.equal(pc.current(), 'session-expired');
  const root = 'https://prisme.example/mobile/';
  const suffix = '#invite=' + 'a'.repeat(64);
  assert.equal(extractInvite(' https://prisme.example/mobile/index.html' + suffix + ' ', root), 'a'.repeat(64));
  for (const url of [null, 'https://prisme.example.evil/mobile/'+suffix, root+'?x=y'+suffix,
    'https://name@prisme.example/mobile/'+suffix, 'https://prisme.example/other/'+suffix,
    'http://prisme.example/mobile/'+suffix, root+suffix+'&bad=1', '/mobile/'+suffix, 'A'.repeat(64), 'x'.repeat(2049)]) {
    assert.equal(extractInvite(url, root), null);
  }
});
