//! A sloping watercourse on the roof. There is exactly one discontinuity:
//! the two crystal mouths at the back identify the last and first cross
//! sections. A parcel keeps its lane and horizontal motion across the seam.
use crate::{
    geometry::{Batch, Paint, Shape, at, hash, mesh_id, transform},
    stage::LightPoint,
};
use dream_scenery::{Asset, Part, Vertex};
use glam::{Mat4, Quat, Vec2, Vec3, Vec3Swizzles, vec2, vec3};
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    f32::consts::{PI, TAU},
    rc::Rc,
};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WaterLoop {
    pub center: [f32; 2],
    pub base_y: f32,
    /// Degrees about +Y. The wheel faces local +Z.
    pub yaw: f32,
    pub scale: f32,
    /// Signed playback speed. Zero suspends the entire mechanism in place.
    pub flow: f32,
    pub stone: u32,
    pub brass: u32,
    pub water: u32,
}

impl Default for WaterLoop {
    fn default() -> Self {
        Self {
            center: [42., -46.],
            base_y: 31.,
            yaw: 0.,
            scale: 1.,
            flow: 1.,
            stone: 0xe3cdb1,
            brass: 0xf1b864,
            water: 0x107089,
        }
    }
}

const HALF: f32 = 8.75;
const BACK: f32 = -6.5;
const FRONT: f32 = 12.5;
const TOE: f32 = 5.16;
const TREAD: f32 = 0.27;
const RISE: f32 = 0.16;
const STEPS: usize = 21;
const STRAIGHT: f32 = 2.25;
const R: f32 = 3.5;
const HALF_RUN: f32 = STRAIGHT * 2. + PI * R;
const LIP: f32 = -1.05;
const SOURCE: f32 = 4.52;
const HIGH: f32 = 3.55;
const LOW: f32 = 0.88;
const DRAIN: f32 = 0.4;
const SPEED: f32 = 2.12;
const PIERS: usize = 5;
const PIER_SPAN: f32 = (HALF_RUN - 2.42) / PIERS as f32;
const HUB: Vec3 = vec3(-0.75, 1.73, R);
const LANES: usize = 10;
const PADDLES: usize = 16;
const WHEEL_SPEED: f64 = 1.24;
const WEIRS: [f32; 4] = [1.6, 4.15, 7.85, 10.25];

fn scoop() -> Mat4 {
    Mat4::from_translation(Vec3::Y * 1.031) * Mat4::from_rotation_z(-0.31)
}

fn blade(t: f32) -> Vec3 {
    vec3(0.094 * t * t - 0.039 * t - 0.013, 0.259 * (t - 0.5), 0.)
}

fn stair(z: f32) -> f32 {
    ((z - TOE) / TREAD).clamp(0., STEPS as f32) * RISE
}

// Run from the rear joint along the left side. A half turn gives the
// opposite bank, starting at the foot of the spill. The second vector is
// the outward normal, so the same section cuts both flanks and the water.
fn run(high: bool, s: f32) -> (Vec3, Vec3) {
    let (p, side) = if s < STRAIGHT {
        (vec3(-s, 0., -R), Vec3::NEG_Z)
    } else if s > HALF_RUN - STRAIGHT {
        (vec3(s - HALF_RUN, 0., R), Vec3::Z)
    } else {
        let (sn, cs) = ((s - STRAIGHT) / R).sin_cos();
        let outward = vec3(-sn, 0., -cs);
        (-Vec3::X * STRAIGHT + outward * R, outward)
    };
    if high {
        (
            p.with_y(SOURCE + (HIGH - SOURCE) * s / (HALF_RUN + LIP)),
            side,
        )
    } else {
        (
            (-p).with_y(LOW + (DRAIN - LOW) * (s - impact()) / (HALF_RUN - impact())),
            -side,
        )
    }
}
fn airtime() -> f32 {
    ((HIGH - LOW) / 4.905).sqrt()
}
fn impact() -> f32 {
    LIP + SPEED * airtime()
}
fn lap() -> f32 {
    2. * HALF_RUN / SPEED
}

// Time rather than arc length parameterizes the spill. The downstream
// ribbon meets it at exactly the horizontal reach of a ballistic sheet.
fn parcel(t: f32) -> (Vec3, Vec3, Vec3) {
    let s = t.rem_euclid(lap()) * SPEED;
    let (p, n) = if s < HALF_RUN + LIP {
        run(true, s)
    } else if s < HALF_RUN + impact() {
        let dt = (s - HALF_RUN - LIP) / SPEED;
        return (
            vec3(s - HALF_RUN, HIGH - 4.905 * dt * dt, R),
            Vec3::Z,
            vec3(SPEED, -9.81 * dt, 0.),
        );
    } else {
        run(false, s - HALF_RUN)
    };
    let slope = if s < HALF_RUN {
        (HIGH - SOURCE) / (HALF_RUN + LIP)
    } else {
        (DRAIN - LOW) / (HALF_RUN - impact())
    };
    (p, n, (Vec3::Y.cross(n) + Vec3::Y * slope) * SPEED)
}
// The two mouths of the joint identify the same cross section. Their
// shared caustic paints the space between them. No extra travel time.
fn fold(u: f32, lane: f32) -> Vec3 {
    let b = (PI * u).sin();
    let h = u * u * (3. - 2. * u);
    let end = ((u - 0.48) / 0.29).clamp(0., 1.);
    let x = (TAU * u).sin() * (3.15 * b * b - 0.49) + end * end * (3. - 2. * end) * 1.73 * b;
    // Bank the turn as its slope changes. The low and high cross sections
    // are flat so every lane meets its own image at the two mouths.
    let bank = 0.44 * b * b * (TAU * u + 0.04).cos();
    vec3(
        x + lane * b * 0.117,
        DRAIN + (SOURCE - DRAIN) * h + lane * bank,
        -R - lane * WIDTH * (1. - 0.226 * b),
    )
}

fn pier(i: usize) -> (Vec3, Vec3) {
    run(true, PIER_SPAN * i as f32)
}

impl WaterLoop {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !self.center.iter().all(|x| x.abs() <= 112.)
            || !(-48. ..=112.).contains(&self.base_y)
            || !(-720. ..=720.).contains(&self.yaw)
        {
            return Err("Use x,z within ±112 m, base_y −48 to 112 m and yaw within ±720°.");
        }
        if !(0.9..=2.).contains(&self.scale) || !(-4. ..=4.).contains(&self.flow) {
            return Err("Use watercourse scale 0.9–2 and flow −4 to 4 (zero pauses).");
        }
        if self.stone.max(self.brass).max(self.water) > 0xffffff {
            return Err("Use six-digit RGB tints for stone, brass and water.");
        }
        Ok(())
    }
    fn base(&self) -> Mat4 {
        at(
            vec3(self.center[0], self.base_y, self.center[1]),
            self.yaw.to_radians(),
        ) * Mat4::from_scale(Vec3::splat(self.scale))
    }
    pub fn spawn(&self) -> (Vec2, f32) {
        let start = vec3(2.9, 0., 11.7);
        (
            self.base().transform_point3(start).xz(),
            self.yaw.to_radians() + start.x.atan2(start.z),
        )
    }
    /// A 46 cm body may pass under the high arcade, between its piers.
    /// The lower trough and wheel are solid. Walk the stair nosings on a
    /// continuous grade to keep the camera steady.
    pub fn ground(&self, p: Vec2) -> Option<f32> {
        let q = Vec2::from_angle(self.yaw.to_radians()).rotate(p - Vec2::from(self.center))
            / self.scale;
        let r = 0.23 / self.scale;
        if !q.is_finite()
            || q.x.abs() > HALF - 0.15 - r
            || q.y < BACK + 0.15 + r
            || q.y > FRONT - 0.15 - r
        {
            return None;
        }
        let hits =
            |c: Vec2, ext: Vec2| ((q - c).abs() - ext).max(Vec2::ZERO).length_squared() < r * r;
        if hits(HUB.xz(), vec2(1.21, 1.)) || hits(vec2(0., -R), vec2(0.65, 0.97)) {
            return None;
        }
        let d = (q - vec2(q.x.clamp(0., STRAIGHT), 0.)).length();
        if q.x >= -r && (d - R).abs() < 0.69 + r {
            return None;
        }
        for i in 1..=PIERS {
            let (p, n) = pier(i);
            let delta = q - p.xz();
            let local = vec2(delta.perp_dot(n.xz()), delta.dot(n.xz()));
            if (local.abs() - vec2(0.37, 0.53))
                .max(Vec2::ZERO)
                .length_squared()
                < r * r
            {
                return None;
            }
        }
        Some(self.base_y + self.scale * stair(q.y))
    }
}

