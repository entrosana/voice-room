<?php
/**
 * Voice room on the Infomaniak VPS (voice.entrosana.com; Metanet until 2026-11-24): shared code for the web pages
 * (join.php, switch.php: PHP 8.5 FPM) and the owner CLI (admin.php, chroot
 * php 7.4). Keep it 7.4-compatible.
 *
 * Lives outside the webroot in ~/voice-data/. Next to it, all chmod 600:
 *   config.php      room, origin (+ legacy Metanet keys), written by `voice-room init`
 *   backends.php    both media servers: infomaniak (the own SFU on the VPS) and cloud
 *                   (LiveKit Cloud), each ws_url/twirp/api_key/api_secret/red
 *   backend         one word: which of them new joins use (default infomaniak; the old word metanet reads as infomaniak)
 *   password.hash   bcrypt of the room password (`voice-room passwd`)
 *   owner.hash      bcrypt of the owner password for /switch (`voice-room ownerpw`)
 *   owner.secret    HMAC key for the owner's sign-in cookie
 *   state/          rate limit + join log (IP addresses removed after IP_KEEP_DAYS)
 */
declare(strict_types=1);

const VOICE_DATA = __DIR__;
const VOICE_BACKENDS = ['infomaniak', 'cloud'];
const VOICE_BACKEND_LABEL = ['infomaniak' => 'Infomaniak', 'cloud' => 'LiveKit Cloud'];
const OWNER_COOKIE = 'vr_owner';
const OWNER_TTL = 43200;          // 12 h: a password sign-in without "Remember me"
const OWNER_KEEP = 400 * 86400;   // browsers keep a cookie 400 days at most, so a remembered sign-in is renewed on every visit

// ------------------------------------------------------------- config

/** The own SFU was called "metanet" until it moved to the Infomaniak VPS (2026-11-24): the old word still reads. */
function backend_id(string $b): string
{
    return $b === 'metanet' ? 'infomaniak' : $b;
}

function voice_backends(): array
{
    $f = VOICE_DATA . '/backends.php';
    $all = [];
    foreach (is_file($f) ? (array)(require $f) : [] as $b => $c) {
        $all[backend_id((string)$b)] = $c;
    }
    return $all;
}

function voice_backend(): string
{
    $b = backend_id(trim((string)@file_get_contents(VOICE_DATA . '/backend')));
    return in_array($b, VOICE_BACKENDS, true) ? $b : 'infomaniak';
}

/** Active configuration: config.php, overlaid with the active backend's entry. */
function voice_cfg(): array
{
    static $cfg = null;
    if ($cfg === null) {
        $cfg = require VOICE_DATA . '/config.php';
        $b = voice_backend();
        $all = voice_backends();
        if (isset($all[$b])) {
            $cfg = array_merge($cfg, $all[$b]);
        }
        $cfg['backend'] = $b;
        $cfg += [
            'room' => 'voice-room',
            'ws_url' => 'wss://voice.entrosana.com:50443',
            'twirp' => 'http://127.0.0.1:41785/twirp/livekit.RoomService/',
            'origin' => 'https://voice.entrosana.com',
            'token_ttl' => 600,
            // RED (redundant audio packets): pointless over TCP (the old Metanet SFU),
            // useful over UDP.
            'red' => false,
            'max_participants' => 12,
            'rl_window' => 900,
            'rl_max_fail' => 8,
        ];
    }
    return $cfg;
}

/** Configuration for a given backend (for talking to the old one while switching). */
function voice_cfg_for(string $b): ?array
{
    $b = backend_id($b);
    $all = voice_backends();
    if (!isset($all[$b])) {
        return null;
    }
    $cfg = array_merge(voice_cfg(), $all[$b]);
    $cfg['backend'] = $b;
    return $cfg;
}

function voice_set_backend(string $b): void
{
    $b = backend_id($b);
    if (!in_array($b, VOICE_BACKENDS, true)) {
        throw new InvalidArgumentException("unknown backend $b");
    }
    $tmp = VOICE_DATA . '/backend.new';
    $old = umask(077);
    file_put_contents($tmp, $b . "\n");
    umask($old);
    rename($tmp, VOICE_DATA . '/backend');
}

// ------------------------------------------------------------- tokens

function b64url(string $s): string
{
    return rtrim(strtr(base64_encode($s), '+/', '-_'), '=');
}

function jwt_hs256(array $claims, string $secret): string
{
    $h = b64url(json_encode(['alg' => 'HS256', 'typ' => 'JWT']));
    $p = b64url(json_encode($claims, JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE));
    return "$h.$p." . b64url(hash_hmac('sha256', "$h.$p", $secret, true));
}

/**
 * Join token: this one room, microphone only, nothing else. $attrs (strings)
 * ride along as participant attributes: person (personal-link id, '' for the
 * shared password) and device (random per browser), used for notifications.
 */
function join_token(array $cfg, string $identity, string $name, array $attrs = [], ?string $lkRoom = null): string
{
    $now = time();
    $claims = [
        'iss' => $cfg['api_key'],
        'sub' => $identity,
        'name' => $name,
        'nbf' => $now - 5,
        'exp' => $now + (int)$cfg['token_ttl'],
        'jti' => bin2hex(random_bytes(8)),
        'video' => [
            'room' => $lkRoom ?? $cfg['room'],   // LiveKit room name: room_lk() (several rooms since 2026-11-11)
            'roomJoin' => true,
            'canPublish' => true,
            'canSubscribe' => true,
            'canPublishData' => false,
            'canPublishSources' => ['microphone'],
            'canUpdateOwnMetadata' => false,
        ],
        // Applied when the room is created by the first join. On the own SFU
        // livekit.yaml says the same; on LiveKit Cloud this is the only place.
        'roomConfig' => [
            'maxParticipants' => (int)$cfg['max_participants'],
            'emptyTimeout' => 300,
            'departureTimeout' => 20,
        ],
    ];
    $attrs = array_filter(array_map('strval', $attrs), function ($v) { return $v !== ''; });
    if ($attrs) {
        $claims['attributes'] = $attrs;
    }
    return jwt_hs256($claims, $cfg['api_secret']);
}

/** Display name: printable, single line, 1-32 characters; '' if unusable. */
function clean_name(string $raw): string
{
    $name = preg_replace('/[\p{C}]+/u', '', $raw);
    $name = trim((string)preg_replace('/\s+/u', ' ', (string)$name));
    return ($name === '' || mb_strlen($name) > 32) ? '' : $name;
}

// ------------------------------------------------------------- people (personal links + own passwords)
// people.json: id => {name, key_hash, key_used, pw_hash, pw_set, logins, created, revoked, last_seen}.
// The owner makes a personal link (#k=..., shown once, only its hash kept): an
// invitation that works once. With it the person chooses their own password
// (bcrypt hash kept); after that the link is used up and they log in with
// name + password on any device. Each device login is a random token (hash
// kept in `logins`) with no expiry (owner, 2026-11-09: "stored without limit,
// valid until removed manually"): it ends when they log out on that device,
// or when the owner revokes them or gives them a new link.

const PEOPLE_FILE = VOICE_DATA . '/people.json';
// Own passwords: any length, any characters, only not empty (owner, 2026-11-09:
// "no limits or min on characters"; empty would let anyone in by name alone).
// PW_MAX_BYTES is only a guard against absurd requests, far beyond any password.
const PW_MAX_BYTES = 4096;
const LOGINS_MAX = 20;     // device logins kept per person; the least recently used goes first
// verified against when the name is unknown, so a wrong name takes as long as a wrong password
const PW_DUMMY_HASH = '$2y$10$YJsIxPuJ/6bApj.s5uX96OJ4KyHqqafNgZWHCuGM2Tl5RqTOP2ZCy';

function people_load(): array
{
    $p = json_decode((string)@file_get_contents(PEOPLE_FILE), true);
    return is_array($p) ? $p : [];
}

/** Read-modify-write people.json under one lock: $fn(array) returns [new array, result]. */
function people_update(callable $fn)
{
    $old = umask(077);
    $fh = fopen(PEOPLE_FILE, 'c+');
    umask($old);
    if ($fh === false) {
        throw new RuntimeException('people.json not writable');
    }
    flock($fh, LOCK_EX);
    $all = json_decode((string)stream_get_contents($fh), true);
    [$all, $result] = $fn(is_array($all) ? $all : []);
    ftruncate($fh, 0);
    rewind($fh);
    fwrite($fh, json_encode($all, JSON_UNESCAPED_UNICODE | JSON_PRETTY_PRINT));
    fflush($fh);
    flock($fh, LOCK_UN);
    fclose($fh);
    return $result;
}

function person_key_hash(string $key): string
{
    return hash('sha256', 'voice-room|' . $key);
}

function login_hash(string $token): string
{
    return hash('sha256', 'voice-room-login|' . $token);
}

/**
 * The active (not revoked) person a personal link belongs to, or null.
 * 'used' => true once a password was chosen with it: then it logs nobody in.
 */
function person_by_key(string $key): ?array
{
    if (!preg_match('/^[A-Za-z0-9_-]{20,64}$/', $key)) {
        return null;
    }
    $h = person_key_hash($key);
    foreach (people_load() as $id => $p) {
        if (!empty($p['revoked'])) {
            continue;
        }
        foreach (['key_hash' => false, 'key_used' => true] as $field => $used) {
            if (hash_equals((string)($p[$field] ?? ''), $h)) {   // '' never equals a hash
                return ['id' => (string)$id, 'used' => $used] + $p;
            }
        }
    }
    return null;
}

/** One active person by id or by (unique, case-insensitive) name; null if none or ambiguous. */
function person_pick(array $all, string $which): ?string
{
    if (isset($all[$which])) {
        return empty($all[$which]['revoked']) ? $which : null;
    }
    $want = mb_strtolower(trim($which));
    $hit = array_keys(array_filter($all, function ($p) use ($want) {
        return empty($p['revoked']) && mb_strtolower((string)$p['name']) === $want;
    }));
    return count($hit) === 1 ? (string)$hit[0] : null;
}

/** New personal link: returns [id, key]. The key is not stored, only its hash. Names are unique: people log in with them. */
function person_add(string $name): array
{
    $name = clean_name($name);
    if ($name === '') {
        throw new InvalidArgumentException('The name must be 1 to 32 characters.');
    }
    $key = b64url(random_bytes(18));
    $id = 'p' . bin2hex(random_bytes(4));
    $added = people_update(function (array $all) use ($id, $name, $key) {
        if (person_name_taken($all, $name, '')) {
            return [$all, false];
        }
        $all[$id] = ['name' => $name, 'invited_as' => $name, 'key_hash' => person_key_hash($key), 'key_used' => '', 'pw_hash' => '', 'pw_set' => 0,
            'logins' => [], 'created' => time(), 'revoked' => false, 'last_seen' => 0];
        return [$all, true];
    });
    if (!$added) {
        throw new InvalidArgumentException(room_name_clash(rooms_load(), $name, '') !== ''
            ? "A room is called $name. Rooms and people need different names."
            : "Someone already has the name $name. Choose another name, or give them a new link.");
    }
    return [$id, $key];
}

/**
 * A new link for someone already on the list (forgot their password, lost a
 * device): their old link, password and every device login stop working.
 * Returns [id, key], or null if no single active person matches.
 */
function person_relink(string $which): ?array
{
    $key = b64url(random_bytes(18));
    $id = people_update(function (array $all) use ($which, $key) {
        $id = person_pick($all, $which);
        if ($id === null) {
            return [$all, null];
        }
        $all[$id] = ['key_hash' => person_key_hash($key), 'key_used' => '', 'pw_hash' => '', 'pw_set' => 0, 'logins' => []] + $all[$id];
        return [$all, $id];
    });
    return $id === null ? null : [$id, $key];
}

/** Inside people_update: a new device login for person $id, returned once (only its hash is kept). */
function person_login_add(array &$p, string $id): string
{
    $token = $id . '.' . b64url(random_bytes(24));
    $logins = (array)($p['logins'] ?? []);
    $logins[login_hash($token)] = ['created' => time(), 'last' => time()];
    uasort($logins, function ($a, $b) { return $b['last'] <=> $a['last']; });
    $p['logins'] = array_slice($logins, 0, LOGINS_MAX, true);
    return $token;
}

function pw_acceptable(string $pw): bool
{
    return $pw !== '' && strlen($pw) <= PW_MAX_BYTES;
}

/** bcrypt alone reads only the first 72 bytes; hashing down first makes every character of a long password count. */
function person_pw_hash(string $pw): string
{
    return password_hash(base64_encode(hash('sha256', $pw, true)), PASSWORD_DEFAULT);
}

function person_pw_verify(string $pw, string $hash): bool
{
    return $hash !== '' && password_verify(base64_encode(hash('sha256', $pw, true)), $hash);
}

/**
 * Inside people_update: is $name taken? By another active person, or by the owner's username
 * (owner 2026-11-11: «make sure … no room can be labeled twice the same name? same for usernames
 * of individual accounts or main room accesses»). For a person with a private room also when one
 * of the owner's rooms is already called "<name>'s room". Case-insensitive.
 */
function person_name_taken(array $all, string $name, string $self): bool
{
    $want = mb_strtolower($name);
    if (owner_user() !== '' && mb_strtolower(owner_user()) === $want) {
        return true;
    }
    if ($self !== '' && private_id_of($self) !== '') {
        foreach (rooms_load() as $r) {
            if (($r['kind'] ?? '') === 'owner' && mb_strtolower((string)($r['name'] ?? '')) === mb_strtolower($name . "'s room")) {
                return true;
            }
        }
    }
    // one namespace for rooms and people (owner, 2026-11-12: «each name for room, user, individual
    // account has to be unique»): no person may be called like a room
    if (room_name_clash(rooms_load(), $name, '') !== '') {
        return true;
    }
    foreach ($all as $id => $p) {
        if ((string)$id !== $self && empty($p['revoked']) && mb_strtolower((string)$p['name']) === $want) {
            return true;
        }
    }
    return false;
}

/** Inside people_update: rename, remembering the name the owner invited them as. */
function person_rename(array &$q, string $name): void
{
    if ($name !== '' && $name !== (string)$q['name']) {
        $q['invited_as'] = $q['invited_as'] ?? $q['name'];
        $q['name'] = $name;
    }
}

/**
 * With their link, the person chooses their own password (and may change the
 * name the owner gave them): the hash is kept, the link is used up, and this
 * device is logged in. Returns ['id', 'name', 'login'], or ['error' => 'used'|'taken'].
 */
function person_choose_password(string $key, string $pw, string $name = ''): array
{
    $p = person_by_key($key);
    if ($p === null || $p['used']) {
        return ['error' => 'used'];
    }
    $pwHash = person_pw_hash($pw);   // slow on purpose, so outside the lock
    $kh = person_key_hash($key);
    return people_update(function (array $all) use ($p, $kh, $pwHash, $name) {
        $id = $p['id'];
        $q = $all[$id] ?? null;
        if ($q === null || !empty($q['revoked']) || !hash_equals((string)($q['key_hash'] ?? ''), $kh)) {
            return [$all, ['error' => 'used']];   // used or revoked in the meantime
        }
        if ($name !== '' && person_name_taken($all, $name, $id)) {
            return [$all, ['error' => 'taken']];
        }
        person_rename($q, $name);
        $q['pw_hash'] = $pwHash;
        $q['pw_set'] = time();
        $q['key_used'] = $kh;
        $q['key_hash'] = '';
        $token = person_login_add($q, $id);
        $all[$id] = $q;
        return [$all, ['id' => $id, 'name' => (string)$q['name'], 'login' => $token]];
    });
}

