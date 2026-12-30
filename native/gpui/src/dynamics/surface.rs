//! Keep a contact in the coordinate system of the part that actually moved.
//! Tapers start in the five authored sockets and become separate Jolt bodies.
use super::facets::Facets;
use super::*;
use crate::flight::Push;
use std::sync::LazyLock;

impl Dynamics {
    /// Apply a physical impulse in N·s directly to a loose body by Jolt handle.
    pub(crate) fn impulse_loose(&self, id: i32, impulse: Vec3, at: Vec3) -> bool {
        impulse.is_finite() && at.is_finite() && self.engine.impulse(id, impulse, at)
    }

    /// Apply up to `peak` N·s to each loose case or gift. Use the nearest
    /// point on its oriented box so an off-centre strike also imparts spin.
    /// Falloff uses squared remaining range. Returns the number pushed.
    #[cfg(test)]
    pub(crate) fn radial_impulse(&self, origin: Vec3, radius: f32, peak: f32) -> usize {
        self.push_loose(Push::radial(origin, radius, 1.), peak, |_, _| true)
    }

    pub(crate) fn push_loose(
        &self,
        push: Push,
        peak: f32,
        exposed: impl Fn(Vec3, i32) -> bool,
    ) -> usize {
        let Push {
            source: origin,
            radius,
            force,
            axis,
            ..
        } = push;
        let peak = peak * force;
        if !origin.is_finite()
            || !radius.is_finite()
            || !peak.is_finite()
            || radius <= 0.
            || peak <= 0.
        {
            return 0;
        }
        let mut count = 0;
        for b in &self.bodies {
            let local = b.pose.inverse().transform_point3(origin);
            let at = match &b.custom {
                Some(c) => c.closest_local_point(local),
                None => {
                    let half = b.size * 0.5;
                    local.clamp(-half, half)
                }
            };
            let delta = at - local;
            let distance = delta.length();
            if distance >= radius || !exposed(b.pose.transform_point3(at), b.id) {
                continue;
            }
            // If the source touches or penetrates the box, push towards
            // the centre. At the exact centre there is no radial direction.
            let center = b
                .custom
                .as_ref()
                .map_or(Vec3::ZERO, loose::CustomBody::local_center);
            let Some(dir) = axis.or_else(|| {
                delta
                    .try_normalize()
                    .or_else(|| (center - local).try_normalize())
                    .map(|v| b.pose.transform_vector3(v))
            }) else {
                continue;
            };
            let raw = dir * (peak * (1. - distance / radius).powi(2));
            let impulse = match &b.custom {
                Some(c) => c.impulse_scale(raw),
                None => raw,
            };
            if self
                .engine
                .impulse(b.id, impulse, b.pose.transform_point3(at))
            {
                count += 1;
            }
        }
        count
    }

    // A table can be seen between the arms of a stand. Use the actual
    // metal and wax here, with the receiving assembly allowed at the end.
    pub(crate) fn clear_impulse(
        &self,
        from: Vec3,
        to: Vec3,
        stand: Option<&Stand>,
        body: Option<i32>,
    ) -> bool {
        let ray = to - from;
        self.surface_hit(from, ray, ray.length())
            .is_none_or(|(_, _, hit)| {
                stand.is_some_and(|s| hit.key == s.key) || body.is_some_and(|id| hit.key == id)
            })
    }

