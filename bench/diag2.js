const { chromium } = require('playwright');
const crypto = require('crypto'); const fs = require('fs');
const B = __dirname; const lid = process.argv[2];
const lkUrl = /ws_url' => '([^']+)'/.exec(fs.readFileSync(B + '/voice-data/config.php', 'utf8'))[1];
const b64u = (b) => Buffer.from(b).toString('base64url');
const now = Math.floor(Date.now() / 1000);
const h = b64u(JSON.stringify({ alg: 'HS256', typ: 'JWT' }));
const p = b64u(JSON.stringify({ iss: 'devkey', sub: 'Gus~diag01', name: 'Gus', nbf: now - 5, exp: now + 600, attributes: { device: 'devgusdiag01' }, video: { room: 'room-' + lid, roomJoin: true, canSubscribe: true, canPublish: false } }));
const tok = `${h}.${p}.${b64u(crypto.createHmac('sha256', 'secret').update(`${h}.${p}`).digest())}`;
(async () => {
  const br = await chromium.launch(); const pg = await (await br.newContext({ bypassCSP: true })).newPage();
  await pg.goto('http://localhost:8790/rogue.html');
  await pg.evaluate(([u, t]) => window.go(u, t), [lkUrl, tok]);
  await pg.waitForTimeout(1500);
  const r = await fetch('http://localhost:8790/join.php', { method: 'POST', headers: { 'Content-Type': 'application/json', Origin: 'http://localhost:8790' }, body: JSON.stringify({ name: 'GUS', password: 'mainpass', device: 'devcaradiag1' }) });
  console.log('join as GUS in main while Gus is in Lounge ->', r.status, await r.text());
  await br.close();
})();