/** Log in with name + own password, on any device: ['id', 'name', 'login'], or null. */
function person_password_login(string $name, string $pw): ?array
{
    $want = mb_strtolower(clean_name($name));
    $hit = null;
    foreach (people_load() as $id => $p) {
        if ($want !== '' && empty($p['revoked']) && (string)($p['pw_hash'] ?? '') !== ''
            && mb_strtolower((string)$p['name']) === $want) {
            $hit = ['id' => (string)$id] + $p;
        }
    }
    $ok = person_pw_verify($pw, $hit !== null ? (string)$hit['pw_hash'] : PW_DUMMY_HASH);
    if (!$ok || $hit === null) {
        return null;
    }
    return people_update(function (array $all) use ($hit) {
        $id = $hit['id'];
        $q = $all[$id] ?? null;
        if ($q === null || !empty($q['revoked']) || !hash_equals((string)($q['pw_hash'] ?? ''), (string)$hit['pw_hash'])) {
            return [$all, null];   // revoked or given a new link in the meantime
        }
        $token = person_login_add($q, $id);
        $all[$id] = $q;
        return [$all, ['id' => $id, 'name' => (string)$q['name'], 'login' => $token]];
    });
}

/** The active person a device login belongs to: ['id', 'login_hash'] + their record, or null. */
function person_by_login(string $token): ?array
{
    if (!preg_match('/^(p[0-9a-f]{8})\.[A-Za-z0-9_-]{32}$/', $token, $m)) {
        return null;
    }
    $p = people_load()[$m[1]] ?? null;
    $h = login_hash($token);
    if (!is_array($p) || !empty($p['revoked']) || !isset($p['logins'][$h])) {
        return null;
    }
    return ['id' => $m[1], 'login_hash' => $h] + $p;
}

/**
 * Logged in, a person changes their own name and/or password; their current
 * password confirms it. A new password logs out their other devices (this one
 * stays). Returns ['id', 'name', 'changed' => [...]] or ['error' => 'login'|'password'|'taken'|'weak'].
 */
function person_update_self(string $token, string $current, string $name, string $newPw): array
{
    $p = person_by_login($token);
    if ($p === null) {
        return ['error' => 'login'];
    }
    if ($current === '' || !person_pw_verify($current, (string)($p['pw_hash'] ?? ''))) {
        return ['error' => 'password'];
    }
    if ($newPw !== '' && !pw_acceptable($newPw)) {
        return ['error' => 'weak'];
    }
    $pwHash = $newPw !== '' ? person_pw_hash($newPw) : '';
    return people_update(function (array $all) use ($p, $name, $pwHash) {
        $id = $p['id'];
        $q = $all[$id] ?? null;
        if ($q === null || !empty($q['revoked']) || !isset($q['logins'][$p['login_hash']])) {
            return [$all, ['error' => 'login']];
        }
        $changed = [];
        if ($name !== '' && $name !== (string)$q['name']) {
            if (person_name_taken($all, $name, $id)) {
                return [$all, ['error' => 'taken']];
            }
            person_rename($q, $name);
            $changed[] = 'name';
        }
        if ($pwHash !== '') {
            $q['pw_hash'] = $pwHash;
            $q['pw_set'] = time();
            $q['logins'] = array_intersect_key((array)$q['logins'], [$p['login_hash'] => true]);
            $changed[] = 'password';
        }
        $all[$id] = $q;
        return [$all, ['id' => $id, 'name' => (string)$q['name'], 'changed' => $changed]];
    });
}

/** "Log out" on one device: its login stops working. Returns the person's id, or null. */
function person_logout(string $token): ?string
{
    $p = person_by_login($token);
    if ($p === null) {
        return null;
    }
    people_update(function (array $all) use ($p) {
        unset($all[$p['id']]['logins'][$p['login_hash']]);
        return [$all, null];
    });
    return $p['id'];
}

/** Revoke by id or (unique, case-insensitive) name: link, password and every login stop working. Returns the id, or null. */
function person_revoke(string $which): ?string
{
    $id = people_update(function (array $all) use ($which) {
        $id = person_pick($all, $which);
        if ($id === null) {
            return [$all, null];
        }
        $all[$id] = ['revoked' => true, 'revoked_at' => time(), 'key_hash' => '', 'key_used' => '', 'pw_hash' => '', 'logins' => []] + $all[$id];
        return [$all, $id];
    });
    if ($id !== null && ($rid = private_id_of($id)) !== '') {   // their private room goes with them
        room_forget($rid);
        room_empty(voice_cfg(), $rid);
    }
    if ($id !== null) {   // their contacts, requests and calls go too (CALLS.md)
        contacts_forget($id);
    }
    if ($id !== null && is_file(SUBS_FILE)) {   // a revoked person stops getting notifications too
        json_update(SUBS_FILE, function (array $st) use ($id) {
            foreach ($st['subs'] ?? [] as $sid => $s) {
                if (($s['person'] ?? '') === $id) {
                    unset($st['subs'][$sid]);
                }
            }
            return [$st, null];
        });
    }
    return $id;
}

/** On every join: when the person was last in, and when this device login was last used. */
function person_seen(string $id, string $loginHash = ''): void
{
    people_update(function (array $all) use ($id, $loginHash) {
        if (isset($all[$id])) {
            $all[$id]['last_seen'] = time();
            if ($loginHash !== '' && isset($all[$id]['logins'][$loginHash])) {
                $all[$id]['logins'][$loginHash]['last'] = time();
            }
        }
        return [$all, null];
    });
}

function personal_link(array $cfg, string $key): string
{
    return rtrim($cfg['origin'], '/') . '/#k=' . $key;
}

/** Read-modify-write a JSON file under one lock: $fn(array) returns [new array, result]. */
function json_update(string $file, callable $fn)
{
    $old = umask(077);
    $fh = fopen($file, 'c+');
    umask($old);
    if ($fh === false) {
        throw new RuntimeException(basename($file) . ' not writable');
    }
    flock($fh, LOCK_EX);
    $all = json_decode((string)stream_get_contents($fh), true);
    [$all, $result] = $fn(is_array($all) ? $all : []);
    ftruncate($fh, 0);
    rewind($fh);
    fwrite($fh, json_encode($all, JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES));
    fflush($fh);
    flock($fh, LOCK_UN);
    fclose($fh);
    return $result;
}

// ------------------------------------------------------------- rooms (since 2026-11-11)
// Owner, 2026-11-11: «can you enable different chat rooms? can you enable the owner (me) to
// create, close and set passwords for specific rooms. every user, also can have one private
// voice room with a own password i can not access unless i have the pw».
//
// rooms.json {"rooms": {id: room}}. The main room ('main', LiveKit room = config 'room') is not
// in it: it always exists, with the room password (password.hash) as before.
//   owner rooms   'r' + 10 hex, LiveKit room "room-<id>": kind owner, name, pw_hash ('' = no
//                 password: open, anyone who opens the page can join it under any name; owner
//                 2026-11-11 «if i put no pw it should not ask for one»), created, pw_set,
//                 closed, closed_at, aliases (its earlier link names). Closing removes everyone
//                 in it and hides it; it can be opened again or deleted. Its link carries its
//                 name: https://voice.entrosana.com/#<name> (room_link).
//   private rooms 'x' + 10 hex, LiveKit room "private-<id>": kind private, owner (person id),
//                 salt, iter, verifier, created, pw_set; or open = true (no password, owner
//                 2026-11-11 «individual rooms should also be able to be without pw»: then anyone
//                 with the link can join and it is NOT end-to-end encrypted). One per individual
//                 login; its owner sets or removes the password, or deletes the room. Revoking
//                 them deletes it.
//
// A private room is end-to-end encrypted, and its password never reaches this server. The page
// (and the Android app) derive master = PBKDF2-HMAC-SHA256(password, "voice-room-private|<salt>",
// iter, 32 bytes), then auth = HMAC-SHA256(master, "auth") and key = HMAC-SHA256(master, "e2ee"),
// both base64url. auth goes to join.php, which keeps only sha256 of it (verifier) and admits
// whoever proves it. key stays on the device: LiveKit's frame encryption key. So neither this
// server nor LiveKit, nor the owner, can hear a private room without its password. What the
// server does see: that the room exists, whose it is, how many are in it, and the IP addresses
// that join it (join.php logs no names for private rooms; LiveKit itself knows the names).
const ROOMS_FILE = VOICE_DATA . '/rooms.json';
const ROOM_MAIN_NAME = 'Main room';
const PRIVATE_ITER = 310000;   // PBKDF2 rounds for a new private-room password (join.php "rooms" / "private get" tell the page)
const PRIVATE_ITER_MIN = 100000;
const PRIVATE_ITER_MAX = 2000000;

function rooms_load(): array
{
    $st = json_decode((string)@file_get_contents(ROOMS_FILE), true);
    return is_array($st) && is_array($st['rooms'] ?? null) ? $st['rooms'] : [];
}

/** Read-modify-write rooms.json under one lock: $fn(rooms) returns [new rooms, result]. */
function rooms_update(callable $fn)
{
    return json_update(ROOMS_FILE, function (array $st) use ($fn) {
        [$rooms, $result] = $fn(is_array($st['rooms'] ?? null) ? $st['rooms'] : []);
        $st['rooms'] = (object)$rooms;   // {} when empty, never []
        return [$st, $result];
    });
}

function room_id_valid(string $id): bool
{
    return $id === 'main' || preg_match('/^[rx][0-9a-f]{10}$/', $id) === 1;
}

/** The LiveKit room name of one of our rooms. */
function room_lk(array $cfg, string $id): string
{
    if ($id === 'main') {
        return (string)$cfg['room'];
    }
    return ($id[0] === 'x' ? 'private-' : 'room-') . $id;
}

/** Our room id for a LiveKit room name, or null for a room that is not ours. */
function room_of_lk(array $cfg, string $lk): ?string
{
    if ($lk === (string)$cfg['room']) {
        return 'main';
    }
    if (preg_match('/^(?:room-(r[0-9a-f]{10})|private-(x[0-9a-f]{10}))$/', $lk, $m)) {
        return $m[1] !== '' ? $m[1] : $m[2];
    }
    return null;
}

/**
 * One room, or null if there is no such room (a private room also when its owner was revoked):
 * ['id', 'kind' (main|owner|private), 'name', 'own_pw', 'closed'] + its stored fields.
 * A private room is called "<its owner's name>'s room", so a rename carries over.
 */
function room_get(string $id, ?array $rooms = null, ?array $people = null): ?array
{
    if ($id === 'main') {
        return ['id' => 'main', 'kind' => 'main', 'name' => ROOM_MAIN_NAME, 'own_pw' => true, 'closed' => false, 'listed' => true];
    }
    if (!room_id_valid($id)) {
        return null;
    }
    $r = ($rooms ?? rooms_load())[$id] ?? null;
    if (!is_array($r)) {
        return null;
    }
    if (($r['kind'] ?? '') === 'private') {
        $p = ($people ?? people_load())[(string)($r['owner'] ?? '')] ?? null;
        if (!is_array($p) || !empty($p['revoked'])) {
            return null;
        }
        $locked = empty($r['open']);   // with a password: end-to-end encrypted; without: open, not encrypted
        $label = trim((string)($r['label'] ?? ''));   // its owner's own name for it (2026-11-12), else "<name>'s room"
        // in the room list for everyone only when its owner chose so (owner, 2026-11-12: «it can be listed if
        // public it can be listed if private but must not be listed either way»); unlisted by default
        return ['id' => $id, 'kind' => 'private', 'name' => $label !== '' ? $label : (string)$p['name'] . "'s room",
            'own_pw' => $locked, 'e2ee' => $locked, 'closed' => false, 'listed' => !empty($r['listed'])] + $r;
    }
    if (($r['kind'] ?? '') !== 'owner') {
        return null;
    }
    // end-to-end encrypted (owner, 2026-11-12: «owner room need to have the capacity to open end to end
    // encrypted rooms»): salt, iter, verifier like a private room, no pw_hash; the owner needs the password too
    $enc = !empty($r['e2ee']);
    return ['id' => $id, 'kind' => 'owner', 'name' => (string)($r['name'] ?? 'Room'),
        'own_pw' => $enc || (string)($r['pw_hash'] ?? '') !== '', 'e2ee' => $enc, 'closed' => !empty($r['closed']),
        'listed' => !array_key_exists('listed', $r) || !empty($r['listed'])] + $r;   // the owner's rooms: listed unless he unticks it
}

/**
 * May this caller go into $room? $as: 'guest' (name + password), 'person' (individual login)
 * or 'owner'. $pw: the password typed (the room's own one; the main room's for the main room);
 * an owner room without a password is open to all. $auth: a private room's proof.
 * Returns '' for yes, else join.php's error: 'password' or 'auth' (both count as failures).
 */
function room_admit(array $room, string $as, string $pw, string $auth): string
{
    if ($room['kind'] === 'private') {
        if (!$room['own_pw']) {
            return '';   // an open private room: no password, no encryption
        }
        return private_auth_ok($room, $auth) ? '' : 'auth';   // everyone, the owner too
    }
    if ($room['kind'] === 'owner' && !empty($room['e2ee'])) {
        return private_auth_ok($room, $auth) ? '' : 'auth';   // encrypted: everyone, the owner too (the key comes from the password)
    }
    if ($as === 'owner') {
        return '';   // the owner's own rooms
    }
    if ($room['kind'] === 'owner') {
        if (!$room['own_pw']) {
            return '';   // no password: open to anyone (owner, 2026-11-11)
        }
        return ($pw !== '' && person_pw_verify($pw, (string)$room['pw_hash'])) ? '' : 'password';
    }
    if ($as === 'person') {
        return '';   // an individual login enters the main room without a password
    }
    return ($pw !== '' && password_ok($pw)) ? '' : 'password';
}

function private_verifier(string $auth): string
{
    return hash('sha256', 'voice-room-private|' . $auth);
}

function private_auth_ok(array $room, string $auth): bool
{
    return preg_match('/^[A-Za-z0-9_-]{43}$/', $auth) === 1
        && hash_equals((string)($room['verifier'] ?? ''), private_verifier($auth));
}

/** The id of the person's private room in rooms.json ('' if none), whatever state the person is in. */
function private_id_of(string $person, ?array $rooms = null): string
{
    foreach ($rooms ?? rooms_load() as $id => $r) {
        if (($r['kind'] ?? '') === 'private' && ($r['owner'] ?? '') === $person) {
            return (string)$id;
        }
    }
    return '';
}

/**
 * Create the person's private room, or give it a new password: salt, iter and auth come from
 * their device (see ROOMS_FILE); all three '' = no password, an open room. Returns [room id,
 * true if it existed already]; then the caller empties it, since everyone in it has the old key.
 */
function private_set(string $person, string $salt, int $iter, string $auth, bool $listed = false): array
{
    return rooms_update(function (array $rooms) use ($person, $salt, $iter, $auth, $listed) {
        if ($auth === '') {   // open: no password, nothing to verify, no encryption
            $id = private_id_of($person, $rooms);
            $existed = $id !== '';
            if (!$existed) {
                do {
                    $id = 'x' . bin2hex(random_bytes(5));
                } while (isset($rooms[$id]));
                $rooms[$id] = ['kind' => 'private', 'owner' => $person, 'created' => time(), 'listed' => $listed];
            }
            $r = $rooms[$id];
            unset($r['salt'], $r['iter'], $r['verifier']);
            $rooms[$id] = ['open' => true, 'pw_set' => 0] + $r;
            return [$rooms, [$id, $existed]];
        }
        $id = private_id_of($person, $rooms);
        $existed = $id !== '';
        if (!$existed) {
            do {
                $id = 'x' . bin2hex(random_bytes(5));
            } while (isset($rooms[$id]));
            $rooms[$id] = ['kind' => 'private', 'owner' => $person, 'created' => time(), 'listed' => $listed];
        }
        $r = $rooms[$id];
        unset($r['open']);
        $rooms[$id] = ['salt' => $salt, 'iter' => $iter, 'verifier' => private_verifier($auth), 'pw_set' => time()] + $r;
        return [$rooms, [$id, $existed]];
    });
}

/** Take a room out of rooms.json (an owner room or a private room). Returns what it was, or null. */
function room_forget(string $id): ?array
{
    return rooms_update(function (array $rooms) use ($id) {
        $r = $rooms[$id] ?? null;
        unset($rooms[$id]);
        return [$rooms, is_array($r) ? $r : null];
    });
}

/** Disconnect everyone in one of our rooms on the active media server (LiveKit DeleteRoom). Returns the HTTP status. */
function room_empty(array $cfg, string $id): int
{
    [$st] = twirp($cfg, 'DeleteRoom', ['room' => room_lk($cfg, $id)]);
    return $st;
}

