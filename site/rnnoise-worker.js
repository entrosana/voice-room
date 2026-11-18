// Voice Room, noise suppression "Strong" without added delay (2026-11-18, owner: «is there a way to reduce
// latency», «Yes, build it»). Chrome, Edge and the Windows app hand the microphone over in pieces of 10 ms at
// 48 kHz (MediaStreamTrackProcessor). That is exactly the piece RNNoise works on, so each one is filtered here,
// in a worker, and written straight into the track that is sent (MediaStreamTrackGenerator). No audio engine
// in between, so nothing waits: measured on the bench, the route itself adds 0 ms, and what remains is
// RNNoise's own 10 ms (it looks one piece ahead). The AudioWorklet route of rnnoise-worklet.js adds about
// 50 ms in all; it stays for browsers without these two (Firefox, Safari). Nothing leaves the device for it.
//
// RNNoise itself is rnnoise.wasm or rnnoise_simd.wasm, the same files the AudioWorklet route uses (their
// licences are in the header of rnnoise-worklet.js). app.js fetches the file and passes it in:
//   in:  {type: 'start', wasm: ArrayBuffer, readable, writable}   the two streams are transferred
//   out: {type: 'ready'}                         RNNoise is loaded, the microphone runs through it
//        {type: 'running', sampleRate, frames, channels, format}      the first piece was filtered
//        {type: 'unsupported', sampleRate, frames, channels, format}  not 10 ms at 48 kHz: passed on unfiltered,
//                                                                    app.js switches to the AudioWorklet route
//        {type: 'error', message}                same: unfiltered from here on, app.js switches
'use strict';

const FRAME = 480;     // RNNoise: 10 ms at 48 kHz
const SCALE = 32767;   // it works on floats in 16-bit scale
let wasm = null;
let mem = null;
let heap = null;
let state = 0;
let pin = 0;
let pout = 0;
let told = false;
let ok = false;

function f32() {   // the heap as floats; made again whenever the memory has grown
  if (!heap || heap.buffer !== mem.buffer) heap = new Float32Array(mem.buffer);
  return heap;
}

async function load(binary) {
  // the three functions the Emscripten build of RNNoise imports
  const env = {
    emscripten_memcpy_big: (dest, src, num) => { new Uint8Array(mem.buffer).copyWithin(dest, src, src + num); },
    emscripten_resize_heap: (size) => {
      size >>>= 0;
      const have = mem.buffer.byteLength;
      if (size > 2147483648) return 0;
      try {
        mem.grow((Math.max(size, Math.ceil(have * 1.2)) - have + 65535) >>> 16);
        return 1;
      } catch (_) { return 0; }
    },
    __assert_fail: () => { throw new Error('rnnoise: assertion failed'); },
  };
  const { instance } = await WebAssembly.instantiate(binary, { env });
  wasm = instance.exports;
  mem = wasm.memory;
  if (wasm.emscripten_stack_init) wasm.emscripten_stack_init();
  wasm.__wasm_call_ctors();
  if (wasm.rnnoise_get_frame_size() !== FRAME) throw new Error('rnnoise: unexpected frame size');
  state = wasm.rnnoise_create(0);
  pin = wasm.malloc(FRAME * 4);
  pout = wasm.malloc(FRAME * 4);
  if (!state || !pin || !pout) throw new Error('rnnoise: out of memory');
}

// One piece of microphone sound (an AudioData) in, the filtered piece out; mono, as it is sent.
function transform(frame, controller) {
  let out = frame;
  try {
    const n = frame.numberOfFrames;
    const sr = frame.sampleRate;
    const ch = frame.numberOfChannels;
    const fits = sr === 48000 && n > 0 && n % FRAME === 0;
    if (!told) {
      told = true;
      ok = fits;
      postMessage({ type: ok ? 'running' : 'unsupported', sampleRate: sr, frames: n, channels: ch, format: frame.format });
    }
    if (ok && fits) {
      const x = new Float32Array(n);
      frame.copyTo(x, { planeIndex: 0, format: 'f32-planar' });
      if (ch > 1) {   // several channels: their mean
        const y = new Float32Array(n);
        for (let c = 1; c < ch; c++) {
          frame.copyTo(y, { planeIndex: c, format: 'f32-planar' });
          for (let i = 0; i < n; i++) x[i] += y[i];
        }
        for (let i = 0; i < n; i++) x[i] /= ch;
      }
      for (let off = 0; off < n; off += FRAME) {
        let h = f32();
        const a = pin >> 2;
        for (let i = 0; i < FRAME; i++) h[a + i] = x[off + i] * SCALE;
        wasm.rnnoise_process_frame(state, pout, pin);
        h = f32();
        const b = pout >> 2;
        for (let i = 0; i < FRAME; i++) x[off + i] = h[b + i] / SCALE;
      }
      out = new AudioData({ format: 'f32-planar', sampleRate: sr, numberOfFrames: n, numberOfChannels: 1, timestamp: frame.timestamp, data: x });
      frame.close();
    }
  } catch (e) {
    if (ok) {
      ok = false;
      postMessage({ type: 'error', message: String((e && e.message) || e) });
    }
    out = frame;   // unfiltered rather than silent
  }
  controller.enqueue(out);
}

onmessage = async (e) => {
  const m = e.data || {};
  if (m.type !== 'start') return;
  try {
    await load(m.wasm);
    postMessage({ type: 'ready' });
    m.readable.pipeThrough(new TransformStream({ transform })).pipeTo(m.writable).catch(() => { /* the microphone track ended */ });
  } catch (err) {
    postMessage({ type: 'error', message: String((err && err.message) || err) });
  }
};
