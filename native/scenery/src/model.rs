pub(crate) use crate::blood::Form;
use crate::{Asset, Part, Vertex};
pub(crate) use glam::{Quat, Vec3 as V, vec3 as v};
use std::collections::HashMap;
pub(crate) use std::f32::consts::{FRAC_PI_2 as HALF_PI, PI, TAU};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Finish(&'static str, u32, u8, u8, u8, u8);
pub(crate) const fn surface(name: &'static str, c: u32, r: u8, m: u8) -> Finish {
    Finish(name, c, r, m, 0, 100)
}
impl Finish {
    pub const fn lit(mut self, n: u8) -> Self {
        self.4 = n;
        self
    }
    pub const fn alpha(mut self, n: u8) -> Self {
        self.5 = n;
        self
    }
    /// Loose grains in the colour of a matte finish. Others keep their own.
    pub fn ground(self) -> Self {
        if self.3 > 20 || self.4 > 0 || self.5 < 100 {
            return self;
        }
        surface("sand", self.1, 82, 0)
    }
    /// Lit glass is as opaque as a lit bulb, so it also lights the room.
    /// Unlit, any finish looks as it was made.
    pub fn powered(self, glow: f32) -> Self {
        if glow <= 0. {
            return if self.0 == "filament" {
                self.lit(0)
            } else {
                self
            };
        }
        surface("filament", self.1, 30, 0).lit((glow * 10.).round().max(1.) as u8)
    }
}
pub(crate) const GOLD: Finish = surface("gilt", 0xe0aa63, 24, 84);
pub(crate) const BRONZE: Finish = surface("aged bronze", 0x885637, 39, 69);
pub(crate) const INK: Finish = surface("shadow", 0x191422, 72, 4);
pub(crate) const STEEL: Finish = surface("steel", 0xe6edef, 16, 93);
pub(crate) const IVORY: Finish = surface("ivory", 0xffefd0, 47, 5);
pub(crate) const GLASS: Finish = surface("crystal", 0xbcd2d0, 10, 15).alpha(29);
pub(crate) const LIGHT: Finish = surface("filament", 0xffce82, 25, 4).lit(34);
pub(crate) struct Random(u32);
impl Random {
    pub fn new(seed: u32) -> Self {
        Self(seed.wrapping_add(0x29ad91d7))
    }
    pub fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.0 >> 8) as f32 / 16777216.
    }
    pub fn span(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.unit()
    }
}
pub(crate) fn radial(a: f32) -> V {
    let (s, c) = a.sin_cos();
    v(s, 0., c)
}
pub(crate) fn bezier(p: [V; 4], t: f32) -> V {
    let s = 1. - t;
    p[0] * (s * s * s) + p[1] * (3. * t * s * s) + p[2] * (3. * t * t * s) + p[3] * (t * t * t)
}
pub(crate) fn round(t: f32, k: f32) -> f32 {
    t.abs().powf(k).copysign(t)
}
pub(crate) fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// A profile rounded at every authored point. A repeated point stays crisp.
pub(crate) fn turned(profile: &[(f32, f32)], t: f32) -> (f32, f32) {
    let last = profile.len() - 1;
    let x = t * (last - 1) as f32;
    let i = (x as usize).min(last - 2);
    let f = x - i as f32;
    let p = |k: usize| v(profile[k].0, profile[k].1, 0.);
    let a = if i == 0 { p(0) } else { (p(i) + p(i + 1)) / 2. };
    let b = if i + 2 == last {
        p(last)
    } else {
        (p(i + 1) + p(i + 2)) / 2.
    };
    let q = a.lerp(p(i + 1), f).lerp(p(i + 1).lerp(b, f), f);
    (q.x, q.y)
}

