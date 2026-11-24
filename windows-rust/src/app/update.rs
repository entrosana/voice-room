//! Updates from inside the app (the owner's plan, UPDATES.md at the repository's top; 2026-11-24: «updates
//! for native»). The app only says that a newer version exists; nothing is loaded before the click.
//!
//! The site's version file, download/windows-native.json, is written by publish.sh from the EXE it has
//! just uploaded: {"version", "exe", "sha256", "size", "sig"}. `sig` is an Ed25519 signature over those
//! four values (`signed_text`), made on e14 with a key whose private half never reaches the server; its
//! public half is compiled into this program (update-key.pub). The app takes an update only if
//!  - the signature holds for exactly what the file says,
//!  - the version is newer than its own (an old, weaker version cannot be handed out as "new"),
//!  - what it downloads has that size and that SHA-256.
//! So whoever takes over the server can hold updates back, and nothing else: not push a file of their
//! own, and not even show a false notice. (The current Windows app checks size and SHA-256 only, both
//! from the same server as the file.)
//!
//! The swap: Windows lets a running EXE be renamed, not overwritten. The download lands beside the
//! program as "<name>.new"; then the running file becomes "<name>.old" and the new one takes its name;
//! the new version is started with --after=<this process> and waits for it to end; its start removes
//! "<name>.old". If the folder cannot be written (Program Files, or "controlled folder access" over
//! Documents or the Desktop) the notice says so and nothing is changed.
//!
//! Never in a room: the look happens outside (at start, then every six hours), the notice is only on
//! the join screen, and joining a room drops a download that is under way.
use std::{
    io::Write,
    path::{Path, PathBuf},
    time::Duration,
};

use base64::{engine::general_purpose::STANDARD, Engine};
use sha2::{Digest, Sha256};

/// The key's public half: one line of base64 (its 32 bytes); lines that start with # are notes. Without
/// a key line this build takes no update (it says so in its log, and looks for none).
const KEY_FILE: &str = include_str!("../../update-key.pub");
/// Bench builds: a key of the test's own (test/updaterun.sh), given when the program is compiled and
/// never when it runs: what a program trusts must not be something its surroundings can set.
const TEST_KEY: Option<&str> = option_env!("VOICEROOM_TEST_UPDATE_KEY");

/// The version file, and the name the EXE has on the site (whatever this copy is called on the disk).
pub const FILE: &str = "download/windows-native.json";
pub const EXE: &str = "VoiceRoomNative.exe";
/// No EXE of this app is anywhere near this large; a file that claims more is not one.
const MAX_SIZE: u64 = 300 << 20;
/// How often the app looks by itself.
pub const EVERY: Duration = Duration::from_secs(6 * 3600);
/// The first look, this long after the start.
pub const FIRST: Duration = Duration::from_secs(4);

/// What the join screen shows about updates (session::State.update).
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
    /// It did not work: why, and the version to try again with.
    Failed {
        version: String,
        text: String,
    },
}

/// The words, in one place (the join screen's card, the icon's notifications).
pub fn available(version: &str) -> String {
    format!("Voice Room {version} is available.")
}
pub fn latest(version: &str) -> String {
    format!("You have the latest version, {version}.")
}
pub const NO_KEY: &str = "This build cannot update itself. The newest version is on the room page.";
pub const NO_LOOK: &str = "Couldn't look for updates. Check your connection.";
pub const NOT_SIGNED: &str = "The server's update notice is not signed with Voice Room's key, so it was ignored.";
pub const BAD_DOWNLOAD: &str = "The download is not the file that was announced. Nothing was changed.";

/// The key compiled in, if any.
pub fn key() -> Option<[u8; 32]> {
    let text = TEST_KEY.map(str::to_string).unwrap_or_else(|| KEY_FILE.to_string());
    let line = text.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#'))?;
    STANDARD.decode(line).ok()?.try_into().ok()
}

/// A version on offer: what the site's file says, after its signature held.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub sha256: String,
    pub size: u64,
}

