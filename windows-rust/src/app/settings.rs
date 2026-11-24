//! What the window remembers between starts: a small JSON file in the user's own folder
//! (%LOCALAPPDATA%\VoiceRoomNative on Windows). Never a password. (The login, the proof of the last
//! join and the notification switch are the room thread's, in account.json beside it: session.rs.)
use std::path::PathBuf;

use serde_json::{json, Value};

pub struct Settings {
    /// What the site knows this device by: random, made once.
    pub device: String,
    pub name: String,
    pub room: String,
    pub mic: Option<String>,
    /// The loudspeaker chosen in Options (None: the system's own).
    pub out: Option<String>,
    /// 0 Off, 1 Standard, 2 Strong.
    pub ns: usize,
    /// How loud the others are: 0 to 100 in steps of 5; 50 is the sound as it arrives.
    pub volume: u32,
    /// 0 Saver, 1 Standard, 2 High.
    pub quality: usize,
    pub options_open: bool,
    /// The first close of the window explained where the app went (the notification area).
    pub hinted: bool,
    path: Option<PathBuf>,
}

/// The app's own folder. VOICEROOM_DATA overrides it (tests).
pub fn data_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("VOICEROOM_DATA") {
        return Some(PathBuf::from(d));
    }
    if cfg!(windows) {
        return std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("VoiceRoomNative"));
    }
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|d| d.join("voiceroom-native"))
}

impl Settings {
    pub fn load() -> Self {
        let path = data_dir().map(|d| d.join("settings.json"));
        let v: Value = path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
        let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let device = text("device");
        let ok = (8..=40).contains(&device.len()) && device.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
        let s = Settings {
            device: if ok { device } else { crate::engine::new_device().unwrap_or_else(|_| "0123456789abcdef01234567".to_string()) },
            name: text("name"),
            room: if text("room").is_empty() { "main".to_string() } else { text("room") },
            mic: v.get("mic").and_then(Value::as_str).map(str::to_string),
            out: v.get("out").and_then(Value::as_str).map(str::to_string),
            // before 0.4.0 this was on or off ("noise_suppression")
            ns: v.get("ns").and_then(Value::as_u64).map(|n| n.min(2) as usize).unwrap_or(if v.get("noise_suppression").and_then(Value::as_bool) == Some(false) { 0 } else { 1 }),
            volume: v.get("volume").and_then(Value::as_u64).map(|n| (n.min(100) as u32) / 5 * 5).unwrap_or(50),
            quality: v.get("quality").and_then(Value::as_u64).map(|q| q.min(2) as usize).unwrap_or(1),
            options_open: v.get("options_open").and_then(Value::as_bool).unwrap_or(false),
            hinted: v.get("hinted").and_then(Value::as_bool).unwrap_or(false),
            path,
        };
        if !ok {
            s.save();
        }
        s
    }

    pub fn save(&self) {
        let Some(path) = &self.path else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let v = json!({
            "device": self.device, "name": self.name, "room": self.room, "mic": self.mic, "out": self.out,
            "ns": self.ns, "volume": self.volume, "quality": self.quality, "options_open": self.options_open, "hinted": self.hinted,
        });
        if let Err(e) = std::fs::write(path, serde_json::to_string_pretty(&v).unwrap_or_default()) {
            log::warn!("settings not saved: {e}");
        }
    }
}
