#!/bin/bash
# Bring the bench (docker vr-rooms + php on :8790, never the live site) to a known state for the native client's tests.
set -euo pipefail
H=$(cd "$(dirname "$0")" && pwd)
B=${RB:-$H/bench}   # the bench folder (test/bench, after its setup.sh)
"$B/sync.sh" >/dev/null
ip=$(docker inspect -f '{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}' vr-rooms)
sed -i "s#connect-src 'self' #connect-src 'self' ws://$ip:7880 http://$ip:7880 #" "$B/www/index.php"
cp "$H/../../site/"*.wav "$B/www/"
(cd "$B" && python3 -I fixture.py > fixture.json 2> fixture.err)
echo "bench ready: site http://localhost:8790, media ws://$ip:7880, rooms: $(python3 -I -c 'import json,sys; print(", ".join(r["name"] for r in json.load(open(sys.argv[1]))["rooms"]))' "$B/fixture.json")"
