<?php
// voice.entrosana.com/security: what protects Voice Room, what it stores, who runs which part,
// and where its limits are (owner, 2026-11-11: «add a security disclaimer at the
// voice.entrosana.com that states the security protocol and server background honestly»).
// Rebuilt 2026-11-12 as a reference page, contents on the left, own sections for the apps
// (owner: «make this more structured. classic docs style with index on left side. make sure its
// uptodate» · «also make apk and exe section»), then split into pages (owner: «divide the sctions.
// curretnly its all one flow. make protection and overiview and so on different subpages»):
// /security is the overview, /security/<page> the others (.htaccess rewrites them to
// security.php?p=<page>). All links here are absolute, because /security/<page> looks like a folder.
//
// Every statement was checked on 2026-11-12 against the code (data/lib.php, data/admin.php,
// site/join.php, site/switch.php, site/app.js, android/, windows/), the published APK and EXE
// (permissions, signing certificate, hashes) and the live server (TLS versions and ciphers on 443
// and 50443, DNS, headers, files in ~/voice-data). When one of those facts changes, change this
// page too, and add a line under "Page history". Includes the room changes the Functions session
// put live on 2026-11-12 (rooms listed or not, end-to-end encrypted owner rooms, the owner account
// can't be muted or removed), checked against the deployed lib.php, join.php and switch.php.
//
// Re-checked on 2026-11-23 (GAP-ANALYSIS-2026-11-23.md, DOC-1): the statements about the code and the stored
// data, against git main 6352226 (data/lib.php, data/admin.php, data/fcm.php, site/join.php, site/notify.php,
// site/switch.php, site/owner.php, site/index.php, site/app.js, wss-front.mjs, voice-ctl, voice-guard, android/),
// whose files on the server have the same md5 (site/, data/ and the front unchanged on main up to 2ce3634;
// android/ there is 2.17.2, a layout fix only), and against the files the server keeps (~/voice-data and its
// state/, ~/.sygnif/logs: names, sizes, bcrypt costs, no contents). Corrected then: the 19 statements that
// GAP-ANALYSIS-2026-11-12.md found untrue, files missing under "What is stored", the Android 2.17.1+ dashboard's
// cookie after logging out (still so in 2.17.2), how long wrong tries are kept, and the backup (voice-backup and
// e14/voice-backup.timer, git 221b0a8, nightly from 2026-11-23). TLS and the published APK and EXE were not
// re-checked in that pass.
//
// No scripts (the CSP has no script-src). Read on every request: which media server is active
// (voice-data/backend, read the way voice_backend() in lib.php reads it) and the app versions on
// offer with size and SHA-256 (download/version.json from android/publish.sh, download/windows.json
// from windows/publish.sh). The APK's signing certificate is fixed: a new key would stop every
// installed app from updating, so its fingerprint is written here.
// The native Windows app (windows-rust/, offered beside the WebView2 app from 2026-11-23, owner: «as a second
// windows link beside it»): its section and the lines about it show only while download/windows-native.json
// (from windows-rust/publish.sh) names a version, as the room page's link does. Its statements were checked
// on 2026-11-23 against the 0.5.0 source (GitHub branch sygnif-agent/loving-cannon-jp5qxu, 74cbbef), and again
// the same day against the 0.5.5 source (branch native-rust, 5f51da0; download/windows-native.json names 0.5.5):
// they still hold. 0.5.5 opens room links (it asks the site for the chosen room by its link, as the page does),
// which changes nothing about what it sends or keeps. Since 0.5.2 it records the microphone in Windows' raw mode where the device offers it
// (vendor/webrtc-sys/src/voiceroom_raw_mic.cpp), which changes nothing about what it sends or keeps.
declare(strict_types=1);

header('Content-Type: text/html; charset=utf-8');
header("Content-Security-Policy: default-src 'none'; style-src 'self'; img-src 'self' data:; font-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'");
header('Referrer-Policy: no-referrer');
header('X-Content-Type-Options: nosniff');
header('Permissions-Policy: microphone=(), camera=(), geolocation=(), display-capture=()');
header('Cross-Origin-Opener-Policy: same-origin');
header('Strict-Transport-Security: max-age=31536000');
header('X-Robots-Tag: noindex, nofollow');
header('Cache-Control: no-cache');

// Missing or unknown counts as the own server (infomaniak), as in voice_backend().
$cloud = trim((string)@file_get_contents(dirname(__DIR__) . '/voice-data/backend')) === 'cloud';
$v = function (string $f): string {   // absolute: the subpages sit one level down
    return htmlspecialchars('/' . $f . '?v=' . (string)@filemtime(__DIR__ . '/' . $f), ENT_QUOTES);
};
$e = function (string $s): string {
    return htmlspecialchars($s, ENT_QUOTES);
};
$json = function (string $f): array {
    $j = json_decode((string)@file_get_contents(__DIR__ . '/download/' . $f), true);
    return is_array($j) ? $j : [];
};
$sha = function ($s): string {   // only a well-formed SHA-256 is shown
    return is_string($s) && preg_match('/^[0-9a-f]{64}$/', $s) ? $s : '';
};
$mb = function ($n): string {
    return is_int($n) && $n > 0 ? number_format($n / 1048576, 1) . '&nbsp;MB' : '';
};
$apk = $json('version.json');   // {versionCode, versionName, apk, sha256, size}
$exe = $json('windows.json');   // {version, exe, sha256, size}
$apkName = (string)($apk['versionName'] ?? '');
$exeName = (string)($exe['version'] ?? '');
$nat = $json('windows-native.json');   // {version, exe, sha256, size}: the native Windows app
$natName = preg_match('/^[0-9]+(\.[0-9]+){0,3}$/', (string)($nat['version'] ?? '')) ? (string)$nat['version'] : '';
$native = $natName !== '';   // on offer: the room page shows its link under the same test
// Android 2.7+: no Firebase registration before notifications are on
$lazyFcm = $apkName !== '' && version_compare($apkName, '2.7', '>=');
// Android 2.14+: the microphone is held back until its frame encryption is on, and its last sound leaves
// encrypted before the encryption is switched off (android/.../MicSeal.kt, VoiceService.unpublishMic).
// Up to 2.13 a moment could leave unencrypted. Figures in the text: e14's test bench, 2026-11-18
// (backups/voice-room/e2ee-cross-test-20261118 and e2ee-seal-20261118: a listener without the key, and
// the app's own count of what it had sent before its encryptor was attached). The web page's test of the same
// day is in e2ee-seal-20261118/web: live code 2881b95, LiveKit JS 2.22.2, Chromium 149 and Firefox 151, 25 joins,
// 33,982 frames in the page's own record (a tap in front of its E2EE worker, on the bench only), none unencrypted.
$sealed = $apkName !== '' && version_compare($apkName, '2.14', '>=');
// Android 2.16+ (2026-11-23, after Google Play Protect blocked 2.15 as harmful on the owner's phone): the app no
// longer has the permission to install apps (an update downloads in the browser), no longer lists the phone makers'
// security apps to open their Autostart pages (it opens its own settings page), and LiveKit's screen-sharing service
// is left out of it too.
$lean = $apkName !== '' && version_compare($apkName, '2.16', '>=');
// Android 2.17+ (2026-11-23): with noise suppression Off the microphone is recorded with Android's speech-recognition
// source instead of the call source, so the phone's own call processing (which on a Sony Xperia's loudspeaker took
// out a whistle) is not applied; WebRTC's echo cancellation stays on (VoiceService.createRoom).
$rawOff = $apkName !== '' && version_compare($apkName, '2.17', '>=');
// Android 2.17.1+ (2026-11-23): the owner dashboard (/owner) opens inside the app, in Android's own WebView, signed in
// with the owner sign-in the app already holds (OwnerDashboardActivity); until 2.17 it opened in the browser.
$dashApp = $apkName !== '' && version_compare($apkName, '2.17.1', '>=');
// Contacts and calls (2026-11-24, CALLS.md): the server and the room page have them from that day's deploy; the
// Android app from 2.18 (its own ring screen, registered for calls while logged in with calls on), the native
// Windows app from 0.6.0. Until those are on offer, their sentences stay out.
$callsApp = $apkName !== '' && version_compare($apkName, '2.18', '>=');
// Android 2.18.1+ (owner 2026-11-24: «I said the switch should be only on the page where account is modified»): the
// owner's "Calls ring here" is at the top of the owner dashboard in the app; in 2.18 it was below the join card.
$ownerCallsDash = $apkName !== '' && version_compare($apkName, '2.18.1', '>=');
$callsNative = $native && version_compare($natName, '0.6.0', '>=');
// Windows native 0.6.1+ (2026-11-24, the owner's «Make sure all version see this»): "Calls ring on this computer"
// under "Name and password", the owner's at the top of the dashboard (0.6.0: below the join card); in a room a call
// sounds once every 7 seconds with the microphone sending silence (0.6.0: one plop).
$nat061 = $native && version_compare($natName, '0.6.1', '>=');
// Native 0.6.6 (Voice Room Rust, 2026-11-24; the owner: «ok it should»): the app updates itself, only to a version
// file signed with Voice Room's update key (src/app/update.rs, publish.sh). Its lines show once 0.6.6 is on offer.
$nat066 = $native && version_compare($natName, '0.6.6', '>=');
// apksigner verify --print-certs on the published 2.7 (2026-11-12): CN=Voice Room, O=entrosana, C=CH, RSA 3072
const APK_CERT_SHA256 = 'df7f15e8b5bdcdec6f4295dfd88b755f4c8eeef5db65e031e4e5367d7113bfc7';
$lkPolicy = '<a href="https://livekit.com/legal/privacy-policy" target="_blank" rel="noopener noreferrer">LiveKit\'s privacy policy</a>';
$live = '<span class="live" title="Read from the server when this page loads">live</span>';
$unknown = '<span class="dim">not available right now</span>';

