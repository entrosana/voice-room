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
P=$(mktemp)
trap 'rm -f "$J" "$P"' EXIT
# 0.6.6: the app updates itself only to a version file signed with the update key (src/app/update.rs). The
# signed text is fixed (update.rs payload); the private key stays in pass and only ever goes through a pipe.
UKEY=sygnif/voiceroom/WINDOWS_UPDATE_KEY
printf 'voiceroom-native-update\n%s\n%s\n%s\n%s\n' "$V" VoiceRoomNative.exe "$SIZE" "$SHA" > "$P"
KEYPEM=$(pass show "$UKEY" 2>/dev/null || true)
PUB=""
[ -n "$KEYPEM" ] && PUB=$(openssl pkey -in <(printf '%s\n' "$KEYPEM") -pubout -outform DER | tail -c 32 | od -An -v -tx1 | tr -d ' \n')
# never an EXE built for the bench (it trusts the bench's test key); and the EXE must carry the key in pass
python3 -I - "$EXE" src/app/update.rs "$PUB" <<'PY' || exit 1
import re, sys
exe, src, pub = open(sys.argv[1], 'rb').read(), open(sys.argv[2]).read(), sys.argv[3]
bench = re.search(r'feature = "bench-update-key"\)\]\s*pub const KEY: \[u8; 32\] = \[([^\]]*)\]', src)
if not bench:
    sys.exit("publish: the bench key is not found in update.rs")
if bytes(int(x, 16) for x in re.findall(r'0x([0-9a-f]{2})', bench.group(1))) in exe:
    sys.exit("publish: this EXE trusts the bench's test key (built with --features bench-update-key): never published")
if pub and bytes.fromhex(pub) not in exe:
    sys.exit("publish: this EXE does not carry the update key that is in pass: its updates would be refused")
PY
if [ -n "$KEYPEM" ]; then
  SIG=$(openssl pkeyutl -sign -rawin -inkey <(printf '%s\n' "$KEYPEM") -in "$P" | base64 -w0)
  openssl pkeyutl -verify -rawin -pubin -inkey <(openssl pkey -in <(printf '%s\n' "$KEYPEM") -pubout) -in "$P" \
    -sigfile <(printf '%s' "$SIG" | base64 -d) > /dev/null || { echo "publish: the signature does not verify" >&2; exit 1; }
elif [ "${1:-}" = --dry ]; then
  SIG="(not signed: no $UKEY in pass yet)"
else
  echo "publish: no update key in pass ($UKEY): the version file can't be signed" >&2
  exit 1
fi
printf '{"version": "%s", "exe": "VoiceRoomNative.exe", "sha256": "%s", "size": %s, "key": "1", "sig": "%s"}\n' "$V" "$SHA" "$SIZE" "$SIG" > "$J"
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