#[derive(Clone, Copy)]
struct Finish(&'static str, Paint);
const BASALT: Finish = Finish("stone", Paint::new(0x263043, 0.32, 0.16, 0.012, 0.));
const BLUE: Finish = Finish("stone", Paint::new(0x536177, 0.44, 0.03, 0.016, 0.));
const VERDIGRIS: Finish = Finish("aged bronze", Paint::new(0x3a796f, 0.32, 0.65, 0.05, 0.));
const IRON: Finish = Finish("aged bronze", Paint::new(0x533327, 0.34, 0.69, 0.036, 0.));
const WOOD: Finish = Finish("walnut", Paint::new(0x6f3922, 0.31, 0.11, 0.021, 0.));
const PEARL: Finish = Finish("enamel", Paint::new(0xffcd7f, 0.22, 0.14, 2.38, 0.));

// Bake the cut sections once. Adjacent pairs on a strip share positions,
// but a moulding keeps its sharp edge where two strips meet.
#[derive(Default)]
struct Carving(Asset);
impl Carving {
    fn band(&mut self, mat: Finish, n: usize, sample: impl Fn(f32) -> [Vec3; 2]) {
        self.ribbon(mat, n, [0., 1.], [0., 1.], sample);
    }
    fn ribbon(
        &mut self,
        Finish(kind, paint): Finish,
        n: usize,
        across: [f32; 2],
        time: [f32; 2],
        sample: impl Fn(f32) -> [Vec3; 2],
    ) {
        let parts = &mut self.0.parts;
        let index = parts
            .iter()
            .position(|p| p.color == paint.0 && p.material == kind && p.emission == paint.1[2])
            .unwrap_or_else(|| {
                parts.push(Part {
                    material: kind.into(),
                    color: paint.0,
                    roughness: paint.1[0],
                    metal: paint.1[1],
                    emission: paint.1[2],
                    vertices: vec![],
                    indices: vec![],
                });
                parts.len() - 1
            });
        let mesh = &mut parts[index];
        let mut a = sample(0.);
        let mut prior: Option<Vec3> = None;
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let b = sample(t);
            let id = mesh.vertices.len() as u32;
            let normal = (a[1] - a[0] + b[1] - b[0])
                .cross(b[0] + b[1] - a[0] - a[1])
                .normalize();
            // Smooth long sweeps, never across a hard moulding edge.
            let start = if n >= 12
                && let Some(last) = prior
            {
                let blended = (normal + last).normalize().to_array();
                for vertex in &mut mesh.vertices[id as usize - 2..] {
                    vertex.normal = blended;
                }
                blended
            } else {
                normal.to_array()
            };
            for (k, p) in [a[0], a[1], b[0], b[1]].into_iter().enumerate() {
                let v = (i - 1 + k / 2) as f32 / n as f32;
                let uv = [across[k % 2], time[0] + v * (time[1] - time[0])];
                mesh.vertices.push(Vertex {
                    position: p.into(),
                    normal: if k < 2 { start } else { normal.to_array() },
                    uv,
                });
            }
            mesh.indices
                .extend([id, id + 1, id + 2, id + 2, id + 1, id + 3]);
            a = b;
            prior = Some(normal);
        }
    }
    fn block(&mut self, m: Mat4, p: Vec3, size: Vec3, mat: Finish) {
        let m = m * transform(p, size, Quat::IDENTITY);
        for (u, v, w) in [
            (Vec3::X, Vec3::Y, Vec3::Z),
            (Vec3::Y, Vec3::Z, Vec3::X),
            (Vec3::Z, Vec3::X, Vec3::Y),
        ] {
            for sign in [-1., 1.] {
                self.band(mat, 1, |t| {
                    [-0.5, 0.5].map(|s| {
                        m.transform_point3(u * (s * sign) + v * (t - 0.5) + w * (0.5 * sign))
                    })
                });
            }
        }
    }
    // Turn a profile about local +Z. The axle, bands and jewel sockets all
    // use this axis so a mirrored view from inside the court is complete.
    fn turn(&mut self, m: Mat4, mat: Finish, n: usize, profile: &[(f32, f32)]) {
        for row in profile.windows(2) {
            self.band(mat, n, |u| {
                let (s, c) = (TAU * u).sin_cos();
                [row[1], row[0]].map(|(r, z)| m.transform_point3(vec3(c * r, s * r, z)))
            });
        }
    }
    fn ring(&mut self, m: Mat4, mat: Finish, r: f32, width: f32, z: f32, depth: f32) {
        let a = r - width;
        self.turn(
            m,
            mat,
            if r < 0.32 {
                20
            } else if r < 0.9 {
                32
            } else {
                48
            },
            &[
                (a, z - depth),
                (r, z - depth),
                (r, z + depth),
                (a, z + depth),
                (a, z - depth),
            ],
        );
    }
}

const LEVER: Vec3 = vec3(-0.75, 1.04, R + 0.86);
const WIDTH: f32 = 0.602;
const BED: f32 = 0.266;
const FOOT: f32 = 0.35;

