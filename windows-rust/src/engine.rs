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

/// How the microphone is published: Opus with DTX at the given bitrate. RED (a backup copy of the
/// previous packet) as join.php says, but never with encryption: the media server cannot read
/// encrypted RED blocks; the page and the Android app leave it off there too.
pub fn publish_options(red_allowed: bool, encrypted: bool, bitrate: u64) -> TrackPublishOptions {
    let mut po = TrackPublishOptions::default();
    po.source = TrackSource::Microphone;
    po.dtx = true;
    po.red = red_allowed && !encrypted;
    po.audio_encoding = Some(AudioEncoding { max_bitrate: bitrate });
    po
}
