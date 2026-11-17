# librnnoise.so for "Strong" noise suppression (Voice Room 2.9, 2026-11-17): RNNoise (xiph/rnnoise
# v0.1.1, BSD 3-Clause, rnnoise/COPYING) plus the small JNI wrapper Rnnoise.kt calls.
cmake_minimum_required(VERSION 3.22.1)
project(voiceroom_rnnoise C)

add_library(rnnoise SHARED
    rnnoise_jni.c
    vr_denoise.c
    rnnoise/src/denoise.c
    rnnoise/src/rnn.c
    rnnoise/src/rnn_data.c
    rnnoise/src/rnn_reader.c
    rnnoise/src/pitch.c
    rnnoise/src/kiss_fft.c
    rnnoise/src/celt_lpc.c)
target_include_directories(rnnoise PRIVATE rnnoise/include rnnoise/src)
target_compile_options(rnnoise PRIVATE -O2 -fvisibility=hidden -Wno-unused-function -Wno-unused-variable)
target_link_libraries(rnnoise PRIVATE m)
# 16 KB pages (newer Android devices) load only libraries aligned to them
target_link_options(rnnoise PRIVATE "-Wl,-z,max-page-size=16384")
