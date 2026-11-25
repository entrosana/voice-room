<?php
/**
 * POST /join.php
 *   {"name": "...", "password": "...", "device": "..."}   room password (the public front door)
 *   {"login": "...", "device": "..."}                     personal login (a device login from below)
 *   200 {url, token, room, identity, name, person, red, dtx, grant, vapid, room_id, room_name, e2ee}
 *                                            join token for one room, mic only
 *   Any join may name a room (since 2026-11-11): "room": "<id>" (none = the main room).
 *     main room: as above. An owner room with its own password: "password" = that one, for
 *     guests and individual logins (the owner needs none); without one: like the main room.
 *     A private room: "auth" (from the password, see lib.php ROOMS_FILE) for everyone, the
 *     owner too; e2ee: true. 404 {error: "room"} closed or gone · 401 {error: "password"|"auth"}
 *     409 {error: "name_login"} a guest's name is an individual login's or the owner's ·
 *     409 {error: "name_room"} it is a room's name · 409 {error: "name_used"} someone else in any
 *     room goes by it right now (one namespace for rooms, logins and guests, 2026-11-12)
 *
 * Rooms (2026-11-11):
 *   {"rooms": true, "login"?: "...", "owner"?: true, "want"?: "<link #part>"}   the room picker:
 *                                            200 {rooms: [{id, name, kind, pw, own, e2ee, mine, people, link}], private: bool, iter,
 *                                            want: the room id that link means, or null}. A link's #part is the room's
 *                                            name (#games), a private room's name-id (#annas-room-x0123456789) or r=<id>
 *   {"unlock": "<room id>"}                  200 {salt, iter} for an end-to-end encrypted room (a private room with a
 *                                            password, or an owner room made encrypted): to derive "auth" and the key
 *   {"private": "get"|"set"|"delete", "login": "..."}   an individual login's own private room:
 *                                            get 200 {room: {id, name, link, open, people} | null, iter}
 *                                            set {salt, iter, auth} creates it or gives it a new password;
 *                                            set {open: true}: no password (open to anyone with the link, not encrypted)
 *                                            name {name}: its own name ('' = "<name>'s room"): 200 {room} · 409 {error, message}
 *                                            listed {listed: bool}: in the room list for everyone, or only via its link
 *                                            (set takes "listed" too, when it creates the room; unlisted by default)
 *   {"mutes": "<room id>", "login": "..."}   its owner, in their private room: 200 {muted: [identities they may unmute]}
 *   {"moderate": "mute"|"unmute"|"kick", "login", "room", "identity"}   its owner acts on someone in it:
 *                                            200 {ok, message} · 409 {ok: false, message} · 403 not their room
 *                                            (everyone in it is disconnected then) · delete removes it
 *
 * Personal logins (owner, 2026-11-09: people choose their own password, no expiry, valid until removed):
 *   {"setup": "<link key>", "check": true}   200 {name, setup: true} · 401 {error: "used", name} once a password was chosen
 *   {"setup": "<link key>", "newpw": "...", "name": "..."}   the person chooses their password (and may change
 *                                            their name): 200 {name, person, login}; the link is used up · 409 name taken
 *   {"user": "<name>", "password": "...", "remember": bool}   log in on any device: 200 {name, person, login};
 *                                            the owner's username + password work here too (one login, owner
 *                                            2026-11-09): that signs this browser in as owner, login = "owner";
 *                                            423 {error: "owner_locked"} while owner password sign-in is paused
 *   {"owner": true, "device": "..."}         join as the owner (owner cookie), no room password
 *   {"account": "<login>", "password": "<current>", "name": "...", "newpw": "..."}   change own name and/or
 *                                            password: 200 {name, changed}; a new password logs out the other devices
 *   {"logout": "<login>" | "owner"}          204: that device's login stops working / owner signed out here
 *   {"peek": "<grant>"}                      who is in the room now, for the Windows app's tray:
 *                                            200 {people: [{name, id, person}]} · 401 {error: "grant"}
 *   {"feed": "<grant>", "after": n}          joins announced after number n (-1: just the current number),
 *                                            for the Windows app's notifications: 200 {n, joins: [{n, t, name, person}]}
 *
 * Contacts and calls (2026-11-24; the whole contract with the apps is in CALLS.md), for accounts only
 * ("login" or "owner": true): {"contacts": "list"|"add"|"accept"|"decline"|"cancel"|"remove", ...},
 * {"call": "ring"|"state"|"cancel"|"incoming"|"answer"|"decline", ...}, {"listen": true}.
 *
 *   401 wrong password, unknown or revoked link / login · 429 too many failures from this address · 4xx bad request
 *
 * The record is DNS-only (no Cloudflare in front), so REMOTE_ADDR is the real
 * client and nothing forwarded is trusted.
 */
