# Two packages kept in `vendor/`, each with Voice Room's changes

`Cargo.toml` points cargo at both (`[patch.crates-io]`). Everything else comes from the cargo registry as
published.

## vendor/webrtc-sys: LiveKit's glue code, with Voice Room's additions

`vendor/webrtc-sys` is the crate `webrtc-sys` 0.3.54 as published (Apache-2.0, LiveKit), taken from the
cargo registry on 2026-11-23, plus the changes below. `Cargo.toml` points cargo at it (`[patch.crates-io]`).
Nothing in LiveKit's Rust crates (`libwebrtc`, `livekit`) is changed.

Why: WebRTC captures the microphone and plays the others by itself, and LiveKit's Rust layer gives an app no
way to touch that sound. The web app has four things that need it: the "Strong" noise filter (RNNoise on what
is sent), the volume slider (up to twice as loud), the ring around your own avatar moving with your own
microphone's real sound, and the mic quality that changes during a call.

What was added (search for "Voice Room" in the files):

- `include/livekit/voiceroom_hooks.h`, `src/voiceroom_hooks.cpp` (new): plain C functions, at first three.
  `voiceroom_set_capture_hook`: called with the microphone's sound, 10 ms at a time, after WebRTC's echo
  cancellation, noise suppression and gain control and before encoding; the app may change it in place.
  `voiceroom_set_render_hook`: called with what is about to be played (look only). Since 0.6.10
  `voiceroom_set_playout_hook` instead: every channel of what is about to be played, and the app changes it
  in place (the volume above 50 % and a limiter, `src/app/limiter.rs`). It is WebRTC's render
  pre-processing, so the echo canceller takes what comes out as its reference, and WebRTC writes it back
  into what plays.
  `voiceroom_set_playout_volume`: applied to every remote audio track (`AudioSourceInterface::SetVolume`):
  0 to 10 until 0.6.9, 0 to 1 since 0.6.10. Above 1 WebRTC multiplies each voice and saturates at full
  scale before the mix (`AudioFrameOperations::ScaleWithSat`), which cut loud syllables flat.
- `src/peer_connection_factory.cpp`: the audio processing is built with those two hooks
  (`SetCapturePostProcessing`, `SetRenderPreProcessing`).
- `src/apm.cpp`: the stand-alone audio processing gets the capture hook too, so the filter can be tested
  without a sound device; since 0.6.10 the playout hook as well (`process_reverse_stream`).
- `src/audio_track.cpp`: every audio track wrapper registers itself for the playout volume.
- `build.rs`: the new .cpp file is compiled.
- `src/adm_proxy.cpp` (since 0.5.0): the sound device's own echo canceller, gain control and noise filter are
  never offered to WebRTC (`BuiltInAECIsAvailable` and its two siblings answer no; switching one on is refused).
  WebRTC's voice engine takes a device's echo canceller whenever one is offered and turns its own off; on
  Windows that is the Voice Capture DSP, which records at 16 kHz mono. 0.4.0 on the owner's laptop therefore
  sent 16 kHz, and the capture hook above got 16 kHz pieces it did not take: no ring from the own microphone,
  no birds for the own whistle, Strong not applied. A browser never uses that DSP: with this change the app
  records as the web app's browser does, at the microphone's own rate, with WebRTC's own echo canceller.

- `voiceroom_set_send_bitrate` in the hooks' two files, and `src/peer_connection.cpp` (since 0.5.0): the most
  the microphone may be sent at, changed while it is being sent (what the page does with its sender's
  `setParameters`). LiveKit's Rust layer sets the bitrate only when a track is published and hands out no
  sender. Every peer connection registers itself with the hooks; the call goes through them to each audio
  sender's first encoding. With it the mic quality counts at once, and steps down while the media server
  rates the connection weak, as on the page.

