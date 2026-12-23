//! Hanabi director, all 50 shot profiles, program planning, transitions (`ascend`/`flash`/`bloom`),
//! timeline camera (`rise`/`spin`/`camera`), chorus bloom envelope, and collage recipe generator.
//! Ported 1:1 from `VisualizerHanabi.js` and `createHanabiPixiRuntime.js`.

use crate::lyrics::{LyricSong, LyricLine, ParagraphMood, WordSegment};
use super::hash::{
    SeedRng, cheb_smooth, hash_str, smooth5, smoothstep, spin_blend_integral,
};
use super::palette::{HanabiPalette, KAWAII_STICKER_RING, PATCH_DARK_BG, POP_ICON_RING, lighten_u32};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FireworkKind {
    Kiku,
    Botan,
    Yanagi,
    Kamuro,
    Senrin,
    Ring,
    Heart,
    Star,
    Palm,
    Crossette,
    Strobe,
    Hachi,
    WillowRing,
    Mine,
}

#[derive(Clone, Copy, Debug)]
pub struct BurstSpec {
    pub kind: FireworkKind,
    pub count: usize,
    pub radius: f32,
    pub duration: f32,
    pub trail: f32,
    pub twinkle: f32,
    pub colors: [usize; 4],
    pub color_len: usize,
}

impl BurstSpec {
    pub const fn new(kind: FireworkKind, colors: &[usize]) -> Self {
        let (count, radius, duration, trail, twinkle) = match kind {
            FireworkKind::Kiku => (96, 0.30, 1.9, 0.65, 0.2),
            FireworkKind::Botan => (84, 0.26, 1.4, 0.1, 0.1),
            FireworkKind::Yanagi => (64, 0.30, 3.2, 0.9, 0.3),
            FireworkKind::Kamuro => (110, 0.36, 3.6, 0.95, 0.55),
            FireworkKind::Senrin => (72, 0.22, 1.7, 0.3, 0.45),
            FireworkKind::Ring => (60, 0.26, 1.4, 0.3, 0.1),
            FireworkKind::Heart => (60, 0.20, 1.6, 0.2, 0.2),
            FireworkKind::Star => (55, 0.20, 1.6, 0.2, 0.3),
            FireworkKind::Palm => (36, 0.32, 2.3, 0.8, 0.1),
            FireworkKind::Crossette => (40, 0.26, 1.9, 0.4, 0.2),
            FireworkKind::Strobe => (72, 0.28, 2.3, 0.15, 1.0),
            FireworkKind::Hachi => (50, 0.24, 1.6, 0.6, 0.5),
            FireworkKind::WillowRing => (100, 0.34, 2.8, 0.7, 0.3),
            FireworkKind::Mine => (84, 0.50, 1.8, 0.7, 0.3),
        };
        let mut c_arr = [0usize; 4];
        let mut i = 0;
        while i < colors.len() && i < 4 {
            c_arr[i] = colors[i];
            i += 1;
        }
        Self {
            kind,
            count,
            radius,
            duration,
            trail,
            twinkle,
            colors: c_arr,
            color_len: if colors.len() < 4 { colors.len() } else { 4 },
        }
    }

    pub const fn mini(kind: FireworkKind, colors: &[usize]) -> Self {
        let mut s = Self::new(kind, colors);
        s.count = 14;
        s.radius = 0.05;
        s.duration = 0.8;
        s
    }

    pub const fn with_count(mut self, count: usize) -> Self {
        self.count = count;
        self
    }

    pub const fn with_radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    pub const fn with_duration(mut self, duration: f32) -> Self {
        self.duration = duration;
        self
    }

    pub const fn with_trail(mut self, trail: f32) -> Self {
        self.trail = trail;
        self
    }

