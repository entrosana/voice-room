#!/usr/bin/env python3
"""Builds the app's assets from the current Voice Room's own files, so the native app looks the same:
   - the icons of the page (site/index.php, site/style.css) as small SVG files, white, tinted by the app
   - the page's fonts as TTF: Inconsolata (the page's own woff2, weights 400 and 600) and Carlito, the
     metric twin of Calibri, for systems without Calibri
   - the app icon: the current round icon plus an amber dot, the mark that tells this app from the current one
   Run from anywhere: python3 -I assets/prepare.py   (needs fontTools with brotli, Pillow, ImageMagick's convert)"""
import io, os, re, shutil, subprocess, sys
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer
from PIL import Image, ImageDraw

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, '..', '..'))
html = io.open(os.path.join(REPO, 'site', 'index.php'), encoding='utf-8').read()
css = io.open(os.path.join(REPO, 'site', 'style.css'), encoding='utf-8').read()
NS = 'xmlns="http://www.w3.org/2000/svg"'

def write(name, text):
    io.open(os.path.join(HERE, 'icons', name), 'w', encoding='utf-8').write(text)

def after(marker, what=r'<svg[^>]*>.*?</svg>'):
    i = max(0, html.index(marker) - 8)   # the marker may sit inside the <svg ...> tag itself
    return re.search(what, html[i:], re.S).group(0)

def path_of(svg):
    return re.search(r'<path d="([^"]+)"', svg).group(1)

# the room mark, in its own colours (cyan with the page's opacities)
logo = after('<span class="mark"')
logo = logo.replace('<svg ', f'<svg {NS} ', 1).replace('currentColor', '#2bd4e8')
write('logo.svg', logo)

def filled(name, d, box='0 0 24 24'):
    write(name, f'<svg {NS} viewBox="{box}"><path fill="#ffffff" d="{d}"/></svg>')

filled('mic.svg', path_of(after('id="joinBtn"')))
filled('mic-off.svg', path_of(after('class="ico-off"', r'<svg class="ico-off"[^>]*>.*?</svg>')))
filled('leave.svg', path_of(after('id="leaveBtn"')))
filled('options.svg', path_of(after('class="opts-ico"', r'<svg class="opts-ico"[^>]*>.*?</svg>')))
ent = after('aria-label="entrosana"')
inner = re.search(r'<svg[^>]*>(.*)</svg>', ent, re.S).group(1)
write('entrosana.svg', f'<svg {NS} viewBox="' + re.search(r'viewBox="([^"]+)"', ent).group(1) + f'" fill="#ffffff">{inner}</svg>')
lock = re.search(r"\.e2ee::before \{.*?%3Cpath d='([^']+)'", css, re.S).group(1)
filled('lock.svg', lock)
write('chevron.svg', f'<svg {NS} viewBox="0 0 12 8"><path d="M1 1.5l5 5 5-5" fill="none" stroke="#ffffff" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>')
js = io.open(os.path.join(REPO, 'site', 'app.js'), encoding='utf-8').read()
m = re.search(r"setAttribute\('viewBox', '([0-9 ]+)'\);\s*check\.setAttribute\('class', 'rcheck'\).*?<path d=\"([^\"]+)\"", js, re.S)
box, d = m.group(1), m.group(2)
write('check.svg', f'<svg {NS} viewBox="{box}"><path d="{d}" fill="none" stroke="#ffffff" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>')

# fonts
src = os.path.join(REPO, 'site', 'inconsolata-latin.woff2')
for weight, name in ((400, 'Inconsolata-Regular.ttf'), (600, 'Inconsolata-SemiBold.ttf')):
    f = TTFont(src)
    f = instancer.instantiateVariableFont(f, {'wght': weight})
    f.flavor = None
    f.save(os.path.join(HERE, 'fonts', name))
for name in ('Carlito-Regular.ttf', 'Carlito-Bold.ttf'):
    found = subprocess.run(['fc-match', '-f', '%{file}', name.replace('-', ':style=').replace('.ttf', '')], capture_output=True, text=True).stdout
    cand = os.path.expanduser(os.path.join('~/.local/share/fonts', name))
    shutil.copyfile(cand if os.path.exists(cand) else found, os.path.join(HERE, 'fonts', name))

# the app icon: the current one plus an amber dot at the lower right (dark rim around it)
sizes = (16, 20, 24, 32, 40, 48, 64, 128, 256)
pngs = []
for s in sizes:
    im = Image.open(os.path.join(REPO, 'assets', f'voice-room-round-{s}.png')).convert('RGBA')
    big = im.resize((s * 8, s * 8), Image.LANCZOS)
    d = ImageDraw.Draw(big)
    r = (0.19 if s <= 48 else 0.15) * s * 8   # radius of the dot: bolder on the small sizes, where it must still read
    cx = cy = s * 8 - r - 0.02 * s * 8
    rim = 0.055 * s * 8
    d.ellipse((cx - r - rim, cy - r - rim, cx + r + rim, cy + r + rim), fill=(27, 30, 36, 255))
    d.ellipse((cx - r, cy - r, cx + r, cy + r), fill=(217, 164, 65, 255))
    out = big.resize((s, s), Image.LANCZOS)
    p = os.path.join(HERE, 'icons', f'app-{s}.png'); out.save(p); pngs.append(p)
subprocess.run(['convert', *pngs, os.path.join(HERE, '..', 'res', 'voiceroom-native.ico')], check=True)
# the room's two sounds, the owner's own files: a plop when someone joins, the same backwards when someone leaves
for name in ('plopp-join.wav', 'plopp-leave.wav'):
    shutil.copyfile(os.path.join(REPO, 'site', name), os.path.join(HERE, name))
print('assets written:', ', '.join(sorted(os.listdir(os.path.join(HERE, 'icons')))))
print('fonts:', ', '.join(f"{n} {os.path.getsize(os.path.join(HERE, 'fonts', n)) // 1024} KB" for n in sorted(os.listdir(os.path.join(HERE, 'fonts')))))
