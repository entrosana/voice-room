#!/bin/bash
# The loudspeaker choice with real sound devices, on the bench (never the live rooms) and on a sound server of
# the test's own (sound.sh: two loudspeakers that go nowhere, no hardware). A web visitor talks in the room,
# so the app has something to play. What must happen:
#   1  joined: the app plays through the system's own loudspeaker
#   2  Options lists the loudspeakers; the second one picked: the app's sound goes there, at once
#   3  that one is unplugged: within a few seconds the system's own takes over
#   4  it is plugged in again and picked, the app is left and started again: it plays there from the start
# Where the app's sound goes is read from the sound server itself (which program plays into which loudspeaker).
#   TALK=speech.wav test/outrun.sh      results in test/out/outrun/, exit 1 when a step fails
# Needs the bench running (test/bench/setup.sh), Node with Playwright, Xvfb, xdotool, pulseaudio.
set -uo pipefail
H=$(cd "$(dirname "$0")" && pwd)
export OUT=${OUT:-$H/out}/outrun
export BIN=${BIN:-$H/../target/release/voiceroom}
: "${TALK:?set TALK to a speech recording (48 kHz mono wav)}"
rm -rf "$OUT"; mkdir -p "$OUT"
export SOUND_DIR=$OUT/sound
"$H/sound.sh" stop 2>/dev/null
"$H/prep.sh" > /dev/null
bad=0
ok() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; bad=$((bad + 1)); fi; }
log() { grep -a -c -- "$1" "$OUT/data/app.log" 2>/dev/null || true; }
waitlog() { for _ in $(seq 1 "${2:-100}"); do [ "$(log "$1")" -gt 0 ] && return 0; sleep 0.1; done; return 1; }
# The loudspeaker (its name) the app plays into right now. The sound server lists who plays into which one
# (number of the playing, number of the loudspeaker, ...) and then the loudspeakers (number, name, ...); the
# one playing that does not go into a microphone's feeding sink ("...in") is the app's.
sinkname() {
  "$H/sound.sh" playing | awk '
    $2 ~ /^[0-9]+$/ { into[$1] = $2; next }      # a playing, and the number of the loudspeaker it goes into
    { name[$1] = $2 }                             # a loudspeaker and its name
    END { for (i in into) if (name[into[i]] !~ /in$/) print name[into[i]] }' | tail -1
}
onto() { for _ in $(seq 1 60); do [ "$(sinkname)" = "$1" ] && return 0; sleep 0.1; done; return 1; }

"$H/sound.sh" start && "$H/sound.sh" mic mic1 "$TALK" && "$H/sound.sh" out out2 || { echo "no sound server"; exit 1; }
(cd "$H" && NAME=Web MIC="$TALK" SECONDS=110 timeout 130 node peer.js > "$OUT/peer.out" 2>&1 &)
for _ in $(seq 1 60); do [ -f "$OUT/ready" ] && break; sleep 0.5; done
[ -f "$OUT/ready" ] || { echo "the web visitor did not get into the room:"; cat "$OUT/peer.out"; exit 1; }
# shellcheck disable=SC1091
. "$H/drive.sh"
# in a 470 x 880 window with two people in the room: Options, the loudspeaker list and its lines
# ("Default", the sound server's "default: ...", its two own loudspeakers, then out2: the fifth line)
OPTIONS=${OPTIONS_AT:-"235 241"}; LIST=${LIST_AT:-"235 397"}; LINE_AT=${LINE_AT:-"235 554"}

start "$OUT/data" VOICEROOM_NO_TRAY=1 VOICEROOM_TEST_TONE=0 "$("$H/sound.sh" env)" VOICEROOM_AUTOJOIN="Main room|Native|mainpass" > /dev/null
waitlog "loudspeakers: "; sleep 4
"$H/sound.sh" playing > "$OUT/1-playing.txt"
ok "1 joined: the app plays through the system's own loudspeaker" 'onto out'
# shellcheck disable=SC2086
{ click $OPTIONS 1; snap 2-options; click $LIST 1; snap 2-list; } > /dev/null
ok "2 Options lists the loudspeakers" '[ "$(log "loudspeakers: .*out2")" -gt 0 ]'
if true; then
  # shellcheck disable=SC2086
  click $LINE_AT 2 > /dev/null; snap 2-picked > /dev/null
  ok "2 the second loudspeaker picked: the app's sound goes there" 'onto out2'
  "$H/sound.sh" unout out2
  ok "3 unplugged: the system's own takes over" 'waitlog "the chosen loudspeaker is gone: the system.s own takes over" 80 && onto out'
  "$H/sound.sh" out out2; sleep 4
  # shellcheck disable=SC2086
  { click $LIST 1; click $LINE_AT 2; } > /dev/null
  ok "4 plugged in again and picked again" 'onto out2'
  stop "$OUT/data"; sleep 1
  start "$OUT/data" VOICEROOM_NO_TRAY=1 VOICEROOM_TEST_TONE=0 "$("$H/sound.sh" env)" VOICEROOM_AUTOJOIN="Main room|Native|mainpass" > /dev/null
  ok "4 started again: it plays there from the start" 'waitlog "playing through the chosen loudspeaker" 150 && sleep 3 && onto out2'
fi
touch "$OUT/stop"; sleep 2.5; stop "$OUT/data"; "$H/sound.sh" stop
[ "$bad" -eq 0 ] && echo "all steps passed" || echo "$bad step(s) failed"
exit $((bad > 0))
