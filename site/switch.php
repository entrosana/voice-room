<?php
// voice.entrosana.com/owner (also /switch): the owner dashboard.
//   in the rooms now (mute / remove) · rooms (create, password, close; since
//   2026-11-11) · private rooms (close only: end-to-end encrypted) · usage this
//   month (LiveKit Cloud budget, Metanet load) · media server switch · people
//   (personal links, guests)
// Sign-in: the owner link (https://voice.entrosana.com/owner#k=..., one tap;
// owner.js posts the key from the #fragment, which never reaches a server log)
// or the owner password. Both stay signed in with no time limit (owner,
// 2026-11-09; the password form has "Remember me", unticked = until the
// browser closes), renewed on every visit, until "Sign out", "Sign out on all
// devices" or a new owner password. Everything else is plain forms.
declare(strict_types=1);

require dirname(__DIR__) . '/voice-data/lib.php';

header('Content-Type: text/html; charset=utf-8');
header("Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; "
    . "connect-src 'self'; form-action 'self'; base-uri 'none'; frame-ancestors 'none'");
// same-origin, not no-referrer: under no-referrer browsers send "Origin: null"
// with every plain form POST, and the origin check below rejected all buttons
// on this page (403, found 2026-11-09). Other sites still get no referrer.
header('Referrer-Policy: same-origin');
header('X-Content-Type-Options: nosniff');
header('X-Robots-Tag: noindex, nofollow');
header('Cache-Control: no-store');
header('Strict-Transport-Security: max-age=31536000');

$cfg = voice_cfg();

/** A form POST from this very page? (Origin is ours, absent, or "null" while the browser says same-origin.) */
function same_origin_post(array $cfg): bool
{
    $origin = (string)($_SERVER['HTTP_ORIGIN'] ?? '');
    if ($origin === '' || $origin === $cfg['origin']) {
        return true;
    }
    return $origin === 'null' && ($_SERVER['HTTP_SEC_FETCH_SITE'] ?? '') === 'same-origin';
}
$ip = (string)($_SERVER['REMOTE_ADDR'] ?? '?');
$authed = owner_cookie_ok($_COOKIE[OWNER_COOKIE] ?? null);
if ($authed && ($_SERVER['REQUEST_METHOD'] ?? '') === 'GET') {
    owner_cookie_renew($_COOKIE[OWNER_COOKIE] ?? null);   // a remembered sign-in never runs out while used
}
$e = function ($s) { return htmlspecialchars((string)$s, ENT_QUOTES); };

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

/**
 * An end-to-end encrypted owner room (2026-11-12): owner.js turned the password into salt + iter +
 * auth in the browser and dropped the password itself. [] when the box was not ticked.
 */
function enc_from_post(): array
{
    if (empty($_POST['e2ee'])) {
        return [];
    }
    $salt = (string)($_POST['salt'] ?? '');
    $auth = (string)($_POST['auth'] ?? '');
    $iter = (int)($_POST['iter'] ?? 0);
    if (!preg_match('/^[A-Za-z0-9_-]{22}$/', $salt) || !preg_match('/^[A-Za-z0-9_-]{43}$/', $auth)
        || $iter < PRIVATE_ITER_MIN || $iter > PRIVATE_ITER_MAX) {
        throw new InvalidArgumentException("The encryption is done in your browser by this page's script, and it didn't run. Reload the page and try again.");
    }
    return ['salt' => $salt, 'iter' => $iter, 'auth' => $auth];
}

/** Post/redirect/get; the result message rides along signed, so nobody can put text on this page via a link. */
function back(string $text = '', bool $isErr = false): void
{
    if (isset($_SERVER['HTTP_X_VOICE_ROOM_APP'])) {   // the native app: the message itself, no redirect
        http_response_code(200);
        header('Content-Type: application/json; charset=utf-8');
        echo json_encode(['msg' => $text, 'err' => $isErr], JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE);
        exit;
    }
    $q = '';
    if ($text !== '') {
        $sig = substr(b64url(hash_hmac('sha256', $text . '|' . (int)$isErr, owner_secret(), true)), 0, 22);
        $q = '?' . http_build_query(['m' => $text, 'e' => (int)$isErr, 's' => $sig]);
    }
    header('Location: owner' . $q, true, 303);
    exit;
}