impl WaterLoop {
    pub fn lever(&self) -> Vec3 {
        self.base().transform_point3(LEVER)
    }
    fn stone(&self) -> Finish {
        Finish("stone", Paint::new(self.stone, 0.38, 0.08, 0.035, 0.))
    }
    fn brass(&self) -> Finish {
        Finish("gilt", Paint::new(self.brass, 0.24, 0.81, 0.072, 0.))
    }
    fn court(&self, m: &mut Carving) {
        let origin = Mat4::IDENTITY;
        let course = BLUE;
        let metal = self.brass();
        let extent = FRONT - BACK;
        let middle = 0.5 * (FRONT + BACK);
        m.block(
            origin,
            vec3(0., -0.37, middle),
            vec3(HALF * 2., 0.74, extent),
            BASALT,
        );
        for (dy, height, inset, finish) in [
            (-0.16, 0.09, 0.04, metal),
            (-0.34, 0.26, 0.09, course),
            (-0.79, 0.28, -0.28, IRON),
        ] {
            m.block(
                origin,
                vec3(0., dy, middle),
                vec3(HALF * 2. + inset, height, extent + inset),
                finish,
            );
        }
        // A brass compass is inset into the slate court. Its axes make the
        // two different levels of the rear joint easier to read from above.
        let compass = Mat4::from_rotation_x(-PI * 0.5);
        for (r, w, finish) in [
            (2.38, 0.027, metal),
            (2.25, 0.074, VERDIGRIS),
            (1.73, 0.022, metal),
            (0.45, 0.034, metal),
        ] {
            m.ring(compass, finish, r, w, 0., 0.005);
        }
        for i in 0..24 {
            let ray = compass * Mat4::from_rotation_z(TAU * i as f32 / 24.);
            let len = if i % 3 == 0 { 1.57 } else { 0.25 };
            for side in [-1., 1.] {
                m.band(if side > 0. { metal } else { IRON }, 2, |t| {
                    let extent = 0.014 + (1. - (2. * t - 1.).abs()) * 0.067 * len;
                    [0., 1.].map(|k| {
                        ray.transform_point3(vec3(
                            k * side * extent,
                            2.07 - len * t,
                            0.012 - k * 0.009,
                        ))
                    })
                });
            }
        }
        for i in 1..=STEPS {
            let h = i as f32 * RISE;
            let start = TOE + (i as f32 - 0.5) * TREAD;
            let length = if i == STEPS { FRONT - start } else { TREAD };
            m.block(
                origin,
                vec3(0., 0.5 * h, start + length * 0.5),
                vec3(HALF * 2., h, length),
                course,
            );
            // Honed basalt treads. A single fillet picks out each landing.
            let landing = i == 1 || i == STEPS;
            m.block(
                origin,
                vec3(0., h - 0.018, start),
                vec3(HALF * 2., 0.036, 0.035),
                if landing { metal } else { BASALT },
            );
        }
        // Slender perimeter balustrade. Its rake follows the same grade
        // used for ground contact, including the upper and lower flats.
        let upper = TOE + STEPS as f32 * TREAD;
        let edge = HALF - 0.08;
        let mut rail = |a: Vec3, b: Vec3| {
            let d = b - a;
            let frame = Mat4::from_rotation_translation(
                Quat::from_rotation_arc(Vec3::X, d.normalize()),
                (a + b) * 0.5,
            );
            for (y, width, finish) in [
                (0.18, 0.045, IRON),
                (0.84, 0.032, metal),
                (0.91, 0.085, IRON),
            ] {
                m.block(
                    Mat4::from_translation(Vec3::Y * y) * frame,
                    Vec3::ZERO,
                    vec3(d.length(), width, width),
                    finish,
                );
            }
            let count = (d.length() / 0.91).ceil() as usize;
            for i in 0..count {
                let p = a + d * (i as f32 / count as f32);
                m.block(origin, p + Vec3::Y * 0.46, vec3(0.062, 0.92, 0.062), IRON);
                m.block(origin, p + Vec3::Y * 0.75, vec3(0.075, 0.09, 0.075), metal);
                if i % 4 == 0 {
                    let finial = Mat4::from_translation(p + Vec3::Y * 0.95) * compass;
                    m.turn(
                        finial,
                        metal,
                        6,
                        &[(0.075, -0.07), (0.072, 0.035), (0.036, 0.062)],
                    );
                    m.turn(
                        finial,
                        PEARL,
                        6,
                        &[(0.036, 0.062), (0.052, 0.119), (0.002, 0.20)],
                    );
                }
            }
        };
        for sign in [-1., 1.] {
            let edge_point = |z| vec3(sign * edge, stair(z), z);
            let outer = if sign < 0. { BACK + 0.08 } else { FRONT - 0.08 };
            for z in [BACK + 0.08, TOE, upper, FRONT - 0.08].windows(2) {
                let i = usize::from(sign < 0.);
                rail(edge_point(z[i]), edge_point(z[1 - i]));
            }
            rail(edge_point(outer), edge_point(outer) * vec3(-1., 1., 1.));
        }
    }

    fn arcade(&self, m: &mut Carving) {
        let span = PIER_SPAN;
        m.block(
            Mat4::IDENTITY,
            vec3(0., SOURCE + 1.06, -R - 0.88),
            vec3(0.47, 2.27, 0.465),
            self.stone(),
        );
        m.block(
            Mat4::IDENTITY,
            vec3(0., SOURCE + 2.17, -R - 0.88),
            vec3(0.591, 0.172, 0.58),
            self.stone(),
        );
        for i in 1..=PIERS {
            let (p, n) = pier(i);
            let frame = at(p.with_y(0.), n.x.atan2(n.z));
            let h = p.y - FOOT - 0.97;
            let upright =
                frame * Mat4::from_rotation_x(-PI * 0.5) * Mat4::from_scale(vec3(1., 1.24, 1.));
            let stone = self.stone();
            for (y, w, dy, finish) in [
                (0.073, 0.72, 0.146, BASALT),
                (0.175, 0.67, 0.058, self.brass()),
                (h - 0.07, 0.62, 0.067, BASALT),
                (h - 0.023, 0.66, 0.032, self.brass()),
                (h + 0.06, 0.7, 0.13, stone),
            ] {
                m.block(frame, Vec3::Y * y, vec3(w, dy, w + 0.29), finish);
            }
            // A turned foot, slight entasis and a flared bell capital.
            m.turn(
                upright,
                stone,
                16,
                &[
                    (0.33, 0.2),
                    (0.316, 0.27),
                    (0.244, 0.355),
                    (0.244, h * 0.46),
                    (0.208, h - 0.46),
                    (0.223, h - 0.35),
                    (0.298, h - 0.199),
                    (0.31, h - 0.096),
                ],
            );
            m.turn(
                upright,
                VERDIGRIS,
                16,
                &[
                    (0.224, h - 0.374),
                    (0.239, h - 0.326),
                    (0.326, h - 0.154),
                    (0.34, h - 0.10),
                ],
            );
            for (r, y) in [(0.264, 0.356), (0.24, h - 0.39), (0.328, h - 0.163)] {
                m.turn(
                    upright,
                    self.brass(),
                    16,
                    &[
                        (r - 0.025, y - 0.033),
                        (r, y - 0.021),
                        (r, y + 0.014),
                        (r - 0.026, y + 0.023),
                    ],
                );
            }
            if i == PIERS {
                m.block(
                    frame,
                    Vec3::Y * (h + 0.535),
                    vec3(0.11, 0.89, 0.8),
                    self.stone(),
                );
                m.block(
                    frame,
                    vec3(0.055, h + 0.525, 0.),
                    vec3(0.042, 0.85, 0.087),
                    self.brass(),
                );
            }
            // The second tier stands on corbels outside the water. Echo
            // the active arcade, leaving a clear view down its inner rim.
            if i < PIERS {
                let corbel = frame * Mat4::from_translation(vec3(0., p.y, 0.88));
                for (y, z, x, dy, dz) in [
                    (-0.47, -0.28, 0.56, 0.31, 1.1),
                    (-0.27, -0.12, 0.56, 0.13, 0.79),
                    (0.94, 0., 0.405, 2.32, 0.45),
                    (2.1, 0., 0.55, 0.164, 0.57),
                    (2.2, 0., 0.61, 0.062, 0.65),
                ] {
                    m.block(corbel, vec3(0., y, z), vec3(x, dy, dz), self.stone());
                }
                let gallery = |u: f32, side: f32, top: bool| {
                    let a = (u - 0.5) * PI;
                    let (p, n) = run(true, span * (i as f32 - 0.5 + 0.5 * a.sin()));
                    let h = if top { 3.69 } else { 2.16 + 1.27 * a.cos() };
                    p + n * (0.88 + side * 0.24) + Vec3::Y * h
                };
                for side in [-1., 1.] {
                    m.band(self.stone(), 24, |u| {
                        [gallery(u, side, true), gallery(u, side, false)]
                    });
                }
                for top in [true, false] {
                    m.band(self.stone(), 24, |u| {
                        [gallery(u, -1., top), gallery(u, 1., top)]
                    });
                }
                if i == 1 || i == PIERS - 1 {
                    let u = if i == 1 { 0. } else { 1. };
                    m.band(self.stone(), 1, |t| {
                        [true, false].map(|top| gallery(u, t * 2. - 1., top))
                    });
                }
            }
            if i == 1 {
                // Keep the first bay open for the rising sheet of light.
                continue;
            }
            let surface = |u: f32, x: f32, y: f32| {
                let angle = (u - 0.5) * PI;
                let (p, n) = run(true, (i as f32 - 0.5 + angle.sin() * 0.5) * span);
                p + n * x - Vec3::Y * (FOOT + 0.97 - 0.86 * angle.cos() - y)
            };
            for sign in [-1., 1.] {
                for (x, offset, finish) in [
                    (0.4, 0., self.stone()),
                    (0.41, 0.031, BASALT),
                    (0.42, 0.066, self.brass()),
                ] {
                    m.band(finish, 20, |t| {
                        let u = if sign > 0. { t } else { 1. - t };
                        let a = surface(u, sign * x, offset);
                        let b = if offset == 0. {
                            a + Vec3::Y * (1.01 - 0.86 * ((u - 0.5) * PI).cos())
                        } else {
                            a + Vec3::Y * 0.046
                        };
                        [b, a]
                    });
                }
            }
            m.band(BASALT, 20, |u| [0.4, -0.4].map(|x| surface(u, x, 0.)));
            // Radial joints widen from intrados to extrados. Both flanks
            // get a proud keystone and a recessed dark reveal underneath.
            for sign in [-1., 1.] {
                for j in 0..11 {
                    let key = j == 5;
                    let point = |t: f32, outer: bool, depth: f32| {
                        let angle = ((j as f32 + 0.016 + 0.968 * t) / 11. - 0.5) * PI;
                        let radius = if outer { 0.99 } else { 0.889 };
                        let s = (i as f32 - 0.5) * span
                            + angle.sin() * (span * 0.5 + (radius - 0.86) * angle.cos().powi(2));
                        let (p, n) = run(true, s);
                        p + n * (depth * sign) - Vec3::Y * (FOOT + 0.97 - radius * angle.cos())
                    };
                    let out = if key { 0.48 } else { 0.443 };
                    let finish = if key { self.brass() } else { self.stone() };
                    m.band(finish, 2, |t| [point(t, false, out), point(t, true, out)]);
                    for high in [true, false] {
                        m.band(if high { BLUE } else { IRON }, 2, |t| {
                            [point(t, high, 0.391), point(t, high, out)]
                        });
                    }
                }
            }
        }
    }

