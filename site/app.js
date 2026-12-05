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
    // why the microphone failed, one line per cause (mic-ux proposals, applied 2026-11-12 on his «Apply»)
    micDenied: "No microphone access, so the others can't hear you. Allow it in your browser settings, then click Enable microphone.",
    micNotFound: 'No microphone found. Plug one in (or switch it on in your system settings), then click Enable microphone.',
    micInUse: 'Your microphone is busy in another app (a call, a recorder). Close that app, then click Enable microphone.',
    micFailed: 'The microphone could not start. Click Enable microphone to try again.',
    micPreBlocked: 'Your browser is blocking the microphone for this site. Click the padlock in the address bar, set Microphone to Allow, then join.',
    leftSelf: 'You left the room.', removed: 'You were removed from the room.', lost: 'Connection lost.',
    sdkMissing: "The page didn't load completely. Please reload.",
    loggedOut: 'Your individual login no longer works, so you were logged out. Log in again, or use the general login with the room password.',
    badLogin: 'Wrong name or password.',
    ownerPaused: 'Signing in as owner with the password is paused after too many wrong tries. Use your owner link: it opens it again.',
    badLink: "That personal link doesn't work. Ask the owner for a new one.",
    linkUsed: 'This link was already used to choose a password. Log in with your name and that password.',
    pwShort: 'Please enter a password.',   // any length, any characters, only not empty (owner, 2026-11-09)
    pwMismatch: "The two passwords don't match.",
    pwSaved: 'Password saved. You are logged in.',
    nameTaken: 'That name is taken. Choose another one.',
    needCurrent: 'Enter your current password to save changes.',
    wrongCurrent: 'Wrong current password.',
    saved: 'Saved.',
    savedPw: 'Saved. On your other devices, log in again with the new password.',
    ownerOutAll: 'Signed out as owner on all devices.',
    micNone: 'No microphone available',
    micUnnamed: 'Microphone',
    micBack: "That microphone didn't work, so you're still on the one before.",
    micLost: "That microphone didn't work. Choose another one.",
    outUnnamed: 'Loudspeaker',
    outBack: "That loudspeaker didn't work, so you're still on the one before.",
    // noise suppression (2026-11-17)
    nsOff: 'Nothing is filtered: for music or a quiet room.',
    nsStandard: "Your browser's filter: steady noise like a fan.",
    nsStrong: 'Keeps your voice, drops typing, fans and traffic. Runs on this device.',
    nsFail: "Strong noise suppression doesn't work in this browser, so Standard is on.",
    // rooms (2026-11-11)
    roomGone: 'That room is closed or no longer exists.',
    unlocking: 'Unlocking…',
    noE2ee: "This browser can't join private rooms: it has no end-to-end encryption. Use a current Chrome, Edge, Firefox or Safari, or the app.",
    privNote: 'Private room, end-to-end encrypted: its password never leaves this device.',
    openPrivNote: 'Open room: no password needed. Not end-to-end encrypted.',
    encNote: 'End-to-end encrypted: its password never leaves this device.',
    privAskOpen: 'Without a password, anyone with the link can join your room and listen, and it is not end-to-end encrypted. Make it open?',
    privMadeOpen: 'Your open room is ready. Anyone with its link can join.',
    privNowOpen: 'Your room is open now. Everyone who was in it was disconnected.',
    privLocked: 'Your room has a password now and is end-to-end encrypted. Everyone who was in it was disconnected.',
    privIsOpen: 'Right now your room is open: no password, not encrypted.',
    privIsLocked: 'Right now your room has a password and is end-to-end encrypted.',
    nothingChanged: 'Nothing changed.',
    privIsListed: 'Everyone sees it in the room list.',
    privIsUnlisted: 'Only people with its link find it.',
    privListBtn: 'Show it in the room list',
    privUnlistBtn: 'Hide it from the room list',
    privListedNow: 'Your room is in the room list now: everyone sees it.',
    privUnlistedNow: 'Your room is hidden from the room list now: only people with its link find it.',
    privNamed: 'Saved. Your room is called %s now; its link changed with it, and the old link still works.',
    badRoomName: 'The name must be 1 to 32 characters.',
    openNote: 'Open room: no password needed.',
    subOpen: 'Open room · no password needed',
    nameLogin: 'That name belongs to an individual login. Log in with it, or choose another name.',
    nameUsed: 'Someone already uses that name right now. Choose another one.',
    nameRoom: 'That name belongs to a room. Choose another one.',
    privMade: 'Your private room is ready. Send its link and password to whoever you want in it.',
    privChanged: 'New password set. Everyone who was in your room was disconnected.',
    privGone: 'Your private room is deleted.',
    privAskDelete: 'Delete your private room? Everyone in it is disconnected.',
    copied: 'Link copied.',
    nobodyIn: 'Nobody in it',
    onePersonIn: '1 person in it',
    peopleIn: '%d people in it',
    copiedRoom: 'Link to %s copied.',
    copyByHand: 'Copy this link: %s',
    e2eeErr: "Someone's audio couldn't be decrypted. They may be using an old password of this room.",
    e2eeWho: (names) => `${names.length === 1 ? `${names[0]}'s audio` : `Audio from ${names.slice(0, -1).join(', ')} and ${names[names.length - 1]}`} can't be decrypted. They may be using an old password of this room.`,
    // contacts and calls (2026-11-24, CALLS.md)
    cSent: "Request sent to %s. Once they accept, you're in each other's contacts.",
    cConnected: '%s had asked you too: you are connected now.',
    cAccepted: '%s is in your contacts now.',
    cRemoved: '%s is no longer in your contacts.',
    cAskRemove: 'Remove %s from your contacts? You go from theirs too.',
    cSelf: "That's your own name.",
    cAlready: 'You are connected already.',
    cFull: 'Too many: at most 200 contacts and 20 open requests.',
    cGone: 'That request is no longer there.',
    cNotPair: "you're not in their contacts",   // the owner sees every account (owner, 2026-11-24: «Owner sees all also»)
    callsTooMany: 'You have rung 30 times in the last hour. Please try again later.',
    callNotIn: 'You can call only from inside this room, logged in as yourself.',
    callBusy: "Couldn't check the room just now. Please try again.",
    callOver: 'This call is over.',
    callLogin: 'That call was for an individual login: log in, and calls ring here.',
  };

  let room = null;
  let notifyAllowed = false;   // the notification switch may show (see placeNotify)
  let actx = null;   // one AudioContext for every participant's visualizer
  // The limiter that everything this page plays through an AudioContext goes through last: the voices above 50 %
  // (applyVolume), the plops and the ring in a room (audio plan 2026-11-25, measure 2; Gianson: «add the limiter»).
  // Before it, a voice arriving with peaks of -4 dBFS clipped at 100 % (+2 dBFS), one at -1 dBFS already from 75 %.
  // One DynamicsCompressorNode per AudioContext: threshold -6 dB, no knee, ratio 20, attack 3 ms, release 250 ms (Voice
  // Room Research's bench: no clipping left, every peak at or below -0.6 dBFS). Below the threshold it adds its
  // automatic makeup gain (about +3.4 dB with these settings), so every gain in front of it is multiplied by
  // out().gain (0.675) and 100 % stays twice as loud as 50 %. What passes it comes out 6 ms later (its lookahead).
  const outs = new WeakMap();   // AudioContext -> { node, gain }
  function out(ctx) {
    let o = outs.get(ctx);
    if (!o) {
      try {
        const n = ctx.createDynamicsCompressor();
        n.threshold.value = -6;
        n.knee.value = 0;
        n.ratio.value = 20;
        n.attack.value = 0.003;
        n.release.value = 0.25;
        n.connect(ctx.destination);
        o = { node: n, gain: 0.675 };
      } catch (_) {
        o = { node: ctx.destination, gain: 1 };   // no limiter to be had: straight out, as before
      }
      outs.set(ctx, o);
    }
    return o;
  }
  // contacts and calls (CALLS.md, 2026-11-24): the state that code above the calls sections touches too
  let contacts = { contacts: [], incoming: [], outgoing: [] };   // the address book, as join.php last listed it
  const rings = new Map();      // calls ringing for you here: id -> ring (ringShow)
  const outCalls = new Map();   // calls you rang from the room you are in: id -> {id, to, name, state, end}

  // ------------------------------------------------------------ join and leave sounds
  // A plop when someone joins the room you are in, the same plop backwards when someone leaves (owner
  // 2026-11-17: «create plopp sound for some one joining», «use this as plop sound», «play it in reverse
  // when someone leaves», «keep it high quality», «make it sound immeaditly when some one drops out»).
  // /plopp-join.wav and /plopp-leave.wav (sounds/make.py: the owner's file, 44.1 kHz 16-bit stereo, only
  // the silence before the pop cut), decoded once into actx, which the Join tap started. Someone whose
  // connection dies is reported "lost" by the media server within seconds, long before it drops them
  // (about 20 s): the leave plop plays then, once; should they come back after all, the join plop.
  // Only for people seen alive since this device joined (they joined meanwhile, or their audio was seen
  // arriving): someone whose connection was already dead when you came in is still listed for a while,
  // sometimes with an old "excellent", and leaving them out spares you a plop for a ghost.
  // The Android app does the same (VoiceService sfx*).
  const sfx = { join: null, leave: null, loading: false, last: 0, quietUntil: 0, gone: new Set(), alive: new Set() };
  function sfxStart() {
    sfx.quietUntil = performance.now() + 1500;
    sfx.gone.clear();
    sfx.alive.clear();
    sfxWatchStart();
    if (sfx.loading || !actx) return;
    sfx.loading = true;
    const get = (u) => fetch(u)
      .then((res) => { if (!res.ok) throw new Error(u); return res.arrayBuffer(); })
      .then((b) => new Promise((ok, no) => actx.decodeAudioData(b, ok, no)));
    // ?v=: a new sound is fetched at once, not taken from the browser's cache (2: Pop_4, 2026-11-17)
    Promise.all([get('/plopp-join.wav?v=2'), get('/plopp-leave.wav?v=2')])
      .then(([j, l]) => { sfx.join = j; sfx.leave = l; })
      .catch(() => { sfx.loading = false; });   // tried again at the next join
  }
  function sfxQuiet(ms) { sfx.quietUntil = performance.now() + ms; }
  function sfxPlay(which) {
    const now = performance.now();
    if (!actx || !sfx[which] || now < sfx.quietUntil || now - sfx.last < 700) return;
    sfx.last = now;
    if (actx.state === 'suspended') actx.resume().catch(() => {});
    const src = actx.createBufferSource();
    src.buffer = sfx[which];
    const g = actx.createGain();
    const o = out(actx);
    g.gain.value = 0.6 * Math.min(1, volume / VOL_NORMAL) * o.gain;   // follows the volume row: 0 % is silent too
    src.connect(g).connect(o.node);
    if (g.gain.value > 0) sfxGate(src.buffer.duration + (actx.outputLatency || actx.baseLatency || 0) + 0.3);
    src.start();
  }
  // The plop must never reach the others through your microphone (owner, 2026-11-17: «make sure the entry
  // sound can not echo up»). Not every browser's echo canceller counts a page's own sounds, so for the
  // plop, the time it takes to come out and 0.3 s of room echo, the microphone sends silence. Not a mute:
  // nobody sees one. With Strong it's RNNoise's output that is silenced; without, the microphone itself,
  // and then a mute pressed in between stays a mute (LiveKit owns that track's switch while muted).
  let sfxGateTimer = null;
  let sfxGated = null;   // { local, sent, processed }: the track sent silent now
  function sfxGate(seconds) {
    const pub = room && room.localParticipant.getTrackPublication(LK.Track.Source.Microphone);
    const t = pub && pub.track;
    if (!sfxGated) {
      if (!t || t.isMuted || !t.mediaStreamTrack) return;   // nothing goes out anyway
      sfxGated = { local: t, sent: t.mediaStreamTrack, processed: !!(t.getProcessor && t.getProcessor()) };
      sfxGated.sent.enabled = false;
    }
    clearTimeout(sfxGateTimer);
    sfxGateTimer = setTimeout(sfxUngate, Math.round(seconds * 1000));
  }
  function sfxUngate() {
    clearTimeout(sfxGateTimer);
    sfxGateTimer = null;
    const g = sfxGated;
    sfxGated = null;
    if (g && (g.processed || !g.local.isMuted)) g.sent.enabled = true;
  }
  const sfxId = (p) => (p && p.identity) || '';
  function sfxArrived(p) { const id = sfxId(p); sfx.gone.delete(id); sfx.alive.add(id); sfxPlay('join'); }
  function sfxLeft(p) {
    const id = sfxId(p);
    const wasAlive = sfx.alive.delete(id);
    if (sfx.gone.delete(id) || !wasAlive) return;   // played when the connection was lost, or a ghost
    sfxPlay('leave');
  }
  function sfxDropped(id) { if (sfx.alive.delete(id)) { sfx.gone.add(id); sfxPlay('leave'); } }
  function sfxSeen(id) {
    if (sfx.gone.delete(id)) sfxPlay('join');   // back after all
    sfx.alive.add(id);
  }
  // Faster than "lost": the moment someone's connection dies, their audio stops arriving. While their
  // microphone is on, packets keep coming even in silence (Opus sends a little every 400 ms), so 2.5 s
  // without any means gone. A muted microphone sends nothing and is left to "lost" and the drop. When
  // everyone's audio stops at once, it is this device's own connection, not them: no plop then.
  const DROP_MS = 2500;
  let sfxTimer = null;
  function sfxWatchStop() { clearInterval(sfxTimer); sfxTimer = null; }
  function sfxWatchStart() {
    sfxWatchStop();
    const seen = new Map();   // identity -> [packets received, when the count last grew]
    sfxTimer = setInterval(async () => {
      const r = room;
      if (!r || r.state !== 'connected') return;
      const now = performance.now();
      const stalled = [];
      let live = 0;
      for (const p of r.remoteParticipants.values()) {
        const pub = p.getTrackPublication(LK.Track.Source.Microphone);
        const t = pub && pub.track;
        const id = sfxId(p);
        if (!t || pub.isMuted || !t.receiver) {   // nothing to check: taken as alive
          seen.delete(id);
          if (!sfx.gone.has(id)) sfx.alive.add(id);
          continue;
        }
        let n = -1;
        try {
          (await t.receiver.getStats()).forEach((x) => { if (x.type === 'inbound-rtp') n = x.packetsReceived; });
        } catch (_) { continue; }
        if (!(n >= 0)) continue;
        const prev = seen.get(id);
        if (!prev || n !== prev[0]) {
          seen.set(id, [n, now]);
          live++;
          if (prev) sfxSeen(id);   // audio flowing since we started watching: alive (again)
        } else if (now - prev[1] > DROP_MS) {
          stalled.push(id);
        }
      }
      if (room !== r || (stalled.length > 1 && !live)) return;   // all at once: our own connection
      for (const id of stalled) sfxDropped(id);
    }, 1000);
  }
  function sfxQuality(q, p) {
    if (!room || !p || p === room.localParticipant) return;
    const id = sfxId(p);
    if (q === 'lost') sfxDropped(id);
    else if (sfx.gone.has(id) && (q === 'excellent' || q === 'good' || q === 'poor')) sfxSeen(id);   // back after all
  }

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
    $('contacts').hidden = true;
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

  // The room drop-down (owner, 2026-11-12: «almost not readable the selected. show if its acutally private
  // or open. show the count of users in the room easier readable», then «make it a dropdown but a good
  // one»): our own instead of the browser's, whose highlight colours a page can't set. The closed field
  // shows the chosen room; the open panel one option per room: name, how many are in it, and badges for
  // what kind of room it is. A listbox: arrows, Home/End, Enter, Escape; a click outside closes it.
  function roomBadges(r) {   // what the room is (not what this visitor must type): the owner sees "Password" too
    const b = [];
    if (r.kind === 'private') {
      b.push(['private', 'Private'], r.e2ee ? ['lock', 'Encrypted'] : ['open', 'Open']);
    } else if (r.kind === 'owner') {
      b.push(r.e2ee ? ['lock', 'Encrypted'] : r.own ? ['lock', 'Password'] : ['open', 'Open']);
    } else if (r.pw) {
      b.push(['lock', 'Password']);   // the main room, for guests (the general login)
    }
    if (r.listed === false) b.push(['unlisted', 'Unlisted']);   // only its owner sees it in the list
    if (r.mine) b.push(['yours', 'Yours']);
    return b;
  }
  function peopleText(r) {
    if (typeof r.people !== 'number') return '';   // counts only for logged-in people (join.php)
    return r.people === 0 ? T.nobodyIn : r.people === 1 ? T.onePersonIn : T.peopleIn.replace('%d', String(r.people));
  }
  const el = (tag, cls, text) => {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  };
  function fillBadges(box, r) {
    box.replaceChildren(...roomBadges(r).map(([cls, text]) => el('span', `rb ${cls}`, text)));
  }
  function fillMeta(m, r) {   // "2 people in it" under the name, with a green dot when someone is there
    const who = peopleText(r);
    m.textContent = who;
    m.hidden = who === '';
    m.classList.toggle('busy', r.people > 0);
  }
  function roomOption(r, i) {
    const li = el('li', 'roomopt');
    li.id = `ro-${r.id}`;
    li.setAttribute('role', 'option');
    li.dataset.id = r.id;
    li.dataset.i = String(i);
    const check = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    check.setAttribute('viewBox', '0 0 16 16');
    check.setAttribute('class', 'rcheck');
    check.setAttribute('aria-hidden', 'true');
    check.innerHTML = '<path d="M3 8.5l3.2 3.2L13 4.8"/>';
    const txt = el('span', 'rsel-txt');
    const meta = el('span', 'rmeta');
    fillMeta(meta, r);
    txt.append(el('span', 'rname', r.name), meta);
    const bs = el('span', 'rbadges');
    fillBadges(bs, r);
    li.append(check, txt, bs);
    return li;
  }
  const roomBtn = $('roomBtn');
  const roomPop = $('roomList');
  let roomActive = -1;   // the option the keyboard is on while the panel is open
  function setActive(i) {
    const opts = roomPop.children;
    if (!opts.length) return;
    roomActive = Math.max(0, Math.min(opts.length - 1, i));
    for (const o of opts) o.classList.toggle('active', Number(o.dataset.i) === roomActive);
    const o = opts[roomActive];
    roomPop.setAttribute('aria-activedescendant', o.id);
    o.scrollIntoView({ block: 'nearest' });
  }
  // At most 4 rooms in view, the rest by scrolling (owner, 2026-11-12: «make it scrollable if its more
  // than 4 rooms»): the panel is cut after the 4th option, measured, since an option is one or two lines
  // high depending on the screen; a fade at the bottom says there is more until you reach the end.
  const ROOMS_IN_VIEW = 4;
  function fitRooms() {
    const opts = roomPop.children;
    if (opts.length <= ROOMS_IN_VIEW) {
      roomPop.style.maxHeight = '';
      roomPop.classList.remove('more');
      return;
    }
    const cs = getComputedStyle(roomPop);
    const last = opts[ROOMS_IN_VIEW - 1];
    const px = last.offsetTop + last.offsetHeight + parseFloat(cs.paddingBottom)
      + parseFloat(cs.borderTopWidth) + parseFloat(cs.borderBottomWidth);   // border-box
    roomPop.style.maxHeight = `min(70vh, ${Math.ceil(px)}px)`;
    moreRooms();
  }
  function moreRooms() {   // the fade at the bottom, while there is more below
    roomPop.classList.toggle('more', roomPop.scrollTop + roomPop.clientHeight < roomPop.scrollHeight - 2);
  }
  roomPop.addEventListener('scroll', moreRooms, { passive: true });
  function openRooms() {
    if (!roomPop.hidden) return;
    roomPop.hidden = false;
    roomBtn.setAttribute('aria-expanded', 'true');
    fitRooms();
    setActive(Math.max(0, rooms.findIndex((r) => r.id === roomId)));
    moreRooms();
    roomPop.focus();
  }
  function closeRooms(focusField) {
    if (roomPop.hidden) return;
    roomPop.hidden = true;
    roomBtn.setAttribute('aria-expanded', 'false');
    roomPop.removeAttribute('aria-activedescendant');
    if (focusField) roomBtn.focus();
  }
  roomBtn.addEventListener('click', () => { if (roomPop.hidden) openRooms(); else closeRooms(false); });
  roomBtn.addEventListener('keydown', (ev) => {
    if (['ArrowDown', 'ArrowUp', 'Enter', ' '].includes(ev.key)) { ev.preventDefault(); openRooms(); }
  });
  roomPop.addEventListener('keydown', (ev) => {
    const go = { ArrowDown: roomActive + 1, ArrowUp: roomActive - 1, Home: 0, End: rooms.length - 1, PageDown: roomActive + 5, PageUp: roomActive - 5 }[ev.key];
    if (go !== undefined) { ev.preventDefault(); setActive(go); return; }
    if (ev.key === 'Enter' || ev.key === ' ') {
      ev.preventDefault();
      if (rooms[roomActive]) chooseRoom(rooms[roomActive].id);
      closeRooms(true);
    } else if (ev.key === 'Escape') {
      ev.preventDefault();
      closeRooms(true);
    } else if (ev.key === 'Tab') {
      closeRooms(false);
    }
  });
  roomPop.addEventListener('mousemove', (ev) => {
    const o = ev.target.closest('.roomopt');
    if (o && Number(o.dataset.i) !== roomActive) setActive(Number(o.dataset.i));
  });
  roomPop.addEventListener('click', (ev) => {
    const o = ev.target.closest('.roomopt');
    if (!o) return;
    chooseRoom(o.dataset.id);
    closeRooms(true);
  });
  document.addEventListener('click', (ev) => { if (!ev.target.closest('.rsel')) closeRooms(false); });
  function chooseRoom(id) {
    if (id === roomId) return;
    roomId = id;
    store.set('voice.room', roomId);
    $('roomPw').value = '';
    msg('joinMsg', '');
    renderRooms();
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
    $('roomRow').hidden = rooms.length < 2;
    if (rooms.length < 2) closeRooms(false);
    const sig = JSON.stringify([login, rooms]);
    if (sig !== roomSig) {
      roomSig = sig;
      roomPop.replaceChildren(...rooms.map(roomOption));
      if (!roomPop.hidden) { fitRooms(); setActive(roomActive); }   // refreshed while open: stay where you were
    }
    for (const o of roomPop.children) o.setAttribute('aria-selected', String(o.dataset.id === roomId));
    const r = chosen();
    $('roomBtnName').textContent = r.name;   // the closed field: the chosen room, its people, its badges
    fillMeta($('roomBtnMeta'), r);
    fillBadges($('roomBtnBadges'), r);
    $('roomLinkBtn').hidden = !r.link;   // every room's link; a private room's only for its owner (join.php decides)
    $('roomPwFields').hidden = !login || !r.pw;   // logged in: only where the room asks
    $('guestPwRow').hidden = !!login || !r.pw;     // a guest: not for an open room (owner, 2026-11-11)
    const note = r.kind === 'private' ? (r.e2ee ? T.privNote : T.openPrivNote)
      : r.e2ee ? T.encNote : (r.kind === 'owner' && !r.own) ? T.openNote : '';
    $('roomNote').hidden = note === '';
    $('roomNote').textContent = note;
    // the line above the title says what the chosen room is (Fable review 2026-12-02: the open public
    // room showed «Private · password protected»); open = the same rooms that get openNote
    const sub = $('roomSub');
    sub.dataset.def ??= sub.textContent;
    sub.textContent = r.kind === 'owner' && !r.e2ee && !r.own ? T.subOpen : sub.dataset.def;
  }
  // Copy a room's link (owner, 2026-11-12): the one chosen in the picker, or the one you are in
  async function copyRoomLink(r, where) {
    if (!r || !r.link) return;
    try {
      await navigator.clipboard.writeText(r.link);
      msg(where, T.copiedRoom.replace('%s', r.name));
    } catch (_) {
      msg(where, T.copyByHand.replace('%s', r.link));   // no clipboard here: show it to copy by hand
    }
  }
  $('roomLinkBtn').addEventListener('click', () => copyRoomLink(chosen(), 'joinMsg'));
  $('roomCopyBtn').addEventListener('click', () => copyRoomLink(current, 'roomMsg'));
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
    $('privPwLabel').textContent = !myRoom ? 'Password for your room (empty: an open room)'
      : myRoom.open ? 'Password (empty: it stays open)' : 'New password (empty: make it open)';
    $('privSave').textContent = myRoom ? 'Save' : 'Create private room';
    $('privState').hidden = !myRoom;
    $('privState').textContent = myRoom ? `${myRoom.open ? T.privIsOpen : T.privIsLocked} ${myRoom.listed ? T.privIsListed : T.privIsUnlisted}` : '';
    $('privListedRow').hidden = !!myRoom;   // chosen when creating it; afterwards the switch below the link
    $('privListBtn').textContent = myRoom && myRoom.listed ? T.privUnlistBtn : T.privListBtn;
    $('privWarn').hidden = !myRoom;
    $('privDelete').hidden = !myRoom;
    $('privNameForm').hidden = !myRoom;
    $('privName').value = myRoom ? (myRoom.label || '') : '';
    $('privName').placeholder = `${loginName || 'Your'}'s room`;
  }
  // its own name (owner, 2026-11-12): in the room list and in its link; empty = "<your name>'s room"
  $('privNameForm').addEventListener('submit', async (ev) => {
    ev.preventDefault();
    const name = $('privName').value.trim();
    if (name.length > 32) { msg('privMsg', T.badRoomName, true); $('privName').focus(); return; }
    try {
      const [r, j] = await post({ private: 'name', login, name });
      if (r.status === 401) { setLogin(null); showCard('join'); msg('joinMsg', T.loggedOut, true); return; }
      if (!r.ok || !j.room) { msg('privMsg', j.message || T.server, true); $('privName').select(); return; }
      renderPrivate(j.room);
      msg('privMsg', T.privNamed.replace('%s', j.room.name));
      loadRooms();
    } catch (_) {
      msg('privMsg', T.network, true);
    }
  });
  $('privForm').addEventListener('submit', async (ev) => {
    ev.preventDefault();
    const pw = $('privPw').value;
    if (pw !== $('privPw2').value) { msg('privMsg', T.pwMismatch, true); $('privPw2').select(); return; }
    const had = !!myRoom;
    const wasOpen = !!(myRoom && myRoom.open);
    if (!pw) {   // no password: an open room (owner, 2026-11-11), after saying what that means
      if (wasOpen) { msg('privMsg', T.nothingChanged); return; }
      if (!window.confirm(T.privAskOpen)) return;
      $('privSave').disabled = true;
      try {
        const [r, j] = await post({ private: 'set', login, open: true, listed: $('privListed').checked });
        if (r.status === 401) { setLogin(null); showCard('join'); msg('joinMsg', T.loggedOut, true); return; }
        if (!r.ok || !j.room) { msg('privMsg', r.status === 429 ? T.limited : T.server, true); return; }
        renderPrivate(j.room);
        msg('privMsg', had ? T.privNowOpen : T.privMadeOpen);
        loadRooms();
      } catch (_) {
        msg('privMsg', T.network, true);
      } finally {
        $('privSave').disabled = false;
      }
      return;
    }
    $('privSave').disabled = true;
    msg('privMsg', T.checking);
    try {
      const salt = b64u(crypto.getRandomValues(new Uint8Array(16)));
      const { auth } = await derive(pw, salt, privIter);
      const [r, j] = await post({ private: 'set', login, salt, iter: privIter, auth, listed: $('privListed').checked });
      if (r.status === 401) { setLogin(null); showCard('join'); msg('joinMsg', T.loggedOut, true); return; }
      if (!r.ok || !j.room) { msg('privMsg', r.status === 429 ? T.limited : T.server, true); return; }
      for (const id of ['privPw', 'privPw2']) $(id).value = '';
      renderPrivate(j.room);
      msg('privMsg', !had ? T.privMade : wasOpen ? T.privLocked : T.privChanged);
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
  // listed for everyone, or only through its link (owner, 2026-11-12)
  $('privListBtn').addEventListener('click', async () => {
    if (!myRoom) return;
    try {
      const [r, j] = await post({ private: 'listed', login, listed: !myRoom.listed });
      if (!r.ok || !j.room) { msg('privMsg', T.server, true); return; }
      renderPrivate(j.room);
      msg('privMsg', j.room.listed ? T.privListedNow : T.privUnlistedNow);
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
    const before = login;
    // the old account's proof for its stream and push subscription (calls), kept just long enough to switch
    // its rings off on this device (callsLoginChanged), also when that login no longer works
    const oldListen = changed ? (store.get('voice.listen') || session.get('voice.listen')) : null;
    for (const s of [store, session]) { s.del('voice.login'); s.del('voice.loginName'); }
    if (changed) for (const s of [store, session]) s.del('voice.listen');
    login = token || null;
    loginName = token ? (name || '') : null;
    if (token) {
      const s = remember ? store : session;
      s.set('voice.login', token);
      s.set('voice.loginName', loginName);
    }
    renderAccount();
    if (changed) {
      loadRooms();   // what the picker offers depends on who you are
      callsLoginChanged(before, oldListen);
    }
  }

  function renderAccount() {
    const inn = !!login;
    // 2.18.3 (2026-11-24): the name in a span of its own, so a long one is cut with "…" and the number of contact
    // requests after it stays in view (renderContactsBadge)
    if (inn) $('acctBtn').replaceChildren(el('span', 'acct-name', loginName || 'Logged in'));
    else $('acctBtn').textContent = 'Individual login';   // renderPill() refines it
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
    $('contactsBtn').hidden = !login;   // every account has an address book, the owner's too (2026-11-24)
    renderContactsBadge();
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
    for (const id of ['join', 'login', 'setup', 'account', 'private', 'contacts']) $(id).hidden = which !== id;
    renderPill();
    placeNotify();
    if (which === 'join') setTimeout(renderNotify, 0);
  }
  function showAccount() {
    showCard('account');
    $('accName').value = loginName || '';
    for (const id of ['accPw', 'accNew', 'accNew2']) $(id).value = '';
    msg('accountMsg', '');
    renderCallsRow();   // "Calls ring here" is in this card (2026-11-24)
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
        msg('loginMsg', r.status === 429 ? T.limited : r.status === 423 ? T.ownerPaused : T.badLogin, true);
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
    ownerKnown = true;
    takeCallFromHash();   // a ring's note for the owner: only now is it known who is logged in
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
    if (where.e2ee && !(LK.isE2EESupported && LK.isE2EESupported())) { msg('joinMsg', T.noE2ee, true); return; }
    // Created here, while the click still counts as a user gesture: after the
    // first await, iOS and Chrome may refuse to start an AudioContext.
    const AC = window.AudioContext || window.webkitAudioContext;
    if (!actx && AC) { try { actx = new AC(); } catch (_) { actx = null; } }
    if (actx && actx.state === 'suspended') actx.resume().catch(() => {});
    if (ns === 'strong') nsContext();   // Strong noise suppression's own one, in the same click
    busy(true);
    msg('joinMsg', T.checking);
    let j;
    let key = null;   // a private room's encryption key: made here, never sent
    try {
      const body = login === 'owner' ? { owner: true, device } : login ? { login, device } : { name, device };
      body.room = where.id;
      if (where.e2ee) {   // a private room with a password: unlock it here, the password stays on this device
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
        if (r.status === 409 && /^name_(login|used|room)$/.test(j.error || '')) {   // one namespace for all names (2026-11-12)
          msg('joinMsg', j.error === 'name_login' ? T.nameLogin : j.error === 'name_room' ? T.nameRoom : T.nameUsed, true);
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
      audioCaptureDefaults: Object.assign({ echoCancellation: true, noiseSuppression: ns === 'standard', autoGainControl: true },
        mic ? { deviceId: { exact: mic } } : {}),
      // 48 kbit/s Opus (fullband voice). RED (a backup copy of the previous
      // packet) comes from join.php: off on the Metanet SFU, where media runs
      // over TCP and is never lost, only delayed; on over UDP (LiveKit Cloud),
      // where a lost packet would otherwise be a gap. Not with encryption.
      // DTX (no packets in pauses) only when join.php says so: off by default since 2026-11-25, because
      // it cut or weakened the start of words after a pause.
      publishDefaults: { audioPreset: { maxBitrate: QUALITY[quality].high }, dtx: j.dtx === true, red: !!j.red && !e2ee },
    }, e2ee ? { e2ee } : {}));
    room = r;
    current = { id: j.room_id || 'main', name: j.room_name || '', e2ee: !!e2ee, private: /^x/.test(j.room_id || ''),
      mine: !!(roomById(j.room_id || '') || {}).mine,   // your own private room: you moderate it
      link: (roomById(j.room_id || '') || {}).link || null };   // to copy; a private room's only for its owner
    $('roomCopyBtn').hidden = !current.link;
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
      sfxStart();   // the people already in the room fill in now: no plop for them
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
    callsInRoom();   // "Call into this room", as soon as you are in it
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
      showMicRetry(false);
    } catch (err) {
      let ok = false;
      let last = err;
      if (mic) {   // the remembered microphone would not open: the default one, then
        delete r.options.audioCaptureDefaults.deviceId;
        try { await r.localParticipant.setMicrophoneEnabled(true); ok = true; } catch (e2) { last = e2; }
      }
      msg('roomMsg', ok ? '' : micErrorText(last), !ok);
      showMicRetry(!ok);   // one click retries without rejoining
    }
    try { await r.startAudio(); } catch (_) { /* banner below handles it */ }
    audioBanner();
    await rememberedOut();
    render();
    renderMics();
    renderOuts();
    renderNotify();
    ownerCheck();
  }

  // ------------------------------------------------------------ owner controls
  // Signed in as owner (the cookie the owner link sets)? Then every other
  // person's row gets Mute and Remove, in every room the owner is in, someone's
  // private room too (owner, 2026-11-17: «make sure owner has always rights to
  // mute and kick»); owner.php checks the cookie again for each action. Muted
  // people can unmute themselves; the owner can unmute only those the owner
  // muted (2026-11-09). Removed people can rejoin unless their link is revoked
  // or the room password changes.
  let isOwner = false;
  let modMine = false;          // in your own private room you mute and remove too (owner, 2026-11-12)
  let ownerMuted = new Set();   // identities the owner muted (owner.php), the only ones the owner may unmute
  async function ownerCheck() {
    modMine = !!(current && current.private && current.mine && login && login !== 'owner');
    if (modMine) {   // whom you muted in your room (join.php "mutes"); only those you may unmute
      try {
        const [r, j] = await post({ mutes: current.id, login });
        ownerMuted = new Set(r.ok && Array.isArray(j.muted) ? j.muted : []);
      } catch (_) { /* keep the last list */ }
      $('people').classList.add('owner');
      if (room) render();
      return;
    }
    try {
      const r = await fetch('owner.php', { cache: 'no-store', credentials: 'same-origin' });   // its list covers the private room the owner is in
      const j = await r.json();
      isOwner = !!j.owner;
      ownerMuted = new Set(Array.isArray(j.muted) ? j.muted : []);
    } catch (_) {
      isOwner = false;
    }
    $('people').classList.toggle('owner', isOwner);   // every room, private ones too (2026-11-17)
    if (room) render();
  }
  let ownerRecheck = null;   // after mutes and unmutes in the room: who may the owner unmute now?
  function ownerSoon() {
    if (!isOwner && !modMine) return;
    clearTimeout(ownerRecheck);
    ownerRecheck = setTimeout(ownerCheck, 700);
  }
  $('people').addEventListener('click', async (ev) => {
    const b = ev.target.closest('.oact');
    if (!b || !(isOwner || modMine)) return;
    const li = b.closest('.person');
    const action = b.classList.contains('kick') ? 'kick' : (b.dataset.act || 'mute');
    if (action === 'kick' && !window.confirm(`Remove ${li.dataset.name} from the room?`)) return;
    b.disabled = true;
    try {
      let r, j;
      if (modMine) {   // your own private room: join.php checks your login and that the room is yours
        [r, j] = await post({ moderate: action, login, room: current.id, identity: li.dataset.identity });
      } else {
        r = await fetch('owner.php', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ action, identity: li.dataset.identity, room: current ? current.id : 'main' }),
          cache: 'no-store',
          credentials: 'same-origin',
        });
        j = await r.json().catch(() => ({}));
      }
      msg('roomMsg', j.message || (r.ok ? '' : "That didn't work."), !r.ok);
    } catch (_) {
      msg('roomMsg', T.network, true);
    }
    b.disabled = false;
    ownerSoon();
  });

  // Audio that can't be decrypted (encrypted rooms). LiveKit reports it again about every 2 s for as long as
  // someone's frames don't decrypt, and a single report can come while a connection is being set up again.
  // So the message names whom it is about and goes away by itself 6 s after the last report; a key that
  // really doesn't fit keeps it up. (owner, 2026-11-17: «check the voice encryption fault»; it used to stay
  // until you left, after even one report.)
  const e2eeFails = new Map();   // name → time of the last report
  let e2eeTimer = null;
  let e2eeShown = '';
  function e2eeTrouble(p) {
    const who = p ? (p.name || String(p.identity || '').split('~')[0]) : '';
    e2eeFails.set(who, performance.now());
    if (!e2eeTimer) e2eeTimer = setInterval(e2eeShow, 1000);
    e2eeShow();
  }
  function e2eeShow() {
    const now = performance.now();
    for (const [k, t] of e2eeFails) if (now - t > 6000) e2eeFails.delete(k);
    if (!e2eeFails.size) { e2eeReset(); return; }
    const names = [...e2eeFails.keys()].filter(Boolean);
    const text = names.length && names.length === e2eeFails.size ? T.e2eeWho(names) : T.e2eeErr;
    if ($('roomMsg').textContent !== text) msg('roomMsg', text, true);
    e2eeShown = text;
  }
  function e2eeReset() {
    clearInterval(e2eeTimer);
    e2eeTimer = null;
    e2eeFails.clear();
    if (e2eeShown && $('roomMsg').textContent === e2eeShown) msg('roomMsg', '');   // only our own message
    e2eeShown = '';
  }

  function wire(r) {
    const E = LK.RoomEvent;
    r.on(E.TrackSubscribed, (track, _pub, p) => {
      if (track.kind !== 'audio') return;
      const el = track.attach();
      el.dataset.participant = p.identity;
      applyVolume(el);
      $('audio').appendChild(el);
      render();
    })
      .on(E.TrackUnsubscribed, (track) => {
        track.detach().forEach((el) => el.remove());
        // someone who left: LiveKit has emptied their element already, so detach() finds none (2026-11-17)
        $('audio').querySelectorAll('audio').forEach((el) => { if (!el.srcObject || !el.srcObject.getAudioTracks().length) el.remove(); });
        applyVolumeAll();   // a removed voice's gain path goes too
        render();
      })
      .on(E.ParticipantConnected, (p) => { sfxArrived(p); render(); })
      .on(E.ParticipantDisconnected, (p) => { sfxLeft(p); render(); })
      .on(E.ActiveSpeakersChanged, render)
      .on(E.TrackMuted, () => { render(); ownerSoon(); })
      .on(E.TrackUnmuted, () => { render(); ownerSoon(); })
      .on(E.LocalTrackPublished, () => { setBitrate(targetBitrate()); render(); renderMics(); nsSync(); })
      .on(E.LocalTrackUnpublished, render)
      .on(E.MediaDevicesChanged, () => { renderMics(); renderOuts(); })   // a headset plugged in or out
      .on(E.ActiveDeviceChanged, (kind) => { if (kind === 'audioinput') renderMics(); })
      .on(E.ConnectionQualityChanged, (q, p) => { adapt(q, p); sfxQuality(q, p); render(); })
      .on(E.AudioPlaybackStatusChanged, audioBanner)
      .on(E.Reconnecting, () => setStatus(T.reconnecting))
      .on(E.Reconnected, () => { sfxQuiet(2000); setStatus(T.connected, true); })
      .on(E.MediaDevicesError, (err) => { msg('roomMsg', micErrorText(err), true); showMicRetry(true); })
      .on(E.EncryptionError, (_err, p) => e2eeTrouble(p))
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
    document.querySelectorAll('.seg button[data-q]').forEach((b) => {
      b.setAttribute('aria-checked', String(b.dataset.q === quality));
    });
    const info = $('qInfo');
    const kbps = (bps) => `${Math.round(bps / 1000)} kbit/s`;
    info.textContent = degraded
      ? `${kbps(targetBitrate())} for now: your connection is weak (${kbps(QUALITY[quality].high)} when it recovers)`
      : kbps(targetBitrate());
    info.classList.toggle('down', degraded);
  }

  document.querySelectorAll('.seg button[data-q]').forEach((b) => {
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

  // ------------------------------------------------------------ noise suppression
  // Off: nothing filtered (music, a quiet room). Standard: the browser's own
  // filter, good for steady noise like a fan; what everyone had until now.
  // Strong: RNNoise, a small neural network that keeps voice and drops typing,
  // fans and traffic. It runs on this device (rnnoise*.wasm from
  // @sapphi-red/web-noise-suppressor 0.4.1; the CSP in index.php allows
  // WebAssembly for it). The browser's filter is off then, so the two don't work
  // on the same sound. Your own choice, remembered on this device (voice.ns)
  // like the mic quality. (owner, 2026-11-17)
  // Two routes for Strong (owner, 2026-11-18: «is there a way to reduce latency»):
  //  - direct (Chrome, Edge, the Windows app): the microphone's 10 ms pieces go
  //    through RNNoise in a worker and straight into the track that is sent
  //    (rnnoise-worker.js). It adds RNNoise's own 10 ms and nothing else.
  //  - worklet (Firefox, Safari, or when the direct one fails): through an
  //    AudioContext and an AudioWorklet (rnnoise-worklet.js), about 50 ms.
  const NS = ['off', 'standard', 'strong'];
  const NS_V = '?v=0.4.1';
  const NS_WORKER = 'rnnoise-worker.js?v=1';
  const AC48 = window.AudioContext;   // not webkitAudioContext: that one takes no sample rate
  const nsDirectOk = !!(window.MediaStreamTrackProcessor && window.MediaStreamTrackGenerator && window.Worker && window.WebAssembly);
  const nsWorkletOk = !!(AC48 && window.AudioWorkletNode && window.WebAssembly);
  const nsStrongOk = nsDirectOk || nsWorkletOk;
  let nsDirectBad = false;   // the direct route failed here: the worklet route from then on
  let ns = store.get('voice.ns');
  if (!NS.includes(ns) || (ns === 'strong' && !nsStrongOk)) ns = 'standard';
  let nsCtx = null;          // Strong's AudioContext: made in a click, kept for the page
  let nsWasm = null;         // the RNNoise binary, fetched once
  let nsModule = false;      // the worklet is loaded into nsCtx
  let nsProc = null;         // the RNNoise processor on the microphone now
  let nsQueue = Promise.resolve();   // one change at a time

  // The worklet route's AudioContext. Made or woken in a click (join, the Strong
  // button): browsers start an AudioContext only then, and one that isn't
  // running would send silence. The direct route needs none.
  function nsContext() {
    if (nsDirectOk && !nsDirectBad) return;
    try {
      if (!nsCtx) nsCtx = new AC48({ sampleRate: 48000, latencyHint: 'interactive' });
      if (nsCtx.state !== 'running') nsCtx.resume().catch(() => {});
    } catch (_) { nsCtx = null; }
  }

  async function nsWasmLoad() {   // the RNNoise binary, for either route
    if (nsWasm) return;
    // the SIMD build where the browser has WebAssembly SIMD (wasm-feature-detect's test module)
    const simd = WebAssembly.validate(new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0, 1, 5, 1, 96, 0, 1, 123, 3,
      2, 1, 0, 10, 10, 1, 8, 0, 65, 0, 253, 15, 253, 98, 11]));
    const r = await fetch((simd ? 'rnnoise_simd.wasm' : 'rnnoise.wasm') + NS_V);
    if (!r.ok) throw new Error(`rnnoise ${r.status}`);
    nsWasm = await r.arrayBuffer();
  }

  async function nsPrepare() {   // the worklet route's parts
    if (!nsCtx) nsContext();
    if (!nsCtx) throw new Error('no AudioContext');
    await nsWasmLoad();
    if (!nsModule) { await nsCtx.audioWorklet.addModule('rnnoise-worklet.js' + NS_V); nsModule = true; }
    if (nsCtx.state !== 'running') {
      await Promise.race([nsCtx.resume(), new Promise((res) => setTimeout(res, 500))]).catch(() => {});
      if (nsCtx.state !== 'running') { const e = new Error('asleep'); e.asleep = true; throw e; }
    }
  }

  // The direct route as a LiveKit audio processor: the microphone track's pieces
  // are handed to rnnoise-worker.js, which writes the filtered ones into the
  // track that is sent. If the worker can't load RNNoise, init fails and nsApply
  // takes the worklet route; if it gives up later (pieces that are not 10 ms at
  // 48 kHz, an error), it passes the sound on unfiltered and nsDirectFailed
  // switches routes.
  function rnnoiseDirect() {
    let worker = null;
    const p = {
      name: 'rnnoise-direct',
      processedTrack: undefined,
      async init({ track }) {
        const pieces = new MediaStreamTrackProcessor({ track });
        const sent = new MediaStreamTrackGenerator({ kind: 'audio' });
        const w = new Worker(NS_WORKER);
        worker = w;
        await new Promise((ok, no) => {
          const timer = setTimeout(() => no(new Error('rnnoise worker: no answer')), 5000);
          w.onerror = () => { clearTimeout(timer); no(new Error('rnnoise worker: did not start')); };
          w.onmessage = (e) => {
            const m = e.data || {};
            if (m.type === 'ready') { clearTimeout(timer); ok(); }
            if (m.type === 'unsupported' || m.type === 'error') {
              clearTimeout(timer);
              no(new Error(`rnnoise worker: ${m.type}`));   // before "ready": init fails
              nsDirectFailed();                             // after it: the other route
            }
          };
          w.postMessage({ type: 'start', wasm: nsWasm, readable: pieces.readable, writable: sent.writable }, [pieces.readable, sent.writable]);
        });
        p.processedTrack = sent;
      },
      async restart(opts) { await p.destroy(); await p.init(opts); },   // another microphone
      async destroy() {
        if (worker) { worker.onmessage = null; worker.onerror = null; worker.terminate(); worker = null; }
        if (p.processedTrack) p.processedTrack.stop();
        p.processedTrack = undefined;
      },
    };
    return p;
  }
  function nsDirectFailed() {
    if (nsDirectBad) return;
    nsDirectBad = true;
    nsSync();
  }

  // The worklet route as a LiveKit audio processor: microphone, RNNoise, the track that is sent.
  function rnnoise() {
    let src = null;
    let node = null;
    const p = {
      name: 'rnnoise',
      processedTrack: undefined,
      async init({ track }) {
        src = nsCtx.createMediaStreamSource(new MediaStream([track]));
        node = new AudioWorkletNode(nsCtx, '@sapphi-red/web-noise-suppressor/rnnoise', {
          channelCount: 1, channelCountMode: 'explicit', outputChannelCount: [1],   // mono, as sent
          processorOptions: { maxChannels: 1, wasmBinary: nsWasm },
        });
        const dest = nsCtx.createMediaStreamDestination();
        dest.channelCount = 1;
        src.connect(node);
        node.connect(dest);
        p.processedTrack = dest.stream.getAudioTracks()[0];
      },
      async restart(opts) { await p.destroy(); await p.init(opts); },   // another microphone
      async destroy() {
        try { if (src) src.disconnect(); } catch (_) { /* gone */ }
        try { if (node) { node.disconnect(); node.port.postMessage('destroy'); } } catch (_) { /* gone */ }
        if (p.processedTrack) p.processedTrack.stop();
        src = null;
        node = null;
        p.processedTrack = undefined;
      },
    };
    return p;
  }

  // Brings the microphone in line with `ns`: RNNoise on or off, and the
  // browser's filter on or off (a fresh capture of the same microphone; a
  // running one can't switch it).
  function nsSync() {
    nsQueue = nsQueue.then(nsApply).catch(() => { /* nsApply reports */ });
    return nsQueue;
  }
  async function nsApply() {
    const r = room;
    const pub = r && r.localParticipant.getTrackPublication(LK.Track.Source.Microphone);
    const track = pub && pub.track;
    const want = ns;
    if (r) r.options.audioCaptureDefaults.noiseSuppression = want === 'standard';   // the next capture too
    if (!track) return;
    try {
      const direct = nsDirectOk && !nsDirectBad;
      const cur = track.getProcessor();
      if (cur && (want !== 'strong' || cur.name !== (direct ? 'rnnoise-direct' : 'rnnoise'))) {   // off, or the other route
        await track.stopProcessor();
        nsProc = null;
      }
      const st = track.getSourceTrackSettings();
      if (typeof st.noiseSuppression === 'boolean' && st.noiseSuppression !== (want === 'standard')) {
        await track.restartTrack(Object.assign({}, r.options.audioCaptureDefaults,
          st.deviceId ? { deviceId: { exact: st.deviceId } } : {}));
      }
      if (want === 'strong' && !track.getProcessor() && direct) {
        try {
          await nsWasmLoad();
          track.setAudioContext(actx || nsCtx || new AC48());   // LiveKit wants one set; this route doesn't use it
          nsProc = rnnoiseDirect();
          await track.setProcessor(nsProc);
        } catch (_) {   // the worklet route instead, from now on
          nsDirectBad = true;
          try { if (track.getProcessor()) await track.stopProcessor(); else if (nsProc) await nsProc.destroy(); } catch (_e) { /* fine */ }
          nsProc = null;
        }
      }
      if (want === 'strong' && !track.getProcessor()) {
        if (!nsWorkletOk) throw new Error('no route for RNNoise');
        await nsPrepare();
        track.setAudioContext(nsCtx);
        nsProc = rnnoise();
        await track.setProcessor(nsProc);
      }
    } catch (e) {
      if (want !== 'strong') return;
      try { if (track.getProcessor()) await track.stopProcessor(); } catch (_) { /* fine */ }
      nsProc = null;
      ns = 'standard';   // Standard for now
      if (e && e.asleep) {
        // no click on the page yet to start the sound engine: Strong with the next one
        document.addEventListener('pointerdown', () => { nsContext(); ns = 'strong'; renderNs(); nsSync(); }, { once: true });
      } else {
        store.set('voice.ns', ns);
        msg('roomMsg', T.nsFail, true);
      }
      renderNs();
      await nsApply();
      return;
    }
    render();   // your ring now follows what the others hear
  }

  function nsDrop() {   // after leaving: RNNoise's worker or nodes go, the worklet route's context sleeps
    if (nsProc) { nsProc.destroy(); nsProc = null; }
    if (nsCtx && nsCtx.state === 'running') nsCtx.suspend().catch(() => {});
  }

  const nsText = { off: T.nsOff, standard: T.nsStandard, strong: T.nsStrong };
  function renderNs() {
    document.querySelectorAll('.seg button[data-ns]').forEach((b) => {
      b.setAttribute('aria-checked', String(b.dataset.ns === ns));
      if (b.dataset.ns === 'strong') b.hidden = !nsStrongOk;
    });
    $('nsInfo').textContent = nsText[ns];
  }
  document.querySelectorAll('.seg button[data-ns]').forEach((b) => {
    b.addEventListener('click', () => {
      if (!NS.includes(b.dataset.ns) || b.dataset.ns === ns) return;
      ns = b.dataset.ns;
      store.set('voice.ns', ns);
      if (ns === 'strong') nsContext();   // in this click, so it may start
      if ($('roomMsg').textContent === T.nsFail) msg('roomMsg', '');
      renderNs();
      nsSync();
    });
  });
  renderNs();

  // ------------------------------------------------------------ volume
  // How loud the others are on this device (remembered: voice.volume). 50 % is
  // the level everyone heard before, a moderate one, so the slider starts in the
  // middle (owner, 2026-11-17). Below 50 % each voice's audio element plays
  // quieter. Above it, up to twice as loud at 100 %, the voice goes through the
  // page's AudioContext (actx) with a gain and then the page's limiter (out), and
  // its element is muted so it isn't heard twice: an element can't play louder
  // than its full volume. iPhones ignore an element's volume (their side buttons
  // do this), so there the row stays hidden.
  const VOL_NORMAL = 50;
  const volOk = (() => {
    try { const a = document.createElement('audio'); a.volume = 0.5; return Math.abs(a.volume - 0.5) < 0.01; } catch (_) { return false; }
  })();
  let volume = parseInt(store.get('voice.volume'), 10);
  if (!(volume >= 0 && volume <= 100)) volume = VOL_NORMAL;
  const volRange = $('volRange');
  const boosts = new Map();   // audio element → its gain path while above 50 %
  let volCtx = null;          // the AudioContext whose start we listen for
  function dropBoost(el) {
    const b = boosts.get(el);
    if (!b) return;
    try { b.src.disconnect(); b.gain.disconnect(); } catch (_) { /* gone */ }
    boosts.delete(el);
  }
  function applyVolume(el) {
    const g = volume / VOL_NORMAL;   // 0 … 2
    if (actx && actx !== volCtx) { volCtx = actx; actx.addEventListener('statechange', applyVolumeAll); }
    // a stopped one would leave the voice silent; one that cannot follow the chosen loudspeaker would play elsewhere
    const ctx = actx && actx.state === 'running' && ctxFollows() ? actx : null;
    if (g > 1 && ctx && el.srcObject && el.srcObject.getAudioTracks().length) {
      let b = boosts.get(el);
      if (!b || b.stream !== el.srcObject) {
        dropBoost(el);
        try {
          const o = out(ctx);
          const src = ctx.createMediaStreamSource(el.srcObject);
          const gain = ctx.createGain();
          src.connect(gain);
          gain.connect(o.node);
          b = { src, gain, stream: el.srcObject, k: o.gain };
          boosts.set(el, b);
        } catch (_) { b = null; }
      }
      if (b) {
        b.gain.gain.value = g * b.k;   // k: the limiter's makeup gain taken back out
        el.muted = true;
        return;
      }
    }
    dropBoost(el);
    el.muted = false;
    try { el.volume = Math.min(1, g); } catch (_) { /* fine */ }
  }
  function applyVolumeAll() {
    for (const el of [...boosts.keys()]) if (!el.isConnected) dropBoost(el);   // gone from the page
    $('audio').querySelectorAll('audio').forEach(applyVolume);
  }
  function renderVolume() {
    volRange.value = String(volume);
    volRange.style.setProperty('--pct', `${volume}%`);
    volRange.setAttribute('aria-valuetext', `${volume}%`);
    $('volNum').textContent = `${volume}%`;
  }
  volRange.addEventListener('input', () => {
    volume = Math.max(0, Math.min(100, parseInt(volRange.value, 10) || 0));
    renderVolume();
    applyVolumeAll();
  });
  volRange.addEventListener('change', () => store.set('voice.volume', String(volume)));
  $('volRow').hidden = !volOk;
  renderVolume();

  function left(r, reason) {
    if (room !== r) return;
    sfxWatchStop();
    clearTimeout(upgradeTimer);
    upgradeTimer = null;
    degraded = false;
    renderQuality();
    room = null;
    current = null;
    modMine = false;
    callsLeftRoom();
    showMicRetry(false);
    $('people').classList.remove('owner');
    $('audio').replaceChildren();
    for (const el of [...boosts.keys()]) dropBoost(el);
    $('micRow').hidden = true;
    micList = '';
    $('outRow').hidden = true;
    outList = '';
    outId = 'default';
    talkKey = false;
    if (actx && typeof actx.setSinkId === 'function') actx.setSinkId('').catch(() => {});   // the next room starts on the system's
    stopViz();
    nsDrop();
    e2eeReset();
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
    if (ns === 'strong') nsContext();
    try { await room.startAudio(); } catch (_) { /* keep banner */ }
    audioBanner();
  });

  // The microphone on or off, one change after the other: each waits for the one before, so a click
  // right after another, or a short tap of the space bar, ends where it should. `want`: true, false, or
  // nothing for "the other way round".
  let micJob = Promise.resolve();
  function setMic(want) {
    micJob = micJob.then(async () => {
      if (!room) return;
      const lp = room.localParticipant;
      const on = want === undefined ? !lp.isMicrophoneEnabled : want;
      if (lp.isMicrophoneEnabled === on) return;
      try {
        await lp.setMicrophoneEnabled(on);
        msg('roomMsg', '');
        showMicRetry(false);
      } catch (err) {
        msg('roomMsg', micErrorText(err), true);
        showMicRetry(true);
      }
      render();
      renderMics();
    });
    return micJob;
  }
  $('muteBtn').addEventListener('click', () => { talkKey = false; setMic(); });

  // ------------------------------------------------------------------- keys
  // In the room, from the keyboard (owner, 2026-11-24: «keyboard shortcuts push to talk»): M mutes and
  // unmutes; while you are muted, the space bar talks for as long as it is held. Not together with Ctrl,
  // Alt or the Windows or Command key: those are the browser's and the system's own.
  //
  // Whose key it is: where you type or pick from a list, every key is that field's. A button takes the
  // space bar only when it is being worked with the keyboard: walked to with Tab, or pressed with
  // Enter. After a click with the mouse a button still "has the keyboard" as the browser sees it, but
  // nobody means that button by the space bar then, and M was never a button's key: right after
  // clicking Mute, both keys must simply work.
  let talkKey = false;   // the space bar is holding the microphone open
  let walked = false;    // the keyboard is in use on the buttons (Tab, Enter) since the last click
  let listKeys = false;  // a list was last worked with keys, not picked from with the mouse
  // (a tick box is pressed like a button, not typed in: the list of who to call has them, in the room)
  const typing = (el) => !!(el && el.closest && el.closest(
    'input:not([type="range"]):not([type="checkbox"]):not([type="radio"]), textarea, select, [contenteditable], [role="listbox"], [role="option"]'));
  const pressable = (el) => !!(el && el.closest && el.closest(
    'button, summary, [role="button"], input[type="checkbox"], input[type="radio"]'));
  const talkEnd = () => { if (talkKey) { talkKey = false; setMic(false); } };
  document.addEventListener('pointerdown', () => { walked = false; listKeys = false; }, true);
  document.addEventListener('keydown', (ev) => {
    if (ev.key === 'Tab' || ev.key === 'Enter') walked = true;
    if (ev.target && ev.target.tagName === 'SELECT') listKeys = true;
  }, true);
  document.addEventListener('keydown', (ev) => {
    // only once the room is there: while it is still connecting there is no microphone to switch
    if (!room || room.state === 'connecting' || room.state === 'disconnected') return;
    if (ev.ctrlKey || ev.altKey || ev.metaKey || typing(ev.target)) return;
    if (ev.key === 'm' || ev.key === 'M') {
      if (!ev.repeat) { ev.preventDefault(); talkKey = false; setMic(); }
    } else if (ev.key === ' ') {
      if (pressable(ev.target)) {
        if (walked) return;   // worked with the keyboard: the space bar presses that button, as everywhere
        // clicked earlier with the mouse: the keyboard goes back to the page, so the key's release
        // cannot press the button either (browsers press a button when the space bar comes up)
        if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
      }
      ev.preventDefault();   // a held space bar would scroll the page
      if (ev.repeat || talkKey || room.localParticipant.isMicrophoneEnabled) return;
      talkKey = true;
      setMic(true);
    }
  });
  document.addEventListener('keyup', (ev) => { if (ev.key === ' ') talkEnd(); });
  window.addEventListener('blur', talkEnd);   // the key's release would go to another window
  // A list picked from with the mouse gives the keyboard back to the page: left on the list, M would
  // jump to an entry that starts with M (another microphone) instead of muting.
  for (const id of ['micSel', 'outSel']) {
    $(id).addEventListener('change', () => { if (!listKeys) $(id).blur(); });
  }

  // ---------------------------------------------------------- microphone trouble
  // (mic-ux proposals 1-3, applied 2026-11-12.) Which sentence fits the error the browser gave.
  function micErrorText(err) {
    const name = (err && (err.name || err.code)) || '';
    if (name === 'NotAllowedError' || name === 'SecurityError') return T.micDenied;          // permission blocked
    if (name === 'NotFoundError' || name === 'OverconstrainedError') return T.micNotFound;    // no such device
    if (name === 'NotReadableError' || name === 'AbortError') return T.micInUse;             // held by another app
    return T.micFailed;
  }
  // "Enable microphone" in the room: a click is a user gesture, so the browser may ask again even
  // after the permission was dismissed once. Same call as joining, no rejoin needed.
  const micRetryBtn = $('micRetry');
  function showMicRetry(on) { micRetryBtn.hidden = !on; }
  micRetryBtn.addEventListener('click', async () => {
    const r = room;
    if (!r) return;
    micRetryBtn.disabled = true;
    try {
      await r.localParticipant.setMicrophoneEnabled(true);
      await r.startAudio().catch(() => {});
      msg('roomMsg', '');
      showMicRetry(false);
    } catch (err) {
      msg('roomMsg', micErrorText(err), true);
    } finally {
      micRetryBtn.disabled = false;
      render();
      renderMics();
    }
  });
  // Before joining: say so when the browser already blocks the microphone for this site (read
  // only, never prompts; browsers without the "microphone" permission name stay silent). Its own
  // line, so it never wipes another message off the join card; it updates when the padlock changes.
  async function preflightMic() {
    try {
      if (!navigator.permissions || !navigator.permissions.query) return;
      const st = await navigator.permissions.query({ name: 'microphone' });
      const show = () => {
        $('micWarn').textContent = st.state === 'denied' ? T.micPreBlocked : '';
        $('micWarn').hidden = st.state !== 'denied';
      };
      show();
      st.onchange = show;
    } catch (_) { /* no "microphone" permission name here: nothing to say */ }
  }
  preflightMic();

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

  // --------------------------------------------------------- loudspeaker picker
  // Where you hear the others, visible while you are in the room (owner, 2026-11-24: «Do loudspeaker
  // choice»). Remembered on this device (voice.out) and taken again on the next join, if it is plugged
  // in then. It carries everything this page plays: the voices, and through the page's AudioContext the
  // louder half of the volume row and the plops. A browser that leaves this to the system (Safari, and
  // every browser on an iPhone) never shows the row. The entry "Default" is the system's own choice and
  // follows it; "Communications", which Chrome lists on Windows, only repeats another entry.
  const outSel = $('outSel');
  const outOk = typeof HTMLMediaElement !== 'undefined' && 'setSinkId' in HTMLMediaElement.prototype;
  let outList = '';
  let outBusy = false;
  let outId = 'default';   // the loudspeaker in use

  // Can the page's AudioContext play where the voices play? (Chrome and Edge since 110; else it stays
  // on the system's loudspeaker, and nothing may go through it while another one is chosen.)
  const ctxFollows = () => outId === 'default' || !!(actx && typeof actx.setSinkId === 'function');

  // One loudspeaker for everything. Rejects when the browser cannot play there.
  async function setOut(id) {
    const jobs = [];
    if (room) jobs.push(room.switchActiveDevice('audiooutput', id));   // every voice, and those still to come
    if (actx && typeof actx.setSinkId === 'function') jobs.push(actx.setSinkId(id === 'default' ? '' : id));
    await Promise.all(jobs);
    outId = id;
    applyVolumeAll();
  }

  const outName = (d, i) => (d.label || '').replace(/\s*\([0-9a-f]{4}:[0-9a-f]{4}\)$/i, '').trim()
    || `${T.outUnnamed} ${i + 1}`;

  async function renderOuts() {
    const md = navigator.mediaDevices;
    if (!room || !outOk || !md || !md.enumerateDevices) { $('outRow').hidden = true; return; }
    let list = [];
    try {
      list = (await md.enumerateDevices())
        .filter((d) => d.kind === 'audiooutput' && d.deviceId && d.deviceId !== 'communications');
    } catch (_) { list = []; }
    if (!room) return;
    // nothing to choose from: no loudspeaker named (a browser that has not been allowed to tell yet), or only one
    if (list.filter((d) => d.deviceId !== 'default').length < 2 && !list.some((d) => d.deviceId === outId && outId !== 'default')) {
      $('outRow').hidden = true;
      outList = '';
      return;
    }
    const sig = JSON.stringify(list.map((d) => [d.deviceId, d.label]));
    if (sig !== outList) {
      outList = sig;
      outSel.replaceChildren(...list.map((d, i) => new Option(outName(d, i), d.deviceId)));
    }
    if (!outBusy) {
      if (outId !== 'default' && !list.some((d) => d.deviceId === outId)) {
        // the chosen one was unplugged: back to the system's own (the browser has moved the voices already)
        try { await setOut('default'); } catch (_) { outId = 'default'; }
      }
      outSel.value = list.some((d) => d.deviceId === outId) ? outId : (list[0] ? list[0].deviceId : '');
    }
    outSel.disabled = outBusy;
    outSel.title = outSel.selectedOptions[0] ? outSel.selectedOptions[0].textContent : '';
    $('outRow').hidden = false;
  }

  // On joining: the loudspeaker chosen last time on this device, if it is there.
  async function rememberedOut() {
    const id = store.get('voice.out');
    const md = navigator.mediaDevices;
    if (!id || !outOk || !md || !md.enumerateDevices) return;
    try {
      if ((await md.enumerateDevices()).some((d) => d.kind === 'audiooutput' && d.deviceId === id)) await setOut(id);
    } catch (_) { /* the system's own, then */ }
  }

  outSel.addEventListener('change', async () => {
    const id = outSel.value;
    const before = outId;
    if (!room || !id || id === before) return;
    // worked with the arrow keys, the list keeps the keyboard (switched off for the moment of the change,
    // it would lose it, and the next arrow key would scroll the page)
    const hadKeys = document.activeElement === outSel;
    outBusy = true;
    outSel.disabled = true;
    msg('roomMsg', '');
    try {
      await setOut(id);
      store.set('voice.out', id === 'default' ? '' : id);
    } catch (_) {
      try { await setOut(before); } catch (_e) { outId = before; }
      msg('roomMsg', T.outBack, true);
    }
    outBusy = false;
    await renderOuts();
    if (hadKeys && room && document.activeElement === document.body) outSel.focus();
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
      r.li.classList.toggle('protected', (p.attributes || {}).person === 'owner');   // the owner account: never muted or removed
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
    if (!$('callPick').hidden) renderCallPick();   // someone came or went: who is "here" in the call list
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
    if (window.voiceBirds) window.voiceBirds.frame(rows, meters, t);   // birds.js: whoever whistles (2026-11-23)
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
  // Since 2026-11-24 the same push subscription rings for calls to the account logged in here too ("Calls
  // ring here", CALLS.md), so it is there while either is on; notify.php keeps both choices with it
  // (voice.pushFlags: j = join notes, c = calls, as notify.php last heard them).
  const canPush = 'serviceWorker' in navigator && 'PushManager' in window && 'Notification' in window;

  function b64urlBytes(s) {
    const raw = atob(s.replace(/-/g, '+').replace(/_/g, '/') + '='.repeat((4 - (s.length % 4)) % 4));
    return Uint8Array.from(raw, (c) => c.charCodeAt(0));
  }
  async function pushSub() {
    try { return await (await navigator.serviceWorker.ready).pushManager.getSubscription(); } catch (_) { return null; }
  }
  // Before 2026-11-24 a subscription here meant join notes, both kinds then: notify.php sends an old one everything.
  if (store.get('voice.joins') === null) store.set('voice.joins', store.get('voice.notify') ? '1' : '0');
  if (store.get('voice.notify') && store.get('voice.pushFlags') === null) {
    store.set('voice.pushFlags', 'jc');
    store.set('voice.pushFor', grantWho(store.get('voice.grant')));
  }
  const joinsOn = () => store.get('voice.joins') === '1';
  const callsOn = () => store.get('voice.calls') !== '0';   // on unless switched off on this device

  // Its own card, under the join card and under the room, so it can be set
  // from outside the room too (owner, 2026-11-09). "Calls ring here" is not in it: it is under "Name and
  // password" (owner 2026-11-24: «I said the switch should be only on the page where account is modified»).
  function placeNotify() {
    $('notifyRow').hidden = !notifyAllowed;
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
  /** Whose a join proof is: a person id, "owner", '' for the room password (or none). */
  function grantWho(g) {
    try { return String(JSON.parse(atob(String(g || '').split('.')[0].replace(/-/g, '+').replace(/_/g, '/'))).p || ''); } catch (_) { return ''; }
  }
  function grantDays(g) {
    try { return (Date.now() / 1000 - (JSON.parse(atob(String(g).split('.')[0].replace(/-/g, '+').replace(/_/g, '/'))).t || 0)) / 86400; } catch (_) { return 99; }
  }
  async function notifyPost(body) {
    const r = await fetch('notify.php', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body),
      cache: 'no-store',
    });
    return [r, await r.json().catch(() => ({}))];
  }

  // The push subscription in line with both choices: subscribed (or its choices updated) while one is on,
  // gone when both are off. An account subscribes with its own proof ("listen", join.php), so it needs no
  // join here first; a guest with the proof of a join in the last 30 days. Another account or none since it
  // was made: made again with the new one's proof (notify.php keeps one per browser), or, without one, its
  // calls switched off with the old account's proof (oldGrant). One change at a time.
  let pushQueue = Promise.resolve();
  function pushSync(oldGrant) {
    pushQueue = pushQueue.then(() => pushApply(oldGrant)).catch(() => { /* renderNotify shows how it is */ });
    return pushQueue;
  }
  async function pushApply(oldGrant) {
    if (!canPush || window.voiceRoomTray || Notification.permission !== 'granted') return;
    const joins = joinsOn();
    const calls = !!login && callsOn();
    const sid = store.get('voice.notify');
    const sub = sid ? await pushSub() : null;
    const g = login ? await listenGrant() : (freshGrant() ? store.get('voice.grant') : null);
    const any = g || oldGrant || store.get('voice.grant');   // update and unsubscribe take any proof of this device
    if (!joins && !calls) {
      if (sid) await pushOff(sid, any);
      return;
    }
    const flags = (joins ? 'j' : '') + (calls ? 'c' : '');
    if (sid && sub && (!g || grantWho(g) === store.get('voice.pushFor'))) {
      if (store.get('voice.pushFlags') === flags) return;
      const [r, j] = await notifyPost({ action: 'update', grant: any, sid, joins, calls });
      if (r.ok && j.ok) { store.set('voice.pushFlags', flags); return; }
      if (!g) return;
    }
    if (!g) return;
    const key = store.get('voice.vapid');
    if (!key) return;
    const reg = await navigator.serviceWorker.ready;
    const fresh = (await reg.pushManager.getSubscription())
      || await reg.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: b64urlBytes(key) });
    const [r, j] = await notifyPost({ action: 'subscribe', grant: g, subscription: fresh.toJSON(), joins, calls });
    if (!r.ok || !j.sid) throw new Error(j.error || String(r.status));
    store.set('voice.notify', j.sid);
    store.set('voice.pushFor', grantWho(g));
    store.set('voice.pushFlags', flags);
  }
  async function pushOff(sid, g) {
    const sub = await pushSub();
    if (sub) await sub.unsubscribe().catch(() => {});
    if (g) await notifyPost({ action: 'unsubscribe', grant: g, sid }).catch(() => {});
    for (const k of ['voice.notify', 'voice.pushFor', 'voice.pushFlags']) store.del(k);
  }
  const pushHas = (f) => (store.get('voice.pushFlags') || '').includes(f) && !!store.get('voice.notify');

  async function renderNotify() {
    renderCallsRow();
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
    const on = Notification.permission === 'granted' && joinsOn() && pushHas('j') && !!(await pushSub());
    btn.setAttribute('aria-checked', String(on));
    // switching on needs a proof of this device: a join here in the last 30 days, or a login (off always works)
    if (!on && !login && (!store.get('voice.vapid') || !freshGrant())) {
      btn.disabled = true;
      info.textContent = 'Join the room once on this device, then switch this on.';
      return;
    }
    btn.disabled = false;
    // no status line under the switch (owner 2026-11-24: «Also remove the disclaimer below "tell me when someone
    // joins"», as in the Windows app since 2026-11-09); only why it can't be switched on, above, or an error
    info.textContent = '';
    info.hidden = true;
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
      if (turnOn && await Notification.requestPermission() !== 'granted') { await renderNotify(); return; }
      store.set('voice.joins', turnOn ? '1' : '0');
      await pushSync();
      if (turnOn !== pushHas('j')) throw new Error('not changed');
    } catch (_) {
      $('nInfo').textContent = "Couldn't change this right now. Please try again.";
      $('nInfo').hidden = false;
      btn.disabled = false;
      return;
    }
    await renderNotify();
  });
  // Windows app: the tray menu can flip the same setting; show it when you come back to the window.
  window.addEventListener('focus', () => { if (window.voiceRoomTray && !$('notifyCard').hidden) renderNotify(); });

  // "Calls ring here" (CALLS.md): per device, on unless switched off here. While the page is open, calls ring
  // through the join stream (below); with notifications allowed, also when it is closed (the subscription).
  // The switch is under "Name and password" for an individual login; the owner's is on the owner page
  // (switch.php, owner.js), which sets the same voice.calls here.
  function renderCallsRow() {
    $('callsBox').hidden = !login || login === 'owner';
    if (!login || login === 'owner') return;
    const on = callsOn();
    $('callsBtn').setAttribute('aria-checked', String(on));
    let text;
    let allow = false;
    if (!on) text = "Calls to you don't ring on this device.";
    else if (window.voiceRoomTray) text = 'Calls to you ring here while the app is running.';
    else if (!canPush) {
      text = iOS && !standalone ? 'Calls ring while this page is open. To ring when it is closed, install it: Share > Add to Home Screen.'
        : 'Calls ring while this page is open.';
    } else if (Notification.permission === 'denied') {
      text = 'Calls ring while this page is open. Notifications are blocked for this site, so not when it is closed.';
    } else if (Notification.permission !== 'granted') {
      text = 'Calls ring while this page is open. To ring when it is closed too:';
      allow = true;
    } else {
      text = pushHas('c') ? 'Calls to you ring on this device, also when this page is closed.' : 'Calls ring while this page is open.';
    }
    $('cInfo').textContent = text;
    $('callsAllow').hidden = !allow;
  }
  $('callsBtn').addEventListener('click', async () => {
    const turnOn = !callsOn();
    store.set('voice.calls', turnOn ? '1' : '0');
    if (turnOn && canPush && !window.voiceRoomTray && Notification.permission === 'default') {
      try { await Notification.requestPermission(); } catch (_) { /* stays as it is */ }
    }
    if (!turnOn) for (const id of [...rings.keys()]) ringGone(id, '');
    streamSync();
    renderCallsRow();
    await pushSync();
    renderNotify();
  });
  $('callsAllow').addEventListener('click', async () => {
    try { await Notification.requestPermission(); } catch (_) { /* stays as it is */ }
    await pushSync();
    renderNotify();
  });
  // The owner switches "Calls ring here" on the owner page (owner.js), maybe in another tab while this page is
  // open: this page follows (its rings and its stream; owner.js keeps the push subscription in line itself).
  window.addEventListener('storage', (e) => {
    if (e.key !== 'voice.calls') return;
    if (!callsOn()) for (const id of [...rings.keys()]) ringGone(id, '');
    streamSync();
    renderCallsRow();
  });

  // ------------------------------------------------------------ contacts (CALLS.md, 2026-11-24)
  // Your address book: the accounts you are connected with (both accepted), requests to you, and your own
  // requests still waiting. Only for an account (an individual login, or the owner); join.php decides.
  const acctBody = () => (login === 'owner' ? { owner: true } : login ? { login } : null);
  async function acctPost(body) {   // join.php as the account logged in here; a login that stopped working logs out
    const a = acctBody();
    if (!a) return [{ ok: false, status: 0 }, {}];
    const [r, j] = await post(Object.assign({}, body, a));
    if (r.status === 401 && j.error === 'login' && acctBody()) {
      setLogin(null);
      if (!room) { showCard('join'); msg('joinMsg', T.loggedOut, true); }
    }
    return [r, j];
  }
  let contactsAsked = 0;
  async function loadContacts() {
    const seq = ++contactsAsked;   // only the answer to the latest question counts
    try {
      const [r, j] = await acctPost({ contacts: 'list' });
      if (seq !== contactsAsked || !r.ok) return false;
      contacts = { contacts: j.contacts || [], incoming: j.incoming || [], outgoing: j.outgoing || [] };
    } catch (_) { return false; }
    renderContacts();
    renderContactsBadge();
    if (!$('callPick').hidden) renderCallPick();
    return true;
  }
  // Requests waiting for you: their number on your name, and in the menu. Owner, 2026-11-24: «also make a info number
  // showing on account name if there is a contact request» (until then a dot); "9+" above 9, as in the apps.
  function renderContactsBadge() {
    const n = login ? contacts.incoming.length : 0;
    const b = $('acctBtn');
    $('contactsBtn').textContent = n ? `Contacts (${n} new)` : 'Contacts';
    b.classList.toggle('news', n > 0);
    if (n > 0) {
      b.dataset.n = n > 9 ? '9+' : String(n);
      b.setAttribute('aria-label', `${loginName || 'Logged in'}, ${n} contact request${n === 1 ? '' : 's'}`);
    } else {
      delete b.dataset.n;
      b.removeAttribute('aria-label');
    }
  }
  function cRow(name, note, buttons) {
    const li = el('li');
    const pn = el('span', 'pn');
    pn.append(el('span', 'cname', name));
    if (note) pn.append(el('small', '', note));
    const acts = el('span', 'acts');
    acts.append(...buttons);
    li.append(pn, acts);
    return li;
  }
  function cBtn(text, act, id, name, warn) {
    const b = el('button', warn ? 'oact kick' : 'oact', text);
    b.type = 'button';
    b.dataset.act = act;
    b.dataset.id = id;
    b.dataset.name = name;
    return b;
  }
  function renderContacts() {
    $('cReqBox').hidden = !contacts.incoming.length;
    $('cReqs').replaceChildren(...contacts.incoming.map((q) => cRow(q.name, 'wants to add you',
      [cBtn('Accept', 'accept', q.id, q.name), cBtn('Decline', 'decline', q.id, q.name, true)])));
    // the owner's list holds every account; Remove only where both accepted (pair), there is nothing to remove otherwise
    $('cList').replaceChildren(...contacts.contacts.map((c) => (c.pair === false ? cRow(c.name, T.cNotPair, [])
      : cRow(c.name, '', [cBtn('Remove', 'remove', c.id, c.name, true)]))));
    $('cOwnerNote').hidden = login !== 'owner';
    $('cEmpty').hidden = contacts.contacts.length > 0;
    $('cWaitBox').hidden = !contacts.outgoing.length;
    $('cWait').replaceChildren(...contacts.outgoing.map((o) => cRow(o.name, '', [cBtn('Cancel', 'cancel', o.rid, o.name)])));
  }
  function showContacts() {
    if (!login || room) return;
    $('acctMenu').hidden = true;
    $('acctBtn').setAttribute('aria-expanded', 'false');
    showCard('contacts');
    msg('cMsg', '');
    renderContacts();
    loadContacts();
  }
  $('contactsBtn').addEventListener('click', showContacts);
  $('cBack').addEventListener('click', () => showCard('join'));
  $('contacts').addEventListener('click', async (ev) => {
    const b = ev.target.closest('button[data-act]');
    if (!b) return;
    const { act, id, name } = b.dataset;
    if (act === 'remove' && !window.confirm(T.cAskRemove.replace('%s', name))) return;
    b.disabled = true;
    try {
      const [r, j] = await acctPost(act === 'cancel' ? { contacts: 'cancel', rid: id } : { contacts: act, id });
      if (!login) return;   // logged out meanwhile
      const ok = { accept: T.cAccepted, remove: T.cRemoved }[act] || '';
      msg('cMsg', r.ok ? ok.replace('%s', name)
        : r.status === 409 && j.error === 'full' ? T.cFull : r.status === 404 ? T.cGone : r.status === 429 ? T.limited : T.server, !r.ok);
    } catch (_) {
      msg('cMsg', T.network, true);
    }
    b.disabled = false;
    loadContacts();
  });
  $('cAddForm').addEventListener('submit', async (ev) => {
    ev.preventDefault();
    const name = $('cAddName').value.trim();
    if (!name || name.length > 32) { msg('cMsg', T.badName, true); $('cAddName').focus(); return; }
    $('cAddBtn').disabled = true;
    try {
      const [r, j] = await acctPost({ contacts: 'add', name });
      if (!login) return;
      if (r.ok) {
        $('cAddName').value = '';
        msg('cMsg', (j.state === 'connected' ? T.cConnected : T.cSent).replace('%s', name));
      } else {
        msg('cMsg', r.status === 409 ? ({ self: T.cSelf, already: T.cAlready, full: T.cFull }[j.error] || T.server)
          : r.status === 400 ? T.badName : r.status === 429 ? T.limited : T.server, true);
      }
    } catch (_) {
      msg('cMsg', T.network, true);
    } finally {
      $('cAddBtn').disabled = false;
    }
    loadContacts();
  });

  // ------------------------------------------------------------ calling into the room (CALLS.md)
  // In a room, as an account: "Call into this room" lists your contacts with tick boxes (those already in
  // the room are "here"), Call rings them, and a line per person follows the call (join.php "call state"
  // every 2 s while any rings). Leaving the room hangs up what still rings.
  const CALL_TEXT = { ringing: 'Ringing…', answering: 'Answering…', answered: 'Joined', declined: 'Declined', missed: 'No answer',
    cancelled: 'Hung up', gone: 'Over', here: 'Already in this room', not_contact: 'Not in your contacts' };
  const liveCall = (c) => c.state === 'ringing' || c.state === 'answering';
  let callTimer = null;
  let callFade = null;
  let pickSig = '';
  function callsInRoom() {   // just connected
    $('callBox').hidden = !acctBody();
    callPickClose();
    renderCallOut();
    msg('callMsg', '');
    ringSoundSync();   // a ring sounds differently in a room
  }
  function callsLeftRoom() {   // just left (or was disconnected)
    callPickClose();
    hangUp(true);
    outCalls.clear();
    clearTimeout(callTimer);
    callTimer = null;
    renderCallOut();
    $('callBox').hidden = true;
    msg('callMsg', '');
    ringSoundSync();
  }
  function roomPersons() {   // the accounts in this room now (LiveKit's participant attribute "person", from join.php)
    const s = new Set();
    if (!room) return s;
    for (const p of [room.localParticipant, ...room.remoteParticipants.values()]) {
      const id = (p.attributes || {}).person;
      if (id) s.add(id);
    }
    return s;
  }
  const nameOf = (id) => (contacts.contacts.find((c) => c.id === id) || {}).name || '';
  function renderCallPick() {
    const here = roomPersons();
    const sig = JSON.stringify([contacts.contacts.map((c) => [c.id, c.name]), [...here].sort()]);
    if (sig !== pickSig) {   // rebuilt only when someone came, went or the contacts changed; ticks stay
      pickSig = sig;
      const ticked = new Set([...$('callList').querySelectorAll('input:checked')].map((i) => i.value));
      $('callList').replaceChildren(...contacts.contacts.map((c) => {
        const isHere = here.has(c.id);
        const li = el('li', isHere ? 'callc here' : 'callc');
        const lab = el('label', 'cpick');
        const box = document.createElement('input');
        box.type = 'checkbox';
        box.value = c.id;
        box.disabled = isHere;
        box.checked = !isHere && ticked.has(c.id);
        lab.append(box, el('span', 'cname', c.name));
        if (isHere) lab.append(el('span', 'chere', 'here'));
        li.append(lab);
        return li;
      }));
    }
    $('callNone').hidden = contacts.contacts.length > 0;
    $('callHint').hidden = !contacts.contacts.length;
    callGoState();
  }
  function callGoState() {
    const n = $('callList').querySelectorAll('input:checked').length;
    $('callGo').disabled = n === 0;
    $('callGo').textContent = n > 1 ? `Call ${n}` : 'Call';
  }
  $('callList').addEventListener('change', callGoState);
  function callPickClose() {
    $('callPick').hidden = true;
    $('callOpen').setAttribute('aria-expanded', 'false');
  }
  $('callOpen').addEventListener('click', async () => {
    if (!$('callPick').hidden) { callPickClose(); return; }
    $('callPick').hidden = false;
    $('callOpen').setAttribute('aria-expanded', 'true');
    msg('callMsg', '');
    pickSig = '';
    renderCallPick();
    if (!await loadContacts() && !contacts.contacts.length && acctBody()) msg('callMsg', T.network, true);
  });
  $('callClose').addEventListener('click', callPickClose);
  $('callGo').addEventListener('click', async () => {
    const to = [...$('callList').querySelectorAll('input:checked')].map((i) => i.value).slice(0, 11);
    if (!to.length || !room || !current) return;
    $('callGo').disabled = true;
    msg('callMsg', '');
    try {
      const [r, j] = await acctPost({ call: 'ring', room: current.id, to });
      if (!r.ok) {
        if (r.status !== 401) {
          msg('callMsg', r.status === 409 ? T.full : r.status === 429 ? T.callsTooMany : r.status === 404 ? T.roomGone
            : r.status === 403 ? T.callNotIn : r.status === 503 ? T.callBusy : T.server, true);
        }
        callGoState();
        return;
      }
      const now = Date.now();
      for (const c of j.calls || []) {
        outCalls.set(c.id || `to-${c.to}`, { id: c.id || null, to: c.to, name: c.name || nameOf(c.to), state: c.state, end: liveCall(c) ? 0 : now });
      }
      for (const b of $('callList').querySelectorAll('input:checked')) b.checked = false;
      callPickClose();
      renderCallOut();
      callPoll();
    } catch (_) {
      msg('callMsg', T.network, true);
      callGoState();
    }
  });
  function callPoll() {
    clearTimeout(callTimer);
    callTimer = null;
    const ids = [...outCalls.values()].filter((c) => c.id && liveCall(c)).map((c) => c.id);
    if (!ids.length || !room) return;
    callTimer = setTimeout(async () => {
      callTimer = null;
      try {
        const [r, j] = await acctPost({ call: 'state', ids });
        if (r.ok) {
          for (const s of j.calls || []) {
            const c = outCalls.get(s.id);
            if (c && c.state !== s.state) { c.state = s.state; if (!liveCall(c)) c.end = Date.now(); }
          }
        }
      } catch (_) { /* the next round */ }
      if (!room) return;
      renderCallOut();
      callPoll();
    }, 2000);
  }
  function renderCallOut() {
    const now = Date.now();
    // a line only while it rings and once that person joined (owner 2026-11-24: «The account called is only visible
    // while calling and if joined, not after call didnt come trhough»): declined, no answer, hung up, over, already
    // here or not a contact: gone at once; "Joined" a minute later
    for (const [k, c] of outCalls) {
      if (!liveCall(c) && (c.state !== 'answered' || (c.end && now - c.end > 60000))) outCalls.delete(k);
    }
    const list = [...outCalls.values()];
    $('callOut').hidden = !list.length;
    $('callOut').replaceChildren(...list.map((c) => {
      const li = el('li', `cout ${c.state}`);
      li.append(el('span', 'cname', c.name || '…'), el('span', 'cstate', CALL_TEXT[c.state] || c.state));
      return li;
    }));
    $('callHang').hidden = !list.some(liveCall);
    clearTimeout(callFade);
    callFade = list.length && !list.some(liveCall) ? setTimeout(renderCallOut, 61000) : null;
  }
  async function hangUp(quiet) {   // the calls still ringing from here stop
    const live = [...outCalls.values()].filter((c) => c.id && liveCall(c));
    await Promise.all(live.map(async (c) => {
      try {
        const [r, j] = await acctPost({ call: 'cancel', id: c.id });
        c.state = r.ok && j.state ? j.state : 'cancelled';
      } catch (_) { c.state = 'cancelled'; }
      c.end = Date.now();
    }));
    if (!quiet) { renderCallOut(); callPoll(); }
  }
  $('callHang').addEventListener('click', () => hangUp(false));

  // ------------------------------------------------------------ calls to you (CALLS.md)
  // A ring: "<name> is calling you · <room>" with Answer and Decline, and the ring sound for up to 30 s (its
  // "until"). It reaches the page over the join stream while it is open (below), from the service worker when
  // a push arrives (sw.js), or from join.php "call incoming" (opened from a ring's note, or a look when the
  // page comes back into view). Over elsewhere (answered or declined on another device): gone without a
  // word; missed, or hung up by the caller: "Missed call from <name>".
  const ringDone = new Map();   // call id -> when it ended here: a late or replayed ring for it stays away
  const ICON_PHONE = 'M6.62 10.79a15.05 15.05 0 0 0 6.59 6.59l2.2-2.2a1 1 0 0 1 1.02-.24c1.12.37 2.33.57 3.57.57a1 1 0 0 1 1 1V20a1 1 0 0 1-1 1A17 17 0 0 1 3 4a1 1 0 0 1 1-1h3.5a1 1 0 0 1 1 1c0 1.25.2 2.45.57 3.57a1 1 0 0 1-.25 1.02l-2.2 2.2Z';
  function phoneIcon(cls) {
    const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    s.setAttribute('viewBox', '0 0 24 24');
    s.setAttribute('class', cls);
    s.setAttribute('aria-hidden', 'true');
    const p = document.createElementNS('http://www.w3.org/2000/svg', 'path');
    p.setAttribute('d', ICON_PHONE);
    s.append(p);
    return s;
  }
  function ringShow(d) {   // d: a stream or push ring {call, from: name, ...}, or an "incoming" one {id, name, ...}
    const id = String((d && (d.call || d.id)) || '');
    if (!/^[A-Za-z0-9_-]{8,40}$/.test(id) || !acctBody() || !callsOn() || rings.has(id) || ringDone.has(id)) return;
    if (d.state && d.state !== 'ringing') return;   // picked up already (an encrypted room's password is being typed)
    const until = Number(d.until) || 0;
    if (until * 1000 < Date.now() - 2000) return;   // over by its own clock
    const rg = { id, name: String(d.name !== undefined ? d.name : d.from || ''), room: String(d.room || ''),
      e2ee: d.e2ee === true || d.e2ee === 1 || d.e2ee === '1', until, el: null, timer: null, busy: false, picked: false, salt: null };
    rings.set(id, rg);
    // drawn a moment later: a stream that connects replays the last 40 s, a ring and its end arrive together then
    rg.timer = setTimeout(() => ringDraw(rg), 250);
  }
  function ringDraw(rg) {
    if (rings.get(rg.id) !== rg || rg.el) return;
    clearTimeout(rg.timer);
    const box = el('div', 'ring');
    box.dataset.id = rg.id;
    const head = el('div', 'ring-head');
    const txt = el('div', 'ring-txt');
    txt.append(el('strong', '', rg.name || 'Someone'), document.createTextNode(' is calling you'));
    if (rg.room) txt.append(el('span', 'ring-room', rg.room + (rg.e2ee ? ' · encrypted' : '')));
    head.append(phoneIcon('ring-ico'), txt);
    const acts = el('div', 'ring-acts');
    const no = el('button', 'ctl danger', 'Decline');
    no.type = 'button';
    const yes = el('button', 'primary', 'Answer');
    yes.type = 'button';
    acts.append(no, yes);
    const form = el('form', 'ring-pw');
    form.hidden = true;
    form.noValidate = true;
    const pw = document.createElement('input');
    pw.type = 'password';
    pw.autocomplete = 'off';
    pw.id = `ringpw-${rg.id}`;
    const lab = el('label', '', 'This room is end-to-end encrypted. Its password:');
    lab.htmlFor = pw.id;
    const go = el('button', 'primary', 'Join');
    go.type = 'submit';
    const back = el('button', 'linkbtn', 'Decline');
    back.type = 'button';
    form.append(lab, pw, go, back);
    const m = el('p', 'msg');
    box.append(head, acts, form, m);
    Object.assign(rg, { el: box, acts, form, pw, msgEl: m });
    no.addEventListener('click', () => ringDecline(rg.id));
    back.addEventListener('click', () => ringDecline(rg.id));
    yes.addEventListener('click', () => ringAnswer(rg.id));
    form.addEventListener('submit', (ev) => { ev.preventDefault(); ringUnlock(rg.id); });
    $('rings').prepend(box);
    rg.timer = setTimeout(() => ringGone(rg.id, 'missed'), Math.max(0, rg.until * 1000 - Date.now()) + 4000);   // the server's own word comes first
    ringSoundSync();
    ringWatch();
    if (pageSeen()) ringNoteClose(rg.id);   // seen here: the system's note can go
  }
  function ringSay(rg, text, isErr) {
    if (!rg.msgEl) return;
    rg.msgEl.textContent = text || '';
    rg.msgEl.classList.toggle('err', !!isErr);
  }
  function ringGone(id, why) {   // why: missed, cancelled (a missed call), answered, declined, '' (just gone)
    ringDone.set(id, Date.now());
    for (const [k, t] of ringDone) if (Date.now() - t > 180000) ringDone.delete(k);
    const rg = rings.get(id);
    if (!rg) return;
    clearTimeout(rg.timer);
    rings.delete(id);
    if (rg.el) rg.el.remove();
    if ((why === 'missed' || why === 'cancelled') && rg.el && !rg.picked) missedShow(rg);
    if (why === 'answered' || why === 'declined' || pageSeen()) ringNoteClose(id);
    ringSoundSync();
  }
  function ringOver(d) {   // a call_end from the stream or a push
    const id = String((d && d.call) || '');
    const rg = rings.get(id);
    if (rg && (rg.busy || rg.salt) && d.why === 'answered') return;   // our own answer, on its way
    ringGone(id, String(d.why || ''));
  }
  function missedShow(rg) {
    const box = el('div', 'ring missed');
    const txt = el('div', 'ring-txt');
    txt.append(document.createTextNode('Missed call from '), el('strong', '', rg.name || 'someone'));
    if (rg.room) txt.append(el('span', 'ring-room', rg.room));
    const x = el('button', 'ring-x', '×');
    x.type = 'button';
    x.setAttribute('aria-label', 'Dismiss');
    x.addEventListener('click', () => box.remove());
    box.append(phoneIcon('ring-ico missed'), txt, x);
    $('rings').append(box);
  }
  // on screen and in front (as sw.js inFront): then this page shows a call, and the system's note can go
  const pageSeen = () => document.visibilityState === 'visible' && document.hasFocus();
  function ringNoteClose(id) {   // the system's note for this ring (sw.js), when this page has taken over
    if (!('serviceWorker' in navigator)) return;
    navigator.serviceWorker.getRegistration().then((reg) => (reg ? reg.getNotifications({ tag: `voice-room-call-${id}` }) : []))
      .then((ns) => ns.forEach((n) => n.close())).catch(() => {});
  }
  function audioInClick() {   // as the Join button: made in a click, or browsers may keep it silent
    const AC = window.AudioContext || window.webkitAudioContext;
    if (!actx && AC) { try { actx = new AC(); } catch (_) { actx = null; } }
    if (actx && actx.state === 'suspended') actx.resume().catch(() => {});
    if (ns === 'strong') nsContext();
  }
  async function ringDecline(id) {
    const rg = rings.get(id);
    if (rg) rg.picked = true;
    ringGone(id, 'declined');
    try { await acctPost({ call: 'decline', id }); } catch (_) { /* it stops ringing after 30 s anyway */ }
  }
  async function ringAnswer(id, auth, key) {
    const rg = rings.get(id);
    if (!rg || rg.busy) return;
    if (!rg.el) ringDraw(rg);
    if (!LK) { ringSay(rg, T.sdkMissing, true); return; }
    if (rg.e2ee && !(LK.isE2EESupported && LK.isE2EESupported())) { ringSay(rg, T.noE2ee, true); return; }
    audioInClick();
    rg.busy = true;
    rg.picked = true;
    ringSoundSync();
    ringSay(rg, auth ? T.unlocking : T.checking);
    let r;
    let j;
    try {
      const body = { call: 'answer', id, device };
      if (auth) body.auth = auth;
      [r, j] = await acctPost(body);
    } catch (_) {
      rg.busy = false;
      ringSay(rg, T.network, true);
      ringSoundSync();
      return;
    }
    if (r.ok) {   // the same reply as a join, for that room
      ringGone(id, 'answered');
      if (j.grant) store.set('voice.grant', j.grant);
      if (j.vapid) store.set('voice.vapid', j.vapid);
      if (room) await leaveForCall();
      msg('joinMsg', '');
      busy(true);
      await enter(j, key || null);
      return;
    }
    rg.busy = false;
    if (r.status === 401 && j.error === 'auth' && j.salt) {   // an encrypted room: its password, then answer again
      rg.salt = String(j.salt);
      rg.iter = Number(j.iter) || privIter;
      rg.acts.hidden = true;
      rg.form.hidden = false;
      clearTimeout(rg.timer);
      rg.timer = setTimeout(() => ringGone(id, ''), 125000);   // the server holds it for 2 minutes
      ringSay(rg, '');
      ringSoundSync();
      setTimeout(() => rg.pw.focus(), 0);
      return;
    }
    if (r.status === 401 && j.error === 'auth') { ringSay(rg, T.wrongPw, true); rg.pw.select(); return; }
    if (r.status === 401) { ringGone(id, ''); return; }   // logged out (acctPost said so)
    if (r.status === 409 && j.error === 'over') {
      ringSay(rg, T.callOver, true);
      clearTimeout(rg.timer);
      rg.timer = setTimeout(() => ringGone(id, ''), 2500);
      return;
    }
    ringSay(rg, r.status === 409 ? T.full : r.status === 404 ? T.roomGone : r.status === 429 ? T.limited : T.server, true);
    ringSoundSync();
  }
  async function ringUnlock(id) {   // an encrypted room's password -> its proof and key, as for joining it
    const rg = rings.get(id);
    if (!rg || rg.busy || !rg.salt) return;
    const pw = rg.pw.value;
    if (!pw) { rg.pw.focus(); return; }
    audioInClick();
    ringSay(rg, T.unlocking);
    let d;
    try { d = await derive(pw, rg.salt, rg.iter); } catch (_) { ringSay(rg, T.server, true); return; }
    await ringAnswer(id, d.auth, d.key);
  }
  async function leaveForCall() {   // answering while in another room: that one first (CALLS.md)
    const r = room;
    if (!r) return;
    try { await r.disconnect(); } catch (_) { /* left() runs anyway */ }
    if (room === r) left(r, (LK.DisconnectReason || {}).CLIENT_INITIATED);
  }
  // join.php's list of calls ringing for you: new ones ring (add), the ones it no longer lists stop
  let ringWatchTimer = null;
  function ringWatch() {   // while a ring is up: a look every 4 s, for when the stream is not there
    if (ringWatchTimer || !rings.size) return;
    ringWatchTimer = setTimeout(async () => {
      ringWatchTimer = null;
      if (!rings.size) return;
      await checkIncoming(false);
      ringWatch();
    }, 4000);
  }
  async function checkIncoming(add) {
    if (!acctBody()) return;
    let list;
    try {
      const [r, j] = await acctPost({ call: 'incoming' });
      if (!r.ok || !Array.isArray(j.calls)) return;
      list = j.calls;
    } catch (_) { return; }
    const listed = new Map(list.map((c) => [String(c.id), c]));
    for (const [id, rg] of rings) {
      const c = listed.get(id);
      if (rg.busy || rg.salt) continue;   // being answered here
      if (!c) ringGone(id, Date.now() > rg.until * 1000 ? 'missed' : '');   // over: answered or declined elsewhere, or missed
      else if (c.state !== 'ringing') ringGone(id, '');   // picked up on another device
    }
    if (add && callsOn()) for (const c of list) ringShow(c);
  }
  let lastLook = 0;
  document.addEventListener('visibilitychange', () => {   // back in view: what rings now (the stream may have been asleep)
    if (document.visibilityState !== 'visible' || !acctBody() || !callsOn() || Date.now() - lastLook < 10000) return;
    lastLook = Date.now();
    checkIncoming(true);
    if (!es && !esTimer) streamSync();
  });

  // The ring sound (sounds/ring.wav, the same in all apps). Outside a room it loops as long as a call rings.
  // In a room the microphone would carry it to the others: there it sounds once every 7 s, like a call
  // waiting, through the page's AudioContext, and the microphone sends silence while it plays (sfxGate).
  const RING_URL = 'ring.wav?v=2';   // v=2 (2026-11-24): the Chopin ring (CALLS.md), so cached browsers fetch it
  let ringEl = null;
  let ringBuf = null;
  let ringBufLoading = false;
  let ringRoomTimer = null;
  function ringSoundSync() {
    const want = [...rings.values()].some((rg) => rg.el && !rg.busy && !rg.salt);
    const inRoom = !!(room && actx);
    if ((!want || inRoom) && ringEl && !ringEl.paused) { ringEl.pause(); ringEl.currentTime = 0; }
    if (!want || !inRoom) { clearInterval(ringRoomTimer); ringRoomTimer = null; }
    if (!want) return;
    if (inRoom) {
      if (!ringRoomTimer) { ringRoomTimer = setInterval(ringOnce, 7000); ringOnce(); }
      return;
    }
    if (!ringEl) { ringEl = new Audio(RING_URL); ringEl.loop = true; }
    ringEl.volume = 0.9;
    if (ringEl.paused) {
      ringEl.play().catch(() => {   // no click on this page yet: the browser holds the sound back until one
        document.addEventListener('pointerdown', () => ringSoundSync(), { once: true });
      });
    }
  }
  function ringOnce() {
    if (!actx || !ringRoomTimer) return;
    if (!ringBuf) {
      if (ringBufLoading) return;
      ringBufLoading = true;
      fetch(RING_URL).then((r) => r.arrayBuffer()).then((b) => new Promise((ok, no) => actx.decodeAudioData(b, ok, no)))
        .then((buf) => { ringBuf = buf; ringOnce(); }).catch(() => {}).then(() => { ringBufLoading = false; });
      return;
    }
    if (actx.state === 'suspended') actx.resume().catch(() => {});
    const src = actx.createBufferSource();
    src.buffer = ringBuf;
    const g = actx.createGain();
    const o = out(actx);
    g.gain.value = 0.5 * Math.min(1, volume / VOL_NORMAL) * o.gain;   // follows the volume row, like the plop
    src.connect(g).connect(o.node);
    if (g.gain.value > 0) sfxGate(ringBuf.duration + (actx.outputLatency || actx.baseLatency || 0) + 0.3);
    src.start();
    ringPlays++;
  }
  let ringPlays = 0;
  // bench check, read only: does it ring, and how (loop outside a room, once every 7 s in one)
  window.voiceRoomRingState = () => ({ loop: !!(ringEl && !ringEl.paused), inRoom: !!ringRoomTimer, plays: ringPlays, rings: rings.size });

  // ------------------------------------------------------------ the join stream (CALLS.md)
  // While an account is logged in here with calls on, the page keeps wss-front.mjs's /events open (it lets
  // only this site's page read it): rings, their end, contact requests, the instant they happen, also with no
  // notification permission and in the Windows app. Its proof is the account's own ("listen", join.php),
  // kept as long as the login is. The browser's own reconnect is never used (it would send Last-Event-ID):
  // after an error a fresh one, a little later.
  const STREAM = ((document.querySelector('meta[name="vr-stream"]') || {}).content) || '';
  let es = null;
  let esTimer = null;
  let esFails = 0;
  let esOpening = false;
  let listenAsk = null;   // one question at a time (the stream and the subscription may both want it at the start)
  async function listenGrant(fresh) {
    if (!acctBody()) return null;
    const s = store.get('voice.login') ? store : session;
    const have = s.get('voice.listen');
    if (have && !fresh && grantDays(have) < 20) return have;
    if (listenAsk) return listenAsk;
    listenAsk = (async () => {
      try {
        const [r, j] = await acctPost({ listen: true, device });
        if (!r.ok || !j.grant) return null;
        s.set('voice.listen', j.grant);
        if (j.vapid) store.set('voice.vapid', j.vapid);
        return j.grant;
      } catch (_) { return null; }
    })();
    try { return await listenAsk; } finally { listenAsk = null; }
  }
  function streamSync() {
    const want = !!(STREAM && acctBody() && callsOn() && typeof EventSource === 'function');
    if (!want) { streamClose(); return; }
    if (es || esTimer || esOpening) return;
    streamOpen();
  }
  function streamClose() {
    clearTimeout(esTimer);
    esTimer = null;
    if (es) { es.close(); es = null; }
  }
  function streamRetry() {
    clearTimeout(esTimer);
    esTimer = setTimeout(() => { esTimer = null; streamSync(); }, Math.min(60, 5 * Math.max(1, esFails)) * 1000);
  }
  async function streamOpen() {
    esOpening = true;
    const who = login;
    const g = await listenGrant(esFails >= 3);   // several failures in a row: a fresh proof
    esOpening = false;
    if (who !== login || es || !acctBody() || !callsOn()) { streamSync(); return; }
    if (!g) { esFails++; streamRetry(); return; }
    const s = new EventSource(`${STREAM}?g=${encodeURIComponent(g)}`);
    es = s;
    const data = (e) => { try { return JSON.parse(e.data); } catch (_) { return null; } };
    s.addEventListener('call', (e) => { const d = data(e); if (d) ringShow(d); });
    s.addEventListener('call_end', (e) => { const d = data(e); if (d) ringOver(d); });
    s.addEventListener('contact', () => { loadContacts(); });
    s.onopen = () => { esFails = 0; };
    s.onerror = () => {
      if (es !== s) return;
      s.close();
      es = null;
      esFails++;
      streamRetry();
    };
  }

  // ------------------------------------------------------------ the service worker's part (sw.js)
  // A push that arrives while the page is open is handed to it too: rings ring here, their end ends them.
  // A click in a ring's note: show the ring here, answer it or decline it. For a Decline with no page open,
  // sw.js finds the account in IndexedDB ("voice-room", only while the login is remembered on this device).
  if ('serviceWorker' in navigator) {
    navigator.serviceWorker.addEventListener('message', (e) => {
      const m = e.data || {};
      if (m.type === 'vr-call' && m.d) ringShow(m.d);
      else if (m.type === 'vr-call-end' && m.d) ringOver(m.d);
      else if (m.type === 'vr-contact') loadContacts();
      else if (m.type === 'vr-call-action') callAction(String(m.call || ''), String(m.act || 'open'));
      else if (m.type === 'vr-show' && m.what === 'contacts') showContacts();
    });
  }
  function idbAcct() {
    const a = login && store.get('voice.login') ? acctBody() : null;   // a login only for this session stays out
    try {
      const rq = indexedDB.open('voice-room', 1);
      rq.onupgradeneeded = () => rq.result.createObjectStore('kv');
      rq.onsuccess = () => {
        const db = rq.result;
        try {
          const tx = db.transaction('kv', 'readwrite');
          if (a) tx.objectStore('kv').put(a, 'acct'); else tx.objectStore('kv').delete('acct');
          tx.oncomplete = () => db.close();
          tx.onerror = () => db.close();
        } catch (_) { db.close(); }
      };
    } catch (_) { /* no IndexedDB here: Decline in a note opens the page instead */ }
  }
  async function callAction(id, act) {
    if (!id || !acctBody()) return;
    if (!rings.has(id)) await checkIncoming(true);
    const rg = rings.get(id);
    if (!rg) { if (act !== 'decline') msg(room ? 'roomMsg' : 'joinMsg', T.callOver); return; }
    if (!rg.el) ringDraw(rg);
    if (act === 'decline') ringDecline(id);
    else if (act === 'answer') ringAnswer(id);
  }
  // A ring's note opened this page: #call=<id>[&act=answer|decline]; a contact request's: #show=contacts.
  // Not logged in, it waits for the owner check (owner.php) before it says so: the owner may be the one.
  let ownerKnown = false;
  function takeCallFromHash() {
    const h = location.hash.replace(/^#/, '');
    const c = /(?:^|&)call=([A-Za-z0-9_-]{8,40})(?:&act=(answer|decline))?(?:&|$)/.exec(h);
    const show = /(?:^|&)show=contacts(?:&|$)/.test(h);
    if (!c && !show) return;
    if (!login && !ownerKnown) return;
    history.replaceState(null, '', location.pathname + location.search);
    if (!login) { if (!room) msg('joinMsg', T.callLogin); return; }
    if (show) { showContacts(); return; }
    callAction(c[1], c[2] || 'open');
  }
  window.addEventListener('hashchange', takeCallFromHash);

  // Logged in as someone else, or out: the old account's calls stop here (its rings, its stream, its
  // subscription's calls), the new one's start.
  function callsLoginChanged(before, oldListen) {
    streamClose();
    esFails = 0;
    for (const id of [...rings.keys()]) ringGone(id, '');
    contacts = { contacts: [], incoming: [], outgoing: [] };
    renderContacts();
    renderContactsBadge();
    $('callBox').hidden = !(room && acctBody());
    if (!acctBody()) callPickClose();
    idbAcct();
    pushSync(before ? oldListen : null).then(renderNotify);
    callsStart();
  }
  function callsStart() {   // as logged in now: the stream, what rings already, requests in the address book
    streamSync();
    renderCallsRow();
    if (!acctBody()) return;
    if (callsOn()) checkIncoming(true);
    loadContacts();
    takeCallFromHash();
  }

  renderNotify();   // the switch under the join card from the start
  idbAcct();
  callsStart();
  pushSync();
})();
