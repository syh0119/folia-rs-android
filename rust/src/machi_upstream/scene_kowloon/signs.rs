//! Kowloon signs. Scene order determines both the random stream and beat groups.
//! Only pack this scene's signs so their physical aspect ratios survive sampling.
use super::super::{
    palette::{MachiPalette, SeedRng, ensure_contrast, eval_flicker, saturate_brand, srgb_to_u8},
    text_atlas::{RgbaCanvas, SignUvRects, px_rect_to_uv},
};
use super::{BARSIGN_H, BARSIGN_W, BILLBOARD, HANG_SIGNS, STALL};
use crate::fonts::{FontStyleKind, GlyphAtlas};
use crate::lyrics::LyricSong;

#[derive(Debug, Copy, Clone, Default)]
pub struct Panel {
    pub uv: [f32; 4],
    pub group: usize,
    pub beat: usize,
}

type Color = [u8; 3];
const NEON: [Color; 6] = [
    [255, 79, 176],
    [63, 232, 255],
    [255, 181, 71],
    [87, 255, 154],
    [255, 90, 74],
    [179, 139, 255],
];
const BOXES: [(Color, Color); 5] = [
    ([244, 239, 226], [200, 40, 44]),
    ([255, 210, 63], [28, 28, 28]),
    ([216, 38, 44], [255, 244, 214]),
    ([31, 111, 209], [255; 3]),
    ([24, 160, 88], [255; 3]),
];

#[derive(Clone, Copy)]
enum Paint {
    Neon { ink: Color, border: Color },
    Box { bg: Color, ink: Color },
}

struct Label<'a> {
    text: &'a str,
    caption: &'static str,
    vertical: bool,
    paint: Paint,
    group: usize,
}

fn labels<'a>(seed: &str, artist: &'a str, artist_ink: Color) -> [Label<'a>; 10] {
    let mut vertical = vec![
        ("義體診所", "CYBER CLINIC"),
        ("夜總會", "NIGHT CLUB"),
        ("麻雀館", ""),
        ("跌打", ""),
        ("大押", ""),
        ("旅館", "HOTEL"),
        ("牙科", "DENTAL"),
        ("電腦維修", ""),
        ("髮廊", ""),
        ("找換店", ""),
        ("義肢", ""),
        ("桑拿", ""),
    ];
    let mut horizontal = vec![
        "冰室",
        "魚蛋粉",
        "卡拉OK",
        "當舖",
        "網吧",
        "雀館",
        "燒臘",
        "涼茶",
        "電子煙",
        "記憶交易",
    ];
    let mut rng = SeedRng::from_str(&format!("kowloon:signs:{seed}"));
    let mut index = |n: usize| (rng.next_unit() * n as f64) as usize;
    // Keep splice order and short-circuit draws. A swap_remove or an extra draw
    // changes all subsequent labels, styles and broken-tube assignments.
    std::array::from_fn(|i| {
        let fixed = |text, vertical, paint| Label {
            text,
            caption: "",
            vertical,
            paint,
            group: 0,
        };
        if i == 8 {
            return fixed(
                "九龍城寨",
                false,
                Paint::Neon {
                    ink: [255, 74, 90],
                    border: NEON[1],
                },
            );
        }
        if i == 9 {
            return fixed(
                "大牌檔",
                false,
                Paint::Box {
                    bg: [243, 234, 214],
                    ink: [198, 40, 44],
                },
            );
        }
        let board = &HANG_SIGNS[i];
        if board.role == 1 {
            return fixed(
                artist,
                true,
                Paint::Box {
                    bg: BOXES[0].0,
                    ink: artist_ink,
                },
            );
        }
        let (text, caption) = if board.vertical {
            vertical.remove(index(vertical.len()))
        } else {
            (horizontal.remove(index(horizontal.len())), "")
        };
        let (paint, group) = if index(100) < if board.vertical { 55 } else { 60 } {
            let ink = NEON[index(NEON.len())];
            let border = if index(2) == 0 {
                ink
            } else {
                NEON[index(NEON.len())]
            };
            let group = if index(100) < 45 { 1 + index(2) } else { 0 };
            (Paint::Neon { ink, border }, group)
        } else {
            let (bg, ink) = BOXES[index(BOXES.len())];
            (Paint::Box { bg, ink }, 0)
        };
        Label {
            text,
            caption,
            vertical: board.vertical,
            paint,
            group,
        }
    })
}