    pub const fn with_twinkle(mut self, twinkle: f32) -> Self {
        self.twinkle = twinkle;
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoodKind {
    Quiet,
    Neutral,
    Loud,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutKind {
    Center,
    Left,
    Right,
    Stagger,
    Diagonal,
    Scatter,
    Vertical,
    VerticalSplit,
    Arc,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockStyle {
    None,
    Band,
    Pill,
    Slant,
    Double,
    Outline,
    Circle,
    Tile,
    Marker,
    Ticket,
    Stair,
    Split,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnterAnim {
    Pop,
    Drop,
    Rise,
    Spin,
    Wipe,
    Type,
    Scramble,
    Stretch,
    Elastic,
    Split,
    Spiral,
    Flip,
    Glitch,
    Stamp,
    Wave,
    Zoom,
    Burst,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SingAnim {
    None,
    Bounce,
    Flash,
    Swell,
    Shake,
    Jump,
    Glow,
    Underline,
    Color,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExitAnim {
    Ascend,
    Scatter,
    Shrink,
    Slide,
    Dissolve,
    Fall,
    Blink,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BurstAt {
    Behind,
    Above,
    Sides,
    Sky,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OrnamentKind {
    Ring,
    Spokes,
    Sparkle,
    Orbit,
    Chevrons,
    Brackets,
    Cross,
    Zigzag,
    Wave,
    Halftone,
    Confetti,
    Shards,
    DashCircle,
    Squares,
    Streaks,
    Petals,
    Stamp,
    Rays,
    Underline,
    DotsLine,
    Glints,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrnamentPlacement {
    Behind,
    Around,
    Corners,
    LineStart,
    LineEnd,
    Screen,
    Glyphs,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrnamentLayer {
    Back,
    Front,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrnamentColor {
    Accent,
    Spark,
    Block,
    Paper,
    Glow,
}

#[derive(Clone, Copy, Debug)]
pub struct OrnamentSpec {
    pub kind: OrnamentKind,
    pub placement: OrnamentPlacement,
    pub layer: OrnamentLayer,
    pub density: f32,
    pub scale: f32,
    pub color: OrnamentColor,
    pub delay: f32,
}

impl OrnamentSpec {
    pub const fn new(
        kind: OrnamentKind,
        placement: OrnamentPlacement,
        layer: OrnamentLayer,
        color: OrnamentColor,
    ) -> Self {
        Self {
            kind,
            placement,
            layer,
            density: 0.6,
            scale: 1.0,
            color,
            delay: 0.0,
        }
    }

    pub const fn density(mut self, d: f32) -> Self {
        self.density = d;
        self
    }

    pub const fn scale(mut self, s: f32) -> Self {
        self.scale = s;
        self
    }

    pub const fn delay(mut self, d: f32) -> Self {
        self.delay = d;
        self
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Region {
    pub cx: f32,
    pub cy: f32,
    pub w: f32,
    pub h: f32,
}

impl Region {
    pub const fn from_layout(layout: LayoutKind) -> Self {
        match layout {
            LayoutKind::Center => Self { cx: 0.5, cy: 0.5, w: 0.74, h: 0.34 },
            LayoutKind::Left => Self { cx: 0.42, cy: 0.56, w: 0.6, h: 0.34 },
            LayoutKind::Right => Self { cx: 0.58, cy: 0.46, w: 0.6, h: 0.34 },
            LayoutKind::Stagger => Self { cx: 0.5, cy: 0.5, w: 0.7, h: 0.46 },
            LayoutKind::Diagonal => Self { cx: 0.5, cy: 0.5, w: 0.74, h: 0.5 },
            LayoutKind::Scatter => Self { cx: 0.5, cy: 0.5, w: 0.78, h: 0.56 },
            LayoutKind::Vertical => Self { cx: 0.5, cy: 0.5, w: 0.34, h: 0.72 },
            LayoutKind::VerticalSplit => Self { cx: 0.5, cy: 0.5, w: 0.46, h: 0.72 },
            LayoutKind::Arc => Self { cx: 0.5, cy: 0.54, w: 0.74, h: 0.4 },
        }
    }
}

pub const REGION_VERTICAL_RIGHT: Region = Region { cx: 0.62, cy: 0.5, w: 0.3, h: 0.72 };
pub const REGION_GIANT: Region = Region { cx: 0.5, cy: 0.5, w: 0.8, h: 0.52 };
pub const REGION_GIANT_LEFT: Region = Region { cx: 0.44, cy: 0.52, w: 0.68, h: 0.5 };

#[derive(Clone, Copy, Debug)]
pub struct TextSpec {
    pub hero_size: f32,
    pub emphasis: f32,
    pub tilt: f32,
    pub stagger: f32,
    pub outline: bool,
    pub hard_shadow: bool,
    pub layout: LayoutKind,
    pub block: BlockStyle,
    pub enter: EnterAnim,
    pub sing: SingAnim,
    pub exit: ExitAnim,
}

#[derive(Clone, Copy, Debug)]
pub struct CameraProfile {
    pub rise: f32,
    pub push: f32,
    pub roll: f32,
    pub punch: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShotFamily {
    Uchiage,
    Kiku,
    Botan,
    Yanagi,
    Senrin,
    Hoshikuzu,
    Obi,
    Senko,
    Senkohanabi,
    Shakudama,
}

impl ShotFamily {
    pub fn is_bridge_family(self) -> bool {
        matches!(self, Self::Senrin | Self::Uchiage | Self::Kiku | Self::Shakudama)
    }

    pub fn collage_recipes(self) -> &'static [&'static str] {
        match self {
            Self::Uchiage => &["strips", "scrapbook", "stickerbomb"],
            Self::Kiku => &["echo", "strips", "window"],
            Self::Botan => &["stickerbomb", "scrapbook", "window"],
            Self::Yanagi => &["quiet", "echo"],
            Self::Senrin => &["stickerbomb", "strips", "scrapbook"],
            Self::Hoshikuzu => &["window", "quiet", "stickerbomb"],
            Self::Obi => &["strips", "scrapbook", "echo"],
            Self::Senko => &["window", "echo", "strips"],
            Self::Senkohanabi => &["quiet", "scrapbook"],
            Self::Shakudama => &["echo", "strips", "stickerbomb"],
        }
    }
}

#[derive(Clone, Debug)]
pub struct ShotProfile {
    pub kind: &'static str,
    pub family: ShotFamily,
    pub mood: MoodKind,
    pub text: TextSpec,
    pub region: Region,
    pub burst: Option<BurstSpec>,
    pub burst_at: BurstAt,
    pub sung_burst: Option<BurstSpec>,
    pub ornaments: &'static [OrnamentSpec],
    pub launch: bool,
    pub palette: super::palette::PaletteId,
    pub camera: CameraProfile,
}

macro_rules! apply_shot_field {
    ($prof:ident, $has_reg:ident, kind: $v:expr) => { $prof.kind = $v; };
    ($prof:ident, $has_reg:ident, mood: $v:expr) => { $prof.mood = $v; };
    ($prof:ident, $has_reg:ident, layout: $v:expr) => { $prof.text.layout = $v; };
    ($prof:ident, $has_reg:ident, block: $v:expr) => { $prof.text.block = $v; };
    ($prof:ident, $has_reg:ident, enter: $v:expr) => { $prof.text.enter = $v; };
    ($prof:ident, $has_reg:ident, sing: $v:expr) => { $prof.text.sing = $v; };
    ($prof:ident, $has_reg:ident, exit: $v:expr) => { $prof.text.exit = $v; };
    ($prof:ident, $has_reg:ident, palette: $v:expr) => { $prof.palette = $v; };
    ($prof:ident, $has_reg:ident, burst: $v:expr) => { $prof.burst = Some($v); };
    ($prof:ident, $has_reg:ident, ornaments: $v:expr) => { { const ORN: &[OrnamentSpec] = $v; $prof.ornaments = ORN; } };
    ($prof:ident, $has_reg:ident, burst_at: $v:expr) => { $prof.burst_at = $v; };
    ($prof:ident, $has_reg:ident, sung_burst: $v:expr) => { $prof.sung_burst = $v; };
    ($prof:ident, $has_reg:ident, launch: $v:expr) => { $prof.launch = $v; };
    ($prof:ident, $has_reg:ident, region: $v:expr) => { $prof.region = $v; $has_reg = true; };
    ($prof:ident, $has_reg:ident, hero_size: $v:expr) => { $prof.text.hero_size = $v; };
    ($prof:ident, $has_reg:ident, emphasis: $v:expr) => { $prof.text.emphasis = $v; };
    ($prof:ident, $has_reg:ident, tilt: $v:expr) => { $prof.text.tilt = $v; };
    ($prof:ident, $has_reg:ident, stagger: $v:expr) => { $prof.text.stagger = $v; };
    ($prof:ident, $has_reg:ident, outline: $v:expr) => { $prof.text.outline = $v; };
    ($prof:ident, $has_reg:ident, hard_shadow: $v:expr) => { $prof.text.hard_shadow = $v; };
    ($prof:ident, $has_reg:ident, cam_rise: $v:expr) => { $prof.camera.rise = $v; };
    ($prof:ident, $has_reg:ident, cam_push: $v:expr) => { $prof.camera.push = $v; };
    ($prof:ident, $has_reg:ident, cam_roll: $v:expr) => { $prof.camera.roll = $v; };
    ($prof:ident, $has_reg:ident, cam_punch: $v:expr) => { $prof.camera.punch = $v; };
}

macro_rules! shot_list {
    (
        $family:expr,
        hero_size: $hs:expr, emphasis: $emp:expr, tilt: $tilt:expr, stagger: $stag:expr,
        outline: $outl:expr, hard_shadow: $hsh:expr,
        burst_at: $bat:expr, sung_burst: $sb:expr, launch: $lnc:expr,
        cam_rise: $cr:expr, cam_push: $cp:expr, cam_roll: $croll:expr, cam_punch: $cpunch:expr,
        [ $( { $($f:ident : $v:expr),+ $(,)? } ),+ $(,)? ]
    ) => {
        &[ $( {
            let mut prof = ShotProfile {
                kind: "",
                family: $family,
                mood: MoodKind::Neutral,
                text: TextSpec {
                    hero_size: $hs,
                    emphasis: $emp,
                    tilt: $tilt,
                    stagger: $stag,
                    outline: $outl,
                    hard_shadow: $hsh,
                    layout: LayoutKind::Center,
                    block: BlockStyle::None,
                    enter: EnterAnim::Rise,
                    sing: SingAnim::None,
                    exit: ExitAnim::Ascend,
                },
                region: Region::from_layout(LayoutKind::Center),
                burst: None,
                burst_at: $bat,
                sung_burst: $sb,
                ornaments: &[],
                launch: $lnc,
                palette: super::palette::PaletteId::Gold,
                camera: CameraProfile {
                    rise: $cr,
                    push: $cp,
                    roll: $croll,
                    punch: $cpunch,
                },
            };
            #[allow(unused_mut, unused_assignments)]
            let mut has_reg = false;
            $( apply_shot_field!(prof, has_reg, $f: $v); )+
            if !has_reg {
                prof.region = Region::from_layout(prof.text.layout);
            }
            prof
        } ),+ ]
    };
}

use super::palette::PaletteId;

/// Exact 50 profiles (`Re`) from `VisualizerHanabi.js` L488-1789.
pub fn all_profiles() -> Vec<ShotProfile> {
    let mut all = Vec::with_capacity(50);

    // 1. uchiage (5)
    let uchiage: &[ShotProfile] = shot_list!(
        ShotFamily::Uchiage,
        hero_size: 0.10, emphasis: 0.45, tilt: 0.0, stagger: 0.045,
        outline: false, hard_shadow: true,
        burst_at: BurstAt::Above, sung_burst: None, launch: true,
        cam_rise: 0.72, cam_push: 0.04, cam_roll: 0.01, cam_punch: 0.35,
        [
            {
                kind: "uchiage-kiku", mood: MoodKind::Neutral, layout: LayoutKind::Center, block: BlockStyle::Band,
                enter: EnterAnim::Rise, sing: SingAnim::Bounce, exit: ExitAnim::Ascend, palette: PaletteId::Kawaii,
                burst: BurstSpec::new(FireworkKind::Kiku, &[0, 1, 2]),
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Streaks, OrnamentPlacement::Screen, OrnamentLayer::Back, OrnamentColor::Spark).density(0.5).delay(-0.3),
                    OrnamentSpec::new(OrnamentKind::Sparkle, OrnamentPlacement::Glyphs, OrnamentLayer::Front, OrnamentColor::Glow).density(0.5),
                    OrnamentSpec::new(OrnamentKind::Ring, OrnamentPlacement::Behind, OrnamentLayer::Back, OrnamentColor::Spark).scale(1.1).delay(0.05),
                ]
            },
            {
                kind: "uchiage-botan", mood: MoodKind::Loud, layout: LayoutKind::Stagger, block: BlockStyle::Pill,
                enter: EnterAnim::Rise, sing: SingAnim::Jump, exit: ExitAnim::Ascend, palette: PaletteId::Festival,
                burst: BurstSpec::new(FireworkKind::Botan, &[0, 1, 2, 3]).with_count(96),
                sung_burst: Some(BurstSpec::mini(FireworkKind::Botan, &[0, 1, 2])),
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Chevrons, OrnamentPlacement::LineEnd, OrnamentLayer::Back, OrnamentColor::Block).density(0.7),
                    OrnamentSpec::new(OrnamentKind::Confetti, OrnamentPlacement::Screen, OrnamentLayer::Front, OrnamentColor::Spark).density(0.55).delay(0.1),
                    OrnamentSpec::new(OrnamentKind::DotsLine, OrnamentPlacement::Glyphs, OrnamentLayer::Back, OrnamentColor::Paper).density(0.6),
                ],
                cam_rise: 0.8, cam_punch: 0.5
            },
            {
                kind: "uchiage-palm", mood: MoodKind::Neutral, layout: LayoutKind::Left, block: BlockStyle::Slant,
                enter: EnterAnim::Elastic, sing: SingAnim::Swell, exit: ExitAnim::Ascend, palette: PaletteId::Ocean,
                burst: BurstSpec::new(FireworkKind::Palm, &[0, 1]),
                burst_at: BurstAt::Sides, tilt: -0.05,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Streaks, OrnamentPlacement::LineStart, OrnamentLayer::Back, OrnamentColor::Spark).density(0.45),
                    OrnamentSpec::new(OrnamentKind::Underline, OrnamentPlacement::Glyphs, OrnamentLayer::Back, OrnamentColor::Block).scale(1.1),
                    OrnamentSpec::new(OrnamentKind::Cross, OrnamentPlacement::Around, OrnamentLayer::Front, OrnamentColor::Paper).density(0.4).scale(0.8),
                ]
            },
            {
                kind: "uchiage-crossette", mood: MoodKind::Neutral, layout: LayoutKind::Arc, block: BlockStyle::None,
                enter: EnterAnim::Wave, sing: SingAnim::Flash, exit: ExitAnim::Ascend, palette: PaletteId::Night,
                burst: BurstSpec::new(FireworkKind::Crossette, &[0, 2, 3]),
                outline: true, hard_shadow: false, hero_size: 0.095,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::DashCircle, OrnamentPlacement::Behind, OrnamentLayer::Back, OrnamentColor::Glow).scale(1.2).delay(-0.1),
                    OrnamentSpec::new(OrnamentKind::Sparkle, OrnamentPlacement::Glyphs, OrnamentLayer::Front, OrnamentColor::Spark).density(0.7),
                    OrnamentSpec::new(OrnamentKind::Streaks, OrnamentPlacement::Screen, OrnamentLayer::Back, OrnamentColor::Paper).density(0.35).delay(-0.4),
                ]
            },
            {
                kind: "uchiage-double", mood: MoodKind::Neutral, layout: LayoutKind::Center, block: BlockStyle::Double,
                enter: EnterAnim::Drop, sing: SingAnim::Bounce, exit: ExitAnim::Scatter, palette: PaletteId::Gold,
                burst: BurstSpec::new(FireworkKind::WillowRing, &[0, 1, 2]),
                burst_at: BurstAt::Behind,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Rays, OrnamentPlacement::Behind, OrnamentLayer::Back, OrnamentColor::Glow).density(0.5).scale(1.2).delay(0.05),
                    OrnamentSpec::new(OrnamentKind::Glints, OrnamentPlacement::Glyphs, OrnamentLayer::Front, OrnamentColor::Paper).density(0.6),
                    OrnamentSpec::new(OrnamentKind::Chevrons, OrnamentPlacement::LineStart, OrnamentLayer::Back, OrnamentColor::Accent).density(0.5),
                ],
                cam_rise: 0.65
            },
        ]
    );

    // 2. kiku (5)
    let kiku: &[ShotProfile] = shot_list!(
        ShotFamily::Kiku,
        hero_size: 0.13, emphasis: 0.35, tilt: 0.0, stagger: 0.035,
        outline: true, hard_shadow: false,
        burst_at: BurstAt::Behind, sung_burst: None, launch: true,
        cam_rise: 0.55, cam_push: 0.07, cam_roll: 0.0, cam_punch: 0.5,
        [
            {
                kind: "kiku-center", mood: MoodKind::Loud, layout: LayoutKind::Center, block: BlockStyle::None,
                enter: EnterAnim::Zoom, sing: SingAnim::Glow, exit: ExitAnim::Shrink, palette: PaletteId::Night,
                burst: BurstSpec::new(FireworkKind::Kiku, &[0, 1, 2, 3]).with_count(120).with_radius(0.36),
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Spokes, OrnamentPlacement::Behind, OrnamentLayer::Back, OrnamentColor::Paper).density(0.8).scale(1.3).delay(0.05),
                    OrnamentSpec::new(OrnamentKind::Ring, OrnamentPlacement::Behind, OrnamentLayer::Back, OrnamentColor::Spark).density(0.7).scale(1.4).delay(0.1),
                    OrnamentSpec::new(OrnamentKind::Glints, OrnamentPlacement::Glyphs, OrnamentLayer::Front, OrnamentColor::Glow).density(0.5),
                ]
            },
            {
                kind: "kiku-ring", mood: MoodKind::Loud, layout: LayoutKind::Center, block: BlockStyle::Outline,
                enter: EnterAnim::Burst, sing: SingAnim::Flash, exit: ExitAnim::Dissolve, palette: PaletteId::Neon,
                burst: BurstSpec::new(FireworkKind::Ring, &[0, 1, 2]).with_count(72),
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Ring, OrnamentPlacement::Around, OrnamentLayer::Back, OrnamentColor::Accent).density(0.9).scale(1.2),
                    OrnamentSpec::new(OrnamentKind::DashCircle, OrnamentPlacement::Behind, OrnamentLayer::Back, OrnamentColor::Glow).scale(1.5).delay(-0.15),
                    OrnamentSpec::new(OrnamentKind::Sparkle, OrnamentPlacement::Glyphs, OrnamentLayer::Front, OrnamentColor::Spark).density(0.6),
                ],
                cam_punch: 0.65
            },
            {
                kind: "kiku-spokes", mood: MoodKind::Neutral, layout: LayoutKind::Center, block: BlockStyle::Circle,
                enter: EnterAnim::Pop, sing: SingAnim::Bounce, exit: ExitAnim::Scatter, palette: PaletteId::Festival,
                burst: BurstSpec::new(FireworkKind::Kiku, &[1, 2, 0]),
                hero_size: 0.11, outline: false, hard_shadow: true,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Spokes, OrnamentPlacement::Around, OrnamentLayer::Back, OrnamentColor::Block).density(0.9).scale(1.1),
                    OrnamentSpec::new(OrnamentKind::Shards, OrnamentPlacement::Around, OrnamentLayer::Front, OrnamentColor::Spark).density(0.45).delay(0.1),
                    OrnamentSpec::new(OrnamentKind::Ring, OrnamentPlacement::Behind, OrnamentLayer::Back, OrnamentColor::Paper).density(0.5).delay(0.15),
                ]
            },
            {
                kind: "kiku-halo", mood: MoodKind::Neutral, layout: LayoutKind::Arc, block: BlockStyle::Tile,
                enter: EnterAnim::Spiral, sing: SingAnim::Swell, exit: ExitAnim::Ascend, palette: PaletteId::Gold,
                burst: BurstSpec::new(FireworkKind::Kamuro, &[0, 1]).with_radius(0.32),
                burst_at: BurstAt::Above, hero_size: 0.10, outline: false,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::DashCircle, OrnamentPlacement::Behind, OrnamentLayer::Back, OrnamentColor::Accent).scale(1.3),
                    OrnamentSpec::new(OrnamentKind::Orbit, OrnamentPlacement::Around, OrnamentLayer::Front, OrnamentColor::Glow).density(0.6),
                    OrnamentSpec::new(OrnamentKind::Glints, OrnamentPlacement::Glyphs, OrnamentLayer::Front, OrnamentColor::Paper).density(0.4),
                ],
                cam_push: 0.05, cam_roll: 0.012
            },
            {
                kind: "kiku-marker", mood: MoodKind::Neutral, layout: LayoutKind::Right, block: BlockStyle::Marker,
                enter: EnterAnim::Wipe, sing: SingAnim::Underline, exit: ExitAnim::Slide, palette: PaletteId::Ocean,
                burst: BurstSpec::new(FireworkKind::Kiku, &[0, 2]),
                burst_at: BurstAt::Sky, hero_size: 0.10, outline: false, stagger: 0.05,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Ring, OrnamentPlacement::LineStart, OrnamentLayer::Back, OrnamentColor::Spark).density(0.5),
                    OrnamentSpec::new(OrnamentKind::Spokes, OrnamentPlacement::Corners, OrnamentLayer::Back, OrnamentColor::Paper).density(0.5).scale(0.8),
                    OrnamentSpec::new(OrnamentKind::DotsLine, OrnamentPlacement::Glyphs, OrnamentLayer::Front, OrnamentColor::Accent).density(0.6),
                ],
                cam_push: 0.03, cam_punch: 0.25
            },
        ]
    );

    // 3. botan (5)
    let botan: &[ShotProfile] = shot_list!(
        ShotFamily::Botan,
        hero_size: 0.11, emphasis: 0.6, tilt: 0.0, stagger: 0.05,
        outline: false, hard_shadow: true,
        burst_at: BurstAt::Behind, sung_burst: None, launch: false,
        cam_rise: 0.5, cam_push: 0.05, cam_roll: 0.0, cam_punch: 0.6,
        [
            {
                kind: "botan-band", mood: MoodKind::Loud, layout: LayoutKind::Center, block: BlockStyle::Band,
                enter: EnterAnim::Stamp, sing: SingAnim::Jump, exit: ExitAnim::Shrink, palette: PaletteId::Festival,
                burst: BurstSpec::new(FireworkKind::Botan, &[0, 1, 2, 3]).with_count(110),
                hero_size: 0.12,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Halftone, OrnamentPlacement::Behind, OrnamentLayer::Back, OrnamentColor::Block).density(0.7).scale(1.3),
                    OrnamentSpec::new(OrnamentKind::Confetti, OrnamentPlacement::Screen, OrnamentLayer::Front, OrnamentColor::Spark).density(0.6).delay(0.05),
                    OrnamentSpec::new(OrnamentKind::Squares, OrnamentPlacement::Around, OrnamentLayer::Back, OrnamentColor::Accent).density(0.5),
                ],
                cam_punch: 0.8
            },
            {
                kind: "botan-tile", mood: MoodKind::Neutral, layout: LayoutKind::Stagger, block: BlockStyle::Tile,
                enter: EnterAnim::Pop, sing: SingAnim::Color, exit: ExitAnim::Scatter, palette: PaletteId::Pastel,
                burst: BurstSpec::new(FireworkKind::Botan, &[1, 2, 3]),
                sung_burst: Some(BurstSpec::mini(FireworkKind::Botan, &[0, 1, 2, 3]).with_count(10)),
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Squares, OrnamentPlacement::Corners, OrnamentLayer::Back, OrnamentColor::Block).density(0.6),
                    OrnamentSpec::new(OrnamentKind::Confetti, OrnamentPlacement::Screen, OrnamentLayer::Front, OrnamentColor::Spark).density(0.4),
                    OrnamentSpec::new(OrnamentKind::Cross, OrnamentPlacement::Around, OrnamentLayer::Front, OrnamentColor::Accent).density(0.5).scale(0.8),
                ],
                cam_punch: 0.4
            },
            {
                kind: "botan-double", mood: MoodKind::Loud, layout: LayoutKind::Left, block: BlockStyle::Double,
                enter: EnterAnim::Stamp, sing: SingAnim::Bounce, exit: ExitAnim::Blink, palette: PaletteId::Sakura,
                burst: BurstSpec::new(FireworkKind::Heart, &[0, 2]),
                burst_at: BurstAt::Sides, tilt: -0.04,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Halftone, OrnamentPlacement::Behind, OrnamentLayer::Back, OrnamentColor::Accent).density(0.6),
                    OrnamentSpec::new(OrnamentKind::Stamp, OrnamentPlacement::LineEnd, OrnamentLayer::Front, OrnamentColor::Accent).scale(1.1).delay(0.3),
                    OrnamentSpec::new(OrnamentKind::Sparkle, OrnamentPlacement::Glyphs, OrnamentLayer::Front, OrnamentColor::Paper).density(0.5),
                ]
            },
            {
                kind: "botan-split", mood: MoodKind::Loud, layout: LayoutKind::Diagonal, block: BlockStyle::Split,
                enter: EnterAnim::Flip, sing: SingAnim::Jump, exit: ExitAnim::Slide, palette: PaletteId::Neon,
                burst: BurstSpec::new(FireworkKind::Botan, &[0, 1]),
                burst_at: BurstAt::Above, tilt: -0.12,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Shards, OrnamentPlacement::Around, OrnamentLayer::Front, OrnamentColor::Spark).density(0.55),
                    OrnamentSpec::new(OrnamentKind::Chevrons, OrnamentPlacement::LineEnd, OrnamentLayer::Back, OrnamentColor::Block).density(0.7),
                    OrnamentSpec::new(OrnamentKind::Zigzag, OrnamentPlacement::Around, OrnamentLayer::Back, OrnamentColor::Accent).density(0.6),
                ],
                cam_roll: 0.02
            },
            {
                kind: "botan-circle", mood: MoodKind::Neutral, layout: LayoutKind::Scatter, block: BlockStyle::Circle,
                enter: EnterAnim::Pop, sing: SingAnim::Bounce, exit: ExitAnim::Shrink, palette: PaletteId::Pastel,
                burst: BurstSpec::new(FireworkKind::Star, &[0, 1, 3]),
                burst_at: BurstAt::Sky, hero_size: 0.09, emphasis: 0.8,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Cross, OrnamentPlacement::Screen, OrnamentLayer::Back, OrnamentColor::Paper).density(0.5),
                    OrnamentSpec::new(OrnamentKind::Confetti, OrnamentPlacement::Around, OrnamentLayer::Front, OrnamentColor::Block).density(0.5),
                    OrnamentSpec::new(OrnamentKind::Orbit, OrnamentPlacement::Around, OrnamentLayer::Back, OrnamentColor::Accent).density(0.5),
                ],
                cam_punch: 0.35
            },
        ]
    );

    // 4. yanagi (5)
    let yanagi: &[ShotProfile] = shot_list!(
        ShotFamily::Yanagi,
        hero_size: 0.085, emphasis: 0.2, tilt: 0.0, stagger: 0.09,
        outline: false, hard_shadow: false,
        burst_at: BurstAt::Above, sung_burst: None, launch: true,
        cam_rise: 0.35, cam_push: 0.025, cam_roll: 0.006, cam_punch: 0.0,
        [
            {
                kind: "yanagi-shidare", mood: MoodKind::Quiet, layout: LayoutKind::Vertical, block: BlockStyle::None,
                enter: EnterAnim::Drop, sing: SingAnim::Glow, exit: ExitAnim::Fall, palette: PaletteId::Night,
                burst: BurstSpec::new(FireworkKind::Yanagi, &[0, 1]),
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Petals, OrnamentPlacement::Screen, OrnamentLayer::Front, OrnamentColor::Glow).density(0.3).delay(0.4),
                    OrnamentSpec::new(OrnamentKind::DotsLine, OrnamentPlacement::Glyphs, OrnamentLayer::Back, OrnamentColor::Spark).density(0.5).scale(0.8),
                    OrnamentSpec::new(OrnamentKind::Glints, OrnamentPlacement::Glyphs, OrnamentLayer::Front, OrnamentColor::Paper).density(0.35),
                ]
            },
            {
                kind: "yanagi-kamuro", mood: MoodKind::Quiet, layout: LayoutKind::VerticalSplit, block: BlockStyle::Outline,
                enter: EnterAnim::Wipe, sing: SingAnim::Glow, exit: ExitAnim::Fall, palette: PaletteId::Gold,
                burst: BurstSpec::new(FireworkKind::Kamuro, &[0, 1, 2]).with_duration(4.0),
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Brackets, OrnamentPlacement::Around, OrnamentLayer::Back, OrnamentColor::Accent).scale(1.05).delay(0.1),
                    OrnamentSpec::new(OrnamentKind::Glints, OrnamentPlacement::Glyphs, OrnamentLayer::Front, OrnamentColor::Glow).density(0.4),
                    OrnamentSpec::new(OrnamentKind::Wave, OrnamentPlacement::Behind, OrnamentLayer::Back, OrnamentColor::Spark).density(0.35),
                ]
            },
            {
                kind: "yanagi-ame", mood: MoodKind::Quiet, layout: LayoutKind::Vertical, block: BlockStyle::Marker,
                enter: EnterAnim::Wave, sing: SingAnim::Underline, exit: ExitAnim::Fall, palette: PaletteId::Ocean,
                burst: BurstSpec::new(FireworkKind::WillowRing, &[0, 2]).with_count(80),
                region: REGION_VERTICAL_RIGHT,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Wave, OrnamentPlacement::Screen, OrnamentLayer::Back, OrnamentColor::Accent).density(0.4),
                    OrnamentSpec::new(OrnamentKind::Streaks, OrnamentPlacement::Screen, OrnamentLayer::Back, OrnamentColor::Paper).density(0.3).scale(0.8),
                    OrnamentSpec::new(OrnamentKind::DotsLine, OrnamentPlacement::LineEnd, OrnamentLayer::Front, OrnamentColor::Spark).density(0.5),
                ]
            },
            {
                kind: "yanagi-kaze", mood: MoodKind::Quiet, layout: LayoutKind::Right, block: BlockStyle::None,
                enter: EnterAnim::Drop, sing: SingAnim::Swell, exit: ExitAnim::Fall, palette: PaletteId::Sakura,
                burst: BurstSpec::new(FireworkKind::Yanagi, &[0, 1, 3]),
                burst_at: BurstAt::Sky, hero_size: 0.08, stagger: 0.07,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Petals, OrnamentPlacement::Screen, OrnamentLayer::Front, OrnamentColor::Block).density(0.5),
                    OrnamentSpec::new(OrnamentKind::Sparkle, OrnamentPlacement::Glyphs, OrnamentLayer::Front, OrnamentColor::Glow).density(0.35),
                    OrnamentSpec::new(OrnamentKind::Wave, OrnamentPlacement::LineStart, OrnamentLayer::Back, OrnamentColor::Accent).density(0.4),
                ]
            },
            {
                kind: "yanagi-palm", mood: MoodKind::Quiet, layout: LayoutKind::VerticalSplit, block: BlockStyle::Pill,
                enter: EnterAnim::Rise, sing: SingAnim::Color, exit: ExitAnim::Dissolve, palette: PaletteId::Kawaii,
                burst: BurstSpec::new(FireworkKind::Palm, &[0, 2]).with_duration(2.8),
                burst_at: BurstAt::Sides,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Brackets, OrnamentPlacement::Around, OrnamentLayer::Back, OrnamentColor::Paper).delay(0.1),
                    OrnamentSpec::new(OrnamentKind::Petals, OrnamentPlacement::Screen, OrnamentLayer::Front, OrnamentColor::Spark).density(0.25),
                    OrnamentSpec::new(OrnamentKind::DashCircle, OrnamentPlacement::Behind, OrnamentLayer::Back, OrnamentColor::Glow).scale(1.3),
                ]
            },
        ]
    );

    // 5. senrin (5)
    let senrin: &[ShotProfile] = shot_list!(
        ShotFamily::Senrin,
        hero_size: 0.09, emphasis: 0.7, tilt: 0.0, stagger: 0.03,
        outline: false, hard_shadow: true,
        burst_at: BurstAt::Behind,
        sung_burst: Some(BurstSpec::mini(FireworkKind::Senrin, &[0, 1, 2, 3]).with_count(16).with_radius(0.06)),
        launch: false,
        cam_rise: 0.45, cam_push: 0.04, cam_roll: 0.012, cam_punch: 0.4,
        [
            {
                kind: "senrin-scatter", mood: MoodKind::Loud, layout: LayoutKind::Scatter, block: BlockStyle::Pill,
                enter: EnterAnim::Pop, sing: SingAnim::Jump, exit: ExitAnim::Scatter, palette: PaletteId::Festival,
                burst: BurstSpec::new(FireworkKind::Senrin, &[0, 1, 2, 3]),
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Confetti, OrnamentPlacement::Screen, OrnamentLayer::Front, OrnamentColor::Spark).density(0.6),
                    OrnamentSpec::new(OrnamentKind::Cross, OrnamentPlacement::Around, OrnamentLayer::Back, OrnamentColor::Accent).density(0.6),
                    OrnamentSpec::new(OrnamentKind::Sparkle, OrnamentPlacement::Glyphs, OrnamentLayer::Front, OrnamentColor::Paper).density(0.5),
                ]
            },
            {
                kind: "senrin-stagger", mood: MoodKind::Neutral, layout: LayoutKind::Stagger, block: BlockStyle::Tile,
                enter: EnterAnim::Burst, sing: SingAnim::Bounce, exit: ExitAnim::Shrink, palette: PaletteId::Neon,
                burst: BurstSpec::new(FireworkKind::Senrin, &[1, 2, 3]),
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Squares, OrnamentPlacement::Around, OrnamentLayer::Back, OrnamentColor::Block).density(0.5),
                    OrnamentSpec::new(OrnamentKind::Shards, OrnamentPlacement::Around, OrnamentLayer::Front, OrnamentColor::Spark).density(0.45),
                    OrnamentSpec::new(OrnamentKind::Sparkle, OrnamentPlacement::Glyphs, OrnamentLayer::Front, OrnamentColor::Glow).density(0.4),
                ]
            },
            {
                kind: "senrin-strobe", mood: MoodKind::Neutral, layout: LayoutKind::Scatter, block: BlockStyle::Circle,
                enter: EnterAnim::Spin, sing: SingAnim::Flash, exit: ExitAnim::Blink, palette: PaletteId::Pastel,
                burst: BurstSpec::new(FireworkKind::Strobe, &[0, 1, 2, 3]),
                burst_at: BurstAt::Sky,
                sung_burst: Some(BurstSpec::mini(FireworkKind::Strobe, &[0, 1, 2, 3]).with_twinkle(1.0)),
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Cross, OrnamentPlacement::Screen, OrnamentLayer::Back, OrnamentColor::Paper).density(0.5),
                    OrnamentSpec::new(OrnamentKind::Orbit, OrnamentPlacement::Around, OrnamentLayer::Front, OrnamentColor::Spark).density(0.5),
                    OrnamentSpec::new(OrnamentKind::DotsLine, OrnamentPlacement::Glyphs, OrnamentLayer::Back, OrnamentColor::Accent).density(0.5),
                ]
            },
            {
                kind: "senrin-hachi", mood: MoodKind::Loud, layout: LayoutKind::Diagonal, block: BlockStyle::Stair,
                enter: EnterAnim::Spin, sing: SingAnim::Shake, exit: ExitAnim::Scatter, palette: PaletteId::Festival,
                burst: BurstSpec::new(FireworkKind::Hachi, &[0, 1, 2]),
                sung_burst: Some(BurstSpec::mini(FireworkKind::Hachi, &[0, 1, 2]).with_count(12)),
                tilt: -0.1,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Zigzag, OrnamentPlacement::Around, OrnamentLayer::Back, OrnamentColor::Block).density(0.7),
                    OrnamentSpec::new(OrnamentKind::Confetti, OrnamentPlacement::Screen, OrnamentLayer::Front, OrnamentColor::Spark).density(0.5),
                    OrnamentSpec::new(OrnamentKind::Chevrons, OrnamentPlacement::LineEnd, OrnamentLayer::Front, OrnamentColor::Paper).density(0.5),
                ],
                cam_roll: 0.02, cam_punch: 0.55
            },
            {
                kind: "senrin-heart", mood: MoodKind::Neutral, layout: LayoutKind::Arc, block: BlockStyle::Pill,
                enter: EnterAnim::Pop, sing: SingAnim::Bounce, exit: ExitAnim::Shrink, palette: PaletteId::Sakura,
                burst: BurstSpec::new(FireworkKind::Heart, &[0, 1]),
                burst_at: BurstAt::Above,
                sung_burst: Some(BurstSpec::mini(FireworkKind::Heart, &[0, 2]).with_count(12)),
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Petals, OrnamentPlacement::Screen, OrnamentLayer::Front, OrnamentColor::Block).density(0.45),
                    OrnamentSpec::new(OrnamentKind::Confetti, OrnamentPlacement::Around, OrnamentLayer::Front, OrnamentColor::Spark).density(0.35),
                    OrnamentSpec::new(OrnamentKind::Sparkle, OrnamentPlacement::Glyphs, OrnamentLayer::Front, OrnamentColor::Paper).density(0.4),
                ]
            },
        ]
    );

    // 6. hoshikuzu (5)
    let hoshikuzu: &[ShotProfile] = shot_list!(
        ShotFamily::Hoshikuzu,
        hero_size: 0.085, emphasis: 0.3, tilt: 0.0, stagger: 0.07,
        outline: false, hard_shadow: false,
        burst_at: BurstAt::Sky,
        sung_burst: Some(BurstSpec::mini(FireworkKind::Star, &[0, 1, 2]).with_count(10).with_radius(0.04).with_duration(1.0)),
        launch: false,
        cam_rise: 0.4, cam_push: 0.03, cam_roll: 0.008, cam_punch: 0.0,
        [
            {
                kind: "hoshikuzu-star", mood: MoodKind::Quiet, layout: LayoutKind::Center, block: BlockStyle::None,
                enter: EnterAnim::Spiral, sing: SingAnim::Glow, exit: ExitAnim::Dissolve, palette: PaletteId::Night,
                burst: BurstSpec::new(FireworkKind::Star, &[0, 2]),
                burst_at: BurstAt::Above,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Sparkle, OrnamentPlacement::Glyphs, OrnamentLayer::Front, OrnamentColor::Glow).density(0.7),
                    OrnamentSpec::new(OrnamentKind::Glints, OrnamentPlacement::Glyphs, OrnamentLayer::Front, OrnamentColor::Paper).density(0.5),
                    OrnamentSpec::new(OrnamentKind::Orbit, OrnamentPlacement::Around, OrnamentLayer::Back, OrnamentColor::Spark).density(0.4).scale(1.2),
                ]
            },
            {
                kind: "hoshikuzu-orbit", mood: MoodKind::Quiet, layout: LayoutKind::Arc, block: BlockStyle::Outline,
                enter: EnterAnim::Zoom, sing: SingAnim::Glow, exit: ExitAnim::Dissolve, palette: PaletteId::Ocean,
                burst: BurstSpec::new(FireworkKind::Strobe, &[0, 1, 2]).with_count(56),
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Orbit, OrnamentPlacement::Around, OrnamentLayer::Front, OrnamentColor::Glow).density(0.7),
                    OrnamentSpec::new(OrnamentKind::DashCircle, OrnamentPlacement::Behind, OrnamentLayer::Back, OrnamentColor::Accent).scale(1.4),
                    OrnamentSpec::new(OrnamentKind::Sparkle, OrnamentPlacement::Around, OrnamentLayer::Front, OrnamentColor::Paper).density(0.4),
                ]
            },
            {
                kind: "hoshikuzu-dust", mood: MoodKind::Quiet, layout: LayoutKind::Vertical, block: BlockStyle::Circle,
                enter: EnterAnim::Wave, sing: SingAnim::Glow, exit: ExitAnim::Dissolve, palette: PaletteId::Pastel,
                burst: BurstSpec::new(FireworkKind::Ring, &[0, 1]).with_count(48).with_radius(0.20),
                burst_at: BurstAt::Behind,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::DotsLine, OrnamentPlacement::Glyphs, OrnamentLayer::Back, OrnamentColor::Spark).density(0.6),
                    OrnamentSpec::new(OrnamentKind::Sparkle, OrnamentPlacement::Screen, OrnamentLayer::Front, OrnamentColor::Glow).density(0.45),
                    OrnamentSpec::new(OrnamentKind::Petals, OrnamentPlacement::Screen, OrnamentLayer::Front, OrnamentColor::Paper).density(0.2).scale(0.7),
                ]
            },
            {
                kind: "hoshikuzu-line", mood: MoodKind::Quiet, layout: LayoutKind::Left, block: BlockStyle::Pill,
                enter: EnterAnim::Zoom, sing: SingAnim::None, exit: ExitAnim::Dissolve, palette: PaletteId::Neon,
                burst: BurstSpec::new(FireworkKind::Crossette, &[0, 1]),
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::DotsLine, OrnamentPlacement::LineEnd, OrnamentLayer::Back, OrnamentColor::Accent).density(0.7),
                    OrnamentSpec::new(OrnamentKind::Glints, OrnamentPlacement::Glyphs, OrnamentLayer::Front, OrnamentColor::Glow).density(0.5),
                    OrnamentSpec::new(OrnamentKind::Cross, OrnamentPlacement::Corners, OrnamentLayer::Back, OrnamentColor::Paper).density(0.4),
                ]
            },
            {
                kind: "hoshikuzu-veil", mood: MoodKind::Quiet, layout: LayoutKind::Stagger, block: BlockStyle::None,
                enter: EnterAnim::Spiral, sing: SingAnim::Color, exit: ExitAnim::Ascend, palette: PaletteId::Sakura,
                burst: BurstSpec::new(FireworkKind::Kamuro, &[0, 1, 3]).with_count(90),
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Sparkle, OrnamentPlacement::Glyphs, OrnamentLayer::Front, OrnamentColor::Glow).density(0.6),
                    OrnamentSpec::new(OrnamentKind::Wave, OrnamentPlacement::Behind, OrnamentLayer::Back, OrnamentColor::Accent).density(0.4),
                    OrnamentSpec::new(OrnamentKind::Orbit, OrnamentPlacement::Around, OrnamentLayer::Back, OrnamentColor::Spark).density(0.35),
                ]
            },
        ]
    );

    // 7. obi (5)
    let obi: &[ShotProfile] = shot_list!(
        ShotFamily::Obi,
        hero_size: 0.09, emphasis: 0.4, tilt: 0.0, stagger: 0.04,
        outline: false, hard_shadow: false,
        burst_at: BurstAt::Sides, sung_burst: None, launch: false,
        cam_rise: 0.5, cam_push: 0.02, cam_roll: 0.0, cam_punch: 0.2,
        [
            {
                kind: "obi-band", mood: MoodKind::Neutral, layout: LayoutKind::Left, block: BlockStyle::Band,
                enter: EnterAnim::Wipe, sing: SingAnim::Underline, exit: ExitAnim::Slide, palette: PaletteId::Festival,
                burst: BurstSpec::new(FireworkKind::Ring, &[0, 1]),
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Zigzag, OrnamentPlacement::LineEnd, OrnamentLayer::Back, OrnamentColor::Block).density(0.6),
                    OrnamentSpec::new(OrnamentKind::Chevrons, OrnamentPlacement::LineStart, OrnamentLayer::Back, OrnamentColor::Accent).density(0.5),
                    OrnamentSpec::new(OrnamentKind::Underline, OrnamentPlacement::Glyphs, OrnamentLayer::Front, OrnamentColor::Paper),
                ]
            },
            {
                kind: "obi-ticket", mood: MoodKind::Neutral, layout: LayoutKind::Center, block: BlockStyle::Ticket,
                enter: EnterAnim::Flip, sing: SingAnim::Color, exit: ExitAnim::Slide, palette: PaletteId::Pastel,
                burst: BurstSpec::new(FireworkKind::Botan, &[0, 2]).with_count(64),
                burst_at: BurstAt::Above,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Brackets, OrnamentPlacement::Around, OrnamentLayer::Back, OrnamentColor::Accent),
                    OrnamentSpec::new(OrnamentKind::DotsLine, OrnamentPlacement::LineEnd, OrnamentLayer::Back, OrnamentColor::Paper).density(0.5),
                    OrnamentSpec::new(OrnamentKind::Stamp, OrnamentPlacement::LineStart, OrnamentLayer::Front, OrnamentColor::Accent).scale(0.9).delay(0.35),
                ]
            },
            {
                kind: "obi-slant", mood: MoodKind::Loud, layout: LayoutKind::Diagonal, block: BlockStyle::Slant,
                enter: EnterAnim::Wipe, sing: SingAnim::Underline, exit: ExitAnim::Slide, palette: PaletteId::Neon,
                burst: BurstSpec::new(FireworkKind::Palm, &[0, 1, 2]),
                tilt: -0.14, hard_shadow: true,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Chevrons, OrnamentPlacement::LineEnd, OrnamentLayer::Front, OrnamentColor::Spark).density(0.7),
                    OrnamentSpec::new(OrnamentKind::Streaks, OrnamentPlacement::Screen, OrnamentLayer::Back, OrnamentColor::Paper).density(0.5),
                    OrnamentSpec::new(OrnamentKind::Zigzag, OrnamentPlacement::Around, OrnamentLayer::Back, OrnamentColor::Block).density(0.5),
                ],
                cam_punch: 0.45
            },
            {
                kind: "obi-marker", mood: MoodKind::Neutral, layout: LayoutKind::Stagger, block: BlockStyle::Marker,
                enter: EnterAnim::Type, sing: SingAnim::Underline, exit: ExitAnim::Blink, palette: PaletteId::Ocean,
                burst: BurstSpec::new(FireworkKind::Star, &[0, 1]),
                burst_at: BurstAt::Sky,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Underline, OrnamentPlacement::Glyphs, OrnamentLayer::Back, OrnamentColor::Accent).scale(1.2),
                    OrnamentSpec::new(OrnamentKind::Squares, OrnamentPlacement::Corners, OrnamentLayer::Back, OrnamentColor::Block).density(0.5),
                    OrnamentSpec::new(OrnamentKind::Brackets, OrnamentPlacement::Around, OrnamentLayer::Front, OrnamentColor::Paper).scale(1.1),
                ]
            },
            {
                kind: "obi-stair", mood: MoodKind::Neutral, layout: LayoutKind::Right, block: BlockStyle::Stair,
                enter: EnterAnim::Stretch, sing: SingAnim::Jump, exit: ExitAnim::Slide, palette: PaletteId::Gold,
                burst: BurstSpec::new(FireworkKind::Crossette, &[0, 1, 3]),
                hard_shadow: true,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Squares, OrnamentPlacement::Around, OrnamentLayer::Back, OrnamentColor::Accent).density(0.55),
                    OrnamentSpec::new(OrnamentKind::Halftone, OrnamentPlacement::Behind, OrnamentLayer::Back, OrnamentColor::Block).density(0.5),
                    OrnamentSpec::new(OrnamentKind::Chevrons, OrnamentPlacement::LineStart, OrnamentLayer::Front, OrnamentColor::Paper).density(0.5),
                ]
            },
        ]
    );

    // 8. senko (5)
    let senko: &[ShotProfile] = shot_list!(
        ShotFamily::Senko,
        hero_size: 0.1, emphasis: 0.5, tilt: 0.0, stagger: 0.025,
        outline: false, hard_shadow: true,
        burst_at: BurstAt::Behind, sung_burst: None, launch: false,
        cam_rise: 0.6, cam_push: 0.06, cam_roll: 0.015, cam_punch: 0.7,
        [
            {
                kind: "senko-glitch", mood: MoodKind::Loud, layout: LayoutKind::Center, block: BlockStyle::Split,
                enter: EnterAnim::Glitch, sing: SingAnim::Shake, exit: ExitAnim::Blink, palette: PaletteId::Neon,
                burst: BurstSpec::new(FireworkKind::Strobe, &[0, 1, 2, 3]),
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Streaks, OrnamentPlacement::Screen, OrnamentLayer::Back, OrnamentColor::Spark).density(0.7),
                    OrnamentSpec::new(OrnamentKind::Shards, OrnamentPlacement::Around, OrnamentLayer::Front, OrnamentColor::Block).density(0.5),
                    OrnamentSpec::new(OrnamentKind::Squares, OrnamentPlacement::Around, OrnamentLayer::Back, OrnamentColor::Paper).density(0.5),
                ]
            },
            {
                kind: "senko-scramble", mood: MoodKind::Neutral, layout: LayoutKind::Left, block: BlockStyle::Outline,
                enter: EnterAnim::Scramble, sing: SingAnim::Flash, exit: ExitAnim::Blink, palette: PaletteId::Mono,
                burst: BurstSpec::new(FireworkKind::Hachi, &[0, 1]),
                burst_at: BurstAt::Sides, outline: true, hard_shadow: false,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Brackets, OrnamentPlacement::Around, OrnamentLayer::Back, OrnamentColor::Paper),
                    OrnamentSpec::new(OrnamentKind::Cross, OrnamentPlacement::Corners, OrnamentLayer::Front, OrnamentColor::Accent).density(0.5),
                    OrnamentSpec::new(OrnamentKind::Streaks, OrnamentPlacement::LineEnd, OrnamentLayer::Back, OrnamentColor::Glow).density(0.5),
                ],
                cam_punch: 0.4
            },
            {
                kind: "senko-strobe", mood: MoodKind::Loud, layout: LayoutKind::Scatter, block: BlockStyle::Tile,
                enter: EnterAnim::Glitch, sing: SingAnim::Flash, exit: ExitAnim::Scatter, palette: PaletteId::Kawaii,
                burst: BurstSpec::new(FireworkKind::Mine, &[0, 1, 2]),
                burst_at: BurstAt::Sky,
                sung_burst: Some(BurstSpec::mini(FireworkKind::Strobe, &[0, 1]).with_count(10).with_twinkle(1.0)),
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Streaks, OrnamentPlacement::Screen, OrnamentLayer::Back, OrnamentColor::Paper).density(0.8),
                    OrnamentSpec::new(OrnamentKind::Zigzag, OrnamentPlacement::Around, OrnamentLayer::Front, OrnamentColor::Accent).density(0.5),
                    OrnamentSpec::new(OrnamentKind::Glints, OrnamentPlacement::Glyphs, OrnamentLayer::Front, OrnamentColor::Glow).density(0.5),
                ]
            },
            {
                kind: "senko-stretch", mood: MoodKind::Loud, layout: LayoutKind::Center, block: BlockStyle::Slant,
                enter: EnterAnim::Stretch, sing: SingAnim::Shake, exit: ExitAnim::Shrink, palette: PaletteId::Neon,
                burst: BurstSpec::new(FireworkKind::Crossette, &[0, 2, 3]),
                tilt: -0.06,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Spokes, OrnamentPlacement::Around, OrnamentLayer::Back, OrnamentColor::Paper).density(0.8),
                    OrnamentSpec::new(OrnamentKind::Streaks, OrnamentPlacement::Screen, OrnamentLayer::Front, OrnamentColor::Spark).density(0.5),
                    OrnamentSpec::new(OrnamentKind::Shards, OrnamentPlacement::Around, OrnamentLayer::Back, OrnamentColor::Block).density(0.4),
                ]
            },
            {
                kind: "senko-type", mood: MoodKind::Neutral, layout: LayoutKind::Right, block: BlockStyle::Ticket,
                enter: EnterAnim::Scramble, sing: SingAnim::None, exit: ExitAnim::Blink, palette: PaletteId::Mono,
                burst: BurstSpec::new(FireworkKind::Ring, &[0, 1]).with_count(48),
                burst_at: BurstAt::Above,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::DotsLine, OrnamentPlacement::LineStart, OrnamentLayer::Back, OrnamentColor::Paper).density(0.6),
                    OrnamentSpec::new(OrnamentKind::Brackets, OrnamentPlacement::Around, OrnamentLayer::Front, OrnamentColor::Accent).scale(1.08),
                    OrnamentSpec::new(OrnamentKind::Cross, OrnamentPlacement::Screen, OrnamentLayer::Back, OrnamentColor::Glow).density(0.35),
                ],
                cam_punch: 0.3, cam_roll: 0.0
            },
        ]
    );

    // 9. senkohanabi (5)
    let senkohanabi: &[ShotProfile] = shot_list!(
        ShotFamily::Senkohanabi,
        hero_size: 0.08, emphasis: 0.2, tilt: 0.0, stagger: 0.08,
        outline: false, hard_shadow: false,
        burst_at: BurstAt::Behind,
        sung_burst: Some(BurstSpec::mini(FireworkKind::Hachi, &[0, 1]).with_count(12).with_radius(0.035).with_duration(0.6).with_trail(0.4).with_twinkle(0.8)),
        launch: false,
        cam_rise: 0.3, cam_push: 0.02, cam_roll: 0.004, cam_punch: 0.0,
        [
            {
                kind: "senkohanabi-hachi", mood: MoodKind::Quiet, layout: LayoutKind::Vertical, block: BlockStyle::None,
                enter: EnterAnim::Type, sing: SingAnim::Glow, exit: ExitAnim::Fall, palette: PaletteId::Gold,
                burst: BurstSpec::new(FireworkKind::Hachi, &[0, 1]).with_count(36).with_radius(0.14),
                region: REGION_VERTICAL_RIGHT,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Glints, OrnamentPlacement::Glyphs, OrnamentLayer::Front, OrnamentColor::Spark).density(0.6),
                    OrnamentSpec::new(OrnamentKind::Sparkle, OrnamentPlacement::Glyphs, OrnamentLayer::Front, OrnamentColor::Glow).density(0.35).scale(0.7),
                    OrnamentSpec::new(OrnamentKind::DotsLine, OrnamentPlacement::Glyphs, OrnamentLayer::Back, OrnamentColor::Accent).density(0.4).scale(0.7),
                ]
            },
            {
                kind: "senkohanabi-tama", mood: MoodKind::Quiet, layout: LayoutKind::Center, block: BlockStyle::None,
                enter: EnterAnim::Split, sing: SingAnim::Glow, exit: ExitAnim::Dissolve, palette: PaletteId::Night,
                burst: BurstSpec::new(FireworkKind::Botan, &[0, 1]).with_count(40).with_radius(0.12).with_duration(1.2),
                burst_at: BurstAt::Above, hero_size: 0.085,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Glints, OrnamentPlacement::Glyphs, OrnamentLayer::Front, OrnamentColor::Spark).density(0.5),
                    OrnamentSpec::new(OrnamentKind::Sparkle, OrnamentPlacement::Around, OrnamentLayer::Front, OrnamentColor::Glow).density(0.3).scale(0.7),
                ]
            },
            {
                kind: "senkohanabi-matsuba", mood: MoodKind::Quiet, layout: LayoutKind::Left, block: BlockStyle::Circle,
                enter: EnterAnim::Elastic, sing: SingAnim::Swell, exit: ExitAnim::Dissolve, palette: PaletteId::Gold,
                burst: BurstSpec::new(FireworkKind::Crossette, &[0, 1]).with_count(28).with_radius(0.15),
                burst_at: BurstAt::Sides,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Sparkle, OrnamentPlacement::Glyphs, OrnamentLayer::Front, OrnamentColor::Spark).density(0.45),
                    OrnamentSpec::new(OrnamentKind::Cross, OrnamentPlacement::Around, OrnamentLayer::Back, OrnamentColor::Glow).density(0.35).scale(0.7),
                ]
            },
            {
                kind: "senkohanabi-chiri", mood: MoodKind::Quiet, layout: LayoutKind::Arc, block: BlockStyle::Marker,
                enter: EnterAnim::Flip, sing: SingAnim::Underline, exit: ExitAnim::Fall, palette: PaletteId::Sakura,
                burst: BurstSpec::new(FireworkKind::Yanagi, &[0, 1]).with_count(40).with_radius(0.18),
                burst_at: BurstAt::Above,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Petals, OrnamentPlacement::Screen, OrnamentLayer::Front, OrnamentColor::Block).density(0.35),
                    OrnamentSpec::new(OrnamentKind::Glints, OrnamentPlacement::Glyphs, OrnamentLayer::Front, OrnamentColor::Paper).density(0.4),
                ]
            },
            {
                kind: "senkohanabi-tsubomi", mood: MoodKind::Quiet, layout: LayoutKind::VerticalSplit, block: BlockStyle::None,
                enter: EnterAnim::Split, sing: SingAnim::Glow, exit: ExitAnim::Fall, palette: PaletteId::Kawaii,
                burst: BurstSpec::new(FireworkKind::Strobe, &[0, 1]).with_count(30).with_radius(0.14),
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::DotsLine, OrnamentPlacement::Glyphs, OrnamentLayer::Back, OrnamentColor::Spark).density(0.5),
                    OrnamentSpec::new(OrnamentKind::Glints, OrnamentPlacement::Glyphs, OrnamentLayer::Front, OrnamentColor::Glow).density(0.5),
                    OrnamentSpec::new(OrnamentKind::DashCircle, OrnamentPlacement::Behind, OrnamentLayer::Back, OrnamentColor::Paper).scale(0.9).density(0.4),
                ]
            },
        ]
    );

    // 10. shakudama (5)
    let shakudama: &[ShotProfile] = shot_list!(
        ShotFamily::Shakudama,
        hero_size: 0.19, emphasis: 0.25, tilt: 0.0, stagger: 0.06,
        outline: true, hard_shadow: true,
        burst_at: BurstAt::Behind, sung_burst: None, launch: true,
        cam_rise: 0.85, cam_push: 0.09, cam_roll: 0.0, cam_punch: 0.9,
        [
            {
                kind: "shakudama-kamuro", mood: MoodKind::Loud, layout: LayoutKind::Center, block: BlockStyle::None,
                enter: EnterAnim::Stamp, sing: SingAnim::None, exit: ExitAnim::Shrink, palette: PaletteId::Gold,
                burst: BurstSpec::new(FireworkKind::Kamuro, &[0, 1, 2]).with_count(160).with_radius(0.48).with_duration(4.2),
                region: REGION_GIANT,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Rays, OrnamentPlacement::Behind, OrnamentLayer::Back, OrnamentColor::Glow).density(0.8).scale(1.5),
                    OrnamentSpec::new(OrnamentKind::Ring, OrnamentPlacement::Behind, OrnamentLayer::Back, OrnamentColor::Accent).density(0.6).scale(1.6).delay(0.1),
                    OrnamentSpec::new(OrnamentKind::Spokes, OrnamentPlacement::Around, OrnamentLayer::Front, OrnamentColor::Paper).density(0.5).scale(1.3),
                ]
            },
            {
                kind: "shakudama-nishiki", mood: MoodKind::Loud, layout: LayoutKind::Center, block: BlockStyle::Double,
                enter: EnterAnim::Zoom, sing: SingAnim::Swell, exit: ExitAnim::Scatter, palette: PaletteId::Festival,
                burst: BurstSpec::new(FireworkKind::WillowRing, &[0, 1, 2, 3]).with_count(150).with_radius(0.46),
                region: REGION_GIANT, hero_size: 0.17,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Rays, OrnamentPlacement::Behind, OrnamentLayer::Back, OrnamentColor::Block).density(0.6).scale(1.4),
                    OrnamentSpec::new(OrnamentKind::Stamp, OrnamentPlacement::LineEnd, OrnamentLayer::Front, OrnamentColor::Accent).scale(1.2).delay(0.4),
                    OrnamentSpec::new(OrnamentKind::Ring, OrnamentPlacement::Around, OrnamentLayer::Back, OrnamentColor::Spark).density(0.7).scale(1.3),
                ]
            },
            {
                kind: "shakudama-asahi", mood: MoodKind::Loud, layout: LayoutKind::Center, block: BlockStyle::Circle,
                enter: EnterAnim::Burst, sing: SingAnim::Flash, exit: ExitAnim::Shrink, palette: PaletteId::Festival,
                burst: BurstSpec::new(FireworkKind::Kamuro, &[1, 0]).with_count(140).with_radius(0.44),
                region: REGION_GIANT,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Rays, OrnamentPlacement::Behind, OrnamentLayer::Back, OrnamentColor::Block).density(0.9).scale(1.6),
                    OrnamentSpec::new(OrnamentKind::Spokes, OrnamentPlacement::Behind, OrnamentLayer::Back, OrnamentColor::Paper).density(0.6).scale(1.4),
                    OrnamentSpec::new(OrnamentKind::Confetti, OrnamentPlacement::Screen, OrnamentLayer::Front, OrnamentColor::Spark).density(0.5).delay(0.2),
                ]
            },
            {
                kind: "shakudama-heart", mood: MoodKind::Loud, layout: LayoutKind::Center, block: BlockStyle::Tile,
                enter: EnterAnim::Stretch, sing: SingAnim::Jump, exit: ExitAnim::Scatter, palette: PaletteId::Sakura,
                burst: BurstSpec::new(FireworkKind::Heart, &[0, 1, 3]).with_count(110).with_radius(0.36),
                region: REGION_GIANT, hero_size: 0.17,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Stamp, OrnamentPlacement::LineStart, OrnamentLayer::Front, OrnamentColor::Accent).scale(1.3).delay(0.3),
                    OrnamentSpec::new(OrnamentKind::Rays, OrnamentPlacement::Behind, OrnamentLayer::Back, OrnamentColor::Glow).density(0.5).scale(1.3),
                    OrnamentSpec::new(OrnamentKind::Confetti, OrnamentPlacement::Screen, OrnamentLayer::Front, OrnamentColor::Block).density(0.55),
                ]
            },
            {
                kind: "shakudama-mine", mood: MoodKind::Loud, layout: LayoutKind::Left, block: BlockStyle::Split,
                enter: EnterAnim::Stamp, sing: SingAnim::Shake, exit: ExitAnim::Scatter, palette: PaletteId::Neon,
                burst: BurstSpec::new(FireworkKind::Mine, &[0, 1, 2, 3]).with_count(120),
                burst_at: BurstAt::Sky, region: REGION_GIANT_LEFT, hero_size: 0.16, tilt: -0.05,
                ornaments: &[
                    OrnamentSpec::new(OrnamentKind::Streaks, OrnamentPlacement::Screen, OrnamentLayer::Back, OrnamentColor::Spark).density(0.8),
                    OrnamentSpec::new(OrnamentKind::Shards, OrnamentPlacement::Around, OrnamentLayer::Front, OrnamentColor::Block).density(0.6),
                    OrnamentSpec::new(OrnamentKind::Rays, OrnamentPlacement::Behind, OrnamentLayer::Back, OrnamentColor::Accent).density(0.5).scale(1.3),
                ]
            },
        ]
    );

    all.extend_from_slice(uchiage);
    all.extend_from_slice(kiku);
    all.extend_from_slice(botan);
    all.extend_from_slice(yanagi);
    all.extend_from_slice(senrin);
    all.extend_from_slice(hoshikuzu);
    all.extend_from_slice(obi);
    all.extend_from_slice(senko);
    all.extend_from_slice(senkohanabi);
    all.extend_from_slice(shakudama);
    all
}

