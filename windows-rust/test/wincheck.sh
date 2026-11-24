#!/bin/bash
# Type-checks the app's Windows-only code (the notification icon with the microphone's keys for every
# window, the plop, the updater's wait) for Windows on a machine that cannot build the Windows program:
# test/wincheck/ takes those source files as they are, with stand-ins around them. It needs only Rust's
# Windows target (rustup target add x86_64-pc-windows-msvc), no Microsoft SDK, and it builds nothing that
# runs. The real proof stays the Windows build and a run on Windows.
#   test/wincheck.sh        exit 1 when the code does not type-check
set -euo pipefail
H=$(cd "$(dirname "$0")" && pwd)
# the updater's wait_for, cut out of update.rs (the rest of that file needs the whole app)
sed -n '/^pub fn wait_for/,/^}/p' "$H/../src/app/update.rs" > "$H/wincheck/src/wait_for.rs"
[ -s "$H/wincheck/src/wait_for.rs" ] || { echo "update.rs has no wait_for any more"; exit 1; }
cd "$H/wincheck"
cargo check --target x86_64-pc-windows-msvc "$@"
echo "the Windows-only code type-checks"
