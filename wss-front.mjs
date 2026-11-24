// TLS front for LiveKit signaling on Metanet:
//   wss://voice.entrosana.com:50443/rtc...  ->  http://127.0.0.1:41785/rtc...
//
// Why this exists: Plesk's nginx in front of Apache drops the WebSocket
// Upgrade header (measured 2026-11-08: plain GET /rtc/validate reached LiveKit
// through .htaccess [P], the upgrade came back 404), and this hosting plan has
// no "additional nginx directives" field. The only other inbound TCP that the
// Metanet firewall lets through is the FTP passive range (50000-51000), so
// signaling gets its own TLS port there. The certificate is issued on e14 by
// acme.sh (Cloudflare DNS-01) and pushed into TLS_DIR; it is reloaded here
// without a restart.
//
// Only /rtc and /rtc/... are forwarded. LiveKit's admin API (/twirp) stays
// reachable on loopback only.
//
// Since 2026-11-09 also /events: join notifications for the Windows app, pushed
// the moment someone joins (owner: «a trigger that just executes when someone
// joins», instead of the app asking every few seconds). See the events section.
import fs from 'node:fs';
import http from 'node:http';
import https from 'node:https';
import net from 'node:net';
import path from 'node:path';

const DIR = process.env.TLS_DIR || `${process.env.HOME}/livekit/tls`;
const PORT = Number(process.env.FRONT_PORT || 50443);
const UP_HOST = '127.0.0.1';
const UP_PORT = Number(process.env.UP_PORT || 41785);

const log = (m) => console.log(new Date().toISOString(), m);
const load = () => ({
  cert: fs.readFileSync(`${DIR}/fullchain.pem`),
  key: fs.readFileSync(`${DIR}/key.pem`),
});
const allowed = (url) => /^\/rtc(\/|\?|$)/.test(url || '');

// Headers a client could use to pretend to be someone else in LiveKit's logs.
const STRIP = new Set(['x-forwarded-for', 'x-real-ip', 'forwarded']);
function upstreamHeaders(req) {
  const out = [];
  for (let i = 0; i < req.rawHeaders.length; i += 2) {
    if (!STRIP.has(req.rawHeaders[i].toLowerCase())) out.push([req.rawHeaders[i], req.rawHeaders[i + 1]]);
  }
  out.push(['X-Forwarded-For', req.socket.remoteAddress || '']);
  return out;
}

// FRONT_PLAIN=1: plain HTTP without a certificate, for a test bench only (the native app's bench reads the
// stream over http://). Never set on Metanet.
const PLAIN = process.env.FRONT_PLAIN === '1';
const srv = PLAIN ? http.createServer() : https.createServer({ ...load(), minVersion: 'TLSv1.2' });

if (!PLAIN) {
  fs.watchFile(`${DIR}/fullchain.pem`, { interval: 30000 }, () => {
    try { srv.setSecureContext(load()); log('certificate reloaded'); }
    catch (e) { log(`certificate reload failed, keeping the old one: ${e.message}`); }
  });
}

