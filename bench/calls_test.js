// Contacts and calls (CALLS.md) on the bench, never the live site.
//   bench/setup.sh, then python3 -I bench/fixture.py [port] > bench/fixture.json, then
//   NODE_PATH=~/browser-harness/node_modules SITE=http://localhost:8790/ node bench/calls_test.js
// It starts its own wss-front.mjs (self-signed TLS on FRONT_PORT, default 18795) against the bench's voice-data
// to check the Windows apps' stream. Being in a room = a headless Chromium connected with the join token: no
// microphone, no sound. Ends with the ring limit, which blocks Anna's rings on that bench for an hour.
const { chromium } = require('playwright');
const { spawn, execFileSync } = require('child_process');
const crypto = require('crypto');
const fs = require('fs');
const https = require('https');
const path = require('path');

const B = process.env.BENCH || __dirname;
const SITE = (process.env.SITE || 'http://localhost:8790/').replace(/\/?$/, '/');
const ORIGIN = SITE.replace(/\/$/, '');
const FRONT_PORT = Number(process.env.FRONT_PORT || 18795);
const FRONT_JS = process.env.FRONT_JS || path.join(B, '..', 'wss-front.mjs');
const V = path.join(B, 'voice-data');
const fx = JSON.parse(fs.readFileSync(path.join(B, 'fixture.json'), 'utf8'));
let fails = 0;
const check = (label, cond, extra = '') => { if (!cond) fails++; console.log(`${cond ? 'PASS' : 'FAIL'} ${label}${extra ? '  ' + extra : ''}`); };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const waitFor = async (fn, ms = 6000) => { const t = Date.now(); while (Date.now() - t < ms) { const v = fn(); if (v) return v; await sleep(100); } return null; };
const b64u = (b) => Buffer.from(b).toString('base64url');
const php = (code, ...args) => execFileSync('php', ['-r', `require "lib.php"; ${code}`, '--', ...args], { cwd: V, encoding: 'utf8' });
const log = () => fs.readFileSync(path.join(V, 'state/joins.log'), 'utf8');

async function post(body, cookie, file = 'join.php') {
  const r = await fetch(SITE + file, { method: 'POST', headers: { 'content-type': 'application/json', origin: ORIGIN, ...(cookie ? { cookie } : {}) }, body: JSON.stringify(body) });
  let j = null;
  try { j = await r.json(); } catch { /* 204 */ }
  return { s: r.status, j };
}
// the accounts: Anna, Ben (fixture), Cara (made here), the owner Boss (cookie)
const A = { anna: { login: fx.Anna }, ben: { login: fx.Ben }, boss: { owner: true } };
const as = (who, body) => post({ ...A[who], ...body }, who === 'boss' ? fx.owner_cookie : undefined);
const room = (name) => fx.rooms.find((r) => r.name === name).id;
// a private room's proof (lib.php ROOMS_FILE): master = PBKDF2(pw, "voice-room-private|" + salt), auth = HMAC(master, "auth")
const derive = (pw, salt, iter) => b64u(crypto.createHmac('sha256', crypto.pbkdf2Sync(pw, 'voice-room-private|' + salt, iter, 32, 'sha256')).update('auth').digest());

function stream(grant) {
  const events = [];
  const req = https.get({ host: '127.0.0.1', port: FRONT_PORT, path: '/events?g=' + encodeURIComponent(grant), rejectUnauthorized: false,
    headers: { accept: 'text/event-stream', origin: ORIGIN } }, (res) => {
    events.status = res.statusCode;
    events.headers = res.headers;
    let buf = '', ev = '', data = '';
    res.setEncoding('utf8');
    res.on('data', (c) => {
      buf += c;
      let i;
      while ((i = buf.indexOf('\n')) >= 0) {
        const line = buf.slice(0, i).replace(/\r$/, '');
        buf = buf.slice(i + 1);
        if (line === '') { if (ev && data) events.push({ type: ev, data: JSON.parse(data) }); ev = ''; data = ''; }
        else if (line.startsWith('event:')) ev = line.slice(6).trim();
        else if (line.startsWith('data:')) data += line.slice(5).trim();
      }
    });
  });
  req.on('error', () => {});
  return { events, close: () => req.destroy() };
}