pub(crate) struct Model {
    pub distant: bool,
    parts: Vec<Part>,
    slots: HashMap<Finish, usize>,
    boxes: Vec<[f32; 6]>,
    pub origin: V,
    pub angle: Quat,
    scale: f32,
    /// Replaces the white of a shared finish.
    dye: u32,
}
impl Default for Model {
    fn default() -> Self {
        Self {
            distant: false,
            parts: vec![],
            slots: HashMap::new(),
            boxes: vec![],
            origin: V::ZERO,
            angle: Quat::IDENTITY,
            scale: 1.,
            dye: 0xffffff,
        }
    }
}
impl Model {
    /// Build a shared unit mesh at another size and colour.
    pub fn dyed(&mut self, scale: f32, dye: u32, build: impl FnOnce(&mut Self)) {
        let saved = (self.scale, self.dye);
        self.scale *= scale;
        self.dye = dye;
        build(self);
        (self.scale, self.dye) = saved;
    }
    pub fn apply(&mut self, p: V, q: Quat, build: impl FnOnce(&mut Self)) {
        let saved = (self.origin, self.angle);
        self.origin += self.angle * p * self.scale;
        self.angle *= q;
        build(self);
        (self.origin, self.angle) = saved;
    }
    pub fn finish(self) -> Asset {
        Asset {
            parts: self.parts,
            boxes: self.boxes,
        }
    }
    pub fn solid(&mut self, c: V, s: V) {
        self.boxes.push([c.x, c.y, c.z, s.x, s.y, s.z]);
    }
    fn batch(&mut self, mut m: Finish) -> &mut Part {
        if m.1 == 0xffffff {
            m.1 = self.dye;
        }
        let idx = self.slots.entry(m).or_insert_with(|| {
            let comp = |i: u32| ((m.1 >> i) & 255) as f32 / 255.;
            self.parts.push(Part {
                material: m.0.into(),
                color: [comp(16), comp(8), comp(0), m.5 as f32 / 100.],
                roughness: m.2 as f32 / 100.,
                metal: m.3 as f32 / 100.,
                emission: m.4 as f32 / 10.,
                vertices: vec![],
                indices: vec![],
            });
            self.parts.len() - 1
        });
        &mut self.parts[*idx]
    }
    /// Triangles with their own normals, placed in the current frame.
    pub fn append(&mut self, m: Finish, vertices: &[Vertex], indices: &[u32]) {
        let (origin, rot, scale) = (self.origin, self.angle, self.scale);
        let mesh = self.batch(m);
        let start = mesh.vertices.len() as u32;
        mesh.vertices.extend(vertices.iter().map(|v| Vertex {
            position: (origin + rot * V::from(v.position) * scale).into(),
            normal: (rot * V::from(v.normal)).into(),
            uv: v.uv,
        }));
        mesh.indices.extend(indices.iter().map(|i| i + start));
    }
    // +u cross +v is the front. Derive normals after sampling so seams and
    // macro deformation are identical on all renderer backends.
    pub fn grid(
        &mut self,
        m: Finish,
        w: usize,
        h: usize,
        wrap: bool,
        point: impl Fn(f32, f32) -> V,
    ) {
        self.mapped(m, w, h, wrap, |x, y| (point(x, y), [x, y]));
    }
    pub fn mapped(
        &mut self,
        m: Finish,
        w: usize,
        h: usize,
        wrap: bool,
        point: impl Fn(f32, f32) -> (V, [f32; 2]),
    ) {
        let w = if self.distant && w > 5 {
            (w / 2).max(5)
        } else {
            w
        };
        let (origin, rot, scale) = (self.origin, self.angle, self.scale);
        let mesh = self.batch(m);
        let start = mesh.vertices.len();
        let pitch = w + 1;
        mesh.vertices.reserve((w + 1) * (h + 1));
        mesh.indices.reserve(w * h * 6);
        for y in 0..=h {
            for x in 0..=w {
                let (p, uv) = point(x as f32 / w as f32, y as f32 / h as f32);
                mesh.vertices.push(Vertex {
                    position: (origin + rot * p * scale).into(),
                    normal: [0.; 3],
                    uv,
                });
            }
        }
        for y in 0..=h {
            for x in 0..=w {
                let k = start + x + y * pitch;
                let pos = |x: usize, y: usize| {
                    V::from_array(mesh.vertices[start + x + y * pitch].position)
                };
                let next = if wrap && x == w { 1 } else { (x + 1).min(w) };
                let prev = if wrap && x == 0 {
                    w - 1
                } else {
                    x.saturating_sub(1)
                };
                let dy = pos(x, (y + 1).min(h)) - pos(x, y.saturating_sub(1));
                let mut dx = pos(next, y) - pos(prev, y);
                if dx.length_squared() < 1e-14 * scale * scale {
                    let row = if y == 0 { 1 } else { y - 1 };
                    dx = pos(next, row) - pos(prev, row);
                }
                mesh.vertices[k].normal = dx.cross(dy).try_normalize().unwrap_or(V::Y).into();
                if x < w && y < h {
                    let i = k as u32;
                    let j = (k + pitch) as u32;
                    mesh.indices
                        .extend_from_slice(&[i, i + 1, j, j, i + 1, j + 1]);
                }
            }
        }
    }
    pub fn turn(&mut self, m: Finish, c: V, sides: usize, profile: &[(f32, f32)]) {
        let n = profile.len() - 1;
        self.grid(m, sides, n, true, |u, t| {
            let (r, y) = profile[(t * n as f32).round() as usize];
            c + radial(TAU * u) * r + V::Y * y
        });
    }
    pub fn disc(&mut self, m: Finish, c: V, r: f32, h: f32, n: usize) {
        let d = h / 2.;
        self.turn(
            m,
            c,
            n,
            &[
                (0., -d),
                (r * 0.97, -d),
                (r, -d * 0.91),
                (r, d * 0.91),
                (r * 0.97, d),
                (0., d),
            ],
        );
    }
    pub fn ring(&mut self, m: Finish, p: V, r: f32, tube: f32, n: usize) {
        self.grid(m, n, 7, true, |u, t| {
            let (s, c) = (t * TAU).sin_cos();
            p + radial(u * TAU) * (r + tube * c) + V::Y * (s * tube)
        })
    }
    pub fn oval(&mut self, m: Finish, c: V, r: V, n: usize) {
        self.grid(m, n, (n / 2).max(3), true, |s, t| {
            let (a, b) = (PI * (t - 0.5)).sin_cos();
            c + (radial(TAU * s) * b + V::Y * a) * r
        });
    }
    pub fn rod(&mut self, m: Finish, a: V, b: V, ra: f32, rb: f32, n: usize) {
        let delta = b - a;
        let Some(d) = delta.try_normalize() else {
            return;
        };
        let x = d.any_orthonormal_vector();
        let z = x.cross(d);
        self.grid(m, n, 1, true, |u, t| {
            let (s, c) = (TAU * u).sin_cos();
            a + delta * t + (x * s + z * c) * mix(ra, rb, t)
        })
    }
    pub fn tube(&mut self, m: Finish, n: usize, count: usize, path: impl Fn(f32) -> (V, f32)) {
        // Transport the radial frame along the centreline so the section
        // stays round through tight bends and never flips at a world axis.
        let mut rings = Vec::with_capacity(count + 1);
        let (mut p, mut r) = path(0.);
        let mut prev = p;
        let mut x = V::ZERO;
        for i in 0..=count {
            let (next, rn) = path(((i + 1) as f32 / count as f32).min(1.));
            let d = (next - prev).try_normalize().unwrap_or(V::Y);
            x = (x - d * d.dot(x))
                .try_normalize()
                .unwrap_or_else(|| d.any_orthonormal_vector());
            rings.push((p, x * r, x.cross(d) * r));
            prev = p;
            p = next;
            r = rn;
        }
        self.grid(m, n, count, true, |u, t| {
            let (p, x, z) = rings[(t * count as f32).round() as usize];
            let (s, c) = (TAU * u).sin_cos();
            p + x * s + z * c
        });
    }
    pub fn arc(&mut self, m: Finish, path: [V; 4], r: f32, end: f32, n: usize) {
        self.tube(m, 7, n, |t| (bezier(path, t), mix(r, end, t)))
    }
    pub fn block(&mut self, m: Finish, c: V, size: V, radius: f32) {
        let half = size * 0.5;
        let b = radius.min(half.min_element() * 0.9);
        let q = half - V::splat(b);
        for (x, y, z) in [(V::X, V::Y, V::Z), (V::Y, V::Z, V::X), (V::Z, V::X, V::Y)] {
            let w = half.dot(x);
            let h = half.dot(y);
            let steps = if b > 0. { 3 } else { 1 };
            let coords = |t: f32, a: f32| {
                if t == 0. {
                    -a
                } else if t == 1. {
                    a
                } else if t < 0.5 {
                    b - a
                } else {
                    a - b
                }
            };
            for s in [-1., 1.] {
                self.grid(m, steps, steps, false, |u, t| {
                    let p = x * (s * coords(u, w)) + y * coords(t, h) + z * (s * half.dot(z));
                    let base = p.clamp(-q, q);
                    c + base + (p - base).normalize_or_zero() * b
                });
            }
        }
    }
}
