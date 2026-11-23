# vendor/webrtc-sys: LiveKit's glue code, with Voice Room's three additions

`vendor/webrtc-sys` is the crate `webrtc-sys` 0.3.54 as published (Apache-2.0, LiveKit), taken from the
cargo registry on 2026-11-23, plus the changes below. `Cargo.toml` points cargo at it (`[patch.crates-io]`).
Nothing in LiveKit's Rust crates (`libwebrtc`, `livekit`) is changed.

Why: WebRTC captures the microphone and plays the others by itself, and LiveKit's Rust layer gives an app no
way to touch that sound. The web app has three things that need it: the "Strong" noise filter (RNNoise on what
is sent), the volume slider (up to twice as loud), and the ring around your own avatar moving with your own
microphone's real sound.

What was added (search for "Voice Room" in the files):

- `include/livekit/voiceroom_hooks.h`, `src/voiceroom_hooks.cpp` (new): three plain C functions.
  `voiceroom_set_capture_hook`: called with the microphone's sound, 10 ms at a time, after WebRTC's echo
  cancellation, noise suppression and gain control and before encoding; the app may change it in place.
  `voiceroom_set_render_hook`: called with what is about to be played (look only).
  `voiceroom_set_playout_volume`: 0 to 10, applied to every remote audio track (`AudioSourceInterface::SetVolume`).
- `src/peer_connection_factory.cpp`: the audio processing is built with those two hooks
  (`SetCapturePostProcessing`, `SetRenderPreProcessing`).
- `src/apm.cpp`: the stand-alone audio processing gets the capture hook too, so the filter can be tested
  without a sound device.
- `src/audio_track.cpp`: every audio track wrapper registers itself for the playout volume.
- `build.rs`: the new .cpp file is compiled.

To move to a newer `webrtc-sys`: copy the new crate here and make the same five changes
(`diff -ru <registry copy> vendor/webrtc-sys` shows them).
