# Drives the native app's real window on a virtual display (clicks, typing, pictures), against the bench.
# Source it; then: start [VAR=value...], click X Y, typ "text", key Return, snap name, stop.
S=/tmp/claude-1000/-home-g2thek-sygnif/1a39dc60-80e9-4730-8a06-47bd8995ea61/scratchpad
D=$S/drive
export DISPLAY=:97
BIN=${BIN:-/home/g2thek/voice-metanet/windows-rust/target/debug/voiceroom}
xvfb() { [ -S /tmp/.X11-unix/X97 ] || { (Xvfb :97 -screen 0 1400x1100x24 -nolisten tcp >"$D/xvfb.log" 2>&1 & echo $! > "$D/xvfb.pid"); sleep 1.5; }; }
start() {   # start DATA_DIR [VAR=value ...]
  xvfb
  local data=$1; shift
  mkdir -p "$data"
  env -u XDG_RUNTIME_DIR -u WAYLAND_DISPLAY PULSE_SERVER=unix:/nonexistent ALSA_CONFIG_PATH=/nonexistent \
    VOICEROOM_SITE=http://localhost:8790 VOICEROOM_DATA="$data" VOICEROOM_TEST_TONE=1 VOICEROOM_MULTI=1 "$@" \
    "$BIN" > "$data/app.log" 2>&1 &
  echo $! > "$data/pid"
  for i in $(seq 1 40); do WID=$(xdotool search --name "Voice Room" 2>/dev/null | head -1); [ -n "$WID" ] && break; sleep 0.25; done
  sleep 1.5
  eval "$(xdotool getwindowgeometry --shell $WID)"; WX=$X; WY=$Y
  xdotool windowfocus $WID 2>/dev/null
  echo "window $WID at $WX,$WY ${WIDTH}x${HEIGHT}"
}
click() { xdotool mousemove $((WX + $1)) $((WY + $2)); sleep 0.15; xdotool click 1; sleep ${3:-0.5}; }
typ() { xdotool type --delay 25 -- "$1"; sleep 0.3; }
key() { xdotool key "$1"; sleep ${2:-0.5}; }
snap() { import -window $WID "$D/$1.png" 2>/dev/null; echo "snap $1"; }
stop() { kill $(cat "$1/pid") 2>/dev/null; sleep 0.5; }
# the Windows program under Wine on the same virtual display (no sound driver): startw DATA_NAME [VAR=value ...]
WEXE=/home/g2thek/voice-metanet/windows-rust/target/x86_64-pc-windows-msvc/release/voiceroom.exe
startw() {
  xvfb
  local data=$1; shift
  mkdir -p "$D/$data"
  (cd "$D" && env VOICEROOM_SITE=http://localhost:8790 VOICEROOM_DATA="$data" VOICEROOM_TEST_TONE=1 "$@" \
    "$HOME/rust-toolchain/bin/wine-vr-x" "$WEXE" > "$D/$data/app.log" 2>&1 &
    echo $! > "$D/$data/pid")
  for i in $(seq 1 80); do WID=$(xdotool search --name "Voice Room 0" 2>/dev/null | head -1); [ -n "$WID" ] && break; sleep 0.5; done
  sleep 2
  eval "$(xdotool getwindowgeometry --shell $WID)"; WX=$X; WY=$Y
  xdotool windowfocus $WID 2>/dev/null
  echo "window $WID at $WX,$WY ${WIDTH}x${HEIGHT}"
}
