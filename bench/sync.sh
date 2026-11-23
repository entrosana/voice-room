#!/bin/bash
# Copy the current site + data code into the bench (copies, not symlinks: lib.php finds its data by __DIR__).
set -euo pipefail
B=$(cd "$(dirname "$0")" && pwd); V=$(cd "$B/.." && pwd)   # the repository: bench/ sits in it
mkdir -p "$B/www/download" "$B/voice-data/state"
cp "$V"/site/*.php "$V"/site/*.js "$V"/site/*.css "$V"/site/favicon.svg "$V"/site/inconsolata-latin.woff2 "$V"/site/manifest.webmanifest "$V"/site/icon-192.png "$B/www/"
cp ~/sygnif/livekit/web/livekit-client.umd.js "$B/www/"
cp "$V/site/livekit-client.e2ee.worker.js" "$V"/site/*.wasm "$B/www/"
cp "$V"/data/lib.php "$V"/data/admin.php "$V"/data/fcm.php "$B/voice-data/"
cp "$B/router.php" "$B/www/router.php"
cp "$B/rogue.html" "$B/www/rogue.html"
echo synced
