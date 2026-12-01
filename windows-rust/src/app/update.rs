//! The Windows app updates itself (0.6.6; the owner: «ok it should»; ~/vr-native-050/UPDATES.md, "Windows: what
//! changes").
//!
//! `download/windows-native.json` names the newest version. Its "sig" is an Ed25519 signature over a fixed text of
//! version, file name, size and SHA-256 (`payload`), made by publish.sh on e14 with the key kept in pass. The app
//! takes an update only if that signature holds for the public key built in here, the version is newer than its
//! own, and the downloaded file has exactly the signed size and SHA-256. A taken-over server can therefore only
//! hold updates back: it can neither hand out an EXE of its own nor an older one as "new".
//!
//! The app looks at the start and every six hours, never in a room (the session's outer loop, which does not run
//! while in a room). On the click the file is downloaded beside the EXE and checked, the running EXE is renamed
//! aside, the new one put in its place and started with `--updated <pid>`; it waits for this one to end and
//! removes the old file. No admin rights: where the folder can't be written to, nothing is changed and the notice
//! says so.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use base64::Engine;
use sha2::{Digest, Sha256};

/// The public half of the update key. Its private half is in pass (sygnif/voiceroom/WINDOWS_UPDATE_KEY), and only
/// publish.sh on e14 uses it (made 2026-11-24 on the owner's «Yes, create it»). An all-zero key would take nothing.
#[cfg(not(feature = "bench-update-key"))]
pub const KEY: [u8; 32] = [0x3e, 0xb1, 0x8b, 0x72, 0x01, 0x1c, 0x6c, 0xb3, 0x3c, 0x7a, 0xd5, 0xcb, 0x1d, 0x45, 0x4b, 0x14, 0x4f, 0xc4, 0x7f, 0xc4, 0xcf, 0xff, 0x3c, 0xa5, 0xce, 0x59, 0x67, 0x58, 0x80, 0x80, 0xb8, 0xa4];
/// The bench's test key (test/update.js; its private half lies with the bench and is no secret). Only in a build
/// made with `--features bench-update-key`, never in a published one.
#[cfg(feature = "bench-update-key")]
pub const KEY: [u8; 32] = [0x0c, 0xe2, 0xe1, 0xa8, 0xf3, 0x5f, 0x11, 0xca, 0xae, 0xa8, 0x48, 0xf0, 0xfe, 0xaa, 0xa7, 0xd3, 0x9f, 0x8a, 0x5d, 0x13, 0x20, 0x41, 0x18, 0x2f, 0xcd, 0x86, 0xe9, 0x9c, 0xd3, 0x27, 0x72, 0x04];

/// How often the app looks, outside a room.
pub const EVERY: Duration = Duration::from_secs(6 * 3600);
/// The only file name an update may have: the one the room page links to.
pub const EXE: &str = "VoiceRoomNative.exe";

/// A newer version on offer, as signed.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub version: String,
    pub exe: String,
    pub size: u64,
    pub sha256: String,
}

/// What is signed: one line each, in this order (publish.sh writes the very same text).
pub fn payload(o: &Offer) -> String {
    format!("voiceroom-native-update\n{}\n{}\n{}\n{}\n", o.version, o.exe, o.size, o.sha256)
}

/// Whether `theirs` is newer than `ours`: numbers separated by dots, compared part by part ("0.6.10" > "0.6.9",
/// "0.6.5.1" > "0.6.5"). A version that is not plain numbers is never newer.
pub fn newer(theirs: &str, ours: &str) -> bool {
    fn parts(v: &str) -> Option<Vec<u64>> {
        v.split('.').map(|p| p.parse::<u64>().ok()).collect()
    }
    match (parts(theirs), parts(ours)) {
        (Some(mut a), Some(mut b)) => {
            let n = a.len().max(b.len());
            a.resize(n, 0);
            b.resize(n, 0);
            a > b
        }
        _ => false,
    }
}

