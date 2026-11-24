#!/bin/bash
# Builds the Voice Room APK with e14's toolchain (~/android-toolchain).
#   ./build.sh               signed release: app/build/outputs/apk/release/app-release.apk
#                            (key: keystore/voiceroom.jks, password in pass sygnif/voice-room/VOICE_APK_KEYSTORE_PASS;
#                             same key as v1, so it installs as an update); more Gradle arguments follow, e.g. for
#                             a test build -Pvcode=N -Pvname=NAME -Pupdates=download/onetap/ (app/build.gradle.kts)
#   ./build.sh --debug-x86   debug build for the x86_64 emulator, used by test/smoke.sh; more Gradle
#                            arguments follow, e.g. -Psite=http://10.0.2.2:8791 (a test server, debug only)
# Upload: rsync -t --chmod=F644 --partial-dir=.rsync-partial app/build/outputs/apk/release/app-release.apk \
#           metanet:voice.entrosana.com/download/VoiceRoom.apk     (17 MB took 10 s on 2026-11-09)
set -euo pipefail
cd "$(dirname "$0")"
export JAVA_HOME=~/android-toolchain/jdk ANDROID_HOME=~/android-toolchain/sdk ANDROID_SDK_ROOT=~/android-toolchain/sdk
G=~/android-toolchain/gradle/bin/gradle
if [ "${1:-}" = "--debug-x86" ]; then
  $G --no-daemon --console=plain -q assembleDebug -Pabis=x86_64 "${@:2}"
  ls -la app/build/outputs/apk/debug/app-debug.apk
else
  export VR_KEYSTORE="$PWD/keystore/voiceroom.jks"
  VR_KS_PASS="$(pass show sygnif/voice-room/VOICE_APK_KEYSTORE_PASS | head -1)"; export VR_KS_PASS
  $G --no-daemon --console=plain -q assembleRelease "$@"
  ~/android-toolchain/sdk/build-tools/34.0.0/apksigner verify --print-certs app/build/outputs/apk/release/app-release.apk | grep SHA-256
  ls -la app/build/outputs/apk/release/app-release.apk
fi
