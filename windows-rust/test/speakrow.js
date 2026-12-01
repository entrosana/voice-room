// A web listener on the bench (never the live site) that photographs itself while the talker's row is lit
// ("speaking"), up to six times: OUT/web-speak-<n>.png. For speakrow.sh, which lays the lit row beside the
// native window's. Its own microphone is a silent file, so that only the talker's row lights up.
//   OUT=dir SILENT=silent.wav node speakrow.js      writes OUT/viewer-ready, then OUT/viewer-done
const { chromium } = require('playwright');
const fs = require('fs');
const OUT = process.env.OUT;
(async () => {
  const b = await chromium.launch({ headless: true, args: ['--use-fake-ui-for-media-stream', '--use-fake-device-for-media-stream', '--use-file-for-fake-audio-capture=' + process.env.SILENT, '--autoplay-policy=no-user-gesture-required'] });
  const ctx = await b.newContext({ viewport: { width: 470, height: 880 }, colorScheme: 'dark' });
  await ctx.grantPermissions(['microphone'], { origin: 'http://localhost:8790' });
  const p = await ctx.newPage();
  await p.goto('http://localhost:8790/', { waitUntil: 'networkidle' });
  await p.fill('#name', 'Viewer'); await p.fill('#password', 'mainpass'); await p.click('#joinBtn');
  await p.waitForFunction(() => document.getElementById('status').classList.contains('ok'), null, { timeout: 30000 });
  await p.mouse.move(1, 1);
  fs.writeFileSync(OUT + '/viewer-ready', '1');
  let n = 0;
  const t0 = Date.now();
  while (n < 6 && Date.now() - t0 < 40000) {
    const lit = await p.evaluate(() => [...document.querySelectorAll('#people li')].some((li) => li.dataset.name === 'Talker' && li.classList.contains('speaking')));
    if (lit) {
      await p.screenshot({ path: `${OUT}/web-speak-${n}.png` });
      n++;
      await p.waitForTimeout(700);
    } else await p.waitForTimeout(100);
  }
  fs.writeFileSync(OUT + '/viewer-done', String(n));
  await p.click('#leaveBtn').catch(() => {}); await p.waitForTimeout(300);
  await b.close();
})().catch((e) => { console.log('ERR', e.message.split('\n')[0]); process.exit(1); });