    fn trough(&self, m: &mut Carving, high: bool) {
        let start = if high { 0. } else { 0.14 };
        let end = if high { HALF_RUN + LIP } else { HALF_RUN };
        let line = |u: f32| run(high, start + (end - start) * u);
        let panel = |m: &mut Carving, finish: Finish, a: (f32, f32), b: (f32, f32)| {
            m.band(finish, 64, |u| {
                let (p, n) = line(u);
                [a, b].map(|(x, y)| p + n * x + Vec3::Y * y)
            });
        };
        let glass = Finish(
            "flow",
            Paint::new(self.water, 0.1, 0.24, 0., 0.).alpha(0.75),
        );
        let rim = Finish(
            "pool",
            Paint::new(self.water, 0.1, 0.41, 0., 0.).alpha(0.73),
        );
        let travel = [start, end].map(|s| (s + if high { 0. } else { HALF_RUN }) / SPEED);
        panel(m, BASALT, (-WIDTH, -BED), (WIDTH, -BED));
        panel(m, BASALT, (0.62, -FOOT), (-0.62, -FOOT));
        for side in [-1., 1.] {
            let ledge = [(WIDTH, -BED), (0.67, -0.3), (0.62, -FOOT)];
            for row in ledge.windows(2) {
                panel(
                    m,
                    IRON,
                    (row[0].0 * side, row[0].1),
                    (row[1].0 * side, row[1].1),
                );
            }
            // A thick glass lip cut to the same curve as the water. The
            // channel edge and convex outer face take one continuous UV.
            let edge = [
                (WIDTH, -0.004, 0.),
                (0.628, 0.064, 0.12),
                (0.67, 0.051, 0.24),
                (0.68, -0.17, 0.8),
                (0.61, -BED, 1.),
            ];
            for row in edge.windows(2) {
                m.ribbon(rim, 80, [row[0].2, row[1].2], travel, |u| {
                    let (p, n) = line(u);
                    [row[0], row[1]].map(|(x, y, _)| p + n * (side * x) + Vec3::Y * y)
                });
            }
            if !high {
                m.band(BASALT, 64, |u| {
                    let (p, n) = line(u);
                    let a = p + n * side * 0.52;
                    let b = a.with_y(0.);
                    let a = a - Vec3::Y * 0.34;
                    if side > 0. { [a, b] } else { [b, a] }
                });
            }
        }
        let (p, n) = line(if high { 1. } else { 0. });
        let frame = at(p, n.x.atan2(n.z));
        m.block(frame, -Vec3::Y * 0.22, vec3(0.032, 0.25, 1.27), BASALT);
        m.block(frame, -Vec3::Y * BED, vec3(0.07, 0.042, 1.27), self.brass());
        if !high {
            m.block(frame, -Vec3::Y * 0.05, vec3(0.024, 0.17, 1.3), self.stone());
            // Carry the froth up to the short dam, with the same cross
            // section and water clock on both sides of the impact.
            let still = Finish("prism", glass.1);
            let travel = [start, impact()].map(|x| (x + HALF_RUN) / SPEED);
            for j in 0..LANES {
                let lanes = [j, j + 1].map(|k| k as f32 / LANES as f32);
                m.ribbon(still, 4, lanes, travel, |u| {
                    lanes.map(|lane| {
                        vec3(
                            start + u * (impact() - start),
                            LOW,
                            R + (2. * lane - 1.) * WIDTH,
                        )
                    })
                });
            }
        }
        let wet_start = if high { start } else { impact() };
        let time = [wet_start, end].map(|s| {
            if high {
                s / SPEED
            } else {
                (s + HALF_RUN) / SPEED
            }
        });
        for j in 0..LANES {
            let lanes = [j, j + 1].map(|k| k as f32 / LANES as f32);
            m.ribbon(glass, 72, lanes, time, |u| {
                let (p, n) = run(high, wet_start + (end - wet_start) * u);
                lanes.map(|lane| p + n * (2. * lane - 1.) * WIDTH)
            });
        }
    }

    fn weirs(&self, m: &mut Carving) -> [Vec3; WEIRS.len()] {
        let mut drains = [Vec3::ZERO; WEIRS.len()];
        let veil = Finish(
            "foam",
            Paint::new(self.water, 0.14, 0.07, 0., 0.).alpha(0.62),
        );
        // A few thin weirs part into threads on the way down. Each
        // centreline is a ballistic flight from the stone coping.
        for (k, s) in WEIRS.into_iter().enumerate() {
            let side = if k == 1 || k == 3 { 1. } else { -1. };
            let mut landing = Vec3::ZERO;
            for i in 0..9 {
                let seed = k * 37 + i;
                let (p, n) = run(true, s + 0.058 * i as f32);
                let source = p + n * (side * 0.661) + Vec3::Y * 0.052;
                let across = Vec3::Y.cross(n);
                let duration = (source.y / 4.905).sqrt();
                let v = n * (side * (0.293 + 0.18 * hash(seed)))
                    + across * (0.1 + 0.15 * hash(seed + 15));
                landing += (source + v * duration).with_y(0.) / 9.;
                let width = 0.036 + 0.028 * hash(seed + 175);
                m.ribbon(
                    veil,
                    12,
                    [seed as f32, seed as f32 + 0.96],
                    [0., duration],
                    |u| {
                        let t = u * duration;
                        let pos = source + v * t - Vec3::Y * (4.905 * t * t);
                        [-1., 1.].map(|sign| pos + across * (sign * width * (1. - 0.63 * u)))
                    },
                );
            }
            drains[k] = landing;
            let drain = Mat4::from_translation(landing) * Mat4::from_rotation_x(-PI * 0.5);
            m.ring(drain, IRON, 0.443, 0.027, 0., 0.004);
            let wet = Finish(
                "pool",
                Paint::new(self.water, 0.3, 0.06, 0., 0.).alpha(0.48),
            );
            m.ribbon(wet, 36, [0., 1.], [0., 1.], |u| {
                let (s, c) = (u * TAU).sin_cos();
                [0.001, 0.429].map(|r| landing + vec3(r * s, 0.008, r * c))
            });
        }
        drains
    }
    fn joint(&self, m: &mut Carving) {
        let gate = Mat4::from_translation(vec3(0., 0., -R));
        let glow = Finish(
            "prism",
            Paint::new(self.water, 0.12, 0.29, 0., 0.).alpha(0.68),
        );
        let stone = self.stone();
        // Leave the centre open to the landscape. The rear pier carries
        // the high channel and its arcade from behind the folded light.
        for (y, z, w, h, d) in [
            (0.107, 0., 1.19, 0.214, 1.78),
            (SOURCE * 0.5, -0.777, 0.43, SOURCE, 0.35),
            (SOURCE - 0.39, -0.641, 0.591, 0.18, 0.485),
        ] {
            m.block(gate, vec3(0., y, z), vec3(w, h, d), stone);
        }
        for j in 0..8 {
            let lane = [j, j + 1].map(|k| k as f32 / 8.);
            m.ribbon(glow, 68, lane, [-0.57, 0.57], |u| {
                lane.map(|x| fold(u, 2. * x - 1.))
            });
        }
        let rim = Finish(
            "pool",
            Paint::new(self.water, 0.1, 0.41, 0., 0.).alpha(0.73),
        );
        for lane in [-1., 1.] {
            for strip in 0..3 {
                let across = [strip, strip + 1].map(|k| k as f32 / 3.);
                m.ribbon(rim, 68, across, [-0.57, 0.57], |u| {
                    let p = fold(u, lane);
                    let axis = (fold(u + 0.001, 0.) - fold(u - 0.001, 0.)).normalize();
                    let rise = Vec3::NEG_Z.cross(axis);
                    across.map(|t| {
                        p + rise * (0.054 - 0.19 * t) - Vec3::Z * (lane * 0.043 * (PI * t).sin())
                    })
                });
            }
        }
    }