// ---------------------------------------------------------------- events
// GET /events?g=<join proof>[&after=<n>] keeps a text/event-stream open.
// lib.php feed_add appends every announced join to voice-data/state/feed.json
// at the moment the phone and browser pushes go out; this watches that file
// and writes each new join to every open stream at once. A stream is let in
// only if join.php accepts its join proof (the tray's own rules: a join within
// 90 days, a guest only until the room password changes, a person only until
// revoked); asked once per connection, and every stream is closed after an
// hour so the proof is asked again. A reconnecting app gets the joins it
// missed, if they are at most two minutes old.
//
// Since 2026-11-24 also an account's own events (CALLS.md, contacts and calls): lib.php ring_event writes
// them to voice-data/state/ring.json with the account they are for; each goes only to the streams whose
// join proof belongs to that account (event: call, call_end, contact). The apps up to Windows 2.5.1 and
// native 0.5.5 act on "join" only and ignore them.
const FEED = process.env.FEED_FILE || `${process.env.HOME}/voice-data/state/feed.json`;
const RING = process.env.RING_FILE || path.join(path.dirname(FEED), 'ring.json');
const CHECK = process.env.FEED_CHECK || 'https://voice.entrosana.com/join.php';
const MAX_STREAMS = 500;
const streams = new Set();
const RING_TYPES = new Set(['call', 'call_end', 'contact']);
const RING_FIELDS = ['n', 'call', 'from', 'room', 'room_id', 'e2ee', 'until', 'why'];
// The page itself may hold the stream too, so an open page rings without notification permission (and the
// page inside the Windows app 2.5.1, which has no Web Push): an EventSource from the site's own origin, no
// credentials (the join proof is in the URL). Only that origin is named; any other page gets no access.
const PAGE_ORIGIN = process.env.FRONT_ORIGIN || 'https://voice.entrosana.com';
const CORS = { 'access-control-allow-origin': PAGE_ORIGIN, vary: 'Origin' };
const readFeed = () => {
  try {
    const f = JSON.parse(fs.readFileSync(FEED, 'utf8'));
    return { n: Number(f.n) || 0, joins: Array.isArray(f.joins) ? f.joins : [] };
  } catch {
    return null;
  }
};
let lastN = readFeed()?.n ?? 0;
const sse = (j) => `id: ${j.n}\nevent: join\ndata: ${JSON.stringify({ n: j.n, name: j.name, person: j.person })}\n\n`;
function onFeed() {
  const f = readFeed();
  if (!f || f.n === lastN) return;
  const from = f.n < lastN ? 0 : lastN; // the file started over: everything in it is new
  const fresh = f.joins.filter((j) => Number(j.n) > from);
  lastN = f.n;
  for (const j of fresh) for (const s of streams) s.write(sse(j));
  if (fresh.length) log(`join ${fresh.map((j) => JSON.stringify(j.name)).join(', ')} -> ${streams.size} stream(s)`);
}
const readRing = () => {
  try {
    const f = JSON.parse(fs.readFileSync(RING, 'utf8'));
    return { n: Number(f.n) || 0, events: Array.isArray(f.events) ? f.events : [] };
  } catch {
    return null;
  }
};
let ringN = readRing()?.n ?? 0;
const ringSse = (e) => {
  const d = {};
  for (const k of RING_FIELDS) if (e[k] !== undefined) d[k] = e[k];
  return `event: ${e.type}\ndata: ${JSON.stringify(d)}\n\n`;
};
const ringOk = (e) => e && typeof e.to === 'string' && e.to !== '' && RING_TYPES.has(e.type);
function onRing() {
  const f = readRing();
  if (!f || f.n === ringN) return;
  const from = f.n < ringN ? 0 : ringN; // the file started over: everything in it is new
  const fresh = f.events.filter((e) => Number(e.n) > from && ringOk(e));
  ringN = f.n;
  for (const e of fresh) {
    let k = 0;
    for (const s of streams) if (s.vrPerson === e.to) { s.write(ringSse(e)); k++; }
    log(`${e.type} -> ${k} stream(s)`);   // no names, no account: who calls whom stays out of this log
  }
}
try {
  fs.watch(path.dirname(FEED), (_e, name) => {
    if (!name || name === path.basename(FEED)) onFeed();
    if (!name || name === path.basename(RING)) onRing();
  });
} catch (e) {
  log(`fs.watch unavailable (${e.message}); the 1 s check below carries it`);
}
fs.watchFile(FEED, { interval: 1000 }, onFeed); // safety net beside inotify
fs.watchFile(RING, { interval: 1000 }, onRing);

// whose join proof it is ("owner", a person id, '' for the room password): join.php has checked its signature
const grantPerson = (g) => {
  try {
    const d = JSON.parse(Buffer.from(String(g).split('.')[0], 'base64url').toString('utf8'));
    return typeof d.p === 'string' ? d.p : '';
  } catch {
    return '';
  }
};

async function proofOk(g) {
  try {
    const r = await fetch(CHECK, {
      method: 'POST',
      headers: { 'content-type': 'application/json', 'user-agent': 'voice-room-events' },
      body: JSON.stringify({ feed: g, after: -1 }),
      signal: AbortSignal.timeout(10000),
    });
    return r.status === 200;
  } catch {
    return false;
  }
}

