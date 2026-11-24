#!/bin/bash
# acme.sh reloadcmd for voice.entrosana.com: copy the (renewed) certificate
# to the VPS (Metanet dropped 2026-11-24). wss-front.mjs notices the new fullchain.pem within
# 30 s and swaps it in without a restart. Key first, chain last, so the file
# the front watches only changes once both halves are in place.
set -euo pipefail
D="$HOME/voice-metanet/tls"
fail() { command -v notify-gi >/dev/null && notify-gi "voice.entrosana.com: cert push to the VPS failed ($1)" || true; echo "push-cert: $1" >&2; exit 1; }
# Since 2026-11-24 also the Infomaniak VPS (ssh entrosana-vps): same cert for nginx :443 and wss-front :50443.
ssh -n entrosana-vps 'umask 077; mkdir -p /tmp/voice-cert' || fail "vps ssh mkdir"
scp -q "$D/key.pem" "$D/fullchain.pem" entrosana-vps:/tmp/voice-cert/ || fail "vps scp"
ssh -n entrosana-vps 'sudo install -o voiceroom -g voiceroom -m 600 /tmp/voice-cert/key.pem /srv/voice/livekit/tls/key.pem \
  && sudo install -o voiceroom -g voiceroom -m 600 /tmp/voice-cert/fullchain.pem /srv/voice/livekit/tls/fullchain.pem \
  && rm -rf /tmp/voice-cert && sudo systemctl reload nginx' || fail "vps install"
echo "push-cert: installed on the VPS"
