// Latency of the room page's own pipeline, on the bench (local LiveKit, so the network is ~0; never the live
// room). Based on scratchpad/latency.js (2026-11-08).
//  1 Ann sends clicks, Ben receives: delay = click onset in Ben's received track - onset in Ann's microphone
//    track, on one wall clock (covers WebRTC's send side, Opus, the server, the jitter buffer, decoding; not
//    the microphone and loudspeaker hardware). Plus Ben's jitter buffer figures from WebRTC's statistics.
//  2 the same with Ben's jitter buffer asked to be as short as possible (receiver.jitterBufferTarget = 0).
//  3 Cy on Strong noise suppression: how much later RNNoise's output is than its input (cross-correlation of
//    the two tracks in one AudioContext, speech over noise).
const { chromium } = require('playwright');
const SITE = 'http://localhost:8790/', S = process.env.S, NB = process.env.NB;
const RUN = Array.from({ length: 3 }, () => 'abcdefghjkmnpqrstuvwxyz'[Math.floor(Math.random() * 23)]).join('');
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const capture = () => {
  const R = window.LivekitClient.Room;
  window.LivekitClient.Room = class extends R { constructor(...a) { super(...a); window.__room = this; } };
};
const listen = (which) => {
  const room = window.__room;
  let mst = null;
  if (which === 'local') mst = room.localParticipant.getTrackPublication('microphone').track.mediaStreamTrack;
  else for (const p of room.remoteParticipants.values()) { const pub = p.getTrackPublication('microphone'); if (pub && pub.track) mst = pub.track.mediaStreamTrack; }
  const ctx = new AudioContext(); const src = ctx.createMediaStreamSource(new MediaStream([mst]));
  const sp = ctx.createScriptProcessor(256, 1, 1); const sink = ctx.createGain(); sink.gain.value = 0;
  src.connect(sp); sp.connect(sink); sink.connect(ctx.destination);
  window.__onsets = []; let quietFor = 1e9;
  sp.onaudioprocess = (e) => {
    const d = e.inputBuffer.getChannelData(0); let pk = 0, at = -1;
    for (let i = 0; i < d.length; i++) { const v = Math.abs(d[i]); if (v > 0.12 && at < 0) at = i; if (v > pk) pk = v; }
    if (at >= 0 && quietFor > 0.25) {   // wall-clock time of the first loud sample in this block
      const ts = ctx.getOutputTimestamp();
      const ctxT = e.playbackTime - (256 - at) / ctx.sampleRate;
      window.__onsets.push(performance.timeOrigin + ts.performanceTime + (ctxT - ts.contextTime) * 1000);
      quietFor = 0;
    } else if (pk < 0.03) quietFor += d.length / ctx.sampleRate; else quietFor = 0;
  };
  return true;
};
const jbStats = async () => {
  for (const p of window.__room.remoteParticipants.values()) {
    const tr = p.getTrackPublication('microphone').track; const rep = await tr.receiver.getStats(); let o = null;
    rep.forEach((x) => { if (x.type === 'inbound-rtp') o = { delay: x.jitterBufferDelay, target: x.jitterBufferTargetDelay, min: x.jitterBufferMinimumDelay, n: x.jitterBufferEmittedCount }; });
    return o;
  }
};
async function person(file, name) {
  const b = await chromium.launch({ args: ['--use-fake-ui-for-media-stream', '--use-fake-device-for-media-stream', `--use-file-for-fake-audio-capture=${file}`, '--autoplay-policy=no-user-gesture-required'] });
  const p = await (await b.newContext({ permissions: ['microphone'] })).newPage();
  await p.goto(SITE);
  await p.waitForSelector('#roomRow:not([hidden])');
  await p.evaluate(capture);
  const v = await p.$$eval('#roomList .roomopt', (bs) => bs.find((x) => x.querySelector('.rname').textContent.startsWith('Lounge')).dataset.id);
  await p.click('#roomBtn'); await p.click(`#roomList .roomopt[data-id="${v}"]`);
  await p.fill('#name', name + RUN); await p.click('#joinBtn');
  await p.waitForFunction(() => !document.getElementById('room').hidden && document.getElementById('status').textContent === 'Connected', null, { timeout: 20000 });
  return { b, p };
}
async function measure(A, B, secs, label) {
  await A.p.evaluate(() => { window.__onsets = []; }); await B.p.evaluate(() => { window.__onsets = []; });
  const j0 = await B.p.evaluate(jbStats);
  await sleep(secs * 1000);
  const a = await A.p.evaluate(() => window.__onsets), r = await B.p.evaluate(() => window.__onsets);
  const j1 = await B.p.evaluate(jbStats);
  const d = [];
  for (const t of r) { const prev = a.filter((x) => x <= t && t - x < 400); if (prev.length) d.push(t - prev[prev.length - 1]); }
  d.sort((x, y) => x - y);
  const q = (f) => (d.length ? d[Math.min(d.length - 1, Math.floor(f * d.length))].toFixed(0) : '-');
  const n = j1.n - j0.n, per = (k) => (((j1[k] - j0[k]) / n) * 1000).toFixed(0);
  console.log(`${label}: ${d.length} clicks matched | delay median ${q(0.5)} ms, p10 ${q(0.1)}, p90 ${q(0.9)} | jitter buffer: held ${per('delay')} ms on average, target ${per('target')} ms, minimum ${per('min')} ms`);
}
(async () => {
  const A = await person(`${S}/clicks.wav`, 'Ann'), B = await person(`${NB}/silence.wav`, 'Ben');
  let C = null;
  try {
    await B.p.waitForFunction(() => { for (const p of window.__room.remoteParticipants.values()) { const pub = p.getTrackPublication('microphone'); if (pub && pub.track) return true; } return false; }, null, { timeout: 20000 });
    await sleep(4000);
    await A.p.evaluate(listen, 'local'); await B.p.evaluate(listen, 'remote');
    await sleep(1500);
    await measure(A, B, 25, '1 as it is now      ');
    const set = await B.p.evaluate(() => { let n = 0; for (const p of window.__room.remoteParticipants.values()) { const tr = p.getTrackPublication('microphone').track; try { tr.receiver.jitterBufferTarget = 0; n++; } catch (_) {} } return n; });
    await sleep(10000);
    await measure(A, B, 25, `2 buffer asked short (${set} receiver)`);
    // 3 Strong: RNNoise's output against its input
    C = await person(`${NB}/speechnoise.wav`, 'Cy');
    await C.p.click('#opts > summary'); await C.p.click('.seg button[data-ns="strong"]');
    await sleep(5000);
    const lag = await C.p.evaluate(async () => {
      const tr = window.__room.localParticipant.getTrackPublication('microphone').track;
      const raw = tr._mediaStreamTrack, proc = tr.mediaStreamTrack;
      if (!raw || raw === proc) return { error: 'no processor on the microphone' };
      const ctx = new AudioContext();
      const a = ctx.createMediaStreamSource(new MediaStream([raw])), b = ctx.createMediaStreamSource(new MediaStream([proc]));
      const m = ctx.createChannelMerger(2); a.connect(m, 0, 0); b.connect(m, 0, 1);
      const sp = ctx.createScriptProcessor(4096, 2, 1); const sink = ctx.createGain(); sink.gain.value = 0;
      m.connect(sp); sp.connect(sink); sink.connect(ctx.destination);
      const X = [], Y = [];
      await new Promise((res) => { let n = 0; sp.onaudioprocess = (e) => { X.push(new Float32Array(e.inputBuffer.getChannelData(0))); Y.push(new Float32Array(e.inputBuffer.getChannelData(1))); if (++n >= 90) { sp.onaudioprocess = null; res(); } }; });
      const N = X.length * 4096, x = new Float32Array(N), y = new Float32Array(N);
      X.forEach((c, i) => x.set(c, i * 4096)); Y.forEach((c, i) => y.set(c, i * 4096));
      const sr = ctx.sampleRate, from = Math.floor(sr * 0.5), len = Math.floor(sr * 5), maxLag = Math.floor(sr * 0.15);
      let best = -1, bestLag = 0, ex = 0, ey = 0;
      for (let n = from; n < from + len; n++) { ex += x[n] * x[n]; ey += y[n] * y[n]; }
      for (let l = 0; l <= maxLag; l++) {
        let s = 0;
        for (let n = from; n < from + len; n += 2) s += x[n] * y[n + l];
        if (s > best) { best = s; bestLag = l; }
      }
      return { lagMs: (bestLag / sr) * 1000, corr: (2 * best) / Math.sqrt(ex * ey), sr, inDb: 10 * Math.log10(ex / len), outDb: 10 * Math.log10(ey / len) };
    });
    console.log(`3 Strong (RNNoise in the page): ${lag.error || `its output is ${lag.lagMs.toFixed(1)} ms behind its input (correlation ${lag.corr.toFixed(2)}, ${lag.sr} Hz; in ${lag.inDb.toFixed(1)} dBFS, out ${lag.outDb.toFixed(1)} dBFS)`}`);
  } catch (e) { console.log('ERR', e.message.split('\n')[0]); }
  for (const x of [A, B, C]) if (x) await x.b.close().catch(() => {});
})();
