//! Visibility cuts from folia-major's metaphorCamera.ts. Offsets are measured in
//! the rolled frame and change only at word onsets and storyboard cut points.
use glam::Vec2;

use super::program::{
    CameraLayoutRef, CameraPose, MetaphorShot, PULLBACK_STEPS, PUSHIN_STEP_SEC, PUSHIN_STEPS,
    ShotKind, WordTimingBox, glyph_at, planned_pose, word_index_at,
};

const KEEP_OUT: f32 = 0.97;
const KEEP_IN: f32 = 0.90;
const MIN_SHIFT: f32 = 0.06;
const MIN_SUNG: f32 = 0.30;

fn half_height(pose: CameraPose) -> f32 {
    pose.distance * (pose.fov.to_radians() * 0.5).tan()
}

fn shifted(mut pose: CameraPose, offset: Vec2) -> CameraPose {
    let delta = Vec2::from_angle(pose.roll).rotate(offset);
    pose.x += delta.x;
    pose.y += delta.y;
    pose
}

struct Frame {
    center: Vec2,
    extent: Vec2,
    half: Vec2,
}

impl Frame {
    fn new(pose: CameraPose, word: WordTimingBox, aspect: f32) -> Self {
        let lo = Vec2::new(word.x0, word.y0);
        let hi = Vec2::new(word.x1, word.y1);
        let axis = Vec2::from_angle(-pose.roll);
        let center = axis.rotate((lo + hi) * 0.5 - Vec2::new(pose.x, pose.y));
        // Project the box onto both screen axes without allocating four corners.
        let radius = (hi - lo) * 0.5;
        let extent = Vec2::new(axis.abs().dot(radius), axis.abs().perp().abs().dot(radius));
        Self {
            center,
            extent,
            half: Vec2::new(aspect, 1.) * half_height(pose),
        }
    }

    fn fits(&self) -> bool {
        self.extent.cmple(self.half * KEEP_IN).all()
    }

    fn correction(&self, inner: f32) -> Vec2 {
        // A word wider than the screen only needs its centre in the middle half.
        let room = Vec2::select(
            self.extent.cmpgt(self.half),
            self.half * (0.5 * inner),
            (self.half * inner - self.extent).max(Vec2::ZERO),
        );
        self.center - self.center.clamp(-room, room)
    }
}

/// Owned by one cue layout. Replay crossed checkpoints after a backwards seek
/// so that frame rate and the order of scrubbing cannot change the target.
#[derive(Default)]
pub(super) struct CameraTrack {
    key: Option<(MetaphorShot, f32, f32)>,
    order: Vec<usize>,
    times: Vec<f32>,
    next: usize,
    skip: Option<usize>,
    still: Option<CameraPose>,
    offset: Vec2,
}

impl CameraTrack {
    fn restart(&mut self, shot: &MetaphorShot, layout: &CameraLayoutRef, aspect: f32, motion: f32) {
        self.key = Some((*shot, aspect, motion));
        self.skip = if shot.kind == ShotKind::Macro {
            glyph_at(layout, shot.start).map(|g| g.word)
        } else {
            None
        };
        self.order.clear();
        self.order.extend(0..layout.words.len());
        self.order
            .sort_by(|&a, &b| layout.words[a].t0.total_cmp(&layout.words[b].t0));
        self.times.clear();
        self.times.push(shot.start);
        self.times.extend(
            layout
                .words
                .iter()
                .map(|w| w.t0)
                .filter(|&t| t > shot.start),
        );
        if shot.kind == ShotKind::Pullback {
            for i in 1..=PULLBACK_STEPS {
                self.times.push(
                    shot.start + (shot.end - shot.start) * i as f32 / (PULLBACK_STEPS + 1) as f32,
                );
            }
        } else if shot.kind == ShotKind::Pushin {
            self.times
                .push(shot.start + PUSHIN_STEPS as f32 * PUSHIN_STEP_SEC);
        }
        self.times.sort_unstable_by(f32::total_cmp);
        self.times.dedup();
        self.next = 0;
        self.still = None;
        self.offset = Vec2::ZERO;
    }

    pub(super) fn pose(
        &mut self,
        shot: &MetaphorShot,
        layout: &CameraLayoutRef,
        time: f32,
        aspect: f32,
        motion: f32,
    ) -> CameraPose {
        let base = planned_pose(shot, layout, time, aspect, motion);
        if time < shot.start || layout.words.is_empty() {
            return base;
        }
        if self.key != Some((*shot, aspect, motion))
            || (self.next > 0 && time < self.times[self.next - 1])
        {
            self.restart(shot, layout, aspect, motion);
        }
        while self.next < self.times.len() && self.times[self.next] <= time {
            self.advance(shot, layout, aspect, motion);
        }
        shifted(base, self.offset)
    }

