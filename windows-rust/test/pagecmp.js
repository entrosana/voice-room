// The real page's private-room card on the bench, to compare the native card against it.
const { chromium } = require('playwright');
(async () => {
  const b = await chromium.launch({ headless: true });
  const c = await b.newContext({ viewport: { width: 470, height: 880 }, deviceScaleFactor: 1 });
  const p = await c.newPage();
  await p.goto('http://localhost:8790/');
  await p.click('#acctBtn');
  await p.fill('#loginName', 'Anna'); await p.fill('#loginPw', 'annapw');
  await p.click('#loginForm button.primary');
  await p.waitForSelector('#keyFields:not([hidden])', { timeout: 8000 });
  await p.screenshot({ path: process.argv[2] + '-join.png' });
  await p.click('#acctBtn'); await p.click('#privBtn');
  await p.waitForTimeout(1500);
  await p.screenshot({ path: process.argv[2] + '-priv.png', fullPage: true });
  await b.close();
})().catch((e) => { console.error(String(e)); process.exit(1); });