    // Upright stands need their fixed collider released by tip(). Once
    // released the frame and each fallen taper own separate Jolt handles.
    pub(crate) fn push_stands(
        &self,
        push: Push,
        exposed: impl Fn(Vec3, &Stand) -> bool,
    ) -> (bool, Vec<Vec2>) {
        let mut moved = false;
        let mut tips = Vec::new();
        let Some(axis) = push.axis else {
            return (false, tips);
        };
        let taper = |pose: Mat4, h: f32| {
            let up = pose.y_axis.truncate();
            let center = pose.w_axis.truncate();
            let along = (push.source - center).dot(up).clamp(-h * 0.5, h * 0.5);
            center + up * along
        };
        for s in &self.stands {
            let local = s.pose.inverse().transform_point3(push.source);
            let stem = Vec3::Y * local.y.clamp(0.05, 1.24);
            let arm = vec3(local.x.clamp(-0.45, 0.45), 1.02, 0.);
            let mut at = s.pose.transform_point3(
                if local.distance_squared(stem) < local.distance_squared(arm) {
                    stem
                } else {
                    arm
                },
            );
            if s.pieces.is_empty() {
                // Until release a hit anywhere on a taper loads the frame.
                for i in 0..5 {
                    let (pose, h) = s.mounted_taper(i);
                    let p = taper(pose, h);
                    if p.distance_squared(push.source) < at.distance_squared(push.source) {
                        at = p;
                    }
                }
            }
            let power = push.strength(at);
            if power > 0. && exposed(at, s) {
                if s.upright {
                    if power * axis.xz().length() > 0.36 {
                        tips.push(s.prop.at());
                    }
                } else {
                    moved |= self.engine.impulse(s.handle, axis * (power * 72.), at);
                }
            }
            for piece in &s.pieces {
                let at = taper(piece.pose, piece.height);
                let power = push.strength(at);
                if power > 0. && exposed(at, s) {
                    moved |= self.engine.impulse(piece.id, axis * (power * 1.2), at);
                }
            }
        }
        (moved, tips)
    }

    pub(crate) fn surface_at(&self, anchor: &BodyAnchor) -> Option<(Vec3, Vec3)> {
        self.surface_on(anchor, None)
    }

    // Moving a placed prop can replace its rigid body. Preserve the original
    // part-local contact, including the candle socket, on that same instance.
    pub(crate) fn surface_on(
        &self,
        anchor: &BodyAnchor,
        instance: Option<&std::sync::Arc<()>>,
    ) -> Option<(Vec3, Vec3)> {
        let owns = |key, prop: &Prop| match instance {
            Some(id) => std::sync::Arc::ptr_eq(id, &prop.instance),
            None => key == anchor.key,
        };
        let pose = if let Some(b) = self.bodies.iter().find(|b| owns(b.id, &b.prop)) {
            match &b.custom {
                Some(c) => {
                    let m = c.render_transform(b.pose);
                    if b.id != anchor.key {
                        // Editing a loose prop's design or scale replaces its body;
                        // verify the saved local surface still exists there.
                        let at = m.transform_point3(anchor.point);
                        let n = m.transform_vector3(anchor.normal).try_normalize()?;
                        let (dist, _, _, _) =
                            c.surface_hit(b.pose, at + n * 0.012, -n, 0.026)?;
                        if (dist - 0.012).abs() > 0.009 {
                            return None;
                        }
                    }
                    m
                }
                None => b.pose,
            }
        } else {
            let s = self.stands.iter().find(|s| owns(s.key, &s.prop))?;
            match anchor.socket {
                Some(i) => s.taper(i)?.0,
                None => s.pose,
            }
        };
        Some((
            pose.transform_point3(anchor.point),
            pose.transform_vector3(anchor.normal).try_normalize()?,
        ))
    }