$msg = '';
$err = false;
$newLink = '';      // a personal link is shown exactly once, in the POST response itself
$newName = '';
$relinked = false;  // the link is a replacement: their old password and logins stopped working
$pmsg = '';
$perr = false;
$amsg = '';        // owner account form: error text
$rmsg = '';        // new room form: error text
if (($_SERVER['REQUEST_METHOD'] ?? '') === 'POST') {
    if (!same_origin_post($cfg)) {
        http_response_code(403);
        exit('This form must be sent from the owner page itself.');
    }
    $action = (string)($_POST['action'] ?? '');
    $max = (int)$cfg['rl_max_fail'];
    $limited = function () use ($cfg, $ip, $max) {
        return rl_update($cfg, 'owner|' . $ip, function (array $f) use ($max) { return [$f, count($f) >= $max]; });
    };
    $strike = function () use ($cfg, $ip) {
        rl_update($cfg, 'owner|' . $ip, function (array $f) { $f[] = time(); return [$f, null]; });
        usleep(400000);
    };
    if ($action === 'keylogin') {   // owner link, posted by owner.js
        if ($limited()) {
            http_response_code(429);
            exit;
        }
        if (owner_key_ok((string)($_POST['key'] ?? ''))) {
            owner_cookie_set(true);
            join_log("OWNER link sign-in ip=$ip");
            owner_pw_unlock('owner link', $ip);   // the link reopens a paused password sign-in
            http_response_code(204);
            exit;
        }
        $strike();
        join_log("OWNER bad link ip=$ip");
        http_response_code(401);
        exit;
    } elseif ($action === 'login') {
        if ($limited()) {
            $msg = 'Too many wrong attempts. Try again in 15 minutes.';
            $err = true;
        } elseif (owner_pw_locked()) {   // after too many wrong owner passwords from anywhere (lib.php owner_pw_*)
            join_log("OWNER refused (password sign-in paused) ip=$ip");
            $msg = 'Signing in with the password is paused after too many wrong tries. Use your owner link: it opens password sign-in again.';
            $err = true;
        } elseif (owner_login_ok((string)($_POST['username'] ?? ''), (string)($_POST['password'] ?? ''))) {
            owner_cookie_set(!empty($_POST['remember']));
            join_log("OWNER sign-in ip=$ip");
            back();
        } else {
            $strike();
            owner_pw_failed($ip);   // counted for the owner account too, from every address together
            join_log("OWNER wrong password ip=$ip");
            $msg = owner_user() !== '' ? 'Wrong username or password.' : 'Wrong owner password.';
            $err = true;
        }
    } elseif (!$authed) {
        $msg = 'Please sign in again.';
        $err = true;
    } elseif ($action === 'pwreopen') {   // signed in already: reopen a paused owner password sign-in
        owner_pw_unlock('owner page', $ip);
        back('Signing in with the password works again.');
    } elseif ($action === 'logout') {   // back to the public front door (owner, 2026-11-09)
        owner_cookie_clear();
        if ($app) {
            $appOut(200, ['msg' => '', 'err' => false, 'out' => true]);
        }
        header('Location: /', true, 303);
        exit;
    } elseif ($action === 'account') {   // own username and / or password; the current password confirms it
        $rawUser = trim((string)($_POST['username'] ?? ''));
        $newUser = clean_name($rawUser);
        $newPw = (string)($_POST['newpw'] ?? '');
        if ($limited()) {
            $amsg = 'Too many wrong attempts. Try again in 15 minutes.';
        } elseif (!owner_password_ok((string)($_POST['current'] ?? ''))) {
            $strike();
            join_log("OWNER wrong current password ip=$ip");
            $amsg = 'Wrong current password.';
        } elseif ($rawUser !== '' && $newUser === '') {
            $amsg = 'The username must be 1 to 32 characters.';
        } elseif ($newUser !== '' && mb_strtolower($newUser) !== mb_strtolower(owner_user()) && people_name_clash($newUser) !== '') {
            $amsg = 'An individual login already has that name. Choose another username.';
        } elseif ($newUser !== '' && room_name_clash(rooms_load(), $newUser, '') !== '') {
            $amsg = 'A room has that name. Rooms and people need different names.';
        } elseif ($newPw !== (string)($_POST['newpw2'] ?? '')) {
            $amsg = "The two new passwords don't match.";
        } else {
            $changed = [];
            if ($newUser !== owner_user()) {
                owner_set_user($newUser);
                $changed[] = $newUser === '' ? 'username removed' : 'username';
            }
            if ($newPw !== '') {
                $remember = explode('.', (string)($_COOKIE[OWNER_COOKIE] ?? ''))[0] === '0';
                owner_set_password($newPw);
                owner_cookie_set($remember);   // this device stays signed in; the others sign in again
                $changed[] = 'password';
            }
            join_log('OWNER account changed=' . ($changed ? implode(',', $changed) : 'nothing') . " ip=$ip");
            back(!$changed ? 'Nothing changed.' : 'Saved.' . (in_array('password', $changed, true)
                ? ' Your other devices need to sign in again; your owner link still works.' : ''));
        }
    } elseif ($action === 'logoutall') {   // every owner sign-in so far, this one included
        owner_signout_all();
        owner_cookie_clear();
        join_log("OWNER signed out on all devices ip=$ip");
        if ($app) {
            $appOut(200, ['msg' => 'Signed out as owner on all devices.', 'err' => false, 'out' => true]);
        }
        header('Location: /?out=all', true, 303);   // the public front door confirms it once
        exit;
    } elseif ($action === 'mute' || $action === 'unmute' || $action === 'kick') {
        $rid = (string)($_POST['room'] ?? 'main');
        [$ok, $text] = owner_act($cfg, $action, (string)($_POST['identity'] ?? ''), room_id_valid($rid) ? $rid : 'main');
        back($text, !$ok);
    } elseif ($action === 'addroom') {   // rooms (owner, 2026-11-11: «create, close and set passwords for specific rooms»)
        try {
            $enc = enc_from_post();
            $rid = room_add((string)($_POST['name'] ?? ''), $enc ? '' : (string)($_POST['password'] ?? ''), $enc, !empty($_POST['listed']));
            join_log("ROOM added $rid by owner ip=$ip" . ($enc ? ' e2ee' : ''));
            back('Room ' . (string)(room_get($rid)['name'] ?? '') . ' created.' . ($enc
                ? ' It is end-to-end encrypted: its password never reached this server, and you need it too to join.'
                : ((string)($_POST['password'] ?? '') !== '' ? ' It has its own password.' : ' No password: it is open, anyone who opens the page can join it.')));
        } catch (InvalidArgumentException $ex) {
            $rmsg = $ex->getMessage();
        }
    } elseif (in_array($action, ['roompw', 'roomnopw', 'roomname', 'closeroom', 'openroom', 'deleteroom', 'roomlisted'], true)) {
        $rid = (string)($_POST['id'] ?? '');
        $r = room_id_valid($rid) ? room_get($rid) : null;
        if ($r === null || $r['kind'] !== 'owner') {
            back('That room no longer exists.', true);
        }
        $label = $r['name'];
        $wasEnc = !empty($r['e2ee']);
        if ($action === 'roompw') {
            try {
                $enc = enc_from_post();
            } catch (InvalidArgumentException $ex) {
                back($ex->getMessage(), true);
            }
            if ($enc) {   // end-to-end encrypted: only the browser's proof is kept; everyone in it has the old key
                $err = room_change($rid, function (array $x) use ($enc) {
                    return ['pw_hash' => '', 'e2ee' => true, 'salt' => $enc['salt'], 'iter' => $enc['iter'],
                        'verifier' => private_verifier($enc['auth']), 'pw_set' => time()] + $x;
                });
                if ($err === '') {
                    room_empty($cfg, $rid);
                }
                $text = "$label is end-to-end encrypted with the new password. Everyone who was in it was disconnected; you need the password too.";
            } else {
                $pw = (string)($_POST['password'] ?? '');
                if ($pw === '' || strlen($pw) > PW_MAX_BYTES) {
                    back("Type a password for $label, or remove its password.", true);
                }
                $hash = person_pw_hash($pw);
                $err = room_change($rid, function (array $x) use ($hash) {
                    unset($x['e2ee'], $x['salt'], $x['iter'], $x['verifier']);
                    $x['pw_hash'] = $hash;
                    $x['pw_set'] = time();
                    return $x;
                });
                if ($err === '' && $wasEnc) {
                    room_empty($cfg, $rid);   // they were on encrypted audio: out, in again without
                }
                $text = "New password for $label." . ($wasEnc ? ' It is no longer end-to-end encrypted; everyone who was in it was disconnected.'
                    : ' Whoever is in it now stays; new joins need the new password.');
            }
        } elseif ($action === 'roomnopw') {
            $err = room_change($rid, function (array $x) {
                unset($x['e2ee'], $x['salt'], $x['iter'], $x['verifier']);
                $x['pw_hash'] = '';
                $x['pw_set'] = 0;
                return $x;
            });
            if ($err === '' && $wasEnc) {
                room_empty($cfg, $rid);
            }
            $text = "$label has no password now: it is open, anyone who opens the page can join it." . ($wasEnc ? ' It is no longer encrypted; everyone who was in it was disconnected.' : '');
        } elseif ($action === 'roomname') {
            $new = clean_name((string)($_POST['name'] ?? ''));
            if ($new === '') {
                back('The room name must be 1 to 32 characters.', true);
            }
            $who = people_name_clash($new);
            if ($who !== '') {
                back("$who is the name of a person. Rooms and people need different names.", true);
            }
            $err = room_change($rid, function (array $x, array $all) use ($rid, $new) {
                $clash = room_name_clash($all, $new, $rid);
                if ($clash !== '') {
                    return mb_strtolower($clash) === mb_strtolower($new) ? "There is already a room called $clash."
                        : "That name is too close to $clash: both would get the same link.";
                }
                // the old link keeps working: its link name stays as an alias
                $old = room_slug((string)$x['name']);
                $aliases = array_values(array_unique(array_filter(array_merge((array)($x['aliases'] ?? []), [$old]),
                    function ($a) use ($new) { return $a !== '' && $a !== room_slug($new); })));
                return ['name' => $new, 'aliases' => array_slice($aliases, -10)] + $x;
            });
            $text = "$label is now called $new. Its old link still works.";
        } elseif ($action === 'roomlisted') {   // in the room list for everyone, or only through its link (2026-11-12)
            $on = !empty($_POST['listed']);
            $err = room_change($rid, function (array $x) use ($on) { $x['listed'] = $on; return $x; });
            $text = $on ? "$label is listed: everyone sees it in the room list." : "$label is unlisted: only people with its link find it. Its link now carries a random part, so the old one by name no longer works.";
        } elseif ($action === 'closeroom') {
            $err = room_change($rid, function (array $x) { $x['closed'] = true; $x['closed_at'] = time(); return $x; });
            if ($err === '') {
                room_empty($cfg, $rid);
            }
            $text = "$label is closed: everyone in it was disconnected, and nobody can join until you open it again.";
        } elseif ($action === 'openroom') {
            $err = room_change($rid, function (array $x) { $x['closed'] = false; $x['closed_at'] = 0; return $x; });
            $text = "$label is open again.";
        } else {
            $err = room_forget($rid) !== null ? '' : 'That room no longer exists.';
            if ($err === '') {
                room_empty($cfg, $rid);
            }
            $text = "$label is deleted.";
        }
        if ($err === '') {
            join_log('ROOM ' . $action . " $rid by owner ip=$ip");
        }
        back($err === '' ? $text : $err, $err !== '');
    } elseif ($action === 'closeprivate') {   // a person's private room: the owner can delete it, never enter it
        $rid = (string)($_POST['id'] ?? '');
        $r = room_id_valid($rid) ? room_get($rid) : null;
        if ($r === null || $r['kind'] !== 'private') {
            back('That private room no longer exists.', true);
        }
        room_forget($rid);
        room_empty($cfg, $rid);
        join_log("PRIVATE deleted room=$rid by owner ip=$ip");
        back($r['name'] . ' is deleted and everyone in it was disconnected. Its owner can make a new one.');
    } elseif ($action === 'mainpw') {   // the main room's password (general login), also `voice-room passwd`
        $pw = (string)($_POST['password'] ?? '');
        if ($pw === '' || strlen($pw) > PW_MAX_BYTES) {
            back('Type the new main room password.', true);
        } elseif ($pw !== (string)($_POST['password2'] ?? '')) {
            back("The two passwords don't match.", true);
        }
        main_set_password($pw);
        join_log("MAINPW changed by owner ip=$ip");
        back('New main room password. Whoever is in the room stays; the next general logins need it. The copy in the vault (voice-room password) is now out of date.');
    } elseif ($action === 'switch') {
        [$ok, $text] = voice_switch((string)($_POST['to'] ?? ''), !empty($_POST['force']), "owner ip=$ip");
        back($text, !$ok);
    } elseif ($action === 'addperson') {
        try {
            [$pid, $pkey] = person_add((string)($_POST['name'] ?? ''));
            $newLink = personal_link($cfg, $pkey);
            $newName = (string)(people_load()[$pid]['name'] ?? '');
            join_log("PERSON added $pid by owner ip=$ip");
        } catch (InvalidArgumentException $ex) {
            $pmsg = $ex->getMessage();   // empty or too long, or the name is taken
            $perr = true;
        }
    } elseif ($action === 'relink') {
        $r = person_relink((string)($_POST['id'] ?? ''));
        if ($r === null) {
            back('Could not make a new link for that person.', true);
        }
        $newLink = personal_link($cfg, $r[1]);
        $newName = (string)(people_load()[$r[0]]['name'] ?? '');
        $relinked = true;
        join_log("PERSON new link {$r[0]} by owner ip=$ip");
    } elseif ($action === 'revoke') {
        $rid = person_revoke((string)($_POST['id'] ?? ''));
        if ($rid !== null) {
            join_log("PERSON revoked $rid by owner ip=$ip");
        }
        back($rid !== null ? 'Revoked. Their link, password and logins no longer work.' : 'Could not revoke that person.', $rid === null);
    }
}
if ($app && ($_SERVER['REQUEST_METHOD'] ?? '') === 'POST') {
    $text = $msg !== '' ? $msg : ($amsg !== '' ? $amsg : ($rmsg !== '' ? $rmsg : $pmsg));
    $appOut(200, ['msg' => $text, 'err' => $text !== '', 'link' => $newLink, 'name' => $newName, 'relinked' => $relinked]);
}
if ($msg === '' && $authed && isset($_GET['m'], $_GET['s'])) {
    $m = (string)$_GET['m'];
    $isErr = !empty($_GET['e']);
    $sig = substr(b64url(hash_hmac('sha256', $m . '|' . (int)$isErr, owner_secret(), true)), 0, 22);
    if (hash_equals($sig, (string)$_GET['s'])) {
        $msg = $m;
        $err = $isErr;
    }
}

