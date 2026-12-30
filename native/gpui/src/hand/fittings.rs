//! Fittings live on the same rigid link as their parent surfaces. All sizing
//! below is in design millimetres, after the grip and muzzle have been fitted.
use super::form::*;
use dream_scenery::{
    Asset,
    design::{Design, Material, Piece, Shape},
};
use glam::{EulerRot, Quat, Vec3, vec3};
use std::f32::consts::TAU;

mod housing;
mod orbit;
pub(crate) mod socket;
#[cfg(test)]
mod tests;
mod turning;

const BLUED: Finish = Finish("steel", 0x2b343c, 0.29, 0.83, 0.035);
const WORN: Finish = Finish("steel", 0x737a79, 0.36, 0.81, 0.043);
const DIAL: Finish = Finish("enamel", 0x173751, 0.21, 0.26, 0.085);
const INK: Finish = Finish("enamel", 0x10151e, 0.48, 0.12, 0.03);
const SILVER: Finish = Finish("steel", 0xa4b6c5, 0.23, 0.87, 0.12);
const HONEY: Finish = Finish("polished brass", 0xc98f52, 0.28, 0.78, 0.1);

fn frame(piece: &Piece) -> (Vec3, Quat) {
    let [x, y, z] = piece.angles.map(f32::to_radians);
    let at = Vec3::from_array(piece.at) + piece.orbit * Vec3::Z;
    (at * 1000., Quat::from_euler(EulerRot::YXZ, y, x, z))
}

// Plain longitudinal bodies supply seats for shorter adjoining parts. Do
// not assume where the origin is, or which end a spindle was drawn from.
#[derive(Clone, Copy)]
struct Seat {
    center: Vec3,
    half: Vec3,
    round: bool,
}

fn seat(piece: &Piece) -> Option<Seat> {
    let (at, q) = frame(piece);
    if piece.repeat != 1
        || !matches!(
            piece.finish,
            Material::Metal | Material::Gold | Material::Brass
        )
    {
        return None;
    }
    let (c, s) = match &piece.form {
        Shape::Box { size, .. } if q.abs_diff_eq(Quat::IDENTITY, 1e-4) => {
            (at, Vec3::from(*size) * 500.)
        }
        Shape::Turn {
            profile,
            flutes: None,
        } if (q * Vec3::Y).z.abs() > 0.9999 => {
            let (r, a, b) = turning::shaft(profile)?;
            (
                at + q * Vec3::Y * ((a + b) * 0.5),
                vec3(r, r, (b - a) * 0.5),
            )
        }
        _ => return None,
    };
    (s.z > 2.4 * s.x.max(s.y)).then_some(Seat {
        center: c,
        half: s,
        round: matches!(piece.form, Shape::Turn { .. }),
    })
}

pub(crate) fn fit(mesh: &mut Asset, pieces: &[Piece], available: &mut usize) {
    // Bound extension per rigid link before the attachment transform. In
    // particular, a scaled-up proposal must never grow an oversized boss.
    let mut low = Vec3::splat(f32::INFINITY);
    let mut high = -low;
    for v in mesh.parts.iter().flat_map(|p| &p.vertices) {
        let p = Vec3::from(v.position);
        low = low.min(p);
        high = high.max(p);
    }
    let mut fitted = Vec::new();
    let mut omitted = Vec::new();
    let mut budget = *available;
    // A seat is useful only on the same rigid link. A wheel turning across
    // an otherwise suitable surface must never pick up a fixed fitting.
    let seats: Vec<_> = pieces.iter().filter_map(seat).collect();
    // Reserve the first choices for small supports and structural parts.
    // A stack of decorative rings should not displace the rear sight.
    let mut work: Vec<_> = pieces
        .iter()
        .enumerate()
        .filter(|(_, p)| p.repeat == 1)
        .collect();
    work.sort_by_key(|(_, piece)| match piece.form {
        Shape::Box { size, .. } if Vec3::from(size).max_element() <= 0.092 => 0,
        Shape::Box { .. } | Shape::Tube { .. } => 1,
        _ if seat(piece).is_some() => 1,
        _ => 2,
    });
    for (index, piece) in work {
        if budget < 100 {
            break;
        }
        let (at, q) = frame(piece);
        let mut m = Form::default();
        let replace = dress(&mut m, piece, at, q, pieces, &seats);
        let count = m.0.triangles();
        if count == 0 || count > budget {
            continue;
        }
        let placed = m.0.parts.iter_mut().flat_map(|p| &mut p.vertices).all(|v| {
            let p = at * 0.001 + q * Vec3::from(v.position);
            let normal = q * Vec3::from(v.normal);
            v.position = p.into();
            v.normal = normal.into();
            p.cmpge(low - 0.008).all() && p.cmple(high + 0.008).all() && normal.is_finite()
        });
        if !placed {
            continue;
        }
        budget -= count;
        if replace {
            omitted.push(index);
        }
        fitted.extend(m.0.parts);
    }
    // Scenery batches equal materials together. Remesh the retained pieces
    // once if a complete replacement fits, preserving the contact boxes.
    if !omitted.is_empty() {
        let retained = Design {
            name: "Support".into(),
            suspended: true,
            keep_origin: true,
            parts: pieces
                .iter()
                .enumerate()
                .filter(|(i, _)| !omitted.contains(i))
                .map(|(_, p)| p.clone())
                .collect(),
        };
        let Ok(base) = retained.articulated() else {
            return;
        };
        mesh.parts = base.parts;
    }
    *available = budget;
    for mut part in fitted {
        if let Some(existing) = mesh.parts.iter_mut().find(|p| {
            p.color == part.color
                && p.material == part.material
                && p.metal == part.metal
                && p.roughness == part.roughness
                && p.emission == part.emission
        }) {
            let base = existing.vertices.len() as u32;
            existing.vertices.append(&mut part.vertices);
            existing
                .indices
                .extend(part.indices.into_iter().map(|i| base + i));
        } else {
            mesh.parts.push(part);
        }
    }
}

