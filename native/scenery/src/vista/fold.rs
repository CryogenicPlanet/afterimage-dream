//! Intrinsic metres stay fixed for walking, collision and authored edits.
//! In the plane of the bearing and +Y, join two rays by a circular arc.
//! See fold.wgsl for the same map and its inverse-transpose for normals.
use super::Site;
use glam::{Quat, Vec2, Vec3, vec2, vec3};
use serde::{Deserialize, Serialize};

pub const FOLD: &str = include_str!("fold.wgsl");

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Fold {
    /// Degrees clockwise from north (-Z).
    pub azimuth: f32,
    /// Positive angles lift the district. At 180° it returns overhead.
    pub angle: f32,
    pub radius: f32,
    /// Extra metres beyond the site's farthest corner along the bearing.
    pub offset: f32,
    pub seconds: f32,
}
impl Default for Fold {
    fn default() -> Self {
        Self {
            azimuth: 0.,
            angle: 180.,
            radius: 18.,
            offset: 2.,
            seconds: 5.,
        }
    }
}
impl Fold {
    pub fn validate(&self) -> Result<(), &'static str> {
        for (v, min, max, message) in [
            (
                self.azimuth,
                -360.,
                360.,
                "fold azimuth must be within ±360 degrees",
            ),
            (
                self.angle,
                -180.,
                180.,
                "fold angle must be within ±180 degrees",
            ),
            (self.radius, 8., 128., "fold radius must be 8 to 128 metres"),
            (self.offset, 0., 138., "fold offset must be 0 to 138 metres"),
            (
                self.seconds,
                0.,
                60.,
                "fold duration must be 0 to 60 seconds",
            ),
        ] {
            if !(min..=max).contains(&v) {
                return Err(message);
            }
        }
        Ok(())
    }

    /// Vary curvature, keeping the same strip of land in the bend throughout
    /// the transition. A one-metre minimum run also lets edits through zero
    /// angle unwind continuously instead of leaving a tight, vanishing arc.
    pub fn bend(self, site: Site, aspect: f32) -> Bend {
        let angle = self.angle.to_radians();
        let turn = angle * aspect.clamp(0., 1.);
        let length = (angle.abs() * self.radius).max(1.);
        let curvature = turn / length;
        if !curvature.is_normal() {
            return Bend::default();
        }
        let (x, z) = self.azimuth.to_radians().sin_cos();
        let axis = vec2(x, -z);
        let corner = site.center + axis.signum() * site.half;
        let start = axis.dot(corner) + self.offset;
        let (s, c) = (0.5 * turn).sin_cos();
        Bend {
            bend: [axis.x, axis.y, curvature, turn],
            hinge: [start, length, s, c.max(0.)],
        }
    }
}

/// Two vec4 uniforms. All zeroes mean an exact identity.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bend {
    /// XZ bearing, signed curvature (1/m), signed final angle (radians).
    pub bend: [f32; 4],
    /// Start, arc length, sine and cosine of the final half-angle.
    pub hinge: [f32; 4],
}
impl Bend {
    fn forward(self) -> Vec3 {
        vec3(self.bend[0], 0., self.bend[1])
    }
    fn half_angle(self, d: f32) -> (f32, f32) {
        if d >= self.hinge[1] {
            (self.hinge[2], self.hinge[3])
        } else {
            (0.5 * d * self.bend[2]).sin_cos()
        }
    }
    /// A normal offset h scales the tangent by 1-k*h. Continue the inside
    /// heights above 70% radius with a C1 tail approaching 95%.
    /// Use the same height law on both rays to avoid seams and overlaps.
    /// Compressed excess u solves t = u/(1-4u)² with 0 ≤ u < 1/4.
    fn height(self, y: f32) -> f32 {
        let k = self.bend[2];
        let t = k * y - 0.7;
        if t <= 0. {
            y
        } else {
            let scale = 0.5 * (1. + (1. + 16. * t).sqrt());
            (0.7 + t / (scale * scale)) / k
        }
    }
    /// Return the centre line and its unit tangent. The half-angle chord
    /// avoids subtracting nearly equal cosines as a flat street starts to lift.
    fn section(self, d: f32) -> (Vec2, Vec2) {
        if d <= 0. {
            return (vec2(d, 0.), Vec2::X);
        }
        let (s, c) = self.half_angle(d);
        let tangent = vec2(1. - 2. * s * s, 2. * s * c);
        let arc = vec2(c, s) * (2. * s / self.bend[2]);
        (arc + tangent * (d - self.hinge[1]).max(0.), tangent)
    }
    pub fn point(self, p: Vec3) -> Vec3 {
        if self.bend[2] == 0. {
            return p;
        }
        let f = self.forward();
        let d = f.dot(p) - self.hinge[0];
        let (base, tangent) = self.section(d);
        let q = base + tangent.perp() * self.height(p.y);
        (p + f * (q.x - d)).with_y(q.y)
    }
    /// Parallel-transport the camera frame, including its roll. Use intrinsic
    /// p here and in direction(), before passing the eye through point().
    pub fn orientation(self, p: Vec3) -> Quat {
        let f = self.forward();
        let d = f.dot(p) - self.hinge[0];
        if d <= 0. || self.bend[2] == 0. {
            return Quat::IDENTITY;
        }
        let (s, c) = self.half_angle(d);
        Quat::from_xyzw(-f.z * s, 0., f.x * s, c)
    }
    pub fn direction(self, p: Vec3, v: Vec3) -> Vec3 {
        self.orientation(p) * v
    }

