/*
 * Voice Room (VENDOR.md): the microphone recorded "raw" on Windows, the way Chrome records it.
 * See include/livekit/voiceroom_raw_mic.h for why.
 */

#if defined(_WIN32)
#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#include <audioclient.h>
#include <mmdeviceapi.h>
#include <propidl.h>
#include <wrl/client.h>
#endif

#include "livekit/voiceroom_raw_mic.h"

#include <algorithm>
#include <atomic>
#include <chrono>
#include <condition_variable>
#include <cstdio>
#include <cstring>
#include <mutex>
#include <string>
#include <thread>
#include <vector>

namespace {

std::atomic<int> g_state{0};
std::mutex g_detail_mutex;
std::string g_detail;

void Report(int state, const std::string& detail) {
  {
    std::lock_guard<std::mutex> lock(g_detail_mutex);
    g_detail = detail;
  }
  g_state.store(state);
}

}  // namespace

extern "C" int voiceroom_raw_mic_state(void) {
  return g_state.load();
}

extern "C" size_t voiceroom_raw_mic_detail(char* buf, size_t len) {
  std::lock_guard<std::mutex> lock(g_detail_mutex);
  if (buf == nullptr || len == 0) {
    return 0;
  }
  const size_t n = std::min(len - 1, g_detail.size());
  std::memcpy(buf, g_detail.data(), n);
  buf[n] = '\0';
  return n;
}

namespace voiceroom {

#if defined(_WIN32)

using Microsoft::WRL::ComPtr;

namespace {

// System.Devices.AudioDevice.RawProcessingSupported (propkey.h), written out so no GUID library is needed.
const PROPERTYKEY kRawProcessingSupported = {
    {0x8943B373, 0x388C, 0x4395, {0xB5, 0x57, 0xBC, 0x6D, 0xBA, 0xFF, 0xAF, 0xDB}},
    2};

constexpr int kRate = 48000;
constexpr size_t kPiece = kRate / 100;  // the 10 ms WebRTC takes at a time
constexpr int64_t kPiece100ns = 100000;  // 10 ms in 100 ns units

std::string Hr(const char* what, HRESULT hr) {
  char text[128];
  std::snprintf(text, sizeof(text), "%s: 0x%08lX", what, static_cast<unsigned long>(hr));
  return text;
}

// The performance counter in 100 ns units, as IAudioCaptureClient::GetBuffer gives a packet's time.
int64_t Now100ns() {
  LARGE_INTEGER freq, now;
  QueryPerformanceFrequency(&freq);
  QueryPerformanceCounter(&now);
  return static_cast<int64_t>(static_cast<double>(now.QuadPart) * 1e7 /
                              static_cast<double>(freq.QuadPart));
}

}  // namespace

struct RawMic::Impl {
  enum class Phase { kIdle, kOpening, kOpen, kRecording, kDone };

  std::thread thread;
  HANDLE start_event = nullptr;  // manual reset: Start()
  HANDLE stop_event = nullptr;   // manual reset: Stop()

  std::mutex m;
  std::condition_variable cv;
  Phase phase = Phase::kIdle;
  bool open_ok = false;

  std::atomic<webrtc::AudioTransport*> transport{nullptr};
  std::atomic<uint16_t> playout_delay{0};

  void SetPhase(Phase p) {
    {
      std::lock_guard<std::mutex> lock(m);
      phase = p;
    }
    cv.notify_all();
  }

