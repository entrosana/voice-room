// Microphone trouble on the bench: blocked permission before joining, each failure's message in the
// room, and "Enable microphone" retrying without a rejoin. getUserMedia / permissions are steered
// from the test (window.__micFail, window.__perm); everything else is the real page.
const { chromium } = require('playwright');
const SITE = 'http://localhost:8790/';
let fails = 0;
const check = (l, c, x = '') => { if (!c) fails++; console.log(`${c ? 'PASS' : 'FAIL'} ${l}${x ? '  ' + x : ''}`); };
const hook = (perm) => {
  window.__micFail = '';
  window.__perm = perm;
  const real = navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices);
  navigator.mediaDevices.getUserMedia = async (c) => {
    if (c && c.audio && window.__micFail) {
      if (window.__micFail === 'TypeError') throw new TypeError('test');
      throw new DOMException('test', window.__micFail);
    }
    return real(c);
  };
  const st = { state: perm, onchange: null };
  window.__permObj = st;
  const q = navigator.permissions.query.bind(navigator.permissions);
  navigator.permissions.query = async (d) => (d && d.name === 'microphone' ? st : q(d));
};
(async () => {
  const b = await chromium.launch({ args: ['--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream', '--autoplay-policy=no-user-gesture-required'] });
  // 1 blocked before joining
  const c1 = await b.newContext({ bypassCSP: true, permissions: ['microphone'] });
  await c1.addInitScript(hook, 'denied');
  const p1 = await c1.newPage();
  await p1.goto(SITE);
  await p1.waitForTimeout(500);
  check('blocked mic: warning on the join card', (await p1.$eval('#micWarn', (e) => !e.hidden && e.textContent)) === 'Your browser is blocking the microphone for this site. Click the padlock in the address bar, set Microphone to Allow, then join.');
  await p1.evaluate(() => { window.__permObj.state = 'granted'; window.__permObj.onchange(); });
  check('…and gone once it is allowed', await p1.$eval('#micWarn', (e) => e.hidden));
  // 2 failures in the room, then the retry
  const c2 = await b.newContext({ bypassCSP: true, permissions: ['microphone'] });
  await c2.addInitScript(hook, 'prompt');
  const p = await c2.newPage();
  await p.goto(SITE);
  await p.waitForTimeout(400);
  check('no warning when the mic is not blocked', await p.$eval('#micWarn', (e) => e.hidden));
  // Waits for this join's own message: after leaving, the hidden room view still holds the last
  // session's status and message until the next join clears them, so "any message" isn't enough.
  const join = async (failWith, start) => {
    await p.evaluate((f) => { window.__micFail = f; }, failWith);
    await p.fill('#name', 'Mia');
    await p.fill('#password', 'mainpass');
    await p.click('#joinBtn');
    const seen = await p.waitForFunction((st) => document.getElementById('status').textContent === 'Connected'
      && document.getElementById('roomMsg').textContent.startsWith(st), start, { timeout: 20000 }).then(() => true, () => false);
    return [seen, await p.$eval('#roomMsg', (e) => e.textContent), await p.$eval('#micRetry', (e) => !e.hidden)];
  };
  const leave = async () => { await p.click('#leaveBtn'); await p.waitForSelector('#join:not([hidden])'); };
  let [ok, m, btn] = await join('NotReadableError', 'Your microphone is busy in another app');
  check('mic in use: says so, offers Enable microphone', ok && btn, m);
  await p.evaluate(() => { window.__micFail = ''; });
  await p.click('#micRetry');
  await p.waitForFunction(() => document.getElementById('micRetry').hidden, null, { timeout: 10000 }).catch(() => {});
  check('Enable microphone: mic on, message and button gone, no rejoin', await p.$eval('#micRetry', (e) => e.hidden)
    && (await p.$eval('#roomMsg', (e) => e.textContent)) === '' && (await p.$eval('#muteLbl', (e) => e.textContent)) === 'Mute'
    && (await p.$eval('#status', (e) => e.textContent)) === 'Connected');
  await leave();
  for (const [err, start] of [['NotAllowedError', "No microphone access"], ['NotFoundError', 'No microphone found'], ['TypeError', 'The microphone could not start']]) {
    [ok, m, btn] = await join(err, start);
    check(`${err}: the right message and the button`, ok && btn, m);
    await leave();
    check(`${err}: after leaving, no button left over`, await p.$eval('#micRetry', (e) => e.hidden));
  }
  await b.close();
  console.log(fails ? `${fails} FAILED` : 'ALL PASS');
})().catch((e) => { console.log('ERROR', e.message.split('\n')[0]); process.exit(1); });