    /// Invert a world-space sample for picking. The empty space around the
    /// cylinder axis has no preimage. A straight world ray can cross that
    /// gap and hit the returning district, so keep marching after None.
    pub fn unmap(self, world: Vec3) -> Option<Vec3> {
        if !world.is_finite() {
            return None;
        }
        let k = self.bend[2];
        if k == 0. {
            return Some(world);
        }
        let f = self.forward();
        let x = f.dot(world) - self.hinge[0];
        let y = world.y;
        let z = 1. - k * y;
        let (d, h) = if x <= 0. && z >= 0. {
            (x, y)
        } else {
            let (end, tangent) = self.section(self.hinge[1]);
            let delta = vec2(x, y) - end;
            let tail = delta.dot(tangent);
            if tail >= 0. {
                (self.hinge[1] + tail, delta.dot(tangent.perp()))
            } else if x >= 0. {
                // Rationalised (1 - radial_length) / k is stable near k=0.
                let r = (k * x).hypot(z);
                (
                    (k * x).atan2(z) / k,
                    (2. * y - k * (x * x + y * y)) / (1. + r),
                )
            } else {
                return None;
            }
        };
        let t = k * h - 0.7;
        if t >= 0.25 {
            return None;
        }
        let y = if t <= 0. {
            h
        } else {
            (0.7 + t / (1. - 4. * t).powi(2)) / k
        };
        Some((world + f * (d - x)).with_y(y))
    }

