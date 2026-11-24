#!/bin/bash
# Bench for the rooms work: throwaway LiveKit dev server (keys devkey/secret) + the real
# PHP code under php -S on localhost:8790 with its own voice-data. Never the live room.
# The media server runs in docker where docker runs. Without docker (a cloud session), or with LK_BIN set,
# it is the livekit-server program itself (LK_BIN=/path/to/livekit-server, from LiveKit's GitHub releases:
# livekit_<version>_linux_amd64.tar.gz), on this machine's own address 127.0.0.1 (or LK_NODE_IP, below).
set -euo pipefail
B=$(cd "$(dirname "$0")" && pwd)
PORT=${PORT:-8790}; CT=${CT:-vr-rooms}   # a second bench: PORT=8791 CT=vr-rooms-android ./setup.sh (in its own copy of this folder)
# the media server of the run before goes first, and for good: on a plain kill LiveKit waits for its
# participants, and a new one started meanwhile finds the port taken and ends at once
if [ -f "$B/livekit.pid" ]; then
  old=$(cat "$B/livekit.pid")
  kill "$old" 2>/dev/null || true
  for _ in $(seq 1 12); do kill -0 "$old" 2>/dev/null || break; sleep 0.25; done
  kill -9 "$old" 2>/dev/null || true
  for _ in $(seq 1 12); do kill -0 "$old" 2>/dev/null || break; sleep 0.25; done
fi
rm -f "$B/livekit.pid"
if [ -z "${LK_BIN:-}" ] && docker info >/dev/null 2>&1; then
  docker rm -f "$CT" >/dev/null 2>&1 || true
  docker run -d --rm --name "$CT" livekit/livekit-server:latest --dev --bind 0.0.0.0 >/dev/null
  sleep 2
  ip=$(docker inspect -f '{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}' "$CT")
else
  LK=${LK_BIN:-$(command -v livekit-server || true)}
  [ -x "$LK" ] || { echo "no docker here and no livekit-server program: set LK_BIN=/path/to/livekit-server"; exit 1; }
  # LK_NODE_IP: this machine's address in its network instead of 127.0.0.1. A test whose browser has no
  # microphone (main's bench/calls_test.js, test/calls.js) needs it: without the microphone's permission a
  # browser talks only over its main network connection and never reaches a media server on 127.0.0.1.
  ip=${LK_NODE_IP:-127.0.0.1}
  bind=127.0.0.1; [ "$ip" = 127.0.0.1 ] || bind=0.0.0.0
  (exec setsid "$LK" --dev --bind "$bind" --node-ip "$ip" > "$B/livekit.log" 2>&1 < /dev/null) &
  echo $! > "$B/livekit.pid"
  sleep 2
fi
echo "$ip" > "$B/livekit.ip"   # prep.sh reads it
rm -rf "$B/voice-data" "$B/www"; mkdir -p "$B/voice-data/state" "$B/www"
"$B/sync.sh" >/dev/null
cat > "$B/voice-data/config.php" <<PHP
<?php
return ['room' => 'voice-room', 'origin' => 'http://localhost:$PORT', 'ws_url' => 'ws://$ip:7880', 'api_key' => 'devkey', 'api_secret' => 'secret'];
PHP
cat > "$B/voice-data/backends.php" <<PHP
<?php
return ['cloud' => ['ws_url' => 'ws://$ip:7880', 'twirp' => 'http://$ip:7880/twirp/livekit.RoomService/', 'api_key' => 'devkey', 'api_secret' => 'secret', 'red' => true]];
PHP
echo cloud > "$B/voice-data/backend"
openssl ecparam -genkey -name prime256v1 -noout -out "$B/voice-data/vapid.pem" 2>/dev/null
head -c 32 /dev/urandom > "$B/voice-data/owner.secret"
php -r 'echo password_hash("mainpass", PASSWORD_BCRYPT), "\n";' > "$B/voice-data/password.hash"
php -r 'echo password_hash(base64_encode(hash("sha256", "ownerpass", true)), PASSWORD_DEFAULT), "\n";' > "$B/voice-data/owner.hash"
echo Boss > "$B/voice-data/owner.user"
chmod 700 "$B/voice-data"
[ -f "$B/php.pid" ] && kill "$(cat "$B/php.pid")" 2>/dev/null || true
(cd "$B/www" && exec setsid php -S 127.0.0.1:$PORT router.php > "$B/php.log" 2>&1 < /dev/null) &
echo $! > "$B/php.pid"
sleep 1
echo "livekit ws://$ip:7880 · site http://localhost:$PORT (emulator: http://10.0.2.2:$PORT)"
