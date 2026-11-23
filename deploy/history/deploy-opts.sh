#!/bin/bash
# The Options drop-down live (2026-11-17). Only on Gianson's OK. A page update disconnects no one; a
# reload (or reopening the Windows app) shows it. Guard: the live .htaccess must be ours without the
# opts.js entry, and app.js isn't touched (the Functions session's). Order: opts.js (new), .htaccess (lets
# it through), style.css, then index.php (markup + the script tag; no-cache, so no old page meets the new
# styles for long). `--check` runs the guard only.
set -euo pipefail
V=~/voice-metanet
S=$(cd "$(dirname "$0")" && pwd)
m() { ssh -n -o ConnectTimeout=15 metanet "$@"; }
cd "$V"
want=$(sed 's/|opts\\\.js|/|/' site/.htaccess | md5sum | cut -d' ' -f1)
live=$(m 'md5sum ~/voice.entrosana.com/.htaccess' | cut -d' ' -f1)
[ "$want" = "$live" ] || { echo "STOP: live .htaccess is not ours minus opts.js; someone changed it, merge first"; exit 1; }
echo "guard passes: live .htaccess = ours without the opts.js entry"
[ "${1:-}" = "--check" ] && exit 0
A=$V/archive/pre-opts-$(date +%Y%m%d-%H%M)
mkdir -p "$A"
for f in .htaccess index.php style.css; do rsync -t "metanet:voice.entrosana.com/$f" "$A/"; done
echo "backup of the live files: $A"
echo "in the rooms before: $(m 'php ~/voice-data/admin.php who' 2>&1 | head -3 | tr '\n' ' ')"
files="opts.js .htaccess style.css index.php"
for f in $files; do rsync -t --chmod=F644 "site/$f" metanet:voice.entrosana.com/; done
here=$(cd site && md5sum $files | awk '{print $1}' | tr '\n' ' ')
there=$(m "cd ~/voice.entrosana.com && md5sum $files" | awk '{print $1}' | tr '\n' ' ')
echo "files identical on Metanet: $([ "$here" = "$there" ] && echo yes || echo NO)"
m 'php -l ~/voice.entrosana.com/index.php >/dev/null && echo "index.php: no syntax errors"'
NODE_PATH=/home/g2thek/browser-harness/node_modules OUT="$S/liveopts.png" node "$S/liveopts.js"
echo "in the rooms after: $(m 'php ~/voice-data/admin.php who' 2>&1 | head -3 | tr '\n' ' ')"
