#!/bin/bash
# One run of the ring comparison, web app against native app, on the bench (never the live rooms):
# two browsers (a talker with recorded speech as its microphone, a listener that is the web app) and the
# native app join the main room; both listeners log every update of the talker's ring; compare.py lays the
# two series on each other.
#
#   TALK=speech.wav test/reactrun.sh [name]      results in test/out/react-<name>/ (web.tsv, native.tsv, app.log)
#
# TALK: any speech recording, 48 kHz mono 16 bit (not in git). SECONDS: how long (default 30).
# BIN: the native program (default target/release/voiceroom). MUTE=1 mutes the native app's own test tone
# first (a steady tone is a whistle: its birds would keep the window drawing every frame).
# Needs the bench running (test/bench/setup.sh), Node with Playwright, Xvfb, xdotool.
set -euo pipefail
H=$(cd "$(dirname "$0")" && pwd)
name=${1:-run}
OUT=${OUT:-$H/out}/react-$name
BIN=${BIN:-$H/../target/release/voiceroom}
SECONDS_=${SECONDS_:-30}
: "${TALK:?set TALK to a speech recording (48 kHz mono wav)}"
rm -rf "$OUT"; mkdir -p "$OUT"
"$H/prep.sh" > /dev/null   # empties the rooms: a name from the run before would still be taken
# the listener's own microphone: silence
python3 - "$OUT/silent.wav" <<'EOF'
import sys, wave
w = wave.open(sys.argv[1], 'wb'); w.setnchannels(1); w.setsampwidth(2); w.setframerate(48000)
w.writeframes(b'\0\0' * 48000 * 10); w.close()
EOF
(cd "$H" && TALK="$TALK" SILENT="$OUT/silent.wav" OUT="$OUT" SECONDS=$((SECONDS_ + 8)) timeout $((SECONDS_ + 90)) node reactivity.js > "$OUT/web.out" 2>&1 &)
for _ in $(seq 1 120); do [ -f "$OUT/ready" ] && break; sleep 0.5; done
[ -f "$OUT/ready" ] || { echo "the browsers did not get into the room:"; cat "$OUT/web.out"; exit 1; }
# the native app's real window on a virtual display (drive.sh's steps may fail singly: no window manager there)
set +e
. "$H/drive.sh"
start "$OUT/data" VOICEROOM_NO_TRAY=1 VOICEROOM_AUTOJOIN="Main room|Native|mainpass" VOICEROOM_LEVELS_LOG="$OUT/native.tsv" VOICEROOM_FRAME_LOG=1 ${EXTRA:-} > /dev/null
sleep 3
if [ -n "${MUTE:-}" ]; then click 136 537 > /dev/null; fi   # "Mute", under the three people, in a 470 x 880 window
sleep "$SECONDS_"
snap room > /dev/null || true
stop "$OUT/data"
cp "$OUT/data/app.log" "$OUT/app.log" 2>/dev/null || true
for _ in $(seq 1 60); do [ -f "$OUT/web.tsv" ] && break; sleep 0.5; done
cat "$OUT/web.out"
grep -a "frames:" "$OUT/app.log" | tail -4 || true
python3 "$H/compare.py" "$OUT"
