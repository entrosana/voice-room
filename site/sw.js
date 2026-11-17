// Voice Room service worker. Two jobs:
//  1. make the page installable as an app (desktop, Android, iPhone);
//  2. show "someone joined" notifications (push handlers, added with notify.php).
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

// "Someone joined": the payload arrives encrypted for this browser (notify.php)
// and is decrypted by the browser before it gets here.
self.addEventListener('push', (event) => {
  let m = {};
  try { m = event.data ? event.data.json() : {}; } catch (_) { /* show a generic one */ }
  event.waitUntil(self.registration.showNotification(m.title || 'Voice Room', {
    body: typeof m.body === 'string' ? m.body : 'Someone joined the room.',   // "<name> Joined" comes with an empty body on purpose
    tag: m.tag || 'voice-room-join',
    renotify: !m.quiet,
    silent: !!m.quiet,   // you are in that room yourself: the page plays its plop, the note stays quiet
    icon: '/icon-192.png',
    badge: '/icon-192.png',
    data: { url: m.url || '/' },
  }));
});

self.addEventListener('notificationclick', (event) => {
  event.notification.close();
  const url = new URL((event.notification.data && event.notification.data.url) || '/', self.location.origin).href;
  event.waitUntil(self.clients.matchAll({ type: 'window', includeUncontrolled: true }).then((wins) => {
    for (const w of wins) {
      if (new URL(w.url).origin === self.location.origin && 'focus' in w) return w.focus();
    }
    return self.clients.openWindow(url);
  }));
});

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
