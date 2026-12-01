// Calls on the bench (CALLS.md), the native app's side: a ring answered, the ring card, a call placed from a
// room (ringing, then answered), the address book, the call picker; and the owner removing someone from a room
// (part 9, by real clicks: xdotool and ImageMagick's import). Never the live site.
//   Needs: a site bench that has the calls code (main's bench/, after setup.sh and fixture.py: BENCH=its folder,
//   SITE=its address), Xvfb on :97 (`source test/drive.sh; xvfb`), Playwright (NODE_PATH), the Linux build (BIN).
//   It starts its own wss-front.mjs (FRONT_JS, plain http on FRONT_PORT) against the bench's voice-data.
// No sound device is touched: the app runs with the test tone, without PulseAudio or ALSA, and the Linux build
// plays no ring (sound.rs). Pictures and the app's logs go to OUT (default test/out/calls).
const { chromium } = require('playwright');
const { spawn, execFileSync } = require('child_process');
const crypto = require('crypto');
const fs = require('fs');
const http = require('http');
const path = require('path');

const H = __dirname;
const SITE = (process.env.SITE || 'http://localhost:8795/').replace(/\/?$/, '/');
const ORIGIN = SITE.replace(/\/$/, '');
const B = process.env.BENCH;
const V = path.join(B, 'voice-data');
const BIN = process.env.BIN || path.join(H, '..', 'target', 'debug', 'voiceroom');
const FRONT_JS = process.env.FRONT_JS || path.join(process.env.HOME, 'voice-room', 'wss-front.mjs');
const PORT = Number(process.env.FRONT_PORT || 18796);
const OUT = process.env.OUT || path.join(H, 'out', 'calls');
fs.mkdirSync(OUT, { recursive: true });
const fx = JSON.parse(fs.readFileSync(path.join(B, 'fixture.json'), 'utf8'));
let fails = 0;
const check = (label, cond, extra = '') => { if (!cond) fails++; console.log(`${cond ? 'PASS' : 'FAIL'} ${label}${extra ? '  ' + extra : ''}`); };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const waitFor = async (fn, ms = 20000) => { const t = Date.now(); while (Date.now() - t < ms) { const v = await fn(); if (v) return v; await sleep(200); } return null; };
const joinsLog = () => fs.readFileSync(path.join(V, 'state/joins.log'), 'utf8');

async function post(body, cookie) {
  const r = await fetch(SITE + 'join.php', { method: 'POST', headers: { 'content-type': 'application/json', origin: ORIGIN, ...(cookie ? { cookie } : {}) }, body: JSON.stringify(body) });
  let j = null;
  try { j = await r.json(); } catch { /* 204 */ }
  return { s: r.status, j };
}
const A = { anna: { login: fx.Anna }, ben: { login: fx.Ben } };
const as = (who, body) => post({ ...A[who], ...body });
const room = (name) => fx.rooms.find((r) => r.name === name).id;
const callState = async (who, id) => (await as(who, { call: 'state', ids: [id] })).j.calls[0].state;
// waits until LiveKit no longer lists that account in the room (an app that was ended stays listed ~30 s)
const gone = (roomId, person, ms = 50000) => waitFor(() => {
  const out = execFileSync('php', ['-r', 'require "lib.php"; $c = voice_cfg(); echo json_encode(array_column(room_people($c, room_lk($c, $argv[1])) ?? [], "person"));', '--', roomId],
    { cwd: V, encoding: 'utf8' });
  return !JSON.parse(out || '[]').includes(person);
}, ms);
// rings until it really rings: an app that was ended a moment ago is still listed in the room for up to ~30 s
// ("here", not rung)
async function ringUntil(who, roomId, toId, ms = 45000) {
  let last = null;
  const ok = await waitFor(async () => {
    last = await as(who, { call: 'ring', room: roomId, to: [toId] });
    return last.s === 200 && last.j.calls[0].state === 'ringing';
  }, ms);
  return ok ? last.j.calls[0] : null;
}

