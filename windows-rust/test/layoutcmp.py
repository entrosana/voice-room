# Lays the native window's boxes (VOICEROOM_BOXES, native-<state>.json) beside the page's own (layout.js,
# web-<state>.json) and lists every part with how far the two are apart. A part passes within 1 px in each
# of left edge, top edge, width and height (for a line of text only its top and height: how wide a line is
# depends on the letters, not on the layout).
# The notification card is the one card whose content differs on purpose (a browser's permission note there,
# Windows' own notifications here): its height is not compared, and what stands under it is measured from
# its lower edge.
#   python3 layoutcmp.py <folder> [tolerance]      exit 1 when a part is further off
import json, sys
D = sys.argv[1]; TOL = float(sys.argv[2]) if len(sys.argv) > 2 else 1.0
# the page's part -> (the window's name for it, kind): 0 a box, 1 a line of text, 2 a box whose height differs
# on purpose, 3 a line of text measured from the notification card's lower edge
MAP = {
    'join': [('.acct-btn', '.acct-btn', 0), ('.mark', '.mark', 0), ('.sub', '.sub', 1), ('h1', 'h1', 1), ('#join', '#join', 0), ('#join h2', 'h2', 1),
             ('#roomLbl', '#roomLbl', 1), ('#roomBtn', '#roomBtn', 0), ('#roomLinkBtn', '.linkbtn', 1), ('#pwFields label', 'label', 1),
             ('#pwFields input', 'input', 0), ('#joinBtn', '.primary', 0), ('.getapp', '.getapp', 1), ('.notify-card', '.notify-card', 2),
             ('.notify-card .qlabel', '.notify-card .qlabel', 1), ('.notify-card .switch', '.switch', 0), ('.credit', '.credit', 3), ('.seclink', '.seclink', 3)],
    'room': [('.mark', '.mark', 0), ('.sub', '.sub', 1), ('h1', 'h1', 1), ('#room', '#room', 0), ('.roomhead', '.roomhead', 0), ('#roomCopyBtn', '.linkbtn', 1),
             ('.opts-btn', '.opts-btn', 0), ('.person', '.person', 0), ('.avwrap', '.avwrap', 0), ('#muteBtn', '.ctl', 0), ('#leaveBtn', '.ctl', 0),
             ('.notify-card', '.notify-card', 2), ('.credit', '.credit', 3), ('.seclink', '.seclink', 3)],
    'options': [('.opts-btn', '.opts-btn', 0), ('.opts-body', '.opts-body', 0), ('.opts-body .qlabel', '.qlabel', 1), ('.picker', '.picker', 0), ('.seg', '.seg', 0),
                ('.opts-body .qinfo', '.qinfo', 1), ('.range', '.range', 0), ('.vnum', '.vnum', 1), ('.person', '.person', 0), ('#muteBtn', '.ctl', 0),
                ('#leaveBtn', '.ctl', 0), ('#room', '#room', 0)],
    'login': [('#login', '.card', 0), ('#login h2', 'h2', 1), ('#loginForm > label:not(.check)', 'label', 1), ('#loginForm > input', 'input', 0),
              ('#loginForm .check', '.check', 1), ('#loginForm .primary', '.primary', 0), ('#loginForm .occ', '.occ', 1), ('#loginCancel', '.linkbtn', 1)],
    'account': [('#account', '.card', 0), ('#account h2', 'h2', 1), ('#accountForm > label', 'label', 1), ('#accountForm > input', 'input', 0),
                ('#accountForm .occ', '.occ', 1), ('#accountForm .primary', '.primary', 0), ('#accountCancel', '.linkbtn', 1)],
    'private': [('#private', '.card', 0), ('#private h2', 'h2', 1), ('#private > .occ', '.occ', 1), ('#privForm > label:not(.check)', 'label', 1),
                ('#privForm > input', 'input', 0), ('#privForm .occ', '.occ', 1), ('#privForm .check', '.check', 1), ('#privSave', '.primary', 0),
                ('#privCancel', '.linkbtn', 1)],
    'copied': [('#join', '#join', 0), ('#roomLinkBtn', '.linkbtn', 1), ('#joinBtn', '.primary', 0), ('#joinMsg', '.msg', 1), ('.getapp', '.getapp', 1)],
    'nomic': [('#room', '#room', 0), ('.person', '.person', 0), ('.pstate', '.pstate', 1), ('#muteBtn', '.ctl', 0), ('#leaveBtn', '.ctl', 0),
              ('#roomMsg', '.msg', 1), ('#micRetry', '#micRetry', 0)],
}
bad = 0
for state, parts in MAP.items():
    try:
        web = json.load(open(f'{D}/web-{state}.json')); nat = json.load(open(f'{D}/native-{state}.json'))
    except FileNotFoundError as e:
        print(f'== {state}: {e.filename} is missing'); bad += 1; continue
    print(f'== {state}   (page | window; off by: left, top, width, height)')
    used = {}
    foot = lambda boxes, key, name: next((b['y'] + b['h'] for b in boxes if b[key] == name), 0.0)
    wfoot, nfoot = foot(web, 'sel', '.notify-card'), foot(nat, 'name', '.notify-card')
    for sel, name, text in parts:
        ws = [b for b in web if b['sel'] == sel]; ns = [b for b in nat if b['name'] == name]
        for w in ws:
            k = used.get(name, 0); used[name] = k + 1
            label = sel if len(ws) == 1 else f'{sel} [{w["i"]}]'
            if k >= len(ns):
                print(f'  MISSING {label:26s} the window has no such part'); bad += 1; continue
            n = ns[k]
            d = [n['x'] - w['x'], n['y'] - w['y'], n['w'] - w['w'], n['h'] - w['h']]
            if text == 3:
                d[1] = (n['y'] - nfoot) - (w['y'] - wfoot)
            check = [d[1], d[3]] if text in (1, 3) else d[:3] if text == 2 else d
            ok = all(abs(v) <= TOL for v in check)
            bad += not ok
            print(f'  {"ok  " if ok else "OFF "} {label:26s} y {w["y"]:7.2f} h {w["h"]:6.2f} | y {n["y"]:7.2f} h {n["h"]:6.2f}   {d[0]:+6.2f} {d[1]:+6.2f} {d[2]:+6.2f} {d[3]:+6.2f}')
print('all parts within %.1f px' % TOL if not bad else '%d part(s) further off than %.1f px' % (bad, TOL))
sys.exit(1 if bad else 0)
