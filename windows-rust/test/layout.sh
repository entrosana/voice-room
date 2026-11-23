#!/bin/bash
# The layout check: the page's boxes (layout.js) against the native window's (VOICEROOM_BOXES) for the join
# card, the room, the open Options, the individual login, the account card and the private room's card, at
# the app's window size. Bench only. Needs the bench running
# (test/bench/setup.sh), Node with Playwright and Xvfb.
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
native() {   # native STATE [VAR=value ...]
  local state=$1; shift
  env -u WAYLAND_DISPLAY PULSE_SERVER=unix:/nonexistent ALSA_CONFIG_PATH=/nonexistent \
    VOICEROOM_SITE=http://localhost:8790 VOICEROOM_DATA="$OUT/data-$state" VOICEROOM_TEST_TONE=1 VOICEROOM_MULTI=1 VOICEROOM_NO_TRAY=1 \
    VOICEROOM_LIGHT=$([ "$look" = light ] && echo 1 || echo 0) VOICEROOM_BOXES="$OUT/native-$state.json" \
    VOICEROOM_SHOT="$OUT/native-$state.png" "$@" \
    timeout 60 xvfb-run -a -s "-screen 0 1400x1300x24" "$BIN" > "$OUT/native-$state.log" 2>&1
}
native join VOICEROOM_SHOT_AT=4
native room VOICEROOM_AUTOJOIN="Main room|Layout|mainpass" VOICEROOM_SHOT_AT=7
native options VOICEROOM_AUTOJOIN="Main room|Layout|mainpass" VOICEROOM_OPEN=options VOICEROOM_FAKE_MICS="Fake Default Audio Input|Fake Audio Input 1" VOICEROOM_SHOT_AT=7
native login VOICEROOM_OPEN=login VOICEROOM_SHOT_AT=4
native account VOICEROOM_LOGIN="Anna|annapw" VOICEROOM_OPEN=account VOICEROOM_SHOT_AT=5
native private VOICEROOM_LOGIN="Anna|annapw" VOICEROOM_OPEN=private VOICEROOM_HEIGHT=1100 VOICEROOM_SHOT_AT=6
python3 "$H/layoutcmp.py" "$OUT"
