//! Machi (町景) — native port of upstream Web `VisualizerMachi.js` & `createMachiRuntime.js`.
//!
//! 3 full procedural 3D dioramas (`Konbini`, `Station`, `Kowloon`) on a 12x12 stepped plinth:
//!   - 1024x1024 directional shadow depth pass + wet concrete/asphalt planar reflection + rain ripples
//!   - Stepped 3-band toon shading + hemisphere lighting + 16 point/spot lights + snow cover
//!   - Audio-onset beat engine (`MachiBeatEngine`, zero periodic shake), animated doors/fans/bulbs/traffic cars
//!   - CPU-rasterized 2048x1024 sign/flag/poster/motel atlas, 3-row karaoke LyricScreen (`Jo`),
//!     2048x64 dot-matrix LED ticker (`Eo`), Station 7-segment fuel pylon (`Rl`), Kowloon Hologram (`Dc`)
//!   - Post-process (`Hr`): Depth-edge ink outline, mist & clouds, 5-mip bloom, 1/4-res light streaks,
//!     aperture + tilt-shift separable Bokeh DoF, chromatic aberration, stars, vignette, grain, neutral tone mapping.

pub mod geom3d;
pub mod gpu;
pub mod palette;
pub mod scene_common;
pub mod scene_konbini;
pub mod scene_kowloon;
pub mod scene_station;
pub mod text_atlas;

use folia_core::AudioFrame;
use glam::{Mat4, Vec3};

use crate::fonts::GlyphAtlas;
use crate::lyrics::LyricSong;
use crate::modes::MotionOptions;
use crate::upstream_glow::{font_style_for, theme_for};

use geom3d::{MachiCamera, MeshInstance};
use gpu::{
    BatchUniformData, DrawCall, InstancedDrawCall, MachiFramePlan, MachiGpu, PostUniformData,
    SceneGlobalsUniform, TextureSlot, textured_face_mode,
};
use palette::{
    BeatState, BoardTarget, EnvironmentLook, EnvironmentState, FocusMode, MachiBeatEngine,
    MachiPalette, MachiTuning, ResolvedScene, collect_lightning_times, eval_derived_sky,
    eval_flicker, eval_lens_params, eval_lightning, eval_look, eval_sun_dir, format_ticker_text,
    mix_linear, mul_linear, resolve_board_target, resolve_scene, role_gloss, target_environment,
};
use scene_common::{
    BuiltMachiStage, LightGroupKind, TexturedKind, eval_traffic_car,
};
use scene_konbini::build_konbini_stage;
use scene_kowloon::build_kowloon_stage;
use scene_station::build_station_stage;
use text_atlas::{
    RgbaCanvas, ScreenLayout, SignUvRects, build_hologram_canvas, build_led_strip_canvas,
    build_lyric_screen_canvas, build_sign_atlas, draw_station_pylon_canvas,
};

fn song_seed(song: &LyricSong) -> String {
    let t = song.source.title.as_deref().unwrap_or("").trim();
    let a = song.source.artist.as_deref().unwrap_or("").trim();
    if t.is_empty() && a.is_empty() {
        "machi-default".to_string()
    } else if a.is_empty() {
        t.to_string()
    } else {
        format!("{t}::{a}")
    }
}

// engine/lyricScreen.ts applies a new board immediately on a paused seek.
const SWITCH_SECONDS: f32 = 0.30;

fn eval_door_openness(
    events: &[f32],
    t: f32,
    door_interval: f32,
    door_phase: f32,
    no_lyrics: bool,
) -> f32 {
    let open = 0.7f32;
    let hold = 2.6f32;
    let close = 0.85f32;
    let ease_in_out = |x: f32| {
        if x < 0.5 {
            4.0 * x * x * x
        } else {
            1.0 - (-2.0 * x + 2.0).powi(3) * 0.5
        }
    };
    let mut dt = f32::INFINITY;
    if no_lyrics || events.is_empty() {
        let phase = t / door_interval.max(1.0) + door_phase;
        dt = (phase - phase.floor()) * door_interval.max(1.0);
    } else {
        for &ev in events.iter().rev() {
            if ev <= t {
                dt = t - ev;
                break;
            }
        }
    }
    if dt < 0.0 || dt >= open + hold + close {
        0.0
    } else if dt < open {
        ease_in_out(dt / open)
    } else if dt < open + hold {
        1.0
    } else {
        1.0 - ease_in_out((dt - open - hold) / close)
    }
}

fn eval_hazard_blink(t: f32, seed: &str) -> bool {
    let slot = (t / 18.0).floor() as i32;
    let h = palette::hash_seed(&format!("hazard:{seed}"));
    if palette::seeded_unit(h, slot, 33) > 0.5 {
        return false;
    }
    let dt = t - slot as f32 * 18.0 - palette::seeded_unit(h, slot, 66) * 10.0;
    if dt < 0.0 || dt > 6.0 {
        false
    } else {
        ((dt * 2.8).floor() as i32) % 2 == 0
    }
}

pub struct MachiCpuState {
    pub tuning: MachiTuning,
    pub song_rev: u64,
    pub seed: String,
    pub scene: ResolvedScene,
    pub daylight_opt: bool,
    serif: bool,
    pub pal: MachiPalette,
    pub stage: BuiltMachiStage,
    pub sign_uvs: SignUvRects,
    pub sign_atlas: RgbaCanvas,
    pub env: EnvironmentState,
    pub look: EnvironmentLook,
    pub lightning_times: Vec<f32>,
    pub beat_engine: MachiBeatEngine,
    pub ambient_time: f32,
    pub motion_time: f32,
    pub chorus: f32,
    pub board_target: Option<BoardTarget>,
    pub screen_layout: Option<ScreenLayout>,
    pub switch_elapsed: f32,
    pub led_scroll: f32,
    pub last_pylon_key: (i32, i32, i32),
    pub pylon_canvas: RgbaCanvas,
    pub shadow_dirty: bool,
    pub last_shadow_dir: Vec3,
    pub last_door_shadow: f32,
}

impl MachiCpuState {
    pub fn new(song: &LyricSong, options: MotionOptions, atlas: &mut GlyphAtlas) -> Self {
        let tuning = MachiTuning::default();
        let seed = song_seed(song);
        let scene = resolve_scene(&tuning, &seed);
        let theme = theme_for(options.daylight);
        let pal = MachiPalette::build(&theme, &seed, scene);
        let font_style = font_style_for(options, false);
        let (sign_atlas, sign_uvs) = build_sign_atlas(atlas, font_style, &pal, song, scene, &seed);
        let stage = match scene {
            ResolvedScene::Konbini => build_konbini_stage(&seed, &song.lines, &sign_uvs),
            ResolvedScene::Station => build_station_stage(&seed, &sign_uvs),
            ResolvedScene::Kowloon => build_kowloon_stage(&seed, &sign_uvs),
        };
        let env = target_environment(&tuning, options, &seed);
        let look = eval_look(&env);
        let lightning_times = collect_lightning_times(&song.lines);

        Self {
            tuning,
            song_rev: song.revision,
            seed,
            scene,
            daylight_opt: options.daylight,
            serif: options.serif,
            pal,
            stage,
            sign_uvs,
            sign_atlas,
            env,
            look,
            lightning_times,
            beat_engine: MachiBeatEngine::default(),
            ambient_time: 0.0,
            motion_time: 0.0,
            chorus: 0.0,
            board_target: None,
            screen_layout: None,
            switch_elapsed: 1.0,
            led_scroll: 0.0,
            last_pylon_key: (-1, -1, -1),
            pylon_canvas: RgbaCanvas::new(360, 720),
            shadow_dirty: true,
            last_shadow_dir: Vec3::ZERO,
            last_door_shadow: 0.0,
        }
    }

