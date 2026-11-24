#!/bin/bash
# Updates from inside the app, on the bench (never the live site): a copy of the program, built with a key of
# the test's own, runs against the bench's site, which offers "version 9.9.9" in download/, signed with that
# key as publish.sh signs. What must happen:
#   1  the app finds it by itself and shows the notice; nothing is fetched yet
#   2  Update: it is fetched, checked, put in the program's place, started; the version before ends and its
#      file is cleared away
#   3  a file on the server that is not the one that was signed: refused, the program stays as it is
#   4  a version file signed with another key: no notice at all
#   5  a signed version file for an older version: no notice
# The key is given when the program is compiled (VOICEROOM_TEST_UPDATE_KEY), so this script builds the app twice:
# once with the test's key, and at the end once more without, to leave target/release as it was.
#   test/updaterun.sh          results in test/out/update/, exit 1 when a step fails
# Needs the bench running (test/bench/setup.sh), Xvfb, xdotool, ImageMagick, openssl 3.
set -uo pipefail
H=$(cd "$(dirname "$0")" && pwd)
export OUT=${OUT:-$H/out}/update
rm -rf "$OUT"; mkdir -p "$OUT/app" "$OUT/keys"
"$H/prep.sh" > /dev/null
WWW=$H/bench/www/download
mkdir -p "$WWW"; rm -f "$WWW/VoiceRoomNative.exe" "$WWW/windows-native.json"
bad=0
ok() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; bad=$((bad + 1)); fi; }

# the test's keys: one the app is built with, one it does not know
for k in ours other; do openssl genpkey -algorithm ed25519 -out "$OUT/keys/$k.pem" 2>/dev/null; done
PUB=$(openssl pkey -in "$OUT/keys/ours.pem" -pubout -outform DER | tail -c 32 | base64)
# publish.sh's way: the four values, signed, into the version file
offer() {   # offer VERSION FILE KEY
  local sha size
  sha=$(sha256sum "$2" | cut -d' ' -f1); size=$(stat -c %s "$2")
  printf 'Voice Room native update\nversion: %s\nfile: VoiceRoomNative.exe\nsize: %s\nsha256: %s\n' "$1" "$size" "$sha" > "$OUT/keys/msg"
  openssl pkeyutl -sign -inkey "$OUT/keys/$3.pem" -rawin -in "$OUT/keys/msg" -out "$OUT/keys/sig"
  printf '{"version": "%s", "exe": "VoiceRoomNative.exe", "sha256": "%s", "size": %s, "sig": "%s"}\n' "$1" "$sha" "$size" "$(base64 -w0 "$OUT/keys/sig")" > "$WWW/windows-native.json"
}

echo "building the app with the test's key (and again without it at the end)..."
(cd "$H/.." && VOICEROOM_TEST_UPDATE_KEY=$PUB cargo build --release 2>&1 | tail -1)
cp "$H/../target/release/voiceroom" "$OUT/app/voiceroom"
OWN=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$H/../Cargo.toml" | head -1)
# "the new version": the same program with a few bytes more at its end (it runs, and it is another file)
cp "$OUT/app/voiceroom" "$OUT/new.exe"; printf '\n# version 9.9.9 of the test\n' >> "$OUT/new.exe"
NEW_SHA=$(sha256sum "$OUT/new.exe" | cut -d' ' -f1); OLD_SHA=$(sha256sum "$OUT/app/voiceroom" | cut -d' ' -f1)

# shellcheck disable=SC1091
BIN="$OUT/app/voiceroom"; export BIN; . "$H/drive.sh"
log() { grep -a -c -- "$1" "$OUT/$2/app.log" 2>/dev/null || true; }
waitlog() { for _ in $(seq 1 "${3:-150}"); do [ "$(log "$1" "$2")" -gt 0 ] && return 0; sleep 0.1; done; return 1; }
run() { start "$OUT/$1" VOICEROOM_NO_TRAY=1 > /dev/null; }
# the notice's button, in a 470 x 880 window on the join screen
UPDATE=${UPDATE_AT:-"391 176"}

