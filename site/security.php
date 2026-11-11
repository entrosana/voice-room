<?php
// voice.entrosana.com/security: what protects Voice Room, what it stores, who
// runs which part, and where its limits are (owner, 2026-11-11: «add a security
// disclaimer at the voice.entrosana.com that states the security protocol and
// server background honestly»). Every statement was checked on 2026-11-11
// against the code (data/lib.php, site/join.php, windows/, android/) and the
// live server (TLS versions and ciphers on 443 and 50443, DNS, headers, files
// in ~/voice-data). When one of those facts changes, change this page too.
// No scripts here. The live parts: which media server is active (voice-data/backend,
// read the way voice_backend() in lib.php reads it), and the Android version on offer
// (download/version.json): from 2.7 the app registers with Google only once
// notifications are on. Rooms and private rooms since 2026-11-11 (tested on the bench).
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

// Missing or unknown counts as metanet, as in voice_backend().
$cloud = trim((string)@file_get_contents(dirname(__DIR__) . '/voice-data/backend')) === 'cloud';
$v = function (string $f): string {
    return htmlspecialchars($f . '?v=' . (string)@filemtime(__DIR__ . '/' . $f), ENT_QUOTES);
};
// Android 2.7+ (download/version.json, written by android/publish.sh): no Firebase registration before notifications are on
$apk = json_decode((string)@file_get_contents(__DIR__ . '/download/version.json'), true);
$lazyFcm = is_array($apk) && version_compare((string)($apk['versionName'] ?? '0'), '2.7', '>=');
$lkPolicy = '<a href="https://livekit.com/legal/privacy-policy" target="_blank" rel="noopener noreferrer">LiveKit\'s privacy policy</a>';
?><!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
<meta name="robots" content="noindex,nofollow">
<meta name="color-scheme" content="dark">
<meta name="theme-color" content="#1b1e24">
<title>Security and data · Voice Room</title>
<link rel="icon" href="favicon.svg" type="image/svg+xml">
<link rel="stylesheet" href="<?= $v('style.css') ?>">
<link rel="stylesheet" href="<?= $v('security.css') ?>">
</head>
<body>
<main class="shell sec">
  <header class="brand">
    <a class="mark" href="/" aria-label="Voice Room">
      <svg viewBox="0 0 64 64" fill="none" stroke="currentColor" stroke-linecap="round" aria-hidden="true"><path d="M38.53 5.80A27 27 0 0 1 57.95 39.44M51.42 50.76A27 27 0 0 1 12.58 50.76M6.05 39.44A27 27 0 0 1 25.47 5.80" stroke-width="2.2" opacity=".7"/><path d="M34.83 17.78L35.44 14.72M29.17 17.78L28.56 14.72M40.06 19.94L42.77 15.88M23.94 19.94L21.23 15.88M44.06 23.94L49.33 20.42M19.94 23.94L14.67 20.42M46.22 29.17L53.49 27.73M17.78 29.17L10.51 27.73M46.22 34.83L50.38 35.66M17.78 34.83L13.62 35.66M44.06 40.06L47.77 42.54M19.94 40.06L16.23 42.54M40.06 44.06L41.81 46.69M23.94 44.06L22.19 46.69M34.83 46.22L35.61 50.15M29.17 46.22L28.39 50.15" stroke-width="2.4"/><circle cx="32" cy="32" r="7.5" fill="currentColor" stroke="none"/></svg>
    </a>
    <div>
      <p class="sub">Voice Room</p>
      <h1>Security and data</h1>
    </div>
  </header>
  <p class="lead">What protects your voice, what is stored, who runs which part, and where the limits are. Checked against the running system on 11&nbsp;November&nbsp;2026.</p>

  <section class="card" aria-labelledby="glance">
    <h2 id="glance" class="h2">At a glance</h2>
    <h3 class="side ok">What protects you</h3>
    <ul class="points ok">
      <li>Every connection is encrypted: TLS 1.2 or 1.3 for the site, DTLS-SRTP for the audio.</li>
      <li>Nothing is recorded. Voice Room has no recording function and stores no audio.</li>
      <li>No trackers, ads, analytics or code from other sites.</li>
      <li>Passwords are kept only as hashes, and guessing is cut off after 8 wrong tries in 15 minutes.</li>
      <li>Private rooms are end-to-end encrypted: without the room's password nobody can hear them, not the owner and not the servers.</li>
    </ul>
    <h3 class="side no">Where the limits are</h3>
    <ul class="points no">
      <li>The main room and the owner's rooms are not end-to-end encrypted: whoever runs the audio server could technically listen there.</li>
      <li>The general login uses shared passwords, one per room. A name typed there only has to be free (no individual login's, nobody else's in that room); it is not proof of who someone is.</li>
      <li>A room the owner leaves without a password is open: anyone who finds the page can join it, under any name.</li>
      <li>Every join and login attempt is logged with time, IP address and name (for private rooms without the name). The IP address is removed after 14 days.</li>
      <li>The page and the apps come from this server, so even in a private room you trust the code as it is delivered.</li>
      <li>A small private service: no security team, no independent audit.</li>
    </ul>
  </section>

  <section class="card" aria-labelledby="travel">
    <h2 id="travel" class="h2">How your voice travels</h2>
    <ul class="facts">
      <li><span class="k">The page and your logins</span> HTTPS only, with TLS 1.2 or 1.3. Older versions are refused, and every accepted cipher has forward secrecy (ECDHE). The certificate is from Let's Encrypt, and browsers are told to use HTTPS for a year (HSTS). The address points straight at the hosting server, with no CDN or proxy in between.</li>
      <li><span class="k">Your voice</span> Your device opens an encrypted connection (WebSocket over TLS) to the media server and sends your audio with DTLS-SRTP, the encryption WebRTC requires. It can't be switched off.</li>
      <li><span class="k">Not end-to-end, except private rooms</span> In the main room and the owner's rooms, the media server receives each voice, decrypts it and encrypts it again for every listener. That is how a server-based voice room works. It means the media server, and anyone who controls it, can technically access the audio there. Private rooms add end-to-end encryption, below.</li>
      <li><span class="k">Private rooms: end-to-end</span> Each individual login can have one private room with its own password. Your device turns that password into two separate values (PBKDF2-SHA-256 with 310,000 rounds and a random salt, then HMAC): a proof for this server, which keeps only a SHA-256 hash of it, and the key that LiveKit's end-to-end encryption (AES-GCM) applies to every audio frame before it leaves your device. The password and the key are never sent. The servers only pass encrypted frames along. Tested on 11&nbsp;November&nbsp;2026 with this code on a test server: a client connected with the server's own keys but without the password got no usable audio.</li>
      <li><span class="k">Limits of private rooms</span> The page and the apps come from this server: a changed page could capture the password as you type it, so you still trust the code as delivered. Whoever holds the encrypted audio or the stored hash could try guesses offline, so a short or common password can be found; choose a long one. The servers still see who connects to a private room and when (names, IP addresses), only not what is said. A new password disconnects everyone in the room.</li>
      <li><span class="k">Your IP address</span> Other participants never connect to you directly, only to the media server, so they don't see your IP address. The servers do.</li>
      <li><span class="k">The ticket to join</span> Joining uses a ticket that is valid for 10 minutes, for one room and for a microphone only: no camera, no screen sharing, no messages. Each room holds 12 people at most.</li>
    </ul>
  </section>

  <section class="card" aria-labelledby="who">
    <h2 id="who" class="h2">Who runs what</h2>
    <ul class="facts">
      <li><span class="k">Website, logins, stored data</span> Metanet AG, a hosting company in Zürich, Switzerland. A shared web hosting server in a Swiss data center (Linux, Plesk, nginx and Apache, PHP), on the same hosting account as entrosana.com. Metanet maintains the machine and its system software; the owner maintains Voice Room's code and settings.</li>
