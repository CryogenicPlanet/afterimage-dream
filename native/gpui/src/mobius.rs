//! A single, double-sided band. The camera walks its orientable double cover
//! in metres: x across the promenade, -z along the centreline. Never wrap
//! either input or orientation at one lap. An odd lap exchanges the rails.
//!
//! Keep input yaw/pitch and jump height in the local Excursion.camera, with
//! floor 0. Send world_camera to the renderer, sky, rain and sight lines and
//! skip the terrain bend for this observer. frame(p, eye).transform_vector3(v)
//! maps a local aim or gravity vector without applying translation.
use crate::{
    geometry::{Batch, Paint, Shape, at, hash, mesh_id},
    stage::{Camera, LightPoint},
};
use dream_scenery::{
    Asset, Part, Vertex,
    vista::{Bend, RANGE},
};
use glam::{EulerRot, Mat4, Quat, Vec2, Vec3, vec2, vec3};
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    f32::consts::{FRAC_PI_2, TAU},
    rc::Rc,
};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Mobius {
    pub center: [f32; 2],
    pub base_y: f32,
    pub radius: f32,
    pub width: f32,
    /// Placement in degrees. Local camera angles remain in radians.
    pub yaw: f32,
    pub handedness: i8,
    pub seed: u32,
    pub stone: u32,
    pub brass: u32,
}

impl Default for Mobius {
    fn default() -> Self {
        Self {
            center: [0., -20.],
            // Keep the walk above the district returned by the default fold.
            base_y: 68.,
            radius: 11.,
            width: 3.6,
            yaw: 0.,
            handedness: 1,
            seed: 17,
            stone: 0x244255,
            brass: 0xeab870,
        }
    }
}

const INSET: f32 = 0.09;
const POST: f32 = 0.10;
const BODY: f32 = 0.23;

impl Mobius {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !self.center.iter().all(|x| x.abs() <= 96.)
            || !(24. ..=96.).contains(&self.base_y)
            || !(-720. ..=720.).contains(&self.yaw)
        {
            return Err("Use x,z within ±96 m, base_y between 24 and 96 m, yaw within ±720°.");
        }
        if !(8. ..=22.).contains(&self.radius)
            || !(2.4..=5.).contains(&self.width)
            || !matches!(self.handedness, -1 | 1)
        {
            return Err("Use radius 8–22 m, width 2.4–5 m and handedness -1 or 1.");
        }
        if self.stone > 0xffffff || self.brass > 0xffffff {
            return Err("Use six-digit RGB tints for stone and brass.");
        }
        Ok(())
    }

    pub fn spawn(&self) -> (Vec2, f32) {
        (Vec2::ZERO, 0.)
    }

    pub fn lap(&self) -> f32 {
        TAU * self.radius
    }

    fn clearance(&self) -> f32 {
        self.width * 0.5 - INSET - POST - BODY
    }

    #[cfg(test)]
    fn contains(&self, p: Vec2) -> bool {
        p.is_finite() && p.x.abs() <= self.clearance()
    }

    /// The two partial derivatives of the ruled surface are perpendicular.
    /// Their lengths in chart units are 1 and this scale. A midpoint step
    /// keeps a diagonal strafe at walking speed even on the inner rail.
    fn scale(&self, p: Vec2) -> f32 {
        let radial = self.radius + p.x * (0.5 * p.y / self.radius).cos();
        radial.hypot(0.5 * p.x) / self.radius
    }

    pub fn advance(&self, p: Vec2, delta: Vec2) -> Vec2 {
        let x = (p.x + delta.x).clamp(-self.clearance(), self.clearance());
        let mid = vec2((p.x + x) * 0.5, p.y + 0.5 * delta.y / self.scale(p));
        vec2(x, p.y + delta.y / self.scale(mid))
    }

    /// The linear part is an orthonormal local frame. Using the centreline
    /// normal alone would tilt feet through the ribbon away from its centre.
    pub fn frame(&self, p: Vec2, height: f32) -> Mat4 {
        let turns = -p.y / self.lap();
        let whole = turns.round();
        let angle = (turns - whole) * TAU;
        let flip = if whole % 2. == 0. { 1. } else { -1. };
        let k = self.handedness as f32 * 0.5;
        let (s, c) = (angle * k).sin_cos();
        let (a, b) = (angle + self.yaw.to_radians()).sin_cos();
        let radial = vec3(b, 0., -a);
        let tangent = vec3(-a, 0., -b);
        let right = flip * (c * radial + s * Vec3::Y);
        let bank = flip * (c * Vec3::Y - s * radial);
        let along = tangent * (self.radius + p.x * c * flip) + bank * (p.x * k);
        let forward = along.normalize();
        let up = right.cross(forward);
        let center = vec3(self.center[0], self.base_y, self.center[1]);
        let pos = center + radial * self.radius + right * p.x + up * height;
        Mat4::from_cols(
            right.extend(0.),
            up.extend(0.),
            (-forward).extend(0.),
            pos.extend(1.),
        )
    }

    /// Keep a rising district from sweeping through the suspended walk.
    /// Apply this placement to both draw() and world_camera() using the same
    /// instantaneous bend. The saved recipe and the walking chart stay put.
    pub fn above(mut self, bend: Bend) -> Self {
        if bend.bend[2] > 0. {
            // The usual city spans 16m below the hotel to the low rooftops.
            // The clock on the promenade hangs another 16m below the walk.
            let half = (self.base_y * 0.5).min(22.);
            let (center, extent) = bend.bounds(Vec3::Y * (half - 16.), vec3(RANGE, half, RANGE));
            self.base_y = self.base_y.max(center.y + extent.y + 16.);
        }
        self
    }

    pub fn world_camera(&self, local: Camera) -> Camera {
        let frame = self.frame(local.p, local.eye);
        let facing = Quat::from_mat4(&frame)
            * Quat::from_euler(EulerRot::YXZ, local.yaw, local.pitch, local.roll);
        // f32 Euler extraction loses the coupled yaw/roll about vertical
        // at the two points where the player looks down the world Y axis.
        let (yaw, pitch, roll) = facing.as_dquat().normalize().to_euler(EulerRot::YXZ);
        let (yaw, pitch, roll) = (yaw as f32, pitch as f32, roll as f32);
        let p = frame.w_axis;
        Camera {
            p: vec2(p.x, p.z),
            eye: p.y,
            yaw,
            pitch,
            roll,
        }
    }
}

