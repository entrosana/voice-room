#!/bin/bash
# The volume above 50 % and the limiter (0.6.10) on the bench, never the live rooms. A guest (the console
# tool, Linux build) sends a steady 440 Hz tone at a chosen peak into the main room; the native app listens
# there at a chosen volume and logs once a second what it would play (VOICEROOM_PLAYOUT_LOG).
# No sound device anywhere: the app's own microphone is its test tone, the guest's is a tone, Wine runs
# without a sound driver, and neither program can reach a sound server.
#
#   test/playout.sh linux|wine VOLUME PEAK_DBFS [name]
#
# Prints the app's line saying at what rate the sound to be played comes through, then its playout lines
# from the 4th on (by then the tone has arrived and the volume has settled). Results in test/out/playout-<name>/.
# Before it: test/prep.sh (with RB for a bench elsewhere). BIN: the Linux app (default target/release/voiceroom),
# WEXE: the Windows app (default the release build), CLI: the console tool (default target/release/voiceroom-cli).
# SECONDS_: how long the app listens (default 12).
set -uo pipefail
H=$(cd "$(dirname "$0")" && pwd)
mode=${1:?linux or wine}; volume=${2:?volume 0 to 100}; peak=${3:?the peak of the guest tone in dBFS}
name=${4:-$mode-$volume-$peak}
OUT=${OUT:-$H/out}/playout-$name
BIN=${BIN:-$H/../target/release/voiceroom}
CLI=${CLI:-$H/../target/release/voiceroom-cli}
SECONDS_=${SECONDS_:-12}
rm -rf "$OUT"; mkdir -p "$OUT/data"
tag=$RANDOM   # names of their own: one from a run before may still be in the room
printf '{"volume": %d}\n' "$volume" > "$OUT/data/settings.json"
# the guest, in the room for longer than the app listens
env -u XDG_RUNTIME_DIR -u WAYLAND_DISPLAY PULSE_SERVER=unix:/nonexistent ALSA_CONFIG_PATH=/nonexistent \
  "$CLI" join --site http://localhost:8790 --name "Tone$tag" --password mainpass --mic "tone:440:$peak" \
  --seconds $((SECONDS_ + 30)) > "$OUT/guest.out" 2>&1 &
guest=$!
sleep 4
. "$H/drive.sh"   # its pictures and logs go to $OUT, this run's folder
if [ "$mode" = wine ]; then
  startw data VOICEROOM_NO_TRAY=1 VOICEROOM_PLAYOUT_LOG=1 VOICEROOM_AUTOJOIN="Main room|Listen$tag|mainpass" > /dev/null
else
  start "$OUT/data" VOICEROOM_NO_TRAY=1 VOICEROOM_PLAYOUT_LOG=1 VOICEROOM_AUTOJOIN="Main room|Listen$tag|mainpass" > /dev/null
fi
sleep "$SECONDS_"
stop "$OUT/data"
if [ "$mode" = wine ]; then
  # Wine runs the app as a process of its own, which outlives the launcher that stop ends: find it by this
  # run's name (only this user's processes can be read)
  for p in /proc/[0-9]*; do
    tr '\0' '\n' < "$p/environ" 2>/dev/null | grep -qxF "VOICEROOM_AUTOJOIN=Main room|Listen$tag|mainpass" && kill "${p#/proc/}" 2>/dev/null
  done
fi
kill "$guest" 2>/dev/null; wait "$guest" 2>/dev/null
grep -a 'microphone on' "$OUT/guest.out" | head -1
grep -a 'the sound to be played comes through' "$OUT/data/app.log" | sed -E 's/^.*(the sound to be played)/\1/' | head -3
grep -a 'playout level:' "$OUT/data/app.log" | sed -E 's/^.*(playout level:)/\1/' | tail -n +4