// ---------------------------------------------------------------------------
// Chorus envelope & Bloom mix (`te`, `A`, `re`)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct ChorusWindow {
    pub start_time: f32,
    pub end_time: f32,
}

pub fn build_chorus_windows(lines: &[LyricLine]) -> Vec<ChorusWindow> {
    let mut windows: Vec<ChorusWindow> = Vec::new();
    for (idx, line) in lines.iter().enumerate() {
        if line.mood != ParagraphMood::Chorus {
            continue;
        }
        let end_t = lines
            .get(idx + 1)
            .map(|n| line.start.max(n.start))
            .unwrap_or(line.end);
        if let Some(last) = windows.last_mut()
            && line.start - last.end_time < 1.5
        {
            last.end_time = last.end_time.max(end_t);
        } else {
            windows.push(ChorusWindow {
                start_time: line.start,
                end_time: end_t,
            });
        }
    }
    windows
}

pub fn eval_chorus_factor(windows: &[ChorusWindow], t: f32) -> f32 {
    let mut n = 0.0f32;
    for w in windows {
        if t < w.start_time - 0.5 {
            break;
        }
        if t > w.end_time + 0.9 {
            continue;
        }
        let fade_in = smoothstep((t - (w.start_time - 0.5)) / 0.8);
        let fade_out = 1.0 - smoothstep((t - (w.end_time - 0.2)) / 1.1);
        n = n.max(fade_in.min(fade_out));
    }
    n
}