    fn headrace(&self, m: &mut Carving) {
        let metal = self.brass();
        let bearing = Mat4::from_translation(HUB);
        for side in [-1., 1.] {
            let stand = bearing * Mat4::from_translation(Vec3::Z * (side * 0.71));
            for sign in [-1., 1.] {
                let foot = vec3(0.66 * sign, -HUB.y, 0.);
                let beam = Mat4::from_rotation_translation(
                    Quat::from_rotation_arc(Vec3::Y, foot.normalize()),
                    foot * 0.5,
                );
                m.block(
                    stand * beam,
                    Vec3::ZERO,
                    vec3(0.13, foot.length(), 0.15),
                    IRON,
                );
                m.block(
                    stand * beam,
                    Vec3::Z * 0.075,
                    vec3(0.032, foot.length(), 0.014),
                    metal,
                );
                m.block(
                    stand,
                    foot + Vec3::Y * 0.095,
                    vec3(0.34, 0.19, 0.31),
                    BASALT,
                );
            }
            m.block(stand, -Vec3::Y * 0.78, vec3(0.68, 0.22, 0.19), IRON);
            m.ring(stand, metal, 0.217, 0.086, 0., 0.11);
        }
        m.turn(
            bearing,
            IRON,
            24,
            &[(0.004, -0.87), (0.139, -0.85), (0.139, 0.85), (0.004, 0.87)],
        );
        // Races, dust covers and a rear cap. The axle exits the fixed
        // stands on each side, so the bronze collars can actually rotate.
        for sign in [-1., 1.] {
            let face = bearing * Mat4::from_rotation_y(if sign > 0. { 0. } else { PI });
            m.turn(
                face,
                VERDIGRIS,
                24,
                &[
                    (0.162, 0.828),
                    (0.161, 0.858),
                    (0.108, 0.913),
                    (0.002, 0.918),
                ],
            );
            m.ring(face, metal, 0.123, 0.025, 0.907, 0.014);
            m.turn(
                face,
                metal,
                8,
                &[(0.08, 0.917), (0.08, 0.96), (0.056, 0.978), (0.002, 0.978)],
            );
            for x in [-0.66, 0.66] {
                m.block(
                    face,
                    vec3(x, -HUB.y + 0.212, 0.71),
                    vec3(0.29, 0.054, 0.28),
                    metal,
                );
            }
        }
        let switch = Mat4::from_translation(LEVER);
        m.turn(
            switch,
            metal,
            24,
            &[(0.121, -0.14), (0.166, 0.), (0.106, 0.021), (0.002, 0.02)],
        );
        m.ring(switch, PEARL, 0.139, 0.025, 0.011, 0.012);
        // The falling sheet narrows into separate fluted veils as the
        // water accelerates between the lip and the catch basin.
        let finish = Finish(
            "flow",
            Paint::new(self.water, 0.11, 0.21, 0.48, 0.).alpha(0.51),
        );
        let travel = [LIP, impact()].map(|s| (s + HALF_RUN) / SPEED);
        for i in 0..19 {
            let width = 0.85 + hash(97 + i) * 0.257;
            m.ribbon(
                finish,
                18,
                [0., width].map(|j| (i as f32 + j) / 19.),
                travel,
                |u| {
                    let t = airtime() * u;
                    let p = vec3(LIP + SPEED * t, HIGH - 4.905 * t * t, R);
                    [0., width].map(|j| {
                        let lane = 2. * (i as f32 + j) / 19. - 1.;
                        p + vec3(
                            (0.029 * (u * 8. + lane * 12.).sin() + 0.035 * lane * lane)
                                * (PI * u).sin(),
                            0.,
                            WIDTH * lane * (1. - 0.35 * u),
                        )
                    })
                },
            );
        }
        let fringe = Finish(
            "foam",
            Paint::new(self.water, 0.14, 0.07, 0., 0.).alpha(0.62),
        );
        // Short tongues peel off the standing wave. Their roots span
        // the jet and their tips return to the trough under gravity.
        for i in 0..18 {
            let lane = (i as f32 + 0.5) / 18. - 0.5;
            let vy = 1.13 + 0.89 * hash(i + 71);
            let distance = 0.14 + 0.46 * hash(i + 97);
            let width = 0.024 + 0.031 * hash(i + 433);
            m.ribbon(
                fringe,
                8,
                [i as f32, i as f32 + 0.97],
                [0., vy / 4.905],
                |u| {
                    let p = vec3(
                        impact() + distance * u,
                        LOW + u * (1. - u) * vy * vy / 4.905,
                        R + lane * (0.72 + 0.32 * u),
                    );
                    [-1., 1.].map(|side| p + Vec3::Z * (width * side * (1. - 0.68 * u)))
                },
            );
        }
        // Water shed outside the rim falls freely once more after it has
        // followed the convex face of the paddle. Its lower end is in the pool.
        for i in 0..19 {
            let lane = (i as f32 + hash(724 + i)) * 0.042 - 0.397;
            let radius = 1.152 + 0.055 * hash(956 + i);
            let begin = 1.077 + 0.057 * hash(i + 38);
            let reach = ((HUB.y - LOW) / 4.905).sqrt();
            m.ribbon(
                fringe,
                20,
                [i as f32, i as f32 + 0.97],
                [0., reach + 0.42],
                |u| {
                    let angle = begin * (1. - u * 2.).max(0.);
                    let t = (u * 2. - 1.).max(0.) * reach;
                    let centre = HUB
                        + vec3(
                            radius * angle.cos() + 0.27 * t,
                            radius * angle.sin() - 4.905 * t * t,
                            lane,
                        );
                    [-1., 1.].map(|s| centre + Vec3::Z * s * (0.037 - 0.014 * u))
                },
            );
        }
    }
    fn wheel(&self, m: &mut Carving) {
        let metal = self.brass();
        for i in 0..PADDLES {
            let arm = Mat4::from_rotation_z(i as f32 * TAU / PADDLES as f32);
            let scoop = arm * scoop();
            // The scoops have a curled lip and a broad wet throat.
            for offset in [-0.018, 0.018] {
                m.band(WOOD, 5, |t| {
                    [-0.475, 0.475].map(|z| scoop.transform_point3(blade(t) + vec3(offset, 0., z)))
                });
                m.block(
                    scoop,
                    blade(if offset < 0. { 0. } else { 1. }),
                    vec3(0.058, 0.025, 0.999),
                    metal,
                );
            }
            for sign in [-1., 1.] {
                let flange = arm * Mat4::from_translation(Vec3::Z * (0.488 * sign));
                let edge = scoop * Mat4::from_translation(Vec3::Z * (0.461 * sign));
                m.band(VERDIGRIS, 5, |t| {
                    [-0.025, 0.025].map(|x| edge.transform_point3(blade(t) + Vec3::X * x))
                });
                if i % 2 == 0 {
                    m.block(flange, Vec3::Y * 0.546, vec3(0.071, 0.83, 0.071), IRON);
                    // Branch each spoke to a pair of swept gussets with a
                    // slim open slot through which the other race is visible.
                    for side in [-1., 1.] {
                        let gusset = |t: f32| {
                            let ang = side * (0.195 * t * t - 0.075 * t);
                            let r = 0.213 + 0.69 * t;
                            vec3(r * ang.sin(), r * ang.cos(), sign * 0.037)
                        };
                        m.band(metal, 6, |t| {
                            [-1., 1.].map(|k| {
                                flange.transform_point3(
                                    gusset(t) + Vec3::X * (k * (0.014 + 0.012 * t * t)),
                                )
                            })
                        });
                    }
                }
                let bolt = flange * Mat4::from_translation(Vec3::Y * 0.952);
                let bolt = bolt * Mat4::from_rotation_y(if sign > 0. { 0. } else { PI });
                m.turn(
                    bolt,
                    if i == 0 { PEARL } else { metal },
                    6,
                    &[
                        (0.047, 0.047),
                        (0.047, 0.075),
                        (0.029, 0.091),
                        (0.001, 0.091),
                    ],
                );
            }
        }
        for sign in [-1., 1.] {
            let z = 0.49 * sign;
            let origin = Mat4::IDENTITY;
            m.ring(origin, VERDIGRIS, 1.025, 0.156, z, 0.047);
            for (r, w) in [(1.043, 0.045), (0.902, 0.044), (0.54, 0.027)] {
                m.turn(
                    origin,
                    metal,
                    48,
                    &[
                        (r - w, z - 0.044),
                        (r - w * 0.5, z - 0.062),
                        (r, z - 0.047),
                        (r, z + 0.047),
                        (r - w * 0.5, z + 0.062),
                        (r - w, z + 0.044),
                        (r - w, z - 0.044),
                    ],
                );
            }
            m.ring(origin, IRON, 0.263, 0.124, z, 0.066);
            m.ring(origin, metal, 0.221, 0.068, z, 0.074);
        }
    }
}

