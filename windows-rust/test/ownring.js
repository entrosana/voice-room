// Your own ring in the web app, on the bench (never the live rooms): one browser joins the main room alone,
// with a recording as its microphone, and every update the page makes of its own ring is recorded with the
// page's own formula (as reactivity.js does for a listener). ownring.sh lays it beside the native app's own
// ring for the same recording: what the browser's sound processing (gain control above all) makes of a
// microphone, the app's must make too.
//   MIC=recording.wav OUT=dir [SECONDS=25] [NS=standard|off|strong] [RATE=48000] node ownring.js
// Output: OUT/web-own.tsv (unix ms, average level, the 20 bars).
const { chromium } = require('playwright');
const fs = require('fs');
const SITE = 'http://localhost:8790/';
const SECONDS = Number(process.env.SECONDS || 25);
const RATE = Number(process.env.RATE === undefined ? 48000 : process.env.RATE);
const rate = (hz) => {
  if (!hz) return;
  const AC = window.AudioContext;
  window.AudioContext = function (o) { return new AC(Object.assign({ sampleRate: hz }, o || {})); };
  window.AudioContext.prototype = AC.prototype;
};
const wrap = () => {
  const lv = new WeakMap(); window.__lv = [];
  const orig = AnalyserNode.prototype.getByteFrequencyData;
  AnalyserNode.prototype.getByteFrequencyData = function (arr) {
    orig.call(this, arr);
    if (this.fftSize !== 256) return;
    if (!lv.has(this)) lv.set(this, new Float32Array(20));
    const lvl = lv.get(this); let avg = 0;
    for (let k = 0; k < 20; k++) {   // site/app.js draw(), as it is
      const bin = 1 + Math.round(Math.pow(k / 19, 1.7) * 39);
      const v = Math.max(0, (arr[bin] / 255 - 0.2) / 0.8);
      lvl[k] = Math.max(v, lvl[k] * 0.84); avg += lvl[k];
    }
    window.__lv.push([Date.now(), avg / 20, ...Array.from(lvl, (v) => +v.toFixed(4))]);
  };
};
(async () => {
  const b = await chromium.launch({ headless: true, args: ['--use-fake-ui-for-media-stream', '--use-fake-device-for-media-stream',
    `--use-file-for-fake-audio-capture=${process.env.MIC}`, '--autoplay-policy=no-user-gesture-required'] });
  const ctx = await b.newContext({ viewport: { width: 470, height: 880 } });
  await ctx.grantPermissions(['microphone'], { origin: 'http://localhost:8790' });
  await ctx.addInitScript(rate, RATE); await ctx.addInitScript(wrap);
  const p = await ctx.newPage();
  await p.goto(SITE, { waitUntil: 'networkidle' });
  await p.evaluate((ns) => { localStorage.setItem('voice.ns', ns); }, process.env.NS || 'standard');
  await p.reload({ waitUntil: 'networkidle' });
  await p.fill('#name', 'Web Own'); await p.fill('#password', 'mainpass'); await p.click('#joinBtn');
  await p.waitForFunction(() => document.getElementById('status').classList.contains('ok'), null, { timeout: 30000 });
  await p.evaluate(() => { window.__lv.length = 0; });
  await p.waitForTimeout(SECONDS * 1000);
  const rows = await p.evaluate(() => window.__lv);
  const st = await p.evaluate(() => { try { return JSON.stringify(window.__lkSettings || null); } catch (_) { return null; } });
  fs.writeFileSync(process.env.OUT + '/web-own.tsv', rows.map((r) => r.join('\t')).join('\n') + '\n');
  console.log('web updates recorded:', rows.length, st || '');
  await b.close();
})().catch((e) => { console.error(e); process.exit(1); });
