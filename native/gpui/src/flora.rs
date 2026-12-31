//! Arrangements of cut flowers. The blooms and leaves are shared meshes from
//! the scenery library, dyed per instance, so a garland costs one draw a kind.
use crate::geometry::{Batch, Paint, Shape, WHITE, hash, radial, rgb};
use dream_scenery::Flora;
use glam::{Mat4, Quat, Vec3};
use std::f32::consts::TAU;

const ROSES: [u32; 8] = [
    0xefbfae, 0x8d1c36, 0xf7e4c4, 0xcb6457, 0xc793ab, 0xf3d6bb, 0xad2740, 0xf4e9da,
];
const PEONIES: [u32; 4] = [0xecb3bf, 0xf6e8d8, 0xa8304c, 0xe59aa6];
const RANUNCULI: [u32; 5] = [0xf0c497, 0xf8ecd8, 0xb93452, 0xe08d76, 0xeab7b4];
const FILLERS: [u32; 3] = [0xf3e6e2, 0xdb9fb1, 0xefe3c8];
const GREENS: [u32; 4] = [0x3c5a34, 0x4b6a3a, 0x2f4e33, 0x5a7140];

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

    /// Foliage growing from `p` along `axis`.
    fn sprig(&mut self, p: Vec3, axis: Vec3, up: Vec3, size: f32, pick: usize) {
        let z = axis.normalize();
        let x = up.cross(z).normalize_or(z.any_orthonormal_vector());
        let turn = Mat4::from_cols(
            (x * size).extend(0.),
            (z.cross(x) * size).extend(0.),
            (z * size).extend(0.),
            p.extend(1.),
        );
        let (kind, hex) = match pick % 7 {
            0 | 3 | 5 => (Flora::RoseLeaf, GREENS[pick % 4]),
            1 | 4 => (Flora::Eucalyptus, [0x7e9184, 0x6d8478][pick % 2]),
            2 => (Flora::Fern, 0x4a6b33),
            _ => (Flora::Ivy, 0x3a5a37),
        };
        self.plant(kind, turn, hex, 0.8 + 0.3 * hash(pick + 77));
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

    /// One dropped petal lying on a surface.
    pub fn fallen_petal(&mut self, p: Vec3, size: f32, pick: usize) {
        let m = Mat4::from_translation(p)
            * Mat4::from_rotation_y(hash(pick) * TAU)
            * Mat4::from_scale(Vec3::splat(size * (0.8 + 0.4 * hash(pick + 1))));
        let hex = ROSES[pick % ROSES.len()];
        self.plant(Flora::Fallen((pick % 5) as u8), m, hex, 0.95);
    }
}
