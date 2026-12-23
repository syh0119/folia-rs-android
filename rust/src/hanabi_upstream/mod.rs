//! Hanabi (花火) — native port of upstream Web `VisualizerHanabi.js` & `createHanabiPixiRuntime.js`.
//!
//! 50 shot profiles across 10 families, 14 firework shell physics (`nt`), launch trails (`yt`),
//! 11 animated text blocks, 17 enter / 7 exit / 9 sing kinetic glyph animations,
//! 20 procedural ornaments + 11 scrapbook collage items, sky gradient,
//! dual-stage 5-level Kawase/Mip Bloom (`bloomFilter-1R5hcVoI.js`), paragraph transitions,
//! outro credits poster, and audio-onset fireworks (the camera never reacts to beats).

pub(crate) mod beat_detector;
pub mod fireworks;
pub mod geom;
pub mod gpu;
pub mod hash;
mod holder;
#[cfg(test)]
mod hanabi_view_regression;
pub mod ornaments;
pub mod palette;
pub mod program;
pub mod textures;
pub mod typography;

use folia_core::{AudioFrame, Theme};
use crate::fonts::GlyphAtlas;
use crate::lyrics::LyricSong;
use crate::modes::MotionOptions;
use crate::upstream_glow::{font_style_for, theme_for};

use fireworks::{
    AmbientStage, BurstEvent, BurstPlan, LaunchEvent, SpriteInstance, build_firework_burst,
    build_shot_fireworks, emit_burst_plans, emit_launch_sprites,
    paragraph_distant_rate,
};
use geom::TriVertex;
use gpu::{HanabiDrawPlan, HanabiGpu, HanabiLayerDraws, SkyUniforms, ViewUniforms};
use hash::{SeedRng, clamp01};
use ornaments::{OrnamentCtx, emit_collage_item, emit_overlay_frame, emit_ornament};
use palette::{
    HanabiPalette, HanabiTuning, PaletteId, RenderQuality, SKY_CLEAR_HEX, build_palette,
    rgb_u32_to_unit, sky_gradient_stops,
};
use program::{
    BlockStyle, CollageInput, CollageItem, EnterAnim, ExitAnim, FireworkKind, HanabiProgram,
    LayoutKind, OrnamentLayer, ParagraphTimeline, RectBox, ShotProfile, SingAnim, TextSpec,
    all_profiles, build_program, build_timeline, eval_chorus_factor, eval_screen_bloom,
    extract_shot_keyword, resolve_frame_layers,
};
use typography::{
    BuiltText, HanabiGlyphInstance, build_shot_text, credits_bursts_and_launches,
    emit_credits_text_and_collage, eval_credits_timing, make_credits_title_line,
};

struct CachedOrnament {
    layer: OrnamentLayer,
    ctx: OrnamentCtx<'static>,
}

struct CachedShot {
    holder: holder::ShotHolder,
    region_cx: f32,
    region_cy: f32,
    world_y: f32,
    launch_at: f32,
    exit_at: f32,
    exit_duration: f32,
    max_burst_end: f32,
    built_text: Option<BuiltText>,
    burst_plans: Vec<BurstPlan>,
    launches: Vec<LaunchEvent>,
    ornaments: Vec<CachedOrnament>,
    collage: Vec<CollageItem>,
}

struct CachedParagraph {
    key: (u32, u32, u32, bool, u8, u32, u32, u32, bool),
    palette: HanabiPalette,
    timeline: ParagraphTimeline,
    ambient: AmbientStage,
    shots: Vec<CachedShot>,
}

struct CachedCredits {
    key: (u32, u32, bool, String, String),
    palette: HanabiPalette,
    title_built: Option<BuiltText>,
    burst_plans: Vec<BurstPlan>,
    launches: Vec<LaunchEvent>,
}

pub struct UpstreamHanabiEngine {
    pub tuning: HanabiTuning,
    gpu: HanabiGpu,
    profiles: Vec<ShotProfile>,
    program: HanabiProgram,
    song_rev: u64,
    cached_paras: Vec<Option<CachedParagraph>>,
    cached_credits: Option<CachedCredits>,
    verts: Vec<TriVertex>,
    sprites: Vec<SpriteInstance>,
    glyphs: Vec<HanabiGlyphInstance>,
    // Audio onsets drive fireworks only; never translate/rotate/zoom the stage.
    beat_detector: beat_detector::BeatDetector,
    prev_t: f32,
    beat_burst_cd: f32,
    beat_bursts: Vec<(BurstPlan, LaunchEvent)>,
    beat_seq: u32,
}

