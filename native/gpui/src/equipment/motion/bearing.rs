//! Fit a concentric ring mechanism once, after validating and seating the
//! tool. A meridian spinning about a diameter sweeps a spherical shell.
//! Rotation about a common centre preserves every link's radial interval,
//! including its decorations. Require space between consecutive intervals
//! before installing bearings. Otherwise keep the original assembly.
use super::*;
use crate::dynamics::facets::Facets;
use dream_scenery::design::{Piece, Shape};

fn rotation(piece: &Piece) -> Quat {
    let [x, y, z] = piece.angles.map(f32::to_radians);
    Quat::from_euler(glam::EulerRot::YXZ, y, x, z)
}

// Squared distance to the closest point on the triangle, including the
// interior of a broad plate or long shaft. Degenerate caps reduce to edges.
fn distance2([a, b, c]: [Vec3; 3]) -> f32 {
    let n = (b - a).cross(c - a);
    let mut inside = n.length_squared() > 0.;
    let mut near = f32::INFINITY;
    for (v, w) in [(a, b), (b, c), (c, a)] {
        inside &= n.dot(v.cross(w)) >= 0.;
        let e = w - v;
        let t = (-v.dot(e) / e.length_squared().max(f32::MIN_POSITIVE)).clamp(0., 1.);
        near = near.min((v + e * t).length_squared());
    }
    if inside {
        a.dot(n).powi(2) / n.length_squared()
    } else {
        near
    }
}

fn surfaces(mesh: &Asset, c: Vec3) -> impl Iterator<Item = [Vec3; 3]> + '_ {
    mesh.parts.iter().flat_map(move |part| {
        part.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(move |tri| tri.map(|i| Vec3::from(part.vertices[i as usize].position) - c))
    })
}

fn extent(mesh: &Asset, c: Vec3) -> f32 {
    mesh.parts
        .iter()
        .flat_map(|p| &p.vertices)
        .map(|v| Vec3::from(v.position).distance_squared(c))
        .fold(0., f32::max)
        .sqrt()
}

struct Cage<'a> {
    rim: &'a Piece,
    radius: f32,
    tube: f32,
    normal: Vec3,
    axis: Vec3,
    reach: f32,
    hub: Option<f32>,
}

impl<'a> Cage<'a> {
    fn read(parts: &'a [Piece], group: &Moving, c: Vec3) -> Option<Self> {
        let joint = group.joint;
        if (c - joint.pivot).cross(joint.axis).length() > 1e-5 {
            return None;
        }
        let mut outer = None;
        let mut hub = None;
        for part in parts {
            if part.repeat != 1 || part.orbit != 0. || Vec3::from(part.at) != c {
                return None;
            }
            match part.form {
                Shape::Ring { radius, tube } => {
                    if outer.is_none_or(|(_, r, t)| radius + tube > r + t) {
                        outer = Some((part, radius, tube));
                    }
                }
                Shape::Oval { size }
                    if hub.is_none() && size[0] == size[1] && size[0] == size[2] =>
                {
                    hub = Some(size[0] * 0.5)
                }
                _ => return None,
            }
        }
        let (rim, radius, tube) = outer?;
        let normal = rotation(rim) * Vec3::Y;
        // Only a meridian spins through a full spherical shell. A dial
        // spinning in its own plane must keep the hole through its centre.
        if normal.dot(joint.axis).abs() > 1e-4
            || tube > radius * 0.2
            || hub.is_some_and(|v| v > radius * 0.5)
        {
            return None;
        }
        Some(Self {
            rim,
            radius,
            tube,
            normal,
            axis: joint.axis,
            reach: extent(&group.mesh, c),
            hub,
        })
    }

    fn fit_scale(&self, frame: &Asset, c: Vec3, split_pin: bool) -> Option<f32> {
        // Require a real crossing of the rim centreline away from both
        // poles. An enclosed ornament or contact on an axle isn't a jam.
        let mut crossed = false;
        let mut nearest = f32::INFINITY;
        let r2 = self.radius * self.radius;
        for tri in surfaces(frame, c) {
            let d2 = distance2(tri);
            nearest = nearest.min(d2);
            crossed |= d2 < r2
                && tri.iter().any(|v| v.length_squared() > r2)
                && tri
                    .iter()
                    .all(|v| v.cross(self.axis).length() > 2. * self.tube);
        }
        let room = nearest.sqrt();
        // With room already available, only the pin needs work. Otherwise
        // leave one gauge for a shoulder, never sacrifice most of a wheel.
        let scale = room / (self.reach + self.tube);
        if split_pin && scale >= 1. {
            Some(1.)
        } else {
            (crossed && room < self.radius - self.tube && scale >= 0.5).then_some(scale)
        }
    }
}

struct Pin<'a> {
    source: &'a Piece,
    axis: Vec3,
    radius: f32,
    ends: [f32; 2],
}

