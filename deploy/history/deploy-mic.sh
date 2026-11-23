#!/bin/bash
# Put the microphone picker live once the live room is empty (owner: no page
# changes while people are in). Order style.css, index.php, app.js: a page
# loaded in between never pairs the new app.js with the old index.php.
set -u
SITE=~/voice-metanet/site
FILES="style.css index.php app.js"
for i in $(seq 1 1440); do            # once a minute, up to 24 h
  w=$(ssh metanet 'php ~/voice-data/admin.php who' 2>&1)
  if printf '%s\n' "$w" | grep -q ": empty$"; then
    for f in $FILES; do
      rsync -t "$SITE/$f" metanet:voice.entrosana.com/ || { echo "upload of $f failed at $(date +%H:%M)"; exit 1; }
    done
    here=$(cd "$SITE" && md5sum $FILES | awk '{print $1}' | tr '\n' ' ')
    there=$(ssh metanet "cd voice.entrosana.com && md5sum $FILES" | awk '{print $1}' | tr '\n' ' ')
    page=$(curl -s https://voice.entrosana.com/)
    js=$(curl -s "https://voice.entrosana.com/$(printf '%s' "$page" | grep -o 'app\.js?v=[0-9]*' | head -1)")
    echo "deployed at $(date +%H:%M) (room empty); files identical: $([ "$here" = "$there" ] && echo yes || echo NO); live page has the picker: $(printf '%s' "$page" | grep -c 'id="micSel"'); live app.js has renderMics: $(printf '%s' "$js" | grep -c 'async function renderMics')"
    exit 0
  fi
  sleep 60
done
echo "the room was never empty within 24 h; nothing deployed"
