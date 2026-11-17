//go:build windows

// Voice Room for Windows: its own app window, with no browser, tabs or
// address bar, and the room inside. The window hosts Microsoft's WebView2
// engine (part of Windows 10 and 11); its WebRTC brings the echo cancellation
// and noise suppression the room relies on, which is why the audio is not
// done by hand here. Login ("Remember me"), your quality choice and the
// microphone permission live in the app's own profile under
// %LOCALAPPDATA%\VoiceRoom, separate from any browser.
//
// Tray (2.1, owner 2026-11-09: "how do we get notifications on exe"): Web Push
// cannot work in here, WebView2 has no push service. So closing the window
// keeps Voice Room in the notification area (after leaving the room, if you
// are in it: nobody stays in it unseen). From there it asks the server every
// 20 s who is in the room (join.php "peek", with the proof of your last join
// that the page keeps) and shows a Windows notification when someone joins,
// never while you are in the room yourself. Right-click the icon: Open,
// notifications on/off, Start with Windows, Quit.
//
// Version and updates (2.2, owner: "add version number and search for updates button"):
// the page's "Get the app" line shows this app's version and Check for updates;
// the tray menu has both too. download/windows.json says which version is current
// (publish.sh); an update is downloaded, checked against its SHA-256, swapped in
// for this EXE, and the app restarts. The logic is in logic.go.
//
// Without the WebView2 runtime it falls back to Edge's (or Chrome's) app mode.
// Build (from Linux): build.sh in this folder.
package main

import (
	_ "embed"
	"encoding/json"
	"errors"
	"fmt"
	"net"
	"net/http"
	neturl "net/url"
	"os"
	"os/exec"
	"path/filepath"
	"reflect"
	"strconv"
	"strings"
	"sync"
	"syscall"
	"time"
	"unsafe"

	"github.com/jchv/go-webview2"
	"github.com/jchv/go-webview2/pkg/edge"
)

const (
	site          = "https://voice.entrosana.com/"
	start         = site + "?source=exe"
	title         = "Voice Room"
	peekURL       = site + "join.php"
	updateURL     = site + "download/windows.json"
	tipEvery      = time.Minute      // who is in the room, for the icon's tooltip
	fallbackEvery = 30 * time.Second // new joins while the join stream is down
	eventsURL     = "https://voice.entrosana.com:50443/events"
	sayAgain      = time.Minute // the same person reconnecting within a minute is not news (the server waits as long)
	runKey        = `Software\Microsoft\Windows\CurrentVersion\Run`
	runValue      = "VoiceRoom"
)

var (
	user32   = syscall.NewLazyDLL("user32.dll")
	kernel32 = syscall.NewLazyDLL("kernel32.dll")
	shell32  = syscall.NewLazyDLL("shell32.dll")
	advapi32 = syscall.NewLazyDLL("advapi32.dll")
	winmm    = syscall.NewLazyDLL("winmm.dll")

	procPlaySoundW = winmm.NewProc("PlaySoundW")

	procSetForegroundWindow    = user32.NewProc("SetForegroundWindow")
	procShowWindow             = user32.NewProc("ShowWindow")
	procIsIconic               = user32.NewProc("IsIconic")
	procGetDpiForSystem        = user32.NewProc("GetDpiForSystem")
	procSystemParametersInfoW  = user32.NewProc("SystemParametersInfoW")
	procSetWindowLongPtrW      = user32.NewProc("SetWindowLongPtrW")
	procCallWindowProcW        = user32.NewProc("CallWindowProcW")
	procCreatePopupMenu        = user32.NewProc("CreatePopupMenu")
	procAppendMenuW            = user32.NewProc("AppendMenuW")
	procTrackPopupMenu         = user32.NewProc("TrackPopupMenu")
	procDestroyMenu            = user32.NewProc("DestroyMenu")
	procGetCursorPos           = user32.NewProc("GetCursorPos")
	procPostMessageW           = user32.NewProc("PostMessageW")
	procRegisterWindowMessageW = user32.NewProc("RegisterWindowMessageW")
	procLoadImageW             = user32.NewProc("LoadImageW")
	procGetSystemMetrics       = user32.NewProc("GetSystemMetrics")
	procCreateMutexW           = kernel32.NewProc("CreateMutexW")
	procGetModuleHandleW       = kernel32.NewProc("GetModuleHandleW")
	procEnumWindows            = user32.NewProc("EnumWindows")
	procGetClassNameW          = user32.NewProc("GetClassNameW")
	procGetWindowTextW         = user32.NewProc("GetWindowTextW")
	procGetWindowThreadProcID  = user32.NewProc("GetWindowThreadProcessId")
	procRegisterClassExW       = user32.NewProc("RegisterClassExW")
	procCreateWindowExW        = user32.NewProc("CreateWindowExW")
	procDefWindowProcW         = user32.NewProc("DefWindowProcW")
	procShellNotifyIconW       = shell32.NewProc("Shell_NotifyIconW")
	procRegSetValueExW         = advapi32.NewProc("RegSetValueExW")
	procRegDeleteValueW        = advapi32.NewProc("RegDeleteValueW")
)

