<?php
/**
 * In-room owner controls for the room page (app.js), authorised by the owner
 * cookie that /owner sets (SameSite=Strict, so only this site can use it).
 *   GET  /owner.php                                    -> {owner: true|false, name, muted: [identities the owner muted]}
 *   POST /owner.php {"action":"mute"|"unmute"|"kick","identity","room"} -> {ok, message}
 *        room: the room id the owner is in ("main" if missing); a private room only while the owner
 *        account is in it (owner, 2026-11-17: «make sure owner has always rights to mute and kick»)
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

$cfg = voice_cfg();
$owner = owner_cookie_ok($_COOKIE[OWNER_COOKIE] ?? null);
$method = $_SERVER['REQUEST_METHOD'] ?? '';
if ($method === 'GET') {
    if ($owner) {
        owner_cookie_renew($_COOKIE[OWNER_COOKIE] ?? null);   // opening the room counts as a visit too
    }
    $everyone = $owner ? owner_people($cfg) : null;   // all rooms but private ones the owner isn't in
    reply(200, ['owner' => $owner, 'name' => $owner ? (owner_user() !== '' ? owner_user() : 'Owner') : null,
        'muted' => $everyone !== null ? owner_muted($everyone) : []]);   // whom the owner may unmute
}
if ($method !== 'POST') {
    header('Allow: GET, POST');
    reply(405, ['error' => 'method']);
}
$origin = $_SERVER['HTTP_ORIGIN'] ?? '';
if ($origin !== '' && $origin !== $cfg['origin']) {
    reply(403, ['error' => 'origin']);
}
if (!$owner) {
    reply(403, ['error' => 'owner']);
}
$in = json_decode((string)file_get_contents('php://input', false, null, 0, 2048), true);
$action = (string)($in['action'] ?? '');
if (!in_array($action, ['mute', 'unmute', 'kick'], true)) {
    reply(400, ['error' => 'action']);
}
$roomId = is_string($in['room'] ?? null) && room_id_valid($in['room']) ? $in['room'] : 'main';
[$ok, $message] = owner_act($cfg, $action, (string)($in['identity'] ?? ''), $roomId);
reply($ok ? 200 : 409, ['ok' => $ok, 'message' => $message]);
