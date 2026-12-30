// Host builds exercise the renderer through tests, not the Android JNI entry points.
#![cfg_attr(not(target_os = "android"), allow(dead_code))]

#[cfg(all(test, not(target_os = "android")))]
mod vulkan_test;

mod analyser;
mod backgrounds_upstream;
mod classic;
mod cadenza_upstream;
mod cappella_upstream;
mod claddagh_upstream;
mod fonts;
mod fume_upstream;
mod pendolo_upstream;
mod miro_upstream;
mod diorama_upstream;
mod tune_upstream;
mod stage;
#[cfg(all(test, not(target_os = "android")))]
mod stage_test;
mod hanabi_upstream;
#[cfg(test)]
#[path = "hanabi_upstream/pcm_regression.rs"]
mod hanabi_pcm_regression;
mod lumiere_upstream;
mod lyrics;
mod machi_upstream;
mod metaphor_upstream;
mod modes;
mod monet_portrait;
mod monet_upstream;
mod nebbia_upstream;
mod partita_upstream;
mod quad;
#[cfg(any(target_os = "android", test))]
mod renderer;
mod shaders;
mod sonnet_upstream;
mod stability;
mod track_labels;
mod translation_overlay;
mod still_upstream;
mod tempera_upstream;
mod tilt_upstream;
mod upstream_glow;

#[cfg(target_os = "android")]
mod android_jni {
    mod aar;

    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
    use std::sync::mpsc::{self, Sender};
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::Duration;

    use jni::JNIEnv;
    use jni::objects::{JByteArray, JFloatArray, JObject, JString};
    use jni::sys::{jboolean, jfloat, jfloatArray, jint, jlong};
    use ndk::native_window::NativeWindow;
    use std::sync::OnceLock;

    use crate::backgrounds_upstream::BgMode;
    use crate::renderer::{FoliaRenderer, VisualMode};

    enum RenderCmd {
        SurfaceCreated {
            window: NativeWindow,
            width: u32,
            height: u32,
        },
        SurfaceChanged {
            window: Option<NativeWindow>,
            width: u32,
            height: u32,
        },
        SurfaceDestroyed(Arc<(Mutex<bool>, std::sync::Condvar)>),
        SetMode(VisualMode),
        Options(renderer::MotionOptions),
        SetBgMode(BgMode),
        SetCoverArt {
            rgba: Vec<u8>,
            width: u32,
            height: u32,
        },
        SetPaused(bool),
        SetLyrics {
            lrc: String,
            title: String,
            artist: String,
            position_sec: f32,
            duration_ms: u64,
            is_playing: bool,
        },
        SyncPlayback {
            position_sec: f32,
            is_playing: bool,
        },
    }

    struct SharedStats {
        presented_frames: AtomicU64,
        fps_bits: AtomicU32,
        ms_bits: AtomicU32,
        time_bits: AtomicU32,
        dur_bits: AtomicU32,
        mode: AtomicU8,
        paused: AtomicBool,
    }

    impl SharedStats {
        fn publish_playback(&self, renderer: &FoliaRenderer) {
            self.dur_bits.store(renderer.song_duration().to_bits(), Ordering::Relaxed);
            self.time_bits.store(renderer.song_time().to_bits(), Ordering::Relaxed);
            self.paused.store(renderer.paused, Ordering::Relaxed);
            self.mode.store(renderer.mode as u8, Ordering::Release);
        }
    }

    struct EngineHandle {
        pcm: Mutex<rtrb::Producer<f32>>,
        tx: Sender<RenderCmd>,
        stats: Arc<SharedStats>,
    }

    static ENGINE: OnceLock<EngineHandle> = OnceLock::new();

    fn android_log_err(msg: &str) {
        if let Ok(cmsg) = std::ffi::CString::new(msg) {
            let tag = c"FoliaRs";
            unsafe {
                ndk_sys::__android_log_write(
                    ndk_sys::android_LogPriority::ANDROID_LOG_ERROR.0 as i32,
                    tag.as_ptr(),
                    cmsg.as_ptr(),
                );
            }
        }
    }

