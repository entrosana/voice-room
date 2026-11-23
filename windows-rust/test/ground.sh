#!/bin/bash
# The ground check: the page's bare ground as a browser paints it (ground.js) against the native app's
# (VOICEROOM_GROUND_TEST), pixel by pixel, at 1x and 2x, in the dark and the light look. No site, no room,
# no sound device.
#   test/ground.sh      results in test/out/ground/, exit 1 when a picture is further off than groundcmp.py allows
# Needs Node with Playwright and xvfb-run. BIN: the native program (default target/release/voiceroom).
set -uo pipefail
H=$(cd "$(dirname "$0")" && pwd)
OUT=${OUT:-$H/out}/ground
BIN=${BIN:-$H/../target/release/voiceroom}
rm -rf "$OUT"; mkdir -p "$OUT"
(cd "$H" && OUT="$OUT" node ground.js) || exit 1
for look in dark light; do
  for sc in 1 2; do
    env -u XDG_RUNTIME_DIR -u WAYLAND_DISPLAY PULSE_SERVER=unix:/nonexistent ALSA_CONFIG_PATH=/nonexistent \
      VOICEROOM_SITE=http://127.0.0.1:9 VOICEROOM_DATA="$OUT/data" VOICEROOM_TEST_TONE=1 VOICEROOM_NO_TRAY=1 VOICEROOM_MULTI=1 \
      VOICEROOM_GROUND_TEST=1 VOICEROOM_SCALE=$sc VOICEROOM_LIGHT=$([ "$look" = light ] && echo 1 || echo 0) \
      VOICEROOM_SHOT="$OUT/native-$look-${sc}x.png" VOICEROOM_SHOT_AT=1.2 \
      timeout 40 xvfb-run -a -s "-screen 0 2200x2000x24" "$BIN" > "$OUT/native-$look-${sc}x.log" 2>&1
  done
done
python3 "$H/groundcmp.py" "$OUT"