declare(strict_types=1);

require dirname(__DIR__) . '/voice-data/lib.php';

header('Content-Type: application/json; charset=utf-8');
header('Cache-Control: no-store');
header('X-Content-Type-Options: nosniff');
header('X-Robots-Tag: noindex, nofollow');

function reply(int $code, array $body): void
{
    http_response_code($code);
    echo json_encode($body, JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE);
    exit;
}

/** Who is in the room (name, identity, person), asked from LiveKit at most every 10 s however many tray apps poll. */
function peek_people(array $cfg): ?array
{
    $f = VOICE_DATA . '/state/peek.json';
    $c = json_decode((string)@file_get_contents($f), true);
    if (is_array($c) && isset($c['people']) && time() - (int)($c['at'] ?? 0) < 10) {
        return $c['people'];
    }
    $people = room_people($cfg);
    if ($people === null) {
        return null;
    }
    $out = [];
    foreach ($people as $p) {
        $out[] = ['name' => $p['name'] !== '' ? $p['name'] : $p['identity'], 'id' => $p['identity'], 'person' => $p['person']];
    }
    @file_put_contents($f, json_encode(['at' => time(), 'people' => $out], JSON_UNESCAPED_UNICODE), LOCK_EX);
    return $out;
}

$cfg = voice_cfg();

if (($_SERVER['REQUEST_METHOD'] ?? '') !== 'POST') {
    header('Allow: POST');
    reply(405, ['error' => 'method']);
}
$origin = $_SERVER['HTTP_ORIGIN'] ?? '';
if ($origin !== '' && $origin !== $cfg['origin']) {
    reply(403, ['error' => 'origin']);
}
$raw = file_get_contents('php://input', false, null, 0, 16384);   // room for long passwords
$in = json_decode((string)$raw, true);
if (!is_array($in)) {
    reply(400, ['error' => 'bad_request']);
}
/** A string field of the request ('' if missing, not a string, or longer than $max bytes). */
$str = function (string $k, int $max = 256) use ($in): string {
    $v = $in[$k] ?? '';
    return is_string($v) && strlen($v) <= $max ? $v : '';
};

$ip = (string)($_SERVER['REMOTE_ADDR'] ?? '?');
$device = $str('device', 40);
$device = preg_match('/^[A-Za-z0-9_-]{8,40}$/', $device) ? $device : '';

if (isset($in['logout'])) {   // also when rate-limited: logging out never hurts
    if ($str('logout', 64) === 'owner') {
        if (owner_cookie_ok($_COOKIE[OWNER_COOKIE] ?? null)) {
            join_log("OWNER sign-out (room page) ip=$ip");
        }
        owner_cookie_clear();
    } else {
        $who = person_logout($str('logout', 64));
        if ($who !== null) {
            join_log("LOGOUT ip=$ip person=$who");
        }
    }
    http_response_code(204);
    exit;
}