$v = function (string $f): string {
    return htmlspecialchars($f . '?v=' . (string)@filemtime(__DIR__ . '/' . $f), ENT_QUOTES);
};
$current = $cfg['backend'];
$have = voice_backends();
$people = $authed ? people_everywhere($cfg) : null;   // the main room and the owner's rooms (private rooms: counts only)
$ownerMuted = $people !== null ? owner_muted($people) : [];   // whom the owner may unmute
$roomsNow = $authed ? rooms_now($cfg) : null;
$allRooms = $authed ? rooms_load() : [];
$plAll = $authed ? people_load() : [];
$ownerRooms = [];
$privRooms = [];
foreach (array_keys($allRooms) as $rid) {
    $r = room_get((string)$rid, $allRooms, $plAll);
    if ($r !== null) {
        if ($r['kind'] === 'owner') {
            $ownerRooms[] = $r;
        } else {
            $privRooms[] = $r;
        }
    }
}
usort($ownerRooms, function ($a, $b) { return [$a['closed'], mb_strtolower($a['name'])] <=> [$b['closed'], mb_strtolower($b['name'])]; });
usort($privRooms, function ($a, $b) { return strcasecmp($a['name'], $b['name']); });
$inRoom = function (string $rid) use ($roomsNow, $cfg): ?int {
    return $roomsNow === null ? null : (int)($roomsNow[room_lk($cfg, $rid)] ?? 0);
};
$nIn = function (?int $n): string {
    return $n === null ? 'not reachable' : ($n === 0 ? 'empty' : ($n === 1 ? '1 in it now' : "$n in it now"));
};
$roomLink = function (array $r) use ($cfg): string { return room_link($cfg, $r); };   // the room's name in the link (2026-11-11)
$usage = $authed ? usage_load() : [];
$about = [
    'metanet' => 'Self-hosted on Metanet. Audio over TCP only.',
    'cloud' => 'LiveKit Cloud free plan. UDP, works on strict Wi-Fi.',
];
$pct = function ($a, $b) { return $b > 0 ? max(0, min(100, round($a / $b * 100))) : 0; };
$when = function (int $t) { return $t ? date(date('Y-m-d', $t) === date('Y-m-d') ? 'H:i' : 'j M, H:i', $t) : 'never'; };
if ($app) {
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
?><!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
<meta name="robots" content="noindex,nofollow">
<meta name="color-scheme" content="dark">
<meta name="theme-color" content="#1b1e24">
<title>Voice Room · Owner</title>
<link rel="icon" href="favicon.svg" type="image/svg+xml">
<link rel="stylesheet" href="<?= $v('style.css') ?>">
<script src="<?= $v('owner.js') ?>" defer></script>
</head>
<body>
<main class="shell wide">
  <div class="topbar"><a class="acct-btn" href="/">Back to the room</a></div>
  <header class="brand">
    <div>
      <p class="sub">Owner<?= $authed && owner_user() !== '' ? ' · ' . $e(owner_user()) : '' ?></p>
      <h1>Voice Room</h1>
    </div>
  </header>

<?php if (!$authed): ?>
  <section class="card">
    <p id="linkMsg" class="msg" role="status" hidden></p>
    <form method="post" action="owner">
      <input type="hidden" name="action" value="login">
      <?php if (owner_user() !== ''): ?>
      <label for="ouser">Username</label>
      <input id="ouser" name="username" autocomplete="username" maxlength="32" autocapitalize="off" spellcheck="false" required>
      <?php endif; ?>
      <label for="pw">Owner password</label>
      <input id="pw" name="password" type="password" autocomplete="current-password" required>
      <label class="check"><input type="checkbox" name="remember" value="1" checked> Remember me on this device</label>
      <button class="primary" type="submit">Sign in</button>
      <?php if ($msg !== ''): ?><p class="msg<?= $err ? ' err' : '' ?>" role="alert"><?= $e($msg) ?></p><?php endif; ?>
    </form>
  </section>
<?php else: ?>
  <?php if ($msg !== ''): ?><p class="flash<?= $err ? ' err' : '' ?>" role="status"><?= $e($msg) ?></p><?php endif; ?>

  <section class="card">
    <h2 class="h2">In the rooms now <small class="badge"><?= $e(VOICE_BACKEND_LABEL[$current]) ?></small></h2>
    <?php
      $privNow = 0;
      foreach ($privRooms as $r) { $privNow += (int)$inRoom($r['id']); }
      $byRoom = [];
      foreach ($people ?? [] as $p) { $byRoom[$p['room']][] = $p; }
      $roomName = function (string $rid) use ($ownerRooms): string {
          foreach ($ownerRooms as $r) { if ($r['id'] === $rid) { return $r['name']; } }
          return $rid === 'main' ? ROOM_MAIN_NAME : 'Room';
      };
    ?>
    <?php if ($people === null): ?>
      <p class="occ">Could not reach <?= $e(VOICE_BACKEND_LABEL[$current]) ?> to see who is in the rooms.</p>
    <?php elseif (!$people && !$privNow): ?>
      <p class="occ">Nobody is in any room.</p>
    <?php else: ?>
      <?php foreach ($byRoom as $rid => $ps): ?>
      <?php if (count($byRoom) > 1 || $rid !== 'main' || $ownerRooms): ?><h3 class="h3"><?= $e($roomName((string)$rid)) ?></h3><?php endif; ?>
      <ul class="plist">
        <?php foreach ($ps as $p): ?>
        <li>
          <span class="pn"><?= $e($p['name'] !== '' ? $p['name'] : $p['identity']) ?><small>since <?= $e($when($p['joined_at'])) ?> · <?= $e($p['mic']) ?><?= $p['person'] === 'owner' ? ' · owner' : ($p['person'] !== '' ? ' · individual login' : ' · general login') ?></small></span>
          <span class="acts">
            <?php if ($p['person'] === 'owner'): ?>
            <?php elseif ($p['mic'] === 'talking'): ?>
            <form method="post" action="owner"><input type="hidden" name="action" value="mute"><input type="hidden" name="room" value="<?= $e($rid) ?>"><input type="hidden" name="identity" value="<?= $e($p['identity']) ?>"><button class="ctl small" type="submit">Mute</button></form>
            <?php elseif (in_array($p['identity'], $ownerMuted, true)): ?>
            <form method="post" action="owner"><input type="hidden" name="action" value="unmute"><input type="hidden" name="room" value="<?= $e($rid) ?>"><input type="hidden" name="identity" value="<?= $e($p['identity']) ?>"><button class="ctl small" type="submit">Unmute</button></form>
            <?php endif; ?>
            <?php if ($p['person'] !== 'owner'): ?><form method="post" action="owner"><input type="hidden" name="action" value="kick"><input type="hidden" name="room" value="<?= $e($rid) ?>"><input type="hidden" name="identity" value="<?= $e($p['identity']) ?>"><button class="ctl small danger" type="submit">Remove</button></form><?php endif; ?>
          </span>
        </li>
        <?php endforeach; ?>
      </ul>
      <?php endforeach; ?>
      <?php if ($privNow): ?><p class="occ">In private rooms: <?= $privNow ?> (who they are is not shown, see Private rooms).</p><?php endif; ?>
    <?php endif; ?>
  </section>

  <section class="card card-gap">
    <h2 class="h2">Rooms</h2>
    <p class="occ">Everyone picks a room before joining. A room with a password needs it, from individual logins too; you never need one. A room without a password is open: anyone who opens the page can join it, under any name. Closing a room disconnects everyone in it and hides it until you open it again. Each room has a link with its name that opens the page with that room chosen; after a rename the old link still works. A room with a password can also be end-to-end encrypted: then its password never reaches this server and nobody can listen without it, you included, though you can still mute and remove people there.</p>
    <ul class="plist rooms">
      <li>
        <span class="pn"><?= $e(ROOM_MAIN_NAME) ?><small>room password (general login) · individual logins need none · <?= $e($nIn($inRoom('main'))) ?></small></span>
      </li>
      <?php foreach ($ownerRooms as $r): $rid = $r['id']; ?>
      <li class="<?= $r['closed'] ? 'shut' : '' ?>">
        <span class="pn"><?= $e($r['name']) ?><small><?= $r['closed'] ? 'closed since ' . $e($when((int)($r['closed_at'] ?? 0))) : (!empty($r['e2ee']) ? 'end-to-end encrypted' : ($r['own_pw'] ? 'own password' : 'open, no password')) . ($r['listed'] ? '' : ' · unlisted') . ' · ' . $e($nIn($inRoom($rid))) ?></small></span>
        <span class="acts">
          <?php if ($r['closed']): ?>
          <form method="post" action="owner"><input type="hidden" name="action" value="openroom"><input type="hidden" name="id" value="<?= $e($rid) ?>"><button class="ctl small" type="submit">Open</button></form>
          <form method="post" action="owner"><input type="hidden" name="action" value="deleteroom"><input type="hidden" name="id" value="<?= $e($rid) ?>"><button class="ctl small danger" type="submit">Delete</button></form>
          <?php else: ?>
          <form method="post" action="owner"><input type="hidden" name="action" value="closeroom"><input type="hidden" name="id" value="<?= $e($rid) ?>"><button class="ctl small danger" type="submit">Close</button></form>
          <?php endif; ?>
        </span>
        <details class="redit">
          <summary>Password, name, link</summary>
          <form method="post" action="owner" class="inline pwform">
            <input type="hidden" name="action" value="roompw"><input type="hidden" name="id" value="<?= $e($rid) ?>">
            <label for="rpw-<?= $e($rid) ?>"><?= $r['own_pw'] ? 'New password' : 'Give it a password' ?></label>
            <input id="rpw-<?= $e($rid) ?>" name="password" type="password" autocomplete="new-password" required>
            <label class="check e2ee-opt" hidden><input type="checkbox" name="e2ee" value="1"<?= !empty($r['e2ee']) ? ' checked' : '' ?>> End-to-end encrypted (the password stays in this browser; you need it too)</label>
            <input type="hidden" name="salt"><input type="hidden" name="iter"><input type="hidden" name="auth">
            <button class="ctl small" type="submit">Set password</button>
          </form>
          <?php if ($r['own_pw']): ?>
          <form method="post" action="owner" class="inline"><input type="hidden" name="action" value="roomnopw"><input type="hidden" name="id" value="<?= $e($rid) ?>"><button class="linkbtn" type="submit">Remove its password (then it is open to anyone<?= !empty($r['e2ee']) ? ' and no longer encrypted' : '' ?>)</button></form>
          <?php endif; ?>
          <form method="post" action="owner" class="inline">
            <input type="hidden" name="action" value="roomname"><input type="hidden" name="id" value="<?= $e($rid) ?>">
            <label for="rnm-<?= $e($rid) ?>">Name</label>
            <input id="rnm-<?= $e($rid) ?>" name="name" maxlength="32" autocomplete="off" value="<?= $e($r['name']) ?>" required>
            <button class="ctl small" type="submit">Rename</button>
          </form>
          <form method="post" action="owner" class="inline">
            <input type="hidden" name="action" value="roomlisted"><input type="hidden" name="id" value="<?= $e($rid) ?>"><input type="hidden" name="listed" value="<?= $r['listed'] ? '' : '1' ?>">
            <button class="linkbtn" type="submit"><?= $r['listed'] ? 'Unlist it (only people with its link find it)' : 'List it (everyone sees it in the room list)' ?></button>
          </form>
          <label for="rln-<?= $e($rid) ?>">Link to this room</label>
          <input id="rln-<?= $e($rid) ?>" class="link" type="text" readonly value="<?= $e($roomLink($r)) ?>">
        </details>
      </li>
      <?php endforeach; ?>
    </ul>
    <form method="post" action="owner" class="padd pwform">
      <input type="hidden" name="action" value="addroom">
      <label for="rname">New room</label>
      <input id="rname" name="name" maxlength="32" autocomplete="off" required placeholder="Name, e.g. Games">
      <label for="rpass">Password (optional)</label>
      <input id="rpass" name="password" type="password" autocomplete="new-password" placeholder="Empty: open to anyone">
      <label class="check e2ee-opt" hidden><input type="checkbox" name="e2ee" value="1"> End-to-end encrypted: the password stays in this browser, the server keeps only a proof of it, and you need it too to join (it can't be recovered, only replaced)</label>
      <input type="hidden" name="salt"><input type="hidden" name="iter"><input type="hidden" name="auth">
      <label class="check"><input type="checkbox" name="listed" value="1" checked> Listed: everyone sees it in the room list (unticked: only people with its link find it)</label>
      <button class="primary" type="submit">Create room</button>
      <?php if ($rmsg !== ''): ?><p class="msg err" role="alert"><?= $e($rmsg) ?></p><?php endif; ?>
    </form>
    <details class="redit">
      <summary>Main room password</summary>
      <form method="post" action="owner" class="inline">
        <input type="hidden" name="action" value="mainpw">
        <label for="mpw">New main room password</label>
        <input id="mpw" name="password" type="password" autocomplete="new-password" required>
        <label for="mpw2">The same again</label>
        <input id="mpw2" name="password2" type="password" autocomplete="new-password" required>
        <p class="occ">The general login uses it. Whoever is in a room stays. Afterwards the vault copy (<code>voice-room password</code>) is out of date.</p>
        <button class="ctl small" type="submit">Set main room password</button>
      </form>
    </details>
  </section>

  <section class="card card-gap">
    <h2 class="h2">Private rooms</h2>
    <p class="occ">Every individual login can have one private room. With a password it is end-to-end encrypted: the password never reaches this server, so nobody can listen in without it, not you, not Metanet, not LiveKit. Without a password it is open: anyone with its link can join, and it is not encrypted. You see whose room it is and how many are in it, not who. You can delete one (everyone in it is disconnected; its owner can make a new one), but not enter a locked one without its password.</p>
    <?php if ($privRooms): ?>
    <ul class="plist">
      <?php foreach ($privRooms as $r): ?>
      <li>
        <span class="pn"><?= $e($r['name']) ?><small><?= $r['own_pw'] ? 'end-to-end encrypted' : 'open, not encrypted' ?> · since <?= $e($when((int)($r['created'] ?? 0))) ?> · <?= $e($nIn($inRoom($r['id']))) ?></small></span>
        <span class="acts">
          <form method="post" action="owner"><input type="hidden" name="action" value="closeprivate"><input type="hidden" name="id" value="<?= $e($r['id']) ?>"><button class="ctl small danger" type="submit">Delete</button></form>
        </span>
      </li>
      <?php endforeach; ?>
    </ul>
    <?php else: ?>
    <p class="occ">None yet.</p>
    <?php endif; ?>
  </section>

  <section class="card card-gap">
    <h2 class="h2">Usage this month</h2>
    <?php
      $cl = ($usage['cloud'] ?? []) + ['minutes' => 0, 'peak' => 0, 'data_bytes' => 0, 'now' => 0];
      $mn = ($usage['metanet'] ?? []) + ['minutes' => 0, 'peak' => 0, 'data_bytes' => 0, 'now' => 0];
      $sfu = $usage['sfu'] ?? [];
      $gb = $cl['data_bytes'] / 1e9;
    ?>
    <div class="usage">
      <div class="ublock<?= $current === 'cloud' ? ' on' : '' ?>">
        <p class="uhead">LiveKit Cloud <span class="badge"><?= $current === 'cloud' ? 'active' : 'standby' ?></span></p>
        <p class="ulabel">Participant-minutes <span><?= number_format($cl['minutes']) ?> of <?= number_format(FREE_PLAN['minutes']) ?></span></p>
        <progress class="bar<?= $pct($cl['minutes'], FREE_PLAN['minutes']) >= 80 ? ' hot' : '' ?>" value="<?= $pct($cl['minutes'], FREE_PLAN['minutes']) ?>" max="100"></progress>
        <p class="ulabel">Data to listeners (estimate) <span><?= number_format($gb, 2) ?> of <?= FREE_PLAN['data_gb'] ?> GB</span></p>
        <progress class="bar<?= $pct($gb, FREE_PLAN['data_gb']) >= 80 ? ' hot' : '' ?>" value="<?= $pct($gb, FREE_PLAN['data_gb']) ?>" max="100"></progress>
        <p class="ulabel">Most at once <span><?= (int)$cl['peak'] ?> of <?= FREE_PLAN['concurrent'] ?></span></p>
        <p class="unote">Free plan, CHF 0. Exact figures: <a href="https://cloud.livekit.io" target="_blank" rel="noopener">LiveKit dashboard</a>.</p>
      </div>
      <div class="ublock<?= $current === 'metanet' ? ' on' : '' ?>">
        <p class="uhead">Metanet <span class="badge"><?= $current === 'metanet' ? 'active' : 'standby' ?></span></p>
        <p class="ulabel">Server <span><?= !empty($sfu['pid']) ? 'running since ' . $e($when((int)($sfu['started'] ?? 0))) : 'not running' ?></span></p>
        <?php if (!empty($sfu['pid'])): ?>
        <p class="ulabel">CPU <span><?= $sfu['cpu_now'] === null ? '…' : $e($sfu['cpu_now']) . '%' ?> now · <?= $e($sfu['cpu_peak'] ?? 0) ?>% peak</span></p>
        <progress class="bar<?= (float)($sfu['cpu_now'] ?? 0) >= 80 ? ' hot' : '' ?>" value="<?= $pct((float)($sfu['cpu_now'] ?? 0), 100) ?>" max="100"></progress>
        <p class="ulabel">Memory <span><?= $e($sfu['rss_mb'] ?? 0) ?> MB</span></p>
        <?php endif; ?>
        <p class="ulabel">Participant-minutes <span><?= number_format($mn['minutes']) ?> · peak <?= (int)$mn['peak'] ?></span></p>
        <p class="unote">Hosting S, unlimited traffic, already paid. Audio over TCP.</p>
      </div>
    </div>
    <p class="unote"><?= !empty($usage['updated']) ? 'Measured here once a minute; last at ' . $e($when((int)$usage['updated'])) . '.' : 'No measurements yet: the once-a-minute count starts with this update.' ?></p>
  </section>

  <section class="card card-gap">
    <h2 class="h2">Media server</h2>
    <form method="post" action="owner">
      <input type="hidden" name="action" value="switch">
      <?php foreach (VOICE_BACKENDS as $b): $ready = isset($have[$b]); ?>
      <label class="opt<?= $b === $current ? ' cur' : '' ?><?= $ready ? '' : ' off' ?>">
        <input type="radio" name="to" value="<?= $e($b) ?>"<?= $b === $current ? ' checked' : '' ?><?= $ready ? '' : ' disabled' ?>>
        <span><strong><?= $e(VOICE_BACKEND_LABEL[$b]) ?></strong><?= $b === $current ? ' <em>active</em>' : '' ?><br><small><?= $e($ready ? $about[$b] : 'Not set up yet.') ?></small></span>
      </label>
      <?php endforeach; ?>
      <label class="check"><input type="checkbox" name="force" value="1"> Switch even if people are in the room (they get disconnected and rejoin on the new server)</label>
      <button class="primary" type="submit">Switch</button>
    </form>
  </section>

  <section class="card card-gap">
    <h2 class="h2">Individual logins</h2>
    <p class="occ">An individual login starts with a personal link, an invitation for one person. With it they choose their own password, once. After that they log in with their name and that password on any device, with no time limit, until you revoke them. They can change their name and password themselves. Revoking one person changes nothing for the others.</p>
    <?php if ($newLink !== ''): ?>
    <p class="msg"><?= $relinked ? 'New link for' : 'Personal link for' ?> <strong><?= $e($newName) ?></strong><?= $relinked ? ': their old password and logins no longer work' : '' ?>. Copy it now, it is shown only this once, and send it to them. It works once: whoever saves a password with it gets the login.</p>
    <input class="link" type="text" readonly value="<?= $e($newLink) ?>" aria-label="Personal link for <?= $e($newName) ?>">
    <?php endif; ?>
    <?php
      $subs = json_decode((string)@file_get_contents(SUBS_FILE), true)['subs'] ?? [];
      $bell = [];
      foreach ($subs as $s) { if ($s['person'] !== '') { $bell[$s['person']] = ($bell[$s['person']] ?? 0) + 1; } }
      $plist = array_filter(people_load(), function ($p) { return empty($p['revoked']); });
      $spent = time_spent(30);
      /** Time spent over 30 days, or null when they were last in before it was measured. */
      $mins = function (int $m, int $last) use ($spent): ?int {
          return ($m > 0 || ($spent['since'] && $last >= $spent['since'])) ? $m : null;
      };
    ?>
    <?php if ($plist): ?>
    <ul class="plist">
      <?php foreach ($plist as $pid => $p):
        $last = (int)($p['last_seen'] ?? 0);
        $pm = $mins((int)($spent['people'][$pid] ?? 0), $last);
        $bits = [((string)($p['pw_hash'] ?? '') !== '') ? 'own password' : 'no password chosen yet'];
        $inv = (string)($p['invited_as'] ?? '');
        if ($inv !== '' && mb_strtolower($inv) !== mb_strtolower((string)$p['name'])) {
            array_unshift($bits, 'invited as ' . $inv);   // they renamed themselves
        }
        if ($last) {
            $bits[] = 'last in ' . $when($last);
            $bits[] = $pm === null ? 'time not measured' : spent_label($pm) . ' in 30 days';
        }
        if (!empty($bell[$pid])) {
            $bits[] = 'notifications on ' . (int)$bell[$pid] . ' device' . ($bell[$pid] > 1 ? 's' : '');
        }
      ?>
      <li>
        <span class="pn"><?= $e($p['name']) ?><small><?= $e(implode(' · ', $bits)) ?></small></span>
        <span class="acts">
          <form method="post" action="owner">
            <input type="hidden" name="action" value="relink">
            <input type="hidden" name="id" value="<?= $e($pid) ?>">
            <button class="ctl small" type="submit" title="For a forgotten password: their old password and logins stop working">New link</button>
          </form>
          <form method="post" action="owner">
            <input type="hidden" name="action" value="revoke">
            <input type="hidden" name="id" value="<?= $e($pid) ?>">
            <button class="ctl small danger" type="submit">Revoke</button>
          </form>
        </span>
      </li>
      <?php endforeach; ?>
    </ul>
    <?php endif; ?>
    <form method="post" action="owner" class="padd">
      <input type="hidden" name="action" value="addperson">
      <label for="pname">New personal link for</label>
      <input id="pname" name="name" maxlength="32" autocomplete="off" required placeholder="Name, e.g. simon">
      <button class="primary" type="submit">Create link</button>
      <?php if ($pmsg !== ''): ?><p class="msg<?= $perr ? ' err' : '' ?>" role="alert"><?= $e($pmsg) ?></p><?php endif; ?>
    </form>
    <?php $guests = recent_guests(30); ?>
    <h3 class="h3">General login (room password), last 30 days</h3>
    <?php if ($guests): ?>
    <ul class="plist">
      <?php foreach ($guests as $gname => $g): ?>
      <li>
        <span class="pn"><?= $e($gname) ?><small>last in <?= $e($when((int)$g['last'])) ?> · <?= (int)$g['visits'] === 1 ? '1 visit' : (int)$g['visits'] . ' visits' ?></small></span>
        <span class="spent<?= $g['minutes'] === null ? ' unk' : '' ?>"><?= $e($g['minutes'] === null ? 'not measured' : spent_label((int)$g['minutes'])) ?></span>
      </li>
      <?php endforeach; ?>
    </ul>
    <p class="unote"><?= $spent['since'] ? 'Time spent is counted once a minute since ' . $e($when((int)$spent['since'])) . '; visits before that show “not measured”.' : 'Time spent is counted once a minute from now on; earlier visits show “not measured”.' ?> To shut out everyone on the general login: change the room password (<code>voice-room passwd</code>).</p>
    <?php else: ?>
    <p class="occ">Nobody.</p>
    <?php endif; ?>
  </section>

  <section class="card card-gap">
    <h2 class="h2">Your owner account</h2>
    <?php $opw = owner_pw_state(); ?>
    <p class="occ">Signing in with the password: <?= $opw['locked']
        ? 'paused since ' . $e($when($opw['locked'])) . ', after too many wrong tries. Your owner link also reopens it.'
        : 'open' . ($opw['fails'] ? ', ' . (int)$opw['fails'] . ' wrong in the last 24 hours (it pauses at ' . OWNER_PW_MAX_FAILS . ').' : '.') ?></p>
    <?php if ($opw['locked']): ?>
    <form method="post" action="owner"><input type="hidden" name="action" value="pwreopen"><button class="ctl small" type="submit">Reopen password sign-in</button></form>
    <?php endif; ?>
    <form method="post" action="owner">
      <input type="hidden" name="action" value="account">
      <label for="acu">Username</label>
      <input id="acu" name="username" maxlength="32" autocomplete="username" autocapitalize="off" spellcheck="false" value="<?= $e(owner_user()) ?>" placeholder="None yet">
      <label for="acc">Current password</label>
      <input id="acc" name="current" type="password" autocomplete="current-password" required>
      <label for="acn">New password (leave empty to keep it; any length)</label>
      <input id="acn" name="newpw" type="password" autocomplete="new-password">
      <label for="acn2">The same new password again</label>
      <input id="acn2" name="newpw2" type="password" autocomplete="new-password">
      <p class="occ">Once a username is set, signing in with the password asks for it too (empty: the password alone). Username and password also work under Individual login on the room page: one login for both. A new password signs you out on your other devices; your owner link keeps working.</p>
      <button class="primary" type="submit">Save</button>
      <?php if ($amsg !== ''): ?><p class="msg err" role="alert"><?= $e($amsg) ?></p><?php endif; ?>
    </form>
  </section>

  <form method="post" action="owner" class="out">
    <input type="hidden" name="action" value="logout">
    <button class="ctl" type="submit">Sign out</button>
  </form>
  <form method="post" action="owner">
    <input type="hidden" name="action" value="logoutall">
    <button class="linkbtn" type="submit">Sign out on all devices</button>
  </form>
<?php endif; ?>
</main>
</body>
</html>