let browser;
const pages = [];
// an empty page with the LiveKit client in it
async function blank() {
  const page = await (await browser.newContext()).newPage();
  await page.setContent('<!doctype html><title>bench</title>');
  await page.addScriptTag({ url: SITE + 'livekit-client.umd.js' });
  return page;
}
// someone in a room: join through join.php, then connect a plain LiveKit client with that token
async function present(who, roomId, extra = {}) {
  const { s, j } = await as(who, { room: roomId, device: 'dev' + crypto.randomBytes(5).toString('hex'), ...extra });
  if (s !== 200) throw new Error(`${who} could not join ${roomId}: ${s} ${JSON.stringify(j)}`);
  const page = await blank();
  await page.evaluate(async ({ url, token }) => { window.vr = new LivekitClient.Room(); await window.vr.connect(url, token); }, { url: j.url, token: j.token });
  pages.push(page);
  return { page, join: j, leave: () => page.evaluate(() => window.vr.disconnect()) };
}
const callState = async (who, id) => (await as(who, { call: 'state', ids: [id] })).j.calls[0].state;
const expireRings = () => php('calls_update(function ($st) { foreach ($st["calls"] as $k => $c) { if ($c["state"] === "ringing") { $st["calls"][$k]["until"] = time() - 1; } } return [$st, null]; });');
// a device of that account whose push endpoint is on this machine's port 9: nothing leaves it, the push just fails
const fakeSub = (sid, person, extra = {}) => php('$sid = $argv[1]; $s = json_decode($argv[2], true); json_update(SUBS_FILE, function ($st) use ($sid, $s) {'
  + ' $st += ["subs" => [], "announced" => []]; $st["subs"][$sid] = $s; return [$st, null]; });', sid, JSON.stringify({
  endpoint: 'https://127.0.0.1:9/push', p256dh: b64u(crypto.randomBytes(65)), auth: b64u(crypto.randomBytes(16)), person, device: 'fake' + sid, created: 0, ...extra }));
// the first 16 hex of a device login's hash (lib.php login_hash), as a listen proof names it
const loginPrefix = (token) => crypto.createHash('sha256').update('voice-room-login|' + token).digest('hex').slice(0, 16);

