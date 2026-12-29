// In-memory walkthrough. These are fixture responses, not a security boundary or a client.
import {demo} from './contract/index.mjs';
export const invitePattern = /^[0-9a-f]{64}$/;
const ttl = 120_000;
const sessionTtl = 3_600_000;
const payload = (status, state, extra = {}) => ({status, body:{version:1, state, ...extra}});
export function createTestPc(now = () => performance.now()) {
  let awake = true, tailnet = true, state = 'idle', invite, code, expires = 0, mistakes = 0;
  function clear(next) {
    state = next;
    invite = code = undefined;
    expires = mistakes = 0;
  }
  function current() {
    if (expires && now() >= expires) clear(state === 'paired' ? 'session-expired' : 'expired');
    return !awake ? 'asleep' : !tailnet ? 'no-tailnet' : state;
  }
  function issue() {
    if (['asleep','no-tailnet','pending','approved','paired'].includes(current())) return null;
    clear('invited');
    invite = Array.from(crypto.getRandomValues(new Uint8Array(32)), n => n.toString(16).padStart(2, '0')).join('');
    expires = now() + ttl;
    return invite;
  }
  const paired = () => payload(200, 'paired', {source:'mock', status:demo.status});
  return {
    issue, current,
    deadline: () => expires,
    setReady(pcAwake, tailscaleAvailable) {
      awake = pcAwake;
      tailnet = tailscaleAvailable;
      if (!awake || !tailnet) clear('idle');
    },
    request(operation, body = {}) {
      if (!awake || !tailnet) return payload(404, 'unavailable');
      const phase = current();
      if (operation === 'claim') {
        if (phase !== 'invited' || body.invite !== invite) return payload(401, 'unpaired');
        invite = undefined;
        state = 'pending';
        expires = now() + ttl;
        code = String(crypto.getRandomValues(new Uint32Array(1))[0] % 1_000_000).padStart(6, '0');
        return payload(202, state, {code});
      }
      if (operation === 'confirm') {
        if (phase === 'pending') return payload(202, phase, {code});
        if (phase === 'approved') {
          clear('paired');
          expires = now() + sessionTtl;
          return paired();
        }
      } else if (operation === 'status') {
        if (phase === 'paired') return paired();
      } else return payload(404, 'unavailable');
      return payload(401, 'unpaired');
    },
    approve(comparison) {
      if (current() !== 'pending') return false;
      if (comparison === code) { state = 'approved'; return true; }
      if (++mistakes >= 3) clear('declined');
      return false;
    },
    deny() { if (current() === 'pending') clear('declined'); },
    expire() {
      const phase = current();
      if (['invited','pending','approved','paired'].includes(phase)) clear(phase === 'paired' ? 'session-expired' : 'expired');
    },
    revoke() { if (current() === 'paired') clear('revoked'); },
  };
}

export function extractInvite(input, pageUrl) {
  if (typeof input !== 'string' || input.length > 2048) return null;
  const value = input.trim();
  if (invitePattern.test(value)) return value;
  try {
    const url = new URL(value), page = new URL(pageUrl);
    const canonical = path => path.replace(/\/index\.html$/, '/');
    const secure = url.protocol === 'https:' || (url.protocol === 'http:' && url.hostname === '127.0.0.1');
    if (!secure || url.origin !== page.origin || canonical(url.pathname) !== canonical(page.pathname)
        || url.search || url.username || url.password) return null;
    return /^#invite=([0-9a-f]{64})$/.exec(url.hash)?.[1] ?? null;
  } catch { return null; }
}