// A slender, straight cross-pin with both ends outside the rim. A spindle
// on the spin axis, a tapered section, or an eccentric linkage stays put.
fn transverse(piece: &Piece, center: Vec3, axis: Vec3, rim: f32) -> Option<Pin<'_>> {
    if piece.repeat != 1 || piece.orbit != 0. {
        return None;
    }
    let q = rotation(piece);
    let (a, b, r) = match &piece.form {
        Shape::Tube {
            path,
            radius,
            tip: None,
        } if path.len() == 2 => (Vec3::from(path[0]), Vec3::from(path[1]), *radius),
        Shape::Turn {
            profile,
            flutes: None,
        } => {
            let &[(0., lo), (u, l), (r, x), (s, y), (v, h), (0., hi)] = profile.as_slice() else {
                return None;
            };
            if r != s || l != lo || h != hi || u > r || v > r || !(lo <= x && x < y && y <= hi) {
                return None;
            }
            (Vec3::Y * lo, Vec3::Y * hi, r)
        }
        _ => return None,
    };
    let a = Vec3::from(piece.at) + q * a - center;
    let b = Vec3::from(piece.at) + q * b - center;
    let d = (b - a).try_normalize()?;
    let ends = [-a.dot(d), b.dot(d)];
    (r > 0.
        && r < rim * 0.1
        && d.dot(axis).abs() < 1e-4
        && a.cross(d).length() < 1e-5
        && ends.iter().all(|&end| end > rim && end < rim * 2.))
    .then_some(Pin {
        source: piece,
        axis: d,
        radius: r,
        ends,
    })
}

fn asset(parts: Vec<Piece>) -> Option<Asset> {
    Design {
        name: "Mount".into(),
        parts,
        suspended: true,
        keep_origin: true,
    }
    .articulated()
    .ok()
}

// The narrow capped face looks into the clearance gap. Close the back
// of each journal too. A pin cap terminates inside its original post.
fn seat(
    source: &Piece,
    center: Vec3,
    dir: Vec3,
    near: f32,
    far: f32,
    r: f32,
    journal: bool,
) -> Piece {
    let length = far - near;
    let mut profile = vec![(0., near), (r * 0.68, near)];
    if journal {
        profile.extend([(r * 0.76, near + length * 0.48), (r * 1.32, far), (0., far)]);
    } else {
        profile.push((r * 1.32, far));
    }
    let x = dir.x.hypot(dir.z).atan2(dir.y);
    let y = dir.x.atan2(dir.z);
    Piece {
        at: center.into(),
        angles: [x.to_degrees(), y.to_degrees(), 0.],
        form: Shape::Turn {
            flutes: None,
            profile,
        },
        ..source.clone()
    }
}

fn attach(to: &mut Asset, other: Asset) {
    to.parts.extend(other.parts);
    to.boxes.extend(other.boxes);
}

fn carriers<'a>(parts: &'a [Piece], groups: &[Moving], c: Vec3) -> Option<Vec<Cage<'a>>> {
    let mut cages: Vec<Cage> = Vec::with_capacity(groups.len());
    for (i, group) in groups.iter().enumerate() {
        let end = groups
            .get(i + 1)
            .map_or(parts.len(), |next| next.joint.first);
        let section = &parts[group.joint.first..end];
        // Only a chain of concentric carriers. A sibling can sweep through
        // the bearing of its neighbour, or have an unrelated attachment.
        if group.joint.parent != i || (i + 1 < groups.len() && section.len() != 1) {
            return None;
        }
        let ring = Cage::read(section, group, c)?;
        if let Some(parent) = cages.last() {
            let inner = surfaces(&groups[i - 1].mesh, c)
                .map(distance2)
                .fold(f32::INFINITY, f32::min)
                .sqrt();
            if parent.normal.dot(ring.axis).abs() > 1e-4 || inner <= ring.reach + ring.tube {
                return None;
            }
        }
        cages.push(ring);
    }
    Some(cages)
}

fn bearings(
    frame: &Asset,
    cages: &[Cage],
    pin: Option<&Pin>,
    c: Vec3,
    scale: f32,
) -> Option<Vec<Asset>> {
    let outer = cages.first()?;
    let facets = Facets::new(frame);
    let hit = |dir| {
        facets
            .cast(frame, [c, dir], 2. * outer.radius, 0., false, |v| v)
            .map(|h| h.0)
    };
    let mut additions = vec![];
    for (i, cage) in cages.iter().enumerate() {
        let mut mounts = vec![];
        let gauge = cage.tube * scale;
        let face = cage.reach * scale + 0.15 * gauge;
        for (side, sign) in [-1., 1.].into_iter().enumerate() {
            let dir = cage.axis * sign;
            // A child's axis is expressed in its parent's rest frame.
            // The bearing must travel with that carrier.
            let far = if i == 0 {
                hit(dir)? + 0.4 * gauge
            } else {
                cages[i - 1].radius * scale
            };
            mounts.push(seat(cage.rim, c, dir, face, far, gauge * 1.3, true));
            if i == 0
                && let Some(pin) = pin
            {
                let dir = pin.axis * sign;
                let depth = hit(dir)?;
                let end = pin.ends[side];
                if !(0.0..=pin.radius * 2.5).contains(&(end - depth)) || depth <= face + pin.radius
                {
                    return None;
                }
                mounts.push(seat(
                    pin.source,
                    c,
                    dir,
                    (depth - 2. * pin.radius).max(face),
                    end,
                    pin.radius,
                    false,
                ));
            }
        }
        let mounts = asset(mounts)?;
        if surfaces(&mounts, c).any(|t| distance2(t) <= (cage.reach * scale).powi(2))
            || (i > 0 && extent(&mounts, c) > cages[i - 1].reach * scale)
        {
            return None;
        }
        additions.push(mounts);
    }
    Some(additions)
}

