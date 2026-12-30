//! Three perpendicular galleries joined by walkable quarter-pipes. A lap
//! transports local up from +Y to +Z to +X and home. Both the surface and
//! the camera sample the same frame, including at the join between floors.
use crate::{
    geometry::{Batch, Paint, Shape, at, hash, mesh_id},
    stage::{Camera, LightPoint},
};
use dream_scenery::{
    Asset, Part, Vertex,
    vista::{Bend, RANGE},
};
use glam::{EulerRot, Mat4, Quat, Vec2, Vec3, Vec3Swizzles, vec2, vec3};
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    f32::consts::{FRAC_PI_2, PI, TAU},
    rc::Rc,
};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Strata {
    pub center: [f32; 2],
    pub base_y: f32,
    pub radius: f32,
    pub width: f32,
    pub yaw: f32,
    pub seed: u32,
    pub stone: u32,
    pub brass: u32,
    pub snow: f32,
    pub guests: u8,
}
impl Default for Strata {
    fn default() -> Self {
        Self {
            center: [30., -53.],
            base_y: 62.,
            radius: 8.,
            width: 6.4,
            yaw: 0.,
            seed: 41,
            stone: 0x211218,
            brass: 0xbf8750,
            snow: 1.,
            guests: 12,
        }
    }
}

const START: f32 = 0.69;
const ARCH: f32 = 0.4;
const RAIL: f32 = 0.135;
const POST: f32 = 0.21;
const BODY: f32 = 0.23;
// Quintic Hermite quarter-turn. Tangent speed 1.5, zero curvature at
// both ends. The frame therefore stops yawing before gravity starts to
// turn. Offsetting the lane by x scales its length by 1 + curvature*x.
fn turn(t: f32) -> (f32, f32, f32) {
    (
        t * (1.5 + t * t * (1. + t * (-3. + 1.5 * t))),
        1.5 + t * t * (3. + t * (-12. + 7.5 * t)),
        6. * t * (1. - t) * (1. - 5. * t),
    )
}

impl Strata {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !self.center.iter().all(|p| p.abs() <= 96.)
            || !(24. ..=96.).contains(&self.base_y)
            || !(-720. ..=720.).contains(&self.yaw)
        {
            return Err("Use x,z within ±96 m, base_y between 24 and 96 m and yaw within ±720°.");
        }
        if !(7. ..=12.).contains(&self.radius)
            || !(5. ..=8.).contains(&self.width)
            || !(0. ..=2.).contains(&self.snow)
        {
            return Err("Use a radius of 7–12 m, width of 5–8 m and snow from 0 to 2.");
        }
        if self.guests > 18 {
            return Err("Choose zero to eighteen gallery guests.");
        }
        if self.stone > 0xffffff || self.brass > 0xffffff {
            return Err("Use six-digit RGB tints for stone and brass.");
        }
        Ok(())
    }

    pub fn spawn(&self) -> (Vec2, f32) {
        (self.landing(0, START, 0.), 0.)
    }
    /// t traverses the flat gallery between two bends. Lane is a signed
    /// distance in metres from the carpet centre, positive towards the suites.
    pub fn landing(&self, floor: usize, t: f32, lane: f32) -> Vec2 {
        vec2(lane, (START - (2. * floor as f32 + t)) * self.span())
    }
    pub fn lap(&self) -> f32 {
        6. * self.span()
    }
    fn span(&self) -> f32 {
        1.61 * self.radius
    }
    fn domain(&self, p: Vec2) -> f32 {
        (START - p.y / self.span()).rem_euclid(6.)
    }
    fn origin(&self) -> Mat4 {
        at(
            vec3(self.center[0], self.base_y, self.center[1]),
            self.yaw.to_radians(),
        ) * Mat4::from_translation(vec3(-self.radius, 0., -self.radius))
    }
    // The even spans are flat. The odd spans turn at their outside edge,
    // with a fixed transverse axis pointing out from the common corner.
    fn section(&self, u: f32) -> (Mat4, f32, f32) {
        let i = u.floor() as usize;
        let t = u.fract();
        let (a, da, dda) = turn(t);
        let (b, db, ddb) = turn(1. - t);
        let speed = da.hypot(db);
        let (pos, right, up, k) = if i.is_multiple_of(2) {
            (
                vec3(1. + a, 0., 1. + b),
                vec3(db, 0., da) / speed,
                Vec3::Y,
                -(dda * db + ddb * da) / speed.powi(3),
            )
        } else {
            (
                vec3(2., 1. - b, 1. - a),
                Vec3::X,
                vec3(0., da, db) / speed,
                0.,
            )
        };
        let cycle = |v: Vec3| match i / 2 {
            1 => v.zxy(),
            2 => v.yzx(),
            _ => v,
        };
        let frame = Mat4::from_cols(
            cycle(right).extend(0.),
            cycle(up).extend(0.),
            cycle(right.cross(up)).extend(0.),
            cycle(pos * self.radius).extend(1.),
        );
        (frame, speed, k)
    }
    fn scale(&self, p: Vec2) -> f32 {
        let (_, speed, k) = self.section(self.domain(p));
        speed * (self.radius + k * p.x) / self.span()
    }
    pub fn advance(&self, p: Vec2, delta: Vec2) -> Vec2 {
        let limit = self.width * 0.5 - RAIL - POST - BODY;
        let x = (p.x + delta.x).clamp(-limit, limit);
        let mid = vec2(0.5 * (p.x + x), p.y + 0.5 * delta.y / self.scale(p));
        vec2(x, p.y + delta.y / self.scale(mid))
    }
    pub fn frame(&self, p: Vec2, height: f32) -> Mat4 {
        self.origin()
            * self.section(self.domain(p)).0
            * Mat4::from_translation(vec3(p.x, height, 0.))
    }
    pub fn world_camera(&self, local: Camera) -> Camera {
        let m = self.frame(local.p, local.eye);
        let q = Quat::from_mat4(&m)
            * Quat::from_euler(EulerRot::YXZ, local.yaw, local.pitch, local.roll);
        let (yaw, pitch, roll) = q.as_dquat().normalize().to_euler(EulerRot::YXZ);
        Camera {
            p: vec2(m.w_axis.x, m.w_axis.z),
            eye: m.w_axis.y,
            yaw: yaw as f32,
            pitch: pitch as f32,
            roll: roll as f32,
        }
    }
    pub fn above(mut self, bend: Bend) -> Self {
        if bend.bend[2] > 0. {
            let (p, e) = bend.bounds(Vec3::Y * 6., vec3(RANGE, 22., RANGE));
            self.base_y = self.base_y.max(p.y + e.y + 3.1 * 6.7 - self.radius + 2.);
        }
        self
    }
}

