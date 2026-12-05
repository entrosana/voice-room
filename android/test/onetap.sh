#!/bin/bash
# One-tap update test of the test version (not published): on an emulator, an older build of the app updates
# itself to a newer one that a bench on this machine serves. Never touches the live site, LiveKit or Metanet:
# both builds are debug builds pointed at http://10.0.2.2:$PORT (the emulator's name for this machine) and
# carry the debug key.
#
#   test/onetap.sh [--allowed] [--keep] [serial]          (default serial: emulator-5554)
#
# Without --allowed the app starts as after a first install, without Android's "install unknown apps"
# permission: the script taps Update, turns the switch on Android's page the way a finger does, goes back, and
# the update has to go on by itself (on Android 11 the app is ended at that switch and comes up again).
# With --allowed the permission is given beforehand (appops), which is how every later update starts: then
# Update is the only tap of the app's own.
# Whenever Android asks "Update this app?" itself (always before Android 12; later only when it decides to),
# the script answers yes and counts that tap too.
#
# It says: the taps it made, whether Android 11 ended the app at the switch, whether Android asked, the version
# installed afterwards, whether the app came back by itself, and whether "Voice Room was updated" was posted.
# Screens and logs stay in a folder under /tmp. Uses the emulator alone: nothing else may drive it meanwhile.
#
# Not part of this: Play Protect. Its verdict needs the release build (same key as the published app) on an
# emulator with Google Play, or on a phone.
#
# Elsewhere than e14: OLD_APK= and NEW_APK= name two builds made beforehand (debug, x86_64, the same key,
# -Psite=http://10.0.2.2:$PORT, NEW_APK with the higher versionCode); ANDROID_HOME names the SDK.
# WAIT=3 makes every wait three times as long (an emulator without hardware acceleration).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); app=$(dirname "$here")
allowed=0; keep=0; dev=emulator-5554
for a in "$@"; do case $a in --allowed) allowed=1;; --keep) keep=1;; *) dev=$a;; esac; done
PORT=${PORT:-8791}; WAIT=${WAIT:-1}; P=com.entrosana.voiceroom
sdk=${ANDROID_HOME:-$HOME/android-toolchain/sdk}; export PATH="$PATH:$sdk/platform-tools"; aapt="$sdk/build-tools/34.0.0/aapt"
out=$(mktemp -d /tmp/vr-onetap.XXXXXX); web=""
cleanup() {
  [ -n "$web" ] && kill "$web" 2>/dev/null
  [ "$keep" = 1 ] || adb -s "$dev" uninstall $P >/dev/null 2>&1 || true
  echo "screens and logs: $out"
}
trap cleanup EXIT

# ---- the two builds
if [ -z "${OLD_APK:-}" ] || [ -z "${NEW_APK:-}" ]; then
  "$app/build.sh" --debug-x86 -Psite=http://10.0.2.2:$PORT -Pvcode=9001 -Pvname=onetap-old >/dev/null
  cp "$app/app/build/outputs/apk/debug/app-debug.apk" "$out/old.apk"; OLD_APK="$out/old.apk"
  "$app/build.sh" --debug-x86 -Psite=http://10.0.2.2:$PORT -Pvcode=9002 -Pvname=onetap-new >/dev/null
  cp "$app/app/build/outputs/apk/debug/app-debug.apk" "$out/new.apk"; NEW_APK="$out/new.apk"
fi
ver() { "$aapt" dump badging "$1" | sed -nE "s/^package: name='[^']+' versionCode='([0-9]+)' versionName='([^']+)'.*/\1 \2/p"; }
read -r oldcode oldname < <(ver "$OLD_APK"); read -r newcode newname < <(ver "$NEW_APK")
[ "$newcode" -gt "$oldcode" ] || { echo "NEW_APK must have the higher versionCode ($oldcode -> $newcode)" >&2; exit 1; }

# ---- the bench: what android/publish.sh puts on the site, served from a folder here
mkdir -p "$out/site/download"; cp "$NEW_APK" "$out/site/download/VoiceRoom.apk"
printf '{"versionCode": %s, "versionName": "%s", "apk": "VoiceRoom.apk", "sha256": "%s", "size": %s}\n' \
  "$newcode" "$newname" "$(sha256sum "$NEW_APK" | cut -d' ' -f1)" "$(stat -c %s "$NEW_APK")" > "$out/site/download/version.json"
(cd "$out/site" && exec python3 -u -m http.server "$PORT" --bind 127.0.0.1 > "$out/http.log" 2>&1) & web=$!

