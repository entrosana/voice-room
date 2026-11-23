#!/bin/bash
# Owner moderation in private rooms + the self-clearing decryption message (2026-11-17, owner: «check the voice
# encryption fault», «make sure owner has always rights to mute and kick»). Only on Gianson's OK.
# Guard: the live app.js, owner.php and lib.php must still be commit 759f44f's (nothing deployed since).
# Order: lib.php (owner_people is new; the old owner.php doesn't call it, so it's safe first), owner.php,
# then app.js. `--check` = guard only. A page update disconnects no one.
set -euo pipefail
V=~/voice-metanet
S=$(cd "$(dirname "$0")" && pwd)
m() { ssh -n -o ConnectTimeout=15 metanet "$@"; }
cd "$V"
for pair in "site/app.js:voice.entrosana.com/app.js" "site/owner.php:voice.entrosana.com/owner.php" "data/lib.php:voice-data/lib.php"; do
  src=${pair%%:*}; dst=${pair#*:}
  want=$(git show "759f44f:$src" | md5sum | cut -d' ' -f1)
  live=$(m "md5sum ~/$dst" | cut -d' ' -f1)
  [ "$want" = "$live" ] || { echo "STOP: live $dst is not commit 759f44f's; merge first"; exit 1; }
done
echo "guard passes: live app.js, owner.php, lib.php = commit 759f44f"
[ "${1:-}" = "--check" ] && exit 0
A=$V/archive/pre-owner-$(date +%Y%m%d-%H%M)
mkdir -p "$A"
rsync -t metanet:voice.entrosana.com/app.js metanet:voice.entrosana.com/owner.php metanet:voice-data/lib.php "$A/"
echo "backup of the live files: $A"
echo "in the rooms before: $(m 'php ~/voice-data/admin.php who' 2>&1 | head -4 | tr '\n' ' ')"
# FIXED 2026-11-17 23:48: this used `m 'cat > …' < data/lib.php`, but m() is `ssh -n` (stdin = /dev/null), so an
# EMPTY lib.php went live for a minute (php -l passes an empty file). Now: rsync to a temp file, compare its md5
# with ours, then the syntax check, then the move.
rsync -t --chmod=F600 data/lib.php metanet:tmp/lib.php.new
[ "$(m 'md5sum ~/tmp/lib.php.new' | cut -d' ' -f1)" = "$(md5sum data/lib.php | cut -d' ' -f1)" ] || { echo "STOP: lib.php upload incomplete"; exit 1; }
m 'php -l ~/tmp/lib.php.new >/dev/null && mv -f ~/tmp/lib.php.new ~/voice-data/lib.php && echo "lib.php: same md5, syntax ok, in place"'
rsync -t --chmod=F644 site/owner.php site/app.js metanet:voice.entrosana.com/
here=$( (md5sum site/app.js site/owner.php data/lib.php) | awk '{print $1}' | tr '\n' ' ')
there=$(m 'md5sum ~/voice.entrosana.com/app.js ~/voice.entrosana.com/owner.php ~/voice-data/lib.php' | awk '{print $1}' | tr '\n' ' ')
echo "files identical on Metanet: $([ "$here" = "$there" ] && echo yes || echo NO)"
echo "owner.php (signed out) answers: $(curl -fsS -m 15 https://voice.entrosana.com/owner.php)"
m 'php ~/voice-data/admin.php sample >/dev/null 2>&1 && echo "cron job (PHP 7.4) runs with the new lib.php"'
NODE_PATH=/home/g2thek/browser-harness/node_modules node -e '
const { chromium } = require("playwright");
(async () => { const b = await chromium.launch(); const p = await b.newPage(); const errs = []; p.on("pageerror", (e) => errs.push(e.message));
  await p.goto("https://voice.entrosana.com/", { waitUntil: "networkidle" });
  const src = await p.$eval("script[src^=\"app.js\"]", (s) => s.getAttribute("src"));
  const t = await p.evaluate(async (u) => await (await fetch(u)).text(), src);
  console.log(JSON.stringify({ newAppJs: t.includes("function e2eeTrouble") && t.includes("classList.toggle(\x27owner\x27, isOwner)"), gateKept: t.includes("function sfxGate"), pageErrors: errs })); await b.close(); })();'
echo "in the rooms after: $(m 'php ~/voice-data/admin.php who' 2>&1 | head -4 | tr '\n' ' ')"
