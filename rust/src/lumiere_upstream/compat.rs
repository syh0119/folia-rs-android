// Minimal compatibility shims replacing iced geometry/font types for native Android wgpu.

use super::core::{AudioFrame, Lyrics, Theme};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

impl Size {
    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rectangle<T = f32> {
    pub x: T,
    pub y: T,
    pub width: T,
    pub height: T,
}

pub mod font {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub enum Weight {
        Thin,
        ExtraLight,
        Light,
        #[default]
        Normal,
        Medium,
        Semibold,
        Bold,
        ExtraBold,
        Black,
    }

    impl Weight {
        pub fn to_cosmic(self) -> cosmic_text::Weight {
            match self {
                Self::Thin => cosmic_text::Weight::THIN,
                Self::ExtraLight => cosmic_text::Weight::EXTRA_LIGHT,
                Self::Light => cosmic_text::Weight::LIGHT,
                Self::Normal => cosmic_text::Weight::NORMAL,
                Self::Medium => cosmic_text::Weight::MEDIUM,
                Self::Semibold => cosmic_text::Weight::SEMIBOLD,
                Self::Bold => cosmic_text::Weight::BOLD,
                Self::ExtraBold => cosmic_text::Weight::EXTRA_BOLD,
                Self::Black => cosmic_text::Weight::BLACK,
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Font {
    pub weight: font::Weight,
    pub serif: bool,
}

impl Font {
    pub const DEFAULT: Self = Self {
        weight: font::Weight::Normal,
        serif: true,
    };
}

impl Default for Font {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Typography;

impl Typography {
    pub fn fingerprint(&self) -> u64 {
        0x5011_E701
    }

    pub fn font(&self, base: Font) -> Font {
        base
    }
}

pub struct Scene<'a> {
    pub lyrics: &'a Lyrics,
    pub time: f64,
    pub seed: &'a str,
    pub theme: &'a Theme,
    pub audio: AudioFrame,
    pub typography: Typography,
    pub static_mode: bool,
}

#[inline]
pub fn release_source(_view: &wgpu::TextureView) {}