pub fn eval_screen_bloom(bloom: f32, chorus_bloom: f32, chorus_factor: f32) -> f32 {
    bloom.max(0.0) * 0.45 + chorus_bloom.max(0.0) * 0.9 * chorus_factor
}

// ---------------------------------------------------------------------------
// Paragraph & Program Planning (`dt`, `ft`, `Qe`, `$e`, `lt`, `ut`, `pt`)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParagraphKind {
    Chorus,
    Lift,
    Verse,
    Breath,
    Outro,
    Break,
}

#[derive(Clone, Debug)]
pub struct SlicedLine {
    pub line: LyricLine,
    pub source_index: usize,
    pub render_end_time: f32,
}

#[derive(Clone, Debug)]
pub struct ProgramShot {
    pub id: String,
    pub profile_index: usize,
    pub line: Option<LyricLine>,
    pub start_time: f32,
    pub end_time: f32,
    pub lyric_end_time: f32,
    pub is_bridge: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransitionKind {
    Ascend,
    Flash,
    Bloom,
}

impl TransitionKind {
    pub fn duration(self, gap: f32) -> f32 {
        match self {
            Self::Flash => (if gap > 0.0 { gap * 0.4 } else { 0.35 }).clamp(0.28, 0.5),
            Self::Ascend | Self::Bloom => (if gap > 0.0 { gap * 0.6 } else { 0.8 }).clamp(0.5, 1.1),
        }
    }

