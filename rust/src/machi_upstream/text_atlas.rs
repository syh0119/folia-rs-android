//! CPU 2D Canvas rasterizer for Machi's lyric billboard (`Yo`), LED ticker strips (`Do`),
//! Kowloon hologram (`Dc`), static storefront signs, nobori flags, station 7-segment fuel price pylon,
//! and radial light pool alpha maps (`Ma`, `xo`).

use crate::fonts::{ATLAS_SIZE, FontStyleKind, GlyphAtlas};
use crate::lyrics::{LyricSong, LyricLine};
use crate::machi_upstream::palette::{BoardTarget, MachiPalette, SeedRng, format_ticker_text};

#[derive(Clone)]
pub struct RgbaCanvas {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl RgbaCanvas {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            data: vec![0u8; (width * height * 4) as usize],
        }
    }

    pub fn clear(&mut self, rgba: [u8; 4]) {
        for px in self.data.chunks_exact_mut(4) {
            px.copy_from_slice(&rgba);
        }
    }

    pub fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, rgba: [u8; 4]) {
        let x0 = (x.floor() as i32).max(0) as u32;
        let y0 = (y.floor() as i32).max(0) as u32;
        let x1 = ((x + w).ceil() as i32).clamp(0, self.width as i32) as u32;
        let y1 = ((y + h).ceil() as i32).clamp(0, self.height as i32) as u32;
        for py in y0..y1 {
            for px in x0..x1 {
                self.blend_pixel(px, py, rgba);
            }
        }
    }

    pub fn fill_round_rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, rgba: [u8; 4]) {
        let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
        let x0 = (x.floor() as i32).max(0) as u32;
        let y0 = (y.floor() as i32).max(0) as u32;
        let x1 = ((x + w).ceil() as i32).clamp(0, self.width as i32) as u32;
        let y1 = ((y + h).ceil() as i32).clamp(0, self.height as i32) as u32;
        let cx0 = x + r;
        let cx1 = x + w - r;
        let cy0 = y + r;
        let cy1 = y + h - r;
        for py in y0..y1 {
            let fy = py as f32 + 0.5;
            for px in x0..x1 {
                let fx = px as f32 + 0.5;
                let dx = if fx < cx0 {
                    cx0 - fx
                } else if fx > cx1 {
                    fx - cx1
                } else {
                    0.0
                };
                let dy = if fy < cy0 {
                    cy0 - fy
                } else if fy > cy1 {
                    fy - cy1
                } else {
                    0.0
                };
                let dist = (dx * dx + dy * dy).sqrt() - r;
                if dist < 0.7 {
                    let cov = (0.7 - dist).clamp(0.0, 1.0);
                    let a = ((rgba[3] as f32) * cov).round() as u8;
                    self.blend_pixel(px, py, [rgba[0], rgba[1], rgba[2], a]);
                }
            }
        }
    }

    pub fn stroke_rect(&mut self, x: f32, y: f32, w: f32, h: f32, lw: f32, rgba: [u8; 4]) {
        self.fill_rect(x, y, w, lw, rgba);
        self.fill_rect(x, y + h - lw, w, lw, rgba);
        self.fill_rect(x, y, lw, h, rgba);
        self.fill_rect(x + w - lw, y, lw, h, rgba);
    }

    pub fn stroke_round_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        lw: f32,
        rgba: [u8; 4],
    ) {
        let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
        let half_lw = lw * 0.5;
        let x0 = ((x - half_lw - 1.0).floor() as i32).max(0) as u32;
        let y0 = ((y - half_lw - 1.0).floor() as i32).max(0) as u32;
        let x1 = ((x + w + half_lw + 1.0).ceil() as i32).clamp(0, self.width as i32) as u32;
        let y1 = ((y + h + half_lw + 1.0).ceil() as i32).clamp(0, self.height as i32) as u32;
        let cx0 = x + r;
        let cx1 = x + w - r;
        let cy0 = y + r;
        let cy1 = y + h - r;
        for py in y0..y1 {
            let fy = py as f32 + 0.5;
            for px in x0..x1 {
                let fx = px as f32 + 0.5;
                let dx = if fx < cx0 {
                    cx0 - fx
                } else if fx > cx1 {
                    fx - cx1
                } else {
                    0.0
                };
                let dy = if fy < cy0 {
                    cy0 - fy
                } else if fy > cy1 {
                    fy - cy1
                } else {
                    0.0
                };
                let sd = if dx > 0.0 || dy > 0.0 {
                    (dx * dx + dy * dy).sqrt() - r
                } else {
                    -((fx - x).min(x + w - fx).min(fy - y).min(y + h - fy))
                };
                let d = sd.abs() - half_lw;
                if d < 0.9 {
                    let cov = (0.9 - d).clamp(0.0, 1.0);
                    let a = ((rgba[3] as f32) * cov).round() as u8;
                    self.blend_pixel(px, py, [rgba[0], rgba[1], rgba[2], a]);
                }
            }
        }
    }

    pub fn fill_circle(&mut self, cx: f32, cy: f32, radius: f32, rgba: [u8; 4]) {
        let x0 = ((cx - radius - 1.0).floor() as i32).max(0) as u32;
        let y0 = ((cy - radius - 1.0).floor() as i32).max(0) as u32;
        let x1 = ((cx + radius + 1.0).ceil() as i32).clamp(0, self.width as i32) as u32;
        let y1 = ((cy + radius + 1.0).ceil() as i32).clamp(0, self.height as i32) as u32;
        for py in y0..y1 {
            let dy = py as f32 + 0.5 - cy;
            for px in x0..x1 {
                let dx = px as f32 + 0.5 - cx;
                let d = (dx * dx + dy * dy).sqrt() - radius;
                if d < 0.8 {
                    let cov = (0.8 - d).clamp(0.0, 1.0);
                    let a = ((rgba[3] as f32) * cov).round() as u8;
                    self.blend_pixel(px, py, [rgba[0], rgba[1], rgba[2], a]);
                }
            }
        }
    }

    pub fn draw_line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, lw: f32, rgba: [u8; 4]) {
        let r = lw * 0.5 + 1.0;
        let min_x = (x0.min(x1) - r).floor().max(0.0) as u32;
        let min_y = (y0.min(y1) - r).floor().max(0.0) as u32;
        let max_x = ((x0.max(x1) + r).ceil() as u32).min(self.width);
        let max_y = ((y0.max(y1) + r).ceil() as u32).min(self.height);
        let vx = x1 - x0;
        let vy = y1 - y0;
        let len2 = (vx * vx + vy * vy).max(1e-5);
        for py in min_y..max_y {
            let fy = py as f32 + 0.5;
            for px in min_x..max_x {
                let fx = px as f32 + 0.5;
                let t = (((fx - x0) * vx + (fy - y0) * vy) / len2).clamp(0.0, 1.0);
                let dx = fx - (x0 + vx * t);
                let dy = fy - (y0 + vy * t);
                let d = (dx * dx + dy * dy).sqrt() - lw * 0.5;
                if d < 0.8 {
                    let cov = (0.8 - d).clamp(0.0, 1.0);
                    let a = ((rgba[3] as f32) * cov).round() as u8;
                    self.blend_pixel(px, py, [rgba[0], rgba[1], rgba[2], a]);
                }
            }
        }
    }

    pub fn draw_polygon_filled(&mut self, pts: &[(f32, f32)], rgba: [u8; 4]) {
        if pts.len() < 3 {
            return;
        }
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for &(x, y) in pts {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
        let x0 = (min_x.floor() as i32).max(0) as u32;
        let y0 = (min_y.floor() as i32).max(0) as u32;
        let x1 = (max_x.ceil() as i32).clamp(0, self.width as i32) as u32;
        let y1 = (max_y.ceil() as i32).clamp(0, self.height as i32) as u32;
        for py in y0..y1 {
            let fy = py as f32 + 0.5;
            for px in x0..x1 {
                let fx = px as f32 + 0.5;
                let mut inside = false;
                let mut j = pts.len() - 1;
                for i in 0..pts.len() {
                    let (xi, yi) = pts[i];
                    let (xj, yj) = pts[j];
                    if ((yi > fy) != (yj > fy))
                        && (fx < (xj - xi) * (fy - yi) / (yj - yi + 1e-6) + xi)
                    {
                        inside = !inside;
                    }
                    j = i;
                }
                if inside {
                    self.blend_pixel(px, py, rgba);
                }
            }
        }
    }

    pub fn draw_icon_badge(
        &mut self,
        icon_idx: usize,
        x: f32,
        y: f32,
        size: f32,
        rgba: [u8; 4],
        lw: f32,
    ) {
        let s = size / 24.0;
        let scale_lw = (lw * s).max(1.2);
        match icon_idx % 4 {
            0 => {
                // Storefront awning + frame (`Store`)
                self.stroke_round_rect(x + 3.0 * s, y + 10.0 * s, 18.0 * s, 10.0 * s, 1.0 * s, scale_lw, rgba);
                self.draw_line(x + 2.0 * s, y + 7.0 * s, x + 22.0 * s, y + 7.0 * s, scale_lw, rgba);
                self.draw_line(x + 4.0 * s, y + 4.0 * s, x + 20.0 * s, y + 4.0 * s, scale_lw, rgba);
                self.draw_line(x + 2.0 * s, y + 7.0 * s, x + 4.0 * s, y + 4.0 * s, scale_lw, rgba);
                self.draw_line(x + 22.0 * s, y + 7.0 * s, x + 20.0 * s, y + 4.0 * s, scale_lw, rgba);
                self.stroke_round_rect(x + 9.0 * s, y + 14.0 * s, 6.0 * s, 6.0 * s, 0.5 * s, scale_lw, rgba);
            }
            1 => {
                // Umbrella (`Umbrella`)
                let cx = x + 12.0 * s;
                let cy = y + 12.0 * s;
                for i in 0..8 {
                    let a0 = std::f32::consts::PI + (i as f32 / 8.0) * std::f32::consts::PI;
                    let a1 = std::f32::consts::PI + ((i + 1) as f32 / 8.0) * std::f32::consts::PI;
                    self.draw_line(
                        cx + a0.cos() * 9.0 * s,
                        cy + a0.sin() * 9.0 * s,
                        cx + a1.cos() * 9.0 * s,
                        cy + a1.sin() * 9.0 * s,
                        scale_lw,
                        rgba,
                    );
                }
                self.draw_line(x + 3.0 * s, cy, x + 21.0 * s, cy, scale_lw, rgba);
                self.draw_line(cx, cy, cx, y + 20.0 * s, scale_lw, rgba);
            }
            2 => {
                // Cloud + rain (`CloudRain`)
                self.stroke_round_rect(x + 4.0 * s, y + 7.0 * s, 16.0 * s, 8.0 * s, 4.0 * s, scale_lw, rgba);
                self.draw_line(x + 8.0 * s, y + 17.0 * s, x + 7.0 * s, y + 21.0 * s, scale_lw, rgba);
                self.draw_line(x + 12.0 * s, y + 17.0 * s, x + 11.0 * s, y + 21.0 * s, scale_lw, rgba);
                self.draw_line(x + 16.0 * s, y + 17.0 * s, x + 15.0 * s, y + 21.0 * s, scale_lw, rgba);
            }
            _ => {
                // Crescent / Moon (`Moon`)
                let cx = x + 12.0 * s;
                let cy = y + 12.0 * s;
                for i in 0..12 {
                    let a0 = 0.6 + (i as f32 / 12.0) * 4.5;
                    let a1 = 0.6 + ((i + 1) as f32 / 12.0) * 4.5;
                    self.draw_line(
                        cx + a0.cos() * 8.0 * s,
                        cy + a0.sin() * 8.0 * s,
                        cx + a1.cos() * 8.0 * s,
                        cy + a1.sin() * 8.0 * s,
                        scale_lw,
                        rgba,
                    );
                }
            }
        }
    }

    pub fn draw_text_centered(
        &mut self,
        atlas: &mut GlyphAtlas,
        style: FontStyleKind,
        text: &str,
        cx: f32,
        cy: f32,
        px_size: f32,
        max_width: f32,
        rgba: [u8; 4],
    ) {
        if text.trim().is_empty() {
            return;
        }
        let raw_w = measure_string(atlas, style, text, px_size);
        let eff_px = if raw_w > max_width && raw_w > 1.0 {
            (px_size * max_width / raw_w).max(6.0)
        } else {
            px_size
        };
        let total_w = measure_string(atlas, style, text, eff_px);
        let start_x = cx - total_w * 0.5;
        let baseline_y = cy + eff_px * 0.34;
        self.draw_text_left(atlas, style, text, start_x, baseline_y, eff_px, rgba);
    }

    pub fn draw_text_left(
        &mut self,
        atlas: &mut GlyphAtlas,
        style: FontStyleKind,
        text: &str,
        x: f32,
        baseline_y: f32,
        px_size: f32,
        rgba: [u8; 4],
    ) {
        let mut cursor = x;
        for ch in text.chars() {
            let mut buf = [0u8; 4];
            let s = ch.encode_utf8(&mut buf);
            let g = atlas.get_or_rasterize(s, px_size, style);
            let scale = px_size / g.bucket_px.max(1.0);
            if g.width > 0.0 && g.height > 0.0 {
                let dx0 = cursor + g.left * scale;
                let dy0 = baseline_y - g.top * scale;
                let dw = g.width * scale;
                let dh = g.height * scale;
                self.blit_atlas_glyph(atlas, &g, dx0, dy0, dw, dh, rgba);
            }
            cursor += g.advance * scale;
        }
    }

    /// Neon glow stroke + bright white core text (`la`).
    pub fn draw_neon_text_centered(
        &mut self,
        atlas: &mut GlyphAtlas,
        style: FontStyleKind,
        text: &str,
        cx: f32,
        cy: f32,
        px_size: f32,
        max_width: f32,
        glow_rgb: [u8; 3],
    ) {
        let offsets = [
            (-2.0, 0.0), (2.0, 0.0), (0.0, -2.0), (0.0, 2.0),
            (-1.4, -1.4), (1.4, -1.4), (-1.4, 1.4), (1.4, 1.4),
        ];
        for (ox, oy) in offsets {
            self.draw_text_centered(
                atlas,
                style,
                text,
                cx + ox,
                cy + oy,
                px_size,
                max_width,
                [glow_rgb[0], glow_rgb[1], glow_rgb[2], 96],
            );
        }
        self.draw_text_centered(
            atlas,
            style,
            text,
            cx,
            cy,
            px_size,
            max_width,
            [glow_rgb[0], glow_rgb[1], glow_rgb[2], 240],
        );
        self.draw_text_centered(
            atlas,
            style,
            text,
            cx,
            cy,
            px_size,
            max_width,
            [255, 255, 255, 220],
        );
    }

    fn blit_atlas_glyph(
        &mut self,
        atlas: &GlyphAtlas,
        g: &crate::fonts::AtlasGlyph,
        dx0: f32,
        dy0: f32,
        dw: f32,
        dh: f32,
        rgba: [u8; 4],
    ) {
        if dw <= 0.1 || dh <= 0.1 {
            return;
        }
        let ix0 = (dx0.floor() as i32).max(0) as u32;
        let iy0 = (dy0.floor() as i32).max(0) as u32;
        let ix1 = ((dx0 + dw).ceil() as i32).clamp(0, self.width as i32) as u32;
        let iy1 = ((dy0 + dh).ceil() as i32).clamp(0, self.height as i32) as u32;
        let au0 = g.u0 * ATLAS_SIZE as f32;
        let av0 = g.v0 * ATLAS_SIZE as f32;
        let au1 = g.u1 * ATLAS_SIZE as f32;
        let av1 = g.v1 * ATLAS_SIZE as f32;
        for py in iy0..iy1 {
            let v = (py as f32 + 0.5 - dy0) / dh;
            if !(0.0..=1.0).contains(&v) {
                continue;
            }
            let sy = (av0 + v * (av1 - av0)).floor().clamp(0.0, (ATLAS_SIZE - 1) as f32) as u32;
            for px in ix0..ix1 {
                let u = (px as f32 + 0.5 - dx0) / dw;
                if !(0.0..=1.0).contains(&u) {
                    continue;
                }
                let sx = (au0 + u * (au1 - au0)).floor().clamp(0.0, (ATLAS_SIZE - 1) as f32) as u32;
                let alpha = atlas.data[(sy * ATLAS_SIZE + sx) as usize];
                if alpha > 0 {
                    let a = ((alpha as u32 * rgba[3] as u32) / 255) as u8;
                    self.blend_pixel(px, py, [rgba[0], rgba[1], rgba[2], a]);
                }
            }
        }
    }

    #[inline]
    pub fn blend_pixel(&mut self, x: u32, y: u32, src: [u8; 4]) {
        if src[3] == 0 {
            return;
        }
        let idx = ((y * self.width + x) * 4) as usize;
        if src[3] == 255 {
            self.data[idx..idx + 4].copy_from_slice(&src);
            return;
        }
        let sa = src[3] as f32 / 255.0;
        let inv = 1.0 - sa;
        self.data[idx] = (src[0] as f32 * sa + self.data[idx] as f32 * inv).round() as u8;
        self.data[idx + 1] = (src[1] as f32 * sa + self.data[idx + 1] as f32 * inv).round() as u8;
        self.data[idx + 2] = (src[2] as f32 * sa + self.data[idx + 2] as f32 * inv).round() as u8;
        self.data[idx + 3] = (255.0 * (sa + (self.data[idx + 3] as f32 / 255.0) * inv)).round() as u8;
    }
}

