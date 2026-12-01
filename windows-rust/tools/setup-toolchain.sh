#!/bin/bash
# Sets up what build.sh needs on a fresh Ubuntu 24.04 (a cloud session, another PC), like e14's
# ~/rust-toolchain: Rust 1.100.0, clang/lld 21 (LiveKit's webrtc-sys needs clang 21 or later on Linux),
# the Linux libraries WebRTC links against, and for Windows builds the msvc target and cargo-xwin 0.23.1.
# Writes ~/rust-toolchain/env.sh (only when there is none), which build.sh sources.
#
#   tools/setup-toolchain.sh            Linux build and unit tests
#   tools/setup-toolchain.sh windows    also the Windows cross build
#
# Windows: the first `cargo xwin build` downloads Microsoft's C runtime and Windows SDK, which means accepting
# Microsoft's Visual Studio Build Tools licence (https://visualstudio.microsoft.com/license-terms/mlt031519/).
# The owner accepted it for e14 on 2026-11-18. Ask him before doing it anywhere else.
#
# Written 2026-11-23 from how e14 was set up; not yet run anywhere else: fix it where it fails.
set -euo pipefail
what=${1:-linux}
SUDO=""; [ "$(id -u)" = 0 ] || SUDO="sudo"

# clang, lld and llvm 21 from apt.llvm.org (clang-cl, lld-link, llvm-lib, llvm-rc are in /usr/lib/llvm-21/bin)
if [ ! -x /usr/lib/llvm-21/bin/clang ]; then
  curl -fsSL https://apt.llvm.org/llvm.sh -o /tmp/llvm.sh
  $SUDO bash /tmp/llvm.sh 21
  $SUDO apt-get install -y clang-21 lld-21 llvm-21
fi
# what LiveKit's WebRTC links against on Linux, plus a virtual display for the window tests
$SUDO apt-get install -y pkg-config libssl-dev libx11-dev libxext-dev libxfixes-dev libxdamage-dev libxcomposite-dev \
  libxrandr-dev libxtst-dev libgl1-mesa-dev libdrm-dev libgbm-dev libglib2.0-dev libpulse-dev libasound2-dev \
  xvfb xdotool imagemagick || echo "some packages are missing: if linking fails with -lX, install its -dev package"

# Rust (the version e14 builds with)
if ! command -v rustup >/dev/null 2>&1 && [ ! -x "$HOME/.cargo/bin/rustup" ]; then
  curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain 1.100.0
fi
export PATH="$HOME/.cargo/bin:$PATH"
rustup toolchain install 1.100.0 --profile minimal
rustup default 1.100.0

if [ "$what" = windows ]; then
  rustup target add x86_64-pc-windows-msvc
  cargo install cargo-xwin --version 0.23.1 --locked
fi

mkdir -p "$HOME/rust-toolchain"
if [ ! -f "$HOME/rust-toolchain/env.sh" ]; then
  cat > "$HOME/rust-toolchain/env.sh" <<'ENV'
# written by windows-rust/tools/setup-toolchain.sh: the tools build.sh needs
export PATH="/usr/lib/llvm-21/bin:$HOME/.cargo/bin:$PATH"
export CC=clang CXX=clang++
ENV
fi
echo "ready: . ~/rust-toolchain/env.sh, then ./build.sh linux (or windows), cargo test --bin voiceroom"
