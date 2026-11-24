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
sha=$(sha256sum "$A" | cut -d' ' -f1)
size=$(stat -c %s "$A")
V=app/build/outputs/apk/release/version.json
printf '{"versionCode": %s, "versionName": "%s", "apk": "VoiceRoom.apk", "sha256": "%s", "size": %s}\n' "$code" "$name" "$sha" "$size" > "$V"
rsync -t --chmod=F640 --partial-dir=.rsync-partial "$A" voicehost:voice.entrosana.com/download/VoiceRoom.apk
rsync -t --chmod=F640 "$V" voicehost:voice.entrosana.com/download/version.json
ssh voicehost 'rmdir voice.entrosana.com/download/.rsync-partial 2>/dev/null; sha256sum voice.entrosana.com/download/VoiceRoom.apk' | cut -d' ' -f1 | grep -qx "$sha" && echo "published Voice Room $name (versionCode $code), sha256 $sha"
