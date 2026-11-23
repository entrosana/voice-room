// The page on a tall window: does the background still fill it, and is the document no taller than the window?
const { chromium } = require('playwright');
(async () => {
  const b = await chromium.launch();
  for (const vp of [{ width: 454, height: 840 }, { width: 454, height: 1300 }]) {
    const p = await (await b.newContext({ viewport: vp })).newPage();
    await p.goto('http://localhost:8790/');
    await p.waitForTimeout(500);
    const m = await p.evaluate(() => ({ window: innerHeight, document: document.scrollingElement.scrollHeight, scrolls: document.scrollingElement.scrollHeight > innerHeight }));
    await p.screenshot({ path: `${process.env.OUT}-${vp.height}.png` });
    console.log(process.env.OUT.split('/').pop(), JSON.stringify(vp), JSON.stringify(m));
  }
  await b.close();
})();
