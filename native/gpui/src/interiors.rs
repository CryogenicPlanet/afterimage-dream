//! Architectural bays share their dimensions with the walkable bounds.
//! The fitted props use the same recipes as the live Architect.
use super::*;
use crate::journey::Set;
use dream_layers::SceneStyle;

const IRON: Paint = Paint::new(0x203c48, 0.39, 0.6, 0., 0.);
const SILL: Paint = Paint::new(0x56414a, 0.36, 0.16, 0., 2.);
const LIGHT: Paint = Paint::new(0xffdb92, 0.29, 0.08, 2.8, 4.);

impl Hotel {
    pub fn stage(d: &Dream, mood: &Mood, stage: &Set) -> Self {
        let Some(room) = stage.room() else {
            return Self::new(d, mood);
        };
        let mut h = Self {
            bounds: Some(room.bounds),
            seed: d.seed,
            gravity: mood.gravity,
            revision: REV.fetch_add(1, Ordering::Relaxed),
            ..Default::default()
        };
        match room.style {
            SceneStyle::Rail => h.station(),
            SceneStyle::Conservatory => h.glasshouse(),
        }
        for fixture in &room.props {
            let key = dream_scenery::KINDS
                .iter()
                .copied()
                .find(|&k| k == fixture.kind)
                .expect("checked scenery recipe");
            let p = Vec3::from_array(fixture.at);
            let mut seed = fixture.seed;
            let mut yaw = fixture.yaw.to_radians();
            if key == "mirror"
                && let Some(a) = stage.mirror
            {
                yaw = a;
            }
            if key == "cabinet" && stage.drawer && (p.x - room.places["cabinet"].at[0]).abs() < 0.01
            {
                seed = 1;
            }
            let m = at(p, yaw);
            let old = h.solids.len();
            h.asset(key, seed, m);
            if key == "clock" && p.y > 1. {
                let cap = p + Vec3::Y * dream_scenery::form(key, seed).unwrap().height;
                let vault = if room.style == SceneStyle::Rail {
                    "concourse"
                } else {
                    "greenhouse"
                };
                let roof = dream_scenery::form(vault, 0).unwrap();
                let rise = if room.style == SceneStyle::Rail {
                    4.7
                } else {
                    3.64
                };
                let crown = roof.height - rise
                    + rise
                        * (1. - (cap.x / (roof.width * 0.5 - 0.41)).powi(2))
                            .max(0.)
                            .sqrt();
                let beam = vec3(cap.x, crown - 0.22, cap.z);
                h.room.rod(cap, beam, 0.037, IRON);
                for s in [-1., 1.] {
                    h.room.rod(
                        cap + Vec3::X * (s * 0.119),
                        beam + vec3(s * 0.09, 0., 0.),
                        0.013,
                        BRONZE,
                    );
                    h.room
                        .rod(beam, beam + vec3(0.45 * s, 0.11, 0.), 0.041, IRON);
                }
                for y in [0.06, 0.45, 0.88, 0.98] {
                    h.room.disc(cap.lerp(beam, y), 0.066, 0.048, GOLD);
                }
            }
            if fixture.decorative {
                h.solids.truncate(old);
            }
            if p.y < 0.01 && !matches!(key, "rug" | "clock") {
                let form = dream_scenery::form(key, seed).unwrap();
                h.room.shade(
                    p + Vec3::Y * 0.012,
                    (form.width * 1.55).max(1.),
                    (form.depth * 1.55).max(1.),
                );
            }
            if key == "rug" {
                let f = dream_scenery::form(key, seed).unwrap();
                h.fabrics.push((p + Vec3::Y * 0.021, f.width, f.depth));
            }
        }
        for prop in &mood.props {
            h.prop(prop);
        }
        h
    }
    // Mullions, glazing bars, bronze closures and a thick dado.
    fn windows(&mut self, start: Vec3, yaw: f32, width: f32, height: f32, count: usize) {
        let m = at(start, yaw);
        let mut trim = Vec::new();
        let mut block = |x: f32, y: f32, z: f32, w: f32, h: f32, d: f32, paint| {
            self.room.put(
                Shape::Block,
                m * transform(vec3(x, y, z), vec3(w, h, d), Quat::IDENTITY),
                paint,
            );
        };
        let glass = Paint::new(0x346671, 0.17, 0.38, 0., 0.).alpha(0.16);
        block(0., 0.33, 0., width, 0.66, 0.24, SILL);
        block(0., 0.68, 0., width, 0.086, 0.32, BRONZE);
        block(
            0.,
            (height + 0.7) * 0.5,
            0.,
            width,
            height - 0.7,
            0.028,
            glass,
        );
        let step = width / count as f32;
        for i in 0..=count {
            let x = i as f32 * step - 0.5 * width;
            block(x, height * 0.5, 0., 0.087, height, 0.18, IRON);
            block(x, height * 0.5, 0.098, 0.023, height, 0.024, GOLD);
            if i != count {
                for side in [-1., 1.] {
                    let a = vec3(x + 0.5 * step, height - 1.34, 0.09);
                    let b = a + vec3(side * 0.488 * step, 0.79, 0.);
                    let span = b - a;
                    trim.push((m.transform_point3(a), m.transform_point3(a + span)));
                }
            }
        }
        for y in [height - 1.34, height - 0.55, height] {
            block(0., y, 0., width, 0.07, 0.16, IRON);
        }
        for (a, b) in trim {
            self.room.rod(a, b, 0.013, BRONZE);
        }
    }
    fn station(&mut self) {
        let floor = Paint::new(0x364456, 0.21, 0.26, 0., 1.);
        self.room
            .block(vec3(-2.55, -0.535, 0.), vec3(9.7, 1.07, 27.6), floor);
        self.room
            .block(vec3(4.39, -1.29, 0.), vec3(5.1, 0.13, 70.), INK);
        for i in -3i32..=3 {
            let z = i as f32 * 4.;
            self.room
                .asset("concourse", i.unsigned_abs() % 3, at(vec3(0., 0., z), 0.));
            self.room
                .asset("sconce", 0, at(vec3(-6.94, 2.37, z - 2.), FRAC_PI_2));
            self.light(vec3(-6.79, 2.43, z - 2.), 1.58);
            self.light(vec3(0., 8.1, z - 2.), 1.8);
            self.lamp(
                vec3(-0.53, 5.24, z),
                vec3(3.94, 5.77, 9.74),
                Vec3::NEG_Y,
                8.21,
                1.51,
            );
            self.lamp(
                vec3(2.53, 1.58, z),
                vec3(1.62, 0.74, 0.19),
                Vec3::NEG_X,
                4.7,
                0.68,
            );
        }
        self.windows(vec3(-7.16, 0., 0.), FRAC_PI_2, 28., 4.7, 21);
        // Last coach, sleepers and tactile edging. The yellow line is the edge
        // of the player capsule at the gap between platform and carriage.
        for x in [3.56, 5.03] {
            self.room
                .block(vec3(x, -1.14, 0.), vec3(0.126, 0.17, 70.), BRONZE);
        }
        for i in -49..=49 {
            self.room.block(
                vec3(4.29, -1.20, i as f32 * 0.69),
                vec3(2.56, 0.127, 0.245),
                TIMBER,
            );
        }
        for x in [1.58, 2.165, -4.38, -5.] {
            self.room
                .block(vec3(x, 0.004, 0.), vec3(0.029, 0.009, 27.6), GOLD);
        }
        for i in -27..=27 {
            let z = i as f32 * 0.49;
            self.room.block(
                vec3(1.87, 0.008, z),
                vec3(0.467, 0.021, 0.478),
                Paint::new(0xbe914c, 0.52, 0.15, 0., 0.),
            );
            for x in [1.72, 1.87, 2.02] {
                for dz in [-0.159, 0., 0.159] {
                    self.room.disc(vec3(x, 0.022, z + dz), 0.034, 0.012, BRONZE);
                }
            }
        }
        for s in [-1., 1.] {
            // Conductor's gate into the dark. Only the tracks continue past it.
            self.low_fence(vec3(-2.39, 0., s * 13.12), 9.33);
            let lamp = vec3(1.87, 0., s * 12.52);
            self.room.disc(lamp + Vec3::Y * 1.68, 0.068, 3.36, IRON);
            for y in [0.1, 0.57, 2.46, 3.31] {
                self.room.disc(lamp + Vec3::Y * y, 0.119, 0.08, BRONZE);
            }
            self.room
                .oval(lamp + Vec3::Y * 3.57, vec3(0.166, 0.25, 0.166), LIGHT);
            self.light(lamp + Vec3::Y * 3.56, 1.85);
        }
        for i in -6..=6 {
            let z = i as f32 * 5.;
            let pier = vec3(6.43, 4.55, z);
            self.room
                .rod(pier - Vec3::Y * 5.81, pier + Vec3::Y * 0.49, 0.078, IRON);
            self.room.rod(pier, pier - Vec3::X * 3.13, 0.051, IRON);
            self.room
                .rod(pier - Vec3::Y * 1.12, pier - Vec3::X * 0.96, 0.037, IRON);
            self.room
                .rod(pier + Vec3::Y * 0.45, pier - Vec3::X * 2.98, 0.019, BRONZE);
            for x in [4.08, 4.42] {
                self.room.disc(vec3(x, 4.5, z), 0.061, 0.105, BRONZE);
            }
            if i % 2 == 0 {
                self.room.disc(pier + Vec3::Y * 0.5, 0.128, 0.049, IRON);
                self.room
                    .oval(pier + Vec3::Y * 0.61, Vec3::splat(0.092), LIGHT);
            }
        }
        for x in [4.08, 4.42] {
            self.room
                .block(vec3(x, 4.46, 0.), vec3(0.027, 0.037, 60.), BRONZE);
        }
        self.hillside(1.45);
    }
    fn low_fence(&mut self, p: Vec3, width: f32) {
        for y in [0.22, 1.05] {
            self.room
                .block(p + Vec3::Y * y, vec3(width, 0.073, 0.09), BRONZE);
        }
        let n = (width / 0.17) as usize;
        for i in 0..=n {
            let q = p + Vec3::X * (width * (i as f32 / n as f32 - 0.5));
            self.room.disc(
                q + Vec3::Y * 0.54,
                if i % 8 == 0 { 0.054 } else { 0.019 },
                1.07,
                IRON,
            );
            if i % 8 == 0 {
                self.room
                    .oval(q + Vec3::Y * 1.113, Vec3::splat(0.073), GOLD);
            }
        }
    }
    pub(super) fn hillside(&mut self, drop: f32) {
        use dream_scenery::vista::{Piece, hillside};
        hillside(self.seed, drop, |part| {
            let (shape, cols, rows) = match part.piece {
                Piece::Wall { columns, floors } => (Shape::Block, columns, floors),
                Piece::Roof => (Shape::Roof, 0, 0),
                Piece::Spire => (Shape::Cone, 0, 0),
                Piece::Cornice => (Shape::Block, 0, 0),
            };
            self.room.put(
                shape,
                part.transform,
                Paint::new(part.color, cols as f32, rows as f32, part.seed, 33.),
            );
        });
    }
    fn glasshouse(&mut self) {
        self.room.block(
            vec3(0., -0.15, 0.),
            vec3(11.2, 0.3, 20.2),
            Paint::new(0x364549, 0.28, 0.16, 0., 1.),
        );
        for i in -2..=2 {
            let z = i as f32 * 4.;
            self.room.asset("greenhouse", 0, at(vec3(0., 0., z), 0.));
            for s in [-1., 1.] {
                let x = s * 4.92;
                self.room
                    .asset("sconce", 2, at(vec3(x, 2.14, z - 2.), -s * FRAC_PI_2));
                self.light(vec3(x, 2.21, z - 2.), 1.24);
            }
        }
        for s in [-1., 1.] {
            self.windows(vec3(s * 5.16, 0., 0.), -s * FRAC_PI_2, 20., 3.56, 20);
            self.windows(
                vec3(0., 0., s * 9.92),
                if s < 0. { 0. } else { PI },
                10.5,
                6.47,
                11,
            );
            self.low_fence(vec3(0., 0., s * 8.67), 9.9);
            for k in 0..10 {
                let z = -9.13 + k as f32 * 2.;
                self.room
                    .block(vec3(4.88 * s, 0.19, z), vec3(0.386, 0.38, 1.94), TIMBER);
                self.room
                    .flowers(at(vec3(4.88 * s, 0.44, z), z), 0.236, 19, 5 * k);
            }
            for x in [1.74, 1.835, 4.68] {
                self.room
                    .block(vec3(x * s, 0.006, 0.), vec3(0.027, 0.013, 18.), BRONZE);
            }
        }
        for i in 0..25 {
            let a = i as f32 / 25. * TAU;
            let x = a.sin() * (8.2 + hash(i) * 5.);
            let z = a.cos() * (14.2 + hash(i * 3) * 7.);
            self.room.asset(
                "tree",
                i as u32 % 3,
                at(vec3(x, -0.74, z), a) * Mat4::from_scale(Vec3::splat(1.61)),
            );
        }
        self.room.block(
            vec3(0., -0.86, 0.),
            vec3(65., 0.15, 65.),
            Paint::stone(0x102326),
        );
    }
}
