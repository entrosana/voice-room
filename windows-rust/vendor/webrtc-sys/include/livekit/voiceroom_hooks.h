// Voice Room's additions to LiveKit's glue code (the only changes to this copy of webrtc-sys, see
// ../../VENDOR.md): two places where the app gets at the sound WebRTC handles by itself.
//
//  - capture hook: the microphone's sound after WebRTC's own echo cancellation, noise suppression and
//    gain control, just before it is encoded and sent. The app may change it in place (the "Strong"
//    noise filter) and may look at it (the ring around your own avatar).
//  - playout hook (since 0.6.10; until 0.6.9 a "render hook" that could only look): what is about to be
//    played, all voices mixed, every channel. The app changes it in place: the volume above 50 % and a
//    limiter. WebRTC's echo canceller takes what comes out as its reference, and that is what plays.
//  - playout volume: how loud everyone else is on this device, 0 to 1 (1 = as it arrives). WebRTC's own
//    volume for a voice saturates at full scale, so anything louder is the playout hook's job.
//  - send bitrate: the most the microphone may be sent at, changed while it is being sent (what a web
//    page does with RTCRtpSender.setParameters; LiveKit's Rust layer sets it only when publishing).
//  - the microphone's processing as a browser has it: the gain control a browser uses (WebRTC's second
//    one, which brings a quiet microphone up by itself; LiveKit's device track asks for the first one,
//    which outside a browser adds a fixed 7 dB or so and no more), and WebRTC's own noise filter really
//    on or off (LiveKit's switch for it only reaches a phone's built-in one).
//  - expected loss: the least share of packets the Opus encoder is to expect lost. Above 0 it puts a
//    second, smaller copy of each 20 ms into the packet after it, so one lost packet can be made up
//    from the next. Left to itself, the encoder only does that when the media server tells it of loss
//    on the way up; of loss on the way down to a listener it hears nothing. Meant for rooms where the
//    other protection (RED) cannot be used: encrypted rooms on a media server reached over UDP.
//
// Plain C functions on purpose: the app declares them itself, nothing in LiveKit's Rust layer changes.
#pragma once

#include <atomic>
#include <cstddef>
#include <memory>
#include <string>

#include "api/audio/audio_processing.h"
#include "api/audio_codecs/audio_encoder_factory.h"
#include "api/audio_options.h"
#include "api/media_stream_interface.h"
#include "api/peer_connection_interface.h"
#include "rtc_base/thread.h"

extern "C" {
// samples: one channel, 10 ms, as float in the range of 16-bit numbers
typedef void (*voiceroom_frame_hook)(float* samples, size_t frames, int sample_rate_hz);
void voiceroom_set_capture_hook(voiceroom_frame_hook hook);
// channels: num_channels pointers to frames samples each (10 ms), as float in the range of 16-bit numbers
typedef void (*voiceroom_playout_hook)(float* const* channels, size_t num_channels, size_t frames,
                                       int sample_rate_hz);
void voiceroom_set_playout_hook(voiceroom_playout_hook hook);
// 0 to 1 (more is taken as 1), for every remote audio track, now and from now on
void voiceroom_set_playout_volume(double gain);
// bits per second for every audio track being sent; returns how many senders took it (0: none is sent yet)
int voiceroom_set_send_bitrate(int bits_per_second);
// WebRTC's own noise filter on (1) or off (0), now and for every microphone track made from now on.
// Returns 1 when the sound engine's settings had to be changed for it, 0 when not (or there is none yet).
int voiceroom_set_noise_suppression(int on);
// Brings the microphone's processing back to the browser's if WebRTC's voice engine has changed it (it
// sets its own whenever a track is attached, muted or unmuted). Returns 1 when it had to.
int voiceroom_keep_capture_config(void);
// What the microphone's processing is set to right now, for the log: bit 0 the browser's gain control,
// bit 1 the other gain control (must be off), bit 2 the noise filter, bit 3 the echo canceller,
// bit 4 the high-pass filter. -1: no sound engine yet.
int voiceroom_capture_config(void);
// The least loss the Opus encoder is to expect, in percent (0: as WebRTC has it; at most 20, more is
// cut to that). For encoders made from now on: set it before the microphone is published.
void voiceroom_set_min_expected_loss(int percent);
// What the newest Opus encoder was last told to expect, in percent of packets. -1: none made yet.
int voiceroom_expected_loss(void);
}

namespace livekit_ffi {

// What WebRTC's audio processing calls: the capture one hands the first channel to the capture hook,
// the playout one (its render pre-processing) every channel to the playout hook, if one is set.
std::unique_ptr<webrtc::CustomProcessing> voiceroom_capture_processing();
std::unique_ptr<webrtc::CustomProcessing> voiceroom_playout_processing();

// Builds WebRTC's audio processing with the two hooks in it and the browser's settings, and keeps hold
// of it so that those settings can be changed and kept during a call.
std::unique_ptr<webrtc::AudioProcessingBuilderInterface> voiceroom_apm_builder();
// What a microphone track asks of WebRTC's voice engine: its echo canceller, its noise filter as chosen,
// and not its gain control (the browser's one is switched on in the audio processing itself).
webrtc::AudioOptions voiceroom_audio_options();

// WebRTC's own audio encoders, with the Opus one never expecting less loss than
// voiceroom_set_min_expected_loss says.
webrtc::scoped_refptr<webrtc::AudioEncoderFactory> voiceroom_audio_encoder_factory(
    webrtc::scoped_refptr<webrtc::AudioEncoderFactory> builtin);

// Every audio track wrapper tells these when it comes and goes; remote ones get the playout volume.
void voiceroom_track_added(webrtc::AudioTrackInterface* track, webrtc::Thread* signaling_thread);
void voiceroom_track_removed(webrtc::AudioTrackInterface* track);

// Every peer connection tells these when it comes and goes: the microphone's sender is found through them.
void voiceroom_peer_added(webrtc::PeerConnectionInterface* peer);
void voiceroom_peer_removed(webrtc::PeerConnectionInterface* peer);

}  // namespace livekit_ffi
