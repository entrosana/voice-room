// Rooms + private rooms, end to end on the bench (never the live room). Each person is a
// separate Chromium whose fake microphone plays its own tone: Gus 440 Hz, Anna 1000 Hz,
// Cara 1700 Hz. Hearing = the receiver's audio shows the sender's tone.
const { chromium } = require('playwright');
const crypto = require('crypto');
const fs = require('fs');
const spectrum = require('./spectrum.js');
const B = __dirname, SITE = 'http://localhost:8790/', SHOTS = process.env.SHOTS || B + '/shots';
fs.mkdirSync(SHOTS, { recursive: true });
let fails = 0;
const check = (label, cond, extra = '') => { if (!cond) fails++; console.log(`${cond ? 'PASS' : 'FAIL'} ${label}${extra ? '  ' + extra : ''}`); };
// the sender's tone is the strongest frequency (browser noise suppression turns a steady tone down after a few
// seconds, in every room alike, so the level and purity vary; a client without the key decodes nothing at all)
const hears = (spec, who, hz) => spec && spec[who] && typeof spec[who] === 'object' && Math.abs(spec[who].hz - hz) <= 20 && spec[who].share > 0.25;
const b64u = (b) => Buffer.from(b).toString('base64url');
const lkUrl = /ws_url' => '([^']+)'/.exec(fs.readFileSync(B + '/voice-data/config.php', 'utf8'))[1];
const mint = (room, id) => {
  const now = Math.floor(Date.now() / 1000);
  const h = b64u(JSON.stringify({ alg: 'HS256', typ: 'JWT' }));
  const p = b64u(JSON.stringify({ iss: 'devkey', sub: id, name: id, nbf: now - 5, exp: now + 600, video: { room, roomJoin: true, canSubscribe: true, canPublish: false } }));
  return `${h}.${p}.${b64u(crypto.createHmac('sha256', 'secret').update(`${h}.${p}`).digest())}`;
};
async function person(tone) {
  const args = ['--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream', '--autoplay-policy=no-user-gesture-required'];
  if (tone) args.push(`--use-file-for-fake-audio-capture=${B}/tone_${tone}.wav`);
  const browser = await chromium.launch({ args });
  const ctx = await browser.newContext({ bypassCSP: true, permissions: ['microphone', 'clipboard-read', 'clipboard-write'], viewport: { width: 420, height: 900 } });
  const page = await ctx.newPage();
  page.on('pageerror', (e) => console.log(`  [page error ${tone}] ${e.message}`));
  return { browser, page };
}
// the room list (2026-11-12): names, a row's badges and head count, the chosen row
const options = (page) => page.$$eval('#roomList .roomopt .rname', (ns) => ns.map((n) => n.textContent));
const rowInfo = (page, name) => page.$$eval('#roomList .roomopt', (bs, nm) => {
  const b = bs.find((x) => x.querySelector('.rname').textContent === nm);
  return b ? { badges: [...b.querySelectorAll('.rb')].map((x) => x.textContent), count: (b.querySelector('.rmeta') || {}).textContent || '' } : null;
}, name);
const chosenRow = (page) => page.$eval('#roomList [aria-selected="true"]', (b) => ({ id: b.dataset.id, name: b.querySelector('.rname').textContent }));
const hasRow = (start) => [...document.querySelectorAll('#roomList .rname')].some((n) => n.textContent.startsWith(start));
const connected = (page) => page.waitForFunction(() => !document.getElementById('room').hidden && document.getElementById('status').textContent === 'Connected', null, { timeout: 20000 });
const joinMsg = (page) => page.$eval('#joinMsg', (e) => e.textContent);
const pick = async (page, label) => {
  const v = await page.$$eval('#roomList .roomopt', (bs, l) => bs.find((b) => b.querySelector('.rname').textContent.startsWith(l)).dataset.id, label);
  await page.click('#roomBtn');   // open our drop-down, then click the room in it
  await page.click(`#roomList .roomopt[data-id="${v}"]`);
  await page.waitForFunction(() => document.getElementById('roomList').hidden);
  return v;
};

(async () => {
  const gus = await person(440), anna = await person(1000), cara = await person(1700), rogue = await person(0), boss = await person(0);
  try {
    // 1 guest into Games with its password
    await gus.page.goto(SITE);
    await gus.page.waitForSelector('#roomRow:not([hidden])');
    const gOpts = await options(gus.page);
    check('guest picker: Main room, Games, Lounge', JSON.stringify(gOpts) === JSON.stringify(['Main room', 'Games', 'Lounge']), JSON.stringify(gOpts));
    await pick(gus.page, 'Lounge');
    check('guest picking Lounge: open, no password field', (await gus.page.$eval('#roomNote', (e) => !e.hidden && e.textContent)) === 'Open room: no password needed.'
      && await gus.page.$eval('#guestPwRow', (e) => e.hidden));
    await pick(gus.page, 'Games');
    await gus.page.click('#roomLinkBtn');   // a public room: everybody may copy its link
    await gus.page.waitForFunction(() => document.getElementById('joinMsg').textContent === 'Link to Games copied.');
    check('guest copies the link of Games', (await gus.page.evaluate(() => navigator.clipboard.readText())) === SITE + '#games');
    await gus.page.fill('#name', 'Gus');
    await gus.page.fill('#password', 'mainpass');
    await gus.page.click('#joinBtn');
    await gus.page.waitForFunction(() => document.getElementById('joinMsg').textContent !== '' && document.getElementById('joinMsg').textContent !== 'Checking…');
    check('guest: main password refused for Games', (await joinMsg(gus.page)) === 'Wrong password.', await joinMsg(gus.page));
    await gus.page.fill('#password', 'gamespw');
    await gus.page.click('#joinBtn');
    await connected(gus.page);
    check('guest in Games, title shown', (await gus.page.$eval('#roomTitle', (e) => !e.hidden && e.textContent)) === 'Games');
    check('in Games: Copy link shown', !(await gus.page.$eval('#roomCopyBtn', (e) => e.hidden)));
    await gus.page.screenshot({ path: `${SHOTS}/1-gus-in-games.png` });

    // 2 Anna (individual login) into Games: needs its password
    await anna.page.goto(SITE);
    await anna.page.click('#acctBtn');
    await anna.page.fill('#loginName', 'Anna');
    await anna.page.fill('#loginPw', 'annapw');
    await anna.page.click('#loginForm button[type=submit]');
    await anna.page.waitForSelector('#keyFields:not([hidden])');
    await anna.page.waitForFunction(() => !!document.querySelector('#roomList .roomopt .rmeta:not([hidden])'));   // logged in: head counts arrive
    const aGames = await rowInfo(anna.page, 'Games'), aLounge = await rowInfo(anna.page, 'Lounge');
    check('Anna sees Games as Password with Gus counted at once, Lounge as Open', JSON.stringify(aGames.badges) === '["Password"]'
      && JSON.stringify(aLounge.badges) === '["Open"]' && aGames.count === '1 person in it', JSON.stringify([aGames, aLounge]));
    await anna.page.screenshot({ path: `${SHOTS}/2-anna-picker.png` });
    await pick(anna.page, 'Lounge');
    check('Anna: Lounge asks no password', await anna.page.$eval('#roomPwFields', (e) => e.hidden));
    await pick(anna.page, 'Games');
    check('Anna: Games asks its password', !(await anna.page.$eval('#roomPwFields', (e) => e.hidden)));
    await anna.page.fill('#roomPw', 'gamespw');
    await anna.page.click('#joinBtn');
    await connected(anna.page);
    await anna.page.waitForTimeout(4000);
    const sGus = await spectrum(gus.page, 'page'), sAnna = await spectrum(anna.page, 'page');
    check('Games: Gus hears Anna (1000 Hz)', hears(sGus, 'Anna', 1000), JSON.stringify(sGus));
    check('Games: Anna hears Gus (440 Hz)', hears(sAnna, 'Gus', 440), JSON.stringify(sAnna));
    await anna.page.click('#leaveBtn');
    await anna.page.waitForSelector('#join:not([hidden])');

    // 3 Anna makes her private room
    await anna.page.click('#acctBtn');
    await anna.page.click('#privBtn');
    await anna.page.waitForSelector('#private:not([hidden])');
    await anna.page.waitForFunction(() => document.getElementById('privMsg').textContent === '');
    const PW = 'Anna private ü 🔒 room';
    await anna.page.fill('#privPw', PW);
    await anna.page.fill('#privPw2', PW);
    await anna.page.check('#privListed');   // listed: everyone sees it in the room list (2026-11-12)
    await anna.page.click('#privSave');
    await anna.page.waitForSelector('#privHave:not([hidden])');
    check('created listed', (await anna.page.$eval('#privState', (e) => e.textContent)).includes('Everyone sees it in the room list.'));
    const link = await anna.page.$eval('#privLink', (e) => e.value);
    const pid = (/-(x[0-9a-f]{10})$/.exec(link) || [])[1];
    check("private room created, link = name + id", !!pid && link.includes("/#annas-room-x"), link);
    await anna.page.screenshot({ path: `${SHOTS}/3-anna-private-card.png` });
    const stored = JSON.parse(fs.readFileSync(B + '/voice-data/rooms.json', 'utf8')).rooms[pid];
    check('server stored no password', !JSON.stringify(stored).includes('Anna private'), JSON.stringify(Object.keys(stored)));
    // the page's derivation = the reference vectors (Python hashlib)
    const vec = await anna.page.evaluate(() => window.voiceRoomDerive('Anna secret ü 🔒', 'AAAAAAAAAAAAAAAAAAAAAA', 310000));
    check('page key derivation = reference vector', vec.auth === 'LJWqhTl1mExJbpczg9kH2-dw5TWISOppa9PpMCIqX4c' && vec.key === 'zYy6Aa_Ko926VwCVg4CYfSWzQjF9cfHSZAuNHisljic', JSON.stringify(vec));

    // 4 Cara opens the link (a guest: private rooms only through their link)
    await cara.page.goto(link);
    await cara.page.waitForFunction((id) => (document.querySelector('#roomList [aria-selected="true"]') || {}).dataset?.id === id, pid);
    const cRow = await rowInfo(cara.page, "Anna's room");
    check('link preselects the private room for a guest: Private, Encrypted, no head count', (await chosenRow(cara.page)).name === "Anna's room"
      && JSON.stringify(cRow.badges) === '["Private","Encrypted"]' && cRow.count === '', JSON.stringify(cRow));
    check('private note shown', (await cara.page.$eval('#roomNote', (e) => !e.hidden && e.textContent)).startsWith('Private room, end-to-end encrypted'));
    check("a guest has no Copy link for someone's private room", await cara.page.$eval('#roomLinkBtn', (e) => e.hidden));
    await cara.page.fill('#name', 'Cara');
    await cara.page.fill('#password', 'not the password');
    await cara.page.click('#joinBtn');
    await cara.page.waitForFunction(() => !['', 'Checking…', 'Unlocking…'].includes(document.getElementById('joinMsg').textContent));
    check('wrong private password refused', (await joinMsg(cara.page)) === 'Wrong password.', await joinMsg(cara.page));
    await cara.page.fill('#password', PW);
    await cara.page.click('#joinBtn');
    await connected(cara.page);
    check('Cara in the private room, encryption line shown', await cara.page.$eval('#e2eeNote', (e) => !e.hidden));
    check('…and no Copy link in it', await cara.page.$eval('#roomCopyBtn', (e) => e.hidden));
    await cara.page.screenshot({ path: `${SHOTS}/4-cara-private.png` });

    // 5 Anna joins her own room
    await anna.page.click('#privCancel');
    await pick(anna.page, "Anna's room");
    check('Anna: her room asks its password', !(await anna.page.$eval('#roomPwFields', (e) => e.hidden)));
    check("Anna may copy her own room's link", !(await anna.page.$eval('#roomLinkBtn', (e) => e.hidden)));
    await anna.page.fill('#roomPw', PW);
    await anna.page.click('#joinBtn');
    await connected(anna.page);
    await anna.page.waitForTimeout(5000);
    const sCara = await spectrum(cara.page, 'page'), sAnna2 = await spectrum(anna.page, 'page');
    check('private: Cara hears Anna (1000 Hz), decrypted', hears(sCara, 'Anna', 1000), JSON.stringify(sCara));
    check('private: Anna hears Cara (1700 Hz), decrypted', hears(sAnna2, 'Cara', 1700), JSON.stringify(sAnna2));

    // 6 a rogue with the server's own keys, skipping join.php: in the room, but no audio
    await rogue.page.goto(SITE + 'rogue.html');
    await rogue.page.evaluate(([u, t]) => window.go(u, t), [lkUrl, mint('private-' + pid, 'rogue-plain')]);
    await rogue.page.waitForTimeout(5000);
    const sRogue = await spectrum(rogue.page, 'rogue');
    check('rogue without the key: neither tone comes through', !hears(sRogue, 'Anna', 1000) && !hears(sRogue, 'Cara', 1700), JSON.stringify(sRogue));
    await rogue.page.evaluate(() => window.room.disconnect());
    await rogue.page.goto(SITE + 'rogue.html');
    await rogue.page.evaluate(([u, t]) => window.go(u, t, 'definitely-not-the-key-000000000000000000000'), [lkUrl, mint('private-' + pid, 'rogue-wrongkey')]);
    await rogue.page.waitForTimeout(5000);
    const sRogue2 = await spectrum(rogue.page, 'rogue');
    const errs = await rogue.page.evaluate(() => window.errors);
    check('rogue with a wrong key: no tone, decryption errors', !hears(sRogue2, 'Anna', 1000) && !hears(sRogue2, 'Cara', 1700), JSON.stringify(sRogue2) + ` errors=${errs}`);
    await rogue.page.evaluate(() => window.room.disconnect());

    // 7 the owner: sees the private room, cannot get in without its password
    await boss.page.goto(SITE);
    await boss.page.click('#acctBtn');
    await boss.page.fill('#loginName', 'Boss');
    await boss.page.fill('#loginPw', 'ownerpass');
    await boss.page.click('#loginForm button[type=submit]');
    await boss.page.waitForSelector('#keyFields:not([hidden])');
    await boss.page.waitForFunction(() => [...document.querySelectorAll('#roomList .rname')].some((n) => n.textContent.startsWith("Anna's room")));
    const bGames = await rowInfo(boss.page, 'Games'), bPriv = await rowInfo(boss.page, "Anna's room");
    check('owner list: Games with its head count, the private room without one', bGames.count === '1 person in it'
      && JSON.stringify(bPriv.badges) === '["Private","Encrypted"]' && bPriv.count === '', JSON.stringify([bGames, bPriv]));
    await pick(boss.page, "Anna's room");
    await boss.page.fill('#roomPw', 'owner guess');
    await boss.page.click('#joinBtn');
    await boss.page.waitForFunction(() => !['', 'Checking…', 'Unlocking…'].includes(document.getElementById('joinMsg').textContent));
    check('owner with a wrong password: refused', (await joinMsg(boss.page)) === 'Wrong password.', await joinMsg(boss.page));
    // the dashboard: the private room counted, its people not named
    let dash = '';
    for (let i = 0; i < 12; i++) {   // LiveKit drops a participant that just left a moment later
      await boss.page.goto(SITE + 'owner');
      dash = await boss.page.textContent('body');
      if (/In private rooms: 2\b/.test(dash)) break;
      await boss.page.waitForTimeout(2500);
    }
    check('dashboard: Games with Gus in it', /In the rooms now[\s\S]*Games[\s\S]*Gus/.test(dash));
    check('dashboard: private room counted, Cara never named', /In private rooms: 2/.test(dash) && /Anna's room[\s\S]*2 in it now/.test(dash) && !dash.includes('Cara'));
    await boss.page.screenshot({ path: `${SHOTS}/5-dashboard.png`, fullPage: true });
    // closing Games removes Gus
    const closeBtn = boss.page.locator('ul.rooms li', { hasText: 'Games' }).locator('button', { hasText: 'Close' });
    await closeBtn.click();
    await boss.page.waitForLoadState();
    await gus.page.waitForSelector('#join:not([hidden])', { timeout: 15000 });
    check('Gus removed when Games closes', (await joinMsg(gus.page)) === 'You were removed from the room.', await joinMsg(gus.page));
    await gus.page.waitForFunction(() => ![...document.querySelectorAll('#roomList .rname')].some((n) => n.textContent.startsWith('Games')));
    check('Games gone from the picker', !(await options(gus.page)).some((o) => o.startsWith('Games')));
    // 8 the main room still as before
    await pick(gus.page, 'Main room');
    await gus.page.fill('#password', 'mainpass');
    await gus.page.click('#joinBtn');
    await connected(gus.page);
    check('main room with the main password', (await gus.page.$eval('#roomTitle', (e) => e.textContent)) === 'Main room');
    // 8b the owner in a room: Mute works there (owner.php gets the room); in a private room no owner buttons
    await gus.page.click('#leaveBtn');
    await gus.page.waitForSelector('#join:not([hidden])');
    await gus.page.goto(SITE + '#lounge');   // the room's link, by its name
    await gus.page.waitForFunction(() => (document.querySelector('#roomList [aria-selected="true"] .rname') || {}).textContent?.startsWith('Lounge'));
    check('#lounge link chooses Lounge', true);
    await gus.page.click('#joinBtn');   // open room: name only
    await connected(gus.page);
    check('guest in the open room with no password', (await gus.page.$eval('#roomTitle', (e) => e.textContent)) === 'Lounge');
    await boss.page.goto(SITE);
    await boss.page.waitForFunction(() => [...document.querySelectorAll('#roomList .rname')].some((n) => n.textContent.startsWith('Lounge')));
    await pick(boss.page, 'Lounge');
    await boss.page.click('#joinBtn');
    await connected(boss.page);
    await boss.page.waitForSelector('#people.owner li[data-name="Gus"] .oact.mute', { timeout: 10000 });
    await boss.page.click('#people li[data-name="Gus"] .oact.mute');
    await gus.page.waitForFunction(() => document.getElementById('muteLbl').textContent === 'Unmute', null, { timeout: 10000 }).catch(() => {});
    check('owner mutes Gus in Lounge from the room', (await gus.page.$eval('#muteLbl', (e) => e.textContent)) === 'Unmute', await boss.page.$eval('#roomMsg', (e) => e.textContent));
    await boss.page.click('#leaveBtn');
    await boss.page.waitForSelector('#join:not([hidden])');
    await pick(boss.page, "Anna's room");
    await boss.page.fill('#roomPw', PW);
    await boss.page.click('#joinBtn');
    await connected(boss.page);
    await boss.page.waitForTimeout(2500);
    // 2026-11-17 (owner: «make sure owner has always rights to mute and kick»): the owner moderates here too
    await boss.page.waitForSelector('#people.owner li[data-name="Cara"] .oact.mute', { timeout: 10000 }).catch(() => {});
    check('owner WITH the password is in the private room and has Mute/Remove there',
      await boss.page.$eval('#e2eeNote', (e) => !e.hidden) && await boss.page.$eval('#people', (e) => e.classList.contains('owner')));
    await boss.page.click('#people li[data-name="Cara"] .oact.mute');
    await cara.page.waitForFunction(() => document.getElementById('muteLbl').textContent === 'Unmute', null, { timeout: 10000 }).catch(() => {});
    check("owner mutes Cara in Anna's private room", (await cara.page.$eval('#muteLbl', (e) => e.textContent)) === 'Unmute', await boss.page.$eval('#roomMsg', (e) => e.textContent));
    await cara.page.click('#muteBtn');   // she may unmute herself
    await cara.page.waitForFunction(() => document.getElementById('muteLbl').textContent === 'Mute', null, { timeout: 10000 }).catch(() => {});
    check('…and Cara unmutes herself', (await cara.page.$eval('#muteLbl', (e) => e.textContent)) === 'Mute');
    await boss.page.click('#leaveBtn');
    await boss.page.waitForSelector('#join:not([hidden])');
    // 9 Anna changes her room's password: everyone in it is out
    await anna.page.click('#leaveBtn');
    await anna.page.waitForSelector('#join:not([hidden])');
    await anna.page.click('#acctBtn');
    await anna.page.click('#privBtn');
    await anna.page.waitForSelector('#privHave:not([hidden])');
    await anna.page.fill('#privPw', 'second password');
    await anna.page.fill('#privPw2', 'second password');
    await anna.page.click('#privSave');
    await anna.page.waitForFunction(() => document.getElementById('privMsg').textContent.startsWith('New password set'));
    await cara.page.waitForSelector('#join:not([hidden])', { timeout: 15000 });
    check('new private password disconnects whoever was in', (await joinMsg(cara.page)) === 'You were removed from the room.', await joinMsg(cara.page));
    // 10 one namespace: Gus is in Lounge, so nobody else may be "gus" in any room; no guest may be "Anna" or "Lounge"
    await cara.page.goto(SITE);
    await cara.page.waitForSelector('#roomRow:not([hidden])');
    await pick(cara.page, 'Main room');
    await cara.page.fill('#name', 'GUS');
    await cara.page.fill('#password', 'mainpass');
    await cara.page.click('#joinBtn');
    await cara.page.waitForFunction(() => !['', 'Checking…'].includes(document.getElementById('joinMsg').textContent));
    check('"gus" refused in another room while Gus is in Lounge', (await joinMsg(cara.page)) === 'Someone already uses that name right now. Choose another one.', await joinMsg(cara.page));
    await cara.page.fill('#name', 'Lounge');
    await cara.page.click('#joinBtn');
    await cara.page.waitForFunction(() => document.getElementById('joinMsg').textContent.startsWith('That name belongs to a room'));
    check("a guest can't be called like a room", true);
    await cara.page.goto(SITE + '#lounge');
    await cara.page.waitForFunction(() => (document.querySelector('#roomList [aria-selected="true"] .rname') || {}).textContent?.startsWith('Lounge'));
    await cara.page.fill('#name', 'Anna');
    await cara.page.click('#joinBtn');
    await cara.page.waitForFunction(() => document.getElementById('joinMsg').textContent.startsWith('That name belongs'));
    check("a guest can't be Anna (individual login)", true);
    await cara.page.fill('#name', 'Cara');
    await cara.page.click('#joinBtn');
    await connected(cara.page);
    check('with a free name she gets in', (await cara.page.$eval('#roomTitle', (e) => e.textContent)) === 'Lounge');
    // 11 Anna makes her room open (no password, after a confirmation); Cara joins it with her name only
    anna.page.on('dialog', (d) => d.accept());
    await anna.page.fill('#privPw', '');
    await anna.page.fill('#privPw2', '');
    await anna.page.click('#privSave');
    await anna.page.waitForFunction(() => document.getElementById('privMsg').textContent.startsWith('Your room is open now'));
    check('private room made open after a confirmation', (await anna.page.$eval('#privState', (e) => e.textContent)).startsWith('Right now your room is open: no password, not encrypted.'));
    await anna.page.screenshot({ path: `${SHOTS}/6-anna-private-open.png` });
    await cara.page.click('#leaveBtn');
    await cara.page.waitForSelector('#join:not([hidden])');
    await cara.page.goto(link);
    await cara.page.waitForFunction((id) => (document.querySelector('#roomList [aria-selected="true"]') || {}).dataset?.id === id, pid);
    check('open private room: no password field, open note', await cara.page.$eval('#guestPwRow', (e) => e.hidden)
      && (await cara.page.$eval('#roomNote', (e) => e.textContent)) === 'Open room: no password needed. Not end-to-end encrypted.');
    await cara.page.fill('#name', 'Cara');
    await cara.page.click('#joinBtn');
    await connected(cara.page);
    check('Cara in the open private room, no encryption line', await cara.page.$eval('#e2eeNote', (e) => e.hidden));
    // 12 Anna names her room and moderates it: mute, then remove Cara (2026-11-12)
    await anna.page.fill('#privName', 'Movie Night');
    await anna.page.click('#privNameSave');
    await anna.page.waitForFunction(() => document.getElementById('privMsg').textContent.startsWith('Saved. Your room is called Movie Night'));
    check('room named, link follows', (await anna.page.$eval('#privLink', (e) => e.value)).endsWith('#movie-night-' + pid));
    await anna.page.click('#privCancel');
    await anna.page.waitForFunction(() => [...document.querySelectorAll('#roomList .rname')].some((n) => n.textContent.startsWith('Movie Night')));
    await pick(anna.page, 'Movie Night');
    await anna.page.click('#joinBtn');
    await connected(anna.page);
    await anna.page.waitForSelector('#people.owner li[data-name="Cara"] .oact.mute', { timeout: 10000 });
    await anna.page.click('#roomCopyBtn');
    await anna.page.waitForFunction(() => document.getElementById('roomMsg').textContent.startsWith('Link to Movie Night copied'));
    check('in her room Anna copies its link', (await anna.page.evaluate(() => navigator.clipboard.readText())).endsWith('#movie-night-' + pid));
    // the owner account (Boss) in Anna's room: no Mute/Remove on his row, and the server refuses it anyway
    await boss.page.goto(SITE);
    await boss.page.waitForFunction(() => [...document.querySelectorAll('#roomList .rname')].some((n) => n.textContent.startsWith('Movie Night')));
    await pick(boss.page, 'Movie Night');
    await boss.page.click('#joinBtn');
    await connected(boss.page);
    await anna.page.waitForSelector('#people li[data-name="Boss"]', { timeout: 10000 });
    await anna.page.waitForTimeout(1500);
    check("Anna sees no Mute/Remove on the owner's row", await anna.page.$eval('#people li[data-name="Boss"] .oact.kick', (b) => getComputedStyle(b).display === 'none'));
    const bossId = await anna.page.$eval('#people li[data-name="Boss"]', (li) => li.dataset.identity);
    const annaLogin = await anna.page.evaluate(() => localStorage.getItem('voice.login') || sessionStorage.getItem('voice.login'));
    const kickBoss = await anna.page.evaluate(async ([id, room, login]) => {
      const r = await fetch('join.php', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ moderate: 'kick', login, room, identity: id }) });
      return [r.status, (await r.json()).message];
    }, [bossId, pid, annaLogin]);
    check('the server refuses to remove the owner', kickBoss[0] === 409 && /can't be muted or removed/.test(kickBoss[1]), JSON.stringify(kickBoss));
    await boss.page.click('#leaveBtn');
    check('in her own room Anna has Mute/Remove on Cara, none on herself', await anna.page.$eval('#people li.me .oact.mute', (b) => getComputedStyle(b).display === 'none'));
    await anna.page.click('#people li[data-name="Cara"] .oact.mute');
    await cara.page.waitForFunction(() => document.getElementById('muteLbl').textContent === 'Unmute', null, { timeout: 10000 }).catch(() => {});
    check('Anna mutes Cara', (await cara.page.$eval('#muteLbl', (e) => e.textContent)) === 'Unmute', await anna.page.$eval('#roomMsg', (e) => e.textContent));
    await anna.page.waitForSelector('#people li[data-name="Cara"] .oact.mute:text("Unmute")', { timeout: 5000 }).catch(() => {});
    check('…and may unmute whom she muted', (await anna.page.$eval('#people li[data-name="Cara"] .oact.mute', (b) => b.textContent)) === 'Unmute');
    await anna.page.click('#people li[data-name="Cara"] .oact.kick');
    await cara.page.waitForSelector('#join:not([hidden])', { timeout: 15000 });
    check('Anna removes Cara from her room', (await joinMsg(cara.page)) === 'You were removed from the room.', await anna.page.$eval('#roomMsg', (e) => e.textContent));
    await anna.page.screenshot({ path: `${SHOTS}/7-anna-moderates.png` });
    // 13 an end-to-end encrypted owner room made on the dashboard (2026-11-12): the password stays in the browser
    await boss.page.goto(SITE + 'owner');
    const sent = [];
    boss.page.on('request', (q) => { if (q.method() === 'POST') sent.push(q.postData() || ''); });
    await boss.page.fill('#rname', 'Vault');
    await boss.page.fill('#rpass', 'vault pw secret');
    await boss.page.check('form.padd.pwform input[name="e2ee"]');
    await boss.page.click('form.padd.pwform button[type="submit"]');
    await boss.page.waitForLoadState();
    await boss.page.waitForSelector('text=end-to-end encrypted: its password never reached', { timeout: 15000 }).catch(() => {});
    const vroom = Object.values(JSON.parse(fs.readFileSync(B + '/voice-data/rooms.json', 'utf8')).rooms).find((x) => x.name === 'Vault');
    check('dashboard: encrypted room created, the password never sent', !!vroom && vroom.e2ee === true && !!vroom.verifier
      && sent.length > 0 && sent.every((b) => !b.includes('vault') || !b.includes('secret')) && sent.some((b) => b.includes('auth=')), JSON.stringify(sent.map((b) => b.slice(0, 120))));
    await gus.page.click('#leaveBtn');
    await gus.page.waitForSelector('#join:not([hidden])');
    await gus.page.goto(SITE + '#vault');
    await gus.page.waitForFunction(() => (document.querySelector('#roomList [aria-selected="true"] .rname') || {}).textContent === 'Vault');
    check('Vault listed as Encrypted', JSON.stringify((await rowInfo(gus.page, 'Vault')).badges) === '["Encrypted"]');
    await gus.page.fill('#password', 'vault pw secret');
    await gus.page.click('#joinBtn');
    await connected(gus.page);
    check('Gus in the encrypted owner room, encryption line shown', await gus.page.$eval('#e2eeNote', (e) => !e.hidden));
    await boss.page.goto(SITE);
    await boss.page.waitForFunction(() => [...document.querySelectorAll('#roomList .rname')].some((n) => n.textContent === 'Vault'));
    await pick(boss.page, 'Vault');
    await boss.page.fill('#roomPw', 'vault pw secret');
    await boss.page.click('#joinBtn');
    await connected(boss.page);
    await boss.page.waitForSelector('#people.owner li[data-name="Gus"] .oact.kick', { timeout: 10000 }).catch(() => {});
    check('the owner, with the password, is in and can mute/remove there', await boss.page.$eval('#e2eeNote', (e) => !e.hidden)
      && await boss.page.$eval('#people li[data-name="Gus"] .oact.kick', (b) => getComputedStyle(b).display !== 'none'));
    await boss.page.waitForTimeout(4000);
    const sBoss = await spectrum(boss.page, 'page');
    check('the owner hears Gus (440 Hz) through the encryption', hears(sBoss, 'Gus', 440), JSON.stringify(sBoss));
  } catch (e) {
    fails++;
    console.log('ERROR', e.message.split('\n')[0]);
    for (const [n, p] of [['gus', gus], ['anna', anna], ['cara', cara], ['boss', boss]]) await p.page.screenshot({ path: `${SHOTS}/err-${n}.png` }).catch(() => {});
  } finally {
    for (const p of [gus, anna, cara, rogue, boss]) await p.browser.close();
  }
  console.log(fails ? `${fails} FAILED` : 'ALL PASS');
})();