// Win32 numbers used below.
const (
	wmNull              = 0x0000
	wmDestroy           = 0x0002
	wmClose             = 0x0010
	wmContextMenu       = 0x007B
	wmLButtonUp         = 0x0202
	wmRButtonUp         = 0x0205
	wmTray              = 0x8000 + 1 // WM_APP itself is go-webview2's dispatch message
	ninBalloonUserClick = 0x0400 + 5

	swHide    = 0
	swShow    = 5
	swRestore = 9

	nimAdd        = 0
	nimModify     = 1
	nimDelete     = 2
	nifMessage    = 0x01
	nifIcon       = 0x02
	nifTip        = 0x04
	nifInfo       = 0x10
	niifInfo      = 0x01
	niifUser      = 0x04
	niifLargeIcon = 0x20
	niifNoSound   = 0x10

	sndAsync     = 0x0001
	sndNoDefault = 0x0002
	sndMemory    = 0x0004

	mfString       = 0x000
	mfGrayed       = 0x001
	mfChecked      = 0x008
	mfSeparator    = 0x800
	tpmRightButton = 0x002
	tpmBottomAlign = 0x020
	tpmReturnCmd   = 0x100

	imageIcon  = 1
	smCxIcon   = 11
	smCyIcon   = 12
	smCxSmIcon = 49
	smCySmIcon = 50

	gwlpWndProc = ^uintptr(3) // GWLP_WNDPROC, -4
	wsPopup     = 0x80000000
	regSZ       = 1
)

// Runs once per page load, before the page's own scripts.
const initJS = `(() => {
  // No push service inside an app window: the tray (main.go) notifies instead,
  // and the page's "Tell me when someone joins" switch flips the tray's setting
  // (voiceRoomNotify) when it sees voiceRoomTray.
  try { delete window.PushManager; } catch (_) {}
  window.voiceRoomTray = true;
  // Other sites, mail links and downloads open outside this window.
  const out = (u) => { try { window.voiceRoomOpen(String(new URL(u, location.href))); } catch (_) {} };
  document.addEventListener('click', (e) => {
    const a = e.target && e.target.closest ? e.target.closest('a[href]') : null;
    if (!a) return;
    const u = new URL(a.href, location.href);
    if (u.origin !== location.origin || a.hasAttribute('download') || a.target === '_blank') {
      e.preventDefault();
      out(u.href);
    }
  }, true);
  window.open = (u) => { if (u) out(u); return null; };
  // For the tray: the proof of your last join (it asks the server who is in
  // the room with it), and whether you are in the room yourself right now.
  let lastG = null, lastIn = null;
  setInterval(() => {
    try {
      const g = localStorage.getItem('voice.grant') || '';
      const r = document.getElementById('room');
      const inRoom = !!(r && !r.hidden);
      if (g !== lastG || inRoom !== lastIn) { lastG = g; lastIn = inRoom; window.voiceRoomTrayState(g, inRoom); }
    } catch (_) {}
  }, 2000);
  // Closing the window leaves the room first (main.go).
  window.voiceRoomLeave = () => {
    const r = document.getElementById('room');
    const b = document.getElementById('leaveBtn');
    if (r && !r.hidden && b) b.click();
  };
  // This app's version and updates, where the page offers the apps
  // ("Get the app: Android · Windows" means nothing in here).
  const ver = '%VERSION%';
  let line = null, shown = { state: 'idle' };
  const link = (text, fn) => {
    const a = document.createElement('a');
    a.href = '#';
    a.textContent = text;
    a.addEventListener('click', (e) => { e.preventDefault(); fn(); });
    return a;
  };
  const check = () => { show({ state: 'checking' }); window.voiceRoomUpdate('check'); };
  const install = () => { show({ state: 'downloading', percent: 0 }); window.voiceRoomUpdate('install'); };
  const show = (st) => {
    shown = st;
    if (!line) return;
    const parts = ['Voice Room for Windows ' + ver + ' · '];
    switch (st.state) {
      case 'checking': parts.push('checking for updates…'); break;
      case 'latest': parts.push('up to date ', link('(check again)', check)); break;
      case 'available': parts.push('version ' + st.latest + ' is out: ', link('Update now', install)); break;
      case 'downloading': parts.push('downloading ' + (st.latest || 'the update') + '… ' + (st.percent || 0) + '%'); break;
      case 'restarting': parts.push('restarting with ' + st.latest + '…'); break;
      case 'failed': parts.push((st.text || "couldn't update.") + ' ', link('Try again', check)); break;
      default: parts.push(link('Check for updates', check));
    }
    line.replaceChildren(...parts);
  };
  window.voiceRoomUpdateState = show;
  document.addEventListener('DOMContentLoaded', () => { line = document.querySelector('.getapp'); show(shown); });
  // Installing the web app as an app makes no sense inside this one.
  window.addEventListener('beforeinstallprompt', (e) => { e.preventDefault(); e.stopImmediatePropagation(); }, true);
})();`

