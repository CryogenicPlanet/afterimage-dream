//! Joint space is the fitted mesh's bind space, not a T pose. In particular
//! the elbows are already bent by about 39 degrees. Measure flexion from a
//! straight limb and roll from a thumb-up forearm, independently of the scan.
use super::{Actor, BONES, PALETTE, Rig, SkinVertex, cloth, hand_frame, smooth};
use glam::{Mat3, Mat4, Quat, Vec3, vec3};

fn rotation(to: Mat3, from: Mat3) -> Quat {
    Quat::from_mat3(&(to * from.transpose())).normalize()
}

fn socket_limits(u: usize) -> (f32, f32) {
    if u >= 27 { (2.32, 1.28) } else { (2.69, 2.32) }
}

fn hand_bind(rest: &[Vec3], w: usize) -> Quat {
    rotation(
        hand_frame(rest[w] - rest[w - 1], rest[w - 2] - rest[w - 1]),
        hand_frame(rest[w + 1] - rest[w], rest[w + 4] - rest[w]),
    )
}

fn twist(q: Quat, axis: Vec3) -> f32 {
    let q = if q.w < 0. { -q } else { q };
    2. * axis.dot(q.xyz()).atan2(q.w)
}

// The shortest swing moves the axis. The remaining rotation is about it.
fn cone(q: Quat, axis: Vec3, swing: f32, roll: f32) -> Quat {
    let angle = twist(q, axis);
    let tilt = q * Quat::from_axis_angle(axis, -angle);
    let tilt = if tilt.w < 0. { -tilt } else { tilt };
    Quat::from_scaled_axis(tilt.to_scaled_axis().clamp_length_max(swing))
        * Quat::from_axis_angle(axis, angle.clamp(-roll, roll))
}

