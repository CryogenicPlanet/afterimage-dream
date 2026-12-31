//! Small repeated meshes for a second scale of detail. All are modelled
//! about their actual root; a change in terrain keeps their feet planted.
use super::settlement::Lot;
use super::*;
use std::f32::consts::TAU;

pub(super) fn radial(angle: f32) -> Vec3 {
    vec3(angle.sin(), 0., angle.cos())
}
pub(super) fn vertex(m: &mut Part, p: Vec3, n: Vec3, uv: [f32; 2]) {
    m.vertices.push(Vertex {
        position: p.to_array(),
        normal: n.normalize_or_zero().to_array(),
        uv,
    });
}
fn wood(m: &mut Part, a: Vec3, b: Vec3, r0: f32, r1: f32, steps: u32) {
    let dir = (b - a).normalize();
    let side = dir.any_orthonormal_vector();
    let other = dir.cross(side);
    let start = m.vertices.len() as u32;
    for i in 0..steps {
        let (s, c) = (i as f32 * TAU / steps as f32).sin_cos();
        let n = side * c + other * s;
        vertex(m, a + n * r0, n, [-1., 0.]);
        vertex(m, b + n * r1, n, [-1., 1.]);
        let j = start + 2 * i;
        let k = start + 2 * ((i + 1) % steps);
        m.indices.extend([j, k, j + 1, j + 1, k, k + 1]);
    }
}

/// Raised centres catch light in groups. Keep each spray two-sided, with
/// normals following the crown instead of the flat sides of the polygon.
fn crown(m: &mut Part, center: Vec3, size: Vec3, id: u32, distant: bool, trailing: bool) {
    let r = |i: u32| noise(i.wrapping_mul(713).wrapping_add(id));
    let (count, sides) = if distant { (4, 4) } else { (13, 6) };
    for k in 0..count {
        let i = 11 * k;
        let dir = radial(k as f32 * 2.39996 + r(i));
        let up = 1.56 * r(i + 1) - 0.51;
        let ray = (dir + up * Vec3::Y).normalize();
        let tip = center + size * ray * (0.134 + 0.638 * r(i + 2));
        let u = Vec3::Y.cross(dir);
        let v = u.cross(ray).normalize();
        let n = ray * 0.71 + Vec3::Y * (0.94 + up) + center.with_y(0.) * 0.63;
        let s = if distant {
            0.97 + 0.36 * r(i + 3)
        } else {
            0.55 + r(i + 3) * 0.39
        };
        let start = m.vertices.len() as u32;
        // Turn the leaf chart independently of the underlying branch.
        let turn = Vec2::from_angle(TAU * r(i + 9));
        vertex(m, tip + ray * size * 0.52, n, [0.5, 0.5]);
        for j in 0..sides {
            let (x, y) = (j as f32 * TAU / sides as f32 + r(i + 10)).sin_cos();
            let edge = (u * x + v * y) * size * s * (0.81 + r(i + 4 + j) * 0.35);
            vertex(
                m,
                tip + edge,
                n + u * x * 0.71 + v * y * 1.13,
                (turn.rotate(vec2(x, y)) * 0.5 + 0.5).to_array(),
            );
            m.indices
                .extend([start, start + 1 + j, start + 1 + (j + 1) % sides]);
        }
    }
    if !trailing {
        return;
    }
    // Willow shoots arch beyond the fork before falling free. U in 2..3
    // gives them a lengthwise leaf pattern instead of the round spray.
    let (shoots, steps, width) = if distant {
        (2, 1, 0.205)
    } else {
        (5, 2, 0.148)
    };
    for k in 0..shoots {
        let i = 300 + k * 8;
        let a = k as f32 * 2.39996 + r(i) * 1.6;
        let dir = radial(a);
        let side = Vec3::Y.cross(dir);
        let reach = 0.11 + r(i + 1) * 0.17;
        let fall = 0.217 + r(i + 2) * 0.236;
        let breadth = width * (0.72 + 0.61 * r(i + 4));
        for j in 0..=steps {
            let t = j as f32 / steps as f32;
            let p = center + dir * reach * (0.53 + 1.49 * t - 1.02 * t * t) - Vec3::Y * (fall * t)
                + side * (r(i + 3) - 0.5) * 0.205 * t;
            let start = m.vertices.len() as u32;
            for s in [-1., 1.] {
                vertex(
                    m,
                    p + side * (s * breadth * (0.92 - (0.13 + r(i + 5) * 0.43) * t)),
                    dir + side * s * 0.42 + Vec3::Y * (0.96 - 1.2 * t),
                    [2.5 + 0.5 * s, t],
                );
            }
            if j < steps {
                m.indices
                    .extend([start, start + 2, start + 1, start + 2, start + 3, start + 1]);
            }
        }
    }
}

