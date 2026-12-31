//! Arrangements of cut flowers. The blooms and leaves are shared meshes from
//! the scenery library, dyed per instance, so a garland costs one draw a kind.
use crate::geometry::{Batch, Paint, Shape, WHITE, hash, radial, rgb};
use dream_scenery::{BOW, Flora};
use glam::{Mat4, Quat, Vec3};
use std::f32::consts::{PI, TAU};

const ROSES: [u32; 8] = [
    0xefbfae, 0x8d1c36, 0xf7e4c4, 0xcb6457, 0xc793ab, 0xf3d6bb, 0xad2740, 0xf4e9da,
];
const PEONIES: [u32; 4] = [0xecb3bf, 0xf6e8d8, 0xa8304c, 0xe59aa6];
const RANUNCULI: [u32; 5] = [0xf0c497, 0xf8ecd8, 0xb93452, 0xe08d76, 0xeab7b4];
const FILLERS: [u32; 3] = [0xf3e6e2, 0xdb9fb1, 0xefe3c8];
const GREENS: [u32; 4] = [0x3c5a34, 0x4b6a3a, 0x2f4e33, 0x5a7140];

/// No two leaves on a plant share a green. A few are going over.
fn leaf_green(pick: usize) -> u32 {
    const LEAVES: [u32; 14] = [
        0x24401f, 0x2f5127, 0x3d6230, 0x54782f, 0x6f8f38, 0x2b4a38, 0x456b3f, 0x35572a, 0x5f7f35,
        0x4a6f33, 0x8ea043, 0x2a4726, 0xaf9a3b, 0x7d5b2a,
    ];
    LEAVES[(hash(pick * 5 + 1) * LEAVES.len() as f32) as usize % LEAVES.len()]
}

/// A shared mesh keeps its finish and takes this colour.
fn dyed(hex: u32, shade: f32) -> Paint {
    let [r, g, b, _] = rgb(hex);
    Paint([r * shade, g * shade, b * shade, 1.], WHITE.1)
}

/// Stand `up` on `axis`, turned about it by `turn`.
fn facing(p: Vec3, axis: Vec3, turn: f32, size: f32) -> Mat4 {
    Mat4::from_scale_rotation_translation(
        Vec3::splat(size),
        Quat::from_rotation_arc(Vec3::Y, axis) * Quat::from_rotation_y(turn),
        p,
    )
}

/// Grow +Z along `axis` with the upper face toward `up`.
fn growing(p: Vec3, axis: Vec3, up: Vec3, size: f32) -> Mat4 {
    let z = axis.normalize();
    let x = up.cross(z).normalize_or(z.any_orthonormal_vector());
    let [x, y, z] = [x, z.cross(x), z].map(|v| (v * size).extend(0.));
    Mat4::from_cols(x, y, z, p.extend(1.))
}

struct Bloom {
    kind: Flora,
    hex: u32,
    green: u32,
    shade: f32,
    radius: f32,
}
impl Bloom {
    /// A flower of about the given radius. Each kind keeps its own size.
    fn pick(radius: f32, pick: usize) -> Self {
        let [kind, colour, tone, age] = [0, 1, 2, 3].map(|i| hash(pick * 4 + i));
        let choose = |list: &[u32]| list[(colour * list.len() as f32) as usize % list.len()];
        let stage = |n: f32| (age * n) as u8;
        let (kind, hex, size) = if kind < 0.54 {
            (Flora::Rose(stage(4.)), choose(&ROSES), 1.)
        } else if kind < 0.68 {
            (Flora::Peony(stage(3.)), choose(&PEONIES), 1.12)
        } else if kind < 0.9 {
            (Flora::Ranunculus(stage(2.)), choose(&RANUNCULI), 0.84)
        } else {
            (Flora::Waxflower, choose(&FILLERS), 1.3)
        };
        Self {
            kind,
            hex,
            green: GREENS[pick % 4],
            shade: 0.93 + 0.07 * age,
            radius: radius * size * (0.86 + 0.28 * tone),
        }
    }

