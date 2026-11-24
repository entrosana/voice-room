#!/bin/bash
# Publishes Voice Room for Windows: tests, builds, uploads the EXE, then
# download/windows.json, which the app's "Check for updates" reads (logic.go).
# The EXE goes first, so the manifest never points at a file not there yet.
# The version is the one in logic.go (keep winres/winres.json in step).
set -euo pipefail
cd "$(dirname "$0")"
export PATH="$PATH:/usr/local/go/bin"
go test ./... >/dev/null
./build.sh >/dev/null
V=$(sed -n 's/^const version = "\(.*\)"$/\1/p' logic.go)
[ -n "$V" ] || { echo "no version in logic.go" >&2; exit 1; }
grep -q "\"file_version\": \"$V" winres/winres.json || { echo "winres/winres.json is not at $V" >&2; exit 1; }
SHA=$(sha256sum VoiceRoom.exe | cut -d' ' -f1)
SIZE=$(stat -c %s VoiceRoom.exe)
J=$(mktemp)
printf '{"version": "%s", "exe": "VoiceRoom.exe", "sha256": "%s", "size": %s}\n' "$V" "$SHA" "$SIZE" > "$J"
rsync -t --chmod=F640 --partial-dir=.rsync-partial VoiceRoom.exe voicehost:voice.entrosana.com/download/VoiceRoom.exe
rsync -t --chmod=F640 "$J" voicehost:voice.entrosana.com/download/windows.json
rm -f "$J"
ssh voicehost 'rmdir voice.entrosana.com/download/.rsync-partial 2>/dev/null' || true
LIVE=$(curl -s https://voice.entrosana.com/download/VoiceRoom.exe | sha256sum | cut -d' ' -f1)
[ "$LIVE" = "$SHA" ] && curl -s https://voice.entrosana.com/download/windows.json | grep -q "$SHA" \
  && echo "published Voice Room for Windows $V, sha256 $SHA, $SIZE bytes"
