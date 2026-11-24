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
#
# The version file is signed (src/app/update.rs): the apps out there take an update only if its version,
# size and SHA-256 carry the signature of the key they were built with. The key's public half is the line in
# update-key.pub; its private half is in `pass` (voice-room/native-update-key) and is read here, on e14, for
# the one signature; it is never written to a file that stays and never goes to the server. UPDATE_KEY_PEM=file
# takes the private key from a file instead (the bench's test key). While update-key.pub has no key line,
# the version file goes out unsigned, as before 0.7.0: the page's link works, and no app updates itself.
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
J=$(mktemp); T=$(mktemp -d)
trap 'rm -rf "$J" "$T"' EXIT
PUB=$(grep -v '^[[:space:]]*#' update-key.pub | tr -d '[:space:]' || true)
SIG=
if [ -n "$PUB" ]; then
  # the EXE must trust this very key, or the apps that take this version could never take the next
  strings "$EXE" | grep -qF "$PUB" || { echo "$EXE was not built with the key in update-key.pub: build again" >&2; exit 1; }
  umask 077
  if [ -n "${UPDATE_KEY_PEM:-}" ]; then cat "$UPDATE_KEY_PEM" > "$T/key.pem"; else pass show voice-room/native-update-key > "$T/key.pem"; fi
  [ "$(openssl pkey -in "$T/key.pem" -pubout -outform DER | tail -c 32 | base64)" = "$PUB" ] \
    || { echo "the private key is not the one update-key.pub belongs to: nothing published" >&2; exit 1; }
  printf 'Voice Room native update\nversion: %s\nfile: VoiceRoomNative.exe\nsize: %s\nsha256: %s\n' "$V" "$SIZE" "$SHA" > "$T/msg"
  openssl pkeyutl -sign -inkey "$T/key.pem" -rawin -in "$T/msg" -out "$T/sig"
  openssl pkey -in "$T/key.pem" -pubout -out "$T/pub.pem"
  rm -f "$T/key.pem"
  openssl pkeyutl -verify -pubin -inkey "$T/pub.pem" -rawin -in "$T/msg" -sigfile "$T/sig" > /dev/null \
    || { echo "the signature just made does not hold: nothing published" >&2; exit 1; }
  SIG=$(base64 -w0 "$T/sig")
  printf '{"version": "%s", "exe": "VoiceRoomNative.exe", "sha256": "%s", "size": %s, "sig": "%s"}\n' "$V" "$SHA" "$SIZE" "$SIG" > "$J"
else
  echo "note: update-key.pub has no key yet, so the version file is not signed and no app updates itself from it" >&2
  printf '{"version": "%s", "exe": "VoiceRoomNative.exe", "sha256": "%s", "size": %s}\n' "$V" "$SHA" "$SIZE" > "$J"
fi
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