pub fn broadleaf(variant: u8, distant: bool) -> Asset {
    let mut m = surface("leafage");
    let seed = variant as u32 * 3983 + 2009;
    let r = |i: u32| noise(i.wrapping_mul(433).wrapping_add(seed));
    let elbow = vec3(r(3) * 0.12 - 0.06, 0.278, r(4) * 0.12 - 0.06);
    let fork = elbow + vec3(0.081, 0.176, -0.038);
    wood(
        &mut m,
        -Vec3::Y * 0.025,
        elbow,
        0.055,
        0.036,
        if distant { 4 } else { 10 },
    );
    wood(&mut m, elbow, fork, 0.037, 0.026, 6);
    if !distant {
        for i in 0..4 {
            let root = radial(i as f32 * 1.57 + 0.43 * r(20 + i)) * 0.091 - Vec3::Y * 0.026;
            wood(&mut m, root, elbow * 0.37, 0.029, 0.021, 4);
        }
    }
    // Vary the branch habit as well as the seed. A high spreading crown,
    // a trailing canopy and an upright tree share the same trunk and pivot.
    let (spread, low, high, spray) = match variant {
        0 => (1., 0.487, 0.762, vec3(0.328, 0.095, 0.337)),
        1 => (0.98, 0.53, 0.779, vec3(0.304, 0.128, 0.306)),
        _ => (0.81, 0.368, 0.802, vec3(0.23, 0.144, 0.262)),
    };
    // Apical branches are shorter and steeper. Golden angle separation
    // breaks the symmetry between copies even at the same height.
    let count = if distant { 10 } else { 13 };
    for j in 0..count {
        let t = j as f32 / (count - 1) as f32;
        let i = 40 + j * 19;
        let a = 2.39996 * j as f32 + 0.42 * r(i);
        let dir = radial(a);
        let w = spread * (0.379 + 0.367 * r(i + 1)) * (1. - t.powi(3));
        let start = elbow.lerp(fork, (t * 2.).min(1.));
        let mid = start
            + dir * w * (0.44 + 0.17 * r(i + 6))
            + Vec3::Y * (0.09 + 0.107 * t + r(i + 7) * 0.071)
            + radial(a + 1.54) * (r(i + 8) - 0.5) * 0.15;
        let top = (dir * w).with_y(blend(low, high, t) + 0.088 * r(i + 2));
        let tip = top + radial(a + 1.57) * (0.13 * r(i + 3));
        if !distant {
            wood(&mut m, start, mid, 0.021, 0.011, 5);
            wood(&mut m, mid, tip, 0.011, 0.0035, 4);
            for s in [-1., 1.] {
                let end = mid.lerp(tip, 0.71) + radial(a + s * 1.31) * (0.11 + r(i + 4) * 0.12);
                wood(&mut m, mid, end, 0.007, 0.003, 3);
                for twig in [-1., 1.] {
                    let q = end
                        + radial(a + s * 1.4 + twig * 0.73) * 0.117
                        + Vec3::Y * (0.038 + twig * 0.019);
                    wood(&mut m, end, q, 0.0029, 0.001, 3);
                }
            }
        } else if j < 3 {
            wood(&mut m, start, mid, 0.023, 0.013, 3);
            wood(&mut m, mid, tip, 0.013, 0.004, 3);
        } else if t < 0.65 || j + 1 == count {
            wood(&mut m, start, tip, 0.021, 0.005, 3);
        }
        let size = spray * (0.82 + 0.32 * r(i + 5));
        crown(
            &mut m,
            tip,
            size,
            seed + i * 684,
            distant,
            variant == 1 && t < 0.76,
        );
    }
    Asset {
        parts: vec![m],
        ..Default::default()
    }
}

