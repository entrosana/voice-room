// See include/livekit/voiceroom_hooks.h.
#include "livekit/voiceroom_hooks.h"

#include <algorithm>
#include <cstring>
#include <utility>
#include <vector>

#include "api/audio/builtin_audio_processing_builder.h"
#include "api/environment/environment.h"
#include "api/media_types.h"
#include "api/rtp_parameters.h"
#include "api/rtp_sender_interface.h"
#include "modules/audio_processing/audio_buffer.h"
#include "rtc_base/synchronization/mutex.h"

namespace {

std::atomic<voiceroom_frame_hook> g_capture_hook{nullptr};
std::atomic<voiceroom_playout_hook> g_playout_hook{nullptr};

class CaptureProcessing : public webrtc::CustomProcessing {
 public:
  void Initialize(int sample_rate_hz, int /* num_channels */) override {
    sample_rate_hz_ = sample_rate_hz;
  }

  void Process(webrtc::AudioBuffer* audio) override {
    voiceroom_frame_hook hook = g_capture_hook.load(std::memory_order_acquire);
    if (!hook || !audio || audio->num_channels() == 0 || audio->num_frames() == 0) {
      return;
    }
    float* const* ch = audio->channels();
    hook(ch[0], audio->num_frames(), sample_rate_hz_);
    // a microphone with more than one channel: all of them carry the filtered first one
    for (size_t c = 1; c < audio->num_channels(); ++c) {
      std::memcpy(ch[c], ch[0], audio->num_frames() * sizeof(float));
    }
  }

  std::string ToString() const override { return "voiceroom capture hook"; }

  void SetRuntimeSetting(webrtc::AudioProcessing::RuntimeSetting /* setting */) override {}

 private:
  int sample_rate_hz_ = 48000;
};

// WebRTC's render pre-processing: the mix that is about to be played, before the echo canceller takes it
// as its reference. With this processing in place WebRTC writes the processed sound back into what plays
// (AudioProcessingImpl::ProcessReverseStream copies it out whenever a render pre-processor is set). It
// works at the echo canceller's rate (the microphone's, at most 32 kHz in this WebRTC, 16 kHz before any
// microphone) and keeps the render channels (multi_channel_render is on by default here).
class PlayoutProcessing : public webrtc::CustomProcessing {
 public:
  void Initialize(int sample_rate_hz, int /* num_channels */) override {
    sample_rate_hz_ = sample_rate_hz;
  }

  void Process(webrtc::AudioBuffer* audio) override {
    voiceroom_playout_hook hook = g_playout_hook.load(std::memory_order_acquire);
    if (!hook || !audio || audio->num_channels() == 0 || audio->num_frames() == 0) {
      return;
    }
    hook(audio->channels(), audio->num_channels(), audio->num_frames(), sample_rate_hz_);
  }

  std::string ToString() const override { return "voiceroom playout hook"; }

  void SetRuntimeSetting(webrtc::AudioProcessing::RuntimeSetting /* setting */) override {}

 private:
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

// The microphone's processing. A browser gives the web app WebRTC's second gain control (adaptive: it
// follows the voice and adds up to 50 dB, so a quiet microphone ends as loud as a strong one), the noise
// filter at "high" when the page asks for one, the echo canceller and the high-pass filter. LiveKit's
// device track goes through WebRTC's voice engine instead, which switches the first gain control on in
// its "adaptive analog" way: that one wants to turn the system's microphone slider, which nothing
// outside a browser does for it, so all it adds is its compressor's fixed gain. Measured on the bench
// with the same recording as microphone, 30 dB quieter than recorded: the page's own ring stood at 0.40
// as before, the app's at 0.13 (test/ownring.sh). Owner, 2026-11-23: «the web still reacts way stronger
// on the sound. its should react the same».
std::atomic<bool> g_noise_suppression{true};
webrtc::Mutex g_apm_mutex;
webrtc::scoped_refptr<webrtc::AudioProcessing> g_apm;

// Returns true when the settings had to be changed.
bool as_a_browser(webrtc::AudioProcessing* apm) {
  using Config = webrtc::AudioProcessing::Config;
  const Config now = apm->GetConfig();
  Config want = now;
  want.echo_canceller.enabled = true;
  want.high_pass_filter.enabled = true;
  want.gain_controller1.enabled = false;
  want.gain_controller2.enabled = true;
  want.gain_controller2.adaptive_digital.enabled = true;  // with WebRTC's own numbers, as a browser
  want.gain_controller2.input_volume_controller.enabled = false;  // nothing here can turn the system's slider
  want.noise_suppression.enabled = g_noise_suppression.load(std::memory_order_acquire);
  want.noise_suppression.level = Config::NoiseSuppression::kHigh;
  const bool same = now.echo_canceller.enabled == want.echo_canceller.enabled &&
                    now.high_pass_filter.enabled == want.high_pass_filter.enabled &&
                    now.gain_controller1.enabled == want.gain_controller1.enabled &&
                    now.gain_controller2 == want.gain_controller2 &&
                    now.noise_suppression.enabled == want.noise_suppression.enabled &&
                    now.noise_suppression.level == want.noise_suppression.level;
  if (same) {
    return false;
  }
  apm->ApplyConfig(want);
  return true;
}

class ApmBuilder : public webrtc::AudioProcessingBuilderInterface {
 public:
  ApmBuilder() {
    builtin_.SetCapturePostProcessing(livekit_ffi::voiceroom_capture_processing());
    builtin_.SetRenderPreProcessing(livekit_ffi::voiceroom_playout_processing());
  }

