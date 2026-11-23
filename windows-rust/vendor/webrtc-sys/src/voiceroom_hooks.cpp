// See include/livekit/voiceroom_hooks.h.
#include "livekit/voiceroom_hooks.h"

#include <algorithm>
#include <cstring>
#include <utility>
#include <vector>

#include "api/media_types.h"
#include "api/rtp_parameters.h"
#include "api/rtp_sender_interface.h"
#include "modules/audio_processing/audio_buffer.h"
#include "rtc_base/synchronization/mutex.h"

namespace {

std::atomic<voiceroom_frame_hook> g_capture_hook{nullptr};
std::atomic<voiceroom_frame_hook> g_render_hook{nullptr};

class HookProcessing : public webrtc::CustomProcessing {
 public:
  HookProcessing(std::atomic<voiceroom_frame_hook>* hook, bool may_change)
      : hook_(hook), may_change_(may_change) {}

  void Initialize(int sample_rate_hz, int /* num_channels */) override {
    sample_rate_hz_ = sample_rate_hz;
  }

  void Process(webrtc::AudioBuffer* audio) override {
    voiceroom_frame_hook hook = hook_->load(std::memory_order_acquire);
    if (!hook || !audio || audio->num_channels() == 0 || audio->num_frames() == 0) {
      return;
    }
    float* const* ch = audio->channels();
    hook(ch[0], audio->num_frames(), sample_rate_hz_);
    if (may_change_) {
      // a microphone with more than one channel: all of them carry the filtered first one
      for (size_t c = 1; c < audio->num_channels(); ++c) {
        std::memcpy(ch[c], ch[0], audio->num_frames() * sizeof(float));
      }
    }
  }

  std::string ToString() const override { return "voiceroom hook"; }

  void SetRuntimeSetting(webrtc::AudioProcessing::RuntimeSetting /* setting */) override {}

 private:
  std::atomic<voiceroom_frame_hook>* const hook_;
  const bool may_change_;
  int sample_rate_hz_ = 48000;
};

webrtc::Mutex g_volume_mutex;
double g_playout_volume = 1.0;
std::vector<std::pair<webrtc::AudioTrackInterface*, webrtc::Thread*>> g_tracks;

// On the signaling thread, where WebRTC wants its sources touched. The task holds the track.
void apply_volume(webrtc::AudioTrackInterface* track, webrtc::Thread* thread, double gain) {
  if (!track || !thread) {
    return;
  }
  webrtc::scoped_refptr<webrtc::AudioTrackInterface> held(track);
  thread->PostTask([held, gain] {
    webrtc::AudioSourceInterface* source = held->GetSource();
    if (source && source->remote()) {
      source->SetVolume(gain);
    }
  });
}

webrtc::Mutex g_peers_mutex;
std::vector<webrtc::PeerConnectionInterface*> g_peers;

}  // namespace

namespace livekit_ffi {

void voiceroom_peer_added(webrtc::PeerConnectionInterface* peer) {
  if (!peer) {
    return;
  }
  webrtc::MutexLock lock(&g_peers_mutex);
  g_peers.push_back(peer);
}

void voiceroom_peer_removed(webrtc::PeerConnectionInterface* peer) {
  webrtc::MutexLock lock(&g_peers_mutex);
  g_peers.erase(std::remove(g_peers.begin(), g_peers.end(), peer), g_peers.end());
}

std::unique_ptr<webrtc::CustomProcessing> voiceroom_capture_processing() {
  return std::make_unique<HookProcessing>(&g_capture_hook, true);
}

std::unique_ptr<webrtc::CustomProcessing> voiceroom_render_processing() {
  return std::make_unique<HookProcessing>(&g_render_hook, false);
}

void voiceroom_track_added(webrtc::AudioTrackInterface* track, webrtc::Thread* signaling_thread) {
  double gain;
  {
    webrtc::MutexLock lock(&g_volume_mutex);
    g_tracks.emplace_back(track, signaling_thread);
    gain = g_playout_volume;
  }
  if (gain != 1.0) {
    apply_volume(track, signaling_thread, gain);
  }
}

void voiceroom_track_removed(webrtc::AudioTrackInterface* track) {
  webrtc::MutexLock lock(&g_volume_mutex);
  g_tracks.erase(std::remove_if(g_tracks.begin(), g_tracks.end(),
                                [track](const auto& e) { return e.first == track; }),
                 g_tracks.end());
}

}  // namespace livekit_ffi

extern "C" void voiceroom_set_capture_hook(voiceroom_frame_hook hook) {
  g_capture_hook.store(hook, std::memory_order_release);
}

extern "C" void voiceroom_set_render_hook(voiceroom_frame_hook hook) {
  g_render_hook.store(hook, std::memory_order_release);
}

extern "C" void voiceroom_set_playout_volume(double gain) {
  gain = std::min(10.0, std::max(0.0, gain));
  webrtc::MutexLock lock(&g_volume_mutex);
  g_playout_volume = gain;
  for (const auto& e : g_tracks) {
    apply_volume(e.first, e.second, gain);
  }
}

extern "C" int voiceroom_set_send_bitrate(int bits_per_second) {
  if (bits_per_second <= 0) {
    return 0;
  }
  // The connections are held while they are asked, outside the lock: asking one waits for WebRTC's
  // signaling thread, and that thread may be the one that is just letting a connection go.
  std::vector<webrtc::scoped_refptr<webrtc::PeerConnectionInterface>> peers;
  {
    webrtc::MutexLock lock(&g_peers_mutex);
    for (webrtc::PeerConnectionInterface* peer : g_peers) {
      peers.emplace_back(peer);
    }
  }
  int took = 0;
  for (const auto& peer : peers) {
    for (const auto& sender : peer->GetSenders()) {
      if (!sender || sender->media_type() != webrtc::MediaType::AUDIO || !sender->track()) {
        continue;
      }
      webrtc::RtpParameters parameters = sender->GetParameters();
      if (parameters.encodings.empty()) {
        continue;
      }
      if (parameters.encodings[0].max_bitrate_bps == bits_per_second) {
        ++took;
        continue;
      }
      parameters.encodings[0].max_bitrate_bps = bits_per_second;
      if (sender->SetParameters(parameters).ok()) {
        ++took;
      }
    }
  }
  return took;
}