  void Run(std::optional<Device> device);
  void Record(IAudioCaptureClient* capture, HANDLE ready);
  void CloseEvents() {
    if (start_event != nullptr) {
      CloseHandle(start_event);
      start_event = nullptr;
    }
    if (stop_event != nullptr) {
      CloseHandle(stop_event);
      stop_event = nullptr;
    }
  }
};

void RawMic::Impl::Run(std::optional<Device> device) {
  const HRESULT com = CoInitializeEx(nullptr, COINIT_MULTITHREADED);
  {
    ComPtr<IMMDeviceEnumerator> enumerator;
    ComPtr<IMMDevice> dev;
    ComPtr<IAudioClient> client;
    ComPtr<IAudioCaptureClient> capture;
    HANDLE ready = nullptr;
    bool opened = false;
    do {
      HRESULT hr = CoCreateInstance(__uuidof(MMDeviceEnumerator), nullptr, CLSCTX_ALL,
                                    IID_PPV_ARGS(&enumerator));
      if (FAILED(hr)) {
        Report(3, Hr("no device list", hr));
        break;
      }
      // The same microphone WebRTC's audio module would open: its index counts the active capture
      // devices in this order (audio_device_core_win.cc, _RefreshDeviceList).
      if (device.has_value() && std::holds_alternative<uint16_t>(*device)) {
        ComPtr<IMMDeviceCollection> all;
        hr = enumerator->EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE, &all);
        if (SUCCEEDED(hr)) {
          hr = all->Item(std::get<uint16_t>(*device), &dev);
        }
      } else {
        const bool comms =
            device.has_value() &&
            std::get<webrtc::AudioDeviceModule::WindowsDeviceType>(*device) ==
                webrtc::AudioDeviceModule::kDefaultCommunicationDevice;
        hr = enumerator->GetDefaultAudioEndpoint(eCapture, comms ? eCommunications : eConsole, &dev);
      }
      if (FAILED(hr) || !dev) {
        Report(3, Hr("the chosen microphone was not found", hr));
        break;
      }
      bool raw = false;
      ComPtr<IPropertyStore> props;
      if (SUCCEEDED(dev->OpenPropertyStore(STGM_READ, &props))) {
        PROPVARIANT value;
        PropVariantInit(&value);
        if (SUCCEEDED(props->GetValue(kRawProcessingSupported, &value)) && value.vt == VT_BOOL) {
          raw = value.boolVal != VARIANT_FALSE;
        }
        PropVariantClear(&value);
      }
      if (!raw) {
        Report(2, "this microphone offers no raw mode");
        break;
      }
      hr = dev->Activate(__uuidof(IAudioClient), CLSCTX_ALL, nullptr,
                         reinterpret_cast<void**>(client.GetAddressOf()));
      if (FAILED(hr)) {
        Report(3, Hr("Activate", hr));
        break;
      }
      ComPtr<IAudioClient2> client2;
      hr = client.As(&client2);
      if (FAILED(hr)) {
        Report(3, Hr("no IAudioClient2", hr));
        break;
      }
      // As Chrome: the communications category (Windows' policy for calls) with its processing turned
      // off by the raw option. Only a device's always-on processing stays.
      AudioClientProperties properties = {};
      properties.cbSize = sizeof(properties);
      properties.bIsOffload = FALSE;
      properties.eCategory = AudioCategory_Communications;
      properties.Options = AUDCLNT_STREAMOPTIONS_RAW;
      hr = client2->SetClientProperties(&properties);
      if (FAILED(hr)) {
        Report(3, Hr("SetClientProperties", hr));
        break;
      }
      // 48 kHz mono, 16 bit: Windows converts from whatever the device records at.
      WAVEFORMATEX format = {};
      format.wFormatTag = WAVE_FORMAT_PCM;
      format.nChannels = 1;
      format.nSamplesPerSec = kRate;
      format.wBitsPerSample = 16;
      format.nBlockAlign = 2;
      format.nAvgBytesPerSec = kRate * 2;
      format.cbSize = 0;
      hr = client->Initialize(AUDCLNT_SHAREMODE_SHARED,
                              AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_NOPERSIST |
                                  AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM |
                                  AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                              0, 0, &format, nullptr);
      if (FAILED(hr)) {
        Report(3, Hr("Initialize", hr));
        break;
      }
      ready = CreateEventW(nullptr, FALSE, FALSE, nullptr);
      if (ready == nullptr) {
        Report(3, "no event for the microphone");
        break;
      }
      hr = client->SetEventHandle(ready);
      if (FAILED(hr)) {
        Report(3, Hr("SetEventHandle", hr));
        break;
      }
      hr = client->GetService(IID_PPV_ARGS(&capture));
      if (FAILED(hr)) {
        Report(3, Hr("GetService", hr));
        break;
      }
      opened = true;
    } while (false);

    {
      std::lock_guard<std::mutex> lock(m);
      open_ok = opened;
      phase = opened ? Phase::kOpen : Phase::kDone;
    }
    cv.notify_all();

    if (opened) {
      HANDLE first[2] = {stop_event, start_event};
      if (WaitForMultipleObjects(2, first, FALSE, INFINITE) == WAIT_OBJECT_0 + 1) {
        const HRESULT hr = client->Start();
        if (FAILED(hr)) {
          Report(4, Hr("Start", hr));
        } else {
          Report(1, "");
          SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
          SetPhase(Phase::kRecording);
          Record(capture.Get(), ready);
          client->Stop();
        }
      }
    }
    if (ready != nullptr) {
      CloseHandle(ready);
    }
  }  // every COM object is released before COM is left
  if (SUCCEEDED(com)) {
    CoUninitialize();
  }
  SetPhase(Phase::kDone);
}

