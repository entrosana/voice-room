#!/bin/bash
# Your own ring, web app against native app, on the bench (never the live rooms) and on a sound server of the
# test's own (sound.sh). The same recording is the microphone of a browser with the page, and of the app; each
# is alone in the room, and every update of its own ring is written down. Once with the recording as it is,
# once 15 dB and once 30 dB quieter (a microphone that delivers little, as a laptop's does): what the
# browser's gain control makes of a quiet microphone, the app's must make too. (Owner, 2026-11-23, 0.5.0 on
# his PC: «the web still reacts way stronger on the sound. its should react the same».)
#   TALK=speech.wav test/ownring.sh          results in test/out/ownring/, a table at the end
#   QUIETER="0 30" SECONDS_IN=30 NS=1 ...    which levels (dB down), how long each stay, the noise filter
# Exit 1 when the app's ring stands more than 0.05 away from the page's at any level (a bar is 0 to 1).
# Needs the bench running (test/bench/setup.sh), Node with Playwright, Xvfb, xdotool, pulseaudio.
set -uo pipefail
H=$(cd "$(dirname "$0")" && pwd)
export OUT=${OUT:-$H/out}/ownring
export BIN=${BIN:-$H/../target/release/voiceroom}
: "${TALK:?set TALK to a speech recording (48 kHz mono wav)}"
SECS=${SECONDS_IN:-30}
NSN=${NS:-1}; nsname=(off standard strong)
rm -rf "$OUT"; mkdir -p "$OUT"
export SOUND_DIR=$OUT/sound
# shellcheck disable=SC1091
. "$H/drive.sh"
for q in ${QUIETER:-0 15 30}; do
  d=$OUT/q$q; mkdir -p "$d"
  python3 -I - "$TALK" "$d/mic.wav" "$q" <<'PY'
import struct, sys, wave
src, dst, down = sys.argv[1], sys.argv[2], float(sys.argv[3])
w = wave.open(src); n = w.getnframes(); assert w.getnchannels() == 1 and w.getsampwidth() == 2, 'mono 16 bit'
data = struct.unpack('<%dh' % n, w.readframes(n)); g = 10 ** (-down / 20)
o = wave.open(dst, 'wb'); o.setnchannels(1); o.setsampwidth(2); o.setframerate(w.getframerate())
o.writeframes(struct.pack('<%dh' % n, *[int(round(s * g)) for s in data])); o.close()
PY
  # the page
  "$H/sound.sh" stop 2>/dev/null; "$H/prep.sh" > /dev/null
  (cd "$H" && MIC="$d/mic.wav" OUT="$d" SECONDS=$SECS NS=${nsname[$NSN]} timeout $((SECS + 60)) node ownring.js > "$d/web.out" 2>&1) || { echo "the page did not get into the room:"; cat "$d/web.out"; exit 1; }
  # the app
  "$H/prep.sh" > /dev/null
  "$H/sound.sh" start && "$H/sound.sh" mic mic1 "$d/mic.wav" || { echo "no sound server"; exit 1; }
  sleep 1
  mkdir -p "$d/data"; echo "{\"ns\": $NSN, \"name\": \"Native\"}" > "$d/data/settings.json"
  start "$d/data" VOICEROOM_NO_TRAY=1 VOICEROOM_TEST_TONE=0 "$("$H/sound.sh" env)" VOICEROOM_LEVELS_LOG="$d/native-own.tsv" \
    VOICEROOM_AUTOJOIN="Main room|Native|mainpass" VOICEROOM_SHOT="$d/end.png" VOICEROOM_SHOT_AT="$SECS" ${EXTRA:-} > /dev/null
  for _ in $(seq 1 $((SECS + 15))); do kill -0 "$(cat "$d/data/pid")" 2>/dev/null || break; sleep 1; done
  stop "$d/data"; "$H/sound.sh" stop
done
python3 -I "$H/ownringcmp.py" "$OUT" ${QUIETER:-0 15 30}