/**
 * A room name as it appears in its link (owner, 2026-11-11: «can you resemble the name of the room
 * in the link?»): lower case, umlauts and accents spelled out, apostrophes dropped, everything else
 * that is not a letter or digit becomes "-". "Board Games" -> board-games, "Anna's room" -> annas-room,
 * "Grüezi" -> grueezi. '' when nothing is left (a name of only emoji, say): then the link uses the id.
 */
function room_slug(string $name): string
{
    $s = mb_strtolower($name);
    $s = strtr($s, ['ä' => 'ae', 'ö' => 'oe', 'ü' => 'ue', 'ß' => 'ss', 'à' => 'a', 'á' => 'a', 'â' => 'a', 'ã' => 'a',
        'å' => 'a', 'æ' => 'ae', 'ç' => 'c', 'è' => 'e', 'é' => 'e', 'ê' => 'e', 'ë' => 'e', 'ì' => 'i', 'í' => 'i',
        'î' => 'i', 'ï' => 'i', 'ñ' => 'n', 'ò' => 'o', 'ó' => 'o', 'ô' => 'o', 'õ' => 'o', 'ø' => 'o', 'œ' => 'oe',
        'ù' => 'u', 'ú' => 'u', 'û' => 'u', 'ý' => 'y', 'ÿ' => 'y', "'" => '', '’' => '', '`' => '']);
    $s = trim((string)preg_replace('/[^a-z0-9]+/', '-', $s), '-');
    return trim(substr($s, 0, 40), '-');
}

/** Could this link name be read as something else (the main room, an id, a private room's link)? */
function room_slug_reserved(string $slug): bool
{
    return $slug === '' || $slug === 'main' || $slug === 'main-room' || room_id_valid($slug)
        || preg_match('/(?:^|-)[rx][0-9a-f]{10}$/', $slug) === 1;
}

/**
 * The link to a room: an owner room by its name (https://voice.entrosana.com/#games), a private
 * room by its name plus its random id (…/#annas-room-x0123456789: the id keeps it unguessable),
 * the main room as the plain address. Falls back to #r=<id> when the name gives no usable link name.
 */
function room_link(array $cfg, array $room): string
{
    $home = rtrim((string)$cfg['origin'], '/') . '/';
    if ($room['id'] === 'main') {
        return $home;
    }
    $slug = room_slug((string)$room['name']);
    if ($room['kind'] === 'private' || empty($room['listed'])) {   // a private or unlisted room: name + its random id
        return $home . '#' . ($slug !== '' ? $slug . '-' : '') . $room['id'];
    }
    return $home . '#' . (room_slug_reserved($slug) ? 'r=' . $room['id'] : $slug);
}

/**
 * Which room a link means (what follows the #): an id ("r=…" already stripped), a private room's
 * name-id, or an owner room's link name, now or before a rename (aliases). null if none.
 */
function room_from_link(string $token, ?array $rooms = null): ?string
{
    $t = strtolower(trim($token));
    if (strncmp($t, 'r=', 2) === 0) {
        $t = substr($t, 2);   // the old link form, sent as it stands
    }
    if ($t === 'main' || $t === 'main-room') {
        return 'main';
    }
    if (room_id_valid($t)) {
        return $t;
    }
    if (preg_match('/(?:^|-)([rx][0-9a-f]{10})$/', $t, $m)) {
        return $m[1];   // a private or unlisted room's link: name + id, the id decides
    }
    if ($t === '' || !preg_match('/^[a-z0-9-]{1,64}$/', $t)) {
        return null;
    }
    $alias = null;
    foreach ($rooms ?? rooms_load() as $id => $r) {
        if (($r['kind'] ?? '') !== 'owner' || (array_key_exists('listed', $r) && empty($r['listed']))) {
            continue;   // an unlisted room is not found by its name, only by its link with the id
        }
        if (room_slug((string)($r['name'] ?? '')) === $t) {
            return (string)$id;   // a room's present name wins over an old one
        }
        if (in_array($t, (array)($r['aliases'] ?? []), true)) {
            $alias = (string)$id;
        }
    }
    return $alias;
}

/**
 * The name of the room $name would clash with ('' if none): the main room, or another owner room
 * with the same name or the same link name ("Board games" and "board-games" would share a link).
 */
function room_name_clash(array $rooms, string $name, string $self): string
{
    $want = mb_strtolower($name);
    $slug = room_slug($name);
    if ($want === mb_strtolower(ROOM_MAIN_NAME) || $slug === 'main' || $slug === 'main-room') {
        return ROOM_MAIN_NAME;
    }
    foreach ($rooms as $id => $r) {
        $n = (string)($r['name'] ?? '');
        if ((string)$id !== $self && ($r['kind'] ?? '') === 'owner'
            && (mb_strtolower($n) === $want || ($slug !== '' && room_slug($n) === $slug))) {
            return $n;
        }
    }
    foreach (array_keys($rooms) as $id) {   // a private room: its own name, or "<owner's name>'s room"
        $r = ((string)$id !== $self && ($rooms[$id]['kind'] ?? '') === 'private') ? room_get((string)$id, $rooms) : null;
        if ($r !== null && mb_strtolower($r['name']) === $want) {
            return $r['name'];
        }
    }
    foreach (people_load() as $p) {   // the name anyone's private room gets by default, also before it exists
        if (empty($p['revoked']) && mb_strtolower((string)$p['name'] . "'s room") === $want) {
            return (string)$p['name'] . "'s room";
        }
    }
    return '';
}

/**
 * The owner of a private room names it (owner, 2026-11-12: «label the chat with a custom name, which
 * is resembled in the link»); '' gives back the default "<name>'s room". The name must be free like
 * any room name. Its link becomes …/#<name>-<id>: the random id keeps it unguessable, old links keep
 * working (the id decides). Returns '' or an error message.
 */
function private_label(string $person, string $raw): string
{
    $label = clean_name($raw);
    if (trim($raw) !== '' && $label === '') {
        return 'The name must be 1 to 32 characters.';
    }
    return rooms_update(function (array $rooms) use ($person, $label) {
        $id = private_id_of($person, $rooms);
        if ($id === '') {
            return [$rooms, 'You have no private room yet.'];
        }
        if ($label !== '') {
            $who = people_name_clash($label);
            if ($who !== '') {
                return [$rooms, "$who is the name of a person. Rooms and people need different names."];
            }
            $mineDefault = mb_strtolower((string)(people_load()[$person]['name'] ?? '') . "'s room");
            $clash = mb_strtolower($label) === $mineDefault ? '' : room_name_clash($rooms, $label, $id);
            if ($clash !== '') {
                return [$rooms, "There is already a room called $clash."];
            }
            $rooms[$id]['label'] = $label;
        } else {
            unset($rooms[$id]['label']);
        }
        return [$rooms, ''];
    });
}

/** The owner's username or an active individual login's name (other than $self) equal to $name; '' if none. */
function people_name_clash(string $name, string $self = ''): string
{
    $want = mb_strtolower($name);
    if (owner_user() !== '' && mb_strtolower(owner_user()) === $want) {
        return owner_user();
    }
    foreach (people_load() as $id => $p) {
        if ((string)$id !== $self && empty($p['revoked']) && mb_strtolower((string)$p['name']) === $want) {
            return (string)$p['name'];
        }
    }
    return '';
}

/**
 * A guest's name (general login, open rooms, private rooms) may not be an individual login's name
 * or the owner's username ('name_login'), nor a room's name ('name_room'), nor the name of someone
 * else in any room right now ('name_used'; the same browser coming back, $device, is not someone
 * else). One namespace for everybody (owner, 2026-11-12). Returns '' if fine, else the error.
 */
function guest_name_problem(array $cfg, string $roomId, string $name, string $device): string
{
    if (people_name_clash($name) !== '') {
        return 'name_login';
    }
    if (room_name_clash(rooms_load(), $name, '') !== '') {
        return 'name_room';
    }
    $want = mb_strtolower($name);
    // every room that exists, whatever count ListRooms gives: its participant count lags a few seconds
    $lks = array_keys(rooms_now($cfg, true, false) ?? []);
    if (!in_array(room_lk($cfg, $roomId), $lks, true)) {
        $lks[] = room_lk($cfg, $roomId);
    }
    foreach ($lks as $lk) {
        foreach (room_people($cfg, (string)$lk) ?? [] as $p) {
            if (mb_strtolower((string)$p['name']) === $want && ($device === '' || $p['device'] !== $device)) {
                return 'name_used';
            }
        }
    }
    return '';
}

/** Is $name taken by the main room or another owner room (also: the same link name)? */
function room_name_taken(array $rooms, string $name, string $self): bool
{
    return room_name_clash($rooms, $name, $self) !== '';
}

/** A new owner room: name 1-32 characters and not taken, password optional ('' = none). Returns its id. */
/**
 * A new owner room: name 1-32 characters and not taken, password optional ('' = none). With $enc
 * (salt, iter, auth from the owner's browser) it is end-to-end encrypted instead: the password never
 * reached this server. Returns its id.
 */
function room_add(string $name, string $pw, array $enc = [], bool $listed = true): string
{
    $name = clean_name($name);
    if ($name === '') {
        throw new InvalidArgumentException('The room name must be 1 to 32 characters.');
    }
    $hash = $pw !== '' ? person_pw_hash($pw) : '';   // slow on purpose, so outside the lock
    $who = people_name_clash($name);
    if ($who !== '') {
        throw new InvalidArgumentException("$who is the name of a person. Rooms and people need different names.");
    }
    $clash = '';
    $id = rooms_update(function (array $rooms) use ($name, $hash, $enc, $listed, &$clash) {
        $clash = room_name_clash($rooms, $name, '');
        if ($clash !== '') {
            return [$rooms, ''];
        }
        do {
            $id = 'r' . bin2hex(random_bytes(5));
        } while (isset($rooms[$id]));
        $rooms[$id] = ['kind' => 'owner', 'name' => $name, 'pw_hash' => $hash, 'created' => time(),
            'pw_set' => $hash !== '' ? time() : 0, 'closed' => false, 'closed_at' => 0, 'listed' => $listed];
        if ($enc) {
            $rooms[$id] = ['pw_hash' => '', 'e2ee' => true, 'salt' => $enc['salt'], 'iter' => $enc['iter'],
                'verifier' => private_verifier($enc['auth']), 'pw_set' => time()] + $rooms[$id];
        }
        return [$rooms, $id];
    });
    if ($id === '') {
        throw new InvalidArgumentException(mb_strtolower($clash) === mb_strtolower($name)
            ? "There is already a room called $clash." : "That name is too close to $clash: both would get the same link.");
    }
    return $id;
}

/** Change an owner room under the lock: $fn(room) returns the new room, or a string = an error message. */
function room_change(string $id, callable $fn): string
{
    return rooms_update(function (array $rooms) use ($id, $fn) {
        if (($rooms[$id]['kind'] ?? '') !== 'owner') {
            return [$rooms, 'That room no longer exists.'];
        }
        $r = $fn($rooms[$id], $rooms);
        if (is_string($r)) {
            return [$rooms, $r];
        }
        $rooms[$id] = $r;
        return [$rooms, ''];
    });
}

/** New password for the main room (the general login), as `voice-room passwd` sets it; every character counts. */
function main_set_password(string $pw): void
{
    owner_write('password.hash', person_pw_hash($pw) . "\n");
}

/**
 * How many are in each LiveKit room on the active media server: [LiveKit room name => n], or
 * null when it could not be asked. Asked at most every 5 s however many pages ask, unless $fresh;
 * !$keep: not remembered (a join request's count, from before the joiner connects). A join clears it.
 */
function rooms_now(array $cfg, bool $fresh = false, bool $keep = true): ?array
{
    $f = VOICE_DATA . '/state/rooms-now.json';
    $c = json_decode((string)@file_get_contents($f), true);
    if (!$fresh && is_array($c) && ($c['backend'] ?? '') === $cfg['backend'] && time() - (int)($c['at'] ?? 0) < 5 && is_array($c['n'] ?? null)) {
        return $c['n'];
    }
    [$st, $body] = twirp($cfg, 'ListRooms', []);
    if ($st !== 200 || !is_array($body)) {
        return null;
    }
    $n = [];
    foreach ($body['rooms'] ?? [] as $r) {
        // ListRooms' own count lags a few seconds behind joins and leaves (seen 2026-11-12): count
        // each room's participants instead, and fall back to it only if that cannot be asked
        $lk = (string)($r['name'] ?? '');
        $ps = room_people($cfg, $lk);
        $n[$lk] = $ps !== null ? count($ps) : (int)($r['num_participants'] ?? 0);
    }
    if ($keep) {   // not from a join request: its count is taken before the joiner is connected
        @file_put_contents($f, json_encode(['at' => time(), 'backend' => $cfg['backend'], 'n' => (object)$n]), LOCK_EX);
    }
    return $n;
}

/**
 * The rooms one caller may choose from (join.php "rooms"): the main room, the open owner rooms,
 * and private rooms, these only for logged-in callers (a guest sees one only through its link,
 * $want). $as: guest|person|owner. Per room: id, name, kind, pw (this caller has to type a
 * password), own (the room has a password of its own; a room without one is open), e2ee (a
 * private room with a password: end-to-end encrypted),
 * mine (their own private room), people (how many are in it now; only for logged-in callers,
 * and for a private room only for its owner), link (to copy: every room's, a private room's only
 * for its owner, else null).
 */
function rooms_for(array $cfg, string $as, string $person, string $want = ''): array
{
    $rooms = rooms_load();
    $people = people_load();
    $now = $as !== 'guest' ? rooms_now($cfg) : null;
    $owner = [];
    $private = [];
    foreach (array_keys($rooms) as $id) {
        $r = room_get((string)$id, $rooms, $people);
        if ($r === null || $r['closed']) {
            continue;
        }
        // listed: everyone sees it; unlisted: only its owner, everybody else through its link ($want)
        $own = $r['kind'] === 'owner' ? $as === 'owner' : ($person !== '' && ($r['owner'] ?? '') === $person);
        if (!$r['listed'] && !$own && $r['id'] !== $want) {
            continue;
        }
        if ($r['kind'] === 'owner') {
            $owner[] = $r;
        } else {
            $private[] = $r;
        }
    }
    usort($owner, function ($a, $b) { return strcasecmp($a['name'], $b['name']); });
    usort($private, function ($a, $b) use ($person) {
        return [($b['owner'] ?? '') === $person, mb_strtolower($a['name'])] <=> [($a['owner'] ?? '') === $person, mb_strtolower($b['name'])];
    });
    $list = [];
    foreach (array_merge([room_get('main')], $owner, $private) as $r) {
        $mine = $r['kind'] === 'private' && $person !== '' && ($r['owner'] ?? '') === $person;
        $pw = !empty($r['e2ee']) || ($r['kind'] === 'private' && $r['own_pw']) || ($r['kind'] === 'main' && $as === 'guest')
            || ($r['kind'] === 'owner' && $r['own_pw'] && $as !== 'owner');
        $n = ($now !== null && ($r['kind'] !== 'private' || $mine)) ? (int)($now[room_lk($cfg, $r['id'])] ?? 0) : null;
        // its link, to copy (owner, 2026-11-12: «a copy link option for each group, visible for the owner
        // of the group if private and for everybody if public»): a private room's only for its owner
        $link = $r['kind'] === 'private' && !$mine ? null
            : ($r['id'] === 'main' ? rtrim((string)$cfg['origin'], '/') . '/#main-room' : room_link($cfg, $r));
        $list[] = ['id' => $r['id'], 'name' => $r['name'], 'kind' => $r['kind'], 'pw' => $pw, 'own' => (bool)$r['own_pw'],
            'e2ee' => !empty($r['e2ee']), 'mine' => $mine, 'people' => $n, 'link' => $link, 'listed' => (bool)$r['listed']];
    }
    return $list;
}

/**
 * Everyone in the main room and the owner's rooms on the active media server, each with 'room'
 * (our id). Private rooms are left out: nobody is listed who meets there. null if LiveKit could
 * not be asked.
 */
