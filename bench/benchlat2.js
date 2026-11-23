// How much delay does each way of putting a filter on the microphone add? (bench, never the live room)
// Cy talks (speech over noise). Compared with the raw microphone track, by cross-correlation in one AudioContext:
//  a) the raw track against itself (must be 0: checks the method)
//  b) a pass-through WebAudio chain: MediaStreamSource -> MediaStreamDestination (what Strong's path is built on)
//  c) the same chain with a pass-through AudioWorklet in it
//  d) a pass-through "insertable streams" chain: MediaStreamTrackProcessor -> MediaStreamTrackGenerator
// plus the frame size and rate the insertable-streams path delivers.
const { chromium } = require('playwright');
const SITE = 'http://localhost:8790/', NB = process.env.NB;
const RUN = Array.from({ length: 3 }, () => 'abcdefghjkmnpqrstuvwxyz'[Math.floor(Math.random() * 23)]).join('');
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const capture = () => { const R = window.LivekitClient.Room; window.LivekitClient.Room = class extends R { constructor(...a) { super(...a); window.__room = this; } }; };
(async () => {
  const b = await chromium.launch({ args: ['--use-fake-ui-for-media-stream', '--use-fake-device-for-media-stream', `--use-file-for-fake-audio-capture=${NB}/speechnoise.wav`, '--autoplay-policy=no-user-gesture-required'] });
  const p = await (await b.newContext({ permissions: ['microphone'] })).newPage();
  try {
    await p.goto(SITE); await p.waitForSelector('#roomRow:not([hidden])'); await p.evaluate(capture);
    const v = await p.$$eval('#roomList .roomopt', (bs) => bs.find((x) => x.querySelector('.rname').textContent.startsWith('Lounge')).dataset.id);
    await p.click('#roomBtn'); await p.click(`#roomList .roomopt[data-id="${v}"]`);
    await p.fill('#name', 'Cy' + RUN); await p.click('#joinBtn');
    await p.waitForFunction(() => !document.getElementById('room').hidden && document.getElementById('status').textContent === 'Connected', null, { timeout: 20000 });
    await sleep(4000);
    const out = await p.evaluate(async () => {
      const raw = window.__room.localParticipant.getTrackPublication('microphone').track.mediaStreamTrack;
      const lag = async (ta, tb) => {
        const ctx = new AudioContext();
        const a = ctx.createMediaStreamSource(new MediaStream([ta])), bb = ctx.createMediaStreamSource(new MediaStream([tb]));
        const m = ctx.createChannelMerger(2); a.connect(m, 0, 0); bb.connect(m, 0, 1);
        const sp = ctx.createScriptProcessor(4096, 2, 1); const sink = ctx.createGain(); sink.gain.value = 0;
        m.connect(sp); sp.connect(sink); sink.connect(ctx.destination);
        const X = [], Y = [];
        await new Promise((res) => { let n = 0; sp.onaudioprocess = (e) => { X.push(new Float32Array(e.inputBuffer.getChannelData(0))); Y.push(new Float32Array(e.inputBuffer.getChannelData(1))); if (++n >= 80) { sp.onaudioprocess = null; res(); } }; });
        const N = X.length * 4096, x = new Float32Array(N), y = new Float32Array(N);
        X.forEach((c, i) => x.set(c, i * 4096)); Y.forEach((c, i) => y.set(c, i * 4096));
        const sr = ctx.sampleRate, from = Math.floor(sr * 0.5), len = Math.floor(sr * 4.5), maxLag = Math.floor(sr * 0.15);
        let best = -1, bestLag = 0, ex = 0, ey = 0;
        for (let n = from; n < from + len; n++) { ex += x[n] * x[n]; ey += y[n] * y[n]; }
        for (let l = 0; l <= maxLag; l++) { let s = 0; for (let n = from; n < from + len; n += 2) s += x[n] * y[n + l]; if (s > best) { best = s; bestLag = l; } }
        await ctx.close();
        return `${((bestLag / sr) * 1000).toFixed(1)} ms (correlation ${((2 * best) / Math.sqrt(ex * ey)).toFixed(2)})`;
      };
      const r = {};
      r.a_self = await lag(raw, raw.clone());
      // b) WebAudio pass-through at 48 kHz, as nsCtx
      const c1 = new AudioContext({ sampleRate: 48000, latencyHint: 'interactive' });
      const d1 = c1.createMediaStreamDestination(); c1.createMediaStreamSource(new MediaStream([raw])).connect(d1);
      r.b_webaudio = await lag(raw, d1.stream.getAudioTracks()[0]);
      r.b_ctx = `baseLatency ${(c1.baseLatency * 1000).toFixed(1)} ms, outputLatency ${((c1.outputLatency || 0) * 1000).toFixed(1)} ms`;
      // c) with a pass-through worklet
      const code = 'class P extends AudioWorkletProcessor { process(i, o) { if (i[0] && i[0][0]) o[0][0].set(i[0][0]); return true; } } registerProcessor("pass", P);';
      let c2err = null;
      try {
        await c1.audioWorklet.addModule(URL.createObjectURL(new Blob([code], { type: 'application/javascript' })));
        const w = new AudioWorkletNode(c1, 'pass', { channelCount: 1, channelCountMode: 'explicit', outputChannelCount: [1] });
        const d2 = c1.createMediaStreamDestination(); c1.createMediaStreamSource(new MediaStream([raw])).connect(w); w.connect(d2);
        r.c_worklet = await lag(raw, d2.stream.getAudioTracks()[0]);
      } catch (e) { c2err = String(e.message || e); r.c_worklet = 'not run: ' + c2err; }
      // d) insertable streams pass-through
      if (window.MediaStreamTrackProcessor && window.MediaStreamTrackGenerator) {
        const proc = new MediaStreamTrackProcessor({ track: raw.clone() });
        const gen = new MediaStreamTrackGenerator({ kind: 'audio' });
        const frames = [];
        const ts = new TransformStream({ transform(f, ctl) { if (frames.length < 5) frames.push(`${f.numberOfFrames} frames, ${f.sampleRate} Hz, ${f.numberOfChannels} ch, ${f.format}`); ctl.enqueue(f); } });
        proc.readable.pipeThrough(ts).pipeTo(gen.writable).catch(() => {});
        await new Promise((res) => setTimeout(res, 500));
        r.d_insertable = await lag(raw, gen);
        r.d_frames = frames[frames.length - 1];
      } else r.d_insertable = 'not available in this browser';
      return r;
    });
    console.log(JSON.stringify(out, null, 1));
  } catch (e) { console.log('ERR', e.message.split('\n')[0]); }
  await b.close();
})();
