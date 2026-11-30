//! The app's Windows-only code, type-checked against the real Windows bindings where the Windows program
//! itself cannot be built (a Linux machine without Microsoft's SDK: the sound engine's C++ needs it).
//! The app's own files are taken as they are: the notification icon with the microphone's keys for every
//! window (tray.rs, with mic_keys.rs) and the plop's Windows part (sound.rs). Around them stand stand-ins
//! with just the names those files use. This says the code is well-formed Rust for Windows and calls
//! Windows with the right kinds of values. It says nothing about what it does when it runs.
#![allow(dead_code, unused_imports)]

#[path = "../../../src/app/mic_keys.rs"]
mod mic_keys;
#[path = "../../../src/app/sound.rs"]
mod sound;
#[path = "../../../src/app/tray.rs"]
mod tray;

/// session.rs, as far as tray.rs looks into it.
mod session {
    use std::sync::{Arc, Mutex};

    use crate::mic_keys;

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub enum Phase {
        #[default]
        Idle,
        Connected,
        Reconnecting,
    }

    /// update.rs's offer, as far as the icon's menu reads it (e14's updater, 0.6.6).
    #[derive(Clone, Debug, Default)]
    pub struct Offer {
        pub version: String,
    }

    #[derive(Default)]
    pub struct State {
        pub phase: Phase,
        pub update: Option<Offer>,
        pub sys_keys: mic_keys::SysKeys,
    }

    pub type Shared = Arc<Mutex<State>>;

    pub enum Cmd {
        Leave,
        MuteFlip,
        Talk(mic_keys::Hold, bool),
        SysKeys(mic_keys::SysKeys),
        Notify(bool),
        Update,
        UpdateCheck,
    }
}

/// watch.rs, as far as tray.rs looks into it.
mod watch {
    use std::sync::{Arc, Mutex};

    pub struct Watch {
        pub notify: bool,
    }

    impl Watch {
        pub fn ready(&self) -> bool {
            true
        }
    }

    pub type Shared = Arc<Mutex<Watch>>;
}

fn main() {
    let tray = tray::Tray::start(true);
    tray.note("a call", "");
    let _ = tray::already_running(false);
}