func main() {
	url := start
	hidden := false
	for _, a := range os.Args[1:] {
		switch {
		case a == "--tray": // Start with Windows: straight into the notification area
			hidden = true
		case strings.HasPrefix(a, site): // "Open with" a personal link (https://voice.entrosana.com/#k=...)
			url = a
		case strings.HasPrefix(a, "--after="): // started by an update: let the old version quit first
			if pid, err := strconv.Atoi(strings.TrimPrefix(a, "--after=")); err == nil && pid > 0 {
				waitForExit(uint32(pid))
			}
		}
	}

	// One app: a second start brings the first one's window up (not at login),
	// unless the running one is older: then it makes way for this one. (An old
	// copy kept running in the tray used to swallow a newly downloaded version.)
	name, _ := syscall.UTF16PtrFromString(`Local\entrosana.VoiceRoom`)
	if h, _, e := procCreateMutexW.Call(0, 0, uintptr(unsafe.Pointer(name))); h != 0 && e == syscall.Errno(183) { // ERROR_ALREADY_EXISTS
		old := existing()
		if old == 0 || !newer(version, versionInTitle(windowText(old))) {
			if !hidden {
				focus(old)
			}
			return
		}
		makeWay(old)
	}

	if exe, err := os.Executable(); err == nil { // what an update left behind
		_ = os.Remove(exe + ".old")
		_ = os.Remove(exe + ".new")
	}

	data := filepath.Join(os.Getenv("LOCALAPPDATA"), "VoiceRoom")
	if os.Getenv("LOCALAPPDATA") == "" {
		if d, err := os.UserConfigDir(); err == nil {
			data = filepath.Join(d, "VoiceRoom")
		}
	}

	// A phone-shaped window, scaled for the screen and never taller than it.
	dpi := uintptr(96)
	if procGetDpiForSystem.Find() == nil {
		if r, _, _ := procGetDpiForSystem.Call(); r != 0 {
			dpi = r
		}
	}
	px := func(v uintptr) uintptr { return v * dpi / 96 }
	width, height := px(470), px(880)
	var area struct{ Left, Top, Right, Bottom int32 }
	if r, _, _ := procSystemParametersInfoW.Call(0x0030, 0, uintptr(unsafe.Pointer(&area)), 0); r != 0 { // SPI_GETWORKAREA
		if h := uintptr(area.Bottom-area.Top) * 94 / 100; h > 0 && height > h {
			height = h
		}
	}

	w := webview2.NewWithOptions(webview2.WebViewOptions{
		AutoFocus: true,
		DataPath:  data,
		WindowOptions: webview2.WindowOptions{
			Title:  title + " " + version, // the version, visible in the room too
			Width:  uint(width),
			Height: uint(height),
			IconId: 1, // the app icon (winres/winres.json)
			Center: true,
		},
	})
	if w == nil { // no WebView2 runtime
		if !hidden {
			fallback(url)
		}
		return
	}
	defer w.Destroy()
	allowPermissions(w)
	w.SetSize(int(px(360)), int(px(560)), webview2.HintMin)
	_ = w.Bind("voiceRoomOpen", openOutside)
	t := newTray(w, data)
	defer t.remove() // however the app ends, the icon goes with it
	_ = w.Bind("voiceRoomTrayState", t.setState)
	_ = w.Bind("voiceRoomUpdate", t.updateCmd)
	_ = w.Bind("voiceRoomNotify", t.notifyCmd)
	if hidden {
		_, _, _ = procShowWindow.Call(t.hwnd, swHide)
	}
	w.Init(strings.Replace(initJS, "%VERSION%", version, 1))
	w.Navigate(url)
	w.Run()
}

// ------------------------------------------------------------------ tray

// NOTIFYICONDATAW (Vista and later). Go lays it out like C on amd64: 976 bytes.
type notifyIconData struct {
	CbSize           uint32
	HWnd             uintptr
	UID              uint32
	UFlags           uint32
	UCallbackMessage uint32
	HIcon            uintptr
	SzTip            [128]uint16
	DwState          uint32
	DwStateMask      uint32
	SzInfo           [256]uint16
	UVersion         uint32 // union with uTimeout
	SzInfoTitle      [64]uint16
	DwInfoFlags      uint32
	GuidItem         [16]byte
	HBalloonIcon     uintptr
}

type trayConfig struct {
	Notify bool `json:"notify"` // "Notify me when someone joins"
	Hinted bool `json:"hinted"` // the first close explained where the app went
}

type tray struct {
	w        webview2.WebView
	hwnd     uintptr // the app window (go-webview2's)
	thwnd    uintptr // the icon's own window: gets its clicks (2.3.2)
	logf     *os.File
	small    uintptr // icon in the notification area
	large    uintptr // icon inside notifications
	oldProc  uintptr
	reborn   uintptr // "TaskbarCreated": Explorer restarted, the icon must be added again
	quitting bool
	added    bool // the icon is there; only then does closing the window keep the app running

	mu       sync.Mutex
	cfg      trayConfig
	cfgFile  string
	grant    string // proof of your last join, from the page (localStorage voice.grant)
	badGrant string // the server refused it: wait for the next join
	inRoom   bool
	tip      string
	avail    *release // the newer version the last check found
	updating bool
	live     bool                 // the join stream is open: no checking needed
	lastJoin int                  // newest join number seen (-1: none yet, no old joins replayed)
	said     map[string]time.Time // who was announced when (same person at most once a minute)
}

