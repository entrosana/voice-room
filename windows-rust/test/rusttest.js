// The native client (Rust, LiveKit's engine, no browser) on the bench, never the live rooms.
// It is paired with browser peers that send pure tones from fake microphones; the native client's
// own test tone is 880 Hz. "Hears" always means: after decryption and decoding, the right tone.
//   RB=<rooms bench folder> ./prep.sh && NODE_PATH=~/browser-harness/node_modules RB=<same> BIN=../target/release/voiceroom-cli node rusttest.js
//   The Windows EXE under Wine: BIN=./voiceroom-wine LISTEN=../target/release/voiceroom-cli
const { chromium } = require('playwright');
const { spawn, spawnSync } = require('child_process');
const path = require('path');
const fs = require('fs');
const RB = process.env.RB;   // the rooms bench folder (setup.sh, sync.sh, fixture.py, spectrum.js, tone_*.wav)
const spectrum = require(RB + '/spectrum.js');
const SITE = 'http://localhost:8790/', BIN = process.env.BIN, PW = 'crypt pw 9';
const LISTEN = process.env.LISTEN || BIN;   // the two listeners of step 5 (they record to a folder: a Linux build is simplest)
const RUN = Array.from({ length: 3 }, () => 'abcdefghjkmnpqrstuvwxyz'[Math.floor(Math.random() * 23)]).join('');
let fails = 0;
const check = (l, c, x = '') => { if (!c) fails++; console.log(`${c ? 'PASS' : 'FAIL'} ${l}${x ? '  ' + x : ''}`); };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const hears = (spec, who, hz) => !!(spec && spec[who] && typeof spec[who] === 'object' && Math.abs(spec[who].hz - hz) <= 20 && spec[who].share > 0.25);

// run the native client; resolves when it exits. started: a promise that resolves once it says "joined"
function rust(args, bin = BIN) {
  const p = spawn(bin, args, { stdio: ['ignore', 'pipe', 'pipe'] });
  let out = '', err = '', joinedResolve; const started = new Promise((r) => { joinedResolve = r; });
  p.stdout.on('data', (d) => { out += d; });
  p.stderr.on('data', (d) => { err += d; if (err.includes('joined "')) joinedResolve(true); });
  const done = new Promise((resolve) => p.on('close', (code) => {
    joinedResolve(false);
    let json = null; try { json = JSON.parse(out.trim().split('\n').pop()); } catch (_) { /* not a join report */ }
    resolve({ code, out, err, json });
  }));
  return { done, started, kill: () => p.kill('SIGINT') };
}
const join = (name, extra, bin = BIN) => rust(['join', '--site', SITE, '--name', name, '--json', ...extra], bin);
const heard = (r, who) => (r.json && r.json.heard && r.json.heard[who]) || null;

async function person(tone, view) {
  const b = await chromium.launch({ args: ['--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream', '--autoplay-policy=no-user-gesture-required',
    `--use-file-for-fake-audio-capture=${RB}/tone_${tone}.wav`] });
  const ctx = await b.newContext(Object.assign({ permissions: ['microphone'] }, view));
  const p = await ctx.newPage();
  const errs = []; p.on('pageerror', (e) => errs.push(e.message));
  return { b, p, errs };
}
const connected = (p) => p.waitForFunction(() => !document.getElementById('room').hidden && document.getElementById('status').textContent === 'Connected', null, { timeout: 20000 });
async function pick(p, name) {
  const v = await p.$$eval('#roomList .roomopt', (bs, n) => bs.find((x) => x.querySelector('.rname').textContent === n).dataset.id, name);
  await p.click('#roomBtn'); await p.click(`#roomList .roomopt[data-id="${v}"]`);
  await p.waitForFunction(() => document.getElementById('roomList').hidden);
}
async function login(p, user, pw) {
  await p.goto(SITE);
  await p.click('#acctBtn'); await p.fill('#loginName', user); await p.fill('#loginPw', pw);
  await p.click('#loginForm button[type=submit]');
  await p.waitForSelector('#keyFields:not([hidden])');
}
async function enterCrypt(p) {
  await p.goto(SITE + '#crypt');
  await p.waitForFunction(() => (document.querySelector('#roomList [aria-selected="true"] .rname') || {}).textContent === 'Crypt', null, { timeout: 15000 });
  await p.fill('#roomPw', PW); await p.click('#joinBtn'); await connected(p);
}
const inList = (p, name) => p.evaluate((n) => [...document.querySelectorAll('#people li')].some((li) => (li.dataset.name || li.textContent).includes(n)), name);
const waitInList = (p, name, want, ms = 15000) => p.waitForFunction(({ n, w }) => [...document.querySelectorAll('#people li')].some((li) => (li.dataset.name || li.textContent).includes(n)) === w, { n: name, w: want }, { timeout: ms }).then(() => true, () => false);
const redMsg = (p) => p.evaluate(() => { const m = document.getElementById('roomMsg'); const t = m.textContent; m.textContent = ''; return t; });