/// The version file's offer, if its signature holds for `key`.
pub fn read_offer(v: &serde_json::Value, key: &[u8]) -> Result<Offer> {
    if key.iter().all(|&b| b == 0) {
        bail!("no update key is built into this version");
    }
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).map(str::to_string).ok_or_else(|| anyhow!("no {k} in the version file"));
    let o = Offer {
        version: s("version")?,
        exe: s("exe")?,
        size: v.get("size").and_then(|x| x.as_u64()).ok_or_else(|| anyhow!("no size in the version file"))?,
        sha256: s("sha256")?,
    };
    if o.exe != EXE {
        bail!("the version file names {:?}, not {EXE}", o.exe);
    }
    if o.sha256.len() != 64 || !o.sha256.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        bail!("the version file's SHA-256 is not 64 small hex digits");
    }
    let sig = base64::engine::general_purpose::STANDARD.decode(s("sig")?.as_bytes()).context("the signature is not base64")?;
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key)
        .verify(payload(&o).as_bytes(), &sig)
        .map_err(|_| anyhow!("the signature does not hold for this app's key"))?;
    Ok(o)
}

/// The download was not the file the offer names (another size or SHA-256): a version published since the look
/// (the owner's 0.6.6 after 0.6.8 went up), or a broken file. `session::update_run` then looks once more.
#[derive(Debug)]
pub struct NotTheOffer(pub String);

impl std::fmt::Display for NotTheOffer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NotTheOffer {}

fn client(timeout: Option<Duration>) -> Result<reqwest::Client> {
    let mut b = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .user_agent(concat!("VoiceRoom-Native/", env!("CARGO_PKG_VERSION")));
    if let Some(t) = timeout {
        b = b.timeout(t);
    }
    Ok(b.build()?)
}

/// Looks: the newer version on offer, None when there is none. `base` ends with "/download/". A version file
/// without a signature (publish.sh made none before 0.6.6) offers nothing.
pub async fn check(base: &str) -> Result<Option<Offer>> {
    let r = client(Some(Duration::from_secs(20)))?
        .get(format!("{base}windows-native.json"))
        .header("Cache-Control", "no-cache")
        .send()
        .await
        .context("the version file could not be fetched")?;
    if r.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !r.status().is_success() {
        bail!("the version file: HTTP {}", r.status());
    }
    let v: serde_json::Value = r.json().await.context("the version file is not JSON")?;
    if v.get("sig").is_none() {
        log::info!("update: the version file ({}) is not signed, so nothing is taken", v.get("version").and_then(|x| x.as_str()).unwrap_or("?"));
        return Ok(None);
    }
    let o = read_offer(&v, &KEY)?;
    Ok(newer(&o.version, env!("CARGO_PKG_VERSION")).then_some(o))
}

/// Downloads the offer beside the running EXE as `VoiceRoomNative.exe.new`, checking size and SHA-256 while it
/// writes; on any difference the file is removed again.
pub async fn download(base: &str, o: &Offer, dir: &Path) -> Result<PathBuf> {
    let to = dir.join(format!("{EXE}.new"));
    let mut r = client(None)?
        .get(format!("{base}{}", o.exe))
        .header("Cache-Control", "no-cache")
        .send()
        .await
        .context("the download did not start")?
        .error_for_status()
        .context("the download was refused")?;
    let res: Result<()> = async {
        let mut f = std::fs::File::create(&to).context("this folder can't be written to")?;
        let mut sha = Sha256::new();
        let mut n: u64 = 0;
        loop {
            let chunk = tokio::time::timeout(Duration::from_secs(60), r.chunk()).await.map_err(|_| anyhow!("the download stalled"))??;
            let Some(c) = chunk else { break };
            n += c.len() as u64;
            if n > o.size {
                return Err(NotTheOffer("the file is larger than the signed size".into()).into());
            }
            sha.update(&c);
            f.write_all(&c)?;
        }
        f.sync_all()?;
        let got = hex(&sha.finalize());
        if n != o.size || got != o.sha256 {
            return Err(NotTheOffer(format!("the file is not the signed one ({n} bytes, SHA-256 {got})")).into());
        }
        Ok(())
    }
    .await;
    if let Err(e) = res {
        let _ = std::fs::remove_file(&to);
        return Err(e);
    }
    Ok(to)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Puts the downloaded file in place of the running EXE and starts it; the caller ends right after. Windows lets
/// a running EXE be renamed, not overwritten: so the old one goes aside first. On any failure the old one is put
/// back, so the next start still finds a working app.
pub fn swap_and_start(new: &Path) -> Result<()> {
    let exe = std::env::current_exe().context("where this app lies is unknown")?;
    let old = exe.with_extension("exe.old");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&exe, &old).context("this folder can't be written to")?;
    if let Err(e) = std::fs::rename(new, &exe) {
        let _ = std::fs::rename(&old, &exe);
        let _ = std::fs::remove_file(new);
        return Err(e).context("the new version could not be put in place");
    }
    if let Err(e) = std::process::Command::new(&exe).arg("--updated").arg(std::process::id().to_string()).spawn() {
        let _ = std::fs::rename(&exe, new);
        let _ = std::fs::rename(&old, &exe);
        let _ = std::fs::remove_file(new);
        return Err(e).context("the new version did not start");
    }
    Ok(())
}