function people_everywhere(array $cfg): ?array
{
    $now = rooms_now($cfg, true);
    if ($now === null) {
        return null;
    }
    $out = [];
    $ids = ['main'];
    foreach (array_keys(rooms_load()) as $id) {
        if (((string)$id)[0] === 'r') {
            $ids[] = (string)$id;
        }
    }
    foreach ($ids as $id) {
        $lk = room_lk($cfg, $id);
        if (!array_key_exists($lk, $now)) {
            continue;   // no such LiveKit room right now (its count can lag, so a 0 is still asked)
        }
        foreach (room_people($cfg, $lk) ?? [] as $p) {
            $out[] = $p + ['room' => $id];
        }
    }
    return $out;
}

// ------------------------------------------------------------- notifications (Web Push)
// "Someone joined": every device that switched the toggle on gets a Web Push,
// encrypted end-to-end to that device (RFC 8291, aes128gcm) and signed with our
// VAPID key (RFC 8292), so the push services (Google, Apple, Mozilla, Microsoft)
// carry it without being able to read who joined. Skipped: the joiner's own
// devices and people already in the room; one announcement per person per 5 min.
// The trigger is the joining page itself (notify.php "joined"), checked against
// LiveKit's participant list, so it works the same on both media servers.

const SUBS_FILE = VOICE_DATA . '/subs.json';
const PUSH_HOST_RE = '/^(fcm\.googleapis\.com|updates\.push\.services\.mozilla\.com|web\.push\.apple\.com|[a-z0-9-]+\.notify\.windows\.com)$/';
const ANNOUNCE_GAP = 60;   // was 300; Gianson 2026-11-09: joins went unannounced while testing

require_once __DIR__ . '/fcm.php';   // the Android app's channel (FCM), push_any()

function notify_secret(): string
{
    $f = VOICE_DATA . '/notify.secret';
    $s = (string)@file_get_contents($f);
    if (strlen($s) < 32) {
        $s = random_bytes(32);
        $old = umask(077);
        file_put_contents($f, $s);
        umask($old);
    }
    return $s;
}

/** Proof that this browser joined: person, device, identity, time (+ room, if not the main room); HMAC-signed. Issued by join.php. */
function grant_make(string $person, string $device, string $identity, string $room = 'main'): string
{
    $d = ['p' => $person, 'd' => $device, 'i' => $identity, 't' => time()];
    if ($room !== 'main') {
        $d['r'] = $room;   // grants from before 2026-11-11 have none: the main room
    }
    $p = b64url(json_encode($d));
    return $p . '.' . b64url(hash_hmac('sha256', $p, notify_secret(), true));
}

function grant_read(string $g, int $maxAge): ?array
{
    if (substr_count($g, '.') !== 1) {
        return null;
    }
    [$p, $sig] = explode('.', $g);
    if (!hash_equals(b64url(hash_hmac('sha256', $p, notify_secret(), true)), $sig)) {
        return null;
    }
    $d = json_decode(b64url_decode($p), true);
    if (!is_array($d) || time() - (int)($d['t'] ?? 0) > $maxAge) {
        return null;
    }
    return ['p' => (string)($d['p'] ?? ''), 'd' => (string)($d['d'] ?? ''), 'i' => (string)($d['i'] ?? ''), 't' => (int)$d['t'],
        'r' => is_string($d['r'] ?? null) && $d['r'] !== '' ? $d['r'] : 'main'];
}

function b64url_decode(string $s): string
{
    return (string)base64_decode(strtr($s, '-_', '+/'));
}

function vapid_key()
{
    $k = openssl_pkey_get_private((string)@file_get_contents(VOICE_DATA . '/vapid.pem'));
    if ($k === false) {
        throw new RuntimeException('vapid.pem missing');
    }
    return $k;
}

/** Uncompressed P-256 point 0x04 || X || Y of an EC key. */
function ec_point($key): string
{
    $d = openssl_pkey_get_details($key)['ec'];
    return "\x04" . str_pad($d['x'], 32, "\0", STR_PAD_LEFT) . str_pad($d['y'], 32, "\0", STR_PAD_LEFT);
}

/** The VAPID public key the page subscribes with (base64url), or null when not set up. */
function vapid_public(): ?string
{
    try {
        return b64url(ec_point(vapid_key()));
    } catch (RuntimeException $e) {
        return null;
    }
}

/** DER ECDSA signature -> the raw 64-byte r||s that JWT ES256 wants. */
function der_to_raw(string $der): string
{
    $o = 2;
    if (ord($der[1]) & 0x80) {
        $o += ord($der[1]) & 0x7f;
    }
    $rl = ord($der[$o + 1]);
    $r = substr($der, $o + 2, $rl);
    $o += 2 + $rl;
    $sl = ord($der[$o + 1]);
    $s = substr($der, $o + 2, $sl);
    $fix = function (string $i): string { return str_pad(substr(ltrim($i, "\0"), -32), 32, "\0", STR_PAD_LEFT); };
    return $fix($r) . $fix($s);
}

function vapid_jwt(string $aud): string
{
    $h = b64url(json_encode(['typ' => 'JWT', 'alg' => 'ES256']));
    $p = b64url(json_encode(['aud' => $aud, 'exp' => time() + 43200, 'sub' => 'https://voice.entrosana.com']));
    if (!openssl_sign("$h.$p", $der, vapid_key(), OPENSSL_ALGO_SHA256)) {
        throw new RuntimeException('VAPID signing failed');
    }
    return "$h.$p." . b64url(der_to_raw($der));
}

/** RFC 8291 + RFC 8188 (aes128gcm): encrypt $plain for one subscription. */
function push_encrypt(string $plain, string $uaPublic, string $auth): string
{
    $local = openssl_pkey_new(['curve_name' => 'prime256v1', 'private_key_type' => OPENSSL_KEYTYPE_EC]);
    $asPublic = ec_point($local);
    $peer = openssl_pkey_get_public("-----BEGIN PUBLIC KEY-----\n"
        . chunk_split(base64_encode(hex2bin('3059301306072a8648ce3d020106082a8648ce3d030107034200') . $uaPublic), 64, "\n")
        . "-----END PUBLIC KEY-----\n");
    $secret = $peer === false ? false : openssl_pkey_derive($peer, $local);
    if ($secret === false || strlen($secret) !== 32) {
        throw new RuntimeException('ECDH with the subscription key failed');
    }
    $ikm = hash_hkdf('sha256', $secret, 32, "WebPush: info\0" . $uaPublic . $asPublic, $auth);
    $salt = random_bytes(16);
    $cek = hash_hkdf('sha256', $ikm, 16, "Content-Encoding: aes128gcm\0", $salt);
    $nonce = hash_hkdf('sha256', $ikm, 12, "Content-Encoding: nonce\0", $salt);
    $tag = '';
    $ct = openssl_encrypt($plain . "\x02", 'aes-128-gcm', $cek, OPENSSL_RAW_DATA, $nonce, $tag, '', 16);
    return $salt . pack('N', 4096) . chr(65) . $asPublic . $ct . $tag;
}

/** Send one encrypted push; returns the push service's HTTP status (201 = accepted). $ttl: how long the push service may hold it. */
function web_push(array $sub, array $msg, int $ttl = 3600): int
{
    $host = (string)parse_url((string)$sub['endpoint'], PHP_URL_HOST);
    $body = push_encrypt(json_encode($msg, JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES),
        b64url_decode((string)$sub['p256dh']), b64url_decode((string)$sub['auth']));
    $ch = curl_init((string)$sub['endpoint']);
    curl_setopt_array($ch, [
        CURLOPT_POST => true,
        CURLOPT_POSTFIELDS => $body,
        CURLOPT_RETURNTRANSFER => true,
        CURLOPT_CONNECTTIMEOUT => 4,
        CURLOPT_TIMEOUT => 8,
        CURLOPT_HTTPHEADER => [
            'Content-Type: application/octet-stream',
            'Content-Encoding: aes128gcm',
            'TTL: ' . max(0, $ttl),
            'Urgency: high',
            'Authorization: vapid t=' . vapid_jwt('https://' . $host) . ', k=' . vapid_public(),
        ],
    ]);
    curl_exec($ch);
    $status = (int)curl_getinfo($ch, CURLINFO_RESPONSE_CODE);
    unset($ch);
    return $status;
}

/** A joiner reported in (grant from join.php). Check LiveKit, then notify everyone who should know. */
// Each announced join, the moment it is announced. The Windows app has no push
// service (WebView2), so it asks join.php "feed" every 3 s for the joins after
// the last one it saw (owner, 2026-11-09: «trigger notification immediately»).
// Only the last 50 are kept.
const FEED_FILE = VOICE_DATA . '/state/feed.json';

function feed_add(array $joiner, array $g, string $roomName = ''): void
{
    json_update(FEED_FILE, function (array $f) use ($joiner, $g, $roomName) {
        $n = (int)($f['n'] ?? 0) + 1;
        $f['n'] = $n;
        $f['joins'] = (array)($f['joins'] ?? []);
        $j = ['n' => $n, 't' => time(), 'name' => $joiner['name'] !== '' ? $joiner['name'] : 'Someone', 'person' => $g['p']];
        if ($roomName !== '') {
            $j['room'] = $roomName;   // a room other than the main one (Windows 2.4.1 shows just the name)
        }
        $f['joins'][] = $j;
        $f['joins'] = array_slice($f['joins'], -50);
        return [$f, null];
    });
}

/**
 * Within ANNOUNCE_GAP, is this join the same person again (a reload, a reconnect)?
 * The same join, the same individual login, or the same device under the same
 * name, in the same room. A new name on the same device is someone new (owner,
 * 2026-11-09: «is it not sending the joined signal if its same browser … i
 * changed username»); so is a move to another room.
 */
function announced_recently(array $announced, array $g, string $who): bool
{
    foreach ($announced as $a) {
        if (($a['r'] ?? 'main') !== $g['r']) {
            continue;
        }
        if ($a['i'] === $g['i'] || ($g['p'] !== '' && $a['p'] === $g['p'])
            || ($g['d'] !== '' && $a['d'] === $g['d'] && ($a['n'] ?? $who) === $who)) {
            return true;
        }
    }
    return false;
}

/**
 * A joiner reported in (grant from join.php). Check LiveKit, then notify whoever should know:
 * the main room and the owner's rooms: everyone with notifications on; someone's private
 * room: only that person's own devices (nobody else learns who meets there).
 * Never the joiner's own devices, never devices already in that room.
 */
function notify_joined(array $cfg, array $g): int
{
    $room = room_get($g['r']);
    if ($room === null) {
        join_log('NOTIFY skipped identity=' . $g['i'] . ': room ' . $g['r'] . ' is gone');
        return 0;
    }
    $private = $room['kind'] === 'private';
    $joiner = null;
    for ($try = 0; $try < 4 && $joiner === null; $try++) {
        if ($try > 0) {
            usleep(1000000);   // LiveKit can list a participant a moment after its connect() returned
        }
        $people = room_people($cfg, room_lk($cfg, $room['id']));
        foreach ($people ?? [] as $p) {
            if ($p['identity'] === $g['i']) {
                $joiner = $p;
            }
        }
    }
    if ($joiner === null) {
        join_log('NOTIFY skipped identity=' . $g['i'] . ': not in the room');
        return 0;   // not (or no longer) in the room: nothing to announce
    }
    $inP = array_values(array_filter(array_column($people, 'person')));
    $inD = array_values(array_filter(array_column($people, 'device')));
    $first = $joiner['name'] !== '' ? $joiner['name'] : 'Someone';
    $msg = [   // just "<name> Joined" (Gianson 2026-11-09), plus which room when it is not the main one
        'title' => $first . ' Joined' . ($room['id'] === 'main' ? '' : ' · ' . ($private ? 'your private room' : $room['name'])),
        'body' => '',
        'tag' => 'voice-room-join' . ($room['id'] === 'main' ? '' : '-' . $room['id']),
        'url' => $room['id'] === 'main' ? '/' : '/' . (string)strstr(room_link($cfg, $room), '#'),   // the room's link: opens with it chosen
    ];
    $who = mb_strtolower((string)$joiner['name']);
    $onlyFor = $private ? (string)$room['owner'] : '';
    $targets = json_update(SUBS_FILE, function (array $st) use ($g, $inP, $inD, $who, $onlyFor) {
        $st += ['subs' => [], 'announced' => []];
        $now = time();
        $st['announced'] = array_values(array_filter($st['announced'], function ($a) use ($now) { return $now - (int)$a['t'] < ANNOUNCE_GAP; }));
        if (announced_recently($st['announced'], $g, $who)) {
            return [$st, null];   // announced a moment ago (reload, reconnect)
        }
        $st['announced'][] = ['i' => $g['i'], 'p' => $g['p'], 'd' => $g['d'], 'n' => $who, 'r' => $g['r'], 't' => $now];
        $t = [];
        foreach ($st['subs'] as $sid => $s) {
            if ($onlyFor !== '' && $s['person'] !== $onlyFor) {
                continue;   // a private room: only its owner's devices
            }
            if (($s['joins'] ?? true) === false) {
                continue;   // this device keeps only calls (CALLS.md, 2026-11-24)
            }
            $own = ($s['person'] !== '' && $s['person'] === $g['p']) || ($s['device'] !== '' && $s['device'] === $g['d']);
            $there = ($s['person'] !== '' && in_array($s['person'], $inP, true)) || ($s['device'] !== '' && in_array($s['device'], $inD, true));
            // Also to those in that room (owner 2026-11-17: «Make notifications when someone enters the room i am
            // in»), only not to the joiner's own devices. Theirs is a quiet note: the room plays its plop already.
            if (!$own) {
                $t[$sid] = $s + ['in_room' => $there];
            }
        }
        return [$st, $t];
    });
    if ($targets === null) {
        join_log('NOTIFY skipped ' . ($private ? 'private room' : json_encode($joiner['name'])) . ': announced less than ' . ANNOUNCE_GAP . ' s ago');
        return 0;
    }
    if ($private) {
        $joiner['name'] = 'someone';   // what goes into the join log below: a private room's guests stay unnamed
    } else {
        feed_add($joiner, $g, $room['id'] === 'main' ? '' : $room['name']);   // the Windows app's join list (join.php "feed"), at the same moment as the pushes
    }
    $where = $room['id'] === 'main' ? '' : ' room=' . $room['id'];
    if (!$targets) {
        join_log('NOTIFY ' . json_encode($joiner['name']) . "$where: nobody else to tell");
        return 0;
    }
    $sent = 0;
    $gone = [];
    foreach ($targets as $sid => $s) {
        try {
            $st = push_any($s, !empty($s['in_room']) ? $msg + ['quiet' => true] : $msg);   // browser (Web Push) or Android app (FCM)
        } catch (Throwable $e) {
            error_log('voice push: ' . $e->getMessage());
            continue;
        }
        if ($st >= 200 && $st < 300) {
            $sent++;
        } elseif ($st === 404 || $st === 410) {
            $gone[] = $sid;   // the browser dropped this subscription
        }
    }
    if ($gone) {
        json_update(SUBS_FILE, function (array $st) use ($gone) {
            foreach ($gone as $sid) {
                unset($st['subs'][$sid]);
            }
            return [$st, null];
        });
    }
    if ($targets) {
        join_log('NOTIFY ' . json_encode($joiner['name']) . "$where sent=$sent of " . count($targets) . ($gone ? ' expired=' . count($gone) : ''));
    }
    return $sent;
}

/** A subscription's choices from a notify.php request (CALLS.md): only the fields it names; a missing one means on. */
function sub_flags(array $in): array
{
    $f = [];
    foreach (['joins', 'calls'] as $k) {
        if (array_key_exists($k, $in)) {
            $f[$k] = !empty($in[$k]);
        }
    }
    if (is_array($in['caps'] ?? null)) {   // what the app draws itself: "call" = its own ring screen (Android 2.18+)
        $f['caps'] = array_values(array_intersect(['call'], array_filter($in['caps'], 'is_string')));
    }
    return $f;
}

/** The first note a new subscription gets. */
function sub_hello(array $flags): array
{
    $joins = $flags['joins'] ?? true;
    return ['title' => 'Notifications are on', 'tag' => 'voice-room-hello', 'url' => '/',
        'body' => $joins ? "You'll get a message here when someone joins the Voice Room." : 'Calls to you will ring here.'];
}

