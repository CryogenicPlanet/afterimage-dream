//! Two-sided, rigid doorways on the room floor. A pose in the set book is
//! [x, z, degrees], like a room entry. In game coordinates yaw is in radians.
mod frame;
mod traverse;
use crate::{
    data::{heading, xz},
    geometry::{Batch, at},
    navigation::Solid,
};
use glam::{Mat4, Vec2, Vec3, Vec3Swizzles, Vec4, vec2, vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};
pub(crate) use traverse::{approaches, nearest};

pub const MAX_PAIRS: usize = 4;
const JAMB: f32 = 0.20;
const DEPTH: f32 = 0.28;
const LINTEL: f32 = 0.36;
// Rounding an oblique aperture into the room’s f32 coordinates can
// put a point on the rendered plane a few micrometres to either side.
const SEAM: f32 = 0.000004;
const PLAYER_HEIGHT: f32 = 1.77;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pair {
    pub a: [f32; 3],
    pub b: [f32; 3],
    #[serde(default = "default_width")]
    pub width: f32,
    #[serde(default = "default_height")]
    pub height: f32,
}

fn default_width() -> f32 {
    2.
}
fn default_height() -> f32 {
    2.8
}

#[derive(Clone, Copy, Debug)]
pub struct Door {
    pub p: Vec2,
    pub yaw: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Link {
    pub entry: Door,
    pub exit: Door,
    /// Entry world to exit world. For an exit pass use VP * map.inverse().
    pub map: Mat4,
    /// Add to the camera yaw. Pitch, roll, height and vertical speed persist.
    pub yaw: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Contact {
    pub t: f32,
    pub at: Vec3,
    pub out: Vec3,
    /// Includes the part of this move remaining after the intersection.
    pub end: Vec3,
}

impl Pair {
    pub fn doors(&self) -> [Door; 2] {
        [self.a, self.b].map(|[x, z, degrees]| Door {
            p: vec2(x, z),
            yaw: (degrees % 360.).to_radians(),
            width: self.width,
            height: self.height,
        })
    }

    pub fn links(&self) -> [Link; 2] {
        let [a, b] = self.doors();
        [Link::new(a, b), Link::new(b, a)]
    }

    pub fn draw(&self, batch: &mut Batch) {
        for door in self.doors() {
            door.frame(batch);
        }
    }
}

impl Door {
    /// XY aperture centered at the threshold. The front normal is local +Z.
    pub fn matrix(self) -> Mat4 {
        at(xz(self.p, 0.), self.yaw)
    }

    pub fn normal(self) -> Vec2 {
        heading(self.yaw)
    }

    pub fn distance(self, p: Vec2) -> f32 {
        (p - self.p).dot(self.normal())
    }

    fn local(self, p: Vec2) -> Vec2 {
        Vec2::from_angle(self.yaw).rotate(p - self.p)
    }

    /// Counterclockwise from bottom left, seen from the +Z face.
    pub fn corners(self) -> [Vec3; 4] {
        let dx = self.width * 0.5;
        let h = self.height;
        let m = self.matrix();
        [
            vec3(-dx, 0., 0.),
            vec3(dx, 0., 0.),
            vec3(dx, h, 0.),
            vec3(-dx, h, 0.),
        ]
        .map(|p| m.transform_point3(p))
    }

    fn lintel(self) -> Solid {
        Solid::new(
            Vec3::Y * (self.height + LINTEL * 0.5),
            vec3(self.width + 2. * JAMB, LINTEL, DEPTH),
        )
    }

    /// Use the game's capsule against local boxes so a diagonal lintel
    /// doesn't seal the opening beneath it with an axis-aligned world box.
    pub fn blocks(self, p: Vec2, feet: f32) -> bool {
        let local = self.local(p).abs();
        let jamb = Solid::base((self.width + JAMB) * 0.5, 0., JAMB, self.height, DEPTH);
        // Match headroom even on a roof higher than the top of the frame.
        // Otherwise the ceiling clamp drops the rider through the roof.
        jamb.blocks_player(local, feet)
            || (feet > self.height - PLAYER_HEIGHT
                && self.lintel().blocks_player(local, self.height))
    }

    pub fn headroom(self, p: Vec2) -> f32 {
        if self.lintel().blocks_player(self.local(p), self.height) {
            self.height - PLAYER_HEIGHT
        } else {
            f32::INFINITY
        }
    }

    // Project the occupied rectangle onto a candidate separating axis.
    // Include enough approach space for a player's centre on either face.
    fn extent(self, axis: Vec2) -> f32 {
        let n = self.normal();
        axis.perp_dot(n).abs() * (0.5 * self.width + JAMB)
            + axis.dot(n).abs() * (0.5 * DEPTH + 0.22)
    }

    fn overlaps(self, other: Self) -> bool {
        let a = self.normal();
        let b = other.normal();
        [a, a.perp(), b, b.perp()]
            .into_iter()
            .all(|axis| (self.p - other.p).dot(axis).abs() < self.extent(axis) + other.extent(axis))
    }
}

pub fn validate(pairs: &[Pair], bounds: Option<[f32; 4]>) -> Result<(), &'static str> {
    if pairs.len() > MAX_PAIRS {
        return Err("Use up to four linked pairs of doors per room.");
    }
    let [left, back, right, front] = bounds.unwrap_or([-23.75, -16.7, 23.75, 16.7]);
    let mut doors = Vec::with_capacity(pairs.len() * 2);
    for pair in pairs {
        if !(1. ..=5.).contains(&pair.width) || !(2. ..=5.).contains(&pair.height) {
            return Err("Use a portal width of 1–5 m and a height of 2–5 m.");
        }
        if ![pair.a, pair.b]
            .iter()
            .all(|&[x, z, yaw]| x.is_finite() && z.is_finite() && yaw.abs() <= 720.)
        {
            return Err("Use finite portal positions [x,z,degrees] with yaw within ±720°.");
        }
        for door in pair.doors() {
            let dx = door.extent(Vec2::X);
            let dz = door.extent(Vec2::Y);
            if door.p.x - dx < left
                || door.p.y - dz < back
                || door.p.x + dx > right
                || door.p.y + dz > front
            {
                return Err("Keep the whole portal frame and both approaches inside the room.");
            }
            if doors.iter().any(|&other| door.overlaps(other)) {
                return Err("Separate portal frames and leave both approaches clear.");
            }
            doors.push(door);
        }
    }
    Ok(())
}

impl Link {
    fn new(entry: Door, exit: Door) -> Self {
        // A half turn reverses both local X and Z. This is a rotation, so
        // the actor, view and velocity all preserve handedness.
        let yaw = (exit.yaw - entry.yaw).rem_euclid(TAU) - PI;
        let map = at(xz(exit.p, 0.), yaw) * Mat4::from_translation(-xz(entry.p, 0.));
        Self {
            entry,
            exit,
            map,
            yaw,
        }
    }