struct PartPoses {
    id: u64,
    mesh: Rc<Asset>,
    poses: Vec<Mat4>,
}

impl PartPoses {
    fn new(carving: Carving) -> Self {
        Self {
            id: mesh_id(),
            mesh: Rc::new(carving.0),
            poses: vec![],
        }
    }
    fn draw(&self, b: &mut Batch, time: f32) {
        b.mover_with(
            self.id,
            self.mesh.clone(),
            self.poses.iter().copied(),
            [time, 0., 0., -2.],
        );
    }
}
struct WaterCache {
    palette: [u32; 3],
    set: PartPoses,
    wheel: PartPoses,
    ripples: PartPoses,
    pose: Option<(Mat4, f64)>,
    spray: Vec<LightPoint>,
    drains: [Vec3; WEIRS.len()],
}

impl WaterCache {
    fn new(w: &WaterLoop) -> Self {
        let mut set = Carving::default();
        w.court(&mut set);
        w.arcade(&mut set);
        w.trough(&mut set, true);
        w.trough(&mut set, false);
        let drains = w.weirs(&mut set);
        w.joint(&mut set);
        w.headrace(&mut set);
        let mut wheel = Carving::default();
        w.wheel(&mut wheel);
        // The wheel is the only carving in axle space. Carry its signed
        // angular speed in the unused U so light stays fixed at the spill.
        for part in &mut wheel.0.parts {
            for vertex in &mut part.vertices {
                vertex.uv[0] = -WHEEL_SPEED as f32;
            }
        }
        let mut ripples = Carving::default();
        let bright = Finish(
            "crystal",
            Paint::new(0xbcffff, 0.14, 0.17, 0.74, 0.).alpha(0.62),
        );
        ripples.band(bright, 4, |t| {
            let r = 0.018 + (t * PI).sin() * 0.48;
            [-r, r].map(|s| vec3(t - 0.5, 0.04 * (t * PI).sin(), s + 0.24 * (t * TAU).sin()))
        });
        Self {
            palette: [w.stone, w.brass, w.water],
            set: PartPoses::new(set),
            wheel: PartPoses::new(wheel),
            ripples: PartPoses::new(ripples),
            pose: None,
            spray: vec![],
            drains,
        }
    }