const INK: Paint = Paint::new(0x080d1a, 0.18, 0.55, 0.035, 73.);
const OPAL: Paint = Paint::new(0xffd29a, 0.21, 0.09, 1.53, 0.);
const COOL: Paint = Paint::new(0x79dfeb, 0.25, 0.34, 1.2, 0.);

fn part(material: &str, paint: Paint) -> Part {
    Part {
        material: material.into(),
        color: paint.0,
        roughness: paint.1[0],
        metal: paint.1[1],
        emission: paint.1[2],
        vertices: vec![],
        indices: vec![],
    }
}

// Join adjacent sections with indexed triangles. The last ring of deck
// vertices coincides with the first in reverse order, normals reversed.
// The opaque scenery pass shades both sides with the eye-facing normal.
fn strip(part: &mut Part, count: usize, section: impl Fn(usize) -> [(Vec3, Vec3); 2]) {
    for i in 0..=count {
        let a = part.vertices.len() as u32;
        for (j, (p, n)) in section(i).into_iter().enumerate() {
            part.vertices.push(Vertex {
                position: p.to_array(),
                normal: n.to_array(),
                uv: [j as f32, i as f32 / count as f32],
            });
        }
        if i < count {
            part.indices
                .extend_from_slice(&[a, a + 1, a + 2, a + 1, a + 3, a + 2]);
        }
    }
}

struct Promenade {
    recipe: Mobius,
    id: u64,
    deck: Rc<Asset>,
    trim: Batch,
    lamps: Vec<LightPoint>,
    axis: Mat4,
    wheel_id: u64,
    wheel: Rc<Asset>,
}

thread_local! {
    static LAST: RefCell<Option<Promenade>> = const { RefCell::new(None) };
}

fn block(b: &mut Batch, m: Mat4, p: Vec3, size: Vec3, paint: Paint) {
    b.put(
        Shape::Block,
        m * Mat4::from_translation(p) * Mat4::from_scale(size),
        paint,
    );
}

const EDGE: Paint = Paint::new(0xffdba8, 0.17, 0.87, 0.53, 73.);
const VERDIGRIS: Paint = Paint::new(0x3c7576, 0.31, 0.55, 0.14, 73.);
const PORCELAIN: Paint = Paint::new(0xffe8b7, 0.24, 0.18, 0.72, 73.);

fn round(b: &mut Batch, m: Mat4, shape: Shape, p: Vec3, r: f32, h: f32, paint: Paint) {
    b.put(
        shape,
        m * Mat4::from_translation(p) * Mat4::from_scale(vec3(r, h, r)),
        paint,
    )
}

fn lens(b: &mut Batch, m: Mat4, z: f32, r: f32, depth: f32, mat: Paint) {
    b.put(
        Shape::Sphere,
        m * Mat4::from_translation(Vec3::Z * z) * Mat4::from_scale(vec3(r, r, depth)),
        mat,
    )
}

// Profile in the plane of the dial. Each wheel has 24 bevelled teeth,
// a raised inner rim and open spokes, all turned by one rigid transform.
fn wheel(gilt: Paint) -> Rc<Asset> {
    let mut parts = vec![
        part("gilt", gilt),
        part("gilt", EDGE),
        part("steel", VERDIGRIS),
    ];
    let rim = [
        (0.78, -0.05, 2),
        (0.978, -0.05, 0),
        (0.978, 0.05, 1),
        (0.94, 0.079, 0),
        (0.832, 0.079, 1),
        (0.803, 0.093, 0),
        (0.78, 0.059, 2),
        (0.78, -0.05, 2),
    ];
    for pair in rim.windows(2) {
        let (r, z, k) = pair[0];
        let dr = pair[1].0 - r;
        let dz = pair[1].1 - z;
        strip(&mut parts[k], 96, |i| {
            let (s, c) = (TAU * ((i % 96) as f32 + 0.5) / 96.).sin_cos();
            let axis = vec3(s, c, 0.);
            let n = (axis * dz - Vec3::Z * dr).normalize();
            let tooth = if (i + 1) % 4 < 2 { 0.086 } else { 0. };
            [pair[0], pair[1]].map(|(r, z, _)| {
                (
                    axis * (r + if r > 0.9 { tooth } else { 0. }) + Vec3::Z * z,
                    n,
                )
            })
        });
    }
    Rc::new(Asset {
        parts,
        ..Default::default()
    })
}

