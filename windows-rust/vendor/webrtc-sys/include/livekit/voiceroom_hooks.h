// Voice Room's additions to LiveKit's glue code (the only changes to this copy of webrtc-sys, see
// ../../VENDOR.md): two places where the app gets at the sound WebRTC handles by itself.
//
//  - capture hook: the microphone's sound after WebRTC's own echo cancellation, noise suppression and
//    gain control, just before it is encoded and sent. The app may change it in place (the "Strong"
//    noise filter) and may look at it (the ring around your own avatar).
//  - render hook: what is about to be played, all voices mixed, with the volume applied. Look only.
//  - playout volume: how loud everyone else is on this device, 0 to 10 (1 = as it arrives).
//  - send bitrate: the most the microphone may be sent at, changed while it is being sent (what a web
//    page does with RTCRtpSender.setParameters; LiveKit's Rust layer sets it only when publishing).
//
// Plain C functions on purpose: the app declares them itself, nothing in LiveKit's Rust layer changes.
#pragma once

#include <atomic>
#include <cstddef>
#include <memory>
#include <string>

#include "api/audio/audio_processing.h"
#include "api/media_stream_interface.h"
#include "api/peer_connection_interface.h"
#include "rtc_base/thread.h"

extern "C" {
// samples: one channel, 10 ms, as float in the range of 16-bit numbers
typedef void (*voiceroom_frame_hook)(float* samples, size_t frames, int sample_rate_hz);
void voiceroom_set_capture_hook(voiceroom_frame_hook hook);
void voiceroom_set_render_hook(voiceroom_frame_hook hook);
void voiceroom_set_playout_volume(double gain);
// bits per second for every audio track being sent; returns how many senders took it (0: none is sent yet)
int voiceroom_set_send_bitrate(int bits_per_second);
}

namespace livekit_ffi {

// What WebRTC's audio processing calls: hands the first channel to the hook, if one is set.
std::unique_ptr<webrtc::CustomProcessing> voiceroom_capture_processing();
std::unique_ptr<webrtc::CustomProcessing> voiceroom_render_processing();

// Every audio track wrapper tells these when it comes and goes; remote ones get the playout volume.
void voiceroom_track_added(webrtc::AudioTrackInterface* track, webrtc::Thread* signaling_thread);
void voiceroom_track_removed(webrtc::AudioTrackInterface* track);

// Every peer connection tells these when it comes and goes: the microphone's sender is found through them.
void voiceroom_peer_added(webrtc::PeerConnectionInterface* peer);
void voiceroom_peer_removed(webrtc::PeerConnectionInterface* peer);

}  // namespace livekit_ffi
