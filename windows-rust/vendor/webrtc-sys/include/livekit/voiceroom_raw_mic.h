/*
 * Voice Room (VENDOR.md): the microphone recorded "raw" on Windows, the way Chrome records it.
 *
 * WebRTC's Windows audio module opens the microphone the normal way, so Windows puts the device's own
 * effects on the sound first ("audio enhancements": on a laptop's microphone array often a noise filter
 * that takes a whistle out and flattens a voice). Chrome asks for the raw stream instead
 * (IAudioClient2::SetClientProperties with AudioCategory_Communications and AUDCLNT_STREAMOPTIONS_RAW)
 * whenever the device offers one (media/audio/win/audio_low_latency_input_win.cc). RawMic does the
 * same and hands the sound to WebRTC exactly where its own audio module would, so WebRTC's echo
 * canceller, gain control and noise filter work on it as in a browser. When a device has no raw mode,
 * or anything on the way fails, Open() says no and the caller records the old way.
 *
 * On other systems RawMic never opens: the old way, unchanged.
 */

#pragma once

#include <cstddef>
#include <cstdint>
#include <memory>
#include <optional>
#include <variant>

#include "api/audio/audio_device.h"
#include "api/audio/audio_device_defines.h"

extern "C" {
// What the latest recording did: 0 nothing yet (or not Windows), 1 raw: the device's own effects are
// skipped, 2 the normal way: this microphone offers no raw mode, 3 the normal way: raw was refused
// (voiceroom_raw_mic_detail says where), 4 raw recording stopped with an error.
int voiceroom_raw_mic_state(void);
// The detail for the state above, NUL-terminated and cut to len; returns its length.
size_t voiceroom_raw_mic_detail(char* buf, size_t len);
}

namespace voiceroom {

class RawMic {
 public:
  // The microphone as the audio module knows it: an index into the active capture devices, or one of
  // Windows' default devices.
  using Device =
      std::variant<uint16_t, webrtc::AudioDeviceModule::WindowsDeviceType>;

  RawMic();
  ~RawMic();
  RawMic(const RawMic&) = delete;
  RawMic& operator=(const RawMic&) = delete;

  // Opens the microphone raw on a thread of its own. True when it is ready to start; false, with
  // nothing left running, when the device has no raw mode or anything fails.
  bool Open(const std::optional<Device>& device,
            webrtc::AudioTransport* transport,
            uint16_t playout_delay_ms);
  // Starts recording after Open(). False when it could not start (then Stop() and record the old way).
  bool Start();
  // Stops and closes. Open() again for the next recording.
  void Stop();

  bool is_open() const;
  bool is_recording() const;

  void set_transport(webrtc::AudioTransport* transport);
  // The loudspeaker's delay, added to the microphone's own for the echo canceller.
  void set_playout_delay(uint16_t ms);

 private:
  struct Impl;
  std::unique_ptr<Impl> impl_;
};

}  // namespace voiceroom
