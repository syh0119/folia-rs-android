//! Upstream `VisualizerTempera.js` timeline director: all 124 named shot kinds,
//! paragraph grouping, han/word shot slicing, bridge shots, camera trajectories,
//! and inter-paragraph transitions.

use std::f32::consts::FRAC_PI_2;

use crate::lyrics::{LyricSong, LyricLine, ParagraphMood};

use super::hash::{hash_mix, hash_str, seeded_f32};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShotMood {
    Quiet,
    Neutral,
    Loud,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParagraphKind {
    Chorus,
    Break,
    Outro,
    Breath,
    Lift,
    Verse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TransitionKind {
    BlockWipe,
    CameraPan,
    ShapeCarry,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MotifKind {
    Diamonds,
    HatchTwin,
    BandCross,
    PosterDiamond,
    Doodle,
}

#[derive(Clone, Copy, Debug)]
pub struct ShotRegion {
    pub cx: f32,
    pub cy: f32,
    pub w: f32,
    pub h: f32,
    pub align: TextAlign,
    pub rotation: f32,
    pub font_scale: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct ShotSpec {
    pub region: ShotRegion,
    pub enter_x: f32,
    pub enter_y: f32,
    pub cam_travel: f32,
    pub cam_zoom_start: f32,
    pub cam_zoom_end: f32,
    pub mood: ShotMood,
    pub shared_decor: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct CameraPose {
    pub x: f32,
    pub y: f32,
    pub zoom: f32,
    pub rotation: f32,
}

#[derive(Clone, Debug)]
pub struct FragmentSpec {
    pub ch: String,
    pub x: f32,
    pub y: f32,
    pub rotation: f32,
    pub scale: f32,
}

#[derive(Clone, Debug)]
pub struct WatermarkSpec {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub rotation: f32,
    pub scale: f32,
}

#[derive(Clone, Debug)]
pub struct DecorSpec {
    pub motif: MotifKind,
    pub hatch_angle: f32,
    pub cross_count: usize,
    pub scribble_seed: u32,
    pub fragments: Vec<FragmentSpec>,
    pub watermark: Option<WatermarkSpec>,
}

#[derive(Clone, Debug)]
pub struct ProgramSegment {
    pub text: String,
    pub start_offset: usize,
    pub end_offset: usize,
    pub start_time: f32,
    pub end_time: f32,
    pub is_word_like: bool,
    pub is_keyword: bool,
    pub graphemes: Vec<(String, f32, f32)>,
}

#[derive(Clone, Debug)]
pub struct ProgramLine {
    pub source_index: usize,
    pub start_time: f32,
    pub end_time: f32,
    pub render_end_time: f32,
    pub full_text: String,
    pub is_chorus: bool,
    pub mood: ParagraphMood,
    pub segments: Vec<ProgramSegment>,
}

#[derive(Clone, Debug)]
pub struct ShotSlice {
    pub line_index: usize,
    pub segment_start: usize,
    pub segment_end: usize,
}

#[derive(Clone, Debug)]
pub struct Shot {
    pub id: String,
    pub kind: ShotKind,
    pub start_time: f32,
    pub end_time: f32,
    pub lyric_end_time: f32,
    pub slices: Vec<ShotSlice>,
    pub is_bridge: bool,
    pub camera: CameraPose,
    pub camera_end: CameraPose,
    pub flow_angle: f32,
    pub decor: DecorSpec,
}

#[derive(Clone, Copy, Debug)]
pub struct TransitionOut {
    pub kind: TransitionKind,
    pub start_time: f32,
    pub end_time: f32,
}

#[derive(Clone, Debug)]
pub struct Paragraph {
    pub id: String,
    pub kind: ParagraphKind,
    pub start_time: f32,
    pub end_time: f32,
    pub lines: Vec<ProgramLine>,
    pub shots: Vec<Shot>,
    pub transition_out: Option<TransitionOut>,
}

#[derive(Clone, Debug, Default)]
pub struct TemperaProgram {
    pub seed: String,
    pub paragraphs: Vec<Paragraph>,
}

macro_rules! define_shots {
    ($(($variant:ident, $name:literal, $cx:expr, $cy:expr, $w:expr, $h:expr, $align:expr, $rot:expr, $fs:expr, $ex:expr, $ey:expr, $tr:expr, $zs:expr, $ze:expr, $mood:expr, $sd:expr)),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum ShotKind { $($variant),+ }

        impl ShotKind {
            pub const ALL: &'static [ShotKind] = &[$(ShotKind::$variant),+];

            pub fn name(self) -> &'static str {
                match self { $(ShotKind::$variant => $name),+ }
            }

            pub fn spec(self) -> ShotSpec {
                match self {
                    $(ShotKind::$variant => ShotSpec {
                        region: ShotRegion {
                            cx: $cx,
                            cy: $cy,
                            w: $w,
                            h: $h,
                            align: $align,
                            rotation: $rot,
                            font_scale: $fs,
                        },
                        enter_x: $ex,
                        enter_y: $ey,
                        cam_travel: $tr,
                        cam_zoom_start: $zs,
                        cam_zoom_end: $ze,
                        mood: $mood,
                        shared_decor: $sd,
                    }),+
                }
            }
        }
    };
}

use ShotMood::{Loud as L, Neutral as N, Quiet as Q};
use TextAlign::{Center as C, Left as Le, Right as R};

define_shots! {
    (DuoSplit, "duo-split", 0.5, 0.52, 0.86, 0.46, C, 0.0, 1.0, 0.0, 1.3, 0.11, 1.06, 1.13, N, true),
    (QuadSplit, "quad-split", 0.5, 0.5, 0.82, 0.4, C, 0.0, 1.0, 0.9, 0.9, 0.09, 1.08, 1.16, L, true),
    (TriColumn, "tri-column", 0.5, 0.5, 0.7, 0.5, C, 0.0, 0.95, -1.2, 0.0, 0.12, 1.04, 1.12, N, true),
    (ThirdsStack, "thirds-stack", 0.5, 0.5, 0.8, 0.28, C, 0.0, 1.0, 0.0, 1.1, 0.13, 1.03, 1.11, N, true),
    (CheckerQuad, "checker-quad", 0.5, 0.5, 0.76, 0.36, C, 0.0, 1.0, 0.8, -0.8, 0.1, 1.1, 1.02, L, true),
    (CornerWedge, "corner-wedge", 0.44, 0.56, 0.68, 0.4, Le, -0.03, 1.0, -1.4, 0.5, 0.1, 1.05, 1.14, L, true),
    (DiagonalHalves, "diagonal-halves", 0.5, 0.5, 0.78, 0.4, C, -0.075, 1.0, 1.1, 1.1, 0.12, 1.06, 1.14, N, true),
    (CrossAxis, "cross-axis", 0.5, 0.5, 0.66, 0.3, C, 0.0, 1.0, 0.0, 1.2, 0.08, 1.12, 1.03, L, true),
    (OffsetHalves, "offset-halves", 0.5, 0.5, 0.8, 0.4, C, 0.0, 1.0, 0.9, 0.6, 0.11, 1.05, 1.13, N, true),
    (StairBlocks, "stair-blocks", 0.5, 0.5, 0.72, 0.38, C, -0.03, 1.0, -1.0, 0.8, 0.12, 1.06, 1.14, L, true),
    (PillarGap, "pillar-gap", 0.5, 0.5, 0.34, 0.62, C, 0.0, 0.8, 0.0, 1.2, 0.07, 1.1, 1.02, L, true),
    (CornerQuad, "corner-quad", 0.46, 0.46, 0.68, 0.36, C, 0.0, 1.0, -0.9, -0.9, 0.1, 1.07, 1.15, N, true),
    (SliverStack, "sliver-stack", 0.5, 0.5, 0.76, 0.3, C, 0.0, 1.0, 1.2, 0.0, 0.13, 1.04, 1.12, N, true),
    (BandStrip, "band-strip", 0.5, 0.52, 0.78, 0.26, C, 0.0, 0.92, 0.5, 1.05, 0.12, 1.03, 1.1, N, true),
    (HorizonBand, "horizon-band", 0.5, 0.36, 0.8, 0.3, C, 0.0, 1.0, 0.0, -1.1, 0.14, 1.02, 1.1, N, true),
    (DeepDive, "deep-dive", 0.5, 0.58, 0.76, 0.34, C, 0.0, 1.0, 0.0, 1.6, 0.16, 1.04, 1.14, N, true),
    (ToneRamp, "tone-ramp", 0.5, 0.5, 0.82, 0.38, C, 0.0, 1.0, 1.2, 0.4, 0.11, 1.05, 1.12, N, true),
    (DoubleBand, "double-band", 0.5, 0.5, 0.78, 0.22, C, 0.0, 0.88, 0.8, 0.0, 0.12, 1.03, 1.11, N, true),
    (TiltBand, "tilt-band", 0.5, 0.5, 0.8, 0.26, C, -0.1, 1.0, -1.1, 0.5, 0.13, 1.05, 1.13, N, true),
    (EdgeRails, "edge-rails", 0.5, 0.5, 0.74, 0.4, C, 0.0, 1.0, 0.0, 1.0, 0.09, 1.02, 1.09, Q, true),
    (GradientWall, "gradient-wall", 0.5, 0.44, 0.82, 0.36, C, 0.0, 1.0, 0.5, -0.9, 0.15, 1.04, 1.13, N, true),
    (Terrace, "terrace", 0.46, 0.52, 0.72, 0.34, Le, 0.0, 1.0, -1.2, 0.4, 0.14, 1.05, 1.12, N, true),
    (FrameWindow, "frame-window", 0.5, 0.5, 0.64, 0.5, C, 0.0, 0.95, 0.0, 0.95, 0.05, 1.14, 1.03, N, true),
    (DoubleFrame, "double-frame", 0.5, 0.5, 0.58, 0.4, C, 0.0, 0.9, 0.6, 0.6, 0.06, 1.12, 1.02, N, true),
    (CircleWindow, "circle-window", 0.5, 0.5, 0.5, 0.34, C, 0.0, 0.88, 0.0, 0.8, 0.05, 1.16, 1.04, Q, true),
    (LadderFrame, "ladder-frame", 0.52, 0.5, 0.6, 0.4, Le, 0.0, 0.9, -0.9, 0.6, 0.07, 1.1, 1.02, Q, true),
    (CornerBrackets, "corner-brackets", 0.5, 0.5, 0.56, 0.3, C, 0.0, 0.85, 0.0, 0.6, 0.04, 1.06, 1.01, Q, true),
    (InsetBox, "inset-box", 0.5, 0.5, 0.6, 0.42, C, 0.0, 0.92, 0.0, 0.8, 0.06, 1.1, 1.02, Q, true),
    (BracketPair, "bracket-pair", 0.5, 0.5, 0.54, 0.34, C, 0.0, 0.88, 1.0, 0.0, 0.05, 1.08, 1.01, Q, true),
    (ArchWindow, "arch-window", 0.5, 0.54, 0.5, 0.34, C, 0.0, 0.86, 0.0, 0.9, 0.06, 1.14, 1.03, Q, true),
    (GridCells, "grid-cells", 0.5, 0.5, 0.72, 0.22, C, 0.0, 0.8, 0.7, 0.7, 0.07, 1.06, 1.13, N, true),
    (Keyhole, "keyhole", 0.5, 0.6, 0.42, 0.3, C, 0.0, 0.78, 0.0, 1.0, 0.05, 1.12, 1.02, Q, true),
    (PosterPanel, "poster-panel", 0.4, 0.5, 0.58, 0.62, Le, -0.045, 1.0, -1.5, 0.35, 0.08, 1.05, 1.12, L, true),
    (DiamondStack, "diamond-stack", 0.54, 0.5, 0.6, 0.42, R, 0.035, 1.0, 1.3, -0.5, 0.09, 1.07, 1.15, L, true),
    (SlashPoster, "slash-poster", 0.46, 0.5, 0.66, 0.44, Le, -0.09, 1.0, -1.2, 1.0, 0.11, 1.06, 1.14, L, true),
    (ArrowWedge, "arrow-wedge", 0.5, 0.34, 0.72, 0.26, C, 0.0, 1.0, 0.0, -1.2, 0.13, 1.04, 1.13, L, true),
    (EdgeBleed, "edge-bleed", 0.56, 0.5, 0.6, 0.44, Le, 0.0, 1.0, 1.4, 0.3, 0.1, 1.05, 1.13, N, true),
    (TriangleMass, "triangle-mass", 0.5, 0.42, 0.68, 0.3, C, 0.0, 1.0, 0.8, -1.0, 0.12, 1.05, 1.14, L, true),
    (RibbonCross, "ribbon-cross", 0.5, 0.5, 0.62, 0.3, C, 0.05, 1.0, -1.0, -0.8, 0.11, 1.08, 1.16, L, true),
    (HalfDisc, "half-disc", 0.44, 0.44, 0.6, 0.34, Le, 0.0, 1.0, -1.3, 0.4, 0.1, 1.06, 1.14, L, true),
    (StackedSlabs, "stacked-slabs", 0.52, 0.5, 0.62, 0.4, C, -0.05, 1.0, 1.1, 0.6, 0.1, 1.07, 1.15, L, true),
    (WedgePair, "wedge-pair", 0.5, 0.5, 0.44, 0.44, C, 0.0, 0.82, 0.0, 1.1, 0.09, 1.1, 1.02, L, true),
    (QuietLine, "quiet-line", 0.5, 0.5, 0.6, 0.28, C, 0.0, 0.58, 0.0, 0.7, 0.03, 1.0, 1.04, Q, true),
    (StarfieldDots, "starfield-dots", 0.5, 0.5, 0.62, 0.26, C, 0.0, 0.66, 0.4, 0.5, 0.04, 1.02, 1.08, Q, true),
    (RippleLines, "ripple-lines", 0.5, 0.46, 0.66, 0.28, C, 0.0, 0.72, 0.0, 0.9, 0.06, 1.03, 1.1, Q, true),
    (HairGrid, "hair-grid", 0.5, 0.5, 0.64, 0.26, C, 0.0, 0.62, 0.4, 0.6, 0.04, 1.01, 1.06, Q, true),
    (MarginRule, "margin-rule", 0.54, 0.5, 0.62, 0.26, Le, 0.0, 0.66, -0.8, 0.3, 0.05, 1.02, 1.07, Q, true),
    (DotDrift, "dot-drift", 0.5, 0.48, 0.6, 0.26, C, 0.0, 0.68, 0.6, 0.6, 0.05, 1.03, 1.09, Q, true),
    (ArcSweep, "arc-sweep", 0.5, 0.5, 0.6, 0.26, C, 0.0, 0.7, 0.0, 0.8, 0.06, 1.04, 1.1, Q, true),
    (BlankPage, "blank-page", 0.5, 0.5, 0.56, 0.24, C, 0.0, 0.6, 0.0, 0.5, 0.03, 1.0, 1.03, Q, true),
    (CinemaScope, "cinema-scope", 0.5, 0.5, 0.74, 0.22, C, 0.0, 0.86, 0.9, 0.0, 0.09, 1.04, 1.11, N, true),
    (CinemaWide, "cinema-wide", 0.5, 0.5, 0.7, 0.3, C, 0.0, 0.9, 0.0, 0.9, 0.08, 1.06, 1.13, N, true),
    (CinemaAcademy, "cinema-academy", 0.5, 0.5, 0.5, 0.4, C, 0.0, 0.88, 0.0, 0.8, 0.06, 1.1, 1.02, Q, true),
    (CinemaSquare, "cinema-square", 0.5, 0.5, 0.42, 0.4, C, 0.0, 0.84, 0.7, 0.7, 0.05, 1.12, 1.03, Q, true),
    (CinemaPortrait, "cinema-portrait", 0.5, 0.5, 0.32, 0.46, C, 0.0, 0.8, 0.0, 1.0, 0.06, 1.08, 1.16, N, true),
    (CinemaTall, "cinema-tall", 0.5, 0.5, 0.24, 0.5, C, 0.0, 0.72, 0.8, 0.4, 0.07, 1.05, 1.14, N, true),
    (CinemaTwin, "cinema-twin", 0.33, 0.5, 0.3, 0.32, C, 0.0, 0.76, -0.9, 0.3, 0.08, 1.06, 1.13, N, true),
    (BubbleDrift, "bubble-drift", 0.5, 0.5, 0.72, 0.36, C, 0.0, 0.92, 0.5, 1.0, 0.09, 1.05, 1.12, N, true),
    (CloudWindow, "cloud-window", 0.5, 0.52, 0.46, 0.3, C, 0.0, 0.84, 0.0, 0.8, 0.05, 1.14, 1.03, Q, true),
    (HeartBurst, "heart-burst", 0.5, 0.52, 0.5, 0.3, C, 0.0, 0.95, 0.8, 0.8, 0.1, 1.08, 1.16, L, true),
    (SparkleField, "sparkle-field", 0.5, 0.48, 0.64, 0.26, C, 0.0, 0.7, 0.4, 0.6, 0.04, 1.02, 1.08, Q, true),
    (PetalArc, "petal-arc", 0.5, 0.6, 0.7, 0.3, C, 0.0, 0.9, 0.0, 1.1, 0.1, 1.04, 1.12, N, true),
    (ScallopBand, "scallop-band", 0.5, 0.5, 0.76, 0.24, C, 0.0, 0.88, 0.7, 0.0, 0.12, 1.03, 1.1, N, true),
    (RibbonLoop, "ribbon-loop", 0.5, 0.5, 0.68, 0.22, C, 0.04, 0.86, -1.1, 0.6, 0.11, 1.07, 1.15, L, true),
    (RoundPlate, "round-plate", 0.5, 0.5, 0.56, 0.36, C, 0.0, 0.86, 0.0, 0.7, 0.05, 1.1, 1.02, Q, true),
    (HaloBurst, "halo-burst", 0.5, 0.5, 0.46, 0.3, C, 0.0, 0.95, 0.0, 0.9, 0.08, 1.12, 1.02, L, true),
    (IrisHole, "iris-hole", 0.28, 0.68, 0.44, 0.28, C, 0.0, 0.78, -1.0, 0.6, 0.09, 1.06, 1.14, L, true),
    (SlotRail, "slot-rail", 0.5, 0.66, 0.72, 0.3, C, 0.0, 0.9, 0.6, 0.9, 0.12, 1.04, 1.11, N, true),
    (PunchRow, "punch-row", 0.5, 0.5, 0.76, 0.34, C, 0.0, 0.92, 1.1, 0.0, 0.13, 1.03, 1.1, N, true),
    (FilmGate, "film-gate", 0.5, 0.82, 0.66, 0.2, C, 0.0, 0.8, 0.0, 1.1, 0.08, 1.08, 1.02, L, true),
    (CrossVent, "cross-vent", 0.5, 0.82, 0.66, 0.2, C, 0.0, 0.8, 0.0, 1.0, 0.07, 1.1, 1.02, L, true),
    (LouvreSlats, "louvre-slats", 0.5, 0.8, 0.7, 0.22, C, 0.0, 0.82, 0.8, 0.7, 0.11, 1.05, 1.13, N, true),
    (RingEye, "ring-eye", 0.5, 0.5, 0.26, 0.18, C, 0.0, 0.62, 0.0, 0.7, 0.05, 1.14, 1.03, Q, true),
    (NotchStack, "notch-stack", 0.32, 0.5, 0.5, 0.34, C, 0.0, 0.84, -1.1, 0.5, 0.1, 1.05, 1.13, N, true),
    (WedgeGap, "wedge-gap", 0.5, 0.78, 0.7, 0.24, C, 0.0, 0.82, 0.0, 1.2, 0.12, 1.06, 1.14, L, true),
    (DotSieve, "dot-sieve", 0.75, 0.5, 0.38, 0.3, C, 0.0, 0.78, 0.9, 0.4, 0.06, 1.03, 1.09, Q, true),
    (SightMark, "sight-mark", 0.5, 0.5, 0.46, 0.2, C, 0.0, 0.85, 0.0, 0.8, 0.06, 1.12, 1.02, L, true),
    (DialScale, "dial-scale", 0.5, 0.5, 0.36, 0.2, C, 0.0, 0.8, 0.7, 0.5, 0.05, 1.1, 1.02, N, true),
    (ChevronRun, "chevron-run", 0.5, 0.52, 0.72, 0.3, C, 0.0, 0.9, 0.0, -1.1, 0.14, 1.04, 1.12, N, true),
    (TallyColumn, "tally-column", 0.38, 0.5, 0.6, 0.32, Le, 0.0, 0.76, -0.9, 0.3, 0.05, 1.02, 1.08, Q, true),
    (GridFocus, "grid-focus", 0.5, 0.5, 0.62, 0.22, C, 0.0, 0.85, 0.8, 0.6, 0.09, 1.05, 1.13, N, true),
    (AxisCaps, "axis-caps", 0.5, 0.72, 0.66, 0.24, C, 0.0, 0.82, 0.0, 1.2, 0.13, 1.06, 1.15, L, true),
    (StrobeSlats, "strobe-slats", 0.5, 0.5, 0.3, 0.36, C, 0.0, 0.8, 1.0, 0.0, 0.1, 1.08, 1.16, L, true),
    (OffsetPlate, "offset-plate", 0.48, 0.62, 0.4, 0.2, C, 0.0, 0.85, -0.9, -0.6, 0.09, 1.07, 1.15, L, true),
    (RadialComb, "radial-comb", 0.42, 0.4, 0.62, 0.3, C, 0.0, 0.88, -1.2, -0.4, 0.11, 1.05, 1.13, N, true),
    (BracketTarget, "bracket-target", 0.5, 0.28, 0.66, 0.24, C, 0.0, 0.85, 0.0, -0.9, 0.06, 1.04, 1.1, Q, true),
    (FlowChannel, "flow-channel", 0.32, 0.5, 0.5, 0.3, C, 0.0, 0.85, -1.0, 0.5, 0.13, 1.04, 1.12, N, true),
    (TwinChannel, "twin-channel", 0.5, 0.5, 0.4, 0.3, C, 0.0, 0.85, 0.0, 1.2, 0.14, 1.03, 1.11, N, true),
    (ReedRun, "reed-run", 0.5, 0.5, 0.3, 0.3, C, 0.0, 0.72, 0.0, 0.9, 0.1, 1.02, 1.09, Q, true),
    (TaperChannel, "taper-channel", 0.28, 0.5, 0.42, 0.3, C, 0.0, 0.82, -1.1, 0.6, 0.12, 1.05, 1.14, N, true),
    (ChainPorts, "chain-ports", 0.32, 0.5, 0.5, 0.32, C, 0.0, 0.8, -0.8, 0.7, 0.11, 1.03, 1.1, Q, true),
    (DashChannel, "dash-channel", 0.3, 0.5, 0.46, 0.3, C, 0.0, 0.84, 0.0, 1.3, 0.15, 1.04, 1.13, N, true),
    (WindowRun, "window-run", 0.28, 0.5, 0.42, 0.3, C, 0.0, 0.82, 0.0, 1.2, 0.14, 1.04, 1.12, N, true),
    (BridgeSpan, "bridge-span", 0.5, 0.5, 0.72, 0.16, C, 0.0, 0.85, 1.2, 0.0, 0.12, 1.08, 1.16, L, true),
    (BraidChannel, "braid-channel", 0.5, 0.5, 0.34, 0.3, C, 0.0, 0.8, 0.0, 1.1, 0.13, 1.06, 1.15, L, true),
    (PortLadder, "port-ladder", 0.3, 0.5, 0.46, 0.3, C, 0.0, 0.78, -0.9, 0.4, 0.09, 1.02, 1.09, Q, true),
    (ApexMass, "apex-mass", 0.5, 0.3, 0.62, 0.2, C, 0.0, 0.9, 0.0, -1.0, 0.12, 1.04, 1.13, L, true),
    (Ziggurat, "ziggurat", 0.5, 0.32, 0.5, 0.18, C, 0.0, 0.85, 0.0, -0.9, 0.1, 1.06, 1.15, L, true),
    (SlabWall, "slab-wall", 0.36, 0.5, 0.5, 0.24, C, 0.0, 0.88, 1.2, 0.0, 0.11, 1.05, 1.12, N, true),
    (Cantilever, "cantilever", 0.42, 0.42, 0.6, 0.14, C, 0.0, 0.8, -1.3, 0.0, 0.13, 1.04, 1.12, L, true),
    (PylonPair, "pylon-pair", 0.5, 0.22, 0.7, 0.12, C, 0.0, 0.75, 0.0, -0.8, 0.09, 1.08, 1.02, L, true),
    (BunkerSlit, "bunker-slit", 0.5, 0.48, 0.72, 0.2, C, 0.0, 0.86, 0.9, 0.4, 0.08, 1.06, 1.13, N, true),
    (PlinthStack, "plinth-stack", 0.5, 0.32, 0.44, 0.16, C, 0.0, 0.82, 0.0, -0.8, 0.1, 1.05, 1.13, N, true),
    (ButtressRun, "buttress-run", 0.5, 0.26, 0.7, 0.2, C, 0.0, 0.86, 0.8, -0.8, 0.12, 1.03, 1.11, L, true),
    (VoidCore, "void-core", 0.5, 0.2, 0.66, 0.18, C, 0.0, 0.84, 0.0, -1.1, 0.11, 1.07, 1.15, L, true),
    (ShearBlock, "shear-block", 0.5, 0.5, 0.56, 0.2, C, 0.0, 0.88, 1.0, 0.5, 0.12, 1.06, 1.14, N, true),
    (RidgeLine, "ridge-line", 0.5, 0.42, 0.72, 0.2, C, 0.0, 0.9, 0.0, -1.0, 0.14, 1.03, 1.12, N, true),
    (Chasm, "chasm", 0.25, 0.5, 0.38, 0.24, C, 0.0, 0.82, -1.2, 0.4, 0.1, 1.06, 1.14, L, true),
    (Overhang, "overhang", 0.44, 0.58, 0.6, 0.22, C, 0.0, 0.88, 0.0, 1.1, 0.11, 1.08, 1.02, L, true),
    (StepWell, "step-well", 0.5, 0.26, 0.66, 0.2, C, 0.0, 0.85, 0.0, -0.9, 0.09, 1.04, 1.12, N, true),
    (PierRow, "pier-row", 0.5, 0.4, 0.76, 0.14, C, 0.0, 0.82, 1.1, 0.0, 0.13, 1.03, 1.1, N, true),
    (Revetment, "revetment", 0.46, 0.3, 0.6, 0.2, C, 0.0, 0.86, -1.0, -0.6, 0.12, 1.05, 1.13, N, true),
    (TowerCrop, "tower-crop", 0.28, 0.5, 0.44, 0.24, Le, 0.0, 0.74, -0.8, 0.3, 0.06, 1.02, 1.09, Q, true),
    (Lintel, "lintel", 0.5, 0.5, 0.76, 0.16, C, 0.0, 0.9, -1.1, 0.0, 0.1, 1.02, 1.08, Q, true),
    (RubbleFan, "rubble-fan", 0.56, 0.4, 0.5, 0.22, C, 0.0, 0.84, 1.2, -0.5, 0.13, 1.07, 1.16, L, true),
    (Gnomon, "gnomon", 0.66, 0.34, 0.46, 0.2, C, 0.0, 0.78, 0.9, -0.4, 0.07, 1.03, 1.1, Q, true),
    (MonogatariCard, "monogatari-card", 0.5, 0.5, 0.78, 0.5, C, 0.0, 1.15, 0.0, 0.7, 0.03, 1.02, 1.07, Q, false),
    (MonogatariRule, "monogatari-rule", 0.5, 0.46, 0.76, 0.4, C, 0.0, 1.05, 0.6, 0.0, 0.04, 1.03, 1.09, Q, false),
    (MonogatariEdge, "monogatari-edge", 0.52, 0.5, 0.72, 0.46, Le, 0.0, 1.05, -0.8, 0.0, 0.05, 1.02, 1.08, N, false),
    (MonogatariStack, "monogatari-stack", 0.5, 0.5, 0.44, 0.62, C, 0.0, 1.0, 0.0, 0.9, 0.04, 1.05, 1.12, Q, false),
    (MonogatariFlash, "monogatari-flash", 0.5, 0.5, 0.82, 0.44, C, 0.0, 1.3, 0.0, 0.5, 0.02, 1.08, 1.01, L, false),
}

const MOTIFS: [MotifKind; 5] = [
    MotifKind::Diamonds,
    MotifKind::HatchTwin,
    MotifKind::BandCross,
    MotifKind::PosterDiamond,
    MotifKind::Doodle,
];

const TRANSITIONS: [TransitionKind; 3] = [
    TransitionKind::BlockWipe,
    TransitionKind::CameraPan,
    TransitionKind::ShapeCarry,
];

fn pick_non_repeating<T: Copy + PartialEq>(pool: &[T], key: &str, prev: Option<T>) -> T {
    let base = (hash_str(key) as usize) % pool.len();
    for i in 0..pool.len() {
        let cand = pool[(base + i) % pool.len()];
        if Some(cand) != prev {
            return cand;
        }
    }
    pool[base]
}

fn is_han(s: &str) -> bool {
    let mut chars = s.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => ('\u{4e00}'..='\u{9fff}').contains(&c) || ('\u{3400}'..='\u{4dbf}').contains(&c),
        _ => false,
    }
}

fn is_cjk_char(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c)
        || ('\u{3040}'..='\u{30ff}').contains(&c)
        || ('\u{3400}'..='\u{4dbf}').contains(&c)
        || ('\u{ac00}'..='\u{d7af}').contains(&c)
}

fn is_punct_or_space(s: &str) -> bool {
    s.chars().all(|c| {
        c.is_whitespace()
            || matches!(
                c,
                ',' | '.' | '!' | '?' | ';' | ':' | '"' | '\'' | '(' | ')' | '-' | '—'
                    | '，' | '。' | '！' | '？' | '、' | '；' | '：' | '「' | '」' | '…' | '·'
            )
    })
}

fn build_segments(line: &LyricLine) -> Vec<ProgramSegment> {
    let mut flat_chars: Vec<(String, f32, f32, bool)> = Vec::new();
    for seg in &line.segments {
        if !seg.chars.is_empty() {
            for ch in &seg.chars {
                flat_chars.push((
                    ch.ch.clone(),
                    ch.start,
                    ch.end.max(ch.start + 0.05),
                    seg.is_keyword,
                ));
            }
        } else {
            let cs: Vec<char> = seg.text.chars().collect();
            let n = cs.len().max(1) as f32;
            let dur = (seg.end - seg.start).max(0.12);
            for (i, c) in cs.into_iter().enumerate() {
                flat_chars.push((
                    c.to_string(),
                    seg.start + dur * (i as f32 / n),
                    seg.start + dur * ((i + 1) as f32 / n),
                    seg.is_keyword,
                ));
            }
        }
    }
    if flat_chars.is_empty() && !line.full_text.trim().is_empty() {
        let cs: Vec<char> = line.full_text.trim().chars().collect();
        let n = cs.len().max(1) as f32;
        let dur = (line.end - line.start).max(0.2);
        for (i, c) in cs.into_iter().enumerate() {
            flat_chars.push((
                c.to_string(),
                line.start + dur * (i as f32 / n),
                line.start + dur * ((i + 1) as f32 / n),
                false,
            ));
        }
    }

    let mut segs: Vec<ProgramSegment> = Vec::new();
    let mut offset = 0usize;
    let mut i = 0usize;
    while i < flat_chars.len() {
        let (ref ch_s, st, en, kw) = flat_chars[i];
        let c = ch_s.chars().next().unwrap_or(' ');
        if c.is_whitespace() {
            let len = ch_s.len();
            segs.push(ProgramSegment {
                text: ch_s.clone(),
                start_offset: offset,
                end_offset: offset + len,
                start_time: st,
                end_time: en,
                is_word_like: false,
                is_keyword: false,
                graphemes: vec![(ch_s.clone(), st, en)],
            });
            offset += len;
            i += 1;
            continue;
        }
        if is_cjk_char(c) {
            let len = ch_s.len();
            segs.push(ProgramSegment {
                text: ch_s.clone(),
                start_offset: offset,
                end_offset: offset + len,
                start_time: st,
                end_time: en.max(st + 0.06),
                is_word_like: true,
                is_keyword: kw,
                graphemes: vec![(ch_s.clone(), st, en)],
            });
            offset += len;
            i += 1;
        } else if c.is_alphanumeric() || c == '\'' || c == '-' {
            let start_off = offset;
            let mut text = String::new();
            let mut graphemes = Vec::new();
            let first_t = st;
            let mut last_t = en;
            let mut any_kw = kw;
            while i < flat_chars.len() {
                let (ref cc_s, cst, cen, ckw) = flat_chars[i];
                let cc = cc_s.chars().next().unwrap_or(' ');
                if cc.is_alphanumeric() || cc == '\'' || cc == '-' {
                    text.push_str(cc_s);
                    graphemes.push((cc_s.clone(), cst, cen));
                    last_t = last_t.max(cen);
                    any_kw |= ckw;
                    offset += cc_s.len();
                    i += 1;
                } else {
                    break;
                }
            }
            segs.push(ProgramSegment {
                text,
                start_offset: start_off,
                end_offset: offset,
                start_time: first_t,
                end_time: last_t.max(first_t + 0.06),
                is_word_like: true,
                is_keyword: any_kw,
                graphemes,
            });
        } else {
            let len = ch_s.len();
            // Attach punctuation to preceding non-whitespace segment (`ie` in VisualizerTempera.js).
            if let Some(prev) = segs.last_mut()
                && !prev.text.chars().all(char::is_whitespace)
            {
                prev.text.push_str(ch_s);
                prev.end_offset += len;
                prev.end_time = prev.end_time.max(en);
                prev.graphemes.push((ch_s.clone(), st, en));
            } else {
                segs.push(ProgramSegment {
                    text: ch_s.clone(),
                    start_offset: offset,
                    end_offset: offset + len,
                    start_time: st,
                    end_time: en.max(st + 0.06),
                    is_word_like: false,
                    is_keyword: false,
                    graphemes: vec![(ch_s.clone(), st, en)],
                });
            }
            offset += len;
            i += 1;
        }
    }
    segs
}

fn gap_threshold(lines: &[LyricLine]) -> f32 {
    if lines.len() < 2 {
        return 1.8;
    }
    let mut gaps: Vec<f32> = lines
        .windows(2)
        .map(|w| w[1].start - w[0].end.min(w[1].start))
        .filter(|&g| g > 0.0)
        .collect();
    if gaps.is_empty() {
        return 1.8;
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

fn split_oversized(mut lines: Vec<ProgramLine>) -> Vec<Vec<ProgramLine>> {
    let mut out = Vec::new();
    let mut guard = 0;
    while lines.len() > 6
        || (lines.len() > 1 && lines.last().unwrap().render_end_time - lines[0].start_time > 18.0)
    {
        guard += 1;
        if guard > 256 {
            break;
        }
        let mut best_idx = lines.len().saturating_sub(1).min(4);
        let mut best_gap = f32::NEG_INFINITY;
        if lines.len() > 3 {
            for i in 2..(lines.len() - 1) {
                let g = lines[i].start_time - lines[i - 1].render_end_time;
                if g > best_gap {
                    best_gap = g;
                    best_idx = i;
                }
            }
        }
        let split_at = best_idx.max(1).min(lines.len() - 1);
        let tail = lines.split_off(split_at);
        out.push(lines);
        lines = tail;
    }
    if !lines.is_empty() {
        out.push(lines);
    }
    out
}

fn classify_paragraph(lines: &[ProgramLine], idx: usize, total: usize) -> ParagraphKind {
    if lines.iter().any(|l| l.is_chorus || matches!(l.mood, ParagraphMood::Chorus)) {
        return ParagraphKind::Chorus;
    }
    if idx + 1 == total && total > 1 && lines.iter().any(|l| matches!(l.mood, ParagraphMood::Outro)) {
        return ParagraphKind::Outro;
    }
    let span = lines.last().map_or(1.0, |l| l.render_end_time) - lines.first().map_or(0.0, |l| l.start_time);
    let words: usize = lines
        .iter()
        .map(|l| l.segments.iter().filter(|s| s.is_word_like).count())
        .sum();
    let exclam: usize = lines
        .iter()
        .map(|l| {
            l.full_text
                .chars()
                .filter(|c| matches!(c, '!' | '?' | '！' | '？' | '…'))
                .count()
        })
        .sum();
    if span <= 3.5 || words <= 3 {
        ParagraphKind::Breath
    } else if exclam >= 2 || (words as f32) / span.max(1.0) > 2.5 {
        ParagraphKind::Lift
    } else {
        ParagraphKind::Verse
    }
}

fn next_flow_angle(prev: Option<f32>, seed: u32) -> f32 {
    match prev {
        None => {
            let sign = if seeded_f32(seed, 6, 71) > 0.5 { 1.0 } else { -1.0 };
            sign * FRAC_PI_2 + (seeded_f32(seed, 8, 79) - 0.5) * 0.4
        }
        Some(a) => {
            let dir = if a.sin() >= 0.0 { 1.0 } else { -1.0 };
            a + (dir * FRAC_PI_2 - a) * 0.3 + (seeded_f32(seed, 7, 73) - 0.5) * 0.5
        }
    }
}

fn make_camera(kind: ShotKind, seed: u32, flow_angle: f32) -> (CameraPose, CameraPose) {
    let jx = (seeded_f32(seed, 1, 11) - 0.5) * 0.02;
    let jy = (seeded_f32(seed, 2, 23) - 0.5) * 0.02;
    let jz = seeded_f32(seed, 3, 37) * 0.025;
    let jr = (seeded_f32(seed, 4, 51) - 0.5) * 0.012;
    let spec = kind.spec();
    let dx = flow_angle.cos() * spec.cam_travel;
    let dy = flow_angle.sin() * spec.cam_travel;
    (
        CameraPose {
            x: -dx * 0.5 + jx,
            y: -dy * 0.5 + jy,
            zoom: spec.cam_zoom_start + jz,
            rotation: jr,
        },
        CameraPose {
            x: dx * 0.5 + jx,
            y: dy * 0.5 + jy,
            zoom: spec.cam_zoom_end + jz,
            rotation: -jr,
        },
    )
}

fn make_decor(
    para_kind: ParagraphKind,
    shot_kind: ShotKind,
    key: &str,
    frag_source: &str,
    watermark_pool: &[String],
    prev_motif: Option<MotifKind>,
) -> DecorSpec {
    let seed = hash_str(key);
    let motif = pick_non_repeating(&MOTIFS, key, prev_motif);
    let mood = shot_kind.spec().mood;
    let want_frags = mood == ShotMood::Quiet
        || para_kind == ParagraphKind::Break
        || para_kind == ParagraphKind::Outro;
    let fragments = if want_frags {
        let chars: Vec<String> = frag_source
            .chars()
            .filter(|c| !c.is_whitespace() && !is_punct_or_space(&c.to_string()))
            .map(|c| c.to_string())
            .collect();
        if chars.is_empty() {
            Vec::new()
        } else {
            let count = 3 + (seeded_f32(seed, 3, 101) * 3.0).floor() as usize;
            (0..count)
                .map(|i| {
                    let ci = (seeded_f32(seed, i as i32, 13) * chars.len() as f32).floor() as usize
                        % chars.len();
                    let left = seeded_f32(seed, i as i32, 29) > 0.5;
                    let ox = 0.03 + seeded_f32(seed, i as i32, 41) * 0.13;
                    FragmentSpec {
                        ch: chars[ci].clone(),
                        x: if left { ox } else { 1.0 - ox },
                        y: 0.08 + seeded_f32(seed, i as i32, 53) * 0.84,
                        rotation: (seeded_f32(seed, i as i32, 67) - 0.5) * 0.5,
                        scale: 0.26 + seeded_f32(seed, i as i32, 71) * 0.2,
                    }
                })
                .collect()
        }
    } else {
        Vec::new()
    };

    let watermark = if mood != ShotMood::Loud
        && !watermark_pool.is_empty()
        && seeded_f32(seed, 4, 107) <= 0.62
    {
        let cands: Vec<&str> = watermark_pool
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty() && s.chars().count() <= 12)
            .collect();
        if cands.is_empty() {
            None
        } else {
            let wi =
                (seeded_f32(seed, 5, 109) * cands.len() as f32).floor() as usize % cands.len();
            Some(WatermarkSpec {
                text: cands[wi].to_owned(),
                x: 0.28 + seeded_f32(seed, 6, 113) * 0.44,
                y: 0.26 + seeded_f32(seed, 7, 127) * 0.48,
                rotation: (seeded_f32(seed, 8, 131) - 0.5) * 0.5,
                scale: 2.6 + seeded_f32(seed, 9, 137) * 1.9,
            })
        }
    } else {
        None
    };

    DecorSpec {
        motif,
        hatch_angle: (seeded_f32(seed, 1, 83) - 0.5) * FRAC_PI_2,
        cross_count: 1 + (seeded_f32(seed, 2, 89) * 3.0).floor() as usize,
        scribble_seed: hash_mix(seed, 97),
        fragments,
        watermark,
    }
}

pub fn build_program(song: &LyricSong, seed_str: &str, whole_line_lyrics: bool) -> TemperaProgram {
    let raw_lines = &song.lines;
    if raw_lines.is_empty() {
        return TemperaProgram {
            seed: seed_str.to_owned(),
            paragraphs: Vec::new(),
        };
    }

    let mut plines: Vec<ProgramLine> = Vec::with_capacity(raw_lines.len());
    for (i, line) in raw_lines.iter().enumerate() {
        let next_start = raw_lines.get(i + 1).map_or(f32::INFINITY, |l| l.start);
        let render_end = line.end.min(next_start).max(line.start);
        let is_chorus = song
            .source
            .lines
            .get(i)
            .is_some_and(|l| l.is_chorus)
            || matches!(line.mood, ParagraphMood::Chorus);
        plines.push(ProgramLine {
            source_index: i,
            start_time: line.start,
            end_time: line.end,
            render_end_time: render_end,
            full_text: line.full_text.clone(),
            is_chorus,
            mood: line.mood,
            segments: build_segments(line),
        });
    }

    let thresh = gap_threshold(raw_lines);
    let mut drafts: Vec<Vec<ProgramLine>> = Vec::new();
    let mut cur: Vec<ProgramLine> = Vec::new();
    for pl in &plines {
        if let Some(prev) = cur.last() {
            let meta_changed = prev.is_chorus != pl.is_chorus
                || prev.mood != pl.mood
                || song
                    .source
                    .lines
                    .get(prev.source_index)
                    .zip(song.source.lines.get(pl.source_index))
                    .is_some_and(|(a, b)| a.block_index != b.block_index || a.song_part != b.song_part);
            let gap = pl.start_time - prev.render_end_time;
            if meta_changed || gap >= thresh {
                drafts.extend(split_oversized(std::mem::take(&mut cur)));
            }
        }
        cur.push(pl.clone());
    }
    if !cur.is_empty() {
        drafts.extend(split_oversized(cur));
    }

    let para_count = drafts.len();
    let mut prev_kind: Option<ShotKind> = None;
    let mut prev_motif: Option<MotifKind> = None;
    let mut prev_flow: Option<f32> = None;
    let mut prev_trans: Option<TransitionKind> = None;

    let mut paragraphs: Vec<Paragraph> = Vec::with_capacity(para_count);
    let quiet_neutral_pool: Vec<ShotKind> = ShotKind::ALL
        .iter()
        .copied()
        .filter(|k| matches!(k.spec().mood, ShotMood::Quiet | ShotMood::Neutral))
        .collect();
    let neutral_loud_pool: Vec<ShotKind> = ShotKind::ALL
        .iter()
        .copied()
        .filter(|k| matches!(k.spec().mood, ShotMood::Neutral | ShotMood::Loud))
        .collect();
    let quiet_pool: Vec<ShotKind> = ShotKind::ALL
        .iter()
        .copied()
        .filter(|k| k.spec().mood == ShotMood::Quiet)
        .collect();

    for (p_idx, p_lines) in drafts.iter().enumerate() {
        let p_kind = classify_paragraph(p_lines, p_idx, para_count);
        let p_end = p_lines.last().map_or(0.0, |l| l.render_end_time);

        // Slice paragraph into shot spans (`z` in VisualizerTempera.js).
        struct Span {
            line_index: usize,
            seg_start: usize,
            seg_end: usize,
            start_time: f32,
            end_time: f32,
            lyric_end_time: f32,
        }
        let mut spans: Vec<Span> = Vec::new();
        for l in p_lines {
            let active_segs: Vec<(usize, &ProgramSegment)> = l
                .segments
                .iter()
                .enumerate()
                .filter(|(_, s)| !s.text.trim().is_empty() && !s.graphemes.is_empty())
                .collect();
            if active_segs.is_empty() {
                continue;
            }
            if whole_line_lyrics {
                let first = active_segs[0];
                let last = *active_segs.last().unwrap();
                let end_t = last.1.end_time.max(first.1.start_time + 0.2);
                spans.push(Span {
                    line_index: l.source_index,
                    seg_start: first.0,
                    seg_end: last.0 + 1,
                    start_time: first.1.start_time,
                    end_time: end_t,
                    lyric_end_time: end_t,
                });
                continue;
            }

            let mut seg_start = active_segs[0].0;
            let mut span_start = active_segs[0].1.start_time;
            let mut count = 0usize;
            for (d, &(orig_idx, seg)) in active_segs.iter().enumerate() {
                count += 1;
                let s_seed = hash_str(&format!("{seed_str}:{p_idx}:{}:{}", l.source_index, spans.len()));
                let target = 2 + (seeded_f32(s_seed, 1, 179) * 3.0).floor() as usize;
                let span_dur = seg.end_time - span_start;
                let is_last = d == active_segs.len() - 1;
                if !is_last && count < target && span_dur < 2.2 {
                    continue;
                }
                let next = active_segs.get(d + 1);
                let merge_han = !is_last
                    && span_dur < 3.2
                    && next.is_some_and(|(_, ns)| {
                        seg.is_word_like
                            && ns.is_word_like
                            && is_han(&seg.text)
                            && is_han(&ns.text)
                            && ns.start_offset == seg.end_offset
                    });
                if merge_han {
                    continue;
                }
                let end_t = seg.end_time.max(span_start + 0.2);
                spans.push(Span {
                    line_index: l.source_index,
                    seg_start,
                    seg_end: orig_idx + 1,
                    start_time: span_start,
                    end_time: end_t,
                    lyric_end_time: end_t,
                });
                if let Some(&(n_idx, n_seg)) = next {
                    seg_start = n_idx;
                    span_start = n_seg.start_time;
                    count = 0;
                }
            }
        }

        for si in 0..spans.len() {
            if let Some(next_st) = spans.get(si + 1).map(|s| s.start_time) {
                spans[si].end_time = spans[si].end_time.max(next_st).max(spans[si].start_time + 0.2);
            }
        }

        let mut shots: Vec<Shot> = Vec::with_capacity(spans.len() + 2);
        let span_count = spans.len();
        for (o, sp) in spans.into_iter().enumerate() {
            let line_ref = p_lines.iter().find(|l| l.source_index == sp.line_index);
            let slice_segs: Vec<&ProgramSegment> = line_ref
                .map(|l| l.segments[sp.seg_start..sp.seg_end].iter().collect())
                .unwrap_or_default();
            let slice_text: String = slice_segs.iter().map(|s| s.text.as_str()).collect();
            let word_count = slice_segs.iter().filter(|s| s.is_word_like).count();
            let pool: &[ShotKind] = if p_kind == ParagraphKind::Breath || (p_kind != ParagraphKind::Chorus && word_count <= 2) {
                &quiet_pool
            } else if p_kind == ParagraphKind::Chorus {
                &neutral_loud_pool
            } else {
                ShotKind::ALL
            };
            let kind = pick_non_repeating(pool, &format!("{seed_str}:{p_idx}:{o}:{slice_text}"), prev_kind);
            prev_kind = Some(kind);

            let cam_seed = hash_str(&format!("{seed_str}:{p_idx}:{o}:camera"));
            let flow_angle = next_flow_angle(prev_flow, cam_seed);
            prev_flow = Some(flow_angle);
            let (camera, camera_end) = make_camera(kind, cam_seed, flow_angle);

            let mut rest_text = String::new();
            let mut wm_pool = Vec::new();
            for l in p_lines {
                if l.source_index == sp.line_index {
                    for (idx, seg) in l.segments.iter().enumerate() {
                        if idx < sp.seg_start || idx >= sp.seg_end {
                            rest_text.push_str(&seg.text);
                            if seg.is_word_like {
                                wm_pool.push(seg.text.clone());
                            }
                        }
                    }
                } else {
                    rest_text.push_str(&l.full_text);
                    for seg in &l.segments {
                        if seg.is_word_like {
                            wm_pool.push(seg.text.clone());
                        }
                    }
                }
            }
            if rest_text.is_empty() {
                for l in &plines {
                    if l.source_index != sp.line_index {
                        rest_text.push_str(&l.full_text);
                        for seg in &l.segments {
                            if seg.is_word_like {
                                wm_pool.push(seg.text.clone());
                            }
                        }
                    }
                }
            }

            let decor = make_decor(
                p_kind,
                kind,
                &format!("{seed_str}:{p_idx}:{o}:decor"),
                &rest_text,
                &wm_pool,
                prev_motif,
            );
            prev_motif = Some(decor.motif);

            shots.push(Shot {
                id: format!("p{p_idx}-s{o}"),
                kind,
                start_time: sp.start_time,
                end_time: if o + 1 == span_count {
                    sp.end_time.max(p_end)
                } else {
                    sp.end_time
                },
                lyric_end_time: sp.lyric_end_time,
                slices: vec![ShotSlice {
                    line_index: sp.line_index,
                    segment_start: sp.seg_start,
                    segment_end: sp.seg_end,
                }],
                is_bridge: false,
                camera,
                camera_end,
                flow_angle,
                decor,
            });
        }

        // Bridge shots (`q` in VisualizerTempera.js: inter-paragraph gap >= 1.2s).
        let next_para_start = drafts.get(p_idx + 1).and_then(|d| d.first()).map(|l| l.start_time);
        if let Some(next_t) = next_para_start {
            let bridge_len = next_t - p_end;
            if bridge_len >= 1.2 {
                let b_count = ((bridge_len / 5.0).ceil() as usize).clamp(1, 3);
                let step = bridge_len / b_count as f32;
                let joined: String = p_lines.iter().map(|l| l.full_text.as_str()).collect();
                for bo in 0..b_count {
                    let b_kind = pick_non_repeating(
                        &quiet_neutral_pool,
                        &format!("{seed_str}:{p_idx}:bridge{bo}"),
                        prev_kind,
                    );
                    prev_kind = Some(b_kind);
                    let cam_seed = hash_str(&format!("{seed_str}:{p_idx}:bridge{bo}:camera"));
                    let flow_angle = next_flow_angle(prev_flow, cam_seed);
                    prev_flow = Some(flow_angle);
                    let (camera, camera_end) = make_camera(b_kind, cam_seed, flow_angle);
                    let decor = make_decor(
                        p_kind,
                        b_kind,
                        &format!("{seed_str}:{p_idx}:bridge{bo}:decor"),
                        &joined,
                        &[],
                        prev_motif,
                    );
                    prev_motif = Some(decor.motif);
                    shots.push(Shot {
                        id: format!("p{p_idx}-b{bo}"),
                        kind: b_kind,
                        start_time: p_end + step * bo as f32,
                        end_time: p_end + step * (bo + 1) as f32,
                        lyric_end_time: p_end + step * (bo + 1) as f32,
                        slices: Vec::new(),
                        is_bridge: true,
                        camera,
                        camera_end,
                        flow_angle,
                        decor,
                    });
                }
            }
        }

        let transition_out = if let Some(next_t) = next_para_start {
            let tk = pick_non_repeating(&TRANSITIONS, &format!("{seed_str}:{p_idx}:transition"), prev_trans);
            prev_trans = Some(tk);
            let gap = (next_t - p_end).max(0.0);
            let dur = (gap + 0.3).clamp(0.35, 1.0);
            let start = p_lines
                .first()
                .map_or(0.0, |l| l.start_time)
                .max(next_t - dur);
            Some(TransitionOut {
                kind: tk,
                start_time: start,
                end_time: next_t,
            })
        } else {
            None
        };

        paragraphs.push(Paragraph {
            id: format!("tempera-p{p_idx}"),
            kind: p_kind,
            start_time: p_lines[0].start_time,
            end_time: p_end,
            lines: p_lines.clone(),
            shots,
            transition_out,
        });
    }

    // Align incoming shot starts with overlapping camera-pan / shape-carry transitions.
    for i in 1..paragraphs.len() {
        let prev_end = paragraphs[i - 1].end_time;
        let prev_tr = paragraphs[i - 1].transition_out;
        if let (Some(tr), Some(first_shot)) = (prev_tr, paragraphs[i].shots.first_mut())
            && tr.kind != TransitionKind::BlockWipe
        {
            first_shot.start_time = first_shot.start_time.min(tr.start_time.max(prev_end));
        }
    }

    TemperaProgram {
        seed: seed_str.to_owned(),
        paragraphs,
    }
}

pub fn active_paragraph_index(program: &TemperaProgram, time: f32) -> usize {
    for (i, p) in program.paragraphs.iter().enumerate().rev() {
        if time >= p.start_time {
            return i;
        }
    }
    0
}

pub fn active_shot_index(paragraph: &Paragraph, time: f32) -> usize {
    for (i, s) in paragraph.shots.iter().enumerate().rev() {
        if time >= s.start_time {
            return i;
        }
    }
    0
}
