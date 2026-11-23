// Strong's direct route failing at run time must end on the worklet route (bench, 2026-11-18; helpers from nsvol.js).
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
  if (process.env.NO_DIRECT) await ctx.addInitScript(() => { window.__NO_DIRECT = true; });   // as Firefox and Safari: the worklet route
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


// what the page gets instead of rnnoise-worker.js
const STUB_UNSUPPORTED = `onmessage = (e) => { const m = e.data; postMessage({ type: 'ready' }); let told = false;
  m.readable.pipeThrough(new TransformStream({ transform(f, c) { if (!told) { told = true; postMessage({ type: 'unsupported', sampleRate: 44100, frames: 441, channels: 1, format: 'f32-planar' }); } c.enqueue(f); } })).pipeTo(m.writable).catch(() => {}); };`;
const STUB_ERROR = `onmessage = () => { postMessage({ type: 'error', message: 'no RNNoise for you' }); };`;
async function scenario(label, handler) {
  const lis = await person('silence.wav', 'Lis'), nora = await person('noise.wav', 'Nora');
  try {
    await nora.page.route('**/rnnoise-worker.js*', handler);
    await join(lis); await join(nora);
    await lis.page.waitForFunction(() => document.querySelectorAll('#audio audio').length >= 1, null, { timeout: 15000 });
    await setNs(nora, 'off');
    const off = await level(lis.page, nora.name, 3000);
    await setNs(nora, 'strong');
    await sleep(2500);
    const s = await state(nora.page);
    const strong = await level(lis.page, nora.name, 3000);
    const wl = await nora.page.evaluate(() => window.__wn - window.__direct);
    console.log(`  ${label}: fan noise off ${db(off)}, strong ${db(strong)} | ${JSON.stringify({ checked: s.checked, direct: s.direct, worklets: wl, processed: s.processed, msg: s.msg, stored: s.stored })}`);
    check(`${label}: the direct route was tried, the worklet route took over`, s.direct === 1 && wl === 1 && s.processed);
    check(`${label}: still Strong, no error shown, noise filtered`, s.checked === 'strong' && s.stored === 'strong' && s.msg === '' && strong < off - 15);
    const bad = nora.errs.filter((e) => !/favicon|ERR_ABORTED|404|rnnoise-worker/.test(e));
    check(`${label}: no page errors`, bad.length === 0, bad.slice(0, 2).join(' | '));
  } catch (e) { fails++; console.log('FAIL exception', label, e.message.split('\n')[0]); }
  for (const p of [lis, nora]) await p.browser.close().catch(() => {});
}
(async () => {
  await scenario('worker file missing (404)', (route) => route.fulfill({ status: 404, body: 'not found' }));
  await sleep(21000);   // the names are free again
  await scenario('worker says "unsupported" after starting', (route) => route.fulfill({ status: 200, contentType: 'text/javascript', body: STUB_UNSUPPORTED }));
  await sleep(21000);
  await scenario('worker can\'t load RNNoise ("error")', (route) => route.fulfill({ status: 200, contentType: 'text/javascript', body: STUB_ERROR }));
  console.log(fails ? `${fails} FAILED` : 'ALL PASS');
  process.exit(fails ? 1 : 0);
})();
