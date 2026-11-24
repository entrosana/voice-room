// Owner link: https://voice.entrosana.com/owner#k=...  The key is in the
// #fragment, which browsers never send to the server (so it is in no log);
// this posts it once, the server signs this browser in with no time limit, and the page
// reloads without the key in the address bar.
(() => {
  const m = /(?:^#|&)k=([A-Za-z0-9_-]{20,64})/.exec(location.hash);
  if (!m) return;
  history.replaceState(null, '', location.pathname);
  const note = document.getElementById('linkMsg');
  const say = (t) => { if (note) { note.hidden = false; note.textContent = t; } };
  say('Signing in…');
  fetch('owner', {
    method: 'POST',
    headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
    body: 'action=keylogin&key=' + encodeURIComponent(m[1]),
    credentials: 'same-origin',
    cache: 'no-store',
  }).then((r) => {
    if (r.status === 204) location.replace('owner');
    else say(r.status === 429 ? 'Too many attempts. Try again in 15 minutes.' : 'This owner link does not work (any more). Use the owner password.');
  }).catch(() => say('No connection to the server.'));
})();

// End-to-end encrypted rooms (owner, 2026-11-12): the password is turned into a proof here, in this
// browser, the way the room page does it for private rooms (lib.php ROOMS_FILE). Only a random salt,
// the rounds and the proof are sent; the password field is emptied and unnamed before sending. The
// "End-to-end encrypted" boxes only appear once this script runs, so without it nothing can be sent
// with the box ticked.
(() => {
  if (!window.crypto || !crypto.subtle) return;
  const ITER = 310000;   // lib.php PRIVATE_ITER
  const utf8 = new TextEncoder();
  const b64u = (buf) => btoa(String.fromCharCode(...new Uint8Array(buf))).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
  async function proof(password, salt) {
    const c = crypto.subtle;
    const base = await c.importKey('raw', utf8.encode(password), 'PBKDF2', false, ['deriveBits']);
    const master = await c.deriveBits({ name: 'PBKDF2', hash: 'SHA-256', salt: utf8.encode('voice-room-private|' + salt), iterations: ITER }, base, 256);
    const mk = await c.importKey('raw', master, { name: 'HMAC', hash: 'SHA-256' }, false, ['sign']);
    return b64u(await c.sign('HMAC', mk, utf8.encode('auth')));
  }
  for (const f of document.querySelectorAll('form.pwform')) {
    const opt = f.querySelector('.e2ee-opt');
    if (!opt) continue;
    opt.hidden = false;
    f.addEventListener('submit', async (ev) => {
      const box = f.querySelector('input[name="e2ee"]');
      const pwIn = f.querySelector('input[name="password"]');
      if (!box || !box.checked || !pwIn) return;   // a normal password: the server hashes it
      ev.preventDefault();
      if (!pwIn.value) { pwIn.focus(); return; }   // encryption needs a password
      const btn = f.querySelector('button[type="submit"]');
      if (btn) btn.disabled = true;
      const salt = b64u(crypto.getRandomValues(new Uint8Array(16)));
      f.querySelector('input[name="salt"]').value = salt;
      f.querySelector('input[name="iter"]').value = String(ITER);
      f.querySelector('input[name="auth"]').value = await proof(pwIn.value, salt);
      pwIn.value = '';
      pwIn.removeAttribute('name');   // the password itself is never sent
      f.submit();
    });
  }
})();

// "Calls ring here" for the owner in this browser (CALLS.md; owner 2026-11-24: «I said the switch should be only on
// the page where account is modified»; an individual login has it under "Name and password" on the room page).
// The same setting (voice.calls) and the same push subscription as the room page (app.js pushApply: notify.php keeps
// one per browser, with join notes and calls), made with the owner's own proof (join.php "listen" with the owner
// sign-in). While the room page is open, it rings there itself. Not in the Android app: the app has its own switch
// above this page.
(() => {
  const box = document.getElementById('ownerCalls');
  if (!box || /VoiceRoom-Android\//.test(navigator.userAgent)) return;
  const $ = (id) => document.getElementById(id);
  const kv = (get) => ({
    get(k) { try { return get().getItem(k); } catch (_) { return null; } },
    set(k, v) { try { get().setItem(k, v); } catch (_) { /* fine */ } },
    del(k) { try { get().removeItem(k); } catch (_) { /* fine */ } },
  });
  const store = kv(() => localStorage);
  const session = kv(() => sessionStorage);
  const login = store.get('voice.login') || session.get('voice.login');
  box.hidden = false;
  if (login && login !== 'owner') {   // the room page is logged in with an individual login here: calls here are that account's
    $('oCallsBtn').hidden = true;
    $('oCInfo').textContent = 'In this browser the room page is logged in with an individual login, so calls here ring for that account. Its switch is under “Name and password” there.';
    return;
  }
  const canPush = 'serviceWorker' in navigator && 'PushManager' in window && 'Notification' in window;
  const standalone = window.matchMedia('(display-mode: standalone)').matches || navigator.standalone === true;
  const iOS = /iPad|iPhone|iPod/.test(navigator.userAgent) || (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1);
  const callsOn = () => store.get('voice.calls') !== '0';   // on unless switched off on this device
  const joinsOn = () => store.get('voice.joins') === '1';
  let device = store.get('voice.device');
  if (!device) {
    device = Array.from(crypto.getRandomValues(new Uint8Array(12)), (b) => b.toString(16).padStart(2, '0')).join('');
    store.set('voice.device', device);
  }
  const part = (g) => JSON.parse(atob(String(g || '').split('.')[0].replace(/-/g, '+').replace(/_/g, '/')));
  const grantWho = (g) => { try { return String(part(g).p || ''); } catch (_) { return ''; } };
  const grantDays = (g) => { try { return (Date.now() / 1000 - (part(g).t || 0)) / 86400; } catch (_) { return 99; } };
  const bytes = (s) => {
    const raw = atob(s.replace(/-/g, '+').replace(/_/g, '/') + '='.repeat((4 - (s.length % 4)) % 4));
    return Uint8Array.from(raw, (c) => c.charCodeAt(0));
  };
  async function post(url, body) {
    const r = await fetch(url, {
      method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body), cache: 'no-store', credentials: 'same-origin',
    });
    return [r, await r.json().catch(() => ({}))];
  }
  async function ownerGrant() {   // kept like the room page keeps the owner's (app.js listenGrant)
    const have = login === 'owner' ? store.get('voice.listen') : null;
    if (have && grantDays(have) < 20) return have;
    const [r, j] = await post('join.php', { owner: true, listen: true, device });
    if (!r.ok || !j.grant) return null;
    if (login === 'owner') store.set('voice.listen', j.grant);
    if (j.vapid) store.set('voice.vapid', j.vapid);
    return j.grant;
  }
  async function registration() {
    try { return (await navigator.serviceWorker.getRegistration()) || (await navigator.serviceWorker.register('sw.js')); } catch (_) { return null; }
  }
  // app.js pushApply, for the owner: subscribed (or its choices updated) while join notes or calls are on, gone when both are off
  async function apply() {
    if (!canPush || window.voiceRoomTray || Notification.permission !== 'granted') return;
    const joins = joinsOn();
    const calls = callsOn();
    const sid = store.get('voice.notify');
    const reg = await registration();
    if (!reg) return;
    const sub = sid ? await reg.pushManager.getSubscription().catch(() => null) : null;
    const g = await ownerGrant();
    const any = g || store.get('voice.grant');   // update and unsubscribe take any proof of this device
    if (!joins && !calls) {
      if (sid) {
        if (sub) await sub.unsubscribe().catch(() => {});
        if (any) await post('notify.php', { action: 'unsubscribe', grant: any, sid }).catch(() => {});
        for (const k of ['voice.notify', 'voice.pushFor', 'voice.pushFlags']) store.del(k);
      }
      return;
    }
    const flags = (joins ? 'j' : '') + (calls ? 'c' : '');
    if (sid && sub && (!g || grantWho(g) === store.get('voice.pushFor'))) {
      if (store.get('voice.pushFlags') === flags) return;
      const [r, j] = await post('notify.php', { action: 'update', grant: any, sid, joins, calls });
      if (r.ok && j.ok) { store.set('voice.pushFlags', flags); return; }
      if (!g) return;
    }
    if (!g) return;
    const key = store.get('voice.vapid');
    if (!key) return;
    const ready = await navigator.serviceWorker.ready;
    const fresh = (await ready.pushManager.getSubscription())
      || await ready.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: bytes(key) });
    const [r, j] = await post('notify.php', { action: 'subscribe', grant: g, subscription: fresh.toJSON(), joins, calls });
    if (!r.ok || !j.sid) throw new Error(j.error || String(r.status));
    store.set('voice.notify', j.sid);
    store.set('voice.pushFor', grantWho(g));
    store.set('voice.pushFlags', flags);
  }
  let queue = Promise.resolve();
  const sync = () => (queue = queue.then(apply).catch(() => { /* render shows how it is */ }));
  function render() {   // the room page's texts (app.js renderCallsRow)
    const on = callsOn();
    $('oCallsBtn').setAttribute('aria-checked', String(on));
    let text;
    let allow = false;
    if (!on) text = "Calls to you don't ring on this device.";
    else if (window.voiceRoomTray) text = 'Calls to you ring here while the app is running.';
    else if (!canPush) {
      text = iOS && !standalone ? 'Calls ring while the room page is open. To ring when it is closed, install it: Share > Add to Home Screen.'
        : 'Calls ring while the room page is open.';
    } else if (Notification.permission === 'denied') {
      text = 'Calls ring while the room page is open. Notifications are blocked for this site, so not when it is closed.';
    } else if (Notification.permission !== 'granted') {
      text = 'Calls ring while the room page is open. To ring when it is closed too:';
      allow = true;
    } else {
      text = (store.get('voice.pushFlags') || '').includes('c') && store.get('voice.notify')
        ? 'Calls to you ring on this device, also when the room page is closed.' : 'Calls ring while the room page is open.';
    }
    $('oCInfo').textContent = text;
    $('oCallsAllow').hidden = !allow;
  }
  $('oCallsBtn').addEventListener('click', async () => {
    const btn = $('oCallsBtn');
    btn.disabled = true;
    const turnOn = !callsOn();
    store.set('voice.calls', turnOn ? '1' : '0');
    render();
    if (turnOn && canPush && !window.voiceRoomTray && Notification.permission === 'default') {
      try { await Notification.requestPermission(); } catch (_) { /* stays as it is */ }
    }
    await sync();
    btn.disabled = false;
    render();
  });
  $('oCallsAllow').addEventListener('click', async () => {
    try { await Notification.requestPermission(); } catch (_) { /* stays as it is */ }
    await sync();
    render();
  });
  window.addEventListener('storage', (e) => { if (!e.key || e.key.startsWith('voice.')) render(); });   // the room page in another tab
  render();
  sync().then(render);
})();