    /// Space it keeps from its neighbours. Heads push past a loose sprig.
    fn room(&self) -> f32 {
        self.radius * if self.sprig() { 0. } else { 0.85 }
    }

    /// Filler grows out from between the heads on its own thin stems.
    fn sprig(&self) -> bool {
        self.kind == Flora::Waxflower
    }
}

impl Batch {
    fn plant(&mut self, kind: Flora, m: Mat4, hex: u32, shade: f32) {
        self.put(Shape::Flora(kind), m, dyed(hex, shade));
    }

    /// An open flower with its sepals.
    fn bloom(&mut self, seat: Mat4, bloom: &Bloom) {
        let m = seat * Mat4::from_scale(Vec3::splat(bloom.radius));
        self.plant(bloom.kind, m, bloom.hex, bloom.shade);
        if matches!(bloom.kind, Flora::Rose(3) | Flora::Peony(2)) {
            self.plant(Flora::Stamens, m, 0xe3a53c, 1.);
        }
        self.plant(Flora::Calyx, m, bloom.green, 1.);
    }

    /// Mixed foliage growing from `p` along `axis`.
    fn sprig(&mut self, p: Vec3, axis: Vec3, up: Vec3, size: f32, pick: usize) {
        let (kind, hex) = match pick % 7 {
            0 | 3 | 5 => (Flora::RoseLeaf, leaf_green(pick)),
            1 | 4 => (Flora::Eucalyptus, [0x7e9184, 0x6d8478][pick % 2]),
            2 => (Flora::Fern, 0x4a6b33),
            _ => (Flora::Ivy, 0x3a5a37),
        };
        let m = growing(p, axis, up, size);
        self.plant(kind, m, hex, 0.8 + 0.3 * hash(pick + 77));
    }

    /// A loose dome of flowers opening along +Y from the frame's origin.
    pub fn flowers(&mut self, base: Mat4, r: f32, count: usize, seed: usize) {
        let pick = |i: usize| seed * 131 + i * 17;
        let size = r * (1.02 / (count as f32).sqrt() + 0.035);
        let mut heads: Vec<(Vec3, Bloom)> = (0..count)
            .map(|i| {
                let a = i as f32 * 2.39996 + seed as f32;
                let h = 0.08 + 0.88 * (i as f32 / count as f32);
                let jitter = radial(hash(pick(i)) * TAU) * 0.24;
                let out = radial(a) * (1. - h * h).sqrt() + Vec3::Y * h + jitter;
                (out.normalize(), Bloom::pick(size, pick(i) + 7))
            })
            .collect();
        // Heads crowd against each other. They never pass through.
        for _ in 0..12 {
            for i in 1..count {
                for j in 0..i {
                    let gap = heads[i].0 - heads[j].0;
                    let need = (heads[i].1.room() + heads[j].1.room()) / r;
                    let push = gap.normalize_or(Vec3::X) * (0.5 * (need - gap.length()).max(0.));
                    heads[i].0 = (heads[i].0 + push).normalize();
                    heads[j].0 = (heads[j].0 - push).normalize();
                }
            }
        }
        for (i, (out, bloom)) in heads.iter().enumerate() {
            let a = i as f32 * 2.39996 + seed as f32;
            let h = 0.08 + 0.88 * (i as f32 / count as f32);
            let depth = 0.9 + 0.17 * hash(pick(i) + 3) - 0.5 * size / r;
            let seat = facing(*out * (r * depth), *out, hash(pick(i) + 5) * TAU, 1.);
            self.bloom(base * seat, bloom);
            // Greenery fills the gap toward the next bloom and frames the edge.
            let gap = radial(a + 1.19) * (1. - h * h).sqrt() + Vec3::Y * (h - 0.12);
            let gap = gap.normalize();
            let lean = gap + radial(a + 2.6 * hash(pick(i) + 9)) * 0.55;
            let foot = base.transform_point3(gap * (r * 0.52));
            self.sprig(
                foot,
                base.transform_vector3(lean),
                base.transform_vector3(Vec3::Y + gap),
                r * (0.36 + 0.2 * hash(pick(i) + 11)),
                pick(i) + 13,
            );
        }
    }

