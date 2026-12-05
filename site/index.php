<?php
// voice.entrosana.com: the room page. PHP only so the security headers are
// set no matter whether Plesk's nginx or Apache ends up serving it.
declare(strict_types=1);

header('Content-Type: text/html; charset=utf-8');
// The join stream (wss-front.mjs /events): an open page, logged in, hears its calls there (CALLS.md,
// 2026-11-24), also without notification permission. Live it is on the signaling port; a test bench names
// its own with the environment variable VR_STREAM, and only then is another address added to connect-src.
$stream = (string)(getenv('VR_STREAM') ?: 'https://voice.entrosana.com:50443/events');
$streamSrc = preg_match('#^https?://[A-Za-z0-9.:-]+#', $stream, $sm) && $sm[0] !== 'https://voice.entrosana.com:50443' ? ' ' . $sm[0] : '';
// 'wasm-unsafe-eval': lets the page compile WebAssembly, for the "Strong" noise
// suppression (RNNoise, app.js; 2026-11-17). It allows no JavaScript eval.
header("Content-Security-Policy: default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self' data:; font-src 'self'; "
    . "connect-src 'self' wss://voice.entrosana.com:50443 https://voice.entrosana.com:50443 wss://*.livekit.cloud https://*.livekit.cloud$streamSrc; "
    . "media-src 'self' blob: mediastream:; manifest-src 'self'; worker-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'");
header('Referrer-Policy: no-referrer');
header('X-Content-Type-Options: nosniff');
header('Permissions-Policy: microphone=(self), camera=(), geolocation=(), display-capture=()');
header('Cross-Origin-Opener-Policy: same-origin');
header('Strict-Transport-Security: max-age=31536000');
header('X-Robots-Tag: noindex, nofollow');
header('Cache-Control: no-cache');

