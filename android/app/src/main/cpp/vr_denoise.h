/* RNNoise for Voice Room's "Strong" noise suppression (2.9): vr_denoise.c. Pure C, no JNI, so the
 * host can test it too. */
#ifndef VR_DENOISE_H
#define VR_DENOISE_H

typedef struct VrDenoise VrDenoise;

VrDenoise *vr_denoise_create(void);
void vr_denoise_destroy(VrDenoise *d);
/* Denoises `channels` x `frames` floats in 16-bit scale, one channel after the other, in place.
 * 480 frames (10 ms at 48 kHz) go to RNNoise as they are; 160 frames (10 ms at 16 kHz, what WebRTC's
 * mobile audio processing hands over on Android) are taken up to 48 kHz and back. Returns 1 when
 * denoised, 0 when left as it was (any other size). */
int vr_denoise_process(VrDenoise *d, float *pcm, int channels, int frames);

#endif