// the app, on the virtual display, with its own settings folder (its log: app.log there)
function app(name, env) {
  const data = path.join(OUT, name);
  fs.rmSync(data, { recursive: true, force: true });
  fs.mkdirSync(data, { recursive: true });
  const e = { ...process.env, DISPLAY: ':97', PULSE_SERVER: 'unix:/nonexistent', ALSA_CONFIG_PATH: '/nonexistent', VOICEROOM_SITE: ORIGIN,
    VOICEROOM_DATA: data, VOICEROOM_TEST_TONE: '1', VOICEROOM_MULTI: '1', VOICEROOM_NO_TRAY: '1', VOICEROOM_EVENTS: `http://127.0.0.1:${PORT}/events`, ...env };
  delete e.XDG_RUNTIME_DIR;
  delete e.WAYLAND_DISPLAY;
  const fd = fs.openSync(path.join(data, 'app.log'), 'w');
  const p = spawn(BIN, [], { env: e, stdio: ['ignore', fd, fd] });
  const text = () => fs.readFileSync(path.join(data, 'app.log'), 'utf8');
  return {
    text,
    waitLog: (re, ms = 25000) => waitFor(() => re.test(text()), ms),
    done: (ms = 40000) => Promise.race([new Promise((r) => (p.exitCode !== null ? r(true) : p.on('exit', () => r(true)))), sleep(ms).then(() => false)]),
    kill: () => { try { p.kill(); } catch { /* gone */ } },
  };
}

// someone in a room: a plain LiveKit client in a headless Chromium, with join.php's token (no microphone)
let browser;
async function present(who, roomId) {
  const { s, j } = await as(who, { room: roomId, device: 'dev' + crypto.randomBytes(5).toString('hex') });
  if (s !== 200) throw new Error(`${who} could not join: ${s} ${JSON.stringify(j)}`);
  const page = await (await browser.newContext()).newPage();
  await page.setContent('<!doctype html><title>bench</title>');
  await page.addScriptTag({ url: SITE + 'livekit-client.umd.js' });
  const identity = await page.evaluate(async ({ url, token }) => {
    window.vr = new LivekitClient.Room();
    window.vr.on('disconnected', (reason) => { window.gone = reason; }); // why LiveKit put this client out
    await window.vr.connect(url, token);
    return window.vr.localParticipant.identity;
  }, { url: j.url, token: j.token });
  return {
    identity,
    leave: () => page.evaluate(() => window.vr.disconnect()).catch(() => {}),
    gone: () => page.evaluate(() => (window.gone === undefined ? null : window.gone)).catch(() => null),
  };
}

// the app's window on the virtual display, and clicks into it where the app says its buttons are
// (VOICEROOM_BOXES with VOICEROOM_BOXES_EVERY: the last frame's boxes, in the window's own points)
const X = (args) => execFileSync('xdotool', args, { env: { ...process.env, DISPLAY: ':97' }, encoding: 'utf8' }).trim();
function windowAt() {
  let ids = [];
  try { ids = X(['search', '--onlyvisible', '--name', '^Voice Room [0-9]']).split('\n').filter(Boolean); } catch { return null; }
  if (!ids.length) return null;
  const id = ids[ids.length - 1];
  const g = Object.fromEntries(X(['getwindowgeometry', '--shell', id]).split('\n').map((l) => l.split('=')));
  return { id, x: Number(g.X), y: Number(g.Y) };
}
const boxesOf = (file) => { try { return JSON.parse(fs.readFileSync(file, 'utf8')); } catch { return []; } };
const boxAt = (file, name, ms) => waitFor(() => boxesOf(file).find((b) => b.name === name), ms);
const clickAt = (w, b) => {
  X(['mousemove', String(Math.round(w.x + b.x + b.w / 2)), String(Math.round(w.y + b.y + b.h / 2))]);
  X(['click', '1']);
};
const picture = (w, name) => { try { execFileSync('import', ['-window', w.id, path.join(OUT, name)], { env: { ...process.env, DISPLAY: ':97' } }); } catch { /* checked by png() */ } };

