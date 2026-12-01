#!/usr/bin/env python3
"""Adds "the owner dashboard as data" to a copy of site/switch.php, for the native app.

DONE ONCE, 2026-11-23, on the switch.php of that day; do not run it on today's. The live switch.php (main) has
moved on since: on 2026-11-24 the site left Metanet for the Infomaniak VPS, and the own media server's id and
usage key became "infomaniak" (the owner: «switch to infomaniak. we can not accept mislabling»). The code below
still says "metanet" because it is the change as it was made then.

    python3 -I owner-app-data.py path/to/switch.php        (changes that file in place; a second run changes nothing)

What it adds: when a request carries the header X-Voice-Room-App, the page answers with JSON instead of HTML:
a GET gives everything the dashboard shows, a POST (the page's own forms, field for field) gives the message
the page would show afterwards. The sign-in is the owner cookie, exactly as for the page; without it the
answer is 401. A web page on another site cannot send that header (browsers ask this server first, and it
never agrees), so nothing new is open to a browser.

It is kept as a script on purpose: site/ is shared with other work and is what gets deployed, so the change
goes into site/switch.php only when the owner has said to deploy it (README.md here).
"""
import io, sys

MARK = 'HTTP_X_VOICE_ROOM_APP'

def put(s, anchor, new, before=False, count=1):
    assert s.count(anchor) == count, (anchor[:70], s.count(anchor))
    return s.replace(anchor, (new + anchor) if before else (anchor + new))

