const { chromium } = require('playwright');
(async () => {
  const b = await chromium.launch({ headless: true });
  for (const dsf of [1, 2]) {
    const p = await (await b.newContext({ viewport: { width: 416, height: 80 }, deviceScaleFactor: dsf })).newPage();
    await p.goto('file://' + __dirname + '/calib.html'); await p.waitForTimeout(300);
    await p.screenshot({ path: __dirname + `/calib-web-${dsf}x.png` });
  }
  await b.close();
})().catch((e) => { console.log('ERR', e.message.split('\n')[0]); process.exit(1); });