// ---- the Windows app's tray (owner, 2026-11-09; WebView2 has no Web Push). Only for a device
// that joined within 90 days (the join proof the page keeps), a guest only if the room password
// has not changed since, a person only while not revoked.
$trayAllowed = function (string $grant): bool {
    $g = grant_read($grant, 90 * 86400);
    if ($g === null) {
        return false;
    }
    if ($g['p'] === '') {
        return $g['t'] >= (int)@filemtime(VOICE_DATA . '/password.hash');
    }
    if ($g['p'] === 'owner') {
        return true;
    }
    $pp = people_load()[$g['p']] ?? null;
    if (!is_array($pp) || !empty($pp['revoked'])) {
        return false;
    }
    $login = grant_login($g);   // a proof from "listen" ends with the login it was made with (CALLS.md)
    return $login === '' || login_alive($g['p'], $login);
};
// joins as they are announced (lib.php feed_add): the app notifies within 3 s
if (isset($in['feed'])) {
    if (!$trayAllowed($str('feed', 2048))) {
        reply(401, ['error' => 'grant']);
    }
    $f = json_decode((string)@file_get_contents(FEED_FILE), true);
    $n = (int)($f['n'] ?? 0);
    $after = is_int($in['after'] ?? null) ? $in['after'] : -1;
    $joins = $after < 0 ? [] : array_values(array_filter((array)($f['joins'] ?? []), function ($j) use ($after) {
        return (int)($j['n'] ?? 0) > $after;
    }));
    reply(200, ['n' => $n, 'joins' => $joins]);
}
// who is in the room now: the icon's tooltip
if (isset($in['peek'])) {
    if (!$trayAllowed($str('peek', 2048))) {
        reply(401, ['error' => 'grant']);
    }
    $now = peek_people($cfg);
    if ($now === null) {
        reply(503, ['error' => 'unavailable']);
    }
    reply(200, ['people' => $now]);
}

/** Who is asking, without counting anything: ['owner'|'person'|'guest', person id, person record]. */
$caller = function () use ($in, $str): array {
    if (!empty($in['owner']) && owner_cookie_ok($_COOKIE[OWNER_COOKIE] ?? null)) {
        return ['owner', 'owner', null];
    }
    if (isset($in['login'])) {
        $p = person_by_login($str('login', 64));
        if ($p !== null) {
            return ['person', $p['id'], $p];
        }
    }
    return ['guest', '', null];
};
/** A private room as its owner sees it on the page. */
$ownRoom = function (array $cfg, ?array $r): ?array {
    if ($r === null) {
        return null;
    }
    $now = rooms_now($cfg);
    return ['id' => $r['id'], 'name' => $r['name'], 'label' => (string)($r['label'] ?? ''), 'link' => room_link($cfg, $r), 'open' => !$r['own_pw'],
        'listed' => (bool)$r['listed'],
        'people' => $now === null ? null : (int)($now[room_lk($cfg, $r['id'])] ?? 0)];
};

// ---- the room picker (several rooms since 2026-11-11)
if (isset($in['rooms'])) {
    [$as, $pid] = $caller();
    $want = room_from_link($str('want', 64)) ?? '';   // a room link's #part: an id, a private room's name-id, an owner room's name
    $list = rooms_for($cfg, $as, $as === 'person' ? $pid : '', $want);
    if (!in_array($want, array_column($list, 'id'), true)) {
        $want = '';   // closed, deleted, or never there: the link means no room
    }
    reply(200, ['rooms' => $list, 'private' => $as === 'person', 'iter' => PRIVATE_ITER, 'want' => $want !== '' ? $want : null]);
}
// ---- what a device needs to turn a private room's password into its proof and key: public, random per password
if (isset($in['unlock'])) {
    $r = room_get($str('unlock', 16));
    if ($r === null || empty($r['e2ee'])) {
        reply(404, ['error' => 'room']);   // no such room, or one that isn't end-to-end encrypted (nothing to unlock)
    }
    reply(200, ['salt' => (string)$r['salt'], 'iter' => (int)$r['iter']]);
}