/// Fractured, offset rings give changing strata and a buried foot. Flat
/// normals preserve the planes of rock, while adjacent facets share edges.
pub fn outcrop(variant: u8) -> Asset {
    let mut m = surface("granite");
    let r = |i: u32| noise(variant as u32 * 12443 + i.wrapping_mul(34651));
    let point = |j: u32, i: u32| {
        let k = i % 9;
        let a = (k as f32 + 0.208 * r(k)) * TAU / 9.;
        let p = radial(a) * (0.83 + 0.34 * r(k + 13));
        let t = j as f32;
        let width = [1., 1.06, 0.91, 0.66, 0.23][j as usize];
        let y = [-0.74, -0.031, 0.41, 0.72, 0.903][j as usize];
        let q = p * width * (0.9 + 0.15 * r(k + 93 + 21 * j));
        vec3(
            q.x + t * (r(55) - 0.5) * 0.134,
            y + 0.153 * r(k + 304 + 14 * j) + 0.115 * q.x - 0.091 * q.z,
            q.z,
        )
    };
    let mut tri = |a: Vec3, b: Vec3, c: Vec3| {
        let id = m.vertices.len() as u32;
        let n = (b - a).cross(c - a).normalize();
        for p in [a, b, c] {
            vertex(&mut m, p, n, [p.x, p.z]);
        }
        m.indices.extend([id, id + 1, id + 2]);
    };
    for i in 0..9 {
        for j in 0..4 {
            let (a, b, c, d) = (
                point(j, i),
                point(j, i + 1),
                point(j + 1, i),
                point(j + 1, i + 1),
            );
            tri(a, b, c);
            tri(b, d, c);
        }
        tri(
            point(4, i),
            point(4, i + 1),
            point(4, 0).lerp(point(4, 4), 0.5).with_y(1.07),
        );
    }
    Asset {
        parts: vec![m],
        ..Default::default()
    }
}

// Each plant is one two-sided mesh and one instance. The integral part
// of U / 2 distinguishes leaf, petal, pollen and seed head in vista.wgsl.
pub(super) fn blade(m: &mut Part, root: Vec3, knee: Vec3, tip: Vec3, width: Vec3) {
    let j = m.vertices.len() as u32;
    let side = width.normalize();
    let face = Vec3::Y.cross(side);
    for s in [-1., 1.] {
        let u = 0.5 + s * 0.5;
        vertex(m, root + width * (0.43 * s), face + Vec3::Y * 0.21, [u, 0.]);
        vertex(
            m,
            knee + width * s,
            face + Vec3::Y * 0.86 + side * s * 0.51,
            [u, 0.57],
        );
    }
    vertex(m, tip, face * 0.35 + Vec3::Y, [0.5, 1.]);
    m.indices
        .extend([j, j + 2, j + 1, j + 2, j + 3, j + 1, j + 1, j + 3, j + 4]);
}

pub(super) fn stem(m: &mut Part, start: Vec3, end: Vec3, width: Vec3) {
    let j = m.vertices.len() as u32;
    let normal = Vec3::Y.cross(width.normalize()) + Vec3::Y * 0.49;
    for (p, t) in [(start, 0.), (end, 1.)] {
        vertex(m, p - width, normal, [0., t]);
        vertex(m, p + width, normal, [1., t]);
    }
    m.indices.extend([j, j + 1, j + 2, j + 1, j + 3, j + 2]);
}

// Five cupped petals share a slanted flower head. The ochre disk overlaps
// their bases, including when seen from below or from the side.
fn bloom(m: &mut Part, head: Vec3, dir: Vec3, radius: f32) {
    let face = (Vec3::Y + dir * 0.73).normalize();
    let u = dir.cross(Vec3::Y);
    let v = face.cross(u);
    let spoke = |i: u32| {
        let (s, c) = (TAU * i as f32 / 5.).sin_cos();
        (u * s + v * c) * radius
    };
    for i in 0..5 {
        let d = spoke(i);
        let w = face.cross(d);
        let j = m.vertices.len() as u32;
        vertex(m, head, face, [2.5, 0.]);
        for s in [-1., 1.] {
            let side = w * s;
            let normal = face + (side * 0.44 - d * 0.23) / radius;
            let uv = 2.5 + s * 0.5;
            vertex(
                m,
                head + d * 0.54 + side * 0.44 + face * radius * 0.09,
                normal,
                [uv, 0.5],
            );
            vertex(
                m,
                head + d * 0.93 + side * 0.24 + face * radius * 0.35,
                normal,
                [uv, 1.],
            );
        }
        m.indices
            .extend([j, j + 1, j + 3, j + 1, j + 2, j + 3, j + 2, j + 4, j + 3]);
        vertex(m, head + face * radius * 0.27, face, [4.5, 1.]);
        for k in [i, i + 1] {
            vertex(
                m,
                head + spoke(k) * 0.33 + face * radius * 0.02,
                face,
                [4.5, 0.],
            );
        }
        m.indices.extend([j + 5, j + 6, j + 7]);
    }
}

fn curve(p: [Vec3; 3], t: f32) -> Vec3 {
    p[0].lerp(p[1], t).lerp(p[1].lerp(p[2], t), t)
}

