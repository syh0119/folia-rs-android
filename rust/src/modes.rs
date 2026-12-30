//! Stable JNI ids for the native lyric visualizers.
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
    Still = 4 => "still",
    Partita = 5 => "partita",
    Tilt = 6 => "tilt",
    Cadenza = 7 => "cadenza",
    Claddagh = 8 => "claddagh",
    Monet = 9 => "monet",
    Tempera = 10 => "tempera",
    Hanabi = 11 => "hanabi",
    Machi = 12 => "machi",
    Metaphor = 13 => "metaphor",
    Cappella = 14 => "cappella",
    Fume = 15 => "fume",
    Pendolo = 16 => "pendolo",
    Miro = 17 => "miro",
    Diorama = 18 => "diorama",
    Tune = 19 => "tune",
}

impl VisualMode {
    pub fn uses_migrated_fonts(self) -> bool {
        !matches!(self, Self::Sonnet | Self::Lumiere | Self::Classic | Self::Nebbia)
    }
}

/// The Android host sends this exact opaque pixel while fetching artwork.
/// Straight and premultiplied RGBA coincide at alpha 255.
pub(crate) fn is_host_cover_placeholder(rgba: &[u8], width: u32, height: u32) -> bool {
    width == 1 && height == 1 && rgba == [31, 29, 46, 255]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MotionOptions {
    pub intensity: i32,
    pub font_scale: f32,
    pub motion: f32,
    pub ca: f32,
    pub decor: f32,
    // Preserve all host controls, even for styles using their own art direction.
    #[allow(dead_code)]
    pub translation: bool,
    #[allow(dead_code)]
    pub daylight: bool,
    #[allow(dead_code)]
    pub serif: bool,
    #[allow(dead_code)]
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