$v = function (string $f): string {
    return htmlspecialchars($f . '?v=' . (string)@filemtime(__DIR__ . '/' . $f), ENT_QUOTES);
};
// The apps' current versions, from the manifests their publish scripts write
// (download/version.json: Android, download/windows.json: Windows,
// download/windows-native.json: the native Windows app, offered only while that
// file is there). The ?v= in
// the links means no cache hands out an older file under the same name.
$appVersion = function (string $file, string $key): string {
    $j = json_decode((string)@file_get_contents(__DIR__ . '/download/' . $file), true);
    $ver = is_array($j) ? (string)($j[$key] ?? '') : '';
    return preg_match('/^[0-9]+(\.[0-9]+){0,3}$/', $ver) ? $ver : '';
};
$dl = function (string $file, string $label, string $ver): string {
    $href = 'download/' . $file . ($ver !== '' ? '?v=' . $ver : '');
    return '<a href="' . htmlspecialchars($href, ENT_QUOTES) . '" download>'
        . htmlspecialchars($label . ($ver !== '' ? ' ' . $ver : ''), ENT_QUOTES) . '</a>';
};
?><!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
<meta name="robots" content="noindex,nofollow">
<meta name="color-scheme" content="dark">
<meta name="theme-color" content="#1b1e24">
<title>Voice Room</title>
<link rel="icon" href="favicon.svg" type="image/svg+xml">
<link rel="manifest" href="manifest.webmanifest">
<link rel="apple-touch-icon" href="apple-touch-icon.png">
<meta name="apple-mobile-web-app-capable" content="yes">
<meta name="mobile-web-app-capable" content="yes">
<meta name="apple-mobile-web-app-title" content="Voice Room">
<meta name="apple-mobile-web-app-status-bar-style" content="black">
<meta name="vr-stream" content="<?= htmlspecialchars($stream, ENT_QUOTES) ?>">
<link rel="stylesheet" href="<?= $v('style.css') ?>">
</head>
<body>
<!-- a call ringing for you (CALLS.md, 2026-11-24): over whatever is open; app.js rings -->
<div id="rings" class="rings" role="region" aria-label="Calls" aria-live="assertive"></div>
<main class="shell">
  <div class="topbar">
    <div class="acct">
      <button id="acctBtn" type="button" class="acct-btn" aria-haspopup="true" aria-expanded="false">Individual login</button>
      <div id="acctMenu" class="acct-menu" hidden>
        <a id="ownerLink" href="owner" hidden>Owner dashboard</a>
        <button id="contactsBtn" type="button" hidden>Contacts</button>
        <button id="privBtn" type="button" hidden>Your private room</button>
        <button id="accountBtn" type="button">Name and password</button>
        <button id="logoutBtn" type="button">Log out</button>
      </div>
    </div>
  </div>
  <header class="brand">
    <span class="mark" aria-hidden="true">
      <svg viewBox="0 0 64 64" fill="none" stroke="currentColor" stroke-linecap="round"><path id="ringOuter" d="M38.24 2.66A30 30 0 0 1 60.53 41.27M54.29 52.07A30 30 0 0 1 9.71 52.07M3.47 41.27A30 30 0 0 1 25.76 2.66" stroke-width="1.3" opacity=".6"/><path id="ringBars" d="M33.32 13.55L33.46 11.62M30.68 13.55L30.54 11.62M35.93 13.92L36.56 11.05M28.07 13.92L27.44 11.05M38.47 14.67L39.84 10.97M25.53 14.67L24.16 10.97M40.87 15.76L43.22 11.44M23.13 15.76L20.78 11.44M43.09 17.19L44.99 14.65M20.91 17.19L19.01 14.65M45.08 18.92L47.74 16.26M18.92 18.92L16.26 16.26M46.81 20.91L49.29 19.06M17.19 20.91L14.71 19.06M48.24 23.13L53.75 20.13M15.76 23.13L10.25 20.13M49.33 25.53L55.16 23.36M14.67 25.53L8.84 23.36M50.08 28.07L55.84 26.81M13.92 28.07L8.16 26.81M50.45 30.68L55.78 30.30M13.55 30.68L8.22 30.30M50.45 33.32L52.56 33.47M13.55 33.32L11.44 33.47M50.08 35.93L55.91 37.20M13.92 35.93L8.09 37.20M49.33 38.47L53.84 40.14M14.67 38.47L10.16 40.14M48.24 40.87L54.17 44.11M15.76 40.87L9.83 44.11M46.81 43.09L50.82 46.09M17.19 43.09L13.18 46.09M45.08 45.08L47.62 47.62M18.92 45.08L16.38 47.62M43.09 46.81L45.25 49.70M20.91 46.81L18.75 49.70M40.87 48.24L42.42 51.08M23.13 48.24L21.58 51.08M38.47 49.33L40.04 53.55M25.53 49.33L23.96 53.55M35.93 50.08L36.51 52.72M28.07 50.08L27.49 52.72M33.32 50.45L33.48 52.65M30.68 50.45L30.52 52.65" stroke-width="1.6"/><circle cx="32" cy="32" r="15.5" stroke-width="1.5"/><circle cx="32" cy="32" r="11.5" stroke-width=".8" stroke-dasharray="2 2.2" opacity=".45"/><circle id="ringHalo" cx="32" cy="32" r="8.5" fill="currentColor" stroke="none" opacity=".18"/><circle id="ringCore" cx="32" cy="32" r="6.5" fill="currentColor" stroke="none"/></svg>
    </span>
    <div>
      <p id="roomSub" class="sub">Private · password protected</p>
      <h1>Voice Room</h1>
    </div>
  </header>

  <section id="join" class="card" aria-labelledby="joinTitle">
    <h2 id="joinTitle" class="h2">General login</h2>
    <form id="joinForm" autocomplete="on" novalidate>
      <div id="keyFields" hidden>
        <p class="as">Joining as <strong id="keyName">you</strong></p>
      </div>
      <!-- which room (several since 2026-11-11; app.js renderRooms); hidden while the main room is the only one -->
      <div id="roomRow" class="roomrow" hidden>
        <span id="roomLbl" class="flabel">Room</span>
        <!-- our own drop-down (2026-11-12), so its colours and content stay readable: app.js renderRooms -->
        <div class="rsel">
          <button id="roomBtn" type="button" class="rsel-btn" aria-haspopup="listbox" aria-expanded="false" aria-controls="roomList" aria-labelledby="roomLbl roomBtn">
            <span class="rsel-txt"><span id="roomBtnName" class="rname"></span><span id="roomBtnMeta" class="rmeta" hidden></span></span>
            <span id="roomBtnBadges" class="rbadges"></span>
            <svg class="rsel-chev" viewBox="0 0 12 8" aria-hidden="true"><path d="M1 1.5l5 5 5-5"/></svg>
          </button>
          <ul id="roomList" class="rsel-pop" role="listbox" aria-labelledby="roomLbl" tabindex="-1" hidden></ul>
        </div>
        <p id="roomNote" class="rnote" hidden></p>
        <button id="roomLinkBtn" type="button" class="linkbtn copylink" hidden>Copy link to this room</button>
      </div>
      <div id="pwFields">
        <label for="name">Your name</label>
        <input id="name" name="username" autocomplete="nickname" maxlength="32" autocapitalize="words" spellcheck="false" required>
        <div id="guestPwRow">
          <label for="password">Room password</label>
          <input id="password" name="password" type="password" autocomplete="current-password" required>
        </div>
      </div>
      <!-- logged in: only a room with its own password (or a private room) asks -->
      <div id="roomPwFields" hidden>
        <label for="roomPw">Room password</label>
        <input id="roomPw" type="password" autocomplete="off">
      </div>
      <p id="micWarn" class="msg err" role="status" hidden></p>
      <button id="joinBtn" type="submit" class="primary">
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 15a3 3 0 0 0 3-3V6a3 3 0 1 0-6 0v6a3 3 0 0 0 3 3Zm5-3a5 5 0 0 1-10 0H5a7 7 0 0 0 6 6.93V21h2v-2.07A7 7 0 0 0 19 12h-2Z"/></svg>
        <span>Join</span>
      </button>
      <p id="joinMsg" class="msg" role="alert" aria-live="polite"></p>
    </form>
    <div class="install">
      <button id="installBtn" type="button" class="ctl small" hidden>Install the app</button>
      <p id="iosHint" class="hint" hidden>Install on iPhone: tap Share, then “Add to Home Screen”.</p>
      <p class="getapp">Get the app: <?= $dl('VoiceRoom.apk', 'Android', $appVersion('version.json', 'versionName')) ?> · <?= $dl('VoiceRoom.exe', 'Windows', $appVersion('windows.json', 'version')) ?><?php $native = $appVersion('windows-native.json', 'version'); if ($native !== ''): ?>&nbsp;· <?= $dl('VoiceRoomNative.exe', 'Windows native', $native) ?><?php endif; ?></p>
    </div>
  </section>

  <section id="login" class="card" aria-labelledby="loginTitle" hidden>
    <h2 id="loginTitle" class="h2">Individual login</h2>
    <form id="loginForm" novalidate>
      <label for="loginName">Name</label>
      <input id="loginName" name="username" autocomplete="username" maxlength="100" autocapitalize="off" spellcheck="false" required>
      <label for="loginPw">Password</label>
      <input id="loginPw" name="password" type="password" autocomplete="current-password" required>
      <label class="check"><input id="remember" type="checkbox" checked> Remember me on this device</label>
      <button class="primary" type="submit">Log in</button>
      <p id="loginMsg" class="msg" role="alert" aria-live="polite"></p>
      <p class="occ first">First time with a personal link? Open it to choose your password. Want an individual login, or forgot your password? Contact <a href="mailto:info@entrosana.com">info@entrosana.com</a>.</p>
      <button id="loginCancel" type="button" class="linkbtn">Cancel</button>
    </form>
  </section>

  <section id="setup" class="card" aria-labelledby="setupTitle" hidden>
    <h2 id="setupTitle" class="h2">Choose your password</h2>
    <p class="occ">Hi <strong id="setupName">there</strong>. With your name and this password you can log in on any device. It doesn't expire: it stays valid until the owner removes you.</p>
    <form id="setupForm" novalidate>
      <label for="setupUser">Your name (you can change it)</label>
      <input id="setupUser" name="username" autocomplete="username" maxlength="32" autocapitalize="words" spellcheck="false" required>
      <label for="newPw">Your password (any length, any characters)</label>
      <input id="newPw" name="new-password" type="password" autocomplete="new-password" required>
      <label for="newPw2">The same password again</label>
      <input id="newPw2" type="password" autocomplete="new-password" required>
      <label class="check"><input id="setupRemember" type="checkbox" checked> Remember me on this device</label>
      <button class="primary" type="submit">Save password</button>
      <p id="setupMsg" class="msg" role="alert" aria-live="polite"></p>
      <button id="setupCancel" type="button" class="linkbtn">Not now</button>
    </form>
  </section>

  <section id="account" class="card" aria-labelledby="accountTitle" hidden>
    <h2 id="accountTitle" class="h2">Name and password</h2>
    <form id="accountForm" novalidate>
      <label for="accName">Name</label>
      <input id="accName" name="username" autocomplete="username" maxlength="32" autocapitalize="words" spellcheck="false" required>
      <label for="accPw">Current password</label>
      <input id="accPw" name="password" type="password" autocomplete="current-password" required>
      <label for="accNew">New password (leave empty to keep yours)</label>
      <input id="accNew" type="password" autocomplete="new-password">
      <label for="accNew2">The same new password again</label>
      <input id="accNew2" type="password" autocomplete="new-password">
      <p class="occ">A new password logs you out on your other devices; log in there with the new one.</p>
      <button class="primary" type="submit">Save</button>
      <p id="accountMsg" class="msg" role="alert" aria-live="polite"></p>
      <!-- "Calls ring here" for this device, for an individual login (CALLS.md; owner 2026-11-24: «Locate it where indi
           accounts have their settings of profile management», «I said the switch should be only on the page where
           account is modified»). It acts at once, apart from Save. The owner's is on the owner page (switch.php). -->
      <div id="callsBox" class="callsbox" hidden>
        <p class="callshead">On this device</p>
        <div id="callsRow" class="quality callsrow">
          <span id="cLabel" class="qlabel">Calls ring here</span>
          <button id="callsBtn" type="button" class="switch" role="switch" aria-checked="false" aria-labelledby="cLabel"><span></span></button>
          <span id="cInfo" class="qinfo" aria-live="polite"></span>
          <button id="callsAllow" type="button" class="linkbtn copylink" hidden>Allow notifications</button>
        </div>
      </div>
      <button id="accountCancel" type="button" class="linkbtn">Cancel</button>
    </form>
  </section>

  <section id="private" class="card" aria-labelledby="privTitle" hidden>
    <h2 id="privTitle" class="h2">Your private room</h2>
    <p class="occ">With a password, only people who have it can hear your room, the owner included: the password never leaves your device, and the audio is end-to-end encrypted. Without one, your room is open: anyone with its link can join, and it is not encrypted. Send the link (and the password) to whoever you want in it.</p>
    <p id="privState" class="as" hidden></p>
    <div id="privHave" hidden>
      <label for="privLink">Link to your room</label>
      <input id="privLink" class="link" type="text" readonly>
      <div class="btnrow">
        <button id="privCopy" type="button" class="ctl small">Copy link</button>
        <button id="privShare" type="button" class="ctl small" hidden>Share</button>
      </div>
      <button id="privListBtn" type="button" class="linkbtn copylink">Show it in the room list</button>
    </div>
    <form id="privNameForm" class="pname-form" novalidate hidden>
      <label for="privName">Name of your room (in the room list and its link; empty: your name's room)</label>
      <input id="privName" maxlength="32" autocomplete="off" autocapitalize="words" spellcheck="false">
      <button id="privNameSave" type="submit" class="ctl small">Save name</button>
    </form>
    <form id="privForm" novalidate>
      <label id="privPwLabel" for="privPw">Password for your room (empty: an open room)</label>
      <input id="privPw" type="password" autocomplete="new-password" required>
      <label for="privPw2">The same password again</label>
      <input id="privPw2" type="password" autocomplete="new-password" required>
      <p class="occ">A password nobody can guess is the only lock on this room.<span id="privWarn" hidden> Saving a change disconnects everyone in it; they join again.</span></p>
      <label id="privListedRow" class="check"><input id="privListed" type="checkbox"> Show it in the room list for everyone (unticked: only people with its link find it)</label>
      <button id="privSave" class="primary" type="submit">Create private room</button>
      <p id="privMsg" class="msg" role="alert" aria-live="polite"></p>
    </form>
    <button id="privDelete" type="button" class="linkbtn warnlink" hidden>Delete my private room</button>
    <button id="privCancel" type="button" class="linkbtn">Back</button>
  </section>

  <!-- the address book (owner, 2026-11-24: «adding a contactbook Feature with contacts who connected their
       Accounts», and for who sees whom «Both accept»): app.js contacts -->
  <section id="contacts" class="card" aria-labelledby="contactsTitle" hidden>
    <!-- a Back at the top as well (2026-12-05, owner: «check the UX with the back button»): with a long list the one at
         the bottom is out of sight; both go to the front door, as the phone's back button does -->
    <button id="cTopBack" type="button" class="backbtn"><svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M15 18l-6-6 6-6"/></svg>Back</button>
    <h2 id="contactsTitle" class="h2">Contacts</h2>
    <p class="occ">People you can call into a room you are in. Add someone with their exact name; once they accept, you are in each other's contacts.</p>
    <p id="cOwnerNote" class="occ" hidden>As the owner you see everyone with an individual login here, and you can call any of them. They see you once you are in each other's contacts.</p>
    <div id="cReqBox" hidden>
      <h3 class="h3">Requests</h3>
      <ul id="cReqs" class="plist clist"></ul>
    </div>
    <h3 class="h3">Your contacts</h3>
    <ul id="cList" class="plist clist"></ul>
    <p id="cEmpty" class="occ" hidden>No contacts yet.</p>
    <div id="cWaitBox" hidden>
      <h3 class="h3">Waiting for them to accept</h3>
      <ul id="cWait" class="plist clist"></ul>
    </div>
    <form id="cAddForm" class="cadd" novalidate>
      <label for="cAddName">Add someone: their name, exactly as they log in</label>
      <input id="cAddName" maxlength="32" autocomplete="off" autocapitalize="words" spellcheck="false">
      <button id="cAddBtn" class="ctl" type="submit">Send request</button>
    </form>
    <p id="cMsg" class="msg" role="alert" aria-live="polite"></p>
    <button id="cBack" type="button" class="linkbtn">Back</button>
  </section>

  <section id="room" class="card" aria-label="Room" hidden>
    <div class="roomhead">
      <span id="status" class="status" role="status">Connecting…</span>
      <span id="roomTitle" class="rtitle" hidden></span>
    </div>
    <p id="e2eeNote" class="e2ee" hidden>End-to-end encrypted: only people with this room's password can hear it.</p>
    <button id="roomCopyBtn" type="button" class="linkbtn copylink inroom" hidden>Copy link to this room</button>
    <button id="audioBtn" type="button" class="banner" hidden>
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 10v4h4l5 5V5L7 10H3Zm13.5 2A4.5 4.5 0 0 0 14 7.97v8.05A4.47 4.47 0 0 0 16.5 12ZM14 3.23v2.06a7 7 0 0 1 0 13.42v2.06A9 9 0 0 0 14 3.23Z"/></svg>
      <span>Tap to hear the others</span>
    </button>
    <!-- your options, folded above the people (owner, 2026-11-17: «make options as dropdown on top of
         namelist of users»). The line shows your settings (opts.js); the controls inside are app.js's. -->
    <details id="opts" class="opts">
      <summary class="opts-btn">
        <svg class="opts-ico" viewBox="0 0 24 24" aria-hidden="true"><path d="M3 17v2h6v-2H3ZM3 5v2h10V5H3Zm10 16v-2h8v-2h-8v-2h-2v6h2ZM7 9v2H3v2h4v2h2V9H7Zm14 4v-2H11v2h10Zm-6-4h2V7h4V5h-4V3h-2v6Z"/></svg>
        <span class="opts-txt"><span class="opts-title">Options</span><span id="optsSum" class="opts-sum"></span></span>
        <svg class="opts-chev" viewBox="0 0 12 8" aria-hidden="true"><path d="M1 1.5l5 5 5-5"/></svg>
      </summary>
      <div class="opts-body">
        <!-- which microphone you talk into, while in the room (owner, 2026-11-11; app.js renderMics) -->
        <div id="micRow" class="quality mic" hidden>
          <label for="micSel" class="qlabel">Your microphone</label>
          <select id="micSel" class="picker"></select>
        </div>
        <div class="quality">
          <span id="qLabel" class="qlabel">Your mic quality</span>
          <div class="seg" role="radiogroup" aria-labelledby="qLabel">
            <button type="button" role="radio" aria-checked="false" data-q="saver">Saver</button>
            <button type="button" role="radio" aria-checked="false" data-q="standard">Standard</button>
            <button type="button" role="radio" aria-checked="false" data-q="high">High</button>
          </div>
          <span id="qInfo" class="qinfo" aria-live="polite"></span>
        </div>
        <!-- noise suppression and how loud the others are (owner, 2026-11-17; app.js) -->
        <div class="quality">
          <span id="nsLabel" class="qlabel">Noise suppression</span>
          <div class="seg" role="radiogroup" aria-labelledby="nsLabel">
            <button type="button" role="radio" aria-checked="false" data-ns="off">Off</button>
            <button type="button" role="radio" aria-checked="false" data-ns="standard">Standard</button>
            <button type="button" role="radio" aria-checked="false" data-ns="strong">Strong</button>
          </div>
          <span id="nsInfo" class="qinfo" aria-live="polite"></span>
        </div>
        <div id="volRow" class="quality vol">
          <label for="volRange" class="qlabel">Volume</label>
          <input id="volRange" class="range" type="range" min="0" max="100" step="5" value="50">
          <span id="volNum" class="vnum" aria-hidden="true">50%</span>
        </div>
      </div>
    </details>
    <ul id="people" class="people"></ul>
    <div class="controls">
      <button id="muteBtn" type="button" class="ctl" aria-pressed="false">
        <svg class="ico-on" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 15a3 3 0 0 0 3-3V6a3 3 0 1 0-6 0v6a3 3 0 0 0 3 3Zm5-3a5 5 0 0 1-10 0H5a7 7 0 0 0 6 6.93V21h2v-2.07A7 7 0 0 0 19 12h-2Z"/></svg>
        <svg class="ico-off" viewBox="0 0 24 24" aria-hidden="true"><path d="M19 12h-2c0 .74-.16 1.43-.43 2.06l1.47 1.47A6.9 6.9 0 0 0 19 12Zm-4 .17V6a3 3 0 0 0-5.94-.6L15 11.17v1ZM4.27 3 3 4.27l6 6V12a3 3 0 0 0 4.52 2.59l1.48 1.48A5 5 0 0 1 7 12H5a7 7 0 0 0 6 6.93V21h2v-2.07a6.9 6.9 0 0 0 3.47-1.4L19.73 21 21 19.73 4.27 3Z"/></svg>
        <span id="muteLbl">Mute</span>
      </button>
      <button id="leaveBtn" type="button" class="ctl danger">
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 9c-1.6 0-3.15.25-4.6.72v3.1a1 1 0 0 1-.56.9 11.5 11.5 0 0 0-2.66 1.85 1 1 0 0 1-1.41-.02L.29 13.08a1 1 0 0 1 0-1.41A16.94 16.94 0 0 1 12 7c4.54 0 8.66 1.78 11.71 4.67a1 1 0 0 1 0 1.41l-2.48 2.48a1 1 0 0 1-1.41.02 11.27 11.27 0 0 0-2.67-1.85 1 1 0 0 1-.56-.9v-3.1A15.3 15.3 0 0 0 12 9Z"/></svg>
        <span>Leave</span>
      </button>
    </div>
    <!-- calling contacts into this room (owner, 2026-11-24: «when i am in a room i can open adress book and select
         connected contacts to call into the room»). Accounts only; app.js calls -->
    <div id="callBox" class="callbox" hidden>
      <button id="callOpen" type="button" class="ctl callbtn" aria-expanded="false" aria-controls="callPick">
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6.62 10.79a15.05 15.05 0 0 0 6.59 6.59l2.2-2.2a1 1 0 0 1 1.02-.24c1.12.37 2.33.57 3.57.57a1 1 0 0 1 1 1V20a1 1 0 0 1-1 1A17 17 0 0 1 3 4a1 1 0 0 1 1-1h3.5a1 1 0 0 1 1 1c0 1.25.2 2.45.57 3.57a1 1 0 0 1-.25 1.02l-2.2 2.2Z"/></svg>
        <span>Call into this room</span>
      </button>
      <div id="callPick" class="callpick" hidden>
        <p id="callHint" class="occ">Tick who to call. They hear it ring for 30 seconds, and answering brings them into this room.</p>
        <ul id="callList" class="calllist"></ul>
        <p id="callNone" class="occ" hidden>No contacts yet. Add people under Contacts in your menu, outside the room; once they accept, you can call them here.</p>
        <div class="callrow">
          <button id="callGo" type="button" class="primary callgo" disabled>Call</button>
          <button id="callClose" type="button" class="linkbtn">Close</button>
        </div>
      </div>
      <ul id="callOut" class="callout" aria-live="polite" hidden></ul>
      <button id="callHang" type="button" class="ctl danger callhang" hidden>Hang up</button>
      <p id="callMsg" class="msg" role="alert" aria-live="polite"></p>
    </div>
    <p id="roomMsg" class="msg" role="alert" aria-live="polite"></p>
    <button id="micRetry" type="button" class="ctl small micretry" hidden>Enable microphone</button>
  </section>

  <!-- "Tell me when someone joins": under the join card and under the room (owner, 2026-11-09) -->
  <section id="notifyCard" class="card card-gap notify-card" aria-label="Notifications" hidden>
    <div id="notifyRow" class="quality">
      <span id="nLabel" class="qlabel">Tell me when someone joins</span>
      <button id="notifyBtn" type="button" class="switch" role="switch" aria-checked="false" aria-labelledby="nLabel"><span></span></button>
      <span id="nInfo" class="qinfo" aria-live="polite"></span>
    </div>
  </section>
  <p class="credit">
    <span>provided by</span>
    <a class="ent" href="https://entrosana.com" target="_blank" rel="noopener" aria-label="entrosana">
      <svg viewBox="17 17 66 66" aria-hidden="true" focusable="false"><path d="M46.2 41.0L45.7 41.0L45.2 41.1L44.7 41.2L44.2 41.4L43.7 41.7L43.2 42.0L42.7 42.5L42.3 42.9L42.0 43.4L41.6 44.0L41.4 44.6L41.2 45.3L41.1 46.0L41.0 46.7L41.1 47.4L41.2 48.2L41.4 48.9L41.7 49.6L42.0 50.3L42.5 51.0L43.0 51.6L43.6 52.2L44.3 52.7L45.0 53.1L45.8 53.5L46.7 53.8L47.5 54.0L48.4 54.1L49.4 54.1L50.3 54.0L51.2 53.8L52.2 53.5L53.1 53.1L53.9 52.6L54.7 52.0L55.5 51.3L56.2 50.5L56.8 49.7L57.3 48.7L57.7 47.7L58.0 46.7L58.2 45.6L58.3 44.5L58.2 43.4L58.1 42.3L57.8 41.2L57.4 40.1L56.9 39.1L56.3 38.1L55.5 37.1L54.7 36.3L53.7 35.5L52.7 34.9L51.6 34.3L50.5 33.9L49.3 33.5L48.0 33.3L46.8 33.3L45.5 33.4L44.2 33.6L43.0 33.9L41.7 34.4L40.6 35.0L39.5 35.7L38.4 36.6L37.5 37.6L36.7 38.6L35.9 39.8L35.3 41.0L34.9 42.3L34.5 43.7L34.3 45.1L34.3 46.5L34.4 47.9L34.6 49.3L35.1 50.7L35.6 52.1L36.3 53.4L37.1 54.6L38.1 55.7L39.2 56.7L40.4 57.7L41.7 58.4L43.1 59.1L44.5 59.6L46.0 59.9L47.6 60.1L49.1 60.1L50.7 60.0L52.2 59.7L52.2 59.7L50.7 59.7L49.1 59.6L47.7 59.4L46.2 59.0L44.9 58.5L43.6 57.9L42.5 57.2L41.4 56.3L40.5 55.4L39.6 54.4L38.9 53.4L38.4 52.3L37.9 51.1L37.6 50.0L37.4 48.8L37.3 47.7L37.3 46.6L37.5 45.5L37.7 44.5L38.1 43.5L38.5 42.6L39.1 41.7L39.7 40.9L40.3 40.2L41.0 39.6L41.8 39.1L42.6 38.7L43.4 38.3L44.2 38.1L45.0 37.9L45.9 37.8L46.7 37.9L47.4 37.9L48.2 38.1L48.9 38.3L49.6 38.6L50.2 39.0L50.8 39.4L51.3 39.9L51.8 40.4L52.2 40.9L52.5 41.5L52.8 42.1L53.0 42.6L53.2 43.2L53.3 43.9L53.3 44.4L53.2 45.0L53.2 45.6L53.0 46.1L52.8 46.7L52.6 47.2L52.3 47.6L52.0 48.0L51.6 48.4L51.2 48.8L50.8 49.1L50.4 49.3L49.9 49.5L49.5 49.7L49.0 49.8L48.5 49.8L48.0 49.8L47.6 49.8L47.1 49.7L46.6 49.6L46.2 49.4L45.8 49.2L45.4 49.0L45.1 48.7L44.7 48.4L44.4 48.0L44.2 47.7L44.0 47.3L43.8 46.9L43.6 46.4L43.6 46.0L43.5 45.6L43.5 45.1L43.5 44.6L43.6 44.2L43.8 43.8L43.9 43.3L44.2 42.9L44.4 42.5L44.7 42.2L45.0 41.8L45.4 41.5L45.8 41.3L46.2 41.0 Z"/><path d="M61.5 54.1L62.4 53.3L63.2 52.4L63.9 51.4L64.6 50.3L65.2 49.1L65.6 47.9L66.1 46.7L66.4 45.4L66.6 44.0L66.7 42.6L66.7 41.2L66.6 39.8L66.4 38.4L66.1 37.0L65.7 35.6L65.2 34.2L64.6 32.8L63.8 31.5L63.0 30.2L62.0 28.9L61.0 27.8L59.8 26.7L58.6 25.6L57.2 24.7L55.8 23.8L54.3 23.1L52.8 22.4L51.2 21.9L49.5 21.4L47.8 21.1L46.0 20.9L44.2 20.9L42.5 21.0L40.7 21.2L38.9 21.5L37.1 22.0L35.3 22.6L33.6 23.4L31.9 24.3L30.3 25.3L28.8 26.4L27.3 27.7L25.9 29.1L24.6 30.5L23.4 32.1L22.3 33.8L21.3 35.6L20.5 37.5L19.8 39.4L19.2 41.4L18.8 43.4L18.5 45.5L18.4 47.6L18.4 49.8L18.6 51.9L19.0 54.0L19.5 56.2L20.1 58.2L20.9 60.3L21.9 62.3L23.0 64.2L24.3 66.1L25.7 67.9L27.3 69.6L28.9 71.1L30.7 72.6L32.6 73.9L34.6 75.1L36.8 76.2L38.9 77.1L41.2 77.8L43.5 78.4L45.9 78.8L48.3 79.0L50.8 79.1L53.2 79.0L55.7 78.7L58.1 78.2L60.5 77.6L62.9 76.8L65.2 75.8L67.5 74.6L69.7 73.3L71.7 71.7L73.7 70.1L75.6 68.3L77.3 66.3L78.9 64.2L80.4 62.0L81.6 59.7L81.6 59.7L80.1 61.8L78.4 63.8L76.6 65.7L74.8 67.4L72.8 69.0L70.8 70.4L68.7 71.6L66.5 72.7L64.3 73.6L62.1 74.3L59.8 74.9L57.6 75.3L55.3 75.6L53.1 75.6L50.9 75.6L48.7 75.3L46.6 75.0L44.5 74.4L42.5 73.8L40.6 73.0L38.8 72.1L37.0 71.1L35.4 69.9L33.8 68.7L32.4 67.4L31.1 66.0L29.9 64.5L28.8 63.0L27.8 61.4L27.0 59.7L26.3 58.1L25.7 56.4L25.2 54.7L24.9 53.0L24.6 51.2L24.6 49.5L24.6 47.8L24.7 46.2L25.0 44.5L25.3 43.0L25.8 41.4L26.4 39.9L27.0 38.5L27.8 37.1L28.6 35.8L29.6 34.6L30.6 33.4L31.6 32.4L32.7 31.4L33.9 30.5L35.1 29.7L36.4 29.0L37.7 28.4L39.0 27.8L40.3 27.4L41.7 27.1L43.1 26.9L44.4 26.7L45.8 26.7L47.1 26.7L48.5 26.9L49.8 27.1L51.1 27.5L52.3 27.9L53.5 28.4L54.7 28.9L55.8 29.6L56.8 30.3L57.8 31.1L58.8 31.9L59.7 32.8L60.5 33.8L61.2 34.8L61.9 35.8L62.4 36.9L62.9 38.0L63.4 39.2L63.7 40.3L64.0 41.5L64.1 42.7L64.2 43.9L64.2 45.1L64.2 46.3L64.0 47.5L63.8 48.7L63.5 49.8L63.1 50.9L62.6 52.0L62.1 53.1L61.5 54.1 Z"/></svg>
      <span>entrosana</span>
    </a>
  </p>
  <!-- in a new tab, so it never takes you out of the room (2026-11-11) -->
  <p class="seclink"><a href="security" target="_blank" rel="noopener">Security and data</a></p>
  <div id="audio" hidden></div>
</main>
<script src="<?= $v('livekit-client.umd.js') ?>"></script>
<script src="<?= $v('app.js') ?>"></script>
<script src="<?= $v('opts.js') ?>"></script>
<script src="<?= $v('birds.js') ?>"></script>
</body>
</html>