    pub fn enter_clamp(self) -> (f32, f32) {
        match self {
            Self::Flash => (0.2, 0.45),
            Self::Ascend | Self::Bloom => (0.4, 0.9),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct TransitionSpec {
    pub kind: TransitionKind,
    pub start_time: f32,
    pub end_time: f32,
}

#[derive(Clone, Debug)]
pub struct ProgramParagraph {
    pub index: usize,
    pub kind: ParagraphKind,
    pub start_time: f32,
    pub end_time: f32,
    pub lyric_end_time: f32,
    pub shots: Vec<ProgramShot>,
    pub transition_out: Option<TransitionSpec>,
}

#[derive(Clone, Debug)]
pub struct HanabiProgram {
    pub seed: String,
    pub instrumental: bool,
    pub duration: f32,
    pub lyric_end_time: Option<f32>,
    pub paragraphs: Vec<ProgramParagraph>,
    pub chorus: Vec<ChorusWindow>,
    pub spin_direction: f32,
}

fn build_sliced_lines(lines: &[LyricLine]) -> Vec<SlicedLine> {
    lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            let next_start = lines.get(i + 1).map(|n| n.start).unwrap_or(f32::INFINITY);
            let render_end_time = line.start.max(line.end.min(next_start));
            SlicedLine {
                line: line.clone(),
                source_index: i,
                render_end_time,
            }
        })
        .collect()
}

fn gap_threshold(lines: &[SlicedLine]) -> f32 {
    let mut gaps: Vec<f32> = lines
        .windows(2)
        .filter_map(|w| {
            let g = w[1].line.start - w[0].render_end_time.min(w[1].line.start);
            (g > 0.0).then_some(g)
        })
        .collect();
    if gaps.is_empty() {
        return 1.25;
    }
    gaps.sort_by(|a, b| a.total_cmp(b));
    let mid = gaps.len() / 2;
    let median = if gaps.len() % 2 == 0 {
        (gaps[mid - 1] + gaps[mid]) * 0.5
    } else {
        gaps[mid]
    };
    (median * 2.5).clamp(1.25, 3.5)
}

fn split_oversized_group(lines: &[SlicedLine]) -> Vec<Vec<SlicedLine>> {
    const MAX_LINES: usize = 6;
    const MAX_DURATION: f32 = 18.0;
    let mut out = Vec::new();
    let mut cur = lines.to_vec();
    let mut guard = 0usize;
    while cur.len() > MAX_LINES
        || (cur.len() > 1 && cur.last().unwrap().render_end_time - cur[0].line.start > MAX_DURATION)
    {
        guard += 1;
        if guard > 1000 {
            break;
        }
        let mut best_split: Option<(usize, f32)> = None;
        for idx in 2..cur.len().saturating_sub(1) {
            let gap = cur[idx].line.start - cur[idx - 1].render_end_time;
            if gap.is_finite()
                && best_split.map(|(_, bg)| gap > bg).unwrap_or(true)
            {
                best_split = Some((idx, gap));
            }
        }
        let split_at = best_split
            .map(|(i, _)| i)
            .unwrap_or_else(|| 4usize.min(cur.len() - 1))
            .max(1);
        let left = cur[..split_at].to_vec();
        let right = cur[split_at..].to_vec();
        out.extend(split_oversized_group(&left));
        cur = right;
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn group_paragraphs(lines: &[SlicedLine], thresh: f32) -> Vec<Vec<SlicedLine>> {
    let mut out = Vec::new();
    let mut acc: Vec<SlicedLine> = Vec::new();
    for (idx, sline) in lines.iter().enumerate() {
        if idx > 0 {
            let prev = &lines[idx - 1];
            let gap = sline.line.start - prev.render_end_time;
            if gap >= thresh && !acc.is_empty() {
                out.extend(split_oversized_group(&acc));
                acc.clear();
            }
        }
        acc.push(sline.clone());
    }
    if !acc.is_empty() {
        out.extend(split_oversized_group(&acc));
    }
    out
}

fn classify_paragraph(lines: &[SlicedLine], idx: usize, total: usize) -> ParagraphKind {
    if lines.iter().any(|l| l.line.mood == ParagraphMood::Chorus) {
        return ParagraphKind::Chorus;
    }
    if idx + 1 == total {
        return ParagraphKind::Outro;
    }
    let dur = lines.last().unwrap().render_end_time - lines[0].line.start;
    let words_cnt: usize = lines
        .iter()
        .map(|l| {
            l.line
                .segments
                .iter()
                .filter(|w| !w.text.trim().is_empty())
                .count()
                .max(l.line.full_text.split_whitespace().count())
        })
        .sum();
    let exclam_cnt: usize = lines
        .iter()
        .map(|l| {
            l.line
                .full_text
                .chars()
                .filter(|c| matches!(c, '!' | '?' | '！' | '？' | '…'))
                .count()
        })
        .sum();
    if dur <= 3.5 || words_cnt <= 3 {
        ParagraphKind::Breath
    } else if exclam_cnt >= 2 || (words_cnt as f32 / dur.max(1.0)) > 2.5 {
        ParagraphKind::Lift
    } else {
        ParagraphKind::Verse
    }
}

struct WordByteSpan {
    start_char: usize,
    end_char: usize,
    start_time: f32,
    end_time: f32,
}

fn word_spans_for_line(line: &LyricLine) -> Vec<WordByteSpan> {
    let chars: Vec<(usize, char)> = line.full_text.char_indices().collect();
    if line.segments.len() >= 2 {
        let mut cursor_byte = 0usize;
        let mut spans = Vec::with_capacity(line.segments.len());
        let mut ok = true;
        for w in &line.segments {
            if w.text.is_empty() {
                continue;
            }
            if let Some(rel) = line.full_text[cursor_byte..].find(&w.text) {
                let b0 = cursor_byte + rel;
                let b1 = b0 + w.text.len();
                let c0 = line.full_text[..b0].chars().count();
                let c1 = line.full_text[..b1].chars().count();
                spans.push(WordByteSpan {
                    start_char: c0,
                    end_char: c1,
                    start_time: w.start,
                    end_time: w.end,
                });
                cursor_byte = b1;
            } else {
                ok = false;
                break;
            }
        }
        if ok && !spans.is_empty() {
            return spans;
        }
    }
    let total_chars = chars.len().max(1);
    let dur = (line.end - line.start).max(0.05);
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i].1;
        let is_ascii_word = c.is_ascii_alphanumeric();
        let start_c = i;
        i += 1;
        if is_ascii_word {
            while i < chars.len() && (chars[i].1.is_ascii_alphanumeric() || chars[i].1 == '\'' || chars[i].1 == '-') {
                i += 1;
            }
        }
        while i < chars.len() && !chars[i].1.is_alphanumeric() {
            i += 1;
        }
        out.push(WordByteSpan {
            start_char: start_c,
            end_char: i,
            start_time: line.start + dur * (start_c as f32 / total_chars as f32),
            end_time: line.start + dur * (i as f32 / total_chars as f32),
        });
    }
    out
}

fn slice_lyric_line(line: &LyricLine, start_char: usize, end_char: usize) -> LyricLine {
    let total_chars = line.full_text.chars().count();
    let c0 = start_char.min(total_chars);
    let c1 = end_char.clamp(c0, total_chars);
    if c0 == 0 && c1 == total_chars {
        return line.clone();
    }
    let byte_at = |ci: usize| {
        line.full_text
            .char_indices()
            .nth(ci)
            .map(|(b, _)| b)
            .unwrap_or(line.full_text.len())
    };
    let b0 = byte_at(c0);
    let b1 = byte_at(c1);
    let sub_text = line.full_text[b0..b1].to_string();
    let mut sub_words: Vec<WordSegment> = Vec::new();

    if !line.segments.is_empty() {
        let mut cursor_c = 0usize;
        for w in &line.segments {
            if w.text.is_empty() {
                continue;
            }
            let w_chars = w.text.chars().count();
            let w_start = cursor_c;
            let w_end = cursor_c + w_chars;
            cursor_c = w_end;
            let ov0 = w_start.max(c0);
            let ov1 = w_end.min(c1);
            if ov1 <= ov0 {
                continue;
            }
            let wb0 = w.text.char_indices().nth(ov0 - w_start).map(|(b, _)| b).unwrap_or(w.text.len());
            let wb1 = w.text.char_indices().nth(ov1 - w_start).map(|(b, _)| b).unwrap_or(w.text.len());
            let span = (w_end - w_start).max(1) as f32;
            let wdur = w.end - w.start;
            let txt = w.text[wb0..wb1].to_string();
            let word_like = !txt.trim().is_empty();
            sub_words.push(WordSegment {
                text: txt,
                start: w.start + wdur * ((ov0 - w_start) as f32 / span),
                end: w.start + wdur * ((ov1 - w_start) as f32 / span),
                is_word_like: word_like,
                is_keyword: w.is_keyword,
                chars: Vec::new(),
            });
        }
    }
    if sub_words.is_empty() {
        let n = total_chars.max(1) as f32;
        let dur = line.end - line.start;
        let word_like = !sub_text.trim().is_empty();
        sub_words.push(WordSegment {
            text: sub_text.clone(),
            start: line.start + dur * (c0 as f32 / n),
            end: line.start + dur * (c1 as f32 / n),
            is_word_like: word_like,
            is_keyword: false,
            chars: Vec::new(),
        });
    }
    let st = sub_words[0].start;
    let en = sub_words.last().unwrap().end;
    LyricLine {
        start: st,
        end: en,
        mood: line.mood,
        paragraph_id: line.paragraph_id,
        full_text: sub_text,
        segments: sub_words,
    }
}

struct LinePiece {
    line: Option<LyricLine>,
    start_time: f32,
    end_time: f32,
    lyric_end_time: f32,
    is_bridge: bool,
}

fn split_sline_shots(sline: &SlicedLine) -> Vec<(LyricLine, f32, f32)> {
    const MAX_CHARS: usize = 18;
    const MAX_LINE_SECS: f32 = 6.0;
    const MAX_SPLIT: usize = 3;

    let full = &sline.line;
    let char_count = full.full_text.chars().filter(|c| !c.is_whitespace()).count();
    let dur = full.end - full.start;
    if char_count <= MAX_CHARS && dur <= MAX_LINE_SECS {
        return vec![(full.clone(), full.start, sline.render_end_time)];
    }
    let spans = word_spans_for_line(full);
    let splits = ((char_count as f32 / MAX_CHARS as f32).max(dur / MAX_LINE_SECS).ceil() as usize)
        .max(2)
        .min(spans.len())
        .min(MAX_SPLIT);
    if splits < 2 {
        return vec![(full.clone(), full.start, sline.render_end_time)];
    }
    let total_chars = full.full_text.chars().count();
    let mut cuts = Vec::new();
    let mut prev: isize = -1;
    for e in 1..splits {
        let target = (total_chars as f32 * e as f32) / splits as f32;
        let mut best: Option<usize> = None;
        let hi = spans.len().saturating_sub(1 + (splits - e));
        for r in ((prev + 1) as usize)..=hi {
            let offset = spans[r + 1].start_char as f32;
            let better = match best {
                None => true,
                Some(b) => (offset - target).abs() < (spans[b + 1].start_char as f32 - target).abs(),
            };
            if better {
                best = Some(r);
            }
        }
        let Some(b) = best else { break };
        cuts.push(b);
        prev = b as isize;
    }
    if cuts.is_empty() {
        return vec![(full.clone(), full.start, sline.render_end_time)];
    }
    let mut bounds: Vec<isize> = Vec::with_capacity(cuts.len() + 2);
    bounds.push(-1);
    for c in cuts {
        bounds.push(c as isize);
    }
    bounds.push(spans.len() as isize - 1);

    let mut pieces = Vec::new();
    for t in 0..(bounds.len() - 1) {
        let i_span = &spans[(bounds[t] + 1) as usize];
        let a_span = &spans[bounds[t + 1] as usize];
        let is_first = t == 0;
        let is_last = t == bounds.len() - 2;
        let sc = if is_first { 0 } else { i_span.start_char };
        let ec = if is_last {
            total_chars
        } else {
            spans[(bounds[t + 1] + 1) as usize].start_char
        };
        let sub = slice_lyric_line(full, sc, ec);
        let st = if is_first { full.start } else { i_span.start_time };
        let lt = if is_last {
            sline.render_end_time
        } else {
            a_span.end_time
        };
        pieces.push((sub, st, lt));
    }
    pieces
}

fn build_paragraph_pieces(lines: &[SlicedLine], p_start: f32, p_end: f32) -> Vec<LinePiece> {
    const BRIDGE_GAP: f32 = 3.0;
    const TAIL_HOLD: f32 = 0.6;
    const MAX_BRIDGE_SECS: f32 = 10.0;
    const TARGET_BRIDGE_CHUNK: f32 = 7.0;

    let raw: Vec<(LyricLine, f32, f32)> = lines.iter().flat_map(split_sline_shots).collect();
    let mut out: Vec<LinePiece> = Vec::new();
    let mut cursor = if let Some(first) = raw.first() {
        p_start.min(first.1)
    } else {
        p_start
    };
    for (idx, (sub, _, lyric_end)) in raw.iter().enumerate() {
        let l = cursor;
        let next_start = raw.get(idx + 1).map(|r| r.1).unwrap_or(p_end);
        let u = next_start.max(l + 0.05);
        let d = *lyric_end;
        if idx + 1 < raw.len() && u - d >= BRIDGE_GAP {
            let cut = (l + 0.05).max(d + TAIL_HOLD);
            out.push(LinePiece {
                line: Some(sub.clone()),
                start_time: l,
                end_time: cut,
                lyric_end_time: d,
                is_bridge: false,
            });
            out.push(LinePiece {
                line: None,
                start_time: cut,
                end_time: u,
                lyric_end_time: u,
                is_bridge: true,
            });
        } else {
            let end_t = if idx + 1 < raw.len() { u } else { u.max(d) };
            out.push(LinePiece {
                line: Some(sub.clone()),
                start_time: l,
                end_time: end_t,
                lyric_end_time: d.min(end_t),
                is_bridge: false,
            });
        }
        cursor = out.last().unwrap().end_time;
    }
    if raw.is_empty() && p_end > p_start {
        out.push(LinePiece {
            line: None,
            start_time: p_start,
            end_time: p_end,
            lyric_end_time: p_end,
            is_bridge: true,
        });
    }
    // Trailing bridge if gap before p_end (`lt`)
    if let Some(last) = out.last().filter(|p| !p.is_bridge && p_end - p.lyric_end_time >= BRIDGE_GAP) {
        let cut = (last.start_time + 0.05).max(last.lyric_end_time + TAIL_HOLD);
        let l_end = p_end;
        if let Some(mut prev) = out.pop() {
            prev.end_time = cut;
            out.push(prev);
        }
        out.push(LinePiece {
            line: None,
            start_time: cut,
            end_time: l_end,
            lyric_end_time: l_end,
            is_bridge: true,
        });
    }
    // Split long bridges (`ut`)
    let mut final_out = Vec::with_capacity(out.len());
    for piece in out {
        let span = piece.end_time - piece.start_time;
        if !piece.is_bridge || span <= MAX_BRIDGE_SECS {
            final_out.push(piece);
        } else {
            let chunks = ((span / TARGET_BRIDGE_CHUNK).round() as usize).max(2);
            for i in 0..chunks {
                let st = piece.start_time + (span * i as f32) / chunks as f32;
                let en = if i + 1 == chunks {
                    piece.end_time
                } else {
                    piece.start_time + (span * (i + 1) as f32) / chunks as f32
                };
                final_out.push(LinePiece {
                    line: None,
                    start_time: st,
                    end_time: en,
                    lyric_end_time: en,
                    is_bridge: true,
                });
            }
        }
    }
    final_out
}

fn select_profile_index(
    profiles: &[ShotProfile],
    seed: &str,
    para_idx: usize,
    shot_idx: usize,
    p_kind: ParagraphKind,
    is_bridge: bool,
    recent: &mut Vec<usize>,
    last_family: &mut Option<ShotFamily>,
) -> usize {
    let mut candidates: Vec<usize> = (0..profiles.len()).collect();
    if is_bridge {
        let f: Vec<usize> = candidates
            .iter()
            .copied()
            .filter(|&i| profiles[i].family.is_bridge_family())
            .collect();
        if !f.is_empty() {
            candidates = f;
        }
    }
    let allowed_moods: Option<&[MoodKind]> = match p_kind {
        ParagraphKind::Chorus | ParagraphKind::Lift => Some(&[MoodKind::Loud, MoodKind::Neutral]),
        ParagraphKind::Verse | ParagraphKind::Breath | ParagraphKind::Outro => {
            Some(&[MoodKind::Quiet, MoodKind::Neutral])
        }
        ParagraphKind::Break => None,
    };
    if let Some(moods) = allowed_moods {
        let f: Vec<usize> = candidates
            .iter()
            .copied()
            .filter(|&i| moods.contains(&profiles[i].mood))
            .collect();
        if !f.is_empty() {
            candidates = f;
        }
    }
    let f_no_recent: Vec<usize> = candidates
        .iter()
        .copied()
        .filter(|i| !recent.contains(i))
        .collect();
    if !f_no_recent.is_empty() {
        candidates = f_no_recent;
    }
    if let Some(prev_fam) = *last_family {
        let f_diff: Vec<usize> = candidates
            .iter()
            .copied()
            .filter(|&i| profiles[i].family != prev_fam)
            .collect();
        if !f_diff.is_empty() {
            candidates = f_diff;
        }
    }
    let mut rng = SeedRng::from_seed(&format!("{seed}:{para_idx}:{shot_idx}:hanabi-cast"));
    let pick = candidates[((rng.next_f32() * candidates.len() as f32).floor() as usize).min(candidates.len() - 1)];
    recent.push(pick);
    if recent.len() > 6 {
        recent.remove(0);
    }
    *last_family = Some(profiles[pick].family);
    pick
}

fn pick_transition(seed: &str, para_idx: usize, prev: Option<TransitionKind>) -> TransitionKind {
    let tag = format!("{seed}:{para_idx}:hanabi-transition");
    let mut r: i32 = 0;
    for u in tag.encode_utf16() {
        r = r.wrapping_mul(31).wrapping_add(u as i32);
    }
    let a = r.wrapping_abs();
    if prev != Some(TransitionKind::Ascend) && a % 2 == 0 {
        return TransitionKind::Ascend;
    }
    // z filtered != prev && != Ascend -> non-Ascend kinds are [Flash, Bloom]
    let non_ascend = [TransitionKind::Flash, TransitionKind::Bloom];
    let avail: Vec<TransitionKind> = non_ascend
        .iter()
        .copied()
        .filter(|&k| Some(k) != prev)
        .collect();
    avail[((a >> 1) as usize) % avail.len()]
}

pub fn build_program(song: &LyricSong, profiles: &[ShotProfile]) -> HanabiProgram {
    let raw_title = song.source.title.as_deref().unwrap_or("");
    let seed = if raw_title.trim().is_empty() {
        "hanabi".to_string()
    } else {
        raw_title.to_string()
    };
    let instrumental = song.lines.is_empty();
    let duration = song.duration.max(1.0);
    let chorus = build_chorus_windows(&song.lines);

    struct RawPlan {
        lines: Vec<SlicedLine>,
        kind: ParagraphKind,
        start_time: f32,
        end_time: f32,
        lyric_end_time: f32,
    }

    let (plans, lyric_end_time, program_end) = if instrumental {
        let chunks = ((duration / 28.0).round() as usize).max(1);
        let plans: Vec<RawPlan> = (0..chunks)
            .map(|r| {
                let st = (duration * r as f32) / chunks as f32;
                let en = if r + 1 == chunks {
                    duration
                } else {
                    (duration * (r + 1) as f32) / chunks as f32
                };
                RawPlan {
                    lines: Vec::new(),
                    kind: ParagraphKind::Break,
                    start_time: st,
                    end_time: en,
                    lyric_end_time: en,
                }
            })
            .collect();
        (plans, None, duration)
    } else {
        let sliced = build_sliced_lines(&song.lines);
        let thresh = gap_threshold(&sliced);
        let groups = group_paragraphs(&sliced, thresh);
        let max_lyric_end = sliced
            .iter()
            .map(|l| l.render_end_time)
            .fold(0.0f32, f32::max);
        let prog_end = max_lyric_end.max(duration);
        let first_start = sliced[0].line.start;
        let has_intro = first_start >= 3.0;
        let mut plans = Vec::new();
        if has_intro {
            plans.push(RawPlan {
                lines: Vec::new(),
                kind: ParagraphKind::Break,
                start_time: 0.0,
                end_time: first_start,
                lyric_end_time: first_start,
            });
        }
        for (i, grp) in groups.iter().enumerate() {
            let next_start = groups
                .get(i + 1)
                .map(|g| g[0].line.start)
                .unwrap_or(prog_end);
            let st = if i == 0 && !has_intro {
                first_start.min(0.0)
            } else {
                grp[0].line.start
            };
            let le = grp.last().unwrap().render_end_time;
            plans.push(RawPlan {
                kind: classify_paragraph(grp, i, groups.len()),
                lines: grp.clone(),
                start_time: st,
                end_time: next_start,
                lyric_end_time: le,
            });
        }
        (plans, Some(max_lyric_end), prog_end)
    };

    let mut recent: Vec<usize> = Vec::new();
    let mut last_family: Option<ShotFamily> = None;
    let mut prev_transition: Option<TransitionKind> = None;
    let mut paragraphs = Vec::with_capacity(plans.len());

    for p_idx in 0..plans.len() {
        let plan = &plans[p_idx];
        let pieces = build_paragraph_pieces(&plan.lines, plan.start_time, plan.end_time);
        let mut shots = Vec::with_capacity(pieces.len());
        for (s_idx, piece) in pieces.iter().enumerate() {
            let profile_index = select_profile_index(
                profiles,
                &seed,
                p_idx,
                s_idx,
                plan.kind,
                piece.is_bridge,
                &mut recent,
                &mut last_family,
            );
            shots.push(ProgramShot {
                id: format!("p{p_idx}-hb{s_idx}"),
                profile_index,
                line: piece.line.clone(),
                start_time: piece.start_time,
                end_time: piece.end_time,
                lyric_end_time: piece.lyric_end_time,
                is_bridge: piece.is_bridge,
            });
        }
        let transition_out = if p_idx + 1 < plans.len() {
            let next_p = &plans[p_idx + 1];
            let kind = pick_transition(&seed, p_idx, prev_transition);
            prev_transition = Some(kind);
            let gap = next_p.start_time - plan.lyric_end_time;
            let dur = kind.duration(gap);
            Some(TransitionSpec {
                kind,
                start_time: plan.start_time.max(plan.end_time - dur),
                end_time: plan.end_time,
            })
        } else {
            None
        };
        paragraphs.push(ProgramParagraph {
            index: p_idx,
            kind: plan.kind,
            start_time: plan.start_time,
            end_time: plan.end_time,
            lyric_end_time: plan.lyric_end_time,
            shots,
            transition_out,
        });
    }

    let spin_direction = if hash_str(&format!("{seed}:spin-direction")) % 2 == 0 {
        1.0
    } else {
        -1.0
    };

    HanabiProgram {
        seed,
        instrumental,
        duration: program_end,
        lyric_end_time,
        paragraphs,
        chorus,
        spin_direction,
    }
}

pub fn active_paragraph_index(prog: &HanabiProgram, t: f32) -> usize {
    for i in (0..prog.paragraphs.len()).rev() {
        if t >= prog.paragraphs[i].start_time {
            return i;
        }
    }
    0
}

// ---------------------------------------------------------------------------
// Transitions (`xe`, `Si`, `Ci`)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct TransitionPose {
    pub alpha: f32,
    pub scale: f32,
    pub blur: f32,
    pub y: f32,
    pub rotation: f32,
}

impl Default for TransitionPose {
    fn default() -> Self {
        Self {
            alpha: 1.0,
            scale: 1.0,
            blur: 0.0,
            y: 0.0,
            rotation: 0.0,
        }
    }
}

fn ascend_curve(r: f32) -> f32 {
    if r <= 0.0 {
        0.0
    } else if r >= 1.0 {
        1.0 + 2.0 * (r - 1.0)
    } else {
        r * r * r * (2.0 - r)
    }
}

fn resolve_transition_pose(kind: TransitionKind, phase_exit: bool, raw_t: f32) -> TransitionPose {
    let r = if phase_exit {
        raw_t.max(0.0)
    } else {
        raw_t.clamp(0.0, 1.0)
    };
    match kind {
        TransitionKind::Ascend => {
            if phase_exit {
                let e = ascend_curve(r);
                TransitionPose {
                    y: 0.32 * e,
                    blur: 10.0 * e.min(1.0),
                    alpha: 1.0 - 0.7 * smooth5((r - 0.5) / 0.5),
                    rotation: 0.55 * e,
                    scale: 1.0,
                }
            } else {
                let e = ascend_curve(1.0 - r);
                TransitionPose {
                    y: -0.26 * e,
                    blur: 10.0 * e,
                    alpha: 1.0 - 0.7 * e,
                    rotation: -0.5 * e,
                    scale: 1.0,
                }
            }
        }
        TransitionKind::Flash => {
            let e = if phase_exit { smooth5(r) } else { 1.0 - smooth5(r) };
            TransitionPose {
                scale: 1.0 + 0.05 * e,
                blur: 9.0 * e * e,
                alpha: 1.0 - 0.55 * e * e,
                rotation: (if phase_exit { 0.12 } else { -0.12 }) * e,
                y: 0.0,
            }
        }
        TransitionKind::Bloom => {
            if phase_exit {
                let e = smooth5(r);
                TransitionPose {
                    scale: 1.0 + 0.18 * e,
                    blur: 5.0 * e,
                    alpha: 1.0 - e,
                    rotation: 0.3 * e,
                    y: 0.0,
                }
            } else {
                let e = 1.0 - smooth5(r);
                TransitionPose {
                    scale: 1.0 - 0.08 * e,
                    blur: 4.0 * e,
                    alpha: 1.0 - e,
                    rotation: -0.25 * e,
                    y: 0.0,
                }
            }
        }
    }
}

fn eval_paragraph_exit(prog: &HanabiProgram, idx: usize, t: f32, unclamped: bool) -> TransitionPose {
    let Some(tr) = prog.paragraphs.get(idx).and_then(|p| p.transition_out) else {
        return TransitionPose::default();
    };
    if t < tr.start_time {
        return TransitionPose::default();
    }
    let ratio = (t - tr.start_time) / (tr.end_time - tr.start_time).max(0.001);
    resolve_transition_pose(tr.kind, true, if unclamped { ratio } else { ratio.min(1.0) })
}

#[derive(Clone, Copy, Debug)]
pub struct ActiveLayer {
    pub paragraph_index: usize,
    pub pose: TransitionPose,
}

pub fn resolve_frame_layers(prog: &HanabiProgram, t: f32, static_mode: bool) -> Vec<ActiveLayer> {
    if prog.paragraphs.is_empty() {
        return Vec::new();
    }
    let active = active_paragraph_index(prog, t);
    if static_mode {
        return vec![ActiveLayer {
            paragraph_index: active,
            pose: TransitionPose::default(),
        }];
    }
    let cur = &prog.paragraphs[active];
    let cur_exit = eval_paragraph_exit(prog, active, t, false);
    if active > 0
        && let Some(prev_tr) = prog.paragraphs[active - 1].transition_out
    {
        let (cmin, cmax) = prev_tr.kind.enter_clamp();
        let enter_dur = (prev_tr.end_time - prev_tr.start_time).clamp(cmin, cmax);
        let c = (t - cur.start_time) / enter_dur;
        if (0.0..1.0).contains(&c) {
            let enter_pose = resolve_transition_pose(prev_tr.kind, false, c);
            let blend_in = smoothstep(c);
            let mut prev_exit = eval_paragraph_exit(prog, active - 1, t, true);
            prev_exit.alpha *= 1.0 - blend_in;
            let mut out = Vec::with_capacity(2);
            if prev_exit.alpha > 0.002 {
                out.push(ActiveLayer {
                    paragraph_index: active - 1,
                    pose: prev_exit,
                });
            }
            out.push(ActiveLayer {
                paragraph_index: active,
                pose: TransitionPose {
                    alpha: enter_pose.alpha.min(blend_in) * cur_exit.alpha,
                    scale: enter_pose.scale * cur_exit.scale,
                    blur: enter_pose.blur.max(cur_exit.blur),
                    y: enter_pose.y + cur_exit.y,
                    rotation: enter_pose.rotation + cur_exit.rotation,
                },
            });
            return out;
        }
    }
    vec![ActiveLayer {
        paragraph_index: active,
        pose: cur_exit,
    }]
}

// ---------------------------------------------------------------------------
// Paragraph Timeline & Camera (`ye`, `ve`)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct RiseWindow {
    pub from: f32,
    pub to: f32,
}

