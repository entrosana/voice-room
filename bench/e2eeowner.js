// The live fault of 2026-11-17 23:25 on the bench (never the live room): in an end-to-end encrypted OWNER
// room, Simsn (individual login, phone browser) saw "Someone's audio couldn't be decrypted". Here: Boss (owner,
// desktop, 440 Hz) makes "Crypt" encrypted on the dashboard and joins; Anna (individual login, phone size, High
// quality, 1000 Hz) joins after. After each step: does each hear the other, and did the red message appear?
// Steps like the live evening: owner rejoins several times in a row, Strong, a third person in and out (plops,
// and the microphone gate), a reload.
const { chromium } = require('playwright');
const spectrum = require('./spectrum.js');
const crypto = require('crypto');
const fs = require('fs');
const b64u = (b) => Buffer.from(b).toString('base64url');
const mintPub = (room, id) => {   // a LiveKit token outside join.php, allowed to talk (bench keys devkey/secret)
  const now = Math.floor(Date.now() / 1000);
  const h = b64u(JSON.stringify({ alg: 'HS256', typ: 'JWT' }));
  const p = b64u(JSON.stringify({ iss: 'devkey', sub: id, name: id, nbf: now - 5, exp: now + 600, video: { room, roomJoin: true, canSubscribe: true, canPublish: true, canPublishSources: ['microphone'] } }));
  return `${h}.${p}.${b64u(crypto.createHmac('sha256', 'secret').update(`${h}.${p}`).digest())}`;
};
const B = __dirname, SITE = 'http://localhost:8790/', PW = 'crypt pw 9';
let fails = 0;
const check = (l, c, x = '') => { if (!c) fails++; console.log(`${c ? 'PASS' : 'FAIL'} ${l}${x ? '  ' + x : ''}`); };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const hears = (spec, who, hz) => spec && spec[who] && typeof spec[who] === 'object' && Math.abs(spec[who].hz - hz) <= 20 && spec[who].share > 0.25;
async function person(tone, view) {
  const b = await chromium.launch({ args: ['--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream', '--autoplay-policy=no-user-gesture-required',
    `--use-file-for-fake-audio-capture=${B}/tone_${tone}.wav`] });
  const ctx = await b.newContext(Object.assign({ permissions: ['microphone'] }, view));
  const p = await ctx.newPage();
  const errs = []; p.on('pageerror', (e) => errs.push(`${new Date().toISOString().slice(11, 19)} ${e.message}`));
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
async function enter(p) {   // by the room's link, as people who aren't the owner usually come (dashboard rooms start unlisted)
  await p.goto(SITE + '#crypt');
  await p.waitForFunction(() => (document.querySelector('#roomList [aria-selected="true"] .rname') || {}).textContent === 'Crypt', null, { timeout: 15000 });
  await p.fill('#roomPw', PW); await p.click('#joinBtn'); await connected(p);
}
async function leave(p) { await p.click('#leaveBtn'); await p.waitForSelector('#join:not([hidden])'); }
const redMsg = (p) => p.evaluate(() => { const m = document.getElementById('roomMsg'); const t = m.textContent; m.textContent = ''; return t; });
async function step(label, boss, anna) {
  console.log(`  ${new Date().toISOString().slice(11, 19)} step ${label}`);
  await sleep(3000);
  const [sb, sa] = await Promise.all([spectrum(boss.p, 'page'), spectrum(anna.p, 'page')]);
  const mb = await redMsg(boss.p), ma = await redMsg(anna.p);
  check(`${label}: Anna hears Boss (440)`, hears(sa, 'Boss', 440), JSON.stringify(sa));
  check(`${label}: Boss hears Anna (1000)`, hears(sb, 'Anna', 1000), JSON.stringify(sb));
  check(`${label}: no decryption message (Boss: "${mb}", Anna: "${ma}")`, !mb.includes('decrypted') && !ma.includes('decrypted'));
}
(async () => {
  const boss = await person(440, { viewport: { width: 454, height: 900 } });
  const anna = await person(1000, { viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true, deviceScaleFactor: 2 });
  const extra = [];
  try {
    await login(boss.p, 'Boss', 'ownerpass');
    await boss.p.goto(SITE + 'owner');
    await boss.p.fill('#rname', 'Crypt'); await boss.p.fill('#rpass', PW);
    await boss.p.check('form.padd.pwform input[name="e2ee"]');
    await boss.p.click('form.padd.pwform button[type="submit"]'); await boss.p.waitForLoadState();
    await boss.p.waitForSelector('text=end-to-end encrypted: its password never reached', { timeout: 20000 });   // the key is derived first, then sent
    await enter(boss.p);
    await login(anna.p, 'Anna', 'annapw');
    await anna.p.click('#opts > summary').catch(() => {});
    await enter(anna.p);
    if (!(await anna.p.$eval('#opts', (d) => d.open))) await anna.p.click('#opts > summary');
    await anna.p.click('.seg button[data-q="high"]');
    await step('1 both in', boss, anna);
    for (let i = 0; i < 3; i++) { await leave(boss.p); await enter(boss.p); }   // like 23:12: four joins in 30 s
    await step('2 owner rejoined 3 times', boss, anna);
    await boss.p.click('#opts > summary'); await boss.p.click('.seg button[data-ns="strong"]'); await sleep(2000);
    await step('3 owner on Strong', boss, anna);
    const gus = await person(1700, { viewport: { width: 420, height: 900 } }); extra.push(gus);
    await gus.p.goto(SITE + '#crypt');
    await gus.p.waitForFunction(() => (document.querySelector('#roomList [aria-selected="true"] .rname') || {}).textContent === 'Crypt');
    await gus.p.fill('#name', 'Gus'); await gus.p.fill('#password', PW); await gus.p.click('#joinBtn'); await connected(gus.p);
    await sleep(2000); await leave(gus.p);
    await step('4 a third came and went (plops, microphone gate)', boss, anna);
    await boss.p.reload(); await boss.p.waitForSelector('#roomRow:not([hidden])'); await enter(boss.p);
    await step('5 owner reloaded the page and rejoined', boss, anna);
    // 6 someone talks with a WRONG key (not through join.php): the message names them while it lasts, then goes
    const rid = Object.entries(JSON.parse(fs.readFileSync(B + '/voice-data/rooms.json', 'utf8')).rooms).find(([, x]) => x.name === 'Crypt')[0];
    const lkUrl = /ws_url' => '([^']+)'/.exec(fs.readFileSync(B + '/voice-data/config.php', 'utf8'))[1];
    const rogue = await person(1700, { viewport: { width: 400, height: 600 } }); extra.push(rogue);
    await rogue.p.goto(SITE + 'rogue2.html');
    await redMsg(anna.p); await redMsg(boss.p);
    await rogue.p.evaluate(([u, t]) => window.go(u, t, 'definitely-not-the-key-000000000000000000000'), [lkUrl, mintPub('room-' + rid, 'Mallory')]);
    await sleep(6000);
    const during = await anna.p.$eval('#roomMsg', (e) => e.textContent);
    check('wrong key: the message names who can\'t be decrypted', during.startsWith("Mallory's audio can't be decrypted"), during);
    await rogue.p.evaluate(() => window.room.disconnect());
    await sleep(9000);
    const after = await anna.p.$eval('#roomMsg', (e) => e.textContent);
    check('…and goes away by itself once nothing fails any more', after === '', after);
    const sa = await spectrum(anna.p, 'page');
    check('…while Boss is still heard', hears(sa, 'Boss', 440), JSON.stringify(sa));
    for (const [n, x] of [['Boss', boss], ['Anna', anna]]) check(`${n}: no page errors`, x.errs.length === 0, x.errs.slice(0, 2).join(' | '));
  } catch (e) { fails++; console.log('FAIL exception', e.message.split('\n')[0]); }
  finally { for (const q of [boss, anna, ...extra]) await q.b.close().catch(() => {}); console.log(fails ? `${fails} FAILED` : 'ALL PASS'); process.exit(fails ? 1 : 0); }
})();