$max = (int)$cfg['rl_max_fail'];
$fail = function (string $what, string $code, string $name = '', string $extra = '') use ($cfg, $ip) {
    rl_update($cfg, $ip, function (array $fails) {
        $fails[] = time();
        return [$fails, null];
    });
    join_log("$what ip=$ip" . ($name !== '' ? ' name=' . json_encode($name) : '') . $extra);
    usleep(400000);
    reply(401, ['error' => $code]);
};
$blocked = rl_update($cfg, $ip, function (array $fails) use ($max) {
    return [$fails, count($fails) >= $max];
});
if ($blocked) {
    join_log("LIMITED ip=$ip");
    header('Retry-After: ' . (int)$cfg['rl_window']);
    reply(429, ['error' => 'rate_limited']);
}

/**
 * Let them in: the join token for that room and the rest of the join reply. Everything about who may
 * come in is decided before this. $extra: more reply fields; $note: more for the join log line.
 */
$letIn = function (string $as, string $personId, string $loginHash, string $name, string $roomId, array $room, array $extra = [], string $note = '') use ($cfg, $ip, $device) {
    if ($as === 'person') {
        person_seen($personId, $loginHash);
    }
    @unlink(VOICE_DATA . '/state/rooms-now.json');   // someone is about to be in a room: the next room list counts afresh

    // Same name twice must not kick the first person out (LiveKit drops the older
    // connection on a duplicate identity), so the identity gets a random tail.
    $identity = mb_substr(preg_replace('/[^\p{L}\p{N}_.-]+/u', '-', $name), 0, 24) . '~' . bin2hex(random_bytes(3));
    join_log($room['kind'] === 'private' ? "OK private room=$roomId ip=$ip$note"
        : 'OK ip=' . $ip . ' name=' . json_encode($name) . " identity=$identity" . ($personId !== '' ? " person=$personId" : '') . ($roomId !== 'main' ? " room=$roomId" : '') . $note);

    reply(200, [
        'url' => $cfg['ws_url'],
        'token' => join_token($cfg, $identity, $name, ['person' => $personId, 'device' => $device], room_lk($cfg, $roomId)),
        'room' => room_lk($cfg, $roomId),
        'room_id' => $roomId,
        'room_name' => $room['name'],
        'e2ee' => !empty($room['e2ee']),   // a private room with a password: the page encrypts with the key from it
        'identity' => $identity,
        'name' => $name,
        'person' => $personId !== '' ? $personId : null,
        'red' => !empty($cfg['red']),
        // Opus DTX: off unless the media server's entry in backends.php says 'dtx' => true (audio plan 2026-11-25,
        // Gianson «klarheit»). With DTX a microphone stops sending in pauses, and the start of the next word can
        // come out cut or weak; without it a silent or muted microphone keeps sending small packets. The page,
        // Android from 2.20 and the Windows app from 0.6.8 follow this (a missing field there = on, as before).
        'dtx' => !empty($cfg['dtx']),
        // for notifications: proof of this join, and the key browsers subscribe with
        'grant' => grant_make($personId, $device, $identity, $roomId),
        'vapid' => vapid_public(),
    ] + $extra);
};

