/*
 * JNI for Rnnoise.kt (Voice Room 2.9): "Strong" noise suppression (vr_denoise.c, RNNoise underneath).
 * WebRTC hands LiveKit's capture post-processor 10 ms of microphone sound at a time as floats in
 * 16-bit scale (-32768 … 32767), one channel after the other, in a direct ByteBuffer; on Android at
 * 16 kHz (160 samples). vr_denoise_process denoises it in place.
 */
#include <jni.h>
#include <stdint.h>
#include "vr_denoise.h"

JNIEXPORT jlong JNICALL
Java_com_entrosana_voiceroom_Rnnoise_create(JNIEnv *env, jclass cls) {
    (void)env; (void)cls;
    return (jlong)(intptr_t)vr_denoise_create();
}

JNIEXPORT void JNICALL
Java_com_entrosana_voiceroom_Rnnoise_destroy(JNIEnv *env, jclass cls, jlong handle) {
    (void)env; (void)cls;
    vr_denoise_destroy((VrDenoise *)(intptr_t)handle);
}

/* 1 when denoised, 0 when left as it was (a size RNNoise can't take, or no buffer). */
JNIEXPORT jint JNICALL
Java_com_entrosana_voiceroom_Rnnoise_process(JNIEnv *env, jclass cls, jlong handle, jobject buf, jint channels, jint frames) {
    (void)cls;
    VrDenoise *d = (VrDenoise *)(intptr_t)handle;
    float *p = (float *)(*env)->GetDirectBufferAddress(env, buf);
    jlong cap = (*env)->GetDirectBufferCapacity(env, buf);
    if (!d || !p || channels < 1 || frames < 1 || cap < (jlong)channels * frames * (jlong)sizeof(float)) return 0;
    return vr_denoise_process(d, p, channels, frames);
}
