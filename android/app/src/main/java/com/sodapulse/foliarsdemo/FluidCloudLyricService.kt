package com.sodapulse.foliarsdemo

import android.app.Notification
import android.content.ComponentName
import android.content.Context
import android.graphics.Bitmap
import android.media.MediaMetadata
import android.media.session.MediaController
import android.media.session.MediaSessionManager
import android.media.session.PlaybackState
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.service.notification.NotificationListenerService
import android.service.notification.StatusBarNotification
import android.util.Log
import org.json.JSONObject
import java.util.Locale

/**
 * Mirrors Folia Android's CompanionListenerService:
 * - Hooks active MediaSessions via MediaSessionManager.getActiveSessions()
 * - Extracts ColorOS 16+ Fluid Cloud `lyric_info` JSON & `AUDIO_LYRIC` JSON
 * - Captures ColorOS / Meizu status-bar `tickerText` live lyric notifications
 * - Continuously syncs playback position & play/pause state to Rust Vulkan engine
 */
class FluidCloudLyricService : NotificationListenerService() {

    companion object {
        private const val TAG = "FluidCloudLyricSvc"
        private const val FLAG_ALWAYS_SHOW_TICKER = 0x01000000

        @Volatile
        private var activeInstance: FluidCloudLyricService? = null

        @Volatile
        private var fallbackSig: String = ""

        @Volatile
        private var lastCoverSig: String = ""

        fun pushCoverFromMetadata(metadata: MediaMetadata?, title: String) {
            if (metadata == null) return
            val bmp = metadata.getBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART)
                ?: metadata.getBitmap(MediaMetadata.METADATA_KEY_ART)
                ?: return
            val sig = "$title|${bmp.width}x${bmp.height}|${bmp.generationId}"
            if (sig == lastCoverSig) return
            lastCoverSig = sig
            runCatching {
                val maxSide = 256
                val scale = minOf(maxSide.toFloat() / bmp.width.coerceAtLeast(1), maxSide.toFloat() / bmp.height.coerceAtLeast(1), 1f)
                val tw = (bmp.width * scale).toInt().coerceAtLeast(16)
                val th = (bmp.height * scale).toInt().coerceAtLeast(16)
                val scaled = if (tw != bmp.width || th != bmp.height) Bitmap.createScaledBitmap(bmp, tw, th, true) else bmp
                val argb = if (scaled.config != Bitmap.Config.ARGB_8888) scaled.copy(Bitmap.Config.ARGB_8888, false) else scaled
                val buf = java.nio.ByteBuffer.allocate(argb.byteCount)
                argb.copyPixelsToBuffer(buf)
                NativeBridge.nativeSetCoverArt(buf.array(), argb.width, argb.height)
                if (argb !== scaled) argb.recycle()
                if (scaled !== bmp) scaled.recycle()
            }
        }

