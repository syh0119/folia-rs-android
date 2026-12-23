//! Still (静止) — native port of upstream `Folia-rust/crates/folia-visualizer/src/styles/still.rs`
//! and `VisualizerStill.js`.
//!
//! Renders the previous, current and next lines as static centered text under an analytical
//! elliptical vignette, rebuilt only when the active line, viewport, song, or typography changes.
//! Zero audio modulation, zero bloom, zero synthetic motion.

use cosmic_text::{Align, Attrs, Buffer, Metrics, Shaping, Weight, Wrap};
use folia_core::{Line, Lyrics, Rgb, SubtitleContentMode, Theme};

use crate::fonts::GlyphAtlas;
use crate::lyrics::LyricSong;
use crate::modes::MotionOptions;
use crate::quad::QuadInstance;

pub const MAX_WIDTH: f32 = 896.0;
pub const SIDE_PADDING: f32 = 48.0;
pub const BOTTOM_PADDING: f32 = 64.0;
pub const GAP: f32 = 32.0;
pub const EMPTY_HEIGHT: f32 = 80.0;
pub const LINE_HEIGHT_RATIO: f32 = 1.22;

/// What the cached frame represents: rebuilding only when any field changes.
#[derive(Clone, Copy, PartialEq, Eq)]
struct FrameKey {
    revision: u64,
    index: Option<usize>,
    width_bits: u32,
    height_bits: u32,
    font_scale_bits: u32,
    translation: bool,
    daylight: bool,
    serif: bool,
    bold: bool,
    atlas_epoch: u64,
}

struct Block<'a> {
    content: &'a str,
    size_css: f32,
    weight: Weight,
    color: [f32; 4],
    gap_above_css: f32,
}

struct ShapedBlock {
    buffer: Buffer,
    height_phys: f32,
    gap_above_phys: f32,
    color: [f32; 4],
}

#[derive(Default)]
pub struct StillCache {
    key: Option<FrameKey>,
    quads: Vec<QuadInstance>,
    pub builds: u64,
    pub hits: u64,
}

/// The line on screen: the latest one that has started, or the first before any has.
pub fn current_index(lyrics: &Lyrics, time: f64) -> Option<usize> {
    if lyrics.lines.is_empty() {
        return None;
    }
    Some(lyrics.line_at(time).unwrap_or(0))
}

pub fn theme_for(daylight: bool) -> Theme {
    if daylight {
        Theme::DAYLIGHT
    } else {
        Theme::MIDNIGHT
    }
}

pub fn bg_clear_color(daylight: bool) -> [f64; 3] {
    let bg = theme_for(daylight).background;
    [
        f64::from(bg.r) / 255.0,
        f64::from(bg.g) / 255.0,
        f64::from(bg.b) / 255.0,
    ]
}

fn rgba(rgb: Rgb, alpha: f32) -> [f32; 4] {
    [
        f32::from(rgb.r) / 255.0,
        f32::from(rgb.g) / 255.0,
        f32::from(rgb.b) / 255.0,
        alpha.clamp(0.0, 1.0),
    ]
}

/// The line's text and translation with upstream sizes:
/// 2.5rem (40px) / 1.5rem (24px) current, 1.875rem (30px) / 1.25rem (20px) around it.
fn blocks<'a>(line: &'a Line, current: bool, options: MotionOptions) -> Vec<Block<'a>> {
    let theme = theme_for(options.daylight);
    let scale = options.font_scale;
    let (text_size, text_weight, text_alpha) = if current {
        (
            40.0,
            if options.bold {
                Weight::BOLD
            } else {
                Weight::NORMAL
            },
            1.0,
        )
    } else {
        (
            30.0,
            if options.bold {
                Weight::SEMIBOLD
            } else {
                Weight::NORMAL
            },
            0.3,
        )
    };
    let (sub_size, sub_weight, sub_alpha, sub_gap) = if current {
        (24.0, Weight::MEDIUM, 0.8, 12.0)
    } else {
        (20.0, Weight::NORMAL, 0.3, 8.0)
    };

    let mut out = Vec::with_capacity(2);
    if !line.text.is_empty() {
        out.push(Block {
            content: &line.text,
            size_css: text_size * scale,
            weight: text_weight,
            color: rgba(theme.primary, text_alpha),
            gap_above_css: 0.0,
        });
    }
    if options.translation
        && let Some(translation) = SubtitleContentMode::Translation.single(line)
    {
        out.push(Block {
            content: translation,
            size_css: sub_size * scale,
            weight: sub_weight,
            color: rgba(theme.secondary, sub_alpha),
            gap_above_css: sub_gap,
        });
    }
    out
}

fn shape_block(
    atlas: &mut GlyphAtlas,
    block: &Block<'_>,
    scale_factor: f32,
    max_width_phys: f32,
    serif: bool,
) -> ShapedBlock {
    let size_phys = (block.size_css * scale_factor).max(8.0);
    let line_height_phys = size_phys * LINE_HEIGHT_RATIO;
    let mut buffer = Buffer::new(
        &mut atlas.font_system,
        Metrics::new(size_phys, line_height_phys),
    );
    buffer.set_wrap(&mut atlas.font_system, Wrap::Word);
    buffer.set_size(&mut atlas.font_system, Some(max_width_phys), None);
    let family_name: Option<String> = match atlas.family_for(block.content, serif) {
        cosmic_text::Family::Name(s) => Some(s.to_owned()),
        _ => None,
    };
    let family = match family_name.as_deref() {
        Some(name) => cosmic_text::Family::Name(name),
        None if serif => cosmic_text::Family::Serif,
        None => cosmic_text::Family::SansSerif,
    };
    let attrs = Attrs::new().family(family).weight(block.weight);
    buffer.set_text(
        &mut atlas.font_system,
        block.content,
        &attrs,
        Shaping::Advanced,
    );
    for line in &mut buffer.lines {
        line.set_align(Some(Align::Center));
    }
    buffer.shape_until_scroll(&mut atlas.font_system, false);

    let run_count = buffer.layout_runs().count().max(1);
    let height_phys = run_count as f32 * line_height_phys;
    ShapedBlock {
        buffer,
        height_phys,
        gap_above_phys: block.gap_above_css * scale_factor,
        color: block.color,
    }
}