fn dial(face: Mat4) -> Mat4 {
    face * Mat4::from_translation(vec3(0., 1.58, 1.826)) * Mat4::from_scale(vec3(1., 1., 0.42))
}

fn face(axis: Mat4, i: usize) -> Mat4 {
    axis * Mat4::from_rotation_y(i as f32 * FRAC_PI_2)
}

// The same elapsed simulation time drives the pinions and the three
// hands. The initial reading is 10:09:37 on all four faces.
fn hands(t: f32) -> [f32; 3] {
    [
        (10. * 3600. + 9. * 60. + 37. + t) / 43200.,
        (9. * 60. + 37. + t) / 3600.,
        (37. + t) / 60.,
    ]
    .map(|turns| -TAU * turns.fract())
}

impl Promenade {
    fn movement(&self, b: &mut Batch, pose: Mat4, t: f32) {
        let gilt = self.recipe.gilt();
        let angles = hands(t);
        let mut wheels = [Mat4::IDENTITY; 12];
        let mut put = |shape, m, p, size, mat: Paint| {
            b.moving(
                shape,
                m * Mat4::from_translation(p) * Mat4::from_scale(size),
                mat,
                [0., 0., 0., -1.],
            );
        };
        for i in 0..4 {
            let frame = face(pose * self.axis, i);
            let dial = dial(frame) * Mat4::from_translation(Vec3::Z * 0.45);
            for (j, (length, tail, w, mat)) in [
                (0.86, 0.155, 0.083, OPAL),
                (1.22, 0.23, 0.058, OPAL),
                (1.48, 0.405, 0.024, COOL),
            ]
            .into_iter()
            .enumerate()
            {
                let hand = dial * Mat4::from_rotation_z(angles[j]);
                let z = j as f32 * 0.044;
                put(
                    Shape::Block,
                    hand,
                    vec3(0., (length - tail) * 0.5, z),
                    vec3(w, length + tail, 0.028),
                    mat,
                );
                let y = if j == 2 { -tail } else { length * 0.83 };
                let r = if j == 2 { 0.064 } else { w * 1.23 };
                put(
                    Shape::Gem,
                    hand,
                    vec3(0., y, z),
                    vec3(r, r * 1.82, 0.033),
                    mat,
                );
            }
            for wheel in 0..3 {
                let y = -1.51 - wheel as f32 * 1.78;
                let a = if wheel % 2 == 0 {
                    t * 0.29
                } else {
                    -t * 0.29 + TAU / 48.
                };
                let m =
                    frame * Mat4::from_translation(vec3(0., y, 1.56)) * Mat4::from_rotation_z(a);
                wheels[3 * i + wheel] = m * Mat4::from_scale(Vec3::splat(0.87));
                for j in 0..4 {
                    put(
                        Shape::Block,
                        m * Mat4::from_rotation_z(j as f32 * TAU / 8.),
                        Vec3::ZERO,
                        vec3(0.089, 1.42, 0.075),
                        gilt,
                    );
                }
            }
            let hinge = frame
                * Mat4::from_translation(vec3(0., -5.07, 1.68))
                * Mat4::from_rotation_z(0.119 * (t * 1.43).sin());
            put(
                Shape::Block,
                hinge,
                Vec3::NEG_Y * 2.39,
                vec3(0.094, 4.78, 0.069),
                EDGE,
            );
            for (z, r, mat) in [(0., 0.67, gilt), (0.11, 0.57, INK), (0.18, 0.46, OPAL)] {
                put(
                    Shape::Sphere,
                    hinge,
                    vec3(0., -4.75, z),
                    vec3(r, r, 0.17),
                    mat,
                );
            }
        }
        b.mover_with(
            self.wheel_id,
            self.wheel.clone(),
            wheels.into_iter(),
            [0., 0., 0., -1.],
        );
    }
}

impl Mobius {
    fn gilt(&self) -> Paint {
        Paint::new(self.brass, 0.17, 0.84, 0.145, 73.)
    }

    fn bays(&self) -> usize {
        4 * (self.lap() / 5.6).round() as usize
    }

