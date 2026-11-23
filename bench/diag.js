// Bench-only diagnosis: audio quality in a private (E2EE) room vs an owner room, same two people.
// The bench copy of app.js is patched to expose its Room as window.__vr (never in the real file).
const { chromium } = require('playwright');
const fs = require('fs');
const spectrum = require('./spectrum.js');
const B = __dirname, SITE = 'http://localhost:8790/';
const PW = 'diag private pw';
async function person(tone) {
  const browser = await chromium.launch({ args: ['--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream', '--autoplay-policy=no-user-gesture-required', `--use-file-for-fake-audio-capture=${B}/tone_${tone}.wav`] });
  const page = await (await browser.newContext({ bypassCSP: true, permissions: ['microphone'] })).newPage();
  return { browser, page };
}
const connected = (p) => p.waitForFunction(() => document.getElementById('status').textContent === 'Connected' && !document.getElementById('room').hidden, null, { timeout: 20000 });
const pick = async (page, label) => {
  const v = await page.$eval('#roomSel', (s, l) => [...s.options].find((o) => o.textContent.startsWith(l)).value, label);
  await page.selectOption('#roomSel', v);
};
const stats = (page) => page.evaluate(async () => {
  const r = window.__vr; const out = [];
  for (const p of r.remoteParticipants.values()) {
    const pub = [...p.audioTrackPublications.values()][0];
    const rep = pub && pub.track ? await pub.track.getRTCStatsReport() : null;
    if (!rep) continue;
    rep.forEach((s) => { if (s.type === 'inbound-rtp') out.push({ who: p.name, pkts: s.packetsReceived, lost: s.packetsLost, conceal: +(s.concealedSamples / Math.max(1, s.totalSamplesReceived)).toFixed(3), events: s.concealmentEvents, codec: s.codecId ? 'y' : 'n' }); });
  }
  return { out, msg: document.getElementById('roomMsg').textContent, e2ee: r.isE2EEEnabled };
});
(async () => {
  const anna = await person(1000), cara = await person(1700);
  try {
    // Anna logs in, makes her private room
    await anna.page.goto(SITE);
    await anna.page.click('#acctBtn'); await anna.page.fill('#loginName', 'Anna'); await anna.page.fill('#loginPw', 'annapw');
    await anna.page.click('#loginForm button[type=submit]'); await anna.page.waitForSelector('#keyFields:not([hidden])');
    await anna.page.click('#acctBtn'); await anna.page.click('#privBtn'); await anna.page.waitForSelector('#private:not([hidden])');
    await anna.page.waitForFunction(() => document.getElementById('privMsg').textContent === '');
    await anna.page.fill('#privPw', PW); await anna.page.fill('#privPw2', PW); await anna.page.click('#privSave');
    await anna.page.waitForSelector('#privHave:not([hidden])');
    const link = await anna.page.$eval('#privLink', (e) => e.value);
    await anna.page.click('#privCancel');
    for (const room of ['Lounge', "Anna's room"]) {
      await pick(anna.page, room);
      if (room !== 'Lounge') await anna.page.fill('#roomPw', PW);
      await anna.page.click('#joinBtn'); await connected(anna.page);
      await cara.page.goto(room === 'Lounge' ? SITE : link);
      if (room === 'Lounge') { await cara.page.waitForSelector('#roomRow:not([hidden])'); await pick(cara.page, 'Lounge'); await cara.page.fill('#password', 'mainpass'); }
      else { await cara.page.waitForFunction(() => document.getElementById('roomSel').value.startsWith('x')); await cara.page.fill('#password', PW); }
      await cara.page.fill('#name', 'Cara'); await cara.page.click('#joinBtn'); await connected(cara.page);
      for (let t = 0; t < 4; t++) {
        await anna.page.waitForTimeout(t === 0 ? 3000 : 4000);
        const [sa, sc, xa, xc] = await Promise.all([spectrum(anna.page, 'page'), spectrum(cara.page, 'page'), stats(anna.page), stats(cara.page)]);
        console.log(`${room} t${t}: Anna hears ${JSON.stringify(sa.Cara)} ${JSON.stringify(xa.out)} msg="${xa.msg}" e2ee=${xa.e2ee} | Cara hears ${JSON.stringify(sc.Anna)} ${JSON.stringify(xc.out)} msg="${xc.msg}"`);
      }
      await cara.page.click('#leaveBtn'); await anna.page.click('#leaveBtn');
      await anna.page.waitForSelector('#join:not([hidden])'); await cara.page.waitForSelector('#join:not([hidden])');
    }
  } catch (e) { console.log('ERROR', e.message.split('\n')[0]); }
  finally { await anna.browser.close(); await cara.browser.close(); }
})();
