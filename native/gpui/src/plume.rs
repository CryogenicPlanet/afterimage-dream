//! One detonation, reconstructed from its layer clock for every view.
use crate::{
    geometry::{Batch, Paint, Shape, hash, transform},
    stage::Camera,
};
use glam::{Mat4, Quat, Vec3, vec3};
use std::f32::consts::TAU;

const SLICES: usize = 14;
const GAS: f32 = 185.;
const DUST: f32 = 186.;
const CHIP: f32 = 187.;
const EMBER: f32 = 188.;
const FRONT: f32 = 189.;

/// A negative heat marks the stationary, unwarped part of the fracture.
/// Its material needs the wall tint and the depth of the original facing.
pub(crate) fn masonry(paint: Paint, half: f32) -> Paint {
    // Lacquered partitions carry the marquetry width in the third slot.
    let wood = if paint.1[3] == 34. { paint.1[2] } else { 0. };
    Paint(paint.0, [half, wood, -1., CHIP])
}

fn fade(age: f32, start: f32, end: f32) -> f32 {
    let t = ((age - start) / (end - start)).clamp(0., 1.);
    1. - t * t * (3. - 2. * t)
}

// Keep the trajectory and shutter endpoints in metres. A ribbon viewed
// end-on widens to its cross section in the vertex shader.
fn streak(b: &mut Batch, from: Vec3, to: Vec3, width: f32, paint: Paint) {
    if paint.0[3] < 0.002 {
        return;
    }
    let mut m = Mat4::from_translation((from + to) * 0.5);
    m.x_axis = (to - from).extend(0.);
    m.z_axis.z = width;
    b.put(Shape::Plane, m, paint);
}

/// Gravity, one inelastic rebound and a short skid. The returned clock
/// drives spin, slowing on impact and stopping with the slide.
fn flight(origin: Vec3, v: Vec3, floor: f32, age: f32) -> (Vec3, f32, f32) {
    let speed = (v.y * v.y + 19.62 * (origin.y - floor).max(0.)).sqrt();
    let hit = (v.y + speed) / 9.81;
    if age < hit {
        return (origin + v * age - Vec3::Y * (4.905 * age * age), age, hit);
    }
    let u = age - hit;
    let bounce = speed * 0.23;
    let land = 2. * bounce / 9.81;
    let slide = (u - land).clamp(0., 0.18);
    let spin = hit + 0.43 * (u.min(land) + slide * (1. - slide / 0.36));
    let y = floor + (u * (bounce - 4.905 * u)).max(0.);
    ((origin + v * spin).with_y(y), spin, hit)
}

