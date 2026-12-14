package com.sodapulse.foliarsdemo

import android.app.Activity
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.service.notification.NotificationListenerService
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.util.TypedValue
import android.view.Gravity
import android.view.Surface
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView

class MainActivity : Activity(), SurfaceHolder.Callback2 {

    private lateinit var surfaceView: SurfaceView
    private lateinit var hudContainer: LinearLayout
    private lateinit var btnStyle: TextView
    private lateinit var btnBg: TextView
    private lateinit var btnSource: TextView
    private lateinit var btnPlayPause: TextView
    private lateinit var btnReplay: TextView
    private lateinit var statsText: TextView

    private var currentMode = NativeBridge.MODE_LUMIERE
    private var currentBgMode = NativeBridge.BG_LATENT
    private var bgPollCounter = 0
    private var paused = false
    private var hudVisible = true
    private val mainHandler = Handler(Looper.getMainLooper())
    private val autoHideHud = Runnable {
        if (hudVisible) {
            hudVisible = false
            hudContainer.animate()
                .alpha(0f)
                .setDuration(260L)
                .withEndAction { hudContainer.visibility = View.INVISIBLE }
                .start()
        }
    }
    private val lyricReceiver = LyricBroadcastReceiver()
    private var receiverRegistered = false

    private val statsPoller = object : Runnable {
        override fun run() {
            val stats = NativeBridge.nativePollStats()
            if (stats.size >= 6) {
                val fps = stats[0]
                val ms = stats[1]
                val t = stats[2]
                val dur = stats[3]
                val srcSummary = LyricHub.hudStatusSummary(this@MainActivity)
                statsText.text = String.format(
                    "%s · %4.0f FPS · %.2f ms · %04.1f/%04.1fs",
                    srcSummary,
                    fps,
                    ms,
                    t,
                    dur
                )
            }
            updateSourceChipStyle()
            bgPollCounter++
            if (bgPollCounter % 6 == 0 && LyricHub.liveModeEnabled) {
                FluidCloudLyricService.pollFromActivity(this@MainActivity, forceReset = false)
            }
            mainHandler.postDelayed(this, 250L)
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        NativeBridge.nativeInit()

        registerLyricBroadcastReceiver()

        val root = FrameLayout(this).apply {
            setBackgroundColor(Color.BLACK)
        }

        surfaceView = SurfaceView(this).apply {
            holder.addCallback(this@MainActivity)
            setOnClickListener {
                hudVisible = !hudVisible
                mainHandler.removeCallbacks(autoHideHud)
                hudContainer.animate()
                    .alpha(if (hudVisible) 1f else 0f)
                    .setDuration(180L)
                    .withEndAction {
                        hudContainer.visibility = if (hudVisible) View.VISIBLE else View.INVISIBLE
                    }
                    .start()
                if (hudVisible) {
                    hudContainer.visibility = View.VISIBLE
                    mainHandler.postDelayed(autoHideHud, 4000L)
                }
            }
        }
        root.addView(
            surfaceView,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
        )

        hudContainer = buildHud()
        val hudLp = FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.WRAP_CONTENT,
            FrameLayout.LayoutParams.WRAP_CONTENT,
            Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL
        ).apply {
            bottomMargin = dp(18)
        }
        root.addView(hudContainer, hudLp)

        setContentView(root)
        applyImmersiveMode()
        updateHudStyles()
        requestFluidCloudRebind()
        FluidCloudLyricService.pollFromActivity(this, forceReset = true)
        mainHandler.postDelayed(autoHideHud, 3500L)
    }