// Return true only when this fitting replaces the entire original surface.
fn dress(m: &mut Form, piece: &Piece, at: Vec3, q: Quat, pieces: &[Piece], seats: &[Seat]) -> bool {
    let warm = matches!(piece.finish, Material::Gold | Material::Brass);
    let wood = piece.finish == Material::Wood;
    let metal = warm || piece.finish == Material::Metal;
    let mut replace = false;
    match &piece.form {
        Shape::Box { size, bevel } if metal || wood => {
            let s = Vec3::from(*size) * 500.;
            let straight = q.abs_diff_eq(Quat::IDENTITY, 1e-4);
            if straight
                && metal
                && let Some(floor) = housing::footing(at, s, seats)
            {
                housing::sight(m, s, floor, warm);
                replace = true;
            } else if straight
                && wood
                && let Some(join) = housing::tenon(at, s, seats)
            {
                housing::stock(m, s, join, piece.color.as_deref());
                replace = true;
            } else if s.z >= 45. && s.z >= s.x && s.x >= 12. && s.y >= 8. {
                housing::panel(m, s, bevel * 1000., wood, warm);
            }
        }
        Shape::Turn {
            profile,
            flutes: None,
        } if metal || wood => {
            let Some((r, a, b)) = turning::shaft(profile) else {
                return false;
            };
            let axis = q * Vec3::Y;
            if metal && axis.z.abs() > 0.9999 && b - a > r * 4.8 {
                let rear = 1000.
                    * if axis.z > 0. {
                        profile[5].1
                    } else {
                        profile[0].1
                    };
                let end = at + axis * rear;
                let backed = pieces.iter().any(|p| {
                    let Shape::Box { size, .. } = p.form else {
                        return false;
                    };
                    let (center, orientation) = frame(p);
                    let offset = orientation.inverse() * (end - center);
                    p.repeat == 1
                        && p.finish == Material::Wood
                        && offset.abs().cmple(Vec3::from(size) * 500.).all()
                });
                turning::barrel(m, r, (a, b), rear, axis.z.signum(), warm, backed);
            } else if r >= 11. && b - a >= 22. {
                ferrule(m, r, a, b, warm);
            }
        }
        Shape::Ring { radius, tube }
            if *radius >= 0.064 && *tube > 0.0035 && *tube < radius * 0.21 =>
        {
            let (r, t) = (radius * 1000., tube * 1000.);
            let sleeve = (q * Vec3::Y).z.abs() > 0.9999
                && seats.iter().any(|seat| {
                    let offset = (at - seat.center).abs();
                    let s = seat.half;
                    offset.x < t
                        && offset.y < t
                        && offset.z < s.z
                        && (r - s.x).abs() < 2. * t
                        && seat.round
                });
            if metal && sleeve {
                turning::retainer(m, r, t, warm);
            } else if metal {
                orbit::dial(m, r, t, warm);
            } else if piece.finish == Material::Opal && t <= 14. {
                orbit::clips(m, r, t);
            }
        }
        Shape::Oval { size } if piece.finish == Material::Opal => {
            let d = Vec3::from(*size) * 500.;
            let r = d.min_element();
            let mounted = pieces.iter().any(|p| {
                matches!(p.form, Shape::Ring {radius,..} if radius*1000. > 2.*r)
                    && p.repeat == 1
                    && frame(p).0.distance(at) < r * 0.1
            });
            if (10.0..=47.).contains(&r) && d.max_element() < 1.08 * r && mounted {
                orbit::setting(m, r);
            }
        }
        Shape::Tube {
            path,
            radius,
            tip: None,
        } if metal && q.abs_diff_eq(Quat::IDENTITY, 1e-4) => {
            orbit::yoke(m, path, radius * 1000., at, seats);
        }
        _ => {}
    }
    replace
}

