//! A mitred, two-sided looking glass. Each front is made from two castings.
//! The opposite face reuses the same ornament and the same optical bevel.
use super::*;
use crate::geometry::{Instance, Paint, Shape};
use dream_scenery::{Asset, Part, Vertex};

const INK: Paint = Paint::new(0x291821, 0.2, 0.27, 0., 86.);
const GILT: Paint = Paint::new(0xebb06b, 0.22, 0.87, 0.02, 86.);
const BRONZE: Paint = Paint::new(0x955031, 0.32, 0.72, 0., 86.);
const SILVER: Paint = Paint::new(0xffecd0, 0.19, 0.92, 0.04, 86.);
const CRYSTAL: Paint = Paint::new(0xffdda1, 0.13, 0.24, 1., 86.);
const RUBY: Paint = Paint::new(0xaa1134, 0.12, 0.33, 0.75, 86.);

#[derive(Default)]
struct Relief(Asset);
impl Relief {
    fn surface(
        &mut self,
        paint: Paint,
        m: usize,
        n: usize,
        sample: impl Fn(f32, f32) -> (Vec3, Vec3),
    ) {
        let k = self
            .0
            .parts
            .iter()
            .position(|p| p.color == paint.0)
            .unwrap_or_else(|| {
                self.0.parts.push(Part {
                    material: if paint.1[2] > 0.5 { "crystal" } else { "gilt" }.into(),
                    color: paint.0,
                    roughness: paint.1[0],
                    metal: paint.1[1],
                    emission: paint.1[2],
                    vertices: vec![],
                    indices: vec![],
                });
                self.0.parts.len() - 1
            });
        let part = &mut self.0.parts[k];
        for i in 0..=m {
            for j in 0..=n {
                let u = i as f32 / m as f32;
                let v = j as f32 / n as f32;
                let (p, normal) = sample(u, v);
                let a = part.vertices.len() as u32;
                part.vertices.push(Vertex {
                    position: p.into(),
                    normal: normal.into(),
                    uv: [u, v],
                });
                if i < m && j < n {
                    let b = a + n as u32 + 1;
                    part.indices.extend([a, a + 1, b, a + 1, b + 1, b]);
                }
            }
        }
    }
    // A sculpted ridge on a planar stem, tapered at the tips for the leaves.
    fn chase(
        &mut self,
        paint: Paint,
        z: f32,
        r: f32,
        steps: usize,
        curve: impl Fn(f32) -> (Vec2, f32),
    ) {
        self.surface(paint, steps, 4, |t, v| {
            let (p, width) = curve(t);
            let axis = (curve(t + 0.001).0 - curve(t - 0.001).0)
                .perp()
                .normalize_or_zero();
            let (s, c) = ((v - 0.5) * PI).sin_cos();
            let normal = (axis * s).extend(c.max(0.001)).normalize();
            (
                p.extend(z) + normal * vec3(1., 1., 0.75) * r * width,
                normal,
            )
        });
    }
    fn leaf(&mut self, paint: Paint, base: Vec2, tip: Vec2, bow: f32, z: f32, r: f32) {
        let bend = (tip - base).perp().normalize() * bow;
        self.chase(paint, z, r, 8, |t| {
            let k = (PI * t).sin();
            (base.lerp(tip, t) + bend * k, k * (1.3 - 0.6 * t))
        });
    }
    fn jewel(&mut self, center: Vec2, size: Vec2, z: f32, paint: Paint) {
        // The crest spans two mirrored halves, meeting on the centreline.
        let arc = if center.x == 0. { PI } else { TAU };
        let radial = |t: f32| Vec2::from_angle(arc * t - PI * 0.5);
        let thick = size.x.min(0.016);
        let (sides, rings) = if thick < 0.015 { (10, 3) } else { (24, 6) };
        let bead = |t: f32| (center + radial(t) * size, 1.);
        if thick > 0.01 {
            self.chase(BRONZE, z - 0.006, 0.011, 32, bead);
            self.chase(SILVER, z + 0.002, 0.002, 32, |t| {
                (center + radial(t) * (size + 0.007), 1.)
            });
        }
        self.chase(GILT, z, thick * 0.38, sides, bead);
        self.surface(paint, sides, rings, |t, v| {
            let (s, c) = (v * PI * 0.5).sin_cos();
            let extent = (size * 0.92).extend(thick);
            let n = (radial(t) * s).extend(c);
            (center.extend(z) + n * extent, (n / extent).normalize())
        });
    }
    // The same hand-carved acanthus motif runs along both the posts and rail.
    fn vine(&mut self, origin: Vec2, along: Vec2, length: f32) {
        let across = along.perp();
        let point = |x: f32, y: f32| origin + across * x + along * (length * y);
        self.chase(GILT, 0.086, 0.006, 24, |t| {
            (
                point(0.032 * (TAU * t).sin(), t),
                0.44 + 0.56 * (PI * t).sin(),
            )
        });
        for (s, offset) in [(1., 0.), (-1., 0.5)] {
            self.leaf(
                SILVER,
                point(s * 0.026, offset + 0.15),
                point(-s * 0.043, offset + 0.49),
                s * 0.016,
                0.087,
                0.010,
            );
            self.leaf(
                GILT,
                point(s * 0.029, offset + 0.23),
                point(s * 0.046, offset + 0.48),
                s * 0.008,
                0.087,
                0.012,
            );
            self.chase(GILT, 0.087, 0.0045, 20, |t| {
                let d = Vec2::from_angle(-0.76 - 5.55 * t) * (0.036 - 0.029 * t);
                (
                    point(-0.013 * s, offset + 0.188) + d.x * across * s + along * d.y,
                    0.88 - 0.37 * t,
                )
            });
            self.jewel(
                point(-0.013 * s, offset + 0.188),
                vec2(0.008, 0.008),
                0.088,
                CRYSTAL,
            );
        }
    }
    fn moulding(&mut self, half: f32, height: f32, rail: bool) {
        // Section coordinates are distances from the aperture and its plane.
        // Carry each joint right through to the matching rail on a 45° mitre.
        let profile = [
            (0., 0.006, CRYSTAL),
            (0., 0.019, GILT),
            (0.009, 0.030, BRONZE),
            (0.009, 0.056, GILT),
            (0.002, 0.065, INK),
            (0.002, 0.078, BRONZE),
            (0.004, 0.084, CRYSTAL),
            (0.009, 0.095, GILT),
            (0.012, 0.10, SILVER),
            (0.016, 0.104, BRONZE),
            (0.020, 0.092, INK),
            (0.026, 0.088, BRONZE),
            (0.030, 0.108, GILT),
            (0.036, 0.114, GILT),
            (0.040, 0.114, GILT),
            (0.046, 0.108, BRONZE),
            (0.048, 0.086, INK),
            (0.156, 0.086, BRONZE),
            (0.161, 0.114, GILT),
            (0.167, 0.120, GILT),
            (0.171, 0.120, GILT),
            (0.177, 0.114, BRONZE),
            (0.180, 0.090, INK),
            (0.189, 0.090, GILT),
            (0.198, 0.077, BRONZE),
            (0.198, 0.059, INK),
            (0.193, 0.053, GILT),
            (0.193, 0.004, GILT),
        ];
        for pair in profile.windows(2) {
            let (x, z, paint) = pair[0];
            let (end, depth, _) = pair[1];
            let side = if rail { Vec3::Y } else { Vec3::X };
            let n = (side * (z - depth) + Vec3::Z * (end - x)).normalize();
            self.surface(paint, 1, 1, |u, v| {
                let d = x + (end - x) * u;
                let p = if rail {
                    vec2(v * (half + d), d)
                } else {
                    vec2(d, 0.131 + (height + d - 0.131) * v)
                };
                (p.extend(z + (depth - z) * u), n)
            });
        }
    }
    fn upright(height: f32, half: f32) -> Self {
        let mut r = Self::default();
        r.moulding(half, height, false);
        let mid = height * 0.53;
        let top = height + 0.101;
        for (y0, y1) in [(0.15, mid - 0.188), (mid + 0.188, top - 0.05)] {
            let count = ((y1 - y0) / 0.42).round().max(1.) as usize;
            let step = (y1 - y0) / count as f32;
            for i in 0..count {
                r.vine(vec2(0.102, y0 + step * i as f32), Vec2::Y, step);
            }
        }
        for s in [-1., 1.] {
            let start = vec2(0.102, mid + s * 0.033);
            for side in [-1., 1.] {
                r.leaf(
                    GILT,
                    start,
                    vec2(0.102 + side * 0.049, mid + s * 0.158),
                    -0.022 * side * s,
                    0.098,
                    0.011,
                );
            }
            r.leaf(SILVER, start, vec2(0.102, mid + s * 0.20), 0., 0.102, 0.013);
            r.jewel(
                vec2(0.102, mid + s * 0.188),
                vec2(0.011, 0.015),
                0.105,
                CRYSTAL,
            );
            for side in [-1., 1.] {
                r.chase(GILT, 0.091, 0.005, 16, |t| {
                    let q = Vec2::from_angle(1.14 - 6.22 * t) * (0.022 - 0.018 * t);
                    (
                        vec2(0.102 + side * (0.027 + q.x), mid + s * (0.125 + q.y)),
                        1. - 0.68 * t,
                    )
                });
            }
        }
        r.jewel(vec2(0.102, mid), vec2(0.043, 0.065), 0.118, RUBY);
        r.jewel(vec2(0.102, top), vec2(0.041, 0.041), 0.109, CRYSTAL);
        r
    }
    fn crown(height: f32, half: f32) -> Self {
        let mut r = Self::default();
        r.moulding(half, height, true);
        let n = ((half - 0.22) / 0.38).round().max(1.) as usize;
        let len = (half - 0.22) / n as f32;
        for i in 0..n {
            r.vine(vec2(0.22 + len * i as f32, 0.102), Vec2::X, len);
        }
        r.leaf(
            GILT,
            vec2(0.035, 0.11),
            vec2(0.247, 0.116),
            -0.045,
            0.096,
            0.014,
        );
        r.jewel(vec2(0.215, 0.102), vec2(0.011, 0.014), 0.102, CRYSTAL);
        // Pierced fan rising out of the central stone. The curls float clear
        // of the black backing above the moulding.
        for i in 0..7 {
            let t = (i as f32 + 0.5) / 7.;
            let angle = t * 1.31;
            let tip = vec2(0.345 * angle.sin(), 0.126 + 0.231 * angle.cos());
            let base = vec2(0.033 * t, 0.121);
            r.leaf(GILT, base, tip, -0.017 * t, 0.116, 0.016);
            r.leaf(
                if i % 2 == 0 { CRYSTAL } else { SILVER },
                base,
                tip.lerp(base, 0.12),
                -0.017 * t,
                0.124,
                0.006,
            );
        }
        r.chase(GILT, 0.101, 0.010, 28, |t| {
            let curl = vec2(0.42, 0.224) + Vec2::from_angle(2.10 - 5.6 * t) * (0.096 - 0.077 * t);
            (curl, (1. - 0.6 * t) * (PI * t).sin())
        });
        r.leaf(
            SILVER,
            vec2(0.188, 0.153),
            vec2(0.395, 0.317),
            0.025,
            0.106,
            0.013,
        );
        r.leaf(
            GILT,
            vec2(0.416, 0.167),
            vec2(half, 0.206),
            0.041,
            0.099,
            0.010,
        );
        r.jewel(vec2(0., 0.118), vec2(0.072, 0.072), 0.122, RUBY);
        r
    }
}

