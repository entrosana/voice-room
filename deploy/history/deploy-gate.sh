#!/bin/bash
# The plop echo gate live (2026-11-17, owner: «make sure the entry sound can not echo up»): app.js only.
# Only on Gianson's OK. app.js is the Functions session's file: the guard checks that the live app.js is
# exactly the local one without the gate (so nothing of theirs is overwritten). `--check` = guard only.
# A page update disconnects no one; the next page load (or reopening the Windows app) has it.
set -euo pipefail
V=~/voice-metanet
S=$(cd "$(dirname "$0")" && pwd)
m() { ssh -n -o ConnectTimeout=15 metanet "$@"; }
cd "$V"
want=$(python3 -I - site/app.js <<'PY'
import sys, hashlib, re
s = open(sys.argv[1]).read()
s = s.replace("    if (g.gain.value > 0) sfxGate(src.buffer.duration + (actx.outputLatency || actx.baseLatency || 0) + 0.3);\n", "")
a = s.index("  // The plop must never reach the others through your microphone")
b = s.index("    if (g && (g.processed || !g.local.isMuted)) g.sent.enabled = true;\n  }\n") + len("    if (g && (g.processed || !g.local.isMuted)) g.sent.enabled = true;\n  }\n")
print(hashlib.md5((s[:a] + s[b:]).encode()).hexdigest())
PY
)
live=$(m 'md5sum ~/voice.entrosana.com/app.js' | cut -d' ' -f1)
[ "$want" = "$live" ] || { echo "STOP: live app.js is not ours without the gate ($live vs $want): merge first"; exit 1; }
echo "guard passes: live app.js = local without the gate"
[ "${1:-}" = "--check" ] && exit 0
A=$V/archive/pre-gate-$(date +%Y%m%d-%H%M)
mkdir -p "$A" && rsync -t metanet:voice.entrosana.com/app.js "$A/"
echo "backup of the live app.js: $A"
echo "in the rooms before: $(m 'php ~/voice-data/admin.php who' 2>&1 | head -3 | tr '\n' ' ')"
rsync -t --chmod=F644 site/app.js metanet:voice.entrosana.com/
here=$(md5sum site/app.js | cut -d' ' -f1); there=$(m 'md5sum ~/voice.entrosana.com/app.js' | cut -d' ' -f1)
echo "app.js identical on Metanet: $([ "$here" = "$there" ] && echo yes || echo NO)"
NODE_PATH=/home/g2thek/browser-harness/node_modules node -e '
const { chromium } = require("playwright");
(async () => { const b = await chromium.launch(); const p = await b.newPage(); const errs = []; p.on("pageerror", (e) => errs.push(e.message));
  await p.goto("https://voice.entrosana.com/", { waitUntil: "networkidle" });
  const src = await p.$eval("script[src^=\"app.js\"]", (s) => s.getAttribute("src"));
  const has = await p.evaluate(async (u) => (await (await fetch(u)).text()).includes("function sfxGate"), src);
  console.log(JSON.stringify({ appJsWithGate: has, opts: !!(await p.$("#opts")), pageErrors: errs })); await b.close(); })();'
echo "in the rooms after: $(m 'php ~/voice-data/admin.php who' 2>&1 | head -3 | tr '\n' ' ')"
