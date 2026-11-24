//! The icon in the notification area, as the current Windows app has it (windows/main.go): closing the
//! window keeps Voice Room running there (after leaving the room: nobody stays in a room unseen), and
//! from there it tells you when someone joins. Any click on the icon opens its menu; clicking a
//! notification opens the window. The icon has a small window of its own, never shown, on a thread of
//! its own: it gets the icon's clicks whatever the app's window is doing.
//!
//! The icon's thread also has the microphone's keys that work in every window (mic_keys.rs): chosen in
//! the icon's menu, Windows' to hand over only while you are in a room.
//!
//! Only Windows has it. Elsewhere (the Linux build, for bench pictures) there is no icon: closing the
//! window ends the app, and a notification is a line in the log.
use std::sync::{
    atomic::{AtomicBool, AtomicIsize, Ordering},
    Arc, Mutex, OnceLock,
};

use tokio::sync::mpsc::UnboundedSender;

use crate::{
    session::{self, Cmd},
    watch,
};

pub const TITLE: &str = "Voice Room";
const HINT: &str = "Voice Room keeps running here and tells you when someone joins. Click this icon for its menu.";

/// What the icon's menu acts on: the room thread, what the window shows, the join watcher.
#[cfg_attr(not(windows), allow(dead_code))]
struct Link {
    tx: UnboundedSender<Cmd>,
    state: session::Shared,
    watch: watch::Shared,
}

#[cfg_attr(not(windows), allow(dead_code))]
enum Job {
    /// A notification: title line, text, with the plop or without.
    Balloon { head: String, text: String, plop: bool, quiet: bool },
    Tip(String),
}

#[cfg_attr(not(windows), allow(dead_code))]
struct Inner {
    /// The icon is there; only then does closing the window keep the app running.
    added: AtomicBool,
    /// The app's window, and the icon's own.
    main: AtomicIsize,
    icon: AtomicIsize,
    link: OnceLock<Link>,
    jobs: Mutex<Vec<Job>>,
    tip: Mutex<String>,
}

#[derive(Clone)]
pub struct Tray(Arc<Inner>);

impl Tray {
    /// Puts the icon into the notification area (Windows). `wanted` false: no icon at all (tests).
    pub fn start(wanted: bool) -> Tray {
        let inner = Arc::new(Inner {
            added: AtomicBool::new(false),
            main: AtomicIsize::new(0),
            icon: AtomicIsize::new(0),
            link: OnceLock::new(),
            jobs: Mutex::new(Vec::new()),
            tip: Mutex::new(TITLE.to_string()),
        });
        if wanted {
            os::start(&inner);
        }
        Tray(inner)
    }

    pub fn connect(&self, tx: UnboundedSender<Cmd>, state: session::Shared, watch: watch::Shared) {
        let _ = self.0.link.set(Link { tx, state, watch });
    }

    /// The app's window, as the system knows it (0: unknown, then it is never hidden).
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn set_window(&self, hwnd: isize) {
        self.0.main.store(hwnd, Ordering::Relaxed);
    }

    /// Closing the window can keep the app running: the icon is there and the window is known.
    pub fn keeps_running(&self) -> bool {
        self.0.added.load(Ordering::Relaxed) && self.0.main.load(Ordering::Relaxed) != 0
    }

    /// The window goes, the icon stays. From the window's own thread.
    pub fn hide(&self) {
        os::hide(&self.0);
    }

    /// The first time the window is closed: where the app went.
    pub fn hint(&self) {
        self.job(Job::Balloon { head: TITLE.to_string(), text: HINT.to_string(), plop: false, quiet: false });
    }

    /// A join notification, just "<name> Joined" (owner: «nothing else»). It goes in the title line with
    /// a blank text: a notification without a title is an edge case Windows may skip, and an empty text
    /// would take it away. Its sound is Voice Room's plop, not Windows' own.
    pub fn notify(&self, text: &str, plop: bool) {
        log::info!("notification: {}", if plop { "with the plop" } else { "without a sound (you are in a room)" });
        self.job(Job::Balloon { head: text.to_string(), text: " ".to_string(), plop, quiet: true });
    }