        /**
         * Direct fallback + active-service refresh called from MainActivity onCreate/onResume/poller.
         * Works immediately even before NotificationListenerService finishes rebinding after install/force-stop.
         */
        fun pollFromActivity(context: Context, forceReset: Boolean = false) {
            if (forceReset) {
                fallbackSig = ""
                activeInstance?.lastLrcSignature = ""
            }
            val svc = activeInstance
            if (svc != null) {
                runCatching {
                    val mgr = svc.getSystemService(Context.MEDIA_SESSION_SERVICE) as MediaSessionManager
                    val comp = ComponentName(svc, FluidCloudLyricService::class.java)
                    svc.bindBestController(mgr.getActiveSessions(comp))
                    svc.activeNotifications?.forEach { svc.inspectNotification(it) }
                }
                return
            }
            // Service not bound yet — query MediaSessionManager directly with our listener ComponentName
            runCatching {
                val mgr = context.getSystemService(Context.MEDIA_SESSION_SERVICE) as MediaSessionManager
                val comp = ComponentName(context, FluidCloudLyricService::class.java)
                val controllers = mgr.getActiveSessions(comp)
                if (controllers.isNullOrEmpty()) return
                val best = controllers.firstOrNull {
                    val st = it.playbackState?.state ?: 0
                    st == PlaybackState.STATE_PLAYING || st == PlaybackState.STATE_BUFFERING
                } ?: controllers.first()
                val metadata = best.metadata
                val state = best.playbackState
                val title = metadata?.getString(MediaMetadata.METADATA_KEY_TITLE).orEmpty().trim()
                val artist = metadata?.getString(MediaMetadata.METADATA_KEY_ARTIST).orEmpty().trim()
                val durationMs = metadata?.getLong(MediaMetadata.METADATA_KEY_DURATION) ?: 0L
                val isPlaying = (state?.state == PlaybackState.STATE_PLAYING || state?.state == PlaybackState.STATE_BUFFERING)
                val posMs = if (state != null) {
                    val basePos = state.position.coerceAtLeast(0L)
                    if (isPlaying) {
                        val elapsed = (SystemClock.elapsedRealtime() - state.lastPositionUpdateTime).coerceAtLeast(0L)
                        val speed = if (state.playbackSpeed > 0f) state.playbackSpeed else 1f
                        basePos + (elapsed * speed).toLong()
                    } else basePos
                } else 0L

                val helper = FluidCloudLyricService()
                pushCoverFromMetadata(metadata, title)
                val lyricInfoRaw = helper.extractLyricInfoString(metadata)
                val lrc = if (!lyricInfoRaw.isNullOrBlank()) helper.parseColorOsLyricInfo(lyricInfoRaw) else null
                val audioLrc = lrc ?: helper.extractAudioLyric(state?.extras) ?: helper.extractAudioLyric(best.extras)
                if (!audioLrc.isNullOrBlank()) {
                    val sig = "${best.packageName}|$title|${audioLrc.hashCode()}"
                    if (sig != fallbackSig) {
                        fallbackSig = sig
                        Log.i(TAG, "Direct poll captured Fluid Cloud LRC from ${best.packageName}: $title")
                        LyricHub.onLiveLrcReceived(
                            title = title.ifEmpty { "流体云" },
                            artist = artist,
                            lrc = audioLrc,
                            positionMs = posMs,
                            durationMs = durationMs,
                            isPlaying = isPlaying,
                            source = "流体云(${helper.shortPkg(best.packageName)})",
                        )
                    } else {
                        LyricHub.onPlaybackSynced(posMs, isPlaying)
                    }
                }
            }
        }
    }

    private val mainHandler = Handler(Looper.getMainLooper())
    private var mediaSessionManager: MediaSessionManager? = null
    private var activeController: MediaController? = null
    private var lastLrcSignature: String = ""
    private var lastTrackTitle: String = ""
    private var lastTrackArtist: String = ""

    private val sessionListener = MediaSessionManager.OnActiveSessionsChangedListener { controllers ->
        bindBestController(controllers)
    }

    private val controllerCallback = object : MediaController.Callback() {
        override fun onMetadataChanged(metadata: MediaMetadata?) {
            inspectController(activeController, metadata, activeController?.playbackState)
        }

        override fun onPlaybackStateChanged(state: PlaybackState?) {
            inspectController(activeController, activeController?.metadata, state)
        }

        override fun onExtrasChanged(extras: Bundle?) {
            inspectController(activeController, activeController?.metadata, activeController?.playbackState)
        }
    }

    private val syncTicker = object : Runnable {
        override fun run() {
            val ctrl = activeController
            if (ctrl != null) {
                val state = ctrl.playbackState
                if (state != null) {
                    val playing = isPlayingState(state.state)
                    val posMs = estimatePositionMs(state)
                    LyricHub.onPlaybackSynced(posMs, playing)
                }
            }
            mainHandler.postDelayed(this, 500L)
        }
    }

    override fun onListenerConnected() {
        super.onListenerConnected()
        activeInstance = this
        LyricHub.listenerConnected = true
        Log.i(TAG, "NotificationListenerService connected")
        try {
            val mgr = getSystemService(Context.MEDIA_SESSION_SERVICE) as MediaSessionManager
            mediaSessionManager = mgr
            val comp = ComponentName(this, FluidCloudLyricService::class.java)
            mgr.addOnActiveSessionsChangedListener(sessionListener, comp, mainHandler)
            bindBestController(mgr.getActiveSessions(comp))
        } catch (t: Throwable) {
            Log.w(TAG, "Failed to bind MediaSessionManager: ${t.message}")
        }
        try {
            activeNotifications?.forEach { inspectNotification(it) }
        } catch (_: Throwable) {
        }
        mainHandler.removeCallbacks(syncTicker)
        mainHandler.postDelayed(syncTicker, 500L)
    }

    override fun onListenerDisconnected() {
        super.onListenerDisconnected()
        if (activeInstance === this) activeInstance = null
        LyricHub.listenerConnected = false
        mainHandler.removeCallbacks(syncTicker)
        try {
            mediaSessionManager?.removeOnActiveSessionsChangedListener(sessionListener)
        } catch (_: Throwable) {
        }
        detachController()
    }

    override fun onNotificationPosted(sbn: StatusBarNotification?) {
        if (sbn == null) return
        inspectNotification(sbn)
    }

    private fun detachController() {
        try {
            activeController?.unregisterCallback(controllerCallback)
        } catch (_: Throwable) {
        }
        activeController = null
    }

    private fun bindBestController(controllers: List<MediaController>?) {
        if (controllers.isNullOrEmpty()) {
            detachController()
            return
        }
        val best = controllers.firstOrNull { isPlayingState(it.playbackState?.state ?: 0) }
            ?: controllers.first()
        if (activeController?.sessionToken != best.sessionToken) {
            detachController()
            activeController = best
            try {
                best.registerCallback(controllerCallback, mainHandler)
            } catch (_: Throwable) {
            }
            Log.i(TAG, "Bound MediaController: pkg=${best.packageName}")
        }
        inspectController(best, best.metadata, best.playbackState)
    }

    private fun inspectController(
        controller: MediaController?,
        metadata: MediaMetadata?,
        state: PlaybackState?,
    ) {
        if (controller == null) return
        val title = metadata?.getString(MediaMetadata.METADATA_KEY_TITLE).orEmpty().trim()
        val artist = metadata?.getString(MediaMetadata.METADATA_KEY_ARTIST).orEmpty().trim()
        val durationMs = metadata?.getLong(MediaMetadata.METADATA_KEY_DURATION) ?: 0L
        if (title.isNotEmpty()) lastTrackTitle = title
        if (artist.isNotEmpty()) lastTrackArtist = artist
        pushCoverFromMetadata(metadata, title)

        val isPlaying = isPlayingState(state?.state ?: PlaybackState.STATE_NONE)
        val posMs = if (state != null) estimatePositionMs(state) else 0L

        // 1. Check ColorOS 16+ Fluid Cloud `lyric_info` JSON in MediaMetadata
        val lyricInfoRaw = extractLyricInfoString(metadata)
        if (!lyricInfoRaw.isNullOrBlank()) {
            val lrc = parseColorOsLyricInfo(lyricInfoRaw)
            if (!lrc.isNullOrBlank()) {
                val sig = "${controller.packageName}|$title|${lrc.hashCode()}"
                if (sig != lastLrcSignature) {
                    lastLrcSignature = sig
                    LyricHub.onLiveLrcReceived(
                        title = title.ifEmpty { "流体云" },
                        artist = artist,
                        lrc = lrc,
                        positionMs = posMs,
                        durationMs = durationMs,
                        isPlaying = isPlaying,
                        source = "流体云(${shortPkg(controller.packageName)})",
                    )
                } else {
                    LyricHub.onPlaybackSynced(posMs, isPlaying)
                }
                return
            }
        }

        // 2. Check AUDIO_LYRIC JSON in PlaybackState.extras or MediaController.extras (Folia protocol)
        val audioLyricLrc = extractAudioLyric(state?.extras) ?: extractAudioLyric(controller.extras)
        if (!audioLyricLrc.isNullOrBlank()) {
            val sig = "${controller.packageName}|$title|audio|${audioLyricLrc.hashCode()}"
            if (sig != lastLrcSignature) {
                lastLrcSignature = sig
                LyricHub.onLiveLrcReceived(
                    title = title.ifEmpty { "流体云" },
                    artist = artist,
                    lrc = audioLyricLrc,
                    positionMs = posMs,
                    durationMs = durationMs,
                    isPlaying = isPlaying,
                    source = "流体云(${shortPkg(controller.packageName)})",
                )
            } else {
                LyricHub.onPlaybackSynced(posMs, isPlaying)
            }
            return
        }

        LyricHub.onPlaybackSynced(posMs, isPlaying)
    }

    private fun inspectNotification(sbn: StatusBarNotification) {
        val pkg = sbn.packageName ?: return
        if (pkg == packageName) return
        val notif = sbn.notification ?: return
        val extras = notif.extras ?: return

        val isMedia = extras.containsKey(Notification.EXTRA_MEDIA_SESSION) ||
            notif.category == Notification.CATEGORY_TRANSPORT ||
            (notif.flags and FLAG_ALWAYS_SHOW_TICKER) != 0

        if (!isMedia) return

        // ColorOS / Meizu status-bar live lyric ticker
        val ticker = notif.tickerText?.toString()?.trim().orEmpty()
        if (ticker.isNotEmpty() && ticker != lastTrackTitle) {
            LyricHub.onLiveLineReceived(
                title = lastTrackTitle.ifEmpty { extras.getCharSequence(Notification.EXTRA_TITLE)?.toString().orEmpty() },
                artist = lastTrackArtist.ifEmpty { extras.getCharSequence(Notification.EXTRA_TEXT)?.toString().orEmpty() },
                line = ticker,
                isPlaying = true,
                source = "流体云(${shortPkg(pkg)})",
            )
        }
    }

    private fun extractLyricInfoString(metadata: MediaMetadata?): String? {
        if (metadata == null) return null
        val keys = arrayOf(
            "lyricInfo",
            "lyric_info",
            "android.media.metadata.LYRIC_INFO",
            "com.oplus.media.metadata.LYRIC_INFO",
            "LYRIC_INFO",
        )
        for (k in keys) {
            try {
                val s = metadata.getString(k)
                if (!s.isNullOrBlank()) return s
            } catch (_: Throwable) {
            }
        }
        return null
    }

    private fun parseColorOsLyricInfo(raw: String): String? {
        val trimmed = raw.trim()
        if (trimmed.isEmpty()) return null
        if (!trimmed.startsWith("{")) return trimmed
        return try {
            val obj = JSONObject(trimmed)
            val lyric = obj.optString("lyric", "").trim()
            if (lyric.isNotEmpty()) lyric else obj.optString("rawLyric", "").trim().ifEmpty { null }
        } catch (_: Throwable) {
            null
        }
    }

    private fun extractAudioLyric(bundle: Bundle?): String? {
        if (bundle == null || bundle.isEmpty) return null
        val raw = bundle.get("AUDIO_LYRIC")?.toString()?.trim() ?: return null
        if (!raw.startsWith("{")) return null
        return try {
            val obj = JSONObject(raw)
            if (obj.optInt("resultCode", -1) != 20000) return null
            val arr = obj.optJSONArray("AUDIO_LYRIC") ?: return null
            if (arr.length() < 2) return null
            val sb = StringBuilder()
            for (i in 1 until arr.length()) {
                val item = arr.optJSONObject(i) ?: continue
                val startMs = item.optLong("startTime", -1L)
                val text = item.optString("text", "").trim()
                if (startMs >= 0 && text.isNotEmpty()) {
                    val sec = startMs / 1000
                    sb.append(
                        String.format(
                            Locale.ROOT,
                            "[%02d:%02d.%02d]%s\n",
                            sec / 60,
                            sec % 60,
                            (startMs % 1000) / 10,
                            text,
                        ),
                    )
                }
            }
            sb.toString().ifBlank { null }
        } catch (_: Throwable) {
            null
        }
    }

    private fun isPlayingState(state: Int): Boolean {
        return state == PlaybackState.STATE_PLAYING ||
            state == PlaybackState.STATE_BUFFERING ||
            state == PlaybackState.STATE_FAST_FORWARDING ||
            state == PlaybackState.STATE_REWINDING
    }

    private fun estimatePositionMs(state: PlaybackState): Long {
        var pos = state.position
        if (state.state == PlaybackState.STATE_PLAYING && state.lastPositionUpdateTime > 0L) {
            val delta = SystemClock.elapsedRealtime() - state.lastPositionUpdateTime
            if (delta in 0..60_000) {
                pos += (delta * state.playbackSpeed).toLong()
            }
        }
        return pos.coerceAtLeast(0L)
    }

    private fun shortPkg(pkg: String?): String {
        return when (pkg) {
            "com.sodapulse.music" -> "SodaPulse"
            "com.netease.cloudmusic" -> "网易云"
            "com.tencent.qqmusic" -> "QQ音乐"
            "com.luna.music" -> "汽水音乐"
            "com.kugou.android" -> "酷狗"
            else -> pkg?.substringAfterLast('.') ?: "媒体"
        }
    }
}