// ---- contacts and calls (owner 2026-11-24: «adressable to individual users, adding a contactbook Feature with
// contacts who connected their Accounts. Then when i am in a room i can open adress book and select connected
// contacts to call into the room», «Both accept»). Accounts only. The contract with the apps: CALLS.md.
if (isset($in['contacts']) || isset($in['call']) || isset($in['listen'])) {
    [$as, $me, $p] = $caller();
    if ($as === 'guest') {
        $fail('BADLOGIN', 'login');   // no account: a guest, or a login that stopped working
    }
    if (isset($in['listen'])) {   // a join proof for the stream and notify.php, for an app that is logged in but in no room
        // an individual login's proof names this device's login (16 hex of its hash): it ends with that login
        $listen = $as === 'person' ? 'listen.' . substr((string)$p['login_hash'], 0, 16) : 'listen';
        reply(200, ['grant' => grant_make($me, $device, $listen), 'vapid' => vapid_public()]);
    }
    if (isset($in['contacts'])) {
        $op = $str('contacts', 8);
        if ($op === 'list') {
            reply(200, contacts_view($me));
        }
        if ($op === 'add') {
            $r = contact_request($me, $str('name'));
            if (isset($r['error'])) {
                reply($r['error'] === 'name' ? 400 : 409, ['error' => $r['error']]);
            }
            join_log('CONTACT ' . ($r['state'] === 'connected' ? "connected $me+{$r['id']}" : "request from=$me") . " ip=$ip");
            if ($r['to'] !== '') {
                contact_nudge($me, $r['to']);
            }
            reply(200, $r['state'] === 'connected' ? ['state' => 'connected', 'id' => $r['id']] : ['state' => 'sent']);
        }
        $other = $str($op === 'cancel' ? 'rid' : 'id', 32);
        if ($op === 'accept') {
            $r = contact_accept($me, $other);
            if (isset($r['error'])) {
                reply($r['error'] === 'full' ? 409 : 404, ['error' => $r['error']]);
            }
            join_log("CONTACT connected $me+$other ip=$ip");
            reply(200, $r);
        }
        if (in_array($op, ['decline', 'cancel', 'remove'], true)) {
            contact_drop($me, $op, $other);
            if ($op === 'remove') {
                join_log("CONTACT removed $me-$other ip=$ip");
            }
            reply(200, []);
        }
        reply(400, ['error' => 'bad_request']);
    }
    $op = $str('call', 12);
    if ($op === 'ring') {   // from the room the caller is in, into that room
        $roomId = $str('room', 16);
        $room = room_id_valid($roomId) ? room_get($roomId) : null;
        if ($room === null || $room['closed']) {
            reply(404, ['error' => 'room']);
        }
        $to = is_array($in['to'] ?? null) ? array_values($in['to']) : [];
        if (!$to || count($to) > CALL_TO_MAX) {
            reply(400, ['error' => 'to']);
        }
        $people = room_people($cfg, room_lk($cfg, $roomId));
        if ($people === null) {
            reply(503, ['error' => 'unavailable']);
        }
        if (!in_array($me, array_column($people, 'person'), true)) {
            reply(403, ['error' => 'not_in_room']);   // only from inside the room, as this account
        }
        if (count($people) >= (int)$cfg['max_participants']) {
            reply(409, ['error' => 'room_full']);
        }
        [$code, $body] = call_ring($me, $room, $people, $to, $ip);
        reply($code, $body);
    }
    if ($op === 'state') {
        reply(200, ['calls' => call_states($me, is_array($in['ids'] ?? null) ? $in['ids'] : [])]);
    }
    if ($op === 'incoming') {
        reply(200, ['calls' => calls_incoming($me)]);
    }
    $cid = $str('id', 24);
    if ($op === 'cancel' || $op === 'decline') {   // the caller hangs up, or the callee says no
        [$was, $state] = call_move($cid, $me, $op === 'cancel' ? 'from' : 'to', ['ringing', 'answering'], $op === 'cancel' ? 'cancelled' : 'declined');
        if ($was !== null) {
            call_ended($cid, $was, $state);
        }
        reply(200, ['state' => $state]);
    }
    if ($op === 'answer') {
        calls_sweep();
        $c = calls_load()['calls'][$cid] ?? null;
        if (!is_array($c) || $c['to'] !== $me || !in_array($c['state'], ['ringing', 'answering'], true)) {
            reply(409, ['error' => 'over', 'state' => is_array($c) && $c['to'] === $me ? (string)$c['state'] : 'gone']);
        }
        $room = room_get((string)$c['room']);
        if ($room === null || $room['closed']) {
            reply(404, ['error' => 'room']);
        }
        if (!empty($room['e2ee'])) {   // its key comes from its password, which this server never has
            $auth = $str('auth', 64);
            if ($auth === '') {   // picked up: the other devices stop, the caller sees "answering", and 2 minutes to type the password
                [$was] = call_move($cid, $me, 'to', ['ringing'], 'answering', time() + CALL_HOLD);
                if ($was !== null) {
                    call_ended($cid, $was, 'answered', 'picked up');
                }
                reply(401, ['error' => 'auth', 'salt' => (string)$room['salt'], 'iter' => (int)$room['iter']]);
            }
            if (room_admit($room, $as, '', $auth) !== '') {
                $fail('WRONG call', 'auth', '', " room={$room['id']}");
            }
        }
        $here = room_people($cfg, room_lk($cfg, $room['id']));
        if ($here !== null && count($here) >= (int)$cfg['max_participants']) {
            reply(409, ['error' => 'room_full']);
        }
        [$was, $state] = call_move($cid, $me, 'to', ['ringing', 'answering'], 'answered');
        if ($was === null) {
            reply(409, ['error' => 'over', 'state' => $state]);
        }
        if ($was['state'] === 'ringing') {
            call_ended($cid, $was, 'answered');   // its other devices stop ringing
        } else {
            join_log('CALL answered call=' . substr($cid, 0, 8) . ' from=' . $was['from'] . " to=$me room={$room['id']}");
        }
        $letIn($as, $me, $as === 'person' ? (string)$p['login_hash'] : '', account_name($me), $room['id'], $room, ['call' => $cid], ' call=' . substr($cid, 0, 8));
    }
    reply(400, ['error' => 'bad_request']);
}

