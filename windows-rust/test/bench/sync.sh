#!/bin/bash
# Copy the current site + data code into the bench (copies, not symlinks: lib.php finds its data by __DIR__).
set -euo pipefail
B=$(cd "$(dirname "$0")" && pwd)
# the repository whose site/ and data/ the bench serves: this one, or SITE_REPO (this branch's own site/ is
# native-rust's; a checkout of main, or of work on the page, is given that way)
V=${SITE_REPO:-$(cd "$B/../../.." && pwd)}
mkdir -p "$B/www/download" "$B/voice-data/state"
cp "$V"/site/*.php "$V"/site/*.js "$V"/site/*.css "$V"/site/favicon.svg "$V"/site/inconsolata-latin.woff2 "$V"/site/manifest.webmanifest "$V"/site/icon-192.png "$B/www/"
# the LiveKit browser SDK the site uses (voice-room: SDK_VER 2.22.2): e14 has it; elsewhere it is fetched once
SDK=${LK_SDK:-$HOME/sygnif/livekit/web/livekit-client.umd.js}
if [ ! -f "$SDK" ]; then
  SDK="$B/livekit-client.umd.js"
  [ -f "$SDK" ] || curl -fsSL -m 60 -o "$SDK" https://cdn.jsdelivr.net/npm/livekit-client@2.22.2/dist/livekit-client.umd.js
fi
cp "$SDK" "$B/www/"
cp "$V/site/livekit-client.e2ee.worker.js" "$V"/site/*.wasm "$B/www/"
cp "$V"/data/lib.php "$V"/data/admin.php "$V"/data/fcm.php "$B/voice-data/"
cp "$B/router.php" "$B/www/router.php"
[ -f "$B/rogue.html" ] && cp "$B/rogue.html" "$B/www/rogue.html"   # a foreign page for the rooms tests (not in git)
echo synced
