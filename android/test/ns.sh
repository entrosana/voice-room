#!/bin/bash
# Noise suppression and volume (2.9) on e14's emulator against a throwaway LiveKit dev server in docker.
# Never the live room, LiveKit Cloud or Metanet. The app's debug fake microphone plays pink noise (a fan),
# later the voice over that noise; a headless Chromium listener (ns-peer.html) logs how loud the app
# arrives, every second. The buttons are tapped on the real screen:
#   noise:       Standard, Off, Strong, Standard           (the fan should vanish with Strong only)
#   voice+noise: Standard, Strong                          (the voice should stay)
#   volume:      0 %, 100 %, 50 % with the listener's voice measured inside the app (DebugHooks stats)
#   speech:      real speech over noise (NS_SPEECH, a 48 kHz wav), Standard vs Strong
# Prints a per-phase table and the app's log lines. Usage: test/ns.sh [emulator-serial] (default emulator-5554)
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); app=$(dirname "$here"); dev=${1:-emulator-5554}
out=$(mktemp -d /tmp/vr-ns.XXXXXX); export PATH="$PATH:$HOME/android-toolchain/sdk/platform-tools"
peer=""; web=""
cleanup() {
  [ -n "$peer" ] && kill "$peer" 2>/dev/null; [ -n "$web" ] && kill "$web" 2>/dev/null
  docker stop vr-nstest >/dev/null 2>&1 || true
  adb -s "$dev" uninstall com.entrosana.voiceroom >/dev/null 2>&1 || true
  echo "screenshots, logs and phases: $out"
}
trap cleanup EXIT
"$app/build.sh" --debug-x86
docker run -d --rm --name vr-nstest livekit/livekit-server:latest --dev --bind 0.0.0.0 >/dev/null
ip=$(docker inspect -f '{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}' vr-nstest)
python3 "$here/mint.py" "$out/tokens.json"; python3 "$here/voice-wav.py" "$out/voice.wav"
tok() { python3 -c "import json,sys;print(json.load(open(sys.argv[1]))[sys.argv[2]])" "$out/tokens.json" "$1"; }
cp "$here/ns-peer.html" "$out/index.html"; cp ~/sygnif/livekit/web/livekit-client.umd.js "$out/"
(cd "$out" && exec python3 -u -m http.server 0 --bind 127.0.0.1 > "$out/http.log" 2>&1) & web=$!
sleep 1.5; port=$(grep -oE "port [0-9]+" "$out/http.log" | head -1 | cut -d' ' -f2)
PEER_WAV="$out/voice.wav" node "$here/peer.js" "http://127.0.0.1:$port/index.html?url=ws://$ip:7880&token=$(tok peer)" 300000 > "$out/peer.log" 2>&1 & peer=$!
adb -s "$dev" install -r "$app/app/build/outputs/apk/debug/app-debug.apk" >/dev/null 2>&1 \
  || { adb -s "$dev" uninstall com.entrosana.voiceroom >/dev/null 2>&1 || true; adb -s "$dev" install "$app/app/build/outputs/apk/debug/app-debug.apk" >/dev/null; }
adb -s "$dev" shell pm grant com.entrosana.voiceroom android.permission.RECORD_AUDIO
adb -s "$dev" logcat -c
mark() { echo "$(date -u +%T) $1" >> "$out/phases"; }   # UTC, like the listener's log and logcat -v UTC
read -r W H < <(adb -s "$dev" shell wm size | grep -oE "[0-9]+x[0-9]+" | tail -1 | tr x " ")
dump() {
  adb -s "$dev" shell uiautomator dump /sdcard/vr-ui.xml >/dev/null; adb -s "$dev" pull /sdcard/vr-ui.xml "$out/ui.xml" >/dev/null
  adb -s "$dev" shell rm -f /sdcard/vr-ui.xml
}
down() { adb -s "$dev" shell input swipe $((W / 2)) $((H * 3 / 4)) $((W / 2)) $((H * 3 / 10)) 300; sleep 1; dump; }   # to the settings under Mute/Leave
up() { adb -s "$dev" shell input swipe $((W / 2)) $((H * 3 / 10)) $((W / 2)) $((H * 3 / 4)) 300; sleep 1; dump; }
join() {   # $1 = fake sound, $2 = noise suppression before joining; -S: a fresh app (MainActivity is singleTask)
  adb -s "$dev" shell am start -S -n com.entrosana.voiceroom/.DebugJoinActivity --es lk_url "ws://$ip:7880" --es lk_token "$(tok app)" \
    --es fake_sound "$1" --es ns "$2" >/dev/null
  sleep 12
  down
}
leave() { up; tap leaveBtn; sleep 4; }
box() { python3 -c "import re,sys;m=re.search(r'id/'+sys.argv[2]+r'\"[^>]*bounds=\"\[(\d+),(\d+)\]\[(\d+),(\d+)\]\"',open(sys.argv[1]).read());print(*m.groups())" "$out/ui.xml" "$1"; }
tap() { read -r a b c d < <(box "$1"); adb -s "$dev" shell input tap $(((a + c) / 2)) $(((b + d) / 2)); }
tapvol() { read -r a b c d < <(box volBar); adb -s "$dev" shell input tap $((a + 20 + (c - a - 40) * $1 / 100)) $(((b + d) / 2)); }
shot() { adb -s "$dev" exec-out screencap -p > "$out/$1.png"; }