// ---- an individual login's own private room (2026-11-11): create, new password, delete
if (isset($in['private'])) {
    $p = person_by_login($str('login', 64));
    if ($p === null) {
        $fail('BADLOGIN', 'login');   // logged out on the server, revoked, or given a new link
    }
    $op = $str('private', 8);
    $mine = private_id_of($p['id']);
    if ($op === 'get') {
        reply(200, ['room' => $ownRoom($cfg, $mine !== '' ? room_get($mine) : null), 'iter' => PRIVATE_ITER]);
    }
    if ($op === 'name') {   // its own name (2026-11-12): shown in the room list and in its link; '' = "<name>'s room"
        if ($mine === '') {
            reply(404, ['error' => 'room']);
        }
        $err = private_label($p['id'], $str('name', 256));
        if ($err !== '') {
            reply(409, ['error' => 'name', 'message' => $err]);
        }
        join_log("PRIVATE named room=$mine person={$p['id']} ip=$ip");
        reply(200, ['room' => $ownRoom($cfg, room_get($mine))]);
    }
    if ($op === 'listed') {   // in the room list for everyone, or only through its link (2026-11-12)
        if ($mine === '') {
            reply(404, ['error' => 'room']);
        }
        $on = !empty($in['listed']);
        rooms_update(function (array $rooms) use ($mine, $on) {
            $rooms[$mine]['listed'] = $on;
            return [$rooms, null];
        });
        join_log('PRIVATE ' . ($on ? 'listed' : 'unlisted') . " room=$mine person={$p['id']} ip=$ip");
        reply(200, ['room' => $ownRoom($cfg, room_get($mine))]);
    }
    if ($op === 'delete') {
        if ($mine !== '') {
            room_forget($mine);
            room_empty($cfg, $mine);
            join_log("PRIVATE deleted room=$mine person={$p['id']} ip=$ip");
        }
        reply(200, ['room' => null]);
    }
    if ($op !== 'set') {
        reply(400, ['error' => 'bad_request']);
    }
    $open = !empty($in['open']);   // no password: an open room, not end-to-end encrypted (2026-11-11)
    $salt = $open ? '' : $str('salt', 32);
    $auth = $open ? '' : $str('auth', 64);
    $iter = $open ? 0 : (is_int($in['iter'] ?? null) ? $in['iter'] : 0);
    if (!$open && (!preg_match('/^[A-Za-z0-9_-]{22}$/', $salt) || !preg_match('/^[A-Za-z0-9_-]{43}$/', $auth)
        || $iter < PRIVATE_ITER_MIN || $iter > PRIVATE_ITER_MAX)) {
        reply(400, ['error' => 'bad_request']);
    }
    [$rid, $existed] = private_set($p['id'], $salt, $iter, $auth, !empty($in['listed']));   // listed: only when it is created
    if ($existed) {
        room_empty($cfg, $rid);   // everyone in it still has the old key (or none): out, in again
    }
    join_log('PRIVATE ' . ($existed ? ($open ? 'now open' : 'new password') : ($open ? 'created open' : 'created')) . " room=$rid person={$p['id']} ip=$ip");
    reply(200, ['room' => $ownRoom($cfg, room_get($rid))]);
}

