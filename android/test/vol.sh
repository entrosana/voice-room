#!/bin/bash
# Volume only (2.9), with a steady tone from the listener so the gain shows clearly; on e14's emulator against a throwaway LiveKit dev server in docker.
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
python3 "$here/mint.py" "$out/tokens.json"; ffmpeg -loglevel error -y -f lavfi -i "sine=frequency=440:sample_rate=48000:duration=120" -af volume=0.3 -ac 1 "$out/tone.wav"
tok() { python3 -c "import json,sys;print(json.load(open(sys.argv[1]))[sys.argv[2]])" "$out/tokens.json" "$1"; }
cp "$here/ns-peer.html" "$out/index.html"; cp ~/sygnif/livekit/web/livekit-client.umd.js "$out/"
(cd "$out" && exec python3 -u -m http.server 0 --bind 127.0.0.1 > "$out/http.log" 2>&1) & web=$!
sleep 1.5; port=$(grep -oE "port [0-9]+" "$out/http.log" | head -1 | cut -d' ' -f2)
PEER_WAV="$out/tone.wav" node "$here/peer.js" "http://127.0.0.1:$port/index.html?url=ws://$ip:7880&token=$(tok peer)" 300000 > "$out/peer.log" 2>&1 & peer=$!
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

join voice standard
dump
tapvol 50; mark vol-50; sleep 12
tapvol 100; mark vol-100; sleep 12
tapvol 25; mark vol-25; sleep 12
tapvol 50; mark vol-50-again; sleep 12
mark end
leave
adb -s "$dev" logcat -d -v threadtime -v UTC -s VoiceRoom:* VoiceRoomDebug:* > "$out/app.log" || true
python3 - "$out" <<'PY'
import re, sys
out = sys.argv[1]
def secs(t): h, m, s = map(int, t.split(':')); return h * 3600 + m * 60 + s
ph = [(secs(l.split()[0]), l.split()[1]) for l in open(f'{out}/phases') if l.strip()]
ev = [(secs(m.group(1)), float(m.group(2))) for m in re.finditer(r'^\S+ (\d\d:\d\d:\d\d)\.\d+ .*in web-peer: [\d.]+ kbit/s, level [\d.]+, energy \+([\d.]+)', open(f'{out}/app.log').read(), re.M)]
base = None
for (t0, n), (t1, _) in zip(ph, ph[1:]):
    e = [v for t, v in ev if t0 + 4 <= t <= t1]
    m = sum(e) / max(1, len(e))
    if n == 'vol-50': base = m
    print(f"{n:13} energy per 3 s {[round(x, 4) for x in e]}  mean {m:.4f}" + (f"  = {m / base:.2f} x the 50 % energy" if base else ""))
PY
grep -E "volume" "$out/app.log" | sed -E 's/^.*(VoiceRoom[A-Za-z]*)/\1/' | tail -6
