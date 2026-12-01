//! The key derivation of an end-to-end encrypted room, the same as the page (app.js) and the
//! Android app (PrivateKey in Rooms.kt):
//!   master = PBKDF2-HMAC-SHA256(password, "voice-room-private|" + salt, rounds, 32 bytes)
//!   auth   = base64url(HMAC-SHA256(master, "auth"))   goes to join.php instead of the password
//!   key    = base64url(HMAC-SHA256(master, "e2ee"))   the shared key for LiveKit's frame encryption
//! The password itself never leaves the device.
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use hmac::{Hmac, Mac};
use sha2::Sha256;

/// Rounds accepted from the server (join.php PRIVATE_ITER_MIN / _MAX): fewer would make the
/// password cheap to guess from "auth".
pub const ITER_MIN: u32 = 100_000;
pub const ITER_MAX: u32 = 2_000_000;
const PREFIX: &str = "voice-room-private|";

pub struct Keys {
    pub auth: String,
    pub key: String,
}

/// 16 random bytes as base64url without padding are 22 characters.
pub fn acceptable(salt: &str, iter: u32) -> bool {
    salt.len() == 22
        && salt.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        && (ITER_MIN..=ITER_MAX).contains(&iter)
}

pub fn derive(password: &str, salt: &str, iter: u32) -> Keys {
    let mut master = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<Sha256>(password.as_bytes(), format!("{PREFIX}{salt}").as_bytes(), iter, &mut master);
    let keys = Keys { auth: tag(&master, "auth"), key: tag(&master, "e2ee") };
    master.fill(0);
    keys
}

#[allow(dead_code)] // the app makes private rooms, the console tool does not
/// A new salt for a room's password: 16 random bytes, base64url without padding (22 characters).
pub fn new_salt() -> Option<String> {
    let mut b = [0u8; 16];
    getrandom::getrandom(&mut b).ok()?;
    Some(URL_SAFE_NO_PAD.encode(b))
}

fn tag(master: &[u8; 32], what: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(master).expect("HMAC takes a key of any length");
    mac.update(what.as_bytes());
    URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
}

/// The vectors the server side published; the Android app checks the same ones (DebugHooks.selfTest).
pub const VECTORS: [(&str, &str, u32, &str, &str); 2] = [
    ("Anna secret ü 🔒", "AAAAAAAAAAAAAAAAAAAAAA", 310_000, "LJWqhTl1mExJbpczg9kH2-dw5TWISOppa9PpMCIqX4c", "zYy6Aa_Ko926VwCVg4CYfSWzQjF9cfHSZAuNHisljic"),
    ("x", "abcdefghijklmnopqrstuv", 100_000, "njyx_CZ0K59N7EjjxMZTPJef4be20JuU5uDmI5BmoHs", "_eJbr5OdSH-oJcvmQsXZTq3rKP9Ek5mBJePzPUJlV5E"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vectors() {
        for (pw, salt, iter, auth, key) in VECTORS {
            assert!(acceptable(salt, iter));
            let k = derive(pw, salt, iter);
            assert_eq!(k.auth, auth);
            assert_eq!(k.key, key);
        }
    }

    #[test]
    fn refuses_weak_settings() {
        assert!(!acceptable("AAAAAAAAAAAAAAAAAAAAAA", 99_999));
        assert!(!acceptable("AAAAAAAAAAAAAAAAAAAAAA", 2_000_001));
        assert!(!acceptable("short", 310_000));
        assert!(!acceptable("AAAAAAAAAAAAAAAAAAAAA+", 310_000));
    }
}