    /// A word from the app itself (what "Check for updates" found), without a sound.
    pub fn word(&self, text: &str) {
        log::info!("notification: {text}");
        self.job(Job::Balloon { head: text.to_string(), text: " ".to_string(), plop: false, quiet: true });
    }

    /// A notification with a title line and a text, quiet (a call: the ring is its sound; a missed call).
    pub fn note(&self, head: &str, text: &str) {
        log::info!("notification: a call's");
        let text = if text.trim().is_empty() { " " } else { text };
        self.job(Job::Balloon { head: head.to_string(), text: text.to_string(), plop: false, quiet: true });
    }

    /// The window comes up (a call rings): shown, restored, in front where Windows allows it.
    pub fn bring_up(&self) {
        os::bring_up(&self.0);
    }

    /// What the icon says when the mouse rests on it: who is in the room.
    pub fn tip(&self, text: &str) {
        if let Ok(mut t) = self.0.tip.lock() {
            if *t == text {
                return;
            }
            *t = text.to_string();
        }
        self.job(Job::Tip(text.to_string()));
    }

    /// However the app ends, the icon goes with it.
    pub fn remove(&self) {
        os::remove(&self.0);
    }

    fn job(&self, job: Job) {
        if !self.0.added.load(Ordering::Relaxed) {
            return;
        }
        if let Ok(mut jobs) = self.0.jobs.lock() {
            jobs.push(job);
        }
        os::wake(&self.0);
    }
}

/// One app: a second start brings the first one's window up (not at login) and ends.
pub fn already_running(show: bool) -> bool {
    os::already_running(show)
}

#[cfg(not(windows))]
mod os {
    use super::Inner;
    use std::sync::Arc;

    pub fn start(_: &Arc<Inner>) {}
    pub fn hide(_: &Inner) {}
    pub fn remove(_: &Inner) {}
    pub fn wake(_: &Inner) {}
    pub fn bring_up(_: &Inner) {}
    pub fn already_running(_: bool) -> bool {
        false
    }
}

#[cfg(windows)]
mod os {
    use std::{
        mem::{size_of, zeroed},
        ptr::{null, null_mut},
        sync::{
            atomic::{AtomicIsize, AtomicU32, Ordering},
            Arc, Mutex, OnceLock,
        },
        time::{Duration, Instant},
    };

