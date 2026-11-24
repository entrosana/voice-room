// Voice Room service worker. Three jobs:
//  1. make the page installable as an app (desktop, Android, iPhone);
//  2. show "someone joined" notifications (push handlers, added with notify.php);
//  3. since 2026-11-24, calls (CALLS.md): a ring with Answer and Decline, "Missed call from <name>", and
//     "<name> wants to add you as a contact". A page of this site that is open gets each of them too.
// It deliberately caches almost nothing: a voice room is useless offline, and
// a cached old app.js is worse than a slow one. Only the page itself is kept,
// so an installed app opens to its screen even on a bad connection.
const CACHE = 'voice-room-shell-v1';

self.addEventListener('install', (event) => {
  event.waitUntil(caches.open(CACHE).then((c) => c.add('/')).catch(() => {}).then(() => self.skipWaiting()));
});

self.addEventListener('activate', (event) => {
  event.waitUntil(
    caches.keys()
      .then((keys) => Promise.all(keys.filter((k) => k !== CACHE).map((k) => caches.delete(k))))
      .then(() => self.clients.claim()),
  );
});

const pages = () => self.clients.matchAll({ type: 'window', includeUncontrolled: true })
  .then((ws) => ws.filter((w) => new URL(w.url).origin === self.location.origin));
const tell = (ws, msg) => ws.forEach((w) => { try { w.postMessage(msg); } catch (_) { /* gone */ } });
const sleep = (ms) => new Promise((res) => setTimeout(res, ms));
const ICON = { icon: '/icon-192.png', badge: '/icon-192.png' };
// a page of this site in front, on screen: it shows a call itself, no second one from the system
function inFront(ws) { return ws.some((w) => w.focused && w.visibilityState === 'visible'); }

// Every push arrives encrypted for this browser (notify.php) and is decrypted by the browser before it gets here.
self.addEventListener('push', (event) => {
  let m = {};
  try { m = event.data ? event.data.json() : {}; } catch (_) { /* show a generic one */ }
  event.waitUntil(onPush(m));
});

async function onPush(m) {
  const ws = await pages();
  const seen = inFront(ws);
  if (m.type === 'call') {
    tell(ws, { type: 'vr-call', d: m });
    if (seen) return;
    await self.registration.showNotification(m.title || 'Voice Room call', Object.assign({
      body: typeof m.body === 'string' ? m.body : '',
      tag: m.tag || `voice-room-call-${m.call}`,
      renotify: true,
      requireInteraction: true,   // a ring stays up until it is answered, declined or over
      actions: [{ action: 'answer', title: 'Answer' }, { action: 'decline', title: 'Decline' }],
      data: { type: 'call', call: m.call, url: m.url || '/' },
    }, ICON));
    // An answer or a "no" on another device sends browsers nothing (each push must show something), so the
    // ring closes at its own end time if it is still up then. A missed one is replaced before that by
    // "Missed call from …" (call_end), which has the same tag and is not a ring.
    const wait = (Number(m.until) || 0) * 1000 - Date.now();
    if (wait > 0) {
      await sleep(Math.min(wait, 40000) + 1500);
      await closeRing(m.tag || `voice-room-call-${m.call}`, m.call);
    }
    return;
  }
  if (m.type === 'call_end') {   // missed, or hung up while it rang (answered and declined send none here)
    tell(ws, { type: 'vr-call-end', d: m });
    if (seen) { await closeRing(m.tag || `voice-room-call-${m.call}`, m.call); return; }   // the page says it
    await self.registration.showNotification(m.title || 'Missed call', Object.assign({
      body: typeof m.body === 'string' ? m.body : '',
      tag: m.tag || `voice-room-call-${m.call}`,
      renotify: false,
      silent: true,
      data: { type: 'missed', url: '/' },
    }, ICON));
    return;
  }
  if (m.type === 'contact') {
    tell(ws, { type: 'vr-contact' });
    await self.registration.showNotification(m.title || 'Voice Room', Object.assign({
      body: typeof m.body === 'string' ? m.body : '',
      tag: m.tag || 'voice-room-contact',
      data: { type: 'contact', url: '/#show=contacts' },
    }, ICON));
    return;
  }
  // "Someone joined" (and the first note of a new subscription)
  await self.registration.showNotification(m.title || 'Voice Room', Object.assign({
    body: typeof m.body === 'string' ? m.body : 'Someone joined the room.',   // "<name> Joined" comes with an empty body on purpose
    tag: m.tag || 'voice-room-join',
    renotify: !m.quiet,
    silent: !!m.quiet,   // you are in that room yourself: the page plays its plop, the note stays quiet
    data: { url: m.url || '/' },
  }, ICON));
}

