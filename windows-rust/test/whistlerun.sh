#!/bin/bash
# A whistle through the real microphone path, on the bench (never the live rooms) and on a sound server of
# the test's own (sound.sh): the app records a whistling "microphone", WebRTC's own processing included, and
# its log says what the whistle test made of it. Once with each noise filter: Off, Standard, Strong.
#   test/whistlerun.sh                  results in test/out/whistle/, one log per setting
#   WHISTLE=recording.wav test/whistlerun.sh     a real recording instead of the made one (48 kHz mono)
#   SECONDS_IN=35 NS="0 1" ...          how long each stay lasts, which settings (0 Off, 1 Standard, 2 Strong)
# What to expect (the page, site/birds.js: "all 20 whistles gave birds with noise suppression Off and
# Standard; Strong takes about half of all whistles out before they are sent"): whistles with Off and
# Standard. Exit 1 when Off or Standard hears none.
# Needs the bench running (test/bench/setup.sh), Xvfb, xdotool, pulseaudio. BIN: the native program.
set -uo pipefail
H=$(cd "$(dirname "$0")" && pwd)
export OUT=${OUT:-$H/out}/whistle
export BIN=${BIN:-$H/../target/release/voiceroom}
mkdir -p "$OUT"
WAV=${WHISTLE:-$OUT/whistle.wav}
[ -n "${WHISTLE:-}" ] || python3 -I "$H/make-whistle.py" "$WAV" || exit 1
export SOUND_DIR=$OUT/sound
# shellcheck disable=SC1091
. "$H/drive.sh"
names=(Off Standard Strong)
bad=0
for ns in ${NS:-0 1 2}; do
  "$H/sound.sh" stop 2>/dev/null
  "$H/prep.sh" > /dev/null
  "$H/sound.sh" start && "$H/sound.sh" mic mic1 "$WAV" || { echo "no sound server"; exit 1; }
  sleep 1
  data=$OUT/ns$ns
  rm -rf "$data"; mkdir -p "$data"
  echo "{\"ns\": $ns, \"name\": \"Native\"}" > "$data/settings.json"
  # the picture ends the stay: the app leaves the room and writes its lines about the rings and the whistle test
  start "$data" VOICEROOM_NO_TRAY=1 VOICEROOM_TEST_TONE=0 "$("$H/sound.sh" env)" VOICEROOM_WHISTLE_LOG=1 \
    VOICEROOM_AUTOJOIN="Main room|Native|mainpass" VOICEROOM_SHOT="$data/end.png" VOICEROOM_SHOT_AT="${SECONDS_IN:-35}" ${EXTRA:-} > /dev/null
  for _ in $(seq 1 $(( ${SECONDS_IN:-35} + 15 ))); do kill -0 "$(cat "$data/pid")" 2>/dev/null || break; sleep 1; done
  stop "$data"; "$H/sound.sh" stop
  heard=$(grep -a -c "a whistle begins, your own" "$data/app.log")
  echo "== noise filter ${names[$ns]}: $heard whistles heard"
  grep -a -E "sound processing|sound engine at|Strong noise|your ring:|whistle test on|rings:|sound arrived" "$data/app.log" | sed 's/^[0-9:.]* \[[A-Z]*\] /   /' | cut -c1-330
  if [ "$ns" != 2 ] && [ "$heard" -eq 0 ]; then bad=$((bad + 1)); fi
done
[ "$bad" -eq 0 ] && echo "whistles are heard with Off and Standard" || echo "FAIL: $bad setting(s) heard no whistle"
exit $((bad > 0))