impl Door {
    pub(super) fn frame(self, batch: &mut Batch) {
        let root = self.matrix();
        let half = self.width * 0.5;
        let h = self.height;
        let block = |b: &mut Batch, p: Vec3, size: Vec3, paint| {
            b.put(
                Shape::Block,
                root * Mat4::from_translation(p) * Mat4::from_scale(size),
                paint,
            );
        };
        // Solid cores behind both castings. The feet use the entire footprint.
        block(
            batch,
            vec3(0., h + 0.095, 0.),
            vec3(self.width + 0.383, 0.19, 0.145),
            INK,
        );
        block(
            batch,
            vec3(0., 0.009, 0.),
            vec3(self.width, 0.018, DEPTH),
            BRONZE,
        );
        for side in [-1., 1.] {
            let x = side * (half + 0.1);
            block(batch, vec3(x, h * 0.5, 0.), vec3(0.18, h, 0.145), INK);
            block(
                batch,
                vec3(side * (half + 0.009), h * 0.5, 0.),
                vec3(0.018, h, 0.012),
                CRYSTAL,
            );
            for (y, thickness, width, depth, paint) in [
                (0.025, 0.05, JAMB, DEPTH, GILT),
                (0.086, 0.072, 0.19, 0.254, INK),
                (0.134, 0.024, JAMB, DEPTH, GILT),
            ] {
                block(batch, vec3(x, y, 0.), vec3(width, thickness, depth), paint);
            }
            block(
                batch,
                vec3(0., 0.020, side * 0.097),
                vec3(self.width, 0.004, 0.018),
                GILT,
            );
        }
        for (casting, position) in [
            (Relief::upright(h, half), vec3(half, 0., 0.)),
            (Relief::crown(h, half), vec3(0., h, 0.)),
        ] {
            let mut instances = vec![];
            for x in [-1., 1.] {
                for z in [-1., 1.] {
                    instances.push(Instance {
                        transform: root
                            * Mat4::from_scale(vec3(x, 1., z))
                            * Mat4::from_translation(position),
                        tint: [1.; 4],
                        params: [0.2, 0.87, 1., 86.],
                        motion: [0.; 4],
                    });
                }
            }
            batch.repeated(casting.0, instances);
        }
    }
}
