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

(async () => {
  const lis = await person('silence.wav', 'Lis'), nora = await person('noise.wav', 'Nora'), sam = await person('speechnoise.wav', 'Sam');
  try {
    await join(lis);
    await join(nora);
    await join(sam);
    await lis.page.waitForFunction(() => document.querySelectorAll('#audio audio').length >= 2, null, { timeout: 15000 });

    const ui = await nora.page.evaluate(() => ({
      ns: [...document.querySelectorAll('.seg button[data-ns]')].map((b) => b.textContent + (b.hidden ? '(hidden)' : '')).join('|'),
      info: document.getElementById('nsInfo').textContent,
      vol: !document.getElementById('volRow').hidden && document.getElementById('volNum').textContent,
    }));
    check('controls: Off | Standard | Strong, Volume at 50%', ui.ns === 'Off|Standard|Strong' && ui.vol === '50%', JSON.stringify(ui));
    let s = await state(nora.page);
    check('default Standard: browser filter asked for and on, no RNNoise', s.checked === 'standard' && s.askedNs === true && s.browserNs === true && s.worklets === 0 && !s.processed, JSON.stringify(s));
    await sleep(3000);

    // 1 Nora's fan noise as Lis hears it, per setting
    const lv = {};
    lv.standard = await level(lis.page, nora.name, 3000);
    await setNs(nora, 'off');
    s = await state(nora.page);
    check('Off: fresh capture without the browser filter, no RNNoise', s.browserNs === false && s.askedNs === false && s.worklets === 0 && !s.processed && s.stored === 'off', JSON.stringify(s));
    lv.off = await level(lis.page, nora.name, 3000);
    await setNs(nora, 'strong');
    s = await state(nora.page);
    check('Strong: RNNoise sends, browser filter off, no CSP violation', s.worklets === 1 && s.processed && s.browserNs === false && s.csp.length === 0 && s.msg === '' && s.stored === 'strong', JSON.stringify(s));
    check(process.env.NO_DIRECT ? 'route: worklet (no MediaStreamTrackGenerator, as Firefox and Safari)' : 'route: direct (RNNoise in a worker, no AudioContext)', process.env.NO_DIRECT ? s.direct === 0 : s.direct === 1, `direct workers ${s.direct}`);
    lv.strong = await level(lis.page, nora.name, 3000);
    await setNs(nora, 'standard');
    s = await state(nora.page);
    check('back to Standard: RNNoise off, browser filter on', !s.processed && s.browserNs === true, JSON.stringify(s));
    lv.standard2 = await level(lis.page, nora.name, 3000);
    console.log(`  fan noise at the listener: off ${db(lv.off)}, standard ${db(lv.standard)} / ${db(lv.standard2)}, strong ${db(lv.strong)}`);
    check('Strong takes the fan noise down at least 15 dB from Off', lv.strong < lv.off - 15);
    check('Strong is at least 6 dB below Standard', lv.strong < Math.min(lv.standard, lv.standard2) - 6);

    // 2 Sam's speech survives Strong
    await sleep(2000);
    const samStd = await level(lis.page, sam.name, 5000);
    await setNs(sam, 'strong');
    const samStrong = await level(lis.page, sam.name, 5000);
    console.log(`  speech over noise at the listener: standard ${db(samStd)}, strong ${db(samStrong)}`);
    check('speech stays with Strong (within 8 dB of Standard)', samStrong > samStd - 8);
    check('with Strong, speech is 15 dB above filtered fan noise', samStrong > lv.strong + 15);

    // 3 mute and unmute with Strong on
    await sam.page.click('#muteBtn');
    await sleep(2500);
    const samMuted = await level(lis.page, sam.name, 2500);
    await sam.page.click('#muteBtn');
    await sleep(2500);
    const samBack = await level(lis.page, sam.name, 4000);
    console.log(`  Sam muted ${db(samMuted)}, unmuted ${db(samBack)}`);
    check('Strong + mute: silent; unmuted: speech again', samMuted < -70 && samBack > samStrong - 8);

    // 4 another microphone with Strong on: RNNoise follows it
    await nora.page.click('.seg button[data-ns="strong"]');
    await sleep(4500);
    const mics = await nora.page.$$eval('#micSel option', (os) => os.map((o) => o.value));
    if (mics.length > 1) {
      const before = await state(nora.page);
      const cur = await nora.page.$eval('#micSel', (e) => e.value);
      await nora.page.selectOption('#micSel', mics.find((m) => m !== cur));
      await sleep(4500);
      s = await state(nora.page);
      const lvSwitch = await level(lis.page, nora.name, 3000);
      check('other microphone: new capture, RNNoise restarted on it, still no browser filter', s.captures > before.captures && s.worklets > before.worklets && s.processed && s.browserNs === false,
        `${JSON.stringify(s)} level ${db(lvSwitch)}`);
      check('other microphone: fan noise still filtered', lvSwitch < lv.off - 15, db(lvSwitch));
    } else {
      console.log(`  (one fake microphone only: ${mics.length}, switch not tested)`);
    }

    // 5 volume at the listener: 50 % = as before; below it the element plays quieter; above it a gain, up to 2x
    const vol = () => lis.page.evaluate(() => ({
      els: [...document.querySelectorAll('#audio audio')].map((a) => `${a.volume}/${a.muted ? 'muted' : 'on'}`),
      gains: window.__gains.filter((g) => g.gain.value > 1).map((g) => g.gain.value),
      num: document.getElementById('volNum').textContent, stored: localStorage.getItem('voice.volume'),
      pct: document.getElementById('volRange').style.getPropertyValue('--pct'), vt: document.getElementById('volRange').getAttribute('aria-valuetext') }));
    const setVol = (n) => lis.page.$eval('#volRange', (e, x) => { e.value = String(x); e.dispatchEvent(new Event('input', { bubbles: true })); e.dispatchEvent(new Event('change', { bubbles: true })); }, n);
    let v = await vol();
    check('Volume starts at 50%: every voice plays as before (element at full, no gain)', v.num === '50%' && v.els.length === 2 && v.els.every((x) => x === '1/on') && v.gains.length === 0, JSON.stringify(v));
    await setVol(25);
    v = await vol();
    check('25%: every voice at half (element 0.5); number, bar and storage follow', v.els.every((x) => x === '0.5/on') && v.num === '25%' && v.stored === '25' && v.pct === '25%' && v.vt === '25%', JSON.stringify(v));
    await lis.page.focus('#volRange');
    await lis.page.keyboard.press('ArrowRight');
    await lis.page.$eval('#volRange', (e) => e.dispatchEvent(new Event('change', { bubbles: true })));   // a real keyboard step fires change itself
    v = await vol();
    check('arrow key: 30% (element 0.6)', v.num === '30%' && v.els.every((x) => x === '0.6/on') && v.stored === '30', JSON.stringify(v));
    await setVol(100);
    v = await vol();
    check('100%: through a gain of 2, the elements muted so nothing plays twice', v.num === '100%' && v.els.length === 2 && v.els.every((x) => x.endsWith('/muted')) && v.gains.filter((g) => g === 2).length === 2, JSON.stringify(v));
    const boosted = await lis.page.evaluate(async () => {   // what actually comes out of the gains
      const out = [];
      for (const g of window.__gains.filter((x) => x.gain.value === 2)) {
        const a = g.context.createAnalyser(); a.fftSize = 2048; g.connect(a);
        const buf = new Float32Array(2048); let sum = 0, n = 0;
        for (let i = 0; i < 50; i++) { a.getFloatTimeDomainData(buf); for (const x of buf) { sum += x * x; n++; } await new Promise((r) => setTimeout(r, 50)); }
        g.disconnect(a);
        out.push(Math.round(10 * Math.log10(sum / n + 1e-12) * 10) / 10);
      }
      return out;
    });
    console.log(`  out of the gains at 100%: ${JSON.stringify(boosted)} dBFS (Sam's speech ~ -17 before, so ~ -11 expected)`);
    check("100%: Sam's speech comes out of its gain about 6 dB louder", Math.max(...boosted) > samStd + 3, JSON.stringify(boosted));

    // 6 Nora leaves and comes back: Strong remembered; Lis gives the new voice 100% (the gain) at once
    await nora.page.click('#leaveBtn');
    await nora.page.waitForFunction(() => !document.getElementById('join').hidden);
    await sleep(1500);
    await join(nora, false);
    await sleep(4500);
    s = await state(nora.page);
    check('rejoin: Strong remembered, applied again, browser filter off', s.checked === 'strong' && s.processed && s.askedNs === false && s.browserNs === false, JSON.stringify(s));
    const els = () => lis.page.evaluate(() => [...document.querySelectorAll('#audio audio')].map((a) => `${a.dataset.participant} ${a.srcObject && a.srcObject.getAudioTracks()[0] ? a.srcObject.getAudioTracks()[0].readyState : 'no-track'}`));
    await lis.page.waitForFunction(() => document.querySelectorAll('#audio audio').length === 2, null, { timeout: 10000 }).catch(() => {});
    const after = await els();
    check('after the rejoin: one audio element per person, the old one gone', after.length === 2 && after.every((x) => x.endsWith(' live')), JSON.stringify(after));
    v = await vol();
    check('newcomer gets the 100% at once: muted element, a new gain of 2', v.els.length === 2 && v.els.every((x) => x.endsWith('/muted')) && v.gains.filter((g) => g === 2).length >= 3, JSON.stringify(v));
    await setVol(50);
    v = await vol();
    check('back to 50%: elements play again at full, gains gone from use', v.els.every((x) => x === '1/on'), JSON.stringify(v));
    await setVol(70);
    const lvBack = await level(lis.page, nora.name, 3000);
    check('rejoined with Strong: fan noise filtered', lvBack < lv.off - 15, db(lvBack));

    // 7 a reload keeps the volume
    await lis.page.reload();
    await lis.page.waitForSelector('#roomRow:not([hidden])');
    check('after reload: 70% shown', (await lis.page.$eval('#volNum', (e) => e.textContent)) === '70%');

    // screenshots of the room card: the Windows app's width and a phone's
    await nora.page.screenshot({ path: `${SHOTS}/room-454.png`, fullPage: true });
    await nora.page.setViewportSize({ width: 360, height: 1100 });
    await sleep(500);
    await nora.page.screenshot({ path: `${SHOTS}/room-360.png`, fullPage: true });
    const wrap = await nora.page.evaluate(() => {
      const r = document.getElementById('volRow').getBoundingClientRect(), l = document.querySelector('#volRow label').getBoundingClientRect(),
        g = document.getElementById('volRange').getBoundingClientRect(), n = document.getElementById('volNum').getBoundingClientRect();
      return { oneLine: Math.abs(l.top - g.top) < 12 && Math.abs(g.top - n.top) < 12, sliderW: Math.round(g.width), overflow: document.documentElement.scrollWidth > window.innerWidth };
    });
    check('phone width: label, slider and number on one line, no sideways scroll', wrap.oneLine && wrap.sliderW >= 100 && !wrap.overflow, JSON.stringify(wrap));

    for (const p of [lis, nora, sam]) {
      const bad = p.errs.filter((e) => !/favicon|ERR_ABORTED|404/.test(e));
      check(`${p.name}: no page errors`, bad.length === 0, bad.slice(0, 3).join(' | '));
    }
  } catch (e) {
    fails++;
    console.log('FAIL exception', e.message.split('\n')[0]);
  } finally {
    for (const p of [lis, nora, sam]) await p.browser.close().catch(() => {});
    console.log(`${fails ? fails + ' FAILED' : 'ALL PASS'}`);
    process.exit(fails ? 1 : 0);
  }
})();