(async () => {
  const tls = path.join(B, 'tls-calls');
  fs.mkdirSync(tls, { recursive: true });
  if (!fs.existsSync(path.join(tls, 'key.pem'))) {
    execFileSync('openssl', ['req', '-x509', '-newkey', 'ec', '-pkeyopt', 'ec_paramgen_curve:prime256v1', '-nodes', '-keyout', path.join(tls, 'key.pem'),
      '-out', path.join(tls, 'fullchain.pem'), '-days', '2', '-subj', '/CN=localhost'], { stdio: 'ignore' });
  }
  const front = spawn('node', [FRONT_JS], { env: { ...process.env, TLS_DIR: tls, FRONT_PORT: String(FRONT_PORT), UP_PORT: '1', FRONT_ORIGIN: ORIGIN,
    FEED_FILE: path.join(V, 'state/feed.json'), FEED_CHECK: SITE + 'join.php' }, stdio: ['ignore', 'pipe', 'pipe'] });
  let frontLog = '';
  front.stdout.on('data', (d) => { frontLog += d; });
  front.stderr.on('data', (d) => { frontLog += d; });
  browser = await chromium.launch();
  try {
    check('the stream server started', await waitFor(() => frontLog.includes('listening'), 8000), frontLog.trim());
    // Cara: a third account; Dan: invited, never chose a password (no account yet)
    const key = (n) => /#k=([A-Za-z0-9_-]+)/.exec(execFileSync('php', [path.join(V, 'admin.php'), 'person', 'add', n], { encoding: 'utf8' }))[1];
    A.cara = { login: (await post({ setup: key('Cara'), newpw: 'carapw', name: 'Cara' })).j.login };
    key('Dan');
    const ids = {};
    for (const w of ['anna', 'ben', 'cara', 'boss']) ids[w] = w === 'boss' ? 'owner' : A[w].login.split('.')[0];

    // ---- listening without joining
    const lg = {};
    for (const w of ['anna', 'ben', 'cara', 'boss']) {
      const r = await as(w, { listen: true, device: 'listen' + w + '00' });
      lg[w] = r.j && r.j.grant;
      check(`listen: ${w} gets a join proof`, r.s === 200 && typeof lg[w] === 'string' && r.j.vapid);
    }
    check('listen: a guest gets 401', (await post({ listen: true, device: 'guestdev00' })).s === 401);
    const st = { anna: stream(lg.anna), ben: stream(lg.ben), boss: stream(lg.boss) };
    check('the streams are let in with those proofs', await waitFor(() => st.anna.events.status === 200 && st.ben.events.status === 200 && st.boss.events.status === 200));
    const bad = stream(lg.ben.replace(/.$/, (c) => (c === 'A' ? 'B' : 'A')));
    check('a stream with a forged proof is refused', (await waitFor(() => bad.events.status)) === 401);
    check('the page may read the stream (its own origin only, 200 and 401)', st.ben.events.headers['access-control-allow-origin'] === ORIGIN
      && bad.events.headers['access-control-allow-origin'] === ORIGIN && /Origin/.test(st.ben.events.headers.vary || ''), JSON.stringify(st.ben.events.headers));

    // ---- contacts
    fakeSub('fakeben', ids.ben);   // Ben's "phone": an endpoint that refuses at once (nothing leaves this machine)
    let r = await as('anna', { contacts: 'add', name: 'ben' });
    check('add: a request to Ben is sent', r.s === 200 && r.j.state === 'sent', JSON.stringify(r.j));
    check('add: Ben\'s Windows app hears of it (event contact, from Anna)', await waitFor(() => st.ben.events.find((e) => e.type === 'contact' && e.data.from === 'Anna')));
    const ghost = await as('anna', { contacts: 'add', name: 'Nobody Here' });
    check('add: a name without an account gets the same answer', ghost.s === 200 && JSON.stringify(ghost.j) === JSON.stringify(r.j), JSON.stringify(ghost.j));
    const dan = await as('anna', { contacts: 'add', name: 'Dan' });
    check('add: an invited person without a password is no account yet (same answer)', dan.s === 200 && dan.j.state === 'sent');
    check('add: yourself is refused', (await as('anna', { contacts: 'add', name: 'ANNA' })).j.error === 'self');
    check('add: an empty name is refused', (await as('anna', { contacts: 'add', name: '  ' })).s === 400);
    let la = (await as('anna', { contacts: 'list' })).j;
    check('list: Anna waits for Ben, Dan and "Nobody Here", as typed', JSON.stringify(la.outgoing.map((o) => o.name)) === JSON.stringify(['ben', 'Dan', 'Nobody Here']), JSON.stringify(la.outgoing));
    let lb = (await as('ben', { contacts: 'list' })).j;
    check('list: Ben has a request from Anna (her account name)', lb.incoming.length === 1 && lb.incoming[0].name === 'Anna' && lb.incoming[0].id === ids.anna, JSON.stringify(lb));
    check('add: the same request again changes nothing', (await as('anna', { contacts: 'add', name: 'Ben' })).j.state === 'sent'
      && (await as('anna', { contacts: 'list' })).j.outgoing.length === 3);
    r = await as('ben', { contacts: 'accept', id: ids.anna });
    check('accept: Ben and Anna are connected', r.s === 200 && r.j.state === 'connected');
    la = (await as('anna', { contacts: 'list' })).j;
    lb = (await as('ben', { contacts: 'list' })).j;
    check('list: each has the other, the request is gone', la.contacts.map((c) => c.name).join() === 'Ben' && lb.contacts.map((c) => c.name).join() === 'Anna'
      && lb.incoming.length === 0 && la.outgoing.length === 2, JSON.stringify([la, lb]));
    check('add: someone connected already is refused', (await as('anna', { contacts: 'add', name: 'Ben' })).j.error === 'already');
    check('accept: no such request', (await as('ben', { contacts: 'accept', id: ids.cara })).s === 404);
    // both ask: connected at once
    await as('cara', { contacts: 'add', name: 'Anna' });
    r = await as('anna', { contacts: 'add', name: 'Cara' });
    check('add: when they had asked you, you are connected at once', r.j.state === 'connected' && r.j.id === ids.cara, JSON.stringify(r.j));
    // decline, cancel, remove
    await as('ben', { contacts: 'add', name: 'Cara' });
    await as('cara', { contacts: 'decline', id: ids.ben });
    check('decline: gone on both sides', (await as('ben', { contacts: 'list' })).j.outgoing.length === 0 && (await as('cara', { contacts: 'list' })).j.incoming.length === 0);
    const rid = (await as('anna', { contacts: 'list' })).j.outgoing.find((o) => o.name === 'Nobody Here').rid;
    await as('anna', { contacts: 'cancel', rid });
    check('cancel: Anna\'s own request is gone', !(await as('anna', { contacts: 'list' })).j.outgoing.some((o) => o.name === 'Nobody Here'));
    await as('ben', { contacts: 'cancel', rid: (await as('anna', { contacts: 'list' })).j.outgoing[0].rid });
    check('cancel: nobody can cancel someone else\'s request', (await as('anna', { contacts: 'list' })).j.outgoing.length === 1);
    await as('cara', { contacts: 'remove', id: ids.anna });
    check('remove: gone on both sides', !(await as('anna', { contacts: 'list' })).j.contacts.some((c) => c.name === 'Cara')
      && (await as('cara', { contacts: 'list' })).j.contacts.length === 0);
    // the owner is an account too
    await as('boss', { contacts: 'add', name: 'Anna' });
    lb = (await as('anna', { contacts: 'list' })).j;
    check('owner: his request shows his username', lb.incoming.some((i) => i.id === 'owner' && i.name === 'Boss'), JSON.stringify(lb.incoming));
    await as('anna', { contacts: 'accept', id: 'owner' });
    check('owner: connected with Anna', (await as('boss', { contacts: 'list' })).j.contacts.some((c) => c.name === 'Anna'));
    // «Owner sees all also»: the owner's book holds every account; only both-accepted ones are pairs
    const lo = (await as('boss', { contacts: 'list' })).j.contacts;
    const pairOf = (n) => (lo.find((c) => c.name === n) || {}).pair;
    check('owner: his book holds every account, Anna as a pair, Ben and Cara not', pairOf('Anna') === true && pairOf('Ben') === false && pairOf('Cara') === false, JSON.stringify(lo));
    check('owner: an invited person without a password is not in it', !lo.some((c) => c.name === 'Dan'));
    check('a person\'s book does not hold the owner by itself', !(await as('ben', { contacts: 'list' })).j.contacts.some((c) => c.id === 'owner'));
    check('a guest has no address book (401)', (await post({ contacts: 'list' })).s === 401);

    // ---- calls
    const lounge = room('Lounge');
    check('ring: not from outside the room (403)', (await as('anna', { call: 'ring', room: lounge, to: [ids.ben] })).s === 403);
    const annaIn = await present('anna', lounge);
    r = await as('anna', { call: 'ring', room: lounge, to: [ids.ben, ids.cara, 'p00000000', 'bogus'] });
    const c1 = r.j && r.j.calls.find((c) => c.to === ids.ben);
    check('ring: Ben rings, Cara (no longer a contact) does not', r.s === 200 && c1 && c1.state === 'ringing' && c1.name === 'Ben'
      && r.j.calls.find((c) => c.to === ids.cara).state === 'not_contact' && r.j.calls.length === 3, JSON.stringify(r.j));
    const ev = await waitFor(() => st.ben.events.find((e) => e.type === 'call' && e.data.call === c1.id));
    check('stream: Ben\'s Windows app gets the ring (from Anna, Lounge, until)', ev && ev.data.from === 'Anna' && ev.data.room === 'Lounge'
      && ev.data.room_id === lounge && ev.data.e2ee === false && ev.data.until > Date.now() / 1000, JSON.stringify(ev));
    check('stream: nobody else gets it', !st.anna.events.some((e) => e.type === 'call') && !st.boss.events.some((e) => e.type === 'call'));
    check('stream events carry no account ids', !JSON.stringify(st.ben.events).includes(ids.anna) && !JSON.stringify(st.ben.events).includes(ids.ben));
    check('the join log names the ring with ids, and Ben\'s one device', new RegExp(`CALL ring call=${c1.id.slice(0, 8)} from=${ids.anna} to=${ids.ben} room=${lounge} ip=\\S+ pushes=0/1`).test(log()));
    const again = await as('anna', { call: 'ring', room: lounge, to: [ids.ben] });
    check('ring: ringing already, the same call', again.j.calls[0].id === c1.id);
    const late = stream(lg.ben);
    check('a stream that connects while it rings gets the ring', await waitFor(() => late.events.find((e) => e.type === 'call' && e.data.call === c1.id)));
    check('...and not the old contact request again', !late.events.some((e) => e.type === 'contact'));
    late.close();
    const inc = (await as('ben', { call: 'incoming' })).j.calls;
    check('incoming: Ben sees it', inc.length === 1 && inc[0].id === c1.id && inc[0].name === 'Anna' && inc[0].room === 'Lounge', JSON.stringify(inc));
    check('state: Anna sees ringing', (await callState('anna', c1.id)) === 'ringing');
    check('state: Ben can\'t read Anna\'s call as hers', (await callState('ben', c1.id)) === 'gone');
    check('answer: only the callee', (await as('cara', { call: 'answer', id: c1.id })).j.error === 'over');
    r = await as('ben', { call: 'answer', id: c1.id, device: 'benphone01' });
    check('answer: Ben gets the join reply for Lounge, no password asked', r.s === 200 && r.j.room_id === lounge && r.j.token && r.j.name === 'Ben'
      && r.j.person === ids.ben && r.j.call === c1.id && r.j.grant, JSON.stringify(r.j).slice(0, 200));
    check('state: Anna sees answered', (await callState('anna', c1.id)) === 'answered');
    check('stream: Ben\'s other devices stop (call_end answered)', await waitFor(() => st.ben.events.find((e) => e.type === 'call_end' && e.data.call === c1.id && e.data.why === 'answered')));
    check('answer: a second time is over', (await as('ben', { call: 'answer', id: c1.id })).j.state === 'answered');
    const later = stream(lg.ben);
    await waitFor(() => later.events.status === 200);
    await sleep(800);
    check('a stream that connects after the call ended does not ring again', !later.events.some((e) => e.data.call === c1.id));
    later.close();
    check('the join log has the answer', new RegExp(`OK ip=\\S+ name="Ben" identity=\\S+ person=${ids.ben} room=${lounge} call=${c1.id.slice(0, 8)}`).test(log()));
    // decline
    let c = (await as('anna', { call: 'ring', room: lounge, to: [ids.ben] })).j.calls[0];
    check('ring again after the answer: a new call', c.id !== c1.id && c.state === 'ringing');
    await as('ben', { call: 'decline', id: c.id });
    check('decline: Anna sees declined', (await callState('anna', c.id)) === 'declined');
    check('decline: Ben\'s app stops', await waitFor(() => st.ben.events.find((e) => e.type === 'call_end' && e.data.call === c.id && e.data.why === 'declined')));
    // hang up
    c = (await as('anna', { call: 'ring', room: lounge, to: [ids.ben] })).j.calls[0];
    check('cancel: only the caller', (await as('ben', { call: 'cancel', id: c.id })).j.state === 'gone');
    await as('anna', { call: 'cancel', id: c.id });
    check('cancel: hung up', (await callState('anna', c.id)) === 'cancelled');
    check('cancel: Ben\'s app turns it into a missed call', await waitFor(() => st.ben.events.find((e) => e.type === 'call_end' && e.data.call === c.id && e.data.why === 'cancelled')));
    // nobody answers
    c = (await as('anna', { call: 'ring', room: lounge, to: [ids.ben] })).j.calls[0];
    expireRings();
    check('missed: past its time, Anna sees missed', (await callState('anna', c.id)) === 'missed');
    check('missed: Ben\'s app hears missed', await waitFor(() => st.ben.events.find((e) => e.type === 'call_end' && e.data.call === c.id && e.data.why === 'missed')));
    check('missed: answering it now is over', (await as('ben', { call: 'answer', id: c.id })).j.state === 'missed');
    check('incoming: nothing rings for Ben now', (await as('ben', { call: 'incoming' })).j.calls.length === 0);
    // the cron's sweep also ends rings nobody polls
    c = (await as('anna', { call: 'ring', room: lounge, to: [ids.ben] })).j.calls[0];
    expireRings();
    execFileSync('php', [path.join(V, 'admin.php'), 'sample'], { stdio: 'ignore' });
    check('sweep: admin.php sample ends an unanswered ring', await waitFor(() => st.ben.events.find((e) => e.type === 'call_end' && e.data.call === c.id && e.data.why === 'missed')));
    // someone already there
    const benIn = await present('ben', lounge);
    r = await as('anna', { call: 'ring', room: lounge, to: [ids.ben] });
    check('ring: someone already in the room is "here", not rung', r.j.calls[0].state === 'here' && r.j.calls[0].id === null, JSON.stringify(r.j));
    await benIn.leave();
    // not from a room you are not in
    check('ring: not into a room the caller is not in', (await as('anna', { call: 'ring', room: room('Games'), to: [ids.ben] })).s === 403);
    check('ring: no such room', (await as('anna', { call: 'ring', room: 'r0000000000', to: [ids.ben] })).s === 404);
    check('ring: nobody to ring', (await as('anna', { call: 'ring', room: lounge, to: [] })).s === 400);

    // the owner calls
    await annaIn.leave();
    await sleep(800);
    const bossIn = await present('boss', lounge);
    const both = (await as('boss', { call: 'ring', room: lounge, to: [ids.anna, ids.ben] })).j.calls;
    c = both.find((x) => x.to === ids.anna);
    const toBen = both.find((x) => x.to === ids.ben);
    check('owner rings Anna: her app hears "Boss"', c.state === 'ringing' && await waitFor(() => st.anna.events.find((e) => e.type === 'call' && e.data.call === c.id && e.data.from === 'Boss')), JSON.stringify(c));
    check('owner rings Ben too, who never accepted him (Owner sees all)', toBen && toBen.state === 'ringing', JSON.stringify(toBen));
    await as('boss', { call: 'cancel', id: toBen.id });
    const benAgain = await present('ben', lounge);
    const back = await as('ben', { call: 'ring', room: lounge, to: ['owner'] });
    check('Ben still can\'t ring the owner (no pair)', back.s === 200 && back.j.calls[0].state === 'not_contact', JSON.stringify(back.j));
    await benAgain.leave();
    r = await as('anna', { call: 'answer', id: c.id, device: 'annaphone1' });
    check('Anna answers the owner\'s call into Lounge', r.s === 200 && r.j.room_id === lounge && r.j.name === 'Anna');
    await bossIn.leave();

    // an end-to-end encrypted room: the password is still needed
    const salt = b64u(crypto.randomBytes(16)), iter = 100000, auth = derive('benroompw', salt, iter);
    const pr = await as('ben', { private: 'set', salt, iter, auth });
    const priv = pr.j.room.id;
    await present('ben', priv, { auth });
    c = (await as('ben', { call: 'ring', room: priv, to: [ids.anna] })).j.calls[0];
    const pev = await waitFor(() => st.anna.events.find((e) => e.type === 'call' && e.data.call === c.id));
    check('encrypted: the ring says so', pev && pev.data.e2ee === true && pev.data.room === "Ben's room", JSON.stringify(pev));
    r = await as('anna', { call: 'answer', id: c.id });
    check('encrypted: answering first asks for the password (salt, iter)', r.s === 401 && r.j.error === 'auth' && r.j.salt === salt && r.j.iter === iter, JSON.stringify(r.j));
    check('encrypted: Ben sees "answering"', (await callState('ben', c.id)) === 'answering');
    check('encrypted: Anna\'s other devices stop', await waitFor(() => st.anna.events.find((e) => e.type === 'call_end' && e.data.call === c.id && e.data.why === 'answered')));
    check('encrypted: a wrong password is refused', (await as('anna', { call: 'answer', id: c.id, auth: derive('wrong', salt, iter) })).s === 401);
    r = await as('anna', { call: 'answer', id: c.id, auth, device: 'annaphone1' });
    check('encrypted: with it, she is let in (e2ee)', r.s === 200 && r.j.room_id === priv && r.j.e2ee === true);
    check('encrypted: the join log keeps the private room unnamed', new RegExp(`OK private room=${priv} ip=\\S+ call=${c.id.slice(0, 8)}`).test(log()));

    // ---- notification choices (notify.php)
    fakeSub('fakeanna', ids.anna);
    r = await post({ action: 'update', grant: lg.anna, sid: 'fakeanna', joins: false }, undefined, 'notify.php');
    check('update: Anna\'s device keeps calls, drops join notes', r.j.ok === true && php('echo json_encode(json_decode(file_get_contents(SUBS_FILE), true)["subs"]["fakeanna"]["joins"]);').trim() === 'false');
    check('update: not someone else\'s device', (await post({ action: 'update', grant: lg.cara, sid: 'fakeanna', joins: true }, undefined, 'notify.php')).j.ok === false);
    check('subscribe: both off is refused', (await post({ action: 'subscribe', grant: lg.anna, joins: false, calls: false, subscription: {} }, undefined, 'notify.php')).j.error === 'nothing');
    // the two subscribe paths all the way through (2026-11-24: fcm_subscribe's closure missed $flags and failed live).
    // Nothing leaves this machine: the browser key is random (no ECDH, the hello fails before any request), and the
    // Firebase key below cannot sign (no access token, no request).
    const subOf = (sid) => JSON.parse(php('echo json_encode(json_decode(file_get_contents(SUBS_FILE), true)["subs"][$argv[1]] ?? null);', sid));
    const web = await post({ action: 'subscribe', grant: lg.cara, joins: false, calls: true,
      subscription: { endpoint: 'https://fcm.googleapis.com/fcm/send/bench-' + crypto.randomBytes(6).toString('hex'), keys: { p256dh: b64u(crypto.randomBytes(65)), auth: b64u(crypto.randomBytes(16)) } } }, undefined, 'notify.php');
    const ws = web.j && web.j.sid && subOf(web.j.sid);
    check('subscribe (browser): stored with its choices and its login', web.s === 200 && ws && ws.joins === false && ws.calls === true && ws.person === ids.cara
      && ws.login === loginPrefix(A.cara.login), JSON.stringify([web.s, web.j, ws]));
    fs.writeFileSync(path.join(V, 'fcm-sa.json'), JSON.stringify({ private_key: 'not a key', client_email: 'bench@invalid', project_id: 'bench' }));
    const app = await post({ action: 'subscribe', grant: lg.cara, fcm: 'bench-token-' + crypto.randomBytes(6).toString('hex'), joins: false, calls: true, caps: ['call', 'x'] }, undefined, 'notify.php');
    fs.unlinkSync(path.join(V, 'fcm-sa.json'));
    const as2 = app.j && app.j.sid && subOf(app.j.sid);
    check('subscribe (Android app): stored with its choices, caps and login', app.s === 200 && as2 && as2.joins === false && as2.calls === true
      && JSON.stringify(as2.caps) === '["call"]' && as2.login === loginPrefix(A.cara.login), JSON.stringify([app.s, app.j, as2]));
    check('calls go to Anna\'s device, join notes not', php('echo count(account_subs("' + ids.anna + '", "calls")), count(account_subs("' + ids.anna + '", "joins"));').trim() === '10');
    // a guest joins Lounge: Ben's device (join notes on) is told, Anna's (calls only) is not
    const g = await post({ name: 'Gus', room: lounge, device: 'gusdevice01' });
    const gp = await blank();
    await gp.evaluate(async ({ url, token }) => { window.vr = new LivekitClient.Room(); await window.vr.connect(url, token); }, { url: g.j.url, token: g.j.token });
    await post({ action: 'joined', grant: g.j.grant }, undefined, 'notify.php');
    check('join notes skip a device that keeps only calls', /NOTIFY "Gus" room=\S+ sent=0 of 1/.test(log()), (log().match(/NOTIFY "Gus".*/) || [''])[0]);
    await gp.evaluate(() => window.vr.disconnect());

    // ---- a listen proof, and the subscription made with it, end with the login they were made with
    const l2 = (await post({ user: 'Anna', password: 'annapw' })).j.login;   // Anna on a second device
    const g2 = (await post({ login: l2, listen: true, device: 'annatab001' })).j.grant;
    fakeSub('fakeanna2', ids.anna, { login: loginPrefix(l2) });
    const subsOfAnna = () => php(`echo implode(",", array_keys(account_subs("${ids.anna}", "calls")));`).trim().split(',');
    check('a device subscribed with its login rings while that login lasts', subsOfAnna().includes('fakeanna2'));
    const s2 = stream(g2);
    check('its listen proof opens the stream', (await waitFor(() => s2.events.status)) === 200);
    s2.close();
    await post({ logout: l2 });
    check('logged out there: that device rings no more', !subsOfAnna().includes('fakeanna2') && subsOfAnna().includes('fakeanna'));
    const s3 = stream(g2);
    check('...and its listen proof no longer opens the stream', (await waitFor(() => s3.events.status)) === 401);
    s3.close();
    check('...nor subscribes', (await post({ action: 'subscribe', grant: g2, subscription: {} }, undefined, 'notify.php')).s === 401);

    // ---- the stream after its event file started over (a reset): the new file's first events still go out
    fs.unlinkSync(path.join(V, 'state/ring.json'));
    php('ring_event($argv[1], "contact", ["from" => "After a reset"]);', ids.ben);
    check('after the event file starts over, its first event reaches the stream', await waitFor(() => st.ben.events.find((e) => e.type === 'contact' && e.data.from === 'After a reset')));

    // ---- revoking a person takes their contacts and calls along
    await as('cara', { contacts: 'add', name: 'Ben' });
    execFileSync('php', [path.join(V, 'admin.php'), 'person', 'revoke', 'Cara'], { stdio: 'ignore' });
    check('revoke: Cara\'s request to Ben is gone', (await as('ben', { contacts: 'list' })).j.incoming.length === 0);
    check('revoke: contacts.json no longer names her', !fs.readFileSync(path.join(V, 'contacts.json'), 'utf8').includes(ids.cara));

    // ---- the ring limit (last: Anna can't ring on this bench for an hour after it)
    const annaBack = await present('anna', lounge);
    const before = (php(`echo count(calls_load()["sent"]["${ids.anna}"] ?? []);`) | 0);
    let n = before, limited = false;
    for (let i = 0; i < 40 && !limited; i++) {
      const x = await as('anna', { call: 'ring', room: lounge, to: [ids.ben] });
      if (x.s === 429) { limited = true; break; }
      n++;
      await as('anna', { call: 'cancel', id: x.j.calls[0].id });
    }
    check('limit: 30 rings an hour, then 429', limited && n === 30, `rings ${n}`);
    await annaBack.leave();
    check('the stream log names no one', !/Anna|Ben|Boss|p[0-9a-f]{8}/.test(frontLog.split('\n').filter((l) => /call|contact/.test(l)).join('\n')));
    for (const s of Object.values(st)) s.close();
    bad.close();
  } catch (e) {
    fails++;
    console.log('FAIL (stopped)', e.stack);
  } finally {
    await browser.close().catch(() => {});
    front.kill();
  }
  console.log(fails ? `${fails} FAILED` : 'all passed');
  process.exit(fails ? 1 : 0);
})();
