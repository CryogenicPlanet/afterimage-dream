use super::settlement::Lot;
use super::*;
use std::f32::consts::TAU;

/// Reuse a handful of irregular whorled meshes. The UVs identify the tips
/// and folds of each branch for the needle cutout in the surface shader.
pub fn pine(variant: u8) -> Asset {
    conifer(variant, false)
}

pub fn far_pine(variant: u8) -> Asset {
    conifer(variant, true)
}

fn conifer(variant: u8, distant: bool) -> Asset {
    let mut part = surface("boughs");
    let rand = |i: u32| noise(variant as u32 * 18671 + i);
    let ray = |a: f32| vec3(a.sin(), 0., a.cos());
    for i in 0..8 {
        let a = ray(i as f32 * TAU / 8.);
        let b = ray((i + 1) as f32 * TAU / 8.);
        let id = part.vertices.len() as u32;
        for (dir, h, r) in [
            (a, 0., 0.091),
            (b, 0., 0.091),
            (a, 0.998, 0.005),
            (b, 0.998, 0.005),
        ] {
            part.vertices.push(Vertex {
                position: (dir * r + Vec3::Y * h).into(),
                normal: dir.into(),
                uv: [-1., 0.],
            });
        }
        part.indices
            .extend_from_slice(&[id, id + 1, id + 2, id + 1, id + 3, id + 2]);
    }
    // Drooping boughs are folded around the rachis. Each side is its own
    // spray with long tips at the base of the crown and short, erect leaders.
    let mut spray = |a: Vec3, b: Vec3, lateral: Vec3, sag: f32| {
        let id = part.vertices.len() as u32;
        let dir = (b - a).with_y(0.).normalize_or_zero();
        if distant {
            // Two folded faces per bough leave gaps between the whorls.
            // The ridge stays exposed while both shoulders trail below it.
            let wing = a.lerp(b, 0.63) - Vec3::Y * (0.013 + 0.096 * lateral.length().sqrt());
            let skew = (b - a) * (0.19 * dir.z);
            let normal = dir + Vec3::Y * 1.98;
            for (p, side, t) in [
                (a, 0., 0.),
                (wing - lateral - skew, -1., 0.63),
                (wing + lateral + skew, 1., 0.63),
                (b, 0., 1.),
            ] {
                part.vertices.push(Vertex {
                    position: p.into(),
                    normal: (normal + lateral.normalize() * side * 0.81)
                        .normalize()
                        .into(),
                    uv: [0.5 + 0.5 * side, t],
                });
            }
            part.indices
                .extend([id, id + 1, id + 3, id, id + 3, id + 2]);
            return;
        }
        for j in 0..=2 {
            let t = 0.5 * j as f32;
            let bend = 4. * t * (1. - t);
            let centre = a.lerp(b, t) + Vec3::Y * sag * bend;
            let width = 0.41 + 0.59 * bend - 0.34 * t;
            for i in -1i32..=1 {
                let k = i as f32;
                let p = centre + lateral * k * width
                    - Vec3::Y * (0.075 * k.abs() * width * lateral.length().sqrt());
                let n = (dir * 0.67 + Vec3::Y * 2.1 + lateral.normalize_or_zero() * k * 0.63)
                    .normalize();
                part.vertices.push(Vertex {
                    position: p.into(),
                    normal: n.into(),
                    uv: [0.5 + 0.5 * k, t],
                });
            }
        }
        for k in [0, 1, 3, 4] {
            let i = id + k;
            part.indices
                .extend_from_slice(&[i, i + 3, i + 1, i + 1, i + 3, i + 4]);
        }
    };
    for j in 0..14 {
        let t = j as f32 / 13.;
        let y = blend(0.213 + 0.057 * rand(123), 0.975, t + 0.27 * t * (1. - t));
        let spread = (1. - y).powf(0.604 + 0.24 * rand(69));
        let count = if distant { 7 - j / 4 } else { 8 - j / 3 };
        for i in 0..count {
            let id = 710 + j * 211 + i * 19;
            let theta = TAU * ((i as f32 + rand(id) * 0.64) / count as f32 + j as f32 * 0.382);
            let h = y + rand(id + 1) * 0.022;
            let start = Vec3::Y * h;
            let dir = ray(theta);
            let side = Vec3::Y.cross(dir);
            let r = spread * (0.77 + 0.43 * rand(id + 2));
            let sag = spread * (0.046 + 0.096 * rand(id + 3)) + 0.034 * spread.sqrt();
            let end = start + dir * r + Vec3::Y * (0.009 - sag);
            if distant {
                spray(start, end, side * (0.714 * r), 0.);
                continue;
            }
            spray(start, end, side * (0.404 * r), 0.014);
            for s in [-1., 1.] {
                let t = 0.31 + 0.12 * rand(id + 4);
                let p = start.lerp(end, t) + Vec3::Y * 0.013;
                let f = (dir + side * (s * 0.913)).normalize();
                let q = p + f * 0.51 * r - Vec3::Y * (0.115 * r);
                spray(p, q, Vec3::Y.cross(f) * r * 0.306, -0.003);
            }
        }
    }
    Asset {
        parts: vec![part],
        ..Default::default()
    }
}

pub(super) fn grove(f: &Field, g: &mut Grid, lots: &[Lot], out: &mut Vec<Instance>) {
    if f.spec.forest <= 0. && f.spec.fields.forest.is_empty() {
        return;
    }
    // A jittered grid controls the worst-case cost. Coherent noise opens
    // glades and bunches the evergreens around the base of the slope.
    for j in 0..74u32 {
        for i in 0..74u32 {
            let k = f.seed.wrapping_add((j * 74 + i) * 31).wrapping_add(55366);
            let r = |o: u32| noise(k.wrapping_add(o));
            let p = vec2(i as f32 - 37. + r(1), j as f32 - 37. + r(2)) * 3.15;
            let d = f.site.distance(p);
            if d < f.spec.clearing.max(1.2) || p.length_squared() > 114. * 114. {
                continue;
            }
            let mass = value(p * 0.066, f.seed ^ 68947);
            let near = 1. - fade(3., 10., d);
            if r(5) >= f.forest(p) * (mass * 1.67 - 0.24 + 0.41 * near) {
                continue;
            }
            let bank = f.bank(p);
            let y = g.sample(p);
            if y < f.sea + 0.23 || (f.town(p) > 0. && bank < 4.16 && bank > 0.) {
                continue;
            }
            // Streets are planted with planes and limes. Firs keep to the slopes.
            let street =
                f.town(p) > 0. && bank.abs() < 15. || lots.iter().any(|l| l.contains(p, 6.));
            let broad = street || r(11) < f.spec.canopy;
            let h = (2.56 + mass * 4.57 + r(6) * 4.72)
                * (1. - 0.39 * near)
                * if broad { 0.79 } else { 1. };
            let width = h * if broad {
                0.29 + 0.18 * r(7)
            } else {
                0.146 + r(7) * 0.126
            };
            if width * 1.31 > d - 0.31 || lots.iter().any(|l| l.contains(p, width * 0.87)) {
                continue;
            }
            let mark = g.mark(out);
            g.light(p, width + 1.44, -1.26);
            let id = (r(8) * 2.999) as u8;
            place(
                out,
                if broad {
                    Piece::Broadleaf(id)
                } else {
                    Piece::Pine(id)
                },
                vec3(p.x, y - 0.13, p.y),
                vec3(width, h, width),
                TAU * r(9),
                f.spec.leaves,
                r(10),
            );
            g.group(mark, f, out, "tree", j * 74 + i + 1, p);
        }
    }
}