func newTray(w webview2.WebView, data string) *tray {
	t := &tray{w: w, hwnd: uintptr(w.Window()), cfgFile: filepath.Join(data, "tray.json"), tip: title,
		lastJoin: -1, said: map[string]time.Time{}}
	t.cfg.Notify = true
	if b, err := os.ReadFile(t.cfgFile); err == nil {
		_ = json.Unmarshal(b, &t.cfg)
	}
	inst, _, _ := procGetModuleHandleW.Call(0)
	sm := func(i uintptr) uintptr { v, _, _ := procGetSystemMetrics.Call(i); return v }
	t.small, _, _ = procLoadImageW.Call(inst, 1, imageIcon, sm(smCxSmIcon), sm(smCySmIcon), 0)
	t.large, _, _ = procLoadImageW.Call(inst, 1, imageIcon, sm(smCxIcon), sm(smCyIcon), 0)
	tb, _ := syscall.UTF16PtrFromString("TaskbarCreated")
	t.reborn, _, _ = procRegisterWindowMessageW.Call(uintptr(unsafe.Pointer(tb)))
	if f, err := os.Create(filepath.Join(data, "tray.log")); err == nil { // a fresh small log each start
		t.logf = f
	}
	t.log("Voice Room %s, window 0x%x", version, t.hwnd)
	var err error
	t.oldProc, _, err = procSetWindowLongPtrW.Call(t.hwnd, gwlpWndProc, syscall.NewCallback(t.proc))
	t.log("window procedure hooked: %v (%v)", t.oldProc != 0, err)
	t.makeWindow(inst)
	t.add()
	go t.stream()
	go t.poll()
	return t
}

// The icon's own small window, never shown: it receives the icon's clicks and
// Explorer's "TaskbarCreated" itself, independent of go-webview2's window.
// Without it (it could not be made) the app window takes them instead.
type wndClassEx struct {
	CbSize        uint32
	Style         uint32
	LpfnWndProc   uintptr
	CbClsExtra    int32
	CbWndExtra    int32
	HInstance     uintptr
	HIcon         uintptr
	HCursor       uintptr
	HbrBackground uintptr
	LpszMenuName  *uint16
	LpszClassName *uint16
	HIconSm       uintptr
}

func (t *tray) makeWindow(inst uintptr) {
	cls, _ := syscall.UTF16PtrFromString("VoiceRoomTray")
	wc := wndClassEx{LpfnWndProc: syscall.NewCallback(t.iconProc), HInstance: inst, LpszClassName: cls}
	wc.CbSize = uint32(unsafe.Sizeof(wc))
	_, _, _ = procRegisterClassExW.Call(uintptr(unsafe.Pointer(&wc)))
	var err error
	t.thwnd, _, err = procCreateWindowExW.Call(0, uintptr(unsafe.Pointer(cls)), uintptr(unsafe.Pointer(cls)), wsPopup,
		0, 0, 0, 0, 0, 0, inst, 0)
	t.log("icon window 0x%x (%v)", t.thwnd, err)
}

func (t *tray) iconProc(hwnd, msg, wp, lp uintptr) uintptr {
	if msg == wmTray {
		t.click(lp)
		return 0
	}
	if t.reborn != 0 && msg == t.reborn {
		t.add()
		return 0
	}
	r, _, _ := procDefWindowProcW.Call(hwnd, msg, wp, lp)
	return r
}

// owner: the window the icon reports to.
func (t *tray) owner() uintptr {
	if t.thwnd != 0 {
		return t.thwnd
	}
	return t.hwnd
}

// Any click on the icon opens its menu ("Open Voice Room" first), so a click
// always shows something (owner: "icon click does not do anything");
// clicking a notification opens the window.
func (t *tray) click(lp uintptr) {
	switch lp & 0xffff {
	case ninBalloonUserClick:
		t.show()
	case wmLButtonUp, wmRButtonUp, wmContextMenu:
		t.log("click 0x%x", lp&0xffff)
		t.menu()
	}
}

func (t *tray) log(format string, a ...interface{}) {
	if t.logf != nil {
		fmt.Fprintf(t.logf, time.Now().Format("15:04:05 ")+format+"\n", a...)
	}
}

// proc sits in front of go-webview2's window procedure.
func (t *tray) proc(hwnd, msg, wp, lp uintptr) uintptr {
	switch msg {
	case wmClose:
		if !t.quitting && t.added { // the window closes, the app stays (in the tray)
			t.w.Eval("window.voiceRoomLeave && window.voiceRoomLeave()")
			_, _, _ = procShowWindow.Call(hwnd, swHide)
			t.firstHide()
			return 0
		}
	case wmTray: // only when the icon's own window could not be made
		t.click(lp)
		return 0
	case wmDestroy:
		t.remove()
	default:
		if t.thwnd == 0 && t.reborn != 0 && msg == t.reborn {
			t.add()
		}
	}
	r, _, _ := procCallWindowProcW.Call(t.oldProc, hwnd, msg, wp, lp)
	return r
}

func (t *tray) show() {
	if r, _, _ := procIsIconic.Call(t.hwnd); r != 0 {
		_, _, _ = procShowWindow.Call(t.hwnd, swRestore)
	} else {
		_, _, _ = procShowWindow.Call(t.hwnd, swShow)
	}
	_, _, _ = procSetForegroundWindow.Call(t.hwnd)
}

func (t *tray) quit() {
	t.quitting = true
	_, _, _ = procPostMessageW.Call(t.hwnd, wmClose, 0, 0)
}

