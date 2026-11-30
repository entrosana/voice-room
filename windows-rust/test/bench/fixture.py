# Known starting state for a bench (python3 -I fixture.py [port]): main password "mainpass", owner Boss / ownerpass,
# individual logins Anna / annapw and Ben / benpw, rooms Games (own password "gamespw") and Lounge (none),
# no private rooms. Prints the logins (device tokens) as JSON.
import json, os, re, subprocess, sys, urllib.request, urllib.parse
B = os.path.dirname(os.path.abspath(__file__)); port = sys.argv[1] if len(sys.argv) > 1 else '8790'
SITE = 'http://localhost:' + port; V = os.path.join(B, 'voice-data')
# empty every room on the bench LiveKit first: test clients from an earlier run may still be listed
subprocess.run(['php', '-r', 'require "lib.php"; $c = voice_cfg(); foreach (array_keys(rooms_now($c, true, false) ?? []) as $lk) { twirp($c, "DeleteRoom", ["room" => (string)$lk]); }'], cwd=V, check=False)
for f in ['rooms.json', 'people.json', 'subs.json', 'contacts.json', 'state/ratelimit.json', 'state/joins.log', 'state/feed.json', 'state/rooms-now.json',
          'state/private-muted.json', 'state/calls.json', 'state/ring.json']:
    try: os.remove(os.path.join(V, f))
    except FileNotFoundError: pass
subprocess.run(['php', '-r', 'echo password_hash("mainpass", PASSWORD_BCRYPT), "\\n";'], stdout=open(os.path.join(V, 'password.hash'), 'w'), check=True)
def post(body, cookie=None, path='/join.php', form=False):
    data = urllib.parse.urlencode(body).encode() if form else json.dumps(body).encode()
    req = urllib.request.Request(SITE + path, data=data, method='POST')
    req.add_header('Content-Type', 'application/x-www-form-urlencoded' if form else 'application/json'); req.add_header('Origin', SITE)
    if cookie: req.add_header('Cookie', cookie)
    class NR(urllib.request.HTTPRedirectHandler):
        def redirect_request(self, *a, **k): return None
    try: r = urllib.request.build_opener(NR).open(req); return r.status, r.read(), r.headers
    except urllib.error.HTTPError as e: return e.code, e.read(), e.headers
out = {}
for name, pw in [('Anna', 'annapw'), ('Ben', 'benpw')]:
    o = subprocess.run(['php', os.path.join(V, 'admin.php'), 'person', 'add', name], capture_output=True, text=True).stdout
    key = re.search(r'#k=([A-Za-z0-9_-]+)', o).group(1)
    c, raw, _ = post({'setup': key, 'newpw': pw, 'name': name}); out[name] = json.loads(raw)['login']
c, raw, h = post({'user': 'Boss', 'password': 'ownerpass', 'remember': True})
owner = 'vr_owner=' + re.search(r'vr_owner=([^;]+)', h.get('Set-Cookie', '')).group(1); out['owner_cookie'] = owner
post({'action': 'addroom', 'listed': '1', 'name': 'Games', 'password': 'gamespw'}, owner, '/owner', form=True)
post({'action': 'addroom', 'listed': '1', 'name': 'Lounge', 'password': ''}, owner, '/owner', form=True)
c, raw, _ = post({'rooms': True, 'owner': True}, owner); out['rooms'] = json.loads(raw)['rooms']
print(json.dumps(out, indent=1))