pub fn measure_string(atlas: &mut GlyphAtlas, style: FontStyleKind, text: &str, px: f32) -> f32 {
    let mut w = 0.0;
    for ch in text.chars() {
        let mut buf = [0u8; 4];
        let s = ch.encode_utf8(&mut buf);
        let g = atlas.get_or_rasterize(s, px, style);
        let scale = px / g.bucket_px.max(1.0);
        w += g.advance * scale;
    }
    w
}

pub fn srgb_to_rgba_u8(srgb: [f32; 3], a: u8) -> [u8; 4] {
    [
        (srgb[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (srgb[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (srgb[2].clamp(0.0, 1.0) * 255.0).round() as u8,
        a,
    ]
}

// ============================================================================
// Lyric Screen (`Yo`, 1024x512 — top half unlit, bottom half lit)
// ============================================================================

#[derive(Clone, Debug)]
pub struct ScreenRowLayout {
    pub glyphs: Vec<ScreenGlyph>,
    pub font_px: f32,
    pub center_y: f32,
    pub bottom: f32,
}

#[derive(Clone, Debug)]
pub struct ScreenGlyph {
    pub start_time: f32,
    pub end_time: f32,
    pub x0: f32,
    pub x1: f32,
}

#[derive(Clone, Debug)]
pub struct ScreenLayout {
    pub rows: Vec<ScreenRowLayout>,
    pub width: f32,
    pub height: f32,
}

impl ScreenLayout {
    pub fn row_bottoms(&self) -> [f32; 3] {
        let mut out = [1.0f32; 3];
        for (i, r) in self.rows.iter().take(3).enumerate() {
            out[i] = if i + 1 == self.rows.len() {
                1.0
            } else {
                r.bottom / self.height.max(1.0)
            };
        }
        out
    }

    pub fn eval_reveal(&self, t: f32) -> [f32; 3] {
        let mut out = [0.0f32; 3];
        for (i, r) in self.rows.iter().take(3).enumerate() {
            let mut cursor = r.glyphs.first().map(|g| g.x0).unwrap_or(0.0);
            for g in &r.glyphs {
                if t >= g.end_time {
                    cursor = g.x1;
                } else {
                    if t > g.start_time {
                        let span = (g.end_time - g.start_time).max(0.001);
                        cursor = g.x0 + (g.x1 - g.x0) * ((t - g.start_time) / span).min(1.0);
                    }
                    break;
                }
            }
            out[i] = (cursor / self.width.max(1.0)).clamp(0.0, 1.0);
        }
        out
    }
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0x3040..=0x30FF | 0xAC00..=0xD7AF
    )
}

fn tokenize_for_wrap(line: &LyricLine) -> Vec<Vec<(String, f32, f32)>> {
    let chars: Vec<(char, f32, f32)> = if line.segments.is_empty() {
        let n = line.full_text.chars().count().max(1);
        let dur = (line.end - line.start).max(0.8);
        line.full_text
            .chars()
            .enumerate()
            .map(|(i, c)| {
                let s = line.start + dur * (i as f32 / n as f32);
                let e = line.start + dur * ((i + 1) as f32 / n as f32);
                (c, s, e)
            })
            .collect()
    } else {
        let mut out = Vec::new();
        for w in &line.segments {
            let cnt = w.text.chars().count().max(1);
            let dur = (w.end - w.start).max(0.02);
            for (i, c) in w.text.chars().enumerate() {
                let s = w.start + dur * (i as f32 / cnt as f32);
                let e = w.start + dur * ((i + 1) as f32 / cnt as f32);
                out.push((c, s, e));
            }
        }
        out
    };

    let mut tokens: Vec<Vec<(String, f32, f32)>> = Vec::new();
    let mut cur: Vec<(String, f32, f32)> = Vec::new();
    for (c, s, e) in chars {
        let st = c.to_string();
        if c.is_whitespace() {
            cur.push((st, s, e));
            tokens.push(cur);
            cur = Vec::new();
        } else if is_cjk(c) {
            if !cur.is_empty() {
                tokens.push(cur);
                cur = Vec::new();
            }
            tokens.push(vec![(st, s, e)]);
        } else {
            cur.push((st, s, e));
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens
}

pub fn build_lyric_screen_canvas(
    atlas: &mut GlyphAtlas,
    style: FontStyleKind,
    target: BoardTarget,
    lines: &[LyricLine],
    song: &LyricSong,
    pal: &MachiPalette,
    aspect: f32,
) -> (RgbaCanvas, ScreenLayout) {
    let w = 1024u32;
    let h_half = ((w as f32 / aspect.max(0.5)).round() as u32).clamp(160, 512);
    let mut canvas = RgbaCanvas::new(w, h_half * 2);
    canvas.clear([0, 0, 0, 0]);

    let unlit_rgba = srgb_to_rgba_u8(pal.board_unlit_srgb, 255);
    let lit_rgba = srgb_to_rgba_u8(pal.board_lit_srgb, 255);
    let box_w = w as f32;
    let box_h = h_half as f32;
    let ref_px = 100.0f32;
    let usable_w = box_w * 0.90;

    let layout = match target {
        BoardTarget::Card => {
            let song_title = song.source.title.as_deref().unwrap_or("");
            let song_artist = song.source.artist.as_deref().unwrap_or("");
            let title = if song_title.is_empty() {
                "♪ MACHI".to_string()
            } else {
                format!("♪ {song_title}")
            };
            let sub = song_artist;
            let tw = measure_string(atlas, style, &title, ref_px).max(1.0);
            let font_px = (box_h * if sub.is_empty() { 0.50 } else { 0.40 })
                .min(usable_w / tw * ref_px);
            let sub_px = if sub.is_empty() {
                0.0
            } else {
                let sw = measure_string(atlas, style, sub, ref_px).max(1.0);
                (font_px * 0.52).min(usable_w / sw * ref_px)
            };
            let total_h = font_px * 1.15 + if sub.is_empty() { 0.0 } else { sub_px * 1.4 };
            let mut y = (box_h - total_h) * 0.5;

            let mut rows = Vec::new();
            let t_w = measure_string(atlas, style, &title, font_px);
            let tx = (box_w - t_w) * 0.5;
            let row_h0 = font_px * 1.15;
            let cy0 = y + row_h0 * 0.5;
            canvas.draw_text_left(atlas, style, &title, tx, cy0 + font_px * 0.34, font_px, lit_rgba);
            canvas.draw_text_left(
                atlas,
                style,
                &title,
                tx,
                cy0 + box_h + font_px * 0.34,
                font_px,
                lit_rgba,
            );
            rows.push(ScreenRowLayout {
                glyphs: vec![ScreenGlyph {
                    start_time: f32::NEG_INFINITY,
                    end_time: f32::NEG_INFINITY,
                    x0: tx,
                    x1: tx + t_w,
                }],
                font_px,
                center_y: cy0,
                bottom: y + row_h0,
            });
            y += row_h0;

            if !sub.is_empty() {
                let s_w = measure_string(atlas, style, sub, sub_px);
                let sx = (box_w - s_w) * 0.5;
                let row_h1 = sub_px * 1.4;
                let cy1 = y + row_h1 * 0.5;
                canvas.draw_text_left(atlas, style, sub, sx, cy1 + sub_px * 0.34, sub_px, unlit_rgba);
                canvas.draw_text_left(
                    atlas,
                    style,
                    sub,
                    sx,
                    cy1 + box_h + sub_px * 0.34,
                    sub_px,
                    unlit_rgba,
                );
                rows.push(ScreenRowLayout {
                    glyphs: vec![ScreenGlyph {
                        start_time: f32::NEG_INFINITY,
                        end_time: f32::NEG_INFINITY,
                        x0: sx,
                        x1: sx + s_w,
                    }],
                    font_px: sub_px,
                    center_y: cy1,
                    bottom: y + row_h1,
                });
            }

            ScreenLayout {
                rows,
                width: box_w,
                height: box_h,
            }
        }
        BoardTarget::Line(idx) => {
            let line = &lines[idx];
            let tokens = tokenize_for_wrap(line);
            let row_weights = [1.0f32, 0.94, 0.84];

            let mut best_rows: Option<(Vec<Vec<usize>>, f32, f32)> = None;
            let token_str = |slice: &[usize]| -> String {
                let mut s = String::new();
                for &ti in slice {
                    for (ch, _, _) in &tokens[ti] {
                        s.push_str(ch);
                    }
                }
                s.trim_end().to_string()
            };

            let all_idx: Vec<usize> = (0..tokens.len()).collect();
            for row_cnt in 1..=3.min(tokens.len().max(1)) {
                let groups: Vec<Vec<usize>> = if row_cnt == 1 || tokens.len() <= 1 {
                    vec![all_idx.clone()]
                } else {
                    let total_w = measure_string(atlas, style, &token_str(&all_idx), ref_px);
                    let target_w = total_w / row_cnt as f32;
                    let mut out = Vec::new();
                    let mut cur = Vec::new();
                    for (si, &ti) in all_idx.iter().enumerate() {
                        let rem_rows = row_cnt - out.len();
                        let rem_toks = all_idx.len() - si;
                        let mut cand = cur.clone();
                        cand.push(ti);
                        if !cur.is_empty()
                            && rem_rows > 1
                            && measure_string(atlas, style, &token_str(&cand), ref_px) > target_w * 1.04
                            && rem_toks >= rem_rows - 1
                        {
                            out.push(cur);
                            cur = vec![ti];
                        } else {
                            cur = cand;
                        }
                    }
                    if !cur.is_empty() {
                        out.push(cur);
                    }
                    out
                };

                let max_row_w = groups
                    .iter()
                    .map(|g| measure_string(atlas, style, &token_str(g), ref_px))
                    .fold(1.0f32, f32::max);
                let w_px = (usable_w / max_row_w) * ref_px;
                let h_px = if groups.len() == 1 {
                    box_h * 0.56
                } else {
                    (box_h * 0.86) / (groups.len() as f32 * 1.22)
                };
                let fpx = w_px.min(h_px);
                let score = fpx * row_weights[(groups.len() - 1).min(2)];
                if best_rows.as_ref().is_none_or(|b| score > b.2) {
                    best_rows = Some((groups, fpx, score));
                }
            }

            let (groups, fpx, _) = best_rows.unwrap_or_else(|| (vec![vec![]], box_h * 0.4, 0.0));
            let line_h = fpx * 1.22;
            let total_h = line_h * groups.len() as f32;
            let start_y = box_h * 0.5 - total_h * 0.5 + line_h * 0.5;
            let mut rows = Vec::new();

            for (ri, g) in groups.iter().enumerate() {
                let row_chars: Vec<(String, f32, f32)> = g
                    .iter()
                    .flat_map(|&ti| tokens[ti].iter().cloned())
                    .collect();
                let full_row: String = row_chars.iter().map(|c| c.0.as_str()).collect::<String>().trim_end().to_string();
                let row_w = measure_string(atlas, style, &full_row, fpx);
                let x_start = (box_w - row_w) * 0.5;
                let cy = start_y + ri as f32 * line_h;
                let mut acc = String::new();
                let mut glyphs = Vec::new();
                for (ch, st, en) in &row_chars {
                    let gx0 = x_start + measure_string(atlas, style, &acc, fpx);
                    acc.push_str(ch);
                    let gx1 = x_start + measure_string(atlas, style, &acc, fpx);
                    canvas.draw_text_left(atlas, style, ch, gx0, cy + fpx * 0.34, fpx, unlit_rgba);
                    canvas.draw_text_left(
                        atlas,
                        style,
                        ch,
                        gx0,
                        cy + box_h + fpx * 0.34,
                        fpx,
                        lit_rgba,
                    );
                    glyphs.push(ScreenGlyph {
                        start_time: *st,
                        end_time: *en,
                        x0: gx0,
                        x1: gx1,
                    });
                }
                rows.push(ScreenRowLayout {
                    glyphs,
                    font_px: fpx,
                    center_y: cy,
                    bottom: cy + line_h * 0.5,
                });
            }

            ScreenLayout {
                rows,
                width: box_w,
                height: box_h,
            }
        }
    };

    (canvas, layout)
}

/// LED Strip texture (`fa`, 2048x64, R-channel mask + used ratio).
pub fn build_led_strip_canvas(
    atlas: &mut GlyphAtlas,
    style: FontStyleKind,
    text: &str,
) -> (RgbaCanvas, f32) {
    let w = 2048u32;
    let h = 64u32;
    let mut canvas = RgbaCanvas::new(w, h);
    canvas.clear([0, 0, 0, 255]);
    let px = (h as f32 * 0.78).clamp(h as f32 * 0.4, h as f32 * 0.78);
    let raw_w = measure_string(atlas, style, text, px);
    let eff_px = if raw_w > w as f32 * 0.94 && raw_w > 1.0 {
        (px * (w as f32 * 0.94) / raw_w).max(h as f32 * 0.4)
    } else {
        px
    };
    let text_w = measure_string(atlas, style, text, eff_px);
    let pad = h as f32 * 1.5;
    canvas.draw_text_left(
        atlas,
        style,
        text,
        pad,
        h as f32 * 0.54 + eff_px * 0.34,
        eff_px,
        [255, 255, 255, 255],
    );
    let used = (text_w + h as f32 * 3.0).min(w as f32);
    (canvas, used / w as f32)
}

/// Kowloon Hologram texture (`Dc.paint`, 1024x376).
pub fn build_hologram_canvas(
    atlas: &mut GlyphAtlas,
    style: FontStyleKind,
    target: BoardTarget,
    lines: &[LyricLine],
    song: &LyricSong,
) -> RgbaCanvas {
    let w = 1024u32;
    let h = 376u32;
    let mut c = RgbaCanvas::new(w, h);
    c.clear([0, 0, 0, 255]);
    let song_title = song.source.title.as_deref().unwrap_or("");
    let song_artist = song.source.artist.as_deref().unwrap_or("");
    let title = if song_title.is_empty() { "KOWLOON" } else { song_title };
    let (label, text) = match target {
        BoardTarget::Line(idx) => {
            if let Some(n) = lines.get(idx + 1..).and_then(|s| s.iter().find(|l| !l.full_text.trim().is_empty())) {
                ("NEXT", n.full_text.trim().to_string())
            } else if let Some(tr) = song.source.lines.get(idx).and_then(|l| l.translation.as_deref()).filter(|s| !s.trim().is_empty()) {
                ("TRANSLATION", tr.trim().to_string())
            } else if song_artist.is_empty() {
                ("NOW PLAYING", title.to_string())
            } else {
                ("NOW PLAYING", format!("{title} — {song_artist}"))
            }
        }
        BoardTarget::Card => {
            if song_artist.is_empty() {
                ("NOW PLAYING", title.to_string())
            } else {
                ("NOW PLAYING", format!("{title} — {song_artist}"))
            }
        }
    };

    c.draw_text_left(
        atlas,
        FontStyleKind::SansBold,
        &format!("▸ {label}"),
        w as f32 * 0.05,
        h as f32 * 0.16,
        h as f32 * 0.10,
        [255, 255, 255, 192],
    );
    c.draw_text_centered(
        atlas,
        style,
        &text,
        w as f32 * 0.5,
        h as f32 * 0.58,
        h as f32 * 0.30,
        w as f32 * 0.88,
        [255, 255, 255, 255],
    );
    c
}

/// Station fuel pylon 7-segment clock/line board (`Rl`, 360x720).
pub fn draw_station_pylon_canvas(
    atlas: &mut GlyphAtlas,
    style: FontStyleKind,
    pal: &MachiPalette,
    song_time: f32,
    total_time: f32,
    line_index: i32,
    out: &mut RgbaCanvas,
) {
    let w = out.width as f32;
    let h = out.height as f32;
    out.fill_rect(0.0, 0.0, w, h, [244, 242, 236, 255]);
    let head_h = h * 0.34;
    let b0 = srgb_to_rgba_u8(pal.brand_srgb[0], 255);
    let b2 = srgb_to_rgba_u8(pal.brand_srgb[2], 255);
    out.fill_rect(0.0, 0.0, w, head_h, b0);
    out.fill_rect(0.0, head_h - h * 0.025, w, h * 0.025, b2);
    let icon_s = head_h * 0.62;
    out.draw_icon_badge(0, (w - icon_s) * 0.5, head_h * 0.08, icon_s, [255, 255, 255, 255], 2.3);
    out.draw_text_centered(
        atlas,
        FontStyleKind::SansBold,
        "SELF",
        w * 0.5,
        head_h * 0.84,
        head_h * 0.20,
        w * 0.8,
        [255, 255, 255, 255],
    );

    let fmt_mmss = |t: f32| -> String {
        let s = t.max(0.0).floor() as u32;
        format!("{:2}:{:02}", (s / 60).min(99), s % 60)
    };
    let rows = [
        ("レギュラー", fmt_mmss(song_time)),
        ("ハイオク", fmt_mmss(total_time)),
        (
            "軽油",
            if line_index >= 0 {
                format!("{:3}", line_index + 1)
            } else {
                "---".to_string()
            },
        ),
    ];
    let top = head_h + h * 0.03;
    let row_h = (h - top - h * 0.03) / 3.0;
    let digit_on = [255, 90, 60, 255];
    let digit_off = [36, 39, 46, 255];

    for (i, (label, val)) in rows.iter().enumerate() {
        let ay = top + i as f32 * row_h;
        let card_y = ay + row_h * 0.06;
        let card_h = row_h * 0.88;
        out.fill_rect(w * 0.05, card_y, w * 0.90, card_h, [22, 25, 31, 255]);
        out.draw_text_left(
            atlas,
            style,
            label,
            w * 0.10,
            card_y + card_h * 0.20,
            card_h * 0.17,
            [232, 234, 238, 255],
        );

        let dig_h = card_h * 0.48;
        let dig_w = dig_h * 0.52;
        let gap = dig_w * 0.30;
        let colon_w = dig_w * 0.48;
        let mut total_w = 0.0f32;
        let chars: Vec<char> = val.chars().collect();
        for (ci, &ch) in chars.iter().enumerate() {
            if ci > 0 && ch != ':' && chars[ci - 1] != ':' {
                total_w += gap;
            }
            total_w += if ch == ':' { colon_w } else { dig_w };
        }
        let mut vx = w * 0.90 - total_w;
        let vy = card_y + card_h * 0.36;
        for (ci, &ch) in chars.iter().enumerate() {
            if ci > 0 && ch != ':' && chars[ci - 1] != ':' {
                vx += gap;
            }
            if ch == ':' {
                out.fill_circle(vx + colon_w * 0.5, vy + dig_h * 0.32, dig_w * 0.09, digit_on);
                out.fill_circle(vx + colon_w * 0.5, vy + dig_h * 0.72, dig_w * 0.09, digit_on);
                vx += colon_w;
            } else {
                draw_7seg_digit(out, ch, vx, vy, dig_w, dig_h, digit_on, digit_off);
                vx += dig_w;
            }
        }
    }
}

fn draw_7seg_digit(
    c: &mut RgbaCanvas,
    ch: char,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    on: [u8; 4],
    off: [u8; 4],
) {
    let segs = match ch {
        '0' => "abcdef",
        '1' => "bc",
        '2' => "abdeg",
        '3' => "abcdg",
        '4' => "bcfg",
        '5' => "acdfg",
        '6' => "acdefg",
        '7' => "abc",
        '8' => "abcdefg",
        '9' => "abcdfg",
        '-' => "g",
        _ => "",
    };
    let t = (w * 0.18).max(2.0);
    let hd = h * 0.5;
    let seg_col = |k: char| if segs.contains(k) { on } else { off };
    c.fill_rect(x + t * 0.6, y, w - t * 1.2, t, seg_col('a'));
    c.fill_rect(x + t * 0.6, y + hd - t * 0.5, w - t * 1.2, t, seg_col('g'));
    c.fill_rect(x + t * 0.6, y + h - t, w - t * 1.2, t, seg_col('d'));
    c.fill_rect(x, y + t * 0.6, t, hd - t, seg_col('f'));
    c.fill_rect(x, y + hd + t * 0.4, t, hd - t * 1.1, seg_col('e'));
    c.fill_rect(x + w - t, y + t * 0.6, t, hd - t, seg_col('b'));
    c.fill_rect(x + w - t, y + hd + t * 0.4, t, hd - t * 1.1, seg_col('c'));
}

// ============================================================================
// Radial light pool & strip textures (`Ma`, `xo`)
// ============================================================================

pub fn generate_light_pool_texture(headlight_wedge: bool) -> RgbaCanvas {
    let mut c = RgbaCanvas::new(128, 128);
    for y in 0..128 {
        for x in 0..128 {
            let nx = (x as f32 + 0.5) / 128.0 * 2.0 - 1.0;
            let ny = (y as f32 + 0.5) / 128.0 * 2.0 - 1.0;
            let d = (nx * nx + ny * ny).sqrt();
            let dir_bias = if headlight_wedge {
                0.45 + 0.55 * (1.0 - (nx + 1.0) * 0.5)
            } else {
                1.0
            };
            let v = ((1.0 - d).max(0.0).powf(1.6) * dir_bias * 255.0).round() as u8;
            let idx = (y * 128 + x) * 4;
            c.data[idx] = v;
            c.data[idx + 1] = v;
            c.data[idx + 2] = v;
            c.data[idx + 3] = if headlight_wedge { 255 } else { v };
        }
    }
    c
}

pub fn generate_spill_strip_texture(round: bool) -> RgbaCanvas {
    let mut c = RgbaCanvas::new(128, 128);
    for y in 0..128 {
        for x in 0..128 {
            let nx = (x as f32 + 0.5) / 128.0 * 2.0 - 1.0;
            let ny = (y as f32 + 0.5) / 128.0 * 2.0 - 1.0;
            let d = if round {
                (nx * nx + ny * ny).sqrt()
            } else {
                (nx.abs() * 0.9).max(ny.abs())
            };
            let s = (1.0 - d).max(0.0);
            let k = if round { 1.0 } else { 0.55 + 0.45 * (1.0 - (ny + 1.0) * 0.5) };
            let v = (255.0 * s * s * k).round() as u8;
            let idx = (y * 128 + x) * 4;
            c.data[idx] = v;
            c.data[idx + 1] = v;
            c.data[idx + 2] = v;
            c.data[idx + 3] = 255;
        }
    }
    c
}

// ============================================================================
// Unified Scene Sign & Flag Atlas (`2048x1024`)
// ============================================================================

/// Subrect in normalized `[u0, v0, u1, v1]` inside the 2048x1024 sign atlas.
#[derive(Clone, Copy, Debug)]
pub struct SignUvRects {
    pub fascia: [f32; 4],
    pub pylon: [f32; 4],
    pub poster0: [f32; 4],
    pub poster1: [f32; 4],
    pub neon: [f32; 4],
    pub roof_logo: [f32; 4],
    pub a_frame: [f32; 4],
    pub flag0: [f32; 4],
    pub flag1: [f32; 4],
    pub flag2: [f32; 4],
    pub motel_tall: [f32; 4],
    pub motel_name: [f32; 4],
    pub motel_vac_no: [f32; 4],
    pub motel_vac_yes: [f32; 4],
    pub kowloon_bar: [f32; 4],
    pub kowloon_boards: [[f32; 4]; 11],
}

fn px_rect_to_uv(x: u32, y: u32, w: u32, h: u32, aw: f32, ah: f32) -> [f32; 4] {
    [
        x as f32 / aw,
        y as f32 / ah,
        (x + w) as f32 / aw,
        (y + h) as f32 / ah,
    ]
}

pub fn build_sign_atlas(
    atlas: &mut GlyphAtlas,
    style: FontStyleKind,
    pal: &MachiPalette,
    song: &LyricSong,
) -> (RgbaCanvas, SignUvRects) {
    let aw = 2048u32;
    let ah = 1024u32;
    let mut canvas = RgbaCanvas::new(aw, ah);
    canvas.clear([16, 20, 28, 255]);

    let song_title = song.source.title.as_deref().unwrap_or("");
    let song_artist = song.source.artist.as_deref().unwrap_or("");
    let title = if !song_title.is_empty() {
        song_title.to_string()
    } else if !song_artist.is_empty() {
        song_artist.to_string()
    } else {
        "KONBINI".to_string()
    };
    let b0 = srgb_to_rgba_u8(pal.brand_srgb[0], 255);
    let b1 = srgb_to_rgba_u8(pal.brand_srgb[1], 255);
    let b2 = srgb_to_rgba_u8(pal.brand_srgb[2], 255);
    let s_base = srgb_to_rgba_u8(pal.sign_base_srgb, 255);
    let s_text = srgb_to_rgba_u8(pal.sign_text_srgb, 255);
    let mut neon_u8 = [0u8; 3];
    neon_u8[0] = (pal.neon_srgb[0] * 255.0).round() as u8;
    neon_u8[1] = (pal.neon_srgb[1] * 255.0).round() as u8;
    neon_u8[2] = (pal.neon_srgb[2] * 255.0).round() as u8;

    // 1. Fascia (0, 0, 1024, 96)
    canvas.fill_rect(0.0, 0.0, 1024.0, 96.0, s_base);
    canvas.fill_circle(28.0 + 41.0, 48.0, 41.0, b0);
    canvas.draw_icon_badge(0, 28.0 + 16.0, 23.0, 50.0, [255, 255, 255, 255], 2.4);
    canvas.draw_text_centered(
        atlas,
        FontStyleKind::SansBold,
        &title,
        480.0,
        50.0,
        54.0,
        700.0,
        s_text,
    );
    canvas.fill_round_rect(865.0, 17.0, 144.0, 62.0, 12.0, b2);
    canvas.draw_text_centered(
        atlas,
        FontStyleKind::SansBold,
        "24H / SELF",
        937.0,
        49.0,
        32.0,
        120.0,
        [255, 255, 255, 255],
    );
    let fascia = px_rect_to_uv(0, 0, 1024, 96, aw as f32, ah as f32);

    // 2. Konbini Pylon (1024, 0, 256, 200)
    canvas.fill_rect(1024.0, 0.0, 256.0, 200.0, s_base);
    canvas.fill_rect(1024.0, 0.0, 256.0, 116.0, b0);
    canvas.fill_rect(1024.0, 116.0, 256.0, 10.0, b2);
    canvas.draw_icon_badge(0, 1024.0 + 84.0, 14.0, 88.0, [255, 255, 255, 255], 2.6);
    canvas.draw_text_centered(
        atlas,
        FontStyleKind::SansBold,
        "24 HOURS",
        1024.0 + 128.0,
        162.0,
        34.0,
        220.0,
        b2,
    );
    let pylon = px_rect_to_uv(1024, 0, 256, 200, aw as f32, ah as f32);

    // 3. Posters 0 & 1
    let mut draw_poster = |ox: u32, oy: u32, bg: [u8; 4], ink: [u8; 4], acc: [u8; 4], heading: &str, body: &str, tag: &str, icon: usize| {
        let pw = 180.0f32;
        let ph = 256.0f32;
        canvas.fill_rect(ox as f32, oy as f32, pw, ph, bg);
        canvas.stroke_rect(ox as f32 + 9.0, oy as f32 + 9.0, pw - 18.0, ph - 18.0, 3.0, [ink[0], ink[1], ink[2], 64]);
        canvas.draw_icon_badge(icon, ox as f32 + 45.0, oy as f32 + 30.0, 90.0, ink, 2.4);
        canvas.draw_text_centered(atlas, style, heading, ox as f32 + 90.0, oy as f32 + 162.0, 26.0, 150.0, ink);
        canvas.draw_text_centered(atlas, FontStyleKind::SansRegular, body, ox as f32 + 90.0, oy as f32 + 218.0, 16.0, 144.0, ink);
        canvas.fill_round_rect(ox as f32 + 108.0, oy as f32 + 10.0, 62.0, 24.0, 6.0, acc);
        canvas.draw_text_centered(atlas, FontStyleKind::SansBold, tag, ox as f32 + 139.0, oy as f32 + 22.0, 15.0, 54.0, [255, 255, 255, 255]);
    };
    draw_poster(
        1280,
        0,
        b1,
        b0,
        b2,
        if song_artist.is_empty() { &title } else { song_artist },
        "NOW ON SALE",
        "NEW",
        1,
    );
    draw_poster(
        1464,
        0,
        b2,
        [255, 255, 255, 255],
        b0,
        &title,
        "LIMITED",
        "限定",
        2,
    );
    let poster0 = px_rect_to_uv(1280, 0, 180, 256, aw as f32, ah as f32);
    let poster1 = px_rect_to_uv(1464, 0, 180, 256, aw as f32, ah as f32);

    // 4. Konbini Neon Badge (1648, 0, 192, 192)
    canvas.fill_rect(1648.0, 0.0, 192.0, 192.0, [0, 0, 0, 255]);
    canvas.draw_icon_badge(0, 1648.0 + 30.0, 30.0, 132.0, [neon_u8[0], neon_u8[1], neon_u8[2], 255], 3.0);
    canvas.draw_icon_badge(0, 1648.0 + 30.0, 30.0, 132.0, [255, 255, 255, 220], 1.2);
    let neon = px_rect_to_uv(1648, 0, 192, 192, aw as f32, ah as f32);

    // 5. Roof Logo Triangle (1840, 0, 208, 208)
    canvas.fill_rect(1840.0, 0.0, 208.0, 208.0, b0);
    canvas.stroke_round_rect(1840.0 + 18.0, 18.0, 172.0, 172.0, 12.0, 6.0, b1);
    canvas.stroke_round_rect(1840.0 + 26.0, 26.0, 156.0, 156.0, 10.0, 4.0, b2);
    canvas.draw_icon_badge(0, 1840.0 + 64.0, 64.0, 80.0, [255, 255, 255, 255], 2.5);
    let roof_logo = px_rect_to_uv(1840, 0, 208, 208, aw as f32, ah as f32);

    // 6. A-Frame Chalkboard (0, 104, 192, 256)
    canvas.fill_rect(0.0, 104.0, 192.0, 256.0, [122, 90, 58, 255]);
    canvas.fill_rect(10.0, 114.0, 172.0, 236.0, [31, 42, 37, 255]);
    canvas.draw_text_centered(atlas, style, "本日のテーマ", 96.0, 138.0, 17.0, 152.0, b0);
    canvas.draw_text_centered(atlas, style, &title, 96.0, 188.0, 24.0, 156.0, [238, 241, 234, 255]);
    canvas.draw_icon_badge(1, 74.0, 290.0, 44.0, b0, 1.8);
    let a_frame = px_rect_to_uv(0, 104, 192, 256, aw as f32, ah as f32);

    // 7. Nobori Flags 0..2 (200..470, y=104, w=88, h=256)
    let flag_specs = [
        (b0, [255, 255, 255, 255], title.as_str(), false),
        (b2, [255, 255, 255, 255], "新発売", true),
        (b1, s_text, "おでん", false),
    ];
    let mut flag_rects = [[0.0f32; 4]; 3];
    for (i, (bg, ink, txt, has_icon)) in flag_specs.iter().enumerate() {
        let fx = 200 + i as u32 * 92;
        let fy = 104u32;
        canvas.fill_rect(fx as f32, fy as f32, 88.0, 256.0, *bg);
        canvas.fill_rect(fx as f32, fy as f32 + 8.0, 88.0, 4.0, [255, 255, 255, 215]);
        canvas.fill_rect(fx as f32, fy as f32 + 244.0, 88.0, 4.0, [255, 255, 255, 215]);
        canvas.fill_rect(fx as f32, fy as f32, 7.0, 256.0, [0, 0, 0, 46]);
        let mut cy = fy as f32 + 46.0;
        if *has_icon {
            canvas.draw_icon_badge(0, fx as f32 + 22.0, fy as f32 + 22.0, 44.0, *ink, 2.2);
            cy += 44.0;
        }
        let glyphs: Vec<char> = txt.chars().take(6).collect();
        let step = ((240.0 - (cy - fy as f32)) / glyphs.len().max(1) as f32).min(36.0);
        for (gi, g) in glyphs.iter().enumerate() {
            let mut b = [0u8; 4];
            let gs = g.encode_utf8(&mut b);
            canvas.draw_text_centered(
                atlas,
                FontStyleKind::SansBold,
                gs,
                fx as f32 + 46.0,
                cy + gi as f32 * step,
                (step * 0.78).min(34.0),
                64.0,
                *ink,
            );
        }
        flag_rects[i] = px_rect_to_uv(fx, fy, 88, 256, aw as f32, ah as f32);
    }

    // 8. Motel Signs (480..1024, y=104)
    // Motel Tall (480, 104, 128, 360)
    canvas.fill_rect(480.0, 104.0, 128.0, 360.0, [16, 22, 28, 255]);
    for (mi, ch) in ['M', 'O', 'T', 'E', 'L'].iter().enumerate() {
        let mut b = [0u8; 4];
        canvas.draw_neon_text_centered(
            atlas,
            FontStyleKind::SansBold,
            ch.encode_utf8(&mut b),
            480.0 + 64.0,
            104.0 + 360.0 / 5.2 * (mi as f32 + 0.6),
            56.0,
            92.0,
            neon_u8,
        );
    }
    let motel_tall = px_rect_to_uv(480, 104, 128, 360, aw as f32, ah as f32);

    // Motel Name (616, 104, 384, 112)
    canvas.fill_rect(616.0, 104.0, 384.0, 112.0, [16, 22, 28, 255]);
    let b2_u8 = [
        (pal.brand_srgb[2][0] * 255.0).round() as u8,
        (pal.brand_srgb[2][1] * 255.0).round() as u8,
        (pal.brand_srgb[2][2] * 255.0).round() as u8,
    ];
    canvas.draw_neon_text_centered(
        atlas,
        style,
        &title,
        616.0 + 192.0,
        104.0 + 60.0,
        62.0,
        330.0,
        b2_u8,
    );
    let motel_name = px_rect_to_uv(616, 104, 384, 112, aw as f32, ah as f32);

    // Vacancy Off/On (616, 224 & 320, 320x88)
    for (idx, on) in [false, true].iter().enumerate() {
        let vy = 224 + idx as u32 * 96;
        canvas.fill_rect(616.0, vy as f32, 320.0, 88.0, [16, 22, 28, 255]);
        if *on {
            canvas.draw_neon_text_centered(atlas, FontStyleKind::SansBold, "NO", 666.0, vy as f32 + 48.0, 44.0, 80.0, [255, 59, 74]);
        } else {
            canvas.draw_text_centered(atlas, FontStyleKind::SansBold, "NO", 666.0, vy as f32 + 48.0, 44.0, 80.0, [58, 35, 40, 255]);
        }
        canvas.draw_neon_text_centered(atlas, FontStyleKind::SansBold, "VACANCY", 826.0, vy as f32 + 48.0, 44.0, 190.0, [88, 240, 160]);
    }
    let motel_vac_no = px_rect_to_uv(616, 224, 320, 88, aw as f32, ah as f32);
    let motel_vac_yes = px_rect_to_uv(616, 320, 320, 88, aw as f32, ah as f32);

    // 9. Kowloon Bar Main Sign (1008, 224, 720, 96)
    canvas.fill_rect(1008.0, 224.0, 720.0, 96.0, [19, 15, 25, 255]);
    // Cocktail glass icon on left
    let gx = 1008.0 + 54.0;
    let gy = 224.0 + 48.0;
    canvas.draw_line(gx - 28.0, gy - 26.0, gx + 28.0, gy - 26.0, 4.5, [63, 232, 255, 255]);
    canvas.draw_line(gx - 28.0, gy - 26.0, gx, gy + 4.0, 4.5, [63, 232, 255, 255]);
    canvas.draw_line(gx + 28.0, gy - 26.0, gx, gy + 4.0, 4.5, [63, 232, 255, 255]);
    canvas.draw_line(gx, gy + 4.0, gx, gy + 28.0, 4.5, [63, 232, 255, 255]);
    canvas.draw_line(gx - 15.0, gy + 28.0, gx + 15.0, gy + 28.0, 4.5, [63, 232, 255, 255]);
    canvas.draw_neon_text_centered(atlas, style, &title, 1008.0 + 360.0, 224.0 + 52.0, 52.0, 440.0, neon_u8);
    canvas.draw_neon_text_centered(atlas, FontStyleKind::SansBold, "酒吧", 1008.0 + 662.0, 224.0 + 50.0, 34.0, 88.0, [255, 79, 176]);
    let kowloon_bar = px_rect_to_uv(1008, 224, 720, 96, aw as f32, ah as f32);

    // 10. Kowloon Hanging / Shop / Billboard Signs (11 entries in bottom half y=480..1024)
    let mut kowloon_boards = [[0.0f32; 4]; 11];
    let mut rng = SeedRng::from_str(&format!("kowloon:signs:{song_title}"));
    let k_texts = [
        song_artist,
        "九龍城寨",
        "大牌檔",
        "義體診所",
        "夜總會",
        "麻雀館",
        "跌打",
        "大押",
        "冰室",
        "魚蛋粉",
        "卡拉OK",
    ];
    let k_pal: [([u8; 3], [u8; 3], bool); 6] = [
        ([19, 15, 25], [255, 79, 176], true),
        ([19, 15, 25], [63, 232, 255], true),
        ([19, 15, 25], [255, 181, 71], true),
        ([244, 239, 226], [200, 40, 44], false),
        ([255, 210, 63], [28, 28, 28], false),
        ([31, 111, 209], [255, 255, 255], false),
    ];
    for i in 0..11 {
        let bx = (i % 6) as u32 * 340;
        let by = 480 + (i / 6) as u32 * 260;
        let bw = 324u32;
        let bh = 240u32;
        let (bg, fg, is_neon) = if i == 1 {
            ([19, 15, 25], [255, 74, 90], true)
        } else if i == 2 {
            ([243, 234, 214], [198, 40, 44], false)
        } else {
            k_pal[((rng.next_f32() * 6.0) as usize).min(5)]
        };
        canvas.fill_rect(bx as f32, by as f32, bw as f32, bh as f32, [bg[0], bg[1], bg[2], 255]);
        canvas.stroke_round_rect(
            bx as f32 + 12.0,
            by as f32 + 12.0,
            bw as f32 - 24.0,
            bh as f32 - 24.0,
            10.0,
            5.0,
            [fg[0], fg[1], fg[2], 200],
        );
        let label = if k_texts[i].is_empty() { "龍城" } else { k_texts[i] };
        if is_neon {
            canvas.draw_neon_text_centered(
                atlas,
                style,
                label,
                bx as f32 + bw as f32 * 0.5,
                by as f32 + bh as f32 * 0.52,
                56.0,
                bw as f32 * 0.78,
                fg,
            );
        } else {
            canvas.draw_text_centered(
                atlas,
                style,
                label,
                bx as f32 + bw as f32 * 0.5,
                by as f32 + bh as f32 * 0.52,
                56.0,
                bw as f32 * 0.78,
                [fg[0], fg[1], fg[2], 255],
            );
        }
        kowloon_boards[i] = px_rect_to_uv(bx, by, bw, bh, aw as f32, ah as f32);
    }

    let rects = SignUvRects {
        fascia,
        pylon,
        poster0,
        poster1,
        neon,
        roof_logo,
        a_frame,
        flag0: flag_rects[0],
        flag1: flag_rects[1],
        flag2: flag_rects[2],
        motel_tall,
        motel_name,
        motel_vac_no,
        motel_vac_yes,
        kowloon_bar,
        kowloon_boards,
    };
    (canvas, rects)
}

#[allow(dead_code)]
pub fn _keep_ticker_helper(t: BoardTarget, l: &[LyricLine], s: &LyricSong) -> String {
    format_ticker_text(t, l, s, "MACHI")
}