impl UpstreamHanabiEngine {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, swap_format: wgpu::TextureFormat) -> Self {
        Self {
            tuning: HanabiTuning::default(),
            gpu: HanabiGpu::new(device, queue, swap_format),
            profiles: all_profiles(),
            program: build_program(
                &LyricSong {
                    revision: 0,
                    sonnet_seed: None,
                    classic_word_colors: Vec::new(),
                    source: Default::default(),
                    duration: 1.0,
                    lines: Vec::new(),
                },
                &all_profiles(),
            ),
            song_rev: 0,
            cached_paras: Vec::new(),
            cached_credits: None,
            verts: Vec::with_capacity(4096),
            sprites: Vec::with_capacity(4096),
            glyphs: Vec::with_capacity(1024),
            beat_detector: Default::default(),
            prev_t: -1.0,
            beat_burst_cd: 0.0,
            beat_bursts: Vec::new(),
            beat_seq: 0,
        }
    }

    pub fn profiles(&self) -> &[ShotProfile] {
        &self.profiles
    }

    pub fn program(&self) -> &HanabiProgram {
        &self.program
    }

    pub fn rebuild_swap_pipeline(&mut self, device: &wgpu::Device, swap_format: wgpu::TextureFormat) {
        self.gpu.rebuild_swap_pipeline(device, swap_format);
    }

    fn song_fingerprint(song: &LyricSong) -> u64 {
        // A new immutable parsed document is a new revision even if only an inner
        // karaoke boundary changed. The old line-only digest also scanned every frame.
        song.revision
    }

    pub fn sync_song(&mut self, song: &LyricSong) {
        let rev = Self::song_fingerprint(song);
        if self.song_rev == rev {
            return;
        }
        self.song_rev = rev;
        self.program = build_program(song, &self.profiles);
        self.cached_paras = (0..self.program.paragraphs.len()).map(|_| None).collect();
        self.cached_credits = None;
        self.beat_bursts.clear();
        self.beat_detector = Default::default();
        self.prev_t = -1.0;
        self.beat_burst_cd = 0.0;
        self.beat_seq = 0;
    }

    fn effective_tuning(&self, options: MotionOptions) -> HanabiTuning {
        let mut t = self.tuning;
        t.text_motion *= options.motion;
        t.spin *= options.motion;
        t.ornament_amount *= options.decor;
        t.collage *= options.decor;
        t.render_quality = match options.intensity {
            0 => RenderQuality::Low,
            1 => RenderQuality::Balanced,
            _ => RenderQuality::Full,
        };
        t
    }

    fn ensure_paragraph_cached(
        &mut self,
        p_idx: usize,
        width: u32,
        height: u32,
        song: &LyricSong,
        theme: &Theme,
        options: MotionOptions,
        eff: &HanabiTuning,
        atlas: &mut GlyphAtlas,
        has_custom_bg: bool,
    ) {
        let quality_code = match eff.render_quality {
            RenderQuality::Full => 2u8,
            RenderQuality::Balanced => 1u8,
            RenderQuality::Low => 0u8,
        };
        let key = (
            width,
            height,
            options.font_scale.to_bits(),
            options.daylight,
            quality_code,
            eff.text_motion.to_bits(),
            eff.collage.to_bits(),
            eff.spin.to_bits(),
            eff.text_only,
        );
        if self
            .cached_paras
            .get(p_idx)
            .and_then(|o| o.as_ref())
            .is_some_and(|c| c.key == key)
        {
            return;
        }

        let para = &self.program.paragraphs[p_idx];
        let w = width.max(1) as f32;
        let h = height.max(1) as f32;
        let unit = w.min(h);
        let dark_sky = eff.sky >= 0.5 && !eff.text_only && !has_custom_bg;
        let font_style = font_style_for(options, false);

        let timeline = build_timeline(
            para,
            &self.profiles,
            &format!("{}:p{}", self.program.seed, p_idx),
            h,
            eff.rise_speed,
            if eff.text_only { 0.0 } else { eff.spin },
            self.program.spin_direction,
        );

        let first_pal_id = para
            .shots
            .first()
            .map(|s| self.profiles[s.profile_index].palette)
            .unwrap_or(PaletteId::Gold);
        let para_pal = build_palette(first_pal_id, theme, eff.color_mode, dark_sky);

        let distant_rate = if eff.text_only {
            0.0
        } else {
            paragraph_distant_rate(&para.shots, &self.profiles)
        };
        let ambient = AmbientStage::new(
            w,
            h,
            &format!("{}:p{}:amb", self.program.seed, p_idx),
            &para_pal,
            para.start_time,
            para.end_time,
            if eff.text_only {
                0.0
            } else {
                eff.ambient * eff.render_quality.ambient_scale()
            },
            distant_rate,
            if eff.text_only { 0.0 } else { eff.collage },
        );

        let mut prev_recipe: Option<&'static str> = None;
        let mut cached_shots = Vec::with_capacity(para.shots.len());
        let title_str = song.source.title.as_deref().unwrap_or("");
        let artist_str = song.source.artist.as_deref().unwrap_or("");

        for (s_idx, shot) in para.shots.iter().enumerate() {
            let prof = &self.profiles[shot.profile_index];
            let timing = &timeline.shots[s_idx];
            let pal = build_palette(prof.palette, theme, eff.color_mode, dark_sky);
            let shot_seed = format!("{}:{}", self.program.seed, shot.id);

            let reg_w = prof.region.w * w;
            let reg_h = prof.region.h * h;

            let built_text = if !shot.is_bridge {
                shot.line.as_ref().map(|line| {
                    let mut spec = prof.text;
                    spec.hero_size *= options.font_scale.clamp(0.6, 1.8);
                    build_shot_text(
                        line,
                        w,
                        h,
                        reg_w,
                        reg_h,
                        spec,
                        &pal,
                        &shot_seed,
                        timing.enter_at,
                        timing.exit_at,
                        timing.exit_duration,
                        eff.text_motion,
                        atlas,
                        font_style,
                    )
                })
            } else {
                None
            };

            let bounds = built_text
                .as_ref()
                .map(|bt| bt.bounds)
                .unwrap_or(RectBox {
                    x: -w * 0.2,
                    y: -h * 0.15,
                    w: w * 0.4,
                    h: h * 0.3,
                });

            let enter_anchors = built_text
                .as_ref()
                .map(|bt| bt.anchors(timing.enter_at, 0.0, 0.0))
                .unwrap_or_default();
            let settled_anchors = built_text
                .as_ref()
                .map(|bt| bt.anchors((timing.exit_at - 0.05).max(timing.enter_at), 0.0, 0.0))
                .unwrap_or_default();

            let (bursts, launches, mains_info) = if eff.text_only {
                (Vec::new(), Vec::new(), Vec::new())
            } else {
                let anchors_tuple: Vec<(f32, f32, f32, f32, bool)> = enter_anchors
                    .iter()
                    .map(|a| (a.x, a.y, a.size, a.sung_at, a.blank))
                    .collect();
                build_shot_fireworks(
                    &self.program.seed,
                    &shot.id,
                    s_idx,
                    shot.is_bridge,
                    prof,
                    timing,
                    &pal,
                    (bounds.x, bounds.y, bounds.w, bounds.h),
                    &anchors_tuple,
                    &timeline,
                    w,
                    h,
                    unit,
                    eff.launches,
                )
            };

            let burst_plans: Vec<BurstPlan> = bursts
                .iter()
                .map(|ev| build_firework_burst(ev, &pal, unit, eff.spark_amount))
                .collect();
            let max_burst_end = burst_plans
                .iter()
                .map(|b| b.end)
                .fold(timing.exit_at + timing.exit_duration, f32::max);

            let ornaments: Vec<CachedOrnament> = if !eff.text_only && eff.ornament_amount > 0.002 {
                prof.ornaments
                    .iter()
                    .enumerate()
                    .map(|(oi, ospec)| CachedOrnament {
                        layer: ospec.layer,
                        ctx: OrnamentCtx {
                            spec: *ospec,
                            seed: format!("{shot_seed}:orn{oi}"),
                            start: timing.enter_at,
                            end: timing.exit_at + timing.exit_duration,
                            exit_at: timing.exit_at,
                            exit_duration: timing.exit_duration,
                            size: built_text.as_ref().map(|bt| bt.font_px).unwrap_or(unit * 0.06),
                            cx: bounds.x + bounds.w * 0.5,
                            cy: bounds.y + bounds.h * 0.5,
                            hw: (bounds.w * 0.5).max(unit * 0.08),
                            hh: (bounds.h * 0.5).max(unit * 0.05),
                            width: w,
                            height: h,
                            vertical: built_text.as_ref().is_some_and(|bt| bt.vertical),
                            amount: eff.ornament_amount,
                            palette: pal.clone(),
                            enter_anchors: enter_anchors.clone(),
                            settled_anchors: settled_anchors.clone(),
                            _phantom: std::marker::PhantomData,
                        },
                    })
                    .collect()
            } else {
                Vec::new()
            };

            let collage_plan = if !eff.text_only && eff.collage > 0.002 {
                let launch_tuples: Vec<(f32, f32, f32, f32, f32, f32)> = launches
                    .iter()
                    .map(|l| (l.from_x, l.from_y, l.to_x, l.to_y, l.at, l.duration))
                    .collect();
                let keyword = extract_shot_keyword(shot.line.as_ref());
                let opening_meta = if shot.is_bridge && p_idx == 0 && (!title_str.is_empty() || !artist_str.is_empty()) {
                    Some((title_str, artist_str))
                } else {
                    None
                };
                let plan = program::build_collage(&CollageInput {
                    seed: &shot_seed,
                    family: prof.family,
                    is_bridge: shot.is_bridge,
                    block: prof.text.block,
                    shot_number: s_idx,
                    bounds,
                    screen: RectBox {
                        x: -prof.region.cx * w,
                        y: -prof.region.cy * h,
                        w,
                        h,
                    },
                    unit,
                    palette: &pal,
                    enter_at: timing.enter_at,
                    exit_at: timing.exit_at,
                    exit_duration: timing.exit_duration,
                    start: timing.start,
                    end: timing.end,
                    keyword,
                    motifs: &[],
                    main_bursts: &mains_info,
                    launches: &launch_tuples,
                    amount: eff.collage,
                    previous_recipe: prev_recipe,
                    opening_title_artist: opening_meta,
                });
                if plan.recipe.is_some() {
                    prev_recipe = plan.recipe;
                }
                plan.items
            } else {
                Vec::new()
            };

            cached_shots.push(CachedShot {
                holder: holder::ShotHolder::new(w, h, timing.world_y, timing.spin),
                region_cx: prof.region.cx,
                region_cy: prof.region.cy,
                world_y: timing.world_y,
                launch_at: timing.launch_at,
                exit_at: timing.exit_at,
                exit_duration: timing.exit_duration,
                max_burst_end,
                built_text,
                burst_plans,
                launches,
                ornaments,
                collage: collage_plan,
            });
        }

        self.cached_paras[p_idx] = Some(CachedParagraph {
            key,
            palette: para_pal,
            timeline,
            ambient,
            shots: cached_shots,
        });
    }

    fn ensure_credits_cached(
        &mut self,
        width: u32,
        height: u32,
        song: &LyricSong,
        theme: &Theme,
        options: MotionOptions,
        eff: &HanabiTuning,
        atlas: &mut GlyphAtlas,
        has_custom_bg: bool,
    ) {
        let title = song
            .source
            .title
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("")
            .trim();
        let artist = song
            .source
            .artist
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("")
            .trim();
        let key = (width, height, options.daylight, title.to_string(), artist.to_string());
        if self.cached_credits.as_ref().is_some_and(|c| c.key == key) {
            return;
        }
        let w = width.max(1) as f32;
        let h = height.max(1) as f32;
        let unit = w.min(h);
        let dark_sky = eff.sky >= 0.5 && !eff.text_only && !has_custom_bg;
        let pal = build_palette(PaletteId::Gold, theme, eff.color_mode, dark_sky);
        let font_style = font_style_for(options, false);

        let title_built = if !title.is_empty() {
            let line = make_credits_title_line(title);
            let spec = TextSpec {
                hero_size: 0.115 * options.font_scale.clamp(0.6, 1.8),
                emphasis: 0.0,
                tilt: 0.0,
                stagger: 0.04,
                outline: false,
                hard_shadow: false,
                layout: LayoutKind::Center,
                block: BlockStyle::None,
                enter: EnterAnim::Rise,
                sing: SingAnim::Glow,
                exit: ExitAnim::Dissolve,
            };
            Some(build_shot_text(
                &line,
                w,
                h,
                w * 0.84,
                h * 0.4,
                spec,
                &pal,
                &format!("{}:credits_title", self.program.seed),
                1.25,
                1e6,
                0.5,
                eff.text_motion,
                atlas,
                font_style,
            ))
        } else {
            None
        };

        let (burst_evs, launches) = if eff.text_only {
            (Vec::new(), Vec::new())
        } else {
            credits_bursts_and_launches(w, h, &pal)
        };
        let burst_plans = burst_evs
            .iter()
            .map(|ev| build_firework_burst(ev, &pal, unit, eff.spark_amount))
            .collect();

        self.cached_credits = Some(CachedCredits {
            key,
            palette: pal,
            title_built,
            burst_plans,
            launches,
        });
    }

    fn update_audio_beat(
        &mut self,
        t: f32,
        dt: f32,
        audio: &AudioFrame,
        paused: bool,
        width: f32,
        height: f32,
        eff: &HanabiTuning,
        theme: &Theme,
        has_custom_bg: bool,
    ) {
        let advance = t - self.prev_t;
        if self.prev_t >= 0.0 && !(0.0..=0.20).contains(&advance) {
            // Seeked or jumped: clear transient live bursts so seeking is spotless & deterministic
            self.beat_bursts.clear();
            self.beat_burst_cd = 0.0;
            self.beat_seq = 0;
            self.beat_detector.rebase();
        }
        self.prev_t = t;
        if paused || dt <= 0.0 || advance == 0.0 {
            self.beat_detector.interrupt();
            return;
        }
        self.beat_burst_cd = (self.beat_burst_cd - dt).max(0.0);

        let hit = if audio.has_spectrum {
            self.beat_detector.step(audio.bass, audio.power, dt)
        } else {
            self.beat_detector.interrupt();
            None
        };
        if let Some(hit) = hit {
            let strength = hit.strength;
            if !eff.text_only && self.beat_burst_cd <= 0.0 && self.beat_bursts.len() < 4 && strength > 0.48 {
                self.beat_burst_cd = 0.32;
                self.beat_seq = self.beat_seq.wrapping_add(1);
                let mut rng = SeedRng::from_seed(&format!("{}:beat:{}", self.program.seed, self.beat_seq));
                let dark_sky = eff.sky >= 0.5 && !has_custom_bg;
                const PALETTES: [PaletteId; 9] = [
                    PaletteId::Night, PaletteId::Festival, PaletteId::Pastel,
                    PaletteId::Mono, PaletteId::Gold, PaletteId::Neon,
                    PaletteId::Sakura, PaletteId::Kawaii, PaletteId::Ocean,
                ];
                const KINDS: [FireworkKind; 14] = [
                    FireworkKind::Kiku, FireworkKind::Botan, FireworkKind::Yanagi,
                    FireworkKind::Kamuro, FireworkKind::Senrin, FireworkKind::Ring,
                    FireworkKind::Heart, FireworkKind::Star, FireworkKind::Palm,
                    FireworkKind::Crossette, FireworkKind::Strobe, FireworkKind::Hachi,
                    FireworkKind::WillowRing, FireworkKind::Mine,
                ];
                let pal = build_palette(
                    PALETTES[(self.beat_seq as usize) % PALETTES.len()],
                    theme,
                    eff.color_mode,
                    dark_sky,
                );
                let bx = width * (0.15 + rng.next_f32() * 0.7);
                let by = height * (0.16 + rng.next_f32() * 0.44);
                let kind = KINDS[(self.beat_seq as usize) % KINDS.len()];
                let ev = BurstEvent {
                    x: bx,
                    y: by,
                    at: t + 0.45,
                    spec: program::BurstSpec::new(kind, &[0, 1, 2, 3])
                        .with_count((42.0 * (0.7 + 0.6 * strength)) as usize)
                        .with_radius(0.14 + 0.1 * strength)
                        .with_duration(1.65),
                    seed: format!("hanabi:beat:{}", self.beat_seq),
                    scale: 0.75 + 0.35 * strength,
                    squash: 1.0,
                    rotation: 0.0,
                };
                let launch = LaunchEvent {
                    from_x: bx + (rng.next_f32() - 0.5) * width * 0.04,
                    from_y: height * 1.03,
                    to_x: bx,
                    to_y: by,
                    at: t,
                    duration: 0.45,
                    color: pal.glow,
                    seed: format!("hanabi:beat_l:{}", self.beat_seq),
                };
                let plan = build_firework_burst(&ev, &pal, width.min(height), eff.spark_amount);
                self.beat_bursts.push((plan, launch));
            }
        }
        self.beat_bursts.retain(|(b, _)| t <= b.end + 0.05);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn prepare_frame(
        &mut self,
        song: &LyricSong,
        width: u32,
        height: u32,
        time: f32,
        dt: f32,
        audio: &AudioFrame,
        paused: bool,
        options: MotionOptions,
        atlas: &mut GlyphAtlas,
        has_custom_bg: bool,
    ) -> HanabiDrawPlan {
        self.sync_song(song);
        let eff = self.effective_tuning(options);
        let theme = theme_for(options.daylight);
        let w = width.max(1) as f32;
        let h = height.max(1) as f32;
        let unit = w.min(h);
        let font_style = font_style_for(options, false);

        self.update_audio_beat(time, dt, audio, paused, w, h, &eff, &theme, has_custom_bg);

        let title = song
            .source
            .title
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("")
            .trim();
        let artist = song
            .source
            .artist
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("")
            .trim();
        let has_meta = !title.is_empty() || !artist.is_empty();
        let credits = eval_credits_timing(time, self.program.lyric_end_time, has_meta);

        let layers_meta = resolve_frame_layers(&self.program, time, options.motion <= 0.01);
        for lm in &layers_meta {
            self.ensure_paragraph_cached(
                lm.paragraph_index,
                width,
                height,
                song,
                &theme,
                options,
                &eff,
                atlas,
                has_custom_bg,
            );
        }
        if credits.active {
            self.ensure_credits_cached(width, height, song, &theme, options, &eff, atlas, has_custom_bg);
        }

        self.verts.clear();
        self.sprites.clear();
        self.glyphs.clear();

        // Deliberately omit the upstream beat-driven push/sway. Shot choreography
        // and lyric animation use the song clock, independent of amplitude.
        let mut layer_draws = Vec::with_capacity(layers_meta.len());

        for lm in &layers_meta {
            let p_idx = lm.paragraph_index;
            let Some(cp) = self.cached_paras.get_mut(p_idx).and_then(|o| o.as_mut()) else {
                continue;
            };
            let pose = lm.pose;
            let eff_alpha = clamp01(pose.alpha * if credits.active { credits.lyric_alpha } else { 1.0 });
            let eff_blur = pose.blur.max(if credits.active { credits.lyric_blur } else { 0.0 });
            if eff_alpha <= 0.002 {
                continue;
            }

            let rise_y = cp.timeline.rise(time);
            // build_timeline already applies the user's spin amount.
            let spin_rot = cp.timeline.spin(time);
            let cam = cp.timeline.camera(time);
            let turn = if eff.text_only { 0.0 } else { eff.spin * self.program.spin_direction };
            let view = holder::paragraph_view(width, height, cam, spin_rot, pose, turn);

            let active_shot_idx = cp.timeline.shot_at(time);
            let active_collage = !eff.text_only
                && eff.collage > 0.002
                && cp
                    .shots
                    .get(active_shot_idx)
                    .is_some_and(|s| !s.collage.is_empty());

            // 1. Back sprites (ambient back + back collage + back ornament sprites)
            let back_sp_start = self.sprites.len() as u32;
            let back_tri_start = self.verts.len() as u32;
            let mut fw_add_list: Vec<SpriteInstance> = Vec::new();
            if !eff.text_only {
                cp.ambient.emit_back(
                    time,
                    rise_y,
                    active_collage,
                    &mut self.sprites,
                    &mut fw_add_list,
                );
            }
            // Back collage items (Patch/Window/Stickers with back_layer) & back ornaments
            for s in &cp.shots {
                let vis_end = s.max_burst_end.max(s.exit_at + s.exit_duration);
                if time < s.launch_at - 0.1 || time > vis_end + 0.1 {
                    continue;
                }
                let ox = s.region_cx * w;
                let oy = s.region_cy * h + s.world_y + rise_y;
                let mark = (self.verts.len(), self.sprites.len(), self.glyphs.len());
                for item in &s.collage {
                    let is_back = matches!(
                        item,
                        CollageItem::Patch { .. }
                            | CollageItem::Window { .. }
                            | CollageItem::Sticker { back_layer: true, .. }
                    );
                    if is_back {
                        emit_collage_item(
                            item, time, ox, oy, 1.0, unit, &cp.palette, atlas, font_style,
                            &mut self.verts, &mut self.sprites, &mut self.glyphs,
                        );
                    }
                }
                for orn in &s.ornaments {
                    if orn.layer == OrnamentLayer::Back {
                        let anchors_ref = if s.built_text.is_some() {
                            &orn.ctx.settled_anchors
                        } else {
                            &orn.ctx.enter_anchors
                        };
                        emit_ornament(
                            &orn.ctx, time, ox, oy, anchors_ref, 1.0, atlas,
                            &mut self.verts, &mut self.sprites, &mut self.glyphs,
                        );
                    }
                }
                s.holder.risen(rise_y).flatten(&mut self.verts[mark.0..], &mut self.sprites[mark.1..], &mut self.glyphs[mark.2..]);
            }
            let back_sp_end = self.sprites.len() as u32;
            let back_tri_end = self.verts.len() as u32;

            // 2. Fireworks (launches + burst plans + live beat bursts)
            let fw_norm_start = self.sprites.len() as u32;
            if !eff.text_only {
                let mut active_plans = Vec::new();
                for s in &cp.shots {
                    let vis_end = s.max_burst_end.max(s.exit_at + s.exit_duration);
                    if time < s.launch_at - 0.05 || time > vis_end + 0.05 {
                        continue;
                    }
                    let ox = s.region_cx * w;
                    let oy = s.region_cy * h + s.world_y + rise_y;
                    let holder = s.holder.risen(rise_y);
                    if eff.launches {
                        let start = self.sprites.len();
                        for l in &s.launches {
                            emit_launch_sprites(l, time, unit, ox, oy, &mut self.sprites, 64);
                        }
                        holder.flatten(&mut [], &mut self.sprites[start..], &mut []);
                    }
                    let plans: Vec<&BurstPlan> = s.burst_plans.iter().collect();
                    if !plans.is_empty() {
                        active_plans.push((ox, oy, plans, holder));
                    }
                }
                for (ox, oy, plans, holder) in &active_plans {
                    let start = self.sprites.len();
                    let add_start = fw_add_list.len();
                    emit_burst_plans(
                        plans, time, *ox, *oy, 1.0, &mut self.sprites, &mut fw_add_list, 1800,
                    );
                    holder.flatten(&mut [], &mut self.sprites[start..], &mut []);
                    holder.flatten(&mut [], &mut fw_add_list[add_start..], &mut []);
                }
                if p_idx == layers_meta[0].paragraph_index {
                    for (plan, launch) in &self.beat_bursts {
                        if eff.launches {
                            emit_launch_sprites(launch, time, unit, 0.0, 0.0, &mut self.sprites, 64);
                        }
                        emit_burst_plans(
                            &[plan], time, 0.0, 0.0, 1.0, &mut self.sprites, &mut fw_add_list, 500,
                        );
                    }
                }
            }
            let fw_norm_end = self.sprites.len() as u32;
            let fw_add_start = self.sprites.len() as u32;
            self.sprites.extend_from_slice(&fw_add_list);
            let fw_add_end = self.sprites.len() as u32;

            // 3. Text blocks & glyphs
            let text_tri_start = self.verts.len() as u32;
            let text_glyph_start = self.glyphs.len() as u32;
            for s in &cp.shots {
                let vis_end = s.exit_at + s.exit_duration + 0.15;
                if time < s.launch_at - 0.1 || time > vis_end {
                    continue;
                }
                if let Some(bt) = &s.built_text {
                    let ox = s.region_cx * w;
                    let oy = s.region_cy * h + s.world_y + rise_y;
                    let mark = (self.verts.len(), self.glyphs.len());
                    bt.emit(
                        time,
                        ox,
                        oy,
                        1.0,
                        eff.block_opacity,
                        true,
                        atlas,
                        &mut self.verts,
                        &mut self.glyphs,
                    );
                    s.holder.risen(rise_y).flatten(&mut self.verts[mark.0..], &mut [], &mut self.glyphs[mark.1..]);
                }
            }
            let text_tri_end = self.verts.len() as u32;
            let text_glyph_end = self.glyphs.len() as u32;

            // 4. Front ornaments, front collage & ambient foreground
            let front_tri_start = self.verts.len() as u32;
            let front_sp_start = self.sprites.len() as u32;
            let front_glyph_start = self.glyphs.len() as u32;
            if !eff.text_only {
                for s in &cp.shots {
                    let vis_end = s.max_burst_end.max(s.exit_at + s.exit_duration);
                    if time < s.launch_at - 0.1 || time > vis_end + 0.1 {
                        continue;
                    }
                    let ox = s.region_cx * w;
                    let oy = s.region_cy * h + s.world_y + rise_y;
                    let mark = (self.verts.len(), self.sprites.len(), self.glyphs.len());
                    for orn in &s.ornaments {
                        if orn.layer == OrnamentLayer::Front {
                            let anchors_ref = &orn.ctx.settled_anchors;
                            emit_ornament(
                                &orn.ctx, time, ox, oy, anchors_ref, 1.0, atlas,
                                &mut self.verts, &mut self.sprites, &mut self.glyphs,
                            );
                        }
                    }
                    for item in &s.collage {
                        let is_back = matches!(
                            item,
                            CollageItem::Patch { .. }
                                | CollageItem::Window { .. }
                                | CollageItem::Sticker { back_layer: true, .. }
                        );
                        if !is_back {
                            emit_collage_item(
                                item, time, ox, oy, 1.0, unit, &cp.palette, atlas, font_style,
                                &mut self.verts, &mut self.sprites, &mut self.glyphs,
                            );
                        }
                    }
                    s.holder.risen(rise_y).flatten(&mut self.verts[mark.0..], &mut self.sprites[mark.1..], &mut self.glyphs[mark.2..]);
                }
                cp.ambient.emit_front(time, rise_y, active_collage, &mut self.sprites);
            }
            let front_tri_end = self.verts.len() as u32;
            let front_sp_end = self.sprites.len() as u32;
            let front_glyph_end = self.glyphs.len() as u32;

            layer_draws.push(HanabiLayerDraws {
                view,
                pose_blur: eff_blur,
                pose_alpha: eff_alpha,
                has_fireworks: fw_norm_end > fw_norm_start || fw_add_end > fw_add_start,
                fw_normal_sprites: fw_norm_start..fw_norm_end,
                fw_add_sprites: fw_add_start..fw_add_end,
                back_sprites: back_sp_start..back_sp_end,
                back_tris: back_tri_start..back_tri_end,
                text_tris: text_tri_start..text_tri_end,
                text_glyphs: text_glyph_start..text_glyph_end,
                front_tris: front_tri_start..front_tri_end,
                front_sprites: front_sp_start..front_sp_end,
                front_glyphs: front_glyph_start..front_glyph_end,
            });
        }

        // Outro Credits (`er`)
        let mut credits_fw_norm = 0..0u32;
        let mut credits_fw_add = 0..0u32;
        let mut credits_tris = 0..0u32;
        let mut credits_sprites = 0..0u32;
        let mut credits_glyphs = 0..0u32;
        if credits.active
            && credits.poster_alpha > 0.002
            && let Some(le) = self.program.lyric_end_time
            && let Some(cc) = self.cached_credits.as_ref()
        {
            let local_t = (time - le).max(0.0);
            let mut c_add = Vec::new();
            let c_fn_s = self.sprites.len() as u32;
            if !eff.text_only {
                if eff.launches {
                    for l in &cc.launches {
                        emit_launch_sprites(l, local_t, unit, 0.0, 0.0, &mut self.sprites, 64);
                    }
                }
                let plan_refs: Vec<&BurstPlan> = cc.burst_plans.iter().collect();
                emit_burst_plans(
                    &plan_refs, local_t, 0.0, 0.0, credits.poster_alpha,
                    &mut self.sprites, &mut c_add, 1200,
                );
            }
            credits_fw_norm = c_fn_s..self.sprites.len() as u32;
            let c_fa_s = self.sprites.len() as u32;
            self.sprites.extend_from_slice(&c_add);
            credits_fw_add = c_fa_s..self.sprites.len() as u32;

            let ct_s = self.verts.len() as u32;
            let cs_s = self.sprites.len() as u32;
            let cg_s = self.glyphs.len() as u32;
            emit_credits_text_and_collage(
                local_t,
                credits.poster_alpha,
                w,
                h,
                &cc.palette,
                title,
                artist,
                cc.title_built.as_ref(),
                !eff.text_only && eff.collage > 0.002,
                atlas,
                font_style,
                &mut self.verts,
                &mut self.sprites,
                &mut self.glyphs,
            );
            credits_tris = ct_s..self.verts.len() as u32;
            credits_sprites = cs_s..self.sprites.len() as u32;
            credits_glyphs = cg_s..self.glyphs.len() as u32;
        }

        // Overlay Frame (`Bi`)
        let overlay_tri_start = self.verts.len() as u32;
        let overlay_glyph_start = self.glyphs.len() as u32;
        if eff.overlay_frame && !eff.text_only {
            let active_p = layers_meta.last().map(|l| l.paragraph_index).unwrap_or(0);
            let ov_pal = self
                .cached_paras
                .get(active_p)
                .and_then(|o| o.as_ref())
                .map(|c| c.palette.clone())
                .unwrap_or_else(|| {
                    build_palette(PaletteId::Gold, &theme, eff.color_mode, !has_custom_bg)
                });
            emit_overlay_frame(
                w,
                h,
                &ov_pal,
                atlas,
                font_style,
                &mut self.verts,
                &mut self.glyphs,
            );
        }
        let overlay_tris = overlay_tri_start..self.verts.len() as u32;
        let overlay_glyphs = overlay_glyph_start..self.glyphs.len() as u32;

        // Sky & Screen Bloom
        let sky_stops = sky_gradient_stops(&theme);
        let sky_clear_rgb = rgb_u32_to_unit(SKY_CLEAR_HEX);
        let bg_fallback_rgb = [
            f32::from(theme.background.r) / 255.0,
            f32::from(theme.background.g) / 255.0,
            f32::from(theme.background.b) / 255.0,
        ];
        let clear_rgb = if eff.sky >= 0.5 && !eff.text_only {
            sky_clear_rgb
        } else {
            bg_fallback_rgb
        };
        let draw_sky = !has_custom_bg && !eff.text_only && eff.sky > 0.005;
        let sky_u = SkyUniforms {
            stop0: [sky_stops[0].0[0], sky_stops[0].0[1], sky_stops[0].0[2], sky_stops[0].1],
            stop1: [sky_stops[1].0[0], sky_stops[1].0[1], sky_stops[1].0[2], sky_stops[1].1],
            stop2: [sky_stops[2].0[0], sky_stops[2].0[1], sky_stops[2].0[2], sky_stops[2].1],
            stop3: [sky_stops[3].0[0], sky_stops[3].0[1], sky_stops[3].0[2], sky_stops[3].1],
            alpha_pad: [eff.sky, 0.0, 0.0, 0.0],
        };

        let fw_bloom_strength = if eff.text_only {
            0.0
        } else {
            1.1 * eff.glow * eff.render_quality.glow_scale()
        };
        let chorus_factor = eval_chorus_factor(&self.program.chorus, time);
        let screen_bloom_strength = if eff.text_only {
            0.0
        } else {
            eval_screen_bloom(eff.bloom, eff.chorus_bloom, chorus_factor)
        };

        HanabiDrawPlan {
            clear_sky_color: [clear_rgb[0] as f64, clear_rgb[1] as f64, clear_rgb[2] as f64, 1.0],
            draw_sky,
            sky: sky_u,
            fw_bloom_strength,
            screen_bloom_strength,
            layers: layer_draws,
            credits_active: credits.active && credits.poster_alpha > 0.002,
            credits_view: ViewUniforms::identity(width, height),
            credits_fw_normal: credits_fw_norm,
            credits_fw_add: credits_fw_add,
            credits_tris,
            credits_sprites,
            credits_glyphs,
            overlay_tris,
            overlay_glyphs,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_prepared(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        swap_view: &wgpu::TextureView,
        glyph_atlas_tex: &wgpu::Texture,
        width: u32,
        height: u32,
        plan: &HanabiDrawPlan,
        has_custom_bg: bool,
    ) {
        self.gpu.draw_prepared(
            device,
            queue,
            encoder,
            swap_view,
            glyph_atlas_tex,
            width,
            height,
            &self.verts,
            &self.sprites,
            &self.glyphs,
            plan,
            has_custom_bg,
        );
    }

    pub fn last_counts(&self) -> (usize, usize, usize) {
        (self.verts.len(), self.sprites.len(), self.glyphs.len())
    }
}
