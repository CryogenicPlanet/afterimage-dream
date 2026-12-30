//! Trim, work surfaces and the small things left by the cast. Local +Z faces
//! the viewer, +Y is up. A bay always uses the *opening* as its input.
use super::*;
use crate::{data::Stationery, evidence::Trace};

const PATINA: Paint = Paint::new(0x233739, 0.29, 0.71, 0., 0.);
const ALABASTER: Paint = Paint::new(0xffdaa5, 0.35, 0.17, 0.6, 4.);
const CRIMSON: Paint = Paint::new(0x94263a, 0.19, 0.08, 0., 0.);
const ENAMEL: Paint = Paint::new(0xc4caab, 0.27, 0.12, 0., 0.);
const BOTTLE: Paint = Paint::new(0x124237, 0.11, 0.38, 0., 0.);

impl Hotel {
    pub(super) fn clerestory(&mut self, p: Vec3, yaw: f32, w: f32, h: f32, bays: usize) {
        let m = at(p, yaw);
        let span = w / bays as f32;
        let mut slab = |x, y, z, width, height, depth, mat| {
            self.room.put(
                Shape::Block,
                m * transform(vec3(x, y, z), vec3(width, height, depth), Quat::IDENTITY),
                mat,
            );
        };
        slab(
            0.,
            h * 0.5,
            0.,
            w,
            h,
            0.019,
            Paint::new(0x657897, 0.11, 0.36, 0., 0.).alpha(0.28),
        );
        for (y, thick, depth, paint) in [
            (0.058, 0.145, 0.472, TIMBER),
            (0.147, 0.032, 0.491, GOLD),
            (0.199, 0.069, 0.39, PATINA),
            (h - 0.551, 0.035, 0.227, BRONZE),
            (h - 0.403, 0.186, 0.3, TIMBER),
            (h - 0.278, 0.041, 0.391, GOLD),
            (h - 0.113, 0.282, 0.53, TIMBER),
        ] {
            slab(0., y, 0., w, thick, depth, paint);
        }
        for i in 0..=bays {
            let x = span * i as f32 - w * 0.5;
            slab(x, h * 0.5, 0., 0.103, h, 0.26, PATINA);
            slab(x, h * 0.5, 0.136, 0.029, h, 0.019, BRONZE);
            if i == bays {
                continue;
            }
            let center = x + span * 0.5;
            let pad = span * 0.451;
            for dx in [-pad, 0., pad] {
                slab(center + dx, h * 0.5, 0.054, 0.022, h - 0.29, 0.067, BRONZE);
            }
            slab(center, h * 0.51, 0.038, span - 0.128, 0.026, 0.047, PATINA);
        }
        for i in 0..bays {
            let x = span * (i as f32 + 0.5) - w * 0.5;
            let point = |a: f32, b: f32| m.transform_point3(vec3(x + span * 0.449 * a, b, 0.073));
            let edge = |t: f32| point(t.cos(), h - 1.31 + 0.72 * t.sin());
            for j in 0..16 {
                let t = PI * j as f32 / 16.;
                self.room.rod(edge(t), edge(t + PI / 16.), 0.023, BRONZE);
                if j % 4 == 2 {
                    self.room.rod(point(0., h - 1.34), edge(t), 0.013, BRONZE);
                }
            }
            self.room
                .oval(point(0., h - 1.34), vec3(0.064, 0.104, 0.064), ALABASTER);
        }
        // Light comes from the high windows, away from the warm pools below.
        self.lamp(
            m.transform_point3(vec3(0., h * 0.53, 0.36)),
            vec3(2.49, 2.33, 5.65),
            m.transform_vector3(vec3(0., -0.68, 0.73)),
            7.24,
            1.61,
        );
    }
    pub(super) fn dress(&mut self, d: &Dream) {
        let terrace = at(vec3(0.73, 0., -12.94), -0.36);
        let suite = at(vec3(23.395, 0., -1.75), -1.37);
        let scenario = d.mission();
        let counter = at(vec3(-13.45, 1.006, -4.908), -0.24);
        self.envelope(counter, Stationery::Receipt);
        if let Some(bag) = self.fixtures.get("suitcase.2").filter(|b| !b.hidden()) {
            let load = bag.transform.transform_point3(vec3(2.05, 0.55, 13.));
            self.traces
                .push(Trace::new("garage", "Examine the luggage", load));
        }
        self.traces.extend([
            Trace::new(
                "kitchen",
                "Read the service book",
                counter.transform_point3(Vec3::Y * 0.044),
            ),
            Trace::new(
                "suites",
                if scenario.suite_item == Stationery::Receipt {
                    "Read the receipt"
                } else {
                    "Open the letter"
                },
                suite.transform_point3(Vec3::Y * 0.051),
            ),
            Trace::new(
                "garden",
                match scenario.garden_item {
                    Stationery::Place => "Look under the veil",
                    Stationery::Print => "Turn over the print",
                    _ => "Unfold the program",
                },
                terrace.transform_point3(Vec3::Y * 0.063),
            ),
        ]);
        if scenario.clues.contains_key("toast") {
            let post = vec3(1.02, 0., -5.17);
            self.asset("microphone", 0, at(post, -0.47));
            let at = post + vec3(0., 1.02, 0.04);
            self.room.block(at, vec3(0.084, 0.135, 0.041), INK);
            self.room
                .block(at + vec3(0., 0., 0.022), vec3(0.076, 0.066, 0.012), BRONZE);
            self.room.rod(
                at + vec3(0.026, 0.035, 0.),
                at + vec3(0.039, 0.194, 0.),
                0.003,
                INK,
            );
            self.room.oval(
                at + vec3(-0.018, 0.043, 0.023),
                Vec3::splat(0.008),
                Paint::new(0xff2a24, 0.21, 0., 2., 4.),
            );
            self.traces.push(Trace::new(
                "toast",
                "Listen to the microphone",
                at + Vec3::Z * 0.128,
            ));
        }
        self.traces.retain(|t| scenario.clues.contains_key(t.room));
        self.envelope(suite, d.mission().suite_item);
        self.envelope(terrace, d.mission().garden_item);
        if d.mission().garden_item == Stationery::Place {
            self.room.put(
                Shape::Tulle,
                terrace * Mat4::from_translation(vec3(-0.261, 0.008, 0.024)),
                Paint::new(0xfff6ea, 0.21, 0.21, 0., 3.).alpha(0.48),
            );
            let m = terrace * at(vec3(0.09, 0.023, 0.06), 0.14);
            let slot = SIGNS.len() + d.answer;
            self.room.put(
                Shape::Plane,
                m * Mat4::from_scale(vec3(0.255, 1., 0.0428)),
                Paint::new(0xffffff, 0.42, 0.1, 0., 40. + slot as f32),
            );
        }
        // Two long service dressers, flush against the kitchen wall.
        for i in [-1., 1.] {
            self.service(vec3(-23.32, 0., i * 4.21 + 0.36), i > 0.);
        }
    }
    fn envelope(&mut self, m: Mat4, kind: Stationery) {
        let mut card = |x, y, z, w, d, h, rot, paint| {
            self.room.put(
                Shape::Block,
                m * transform(vec3(x, y, z), vec3(w, h, d), Quat::from_rotation_y(rot)),
                paint,
            )
        };
        card(0., 0.005, 0., 0.42, 0.272, 0.01, 0., IVORY);
        for sign in [-1., 1.] {
            card(
                sign * 0.104,
                0.011,
                -0.041,
                0.275,
                0.0019,
                0.001,
                sign * 0.719,
                BRONZE,
            );
        }
        if matches!(kind, Stationery::Receipt | Stationery::Program) {
            for i in 0..9 {
                let y = i as f32 * 0.024 - 0.088;
                card(
                    0.007,
                    0.012,
                    y,
                    if i % 3 == 0 { 0.213 } else { 0.277 },
                    0.0033,
                    0.001,
                    0.,
                    TIMBER,
                );
            }
            card(-0.048, 0.015, 0., 0.016, 0.272, 0.004, 0., CRIMSON);
        } else if kind == Stationery::Print {
            card(-0.129, 0.013, 0.064, 0.288, 0.196, 0.003, 0.21, ENAMEL);
            self.room.put(
                Shape::Plane,
                m * at(vec3(-0.129, 0.015, 0.061), 0.21) * Mat4::from_scale(vec3(0.267, 1., 0.168)),
                Paint::new(0xffffff, 0.52, 0., 0., 125.),
            );
        }
        let seal = m.transform_point3(vec3(-0.03, 0.017, 0.039));
        self.room.disc(seal, 0.032, 0.013, CRIMSON);
        self.room.disc(seal + Vec3::Y * 0.007, 0.015, 0.002, BRONZE);
        self.room
            .shade(m.transform_point3(vec3(0., 0.002, 0.)), 0.68, 0.44);
        self.lamp(
            seal + Vec3::Y * 1.2,
            vec3(1.84, 1.18, 0.59),
            Vec3::NEG_Y,
            1.77,
            0.44,
        );
    }
    fn service(&mut self, p: Vec3, drinks: bool) {
        self.block(p + Vec3::Y * 0.467, vec3(0.824, 0.934, 5.98), TIMBER);
        for (h, t, c) in [
            (0.14, 0.076, BRONZE),
            (0.895, 0.024, GOLD),
            (0.959, 0.087, ENAMEL),
            (1.92, 0.045, BRONZE),
            (2.53, 0.047, TIMBER),
            (3.32, 0.139, TIMBER),
        ] {
            let slab = h < 1.1;
            self.room.block(
                p + vec3(if slab { 0. } else { -0.238 }, h, 0.),
                vec3(if slab { 0.88 } else { 0.344 }, t, 6.06),
                c,
            );
        }
        for i in 0..=6 {
            let a = p + Vec3::Z * (i as f32 - 3.);
            self.room
                .disc(a + vec3(-0.132, 2.17, 0.), 0.024, 2.34, BRONZE);
            self.room
                .block(a + vec3(0.421, 0.507, 0.), vec3(0.014, 0.695, 0.037), GOLD);
            if i == 6 {
                continue;
            }
            let pair = a + Vec3::Z * 0.5;
            self.room.block(
                pair + vec3(0.424, 0.49, 0.),
                vec3(0.017, 0.606, 0.876),
                JADE,
            );
            for h in [0.264, 0.721] {
                self.room
                    .block(pair + vec3(0.442, h, 0.), vec3(0.026, 0.017, 0.785), BRONZE);
            }
            self.room.rod(
                pair + vec3(0.482, 0.639, -0.104),
                pair + vec3(0.482, 0.639, 0.104),
                0.013,
                GOLD,
            );
            for k in 0..2 {
                self.room.rod(
                    pair + vec3(0.482, 0.639, -0.104 + 0.208 * k as f32),
                    pair + vec3(0.429, 0.639, -0.104 + 0.208 * k as f32),
                    0.014,
                    GOLD,
                );
            }
            if i % 2 == 0 {
                self.room
                    .flowers(at(pair + Vec3::Y * 1.282, 0.), 0.215, 15, i);
                self.room.disc(pair + Vec3::Y * 1.141, 0.118, 0.277, GOLD);
            } else {
                for s in [-1., 1.] {
                    for n in 0..8 {
                        self.room.disc(
                            pair + vec3(0.046, 1.018 + n as f32 * 0.026, s * 0.207),
                            0.166,
                            0.021,
                            IVORY,
                        );
                    }
                }
            }
            for h in [1.943, 2.555] {
                for n in 0..5 {
                    let x = pair + vec3(-0.207, h, (n as f32 - 2.) * 0.171);
                    if drinks || (i + n) % 3 == 0 {
                        self.room.disc(x + Vec3::Y * 0.122, 0.062, 0.244, BOTTLE);
                        self.room
                            .oval(x + Vec3::Y * 0.242, vec3(0.062, 0.069, 0.062), BOTTLE);
                        self.room.disc(x + Vec3::Y * 0.319, 0.024, 0.137, BOTTLE);
                        self.room.disc(
                            x + Vec3::Y * 0.375,
                            0.029,
                            0.045,
                            if n % 3 == 0 { CRIMSON } else { GOLD },
                        );
                        self.room.disc(
                            x + Vec3::Y * 0.127,
                            0.063,
                            0.102,
                            if (i + n) % 3 == 0 { IVORY } else { SILK },
                        );
                    } else {
                        self.room.disc(x + Vec3::Y * 0.117, 0.074, 0.23, IVORY);
                        self.room.disc(x + Vec3::Y * 0.227, 0.076, 0.018, BRONZE);
                        self.room
                            .oval(x + Vec3::Y * 0.244, vec3(0.064, 0.027, 0.064), ENAMEL);
                    }
                }
            }
            self.room.block(
                pair + vec3(-0.081, 3.235, 0.),
                vec3(0.054, 0.042, 0.891),
                ALABASTER,
            );
            self.wash(pair + vec3(0.12, 3.12, 0.), 1.14, vec3(-0.11, -0.99, 0.));
        }
    }
}