# 1 and 2
cp "$OUT/new.exe" "$WWW/VoiceRoomNative.exe"; offer 9.9.9 "$OUT/new.exe" ours
run d1
ok "1 the app finds the newer version by itself (it is $OWN)" 'waitlog "updates: 9.9.9 is available" d1'
sleep 0.6; snap 1-notice > /dev/null
ok "1 nothing is fetched before the click" '[ ! -e "$OUT/app/voiceroom.new" ] && [ "$(sha256sum "$OUT/app/voiceroom" | cut -d" " -f1)" = "$OLD_SHA" ]'
first=$(cat "$OUT/d1/pid")
# shellcheck disable=SC2086
click $UPDATE 0.2 > /dev/null
ok "2 Update: fetched, checked and put in the program's place" 'waitlog "updates: 9.9.9 is in place" d1 300 && [ "$(sha256sum "$OUT/app/voiceroom" | cut -d" " -f1)" = "$NEW_SHA" ]'
ok "2 the new version is started and the one before ends" 'waitlog "updates: 9.9.9 is started, this one ends" d1 && for _ in $(seq 1 80); do kill -0 $first 2>/dev/null || break; sleep 0.1; done; ! kill -0 $first 2>/dev/null'
ok "2 the new version runs, and clears the version before away" 'waitlog "update: removed .*voiceroom.old" d1 300 && [ ! -e "$OUT/app/voiceroom.old" ] && pgrep -f "$OUT/app/voiceroom --after=$first" > /dev/null'
sleep 1.5; WID=$(xdotool search --name "Voice Room" 2>/dev/null | head -1); snap 2-after > /dev/null
pkill -f "$OUT/app/voiceroom" 2>/dev/null; sleep 0.5

# 3: the server hands out another file than the one that was signed
cp "$OUT/app/voiceroom" "$OUT/keep.exe"
offer 9.9.9 "$OUT/new.exe" ours; cp "$OUT/new.exe" "$WWW/VoiceRoomNative.exe"; printf 'x' >> "$WWW/VoiceRoomNative.exe"
run d3; waitlog "updates: 9.9.9 is available" d3
# shellcheck disable=SC2086
sleep 0.6; click $UPDATE 0.2 > /dev/null
ok "3 another file than the signed one: refused, and said so" 'waitlog "updates: The download is not the file that was announced" d3 300'
sleep 0.6; snap 3-refused > /dev/null
ok "3 the program is as it was, nothing left beside it" 'cmp -s "$OUT/app/voiceroom" "$OUT/keep.exe" && [ ! -e "$OUT/app/voiceroom.new" ] && [ ! -e "$OUT/app/voiceroom.old" ] && kill -0 "$(cat "$OUT/d3/pid")"'
stop "$OUT/d3"

# 4: signed with a key the app does not know
cp "$OUT/new.exe" "$WWW/VoiceRoomNative.exe"; offer 9.9.9 "$OUT/new.exe" other
run d4
ok "4 a version file signed with another key: ignored" 'waitlog "updates: the version file on the site is not signed with the key built into this program" d4 && [ "$(log "is available" d4)" -eq 0 ]'
sleep 0.5; snap 4-other-key > /dev/null; stop "$OUT/d4"

# 5: properly signed, but older than the app
offer 0.0.1 "$OUT/new.exe" ours
run d5
ok "5 a signed offer of an older version: nothing newer" 'waitlog "updates: the site offers 0.0.1, this is .*: nothing newer" d5 && [ "$(log "is available" d5)" -eq 0 ]'
stop "$OUT/d5"

rm -f "$WWW/VoiceRoomNative.exe" "$WWW/windows-native.json"
echo "building the app again without the test's key..."
(cd "$H/.." && cargo build --release 2>&1 | tail -1)
ok "the build left behind takes no test key" '! strings "$H/../target/release/voiceroom" | grep -qF "$PUB"'
[ "$bad" -eq 0 ] && echo "all steps passed" || echo "$bad step(s) failed"
exit $((bad > 0))
