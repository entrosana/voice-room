// Ring movement over time, web app against native app, on the bench (never the live rooms).
// A browser "talker" with recorded speech as its microphone joins the main room; a browser "listener" (the
// web app, its own microphone silent) and the native app listen. The listener page's analysers are wrapped
// so that every ring update the page makes is recorded with the page's own formula; the native app logs
// its updates itself (VOICEROOM_LEVELS_LOG). Output: web.tsv (unix ms, analyser id, average level, the 20
// bars). TALK_NS=off switches the talker's noise suppression off (a steady test sound would be filtered out).
const { chromium } = require('playwright');
const fs = require('fs');
const SITE = 'http://localhost:8790/';
const SECONDS = Number(process.env.SECONDS || 25);
// A browser runs its sound engine at the sound card's rate, and the page's analyser with it: its bars stand for
// other frequencies at 44.1 kHz than at 48 kHz. This bench's browser has no sound card and takes 44.1 kHz; the
// native app works at 48 kHz, as most Windows sound cards do. RATE=48000 (the default here) gives the page that
// rate too, so that the two can be compared; RATE=0 leaves the browser its own.
const RATE = Number(process.env.RATE === undefined ? 48000 : process.env.RATE);
const rate = (hz) => {
  if (!hz) return;
  const AC = window.AudioContext;
  window.AudioContext = function (o) { return new AC(Object.assign({ sampleRate: hz }, o || {})); };
  window.AudioContext.prototype = AC.prototype;
};
const wrap = () => {
  const ids = new WeakMap(); const lv = new WeakMap(); let next = 0; window.__lv = [];
  const orig = AnalyserNode.prototype.getByteFrequencyData;
  AnalyserNode.prototype.getByteFrequencyData = function (arr) {
    orig.call(this, arr);
    if (this.fftSize !== 256) return;
    if (!ids.has(this)) { ids.set(this, next++); lv.set(this, new Float32Array(20)); }
    const lvl = lv.get(this); let avg = 0;
    for (let k = 0; k < 20; k++) {   // site/app.js draw(), as it is
      const bin = 1 + Math.round(Math.pow(k / 19, 1.7) * 39);
      const v = Math.max(0, (arr[bin] / 255 - 0.2) / 0.8);
      lvl[k] = Math.max(v, lvl[k] * 0.84); avg += lvl[k];
    }
    window.__lv.push([Date.now(), ids.get(this), avg / 20, ...Array.from(lvl, (v) => +v.toFixed(4))]);
  };
};
async function join(wav, name, instrument) {
  const b = await chromium.launch({ headless: true, args: ['--use-fake-ui-for-media-stream', '--use-fake-device-for-media-stream',
    `--use-file-for-fake-audio-capture=${wav}`, '--autoplay-policy=no-user-gesture-required'] });
  const ctx = await b.newContext({ viewport: { width: 470, height: 880 } });
  await ctx.grantPermissions(['microphone'], { origin: 'http://localhost:8790' });
  if (instrument) { await ctx.addInitScript(rate, RATE); await ctx.addInitScript(wrap); }
  const p = await ctx.newPage();
  await p.goto(SITE, { waitUntil: 'networkidle' });
  await p.evaluate((ns) => { localStorage.setItem('voice.ns', ns); }, (!instrument && process.env.TALK_NS) || 'standard');
  await p.reload({ waitUntil: 'networkidle' });
  await p.fill('#name', name); await p.fill('#password', 'mainpass'); await p.click('#joinBtn');
  await p.waitForFunction(() => document.getElementById('status').classList.contains('ok'), null, { timeout: 30000 });
  return { b, p };
}
(async () => {
  const listener = await join(process.env.SILENT, 'Web Listener', true);
  const talker = await join(process.env.TALK, 'Web Talk', false);
  fs.writeFileSync(process.env.OUT + '/ready', String(Date.now()));
  await listener.p.waitForTimeout(SECONDS * 1000);
  const rows = await listener.p.evaluate(() => window.__lv);
  fs.writeFileSync(process.env.OUT + '/web.tsv', rows.map((r) => r.join('\t')).join('\n') + '\n');
  console.log('web updates recorded:', rows.length);
  await talker.b.close(); await listener.b.close();
})().catch((e) => { console.log('ERR', e.message.split('\n')[0]); process.exit(1); });