impl Rig<'_> {
    /// The elbow or knee lies on the intersection circle of two spheres.
    /// Ease the last millimetre of reach into a soft stop. A vanishing
    /// projection of the pole has no preferred side, so use a stable axis.
    pub(super) fn bend(a: f32, b: f32, delta: Vec3, pole: Vec3) -> (Vec3, Vec3) {
        let dir = delta.normalize_or(Vec3::NEG_Y);
        let min = (a * a + b * b + 2. * a * b * 150_f32.to_radians().cos()).sqrt();
        let max = a + b - 0.00015;
        let mut d = delta.length().max(min);
        let spare = (max - d).clamp(-0.001, 0.001);
        if spare < 0.001 {
            d = max - (spare + 0.001).powi(2) / 0.004;
        }
        let k = (d * d + a * a - b * b) / (2. * d);
        let n = pole.reject_from_normalized(dir);
        let fallback = if dir.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
        let n = if n.length_squared() < 1e-10 {
            fallback.reject_from_normalized(dir)
        } else {
            n
        };
        (
            dir * k + n.normalize() * (a * a - k * k).max(0.).sqrt(),
            dir * d,
        )
    }

    pub(super) fn chain(&mut self, u: usize, end: Vec3, delta: Vec3, pole: Vec3) -> Quat {
        let first = self.rest[u + 1] - self.rest[u];
        let (mid, tip) = Self::bend(first.length(), end.length(), delta, pole);
        self.hinge(u, mid, tip - mid)
    }

    /// Match the whole bend plane with the ball joint. This leaves exactly
    /// one degree of freedom at the hinge, even after clip or impact blends.
    fn hinge(&mut self, u: usize, mid: Vec3, tip: Vec3) -> Quat {
        let a = self.rest[u + 1] - self.rest[u];
        let b = self.rest[u + 2] - self.rest[u + 1];
        let axis = a.cross(b).normalize();
        let angle = mid.angle_between(tip);
        let pole = if mid.cross(tip).length_squared() < 1e-10 {
            self.local[u] * b
        } else {
            tip
        };
        let upper = rotation(hand_frame(mid, pole), hand_frame(a, b));
        self.local[u] = upper;
        self.local[u + 1] = Quat::from_axis_angle(
            axis,
            angle.clamp(0.008, 150_f32.to_radians()) - a.angle_between(b),
        );
        upper * self.local[u + 1]
    }

    /// Hand in the untwisted forearm frame. The y axis is the projected
    /// thumb and z points down the radius. Deviation towards the thumb
    /// is negative about x. Flexion is mirrored about y.
    fn hand(&mut self, u: usize, desired: Quat) {
        let w = u + 2;
        let side = self.rest[u].x.signum();
        let a = self.rest[u + 1] - self.rest[u];
        let b = self.rest[w] - self.rest[u + 1];
        let neutral = hand_frame(b, -a);
        let bind = hand_frame(
            self.rest[w + 1] - self.rest[w],
            self.rest[w + 4] - self.rest[w],
        );
        let rest = rotation(neutral, bind);
        let axis = neutral.z_axis;
        let roll = twist(desired * rest.inverse(), axis).clamp(-1.48, 1.48);
        // Roll belongs to the forearm. The carpus can only swing.
        let turn = Quat::from_axis_angle(axis, roll);
        self.local[u + 1] *= turn;
        let direction = turn.inverse() * desired * bind.z_axis;
        let swing = Quat::from_rotation_arc(axis, direction.normalize());
        let mut v = neutral.transpose() * swing.to_scaled_axis();
        v.z = 0.;
        let deviation = if v.x < 0. { 20_f32 } else { 32_f32 }.to_radians();
        let bend = if side * v.y < 0. { 75_f32 } else { 70_f32 }.to_radians();
        let limit = (v.x / deviation).hypot(v.y / bend).max(1.);
        self.local[w] = Quat::from_scaled_axis(neutral * (v / limit)) * rest;
    }

    /// A flat grip loads the palm pad. Approximate its support along
    /// the contact normal with the heel, knuckles and leading edge of
    /// the fingers. Dimensions are in metacarpal lengths. Keep the
    /// contact centre one pad radius inside the skin as the hand rolls.
    pub(super) fn palm(&self, w: usize, pressure: Option<Vec3>) -> Vec3 {
        let finger = self.rest[w + 1] - self.rest[w];
        let centre = finger * 0.73;
        let Some(n) = pressure else { return centre };
        let p = hand_frame(finger, self.rest[w + 4] - self.rest[w]).transpose() * n;
        let width = p.y.abs();
        let depth = (0.27 * p.x.abs() + 0.35 * width - 0.31 * p.z)
            .max(0.27 * p.x.abs() + 0.39 * width + 0.18 * p.z)
            .max(0.255 * p.x.abs() + 0.31 * width + 0.57 * p.z);
        centre + n * (depth * finger.length() - 0.013)
    }
    pub(super) fn reach_hand(&mut self, u: usize, goal: Vec3, pole: Vec3, aim: Quat) {
        self.aim_hand(u, goal, pole, aim, None);
    }

    /// Preserve the contact point when the requested attitude is outside
    /// the wrist cone. Alternate the exact two-link solve and the much
    /// shorter palm lever. Usually the first solve already fits.
    pub(super) fn aim_hand(
        &mut self,
        u: usize,
        goal: Vec3,
        pole: Vec3,
        aim: Quat,
        pressure: Option<Vec3>,
    ) {
        let fore = self.rest[u + 2] - self.rest[u + 1];

        let lever = |q: Quat, rig: &Self| q * rig.palm(u + 2, pressure.map(|n| q.inverse() * n));
        let mut offset = lever(aim, self);
        for _ in 0..if pressure.is_some() { 14 } else { 5 } {
            let lower = self.chain(u, fore, goal - offset, pole);
            self.hand(u, lower.inverse() * aim);
            let next = lever(self.local[u] * self.local[u + 1] * self.local[u + 2], self);
            if next.distance_squared(offset) < 1e-9 {
                break;
            }
            offset = if pressure.is_some() {
                offset.lerp(next, 0.68)
            } else {
                next
            };
        }
    }

    pub(super) fn close_fingers(&mut self, weights: [f32; 2]) {
        for (w, weight) in [(8, weights[1]), (18, weights[0])] {
            let bind = hand_frame(
                self.rest[w + 1] - self.rest[w],
                self.rest[w + 4] - self.rest[w],
            );
            let axis = -self.rest[w].x.signum() * bind.y_axis;
            // The fitted middle finger already has about 21 and 5 degrees
            // of flexion at its first two joints.
            for (i, degrees) in [68_f32, 96., 60.].into_iter().enumerate() {
                let q = &mut self.local[w + 1 + i];
                *q = q.slerp(Quat::from_axis_angle(axis, degrees.to_radians()), weight);
            }
        }
    }

    /// Share overhead reach with the clavicle before locating the shoulder
    /// socket. Measure elevation in chest space, even in a tilted room.
    pub(super) fn raise_shoulder(&mut self, u: usize, target: Vec3) {
        let lift =
            self.world[4].inverse().transform_point3(target).y - (self.rest[u].y - self.rest[4].y);
        let weight = smooth(0.16, 0.52, lift);
        if weight > 0. {
            let q = &mut self.local[u - 1];
            *q = cone(
                *q * Quat::from_rotation_z(self.rest[u].x.signum() * weight * 0.34),
                Vec3::X,
                0.62,
                0.36,
            );
            self.forward(u - 1, u);
        }
    }

    /// Swivel a loaded knee around the hip-to-ankle ray if the captured
    /// sole would require too much inversion or yaw. Keep the ankle centre
    /// and flexion fixed. The allowed interval follows from the dot product
    /// of the two flexion axes as the tibia travels around this circle.
    pub(super) fn plant_leg(&mut self, u: usize, ray: Vec3, pole: Vec3, foot: Quat) {
        let lower = self.chain(u, self.rest[u + 2] - self.rest[u + 1], ray, pole);
        let axis = ray.normalize_or(Vec3::NEG_Y);
        let a = lower * Vec3::X;
        let b = foot * Vec3::X;
        let mut shin = lower;
        let limit = 0.61_f32.cos();
        if a.dot(b) < limit {
            let axial = axis.dot(a) * axis.dot(b);
            let x = a.dot(b) - axial;
            let y = axis.dot(a.cross(b));
            let half = ((limit - axial) / x.hypot(y).max(1e-6))
                .clamp(-1., 1.)
                .acos();
            let angle = y.atan2(x);
            let by = Quat::from_axis_angle(axis, angle - angle.clamp(-half, half));
            self.local[u] = by * self.local[u];
            shin = by * lower;
        }
        self.local[u + 2] = shin.inverse() * foot;
    }

    /// The elbow can swivel on its solution circle without sliding the
    /// hand. Rotate the whole triangle about the reach vector until the
    /// upper bone has the permitted axial twist. The same applies to hips.
    fn socket(&mut self, u: usize) -> Quat {
        let a = self.rest[u + 1] - self.rest[u];
        let b = self.rest[u + 2] - self.rest[u + 1];
        let axis = a.normalize();
        let q = self.local[u];
        let angle = twist(q, axis);
        let (swing, limit) = socket_limits(u);
        let mut upper = q;
        if angle.abs() > limit {
            let ray = (q * (a + self.local[u + 1] * b)).normalize();
            let (s, c) = (angle.signum() * limit * 0.5).sin_cos();
            // For R(t)*q, dot(xyz,axis)*c - w*s must vanish. Its
            // coefficients in cos(t/2), sin(t/2) give the swivel directly.
            let error = |p: Quat| p.xyz().dot(axis) * c - p.w * s;
            let x = error(q);
            let y = error(Quat::from_vec4(ray.extend(0.)) * q);
            let swivel = Quat::from_vec4((-ray * x).extend(y));
            if swivel.length_squared() > 1e-8 {
                upper = swivel.normalize() * q;
            }
        }
        self.local[u] = cone(upper, axis, swing, limit);
        self.local[u] * self.local[u + 1]
    }

    /// A ribcage capsule in the chest frame. Push the reach and pole out
    /// together for a crossing forearm, then restore both bone lengths.
    fn clear_ribs(&self, u: usize, mid: Vec3, tip: Vec3, hand: Quat) -> (Vec3, Vec3) {
        let parent = self.local[u - 1];
        let shoulder = self.rest[u - 1] - self.rest[4] + parent * (self.rest[u] - self.rest[u - 1]);
        let side = self.rest[u].x.signum();
        let elbow = shoulder + parent * mid;
        let lower = parent * tip;
        let palm = parent * hand * ((self.rest[u + 3] - self.rest[u + 2]) * 0.73);
        let outside = |p: Vec3| {
            let d = p - vec3(0., p.y.clamp(-0.17, 0.17), 0.);
            let radius = self.rest[u].x.abs() * 0.84;
            if d.length_squared() >= radius * radius {
                return Vec3::ZERO;
            }
            parent.inverse() * (d.normalize_or(Vec3::X * side) * radius - d)
        };
        let line = lower.with_y(0.);
        let t = (-elbow.dot(line) / line.length_squared().max(1e-6)).clamp(0., 1.);
        let correction = outside(elbow + lower * t);
        let wrist = outside(elbow + lower + palm);
        if correction == Vec3::ZERO && wrist == Vec3::ZERO {
            return (mid, tip);
        }
        let delta = mid + tip + correction + wrist;
        let (elbow, end) = Self::bend(mid.length(), tip.length(), delta, mid + correction);
        (elbow, end - elbow)
    }

    pub(super) fn trunk(&mut self) {
        // A planted crouch counter-rotates against the pelvis. Share the
        // excess up the spine so the chest follows through and the head
        // stays below the same obstacle as the collision proxy.
        let mut carry = Quat::IDENTITY;
        for q in &mut self.local[2..=4] {
            let wanted = carry * *q;
            *q = cone(wanted, Vec3::Y, 0.46, 0.46);
            carry = q.inverse() * wanted;
        }
        for j in [25, 26] {
            self.local[j] = cone(self.local[j], Vec3::Y, 0.94, 1.1);
        }
        for j in [5, 15] {
            self.local[j] = cone(self.local[j], Vec3::X, 0.62, 0.36);
        }
    }

    /// For an already solved pose, interpolate in anatomical coordinates.
    /// Store swing in the plane perpendicular to the bone and the signed
    /// axial angle along it. This cannot choose a shortcut through the
    /// forbidden side of the socket or flip the pole at full extension.
    pub(super) fn coordinates(rest: &[Vec3], j: usize, q: Quat) -> Vec3 {
        let log = |q: Quat| if q.w < 0. { -q } else { q }.to_scaled_axis();
        match j {
            6 | 16 | 27 | 30 | 7 | 17 | 28 | 31 => {
                let axis = (rest[j + 1] - rest[j]).normalize();
                let angle = twist(q, axis);
                log(q * Quat::from_axis_angle(axis, -angle)) + axis * angle
            }
            8 | 18 => log(q * hand_bind(rest, j).inverse()),
            _ => log(q),
        }
    }

    pub(super) fn interpolate(&mut self, angles: &[Vec3; 33]) {
        for (q, angle) in self.local[1..].iter_mut().zip(&angles[1..]) {
            *q = Quat::from_scaled_axis(*angle);
        }
        for u in [6, 16, 27, 30] {
            let a = self.rest[u + 1] - self.rest[u];
            let b = self.rest[u + 2] - self.rest[u + 1];
            let axis = a.normalize();
            let (swing, roll) = socket_limits(u);
            let tilt = angles[u]
                .reject_from_normalized(axis)
                .clamp_length_max(swing);
            self.local[u] = Quat::from_scaled_axis(tilt)
                * Quat::from_axis_angle(axis, angles[u].dot(axis).clamp(-roll, roll));
            let hinge = a.cross(b).normalize();
            let rest = a.angle_between(b);
            let bend = (rest + angles[u + 1].dot(hinge)).clamp(0.008, 150_f32.to_radians());
            self.local[u + 1] = Quat::from_axis_angle(hinge, bend - rest);
            if u < 27 {
                let axis = b.normalize();
                let roll = angles[u + 1].dot(axis).clamp(-1.48, 1.48);
                self.local[u + 1] *= Quat::from_axis_angle(axis, roll);
                self.local[u + 2] =
                    Quat::from_scaled_axis(angles[u + 2].reject_from_normalized(axis))
                        * hand_bind(self.rest, u + 2);
            }
        }
        self.trunk();
        self.finish();
    }

    /// Common exit for procedural IK and captured animation.
    pub(super) fn constrain(&mut self) {
        for q in &mut self.local {
            *q = q.normalize();
        }
        self.trunk();
        for u in [6, 16, 27, 30] {
            let w = u + 2;
            let a = self.rest[u + 1] - self.rest[u];
            let b = self.rest[w] - self.rest[u + 1];
            let lower = self.local[u] * self.local[u + 1];
            let end = lower * self.local[w];
            let mid = self.local[u] * a;
            let tip = lower * b;
            let (mid, tip) = if u < 27 {
                self.clear_ribs(u, mid, tip, end)
            } else {
                (mid, tip)
            };
            self.hinge(u, mid, tip);
            let hinge = self.socket(u);
            self.local[w] = hinge.inverse() * end;
        }
        self.finish();
    }

    fn finish(&mut self) {
        for w in [29, 32] {
            self.local[w] = cone(self.local[w], Vec3::X, 0.61, 0.88);
        }
        for w in [8, 18] {
            self.hand(w - 2, self.local[w]);
            let bind = hand_frame(
                self.rest[w + 1] - self.rest[w],
                self.rest[w + 4] - self.rest[w],
            );
            let axis = -self.rest[w].x.signum() * bind.y_axis;
            for (i, (min, max)) in [(-0.70, 1.20), (-0.08, 1.70), (0., 1.16)]
                .into_iter()
                .enumerate()
            {
                let q = &mut self.local[w + 1 + i];
                *q = Quat::from_axis_angle(axis, twist(*q, axis).clamp(min, max));
            }
            for j in w + 4..=w + 6 {
                let axis = (self.rest[j] - self.rest[j - 1]).normalize();
                self.local[j] = cone(self.local[j], axis, 1.1, 0.6);
            }
        }
        // Pelvis translations (a running stride, crouch, recoil) are root
        // motion. Carry them on the root so even the pelvis link stays rigid.
        self.offset[0] += self.local[0] * self.offset[1];
        self.offset[1] = Vec3::ZERO;
        self.forward(0, BONES);
    }
}

