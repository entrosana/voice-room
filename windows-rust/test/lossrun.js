// What a lossy connection does to the sound, on the bench (never the live rooms). Two people with the page in
// Chromium, Anna talking (a recording) and Ben listening, once in a plain room and once in an end-to-end
// encrypted one. While they are in, this machine's firewall drops LOSS % of the packets the media server sends
// (nft: needs root; the rule lives in a table of its own and is taken out again). Ben's WebRTC statistics for
// Anna's voice say what came of it: how many packets were lost, how much of the sound had to be made up
// ("concealed"), and how many of the packets that arrived carried Opus's own second copy of the packet
// before (its in-band FEC; 0 means the talker's encoder was never told to add it).
//
//   MODE=udp (default)  sound over UDP, as on LiveKit Cloud: lost packets are lost
//   MODE=tcp            UDP to the media server is blocked first, so sound runs over TCP as on the Metanet
//                       server: nothing is lost, the firewall's drops become waits (the playing falls behind)
//
//   RB=test/bench TALK=speech.wav [LOSS=10] [SECONDS=30] [MODE=udp] [ROOMS="Lounge Crypt"] node lossrun.js
// TALKER=path/to/voiceroom-cli puts the native client in Anna's place, with the same recording as its
// microphone. In an encrypted room it tells its Opus encoder to expect loss (engine.rs `loss_floor`);
// VOICEROOM_LOSS_FLOOR=n in the environment sets another percent, 0 leaves the encoder to itself.
// Prints one line per room; LOSSRUN_JSON=file also writes the numbers.
const { chromium } = require('playwright');
const { execFileSync, spawn } = require('child_process');
const fs = require('fs');
const RB = process.env.RB, SITE = 'http://localhost:8790/', PW = 'crypt pw 9';
const LOSS = Number(process.env.LOSS === undefined ? 10 : process.env.LOSS), SECONDS = Number(process.env.SECONDS || 30);
const MODE = process.env.MODE || 'udp', ROOMS = (process.env.ROOMS || 'Lounge Crypt').split(' ');
const UDP = 7882, TCP = 7881;   // the bench's media server (livekit-server --dev)
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const nft = (cmd) => execFileSync('nft', [cmd], { stdio: ['ignore', 'pipe', 'pipe'] }).toString();   // one argument: no shell reads the rule's "<"
const clear = () => { try { nft('delete table inet vrloss'); } catch (_) { /* none */ } };
function firewall() {
  clear();
  nft('add table inet vrloss');
  nft('add chain inet vrloss out { type filter hook output priority 0; }');
  if (MODE === 'tcp') nft(`add rule inet vrloss out udp dport ${UDP} drop`), nft(`add rule inet vrloss out udp sport ${UDP} drop`);
}
const lose = () => { if (LOSS > 0) nft(`add rule inet vrloss out ${MODE === 'tcp' ? `tcp sport ${TCP}` : `udp sport ${UDP}`} numgen random mod 1000 < ${Math.round(LOSS * 10)} drop`); };

const spy = () => {   // every peer connection the page makes, for its statistics
  window.__pcs = [];
  const PC = window.RTCPeerConnection;
  const W = function (...a) { const pc = new PC(...a); window.__pcs.push(pc); return pc; };
  W.prototype = PC.prototype;
  W.generateCertificate = PC.generateCertificate;
  window.RTCPeerConnection = W;
};
const stats = (p) => p.evaluate(async () => {
  const out = { in: {}, outb: {}, codecs: [], transport: [], reported: [] };
  for (const pc of window.__pcs) {
    const all = [...(await pc.getStats()).values()];
    const by = (t) => all.filter((s) => s.type === t);
    for (const s of by('inbound-rtp').filter((x) => x.kind === 'audio')) {
      for (const k of ['packetsReceived', 'packetsLost', 'concealedSamples', 'silentConcealedSamples', 'totalSamplesReceived', 'fecPacketsReceived', 'fecPacketsDiscarded', 'concealmentEvents', 'jitterBufferDelay', 'jitterBufferEmittedCount', 'insertedSamplesForDeceleration', 'removedSamplesForAcceleration']) {
        out.in[k] = (out.in[k] || 0) + (s[k] || 0);
      }
      const c = all.find((x) => x.id === s.codecId); if (c) out.codecs.push('in ' + c.mimeType);
    }
    for (const s of by('outbound-rtp').filter((x) => x.kind === 'audio')) {
      out.outb.packetsSent = (out.outb.packetsSent || 0) + (s.packetsSent || 0);
      out.outb.bytesSent = (out.outb.bytesSent || 0) + (s.bytesSent || 0);
      const c = all.find((x) => x.id === s.codecId); if (c) out.codecs.push('out ' + c.mimeType + (c.sdpFmtpLine ? ' ' + c.sdpFmtpLine : ''));
    }
    for (const s of by('remote-inbound-rtp').filter((x) => x.kind === 'audio')) out.reported.push(s.fractionLost);
    // what really goes out: the first codec of the sender (the statistics name Opus also when it is wrapped in RED)
    for (const s of pc.getSenders().filter((x) => x.track && x.track.kind === 'audio')) {
      const c = (s.getParameters().codecs || [])[0]; if (c) out.codecs.push('sends ' + c.mimeType + (c.sdpFmtpLine ? ' ' + c.sdpFmtpLine : ''));
    }
    for (const s of by('candidate-pair').filter((x) => x.nominated && x.state === 'succeeded')) {
      const l = all.find((x) => x.id === s.localCandidateId); if (l) out.transport.push(l.protocol);
    }
  }
  return out;
});

