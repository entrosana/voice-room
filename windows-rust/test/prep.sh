#!/bin/bash
# Bring the bench (the LiveKit dev server + php on :8790, never the live site) to a known state for the native client's tests.
set -euo pipefail
H=$(cd "$(dirname "$0")" && pwd)
B=${RB:-$H/bench}   # the bench folder (test/bench, after its setup.sh)
"$B/sync.sh" >/dev/null
ip=$(cat "$B/livekit.ip")   # written by setup.sh: the media server's address (docker's, or 127.0.0.1)
sed -i "s#connect-src 'self' #connect-src 'self' ws://$ip:7880 http://$ip:7880 #" "$B/www/index.php"
cp "${SITE_REPO:-$H/../..}/site/"*.wav "$B/www/"
(cd "$B" && python3 -I fixture.py > fixture.json 2> fixture.err)
echo "bench ready: site http://localhost:8790, media ws://$ip:7880, rooms: $(python3 -I -c 'import json,sys; print(", ".join(r["name"] for r in json.load(open(sys.argv[1]))["rooms"]))' "$B/fixture.json")"
