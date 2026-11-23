// The Options drop-down (2026-11-17) on the bench, never the live room: folded by default above the people,
// its line follows the settings, it opens by click and by keyboard, it is remembered, and the page fits
// from a small phone to a desktop (no sideways scrolling, the line ends in "…" rather than wrapping).
const { chromium } = require('playwright');
const SITE = 'http://localhost:8790/', NB = process.env.NB, OUT = process.env.OUT;
let fails = 0;
const check = (l, c, x = '') => { if (!c) fails++; console.log(`${c ? 'PASS' : 'FAIL'} ${l}${x ? '  ' + x : ''}`); };
const RUN = Array.from({ length: 3 }, () => 'abcdefghjkmnpqrstuvwxyz'[Math.floor(Math.random() * 23)]).join('');
async function person(file, name, w) {
  const b = await chromium.launch({ args: ['--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream', '--autoplay-policy=no-user-gesture-required', `--use-file-for-fake-audio-capture=${NB}/${file}`] });
  const p = await (await b.newContext({ permissions: ['microphone'], viewport: { width: w, height: 900 } })).newPage();
  const errs = []; p.on('pageerror', (e) => errs.push(e.message));
  await p.goto(SITE);
  await p.waitForSelector('#roomRow:not([hidden])');
  const v = await p.$$eval('#roomList .roomopt', (bs) => bs.find((x) => x.querySelector('.rname').textContent.startsWith('Lounge')).dataset.id);
  await p.click('#roomBtn'); await p.click(`#roomList .roomopt[data-id="${v}"]`);
  await p.fill('#name', name + RUN); await p.click('#joinBtn');
  await p.waitForFunction(() => !document.getElementById('room').hidden && document.getElementById('status').textContent === 'Connected', null, { timeout: 20000 });
  return { b, p, errs };
}
const st = (p) => p.evaluate(() => {
  const o = document.getElementById('opts'), people = document.getElementById('people');
  return { open: o.open, sum: document.getElementById('optsSum').textContent,
    above: !!(o.compareDocumentPosition(people) & Node.DOCUMENT_POSITION_FOLLOWING),
    micVisible: o.open && !document.getElementById('micRow').hidden && document.getElementById('micRow').offsetHeight > 0,
    sumClipped: (() => { const s = document.getElementById('optsSum'); return s.scrollWidth > s.clientWidth; })(),
    overflow: document.documentElement.scrollWidth > window.innerWidth, stored: localStorage.getItem('voice.opts') };
});
(async () => {
  const tom = await person('speechnoise.wav', 'Tom', 420), me = await person('silence.wav', 'Lena', 454);
  try {
    let s = await st(me.p);
    check('folded by default, above the people, line = 48 kbit/s · Standard · 50%', !s.open && s.above && s.sum === '48 kbit/s · Standard · 50%', JSON.stringify(s));
    await me.p.click('#opts > summary');
    await me.p.waitForTimeout(600);   // the toggle event and the microphone list come a moment later
    s = await st(me.p);
    check('click opens it: microphone list inside, remembered as open', s.open && s.micVisible && s.stored === 'open', JSON.stringify(s));
    await me.p.click('.seg button[data-ns="strong"]'); await me.p.waitForTimeout(300);
    await me.p.click('.seg button[data-q="high"]'); await me.p.waitForTimeout(300);
    await me.p.$eval('#volRange', (e) => { e.value = '70'; e.dispatchEvent(new Event('input', { bubbles: true })); e.dispatchEvent(new Event('change', { bubbles: true })); });
    await me.p.waitForTimeout(200);
    s = await st(me.p);
    check('the line follows: 96 kbit/s · Strong · 70%', s.sum === '96 kbit/s · Strong · 70%', s.sum);
    await me.p.focus('#opts > summary'); await me.p.keyboard.press('Enter'); await me.p.waitForTimeout(200);
    s = await st(me.p);
    check('Enter on it folds it, remembered as closed', !s.open && s.stored === 'closed', JSON.stringify(s));
    await me.p.keyboard.press('Space'); await me.p.waitForTimeout(200);
    check('Space opens it again', (await st(me.p)).open);
    await me.p.reload();
    await me.p.waitForSelector('#roomRow:not([hidden])');
    check('after a reload it is still open (remembered)', (await st(me.p)).open);
    // back in the room for the screen sizes, folded and open at each width
    await me.p.click('#joinBtn').catch(() => {});
    await me.p.waitForFunction(() => !document.getElementById('room').hidden && document.getElementById('status').textContent === 'Connected', null, { timeout: 20000 }).catch(() => {});
    for (const [w, h] of [[320, 640], [360, 780], [454, 900], [768, 1024], [1280, 800]]) {
      await me.p.setViewportSize({ width: w, height: h }); await me.p.waitForTimeout(250);
      for (const open of [false, true]) {
        await me.p.evaluate((o) => { document.getElementById('opts').open = o; }, open); await me.p.waitForTimeout(150);
        s = await st(me.p);
        const card = await me.p.$eval('#room', (e) => Math.round(e.getBoundingClientRect().width));
        check(`${w}x${h} ${open ? 'open  ' : 'folded'}: no sideways scrolling, card ${card}px wide`, !s.overflow, JSON.stringify({ clipped: s.sumClipped, sum: s.sum }));
        await me.p.screenshot({ path: `${OUT}/opts-${w}-${open ? 'open' : 'folded'}.png`, fullPage: true });
      }
    }
    check('no page errors', me.errs.length === 0 && tom.errs.length === 0, [...me.errs, ...tom.errs].slice(0, 3).join(' | '));
  } catch (e) { fails++; console.log('FAIL exception', e.message.split('\n')[0]); }
  finally { for (const x of [tom, me]) await x.b.close().catch(() => {}); console.log(fails ? `${fails} FAILED` : 'ALL PASS'); process.exit(fails ? 1 : 0); }
})();