// The pages, in reading order: [title, what it covers]. Their sections (and subsections) feed the
// contents on the left and the links between pages; the ids are the anchors in the text below.
$pages = [
    'overview'   => ['Overview', 'What protects your voice, what is stored, who runs which part, and where the limits are.'],
    'protection' => ['Protection', 'How your voice travels, where it is end-to-end encrypted, and who sees who is in a room.'],
    'access'     => ['Access', 'Logins, rooms, lockouts, how passwords are kept, and what the owner can do.'],
    'data'       => ['Data', 'What is stored and for how long, join notifications, contacts and calls, and who runs which part.'],
    'apps'       => ['Apps', 'The Android and Windows apps: downloads, signatures, permissions and updates.'],
    'operations' => ['Operations', 'Automatic checks and alerts, reporting a problem, and the history of this page.'],
];
$toc = [
    'overview' => [['glance', 'At a glance'], ['pages', 'The pages']],
    'protection' => [
        ['travel', 'How your voice travels', [['tls', 'Connections'], ['audio', 'Audio'], ['server-rooms', "Main room and owner's rooms"],
            ['private', 'Private rooms'], ['encrypted-owner-rooms', 'Encrypted owner rooms'], ['ticket', 'The ticket to join'], ['ip', 'Your IP address']]],
        ['presence', 'Who sees who is in a room'],
    ],
    'access' => [
        ['in', 'Getting in', [['general-login', 'General login'], ['individual-login', 'Individual login'], ['rooms', 'Rooms'],
            ['sessions', 'Staying logged in'], ['owner-signin', 'Owner sign-in']]],
        ['guessing', 'Guessing and lockouts'], ['hashing', 'How passwords are kept'], ['owner', 'What the owner can do'],
    ],
    'data' => [['stored', 'What is stored'], ['notes', 'Join notifications'], ['calls', 'Contacts and calls'], ['who', 'Who runs what']],
    'apps' => [
        ['android', 'Android app (APK)', [['android-download', 'Download'], ['android-signature', 'Signature'], ['android-permissions', 'Permissions'],
            ['android-google', 'Google and notifications'], ['android-data', 'On the phone'], ['android-updates', 'Updates'], ['android-verify', 'Check it yourself']]],
        ['windows', 'Windows app (EXE)', [['windows-download', 'Download'], ['windows-what', 'What it does'], ['windows-tray', 'Tray and notifications'],
            ['windows-data', 'On the computer'], ['windows-updates', 'Updates'], ['windows-verify', 'Check it yourself']]],
    ],
    'operations' => [['checks', 'Checks and alerts'], ['report', 'Found a problem?'], ['history', 'Page history']],
];
if ($native) {
    $toc['apps'][] = ['native', 'Windows native app (EXE)', [['native-download', 'Download'], ['native-what', 'What it does'],
        ['native-tray', 'Tray and notifications'], ['native-data', 'On the computer'], ['native-updates', 'Updates'], ['native-verify', 'Check it yourself']]];
}
$where = [];   // anchor id => its page
foreach ($toc as $pg => $list) {
    foreach ($list as $sec) {
        $where[$sec[0]] = $pg;
        foreach ($sec[2] ?? [] as $sub) {
            $where[$sub[0]] = $pg;
        }
    }
}
$p = (string)($_GET['p'] ?? 'overview');
$found = isset($pages[$p]);
if (!$found) {   // only a hand-made ?p= gets here: the rewrite passes known names only
    http_response_code(404);
    $p = 'overview';
}
$url = function (string $pg): string {
    return $pg === 'overview' ? '/security' : '/security/' . $pg;
};
$to = function (string $id) use ($where, $p, $url): string {   // a link to a section, on this page or another
    $pg = $where[$id] ?? $p;
    return ($pg === $p ? '' : $url($pg)) . '#' . $id;
};
$order = array_keys($pages);
$i = (int)array_search($p, $order, true);
$prev = $i > 0 ? $order[$i - 1] : null;
$next = $i < count($order) - 1 ? $order[$i + 1] : null;

?><!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
<meta name="robots" content="noindex,nofollow">
<meta name="color-scheme" content="dark">
<meta name="theme-color" content="#1b1e24">
<title><?= $p === 'overview' ? '' : $e($pages[$p][0]) . ' · ' ?>Security and data · Voice Room</title>
<link rel="icon" href="/favicon.svg" type="image/svg+xml">
<link rel="stylesheet" href="<?= $v('style.css') ?>">
<link rel="stylesheet" href="<?= $v('security.css') ?>">
</head>
<body class="docs">
<a class="skip" href="#content">Skip to the text</a>
<div class="doc-wrap">
  <header class="doc-head">
    <div class="brand">
      <a class="mark" href="/" aria-label="Voice Room">
        <svg viewBox="0 0 64 64" fill="none" stroke="currentColor" stroke-linecap="round" aria-hidden="true"><path d="M38.53 5.80A27 27 0 0 1 57.95 39.44M51.42 50.76A27 27 0 0 1 12.58 50.76M6.05 39.44A27 27 0 0 1 25.47 5.80" stroke-width="2.2" opacity=".7"/><path d="M34.83 17.78L35.44 14.72M29.17 17.78L28.56 14.72M40.06 19.94L42.77 15.88M23.94 19.94L21.23 15.88M44.06 23.94L49.33 20.42M19.94 23.94L14.67 20.42M46.22 29.17L53.49 27.73M17.78 29.17L10.51 27.73M46.22 34.83L50.38 35.66M17.78 34.83L13.62 35.66M44.06 40.06L47.77 42.54M19.94 40.06L16.23 42.54M40.06 44.06L41.81 46.69M23.94 44.06L22.19 46.69M34.83 46.22L35.61 50.15M29.17 46.22L28.39 50.15" stroke-width="2.4"/><circle cx="32" cy="32" r="7.5" fill="currentColor" stroke="none"/></svg>
      </a>
      <div>
        <p class="sub">Voice Room</p>
        <p class="site-title"><a href="/security">Security and data</a></p>
      </div>
    </div>
    <a class="backlink" href="/">Back to the room</a>
  </header>

  <div class="doc">
    <nav class="toc" id="contents" aria-label="Contents">
      <p class="toc-title">Contents</p>
      <ol class="pages">
<?php foreach ($pages as $pg => [$title]): $cur = $pg === $p; ?>
        <li class="pg<?= $cur ? ' cur' : '' ?>"><a href="<?= $url($pg) ?>"<?= $cur ? ' aria-current="page"' : '' ?>><?= $e($title) ?></a>
<?php if ($cur): ?>
          <ol class="secs">
<?php foreach ($toc[$pg] as $sec): ?>
            <li><a href="#<?= $sec[0] ?>"><?= $e($sec[1]) ?></a>
<?php if (!empty($sec[2])): ?>
              <ol>
<?php foreach ($sec[2] as $sub): ?>
                <li><a href="#<?= $sub[0] ?>"><?= $e($sub[1]) ?></a></li>
<?php endforeach; ?>
              </ol>
<?php endif; ?>
            </li>
<?php endforeach; ?>
          </ol>
<?php endif; ?>
        </li>
<?php endforeach; ?>
      </ol>
    </nav>

    <main class="doc-main" id="content">
<?php if (!$found): ?>
      <p class="callout limit"><span class="label">Not found</span>There is no such page. Here is the overview.</p>
<?php endif; ?>
      <p class="eyebrow">Security and data</p>
      <h1><?= $e($pages[$p][0]) ?></h1>
      <p class="lead"><?= $e($pages[$p][1]) ?></p>
      <p class="meta">Checked against the code and the running system on 12&nbsp;November&nbsp;2026. Re-checked on 23&nbsp;November&nbsp;2026 against the code that runs on the server (git 6352226, the same files) and the data it keeps<?= $native ? ', and the native Windows app against its 0.5.5 source' : '' ?>; the connections (TLS) and the published app files were not checked again then. Values marked <?= $live ?> are read from the server each time this page loads.</p>
      <nav class="onpage" aria-label="On this page">
        <p class="onpage-title">On this page</p>
        <ol>
<?php foreach ($toc[$p] as $sec): ?>
          <li><a href="#<?= $sec[0] ?>"><?= $e($sec[1]) ?></a></li>
<?php endforeach; ?>
        </ol>
      </nav>

<?php if ($p === 'overview'): ?>
      <section id="glance" aria-labelledby="glance-h">
        <h2 id="glance-h">At a glance <a class="anchor" href="<?= $to('glance') ?>" aria-label="Link to this section">#</a></h2>
        <div class="glance">
          <div class="panel ok">
            <h3>What protects you</h3>
            <ul class="points ok">
              <li>Every connection is encrypted: TLS 1.2 or 1.3 for the site, DTLS-SRTP for the audio.</li>
              <li>Nothing is recorded. Voice Room has no recording function and stores no audio.</li>
              <li>No trackers, ads, analytics or code from other sites.</li>
              <li>Passwords are kept only as hashes. Wrong tries are counted per address: after 8 in 15 minutes that address is blocked for up to 15 minutes. Owner sign-in with the password also pauses after 20 wrong tries in a day, from all addresses together.</li>
              <li>Private rooms with a password, and owner rooms made end-to-end encrypted, can't be heard without their password: not by the owner, not by the servers.</li>
            </ul>
          </div>
          <div class="panel no">
            <h3>Where the limits are</h3>
            <ul class="points no">
              <li>The main room is not end-to-end encrypted, and neither are the owner's rooms unless the owner makes them so: whoever runs the audio server could technically listen there.</li>
              <li>The general login uses shared passwords, one per room. A name typed there only has to be free; it is not proof of who someone is.</li>
              <li>A room the owner leaves without a password is open: anyone who finds the page can join it, under any name. A private room without a password is open to anyone with its link, or to everyone when its owner lists it, and is not encrypted. Every join, to an open room too, comes with a proof that shows, for up to 90 days, who is in the main room and who joined the main room and the owner's rooms, and that can switch on join notifications within 30 days: see <a href="<?= $to('presence') ?>">Who sees who is in a room</a>.</li>
              <li>Wrong passwords are counted per address (wrong owner passwords also all together). There is no count per room or per login, so someone using many addresses is not stopped from guessing a room's or a login's password.</li>
              <li>Every join and login attempt is logged with time, IP address and name. For private rooms the name is left out, except when the site owner mutes, unmutes or removes someone there, or a join note is skipped. The IP address is removed from the log after 14 days.</li>
              <li>The page and the apps come from this server, so even in a private room you trust the code as it is delivered.</li>
              <li>In an end-to-end encrypted room, the Android app up to version 2.13 could send a moment of your microphone unencrypted. <?= $sealed ? 'Version 2.14 closes that' : 'A corrected version is on its way' ?>: see <a href="<?= $to('private') ?>">Private rooms</a>.</li>
              <li>A small private service: no security team, no independent audit.</li>
            </ul>
          </div>
        </div>
      </section>

      <section id="pages" aria-labelledby="pages-h">
        <h2 id="pages-h">The pages <a class="anchor" href="#pages" aria-label="Link to this section">#</a></h2>
        <div class="cards">
<?php foreach ($pages as $pg => [$title, $what]): if ($pg === 'overview') { continue; } ?>
          <a class="card-link" href="<?= $url($pg) ?>"><span class="card-title"><?= $e($title) ?></span><span class="card-text"><?= $e($what) ?></span></a>
<?php endforeach; ?>
        </div>
      </section>
