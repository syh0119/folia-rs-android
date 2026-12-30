package com.sodapulse.music

import android.app.Activity
import android.app.Instrumentation
import android.graphics.Bitmap
import android.graphics.PixelFormat
import android.hardware.HardwareBuffer
import android.media.Image
import android.media.ImageReader
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.widget.FrameLayout
import com.sodapulse.foliarsdemo.NativeBridge
import java.io.File
import java.util.zip.CRC32

/** Test APK only: exercise the player's real JNI and Vulkan swap chain
 * offscreen. No launcher, Flutter entry point or playback change. */
class FoliaStageInstrumentation : Instrumentation() {
    private var captures = false
    private lateinit var stage: FoliaRustStage

    // Propagate assertions back to instrumentation instead of crashing the UI thread.
    private fun ui(block: () -> Unit) {
        var result: Result<Unit>? = null
        runOnMainSync { result = runCatching(block) }
        result!!.getOrThrow()
    }

    override fun onCreate(arguments: Bundle?) {
        super.onCreate(arguments)
        captures = arguments?.getString("frames") == "true"
        start()
    }

    override fun onStart() {
        val result = Bundle()
        try {
            check(targetContext.packageName == "com.sodapulse.music")
            // Keep the instrumented process in the foreground on ColorOS. Open the
            // regular player, but never attach the test surface to its view tree.
            val launch = checkNotNull(targetContext.packageManager.getLaunchIntentForPackage(targetContext.packageName))
            val activity = startActivitySync(launch)
            ui {
                stage = FoliaRustStage(activity, FrameLayout(activity)) { error("Vulkan watchdog") }
                stage.update("""{"mediaState":{"title":"蓝色车站","artist":"夜航","positionMs":8160,"durationMs":25000,"playing":false},"lyrics":$lyrics}""")
                check(!stage.select("""{"nativeRust":true,"mode":"unknown"}"""))
                check(stage.select("""{"nativeRust":true,"mode":"sonnet"}""")) { "Native player stage unavailable" }
            }
            check(NativeBridge.nativeModeId("unknown") == -1)
            val ids = names.associateWith { NativeBridge.nativeModeId(it) }
            names.forEachIndexed { id, name ->
                check(ids[name] == id) { "Expected $name at ID $id, got $ids" }
            }
            for (fallback in fallbackNames) {
                check(NativeBridge.nativeModeId(fallback) == -1) { "Unported style must not be native: $fallback" }
                ui { check(!stage.select("""{"nativeRust":true,"mode":"$fallback"}""")) { "Expected WebView fallback: $fallback" } }
            }
            val art = ByteArray(64 * 64 * 4)
            repeat(64 * 64) { n ->
                val x = n % 64
                val y = n / 64
                val sun = (x-32)*(x-32) + (y-29)*(y-29) < 153
                val water = y > 45
                art[n*4] = (if (sun) 255 else if (water) 36 else 64 + y*3).toByte()
                art[n*4+1] = (if (sun) 212 else if (water) 78 else 120 + y).toByte()
                art[n*4+2] = (if (sun) 132 else if (water) 106 else 181).toByte()
                art[n*4+3] = (-1).toByte()
            }
            NativeBridge.nativeSetCoverArt(art, 64, 64)
            render(512, 896, ids)
            // Repeat after destroying and recreating the surface in landscape.
            render(896, 512, ids)
            ui {
                stage.update("""{"mediaState":{"playing":false},"lyrics":{"lines":[]}}""")
                check(!stage.select("""{"nativeRust":true,"mode":"sonnet"}"""))
                check(!stage.active)
            }
            checkInstrumentalClock(ids.getValue("lumiere"), ids.getValue("tune"))
            result.putString("stream", "\nFolia Vulkan PASS: ${names.size} native styles x 2 orientations x 2 positions (+${fallbackNames.size} WebView fallbacks), Tune instrumental clock\n")
            finish(Activity.RESULT_OK, result)
        } catch (error: Throwable) {
            result.putString("stream", "\nFAIL: " + error.stackTraceToString() + "\n")
            finish(Activity.RESULT_CANCELED, result)
        }
    }

    // Both test surfaces have been released. No frame or sync command can
    // conceal a stale clock snapshot published by SetMode or SetLyrics.
    private fun checkInstrumentalClock(lumiere: Int, tune: Int) {
        fun awaitStats(id: Int, time: Float, duration: Float, paused: Float) {
            val deadline = SystemClock.uptimeMillis() + 5000
            while (SystemClock.uptimeMillis() < deadline) {
                val s = NativeBridge.nativePollStats()
                if (s[4].toInt() == id && kotlin.math.abs(s[2] - time) < 0.001f &&
                    s[3] == duration && s[5] == paused) return
                SystemClock.sleep(8)
            }
            error("Unexpected instrumental stats: " + NativeBridge.nativePollStats().contentToString())
        }
        val empty = """{"lines":[]}"""
        try {
            for (modeFirst in listOf(false, true)) {
                NativeBridge.nativeSetMode(lumiere)
                NativeBridge.nativeSetLiveLrc("", "", empty, 0L, 0L, false, "")
                awaitStats(lumiere, 0f, 0f, 1f)
                if (modeFirst) NativeBridge.nativeSetMode(tune)
                NativeBridge.nativeSetLiveLrc("", "", empty, 8160L, 25000L, true, "")
                if (!modeFirst) NativeBridge.nativeSetMode(tune)
                awaitStats(tune, 8.16f, 25f, 0f)
            }
        } finally {
            NativeBridge.nativeSetLiveLrc("", "", empty, 0L, 0L, false, "")
            NativeBridge.nativeSetMode(lumiere)
        }
    }

