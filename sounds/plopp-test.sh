#!/bin/bash
# Plop test of the debug app on e14's emulator against a throwaway LiveKit dev server in docker
# (same pieces as android/test/smoke.sh; never touches the live room, LiveKit Cloud or Metanet).
# The app joins room "apptest" first; then a headless Chromium peer joins and leaves again.
# Expected in the app log: "sound: joined", then "sound: left".
set -uo pipefail
t=/home/g2thek/voice-metanet/android/test; apk=/home/g2thek/voice-metanet/android/app/build/outputs/apk/debug/app-debug.apk
dev=emulator-5554; ADB=/home/g2thek/Android/Sdk/platform-tools/adb
out=$(mktemp -d /tmp/vr-plopp.XXXXXX)
web=""; peer=""
cleanup() {
  [ -n "$peer" ] && kill "$peer" 2>/dev/null; [ -n "$web" ] && kill "$web" 2>/dev/null
  docker stop vr-sndtest >/dev/null 2>&1 || true
  echo "files: $out"
}
trap cleanup EXIT
docker run -d --rm --name vr-sndtest livekit/livekit-server:latest --dev --bind 0.0.0.0 >/dev/null
ip=$(docker inspect -f '{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}' vr-sndtest)
python3 -I "$t/mint.py" "$out/tokens.json"; python3 -I "$t/voice-wav.py" "$out/voice.wav"
tok() { python3 -I -c "import json,sys;print(json.load(open(sys.argv[1]))[sys.argv[2]])" "$out/tokens.json" "$1"; }
cp "$t/peer.html" "$out/index.html"; cp ~/sygnif/livekit/web/livekit-client.umd.js "$out/"
(cd "$out" && exec python3 -u -m http.server 0 --bind 127.0.0.1 > "$out/http.log" 2>&1) & web=$!
sleep 1.5; port=$(grep -oE "port [0-9]+" "$out/http.log" | head -1 | cut -d' ' -f2)
$ADB -s $dev install -r "$apk" >/dev/null && echo "installed"
$ADB -s $dev shell pm grant com.entrosana.voiceroom android.permission.RECORD_AUDIO
$ADB -s $dev logcat -c
$ADB -s $dev shell am start -n com.entrosana.voiceroom/.DebugJoinActivity --es lk_url "ws://$ip:7880" --es lk_token "$(tok app)" >/dev/null
sleep 10
$ADB -s $dev exec-out screencap -p > "$out/in-room-alone.png"
echo "peer joins"
(cd /home/g2thek/browser-harness && PEER_WAV="$out/voice.wav" NODE_PATH=/home/g2thek/browser-harness/node_modules node "$t/peer.js" "http://127.0.0.1:$port/index.html?url=ws://$ip:7880&token=$(tok peer)" 12000 > "$out/peer.log" 2>&1) & peer=$!
sleep 8
$ADB -s $dev exec-out screencap -p > "$out/in-room-two.png"
wait "$peer"; peer=""; echo "peer left at $(date +%T)"
for i in $(seq 1 45); do $ADB -s $dev logcat -d -s VoiceRoom:* | grep -q "sound: left" && break; sleep 1; done; echo "waited ${i}s"
echo "--- app log"; $ADB -s $dev logcat -d -s VoiceRoom:* | grep -E "sound:|e2ee|Disconnected|error" | head -20
$ADB -s $dev shell am force-stop com.entrosana.voiceroom
