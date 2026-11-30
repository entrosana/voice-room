// Drives bench page repub.html: one talker, one listener, a series of republishes. Prints one JSON object.
//   node repub.js WS_URL TOKEN_TALKER TOKEN_LISTENER TONE_WAV BREAKS MAKES
const { chromium } = require('playwright');
(async () => {
  const [url, tokT, tokL, wav, breaks, makes] = process.argv.slice(2);
  const b = await chromium.launch({
    headless: true,
    args: ['--use-fake-ui-for-media-stream', '--use-fake-device-for-media-stream', '--use-file-for-fake-audio-capture=' + wav,
      '--autoplay-policy=no-user-gesture-required', '--mute-audio'],
  });
  const page = async () => {
    const c = await b.newContext();
    await c.grantPermissions(['microphone'], { origin: 'http://localhost:8790' });
    const p = await c.newPage();
    await p.goto('http://localhost:8790/repub.html');
    return p;
  };
  const T = await page(), L = await page();
  const version = await L.evaluate(([u, t]) => connect(u, t), [url, tokL]);
  await L.evaluate(() => listen());
  console.error('listener audio clock: ' + await L.evaluate(() => audioState()));
  await T.evaluate(([u, t]) => connect(u, t), [url, tokT]);
  await T.evaluate(() => publishFirst(true));
  await T.waitForTimeout(4000);
  for (let i = 0; i < 3; i++) { await T.evaluate(() => muteFor(1000)); await T.waitForTimeout(1500); }
  const plan = [];
  for (let i = 0; i < Number(breaks); i++) plan.push(['break', i % 2 === 1]); // RED off, on, off, ...
  for (let i = 0; i < Number(makes); i++) plan.push(['make', i % 2 === 1]);
  const errors = [];
  for (const [order, red] of plan) {
    try { await T.evaluate(([r, o]) => republish(r, o), [red, order]); } catch (e) { errors.push(order + ': ' + e.message.split('\n')[0]); }
    await T.waitForTimeout(3000);
  }
  const out = { version, errors, talker: await T.evaluate(() => log), listener: await L.evaluate(() => log), voices: await L.evaluate(() => voices()),
    clock: await L.evaluate(() => clock()), blocks: await L.evaluate(() => blocks), rstats: await L.evaluate(() => rstats) };
  console.log(JSON.stringify(out));
  await b.close();
})().catch((e) => { console.log(JSON.stringify({ fatal: e.message.split('\n')[0] })); process.exit(1); });