    /// Nearest physical face, including the permanent gifts. Return metres
    /// along the ray and the face normal oriented towards the incoming eye.
    pub(crate) fn surface_hit(
        &self,
        eye: Vec3,
        unit: Vec3,
        limit: f32,
    ) -> Option<(f32, Vec3, BodyAnchor)> {
        self.surface_hit_except(eye, unit, limit, None)
    }
    pub(crate) fn surface_hit_except(
        &self,
        eye: Vec3,
        unit: Vec3,
        mut limit: f32,
        removed: Option<i32>,
    ) -> Option<(f32, Vec3, BodyAnchor)> {
        if !eye.is_finite() || !limit.is_finite() || limit <= 0. {
            return None;
        }
        let unit = unit.try_normalize()?;
        let mut best = None;
        let mut cast = |pose: Mat4, key, socket, shape: RigidShape| {
            let inv = pose.inverse();
            let p = inv.transform_vector3(eye - pose.w_axis.truncate());
            let d = inv.transform_vector3(unit);
            if let Some((distance, normal)) = shape.hit(p, d, limit) {
                let normal = if normal.dot(d) > 0. { -normal } else { normal };
                let anchor = BodyAnchor {
                    key,
                    socket,
                    point: p + d * distance,
                    normal,
                };
                limit = distance;
                best = Some((distance, pose.transform_vector3(normal).normalize(), anchor));
            }
        };
        for body in &self.bodies {
            if Some(body.id) != removed && body.custom.is_none() {
                cast(body.pose, body.id, None, RigidShape::Box(body.size));
            }
        }
        for s in &self.stands {
            cast(s.pose, s.key, None, RigidShape::Stand);
            for i in 0..5 {
                if let Some((pose, h)) = s.taper(i) {
                    cast(pose, s.key, Some(i), RigidShape::Wax(h));
                }
            }
        }
        drop(cast);
        for body in &self.bodies {
            if Some(body.id) != removed && let Some(c) = &body.custom
                && let Some((distance, world_normal, local_point, local_normal)) =
                    c.surface_hit(body.pose, eye, unit, limit)
            {
                let anchor = BodyAnchor {
                    key: body.id,
                    socket: None,
                    point: local_point,
                    normal: local_normal,
                };
                limit = distance;
                best = Some((distance, world_normal, anchor));
            }
        }
        best
    }
}

enum RigidShape {
    Box(Vec3),
    Stand,
    Wax(f32),
}

impl RigidShape {
    fn hit(self, p: Vec3, d: Vec3, limit: f32) -> Option<(f32, Vec3)> {
        let end = p + d * limit;
        match self {
            Self::Box(size) => {
                let solid = Solid::new(Vec3::ZERO, size);
                let half = size * 0.5;
                // A segment starting inside only makes contact at the exit.
                let t = if p.abs().cmplt(half).all() {
                    if end.abs().cmplt(half).all() {
                        return None;
                    }
                    (1. - solid.hit_fraction(end, p)?) * limit
                } else {
                    solid.hit_fraction(p, end)? * limit
                };
                let q = p + d * t;
                let axis = (q.abs() - half).abs().min_position();
                Some((t, Vec3::AXES[axis] * q[axis].signum()))
            }
            Self::Stand => {
                // The navigation box fills air between the arms and misses
                // the outer cups. Trace the bare metal, even before release.
                let (model, faces) = &*STAND;
                if !faces.bounds.crosses(p, end) {
                    return None;
                }
                faces
                    .cast(model, [p, d], limit, 0., false, |v| v)
                    .map(|(t, n, _)| (t, n))
            }
            Self::Wax(h) => {
                // Match the taper radius and height, including both flat caps. Compute
                // the chord about its closest point to avoid subtracting two
                // large squared distances when aiming at a thin distant wick.
                let mut nearest = limit;
                let mut best = None;
                let r2 = TAPER_RADIUS * TAPER_RADIUS;
                let half = h * 0.5;
                if d.y != 0. {
                    for sign in [-1., 1.] {
                        let t = (sign * half - p.y) / d.y;
                        if (0. ..=nearest).contains(&t) && (p + d * t).xz().length_squared() <= r2 {
                            nearest = t;
                            best = Some((t, Vec3::Y * sign));
                        }
                    }
                }
                let a = d.xz().length_squared();
                if a > 0. {
                    let mid = -p.xz().dot(d.xz()) / a;
                    let gap = r2 - (p.xz() + d.xz() * mid).length_squared();
                    if gap >= 0. {
                        let chord = (gap / a).sqrt();
                        for t in [mid - chord, mid + chord] {
                            let q = p + d * t;
                            if (0. ..=nearest).contains(&t) && q.y.abs() <= half {
                                return Some((t, q.with_y(0.).try_normalize()?));
                            }
                        }
                    }
                }
                best
            }
        }
    }
}

// The bare stand is common to all attached and released poses.
static STAND: LazyLock<(dream_scenery::Asset, Facets)> = LazyLock::new(|| {
    let model = dream_scenery::generate("stand", 1).unwrap();
    let faces = Facets::new(&model);
    (model, faces)
});
