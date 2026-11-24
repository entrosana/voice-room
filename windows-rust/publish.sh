#!/bin/bash
# Publishes the native Windows app beside the current one: uploads dist/VoiceRoomNative.exe, then
# download/windows-native.json. The room page reads that file: its "Get the app" line shows the second
# Windows link only while the file names a version (server/native-download.py puts that into the page), so
# this script is what makes the link appear. The EXE goes first, so the file never points at an EXE that is
# not there yet. To take the app off the page again: remove download/windows-native.json on the server.
#
# This is a deploy to the live site: only on the owner's word, and only from e14 (it needs `ssh voicehost`, the Infomaniak VPS since 2026-11-24).
# Never from a cloud session. It publishes what `./build.sh windows` left in dist/ and builds nothing
# itself: build, run the checks under Wine and let the owner test the EXE on his PC first (HANDOFF.md).
#   ./publish.sh            publish dist/VoiceRoomNative.exe as the version in Cargo.toml
#   ./publish.sh --dry      only say what would be published (no network)
set -euo pipefail
cd "$(dirname "$0")"
EXE=dist/VoiceRoomNative.exe
[ -f "$EXE" ] || { echo "no $EXE: run ./build.sh windows first" >&2; exit 1; }
V=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
[[ "$V" =~ ^[0-9]+(\.[0-9]+){0,3}$ ]] || { echo "no plain version in Cargo.toml: '$V'" >&2; exit 1; }
# The EXE must be this version's build: its version details (build.rs) carry the number, filled up to four parts.
four=$V; while [ "$(tr -cd . <<< "$four" | wc -c)" -lt 3 ]; do four=$four.0; done
strings -el "$EXE" | grep -qxF "$four" || { echo "$EXE does not say version $four: build again (./build.sh windows)" >&2; exit 1; }
SHA=$(sha256sum "$EXE" | cut -d' ' -f1)
SIZE=$(stat -c %s "$EXE")
J=$(mktemp)
trap 'rm -f "$J"' EXIT
printf '{"version": "%s", "exe": "VoiceRoomNative.exe", "sha256": "%s", "size": %s}\n' "$V" "$SHA" "$SIZE" > "$J"
if [ "${1:-}" = --dry ]; then
  echo "would publish Voice Room native for Windows $V, sha256 $SHA, $SIZE bytes, with:"; cat "$J"
  exit 0
fi
rsync -t --chmod=F640 --partial-dir=.rsync-partial "$EXE" voicehost:voice.entrosana.com/download/VoiceRoomNative.exe
rsync -t --chmod=F640 "$J" voicehost:voice.entrosana.com/download/windows-native.json
ssh voicehost 'rmdir voice.entrosana.com/download/.rsync-partial 2>/dev/null' || true
LIVE=$(curl -s https://voice.entrosana.com/download/VoiceRoomNative.exe | sha256sum | cut -d' ' -f1)
if [ "$LIVE" = "$SHA" ] && curl -s https://voice.entrosana.com/download/windows-native.json | grep -q "$SHA"; then
  echo "published Voice Room native for Windows $V, sha256 $SHA, $SIZE bytes"
else
  echo "uploaded, but the site does not hand out the same file: look at download/ on the server" >&2
  echo "(a 404 means the page's change is not live yet: server/README.md)" >&2
  exit 1
fi
