// Whistle, and little birds fly out of your ring. An Easter egg (owner, 2026-11-23: «If someone whistles
// in the voice room, make like little bird animations flow out of the speaking bubble that moves
// anyways»); nothing on the page mentions it.
//
// Hearing the whistle. app.js already listens to each person's own sound for the ring around their
// avatar (its visualizer: your microphone as it is sent, the others as they arrive). This file hangs a
// finer analyser on the same tap and looks at it in step with the ring, about 30 times a second. A
// whistle is nearly one pure tone: the loudest frequency lies between 650 and 4500 Hz, and at least
// 92 % of the sound's energy sits within 190 Hz of it. A voice does not look like that for long, its
// energy is spread over its harmonics. Three such looks in a row (0.07 s) are a whistle. A flute or a
// high, pure sung note passes as one too; fine.
//
// Measured on e14 (2026-11-23) with 20 recordings of people whistling and 38 minutes of seven people
// reading aloud, each also through Opus at 24 kbit/s: every whistle found, no reading mistaken for one
// (never more than 1 look in a row of the 3 needed). Quicker since the evening of 2026-11-23 (owner:
// «it works but it could be more reactive still»): birds 0.07 s after the first good look instead of
// 0.17 s, and quieter whistles count. Through this page itself, two browsers in a room of the bench:
// all 20 whistles gave birds on the whistler's page and on the listener's, with noise suppression Off
// and Standard; 21 minutes of reading gave none (with the first rule).
//
// The birds fly for sound that is in the room. "Strong" noise suppression (RNNoise) takes about half
// of all whistles out before they are sent (10 of those 20 recordings still gave birds, in parts):
// then nobody hears the whistle and no bird flies, for the whistler either.
//
// Everything happens in this browser, on sound it plays or sends anyway: nothing is recorded, nothing
// is stored, nothing is sent. With "reduce motion" set on the device there are no birds.
(function () {
  'use strict';
  const F_LO = 650, F_HI = 4500;   // where a whistle's tone can be (Hz)
  const B_LO = 150, B_HI = 8000;   // the sound it is weighed against
  const LOBE = 190;                // this far around the tone still counts as the tone (Hz)
  const PURE = 0.92;               // the tone's share of the energy
  const LOUD = -62;                // and its level (dB, the analyser's scale): a faint tone far away is no whistle
  const ON = 3, OFF = 5;           // looks in a row to start, to stop
  const AWAKE = 0.15;              // app.js's ring bars below this: silence, not worth a look
  const GAP = 150;                 // ms between two birds of one whistle
  const MAX = 22;                  // birds in the air per person
  const STEPS = 12;                // points along a bird's path

  const pw = new Float64Array(1024);

  // One look at a spectrum (dB per bin, as AnalyserNode.getFloatFrequencyData gives it): the tone's
  // frequency in Hz when the sound is one pure tone in a whistle's range, else 0.
  function tone(db, binHz) {
    const k0 = Math.max(1, Math.ceil(B_LO / binHz));
    const k1 = Math.min(db.length - 1, pw.length - 1, Math.floor(B_HI / binHz));
    let kp = k0, total = 0;
    for (let k = k0; k <= k1; k++) {
      const p = Math.pow(10, db[k] / 10);   // digital silence is -Infinity dB: 0
      pw[k] = p;
      total += p;
      if (db[k] > db[kp]) kp = k;
    }
    const hz = kp * binHz;
    if (!(total > 0) || hz < F_LO || hz > F_HI) return 0;   // the loudest thing must be the whistle itself
    const w = Math.max(2, Math.round(LOBE / binHz));
    let t = 0;
    for (let k = Math.max(k0, kp - w); k <= Math.min(k1, kp + w); k++) t += pw[k];
    return t >= PURE * total && 10 * Math.log10(t) >= LOUD ? hz : 0;
  }

  // One person's state over the looks: st = { run, miss, on, hz }. True while they whistle; st.hz is
  // the pitch. One look that fails in between does not break a run.
  function hear(st, db, binHz) {
    const hz = tone(db, binHz);
    if (hz) {
      st.run++;
      st.miss = 0;
      st.hz = hz;
      if (st.run >= ON) st.on = true;
    } else if (++st.miss >= (st.on ? OFF : 2)) {
      st.run = 0;
      st.on = false;
    }
    return st.on;
  }

  function rest(st) {
    st.run = 0;
    st.miss = 0;
    st.on = false;
  }

  // ------------------------------------------------------------ listening
  const ears = new Map();   // app.js's meter of a person -> { id, an, db, binHz, st, at, next, live, lane, dir }
  let sink = null;          // zero gain into the loudspeaker: keeps the analysers running, adds no sound

  function listen(id, m) {
    const e = { id, an: null, db: null, binHz: 0, st: { run: 0, miss: 0, on: false, hz: 0 }, at: -1, next: 0, live: 0, lane: 1, dir: 1 };
    try {
      const ctx = m.src.context;
      if (!sink || sink.context !== ctx) {
        sink = ctx.createGain();
        sink.gain.value = 0;
        sink.connect(ctx.destination);
      }
      const an = ctx.createAnalyser();
      an.fftSize = ctx.sampleRate > 64000 ? 2048 : 1024;   // a look of about 21 ms, 47 Hz per bin at 48 kHz
      an.smoothingTimeConstant = 0;
      m.src.connect(an);
      an.connect(sink);
      e.an = an;
      e.db = new Float32Array(an.frequencyBinCount);
      e.binHz = ctx.sampleRate / an.fftSize;
    } catch (_) { /* no birds for this person */ }
    return e;
  }

  function awake(m) {
    const l = m.lvl;
    if (!l) return true;
    for (let i = 0; i < l.length; i++) if (l[i] > AWAKE) return true;
    return false;
  }

  // app.js calls this after it has drawn the rings: rows and meters are its own maps, by identity.
  function frame(rows, meters, now) {
    for (const [m, e] of ears) {
      if (meters.get(e.id) === m) continue;   // left, or their track was replaced: app.js dropped that meter
      try { if (e.an) e.an.disconnect(); } catch (_) { /* already gone */ }
      ears.delete(m);
    }
    for (const [id, m] of meters) {
      const r = rows.get(id);
      if (!r || !m.src) continue;
      let e = ears.get(m);
      if (!e) { e = listen(id, m); ears.set(m, e); }
      if (!e.an) continue;
      const at = e.an.context.currentTime;
      if (r.muted || !awake(m) || at === e.at) { rest(e.st); continue; }   // the same instant again: the sound stands still, nothing new to hear
      e.at = at;
      e.an.getFloatFrequencyData(e.db);
      const was = e.st.on;
      if (!hear(e.st, e.db, e.binHz)) continue;
      if (!was) {   // the whistle starts: the first three leave together
        fly(e, r.av, e.st.hz, true, 0);
        fly(e, r.av, e.st.hz, false, 60);
        fly(e, r.av, e.st.hz, false, 120);
        e.next = now + GAP;
      } else if (now >= e.next) {
        fly(e, r.av, e.st.hz, false, 0);
        e.next = now + GAP * (0.7 + 0.6 * Math.random());
      }
    }
  }

  // ------------------------------------------------------------ birds
  // A bird is a small filled silhouette seen from the side (owner, 2026-11-23, with a picture of a flock
  // against the sky: «should be more in this style with flapping wings»): body, head and tail, and two
  // long wings that beat (style.css .bird). A whistle's birds leave the ring one after the other and
  // fly off together, all the same way, up and towards the far side of the window, in two loose lines
  // that drift apart; they get smaller with the distance and fade. The higher the whistle, the steeper
  // the flock climbs.
  const SVG = 'http://www.w3.org/2000/svg';
  const BODY = 'M7.5 17L5.8 14.7L11 15.2C13.6 13.8 17.6 13.4 20.6 14.1C21.9 13 24 12.9 25.2 14L28.2 15.2L25.4 16.1C24.6 17.3 22.8 17.8 21.2 17.3C18.2 18.6 13.8 18.4 11 17.3Z';
  const WING_FAR = 'M17 14.5C18 10 20.6 5.4 24.8 1.8C24.9 6.4 23.6 11 21.6 14.4Z';
  const WING = 'M13.6 14.9C12.6 10.4 9.6 4.8 4.4 0.6C11.4 2.6 17.8 8.4 20 14.5Z';
  let flock = null;

  function bird() {
    const s = document.createElementNS(SVG, 'svg');
    s.setAttribute('class', Math.random() < 0.3 ? 'bird pale' : 'bird');
    s.setAttribute('viewBox', '0 0 32 30');
    for (const [cls, d] of [['w far', WING_FAR], ['w', WING], ['b', BODY]]) {
      const p = document.createElementNS(SVG, 'path');
      p.setAttribute('class', cls);
      p.setAttribute('d', d);
      s.appendChild(p);
    }
    s.style.setProperty('--flap', `${(0.11 + 0.06 * Math.random()).toFixed(3)}s`);   // one stroke: 3 to 4.5 beats a second
    s.style.setProperty('--lag', `${(-0.3 * Math.random()).toFixed(3)}s`);
    return s;
  }

  // first: this bird opens a whistle, which settles which way its flock flies
  function fly(e, av, hz, first, delay) {
    if (e.live >= MAX || !av) return;
    const box = av.getBoundingClientRect();
    const vw = document.documentElement.clientWidth, vh = document.documentElement.clientHeight;
    if (!box.width || box.bottom < 0 || box.top > vh) return;   // their row is out of sight
    if (!flock) {
      flock = document.createElement('div');
      flock.className = 'flock';
      flock.setAttribute('aria-hidden', 'true');
      document.body.appendChild(flock);
    }
    const cx = box.left + box.width / 2, cy = box.top + box.height / 2;
    if (first) e.dir = cx < vw * 0.6 ? 1 : -1;                       // towards the side with more room
    e.lane = -e.lane;                                                // the two lines, in turn
    const high = Math.min(1, Math.max(0, Math.log(hz / F_LO) / Math.log(F_HI / F_LO)));   // 0 a low whistle .. 1 a high one
    const a = 0.45 + 0.5 * high + e.lane * 0.11 + (Math.random() - 0.5) * 0.1;   // rad above level: 26 to 54 degrees, the lines 12 apart
    const ux = e.dir * Math.cos(a), uy = -Math.sin(a);
    const room = (e.dir > 0 ? vw - cx : cx) / Math.cos(a) - 30;      // as far as the window's edge
    const far = Math.min(460, Math.max(200, room)) * (0.8 + 0.3 * Math.random());
    const r0 = box.width / 2 + 3;                                    // it starts on the ring
    const apart = e.lane * (5 + 9 * Math.random());                  // its line drifts off the other
    const sway = (1.5 + 2 * Math.random()) * (Math.random() < 0.5 ? -1 : 1);
    const turns = 1 + Math.random();
    const lift = 10 + 22 * Math.random();                            // it keeps climbing: the path bends upward
    const size = 0.75 + 0.45 * Math.random();
    const tilt = -e.dir * a * 0.6 * 180 / Math.PI;                   // nose up, a little less than its path
    const frames = [];
    // closer points at the start: out of the ring and fully there within about 0.1 s
    const us = [0, 0.012, 0.025, 0.05];
    for (let i = 1; i <= STEPS; i++) us.push(0.05 + 0.95 * i / STEPS);
    for (const u of us) {
      const t = 0.75 * u + 0.25 * (1 - (1 - u) * (1 - u));           // out of the ring briskly, then steady
      const d = r0 + far * t;
      const s = (apart + Math.sin(t * turns * 2 * Math.PI) * sway) * t;
      const x = cx + ux * d - uy * s * e.dir;
      const y = cy + uy * d + ux * s * e.dir - lift * t * t;
      const grow = size * (t < 0.05 ? 0.35 + 13 * t : 1 - 0.55 * (t - 0.05));   // small in the distance
      frames.push({
        transform: `translate(${x.toFixed(1)}px,${y.toFixed(1)}px) rotate(${tilt.toFixed(1)}deg) scale(${(e.dir * grow).toFixed(3)},${grow.toFixed(3)})`,
        opacity: t < 0.03 ? t / 0.03 : t > 0.72 ? (1 - t) / 0.28 : 1,
        offset: u,
      });
    }
    const b = bird();
    flock.appendChild(b);
    e.live++;
    const done = () => { b.remove(); e.live--; };
    try {
      const anim = b.animate(frames, { duration: 2600 + 800 * Math.random(), delay, fill: 'both' });
      anim.onfinish = done;
      anim.oncancel = done;
    } catch (_) { done(); }
  }

  const calm = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  const can = typeof Element !== 'undefined' && !!Element.prototype.animate && !!window.Map;
  window.voiceBirds = { frame: calm || !can ? function () {} : frame, hear };
})();
