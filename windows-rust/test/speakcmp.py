# Lays the lit row of a speaking person in the web page's pictures beside the one in the native window's
# (speakrow.sh): the colour across the row's edges, averaged along the edge and over the pictures, outwards
# (the glow) and inwards (the light that falls into the row). Passes within 4 of 255.
#   python3 speakcmp.py <folder>      exit 1 otherwise
import sys
import numpy as np
from PIL import Image
D = sys.argv[1]
SEAL = np.array([0x2b, 0xd4, 0xe8])
def lit_rows(img):   # rows 70 px high whose upper and lower border are in the seal's colour
    ys = [y for y in range(270, 600) if np.abs(img[y, 235] - SEAL).max() < 10]
    return [(a, a + 69) for a in ys if a + 69 in ys]
def profiles(img, top, bottom):
    x0, x1 = 140, 330
    return ([img[top - 1 - i, x0:x1].mean(axis=0) for i in range(16)], [img[top + 1 + i, x0:x1].mean(axis=0) for i in range(12)],
            [img[top + 20:bottom - 20, 44 - 1 - i].mean(axis=0) for i in range(12)], [img[bottom + 1 + i, x0:x1].mean(axis=0) for i in range(7)])
found = {'web': [], 'native': []}
for name, n in (('web', 6), ('native', 12)):
    for i in range(n):
        try:
            img = np.asarray(Image.open(f'{D}/{name}-speak-{i}.png').convert('RGB')).astype(float)
        except FileNotFoundError:
            continue
        rows = lit_rows(img)
        if len(rows) == 1:
            found[name].append(profiles(img, *rows[0]))
print(f'pictures with one lit row: page {len(found["web"])}, window {len(found["native"])}')
if not found['web'] or not found['native']:
    print('no lit row in one of the two: nothing compared'); sys.exit(1)
bad = 0
for k, where in enumerate(('around it, above', 'inside, under its upper border', 'around it, left', 'around it, below')):
    a = np.mean([p[k] for p in found['web']], axis=0); b = np.mean([p[k] for p in found['native']], axis=0)
    worst = np.abs(a - b).max()
    ok = worst <= 4.0
    bad += not ok
    print(f'{"ok  " if ok else "OFF "} {where}: largest difference {worst:.1f} of 255, mean {np.abs(a - b).mean():.1f}')
print('the lit row is the page\'s' if not bad else f'{bad} side(s) off')
sys.exit(1 if bad else 0)
