// Noise suppression + volume on the bench (2026-11-17). Never the live room.
// Nora's fake microphone plays pink noise (a fan), Sam's plays speech over quieter noise,
// Lis listens. Levels are measured at Lis with an analyser on each person's stream.
// The page's real CSP applies (no bypassCSP): Strong only works if index.php lets the
// worklet compile WebAssembly.
const { chromium } = require('playwright');
const fs = require('fs');
const B = __dirname, SITE = 'http://localhost:8790/';
const NB = process.env.NB;   // folder with noise.wav, speechnoise.wav, silence.wav
const SHOTS = process.env.SHOTS || `${NB}/shots`;
fs.mkdirSync(SHOTS, { recursive: true });
let fails = 0;
const check = (label, cond, extra = '') => { if (!cond) fails++; console.log(`${cond ? 'PASS' : 'FAIL'} ${label}${extra ? '  ' + extra : ''}`); };
const RUN = Array.from({ length: 3 }, () => 'abcdefghjkmnpqrstuvwxyz'[Math.floor(Math.random() * 23)]).join('');   // fresh names each run (names are unique; a closed browser's person stays ~20 s)
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const db = (x) => (x === null || x === undefined ? 'n/a' : `${x.toFixed(1)} dBFS`);

function spy() {   // runs in the page before app.js
  window.__gum = []; window.__sent = []; window.__wn = 0; window.__csp = []; window.__gains = [];
  const cg = AudioContext.prototype.createGain;
  AudioContext.prototype.createGain = function () { const g = cg.call(this); window.__gains.push(g); return g; };
  document.addEventListener('securitypolicyviolation', (e) => window.__csp.push(`${e.violatedDirective} ${e.blockedURI}`));
  const md = navigator.mediaDevices;
  const g = md.getUserMedia.bind(md);
  md.getUserMedia = async (c) => { const s = await g(c); window.__gum.push({ c, t: s.getAudioTracks()[0] }); return s; };
  const rt = RTCRtpSender.prototype.replaceTrack;
  RTCRtpSender.prototype.replaceTrack = function (t) { window.__sent.push(t); return rt.call(this, t); };
  const OW = window.AudioWorkletNode;
  window.__direct = 0;
  if (OW) window.AudioWorkletNode = class extends OW { constructor(c, n, o) { super(c, n, o); if (String(n).includes('rnnoise')) window.__wn++; } };
  // the direct route (2026-11-18): an RNNoise worker instead of a worklet node; both count as one RNNoise started
  const OK = window.Worker;
  window.Worker = class extends OK { constructor(u, o) { super(u, o); if (String(u).includes('rnnoise-worker')) { window.__wn++; window.__direct++; } } };
  if (window.__NO_DIRECT) { delete window.MediaStreamTrackGenerator; }
}

async function person(file, name) {
  const browser = await chromium.launch({ args: ['--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream',
    '--autoplay-policy=no-user-gesture-required', `--use-file-for-fake-audio-capture=${NB}/${file}`] });
  const ctx = await browser.newContext({ permissions: ['microphone'], viewport: { width: 454, height: 1100 } });
  if (process.env.NO_DIRECT) await ctx.addInitScript(() => { window.__NO_DIRECT = true; });
  await ctx.addInitScript(spy);
  const page = await ctx.newPage();
  const errs = [];
  page.on('pageerror', (e) => errs.push(`pageerror ${e.message}`));
  page.on('console', (m) => { if (m.type() === 'error') errs.push(`console ${m.text()}`); });
  return { browser, page, errs, name: name + RUN };
}
const connected = (page) => page.waitForFunction(() => !document.getElementById('room').hidden && document.getElementById('status').textContent === 'Connected', null, { timeout: 20000 });
async function pick(page, label) {
  const v = await page.$$eval('#roomList .roomopt', (bs, l) => bs.find((b) => b.querySelector('.rname').textContent.startsWith(l)).dataset.id, label);
  await page.click('#roomBtn');
  await page.click(`#roomList .roomopt[data-id="${v}"]`);
  await page.waitForFunction(() => document.getElementById('roomList').hidden);
}
async function join(p, reload = true) {
  if (reload) await p.page.goto(SITE);
  await p.page.waitForSelector('#roomRow:not([hidden])');
  await pick(p.page, 'Lounge');
  await p.page.fill('#name', p.name);
  await p.page.click('#joinBtn');
  await connected(p.page);
  if (!(await p.page.$eval('#opts', (d) => d.open))) await p.page.click('#opts > summary');   // the settings are in Options (2026-11-17)
}
const state = (page) => page.evaluate(() => {
  const last = window.__gum[window.__gum.length - 1];
  const sent = window.__sent[window.__sent.length - 1];
  return {
    checked: [...document.querySelectorAll('.seg button[data-ns]')].filter((b) => b.getAttribute('aria-checked') === 'true').map((b) => b.dataset.ns).join(),
    info: document.getElementById('nsInfo').textContent,
    msg: document.getElementById('roomMsg').textContent,
    captures: window.__gum.length,
    askedNs: last && last.c && last.c.audio ? last.c.audio.noiseSuppression : null,
    browserNs: last && last.t ? last.t.getSettings().noiseSuppression : null,
    worklets: window.__wn,
    direct: window.__direct,
    processed: !!sent && !!last && sent !== last.t && sent.readyState === 'live',
    csp: window.__csp.slice(),
    stored: localStorage.getItem('voice.ns'),
  };
});
// RMS level (dBFS) of one person's stream at the listener, over `ms`
const level = (page, who, ms) => page.evaluate(async ({ who, ms }) => {
  const el = [...document.querySelectorAll('#audio audio')].find((a) => a.dataset.participant.startsWith(`${who}~`)
    && a.srcObject && a.srcObject.getAudioTracks().some((t) => t.readyState === 'live'));
  if (!el || !el.srcObject) return null;
  window.__ac = window.__ac || new AudioContext();
  window.__an = window.__an || {};
  let an = window.__an[who];
  if (!an || an.stream !== el.srcObject) {
    const src = window.__ac.createMediaStreamSource(el.srcObject);
    const a = window.__ac.createAnalyser();
    a.fftSize = 2048;
    src.connect(a);
    an = window.__an[who] = { a, stream: el.srcObject, buf: new Float32Array(2048) };
  }
  if (window.__ac.state !== 'running') await window.__ac.resume();
  let sum = 0, n = 0;
  const end = performance.now() + ms;
  while (performance.now() < end) {
    an.a.getFloatTimeDomainData(an.buf);
    for (const v of an.buf) { sum += v * v; n++; }
    await new Promise((r) => setTimeout(r, 40));
  }
  return 10 * Math.log10(sum / n + 1e-12);
}, { who, ms });
async function setNs(p, mode) {
  await p.page.click(`.seg button[data-ns="${mode}"]`);
  await p.page.waitForFunction((m) => document.querySelector(`.seg button[data-ns="${m}"]`).getAttribute('aria-checked') === 'true', mode);
  await sleep(4500);   // the capture restarts, the filters settle
}