// A tapered ribbon follows the whole arch. U spans the blade and V its
// length, so the shader's midrib and growth stay continuous over each bend.
fn ribbon(m: &mut Part, path: [Vec3; 3], width: Vec3, base: f32, steps: u32) {
    let start = m.vertices.len() as u32;
    let side = width.normalize();
    for j in 0..steps {
        let t = j as f32 / steps as f32;
        let p = curve(path, t);
        let n = side.cross(curve(path, t + 0.1) - p).normalize();
        let w = blend(base, 1., (t * 2.6).min(1.)) * (1. - t * t * 0.42);
        for s in [-1., 1.] {
            vertex(
                m,
                p + width * (s * w),
                n + Vec3::Y * 0.3 + side * s * 0.46,
                [0.5 + 0.5 * s, t],
            );
        }
        let k = start + 2 * j;
        if j + 1 < steps {
            m.indices.extend([k, k + 2, k + 1, k + 2, k + 3, k + 1]);
        } else {
            m.indices.extend([k, k + 2, k + 1]);
        }
    }
    let n = side.cross(path[2] - path[1]).normalize();
    vertex(m, path[2], n + Vec3::Y * 0.5, [0.5, 1.]);
}

// Leaf litter and old bases close the gap between a crown and the soil.
// The rim ends below the root, so a sloping bank still covers its edge.
fn mat(m: &mut Part, radius: f32, seed: u32) {
    let start = m.vertices.len() as u32;
    vertex(m, Vec3::Y * 0.055, Vec3::Y, [-1., 0.3]);
    for i in 0..7 {
        let d = radial(i as f32 * TAU / 7. + 0.5 * noise(seed + i));
        let reach = radius * (0.62 + 0.38 * noise(seed + 31 + i));
        vertex(m, d * reach - Vec3::Y * 0.107, d + Vec3::Y * 0.8, [-1., 0.]);
        m.indices
            .extend([start, start + 1 + i, start + 1 + (i + 1) % 7]);
    }
}

// Paired leaflets shorten towards both ends of the rib. Broad lower pairs
// keep their shoulders; the closing tip needs only one face per leaflet.
fn fern(m: &mut Part, path: [Vec3; 3], breadth: f32, pairs: u32, full: u32) {
    let side = (path[2] - path[0]).with_y(0.).normalize().cross(Vec3::Y);
    ribbon(m, path, side * (0.004 + breadth * 0.016), 1., 3);
    for k in 0..pairs {
        for s in [-1., 1.] {
            let t = 0.17 + 0.79 * (k as f32 + 0.22 * s + 0.22) / pairs as f32;
            let start = curve(path, t);
            let along = (curve(path, t + 0.04) - start).normalize();
            let up = side.cross(along);
            let size = breadth * (0.34 + 2.1 * t).min(1.) * (1.16 - t).min(0.72) * 1.39;
            let out = (side * s + along * (0.26 + 0.62 * t)).normalize();
            let end = start + (out - up * 0.19) * size;
            let half = along * (size * 0.115 + 0.009);
            let normal = up + side * (s * 0.37) + Vec3::Y * 0.24;
            let j = m.vertices.len() as u32;
            if k < full {
                let mid = start.lerp(end, 0.43) + up * (size * 0.055);
                for (p, uv) in [
                    (start, [0.5, 0.1]),
                    (mid - half, [0., 0.5]),
                    (mid + half, [1., 0.5]),
                    (end, [0.5, 1.]),
                ] {
                    vertex(m, p, normal, uv);
                }
                m.indices.extend([j, j + 1, j + 2, j + 2, j + 1, j + 3]);
            } else {
                for (p, uv) in [
                    (start - half, [0., 0.3]),
                    (start + half, [1., 0.3]),
                    (end, [0.5, 1.]),
                ] {
                    vertex(m, p, normal, uv);
                }
                m.indices.extend([j, j + 1, j + 2]);
            }
        }
    }
}

// Old fronds lie over the litter, mature ones arch outside a tight crown
// of younger growth. Every tier has its own height, breadth and light.
fn fern_crown(m: &mut Part, r: impl Fn(u32) -> f32, far: bool) {
    let root = Vec3::Y * -0.083;
    mat(m, 0.34, 517);
    for k in 0..9 {
        let i = 10 * k;
        let dir = radial(k as f32 * 2.39996 + r(i) * 0.5);
        let bow = dir.cross(Vec3::Y) * (r(i + 3) - 0.5);
        let start = root + dir * 0.035;
        let (reach, rise, breadth, pairs, full) = match k {
            0..5 => (0.79 + 0.22 * r(i + 1), 0.61 + 0.26 * r(i + 2), 0.225, 10, 3),
            5..7 => (0.45 + 0.21 * r(i + 1), 0.83 + 0.21 * r(i + 2), 0.15, 7, 0),
            _ => (0.61 + 0.19 * r(i + 1), 0.19 + 0.1 * r(i + 2), 0.16, 5, 0),
        };
        let elbow = dir * (reach * 0.31) + Vec3::Y * (rise * 1.21) + bow * 0.12;
        let tip = dir * reach + Vec3::Y * (rise * (0.92 - 0.55 * reach)) + bow * 0.31;
        let width = breadth * (0.84 + 0.3 * r(i + 4));
        let path = [start, elbow, tip];
        if far {
            // Resolve each frond as a single arch once its leaflets are subpixel.
            let side = dir.cross(Vec3::Y);
            ribbon(m, path, side * width * 0.49, 0.3, 2);
        } else {
            fern(m, path, width, pairs, full);
        }
    }
}

