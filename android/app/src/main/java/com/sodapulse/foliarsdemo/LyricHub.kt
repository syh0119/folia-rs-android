package com.sodapulse.foliarsdemo

import android.content.ComponentName
import android.content.Context
import android.provider.Settings
import android.util.Log

/**
 * Central state hub bridging FluidCloudLyricService (NotificationListener / MediaSession)
 * and LyricBroadcastReceiver to the Rust Vulkan renderer and MainActivity HUD.
 */
object LyricHub {
    private const val TAG = "FoliaLyricHub"

    @Volatile
    var liveModeEnabled: Boolean = true
        private set

    @Volatile
    var listenerConnected: Boolean = false

    @Volatile
    var activeSource: String = "等待流体云"

    @Volatile
    var activeTitle: String = ""

    @Volatile
    var activeArtist: String = ""

    @Volatile
    var hasLiveLyrics: Boolean = false

    @Volatile
    var lastLinePreview: String = ""

    fun isNotificationListenerEnabled(context: Context): Boolean {
        val enabled = Settings.Secure.getString(
            context.contentResolver,
            "enabled_notification_listeners",
        ) ?: return false
        val flat = ComponentName(context, FluidCloudLyricService::class.java).flattenToString()
        return enabled.contains(flat) || enabled.contains(context.packageName)
    }

    fun setLiveMode(enabled: Boolean) {
        liveModeEnabled = enabled
        if (!enabled) {
            hasLiveLyrics = false
            activeSource = "内置演示"
            NativeBridge.nativeUseDemoSong()
        } else {
            activeSource = if (listenerConnected) "流体云已就绪" else "等待流体云"
        }
    }

    fun onLiveLrcReceived(
        title: String,
        artist: String,
        lrc: String,
        positionMs: Long,
        durationMs: Long,
        isPlaying: Boolean,
        source: String,
    ) {
        if (lrc.isBlank()) return
        activeTitle = title
        activeArtist = artist
        activeSource = source
        hasLiveLyrics = true
        liveModeEnabled = true
        Log.i(TAG, "onLiveLrcReceived source=$source title=$title len=${lrc.length} pos=${positionMs}ms playing=$isPlaying")
        NativeBridge.nativeSetLiveLrc(
            title = title,
            artist = artist,
            lrc = lrc,
            positionMs = positionMs.coerceAtLeast(0L),
            durationMs = durationMs.coerceAtLeast(0L),
            isPlaying = isPlaying,
            source = source,
        )
    }

    fun onLiveLineReceived(
        title: String,
        artist: String,
        line: String,
        nextLine: String = "",
        isPlaying: Boolean = true,
        source: String = "流体云广播",
    ) {
        val clean = line.trim()
        if (clean.isEmpty()) return
        if (clean == lastLinePreview && title == activeTitle && hasLiveLyrics) return
        lastLinePreview = clean
        if (title.isNotBlank()) activeTitle = title
        if (artist.isNotBlank()) activeArtist = artist
        activeSource = source
        hasLiveLyrics = true
        liveModeEnabled = true
        Log.i(TAG, "onLiveLineReceived source=$source line=\"$clean\"")
        NativeBridge.nativePushLiveLine(
            title = activeTitle.ifBlank { "Live Track" },
            artist = activeArtist,
            line = clean,
            nextLine = nextLine.trim(),
            isPlaying = isPlaying,
            source = source,
        )
    }

    fun onPlaybackSynced(positionMs: Long, isPlaying: Boolean) {
        if (!liveModeEnabled || !hasLiveLyrics) return
        NativeBridge.nativeSyncPlayback(positionMs.coerceAtLeast(0L), isPlaying)
    }

    fun hudStatusSummary(context: Context): String {
        if (!liveModeEnabled) return "内置演示"
        if (hasLiveLyrics) {
            val track = listOf(activeTitle, activeArtist).filter { it.isNotBlank() }.joinToString(" · ")
            return if (track.isNotBlank()) "$activeSource · $track" else activeSource
        }
        return if (listenerConnected || isNotificationListenerEnabled(context)) {
            "流体云监听中"
        } else {
            "需开通知使用权 / 支持广播"
        }
    }
}