fn stacked(text: &str) -> Option<Vec<char>> {
    let mut chars: Vec<_> = text.chars().filter(|c| !c.is_whitespace()).collect();
    if chars.len() > 7
        && !chars.iter().any(|&c| {
            matches!(c as u32,
        0x3040..=0x30ff | 0x3400..=0x9fff | 0xac00..=0xd7af | 0xf900..=0xfaff |
        0x20000..=0x323af | 0xff66..=0xff9d | 0x1100..=0x11ff)
        })
    {
        return None;
    }
    if chars.len() > 8 {
        chars.truncate(7);
        chars.push('…');
    }
    Some(chars)
}

fn paint_label(
    canvas: &mut RgbaCanvas,
    atlas: &mut GlyphAtlas,
    style: FontStyleKind,
    label: &Label,
) {
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let unit = w.min(h);
    let rgba = |[r, g, b]: Color, a| [r, g, b, a];
    let (bg, border, inset, radius, line) = match label.paint {
        Paint::Neon { border, .. } => ([19, 15, 25], rgba(border, 255), 0.06, 0.06, 0.025),
        Paint::Box { bg, ink } => (
            bg.map(|c| (c as f32 * 0.84).round() as u8),
            rgba(ink, 140),
            0.05,
            0.04,
            0.02,
        ),
    };
    canvas.clear(rgba(bg, 255));
    let d = unit * inset;
    canvas.stroke_round_rect(
        d,
        d,
        w - 2. * d,
        h - 2. * d,
        unit * radius,
        (line * unit).max(2.),
        border,
    );
    let mut write = |surface: &mut RgbaCanvas, text: &str, x, y, size, max| match label.paint {
        Paint::Neon { ink, .. } => {
            surface.draw_neon_text_centered(atlas, style, text, x, y, size, max, ink)
        }
        Paint::Box { ink, .. } => {
            surface.draw_text_centered(atlas, style, text, x, y, size, max, rgba(ink, 255))
        }
    };
    if !label.vertical {
        write(canvas, label.text, w * 0.5, h * 0.53, h * 0.66, w * 0.84);
        return;
    }
    let cap = if label.caption.is_empty() {
        0.
    } else {
        unit * 0.22
    };
    let usable = h * 0.86 - cap;
    if let Some(chars) = stacked(label.text) {
        let step = usable / chars.len().max(1) as f32;
        let px = (w * 0.7).min(step * 0.86);
        for (i, ch) in chars.iter().enumerate() {
            write(
                canvas,
                ch.encode_utf8(&mut [0; 4]),
                w * 0.5,
                h * 0.07 + step * (i as f32 + 0.5),
                px,
                w,
            );
        }
    } else {
        // Long Latin artist names are a single clockwise-rotated line.
        let mut rotated = RgbaCanvas::new(canvas.height, canvas.width);
        rotated.clear(rgba(bg, 255));
        write(
            &mut rotated,
            label.text,
            h * 0.07 + usable * 0.5,
            w * 0.5,
            w * 0.62,
            usable * 0.94,
        );
        for (i, px) in rotated.data.chunks_exact(4).enumerate() {
            if px[..3] != bg {
                let x = canvas.width as usize - 1 - i / rotated.width as usize;
                let y = i % rotated.width as usize;
                let j = (y * canvas.width as usize + x) * 4;
                canvas.data[j..j + 4].copy_from_slice(px);
            }
        }
    }
    if cap > 0. {
        write(
            canvas,
            label.caption,
            w * 0.5,
            h * 0.93 - cap * 0.5,
            cap * 0.7,
            w * 0.84,
        );
    }
}