// ------------------------------------------------------------- contacts and calls (2026-11-24)
// Owner, 2026-11-24: «Should be cost free. Should be adressable to individual users, adding a contactbook
// Feature with contacts who connected their Accounts. Then when i am in a room i can open adress book and
// select connected contacts to call into the room», and «Both accept». The contract with the apps: CALLS.md.
//
// contacts.json  {"pairs": {"<a>|<b>": {t}}, "requests": {rid: {from, to, name, t}}, "nudged": {"<from>><to>": t}}
//                a and b sorted. to = '' when no account has that name: kept and shown like a real request,
//                so nobody can find out which names exist. nudged: when that request last went to the devices.
// state/calls.json  {"calls": {id: {from, to, room, t, until, state, end}}, "sent": {caller: [times]}}
// state/ring.json   {"n", "events": [{n, t, to, type, ...}]}: wss-front.mjs writes each to that account's streams.
// Accounts: individual logins that have chosen their password ("p" + 8 hex) and the owner ("owner").

const CONTACTS_FILE = VOICE_DATA . '/contacts.json';
const CALLS_FILE = VOICE_DATA . '/state/calls.json';
const RING_FILE = VOICE_DATA . '/state/ring.json';
const CONTACTS_MAX = 200;           // contacts per account
const CONTACT_REQ_MAX = 20;         // open requests per account
const CONTACT_REQ_TTL = 30 * 86400; // an unanswered request goes after 30 days
const CALL_RING = 30;               // seconds a call rings
const CALL_HOLD = 120;              // an encrypted room's call, picked up: time to type the room's password
const CALL_KEEP = 600;              // an ended call stays this long (the caller's last look at it), then goes
const CALLS_PER_HOUR = 30;          // rings per caller
const CALL_TO_MAX = 11;             // callees per ring: a room holds 12

function account_id_valid(string $id): bool
{
    return $id === 'owner' || preg_match('/^p[0-9a-f]{8}$/', $id) === 1;
}

/** An account's name: the owner username, or the person's name; '' when it is no account (any more). */
function account_name(string $id, ?array $people = null): string
{
    if ($id === 'owner') {
        return owner_user() !== '' ? owner_user() : 'Owner';
    }
    $p = ($people ?? people_load())[$id] ?? null;
    return is_array($p) && empty($p['revoked']) && (string)($p['pw_hash'] ?? '') !== '' ? (string)$p['name'] : '';
}

/** The account with exactly this name (case does not matter), '' if none. */
function account_by_name(string $name, ?array $people = null): string
{
    $want = mb_strtolower(clean_name($name));
    if ($want === '') {
        return '';
    }
    if (owner_user() !== '' && mb_strtolower(owner_user()) === $want) {
        return 'owner';
    }
    foreach ($people ?? people_load() as $id => $p) {
        if (empty($p['revoked']) && (string)($p['pw_hash'] ?? '') !== '' && mb_strtolower((string)$p['name']) === $want) {
            return (string)$id;
        }
    }
    return '';
}

function contact_key(string $a, string $b): string
{
    return strcmp($a, $b) < 0 ? "$a|$b" : "$b|$a";
}

/** contacts.json with all three parts present (arrays), requests older than CONTACT_REQ_TTL left out. */
function contacts_clean(array $st): array
{
    $now = time();
    $st['pairs'] = is_array($st['pairs'] ?? null) ? $st['pairs'] : [];
    $st['requests'] = array_filter(is_array($st['requests'] ?? null) ? $st['requests'] : [], function ($r) use ($now) {
        return is_array($r) && $now - (int)($r['t'] ?? 0) < CONTACT_REQ_TTL;
    });
    $st['nudged'] = array_filter(is_array($st['nudged'] ?? null) ? $st['nudged'] : [], function ($t) use ($now) {
        return $now - (int)$t < 86400;
    });
    return $st;
}

function contacts_load(): array
{
    $st = json_decode((string)@file_get_contents(CONTACTS_FILE), true);
    return contacts_clean(is_array($st) ? $st : []);
}

/** Read-modify-write contacts.json under one lock: $fn(state) returns [new state, result]. */
function contacts_update(callable $fn)
{
    return json_update(CONTACTS_FILE, function (array $st) use ($fn) {
        [$st, $result] = $fn(contacts_clean($st));
        foreach (['pairs', 'requests', 'nudged'] as $k) {
            $st[$k] = (object)$st[$k];   // {} when empty, never []
        }
        return [$st, $result];
    });
}

/** The accounts $id is connected with: [id => since]. */
function contacts_of(string $id, array $st): array
{
    $out = [];
    foreach ($st['pairs'] as $k => $v) {
        $ab = explode('|', (string)$k, 2);
        if (count($ab) === 2 && ($ab[0] === $id || $ab[1] === $id)) {
            $out[$ab[0] === $id ? $ab[1] : $ab[0]] = (int)($v['t'] ?? 0);
        }
    }
    return $out;
}

/**
 * May $from ring $to? Connected contacts may; the owner may ring every account (owner 2026-11-24: «Owner sees
 * all also», on top of «Both accept»). $to must be an account.
 */
function contact_may_call(string $from, string $to, array $st): bool
{
    if (account_name($to) === '') {
        return false;
    }
    return $from === 'owner' || isset($st['pairs'][contact_key($from, $to)]);
}

/**
 * join.php contacts list: what $me's address book shows. pair: connected by both accepting (only those can be
 * removed); the owner's book also holds every other account, with pair false (owner 2026-11-24: «Owner sees
 * all also»).
 */
function contacts_view(string $me): array
{
    $st = contacts_load();
    $people = people_load();
    $byName = function ($a, $b) { return strcasecmp($a['name'], $b['name']); };
    $contacts = [];
    foreach (contacts_of($me, $st) as $id => $since) {
        $n = account_name((string)$id, $people);
        if ($n !== '') {
            $contacts[(string)$id] = ['id' => (string)$id, 'name' => $n, 'since' => $since, 'pair' => true];
        }
    }
    if ($me === 'owner') {
        foreach (array_keys($people) as $id) {
            $id = (string)$id;
            if (!isset($contacts[$id]) && ($n = account_name($id, $people)) !== '') {
                $contacts[$id] = ['id' => $id, 'name' => $n, 'since' => 0, 'pair' => false];
            }
        }
    }
    $contacts = array_values($contacts);
    $in = [];
    $out = [];
    foreach ($st['requests'] as $rid => $r) {
        if (($r['to'] ?? '') === $me && ($n = account_name((string)$r['from'], $people)) !== '') {
            $in[] = ['id' => (string)$r['from'], 'name' => $n, 't' => (int)$r['t']];
        }
        if (($r['from'] ?? '') === $me) {
            $out[] = ['rid' => (string)$rid, 'name' => (string)$r['name'], 't' => (int)$r['t']];   // the name as typed: nothing to learn from it
        }
    }
    usort($contacts, $byName);
    usort($in, $byName);
    usort($out, $byName);
    return ['contacts' => $contacts, 'incoming' => $in, 'outgoing' => $out];
}

/** Both have room for one more contact. */
function contacts_room_for(array $st, string $a, string $b): bool
{
    return count(contacts_of($a, $st)) < CONTACTS_MAX && count(contacts_of($b, $st)) < CONTACTS_MAX;
}

/**
 * $me asks the account called $name to connect: ['state' => 'sent'] (also when no account has that name),
 * ['state' => 'connected', 'id'] when they had asked $me already, or ['error' => 'name'|'self'|'already'|'full'].
 * 'to' (internal): whom to tell about a new request ('' for none).
 */
function contact_request(string $me, string $name): array
{
    $name = clean_name($name);
    if ($name === '') {
        return ['error' => 'name'];
    }
    $to = account_by_name($name);
    if ($to === $me) {
        return ['error' => 'self'];
    }
    return contacts_update(function (array $st) use ($me, $to, $name) {
        if ($to !== '' && isset($st['pairs'][contact_key($me, $to)])) {
            return [$st, ['error' => 'already']];
        }
        foreach ($st['requests'] as $rid => $r) {
            if ($to !== '' && $r['from'] === $to && $r['to'] === $me) {   // they asked first: both want it
                if (!contacts_room_for($st, $me, $to)) {
                    return [$st, ['error' => 'full']];
                }
                unset($st['requests'][$rid]);
                $st['pairs'][contact_key($me, $to)] = ['t' => time()];
                return [$st, ['state' => 'connected', 'id' => $to, 'to' => '']];
            }
        }
        $mine = 0;
        foreach ($st['requests'] as $r) {
            if ($r['from'] !== $me) {
                continue;
            }
            if (mb_strtolower((string)$r['name']) === mb_strtolower($name) || ($to !== '' && $r['to'] === $to)) {
                return [$st, ['state' => 'sent', 'to' => '']];   // asked already: nothing new
            }
            $mine++;
        }
        if ($mine >= CONTACT_REQ_MAX || count(contacts_of($me, $st)) >= CONTACTS_MAX) {
            return [$st, ['error' => 'full']];
        }
        $st['requests'][b64url(random_bytes(9))] = ['from' => $me, 'to' => $to, 'name' => $name, 't' => time()];
        $tell = '';
        if ($to !== '' && time() - (int)($st['nudged']["$me>$to"] ?? 0) >= 86400) {
            $st['nudged']["$me>$to"] = time();   // its devices hear of it at most once a day
            $tell = $to;
        }
        return [$st, ['state' => 'sent', 'to' => $tell]];
    });
}

/** $me accepts the request from $from: ['state' => 'connected'] or ['error' => 'request'|'full']. */
function contact_accept(string $me, string $from): array
{
    if (account_name($from) === '') {
        return ['error' => 'request'];
    }
    return contacts_update(function (array $st) use ($me, $from) {
        foreach ($st['requests'] as $rid => $r) {
            if ($r['from'] === $from && $r['to'] === $me) {
                if (!contacts_room_for($st, $me, $from)) {
                    return [$st, ['error' => 'full']];
                }
                unset($st['requests'][$rid]);
                $st['pairs'][contact_key($me, $from)] = ['t' => time()];
                return [$st, ['state' => 'connected']];
            }
        }
        return [$st, ['error' => 'request']];
    });
}

/** Removes requests and pairs: decline (from $other to $me), cancel ($me's own request $rid), remove (the pair). */
function contact_drop(string $me, string $op, string $other): void
{
    contacts_update(function (array $st) use ($me, $op, $other) {
        foreach ($st['requests'] as $rid => $r) {
            if (($op === 'decline' && $r['from'] === $other && $r['to'] === $me) || ($op === 'cancel' && (string)$rid === $other && $r['from'] === $me)) {
                unset($st['requests'][$rid]);
            }
        }
        if ($op === 'remove') {
            unset($st['pairs'][contact_key($me, $other)]);
        }
        return [$st, null];
    });
}

/** A revoked person: their pairs, requests and calls go. */
function contacts_forget(string $id): void
{
    if (is_file(CONTACTS_FILE)) {
        contacts_update(function (array $st) use ($id) {
            foreach (array_keys($st['pairs']) as $k) {
                if (in_array($id, explode('|', (string)$k), true)) {
                    unset($st['pairs'][$k]);
                }
            }
            foreach ($st['requests'] as $rid => $r) {
                if ($r['from'] === $id || $r['to'] === $id) {
                    unset($st['requests'][$rid]);
                }
            }
            foreach (array_keys($st['nudged']) as $k) {
                if (in_array($id, explode('>', (string)$k), true)) {
                    unset($st['nudged'][$k]);
                }
            }
            return [$st, null];
        });
    }
    if (is_file(CALLS_FILE)) {
        calls_update(function (array $st) use ($id) {
            foreach ($st['calls'] as $cid => $c) {
                if ($c['from'] === $id || $c['to'] === $id) {
                    unset($st['calls'][$cid]);
                }
            }
            unset($st['sent'][$id]);
            return [$st, null];
        });
    }
}

/**
 * The device login a join proof from join.php "listen" was made with: the first 16 hex of its hash ('' for any
 * other proof, and for the owner's). Such a proof, and a subscription made with it, end with that login.
 */
function grant_login(array $g): string
{
    return preg_match('/^listen\.([0-9a-f]{16})$/', $g['i'], $m) === 1 ? $m[1] : '';
}

/** Is that device login of $person still there (not logged out, not ended by a new password, link or revoke)? */
function login_alive(string $person, string $prefix, ?array $people = null): bool
{
    $p = ($people ?? people_load())[$person] ?? null;
    if (!is_array($p) || !empty($p['revoked'])) {
        return false;
    }
    foreach (array_keys((array)($p['logins'] ?? [])) as $h) {
        if (strpos((string)$h, $prefix) === 0) {
            return true;
        }
    }
    return false;
}

/**
 * The subscriptions of one account that want $flag ('calls' or 'joins'): [sid => sub]. One made with a login's
 * listen proof is left out once that login has ended (logged out there, or elsewhere by a new password).
 */
function account_subs(string $id, string $flag): array
{
    $st = json_decode((string)@file_get_contents(SUBS_FILE), true);
    $out = [];
    $people = null;
    foreach ((array)($st['subs'] ?? []) as $sid => $s) {
        if ($id !== '' && is_array($s) && ($s['person'] ?? '') === $id && ($s[$flag] ?? true) !== false) {
            if ((string)($s['login'] ?? '') !== '' && !login_alive($id, (string)$s['login'], $people = $people ?? people_load())) {
                continue;
            }
            $out[(string)$sid] = $s;
        }
    }
    return $out;
}

/** To each subscription the message $msgFor($sub) gives (null: none); drops those the services call gone. Returns how many went out. */
function push_subs(array $subs, callable $msgFor, int $ttl): int
{
    $sent = 0;
    $gone = [];
    foreach ($subs as $sid => $s) {
        $m = $msgFor($s);
        if ($m === null) {
            continue;
        }
        try {
            $st = push_any($s, $m, $ttl);
        } catch (Throwable $e) {
            error_log('voice push: ' . $e->getMessage());
            continue;
        }
        if ($st >= 200 && $st < 300) {
            $sent++;
        } elseif ($st === 404 || $st === 410) {
            $gone[] = $sid;
        }
    }
    if ($gone) {
        json_update(SUBS_FILE, function (array $st) use ($gone) {
            foreach ($gone as $sid) {
                unset($st['subs'][$sid]);
            }
            return [$st, null];
        });
    }
    return $sent;
}

/** One event for the Windows apps of account $to (wss-front.mjs sends it only to their streams). */
function ring_event(string $to, string $type, array $data): void
{
    json_update(RING_FILE, function (array $f) use ($to, $type, $data) {
        $n = (int)($f['n'] ?? 0) + 1;
        $f['n'] = $n;
        $f['events'] = array_slice(array_merge((array)($f['events'] ?? []), [['n' => $n, 't' => time(), 'to' => $to, 'type' => $type] + $data]), -50);
        return [$f, null];
    });
}

/** A new contact request reaches $to's devices: a note, and the event for the Windows apps. */
function contact_nudge(string $from, string $to): void
{
    $name = account_name($from);
    if ($name === '') {
        return;
    }
    $msg = ['type' => 'contact', 'title' => $name . ' wants to add you as a contact', 'body' => '', 'tag' => 'voice-room-contact', 'url' => '/#contacts',
        'data' => ['type' => 'contact', 'from' => $name]];
    push_subs(account_subs($to, 'calls'), function () use ($msg) { return $msg; }, 86400);
    ring_event($to, 'contact', ['from' => $name]);
}

function calls_clean(array $st): array
{
    $st['calls'] = is_array($st['calls'] ?? null) ? $st['calls'] : [];
    $st['sent'] = is_array($st['sent'] ?? null) ? $st['sent'] : [];
    return $st;
}

function calls_load(): array
{
    $st = json_decode((string)@file_get_contents(CALLS_FILE), true);
    return calls_clean(is_array($st) ? $st : []);
}

/** Read-modify-write state/calls.json under one lock: $fn(state) returns [new state, result]. */
function calls_update(callable $fn)
{
    return json_update(CALLS_FILE, function (array $st) use ($fn) {
        [$st, $result] = $fn(calls_clean($st));
        $st['calls'] = (object)$st['calls'];
        $st['sent'] = (object)$st['sent'];
        return [$st, $result];
    });
}

