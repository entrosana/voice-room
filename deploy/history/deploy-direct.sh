#!/bin/bash
# Strong noise suppression without the 40 ms of extra delay (2026-11-18, owner: «is there a way to reduce
# latency», «Yes, build it»): site/rnnoise-worker.js (new), site/.htaccess (lets it through), site/app.js.
# Only on Gianson's OK. Guard: the live app.js and .htaccess must still be commit e51f1da's. `--check` = guard
# only. Uploads with rsync (a temporary file, then a rename; never through `ssh -n` stdin), md5 compared after.
# Order: the worker file, .htaccess, then app.js, which is the one that uses it.
# A page update disconnects no one; a reload (or reopening the Windows app) brings the new route.
set -euo pipefail
V=~/voice-metanet
S=$(cd "$(dirname "$0")" && pwd)
m() { ssh -n -o ConnectTimeout=15 metanet "$@"; }
cd "$V"
for f in app.js .htaccess; do
  want=$(git show "e51f1da:site/$f" | md5sum | cut -d' ' -f1)
  live=$(m "md5sum ~/voice.entrosana.com/$f" | cut -d' ' -f1)
  [ "$want" = "$live" ] || { echo "STOP: live $f is not commit e51f1da's; merge first"; exit 1; }
done
echo "guard passes: live app.js and .htaccess = commit e51f1da"
[ "${1:-}" = "--check" ] && exit 0
A=$V/archive/pre-direct-$(date +%Y%m%d-%H%M)
mkdir -p "$A"
rsync -t metanet:voice.entrosana.com/app.js metanet:voice.entrosana.com/.htaccess "$A/"
echo "backup of the live files: $A"
echo "in the rooms before: $(m 'php ~/voice-data/admin.php who' 2>&1 | head -4 | tr '\n' ' ')"
files="rnnoise-worker.js .htaccess app.js"
for f in $files; do rsync -t --chmod=F644 "site/$f" metanet:voice.entrosana.com/; done
here=$(cd site && md5sum $files | awk '{print $1}' | tr '\n' ' ')
there=$(m "cd ~/voice.entrosana.com && md5sum $files" | awk '{print $1}' | tr '\n' ' ')
echo "files identical on Metanet: $([ "$here" = "$there" ] && echo yes || echo NO)"
NODE_PATH=/home/g2thek/browser-harness/node_modules node "$S/livedirect.js"
echo "in the rooms after: $(m 'php ~/voice-data/admin.php who' 2>&1 | head -4 | tr '\n' ' ')"