fn paint_bar(
    canvas: &mut RgbaCanvas,
    atlas: &mut GlyphAtlas,
    style: FontStyleKind,
    bold: FontStyleKind,
    title: &str,
    neon: Color,
) {
    canvas.clear([19, 15, 25, 255]);
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let x = h * 0.6;
    let y = h * 0.5;
    let r = h * 0.8;
    let glass = [63, 232, 255, 255];
    for (x0, y0, x1, y1) in [
        (-0.38, -0.42, 0.38, -0.42),
        (-0.38, -0.42, 0., 0.05),
        (0.38, -0.42, 0., 0.05),
        (0., 0.05, 0., 0.4),
        (-0.2, 0.4, 0.2, 0.4),
    ] {
        canvas.draw_line(
            x + r * x0,
            y + r * y0,
            x + r * x1,
            y + r * y1,
            r * 0.07,
            glass,
        );
    }
    canvas.fill_circle(x + r * 0.08, y - r * 0.28, r * 0.07, glass);
    let mark = w - h * 0.7 * 0.75;
    for (c, cy) in [("酒", 0.29), ("吧", 0.71)] {
        canvas.draw_neon_text_centered(atlas, bold, c, mark, h * cy, h * 0.36, h * 0.7, NEON[0]);
    }
    let (left, right) = (h * 1.15, mark - h * 0.7 * 0.55);
    canvas.draw_neon_text_centered(
        atlas,
        style,
        title,
        (left + right) * 0.5,
        h * 0.54,
        h * 0.6,
        right - left,
        neon,
    );
}

const WIDTH: u32 = 2048;
const PAD: u32 = 6;
fn pack() -> ([[u32; 4]; 11], u32) {
    let mut rects = std::array::from_fn(|i| {
        let (w, h, density) = match i {
            0 => (BARSIGN_W, BARSIGN_H, 300.),
            9 => (
                BILLBOARD[1] - BILLBOARD[0] - 0.06,
                BILLBOARD[4] - BILLBOARD[3] - 0.06,
                300.,
            ),
            10 => (STALL[1] - STALL[0] - 0.46, 0.34, 220.),
            _ => {
                let s = &HANG_SIGNS[i - 1];
                (
                    (s.tip - s.wall).abs() - 0.08,
                    s.y1 - s.y0 - 0.08,
                    if s.role == 1 { 300. } else { 220. },
                )
            }
        };
        [
            0,
            0,
            (w * density).round() as u32,
            (h * density).round() as u32,
        ]
    });
    let mut order: [usize; 11] = std::array::from_fn(|i| i);
    order.sort_by_key(|&i| std::cmp::Reverse(rects[i][3]));
    let (mut x, mut y, mut row) = (PAD, PAD, 0);
    for i in order {
        let [_, _, w, h] = rects[i];
        if x + w + PAD > WIDTH {
            x = PAD;
            y += row + PAD;
            row = 0;
        }
        rects[i] = [x, y, w, h];
        row = row.max(h);
        x += w + PAD;
    }
    (rects, (y + row + PAD).div_ceil(4) * 4)
}

