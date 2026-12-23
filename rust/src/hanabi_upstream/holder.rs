//! The reference has a separate, counter-rotated holder for each shot beneath the
//! rising world. Our renderer batches by material instead, so flatten that transform
//! into just the primitives emitted by the corresponding shot, before the shared view.
use super::{fireworks::SpriteInstance, geom::TriVertex, typography::HanabiGlyphInstance};

#[derive(Clone, Copy)]
pub(super) struct ShotHolder {
    pivot: [f32; 2],
    angle: f32,
    sin: f32,
    cos: f32,
}

impl ShotHolder {
    pub(super) fn new(w: f32, h: f32, world_y: f32, shot_spin: f32) -> Self {
        let angle = -shot_spin;
        let (sin, cos) = angle.sin_cos();
        Self {
            pivot: [w * 0.5, h * 0.5 + world_y],
            angle,
            sin,
            cos,
        }
    }

    pub(super) fn risen(mut self, rise: f32) -> Self {
        self.pivot[1] += rise;
        self
    }

    fn point(self, p: [f32; 2]) -> [f32; 2] {
        let x = p[0] - self.pivot[0];
        let y = p[1] - self.pivot[1];
        [
            self.pivot[0] + self.cos * x - self.sin * y,
            self.pivot[1] + self.sin * x + self.cos * y,
        ]
    }

    pub(super) fn flatten(
        self,
        verts: &mut [TriVertex],
        sprites: &mut [SpriteInstance],
        glyphs: &mut [HanabiGlyphInstance],
    ) {
        if self.angle == 0.0 {
            return;
        }
        for v in verts {
            v.pos = self.point(v.pos);
        }
        for s in sprites {
            s.center_px = self.point(s.center_px);
            s.rot_tile[0] += self.angle;
        }
        for g in glyphs {
            let old = g.center_px;
            g.center_px = self.point(old);
            // Keep the reveal mask in the unrotated shot basis. The shader evaluates
            // clipping before the holder rotation (but after the glyph's own animation).
            for (i, previous) in old.into_iter().enumerate() {
                let delta = g.center_px[i] - previous;
                g.clip_min[i] += delta;
                g.clip_max[i] += delta;
            }
            g.rot_skew_scale[2] = self.cos;
            g.rot_skew_scale[3] = self.sin;
        }
    }
}

/// Flatten world -> camera -> paragraph transition about the viewport centre.
/// The camera composition is intentionally independent of the audio detector.
pub(super) fn paragraph_view(
    w: u32,
    h: u32,
    camera: super::program::CameraFrame,
    spin: f32,
    pose: super::program::TransitionPose,
    turn: f32,
) -> super::gpu::ViewUniforms {
    let rot = pose.rotation * turn;
    let (s, c) = rot.sin_cos();
    let x = pose.scale * (c * camera.dx - s * camera.dy);
    let y = pose.scale * (s * camera.dx + c * camera.dy) + pose.y * h as f32;
    super::gpu::ViewUniforms::from_xform(
        w,
        h,
        x,
        y,
        camera.scale * pose.scale,
        camera.rotation + spin + rot,
        1.0,
    )
}

#[cfg(test)]
mod tests {
    use super::super::program::{CameraFrame, TransitionPose};
    use super::*;
    use bytemuck::Zeroable;
    use std::f32::consts::FRAC_PI_2;