join noise standard
mark noise-standard; sleep 10
tap nsOff; mark noise-off; sleep 10
tap nsStrong; mark noise-strong; sleep 10; shot strong
tap nsStandard; mark noise-standard-again; sleep 10
leave
join mix standard
mark voice-standard; sleep 12
tap nsStrong; mark voice-strong; sleep 12
dump
tapvol 0; mark vol-0; sleep 10
tapvol 100; mark vol-100; sleep 10; shot volume-100
tapvol 50; mark vol-50; sleep 10
# real speech over noise (48 kHz mono; default: the web bench's Piper sentence), Standard vs Strong
SPEECH=${NS_SPEECH:-/tmp/claude-1000/-home-g2thek-sygnif/1a39dc60-80e9-4730-8a06-47bd8995ea61/scratchpad/nsbench/speechnoise.wav}
if [ -f "$SPEECH" ]; then
  leave
  ffmpeg -loglevel error -y -i "$SPEECH" -f s16le -ac 1 -ar 48000 "$out/fake.pcm"
  adb -s "$dev" shell mkdir -p /sdcard/Android/data/com.entrosana.voiceroom/files
  adb -s "$dev" push "$out/fake.pcm" /sdcard/Android/data/com.entrosana.voiceroom/files/fake.pcm >/dev/null
  join file standard
  mark speech-standard; sleep 15
  tap nsStrong; mark speech-strong; sleep 15
fi
mark end
leave
adb -s "$dev" logcat -d -v threadtime -v UTC -s VoiceRoom:* VoiceRoomDebug:* > "$out/app.log" || true
python3 - "$out" <<'PY'
import re, sys, statistics as st
out = sys.argv[1]
def secs(t): h, m, s = map(int, t.split(':')); return h * 3600 + m * 60 + s
ph = [l.split(' ', 1) for l in open(f'{out}/phases').read().split('\n') if l]
ph = [(secs(t), n) for t, n in ph]
rms = [(secs(m.group(1)), float(m.group(2))) for m in re.finditer(r'^(\d\d:\d\d:\d\d) rms android-test (-?[\d.]+)', open(f'{out}/peer.log').read(), re.M)]
lv = [(secs(m.group(1)), float(m.group(2))) for m in re.finditer(r'^\S+ (\d\d:\d\d:\d\d)\.\d+ .*in web-peer: [\d.]+ kbit/s, level ([\d.]+)', open(f'{out}/app.log').read(), re.M)]
print(f"{'phase':22} {'app at listener (dBFS)':>24} {'listener in app (level)':>24}")
for (t0, n), (t1, _) in zip(ph, ph[1:]):
    a = [v for t, v in rms if t0 + 4 <= t < t1]; b = [v for t, v in lv if t0 + 4 <= t < t1]
    print(f"{n:22} {(f'{st.median(a):.1f}' if a else '-'):>24} {(f'{st.median(b):.3f}' if b else '-'):>24}")
PY
echo "--- app log (noise suppression, volume, rnnoise)"; grep -E "rnnoise|noise suppression|volume|fake" "$out/app.log" | sed -E 's/^.*(VoiceRoom[A-Za-z]*)/\1/' | tail -20