    fn pose(&mut self, base: Mat4, time: f64) {
        if self.pose == Some((base, time)) {
            return;
        }
        self.pose = Some((base, time));
        self.set.poses.clear();
        self.set.poses.push(base);
        self.wheel.poses.clear();
        // The jet hits the right-hand paddles, turning the wheel clockwise
        // as seen from the steps. All speeds follow the same signed clock.
        let angle = (-time * WHEEL_SPEED).rem_euclid(std::f64::consts::TAU) as f32;
        self.wheel
            .poses
            .push(base * Mat4::from_rotation_translation(Quat::from_rotation_z(angle), HUB));
        let scale = base.x_axis.truncate().length();
        self.spray.clear();
        let mut point = |p, c, d: f32| {
            // Reserve the range below -8 for glints on our own clock.
            let size = if d < 0. { d * scale - 8. } else { d * scale };
            self.spray
                .push(LightPoint::new(base.transform_point3(p), c, size));
        };
        self.ripples.poses.clear();
        let now = time.rem_euclid(lap() as f64) as f32;
        let foam = vec3(0.48, 0.69, 1.);
        let jewels = [
            vec3(1., 0.015, 0.033),
            vec3(0.076, 0.87, 0.26),
            vec3(0.061, 0.20, 1.),
            vec3(0.8, 0.74, 1.),
        ];
        for i in 0..192 {
            let t = now + lap() * (i as f32 + hash(i)) / 192.;
            let (p, n, v) = parcel(t);
            let speed = v.length();
            let falling = (-v.y / 7.2).clamp(0., 1.);
            let along = v / speed;
            let up = n.cross(along);
            let lane = (hash(i + 529) - 0.5) * (WIDTH * 1.93);
            let head = p + up * 0.012 + n * lane * (1. - 0.35 * falling);
            let len = (0.021 + 0.112 * hash(i + 312)) * speed / SPEED;
            let width = 0.004 + 0.026 * hash(i + 703);
            let m = Mat4::from_cols(
                (along * len).extend(0.),
                (up * 0.06).extend(0.),
                (n * width).extend(0.),
                head.extend(1.),
            );
            self.ripples.poses.push(base * m);
            let sparkle =
                (0.5 + 0.5 * (now * TAU * 14. / lap() + TAU * hash(i + 411)).sin()).powi(4);
            if i % 3 == 0 {
                point(
                    head,
                    jewels[i % 4] * (0.29 + 5.7 * sparkle),
                    -(0.18 + 0.54 * hash(i + 94)),
                );
            } else if i % 2 == 0 {
                point(head, foam * (0.25 + sparkle), width * 0.63);
            }
        }
        // Two diverging wakes follow the ruby, even across the seam.
        let ruby = vec3(1., 0.012, 0.028);
        for i in 0..32 {
            let age = i as f32 / 32.;
            let (p, n, v) = parcel(now - age * 0.52);
            let p = p + n.cross(v.normalize()) * 0.044;
            if i == 0 {
                point(p, ruby * 1.33, 0.46);
                point(p + Vec3::Y * 0.116, vec3(1., 0.15, 0.29) * 5.9, -0.69);
            }
            for side in [-1., 1.] {
                let offset = age * (0.24 + 0.072 * hash(i + 75));
                point(
                    p + n * (side * offset),
                    ruby * (1. - age) * 0.81,
                    0.077 + 0.054 * (1. - age),
                );
            }
        }
        // Lock bursts to the instant a curved blade crosses the jet. Give
        // each drop three blade periods to finish its ballistic flight.
        let contact = parcel((HALF_RUN + LIP) / SPEED + 0.411).0;
        let catch = vec3(impact(), LOW, R);
        let tip = scoop().transform_point3(blade(1.));
        let radial = contact - HUB;
        let strike = f64::from(tip.y.atan2(tip.x) - radial.y.atan2(radial.x)) / WHEEL_SPEED;
        let pitch = std::f64::consts::TAU / (PADDLES as f64 * WHEEL_SPEED);
        let arc = ((time - strike) / pitch).rem_euclid(1.) as f32;
        let pulse = (0.5 + 0.5 * (TAU * (arc - 0.07)).cos()).powi(4);
        for side in [-1., 1.] {
            point(
                contact + Vec3::Z * (0.446 * side),
                foam * (0.44 + 3.9 * pulse),
                -0.61,
            );
        }
        for i in 0..192 {
            let wheel = i < 72;
            let from = if wheel { contact } else { catch };
            let vy = if wheel { 0.52 } else { 0.98 } + 1.66 * hash(i + 41);
            let duration = (vy + (vy * vy + 19.62 * (from.y - LOW)).sqrt()) / 9.81;
            let t = if wheel {
                let start =
                    strike + (i % 3) as f64 * pitch + 0.074 * f64::from(hash(i + 113) - 0.5);
                (time - start).rem_euclid(3. * pitch) as f32
            } else {
                (time + f64::from(hash(i + 113))).rem_euclid(f64::from(duration)) as f32
            };
            if t >= duration {
                continue;
            }
            let phase = t / duration;
            let dx = if wheel {
                catch.x - contact.x + hash(i + 881) * 0.81
            } else {
                hash(i + 881) * 0.94 - 0.16
            };
            let lane = (hash(i + 19) - 0.5) * 0.78;
            let p = from + vec3(dx * phase, t * (vy - 4.905 * t), lane * (1. + 0.43 * phase));
            let near_surface = (2. * phase - 1.).powi(2);
            let light = jewels[i % 4].lerp(foam, 0.58)
                * (0.91 + hash(i + 315) * 2.52)
                * (0.46 + 0.54 * near_surface);
            point(
                p,
                light,
                if i % 11 == 0 {
                    -0.32
                } else {
                    0.007 + hash(i + 84) * 0.014
                },
            );
        }
        // Suspended spray rises and expands after the heavy drops land.
        // Fade both ends so the animation can run in either direction.
        for i in 0..48 {
            let wheel = i % 3 == 0;
            let origin = if wheel { contact } else { catch };
            let age = (time * (0.67 + f64::from(hash(i + 43)) * 0.48) + f64::from(hash(i + 923)))
                .rem_euclid(1.) as f32;
            let drift = vec3(
                0.11 + 0.41 * hash(i + 373),
                0.23 + 0.48 * hash(i + 107),
                (hash(i + 74) - 0.5) * 0.67,
            );
            let p = origin + drift * age + Vec3::Z * (hash(i + 235) - 0.5) * 0.89;
            let glow = foam.lerp(jewels[i % 4], 0.29) * (PI * age).sin().powi(2);
            point(p, glow * 0.114, 0.37 + 0.93 * age);
        }
        for (k, &drain) in self.drains.iter().enumerate() {
            for i in 0..11 {
                let seed = i + k * 37;
                let vy = 0.68 + hash(seed + 21) * 1.37;
                let u = (time * f64::from(4.905 / vy) + f64::from(hash(seed + 32))).rem_euclid(1.)
                    as f32;
                let (s, c) = (TAU * hash(seed + 83)).sin_cos();
                let r = 0.04 + 0.31 * u;
                let p = drain + vec3(s * r, u * (1. - u) * vy * vy / 4.905, c * r);
                let energy = (PI * u).sin() * (0.59 + hash(seed + 301));
                let diameter = if i < 2 { -0.35 } else { 0.016 };
                point(p, foam * energy, diameter);
                if i == 0 {
                    point(p, foam * (0.19 * energy), 0.62);
                }
            }
        }
        // A prismatic scatter runs over the lip with the same clock. No
        // camera dependence or independent source of time while paused.
        for i in 0..88 {
            let t = now + lap() * (i as f32 + hash(i + 549)) / 88.;
            let (p, n, v) = parcel(t);
            if v.y < -0.3 {
                continue;
            }
            let drift = (0.5 + 0.5 * (t * TAU * 10. / lap() + hash(i + 81) * TAU).sin()).powi(5);
            let side = if i % 2 == 0 { 1. } else { -1. };
            point(
                p + n * (0.643 * side) + Vec3::Y * 0.06,
                jewels[(i / 2) % 4] * (0.55 + 9.6 * drift),
                -(0.29 + 0.88 * hash(i + 62)),
            );
        }
        for i in 0..62 {
            let u = (i as f32 / 62. + now / lap() * 8.).fract();
            let lane = 2. * hash(i + 963) - 1.;
            let weight = (u * PI).sin().powi(2);
            let glint = (0.5 + 0.5 * (u * TAU * 3. + TAU * hash(i + 177)).cos()).powi(3);
            let bead = fold(u, lane);
            if i % 3 == 0 {
                // Sheets of atomised water curl away from the two turns.
                let lift = (TAU * u).sin().powi(2);
                let p = bead + vec3(0.13 * lane, 0.21, -0.19 * lane) * lift;
                point(p, foam * (0.083 * lift), 0.69 + 0.34 * lift);
            } else {
                point(
                    bead,
                    jewels[i % 4] * weight * (0.42 + 8.9 * glint),
                    -(0.21 + 0.62 * hash(i + 14)),
                );
            }
        }
    }
}

/// Keep one per visit. Rendering a second view or freezing a photograph
/// at the same instant does not tick the clock or regenerate any mesh.
#[derive(Default)]
pub struct WaterClock {
    seconds: f64,
    cache: RefCell<Option<WaterCache>>,
}