    fn close(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-4, "{a} != {b}");
    }
    fn point(a: [f32; 2], b: [f32; 2]) {
        close(a[0], b[0]);
        close(a[1], b[1]);
    }
    fn camera() -> CameraFrame {
        CameraFrame {
            dx: 0.0,
            dy: 0.0,
            rotation: 0.0,
            scale: 1.0,
        }
    }

    #[test]
    fn inverse_holder_rotates_primitives_about_the_risen_shot_not_the_screen_or_text_anchor() {
        let holder = ShotHolder::new(200.0, 100.0, 90.0, FRAC_PI_2).risen(-20.0);
        let src = [110.0, 124.0]; // (+10,+4) from this shot's pivot (100,120)
        let mut tris = [TriVertex {
            pos: src,
            color: [1.0; 4],
        }];
        let mut sprites = [SpriteInstance::zeroed()];
        sprites[0].center_px = src;
        sprites[0].rot_tile[0] = 0.25;
        let mut glyphs = [HanabiGlyphInstance::zeroed()];
        let g = &mut glyphs[0];
        g.center_px = src;
        g.rot_skew_scale = [0.3, 0.1, 1.0, 0.0];
        g.clip_min = [107.0, 123.0];
        g.clip_max = [115.0, 127.0];
        holder.flatten(&mut tris, &mut sprites, &mut glyphs);
        point(tris[0].pos, [104.0, 110.0]);
        point(sprites[0].center_px, tris[0].pos);
        close(sprites[0].rot_tile[0], 0.25 - FRAC_PI_2);
        let g = &glyphs[0];
        point(g.center_px, tris[0].pos);
        close(g.rot_skew_scale[0], 0.3);
        point([g.rot_skew_scale[2], g.rot_skew_scale[3]], [0.0, -1.0]);
        // The original rectangular mask relative to the glyph centre is unchanged;
        // the GPU rotates the visible geometry, not the clip test's axes.
        point(
            [
                g.clip_min[0] - g.center_px[0],
                g.clip_min[1] - g.center_px[1],
            ],
            [-3.0, -1.0],
        );
        point(
            [
                g.clip_max[0] - g.center_px[0],
                g.clip_max[1] - g.center_px[1],
            ],
            [5.0, 3.0],
        );
    }

    #[test]
    fn at_shot_midpoint_world_and_holder_cancel_at_any_spin_amount() {
        for amount in [0.0, 0.4, 1.0, 1.7] {
            let scheduled = FRAC_PI_2 * amount;
            let holder = ShotHolder::new(200.0, 100.0, 24.0, scheduled).risen(-24.0);
            let view = paragraph_view(
                200,
                100,
                camera(),
                scheduled,
                TransitionPose::default(),
                -amount,
            );
            let p = holder.point([144.0, 59.0]);
            let [x, y] = [p[0] - 100.0, p[1] - 50.0];
            let [_, c, s, _] = view.cam_xform;
            point([100.0 + c * x - s * y, 50.0 + s * x + c * y], [144.0, 59.0]);
        }
    }

    #[test]
    fn transition_follows_song_direction_and_keeps_camera_offset_in_parent_axes() {
        let cam = CameraFrame {
            dx: 4.0,
            dy: 1.0,
            ..camera()
        };
        let pose = TransitionPose {
            y: 0.25,
            rotation: FRAC_PI_2,
            scale: 2.0,
            ..Default::default()
        };
        let v = paragraph_view(200, 100, cam, 0.0, pose, -1.0);
        // Camera (4,1) -> transition (2,-8+25). No outer beat transform.
        point(v.cam_offset, [2.0, 17.0]);
        point([v.cam_xform[1], v.cam_xform[2]], [0.0, -1.0]);
        close(v.cam_xform[0], 2.0);
    }

    #[test]
    fn retiming_only_a_word_invalidates_the_cached_program() {
        use crate::lyrics::build_song_from_lrc;
        let song = |word_start: u32| {
            let data=r#"{"lines":[{"x":"A B","t":1000,"d":2000,"w":[{"t":1000,"d":100,"x":"A "},{"t":START,"d":180,"x":"B"}]}],"wordTimed":true}"#.replace("START",&word_start.to_string());
            build_song_from_lrc(&data, 5000).unwrap()
        };
        let a = song(1400);
        let b = song(1950);
        assert_eq!(a.lines[0].full_text, b.lines[0].full_text);
        close(a.lines[0].start, b.lines[0].start);
        close(a.lines[0].end, b.lines[0].end);
        assert_ne!(
            a.source.lines[0].words.last().unwrap().start,
            b.source.lines[0].words.last().unwrap().start
        );
        assert_ne!(
            super::super::UpstreamHanabiEngine::song_fingerprint(&a),
            super::super::UpstreamHanabiEngine::song_fingerprint(&b)
        );
    }
}