pub(crate) fn build(
    atlas: &mut GlyphAtlas,
    style: FontStyleKind,
    pal: &MachiPalette,
    song: &LyricSong,
    seed: &str,
) -> (RgbaCanvas, SignUvRects) {
    let title = song.source.title.as_deref().filter(|s| !s.is_empty());
    let artist = song
        .source
        .artist
        .as_deref()
        .filter(|s| !s.is_empty())
        .or(title)
        .unwrap_or("歌手");
    let ink = ensure_contrast(
        saturate_brand(pal.brand_srgb[0], 0.62, 0.3, 0.46),
        BOXES[0].0.map(|c| c as f32 / 255.),
        4.5,
    );
    let labels = labels(seed, artist, srgb_to_u8(ink));
    let (rects, height) = pack();
    let mut result = RgbaCanvas::new(WIDTH, height);
    let mut panels = SignUvRects::default();
    let bold = match style {
        FontStyleKind::SerifBold | FontStyleKind::SerifRegular => FontStyleKind::SerifBold,
        _ => FontStyleKind::SansBold,
    };
    let mut steady = 0;
    for (i, [x, y, w, h]) in rects.into_iter().enumerate() {
        let mut texture = RgbaCanvas::new(w, h);
        let group = if i == 0 {
            paint_bar(
                &mut texture,
                atlas,
                style,
                bold,
                title.unwrap_or("KOWLOON"),
                srgb_to_u8(pal.neon_srgb),
            );
            0
        } else {
            let label = &labels[i - 1];
            paint_label(&mut texture, atlas, bold, label);
            label.group
        };
        let beat = if group == 0 {
            steady += 1;
            (steady - 1) % 3
        } else {
            group
        };
        panels.kowloon[i] = Panel {
            uv: px_rect_to_uv(x, y, w, h, WIDTH as f32, height as f32),
            group,
            beat,
        };
        for (dy, row) in texture.data.chunks_exact(w as usize * 4).enumerate() {
            let start = ((y + dy as u32) * WIDTH + x) as usize * 4;
            result.data[start..start + row.len()].copy_from_slice(row);
        }
    }
    (result, panels)
}

pub(crate) fn levels(
    seed: &str,
    time: f32,
    artificial: f32,
    chorus: f32,
    flicker: f32,
    paused: bool,
) -> [f32; 3] {
    let neon = artificial.powf(1.4) * (1. + 0.1 * chorus);
    let broken = |salt: &str, offset: f32| {
        if paused {
            return neon;
        }
        let dip = eval_flicker(time + offset, &format!("{seed}:{salt}"), 1.8);
        neon * if dip < 1. {
            0.12 + 0.3 * (dip - 0.5)
        } else {
            1.
        }
    };
    [
        neon * (0.93 + 0.07 * flicker),
        broken("neonA", 1.3),
        broken("neonB", 3.7),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seed_selects_shops_without_replacement_and_independent_flickers() {
        let boards = labels("蓝色车站::夜航", "夜航", [0; 3]);
        assert_eq!(
            boards.each_ref().map(|b| b.text),
            [
                "夜航",
                "當舖",
                "旅館",
                "卡拉OK",
                "網吧",
                "大押",
                "髮廊",
                "麻雀館",
                "九龍城寨",
                "大牌檔"
            ]
        );
        assert_eq!(
            boards.each_ref().map(|b| b.group),
            [0, 1, 0, 0, 2, 1, 1, 0, 0, 0]
        );
        assert_eq!(boards[2].caption, "HOTEL");
        assert_eq!(levels("x", 0., 1., 0., 1., true), [1.; 3]);
        assert!((0..2000).any(|i| {
            let [_, a, b] = levels("x", i as f32 * 0.02, 1., 0., 1., false);
            a != b
        }));
    }
    #[test]
    fn panel_orientation_and_atlas_bounds() {
        assert_eq!(stacked(" A B C ").unwrap(), ['A', 'B', 'C']);
        assert_eq!(
            stacked("一二三四五六七八九")
                .unwrap()
                .iter()
                .collect::<String>(),
            "一二三四五六七…"
        );
        assert!(stacked("Long Artist").is_none());
        let (rects, height) = pack();
        for (i, &[x, y, w, h]) in rects.iter().enumerate() {
            assert!(x + w + PAD <= WIDTH && y + h + PAD <= height);
            if (1..=8).contains(&i) {
                assert_eq!(w < h, HANG_SIGNS[i - 1].vertical);
            }
            for &[a, b, c, d] in &rects[..i] {
                assert!(x + w <= a || a + c <= x || y + h <= b || b + d <= y);
            }
        }
    }
}
