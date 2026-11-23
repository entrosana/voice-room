# Owner password cap across all addresses (SECURITY-HARDENING.md item 1), on the bench only.
import json, os, re, subprocess, sys, urllib.request, urllib.parse
B = os.path.dirname(os.path.abspath(__file__)); SITE = 'http://localhost:8790'; V = os.path.join(B, 'voice-data')
ok = True
def check(label, cond, extra=''):
    global ok; ok &= bool(cond); print(('PASS ' if cond else 'FAIL ') + label + ('  ' + extra if extra else ''))
def post(body, cookie=None, path='/join.php', form=False):
    data = urllib.parse.urlencode(body).encode() if form else json.dumps(body).encode()
    req = urllib.request.Request(SITE + path, data=data, method='POST')
    req.add_header('Content-Type', 'application/x-www-form-urlencoded' if form else 'application/json'); req.add_header('Origin', SITE)
    if cookie: req.add_header('Cookie', cookie)
    class NR(urllib.request.HTTPRedirectHandler):
        def redirect_request(self, *a, **k): return None
    try: r = urllib.request.build_opener(NR).open(req); return r.status, r.read(), r.headers
    except urllib.error.HTTPError as e: return e.code, e.read(), e.headers
def get(path, cookie):
    req = urllib.request.Request(SITE + path); req.add_header('Cookie', cookie)
    return urllib.request.urlopen(req).read().decode()
def new_ip(): open(os.path.join(V, 'state/ratelimit.json'), 'w').write('{}')   # the next "address"
def state(): return json.loads(subprocess.run(['php', '-r', 'require "lib.php"; echo json_encode(owner_pw_state());'], cwd=V, capture_output=True, text=True).stdout)
def log(): return open(os.path.join(V, 'state/joins.log')).read()

fx = json.loads(subprocess.run(['python3', '-I', os.path.join(B, 'fixture.py'), '8790'], capture_output=True, text=True).stdout)
owner = fx['owner_cookie']
for f in ['state/owner-fails.json']:
    try: os.remove(os.path.join(V, f))
    except FileNotFoundError: pass
KEY = 'benchOwnerLinkKey_' + 'x' * 20
subprocess.run(['php', os.path.join(V, 'admin.php'), 'ownerkey'], input=KEY + '\n', text=True, capture_output=True, check=True)
new_ip()
c, raw, _ = post({'user': 'Nobody', 'password': 'x'})
check('a wrong non-owner login does not count for the owner', c == 401 and state()['fails'] == 0)
for i in range(7): post({'user': 'Boss', 'password': f'wrong{i}'})
check('7 wrong owner passwords on the room page are counted', state() == {'fails': 7, 'locked': 0}, json.dumps(state()))
new_ip()
for i in range(7):
    c, raw, _ = post({'action': 'login', 'username': 'Boss', 'password': f'bad{i}'}, path='/owner', form=True)
check('7 more on the owner page (another address) are counted too', state() == {'fails': 14, 'locked': 0} and b'Wrong username or password' in raw, json.dumps(state()))
dash = get('/owner', owner)
check('the owner page shows the count', '14 wrong in the last 24 hours (it pauses at 20)' in dash)
new_ip()
for i in range(6): post({'user': 'Boss', 'password': f'again{i}'})
st = state()
check('the 20th wrong password pauses owner password sign-in', st['fails'] == 20 and st['locked'] > 0, json.dumps(st))
check('the join log says so (once)', log().count('OWNER LOCKED') == 1, re.findall(r'OWNER LOCKED[^\n]*', log())[0][:110])
new_ip()
c, raw, _ = post({'user': 'Boss', 'password': 'ownerpass'})
check('paused: the RIGHT password on the room page is refused (423)', c == 423 and json.loads(raw)['error'] == 'owner_locked', str(c))
c, raw, h = post({'action': 'login', 'username': 'Boss', 'password': 'ownerpass'}, path='/owner', form=True)
check('paused: the right password on the owner page is refused, no cookie', c == 200 and b'paused after too many wrong tries' in raw and 'vr_owner' not in (h.get('Set-Cookie') or ''))
c, raw, _ = post({'user': 'Anna', 'password': 'annapw'})
check('individual logins are not affected', c == 200 and json.loads(raw).get('login'))
dash = get('/owner', owner)
check('a device already signed in stays signed in, and sees the pause + Reopen', 'Your owner account' in dash and 'paused since' in dash and 'Reopen password sign-in' in dash)
c, raw, h = post({'action': 'pwreopen'}, owner, '/owner', form=True)
check('Reopen on the owner page opens it again', c == 303 and state() == {'fails': 0, 'locked': 0} and 'OWNER password sign-in reopened (owner page)' in log())
c, raw, h = post({'user': 'Boss', 'password': 'ownerpass'})
check('the right password works again', c == 200 and json.loads(raw).get('login') == 'owner')
for k in range(3):   # pause it again from three "addresses"
    new_ip()
    for i in range(7): post({'user': 'Boss', 'password': f'r{k}{i}'})
check('paused again', state()['locked'] > 0)
new_ip()
c, raw, h = post({'action': 'keylogin', 'key': KEY}, path='/owner', form=True)
check('signing in with the owner link reopens it', c == 204 and state() == {'fails': 0, 'locked': 0} and 'OWNER password sign-in reopened (owner link)' in log())
out = subprocess.run(['php', os.path.join(V, 'admin.php'), 'ownerunlock'], capture_output=True, text=True).stdout.strip()
check('CLI ownerunlock when not paused', out.startswith('owner password sign-in was not paused'), out)
print('ALL PASS' if ok else 'SOME FAILED')
