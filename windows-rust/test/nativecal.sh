#!/bin/bash
# The native app's five test rings at 1x and 2x, as pictures: $OUT/calib-native-1x.png and -2x.png.
# OUT defaults to test/out, BIN to the debug build. Then calib.js draws the web's (same OUT) and calcmp.py
# compares the two. Needs xvfb-run; touches no sound device.
H=$(cd "$(dirname "$0")" && pwd); OUT=${OUT:-$H/out}; mkdir -p "$OUT"
for sc in 1 2; do
  env -u XDG_RUNTIME_DIR -u WAYLAND_DISPLAY PULSE_SERVER=unix:/nonexistent ALSA_CONFIG_PATH=/nonexistent VOICEROOM_SITE=http://127.0.0.1:9 VOICEROOM_DATA="$OUT/dcal" VOICEROOM_TEST_TONE=1 VOICEROOM_NO_TRAY=1 VOICEROOM_MULTI=1 \
    VOICEROOM_RING_TEST=1 VOICEROOM_SCALE=$sc VOICEROOM_SHOT="$OUT/calib-native-${sc}x.png" VOICEROOM_SHOT_AT=1.2 timeout 30 xvfb-run -a -s "-screen 0 1000x400x24" "${BIN:-$H/../target/debug/voiceroom}" >/dev/null 2>&1
done
