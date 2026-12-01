#!/bin/bash
# The real microphone path, on the bench (never the live rooms) and on a sound server of the test's own
# (sound.sh: no hardware, never a machine's real sound server). What the page does and the app must do too:
#   1  joined on a computer without any sound device: in the room, the others see you as muted
#   2  a headset appears, "Enable microphone": the microphone is on without rejoining, the others hear you
#   3  another microphone appears: the list in Options shows it within a few seconds
#   4  picked there: the app records from it
#   5  a microphone that was unplugged a moment ago is picked: the old one stays, the page's sentence says so
# A web visitor (peer.js) is the witness for what the others see.
#   TALK=speech.wav test/micrun.sh      results in test/out/micrun/, exit 1 when a step fails
# TALK: any speech recording, 48 kHz mono 16 bit (not in git). BIN: the native program (default
# target/release/voiceroom). Needs the bench running (test/bench/setup.sh), Node with Playwright, Xvfb,
# xdotool, pulseaudio.
set -uo pipefail
H=$(cd "$(dirname "$0")" && pwd)
export OUT=${OUT:-$H/out}/micrun
export BIN=${BIN:-$H/../target/release/voiceroom}
: "${TALK:?set TALK to a speech recording (48 kHz mono wav)}"
rm -rf "$OUT"; mkdir -p "$OUT"
export SOUND_DIR=$OUT/sound
"$H/sound.sh" stop 2>/dev/null
"$H/prep.sh" > /dev/null
bad=0
ok() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; bad=$((bad + 1)); fi; }
log() { grep -a -c -- "$1" "$OUT/data/app.log" 2>/dev/null || true; }
waitlog() { for _ in $(seq 1 100); do [ "$(log "$1")" -gt 0 ] && return 0; sleep 0.1; done; return 1; }
(cd "$H" && NAME=Web MIC="$TALK" SECONDS=110 timeout 130 node peer.js > "$OUT/peer.out" 2>&1 &)
for _ in $(seq 1 60); do [ -f "$OUT/ready" ] && break; sleep 0.5; done
[ -f "$OUT/ready" ] || { echo "the web visitor did not get into the room:"; cat "$OUT/peer.out"; exit 1; }
# shellcheck disable=SC1091
. "$H/drive.sh"
# in a 470 x 880 window with two people in the room: "Enable microphone", Options, the microphone list and its lines
ENABLE="116 577"; OPTIONS="235 241"; LIST="235 327"; LINE3="235 422"; LINE4="235 452"

# 1: no sound server yet at the address the app is given
start "$OUT/data" VOICEROOM_NO_TRAY=1 VOICEROOM_TEST_TONE=0 "$("$H/sound.sh" env)" VOICEROOM_AUTOJOIN="Main room|Native|mainpass" > /dev/null
sleep 5; snap 1-no-device > /dev/null
ok "1 joined without a sound device, and says so" '[ "$(log "in the room without a microphone: No microphone found")" -gt 0 ]'

# 2: the sound server comes up with one microphone, as if a headset was plugged in
"$H/sound.sh" start && "$H/sound.sh" mic mic1 "$TALK"; sleep 1.5
# shellcheck disable=SC2086
click $ENABLE 4 > /dev/null; snap 2-enabled > /dev/null
ok "2 Enable microphone: on without rejoining" '[ "$(log "the microphone is on now")" -gt 0 ] && waitlog "the microphone delivers sound"'

# 3: a second microphone appears
"$H/sound.sh" mic mic2 "$TALK"
ok "3 the list in Options follows a microphone plugged in" 'waitlog "microphones now: .*mic2"'

# 4: picked in Options
# shellcheck disable=SC2086
{ click $OPTIONS 1; click $LIST 1; click $LINE3 2.5; } > /dev/null; snap 4-on-mic2 > /dev/null
src=$("$H/sound.sh" recording | awk '$2 == "mic2" { print $1 }')
ok "4 picked there: the app records from it" '[ -n "$src" ] && "$H/sound.sh" recording | awk -v s="$src" "\$2 == s && \$4 == \"protocol-native.c\" { f = 1 } END { exit !f }"'

# 5: a third one appears, is unplugged right after the list's look and picked all the same
"$H/sound.sh" mic mic3 "$TALK"
waitlog "microphones now: .*mic3"
# shellcheck disable=SC2086
{ click $LIST 0.6; "$H/sound.sh" unmic mic3; click $LINE4 1.5; } > /dev/null; snap 5-stale > /dev/null
ok "5 an unplugged microphone picked: the old one stays" '[ "$(log "microphone switch: None")" -gt 0 ] && "$H/sound.sh" recording | awk -v s="$src" "\$2 == s && \$4 == \"protocol-native.c\" { f = 1 } END { exit !f }"'

touch "$OUT/stop"; sleep 2.5; stop "$OUT/data"; "$H/sound.sh" stop
ok "the others saw: muted first, then heard" 'awk "/Native muted/ { m = 1 } m && /Native speaking/ { f = 1 } END { exit !f }" "$OUT/web-people.log"'
echo "what the web visitor saw: $OUT/web-people.log; pictures: $OUT/*.png"
[ "$bad" -eq 0 ] && echo "all steps passed" || echo "$bad step(s) failed"
exit $((bad > 0))
