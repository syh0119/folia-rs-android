// Lumiere tuning defaults matching Techuouo520/Folia-rust `DEFAULT_LUMIERE_TUNING`.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tuning {
    pub light_intensity: f32,
    pub audio_response: f32,
    pub fog_density: f32,
    pub dark_field: f32,
    pub mote_amount: f32,
    pub bloom: f32,
    pub text_bloom: f32,
    pub unlit_opacity: f32,
    pub window_neighbors: u8,
    pub decay: f32,
    pub echo: f32,
    pub fog_octaves: f32,
    pub line_art: bool,
    pub front_bokeh: bool,
    pub trails: bool,
    pub hide_trails: bool,
    pub seamless: bool,
    pub overlay_frame: bool,
    pub text_only: bool,
    pub keyword_colors: bool,
    pub theme_icons: bool,
    pub theme_color_mix: f32,
    pub render_quality: Quality,
}

// Android defaults to Full. Keep the upstream scale and octave presets together.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    Full,
    Balanced,
    Low,
}

impl Tuning {
    pub const DEFAULT: Tuning = Tuning {
        light_intensity: 1.0,
        audio_response: 1.0,
        fog_density: 1.0,
        dark_field: 0.75,
        mote_amount: 0.72,
        bloom: 1.0,
        text_bloom: 1.0,
        unlit_opacity: 0.22,
        window_neighbors: 2,
        decay: 1.0,
        echo: 1.0,
        fog_octaves: 5.0,
        line_art: true,
        front_bokeh: false,
        trails: true,
        hide_trails: false,
        seamless: false,
        overlay_frame: true,
        text_only: false,
        keyword_colors: true,
        theme_icons: true,
        theme_color_mix: 0.3,
        render_quality: Quality::Full,
    };

    pub fn octaves(self) -> f32 {
        let cap = match self.render_quality {
            Quality::Full => 6.0,
            Quality::Balanced => 4.0,
            Quality::Low => 3.0,
        };
        self.fog_octaves.clamp(2.0, cap)
    }

    pub fn graphics_scale(self) -> f32 {
        match self.render_quality {
            Quality::Full => 1.0,
            Quality::Balanced => 0.7,
            Quality::Low => 0.5,
        }
    }

    pub fn mote_scale(self) -> f32 {
        match self.render_quality {
            Quality::Low => 0.6,
            Quality::Full | Quality::Balanced => 1.0,
        }
    }
}
