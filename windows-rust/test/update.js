#!/usr/bin/env node
// test/update.js: the Windows app updates itself (0.6.6, src/app/update.rs), on the bench.
//
// A small server stands in for voice.entrosana.com/download/ (windows-native.json and the EXE). The apps under test
// are built with --features bench-update-key: they trust the bench's test key (KEY: a PEM made on e14 for the bench,
// no secret), never the release key. Nothing here reaches the live site.
//   BIN_LINUX  the Linux app: what is taken and what not, a stale offer (0.6.9), never in a room, the notice
//   EXE_WIN    the Windows EXE: one real update under Wine (it replaces itself and starts again)
//   SITE       the calls bench (rooms and logins for "never in a room")
'use strict';
const fs = require('fs');
const path = require('path');
const http = require('http');
const crypto = require('crypto');
const { spawn } = require('child_process');

const OUT = process.env.OUT || path.join(__dirname, 'out', 'update');
const SITE = (process.env.SITE || 'http://localhost:8795/').replace(/\/?$/, '/');
const PORT = Number(process.env.UPDATE_PORT || 18799);
const BIN = process.env.BIN_LINUX;
const EXE = process.env.EXE_WIN;
const KEY = crypto.createPrivateKey(fs.readFileSync(process.env.KEY));
const OURS = process.env.OURS || '0.6.6';
const NEWER = `${OURS}.1`;   // the version the tests offer as newer
const WINE = process.env.WINE_X || path.join(process.env.HOME, 'rust-toolchain', 'bin', 'wine-vr-x');
fs.mkdirSync(OUT, { recursive: true });

let fails = 0;
const check = (label, cond, extra = '') => { if (!cond) fails++; console.log(`${cond ? 'PASS' : 'FAIL'} ${label}${extra ? '  ' + extra : ''}`); };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const waitFor = async (fn, ms) => { const t = Date.now(); while (Date.now() - t < ms) { if (fn()) return true; await sleep(250); } return false; };
const sha = (b) => crypto.createHash('sha256').update(b).digest('hex');
const esc = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

// what the server hands out; downloads of the EXE are counted, and after the first one it can offer something else;
// looks at the version file are counted too, and after the n-th one it can publish another version (switchAfterJson:
// {n, json, exe}), as a publish between the app's look and its download does
const served = { json: null, exe: Buffer.alloc(0), exeGets: 0, afterFirstExe: null, jsonGets: 0, switchAfterJson: null };
const server = http.createServer((req, res) => {
  const u = req.url.split('?')[0];
  if (u === '/download/windows-native.json' && served.json) {
    served.jsonGets++;
    res.writeHead(200, { 'content-type': 'application/json', 'cache-control': 'no-cache' });
    res.end(JSON.stringify(served.json));
    const s = served.switchAfterJson;
    if (s && served.jsonGets >= s.n) {
      served.json = s.json;
      served.exe = s.exe;
      served.switchAfterJson = null;
    }
    return;
  }
  if (u === '/download/VoiceRoomNative.exe') {
    served.exeGets++;
    res.writeHead(200, { 'content-type': 'application/octet-stream', 'content-length': served.exe.length });
    res.end(served.exe);
    if (served.afterFirstExe) {
      served.json = served.afterFirstExe;
      served.afterFirstExe = null;
    }
    return;
  }
  res.writeHead(404);
  res.end();
});

// the signed text, as update.rs payload and publish.sh write it
const payload = (o) => `voiceroom-native-update\n${o.version}\nVoiceRoomNative.exe\n${o.size}\n${o.sha256}\n`;
/** A version file for `buf` as `version`, signed over `over` (default: itself) with `key` (default: the bench's). */
function versionFile(version, buf, { over = null, key = KEY } = {}) {
  const o = { version, exe: 'VoiceRoomNative.exe', size: buf.length, sha256: sha(buf) };
  const sig = crypto.sign(null, Buffer.from(payload(over || o)), key).toString('base64');
  return { ...o, key: '1', sig };
}

