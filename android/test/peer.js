// Headless Chromium as the second person: fake mic (Chromium's beep), joins the test room.
const { chromium } = require(process.env.HOME + "/browser-harness/node_modules/playwright");
(async () => {
  const b = await chromium.launch({ headless: true, args: ['--use-fake-ui-for-media-stream', '--use-fake-device-for-media-stream', '--autoplay-policy=no-user-gesture-required'].concat(process.env.PEER_WAV ? ['--use-file-for-fake-audio-capture=' + process.env.PEER_WAV] : []) });
  const p = await b.newPage();
  p.on('console', (m) => console.log(new Date().toISOString().slice(11, 19), m.text()));
  await p.goto(process.argv[2]);
  await new Promise((r) => setTimeout(r, Number(process.argv[3] || 120000)));
  await b.close();
})().catch((e) => { console.log('runner error', String(e)); process.exit(1); });