    fn surface(&self, bays: usize) -> Asset {
        let mut parts = vec![
            part("enamel", Paint::plain(self.stone)),
            part("gilt", self.gilt()),
            part("steel", INK),
            part("gilt", EDGE),
        ];
        let half = self.width * 0.5;
        let n = bays * 8;
        let z = |i: usize| -(i as f32 / n as f32) * self.lap();
        // x in metres, y in bays. The meridian engravings reverse along
        // with the rails at an odd lap. Only the enamel takes this finish.
        for j in -8..8 {
            let x = |k: i32| (k as f32) * half / 8.;
            let deck = &mut parts[0];
            let start = deck.vertices.len();
            strip(deck, n, |i| {
                [j, j + 1].map(|k| {
                    let m = self.frame(vec2(x(k), z(i)), 0.);
                    (m.w_axis.truncate(), m.y_axis.truncate())
                })
            });
            for (k, v) in deck.vertices[start..].iter_mut().enumerate() {
                v.uv = [x(j + (k % 2) as i32), (k / 2) as f32 / 8.];
            }
        }
        // Brass nosings and a dark waist. A symmetric turned profile keeps
        // the two half-round caps tangent at the handover to the other rail.
        let outline = [
            (1., 0., 2),
            (1., 0.36, 1),
            (0.86, 0.67, 3),
            (0.61, 0.88, 1),
            (0., 1., 1),
            (-0.61, 0.88, 3),
            (-0.86, 0.67, 1),
            (-1., 0.36, 2),
        ];
        for sign in [-1., 1.] {
            let x = sign * (half - INSET);
            for (y, w, h) in [
                (0., POST, 0.087),
                (0.94, 0.058, 0.045),
                (-0.94, 0.058, 0.045),
            ] {
                let profile = |i: usize| {
                    let (u, v, mat) = outline[i % outline.len()];
                    let s = if (i / outline.len()).is_multiple_of(2) {
                        1.
                    } else {
                        -1.
                    };
                    let offset = vec3(s * w * u, s * h * v, 0.);
                    (offset, vec3(s * u * h, s * v * w, 0.).normalize(), mat)
                };
                for j in 0..2 * outline.len() {
                    let a = profile(j);
                    let b = profile(j + 1);
                    strip(&mut parts[a.2], n, |i| {
                        let frame = self.frame(vec2(x, z(i)), y);
                        [a, b].map(|(p, normal, _)| {
                            (frame.transform_point3(p), frame.transform_vector3(normal))
                        })
                    });
                }
            }
            // Narrow spandrels spring from each spindle. The lower pair
            // becomes the upper pair as the player crosses the handover.
            for side in [-1., 1.] {
                let section = [
                    (0.018, 0.),
                    (0., 0.021),
                    (-0.018, 0.),
                    (0., -0.021),
                    (0.018, 0.),
                ];
                for (j, edge) in section.windows(2).enumerate() {
                    strip(
                        &mut parts[if j == 1 || j == 3 { 1 } else { 2 }],
                        n * 2,
                        |i| {
                            let k = (i % 16) as f32 * 0.125 - 1.;
                            let h = side * (0.878 - 0.38 * k.powi(4));
                            let m = self.frame(vec2(x, z(i) * 0.5), h);
                            [edge[0], edge[1]].map(|(u, v)| {
                                let p = vec3(u, v, 0.);
                                (m.transform_point3(p), m.transform_vector3(p.normalize()))
                            })
                        },
                    );
                }
            }
        }
        Asset {
            parts,
            ..Default::default()
        }
    }

    fn promenade(&self) -> Promenade {
        let bays = self.bays();
        let mut trim = Batch::default();
        let mut lamps = vec![];
        let gilt = self.gilt();
        // One post goes all the way through the rail. Opals change from
        // amber to blue on the underside, while the tower keeps world up.
        for i in 0..bays {
            let z = -self.lap() * (i as f32 / bays as f32);
            for sign in [-1., 1.] {
                let m = self.frame(vec2(sign * (self.width * 0.5 - INSET), z), 0.);
                block(&mut trim, m, Vec3::ZERO, vec3(0.052, 1.88, 0.052), INK);
                for side in [-1., 1.] {
                    let post = if side > 0. {
                        m
                    } else {
                        m * Mat4::from_rotation_z(std::f32::consts::PI)
                    };
                    for (shape, y, r, h, mat) in [
                        (Shape::Cylinder, 0.115, 0.074, 0.068, INK),
                        (Shape::Cylinder, 0.162, 0.078, 0.034, gilt),
                        (Shape::Cone, 0.233, 0.063, 0.13, VERDIGRIS),
                        (Shape::Gem, 0.49, 0.049, 0.081, gilt),
                        (Shape::Gem, 0.85, 0.055, 0.089, VERDIGRIS),
                        (Shape::Cylinder, 0.885, 0.062, 0.042, gilt),
                    ] {
                        round(&mut trim, post, shape, Vec3::Y * y, r, h, mat);
                    }
                    if !i.is_multiple_of(4) {
                        continue;
                    }
                    let p = post.transform_point3(Vec3::Y * 1.17);
                    let (opal, colour) = if side > 0. {
                        (OPAL, vec3(0.65, 0.32, 0.11))
                    } else {
                        (COOL, vec3(0.11, 0.40, 0.54))
                    };
                    for (shape, y, r, h, mat) in [
                        (Shape::Cylinder, 0.989, 0.092, 0.051, gilt),
                        (Shape::Gem, 1.04, 0.083, 0.071, INK),
                        (Shape::Cylinder, 1.08, 0.095, 0.024, EDGE),
                        (Shape::Gem, 1.17, 0.092, 0.124, opal),
                        (Shape::Cylinder, 1.253, 0.093, 0.019, gilt),
                        (Shape::Cone, 1.295, 0.098, 0.08, VERDIGRIS),
                        (Shape::Gem, 1.348, 0.025, 0.044, EDGE),
                    ] {
                        round(&mut trim, post, shape, Vec3::Y * y, r, h, mat);
                    }
                    for j in 0..4 {
                        let cage = post * Mat4::from_rotation_y(j as f32 * FRAC_PI_2 + 0.785);
                        block(
                            &mut trim,
                            cage,
                            vec3(0., 1.169, 0.082),
                            vec3(0.009, 0.154, 0.015),
                            gilt,
                        );
                    }
                    lamps.push(LightPoint::new(
                        post.transform_point3(Vec3::Y * 1.39),
                        vec3(2.86, 0.23, 0.63),
                        -0.81,
                    ));
                    lamps.push(LightPoint::new(p, colour, 0.88));
                }
            }
        }
        // Cold facets in the gold and glass, fixed in the same chart as
        // the lanterns. A negative diameter requests diffraction spikes.
        for k in 0..bays * 46 {
            let id = self.seed as usize + k * 7;
            let sign = if k % 2 == 0 { 1. } else { -1. };
            let z = -self.lap() * ((k as f32 + hash(id + 1)) / (bays * 46) as f32);
            let half = self.width * 0.5;
            let (x, y) = match k % 7 {
                0 | 1 | 5 => (half - INSET, 0.992),
                2 => (half * 0.774, 0.009),
                6 => (half * (0.1 + 0.47 * hash(id + 6)), 0.009),
                _ => (half - INSET, 0.091),
            };
            for side in [-1., 1.] {
                let pos = self.frame(vec2(sign * x, z), side * y).w_axis.truncate();
                let facet = vec3(3. * hash(id + 2), hash(id + 3), 0.71 * hash(id + 4));
                let size = 0.133 + 0.71 * hash(id + 5).powi(4);
                lamps.push(LightPoint::new(pos, facet, -size));
            }
        }
        let axis = self.tower(&mut trim, &mut lamps);
        Promenade {
            recipe: *self,
            id: mesh_id(),
            deck: Rc::new(self.surface(bays)),
            trim,
            lamps,
            axis,
            wheel_id: mesh_id(),
            wheel: wheel(gilt),
        }
    }

