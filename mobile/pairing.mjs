import {createTestPc, extractInvite} from './pairing-fixture.mjs';

const copy = {
  idle: 'Create a test invitation in Simulated PC.',
  asleep: 'Wake the PC and keep Prisme open.',
  'no-tailnet': 'Connect both devices to the same private Tailscale network.',
  invited: 'Test invitation created. It expires in 2 minutes.',
  pending: 'Waiting for approval on the simulated PC.',
  paired: 'Read-only test access. Status and effects only.',
  declined: 'The test request was declined. Create a new invitation to retry.',
  expired: 'The test invitation expired. Create a new one.',
  'session-expired': 'Read-only test access expired. Create a new invitation.',
  revoked: 'Test access was revoked. Create a new invitation to reconnect.',
};

export function mountPairing(dialog, onOpen) {
  const $ = id => dialog.querySelector('#' + id);
  const awake = $('pc-awake'), tailnet = $('tailscale'), invite = $('invite');
  const result = $('pair-result'), code = $('pair-code'), host = $('pair-pc'), compare = $('compare');
  let testPc, invalid = false, mismatch = false, timer;

  function showPairing(show) {
    $('overview').hidden = show;
    $('pairing').hidden = !show;
    $('details').textContent = show ? 'Private pairing' : 'Local preview';
    if (show) $('details').focus();
  }

  function sync(focus = false) {
    if (!testPc) return;
    clearTimeout(timer);
    let phase = testPc.current();
    const reply = phase === 'paired' ? testPc.request('status') : phase === 'pending' ? testPc.request('confirm') : null;
    if (reply?.status === 401) phase = testPc.current();
    const pending = phase === 'pending', paired = phase === 'paired';
    const noPc = phase === 'asleep' || phase === 'no-tailnet';
    if (noPc || phase === 'expired') {
      invalid = false;
      invite.value = '';
    }
    const message = invalid ? 'This test invitation is not valid. Check it or create a new one.' : copy[phase];
    result.dataset.phase = invalid ? 'invalid' : phase;
    if (result.textContent !== message) result.textContent = message;
    invite.setAttribute('aria-invalid', String(invalid));
    $('issue').hidden = pending || paired;
    $('issue').disabled = noPc;
    $('expire').hidden = phase !== 'invited' && !pending && !paired;
    $('expire').textContent = paired ? 'Expire test session' : 'Expire test invitation';
    $('pair-approval').hidden = $('decline').hidden = !pending;
    if (!pending) { mismatch = false; compare.value = ''; }
    $('compare-error').hidden = !mismatch;
    compare.setAttribute('aria-invalid', String(mismatch));
    $('revoke').hidden = !paired;
    $('pair-form').hidden = pending || paired;
    invite.disabled = $('pair-form').querySelector('button').disabled = noPc;
    code.hidden = !pending && !paired;
    code.textContent = pending ? 'Match this request code: ' + reply.body.code : paired && reply.body.source === 'mock'
      ? 'Test PC · ' + reply.body.status.brightness + '% brightness' : '';
    const until = testPc.deadline();
    if (until) timer = setTimeout(sync, Math.max(0, until - performance.now()));
    if (focus) result.focus();
  }

  function start(scanned = null) {
    resetTest();
    testPc = createTestPc();
    awake.checked = tailnet.checked = host.open = true;
    $('pair-test').hidden = false;
    $('pair-guide').hidden = $('pair-start').hidden = true;
    invite.value = scanned || '';
    sync();
    (scanned ? invite : $('issue')).focus();
  }

  $('pair-open').onclick = () => showPairing(true);
  $('pair-start').onclick = () => start();
  awake.onchange = tailnet.onchange = () => {
    testPc.setReady(awake.checked, tailnet.checked);
    invalid = false;
    sync();
  };
  $('issue').onclick = () => {
    const value = testPc.issue();
    if (!value) return;
    invalid = false;
    invite.value = value;
    sync();
    invite.focus();
  };
  invite.oninput = () => { if (invalid) { invalid = false; sync(); } };
  $('pair-form').onsubmit = event => {
    event.preventDefault();
    const value = extractInvite(invite.value, location.href);
    invite.value = '';
    invalid = !value || testPc.request('claim', {invite:value}).status !== 202;
    sync(!invalid);
    if (invalid) invite.focus();
  };
  compare.oninput = () => { if (mismatch) { mismatch = false; sync(); } };
  $('pair-approval').onsubmit = event => {
    event.preventDefault();
    const allowed = testPc.approve(compare.value);
    compare.value = '';
    if (allowed) testPc.request('confirm'); // Trade the pending response once, then read status.
    mismatch = !allowed && testPc.current() === 'pending';
    sync(!mismatch);
    if (mismatch) compare.focus();
  };
  $('decline').onclick = () => { testPc.deny(); sync(true); };
  $('expire').onclick = () => { testPc.expire(); invalid = false; sync(true); };
  $('revoke').onclick = () => { testPc.revoke(); sync(true); };
  document.addEventListener('visibilitychange', () => { if (!document.hidden) sync(); });
  function resetTest() {
    clearTimeout(timer);
    invite.value = compare.value = code.textContent = '';
    testPc = undefined;
    invalid = mismatch = false;
    $('scan-error').hidden = true;
    $('pair-test').hidden = true;
    $('pair-guide').hidden = $('pair-start').hidden = false;
  }
  dialog.addEventListener('close', () => {
    resetTest();
    showPairing(false);
  });

  // iPhone Camera opens the URL; JavaScript never requests camera access.
  function openInvitation() {
    const url = new URL(location.href);
    if (!url.hash.startsWith('#invite=')) return;
    const scanned = extractInvite(url.href, url.href);
    url.hash = '';
    history.replaceState(history.state, '', url);
    if (!dialog.open) {
      dialog.showModal();
      onOpen();
    }
    showPairing(true);
    if (scanned) start(scanned);
    else {
      resetTest();
      $('scan-error').hidden = false;
    }
  }
  addEventListener('hashchange', openInvitation);
  openInvitation();
}
