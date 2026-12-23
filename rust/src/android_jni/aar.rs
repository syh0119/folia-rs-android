//! Optional Java facade. Both JNI namespaces share the same DSO and render thread.
use super::*;
use jni::objects::JClass;

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_sodapulse_music_FoliaNative_nativeInit(
    _env: JNIEnv,
    _class: JClass,
) {
    init()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_sodapulse_music_FoliaNative_nativeSurfaceCreated(
    env: JNIEnv,
    _class: JClass,
    surface: JObject,
    width: jint,
    height: jint,
) {
    surface_created(env, surface, width, height)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_sodapulse_music_FoliaNative_nativeSurfaceChanged(
    _env: JNIEnv,
    _class: JClass,
    width: jint,
    height: jint,
) {
    surface_changed(None, width, height)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_sodapulse_music_FoliaNative_nativeSurfaceDestroyed(
    _env: JNIEnv,
    _class: JClass,
) {
    surface_destroyed()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_sodapulse_music_FoliaNative_nativeSetMode(
    _env: JNIEnv,
    _class: JClass,
    mode: jint,
) {
    set_mode(mode)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_sodapulse_music_FoliaNative_nativeSetBgMode(
    _env: JNIEnv,
    _class: JClass,
    bg_mode: jint,
) {
    set_bg_mode(bg_mode)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_sodapulse_music_FoliaNative_nativeSetCoverArt(
    env: JNIEnv,
    _class: JClass,
    rgba_arr: JByteArray,
    width: jint,
    height: jint,
) {
    set_cover_art(env, rgba_arr, width, height)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_sodapulse_music_FoliaNative_nativeSetPaused(
    _env: JNIEnv,
    _class: JClass,
    paused: jboolean,
) {
    set_paused(paused)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_sodapulse_music_FoliaNative_nativeSetLyrics(
    env: JNIEnv,
    _class: JClass,
    lrc: JString,
    position_ms: jlong,
    duration_ms: jlong,
    is_playing: jboolean,
) {
    set_lyrics(env, lrc, None, position_ms, duration_ms, is_playing)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_sodapulse_music_FoliaNative_nativeSyncPlayback(
    _env: JNIEnv,
    _class: JClass,
    position_ms: jlong,
    is_playing: jboolean,
) {
    sync_playback(position_ms, is_playing)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_sodapulse_music_FoliaNative_nativePresentedFrames(
    _env: JNIEnv,
    _class: JClass,
) -> jlong {
    presented_frames()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_sodapulse_music_FoliaNative_nativePollStats(
    env: JNIEnv,
    _class: JClass,
) -> jfloatArray {
    poll_stats(env)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_sodapulse_music_FoliaNative_nativePushPcm(
    env: JNIEnv,
    _class: JClass,
    samples: JFloatArray,
) {
    push_pcm(env, samples)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_sodapulse_music_FoliaNative_nativeModeId(
    env: JNIEnv,
    _class: JClass,
    name: JString,
) -> jint {
    mode_id(env, name)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_sodapulse_music_FoliaNative_nativeOptions(
    _env: JNIEnv,
    _class: JClass,
    intensity: jint,
    scale: jfloat,
    motion: jfloat,
    ca: jfloat,
    decor: jfloat,
) {
    options(motion_options(intensity, scale, motion, ca, decor))
}