    pub fn draw(&self, b: &mut Batch, points: &mut Vec<LightPoint>, time: f32) {
        // The fold may carry the entire promenade up every tick. Only
        // translate the batch so its GPU mesh and key stay constant.
        let local = Self {
            base_y: 0.,
            ..*self
        };
        let pose = Mat4::from_translation(Vec3::Y * self.base_y);
        LAST.with_borrow_mut(|slot| {
            if slot.as_ref().is_none_or(|a| a.recipe != local) {
                *slot = Some(local.promenade());
            }
            let a = slot.as_ref().unwrap();
            b.mover(a.id, a.deck.clone(), std::iter::once(pose));
            for (key, instances) in &mut b.opaque {
                if matches!(key, Shape::Moving(id, ..) if *id==a.id) {
                    let instance = instances.last_mut().unwrap();
                    // Material 72 carries the layout in params and the
                    // linear brass colour in the unused motion channels.
                    let [r, g, b, _] = self.gilt().0;
                    instance.motion = [r * r, g * g, b * b, -1.];
                    let bays = self.bays() as f32;
                    instance.params = [self.width * 0.5, self.lap() / bays, bays, 72.];
                    break;
                }
            }
            for (&shape, parts) in &a.trim.opaque {
                let instances = b.opaque.entry(shape).or_default();
                instances.extend(parts.iter().copied().map(|mut part| {
                    part.transform.w_axis.y += self.base_y;
                    part.motion[3] = -1.;
                    part
                }));
            }
            a.movement(b, pose, time);
            points.extend(a.lamps.iter().copied().map(|mut p| {
                p.pos[1] += self.base_y;
                p.pos[3] = 0.5;
                p
            }));
        });
    }

