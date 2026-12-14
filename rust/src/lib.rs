mod analyser;
mod backgrounds_upstream;
mod fonts;
mod layout_extra;
mod lumiere_upstream;
mod lyrics;
mod modes;
mod nebbia_upstream;
mod quad;
#[cfg(target_os = "android")]
mod renderer;
mod shaders;
mod sonnet_upstream;
mod stability;

#[cfg(target_os = "android")]
mod android_jni {
use super::*;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use jni::objects::{JClass, JObject, JString};
use jni::sys::{jboolean, jfloat, jfloatArray, jint, jlong};
use jni::JNIEnv;
use ndk::native_window::NativeWindow;
use once_cell::sync::OnceCell;

use crate::backgrounds_upstream::BgMode;
use crate::renderer::{FoliaRenderer, VisualMode};

enum RenderCmd {
    SurfaceCreated { window: NativeWindow, width: u32, height: u32 },
    SurfaceChanged { window: NativeWindow, width: u32, height: u32 },
    SurfaceDestroyed(Arc<(Mutex<bool>, std::sync::Condvar)>),
    SetMode(VisualMode),
    Options(renderer::MotionOptions),
    SetBgMode(BgMode),
    SetCoverArt { rgba: Vec<u8>, width: u32, height: u32 },
    SetPaused(bool),
    Replay,
    SetLiveLrc {
        lrc: String,
        position_sec: f32,
        duration_ms: u64,
        is_playing: bool,
    },
    PushLiveLine {
        line: String,
        next_line: String,
        is_playing: bool,
    },
    SyncPlayback {
        position_sec: f32,
        is_playing: bool,
    },
    UseDemoSong,
}

struct SharedStats {
    fps_bits: AtomicU32,
    ms_bits: AtomicU32,
    time_bits: AtomicU32,
    dur_bits: AtomicU32,
    mode: AtomicU8,
    paused: AtomicBool,
}

struct EngineHandle {
    pcm: Mutex<rtrb::Producer<f32>>,
    tx: Sender<RenderCmd>,
    stats: Arc<SharedStats>,
}

static ENGINE: OnceCell<EngineHandle> = OnceCell::new();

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
            fps_bits: AtomicU32::new(0.0_f32.to_bits()),
            ms_bits: AtomicU32::new(0.0_f32.to_bits()),
            time_bits: AtomicU32::new(0.0_f32.to_bits()),
            dur_bits: AtomicU32::new(37.5_f32.to_bits()),
            mode: AtomicU8::new(0),
            paused: AtomicBool::new(false),
        });
        let (pcm, analyser) = analyser::Analyser::pair();
        let stats_bg = Arc::clone(&stats);

        thread::Builder::new()
            .name("folia-vk-render".to_string())
            .spawn(move || {
                let mut renderer = FoliaRenderer::new(analyser);
                stats_bg.dur_bits.store(renderer.song_duration().to_bits(), Ordering::Relaxed);
                let mut has_surface = false;

                let handle_cmd = |cmd: RenderCmd, renderer: &mut FoliaRenderer, has_surface: &mut bool| {
                    match cmd {
                        RenderCmd::SurfaceCreated { window, width, height } => {
                            renderer.set_surface(window, width, height);
                            *has_surface = true;
                        }
                        RenderCmd::SurfaceChanged { window, width, height } => {
                            let _ = window;
                            renderer.resize(width, height);
                            *has_surface = true;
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
                            stats_bg.mode.store(m as u8, Ordering::Relaxed);
                        }
                        RenderCmd::SetBgMode(bg) => {
                            renderer.set_bg_mode(bg);
                        }
                        RenderCmd::SetCoverArt { rgba, width, height } => {
                            renderer.set_cover_art(rgba, width, height);
                        }
                        RenderCmd::SetPaused(p) => {
                            renderer.paused = p;
                            stats_bg.paused.store(p, Ordering::Relaxed);
                        }
                        RenderCmd::Replay => {
                            renderer.song_time = 0.0;
                        }
                        RenderCmd::SetLiveLrc { lrc, position_sec, duration_ms, is_playing } => {
                            renderer.set_live_lrc(&lrc, position_sec, duration_ms, is_playing);
                            stats_bg.dur_bits.store(renderer.song_duration().to_bits(), Ordering::Relaxed);
                            stats_bg.paused.store(renderer.paused, Ordering::Relaxed);
                        }
                        RenderCmd::PushLiveLine { line, next_line, is_playing } => {
                            renderer.push_live_line(&line, &next_line, is_playing);
                            stats_bg.dur_bits.store(renderer.song_duration().to_bits(), Ordering::Relaxed);
                            stats_bg.paused.store(renderer.paused, Ordering::Relaxed);
                        }
                        RenderCmd::SyncPlayback { position_sec, is_playing } => {
                            renderer.sync_playback(position_sec, is_playing);
                            stats_bg.paused.store(renderer.paused, Ordering::Relaxed);
                        }
                        RenderCmd::UseDemoSong => {
                            renderer.use_demo_song();
                            stats_bg.dur_bits.store(renderer.song_duration().to_bits(), Ordering::Relaxed);
                            stats_bg.paused.store(renderer.paused, Ordering::Relaxed);
                        }
                    }
                };

                loop {
                    while let Ok(cmd) = rx.try_recv() {
                        handle_cmd(cmd, &mut renderer, &mut has_surface);
                    }

                    if has_surface {
                        let frame_t0 = std::time::Instant::now();
                        renderer.render_frame();
                        stats_bg.fps_bits.store(renderer.stats_fps.to_bits(), Ordering::Relaxed);
                        stats_bg.ms_bits.store(renderer.stats_frame_ms.to_bits(), Ordering::Relaxed);
                        stats_bg.time_bits.store(renderer.song_time.to_bits(), Ordering::Relaxed);
                        let effective_fps: u32 = if renderer.paused { 15 } else { 60 };
                        let budget = Duration::from_secs_f64(1.0 / f64::from(effective_fps));
                        let deadline = frame_t0 + budget;
                        while let Some(rem) = deadline.checked_duration_since(std::time::Instant::now()) {
                            match rx.recv_timeout(rem) {
                                Ok(cmd) => {
                                    let was_paused = renderer.paused;
                                    handle_cmd(cmd, &mut renderer, &mut has_surface);
                                    if !has_surface || (was_paused && !renderer.paused) {
                                        break;
                                    }
                                }
                                Err(_) => break,
                            }
                        }
                    } else if let Ok(cmd) = rx.recv_timeout(Duration::from_millis(16)) {
                        handle_cmd(cmd, &mut renderer, &mut has_surface);
                    }
                }
            })
            .expect("spawn render thread");

        EngineHandle { tx, stats, pcm: Mutex::new(pcm) }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativeInit(
    _env: JNIEnv,
    _class: JClass,
) {
    let _ = start_engine();
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativeSurfaceCreated(
    env: JNIEnv,
    _class: JClass,
    surface: JObject,
    width: jint,
    height: jint,
    _density: jfloat,
) {
    let eng = start_engine();
    if let Some(win) = unsafe { NativeWindow::from_surface(env.get_raw(), surface.as_raw()) } {
        let _ = eng.tx.send(RenderCmd::SurfaceCreated {
            window: win,
            width: width.max(64) as u32,
            height: height.max(64) as u32,
        });
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativeSurfaceChanged(
    env: JNIEnv,
    _class: JClass,
    surface: JObject,
    width: jint,
    height: jint,
    _density: jfloat,
) {
    let eng = start_engine();
    if let Some(win) = unsafe { NativeWindow::from_surface(env.get_raw(), surface.as_raw()) } {
        let _ = eng.tx.send(RenderCmd::SurfaceChanged {
            window: win,
            width: width.max(64) as u32,
            height: height.max(64) as u32,
        });
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativeSurfaceDestroyed(
    _env: JNIEnv,
    _class: JClass,
) {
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

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativeSetMode(
    _env: JNIEnv,
    _class: JClass,
    mode: jint,
) {
    let eng = start_engine();
    let m = VisualMode::from_i32(mode);
    let _ = eng.tx.send(RenderCmd::SetMode(m));
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativeSetBgMode(
    _env: JNIEnv,
    _class: JClass,
    bg_mode: jint,
) {
    let eng = start_engine();
    let _ = eng.tx.send(RenderCmd::SetBgMode(BgMode::from_i32(bg_mode)));
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativeSetCoverArt(
    env: JNIEnv,
    _class: JClass,
    rgba_arr: jni::objects::JByteArray,
    width: jint,
    height: jint,
) {
    if width <= 0 || height <= 0 {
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

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativeSetPaused(
    _env: JNIEnv,
    _class: JClass,
    paused: jboolean,
) {
    let eng = start_engine();
    let _ = eng.tx.send(RenderCmd::SetPaused(paused != 0));
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativeReplay(
    _env: JNIEnv,
    _class: JClass,
) {
    let eng = start_engine();
    let _ = eng.tx.send(RenderCmd::Replay);
}

fn get_jstring(env: &mut JNIEnv, s: &JString) -> String {
    env.get_string(s)
        .map(|js| js.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativeSetLiveLrc(
    mut env: JNIEnv,
    _class: JClass,
    _title: JString,
    _artist: JString,
    lrc: JString,
    position_ms: jlong,
    duration_ms: jlong,
    is_playing: jboolean,
    _source: JString,
) {
    let eng = start_engine();
    let lrc_str = get_jstring(&mut env, &lrc);
    let _ = eng.tx.send(RenderCmd::SetLiveLrc {
        lrc: lrc_str,
        position_sec: (position_ms.max(0) as f32) / 1000.0,
        duration_ms: duration_ms.max(0) as u64,
        is_playing: is_playing != 0,
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativePushLiveLine(
    mut env: JNIEnv,
    _class: JClass,
    _title: JString,
    _artist: JString,
    line: JString,
    next_line: JString,
    is_playing: jboolean,
    _source: JString,
) {
    let eng = start_engine();
    let line_str = get_jstring(&mut env, &line);
    let next_str = get_jstring(&mut env, &next_line);
    let _ = eng.tx.send(RenderCmd::PushLiveLine {
        line: line_str,
        next_line: next_str,
        is_playing: is_playing != 0,
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativeSyncPlayback(
    _env: JNIEnv,
    _class: JClass,
    position_ms: jlong,
    is_playing: jboolean,
) {
    let eng = start_engine();
    let _ = eng.tx.send(RenderCmd::SyncPlayback {
        position_sec: (position_ms.max(0) as f32) / 1000.0,
        is_playing: is_playing != 0,
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativeUseDemoSong(
    _env: JNIEnv,
    _class: JClass,
) {
    let eng = start_engine();
    let _ = eng.tx.send(RenderCmd::UseDemoSong);
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativePollStats(
    env: JNIEnv,
    _class: JClass,
) -> jfloatArray {
    let eng = start_engine();
    let arr = env.new_float_array(6).unwrap();
    let data = [
        f32::from_bits(eng.stats.fps_bits.load(Ordering::Relaxed)),
        f32::from_bits(eng.stats.ms_bits.load(Ordering::Relaxed)),
        f32::from_bits(eng.stats.time_bits.load(Ordering::Relaxed)),
        f32::from_bits(eng.stats.dur_bits.load(Ordering::Relaxed)),
        eng.stats.mode.load(Ordering::Relaxed) as f32,
        if eng.stats.paused.load(Ordering::Relaxed) { 1.0 } else { 0.0 },
    ];
    let _ = env.set_float_array_region(&arr, 0, &data);
    arr.into_raw()
}

/// The audio thread never waits for Vulkan or allocates a render command.
#[unsafe(no_mangle)]
pub extern "C" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativePushPcm(
    env: JNIEnv, _class: JClass, samples: jni::objects::JFloatArray,
) {
    let Some(engine) = ENGINE.get() else { return };
    let Ok(mut producer) = engine.pcm.try_lock() else { return };
    let mut block = [0.0f32; 512];
    if matches!(env.get_array_length(&samples), Ok(512))
        && env.get_float_array_region(&samples, 0, &mut block).is_ok() {
        analyser::push_samples(&mut producer, &block);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativeModeId(
    mut env: JNIEnv, _class: JClass, name: JString,
) -> jint {
    VisualMode::named(&get_jstring(&mut env, &name)).map_or(-1, |m| m as jint)
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_sodapulse_foliarsdemo_NativeBridge_nativeOptions(
    _env: JNIEnv, _class: JClass, intensity: jint, scale: jfloat, motion: jfloat, ca: jfloat, decor: jfloat,
    translation: jboolean, daylight: jboolean, serif: jboolean, bold: jboolean,
) {
    let _ = start_engine().tx.send(RenderCmd::Options(renderer::MotionOptions {
        translation: translation != 0, daylight: daylight != 0, serif: serif != 0, bold: bold != 0,
        intensity: intensity.clamp(0, 2), font_scale: scale.clamp(0.5, 2.0),
        motion: motion.clamp(0.0, 2.5), ca: ca.clamp(0.0, 2.5), decor: decor.clamp(0.0, 2.5),
    }));
}
}
