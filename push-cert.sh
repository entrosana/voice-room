#!/bin/bash
# acme.sh reloadcmd for voice.entrosana.com: copy the (renewed) signaling
# certificate to Metanet. wss-front.mjs notices the new fullchain.pem within
# 30 s and swaps it in without a restart. Key first, chain last, so the file
# the front watches only changes once both halves are in place.
set -euo pipefail
D="$HOME/voice-metanet/tls"
fail() { command -v notify-gi >/dev/null && notify-gi "voice.entrosana.com: cert push to Metanet failed ($1)" || true; echo "push-cert: $1" >&2; exit 1; }
ssh -n metanet 'umask 077; mkdir -p ~/livekit/tls/.incoming' || fail "ssh mkdir"
scp -q "$D/key.pem" "$D/fullchain.pem" metanet:livekit/tls/.incoming/ || fail "scp"
ssh -n metanet 'cd ~/livekit/tls && chmod 600 .incoming/key.pem .incoming/fullchain.pem \
  && mv -f .incoming/key.pem key.pem && mv -f .incoming/fullchain.pem fullchain.pem' || fail "install"
echo "push-cert: installed on Metanet"
