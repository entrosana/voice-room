#!/bin/bash
# Builds VoiceRoom.exe on Linux: icon, manifest (per-monitor DPI) and version
# info from winres/winres.json via go-winres, then a windowsgui binary (no
# console window), pure Go (go-webview2 loads WebView2Loader from memory).
set -euo pipefail
cd "$(dirname "$0")"
export PATH="$PATH:/usr/local/go/bin"
# icon: the round Voice Room symbol (site/favicon.svg on a circle), every size Windows uses, from ../assets
go run github.com/tc-hib/go-winres@v0.3.3 make --in winres/winres.json --arch amd64
GOOS=windows GOARCH=amd64 CGO_ENABLED=0 go build -trimpath -ldflags "-H windowsgui -s -w" -o VoiceRoom.exe .
ls -la VoiceRoom.exe
