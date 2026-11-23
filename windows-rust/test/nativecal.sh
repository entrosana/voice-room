#!/bin/bash
# The native app's five test rings at 1x and 2x, as pictures.
S=/tmp/claude-1000/-home-g2thek-sygnif/1a39dc60-80e9-4730-8a06-47bd8995ea61/scratchpad
for sc in 1 2; do
  env -u XDG_RUNTIME_DIR -u WAYLAND_DISPLAY PULSE_SERVER=unix:/nonexistent ALSA_CONFIG_PATH=/nonexistent VOICEROOM_SITE=http://127.0.0.1:9 VOICEROOM_DATA=$S/ringcmp/dcal VOICEROOM_TEST_TONE=1 VOICEROOM_NO_TRAY=1 VOICEROOM_MULTI=1 \
    VOICEROOM_RING_TEST=1 VOICEROOM_SCALE=$sc VOICEROOM_SHOT=$S/ringcmp/calib-native-${sc}x.png VOICEROOM_SHOT_AT=1.2 timeout 30 xvfb-run -a -s "-screen 0 1000x400x24" ${BIN:-/home/g2thek/voice-metanet/windows-rust/target/debug/voiceroom} >/dev/null 2>&1
done