    /// Conservative world AABB for a whole moving tile. In the bearing
    /// frame, height is monotone along the turn and horizontal travel only
    /// reverses at the vertical tangent. Include that extremum between corners.
    pub fn bounds(self, center: Vec3, extent: Vec3) -> (Vec3, Vec3) {
        let k = self.bend[2];
        if k == 0. {
            return (center, extent);
        }
        let f = self.forward();
        let side = f.cross(Vec3::Y);
        let d = f.dot(center) - self.hinge[0];
        let width = f.abs().dot(extent);
        if d + width <= 0. && k * center.y + k.abs() * extent.y <= 0.7 {
            return (center, extent + 0.001);
        }
        let peak = (std::f32::consts::FRAC_PI_2 / k.abs()).clamp(d - width, d + width);
        let heights = [
            self.height(center.y - extent.y),
            self.height(center.y + extent.y),
        ];
        let mut lo = Vec2::splat(f32::INFINITY);
        let mut hi = -lo;
        for x in [d - width, d + width, peak] {
            let (base, tangent) = self.section(x);
            for h in heights {
                let q = base + tangent.perp() * h;
                lo = lo.min(q);
                hi = hi.max(q);
            }
        }
        let mid = 0.5 * (lo + hi);
        let span = 0.5 * (hi - lo);
        let across = side.abs() * side.abs().dot(extent);
        (
            (center + f * (mid.x - d)).with_y(mid.y),
            across + f.abs() * span.x + Vec3::Y * span.y + 0.001,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hotel() -> Site {
        Site::new(Vec2::ZERO, vec2(24., 17.), 11.85)
    }
    fn close(a: Vec3, b: Vec3, tolerance: f32) {
        assert!(a.distance(b) < tolerance, "{a} != {b} within {tolerance}");
    }
    #[test]
    fn recipe_defaults_and_limits() {
        let fold = Fold::default();
        let end = hotel().half.length() + fold.offset + std::f32::consts::PI * fold.radius;
        assert!(end < super::super::WALK_LIMIT);
        assert_eq!(serde_json::from_str::<Fold>("{}").unwrap(), fold);
        assert!(serde_json::from_str::<Fold>(r#"{"axes":4}"#).is_err());
        assert!(fold.validate().is_ok());
        for invalid in [
            Fold {
                azimuth: f32::NAN,
                ..fold
            },
            Fold {
                angle: -181.,
                ..fold
            },
            Fold { radius: 0., ..fold },
            Fold {
                offset: -0.1,
                ..fold
            },
            Fold {
                seconds: f32::INFINITY,
                ..fold
            },
        ] {
            assert!(invalid.validate().is_err());
        }
    }

    #[test]
    fn flat_is_exact_and_all_site_corners_stay_on_the_deck() {
        let mut site = hotel();
        site.center = vec2(12., -31.);
        for azimuth in [-113., 0., 45., 90., 255., 360.] {
            let fold = Fold {
                azimuth,
                offset: 0.,
                ..Fold::default()
            };
            let p = vec3(93., 136., -131.);
            let flat = fold.bend(site, 0.);
            assert_eq!(flat, fold.bend(site, f32::MIN_POSITIVE));
            assert_eq!(flat, Bend::default());
            assert_eq!(flat.point(p), p);
            assert_eq!(flat.direction(p, p), p);
            assert_eq!(flat.unmap(p), Some(p));
            assert_eq!(flat.bounds(p, Vec3::ONE), (p, Vec3::ONE));
            let b = fold.bend(site, 1.);
            for sx in [-1., 1.] {
                for sz in [-1., 1.] {
                    let corner = site.center + vec2(sx, sz) * site.half;
                    let eye = vec3(corner.x, 1.7, corner.y);
                    close(b.point(eye), eye, 0.00002);
                    close(b.direction(eye, Vec3::Y), Vec3::Y, 0.00001);
                }
            }
        }
    }

    #[test]
    fn the_same_strip_turns_vertical_then_returns_overhead() {
        for sign in [-1., 1.] {
            let fold = Fold {
                angle: 180. * sign,
                ..Fold::default()
            };
            let r = fold.radius;
            let p = vec3(7., 1.7, -19.);
            let far = p - Vec3::Z * (r * std::f32::consts::PI + 6.);
            let half = fold.bend(hotel(), 0.5);
            close(
                half.point(far),
                vec3(7., sign * (2. * r + 6.), -19. - 2. * r + sign * 1.7),
                0.00003,
            );
            close(half.direction(far, -Vec3::Z), sign * Vec3::Y, 0.00001);
            let full = fold.bend(hotel(), 1.);
            close(
                full.point(far),
                vec3(7., sign * 2. * r - 1.7, -13.),
                0.00003,
            );
            close(full.direction(far, Vec3::Y), -Vec3::Y, 0.00001);
            assert_eq!(full.unmap(p.with_y(sign * r)), None);
            assert_eq!(full.unmap(Vec3::NAN), None);
            for seam in [p, far + 6. * Vec3::Z] {
                for side in [-0.0001, 0.0001] {
                    let near = seam + side * Vec3::Z;
                    close(full.point(near), full.point(seam), 0.0002);
                    close(
                        full.direction(near, Vec3::Y),
                        full.direction(seam, Vec3::Y),
                        0.00001,
                    );
                }
            }
        }
    }

    #[test]
    fn local_gravity_is_perpendicular_to_travel_even_at_tall_heights() {
        for angle in [-180., -67., 45., 180.] {
            for aspect in [0.00001, 0.4, 1.] {
                let b = Fold {
                    angle,
                    azimuth: 63.,
                    ..Fold::default()
                }
                .bend(hotel(), aspect);
                let f = b.forward();
                for d in [-5., b.hinge[1] * 0.7, b.hinge[1] + 14.] {
                    for y in [-70., -4., 0., 1.7, 19., 70.] {
                        let p = f * (d + b.hinge[0]) + vec3(0., y, 0.);
                        let delta = |v: Vec3| b.point(p + v * 0.05) - b.point(p - v * 0.05);
                        let along = delta(f);
                        let up = delta(Vec3::Y);
                        assert!(along.length() > 0.004 && up.length() > 0.);
                        close(along.normalize(), b.direction(p, f), 0.003);
                        close(up.normalize(), b.direction(p, Vec3::Y), 0.022);
                        close(b.unmap(b.point(p)).unwrap(), p, 0.003);
                    }
                }
            }
        }
    }

    #[test]
    fn curved_tile_bounds_include_the_bulge_between_corners() {
        for angle in [-180., -107., 56., 180.] {
            for azimuth in [0., 34., 91., -171.] {
                let b = Fold {
                    angle,
                    azimuth,
                    ..Fold::default()
                }
                .bend(hotel(), 1.);
                let c = b.forward() * (b.hinge[0] + 30.);
                let r = vec3(39., 27., 45.);
                let (mid, span) = b.bounds(c, r);
                for x in -10..=10 {
                    for z in -10..=10 {
                        for y in [-1., 0., 1.] {
                            let p = c + r * vec3(x as f32 * 0.1, y, z as f32 * 0.1);
                            assert!((b.point(p) - mid).abs().cmple(span).all());
                        }
                    }
                }
            }
        }
    }
}
