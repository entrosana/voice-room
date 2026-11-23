// Where the page puts its parts, at the app's window size: the boxes of the join card (also with "Link to
// ... copied." under the button), the room card (also joined without a microphone: the red line and
// "Enable microphone"), the open Options, the individual login, the account card and the private room's card
// as the browser lays them out (getBoundingClientRect), written as JSON for layoutcmp.py to lay beside the
// native window's own boxes (VOICEROOM_BOXES). Bench only (test/bench), never the live site.
//   OUT=dir [LOOK=dark|light] [W=470 H=880] node layout.js      writes web-<state>.json and web-<state>.png
const { chromium } = require('playwright');
const fs = require('fs');
const SITE = 'http://localhost:8790/';
const OUT = process.env.OUT || 'out/layout';
const W = Number(process.env.W || 470), H = Number(process.env.H || 880);
const PARTS = {
  join: ['.acct-btn', '.mark', '.sub', 'h1', '#join', '#join h2', '#roomLbl', '#roomBtn', '#roomLinkBtn', '#pwFields label', '#pwFields input',
    '#joinBtn', '.getapp', '.notify-card', '.notify-card .qlabel', '.notify-card .switch', '.credit', '.seclink'],
  room: ['.mark', '.sub', 'h1', '#room', '.roomhead', '#roomCopyBtn', '.opts-btn', '.person', '.avwrap', '#muteBtn', '#leaveBtn', '.notify-card', '.credit', '.seclink'],
  options: ['.opts-btn', '.opts-body', '.opts-body .qlabel', '.picker', '.seg', '.opts-body .qinfo', '.range', '.vnum', '.person', '#muteBtn', '#leaveBtn', '#room'],
  login: ['#login', '#login h2', '#loginForm > label:not(.check)', '#loginForm > input', '#loginForm .check', '#loginForm .primary', '#loginForm .occ', '#loginCancel'],
  account: ['#account', '#account h2', '#accountForm > label', '#accountForm > input', '#accountForm .occ', '#accountForm .primary', '#accountCancel'],
  private: ['#private', '#private h2', '#private > .occ', '#privForm > label:not(.check)', '#privForm > input', '#privForm .occ', '#privForm .check', '#privSave', '#privCancel'],
  copied: ['#join', '#roomLinkBtn', '#joinBtn', '#joinMsg', '.getapp'],
  nomic: ['#room', '.person', '.pstate', '#muteBtn', '#leaveBtn', '#roomMsg', '#micRetry'],
};
const boxes = (p, sels) => p.evaluate((sels) => {
  const out = [];
  for (const sel of sels) {
    let i = 0;
    for (const e of document.querySelectorAll(sel)) {
      if (e.offsetParent === null && getComputedStyle(e).position !== 'fixed') continue;   // not shown
      const r = e.getBoundingClientRect();
      out.push({ sel, i: i++, x: r.left, y: r.top + window.scrollY, w: r.width, h: r.height, text: (e.textContent || '').trim().replace(/\s+/g, ' ').slice(0, 160) });
    }
  }
  return out;
}, sels);
(async () => {
  fs.mkdirSync(OUT, { recursive: true });
  const b = await chromium.launch({ headless: true, args: ['--use-fake-ui-for-media-stream', '--use-fake-device-for-media-stream', '--autoplay-policy=no-user-gesture-required'] });
  const ctx = await b.newContext({ viewport: { width: W, height: H }, colorScheme: process.env.LOOK === 'light' ? 'light' : 'dark' });
  await ctx.grantPermissions(['microphone', 'clipboard-read', 'clipboard-write'], { origin: 'http://localhost:8790' });
  let p = await ctx.newPage();
  await p.goto(SITE, { waitUntil: 'networkidle' });
  const save = async (name) => {
    await p.mouse.move(1, 1); await p.waitForTimeout(250);   // nothing under the pointer: no part in its hover colours
    fs.writeFileSync(`${OUT}/web-${name}.json`, JSON.stringify(await boxes(p, PARTS[name]), null, 1));
    await p.screenshot({ path: `${OUT}/web-${name}.png`, fullPage: true });
  };
  await save('join');
  // "Copy link to this room": the line under the Join button says which room's link was copied
  await p.click('#roomLinkBtn'); await p.waitForTimeout(400);
  await save('copied');
  await p.fill('#name', 'Layout'); await p.fill('#password', 'mainpass'); await p.click('#joinBtn');
  await p.waitForFunction(() => document.getElementById('status').classList.contains('ok'), null, { timeout: 30000 });
  await p.waitForTimeout(1500);
  await save('room');
  await p.click('.opts-btn'); await p.waitForTimeout(500);
  await save('options');
  await p.click('#leaveBtn');
  await p.waitForSelector('#join:not([hidden])');
  // the individual login (bench fixture: Anna / annapw), then her account card and her private room's card
  await p.click('#acctBtn'); await p.waitForSelector('#login:not([hidden])');
  await save('login');
  await p.fill('#loginName', 'Anna'); await p.fill('#loginPw', 'annapw'); await p.click('#loginForm button[type=submit]');
  await p.waitForFunction(() => document.getElementById('acctBtn').textContent.trim() === 'Anna', null, { timeout: 15000 });
  const menu = async (label) => {
    await p.click('#acctBtn');
    await p.locator('#acctMenu button', { hasText: label }).click();
  };
  await menu('Name and password'); await p.waitForSelector('#account:not([hidden])');
  await save('account');
  await p.click('#accountCancel');
  await menu('Your private room'); await p.waitForSelector('#private:not([hidden])'); await p.waitForTimeout(800);
  await save('private');
  await b.close();
  // a computer without a microphone: the page lets you in to listen, says so and offers "Enable microphone"
  const b2 = await chromium.launch({ headless: true, args: ['--use-fake-ui-for-media-stream', '--autoplay-policy=no-user-gesture-required'] });
  const ctx2 = await b2.newContext({ viewport: { width: W, height: H }, colorScheme: process.env.LOOK === 'light' ? 'light' : 'dark' });
  await ctx2.grantPermissions(['microphone'], { origin: 'http://localhost:8790' });
  p = await ctx2.newPage();
  await p.goto(SITE, { waitUntil: 'networkidle' });
  await p.fill('#name', 'Layout'); await p.fill('#password', 'mainpass'); await p.click('#joinBtn');
  await p.waitForFunction(() => document.getElementById('status').classList.contains('ok'), null, { timeout: 30000 });
  await p.waitForSelector('#micRetry:not([hidden])', { timeout: 15000 });
  await p.waitForTimeout(1000);
  await save('nomic');
  await p.click('#leaveBtn'); await p.waitForTimeout(500);
  await b2.close();
  console.log('the page\'s boxes: ' + OUT + '/web-{join,copied,room,options,login,account,private,nomic}.json');
})().catch((e) => { console.log('ERR', e.message.split('\n')[0]); process.exit(1); });