// Three offset tillers make an uneven tuft. Outer leaves fold over under
// their own weight, while fine shoots and seed heads stand in the middle.
fn tussock(m: &mut Part, r: impl Fn(u32) -> f32, far: bool) {
    mat(m, 0.27, 733);
    for k in 0..25 {
        if far && k % 2 == 1 {
            continue;
        }
        let i = k * 10;
        let foot = radial(k as f32 * TAU / 3. + 0.6) * (0.045 + 0.05 * r(i + 5));
        let dir = radial(k as f32 * 2.39996 + r(i) * 0.7);
        let side = dir.cross(Vec3::Y);
        let outer = k < 11;
        let reach = if outer {
            0.52 + 0.46 * r(i + 1)
        } else {
            0.12 + 0.36 * r(i + 1)
        };
        let height = if outer {
            0.31 + 0.4 * r(i + 2)
        } else {
            0.55 + 0.43 * r(i + 2)
        };
        let start = foot - Vec3::Y * 0.109;
        let sway = side * (r(i + 4) - 0.5) * 0.24;
        let (elbow, drop) = if outer {
            (dir * (reach * 0.4) + Vec3::Y * (height * 1.24), 0.67)
        } else {
            (dir * (reach * 0.2) + Vec3::Y * (height * 0.62), 1.)
        };
        let tip = dir * reach + Vec3::Y * (height * drop) + sway;
        let width = 0.015 + 0.017 * r(i + 3);
        ribbon(
            m,
            [start, foot + elbow, tip],
            side * width * if far { 1.8 } else { 1. },
            0.7,
            if far {
                1 + u32::from(outer)
            } else if outer {
                3
            } else {
                2
            },
        );
    }
    for k in 0..4 {
        let i = 321 + k * 13;
        let dir = radial(k as f32 * 2.4 + 0.52 * r(i));
        let side = dir.cross(Vec3::Y);
        let head = dir * (0.12 + r(i + 1) * 0.3) + Vec3::Y * (0.6 + r(i + 2) * 0.2);
        let tip = head + dir * (0.03 + 0.07 * r(i + 3)) + Vec3::Y * 0.17;
        let waist = head.lerp(tip, 0.41);
        for axis in [side, dir] {
            if far {
                // Keep the straw heads at both distances. A tapered stem
                // and a single facing plume cost only three triangles.
                let j = m.vertices.len() as u32;
                for sign in [-1., 1.] {
                    vertex(
                        m,
                        -Vec3::Y * 0.109 + axis * (0.016 * sign),
                        dir + Vec3::Y,
                        [0.5, 0.],
                    );
                }
                vertex(m, head, dir + Vec3::Y, [0.5, 1.]);
                m.indices.extend([j, j + 1, j + 2]);
            } else {
                stem(m, -Vec3::Y * 0.109, head, axis * 0.007);
            }
            let j = m.vertices.len() as u32;
            for (p, t) in [
                (head, 0.),
                (waist - axis * 0.02, 0.39),
                (waist + axis * 0.02, 0.39),
                (tip, 1.),
            ] {
                vertex(m, p, dir + Vec3::Y, [6.5, t]);
            }
            m.indices.extend([j, j + 1, j + 2, j + 2, j + 1, j + 3]);
            if far {
                break;
            }
        }
    }
}

