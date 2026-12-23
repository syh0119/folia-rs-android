//! Runtime defaults from Folia's nebbia/tuning.ts and NebbiaSettingsPanel.tsx.
//! Preserve the upstream member order: the seeded layout picker indexes into it.

pub(super) struct Values {
    pub behind: &'static str,
    pub jellies: f32,
    pub jelly_size: f32,
    pub bubbles: f32,
    pub show_spot: bool,
    pub show_buildings: bool,
    pub show_lights: bool,
    pub show_cars: bool,
    pub show_road: bool,
    pub rain: &'static str,
    pub stroke_width: f32,
    pub write_speed: f32,
    pub jitter: f32,
    pub warp: f32,
    pub doodle: f32,
    pub mist: f32,
    pub hold: f32,
    pub refog: f32,
    pub credits: bool,
    pub appear: &'static [(&'static str, bool)],
    pub fade: &'static [(&'static str, bool)],
    pub layouts: &'static [(&'static str, bool)],
    pub bus_speed: f32,
    pub neon: f32,
    pub bump: f32,
    pub spot: f32,
    pub spot_x: f32,
    pub glass: &'static str,
    pub rain_hit: f32,
    pub rain_big: f32,
    pub dew: f32,
    pub dew_size: f32,
    pub dew_glint: f32,
    pub snow: f32,
    pub snow_size: f32,
    pub snow_melt: f32,
}

impl Default for Values {
    fn default() -> Self {
        Self {
            behind: "night",
            jellies: 16.0,
            jelly_size: 1.0,
            bubbles: 0.6,
            show_spot: true,
            show_buildings: true,
            show_lights: true,
            show_cars: true,
            show_road: true,
            rain: "slant",
            stroke_width: 0.09,
            write_speed: 1.0,
            jitter: 0.6,
            warp: 0.6,
            doodle: 0.3,
            mist: 0.75,
            hold: 1.2,
            refog: 4.0,
            credits: true,
            appear: &[("write", true), ("fade", true), ("breath", false)],
            fade: &[("fog", true), ("fingers", false)],
            layouts: &[
                ("ribbon", true),
                ("lines2", true),
                ("lines3", true),
                ("cross", true),
                ("pillar", true),
                ("header", true),
                ("badge", true),
                ("columns", true),
                ("orbit", true),
            ],
            bus_speed: 1.0,
            neon: 1.0,
            bump: 1.0,
            spot: 0.5,
            spot_x: 0.8,
            glass: "rain",
            rain_hit: 1.0,
            rain_big: 1.0,
            dew: 1.0,
            dew_size: 1.0,
            dew_glint: 1.0,
            snow: 1.0,
            snow_size: 1.0,
            snow_melt: 1.0,
        }
    }
}

impl Values {
    /// Window shader mask: four scenery bits followed by the rain mode.
    /// The spotlight has its own intensity uniform.
    pub fn scenery(&self) -> u32 {
        let rain = match self.rain {
            _ if self.glass == "snow" && self.behind != "aquarium" => 0,
            "off" => 0,
            "straight" => 16,
            _ => 48,
        };
        rain | u32::from(self.show_buildings)
            | (u32::from(self.show_lights) << 1)
            | (u32::from(self.show_cars) << 2)
            | (u32::from(self.show_road) << 3)
    }
}
