// The page's ground (body background in site/style.css: a noise tile blended softly over three glows and a
// gradient), as Chromium paints it, for the native app to be compared with and to take its grain from.
// No site and no room needed: only the page's style rule.
//   OUT=dir node ground.js          writes web-<dark|light>-<1|2>x.png: the bare ground at 470 x 880
//   node ground.js --tile           rewrites ../assets/grain-1x.png and grain-2x.png: the noise tile itself
//                                   (grey and alpha, 160 and 320 pixels), as the browser paints the page's SVG.
//                                   The app blends it as the page does (soft-light), see src/app/ground.rs.
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');
const css = fs.readFileSync(path.join(__dirname, '../../site/style.css'), 'utf8');
const tile = css.match(/url\("(data:image\/svg\+xml,[^"]+)"\)/)[1];
const OUT = process.env.OUT || path.join(__dirname, 'out/ground');
(async () => {
  const b = await chromium.launch({ headless: true });
  if (process.argv.includes('--tile')) {
    const p = await (await b.newContext()).newPage();
    for (const scale of [1, 2]) {
      const png = await p.evaluate(async ({ tile, n }) => {
        const img = new Image(); img.src = tile; await img.decode();
        const c = document.createElement('canvas'); c.width = n; c.height = n;
        c.getContext('2d').drawImage(img, 0, 0, n, n);
        return c.toDataURL('image/png').split(',')[1];
      }, { tile, n: 160 * scale });
      const file = path.join(__dirname, `../assets/grain-${scale}x.png`);
      fs.writeFileSync(file, Buffer.from(png, 'base64'));
      console.log(file);
    }
  } else {
    fs.mkdirSync(OUT, { recursive: true });
    for (const scale of [1, 2]) {
      for (const look of ['dark', 'light']) {
        const ctx = await b.newContext({ viewport: { width: 470, height: 880 }, deviceScaleFactor: scale, colorScheme: look });
        const p = await ctx.newPage();
        await p.setContent(`<!doctype html><html><head><style>${css}</style></head><body></body></html>`);
        await p.waitForTimeout(300);
        await p.screenshot({ path: `${OUT}/web-${look}-${scale}x.png` });
        await ctx.close();
      }
    }
    console.log(`the page's bare ground: ${OUT}/web-{dark,light}-{1,2}x.png`);
  }
  await b.close();
})().catch((e) => { console.log('ERR', e.message.split('\n')[0]); process.exit(1); });
