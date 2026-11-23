// Screenshots of the options drop-down prototype on the bench (never the live room).
const { chromium } = require('playwright');
const SITE = 'http://localhost:8790/', NB = process.env.NB, OUT = process.env.OUT;
async function person(file, name, w) {
  const b = await chromium.launch({ args: ['--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream', '--autoplay-policy=no-user-gesture-required', `--use-file-for-fake-audio-capture=${NB}/${file}`] });
  const p = await (await b.newContext({ permissions: ['microphone'], viewport: { width: w, height: 940 } })).newPage();
  const errs = []; p.on('pageerror', (e) => errs.push(e.message));
  await p.goto(SITE);
  await p.waitForSelector('#roomRow:not([hidden])');
  const v = await p.$$eval('#roomList .roomopt', (bs) => bs.find((x) => x.querySelector('.rname').textContent.startsWith('Lounge')).dataset.id);
  await p.click('#roomBtn'); await p.click(`#roomList .roomopt[data-id="${v}"]`);
  await p.fill('#name', name); await p.click('#joinBtn');
  await p.waitForFunction(() => !document.getElementById('room').hidden && document.getElementById('status').textContent === 'Connected', null, { timeout: 20000 });
  return { b, p, errs };
}
(async () => {
  const tom = await person('speechnoise.wav', 'Tom', 420), mara = await person('silence.wav', 'Mara', 420), me = await person('silence.wav', 'Lena', 454);
  try {
    await me.p.click('#opts > summary'); await me.p.click('.seg button[data-ns="strong"]'); await me.p.click('#opts > summary');
    await me.p.waitForTimeout(4000);
    await me.p.screenshot({ path: `${OUT}/closed-454.png`, fullPage: true });
    await me.p.click('#opts > summary'); await me.p.waitForTimeout(400);
    await me.p.screenshot({ path: `${OUT}/open-454.png`, fullPage: true });
    await me.p.setViewportSize({ width: 360, height: 940 }); await me.p.waitForTimeout(400);
    await me.p.screenshot({ path: `${OUT}/open-360.png`, fullPage: true });
    await me.p.click('#opts > summary'); await me.p.waitForTimeout(400);
    await me.p.screenshot({ path: `${OUT}/closed-360.png`, fullPage: true });
    const st = await me.p.evaluate(() => ({ sum: document.getElementById('optsSum').textContent, open: document.getElementById('opts').open,
      overflow: document.documentElement.scrollWidth > innerWidth, micShown: !document.getElementById('micRow').hidden }));
    console.log(JSON.stringify(st), 'errors:', JSON.stringify(me.errs));
  } finally { for (const x of [tom, mara, me]) await x.b.close().catch(() => {}); }
})().catch((e) => { console.log('ERR', e.message.split('\n')[0]); process.exit(1); });
