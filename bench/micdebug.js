// Why does the second failing join show the first failure's message? Log every getUserMedia call
// and every change of #roomMsg, with times.
const { chromium } = require('playwright');
const SITE = 'http://localhost:8790/';
const hook = () => {
  window.__micFail = '';
  window.__t0 = performance.now();
  const t = () => Math.round(performance.now() - window.__t0);
  const real = navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices);
  navigator.mediaDevices.getUserMedia = async (c) => {
    const f = window.__micFail;
    console.log(`${t()} gUM audio=${JSON.stringify(c && c.audio)} fail=${f}`);
    if (c && c.audio && f) throw new DOMException('test', f);
    return real(c);
  };
  document.addEventListener('DOMContentLoaded', () => {
    new MutationObserver(() => console.log(`${t()} roomMsg="${document.getElementById('roomMsg').textContent.slice(0, 40)}" status=${document.getElementById('status').textContent}`))
      .observe(document.getElementById('roomMsg'), { childList: true, characterData: true, subtree: true });
  });
};
(async () => {
  const b = await chromium.launch({ args: ['--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream'] });
  const c = await b.newContext({ bypassCSP: true, permissions: ['microphone'] });
  await c.addInitScript(hook);
  const p = await c.newPage();
  p.on('console', (m) => { if (/^\d+ (gUM|roomMsg|MARK)/.test(m.text())) console.log(m.text()); });
  await p.goto(SITE);
  for (const f of ['NotAllowedError', 'NotFoundError', 'TypeError']) {
    await p.evaluate((x) => { window.__micFail = x; console.log(`${Math.round(performance.now() - window.__t0)} MARK join with ${x}, stored mic=${localStorage.getItem('voice.mic')}`); }, f);
    await p.fill('#name', 'Mia'); await p.fill('#password', 'mainpass'); await p.click('#joinBtn');
    await p.waitForFunction(() => document.getElementById('status').textContent === 'Connected', null, { timeout: 20000 });
    await p.waitForTimeout(3000);
    console.log(`after 3 s: ${(await p.$eval('#roomMsg', (e) => e.textContent)).slice(0, 50)}`);
    await p.click('#leaveBtn'); await p.waitForSelector('#join:not([hidden])');
  }
  await b.close();
})().catch((e) => { console.log('ERROR', e.message.split('\n')[0]); process.exit(1); });
