import test from 'node:test';
import jsonFixture from './mobile-token-json-fixture.json' with {type:'json'};
import assert from 'node:assert/strict';
import {createTokenLab} from './mobile-token-lab.mjs';

const origin = 'https://prisme.token-test.ts.net:8443';
const authority = 'prisme.token-test.ts.net:8443';
const publicOrigin = 'https://prisme.token-test.ts.net:10000';
const config = {origin, publicOrigins: [publicOrigin]};
const route = '/api/mobile/token-lab/v1/';
const token = reply => reply.headers['prisme-token'];
const state = reply => reply.body.state;

function wire(lab, action, secret, options = {}) {
  return lab.handle({
    peer: '127.0.0.1', method: 'POST', path: route + action,
    headers: [['origin', origin], ['host', authority], ['content-type', 'application/json'],
      ...(action === 'claim' || !secret ? [] : [['authorization', 'Bearer ' + secret]])],
    body: action === 'claim' ? JSON.stringify({invite: secret}) : '{}',
    ...options,
  });
}
function enroll(lab) {
  const invite = lab.issue();
  const pending = wire(lab, 'claim', invite);
  assert.equal(pending.status, 202);
  assert.ok(lab.approve(pending.body.code));
  const paired = wire(lab, 'confirm', token(pending));
  assert.equal(paired.status, 200);
  return {invite,pending,paired};
}

test('requires approval and trades the invite and pending token only once', () => {
  const lab = createTokenLab(config);
  assert.ok(lab, 'private origin must be supported');
  const invite = lab.issue();
  for (const body of jsonFixture.badClaim)
    assert.equal(wire(lab,'claim',invite,{body:body.replace('@TOKEN@',invite)}).status,400);
  assert.equal(wire(lab,'claim',invite,{body:jsonFixture.badProof}).status,401);
  const body = jsonFixture.claim.replace('@NIBBLE@',invite.charCodeAt(0).toString(16)).replace('@TAIL@',invite.slice(1));
  const pending = wire(lab,'claim',invite,{body});
  assert.equal(state(pending), 'pending');
  assert.equal(wire(lab, 'claim', invite).status, 401);
  assert.equal(wire(lab, 'status', token(pending)).status, 401);
  assert.equal(wire(lab, 'confirm', token(pending)).status, 202);
  assert.equal(wire(lab, 'approve', token(pending)).status, 404);
  assert.ok(lab.approve(pending.body.code));
  const paired = wire(lab, 'confirm', token(pending));
  assert.equal(paired.status, 200);
  assert.ok(token(paired) && token(paired) !== token(pending) && token(paired) !== invite);
  assert.equal(wire(lab, 'confirm', token(pending)).status, 401);
  for (const body of jsonFixture.badEmpty)
    assert.equal(wire(lab,'status',token(paired),{body}).status,400);
  const mock = wire(lab, 'status', token(paired), {body:jsonFixture.empty});
  assert.deepEqual(mock.body, {version:1, state:'paired', source:'mock',
    status:{scene:1,brightness:65,paused:false}});
  assert.equal(wire(lab, 'brightness', token(paired)).status, 404);
  for (const reply of [pending, paired, mock]) {
    assert.equal(reply.headers['cache-control'], 'no-store');
    assert.ok(!('set-cookie' in reply.headers));
    assert.ok(!JSON.stringify(reply.body).includes(token(paired)));
  }
  assert.ok(!token(mock));
});

test('pins the private origin and port and accepts no cookie or redirect', () => {
  assert.equal(createTokenLab({origin:publicOrigin, publicOrigins:[publicOrigin]}), null);
  assert.equal(createTokenLab({...config, origin:'http://' + authority}), null);
  assert.equal(createTokenLab({...config, origin:origin + '/else'}), null);
  assert.equal(createTokenLab(), null);
  const lab = createTokenLab(config);
  const {paired} = enroll(lab);
  const secret = token(paired);
  const request = lab.buildRequest('status', secret);
  assert.ok(request);
  assert.equal(request.url, origin + route + 'status');
  assert.deepEqual([request.credentials, request.mode, request.redirect, request.cache,
    request.referrerPolicy, request.referrer], ['omit','same-origin','error','no-store','same-origin','']);
  assert.ok(request.headers.get('authorization') === 'Bearer ' + secret);
  assert.ok(!request.headers.has('cookie'));
  assert.ok(lab.buildRequest('//evil.invalid/', secret) === null);

  const headers = [['origin',origin],['host',authority],['content-type','application/json'],
    ['authorization','Bearer ' + secret]];
  assert.equal(lab.handle(null).status,403);
  for (const next of [
    [...headers,null], [...headers,['host\n',authority]],
    [ ['origin', 'null'], ...headers.slice(1)],
    [ ['origin', publicOrigin], ...headers.slice(1)],
    [ headers[0], ['host',new URL(publicOrigin).host], ...headers.slice(2)],
    [...headers,['Origin',origin]], [...headers,['cookie','unrelated=y']],
  ]) assert.equal(wire(lab, 'status', secret, {headers:next}).status, 403);
  assert.equal(wire(lab,'status',secret,{peer:'192.0.2.1',
    headers:[...headers,['x-forwarded-for','127.0.0.1']]}).status,403);
  assert.equal(wire(lab,'status',secret,{headers:[...headers,['Authorization','Bearer ' + secret]]}).status,401);
  assert.equal(wire(lab,'status',null,{path:route+'status?token=ignored'}).status,404);
  assert.equal(wire(lab,'status',secret,{body:'{"data":1}'}).status,400);
  assert.equal(wire(lab,'status',secret).status,200);
});

test('expires invitations and sessions; repeated mismatches and local revocation fail closed', () => {
  let now = 0;
  const lab = createTokenLab(config, () => now);
  const invite = lab.issue();
  now += 120_000;
  assert.equal(wire(lab,'claim',invite).status,401);
  const expired = wire(lab,'claim',lab.issue());
  now += 120_000;
  assert.equal(wire(lab,'confirm',token(expired)).status,401);
  const pending = wire(lab,'claim',lab.issue());
  for(let i=0;i<3;i++) assert.equal(lab.approve('wrong'), false);
  assert.equal(wire(lab,'confirm',token(pending)).status,401);
  const next = enroll(lab);
  now += 600_000;
  assert.equal(wire(lab,'status',token(next.paired)).status,401);
  const current = enroll(lab);
  lab.revoke();
  assert.equal(wire(lab,'status',token(current.paired)).status,401);
});
