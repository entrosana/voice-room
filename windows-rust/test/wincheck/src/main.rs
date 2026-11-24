//! The app's Windows-only code, type-checked against the real Windows bindings where the Windows program
//! itself cannot be built (a Linux machine without Microsoft's SDK: the sound engine's C++ needs it).
//! The app's own files are taken as they are: the notification icon with the microphone's keys for every
//! window (tray.rs, with mic_keys.rs), the plop's Windows part (sound.rs), and the updater's wait for the
//! version before (update.rs `wait_for`, copied out by test/wincheck.sh). Around them stand stand-ins
//! with just the names those files use. This says the code is well-formed Rust for Windows and calls
//! Windows with the right kinds of values. It says nothing about what it does when it runs.
#![allow(dead_code, unused_imports)]

#[path = "../../../src/app/mic_keys.rs"]
mod mic_keys;
#[path = "../../../src/app/sound.rs"]
mod sound;
#[path = "../../../src/app/tray.rs"]
mod tray;

mod wait {
    use std::{path::Path, time::Duration};
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/wait_for.rs"));
}

/// session.rs, as far as tray.rs looks into it.
mod session {
    use std::sync::{Arc, Mutex};

    use crate::{mic_keys, update};

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub enum Phase {
        #[default]
        Idle,
        Connected,
        Reconnecting,
    }

    #[derive(Default)]
    pub struct State {
        pub phase: Phase,
        pub update: update::View,
        pub sys_keys: mic_keys::SysKeys,
    }

    pub type Shared = Arc<Mutex<State>>;

    pub enum Cmd {
        Leave,
        MuteFlip,
        Talk(mic_keys::Hold, bool),
        SysKeys(mic_keys::SysKeys),
        Notify(bool),
        CheckUpdate,
        Update,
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

/// update.rs, as far as tray.rs looks into it.
mod update {
    #[derive(Clone, Debug, Default, PartialEq)]
    pub enum View {
        #[default]
        Nothing,
        Available {
            version: String,
        },
        Downloading {
            version: String,
            percent: u8,
        },
        Restarting {
            version: String,
        },
        Failed {
            version: String,
            text: String,
        },
    }
}

fn main() {
    let tray = tray::Tray::start(true);
    tray.word("checked");
    tray.note("a call", "");
    wait::wait_for(0);
    let _ = tray::already_running(false);
}