async function person(wav) {
  const b = await chromium.launch({ args: ['--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream', '--autoplay-policy=no-user-gesture-required', `--use-file-for-fake-audio-capture=${wav}`] });
  const ctx = await b.newContext({ permissions: ['microphone'], viewport: { width: 454, height: 900 } });
  await ctx.addInitScript(spy);
  const p = await ctx.newPage();
  const errs = []; p.on('pageerror', (e) => errs.push(e.message));
  return { b, p, errs };
}
const connected = (p) => p.waitForFunction(() => !document.getElementById('room').hidden && document.getElementById('status').textContent === 'Connected', null, { timeout: 30000 });
async function login(p, user, pw) {
  await p.goto(SITE);
  await p.click('#acctBtn'); await p.fill('#loginName', user); await p.fill('#loginPw', pw);
  await p.click('#loginForm button[type=submit]');
  await p.waitForSelector('#keyFields:not([hidden])');
}
async function enter(p, room) {
  await p.goto(SITE + '#' + room.toLowerCase());
  await p.waitForFunction((n) => (document.querySelector('#roomList [aria-selected="true"] .rname') || {}).textContent === n, room, { timeout: 15000 });
  if (room === 'Crypt') await p.fill('#roomPw', PW);
  await p.click('#joinBtn'); await connected(p);
}
function native(room) {   // the native console client as the talker: a tone for as long as the run takes
  const args = ['join', '--site', SITE, '--name', 'Nat', '--password', room === 'Crypt' ? PW : 'mainpass', '--room', room.toLowerCase(),
    '--mic', 'file:' + process.env.TALK, '--seconds', String(SECONDS + 25), '--json'];
  if (process.env.BITRATE) args.push('--bitrate', process.env.BITRATE);
  const c = spawn(process.env.TALKER, args, { stdio: ['ignore', 'pipe', 'pipe'] });
  let err = '', out = ''; c.stderr.on('data', (d) => { err += d; }); c.stdout.on('data', (d) => { out += d; });
  // stopped, it prints its summary: what its encoder was told to expect lost
  const done = new Promise((res) => c.on('close', () => { try { res(JSON.parse(out.slice(out.indexOf('{')))); } catch (_) { res({}); } }));
  return { stop: () => { c.kill('SIGINT'); return done; }, err: () => err };
}

