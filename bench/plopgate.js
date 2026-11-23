// The plop never goes out through the microphone (owner 2026-11-17: «make sure the entry sound can not echo
// up»), on the bench, never the live room. Ann talks all the time (speech over noise), Ben listens and
// measures Ann every 50 ms; Cid / Dee / Eve join one after the other, so Ann's page plays the join plop.
// While it plays, Ann's sent track must be silent (not muted), then come back; a mute pressed during the
// plop must stay a mute; with Strong too.
const { chromium } = require('playwright');
const SITE = 'http://localhost:8790/', NB = process.env.NB;
let fails = 0;
const check = (l, c, x = '') => { if (!c) fails++; console.log(`${c ? 'PASS' : 'FAIL'} ${l}${x ? '  ' + x : ''}`); };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const RUN = Array.from({ length: 3 }, () => 'abcdefghjkmnpqrstuvwxyz'[Math.floor(Math.random() * 23)]).join('');
function spy() {   // every change of a track's "enabled", with the time
  window.__en = [];
  const d = Object.getOwnPropertyDescriptor(MediaStreamTrack.prototype, 'enabled');
  Object.defineProperty(MediaStreamTrack.prototype, 'enabled', {
    get() { return d.get.call(this); },
    set(v) { if (this.kind === 'audio') window.__en.push({ t: Date.now(), v: !!v, label: this.label || '(processed)' }); d.set.call(this, v); },
  });
}
async function person(file, name) {
  const b = await chromium.launch({ args: ['--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream', '--autoplay-policy=no-user-gesture-required', `--use-file-for-fake-audio-capture=${NB}/${file}`] });
  const ctx = await b.newContext({ permissions: ['microphone'], viewport: { width: 454, height: 900 } });
  await ctx.addInitScript(spy);
  const p = await ctx.newPage();
  const errs = []; p.on('pageerror', (e) => errs.push(e.message));
  return { b, p, errs, name: name + RUN };
}
async function join(x) {
  await x.p.goto(SITE);
  await x.p.waitForSelector('#roomRow:not([hidden])');
  const v = await x.p.$$eval('#roomList .roomopt', (bs) => bs.find((o) => o.querySelector('.rname').textContent.startsWith('Lounge')).dataset.id);
  await x.p.click('#roomBtn'); await x.p.click(`#roomList .roomopt[data-id="${v}"]`);
  await x.p.fill('#name', x.name); await x.p.click('#joinBtn');
  await x.p.waitForFunction(() => !document.getElementById('room').hidden && document.getElementById('status').textContent === 'Connected', null, { timeout: 20000 });
}
// at Ben: Ann's level every 50 ms, [time, dBFS]
const startMeter = (ben, who) => ben.p.evaluate((who) => {
  window.__lv = [];
  const ac = new AudioContext();
  const go = () => {
    const el = [...document.querySelectorAll('#audio audio')].find((a) => a.dataset.participant.startsWith(`${who}~`) && a.srcObject);
    if (!el) return setTimeout(go, 200);
    const a = ac.createAnalyser(); a.fftSize = 2048; ac.createMediaStreamSource(el.srcObject).connect(a);
    const buf = new Float32Array(2048);
    setInterval(() => { a.getFloatTimeDomainData(buf); let s = 0; for (const v of buf) s += v * v; window.__lv.push([Date.now(), 10 * Math.log10(s / buf.length + 1e-12)]); }, 50);
  };
  go();
}, who);
const levels = (ben) => ben.p.evaluate(() => window.__lv.slice());
const gates = (x) => x.p.evaluate(() => window.__en.slice());
const median = (a) => { const s = [...a].sort((x, y) => x - y); return s.length ? s[Math.floor(s.length / 2)] : NaN; };
(async () => {
  const ann = await person('speechnoise.wav', 'Ann'), ben = await person('silence.wav', 'Ben');
  const extra = [];
  try {
    await join(ann); await join(ben);
    await sleep(5000);   // past Ann's own quiet start
    await startMeter(ben, ann.name); await sleep(2500);

    // 1 a join plop at Ann: her sent track goes silent for the plop, then back
    let x = await person('silence.wav', 'Cid'); extra.push(x);
    const t0 = Date.now(); await join(x); await sleep(3500);
    let en = (await gates(ann)).filter((e) => e.t >= t0);
    const off = en.find((e) => !e.v), on = off && en.find((e) => e.v && e.t > off.t && e.label === off.label);   // the same track
    const ms = off && on ? on.t - off.t : null;
    check('join plop: the sent track is switched off, then on again', !!(off && on), JSON.stringify(en));
    check('…for the plop plus latency plus 0.3 s of echo tail (0.4 s to 1.2 s)', ms !== null && ms >= 400 && ms <= 1200, `${ms} ms`);
    let lv = await levels(ben);
    const during = lv.filter(([t]) => off && t >= off.t + 250 && t <= on.t - 50).map(([, v]) => v);   // the network takes a moment
    const after = lv.filter(([t]) => on && t >= on.t + 600 && t <= on.t + 2000).map(([, v]) => v);
    const before = lv.filter(([t]) => t >= t0 - 2000 && t < t0).map(([, v]) => v);
    console.log(`  Ann at Ben: before ${median(before).toFixed(1)}, during the plop ${median(during).toFixed(1)}, after ${median(after).toFixed(1)} dBFS`);
    check('Ben hears silence from Ann during the plop, her voice before and after', median(during) < -70 && median(before) > -40 && median(after) > -40);
    check('no mute shown: Ann\'s Mute button not pressed', (await ann.p.$eval('#muteBtn', (b) => b.getAttribute('aria-pressed'))) === 'false');

    // 2 a mute pressed during the plop stays a mute; unmuting brings the voice back
    x = await person('silence.wav', 'Dee'); extra.push(x);
    await join(x);
    await sleep(150); await ann.p.click('#muteBtn');   // inside the gate
    await sleep(2500);
    lv = await levels(ben);
    const muted = lv.filter(([t]) => t >= Date.now() - 1200).map(([, v]) => v);
    check('mute pressed during the plop: still muted after it (silence at Ben)', median(muted) < -70 && (await ann.p.$eval('#muteBtn', (b) => b.getAttribute('aria-pressed'))) === 'true', median(muted).toFixed(1));
    await ann.p.click('#muteBtn'); await sleep(2500);
    lv = await levels(ben);
    check('unmuted: Ann heard again', median(lv.filter(([t]) => t >= Date.now() - 1200).map(([, v]) => v)) > -40);

    // 3 with Strong: RNNoise's output is the one silenced, and comes back
    await ann.p.click('#opts > summary'); await ann.p.click('.seg button[data-ns="strong"]'); await sleep(4000);
    x = await person('silence.wav', 'Eve'); extra.push(x);
    const t3 = Date.now(); await join(x); await sleep(3500);
    en = (await gates(ann)).filter((e) => e.t >= t3);
    lv = await levels(ben);
    const off3 = en.find((e) => !e.v), on3 = off3 && en.find((e) => e.v && e.t > off3.t && e.label === off3.label);
    const dur3 = lv.filter(([t]) => off3 && on3 && t >= off3.t + 250 && t <= on3.t - 50).map(([, v]) => v);
    const aft3 = lv.filter(([t]) => on3 && t >= on3.t + 600 && t <= on3.t + 2000).map(([, v]) => v);
    console.log(`  with Strong: gate ${off3 && on3 ? on3.t - off3.t : '-'} ms (${off3 ? off3.label : '-'}), during ${median(dur3).toFixed(1)}, after ${median(aft3).toFixed(1)} dBFS`);
    check('Strong: the processed track is silenced for the plop and back after it', !!(off3 && on3) && median(dur3) < -70 && median(aft3) > -40);
    for (const p of [ann, ben]) check(`${p.name}: no page errors`, p.errs.length === 0, p.errs.slice(0, 2).join(' | '));
  } catch (e) { fails++; console.log('FAIL exception', e.message.split('\n')[0]); }
  finally { for (const q of [ann, ben, ...extra]) await q.b.close().catch(() => {}); console.log(fails ? `${fails} FAILED` : 'ALL PASS'); process.exit(fails ? 1 : 0); }
})();