#[derive(Clone, Debug)]
pub struct ShotTiming {
    pub start: f32,
    pub end: f32,
    pub world_y: f32,
    pub launch_at: f32,
    pub enter_at: f32,
    pub exit_at: f32,
    pub exit_duration: f32,
    pub rise_in: Option<RiseWindow>,
    pub drift: f32,
    pub spin: f32,
    pub spin_drift: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct CameraFrame {
    pub scale: f32,
    pub rotation: f32,
    pub dx: f32,
    pub dy: f32,
}

#[derive(Clone, Debug)]
pub struct SpinSegment {
    pub t_start: f32,
    pub t_end: f32,
    pub spin_prev: f32,
    pub spin_next: f32,
    pub drift_prev: f32,
    pub drift_next: f32,
    pub rise_from: f32,
    pub rise_dur: f32,
    pub extra: f32,
}

#[derive(Clone, Debug)]
pub struct ParagraphTimeline {
    pub shots: Vec<ShotTiming>,
    pub cams: Vec<CameraProfile>,
    pub midpoints: Vec<f32>,
    pub spin_segs: Vec<Option<SpinSegment>>,
}

pub fn compute_spin_schedule(durations: &[f32], amount: f32, direction: f32, seed: &str) -> (Vec<f32>, Vec<f32>) {
    let mut rng = SeedRng::from_seed(&format!("{seed}:spin"));
    let mut angles = Vec::with_capacity(durations.len());
    let mut drifts = Vec::with_capacity(durations.len());
    let mut dir = direction;
    for (o, &dur) in durations.iter().enumerate() {
        if o > 0 {
            let is_last = o == durations.len() - 1;
            let r = rng.next_f32();
            if if (dir - direction).abs() < 1e-4 {
                !is_last && r < 0.2
            } else {
                is_last || r < 0.5
            } {
                dir = -dir;
            }
        }
        let s = dir * amount * 0.2f32.min(0.85 / dur.max(0.5));
        drifts.push(s);
        if o == 0 {
            angles.push(0.0);
        } else {
            let c = dir * amount * (0.6 + 0.8 * rng.next_f32());
            angles.push(angles[o - 1] + (drifts[o - 1] * durations[o - 1] + s * dur) * 0.5 + c);
        }
    }
    (angles, drifts)
}

fn first_and_last_sung(line: Option<&LyricLine>) -> (Option<f32>, Option<f32>) {
    let Some(l) = line else { return (None, None) };
    let words: Vec<&WordSegment> = l.segments.iter().filter(|w| !w.text.trim().is_empty()).collect();
    if words.is_empty() {
        (Some(l.start), Some(l.end))
    } else {
        let first = words[0].start;
        let last = words.iter().map(|w| w.end).fold(first, f32::max);
        (Some(first), Some(last))
    }
}

pub fn build_timeline(
    para: &ProgramParagraph,
    profiles: &[ShotProfile],
    para_seed: &str,
    height: f32,
    rise_speed: f32,
    spin_amount: f32,
    spin_direction: f32,
) -> ParagraphTimeline {
    const LAUNCH_LEAD: f32 = 0.45;
    const ENTER_LEAD: f32 = 0.40;
    const RISE_OUT_MAX: f32 = 0.60;
    const RISE_IN_MAX: f32 = 0.60;
    const DRIFT_BASE: f32 = 0.03;
    const DRIFT_CAP: f32 = 0.15;

    let count = para.shots.len();
    let durs: Vec<f32> = para
        .shots
        .iter()
        .map(|s| (s.end_time - s.start_time).max(0.05))
        .collect();
    let (spin_angles, spin_drift) =
        compute_spin_schedule(&durs, spin_amount, spin_direction, para_seed);

    let s_arr: Vec<f32> = (0..count)
        .map(|i| if i == 0 { 0.0 } else { RISE_OUT_MAX.min(0.45 * durs[i - 1]) })
        .collect();
    let c_arr: Vec<f32> = (0..count)
        .map(|i| if i == 0 { 0.0 } else { RISE_IN_MAX.min(0.35 * durs[i]) })
        .collect();

    let mut shots: Vec<ShotTiming> = Vec::with_capacity(count);
    let mut cams = Vec::with_capacity(count);
    let mut world_y = 0.0f32;

    for (i, shot) in para.shots.iter().enumerate() {
        let prof = &profiles[shot.profile_index];
        if i > 0 {
            world_y -= prof.camera.rise.clamp(0.0, 1.2) * rise_speed * height;
        }
        let h = shot.start_time;
        let (first_s, _) = if shot.is_bridge {
            (None, None)
        } else {
            first_and_last_sung(shot.line.as_ref())
        };
        let g = first_s.unwrap_or(h);
        let mut enter_at = if shot.is_bridge { h } else { h.min(g) - ENTER_LEAD };
        if i > 0 {
            enter_at = enter_at.max(h - s_arr[i]).max(shots[i - 1].enter_at + 0.1);
        }
        shots.push(ShotTiming {
            start: shot.start_time,
            end: shot.end_time,
            world_y,
            launch_at: enter_at - LAUNCH_LEAD,
            enter_at,
            exit_at: 0.0,
            exit_duration: 0.0,
            rise_in: if i == 0 {
                None
            } else {
                Some(RiseWindow {
                    from: h - s_arr[i],
                    to: h + c_arr[i],
                })
            },
            drift: rise_speed * height * DRIFT_BASE.min(DRIFT_CAP / durs[i]),
            spin: spin_angles[i],
            spin_drift: spin_drift[i],
        });
        cams.push(prof.camera);
    }

    let exit_start = para.transition_out.map(|tr| tr.start_time);
    for (r, shot) in para.shots.iter().enumerate() {
        let (_, last_s) = if shot.is_bridge {
            (None, None)
        } else {
            first_and_last_sung(shot.line.as_ref())
        };
        let end = shots[r].end;
        let o = last_s.unwrap_or(end);
        let (l, u) = if r + 1 < count {
            let l = o.clamp(end - s_arr[r + 1], end - 0.15);
            let u = (end + c_arr[r + 1] - l).clamp(0.35, 0.9);
            (l, u)
        } else if let Some(ex) = exit_start {
            let l = o.max(ex).min(para.end_time - 0.2);
            let u = (para.end_time - l).clamp(0.25, 0.7);
            (l, u)
        } else {
            (para.end_time, 0.5)
        };
        shots[r].exit_at = l.max(shots[r].enter_at + 0.3);
        shots[r].exit_duration = u;
    }

    let midpoints: Vec<f32> = shots.iter().map(|s| (s.start + s.end) * 0.5).collect();
    let mut spin_segs = Vec::with_capacity(count);
    spin_segs.push(None);
    for i in 1..count {
        let prev = &shots[i - 1];
        let cur = &shots[i];
        let rw = cur.rise_in.unwrap();
        let dur = (rw.to - rw.from).max(0.001);
        let a = midpoints[i - 1];
        let o_fn = |t: f32| {
            let o = (t - rw.from) / dur;
            let s = if o <= 0.0 {
                0.0
            } else if o >= 1.0 {
                dur * 0.5 + (t - rw.to)
            } else {
                dur * spin_blend_integral(o)
            };
            prev.spin_drift * (t - a) + (cur.spin_drift - prev.spin_drift) * s
        };
        let extra = cur.spin - prev.spin - o_fn(midpoints[i]);
        spin_segs.push(Some(SpinSegment {
            t_start: a,
            t_end: midpoints[i],
            spin_prev: prev.spin,
            spin_next: cur.spin,
            drift_prev: prev.spin_drift,
            drift_next: cur.spin_drift,
            rise_from: rw.from,
            rise_dur: dur,
            extra,
        }));
    }

    ParagraphTimeline {
        shots,
        cams,
        midpoints,
        spin_segs,
    }
}

impl ParagraphTimeline {
    pub fn shot_at(&self, t: f32) -> usize {
        let mut res = 0usize;
        for (i, s) in self.shots.iter().enumerate() {
            if s.start <= t {
                res = i;
            }
        }
        res
    }