func (t *tray) menu() {
	m, _, _ := procCreatePopupMenu.Call()
	if m == 0 {
		return
	}
	defer procDestroyMenu.Call(m)
	item := func(id uintptr, text string, flags uintptr) {
		p, _ := syscall.UTF16PtrFromString(text)
		_, _, _ = procAppendMenuW.Call(m, mfString|flags, id, uintptr(unsafe.Pointer(p)))
	}
	t.mu.Lock()
	notify, ready := t.cfg.Notify, t.grant != "" && t.grant != t.badGrant
	t.mu.Unlock()
	item(5, "Voice Room "+version, mfGrayed)
	_, _, _ = procAppendMenuW.Call(m, mfSeparator, 0, 0)
	item(1, "Open Voice Room", 0)
	label, flags := "Notify me when someone joins", uintptr(0)
	if notify {
		flags = mfChecked
	}
	if !ready {
		label += " (join the room once first)"
	}
	item(2, label, flags)
	flags = 0
	if autostart() {
		flags = mfChecked
	}
	item(3, "Start with Windows", flags)
	item(6, "Check for updates", 0)
	item(7, "Show a test notification", 0)
	_, _, _ = procAppendMenuW.Call(m, mfSeparator, 0, 0)
	item(4, "Quit Voice Room", 0)

	var pt struct{ X, Y int32 }
	_, _, _ = procGetCursorPos.Call(uintptr(unsafe.Pointer(&pt)))
	_, _, _ = procSetForegroundWindow.Call(t.owner()) // else the menu stays open when clicking elsewhere
	cmd, _, _ := procTrackPopupMenu.Call(m, tpmReturnCmd|tpmRightButton|tpmBottomAlign, uintptr(pt.X), uintptr(pt.Y), 0, t.owner(), 0)
	_, _, _ = procPostMessageW.Call(t.owner(), wmNull, 0, 0)
	t.log("menu choice %d", cmd)
	switch cmd {
	case 1:
		t.show()
	case 2:
		t.mu.Lock()
		t.cfg.Notify = !t.cfg.Notify
		t.mu.Unlock()
		t.save()
	case 3:
		setAutostart(!autostart())
	case 4:
		t.quit()
	case 6:
		go t.checkUpdate(true)
	case 7: // does Windows show this app's notifications at all? (Do Not Disturb, app turned off)
		t.notify("Test Joined", false)
	}
}

func setW(dst []uint16, s string) {
	u, err := syscall.UTF16FromString(s)
	if err != nil {
		return
	}
	if len(u) > len(dst) {
		u = append(u[:len(dst)-1], 0)
	}
	copy(dst, u)
}

func (t *tray) data() notifyIconData {
	var d notifyIconData
	d.CbSize = uint32(unsafe.Sizeof(d))
	d.HWnd = t.owner()
	d.UID = 1
	return d
}

func (t *tray) add() {
	d := t.data()
	d.UFlags = nifMessage | nifIcon | nifTip
	d.UCallbackMessage = wmTray
	d.HIcon = t.small
	t.mu.Lock()
	setW(d.SzTip[:], t.tip)
	t.mu.Unlock()
	r, _, err := procShellNotifyIconW.Call(nimAdd, uintptr(unsafe.Pointer(&d)))
	t.added = r != 0
	t.log("icon added: %v (%v)", t.added, err)
}

func (t *tray) remove() {
	if !t.added {
		return
	}
	d := t.data()
	_, _, _ = procShellNotifyIconW.Call(nimDelete, uintptr(unsafe.Pointer(&d)))
	t.added = false
}

// UI thread only (the window procedure, or w.Dispatch).
func (t *tray) setTip(s string) {
	t.mu.Lock()
	t.tip = s
	t.mu.Unlock()
	d := t.data()
	d.UFlags = nifTip
	setW(d.SzTip[:], s)
	_, _, _ = procShellNotifyIconW.Call(nimModify, uintptr(unsafe.Pointer(&d)))
}

// A Windows notification from the tray icon. UI thread only.
// An empty title leaves just the text, with Windows' own small "Voice Room"
// above it (an empty text would take the notification away instead).
func (t *tray) balloon(head, text string) { t.balloonFlags(head, text, 0) }

func (t *tray) balloonFlags(head, text string, extra uint32) {
	d := t.data()
	d.UFlags = nifInfo
	setW(d.SzInfoTitle[:], head)
	setW(d.SzInfo[:], text)
	// no NIIF_RESPECT_QUIET_TIME: newer Windows can count Do Not Disturb as quiet time
	d.DwInfoFlags = niifUser | niifLargeIcon | extra
	d.HBalloonIcon = t.large
	if t.large == 0 {
		d.DwInfoFlags = niifInfo | extra // Windows' own info icon when the app icon could not be loaded
	}
	r, _, err := procShellNotifyIconW.Call(nimModify, uintptr(unsafe.Pointer(&d)))
	t.log("notification %q / %q: Windows took it: %v (%v)", head, text, r != 0, err)
}

func (t *tray) firstHide() {
	t.mu.Lock()
	first := !t.cfg.Hinted
	t.cfg.Hinted = true
	t.mu.Unlock()
	if first {
		t.save()
		t.balloon(title, "Voice Room keeps running here and tells you when someone joins. Click this icon for its menu.")
	}
}

func (t *tray) save() {
	t.mu.Lock()
	b, _ := json.Marshal(t.cfg)
	t.mu.Unlock()
	_ = os.MkdirAll(filepath.Dir(t.cfgFile), 0o700)
	_ = os.WriteFile(t.cfgFile, b, 0o600)
}

