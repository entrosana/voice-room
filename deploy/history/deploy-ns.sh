#!/bin/bash
# Noise suppression (Off / Standard / Strong) and Volume live (2026-11-17). Only on Gianson's OK, and
# only into an empty room. A page update disconnects no one; a reload (or rejoin in the Windows app)
# shows the new page.
# Guards first: the live page files must still be the ones from commit 4c9cf46, and the live .htaccess
# the Functions session's one (= ours without the three new allowlist entries). Otherwise stop: someone
# deployed since, merge first. `--check` runs only the guards (read-only).
# Order: the three new static files, .htaccess (lets them through), style.css, index.php (new markup +
# CSP), then app.js (uses the markup). index.php is sent no-cache and names app.js?v=<file time>.
# Never the Functions session's files (security.php, security.css).
set -euo pipefail
V=~/voice-metanet
S=$(cd "$(dirname "$0")" && pwd)
m() { ssh -n -o ConnectTimeout=15 metanet "$@"; }
cd "$V"
for f in index.php app.js style.css; do
  want=$(git show "HEAD:site/$f" | md5sum | cut -d' ' -f1)
  live=$(m "md5sum ~/voice.entrosana.com/$f" | cut -d' ' -f1)
  [ "$want" = "$live" ] || { echo "STOP: live $f is not the committed one; merge first"; exit 1; }
done
want=$(sed 's/|rnnoise-worklet\\\.js|rnnoise\\\.wasm|rnnoise_simd\\\.wasm|/|/' site/.htaccess | md5sum | cut -d' ' -f1)
live=$(m 'md5sum ~/voice.entrosana.com/.htaccess' | cut -d' ' -f1)
[ "$want" = "$live" ] || { echo "STOP: live .htaccess is not ours minus the three new entries; merge first"; exit 1; }
echo "guards pass: live index.php, app.js, style.css = commit $(git rev-parse --short HEAD); live .htaccess = ours minus the new entries"
[ "${1:-}" = "--check" ] && exit 0

A=$V/archive/pre-ns-$(date +%Y%m%d-%H%M)
mkdir -p "$A"
for f in .htaccess index.php app.js style.css; do rsync -t "metanet:voice.entrosana.com/$f" "$A/"; done
echo "backup of the live files: $A"
echo "in the rooms before: $(m 'php ~/voice-data/admin.php who' 2>&1 | head -3 | tr '\n' ' ')"
files="rnnoise-worklet.js rnnoise.wasm rnnoise_simd.wasm .htaccess style.css index.php app.js"
for f in $files; do
  rsync -t --chmod=F644 "site/$f" metanet:voice.entrosana.com/
done
here=$(cd site && md5sum $files | awk '{print $1}' | tr '\n' ' ')
there=$(m "cd ~/voice.entrosana.com && md5sum $files" | awk '{print $1}' | tr '\n' ' ')
echo "files identical on Metanet: $([ "$here" = "$there" ] && echo yes || echo NO)"
m 'php -l ~/voice.entrosana.com/index.php >/dev/null && echo "index.php: no syntax errors"'
# live checks without joining or signing in
NODE_PATH=/home/g2thek/browser-harness/node_modules OUT="$S/livens.png" node "$S/livens.js"
echo "in the rooms after: $(m 'php ~/voice-data/admin.php who' 2>&1 | head -3 | tr '\n' ' ')"
