#!/bin/bash
# The microphone's keys in the window, with real key presses, on the bench (never the live rooms). A web
# visitor in the same room is the witness for what the others see. What must happen (as on the page):
#   1  M mutes, M again unmutes; the others see it
#   2  muted by the button: the space bar talks while it is held, and only then
#   3  not muted: the space bar changes nothing, down or up
#   4  M while the space bar is held mutes; the space bar's release then changes nothing
#   5  the window loses the keyboard while the space bar is held: muted again at once
#   6  with Ctrl held, M does nothing
#   7  Tab has taken the keyboard to a button: the space bar presses that one and does not talk; M still works
#   8  the Mute button says what the keys do when the pointer rests on it (a picture)
#   test/keysrun.sh       results in test/out/keys/, exit 1 when a step fails
# Needs the bench running (test/bench/setup.sh), Node with Playwright, Xvfb, xdotool, xterm.
set -uo pipefail
H=$(cd "$(dirname "$0")" && pwd)
export OUT=${OUT:-$H/out}/keys
export BIN=${BIN:-$H/../target/release/voiceroom}
rm -rf "$OUT"; mkdir -p "$OUT"
"$H/prep.sh" > /dev/null
bad=0
ok() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; bad=$((bad + 1)); fi; }
LOG=$OUT/data/app.log
n() { grep -a -c -- "microphone: $1" "$LOG" 2>/dev/null || true; }   # how often the app's log has this line
last() { grep -a -- "microphone: " "$LOG" | tail -1 | sed 's/.*microphone: //'; }
is() { for _ in $(seq 1 30); do [ "$(last)" = "$1" ] && return 0; sleep 0.1; done; echo "     the log's last word: $(last)"; return 1; }
# what the web visitor's people list says about the app (it looks twice a second)
seen() { for _ in $(seq 1 40); do tail -1 "$OUT/web-people.log" | grep -q "Native$1" && return 0; sleep 0.1; done; echo "     the page shows: $(tail -1 "$OUT/web-people.log")"; return 1; }

(cd "$H" && NAME=Web SECONDS=110 timeout 130 node peer.js > "$OUT/peer.out" 2>&1 &)
for _ in $(seq 1 60); do [ -f "$OUT/ready" ] && break; sleep 0.5; done
[ -f "$OUT/ready" ] || { echo "the web visitor did not get into the room:"; cat "$OUT/peer.out"; exit 1; }
# shellcheck disable=SC1091
. "$H/drive.sh"
# in a 470 x 880 window with two people in the room: the Mute button, and a place where nothing is
MUTE=${MUTE_AT:-"137 471"}; GROUND=${GROUND_AT:-"235 800"}
start "$OUT/data" VOICEROOM_NO_TRAY=1 VOICEROOM_AUTOJOIN="Main room|Native|mainpass" > /dev/null
for _ in $(seq 1 100); do grep -a -q "joined " "$LOG" && break; sleep 0.1; done; sleep 2

xdotool key m
ok "1 M mutes" 'is "muted (the button or a key)"'
ok "1 the others see it" 'seen " muted"'
xdotool key m
ok "1 M again unmutes" 'is "open (the button or a key)"'
ok "1 the others see it" 'seen "\( speaking\)\?$"'

# shellcheck disable=SC2086
click $MUTE 0.3 > /dev/null
ok "2 the button mutes" 'is "muted (the button or a key)"'
xdotool keydown space; sleep 0.2
ok "2 the space bar held: the microphone is open" 'is "open (a key is held to talk)"'
sleep 1.5   # the key repeats meanwhile
ok "2 the others see it, and it stays open while the key is down" 'seen "\( speaking\)\?$" && [ "$(n "open (a key is held")" -eq 1 ] && [ "$(last)" = "open (a key is held to talk)" ]'
xdotool keyup space
ok "2 released: muted again" 'is "muted (the key held to talk is up)" && seen " muted"'
xdotool key space; sleep 0.5
ok "2 a short tap ends muted" 'is "muted (the key held to talk is up)" && [ "$(n "open (a key is held")" -eq 2 ]'

xdotool key m; is "open (the button or a key)" > /dev/null
before=$(n "")
xdotool keydown space; sleep 0.6; xdotool keyup space; sleep 0.4
ok "3 not muted: the space bar changes nothing" '[ "$(n "")" -eq "$before" ] && [ "$(last)" = "open (the button or a key)" ]'

xdotool key m; is "muted (the button or a key)" > /dev/null
xdotool keydown space; is "open (a key is held to talk)" > /dev/null
xdotool key m
ok "4 M while the space bar is held: muted" 'is "muted (the button or a key)"'
before=$(n "")
xdotool keyup space; sleep 0.5
ok "4 the space bar's release then changes nothing" '[ "$(n "")" -eq "$before" ]'

xdotool keydown space; is "open (a key is held to talk)" > /dev/null
xterm -geometry 20x3+10+10 -e sleep 30 & XT=$!
# the other window gets the keyboard once it is on the screen: found earlier than that, X refuses to give it
# the keyboard (BadMatch), and the step failed without the app having been asked anything
for _ in $(seq 1 60); do
  X2=$(xdotool search --onlyvisible --class xterm 2>/dev/null | head -1)
  [ -n "$X2" ] && xdotool windowfocus "$X2" 2>/dev/null && break
  sleep 0.1
done
ok "5 the window loses the keyboard while the space bar is held: muted again" 'is "muted (the key held to talk is up)"'
xdotool keyup space; kill $XT 2>/dev/null; sleep 0.3
xdotool windowfocus "$WID"; sleep 0.3

before=$(n "")
xdotool key ctrl+m; sleep 0.5
ok "6 with Ctrl held, M does nothing" '[ "$(n "")" -eq "$before" ]'

xdotool key Tab; sleep 0.3; snap 7-tab > /dev/null
before=$(n "")
xdotool keydown space; sleep 0.6; xdotool keyup space; sleep 0.4
ok "7 Tab took the keyboard to a button: the space bar does not talk" '[ "$(n "")" -eq "$before" ]'
snap 7-space > /dev/null
xdotool key m
ok "7 M still works there" 'is "open (the button or a key)"'
xdotool key m; is "muted (the button or a key)" > /dev/null
# shellcheck disable=SC2086
click $GROUND 0.3 > /dev/null

# shellcheck disable=SC2086
set -- $MUTE; xdotool mousemove $((WX + $1)) $((WY + $2)); sleep 1.6; snap 8-hint > /dev/null
ok "8 a picture of the Mute button's hint" '[ -s "$OUT/8-hint.png" ]'

touch "$OUT/stop"; sleep 1.5; stop "$OUT/data"
[ "$bad" -eq 0 ] && echo "all steps passed" || echo "$bad step(s) failed"
exit $((bad > 0))