/// `--updated <pid>`: this start follows an update; the process it replaces.
pub fn updated_from() -> Option<u32> {
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--updated" {
            return args.next().and_then(|p| p.parse().ok());
        }
    }
    None
}

/// After an update: waits (20 s at most) for the old process to end, so that its single-app mark is gone.
pub fn wait_for(pid: u32) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !h.is_null() {
            WaitForSingleObject(h, 20_000);
            CloseHandle(h);
        }
    }
    #[cfg(not(windows))]
    let _ = pid;
}

/// The old file of an update, if one is left beside the EXE: removed (a few tries while Windows still holds it).
/// None: there was none.
pub fn remove_leftover() -> Option<bool> {
    let old = std::env::current_exe().ok()?.with_extension("exe.old");
    if !old.exists() {
        return None;
    }
    for _ in 0..20 {
        if std::fs::remove_file(&old).is_ok() {
            return Some(true);
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Some(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    fn pair(seed: u8) -> Ed25519KeyPair {
        Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap()
    }

    fn offer(version: &str) -> Offer {
        Offer { version: version.into(), exe: EXE.into(), size: 41_520_128, sha256: "8b376e66764a57b94e576e86738829e4c606867353efb5537fa0d85a835ab329".into() }
    }

    fn file(o: &Offer, sig_over: &Offer, by: &Ed25519KeyPair) -> serde_json::Value {
        let sig = base64::engine::general_purpose::STANDARD.encode(by.sign(payload(sig_over).as_bytes()).as_ref());
        serde_json::json!({ "version": o.version, "exe": o.exe, "size": o.size, "sha256": o.sha256, "key": "1", "sig": sig })
    }

    #[test]
    fn versions_compare_part_by_part() {
        assert!(newer("0.6.5", "0.6.4"));
        assert!(newer("0.6.10", "0.6.9"));
        assert!(newer("0.6.5.1", "0.6.5"));
        assert!(newer("1.0", "0.9.9"));
        assert!(!newer("0.6.5", "0.6.5"));
        assert!(!newer("0.6.5.0", "0.6.5"));
        assert!(!newer("0.6.4", "0.6.5"));
        assert!(!newer("0.6.6-bench", "0.6.5"));
        assert!(!newer("", "0.6.5"));
    }

    #[test]
    fn only_a_file_signed_with_the_built_in_key_is_taken() {
        let ours = pair(7);
        let key = ours.public_key().as_ref().to_vec();
        let o = offer("0.6.6");
        assert_eq!(read_offer(&file(&o, &o, &ours), &key).unwrap(), o);
        // forged: signed with another key
        assert!(read_offer(&file(&o, &o, &pair(8)), &key).is_err());
        // an old file's signature under a version raised by hand
        let old = offer("0.6.4");
        assert!(read_offer(&file(&o, &old, &ours), &key).is_err());
        // another EXE's SHA-256 under the old signature
        let mut other = o.clone();
        other.sha256 = "0".repeat(64);
        assert!(read_offer(&file(&other, &o, &ours), &key).is_err());
        // no key built in: nothing is ever taken
        assert!(read_offer(&file(&o, &o, &ours), &[0; 32]).is_err());
    }

    #[test]
    fn the_file_must_name_the_app_and_a_plain_sha() {
        let ours = pair(7);
        let key = ours.public_key().as_ref().to_vec();
        let mut o = offer("0.6.6");
        o.exe = "Other.exe".into();
        assert!(read_offer(&file(&o, &o, &ours), &key).is_err());
        let mut o = offer("0.6.6");
        o.sha256 = o.sha256.to_uppercase();
        assert!(read_offer(&file(&o, &o, &ours), &key).is_err());
    }

    #[test]
    fn the_signed_text_is_fixed() {
        assert_eq!(
            payload(&offer("0.6.5")),
            "voiceroom-native-update\n0.6.5\nVoiceRoomNative.exe\n41520128\n8b376e66764a57b94e576e86738829e4c606867353efb5537fa0d85a835ab329\n"
        );
    }
}
