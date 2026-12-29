// Test-only: exchange objects in process. Never call fetch or open a socket.
import {createHash, randomBytes, randomInt, timingSafeEqual} from 'node:crypto';
import {demo} from '../../../mobile/contract/index.mjs';

const prefix = '/api/mobile/token-lab/v1/';
const actions = ['claim', 'confirm', 'status'];
const inviteTtl = 120_000;
const sessionTtl = 600_000;
const hex = value => typeof value === 'string' && value.length === 64 && /^[a-f0-9]+$/.test(value);
const baseHeaders = Object.freeze({
  'content-type':'application/json', 'cache-control':'no-store', 'cross-origin-resource-policy':'same-origin',
  'referrer-policy':'no-referrer', 'x-content-type-options':'nosniff',
});
const response = (status, state, data = {}, token) => ({
  status, headers: token ? {...baseHeaders, 'prisme-token':token} : baseHeaders,
  body: {version:1, state, ...data},
});
const refused = status => response(status, status === 401 ? 'unpaired' : 'unavailable');
const mock = {source:'mock', status:demo.status};

function httpsOrigin(value) {
  try {
    const url = new URL(value);
    return value === url.origin && url.protocol === 'https:' &&
      /^(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.){2}ts\.net$/.test(url.hostname) ? url : null;
  } catch { return null; }
}

function buildRequest(origin, action, value) {
  if (!actions.includes(action) || !hex(value)) return null;
  const headers = {'Content-Type':'application/json'};
  if (action !== 'claim') headers.Authorization = 'Bearer ' + value;
  return new Request(origin + prefix + action, {
    // Omit Referer without asking Fetch to serialize Origin as null on a POST.
    method:'POST', mode:'same-origin', credentials:'omit', redirect:'error', referrer:'',
    referrerPolicy:'same-origin', cache:'no-store', headers, body:action === 'claim' ? JSON.stringify({invite:value}) : '{}',
  });
}

function checkedHeaders(entries) {
  if (!Array.isArray(entries) || entries.length > 64) return null;
  const headers = new Map();
  let bytes = 0;
  for (const entry of entries) {
    if (!Array.isArray(entry) || entry.length !== 2) return null;
    const [name, value] = entry;
    if (typeof name !== 'string' || !name.length || typeof value !== 'string' || name.length > 128 ||
      value.length > 8192 || /[^a-z0-9-]/i.test(name) || /[\r\n\0]/.test(value)) return null;
    bytes += Buffer.byteLength(name) + Buffer.byteLength(value);
    if (bytes > 16_384) return null;
    const lower = name.toLowerCase();
    headers.set(lower, headers.has(lower) ? null : value);
  }
  return headers;
}

export function createTokenLab(policy, now = () => performance.now()) {
  const origin = httpsOrigin(policy?.origin);
  const publicOrigins = policy?.publicOrigins;
  if (!origin || !Array.isArray(publicOrigins) ||
      publicOrigins.some(value => !httpsOrigin(value) || value === origin.origin)) return null;
  let slot = null;
  const digest = value => createHash('sha256').update(origin.origin).update('\0').update(value).digest();
  const matches = value => slot && hex(value) && timingSafeEqual(slot.hash,digest(value));
  function expire() {
    if (slot && now() >= slot.until) slot = null;
  }
  function mint(phase, ttl, data = {}) {
    const value = randomBytes(32).toString('hex');
    if (matches(value)) return null;
    slot = {phase, hash:digest(value), until:now()+ttl, ...data};
    return value;
  }
  function handle(request) {
    const headers = checkedHeaders(request?.headers);
    if (!headers || request.peer !== '127.0.0.1' || headers.get('origin') !== origin.origin ||
        headers.get('host') !== origin.host || headers.has('cookie')) return refused(403);
    if (request.method !== 'POST') return refused(405);
    const action = actions.find(name => request.path === prefix + name);
    if (!action) return refused(404);
    if (headers.get('content-type') !== 'application/json' ||
        typeof request.body !== 'string' || Buffer.byteLength(request.body) > 96) return refused(400);

    // Neither allowed object has a legal literal comma, even in its strings.
    // Refuse member separators before JSON.parse can collapse duplicate names.
    if (request.body.includes(',')) return refused(400);
    let body;
    try { body = JSON.parse(request.body); } catch { return refused(400); }
    if (!body || typeof body !== 'object' || Array.isArray(body)) return refused(400);

    expire();
    if (action === 'claim') {
      const {invite} = body;
      if (headers.has('authorization') || !Object.hasOwn(body,'invite') || typeof invite !== 'string') return refused(400);
      if (slot?.phase !== 'invited' || !matches(invite)) return refused(401);
      const code = String(randomInt(1_000_000)).padStart(6,'0');
      const pending = mint('pending',inviteTtl,{code,failures:0});
      return pending ? response(202,'pending',{code},pending) : refused(503);
    }
    if (Object.keys(body).length !== 0) return refused(400);
    const bearer = headers.get('authorization');
    if (!bearer?.startsWith('Bearer ') || !matches(bearer.slice(7))) return refused(401);
    if (action === 'status' && slot.phase === 'active') return response(200,'paired',mock);
    if (action !== 'confirm') return refused(401);
    if (slot.phase === 'pending') return response(202,'pending',{code:slot.code});
    if (slot.phase !== 'approved') return refused(401);
    const active = mint('active',sessionTtl);
    return active ? response(200,'paired',mock,active) : refused(503);
  }
  return {
    issue() { expire(); return slot ? null : mint('invited',inviteTtl); },
    approve(code) {
      expire();
      if (slot?.phase !== 'pending') return false;
      if (code === slot.code) { slot.phase = 'approved'; return true; }
      if (++slot.failures === 3) slot = null;
      return false;
    },
    revoke() { slot = null; },
    buildRequest: buildRequest.bind(null,origin.origin),
    handle,
  };
}
