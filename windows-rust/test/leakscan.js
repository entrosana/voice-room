// Sample-level check: does a listener WITHOUT the key ever receive a clean stretch of the talker's tone?
// The talker's tone is varied (880 or 1320 Hz): a real leak follows the talker's frequency, chance does not.
// Each run: listener without key + listener with key are in the room, both record; then the talker joins for 6 s.
// Bench only; needs room "Crypt". TALKERS="name=path ..." (default: linux and wine), N runs per talker and tone.
const { spawn, spawnSync } = require('child_process');
const fs = require('fs'), path = require('path');
const SITE = 'http://localhost:8790/', PW = 'crypt pw 9';
const LIN = path.resolve(__dirname, '../target/release/voiceroom-cli');
const TALKERS = (process.env.TALKERS || `linux=${LIN} windows-exe-under-wine=${__dirname}/voiceroom-wine`).split(' ').map((s) => s.split('='));
const N = +(process.env.N || 6), FREQS = '880,1320,440,1000';
const RUN = Array.from({ length: 3 }, () => 'abcdefghjkmnpqrstuvwxyz'[Math.floor(Math.random() * 23)]).join('');
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
function run(bin, name, extra) {
  const p = spawn(bin, ['join', '--site', SITE, '--name', name, '--room', 'crypt', '--password', PW, '--json', ...extra], { stdio: ['ignore', 'pipe', 'pipe'] });
  let err = '', ok; const started = new Promise((r) => { ok = r; });
  p.stdout.on('data', () => {}); p.stderr.on('data', (d) => { err += d; if (err.includes('joined "')) ok(true); });
  const done = new Promise((res) => p.on('close', (code) => { ok(false); res({ code, err }); }));
  return { started, done };
}
const scan = (file) => { const r = spawnSync('python3', ['-I', path.join(__dirname, 'sinescan.py'), file, FREQS], { encoding: 'utf8' }); return (r.stdout || r.stderr || '').trim(); };
const count = (line, hz) => { const m = new RegExp(`\\b${hz} Hz: (\\d+) clean`).exec(line); return m ? +m[1] : -1; };
(async () => {
  const tot = {};
  let i = 0;
  for (const [tname, tbin] of TALKERS) for (const hz of [880, 1320]) for (let k = 1; k <= N; k++) {
    i++; const tag = RUN + i, dir = path.join(__dirname, 'rec', tag); fs.mkdirSync(path.join(dir, 'nokey'), { recursive: true }); fs.mkdirSync(path.join(dir, 'key'), { recursive: true });
    const lurk = run(LIN, 'Lurk' + tag, ['--mic', 'none', '--seconds', '13', '--test-no-e2ee', '--record', path.join(dir, 'nokey')]);
    const keyed = run(LIN, 'Key' + tag, ['--mic', 'none', '--seconds', '13', '--record', path.join(dir, 'key')]);
    if (!(await lurk.started) || !(await keyed.started)) { console.log(`${tname} ${hz}: a listener did not get in`); continue; }
    await sleep(1500);
    const talk = run(tbin, 'Talk' + tag, ['--mic', `tone:${hz}`, '--seconds', '6']);
    const [, , t] = await Promise.all([lurk.done, keyed.done, talk.done]);
    const a = scan(path.join(dir, 'nokey', `Talk${tag}.s16`)), b = scan(path.join(dir, 'key', `Talk${tag}.s16`));
    const key = `${tname}, talker sends ${hz} Hz`;
    const o = tot[key] = tot[key] || { runs: 0, nokeyAtTone: 0, nokeyAtOther: 0, keyAtTone: 0, worst: '' };
    const other = hz === 880 ? 1320 : 880;
    const atTone = count(a, hz), atOther = count(a, other) + count(a, 440) + count(a, 1000);
    o.runs++; o.nokeyAtTone += Math.max(0, atTone); o.nokeyAtOther += Math.max(0, atOther); o.keyAtTone += Math.max(0, count(b, hz));
    if (atTone !== 0 || t.code !== 0) o.worst += ` [run ${k}: ${a}${t.code ? ' talker exit ' + t.code : ''}]`;
    console.log(`${key}, run ${k}: without key ${atTone} clean windows of the tone (other tones: ${atOther}); with key ${count(b, hz)}`);
    await sleep(700);
  }
  console.log('---');
  let bad = 0;
  for (const [k, o] of Object.entries(tot)) {
    if (o.nokeyAtTone > 0) bad++;
    console.log(`${k}: ${o.runs} runs · without key: ${o.nokeyAtTone} clean windows of the talker's tone, ${o.nokeyAtOther} of other tones · with key: ${o.keyAtTone}${o.worst}`);
  }
  console.log(bad ? 'CLEAN TONE WITHOUT THE KEY WAS FOUND' : 'no clean stretch of the talker\'s tone without the key, in any run');
  process.exit(bad ? 1 : 0);
})();
