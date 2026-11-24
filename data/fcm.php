<?php
/**
 * Join notifications to the Android app (Gianson 2026-11-09, «Yes, set it up»):
 * Firebase Cloud Messaging next to the browsers' Web Push. The app subscribes
 * through notify.php with {"fcm": "<registration token>"}; the token is kept in
 * subs.json like a browser subscription (field "fcm"), so notify_joined() picks
 * the same people and push_any() only chooses the channel.
 *
 * Credentials: a service-account key that can only send messages
 * (role Firebase Cloud Messaging API Admin), ~/voice-data/fcm-sa.json (600),
 * copy in pass sygnif/metanet/VOICE_FCM_SA. Without that file, app
 * subscriptions are refused (503) and nothing else changes.
 * Source of truth: e14 ~/voice-metanet/data/fcm.php
 */
declare(strict_types=1);

const FCM_SA_FILE = VOICE_DATA . '/fcm-sa.json';
const FCM_TOKEN_CACHE = VOICE_DATA . '/fcm-token.json';

function fcm_ready(): bool
{
    return is_file(FCM_SA_FILE);
}

/** An OAuth access token for FCM from the service-account key, cached for its lifetime. [token, project] or null. */
function fcm_auth(): ?array
{
    $sa = json_decode((string)@file_get_contents(FCM_SA_FILE), true);
    if (!is_array($sa) || empty($sa['private_key']) || empty($sa['client_email']) || empty($sa['project_id'])) {
        return null;
    }
    $c = json_decode((string)@file_get_contents(FCM_TOKEN_CACHE), true);
    if (is_array($c) && ($c['sa'] ?? '') === $sa['client_email'] && (int)($c['exp'] ?? 0) > time() + 120) {
        return [(string)$c['token'], (string)$sa['project_id']];
    }
    $now = time();
    $unsigned = b64url(json_encode(['alg' => 'RS256', 'typ' => 'JWT'])) . '.' . b64url(json_encode([
        'iss' => $sa['client_email'],
        'scope' => 'https://www.googleapis.com/auth/firebase.messaging',
        'aud' => 'https://oauth2.googleapis.com/token',
        'iat' => $now,
        'exp' => $now + 3600,
    ]));
    $sig = '';
    if (!openssl_sign($unsigned, $sig, (string)$sa['private_key'], OPENSSL_ALGO_SHA256)) {
        error_log('voice fcm: cannot sign with the service-account key');
        return null;
    }
    $ch = curl_init('https://oauth2.googleapis.com/token');
    curl_setopt_array($ch, [
        CURLOPT_POST => true,
        CURLOPT_POSTFIELDS => http_build_query([
            'grant_type' => 'urn:ietf:params:oauth:grant-type:jwt-bearer',
            'assertion' => $unsigned . '.' . b64url($sig),
        ]),
        CURLOPT_RETURNTRANSFER => true,
        CURLOPT_CONNECTTIMEOUT => 4,
        CURLOPT_TIMEOUT => 8,
    ]);
    $r = json_decode((string)curl_exec($ch), true);
    unset($ch);
    if (!is_array($r) || empty($r['access_token'])) {
        error_log('voice fcm: no access token: ' . substr(json_encode($r), 0, 200));
        return null;
    }
    $old = umask(077);
    @file_put_contents(FCM_TOKEN_CACHE, json_encode([
        'token' => $r['access_token'],
        'exp' => $now + (int)($r['expires_in'] ?? 3600),
        'sa' => $sa['client_email'],
    ]), LOCK_EX);
    umask($old);
    return [(string)$r['access_token'], (string)$sa['project_id']];
}

/**
 * One message to one app install. A real notification (title, text, channel,
 * icon) that Android shows itself, so it arrives even when the app sleeps or
 * Android holds back waking it (2026-11-09, «joining messages are not
 * reaching» with data-only messages). The same fields ride along as data for
 * when the app is open and draws it itself.
 * Returns the HTTP status: 200 sent, 404 the install is gone (uninstalled or
 * token replaced), 0 no credentials.
 */