/** The app in a folder of its own (an update is downloaded beside it); its log is the file it writes there. */
function app(name, env = {}, bin = BIN, wine = false) {
  const dir = path.join(OUT, name);
  fs.rmSync(dir, { recursive: true, force: true });
  fs.mkdirSync(dir, { recursive: true });
  const exe = path.join(dir, wine ? 'VoiceRoomNative.exe' : 'voiceroom');
  fs.copyFileSync(bin, exe);
  fs.chmodSync(exe, 0o755);
  const e = { ...process.env, DISPLAY: ':97', PULSE_SERVER: 'unix:/nonexistent', ALSA_CONFIG_PATH: '/nonexistent',
    VOICEROOM_SITE: SITE.replace(/\/$/, ''), VOICEROOM_DATA: dir, VOICEROOM_TEST_TONE: '1', VOICEROOM_MULTI: '1',
    VOICEROOM_NO_TRAY: '1', VOICEROOM_UPDATE_BASE: `http://127.0.0.1:${PORT}/download/`, ...env };
  delete e.XDG_RUNTIME_DIR;
  delete e.WAYLAND_DISPLAY;
  const out = fs.openSync(path.join(dir, 'stdout.txt'), 'w');
  const p = spawn(wine ? WINE : exe, wine ? [exe] : [], { env: e, stdio: ['ignore', out, out] });
  const logf = path.join(dir, 'voiceroom-native-log.txt');
  const text = () => (fs.existsSync(logf) ? fs.readFileSync(logf, 'utf8') : '');
  return {
    dir, text,
    waitLog: (re, ms = 30000) => waitFor(() => re.test(text()), ms),
    kill: () => { try { p.kill(); } catch { /* gone */ } },
    done: (ms = 40000) => Promise.race([new Promise((r) => (p.exitCode !== null ? r(true) : p.on('exit', () => r(true)))), sleep(ms).then(() => false)]),
  };
}
const lines = (a) => a.text().split('\n').filter((l) => /update:|the app ends/.test(l)).map((l) => l.replace(/^.*?\] /, '')).join(' | ');

