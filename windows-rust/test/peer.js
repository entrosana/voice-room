// A web visitor on the bench (never the live site) that writes down what the page's people list shows, twice a
// second, until OUT/stop exists: who is in the room, who is shown as muted, who as speaking. The witness for
// what the others see of the native app (micrun.sh).
//   OUT=dir [NAME=Web] [ROOM_PW=mainpass] [MIC=speech.wav] [SECONDS=120] node peer.js
// writes OUT/ready once it is in the room, OUT/web-people.log, OUT/web-end.png
const { chromium } = require('playwright');
const fs = require('fs');
const OUT = process.env.OUT, NAME = process.env.NAME || 'Web';
(async () => {
  const args = ['--use-fake-ui-for-media-stream', '--use-fake-device-for-media-stream', '--autoplay-policy=no-user-gesture-required'];
  if (process.env.MIC) args.push('--use-file-for-fake-audio-capture=' + process.env.MIC);
  const b = await chromium.launch({ headless: true, args });
  const ctx = await b.newContext({ viewport: { width: 470, height: 880 } });
  await ctx.grantPermissions(['microphone'], { origin: 'http://localhost:8790' });
  const p = await ctx.newPage();
  await p.goto('http://localhost:8790/', { waitUntil: 'networkidle' });
  await p.fill('#name', NAME); await p.fill('#password', process.env.ROOM_PW || 'mainpass'); await p.click('#joinBtn');
  await p.waitForFunction(() => document.getElementById('status').classList.contains('ok'), null, { timeout: 30000 });
  fs.writeFileSync(OUT + '/ready', '1');
  let last = '';
  const t0 = Date.now(), until = Number(process.env.SECONDS || 120) * 1000;
  while (!fs.existsSync(OUT + '/stop') && Date.now() - t0 < until) {
    const rows = await p.evaluate(() => [...document.querySelectorAll('#people li')].map((li) =>
      (li.dataset.name || '?') + (li.classList.contains('muted') ? ' muted' : '') + (li.classList.contains('speaking') ? ' speaking' : '')).join(' | '));
    if (rows !== last) { fs.appendFileSync(OUT + '/web-people.log', ((Date.now() - t0) / 1000).toFixed(1) + 's  ' + rows + '\n'); last = rows; }
    await p.waitForTimeout(500);
  }
  await p.screenshot({ path: OUT + '/web-end.png' });
  await p.click('#leaveBtn').catch(() => {});
  await p.waitForTimeout(300);
  await b.close();
})().catch((e) => { console.log('ERR', e.message.split('\n')[0]); process.exit(1); });
