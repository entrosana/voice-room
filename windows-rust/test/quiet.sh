#!/bin/bash
# DTX on the bench (audio plan 2026-11-25, step 1): one silent sender (digital zeros: --mic tone:0) and one listener
# in Lounge on the rooms bench (never the live site) for SECONDS; prints what the sender's WebRTC stats counted.
# With DTX, Opus sends almost nothing while it is silent; without it, a packet every 20 ms (50 a second).
#   SITE=http://localhost:8790 BIN=./voiceroom-wine ./quiet.sh LABEL [SECONDS]
# BIN: the sending console tool (an .exe runs under Wine); LISTEN: the listener's (default: the Linux build).
# Their JSON and stderr go to out/quiet-LABEL/. The line it prints ends in "dtx=…" as the sender reported it
# (0.6.7 and older do not report it).
set -euo pipefail
H=$(cd "$(dirname "$0")" && pwd)
LABEL=$1; SECS=${2:-60}
SITE=${SITE:-http://localhost:8790}
BIN=${BIN:-$H/voiceroom-wine}
LISTEN=${LISTEN:-$H/../target/release/voiceroom-cli}
OUT=$H/out/quiet-$LABEL; rm -rf "$OUT"; mkdir -p "$OUT"
run() { case "$1" in *.exe) "$HOME/rust-toolchain/bin/wine-vr" "$@" ;; *) "$@" ;; esac; }
run "$LISTEN" join --site "$SITE" --name "Lq$LABEL" --room Lounge --mic none --seconds $((SECS + 25)) --json > "$OUT/listener.json" 2> "$OUT/listener.err" &
LP=$!
sleep 3
run "$BIN" join --site "$SITE" --name "Rq$LABEL" --room Lounge --mic tone:0 --seconds "$SECS" --json > "$OUT/sender.json" 2> "$OUT/sender.err" || echo "sender exit $?"
kill "$LP" 2>/dev/null || true
wait "$LP" 2>/dev/null || true
python3 -I - "$OUT/sender.json" "$LABEL" <<'PY'
import json, sys
txt = open(sys.argv[1]).read()
j = json.loads(txt[txt.index('{'):])
sent, secs = j.get('sent', {}), j.get('seconds') or 1
b, p, h = sent.get('bytes', 0), sent.get('packets', 0), sent.get('header_bytes')
line = f"{sys.argv[2]}: {secs} s of silence: {p} packets ({p / secs:.1f}/s), audio {b} bytes ({b * 8 / secs / 1000:.2f} kbit/s)"
if h:
    line += f", with RTP headers {(b + h) * 8 / secs / 1000:.2f} kbit/s"
print(line + f"; red={j.get('red')} dtx={j.get('dtx', '(not reported)')}")
if sent.get('codec'):
    print(f"  {sys.argv[2]} codec: {sent['codec']}")
PY
