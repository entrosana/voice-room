// Voice Room: join with name + room password, then a mic-only LiveKit room.
// The password is checked by join.php, which hands back a short-lived token
// for exactly one room; this page never sees any LiveKit secret.
(() => {
  'use strict';
  const LK = window.LivekitClient;
  const $ = (id) => document.getElementById(id);

  // English only, whatever the browser language (owner's call, 2026-11-08).
  // Static labels live in index.php; these are the texts set at runtime.
  const T = {
    checking: 'Checking…', connecting: 'Connecting…', connected: 'Connected', reconnecting: 'Reconnecting…',
    mute: 'Mute', unmute: 'Unmute', you: 'you', mutedShort: 'muted',
    wrongPw: 'Wrong password.', limited: 'Too many wrong attempts. Try again in 15 minutes.',
    badName: 'Please enter a name (32 characters max).', server: 'Something went wrong on the server. Please try again.',
    network: 'No connection to the server.', full: 'The room is full.',
    connectFail: "Couldn't connect to the room. Some work or school Wi-Fi blocks the ports it needs; mobile data usually works.",
    micDenied: "No microphone access, so the others can't hear you. Allow it in your browser settings and join again.",
    leftSelf: 'You left the room.', removed: 'You were removed from the room.', lost: 'Connection lost.',
    sdkMissing: "The page didn't load completely. Please reload.",
    loggedOut: 'Your individual login no longer works, so you were logged out. Log in again, or use the general login with the room password.',
    badLogin: 'Wrong name or password.',
    badLink: "That personal link doesn't work. Ask the owner for a new one.",
    linkUsed: 'This link was already used to choose a password. Log in with your name and that password.',
    pwShort: 'Please enter a password.',   // any length, any characters, only not empty (owner, 2026-11-09)
    pwMismatch: "The two passwords don't match.",
    pwSaved: 'Password saved. You are logged in.',
    nameTaken: 'Someone already has that name. Choose another one.',
    needCurrent: 'Enter your current password to save changes.',
    wrongCurrent: 'Wrong current password.',
    saved: 'Saved.',
    savedPw: 'Saved. On your other devices, log in again with the new password.',
    ownerOutAll: 'Signed out as owner on all devices.',
    micNone: 'No microphone available',
    micUnnamed: 'Microphone',
    micBack: "That microphone didn't work, so you're still on the one before.",
    micLost: "That microphone didn't work. Choose another one.",
    // rooms (2026-11-11)
    roomGone: 'That room is closed or no longer exists.',
    unlocking: 'Unlocking…',
    noE2ee: "This browser can't join private rooms: it has no end-to-end encryption. Use a current Chrome, Edge, Firefox or Safari, or the app.",
    privNote: 'Private room, end-to-end encrypted: its password never leaves this device.',
    openNote: 'Open room: no password needed.',
    nameLogin: 'That name belongs to an individual login. Log in with it, or choose another name.',
    nameUsed: 'Someone in that room already uses that name. Choose another one.',
    privMade: 'Your private room is ready. Send its link and password to whoever you want in it.',
    privChanged: 'New password set. Everyone who was in your room was disconnected.',
    privGone: 'Your private room is deleted.',
    privAskDelete: 'Delete your private room? Everyone in it is disconnected.',
    copied: 'Link copied.',
    e2eeErr: "Someone's audio couldn't be decrypted. They may be using an old password of this room.",
  };

  let room = null;
  let notifyAllowed = false;   // the notification switch may show (see placeNotify)
  let actx = null;   // one AudioContext for every participant's visualizer

  function msg(id, text, isErr = false) {
    const el = $(id);
    el.textContent = text || '';
    el.classList.toggle('err', !!isErr);
  }
  function busy(on) {
    $('joinBtn').disabled = on;
  }
  function show(which) {
    $('join').hidden = which !== 'join';
    $('room').hidden = which !== 'room';
    $('login').hidden = true;
    $('setup').hidden = true;
    $('account').hidden = true;
    $('private').hidden = true;
    document.querySelector('.topbar').hidden = which === 'room';   // log in / out only outside the room
    renderPill();
    placeNotify();
    if (which === 'join') setTimeout(renderNotify, 0);
    trayState();
  }
  // Windows app: tell its tray at once whether you are in the room (it holds back
  // "<name> Joined" then); its own 2 s check slows down while the window is hidden.
  function trayState() {
    if (typeof window.voiceRoomTrayState !== 'function') return;
    try { window.voiceRoomTrayState(store.get('voice.grant') || '', !$('room').hidden); } catch (_) { /* old app */ }
  }
  function setStatus(text, ok = false) {
    $('status').textContent = text;
    $('status').classList.toggle('ok', ok);
  }

  // ---------------------------------------------------------- rooms
  // Several rooms since 2026-11-11 (owner: «different chat rooms … create, close and set
  // passwords for specific rooms. every user, also can have one private voice room with a own
  // password i can not access unless i have the pw»). join.php "rooms" says which rooms this
  // visitor may pick and whether each needs a password from them. A private room is end-to-end
  // encrypted: its password is turned into a proof for join.php and, separately, the key the
  // audio is encrypted with; the password and the key never leave this device (see derive).
  let rooms = [];            // [{id, name, kind: main|owner|private, pw, mine, people}]
  let roomId = 'main';       // the one chosen in the picker (remembered: voice.room)
  let wantRoom = '';         // from a room link (#r=...), until the list has answered
  let roomSig = '';
  let privIter = 310000;     // PBKDF2 rounds for a new private-room password (join.php says)
  let current = null;        // the room we are in: {id, name, e2ee}
  const E2EE_WORKER = 'livekit-client.e2ee.worker.js?v=2.22.2';
  const roomById = (id) => rooms.find((r) => r.id === id) || null;
  const chosen = () => roomById(roomId) || { id: 'main', name: 'Main room', kind: 'main', pw: !login, mine: false, people: null };

  function roomLabel(r) {
    const bits = [];
    if (r.kind === 'private') bits.push(r.mine ? 'yours, private' : 'private');
    else if (r.pw && login) bits.push('password');   // logged in, only rooms with their own password ask
    if (typeof r.people === 'number' && r.people > 0) bits.push(`${r.people} in it`);
    return r.name + (bits.length ? ` · ${bits.join(', ')}` : '');
  }

  let roomsAsked = 0;
  async function loadRooms() {
    const seq = ++roomsAsked;   // only the answer to the latest question counts (login changes meanwhile)
    const body = { rooms: true };
    if (login === 'owner') body.owner = true;
    else if (login) body.login = login;
    if (wantRoom) body.want = wantRoom;
    let j;
    try {
      const [r, jj] = await post(body);
      if (seq !== roomsAsked || !r.ok || !Array.isArray(jj.rooms)) return;
      j = jj;
    } catch (_) { return; }
    rooms = j.rooms;
    if (j.iter) privIter = j.iter;
    if (wantRoom) {   // join.php says which room the link means (its name, or its id)
      const id = j.want && roomById(j.want) ? j.want : null;
      if (id) { roomId = id; store.set('voice.room', roomId); }
      else if (!room) msg('joinMsg', T.roomGone, true);
      wantRoom = '';
    }
    if (!roomById(roomId)) roomId = 'main';
    renderRooms();
  }

  function renderRooms() {
    const sel = $('roomSel');
    $('roomRow').hidden = rooms.length < 2;
    const sig = JSON.stringify([login, rooms.map((r) => [r.id, roomLabel(r)])]);
    if (sig !== roomSig) {
      roomSig = sig;
      sel.replaceChildren(...rooms.map((r) => new Option(roomLabel(r), r.id)));
    }
    sel.value = roomId;
    const r = chosen();
    $('roomPwFields').hidden = !login || !r.pw;   // logged in: only where the room asks
    $('guestPwRow').hidden = !!login || !r.pw;     // a guest: not for an open room (owner, 2026-11-11)
    const note = r.kind === 'private' ? T.privNote : (r.kind === 'owner' && !r.own) ? T.openNote : '';
    $('roomNote').hidden = note === '';
    $('roomNote').textContent = note;
  }
  $('roomSel').addEventListener('change', () => {
    roomId = $('roomSel').value;
    store.set('voice.room', roomId);
    $('roomPw').value = '';
    msg('joinMsg', '');
    renderRooms();
  });
  // refresh now and then while the picker is in view (how many are in each room)
  setInterval(() => { if (!room && !$('join').hidden && document.visibilityState === 'visible') loadRooms(); }, 30000);

  // A room link: https://voice.entrosana.com/#games (an owner room by its name, owner 2026-11-11:
  // «can you resemble the name of the room in the link?»), #annas-room-x0123456789 (a private room:
  // its owner's name plus its random id), or the older #r=<id>. join.php resolves it ("want").
  // The #fragment never reaches a server log.
  function takeRoomFromHash() {
    const h = location.hash.replace(/^#/, '');
    const m = /(?:^|&)r=(main|[rx][0-9a-f]{10})(?:&|$)/.exec(h);
    const token = m ? m[1] : (/^[A-Za-z0-9][A-Za-z0-9-]{0,63}$/.test(h) ? h.toLowerCase() : '');
    if (!token) return;
    history.replaceState(null, '', location.pathname + location.search);
    if (room) return;   // in a room already: not now
    wantRoom = token;
    setupKey = null;
    showCard('join');
    loadRooms();
  }
  window.addEventListener('hashchange', takeRoomFromHash);

  // A private room's password -> {auth, key}. PBKDF2-HMAC-SHA256 (iter rounds, salt from the
  // server, random per password) gives a master key; HMAC of it gives the proof join.php checks
  // (auth) and, apart from it, LiveKit's encryption key (key). The server keeps only a hash of
  // auth, and nothing about key: lib.php ROOMS_FILE has the whole scheme.
  const utf8 = new TextEncoder();
  const b64u = (buf) => btoa(String.fromCharCode(...new Uint8Array(buf))).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
  async function derive(password, salt, iter) {
    const c = crypto.subtle;
    const base = await c.importKey('raw', utf8.encode(password), 'PBKDF2', false, ['deriveBits']);
    const master = await c.deriveBits({ name: 'PBKDF2', hash: 'SHA-256', salt: utf8.encode('voice-room-private|' + salt), iterations: iter }, base, 256);
    const mk = await c.importKey('raw', master, { name: 'HMAC', hash: 'SHA-256' }, false, ['sign']);
    return {
      auth: b64u(await c.sign('HMAC', mk, utf8.encode('auth'))),
      key: b64u(await c.sign('HMAC', mk, utf8.encode('e2ee'))),
    };
  }
  window.voiceRoomDerive = derive;   // bench check against the reference vectors; harmless

  // ---------------------------------------------------------- your private room
  // Every individual login can have one. Created and re-keyed here: a random salt, then the
  // proof from the password (derive); join.php stores the proof's hash, never the password.
  let myRoom = null;
  async function showPrivate() {
    showCard('private');
    for (const id of ['privPw', 'privPw2']) $(id).value = '';
    renderPrivate(myRoom);
    msg('privMsg', T.checking);
    try {
      const [r, j] = await post({ private: 'get', login });
      if (r.status === 401) { setLogin(null); showCard('join'); msg('joinMsg', T.loggedOut, true); return; }
      if (!r.ok) { msg('privMsg', T.server, true); return; }
      if (j.iter) privIter = j.iter;
      renderPrivate(j.room);
      msg('privMsg', '');
    } catch (_) {
      msg('privMsg', T.network, true);
    }
    setTimeout(() => $('privPw').focus(), 0);
  }
  function renderPrivate(r) {
    myRoom = r || null;
    $('privHave').hidden = !myRoom;
    $('privLink').value = myRoom ? myRoom.link : '';
    $('privShare').hidden = !myRoom || typeof navigator.share !== 'function';
    $('privPwLabel').textContent = myRoom ? 'New password for your room' : 'Password for your room (any length, any characters)';
    $('privSave').textContent = myRoom ? 'Change password' : 'Create private room';
    $('privWarn').hidden = !myRoom;
    $('privDelete').hidden = !myRoom;
  }
  $('privForm').addEventListener('submit', async (ev) => {
    ev.preventDefault();
    const pw = $('privPw').value;
    if (!pw) { msg('privMsg', T.pwShort, true); $('privPw').focus(); return; }
    if (pw !== $('privPw2').value) { msg('privMsg', T.pwMismatch, true); $('privPw2').select(); return; }
    const had = !!myRoom;
    $('privSave').disabled = true;
    msg('privMsg', T.checking);
    try {
      const salt = b64u(crypto.getRandomValues(new Uint8Array(16)));
      const { auth } = await derive(pw, salt, privIter);
      const [r, j] = await post({ private: 'set', login, salt, iter: privIter, auth });
      if (r.status === 401) { setLogin(null); showCard('join'); msg('joinMsg', T.loggedOut, true); return; }
      if (!r.ok || !j.room) { msg('privMsg', r.status === 429 ? T.limited : T.server, true); return; }
      for (const id of ['privPw', 'privPw2']) $(id).value = '';
      renderPrivate(j.room);
      msg('privMsg', had ? T.privChanged : T.privMade);
      loadRooms();
    } catch (_) {
      msg('privMsg', T.network, true);
    } finally {
      $('privSave').disabled = false;
    }
  });
  $('privDelete').addEventListener('click', async () => {
    if (!window.confirm(T.privAskDelete)) return;
    try {
      const [r] = await post({ private: 'delete', login });
      if (!r.ok) { msg('privMsg', T.server, true); return; }
      renderPrivate(null);
      msg('privMsg', T.privGone);
      loadRooms();
    } catch (_) {
      msg('privMsg', T.network, true);
    }
  });
  $('privCopy').addEventListener('click', async () => {
    try { await navigator.clipboard.writeText($('privLink').value); msg('privMsg', T.copied); } catch (_) { $('privLink').select(); }
  });
  $('privShare').addEventListener('click', () => {
    navigator.share({ title: 'Voice Room', url: $('privLink').value }).catch(() => { /* closed */ });
  });
  $('privCancel').addEventListener('click', () => showCard('join'));

  // ---------------------------------------------------------- who joins
  // The front door is public: name + room password. Someone the owner invites
  // gets a personal link (https://voice.entrosana.com/#k=...) that works once:
  // opening it, they choose their own password. From then on they log in
  // through the corner with name + password, on any device. Each login is a
  // device login from join.php with no expiry (owner's wish, 2026-11-09): it
  // lasts until they log out here, or the owner removes them. "Remember me"
  // keeps it on this device (localStorage: browser, installed app, desktop app
  // alike); without it the login ends when the tab or app is closed
  // (sessionStorage). The #fragment never reaches a server log and is removed
  // from the address bar at once.
  const box = (get) => ({
    get(k) { try { return get().getItem(k); } catch (_) { return null; } },
    set(k, v) { try { get().setItem(k, v); } catch (_) { /* fine */ } },
    del(k) { try { get().removeItem(k); } catch (_) { /* fine */ } },
  });
  const store = box(() => localStorage);
  const session = box(() => sessionStorage);
  for (const s of [store, session]) { s.del('voice.key'); s.del('voice.keyName'); }   // the link-as-login before 2026-11-09
  let login = store.get('voice.login') || session.get('voice.login');
  let loginName = store.get('voice.loginName') || session.get('voice.loginName');
  let setupKey = null;   // the personal link a password is being chosen with
  let ownerHere = false; // this browser is signed in as owner (owner.php): the menu links the owner dashboard
  let device = store.get('voice.device');
  if (!device) {
    device = Array.from(crypto.getRandomValues(new Uint8Array(12)), (b) => b.toString(16).padStart(2, '0')).join('');
    store.set('voice.device', device);
  }

  async function post(body) {
    const r = await fetch('join.php', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body),
      cache: 'no-store',
      credentials: 'same-origin',
    });
    return [r, await r.json().catch(() => ({}))];
  }

  function setLogin(token, name, remember) {
    const changed = (token || null) !== login;
    for (const s of [store, session]) { s.del('voice.login'); s.del('voice.loginName'); }
    login = token || null;
    loginName = token ? (name || '') : null;
    if (token) {
      const s = remember ? store : session;
      s.set('voice.login', token);
      s.set('voice.loginName', loginName);
    }
    renderAccount();
    if (changed) loadRooms();   // what the picker offers depends on who you are
  }

  function renderAccount() {
    const inn = !!login;
    $('acctBtn').textContent = inn ? (loginName || 'Logged in') : 'Individual login';   // renderPill() refines it
    $('joinTitle').textContent = inn ? 'Individual login' : 'General login';   // the two ways in (owner, 2026-11-09)
    $('acctBtn').classList.toggle('in', inn);
    $('acctBtn').setAttribute('aria-expanded', 'false');
    $('acctMenu').hidden = true;
    $('keyFields').hidden = !inn;
    $('pwFields').hidden = inn;
    $('keyName').textContent = loginName || 'yourself';
    $('ownerLink').hidden = !(login === 'owner' || ownerHere);   // owner dashboard, also next to a personal login
    $('accountBtn').hidden = login === 'owner';    // the owner's name and password live on the owner page
    $('privBtn').hidden = !login || login === 'owner';   // an individual login's own private room
    renderPill();
    renderRooms();
  }
  // Logged out, the pill offers the other way in (owner, 2026-11-09): "Individual login" on the
  // general login, "General login" while the individual login (or a password from a link) is open.
  function renderPill() {
    if (login) return;   // logged in: the pill is your name and its menu
    $('acctBtn').textContent = $('join').hidden ? 'General login' : 'Individual login';
  }

  // outside the room one card shows at a time: join, log in, choose a password, change name / password, your private room
  function showCard(which) {
    for (const id of ['join', 'login', 'setup', 'account', 'private']) $(id).hidden = which !== id;
    renderPill();
    placeNotify();
    if (which === 'join') setTimeout(renderNotify, 0);
  }
  function showAccount() {
    showCard('account');
    $('accName').value = loginName || '';
    for (const id of ['accPw', 'accNew', 'accNew2']) $(id).value = '';
    msg('accountMsg', '');
    setTimeout(() => $('accPw').focus(), 0);
  }
  function showLogin(name, note) {
    showCard('login');
    if (name !== undefined) $('loginName').value = name;
    $('loginPw').value = '';
    msg('loginMsg', note || '');
    setTimeout(() => ($('loginName').value ? $('loginPw') : $('loginName')).focus(), 0);
  }
  function showSetup(key, name) {
    setupKey = key;
    showCard('setup');
    $('setupName').textContent = name || 'there';
    $('setupUser').value = name || '';
    $('newPw').value = '';
    $('newPw2').value = '';
    msg('setupMsg', '');
    setTimeout(() => $('newPw').focus(), 0);
  }

  $('acctBtn').addEventListener('click', () => {
    if (!login) {   // switch between the two ways in
      if (!$('join').hidden) showLogin(); else { setupKey = null; showCard('join'); }
      return;
    }
    const open = $('acctMenu').hidden;
    $('acctMenu').hidden = !open;
    $('acctBtn').setAttribute('aria-expanded', String(open));
  });
  document.addEventListener('click', (e) => {
    if (!e.target.closest('.acct')) { $('acctMenu').hidden = true; $('acctBtn').setAttribute('aria-expanded', 'false'); }
  });
  $('logoutBtn').addEventListener('click', () => {
    const token = login;
    setLogin(null);
    setupKey = null;
    showCard('join');   // back to the public front door, whatever card was open
    msg('joinMsg', '');
    if (token) post({ logout: token }).catch(() => {});   // the server forgets this device's login
  });
  $('loginCancel').addEventListener('click', () => showCard('join'));
  $('setupCancel').addEventListener('click', () => { setupKey = null; showCard('join'); });
  $('accountBtn').addEventListener('click', () => { $('acctMenu').hidden = true; showAccount(); });
  $('privBtn').addEventListener('click', () => { $('acctMenu').hidden = true; showPrivate(); });
  $('accountCancel').addEventListener('click', () => showCard('join'));

  // logged in: change your own name and / or password (the current password confirms it)
  $('accountForm').addEventListener('submit', async (ev) => {
    ev.preventDefault();
    const name = $('accName').value.trim();
    const current = $('accPw').value;
    const newpw = $('accNew').value;
    if (!name || name.length > 32) { msg('accountMsg', T.badName, true); $('accName').focus(); return; }
    if (!current) { msg('accountMsg', T.needCurrent, true); $('accPw').focus(); return; }
    if (newpw !== $('accNew2').value) { msg('accountMsg', T.pwMismatch, true); $('accNew2').select(); return; }
    msg('accountMsg', T.checking);
    try {
      const [r, j] = await post({ account: login, password: current, name, newpw });
      if (!r.ok) {
        if (r.status === 401 && j.error === 'login') { setLogin(null); showCard('join'); msg('joinMsg', T.loggedOut, true); return; }
        msg('accountMsg', r.status === 429 ? T.limited : r.status === 409 ? T.nameTaken : r.status === 401 ? T.wrongCurrent
          : r.status === 400 ? (j.error === 'name' ? T.badName : T.pwShort) : T.server, true);
        if (r.status === 401) $('accPw').select();
        return;
      }
      setLogin(login, j.name, !!store.get('voice.login'));   // keep remembered / session as chosen
      for (const id of ['accPw', 'accNew', 'accNew2']) $(id).value = '';
      showCard('join');
      msg('joinMsg', (j.changed || []).includes('password') ? T.savedPw : T.saved);
    } catch (_) {
      msg('accountMsg', T.network, true);
    }
  });

  $('loginForm').addEventListener('submit', async (ev) => {
    ev.preventDefault();
    const user = $('loginName').value.trim();
    const password = $('loginPw').value;
    const pasted = /#k=([A-Za-z0-9_-]{20,64})/.exec(user);   // a personal link pasted here instead of opened
    if (pasted) { openLink(pasted[1]); return; }
    if (!user) { $('loginName').focus(); return; }
    if (!password) { $('loginPw').focus(); return; }
    msg('loginMsg', T.checking);
    try {
      const [r, j] = await post({ user, password, remember: $('remember').checked });
      if (!r.ok) {
        msg('loginMsg', r.status === 429 ? T.limited : T.badLogin, true);
        $('loginPw').select();
        return;
      }
      setLogin(j.login, j.name, $('remember').checked);
      $('loginPw').value = '';
      showCard('join');
      msg('joinMsg', '');
    } catch (_) {
      msg('loginMsg', T.network, true);
    }
  });

  $('setupForm').addEventListener('submit', async (ev) => {
    ev.preventDefault();
    const name = $('setupUser').value.trim();
    const pw = $('newPw').value;
    if (!name || name.length > 32) { msg('setupMsg', T.badName, true); $('setupUser').focus(); return; }
    if (!pw) { msg('setupMsg', T.pwShort, true); $('newPw').focus(); return; }
    if (pw !== $('newPw2').value) { msg('setupMsg', T.pwMismatch, true); $('newPw2').select(); return; }
    msg('setupMsg', T.checking);
    try {
      const [r, j] = await post({ setup: setupKey, newpw: pw, name });
      if (!r.ok) {
        if (r.status === 401 && j.error === 'used') { setupKey = null; showLogin(j.name || '', T.linkUsed); return; }
        if (r.status === 409) { msg('setupMsg', T.nameTaken, true); $('setupUser').select(); return; }
        msg('setupMsg', r.status === 429 ? T.limited : r.status === 400 ? (j.error === 'name' ? T.badName : T.pwShort)
          : r.status === 401 ? T.badLink : T.server, true);
        return;
      }
      setupKey = null;
      $('newPw').value = '';
      $('newPw2').value = '';
      setLogin(j.login, j.name, $('setupRemember').checked);
      showCard('join');
      msg('joinMsg', T.pwSaved);
    } catch (_) {
      msg('setupMsg', T.network, true);
    }
  });

  // A personal link: opened fresh, followed while the page is already open
  // (only the #fragment changes then, so the page does not reload), or pasted
  // into the login. Unused, it asks for a password; used, it points to the login.
  async function openLink(key) {
    if (room) return;
    showCard('join');
    msg('joinMsg', T.checking);
    try {
      const [r, j] = await post({ setup: key, check: true });
      msg('joinMsg', '');
      if (r.ok) { showSetup(key, j.name); return; }
      if (r.status === 401 && j.error === 'used') {
        if (!(login && loginName === j.name)) showLogin(j.name || '', T.linkUsed);   // else: already logged in as them
        return;
      }
      msg('joinMsg', r.status === 429 ? T.limited : T.badLink, true);
    } catch (_) {
      msg('joinMsg', T.network, true);
    }
  }
  function takeLinkFromHash() {
    const m = /(?:^#|&)k=([A-Za-z0-9_-]{20,64})/.exec(location.hash);
    if (!m) return;
    history.replaceState(null, '', location.pathname + location.search);
    openLink(m[1]);
  }
  window.addEventListener('hashchange', takeLinkFromHash);
  const savedName = store.get('voice.name');
  if (savedName) $('name').value = savedName;
  renderAccount();
  if (/(?:^\?|&)out=all(?:&|$)/.test(location.search)) {   // from the owner page's "Sign out on all devices"
    history.replaceState(null, '', location.pathname + location.hash);
    msg('joinMsg', T.ownerOutAll);
  }
  takeLinkFromHash();
  roomId = store.get('voice.room') || 'main';
  takeRoomFromHash();
  loadRooms();

  // One login (owner, 2026-11-09): signed in as owner in this browser (owner
  // link, owner page, or Log in here) = logged in here as the owner, and a
  // sign-out on the owner page logs out here too. The owner cookie decides.
  (async () => {
    try {
      const r = await fetch('owner.php', { cache: 'no-store', credentials: 'same-origin' });
      const j = await r.json();
      ownerHere = !!j.owner;
      if (j.owner && !login) setLogin('owner', j.name || 'Owner', true);
      else if (!j.owner && login === 'owner') setLogin(null);
      else renderAccount();
    } catch (_) { /* offline: leave it as it is */ }
  })();

  $('joinForm').addEventListener('submit', async (ev) => {
    ev.preventDefault();
    if (!LK) { msg('joinMsg', T.sdkMissing, true); return; }
    const name = $('name').value.trim();
    const password = $('password').value;
    const where = chosen();
    const roomPw = login ? $('roomPw').value : password;   // the chosen room's password (guests: the one field)
    if (!login) {
      if (!name || name.length > 32) { msg('joinMsg', T.badName, true); $('name').focus(); return; }
      if (where.pw && !password) { $('password').focus(); return; }
    } else if (where.pw && !roomPw) {
      $('roomPw').focus();
      return;
    }
    if (where.kind === 'private' && !(LK.isE2EESupported && LK.isE2EESupported())) { msg('joinMsg', T.noE2ee, true); return; }
    // Created here, while the click still counts as a user gesture: after the
    // first await, iOS and Chrome may refuse to start an AudioContext.
    const AC = window.AudioContext || window.webkitAudioContext;
    if (!actx && AC) { try { actx = new AC(); } catch (_) { actx = null; } }
    if (actx && actx.state === 'suspended') actx.resume().catch(() => {});
    busy(true);
    msg('joinMsg', T.checking);
    let j;
    let key = null;   // a private room's encryption key: made here, never sent
    try {
      const body = login === 'owner' ? { owner: true, device } : login ? { login, device } : { name, device };
      body.room = where.id;
      if (where.kind === 'private') {
        msg('joinMsg', T.unlocking);
        const [ru, ju] = await post({ unlock: where.id });
        if (!ru.ok) { msg('joinMsg', T.roomGone, true); busy(false); loadRooms(); return; }
        const d = await derive(roomPw, ju.salt, ju.iter);
        body.auth = d.auth;
        key = d.key;
      } else if (where.pw) {
        body.password = roomPw;   // an open room needs none
      }
      let r;
      [r, j] = await post(body);
      if (!r.ok) {
        if (r.status === 401 && j.error === 'login') {
          // revoked, or the owner gave a new link: log out and offer the other ways in
          setLogin(null);
          msg('joinMsg', T.loggedOut, true);
          busy(false);
          return;
        }
        if (r.status === 409 && (j.error === 'name_login' || j.error === 'name_used')) {   // names are unique (2026-11-11)
          msg('joinMsg', j.error === 'name_login' ? T.nameLogin : T.nameUsed, true);
          busy(false);
          $('name').select();
          return;
        }
        if (r.status === 404 && j.error === 'room') {   // closed or deleted meanwhile
          msg('joinMsg', T.roomGone, true);
          busy(false);
          loadRooms();
          return;
        }
        const text = r.status === 401 ? T.wrongPw : r.status === 429 ? T.limited
          : (r.status === 400 && j.error === 'name') ? T.badName : T.server;
        msg('joinMsg', text, true);
        busy(false);
        if (r.status === 401) { (login ? $('roomPw') : $('password')).select(); }
        return;
      }
    } catch (_) {
      msg('joinMsg', T.network, true);
      busy(false);
      return;
    }
    if (login) {
      setLogin(login, j.name, !!store.get('voice.login'));   // keep remembered / session as chosen
      $('roomPw').value = '';
    } else {
      store.set('voice.name', name);
      $('password').value = '';
    }
    if (j.grant) store.set('voice.grant', j.grant);   // proof of joining, for notifications
    if (j.vapid) store.set('voice.vapid', j.vapid);
    await enter(j, key);
  });

  // The microphone picked last time on this device (renderMics), if it is plugged
  // in now. It is then asked for "exact": Chrome ignores an "ideal" microphone.
  async function rememberedMic() {
    const id = store.get('voice.mic');
    const md = navigator.mediaDevices;
    if (!id || !md || !md.enumerateDevices) return null;
    try {
      return (await md.enumerateDevices()).some((d) => d.kind === 'audioinput' && d.deviceId === id) ? id : null;
    } catch (_) { return null; }
  }

  async function enter(j, key) {
    const mic = await rememberedMic();
    // A private room: LiveKit encrypts every audio frame with the key from its password before
    // it leaves this device (its E2EE worker); only someone with the same key can decrypt it.
    const e2ee = j.e2ee && key ? { keyProvider: new LK.ExternalE2EEKeyProvider(), worker: new Worker(E2EE_WORKER) } : null;
    const r = new LK.Room(Object.assign({
      adaptiveStream: false,
      dynacast: false,
      disconnectOnPageLeave: true,
      audioCaptureDefaults: Object.assign({ echoCancellation: true, noiseSuppression: true, autoGainControl: true },
        mic ? { deviceId: { exact: mic } } : {}),
      // 48 kbit/s Opus (fullband voice). RED (a backup copy of the previous
      // packet) comes from join.php: off on the Metanet SFU, where media runs
      // over TCP and is never lost, only delayed; on over UDP (LiveKit Cloud),
      // where a lost packet would otherwise be a gap. Not with encryption.
      publishDefaults: { audioPreset: { maxBitrate: QUALITY[quality].high }, dtx: true, red: !!j.red && !e2ee },
    }, e2ee ? { e2ee } : {}));
    room = r;
    current = { id: j.room_id || 'main', name: j.room_name || '', e2ee: !!e2ee };
    wire(r);
    msg('roomMsg', '');
    setStatus(T.connecting);
    $('roomTitle').textContent = current.name;
    $('roomTitle').hidden = current.id === 'main' && rooms.length < 2;   // one room only: no need to name it
    $('e2eeNote').hidden = !current.e2ee;
    show('room');
    render();
    try {
      if (e2ee) {
        await e2ee.keyProvider.setKey(key);
        await r.setE2EEEnabled(true);
      }
      await r.connect(j.url, j.token);
    } catch (e) {
      room = null;
      current = null;
      if (e2ee) e2ee.worker.terminate();
      show('join');
      busy(false);
      msg('joinMsg', /full|limit/i.test(String(e && e.message)) ? T.full : T.connectFail, true);
      return;
    }
    setStatus(T.connected, true);
    msg('joinMsg', '');
    busy(false);
    if (j.grant) {
      // Tell the others we're here (notify.php checks with LiveKit that we really are).
      fetch('notify.php', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ action: 'joined', grant: j.grant }),
        cache: 'no-store',
        keepalive: true,
      }).catch(() => { /* no notifications this time */ });
    }
    try {
      await r.localParticipant.setMicrophoneEnabled(true);
    } catch (_) {
      let ok = false;
      if (mic) {   // the remembered microphone would not open: the default one, then
        delete r.options.audioCaptureDefaults.deviceId;
        try { await r.localParticipant.setMicrophoneEnabled(true); ok = true; } catch (_) { /* below */ }
      }
      msg('roomMsg', ok ? '' : T.micDenied, !ok);
    }
    try { await r.startAudio(); } catch (_) { /* banner below handles it */ }
    audioBanner();
    render();
    renderMics();
    renderNotify();
    ownerCheck();
  }

  // ------------------------------------------------------------ owner controls
  // Signed in as owner (the cookie the owner link sets)? Then every other
  // person's row gets Mute and Remove; owner.php checks the cookie again for
  // each action. Muted people can unmute themselves; the owner can unmute
  // only those the owner muted (2026-11-09). Removed people can rejoin unless
  // their link is revoked or the room password changes.
  let isOwner = false;
  let ownerMuted = new Set();   // identities the owner muted (owner.php), the only ones the owner may unmute
  async function ownerCheck() {
    try {
      const r = await fetch('owner.php', { cache: 'no-store', credentials: 'same-origin' });
      const j = await r.json();
      isOwner = !!j.owner;
      ownerMuted = new Set(Array.isArray(j.muted) ? j.muted : []);
    } catch (_) {
      isOwner = false;
    }
    $('people').classList.toggle('owner', isOwner && !(current && current.e2ee));   // never in a private room
    if (room) render();
  }
  let ownerRecheck = null;   // after mutes and unmutes in the room: who may the owner unmute now?
  function ownerSoon() {
    if (!isOwner) return;
    clearTimeout(ownerRecheck);
    ownerRecheck = setTimeout(ownerCheck, 700);
  }
  $('people').addEventListener('click', async (ev) => {
    const b = ev.target.closest('.oact');
    if (!b || !isOwner) return;
    const li = b.closest('.person');
    const action = b.classList.contains('kick') ? 'kick' : (b.dataset.act || 'mute');
    if (action === 'kick' && !window.confirm(`Remove ${li.dataset.name} from the room?`)) return;
    b.disabled = true;
    try {
      const r = await fetch('owner.php', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ action, identity: li.dataset.identity, room: current ? current.id : 'main' }),
        cache: 'no-store',
        credentials: 'same-origin',
      });
      const j = await r.json().catch(() => ({}));
      msg('roomMsg', j.message || (r.ok ? '' : "That didn't work."), !r.ok);
    } catch (_) {
      msg('roomMsg', T.network, true);
    }
    b.disabled = false;
    ownerSoon();
  });

  function wire(r) {
    const E = LK.RoomEvent;
    r.on(E.TrackSubscribed, (track, _pub, p) => {
      if (track.kind !== 'audio') return;
      const el = track.attach();
      el.dataset.participant = p.identity;
      $('audio').appendChild(el);
      render();
    })
      .on(E.TrackUnsubscribed, (track) => { track.detach().forEach((el) => el.remove()); render(); })
      .on(E.ParticipantConnected, render)
      .on(E.ParticipantDisconnected, render)
      .on(E.ActiveSpeakersChanged, render)
      .on(E.TrackMuted, () => { render(); ownerSoon(); })
      .on(E.TrackUnmuted, () => { render(); ownerSoon(); })
      .on(E.LocalTrackPublished, () => { setBitrate(targetBitrate()); render(); renderMics(); })
      .on(E.LocalTrackUnpublished, render)
      .on(E.MediaDevicesChanged, () => renderMics())   // a headset plugged in or out
      .on(E.ActiveDeviceChanged, (kind) => { if (kind === 'audioinput') renderMics(); })
      .on(E.ConnectionQualityChanged, (q, p) => { adapt(q, p); render(); })
      .on(E.AudioPlaybackStatusChanged, audioBanner)
      .on(E.Reconnecting, () => setStatus(T.reconnecting))
      .on(E.Reconnected, () => setStatus(T.connected, true))
      .on(E.MediaDevicesError, () => msg('roomMsg', T.micDenied, true))
      .on(E.EncryptionError, () => msg('roomMsg', T.e2eeErr, true))
      .on(E.Disconnected, (reason) => left(r, reason));
  }

  // Your own microphone quality, picked per device (remembered locally). It is
  // how the others hear you; everyone picks their own. On a weak link LiveKit
  // rates the connection poor and we step down to the level's fallback at once;
  // after 15 s of good/excellent we go back up, so a shaky link does not flap.
  const QUALITY = {
    saver: { high: 24000, low: 16000 },
    standard: { high: 48000, low: 24000 },
    high: { high: 96000, low: 48000 },
  };
  const UPGRADE_AFTER_MS = 15000;
  let quality = 'standard';
  try {
    const saved = localStorage.getItem('voice.quality');
    if (saved && QUALITY[saved]) quality = saved;
  } catch (_) { /* storage blocked: standard */ }
  let degraded = false;
  let upgradeTimer = null;

  function targetBitrate() {
    return degraded ? QUALITY[quality].low : QUALITY[quality].high;
  }

  function renderQuality() {
    document.querySelectorAll('.seg button').forEach((b) => {
      b.setAttribute('aria-checked', String(b.dataset.q === quality));
    });
    const info = $('qInfo');
    const kbps = (bps) => `${Math.round(bps / 1000)} kbit/s`;
    info.textContent = degraded
      ? `${kbps(targetBitrate())} for now: your connection is weak (${kbps(QUALITY[quality].high)} when it recovers)`
      : kbps(targetBitrate());
    info.classList.toggle('down', degraded);
  }

  document.querySelectorAll('.seg button').forEach((b) => {
    b.addEventListener('click', () => {
      if (!QUALITY[b.dataset.q] || b.dataset.q === quality) return;
      quality = b.dataset.q;
      try { localStorage.setItem('voice.quality', quality); } catch (_) { /* fine */ }
      setBitrate(targetBitrate());
      renderQuality();
    });
  });
  renderQuality();

  async function setBitrate(bps) {
    const pub = room && room.localParticipant.getTrackPublication(LK.Track.Source.Microphone);
    const sender = pub && pub.track && pub.track.sender;
    if (!sender) return;
    const params = sender.getParameters();
    if (!params.encodings || !params.encodings.length || params.encodings[0].maxBitrate === bps) return;
    params.encodings[0].maxBitrate = bps;
    try { await sender.setParameters(params); } catch (_) { /* next quality report retries */ }
  }

  function adapt(link, p) {
    if (!room || p !== room.localParticipant) return;
    if (link === 'poor' || link === 'lost') {
      clearTimeout(upgradeTimer);
      upgradeTimer = null;
      if (!degraded) { degraded = true; setBitrate(targetBitrate()); renderQuality(); }
    } else if ((link === 'good' || link === 'excellent') && degraded && !upgradeTimer) {
      upgradeTimer = setTimeout(() => {
        upgradeTimer = null;
        degraded = false;
        setBitrate(targetBitrate());
        renderQuality();
      }, UPGRADE_AFTER_MS);
    }
  }

  function left(r, reason) {
    if (room !== r) return;
    clearTimeout(upgradeTimer);
    upgradeTimer = null;
    degraded = false;
    renderQuality();
    room = null;
    current = null;
    $('audio').replaceChildren();
    $('micRow').hidden = true;
    micList = '';
    stopViz();
    const D = LK.DisconnectReason || {};
    const text = reason === D.CLIENT_INITIATED ? T.leftSelf
      : (reason === D.PARTICIPANT_REMOVED || reason === D.ROOM_DELETED) ? T.removed : T.lost;
    show('join');
    busy(false);
    msg('joinMsg', text, reason !== D.CLIENT_INITIATED);
    loadRooms();   // how many are where now; a closed room drops out of the picker
  }

  function audioBanner() {
    $('audioBtn').hidden = !room || room.canPlaybackAudio;
  }

  $('audioBtn').addEventListener('click', async () => {
    if (!room) return;
    if (actx && actx.state === 'suspended') actx.resume().catch(() => {});
    try { await room.startAudio(); } catch (_) { /* keep banner */ }
    audioBanner();
  });

  $('muteBtn').addEventListener('click', async () => {
    if (!room) return;
    const lp = room.localParticipant;
    try {
      await lp.setMicrophoneEnabled(!lp.isMicrophoneEnabled);
      msg('roomMsg', '');
    } catch (_) {
      msg('roomMsg', T.micDenied, true);
    }
    render();
    renderMics();
  });

  // ---------------------------------------------------------- microphone picker
  // Which microphone you talk into, visible while you are in the room (owner,
  // 2026-11-11). The choice is remembered on this device (voice.mic) and taken
  // again on the next join (see enter). The "Communications" entry Chrome lists
  // on Windows is left out: it only repeats a microphone that is already listed.
  const micSel = $('micSel');
  let micList = '';      // the options shown, so a re-render keeps an open list alone
  let micBusy = false;   // a switch is under way

  // The microphone in use: the one the live track records with; while muted,
  // the one chosen last (LiveKit opens it on unmute).
  function activeMic() {
    if (!room) return '';
    const pub = room.localParticipant.getTrackPublication(LK.Track.Source.Microphone);
    const mst = pub && pub.track ? pub.track.mediaStreamTrack : null;
    const live = mst && mst.readyState === 'live' ? (mst.getSettings().deviceId || '') : '';
    const told = room.getActiveDevice('audioinput') || '';
    return (pub && pub.isMuted ? told || live : live || told) || store.get('voice.mic') || '';
  }

  const micName = (d, i) => (d.label || '').replace(/\s*\([0-9a-f]{4}:[0-9a-f]{4}\)$/i, '').trim()
    || `${T.micUnnamed} ${i + 1}`;

  async function renderMics() {
    const md = navigator.mediaDevices;
    if (!room || !md || !md.enumerateDevices) { $('micRow').hidden = true; return; }
    let list = [];
    try {
      list = (await md.enumerateDevices())
        .filter((d) => d.kind === 'audioinput' && d.deviceId && d.deviceId !== 'communications');
    } catch (_) { list = []; }
    if (!room) return;
    const sig = JSON.stringify(list.map((d) => [d.deviceId, d.label]));
    if (sig !== micList) {
      micList = sig;
      const opts = list.map((d, i) => new Option(micName(d, i), d.deviceId));
      micSel.replaceChildren(...(opts.length ? opts : [new Option(T.micNone, '')]));
    }
    if (!micBusy) {
      const cur = activeMic();
      micSel.value = list.some((d) => d.deviceId === cur) ? cur : (list[0] ? list[0].deviceId : '');
    }
    micSel.disabled = micBusy || !list.length;
    micSel.title = micSel.selectedOptions[0] ? micSel.selectedOptions[0].textContent : '';
    $('micRow').hidden = false;
  }

  micSel.addEventListener('change', async () => {
    const id = micSel.value;
    const before = activeMic();
    if (!room || !id || id === before) return;
    micBusy = true;
    micSel.disabled = true;
    msg('roomMsg', '');
    let ok = false;
    try { ok = await room.switchActiveDevice('audioinput', id); } catch (_) { ok = false; }
    if (ok) {
      store.set('voice.mic', id);
    } else {
      // LiveKit closes the old microphone before it opens the new one: reopen the old one
      let back = false;
      if (before && room) { try { back = await room.switchActiveDevice('audioinput', before); } catch (_) { back = false; } }
      msg('roomMsg', back ? T.micBack : T.micLost, true);
    }
    micBusy = false;
    render();
    renderMics();
  });

  $('leaveBtn').addEventListener('click', () => { if (room) room.disconnect(); });

  function initials(s) {
    const parts = String(s).trim().split(/\s+/).filter(Boolean);
    const chars = parts.length > 1 ? [parts[0], parts[parts.length - 1]] : [parts[0] || '?'];
    return chars.map((w) => Array.from(w)[0] || '').join('').toUpperCase();
  }

  // ---------------------------------------------------------------- people
  // Rows are kept per identity and updated in place, so each participant's
  // visualizer canvas survives the frequent re-renders.
  const rows = new Map();   // identity -> { li, av, nm, st, q, cv, muted }

  function makeRow() {
    const li = document.createElement('li');
    li.className = 'person';
    const wrap = document.createElement('span');
    wrap.className = 'avwrap';
    const av = document.createElement('span');
    av.className = 'avatar';
    const cv = document.createElement('canvas');
    cv.className = 'viz';
    cv.setAttribute('aria-hidden', 'true');
    wrap.append(av, cv);
    const nm = document.createElement('span');
    nm.className = 'pname';
    const st = document.createElement('span');
    st.className = 'pstate';
    // owner-only buttons (shown via the .owner class on the list, see ownerCheck)
    const acts = document.createElement('span');
    acts.className = 'oacts';
    const bMute = document.createElement('button');
    bMute.type = 'button';
    bMute.className = 'oact mute';
    bMute.textContent = 'Mute';
    const bKick = document.createElement('button');
    bKick.type = 'button';
    bKick.className = 'oact kick';
    bKick.textContent = 'Remove';
    acts.append(bMute, bKick);
    li.append(wrap, nm, st, acts);   // no connection-quality dot (owner, 2026-11-09)
    return { li, av, nm, st, cv, bMute, muted: false };
  }

  function render() {
    if (!room) return;
    const lp = room.localParticipant;
    const ps = [lp, ...room.remoteParticipants.values()];
    const ul = $('people');
    const seen = new Set();
    ps.forEach((p, i) => {
      seen.add(p.identity);
      let r = rows.get(p.identity);
      if (!r) { r = makeRow(); rows.set(p.identity, r); }
      const muted = !p.isMicrophoneEnabled;
      r.muted = muted;
      r.li.classList.toggle('speaking', !!p.isSpeaking && !muted);
      r.li.classList.toggle('muted', muted);
      r.av.textContent = initials(p.name || p.identity);
      r.nm.textContent = p.name || p.identity;
      if (p === lp) {
        const you = document.createElement('span');
        you.className = 'you';
        you.textContent = ` (${T.you})`;
        r.nm.appendChild(you);
      }
      r.st.textContent = muted ? T.mutedShort : '';   // speaking = the row's frame lights up (CSS)
      r.li.dataset.identity = p.identity;
      r.li.dataset.name = p.name || p.identity;
      r.li.classList.toggle('me', p === lp);
      const canUnmute = muted && ownerMuted.has(p.identity);
      r.bMute.hidden = muted && !canUnmute;   // a self-muted person stays in control
      r.bMute.dataset.act = muted ? 'unmute' : 'mute';
      r.bMute.textContent = muted ? 'Unmute' : 'Mute';
      if (ul.children[i] !== r.li) ul.insertBefore(r.li, ul.children[i] || null);
    });
    for (const [id, r] of rows) {
      if (!seen.has(id)) { r.li.remove(); rows.delete(id); }
    }
    syncMeters(ps);
    const on = lp.isMicrophoneEnabled;
    $('muteBtn').setAttribute('aria-pressed', String(!on));
    $('muteBtn').classList.toggle('off', !on);
    $('muteLbl').textContent = on ? T.mute : T.unmute;
  }

  // ------------------------------------------------------------ visualizer
  // A ring of frequency bars around each avatar, fed only by that person's
  // own microphone track: your ring moves with your voice, theirs with theirs.
  // Analysers listen to the tracks LiveKit already has (the local mic, and the
  // remote tracks the <audio> elements play); nothing is sent anywhere and the
  // tap goes into a zero-gain sink, so nothing is heard twice.
  const BARS = 40;                 // around the avatar, mirrored left/right
  const HALF = BARS / 2;
  const R_RING = 23.5;             // just outside the 42px avatar (CSS px)
  const BAR_MAX = 7;
  const FRAME_MS = 33;             // ~30 fps is plenty for a level meter
  const meters = new Map();        // identity -> { mst, src, an, bins, lvl }
  let sink = null;
  let raf = 0;
  let lastDraw = 0;
  const calm = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  const css = getComputedStyle(document.documentElement);
  const C_SEAL = css.getPropertyValue('--seal').trim() || '#2bd4e8';
  const C_LINE = css.getPropertyValue('--line-2').trim() || '#525C70';
  const C_WARN = css.getPropertyValue('--warn').trim() || '#D2685C';

  function micTrack(p) {
    const pub = p.getTrackPublication(LK.Track.Source.Microphone);
    return pub && pub.track ? pub.track.mediaStreamTrack : null;
  }

  function dropMeter(id) {
    const m = meters.get(id);
    if (!m) return;
    try { m.src.disconnect(); m.an.disconnect(); } catch (_) { /* already gone */ }
    meters.delete(id);
  }

  function syncMeters(ps) {
    if (!actx) return;
    const want = new Map(ps.map((p) => [p.identity, micTrack(p)]));
    for (const id of [...meters.keys()]) {
      if (want.get(id) !== meters.get(id).mst) dropMeter(id);   // left, or track replaced
    }
    for (const [id, mst] of want) {
      if (!mst || meters.has(id)) continue;
      try {
        if (!sink) {
          sink = actx.createGain();
          sink.gain.value = 0;
          sink.connect(actx.destination);   // keeps the graph pulled, adds no sound
        }
        const src = actx.createMediaStreamSource(new MediaStream([mst]));
        const an = actx.createAnalyser();
        an.fftSize = 256;                  // 128 bins, ~188 Hz each at 48 kHz
        an.smoothingTimeConstant = 0.7;
        src.connect(an);
        an.connect(sink);
        meters.set(id, { mst, src, an, bins: new Uint8Array(an.frequencyBinCount), lvl: new Float32Array(HALF) });
      } catch (_) { /* this participant just gets a still ring */ }
    }
    $('people').classList.toggle('viz-on', meters.size > 0);
    if (!raf) raf = requestAnimationFrame(frame);
  }

  function frame(t) {
    raf = 0;
    if (!room) return;
    raf = requestAnimationFrame(frame);
    if (t - lastDraw < FRAME_MS) return;
    lastDraw = t;
    for (const [id, r] of rows) draw(r, meters.get(id));
    drawLogo();
  }

  function draw(r, m) {
    const cv = r.cv;
    const size = cv.clientWidth;
    if (!size) return;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const px = Math.round(size * dpr);
    if (cv.width !== px) { cv.width = px; cv.height = px; }
    const g = cv.getContext('2d');
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, size, size);
    const c = size / 2;

    // per-bar level: speech band (~190 Hz .. 7.5 kHz), log-spaced, fast attack, slow decay
    let avg = 0;
    if (m && !r.muted) {
      m.an.getByteFrequencyData(m.bins);
      for (let k = 0; k < HALF; k++) {
        const bin = 1 + Math.round(Math.pow(k / (HALF - 1), 1.7) * 39);
        const v = Math.max(0, (m.bins[bin] / 255 - 0.2) / 0.8);
        m.lvl[k] = Math.max(v, m.lvl[k] * 0.84);
        avg += m.lvl[k];
      }
      avg /= HALF;
    } else if (m) {
      m.lvl.fill(0);
    }

    // base ring: quiet line, brighter with the voice, warm when muted
    g.beginPath();
    g.arc(c, c, R_RING, 0, Math.PI * 2);
    g.lineWidth = 1;
    g.strokeStyle = r.muted ? C_WARN : (avg > 0.02 ? C_SEAL : C_LINE);
    g.globalAlpha = r.muted ? 0.55 : Math.min(1, 0.45 + avg * 2);
    g.stroke();
    if (!m || r.muted || calm) { g.globalAlpha = 1; return; }

    // the bars, mirrored so the ring reads as one symmetric shape
    g.beginPath();
    for (let k = 0; k < HALF; k++) {
      const len = 0.6 + m.lvl[k] * BAR_MAX;
      const a = -Math.PI / 2 + ((k + 0.5) / HALF) * Math.PI;   // top -> bottom, right side
      for (const ang of [a, Math.PI - a]) {                    // and its mirror on the left
        const cos = Math.cos(ang), sin = Math.sin(ang);
        g.moveTo(c + cos * (R_RING + 2), c + sin * (R_RING + 2));
        g.lineTo(c + cos * (R_RING + 2 + len), c + sin * (R_RING + 2 + len));
      }
    }
    g.lineCap = 'round';
    g.lineWidth = 1.7;
    g.strokeStyle = C_SEAL;
    g.globalAlpha = Math.min(1, 0.35 + avg * 2.2);
    g.shadowColor = C_SEAL;
    g.shadowBlur = 2 + avg * 10;
    g.stroke();
    g.shadowBlur = 0;
    g.globalAlpha = 1;
  }

  // ------------------------------------------------------------ live logo
  // In the room the header ring talks with whoever is talking (you included):
  // per band it takes the loudest unmuted voice, the bars follow it, the core
  // swells and the outer ring turns. Silence leaves a resting ring at 30 % of
  // the logo's drawn shape. Outside the room it is the static logo again.
  const logo = {
    bars: $('ringBars'), outer: $('ringOuter'), core: $('ringCore'), halo: $('ringHalo'),
  };
  const LOGO_HALF = 22;            // bars per side, as drawn in index.php
  const LOGO_R0 = 18.5;
  const LOGO_BASE = 1.2;
  const LOGO_AMP = 6.3;
  const logoShape = [];            // the static logo's own profile x envelope
  const logoEnv = [];
  const logoBand = [];             // sides = low voice band, top/bottom = highs
  for (let k = 0; k < LOGO_HALF; k++) {
    const u = (k + 0.5) / LOGO_HALF;
    const p = 0.55 * Math.abs(Math.sin(0.55 * k + 0.3)) + 0.45 * Math.abs(Math.sin(1.35 * k + 1.1));
    logoEnv.push(Math.pow(Math.sin(Math.PI * u), 0.6));
    logoShape.push(p);
    logoBand.push(Math.round(Math.abs(u - 0.5) * 2 * (HALF - 1)));
  }
  const LOGO_STATIC = logo.bars ? logo.bars.getAttribute('d') : '';
  const roomLvl = new Float32Array(HALF);
  let spin = 0;

  function drawLogo() {
    if (!logo.bars) return;
    roomLvl.fill(0);
    for (const [id, m] of meters) {
      const r = rows.get(id);
      if (!r || r.muted) continue;
      for (let j = 0; j < HALF; j++) if (m.lvl[j] > roomLvl[j]) roomLvl[j] = m.lvl[j];
    }
    let avg = 0;
    for (let j = 0; j < HALF; j++) avg += roomLvl[j];
    avg /= HALF;
    logo.halo.setAttribute('opacity', (0.18 + avg * 0.55).toFixed(3));
    if (calm) return;              // reduced motion: only the glow changes
    let d = '';
    for (let k = 0; k < LOGO_HALF; k++) {
      const u = (k + 0.5) / LOGO_HALF;
      const L = LOGO_BASE + LOGO_AMP * logoEnv[k] * Math.min(1, Math.max(0.3 * logoShape[k], roomLvl[logoBand[k]] * 1.15));
      for (const deg of [-90 + u * 180, 270 - u * 180]) {
        const a = (deg * Math.PI) / 180, cos = Math.cos(a), sin = Math.sin(a);
        d += `M${(32 + LOGO_R0 * cos).toFixed(2)} ${(32 + LOGO_R0 * sin).toFixed(2)}`
          + `L${(32 + (LOGO_R0 + L) * cos).toFixed(2)} ${(32 + (LOGO_R0 + L) * sin).toFixed(2)}`;
      }
    }
    logo.bars.setAttribute('d', d);
    spin = (spin + avg * 0.8) % 360;   // ~15 deg/s at a normal speaking level
    logo.outer.setAttribute('transform', `rotate(${spin.toFixed(2)} 32 32)`);
    logo.core.setAttribute('r', (6.5 + avg * 2).toFixed(2));
    logo.halo.setAttribute('r', (8.5 + avg * 5).toFixed(2));
  }

  function resetLogo() {
    if (!logo.bars) return;
    logo.bars.setAttribute('d', LOGO_STATIC);
    logo.outer.removeAttribute('transform');
    logo.core.setAttribute('r', '6.5');
    logo.halo.setAttribute('r', '8.5');
    logo.halo.setAttribute('opacity', '.18');
    spin = 0;
  }

  function stopViz() {
    if (raf) cancelAnimationFrame(raf);
    raf = 0;
    resetLogo();
    for (const id of [...meters.keys()]) dropMeter(id);
    for (const r of rows.values()) r.li.remove();
    rows.clear();
    $('people').classList.remove('viz-on');
  }

  // ------------------------------------------------------------ app install
  // Installable as an app via manifest.webmanifest + sw.js. Chrome, Edge and
  // Android offer it through beforeinstallprompt; iPhone has no such API, only
  // Share > Add to Home Screen, so it gets a hint instead.
  if ('serviceWorker' in navigator) {
    navigator.serviceWorker.register('sw.js').catch(() => { /* still works as a page */ });
  }
  const standalone = window.matchMedia('(display-mode: standalone)').matches || navigator.standalone === true;
  let installPrompt = null;
  window.addEventListener('beforeinstallprompt', (e) => {
    e.preventDefault();
    installPrompt = e;
    $('installBtn').hidden = false;
  });
  $('installBtn').addEventListener('click', async () => {
    if (!installPrompt) return;
    installPrompt.prompt();
    try { await installPrompt.userChoice; } catch (_) { /* dismissed */ }
    installPrompt = null;
    $('installBtn').hidden = true;
  });
  window.addEventListener('appinstalled', () => { $('installBtn').hidden = true; });
  const iOS = /iPad|iPhone|iPod/.test(navigator.userAgent) || (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1);
  if (iOS && !standalone) $('iosHint').hidden = false;

  // ------------------------------------------------------------ notifications
  // "Tell me when someone joins", per device. Needs the service worker (sw.js)
  // and a browser with Web Push; on iPhone only inside the installed app.
  const canPush = 'serviceWorker' in navigator && 'PushManager' in window && 'Notification' in window;

  function b64urlBytes(s) {
    const raw = atob(s.replace(/-/g, '+').replace(/_/g, '/') + '='.repeat((4 - (s.length % 4)) % 4));
    return Uint8Array.from(raw, (c) => c.charCodeAt(0));
  }
  async function pushSub() {
    try { return await (await navigator.serviceWorker.ready).pushManager.getSubscription(); } catch (_) { return null; }
  }

  // Its own card, under the join card and under the room, so it can be set
  // from outside the room too (owner, 2026-11-09).
  function placeNotify() {
    $('notifyCard').hidden = !(notifyAllowed && (!$('join').hidden || !$('room').hidden));
  }
  /** A join on this device in the last 30 days: notify.php needs that proof to subscribe. */
  function freshGrant() {
    try {
      const d = JSON.parse(atob((store.get('voice.grant') || '').split('.')[0].replace(/-/g, '+').replace(/_/g, '/')));
      return Date.now() / 1000 - (d.t || 0) < 30 * 86400 - 60;
    } catch (_) {
      return false;
    }
  }

  async function renderNotify() {
    const btn = $('notifyBtn');
    const info = $('nInfo');
    if (window.voiceRoomTray) {   // the Windows app: its tray icon notifies; the same setting as its tray menu item
      notifyAllowed = typeof window.voiceRoomNotify === 'function';   // Windows app before 2.3: no switch
      placeNotify();
      if (!notifyAllowed) return;
      let on = false;
      try { on = !!(await window.voiceRoomNotify('state')); } catch (_) { /* shows off */ }
      btn.disabled = false;
      btn.setAttribute('aria-checked', String(on));
      // no status line here (owner, 2026-11-09), only why "on" does nothing yet
      info.textContent = on && !store.get('voice.grant') ? 'It starts once you have joined the room on this computer.' : '';
      info.hidden = info.textContent === '';
      return;
    }
    notifyAllowed = true;
    placeNotify();
    info.hidden = false;
    if (!canPush) {
      btn.disabled = true;
      btn.setAttribute('aria-checked', 'false');
      info.textContent = iOS && !standalone
        ? 'On iPhone this works in the installed app: Share > Add to Home Screen.'
        : "This browser can't show notifications.";
      return;
    }
    if (Notification.permission === 'denied') {
      btn.disabled = true;
      btn.setAttribute('aria-checked', 'false');
      info.textContent = 'Notifications are blocked for this site in your browser settings.';
      return;
    }
    const on = Notification.permission === 'granted' && !!store.get('voice.notify') && !!(await pushSub());
    btn.setAttribute('aria-checked', String(on));
    if (!on && (!store.get('voice.vapid') || !freshGrant())) {   // switching on needs a recent join here; off always works
      btn.disabled = true;
      info.textContent = 'Join the room once on this device, then switch this on.';
      return;
    }
    btn.disabled = false;
    info.textContent = on ? 'On for this device, even when the room is closed.' : 'Off for this device.';
  }

  $('notifyBtn').addEventListener('click', async () => {
    const btn = $('notifyBtn');
    const turnOn = btn.getAttribute('aria-checked') !== 'true';
    btn.disabled = true;
    if (window.voiceRoomTray && typeof window.voiceRoomNotify === 'function') {   // the Windows app's own setting, no Web Push
      try { await window.voiceRoomNotify(turnOn ? 'on' : 'off'); } catch (_) { /* renderNotify shows the real state */ }
      await renderNotify();
      return;
    }
    try {
      if (turnOn) {
        if (await Notification.requestPermission() !== 'granted') { await renderNotify(); return; }
        const reg = await navigator.serviceWorker.ready;
        const sub = (await reg.pushManager.getSubscription())
          || await reg.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: b64urlBytes(store.get('voice.vapid')) });
        const r = await fetch('notify.php', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ action: 'subscribe', grant: store.get('voice.grant'), subscription: sub.toJSON() }),
          cache: 'no-store',
        });
        const j = await r.json().catch(() => ({}));
        if (!r.ok || !j.sid) throw new Error(j.error || String(r.status));
        store.set('voice.notify', j.sid);
      } else {
        const sub = await pushSub();
        if (sub) await sub.unsubscribe().catch(() => {});
        await fetch('notify.php', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ action: 'unsubscribe', grant: store.get('voice.grant'), sid: store.get('voice.notify') }),
          cache: 'no-store',
        }).catch(() => {});
        store.del('voice.notify');
      }
    } catch (_) {
      $('nInfo').textContent = "Couldn't change this right now. Please try again.";
      btn.disabled = false;
      return;
    }
    await renderNotify();
  });
  // Windows app: the tray menu can flip the same setting; show it when you come back to the window.
  window.addEventListener('focus', () => { if (window.voiceRoomTray && !$('notifyCard').hidden) renderNotify(); });
  renderNotify();   // the switch under the join card from the start
})();