// Hands the sound to WebRTC in 10 ms pieces until Stop(), as its own audio module does
// (AudioTransport::RecordedDataIsAvailable on the recording thread).
void RawMic::Impl::Record(IAudioCaptureClient* capture, HANDLE ready) {
  std::vector<int16_t> pending;
  pending.reserve(kPiece * 8);
  int64_t first_100ns = 0;  // when the oldest sample still pending was recorded
  HANDLE waits[2] = {stop_event, ready};
  for (;;) {
    const DWORD w = WaitForMultipleObjects(2, waits, FALSE, 1000);
    if (w == WAIT_OBJECT_0) {
      return;  // Stop()
    }
    if (w != WAIT_OBJECT_0 + 1) {
      continue;  // a second without sound: a device may pause
    }
    UINT32 next = 0;
    HRESULT hr;
    while (SUCCEEDED(hr = capture->GetNextPacketSize(&next)) && next > 0) {
      BYTE* data = nullptr;
      UINT32 frames = 0;
      DWORD flags = 0;
      UINT64 position = 0;
      UINT64 qpc = 0;
      hr = capture->GetBuffer(&data, &frames, &flags, &position, &qpc);
      if (FAILED(hr)) {
        break;
      }
      if (pending.empty()) {
        first_100ns = static_cast<int64_t>(qpc);
      }
      const size_t at = pending.size();
      pending.resize(at + frames);
      if ((flags & AUDCLNT_BUFFERFLAGS_SILENT) != 0 || data == nullptr) {
        std::fill(pending.begin() + at, pending.end(), static_cast<int16_t>(0));
      } else {
        std::memcpy(pending.data() + at, data, frames * sizeof(int16_t));
      }
      capture->ReleaseBuffer(frames);
    }
    if (FAILED(hr)) {
      // e.g. the microphone was unplugged (AUDCLNT_E_DEVICE_INVALIDATED)
      Report(4, Hr("the microphone stopped", hr));
      return;
    }
    size_t used = 0;
    while (pending.size() - used >= kPiece) {
      // The echo canceller is told how long this piece has waited, plus the loudspeaker's delay.
      const int64_t waited_ms = (Now100ns() - first_100ns) / 10000;
      const uint32_t delay_ms =
          static_cast<uint32_t>(std::clamp<int64_t>(waited_ms, 0, 500)) + playout_delay.load();
      if (webrtc::AudioTransport* t = transport.load()) {
        uint32_t new_level = 0;
        t->RecordedDataIsAvailable(pending.data() + used, kPiece, sizeof(int16_t), 1, kRate,
                                   delay_ms, 0, 0, false, new_level);
      }
      used += kPiece;
      first_100ns += kPiece100ns;
    }
    if (used > 0) {
      pending.erase(pending.begin(), pending.begin() + static_cast<std::ptrdiff_t>(used));
    }
  }
}

