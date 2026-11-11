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
