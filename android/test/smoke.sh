#!/bin/bash
# Smoke test of the native app on e14's emulator against a throwaway LiveKit
# dev server in docker. Never touches the live room, LiveKit Cloud or Metanet.
# Builds a debug x86_64 APK, joins room "apptest" through the debug-only
# DebugJoinActivity while a headless Chromium peer talks, takes screenshots,
# taps Mute twice and Leave, then removes everything again (container, peer,
# debug app). Usage: test/smoke.sh [emulator-serial]   (default emulator-5554)
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); app=$(dirname "$here"); dev=${1:-emulator-5554}
out=$(mktemp -d /tmp/vr-smoke.XXXXXX); export PATH="$PATH:$HOME/android-toolchain/sdk/platform-tools"
peer=""; web=""
cleanup() {
  [ -n "$peer" ] && kill "$peer" 2>/dev/null; [ -n "$web" ] && kill "$web" 2>/dev/null
  docker stop vr-apptest >/dev/null 2>&1 || true
  adb -s "$dev" uninstall com.entrosana.voiceroom >/dev/null 2>&1 || true
  echo "screenshots and logs: $out"
}
trap cleanup EXIT
"$app/build.sh" --debug-x86
docker run -d --rm --name vr-apptest livekit/livekit-server:latest --dev --bind 0.0.0.0 >/dev/null
ip=$(docker inspect -f '{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}' vr-apptest)
python3 "$here/mint.py" "$out/tokens.json"; python3 "$here/voice-wav.py" "$out/voice.wav"
tok() { python3 -c "import json,sys;print(json.load(open(sys.argv[1]))[sys.argv[2]])" "$out/tokens.json" "$1"; }
cp "$here/peer.html" "$out/index.html"; cp ~/sygnif/livekit/web/livekit-client.umd.js "$out/"
(cd "$out" && exec python3 -u -m http.server 0 --bind 127.0.0.1 > "$out/http.log" 2>&1) & web=$!
sleep 1.5; port=$(grep -oE "port [0-9]+" "$out/http.log" | head -1 | cut -d' ' -f2)
PEER_WAV="$out/voice.wav" node "$here/peer.js" "http://127.0.0.1:$port/index.html?url=ws://$ip:7880&token=$(tok peer)" 120000 > "$out/peer.log" 2>&1 & peer=$!
adb -s "$dev" install -r "$app/app/build/outputs/apk/debug/app-debug.apk" >/dev/null
adb -s "$dev" shell pm grant com.entrosana.voiceroom android.permission.RECORD_AUDIO
adb -s "$dev" logcat -c
adb -s "$dev" shell am start -n com.entrosana.voiceroom/.DebugJoinActivity --es lk_url "ws://$ip:7880" --es lk_token "$(tok app)" >/dev/null
sleep 10
for i in 1 2 3 4; do adb -s "$dev" exec-out screencap -p > "$out/room-$i.png"; sleep 0.5; done
adb -s "$dev" shell uiautomator dump /sdcard/vr-ui.xml >/dev/null; adb -s "$dev" pull /sdcard/vr-ui.xml "$out/ui.xml" >/dev/null; adb -s "$dev" shell rm -f /sdcard/vr-ui.xml
at() { python3 -c "import re,sys;m=re.search(r'id/'+sys.argv[2]+r'\"[^>]*bounds=\"\[(\d+),(\d+)\]\[(\d+),(\d+)\]\"',open(sys.argv[1]).read());a,b,c,d=map(int,m.groups());print((a+c)//2,(b+d)//2)" "$out/ui.xml" "$1"; }
adb -s "$dev" shell input tap $(at muteBtn); sleep 3; adb -s "$dev" exec-out screencap -p > "$out/muted.png"
adb -s "$dev" shell input tap $(at muteBtn); sleep 2
adb -s "$dev" shell input tap $(at qHigh); sleep 2; adb -s "$dev" shell input tap $(at qStandard); sleep 2
adb -s "$dev" shell input tap $(at leaveBtn); sleep 3
echo "--- app log"; adb -s "$dev" logcat -d -s VoiceRoom:* | grep VoiceRoom || true
echo "--- peer saw"; grep -E "subscribed|muted|unmuted|remote left|remote android" "$out/peer.log" | tail -8
