#!/bin/bash
# Builds the native client on Linux (e14), for Linux and for Windows, without root.
#   ./build.sh            both
#   ./build.sh linux      target/release/voiceroom (the app) and voiceroom-cli (the console test tool)
#   ./build.sh windows    dist/VoiceRoomNative.exe and dist/voiceroom-cli.exe (each one file, nothing beside it)
#
# On e14 it uses the user-level toolchain in ~/rust-toolchain (set up 2026-11-18); on another machine set up
# the same with tools/setup-toolchain.sh first, or have the tools on PATH:
#   rustup + Rust stable with target x86_64-pc-windows-msvc     (RUSTUP_HOME/CARGO_HOME inside it)
#   LLVM 21 (clang, clang-cl, lld-link, llvm-lib): Ubuntu 24.04 packages from apt.llvm.org, unpacked, not installed.
#       LiveKit's webrtc-sys needs clang 21 or later on Linux (it compiles against Chromium's own libc++).
#   cargo-xwin, which fetches Microsoft's C runtime and Windows SDK into ~/rust-toolchain/xwin on first use.
#       Those files are under Microsoft's Visual Studio Build Tools licence, accepted by the owner on 2026-11-18:
#       https://visualstudio.microsoft.com/license-terms/mlt031519/
# The WebRTC library itself comes prebuilt from LiveKit (webrtc-sys downloads it on the first build).
set -euo pipefail
cd "$(dirname "$0")"
if [ -f "$HOME/rust-toolchain/env.sh" ]; then . "$HOME/rust-toolchain/env.sh"; fi   # e14; elsewhere: tools/setup-toolchain.sh
what=${1:-both}
if [ "$what" = linux ] || [ "$what" = both ]; then
  nice -n 10 cargo build --release
  ls -la target/release/voiceroom target/release/voiceroom-cli
fi
if [ "$what" = windows ] || [ "$what" = both ]; then
  # .cargo/config.toml links Microsoft's C runtime into the EXEs (crt-static); build.rs adds icon and version
  nice -n 10 cargo xwin build --release --target x86_64-pc-windows-msvc
  mkdir -p dist
  cp target/x86_64-pc-windows-msvc/release/voiceroom.exe dist/VoiceRoomNative.exe      # the app with its window
  cp target/x86_64-pc-windows-msvc/release/voiceroom-cli.exe dist/voiceroom-cli.exe   # the console test tool
  (cd dist && sha256sum VoiceRoomNative.exe voiceroom-cli.exe > SHA256SUMS.txt && cat SHA256SUMS.txt)
  ls -la dist/*.exe
fi
