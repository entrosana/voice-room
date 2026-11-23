# The paint check: the page's pictures (layout.js) against the native window's (layout.sh), colour by colour.
# layout.sh checks where the parts are; this checks how they are painted:
#   - each state's whole picture: the mean difference, with the notification card and what stands under it
#     left out (that card's content differs on purpose)
#   - the shadows around the card and around the Join button: the colour across each edge, averaged along
#     the edge so that the ground's grain averages out, page against window
# Passes when every picture's mean difference is under 6 of 255 (what is left is the letters: two programs
# never draw the same letter with the same pixels), the card's shadow is within 2 on every side and the
# Join button's glow within 6.
#   python3 paintcmp.py <folder of layout.sh>      exit 1 otherwise
import json, sys
import numpy as np
from PIL import Image
D = sys.argv[1]
bad = 0
def load(st):
    a = np.asarray(Image.open(f'{D}/web-{st}.png').convert('RGB')).astype(float)
    b = np.asarray(Image.open(f'{D}/native-{st}.png').convert('RGB')).astype(float)
    return a, b, json.load(open(f'{D}/web-{st}.json')), json.load(open(f'{D}/native-{st}.json'))
for st in ('join', 'copied', 'room', 'options', 'login', 'account', 'private', 'nomic'):
    try:
        a, b, web, nat = load(st)
    except FileNotFoundError as e:
        print(f'{st}: {e.filename} is missing'); bad += 1; continue
    h = min(a.shape[0], b.shape[0])
    # down to the notification card, where there is one
    cut = [x['y'] for x in web if x['sel'] == '.notify-card'] + [x['y'] for x in nat if x['name'] == '.notify-card']
    if cut: h = int(min(h, min(cut)))
    d = np.abs(a[:h] - b[:h])
    ok = d.mean() < 6.0
    bad += not ok
    print(f'{"ok  " if ok else "OFF "} {st:8s} mean difference {d.mean():.2f} of 255, {100 * (d.max(axis=2) > 24).mean():.1f} % of pixels off by more than 24')
def profile(img, box, side, out=22, inn=2):
    x, y, w, h = (int(round(box[k])) for k in 'xywh')
    if side == 'below': return [img[y + h + i, x + w // 4: x + 3 * w // 4].mean(axis=0) for i in range(-inn, out)]
    if side == 'above': return [img[y - 1 - i, x + w // 4: x + 3 * w // 4].mean(axis=0) for i in range(-inn, 10)]
    return [img[y + h // 4: y + 3 * h // 4, x - 1 - i].mean(axis=0) for i in range(-inn, 12)]
try:
    a, b, web, nat = load('join')
    for sel, name, most in (('#join', '#join', 2.0), ('#joinBtn', '.primary', 6.0)):
        w = [x for x in web if x['sel'] == sel][0]; n = [x for x in nat if x['name'] == name][0]
        for side in ('below', 'above', 'left'):
            dif = max(np.abs(p - q).max() for p, q in zip(profile(a, w, side), profile(b, n, side)))
            ok = dif <= most
            bad += not ok
            print(f'{"ok  " if ok else "OFF "} {sel} shadow {side}: largest difference {dif:.1f} of 255')
except (FileNotFoundError, IndexError) as e:
    print('the join state is missing:', e); bad += 1
# the open Options: one line in the seal's colour between its head and its body
try:
    a, b, web, nat = load('options')
    for img, boxes, key, name, who in ((a, web, 'sel', '.opts-btn', 'page'), (b, nat, 'name', '.opts-btn', 'window')):
        box = [x for x in boxes if x[key] == name][0]
        y = int(round(box['y'] + box['h'])) - 1
        row = img[y, int(box['x']) + 40: int(box['x'] + box['w']) - 40]
        ok = bool((np.abs(row - np.array([0x2b, 0xd4, 0xe8])).max(axis=1) < 12).all())
        bad += not ok
        print(f'{"ok  " if ok else "OFF "} {who}: the line under the open Options head')
except (FileNotFoundError, IndexError) as e:
    print('the options state is missing:', e); bad += 1
print('painted as the page' if not bad else f'{bad} check(s) off')
sys.exit(1 if bad else 0)