    private fun requestFluidCloudRebind() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N && LyricHub.isNotificationListenerEnabled(this)) {
            runCatching {
                NotificationListenerService.requestRebind(
                    ComponentName(this, FluidCloudLyricService::class.java)
                )
            }
        }
    }

    override fun onDestroy() {
        if (receiverRegistered) {
            runCatching { unregisterReceiver(lyricReceiver) }
            receiverRegistered = false
        }
        super.onDestroy()
    }

    private fun registerLyricBroadcastReceiver() {
        val filter = IntentFilter().apply {
            addAction(LyricBroadcastReceiver.ACTION_FOLIA_LYRIC)
            addAction(LyricBroadcastReceiver.ACTION_OPLUS_FLUID_LYRIC)
            addAction(LyricBroadcastReceiver.ACTION_MEDIA_LYRIC)
        }
        runCatching {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                registerReceiver(lyricReceiver, filter, Context.RECEIVER_EXPORTED)
            } else {
                @Suppress("DEPRECATION")
                registerReceiver(lyricReceiver, filter)
            }
            receiverRegistered = true
        }
    }

    private fun buildHud(): LinearLayout {
        val bar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(10), dp(6), dp(12), dp(6))
            background = pillBg(Color.argb(185, 16, 16, 20), Color.argb(72, 255, 255, 255), dp(24))
            elevation = dp(8).toFloat()
        }

        btnStyle = makeChip(styleLabel(currentMode)) {
            val order = intArrayOf(
                NativeBridge.MODE_LUMIERE,
                NativeBridge.MODE_SONNET,
                NativeBridge.MODE_CLASSIC,
                NativeBridge.MODE_NEBBIA,
            )
            val idx = order.indexOf(currentMode).let { if (it < 0) 0 else it }
            setMode(order[(idx + 1) % order.size])
        }
        btnBg = makeChip(bgModeLabel(currentBgMode)) {
            currentBgMode = (currentBgMode + 1) % 3
            NativeBridge.nativeSetBgMode(currentBgMode)
            btnBg.text = bgModeLabel(currentBgMode)
            updateHudStyles()
        }
        btnSource = makeChip("流体云") {
            if (LyricHub.liveModeEnabled) {
                if (!LyricHub.isNotificationListenerEnabled(this) && !LyricHub.hasLiveLyrics) {
                    runCatching {
                        startActivity(Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS))
                    }
                } else {
                    LyricHub.setLiveMode(false)
                }
            } else {
                LyricHub.setLiveMode(true)
            }
            updateSourceChipStyle()
        }
        btnSource.setOnLongClickListener {
            runCatching {
                startActivity(Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS))
            }
            true
        }
        btnPlayPause = makeChip("暂停") {
            paused = !paused
            NativeBridge.nativeSetPaused(paused)
            updateHudStyles()
        }
        btnReplay = makeChip("重播") {
            NativeBridge.nativeReplay()
            if (paused) {
                paused = false
                NativeBridge.nativeSetPaused(false)
                updateHudStyles()
            }
        }

        statsText = TextView(this).apply {
            setTextColor(Color.argb(220, 235, 235, 240))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.5f)
            typeface = Typeface.MONOSPACE
            setPadding(dp(10), 0, dp(4), 0)
            text = "流体云监听中 · -- FPS"
        }

        bar.addView(btnStyle, chipLp())
        bar.addView(btnBg, chipLp())
        bar.addView(makeDivider())
        bar.addView(btnSource, chipLp())
        bar.addView(btnPlayPause, chipLp())
        bar.addView(btnReplay, chipLp())
        bar.addView(makeDivider())
        bar.addView(statsText)
        return bar
    }

    private fun makeChip(label: String, onClick: () -> Unit): TextView {
        return TextView(this).apply {
            text = label
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f)
            typeface = Typeface.DEFAULT_BOLD
            gravity = Gravity.CENTER
            setPadding(dp(11), dp(6), dp(11), dp(6))
            isClickable = true
            isFocusable = true
            setOnClickListener { onClick() }
        }
    }

    private fun chipLp(): LinearLayout.LayoutParams {
        return LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.WRAP_CONTENT,
            LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply {
            marginEnd = dp(4)
        }
    }

    private fun makeDivider(): View {
        return View(this).apply {
            setBackgroundColor(Color.argb(60, 255, 255, 255))
            layoutParams = LinearLayout.LayoutParams(dp(1), dp(16)).apply {
                marginStart = dp(4)
                marginEnd = dp(8)
            }
        }
    }

    private fun styleLabel(mode: Int): String = when (mode) {
        NativeBridge.MODE_SONNET -> "样式:商籁"
        NativeBridge.MODE_CLASSIC -> "样式:流光"
        NativeBridge.MODE_NEBBIA -> "样式:雾笺"
        NativeBridge.MODE_CAPPELLA -> "样式:群唱"
        NativeBridge.MODE_DIORAMA -> "样式:镜台"
        else -> "样式:绘光"
    }

    private fun bgModeLabel(bg: Int): String = when (bg) {
        NativeBridge.BG_LATENT -> "背景:隐现"
        NativeBridge.BG_MONET -> "背景:莫奈"
        else -> "背景:暗场"
    }

    private fun setMode(mode: Int) {
        if (currentMode != mode) {
            currentMode = mode
            NativeBridge.nativeSetMode(mode)
            updateHudStyles()
        }
    }

    private fun updateSourceChipStyle() {
        val idleBg = Color.argb(38, 255, 255, 255)
        val idleText = Color.argb(225, 240, 240, 244)
        if (LyricHub.liveModeEnabled) {
            val bg = if (LyricHub.hasLiveLyrics) {
                Color.rgb(66, 178, 122)
            } else {
                Color.argb(72, 92, 168, 245)
            }
            val fg = if (LyricHub.hasLiveLyrics) Color.rgb(12, 18, 14) else idleText
            btnSource.text = if (LyricHub.hasLiveLyrics) "流体云 LIVE" else "流体云"
            btnSource.background = pillBg(bg, Color.TRANSPARENT, dp(18))
            btnSource.setTextColor(fg)
        } else {
            btnSource.text = "演示"
            btnSource.background = pillBg(idleBg, Color.TRANSPARENT, dp(18))
            btnSource.setTextColor(idleText)
        }
    }

    private fun updateHudStyles() {
        val activeColor = when (currentMode) {
            NativeBridge.MODE_SONNET -> Color.rgb(218, 92, 50)
            NativeBridge.MODE_CLASSIC -> Color.rgb(112, 168, 232)
            NativeBridge.MODE_NEBBIA -> Color.rgb(138, 188, 212)
            NativeBridge.MODE_CAPPELLA -> Color.rgb(198, 128, 186)
            NativeBridge.MODE_DIORAMA -> Color.rgb(142, 152, 224)
            else -> Color.rgb(232, 186, 98)
        }
        val activeText = Color.rgb(18, 16, 14)
        val idleBg = Color.argb(38, 255, 255, 255)
        val idleText = Color.argb(225, 240, 240, 244)

        btnStyle.text = styleLabel(currentMode)
        btnStyle.background = pillBg(activeColor, Color.TRANSPARENT, dp(18))
        btnStyle.setTextColor(activeText)

        updateSourceChipStyle()

        btnBg.text = bgModeLabel(currentBgMode)
        if (currentBgMode != NativeBridge.BG_OFF) {
            btnBg.background = pillBg(Color.argb(120, 128, 108, 224), Color.TRANSPARENT, dp(18))
            btnBg.setTextColor(Color.WHITE)
        } else {
            btnBg.background = pillBg(idleBg, Color.TRANSPARENT, dp(18))
            btnBg.setTextColor(idleText)
        }

        btnPlayPause.text = if (paused) "播放" else "暂停"
        btnPlayPause.background = pillBg(idleBg, Color.TRANSPARENT, dp(18))
        btnPlayPause.setTextColor(idleText)

        btnReplay.background = pillBg(idleBg, Color.TRANSPARENT, dp(18))
        btnReplay.setTextColor(idleText)
    }

    private fun pillBg(fill: Int, stroke: Int, radiusPx: Int): GradientDrawable {
        return GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            cornerRadius = radiusPx.toFloat()
            setColor(fill)
            if (stroke != Color.TRANSPARENT) {
                setStroke(dp(1), stroke)
            }
        }
    }

    private fun dp(v: Int): Int {
        return TypedValue.applyDimension(
            TypedValue.COMPLEX_UNIT_DIP,
            v.toFloat(),
            resources.displayMetrics
        ).toInt()
    }

    private fun applyImmersiveMode() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            window.setDecorFitsSystemWindows(false)
            window.insetsController?.let { c ->
                c.hide(WindowInsets.Type.statusBars() or WindowInsets.Type.navigationBars())
                c.systemBarsBehavior =
                    WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            }
        }
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) applyImmersiveMode()
    }

    override fun onResume() {
        super.onResume()
        applyImmersiveMode()
        requestFluidCloudRebind()
        mainHandler.post(statsPoller)
    }

    override fun onPause() {
        mainHandler.removeCallbacks(statsPoller)
        super.onPause()
    }

    override fun surfaceCreated(holder: SurfaceHolder) {
        val surface = holder.surface
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            runCatching {
                surface.setFrameRate(
                    120f,
                    Surface.FRAME_RATE_COMPATIBILITY_FIXED_SOURCE,
                    Surface.CHANGE_FRAME_RATE_ONLY_IF_SEAMLESS
                )
            }
        }
        val frame = holder.surfaceFrame
        val density = resources.displayMetrics.density
        NativeBridge.nativeSurfaceCreated(surface, frame.width(), frame.height(), density)
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        val density = resources.displayMetrics.density
        NativeBridge.nativeSurfaceChanged(holder.surface, width, height, density)
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        NativeBridge.nativeSurfaceDestroyed()
    }

    override fun surfaceRedrawNeeded(holder: SurfaceHolder) {
        // Rendered continuously on Rust Vulkan thread
    }
}