/// Dragged spark arc with up to two elastic floor rebounds and slight impact
/// deflection so embers shower and skip across the carpet like filmed sparks.
fn spark_pos(
    origin: Vec3,
    v: Vec3,
    floor: f32,
    drag: f32,
    restitution: f32,
    scatter: Vec3,
    age: f32,
) -> Vec3 {
    let y0 = origin.y.max(floor + 0.015);
    let launch = origin.with_y(y0);
    // Estimate first floor hit analytically under gravity with light drag.
    let v_eff_y = v.y * 0.86;
    let disc = (v_eff_y * v_eff_y + 19.62 * (y0 - floor)).max(0.);
    let hit1 = ((v_eff_y + disc.sqrt()) / 9.81).max(0.01);
    let drag_span = |dt: f32, k: f32| (1. - (-k * dt).exp()) / k;

    if age <= hit1 {
        let s = drag_span(age, drag);
        let q = launch + v * s - Vec3::Y * (4.905 * age * age);
        return q.with_y(q.y.max(floor + 0.014));
    }
    let s1 = drag_span(hit1, drag);
    let p1 = (launch + v * s1).with_y(floor + 0.014);
    let v1_horiz = (v * (-drag * hit1).exp()).with_y(0.);
    let impact_vy = (v.y * (-drag * hit1).exp() - 9.81 * hit1).abs();
    let v1 =
        v1_horiz * 0.64 + scatter * (0.45 + 0.25 * impact_vy) + Vec3::Y * (impact_vy * restitution);
    let u1 = age - hit1;
    let hit2 = (2. * v1.y / 9.81).max(0.02);

    if u1 <= hit2 {
        let s = drag_span(u1, drag * 0.78);
        let q = p1 + vec3(v1.x * s, v1.y * u1 - 4.905 * u1 * u1, v1.z * s);
        return q.with_y(q.y.max(floor + 0.014));
    }
    let s2 = drag_span(hit2, drag * 0.78);
    let p2 = (p1 + vec3(v1.x * s2, 0., v1.z * s2)).with_y(floor + 0.014);
    let v2_horiz = v1.with_y(0.) * (-drag * 0.78 * hit2).exp() * 0.62;
    let v2_y = v1.y * restitution * 0.65;
    let u2 = u1 - hit2;
    let s3 = drag_span(u2, drag * 0.65);
    let y = floor + 0.014 + (v2_y * u2 - 4.905 * u2 * u2).max(0.);
    (p2 + vec3(v2_horiz.x * s3, 0., v2_horiz.z * s3)).with_y(y)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw(
    b: &mut Batch,
    camera: Camera,
    center: Vec3,
    normal: Vec3,
    radius: f32,
    age: f32,
    fractured: bool,
    seed: u32,
) {
    if !(0.0..2.25).contains(&age) {
        return;
    }
    let r = radius.clamp(0.3, 8.);
    let n = normal.try_normalize().unwrap_or(Vec3::Y);
    let (a, z) = n.any_orthonormal_pair();
    let h = |i: u32| hash(seed.wrapping_add(i) as usize);
    let tangent = |angle: f32| a * angle.cos() + z * angle.sin();
    let forward = camera.matrix(1, 1).row(3).truncate();
    let start = b.alpha.get(&Shape::Plane).map_or(0, Vec::len);
    let blast = 1. - (-age * 17.).exp();
    let heat = fade(age, 0.032, 0.62);
    let flow = age + 1.15 * (1. - (-3.7 * age).exp());
    let scale = r.sqrt();
    // The room deck is at y=0. Above it a vertical normal also denotes air.
    let airborne = n.y > 0.96 && center.y > 0.12;
    let floor = center.y.min(0.);
    let bias = if airborne { -0.52 } else { 0. };

    // Sample one continuous field on independently depth-tested sections.
    // Reorient the sections in each reflected view, never the noise field.
    let extent = r * (0.41 + 0.92 * blast + 0.22 * age);
    let origin = center
        + n * r * (0.075 + 0.235 * blast + 0.41 * bias)
        + Vec3::Y * scale * age * (0.60 + 0.26 * age)
        + tangent(h(0) * TAU) * (0.13 * age * scale);
    let step = 2. / SLICES as f32;
    let opacity = fade(age, 0.24, 2.25) * if fractured { 0.98 } else { 0.90 };
    let fine = fade(age, 0.40, 0.88);
    for i in 0..SLICES {
        // Hand alternate sections' optical thickness to their neighbours
        // as the fine filaments cool. Keep the sample locations stable.
        let weight = if i % 2 == 0 { fine } else { 2. - fine };
        if weight == 0. {
            continue;
        }
        let layer = 1. - (i as f32 + 0.5) * step;
        b.moving(
            Shape::Plane,
            transform(
                origin + forward * (layer * extent),
                Vec3::splat(extent),
                Quat::IDENTITY,
            ),
            Paint(
                [h(1), heat, flow, opacity],
                [extent, layer, step * weight, GAS],
            ),
            origin.extend(0.).to_array(),
        );
    }

    // A wall fails across the pressure footprint before the hot gas has
    // expanded. Loft the pulverised facing in a shallow volume on both sides.
    // In free air there is no surface normal, so let the cloud expand evenly.
    if fractured && age < 0.24 {
        let aspect = if airborne { 1. } else { 0.22 + 0.18 * blast };
        let offset = 0.075 * r * blast - (r * 0.05).min(0.15);
        let at = center + n * offset + Vec3::Y * age * scale * 0.32;
        let reach = r * (1.39 + 0.20 * blast);
        let density = 0.96 * fade(age, 0.018, 0.24);
        // Match the shader's spacing along the view ray in the unit sphere.
        let ray = (at - vec3(camera.p.x, camera.eye, camera.p.y)).normalize_or(forward);
        let depth = reach / (ray + n * ((aspect.recip() - 1.) * ray.dot(n))).length();
        let layers = 6;
        let step = 2. / layers as f32;
        for i in 0..layers {
            let layer = 1. - (i as f32 + 0.5) * step;
            let mut m = Mat4::from_translation(at + ray * (layer * depth));
            m.x_axis.x = reach;
            m.y_axis = n.extend(0.);
            b.moving(
                Shape::Plane,
                m,
                Paint([h(4), heat, age, density], [reach, layer, step, GAS]),
                at.extend(aspect).to_array(),
            );
        }
    }

    // Dust kicks across the carpet/deck whenever the blast wave sweeps near the floor,
    // whether or not a wall fractured.
    let height = (center.y - floor).max(0.);
    if height < r * 1.25 && age < 1.35 {
        let span = ((r * 1.25).powi(2) - height * height).max(0.25).sqrt();
        let count = if fractured { 24u32 } else { 20u32 };
        let boost = if fractured { 0.88 } else { 0.72 };
        for i in 0u32..count {
            let u = |j: u32| h(310 + 7 * i + j);
            let direction = crate::geometry::radial(i as f32 * 2.39996 + u(0) * 0.42);
            let root = center.with_y(floor + 0.04) + direction * (span * (0.18 + 0.34 * u(1)));
            let travel = span * (0.38 + u(2) * 0.56 + blast * 0.54 + age * 0.28);
            let curl_y = 0.06 + age * (0.28 + 0.52 * u(3));
            let tip = root + direction * travel + Vec3::Y * curl_y;
            let alpha = boost * fade(age, 0.04, 0.55 + 0.78 * u(4));
            streak(
                b,
                root,
                tip,
                span * (0.18 + 0.32 * u(5) + age * 0.36),
                Paint([u(6), 0.38 * heat, 0.58, alpha], [age, 0., 0., DUST]),
            );
        }
    }

    // The pressure wake skims the struck surface, ahead of the gas.
    if age < 0.3 && !airborne {
        let spread = r * (0.25 + 1.89 * (1. - (-age * 11.).exp()));
        b.put(
            Shape::Plane,
            transform(
                center + n * (0.035 + r * 0.028),
                Vec3::splat(2. * spread),
                Quat::from_rotation_arc(Vec3::Y, n),
            ),
            Paint(
                [h(2), heat, 0., 0.72 * fade(age, 0.042, 0.3)],
                [age, 0., 0., FRONT],
            ),
        );
    }

    // A few fast fingers break out of the body. Their trailing dust
    // broadens as drag brings them to rest, then drifts into the updraft.
    for i in 0u32..26 {
        let u = |j: u32| h(i * 11 + 10 + j);
        let ray = tangent(i as f32 * 2.4 + h(3) * TAU + u(0) * 0.56);
        let dir = (ray + n * (u(1).powi(2) + bias) * 1.86).normalize();
        let run = r * (0.09 + (0.92 + 1.06 * u(2)) * (1. - (-age * 9.4).exp()));
        let p = center + n * (0.046 * r) + Vec3::Y * (age * scale * (0.14 + 0.62 * u(3)));
        let wide = r * (0.056 + 0.44 * u(4).powi(2) + age * 0.60);
        let alpha = fade(age, 0.081, 0.52 + 1.12 * u(6)) * if fractured { 0.78 } else { 0.58 };
        streak(
            b,
            p + dir * run * (0.07 + 0.4 * u(7)),
            p + dir * run,
            wide,
            Paint([u(5), heat, u(8), alpha], [age, 0., 0., DUST]),
        );
    }

    // Blazing bouncing sparks outpace the rubble. Only a fractured surface sheds solid chips.
    let total = if fractured { 250u32 } else { 172u32 };
    let spark_limit = if fractured { 170u32 } else { total };
    for i in 0u32..total {
        let u = |j: u32| h(500 + i * 17 + j);
        let stone = i >= spark_limit;
        let spoke = tangent(TAU * u(0));
        // The far facing sheds fragments into the space beyond the wall.
        let far = stone && n.y.abs() < 0.6 && u(15) < 0.39;
        let normal = if far { -n } else { n };
        let dir = (spoke * (0.28 + 0.95 * u(1)) + normal * (0.08 + 1.08 * u(2) + bias)).normalize();
        let spread = if stone { 0.84 } else { 0.36 };
        let lift = if far { 0.32 } else { 0. };
        let p = center + normal * (lift + r * 0.065) + spoke * (r * spread * u(3));
        let mass = u(4).powi(3);
        let speed = if stone {
            1.1 + 4.1 * u(5)
        } else {
            4.8 + 16.5 * u(5)
        };
        let v =
            (dir * speed + Vec3::Y * (0.55 + 1.85 * u(6))) * (scale.min(1.8) * (1. - 0.44 * mass));
        if stone {
            let size = (0.022 + 0.162 * mass) * scale;
            let dims = vec3(1., 0.17 + 0.53 * u(8), 0.31 + 0.66 * u(9)) * size;
            let bottom = floor + 0.5 * dims.y + 0.002;
            let launch = p.with_y(p.y.max(bottom));
            let (pos, spin, hit) = flight(launch, v, bottom, age);
            // Fines bounce up where the heavier fragments first hit the deck.
            let t = age - hit;
            if mass > 0.12 && (0.0..0.87).contains(&t) {
                let at = (launch + v * hit).with_y(floor + 0.025);
                let skid = v.with_y(0.) * (0.11 * (1. - (-5. * t).exp()));
                let lift = Vec3::Y * (0.09 + t * (0.13 + 0.38 * u(14)));
                let opacity = (1. - fade(t, 0., 0.055)) * fade(t, 0.09, 0.87);
                streak(
                    b,
                    at + skid * 0.3,
                    at + skid + lift,
                    (0.09 + t * 0.85) * scale,
                    Paint([u(15), 0., u(16), 0.64 * opacity], [t, 0., 0., DUST]),
                );
            }
            let axis = (spoke + Vec3::Y * u(10)).normalize();
            let rot = Quat::from_axis_angle(axis, u(11) * TAU + spin * (5. + u(12) * 23.))
                * Quat::from_rotation_y(u(8) * TAU);
            let rest = Quat::from_rotation_y(spin * 2. + u(8) * TAU);
            let rot = rest.slerp(rot, fade(age - spin, 0., 0.27));
            let palette = [0x49312a, 0xac8565, 0x85533c, 0xe1bea0, 0x704942, 0x30232a];
            let paint = Paint::new(palette[i as usize % palette.len()], 0.87, 0., heat, CHIP);
            let keep = fade(age, 1.48 + u(7) * 0.51, 2.25);
            let pos = pos - Vec3::Y * (0.5 * dims.y * (1. - keep));
            b.moving(
                Shape::Block,
                transform(pos, dims * keep, rot),
                paint,
                center.extend(u(13)).to_array(),
            );
        } else {
            let life = 0.22 + u(7).powi(2) * if fractured { 1.62 } else { 1.25 };
            if age >= life {
                continue;
            }
            let drag = 1.85 + u(9) * 1.85;
            let restitution = 0.38 + 0.30 * u(11);
            let scatter = tangent(TAU * u(12)) * (0.4 + 0.9 * u(13));
            let at = |t: f32| spark_pos(p, v, floor, drag, restitution, scatter, t);
            let head = at(age);
            // Filmic 1/32..1/50 s shutter blur gives sparks crisp fiery streaks.
            let shutter = (0.017 + u(8) * 0.025) * (1. - 0.32 * (age / life));
            let tail = at((age - shutter).max(0.));
            let width = scale * (0.008 + 0.016 * (0.25 + 0.75 * u(14)));
            let life_frac = (age / life).clamp(0., 1.);
            let alpha = (0.62 + 0.38 * u(10)) * fade(age, life * 0.38, life);
            streak(
                b,
                tail,
                head,
                width,
                Paint([u(9), heat, life_frac, alpha], [age, 0., 0., EMBER]),
            );
            // Secondary splash micro-spark kicking off when a cinder bounces off the floor.
            let y0 = p.y.max(floor + 0.015);
            let v_eff_y = v.y * 0.86;
            let hit1 = ((v_eff_y + (v_eff_y * v_eff_y + 19.62 * (y0 - floor)).max(0.).sqrt())
                / 9.81)
                .max(0.01);
            let splash_t = age - hit1;
            if i % 3 == 0 && (0.002..0.14).contains(&splash_t) {
                let impact = at(hit1).with_y(floor + 0.014);
                let sv = tangent(TAU * u(15)) * (1.8 + 2.6 * u(16)) + Vec3::Y * (1.2 + 1.8 * u(11));
                let s_at = |t: f32| impact + sv * t - Vec3::Y * (4.905 * t * t);
                let s_head = s_at(splash_t);
                let s_tail = s_at((splash_t - 0.018).max(0.));
                let s_alpha = 0.85 * fade(splash_t, 0.03, 0.14);
                streak(
                    b,
                    s_tail,
                    s_head,
                    width * 0.78,
                    Paint(
                        [u(15), heat, splash_t / 0.14, s_alpha],
                        [age, 0., 0., EMBER],
                    ),
                );
            }
        }
    }
    // Preserve the existing foreground's order. Interleave just this event's
    // embers and dust with the absorbing gas, back to front.
    let planes = &mut b.alpha.get_mut(&Shape::Plane).unwrap()[start..];
    let depth = |m: &crate::geometry::Instance| forward.dot(m.transform.w_axis.truncate());
    planes.sort_unstable_by(|a, b| depth(b).total_cmp(&depth(a)));
}

/// The last thread of smoke off a candle that has just gone out.
pub(crate) fn wisp(b: &mut Batch, wick: Vec3, age: f32, seed: usize) {
    if !(0.0..6.).contains(&age) {
        return;
    }
    let salt = hash(seed + 71);
    let wave = vec3(
        (age * 1.9 + salt * 9.).sin(),
        0.,
        (age * 1.3 + salt * 5.).cos(),
    );
    for i in 0..2 {
        let rise = 0.09 + i as f32 * 0.17 + 0.05 * age.min(2.);
        let from = wick + Vec3::Y * (rise - 0.09) + wave * (0.012 * i as f32);
        let to = wick + Vec3::Y * (rise + 0.16) + wave * (0.022 + 0.02 * i as f32);
        let alpha = (0.62 - 0.2 * i as f32) * fade(age, 1.2 + 1.5 * salt, 6.);
        let width = 0.035 + 0.05 * i as f32 + 0.012 * age;
        let paint = Paint([salt + i as f32, 0., 1., alpha], [age, 0., 0., DUST]);
        streak(b, from, to, width, paint);
    }
}

/// Dust hangs where a blast went off long after the smoke has risen.
pub(crate) fn settle(b: &mut Batch, at: Vec3, reach: f32, age: f32) {
    const HANGS: f32 = 22.;
    if !(0.6..HANGS).contains(&age) {
        return;
    }
    for i in 0..9 {
        let u = |j: usize| hash(i * 13 + j + 900);
        let out = crate::geometry::radial(i as f32 * 2.4 + u(0)) * reach * (0.3 + 0.9 * u(1));
        let drift = 1. - (-0.35 * age).exp();
        let height = 0.35 + 1.5 * u(2) * drift - 0.02 * age;
        let from = (at + out * (0.6 + drift)).with_y(at.y.min(0.6) + height.max(0.1));
        let along = crate::geometry::radial(u(3) * TAU + 0.05 * age) * reach * 0.8;
        let alpha = 0.17 * (1. - fade(age, 0.6, 2.)) * fade(age, 5., HANGS);
        let paint = Paint([u(4), 0., 1., alpha], [0.12 * age, 0., 0., DUST]);
        streak(b, from, from + along, reach * (0.7 + 0.5 * u(5)), paint);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spall_front_covers_the_opening_on_the_impact_tick_and_clears() {
        let at = vec3(6.4, 1.2, -7.84);
        for (age, fractured, expected) in [(0., true, true), (0., false, false), (1., true, false)]
        {
            let mut batch = Batch::default();
            draw(
                &mut batch,
                Camera::default(),
                at,
                Vec3::Z,
                3.,
                age,
                fractured,
                23,
            );
            let front: Vec<_> = batch.alpha[&Shape::Plane]
                .iter()
                .filter(|i| i.params[3] == GAS && i.motion[3] > 0.)
                .collect();
            assert_eq!(!front.is_empty(), expected);
            if expected {
                let mut depth = 0.;
                for slice in front {
                    assert!(slice.params[0] > 3.5);
                    depth += slice.params[2] * slice.tint[3];
                    assert!(slice.transform.is_finite());
                }
                assert!(depth > 1.5);
            }
        }
    }
}
