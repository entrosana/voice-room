#!/bin/bash
# A sound server of the test's own, with no hardware behind it: one output that goes nowhere, and microphones
# that are fed from sound files. For the tests of the real microphone path (micrun.sh). It listens on a socket
# under test/out/sound and touches no other sound server.
# Only for a container or a machine without sound: where a real sound server runs (e14's carries call audio)
# this script refuses.
#   sound.sh start              the server, with the output only (no microphone yet)
#   sound.sh mic NAME file.wav  a microphone of that name, fed from the file (48 kHz mono) in a loop
#   sound.sh unmic NAME         that microphone is unplugged
#   sound.sh out NAME           a second loudspeaker of that name (it goes nowhere either); unout NAME unplugs it
#   sound.sh playing            who plays into which loudspeaker
#   sound.sh stop               the server ends
#   sound.sh env                prints PULSE_SERVER=... for the program that is to use it
# Needs pulseaudio and pulseaudio-utils.
set -uo pipefail
H=$(cd "$(dirname "$0")" && pwd)
D=${SOUND_DIR:-$H/out/sound}
mkdir -p "$D/run"; chmod 700 "$D/run"
export XDG_RUNTIME_DIR=$D/run
export PULSE_SERVER=unix:$D/run/pulse/native
ours() { [ -f "$D/run/pulse/pid" ] && kill -0 "$(cat "$D/run/pulse/pid")" 2>/dev/null; }
case ${1:-} in
  start)
    if pgrep -x pipewire > /dev/null || { pgrep -x pulseaudio > /dev/null && ! ours; }; then
      echo "a real sound server runs on this machine: not here (use a container)"; exit 1
    fi
    pulseaudio --kill 2>/dev/null; sleep 0.3
    pulseaudio -n --daemonize=yes --exit-idle-time=-1 --disallow-exit --log-target="file:$D/pulse.log" \
      --load="module-native-protocol-unix socket=$D/run/pulse/native auth-anonymous=1" \
      --load="module-null-sink sink_name=out rate=48000 channels=2" || exit 1
    sleep 1; pactl info > /dev/null || { echo "the sound server did not start, see $D/pulse.log"; exit 1; }
    ;;
  mic)
    name=$2; wav=$3
    # a sink the file is played into, and a source that hands on what that sink hears: clocked, in real time
    { pactl load-module module-null-sink sink_name="${name}in" rate=48000 channels=1
      pactl load-module module-remap-source master="${name}in.monitor" source_name="$name" "source_properties=device.description=$name"; } > "$D/$name.modules"
    pactl set-default-sink out
    ( while pactl list short sinks | grep -q "${name}in"; do paplay --device="${name}in" "$wav" 2>/dev/null || break; done ) > /dev/null 2>&1 &
    echo $! > "$D/$name.feeder"
    ;;
  unmic)
    name=$2
    kill "$(cat "$D/$name.feeder" 2>/dev/null)" 2>/dev/null; pkill -f "paplay --device=${name}in" 2>/dev/null
    for m in $(tac "$D/$name.modules" 2>/dev/null); do pactl unload-module "$m"; done
    rm -f "$D/$name.modules" "$D/$name.feeder"
    ;;
  out)
    pactl load-module module-null-sink sink_name="$2" rate=48000 channels=2 "sink_properties=device.description=$2" > "$D/$2.sink"
    pactl set-default-sink out
    ;;
  unout)
    pactl unload-module "$(cat "$D/$2.sink" 2>/dev/null)"; rm -f "$D/$2.sink"
    ;;
  playing) pactl list short sink-inputs; pactl list short sinks ;;
  stop)
    pkill -f "paplay --device=" 2>/dev/null
    if ours; then   # and wait until it is gone: a start right after must not take it for a real one
      pid=$(cat "$D/run/pulse/pid")
      pulseaudio --kill
      for _ in $(seq 1 30); do kill -0 "$pid" 2>/dev/null || break; sleep 0.1; done
    fi
    ;;
  env) echo "PULSE_SERVER=$PULSE_SERVER" ;;
  recording) pactl list short source-outputs; pactl list short sources ;;   # who records from which microphone
  *) sed -n 2,13p "$0"; exit 2 ;;
esac
