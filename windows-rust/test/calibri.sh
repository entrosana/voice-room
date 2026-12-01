#!/bin/bash
# The Windows font path, on Linux: Windows' Calibri is said to carry other height numbers than its twin
# Carlito that comes with the app (hhea 1536 / -512 / 452 instead of 1950 / -550 / 0). Here a copy of
# Carlito gets those numbers and is put where the app looks for the system's Calibri (%WINDIR%\Fonts). The
# app must then draw every state exactly as with its own font: not one pixel different.
#   test/calibri.sh [dark|light]      needs the layout check's needs (test/layout.sh); exit 1 on a difference
set -uo pipefail
H=$(cd "$(dirname "$0")" && pwd)
look=${1:-dark}
OUT=${OUT:-$H/out}
mkdir -p "$OUT/winfonts/Fonts"
python3 - "$H/../assets/fonts" "$OUT/winfonts/Fonts" <<'PY'
import struct, sys
src, dst = sys.argv[1], sys.argv[2]
for a, b in (('Carlito-Regular', 'calibri'), ('Carlito-Bold', 'calibrib')):
    f = bytearray(open(f'{src}/{a}.ttf', 'rb').read())
    for i in range(struct.unpack('>H', f[4:6])[0]):
        tag, _, off, _ = struct.unpack('>4sIII', f[12 + 16 * i:28 + 16 * i])
        if tag == b'hhea':
            f[off + 4:off + 10] = struct.pack('>hhh', 1536, -512, 452)
    open(f'{dst}/{b}.ttf', 'wb').write(f)
PY
OUT="$OUT/own" "$H/layout.sh" "$look" > "$OUT/calibri-own.txt" 2>&1
WINDIR="$OUT/winfonts" OUT="$OUT/calibri" "$H/layout.sh" "$look" > "$OUT/calibri-like.txt" 2>&1
grep -a -h "system's font" "$OUT/calibri/layout-$look/native-join.log" | head -1 | cut -d']' -f2-
python3 - "$OUT/own/layout-$look" "$OUT/calibri/layout-$look" <<'PY'
import sys
import numpy as np
from PIL import Image
a, b = sys.argv[1], sys.argv[2]
bad = 0
# not the two states with the app's test tone in the room: its ring, the header's ring and the birds move
for st in ('join', 'copied', 'login', 'account', 'private', 'nomic'):
    try:
        x = np.asarray(Image.open(f'{a}/native-{st}.png').convert('RGB')).astype(int)
        y = np.asarray(Image.open(f'{b}/native-{st}.png').convert('RGB')).astype(int)
    except FileNotFoundError as e:
        print(f'{st}: {e.filename} is missing'); bad += 1; continue
    n = int((np.abs(x - y).max(axis=2) > 0).sum()) if x.shape == y.shape else -1
    bad += n != 0
    print(f'{"ok  " if n == 0 else "OFF "} {st:8s} {n} pixel(s) differ')
print('with Calibri\'s numbers the window is drawn as with its own font' if not bad else f'{bad} state(s) differ')
sys.exit(1 if bad else 0)
PY
