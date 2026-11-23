#!/bin/bash
# The lit row of someone who is speaking, web page against native window, on the bench (never the live rooms):
# a browser talks with recorded speech, a second browser (the web app) and the native app listen, and both
# are photographed while the talker's row is lit. speakcmp.py lays the glow around the row and the light that
# falls into it beside each other, averaged along the row's edges.
#   TALK=speech.wav test/speakrow.sh      results in test/out/speak/, exit 1 when the glow is more than 4 of 255 off
# Needs the bench running (test/bench/setup.sh), Node with Playwright, Xvfb, xdotool.
set -uo pipefail
H=$(cd "$(dirname "$0")" && pwd)
export OUT=${OUT:-$H/out}/speak
export BIN=${BIN:-$H/../target/release/voiceroom}
: "${TALK:?set TALK to a speech recording (48 kHz mono wav)}"
rm -rf "$OUT"; mkdir -p "$OUT"
"$H/prep.sh" > /dev/null
python3 - "$OUT/silent.wav" <<'PY'
import sys, wave
w = wave.open(sys.argv[1], 'wb'); w.setnchannels(1); w.setsampwidth(2); w.setframerate(48000)
w.writeframes(b'\0\0' * 48000 * 10); w.close()
PY
(cd "$H" && NAME=Talker MIC="$TALK" SECONDS=60 timeout 80 node peer.js > "$OUT/talker.out" 2>&1 &)
for _ in $(seq 1 60); do [ -f "$OUT/ready" ] && break; sleep 0.5; done
[ -f "$OUT/ready" ] || { echo "the talker did not get into the room:"; cat "$OUT/talker.out"; exit 1; }
(cd "$H" && SILENT="$OUT/silent.wav" timeout 70 node speakrow.js > "$OUT/viewer.out" 2>&1 &)
set +e
# shellcheck disable=SC1091
. "$H/drive.sh" > /dev/null 2>&1
start "$OUT/data" VOICEROOM_NO_TRAY=1 VOICEROOM_LIGHT=0 VOICEROOM_AUTOJOIN="Main room|Native|mainpass" > /dev/null
sleep 4
click 136 537 0.5 > /dev/null   # "Mute" under three people: the app's own test tone would light its own row
xdotool mousemove $((WX + 2)) $((WY + 2))
for i in $(seq 0 11); do snap "native-speak-$i" > /dev/null; sleep 0.6; done
for _ in $(seq 1 60); do [ -f "$OUT/viewer-done" ] && break; sleep 0.5; done
touch "$OUT/stop"; sleep 2; stop "$OUT/data" 2> /dev/null
python3 "$H/speakcmp.py" "$OUT"