async function closeRing(tag, call) {
  const ns = await self.registration.getNotifications({ tag });
  for (const n of ns) if (n.data && n.data.type === 'call' && n.data.call === call) n.close();
}

self.addEventListener('notificationclick', (event) => {
  const n = event.notification;
  const d = n.data || {};
  n.close();
  event.waitUntil(onClick(d, event.action));
});

async function onClick(d, action) {
  const ws = await pages();
  const win = ws.find((w) => 'focus' in w);
  if (d.type === 'call' && d.call) {
    const act = action === 'answer' ? 'answer' : action === 'decline' ? 'decline' : 'open';
    if (act === 'decline') {   // no need to bring anything up: the open page, or join.php directly, says no
      if (win) { tell([win], { type: 'vr-call-action', call: d.call, act }); return; }
      const acct = await savedAccount();
      if (acct) {
        const r = await fetch('/join.php', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify(Object.assign({ call: 'decline', id: d.call }, acct)),
          credentials: 'same-origin',
          cache: 'no-store',
        }).catch(() => null);
        if (r && r.ok) return;
      }
      await self.clients.openWindow(`/#call=${encodeURIComponent(d.call)}&act=decline`);
      return;
    }
    if (win) {
      tell([win], { type: 'vr-call-action', call: d.call, act });
      try { await win.focus(); } catch (_) { /* not allowed any more: the page has the message anyway */ }
      return;
    }
    await self.clients.openWindow(`/#call=${encodeURIComponent(d.call)}${act === 'answer' ? '&act=answer' : ''}`);
    return;
  }
  if (win) {
    if (d.type === 'contact') tell([win], { type: 'vr-show', what: 'contacts' });
    try { await win.focus(); } catch (_) { /* not allowed any more */ }
    return;
  }
  await self.clients.openWindow(new URL(d.url || '/', self.location.origin).href);
}

// The account that declines a call from its note when no page is open: app.js keeps it in IndexedDB while a
// login is remembered on this device ({login} or {owner: true}, the owner's cookie goes with the request).
function savedAccount() {
  return new Promise((resolve) => {
    try {
      const rq = indexedDB.open('voice-room', 1);
      rq.onupgradeneeded = () => rq.result.createObjectStore('kv');
      rq.onerror = () => resolve(null);
      rq.onsuccess = () => {
        const db = rq.result;
        try {
          const g = db.transaction('kv', 'readonly').objectStore('kv').get('acct');
          g.onsuccess = () => { db.close(); resolve(g.result || null); };
          g.onerror = () => { db.close(); resolve(null); };
        } catch (_) { db.close(); resolve(null); }
      };
    } catch (_) { resolve(null); }
  });
}

self.addEventListener('fetch', (event) => {
  const req = event.request;
  if (req.method !== 'GET' || req.mode !== 'navigate') return;   // everything else: plain network
  const url = new URL(req.url);
  if (url.origin !== self.location.origin || url.pathname !== '/') return;
  event.respondWith(
    fetch(req)
      .then((res) => {
        if (res.ok) {
          const copy = res.clone();   // clone now: the browser consumes res right after
          caches.open(CACHE).then((c) => c.put('/', copy));
        }
        return res;
      })
      .catch(() => caches.match('/')),
  );
});