impl StillCache {
    /// Build or reuse the exact static quad list for Still (静止).
    pub fn prepare(
        &mut self,
        song: &LyricSong,
        t: f32,
        options: MotionOptions,
        width: f32,
        height: f32,
        atlas: &mut GlyphAtlas,
    ) -> (&[QuadInstance], [f64; 3]) {
        let index = current_index(&song.source, f64::from(t));
        let key = FrameKey {
            revision: song.revision,
            index,
            width_bits: width.to_bits(),
            height_bits: height.to_bits(),
            font_scale_bits: options.font_scale.to_bits(),
            translation: options.translation,
            daylight: options.daylight,
            serif: options.serif,
            bold: options.bold,
            atlas_epoch: atlas.epoch,
        };
        if self.key == Some(key) {
            self.hits += 1;
            return (&self.quads, bg_clear_color(options.daylight));
        }

        self.builds += 1;
        // Retry once if the shared atlas wraps and clears mid-frame so every quad UV stays valid.
        for _attempt in 0..2 {
            let epoch_before = atlas.epoch;
            self.rebuild(song, index, options, width, height, atlas);
            if atlas.epoch == epoch_before {
                break;
            }
        }
        self.key = Some(FrameKey {
            atlas_epoch: atlas.epoch,
            ..key
        });
        (&self.quads, bg_clear_color(options.daylight))
    }

    fn rebuild(
        &mut self,
        song: &LyricSong,
        index: Option<usize>,
        options: MotionOptions,
        width: f32,
        height: f32,
        atlas: &mut GlyphAtlas,
    ) {
        self.quads.clear();
        if width <= 0.0 || height <= 0.0 {
            return;
        }

        // 1. Exact elliptical vignette: `radial-gradient(ellipse at center, transparent 0%, #000 100%)`
        //    at 65% opacity (night) / 30% opacity (daylight).
        let vignette_alpha = if options.daylight { 0.30 } else { 0.65 };
        self.quads.push(QuadInstance {
            center: [width * 0.5, height * 0.5],
            half_size: [width * 0.5, height * 0.5],
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            color: [0.0, 0.0, 0.0, vignette_alpha],
            params: [0.0, 6.0, 0.0, 0.0],
        });

        let Some(index) = index else {
            return;
        };

        // CSS logical pixel space matching upstream iced/web stage.
        let scale_factor = (width.min(height) / 540.0).clamp(1.0, 2.6);
        let lw = (width / scale_factor).max(320.0);
        let max_width_css = (lw - SIDE_PADDING * 2.0).clamp(1.0, MAX_WIDTH);
        let max_width_phys = max_width_css * scale_factor;
        let left_phys = (width - max_width_phys) * 0.5;

        let slots: [Option<&Line>; 3] = [-1_isize, 0, 1].map(|offset| {
            index
                .checked_add_signed(offset)
                .and_then(|i| song.source.lines.get(i))
        });

        let mut shaped_groups: [Vec<ShapedBlock>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        let mut heights_phys = [0.0_f32; 3];

        for (slot_idx, maybe_line) in slots.iter().enumerate() {
            if let Some(line) = maybe_line {
                let raw_blocks = blocks(line, slot_idx == 1, options);
                let mut h = 0.0_f32;
                for blk in &raw_blocks {
                    let shaped = shape_block(atlas, blk, scale_factor, max_width_phys, options.serif);
                    h += shaped.gap_above_phys + shaped.height_phys;
                    shaped_groups[slot_idx].push(shaped);
                }
                heights_phys[slot_idx] = if shaped_groups[slot_idx].is_empty() {
                    EMPTY_HEIGHT * scale_factor
                } else {
                    h
                };
            } else {
                heights_phys[slot_idx] = EMPTY_HEIGHT * scale_factor;
            }
        }

        let gap_phys = GAP * scale_factor;
        let total_phys = heights_phys[0] + heights_phys[1] + heights_phys[2] + gap_phys * 2.0;
        let mut y = (height - BOTTOM_PADDING * scale_factor - total_phys) * 0.5;

        for (group, &group_h) in shaped_groups.iter().zip(&heights_phys) {
            let mut block_y = y;
            for shaped in group {
                block_y += shaped.gap_above_phys;
                for run in shaped.buffer.layout_runs() {
                    let baseline_y = block_y + run.line_y;
                    for glyph in run.glyphs {
                        let phys = glyph.physical((left_phys, baseline_y), 1.0);
                        let g = atlas.rasterize_cache_key(phys.cache_key);
                        if g.width <= 0.5 || g.height <= 0.5 {
                            continue;
                        }
                        let x0 = phys.x as f32 + g.left;
                        let y0 = phys.y as f32 - g.top;
                        self.quads.push(QuadInstance {
                            center: [x0 + g.width * 0.5, y0 + g.height * 0.5],
                            half_size: [g.width * 0.5, g.height * 0.5],
                            uv_rect: [g.u0, g.v0, g.u1, g.v1],
                            color: shaped.color,
                            params: [0.0, 0.0, 0.0, 0.0],
                        });
                    }
                }
                block_y += shaped.height_phys;
            }
            y += group_h + gap_phys;
        }
    }
}