- The microphone's processing as a browser has it (since 0.5.1), in the hooks' two files and
  `src/peer_connection_factory.cpp`. Two things LiveKit's device track does not do as a browser does:
  - Gain control. LiveKit asks WebRTC's voice engine for it, and on a computer that engine switches on
    WebRTC's first gain control in its "adaptive analog" way, which wants to turn the system's microphone
    slider. Outside a browser nothing turns it, so what is left is that control's fixed compressor gain. A
    browser gives a page WebRTC's second gain control, the adaptive digital one, which follows the voice and
    adds up to 50 dB. Now `voiceroom_apm_builder()` builds the audio processing (with the two hooks) and sets
    it up as a browser's: second gain control on with WebRTC's own numbers, first one off, noise filter at
    "high", echo canceller, high-pass. `create_device_audio_track` takes its options from
    `voiceroom_audio_options()`: no gain control from the voice engine.
  - The noise filter's switch. LiveKit's `set_noise_suppression` and `configure_audio_processing` only reach
    a device's built-in effects, which a computer has none of: WebRTC's own filter stayed on whatever was
    asked. `voiceroom_set_noise_suppression` switches it in the audio processing itself.
  The voice engine applies its own settings again whenever a track is attached or unmuted, so
  `voiceroom_keep_capture_config` puts the browser's back when they differ (the app calls it a few times a
  second during a call), and `voiceroom_capture_config` reports them for the log.
  Measured on the bench (`test/ownring.sh`): the same recording as the microphone of a browser with the
  page and of the app, as recorded, 15 dB and 30 dB quieter. The page's own ring stood at 0.39, 0.39, 0.39;
  the app's at 0.48, 0.31, 0.13 before and at 0.40, 0.40, 0.39 after.