<?php elseif ($p === 'protection'): ?>
      <section id="travel" aria-labelledby="travel-h">
        <h2 id="travel-h">How your voice travels <a class="anchor" href="<?= $to('travel') ?>" aria-label="Link to this section">#</a></h2>
        <p>Up to three layers protect what you say: the connection to this site, the connection that carries the audio and, in end-to-end encrypted rooms, encryption from your device to the other devices.</p>

        <h3 id="tls">Connections to this site <a class="anchor" href="<?= $to('tls') ?>" aria-label="Link to this section">#</a></h3>
        <p>HTTPS only, with TLS 1.2 or 1.3. Older versions are refused, and every accepted cipher has forward secrecy (ECDHE). The certificates are from Let's Encrypt, and browsers are told to use HTTPS for a year (HSTS). The address points straight at the hosting server, with no CDN or proxy in between. The same holds for port 50443, which carries the signaling of Voice Room's own media server and the Windows app's join notes.</p>

        <h3 id="audio">Your voice <a class="anchor" href="<?= $to('audio') ?>" aria-label="Link to this section">#</a></h3>
        <p>Your device opens an encrypted connection (WebSocket over TLS) to the media server and sends your audio with DTLS-SRTP, the encryption WebRTC requires. It can't be switched off.</p>
        <p><strong>Noise suppression runs on your own device.</strong> Standard is the built-in filter of your browser or of the Android app; Strong is RNNoise, an open-source filter that the page runs in your browser, and the Android app (from 2.9) on the phone, before anything is encrypted or sent. Off sends your microphone as it is<?= $rawOff ? '; from version 2.17 the Android app then also records it without the phone\'s own call processing (Android\'s speech-recognition setting); only the app\'s own echo cancellation stays on' : '' ?>. Your choice and the volume setting stay on this device.</p>

        <h3 id="server-rooms">Main room and the owner's rooms <a class="anchor" href="<?= $to('server-rooms') ?>" aria-label="Link to this section">#</a></h3>
        <p>In the main room and in the owner's rooms that are not end-to-end encrypted, the media server receives each voice, decrypts it and encrypts it again for every listener. That is how a server-based voice room works.</p>
        <div class="callout limit"><span class="label">Not end-to-end</span>The media server, and anyone who controls it, can technically access the audio in these rooms. Private rooms with a password, and owner rooms made end-to-end encrypted, add end-to-end encryption, below.</div>

        <h3 id="private">Private rooms <a class="anchor" href="<?= $to('private') ?>" aria-label="Link to this section">#</a></h3>
        <p>Each individual login can have one private room.</p>
        <p><strong>With a password: end-to-end encrypted.</strong> Your device turns the password into two separate values (PBKDF2-SHA-256 with a random salt, then HMAC): a proof for this server, which keeps only a SHA-256 hash of it, and the key that LiveKit's end-to-end encryption (AES-GCM) applies to every audio frame before it leaves your device. A new password gets 310,000 rounds, the number this server hands to the pages and apps; the server itself accepts anything from 100,000 to 2,000,000 when a password is set. When joining, the Android app<?= $native ? ' and the native Windows app accept' : ' accepts' ?> only that range, while the web page (and so the Windows app built on it) uses whatever number the server sends. The key is never sent. The password normally isn't either, but two cases can send it to this server (not to LiveKit): a tap on Join before the page's script has loaded, on a slow connection, makes the browser send the form as it is, with the name and password in the page's address (and so in the browser's history and the web server's log); and if the owner has just made a room with a password end-to-end encrypted while your page still shows the older room list, the page sends the typed password as for a room with a plain password, and the server refuses the join. The servers only pass encrypted frames along. Tested on 11&nbsp;November&nbsp;2026 with this code on a test server: a client connected with the server's own keys but without the password got no usable audio. On 18&nbsp;November&nbsp;2026 the web page was tested for the moments when a microphone starts or restarts: joining, muting, changing noise suppression or sound quality, reconnecting and, in Chromium, switching to another microphone. In Chromium (the engine of Chrome, Edge and the Windows app) and in Firefox it sent nothing unencrypted in 25 joins: not by its own record of every audio frame, and not as received by a listener with the server's keys but without the password. Safari could not be tested. If someone's audio can't be decrypted, for example because the room's password changed while they were in it, the room page names them, and the message goes away by itself once their audio decrypts again.</p>
        <p><strong>Without a password: open.</strong> Its owner can also leave it without a password. Then anyone with its link can join, and when its owner lists it, anyone who picks it in the room list. It is not end-to-end encrypted, so it is like the owner's open rooms. The page asks before making a room open.</p>
        <p><strong>Your own room, your rules.</strong> The owner of a private room can mute and remove people in it while they are in it (they can unmute themselves; only someone muted by the room's owner can be unmuted by them). They can also give it a name of their own: it shows in the room list when the room is listed and in the room's link, next to its random part. The site owner can mute and remove people in a private room too, but only while the owner's account is in it; to get into one with a password, the owner needs that password like everyone else. Nobody can mute or remove the owner's account.</p>
        <div class="callout limit"><span class="label">Limits of private rooms</span>The page and the apps come from this server: a changed page could capture the password as you type it, so you still trust the code as delivered. Whoever holds the encrypted audio or the stored hash could try guesses offline, so a short or common password can be found; choose a long one. The servers still see who connects to a private room and when (names, IP addresses), and who is talking when (the talking light on the room page comes from the media server), only not what is said. A new password disconnects everyone in the room.</div>
        <div class="callout limit"><span class="label">Android app up to 2.13</span>Up to version 2.13 the Android app could send a moment of your microphone unencrypted in an end-to-end encrypted room (a private room with a password or an encrypted owner room), when it started or restarted sending: on joining, after changing noise suppression, after a reconnect. In our tests that was up to about 0.4 seconds at the start and 0.06 seconds at the end. Whoever runs the media server could have heard that moment. Found on 18&nbsp;November&nbsp;2026 on a test server, with a listener that had the server's keys but not the password. <?php if ($sealed): ?>Fixed in version 2.14: it sends nothing from the microphone until the encryption is on, and lets the last sound out encrypted before it stops; in the same tests the listener then got nothing unencrypted from the app. One case remains that the app cannot prevent: if the media service rebuilds the connection by itself while you are speaking, a single audio frame (0.02 seconds) that was already on its way can leave unencrypted. Please update: the app offers the new version itself (<a href="<?= $to('android-updates') ?>">Updates</a>).<?php else: ?>The version on offer here still has this gap; a corrected one is on its way.<?php endif; ?></div>

        <h3 id="encrypted-owner-rooms">Encrypted owner rooms <a class="anchor" href="<?= $to('encrypted-owner-rooms') ?>" aria-label="Link to this section">#</a></h3>
        <p>The owner can make any of their rooms end-to-end encrypted, with the same scheme as private rooms. The owner page turns the password into the proof in the owner's own browser, so the password never reaches this server either, and the owner needs it to join like everyone else. The owner can still mute and remove people there: that works without hearing anything.</p>

        <h3 id="ticket">The ticket to join <a class="anchor" href="<?= $to('ticket') ?>" aria-label="Link to this section">#</a></h3>
        <p>Joining uses a signed ticket that is valid for 10 minutes, for one room and for a microphone only: no camera, no screen sharing, no messages. Each room holds 12 people at most.</p>

        <h3 id="ip">Your IP address <a class="anchor" href="<?= $to('ip') ?>" aria-label="Link to this section">#</a></h3>
        <p>Other participants never connect to you directly, only to the media server, so they don't see your IP address. The servers do; see <a href="<?= $to('stored') ?>">What is stored</a>.</p>
      </section>

      <section id="presence" aria-labelledby="presence-h">
        <h2 id="presence-h">Who sees who is in a room <a class="anchor" href="<?= $to('presence') ?>" aria-label="Link to this section">#</a></h2>
        <p><strong>Listed or not.</strong> The owner's rooms are listed in the room list unless the owner unlists one; a private room is unlisted unless its owner lists it. An unlisted room is left out of the room list and is meant to be found through its link, which carries a random part so the room can't be found by guessing its name. That doesn't keep it hidden from everyone: joins to an owner's unlisted room are announced to everyone who has join notifications on, with the room's name (in the browser also with its link), and the list of latest joins, which any proof of a join can read (last row below), names it too. A room that was listed before keeps its random ID, which every visitor's room list received, and that ID still opens it. Its name still counts as taken, so a guest who tries that exact name learns that it exists.</p>
        <table class="tbl">
          <thead><tr><th scope="col">Where</th><th scope="col">Who sees it</th><th scope="col">What they see</th></tr></thead>
          <tbody>
            <tr><td>In a room</td><td data-label="Who sees it">Everyone in that room</td><td data-label="What they see">The names of everyone in it, who is talking and who is muted. Their devices also receive, without showing it, each one's device ID and, for individual logins and the owner, their login ID.</td></tr>
            <tr><td>The room list</td><td data-label="Who sees it">Everyone who opens the page</td><td data-label="What they see">The main room and every listed room that isn't closed. An unlisted room only after opening its link.</td></tr>
            <tr><td>The room list, logged in</td><td data-label="Who sees it">Individual logins and the owner</td><td data-label="What they see">Also how many are in each room; for a private room only its own owner sees that.</td></tr>
            <tr><td>Trying a name</td><td data-label="Who sees it">Anyone who can join a room (an open room needs no password)</td><td data-label="What they see">Whether someone of that name is in any room right now, a private room too: a guest's name that someone is using is refused.</td></tr>
            <tr><td>The owner page</td><td data-label="Who sees it">The owner</td><td data-label="What they see">The names in the main room and the owner's rooms; for private rooms only how many are in them.</td></tr>
            <tr><td>Join notifications</td><td data-label="Who sees it">Whoever switched them on</td><td data-label="What they see">Who joined, see <a href="<?= $to('notes') ?>">Join notifications</a>.</td></tr>
            <tr><td>A call</td><td data-label="Who sees it">Whom you call: your contacts (the owner may call any individual login)</td><td data-label="What they see">Your name and the name of the room you are in, while it rings, and “Missed call from” you if they don't answer. See <a href="<?= $to('calls') ?>">Contacts and calls</a>.</td></tr>
            <tr><td>A proof of a join</td><td data-label="Who sees it">Whoever holds it, for up to 90 days</td><td data-label="What they see">Who is in the main room right now, and the latest joins in the main room and the owner's rooms, unlisted ones too. <?= $native ? 'The trays of both Windows apps use' : 'The Windows app\'s tray uses' ?> this.</td></tr>
          </tbody>
        </table>
        <p>The last row works with a signed proof of your last join that the page or app keeps. Every join gets one, a guest's join to an open room without a password too. Since 24&nbsp;November&nbsp;2026 an individual login or the owner also gets one without joining, for calls: the room page asks for it while you are logged in with calls on, and it works the same way. It isn't tied to the device: whoever has a copy of it can use it, on any device. For a guest it stops working when the main room's password changes, for an individual login when the login is revoked; the owner's works for its 90 days, also after “Sign out on all devices”. Join notifications that a guest switched on with it keep coming after the main room's password changes, until they are switched off or the push service reports the device gone.</p>
      </section>
<?php elseif ($p === 'access'): ?>
      <section id="in" aria-labelledby="in-h">
        <h2 id="in-h">Getting in <a class="anchor" href="<?= $to('in') ?>" aria-label="Link to this section">#</a></h2>

        <h3 id="general-login">General login <a class="anchor" href="<?= $to('general-login') ?>" aria-label="Link to this section">#</a></h3>
        <p>One shared password per room: the main room's, or a room's own password. Anyone who has it can join that room under a name of their choice, as long as no individual login or room has that name and nobody else uses it right now. That last check trusts the device ID, which everyone in a room with you receives: with your device ID, someone can join under your name while you are in a room. Beyond that names are not checked: a guest is not necessarily who their name says. If a password gets out, others can join until the owner changes it.</p>

        <h3 id="individual-login">Individual login <a class="anchor" href="<?= $to('individual-login') ?>" aria-label="Link to this section">#</a></h3>
        <p>The owner gives you a personal link. It works once, to choose your own password; after that you log in with your name and password. Names are unique, also against the owner's username and every room's name, and no guest can use one. Only the same letters count as the same name, whatever their case: a name spelled with look-alike letters from another alphabet (a Cyrillic “і” for an “i”, say) is a different name, so a guest can take one that looks like yours. There is no minimum length or other password rule, so the strength is up to you.</p>

        <h3 id="rooms">Rooms <a class="anchor" href="<?= $to('rooms') ?>" aria-label="Link to this section">#</a></h3>
        <p>Besides the main room, the owner can open rooms. A room with its own password needs that password from everyone but the owner; an end-to-end encrypted one needs it from the owner too; a room without one is open, and anyone who finds it can join it under any name. A private room with a password needs it from everyone, the owner included, and this server only ever sees the proof made from it; one without a password is open.</p>
        <p>One more way in since 24&nbsp;November&nbsp;2026: someone in a room can call an individual login into it (<a href="<?= $to('calls') ?>">Contacts and calls</a>), and whoever answers gets in without the room's password, as long as the room isn't end-to-end encrypted: the call is the invitation. Into an end-to-end encrypted room the person called still needs its password, because the key comes from it.</p>

        <h3 id="sessions">Staying logged in <a class="anchor" href="<?= $to('sessions') ?>" aria-label="Link to this section">#</a></h3>
        <p>Each login is a random device token with no expiry, kept on the server only as a hash; a person keeps at most 20, and the one used least recently goes first. With “Remember me” it stays in this browser's storage; otherwise the browser forgets it when you close the tab or app, but on the server it stays valid like the others. Anyone who can use this device and browser can use it too. Log out asks the server to end it, but the page and the apps don't check the answer: if that request doesn't get through, the token stays valid on the server, only this device no longer has it. Logging out also leaves join notifications on and keeps the proof of your last join (<a href="<?= $to('stored') ?>">What is stored</a>); calls to you stop ringing on that device. A new password logs out your other devices.</p>

        <h3 id="owner-signin">Owner sign-in <a class="anchor" href="<?= $to('owner-signin') ?>" aria-label="Link to this section">#</a></h3>
        <p>A separate owner password, or the owner link. Only the owner gets a cookie: signed, sent over HTTPS only, hidden from scripts (HttpOnly) and not sent with requests from other sites (SameSite=Strict). Without “Remember me” it ends when the browser closes, after 12 hours at the latest; with it, it has no time limit. “Sign out on all devices” on the owner page ends every owner sign-in at once, and a new owner password signs out the other devices.</p>
        <p>Owner sign-ins are reported to the owner by Telegram within about 5 minutes, with time and IP address, so a sign-in by someone else would normally be noticed. The report is read from the join log, and it can miss one: the daily removal of old IP addresses makes that log shorter, and lines written soon after can then be skipped.</p>
      </section>

      <section id="guessing" aria-labelledby="guessing-h">
        <h2 id="guessing-h">Guessing and lockouts <a class="anchor" href="<?= $to('guessing') ?>" aria-label="Link to this section">#</a></h2>
        <ul class="plain">
          <li><strong>Per address.</strong> After 8 wrong passwords within 15 minutes, that address is blocked for up to 15 minutes. This covers the room passwords, individual logins and owner sign-in on the room page; the owner page counts its own 8 per address, apart from these. IPv6 addresses count by network (/64), on the owner page by the full address; the site has no IPv6 address today.</li>
          <li><strong>Owner password, all addresses together.</strong> After 20 wrong owner passwords within 24 hours, from wherever they come, signing in as owner with the password pauses until the owner reopens it, with the owner link or on the owner page. The owner gets a Telegram message when it pauses.</li>
          <li><strong>Names.</strong> A wrong name gets the same answer as a wrong password. It comes faster, though (a wrong name is checked against a stand-in that is quicker to check than the stored passwords), so the time an answer takes can tell whether a login name exists.</li>
        </ul>
        <div class="callout limit"><span class="label">Shared addresses</span>Several people behind one address (an office, a VPN, a mobile network) share the 8 tries: one person's typos, or someone trying on purpose, can lock the others out for up to 15 minutes.</div>
        <div class="callout limit"><span class="label">Per address only</span>Apart from the owner password, nothing counts wrong tries per room or per login: someone trying from many addresses is not stopped, so a short room or login password can be guessed. And tries sent at the same moment are all let in before any of them is counted, so a burst can go past 8.</div>
      </section>

      <section id="hashing" aria-labelledby="hashing-h">
        <h2 id="hashing-h">How passwords are kept <a class="anchor" href="<?= $to('hashing') ?>" aria-label="Link to this section">#</a></h2>
        <p>The room passwords, your own password and the owner password are stored only as bcrypt hashes. bcrypt reads at most 72 bytes, so passwords set on this site are run through SHA-256 first, and every character of a long one counts. Personal links, device logins, the owner link and the proofs for end-to-end encrypted rooms are stored only as SHA-256 hashes. No password is kept in plain text on the server, and the password of an end-to-end encrypted room never reaches it at all.</p>
      </section>

      <section id="owner" aria-labelledby="owner-h">
        <h2 id="owner-h">What the owner can do <a class="anchor" href="<?= $to('owner') ?>" aria-label="Link to this section">#</a></h2>
        <ul class="points plain">
          <li>See who is in the main room and in the owner's rooms, mute anyone there and remove anyone there. In someone's private room the owner can do the same, but only while the owner's account is in it (getting into one with a password takes that password, as for everyone).</li>
          <li>Switch someone's microphone back on only after muting it, and only while that mute stands. If you muted yourself, only you can unmute.</li>
          <li>Read the join log (time, IP address and name of every join and login attempt; for private rooms time and IP address only, except the owner's own mutes and removals there and skipped join notes, which carry the person's name; IP addresses only for the last 14 days), see when each person was last in, how long people spent in the rooms, and who has notifications on.</li>
          <li>Create, rename, close and delete rooms and set their passwords, make them end-to-end encrypted, list or unlist them, change the main room password, create and revoke individual logins, and choose the media server.</li>
          <li>See every individual login in the owner's address book and call any of them into a room the owner is in, without a contact request (<a href="<?= $to('calls') ?>">Contacts and calls</a>). They see the owner in theirs only once both have accepted.</li>
          <li>See that a private room exists, whose it is and how many are in it, and delete it (everyone in it is disconnected). Not enter or hear one that has a password without that password; one without a password is open to anyone, the owner too.</li>
        </ul>
        <div class="callout limit"><span class="label">Trust</span>These limits are built into this site's code. The owner also holds the keys to the server and the audio service. With them, someone could technically change the code, or listen to the main room and the owner's rooms that are not end-to-end encrypted without showing up. In a private room with a password, or an encrypted owner room, those keys only let someone connect and see who is there, not hear anything; hearing it would take the password, for example by changing the page to capture it. Voice Room has no such function, but using it means trusting its owner.</div>
      </section>
<?php elseif ($p === 'data'): ?>
      <section id="stored" aria-labelledby="stored-h">
        <h2 id="stored-h">What is stored <a class="anchor" href="<?= $to('stored') ?>" aria-label="Link to this section">#</a></h2>
        <p>All of it on Voice Room's server at Infomaniak in Switzerland, unless the row says otherwise.</p>
        <table class="tbl stored">
          <thead><tr><th scope="col">Data</th><th scope="col">What exactly</th><th scope="col">Kept</th></tr></thead>
          <tbody>
            <tr><td>Join log</td><td data-label="What exactly">Time, IP address and name of every join and login attempt, successful or not, plus the owner's actions. For private rooms only the time, the IP address and the room, no name, with two exceptions that carry the person's name: the site owner muting, unmuting or removing someone in a private room (since 17&nbsp;November&nbsp;2026), and a join note that is skipped because the joiner or the room can't be found any more.</td><td data-label="Kept">IP addresses: 14 days, then removed from the log (checked once a day). Names and times: no fixed date; the log is rotated by size, so the latest 1 to 2&nbsp;MB stay.</td></tr>
            <tr><td>Individual logins</td><td data-label="What exactly">Your name, your password hash, hashes of your device logins, and when you were last in.</td><td data-label="Kept">While you have the login. If the owner revokes it, your name and dates stay on record, without the password hash or logins.</td></tr>
            <tr><td>Rooms</td><td data-label="What exactly">Each room's name, its password hash if it has one, whether it is closed and whether it is listed. For a private room also whose it is. For an end-to-end encrypted room a random salt, the number of rounds and the SHA-256 hash of its proof; no password, no key.</td><td data-label="Kept">Until the room is deleted. A private room also goes when its owner's login is revoked.</td></tr>
            <tr><td>Time in the rooms</td><td data-label="What exactly">Per month, each name and its minutes in the main room and the owner's rooms, counted once a minute. Private rooms count toward the monthly total without names.</td><td data-label="Kept">Monthly files, not deleted automatically.</td></tr>
            <tr><td>Notifications</td><td data-label="What exactly">Your browser's push address and keys, or the Android app's Firebase token, with your device ID and, if you were logged in, your login ID. Also the names and times of the last 50 joins (main room and the owner's rooms). And, for every join note of the last minute, the joiner's name, join identity (a form of the name with a random ending), login ID and device ID, so that a reload isn't announced twice; this also holds the name of someone who joined a private room. Since 24&nbsp;November&nbsp;2026 each also says whether it takes join notes, calls or both.</td><td data-label="Kept">Until you switch notifications off, your individual login is revoked, or the push service reports the device gone. Joins: the last 50. The join notes of the last minute: until the next join note, which drops the older ones.</td></tr>
            <tr><td>Contacts and calls</td><td data-label="What exactly">Who is connected with whom (login IDs and since when). Open requests: whose, to which login (none when no account has that name), the name as typed and when; and when a request's note last went from one login to another. For each call: who called whom (login IDs), into which room, when, and how it ended; and each caller's rings of the last hour. For the stream on port 50443 the last 50 call events: the called login's ID, the call's ID, the caller's name and the room's name. The join log gets a line for each request sent, each contact connected or removed, each ring with the caller's IP address, and how each call ended, all with login IDs and no names.</td><td data-label="Kept">Contacts: until one of the two removes the other, or a login is revoked (revoking also removes its requests and calls). Requests: 30 days, the times of their notes one day, each then removed with the next change anyone makes to an address book. Calls: about 10 minutes after they end, ring counts about an hour (checked once a minute). Call events: the last 50. Join log lines: as the rest of the join log (IP addresses 14 days).</td></tr>
            <tr><td>Mutes</td><td data-label="What exactly">Whom the owner muted, and whom a private room's owner muted in their room: that person's join identity, their microphone's ID and the time, so that only whoever muted them can unmute them.</td><td data-label="Kept">The owner's: until about a minute after the mute ends. A private room owner's: until their page next checks that room after the mute ends.</td></tr>
            <tr><td>Who is in the main room</td><td data-label="What exactly">The names of the people in the main room, with their join identity and login ID, as last asked for by a Windows app's tray (asked from the media server at most every 10 seconds).</td><td data-label="Kept">Until a tray asks again.</td></tr>
            <tr><td>Wrong passwords</td><td data-label="What exactly">A hash of your address (for IPv6 of its network), with the times of the failed tries. The hash has no secret added (no salt), so the address can be found again by trying addresses.</td><td data-label="Kept">15 minutes, removed with the next attempt by anyone after that.</td></tr>
            <tr><td>Wrong owner passwords</td><td data-label="What exactly">Only the times, counted for all addresses together. When owner sign-in pauses, the join log notes the address of the last try.</td><td data-label="Kept">Counted for 24 hours. The times stay in the file until the next wrong owner password, or a reopening of owner sign-in, removes the older ones.</td></tr>
            <tr><td>Web server log</td><td data-label="What exactly">IP address, time, page and browser of every request, as on any web host. If a join form is sent before the page's script has loaded, the page address it logs holds the name and password typed (<a href="<?= $to('private') ?>">Private rooms</a>).</td><td data-label="Kept">About 52 days: a new log every day; the 52 before it are kept, then deleted.</td></tr>
            <tr><td>Media server</td><td data-label="What exactly">LiveKit Cloud<?= $cloud ? ' (in use now)' : ' (when in use)' ?> sees your IP address, your name and connection data, and keeps its records under <?= $lkPolicy ?>. Voice Room's own server<?= $cloud ? ' (when in use)' : ' (in use now)' ?> writes a technical log with names and connection details.</td><td data-label="Kept">LiveKit: per its policy. Own server: no fixed date; its log is in the server's system journal, which deletes its oldest entries only once it holds 1.8&nbsp;GB, the server's other logs included.</td></tr>
            <tr><td>Join stream log</td><td data-label="What exactly">The program on port 50443 that passes join notes on to the Windows app<?= $native ? 's' : '' ?> writes the time and name of every announced join (main room and the owner's rooms) to its log in the server's system journal, whether or not an app is listening. For a call or a contact request it writes only that one went out and to how many streams, no name and no login.</td><td data-label="Kept">No fixed date: as the media server's log, until the system journal holds 1.8&nbsp;GB.</td></tr>
            <tr><td>Backup</td><td data-label="What exactly">Encrypted copies (AES-256) of the data in the rows above that Voice Room keeps on its server (not the logs of the web server, the media server or the join stream), on the owner's own computer in Switzerland and its nightly disk copy: one made by hand on 11&nbsp;November&nbsp;2026 as a restore point, and since 23&nbsp;November&nbsp;2026 one every night. The newest also goes into the owner's nightly off-site backup, encrypted again. Each copy's join log holds the IP addresses of the 14 days before it.</td><td data-label="Kept">The nightly copies 30 days; the off-site backup keeps its newest 14; the copy of 11&nbsp;November until the owner deletes it. The IP addresses in them are not removed after 14 days.</td></tr>
            <tr><td>On your device</td><td data-label="What exactly">A random device ID, your name, the room you chose last, microphone choice and quality, noise suppression and volume, your login token (with “Remember me”), the proof of your last join and your notification settings, in the browser's storage or the app's settings. Since 24&nbsp;November&nbsp;2026 on the room page, while you are logged in: whether calls ring here, the proof of your login for calls (kept like the login), and, with “Remember me”, a copy of your login token (the owner: only that it is the owner) in the browser's IndexedDB, so that Decline in a call's notification works with no page open. No cookies, except the owner's sign-in. The apps keep a little more, see <a href="<?= $to('android-data') ?>">Android</a> and <a href="<?= $to('windows-data') ?>">Windows</a>.</td><td data-label="Kept">Until you clear the browser's or app's data. Logging out removes the login token, the proof for calls and that copy, and stops calls ringing on this device, but not the proof of your last join, which stays usable for up to 90 days, and it doesn't switch join notifications off: this device keeps getting them, for your private room too, until you switch them off.</td></tr>
            <tr><td>Not stored</td><td data-label="What exactly">No audio, no recordings, no chat (there is none), no passwords in plain text (apart from the case under Web server log).</td><td data-label="Kept">&nbsp;</td></tr>
          </tbody>
        </table>
      </section>

      <section id="notes" aria-labelledby="notes-h">
        <h2 id="notes-h">Join notifications <a class="anchor" href="<?= $to('notes') ?>" aria-label="Link to this section">#</a></h2>
        <ul class="plain">
          <li><strong>In the browser.</strong> Web Push. The message is encrypted for your device (RFC 8291) and signed by this server (VAPID). Your browser's push service (Google, Mozilla, Apple or Microsoft) delivers it without being able to read it, but it sees that and when a message goes to your device.</li>
          <li><strong>Android app.</strong> Google Firebase Cloud Messaging. Not end-to-end encrypted: Google handles the text (a name followed by “Joined”, and for a room other than the main one its name, or “your private room”) in readable form.</li>
          <li><strong>Windows app<?= $native ? 's' : '' ?>.</strong> A direct, encrypted stream from this server (TLS on port 50443). No other service is involved.</li>
          <li><strong>Which joins.</strong> Joins to the main room and the owner's rooms, listed or not, go to everyone who has notifications on (with the room's name, except for the main room; in the browser also with the room's link, so an unlisted room's link reaches them too). A join to a private room goes only to that room's owner, and to nobody else. That note carries the joiner's name, which on Android passes through Google like every other note.</li>
          <li><strong>Also in the room.</strong> Since 17&nbsp;November&nbsp;2026 the people already in that room get the note too; only the joiner's own devices don't. The room page plays its own sound for it (a short plop when someone joins, the same plop backwards when someone leaves or drops out), so in the browser the note comes without a sound. The Android app from 2.10 and the Windows app from 2.5 show it without a sound too; older versions of the Android app show it with their usual sound. While the plop plays, and for its echo (about half a second in all), your microphone sends silence, so the plop never reaches the others through it: on the web page and in the Windows app since 17&nbsp;November&nbsp;2026, in the Android app from 2.13.</li>
          <li><strong>Turning them on</strong> needs the proof of a join from the last 30 days, which the page or app keeps after joining; logged in, since 24&nbsp;November&nbsp;2026 the room page uses the proof of your login instead, so it needs no join first. It isn't tied to a device: whoever holds that proof can turn them on, on any device. Logging out doesn't turn them off.</li>
        </ul>
      </section>

      <section id="calls" aria-labelledby="calls-h">
        <h2 id="calls-h">Contacts and calls <a class="anchor" href="<?= $to('calls') ?>" aria-label="Link to this section">#</a></h2>
        <ul class="plain">
          <li><strong>Contacts.</strong> Only accounts (an individual login or the owner) have an address book. You add someone by their exact account name; they see your request, get one note about it, and accept or decline. Only then can either of you call the other, and only contacts see each other's names. The owner is the exception: the owner's address book holds every account, and the owner can call any of them without a request (as on the owner page, where all of them are listed anyway). A request to a name that no account has is kept and shown like any other and runs out the same way after 30 days, so nobody can find out which names exist by trying. Declining or removing takes it away on both sides, without a message to anyone.</li>
          <li><strong>Calls.</strong> Only from inside a room, as your account, and only to your contacts (the owner: to any account). They get “&lt;your name&gt; is calling you” with the room's name, on each of their devices where calls ring, for 30 seconds. Answering lets them into that room without its password: the call is the invitation. An end-to-end encrypted room still asks for its password, which this server never has. One caller can ring 30 times an hour.</li>
          <li><strong>How a ring travels.</strong> As a join note does: in the browser by Web Push, encrypted for your device; on Android by Google Firebase, where Google handles the text (the caller's name, “is calling you”, the room's name) readable; and over the stream on port 50443 to the room page while you are logged in there with calls on<?= $callsNative ? ', and to the Windows native app' : '' ?>. A ring goes only to the called account's own devices.</li>
          <li><strong>“Calls ring here”.</strong> A switch on each device, on unless you switch it off. It is where your account is changed: on the room page under “Name and password”, the owner’s under “Your owner account” on the owner page<?= $callsApp ? '; in the Android app (from 2.18) under “Name and password” too, the owner’s ' . ($ownerCallsDash ? 'at the top of the owner dashboard (from 2.18.1; in 2.18 below the join card)' : 'below the join card') : '' ?><?= $callsNative ? '; in the native Windows app it is “Calls ring on this computer”, ' . ($nat061 ? 'from 0.6.1 under “Name and password”, the owner’s at the top of the dashboard (in 0.6.0 below the join card)' : 'below the join card') : '' ?>. While the room page is open and you are logged in with it on, calls ring there. To ring when the page is closed, the browser is registered for calls by Web Push: while you are logged in on it with that switch on and notifications allowed for this site, also when join notes are off there.<?= $callsApp ? ' On Android (from 2.18) that registration is a Firebase one.' : '' ?> Calls stop on a device once its login there ends: by logging out, or by a new password set on another device. Join notes don't stop that way.</li>
        </ul>
      </section>

      <section id="who" aria-labelledby="who-h">
        <h2 id="who-h">Who runs what <a class="anchor" href="<?= $to('who') ?>" aria-label="Link to this section">#</a></h2>
        <table class="tbl two">
          <thead><tr><th scope="col">Part</th><th scope="col">Run by, and where</th></tr></thead>
          <tbody>
            <tr><td>Website, logins, stored data</td><td data-label="Run by, and where">Infomaniak Network SA, a hosting company in Geneva, Switzerland. Since 24&nbsp;November&nbsp;2026 a virtual server of Voice Room's own (VPS) in Infomaniak's data centers in Switzerland (Ubuntu Linux, nginx, PHP). Infomaniak runs the hardware and the virtual machine; the owner maintains the system and its software, whose security updates install themselves every day, and Voice Room's code and settings. Until then a shared web hosting server of Metanet AG in Zürich.</td></tr>
<?php if ($cloud): ?>
            <tr><td>Audio, right now <?= $live ?></td><td data-label="Run by, and where">LiveKit Cloud, run by LiveKit, Inc. in San Francisco, USA, on its free plan. LiveKit connects you to its data center closest to you; this plan can't fix a region. LiveKit processes personal data in the USA and is certified under the Swiss-U.S. Data Privacy Framework (<?= $lkPolicy ?>).</td></tr>
            <tr><td>Audio, on standby</td><td data-label="Run by, and where">Voice Room's own LiveKit server (open source) on the same server at Infomaniak. If the owner switches to it, the audio stays on that server in Switzerland.</td></tr>
<?php else: ?>
            <tr><td>Audio, right now <?= $live ?></td><td data-label="Run by, and where">Voice Room's own LiveKit server (open source) on the same server at Infomaniak in Switzerland, on ports 50443 (TLS) and 50742. The audio stays on that server.</td></tr>
            <tr><td>Audio, on standby</td><td data-label="Run by, and where">LiveKit Cloud, run by LiveKit, Inc. in San Francisco, USA. If the owner switches to it, the audio goes through LiveKit's data centers (<?= $lkPolicy ?>).</td></tr>
<?php endif; ?>
            <tr><td>Notifications</td><td data-label="Run by, and where">Your browser's push service (Google, Mozilla, Apple or Microsoft, depending on the browser). For the Android app Google Firebase Cloud Messaging, for the Windows app<?= $native ? 's' : '' ?> this server directly, and for calls also to the open room page.</td></tr>
            <tr><td>Domain name</td><td data-label="Run by, and where">DNS at Cloudflare, and only DNS: your traffic does not pass through Cloudflare.</td></tr>
            <tr><td>Everything else</td><td data-label="Run by, and where">Nothing. The page loads nothing from other sites: no trackers, ads, analytics, fonts or scripts from third parties. Its security policy (CSP) lets it talk only to this server and the audio service. The room page also lets the browser compile WebAssembly ('wasm-unsafe-eval') for the noise filter; it still allows no other dynamic code and only scripts from voice.entrosana.com.</td></tr>
            <tr><td>Run by</td><td data-label="Run by, and where">The room's owner, for entrosana, as a small private service.</td></tr>
          </tbody>
        </table>
      </section>
<?php elseif ($p === 'apps'): ?>
      <section id="android" aria-labelledby="android-h">
        <h2 id="android-h">Android app (APK) <a class="anchor" href="<?= $to('android') ?>" aria-label="Link to this section">#</a></h2>
        <p>Voice Room's own Android app, built on LiveKit's open-source Android SDK, not a browser wrapper. It asks this site for the same join ticket as the web page and talks to the media server directly.<?= $sealed ? ' Since version 2.14 the owner can mute and remove people from the app too, with the same rules as on the web page.' : '' ?></p>

        <h3 id="android-download">Download <a class="anchor" href="<?= $to('android-download') ?>" aria-label="Link to this section">#</a></h3>
        <dl class="kv">
          <dt>Version</dt><dd><?= $apkName !== '' ? $e($apkName) . ((int)($apk['versionCode'] ?? 0) > 0 ? ' <span class="dim">(version code ' . (int)$apk['versionCode'] . ')</span>' : '') . ' ' . $live : $unknown ?></dd>
          <dt>File</dt><dd><a href="/download/VoiceRoom.apk">VoiceRoom.apk</a><?= $mb($apk['size'] ?? null) !== '' ? ', ' . $mb($apk['size']) : '' ?></dd>
          <dt>SHA-256</dt><dd><?= $sha($apk['sha256'] ?? null) !== '' ? '<code class="hash">' . $sha($apk['sha256']) . '</code>' : $unknown ?></dd>
          <dt>Package</dt><dd><code>com.entrosana.voiceroom</code></dd>
          <dt>Needs</dt><dd>Android 8.0 or newer</dd>
        </dl>
        <p>From this site only, not from Google Play, so Google does not review it. To install it, Android asks you to allow installing apps from your browser.</p>

        <h3 id="android-signature">Signature <a class="anchor" href="<?= $to('android-signature') ?>" aria-label="Link to this section">#</a></h3>
        <dl class="kv">
          <dt>Signed by</dt><dd>Voice Room's own key: certificate “CN=Voice Room, O=entrosana, C=CH”, RSA 3072 bit, APK Signature Scheme v2</dd>
          <dt>Certificate SHA-256</dt><dd><code class="hash"><?= APK_CERT_SHA256 ?></code></dd>
        </dl>
        <p>Android installs an update only when it is signed with the same key as the installed app. Once the app is on your phone, nobody without that key can replace it, not even someone in control of this server. The first install has no such check; see <a href="<?= $to('android-verify') ?>">Check it yourself</a>.</p>

        <h3 id="android-permissions">Permissions <a class="anchor" href="<?= $to('android-permissions') ?>" aria-label="Link to this section">#</a></h3>
        <table class="tbl two">
          <thead><tr><th scope="col">Permission</th><th scope="col">What for</th></tr></thead>
          <tbody>
            <tr><td>Microphone</td><td data-label="What for">To talk. It is used only while you are in a room.</td></tr>
            <tr><td>Notifications</td><td data-label="What for">Join notes, and the notification with Mute and Leave while you are in a room.<?= $callsApp ? ' From 2.18 also calls to you, and missed calls.' : '' ?></td></tr>
<?php if ($callsApp): ?>
            <tr><td>Full-screen notifications</td><td data-label="What for">From 2.18: a call to you comes up over the lock screen, as a phone call does. From Android 14 on this is off until you allow it in the app's settings (the app offers the way there); until then a call rings as a notification.</td></tr>
<?php endif; ?>
            <tr><td>Nearby devices (Bluetooth)</td><td data-label="What for">Bluetooth headsets. On Android 11 and older it is called Bluetooth.</td></tr>
<?php if ($lean): ?>
            <tr><td>Run in the background</td><td data-label="What for">Asked once when you switch notifications on (battery optimisation off), so a join note can reach the app and a call goes on with the screen off. On some brands the app also points you to the Autostart switch in its app settings.</td></tr>
<?php else: ?>
            <tr><td>Run in the background</td><td data-label="What for">Asked once when you switch notifications on (battery optimisation off), so a join note can reach the app and a call goes on with the screen off. On some brands the app also offers to open their Autostart setting.</td></tr>
            <tr><td>Install unknown apps</td><td data-label="What for">To install its own updates. Android asks you each time.</td></tr>
<?php endif; ?>
            <tr><td>Foreground service, keep awake</td><td data-label="What for">While you are in a room, so the call goes on with the screen off.</td></tr>
            <tr><td>Internet, network state, audio settings</td><td data-label="What for">To connect, and to send the sound to a headset or the loudspeaker.</td></tr>
            <tr><td>Firebase messages</td><td data-label="What for">To receive join notes<?= $callsApp ? ' and (from 2.18) calls' : '' ?> through Google Firebase Cloud Messaging.</td></tr>
          </tbody>
        </table>
<?php if ($dashApp): ?>
        <p>Signed in as the owner, the app opens the owner dashboard inside itself since 2.17.1, in Android's own WebView and with the owner sign-in it already holds. It shows only this site's owner page; the page's other links open in your browser, and signing out there signs the app out as owner too. Logging out in the app's own menu is different: it leaves the owner sign-in in the WebView's cookie store on the phone, still valid, until it runs out (after 12 hours unless it was made with “Remember me”, which has no time limit) or until “Sign out on all devices” or a new owner password ends every owner sign-in.</p>
<?php endif; ?>
<?php if ($lean): ?>
        <p>Since 2.16 the app can't install apps: an update downloads in your browser (<a href="<?= $to('android-updates') ?>">Updates</a>). It also no longer looks for the phone makers' security apps on your phone, which up to 2.15 it did on a few brands only to open their Autostart page.</p>
<?php endif; ?>
        <p>The camera and screen-capture permissions that the LiveKit library would bring along are removed from the app<?= $lean ? ', and from 2.16 its screen-sharing service too' : '' ?>. It contains no analytics or advertising libraries, and Firebase's own analytics collection is switched off. From 2.9 it also contains RNNoise (BSD licence) for the Strong noise suppression, run on the phone; its licence notice is in the app.</p>

        <h3 id="android-google">Google and notifications <a class="anchor" href="<?= $to('android-google') ?>" aria-label="Link to this section">#</a></h3>
<?php if ($lazyFcm): ?>
<?php if ($callsApp): ?>
        <p>The app contains Google's Firebase messaging library. From version 2.7 it registers the phone with Google only while it needs to: from 2.18 that is while join notes are switched on, or while you are logged in with “Calls ring here” on, which it is unless you switch it off. When neither holds any more (both off, or logged out with join notes off), it deletes that registration. Versions 2.6 and older still register when the app starts, until they are updated. Join notes and calls reach the phone through Google in readable form, see <a href="<?= $to('notes') ?>">Join notifications</a> and <a href="<?= $to('calls') ?>">Contacts and calls</a>.</p>
<?php else: ?>
        <p>The app contains Google's Firebase messaging library. From version 2.7 it registers the phone with Google only when you switch notifications on, and switching them off deletes that registration. Versions 2.6 and older still register when the app starts, until they are updated. Join notes reach the phone through Google in readable form, see <a href="<?= $to('notes') ?>">Join notifications</a>.</p>
<?php endif; ?>
<?php else: ?>
        <p>The app contains Google's Firebase messaging library, which registers the phone with Google when the app starts, even if notifications stay off. Join notes reach the phone through Google in readable form, see <a href="<?= $to('notes') ?>">Join notifications</a>.</p>
<?php endif; ?>

        <h3 id="android-data">On the phone <a class="anchor" href="<?= $to('android-data') ?>" aria-label="Link to this section">#</a></h3>
        <p>In the app's own storage: a random device ID, your name, the room you chose last, the sound quality, noise suppression and volume, your login (with “Remember me”), the proof of your last join, your notification setting<?= $callsApp ? 's (from 2.18 also whether calls ring here, and, while you are logged in, the proof of your login for calls, kept like the login)' : '' ?> and, if you sign in as owner in the app, the owner's sign-in cookie<?= $dashApp ? ' (from 2.17.1, once the owner dashboard has been opened, also in the WebView\'s own cookie store, where logging out in the app leaves it)' : '' ?>. A private room's password is not stored. Android's backup is switched off for the app, so none of this goes into a cloud backup or onto a new phone.</p>

        <h3 id="android-updates">Updates <a class="anchor" href="<?= $to('android-updates') ?>" aria-label="Link to this section">#</a></h3>
<?php if ($lean): ?>
        <p>The app reads <code>download/version.json</code> on this server. When it lists a newer version, the app offers it; Update opens the download in your browser, and opening the downloaded file installs it, as on the first install. Android accepts it only when it carries the same signing key. Up to 2.15 the app downloaded the update itself, checked it against the SHA-256 listed there, and handed it to Android's installer.</p>
<?php else: ?>
        <p>The app reads <code>download/version.json</code> on this server. When it lists a newer version, the app downloads it, checks it against the SHA-256 listed there, and hands it to Android's installer, which asks you to confirm. Android accepts it only when it carries the same signing key.</p>
<?php endif; ?>

        <h3 id="android-verify">Check it yourself <a class="anchor" href="<?= $to('android-verify') ?>" aria-label="Link to this section">#</a></h3>
        <p>The file's SHA-256, to compare with the one under <a href="<?= $to('android-download') ?>">Download</a>:</p>
        <dl class="kv cmds">
          <dt>Linux</dt><dd><pre class="cmd"><code>sha256sum VoiceRoom.apk</code></pre></dd>
          <dt>macOS</dt><dd><pre class="cmd"><code>shasum -a 256 VoiceRoom.apk</code></pre></dd>
          <dt>Windows</dt><dd><pre class="cmd"><code>Get-FileHash VoiceRoom.apk -Algorithm SHA256</code></pre></dd>
        </dl>
        <p>The signing certificate, with <code>apksigner</code> from Android's SDK build tools. The line “Signer #1 certificate SHA-256 digest” must show the certificate SHA-256 under <a href="<?= $to('android-signature') ?>">Signature</a>.</p>
        <pre class="cmd"><code>apksigner verify --print-certs VoiceRoom.apk</code></pre>
        <div class="callout limit"><span class="label">Same server</span>Both values are published on this same server. They show that your copy is the one offered here and undamaged; they can't show that this server is honest. Note the certificate fingerprint: if it is ever different, don't install.</div>
      </section>

      <section id="windows" aria-labelledby="windows-h">
        <h2 id="windows-h">Windows app (EXE) <a class="anchor" href="<?= $to('windows') ?>" aria-label="Link to this section">#</a></h2>
        <p>A small program that opens this site in its own window, without browser tabs or an address bar.</p>

        <h3 id="windows-download">Download <a class="anchor" href="<?= $to('windows-download') ?>" aria-label="Link to this section">#</a></h3>
        <dl class="kv">
          <dt>Version</dt><dd><?= $exeName !== '' ? $e($exeName) . ' ' . $live : $unknown ?></dd>
          <dt>File</dt><dd><a href="/download/VoiceRoom.exe">VoiceRoom.exe</a><?= $mb($exe['size'] ?? null) !== '' ? ', ' . $mb($exe['size']) : '' ?></dd>
          <dt>SHA-256</dt><dd><?= $sha($exe['sha256'] ?? null) !== '' ? '<code class="hash">' . $sha($exe['sha256']) . '</code>' : $unknown ?></dd>
          <dt>Needs</dt><dd>Windows 10 or 11, 64-bit</dd>
        </dl>
        <p>From this site only. It is not code-signed, which is why Windows SmartScreen warns on the first start (More info, then Run anyway). There is no installer and it needs no administrator rights: it runs from where you saved it, as your user.</p>

        <h3 id="windows-what">What it does <a class="anchor" href="<?= $to('windows-what') ?>" aria-label="Link to this section">#</a></h3>
        <p>The window uses Microsoft's Edge WebView2 engine, which is part of Windows 10 and 11; without it the app falls back to Edge's or Chrome's app mode. It shows only voice.entrosana.com: other links, mail links and downloads open in your default browser or mail program. It grants the page's permission requests without asking each time; the site itself allows only the microphone, and its Permissions-Policy refuses camera, location and screen capture.</p>

        <h3 id="windows-tray">Tray and notifications <a class="anchor" href="<?= $to('windows-tray') ?>" aria-label="Link to this section">#</a></h3>
        <p>Closing the window keeps Voice Room in the notification area, after leaving the room if you are in it, so nobody stays in a room unseen. From there it shows a Windows notification when someone joins, with Voice Room's own short sound (from 2.5); while you are in the room it shows it without a sound, because the room page plays the sound itself. It hears of joins through a direct, encrypted stream from this server (TLS on port 50443); where that port is blocked, it asks the server at short intervals instead. For the icon's tooltip it also asks now and then who is in the main room. Both use the proof of your last join, valid for 90 days. Right-click the icon for Open, notifications on or off, Start with Windows and Quit.</p>

        <h3 id="windows-data">On the computer <a class="anchor" href="<?= $to('windows-data') ?>" aria-label="Link to this section">#</a></h3>
        <p>Everything it keeps is under <code>%LOCALAPPDATA%\VoiceRoom</code>: the window's own browser profile (the page's storage with device ID, name, login with “Remember me” and sound quality, and the microphone permission), the tray settings, and <code>tray.log</code>, a small log of the join notes it showed, written fresh at each start. “Start with Windows” is off until you tick it in the tray menu; it then adds an entry under your user's Run key in the registry.</p>

        <h3 id="windows-updates">Updates <a class="anchor" href="<?= $to('windows-updates') ?>" aria-label="Link to this section">#</a></h3>
        <p>Check for updates is in the tray menu and on the room page's “Get the app” line. The app reads <code>download/windows.json</code> on this server (version, size and SHA-256), downloads the new EXE, checks its size and SHA-256, swaps it in for the old one and restarts.</p>
        <div class="callout limit"><span class="label">Not signed</span>Because the app carries no code signature, this check catches a broken download, not a compromised server, and Windows can't vouch for the file either.</div>

        <h3 id="windows-verify">Check it yourself <a class="anchor" href="<?= $to('windows-verify') ?>" aria-label="Link to this section">#</a></h3>
        <p>In PowerShell, in the folder with the file. The hash it prints, in capitals, must match the SHA-256 under <a href="<?= $to('windows-download') ?>">Download</a>.</p>
        <pre class="cmd"><code>Get-FileHash .\VoiceRoom.exe -Algorithm SHA256</code></pre>
        <div class="callout limit"><span class="label">Same server</span>The hash is published on this same server: it shows that your copy is the one offered here and undamaged, not that this server is honest.</div>
      </section>
<?php if ($native): ?>

      <section id="native" aria-labelledby="native-h">
        <h2 id="native-h">Windows native app (EXE) <a class="anchor" href="<?= $to('native') ?>" aria-label="Link to this section">#</a></h2>
        <p>A second Windows app, offered beside the one above. It is a program of its own with no browser engine in it: it draws its window itself and talks to this site and to the media server directly, with LiveKit's library and WebRTC built in. The two apps can be used side by side.</p>

        <h3 id="native-download">Download <a class="anchor" href="<?= $to('native-download') ?>" aria-label="Link to this section">#</a></h3>
        <dl class="kv">
          <dt>Version</dt><dd><?= $e($natName) . ' ' . $live ?></dd>
          <dt>File</dt><dd><a href="/download/VoiceRoomNative.exe">VoiceRoomNative.exe</a><?= $mb($nat['size'] ?? null) !== '' ? ', ' . $mb($nat['size']) : '' ?></dd>
          <dt>SHA-256</dt><dd><?= $sha($nat['sha256'] ?? null) !== '' ? '<code class="hash">' . $sha($nat['sha256']) . '</code>' : $unknown ?></dd>
          <dt>Needs</dt><dd>Windows 10 or 11, 64-bit</dd>
        </dl>
        <p>From this site only. It is not code-signed, which is why Windows SmartScreen warns on the first start (More info, then Run anyway); a PC with Smart App Control switched on does not start it at all. There is no installer and it needs no administrator rights: it runs from where you saved it, as your user.</p>

        <h3 id="native-what">What it does <a class="anchor" href="<?= $to('native-what') ?>" aria-label="Link to this section">#</a></h3>
        <p>It talks to voice.entrosana.com (joining, rooms, login, the owner's dashboard) and to the media server this site names, and to nothing else. It uses the microphone and the loudspeakers; nothing in it asks for a camera or the screen. Its links (this page, entrosana.com, the mail address, and in the owner's dashboard LiveKit's console) open in your default browser or mail program. In end-to-end encrypted rooms it encrypts and decrypts on your computer, as the page and the Android app do.<?= $callsNative ? ' From 0.6.0 it has the address book and calls: <a href="' . $to('calls') . '">Contacts and calls</a>. ' . ($nat061 ? 'A call rings with a sound of its own and brings the window up: outside a room the ring repeats; in a room it sounds once every 7 seconds, like call waiting, while your microphone sends silence.' : 'A call rings with a sound of its own (outside a room; in a room one plop, while your microphone sends silence) and brings the window up.') : '' ?></p>

        <h3 id="native-tray">Tray and notifications <a class="anchor" href="<?= $to('native-tray') ?>" aria-label="Link to this section">#</a></h3>
        <p>As with the Windows app above, closing the window keeps it in the notification area, after leaving the room if you are in it. From there it shows a Windows notification when someone joins. It hears of joins through the same direct, encrypted stream from this server (TLS on port 50443); while that stream is down it asks the server every 30 seconds instead. Once a minute it asks who is in the room, for the icon's tooltip. Both use the proof of your last join. A click on the icon opens its menu: Open Voice Room, Notify me when someone joins, Start with Windows, Quit Voice Room.</p>

        <h3 id="native-data">On the computer <a class="anchor" href="<?= $to('native-data') ?>" aria-label="Link to this section">#</a></h3>
        <p>Everything it keeps is under <code>%LOCALAPPDATA%\VoiceRoomNative</code>: <code>settings.json</code> (device ID, name, room, microphone, noise suppression, volume and sound quality) and <code>account.json</code> (your login with “Remember me”, the owner's sign-in if you signed in as owner in the app, the proof of your last join and the notification switch<?= $callsNative ? ', and, from 0.6.0, the switch “Calls ring on this computer”' : '' ?>). Never a password. It also writes a log, <code>voiceroom-native-log.txt</code>, beside the program where that folder can be written, otherwise in that folder: what the app did (sound devices, rooms joined, errors), with no password, login, cookie or proof of a join in it. It grows by a few lines per call and isn't trimmed. “Start with Windows” is off until you tick it; it then adds an entry named <code>VoiceRoomNative</code> under your user's Run key in the registry.</p>

        <h3 id="native-updates">Updates <a class="anchor" href="<?= $to('native-updates') ?>" aria-label="Link to this section">#</a></h3>
<?php if ($nat066): ?>
        <p>From 0.6.6 it updates itself:</p>
        <ul class="plain">
          <li><strong>Looking.</strong> At the start and every six hours, never while you are in a room, it asks this server for <code>download/windows-native.json</code>. Nothing personal goes with it: the request names the app and its version.</li>
          <li><strong>Only on your click.</strong> When there is a newer version it says so and offers it. Nothing is downloaded before you click.</li>
          <li><strong>Only signed versions.</strong> It takes an update only if the version file is signed with Voice Room's own key (Ed25519), the version is newer than its own, and the downloaded file has exactly the signed size and SHA-256.</li>
          <li><strong>The key.</strong> Its private half is never on the server: it stays on the owner's own computer in an encrypted password store and is used only by the publish script. Someone who took over the server could hold updates back, but could neither hand out a program of their own nor pass off an older version as new.</li>
          <li><strong>In place.</strong> It replaces itself in its own folder: the running file is renamed aside, the new one put in its place and started, the old one removed. No administrator rights are needed; where Windows doesn't allow it, nothing is changed and the app says so.</li>
          <li><strong>Not a Windows signature.</strong> Windows still shows the app as coming from an unknown publisher, as before.</li>
        </ul>
        <p>The version, size, SHA-256 and that signature are in <code>download/windows-native.json</code> on this server. You can still download a version here yourself and put it in place of the old one.</p>
<?php else: ?>
        <p>It doesn't update itself: a newer version is downloaded here and put in place of the old one. Its version, size and SHA-256 are in <code>download/windows-native.json</code> on this server.</p>
<?php endif; ?>

        <h3 id="native-verify">Check it yourself <a class="anchor" href="<?= $to('native-verify') ?>" aria-label="Link to this section">#</a></h3>
        <p>In PowerShell, in the folder with the file. The hash it prints, in capitals, must match the SHA-256 under <a href="<?= $to('native-download') ?>">Download</a>.</p>
        <pre class="cmd"><code>Get-FileHash .\VoiceRoomNative.exe -Algorithm SHA256</code></pre>
        <div class="callout limit"><span class="label">Same server</span>The hash is published on this same server: it shows that your copy is the one offered here and undamaged, not that this server is honest.</div>
      </section>
<?php endif; ?>
<?php elseif ($p === 'operations'): ?>
      <section id="checks" aria-labelledby="checks-h">
        <h2 id="checks-h">Checks and alerts <a class="anchor" href="<?= $to('checks') ?>" aria-label="Link to this section">#</a></h2>
        <ul class="plain">
          <li><strong>Nothing secret on the web.</strong> Every day, and after updates of the site, an automatic check asks the site from outside for the files that hold logins, rooms, password hashes, keys and logs, and confirms that none can be fetched. On the server it checks that the folders holding them are open only to the hosting account, and that no such file sits in the public web folder. A finding goes to the owner by Telegram.</li>
          <li><strong>Owner sign-ins.</strong> Owner sign-ins, and every pause or reopening of owner sign-in with the password, reach the owner by Telegram within about 5 minutes, with time and IP address. The check reads the join log on from where it stopped last time; the daily removal of old IP addresses makes that log shorter, and lines written soon after can then be skipped, so one can be missed.</li>
          <li><strong>Is it up?</strong> Every 5 minutes the owner's own computer opens this site and the join stream on port 50443 from outside. When one doesn't answer twice in a row, the owner gets a Telegram message, and another when it answers again. (Since 23&nbsp;November&nbsp;2026.)</li>
          <li><strong>The server's own jobs.</strong> Every 10 minutes the same computer checks, reading only, that the jobs on the server still run: the one that counts the time spent in the rooms every minute, and the daily removal of IP addresses from the join log. When one of them stops, the owner gets a Telegram message, and another when it runs again. It also reports when the reserve media server had to be restarted while it carried the calls. (Since 23&nbsp;November&nbsp;2026.)</li>
          <li><strong>The free plan.</strong> LiveKit Cloud's free plan has a monthly limit of participant-minutes and data. At 80&nbsp;% and again at 95&nbsp;% of either, the owner gets a Telegram message, so the calls can be moved to the reserve server in time. (Since 23&nbsp;November&nbsp;2026.)</li>
          <li><strong>What there isn't.</strong> No security team, no independent security audit and no bug bounty.</li>
        </ul>
      </section>

      <section id="report" aria-labelledby="report-h">
        <h2 id="report-h">Found a security problem? <a class="anchor" href="<?= $to('report') ?>" aria-label="Link to this section">#</a></h2>
        <p>Please write to <a href="mailto:info@entrosana.com">info@entrosana.com</a>.</p>
      </section>

      <section id="history" aria-labelledby="history-h">
        <h2 id="history-h">Page history <a class="anchor" href="<?= $to('history') ?>" aria-label="Link to this section">#</a></h2>
        <dl class="kv history">
<?php if ($nat066): ?>
          <dt>25 Nov 2026</dt><dd>Windows native app 0.6.6: it updates itself, and takes only versions signed with Voice Room's key (Windows native app, Updates).</dd>
<?php endif; ?>
          <dt>24 Nov 2026</dt><dd>Voice Room moved from Metanet's shared web hosting in Zürich to a server of its own at Infomaniak in Switzerland: who runs it, how long the web server keeps its log, and where the logs of the media server and the join stream go (What is stored, Who runs what).</dd>
<?php if ($ownerCallsDash): ?>
          <dt>24 Nov 2026</dt><dd>Android app 2.18.1: the owner’s “Calls ring here” is at the top of the owner dashboard, no longer below the join card (Contacts and calls).</dd>
<?php endif; ?>
<?php if ($nat061): ?>
          <dt>24 Nov 2026</dt><dd>Windows native app 0.6.1: “Calls ring on this computer” is under “Name and password”, the owner’s at the top of the dashboard; in a room a call sounds once every 7 seconds while your microphone sends silence (Contacts and calls, Windows native app).</dd>
<?php endif; ?>
          <dt>24 Nov 2026</dt><dd>“Calls ring here” is where your account is changed: on the room page under “Name and password”, the owner’s on the owner page (Contacts and calls).</dd>
<?php if ($callsApp): ?>
          <dt>24 Nov 2026</dt><dd>Android app 2.18: contacts and calls, with a call screen over the lock screen. While you are logged in with calls on, which they are unless you switch them off, the phone is registered with Google Firebase for them (Android app, Contacts and calls).</dd>
<?php endif; ?>
          <dt>24 Nov 2026</dt><dd>Contacts and calls: an address book for accounts (both accept; the owner sees every account), calls from a room into it, how rings travel, the new way into a room with a password and what is kept (<a href="<?= $to('calls') ?>">Contacts and calls</a>, What is stored, Rooms, Who sees who is in a room, What the owner can do).</dd>
          <dt>23 Nov 2026</dt><dd>Re-checked against the code, and corrected where the page said more than is true: who can find unlisted rooms and who is in private rooms, what the proof of a join allows and on which devices, the IDs everyone in a room receives, look-alike names, how wrong names and passwords are answered and counted, the round counts the server accepts, when a password can still reach the server, and that the servers see who is talking (Overview, Protection, Access). Names in the join log for private rooms, what logging out leaves behind (notifications, the proof of a join, the Android dashboard's owner sign-in), missed owner sign-in alerts, how long logs and wrong tries are kept, the files missing under What is stored, the nightly backup, and the new checks of whether the site is up, of the server's own jobs and of the free plan (Data, Access, Apps, Operations).</dd>
<?php if ($native): ?>
          <dt>23 Nov 2026</dt><dd>Windows native app 0.5.0: a second Windows app, offered beside the first (Windows native app, Join notifications).</dd>
<?php endif; ?>
<?php if ($dashApp): ?>
          <dt>23 Nov 2026</dt><dd>Android app 2.17.1: the owner dashboard opens inside the app (Android app).</dd>
<?php endif; ?>
<?php if ($rawOff): ?>
          <dt>23 Nov 2026</dt><dd>Android app 2.17: with noise suppression Off it records the microphone without the phone's own call processing (Your voice).</dd>
<?php endif; ?>
<?php if ($lean): ?>
          <dt>23 Nov 2026</dt><dd>Android app 2.16: it no longer installs its own updates (they download in your browser), no longer looks for the phone makers' security apps, and leaves out the screen-sharing service of the LiveKit library (Android app).</dd>
<?php endif; ?>
          <dt>18 Nov 2026</dt><dd>Android app 2.14: the owner can mute and remove people from the app (Android app). It also closes a gap in end-to-end encrypted rooms: up to version 2.13 the app could send a moment of the microphone unencrypted when it started or restarted sending (Private rooms, Overview). The web page was tested the same way, in Chromium and Firefox, and sent nothing unencrypted (Private rooms).</dd>
          <dt>17 Nov 2026</dt><dd>Join notifications also reach the people already in that room (Join notifications). Noise suppression and volume, on the web and in the Android app 2.9 (Your voice, What is stored, Android app). Android app 2.10 and Windows app 2.5: join notes in your own room without a sound (Join notifications, Windows app). Later that day: the owner can also mute and remove people in a private room while the owner's account is in it (Private rooms, What the owner can do); the join and leave plop never goes out through your microphone (Join notifications); audio that can't be decrypted names the person (Private rooms).</dd>
          <dt>12 Nov 2026</dt><dd>Split into six pages: Overview, Protection, Access, Data, Apps and Operations. Same content.</dd>
          <dt>12 Nov 2026</dt><dd>Rebuilt with contents. New: who sees who is in a room, sections for the Android and Windows apps, checks and alerts, and under What is stored the wrong owner passwords and the backup. The room changes of that day: rooms listed or not, end-to-end encrypted owner rooms, and nobody can mute or remove the owner's account. Corrected: owner sign-in alerts take up to about 5 minutes; the SHA-256 step before bcrypt applies to passwords set on this site.</dd>
          <dt>11 Nov 2026</dt><dd>Rooms and private rooms with end-to-end encryption; IP addresses removed from the join log after 14 days; owner sign-in with the password pauses after 20 wrong tries in 24 hours.</dd>
          <dt>11 Nov 2026</dt><dd>First version.</dd>
        </dl>
      </section>
<?php endif; ?>

      <nav class="pager" aria-label="Previous and next page">
<?php if ($prev !== null): ?>
        <a class="prev" href="<?= $url($prev) ?>"><span>Previous</span><?= $e($pages[$prev][0]) ?></a>
<?php endif; ?>
<?php if ($next !== null): ?>
        <a class="next" href="<?= $url($next) ?>"><span>Next</span><?= $e($pages[$next][0]) ?></a>
<?php endif; ?>
      </nav>

      <footer class="doc-foot">
        <span>Checked against the running system on 12 November 2026; code and stored data re-checked on 23 November 2026</span>
        <a href="/">Back to the Voice Room</a>
      </footer>
    </main>
  </div>
</div>
<a class="totop" href="#contents">Contents</a>
</body>
</html>