    pub fn point(self, p: Vec2) -> Vec2 {
        self.map.transform_point3(xz(p, 0.)).xz()
    }

    pub fn vector(self, v: Vec2) -> Vec2 {
        self.map.transform_vector3(xz(v, 0.)).xz()
    }

    /// Pass the original eye XZ. Keep dot(clip, vec4(exit_world, 1)) >= 0.
    /// The mapped eye is behind this plane. A viewer on the entry's +Z
    /// side looks out through the exit's +Z side. Both signs flip behind it.
    pub fn clip(self, eye: Vec2) -> Vec4 {
        let n = self.exit.normal() * self.entry.distance(eye).signum();
        xz(n, 0.).extend(-n.dot(self.exit.p))
    }

    /// A direct sight line ends at the image. Geometry behind the entry
    /// belongs to a different view. The lintel has real depth on either side.
    pub(crate) fn interrupts(self, from: Vec3, to: Vec3) -> bool {
        let d = self.entry;
        let local = |p: Vec3| xz(d.local(p.xz()), p.y);
        self.hit(from, to, 0., 0.).is_some_and(|c| c.t < 1.)
            || d.lintel().crosses(local(from), local(to))
    }

    /// Intersect a swept upright body at its feet, or a ray with zero size.
    /// Cross from either signed side, excluding the start and including the
    /// end. A +Z to -Z crossing departs toward exit +Z, and vice versa.
    pub fn hit(self, from: Vec3, to: Vec3, radius: f32, height: f32) -> Option<Contact> {
        let a = self.entry.distance(from.xz());
        let b = self.entry.distance(to.xz());
        if a.abs() <= SEAM || (a * b > 0. && b.abs() > SEAM) {
            return None;
        }
        let t = if b.abs() <= SEAM { 1. } else { a / (a - b) };
        let at = from + (to - from) * t;
        let x = self.entry.local(at.xz()).x;
        if x.abs() + radius > self.entry.width * 0.5
            || at.y < 0.
            || at.y > self.entry.height - height
        {
            return None;
        }
        let out = self.map.transform_point3(at);
        let mut end = self.map.transform_point3(to);
        // A move ending exactly on the seam can round a few micrometres
        // onto the wrong side. Keep bodies there reversible without a timer.
        if radius > 0. && b.abs() < 5. * SEAM {
            let push = 5. * SEAM - self.exit.distance(end.xz()) * a.signum();
            end += xz(self.exit.normal(), 0.) * push.max(0.) * a.signum();
        }
        Some(Contact { t, at, out, end })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::Camera;

    fn pair() -> Pair {
        serde_json::from_str(r#"{"a":[0,1,0],"b":[5,2,90]}"#).unwrap()
    }

    #[test]
    fn maps_approach_velocity_and_projection_as_one_rigid_motion() {
        for [a, b] in [[0., 90.], [23., -151.], [180., 0.], [720., -720.]] {
            let mut pair = pair();
            pair.a[2] = a;
            pair.b[2] = b;
            let [link, reverse] = pair.links();
            let camera = Camera {
                p: vec2(-0.7, 3.5),
                yaw: 0.2,
                pitch: 0.14,
                roll: -0.04,
                eye: 2.23,
            };
            let other = Camera {
                p: link.point(camera.p),
                yaw: camera.yaw + link.yaw,
                ..camera
            };
            assert!(
                link.vector(-heading(camera.yaw))
                    .abs_diff_eq(-heading(other.yaw), 1e-5)
            );
            assert!((reverse.map * link.map).abs_diff_eq(Mat4::IDENTITY, 1e-5));
            assert!((link.map.determinant() - 1.).abs() < 1e-5);
            for p in link.entry.corners() {
                let q = link.map.transform_point3(p);
                assert!(
                    link.exit
                        .corners()
                        .iter()
                        .any(|corner| q.abs_diff_eq(*corner, 1e-5))
                );
                let view = |c: Camera, p: Vec3| c.matrix(960, 540) * p.extend(1.);
                assert!(view(camera, p).abs_diff_eq(view(other, q), 1e-5));
            }
        }
    }

    #[test]
    fn either_face_crosses_once_and_only_the_far_exit_half_space_is_visible() {
        let [ab, ba] = pair().links();
        for side in [-1., 1.] {
            let from = vec3(0.3, 0.1, 1. + side);
            let to = vec3(-0.1, 0.7, 1. - 0.5 * side);
            let contact = ab.hit(from, to, 0.22, 1.77).unwrap();
            assert!((contact.t - 2. / 3.).abs() < 1e-5);
            assert!(contact.out.abs_diff_eq(vec3(5., 0.5, 2. + 1. / 30.), 1e-5));
            assert!(
                contact
                    .end
                    .abs_diff_eq(vec3(5. + 0.5 * side, 0.7, 1.9), 1e-5)
            );
            let clip = ab.clip(from.xz());
            assert!(clip.dot(contact.out.extend(1.)).abs() < 1e-5);
            assert!(clip.dot(contact.end.extend(1.)) > 0.);
            let eye = ab.map.transform_point3(from);
            assert!(clip.dot(eye.extend(1.)) < 0.);
            let back = ba.hit(contact.end, eye, 0.22, 1.77).unwrap();
            assert!(back.end.abs_diff_eq(from, 1e-5));
            let seam = ab.hit(from, contact.at, 0.22, 1.77).unwrap();
            assert!(ba.hit(seam.end, contact.end, 0.22, 1.77).is_none());
        }
    }

    #[test]
    fn clips_whole_body_at_intersection_and_leaves_room_to_walk_around() {
        let [ab, _] = pair().links();
        let hit = |x, y| {
            ab.hit(vec3(x, y, 5.), vec3(x, y, -5.), 0.22, 1.77)
                .is_some()
        };
        assert!(hit(0.77, 0.) && hit(-0.77, 1.02));
        assert!(!hit(0.79, 0.) && !hit(-0.79, 0.) && !hit(0., 1.04) && !hit(0., -0.1));
        assert!(
            ab.hit(vec3(0.9, 2.7, 2.), vec3(0.9, 2.7, 0.), 0., 0.)
                .is_some()
        );
        assert!(
            ab.hit(vec3(1.1, 0., 2.), vec3(1.1, 0., 0.), 0., 0.)
                .is_none()
        );
        assert!(
            ab.hit(vec3(-0.3, 0., 1.), vec3(0.3, 0., 1.), 0., 0.)
                .is_none()
        );
        assert!(ab.hit(vec3(0., 0., 3.), vec3(0., 0., 2.), 0., 0.).is_none());
        assert!(ab.entry.blocks(vec2(-0.8, 1.), 0.));
        assert!(ab.exit.blocks(vec2(5., 2.8), 0.));
        assert!(!ab.entry.blocks(vec2(0.77, 1.), 1.02));
        assert!(ab.entry.blocks(vec2(0., 1.), 1.04));
        assert!(!ab.entry.blocks(vec2(1.6, 1.), 0.));
    }

    #[test]
    fn angled_threshold_and_maximum_jump_still_cross_on_the_exact_boundary() {
        let mut p = pair();
        for i in 0..96 {
            p.a = [-16.1, 3.6, i as f32 * 3.75];
            p.height = 2. + i as f32 * 0.03;
            let [link, reverse] = p.links();
            let d = link.entry;
            let feet = d.headroom(d.p);
            let end = d.matrix().transform_point3(vec3(0.4, feet, 0.));
            assert!(!d.blocks(end.xz(), feet));
            let step = xz(d.normal(), 0.) * 0.03;
            let hit = link.hit(end + step, end, 0.22, 1.77).unwrap();
            assert_eq!(hit.t, 1.);
            let onward = link.map.transform_point3(end - step);
            assert!(reverse.hit(hit.end, onward, 0.22, 1.77).is_none());
            let back = link.map.transform_point3(end + step);
            assert!(reverse.hit(hit.end, back, 0.22, 1.77).is_some());
        }
    }

    #[test]
    fn fits_rotated_frames_inside_the_room_without_overlap() {
        let mut p = pair();
        assert!(validate(&[p], None).is_ok());
        assert!(validate(&[p], Some([-2., -4., 6., 4.])).is_ok());
        assert!(validate(&[p], Some([-2., -4., 6., 3.])).is_err());
        assert!(validate(&[p, p], None).is_err());
        p.b = [1., 1., 45.];
        assert!(validate(&[p], None).is_err());
        p.b = [4., f32::NAN, 0.];
        assert!(validate(&[p], None).is_err());
        p = pair();
        p.width = 0.4;
        assert!(validate(&[p], None).is_err());
    }
    #[test]
    fn both_faces_leave_the_full_aperture_clear_above_the_sill() {
        use crate::geometry::Mesh;
        let mut p = pair();
        for (width, height) in [(1., 2.), (2., 2.8), (5., 5.)] {
            p.width = width;
            p.height = height;
            p.b[2] = -56.;
            let door = p.doors()[1];
            let mut batch = Batch::default();
            door.frame(&mut batch);
            let mut faces = [false; 2];
            for (&shape, instances) in &batch.opaque {
                let mesh = Mesh::make(shape, &batch);
                for instance in instances {
                    let mat = door.matrix().inverse() * instance.transform;
                    let mut lo = Vec3::splat(f32::INFINITY);
                    let mut hi = -lo;
                    for vertex in &mesh.vertices {
                        let v = mat.transform_point3(Vec3::from_array(vertex.position));
                        lo = lo.min(v);
                        hi = hi.max(v);
                    }
                    let right = width * 0.5;
                    let e = 1e-5;
                    assert!(
                        lo.x >= right - e
                            || hi.x <= -right + e
                            || lo.y >= height - e
                            || hi.y <= 0.022
                    );
                    assert!(lo.y >= -e && hi.y <= height + LINTEL + e);
                    assert!(lo.abs().x.max(hi.abs().x) <= right + JAMB + e);
                    assert!(lo.abs().z.max(hi.abs().z) <= DEPTH * 0.5 + e);
                    if instance.params[2] > 0.6 && (hi.y - lo.y) > 1. {
                        faces[usize::from(lo.z > 0.)] = true;
                    }
                }
            }
            assert_eq!(faces, [true, true]);
            assert_eq!(door.headroom(door.p), height - 1.77);
            assert!(door.headroom(door.p + door.normal()).is_infinite());
        }
    }
}