    fn blend_eval(&self, t: f32, f: impl Fn(usize, f32) -> f32) -> f32 {
        for i in 1..self.shots.len() {
            if let Some(rw) = self.shots[i].rise_in
                && t >= rw.from
                && t <= rw.to
            {
                let k = cheb_smooth((t - rw.from) / (rw.to - rw.from).max(0.001));
                let a = f(i - 1, t);
                let b = f(i, t);
                return a + (b - a) * k;
            }
        }
        f(self.shot_at(t), t)
    }

    pub fn rise(&self, t: f32) -> f32 {
        if self.shots.is_empty() {
            return 0.0;
        }
        self.blend_eval(t, |idx, time| {
            let s = &self.shots[idx];
            -s.world_y + s.drift * (time - (s.start + s.end) * 0.5)
        })
    }

    pub fn spin(&self, t: f32) -> f32 {
        let n = self.shots.len();
        if n == 0 {
            return 0.0;
        }
        if t <= self.midpoints[0] {
            let s = &self.shots[0];
            return s.spin + s.spin_drift * (t - self.midpoints[0]);
        }
        for i in 1..n {
            if t < self.midpoints[i]
                && let Some(seg) = &self.spin_segs[i]
            {
                let o = (t - seg.rise_from) / seg.rise_dur;
                let s = if o <= 0.0 {
                    0.0
                } else if o >= 1.0 {
                    seg.rise_dur * 0.5 + (t - (seg.rise_from + seg.rise_dur))
                } else {
                    seg.rise_dur * spin_blend_integral(o)
                };
                let o_val = seg.drift_prev * (t - seg.t_start)
                    + (seg.drift_next - seg.drift_prev) * s;
                return seg.spin_prev
                    + o_val
                    + seg.extra * cheb_smooth((t - seg.rise_from) / seg.rise_dur);
            }
        }
        let last = &self.shots[n - 1];
        last.spin + last.spin_drift * (t - self.midpoints[n - 1])
    }

    pub fn camera(&self, t: f32) -> CameraFrame {
        if self.shots.is_empty() {
            return CameraFrame {
                scale: 1.0,
                rotation: 0.0,
                dx: 0.0,
                dy: 0.0,
            };
        }
        // Keep the authored slow push and its normal shot-to-shot blend.
        // The optional upstream sinusoidal roll and entry punch (x/y shake,
        // transient scale) are intentionally disabled, even in silence.
        let scale = self.blend_eval(t, |idx, time| {
            let s = &self.shots[idx];
            1.0 + self.cams[idx].push * smoothstep((time - s.start) / (s.end - s.start).max(0.05))
        });
        CameraFrame {
            scale,
            rotation: 0.0,
            dx: 0.0,
            dy: 0.0,
        }
    }
}

// ---------------------------------------------------------------------------
// Collage planner (`qt` from `VisualizerHanabi.js` L2351-2818)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StickerShape {
    Heart,
    Star,
    Sparkle,
    Flower,
    Cloud,
    Ribbon,
    Cat,
    Bubble,
}

