//! The garden terrace: planters, the railing round it and the pergola.
use super::*;
use dream_scenery::ironwork::{PANEL, RAIL};

/// Everything here that takes time to grow, forge or drop.
pub(super) const RECIPES: [(&str, u32); 9] = [
    ("planter", 0),
    ("planter", 1),
    ("planter", 2),
    ("planter", 3),
    ("planter", 4),
    ("railing", 0),
    ("lantern", 0),
    ("pergola", 0),
    ("tulle", 0),
];

impl Hotel {
    pub(super) fn planters(&mut self) {
        for (j, x) in [-21., -15., -9., -4., 4., 9., 15., 21.]
            .into_iter()
            .enumerate()
        {
            let p = vec3(x, 0., -15.9);
            self.fixture("planter", p, Access::Movable, |h| {
                h.asset("planter", (j % 5) as u32, at(p, x));
                h.room.planting(at(p + Vec3::Y * 0.66, x), 0.4, j * 5 + 3);
                h.room.litter(p, 0.42, 1.05, 26, j);
            });
        }
    }

    /// A run of forged panels with a lantern on every fourth post.
    pub(super) fn railing(&mut self, a: Vec2, b: Vec2) {
        let span = (a - b).abs();
        let mid = (a + b) * 0.5;
        self.solid(mid.x, mid.y, span.x + 0.14, 1.08, span.y + 0.14);
        let count = (a.distance(b) / PANEL).ceil();
        let step = (b - a) / count;
        let turn = Quat::from_rotation_y((-step.y).atan2(step.x));
        let fit = vec3(step.length() / PANEL, 1., 1.);
        for k in 0..count as usize {
            let post = a + step * k as f32;
            let panel = transform(xz(post + step * 0.5, 0.), fit, turn);
            self.asset("railing", 0, panel);
            if k % 4 == 0 {
                self.asset("lantern", 0, at(xz(post, RAIL), 0.));
                self.light(xz(post, 1.24), 0.85);
            }
            // The wind sweeps leaves against the bottom bar. They lie deep in a
            // few places and leave others bare.
            let inward = vec2(-step.y, step.x).normalize() * 0.13;
            let pick = k * 13 + a.x as usize;
            for i in 0..1 + (6. * hash(pick).powi(2)) as usize {
                let drift = xz(post + step * hash(pick + 3 * i + 1) + inward, 0.);
                self.room.litter(drift, 0., 0.26, 4, (k + 97 * i) * 11 + 7);
            }
        }
    }

    pub(super) fn pergola(&mut self, center: Vec3) {
        self.asset("pergola", 0, Mat4::from_translation(center));
        // Wisteria climbs the two columns by the doors and meets above them.
        for (s, seed) in [(-1., 3), (1., 8)] {
            let foot = center + vec3(3. * s, 0., 2.6);
            let path = |t: f32| {
                let up = (t / 0.56).min(1.);
                let turn = up * 9.5 + s;
                if t < 0.56 {
                    let out = radial(turn);
                    let r = 0.088 + 0.09 * (-22. * up).exp();
                    return (foot + out * r + Vec3::Y * (3.92 * up), out);
                }
                let along = (t - 0.56) / 0.44;
                let sway = vec3(0., (along * 19.).sin() * 0.05, 0.07 * (along * 13.).cos());
                let p = foot + vec3(-s * 3.1 * along, 4., 0.) + sway;
                (
                    p,
                    (Vec3::Z * (along * 13.).cos() - Vec3::Y * 0.3).normalize(),
                )
            };
            self.room.climber(path, 7., seed);
            self.room.litter(foot, 0.12, 0.8, 16, seed);
        }
    }
}
