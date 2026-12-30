//! Compile an XYZ route once. Vehicles, followers and closest-point queries
//! all use the same cumulative distances in metres.
use glam::{DVec3, Vec3};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Travel {
    Loop,
    #[default]
    Once,
    Shuttle,
}

#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub p: Vec3,
    pub forward: Vec3,
}

#[derive(Clone, Debug)]
pub struct Path {
    travel: Travel,
    nodes: Arc<[Node]>,
}

#[derive(Clone, Copy, Debug)]
struct Node {
    p: DVec3,
    forward: DVec3,
    distance: f64,
}

impl Path {
    pub fn new(points: &[[f32; 3]], travel: Travel, smooth: bool) -> Result<Self, String> {
        let closed = travel == Travel::Loop;
        let min = if closed { 3 } else { 2 };
        if !(min..=64).contains(&points.len()) {
            return Err(format!("Use {min}–64 XYZ points for this route."));
        }
        if !points.iter().flatten().all(|v| v.abs() <= 1024.) {
            return Err("Route coordinates must be finite and within ±1024 m.".into());
        }
        let mut knots: Vec<_> = points.iter().map(|&p| Vec3::from(p).as_dvec3()).collect();
        if closed {
            if !knots.iter().any(|&p| p != knots[0] && p != knots[1]) {
                return Err("A loop needs three distinct points.".into());
            }
            if knots.first() != knots.last() {
                knots.push(knots[0]);
            }
        }
        let edges: Vec<_> = knots.windows(2).map(|w| w[1] - w[0]).collect();
        if edges.iter().any(|e| e.length() < 0.01_f32 as f64) {
            return Err("Consecutive route points must be at least 1 cm apart.".into());
        }
        // Centripetal Catmull–Rom uses sqrt(chord length) between knots.
        // Reflect the first and last spans on open paths for straight runout.
        let n = edges.len();
        let prev = if closed { n - 1 } else { 0 };
        let next = if closed { 0 } else { n - 1 };
        let tangent = |i: usize| {
            if !smooth {
                return DVec3::ZERO;
            }
            let before = edges[if i == 0 { prev } else { i - 1 }];
            let after = edges[if i == n { next } else { i }];
            let dir = before.normalize() + after.normalize();
            if dir.length_squared() < 1e-12 {
                return DVec3::ZERO;
            }
            dir / (before.length().sqrt().recip() + after.length().sqrt().recip())
        };
        let mut start = tangent(0);
        let mut nodes = vec![Node {
            p: knots[0],
            forward: start.normalize_or_zero(),
            distance: 0.,
        }];
        for (i, edge) in edges.iter().enumerate() {
            let dt = edge.length().sqrt();
            let end = tangent(i + 1);
            append_span(&mut nodes, knots[i + 1], start * dt, end * dt, 0);
            start = end;
        }
        Ok(Self {
            travel,
            nodes: nodes.into(),
        })
    }

    /// The same piecewise-linear centreline used for motion, including
    /// the closing chord of a loop and any overshoot of a smooth bend.
    pub(crate) fn positions(&self) -> impl Iterator<Item = Vec3> + '_ {
        self.nodes.iter().map(|n| n.p.as_vec3())
    }

    pub fn length(&self) -> f32 {
        self.nodes.last().unwrap().distance as f32
    }

    /// Stop a one-way leader at the endpoints. Followers can then offset
    /// this distance before sampling, without bunching up at either end.
    pub fn head(&self, distance: f32) -> f32 {
        if !distance.is_finite() {
            0.
        } else if self.travel == Travel::Once {
            distance.clamp(0., self.length())
        } else {
            distance
        }
    }

    /// Forward points along increasing travel, including the return leg.
    /// At a sharp corner or turnaround, face the outgoing direction.
    pub fn sample(&self, distance: f32) -> Pose {
        let d = if distance.is_finite() { distance } else { 0. };
        let len = self.length();
        let (d, reverse) = match self.travel {
            Travel::Loop => (d.rem_euclid(len), false),
            Travel::Shuttle => {
                let phase = d.rem_euclid(2. * len);
                if phase >= len {
                    (2. * len - phase, true)
                } else {
                    (phase, false)
                }
            }
            Travel::Once => (d, false),
        };
        // Compare in the same precision as nearest() so that rounding a
        // knot distance can't turn a vehicle back onto the previous chord.
        let i = self
            .nodes
            .partition_point(|k| {
                let s = k.distance as f32;
                s < d || (!reverse && s == d)
            })
            .clamp(1, self.nodes.len() - 1);
        let (a, b) = (self.nodes[i - 1], self.nodes[i]);
        let t = if d >= b.distance as f32 {
            1.
        } else if d <= a.distance as f32 {
            0.
        } else {
            (d as f64 - a.distance) / (b.distance - a.distance)
        };
        let chord = (b.p - a.p).normalize();
        // A sharp path or an exact U-turn has no shared knot tangent.
        let forward = a.forward.lerp(b.forward, t).normalize_or(chord);
        let extra = d - d.clamp(0., len);
        Pose {
            p: (a.p.lerp(b.p, t) + forward * extra as f64).as_vec3(),
            forward: if reverse { -forward } else { forward }.as_vec3(),
        }
    }

    /// Distance on the finite route. Break ties at crossings by first visit.
    pub fn nearest(&self, p: Vec3) -> f32 {
        if !p.is_finite() {
            return 0.;
        }
        let p = p.as_dvec3();
        let mut best = f64::INFINITY;
        let mut distance = 0.;
        for pair in self.nodes.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let edge = b.p - a.p;
            let t = ((p - a.p).dot(edge) / edge.length_squared()).clamp(0., 1.);
            let error = p.distance_squared(a.p.lerp(b.p, t));
            if error < best {
                best = error;
                distance = a.distance + t * (b.distance - a.distance);
            }
        }
        distance as f32
    }
}