// A low rosette carries leafy stalks. The open flowers differ in size and
// height, with one closed bud still below them.
fn wildflower(m: &mut Part, r: impl Fn(u32) -> f32, far: bool) {
    mat(m, 0.3, 947);
    for k in 0..12 {
        let i = k * 10;
        let dir = radial(k as f32 * 2.39996 + r(i) * 0.45);
        let side = dir.cross(Vec3::Y);
        let young = k >= 8;
        let reach = if young { 0.27 } else { 0.47 } + 0.27 * r(i + 1);
        let height = if young { 0.4 } else { 0.15 } + 0.2 * r(i + 2);
        ribbon(
            m,
            [
                dir * 0.05 - Vec3::Y * 0.109,
                dir * (reach * 0.45) + Vec3::Y * (height * 1.45),
                dir * reach + Vec3::Y * (height * 0.72) + side * (r(i + 4) - 0.5) * 0.2,
            ],
            side * (0.036 + 0.027 * r(i + 3)),
            0.3,
            if far { 1 } else { 3 },
        );
    }
    for k in 0..4 {
        let i = 321 + k * 13;
        let dir = radial(k as f32 * 2.4 + 0.52 * r(i));
        let side = dir.cross(Vec3::Y);
        let bud = k == 3;
        let height = if bud { 0.47 } else { 0.57 } + r(i + 2) * 0.23;
        let head = dir * (0.17 + r(i + 1) * 0.36) + Vec3::Y * height;
        if far {
            stem(m, -Vec3::Y * 0.109, head, side * 0.012);
            let size = if bud { 0.035 } else { 0.1 + 0.055 * r(i + 3) };
            let up = (Vec3::Y + dir * 0.73).normalize();
            let x = side * size;
            let z = up.cross(x);
            let j = m.vertices.len() as u32;
            for d in [-x, -z, x, z] {
                vertex(m, head + d, up, [2.5, 0.62]);
            }
            m.indices.extend([j, j + 1, j + 2, j, j + 2, j + 3]);
            continue;
        }
        for axis in [dir, side] {
            stem(m, -Vec3::Y * 0.109, head, axis * 0.0085);
        }
        let node = head * 0.52;
        for s in [-1., 1.] {
            let leaf = (dir * 0.5 + side * s).normalize();
            ribbon(
                m,
                [
                    node,
                    node + leaf * 0.07 + Vec3::Y * 0.09,
                    node + leaf * 0.17 + Vec3::Y * 0.07,
                ],
                leaf.cross(Vec3::Y) * 0.023,
                0.3,
                2,
            );
        }
        if bud {
            let tip = head + Vec3::Y * 0.1 + dir * 0.03;
            for axis in [dir, side] {
                let j = m.vertices.len() as u32;
                let mid = head.lerp(tip, 0.45);
                for (p, uv) in [
                    (head, [2.5, 0.]),
                    (mid - axis * 0.03, [2., 0.45]),
                    (mid + axis * 0.03, [3., 0.45]),
                    (tip, [2.5, 1.]),
                ] {
                    vertex(m, p, dir + Vec3::Y, uv);
                }
                m.indices.extend([j, j + 1, j + 2, j + 2, j + 1, j + 3]);
            }
        } else {
            bloom(m, head, dir, 0.1 + 0.055 * r(i + 3));
        }
    }
}

pub fn sedge(variant: u8) -> Asset {
    bank_plant(variant, false)
}

/// A smaller mesh with the same roots, leaf tips, bloom centres and pigment IDs.
pub fn far_sedge(variant: u8) -> Asset {
    bank_plant(variant, true)
}

fn bank_plant(variant: u8, far: bool) -> Asset {
    if (3..=5).contains(&variant) {
        return super::settlement::primrose::clump(variant);
    }
    let mut m = surface("sedge");
    let r = |i: u32| noise(variant as u32 * 81937 + i * 31913);
    match variant {
        1 => fern_crown(&mut m, r, far),
        2 => wildflower(&mut m, r, far),
        _ => tussock(&mut m, r, far),
    }
    Asset {
        parts: vec![m],
        ..Default::default()
    }
}

/// Keep the bed and plants inside the same tree parcel as the square curb.
/// A single edit then carries their materials, movement and selection.
pub(super) fn planter(out: &mut Vec<Instance>, base: Vec3, key: u32, color: u32) {
    let soil = base + Vec3::Y * 0.474;
    place(
        out,
        Piece::Stone,
        soil,
        vec3(1.31, 0.024, 1.31),
        0.,
        0x47352e,
        0.,
    );
    for k in 0..8u32 {
        let r = |j: u32| noise(key.wrapping_add(919 + 19 * k + j));
        let dir = radial(k as f32 * TAU / 8.);
        let center = soil + dir / dir.abs().max_element() * (0.385 + 0.045 * r(0));
        let species = if k % 2 == 0 || r(1) < 0.34 { 2 } else { 1 };
        let radius = 0.225 + r(2) * 0.066;
        let h = if species == 2 {
            0.27 + r(3) * 0.19
        } else {
            0.19 + r(3) * 0.12
        };
        place(
            out,
            Piece::Reed(species),
            center,
            vec3(radius, h, radius),
            TAU * r(4),
            color,
            r(5),
        );
    }
}

