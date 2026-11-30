#!/bin/bash
# A network that blocks the room's ports, on the bench (never the live rooms): this machine's firewall drops
# everything sent to the bench media server's sound ports (nft: needs root; the rule lives in a table of its
# own and is taken out again), as a work or school Wi-Fi does with the live server's. What must happen:
#   1  the app gives up after one try, about 15 s, as the page does (LiveKit's own way: four tries, a minute)
#   2  and says so in the page's words, back on the join screen
#   test/blockedrun.sh       results in test/out/blocked/, exit 1 when a step fails
# Needs the bench running (test/bench/setup.sh), Xvfb, xdotool, ImageMagick, nft.
set -uo pipefail
H=$(cd "$(dirname "$0")" && pwd)
export OUT=${OUT:-$H/out}/blocked
export BIN=${BIN:-$H/../target/release/voiceroom}
rm -rf "$OUT"; mkdir -p "$OUT"
"$H/prep.sh" > /dev/null
bad=0
ok() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; bad=$((bad + 1)); fi; }
LOG=$OUT/data/app.log
unblock() { nft 'delete table inet vrblock' 2>/dev/null; }
trap unblock EXIT
unblock
nft 'add table inet vrblock' && nft 'add chain inet vrblock out { type filter hook output priority 0; }' \
  && nft 'add rule inet vrblock out tcp dport 7881 drop' && nft 'add rule inet vrblock out udp dport 7882 drop' \
  || { echo "could not set the firewall rule (root?)"; exit 1; }
# shellcheck disable=SC1091
. "$H/drive.sh"
t0=$(date +%s)
start "$OUT/data" VOICEROOM_NO_TRAY=1 VOICEROOM_AUTOJOIN="Main room|Native|mainpass" > /dev/null
for _ in $(seq 1 700); do grep -a -q "\[WARN\] connect: " "$LOG" && break; sleep 0.1; done
took=$(( $(date +%s) - t0 ))
ok "1 one try, then it gives up (after $took s, the app's start included)" 'grep -a -q "\[WARN\] connect: " "$LOG" && [ "$took" -le 24 ] && ! grep -a -q "retrying" "$LOG"'
sleep 0.8; snap message > /dev/null
ok "2 never in the room, and a picture of the message" '! grep -a -q "joined " "$LOG" && [ -s "$OUT/message.png" ]'
stop "$OUT/data"
[ "$bad" -eq 0 ] && echo "all steps passed" || echo "$bad step(s) failed"
exit $((bad > 0))