<?php if ($cloud): ?>
      <li><span class="k">Audio, right now</span> LiveKit Cloud, run by LiveKit, Inc. in San Francisco, USA, on its free plan. LiveKit connects you to its data center closest to you; this plan can't fix a region. LiveKit processes personal data in the USA and is certified under the Swiss-U.S. Data Privacy Framework (<?= $lkPolicy ?>).</li>
      <li><span class="k">Audio, on standby</span> Voice Room's own LiveKit server (open source) on the same Metanet machine. If the owner switches to it, the audio stays on that server in Switzerland.</li>
<?php else: ?>
      <li><span class="k">Audio, right now</span> Voice Room's own LiveKit server (open source) on the same Metanet machine in Switzerland, on ports 50443 (TLS) and 50742. The audio stays on that server.</li>
      <li><span class="k">Audio, on standby</span> LiveKit Cloud, run by LiveKit, Inc. in San Francisco, USA. If the owner switches to it, the audio goes through LiveKit's data centers (<?= $lkPolicy ?>).</li>
<?php endif; ?>
      <li><span class="k">Notifications</span> Your browser's push service (Google, Mozilla, Apple or Microsoft, depending on the browser). For the Android app Google Firebase Cloud Messaging, for the Windows app this server directly.</li>
      <li><span class="k">Domain name</span> DNS at Cloudflare, and only DNS: your traffic does not pass through Cloudflare.</li>
      <li><span class="k">Everything else</span> The page loads nothing from other sites: no trackers, ads, analytics, fonts or scripts from third parties. Its security policy (CSP) lets it talk only to this server and the audio service.</li>
      <li><span class="k">Run by</span> The room's owner, for entrosana, as a small private service. There is no dedicated security team, no independent security audit and no bug bounty.</li>
    </ul>
  </section>

  <section class="card" aria-labelledby="in">
    <h2 id="in" class="h2">Getting in</h2>
    <ul class="facts">
      <li><span class="k">General login</span> One shared password per room: the main room's, or a room's own password. Anyone who has it can join that room under a name of their choice, as long as no individual login has that name and nobody else in that room uses it. Beyond that names are not checked: a guest is not necessarily who their name says. If a password gets out, others can join until the owner changes it.</li>
      <li><span class="k">Individual login</span> The owner gives you a personal link. It works once, to choose your own password; after that you log in with your name and password. Names are unique, also against the owner's username, and no guest can use one. There is no minimum length or other password rule, so the strength is up to you.</li>
      <li><span class="k">Rooms</span> Besides the main room, the owner can open rooms. A room with its own password needs that password from everyone but the owner; a room without one is open, and anyone who opens the page can join it under any name. A private room needs its password from everyone, the owner included, and this server only ever sees the proof made from it.</li>
      <li><span class="k">Staying logged in</span> Each login is a random device token with no expiry. With “Remember me” it stays in this browser's storage, otherwise it ends when you close the tab or app. Anyone who can use this device and browser can use it too. Log out ends it on the server, and a new password logs out your other devices.</li>
      <li><span class="k">Guessing</span> After 8 wrong passwords within 15 minutes, that address is blocked for up to 15 minutes. This covers the room password, individual logins and the owner's sign-in.</li>
      <li><span class="k">How passwords are kept</span> The room passwords and your own password are stored only as bcrypt hashes (run through SHA-256 first, so every character counts). Personal links, device logins, the owner link and the proofs for private rooms are stored only as SHA-256 hashes. No password is kept in plain text on the server, and a private room's password never reaches it at all.</li>
      <li><span class="k">Owner sign-in</span> A separate owner password or owner link. Only the owner gets a cookie: signed, sent over HTTPS only, hidden from scripts (HttpOnly) and not sent with requests from other sites (SameSite=Strict). With “Remember me” it has no time limit.</li>
    </ul>
  </section>

  <section class="card" aria-labelledby="owner">
    <h2 id="owner" class="h2">What the owner can do</h2>
    <ul class="points plain">
      <li>See who is in the main room and in the owner's rooms, mute anyone there and remove anyone there.</li>
      <li>Switch someone's microphone back on only after muting it, and only while that mute stands. If you muted yourself, only you can unmute.</li>
      <li>Read the join log (time, IP address and name of every join and login attempt; for private rooms time and IP address only; IP addresses only for the last 14 days), see when each person was last in, how long people spent in the rooms, and who has notifications on.</li>
      <li>Create, rename, close and delete rooms and set their passwords, change the main room password, create and revoke individual logins, and choose the media server.</li>
      <li>See that a private room exists, whose it is and how many are in it, and delete it (everyone in it is disconnected). Not enter it or hear it without its password.</li>
    </ul>
    <p class="note">These limits are built into this site's code. The owner also holds the keys to the server and the audio service. With them, someone could technically change the code, or listen to the main room and the owner's rooms without showing up. In a private room those keys only let someone connect and see who is there, not hear anything; hearing it would take the password, for example by changing the page to capture it. Voice Room has no such function, but using it means trusting its owner.</p>
  </section>

  <section class="card" aria-labelledby="stored">
    <h2 id="stored" class="h2">What is stored</h2>
    <dl class="rows">
      <div>
        <dt>Join log</dt>
        <dd>Time, IP address and name of every join and login attempt, successful or not, plus the owner's actions. For private rooms only the time, the IP address and the room, no name. On the Metanet server.<span class="kept">Kept: IP addresses for 14 days, then they are removed from the log (checked once a day). Names and times have no fixed date: the log is rotated by size, so the latest 1 to 2&nbsp;MB stay.</span></dd>
      </div>
      <div>
        <dt>Individual logins</dt>
        <dd>Your name, your password hash, hashes of your device logins, and when you were last in.<span class="kept">Kept: while you have the login. If the owner revokes it, your name and dates stay on record, without the password hash or logins.</span></dd>
      </div>
      <div>
        <dt>Rooms</dt>
        <dd>Each room's name, password hash and whether it is open. For a private room: whose it is, a random salt, the number of rounds and the SHA-256 hash of its proof; no password, no key.<span class="kept">Kept: until the room is deleted. A private room also goes when its owner's login is revoked.</span></dd>
      </div>
      <div>
        <dt>Time in the room</dt>
        <dd>Per month, each name and its minutes in the main room and the owner's rooms, counted once a minute. Private rooms count toward the monthly total without names.<span class="kept">Kept: monthly files, not deleted automatically.</span></dd>
      </div>
      <div>
        <dt>Notifications</dt>
        <dd>Your browser's push address and keys, or the Android app's Firebase token, with your device ID. Also the names and times of the last 50 joins (main room and the owner's rooms).<span class="kept">Kept: until you switch notifications off or the push service reports the device gone. Joins: the last 50.</span></dd>
      </div>
      <div>
        <dt>Wrong passwords</dt>
        <dd>A hash of your address, with the times of the failed tries.<span class="kept">Kept: 15 minutes.</span></dd>
      </div>
      <div>
        <dt>Web server log</dt>
        <dd>IP address, time, page and browser of every request, as on any web host.<span class="kept">Kept: under Metanet's standard log rotation.</span></dd>
      </div>
      <div>
        <dt>Media server</dt>
        <dd>LiveKit Cloud<?= $cloud ? ' (in use now)' : ' (when in use)' ?> sees your IP address, your name and connection data, and keeps its records under <?= $lkPolicy ?>. Voice Room's own server<?= $cloud ? ' (when in use)' : ' (in use now)' ?> writes a technical log with names and connection details.<span class="kept">Kept: LiveKit per its policy. Own server: rotated at 20&nbsp;MB.</span></dd>
      </div>
      <div>
        <dt>On your device</dt>
        <dd>A random device ID, your name, the room you chose last, microphone choice and quality, your login token (with “Remember me”), the join proof for notifications and your notification setting, in the browser's storage or the app's settings. The Windows app also keeps a small log of the join notes it showed. No cookies, except the owner's sign-in.<span class="kept">Kept: until you clear the browser's or app's data. Logging out removes the login token.</span></dd>
      </div>
      <div>
        <dt>Not stored</dt>
        <dd>No audio, no recordings, no chat (there is none), no passwords in plain text.</dd>
      </div>
    </dl>
  </section>

  <section class="card" aria-labelledby="notes">
    <h2 id="notes" class="h2">Join notifications</h2>
    <ul class="facts">
      <li><span class="k">In the browser</span> Web Push. The message is encrypted for your device (RFC 8291) and signed by this server (VAPID). Your browser's push service (Google, Mozilla, Apple or Microsoft) delivers it without being able to read it, but it sees that and when a message goes to your device.</li>
      <li><span class="k">Android app</span> Google Firebase Cloud Messaging. Not end-to-end encrypted: Google handles the text (a name followed by “Joined”, and the room's name for rooms other than the main one) in readable form.</li>
      <li><span class="k">Windows app</span> A direct, encrypted stream from this server (TLS on port 50443). No other service is involved.</li>
      <li><span class="k">Which joins</span> Joins to the main room and the owner's rooms go to everyone who has notifications on (with the room's name, except for the main room). A join to a private room goes only to that room's owner, and to nobody else. That note carries the joiner's name, which on Android passes through Google like every other note.</li>
    </ul>
  </section>

  <section class="card" aria-labelledby="apps">
    <h2 id="apps" class="h2">The apps</h2>
    <ul class="facts">
      <li><span class="k">Android</span> Downloaded from this site, not from Google Play, so Google does not review it. It is signed with Voice Room's own key: in-app updates are checked against a SHA-256 hash, and Android only installs an update signed with the same key. It asks for the microphone, notifications, Bluetooth (for headsets) and permission to install its own updates, and keeps the phone awake while you are in the room. With notifications on, it also asks once to always run in the background (Android's battery optimisation off), so a join notification can wake it; on some brands it offers to open their Autostart setting. <?php if ($lazyFcm): ?>It contains Google's Firebase messaging library, which registers the phone with Google only when you switch notifications on; switching them off deletes that registration. Versions 2.6 and older still register when the app starts, until they are updated.<?php else: ?>It contains Google's Firebase messaging library, which registers the phone with Google when the app starts, even if notifications stay off.<?php endif; ?> No analytics or advertising libraries.</li>
      <li><span class="k">Windows</span> Downloaded from this site and not code-signed, which is why Windows SmartScreen warns on the first start. It shows only voice.entrosana.com, in Microsoft's Edge WebView2, and lets that page use the microphone without asking each time. Updates are checked against a size and SHA-256 hash published on this same server: that catches a broken download, not a compromised server.</li>
    </ul>
  </section>

  <section class="card" aria-labelledby="report">
    <h2 id="report" class="h2">Found a security problem?</h2>
    <p>Please write to <a href="mailto:info@entrosana.com">info@entrosana.com</a>.</p>
  </section>

  <p class="stamp">Checked against the running system on 11 November 2026 · <a href="/">Back to the Voice Room</a></p>
</main>
</body>
</html>