    fn advance(&mut self, shot: &MetaphorShot, layout: &CameraLayoutRef, aspect: f32, motion: f32) {
        let at = self.times[self.next];
        self.next += 1;
        let still = planned_pose(shot, layout, at, aspect, 0.);
        if let Some(prev) = self.still.replace(still)
            && (prev.x, prev.y, prev.distance) != (still.x, still.y, still.distance)
        {
            self.offset = Vec2::ZERO;
        }
        let index = word_index_at(layout, at);
        let word = layout.words[index];
        let end = word.t1.max(word.t0 + MIN_SUNG);
        if Some(index) == self.skip || at < word.t0 || at >= end {
            return;
        }
        let now = planned_pose(shot, layout, at, aspect, motion);
        let until = self
            .times
            .get(self.next)
            .copied()
            .unwrap_or(shot.end)
            .min(end)
            .min(shot.end)
            - 0.001;
        let later = if until > at {
            planned_pose(shot, layout, until, aspect, motion)
        } else {
            now
        };
        let outside = |pose, offset| {
            Frame::new(shifted(pose, offset), word, aspect).correction(KEEP_OUT) != Vec2::ZERO
        };
        if !outside(now, self.offset) && !outside(later, self.offset) {
            return;
        }

        let mut target = word;
        if matches!(shot.kind, ShotKind::Close | ShotKind::Pushin) {
            for &i in self.order.iter().skip_while(|&&i| i != index).skip(1) {
                let next = layout.words[i];
                let grown = WordTimingBox {
                    x0: target.x0.min(next.x0),
                    y0: target.y0.min(next.y0),
                    x1: target.x1.max(next.x1),
                    y1: target.y1.max(next.y1),
                    ..target
                };
                if !Frame::new(now, grown, aspect).fits()
                    || !Frame::new(later, grown, aspect).fits()
                {
                    break;
                }
                target = grown;
            }
        }
        let mut need = Frame::new(now, target, aspect).correction(KEEP_IN);
        if outside(later, need) {
            need = Frame::new(later, word, aspect).correction(KEEP_IN);
        }
        if need.distance(self.offset) >= MIN_SHIFT * 2. * half_height(now) * aspect.min(1.) {
            self.offset = need;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::program::GlyphCameraTarget;
    use super::*;

    fn scene(kind: ShotKind) -> (MetaphorShot, CameraLayoutRef) {
        let shot = MetaphorShot {
            kind,
            start: 0.,
            end: 3.,
            roll: 0.4,
            offset_x: 0.,
            offset_y: 0.,
            invert: false,
            screen_angle: 0.,
            seed: 0.5,
        };
        let word = |x: f32, t0: f32| WordTimingBox {
            x0: x - 0.4,
            x1: x + 0.4,
            y0: -0.4,
            y1: 0.4,
            t0,
            t1: t0 + 1.,
        };
        let layout = CameraLayoutRef {
            words: vec![word(-3., 0.), word(3., 1.), word(0., 2.)],
            glyphs: vec![GlyphCameraTarget {
                x: -3.1,
                y: 0.1,
                t0: 0.,
                size: 1.,
                word: 0,
            }],
            ..CameraLayoutRef::default()
        };
        (shot, layout)
    }

    #[test]
    fn macro_holds_one_glyph_then_cuts_to_the_next_word() {
        let (shot, layout) = scene(ShotKind::Macro);
        let mut track = CameraTrack::default();
        let first = track.pose(&shot, &layout, 0.999, 1., 0.);
        assert_eq!((first.x, first.y, first.roll), (-3.1, 0.1, shot.roll));
        let next = track.pose(&shot, &layout, 1., 1., 0.);
        assert_eq!((next.x, next.y, next.roll), (3., 0., shot.roll * 0.12));
        assert!(next.distance > first.distance);
    }

    #[test]
    fn visibility_cut_survives_seek_resize_and_motion_changes() {
        let (shot, layout) = scene(ShotKind::Close);
        let mut track = CameraTrack::default();
        let mut pose = |time, aspect, motion| track.pose(&shot, &layout, time, aspect, motion);
        let before = pose(0.99, 1., 1.);
        let after = pose(1., 1., 1.);
        assert!(after.x - before.x > 4.);
        assert_eq!(
            Frame::new(after, layout.words[1], 1.).correction(KEEP_OUT),
            Vec2::ZERO
        );
        for (time, aspect, motion) in [
            (2.5, 1., 1.),
            (1.25, 1., 1.),
            (0.9, 1., 1.),
            (1.2, 1., 1.),
            (1.2, 0.55, 1.),
            (1.2, 0.55, 0.),
            (1.2, 1.8, 1.5),
        ] {
            let warm = pose(time, aspect, motion);
            let cold = CameraTrack::default().pose(&shot, &layout, time, aspect, motion);
            assert_eq!(
                (warm.x, warm.y, warm.distance, warm.roll),
                (cold.x, cold.y, cold.distance, cold.roll)
            );
        }
    }
}
