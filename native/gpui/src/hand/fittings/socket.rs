//! A held object has no floor. Trace support from the hand instead, before
//! fitting decorative trim. Only a single missing joint may be inferred.
use super::*;
use crate::{dynamics::facets::Facets, navigation::Solid};
use anyhow::{Result, bail};

fn gap(a: Solid, b: Solid) -> Vec3 {
    let d = b.center - a.center;
    d.signum() * (d.abs() - 0.5 * (a.size + b.size)).max(Vec3::ZERO)
}

fn nearest(a: &[Solid], b: &[Solid]) -> Vec3 {
    let mut shortest = Vec3::splat(f32::INFINITY);
    for &p in a {
        for &q in b {
            let v = gap(p, q);
            if v == Vec3::ZERO {
                return v;
            }
            if v.length_squared() < shortest.length_squared() {
                shortest = v;
            }
        }
    }
    shortest
}

// Keep the segmented bounds of bent rods, hollow rings and plates with
// cutouts. An overall bounding box would close the mouth of a fork.
fn component(bounds: &[Vec<Solid>], start: usize, tolerance: f32) -> Vec<usize> {
    let mut indices = vec![start];
    let mut i = 0;
    while i < indices.len() {
        for (j, other) in bounds.iter().enumerate() {
            if !indices.contains(&j) && nearest(&bounds[indices[i]], other).length() <= tolerance {
                indices.push(j);
            }
        }
        i += 1;
    }
    indices
}

fn shaft(piece: &Piece) -> Option<(Vec3, Vec3, f32)> {
    let (at, q) = frame(piece);
    let (a, b, r) = match &piece.form {
        Shape::Turn {
            profile,
            flutes: None,
        } => {
            let &(0., start) = profile.first()? else {
                return None;
            };
            let &(0., end) = profile.last()? else {
                return None;
            };
            let r = profile.iter().map(|p| p.0).fold(0., f32::max);
            (Vec3::Y * start, Vec3::Y * end, r)
        }
        Shape::Tube { path, radius, tip } if path.len() == 2 => (
            Vec3::from(path[0]),
            Vec3::from(path[1]),
            radius.min(tip.unwrap_or(*radius)),
        ),
        Shape::Box { size, .. } => {
            let s = Vec3::from(*size) * 0.5;
            let axis = Vec3::AXES[s.max_position()];
            if (s - s * axis).max_element() > 2. * s.min_element() {
                return None;
            }
            (s * axis, -s * axis, s.min_element())
        }
        _ => return None,
    };
    let world = |p| at * 0.001 + q * p;
    (piece.repeat == 1 && r >= 0.001 && a.distance(b) >= 6. * r).then(|| (world(a), world(b), r))
}

// Seat both shoulders inside the measured surfaces. Size the pin relative
// to its handle so model-unit changes scale the hardware too.
fn joint(end: Vec3, dir: Vec3, gap: f32, radius: f32) -> Asset {
    let mut m = Form::default();
    let (p, l, r) = (end * 1000., gap * 1000., radius * 1000.);
    let w = r.min(l * 0.32);
    let neck = (0.44 * r + 0.035 * l).min(r * 0.78);
    m.turn(
        HONEY,
        p,
        dir,
        &[
            (-0.42 * w, 0.),
            (-0.42 * w, 0.89 * r),
            (-0.16 * w, 1.06 * r),
            (0.15 * w, 1.06 * r),
            (0.42 * w, 0.84 * r),
            (0.91 * w, neck),
            (l - 1.35 * w, neck),
            (l - 0.56 * w, 0.92 * r),
            (l - 0.23 * w, 1.16 * r),
            (l + 0.18 * w, 1.16 * r),
            (l + 0.29 * w, 1.08 * r),
            (l + 0.29 * w, 0.),
        ],
    );
    m.collar(BLUED, p + dir * (l - 0.58 * w), dir, 1.05 * r, 0.34 * w);
    m.collar(GOLD, p + dir * (l - 0.84 * w), dir, 0.96 * r, 0.12 * w);
    let n = (gap / (radius * 2.)).ceil().clamp(1., 12.) as usize;
    let across = Vec3::from(dir.to_array().map(|d| (1. - d * d).max(0.).sqrt()));
    let step = gap / n as f32;
    for i in 0..n {
        let lo = if i == 0 {
            -0.00042 * w
        } else {
            i as f32 * step
        };
        let hi = if i + 1 == n {
            gap + 0.00029 * w
        } else {
            (i + 1) as f32 * step
        };
        let c = end + (0.5 * (lo + hi)) * dir;
        let pad = if i == 0 || i + 1 == n {
            radius * 2.4
        } else {
            neck * 0.002
        };
        let s = dir.abs() * (hi - lo) + across * pad;
        m.0.boxes.push([c.x, c.y, c.z, s.x, s.y, s.z]);
    }
    m.0
}

