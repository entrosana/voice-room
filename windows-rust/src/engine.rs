//! What both programs, the app with the window and the console tool, must do the same way:
//! asking the site for a join, the key of an encrypted room, and the settings of the frame encryption.
use std::time::Instant;

use anyhow::{anyhow, bail, Result};
use livekit::{
    e2ee::{
        key_provider::{KeyDerivationAlgorithm, KeyProvider, KeyProviderOptions},
        E2eeOptions, EncryptionType,
    },
    options::{AudioEncoding, TrackPublishOptions},
    prelude::TrackSource,
};
use serde_json::json;

use crate::{api, keys};

/// The site's answer to a join, and for an encrypted room the key derived on this device.
pub struct Prepared {
    pub join: api::Join,
    pub key: Option<String>,
    /// How long the key derivation took, and with how many rounds.
    pub key_ms: Option<u128>,
    pub rounds: u32,
}

/// 12 random bytes as hex: what the site knows this device by (as the Android app does it).
pub fn new_device() -> Result<String> {
    let mut b = [0u8; 12];
    getrandom::getrandom(&mut b).map_err(|e| anyhow!("no random numbers from the system ({e})"))?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// Asks the site for the join. For an encrypted room the proof and the key are derived here
/// first; the password itself is never sent.
pub async fn prepare(site: &api::Site, room: &api::RoomInfo, who: &api::Who, password: &str, device: &str) -> Result<Prepared> {
    let mut body = json!({ "device": device });
    match who {
        api::Who::Guest(name) => body["name"] = json!(name),
        api::Who::Login(token) => body["login"] = json!(token),
        api::Who::Owner => body["owner"] = json!(true), // the cookie proves it
    }
    if room.id != "main" {
        body["room"] = json!(room.id);
    }
    let (mut key, mut key_ms, mut rounds) = (None, None, 0);
    if room.e2ee {
        let (salt, iter) = site.unlock(&room.id).await?;
        if !keys::acceptable(&salt, iter) {
            bail!("the site sent key settings this client does not accept");
        }
        let t = Instant::now();
        let pw = password.to_string();
        let k = tokio::task::spawn_blocking(move || keys::derive(&pw, &salt, iter)).await?;
        key_ms = Some(t.elapsed().as_millis());
        rounds = iter;
        body["auth"] = json!(k.auth);
        key = Some(k.key);
    } else if !password.is_empty() {
        body["password"] = json!(password);
    }
    let join = site.join(&body).await?;
    Ok(Prepared { join, key, key_ms, rounds })
}

/// Why answering a call did not bring you in.
#[derive(Debug)]
pub enum NotIn {
    /// The call is over (the site's state: answered elsewhere, declined, missed, cancelled, gone).
    Over(String),
    /// An encrypted room and no password typed.
    NeedsPassword,
    /// join.php's error word: "auth" (a wrong password), "room", "room_full", ...
    Refused(String),
}

impl std::fmt::Display for NotIn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for NotIn {}

/// Answers a call (CALLS.md): the join for the caller's room. For an end-to-end encrypted room the first
/// answer brings its salt and rounds, then the proof and key are derived here from `password` and the call
/// is answered again with the proof; the password itself is never sent. Errors: NotIn, or the network's.
pub async fn prepare_answer(site: &api::Site, who: &api::Who, call: &str, password: &str, device: &str) -> Result<Prepared> {
    let (salt, iter) = match site.answer(who, call, device, None).await? {
        api::Answered::In(join) => return Ok(Prepared { join, key: None, key_ms: None, rounds: 0 }),
        api::Answered::NeedsPassword { salt, iter } => (salt, iter),
        api::Answered::Over(state) => return Err(NotIn::Over(state).into()),
        api::Answered::Refused(_, code) => return Err(NotIn::Refused(code).into()),
    };
    if password.is_empty() {
        return Err(NotIn::NeedsPassword.into());
    }
    if !keys::acceptable(&salt, iter) {
        bail!("the site sent key settings this client does not accept");
    }
    let t = Instant::now();
    let pw = password.to_string();
    let k = tokio::task::spawn_blocking(move || keys::derive(&pw, &salt, iter)).await?;
    let key_ms = Some(t.elapsed().as_millis());
    match site.answer(who, call, device, Some(&k.auth)).await? {
        api::Answered::In(join) => Ok(Prepared { join, key: Some(k.key), key_ms, rounds: iter }),
        api::Answered::Over(state) => Err(NotIn::Over(state).into()),
        api::Answered::NeedsPassword { .. } => Err(NotIn::Refused("auth".into()).into()),
        api::Answered::Refused(_, code) => Err(NotIn::Refused(code).into()),
    }
}

/// The frame encryption, as the page (livekit-client's ExternalE2EEKeyProvider with setKey) and the
/// Android app set it: one shared key, no ratcheting, a key that fails is never thrown away, the
/// SDKs' salt, PBKDF2 from the key string to the AES key.
pub fn e2ee(key: String) -> E2eeOptions {
    let provider = KeyProvider::with_shared_key(
        KeyProviderOptions {
            ratchet_window_size: 0,
            ratchet_salt: b"LKFrameEncryptionKey".to_vec(),
            failure_tolerance: -1,
            key_ring_size: 16,
            key_derivation_algorithm: KeyDerivationAlgorithm::PBKDF2,
        },
        key.into_bytes(),
    );
    E2eeOptions { encryption_type: EncryptionType::Gcm, key_provider: provider }
}

/// How the microphone is published: Opus at the given bitrate. DTX (no packets while silent) as join.php
/// says (`Join::dtx`: on when the site does not say). RED (a backup copy of the previous packet) as join.php
/// says, but never with encryption: the media server cannot read encrypted RED blocks; the page and the
/// Android app leave it off there too.
///
/// Where RED would be used but the room is encrypted, Opus protects itself instead (`loss_floor`):
/// call that before publishing.
pub fn publish_options(dtx: bool, red_allowed: bool, encrypted: bool, bitrate: u64) -> TrackPublishOptions {
    let mut po = TrackPublishOptions::default();
    po.source = TrackSource::Microphone;
    po.dtx = dtx;
    po.red = red_allowed && !encrypted;
    po.audio_encoding = Some(AudioEncoding { max_bitrate: bitrate });
    po
}

extern "C" {
    // vendor/webrtc-sys/src/voiceroom_hooks.cpp
    fn voiceroom_set_min_expected_loss(percent: i32);
    fn voiceroom_expected_loss() -> i32;
}

/// The share of packets Opus is told to expect lost in an encrypted room on a media server reached
/// over UDP, in percent. Measured on the bench (windows-rust/RESULT.md, "Lost packets"): with one packet
/// in ten lost on the way to the listener, 2.2 % of the sound has to be made up instead of 9.9 %, at
/// the same bitrate (RED in a room that is not encrypted: 0.9 %, at 1.6 times the bitrate). 5 and 20
/// measured the same within the run-to-run spread; 10 is in the middle of what the copy costs the
/// first one in quality.
pub const LOSS_FLOOR: i32 = 10;

/// Opus's own protection against lost packets, for the microphone published next: a second, smaller
/// copy of each 20 ms rides in the packet after it, so a single lost packet can be made up. Left to
/// itself the encoder does that only when the media server reports loss on the way up to it; of loss on
/// the way down to a listener it never hears. So where RED is not there to cover that (join.php allows
/// RED, which says the media server is reached over UDP, but the room is encrypted), the encoder is told
/// to expect `LOSS_FLOOR` percent whatever is reported. Everywhere else it is left as WebRTC has it:
/// over TCP nothing is lost, and with RED the copy would be sent twice.
/// Returns the percent set (0: left alone). VOICEROOM_LOSS_FLOOR=n sets n everywhere (bench tests).
pub fn loss_floor(red_allowed: bool, encrypted: bool) -> i32 {
    let forced = std::env::var("VOICEROOM_LOSS_FLOOR").ok().and_then(|v| v.parse::<i32>().ok());
    let percent = forced.unwrap_or(if red_allowed && encrypted { LOSS_FLOOR } else { 0 }).clamp(0, 20);
    unsafe { voiceroom_set_min_expected_loss(percent) };
    percent
}

/// What the Opus encoder of the published microphone was last told to expect, in percent (None: it is
/// left as WebRTC has it, or none was made yet).
pub fn expected_loss() -> Option<i32> {
    let p = unsafe { voiceroom_expected_loss() };
    (p >= 0).then_some(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publish_options_take_dtx_and_red_as_told() {
        let po = publish_options(false, true, false, 48_000);
        assert!(!po.dtx, "the site said no DTX");
        assert!(po.red);
        assert_eq!(po.source, TrackSource::Microphone);
        assert_eq!(po.audio_encoding.map(|a| a.max_bitrate), Some(48_000));
        let po = publish_options(true, true, true, 32_000);
        assert!(po.dtx);
        assert!(!po.red, "never RED with encryption");
    }
}