/// The text a signature is over: the four values, one per line, each named. Not the JSON itself, whose
/// bytes may be laid out differently by whatever writes it.
pub fn signed_text(version: &str, exe: &str, size: u64, sha256: &str) -> String {
    format!("Voice Room native update\nversion: {version}\nfile: {exe}\nsize: {size}\nsha256: {sha256}\n")
}

fn plain_version(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    (1..=4).contains(&parts.len()) && parts.iter().all(|p| !p.is_empty() && p.len() <= 6 && p.bytes().all(|b| b.is_ascii_digit()))
}

/// Why a version file was not taken.
#[derive(Debug, PartialEq)]
pub enum Refused {
    /// Not a version file as publish.sh writes it.
    Shape(&'static str),
    /// No signature, or not this key's.
    Signature,
}

/// The site's version file, checked: its shape, then its signature against `key`.
pub fn read(body: &str, key: &[u8; 32]) -> Result<Release, Refused> {
    let v: serde_json::Value = serde_json::from_str(body).map_err(|_| Refused::Shape("not JSON"))?;
    let text = |k: &str| v.get(k).and_then(serde_json::Value::as_str).unwrap_or("").to_string();
    let (version, exe, sha256, sig) = (text("version"), text("exe"), text("sha256"), text("sig"));
    let size = v.get("size").and_then(serde_json::Value::as_u64).unwrap_or(0);
    if !plain_version(&version) {
        return Err(Refused::Shape("no plain version"));
    }
    if exe != EXE {
        return Err(Refused::Shape("another file's name"));
    }
    if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return Err(Refused::Shape("no SHA-256"));
    }
    if size == 0 || size > MAX_SIZE {
        return Err(Refused::Shape("no plausible size"));
    }
    let sig = STANDARD.decode(sig.trim()).map_err(|_| Refused::Signature)?;
    let message = signed_text(&version, &exe, size, &sha256);
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key).verify(message.as_bytes(), &sig).map_err(|_| Refused::Signature)?;
    Ok(Release { version, sha256, size })
}

/// Is version `a` later than `b`? ("0.10" is later than "0.9"; "0.5" is "0.5.0".)
pub fn newer(a: &str, b: &str) -> bool {
    let nums = |v: &str| -> Vec<u64> { v.split('.').map(|p| p.parse().unwrap_or(0)).collect() };
    let (a, b) = (nums(a), nums(b));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return x > y;
        }
    }
    false
}

/// The running program's file.
pub fn program() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(std::fs::canonicalize(&exe).unwrap_or(exe))
}

fn beside(exe: &Path, ending: &str) -> PathBuf {
    let mut name = exe.file_name().unwrap_or_default().to_os_string();
    name.push(ending);
    exe.with_file_name(name)
}

/// Where a download is put before it is checked, and where the version before goes.
pub fn fresh_path(exe: &Path) -> PathBuf {
    beside(exe, ".new")
}
pub fn old_path(exe: &Path) -> PathBuf {
    beside(exe, ".old")
}

/// At every start: what an update (or one that was broken off) left beside the program.
pub fn tidy(exe: &Path) {
    for left in [old_path(exe), fresh_path(exe)] {
        if left.exists() {
            match std::fs::remove_file(&left) {
                Ok(()) => log::info!("update: removed {}", left.display()),
                Err(e) => log::warn!("update: could not remove {}: {e}", left.display()),
            }
        }
    }
}