    /// The bride's flowers. `base` has the stems along +Y and faces +Z.
    pub fn bouquet(&mut self, base: Mat4, time: f32) {
        self.flowers(
            base * Mat4::from_translation(Vec3::Y * 0.126),
            0.137,
            49,
            21,
        );
        let size = Vec3::splat(0.2);
        let bound = base * Mat4::from_scale(size);
        self.plant(Flora::Handle, bound, 0xffffff, 1.);
        // The bow turns with the wrist. Its ends keep hanging straight down,
        // and swing a little in the draught of the hall.
        let front = base.transform_vector3(Vec3::Z);
        let yaw = Quat::from_rotation_y(front.x.atan2(front.z));
        for (i, lean) in [0.07, -0.05].into_iter().enumerate() {
            let beat = time * 1.7 + 2.3 * i as f32;
            let swing = Quat::from_rotation_z(lean + 0.035 * beat.sin())
                * Quat::from_rotation_x(-0.05 + 0.03 * (0.8 * beat).cos());
            let knot = bound.transform_point3(BOW);
            let m = Mat4::from_scale_rotation_translation(size, yaw * swing, knot);
            self.plant(Flora::Tail(i as u8), m, 0xffffff, 1.);
        }
    }

    /// A rosebud, a little filler and one leaf, pinned with the stem down.
    pub fn boutonniere(&mut self, pin: Mat4, seed: usize) {
        let tilt = pin * Mat4::from_rotation_x(0.62) * Mat4::from_rotation_z(-0.3);
        let bud = tilt * Mat4::from_scale(Vec3::splat(0.021));
        self.plant(Flora::Rose(1), bud, ROSES[[1, 2][seed % 2]], 1.);
        self.plant(Flora::Calyx, bud, GREENS[0], 1.);
        for (turn, size) in [(-0.5, 0.019), (0.7, 0.016)] {
            let m = tilt * Mat4::from_rotation_z(turn) * Mat4::from_scale(Vec3::splat(size));
            self.plant(Flora::Waxflower, m, FILLERS[0], 1.);
        }
        self.sprig(
            tilt.transform_point3(Vec3::Y * -0.018),
            tilt.transform_vector3(Vec3::new(0.5, 1., -0.25)),
            tilt.transform_vector3(Vec3::Z),
            0.035,
            0,
        );
    }

    /// A rope of flowers on greenery. `path` gives a point at 0 to 1 and the
    /// direction away from whatever the rope hangs on.
    pub fn garland(
        &mut self,
        path: impl Fn(f32) -> (Vec3, Vec3),
        r: f32,
        blooms: usize,
        seed: usize,
    ) {
        let pick = |i: usize| seed * 977 + i * 23;
        let along = |t: f32| (path((t + 0.01).min(1.)).0 - path((t - 0.01).max(0.)).0).normalize();
        let mut heads: Vec<(Vec3, Vec3, Bloom)> = (0..blooms)
            .map(|i| {
                let n = pick(i);
                let t = (i as f32 + hash(n)) / blooms as f32;
                let (p, out) = path(t);
                // Sweep round the exposed side so neighbours never line up.
                let turn = ((i as f32 * 0.618_034).fract() - 0.5) * 2.7;
                let side = Quat::from_axis_angle(along(t), turn) * out;
                let aim = (side + along(t) * (hash(n + 1) - 0.5) * 0.7).normalize();
                let bloom = Bloom::pick(r * (0.42 + 0.26 * hash(n + 2)), n + 4);
                let depth = if bloom.sprig() { 0.25 } else { 0.62 };
                (p + side * (r * depth), aim, bloom)
            })
            .collect();
        // Only near neighbours on the rope can touch.
        for _ in 0..8 {
            for i in 1..blooms {
                for j in i.saturating_sub(6)..i {
                    let gap = heads[i].0 - heads[j].0;
                    let need = heads[i].2.room() + heads[j].2.room();
                    if heads[i].2.sprig() || heads[j].2.sprig() {
                        continue;
                    }
                    let push = gap.normalize_or(Vec3::X) * (0.3 * (need - gap.length()).max(0.));
                    heads[i].0 += push;
                    heads[j].0 -= push;
                }
            }
        }
        for (i, (seat, aim, bloom)) in heads.iter().enumerate() {
            let n = pick(i);
            let t = (i as f32 + hash(n)) / blooms as f32;
            let (p, out) = path(t);
            let along = along(t);
            self.bloom(facing(*seat, *aim, hash(n + 3) * TAU, 1.), bloom);
            for k in 0..2 {
                let turn = ((i as f32 * 1.236 + k as f32 * 0.47).fract() - 0.5) * 3.2;
                let away = Quat::from_axis_angle(along, turn) * out;
                let flow = if k == 0 { along } else { -along };
                self.sprig(
                    p + away * (r * 0.3) + along * ((hash(n + 5 + k) - 0.5) * r),
                    flow + away * (0.35 + 0.6 * hash(n + 7 + k)),
                    away,
                    r * (0.62 + 0.36 * hash(n + 9 + k)),
                    n + 11 + k,
                );
            }
        }
    }