const INK: Paint = Paint::new(0x1b1316, 0.39, 0.16, 0.02, 65.);
const MAHOGANY: Paint = Paint::new(0x391419, 0.34, 0.17, 0.034, 65.);
const PEARL: Paint = Paint::new(0x785037, 0.34, 0.28, 0.08, 0.);
const OPAL: Paint = Paint::new(0xffbb8d, 0.21, 0.12, 4.9, 0.);
const TONES: [u32; 3] = [0x811521, 0x79192a, 0x85182e];

struct Galleries {
    recipe: Strata,
    deck: Rc<Asset>,
    id: u64,
    trim: Batch,
    lamps: Vec<LightPoint>,
}
thread_local! {
    static LAST:RefCell<Option<Galleries>>=const{RefCell::new(None)};
}

// Extrude a profile in the same tangent frame used for feet. Adjacent
// strips share endpoints, and the carpet is inset flush with the stone.
fn sweep(asset: &mut Asset, frames: &[Mat4], kind: &str, paint: Paint, start: Vec2, end: Vec2) {
    let index = asset
        .parts
        .iter()
        .position(|p| p.material == kind && p.color == paint.0 && p.emission == paint.1[2])
        .unwrap_or_else(|| {
            asset.parts.push(Part {
                material: kind.into(),
                color: paint.0,
                roughness: paint.1[0],
                metal: paint.1[1],
                emission: paint.1[2],
                vertices: vec![],
                indices: vec![],
            });
            asset.parts.len() - 1
        });
    let part = &mut asset.parts[index];
    let n = (end - start).perp().normalize().extend(0.);
    for (i, m) in frames.iter().enumerate() {
        let base = part.vertices.len() as u32;
        for (j, p) in [start, end].into_iter().enumerate() {
            part.vertices.push(Vertex {
                position: m.transform_point3(p.extend(0.)).into(),
                normal: m.transform_vector3(n).normalize().into(),
                uv: [j as f32, i as f32 / (frames.len() - 1) as f32],
            });
        }
        if i + 1 < frames.len() {
            part.indices
                .extend([base, base + 1, base + 2, base + 1, base + 3, base + 2]);
        }
    }
}

fn put(b: &mut Batch, m: Mat4, shape: Shape, p: Vec3, size: Vec3, paint: Paint) {
    b.put(
        shape,
        m * Mat4::from_translation(p) * Mat4::from_scale(size),
        paint,
    );
}
fn block(b: &mut Batch, m: Mat4, p: Vec3, size: Vec3, paint: Paint) {
    put(b, m, Shape::Block, p, size, paint)
}