fn pin(stock: &Piece, head: Asset, tube: Option<&Piece>) -> Option<Asset> {
    let (a, b, r) = shaft(stock)?;
    // A mass centre is stable under rotation, whereas the midpoint of an
    // axis-aligned box can move from the arch to one of its two tips.
    let mut moment = Vec3::ZERO;
    let mut area = 0.;
    for p in &head.parts {
        for tri in p.indices.as_chunks::<3>().0 {
            let [x, y, z] = tri.map(|i| Vec3::from(p.vertices[i as usize].position) - a);
            let w = (y - x).cross(z - x).length();
            moment += w * (x + y + z);
            area += w;
        }
    }
    if area <= 0. {
        return None;
    }
    let center = a + moment / (3. * area);
    let (base, end) = if center.distance_squared(b) < center.distance_squared(a) {
        (a, b)
    } else {
        (b, a)
    };
    let axis = (end - base).normalize();
    let r = match &stock.form {
        Shape::Tube { radius, tip, .. } if end == b => tip.unwrap_or(*radius),
        Shape::Tube { radius, .. } => *radius,
        _ => r,
    };
    let reach = (0.45 * end.distance(base)).min(12. * r);
    // Rods are open-ended. Only seat on a rim if a single straight rod
    // continues this exact axis and the shoulder can grasp the rim.
    if let Some(p) = tube
        && let Shape::Tube { tip: None, .. } = p.form
        && let Some((c, d, rim)) = shaft(p)
        && rim <= 1.06 * r
        && [c, d]
            .iter()
            .all(|q| (*q - end).cross(axis).length() < 0.01 * rim)
    {
        let gap = (c - end).dot(axis).min((d - end).dot(axis));
        if gap > 0. && gap <= reach {
            return Some(joint(end, axis, gap, r));
        }
    }
    let faces = Facets::new(&head);
    // A head can be canted relative to the grip. Prefer its centre, but
    // require the ray to land on real material, never just its bounds.
    for dir in [(center - end).normalize_or_zero(), axis] {
        if dir.dot(axis) > 0.86
            && let Some((gap, _, _)) = faces.cast(&head, [end, dir], reach, 0., false, |v| v)
            && gap > 0.
        {
            return Some(joint(end, dir, gap, r));
        }
    }
    None
}

fn sections(p: &Piece, parts: &[Piece], mesh: &Asset) -> Vec<Solid> {
    let mut sections: Vec<_> = mesh
        .boxes
        .iter()
        .map(|&[x, y, z, w, h, d]| Solid::new(vec3(x, y, z), vec3(w, h, d)))
        .collect();
    // A single box around a tilted shaft reaches into empty space.
    if let Some((a, b, r)) = shaft(p) {
        let n = (a.distance(b) / r).ceil().min(32.) as usize;
        let step = (b - a) / n as f32;
        let d = step.normalize();
        let width = mesh
            .parts
            .iter()
            .flat_map(|p| &p.vertices)
            .map(|v| {
                let offset = Vec3::from(v.position) - a;
                (offset - d * offset.dot(d)).abs() * 2.
            })
            .fold(Vec3::ZERO, Vec3::max);
        sections = (0..n)
            .map(|i| Solid::new(a + step * (i as f32 + 0.5), step.abs() + width))
            .collect();
    }
    // A single-wall turned socket can be drawn without a cap. An
    // inserted central post still seats on the plane of its open end.
    if let Shape::Turn { profile, .. } = &p.form
        && profile.iter().all(|row| row.0 > 0.)
        && profile.windows(2).all(|w| w[0].1 <= w[1].1)
    {
        let (at, q) = frame(p);
        for &(_, h) in [profile.first().unwrap(), profile.last().unwrap()] {
            sections.push(Solid::new(at * 0.001 + q * Vec3::Y * h, Vec3::ZERO));
        }
    }
    // Rings orbiting a luminous centre describe an effect. Leave the
    // volume through the middle free for the emitter.
    if let Shape::Ring { radius, .. } = p.form
        && parts.iter().any(|other| {
            other.at == p.at
                && matches!(other.form, Shape::Oval { .. })
                && matches!(other.finish, Material::Light | Material::Opal)
        })
    {
        sections.push(Solid::new(Vec3::from(p.at), Vec3::splat(2. * radius)));
    }
    sections
}