    pub fn prepare(
        &mut self,
        song: &LyricSong,
        width: u32,
        height: u32,
        song_time: f32,
        dt: f32,
        audio: &AudioFrame,
        paused: bool,
        options: MotionOptions,
        atlas: &mut GlyphAtlas,
        has_custom_bg: bool,
        _swap_is_srgb: bool,
    ) -> (
        MachiFramePlan,
        f32,
        BeatState,
        MachiCamera,
        bool,
        Option<RgbaCanvas>,
        Option<RgbaCanvas>,
        Option<RgbaCanvas>,
        Option<RgbaCanvas>,
        Option<RgbaCanvas>,
    ) {
        let rev = song.revision;
        let seed = song_seed(song);
        let next_scene = resolve_scene(&self.tuning, &seed);
        let mut rebuilt_stage = false;
        let mut new_sign_atlas = None;

        // A fresh lyric payload can retime words without changing any line bounds.
        if rev != self.song_rev || self.seed != seed || next_scene != self.scene
            || options.daylight != self.daylight_opt || options.serif != self.serif
        {
            self.song_rev = rev;
            self.seed = seed.clone();
            self.scene = next_scene;
            self.daylight_opt = options.daylight;
            self.serif = options.serif;
            let theme = theme_for(options.daylight);
            self.pal = MachiPalette::build(&theme, &self.seed, self.scene);
            let font_style = font_style_for(options, false);
            let (sa, suvs) = build_sign_atlas(atlas, font_style, &self.pal, song, self.scene, &self.seed);
            self.sign_uvs = suvs;
            self.sign_atlas = sa.clone();
            new_sign_atlas = Some(sa);
            self.stage = match self.scene {
                ResolvedScene::Konbini => build_konbini_stage(&self.seed, &song.lines, &self.sign_uvs),
                ResolvedScene::Station => build_station_stage(&self.seed, &self.sign_uvs),
                ResolvedScene::Kowloon => build_kowloon_stage(&self.seed, &self.sign_uvs),
            };
            self.env = target_environment(&self.tuning, options, &self.seed);
            self.look = eval_look(&self.env);
            self.lightning_times = collect_lightning_times(&song.lines);
            self.beat_engine.reset();
            self.board_target = None;
            self.screen_layout = None;
            self.last_pylon_key = (-1, -1, -1);
            self.shadow_dirty = true;
            rebuilt_stage = true;
        }

        let safe_dt = if paused { 0.0 } else { dt.clamp(0.0, 0.05) };
        if !paused {
            self.ambient_time += safe_dt;
            if self.tuning.motion && options.motion > 0.05 {
                self.motion_time += safe_dt * self.tuning.motion_speed * options.motion.max(0.2);
            }
        }

        let (audio_pow, beat) = self.beat_engine.step(
            song_time,
            safe_dt,
            audio,
            paused,
            self.env.wetness,
            self.tuning.simulated_beat,
        );

        let show_text = true;
        let target = resolve_board_target(&song.lines, song_time, show_text);
        let target_changed = self.board_target != Some(target);
        let mut new_lyric_screen = None;
        let mut new_led_ticker = None;
        let mut new_hologram = None;
        let mut new_pylon = None;

        let font_style = font_style_for(options, false);
        if target_changed {
            let immediate = paused || self.board_target.is_none();
            self.board_target = Some(target);
            self.switch_elapsed = if immediate { SWITCH_SECONDS } else { 0.0 };
            let screen_aspect = self
                .stage
                .textured_faces
                .iter()
                .find(|f| f.kind == TexturedKind::LyricScreen)
                .map(|f| f.width / f.height.max(0.1))
                .unwrap_or(2.2);
            let (sc, layout) = build_lyric_screen_canvas(
                atlas,
                font_style,
                target,
                &song.lines,
                song,
                &self.pal,
                screen_aspect,
            );
            self.screen_layout = Some(layout);
            new_lyric_screen = Some(sc);

            let ticker_txt = format_ticker_text(target, &song.lines, song, self.stage.led_fallback_title);
            let (lc, used) = build_led_strip_canvas(atlas, font_style, &ticker_txt);
            let _ = used; // encoded proportionally into led shader scroll/used below
            new_led_ticker = Some(lc);
            self.led_scroll = 0.0;

            if self.scene == ResolvedScene::Kowloon {
                new_hologram = Some(build_hologram_canvas(atlas, font_style, target, &song.lines, song));
            }
        } else if !paused && self.switch_elapsed < SWITCH_SECONDS {
            self.switch_elapsed += safe_dt.max(1.0 / 120.0);
        }

        let is_chorus = match target {
            BoardTarget::Line(i) => song
                .lines
                .get(i)
                .is_some_and(palette::is_chorus_line),
            BoardTarget::Card => false,
        };
        let chorus_target = if is_chorus { 1.0 } else { 0.0 };
        self.chorus += (chorus_target - self.chorus) * (1.0 - (-safe_dt * 2.5).exp());

        if self.scene == ResolvedScene::Station {
            let line_idx = match target {
                BoardTarget::Line(i) => i as i32,
                BoardTarget::Card => -1,
            };
            let pk = (song_time.floor() as i32, song.duration.floor() as i32, line_idx);
            if pk != self.last_pylon_key {
                self.last_pylon_key = pk;
                draw_station_pylon_canvas(
                    atlas,
                    font_style,
                    &self.pal,
                    song_time,
                    song.duration,
                    line_idx,
                    &mut self.pylon_canvas,
                );
                new_pylon = Some(self.pylon_canvas.clone());
            }
        }

        let intensity_mul = match options.intensity {
            0 => 0.55,
            1 => 1.0,
            _ => 1.35,
        };

        let rain_active = self.env.rain * (0.62 + 0.22 * audio_pow + 0.12 * self.chorus) * intensity_mul;
        let snow_active = self.env.snow * (0.75 + 0.25 * intensity_mul);
        let flash = if paused || self.env.rain < 0.5 {
            0.0
        } else {
            eval_lightning(&self.lightning_times, song_time) * self.env.rain
        };

        let derived = eval_derived_sky(&self.pal, &self.env, &self.look);
        let [sky_top, sky_bot, hemi_sky, hemi_ground, moon_col] = derived;

        let sun_dir = eval_sun_dir(self.env.daylight);
        if (sun_dir - self.last_shadow_dir).length() > 0.012 {
            self.last_shadow_dir = sun_dir;
            self.shadow_dirty = true;
        }
        let door_openness = eval_door_openness(
            &self.stage.door_events,
            song_time,
            self.stage.door_interval,
            self.stage.door_phase,
            song.lines.is_empty(),
        );
        if (door_openness - self.last_door_shadow).abs() > 0.06 {
            self.last_door_shadow = door_openness;
            self.shadow_dirty = true;
        }

        let w_px = width.max(2) as f32;
        let h_px = height.max(2) as f32;
        let aspect = w_px / h_px;
        let cam_motion = self.tuning.motion && options.motion > 0.05;
        let cam = MachiCamera::from_framing(
            &self.stage.framing_points,
            self.stage.default_view.clone(),
            aspect,
            cam_motion,
            self.motion_time,
        );
        let (mirror_vp, reflect_mat) = cam.mirror_view_proj(self.stage.reflection_plane_y);

        let shadow_view = Mat4::look_at_rh(sun_dir * 17.0, Vec3::ZERO, Vec3::Y);
        let shadow_proj = Mat4::orthographic_rh(-9.5, 9.5, -9.5, 9.5, 1.0, 40.0);
        let shadow_vp = shadow_proj * shadow_view;

        let sun_int = self.look.sun_intensity * (1.0 + 1.2 * flash);
        let hemi_int = self.look.hemi_intensity * (1.0 + 1.5 * flash);
        let flicker = if paused {
            1.0
        } else {
            eval_flicker(self.ambient_time, &self.seed, 1.0)
        };
        let env_day = self.env.daylight;
        let inv_day = 1.0 - env_day;

        // LED scroll advance
        let ticker_len_ratio = {
            let txt = format_ticker_text(target, &song.lines, song, self.stage.led_fallback_title);
            ((txt.chars().count() as f32 * 48.0 + 96.0) / 2048.0).clamp(0.15, 1.0)
        };
        if !paused {
            self.led_scroll = (self.led_scroll + safe_dt * 70.0 / (ticker_len_ratio * 2048.0).max(1.0)).fract();
        }

        // Dynamic lights (`lights`)
        let mut light_count = 0usize;
        let mut lights_pos = [[0.0f32; 4]; 16];
        let mut lights_dir = [[0.0f32; 4]; 16];
        let mut lights_col = [[0.0f32; 4]; 16];

        let int_flicker = if paused {
            1.0
        } else if self.scene == ResolvedScene::Kowloon {
            eval_flicker(self.ambient_time + 4.2, &format!("{}:lamp", self.seed), 0.45)
        } else {
            eval_flicker(self.ambient_time + 3.1, &format!("{}:street", self.seed), 0.45)
        };
        let street_lvl = self.look.street_lamps * (0.75 + 0.25 * int_flicker);
        let canopy_flicker = eval_flicker(self.ambient_time + 1.7, &format!("{}:canopy", self.seed), 0.4);
        let neon_lvl = match self.scene {
            ResolvedScene::Kowloon => (0.25 + 0.75 * inv_day) * (0.85 + 0.15 * flicker) * beat.neon,
            _ => self.look.artificial * (0.8 + 0.2 * flicker) * beat.neon,
        };
        let warm_p = self.look.artificial * beat.warm;
        let canopy_lvl = (0.85 + 0.15 * canopy_flicker) * (1.0 + 0.08 * self.chorus) * warm_p;
        let interior_lvl = (1.0 + 0.1 * self.chorus + 0.06 * door_openness) * warm_p;
        let screen_lvl = (1.0 - 0.8 * env_day) * (1.0 + 0.2 * self.chorus);

        // The ambient city light adds the same irradiance to every
        // normal. Fold it into both hemispheres without an extra uniform.
        let (hemi_sky, hemi_ground) = if self.scene == ResolvedScene::Kowloon {
            let scale = 1.1 * neon_lvl * (1.0 - 0.85 * env_day) * (1.0 + beat.thump);
            let city = Vec3::from(self.pal.get("cityGlow")) * (scale / hemi_int.max(1e-5));
            ((Vec3::from(hemi_sky) + city).to_array(), (Vec3::from(hemi_ground) + city).to_array())
        } else {
            (hemi_sky, hemi_ground)
        };
        for l in &self.stage.lights {
            if light_count >= 16 {
                break;
            }
            let mul = match l.kind {
                LightGroupKind::Interior => interior_lvl,
                LightGroupKind::Street => street_lvl,
                LightGroupKind::Neon => neon_lvl,
                LightGroupKind::Vending => self.look.artificial * 0.9,
                LightGroupKind::Screen => screen_lvl,
                LightGroupKind::Holo => 1.0 - 0.85 * env_day,
                LightGroupKind::Stall => 0.3 + 0.7 * self.look.street_lamps,
                LightGroupKind::Canopy => canopy_lvl,
            };
            let base_c = self.pal.get(l.key);
            let intensity = l.base_intensity * mul;
            lights_pos[light_count] = [l.pos.x, l.pos.y, l.pos.z, l.distance];
            lights_dir[light_count] = [l.dir.x, l.dir.y, l.dir.z, l.cos_cut];
            lights_col[light_count] = [
                base_c[0] * intensity,
                base_c[1] * intensity,
                base_c[2] * intensity,
                l.penumbra,
            ];
            light_count += 1;
        }

        // Rain / Snow / Wind
        let wind_x = self.stage.wind_yaw.sin() * self.stage.wind_slant;
        let wind_z = self.stage.wind_yaw.cos() * self.stage.wind_slant;
        let ppu = cam.pixels_per_unit(h_px);
        let rain_u = if self.env.rain > 0.02 {
            (0.45 + 0.5 * rain_active).min(1.0)
        } else {
            0.0
        };
        let rain_c = self.env.rain.min(1.0);
        let rain_norm = rain_c.max(0.15);
        let mut roofs = [[0.0f32; 4]; 4];
        let mut roof_y = [0.0f32; 4];
        for (i, r) in self.stage.roofs.iter().take(4).enumerate() {
            roofs[i] = [r.x0, r.z0, r.x1, r.z1];
            roof_y[i] = r.y;
        }
        let glints = [
            [self.stage.glints[0].pos.x, self.stage.glints[0].pos.y, self.stage.glints[0].pos.z, self.stage.glints[0].radius],
            [self.stage.glints[1].pos.x, self.stage.glints[1].pos.y, self.stage.glints[1].pos.z, self.stage.glints[1].radius],
            [self.stage.glints[2].pos.x, self.stage.glints[2].pos.y, self.stage.glints[2].pos.z, self.stage.glints[2].radius],
        ];
        let reflect_strength = if self.env.wetness > 0.02 {
            0.22 + 0.55 * inv_day
        } else {
            0.0
        };
        let view_up_v = (cam.view.transform_vector3(Vec3::Y)).normalize_or(Vec3::Y);
        let street_col = self.pal.get("streetLight");
        let glint_col = mix_linear([0.85, 0.90, 1.0], street_col, 0.45);
        let rain_col = mix_linear(sky_bot, [0.80, 0.88, 1.0], 0.35);

        let main_globals = SceneGlobalsUniform {
            view_proj: cam.view_proj.to_cols_array_2d(),
            view_mat: cam.view.to_cols_array_2d(),
            shadow_vp: shadow_vp.to_cols_array_2d(),
            reflect_mat: reflect_mat.to_cols_array_2d(),
            sun_dir_int: [sun_dir.x, sun_dir.y, sun_dir.z, sun_int],
            moon_color: [moon_col[0], moon_col[1], moon_col[2], 1.0],
            hemi_sky: [hemi_sky[0], hemi_sky[1], hemi_sky[2], hemi_int],
            hemi_ground: [hemi_ground[0], hemi_ground[1], hemi_ground[2], env_day],
            snow_params: [
                self.env.snow_cover,
                self.env.wetness,
                self.ambient_time,
                rain_u,
            ],
            snow_color: [0.85, 0.88, 0.95, self.stage.puddle_amount],
            view_up: [view_up_v.x, view_up_v.y, view_up_v.z, reflect_strength],
            sky_bottom: [sky_bot[0], sky_bot[1], sky_bot[2], ppu],
            puddle_wind: [self.stage.puddle_offset[0], self.stage.puddle_offset[1], wind_x, wind_z],
            kick_center_half: [
                self.stage.focus_point.x,
                self.stage.focus_point.z,
                self.stage.half_extent,
                self.stage.ground_y,
            ],
            kick_age: beat.kick_ages,
            kick_amp: beat.kick_amps,
            roofs,
            roof_y,
            glints,
            weather_params: [
                (rain_active * 4.0).min(1.0) * (0.35 + 0.65 * rain_norm),
                (rain_active * 4.0).min(1.0) * (0.30 + 0.70 * rain_norm),
                (snow_active * 1.1).min(1.0),
                1.0 - 0.9 * env_day,
            ],
            weather_color0: [rain_col[0], rain_col[1], rain_col[2], (self.env.wetness * 1.2).min(1.0)],
            weather_color1: [glint_col[0], glint_col[1], glint_col[2], (0.35 + 0.5 * rain_active).min(0.85)],
            weather_color2: [rain_col[0], rain_col[1], rain_col[2], 1.0],
            weather_color3: [rain_col[0], rain_col[1], rain_col[2], wind_x],
            weather_color4: [0.90, 0.93, 0.98, 0.0],
            light_count: [light_count as u32, 0, 0, 0],
            lights_pos,
            lights_dir,
            lights_col,
        };

        let mut mirror_globals = main_globals;
        mirror_globals.view_proj = mirror_vp.to_cols_array_2d();
        mirror_globals.view_up[3] = 0.0;
        mirror_globals.weather_color4[3] = 1.0;

        let plan = MachiFramePlan {
            main_globals,
            mirror_globals,
            sky_top_linear: sky_top,
            sky_bot_linear: sky_bot,
            render_reflection: self.env.wetness > 0.02,
            update_shadow: self.shadow_dirty,
            rain_visible: rain_active > 0.01,
            snow_visible: snow_active > 0.01,
            drip_visible: self.env.wetness > 0.05 && !self.stage.drips.is_empty(),
            dof_active: false,
            bokeh_level: 0,
            bloom_enabled: false,
            streak_enabled: false,
            cutout_mode: has_custom_bg,
            post_base: PostUniformData::default(),
            toon_draws: Vec::new(),
            instanced_draws: Vec::new(),
            wet_draws: Vec::new(),
            glow_draws: Vec::new(),
            reflection_window: None,
            glass_draws: Vec::new(),
            textured_opaque: Vec::new(),
            textured_add: Vec::new(),
            pool_shadow_draws: Vec::new(),
            pool_add_draws: Vec::new(),
            cone_draws: Vec::new(),
            instances_data: Vec::new(),
        };

        (
            plan,
            audio_pow,
            beat,
            cam,
            rebuilt_stage,
            new_sign_atlas,
            new_lyric_screen,
            new_led_ticker,
            new_hologram,
            new_pylon,
        )
    }

