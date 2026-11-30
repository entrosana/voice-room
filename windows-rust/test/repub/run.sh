#!/bin/bash
# How long listeners lose a voice when the talker republishes its microphone (the step "RED off" would need), on
# the bench: a throwaway LiveKit server (the VPS's version) in a container of its own, the page's LiveKit client in
# headless Chromium as talker and listener (repub.html, served by the site bench). No sound device: the talker's
# microphone is a tone file, Chromium's output is muted and cannot reach a sound server. Never the live rooms.
#   RB=<site bench folder> [DELAY=ms] test/repub/run.sh [BREAKS] [MAKES]
# DELAY: everything the server sends waits that long (netem in its own network namespace, helper image vr-netem:1),
# so talker and listener both get that much more round trip. Prints one line per republish and the medians (gaps.py).
set -uo pipefail
H=$(cd "$(dirname "$0")" && pwd)
RB=${RB:?the site bench folder (test/prep.sh)}
CT=vr-repub
cp "$H/repub.html" "$RB/www/repub.html"
docker rm -f $CT > /dev/null 2>&1
docker run -d --rm --name $CT livekit/livekit-server:v1.13.11 --dev --bind 0.0.0.0 > /dev/null || { echo "no LiveKit container"; exit 1; }
sleep 2
ip=$(docker inspect -f '{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}' $CT)
docker exec $CT /livekit-server --version
if [ -n "${DELAY:-}" ]; then
  docker run --rm --net container:$CT --cap-add NET_ADMIN --entrypoint tc vr-netem:1 qdisc add dev eth0 root netem delay "${DELAY}ms" \
    && echo "server link: +${DELAY} ms" || { echo "no netem"; docker rm -f $CT > /dev/null; exit 1; }
fi
room=repub-$RANDOM
tok() { python3 -I "$H/token.py" "$1" "$room"; }
OUTJ=${OUTJ:-$H/out.json}
env -u XDG_RUNTIME_DIR -u WAYLAND_DISPLAY -u PULSE_SERVER PULSE_SERVER=unix:/nonexistent ALSA_CONFIG_PATH=/nonexistent \
  NODE_PATH=~/browser-harness/node_modules timeout 300 node "$H/repub.js" "ws://$ip:7880" "$(tok talker)" "$(tok listener)" \
  "$RB/tone_440.wav" "${1:-10}" "${2:-4}" > "$OUTJ"
echo "node exit $?"
docker rm -f $CT > /dev/null 2>&1
python3 -I "$H/gaps.py" "$OUTJ"
