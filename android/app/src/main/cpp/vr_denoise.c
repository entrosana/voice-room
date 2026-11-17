/*
 * "Strong" noise suppression for Voice Room (2.9): RNNoise (rnnoise/, BSD) on the microphone.
 * RNNoise works on 10 ms at 48 kHz (480 samples, 16-bit scale). WebRTC's audio processing on Android
 * runs the microphone at 16 kHz (its mobile echo canceller works up to there), so a 16 kHz frame
 * (160 samples) is taken up to 48 kHz, denoised, and brought back down: a polyphase windowed-sinc
 * low-pass (96 taps, Blackman, cut at 7.5 kHz) both ways, about 2 ms of delay in all.
 */
#include <math.h>
#include <stdlib.h>
#include <string.h>
#include "rnnoise.h"
#include "vr_denoise.h"

#define FRAME 480 /* RNNoise: 10 ms at 48 kHz */
#define LOW 160   /* 10 ms at 16 kHz */
#define TAPS 96   /* low-pass for 16 <-> 48 kHz, 32 per phase */
#define PHASE (TAPS / 3)
#define MAX_CH 2

struct VrDenoise {
    DenoiseState *st[MAX_CH];
    float h[TAPS];
    float up_hist[MAX_CH][PHASE]; /* the last 16 kHz samples, oldest first */
    float dn_hist[MAX_CH][TAPS];  /* the last 48 kHz samples, oldest first */
    float hi[FRAME];
    float out[FRAME];
};

static void design(float *h) {
    const double fc = 7500.0 / 48000.0; /* cut-off, as a share of 48 kHz */
    const double m = (TAPS - 1) / 2.0;
    double sum = 0;
    for (int n = 0; n < TAPS; n++) {
        double x = n - m;
        double s = x == 0 ? 2 * fc : sin(2 * M_PI * fc * x) / (M_PI * x);
        double w = 0.42 - 0.5 * cos(2 * M_PI * n / (TAPS - 1)) + 0.08 * cos(4 * M_PI * n / (TAPS - 1));
        h[n] = (float)(s * w);
        sum += s * w;
    }
    for (int n = 0; n < TAPS; n++) h[n] = (float)(h[n] / sum);
}

VrDenoise *vr_denoise_create(void) {
    VrDenoise *d = calloc(1, sizeof *d);
    if (!d) return NULL;
    for (int i = 0; i < MAX_CH; i++) {
        d->st[i] = rnnoise_create(NULL);
        if (!d->st[i]) {
            vr_denoise_destroy(d);
            return NULL;
        }
    }
    design(d->h);
    return d;
}

void vr_denoise_destroy(VrDenoise *d) {
    if (!d) return;
    for (int i = 0; i < MAX_CH; i++) if (d->st[i]) rnnoise_destroy(d->st[i]);
    free(d);
}

/* 160 samples at 16 kHz -> 480 at 48 kHz: zeros between the samples, low-pass, times 3 */
static void up(VrDenoise *d, int ch, const float *x, float *y) {
    float ext[PHASE + LOW];
    memcpy(ext, d->up_hist[ch], sizeof d->up_hist[ch]);
    memcpy(ext + PHASE, x, LOW * sizeof(float));
    for (int i = 0; i < LOW; i++) {
        for (int p = 0; p < 3; p++) {
            float acc = 0;
            for (int j = 0; j < PHASE; j++) acc += d->h[3 * j + p] * ext[PHASE + i - j];
            y[3 * i + p] = 3 * acc;
        }
    }
    memcpy(d->up_hist[ch], ext + LOW, sizeof d->up_hist[ch]);
}

/* 480 samples at 48 kHz -> 160 at 16 kHz: low-pass, every third sample */
static void down(VrDenoise *d, int ch, const float *x, float *y) {
    float ext[TAPS + FRAME];
    memcpy(ext, d->dn_hist[ch], sizeof d->dn_hist[ch]);
    memcpy(ext + TAPS, x, FRAME * sizeof(float));
    for (int i = 0; i < LOW; i++) {
        float acc = 0;
        for (int k = 0; k < TAPS; k++) acc += d->h[k] * ext[TAPS + 3 * i - k];
        y[i] = acc;
    }
    memcpy(d->dn_hist[ch], ext + FRAME, sizeof d->dn_hist[ch]);
}

int vr_denoise_process(VrDenoise *d, float *pcm, int channels, int frames) {
    if (!d || channels < 1 || (frames != FRAME && frames != LOW)) return 0;
    int n = channels < MAX_CH ? channels : MAX_CH;
    for (int ch = 0; ch < n; ch++) {
        float *x = pcm + (size_t)ch * frames;
        if (frames == FRAME) {
            rnnoise_process_frame(d->st[ch], d->out, x);
            memcpy(x, d->out, sizeof d->out);
        } else {
            up(d, ch, x, d->hi);
            rnnoise_process_frame(d->st[ch], d->out, d->hi);
            down(d, ch, d->out, x);
        }
    }
    return 1;
}