    // An upright, one-sided reference at the seam. The dial and the same
    // lit windows are overhead after a lap, underfoot after the next.
    fn tower(&self, b: &mut Batch, lights: &mut Vec<LightPoint>) -> Mat4 {
        let yaw = self.yaw.to_radians();
        let center = vec3(self.center[0], self.base_y, self.center[1]);
        let radius = self.radius + self.width * 0.5 + 11.8;
        // Keep the face on the same bearing even on a larger circle.
        let bearing = 0.485_f32;
        let (s, c) = bearing.sin_cos();
        let span = (radius * radius - (self.radius * c).powi(2)).sqrt() - self.radius * s;
        let offset = vec3(
            self.radius + s * span,
            -1.56 + 0.56 * self.handedness as f32,
            -c * span,
        );
        let axis = at(center, yaw) * at(offset, -bearing);
        let gilt = self.gilt();
        // Suspended open belfry. A narrow core behind the teeth keeps the
        // train readable against both the moon and the city on the other lap.
        for (y, w, h, mat) in [
            (-12.56, 3.92, 0.16, gilt),
            (-12.28, 3.65, 0.44, VERDIGRIS),
            (-12.02, 3.86, 0.11, EDGE),
            (-11.73, 3.38, 0.51, INK),
            (-11.41, 3.71, 0.13, gilt),
            (-6., 1.96, 10.8, INK),
            (-0.47, 4.10, 0.16, gilt),
            (-0.3, 4.21, 0.12, VERDIGRIS),
            (-0.19, 4.07, 0.084, EDGE),
            (1.65, 3.63, 3.63, INK),
            (3.59, 4.11, 0.18, VERDIGRIS),
            (3.75, 4.23, 0.14, gilt),
            (3.88, 3.92, 0.085, EDGE),
            (4.33, 3.32, 0.87, INK),
            (4.83, 3.74, 0.14, gilt),
        ] {
            block(b, axis, Vec3::Y * y, vec3(w, h, w), mat);
        }
        for (y, r, h, mat) in [
            (-12.868, 1.69, 0.45, VERDIGRIS),
            (-13.11, 1.16, 0.09, EDGE),
            (5.01, 1.79, 0.19, VERDIGRIS),
            (5.19, 1.66, 0.16, gilt),
            (5.48, 1.51, 0.47, INK),
            (5.72, 1.59, 0.095, EDGE),
            (6.68, 0.96, 0.15, gilt),
            (7.15, 0.58, 0.89, OPAL),
            (7.67, 0.74, 0.17, gilt),
        ] {
            round(b, axis, Shape::Cylinder, Vec3::Y * y, r, h, mat);
        }
        round(
            b,
            axis,
            Shape::Sphere,
            Vec3::Y * 5.71,
            1.49,
            1.23,
            VERDIGRIS,
        );
        round(b, axis, Shape::Cone, Vec3::Y * 8.43, 0.73, 1.43, VERDIGRIS);
        round(
            b,
            axis * Mat4::from_rotation_z(2. * FRAC_PI_2),
            Shape::Cone,
            Vec3::Y * 13.335,
            1.12,
            0.46,
            VERDIGRIS,
        );
        for y in [-13.58, 9.16] {
            let beacon = axis.transform_point3(Vec3::Y * y);
            b.oval(beacon, vec3(0.15, 0.21, 0.15), OPAL);
            lights.push(LightPoint::new(beacon, vec3(0.92, 0.46, 0.24), 2.6));
        }
        for i in 0..4 {
            let face = face(axis, i);
            let post = face * Mat4::from_translation(vec3(1.79, 0., 1.79));
            for (y, r, h, mat) in [
                (-4.19, 0.18, 16.48, VERDIGRIS),
                (-11.11, 0.29, 0.5, gilt),
                (-10.81, 0.231, 0.18, EDGE),
                (-0.91, 0.25, 0.73, gilt),
                (3.23, 0.23, 0.44, gilt),
                (4.56, 0.107, 1.79, gilt),
                (5.54, 0.15, 0.18, OPAL),
            ] {
                round(b, post, Shape::Cylinder, Vec3::Y * y, r, h, mat);
            }
            for sign in [-1., 1.] {
                let pillar = face * Mat4::from_translation(vec3(sign * 1.79, 0., 1.96));
                block(b, pillar, Vec3::Y * -4.04, vec3(0.067, 16.11, 0.057), EDGE);
                block(
                    b,
                    pillar,
                    vec3(-0.31 * sign, -5.94, -0.62),
                    vec3(0.091, 10.94, 0.108),
                    gilt,
                );
                for y in [-1.51, -3.29, -5.07] {
                    round(
                        b,
                        face,
                        Shape::Gem,
                        vec3(sign * 1.41, y, 1.34),
                        0.11,
                        0.26,
                        OPAL,
                    );
                }
            }
            for y in [-1.51, -3.29, -5.07] {
                block(
                    b,
                    face,
                    vec3(0., y, 1.16),
                    vec3(2.91, 0.12, 0.15),
                    VERDIGRIS,
                );
                let gear = face * Mat4::from_translation(vec3(0., y, 1.25));
                round(
                    b,
                    gear * Mat4::from_rotation_x(FRAC_PI_2),
                    Shape::Cylinder,
                    Vec3::ZERO,
                    0.19,
                    0.94,
                    gilt,
                );
                lens(b, gear, 0.49, 0.137, 0.059, COOL);
            }
            for col in 0..7 {
                let x = (col as f32 - 3.) * 0.437;
                let glass = if hash(self.seed as usize + col + i * 7) < 0.74 {
                    OPAL
                } else {
                    COOL
                };
                block(b, face, vec3(x, 4.32, 1.667), vec3(0.22, 0.66, 0.04), glass);
                block(b, face, vec3(x, 4.41, 1.699), vec3(0.26, 0.051, 0.04), INK);
                block(
                    b,
                    face,
                    vec3(x * 0.61, -8.60, 1.),
                    vec3(0.053, 4.72, 0.08),
                    VERDIGRIS,
                );
            }
            let dial = dial(face);
            for (z, r, d, mat) in [
                (0., 1.79, 0.21, gilt),
                (0.08, 1.69, 0.18, INK),
                (0.164, 1.61, 0.15, EDGE),
                (0.22, 1.54, 0.132, PORCELAIN),
                (0.226, 1.17, 0.16, gilt),
                (0.234, 1.11, 0.174, INK),
                (0.559, 0.144, 0.086, gilt),
                (0.627, 0.079, 0.04, OPAL),
            ] {
                lens(b, dial, z, r, d, mat);
            }
            for j in 0..60 {
                let tick = dial * Mat4::from_rotation_z(TAU * j as f32 / 60.);
                if j % 5 == 0 {
                    let facet = tick.transform_point3(vec3(0., 1.62, 0.26));
                    lights.push(LightPoint::new(facet, vec3(1.21, hash(j), 0.64), -1.17));
                    block(
                        b,
                        tick,
                        vec3(0., 1.341, 0.297),
                        vec3(0.079, 0.23, 0.043),
                        INK,
                    );
                    round(
                        b,
                        tick,
                        Shape::Gem,
                        vec3(0., 0.934, 0.349),
                        0.056,
                        0.121,
                        EDGE,
                    );
                    block(
                        b,
                        tick,
                        vec3(0., 0.545, 0.386),
                        vec3(0.018, 0.535, 0.012),
                        gilt,
                    );
                } else {
                    block(
                        b,
                        tick,
                        vec3(0., 1.417, 0.281),
                        vec3(0.027, 0.099, 0.052),
                        INK,
                    );
                }
            }
        }
        axis
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tower_turns_in_world_time_and_stays_inside_the_fold_clearance() {
        let [h, m, s] = hands(0.);
        let later = hands(1.);
        for (start, (end, period)) in [h, m, s]
            .into_iter()
            .zip(later.into_iter().zip([43200., 3600., 60.]))
        {
            assert!((start - end - TAU / period).abs() < 1e-6);
        }
        for recipe in cases() {
            let art = recipe.promenade();
            let mut batch = Batch::default();
            art.movement(&mut batch, Mat4::IDENTITY, 0.);
            art.movement(&mut batch, Mat4::IDENTITY, 1.);
            let wheels: Vec<_> = batch
                .opaque
                .iter()
                .filter(|(k, _)| matches!(k, Shape::Moving(id,..) if *id==art.wheel_id))
                .flat_map(|(_, items)| items.iter().map(|v| v.transform))
                .collect();
            assert_eq!(wheels.len(), 24);
            for i in 0..12 {
                assert_eq!(wheels[i].w_axis, wheels[i + 12].w_axis);
                assert_ne!(wheels[i].x_axis, wheels[i + 12].x_axis);
            }
            assert!(art.lamps.iter().all(|v| v.pos[1] >= recipe.base_y - 16.));
            assert!(art.lamps.iter().any(|v| v.rgba[3] < 0.));
            assert!(art.lamps.len() < 10_000);
        }
    }

    fn cases() -> [Mobius; 3] {
        let m = Mobius::default();
        [
            m,
            Mobius {
                radius: 8.,
                width: 5.,
                handedness: -1,
                yaw: 57.,
                center: [22., -7.],
                ..m
            },
            Mobius {
                radius: 22.,
                width: 2.4,
                yaw: -673.,
                center: [-96., 96.],
                base_y: 96.,
                ..m
            },
        ]
    }

    #[test]
    fn one_lap_exchanges_rails_and_gravity_two_restore_them() {
        for m in cases() {
            m.validate().unwrap();
            let (origin, yaw) = m.spawn();
            assert_eq!(yaw, 0.);
            let start = m.frame(origin, 0.);
            for sign in [-1., 1.] {
                let lap = Vec2::Y * (sign * m.lap());
                for x in [-m.clearance(), 0., m.clearance()] {
                    let off = Vec2::X * x;
                    let a = m.frame(origin + off, 0.);
                    let b = m.frame(origin - off + lap, 0.);
                    assert!(a.w_axis.abs_diff_eq(b.w_axis, 0.00002));
                    assert!(a.z_axis.abs_diff_eq(b.z_axis, 0.00002));
                    assert!(a.x_axis.abs_diff_eq(-b.x_axis, 0.00002));
                    assert!(a.y_axis.abs_diff_eq(-b.y_axis, 0.00002));
                    let raised = m.frame(origin - off + lap, 2.34);
                    assert!((raised.w_axis - b.w_axis).abs_diff_eq(-a.y_axis * 2.34, 0.00002));
                    assert!(
                        m.frame(origin + off + 2. * lap, 1.63)
                            .abs_diff_eq(m.frame(origin + off, 1.63), 0.00002)
                    );
                }
                assert!(m.frame(lap, 0.).y_axis.dot(start.y_axis) < -0.99999);
            }
        }
    }

    #[test]
    fn metric_preserves_speed_and_direction_while_reversing_and_sliding() {
        for m in cases() {
            for sign in [-1., 1.] {
                let edge = m.advance(Vec2::ZERO, Vec2::X * sign * 100.);
                assert!(m.contains(edge));
                assert!(!m.contains(edge + Vec2::X * sign * 0.001));
                let q = m.advance(edge, vec2(sign * 0.03, -0.03));
                assert!(q.x == edge.x && q.y < edge.y);
                for i in -256..=256 {
                    let p = vec2(edge.x * 0.87, m.lap() * i as f32 / 128.);
                    let d = sign * vec2(0.012, -0.04);
                    let q = m.advance(p, d);
                    let a = m.frame(p, 0.);
                    let b = m.frame(q, 0.);
                    let actual = (b.w_axis - a.w_axis).truncate();
                    let tangent = m
                        .frame((p + q) * 0.5, 0.)
                        .transform_vector3(vec3(d.x, 0., d.y));
                    assert!(
                        actual.distance(tangent) < 0.00012,
                        "{p} {actual} vs {tangent}"
                    );
                    assert!(m.advance(q, -d).distance(p) < 0.00005);
                    assert!((a.determinant() - 1.).abs() < 1e-5);
                }
            }
        }
    }

    fn orientation(c: Camera) -> Quat {
        Quat::from_rotation_y(c.yaw)
            * Quat::from_rotation_x(c.pitch)
            * Quat::from_rotation_z(c.roll)
    }

    #[test]
    fn jumping_view_has_no_horizon_snap_at_a_seam_or_vertical_look() {
        for m in cases() {
            for (yaw, pitch) in [(0., 0.), (-FRAC_PI_2, 0.), (FRAC_PI_2, 0.), (0.671, -0.81)] {
                for lap in -4..=4 {
                    let mut prev = None;
                    for i in -9..=9 {
                        let p = vec2(0., -m.lap() * lap as f32 * 0.5 + i as f32 * 0.011);
                        let local = Camera {
                            p,
                            eye: 2.25,
                            yaw,
                            pitch,
                            roll: 0.04,
                        };
                        let world = m.world_camera(local);
                        let frame = m.frame(local.p, local.eye);
                        let eye = vec3(world.p.x, world.eye, world.p.y);
                        assert_eq!(eye, frame.w_axis.truncate());
                        let rot = orientation(world);
                        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                            let ideal = frame.transform_vector3(orientation(local) * axis);
                            assert!(ideal.distance(rot * axis) < 0.0004, "{m:?} {lap} {i} {yaw}");
                        }
                        if let Some((pt, r)) = prev {
                            assert!(eye.distance(pt) < 0.016 && rot.dot(r).abs() > 0.99998);
                        }
                        prev = Some((eye, rot));
                    }
                }
            }
        }
    }

