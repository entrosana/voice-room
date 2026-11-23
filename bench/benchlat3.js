// Strong's own delay per route (bench): RNNoise's output against its input, by cross-correlation in one
// AudioContext (speech over noise). NO_DIRECT=1 removes MediaStreamTrackGenerator, as in Firefox and Safari.
const { chromium } = require('playwright');
const SITE = 'http://localhost:8790/', NB = process.env.NB;
const RUN = Array.from({ length: 3 }, () => 'abcdefghjkmnpqrstuvwxyz'[Math.floor(Math.random() * 23)]).join('');
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const capture = () => { const R = window.LivekitClient.Room; window.LivekitClient.Room = class extends R { constructor(...a) { super(...a); window.__room = this; } }; };
let runNo = 0;
async function one(noDirect, mode) {
  runNo++;
  const b = await chromium.launch({ args: ['--use-fake-ui-for-media-stream', '--use-fake-device-for-media-stream', `--use-file-for-fake-audio-capture=${NB}/speech48.wav`, '--autoplay-policy=no-user-gesture-required'] });
  const ctx = await b.newContext({ permissions: ['microphone'] });
  if (noDirect) await ctx.addInitScript(() => { delete window.MediaStreamTrackGenerator; });
  const p = await ctx.newPage();
  try {
    await p.goto(SITE); await p.waitForSelector('#roomRow:not([hidden])'); await p.evaluate(capture);
    const v = await p.$$eval('#roomList .roomopt', (bs) => bs.find((x) => x.querySelector('.rname').textContent.startsWith('Lounge')).dataset.id);
    await p.click('#roomBtn'); await p.click(`#roomList .roomopt[data-id="${v}"]`);
    await p.fill('#name', 'Cy' + RUN + 'abcdefgh'[runNo]); await p.click('#joinBtn');
    await p.waitForFunction(() => !document.getElementById('room').hidden && document.getElementById('status').textContent === 'Connected', null, { timeout: 20000 });
    if (mode !== 'pass') { await p.click('#opts > summary'); await p.click('.seg button[data-ns="strong"]'); }
    await sleep(5000);
    const r = await p.evaluate(async (mode) => {
      const tr = window.__room.localParticipant.getTrackPublication('microphone').track;
      const raw = tr._mediaStreamTrack; let proc = tr.mediaStreamTrack; let route = tr.getProcessor() ? tr.getProcessor().name : '';
      if (mode === 'pass') {   // the worker hop alone
        const tp = new MediaStreamTrackProcessor({ track: raw.clone() }), gen = new MediaStreamTrackGenerator({ kind: 'audio' });
        const w = new Worker('passworker.js');
        await new Promise((res) => { w.onmessage = res; w.postMessage({ readable: tp.readable, writable: gen.writable }, [tp.readable, gen.writable]); });
        await new Promise((res) => setTimeout(res, 800));
        proc = gen; route = 'worker hop only (no RNNoise)';
      }
      if (!raw || raw === proc) return { error: 'no processor on the microphone' };
      const ctx = new AudioContext();
      const a = ctx.createMediaStreamSource(new MediaStream([raw])), bb = ctx.createMediaStreamSource(new MediaStream([proc]));
      const m = ctx.createChannelMerger(2); a.connect(m, 0, 0); bb.connect(m, 0, 1);
      const sp = ctx.createScriptProcessor(4096, 2, 1); const sink = ctx.createGain(); sink.gain.value = 0;
      m.connect(sp); sp.connect(sink); sink.connect(ctx.destination);
      const X = [], Y = [];
      await new Promise((res) => { let n = 0; sp.onaudioprocess = (e) => { X.push(new Float32Array(e.inputBuffer.getChannelData(0))); Y.push(new Float32Array(e.inputBuffer.getChannelData(1))); if (++n >= 90) { sp.onaudioprocess = null; res(); } }; });
      const N = X.length * 4096, x = new Float32Array(N), y = new Float32Array(N);
      X.forEach((c, i) => x.set(c, i * 4096)); Y.forEach((c, i) => y.set(c, i * 4096));
      const sr = ctx.sampleRate, from = Math.floor(sr * 0.5), len = Math.floor(sr * 5), maxLag = Math.floor(sr * 0.15);
      let best = -1, bestLag = 0, ex = 0, ey = 0;
      for (let n = from; n < from + len; n++) { ex += x[n] * x[n]; ey += y[n] * y[n]; }
      for (let l = 0; l <= maxLag; l++) { let s = 0; for (let n = from; n < from + len; n += 2) s += x[n] * y[n + l]; if (s > best) { best = s; bestLag = l; } }
      return { route, lagMs: (bestLag / sr) * 1000, corr: (2 * best) / Math.sqrt(ex * ey) };
    }, mode);
    console.log(r.error ? r.error : `route ${r.route}: output is ${r.lagMs.toFixed(1)} ms behind the microphone (correlation ${r.corr.toFixed(2)})`);
  } catch (e) { console.log('ERR', e.message.split('\n')[0]); }
  await b.close();
}
(async () => { await one(false, 'pass'); for (let i = 0; i < 3; i++) await one(false); for (let i = 0; i < 3; i++) await one(true); })();
