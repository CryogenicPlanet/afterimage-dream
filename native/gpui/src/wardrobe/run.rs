//! A walk played fast is not a run. Lengthen the steps of the walk, throw the
//! heels up behind, bend the elbows, lean into it, and leave the ground
//! between one foot and the next.
use super::{Motion, Rig, model_id, smooth};
use glam::{Quat, Vec3};

impl Motion {
    /// From a walk (0) to a full run (1). Nobody strides out in a long skirt.
    fn haste(&self, id: usize) -> f32 {
        let hobbled = id % 2 == 0 && model_id(id) != 2;
        let most = if hobbled { 0.4 } else { 1. };
        most * self.gait * smooth(1.95, 2.60, self.speed)
    }
    /// Count ground covered towards the next step. A run takes fewer steps.
    pub(crate) fn stride_on(&mut self, id: usize, distance: f32) {
        self.travel += distance / (1. + 0.55 * self.haste(id));
    }
}

impl Rig<'_> {
    pub(super) fn run(&mut self, id: usize, m: &Motion, floor: f32) {
        let haste = m.haste(id);
        if haste < 0.002 {
            return;
        }
        let more = |q: Quat, by: f32| Quat::IDENTITY.slerp(q, 1. + by * haste);
        let mut swing = [0.; 2];
        for (k, hip) in [27, 30].into_iter().enumerate() {
            self.local[hip] = Quat::from_rotation_x(-0.10 * haste) * more(self.local[hip], 0.50);
            self.local[hip + 1] = more(self.local[hip + 1], 0.75);
            let thigh = self.local[hip] * Vec3::NEG_Y;
            swing[k] = thigh.z.atan2(-thigh.y);
        }
        // Each arm answers the leg on the other side.
        for (upper, leg) in [(6, swing[1]), (16, swing[0])] {
            self.local[upper] = Quat::from_rotation_x(-0.85 * leg * haste) * self.local[upper];
            let along = (self.rest[upper + 1] - self.rest[upper]).normalize();
            let fore = (self.rest[upper + 2] - self.rest[upper + 1]).normalize();
            let bent = (self.local[upper + 1] * fore).angle_between(along);
            let hinge = along.cross(Vec3::Z).normalize();
            let close = Quat::from_axis_angle(hinge, (1.50 - bent).max(0.) * haste);
            self.local[upper + 1] = close * self.local[upper + 1];
        }
        for (joint, lean) in [
            (1, 0.06),
            (2, 0.05),
            (3, 0.05),
            (4, 0.05),
            (25, -0.07),
            (26, -0.08),
        ] {
            self.local[joint] *= Quat::from_rotation_x(lean * haste);
        }
        self.forward(0, 2);
        self.forward(27, 33);
        let ankle = |j: usize| self.world[j].w_axis.y - floor - self.rest[j].y;
        let clear = ankle(29).min(ankle(32)).clamp(-0.08, 0.12);
        let flight = 0.045 * smooth(0.55, 1.10, (swing[0] - swing[1]).abs());
        self.base.w_axis.y += haste * (flight - clear);
    }
}