(async () => {
  const silent = `${RB}/../out/loss-silence.wav`;
  if (!fs.existsSync(silent)) {
    fs.mkdirSync(`${RB}/../out`, { recursive: true });
    const n = 48000 * 10, h = Buffer.alloc(44);
    h.write('RIFF', 0); h.writeUInt32LE(36 + n * 2, 4); h.write('WAVEfmt ', 8); h.writeUInt32LE(16, 16); h.writeUInt16LE(1, 20); h.writeUInt16LE(1, 22);
    h.writeUInt32LE(48000, 24); h.writeUInt32LE(96000, 28); h.writeUInt16LE(2, 32); h.writeUInt16LE(16, 34); h.write('data', 36); h.writeUInt32LE(n * 2, 40);
    fs.writeFileSync(silent, Buffer.concat([h, Buffer.alloc(n * 2)]));
  }
  const results = [];
  let boss = null;
  try {
    if (ROOMS.includes('Crypt')) {   // the owner makes the encrypted room, as on the live site
      boss = await person(silent);
      await login(boss.p, 'Boss', 'ownerpass');
      await boss.p.goto(SITE + 'owner');
      if (!(await boss.p.evaluate(() => /\bCrypt/.test(document.body.innerText)))) {   // a run before may have left it
        await boss.p.fill('#rname', 'Crypt'); await boss.p.fill('#rpass', PW);
        await boss.p.check('form.padd.pwform input[name="e2ee"]');
        await boss.p.click('form.padd.pwform button[type="submit"]'); await boss.p.waitForLoadState();
        await boss.p.waitForSelector('text=end-to-end encrypted: its password never reached', { timeout: 20000 });   // the key is made in the browser
      }
      await boss.b.close(); boss = null;
    }
    for (const room of ROOMS) {
      firewall();
      const ben = await person(silent);
      let anna = null, tool = null;
      await login(ben.p, 'Ben', 'benpw'); await enter(ben.p, room);
      if (process.env.TALKER) tool = native(room);
      else { anna = await person(process.env.TALK); await login(anna.p, 'Anna', 'annapw'); await enter(anna.p, room); }
      await sleep(6000);
      lose();
      await sleep(4000);   // the gain control, the encoder and the listener settle on the new line
      const a = await stats(ben.p);
      // what the talker hears about loss from the media server, twice a second (a single look can fall on a quiet report)
      const told = [];
      for (let t = 0; t < SECONDS * 2; t++) {
        await sleep(500);
        if (anna) told.push(...(await stats(anna.p)).reported);
      }
      const b = await stats(ben.p);
      const talk = anna ? await stats(anna.p) : null;
      if (talk) talk.reported = [told.length ? Math.max(...told) : 0, told.length ? told.reduce((x, y) => x + y, 0) / told.length : 0];
      clear();
      const d = (k) => (b.in[k] || 0) - (a.in[k] || 0);
      const got = d('packetsReceived'), lost = d('packetsLost'), total = d('totalSamplesReceived');
      const r = {
        room, mode: MODE, loss_set: LOSS, transport: [...new Set(b.transport)].join('+'),
        codec_in: [...new Set(b.codecs)].filter((c) => c.startsWith('in')).join(', '),
        codec_out: talk ? [...new Set(talk.codecs)].filter((c) => c.startsWith('sends')).join(', ').replace(/sends /g, '') : 'native',
        packets: got, lost, lost_pct: +(100 * lost / Math.max(1, got + lost)).toFixed(1),
        concealed_pct: +(100 * (d('concealedSamples') - d('silentConcealedSamples')) / Math.max(1, total)).toFixed(2),
        concealment_events: d('concealmentEvents'), fec_packets: d('fecPacketsReceived'), fec_discarded: d('fecPacketsDiscarded'),
        delay_ms: +(1000 * d('jitterBufferDelay') / Math.max(1, d('jitterBufferEmittedCount'))).toFixed(0),
        sped_up_ms: +(d('removedSamplesForAcceleration') / 48).toFixed(0), slowed_ms: +(d('insertedSamplesForDeceleration') / 48).toFixed(0),
        loss_told_to_talker: talk ? talk.reported.map((x) => +(x * 100).toFixed(1)) : [],
        errors: [...ben.errs, ...(anna ? anna.errs : [])],
      };
      results.push(r);
      console.log(`${room.padEnd(7)} ${MODE} loss ${LOSS}%  over ${r.transport || '?'}  heard as ${r.codec_in || '?'}  sent as ${r.codec_out}`);
      console.log(`        lost ${r.lost_pct}% of ${got + lost} packets · made up ${r.concealed_pct}% of the sound in ${r.concealment_events} places · ${r.fec_packets} packets carried Opus's second copy`
        + ` · playing ${r.delay_ms} ms behind, sped up by ${r.sped_up_ms} ms, slowed by ${r.slowed_ms} ms · the talker was told of ${r.loss_told_to_talker.length ? `${r.loss_told_to_talker[1]}% loss on average, ${r.loss_told_to_talker[0]}% at most` : 'nothing (native)'}`);
      if (r.errors.length) console.log('        page errors: ' + r.errors.join(' | '));
      if (tool) {
        const sum = await tool.stop();
        r.native_expected_loss = sum.expected_loss === undefined ? null : sum.expected_loss;
        console.log(`        the native talker's encoder was told to expect ${r.native_expected_loss === null ? 'what WebRTC makes of the reports' : r.native_expected_loss + '% lost'}`
          + (sum.sent ? ` · it sent ${Math.round(sum.sent.bytes * 8 / Math.max(1, sum.seconds) / 100) / 10} kbit/s` : ''));
      }
      if (anna) await anna.b.close();
      await ben.b.close();
      await sleep(1500);
    }
  } catch (e) { console.log('ERROR', e.message.split('\n')[0]); process.exitCode = 1; }
  clear();
  if (boss) await boss.b.close();
  if (process.env.LOSSRUN_JSON) fs.writeFileSync(process.env.LOSSRUN_JSON, JSON.stringify(results, null, 1));
})();
