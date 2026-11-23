// Screenshots of the room drop-down on the bench: closed and open, logged in (head counts) and guest, desktop and phone.
const { chromium } = require('playwright');
const B = __dirname, SITE = 'http://localhost:8790/', OUT = process.env.OUT;
(async () => {
  const fake = ['--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream', `--use-file-for-fake-audio-capture=${B}/tone_440.wav`];
  const b1 = await chromium.launch({ args: fake });
  const gus = await (await b1.newContext({ bypassCSP: true, permissions: ['microphone'] })).newPage();
  await gus.goto(SITE + '#games');
  await gus.waitForSelector('#roomRow:not([hidden])');
  await gus.fill('#name', 'Gus'); await gus.fill('#password', 'gamespw'); await gus.click('#joinBtn');
  await gus.waitForFunction(() => document.getElementById('status').textContent === 'Connected');
  const b2 = await chromium.launch();
  for (const [tag, vp] of [['desktop', { width: 1280, height: 860 }], ['phone', { width: 390, height: 844 }]]) {
    const ctx = await b2.newContext({ viewport: vp, deviceScaleFactor: 2 });
    const anna = await ctx.newPage();
    await anna.goto(SITE);
    await anna.click('#acctBtn'); await anna.fill('#loginName', 'Anna'); await anna.fill('#loginPw', 'annapw'); await anna.click('#loginForm button[type=submit]');
    await anna.waitForSelector('#keyFields:not([hidden])');
    // Anna makes a listed private room so the list shows every kind of room
    if (tag === 'desktop') {
      await anna.click('#acctBtn'); await anna.click('#privBtn'); await anna.waitForSelector('#private:not([hidden])');
      await anna.waitForFunction(() => document.getElementById('privMsg').textContent === '');
      await anna.fill('#privPw', 'pw'); await anna.fill('#privPw2', 'pw'); await anna.check('#privListed'); await anna.click('#privSave');
      await anna.waitForSelector('#privHave:not([hidden])'); await anna.click('#privCancel');
    }
    await anna.waitForFunction(() => document.querySelectorAll('#roomList .roomopt').length >= 4);
    await anna.waitForTimeout(800);
    const card = anna.locator('#join');
    await card.screenshot({ path: `${OUT}/${tag}-closed-loggedin.png` });
    await anna.click('#roomBtn');
    await anna.waitForTimeout(250);
    await anna.keyboard.press('ArrowDown');
    await anna.waitForTimeout(150);
    await anna.screenshot({ path: `${OUT}/${tag}-open-loggedin.png`, clip: await card.boundingBox().then((bb) => ({ x: bb.x, y: bb.y, width: bb.width, height: Math.min(bb.height + 220, vp.height - bb.y) })) });
    await anna.keyboard.press('Escape');
    const guest = await (await b2.newContext({ viewport: vp, deviceScaleFactor: 2 })).newPage();
    await guest.goto(SITE);
    await guest.waitForSelector('#roomRow:not([hidden])');
    await guest.click('#roomBtn'); await guest.waitForTimeout(250);
    const gc = guest.locator('#join');
    await guest.screenshot({ path: `${OUT}/${tag}-open-guest.png`, clip: await gc.boundingBox().then((bb) => ({ x: bb.x, y: bb.y, width: bb.width, height: Math.min(bb.height + 200, vp.height - bb.y) })) });
    await ctx.close();
  }
  await b1.close(); await b2.close();
  console.log('shots done');
})().catch((e) => { console.log('ERR', e.message.split('\n')[0]); process.exit(1); });