/**
 * Inside calls_update: rings past their time become missed, calls ended longer than CALL_KEEP ago go, ring
 * counts older than an hour go. Returns the calls that just became missed: [id => call].
 */
function calls_expire(array &$st): array
{
    $now = time();
    $missed = [];
    foreach ($st['calls'] as $id => $c) {
        if (in_array($c['state'], ['ringing', 'answering'], true) && $now > (int)$c['until']) {
            $st['calls'][$id]['state'] = 'missed';
            $st['calls'][$id]['end'] = $now;
            $missed[(string)$id] = $st['calls'][$id];
        } elseif ((int)($c['end'] ?? 0) > 0 && $now - (int)$c['end'] > CALL_KEEP) {
            unset($st['calls'][$id]);
        }
    }
    foreach ($st['sent'] as $who => $ts) {
        $ts = array_values(array_filter((array)$ts, function ($t) use ($now) { return $now - (int)$t < 3600; }));
        if ($ts) {
            $st['sent'][$who] = $ts;
        } else {
            unset($st['sent'][$who]);
        }
    }
    return $missed;
}

/** Times out rings (the cron every minute, and every call request), and tells the callees of the ones that just ended. */
function calls_sweep(): void
{
    $st = calls_load();
    $due = false;
    foreach ($st['calls'] as $c) {   // a look without the lock first: usually nothing is due
        $live = in_array($c['state'], ['ringing', 'answering'], true);
        if (($live && time() > (int)$c['until']) || (!$live && time() - (int)($c['end'] ?? 0) > CALL_KEEP)) {
            $due = true;
        }
    }
    foreach ($st['sent'] as $ts) {
        foreach ((array)$ts as $t) {
            $due = $due || time() - (int)$t >= 3600;
        }
    }
    if (!$due) {
        return;
    }
    $missed = calls_update(function (array $st) {
        $m = calls_expire($st);
        return [$st, $m];
    });
    foreach ($missed as $id => $c) {
        call_ended((string)$id, $c, 'missed');
    }
}

/** What a call's notes say about its room: [name, e2ee]. */
function call_room_info(string $roomId): array
{
    $r = room_get($roomId);
    return $r === null ? ['', false] : [(string)$r['name'], !empty($r['e2ee'])];
}

/** A call rings: on the callee's phones and browsers (push), and on their Windows apps (the stream). Returns [pushes sent, devices]. */
function call_ring_send(string $id, array $c, string $fromName): array
{
    [$room, $e2ee] = call_room_info((string)$c['room']);
    $fields = ['call' => $id, 'from' => $fromName, 'room' => $room, 'room_id' => (string)$c['room'], 'e2ee' => $e2ee, 'until' => (int)$c['until']];
    $title = $fromName . ' is calling you';
    $tag = 'voice-room-call-' . $id;
    $subs = account_subs((string)$c['to'], 'calls');
    $sent = push_subs($subs, function (array $s) use ($fields, $title, $tag, $room, $id) {
        if (!empty($s['fcm']) && in_array('call', (array)($s['caps'] ?? []), true)) {   // the app draws its own ring screen
            // FCM refuses the data key "from" (reserved: 400 "Invalid data payload key"): the name rides as "caller"
            $data = ['type' => 'call', 'caller' => $fields['from']] + $fields;
            unset($data['from']);
            return ['title' => $title, 'body' => $room, 'tag' => $tag, 'data_only' => true, 'data' => $data];
        }
        // a browser (sw.js), or an older app: a note like a join note, which opens the call
        return ['type' => 'call', 'title' => $title, 'body' => $room, 'tag' => $tag, 'url' => '/#call=' . $id] + $fields;
    }, CALL_RING);
    ring_event((string)$c['to'], 'call', $fields);
    return [$sent, count($subs)];
}

/**
 * A call is over ($why: answered, declined, missed, cancelled): its ring stops on the callee's devices, and a
 * missed or hung-up one leaves "Missed call from <name>". Browsers and older apps get nothing for answered or
 * declined (each push there shows a note); the page drops a stale ring by itself.
 */
function call_ended(string $id, array $c, string $why, string $logAs = ''): void
{
    $name = account_name((string)$c['from']);
    [$room] = call_room_info((string)$c['room']);
    $missed = $why === 'missed' || $why === 'cancelled';
    $title = 'Missed call from ' . ($name !== '' ? $name : 'someone');
    $tag = 'voice-room-call-' . $id;
    push_subs(account_subs((string)$c['to'], 'calls'), function (array $s) use ($id, $why, $missed, $title, $tag, $room) {
        if (!empty($s['fcm']) && in_array('call', (array)($s['caps'] ?? []), true)) {
            return ['title' => $missed ? $title : '', 'body' => $missed ? $room : '', 'tag' => $tag, 'data_only' => true,
                'data' => ['type' => 'call_end', 'call' => $id, 'why' => $why]];
        }
        return $missed ? ['type' => 'call_end', 'call' => $id, 'why' => $why, 'title' => $title, 'body' => $room, 'tag' => $tag, 'url' => '/', 'quiet' => true] : null;
    }, 3600);
    ring_event((string)$c['to'], 'call_end', ['call' => $id, 'why' => $why]);
    join_log('CALL ' . ($logAs !== '' ? $logAs : $why) . ' call=' . substr($id, 0, 8) . ' from=' . $c['from'] . ' to=' . $c['to'] . ' room=' . $c['room']);
}

/**
 * $from rings $to (account ids) into $room, where LiveKit lists $from right now ($people: who is in it).
 * Returns [http status, reply] for join.php (CALLS.md "call ring").
 */
function call_ring(string $from, array $room, array $people, array $to, string $ip): array
{
    $fromName = account_name($from);
    $here = array_values(array_filter(array_column($people, 'person')));
    $st = contacts_load();
    $out = [];
    $want = [];
    foreach (array_unique(array_filter($to, 'is_string')) as $id) {
        if ($id === $from || !account_id_valid($id)) {
            continue;
        }
        $name = account_name($id);
        if (!contact_may_call($from, $id, $st)) {
            $out[] = ['id' => null, 'to' => $id, 'name' => '', 'state' => 'not_contact'];
        } elseif (in_array($id, $here, true)) {
            $out[] = ['id' => null, 'to' => $id, 'name' => $name, 'state' => 'here'];
        } else {
            $want[$id] = $name;
        }
    }
    $now = time();
    $r = calls_update(function (array $st) use ($from, $room, $want, $now) {
        $missed = calls_expire($st);
        $calls = [];
        $new = [];
        $stopped = [];
        foreach ($want as $id => $name) {
            foreach ($st['calls'] as $cid => $c) {
                if ($c['from'] === $from && $c['to'] === $id && in_array($c['state'], ['ringing', 'answering'], true)) {
                    if ($c['room'] === $room['id']) {
                        $calls[$id] = (string)$cid;   // it rings already: the same call
                        continue 2;
                    }
                    $st['calls'][$cid]['state'] = 'cancelled';   // still ringing into the room the caller left
                    $st['calls'][$cid]['end'] = $now;
                    $stopped[(string)$cid] = $st['calls'][$cid];
                }
            }
            $new[] = $id;
        }
        $sent = (array)($st['sent'][$from] ?? []);
        if (count($sent) + count($new) > CALLS_PER_HOUR) {
            return [$st, ['error' => true, 'missed' => $missed, 'stopped' => $stopped]];
        }
        foreach ($new as $id) {
            $cid = b64url(random_bytes(12));
            $st['calls'][$cid] = ['from' => $from, 'to' => $id, 'room' => $room['id'], 't' => $now, 'until' => $now + CALL_RING, 'state' => 'ringing', 'end' => 0];
            $calls[$id] = $cid;
            $sent[] = $now;
        }
        $st['sent'][$from] = $sent;
        return [$st, ['calls' => $calls, 'new' => $new, 'missed' => $missed, 'stopped' => $stopped, 'st' => $st['calls']]];
    });
    foreach ($r['missed'] as $cid => $c) {
        call_ended((string)$cid, $c, 'missed');
    }
    foreach ($r['stopped'] as $cid => $c) {
        call_ended((string)$cid, $c, 'cancelled');
    }
    if (!empty($r['error'])) {
        join_log("CALL refused from=$from room={$room['id']} ip=$ip: more than " . CALLS_PER_HOUR . ' rings in an hour');
        return [429, ['error' => 'too_many_calls']];
    }
    foreach ($r['calls'] as $id => $cid) {
        $out[] = ['id' => $cid, 'to' => $id, 'name' => $want[$id], 'state' => 'ringing'];
        if (in_array($id, $r['new'], true)) {   // a new ring (one already ringing is just reported)
            [$sent, $n] = call_ring_send($cid, $r['st'][$cid], $fromName);
            join_log('CALL ring call=' . substr($cid, 0, 8) . " from=$from to=$id room={$room['id']} ip=$ip pushes=$sent/$n");
        }
    }
    return [200, ['until' => $now + CALL_RING, 'calls' => $out]];
}

/**
 * Moves call $cid to $state, if it belongs to $me on $side ('from' caller, 'to' callee) and is in one of $states
 * now. Returns [the call as it was (null: not moved), its state now]; times out other calls on the way.
 */
function call_move(string $cid, string $me, string $side, array $states, string $state, int $until = 0): array
{
    [$was, $now, $missed] = calls_update(function (array $st) use ($cid, $me, $side, $states, $state, $until) {
        $missed = calls_expire($st);
        $c = $st['calls'][$cid] ?? null;
        if (!is_array($c) || ($c[$side] ?? '') !== $me) {
            return [$st, [null, 'gone', $missed]];
        }
        if (!in_array($c['state'], $states, true)) {
            return [$st, [null, (string)$c['state'], $missed]];
        }
        $st['calls'][$cid]['state'] = $state;
        if ($until > 0) {
            $st['calls'][$cid]['until'] = $until;
        }
        if (in_array($state, ['answered', 'declined', 'cancelled'], true)) {
            $st['calls'][$cid]['end'] = time();
        }
        return [$st, [$c, $state, $missed]];
    });
    foreach ($missed as $id => $c) {
        call_ended((string)$id, $c, 'missed');
    }
    return [$was, $now];
}

/** The caller's view of their calls: [{id, state}] (the callee's id stays out: the caller knows it). */
function call_states(string $me, array $ids): array
{
    calls_sweep();
    $st = calls_load();
    $out = [];
    foreach (array_slice(array_filter($ids, 'is_string'), 0, 50) as $id) {
        $c = $st['calls'][$id] ?? null;
        $out[] = ['id' => $id, 'state' => is_array($c) && $c['from'] === $me ? (string)$c['state'] : 'gone'];
    }
    return $out;
}

/** The calls ringing for $me now: [{id, from, name, room_id, room, e2ee, until, state}]. */
function calls_incoming(string $me): array
{
    calls_sweep();
    $out = [];
    foreach (calls_load()['calls'] as $id => $c) {
        if ($c['to'] === $me && in_array($c['state'], ['ringing', 'answering'], true) && time() <= (int)$c['until']) {
            [$room, $e2ee] = call_room_info((string)$c['room']);
            $out[] = ['id' => (string)$id, 'from' => (string)$c['from'], 'name' => account_name((string)$c['from']), 'room_id' => (string)$c['room'],
                'room' => $room, 'e2ee' => $e2ee, 'until' => (int)$c['until'], 'state' => (string)$c['state']];
        }
    }
    return $out;
}

/** Server-side token for RoomService calls about one LiveKit room (roomCreate: DeleteRoom needs it). */
function admin_token(array $cfg, ?string $room = null): string
{
    $now = time();
    return jwt_hs256([
        'iss' => $cfg['api_key'],
        'sub' => 'owner-cli',
        'nbf' => $now - 5,
        'exp' => $now + 60,
        'video' => ['room' => $room ?? $cfg['room'], 'roomAdmin' => true, 'roomList' => true, 'roomCreate' => true],
    ], $cfg['api_secret']);
}

/** LiveKit RoomService call (Twirp JSON): loopback for the own SFU, HTTPS for the cloud. Returns [http_status, decoded body]. */
function twirp(array $cfg, string $method, array $body): array
{
    $url = $cfg['twirp'] . $method;
    $room = isset($body['room']) && is_string($body['room']) ? $body['room'] : null;   // the token is for the room asked about
    $headers = ['Content-Type: application/json', 'Authorization: Bearer ' . admin_token($cfg, $room)];
    if (function_exists('curl_init')) {
        $ch = curl_init($url);
        curl_setopt_array($ch, [
            CURLOPT_POST => true,
            CURLOPT_POSTFIELDS => $body === [] ? '{}' : json_encode($body),   // ListRooms: an object, never []
            CURLOPT_HTTPHEADER => $headers,
            CURLOPT_RETURNTRANSFER => true,
            CURLOPT_CONNECTTIMEOUT => 4,
            CURLOPT_TIMEOUT => 8,
        ]);
        $raw = curl_exec($ch);
        $status = (int)curl_getinfo($ch, CURLINFO_RESPONSE_CODE);
        unset($ch);   // curl_close() is a deprecated no-op since PHP 8.5
        return [$status, is_string($raw) ? json_decode($raw, true) : null];
    }
    $ctx = stream_context_create(['http' => [
        'method' => 'POST',
        'header' => implode("\r\n", $headers) . "\r\n",
        'content' => $body === [] ? '{}' : json_encode($body),
        'timeout' => 8,
        'ignore_errors' => true,
    ]]);
    $raw = @file_get_contents($url, false, $ctx);
    $status = 0;
    // $http_response_header is deprecated from PHP 8.5; its replacement exists from 8.4.
    $hdrs = function_exists('http_get_last_response_headers')
        ? (http_get_last_response_headers() ?? [])
        : ($http_response_header ?? []);
    foreach ($hdrs as $line) {
        if (preg_match('#^HTTP/\S+\s+(\d{3})#', $line, $m)) {
            $status = (int)$m[1];
        }
    }
    return [$status, $raw === false ? null : json_decode($raw, true)];
}

/**
 * Who is in the room on this backend: list of ['identity','name','joined_at','mic'],
 * [] when the room does not exist, null when the server could not be asked.
 */
function room_people(array $cfg, ?string $lkRoom = null): ?array
{
    [$st, $body] = twirp($cfg, 'ListParticipants', ['room' => $lkRoom ?? $cfg['room']]);
    if ($st === 404 || (is_array($body) && ($body['code'] ?? '') === 'not_found')) {
        return [];
    }
    if ($st !== 200 || !is_array($body)) {
        return null;
    }
    $out = [];
    foreach ($body['participants'] ?? [] as $p) {
        $mic = 'no mic';
        $micSid = '';
        foreach ($p['tracks'] ?? [] as $t) {
            if (($t['source'] ?? '') === 'MICROPHONE') {
                $mic = !empty($t['muted']) ? 'muted' : 'talking';
                $micSid = (string)($t['sid'] ?? '');
            }
        }
        $out[] = [
            'identity' => (string)($p['identity'] ?? ''),
            'name' => (string)($p['name'] ?? ''),
            'joined_at' => (int)($p['joined_at'] ?? 0),
            'mic' => $mic,
            'mic_sid' => $micSid,
            'person' => (string)($p['attributes']['person'] ?? ''),
            'device' => (string)($p['attributes']['device'] ?? ''),
        ];
    }
    return $out;
}

/**
 * Point new joins at another media server. Refuses while people are in the
 * room unless $force; with $force everyone is removed from the old server so
 * they rejoin on the new one (instead of two half-rooms). Returns [ok, message].
 */