    #[test]
    fn no_open_mesh_edges_except_the_single_mobius_boundary() {
        use std::collections::HashMap;
        let m = Mobius::default();
        let bays = 48;
        let asset = m.surface(bays);
        let mut edges = HashMap::new();
        for part in &asset.parts {
            for tri in part.indices.as_chunks::<3>().0 {
                let p = |i| part.vertices[tri[i] as usize].position.map(f32::to_bits);
                for j in 0..3 {
                    let mut k = [p(j), p((j + 1) % 3)];
                    k.sort();
                    *edges.entry(k).or_insert(0) += 1;
                }
            }
        }
        assert!(edges.values().all(|&v| v == 1 || v == 2));
        assert_eq!(edges.values().filter(|&&v| v == 1).count(), 2 * bays * 8);
    }

    #[test]
    fn both_faces_meet_the_mesh_under_the_walkers_feet() {
        for m in cases() {
            let a = m.promenade();
            let mut error = 0_f32;
            for lap in [0., 0.0001, 0.312, 0.502, 0.9998, 1., 1.25, 1.75, -0.712] {
                for x in [-0.96, -0.245, 0., 0.376, 0.93] {
                    let frame = m.frame(vec2(m.clearance() * x, -lap * m.lap()), 0.);
                    let foot = frame.w_axis.truncate();
                    let up = frame.y_axis.truncate();
                    let mut nearest = f32::INFINITY;
                    for part in &a.deck.parts {
                        for tri in part.indices.as_chunks::<3>().0 {
                            let pt = |i| Vec3::from(part.vertices[tri[i] as usize].position);
                            let o = pt(0);
                            if o.distance_squared(foot) > 4. {
                                continue;
                            }
                            let u = pt(1) - o;
                            let v = pt(2) - o;
                            let n = u.cross(v);
                            let d = n.dot(up);
                            if d.abs() < 1e-7 {
                                continue;
                            }
                            let r = (foot - o).cross(up) / d;
                            let s = -v.dot(r);
                            let t = u.dot(r);
                            if s >= -0.0001 && t >= -0.0001 && s + t <= 1.0001 {
                                nearest = nearest.min(((o - foot).dot(n) / d).abs());
                            }
                        }
                    }
                    error = error.max(nearest);
                    assert!(nearest < 0.004, "{m:?} x={x} lap={lap} error={nearest}");
                }
            }
            eprintln!(
                "worst sampled contact error {error} m at radius {}",
                m.radius
            );
        }
    }