impl Strata {
    fn gilt(&self) -> Paint {
        Paint::new(self.brass, 0.22, 0.83, 0.085, 65.)
    }
    fn floor(&self, deck: &mut Asset, i: usize) {
        let frames: Vec<_> = (0..=48)
            .map(|j| self.section(i as f32 + j as f32 / 48.).0)
            .collect();
        let half = self.width * 0.5;
        let runner = half * 0.7;
        let gold = self.gilt();
        let stone = Paint::new(self.stone, 0.24, 0.27, 0.049, 0.);
        let rug = Paint::new(TONES[i / 2], 0.89, 0., 0.115, 0.);
        let mut band = |a: Vec2, b: Vec2, kind, mat| sweep(deck, &frames, kind, mat, a, b);
        band(vec2(-runner, 0.), vec2(runner, 0.), "runner", rug);
        band(vec2(half, -0.42), vec2(-half, -0.42), "stone", INK);
        for sign in [-1., 1.] {
            for (a, b, mat) in [
                (runner, runner + 0.019, gold),
                (runner + 0.019, runner + 0.06, MAHOGANY),
                (runner + 0.06, runner + 0.08, PEARL),
                (runner + 0.08, runner + 0.23, MAHOGANY),
                (runner + 0.23, runner + 0.27, gold),
                (runner + 0.27, half - 0.35, rug),
                (half - 0.35, half - 0.31, gold),
                (half - 0.31, half, stone),
            ] {
                band(vec2(sign * a, 0.), vec2(sign * b, 0.), "stone", mat);
            }
            let x = sign * half;
            for (a, b, mat) in [
                (-0.42, -0.32, stone),
                (-0.32, -0.28, gold),
                (-0.28, -0.04, INK),
                (-0.04, 0., gold),
            ] {
                band(vec2(x, a), vec2(x, b), "enamel", mat);
            }
            for (y, w, h, mat) in [
                (0.064, 0.127, 0.074, stone),
                (0.177, 0.055, 0.039, gold),
                (0.89, 0.042, 0.027, INK),
                (0.96, 0.061, 0.042, gold),
            ] {
                if sign > 0. && i.is_multiple_of(2) {
                    continue;
                }
                let x = sign * (half - RAIL);
                let corners = [
                    vec2(x - w, y - h),
                    vec2(x + w, y - h),
                    vec2(x + w, y + h),
                    vec2(x - w, y + h),
                    vec2(x - w, y - h),
                ];
                for a in corners.windows(2) {
                    band(a[0], a[1], "enamel", mat);
                }
            }
        }
        if i.is_multiple_of(2) {
            let x = half + 1.86;
            band(vec2(half, 0.), vec2(x, 0.), "velvet", rug);
            band(vec2(half, -0.42), vec2(x, -0.42), "stone", INK);
            band(vec2(half, 3.8), vec2(x, 3.8), "walnut", INK);
            band(vec2(half, 4.06), vec2(x, 4.06), "walnut", MAHOGANY);
            for (a, b, mat) in [
                (-0.45, 0.14, INK),
                (0.14, 0.18, gold),
                (0.18, 1.04, MAHOGANY),
                (1.04, 1.08, gold),
                (1.08, 3.77, stone),
                (3.77, 4.04, INK),
                (4.04, 4.10, gold),
                (4.10, 7.15, stone),
                (7.15, 7.4, INK),
                (7.4, 7.49, gold),
            ] {
                band(vec2(x, a), vec2(x, b), "stone", mat);
            }
            for (y, w, h, mat) in [
                (-0.118, 0.44, 0.298, INK),
                (3.95, 0.75, 0.15, stone),
                (7.54, 1.14, 0.13, MAHOGANY),
            ] {
                let x = if y > 7. { half + 0.85 } else { half + 0.22 };
                let corners = [
                    vec2(x - w, y - h),
                    vec2(x + w, y - h),
                    vec2(x + w, y + h),
                    vec2(x - w, y + h),
                    vec2(x - w, y - h),
                ];
                for a in corners.windows(2) {
                    band(a[0], a[1], "stone", mat);
                }
            }
        }
    }
    fn rail(&self, deck: &mut Asset, b: &mut Batch, lamps: &mut Vec<LightPoint>, i: usize) {
        let brass = self.gilt();
        let half = self.width * 0.5;
        for sign in [-1., 1.] {
            if sign > 0. && i.is_multiple_of(2) {
                continue;
            }
            for j in 0..=32 {
                if j == 32 && sign < 0. {
                    continue;
                }
                let m = self.section(i as f32 + j as f32 / 32.).0
                    * Mat4::from_translation(Vec3::X * (sign * (half - RAIL)));
                let large = j % 4 == 0;
                let r = if large { 0.097 } else { 0.028 };
                block(b, m, Vec3::Y * 0.52, vec3(r, 0.87, r), INK);
                if !large {
                    continue;
                }
                for (h, w, d, mat) in [
                    (0.113, 0.187, 0.19, INK),
                    (0.245, 0.131, 0.07, brass),
                    (0.86, 0.138, 0.088, brass),
                    (0.98, 0.158, 0.076, INK),
                ] {
                    block(b, m, Vec3::Y * h, vec3(w, d, w), mat);
                }
                if j % 8 != 0 {
                    continue;
                }
                self.lamp(
                    deck,
                    b,
                    lamps,
                    m * Mat4::from_translation(Vec3::Y * 1.01)
                        * Mat4::from_scale(Vec3::splat(0.71)),
                );
            }
        }
    }
    fn hotel(&self, deck: &mut Asset, b: &mut Batch, lamps: &mut Vec<LightPoint>, i: usize) {
        let gold = self.gilt();
        let wall = self.width * 0.5;

        let dressing = Paint::new(0x8b1424, 0.75, 0., 0.05, 64.);
        let bay = |t: f32| self.section(i as f32 + t).0 * at(Vec3::X * wall, -FRAC_PI_2);
        for j in 0..=5 {
            let m = bay(j as f32 / 5.);
            block(b, m, vec3(0., 3.68, -0.12), vec3(0.42, 7.76, 0.39), INK);
            for s in [-1., 1.] {
                block(
                    b,
                    m,
                    vec3(s * 0.132, 3.75, 0.091),
                    vec3(0.022, 7.5, 0.047),
                    gold,
                );
            }
            for h in [0., 3.74, 7.26] {
                block(b, m, vec3(0., h, 0.), vec3(0.57, 0.28, 0.58), MAHOGANY);
                block(b, m, vec3(0., h + 0.165, 0.), vec3(0.68, 0.062, 0.68), gold);
            }
            if j == 5 {
                continue;
            }
            let m = bay((j as f32 + 0.5) / 5.);
            for floor in [0., 3.85] {
                let back = if floor == 0. && j % 2 == 1 {
                    1.52
                } else {
                    0.16
                };
                let m = m * Mat4::from_translation(vec3(0., floor, -back));
                block(
                    b,
                    m,
                    vec3(0., 1.92, -0.54),
                    vec3(self.radius * 0.37 + 0.32, 3.84, 0.72),
                    INK,
                );
                let k = self.seed as usize + 6 * i + j * 2 + usize::from(floor > 0.);
                let light = 0.12 + 0.34 * hash(k);
                let pane = Paint::new(
                    if hash(k + 51) > 0.25 {
                        0xcd553c
                    } else {
                        0x903e3c
                    },
                    0.22,
                    0.32,
                    light,
                    63.,
                );
                if floor == 0. && j % 2 == 0 {
                    b.asset("door", 0, m * Mat4::from_translation(Vec3::Z * -0.074));
                    block(b, m, vec3(0., 2.92, -0.06), vec3(0.55, 0.39, 0.081), gold);
                    block(b, m, vec3(0., 2.92, -0.009), vec3(0.49, 0.34, 0.02), INK);
                    for n in 0..=i / 2 {
                        block(
                            b,
                            m,
                            vec3((n as f32 - i as f32 * 0.25) * 0.11, 2.92, 0.003),
                            vec3(0.028, 0.215, 0.02),
                            OPAL,
                        );
                    }
                    continue;
                }
                if floor == 0. {
                    self.salon(deck, b, lamps, m * Mat4::from_translation(Vec3::Z * 0.86));
                }
                block(b, m, vec3(0., 1.84, -0.113), vec3(2., 2.7, 0.29), INK);
                block(b, m, vec3(0., 1.86, 0.044), vec3(1.73, 2.41, 0.024), pane);
                for u in [-1., 1.] {
                    block(
                        b,
                        m,
                        vec3(u * 0.87, 1.85, 0.088),
                        vec3(0.104, 2.58, 0.11),
                        gold,
                    );
                    block(
                        b,
                        m,
                        vec3(u * 0.62, 1.87, 0.092),
                        vec3(0.31, 2.41, 0.058),
                        dressing,
                    );
                }
                for y in [0.62, 1.31, 2.39, 3.07] {
                    block(b, m, vec3(0., y, 0.08), vec3(1.69, 0.053, 0.04), INK);
                }
                block(b, m, vec3(0., 1.84, 0.088), vec3(0.053, 2.46, 0.042), INK);
                block(b, m, vec3(0., 0.51, 0.04), vec3(2.18, 0.17, 0.35), PEARL);
                lamps.push(LightPoint::new(
                    m.transform_point3(vec3(0., 1.86, 0.13)),
                    vec3(0.86, 0.092, 0.027) * light,
                    2.4,
                ));
            }
        }
    }