    /// A planted bed that fills a vessel. `base` stands on its soil.
    pub fn planting(&mut self, base: Mat4, r: f32, seed: usize) {
        let n = |i: usize| hash(seed * 613 + i);
        let at = |a: f32, reach: f32, y: f32| {
            base.transform_point3(radial(a) * (reach * r) + Vec3::Y * y)
        };
        let turned = |v: Vec3| base.transform_vector3(v);
        let theme = seed % 4;
        let (main, accent) = [
            (ROSES[seed / 4 % 8], ROSES[2]),
            (PEONIES[seed / 4 % 4], ROSES[7]),
            (RANUNCULI[seed / 4 % 5], RANUNCULI[1]),
            (ROSES[7], ROSES[4]),
        ][theme];
        let count = 24;
        let mut heads: Vec<(Vec3, Vec3, Bloom)> = (0..count)
            .map(|i| {
                let a = i as f32 * 2.39996 + n(i) * 0.7;
                let reach = ((i as f32 + 0.4) / count as f32).sqrt();
                let out = radial(a);
                let y = 0.33 - 0.22 * reach * reach + 0.1 * (n(i + 40) - 0.4);
                let aim =
                    (out * (0.15 + 0.85 * reach) + Vec3::Y * (0.4 + 0.7 * n(i + 80))).normalize();
                let mut bloom = Bloom::pick(0.049, seed * 71 + i * 13);
                bloom.kind = match (theme, i % 6) {
                    (_, 5) => Flora::Waxflower,
                    (1, 0 | 3) => Flora::Peony((n(i + 120) * 3.) as u8),
                    (2, _) => Flora::Ranunculus((n(i + 120) * 2.) as u8),
                    _ => Flora::Rose((n(i + 120) * 4.) as u8),
                };
                bloom.hex = if i % 4 == 3 { accent } else { main };
                bloom.shade = 0.86 + 0.14 * n(i + 160);
                if matches!(bloom.kind, Flora::Peony(_)) {
                    bloom.radius *= 1.3;
                }
                (out * (reach * r * 1.02) + Vec3::Y * y, aim, bloom)
            })
            .collect();
        for _ in 0..8 {
            for i in 1..count {
                for j in 0..i {
                    let gap = heads[i].0 - heads[j].0;
                    let need = heads[i].2.room() + heads[j].2.room();
                    let push = gap.normalize_or(Vec3::X) * (0.4 * (need - gap.length()).max(0.));
                    heads[i].0 += push;
                    heads[j].0 -= push;
                }
            }
        }
        let stalk = Paint::new(0x3b5230, 0.6, 0., 0., 0.);
        for (i, (p, aim, bloom)) in heads.iter().enumerate() {
            let head = base.transform_point3(*p);
            let aim = turned(*aim);
            self.bloom(facing(head, aim, n(i + 200) * TAU, 1.), bloom);
            let neck = head - aim * (bloom.radius * 0.8);
            let foot = base.transform_point3(*p * Vec3::new(0.5, 0., 0.5));
            let knee = foot.lerp(neck, 0.55) + aim * -0.02;
            self.rod(foot, knee, 0.0034, stalk);
            self.rod(knee, neck, 0.0028, stalk);
        }
        for i in 0..72 {
            let a = i as f32 * 2.39996 + 1.;
            let reach = (i as f32 / 72.).sqrt();
            let lift = n(i + 300);
            let lean =
                radial(a) * (0.3 + 1.1 * reach * n(i + 240)) + Vec3::Y * (1.15 - 0.6 * reach);
            let p = at(a, 0.82 * reach, 0.02 + 0.17 * lift * (1.3 - reach));
            let kind = match (theme, i % 9) {
                (_, 4) => Flora::Fern,
                (3, 0 | 6) => Flora::Eucalyptus,
                _ => Flora::RoseLeaf,
            };
            let hex = if kind == Flora::Eucalyptus {
                0x7e9184
            } else {
                leaf_green(seed * 7 + i)
            };
            let size = 0.1 + 0.085 * n(i + 360);
            let face = radial(a + 2.4 * (n(i + 380) - 0.5)) + Vec3::Y;
            let m = growing(p, turned(lean), turned(face), size);
            // Little light reaches the leaves inside the plant.
            let deep = 0.34 + 0.8 * (lift + 0.5 * reach).min(1.);
            self.plant(kind, m, hex, deep * (0.8 + 0.4 * n(i + 420)));
        }
        // Ivy and fern spill over the rim, grass and lavender fill the edge.
        for i in 0..20 {
            let a = i as f32 * TAU / 20. + 0.25 * n(i + 480);
            let grow = 0.75 + 0.5 * n(i + 500);
            match (i + seed) % 5 {
                0 | 3 => {
                    // Over the lip first, then its own weight takes it down.
                    let out = radial(a);
                    let hang = radial(a + 1.6 * (n(i + 520) - 0.5)) * 0.42 - Vec3::Y * 0.8;
                    let m = growing(at(a, 1.13, 0.05), turned(hang), turned(out), 0.27 * grow);
                    self.plant(
                        Flora::Ivy,
                        m,
                        leaf_green(seed + i * 3),
                        0.6 + 0.4 * n(i + 540),
                    );
                }
                1 if theme != 1 => {
                    let m = base
                        * Mat4::from_translation(radial(a) * (0.72 * r))
                        * Mat4::from_rotation_y(a)
                        * Mat4::from_rotation_x(0.3)
                        * Mat4::from_scale(Vec3::splat(0.3 * grow));
                    self.plant(Flora::Lavender, m, 0xffffff, 0.8 + 0.2 * n(i + 580));
                }
                _ => {
                    let m = base
                        * Mat4::from_translation(radial(a) * (0.84 * r))
                        * Mat4::from_rotation_y(a)
                        * Mat4::from_rotation_x(0.26)
                        * Mat4::from_scale(Vec3::splat(0.2 * grow));
                    let kind = Flora::Grass(((i + seed) % 3) as u8);
                    self.plant(kind, m, [0x5d7a37, 0x6f8440, 0x4c6b35][i % 3], 0.9);
                }
            }
        }
        for i in 0..5 {
            let p = at(n(i + 560) * TAU, 0.55 + 0.35 * n(i + 570), 0.02);
            self.fallen_petal(p, 0.021, seed * 5 + i);
        }
    }