  absl_nullable webrtc::scoped_refptr<webrtc::AudioProcessing> Build(
      const webrtc::Environment& env) override {
    webrtc::scoped_refptr<webrtc::AudioProcessing> apm = builtin_.Build(env);
    if (apm) {
      as_a_browser(apm.get());
      webrtc::MutexLock lock(&g_apm_mutex);
      g_apm = apm;
    }
    return apm;
  }

 private:
  webrtc::BuiltinAudioProcessingBuilder builtin_;
};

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
  return std::make_unique<CaptureProcessing>();
}

std::unique_ptr<webrtc::CustomProcessing> voiceroom_playout_processing() {
  return std::make_unique<PlayoutProcessing>();
}

std::unique_ptr<webrtc::AudioProcessingBuilderInterface> voiceroom_apm_builder() {
  return std::make_unique<ApmBuilder>();
}

webrtc::AudioOptions voiceroom_audio_options() {
  webrtc::AudioOptions options;
  options.echo_cancellation = true;
  options.auto_gain_control = false;  // the voice engine's would be the first gain control: see above
  options.noise_suppression = g_noise_suppression.load(std::memory_order_acquire);
  options.highpass_filter = true;
  return options;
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

extern "C" void voiceroom_set_playout_hook(voiceroom_playout_hook hook) {
  g_playout_hook.store(hook, std::memory_order_release);
}

extern "C" void voiceroom_set_playout_volume(double gain) {
  // Above 1 WebRTC multiplies each voice and saturates at full scale before the mix
  // (AudioFrameOperations::ScaleWithSat), which cut loud syllables flat up to 0.6.9: louder than 1 is
  // the playout hook's job, which has a limiter.
  gain = std::min(1.0, std::max(0.0, gain));
  webrtc::MutexLock lock(&g_volume_mutex);
  g_playout_volume = gain;
  for (const auto& e : g_tracks) {
    apply_volume(e.first, e.second, gain);
  }
}

extern "C" int voiceroom_keep_capture_config(void) {
  webrtc::scoped_refptr<webrtc::AudioProcessing> apm;
  {
    webrtc::MutexLock lock(&g_apm_mutex);
    apm = g_apm;
  }
  return apm && as_a_browser(apm.get()) ? 1 : 0;
}

extern "C" int voiceroom_set_noise_suppression(int on) {
  g_noise_suppression.store(on != 0, std::memory_order_release);
  return voiceroom_keep_capture_config();
}

extern "C" int voiceroom_capture_config(void) {
  webrtc::scoped_refptr<webrtc::AudioProcessing> apm;
  {
    webrtc::MutexLock lock(&g_apm_mutex);
    apm = g_apm;
  }
  if (!apm) {
    return -1;
  }
  const webrtc::AudioProcessing::Config c = apm->GetConfig();
  return (c.gain_controller2.enabled && c.gain_controller2.adaptive_digital.enabled ? 1 : 0) |
         (c.gain_controller1.enabled ? 2 : 0) | (c.noise_suppression.enabled ? 4 : 0) |
         (c.echo_canceller.enabled ? 8 : 0) | (c.high_pass_filter.enabled ? 16 : 0);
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