// Split cubic Hermite spans until their Bézier handles are within 1 mm of
// the chord and their directions follow it within ~3°. Cap subdivision so
// even extreme bends have a bounded cost. Store analytic tangents for yaw.
fn append_span(nodes: &mut Vec<Node>, end: DVec3, m0: DVec3, m1: DVec3, depth: u8) {
    let start = *nodes.last().unwrap();
    let delta = end - start.p;
    let chord = delta.normalize_or_zero();
    let flat = |m: DVec3| {
        chord.dot(m) >= 0. && chord.cross(m).length() <= 0.003_f64.min(0.05 * m.length())
    };
    if depth < 8 && !(flat(m0) && flat(m1)) {
        let mid = (start.p + end) * 0.5 + (m0 - m1) * 0.125;
        let dm = delta * 0.75 - (m0 + m1) * 0.125;
        append_span(nodes, mid, m0 * 0.5, dm, depth + 1);
        append_span(nodes, end, dm, m1 * 0.5, depth + 1);
    } else if delta != DVec3::ZERO {
        nodes.push(Node {
            p: end,
            forward: m1.normalize_or_zero(),
            distance: start.distance + delta.length(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::vec3;

    const BEND: [[f32; 3]; 3] = [[0., 0., 0.], [3., 0., 0.], [3., 4., 0.]];
    const RING: [[f32; 3]; 5] = [
        [3., 1., 0.],
        [5., 1., 4.],
        [0., 2., 5.],
        [-3., 2., 0.],
        [3., 1., 0.],
    ];

    fn close(a: Vec3, b: Vec3) {
        assert!(a.distance(b) < 1e-4, "{a:?} vs {b:?}");
    }

    #[test]
    fn wire_format() {
        assert_eq!(Travel::default(), Travel::Once);
        for (mode, name) in [
            (Travel::Once, "once"),
            (Travel::Loop, "loop"),
            (Travel::Shuttle, "shuttle"),
        ] {
            let json = serde_json::to_string(&mode).unwrap();
            assert_eq!(json, format!("{name:?}"));
            assert_eq!(serde_json::from_str::<Travel>(&json).unwrap(), mode);
        }
    }

    #[test]
    fn carriage_can_trail_either_end_of_a_stopped_train() {
        for smooth in [false, true] {
            let path = Path::new(&BEND, Travel::Once, smooth).unwrap();
            let len = path.length();
            assert_eq!(path.head(-1.), 0.);
            assert_eq!(path.head(len + 1.), len);
            close(path.sample(-1.).p, -Vec3::X);
            close(path.sample(len + 1.).p, vec3(3., 5., 0.));
            close(path.sample(-1.).forward, Vec3::X);
            close(path.sample(len + 1.).forward, Vec3::Y);
            close(path.sample(len).p, BEND[2].into());
        }
    }

    #[test]
    fn exact_straight_sections_and_reverse_corner() {
        let path = Path::new(&BEND, Travel::Shuttle, false).unwrap();
        assert_eq!(path.length(), 7.);
        assert_eq!(path.head(-3.), -3.);
        assert_eq!(path.head(19.), 19.);
        for offset in [-14., 0., 28.] {
            for (d, p, forward) in [
                (0., Vec3::ZERO, Vec3::X),
                (3., vec3(3., 0., 0.), Vec3::Y),
                (5., vec3(3., 2., 0.), Vec3::Y),
                (7., vec3(3., 4., 0.), -Vec3::Y),
                (9., vec3(3., 2., 0.), -Vec3::Y),
                (11., vec3(3., 0., 0.), -Vec3::X),
            ] {
                let pose = path.sample(offset + d);
                close(pose.p, p);
                close(pose.forward, forward);
            }
        }
    }

    #[test]
    fn nearest_knot_faces_the_outgoing_segment_on_diagonal_paths() {
        let path = Path::new(&[[0.; 3], [1., 1., 0.], [1., 1., 2.]], Travel::Once, false).unwrap();
        let corner = vec3(1., 1., 0.);
        let pose = path.sample(path.nearest(corner));
        close(pose.p, corner);
        close(pose.forward, Vec3::Z);
    }

    #[test]
    fn loop_closes_once_and_preserves_tangent() {
        let ring = Path::new(&RING, Travel::Loop, true).unwrap();
        let len = ring.length();
        assert_eq!(
            len,
            Path::new(&RING[..4], Travel::Loop, true).unwrap().length()
        );
        assert_eq!(ring.head(len * 2.), len * 2.);
        close(ring.sample(len).p, RING[0].into());
        close(ring.sample(-0.4).p, ring.sample(len - 0.4).p);
        close(ring.sample(len + 0.4).p, ring.sample(0.4).p);
        assert!(ring.sample(-0.001).forward.dot(ring.sample(0.001).forward) > 0.99999);
        for p in RING {
            close(ring.sample(ring.nearest(p.into())).p, p.into());
        }
    }

    #[test]
    fn nearest_projects_in_three_dimensions_on_the_finite_route() {
        let path = Path::new(&BEND, Travel::Once, false).unwrap();
        assert_eq!(path.nearest(vec3(1.2, 1., 3.)), 1.2);
        assert_eq!(path.nearest(vec3(3., 2.5, 3.)), 5.5);
        assert_eq!(path.nearest(vec3(-1., 0., 0.)), 0.);
        assert_eq!(path.nearest(vec3(3., 9., 0.)), 7.);
        let triangle = Path::new(&BEND, Travel::Loop, false).unwrap();
        assert_eq!(triangle.length(), 12.);
        assert_eq!(triangle.nearest(vec3(1.5, 2., 0.)), 9.5);
        assert_eq!(triangle.nearest(Vec3::ZERO), 0.);
    }

    #[test]
    fn uneven_spans_keep_speed_and_face_along_motion() {
        let points = [[0., 0., 0.], [20., 1., 0.], [20.2, 1., 0.2], [20., 2., 19.]];
        let path = Path::new(&points, Travel::Once, true).unwrap();
        for p in points {
            close(path.sample(path.nearest(p.into())).p, p.into());
        }
        let mut previous = path.sample(0.).p;
        for i in 1..=(path.length() * 100.) as usize {
            let d = i as f32 * 0.01;
            let pose = path.sample(d);
            let step = pose.p - previous;
            assert!((step.length() - 0.01).abs() < 0.0001, "at {d}: {step:?}");
            assert!(
                step.normalize().dot(pose.forward) > 0.99,
                "at {d}: {pose:?}"
            );
            if i % 20 == 0 {
                assert!((path.nearest(pose.p) - d).abs() < 1e-4);
            }
            previous = pose.p;
        }
    }

    #[test]
    fn reject_invalid_geometry() {
        for points in [
            &[][..],
            &BEND[..1],
            &[[0.; 3]; 2],
            &[[0.; 3], [0., 0., 0.0001]],
            &[[0.; 3], [0., 0., -1200.]],
            &[[0.; 3], [0., f32::NAN, 0.]],
            &[[0.; 3], [f32::INFINITY, 0., 0.]],
        ] {
            assert!(
                Path::new(points, Travel::Once, false).is_err(),
                "{points:?}"
            );
        }
        assert!(Path::new(&BEND[..2], Travel::Loop, true).is_err());
        assert!(Path::new(&[BEND[0], BEND[1], BEND[0]], Travel::Loop, true).is_err());
    }

    #[test]
    fn largest_routes_are_bounded_and_reproducible() {
        let points: [_; 65] = std::array::from_fn(|i| {
            let sign = if i % 2 == 0 { -1. } else { 1. };
            [sign * 1024., i as f32, (i % 3) as f32 * 500.]
        });
        assert!(Path::new(&points, Travel::Loop, true).is_err());
        let a = Path::new(&points[..64], Travel::Loop, true).unwrap();
        let b = Path::new(&points[..64], Travel::Loop, true).unwrap();
        assert_eq!(a.length(), b.length());
        assert!(a.nodes.len() <= 64 * 256 + 1);
        for i in 0..100 {
            let d = a.length() * i as f32 / 100.;
            let pose = a.sample(d);
            assert!(pose.p.is_finite() && pose.forward.is_normalized());
            assert_eq!(pose.p, b.sample(d).p);
            assert_eq!(pose.forward, b.sample(d).forward);
        }
    }

    #[test]
    fn reversals_and_bad_queries_are_finite() {
        for mode in [Travel::Loop, Travel::Once, Travel::Shuttle] {
            let route = [BEND[0], BEND[1], BEND[0], BEND[2]];
            let path = Path::new(&route, mode, true).unwrap();
            for d in [0., 3., f32::NAN, f32::INFINITY, -f32::MAX, f32::MAX] {
                let pose = path.sample(d);
                assert!(pose.p.is_finite() && pose.forward.is_normalized());
                assert!(path.head(d).is_finite());
                assert!((0. ..=path.length()).contains(&path.nearest(Vec3::splat(d))));
            }
        }
    }
}