    fn start_engine() -> &'static EngineHandle {
        ENGINE.get_or_init(|| {
            android_logger::init_once(
                android_logger::Config::default()
                    .with_max_level(log::LevelFilter::Info)
                    .with_tag("FoliaRs"),
            );
            std::panic::set_hook(Box::new(|info| {
                let s = format!("RUST PANIC: {info}");
                log::error!("{s}");
                android_log_err(&s);
            }));
            log::info!("FoliaRs engine initializing...");
            let (tx, rx) = mpsc::channel::<RenderCmd>();
            let stats = Arc::new(SharedStats {
                presented_frames: AtomicU64::new(0),
                fps_bits: AtomicU32::new(0.0_f32.to_bits()),
                ms_bits: AtomicU32::new(0.0_f32.to_bits()),
                time_bits: AtomicU32::new(0.0_f32.to_bits()),
                dur_bits: AtomicU32::new(0.0_f32.to_bits()),
                mode: AtomicU8::new(VisualMode::Lumiere as u8),
                paused: AtomicBool::new(true),
            });
            let (pcm, analyser) = analyser::Analyser::pair();
            let stats_bg = Arc::clone(&stats);

            thread::Builder::new()
                .name("folia-vk-render".to_string())
                .spawn(move || {
                    let mut renderer = FoliaRenderer::new(analyser);
                    let mut has_surface = false;

                    let handle_cmd = |cmd: RenderCmd,
                                      renderer: &mut FoliaRenderer,
                                      has_surface: &mut bool| {
                        match cmd {
                            RenderCmd::SurfaceCreated {
                                window,
                                width,
                                height,
                            } => {
                                renderer.set_surface(window, width, height);
                                *has_surface = true;
                            }
                            RenderCmd::SurfaceChanged {
                                window,
                                width,
                                height,
                            } => {
                                if *has_surface {
                                    renderer.change_surface(window, width, height);
                                }
                            }
                            RenderCmd::SurfaceDestroyed(ack) => {
                                renderer.destroy_surface();
                                *has_surface = false;
                                let (lock, cvar) = &*ack;
                                let mut done = lock.lock().unwrap();
                                *done = true;
                                cvar.notify_all();
                            }
                            RenderCmd::Options(options) => renderer.options = options,
                            RenderCmd::SetMode(m) => {
                                renderer.set_mode(m);
                                stats_bg.publish_playback(renderer);
                            }
                            RenderCmd::SetBgMode(bg) => {
                                renderer.set_bg_mode(bg);
                            }
                            RenderCmd::SetCoverArt {
                                rgba,
                                width,
                                height,
                            } => {
                                renderer.set_cover_art(rgba, width, height);
                            }
                            RenderCmd::SetPaused(p) => {
                                renderer.set_paused(p);
                                stats_bg.publish_playback(renderer);
                            }
                            RenderCmd::SetLyrics {
                                lrc,
                                title,
                                artist,
                                position_sec,
                                duration_ms,
                                is_playing,
                            } => {
                                renderer.set_lyrics(&lrc, &title, &artist, position_sec, duration_ms, is_playing);
                                stats_bg.fps_bits.store(0, Ordering::Relaxed);
                                stats_bg.publish_playback(renderer);
                            }
                            RenderCmd::SyncPlayback {
                                position_sec,
                                is_playing,
                            } => {
                                renderer.sync_playback(position_sec, is_playing);
                                stats_bg.publish_playback(renderer);
                            }
                        }
                    };

                    loop {
                        while let Ok(cmd) = rx.try_recv() {
                            handle_cmd(cmd, &mut renderer, &mut has_surface);
                        }

                        if has_surface && renderer.song_duration() > 0.0 {
                            let frame_t0 = std::time::Instant::now();
                            if renderer.render_frame() {
                                stats_bg.presented_frames.fetch_add(1, Ordering::Relaxed);
                            }
                            stats_bg
                                .fps_bits
                                .store(renderer.stats_fps.to_bits(), Ordering::Relaxed);
                            stats_bg
                                .ms_bits
                                .store(renderer.stats_frame_ms.to_bits(), Ordering::Relaxed);
                            stats_bg
                                .time_bits
                                .store(renderer.song_time().to_bits(), Ordering::Relaxed);
                            // Nebbia freezes on pause. A genuine 1 Hz present keeps
                            // the visible player's six-second watchdog healthy.
                            let effective_fps: u32 = match (renderer.paused, renderer.mode) {
                                (true, VisualMode::Nebbia) => 1,
                                (true, _) => 15,
                                _ => 60,
                            };
                            let budget = Duration::from_secs_f64(1.0 / f64::from(effective_fps));
                            let deadline = frame_t0 + budget;
                            while let Some(rem) =
                                deadline.checked_duration_since(std::time::Instant::now())
                            {
                                match rx.recv_timeout(rem) {
                                    Ok(cmd) => {
                                        let was_paused = renderer.paused;
                                        let prev_time = renderer.song_time();
                                        let wait_nebbia = was_paused && renderer.mode == VisualMode::Nebbia;
                                        let changes_scene = match &cmd {
                                            RenderCmd::SyncPlayback { .. } | RenderCmd::SetPaused(_) => false,
                                            RenderCmd::Options(o) => renderer.options != *o,
                                            RenderCmd::SetMode(m) => renderer.mode != *m,
                                            RenderCmd::SetBgMode(b) => renderer.bg_mode != *b,
                                            _ => true,
                                        };
                                        handle_cmd(cmd, &mut renderer, &mut has_surface);
                                        if !has_surface || (was_paused && !renderer.paused)
                                            || (wait_nebbia && (changes_scene || renderer.song_time() != prev_time)) {
                                            break;
                                        }
                                    }
                                    Err(_) => break,
                                }
                            }
                        } else {
                            // No preview playback or polling until the player supplies both inputs.
                            let Ok(cmd) = rx.recv() else { break };
                            handle_cmd(cmd, &mut renderer, &mut has_surface);
                        }
                    }
                })
                .expect("spawn render thread");

            EngineHandle {
                tx,
                stats,
                pcm: Mutex::new(pcm),
            }
        })
    }

    fn init() {
        let _ = start_engine();
    }

    fn surface_created(env: JNIEnv, surface: JObject, width: jint, height: jint) {
        let eng = start_engine();
        if let Some(win) = unsafe { NativeWindow::from_surface(env.get_raw(), surface.as_raw()) } {
            let _ = eng.tx.send(RenderCmd::SurfaceCreated {
                window: win,
                width: width.max(64) as u32,
                height: height.max(64) as u32,
            });
        }
    }

    fn surface_changed(window: Option<NativeWindow>, width: jint, height: jint) {
        let _ = start_engine().tx.send(RenderCmd::SurfaceChanged {
            window,
            width: width.max(64) as u32,
            height: height.max(64) as u32,
        });
    }

    fn surface_destroyed() {
        let eng = start_engine();
        let ack = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
        let _ = eng.tx.send(RenderCmd::SurfaceDestroyed(Arc::clone(&ack)));
        let (lock, cvar) = &*ack;
        let mut done = lock.lock().unwrap();
        while !*done {
            let res = cvar.wait_timeout(done, Duration::from_millis(800)).unwrap();
            done = res.0;
            if res.1.timed_out() {
                break;
            }
        }
    }

    fn set_mode(mode: jint) {
        let eng = start_engine();
        let m = VisualMode::from_i32(mode);
        let _ = eng.tx.send(RenderCmd::SetMode(m));
    }

    fn set_bg_mode(bg_mode: jint) {
        let eng = start_engine();
        let _ = eng.tx.send(RenderCmd::SetBgMode(BgMode::from_i32(bg_mode)));
    }

    fn set_cover_art(env: JNIEnv, rgba_arr: JByteArray, width: jint, height: jint) {
        // The player supplies tightly packed, already downsampled RGBA. Validate before copying.
        if !(1..=4096).contains(&width)
            || !(1..=4096).contains(&height)
            || env.get_array_length(&rgba_arr).ok() != Some(width * height * 4)
        {
            return;
        }
        if let Ok(bytes) = env.convert_byte_array(rgba_arr) {
            let eng = start_engine();
            let _ = eng.tx.send(RenderCmd::SetCoverArt {
                rgba: bytes,
                width: width as u32,
                height: height as u32,
            });
        }
    }

    fn set_paused(paused: jboolean) {
        let eng = start_engine();
        let _ = eng.tx.send(RenderCmd::SetPaused(paused != 0));
    }

    fn get_jstring(env: &mut JNIEnv, s: &JString) -> String {
        env.get_string(s)
            .map(|js| js.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    fn set_lyrics(
        mut env: JNIEnv,
        lrc: JString,
        labels: Option<(JString, JString)>,
        position_ms: jlong,
        duration_ms: jlong,
        is_playing: jboolean,
    ) {
        let eng = start_engine();
        crate::lyrics::remember_vm(&env);
        let (title, artist) = labels.map(|(t, a)| (get_jstring(&mut env, &t), get_jstring(&mut env, &a))).unwrap_or_default();
        let lrc_str = get_jstring(&mut env, &lrc);
        let _ = eng.tx.send(RenderCmd::SetLyrics {
            lrc: lrc_str,
            title,
            artist,
            position_sec: (position_ms.max(0) as f32) / 1000.0,
            duration_ms: duration_ms.max(0) as u64,
            is_playing: is_playing != 0,
        });
    }

    fn sync_playback(position_ms: jlong, is_playing: jboolean) {
        let eng = start_engine();
        let _ = eng.tx.send(RenderCmd::SyncPlayback {
            position_sec: (position_ms.max(0) as f32) / 1000.0,
            is_playing: is_playing != 0,
        });
    }

    fn presented_frames() -> jlong {
        ENGINE.get().map_or(0, |engine| {
            engine.stats.presented_frames.load(Ordering::Relaxed) as jlong
        })
    }

    fn poll_stats(env: JNIEnv) -> jfloatArray {
        let eng = start_engine();
        let Ok(arr) = env.new_float_array(6) else {
            return std::ptr::null_mut();
        };
        let mode = eng.stats.mode.load(Ordering::Acquire);
        let data = [
            f32::from_bits(eng.stats.fps_bits.load(Ordering::Relaxed)),
            f32::from_bits(eng.stats.ms_bits.load(Ordering::Relaxed)),
            f32::from_bits(eng.stats.time_bits.load(Ordering::Relaxed)),
            f32::from_bits(eng.stats.dur_bits.load(Ordering::Relaxed)),
            mode as f32,
            if eng.stats.paused.load(Ordering::Relaxed) {
                1.0
            } else {
                0.0
            },
        ];
        let _ = env.set_float_array_region(&arr, 0, &data);
        arr.into_raw()
    }

    /// The audio thread never waits for Vulkan or allocates a render command.
    fn push_pcm(env: JNIEnv, samples: JFloatArray) {
        let Some(engine) = ENGINE.get() else { return };
        let Ok(mut producer) = engine.pcm.try_lock() else {
            return;
        };
        let mut block = [0.0f32; 512];
        if matches!(env.get_array_length(&samples), Ok(512))
            && env.get_float_array_region(&samples, 0, &mut block).is_ok()
        {
            analyser::push_samples(&mut producer, &block);
        }
    }

    fn mode_id(mut env: JNIEnv, name: JString) -> jint {
        VisualMode::named(&get_jstring(&mut env, &name)).map_or(-1, |m| m as jint)
    }

    fn motion_options(
        intensity: jint,
        scale: jfloat,
        motion: jfloat,
        ca: jfloat,
        decor: jfloat,
    ) -> renderer::MotionOptions {
        renderer::MotionOptions {
            intensity: intensity.clamp(0, 2),
            font_scale: scale.clamp(0.5, 2.0),
            motion: motion.clamp(0.0, 2.5),
            ca: ca.clamp(0.0, 2.5),
            decor: decor.clamp(0.0, 2.5),
            ..Default::default()
        }
    }

    fn options(value: renderer::MotionOptions) {
        let _ = start_engine().tx.send(RenderCmd::Options(value));
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativeInit(
        _env: JNIEnv,
        _this: JObject,
    ) {
        init()
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativeSurfaceCreated(
        env: JNIEnv,
        _this: JObject,
        surface: JObject,
        width: jint,
        height: jint,
        _density: jfloat,
    ) {
        surface_created(env, surface, width, height)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativeSurfaceChanged(
        env: JNIEnv,
        _this: JObject,
        surface: JObject,
        width: jint,
        height: jint,
        _density: jfloat,
    ) {
        if let Some(window) = unsafe { NativeWindow::from_surface(env.get_raw(), surface.as_raw()) }
        {
            surface_changed(Some(window), width, height);
        }
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativeSurfaceDestroyed(
        _env: JNIEnv,
        _this: JObject,
    ) {
        surface_destroyed()
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativeSetMode(
        _env: JNIEnv,
        _this: JObject,
        mode: jint,
    ) {
        set_mode(mode)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativeSetBgMode(
        _env: JNIEnv,
        _this: JObject,
        bg_mode: jint,
    ) {
        set_bg_mode(bg_mode)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativeSetCoverArt(
        env: JNIEnv,
        _this: JObject,
        rgba_arr: JByteArray,
        width: jint,
        height: jint,
    ) {
        set_cover_art(env, rgba_arr, width, height)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativeSetPaused(
        _env: JNIEnv,
        _this: JObject,
        paused: jboolean,
    ) {
        set_paused(paused)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativeSetLiveLrc(
        env: JNIEnv,
        _this: JObject,
        title: JString,
        artist: JString,
        lrc: JString,
        position_ms: jlong,
        duration_ms: jlong,
        is_playing: jboolean,
        _source: JString,
    ) {
        set_lyrics(env, lrc, Some((title, artist)), position_ms, duration_ms, is_playing)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativeSyncPlayback(
        _env: JNIEnv,
        _this: JObject,
        position_ms: jlong,
        is_playing: jboolean,
    ) {
        sync_playback(position_ms, is_playing)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativePresentedFrames(
        _env: JNIEnv,
        _this: JObject,
    ) -> jlong {
        presented_frames()
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativePollStats(
        env: JNIEnv,
        _this: JObject,
    ) -> jfloatArray {
        poll_stats(env)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativePushPcm(
        env: JNIEnv,
        _this: JObject,
        samples: JFloatArray,
    ) {
        push_pcm(env, samples)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativeModeId(
        env: JNIEnv,
        _this: JObject,
        name: JString,
    ) -> jint {
        mode_id(env, name)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativeOptions(
        _env: JNIEnv,
        _this: JObject,
        intensity: jint,
        scale: jfloat,
        motion: jfloat,
        ca: jfloat,
        decor: jfloat,
        translation: jboolean,
        daylight: jboolean,
        serif: jboolean,
        bold: jboolean,
    ) {
        options(renderer::MotionOptions {
            translation: translation != 0,
            daylight: daylight != 0,
            serif: serif != 0,
            bold: bold != 0,
            ..motion_options(intensity, scale, motion, ca, decor)
        })
    }
}