/// Fetches the EXE to `to`, piece by piece, and keeps it only if it has exactly the announced size and
/// SHA-256. `progress` gets 0 to 100.
pub async fn fetch(client: &reqwest::Client, url: &str, to: &Path, release: &Release, mut progress: impl FnMut(u8)) -> Result<(), String> {
    let run = async {
        let mut resp = client.get(url).header("Cache-Control", "no-cache").send().await.map_err(|e| format!("The download failed ({}).", short(&e)))?;
        if !resp.status().is_success() {
            return Err(format!("The download failed (the server answered {}).", resp.status().as_u16()));
        }
        let mut file = std::fs::File::create(to).map_err(|e| format!("Couldn't write beside this app's file ({e}). Download the new version from the room page instead."))?;
        let (mut hash, mut got, mut shown) = (Sha256::new(), 0u64, 101u8);
        while let Some(piece) = resp.chunk().await.map_err(|e| format!("The download failed ({}).", short(&e)))? {
            got += piece.len() as u64;
            if got > release.size {
                return Err(BAD_DOWNLOAD.to_string());
            }
            file.write_all(&piece).map_err(|e| format!("Couldn't write the download ({e})."))?;
            hash.update(&piece);
            let percent = (got * 100 / release.size) as u8;
            if percent != shown {
                shown = percent;
                progress(percent);
            }
        }
        file.flush().map_err(|e| format!("Couldn't write the download ({e})."))?;
        drop(file);
        let sum: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if got != release.size || sum != release.sha256 {
            return Err(BAD_DOWNLOAD.to_string());
        }
        Ok(())
    };
    let result = run.await;
    if result.is_err() {
        let _ = std::fs::remove_file(to);
    }
    result
}

fn short(e: &reqwest::Error) -> &'static str {
    if e.is_timeout() {
        "it took too long"
    } else if e.is_connect() {
        "no connection to the server"
    } else {
        "the connection broke"
    }
}

/// Puts the checked download in the running program's place: the program becomes "<name>.old", the
/// download takes its name. If the second step fails the first is undone.
pub fn swap(exe: &Path, fresh: &Path) -> std::io::Result<()> {
    let old = old_path(exe);
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old)?;
    if let Err(e) = std::fs::rename(fresh, exe) {
        let _ = std::fs::rename(&old, exe);
        return Err(e);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(exe, std::fs::Permissions::from_mode(0o755));
    }
    Ok(())
}