    private fun render(w: Int, h: Int, modes: Map<String, Int>) {
        val reader = if (Build.VERSION.SDK_INT >= 29) {
            ImageReader.newInstance(w, h, PixelFormat.RGBA_8888, 4,
                HardwareBuffer.USAGE_GPU_COLOR_OUTPUT or HardwareBuffer.USAGE_CPU_READ_OFTEN)
        } else ImageReader.newInstance(w, h, PixelFormat.RGBA_8888, 4)
        val unique = mutableSetOf<Long>()
        try {
            NativeBridge.nativeSurfaceCreated(reader.surface, w, h, 1f)
            for ((name, id) in modes) {
                ui {
                    check(stage.select("""{"nativeRust":true,"mode":"$name","showTranslation":true}"""))
                    seek(8160)
                }
                val frame = capture(reader, id, name, 8160)
                check(unique.add(frame)) { "Duplicate frame: $name" }
                ui { seek(11700) }
                check(frame != capture(reader, id, name, 11700)) { "Stale after seek: $name" }
                sendStatus(0, Bundle().apply { putString("stream", "\n$w $name #$id crc=$frame\n") })
            }
        } finally {
            // FIFO can be blocked in dequeueBuffer when PNG compression fills
            // the reader. Keep consuming until the render thread releases it.
            val release = kotlin.concurrent.thread { NativeBridge.nativeSurfaceDestroyed() }
            while (release.isAlive) {
                reader.acquireLatestImage()?.close()
                release.join(3)
            }
            reader.close()
        }
    }

    private fun seek(ms: Int) {
        stage.update("""{"mediaState":{"positionMs":$ms,"durationMs":25000,"playing":false}}""")
        stage.sync()
    }

    private fun capture(reader: ImageReader, id: Int, name: String, ms: Int): Long {
        val bitmap = awaitFrame(reader, id, ms)
        val w = bitmap.width
        val h = bitmap.height
        try {
            val raw = java.nio.ByteBuffer.allocate(w * h * 4)
            bitmap.copyPixelsToBuffer(raw)
            val bytes = raw.array()
            var bright = 0
            var darkest = 255
            var lightest = 0
            for (i in bytes.indices step 32) {
                val value = maxOf(bytes[i].toInt() and 255, bytes[i + 1].toInt() and 255, bytes[i + 2].toInt() and 255)
                if (value > 112) bright++
                darkest = minOf(value, darkest)
                lightest = maxOf(value, lightest)
            }
            if (captures) {
                val dir = File(targetContext.cacheDir, "folia-check").apply { mkdirs() }
                File(dir, "$w-$ms-$name.png").outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
            }
            check(bright > 10 && lightest - darkest > 24) { "Blank $name at $ms: $bright [$darkest,$lightest]" }
            return CRC32().apply { update(bytes) }.value
        } finally {
            bitmap.recycle()
        }
    }

    private fun awaitFrame(reader: ImageReader, expected: Int, ms: Int): Bitmap {
        val end = SystemClock.uptimeMillis() + 15000
        var frames = 0
        while (SystemClock.uptimeMillis() < end) {
            val image = reader.acquireLatestImage()
            if (image == null) {
                SystemClock.sleep(8)
                continue
            }
            image.use {
                val stats = NativeBridge.nativePollStats()
                if (stats[4].toInt() == expected && kotlin.math.abs(stats[2] - ms / 1000f) < 0.01f && ++frames >= 4) {
                    return snapshot(image)
                }
            }
        }
        error("No frame for #$expected, arrived=$frames, stats=" + NativeBridge.nativePollStats().contentToString())
    }

    private fun snapshot(image: Image): Bitmap {
        val plane = image.planes[0]
        check(plane.pixelStride == 4)
        val w = image.width
        val h = image.height
        val data = plane.buffer
        val bytes = java.nio.ByteBuffer.allocate(w*h*4)
        for (row in 0 until h) {
            val offset = row * plane.rowStride
            data.limit(offset+w*4)
            data.position(offset)
            bytes.put(data)
        }
        bytes.flip()
        return Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888).apply { copyPixelsFromBuffer(bytes) }
    }

    private companion object {
        val names = listOf(
            "sonnet", "lumiere", "classic", "nebbia", "still",
            "partita", "tilt", "cadenza", "claddagh", "monet",
            "tempera", "hanabi", "machi", "metaphor", "cappella",
            "fume", "pendolo", "miro", "diorama", "tune",
        )
        val fallbackNames = listOf(
            "huajian", "cinerama", "wavelight", "stardrift",
        )
        const val lyrics = """{"title":"蓝色车站","artist":"夜航","wordTimed":true,"lines":[
            {"t":450,"d":3000,"x":"今夜的电车","tr":"The night train"},
            {"t":3500,"d":3000,"x":"绕过一条蓝色的河","tr":"Around a river of blue"},
            {"t":6500,"d":3600,"x":"风把星光吹向海面","tr":"Starlight across the sea","w":[
            {"t":6500,"d":450,"x":"风"},{"t":6950,"d":280,"x":"把"},{"t":7230,"d":1100,"x":"星光"},
            {"t":8330,"d":780,"x":"吹向"},{"t":9110,"d":990,"x":"海面"}]},
            {"t":10100,"d":3500,"x":"I hear the morning calling","tr":"我听见清晨的呼唤"},
            {"t":13700,"d":3800,"x":"朝焼けに手を振る","tr":"向朝霞挥手"}
        ]}"""
    }
}