// ---- the owner of a private room, in it (2026-11-12): whom they muted, and mute / unmute / remove
if (isset($in['moderate']) || isset($in['mutes'])) {
    $p = person_by_login($str('login', 64));
    if ($p === null) {
        $fail('BADLOGIN', 'login');
    }
    $r = room_get($str(isset($in['mutes']) ? 'mutes' : 'room', 16));
    if ($r === null || $r['kind'] !== 'private' || ($r['owner'] ?? '') !== $p['id']) {
        reply(403, ['error' => 'not_yours']);   // only the room's owner, and only in their own private room
    }
    if (isset($in['mutes'])) {
        reply(200, ['muted' => private_muted($r['id'], room_people($cfg, room_lk($cfg, $r['id'])) ?? [])]);
    }
    $act = $str('moderate', 8);
    if (!in_array($act, ['mute', 'unmute', 'kick'], true)) {
        reply(400, ['error' => 'action']);
    }
    [$ok, $message] = private_act($cfg, $act, $str('identity', 64), $r);
    reply($ok ? 200 : 409, ['ok' => $ok, 'message' => $message]);
}

// ---- the personal link: check it, then choose the password with it (once)
if (isset($in['setup'])) {
    $key = $str('setup', 64);
    $p = person_by_key($key);
    if ($p === null) {
        $fail('BADKEY', 'key');
    }
    if ($p['used']) {
        reply(401, ['error' => 'used', 'name' => (string)$p['name']]);
    }
    if (!empty($in['check'])) {
        reply(200, ['name' => (string)$p['name'], 'setup' => true]);
    }
    $pw = $str('newpw', PW_MAX_BYTES);
    if (!pw_acceptable($pw)) {
        reply(400, ['error' => 'weak']);   // only an empty password
    }
    $newName = clean_name($str('name'));
    if (isset($in['name']) && $newName === '') {
        reply(400, ['error' => 'name']);
    }
    $r = person_choose_password($key, $pw, $newName);
    if (isset($r['error'])) {
        reply($r['error'] === 'taken' ? 409 : 401, ['error' => $r['error'], 'name' => (string)$p['name']]);
    }
    join_log("PASSWORD chosen ip=$ip person={$r['id']}" . ($r['name'] !== $p['name'] ? ' renamed=' . json_encode($r['name']) : ''));
    reply(200, ['name' => $r['name'], 'person' => $r['id'], 'login' => $r['login']]);
}

// ---- logged in: change own name and/or password; the current password confirms it
if (isset($in['account'])) {
    $newName = clean_name($str('name'));
    if (isset($in['name']) && $newName === '') {
        reply(400, ['error' => 'name']);
    }
    $r = person_update_self($str('account', 64), $str('password', PW_MAX_BYTES), $newName, $str('newpw', PW_MAX_BYTES));
    if (isset($r['error'])) {
        if ($r['error'] === 'password' || $r['error'] === 'login') {   // these count toward the limit
            $fail($r['error'] === 'password' ? 'BADPW account' : 'BADLOGIN', $r['error']);
        }
        reply($r['error'] === 'taken' ? 409 : 400, ['error' => $r['error']]);
    }
    join_log("ACCOUNT ip=$ip person={$r['id']} changed=" . ($r['changed'] ? implode(',', $r['changed']) : 'nothing')
        . (in_array('name', $r['changed'], true) ? ' name=' . json_encode($r['name']) : ''));
    reply(200, ['name' => $r['name'], 'changed' => $r['changed']]);
}