/// The new version, started by the one before (--after=<its process>): wait until that one has ended
/// (it holds the one-app lock and the icon), at most 15 seconds.
pub fn wait_for(pid: u32) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::{
            Foundation::CloseHandle,
            System::Threading::{OpenProcess, WaitForSingleObject},
        };
        const SYNCHRONIZE: u32 = 0x0010_0000;
        let h = OpenProcess(SYNCHRONIZE, 0, pid);
        if !h.is_null() {
            WaitForSingleObject(h, 15_000);
            CloseHandle(h);
        }
    }
    #[cfg(not(windows))]
    {
        let started = std::time::Instant::now();
        while Path::new(&format!("/proc/{pid}")).exists() && started.elapsed() < Duration::from_secs(15) {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A key pair made for these tests only (openssl genpkey -algorithm ed25519), and a version file signed
    // with it the way publish.sh signs (openssl pkeyutl -sign -rawin over `signed_text`).
    const TEST_PUB: &str = "E8vOVLQcElLQ9lbbb867wUEC8e7HllksegKedSsIJd0=";
    const ZEROS: &str = "0000000000000000000000000000000000000000000000000000000000000000";
    const SIG: &str = "vL24XdF7FPOCb1uJE68IDBxXIgWkNCv+l2flT0W6R55F5wIEwtcWQondIy+Zoc8kx/d9sdiCr4OzbBWZPBJvCw==";

    fn test_key() -> [u8; 32] {
        STANDARD.decode(TEST_PUB).unwrap().try_into().unwrap()
    }

    fn file(version: &str, size: u64, sha: &str, sig: &str) -> String {
        format!(r#"{{"version": "{version}", "exe": "VoiceRoomNative.exe", "sha256": "{sha}", "size": {size}, "sig": "{sig}"}}"#)
    }

    #[test]
    fn a_signed_version_file_is_taken_and_a_changed_one_is_not() {
        let key = test_key();
        assert_eq!(read(&file("9.9.9", 123, ZEROS, SIG), &key), Ok(Release { version: "9.9.9".into(), sha256: ZEROS.into(), size: 123 }));
        // the same signature under another version, size or hash: someone changed the file
        assert_eq!(read(&file("9.9.10", 123, ZEROS, SIG), &key), Err(Refused::Signature));
        assert_eq!(read(&file("9.9.9", 124, ZEROS, SIG), &key), Err(Refused::Signature));
        let other = ZEROS.replacen('0', "1", 1);
        assert_eq!(read(&file("9.9.9", 123, &other, SIG), &key), Err(Refused::Signature));
        // no signature, a broken one, another key
        assert_eq!(read(&file("9.9.9", 123, ZEROS, ""), &key), Err(Refused::Signature));
        assert_eq!(read(&file("9.9.9", 123, ZEROS, "AAAA"), &key), Err(Refused::Signature));
        let mut wrong = key;
        wrong[0] ^= 1;
        assert_eq!(read(&file("9.9.9", 123, ZEROS, SIG), &wrong), Err(Refused::Signature));
        // today's file on the site has no signature at all: not taken
        assert_eq!(read(r#"{"version": "0.5.5", "exe": "VoiceRoomNative.exe", "sha256": "abb8847b2aa9ca6c545c5250937189a492e2a8acf4c253252de5b45d6bd8cc6b", "size": 40916480}"#, &key), Err(Refused::Signature));
    }

    #[test]
    fn a_file_that_is_no_version_file_is_refused_before_its_signature_is_looked_at() {
        let key = test_key();
        assert_eq!(read("<html>", &key), Err(Refused::Shape("not JSON")));
        assert_eq!(read(&file("9.9.9-beta", 123, ZEROS, SIG), &key), Err(Refused::Shape("no plain version")));
        assert_eq!(read(&file("9.9.9", 0, ZEROS, SIG), &key), Err(Refused::Shape("no plausible size")));
        assert_eq!(read(&file("9.9.9", 123, "abc", SIG), &key), Err(Refused::Shape("no SHA-256")));
        let other_name = file("9.9.9", 123, ZEROS, SIG).replace("VoiceRoomNative.exe", "../evil.exe");
        assert_eq!(read(&other_name, &key), Err(Refused::Shape("another file's name")));
    }

    #[test]
    fn which_version_is_newer() {
        assert!(newer("0.5.6", "0.5.5"));
        assert!(newer("0.10", "0.9.9"));
        assert!(newer("1", "0.99.99"));
        assert!(!newer("0.5.5", "0.5.5"));
        assert!(!newer("0.5", "0.5.0"));
        assert!(!newer("0.5.4", "0.5.5")); // an older one is never "new"
    }

    #[test]
    fn the_program_file_is_swapped_and_put_back_when_that_fails() {
        let dir = std::env::temp_dir().join(format!("vr-update-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("VoiceRoomNative.exe");
        std::fs::write(&exe, b"the version before").unwrap();
        let fresh = fresh_path(&exe);
        assert_eq!(fresh.file_name().unwrap(), "VoiceRoomNative.exe.new");
        std::fs::write(&fresh, b"the new version").unwrap();
        swap(&exe, &fresh).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"the new version");
        assert_eq!(std::fs::read(old_path(&exe)).unwrap(), b"the version before");
        assert!(!fresh.exists());
        // the next start clears what was left
        tidy(&exe);
        assert!(!old_path(&exe).exists());
        // a download that is not there: the program stays as it was
        assert!(swap(&exe, &fresh).is_err());
        assert_eq!(std::fs::read(&exe).unwrap(), b"the new version");
        assert!(!old_path(&exe).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_key_file_as_it_is_in_the_repository() {
        // either no key yet (this build then takes no update) or exactly 32 bytes
        let line = KEY_FILE.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#'));
        if let Some(line) = line {
            assert_eq!(STANDARD.decode(line).expect("update-key.pub: not base64").len(), 32);
        }
    }
}
