// The loudspeaker list and the keys (2026-11-24) on the bench, never the live room. Two browsers in the main
// room: Tom talks, Lena is the one looked at.
//   keys: M mutes and unmutes; muted, the space bar talks while it is held, and a short tap ends muted;
//         not with Ctrl held; right after a click on Mute both keys work, walked to with Tab the space bar
//         presses the button; a window that loses the keyboard ends a hold
//   loudspeaker: the list shows the browser's loudspeakers; the one picked carries every voice (each audio
//         element's sinkId) and is remembered for the next join; "Default" is the system's own again
// TALK, SILENT: recordings for the two fake microphones (48 kHz mono wav), or NB: the folder with
// speechnoise.wav and silence.wav as the other tests here take it.
//   NODE_PATH=~/browser-harness/node_modules TALK=speech.wav SILENT=silence.wav node bench/keysout.js
const { chromium } = require('playwright');
const SITE = 'http://localhost:8790/', NB = process.env.NB;
const TALK = process.env.TALK || `${NB}/speechnoise.wav`, SILENT = process.env.SILENT || `${NB}/silence.wav`;
let fails = 0;
const check = (l, c, x = '') => { if (!c) fails++; console.log(`${c ? 'PASS' : 'FAIL'} ${l}${x ? '  ' + x : ''}`); };
const RUN = Array.from({ length: 3 }, () => 'abcdefghjkmnpqrstuvwxyz'[Math.floor(Math.random() * 23)]).join('');
const inRoom = (p) => p.waitForFunction(() => !document.getElementById('room').hidden && document.getElementById('status').textContent === 'Connected', null, { timeout: 20000 });
async function person(file, name) {
  const b = await chromium.launch({ args: ['--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream', '--autoplay-policy=no-user-gesture-required', `--use-file-for-fake-audio-capture=${file}`] });
  const p = await (await b.newContext({ permissions: ['microphone'], viewport: { width: 454, height: 900 } })).newPage();
  const errs = []; p.on('pageerror', (e) => errs.push(e.message));
  await p.goto(SITE);
  await p.waitForSelector('#roomRow:not([hidden])');
  await p.fill('#name', name + RUN); await p.fill('#password', 'mainpass'); await p.click('#joinBtn');
  await inRoom(p);
  return { b, p, errs };
}
const muted = (p) => p.$eval('#muteBtn', (e) => e.getAttribute('aria-pressed') === 'true');
const settle = (p, want) => p.waitForFunction((w) => (document.getElementById('muteBtn').getAttribute('aria-pressed') === 'true') === w, want, { timeout: 4000 }).then(() => true, () => false);
const outs = (p) => p.evaluate(() => {
  const sel = document.getElementById('outSel');
  return { shown: !document.getElementById('outRow').hidden && document.getElementById('opts').open && document.getElementById('outRow').offsetHeight > 0,
    names: Array.from(sel.options, (o) => o.textContent), ids: Array.from(sel.options, (o) => o.value), picked: sel.value,
    sinks: Array.from(document.querySelectorAll('#audio audio'), (a) => a.sinkId), stored: localStorage.getItem('voice.out'),
    msg: document.getElementById('roomMsg').textContent };
});
(async () => {
  const tom = await person(TALK, 'Tom'), me = await person(SILENT, 'Lena');
  const p = me.p;
  try {
    // ---- keys
    await p.click('h1');   // the keyboard is with the page, not with a button
    check('in the room the microphone comes on', await settle(p, false));
    await p.keyboard.press('m');
    check('M mutes', await settle(p, true));
    await p.keyboard.press('m');
    check('M again unmutes', await settle(p, false));
    await p.keyboard.press('Control+m'); await p.waitForTimeout(400);
    check('Ctrl+M is not ours: still on', !(await muted(p)));
    await p.keyboard.down('Space'); await p.waitForTimeout(400); await p.keyboard.up('Space'); await p.waitForTimeout(300);
    check('the space bar while the microphone is on changes nothing', !(await muted(p)));
    await p.keyboard.press('M'); await settle(p, true);
    await p.keyboard.down('Space');
    check('muted, holding the space bar talks', await settle(p, false));
    for (let i = 0; i < 5; i++) await p.keyboard.down('Space');   // the key repeats while held
    await p.waitForTimeout(300);
    check('and stays on while it is held', !(await muted(p)));
    await p.keyboard.up('Space');
    check('letting go mutes again', await settle(p, true));
    await p.keyboard.down('Space'); await p.keyboard.up('Space');   // a short tap: the release comes before the microphone is open
    await p.waitForTimeout(1200);
    check('a short tap ends muted', await muted(p));
    await p.keyboard.down('Space'); await settle(p, false);
    await p.evaluate(() => window.dispatchEvent(new Event('blur')));
    check('the window loses the keyboard while the bar is held: muted', await settle(p, true));
    await p.keyboard.up('Space'); await p.waitForTimeout(300);
    check('the late release changes nothing', await muted(p));
    // right after a click on Mute with the mouse, the button "has the keyboard": both keys must simply work
    await p.click('h1'); await p.keyboard.press('m'); await settle(p, false);
    await p.click('#muteBtn');
    check('Mute clicked with the mouse: muted', await settle(p, true));
    await p.keyboard.press('m');
    check('M right after that click unmutes', await settle(p, false));
    await p.click('#muteBtn'); await settle(p, true);
    await p.keyboard.down('Space');
    check('the space bar right after that click talks while held', await settle(p, false));
    await p.keyboard.up('Space');
    check('and its release mutes, without pressing the button as well', await settle(p, true) && await p.waitForTimeout(600).then(() => muted(p)));
    // walked to with Tab, a button keeps the space bar: it presses the button, once
    await p.click('h1');
    for (let i = 0; i < 30 && (await p.evaluate(() => document.activeElement.id)) !== 'muteBtn'; i++) await p.keyboard.press('Tab');
    check('Tab reaches the Mute button', (await p.evaluate(() => document.activeElement.id)) === 'muteBtn');
    await p.keyboard.press('Space');
    check('walked to with Tab, the space bar presses the Mute button, once: on', await settle(p, false) && await p.waitForTimeout(500).then(() => muted(p)).then((m) => !m));
    await p.keyboard.press('m');
    check('M works there too: muted', await settle(p, true));
    await p.keyboard.press('Tab');
    check('Tab goes on to Leave', (await p.evaluate(() => document.activeElement.id)) === 'leaveBtn');
    await p.keyboard.press('m');
    check('M on the Leave button mutes or unmutes and does not leave', await settle(p, false) && !(await p.$eval('#room', (e) => e.hidden)));
    // a button pressed with Enter is being worked with the keyboard: the space bar is its own again
    await p.click('#muteBtn'); const afterClick = await muted(p);
    await p.keyboard.press('Enter'); await settle(p, !afterClick);
    await p.keyboard.press('Space');
    check('clicked, then pressed with Enter: the space bar presses the button too', await settle(p, afterClick));
    // a tick box in the room (the list of who to call has them): pressed like a button, not typed in
    await p.evaluate(() => {
      const box = document.createElement('input'); box.type = 'checkbox'; box.id = 'benchTick';
      document.getElementById('leaveBtn').after(box);
    });
    await p.click('h1'); if (!(await muted(p))) { await p.keyboard.press('m'); await settle(p, true); }
    await p.click('#benchTick');
    check('a tick box ticked with the mouse', await p.$eval('#benchTick', (e) => e.checked));
    await p.keyboard.down('Space');
    check('the space bar right after that talks while held', await settle(p, false));
    await p.keyboard.up('Space');
    check('and does not untick the box', await settle(p, true) && await p.$eval('#benchTick', (e) => e.checked));
    await p.click('#benchTick'); await p.keyboard.press('m');
    check('M right after a click on the box unmutes', await settle(p, false));
    await p.keyboard.press('m'); await settle(p, true);
    await p.click('h1');
    for (let i = 0; i < 40 && (await p.evaluate(() => document.activeElement.id)) !== 'benchTick'; i++) await p.keyboard.press('Tab');
    const ticked = await p.$eval('#benchTick', (e) => e.checked);
    await p.keyboard.press('Space'); await p.waitForTimeout(300);
    check('walked to with Tab, the space bar ticks the box and does not talk', (await p.$eval('#benchTick', (e) => e.checked)) === !ticked && await muted(p));
    await p.evaluate(() => document.getElementById('benchTick').remove());
    const scrolled = await p.evaluate(() => window.scrollY);
    await p.click('h1'); await p.keyboard.press('m'); await settle(p, true);
    await p.keyboard.down('Space'); await p.waitForTimeout(300); await p.keyboard.up('Space'); await settle(p, true);
    check('a held space bar does not scroll the page', (await p.evaluate(() => window.scrollY)) === scrolled);
    check('the Mute button says its keys', /M mutes and unmutes/.test(await p.$eval('#muteBtn', (e) => e.title)) && (await p.$eval('#muteBtn', (e) => e.getAttribute('aria-keyshortcuts'))) === 'M');

    // ---- loudspeaker
    await p.click('#opts > summary'); await p.waitForTimeout(700);
    let o = await outs(p);
    check('Options: the loudspeaker list is there, under the microphone, with the browser\'s loudspeakers', o.shown && o.names.length === 3 && o.picked === 'default'
      && await p.evaluate(() => !!(document.getElementById('micRow').compareDocumentPosition(document.getElementById('outRow')) & Node.DOCUMENT_POSITION_FOLLOWING)), JSON.stringify(o.names));
    // (visitors of a run just before may still be listed for some seconds: every voice counts, however many)
    check('Tom is heard on the system\'s loudspeaker', o.sinks.length >= 1 && o.sinks.every((s) => s === '' || s === 'default'), JSON.stringify(o.sinks));
    const second = o.ids[2];
    await p.selectOption('#outSel', second); await p.waitForTimeout(700);
    o = await outs(p);
    check('picked: Tom\'s voice goes to that loudspeaker, and it is remembered', o.picked === second && o.sinks.length >= 1 && o.sinks.every((s) => s === second) && o.stored === second && o.msg === '', JSON.stringify(o));
    // picked with the mouse, the list gives the keyboard back: M mutes instead of jumping to an entry
    await p.dispatchEvent('#outSel', 'pointerdown'); await p.focus('#outSel');
    await p.selectOption('#outSel', second); await p.waitForTimeout(300);
    check('a list picked from with the mouse lets go of the keyboard', (await p.evaluate(() => document.activeElement.id)) !== 'outSel');
    const wasMuted = await muted(p);
    await p.keyboard.press('m');
    check('so M mutes or unmutes right after', await settle(p, !wasMuted) && (await outs(p)).picked === second);
    await p.keyboard.press('m'); await settle(p, wasMuted);
    // worked with the keyboard, the list keeps it, and its keys stay its own
    await p.focus('#outSel'); await p.keyboard.press('ArrowUp'); await p.waitForTimeout(300);
    check('a list worked with the arrow keys keeps the keyboard', (await p.evaluate(() => document.activeElement.id)) === 'outSel', (await outs(p)).picked);
    await p.keyboard.press('m'); await p.waitForTimeout(400);
    check('and M there is the list\'s key, not ours', (await muted(p)) === wasMuted);
    await p.click('h1'); await p.selectOption('#outSel', second); await p.waitForTimeout(500);
    // louder than 50 %: the voice goes through the page's own sound engine, which must play there too
    await p.$eval('#volRange', (e) => { e.value = '80'; e.dispatchEvent(new Event('input', { bubbles: true })); e.dispatchEvent(new Event('change', { bubbles: true })); });
    await p.waitForTimeout(300);
    const boosted = await p.evaluate(() => Array.from(document.querySelectorAll('#audio audio'), (a) => a.muted));
    check('at 80 % the voice plays through the page\'s sound engine (its element is silent), as before', boosted.length >= 1 && boosted.every((m) => m === true), JSON.stringify(boosted));
    await p.$eval('#volRange', (e) => { e.value = '50'; e.dispatchEvent(new Event('input', { bubbles: true })); e.dispatchEvent(new Event('change', { bubbles: true })); });
    // a second voice joins later: it starts on the chosen loudspeaker
    const voices = o.sinks.length;
    const ann = await person(TALK, 'Ann'); await p.waitForTimeout(1500);
    o = await outs(p);
    check('someone who joins later is heard there too', o.sinks.length === voices + 1 && o.sinks.every((s) => s === second), JSON.stringify(o.sinks));
    await ann.b.close();
    // leave and come back
    await p.click('#leaveBtn'); await p.waitForSelector('#join:not([hidden])');
    await p.fill('#password', 'mainpass'); await p.click('#joinBtn'); await inRoom(p); await p.waitForTimeout(1500);
    o = await outs(p);
    check('after leaving and joining again it is the same loudspeaker', o.picked === second && o.sinks.length >= 1 && o.sinks.every((s) => s === second), JSON.stringify(o));
    await p.selectOption('#outSel', 'default'); await p.waitForTimeout(700);
    o = await outs(p);
    check('"Default" is the system\'s own again, and nothing is remembered', o.picked === 'default' && o.sinks.every((s) => s === '' || s === 'default') && !o.stored, JSON.stringify(o));
    // a loudspeaker that is remembered but gone: the join does not stumble
    await p.evaluate(() => localStorage.setItem('voice.out', 'no-such-device'));
    await p.click('#leaveBtn'); await p.waitForSelector('#join:not([hidden])');
    await p.fill('#password', 'mainpass'); await p.click('#joinBtn'); await inRoom(p); await p.waitForTimeout(1200);
    o = await outs(p);
    check('a remembered loudspeaker that is not there: the system\'s own, no message', o.picked === 'default' && o.msg === '' && o.sinks.every((s) => s === '' || s === 'default'), JSON.stringify([o.picked, o.msg, o.sinks, o.stored]));
    check('no page errors', me.errs.length === 0 && tom.errs.length === 0, [...me.errs, ...tom.errs].join(' | '));
  } catch (e) { fails++; console.log('ERROR', e.message.split('\n')[0]); }
  await tom.b.close(); await me.b.close();
  console.log(fails ? `${fails} FAILED` : 'ALL PASS');
  process.exit(fails ? 1 : 0);
})();