    /// Wisteria on a support. `path` runs from the ground to the growing tip
    /// and gives the direction away from the support.
    pub fn climber(&mut self, path: impl Fn(f32) -> (Vec3, Vec3), length: f32, seed: usize) {
        let n = |i: usize| hash(seed * 719 + i);
        let bark = Paint::new(0x4b3d30, 0.92, 0., 0., 0.);
        // Two stems wind round each other, as old wisteria does.
        let steps = (length / 0.11) as usize;
        for strand in 0..2 {
            let stem = |t: f32| {
                let (p, out) = path(t);
                let along = (path((t + 0.004).min(1.)).0 - path((t - 0.004).max(0.)).0).normalize();
                let turn = t * length * 3.1 + strand as f32 * PI;
                let aside = Quat::from_axis_angle(along, turn) * out;
                p + aside * (0.021 * (1.15 - t))
            };
            for i in 0..steps {
                let t = i as f32 / steps as f32;
                let next = (i as f32 + 1.12) / steps as f32;
                self.rod(stem(t), stem(next.min(1.)), 0.021 * (1.1 - t), bark);
            }
        }
        let leaves = (length * 34.) as usize;
        for i in 0..leaves {
            // The lower stem is bare wood.
            let t = 0.1 + 0.9 * ((i as f32 + n(i)) / leaves as f32).powf(0.72);
            let (p, out) = path(t);
            let aim =
                (out + radial(n(i + 900) * TAU) * 0.9 - Vec3::Y * (0.7 * n(i + 1300))).normalize();
            let size = 0.12 + 0.1 * n(i + 1700);
            let m = growing(p + out * 0.02, aim, out * 0.6 + Vec3::Y, size);
            let shade = 0.5 + 0.7 * n(i + 2100);
            self.plant(Flora::RoseLeaf, m, leaf_green(seed + i), shade);
        }
        let clusters = (length * 6.) as usize;
        for i in 0..clusters {
            let t = 0.36 + 0.64 * (i as f32 + n(i + 2500)) / clusters as f32;
            let (p, out) = path(t);
            let m = Mat4::from_translation(p + out * 0.05 - Vec3::Y * 0.03)
                * Mat4::from_rotation_y(n(i + 2700) * TAU)
                * Mat4::from_rotation_x(0.16 * (n(i + 2900) - 0.5))
                * Mat4::from_scale(Vec3::splat(0.2 + 0.2 * n(i + 3100)));
            let hex = [0xb09ad8, 0xc3b2e4, 0x9c84cc][i % 3];
            self.plant(Flora::Wisteria, m, hex, 0.85 + 0.15 * n(i + 3300));
        }
    }