// ---- log in with name + own password: a new device login
if (isset($in['user'])) {
    $name = clean_name($str('user'));
    $pw = $str('password', PW_MAX_BYTES);
    $r = $name !== '' ? person_password_login($name, $pw) : null;
    // the owner's username: also counted for the owner account, from every address together, and
    // refused while owner password sign-in is paused (lib.php owner_pw_*; SECURITY-HARDENING.md item 1)
    $ownerName = $r === null && $name !== '' && owner_user() !== '' && mb_strtolower($name) === mb_strtolower(owner_user());
    if ($ownerName && owner_pw_locked()) {
        join_log("OWNER refused (password sign-in paused) ip=$ip");
        reply(423, ['error' => 'owner_locked']);
    }
    if ($ownerName && owner_login_ok($name, $pw)) {
        owner_cookie_set(!empty($in['remember']));   // the same sign-in as on the owner page
        join_log("OWNER sign-in (room page) ip=$ip");
        reply(200, ['name' => owner_user(), 'person' => 'owner', 'login' => 'owner']);
    }
    if ($r === null) {
        if ($ownerName) {
            owner_pw_failed($ip);
        }
        $fail('BADLOGIN', 'login', $name);
    }
    join_log("LOGIN ip=$ip person={$r['id']}");
    reply(200, ['name' => $r['name'], 'person' => $r['id'], 'login' => $r['login']]);
}

// ---- join: with a device login, or name + room password; in the main room or the one asked for
$personId = '';
$loginHash = '';
if (!empty($in['owner'])) {   // the owner, signed in on this device: no room password
    if (!owner_cookie_ok($_COOKIE[OWNER_COOKIE] ?? null)) {
        reply(401, ['error' => 'login']);   // signed out meanwhile; nothing to guess here (the cookie is signed)
    }
    $as = 'owner';
    $personId = 'owner';
    $name = owner_user() !== '' ? owner_user() : 'Owner';
} elseif (isset($in['login'])) {
    $p = person_by_login($str('login', 64));
    if ($p === null) {
        $fail('BADLOGIN', 'login');   // logged out on the server, revoked, or given a new link
    }
    $as = 'person';
    $personId = $p['id'];
    $loginHash = $p['login_hash'];
    $name = (string)$p['name'];
} else {
    $as = 'guest';
    $name = clean_name($str('name'));
    if ($name === '') {
        reply(400, ['error' => 'name']);
    }
}
$roomId = isset($in['room']) ? $str('room', 16) : 'main';
$room = room_id_valid($roomId) ? room_get($roomId) : null;
if ($room === null || $room['closed']) {
    reply(404, ['error' => 'room']);   // closed by the owner, deleted, or never there
}
$private = $room['kind'] === 'private';
$e2ee = !empty($room['e2ee']);   // a private room with a password, or an encrypted owner room (2026-11-12)
$pw = $str('password', PW_MAX_BYTES);
$auth = $str('auth', 64);
if ($e2ee ? $auth === '' : ($pw === '' && room_admit($room, $as, '', '') !== '')) {
    reply(401, ['error' => $e2ee ? 'auth' : 'password']);   // nothing typed yet: not a failure
}
$why = room_admit($room, $as, $pw, $auth);
if ($why !== '') {
    // a private room's guests stay unnamed in the log, as when they get in
    $fail($private ? 'WRONG private' : 'WRONG', $why, $private ? '' : $name, $roomId !== 'main' ? " room=$roomId" : '');
}
if ($as === 'guest') {   // unique names (owner, 2026-11-11): not a login's name, not someone else's in that room
    $clash = guest_name_problem($cfg, $roomId, $name, $device);
    if ($clash !== '') {
        reply(409, ['error' => $clash]);
    }
}
$letIn($as, $personId, $loginHash, $name, $roomId, $room);
