//! A rotating 4D projection. Its edges are light, and pass through matter. Per-edge matrices
//! fit geometry::Shape::Cylinder, radius one and Y from -0.5 to 0.5.
use glam::{DVec4, Mat4, Vec3, vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hyperwire {
    vertices: Vec<[f32; 4]>,
    /// Source, target, sRGB24.
    edges: Vec<(u8, u8, u32)>,
    /// Ordered axes, initial degrees, degrees per simulation second.
    planes: Vec<(String, f32, f32)>,
    center: [f32; 3],
    scale: f32,
    radius: f32,
    distance: f32,
}

fn axes(plane: &str) -> Result<(usize, usize), &'static str> {
    let [a, b] = plane.as_bytes() else {
        return Err("Use two axes, e.g. xw.");
    };
    let axis = |c| b"xyzw".iter().position(|p| p == c);
    match (axis(a), axis(b)) {
        (Some(i), Some(j)) if i != j => Ok((i, j)),
        _ => Err("Use two different axes from xyzw."),
    }
}
impl Hyperwire {
    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }
    pub fn center(&self) -> Vec3 {
        Vec3::from_array(self.center)
    }

    pub fn validate(&self) -> Result<Vec3, &'static str> {
        // A turning edge may briefly disappear into W. A static wire must
        // have something to draw in its sole pose.
        if !self.spinning() {
            let mut visible = false;
            self.pose(0., |_, _, m| visible |= m.is_some())?;
            if !visible {
                return Err(
                    "All projected edges collapse. Rotate the wire or separate its endpoints.",
                );
            }
        }
        self.bounds()
    }

    /// Maximum absolute XYZ from the pivot, including every future rotation.
    fn bounds(&self) -> Result<Vec3, &'static str> {
        if !(2..=96).contains(&self.vertices.len())
            || !(1..=48).contains(&self.edge_count())
            || self.planes.len() > 12
            || !(0.002..=0.5).contains(&self.radius)
            || !(0.1..=128.).contains(&self.distance)
            || !(0.001..=100.).contains(&self.scale)
        {
            return Err(
                "Use 2–96 points, 1–48 edges, ≤12 planes, radius .002–.5, distance .1–128 and scale .001–100.",
            );
        }
        for &(a, b, color) in &self.edges {
            if a.max(b) as usize >= self.vertices.len()
                || self.vertices[a as usize] == self.vertices[b as usize]
                || color > 0xffffff
            {
                return Err("Use distinct endpoints, valid indices and RGB24.");
            }
        }
        for (plane, phase, speed) in &self.planes {
            axes(plane)?;
            if !(phase.abs() <= 3600. && speed.abs() <= 720.) {
                return Err("Use phase ±3600° and speed ±720°/s.");
            }
        }
        let d = self.distance as f64;
        let mut r = 0f64;
        for &point in &self.vertices {
            let length = DVec4::from_array(point.map(f64::from)).length();
            if !length.is_finite() || d - length <= 0.05 {
                return Err("Keep all 4D points at least .05 inside the eye distance.");
            }
            r = r.max(length);
        }
        // Maximize d*sqrt(r²-w²)/(d-w) over -r..r. Peak at w=r²/d.
        let reach =
            2.25 * self.radius + (self.scale as f64 * r * d / ((d - r) * (d + r)).sqrt()) as f32;
        let extent = self.center().abs() + Vec3::splat(reach);
        if !extent.cmple(vec3(5., 7., 5.)).all() {
            return Err("Reduce scale to fit every orientation in the motion volume.");
        }
        Ok(extent)
    }

    /// Sample once per motion tick. Preserve the edge index when projection
    /// momentarily collapses a rod. Only project non-degenerate edges.
    pub fn pose(
        &self,
        seconds: f64,
        mut emit: impl FnMut(usize, u32, Option<Mat4>),
    ) -> Result<(), &'static str> {
        self.bounds()?;
        if !seconds.is_finite() {
            return Err("Expected finite simulation time.");
        }
        // Near the eye, division by d−w amplifies rotation roundoff.
        // Keep the same precision as the bounds until after projection.
        let mut points = [DVec4::ZERO; 96];
        let points = &mut points[..self.vertices.len()];
        for (p, &v) in points.iter_mut().zip(&self.vertices) {
            *p = DVec4::from_array(v.map(f64::from));
        }
        for (plane, phase, speed) in &self.planes {
            let (a, b) = axes(plane)?;
            let degrees = seconds.mul_add(*speed as f64, *phase as f64);
            if !degrees.is_finite() {
                return Err("Time exceeds motion range.");
            }
            let (s, c) = degrees.rem_euclid(360.).to_radians().sin_cos();
            for p in &mut *points {
                (p[a], p[b]) = (c * p[a] - s * p[b], s * p[a] + c * p[b]);
            }
        }
        let origin = self.center().as_dvec3();
        let d = self.distance as f64;
        let scale = self.scale as f64 * d;
        for p in &mut *points {
            *p = (origin + p.truncate() * (scale / (d - p.w))).extend(1.);
        }
        for (i, &(a, b, color)) in self.edges.iter().enumerate() {
            let a = points[a as usize].truncate().as_vec3();
            let b = points[b as usize].truncate().as_vec3();
            let y = b - a;
            let rod = (y.length_squared() >= 0.002f32.powi(2)).then(|| {
                let axis = y.normalize();
                let x = axis.any_orthonormal_vector();
                Mat4::from_cols(
                    (x * self.radius).extend(0.),
                    y.extend(0.),
                    (x.cross(axis) * self.radius).extend(0.),
                    ((a + b) * 0.5).extend(1.),
                )
            });
            emit(i, color, rod);
        }
        Ok(())
    }
}