(async () => {
  await new Promise((r) => server.listen(PORT, '127.0.0.1', r));
  const bufA = fs.readFileSync(EXE);                 // a real EXE as the bytes of "the new version"
  const bufB = Buffer.from(bufA);                    // the same size, other bytes
  bufB[bufB.length - 1] ^= 0xff;
  const other = crypto.generateKeyPairSync('ed25519').privateKey;
  let a;
  try {
    // 1 forged: signed with another key
    served.json = versionFile(NEWER, bufA, { key: other });
    served.exe = bufA;
    a = app('forged');
    check('a forged signature: not taken', await a.waitLog(/update: not taken \(the signature does not hold/), lines(a));
    check('  and no notice', !/is available/.test(a.text()));
    a.kill();

    // 2 older and the same version, properly signed
    served.json = versionFile('0.6.4', bufA);
    a = app('older');
    check('an older version, signed: nothing newer', await a.waitLog(new RegExp(`update: nothing newer than ${esc(OURS)}`)), lines(a));
    a.kill();
    served.json = versionFile(OURS, bufA);
    a = app('same');
    check('the same version, signed: nothing newer', await a.waitLog(new RegExp(`update: nothing newer than ${esc(OURS)}`)), lines(a));
    a.kill();

    // 3 an old file's signature under a version raised by hand
    served.json = versionFile(NEWER, bufA, { over: { version: '0.6.4', size: bufA.length, sha256: sha(bufA) } });
    a = app('raised');
    check('an old signature under a raised version: not taken', await a.waitLog(/update: not taken \(the signature does not hold/), lines(a));
    check('  and no notice', !/is available/.test(a.text()));
    a.kill();

    // 4 a signed offer, but the server hands out other bytes: downloaded, refused, nothing left beside the app
    served.json = versionFile(NEWER, bufA);
    served.exe = bufB;
    a = app('wrong-file', { VOICEROOM_AUTOUPDATE: '1' });
    check('a signed offer is shown', await a.waitLog(new RegExp(`update: Voice Room native ${esc(NEWER)} is available`)), lines(a));
    check('the wrong file: downloaded and refused', await a.waitLog(/update: not done \(.*not the signed one/), lines(a));
    check('  nothing is left beside the app', !fs.existsSync(path.join(a.dir, 'VoiceRoomNative.exe.new')));
    a.kill();

    // 4b the offer went stale: another version is published after the app's look (the owner's 0.6.6 was offered
    // 0.6.7, then 0.6.8 went up: "The download was not the signed file" at every try, up to 0.6.8). From 0.6.9 the
    // app looks again before downloading and takes that offer.
    const NEWER2 = `${OURS}.2`;
    served.json = versionFile(NEWER, bufA);
    served.exe = bufA;
    served.jsonGets = 0;
    served.switchAfterJson = { n: 1, json: versionFile(NEWER2, bufB), exe: bufB };
    a = app('stale-offer', { VOICEROOM_AUTOUPDATE: '1' });
    check(`stale offer: the first look offers ${NEWER}`, await a.waitLog(new RegExp(`update: Voice Room native ${esc(NEWER)} is available`)), lines(a));
    check(`  before downloading it looks again and takes ${NEWER2}`, await a.waitLog(new RegExp(`update: the offer changed since the last look: ${esc(NEWER)} → ${esc(NEWER2)}`)), lines(a));
    check(`  ${NEWER2} is downloaded and checked`, await a.waitLog(new RegExp(`update: ${esc(NEWER2)} downloaded and checked`)), lines(a));
    check('  no "not the signed file" on the way', !/not done/.test(a.text()), lines(a));
    a.kill();

    // 4c another version is published right after that second look (during the download): the file is not the
    // offered one, the app looks once more and takes that offer once
    served.json = versionFile(NEWER, bufA);
    served.exe = bufA;
    served.jsonGets = 0;
    served.switchAfterJson = { n: 2, json: versionFile(NEWER2, bufB), exe: bufB };
    a = app('published-meanwhile', { VOICEROOM_AUTOUPDATE: '1' });
    check('published meanwhile: the file is not the offered one, it looks once more', await a.waitLog(/update: the download was not the offered file .*looking once more/), lines(a));
    check(`  the offer changed meanwhile to ${NEWER2}`, await a.waitLog(new RegExp(`update: the offer changed meanwhile: ${esc(NEWER)} → ${esc(NEWER2)}`)), lines(a));
    check(`  ${NEWER2} is downloaded and checked`, await a.waitLog(new RegExp(`update: ${esc(NEWER2)} downloaded and checked`)), lines(a));
    a.kill();
    served.switchAfterJson = null;

    // 5 never in a room: in Lounge from the start, a valid offer waiting (the first look would come after 10 s)
    served.json = versionFile(NEWER, bufA);
    served.exe = bufA;
    a = app('in-room', { VOICEROOM_LOGIN: 'Anna|annapw', VOICEROOM_AUTOJOIN: 'Lounge|Anna|' });
    const joined = await a.waitLog(/joined "Lounge"/, 40000);
    await sleep(25000);
    check('in a room (25 s, past the first look): no look at all', joined && !/update:/.test(a.text()), joined ? lines(a) || 'nothing' : 'did not join');
    a.kill();

    // 6 the notice as a picture; then taken by itself (the Linux build downloads, checks and stops there)
    a = app('notice', { VOICEROOM_SHOT: path.join(OUT, 'notice.png'), VOICEROOM_SHOT_AT: '16' });
    check(`the notice: "Voice Room native ${NEWER} is available."`, await a.waitLog(/is available/), lines(a));
    check('picture: the notice in the join card', (await a.done()) && fs.existsSync(path.join(OUT, 'notice.png')));
    a = app('take-linux', { VOICEROOM_AUTOUPDATE: '1' });
    check('taken: downloaded and checked', await a.waitLog(new RegExp(`update: ${esc(NEWER)} downloaded and checked`)), lines(a));
    check('  the Linux build stops there', await a.waitLog(/replacing itself is the Windows app's part/), lines(a));
    check('  and keeps no copy', !fs.existsSync(path.join(a.dir, 'VoiceRoomNative.exe.new')));
    a.kill();

    // 7 one real update under Wine: the EXE replaces itself and starts again. The new file is the same build with
    // bytes after its end (another file that still runs); after its download the server offers nothing newer, or
    // the new one would update once more. The new one takes its picture and ends (VOICEROOM_SHOT is inherited).
    const winNew = Buffer.concat([fs.readFileSync(EXE), crypto.randomBytes(4096)]);
    served.json = versionFile(NEWER, winNew);
    served.exe = winNew;
    served.exeGets = 0;
    served.afterFirstExe = versionFile(OURS, winNew);
    const w = app('wine-swap', { VOICEROOM_AUTOUPDATE: '1', VOICEROOM_SHOT: path.join(OUT, 'after-update.png'), VOICEROOM_SHOT_AT: '30' }, EXE, true);
    check('Wine: the offer is seen', await w.waitLog(new RegExp(`update: Voice Room native ${esc(NEWER)} is available`), 90000), lines(w));
    check('Wine: downloaded and checked', await w.waitLog(new RegExp(`update: ${esc(NEWER)} downloaded and checked`), 60000), lines(w));
    check('Wine: the new version is started, the old one ends', await w.waitLog(/is started, this one ends/, 30000), lines(w));
    check('Wine: the new one waited for the old one and started', await w.waitLog(/update: started as \S+ after process \d+ ended/, 60000), lines(w));
    check('Wine: the old file is removed', await w.waitLog(/the old version's file is removed/, 30000), lines(w));
    const now = fs.readFileSync(path.join(w.dir, 'VoiceRoomNative.exe'));
    check('Wine: the EXE in the folder is the new file', sha(now) === sha(winNew), sha(now).slice(0, 16));
    check('Wine: no .old and no .new left', !fs.existsSync(path.join(w.dir, 'VoiceRoomNative.exe.old')) && !fs.existsSync(path.join(w.dir, 'VoiceRoomNative.exe.new')));
    check('Wine: the EXE was downloaded once', served.exeGets === 1, String(served.exeGets));
    check('picture: the new version, running', await waitFor(() => fs.existsSync(path.join(OUT, 'after-update.png')), 90000));
  } catch (e) {
    fails++;
    console.log('FAIL the test itself stopped: ' + (e.stack || e));
    if (a) a.kill();
  }
  server.close();
  console.log(fails ? `${fails} FAILED` : 'all passed');
  process.exit(fails ? 1 : 0);
})();