    #[test]
    fn moving_district_lifts_the_view_and_every_part_on_one_cached_mesh() {
        use dream_scenery::vista::{Fold, Site};
        let m = Mobius::default();
        let site = Site::new(Vec2::ZERO, vec2(24., 17.), 11.85);
        let draw = |m: Mobius| {
            let mut b = Batch::default();
            let mut points = vec![];
            m.draw(&mut b, &mut points, 0.);
            (b.opaque, points)
        };
        let (base, lights) = draw(m);
        let mut max = 0.0_f32;
        for n in 0..=32 {
            let fold = Fold::default().bend(site, n as f32 / 32.);
            let raised = m.above(fold);
            let delta = raised.base_y - m.base_y;
            max = max.max(delta);
            if n == 0 || n == 32 {
                assert!(delta.abs() < 0.01);
            }
            let (parts, points) = draw(raised);
            for (key, items) in &parts {
                for (a, b) in items.iter().zip(&base[key]) {
                    assert!((a.transform.w_axis.y - b.transform.w_axis.y - delta).abs() < 0.00003);
                }
            }
            for (a, b) in points.iter().zip(&lights) {
                assert!((a.pos[1] - b.pos[1] - delta).abs() < 0.00003);
            }
            let c = Camera::default();
            assert!((raised.world_camera(c).eye - m.world_camera(c).eye - delta).abs() < 0.00003);
        }
        assert!(max > 32.);
    }

    #[test]
    fn bounds_and_cache_invalidation() {
        let m = Mobius::default();
        assert_eq!(serde_json::from_str::<Mobius>("{}").unwrap(), m);
        assert!(serde_json::from_str::<Mobius>(r#"{"twists":2}"#).is_err());
        for bad in [
            Mobius {
                center: [0., f32::NAN],
                ..m
            },
            Mobius { base_y: 23., ..m },
            Mobius { width: 0., ..m },
            Mobius {
                radius: f32::INFINITY,
                ..m
            },
            Mobius { handedness: 0, ..m },
            Mobius {
                stone: 1 << 24,
                ..m
            },
        ] {
            assert!(bad.validate().is_err());
        }
        let draw = |m: Mobius| {
            let mut b = Batch::default();
            let mut pts = vec![];
            m.draw(&mut b, &mut pts, 0.);
            assert!(!pts.is_empty() && pts.iter().all(|l| l.pos[3] == 0.5));
            assert!(b.opaque.values().flatten().all(|i| i.motion[3] < 0.));
            *b.opaque
                .keys()
                .find(|k| matches!(k, Shape::Moving(..)))
                .unwrap()
        };
        let key = draw(m);
        assert_eq!(key, draw(m));
        assert_ne!(key, draw(Mobius { radius: 12., ..m }));
    }
}