RawMic::RawMic() : impl_(std::make_unique<Impl>()) {}

RawMic::~RawMic() {
  Stop();
}

bool RawMic::Open(const std::optional<Device>& device,
                  webrtc::AudioTransport* transport,
                  uint16_t playout_delay_ms) {
  Stop();  // a fresh thread for every recording
  impl_->transport.store(transport);
  impl_->playout_delay.store(playout_delay_ms);
  impl_->start_event = CreateEventW(nullptr, TRUE, FALSE, nullptr);
  impl_->stop_event = CreateEventW(nullptr, TRUE, FALSE, nullptr);
  if (impl_->start_event == nullptr || impl_->stop_event == nullptr) {
    impl_->CloseEvents();
    Report(3, "no events for the microphone");
    return false;
  }
  {
    std::lock_guard<std::mutex> lock(impl_->m);
    impl_->phase = Impl::Phase::kOpening;
    impl_->open_ok = false;
  }
  Impl* impl = impl_.get();
  impl_->thread = std::thread([impl, device] { impl->Run(device); });
  bool ok = false;
  bool answered = false;
  {
    std::unique_lock<std::mutex> lock(impl_->m);
    answered = impl_->cv.wait_for(lock, std::chrono::seconds(5),
                                  [impl] { return impl->phase != Impl::Phase::kOpening; });
    ok = answered && impl_->open_ok;
  }
  if (!ok) {
    Stop();
    if (!answered) {
      Report(3, "opening the microphone raw took longer than 5 s");
    }
  }
  return ok;
}

bool RawMic::Start() {
  if (!impl_->thread.joinable()) {
    return false;
  }
  {
    std::lock_guard<std::mutex> lock(impl_->m);
    if (impl_->phase == Impl::Phase::kRecording) {
      return true;
    }
    if (impl_->phase != Impl::Phase::kOpen) {
      return false;
    }
  }
  SetEvent(impl_->start_event);
  Impl* impl = impl_.get();
  std::unique_lock<std::mutex> lock(impl_->m);
  impl_->cv.wait_for(lock, std::chrono::seconds(3),
                     [impl] { return impl->phase != Impl::Phase::kOpen; });
  return impl_->phase == Impl::Phase::kRecording;
}

void RawMic::Stop() {
  if (impl_->thread.joinable()) {
    SetEvent(impl_->stop_event);
    impl_->thread.join();
  }
  impl_->CloseEvents();
  std::lock_guard<std::mutex> lock(impl_->m);
  impl_->phase = Impl::Phase::kIdle;
  impl_->open_ok = false;
}

bool RawMic::is_open() const {
  std::lock_guard<std::mutex> lock(impl_->m);
  return impl_->phase == Impl::Phase::kOpen || impl_->phase == Impl::Phase::kRecording;
}

bool RawMic::is_recording() const {
  std::lock_guard<std::mutex> lock(impl_->m);
  return impl_->phase == Impl::Phase::kRecording;
}

void RawMic::set_transport(webrtc::AudioTransport* transport) {
  impl_->transport.store(transport);
}

void RawMic::set_playout_delay(uint16_t ms) {
  impl_->playout_delay.store(ms);
}

#else  // not Windows: never opens, the old way stays

struct RawMic::Impl {};

RawMic::RawMic() : impl_(std::make_unique<Impl>()) {}
RawMic::~RawMic() = default;

bool RawMic::Open(const std::optional<Device>&, webrtc::AudioTransport*, uint16_t) {
  return false;
}
bool RawMic::Start() {
  return false;
}
void RawMic::Stop() {}
bool RawMic::is_open() const {
  return false;
}
bool RawMic::is_recording() const {
  return false;
}
void RawMic::set_transport(webrtc::AudioTransport*) {}
void RawMic::set_playout_delay(uint16_t) {}

#endif

}  // namespace voiceroom