// Keep one set of 4D samples even when the object is instanced.
impl Hyperwire {
    pub(super) fn spinning(&self) -> bool {
        self.planes.iter().any(|p| p.2 != 0.)
    }
    pub(super) fn draw(&self, run: &super::Run, batch: &mut crate::geometry::Batch) {
        use crate::geometry::{Paint, Shape};
        const GILT: Paint = Paint::new(0xe99c49, 0.23, 0.87, 0.12, 73.);
        const CRYSTAL: Paint = Paint::new(0xffe3b5, 0.16, 0.46, 0., 75.);
        let mut put = |shape, local: Mat4, paint| {
            for root in &run.frames {
                batch.put(shape, root.to * local, paint);
            }
        };
        let mut seen = [false; 96];
        let pose = self.pose(run.age.max(0.), |i, color, matrix| {
            let Some(m) = matrix else { return };
            let (a, b, _) = self.edges[i];
            put(Shape::Cylinder, m, Paint::new(color, 0.22, 0.54, 0., 74.));
            let length = m.y_axis.truncate().length();
            let band = (self.radius / length).min(0.075);
            // Face the braid away from the pivot. The cylinder's arbitrary
            // seam can flip during the projection. Retract the braid under
            // the glass near a radial or foreshortened edge.
            let y = m.y_axis.truncate() / length;
            let normal = y.cross(m.w_axis.truncate() - self.center());
            let spread = ((length / self.radius - 6.) * 0.1).clamp(0., 1.);
            let reach = (normal.length() / self.radius).min(1.);
            if spread * reach > 0.05 {
                let x = normal.normalize() * (self.radius * (0.5 + 0.5 * spread * reach));
                let braid = Mat4::from_cols(
                    x.extend(0.),
                    m.y_axis * (1. - 5.8 * band),
                    x.cross(y).extend(0.),
                    m.w_axis,
                );
                put(Shape::Filigree, braid, GILT);
            }
            for (v, sign) in [(a, -1.), (b, 1.)] {
                if length > 4. * self.radius {
                    let shift = Vec3::Y * sign * (0.5 - band * 2.62);
                    let ferrule = m
                        * Mat4::from_translation(shift)
                        * Mat4::from_scale(vec3(1., band * 2.16, 1.));
                    put(Shape::Ferrule, ferrule, GILT);
                }
                if !seen[v as usize] {
                    let p = m.transform_point3(Vec3::Y * sign * 0.5);
                    let size = Vec3::splat(2.23 * self.radius);
                    let tilt = glam::Quat::from_rotation_z(v as f32 * 2.4);
                    put(
                        Shape::Gem,
                        Mat4::from_scale_rotation_translation(size, tilt, p),
                        CRYSTAL,
                    );
                }
            }
            seen[a as usize] = true;
            seen[b as usize] = true;
        });
        debug_assert!(pose.is_ok());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wire() -> Hyperwire {
        Hyperwire {
            vertices: vec![[0.; 4], [1., 0., 0., 0.]],
            edges: vec![(0, 1, 0xabcdef)],
            planes: vec![("xy".into(), 90., 0.), ("yw".into(), 0., 30.)],
            center: [0., 2., 0.],
            scale: 1.,
            radius: 0.02,
            distance: 2.,
        }
    }

    #[test]
    fn ordered_rotations_reach_the_perspective_bound_and_close() {
        let w = wire();
        let bounds = w.validate().unwrap();
        // XY sends +X to +Y. At 30° in YW, W=1/2 and Y=√3/2.
        for (time, y) in [
            (0., 1.),
            (1., 2. / 3f32.sqrt()),
            (7., -3f32.sqrt() * 0.4),
            (12., 1.),
            (12. * 1e9 + 1., 2. / 3f32.sqrt()),
        ] {
            let mut rod = None;
            w.pose(time, |_, _, m| rod = m).unwrap();
            let m = rod.unwrap();
            let end = m.transform_point3(Vec3::Y * 0.5);
            assert!(
                end.distance(w.center() + Vec3::Y * y) < 1e-5,
                "{time}: {end:?}"
            );
            assert!(end.y + 2.23 * w.radius <= bounds.y);
        }
    }

    #[test]
    fn repeated_rotations_near_the_eye_keep_the_end_cap_in_bounds() {
        let mut w = wire();
        w.center = [0.; 3];
        w.distance = 128.;
        w.radius = 0.002;
        w.scale = 0.001;
        let r = 127.94549f32;
        w.vertices[1] = [0., r, 0., 0.];
        let peak = (r / w.distance).asin().to_degrees();
        w.planes = vec![("yw".into(), peak / 12., 0.); 12];
        let bounds = w.validate().unwrap();
        let mut rod = None;
        w.pose(0., |_, _, m| rod = m).unwrap();
        let tip = rod.unwrap().transform_point3(Vec3::Y * 0.5);
        assert!(tip.y + 2.23 * w.radius <= bounds.y, "{tip:?} {bounds:?}");
    }

    #[test]
    fn clipped_edges_keep_their_indices_and_reappear_without_singular_matrices() {
        let mut w = wire();
        w.center = [0.; 3];
        w.vertices
            .extend([[0.0019, 0., 0., 0.], [0.002, 0., 0., 0.]]);
        w.edges.extend([(0, 2, 1), (0, 3, 2)]);
        let sample = |time| {
            let mut edges = vec![];
            w.pose(time, |i, color, m| {
                if let Some(m) = m {
                    assert!(m.is_finite() && m.determinant() > 0.);
                }
                edges.push((i, color, m.is_some()));
            })
            .unwrap();
            edges
        };
        assert_eq!(
            sample(3.),
            [(0, 0xabcdef, false), (1, 1, false), (2, 2, false)]
        );
        assert_eq!(
            sample(12.),
            [(0, 0xabcdef, true), (1, 1, false), (2, 2, true)]
        );
    }

    #[test]
    fn a_static_wire_needs_one_visible_edge_but_may_start_edge_on_while_turning() {
        let mut w = wire();
        w.planes[1].1 = 90.;
        assert!(w.validate().is_ok());
        w.planes[1].2 = 0.;
        assert!(w.validate().is_err());
        w.vertices.push([0., 0., 1., 0.]);
        w.edges.push((0, 2, 1));
        assert!(w.validate().is_ok());
    }

    #[test]
    fn unsafe_future_rotations_and_bad_times_emit_no_partial_frame() {
        let mut w = wire();
        for time in [f64::NAN, f64::INFINITY, f64::MAX] {
            assert!(w.pose(time, |_, _, _| panic!("partial frame")).is_err());
        }
        // Initially W=0, but this point will swing too near the eye.
        w.scale = 0.1;
        w.distance = 1.049;
        assert!(w.pose(0., |_, _, _| panic!("partial frame")).is_err());
        w.distance = 1.051;
        assert!(w.validate().is_ok());
    }
}
