// The web page's own ring on the bench, enlarged, with a steady voice-like sound as its microphone.
const { chromium } = require('playwright');
(async () => {
  const b = await chromium.launch({ headless: true, args: ['--use-fake-ui-for-media-stream', '--use-fake-device-for-media-stream',
    `--use-file-for-fake-audio-capture=${process.env.WAV}`, '--autoplay-policy=no-user-gesture-required'] });
  const ctx = await b.newContext({ viewport: { width: 470, height: 880 }, deviceScaleFactor: Number(process.env.DSF || 2), colorScheme: 'dark' });
  await ctx.grantPermissions(['microphone'], { origin: 'http://localhost:8790' });
  const p = await ctx.newPage();
  await p.goto('http://localhost:8790/', { waitUntil: 'networkidle' });
  await p.evaluate(() => { localStorage.setItem('voice.ns', 'off'); });
  await p.reload({ waitUntil: 'networkidle' });
  await p.fill('#name', 'Web Ada'); await p.fill('#password', 'mainpass'); await p.click('#joinBtn');
  await p.waitForFunction(() => document.getElementById('status').classList.contains('ok'), null, { timeout: 30000 });
  await p.waitForTimeout(Number(process.env.WAIT || 9000));
  for (let i = 0; i < 3; i++) { await p.screenshot({ path: `${process.env.OUT}-${i}.png` }); await p.waitForTimeout(700); }
  await p.waitForTimeout(Number(process.env.STAY || 16000));
  await b.close();
})().catch((e) => { console.log('ERR', e.message.split('\n')[0]); process.exit(1); });