// A raised sight or yoke may already be seated by the detailed renderer.
// Match each fitting to a seat on the held assembly, including paired sights.
fn supported(
    parts: &[Piece],
    bounds: &[Vec<Solid>],
    root: usize,
    tolerance: f32,
    detailed: bool,
) -> Vec<usize> {
    let mut held = component(bounds, root, tolerance);
    if detailed && held.len() != parts.len() {
        let seats: Vec<_> = held.iter().filter_map(|&i| seat(&parts[i])).collect();
        if seats.is_empty() {
            return held;
        }
        for (i, p) in parts.iter().enumerate() {
            if held.contains(&i)
                || p.repeat != 1
                || !matches!(p.form, Shape::Box { .. } | Shape::Tube { .. })
            {
                continue;
            }
            let (at, q) = frame(p);
            let mut trim = Form::default();
            if dress(&mut trim, p, at, q, parts, &seats)
                || matches!(p.form, Shape::Tube { .. }) && !trim.0.parts.is_empty()
            {
                held.extend(component(bounds, i, tolerance));
            }
        }
    }
    held
}

pub(crate) fn fit(parts: &[Piece], grip: Vec3, span: f32, detailed: bool) -> Result<Asset> {
    if parts.len() < 2 {
        return Ok(Asset::default());
    }
    let mut bounds = Vec::new();
    let mut meshes = Vec::new();
    for p in parts {
        // Equal finishes are batched, so recover the source index before
        // finding neighbours. No need to expand radial copies into nodes.
        let mesh = Design {
            name: "Support".into(),
            suspended: true,
            keep_origin: true,
            parts: vec![p.clone()],
        }
        .articulated()
        .map_err(anyhow::Error::msg)?;
        bounds.push(sections(p, parts, &mesh));
        meshes.push(mesh);
    }
    let grip = [Solid::new(grip, Vec3::ZERO)];
    let root = (0..parts.len())
        .min_by(|&a, &b| {
            nearest(&bounds[a], &grip)
                .length_squared()
                .total_cmp(&nearest(&bounds[b], &grip).length_squared())
        })
        .unwrap();
    let tolerance = (span * 0.006).min(0.006);
    let held = supported(parts, &bounds, root, tolerance, detailed);
    let free: Vec<_> = (0..parts.len())
        .filter(|i| {
            !held.contains(i)
                && !matches!(
                    parts[*i].finish,
                    Material::Light
                        | Material::Prism
                        | Material::Fibre
                        | Material::Glass
                        | Material::Clear
                        | Material::Opal
                )
        })
        .collect();
    let Some(&first) = free.first() else {
        return Ok(Asset::default());
    };
    let loose = component(&bounds, first, tolerance);
    if free.iter().all(|i| loose.contains(i)) {
        let longest = held
            .iter()
            .chain(&loose)
            .filter_map(|&i| shaft(&parts[i]).map(|(a, b, _)| (i, a.distance(b))))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((i, len)) = longest
            && len > span * 0.28
        {
            let mut target = Asset::default();
            let head = if held.contains(&i) { &loose } else { &held };
            for &j in head {
                target.parts.append(&mut meshes[j].parts);
            }
            let tube = (head.len() == 1).then(|| &parts[head[0]]);
            if let Some(support) = pin(&parts[i], target, tube) {
                return Ok(support);
            }
        }
    }
    let mut nearest_pair = (first, root, Vec3::splat(f32::INFINITY));
    for i in free {
        for &j in &held {
            let d = nearest(&bounds[i], &bounds[j]);
            if d.length_squared() < nearest_pair.2.length_squared() {
                nearest_pair = (i, j, d);
            }
        }
    }
    let (i, j, d) = nearest_pair;
    bail!(
        "Detached handheld parts[{i}] from supported parts[{j}] after flattening. Bounds gap {:.4} m. Shift the loose assembly by local XYZ {:.4?} m or join them with a rod. Pass true as wield's fifth argument only for intentional floating parts.",
        d.length(),
        d.to_array()
    )
}