// a stream the way the app reads it (plain http on the bench), for Ben's side of a call the app places
function stream(grant) {
  const events = [];
  const req = http.get({ host: '127.0.0.1', port: PORT, path: '/events?g=' + encodeURIComponent(grant), headers: { accept: 'text/event-stream' } }, (res) => {
    events.status = res.statusCode;
    let buf = '', ev = '', data = '';
    res.setEncoding('utf8');
    res.on('data', (c) => {
      buf += c;
      let i;
      while ((i = buf.indexOf('\n')) >= 0) {
        const line = buf.slice(0, i);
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

const png = (name) => { const f = path.join(OUT, name); return fs.existsSync(f) && fs.statSync(f).size > 10000; };

(async () => {
  const front = spawn('node', [FRONT_JS], { env: { ...process.env, FRONT_PLAIN: '1', FRONT_PORT: String(PORT), UP_PORT: '1', FRONT_ORIGIN: ORIGIN,
    FEED_FILE: path.join(V, 'state/feed.json'), FEED_CHECK: SITE + 'join.php' }, stdio: ['ignore', 'pipe', 'pipe'] });
  let frontLog = '';
  front.stdout.on('data', (d) => { frontLog += d; });
  front.stderr.on('data', (d) => { frontLog += d; });
  browser = await chromium.launch();
  const apps = [];
  try {
    calls: {
    if (process.env.CALLS_ONLY === 'kick') break calls; // only part 9
    check('the stream server started (plain http)', await waitFor(() => frontLog.includes('listening'), 8000), frontLog.trim());
    const ids = { anna: fx.Anna.split('.')[0], ben: fx.Ben.split('.')[0] };
    const lounge = room('Lounge');
    // the address book: Anna and Ben connected; Cara asks Ben; Ben waits for "Nobody Here"
    const key = /#k=([A-Za-z0-9_-]+)/.exec(execFileSync('php', [path.join(V, 'admin.php'), 'person', 'add', 'Cara'], { encoding: 'utf8' }))[1];
    A.cara = { login: (await post({ setup: key, newpw: 'carapw', name: 'Cara' })).j.login };
    await as('anna', { contacts: 'add', name: 'Ben' });
    await as('ben', { contacts: 'accept', id: ids.anna });
    await as('cara', { contacts: 'add', name: 'Ben' });
    await as('ben', { contacts: 'add', name: 'Nobody Here' });

    // 1 Ben's app rings and answers by itself: Ben is in Lounge with Anna
    let ben = app('ben-answer', { VOICEROOM_LOGIN: 'Ben|benpw', VOICEROOM_AUTOANSWER: '1' });
    apps.push(ben);
    check('Ben\'s app listens for his calls', await ben.waitLog(/the join stream listens for this account's calls/));
    check('its stream is open', await ben.waitLog(/join stream open/));
    let anna = await present('anna', lounge);
    let c = await ringUntil('anna', lounge, ids.ben);
    check('Anna rings Ben', !!c);
    check('the app rings', await ben.waitLog(/a call rings, \d+ s left$/m), ben.text().split('\n').filter((l) => /call/.test(l)).join(' | '));
    check('it answers: the call is answered', await waitFor(async () => (await callState('anna', c.id)) === 'answered'));
    check('the app is in Lounge', await ben.waitLog(/joined "Lounge"/));
    check('the join log has Ben\'s join by the call', new RegExp(`OK ip=\\S+ name="Ben" identity=\\S+ person=${ids.ben} room=${lounge} call=${c.id.slice(0, 8)}`).test(joinsLog()));
    ben.kill();
    await anna.leave();
    check('the ended app has left Lounge (LiveKit)', await gone(lounge, ids.ben));
    // CALLS_ONLY=answer: only this first part (the published EXE under Wine: test/voiceroom-gui-wine)
    if (process.env.CALLS_ONLY === 'answer') break calls;

    // 2 the ring card, as Ben sees it (the call then hangs up)
    ben = app('ben-ring', { VOICEROOM_LOGIN: 'Ben|benpw', VOICEROOM_SHOT: path.join(OUT, 'ring.png'), VOICEROOM_SHOT_AT: '13' });
    apps.push(ben);
    await ben.waitLog(/join stream open/);
    check('an app that connects after the first call ended is not rung by it', !/a call rings/.test(ben.text()));
    anna = await present('anna', lounge);
    c = await ringUntil('anna', lounge, ids.ben);
    check('the ring reaches the app for the picture', !!c && await ben.waitLog(/a call rings/));
    check('picture: ring card', (await ben.done()) && png('ring.png'));
    if (c) await as('anna', { call: 'cancel', id: c.id });
    await anna.leave();

    // 3 a missed call: the ring ends by itself at its time (the bench moves its time forward)
    ben = app('ben-missed', { VOICEROOM_LOGIN: 'Ben|benpw' });
    apps.push(ben);
    await ben.waitLog(/join stream open/);
    anna = await present('anna', lounge);
    c = await ringUntil('anna', lounge, ids.ben);
    await ben.waitLog(/a call rings/);
    if (c) await as('anna', { call: 'cancel', id: c.id });
    check('hung up while it rang: the app has a missed call', await ben.waitLog(/a call ended: cancelled/) && await ben.waitLog(/a missed call/));
    ben.kill();
    await anna.leave();

    // in a room the ring sounds once every 7 s (call waiting, as the page and Android), never as the loop, and the
    // microphone sends silence while it plays (0.6.1)
    ben = app('ben-in-room', { VOICEROOM_LOGIN: 'Ben|benpw', VOICEROOM_AUTOJOIN: 'Games|Ben|gamespw' });
    apps.push(ben);
    check('Ben\'s app is in Games', await ben.waitLog(/joined "Games"/, 30000));
    await ben.waitLog(/join stream open/);
    anna = await present('anna', lounge);
    c = await ringUntil('anna', lounge, ids.ben);
    const ringsHeard = () => (ben.text().match(/plop: Ring/g) || []).length;
    check('in a room: the ring sounds once at once, not as the loop', !!c && await waitFor(() => ringsHeard() >= 1, 6000) && !/ring: on/.test(ben.text()),
      ben.text().split('\n').filter((l) => /ring|plop/.test(l)).slice(-4).join(' | '));
    check('...with the microphone silent while it plays', /the ring once, the microphone silent while it sounds/.test(ben.text()));
    check('...and again about 7 s later', await waitFor(() => ringsHeard() >= 2, 12000));
    if (c) await as('anna', { call: 'cancel', id: c.id });
    await ben.waitLog(/a call ended: cancelled/, 8000);
    const heard = ringsHeard();
    await sleep(9000);
    check('hung up: the ring stops', ringsHeard() === heard, `${heard} then ${ringsHeard()}`);
    ben.kill();
    await anna.leave();

    // the switch "Calls ring on this computer" sits where the account is changed: "Name and password" (0.6.1)
    ben = app('ben-account', { VOICEROOM_LOGIN: 'Ben|benpw', VOICEROOM_OPEN: 'account', VOICEROOM_SHOT: path.join(OUT, 'account.png'), VOICEROOM_SHOT_AT: '8' });
    apps.push(ben);
    check('picture: the switch in "Name and password"', (await ben.done()) && png('account.png'));

    // 4 the app places a call from Lounge: Ben's stream gets it; the picture while it rings
    const benGrant = (await as('ben', { listen: true, device: 'benbench01' })).j.grant;
    let bs = stream(benGrant);
    await waitFor(() => bs.events.status === 200, 5000);
    let annaApp = app('anna-calls', { VOICEROOM_LOGIN: 'Anna|annapw', VOICEROOM_AUTOJOIN: 'Lounge|Anna|', VOICEROOM_AUTOCALL: 'Ben',
      VOICEROOM_SHOT: path.join(OUT, 'calling.png'), VOICEROOM_SHOT_AT: '16' });
    apps.push(annaApp);
    check('the app in Lounge calls Ben', await annaApp.waitLog(/calls placed: ringing/, 30000), annaApp.text().split('\n').filter((l) => /call|joined/.test(l)).join(' | '));
    const ring = await waitFor(() => bs.events.find((e) => e.type === 'call' && e.data.from === 'Anna'), 10000);
    check('Ben\'s stream rings, from Anna, Lounge', ring && ring.data.room === 'Lounge', JSON.stringify(ring));
    check('picture: calling, ringing', (await annaApp.done()) && png('calling.png'));
    bs.close();
    await sleep(1500);

    // 5 the same, and Ben answers: the app's line says so
    bs = stream(benGrant);
    await waitFor(() => bs.events.status === 200, 5000);
    annaApp = app('anna-answered', { VOICEROOM_LOGIN: 'Anna|annapw', VOICEROOM_AUTOJOIN: 'Lounge|Anna|', VOICEROOM_AUTOCALL: 'Ben',
      VOICEROOM_SHOT: path.join(OUT, 'answered.png'), VOICEROOM_SHOT_AT: '20' });
    apps.push(annaApp);
    const ring2 = await waitFor(() => bs.events.find((e) => e.type === 'call' && e.data.from === 'Anna' && e.data.call !== (ring && ring.data.call)), 30000);
    const ans = ring2 && (await as('ben', { call: 'answer', id: ring2.data.call, device: 'benbench01' }));
    check('Ben answers the app\'s call', ans && ans.s === 200 && ans.j.room_id === lounge);
    check('picture: calling, answered', (await annaApp.done()) && png('answered.png'));
    bs.close();
    await sleep(1500);

    // 5b Ben declines: Anna's line for him goes at once (owner: «The account called is only visible while calling and
    // if joined, not after call didnt come trhough»; 0.6.2)
    bs = stream(benGrant);
    await waitFor(() => bs.events.status === 200, 5000);
    annaApp = app('anna-declined', { VOICEROOM_LOGIN: 'Anna|annapw', VOICEROOM_AUTOJOIN: 'Lounge|Anna|', VOICEROOM_AUTOCALL: 'Ben',
      VOICEROOM_SHOT: path.join(OUT, 'declined.png'), VOICEROOM_SHOT_AT: '18' });
    apps.push(annaApp);
    const seen = [ring, ring2].filter(Boolean).map((r) => r.data.call);
    const ring3 = await waitFor(() => bs.events.find((e) => e.type === 'call' && e.data.from === 'Anna' && !seen.includes(e.data.call)), 30000);
    const dec = ring3 && (await as('ben', { call: 'decline', id: ring3.data.call }));
    check('Ben declines the app\'s call', !!dec && dec.j.state === 'declined', JSON.stringify(dec && dec.j));
    check('the app sees it declined, and its line goes', await annaApp.waitLog(/a call you placed: ringing -> declined/, 8000));
    check('picture: no line after the decline', (await annaApp.done()) && png('declined.png'));
    bs.close();
    await sleep(1500);

    // the owner (owner 2026-11-24: «Owner sees all also»): he calls Cara, who never accepted him; his address book
    // holds every account
    const cs = stream((await as('cara', { listen: true, device: 'carabench1' })).j.grant);
    await waitFor(() => cs.events.status === 200, 5000);
    const boss = app('boss-calls', { VOICEROOM_LOGIN: 'Boss|ownerpass', VOICEROOM_AUTOJOIN: 'Lounge|Boss|', VOICEROOM_AUTOCALL: 'Cara' });
    apps.push(boss);
    const fromBoss = await waitFor(() => cs.events.find((e) => e.type === 'call' && e.data.from === 'Boss'), 30000);
    check('the owner\'s app calls Cara, who never accepted him', !!fromBoss, boss.text().split('\n').filter((l) => /call|joined/.test(l)).join(' | '));
    boss.kill();
    cs.close();
    const bossBook = app('boss-contacts', { VOICEROOM_LOGIN: 'Boss|ownerpass', VOICEROOM_OPEN: 'contacts', VOICEROOM_SHOT: path.join(OUT, 'owner-contacts.png'), VOICEROOM_SHOT_AT: '9' });
    apps.push(bossBook);
    check('picture: the owner\'s address book', (await bossBook.done()) && png('owner-contacts.png'));
    const bossDash = app('boss-dash', { VOICEROOM_LOGIN: 'Boss|ownerpass', VOICEROOM_OPEN: 'owner', VOICEROOM_SHOT: path.join(OUT, 'owner-dash.png'), VOICEROOM_SHOT_AT: '10' });
    apps.push(bossDash);
    check('picture: the owner\'s switch on top of his dashboard', (await bossDash.done()) && png('owner-dash.png'));

    // 6 the address book; 7 the call picker in a room
    ben = app('ben-contacts', { VOICEROOM_LOGIN: 'Ben|benpw', VOICEROOM_OPEN: 'contacts', VOICEROOM_SHOT: path.join(OUT, 'contacts.png'), VOICEROOM_SHOT_AT: '9' });
    apps.push(ben);
    check('picture: address book', (await ben.done()) && png('contacts.png'));
    annaApp = app('anna-picker', { VOICEROOM_LOGIN: 'Anna|annapw', VOICEROOM_AUTOJOIN: 'Lounge|Anna|', VOICEROOM_OPEN: 'call',
      VOICEROOM_SHOT: path.join(OUT, 'picker.png'), VOICEROOM_SHOT_AT: '14' });
    apps.push(annaApp);
    check('picture: call picker', (await annaApp.done()) && png('picker.png'));

    // 8 open contact requests: a number on the account name (0.6.3, the owner: «also make a info number showing
    // on account name if there is a contact request»). Cara's request from the start is still open; then Dan asks
    // through the join stream, and the number follows at once (not with the session's next 10 s round).
    ben = app('ben-badge', { VOICEROOM_LOGIN: 'Ben|benpw', VOICEROOM_SHOT: path.join(OUT, 'badge.png'), VOICEROOM_SHOT_AT: '14' });
    apps.push(ben);
    const contactLines = () => ben.text().split('\n').filter((l) => /contact/.test(l)).join(' | ');
    check('the name counts Cara\'s open request', await ben.waitLog(/contacts: 1 request waiting/), contactLines());
    check('its stream is open for the next one', await ben.waitLog(/join stream open/));
    const dkey = /#k=([A-Za-z0-9_-]+)/.exec(execFileSync('php', [path.join(V, 'admin.php'), 'person', 'add', 'Dan'], { encoding: 'utf8' }))[1];
    A.dan = { login: (await post({ setup: dkey, newpw: 'danpw', name: 'Dan' })).j.login };
    const asked = Date.now();
    await as('dan', { contacts: 'add', name: 'Ben' });
    const two = await ben.waitLog(/contacts: 2 requests waiting/, 9000);
    const took = Date.now() - asked;
    check(`Dan asks too: the number is 2 at once (${took} ms after his request)`, two && took < 5000, contactLines());
    check('picture: the number on the name', (await ben.done()) && png('badge.png'));

    }

    // 9 the owner removes someone (0.6.7, the owner 2026-11-25: «remove button for owner account doesnt work for
    // users. owner has to be able to kick out users»: until 0.6.6 the app asked in a line under the list, which went
    // unanswered, and nothing reached the site). By real clicks on the window: Remove on Ben's row asks in a dialog;
    // Escape keeps him in; Remove in the dialog puts him out, and his client hears that it was removed. Also in the
    // run of the published EXE under Wine (CALLS_ONLY=answer), as the owner uses the Windows app.
    kick: {
      for (const a of apps) a.kill();
      await sleep(2000);
      const benIn = await present('ben', room('Lounge'));
      const PILL = 'kick:pill:' + benIn.identity; // his row's Remove (an app ended earlier may still be listed)
      const bx = path.join(OUT, 'boss-kick.boxes.json');
      fs.rmSync(bx, { force: true });
      const bossK = app('boss-kick', { VOICEROOM_LOGIN: 'Boss|ownerpass', VOICEROOM_AUTOJOIN: 'Lounge|Boss|', VOICEROOM_BOXES: bx, VOICEROOM_BOXES_EVERY: '1' });
      apps.push(bossK);
      const pill = await boxAt(bx, PILL, 45000);
      await sleep(800);
      const w = windowAt();
      check('the owner\'s app shows Remove on Ben\'s row', !!pill && !!w, bossK.text().split('\n').filter((l) => /joined|owner|could not/.test(l)).join(' | '));
      if (!pill || !w) break kick;
      clickAt(w, pill);
      const ask = await boxAt(bx, 'kick:confirm', 8000);
      await sleep(600);
      check('Remove asks first, in a dialog over the window', !!ask);
      picture(w, 'kick-dialog.png');
      check('picture: the dialog', png('kick-dialog.png'));
      try { X(['windowfocus', w.id]); } catch { /* a display without a window manager: the key goes where the pointer is */ }
      X(['key', 'Escape']);
      const closed = await waitFor(() => !boxesOf(bx).some((b) => b.name === 'kick:confirm'), 5000);
      await sleep(1500);
      const still = await benIn.gone();
      const none = !/OWNER removed "Ben"/.test(joinsLog());
      picture(w, 'kick-escaped.png');
      check('Escape closes it and Ben stays in', !!closed && still === null && none, `closed=${!!closed} gone=${still} removed=${!none}`);
      clickAt(w, (await boxAt(bx, PILL, 5000)) || pill);
      const ask2 = await boxAt(bx, 'kick:confirm', 8000);
      await sleep(600);
      if (ask2) clickAt(w, boxesOf(bx).find((b) => b.name === 'kick:confirm') || ask2);
      const removed = await waitFor(() => /OWNER removed "Ben" room=\S+ status=200/.test(joinsLog()), 10000);
      check('Remove in the dialog: the site removes Ben', !!removed, joinsLog().split('\n').filter((l) => /OWNER/.test(l)).slice(-3).join(' | '));
      const reason = await waitFor(() => benIn.gone(), 10000);
      check('Ben\'s client is told it was removed (LiveKit reason 4)', reason === 4, String(reason));
      check('the app logs it', await bossK.waitLog(/owner tools: removing someone from the room/, 3000));
      const after = await waitFor(() => !boxesOf(bx).some((b) => b.name === PILL), 8000);
      check('Ben\'s row is gone from the owner\'s list', !!after);
      bossK.kill();
    }
    check('no app stopped unexpectedly', !apps.some((a) => /panicked|stopped unexpectedly/.test(a.text())));
  } catch (e) {
    fails++;
    console.log('FAIL (stopped)', e.stack);
  } finally {
    for (const a of apps) a.kill();
    await browser.close().catch(() => {});
    front.kill();
  }
  console.log(fails ? `${fails} FAILED` : 'all passed');
  process.exit(fails ? 1 : 0);
})();
