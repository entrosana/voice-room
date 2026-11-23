// The drop-down with 7 rooms: 4 in view, the rest by scrolling (desktop and phone), plus the bottom after scrolling.
const { chromium } = require('playwright');
const SITE = 'http://localhost:8790/', OUT = process.env.OUT;
(async () => {
  const b = await chromium.launch();
  for (const [tag, vp] of [['desktop', { width: 1280, height: 900 }], ['phone', { width: 390, height: 844 }]]) {
    const p = await (await b.newContext({ viewport: vp, deviceScaleFactor: 2 })).newPage();
    await p.goto(SITE);
    await p.waitForSelector('#roomRow:not([hidden])');
    await p.click('#roomBtn');
    await p.waitForTimeout(300);
    const m = await p.evaluate(() => {
      const pop = document.getElementById('roomList');
      const r = pop.getBoundingClientRect();
      const fully = [...pop.children].filter((o) => { const q = o.getBoundingClientRect(); return q.top >= r.top - 1 && q.bottom <= r.bottom + 1; }).length;
      return { rooms: pop.children.length, fullyVisible: fully, scrolls: pop.scrollHeight > pop.clientHeight, fade: pop.classList.contains('more') };
    });
    console.log(tag, JSON.stringify(m));
    const card = await p.locator('#join').boundingBox();
    await p.screenshot({ path: `${OUT}/${tag}-7rooms-open.png`, clip: { x: card.x, y: card.y, width: card.width, height: Math.min(card.height + 330, vp.height - card.y) } });
    await p.evaluate(() => { const pop = document.getElementById('roomList'); pop.scrollTop = pop.scrollHeight; });
    await p.waitForTimeout(200);
    console.log(tag, 'fade at the bottom after scrolling down:', await p.evaluate(() => document.getElementById('roomList').classList.contains('more')));
    await p.screenshot({ path: `${OUT}/${tag}-7rooms-scrolled.png`, clip: { x: card.x, y: card.y, width: card.width, height: Math.min(card.height + 330, vp.height - card.y) } });
  }
  await b.close();
})().catch((e) => { console.log('ERR', e.message.split('\n')[0]); process.exit(1); });
