const { chromium } = require('playwright');
(async () => {
  const b = await chromium.launch(); const p = await (await b.newContext({ bypassCSP: true })).newPage();
  await p.goto('http://localhost:8790/'); await p.click('#acctBtn');
  await p.fill('#loginName', 'Boss'); await p.fill('#loginPw', 'ownerpass'); await p.click('#loginForm button[type=submit]');
  await p.waitForFunction(() => !['', 'Checking…'].includes(document.getElementById('loginMsg').textContent));
  console.log('login form says:', await p.$eval('#loginMsg', (e) => e.textContent));
  await b.close();
})();
