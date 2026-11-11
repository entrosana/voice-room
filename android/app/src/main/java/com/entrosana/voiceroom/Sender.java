package com.entrosana.voiceroom;

import io.livekit.android.room.track.LocalAudioTrack;
import livekit.org.webrtc.RtpParameters;
import livekit.org.webrtc.RtpSender;

/**
 * Changes the microphone's bitrate live, like the web page's
 * sender.setParameters(). The SDK keeps the sender "internal" in Kotlin, which
 * Java still reaches under its compiled name. That name belongs to the pinned
 * livekit-android 2.28.1; should it ever stop working, VoiceService publishes
 * the microphone again with the new bitrate instead.
 */
final class Sender {
    private Sender() {}

    static boolean setMaxBitrate(LocalAudioTrack track, int bps) {
        try {
            RtpSender s = track.getSender$livekit_android_sdk_release();
            if (s == null) return false;
            RtpParameters p = s.getParameters();
            if (p == null || p.encodings == null || p.encodings.isEmpty()) return false;
            for (RtpParameters.Encoding e : p.encodings) e.maxBitrateBps = bps;
            return s.setParameters(p);
        } catch (Throwable t) {
            return false;
        }
    }
}
