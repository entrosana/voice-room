const { chromium } = require('playwright');
const OUT = process.env.OUT || __dirname + '/out';   // where nativecal.sh puts the native pictures too
(async () => {
  const b = await chromium.launch({ headless: true });
  for (const dsf of [1, 2]) {
    const p = await (await b.newContext({ viewport: { width: 416, height: 80 }, deviceScaleFactor: dsf })).newPage();
    await p.goto('file://' + __dirname + '/calib.html'); await p.waitForTimeout(300);
    require('fs').mkdirSync(OUT, { recursive: true });
    await p.screenshot({ path: `${OUT}/calib-web-${dsf}x.png` });
  }
  await b.close();
})().catch((e) => { console.log('ERR', e.message.split('\n')[0]); process.exit(1); });
