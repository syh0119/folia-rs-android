//! Stable JNI ids for verified 1:1 upstream lyric visualizers only.
//! Player selection resolves by serialized FoliaLyricStyle wire name; any style
//! not listed here returns None (-1 over JNI) and falls back to WebView.
macro_rules! modes {
    ($($variant:ident = $id:literal => $name:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[repr(i32)]
        pub enum VisualMode { $($variant = $id),+ }

        impl VisualMode {
            pub fn from_i32(value: i32) -> Self {
                match value { $($id => Self::$variant,)+ _ => Self::Lumiere }
            }
            pub fn named(name: &str) -> Option<Self> {
                match name { $($name => Some(Self::$variant),)+ _ => None }
            }
            #[cfg(test)]
            pub const ALL: &'static [(Self, &'static str)] = &[$((Self::$variant,$name)),+];
        }
    };
}
modes! {
    Sonnet = 0 => "sonnet",
    Lumiere = 1 => "lumiere",
    Classic = 2 => "classic",
    Nebbia = 3 => "nebbia",
}

#[derive(Clone, Copy, Debug)]
pub struct MotionOptions {
    pub intensity: i32,
    pub font_scale: f32,
    pub motion: f32,
    pub ca: f32,
    pub decor: f32,
    pub translation: bool,
    pub daylight: bool,
    pub serif: bool,
    pub bold: bool,
}

impl Default for MotionOptions {
    fn default() -> Self {
        Self {
            intensity: 1,
            font_scale: 1.0,
            motion: 1.0,
            ca: 1.0,
            decor: 1.0,
            translation: true,
            daylight: false,
            serif: false,
            bold: true,
        }
    }
}
