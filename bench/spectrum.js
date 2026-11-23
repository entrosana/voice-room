// in-page probe: strongest frequency (Hz) and the share of energy around it, per remote microphone.
// mode 'page': the room page's own <audio> elements (#audio, data-participant = identity);
// mode 'rogue': window.room of rogue.html.
module.exports = async (page, mode) => page.evaluate(async (mode) => {
  const tracks = [];
  if (mode === 'page') {
    for (const a of document.querySelectorAll('#audio audio')) {
      const t = a.srcObject && a.srcObject.getAudioTracks()[0];
      if (t) tracks.push([a.dataset.participant.split('~')[0], t]);
    }
  } else {
    const LK = window.LivekitClient;
    for (const p of window.room.remoteParticipants.values()) {
      const pub = p.getTrackPublication(LK.Track.Source.Microphone);
      if (pub && pub.track) tracks.push([p.name || p.identity, pub.track.mediaStreamTrack]);
      else tracks.push([p.name || p.identity, null]);
    }
  }
  const ctx = new AudioContext();
  await ctx.resume();
  const out = {};
  for (const [who, mst] of tracks) {
    if (!mst) { out[who] = 'no track'; continue; }
    const src = ctx.createMediaStreamSource(new MediaStream([mst]));
    const an = ctx.createAnalyser(); an.fftSize = 8192; an.smoothingTimeConstant = 0.5;
    src.connect(an);
    const bins = new Float32Array(an.frequencyBinCount);
    let best = { hz: 0, share: 0, db: -200 };
    for (let k = 0; k < 60; k++) {   // 6 s: noise suppression turns a steady test tone down now and then
      await new Promise((res) => setTimeout(res, 100));
      an.getFloatFrequencyData(bins);
      let tot = 0, pk = 0, pi = 0;
      for (let i = 2; i < bins.length; i++) { const e = Math.pow(10, bins[i] / 10); tot += e; if (e > pk) { pk = e; pi = i; } }
      let around = 0;
      for (let i = Math.max(2, pi - 3); i <= Math.min(bins.length - 1, pi + 3); i++) around += Math.pow(10, bins[i] / 10);
      const share = tot > 0 ? around / tot : 0;
      if (share > best.share || best.db === -200) best = { hz: Math.round(pi * ctx.sampleRate / an.fftSize), share: +share.toFixed(3), db: +bins[pi].toFixed(1) };
    }
    src.disconnect();
    out[who] = best;
  }
  await ctx.close();
  return out;
}, mode);
