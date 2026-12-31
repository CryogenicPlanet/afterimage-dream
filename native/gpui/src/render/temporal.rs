//! Sub-pixel camera movement and the last camera, for temporal anti-aliasing.
use glam::{Mat4, Vec2, Vec3, vec3};

/// One full cycle of sample positions. A still picture settles within two.
/// Each 8-frame half is an orthogonal Latin hypercube that averages to zero.
pub const CYCLE: u32 = 16;

const STRATA: [[f32; 2]; CYCLE as usize] = [
    [-1. / 16., -1. / 16.],
    [3. / 16., 5. / 16.],
    [-5. / 16., 3. / 16.],
    [5. / 16., -5. / 16.],
    [-3. / 16., 7. / 16.],
    [7. / 16., 1. / 16.],
    [-7. / 16., -3. / 16.],
    [1. / 16., -7. / 16.],
    [1. / 16., -1. / 16.],
    [-5. / 16., 5. / 16.],
    [5. / 16., 7. / 16.],
    [-1. / 16., -5. / 16.],
    [-3. / 16., 1. / 16.],
    [7. / 16., -3. / 16.],
    [-7. / 16., -7. / 16.],
    [3. / 16., 3. / 16.],
];

struct Past {
    vp: Mat4,
    eye: Vec3,
    forward: Vec3,
    world: (u32, u32, u32),
}
#[derive(Default)]
pub(super) struct Temporal {
    last: Option<Past>,
    index: u32,
    run: u32,
}
pub(super) struct Sample {
    /// Offset of this frame's camera, in clip units.
    pub jitter: Vec2,
    /// The last frame's projection, or this one after a cut.
    pub before: Mat4,
    /// Least weight of the new frame. One discards the history.
    pub fresh: f32,
    pub index: u32,
    /// How far the eye moved since the last frame.
    pub travelled: f32,
}

impl Temporal {
    pub fn reset(&mut self) {
        self.last = None;
        self.run = 0;
    }

    /// `world` names the room, its seed, and discrete lighting/geometry cut flags.
    /// A photograph is not `live`, and neither reads nor leaves a history.
    pub fn advance(
        &mut self,
        vp: Mat4,
        eye: Vec3,
        forward: Vec3,
        world: (u32, u32, u32),
        live: bool,
        size: (u32, u32),
    ) -> Sample {
        let past = self.last.take().filter(|p| {
            live && p.world == world
                && p.eye.distance_squared(eye) < 1.
                && p.forward.dot(forward) > 0.5
        });
        self.run = if past.is_some() { self.run + 1 } else { 0 };
        self.index = self.index.wrapping_add(1);
        let [jx, jy] = STRATA[(self.index.wrapping_sub(1) % CYCLE) as usize];
        let jitter = Vec2::new(jx, jy) * 2.
            / Vec2::new(size.0.max(1) as f32, size.1.max(1) as f32);
        let travelled = past.as_ref().map_or(0., |p| p.eye.distance(eye));
        let before = past.map_or(vp, |p| p.vp);
        if live {
            self.last = Some(Past {
                vp,
                eye,
                forward,
                world,
            });
        }
        Sample {
            jitter,
            before,
            fresh: 1. / (self.run + 1) as f32,
            index: self.index,
            travelled,
        }
    }
}

pub(super) fn shifted(vp: Mat4, by: Vec2) -> Mat4 {
    // Clip x and y move by a multiple of w, in front of the projection.
    let mut m = Mat4::IDENTITY;
    m.w_axis = vec3(by.x, by.y, 0.).extend(1.);
    m * vp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_cover_the_pixel_evenly_and_a_cut_drops_the_history() {
        let mut t = Temporal::default();
        let mut mean = Vec2::ZERO;
        let mut half = Vec2::ZERO;
        for n in 0..CYCLE {
            let s = t.advance(
                Mat4::IDENTITY,
                Vec3::ZERO,
                Vec3::NEG_Z,
                (0, 1, 0),
                true,
                (200, 100),
            );
            let px = s.jitter * Vec2::new(100., 50.);
            assert!(px.abs().max_element() <= 0.5);
            assert_eq!(s.fresh, 1. / (n + 1) as f32);
            mean += px / CYCLE as f32;
            half += px / 8.;
            if n % 8 == 7 {
                assert!(half.length() < 1e-6, "half {half}");
                half = Vec2::ZERO;
            }
        }
        assert!(mean.length() < 1e-6, "{mean}");
        for (eye, forward, world, live) in [
            (Vec3::X * 2., Vec3::NEG_Z, (0, 1, 0), true),
            (Vec3::X * 2., Vec3::Z, (0, 1, 0), true),
            (Vec3::X * 2., Vec3::Z, (3, 1, 0), true),
            (Vec3::X * 2., Vec3::Z, (3, 1, 1), true),
            (Vec3::X * 2., Vec3::Z, (3, 1, 1), false),
            (Vec3::X * 2., Vec3::Z, (3, 1, 1), true),
        ] {
            let s = t.advance(Mat4::IDENTITY, eye, forward, world, live, (200, 100));
            assert_eq!(s.fresh, 1.);
        }
        // Small turn keeps history; explicit reset discards it.
        let turned = Vec3::new(0.3, 0., 1.).normalize();
        let s = t.advance(
            Mat4::IDENTITY,
            Vec3::X * 2.,
            turned,
            (3, 1, 1),
            true,
            (200, 100),
        );
        assert_eq!(s.fresh, 0.5);
        t.reset();
        let after_reset = t.advance(
            Mat4::IDENTITY,
            Vec3::X * 2.,
            turned,
            (3, 1, 1),
            true,
            (0, 0),
        );
        assert_eq!(after_reset.fresh, 1.);
        assert!(after_reset.jitter.is_finite());
    }

    #[test]
    fn a_shift_moves_every_depth_by_the_same_fraction_of_the_screen() {
        let vp = Mat4::perspective_rh(1., 1.6, 0.05, 90.);
        let by = Vec2::new(0.01, -0.02);
        for p in [vec3(0.2, 0.1, -1.), vec3(3., -2., -40.)] {
            let (a, b) = (vp * p.extend(1.), shifted(vp, by) * p.extend(1.));
            let moved = (b.truncate() / b.w - a.truncate() / a.w).truncate();
            assert!((moved - by).length() < 1e-5);
        }
    }
}