    pub fn populate_draws(
        &self,
        plan: &mut MachiFramePlan,
        gpu: &MachiGpu,
        song_time: f32,
        audio_pow: f32,
        paused: bool,
        options: MotionOptions,
        width: u32,
        height: u32,
        beat: &BeatState,
        cam: &MachiCamera,
        has_custom_bg: bool,
        swap_is_srgb: bool,
    ) {
        let Some(mesh) = gpu.stage_mesh.as_ref() else {
            return;
        };
        let env_day = self.env.daylight;
        let inv_day = 1.0 - env_day;
        let flicker = if paused { 1.0 } else { eval_flicker(self.ambient_time, &self.seed, 1.0) };
        let sign_levels = if self.scene == ResolvedScene::Kowloon {
            scene_kowloon::signs::levels(&self.seed, self.ambient_time, self.look.artificial, self.chorus, flicker, paused)
        } else {
            [1.0; 3]
        };
        let warm_p = self.look.artificial * beat.warm;

        // 1. Static Toon Batches
        for (i, tb) in self.stage.toon_batches.iter().enumerate() {
            let col = self.pal.get(tb.role);
            let gloss = role_gloss(tb.role);
            let mut b = BatchUniformData::default();
            b.color_level = [col[0], col[1], col[2], 1.0];
            b.gloss_flags = [gloss[0], gloss[1], 0.0, 0.0];
            plan.toon_draws.push(DrawCall {
                slice: mesh.toon_slices[i],
                batch: b,
                tex: TextureSlot::White,
                cast_shadow: tb.cast_shadow,
                reflect: tb.reflect,
            });
        }

        // 2. Doors (Konbini)
        let door_open = eval_door_openness(
            &self.stage.door_events,
            song_time,
            self.stage.door_interval,
            self.stage.door_phase,
            false,
        );
        for (i, d) in self.stage.doors.iter().enumerate() {
            let x = d.closed_x + d.direction * 0.86 * door_open;
            let m = Mat4::from_translation(Vec3::new(x, d.y, d.z)).to_cols_array_2d();
            let metal_col = self.pal.get("darkMetal");
            let metal_gl = role_gloss("darkMetal");
            let mut db = BatchUniformData::default();
            db.model = m;
            db.color_level = [metal_col[0], metal_col[1], metal_col[2], 1.0];
            db.gloss_flags = [metal_gl[0], metal_gl[1], 0.0, 0.0];
            plan.toon_draws.push(DrawCall {
                slice: mesh.door_slices[i].0,
                batch: db,
                tex: TextureSlot::White,
                cast_shadow: true,
                reflect: true,
            });

            let g_col = self.pal.get("glassTint");
            let mut gb = BatchUniformData::default();
            gb.model = m;
            gb.color_level = [g_col[0], g_col[1], g_col[2], 0.32];
            gb.gloss_flags = [0.45, 0.80, 0.0, 0.0];
            plan.glass_draws.push(DrawCall {
                slice: mesh.door_slices[i].1,
                batch: gb,
                tex: TextureSlot::White,
                cast_shadow: false,
                reflect: false,
            });
        }

        // 3. Fans
        for (i, f) in self.stage.fans.iter().enumerate() {
            let rot_z = -self.ambient_time * (self.stage.fan_speed + i as f32 * 0.37) * std::f32::consts::TAU;
            let m = Mat4::from_translation(f.pos)
                * Mat4::from_rotation_y(f.rot_y)
                * Mat4::from_rotation_z(rot_z);
            let col = self.pal.get("darkMetal");
            let mut fb = BatchUniformData::default();
            fb.model = m.to_cols_array_2d();
            fb.color_level = [col[0], col[1], col[2], 1.0];
            fb.gloss_flags = [0.16, 0.42, 0.0, 0.0];
            plan.toon_draws.push(DrawCall {
                slice: mesh.fan_slices[i],
                batch: fb,
                tex: TextureSlot::White,
                cast_shadow: true,
                reflect: false,
            });
        }

        // 4. Static Glass
        if mesh.glass_slice.index_count > 0 {
            let mut gb = BatchUniformData::default();
            let col = self.pal.get("glassTint");
            let mul = if self.scene == ResolvedScene::Kowloon {
                (0.28 + 0.6 * inv_day) * beat.warm
            } else {
                1.0
            };
            gb.color_level = [col[0] * mul, col[1] * mul, col[2] * mul, 0.36];
            gb.gloss_flags = [0.45, 0.80, 0.0, 0.0];
            plan.glass_draws.push(DrawCall {
                slice: mesh.glass_slice,
                batch: gb,
                tex: TextureSlot::White,
                cast_shadow: false,
                reflect: false,
            });
        }

        // 5. Instanced props (shelves/bottles/cans + marquee bulbs)
        for (bi, ib) in self.stage.instanced_batches.iter().enumerate() {
            let start = plan.instances_data.len() as u32;
            for ins in &ib.instances {
                let mut c = self.pal.get(ins.color_role);
                c[0] *= ins.shade;
                c[1] *= ins.shade;
                c[2] *= ins.shade;
                let mut mi = MeshInstance::from_mat4(ins.mat, c, ib.gloss);
                mi.gloss[2] = match (ib.unlit_glow, self.scene) {
                    (true, ResolvedScene::Kowloon) => (0.28 + 0.6 * palette::smoothstep(0.65, 0.2, env_day)) * beat.warm,
                    (true, _) => 1.4,
                    _ => ins.shade,
                };
                mi.gloss[3] = if ib.unlit_glow { 1.0 } else { 0.0 };
                plan.instances_data.push(mi);
            }
            plan.instanced_draws.push(InstancedDrawCall {
                slice: mesh.instanced_slices[bi],
                inst_start: start,
                inst_count: ib.instances.len() as u32,
                cast_shadow: ib.cast_shadow,
                reflect: ib.reflect,
            });
        }

        // Motel Marquee bulbs (`gloss.w = 2.0` -> marquee pulse in shader)
        if !self.stage.bulbs.is_empty() {
            let start = plan.instances_data.len() as u32;
            let bulb_col = self.pal.get("motelBulb");
            let b_gain = self.look.artificial * beat.neon;
            for (bi, &bp) in self.stage.bulbs.iter().enumerate() {
                let mut mi = MeshInstance::from_mat4(
                    Mat4::from_translation(bp),
                    bulb_col,
                    [b_gain, 0.0],
                );
                mi.gloss[2] = bi as f32;
                mi.gloss[3] = 2.0; // marquee bulb shader path
                plan.instances_data.push(mi);
            }
            plan.instanced_draws.push(InstancedDrawCall {
                slice: mesh.bulb_slice,
                inst_start: start,
                inst_count: self.stage.bulbs.len() as u32,
                cast_shadow: false,
                reflect: true,
            });
        }

        // 6. Traffic Cars
        let traffic_chance = match options.intensity {
            0 => 0.35,
            1 => 0.60,
            _ => 0.80,
        };
        if self.stage.has_traffic {
            if let Some(car) = eval_traffic_car(
                self.ambient_time,
                &self.seed,
                &self.stage.traffic_lanes,
                self.stage.traffic_road_y,
                traffic_chance,
            ) {
                let car_roles = ["carBody0", "carBody1", "carBody2", "carBody3", "carBody4", "taxiBody"];
                let role = car_roles[car.color_idx % car_roles.len()];
                let car_col = self.pal.get(role);
                let car_m = Mat4::from_translation(car.pos) * Mat4::from_rotation_y(car.rot_y);
                let mut push_car_part = |slice: gpu::MeshSlice, c: [f32; 3], gl: [f32; 2], m: Mat4| {
                    let mut b = BatchUniformData::default();
                    b.model = m.to_cols_array_2d();
                    b.color_level = [c[0], c[1], c[2], 1.0];
                    b.gloss_flags = [gl[0], gl[1], 0.0, 1.0]; // clip_flag = 1.0 clips car outside plinth!
                    plan.toon_draws.push(DrawCall {
                        slice,
                        batch: b,
                        tex: TextureSlot::White,
                        cast_shadow: true,
                        reflect: true,
                    });
                };
                push_car_part(mesh.car_body, car_col, [0.30, 0.65], car_m);
                push_car_part(mesh.car_cabin, car_col, [0.30, 0.65], car_m);
                push_car_part(mesh.car_roof, car_col, [0.30, 0.65], car_m);
                let rubber_col = self.pal.get("rubber");
                for (wx, wz) in [(-1.02f32, -0.68f32), (-1.02, 0.68), (1.02, -0.68), (1.02, 0.68)] {
                    let wm = car_m
                        * Mat4::from_translation(Vec3::new(wx, 0.27, wz))
                        * Mat4::from_rotation_z(car.wheel_rot);
                    push_car_part(mesh.car_wheel, rubber_col, [0.0, 0.16], wm);
                }

                // Car glow parts (clip_flag = 1.0)
                let hl_col = self.pal.get("carHead");
                let tl_col = self.pal.get("carTail");
                let mut hb = BatchUniformData::default();
                hb.model = car_m.to_cols_array_2d();
                hb.color_level = [hl_col[0], hl_col[1], hl_col[2], 0.15 + 0.85 * inv_day];
                hb.gloss_flags = [0.0, 0.0, 0.0, 1.0];
                plan.glow_draws.push(DrawCall {
                    slice: mesh.car_headlights,
                    batch: hb,
                    tex: TextureSlot::White,
                    cast_shadow: false,
                    reflect: true,
                });

                let mut tb = BatchUniformData::default();
                tb.model = car_m.to_cols_array_2d();
                tb.color_level = [tl_col[0], tl_col[1], tl_col[2], 0.30 + 0.70 * inv_day];
                tb.gloss_flags = [0.0, 0.0, 0.0, 1.0];
                plan.glow_draws.push(DrawCall {
                    slice: mesh.car_taillights,
                    batch: tb,
                    tex: TextureSlot::White,
                    cast_shadow: false,
                    reflect: true,
                });

                if car.is_taxi {
                    let tx_col = self.pal.get("taxiLamp");
                    let mut lb = BatchUniformData::default();
                    lb.model = car_m.to_cols_array_2d();
                    lb.color_level = [tx_col[0], tx_col[1], tx_col[2], 0.4 + 0.6 * inv_day];
                    lb.gloss_flags = [0.0, 0.0, 0.0, 1.0];
                    plan.glow_draws.push(DrawCall {
                        slice: mesh.car_taxi_lamp,
                        batch: lb,
                        tex: TextureSlot::White,
                        cast_shadow: false,
                        reflect: true,
                    });
                }

                // Car shadow & headlight pool on road
                let mut csb = BatchUniformData::default();
                csb.model = car_m.to_cols_array_2d();
                csb.color_level = [0.0, 0.0, 0.0, 0.55];
                csb.gloss_flags = [0.0, 0.0, 0.0, 1.0]; // fs_light_pool car shadow branch
                plan.pool_shadow_draws.push(DrawCall {
                    slice: mesh.car_shadow,
                    batch: csb,
                    tex: TextureSlot::PoolRad,
                    cast_shadow: false,
                    reflect: false,
                });

                let mut cpb = BatchUniformData::default();
                cpb.model = car_m.to_cols_array_2d();
                cpb.color_level = [hl_col[0], hl_col[1], hl_col[2], (0.28 * (1.0 - 0.85 * env_day))];
                plan.pool_add_draws.push(DrawCall {
                    slice: mesh.car_pool,
                    batch: cpb,
                    tex: TextureSlot::PoolWedge,
                    cast_shadow: false,
                    reflect: false,
                });
            }
        }

        // 7. Wet Surfaces
        for (i, w) in self.stage.wet_surfaces.iter().enumerate() {
            let role = if self.scene == ResolvedScene::Kowloon { "concrete" } else { "asphalt" };
            let col = self.pal.get(role);
            let mut wb = BatchUniformData::default();
            wb.color_level = [col[0], col[1], col[2], 1.0];
            wb.gloss_flags = [0.03, 0.85, w.puddle_bias, 0.0];
            plan.wet_draws.push(DrawCall {
                slice: mesh.wet_slices[i],
                batch: wb,
                tex: TextureSlot::White,
                cast_shadow: false,
                reflect: false,
            });
        }

        // 8. Glow Batches
        let tube_f = if paused { 1.0 } else { eval_flicker(self.ambient_time + 0.6, &format!("{}:tube", self.seed), 2.2) };
        let canopy_f = eval_flicker(self.ambient_time + 1.7, &format!("{}:canopy", self.seed), 0.4);
        let neon_k_lvl = (0.25 + 0.75 * inv_day) * (0.85 + 0.15 * flicker);
        let hazard_on = self.stage.hazard_active_in_seed && eval_hazard_blink(song_time, &self.seed);
        for (i, gb_spec) in self.stage.glow_batches.iter().enumerate() {
            let level = match gb_spec.role {
                "neonRim" => (0.75 + 0.25 * flicker) * (1.0 + 0.4 * self.chorus) * self.look.artificial * beat.group(gb_spec.beat_group),
                "lampHead" => 0.15 + 0.85 * self.look.street_lamps,
                "barBacklight" => warm_p * (1.0 + 0.15 * self.chorus),
                "barJukebox" | "jukebox" => warm_p * (0.65 + 0.6 * audio_pow),
                "stripPink" | "stripCyan" => neon_k_lvl * beat.group(gb_spec.beat_group),
                "tube" => warm_p * tube_f * tube_f,
                "stallBulb" => 0.4 + 0.6 * self.look.street_lamps,
                "holoLens" => 0.4 + 0.6 * inv_day,
                "canopyLight" => 0.4 + 0.6 * ((0.85 + 0.15 * canopy_f) * (1.0 + 0.08 * self.chorus) * warm_p),
                "motelNeon" => self.look.artificial * (0.8 + 0.2 * flicker) * beat.group(gb_spec.beat_group),
                "marker" => 0.5 + 0.5 * self.look.artificial,
                "carHead" => 0.12 + 0.88 * inv_day,
                "carTail" => 0.30 + 0.70 * inv_day,
                "hazard" => if hazard_on { 1.0 } else { 0.06 },
                _ => warm_p,
            };
            let (role, gain) = if self.scene == ResolvedScene::Kowloon {
                match gb_spec.role {
                    "barBacklight" => ("barBack", 1.2),
                    "barStrip" => ("neonCyan", 1.6),
                    "barWindow" => ("barLight", 0.9),
                    "pendant" => ("interiorLight", 2.0),
                    "barJukebox" => ("neonAmber", 1.5),
                    "shopGlow" | "pharmacy" => (gb_spec.role, 0.72),
                    "cafe" => ("cafeLight", 0.8),
                    "stripPink" => ("neonPink", 1.3),
                    "stripCyan" => ("neonCyan", 1.3),
                    "shopWarm" => ("interiorLight", 0.9),
                    "tube" => ("tube", 1.5),
                    "stallBulb" => ("interiorLight", 2.6),
                    "lampHead" => ("lampCool", 3.0),
                    "vending" => ("vendingLight", 0.75),
                    "holoLens" => ("holo", 2.2),
                    role => (role, 1.0),
                }
            } else {
                (gb_spec.role, 1.0)
            };
            let col = self.pal.get(role);
            let level = level * gain;
            let mut b = BatchUniformData::default();
            b.color_level = [col[0], col[1], col[2], level];
            if self.scene == ResolvedScene::Kowloon && gb_spec.role == "barWindow" {
                plan.reflection_window = Some(plan.glow_draws.len());
            }
            plan.glow_draws.push(DrawCall {
                slice: mesh.glow_slices[i],
                batch: b,
                tex: TextureSlot::White,
                cast_shadow: false,
                reflect: gb_spec.reflect,
            });
        }

        // 9. Textured Faces (`SignAtlas`, `StationPylon`, `StationVacancy`, `LyricScreen`, `LedTicker`, `Hologram`, `NoboriFlag`)
        let switch_glitch = if self.switch_elapsed < SWITCH_SECONDS {
            ((std::f32::consts::PI * (self.switch_elapsed / SWITCH_SECONDS)).sin()).max(0.0).powf(0.7)
        } else {
            0.0
        };
        let vac_rect = if ((song_time / 12.0).floor() as i32) % 2 == 0 {
            self.sign_uvs.motel_vac_no
        } else {
            self.sign_uvs.motel_vac_yes
        };
        let light_board = self.pal.board_is_light;
        let board_base_lin = mul_linear(self.pal.get("boardBase"), if light_board { 0.98 } else { 1.0 });
        let derived_sky = eval_derived_sky(&self.pal, &self.env, &self.look);
        let board_sheen = mul_linear(derived_sky[4], 0.35);
        let (lit_gain, unlit_gain, peak) = if light_board {
            (1.0, 1.0, 0.8)
        } else {
            (1.25 + 0.2 * self.chorus, 0.9, 0.95)
        };
        let lyric_bright = 1.0 + 0.05 * audio_pow + 0.06 * self.chorus;
        let rain_active = self.env.rain * (0.62 + 0.22 * audio_pow + 0.12 * self.chorus);

        for f in &self.stage.textured_faces {
            let m = Mat4::from_translation(f.pos)
                * Mat4::from_rotation_y(f.rot_y)
                * Mat4::from_rotation_x(f.lean_x)
                * Mat4::from_scale(Vec3::new(f.width, f.height, 1.0));
            let mode = textured_face_mode(f.kind);
            let mut b = BatchUniformData::default();
            b.model = m.to_cols_array_2d();
            b.uv_rect = f.uv_rect;
            let dyn_lvl = match f.kind {
                TexturedKind::SignAtlas | TexturedKind::SignAtlasAdditive => {
                    let flicker_mul = 0.8 + 0.2 * flicker;
                    f.level * flicker_mul * (1.0 + 0.08 * self.chorus + 0.05 * audio_pow) * beat.group(f.beat_group)
                }
                TexturedKind::KowloonSign(group) => sign_levels[group] * beat.group(f.beat_group),
                TexturedKind::StationPylon => f.level * (0.85 + 0.15 * self.look.artificial) * beat.group(0),
                TexturedKind::StationVacancy => f.level * self.look.artificial * beat.group(2),
                TexturedKind::NoboriFlag(_) => 1.0,
                _ => f.level,
            };
            b.gloss_flags = [0.0, 0.16, 0.0, mode];
            b.color_level = [1.0, 1.0, 1.0, dyn_lvl];

            match f.kind {
                TexturedKind::LyricScreen => {
                    let row_b = self
                        .screen_layout
                        .as_ref()
                        .map(|l| l.row_bottoms())
                        .unwrap_or([1.0; 3]);
                    let rev = self
                        .screen_layout
                        .as_ref()
                        .map(|l| l.eval_reveal(song_time))
                        .unwrap_or([1.0; 3]);
                    b.screen0 = [row_b[0], row_b[1], row_b[2], 0.004];
                    b.screen1 = [rev[0], rev[1], rev[2], switch_glitch];
                    b.screen2 = [board_base_lin[0], board_base_lin[1], board_base_lin[2], peak];
                    b.screen3 = [lit_gain, unlit_gain, lyric_bright, 150.0];
                    b.screen4 = beat.swell_at;
                    b.screen5 = beat.swell_amp;
                    b.screen6 = [board_sheen[0], board_sheen[1], board_sheen[2], (150.0 * f.height / f.width).round()];
                    plan.textured_opaque.push(DrawCall {
                        slice: mesh.unit_plane_slice,
                        batch: b,
                        tex: TextureSlot::LyricScreen,
                        cast_shadow: false,
                        reflect: f.reflect,
                    });
                }
                TexturedKind::LedTicker => {
                    let led_col = self.pal.get(f.role);
                    let asp = (f.width / f.height.max(0.05)).clamp(2.0, 24.0);
                    let win = (asp / 26.0).clamp(0.25, 0.95);
                    b.color_level = [led_col[0], led_col[1], led_col[2], 1.0];
                    b.screen0 = [self.led_scroll, 0.85, win, 18.0];
                    b.screen1 = [asp, 0.9 + 0.2 * audio_pow, 0.0, 0.0];
                    plan.textured_opaque.push(DrawCall {
                        slice: mesh.unit_plane_slice,
                        batch: b,
                        tex: TextureSlot::LedTicker,
                        cast_shadow: false,
                        reflect: f.reflect,
                    });
                }
                TexturedKind::HologramPanel => {
                    let holo_col = self.pal.get(f.role);
                    b.color_level = [
                        holo_col[0],
                        holo_col[1],
                        holo_col[2],
                        (1.0 - 0.85 * env_day) * beat.group(f.beat_group),
                    ];
                    b.screen0 = [0.0, 0.0, switch_glitch, f.width / f.height.max(0.1)];
                    plan.textured_add.push(DrawCall {
                        slice: mesh.unit_plane_slice,
                        batch: b,
                        tex: TextureSlot::Hologram,
                        cast_shadow: false,
                        reflect: f.reflect,
                    });
                }
                TexturedKind::HologramBeam => {
                    let holo_col = self.pal.get(f.role);
                    b.color_level = [holo_col[0], holo_col[1], holo_col[2], 1.0 - 0.85 * env_day];
                    plan.textured_add.push(DrawCall {
                        slice: mesh.unit_plane_slice,
                        batch: b,
                        tex: TextureSlot::White,
                        cast_shadow: false,
                        reflect: f.reflect,
                    });
                }
                TexturedKind::NoboriFlag(fi) => {
                    let wind_val = 0.35 + 0.65 * rain_active.min(1.0);
                    b.screen0 = [fi as f32 * 1.4, wind_val, 0.0, 0.0];
                    plan.textured_opaque.push(DrawCall {
                        slice: mesh.flag_plane_slice,
                        batch: b,
                        tex: TextureSlot::SignAtlas,
                        cast_shadow: false,
                        reflect: f.reflect,
                    });
                }
                TexturedKind::SignAtlasAdditive => {
                    plan.textured_add.push(DrawCall {
                        slice: mesh.unit_plane_slice,
                        batch: b,
                        tex: TextureSlot::SignAtlas,
                        cast_shadow: false,
                        reflect: f.reflect,
                    });
                }
                TexturedKind::StationPylon => {
                    b.uv_rect = [0.0, 0.0, 1.0, 1.0];
                    plan.textured_opaque.push(DrawCall {
                        slice: mesh.unit_plane_slice,
                        batch: b,
                        tex: TextureSlot::Pylon,
                        cast_shadow: false,
                        reflect: f.reflect,
                    });
                }
                TexturedKind::StationVacancy => {
                    b.uv_rect = vac_rect;
                    plan.textured_opaque.push(DrawCall {
                        slice: mesh.unit_plane_slice,
                        batch: b,
                        tex: TextureSlot::SignAtlas,
                        cast_shadow: false,
                        reflect: f.reflect,
                    });
                }
                TexturedKind::SignAtlas | TexturedKind::KowloonSign(_) => {
                    plan.textured_opaque.push(DrawCall {
                        slice: mesh.unit_plane_slice,
                        batch: b,
                        tex: TextureSlot::SignAtlas,
                        cast_shadow: false,
                        reflect: f.reflect,
                    });
                }
            }
        }

        // 10. Ground Light Pools & Volumetric Light Cones
        let pool_scale = (1.0 - 0.85 * env_day) * (1.0 + beat.thump);
        for p in &self.stage.light_pools {
            let m = Mat4::from_translation(p.pos)
                * Mat4::from_rotation_y(p.rot_y)
                * Mat4::from_rotation_x(-std::f32::consts::FRAC_PI_2)
                * Mat4::from_scale(Vec3::new(p.size[0], p.size[1], 1.0));
            let col = self.pal.get(p.key);
            let mult = if self.scene == ResolvedScene::Kowloon {
                pool_scale * match p.key {
                    "barLight" => warm_p * (1.0 + 0.1 * self.chorus),
                    "neonPink" | "neonCyan" => neon_k_lvl * beat.neon,
                    "holo" => 1.0 - 0.85 * env_day,
                    "interiorLight" => 0.3 + 0.7 * self.look.street_lamps,
                    "lampCool" => self.look.street_lamps,
                    _ => 1.0,
                }
            } else if p.is_street {
                pool_scale * (0.75 + 0.25 * self.look.street_lamps)
            } else if p.is_interior {
                pool_scale * warm_p
            } else {
                pool_scale
            };
            let mut b = BatchUniformData::default();
            b.model = m.to_cols_array_2d();
            b.color_level = [col[0], col[1], col[2], p.level * mult];
            plan.pool_add_draws.push(DrawCall {
                slice: mesh.unit_plane_slice,
                batch: b,
                tex: if p.round { TextureSlot::SpillRound } else { TextureSlot::SpillRect },
                cast_shadow: false,
                reflect: false,
            });
        }

        let cone_scale = 0.55 * self.look.street_lamps * (1.0 - 0.6 * env_day);
        if cone_scale > 0.01 {
            for (i, c) in self.stage.light_cones.iter().enumerate() {
                let col = self.pal.get(c.color_key);
                let mut b = BatchUniformData::default();
                b.color_level = [col[0], col[1], col[2], cone_scale];
                b.gloss_flags = [0.0, 0.0, c.gain, 0.0];
                plan.cone_draws.push(DrawCall {
                    slice: mesh.light_cone_slices[i],
                    batch: b,
                    tex: TextureSlot::White,
                    cast_shadow: false,
                    reflect: false,
                });
            }
        }

        // 11. Post-Processing Uniforms (`Hr`)
        let moon_col = derived_sky[4];
        let sky_bot = plan.sky_bot_linear;
        let flash = eval_lightning(&self.lightning_times, song_time) * self.env.rain;
        let wind_x = self.stage.wind_yaw.sin() * self.stage.wind_slant;
        let wind_z = self.stage.wind_yaw.cos() * self.stage.wind_slant;

        let mist_col = mul_linear(sky_bot, 1.35 - 0.4 * env_day);
        let mist_amt = self.look.mist + 0.06 * rain_active.min(1.0);
        let cloud_a = mul_linear(mix_linear(sky_bot, moon_col, 0.25), 0.7);
        let cloud_b = mul_linear(mix_linear(sky_bot, [0.55, 0.60, 0.70], 0.55 - 0.25 * self.look.overcast), 0.55);
        let cloud_col = mix_linear(cloud_a, cloud_b, env_day);

        let glow = 1.0 - 0.85 * env_day;
        let (ga, gb) = if self.scene == ResolvedScene::Kowloon {
            (0.42 * neon_k_lvl * beat.neon, 0.36 * warm_p)
        } else {
            (0.52 * warm_p, 0.42 * self.look.street_lamps)
        };
        let ga_col = mul_linear(self.pal.get(self.stage.glow_a_key), ga * glow);
        let gb_col = mul_linear(self.pal.get(self.stage.glow_b_key), gb * glow);

        let focus_depth = match self.tuning.focus {
            FocusMode::Center => cam.focus_distance + self.tuning.focus_offset,
            FocusMode::Lyrics => cam.depth_of(self.stage.focus_point) + self.tuning.focus_offset,
            FocusMode::Manual => cam.focus_distance + self.tuning.focus_offset,
        };
        let zoom_ratio = (cam.zoom / self.stage.default_view.zoom).max(0.05);
        let lens = eval_lens_params(&self.tuning, zoom_ratio, height.max(2) as f32, focus_depth);

        let bloom_str = self.look.bloom * beat.bloom;
        let streak_str = self.look.streaks;
        plan.bloom_enabled = bloom_str > 0.005;
        plan.streak_enabled = streak_str > 0.005;
        plan.dof_active = lens.dof_active;
        plan.bokeh_level = lens.bokeh_level;

        let depth_range = cam.far - cam.near;
        let w_f = width.max(2) as f32;
        let h_f = height.max(2) as f32;

        plan.post_base = PostUniformData {
            proj_inv: cam.proj_inv.to_cols_array_2d(),
            cam_world: cam.cam_world.to_cols_array_2d(),
            texel_aspect: [1.0 / w_f, 1.0 / h_f, w_f / h_f, depth_range],
            ink_params: [0.043, 0.055, 0.10, 0.82],
            ink_thresh: [1.0, 0.05, self.ambient_time, self.look.stars],
            mist_color: [mist_col[0], mist_col[1], mist_col[2], mist_amt],
            mist_wind: [0.55, wind_x * 0.05, wind_z * 0.05, self.look.haze],
            haze_range: [
                cam.focus_distance - cam.near - 8.0,
                cam.focus_distance - cam.near + 14.0,
                flash,
                self.look.clouds,
            ],
            cloud_color: [cloud_col[0], cloud_col[1], cloud_col[2], bloom_str],
            light_col: [0.78, 0.84, 1.0, streak_str],
            glow_a: self.stage.glow_a,
            glow_col_a: [ga_col[0], ga_col[1], ga_col[2], if swap_is_srgb { 0.0 } else { 1.0 }],
            glow_b: self.stage.glow_b,
            glow_col_b: [gb_col[0], gb_col[1], gb_col[2], if has_custom_bg { 1.0 } else { 0.0 }],
            dof_params: [lens.focus_depth, lens.focus_band, lens.focus_falloff, lens.coc_radius_px],
            dof_extra: [
                lens.tilt_radius_px,
                if lens.dof_active { 1.0 } else { 0.0 },
                0.5 * lens.bokeh_scale,
                1.5 * lens.bokeh_scale,
            ],
            bokeh_cfg: [lens.bokeh_level_coc, lens.bokeh_scale, lens.bokeh_taps as f32, 1.0],
            lens_fx: [0.014 * options.ca, 0.55, 0.032, 0.86],
            blur_dir: [1.0, 0.0, 1.0 / w_f, 1.0 / h_f],
            streak_tint: [0.62, 0.74, 1.0, 1.0],
        };
    }
}