pub(super) fn scatter(f: &Field, g: &mut Grid, lots: &[Lot], out: &mut Vec<Instance>) {
    if f.spec.rocks == 0. && f.spec.forest == 0. && f.spec.fields.forest.is_empty() {
        return;
    }
    // Lots reserve authored and undeveloped footprints. Also protect the
    // actual steps, furniture and swept bounds of relocated buildings.
    let built: Vec<_> = g
        .parcels
        .iter()
        .map(|group| {
            let center = vec2(group.center.x, group.center.z);
            let half = vec2(group.half.x, group.half.z);
            if let Some(first) = out[group.range.clone()].first()
                && first.motion[2] != 0.
            {
                let pivot = vec2(first.motion[0], first.motion[1]);
                return Lot {
                    center: pivot,
                    half: Vec2::splat(((center - pivot).abs() + half).length()),
                };
            }
            Lot { center, half }
        })
        .collect();
    for j in 0..91u32 {
        for i in 0..91u32 {
            let cell = j * 91 + i;
            let k = f.seed.wrapping_add(cell * 91) ^ 5348613;
            let r = |id: u32| noise(k.wrapping_add(id));
            let p = vec2(i as f32 - 45.5 + r(0), j as f32 - 45.5 + r(1)) * 2.29;
            let d = f.site.distance(p);
            if d < 1.14 || d > 71. || p.length_squared() > 108. * 108. {
                continue;
            }
            let bank = f.bank(p);
            if (bank < 7.6 || g.paved(p)) && f.town(p) > 0.12 {
                continue;
            }
            let y = g.sample(p);
            if y < f.sea - 0.31 {
                continue;
            }
            let delta = vec2(
                g.sample(p + Vec2::X * 0.74) - g.sample(p - Vec2::X * 0.74),
                g.sample(p + Vec2::Y * 0.74) - g.sample(p - Vec2::Y * 0.74),
            );
            let steep = fade(0.35, 1.75, delta.length());
            let wet = 1. - fade(0.02, 0.89, (y - f.sea).abs());
            let patches = value(p * 0.129, f.seed ^ 193);
            let fracture = fade(0.36, 0.66, patches);
            let rocks = f.spec.rocks
                * (fracture * (0.33 * steep + 0.84 * wet) + 0.037 * fade(0.57, 0.77, patches));
            if rocks > r(2) && (f.spec.relief > 0. || steep > 0. || wet > 0.) {
                let radius = 0.26 + (0.43 + 1.16 * steep + 0.47 * wet) * r(5);
                if d < radius * 1.54 || lots.iter().any(|l| l.contains(p, radius * 1.26)) {
                    continue;
                }
                let mark = g.mark(out);
                place(
                    out,
                    Piece::Rock((r(4) * 2.999) as u8),
                    vec3(p.x, y - radius * 0.21, p.y),
                    vec3(
                        radius,
                        radius * (0.44 + 0.28 * r(7) - 0.02 * steep),
                        radius * (0.43 + r(8) * 0.52),
                    ),
                    delta.x.atan2(delta.y) + r(9) * 0.42 - 0.21,
                    0x827e71,
                    r(10),
                );
                g.light(p, radius + 0.42, -0.88);
                g.group(mark, f, out, "rock", cell + 1, p);
                continue;
            }
            // Concentrate detail near the site, with intermittent patches
            // along rural shores and a sparse falloff across the walkable area.
            let near = (1. - fade(17., 44., d)) * (1. - fade(31., 61., p.length()));
            let verge = 1. - fade(2., 7., d.min(bank - 6.7));
            // A near-level flood can wet the entire grid. Give the full
            // reed bonus to banks and nearby plants.
            let shore = wet * near.max(fade(0.04, 0.41, delta.length()));
            let growth =
                (0.19 + patches * 1.26 + verge * 0.31) * (0.14 + 0.86 * near) + shore * 0.71;
            // Preserve the original grass keys in the first 32 metres
            // around the deck and tracks wherever their footprint still fits.
            let original = if d <= 32. { (0.93 + wet) * patches } else { 0. };
            if y < f.sea - 0.03 || r(3) >= f.forest(p) * growth.max(original) * (1. - steep) {
                continue;
            }
            let count = 1 + (near * (1.32 + 1.5 * patches) + r(11)) as u32;
            let bloom = fade(0.37, 0.79, value(p * 0.203, f.seed ^ 7611));
            let mark = g.mark(out);
            for a in 0..count {
                // Satellites share the patch's edit key but use their own
                // triangle contact and clearance, even beside a brush cut.
                let o = 15 * a;
                let angle = 2.4 * a as f32 + TAU * r(12) + 0.54 * r(o + 13);
                let spread = if a == 0 { 0. } else { 0.41 + r(o + 14) * 0.67 };
                let q = p + vec2(angle.cos(), angle.sin()) * spread;
                let h = g.sample(q);
                let size = if a == 0 { 1. } else { 0.61 + 0.32 * r(o + 1) };
                let radius = (0.29 + 0.36 * r(o + 6)) * size;
                let clear = 1.25 * radius + 0.08;
                if h < f.sea - 0.03
                    || (y - h).abs() > 0.47
                    || f.site.distance(q) < clear + 0.23
                    || f.forest(q) <= 0.
                    || (f.bank(q) < 6.85 + clear * 1.16 && f.town(q) > 0.025)
                    || lots.iter().chain(&built).any(|l| l.contains(q, clear))
                {
                    if a == 0 {
                        break;
                    }
                    continue;
                }
                let flower = (0.04 + bloom * (0.4 + 0.23 * verge)) * (1. - 0.86 * wet);
                let species = if r(o + 4) < flower {
                    2
                } else if r(o + 5) < 0.44 * (1. - wet) {
                    1
                } else {
                    0
                };
                let height = ((0.22 + r(o + 7) * 0.37 + wet * 0.29) * size).max(0.67 * radius);
                let hue = 0.19 + 0.55 * r(o + 2);
                let channel = |shift: u32| {
                    let at = |c: u32| ((c >> shift) & 255) as f32;
                    (blend(at(f.spec.ground), at(f.spec.leaves), hue) as u32) << shift
                };
                place(
                    out,
                    Piece::Reed(species),
                    vec3(q.x, h - 0.011, q.y),
                    vec3(radius, height, radius * (0.73 + r(o + 8) * 0.27)),
                    TAU * r(o + 9),
                    channel(16) | channel(8) | channel(0),
                    r(o + 10),
                );
                g.light(q, radius + 0.49, -0.29);
            }
            g.group(mark, f, out, "grass", cell + 1, p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn herbs_are_repeatable_rooted_and_inside_their_parcel_bounds() {
        for (variant, far, budget) in [
            (0, false, 150),
            (1, false, 250),
            (2, false, 180),
            (0, true, 45),
            (1, true, 36),
            (2, true, 38),
        ] {
            let make = if far { far_sedge } else { sedge };
            let (a, b) = (make(variant), make(variant));
            let m = &a.parts[0];
            assert!((if far { 20 } else { 90 }..=budget).contains(&a.triangles()));
            assert_eq!(m.indices, b.parts[0].indices);
            assert!(m.indices.iter().all(|&i| (i as usize) < m.vertices.len()));
            let (center, half) = Piece::Reed(variant).size();
            let mut low = f32::MAX;
            for (v, w) in m.vertices.iter().zip(&b.parts[0].vertices) {
                assert_eq!((v.position, v.normal, v.uv), (w.position, w.normal, w.uv));
                let p = Vec3::from(v.position);
                assert!((p - center).abs().cmple(half).all(), "{variant} {p}");
                assert!((Vec3::from(v.normal).length() - 1.).abs() < 1e-4);
                assert!(v.uv[0].is_finite() && (0. ..=1.).contains(&v.uv[1]));
                // Everything below the soil belongs to the narrow crown.
                if p.y < -0.05 {
                    assert!(p.with_y(0.).length() < 0.36);
                }
                low = low.min(p.y);
            }
            assert!(low < -0.08, "{variant} floats at {low}");
            for t in m.indices.chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(m.vertices[t[i] as usize].position));
                assert!((b - a).cross(c - a).length() > 1e-7, "{variant} empty face");
            }
        }
    }

    #[test]
    fn seed_heads_retain_their_tips_and_pigment_at_distance() {
        let tips = |asset: Asset| {
            asset.parts[0]
                .vertices
                .iter()
                .filter(|v| v.uv == [6.5, 1.])
                .map(|v| v.position)
                .collect::<Vec<_>>()
        };
        let mut near = tips(sedge(0));
        near.dedup();
        assert_eq!(near.len(), 4);
        assert_eq!(tips(far_sedge(0)), near);
    }

    #[test]
    fn fern_leaflets_stay_small_beside_the_whole_plant() {
        let asset = sedge(1);
        let m = &asset.parts[0];
        // Ignore the litter below the crown, tagged by a negative U.
        let widest = m
            .indices
            .chunks_exact(3)
            .map(|t| [0, 1, 2].map(|i| m.vertices[t[i] as usize]))
            .filter(|t| t[0].uv[0] >= 0.)
            .map(|t| t.map(|v| Vec3::from(v.position)))
            .map(|[a, b, c]| 0.5 * (b - a).cross(c - a).length())
            .fold(0., f32::max);
        assert!(widest < 0.0125, "{widest}");
    }
}