// The page's "Tell me when someone joins" switch: "state", "on" or "off". The
// same setting as the tray menu item (2.3, owner: "make a switch like before").
func (t *tray) notifyCmd(cmd string) bool {
	t.mu.Lock()
	switch cmd {
	case "on":
		t.cfg.Notify = true
	case "off":
		t.cfg.Notify = false
	}
	on := t.cfg.Notify
	t.mu.Unlock()
	if cmd == "on" || cmd == "off" {
		t.save()
	}
	return on
}

// Called by the page (initJS) whenever your join proof or your being in the room changes.
func (t *tray) setState(grant string, inRoom bool) {
	t.mu.Lock()
	t.grant = strings.TrimSpace(grant)
	t.inRoom = inRoom
	t.mu.Unlock()
}

// ------------------------------------------------------------- polling

// stream holds the join stream open (wss-front.mjs /events): the server pushes
// each join the moment it is announced, so nothing is checked on a timer
// (owner: «a trigger that just executes when someone joins»). While it is down
// (a network that blocks port 50443, the server restarting) poll() looks at
// the join list every 30 s instead.
func (t *tray) stream() {
	c := &http.Client{Transport: &http.Transport{
		Proxy:                 http.ProxyFromEnvironment,
		DialContext:           (&net.Dialer{Timeout: 10 * time.Second, KeepAlive: 30 * time.Second}).DialContext,
		TLSHandshakeTimeout:   10 * time.Second,
		ResponseHeaderTimeout: 20 * time.Second,
	}}
	wait := 5 * time.Second
	for {
		t.mu.Lock()
		g, on, bad, last := t.grant, t.cfg.Notify, t.badGrant, t.lastJoin
		t.mu.Unlock()
		if g == "" || g == bad || !on {
			time.Sleep(5 * time.Second)
			continue
		}
		u := eventsURL + "?g=" + neturl.QueryEscape(g)
		if last >= 0 {
			u += "&after=" + strconv.Itoa(last)
		}
		err := listenJoins(c, u, 70*time.Second, func() {
			t.setLive(true)
			wait = 5 * time.Second
			t.log("join stream open")
		}, func(j feedJoin) { t.announce([]feedJoin{j}, j.N) })
		t.setLive(false)
		t.log("join stream closed: %v", err)
		if errors.Is(err, errGrant) {
			t.mu.Lock()
			t.badGrant = g
			t.mu.Unlock()
		}
		time.Sleep(wait)
		if wait < time.Minute {
			wait *= 2
		}
	}
}

func (t *tray) setLive(on bool) {
	t.mu.Lock()
	t.live = on
	t.mu.Unlock()
}

// announce shows "<name> Joined" at once for joins from the stream or the
// fallback look, unless you are in the room yourself, it is your own login on
// another device, or that name was announced less than a minute ago. upTo is
// the newest join number seen; the next stream or look continues after it.
func (t *tray) announce(joins []feedJoin, upTo int) {
	t.mu.Lock()
	if upTo > t.lastJoin {
		t.lastJoin = upTo
	}
	in, on, me := t.inRoom, t.cfg.Notify, grantPerson(t.grant)
	var names []string
	for _, j := range joins {
		why := ""
		switch {   // also while you are in the room (owner 2026-11-17), then without a sound: the page plops
		case !on:
			why = "notifications are off"
		case me != "" && j.Person == me:
			why = "your own login"
		case time.Since(t.said[j.Name]) < sayAgain:
			why = "announced less than a minute ago"
		}
		t.log("join %q (n=%d, person %q): %s", j.Name, j.N, j.Person, map[bool]string{true: "show", false: "skip, " + why}[why == ""])
		if why != "" {
			continue
		}
		t.said[j.Name] = time.Now()
		names = append(names, j.Name)
	}
	t.mu.Unlock()
	if text := joinedText(names); text != "" {
		t.w.Dispatch(func() { t.notify(text, in) })
	}
}

// notify: a join notification, just "<name> Joined" (owner: «nothing else»). It
// goes in the title line with a blank body: a notification without a title is
// an edge case Windows may skip, and an empty body would take it away.
// Its sound is Voice Room's plop, not Windows' own (owner 2026-11-17: «create plopp sound for
// some one joining», «implement with browser and exe also»); in the room it stays silent,
// because the room page in the window plays the plop itself.
func (t *tray) notify(text string, inRoom bool) {
	t.balloonFlags(text, " ", niifNoSound)
	if !inRoom {
		plopp()
	}
}

// The owner's plop (sounds/make.py: 44.1 kHz 16-bit stereo, the silence before the pop cut),
// played from memory without blocking; nothing at all if winmm can't be loaded.
//
//go:embed plopp-join.wav
var ploppWav []byte

func plopp() {
	if len(ploppWav) == 0 || procPlaySoundW.Find() != nil {
		return
	}
	_, _, _ = procPlaySoundW.Call(uintptr(unsafe.Pointer(&ploppWav[0])), 0, sndMemory|sndAsync|sndNoDefault)
}