pub struct UpstreamMachiEngine {
    pub cpu: MachiCpuState,
    pub gpu: MachiGpu,
}

impl UpstreamMachiEngine {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        swap_format: wgpu::TextureFormat,
        song: &LyricSong,
        options: MotionOptions,
        atlas: &mut GlyphAtlas,
    ) -> Self {
        let cpu = MachiCpuState::new(song, options, atlas);
        let mut gpu = MachiGpu::new(device, queue, swap_format);
        gpu.update_canvas_texture(device, queue, TextureSlot::SignAtlas, &cpu.sign_atlas, "machi_sign_atlas");
        gpu.upload_stage(device, queue, &cpu.stage);
        Self { cpu, gpu }
    }

    pub fn rebuild_swap_pipeline(&mut self, device: &wgpu::Device, swap_format: wgpu::TextureFormat) {
        self.gpu.rebuild_swap_pipeline(device, swap_format);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        swap_view: &wgpu::TextureView,
        width: u32,
        height: u32,
        song: &LyricSong,
        song_time: f32,
        dt: f32,
        audio: &AudioFrame,
        paused: bool,
        options: MotionOptions,
        atlas: &mut GlyphAtlas,
        has_custom_bg: bool,
        swap_is_srgb: bool,
    ) {
        let (mut plan, audio_pow, beat, cam, rebuilt, new_sign, new_lyric, new_led, new_holo, new_pylon) =
            self.cpu.prepare(
                song,
                width,
                height,
                song_time,
                dt,
                audio,
                paused,
                options,
                atlas,
                has_custom_bg,
                swap_is_srgb,
            );

        if rebuilt {
            self.gpu.upload_stage(device, queue, &self.cpu.stage);
        }
        if let Some(sa) = new_sign {
            self.gpu.update_canvas_texture(device, queue, TextureSlot::SignAtlas, &sa, "machi_sign_atlas");
        }
        if let Some(lc) = new_lyric {
            self.gpu.update_canvas_texture(device, queue, TextureSlot::LyricScreen, &lc, "machi_lyric_screen");
        }
        if let Some(led) = new_led {
            self.gpu.update_canvas_texture(device, queue, TextureSlot::LedTicker, &led, "machi_led_ticker");
        }
        if let Some(holo) = new_holo {
            self.gpu.update_canvas_texture(device, queue, TextureSlot::Hologram, &holo, "machi_hologram");
        }
        if let Some(pylon) = new_pylon {
            self.gpu.update_canvas_texture(device, queue, TextureSlot::Pylon, &pylon, "machi_pylon");
        }

        self.cpu.populate_draws(
            &mut plan,
            &self.gpu,
            song_time,
            audio_pow,
            paused,
            options,
            width,
            height,
            &beat,
            &cam,
            has_custom_bg,
            swap_is_srgb,
        );

        self.gpu.draw_prepared(device, queue, encoder, swap_view, width, height, &plan);
        self.cpu.shadow_dirty = false;
    }
}