# ---- eyes and a finger
dsh() { adb -s "$dev" shell "$@" | tr -d '\r'; } # a command on the emulator
dump() {
  local n
  for n in 1 2 3 4; do
    dsh uiautomator dump /sdcard/vr-ui.xml >/dev/null 2>&1 || true; adb -s "$dev" exec-out cat /sdcard/vr-ui.xml > "$out/ui.xml" 2>/dev/null || true
    # a slow emulator's "... isn't responding" in front of everything: Wait (not one of the test's taps)
    grep -q 'resource-id="android:id/aerr_wait"' "$out/ui.xml" 2>/dev/null || return 0
    dsh input tap $(at aerr_wait); sleep 2
  done
}
at() { python3 - "$out/ui.xml" "$1" <<'PY'
import html, re, sys
want = sys.argv[2]
for n in re.findall(r'<node [^>]*>', open(sys.argv[1], encoding='utf-8', errors='replace').read()):
    g = lambda k: (re.search(k + r'="([^"]*)"', n) or [None, ''])[1]
    if g('resource-id').split('/')[-1] == want or html.unescape(g('text')) == want:
        a, b, c, d = map(int, re.findall(r'\d+', g('bounds')))
        print((a + c) // 2, (b + d) // 2)
        break
PY
}
taps=0
shot() { adb -s "$dev" exec-out screencap -p > "$out/$1.png" 2>/dev/null || true; }
top() { dsh dumpsys activity activities | grep -E -m1 'mResumedActivity|topResumedActivity' || true; }
code() { dsh dumpsys package $P | sed -nE 's/.*versionCode=([0-9]+).*/\1/p' | head -1; }
until_true() { # until_true <seconds> <command ...>: waits until the command succeeds
  local i; for i in $(seq 1 $(( $1 * WAIT / 2 + 1 ))); do "${@:2}" && return 0; sleep 2; done; return 1; }
shows() { dump; grep -qE "$1" "$out/ui.xml" 2>/dev/null; }        # the screen's dump has the pattern
see() { until_true "$1" shows "$2"; }
past_offer() { dump; ! grep -q 'is available' "$out/ui.xml" 2>/dev/null; } # the card (or the screen) has moved on
may_install() { dsh appops get $P REQUEST_INSTALL_PACKAGES | grep -q allow; }
in_app() { top | grep -q "$P/"; }
not_asking() { ! top | grep -q packageinstaller; }
# press <id or text> <what it is> <seconds> <command ...>: one tap, and the command says that it arrived. A tap
# a slow emulator swallowed is made again; it counts once, as the one finger tap it stands for.
press() {
  local n xy
  for n in 1 2 3; do
    dump; xy=$(at "$1"); [ -n "$xy" ] || return 1
    dsh input tap $xy
    if until_true "$3" "${@:4}"; then taps=$((taps + 1)); echo "  tap $taps: $2"; return 0; fi
  done
  return 1
}

# ---- the older build, as after a first install
adb -s "$dev" uninstall $P >/dev/null 2>&1 || true
adb -s "$dev" install "$OLD_APK" >/dev/null
sdkint=$(dsh getprop ro.build.version.sdk); echo "Android $(dsh getprop ro.build.version.release) (API $sdkint), $oldname ($oldcode) -> $newname ($newcode)"
[ "$allowed" = 1 ] && dsh appops set $P REQUEST_INSTALL_PACKAGES allow
[ "$sdkint" -ge 33 ] && dsh pm grant $P android.permission.POST_NOTIFICATIONS # as someone who allowed notifications
adb -s "$dev" logcat -c
dsh am start -n $P/.MainActivity >/dev/null
see 60 'resource-id="[^"]*updBtn"' || { shot no-card; echo "no update card (is the bench reachable from the emulator?)"; exit 1; }
shot 1-offer
echo "the card: $(python3 -c "import re,sys,html;m=re.search(r'text=\"([^\"]*)\" resource-id=\"[^\"]*updText\"',open(sys.argv[1],encoding='utf-8').read());print(html.unescape(m.group(1)) if m else '?')" "$out/ui.xml")"
if [ "$allowed" = 1 ]; then
  press updBtn "Update" 15 past_offer || { shot no-start; echo "Update did nothing: $(top)"; exit 1; }
else
  press updBtn "Update" 15 shows 'text="Allow from this source"' || { shot no-switch; echo "Android's permission page did not open: $(top)"; exit 1; }
fi

# ---- the one-time permission, where it is missing
ended="-"
if [ "$allowed" = 0 ]; then
  shot 2-android-asks-permission
  pid=$(dsh pidof $P || true)
  press "Allow from this source" "the switch on Android's page" 15 may_install || { shot no-permission; echo "the switch did not turn"; exit 1; }
  sleep $(( 2 * WAIT ))
  now=$(dsh pidof $P || true)
  if [ -n "$pid" ] && [ "$now" != "$pid" ]; then ended="yes (Android ended the app at the switch)"; else ended="no"; fi
  dsh input keyevent BACK; taps=$((taps + 1)); echo "  tap $taps: back to the app"
  until_true 30 in_app || { shot no-return; echo "back did not lead to the app: $(top)"; exit 1; }
fi

# ---- the update itself: by itself from here on, unless Android asks
asked=no
for i in $(seq 1 $(( 90 * WAIT ))); do
  [ "$(code)" = "$newcode" ] && break
  if top | grep -q packageinstaller; then
    shot 3-android-asks-update
    if press button1 "yes to Android's own question" 15 not_asking; then asked=yes; fi
  fi
  sleep 2
done
sleep $(( 6 * WAIT )) # the new version is started for "you were replaced", then posts its note
shot 4-after
adb -s "$dev" logcat -d > "$out/logcat.txt" 2>/dev/null || true
dsh dumpsys notification --noredact > "$out/notifications.txt" 2>/dev/null || true
echo
echo "taps:                         $taps"
echo "app ended at the switch:      $ended"
echo "Android asked 'Update?':      $asked"
echo "installed afterwards:         versionCode $(code) (wanted $newcode)"
echo "the app in front by itself:   $(top | grep -q "$P/" && echo yes || echo "no ($(top | sed -E 's/.* u0 ([^ ]+).*/\1/'))")"
echo "note 'Voice Room was updated': $(grep -q 'Voice Room was updated' "$out/notifications.txt" && echo posted || echo "not there")"
echo "what the app logged:"; grep VoiceRoomUpdate "$out/logcat.txt" | sed -E 's/^[0-9-]+ ([0-9:.]+) +[0-9]+ +[0-9]+ . VoiceRoomUpdate: /  \1 /' | tail -8
[ "$(code)" = "$newcode" ]