def main(path):
    s = io.open(path, encoding='utf-8').read()
    if MARK in s:
        print('already there:', path)
        return
    # 1. who asks: the native app? Not signed in: 401, before anything else can happen
    s = put(s, "$e = function ($s) { return htmlspecialchars((string)$s, ENT_QUOTES); };\n", r'''
// The native app (2026-11-23): this page as data. It asks with a header that a web page on another site
// cannot send (a browser would ask this server first, and it never agrees), so nothing new is open to a
// browser. The sign-in is the owner cookie, as for the page; a GET gives what the page shows, a POST (the
// page's own forms, field for field) the message the page would show afterwards.
$app = isset($_SERVER['HTTP_X_VOICE_ROOM_APP']);
$appOut = function (int $code, array $body): void {
    http_response_code($code);
    header('Content-Type: application/json; charset=utf-8');
    echo json_encode($body, JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE);
    exit;
};
if ($app && !$authed) {
    $appOut(401, ['error' => 'login']);
}
''')
    # 2. the result of a form: as data instead of a redirect
    s = put(s, '''function back(string $text = '', bool $isErr = false): void
{
''', r'''    if (isset($_SERVER['HTTP_X_VOICE_ROOM_APP'])) {   // the native app: the message itself, no redirect
        http_response_code(200);
        header('Content-Type: application/json; charset=utf-8');
        echo json_encode(['msg' => $text, 'err' => $isErr], JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE);
        exit;
    }
''')
    # 3. signing out
    s = put(s, """        owner_cookie_clear();
        header('Location: /', true, 303);
""", """        owner_cookie_clear();
        if ($app) {
            $appOut(200, ['msg' => '', 'err' => false, 'out' => true]);
        }
""", before=True)
    s = s.replace("""        owner_cookie_clear();
        if ($app) {
            $appOut(200, ['msg' => '', 'err' => false, 'out' => true]);
        }
        owner_cookie_clear();
        header('Location: /', true, 303);
""", """        owner_cookie_clear();
        if ($app) {
            $appOut(200, ['msg' => '', 'err' => false, 'out' => true]);
        }
        header('Location: /', true, 303);
""")
    s = put(s, """        join_log("OWNER signed out on all devices ip=$ip");
""", """        if ($app) {
            $appOut(200, ['msg' => 'Signed out as owner on all devices.', 'err' => false, 'out' => true]);
        }
""")
    # 4. forms that answer on the page itself (a new personal link, a refused name): as data
    s = put(s, "if ($msg === '' && $authed && isset($_GET['m'], $_GET['s'])) {\n", r'''if ($app && ($_SERVER['REQUEST_METHOD'] ?? '') === 'POST') {
    $text = $msg !== '' ? $msg : ($amsg !== '' ? $amsg : ($rmsg !== '' ? $rmsg : $pmsg));
    $appOut(200, ['msg' => $text, 'err' => $text !== '', 'link' => $newLink, 'name' => $newName, 'relinked' => $relinked]);
}
''', before=True)
    # 5. everything the page shows, in the page's own words
    s = put(s, "?><!doctype html>\n", r'''if ($app) {
    $privNow = 0;
    foreach ($privRooms as $r) { $privNow += (int)$inRoom($r['id']); }
    $roomName = function (string $rid) use ($ownerRooms): string {
        foreach ($ownerRooms as $r) { if ($r['id'] === $rid) { return $r['name']; } }
        return $rid === 'main' ? ROOM_MAIN_NAME : 'Room';
    };
    $byRoom = [];
    foreach ($people ?? [] as $p) { $byRoom[$p['room']][] = $p; }
    $now = [];
    foreach ($byRoom as $rid => $ps) {
        $list = [];
        foreach ($ps as $p) {
            $list[] = [
                'identity' => $p['identity'],
                'name' => $p['name'] !== '' ? $p['name'] : $p['identity'],
                'small' => 'since ' . $when($p['joined_at']) . ' · ' . $p['mic']
                    . ($p['person'] === 'owner' ? ' · owner' : ($p['person'] !== '' ? ' · individual login' : ' · general login')),
                'mute' => $p['person'] !== 'owner' && $p['mic'] === 'talking',
                'unmute' => $p['person'] !== 'owner' && $p['mic'] !== 'talking' && in_array($p['identity'], $ownerMuted, true),
                'remove' => $p['person'] !== 'owner',
            ];
        }
        $now[] = ['id' => (string)$rid, 'name' => $roomName((string)$rid),
            'head' => count($byRoom) > 1 || $rid !== 'main' || (bool)$ownerRooms, 'people' => $list];
    }
    $rooms = [];
    foreach ($ownerRooms as $r) {
        $rooms[] = [
            'id' => $r['id'], 'name' => $r['name'], 'closed' => (bool)$r['closed'],
            'small' => $r['closed'] ? 'closed since ' . $when((int)($r['closed_at'] ?? 0))
                : (!empty($r['e2ee']) ? 'end-to-end encrypted' : ($r['own_pw'] ? 'own password' : 'open, no password'))
                    . ($r['listed'] ? '' : ' · unlisted') . ' · ' . $nIn($inRoom($r['id'])),
            'own_pw' => (bool)$r['own_pw'], 'e2ee' => !empty($r['e2ee']), 'listed' => (bool)$r['listed'], 'link' => $roomLink($r),
        ];
    }
    $priv = [];
    foreach ($privRooms as $r) {
        $priv[] = ['id' => $r['id'], 'name' => $r['name'],
            'small' => ($r['own_pw'] ? 'end-to-end encrypted' : 'open, not encrypted') . ' · since ' . $when((int)($r['created'] ?? 0)) . ' · ' . $nIn($inRoom($r['id']))];
    }
    $cl = ($usage['cloud'] ?? []) + ['minutes' => 0, 'peak' => 0, 'data_bytes' => 0, 'now' => 0];
    $mn = ($usage['metanet'] ?? []) + ['minutes' => 0, 'peak' => 0, 'data_bytes' => 0, 'now' => 0];
    $sfu = $usage['sfu'] ?? [];
    $gb = $cl['data_bytes'] / 1e9;
    $backends = [];
    foreach (VOICE_BACKENDS as $b) {
        $backends[] = ['id' => $b, 'label' => VOICE_BACKEND_LABEL[$b], 'current' => $b === $current, 'ready' => isset($have[$b]),
            'about' => isset($have[$b]) ? $about[$b] : 'Not set up yet.'];
    }
    $subs = json_decode((string)@file_get_contents(SUBS_FILE), true)['subs'] ?? [];
    $bell = [];
    foreach ($subs as $sub) { if ($sub['person'] !== '') { $bell[$sub['person']] = ($bell[$sub['person']] ?? 0) + 1; } }
    $spent = time_spent(30);
    $persons = [];
    foreach (array_filter(people_load(), function ($p) { return empty($p['revoked']); }) as $pid => $p) {
        $last = (int)($p['last_seen'] ?? 0);
        $m = (int)($spent['people'][$pid] ?? 0);
        $pm = ($m > 0 || ($spent['since'] && $last >= $spent['since'])) ? $m : null;
        $bits = [((string)($p['pw_hash'] ?? '') !== '') ? 'own password' : 'no password chosen yet'];
        $inv = (string)($p['invited_as'] ?? '');
        if ($inv !== '' && mb_strtolower($inv) !== mb_strtolower((string)$p['name'])) {
            array_unshift($bits, 'invited as ' . $inv);
        }
        if ($last) {
            $bits[] = 'last in ' . $when($last);
            $bits[] = $pm === null ? 'time not measured' : spent_label($pm) . ' in 30 days';
        }
        if (!empty($bell[$pid])) {
            $bits[] = 'notifications on ' . (int)$bell[$pid] . ' device' . ($bell[$pid] > 1 ? 's' : '');
        }
        $persons[] = ['id' => (string)$pid, 'name' => (string)$p['name'], 'small' => implode(' · ', $bits)];
    }
    $guests = [];
    foreach (recent_guests(30) as $gname => $g) {
        $guests[] = ['name' => (string)$gname,
            'small' => 'last in ' . $when((int)$g['last']) . ' · ' . ((int)$g['visits'] === 1 ? '1 visit' : (int)$g['visits'] . ' visits'),
            'spent' => $g['minutes'] === null ? 'not measured' : spent_label((int)$g['minutes']), 'measured' => $g['minutes'] !== null];
    }
    $opw = owner_pw_state();
    $appOut(200, [
        'owner' => owner_user(),
        'iter' => PRIVATE_ITER,
        'backend_label' => VOICE_BACKEND_LABEL[$current],
        'reachable' => $people !== null,
        'now' => $now,
        'private_now' => $privNow,
        'main' => ['name' => ROOM_MAIN_NAME, 'small' => 'room password (general login) · individual logins need none · ' . $nIn($inRoom('main'))],
        'rooms' => $rooms,
        'private' => $priv,
        'usage' => [
            'cloud' => ['on' => $current === 'cloud',
                'minutes' => number_format($cl['minutes']) . ' of ' . number_format(FREE_PLAN['minutes']), 'minutes_pct' => $pct($cl['minutes'], FREE_PLAN['minutes']),
                'data' => number_format($gb, 2) . ' of ' . FREE_PLAN['data_gb'] . ' GB', 'data_pct' => $pct($gb, FREE_PLAN['data_gb']),
                'peak' => (int)$cl['peak'] . ' of ' . FREE_PLAN['concurrent']],
            'metanet' => ['on' => $current === 'metanet',
                'server' => !empty($sfu['pid']) ? 'running since ' . $when((int)($sfu['started'] ?? 0)) : 'not running',
                'running' => !empty($sfu['pid']),
                'cpu' => (($sfu['cpu_now'] ?? null) === null ? '…' : $sfu['cpu_now'] . '%') . ' now · ' . ($sfu['cpu_peak'] ?? 0) . '% peak',
                'cpu_pct' => $pct((float)($sfu['cpu_now'] ?? 0), 100),
                'memory' => ($sfu['rss_mb'] ?? 0) . ' MB',
                'minutes' => number_format($mn['minutes']) . ' · peak ' . (int)$mn['peak']],
            'note' => !empty($usage['updated']) ? 'Measured here once a minute; last at ' . $when((int)$usage['updated']) . '.'
                : 'No measurements yet: the once-a-minute count starts with this update.',
        ],
        'backends' => $backends,
        'people' => $persons,
        'guests' => $guests,
        'guests_note' => $spent['since'] ? 'Time spent is counted once a minute since ' . $when((int)$spent['since']) . '; visits before that show “not measured”.'
            : 'Time spent is counted once a minute from now on; earlier visits show “not measured”.',
        'account' => ['locked' => (bool)$opw['locked'],
            'state' => $opw['locked'] ? 'paused since ' . $when($opw['locked']) . ', after too many wrong tries. Your owner link also reopens it.'
                : 'open' . ($opw['fails'] ? ', ' . (int)$opw['fails'] . ' wrong in the last 24 hours (it pauses at ' . OWNER_PW_MAX_FAILS . ').' : '.')],
    ]);
}
''', before=True)
    io.open(path, 'w', encoding='utf-8').write(s)
    print('added the dashboard as data to', path)

if __name__ == '__main__':
    main(sys.argv[1])
