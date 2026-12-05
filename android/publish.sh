#!/bin/bash
# Publishes the release APK to https://voice.entrosana.com/download/ and then
# version.json, which the app's updater reads (Updater.kt): APK first, so the
# manifest never points at a file that is not there yet. Run ./build.sh first.
set -euo pipefail
cd "$(dirname "$0")"
A=app/build/outputs/apk/release/app-release.apk
BT=~/android-toolchain/sdk/build-tools/34.0.0
[ -f "$A" ] || { echo "no release APK: run ./build.sh first" >&2; exit 1; }
read -r code name < <("$BT/aapt" dump badging "$A" | sed -nE "s/^package: name='[^']+' versionCode='([0-9]+)' versionName='([^']+)'.*/\1 \2/p")
# A test build is never published from here: it would be offered to everyone (one-tap test version, 2.17-test).
case "$name" in *test*|*onetap*) echo "$name (versionCode $code) is a test build: not published." >&2; exit 1;; esac
sha=$(sha256sum "$A" | cut -d' ' -f1)
size=$(stat -c %s "$A")
[[ "$name" =~ ^[0-9]+(\.[0-9]+){0,3}$ ]] || { echo "odd versionName '$name': stop" >&2; exit 1; }
V=app/build/outputs/apk/release/version.json
# 2026-11-25: /download/VoiceRoom.apk?v=<another version> answers 410 Gone (deploy/vps/nginx/voice.conf), so a browser
# drops its old unfinished downloads instead of saving the new APK once more under each old address (owner: «why was
# the android downloading mulitple apks after me pressing update once?»). ~/nginx/apk-version.conf on the VPS names the
# version(s) on offer: while the new APK goes up the old and the new one, afterwards only the new.
allow() {   # allow <versionName>...
  local f v; f=$(mktemp)
  { echo '# Written by android/publish.sh (Voice Room, e14): the Android version on offer (download/version.json).'
    echo '# /download/VoiceRoom.apk with any other ?v= answers 410 Gone; without ?v= it is always the newest (voice.conf).'
    echo 'map $arg_v $voice_apk_old {'; echo '    default  1;'; echo '    ""       0;'
    for v in "$@"; do printf '    "%s" 0;\n' "$v"; done; echo '}'; } > "$f"
  rsync -t --chmod=F644 "$f" voicehost:nginx/apk-version.conf; rm -f "$f"
  ssh voicehost 'sudo /usr/bin/systemctl reload nginx' < /dev/null
}
was=$(ssh voicehost 'cat voice.entrosana.com/download/version.json' < /dev/null | sed -nE 's/.*"versionName": *"([^"]+)".*/\1/p')
if [[ "$was" =~ ^[0-9]+(\.[0-9]+){0,3}$ && "$was" != "$name" ]]; then allow "$was" "$name"; else allow "$name"; fi
printf '{"versionCode": %s, "versionName": "%s", "apk": "VoiceRoom.apk", "sha256": "%s", "size": %s}\n' "$code" "$name" "$sha" "$size" > "$V"
rsync -t --chmod=F640 --partial-dir=.rsync-partial "$A" voicehost:voice.entrosana.com/download/VoiceRoom.apk
rsync -t --chmod=F640 "$V" voicehost:voice.entrosana.com/download/version.json
allow "$name"   # from now on only the new version's ?v=
ssh voicehost 'rmdir voice.entrosana.com/download/.rsync-partial 2>/dev/null; sha256sum voice.entrosana.com/download/VoiceRoom.apk' | cut -d' ' -f1 | grep -qx "$sha" && echo "published Voice Room $name (versionCode $code), sha256 $sha"