// The cross-pin's ends stay on the frame. Only the portion joining the
// concentric rings turns with them. Stop both spokes at the hub surface.
fn spokes(core: &[Piece], inner: &Cage, pin: Option<&Pin>, c: Vec3, scale: f32) -> Option<Asset> {
    let spoke = pin.map_or_else(|| inner.axis.cross(inner.normal).normalize(), |p| p.axis);
    if core.iter().any(|p| {
        matches!(p.form, Shape::Ring { .. }) && (rotation(p) * Vec3::Y).dot(spoke).abs() > 1e-4
    }) {
        return None;
    }

    if pin.is_none() && inner.hub.is_none() && core.len() == 1 {
        return Some(Asset::default());
    }
    let mut spokes = vec![];
    let source = pin.map_or(inner.rim, |p| p.source);
    let radius = pin.map_or(inner.tube * 0.75, |p| p.radius.min(inner.tube));
    let start = if let Some(r) = inner.hub {
        if r <= radius {
            return None;
        }
        (r * r - radius * radius).sqrt() * 0.98
    } else {
        0.
    };
    for sign in [-1., 1.] {
        let along = spoke * (sign * scale);
        spokes.push(Piece {
            at: c.into(),
            angles: [0.; 3],
            form: Shape::Tube {
                path: vec![(along * start).into(), (along * inner.radius).into()],
                radius: radius * scale,
                tip: None,
            },
            ..source.clone()
        });
    }
    asset(spokes)
}

pub(super) fn fit(
    plan: &Blueprint,
    body: &Asset,
    groups: &mut [Moving],
    budget: usize,
) -> Option<Asset> {
    let parts = &plan.design.parts;
    let root = groups.first()?.joint;
    if root.spin == 0. {
        return None;
    }
    let fixed = &parts[..root.first];
    let c = Vec3::from(parts[root.first].at);
    let cages = carriers(parts, groups, c)?;
    let outer = cages.first()?;
    let inner = cages.last()?;
    let mut pins = fixed
        .iter()
        .filter_map(|p| transverse(p, c, outer.axis, outer.radius + outer.tube));
    let pin = pins.next();
    if pins.next().is_some() {
        return None;
    }
    if let Some(pin) = &pin {
        // An inferred seat may depend on the very piece being split.
        // Require both anchors to be known and off the pin.
        let Hold::Braced {
            grip: Some(grip),
            muzzle: Some(muzzle),
            ..
        } = plan.hold.as_ref()?
        else {
            return None;
        };
        for anchor in [grip, muzzle] {
            let delta = Vec3::from(*anchor) - c;
            if delta.cross(pin.axis).length() <= 2. * pin.radius
                && (-pin.ends[0]..=pin.ends[1]).contains(&delta.dot(pin.axis))
            {
                return None;
            }
        }
    }
    // Reserve two four-section journals per axis, plus two end caps and
    // spokes. Check the final triangle count too. A failed trial must
    // leave every authored surface and the original detail budget intact.
    let reserve = 1024 * cages.len() + 512 * usize::from(pin.is_some()) + 72;
    let kept: Vec<_> = fixed
        .iter()
        .filter(|p| pin.as_ref().is_none_or(|pin| !std::ptr::eq(*p, pin.source)))
        .cloned()
        .collect();
    let mut frame = asset(kept.clone())?;
    let mut left = (budget + body.triangles()).checked_sub(frame.triangles() + reserve)?;
    crate::hand::finish_design(&mut frame, &kept, &mut left);
    let scale = outer.fit_scale(&frame, c, pin.is_some())?;
    let mut additions = bearings(&frame, &cages, pin.as_ref(), c, scale)?;
    let core = &parts[groups.last()?.joint.first..];
    let pins = spokes(core, inner, pin.as_ref(), c, scale)?;
    if extent(&pins, c) > inner.reach * scale {
        return None;
    }
    additions.push(pins);
    if additions.iter().map(Asset::triangles).sum::<usize>() > reserve {
        return None;
    }
    let mut links = additions.into_iter();
    attach(&mut frame, links.next()?);
    for (group, extra) in groups.iter_mut().zip(links) {
        let mesh = Rc::make_mut(&mut group.mesh);
        if scale < 1. {
            for v in mesh.parts.iter_mut().flat_map(|p| &mut p.vertices) {
                v.position = (c + (Vec3::from(v.position) - c) * scale).into();
            }
            for b in &mut mesh.boxes {
                for i in 0..3 {
                    b[i] = c[i] + (b[i] - c[i]) * scale;
                    b[i + 3] *= scale;
                }
            }
        }
        attach(mesh, extra);
    }
    Some(frame)
}
