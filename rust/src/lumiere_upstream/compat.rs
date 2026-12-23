// Minimal compatibility shims replacing iced geometry/font types for native Android wgpu.

use super::core::{Lyrics, Theme};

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Font {
    pub weight: cosmic_text::Weight,
    pub serif: bool,
}

impl Font {
    pub const DEFAULT: Self = Self {
        weight: cosmic_text::Weight::NORMAL,
        serif: true,
    };
}

impl Default for Font {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Typography {
    pub serif: bool,
    pub bold: bool,
}

impl Typography {
    pub fn fingerprint(&self) -> u64 {
        (u64::from(self.serif) << 1) | u64::from(self.bold)
    }

    pub fn font(&self, base: Font) -> Font {
        Font { serif: self.serif,
            weight: if self.bold { cosmic_text::Weight((base.weight.0 + 100).min(900)) } else { base.weight } }
    }
}

pub struct Scene<'a> {
    pub lyrics: &'a Lyrics,
    pub time: f64,
    pub theme: &'a Theme,
    pub typography: Typography,
}