    /// Petals and dead leaves the wind left on the paving between two radii.
    pub fn litter(&mut self, floor: Vec3, inner: f32, outer: f32, count: usize, seed: usize) {
        for i in 0..count {
            let n = |k: usize| hash(seed * 389 + i * 7 + k);
            let p = floor + radial(n(0) * TAU) * (inner + (outer - inner) * n(1) * n(2));
            if i % 3 == 0 {
                self.fallen_petal(p, 0.021, seed + i);
                continue;
            }
            let m = Mat4::from_translation(p)
                * Mat4::from_rotation_y(n(3) * TAU)
                * Mat4::from_scale(Vec3::splat(0.026 + 0.026 * n(4)));
            let hex = [0x6b4a26, 0x7d5a2c, 0x54351f, 0x7a4424, 0x6a6a34][(n(5) * 5.) as usize % 5];
            self.plant(Flora::DryLeaf(i as u8 % 4), m, hex, 0.75 + 0.4 * n(6));
        }
    }

    /// The shade under a petal that may lift off the floor. See `adrift` in
    /// flora.wgsl, which finds the two by their common place.
    pub fn petal_shade(&mut self, p: Vec3) {
        let m = Mat4::from_translation(p) * Mat4::from_scale(Vec3::splat(0.034));
        let paint = Paint([1., 1., 1., 0.99], WHITE.1);
        self.put(Shape::Flora(Flora::Shade), m, paint);
    }

    /// One dropped petal lying on a surface.
    pub fn fallen_petal(&mut self, p: Vec3, size: f32, pick: usize) {
        let m = Mat4::from_translation(p)
            * Mat4::from_rotation_y(hash(pick) * TAU)
            * Mat4::from_scale(Vec3::splat(size * (0.8 + 0.4 * hash(pick + 1))));
        let hex = ROSES[pick % ROSES.len()];
        self.plant(Flora::Fallen((pick % 5) as u8), m, hex, 0.95);
    }
}