    use windows_sys::Win32::{
        Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, WPARAM},
        System::{
            LibraryLoader::GetModuleHandleW,
            Registry::{
                RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE,
                REG_SZ,
            },
            Threading::CreateMutexW,
        },
        UI::{
            Input::KeyboardAndMouse::{GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT},
            Shell::{
                Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIIF_LARGE_ICON, NIIF_NOSOUND, NIIF_USER, NIM_ADD, NIM_DELETE,
                NIM_MODIFY, NIN_BALLOONUSERCLICK, NOTIFYICONDATAW,
            },
            WindowsAndMessaging::{
                AllowSetForegroundWindow, AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW, FindWindowW,
                GetCursorPos, GetMessageW, GetSystemMetrics, GetWindowThreadProcessId, IsIconic, KillTimer, LoadImageW, PostMessageW, RegisterClassExW,
                RegisterWindowMessageW, SetForegroundWindow, SetTimer, ShowWindow, ShowWindowAsync, TrackPopupMenu, TranslateMessage, HMENU, IMAGE_ICON,
                MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, MSG, SM_CXICON, SM_CXSMICON, SM_CYICON, SM_CYSMICON, SW_HIDE, SW_RESTORE,
                SW_SHOW, TPM_BOTTOMALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_CONTEXTMENU, WM_HOTKEY, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP,
                WM_TIMER, WNDCLASSEXW, WS_POPUP,
            },
        },
    };

    use super::{Inner, Job};
    use crate::{
        mic_keys::{Hold, SysKey, SysKeys, FLIP, TALK},
        session::{Cmd, Phase},
    };

    /// The icon's clicks; work handed over from other threads; another start of the app asking this one to show itself.
    const WM_TRAY: u32 = WM_APP + 1;
    const WM_JOBS: u32 = WM_APP + 2;
    const WM_SHOW: u32 = WM_APP + 3;
    const CLASS: &str = "VoiceRoomNativeTray";
    const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const RUN_VALUE: &str = "VoiceRoomNative";
    static INNER: OnceLock<Arc<Inner>> = OnceLock::new();
    /// "TaskbarCreated": Explorer restarted, the icon must be added again.
    static REBORN: AtomicU32 = AtomicU32::new(0);
    static SMALL: AtomicIsize = AtomicIsize::new(0);
    static LARGE: AtomicIsize = AtomicIsize::new(0);

    // ---- the microphone's keys in every window (mic_keys.rs)
    /// The numbers Windows knows the two keys by, and the icon's two clocks: one looks whether the keys
    /// are to be registered or given back (the room was joined or left, the menu's choice changed), one
    /// runs while the talk key is down and looks for its release (Windows only tells of the press).
    const HOT_FLIP: i32 = 1;
    const HOT_TALK: i32 = 2;
    const T_KEYS: usize = 1;
    const T_HELD: usize = 2;
    /// The menu's numbers for the keys: "No key", then the list's keys in their order.
    const M_FLIP: usize = 20;
    const M_TALK: usize = 30;

    /// What Windows has registered for this app right now, the keys it refused (another program has
    /// them; asked again only after a new choice or the next join), and whether the talk key is down.
    struct Hot {
        have: SysKeys,
        refused: SysKeys,
        held: bool,
    }
    static HOT: Mutex<Hot> = Mutex::new(Hot { have: SysKeys { flip: None, talk: None }, refused: SysKeys { flip: None, talk: None }, held: false });

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Copies a text into one of the notification's fixed fields, cut where it has to be.
    fn set_w(dst: &mut [u16], s: &str) {
        let mut n = 0;
        for ch in s.chars() {
            let mut b = [0u16; 2];
            let u = ch.encode_utf16(&mut b);
            if n + u.len() >= dst.len() {
                break;
            }
            dst[n..n + u.len()].copy_from_slice(u);
            n += u.len();
        }
        dst[n] = 0;
    }

    pub fn start(inner: &Arc<Inner>) {
        if INNER.set(inner.clone()).is_err() {
            return;
        }
        let (ready, wait) = std::sync::mpsc::channel::<()>();
        let inner = inner.clone();
        let made = std::thread::Builder::new().name("tray".into()).spawn(move || unsafe { run(inner, ready) });
        if made.is_ok() {
            let _ = wait.recv_timeout(Duration::from_secs(3)); // so the window knows from its first frame whether the icon is there
        }
    }

    unsafe fn run(inner: Arc<Inner>, ready: std::sync::mpsc::Sender<()>) {
        let inst = GetModuleHandleW(null());
        // the app icon is resource 1 of this program (build.rs)
        SMALL.store(LoadImageW(inst, 1 as _, IMAGE_ICON, GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), 0) as isize, Ordering::Relaxed);
        LARGE.store(LoadImageW(inst, 1 as _, IMAGE_ICON, GetSystemMetrics(SM_CXICON), GetSystemMetrics(SM_CYICON), 0) as isize, Ordering::Relaxed);
        REBORN.store(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()), Ordering::Relaxed);
        let class = wide(CLASS);
        let mut wc: WNDCLASSEXW = zeroed();
        wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
        wc.lpfnWndProc = Some(proc);
        wc.hInstance = inst;
        wc.lpszClassName = class.as_ptr();
        RegisterClassExW(&wc);
        let hwnd = CreateWindowExW(0, class.as_ptr(), class.as_ptr(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), inst, null());
        log::info!("icon window: {}", if hwnd.is_null() { "could not be made" } else { "made" });
        if hwnd.is_null() {
            let _ = ready.send(());
            return;
        }
        inner.icon.store(hwnd as isize, Ordering::Relaxed);
        add(&inner);
        SetTimer(hwnd, T_KEYS, 400, None);
        let _ = ready.send(());
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        let Some(inner) = INNER.get() else { return DefWindowProcW(hwnd, msg, wp, lp) };
        let reborn = REBORN.load(Ordering::Relaxed);
        match msg {
            WM_TRAY => {
                // Any click on the icon opens its menu ("Open Voice Room" first), so a click always shows
                // something; clicking a notification opens the window.
                match (lp as u32) & 0xffff {
                    NIN_BALLOONUSERCLICK => show(inner),
                    WM_LBUTTONUP | WM_RBUTTONUP | WM_CONTEXTMENU => menu(inner, hwnd),
                    _ => {}
                }
                0
            }
            WM_JOBS => {
                let jobs: Vec<Job> = inner.jobs.lock().map(|mut j| j.drain(..).collect()).unwrap_or_default();
                for job in jobs {
                    match job {
                        Job::Balloon { head, text, plop, quiet } => {
                            balloon(inner, &head, &text, if quiet { NIIF_NOSOUND } else { 0 });
                            if plop {
                                crate::sound::play(crate::sound::Plop::Notify, 1.0);
                            }
                        }
                        Job::Tip(text) => {
                            let mut d = data(inner);
                            d.uFlags = NIF_TIP;
                            set_w(&mut d.szTip, &text);
                            Shell_NotifyIconW(NIM_MODIFY, &d);
                        }
                    }
                }
                0
            }
            WM_SHOW => {
                show(inner);
                0
            }
            WM_HOTKEY => {
                match wp as i32 {
                    HOT_FLIP => send(inner, Cmd::MuteFlip),
                    HOT_TALK => {
                        // the press; its release is the clock's to find (T_HELD)
                        let first = HOT.lock().map(|mut h| !std::mem::replace(&mut h.held, true)).unwrap_or(false);
                        if first {
                            send(inner, Cmd::Talk(Hold::System, true));
                            SetTimer(hwnd, T_HELD, 25, None);
                        }
                    }
                    _ => {}
                }
                0
            }
            WM_TIMER => {
                match wp {
                    T_KEYS => sync_keys(inner, hwnd),
                    T_HELD => {
                        let key = HOT.lock().ok().and_then(|h| h.have.talk.filter(|_| h.held));
                        // the highest bit says "down right now"
                        if !key.is_some_and(|k| GetAsyncKeyState(k.vk as i32) < 0) {
                            talk_up(inner, hwnd);
                        }
                    }
                    _ => {}
                }
                0
            }
            m if reborn != 0 && m == reborn => {
                add(inner);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }

    fn send(inner: &Inner, cmd: Cmd) {
        if let Some(l) = inner.link.get() {
            let _ = l.tx.send(cmd);
        }
    }

    /// The talk key is up (or no longer this app's): the hold ends.
    unsafe fn talk_up(inner: &Inner, hwnd: HWND) {
        KillTimer(hwnd, T_HELD);
        if HOT.lock().map(|mut h| std::mem::take(&mut h.held)).unwrap_or(false) {
            send(inner, Cmd::Talk(Hold::System, false));
        }
    }

    /// Registers the chosen keys with Windows while you are in a room and gives them back when you
    /// leave: a registered key reaches no other program. A key Windows refuses (another program has it)
    /// is said once, in a notification.
    unsafe fn sync_keys(inner: &Inner, hwnd: HWND) {
        let Some(l) = inner.link.get() else { return };
        let Ok((chosen, in_room)) = l.state.lock().map(|s| (s.sys_keys, matches!(s.phase, Phase::Connected | Phase::Reconnecting))) else { return };
        let want = if in_room { chosen } else { SysKeys::default() };
        let mut refused: Option<&'static SysKey> = None;
        let mut let_go = false;
        {
            let Ok(mut hot) = HOT.lock() else { return };
            let hot = &mut *hot;
            for (id, have, was_refused, want) in [(HOT_FLIP, &mut hot.have.flip, &mut hot.refused.flip, want.flip), (HOT_TALK, &mut hot.have.talk, &mut hot.refused.talk, want.talk)] {
                if *was_refused != want {
                    *was_refused = None; // another choice, or out of the room: ask again next time
                }
                if *have == want || (want.is_some() && *was_refused == want) {
                    continue;
                }
                if have.take().is_some() {
                    UnregisterHotKey(hwnd, id);
                    let_go |= id == HOT_TALK;
                }
                let Some(key) = want else { continue };
                if RegisterHotKey(hwnd, id, key.mods | MOD_NOREPEAT, key.vk) != 0 {
                    *have = Some(key);
                } else {
                    *was_refused = Some(key);
                    refused = Some(key);
                }
                log::info!("the key {} for every window: {}", key.label, if have.is_some() { "Windows registered it" } else { "Windows refused it" });
            }
        }
        if let_go {
            talk_up(inner, hwnd); // the talk key was taken back while it was down
        }
        if let Some(key) = refused {
            balloon(inner, &format!("Voice Room did not get the key {}", key.label), "Another program is using it. Choose another key in this icon's menu.", NIIF_NOSOUND);
        }
    }

    /// The menu's part for the keys: under "Mute and unmute" and "Hold to talk", "No key" and each
    /// list's keys, the chosen one ticked.
    unsafe fn keys_menu(chosen: SysKeys) -> HMENU {
        let sub = CreatePopupMenu();
        if sub.is_null() {
            return sub;
        }
        let item = |id: usize, text: &str, flags: u32| {
            AppendMenuW(sub, MF_STRING | flags, id, wide(text).as_ptr());
        };
        let tick = |on: bool| if on { MF_CHECKED } else { 0 };
        item(0, "Mute and unmute", MF_GRAYED);
        item(M_FLIP, "No key", tick(chosen.flip.is_none()));
        for (i, k) in FLIP.iter().enumerate() {
            item(M_FLIP + 1 + i, k.label, tick(chosen.flip == Some(k)));
        }
        AppendMenuW(sub, MF_SEPARATOR, 0, null());
        item(0, "Hold to talk", MF_GRAYED);
        item(M_TALK, "No key", tick(chosen.talk.is_none()));
        for (i, k) in TALK.iter().enumerate() {
            item(M_TALK + 1 + i, k.label, tick(chosen.talk == Some(k)));
        }
        sub
    }

    unsafe fn data(inner: &Inner) -> NOTIFYICONDATAW {
        let mut d: NOTIFYICONDATAW = zeroed();
        d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        d.hWnd = inner.icon.load(Ordering::Relaxed) as HWND;
        d.uID = 1;
        d
    }

    unsafe fn add(inner: &Inner) {
        let mut d = data(inner);
        d.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        d.uCallbackMessage = WM_TRAY;
        d.hIcon = SMALL.load(Ordering::Relaxed) as _;
        let tip = inner.tip.lock().map(|t| t.clone()).unwrap_or_default();
        set_w(&mut d.szTip, &tip);
        let ok = Shell_NotifyIconW(NIM_ADD, &d) != 0;
        inner.added.store(ok, Ordering::Relaxed);
        log::info!("icon in the notification area: {}", if ok { "added" } else { "Windows did not take it" });
    }

    pub fn remove(inner: &Inner) {
        if inner.added.swap(false, Ordering::Relaxed) {
            unsafe {
                let d = data(inner);
                Shell_NotifyIconW(NIM_DELETE, &d);
            }
        }
    }

    pub fn wake(inner: &Inner) {
        let hwnd = inner.icon.load(Ordering::Relaxed) as HWND;
        if !hwnd.is_null() {
            unsafe { PostMessageW(hwnd, WM_JOBS, 0, 0) };
        }
    }

    /// The icon's own window shows the app's window (as a second start does): it may bring it forward.
    pub fn bring_up(inner: &Inner) {
        let hwnd = inner.icon.load(Ordering::Relaxed) as HWND;
        if !hwnd.is_null() {
            unsafe { PostMessageW(hwnd, WM_SHOW, 0, 0) };
        }
    }

    /// A Windows notification from the icon.
    unsafe fn balloon(inner: &Inner, head: &str, text: &str, extra: u32) {
        let mut d = data(inner);
        d.uFlags = NIF_INFO;
        set_w(&mut d.szInfoTitle, head);
        set_w(&mut d.szInfo, text);
        // no NIIF_RESPECT_QUIET_TIME: newer Windows can count Do Not Disturb as quiet time
        let large = LARGE.load(Ordering::Relaxed);
        d.dwInfoFlags = NIIF_USER | NIIF_LARGE_ICON | extra;
        d.hBalloonIcon = large as _;
        if large == 0 {
            d.dwInfoFlags = NIIF_INFO | extra; // Windows' own info icon when the app icon could not be loaded
        }
        let ok = Shell_NotifyIconW(NIM_MODIFY, &d) != 0;
        log::info!("notification handed to Windows: {}", if ok { "taken" } else { "not taken" });
    }

    unsafe fn show(inner: &Inner) {
        let h = inner.main.load(Ordering::Relaxed) as HWND;
        if h.is_null() {
            return;
        }
        ShowWindowAsync(h, if IsIconic(h) != 0 { SW_RESTORE } else { SW_SHOW });
        SetForegroundWindow(h);
    }

    pub fn hide(inner: &Inner) {
        let h = inner.main.load(Ordering::Relaxed) as HWND;
        if !h.is_null() {
            unsafe { ShowWindow(h, SW_HIDE) };
        }
    }

    unsafe fn menu(inner: &Inner, hwnd: HWND) {
        let m = CreatePopupMenu();
        if m.is_null() {
            return;
        }
        let item = |id: usize, text: &str, flags: u32| {
            AppendMenuW(m, MF_STRING | flags, id, wide(text).as_ptr());
        };
        let (notify, ready) = inner.link.get().and_then(|l| l.watch.lock().ok().map(|w| (w.notify, w.ready()))).unwrap_or((false, false));
        item(5, &format!("{} {} (native rust build)", super::TITLE, env!("CARGO_PKG_VERSION")), MF_GRAYED);
        AppendMenuW(m, MF_SEPARATOR, 0, null());
        item(1, "Open Voice Room", 0);
        let label = if ready { "Notify me when someone joins".to_string() } else { "Notify me when someone joins (join the room once first)".to_string() };
        item(2, &label, if notify { MF_CHECKED } else { 0 });
        item(3, "Start with Windows", if autostart() { MF_CHECKED } else { 0 });
        // the microphone's keys that work whatever window is in front (in the app's own window, M and the
        // space bar always do)
        let chosen = inner.link.get().and_then(|l| l.state.lock().ok().map(|s| s.sys_keys)).unwrap_or_default();
        let keys = keys_menu(chosen);
        if !keys.is_null() {
            AppendMenuW(m, MF_POPUP, keys as usize, wide("Microphone keys in every window").as_ptr());
        }
        // updates (update.rs): look now, or, when a newer version is known, fetch it (the click is this one)
        let newer = inner.link.get().and_then(|l| l.state.lock().ok().and_then(|s| match &s.update {
            crate::update::View::Available { version } | crate::update::View::Failed { version, .. } => Some(version.clone()),
            _ => None,
        }));
        match &newer {
            Some(version) => item(8, &format!("Update to Voice Room {version}"), 0),
            None => item(8, "Check for updates", 0),
        }
        item(7, "Show a test notification", 0);
        AppendMenuW(m, MF_SEPARATOR, 0, null());
        item(4, "Quit Voice Room", 0);
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd); // else the menu stays open when clicking elsewhere
        let cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, null());
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(m);
        log::info!("icon menu: choice {cmd}");
        match cmd {
            1 => show(inner),
            2 => {
                if let Some(l) = inner.link.get() {
                    let _ = l.tx.send(Cmd::Notify(!notify));
                }
            }
            3 => set_autostart(!autostart()),
            4 => quit(inner),
            // a key for every window, or "No key": the room's thread keeps the choice (account.json), and
            // the icon's clock registers it with Windows once you are in a room
            c if (M_FLIP..=M_FLIP + FLIP.len()).contains(&(c as usize)) => {
                let flip = (c as usize).checked_sub(M_FLIP + 1).and_then(|i| FLIP.get(i));
                log::info!("icon menu: the key to mute and unmute in every window: {}", flip.map(|k| k.label).unwrap_or("none"));
                send(inner, Cmd::SysKeys(SysKeys { flip, ..chosen }));
            }
            c if (M_TALK..=M_TALK + TALK.len()).contains(&(c as usize)) => {
                let talk = (c as usize).checked_sub(M_TALK + 1).and_then(|i| TALK.get(i));
                log::info!("icon menu: the key to hold for talking in every window: {}", talk.map(|k| k.label).unwrap_or("none"));
                send(inner, Cmd::SysKeys(SysKeys { talk, ..chosen }));
            }
            8 => {
                if newer.is_some() {
                    show(inner); // the window shows how far it is
                }
                if let Some(l) = inner.link.get() {
                    let _ = l.tx.send(if newer.is_some() { Cmd::Update } else { Cmd::CheckUpdate });
                }
            }
            7 => {
                // does Windows show this app's notifications at all? (Do Not Disturb, app turned off)
                balloon(inner, "Test Joined", " ", NIIF_NOSOUND);
                crate::sound::play(crate::sound::Plop::Notify, 1.0);
            }
            _ => {}
        }
    }

    /// From the icon's menu: leave the room properly, take the icon away, end.
    fn quit(inner: &Inner) {
        if let Some(l) = inner.link.get() {
            let _ = l.tx.send(Cmd::Leave);
            let t = Instant::now();
            while t.elapsed() < Duration::from_millis(1500) {
                if l.state.lock().map(|s| s.phase == Phase::Idle).unwrap_or(true) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(30));
            }
        }
        remove(inner);
        log::info!("quit from the icon's menu");
        std::process::exit(0);
    }

    // ---- start with Windows: the Run entry points at this EXE where it is now; moving it means ticking the item again

    unsafe fn run_key(access: u32) -> Option<HKEY> {
        let mut k: HKEY = null_mut();
        (RegOpenKeyExW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), 0, access, &mut k) == 0).then_some(k)
    }

    fn autostart() -> bool {
        unsafe {
            let Some(k) = run_key(KEY_QUERY_VALUE) else { return false };
            let mut n: u32 = 0;
            let found = RegQueryValueExW(k, wide(RUN_VALUE).as_ptr(), null(), null_mut(), null_mut(), &mut n) == 0 && n > 0;
            RegCloseKey(k);
            found
        }
    }

    fn set_autostart(on: bool) {
        unsafe {
            let Some(k) = run_key(KEY_SET_VALUE) else { return };
            if on {
                if let Ok(exe) = std::env::current_exe() {
                    let v = wide(&format!("\"{}\" --tray", exe.display()));
                    RegSetValueExW(k, wide(RUN_VALUE).as_ptr(), 0, REG_SZ, v.as_ptr() as *const u8, (v.len() * 2) as u32);
                }
            } else {
                RegDeleteValueW(k, wide(RUN_VALUE).as_ptr());
            }
            RegCloseKey(k);
            log::info!("start with Windows: {}", if on { "on" } else { "off" });
        }
    }

    pub fn already_running(show_it: bool) -> bool {
        unsafe {
            // the handle is kept until the program ends: that is what marks this app as running
            let h = CreateMutexW(null(), 0, wide("Local\\entrosana.VoiceRoomNative").as_ptr());
            if h.is_null() || GetLastError() != ERROR_ALREADY_EXISTS {
                return false;
            }
            let other = FindWindowW(wide(CLASS).as_ptr(), null());
            if other.is_null() {
                return false; // nothing to ask: start normally
            }
            if show_it {
                let mut pid = 0u32;
                GetWindowThreadProcessId(other, &mut pid);
                AllowSetForegroundWindow(pid);
                PostMessageW(other, WM_SHOW, 0, 0);
            }
            true
        }
    }
}