(async () => {
  const open = [];
  try {
    // ---- 0 the program itself
    let r = await rust(['selftest']).done;
    check('0 key derivation matches the server\'s vectors', r.code === 0 && (r.out.match(/OK/g) || []).length === 2, r.out.trim().replace(/\n/g, ' | '));
    r = await rust(['rooms', '--site', SITE]).done;
    check('0 room list: Main room, Games, Lounge', r.code === 0 && /Main room/.test(r.out) && /Games/.test(r.out) && /Lounge/.test(r.out));

    // ---- 1 doors
    r = await join('Rdoor' + RUN, ['--password', 'wrong', '--mic', 'none', '--seconds', '1']).done;
    check('1 main room, wrong password: refused', r.code === 1 && /wrong password/.test(r.err), r.err.trim().split('\n').pop());
    r = await join('Rdoor' + RUN, ['--password', 'mainpass', '--mic', 'none', '--seconds', '2']).done;
    check('1 main room, right password: in', r.code === 0 && r.json && r.json.room === 'Main room' && r.json.e2ee === false, r.err.trim().split('\n')[0]);
    r = await join('Rgame' + RUN, ['--room', 'Games', '--password', 'mainpass', '--mic', 'none', '--seconds', '1']).done;
    check('1 Games (own password), main password: refused', r.code === 1 && /wrong password/.test(r.err));
    r = await join('Rgame' + RUN, ['--room', 'Games', '--password', 'gamespw', '--mic', 'none', '--seconds', '2']).done;
    check('1 Games, its own password: in', r.code === 0 && r.json && r.json.room === 'Games');

    // ---- 2 an open room with a browser peer
    const wanda = await person(440, { viewport: { width: 454, height: 900 } }); open.push(wanda);
    await wanda.p.goto(SITE); await wanda.p.waitForSelector('#roomRow:not([hidden])');
    await pick(wanda.p, 'Lounge'); await wanda.p.fill('#name', 'Wanda' + RUN); await wanda.p.click('#joinBtn'); await connected(wanda.p);
    let c = join('Rusty' + RUN, ['--room', 'Lounge', '--mic', 'tone', '--seconds', '16']);
    check('2 Lounge: the page lists the native client', await waitInList(wanda.p, 'Rusty' + RUN, true));
    await sleep(2500);
    let spec = await spectrum(wanda.p, 'page');
    check('2 Lounge: the browser hears the native client (880 Hz)', hears(spec, 'Rusty' + RUN, 880), JSON.stringify(spec));
    r = await c.done;
    let h = heard(r, 'Wanda' + RUN);
    check('2 Lounge: the native client hears the browser (440 Hz)', !!h && h.tone_hz === 440 && h.tone_share > 0.25, JSON.stringify(h));
    check('2 Lounge: it sent sound, unencrypted room, backup copies (RED) as the server says', r.json && r.json.sent.bytes > 20000 && r.json.e2ee === false && r.json.red === true, r.json ? JSON.stringify(r.json.sent) : r.err);
    check('2 Lounge: after it leaves, the page drops it', await waitInList(wanda.p, 'Rusty' + RUN, false));
    check('2 Lounge: no page errors', wanda.errs.length === 0, wanda.errs.join(' | '));
    await wanda.b.close(); open.pop();

    // ---- 3 an end-to-end encrypted room (the owner makes it on the bench dashboard, as on the live site)
    const boss = await person(440, { viewport: { width: 454, height: 900 } }); open.push(boss);
    await login(boss.p, 'Boss', 'ownerpass');
    await boss.p.goto(SITE + 'owner');
    await boss.p.fill('#rname', 'Crypt'); await boss.p.fill('#rpass', PW);
    await boss.p.check('form.padd.pwform input[name="e2ee"]');
    await boss.p.click('form.padd.pwform button[type="submit"]'); await boss.p.waitForLoadState();
    await boss.p.waitForSelector('text=end-to-end encrypted: its password never reached', { timeout: 20000 });
    await enterCrypt(boss.p);
    r = await join('Rno' + RUN, ['--room', 'crypt', '--password', 'not it', '--mic', 'none', '--seconds', '1']).done;
    check('3 Crypt, wrong password: refused', r.code === 1 && /wrong password for this encrypted room/.test(r.err), r.err.trim().split('\n').pop());
    c = join('Rcrypt' + RUN, ['--room', 'crypt', '--password', PW, '--mic', 'tone', '--seconds', '18']);
    check('3 Crypt: the page lists the native client', await waitInList(boss.p, 'Rcrypt' + RUN, true));
    await sleep(2500);
    spec = await spectrum(boss.p, 'page');
    check('3 Crypt: the browser hears the native client decrypted (880 Hz)', hears(spec, 'Rcrypt' + RUN, 880), JSON.stringify(spec));
    let msg = await redMsg(boss.p);
    check('3 Crypt: no decryption message on the page', !msg.includes('decrypted'), `"${msg}"`);
    r = await c.done;
    h = heard(r, 'Boss');
    check('3 Crypt: the native client hears the browser decrypted (440 Hz)', !!h && h.tone_hz === 440 && h.tone_share > 0.25 && (h.clear_tone_blocks['440'] || 0) > 30, JSON.stringify(h));
    check('3 Crypt: reported as encrypted, key derived on the device, no RED', r.json && r.json.e2ee === true && r.json.key_ms > 0 && r.json.red === false, r.json ? `key in ${r.json.key_ms} ms` : r.err);
    const states = r.json ? r.json.log.filter((e) => e.event === 'e2ee').map((e) => `${e.who}:${e.state}`) : [];
    check('3 Crypt: encryption state Ok for both, never a failure', states.some((s) => s.endsWith(':Ok')) && !states.some((s) => /Failed|MissingKey|InternalError/.test(s)), states.join(', '));
    await waitInList(boss.p, 'Rcrypt' + RUN, false);

    // ---- 4 control: the right proof but a WRONG key. Nothing may be understood in either direction.
    await redMsg(boss.p);
    c = join('Rbad' + RUN, ['--room', 'crypt', '--password', PW, '--mic', 'tone', '--seconds', '14', '--test-wrong-key']);
    check('4 wrong key: it gets into the room (the proof is right)', await waitInList(boss.p, 'Rbad' + RUN, true));
    await sleep(2500);
    spec = await spectrum(boss.p, 'page');
    check('4 wrong key: the browser does NOT hear its tone', !hears(spec, 'Rbad' + RUN, 880), JSON.stringify(spec));
    msg = await redMsg(boss.p);
    check('4 wrong key: the page says whose audio could not be decrypted', msg.includes('decrypted') && msg.includes('Rbad' + RUN), `"${msg}"`);
    r = await c.done;
    h = heard(r, 'Boss');
    check('4 wrong key: it does NOT hear the browser\'s tone', !h || !(h.clear_tone_blocks && h.clear_tone_blocks['440']), JSON.stringify(h));
    await waitInList(boss.p, 'Rbad' + RUN, false);
    await sleep(7000); await redMsg(boss.p);

    // ---- 5 from the very first frame: a listener WITHOUT the key is in the room before the native client
    //        starts talking, and records what it receives. If the client sent anything unencrypted, at the start
    //        or later, the recording would hold a clean stretch of its tone. It is scanned sample by sample
    //        (sinescan.py). The coarse per-block count is printed too: undecryptable sound decodes to noise that
    //        now and then resembles a tone for one 20 ms block, at any frequency, so that count is not the test.
    const rec = path.join(__dirname, 'rec5-' + RUN); fs.mkdirSync(rec, { recursive: true });
    const lurk = join('Rlurk' + RUN, ['--room', 'crypt', '--password', PW, '--mic', 'none', '--seconds', '17', '--test-no-e2ee', '--record', rec], LISTEN);
    const keyed = join('Rkey' + RUN, ['--room', 'crypt', '--password', PW, '--mic', 'none', '--seconds', '17'], LISTEN);
    check('5 both listeners are in before the talker', (await lurk.started) && (await keyed.started));
    await sleep(2000);
    const talk = join('Rtalk' + RUN, ['--room', 'crypt', '--password', PW, '--mic', 'tone', '--seconds', '9']);
    const [rl, rk, rt] = await Promise.all([lurk.done, keyed.done, talk.done]);
    const hk = heard(rk, 'Rtalk' + RUN), hl = heard(rl, 'Rtalk' + RUN);
    check('5 the talker sent sound', rt.json && rt.json.sent.bytes > 20000, rt.json ? JSON.stringify(rt.json.sent) : rt.err);
    check('5 with the key: the tone is heard, from the start', !!hk && (hk.clear_tone_blocks['880'] || 0) > 300 && hk.first_tone_block['880'] <= 3, JSON.stringify(hk));
    const scan = (spawnSync('python3', ['-I', path.join(__dirname, 'sinescan.py'), path.join(rec, `Rtalk${RUN}.s16`), '880,440,1320'], { encoding: 'utf8' }).stdout || '').trim();
    const clean = +((/\b880 Hz: (\d+) clean/.exec(scan) || [0, -1])[1]);
    check('5 without the key: sound arrives, but not one clean stretch of the tone (sample by sample)', !!hl && hl.blocks > 300 && clean === 0, `${scan} · coarse 20 ms count: ${JSON.stringify(hl && hl.clear_tone_blocks)}`);
    fs.rmSync(rec, { recursive: true, force: true });
    check('5 no page errors at the owner', boss.errs.length === 0, boss.errs.join(' | '));
  } catch (e) {
    fails++; console.log('ERROR', e.message.split('\n')[0]);
  } finally {
    for (const x of open) await x.b.close().catch(() => {});
  }
  console.log(fails ? `${fails} FAILED` : 'ALL PASS');
  process.exit(fails ? 1 : 0);
})();
