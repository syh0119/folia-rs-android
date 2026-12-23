package com.sodapulse.music;

import android.view.Surface;

/**
 * SodaPulse's in-process lyric renderer. The player owns playback, Surface callbacks,
 * and its WebView fallback. This class has no Activity, service or playback source.
 */
public final class FoliaNative {
    static { System.loadLibrary("folia_rs_demo"); }

    private FoliaNative() {}

    public static native void nativeInit();
    public static native void nativeSurfaceCreated(Surface surface, int width, int height);
    public static native void nativeSurfaceChanged(int width, int height);
    public static native void nativeSurfaceDestroyed();

    /** Playback timestamps are in milliseconds; a new document replaces the previous lyrics. */
    public static native void nativeSetLyrics(String lyrics, long positionMs, long durationMs, boolean playing);
    public static native void nativeSyncPlayback(long positionMs, boolean playing);
    public static native void nativeSetPaused(boolean paused);
    /** Exactly 512 mono float samples per block; other sizes are ignored. */
    public static native void nativePushPcm(float[] samples);
    public static native void nativeSetCoverArt(byte[] rgba, int width, int height);

    /** Returns -1 for a style not implemented by the native renderer. */
    public static native int nativeModeId(String name);
    public static native void nativeSetMode(int mode);
    public static native void nativeSetBgMode(int mode);
    public static native void nativeOptions(int intensity, float fontScale, float motion, float ca, float decor);

    /** [fps, frameMs, songTimeSec, durationSec, mode, paused]. Not a presentation heartbeat. */
    public static native float[] nativePollStats();
    /** Number of frames handed to the presentation surface; excludes skipped and failed frames. */
    public static native long nativePresentedFrames();
}