// poll: the icon's tooltip (who is in the room) once a minute, and the join
// list every 30 s only while the join stream is down.
func (t *tray) poll() {
	c := &http.Client{Timeout: 10 * time.Second}
	var tipAt, feedAt time.Time
	for {
		time.Sleep(time.Second)
		t.mu.Lock()
		g, on, bad, live, last := t.grant, t.cfg.Notify, t.badGrant, t.live, t.lastJoin
		t.mu.Unlock()
		if g == "" || g == bad {
			continue
		}
		if time.Since(tipAt) >= tipEvery {
			tipAt = time.Now()
			if people, err := peek(c, peekURL, g); err == nil {
				names := make([]string, 0, len(people))
				for _, p := range people {
					names = append(names, p.Name)
				}
				tip := title + ": nobody in the room"
				if len(names) > 0 {
					tip = title + ": " + strings.Join(names, ", ")
				}
				t.w.Dispatch(func() { t.setTip(tip) })
			} else if errors.Is(err, errGrant) {
				t.mu.Lock()
				t.badGrant = g
				t.mu.Unlock()
				continue
			}
		}
		if !on || live || time.Since(feedAt) < fallbackEvery {
			continue
		}
		feedAt = time.Now()
		n, joins, err := joinFeed(c, peekURL, g, last)
		switch {
		case errors.Is(err, errGrant):
			t.mu.Lock()
			t.badGrant = g
			t.mu.Unlock()
		case err == nil && last < 0:
			t.announce(nil, n) // first look: where the list is now, nothing old announced
		case err == nil:
			t.announce(joins, n)
		}
	}
}

// -------------------------------------------------------------- updates

var (
	checkClient = &http.Client{Timeout: 20 * time.Second}
	fetchClient = &http.Client{Timeout: 10 * time.Minute}
)

// Called by the page: "check" or "install". Returns at once (it runs on the
// window's thread); the work reports back through voiceRoomUpdateState.
func (t *tray) updateCmd(cmd string) {
	switch cmd {
	case "check":
		go t.checkUpdate(false)
	case "install":
		go t.installUpdate()
	}
}

func (t *tray) report(st map[string]interface{}) {
	b, _ := json.Marshal(st)
	t.w.Dispatch(func() { t.w.Eval("window.voiceRoomUpdateState && window.voiceRoomUpdateState(" + string(b) + ")") })
}

// fromTray: the answer also comes as a notification (the window may be hidden).
func (t *tray) checkUpdate(fromTray bool) {
	note := func(s string) {
		if fromTray {
			t.w.Dispatch(func() { t.balloon(title, s) })
		}
	}
	t.report(map[string]interface{}{"state": "checking"})
	r, err := latestRelease(checkClient, updateURL)
	if err != nil {
		t.report(map[string]interface{}{"state": "failed", "text": "couldn't check for updates."})
		note("Couldn't check for updates. Try again later.")
		return
	}
	if !newer(r.Version, version) {
		t.report(map[string]interface{}{"state": "latest"})
		note("You have the latest version, " + version + ".")
		return
	}
	t.mu.Lock()
	t.avail = &r
	t.mu.Unlock()
	t.report(map[string]interface{}{"state": "available", "latest": r.Version})
	note("Version " + r.Version + " is available. Open Voice Room and click Update now.")
}

func (t *tray) installUpdate() {
	t.mu.Lock()
	r, busy := t.avail, t.updating
	if r != nil && !busy {
		t.updating = true
	}
	t.mu.Unlock()
	if r == nil || busy {
		return
	}
	defer func() {
		t.mu.Lock()
		t.updating = false
		t.mu.Unlock()
	}()
	fail := func(text string) { t.report(map[string]interface{}{"state": "failed", "text": text}) }
	exe, err := os.Executable()
	if err == nil {
		exe, err = filepath.EvalSymlinks(exe)
	}
	if err != nil {
		fail("couldn't find this app's file.")
		return
	}
	fresh := exe + ".new"
	err = fetchVerified(fetchClient, site+"download/"+r.Exe, fresh, *r, func(p int) {
		t.report(map[string]interface{}{"state": "downloading", "latest": r.Version, "percent": p})
	})
	if err != nil {
		fail("the download failed (" + err.Error() + ").")
		return
	}
	if err := swapIn(exe, fresh); err != nil {
		_ = os.Remove(fresh)
		fail("couldn't replace this app's file (" + err.Error() + "). Download it from the website instead.")
		return
	}
	t.report(map[string]interface{}{"state": "restarting", "latest": r.Version})
	if err := exec.Command(exe, "--after="+strconv.Itoa(os.Getpid())).Start(); err != nil {
		fail("updated. Quit Voice Room and start it again to finish.")
		return
	}
	t.w.Dispatch(t.quit)
}

// An update starts the new version before the old one has quit; it waits here.
func waitForExit(pid uint32) {
	h, err := syscall.OpenProcess(0x00100000, false, pid) // SYNCHRONIZE
	if err != nil {
		return // already gone
	}
	defer syscall.CloseHandle(h)
	_, _ = syscall.WaitForSingleObject(h, 15000)
}

// ------------------------------------------------------ start with Windows

func autostart() bool {
	key, _ := syscall.UTF16PtrFromString(runKey)
	var k syscall.Handle
	if syscall.RegOpenKeyEx(syscall.HKEY_CURRENT_USER, key, 0, syscall.KEY_QUERY_VALUE, &k) != nil {
		return false
	}
	defer syscall.RegCloseKey(k)
	name, _ := syscall.UTF16PtrFromString(runValue)
	var typ, n uint32
	return syscall.RegQueryValueEx(k, name, nil, &typ, nil, &n) == nil && n > 0
}

