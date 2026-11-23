// Why does the page scroll when everything is in view? Measure the document against the window.
const { chromium } = require('playwright');
const SITE = 'http://localhost:8790/';
(async () => {
  const b = await chromium.launch();
  for (const vp of [{ width: 454, height: 840 }, { width: 454, height: 900 }, { width: 454, height: 960 }]) {
    const p = await (await b.newContext({ viewport: vp })).newPage();
    await p.goto(SITE);
    await p.click('#acctBtn'); await p.fill('#loginName', 'Anna'); await p.fill('#loginPw', 'annapw'); await p.click('#loginForm button[type=submit]');
    await p.waitForSelector('#keyFields:not([hidden])');
    await p.waitForTimeout(600);
    const m = await p.evaluate(() => {
      const d = document.scrollingElement;
      const out = { window: innerHeight, document: d.scrollHeight, body: document.body.getBoundingClientRect().height, shell: document.querySelector('main.shell').getBoundingClientRect().height };
      // the lowest visible elements and anything reaching below the shell
      const low = [];
      for (const el of document.querySelectorAll('body *')) {
        const r = el.getBoundingClientRect();
        const cs = getComputedStyle(el);
        if (cs.display === 'none' || r.height === 0) continue;
        if (r.bottom + scrollY > d.scrollHeight - 80) low.push(`${el.tagName.toLowerCase()}${el.id ? '#' + el.id : ''}${el.className && typeof el.className === 'string' ? '.' + el.className.split(' ')[0] : ''} bottom=${Math.round(r.bottom + scrollY)}`);
      }
      out.lowest = low.slice(-6);
      out.lastVisibleBottom = Math.round(document.querySelector('.seclink').getBoundingClientRect().bottom + scrollY);
      return out;
    });
    console.log(JSON.stringify(vp), JSON.stringify(m));
  }
  await b.close();
})().catch((e) => { console.log('ERR', e.message.split('\n')[0]); process.exit(1); });