function voice_switch(string $to, bool $force, string $who): array
{
    $from = voice_backend();
    $to = backend_id($to);
    if (!in_array($to, VOICE_BACKENDS, true)) {
        return [false, "unknown server '$to'"];
    }
    if ($to === $from) {
        return [true, 'already on ' . VOICE_BACKEND_LABEL[$to]];
    }
    $new = voice_cfg_for($to);
    if ($new === null) {
        return [false, VOICE_BACKEND_LABEL[$to] . ' has no credentials yet (run voice-room init on e14)'];
    }
    $old = voice_cfg_for($from) ?? voice_cfg();
    $people = room_people($old);
    if ($people === null && !$force) {
        return [false, VOICE_BACKEND_LABEL[$from] . " did not answer, so it is unclear who is in the room. Force to switch anyway."];
    }
    $people = $people ?? [];
    if ($people && !$force) {
        $n = count($people);
        return [false, "$n " . ($n === 1 ? 'person is' : 'people are') . ' in the room. Switch when it is empty, or force it (they get disconnected and rejoin).'];
    }
    voice_set_backend($to);
    $moved = 0;
    foreach ($people as $p) {
        [$st] = twirp($old, 'RemoveParticipant', ['room' => $old['room'], 'identity' => $p['identity']]);
        if ($st === 200) {
            $moved++;
        }
    }
    join_log('SWITCH ' . $from . ' -> ' . $to . ' by ' . $who . ' people=' . count($people) . " removed=$moved");
    return [true, 'Now on ' . VOICE_BACKEND_LABEL[$to] . ($moved ? ", $moved removed from " . VOICE_BACKEND_LABEL[$from] . ' to rejoin' : '')];
}

// ------------------------------------------------------------- passwords

function password_ok(string $pw): bool
{
    $hash = @file_get_contents(VOICE_DATA . '/password.hash');
    if ($hash === false || trim($hash) === '') {
        error_log('voice: password.hash missing - nobody can join');
        return false;
    }
    // set on the dashboard (every character counts, 2026-11-11), or plain bcrypt as `voice-room passwd` writes it
    return person_pw_verify($pw, trim($hash)) || (strlen($pw) <= 72 && password_verify($pw, trim($hash)));
}

function owner_password_ok(string $pw): bool
{
    $hash = trim((string)@file_get_contents(VOICE_DATA . '/owner.hash'));
    if ($hash === '' || $pw === '') {
        return false;
    }
    // set on the dashboard (every character counts), or plain bcrypt as the CLI writes it
    return person_pw_verify($pw, $hash) || (strlen($pw) <= 72 && password_verify($pw, $hash));
}

/** Owner username (owner, 2026-11-09, set on the dashboard); '' = the password alone signs in. */
function owner_user(): string
{
    return trim((string)@file_get_contents(VOICE_DATA . '/owner.user'));
}

/** Owner sign-in with the password, plus the username once one is set. */
function owner_login_ok(string $user, string $pw): bool
{
    $want = owner_user();
    $pwOk = owner_password_ok($pw);   // checked either way, so the time taken tells nothing
    return $pwOk && ($want === '' || mb_strtolower(clean_name($user)) === mb_strtolower($want));
}

/** Replace a file in VOICE_DATA in one step (never half-written), readable by this account only. */
function owner_write(string $file, string $content): void
{
    $tmp = VOICE_DATA . "/.$file." . bin2hex(random_bytes(4));
    $old = umask(077);
    file_put_contents($tmp, $content);
    umask($old);
    rename($tmp, VOICE_DATA . "/$file");
}

/** New owner password from the dashboard: owner sign-ins made before it stop working; the owner link stays valid. */
function owner_set_password(string $pw): void
{
    owner_write('owner.hash', person_pw_hash($pw) . "\n");
}

function owner_set_user(string $name): void
{
    owner_write('owner.user', $name . "\n");
}

function owner_secret(): string
{
    $s = (string)@file_get_contents(VOICE_DATA . '/owner.secret');
    if (strlen($s) < 32) {
        throw new RuntimeException('owner.secret missing (run voice-room ownerpw on e14)');
    }
    return $s;
}

/** Owner link (https://voice.entrosana.com/owner#k=...): only a hash of its key is stored. */
function owner_key_ok(string $key): bool
{
    $hash = trim((string)@file_get_contents(VOICE_DATA . '/owner.key.hash'));
    return $hash !== '' && preg_match('/^[A-Za-z0-9_-]{20,64}$/', $key) === 1
        && hash_equals($hash, hash('sha256', 'voice-room-owner|' . $key));
}

// Owner unmute (owner, 2026-11-09: «make unmute possible for owner after muted a
// person in room»): only people the owner muted, and only while that mute stands.
// Someone who unmuted or muted themselves since is in control again. LiveKit allows
// it only when enabled: LiveKit Cloud project setting "Admins can remotely unmute
// tracks", self-hosted livekit.yaml room.enable_remote_unmute.
const OWNER_MUTED_FILE = VOICE_DATA . '/state/owner-muted.json';

/**
 * Identities the owner muted whose mute still stands: in the room, the same
 * microphone, still muted. Everything else is dropped. $people = room_people().
 */
function owner_muted(array $people): array
{
    $mics = [];
    foreach ($people as $p) {
        if ($p['mic'] === 'muted' && $p['mic_sid'] !== '') {
            $mics[$p['identity']] = $p['mic_sid'];
        }
    }
    return json_update(OWNER_MUTED_FILE, function (array $st) use ($mics) {
        $keep = [];
        foreach ((array)($st['muted'] ?? []) as $id => $m) {
            if (isset($mics[$id]) && $mics[$id] === (string)($m['sid'] ?? '')) {
                $keep[$id] = $m;
            }
        }
        $st['muted'] = $keep;
        return [$st, array_map('strval', array_keys($keep))];
    });
}

// The owner of a private room moderates it (owner, 2026-11-12: «a individual account can mute and
// remove members from his chat»): mute, unmute only whom they muted while that mute stands, remove.
// The site owner still cannot act in private rooms. Their mutes: state/private-muted.json per room.
const PRIVATE_MUTED_FILE = VOICE_DATA . '/state/private-muted.json';

/** In one private room: the identities its owner muted whose mute still stands ($people = that room's room_people). */
function private_muted(string $roomId, array $people): array
{
    $mics = [];
    foreach ($people as $p) {
        if ($p['mic'] === 'muted' && $p['mic_sid'] !== '') {
            $mics[$p['identity']] = $p['mic_sid'];
        }
    }
    return json_update(PRIVATE_MUTED_FILE, function (array $st) use ($roomId, $mics) {
        $keep = [];
        foreach ((array)($st[$roomId] ?? []) as $id => $m) {
            if (isset($mics[$id]) && $mics[$id] === (string)($m['sid'] ?? '')) {
                $keep[$id] = $m;
            }
        }
        if ($keep) {
            $st[$roomId] = $keep;
        } else {
            unset($st[$roomId]);
        }
        return [$st, array_map('strval', array_keys($keep))];
    });
}

/** The owner of private room $room acts on someone in it: mute, unmute, kick. Returns [ok, message]. Logged without names. */
function private_act(array $cfg, string $action, string $identity, array $room): array
{
    $lk = room_lk($cfg, $room['id']);
    $people = room_people($cfg, $lk) ?? [];
    $p = null;
    foreach ($people as $x) {
        if ($x['identity'] === $identity) {
            $p = $x;
        }
    }
    if ($p === null) {
        return [false, 'That person is no longer in the room.'];
    }
    if ($p['person'] === 'owner') {   // owner, 2026-11-12: «the muting and removing is never applicable to the owner account»
        return [false, "The owner of Voice Room can't be muted or removed."];
    }
    $label = $p['name'] !== '' ? $p['name'] : 'them';
    if ($action === 'mute') {
        if ($p['mic_sid'] === '' || $p['mic'] === 'muted') {
            return [true, "$label is already muted."];
        }
        [$st] = twirp($cfg, 'MutePublishedTrack', ['room' => $lk, 'identity' => $identity, 'track_sid' => $p['mic_sid'], 'muted' => true]);
        join_log("PRIVATE mute room={$room['id']} status=$st");
        if ($st === 200) {
            json_update(PRIVATE_MUTED_FILE, function (array $s) use ($room, $identity, $p) {
                $s[$room['id']] = (array)($s[$room['id']] ?? []);
                $s[$room['id']][$identity] = ['sid' => $p['mic_sid'], 't' => time()];
                return [$s, null];
            });
        }
        return [$st === 200, $st === 200 ? "Muted $label. You can unmute them again, and they can unmute themselves." : "Could not mute $label ($st)."];
    }
    if ($action === 'unmute') {
        if ($p['mic_sid'] === '' || $p['mic'] !== 'muted') {
            return [true, "$label is not muted."];
        }
        if (!in_array($identity, private_muted($room['id'], $people), true)) {
            return [false, "$label muted themselves, so only they can unmute."];
        }
        [$st, $body] = twirp($cfg, 'MutePublishedTrack', ['room' => $lk, 'identity' => $identity, 'track_sid' => $p['mic_sid'], 'muted' => false]);
        join_log("PRIVATE unmute room={$room['id']} status=$st");
        if ($st === 200) {
            json_update(PRIVATE_MUTED_FILE, function (array $s) use ($room, $identity) {
                unset($s[$room['id']][$identity]);
                return [$s, null];
            });
            return [true, "Unmuted $label."];
        }
        $why = is_array($body) ? (string)($body['msg'] ?? '') : '';
        return [false, "LiveKit did not allow unmuting $label ($st" . ($why !== '' ? ": $why" : '') . ').'];
    }
    if ($action === 'kick') {
        [$st] = twirp($cfg, 'RemoveParticipant', ['room' => $lk, 'identity' => $identity]);
        join_log("PRIVATE remove room={$room['id']} status=$st");
        return [$st === 200, $st === 200 ? "Removed $label from your room." . ($room['own_pw']
            ? ' To keep them out, give your room a new password.' : ' To keep them out, give your room a password.')
            : "Could not remove $label ($st)."];
    }
    return [false, 'Unknown action.'];
}

/** Owner actions on someone in a room (not a private one): mute or unmute their microphone, or remove them. Returns [ok, message]. */
// Who the owner's mutes are checked against (owner.php, owner_act): everyone outside the private rooms, plus
// the people of each private room the owner account is in right now. The owner moderates there too (owner,
// 2026-11-17: «make sure owner has always rights to mute and kick») and sees who is there anyway.
function owner_people(array $cfg): ?array
{
    $out = people_everywhere($cfg);
    if ($out === null) {
        return null;
    }
    $now = rooms_now($cfg) ?? [];
    foreach (array_keys(rooms_load()) as $id) {
        $lk = room_lk($cfg, (string)$id);
        if (((string)$id)[0] !== 'x' || !array_key_exists($lk, $now)) {
            continue;
        }
        $here = room_people($cfg, $lk) ?? [];
        if (in_array('owner', array_column($here, 'person'), true)) {
            foreach ($here as $p) {
                $out[] = $p + ['room' => (string)$id];
            }
        }
    }
    return $out;
}

function owner_act(array $cfg, string $action, string $identity, string $roomId = 'main'): array
{
    $room = room_get($roomId);
    if ($room === null) {
        return [false, 'Not possible in that room.'];
    }
    $lk = room_lk($cfg, $roomId);
    $people = room_people($cfg, $lk) ?? [];
    if ($room['kind'] === 'private' && !in_array('owner', array_column($people, 'person'), true)) {
        // someone's private room: only while the owner account is in it (an encrypted one takes its password)
        return [false, 'Only while you are in that room.'];
    }
    $p = null;
    foreach ($people as $x) {
        if ($x['identity'] === $identity) {
            $p = $x;
        }
    }
    if ($p === null) {
        return [false, 'That person is no longer in the room.'];
    }
    if ($p['person'] === 'owner') {   // never the owner account, not even from another of its devices
        return [false, "That is you (the owner account): it can't be muted or removed."];
    }
    $label = $p['name'] !== '' ? $p['name'] : $identity;
    if ($action === 'mute') {
        if ($p['mic_sid'] === '' || $p['mic'] === 'muted') {
            return [true, "$label is already muted."];
        }
        [$st] = twirp($cfg, 'MutePublishedTrack', ['room' => $lk, 'identity' => $identity, 'track_sid' => $p['mic_sid'], 'muted' => true]);
        join_log("OWNER muted " . json_encode($label) . " status=$st");
        if ($st === 200) {   // remember it was the owner: only then may the owner unmute
            json_update(OWNER_MUTED_FILE, function (array $s) use ($identity, $p) {
                $s['muted'] = (array)($s['muted'] ?? []);
                $s['muted'][$identity] = ['sid' => $p['mic_sid'], 't' => time()];
                return [$s, null];
            });
        }
        return [$st === 200, $st === 200 ? "Muted $label. You can unmute them again, and they can unmute themselves." : "Could not mute $label ($st)."];
    }
    if ($action === 'unmute') {
        if ($p['mic_sid'] === '' || $p['mic'] !== 'muted') {
            return [true, "$label is not muted."];
        }
        if (!in_array($identity, owner_muted(owner_people($cfg) ?? $people), true)) {
            return [false, "$label muted themselves, so only they can unmute."];
        }
        [$st, $body] = twirp($cfg, 'MutePublishedTrack', ['room' => $lk, 'identity' => $identity, 'track_sid' => $p['mic_sid'], 'muted' => false]);
        $why = is_array($body) ? (string)($body['msg'] ?? '') : '';
        join_log("OWNER unmuted " . json_encode($label) . " status=$st" . ($why !== '' ? ' ' . json_encode($why) : ''));
        if ($st === 200) {
            json_update(OWNER_MUTED_FILE, function (array $s) use ($identity) {
                unset($s['muted'][$identity]);
                return [$s, null];
            });
            return [true, "Unmuted $label."];
        }
        return [false, "LiveKit did not allow unmuting $label ($st" . ($why !== '' ? ": $why" : '') . '). '
            . 'On LiveKit Cloud this needs "Admins can remotely unmute tracks" switched on in the project settings.'];
    }
    if ($action === 'kick') {
        [$st] = twirp($cfg, 'RemoveParticipant', ['room' => $lk, 'identity' => $identity]);
        join_log("OWNER removed " . json_encode($label) . ($roomId !== 'main' ? " room=$roomId" : '') . " status=$st");
        $hint = $p['person'] !== '' ? ' To keep them out, revoke them under People.'
            : ($room['kind'] === 'owner' && $room['own_pw'] ? ' To keep them out, change the password of ' . $room['name'] . '.' : ' To keep them out, change the room password.');
        return [$st === 200, $st === 200 ? "Removed $label from the room.$hint" : "Could not remove $label ($st)."];
    }
    return [false, 'Unknown action.'];
}

/**
 * Generation of owner sign-ins: it changes with the owner password and with
 * "Sign out on all devices" (owner.epoch), and every cookie of an older
 * generation stops working.
 */
function owner_gen(): string
{
    $base = (string)@file_get_contents(VOICE_DATA . '/owner.hash');
    $epoch = (string)@file_get_contents(VOICE_DATA . '/owner.epoch');
    return substr(hash('sha256', $epoch === '' ? $base : $base . '|' . $epoch), 0, 16);
}

/** Cookie value: expiry (0 = none, owner 2026-11-09: "no limit") + generation + HMAC. */
function owner_cookie_value(int $ttl = OWNER_TTL): string
{
    $payload = ($ttl > 0 ? time() + $ttl : 0) . '.' . owner_gen();
    return $payload . '.' . b64url(hash_hmac('sha256', $payload, owner_secret(), true));
}

function owner_cookie_ok(?string $v): bool
{
    if (!is_string($v) || substr_count($v, '.') !== 2) {
        return false;
    }
    [$exp, $gen, $sig] = explode('.', $v);
    if ($exp !== '0' && (int)$exp < time()) {
        return false;
    }
    try {
        $want = b64url(hash_hmac('sha256', "$exp.$gen", owner_secret(), true));
    } catch (RuntimeException $e) {
        return false;
    }
    return hash_equals($want, $sig) && hash_equals(owner_gen(), $gen);
}

/** Sign this browser in as owner: remembered = no time limit (renewed on every visit), else until the browser closes, 12 h at most. */
function owner_cookie_set(bool $remember): void
{
    setcookie(OWNER_COOKIE, owner_cookie_value($remember ? 0 : OWNER_TTL), [
        'expires' => $remember ? time() + OWNER_KEEP : 0,
        'path' => '/', 'secure' => true, 'httponly' => true, 'samesite' => 'Strict',
    ]);
}