// The original mesh has a single forearm bone. Two additional skinning
// frames per sleeve turn progressively from the ulna to the hand. This
// keeps adjacent influences within half a forearm turn of one another.
const ROLL: usize = super::EYES + 2;
const _: () = assert!(ROLL + 4 == PALETTE);

impl Actor {
    /// Fit once, after tailoring, so the sleeve and arm share the same roll.
    pub(crate) fn fit_forearms(&self, vertices: &mut [SkinVertex]) {
        for (k, e) in [7, 17].into_iter().enumerate() {
            let elbow = self.joints[e];
            let segment = self.joints[e + 1] - elbow;
            let along = segment / segment.length_squared();
            for v in vertices.iter_mut() {
                if !v.joints.contains(&(e as u8)) {
                    continue;
                }
                let t = 2. * smooth(0.08, 0.92, (Vec3::from(v.pos) - elbow).dot(along));
                let slots = [(ROLL + 2 * k) as u8, (ROLL + 2 * k + 1) as u8, e as u8];
                let i = usize::from(t >= 1.);
                let portion = t - i as f32;
                let weights = v.joints.into_iter().zip(v.weights).flat_map(|(j, w)| {
                    if usize::from(j) == e {
                        [(slots[i], w * (1. - portion)), (slots[i + 1], w * portion)]
                    } else {
                        [(j, w), (j, 0.)]
                    }
                });
                (v.joints, v.weights) = cloth::blend(weights);
            }
        }
    }
}

impl Rig<'_> {
    pub(super) fn forearms(&self, bones: &mut [Mat4; PALETTE]) {
        for (k, e) in [7, 17].into_iter().enumerate() {
            let axis = (self.rest[e + 1] - self.rest[e]).normalize();
            let angle = twist(self.local[e], axis);
            for (j, share) in [1., 0.5].into_iter().enumerate() {
                bones[ROLL + 2 * k + j] = self.world[e]
                    * Mat4::from_quat(Quat::from_axis_angle(axis, -share * angle))
                    * Mat4::from_translation(-self.rest[e]);
            }
        }
    }
}
