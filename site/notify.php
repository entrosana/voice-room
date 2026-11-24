<?php
/**
 * POST /notify.php (JSON, same origin). Every call carries the "grant" that
 * join.php handed out (HMAC over person, device, identity, time): proof that
 * this browser joined the room.
 *   {"action":"subscribe","grant":"…","subscription":{endpoint,keys:{p256dh,auth}}}  -> {sid, hello}
 *   {"action":"unsubscribe","grant":"…","sid":"…"}                                  -> {ok}
 *   {"action":"joined","grant":"…"}   the page reports its own join right after connecting -> {sent}
 * Since 2026-11-24 (contacts and calls, CALLS.md) subscribe also takes "joins" and "calls" (bool, default
 * true: join notes, rings for this account) and "caps" (["call"]: the app draws its own ring screen), and
 *   {"action":"update","grant":"…","sid":"…","joins"?:bool,"calls"?:bool}           -> {ok}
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
    echo json_encode($body, JSON_UNESCAPED_SLASHES);
    exit;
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
$in = json_decode((string)file_get_contents('php://input', false, null, 0, 8192), true);
if (!is_array($in)) {
    reply(400, ['error' => 'bad_request']);
}
$action = (string)($in['action'] ?? '');
// "joined" must come right after joining; subscriptions may be managed for a month.
$g = grant_read((string)($in['grant'] ?? ''), $action === 'joined' ? 600 : 30 * 86400);
if ($g === null) {
    reply(401, ['error' => 'grant']);
}

switch ($action) {
    case 'subscribe':
        $flags = sub_flags($in);
        if (($flags['joins'] ?? true) === false && ($flags['calls'] ?? true) === false) {
            reply(400, ['error' => 'nothing']);   // nothing switched on: that is unsubscribe
        }
        $login = grant_login($g);   // made with a login's listen proof: its rings end with that login
        if ($login !== '') {
            if (!login_alive($g['p'], $login)) {
                reply(401, ['error' => 'grant']);
            }
            $flags['login'] = $login;
        }
        if (isset($in['fcm'])) {   // the Android app: Firebase Cloud Messaging (voice-data/fcm.php)
            [$code, $body] = fcm_subscribe($g, (string)$in['fcm'], $flags);
            reply($code, $body);
        }
        $sub = is_array($in['subscription'] ?? null) ? $in['subscription'] : [];
        $ep = (string)($sub['endpoint'] ?? '');
        $p256 = (string)($sub['keys']['p256dh'] ?? '');
        $auth = (string)($sub['keys']['auth'] ?? '');
        // Only the browsers' push services: the server POSTs to this URL.
        if (strlen($ep) > 1024 || parse_url($ep, PHP_URL_SCHEME) !== 'https'
            || !preg_match(PUSH_HOST_RE, (string)parse_url($ep, PHP_URL_HOST))
            || strlen(b64url_decode($p256)) !== 65 || strlen(b64url_decode($auth)) !== 16) {
            reply(400, ['error' => 'subscription']);
        }
        $sid = b64url(random_bytes(12));
        $n = json_update(SUBS_FILE, function (array $st) use ($sid, $ep, $p256, $auth, $g, $flags) {
            $st += ['subs' => [], 'announced' => []];
            foreach ($st['subs'] as $k => $s) {
                if ($s['endpoint'] === $ep) {
                    unset($st['subs'][$k]);   // same browser subscribing again
                }
            }
            if (count($st['subs']) >= 200) {
                return [$st, -1];
            }
            $st['subs'][$sid] = ['endpoint' => $ep, 'p256dh' => $p256, 'auth' => $auth,
                'person' => $g['p'], 'device' => $g['d'], 'created' => time()] + $flags;
            return [$st, count($st['subs'])];
        });
        if ($n < 0) {
            reply(503, ['error' => 'full']);
        }
        $hello = 0;
        try {
            $hello = web_push(['endpoint' => $ep, 'p256dh' => $p256, 'auth' => $auth], sub_hello($flags));
        } catch (Throwable $e) {
            error_log('voice push hello: ' . $e->getMessage());
        }
        join_log("SUBSCRIBE person={$g['p']} device={$g['d']} host=" . parse_url($ep, PHP_URL_HOST) . " hello=$hello");
        if ($hello === 404 || $hello === 410) {   // the push service says this subscription is dead already
            json_update(SUBS_FILE, function (array $st) use ($sid) {
                unset($st['subs'][$sid]);
                return [$st, null];
            });
            reply(410, ['error' => 'push_gone']);
        }
        reply(200, ['sid' => $sid, 'hello' => $hello]);
        // no break: reply() exits

    case 'unsubscribe':
        $sid = (string)($in['sid'] ?? '');
        $ok = json_update(SUBS_FILE, function (array $st) use ($sid, $g) {
            $st += ['subs' => [], 'announced' => []];
            $s = $st['subs'][$sid] ?? null;
            if ($s !== null && ($s['device'] === $g['d'] || ($s['person'] !== '' && $s['person'] === $g['p']))) {
                unset($st['subs'][$sid]);
                return [$st, true];
            }
            return [$st, false];
        });
        reply(200, ['ok' => $ok]);
        // no break: reply() exits

    case 'update':   // this device's choices: join notes, rings (CALLS.md)
        $sid = (string)($in['sid'] ?? '');
        $flags = sub_flags($in);
        unset($flags['caps']);
        $ok = json_update(SUBS_FILE, function (array $st) use ($sid, $g, $flags) {
            $st += ['subs' => [], 'announced' => []];
            $s = $st['subs'][$sid] ?? null;
            if ($s === null || !($s['device'] === $g['d'] || ($s['person'] !== '' && $s['person'] === $g['p']))) {
                return [$st, false];
            }
            $st['subs'][$sid] = $flags + $s;   // both off: it stays, and gets nothing until one is on again
            return [$st, true];
        });
        reply(200, ['ok' => $ok]);
        // no break: reply() exits

    case 'joined':
        reply(200, ['sent' => notify_joined($cfg, $g)]);
        // no break: reply() exits

    default:
        reply(400, ['error' => 'action']);
}