/** On an owner visit: renew a remembered sign-in, and make the 30-day link sign-ins from before 2026-11-09 remembered ones. */
function owner_cookie_renew(?string $v): void
{
    if (!owner_cookie_ok($v)) {
        return;
    }
    $exp = (int)explode('.', (string)$v)[0];
    if ($exp === 0 || $exp - time() > OWNER_TTL) {
        owner_cookie_set(true);
    }
}

function owner_cookie_clear(): void
{
    setcookie(OWNER_COOKIE, '', ['expires' => time() - 3600, 'path' => '/', 'secure' => true, 'httponly' => true, 'samesite' => 'Strict']);
}

// ------------------------------------------------------------- owner password: one cap for all addresses
// SECURITY-HARDENING.md item 1 (owner, 2026-11-11: «Yes, build 1 and 2»). The per-address limit
// (rl_update) alone lets a pool of addresses keep guessing the owner password. So wrong owner
// passwords are also counted for the owner account, from every address together: after
// OWNER_PW_MAX_FAILS within 24 h, signing in as owner with the password pauses (owner page and room
// page), even with the right password. Devices already signed in stay signed in and the owner link
// keeps working; signing in with it reopens password sign-in, as do "Reopen password sign-in" on the
// owner page and `voice-room ownerunlock`. e14's voice-owner-watch tells the owner by Telegram.
const OWNER_FAILS_FILE = VOICE_DATA . '/state/owner-fails.json';
const OWNER_PW_MAX_FAILS = 20;
const OWNER_PW_WINDOW = 86400;

/** ['fails' => wrong owner passwords within 24 h, 'locked' => when password sign-in paused, 0 = open] */
function owner_pw_state(): array
{
    $st = json_decode((string)@file_get_contents(OWNER_FAILS_FILE), true);
    $cut = time() - OWNER_PW_WINDOW;
    $fails = array_filter((array)($st['fails'] ?? []), function ($t) use ($cut) { return (int)$t > $cut; });
    return ['fails' => count($fails), 'locked' => (int)($st['locked'] ?? 0)];
}

function owner_pw_locked(): bool
{
    return owner_pw_state()['locked'] > 0;
}

/** A wrong owner password from $ip: counted for the account; at the cap, password sign-in pauses. */
function owner_pw_failed(string $ip): void
{
    $nowLocked = json_update(OWNER_FAILS_FILE, function (array $st) {
        $cut = time() - OWNER_PW_WINDOW;
        $st['fails'] = array_values(array_filter((array)($st['fails'] ?? []), function ($t) use ($cut) { return (int)$t > $cut; }));
        $st['fails'][] = time();
        $st['locked'] = (int)($st['locked'] ?? 0);
        if ($st['locked'] === 0 && count($st['fails']) >= OWNER_PW_MAX_FAILS) {
            $st['locked'] = time();
            return [$st, true];
        }
        return [$st, false];
    });
    if ($nowLocked) {
        join_log('OWNER LOCKED password sign-in paused after ' . OWNER_PW_MAX_FAILS . " wrong owner passwords within 24 h, the last from ip=$ip");
    }
}

/** Reopen owner password sign-in (owner link, the owner page, the CLI). True if it was paused. */
function owner_pw_unlock(string $how, string $ip = ''): bool
{
    $was = json_update(OWNER_FAILS_FILE, function (array $st) {
        return [['fails' => [], 'locked' => 0], !empty($st['locked'])];
    });
    if ($was) {
        join_log("OWNER password sign-in reopened ($how)" . ($ip !== '' ? " ip=$ip" : ''));
    }
    return $was;
}

/** "Sign out on all devices": every owner sign-in so far stops working (the owner link and password stay). */
function owner_signout_all(): void
{
    $old = umask(077);
    file_put_contents(VOICE_DATA . '/owner.epoch', bin2hex(random_bytes(16)));
    umask($old);
}

// ------------------------------------------------------------- rate limit

/** Failure buckets per client (IPv6 by /64), kept in one JSON file under flock. */
function rl_key(string $ip): string
{
    $bin = @inet_pton($ip);
    if ($bin !== false && strlen($bin) === 16) {
        $bin = substr($bin, 0, 8);
    }
    return substr(hash('sha256', $bin === false ? $ip : $bin), 0, 24);
}

/**
 * $fn receives the list of failure timestamps for this client (already
 * trimmed to the window) and returns [new list, result]. All under one lock.
 */
function rl_update(array $cfg, string $ip, callable $fn)
{
    $dir = VOICE_DATA . '/state';
    if (!is_dir($dir)) {
        @mkdir($dir, 0700, true);
    }
    $fh = fopen("$dir/ratelimit.json", 'c+');
    if ($fh === false) {
        return $fn([])[1];
    }
    flock($fh, LOCK_EX);
    $all = json_decode((string)stream_get_contents($fh), true);
    $all = is_array($all) ? $all : [];
    $cut = time() - (int)$cfg['rl_window'];
    foreach ($all as $k => $ts) {
        $all[$k] = array_values(array_filter((array)$ts, function ($t) use ($cut) { return $t > $cut; }));
        if (!$all[$k]) {
            unset($all[$k]);
        }
    }
    $key = rl_key($ip);
    [$list, $result] = $fn($all[$key] ?? []);
    if ($list) {
        $all[$key] = $list;
    } else {
        unset($all[$key]);
    }
    ftruncate($fh, 0);
    rewind($fh);
    fwrite($fh, json_encode($all));
    fflush($fh);
    flock($fh, LOCK_UN);
    fclose($fh);
    return $result;
}

// ------------------------------------------------------------- usage (owner dashboard)
// LiveKit Cloud's usage API is only on paid plans, so usage is measured here:
// a cron job runs `admin.php sample` once a minute and adds who is in the room
// to this month's totals (participant-minutes = what the free plan counts),
// plus an estimate of the data sent to listeners and the own SFU's load.

const FREE_PLAN = ['minutes' => 5000, 'data_gb' => 50, 'concurrent' => 100];

function usage_file(?string $month = null): string
{
    return VOICE_DATA . '/state/usage-' . ($month ?? date('Y-m')) . '.json';
}

function usage_load(?string $month = null): array
{
    $u = json_decode((string)@file_get_contents(usage_file($month)), true);
    return is_array($u) ? $u : [];
}

/** One sample (called every minute by cron): every room on each media server (several rooms since 2026-11-11). */
function usage_sample(): void
{
    $counts = [];
    $present = [];
    foreach (array_keys(voice_backends()) as $b) {
        if ($b === 'infomaniak' && !sfu_pid()) {
            continue;
        }
        $c = voice_cfg_for($b);
        $now = $c ? rooms_now($c, true) : null;
        if ($now === null) {
            continue;
        }
        $n = 0;
        $bytes = 0;
        $here = [];
        foreach (array_keys($now) as $lk) {   // ListRooms' counts lag a few seconds: ask each room
            $ps = room_people($c, (string)$lk);
            if ($ps === null) {
                continue;
            }
            $n += count($ps);
            $open = count(array_filter($ps, function ($p) { return $p['mic'] === 'talking'; }));
            // listeners x open mics x bitrate (x2 with RED), halved for pauses (DTX): a rough upper estimate
            $bytes += (int)round(max(0, count($ps) - 1) * $open * 48000 * (!empty($c['red']) ? 2 : 1) / 8 * 60 * 0.5);
            $rid = room_of_lk($c, (string)$lk);
            if ($rid !== null && $rid[0] === 'x') {
                continue;   // a private room: its minutes count, nobody in it is named
            }
            foreach ($ps as $p) {
                $here[] = $p + ['room' => $rid ?? (string)$lk];
            }
        }
        if ($b === voice_backend()) {
            owner_muted($here);   // forget owner mutes that no longer stand (self-unmuted, left): see owner_act
        }
        $counts[$b] = [$n, $bytes];
        $present = array_merge($present, $here);
    }
    $sfu = sfu_reading();
    json_update(usage_file(), function (array $u) use ($counts, $sfu, $present) {
        $u['since'] = $u['since'] ?? time();   // first measurement this month
        // time spent: one minute per person per sample (each join is its own identity)
        foreach ($present as $p) {
            $w = $u['who'][$p['identity']] ?? ['name' => $p['name'], 'person' => $p['person'], 'minutes' => 0, 'first' => time()];
            $w['minutes']++;
            $w['last'] = time();
            $u['who'][$p['identity']] = $w;
        }
        foreach ($counts as $b => [$n, $bytes]) {
            $u[$b] = ($u[$b] ?? []) + ['minutes' => 0, 'peak' => 0, 'data_bytes' => 0];
            $u[$b]['minutes'] += $n;
            $u[$b]['peak'] = max($u[$b]['peak'], $n);
            $u[$b]['data_bytes'] += $bytes;
            $u[$b]['now'] = $n;
        }
        if ($sfu !== null) {
            $prev = $u['sfu'] ?? [];
            $cpu = null;
            if (($prev['pid'] ?? 0) === $sfu['pid'] && isset($prev['ticks'], $prev['at']) && $sfu['at'] > $prev['at']) {
                $cpu = round(($sfu['ticks'] - $prev['ticks']) / 100 / ($sfu['at'] - $prev['at']) * 100, 1);
            }
            $u['sfu'] = $sfu + ['cpu_now' => $cpu, 'cpu_peak' => max((float)($prev['cpu_peak'] ?? 0), (float)$cpu)];
        } else {
            $u['sfu'] = ['pid' => 0, 'at' => time(), 'cpu_peak' => (float)($u['sfu']['cpu_peak'] ?? 0)];
        }
        $u['updated'] = time();
        return [$u, null];
    });
}

function sfu_pid(): int
{
    $pid = (int)trim((string)@file_get_contents(dirname(VOICE_DATA) . '/run/livekit-voice.pid'));
    return ($pid > 0 && is_dir("/proc/$pid")) ? $pid : 0;
}

/** The own livekit-server process on the VPS: CPU ticks, memory, start time; null when it is not running. */
function sfu_reading(): ?array
{
    $pid = sfu_pid();
    if (!$pid) {
        return null;
    }
    $stat = (string)@file_get_contents("/proc/$pid/stat");
    $f = explode(' ', substr($stat, (int)strrpos($stat, ')') + 2));
    $rss = preg_match('/VmRSS:\s+(\d+)/', (string)@file_get_contents("/proc/$pid/status"), $m) ? (int)$m[1] : 0;
    return ['pid' => $pid, 'ticks' => (int)($f[11] ?? 0) + (int)($f[12] ?? 0), 'rss_mb' => round($rss / 1024, 1),
        'started' => (int)@filemtime(dirname(VOICE_DATA) . '/run/livekit-voice.pid'), 'at' => time()];
}

/**
 * People who came in with the room password lately, newest first:
 * name => [last (time), visits (joins), minutes (time spent, null = before it was measured)].
 * Joins come from the join log; minutes from the once-a-minute samples.
 */
function recent_guests(int $days = 30): array
{
    $cut = time() - $days * 86400;
    $out = [];
    foreach ([VOICE_DATA . '/state/joins.log.1', VOICE_DATA . '/state/joins.log'] as $f) {
        foreach (is_file($f) ? file($f, FILE_IGNORE_NEW_LINES) : [] as $line) {
            if (strpos($line, ' OK ') === false || strpos($line, ' person=') !== false
                || !preg_match('/^(\S+) OK ip=\S+ name=("(?:[^"\\\\]|\\\\.)*")/', $line, $m)) {
                continue;
            }
            $t = strtotime($m[1]);
            $name = json_decode($m[2]);
            if ($t >= $cut && is_string($name) && $name !== '') {
                $g = $out[$name] ?? ['last' => 0, 'visits' => 0, 'minutes' => null, 'first' => $t];
                $g['last'] = max($g['last'], $t);
                $g['first'] = min($g['first'], $t);
                $g['visits']++;
                $out[$name] = $g;
            }
        }
    }
    $spent = time_spent($days);
    $since = $spent['since'];
    foreach ($out as $name => $g) {
        $mins = $spent['guests'][$name] ?? 0;
        // measured if any of it happened after measuring began; otherwise unknown
        $out[$name]['minutes'] = ($mins > 0 || ($since && $g['last'] >= $since)) ? $mins : null;
    }
    uasort($out, function ($a, $b) { return $b['last'] <=> $a['last']; });
    return $out;
}

/**
 * Minutes spent in the room over the last $days, from this and last month's
 * samples: ['guests' => name => minutes, 'people' => person id => minutes, 'since' => first sample].
 */
function time_spent(int $days = 30): array
{
    $cut = time() - $days * 86400;
    $res = ['guests' => [], 'people' => [], 'since' => 0];
    foreach ([date('Y-m', strtotime('first day of last month')), date('Y-m')] as $month) {
        $u = usage_load($month);
        if (!empty($u['since']) && (!$res['since'] || $u['since'] < $res['since'])) {
            $res['since'] = (int)$u['since'];
        }
        foreach ($u['who'] ?? [] as $w) {
            if ((int)($w['last'] ?? 0) < $cut) {
                continue;
            }
            if (($w['person'] ?? '') !== '') {
                $res['people'][$w['person']] = ($res['people'][$w['person']] ?? 0) + (int)$w['minutes'];
            } else {
                $res['guests'][$w['name']] = ($res['guests'][$w['name']] ?? 0) + (int)$w['minutes'];
            }
        }
    }
    return $res;
}

/** 0 -> "under a minute", 75 -> "1 h 15 min". */
function spent_label(int $minutes): string
{
    if ($minutes < 1) {
        return 'under a minute';
    }
    $h = intdiv($minutes, 60);
    $m = $minutes % 60;
    return $h ? ($m ? sprintf('%d h %02d min', $h, $m) : "$h h") : "$m min";
}

// IP addresses stay in the join log for this many days, then become "ip=-" (security fix the owner
// approved 2026-11-11, relayed by the Apps session; 14 days was the suggestion, no period named).
const IP_KEEP_DAYS = 14;

function join_log(string $line): void
{
    $f = VOICE_DATA . '/state/joins.log';
    if (@filesize($f) > 1048576) {
        @rename($f, "$f.1");
    }
    @file_put_contents($f, date('c') . " $line\n", FILE_APPEND | LOCK_EX);
    ip_scrub();
}

/**
 * Once a day (or when $force): in joins.log and joins.log.1, every line older than IP_KEEP_DAYS
 * gets "ip=-" instead of its address. Names and times stay until the size rotation; the "ip="
 * field stays too, recent_guests() reads lines by it. Returns how many lines were changed.
 */
function ip_scrub(bool $force = false): int
{
    $stamp = VOICE_DATA . '/state/ip-scrub.stamp';
    if (!$force && time() - (int)@filemtime($stamp) < 86400) {
        return 0;
    }
    @touch($stamp);
    $cut = time() - IP_KEEP_DAYS * 86400;
    $n = 0;
    foreach ([VOICE_DATA . '/state/joins.log.1', VOICE_DATA . '/state/joins.log'] as $f) {
        if (!is_file($f) || ($fh = @fopen($f, 'r+')) === false) {
            continue;
        }
        flock($fh, LOCK_EX);   // join_log appends with LOCK_EX on the same file
        $lines = explode("\n", (string)stream_get_contents($fh));
        $changed = false;
        foreach ($lines as $i => $l) {
            if (strpos($l, ' ip=') === false) {
                continue;
            }
            $t = strtotime((string)strstr($l, ' ', true));
            if ($t !== false && $t < $cut) {
                // the real field only: a quoted name (JSON) may itself contain " ip=", and is left alone
                $new = (string)preg_replace_callback('/"(?:[^"\\\\]|\\\\.)*"|( ip=)(?!-(?:\s|$))[^\s"]+/', function (array $m): string {
                    return isset($m[1]) && $m[1] !== '' ? ' ip=-' : $m[0];
                }, $l);
                if ($new !== $l) {
                    $lines[$i] = $new;
                    $changed = true;
                    $n++;
                }
            }
        }
        if ($changed) {
            ftruncate($fh, 0);
            rewind($fh);
            fwrite($fh, implode("\n", $lines));
            fflush($fh);
        }
        flock($fh, LOCK_UN);
        fclose($fh);
    }
    return $n;
}