function fcm_push(string $token, array $msg): int
{
    $auth = fcm_auth();
    if ($auth === null) {
        return 0;
    }
    [$bearer, $project] = $auth;
    $title = (string)($msg['title'] ?? '');
    $text = (string)($msg['body'] ?? '');
    $tag = (string)($msg['tag'] ?? '');
    // quiet: the note for someone who is in that room (lib.php notify_joined): no sound, the room plays its plop.
    // Its channel exists from Android 2.10; older apps don't have it and fall back to their default channel.
    $quiet = !empty($msg['quiet']);
    $data = ['title' => $title, 'body' => $text, 'tag' => $tag, 'quiet' => $quiet ? '1' : ''];
    foreach ((array)($msg['data'] ?? []) as $k => $v) {   // a call's fields (CALLS.md): FCM wants strings
        // keys FCM reserves refuse the whole message (400 "Invalid data payload key"): left out
        if (in_array((string)$k, ['from', 'notification', 'message_type'], true) || preg_match('/^(google|gcm)/', (string)$k)) {
            continue;
        }
        $data[(string)$k] = is_bool($v) ? ($v ? '1' : '') : (string)$v;
    }
    $m = [
        'token' => $token,
        'data' => $data,
        'android' => ['priority' => 'high', 'ttl' => max(0, (int)($msg['ttl'] ?? 3600)) . 's'],
    ];
    // data_only: a ring for an app that draws its own call screen (Android 2.18+, "caps": ["call"]); Android
    // then hands it to the app even in the background, which a notification message would not
    if (empty($msg['data_only'])) {
        $m['notification'] = $text !== '' ? ['title' => $title, 'body' => $text] : ['title' => $title];
        $m['android']['notification'] = [
            'channel_id' => $quiet ? 'joins_quiet' : 'joins',   // the app's "Someone joins" channel (2.9: falls back to joins_plopp)
            'tag' => $tag !== '' ? $tag : 'voice-room',   // a newer note replaces the older one
            'icon' => 'ic_notification',          // the app's ring icon
            'color' => '#2BD4E8',
            'default_sound' => !$quiet,
            'notification_priority' => 'PRIORITY_HIGH',
            'visibility' => 'PUBLIC',
        ];
    }
    $body = json_encode(['message' => $m], JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES);
    $ch = curl_init('https://fcm.googleapis.com/v1/projects/' . rawurlencode($project) . '/messages:send');
    curl_setopt_array($ch, [
        CURLOPT_POST => true,
        CURLOPT_POSTFIELDS => $body,
        CURLOPT_RETURNTRANSFER => true,
        CURLOPT_CONNECTTIMEOUT => 4,
        CURLOPT_TIMEOUT => 8,
        CURLOPT_HTTPHEADER => ['Content-Type: application/json', 'Authorization: Bearer ' . $bearer],
    ]);
    $resp = (string)curl_exec($ch);
    $status = (int)curl_getinfo($ch, CURLINFO_RESPONSE_CODE);
    unset($ch);
    if ($status === 400 && strpos($resp, 'registration token') !== false) {
        return 404;   // not a valid token (any more): treat like an uninstalled app
    }
    if ($status >= 300) {
        error_log("voice fcm: HTTP $status " . substr($resp, 0, 200));
    }
    return $status;
}

/** A browser subscription or an app install: same message, its own channel. 2xx = handed over, 404/410 = gone. */
function push_any(array $sub, array $msg, int $ttl = 3600): int
{
    return !empty($sub['fcm']) ? fcm_push((string)$sub['fcm'], $msg + ['ttl' => $ttl]) : web_push($sub, $msg, $ttl);
}

/**
 * notify.php "subscribe" for the app: [http status, reply body], same answers as for a browser.
 * $flags: joins, calls, caps (notify.php sub_flags(); CALLS.md).
 */
function fcm_subscribe(array $g, string $token, array $flags = []): array
{
    if ($token === '' || strlen($token) > 4096 || !preg_match('/^[A-Za-z0-9_:.\-]+$/', $token)) {
        return [400, ['error' => 'subscription']];
    }
    if (!fcm_ready()) {
        return [503, ['error' => 'fcm']];
    }
    $sid = b64url(random_bytes(12));
    $n = json_update(SUBS_FILE, function (array $st) use ($sid, $token, $g, $flags) {
        $st += ['subs' => [], 'announced' => []];
        foreach ($st['subs'] as $k => $s) {
            if (($s['fcm'] ?? '') === $token) {
                unset($st['subs'][$k]);   // the same install subscribing again
            }
        }
        if (count($st['subs']) >= 200) {
            return [$st, -1];
        }
        $st['subs'][$sid] = ['fcm' => $token, 'endpoint' => '', 'p256dh' => '', 'auth' => '',
            'person' => $g['p'], 'device' => $g['d'], 'created' => time()] + $flags;
        return [$st, count($st['subs'])];
    });
    if ($n < 0) {
        return [503, ['error' => 'full']];
    }
    $hello = fcm_push($token, sub_hello($flags));
    join_log("SUBSCRIBE person={$g['p']} device={$g['d']} app=android hello=$hello");
    if ($hello === 404) {
        json_update(SUBS_FILE, function (array $st) use ($sid) {
            unset($st['subs'][$sid]);
            return [$st, null];
        });
        return [410, ['error' => 'push_gone']];
    }
    return [200, ['sid' => $sid, 'hello' => $hello]];
}