    // Each pendulum hangs outboard of the rail. Attach the arch to the
    // second pier, leaving a clear path to the centre door.
    fn arch(&self, b: &mut Batch, lamps: &mut Vec<LightPoint>, i: usize) {
        let m = self.section(i as f32 + ARCH).0;
        let gold = self.gilt();
        let w = self.width * 0.5 - RAIL;
        for x in [-w, w] {
            block(b, m, vec3(x, 3.05, 0.), vec3(0.21, 6.1, 0.23), INK);
            for side in [-1., 1.] {
                block(
                    b,
                    m,
                    vec3(x, 3.05, 0.118 * side),
                    vec3(0.052, 6.1, 0.021),
                    gold,
                );
            }
            for (h, d, r, mat) in [
                (1., 0.23, 0.31, MAHOGANY),
                (1.11, 0.06, 0.33, gold),
                (3.68, 0.19, 0.3, MAHOGANY),
                (3.81, 0.07, 0.35, gold),
                (5.98, 0.36, 0.34, MAHOGANY),
                (6.19, 0.06, 0.38, gold),
            ] {
                block(b, m, vec3(x, h, 0.), vec3(r, d, r), mat);
            }
        }
        for (h, d, depth, mat) in [
            (6.11, 0.23, 0.17, INK),
            (6.24, 0.05, 0.23, gold),
            (5.98, 0.054, 0.23, gold),
        ] {
            block(b, m, vec3(-0.86, h, 0.), vec3(2. * w + 2.33, d, depth), mat);
        }
        for j in 0..24 {
            let arc = |i: usize| {
                let (s, c) = (PI * i as f32 / 24.).sin_cos();
                vec3(c * w, 3.8 + 2.22 * s, 0.)
            };
            let a = arc(j);
            let z = arc(j + 1);
            let mid = (a + z) * 0.5;
            let v = z - a;
            let piece = m * Mat4::from_translation(mid) * Mat4::from_rotation_z(v.y.atan2(v.x));
            block(
                b,
                piece,
                Vec3::ZERO,
                vec3(v.length() + 0.025, 0.21, 0.16),
                INK,
            );
            for side in [-1., 1.] {
                block(
                    b,
                    piece,
                    vec3(0., -0.04, 0.08 * side),
                    vec3(v.length() + 0.02, 0.055, 0.025),
                    gold,
                );
            }
            if j % 2 == 1 {
                block(
                    b,
                    m,
                    vec3(mid.x, (mid.y + 6.) * 0.5, 0.),
                    vec3(0.044, (6. - mid.y).max(0.03), 0.053),
                    gold,
                );
            }
        }
        block(b, m, vec3(-w - 1., 5.65, 0.), vec3(0.05, 0.74, 0.061), gold);
        let a = m.transform_point3(vec3(-w, 4.45, 0.));
        let z = m.transform_point3(vec3(-w - 1.95, 6.08, 0.));
        b.rod(a, z, 0.064, gold);
        let f = dream_scenery::form("chandelier", 2).unwrap();
        self.crystal(
            b,
            lamps,
            m * Mat4::from_translation(Vec3::Y * (6.01 - f.height)),
            true,
        );
    }
    fn pendulums(&self, b: &mut Batch, points: &mut Vec<LightPoint>, clock: f32) {
        let gold = self.gilt();
        let w = self.width * 0.5 - RAIL;
        for i in 0..3 {
            let length = 4.28 + i as f32 * 0.55;
            let angle = 0.31 * ((9.81 / length).sqrt() * clock + i as f32 * TAU / 3.).sin();
            let m = self.origin()
                * self.section(i as f32 * 2. + ARCH).0
                * Mat4::from_translation(vec3(-w - 1.97, 6.04, 0.))
                * Mat4::from_rotation_x(angle);
            let mut piece = |shape, y, size, mat| {
                b.moving(
                    shape,
                    m * Mat4::from_translation(Vec3::Y * y) * Mat4::from_scale(size),
                    mat,
                    [0., 0., 0., -1.],
                )
            };
            piece(
                Shape::Cylinder,
                -0.5 * length,
                vec3(0.021, length, 0.021),
                gold,
            );
            piece(Shape::Sphere, -length, vec3(0.32, 0.39, 0.32), OPAL);
            for (y, r, h, mat) in [
                (0.58, 0.064, 0.22, INK),
                (0.44, 0.095, 0.076, gold),
                (0.33, 0.23, 0.096, INK),
                (0.27, 0.26, 0.046, gold),
                (0., 0.34, 0.053, gold),
                (-0.28, 0.25, 0.053, gold),
                (-0.35, 0.21, 0.084, INK),
                (-0.44, 0.084, 0.125, gold),
            ] {
                piece(Shape::Cylinder, y - length, vec3(r, h, r), mat);
            }
            let mut light = LightPoint::new(
                m.transform_point3(-Vec3::Y * length),
                vec3(1.02, 0.46, 0.17),
                2.15,
            );
            light.pos[3] = 0.5;
            points.push(light);
        }
    }
    // Pleats close around an opal diffuser, with separate rolled edges
    // and a pressed glass stem. The little pools of light share its axis.
    fn lamp(&self, deck: &mut Asset, b: &mut Batch, lights: &mut Vec<LightPoint>, m: Mat4) {
        let gilt = self.gilt();
        let shade = Paint::new(0xff271d, 0.54, 0.08, 3.75, 0.);
        for (h, r, d, mat) in [
            (0.012, 0.118, 0.026, INK),
            (0.035, 0.104, 0.017, gilt),
            (0.065, 0.068, 0.041, MAHOGANY),
            (0.159, 0.017, 0.216, gilt),
            (0.227, 0.046, 0.019, gilt),
            (0.244, 0.052, 0.034, INK),
            (0.29, 0.149, 0.013, OPAL),
            (0.301, 0.174, 0.018, gilt),
            (0.523, 0.105, 0.012, gilt),
            (0.525, 0.084, 0.013, OPAL),
        ] {
            put(b, m, Shape::Cylinder, Vec3::Y * h, vec3(r, d, r), mat);
        }
        put(
            b,
            m,
            Shape::Gem,
            Vec3::Y * 0.152,
            vec3(0.059, 0.071, 0.059),
            Paint::new(0xffd09a, 0.19, 0.71, 0.83, 12.),
        );
        let shade_frames: Vec<_> = (0..=48)
            .map(|j| {
                let k = if j % 2 == 0 { 1. } else { 0.88 };
                m * Mat4::from_rotation_y(j as f32 * TAU / 48.) * Mat4::from_scale(vec3(k, 1., k))
            })
            .collect();
        sweep(
            deck,
            &shade_frames,
            "silk",
            shade,
            vec2(0.173, 0.308),
            vec2(0.1, 0.518),
        );
        for j in 0..12 {
            let m = m * Mat4::from_rotation_y(j as f32 * TAU / 12.);
            let a = m.transform_point3(vec3(0.174, 0.308, 0.));
            let z = m.transform_point3(vec3(0.101, 0.518, 0.));
            b.rod(a, z, 0.0036, gilt);
        }
        for (y, r, c) in [
            (0.265, 0.54, vec3(1.9, 0.54, 0.24)),
            (0.53, 0.49, vec3(1.65, 0.86, 0.63)),
            (0.42, 1.42, vec3(0.59, 0.018, 0.008)),
            (0.21, 2.6, vec3(0.154, 0.004, 0.002)),
        ] {
            lights.push(LightPoint::new(
                m.transform_point3(Vec3::Y * y),
                c,
                r * m.x_axis.length(),
            ));
        }
    }
    fn salon(&self, deck: &mut Asset, b: &mut Batch, lights: &mut Vec<LightPoint>, m: Mat4) {
        let gold = self.gilt();
        let velvet = Paint::new(0xa31321, 0.78, 0., 0.14, 3.);
        for (h, r, d, mat) in [
            (0.028, 0.255, 0.052, INK),
            (0.065, 0.207, 0.023, gold),
            (0.354, 0.039, 0.57, gold),
            (0.639, 0.29, 0.055, MAHOGANY),
            (0.673, 0.359, 0.04, gold),
            (
                0.695,
                0.347,
                0.024,
                Paint::new(0xb5c4bb, 0.15, 0.68, 0.97, 12.),
            ),
        ] {
            put(b, m, Shape::Cylinder, Vec3::Y * h, vec3(r, d, r), mat);
        }
        self.lamp(deck, b, lights, m * Mat4::from_translation(Vec3::Y * 0.706));
        for sign in [-1., 1.] {
            let chair = m * at(vec3(sign * 0.86, 0., 0.032), -sign * 0.89);
            for (y, r, h, mat) in [
                (0.072, 0.273, 0.145, INK),
                (0.166, 0.287, 0.069, gold),
                (0.269, 0.32, 0.144, MAHOGANY),
            ] {
                put(b, chair, Shape::Cylinder, Vec3::Y * y, vec3(r, h, r), mat);
            }
            put(
                b,
                chair,
                Shape::Sphere,
                vec3(0., 0.38, 0.),
                vec3(0.394, 0.121, 0.408),
                velvet,
            );
            for k in -4_i32..=4 {
                let h = 1.12 - 0.41 * (k as f32 / 4.).powi(2);
                let seat = chair * Mat4::from_rotation_y(0.34 * k as f32);
                put(
                    b,
                    seat,
                    Shape::Sphere,
                    vec3(0., 0.5 * h + 0.145, -0.31),
                    vec3(0.145, h * 0.48, 0.139),
                    velvet,
                );
            }
        }
    }
    // A dispersing ray starts on the actual cut glass. The dust is
    // sampled once, in the chamber frame, so a moving eye sees parallax.
    fn crystal(&self, b: &mut Batch, lights: &mut Vec<LightPoint>, m: Mat4, near: bool) {
        let Some(model) = b.asset("chandelier", 2, m) else {
            return;
        };
        let glass: Vec<_> = model
            .parts
            .iter()
            .filter(|p| p.material == "prism")
            .flat_map(|p| p.vertices.iter())
            .collect();
        if glass.is_empty() {
            return;
        }
        let cut = |k: usize| glass[(hash(k) * glass.len() as f32) as usize % glass.len()];
        let rainbow = |theta: f32| {
            let channel = |t: f32| (0.5 + 0.5 * (theta + t).cos()).powi(2);
            vec3(channel(0.), channel(2.0944), channel(4.1888)) + Vec3::splat(0.065)
        };
        let seed = self.seed as usize + lights.len() * 17;
        let mut lens =
            |p: Vec3, c: Vec3, d: f32| lights.push(LightPoint::new(m.transform_point3(p), c, d));
        for i in 0..if near { 2700 } else { 640 } {
            let k = 13 * i + seed;
            let v = cut(k);
            let position = Vec3::from(v.position);
            let n = Vec3::from(v.normal);
            let shift = hash(k + 1).powi(3);
            let scatter = n * (0.15 + shift * 0.56) + vec3(0.38, 0.21, -0.15) * hash(k + 3);
            let color = rainbow(3.78 * position.y + 5.96 * position.x + 6.73 * shift + hash(k + 5));
            let gain = (0.84 + hash(k + 2).powi(4) * 12.) * (1.35 - shift);
            let dia = if near {
                0.005 + 0.008 * hash(k + 4)
            } else {
                0.019 + 0.02 * hash(k + 4)
            };
            lens(position + scatter * shift, color * gain, dia);
        }
        if near {
            for (j, delta) in [
                vec3(-4.5, -1.84, -4.22),
                vec3(3.28, -2.76, -2.42),
                vec3(-2.83, -3.12, 4.97),
                vec3(1.67, -1.42, 4.01),
                vec3(-7.1, 0.3, 2.29),
                vec3(-6.1, -1.96, -0.3),
            ]
            .into_iter()
            .enumerate()
            {
                let k = seed + 90012 + j * 15542;
                let origin = Vec3::from(cut(k).position);
                let axis = delta.normalize();
                let radial = axis.cross(Vec3::Y).normalize();
                let vertical = radial.cross(axis);
                for i in 0..1490 {
                    let k = k + 12 * i;
                    let t = hash(k + 1);
                    let phase = (hash(k + 2) + hash(k + 3) - 1.) * 1.8;
                    let spread = (hash(k + 4) + hash(k + 5) + hash(k + 6) - 1.5) * 0.56;
                    let drift = 0.12 + 0.51 * t;
                    let p = origin + delta * t + (vertical * phase + radial * spread) * drift;
                    let color =
                        rainbow(phase * 5.9 + spread * 1.92 + hash(k + 7) * 1.4 + j as f32 * 2.7);
                    let glow = (0.85 + hash(k + 8).powi(5) * 5.8) * (1. - 0.75 * t * t);
                    let veil = i % 19 == 0;
                    let (intensity, d) = if veil {
                        (0.024 + 0.012 * hash(k + 9), 0.49 + 1.58 * hash(k + 10))
                    } else {
                        (glow, 0.004 + hash(k + 10) * 0.006)
                    };
                    lens(p, color * intensity, d);
                }
            }
        }
        for (size, c) in [
            (0.82, vec3(2.4, 1.72, 1.2)),
            (2.45, vec3(0.34, 0.18, 0.11)),
            (4.9, vec3(0.087, 0.023, 0.013)),
        ] {
            lens(Vec3::Y * 0.79, c, size);
        }
    }
    // Reflected flights in the outer hotel meet back-to-back at midheight.
    // They belong to the boxes, beyond the rail of the walkable ribbon.
    fn stairs(
        &self,
        deck: &mut Asset,
        b: &mut Batch,
        lights: &mut Vec<LightPoint>,
        room: Mat4,
        d: f32,
        rise: f32,
    ) {
        let r = d - 3.97;
        let half = 1.42;
        let gold = self.gilt();
        let velvet = Paint::new(0x9b1121, 0.68, 0., 0.32, 65.);
        let count = 35;
        let angle = 0.35 / r;
        for wing in 0..4 {
            let base = room * Mat4::from_rotation_y((wing as f32 - 0.27) * FRAC_PI_2);
            let frame = |t: f32| {
                base * Mat4::from_rotation_y(angle * t) * Mat4::from_translation(Vec3::X * r)
            };
            for s in [-1., 1.] {
                let step = |j: f32| {
                    frame(j)
                        * Mat4::from_translation(
                            Vec3::Y * s * (rise - (rise - 0.14) * j / count as f32),
                        )
                        * Mat4::from_rotation_x(if s < 0. { 0. } else { PI })
                };
                let landing = step(0.);
                block(
                    b,
                    landing,
                    vec3(0.82, -0.19, 0.33 * s),
                    vec3(4.7, 0.36, 2.05),
                    MAHOGANY,
                );
                block(
                    b,
                    landing,
                    vec3(0., 0., 0.2 * s),
                    vec3(half * 2., 0.03, 1.97),
                    velvet,
                );
                let rail: Vec<_> = (0..=count).map(|j| step(j as f32)).collect();
                for x in [-half, half] {
                    for (a, h, mat) in [
                        (0.93, 1.01, gold),
                        (-0.24, -0.08, INK),
                        (-0.13, -0.095, gold),
                    ] {
                        sweep(deck, &rail, "enamel", mat, vec2(x, a), vec2(x, h));
                    }
                    sweep(
                        deck,
                        &rail,
                        "enamel",
                        gold,
                        vec2(x - 0.048, 1.01),
                        vec2(x + 0.048, 1.01),
                    );
                }
                for j in 1..=count {
                    let m = step(j as f32);
                    block(
                        b,
                        m,
                        vec3(0., -0.175, 0.),
                        vec3(2. * half, 0.32, 0.399),
                        MAHOGANY,
                    );
                    block(b, m, Vec3::ZERO, vec3(half * 1.75, 0.055, 0.391), velvet);
                    block(
                        b,
                        m,
                        vec3(0., -0.01, -s * 0.174),
                        vec3(half * 2.03, 0.051, 0.036),
                        gold,
                    );
                    for x in [-half, half] {
                        block(b, m, vec3(x, 0.441, 0.), vec3(0.057, 1.034, 0.057), INK);
                        if j % 7 == 0 {
                            block(b, m, vec3(x, 0.5, 0.), vec3(0.115, 1.07, 0.115), gold);
                            put(
                                b,
                                m,
                                Shape::Sphere,
                                vec3(x, 1.08, 0.),
                                Vec3::splat(0.099),
                                OPAL,
                            );
                            let p = m.transform_point3(vec3(x, 1.08, 0.));
                            lights.push(LightPoint::new(p, vec3(1.4, 0.39, 0.16), 1.45));
                            lights.push(LightPoint::new(p, vec3(0.26, 0.021, 0.013), 3.2));
                        }
                    }
                }
            }
            let landing = frame(count as f32);
            block(
                b,
                landing,
                vec3(0., 0., -0.92),
                vec3(2. * half, 0.32, 2.09),
                MAHOGANY,
            );
            block(
                b,
                landing,
                vec3(0., 0., -1.99),
                vec3(2. * half, 0.042, 0.058),
                gold,
            );
        }
    }
    // The rotunda has opposing banks of boxes. Deep reveals, rails and
    // setbacks create parallax on all three axes without a painted sky.
    fn rotunda(&self, deck: &mut Asset, b: &mut Batch, lights: &mut Vec<LightPoint>) {
        let room = Mat4::from_translation(Vec3::splat(self.radius));
        let d = self.radius * 2.3 + 5.35;
        let rise = 6.7;
        self.stairs(deck, b, lights, room, d, rise);
        let sides = 16;
        let w = 2. * (PI / sides as f32).tan() * d;
        let velvet = Paint::new(0x7a1522, 0.77, 0., 0.047, 64.);
        let black = Paint::new(0x0c080c, 0.73, 0.03, 0., 65.);
        let brass = Paint::new(0x875333, 0.35, 0.61, 0.061, 65.);
        let frames: Vec<_> = (0..=sides * 6)
            .map(|j| room * Mat4::from_rotation_y(TAU * j as f32 / (sides * 6) as f32))
            .collect();
        sweep(
            deck,
            &frames,
            "velvet",
            black,
            vec2(d + 1.6, -3.1 * rise),
            vec2(d + 1.6, 3.1 * rise),
        );
        for s in [-1., 1.] {
            let roof = room * Mat4::from_translation(Vec3::Y * 3. * s * rise);
            put(
                b,
                roof,
                Shape::Cylinder,
                Vec3::ZERO,
                vec3(d + 1.84, 0.45, d + 1.84),
                black,
            );
            for (r, h) in [
                (3., 0.54),
                (3.33, 0.66),
                (6.8, 0.48),
                (11.68, 0.39),
                (12.11, 0.42),
                (d - 3., 0.67),
            ] {
                put(
                    b,
                    roof,
                    Shape::Cylinder,
                    Vec3::ZERO,
                    vec3(r, h, r),
                    MAHOGANY,
                );
            }
            for j in 0..3 {
                let y = (j as f32 + 1.) * s * rise;
                let a = |r: f32, h: f32| vec2(r, y - s * h);
                for (x1, h1, x2, h2, mat) in [
                    (d - 2.35, 0., d + 1.63, 0., velvet),
                    (d - 2.35, 0., d - 2.35, -0.34, MAHOGANY),
                    (d - 2.37, -0.06, d - 2.37, -0.103, brass),
                    (d - 2.35, -0.34, d + 1.65, -0.34, INK),
                    (d - 2.17, 0.94, d - 2.17, 1.003, brass),
                    (d - 2.17, 0.13, d - 2.17, 0.19, brass),
                ] {
                    sweep(deck, &frames, "walnut", mat, a(x1, h1), a(x2, h2));
                }
                for i in 0..sides {
                    let theta = TAU * i as f32 / sides as f32;
                    let m = room
                        * Mat4::from_rotation_y(theta)
                        * Mat4::from_translation(vec3(0., y, -d))
                        * Mat4::from_rotation_z(if s > 0. { PI } else { 0. });
                    let key = (i + j * sides) * 4 + usize::from(s > 0.) + self.seed as usize;
                    let window = Paint::new(0xaf271d, 0.44, 0., 0.04 + 0.26 * hash(key), 63.);
                    block(
                        b,
                        m,
                        vec3(0., 2.62, -0.85),
                        vec3(0.76 * w, 4.81, 0.27),
                        MAHOGANY,
                    );
                    block(
                        b,
                        m,
                        vec3(0., 2.57, -0.63),
                        vec3(0.51 * w, 4.7, 0.31),
                        window,
                    );
                    for x in [-1., 1.] {
                        block(
                            b,
                            m,
                            vec3(x * w * 0.36, 3.1, 0.11),
                            vec3(0.6, 6.27, 0.76),
                            INK,
                        );
                        block(
                            b,
                            m,
                            vec3(x * w * 0.36, 3.1, 0.505),
                            vec3(0.074, 6.25, 0.036),
                            brass,
                        );
                        block(
                            b,
                            m,
                            vec3(x * w * 0.24, 2.46, -0.144),
                            vec3(w * 0.12, 4.83, 0.6),
                            velvet,
                        );
                    }
                    for n in 0..16 {
                        let turn = theta + (n as f32 / 16. - 0.5) * TAU / sides as f32;
                        let bar = room * Mat4::from_rotation_y(turn);
                        block(
                            b,
                            bar,
                            vec3(0., y - s * 0.5, -d + 2.17),
                            vec3(0.053, 1., 0.053),
                            INK,
                        );
                    }
                    if hash(key + 24) < 0.19 {
                        continue;
                    }
                    let glow = 0.31 + hash(key + 71) * 0.97;
                    for side in [-1., 1.] {
                        let x = side * w * 0.36;
                        block(b, m, vec3(x, 2.04, 0.63), vec3(0.24, 0.35, 0.28), OPAL);
                        let p = m.transform_point3(vec3(x, 2.04, 0.81));
                        lights.push(LightPoint::new(p, vec3(1.2, 0.38, 0.13) * glow, 1.54));
                        lights.push(LightPoint::new(p, vec3(0.33, 0.028, 0.008) * glow, 3.9));
                    }
                }
            }
            for j in 0..4 {
                let angle = (j as f32 + 0.12 * s) * FRAC_PI_2;
                let m = roof
                    * Mat4::from_rotation_y(angle)
                    * Mat4::from_translation(Vec3::X * (d * 0.61))
                    * Mat4::from_rotation_z(if s > 0. { 0. } else { PI });
                let h = 4.2 + hash(j + 68) * 2.;
                put(
                    b,
                    m,
                    Shape::Cylinder,
                    Vec3::Y * (-h * 0.5),
                    vec3(0.043, h, 0.043),
                    brass,
                );
                let f = dream_scenery::form("chandelier", 2).unwrap();
                self.crystal(
                    b,
                    lights,
                    m * Mat4::from_translation(-Vec3::Y * (h + f.height)),
                    false,
                );
            }
        }
    }