// The Run entry points at this EXE where it is now; moving it means ticking the item again.
func setAutostart(on bool) {
	key, _ := syscall.UTF16PtrFromString(runKey)
	var k syscall.Handle
	if syscall.RegOpenKeyEx(syscall.HKEY_CURRENT_USER, key, 0, syscall.KEY_SET_VALUE, &k) != nil {
		return
	}
	defer syscall.RegCloseKey(k)
	name, _ := syscall.UTF16PtrFromString(runValue)
	if !on {
		_, _, _ = procRegDeleteValueW.Call(uintptr(k), uintptr(unsafe.Pointer(name)))
		return
	}
	exe, err := os.Executable()
	if err != nil {
		return
	}
	v, err := syscall.UTF16FromString(`"` + exe + `" --tray`)
	if err != nil {
		return
	}
	_, _, _ = procRegSetValueExW.Call(uintptr(k), uintptr(unsafe.Pointer(name)), 0, regSZ,
		uintptr(unsafe.Pointer(&v[0])), uintptr(len(v)*2))
}

// --------------------------------------------------------------- window

// The room asks for one thing, the microphone; without this the engine would
// prompt each time. go-webview2 keeps its browser unexported, and its
// per-kind setting does not take effect (it never reads the kind back), so
// the window-wide grant is set through reflection. Only voice.entrosana.com
// is ever shown here (see initJS), and its Permissions-Policy header already
// refuses camera, location and screen capture. If any of this fails, the
// engine simply asks.
func allowPermissions(w webview2.WebView) {
	defer func() { _ = recover() }()
	v := reflect.ValueOf(w)
	if v.Kind() != reflect.Ptr {
		return
	}
	f := v.Elem().FieldByName("browser")
	if !f.IsValid() {
		return
	}
	b := reflect.NewAt(f.Type(), unsafe.Pointer(f.UnsafeAddr())).Elem().Interface()
	if c, ok := b.(*edge.Chromium); ok {
		c.SetGlobalPermission(edge.CoreWebView2PermissionStateAllow)
	}
}

// Web links and mail links (the "Contact info@entrosana.com" note) go to Windows' own handlers.
func openOutside(u string) {
	if !strings.HasPrefix(u, "https://") && !strings.HasPrefix(u, "http://") && !strings.HasPrefix(u, "mailto:") {
		return
	}
	_ = exec.Command("rundll32", "url.dll,FileProtocolHandler", u).Start()
}

// existing: the window of a Voice Room that is already running, any version
// (go-webview2's class "webview", a title starting with "Voice Room"); 0 if none.
func existing() uintptr {
	var found uintptr
	cb := syscall.NewCallback(func(hwnd, _ uintptr) uintptr {
		var cls [32]uint16
		_, _, _ = procGetClassNameW.Call(hwnd, uintptr(unsafe.Pointer(&cls[0])), uintptr(len(cls)))
		if syscall.UTF16ToString(cls[:]) != "webview" {
			return 1
		}
		if t := windowText(hwnd); t == title || strings.HasPrefix(t, title+" ") {
			found = hwnd
			return 0
		}
		return 1
	})
	_, _, _ = procEnumWindows.Call(cb, 0)
	return found
}

func windowText(hwnd uintptr) string {
	var b [128]uint16
	_, _, _ = procGetWindowTextW.Call(hwnd, uintptr(unsafe.Pointer(&b[0])), uintptr(len(b)))
	return syscall.UTF16ToString(b[:])
}

// makeWay ends an older running Voice Room: WM_DESTROY ends go-webview2's
// message loop (from 2.1 on it also takes the tray icon away), then this waits
// until that process is gone.
func makeWay(hwnd uintptr) {
	var pid uint32
	_, _, _ = procGetWindowThreadProcID.Call(hwnd, uintptr(unsafe.Pointer(&pid)))
	_, _, _ = procPostMessageW.Call(hwnd, wmDestroy, 0, 0)
	if pid != 0 {
		waitForExit(pid)
	}
}

func focus(hwnd uintptr) {
	if hwnd == 0 {
		return
	}
	if r, _, _ := procIsIconic.Call(hwnd); r != 0 {
		_, _, _ = procShowWindow.Call(hwnd, swRestore)
	} else {
		_, _, _ = procShowWindow.Call(hwnd, swShow) // it may be in the tray, hidden
	}
	_, _, _ = procSetForegroundWindow.Call(hwnd)
}

// Edge's app mode (on every Windows 10/11 PC), else Chrome's, else the default browser.
func fallback(url string) {
	for _, env := range []string{"ProgramFiles(x86)", "ProgramFiles", "LocalAppData"} {
		base := os.Getenv(env)
		if base == "" {
			continue
		}
		for _, b := range []string{
			filepath.Join(base, "Microsoft", "Edge", "Application", "msedge.exe"),
			filepath.Join(base, "Google", "Chrome", "Application", "chrome.exe"),
		} {
			if _, err := os.Stat(b); err == nil && exec.Command(b, "--app="+url, "--window-size=480,880").Start() == nil {
				return
			}
		}
	}
	_ = exec.Command("rundll32", "url.dll,FileProtocolHandler", url).Start()
}