async function events(req, res, url) {
  const g = url.searchParams.get('g') || '';
  if (streams.size >= MAX_STREAMS) { res.writeHead(503, CORS); res.end(); return; }
  if (!g || g.length > 2048 || !(await proofOk(g))) { res.writeHead(401, CORS); res.end(); return; }
  res.on('error', () => {});
  res.writeHead(200, { 'content-type': 'text/event-stream', 'cache-control': 'no-store', ...CORS });
  res.write(`retry: 5000\n: voice room join events, last ${lastN}\n\n`);
  const after = Number(req.headers['last-event-id'] ?? url.searchParams.get('after') ?? -1);
  if (Number.isFinite(after) && after >= 0) {
    const now = Date.now() / 1000;
    for (const j of readFeed()?.joins ?? []) {
      if (Number(j.n) > after && now - Number(j.t) < 120) res.write(sse(j));
    }
  }
  res.vrPerson = grantPerson(g);
  if (res.vrPerson !== '') {
    // this account's calls that still ring (begun in the last 40 s, not over, not past their time): a ring that
    // began a moment before the app connected still rings. Nothing else again: an ended call or an old
    // contact request would only ring or notify twice.
    const now = Date.now() / 1000;
    const mine = (readRing()?.events ?? []).filter((e) => ringOk(e) && e.to === res.vrPerson);
    const over = new Set(mine.filter((e) => e.type === 'call_end').map((e) => e.call));
    for (const e of mine) {
      if (e.type === 'call' && !over.has(e.call) && Number(e.until) > now && now - Number(e.t) < 40) res.write(ringSse(e));
    }
  }
  streams.add(res);
  const ping = setInterval(() => res.write(': ping\n\n'), 25000);
  const hour = setTimeout(() => res.end(), 3600 * 1000);
  req.on('close', () => { clearInterval(ping); clearTimeout(hour); streams.delete(res); });
}

srv.on('request', (req, res) => {
  const url = new URL(req.url || '/', 'https://front');
  if (url.pathname === '/events' && req.method === 'GET') {
    events(req, res, url);
    return;
  }
  if (!allowed(req.url)) {
    res.writeHead(404, { 'content-type': 'text/plain' });
    res.end('not found');
    return;
  }
  const headers = {};
  for (const [k, v] of upstreamHeaders(req)) headers[k] = v;
  const up = http.request({ host: UP_HOST, port: UP_PORT, method: req.method, path: req.url, headers }, (ur) => {
    res.writeHead(ur.statusCode || 502, ur.headers);
    ur.pipe(res);
  });
  up.on('error', () => { if (!res.headersSent) res.writeHead(502); res.end(); });
  req.pipe(up);
});

srv.on('upgrade', (req, sock, head) => {
  if (!allowed(req.url) || String(req.headers.upgrade || '').toLowerCase() !== 'websocket') {
    sock.end('HTTP/1.1 404 Not Found\r\nConnection: close\r\nContent-Length: 0\r\n\r\n');
    return;
  }
  const up = net.connect(UP_PORT, UP_HOST, () => {
    let h = `${req.method} ${req.url} HTTP/1.1\r\n`;
    for (const [k, v] of upstreamHeaders(req)) h += `${k}: ${v}\r\n`;
    up.write(`${h}\r\n`);
    if (head && head.length) up.write(head);
    sock.pipe(up).pipe(sock);
  });
  const kill = () => { sock.destroy(); up.destroy(); };
  up.on('error', kill);
  sock.on('error', kill);
  up.on('close', () => sock.destroy());
  sock.on('close', () => up.destroy());
  sock.setNoDelay(true);
  sock.setKeepAlive(true, 30000);
});

srv.on('clientError', (_e, s) => s.destroy());
srv.headersTimeout = 15000;
srv.requestTimeout = 30000;
srv.keepAliveTimeout = 5000;
srv.listen(PORT, '0.0.0.0', () => log(`listening on :${PORT} -> ${UP_HOST}:${UP_PORT}/rtc, /events from ${FEED}`));
