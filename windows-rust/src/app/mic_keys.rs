//! The microphone's keys (owner, 2026-11-24: «keyboard shortcuts push to talk»).
//!
//! In the window, as on the page (site/app.js, "keys"): M mutes and unmutes; while you are muted, the
//! space bar talks for as long as it is held. That part is ui.rs (`App::keys`).
//!
//! In every window (Windows only, off until chosen in the icon's menu): one key that mutes and unmutes
//! and one that talks while held, for when a game or a document has the keyboard. Windows hands such a
//! key to this app alone while it is registered, so they are registered only while you are in a room,
//! and the choice is from a short list of keys that hardly anything else uses. That part is tray.rs.
//!
//! Who is holding the microphone open is kept in one place, by the room's thread (`Holds`): the window's
//! space bar and the system-wide key can overlap, and the button or M ends both.

/// Who can hold the microphone open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// The space bar, with the app's window in front.
    Window,
    /// The system-wide key.
    #[cfg_attr(not(windows), allow(dead_code))]
    System,
}

/// The microphone held open by keys. Asked with the microphone's state, it answers what the microphone
/// must do now: `Some(true)` mute it, `Some(false)` open it, `None` leave it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Holds {
    window: bool,
    system: bool,
}

impl Holds {
    fn any(&self) -> bool {
        self.window || self.system
    }

    fn slot(&mut self, by: Hold) -> &mut bool {
        match by {
            Hold::Window => &mut self.window,
            Hold::System => &mut self.system,
        }
    }

    /// A talk key went down. It opens a muted microphone; an open one (unmuted by the button or M) it
    /// leaves alone, and its release then does nothing either: as the page.
    pub fn down(&mut self, by: Hold, muted: bool) -> Option<bool> {
        if self.any() {
            *self.slot(by) = true; // a second key on a held microphone: it stays open until both are up
            return None;
        }
        if !muted {
            return None;
        }
        *self.slot(by) = true;
        Some(false)
    }

    /// A talk key went up (or its window lost the keyboard): mute again once nothing holds any more.
    pub fn up(&mut self, by: Hold) -> Option<bool> {
        if !std::mem::take(self.slot(by)) {
            return None;
        }
        (!self.any()).then_some(true)
    }

    /// The button, M, or the room's owner muted or unmuted: the microphone is theirs now, a key still
    /// held does nothing when it comes up.
    pub fn clear(&mut self) {
        *self = Holds::default();
    }
}

/// A key Windows can hand to this app in every window: how it is stored, how the menu names it, and
/// what Windows calls it (modifier bits and virtual-key code).
#[derive(Debug, PartialEq, Eq)]
pub struct SysKey {
    pub id: &'static str,
    pub label: &'static str,
    #[cfg_attr(not(windows), allow(dead_code))]
    pub mods: u32,
    #[cfg_attr(not(windows), allow(dead_code))]
    pub vk: u32,
}

const CTRL: u32 = 0x2;
const SHIFT: u32 = 0x4;

/// Keys to mute and unmute with. Ctrl+Shift+M is what Teams uses for it.
pub const FLIP: [SysKey; 2] = [
    SysKey { id: "ctrl+shift+m", label: "Ctrl+Shift+M", mods: CTRL | SHIFT, vk: 0x4D },
    SysKey { id: "f7", label: "F7", mods: 0, vk: 0x76 },
];

/// Keys to hold while talking. Single keys only: of a combination, one key comes up first, and the
/// other, still held, would start typing into whatever window is in front.
pub const TALK: [SysKey; 3] = [
    SysKey { id: "f8", label: "F8", mods: 0, vk: 0x77 },
    SysKey { id: "f9", label: "F9", mods: 0, vk: 0x78 },
    SysKey { id: "pause", label: "Pause", mods: 0, vk: 0x13 },
];

/// The system-wide keys chosen in the icon's menu (none from the start).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SysKeys {
    pub flip: Option<&'static SysKey>,
    pub talk: Option<&'static SysKey>,
}

impl SysKeys {
    /// From the two names as stored (anything unknown: no key).
    pub fn from_ids(flip: &str, talk: &str) -> SysKeys {
        SysKeys { flip: FLIP.iter().find(|k| k.id == flip), talk: TALK.iter().find(|k| k.id == talk) }
    }

    pub fn flip_id(&self) -> &'static str {
        self.flip.map(|k| k.id).unwrap_or("")
    }

    pub fn talk_id(&self) -> &'static str {
        self.talk.map(|k| k.id).unwrap_or("")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_space_bar_talks_only_while_held_and_only_from_muted() {
        let mut h = Holds::default();
        // muted: down opens, up mutes again
        assert_eq!(h.down(Hold::Window, true), Some(false));
        assert_eq!(h.up(Hold::Window), Some(true));
        // the microphone is open (the button, M): the key does nothing, down or up
        assert_eq!(h.down(Hold::Window, false), None);
        assert_eq!(h.up(Hold::Window), None);
        // an up without a down (the window lost the keyboard while nothing was held): nothing
        assert_eq!(h.up(Hold::System), None);
    }

    #[test]
    fn two_keys_hold_until_both_are_up() {
        let mut h = Holds::default();
        assert_eq!(h.down(Hold::System, true), Some(false));
        assert_eq!(h.down(Hold::Window, false), None); // the microphone is open by now: joins the hold
        assert_eq!(h.up(Hold::System), None);
        assert_eq!(h.up(Hold::Window), Some(true));
    }

    #[test]
    fn the_button_or_m_ends_a_hold() {
        let mut h = Holds::default();
        assert_eq!(h.down(Hold::Window, true), Some(false));
        h.clear(); // M while the space bar is down: the microphone is muted by M ...
        assert_eq!(h.up(Hold::Window), None); // ... and the space bar's release changes nothing
    }

    #[test]
    fn the_stored_names_find_their_keys_and_nothing_else() {
        let k = SysKeys::from_ids("ctrl+shift+m", "f8");
        assert_eq!((k.flip_id(), k.talk_id()), ("ctrl+shift+m", "f8"));
        assert_eq!(k.flip.map(|k| (k.mods, k.vk)), Some((0x6, 0x4D)));
        assert_eq!(SysKeys::from_ids("f8", "ctrl+shift+m"), SysKeys::default()); // each list has its own keys
        assert_eq!(SysKeys::from_ids("", "nonsense"), SysKeys::default());
        // no key in both lists: two choices can never ask Windows for the same key
        assert!(FLIP.iter().all(|a| TALK.iter().all(|b| (a.mods, a.vk) != (b.mods, b.vk))));
    }
}
