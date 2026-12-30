//! Swept sections for leather, turned metal and wire. Dimensions are mm in
//! the drawings and metres in the mesh so the existing material grain fits.
use crate::geometry::{Batch, mesh_id, rgb};
use dream_scenery::{Asset, Part, Vertex};
use glam::{Mat4, Quat, Vec3, vec3};
use std::{f32::consts::TAU, rc::Rc};

#[derive(Clone, Copy)]
pub(super) struct Finish(pub &'static str, pub u32, pub f32, pub f32, pub f32);

pub(super) const STEEL: Finish = Finish("steel", 0x495b71, 0.28, 0.80, 0.22);
pub(super) const DARK: Finish = Finish("steel", 0x212639, 0.36, 0.71, 0.18);
pub(super) const EDGE: Finish = Finish("steel", 0x9cabbb, 0.22, 0.84, 0.26);
pub(super) const GOLD: Finish = Finish("gilt", 0xf1bd72, 0.23, 0.82, 0.39);
pub(super) const BRASS: Finish = Finish("polished brass", 0xb07a42, 0.28, 0.78, 0.18);
pub(super) const WOOD: Finish = Finish("walnut", 0xad532c, 0.36, 0.09, 0.16);
pub(super) const IVORY: Finish = Finish("enamel", 0xf8e8c2, 0.26, 0.13, 0.21);
pub(super) const JADE: Finish = Finish("enamel", 0x35ad9b, 0.16, 0.26, 0.46);

#[derive(Debug)]
pub(super) struct Model(u64, Rc<Asset>);
impl Model {
    pub(super) fn loose(&self, batch: &mut Batch, poses: impl Iterator<Item = Mat4>) {
        batch.mover(self.0, self.1.clone(), poses);
    }
    pub fn draw(&self, batch: &mut Batch, pose: Mat4) {
        // Remain rigid even when the hotel folds.
        batch.mover_with(self.0, self.1.clone(), std::iter::once(pose), super::HELD);
    }
}

#[derive(Default)]
pub(super) struct Form(pub(super) Asset);

impl Form {
    pub fn glaze(&mut self, alpha: f32) {
        self.0.parts.last_mut().unwrap().color[3] = alpha;
    }
    // The moving wick is outside the hotel's baked light field. Warm just
    // the facing trim, cage and fingertips in the lit version of the model.
    pub fn spill(&mut self, source: Vec3) {
        let source = source * 0.001;
        for part in &mut self.0.parts {
            let energy = part
                .vertices
                .iter()
                .map(|v| {
                    let ray = source - Vec3::from_array(v.position);
                    let facing = ray
                        .normalize_or_zero()
                        .dot(Vec3::from_array(v.normal))
                        .max(0.);
                    (0.16 + facing) / (1. + 110. * ray.length_squared())
                })
                .sum::<f32>()
                / part.vertices.len() as f32;
            let energy = energy * (1. - 0.72 * part.metal);
            part.emission += 1.7 * energy;
            part.color[0] *= 1. + energy;
            part.color[1] *= 1. + 0.33 * energy;
        }
    }

    pub fn finish(self) -> Model {
        Model(mesh_id(), Rc::new(self.0))
    }

    // One indexed strip per pair of sections. Use the actual adjacent
    // tangents for normals, including on flutes and asymmetric tapers.
    pub fn rings(
        &mut self,
        f: Finish,
        sides: usize,
        count: usize,
        point: impl Fn(usize, f32) -> Vec3,
    ) {
        let mut part = Part {
            material: f.0.into(),
            color: rgb(f.1),
            roughness: f.2,
            metal: f.3,
            emission: f.4,
            vertices: Vec::with_capacity(count * sides),
            indices: Vec::with_capacity((count - 1) * sides * 6),
        };
        let mut at = Vec::with_capacity(count * sides);
        for i in 0..count {
            for j in 0..sides {
                at.push(point(i, j as f32 * TAU / sides as f32));
            }
        }
        for i in 0..count {
            for j in 0..sides {
                let k = i * sides + j;
                let next = i * sides + (j + 1) % sides;
                let around = at[next] - at[i * sides + (j + sides - 1) % sides];
                let along =
                    at[(i + 1).min(count - 1) * sides + j] - at[i.saturating_sub(1) * sides + j];
                let n = around.cross(along).try_normalize().unwrap_or(Vec3::Y);
                part.vertices.push(Vertex {
                    position: (at[k] * 0.001).into(),
                    normal: n.into(),
                    uv: [j as f32 / sides as f32, i as f32 / (count - 1) as f32],
                });
                if i + 1 < count {
                    let (a, b, w) = (k as u32, next as u32, sides as u32);
                    part.indices.extend([a, b, a + w, b, b + w, a + w]);
                }
            }
        }
        self.0.parts.push(part);
    }
    // Profiles run along the axis in (distance, radius) pairs.
    pub fn turn(&mut self, f: Finish, p: Vec3, axis: Vec3, profile: &[(f32, f32)]) {
        let q = Quat::from_rotation_arc(Vec3::Z, axis.normalize());
        let sides = if profile.iter().any(|&(_, r)| r > 10.) {
            32
        } else {
            16
        };
        self.rings(f, sides, profile.len(), |i, a| {
            let (z, r) = profile[i];
            p + q * vec3(r.max(0.01) * a.cos(), r.max(0.01) * a.sin(), z)
        })
    }
    pub fn collar(&mut self, f: Finish, p: Vec3, axis: Vec3, r: f32, h: f32) {
        let w = h * 0.5;
        let b = (w * 0.64).min(r * 0.19).min(1.6);
        self.turn(
            f,
            p,
            axis,
            &[
                (-w, 0.),
                (-w, r - b),
                (-w + b, r),
                (w - b, r),
                (w, r - b),
                (w, 0.),
            ],
        );
    }
    // Rounded rectangular section with crisp flats and an eased shoulder.
    pub fn fillet(&mut self, f: Finish, center: Vec3, size: Vec3, bevel: f32, rot: Quat) {
        let s = size * 0.5;
        let b = bevel.min(s.min_element() * 0.93);
        let rings = [
            (-s.z, 0.01),
            (-s.z + 0.33 * b, 0.76 * b),
            (-s.z + b, b),
            (s.z - b, b),
            (s.z - 0.33 * b, 0.76 * b),
            (s.z, 0.01),
        ];
        self.rings(f, 16, 6, |i, a| {
            let (z, r) = rings[i];
            let quad = (a * 4. / TAU + 0.001).floor();
            let corner = TAU * (quad + 0.5) / 4.;
            let theta = TAU * quad / 4. + (a - TAU * quad / 4.) * 4. / 3.;
            center
                + rot
                    * vec3(
                        (s.x - b) * corner.cos().signum() + r * theta.cos(),
                        (s.y - b) * corner.sin().signum() + r * theta.sin(),
                        z,
                    )
        });
        let part = self.0.parts.last_mut().unwrap();
        for (row, dir) in [(0, -1.), (5, 1.)] {
            let start = part.vertices.len() as u32;
            for j in 0..16 {
                let mut v = part.vertices[row * 16 + j];
                v.normal = (rot * Vec3::Z * dir).into();
                part.vertices.push(v);
            }
            for j in 1..15 {
                let (a, b) = (start + j, start + j + 1);
                part.indices.extend(if row == 0 {
                    [start, b, a]
                } else {
                    [start, a, b]
                });
            }
        }
    }
    pub fn line(&mut self, f: Finish, r: f32, path: &[Vec3]) {
        self.tube(f, 6, path.len(), |i| (path[i], r));
    }
    // Parallel transport keeps the seam of a bent finger or a braided hose
    // on one side, including over the top of a loop.
    pub fn tube(
        &mut self,
        f: Finish,
        sides: usize,
        count: usize,
        point: impl Fn(usize) -> (Vec3, f32),
    ) {
        let mut x = Vec3::ZERO;
        let mut rings = Vec::with_capacity(count);
        for i in 0..count {
            let (p, r) = point(i);
            let tangent =
                (point((i + 1).min(count - 1)).0 - point(i.saturating_sub(1)).0).normalize();
            x = (x - tangent * tangent.dot(x))
                .try_normalize()
                .unwrap_or_else(|| tangent.any_orthonormal_vector());
            rings.push((p, x * r, tangent.cross(x) * r));
        }
        self.rings(f, sides, count, |i, a| {
            let (p, x, y) = rings[i];
            p + x * a.cos() + y * a.sin()
        });
    }
}
