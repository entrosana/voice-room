#!/bin/bash
# Put the microphone help (mic-ux 1-3) and the Windows-app scrollbar fix live (2026-11-12). Only on
# Gianson's OK. Three page files; a page update never disconnects anyone, a reload shows the new page.
# Order: style.css, index.php (has the two new elements), then app.js (uses them). index.php is sent
# no-cache and names app.js?v=<file time>, so no page pairs the new app.js with the old index.php.
set -euo pipefail
V=~/voice-metanet
S=$(cd "$(dirname "$0")" && pwd)
m() { ssh -n -o ConnectTimeout=15 metanet "$@"; }
A=$V/archive/pre-micux-$(date +%Y%m%d-%H%M)
mkdir -p "$A"
rsync -t metanet:voice.entrosana.com/style.css metanet:voice.entrosana.com/index.php metanet:voice.entrosana.com/app.js "$A/"
echo "backup of the live files: $A"
echo "in the room before: $(m 'php ~/voice-data/admin.php who' 2>&1 | head -1)"
for f in style.css index.php app.js; do
  rsync -t --chmod=F644 "$V/site/$f" metanet:voice.entrosana.com/
done
here=$(cd "$V/site" && md5sum style.css index.php app.js | awk '{print $1}' | tr '\n' ' ')
there=$(m 'cd ~/voice.entrosana.com && md5sum style.css index.php app.js' | awk '{print $1}' | tr '\n' ' ')
echo "files identical on Metanet: $([ "$here" = "$there" ] && echo yes || echo NO)"
m 'php -l ~/voice.entrosana.com/index.php >/dev/null && echo "index.php: no syntax errors"'
# live checks without joining or signing in
NODE_PATH=/home/g2thek/browser-harness/node_modules OUT="$S/livemic.png" node "$S/livemic.js"
echo "in the room after: $(m 'php ~/voice-data/admin.php who' 2>&1 | head -1)"
