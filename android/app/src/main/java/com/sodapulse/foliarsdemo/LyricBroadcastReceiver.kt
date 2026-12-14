package com.sodapulse.foliarsdemo

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.util.Log

/**
 * Receives direct lyric broadcasts (ColorOS Fluid Cloud / custom test broadcasts).
 *
 * Supported extras:
 * - "lrc" or "lyric" (full LRC string with [mm:ss.xx] timestamps)
 * - "line" or "text" (single live lyric line)
 * - "next" (optional upcoming lyric line)
 * - "title" / "songName" (track title)
 * - "artist" (track artist)
 * - "positionMs" / "position" (Long/Int ms)
 * - "durationMs" / "duration" (Long/Int ms)
 * - "isPlaying" / "playing" (Boolean, default true)
 * - "source" (String label, default "流体云广播")
 */
class LyricBroadcastReceiver : BroadcastReceiver() {
    companion object {
        private const val TAG = "FoliaLyricReceiver"
        const val ACTION_FOLIA_LYRIC = "com.sodapulse.foliarsdemo.ACTION_LYRIC"
        const val ACTION_OPLUS_FLUID_LYRIC = "com.oplus.fluidcloud.LYRIC"
        const val ACTION_MEDIA_LYRIC = "android.intent.action.MEDIA_LYRIC"
    }

    override fun onReceive(context: Context, intent: Intent?) {
        if (intent == null) return
        val action = intent.action ?: return
        val title = intent.getStringExtra("title")
            ?: intent.getStringExtra("songName")
            ?: ""
        val artist = intent.getStringExtra("artist") ?: ""
        val source = intent.getStringExtra("source") ?: "流体云广播"
        val isPlaying = intent.getBooleanExtra("isPlaying", intent.getBooleanExtra("playing", true))
        val posMs = intent.getLongExtra("positionMs", intent.getIntExtra("position", 0).toLong())
        val durMs = intent.getLongExtra("durationMs", intent.getIntExtra("duration", 0).toLong())

        val lrc = intent.getStringExtra("lrc") ?: intent.getStringExtra("lyric")
        if (!lrc.isNullOrBlank() && lrc.contains("[")) {
            Log.i(TAG, "Received LRC broadcast action=$action title=$title len=${lrc.length}")
            LyricHub.onLiveLrcReceived(
                title = title.ifBlank { "流体云实时歌词" },
                artist = artist,
                lrc = lrc,
                positionMs = posMs,
                durationMs = durMs,
                isPlaying = isPlaying,
                source = source,
            )
            return
        }

        val line = intent.getStringExtra("line")
            ?: intent.getStringExtra("text")
            ?: lrc
        val next = intent.getStringExtra("next") ?: ""
        if (!line.isNullOrBlank()) {
            Log.i(TAG, "Received live line broadcast action=$action line=$line")
            LyricHub.onLiveLineReceived(
                title = title,
                artist = artist,
                line = line,
                nextLine = next,
                isPlaying = isPlaying,
                source = source,
            )
        } else if (intent.hasExtra("positionMs") || intent.hasExtra("isPlaying")) {
            LyricHub.onPlaybackSynced(posMs, isPlaying)
        }
    }
}
