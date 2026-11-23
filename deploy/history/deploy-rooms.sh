#!/bin/bash
# Put rooms + private rooms live (2026-11-11). Only on Gianson's OK. Page updates never disconnect
# anyone in the room; a reload shows the new page. Order: the server library first (the old pages
# work with it), then the endpoints and the encryption worker, then style.css, index.php, app.js
# (the new app.js needs the new index.php and the new join.php).
set -euo pipefail
V=~/voice-metanet
m() { ssh -n -o ConnectTimeout=15 metanet "$@"; }
echo "in the room before: $(m 'php ~/voice-data/admin.php who' 2>&1 | head -1)"
rsync -t --chmod=F600 "$V/data/lib.php" "$V/data/admin.php" metanet:voice-data/
for f in livekit-client.e2ee.worker.js join.php notify.php owner.php owner.js switch.php security.php .htaccess style.css index.php app.js; do
  rsync -t --chmod=F644 "$V/site/$f" metanet:voice.entrosana.com/
done
here=$( (cd "$V/data" && md5sum lib.php admin.php; cd "$V/site" && md5sum livekit-client.e2ee.worker.js join.php notify.php owner.php owner.js switch.php security.php .htaccess style.css index.php app.js) | awk '{print $1}' | tr '\n' ' ')
there=$(m 'cd ~/voice-data && md5sum lib.php admin.php; cd ~/voice.entrosana.com && md5sum livekit-client.e2ee.worker.js join.php notify.php owner.php owner.js switch.php security.php .htaccess style.css index.php app.js' | awk '{print $1}' | tr '\n' ' ')
echo "files identical on Metanet: $([ "$here" = "$there" ] && echo yes || echo NO)"
m 'for f in ~/voice-data/lib.php ~/voice-data/admin.php ~/voice.entrosana.com/join.php ~/voice.entrosana.com/notify.php ~/voice.entrosana.com/owner.php ~/voice.entrosana.com/switch.php ~/voice.entrosana.com/security.php ~/voice.entrosana.com/index.php; do php -l "$f" >/dev/null || echo "PHP LINT FAILED: $f"; done; php ~/voice-data/admin.php rooms; php ~/voice-data/admin.php who'
# live checks without joining anything
echo "page has the room picker: $(curl -s https://voice.entrosana.com/ | grep -c 'id="roomList"')"
echo "room list: $(curl -s -X POST https://voice.entrosana.com/join.php -H 'Content-Type: application/json' -H 'Origin: https://voice.entrosana.com' -d '{"rooms":true}')"
echo "encryption worker: $(curl -s -o /dev/null -w '%{http_code} %{size_download} bytes' https://voice.entrosana.com/livekit-client.e2ee.worker.js?v=2.22.2)"
echo "security page mentions private rooms: $(curl -s https://voice.entrosana.com/security | grep -c 'Private rooms: end-to-end')"