// A chamfered inlay with a flat face. Its open underside is sunk into the
// supporting surface. Even thin graduation marks get a highlight at grazing angles.
fn stamp(m: &mut Form, f: Finish, p: Vec3, x: Vec3, y: Vec3, height: f32) {
    let n = x.cross(y).normalize();
    let bevel = 0.42 * x.length().min(y.length());
    let u = x.normalize() * bevel;
    let v = y.normalize() * bevel;
    let edge = [
        x + y - v,
        x + y - u,
        -x + y + u,
        -x + y - v,
        -x - y + v,
        -x - y + u,
        x - y - u,
        x - y + v,
    ];
    m.rings(f, 8, 3, |i, a| {
        let offset = edge[(a * 8. / TAU).round() as usize];
        let (width, h) = [(1., -0.28), (0.91, 1.), (0.87, 1.)][i];
        p + offset * width + n * height * h
    });
    cap(m, 8, false);
}

// Close the last convex cross section, and optionally the first in
// reverse winding. Interior points of a sunk relief need no back face.
fn cap(m: &mut Form, sides: u32, both: bool) {
    let part = m.0.parts.last_mut().unwrap();
    let last = part.vertices.len() as u32 - sides;
    for i in 1..sides - 1 {
        part.indices.extend([last, last + i, last + i + 1]);
        if both {
            part.indices.extend([0, i + 1, i]);
        }
    }
}

fn screw(m: &mut Form, p: Vec3, axis: Vec3, r: f32, roll: f32, warm: bool) {
    let face = if warm { BRASS } else { WORN };
    m.turn(
        BLUED,
        p,
        axis,
        &[
            (-0.15 * r, r),
            (0.11 * r, r),
            (0.17 * r, r * 0.85),
            (0.18 * r, 0.),
        ],
    );
    m.turn(
        face,
        p,
        axis,
        &[
            (0.15 * r, r * 0.81),
            (0.27 * r, r * 0.76),
            (0.34 * r, r * 0.59),
            (0.35 * r, 0.),
        ],
    );
    let rot = Quat::from_rotation_arc(Vec3::Z, axis) * Quat::from_rotation_z(roll);
    stamp(
        m,
        INK,
        p + axis * r * 0.349,
        rot * Vec3::X * r * 0.61,
        rot * Vec3::Y * r * 0.105,
        0.12,
    );
}

fn ferrule(m: &mut Form, r: f32, a: f32, b: f32, gold: bool) {
    let span = b - a;
    let paint = if gold { GOLD } else { WORN };
    let edge = (r * 0.075).clamp(0.75, 2.3);
    // Shallow interrupted bands and a dark inset. Profiles are annular,
    // never crossing either end of the original turned shaft.
    for (start, sign) in [(a, 1.), (b, -1.)] {
        let c = start + sign * span.min(120.) * 0.088;
        let w = (edge * 1.29).min(span * 0.078);
        m.turn(
            paint,
            Vec3::ZERO,
            Vec3::Y,
            &[
                (c - w, r - 0.35),
                (c - w * 0.5, r + edge),
                (c + w * 0.5, r + edge),
                (c + w, r - 0.35),
            ],
        );
        let k = c + sign * w * 1.75;
        m.turn(
            BLUED,
            Vec3::ZERO,
            Vec3::Y,
            &[
                (k - edge * 0.43, r - 0.2),
                (k - edge * 0.37, r + 0.59),
                (k + edge * 0.37, r + 0.59),
                (k + edge * 0.43, r - 0.2),
            ],
        );
    }
    if r < 17. || span < 0.39 * r {
        return;
    }
    let s = if gold { DIAL } else { BLUED };
    let c = a + span * if gold { 0.5 } else { 0.35 };
    let h = (span * if gold { 0.21 } else { 0.078 }).min(12.);
    m.turn(
        s,
        Vec3::ZERO,
        Vec3::Y,
        &[
            (c - h, r - 0.21),
            (c - h + 0.8, r + 0.78),
            (c + h - 0.8, r + 0.78),
            (c + h, r - 0.21),
        ],
    );
    for i in 0..32 {
        let rot = Quat::from_rotation_y(TAU * i as f32 / 32.);
        let major = i % 4 == 0;
        let len = if major { 1.54 } else { 0.63 };
        let center = rot * vec3(0., c + if major { 0. } else { h * 0.44 }, r + 0.94);
        stamp(
            m,
            paint,
            center,
            rot * Vec3::X * if major { 1.3 } else { 0.69 },
            Vec3::Y * h * len * 0.5,
            0.49,
        );
    }
}
