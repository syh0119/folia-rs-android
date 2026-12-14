package com.sodapulse.foliarsdemo

import android.view.Surface

object NativeBridge {
    init {
        System.loadLibrary("folia_rs_demo")
    }

    const val MODE_SONNET = 0
    const val MODE_LUMIERE = 1
    const val MODE_CLASSIC = 2
    const val MODE_NEBBIA = 3

    const val BG_OFF = 0
    const val BG_LATENT = 1
    const val BG_MONET = 2

    /** A block of 512 mono PCM samples from the playback processor. */
    external fun nativePushPcm(samples: FloatArray)
    external fun nativeModeId(name: String): Int
    external fun nativeOptions(
        intensity: Int, scale: Float, motion: Float, ca: Float, decor: Float,
        translation: Boolean, daylight: Boolean, serif: Boolean, bold: Boolean,
    )
    external fun nativeInit()
    external fun nativeSurfaceCreated(surface: Surface, width: Int, height: Int, density: Float)
    external fun nativeSurfaceChanged(surface: Surface, width: Int, height: Int, density: Float)
    external fun nativeSurfaceDestroyed()
    external fun nativeSetMode(mode: Int)
    external fun nativeSetBgMode(bgMode: Int)
    external fun nativeSetCoverArt(rgba: ByteArray, width: Int, height: Int)
    external fun nativeSetPaused(paused: Boolean)
    external fun nativeReplay()
    external fun nativeSetLiveLrc(
        title: String,
        artist: String,
        lrc: String,
        positionMs: Long,
        durationMs: Long,
        isPlaying: Boolean,
        source: String,
    )
    external fun nativePushLiveLine(
        title: String,
        artist: String,
        line: String,
        nextLine: String,
        isPlaying: Boolean,
        source: String,
    )
    external fun nativeSyncPlayback(positionMs: Long, isPlaying: Boolean)
    external fun nativeUseDemoSong()

    /** Returns [fps, frameMs, songTimeSec, durationSec, modeInt, pausedInt] */
    external fun nativePollStats(): FloatArray
}