    fn build(&self) -> Galleries {
        let mut deck = Asset::default();
        let mut trim = Batch::default();
        let mut lamps = vec![];
        for i in 0..6 {
            self.floor(&mut deck, i);
            self.rail(&mut deck, &mut trim, &mut lamps, i);
            if i.is_multiple_of(2) {
                self.hotel(&mut deck, &mut trim, &mut lamps, i);
                self.arch(&mut trim, &mut lamps, i);
            }
        }
        self.rotunda(&mut deck, &mut trim, &mut lamps);
        // In a crowded dream, preserve the lamps before sub-pixel dust.
        lamps.sort_unstable_by_key(|p| p.rgba[3] < 0.02);
        Galleries {
            recipe: *self,
            id: mesh_id(),
            deck: Rc::new(deck),
            trim,
            lamps,
        }
    }
    // Sample a stationary column over each flat gallery. Only the height
    // clock wraps. A particle fades on contact with its own actual floor.
    fn snow(&self, points: &mut Vec<LightPoint>, clock: f32) {
        let origin = self.origin();
        for i in 0..(1480. * self.snow) as usize {
            let k = self.seed as usize + 7 * i;
            let a = hash(k) * TAU;
            let t = 2. * (i % 3) as f32 + 0.035 + 0.93 * hash(k + 1);
            let h = (7. * hash(k + 2) - clock * (0.54 + hash(k + 3) * 0.83)).rem_euclid(7.);
            let x = (hash(k + 4) - 0.5) * (self.width - 1.24) + 0.15 * (a + clock).sin();
            let p = (origin * self.section(t).0).transform_point3(vec3(
                x,
                h,
                0.22 * (a + clock * 0.7).cos(),
            ));
            let tint = vec3(0.84, 0.62, 0.72)
                * (0.26 + hash(k + 5) * 0.62)
                * (h * 6.).min((7. - h) * 1.5).min(1.);
            let mut flake = LightPoint::new(p, tint, 0.006 + 0.012 * hash(k + 6));
            flake.pos[3] = 0.5;
            points.push(flake);
        }
    }
    pub fn draw(&self, b: &mut Batch, points: &mut Vec<LightPoint>, clock: f32) {
        let base = self.origin();
        let local = Self {
            base_y: 0.,
            center: [0.; 2],
            yaw: 0.,
            snow: 0.,
            guests: 0,
            ..*self
        };
        LAST.with_borrow_mut(|slot| {
            if slot.as_ref().is_none_or(|a| a.recipe != local) {
                *slot = Some(local.build());
            }
            let a = slot.as_ref().unwrap();
            b.mover_with(
                a.id,
                a.deck.clone(),
                std::iter::once(base),
                [self.width * 0.5, self.span(), 62., -1.],
            );
            for (to, from) in [
                (&mut b.opaque, &a.trim.opaque),
                (&mut b.alpha, &a.trim.alpha),
            ] {
                for (&shape, parts) in from {
                    to.entry(shape)
                        .or_default()
                        .extend(parts.iter().copied().map(|mut part| {
                            part.transform = base * part.transform;
                            part.motion[3] = -1.;
                            part
                        }));
                }
            }
            // Reserve room for weather, construction and the animated cast.
            let room = 65_536usize.saturating_sub(points.len());
            points.extend(a.lamps.iter().take(room).copied().map(|mut p| {
                p.pos = base
                    .transform_point3(Vec3::from_slice(&p.pos))
                    .extend(if p.rgba[3] < 0.02 { 0.625 } else { 0.5 })
                    .into();
                p
            }));
        });
        self.pendulums(b, points, clock);
        self.snow(points, clock);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn recipes() -> [Strata; 3] {
        let s = Strata::default();
        [
            s,
            Strata {
                radius: 7.,
                width: 8.,
                yaw: -109.,
                ..s
            },
            Strata {
                radius: 12.,
                width: 5.,
                yaw: 388.,
                ..s
            },
        ]
    }
    #[test]
    fn rails_and_centreline_measure_the_same_stride() {
        for s in recipes() {
            for side in [-1., 0., 1.] {
                let x = s.advance(Vec2::ZERO, Vec2::X * 10. * side).x;
                for i in -600..600 {
                    let p = vec2(x, (i as f32 / 100. + START) * s.span());
                    let at = s.frame(p, 0.);
                    for dy in [-0.043, 0.043] {
                        let n = s.advance(p, vec2(0., dy));
                        let d = s.frame(n, 0.).w_axis.distance(at.w_axis);
                        assert!((d - dy.abs()).abs() < 0.000075, "{p:?}, {x}, {d}");
                    }
                }
            }
        }
    }
    #[test]
    fn up_and_angular_velocity_meet_at_every_seam() {
        let s = Strata::default();
        for i in 0..6 {
            let p = vec2(0., (START - i as f32) * s.span());
            let frame = s.frame(p, 1.63);
            for dy in [-0.001, 0.001] {
                let adj = s.frame(p + Vec2::Y * dy, 1.63);
                assert!(frame.w_axis.distance(adj.w_axis) < 0.0013);
                assert!(frame.y_axis.distance(adj.y_axis) < 1e-5);
                assert!(frame.x_axis.distance(adj.x_axis) < 1e-5);
            }
        }
        for (i, up) in [Vec3::Y, Vec3::Z, Vec3::X, Vec3::Y].into_iter().enumerate() {
            let p = vec2(0., -(i as f32) * s.lap() / 3.);
            let foot = s.frame(p, 0.).w_axis.truncate();
            let eye = s.frame(p, 1.63).w_axis.truncate();
            assert!((eye - foot).distance(1.63 * up) < 1e-5);
        }
    }
    #[test]
    fn camera_roll_transports_aim_and_jump_through_world_vertical() {
        for s in recipes() {
            for i in 0..=600 {
                let p = vec2(-1., (START - i as f32 / 100.) * s.span());
                for (yaw, pitch, roll) in [(0., 0., 0.), (-1.27, 0.3, -0.033), (2.83, -0.52, 0.25)]
                {
                    let camera = Camera {
                        p,
                        eye: 2.15,
                        yaw,
                        pitch,
                        roll,
                    };
                    let q = |c: Camera| Quat::from_euler(EulerRot::YXZ, c.yaw, c.pitch, c.roll);
                    let m = s.frame(p, camera.eye);
                    let world = s.world_camera(camera);
                    let point = vec3(world.p.x, world.eye, world.p.y);
                    assert!(point.distance(m.w_axis.truncate()) < 1e-5);
                    for axis in [Vec3::Y, Vec3::NEG_Z] {
                        assert!(
                            (q(world) * axis).distance(m.transform_vector3(q(camera) * axis))
                                < 0.0001
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn each_snow_column_falls_towards_its_gallery() {
        let s = Strata::default();
        let snow = |t| {
            let mut dots = vec![];
            s.snow(&mut dots, t);
            dots
        };
        let a = snow(0.);
        let b = snow(0.05);
        let mut tested = [0; 3];
        for (i, (before, after)) in a.iter().zip(&b).enumerate() {
            let up = [Vec3::Y, Vec3::Z, Vec3::X][i % 3];
            let d = Vec3::from_slice(&after.pos) - Vec3::from_slice(&before.pos);
            if d.dot(up) > 6. {
                continue;
            }
            assert!(d.dot(up) < -0.026 && d.dot(up) > -0.07);
            assert_eq!(before.pos[3], 0.5);
            tested[i % 3] += 1;
        }
        assert!(tested.into_iter().all(|n| n > 400));
    }
}