- The microphone raw on Windows, as Chrome records it (since 0.5.2): `include/livekit/voiceroom_raw_mic.h`,
  `src/voiceroom_raw_mic.cpp` (new), `include/livekit/adm_proxy.h`, `src/adm_proxy.cpp`, `build.rs`.
  WebRTC's Windows audio module (`audio_device_core_win.cc`) opens the microphone without client properties,
  so Windows puts the device's own effects on the sound first ("audio enhancements"; on the owner's laptop,
  an Intel Smart Sound microphone array, a noise filter that took every whistle out: no birds in 0.5.0 and
  0.5.1, while the web app in Chrome had them). Chrome opens it with `IAudioClient2::SetClientProperties`
  (`AudioCategory_Communications`, `AUDCLNT_STREAMOPTIONS_RAW`) whenever the device reports
  `System.Devices.AudioDevice.RawProcessingSupported` (`media/audio/win/audio_low_latency_input_win.cc`);
  WebRTC's newer Windows module sets the category but has the raw option commented out. Confirmed on his
  laptop 2026-11-23: with Windows' "audio enhancements" switched off for the microphone, 0.5.1 had birds.
  `RawMic` does what Chrome does, on a thread of its own: the device the audio module would open (the same
  index over the active capture devices, or Windows' default), raw processing checked, the client
  properties set, 48 kHz mono 16 bit converted by Windows (`AUTOCONVERTPCM`), and every 10 ms
  `AudioTransport::RecordedDataIsAvailable` with the piece's waiting time plus the loudspeaker's delay, the
  call WebRTC's own module makes. So WebRTC's echo canceller, gain control and noise filter, and the capture
  hook, work on it unchanged. The proxy's InitRecording/StartRecording/StopRecording/Recording use it when
  it opens and the platform ADM otherwise; playout stays with the platform ADM. No raw mode, or any step
  failing, means the old way (state for the app's log: `voiceroom_raw_mic_state`/`_detail`). On other
  systems it never opens.

- A floor under the loss the Opus encoder expects (since 0.7.0): `voiceroom_set_min_expected_loss` and
  `voiceroom_expected_loss` in the hooks' two files, and one line in `src/peer_connection_factory.cpp`
  (WebRTC's own audio encoder factory is wrapped: `voiceroom_audio_encoder_factory`).
  Opus can put a second, smaller copy of each 20 ms into the packet after it, so a single lost packet can be
  made up from the next (its in-band FEC; "useinbandfec=1" is negotiated anyway). WebRTC's encoder adds it
  only while it is told of loss, and it is told only what the media server reports about the way *up* to it.
  Loss on the way down to a listener never reaches the talker's encoder. In a room that is not encrypted, RED
  covers that; in an encrypted one RED cannot be used. So the wrapped factory hands out, for Opus and only
  while a floor above 0 is set, an encoder that passes everything on to WebRTC's own and answers every
  report about loss with "at least the floor". The first thing the inner encoder hears is the floor itself,
  so it protects from its first packet (its average starts at the first value it is given). With the floor
  at 0, WebRTC's own encoder is handed out as it is. The app sets 10 % in an encrypted room on a media
  server reached over UDP and 0 everywhere else (`src/engine.rs` `loss_floor`).
  Measured on the bench (`test/lossrun.js`, a browser listening, the firewall dropping 10 % of the packets on
  their way to it): 9.9 % of the sound made up before, 2.2 % after, at the same bitrate; RED in a plain
  room: 0.9 % (`RESULT.md`, "0.7.0").

To move to a newer `webrtc-sys`: copy the new crate here and make the same ten changes
(`diff -ru <registry copy> vendor/webrtc-sys` shows them).

## vendor/epaint: egui's painter, with how it sets letters changed (since 0.5.0)

`vendor/epaint` is the crate `epaint` 0.31.1 as published (MIT or Apache-2.0, Emil Ernerfeldt and the egui
contributors), taken from the cargo registry on 2026-11-23, without its `benches/`, plus the changes below.
egui, eframe and the rest are not changed.

Why: the app is to look like the web page, and the page's letters are set by a browser. egui sets them more
coarsely, and the differences were measured against Chromium on the bench (`test/layout.sh`,
`test/paintcmp.py`): lines up to 4 px longer or shorter, letters fatter, later lines of a paragraph up to 2 px
too high.

What was changed (search for "Voice Room" in the files):

- `src/text/font.rs`, `src/text/fonts.rs`: a font size is used as asked for. egui rounded it to whole pixels
  ("to get even kerning"), so 12.8 px text was set at 13.1 or 12.4 px, 3 % off, and its lines as much longer or
  shorter. Sizes are kept apart to 1/64 of a pixel.
- `src/text/text_layout.rs`, `layout_section`: the place along the line is no longer rounded to a whole pixel
  after every letter (the rounding added up, up to half a pixel per letter).
- `src/text/font.rs` (`uv_rect_sub`, `allocate_glyph_at`), `src/text/text_layout.rs` (`tessellate_glyphs`): a
  letter is set to the quarter of a pixel, as a browser sets it: on the whole pixel below its place, with a
  picture of the letter drawn one, two or three quarters of a pixel further right (kept in the font atlas
  beside the plain one). With whole pixels only, the gaps between letters come out uneven.
- `src/text/text_layout.rs`, `halign_and_justify_row`: centred and right-aligned rows are not rounded to whole
  pixels either (the step above places them).
- `src/text/text_layout.rs`, `galley_from_rows`: a row is as high as its line-height says, to the fraction.
  Rows were rounded to whole pixels and stacked on the rounded sum: five lines of 20.44 px ended 2 px too high.
  (Where each line's letters go in their line box, by the browser's rule, is the app's own code:
  `baseline_px` in `src/app/widgets.rs`.)
- `src/image.rs`, `FontImage::srgba_pixels`: a letter's coverage becomes ink with the exponent 0.9, not 0.55
  (egui: "a magic constant, chosen by eye"). 0.55 turns a half-covered pixel into 68 % ink; with 0.9 light
  letters on the page's dark ground carry as much ink as Chromium's, measured on the same text.
- `src/tessellator.rs`: one number written as `2.0_f32` (the compiler warns about the plain `2.0` in a crate
  it builds from a folder).

To move to a newer `epaint`: check first whether it still needs them (egui 0.32 and later rework text), then
copy the new crate here and make the same changes; `test/layout.sh` and `test/paintcmp.py` say whether they hold.