(async () => {
  // Strong inside an end-to-end encrypted private room: Anna (speech over noise) talks, Cara listens.
  const PW = 'Strong test 🔒 room';
  const anna = await person('speechnoise.wav', 'Anna'), cara = await person('silence.wav', 'Cara');
  try {
    await anna.page.goto(SITE);
    await anna.page.click('#acctBtn');
    await anna.page.fill('#loginName', 'Anna');
    await anna.page.fill('#loginPw', 'annapw');
    await anna.page.click('#loginForm button[type=submit]');
    await anna.page.waitForSelector('#keyFields:not([hidden])');
    await anna.page.click('#acctBtn');
    await anna.page.click('#privBtn');
    await anna.page.waitForSelector('#private:not([hidden])');
    await anna.page.waitForFunction(() => document.getElementById('privMsg').textContent === '');
    await anna.page.fill('#privPw', PW);
    await anna.page.fill('#privPw2', PW);
    await anna.page.click('#privSave');
    await anna.page.waitForSelector('#privHave:not([hidden])');
    const link = await anna.page.$eval('#privLink', (e) => e.value);
    await anna.page.click('#privCancel');
    await pick(anna.page, "Anna's room");
    await anna.page.fill('#roomPw', PW);
    await anna.page.click('#joinBtn');
    await connected(anna.page);
    await anna.page.click('#opts > summary');   // the settings are in Options (2026-11-17)
    await cara.page.goto(link);
    await cara.page.waitForSelector('#roomRow:not([hidden])');
    await cara.page.fill('#name', cara.name);
    await cara.page.fill('#password', PW);
    await cara.page.click('#joinBtn');
    await connected(cara.page);
    check('both in the encrypted room', await anna.page.$eval('#e2eeNote', (e) => !e.hidden) && await cara.page.$eval('#e2eeNote', (e) => !e.hidden));
    await sleep(5000);
    const std = await level(cara.page, 'Anna', 5000);
    await setNs(anna, 'strong');
    const s = await state(anna.page);
    check('Strong on in the encrypted room: RNNoise sends, no CSP violation', s.processed && s.worklets === 1 && s.csp.length === 0 && s.msg === '', JSON.stringify(s));
    const strong = await level(cara.page, 'Anna', 5000);
    console.log(`  Anna at Cara, decrypted: standard ${db(std)}, strong ${db(strong)}`);
    check('Cara still hears Anna (decrypted) with Strong', strong > std - 8 && strong > -40);
    check('no encryption error at Cara', (await cara.page.$eval('#roomMsg', (e) => e.textContent)) === '');
    await anna.page.screenshot({ path: `${SHOTS}/room-private-strong.png`, fullPage: true });
    for (const p of [anna, cara]) {
      const bad = p.errs.filter((e) => !/favicon|ERR_ABORTED|404/.test(e));
      check(`${p.name}: no page errors`, bad.length === 0, bad.slice(0, 3).join(' | '));
    }
  } catch (e) {
    fails++;
    console.log('FAIL exception', e.message.split('\n')[0]);
  } finally {
    for (const p of [anna, cara]) await p.browser.close().catch(() => {});
    console.log(`${fails ? fails + ' FAILED' : 'ALL PASS'}`);
    process.exit(fails ? 1 : 0);
  }
})();
