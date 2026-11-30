#!/bin/bash
# The layout check: the page's boxes (layout.js) against the native window's (VOICEROOM_BOXES) for the join
# card (also with a copied link's message), the room (also joined without a microphone), the open Options,
# the individual login, the account card and the private room's card, at the app's window size. Bench only.
# Needs the bench running (test/bench/setup.sh), Node with Playwright, Xvfb and xdotool.
#   test/layout.sh [dark|light]      results in test/out/layout-<look>/, exit 1 when a part is over 1 px off
set -uo pipefail
H=$(cd "$(dirname "$0")" && pwd)
look=${1:-dark}
OUT=${OUT:-$H/out}/layout-$look
BIN=${BIN:-$H/../target/release/voiceroom}
rm -rf "$OUT"; mkdir -p "$OUT"
"$H/prep.sh" > /dev/null
(cd "$H" && OUT="$OUT" LOOK=$look node layout.js) || exit 1
"$H/prep.sh" > /dev/null   # the page's visitor is gone again: the window is alone in the room, as the page was
# One state of the window: started on a display of its own, the pointer taken out of the window (no part in
# its hover colours; it can only be moved once the window is there), a picture and the boxes written by the
# app itself. With AT="x y" the window is clicked there first.
#   native STATE [VAR=value ...]
native() {
  local state=$1; shift
  native_once "$state" "$@"
  # a display that did not come up in time: once more
  [ -f "$OUT/native-$state.png" ] || { sleep 1; native_once "$state" "$@"; }
}
native_once() {
  local state=$1; shift
  # shellcheck disable=SC2016
  env -u WAYLAND_DISPLAY PULSE_SERVER=unix:/nonexistent ALSA_CONFIG_PATH=/nonexistent \
    VOICEROOM_SITE=http://localhost:8790 VOICEROOM_DATA="$OUT/data-$state" VOICEROOM_TEST_TONE=1 VOICEROOM_MULTI=1 VOICEROOM_NO_TRAY=1 \
    VOICEROOM_LIGHT=$([ "$look" = light ] && echo 1 || echo 0) VOICEROOM_BOXES="$OUT/native-$state.json" \
    VOICEROOM_SHOT="$OUT/native-$state.png" "$@" \
    timeout 60 xvfb-run -a -s "-screen 0 1400x1300x24" bash -c '
      "$0" > "$1" 2>&1 &
      for _ in $(seq 1 40); do w=$(xdotool search --name "Voice Room" 2>/dev/null | head -1); [ -n "$w" ] && break; sleep 0.25; done
      if [ -n "$2" ]; then
        sleep 2.5; eval "$(xdotool getwindowgeometry --shell "$w")"
        xdotool mousemove $((X + $2)) $((Y + $3)); sleep 0.2; xdotool click 1; sleep 0.3
      fi
      xdotool mousemove 2 2
      wait' "$BIN" "$OUT/native-$state.log" ${AT:-}
}
# the same after one click on a part of the window (where an earlier state's file has it):
# native_click STATE FROM_STATE PART [VAR=value ...]
native_click() {
  local state=$1 from=$2 part=$3; shift 3
  local at
  at=$(python3 -c "import json,sys; b=[x for x in json.load(open(sys.argv[1])) if x['name']==sys.argv[2]][0]; print(int(b['x']+b['w']/2), int(b['y']+b['h']/2))" "$OUT/native-$from.json" "$part") || return 1
  AT="$at" native "$state" "$@"
}
native join VOICEROOM_SHOT_AT=4
native_click copied join .linkbtn VOICEROOM_SHOT_AT=6
native room VOICEROOM_AUTOJOIN="Main room|Layout|mainpass" VOICEROOM_SHOT_AT=7
native options VOICEROOM_AUTOJOIN="Main room|Layout|mainpass" VOICEROOM_OPEN=options VOICEROOM_FAKE_MICS="Fake Default Audio Input|Fake Audio Input 1" VOICEROOM_FAKE_OUTS="Fake Audio Output 1|Fake Audio Output 2" VOICEROOM_SHOT_AT=7
native login VOICEROOM_OPEN=login VOICEROOM_SHOT_AT=4
native account VOICEROOM_LOGIN="Anna|annapw" VOICEROOM_OPEN=account VOICEROOM_SHOT_AT=5
native private VOICEROOM_LOGIN="Anna|annapw" VOICEROOM_OPEN=private VOICEROOM_HEIGHT=1100 VOICEROOM_SHOT_AT=6
native nomic VOICEROOM_AUTOJOIN="Main room|Layout|mainpass" VOICEROOM_TEST_NO_MIC=9 VOICEROOM_SHOT_AT=7
python3 "$H/layoutcmp.py" "$OUT"
