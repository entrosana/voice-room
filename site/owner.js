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