impl WaterClock {
    pub fn step(&mut self, w: &WaterLoop, dt: f32) {
        if dt.is_finite() && dt > 0. && w.flow.is_finite() {
            self.seconds += f64::from(w.flow) * f64::from(dt);
        }
    }
    pub fn draw(&self, w: &WaterLoop, b: &mut Batch, points: &mut Vec<LightPoint>, dt: f32) {
        let seconds = self.seconds + f64::from(w.flow) * f64::from(dt);
        let mut slot = self.cache.borrow_mut();
        if slot
            .as_ref()
            .is_none_or(|c| c.palette != [w.stone, w.brass, w.water])
        {
            *slot = Some(WaterCache::new(w));
        }
        let cache = slot.as_mut().unwrap();
        let base = w.base();
        cache.pose(base, seconds);
        cache.set.draw(b, seconds as f32);
        cache.wheel.draw(b, seconds as f32);
        cache.ripples.draw(b, seconds as f32);
        let prior = points.len();
        points.extend_from_slice(&cache.spray);

        // A ruby float remains trackable in bright daylight, when the
        // aureole by itself is easily lost in reflections off the trough.
        let (p, n, v) = parcel(seconds.rem_euclid(lap() as f64) as f32);
        let up = n.cross(v.normalize());
        let float = base
            * Mat4::from_rotation_translation(Quat::from_rotation_arc(Vec3::Y, up), p + up * 0.063);
        let ruby = Paint::new(0xd3041c, 0.08, 0.81, 0.147, 0.);
        for (shape, size, paint) in [
            (Shape::Sphere, vec3(0.11, 0.127, 0.11), ruby),
            (Shape::Cylinder, vec3(0.111, 0.012, 0.111), w.brass().1),
        ] {
            b.moving(
                shape,
                float * Mat4::from_scale(size),
                paint,
                [0., 0., 0., -1.],
            );
        }

        // The toggle follows the commanded flow even while time is paused.
        let handle = base
            * Mat4::from_rotation_translation(
                Quat::from_rotation_z(-0.97 * w.flow.clamp(-1., 1.)),
                LEVER + Vec3::Z * 0.052,
            );
        b.moving(
            Shape::Block,
            handle * transform(Vec3::Y * 0.113, vec3(0.052, 0.262, 0.067), Quat::IDENTITY),
            w.brass().1,
            [0., 0., 0., -1.],
        );
        b.moving(
            Shape::Gem,
            handle * transform(Vec3::Y * 0.246, Vec3::splat(0.081), Quat::IDENTITY),
            PEARL.1,
            [0., 0., 0., -1.],
        );
        points.push(LightPoint::new(
            handle.transform_point3(Vec3::Y * 0.246),
            vec3(0.81, 0.51, 0.1),
            0.29 * w.scale,
        ));
        for p in &mut points[prior..] {
            p.pos[3] = 0.5;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Mesh;

    #[test]
    fn course_descends_to_a_higher_start_and_crosses_the_wheel() {
        let mut last = parcel(0.).0;
        let mut touch = false;
        for i in 1..4096 {
            let (p, n, v) = parcel(lap() * i as f32 / 4096.);
            assert!(p.y < last.y && p.distance(last) < 0.035);
            assert!(n.dot(v).abs() < 1e-5 && v.y < 0.);
            if (0.41..1.02).contains(&(p.x - HUB.x)) && (0.98..1.12).contains(&p.distance(HUB)) {
                touch = true;
            }
            last = p;
        }
        assert!(touch);
        let (start, n, v) = parcel(lap());
        assert!(last.xz().distance(start.xz()) < 0.01 && start.y - last.y > 4.);
        assert_eq!(n, Vec3::NEG_Z);
        assert!((v.x + SPEED).abs() < 1e-5);
        assert!((impact() - HUB.x) > 1.16 && (impact() - HUB.x) < 1.36);
    }

    #[test]
    fn stair_to_lever_and_underpass_are_clear_at_both_scale_limits() {
        for (scale, yaw) in [(0.9, 37.), (1., 0.), (2., -120.)] {
            let w = WaterLoop {
                scale,
                yaw,
                ..Default::default()
            };
            let world = |p: Vec2| w.base().transform_point3(vec3(p.x, 0., p.y)).xz();
            let (start, _) = w.spawn();
            let mut head = w.ground(start).unwrap();
            assert!((head - w.base_y - RISE * STEPS as f32 * scale).abs() < 1e-5);
            let mut p = start;
            for q in [
                vec2(2.9, 4.85),
                vec2(HUB.x, 4.85),
                vec2(-7.26, 4.85),
                vec2(-7.26, -1.14),
                vec2(0., -1.14),
            ] {
                let from = p;
                for i in 1..=256 {
                    let next = from.lerp(world(q), i as f32 / 256.);
                    let ground = w
                        .ground(next)
                        .unwrap_or_else(|| panic!("blocked near {q:?}, {scale}, {i}"));
                    assert!((ground - head).abs() <= next.distance(p) + 1e-5);
                    head = ground;
                    p = next;
                }
                if q.x == HUB.x {
                    assert!(p.distance(w.lever().xz()) < 1.05);
                }
            }
            for (p, _) in (0..=PIERS).map(pier) {
                assert!(w.ground(world(p.xz())).is_none());
            }
            for p in [
                HUB.xz(),
                vec2(STRAIGHT + R, 0.),
                vec2(HALF, 0.),
                vec2(1., FRONT),
            ] {
                assert!(w.ground(world(p)).is_none());
            }
        }
    }

    #[test]
    fn folded_light_meets_both_mouths_and_clears_the_walk() {
        for lane in [-1., -0.5, 0., 0.5, 1.] {
            for (u, (mouth, side)) in [(0., run(false, HALF_RUN)), (1., run(true, 0.))] {
                assert!(fold(u, lane).distance(mouth + side * WIDTH * lane) < 0.00001);
            }
            let w = WaterLoop {
                scale: 0.9,
                ..Default::default()
            };
            for step in 0..=128 {
                let q = fold(step as f32 / 128., lane);
                let xz = w.base().transform_point3(q).xz();
                assert!(w.ground(xz).is_none() || q.y * w.scale > 1.81);
            }
        }
    }

    #[test]
    fn low_bank_is_reachable_from_the_steps() {
        for scale in [0.9, 1., 2.] {
            let w = WaterLoop {
                scale,
                yaw: 51.,
                ..Default::default()
            };
            let world = |p: Vec2| w.base().transform_point3(vec3(p.x, 0., p.y)).xz();
            let (mut p, _) = w.spawn();
            for next in [vec2(7.1, 5.1), vec2(7.1, -3.86), vec2(4.57, -3.86)] {
                let q = world(next);
                for i in 0..=128 {
                    assert!(w.ground(p.lerp(q, i as f32 / 128.)).is_some());
                }
                p = q;
            }
            let edge = vec2(STRAIGHT, 0.);
            let approach =
                edge + (vec2(4.57, -3.86) - edge).normalize() * (R + 0.69 + 0.23 / scale);
            assert!(w.ground(world(approach + vec2(0.01, -0.01))).is_some());
            assert!(w.ground(world(approach - vec2(0.01, -0.01))).is_none());
        }
    }

    #[test]
    fn invalid_recipes_fail_before_rendering() {
        let good = WaterLoop::default();
        assert_eq!(serde_json::from_str::<WaterLoop>("{}").unwrap(), good);
        assert!(serde_json::from_str::<WaterLoop>(r#"{"speed":1}"#).is_err());
        good.validate().unwrap();
        for bad in [
            WaterLoop { scale: 0., ..good },
            WaterLoop {
                flow: f32::NAN,
                ..good
            },
            WaterLoop {
                flow: -4.01,
                ..good
            },
            WaterLoop {
                water: 0x1000000,
                ..good
            },
            WaterLoop {
                center: [f32::INFINITY, 0.],
                ..good
            },
        ] {
            assert!(bad.validate().is_err());
        }
    }

    #[test]
    fn reversal_restores_every_pose_and_keeps_stable_mesh_ids() {
        let mut w = WaterLoop::default();
        let mut clock = WaterClock::default();
        let capture = |clock: &WaterClock, w: &WaterLoop| {
            let mut b = Batch::default();
            let mut points = vec![];
            clock.draw(w, &mut b, &mut points, 0.);
            let mut ids = vec![];
            let mut poses = vec![];
            for (&key, instances) in b.opaque.iter().chain(b.alpha.iter()) {
                if let Shape::Moving(id, _, _) = key {
                    ids.push(id);
                    for pose in instances {
                        assert_eq!(pose.motion, [clock.seconds as f32, 0., 0., -2.]);
                        poses.push(pose.transform);
                    }
                }
            }
            assert!(points.iter().all(|q| q.pos[3] == 0.5));
            // The last light marks the switch, whose position follows the command.
            points.pop().unwrap();
            (
                ids,
                poses,
                points
                    .into_iter()
                    .map(|q| (q.pos, q.rgba))
                    .collect::<Vec<_>>(),
            )
        };
        let original = capture(&clock, &w);
        clock.step(&w, 0.625);
        let moving = capture(&clock, &w);
        assert_eq!(original.0, moving.0);
        assert_ne!(original.1, moving.1);
        assert_ne!(original.2, moving.2);
        w.flow = 0.;
        clock.step(&w, 180.);
        assert!(moving == capture(&clock, &w));
        w.flow = -1.;
        clock.step(&w, 0.625);
        assert!(original == capture(&clock, &w));
        w.yaw = 45.;
        assert_eq!(original.0, capture(&clock, &w).0);
        w.water = 0x189a44;
        assert_ne!(original.0, capture(&clock, &w).0);
    }

    #[test]
    fn geometry_and_streamline_clocks_are_finite_and_bounded() {
        let w = WaterLoop::default();
        let mut b = Batch::default();
        let mut lights = vec![];
        WaterClock::default().draw(&w, &mut b, &mut lights, 0.);
        let mut triangles = 0;
        let mut water = 0;
        for (&key, poses) in b.opaque.iter().chain(b.alpha.iter()) {
            let mesh = Mesh::make(key, &b);
            triangles += mesh.indices.len() / 3 * poses.len();
            assert!(
                poses
                    .iter()
                    .all(|p| p.transform.is_finite() && p.motion[3] < 0.)
            );
            for v in mesh.vertices {
                assert!(Vec3::from(v.position).is_finite());
                assert!(Vec3::from(v.normal).is_normalized());
                if v.params[3] == 115. {
                    water += 1;
                    let (center, side, _) = parcel(v.uv[1].min(lap() - 0.00001));
                    let d = Vec3::from(v.position) - center;
                    assert!(
                        (d - side * side.dot(d)).length() < 0.088,
                        "p={:?}, uv={:?}, expect={center:?}",
                        v.position,
                        v.uv
                    );
                }
            }
        }
        assert!(water > 2000);
        assert!((6000..38000).contains(&triangles));
        assert!((200..650).contains(&lights.len()));
    }
}
