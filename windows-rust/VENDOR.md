# vendor/webrtc-sys: LiveKit's glue code, with Voice Room's additions

`vendor/webrtc-sys` is the crate `webrtc-sys` 0.3.54 as published (Apache-2.0, LiveKit), taken from the
cargo registry on 2026-11-23, plus the changes below. `Cargo.toml` points cargo at it (`[patch.crates-io]`).
Nothing in LiveKit's Rust crates (`libwebrtc`, `livekit`) is changed.

Why: WebRTC captures the microphone and plays the others by itself, and LiveKit's Rust layer gives an app no
way to touch that sound. The web app has four things that need it: the "Strong" noise filter (RNNoise on what
is sent), the volume slider (up to twice as loud), the ring around your own avatar moving with your own
microphone's real sound, and the mic quality that changes during a call.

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
- `src/adm_proxy.cpp` (since 0.4.1): the sound device's own echo canceller, gain control and noise filter are
  never offered to WebRTC (`BuiltInAECIsAvailable` and its two siblings answer no; switching one on is refused).
  WebRTC's voice engine takes a device's echo canceller whenever one is offered and turns its own off; on
  Windows that is the Voice Capture DSP, which records at 16 kHz mono. 0.4.0 on the owner's laptop therefore
  sent 16 kHz, and the capture hook above got 16 kHz pieces it did not take: no ring from the own microphone,
  no birds for the own whistle, Strong not applied. A browser never uses that DSP: with this change the app
  records as the web app's browser does, at the microphone's own rate, with WebRTC's own echo canceller.

- `voiceroom_set_send_bitrate` in the hooks' two files, and `src/peer_connection.cpp` (since 0.4.1): the most
  the microphone may be sent at, changed while it is being sent (what the page does with its sender's
  `setParameters`). LiveKit's Rust layer sets the bitrate only when a track is published and hands out no
  sender. Every peer connection registers itself with the hooks; the call goes through them to each audio
  sender's first encoding. With it the mic quality counts at once, and steps down while the media server
  rates the connection weak, as on the page.

To move to a newer `webrtc-sys`: copy the new crate here and make the same seven changes
(`diff -ru <registry copy> vendor/webrtc-sys` shows them).
