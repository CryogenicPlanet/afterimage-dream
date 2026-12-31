//! A run is not a quick walk. The body leans into it, the elbows close, and
//! both feet leave the ground between one step and the next.
use super::{Motion, Rig, model_id, smooth};
use glam::{Quat, Vec3, vec3};
use std::f32::consts::{PI, TAU};

/// Nobody strides out in a long skirt.
fn hobbled(id: usize) -> bool {
    id % 2 == 0 && model_id(id) != 2
}
/// Share of a run in somebody's gait at this speed.
fn share(id: usize, speed: f32) -> f32 {
    smooth(1.95, 2.6, speed) * if hobbled(id) { 0.4 } else { 1. }
}
/// A running stride covers this many walking ones.
pub(crate) fn stretch(id: usize, speed: f32) -> f32 {
    1. + share(id, speed) * (0.5 + 0.45 * smooth(2.7, 4.2, speed))
}
/// Part of the cycle a foot spends on the ground, and how far the body passes
/// over it at most, in lengths of the leg.
const CONTACT: f32 = 0.36;
const REACH: f32 = 0.93;
/// Where in the walk clip the left foot lands, for a woman and for a man.
const LANDS: [f32; 2] = [0.22, 0.66];

impl Rig<'_> {
    /// `cycle` is the phase of the walk clip it takes over from, `length` the
    /// ground that one cycle covers and `rise` how far the clip lifts the body.
    pub(super) fn run(&mut self, id: usize, m: &Motion, cycle: f32, length: f32, rise: f32) {
        let bank = id % 2;
        let weight = share(id, m.speed) * m.gait;
        if weight <= 0. {
            return;
        }
        let walk = self.local;
        let leg = self.rest[27].distance(self.rest[28]) + self.rest[28].distance(self.rest[29]);
        let contact = CONTACT.min(REACH * leg / length);
        // Lowest over the planted foot, highest between the two.
        let bob = (2. * TAU * (cycle - LANDS[bank] - 0.5 * contact)).cos();
        self.offset[1].y -= weight * (rise + 0.078 + 0.028 * bob);
        self.local[1] = Quat::from_rotation_x(0.07);
        self.forward(0, 5);
        let hip = self.base.inverse() * self.world[1];
        let into = hip.inverse();
        for (k, upper) in [27, 30].into_iter().enumerate() {
            let u = (cycle - LANDS[bank] - 0.5 * k as f32).rem_euclid(1.);
            let ahead = 0.35 * contact * length;
            let off = ahead - contact * length;
            let (z, lift, heel) = if u < contact {
                let end = smooth(0.45, 1., u / contact);
                (ahead - u * length, 0., 0.75 * end * end)
            } else {
                let t = (u - contact) / (1. - contact);
                // The heel comes up behind before the knee drives through.
                let kick = (PI * t.powf(0.72)).sin();
                // It leaves the ground and meets it again at the ground's own
                // speed, so it trails first and reaches too far before it lands.
                let ground = -length * (1. - contact);
                let through =
                    off + (ahead - off) * smooth(0., 1., t) + ground * t * (1. - t) * (1. - 2. * t);
                (
                    through,
                    0.31 * kick * (1. - 0.45 * t),
                    0.75 * (1. - t).powi(2) + 1.15 * kick * (1. - t) - 0.16 * smooth(0.7, 1., t),
                )
            };
            let ankle = self.rest[upper + 2];
            let ball = vec3(0.55 * ankle.x, 0., hip.w_axis.z + z + 0.13);
            let tip = Quat::from_rotation_x(heel);
            let at = ball + Vec3::Y * (lift - rise) + tip * vec3(0., ankle.y, -0.13);
            let lower = self.chain(
                upper,
                ankle - self.rest[upper + 1],
                into.transform_point3(at) - (self.rest[upper] - self.rest[1]),
                vec3(0.05 * ankle.x.signum(), 0.2, 1.),
            );
            self.local[upper + 2] = (Quat::from_mat4(&hip) * lower).inverse() * tip;

            // The other arm goes with this leg.
            let arm = [16, 6][k];
            let out = [-1., 1.][k];
            let swing = (TAU * (u - 0.04)).cos();
            let forearm = self.rest[arm + 2] - self.rest[arm + 1];
            self.chain(
                arm,
                forearm,
                vec3(
                    -0.035 * out * (1. + swing),
                    -0.20 + 0.10 * swing,
                    0.17 + 0.17 * swing,
                ),
                vec3(0.45 * out, -0.55, -1.),
            );
            self.local[arm + 2] = Quat::IDENTITY;
        }
        // Shoulders turn against the hips, and the eyes stay level.
        let twist = 0.13 * (TAU * (cycle - LANDS[bank])).cos();
        for joint in &mut self.local[2..=4] {
            *joint *= Quat::from_rotation_y(-twist / 3.) * Quat::from_rotation_x(0.05);
        }
        self.local[25] *= Quat::from_rotation_y(0.7 * twist) * Quat::from_rotation_x(-0.15);
        for (joint, before) in self.local.iter_mut().zip(walk) {
            *joint = before.slerp(*joint, weight);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{data::Resources, wardrobe::Wardrobe};

    #[test]
    fn a_runner_leaves_the_ground_and_never_slides_on_it() {
        let cast = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
        for id in [1, 2, 9, 11, 15] {
            for speed in [2.7_f32, 4.] {
                let joints = &cast.actors()[id].joints;
                let mut m = Motion {
                    speed,
                    gait: 1.,
                    pos: glam::vec2(-12., -14.),
                    ..Default::default()
                };
                let (mut last, mut aloft, mut low) = (None, 0, f32::MAX);
                const TICKS: usize = 120;
                for _ in 0..TICKS {
                    let step = speed * crate::game::DT;
                    m.pos.y += step;
                    m.travel += step / stretch(id, speed);
                    let pose = cast.sample(id, &m, 1.3, Default::default());
                    let balls = [29, 32].map(|j| {
                        let ball = joints[j].with_y(0.) + Vec3::Z * 0.13;
                        pose.bones[j].transform_point3(ball)
                    });
                    if let Some(last) = last.replace(balls) {
                        let down = |k: usize| balls[k].y < 0.012 && last[k].y < 0.012;
                        for k in (0..2).filter(|&k| down(k)) {
                            let slid = (balls[k] - last[k]).with_y(0.).length();
                            assert!(slid < 0.012, "guest {id} at {speed}: slid {slid}");
                        }
                        aloft += usize::from(!down(0) && !down(1));
                    }
                    low = low.min(balls[0].y.min(balls[1].y));
                }
                let share = aloft as f32 / TICKS as f32;
                assert!((0.15..0.55).contains(&share), "guest {id}: aloft {share}");
                assert!(low > -0.03, "guest {id}: {low} under the floor");
            }
        }
    }
}