pub const STICKER_SHAPES: [StickerShape; 7] = [
    StickerShape::Heart,
    StickerShape::Star,
    StickerShape::Sparkle,
    StickerShape::Flower,
    StickerShape::Cloud,
    StickerShape::Ribbon,
    StickerShape::Cat,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StripStyle {
    Film,
    Cut,
    Lace,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TapePattern {
    Stripe,
    Dot,
    Check,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatchPattern {
    Plain,
    Grid,
    Dots,
    Gingham,
}

#[derive(Clone, Debug)]
pub enum CollageItem {
    Strip {
        style: StripStyle,
        x: f32,
        y: f32,
        length: f32,
        thickness: f32,
        rotation: f32,
        color: u32,
        speed: f32,
        from: f32,
        at: f32,
        exit_at: f32,
        exit_duration: f32,
    },
    Echo {
        axis_x: bool,
        text: String,
        size: f32,
        alpha: f32,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        rotation: f32,
        color: u32,
        speed: f32,
        at: f32,
        exit_at: f32,
        exit_duration: f32,
    },
    Patch {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        rotation: f32,
        color: u32,
        pattern: PatchPattern,
        dark: bool,
        at: f32,
        exit_at: f32,
        exit_duration: f32,
    },
    Window {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        rotation: f32,
        bar: f32,
        title: String,
        at: f32,
        exit_at: f32,
        exit_duration: f32,
    },
    Sticker {
        shape: StickerShape,
        x: f32,
        y: f32,
        size: f32,
        rotation: f32,
        color: u32,
        label: Option<String>,
        back_layer: bool,
        at: f32,
        exit_at: f32,
        exit_duration: f32,
    },
    Tape {
        x: f32,
        y: f32,
        length: f32,
        width: f32,
        rotation: f32,
        color: u32,
        pattern: TapePattern,
        at: f32,
        exit_at: f32,
        exit_duration: f32,
    },
    Label {
        x: f32,
        y: f32,
        text: String,
        color: u32,
        size: f32,
        rotation: f32,
        at: f32,
        exit_at: f32,
        exit_duration: f32,
    },
    Headline {
        x: f32,
        y: f32,
        text: String,
        color: u32,
        size: f32,
        rotation: f32,
        at: f32,
        exit_at: f32,
        exit_duration: f32,
    },
    Pop {
        x: f32,
        y: f32,
        color: u32,
        size: f32,
        rotation: f32,
        at: f32,
        duration: f32,
    },
    Whoosh {
        from_x: f32,
        from_y: f32,
        to_x: f32,
        to_y: f32,
        at: f32,
        duration: f32,
        color: u32,
        size: f32,
    },
    Floater {
        shape: StickerShape,
        x: f32,
        y: f32,
        rise: f32,
        size: f32,
        color: u32,
        at: f32,
        duration: f32,
        sway: f32,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct RectBox {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub struct CollageInput<'a> {
    pub seed: &'a str,
    pub family: ShotFamily,
    pub is_bridge: bool,
    pub block: BlockStyle,
    pub shot_number: usize,
    pub bounds: RectBox,
    pub screen: RectBox,
    pub unit: f32,
    pub palette: &'a HanabiPalette,
    pub enter_at: f32,
    pub exit_at: f32,
    pub exit_duration: f32,
    pub start: f32,
    pub end: f32,
    pub keyword: Option<String>,
    pub motifs: &'a [String],
    pub main_bursts: &'a [(f32, f32, f32, f32)], // (x, y, at, radius)
    pub launches: &'a [(f32, f32, f32, f32, f32, f32)], // (fromX, fromY, toX, toY, at, dur)
    pub amount: f32,
    pub previous_recipe: Option<&'a str>,
    pub opening_title_artist: Option<(&'a str, &'a str)>,
}

pub struct CollagePlan {
    pub recipe: Option<&'static str>,
    pub items: Vec<CollageItem>,
}

pub fn extract_shot_keyword(line: Option<&LyricLine>) -> Option<String> {
    let l = line?;
    let trimmed = l.full_text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let upper_if_latin = |s: &str| {
        if s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '\'' | '’' | '-' | ' '))
        {
            s.to_uppercase()
        } else {
            s.to_string()
        }
    };
    let non_space = trimmed.chars().filter(|c| !c.is_whitespace()).count();
    if (2..=5).contains(&non_space) {
        return Some(upper_if_latin(trimmed));
    }
    let mut best: Option<&str> = None;
    let mut best_len = 0usize;
    for w in &l.segments {
        let wt = w.text.trim();
        let wc = wt.chars().count();
        if (2..=10).contains(&wc) && wc > best_len && wt.chars().any(|c| c.is_alphanumeric()) {
            best = Some(wt);
            best_len = wc;
        }
    }
    best.map(upper_if_latin)
}

pub fn build_collage(inp: &CollageInput<'_>) -> CollagePlan {
    if inp.amount <= 0.0 {
        return CollagePlan {
            recipe: None,
            items: Vec::new(),
        };
    }
    let mut rng = SeedRng::from_seed(&format!("{}:collage", inp.seed));
    let recipe: &'static str = if inp.is_bridge && inp.opening_title_artist.is_some() {
        "opening"
    } else if inp.is_bridge {
        "bridge"
    } else {
        let recs = inp.family.collage_recipes();
        let filtered: Vec<&'static str> = recs
            .iter()
            .copied()
            .filter(|&r| Some(r) != inp.previous_recipe)
            .collect();
        let pool = if filtered.is_empty() { recs } else { &filtered };
        let total_w = (pool.len() * (pool.len() + 1)) as f32 * 0.5;
        let mut pick_v = rng.next_f32() * total_w;
        let mut chosen = pool[0];
        for (i, &r) in pool.iter().enumerate() {
            pick_v -= (pool.len() - i) as f32;
            if pick_v < 0.0 {
                chosen = r;
                break;
            }
        }
        chosen
    };

    let mut palette_pool = KAWAII_STICKER_RING.to_vec();
    palette_pool.push(lighten_u32(inp.palette.accent, 0.45));
    palette_pool.push(lighten_u32(
        inp.palette.sparks.get(1).copied().unwrap_or(inp.palette.accent),
        0.45,
    ));

    let pick_col = |r: &mut SeedRng| -> u32 {
        let idx = ((r.next_f32() * palette_pool.len() as f32).floor() as usize) % palette_pool.len();
        palette_pool[idx]
    };
    let sign = |r: &mut SeedRng| -> f32 { if r.next_f32() < 0.5 { -1.0 } else { 1.0 } };
    let pad_l = inp.unit * 0.14;
    let clamp_x = |x: f32, m: f32| x.clamp(inp.screen.x + pad_l * 0.5 + m, inp.screen.x + inp.screen.w - m);
    let clamp_y = |y: f32, m: f32| y.clamp(inp.screen.y + m, inp.screen.y + inp.screen.h - m);
    let scx = inp.screen.x + inp.screen.w * 0.5;
    let bcx = inp.bounds.x + inp.bounds.w * 0.5;
    let bcy = inp.bounds.y + inp.bounds.h * 0.5;
    let corner_pt = |c_idx: usize, dist: f32| -> (f32, f32) {
        let sx = if c_idx == 0 || c_idx == 3 { -1.0 } else { 1.0 };
        let sy = if c_idx < 2 { -1.0 } else { 1.0 };
        let bx = if sx < 0.0 { inp.bounds.x } else { inp.bounds.x + inp.bounds.w };
        let by = if sy < 0.0 { inp.bounds.y } else { inp.bounds.y + inp.bounds.h };
        (bx + sx * dist, by + sy * dist * 0.6)
    };
    let round_cnt = |base: f32, min_v: usize| -> usize {
        if inp.amount <= 0.0 {
            0
        } else {
            ((base * inp.amount).round() as usize).max(min_v)
        }
    };
    let mut items = Vec::new();
    let sound_tags = ["♡", "!!", "♪", "LOVE", "yay!", "(≧▽≦)", "☆彡"];
    let win_titles = [
        "♡ hanabi.exe",
        "♪ lyric.txt",
        "✦ night_sky.png",
        "☆ summer.mp3",
        "♡ kirakira.app",
    ];
    let tape_pats = [TapePattern::Stripe, TapePattern::Dot, TapePattern::Check];
    let patch_pats = [PatchPattern::Grid, PatchPattern::Dots, PatchPattern::Gingham];

    let make_strip = |r: &mut SeedRng, style: StripStyle, dir: f32, delay: f32| -> CollageItem {
        let h_ratio = match style {
            StripStyle::Film => 0.075,
            StripStyle::Cut => 0.045,
            StripStyle::Lace => 0.06,
        };
        let thick = (inp.unit * h_ratio).max(if style == StripStyle::Cut { 14.0 } else { 18.0 });
        let u = inp.unit * 0.05 + thick * 0.5;
        let fy = if dir < 0.0 {
            inp.bounds.y - u
        } else {
            inp.bounds.y + inp.bounds.h + u
        };
        CollageItem::Strip {
            style,
            x: scx,
            y: clamp_y(fy, thick),
            length: inp.screen.w.hypot(inp.screen.h) * 1.25,
            thickness: thick,
            rotation: dir * (0.06 + r.next_f32() * 0.1),
            color: pick_col(r),
            speed: sign(r)
                * inp.unit
                * if style == StripStyle::Film { 0.12 } else { 0.05 }
                * (0.8 + r.next_f32() * 0.4),
            from: sign(r),
            at: inp.enter_at + delay,
            exit_at: inp.exit_at,
            exit_duration: inp.exit_duration,
        }
    };

    let make_echo = |r: &mut SeedRng, axis_x: bool, dir: f32, alpha: f32| -> Option<CollageItem> {
        let text = inp.keyword.as_deref().unwrap_or_else(|| {
            if inp.motifs.is_empty() {
                "HANABI"
            } else {
                let idx = ((r.next_f32() * inp.motifs.len() as f32).floor() as usize) % inp.motifs.len();
                &inp.motifs[idx]
            }
        });
        if text.trim().is_empty() {
            return None;
        }
        let p = inp.unit * if axis_x { 0.13 } else { 0.11 };
        let col = if r.next_f32() < 0.5 { inp.palette.paper } else { pick_col(r) };
        let rot = if axis_x { (r.next_f32() - 0.5) * 0.08 } else { 0.0 };
        if axis_x {
            let cy = if dir < 0.0 {
                inp.bounds.y - p * 0.75
            } else {
                inp.bounds.y + inp.bounds.h + p * 0.75
            };
            Some(CollageItem::Echo {
                axis_x: true,
                text: text.to_string(),
                size: p,
                alpha,
                x: scx,
                y: clamp_y(cy, p * 0.5),
                width: inp.screen.w * 1.3,
                height: p * 1.25,
                rotation: rot,
                color: col,
                speed: dir * inp.unit * 0.07,
                at: inp.enter_at - 0.15,
                exit_at: inp.exit_at,
                exit_duration: inp.exit_duration,
            })
        } else {
            let g = p * text.chars().count().max(1) as f32 * 0.9 + p * 0.4;
            let v = (inp.screen.w - inp.bounds.w) * 0.5;
            let y_x = if dir < 0.0 {
                inp.bounds.x - g * 0.55
            } else {
                inp.bounds.x + inp.bounds.w + g * 0.55
            };
            let cx = if v > g * 0.6 {
                y_x
            } else if dir < 0.0 {
                inp.screen.x + pad_l + g * 0.5
            } else {
                inp.screen.x + inp.screen.w - inp.unit * 0.06 - g * 0.5
            }
            .clamp(
                inp.screen.x + pad_l + g * 0.5,
                (inp.screen.x + inp.screen.w - inp.unit * 0.06 - g * 0.5).max(inp.screen.x + pad_l + g * 0.5),
            );
            Some(CollageItem::Echo {
                axis_x: false,
                text: text.to_string(),
                size: p,
                alpha,
                x: cx,
                y: bcy,
                width: g,
                height: inp.screen.h * 1.3,
                rotation: 0.0,
                color: col,
                speed: dir * inp.unit * 0.06,
                at: inp.enter_at - 0.15,
                exit_at: inp.exit_at,
                exit_duration: inp.exit_duration,
            })
        }
    };

    match recipe {
        "scrapbook" => {
            let pad = inp.unit * 0.045;
            let dark = matches!(inp.block, BlockStyle::None | BlockStyle::Outline | BlockStyle::Marker);
            let pat_idx = ((rng.next_f32() * 3.0).floor() as usize) % 3;
            let p1 = CollageItem::Patch {
                x: bcx + inp.unit * 0.04 * sign(&mut rng),
                y: bcy + inp.unit * 0.04 * sign(&mut rng) * 0.6,
                width: inp.bounds.w + pad * 1.2,
                height: inp.bounds.h + pad * 1.2,
                rotation: (rng.next_f32() - 0.5) * 0.09,
                color: if dark { PATCH_DARK_BG } else { pick_col(&mut rng) },
                pattern: PatchPattern::Plain,
                dark,
                at: inp.enter_at - 0.2,
                exit_at: inp.exit_at,
                exit_duration: inp.exit_duration,
            };
            let px2 = bcx + inp.unit * 0.012 * sign(&mut rng);
            let py2 = bcy + inp.unit * 0.012 * sign(&mut rng) * 0.6;
            let pw2 = inp.bounds.w + pad * 2.0;
            let ph2 = inp.bounds.h + pad * 2.0;
            let p2 = CollageItem::Patch {
                x: px2,
                y: py2,
                width: pw2,
                height: ph2,
                rotation: (rng.next_f32() - 0.5) * 0.09,
                color: if dark { PATCH_DARK_BG } else { pick_col(&mut rng) },
                pattern: patch_pats[pat_idx],
                dark,
                at: inp.enter_at - 0.12,
                exit_at: inp.exit_at,
                exit_duration: inp.exit_duration,
            };
            items.push(p1);
            items.push(p2);

            let corner_i = ((rng.next_f32() * 2.0).floor() as usize) % 2;
            for (c_off, delay) in [(corner_i, 0.05), (corner_i + 2, 0.12)] {
                let c_idx = c_off % 4;
                let tx = if c_idx == 0 || c_idx == 3 { px2 - pw2 * 0.5 } else { px2 + pw2 * 0.5 };
                let ty = if c_idx < 2 { py2 - ph2 * 0.5 } else { py2 + ph2 * 0.5 };
                let sgn = if c_idx == 0 || c_idx == 2 { -1.0 } else { 1.0 };
                let len = inp.unit * (0.12 + rng.next_f32() * 0.04);
                let pat = tape_pats[((rng.next_f32() * 3.0).floor() as usize) % 3];
                items.push(CollageItem::Tape {
                    x: tx,
                    y: ty,
                    length: len,
                    width: len * 0.3,
                    rotation: sgn * (0.62 + rng.next_f32() * 0.2),
                    color: pick_col(&mut rng),
                    pattern: pat,
                    at: inp.enter_at + delay,
                    exit_at: inp.exit_at,
                    exit_duration: inp.exit_duration,
                });
            }
            for e in 0..round_cnt(1.5, 1) {
                let (cx, cy) = corner_pt((corner_i + 1 + e * 2) % 4, inp.unit * 0.03);
                let sz = inp.unit * (0.065 + rng.next_f32() * 0.04);
                let sh = STICKER_SHAPES[((rng.next_f32() * 7.0).floor() as usize) % 7];
                items.push(CollageItem::Sticker {
                    shape: sh,
                    x: clamp_x(cx, sz * 0.6),
                    y: clamp_y(cy, sz * 0.6),
                    size: sz,
                    rotation: (rng.next_f32() - 0.5) * 0.7,
                    color: pick_col(&mut rng),
                    label: None,
                    back_layer: false,
                    at: inp.enter_at + 0.25 + e as f32 * 0.1,
                    exit_at: inp.exit_at,
                    exit_duration: inp.exit_duration,
                });
            }
            let lr = (inp.unit * 0.026).max(12.0);
            let (lax, lay) = corner_pt(3, lr * 0.4);
            let lbl = if rng.next_f32() < 0.5 {
                format!("No.{:02}", inp.shot_number + 1)
            } else {
                let sym = ["♪", "♡", "✦"][((rng.next_f32() * 3.0).floor() as usize) % 3];
                format!("#{:02} {sym}", inp.shot_number + 1)
            };
            items.push(CollageItem::Label {
                x: clamp_x(lax + lr * 2.2, lr * 3.0),
                y: clamp_y(lay + lr * 0.9, lr),
                text: lbl,
                color: pick_col(&mut rng),
                size: lr,
                rotation: (rng.next_f32() - 0.5) * 0.2,
                at: inp.enter_at + 0.3,
                exit_at: inp.exit_at,
                exit_duration: inp.exit_duration,
            });
        }
        "strips" => {
            let dir = sign(&mut rng);
            let styles = [StripStyle::Film, StripStyle::Cut, StripStyle::Lace];
            let s_idx = ((rng.next_f32() * 3.0).floor() as usize) % 3;
            let first_s = styles[s_idx];
            items.push(make_strip(&mut rng, first_s, dir, -0.1));
            if inp.amount >= 0.75 {
                let rest: Vec<StripStyle> = styles.iter().copied().filter(|&s| s != first_s).collect();
                let second_s = rest[((rng.next_f32() * rest.len() as f32).floor() as usize) % rest.len()];
                items.push(make_strip(&mut rng, second_s, -dir, 0.05));
            }
            for t in 0..round_cnt(2.0, 1) {
                let c_idx = (t * 2 + usize::from(dir < 0.0)) % 4;
                let (cx, cy) = corner_pt(c_idx, inp.unit * 0.04);
                let sz = inp.unit * (0.065 + rng.next_f32() * 0.04) * 0.85;
                items.push(CollageItem::Sticker {
                    shape: if t % 2 == 0 { StickerShape::Sparkle } else { StickerShape::Star },
                    x: clamp_x(cx, sz * 0.6),
                    y: clamp_y(cy, sz * 0.6),
                    size: sz,
                    rotation: (rng.next_f32() - 0.5) * 0.7,
                    color: pick_col(&mut rng),
                    label: None,
                    back_layer: false,
                    at: inp.enter_at + 0.2 + t as f32 * 0.12,
                    exit_at: inp.exit_at,
                    exit_duration: inp.exit_duration,
                });
            }
        }
        "echo" => {
            let axis_x = inp.screen.w - inp.bounds.w <= inp.unit * 0.5;
            if let Some(it) = make_echo(&mut rng, axis_x, -1.0, 0.3) {
                items.push(it);
            }
            if inp.amount >= 0.75
                && let Some(it) = make_echo(&mut rng, axis_x, 1.0, 0.3)
            {
                items.push(it);
            }
            let (lx, ly) = corner_pt(1, inp.unit * 0.04);
            let sz = inp.unit * (0.065 + rng.next_f32() * 0.04) * 1.6;
            let txt = sound_tags[((rng.next_f32() * sound_tags.len() as f32).floor() as usize) % sound_tags.len()];
            items.push(CollageItem::Sticker {
                shape: StickerShape::Bubble,
                x: clamp_x(lx, sz * 0.6),
                y: clamp_y(ly, sz * 0.6),
                size: sz,
                rotation: (rng.next_f32() - 0.5) * 0.7,
                color: pick_col(&mut rng),
                label: Some(txt.to_string()),
                back_layer: false,
                at: inp.enter_at + 0.3,
                exit_at: inp.exit_at,
                exit_duration: inp.exit_duration,
            });
        }
        "window" => {
            let pad = inp.unit * 0.05;
            let bar = (inp.unit * 0.04).max(16.0);
            let w_title = win_titles[((rng.next_f32() * win_titles.len() as f32).floor() as usize) % win_titles.len()];
            items.push(CollageItem::Window {
                x: bcx,
                y: bcy - bar * 0.5,
                width: inp.bounds.w + pad * 2.0,
                height: inp.bounds.h + pad * 2.0 + bar,
                rotation: (rng.next_f32() - 0.5) * 0.05,
                bar,
                title: w_title.to_string(),
                at: inp.enter_at - 0.18,
                exit_at: inp.exit_at,
                exit_duration: inp.exit_duration,
            });
            for e in 0..round_cnt(2.0, 1) {
                let (cx, cy) = corner_pt(if e == 0 { 0 } else { 2 }, inp.unit * 0.035);
                let sz = inp.unit * (0.065 + rng.next_f32() * 0.04);
                let sh = STICKER_SHAPES[((rng.next_f32() * 7.0).floor() as usize) % 7];
                items.push(CollageItem::Sticker {
                    shape: sh,
                    x: clamp_x(cx, sz * 0.6),
                    y: clamp_y(cy, sz * 0.6),
                    size: sz,
                    rotation: (rng.next_f32() - 0.5) * 0.7,
                    color: pick_col(&mut rng),
                    label: None,
                    back_layer: false,
                    at: inp.enter_at + 0.25 + e as f32 * 0.12,
                    exit_at: inp.exit_at,
                    exit_duration: inp.exit_duration,
                });
            }
        }
        "stickerbomb" => {
            let cnt = round_cnt(4.0, 2);
            for t in 0..cnt {
                let (cx, cy) = corner_pt(t % 4, inp.unit * (0.03 + 0.03 * (t / 4) as f32));
                let jitter = inp.unit * 0.03;
                let sz = inp.unit * (0.065 + rng.next_f32() * 0.04);
                let sh = STICKER_SHAPES[((rng.next_f32() * 7.0).floor() as usize) % 7];
                items.push(CollageItem::Sticker {
                    shape: sh,
                    x: clamp_x(cx + (rng.next_f32() - 0.5) * jitter, sz * 0.6),
                    y: clamp_y(cy + (rng.next_f32() - 0.5) * jitter, sz * 0.6),
                    size: sz,
                    rotation: (rng.next_f32() - 0.5) * 0.7,
                    color: pick_col(&mut rng),
                    label: None,
                    back_layer: false,
                    at: inp.enter_at + 0.15 + t as f32 * 0.08,
                    exit_at: inp.exit_at,
                    exit_duration: inp.exit_duration,
                });
            }
            let c_pick = ((rng.next_f32() * 4.0).floor() as usize) % 4;
            let (cx, cy) = corner_pt(c_pick, inp.unit * 0.09);
            let sz = inp.unit * (0.065 + rng.next_f32() * 0.04) * 1.5;
            let txt = sound_tags[((rng.next_f32() * sound_tags.len() as f32).floor() as usize) % sound_tags.len()];
            items.push(CollageItem::Sticker {
                shape: StickerShape::Bubble,
                x: clamp_x(cx, sz * 0.6),
                y: clamp_y(cy, sz * 0.6),
                size: sz,
                rotation: (rng.next_f32() - 0.5) * 0.7,
                color: pick_col(&mut rng),
                label: Some(txt.to_string()),
                back_layer: false,
                at: inp.enter_at + 0.4,
                exit_at: inp.exit_at,
                exit_duration: inp.exit_duration,
            });
        }
        "quiet" => {
            let dir = if rng.next_f32() < 0.5 { -1.0 } else { 1.0 };
            if let Some(it) = make_echo(&mut rng, true, dir, 0.16) {
                items.push(it);
            }
            let c_pick = ((rng.next_f32() * 4.0).floor() as usize) % 4;
            let (cx, cy) = corner_pt(c_pick, inp.unit * 0.03);
            let sz = inp.unit * (0.065 + rng.next_f32() * 0.04) * 0.7;
            items.push(CollageItem::Sticker {
                shape: StickerShape::Sparkle,
                x: clamp_x(cx, sz * 0.6),
                y: clamp_y(cy, sz * 0.6),
                size: sz,
                rotation: (rng.next_f32() - 0.5) * 0.7,
                color: pick_col(&mut rng),
                label: None,
                back_layer: false,
                at: inp.enter_at + 0.35,
                exit_at: inp.exit_at,
                exit_duration: inp.exit_duration,
            });
        }
        "opening" => {
            if let Some((title, artist)) = inp.opening_title_artist {
                let ex_at = (inp.start + 1.2).max(inp.end - 0.7);
                let ex_dur = 0.5;
                let t_chars = title.chars().count().max(4) as f32;
                let i = (inp.unit * 0.11).min((inp.screen.w * 0.5) / (t_chars * 0.62));
                let l = (inp.screen.w * 0.72).min((inp.unit * 0.6).max(i * t_chars * 0.7 + inp.unit * 0.2));
                let u = (inp.unit * 0.045).max(16.0);
                let has_artist = !artist.trim().is_empty();
                let f = i * 1.9 + u + if has_artist { inp.unit * 0.06 } else { 0.0 };
                let p = inp.screen.y + inp.screen.h * 0.42;
                let m = inp.start + 0.25;

                items.push(CollageItem::Window {
                    x: scx,
                    y: p,
                    width: l,
                    height: f,
                    rotation: -0.02,
                    bar: u,
                    title: "♪ now playing".to_string(),
                    at: m,
                    exit_at: ex_at,
                    exit_duration: ex_dur,
                });
                items.push(CollageItem::Headline {
                    x: scx,
                    y: p + u * 0.5 - if has_artist { inp.unit * 0.02 } else { 0.0 },
                    text: title.to_string(),
                    color: pick_col(&mut rng),
                    size: i,
                    rotation: -0.03,
                    at: m + 0.18,
                    exit_at: ex_at,
                    exit_duration: ex_dur,
                });
                if has_artist {
                    items.push(CollageItem::Label {
                        x: scx,
                        y: p + f * 0.5 - inp.unit * 0.045,
                        text: artist.to_string(),
                        color: pick_col(&mut rng),
                        size: (inp.unit * 0.028).max(12.0),
                        rotation: 0.02,
                        at: m + 0.4,
                        exit_at: ex_at,
                        exit_duration: ex_dur,
                    });
                }
                let shapes_4 = [
                    StickerShape::Heart,
                    StickerShape::Star,
                    StickerShape::Ribbon,
                    StickerShape::Sparkle,
                ];
                for e in 0..4 {
                    let tx = if e == 0 || e == 3 { scx - l * 0.5 } else { scx + l * 0.5 };
                    let ty = if e < 2 { p - f * 0.5 } else { p + f * 0.5 };
                    let sh = shapes_4[((rng.next_f32() * 4.0).floor() as usize) % 4];
                    items.push(CollageItem::Sticker {
                        shape: sh,
                        x: clamp_x(tx, inp.unit * 0.075 * 0.6),
                        y: clamp_y(ty, inp.unit * 0.075 * 0.6),
                        size: inp.unit * 0.075,
                        rotation: (rng.next_f32() - 0.5) * 0.7,
                        color: pick_col(&mut rng),
                        label: None,
                        back_layer: false,
                        at: m + 0.3 + e as f32 * 0.08,
                        exit_at: ex_at,
                        exit_duration: ex_dur,
                    });
                }
                let f_cnt = round_cnt(5.0, 2);
                for t in 0..f_cnt {
                    let sh = shapes_4[((rng.next_f32() * 3.0).floor() as usize) % 3];
                    items.push(CollageItem::Floater {
                        shape: sh,
                        x: inp.screen.x + inp.screen.w * (0.1 + rng.next_f32() * 0.8),
                        y: inp.screen.y + inp.screen.h * 1.08,
                        rise: inp.screen.h * (1.25 + rng.next_f32() * 0.3),
                        size: inp.unit * (0.045 + rng.next_f32() * 0.04),
                        color: pick_col(&mut rng),
                        at: inp.start + 0.6 + (t as f32 / f_cnt as f32) * (inp.end - inp.start - 1.5).max(0.5),
                        duration: 3.4 + rng.next_f32() * 1.4,
                        sway: inp.unit * (0.02 + rng.next_f32() * 0.03),
                    });
                }
            }
        }
        _ => {
            // bridge
            let mut film = make_strip(&mut rng, StripStyle::Film, 1.0, 0.0);
            if let CollageItem::Strip { ref mut y, ref mut at, .. } = film {
                *y = inp.screen.y + inp.screen.h * (0.62 + rng.next_f32() * 0.12);
                *at = inp.start + 0.1;
            }
            items.push(film);
            let f_cnt = round_cnt(7.0, 3);
            let span = (inp.end - inp.start).max(0.5);
            let fl_shapes = [
                StickerShape::Heart,
                StickerShape::Star,
                StickerShape::Sparkle,
                StickerShape::Flower,
            ];
            for t in 0..f_cnt {
                let sh = fl_shapes[((rng.next_f32() * 4.0).floor() as usize) % 4];
                items.push(CollageItem::Floater {
                    shape: sh,
                    x: inp.screen.x + inp.screen.w * (0.08 + rng.next_f32() * 0.84),
                    y: inp.screen.y + inp.screen.h * 1.08,
                    rise: inp.screen.h * (1.25 + rng.next_f32() * 0.3),
                    size: inp.unit * (0.05 + rng.next_f32() * 0.05),
                    color: pick_col(&mut rng),
                    at: inp.start + (t as f32 / f_cnt as f32) * span * 0.8 + rng.next_f32() * 0.3,
                    duration: 3.2 + rng.next_f32() * 1.6,
                    sway: inp.unit * (0.02 + rng.next_f32() * 0.03),
                });
            }
        }
    }

    // Pop icons on main bursts & whoosh on launches
    if recipe != "opening" {
        let mut iter_bursts: Vec<(f32, f32, f32, f32)> = if inp.is_bridge {
            inp.main_bursts
                .iter()
                .enumerate()
                .filter(|(i, _)| i % 2 == 0)
                .map(|(_, &b)| b)
                .take(5)
                .collect()
        } else {
            inp.main_bursts.iter().copied().take(1).collect()
        };
        for (bx, by, bat, bradius) in iter_bursts.drain(..) {
            if rng.next_f32() > (0.55 + 0.35 * inp.amount).min(1.0) {
                continue;
            }
            let d = inp.unit * if inp.is_bridge { 0.1 } else { 0.115 } * (0.9 + rng.next_f32() * 0.25);
            let m = inp.screen;
            let g = d * 0.6;
            let min_x = m.x + pad_l * 0.5 + g;
            let max_x = (m.x + m.w - g - d * 0.3).max(min_x);
            let min_y = m.y + d * 0.8;
            let max_y = (m.y + m.h * 0.8).max(min_y);
            let b_right = if inp.is_bridge { bx > scx } else { bx >= bcx };
            let cands = if inp.is_bridge {
                vec![(
                    bx + if b_right { 1.0 } else { -1.0 } * bradius * 0.45,
                    by - bradius * 0.35,
                )]
            } else {
                vec![
                    (
                        if b_right { inp.bounds.x + inp.bounds.w + g + d * 0.3 } else { inp.bounds.x - g - d * 0.3 },
                        inp.bounds.y + d * 0.2,
                    ),
                    (
                        if !b_right { inp.bounds.x + inp.bounds.w + g + d * 0.3 } else { inp.bounds.x - g - d * 0.3 },
                        inp.bounds.y + d * 0.2,
                    ),
                    (bcx + (rng.next_f32() - 0.5) * inp.bounds.w * 0.3, inp.bounds.y - d * 0.75),
                ]
            };
            let picked = cands
                .iter()
                .copied()
                .find(|&(cx, cy)| cx >= min_x && cx <= max_x && cy >= min_y && cy <= max_y)
                .unwrap_or(cands[0]);
            let p_col = POP_ICON_RING[((rng.next_f32() * 5.0).floor() as usize) % 5];
            items.push(CollageItem::Pop {
                x: picked.0.clamp(min_x, max_x),
                y: picked.1.clamp(min_y, max_y),
                color: p_col,
                size: d,
                rotation: if b_right { 1.0 } else { -1.0 } * (0.08 + rng.next_f32() * 0.18),
                at: bat + 0.04,
                duration: 1.3,
            });
        }
    }

    for &(fx, fy, tx, ty, lat, ldur) in inp.launches.iter().take(2) {
        if rng.next_f32() <= 0.45 + 0.25 * inp.amount {
            let w_col = POP_ICON_RING[((rng.next_f32() * 5.0).floor() as usize) % 5];
            items.push(CollageItem::Whoosh {
                from_x: fx,
                from_y: fy,
                to_x: tx,
                to_y: ty,
                at: lat,
                duration: ldur,
                color: w_col,
                size: (inp.unit * 0.055).max(18.0),
            });
        }
    }

    CollagePlan {
        recipe: Some(recipe),
        items,
    }
}
