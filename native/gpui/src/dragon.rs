//! An obsidian wyvern. The shoulder, ribs and tattered skin follow one wing.
//! Wing-edge radiance is sampled from the same patch as the membrane.
use crate::navigation::Solid;
use crate::{
    data::{bearing, xz},
    geometry::{Batch, Mesh, Paint, Shape, WHITE},
    stage::LightPoint,
};
use glam::{Mat4, Vec2, Vec3, Vec4, vec3};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Section {
    Body,
    Head,
    Jaw,
    Wing,
    Tail,
}
type Knot = (Vec3, f32);

fn surface(m: &mut Mesh, paint: Paint, n: u32, steps: u32, p: impl Fn(f32, f32) -> Vec3) {
    let start = m.vertices.len();
    m.patch(n, steps, |u, v| {
        let x = p(u + 0.0005, v) - p(u - 0.0005, v);
        let y = p(u, v + 0.0005) - p(u, v - 0.0005);
        (p(u, v), x.cross(y).normalize_or(Vec3::Y))
    });
    for pt in &mut m.vertices[start..] {
        pt.tint = paint.0;
        pt.params = paint.1;
    }
}

// Parallel-transport the local axes along a Catmull-Rom centreline. Fixed
// world-up frames would flip when a horn, leg or barb turns vertical.
fn sweep(m: &mut Mesh, paint: Paint, knots: &[Knot], height: f32, n: u32) {
    let k = knots.len() - 1;
    let steps = if k == 1 {
        1
    } else {
        k * if n < 11 { 3 } else { 6 }
    };
    let knot = |i: usize| {
        let (p, r) = knots[i.min(k)];
        p.extend(r)
    };
    let curve = |t: f32| -> Vec4 {
        let f = t.clamp(0., 1.) * k as f32;
        let j = (f as usize).min(k - 1);
        let u = f - j as f32;
        let (a, b, c, d) = (knot(j.saturating_sub(1)), knot(j), knot(j + 1), knot(j + 2));
        b + 0.5 * u * ((c - a) + u * ((2. * a - 5. * b + 4. * c - d) + u * (3. * (b - c) + d - a)))
    };
    let mut axis = Vec3::X;
    let frames = (0..=steps)
        .map(|j| {
            let t = j as f32 / steps as f32;
            let tangent = (curve(t + 0.001) - curve(t - 0.001))
                .truncate()
                .normalize_or(Vec3::Z);
            let up = tangent
                .cross(axis)
                .normalize_or(tangent.any_orthonormal_vector());
            axis = up.cross(tangent);
            let v = curve(t);
            let r = v.w.max(0.0005);
            (v.truncate(), axis * r, up * (height * r))
        })
        .collect::<Vec<_>>();
    surface(m, paint, n, steps as u32, |u, v| {
        let t = v.clamp(0., 1.) * steps as f32;
        let i = (t as usize).min(steps - 1);
        let point = |(p, x, y): (Vec3, Vec3, Vec3)| p + x * (u * TAU).cos() + y * (u * TAU).sin();
        point(frames[i]).lerp(point(frames[i + 1]), t - i as f32)
    });
}
fn horn(m: &mut Mesh, c: Paint, a: Vec3, b: Vec3, r: f32, end: f32) {
    sweep(m, c, &[(a, r), (b, end)], 1., 8);
}

// The grey-blue undercoat is visible only between the black keratin scutes.
// The membrane has a separate, grazing-angle response in light.wgsl.
const HIDE: Paint = Paint::new(0x231c29, 0.53, 0.21, 0., 11.);
const PLATE: Paint = Paint::new(0x211f29, 0.32, 0.48, 0., 11.);
const HORN: Paint = Paint::new(0x392d32, 0.29, 0.43, 0., 11.);
const TOOTH: Paint = Paint::new(0xc4a289, 0.4, 0.16, 0.02, 0.);
const GUM: Paint = Paint::new(0x491120, 0.46, 0., 0.24, 0.);
const STONE: Paint = Paint::new(0x08060d, 0.63, 0., 0., 0.);

fn spur(m: &mut Mesh, a: Vec3, d: Vec3, curve: Vec3, r: f32) {
    sweep(
        m,
        HORN,
        &[
            (a, r),
            (a + 0.41 * d + curve, r * 0.58),
            (a + 0.78 * d + curve * 0.72, r * 0.21),
            (a + d, 0.0005),
        ],
        0.89,
        9,
    );
}

// The sides of a plate wrap back into the skin. The median keel catches
// light; the overlap is deeper at the tail than at the base of the plate.
fn scute(m: &mut Mesh, p: Vec3, out: Vec3, along: Vec3, width: f32) {
    let cross = out.cross(along).normalize_or(Vec3::X);
    surface(m, PLATE, 6, 4, |u, v| {
        let w = (u - 0.5) * 2.;
        let taper = 1.05 - 0.87 * v * v;
        let inset = (1. - w.abs()) * (0.19 + v * 0.39) - 0.18 * w * w - 0.17 * (1. - v);
        p + out * (inset * width)
            + along * (v - 0.14 + 0.19 * (1. - w * w))
            + cross * (width * taper * w)
    });
}

const NECK: Vec3 = vec3(-0.15, 0.49, 1.52);
fn body(m: &mut Mesh) {
    let stations = [
        (vec3(0.08, 0.03, -1.30), 0.23),
        (vec3(0.07, -0.04, -0.93), 0.37),
        (vec3(0.04, 0., -0.46), 0.38),
        (vec3(0., 0., -0.11), 0.54),
        (vec3(0., 0.05, 0.30), 0.60),
        (vec3(0.02, 0.13, 0.62), 0.49),
        (vec3(0.02, 0.32, 0.89), 0.37),
        (vec3(-0.04, 0.51, 1.14), 0.30),
        (vec3(-0.12, 0.53, 1.39), 0.256),
        (NECK + Vec3::Z * 0.13, 0.19),
    ];
    sweep(m, HIDE, &stations, 1.13, 36);
    for (k, pair) in stations.windows(2).enumerate() {
        let (a, r) = pair[0];
        let (b, q) = pair[1];
        let along = (b - a).normalize();
        let top = along.cross(Vec3::X).normalize();
        let side = top.cross(along);
        for i in 0..3 {
            let t = i as f32 / 3.;
            let centre = a.lerp(b, t);
            let radius = r + (q - r) * t;
            let h = 0.145
                + 0.16 * (k as f32 / 5.).min(1.)
                + 0.066 * (k as f32 * 8.8 + i as f32 * 2.18).sin();
            spur(
                m,
                centre + top * radius * 0.98,
                top * h - along * 0.264,
                top * 0.065,
                radius * 0.206,
            );
            for j in 0..22 {
                let v = (j as f32 + (i % 2) as f32 * 0.48) * TAU / 22.;
                let d = top * (v.cos() * 1.13) + side * v.sin();
                scute(m, centre + d * radius, d, -along * 0.172, radius * 0.19);
            }
        }
    }
    for s in [-1., 1.] {
        for j in 0..5 {
            let a = j as f32 * 0.245;
            let p = vec3(s * (0.44 + 0.12 * a), 0.34 - 0.39 * a, 0.57 - 0.17 * a);
            spur(
                m,
                p,
                vec3(s * (0.39 - 0.17 * a), 0.26 - 0.46 * a, -0.58),
                vec3(s * 0.06, 0.02, 0.),
                0.146 - 0.052 * a,
            );
        }
        for hind in [false, true] {
            let path = if hind {
                [
                    (vec3(s * 0.21, 0.02, -0.84), 0.222),
                    (vec3(s * 0.48, -0.29, -0.72), 0.255),
                    (vec3(s * 0.55, -0.49, -0.53), 0.143),
                    (vec3(s * 0.62, -0.56, -0.79), 0.124),
                    (vec3(s * 0.61, -0.62, -1.16), 0.078),
                    (vec3(s * 0.55, -0.92, -1.04), 0.071),
                ]
            } else {
                [
                    (vec3(s * 0.39, 0.12, 0.53), 0.265),
                    (vec3(s * 0.615, -0.13, 0.39), 0.203),
                    (vec3(s * 0.775, -0.36, 0.03), 0.138),
                    (vec3(s * 0.796, -0.51, 0.31), 0.14),
                    (vec3(s * 0.73, -0.71, 0.58 + s * 0.105), 0.092),
                    (vec3(s * 0.66, -0.74 + s * 0.065, 0.77 + s * 0.136), 0.106),
                ]
            };
            sweep(m, HIDE, &path, 1.06, 17);
            for i in 1..=4 {
                let (p, r) = path[i];
                let d = vec3(s, 0., -0.3);
                spur(
                    m,
                    p + d * r * 0.53,
                    vec3(s * r * 1.06, r * 0.49, -r * 1.6),
                    d * 0.026,
                    r * 0.6,
                );
                for j in 0..6 {
                    let v = j as f32 * TAU / 6.;
                    let n = vec3(v.cos(), 0., v.sin());
                    scute(m, p + n * r * 0.96, n, (path[i - 1].0 - p) * 0.53, r * 0.48);
                }
            }
            let palm = path[5].0;
            let size = if hind { 0.78 } else { 1. };
            for j in 0..4 {
                let a = j as f32 - 1.5;
                let knuckle = palm + vec3(a * 0.089, -0.034, 0.127 - 0.022 * a.abs()) * size;
                let tip = knuckle + vec3(a * 0.021, -0.05, 0.114 - 0.04 * a.abs()) * size;
                sweep(
                    m,
                    PLATE,
                    &[
                        (palm, 0.064 * size),
                        (knuckle, 0.051 * size),
                        (tip, 0.034 * size),
                    ],
                    0.95,
                    9,
                );
                spur(
                    m,
                    tip,
                    vec3(-a * 0.024, -0.176, 0.016) * size,
                    vec3(0., 0.014, 0.062) * size,
                    0.039 * size,
                );
            }
            spur(
                m,
                palm,
                vec3(-s * 0.24, -0.154, 0.135),
                vec3(-s * 0.07, 0.02, 0.),
                0.06,
            );
        }
    }
}
const TAIL: Vec3 = vec3(0.08, 0.03, -1.21);
fn tail(m: &mut Mesh) {
    let path = [
        (Vec3::ZERO, 0.264),
        (vec3(0.11, -0.14, -0.58), 0.213),
        (vec3(0.62, -0.53, -1.15), 0.157),
        (vec3(1.51, -0.805, -1.28), 0.103),
        (vec3(2.37, -0.683, -1.41), 0.067),
        (vec3(2.98, -0.24, -1.66), 0.047),
        (vec3(3.27, 0.47, -2.04), 0.006),
    ];
    sweep(m, HIDE, &path, 0.91, 21);
    for pair in path.windows(2) {
        let (a, r) = pair[0];
        let (b, q) = pair[1];
        for j in 0..5 {
            let t = j as f32 * 0.2;
            let rad = r + (q - r) * t;
            let p = a.lerp(b, t);
            let d = (b - a).normalize();
            for n in [Vec3::Y, Vec3::Z, -Vec3::Z] {
                spur(
                    m,
                    p + n * rad * 0.43,
                    n * (rad * 1.05 + 0.058) + d * 0.146,
                    d * 0.019,
                    rad * 0.52,
                );
            }
        }
    }
    for s in [-1., 1.] {
        spur(
            m,
            path[5].0,
            vec3(0.27, 0.54, 0.31 * s),
            Vec3::X * 0.12,
            0.067,
        );
    }
}

fn head(m: &mut Mesh) {
    sweep(
        m,
        HIDE,
        &[
            (vec3(0., 0., -0.26), 0.104),
            (vec3(0., 0.034, -0.079), 0.271),
            (vec3(0., 0.056, 0.156), 0.336),
            (vec3(0., 0.036, 0.35), 0.266),
            (vec3(0., 0.011, 0.55), 0.194),
            (vec3(0., -0.013, 0.82), 0.154),
            (vec3(0., -0.044, 0.919), 0.13),
            (vec3(0., -0.098, 1.016), 0.003),
        ],
        0.61,
        24,
    );
    // Sloping nasal bridge. The two brow ridges sweep up past the ears.
    sweep(
        m,
        PLATE,
        &[
            (vec3(0., 0.126, 0.01), 0.122),
            (vec3(0., 0.201, 0.207), 0.149),
            (vec3(0., 0.096, 0.50), 0.105),
            (vec3(0., 0.046, 0.68), 0.076),
            (vec3(0., 0.008, 0.941), 0.049),
            (vec3(0., -0.105, 1.025), 0.001),
        ],
        0.62,
        9,
    );
    for j in 0..6 {
        let t = j as f32 / 6.;
        let p = vec3(0., 0.214 - t * 0.174, 0.238 + t * 0.462);
        spur(
            m,
            p,
            vec3(0., 0.169 - 0.083 * t, -0.174 + 0.065 * t),
            Vec3::Y * 0.026,
            0.085 - 0.043 * t,
        );
    }
    for s in [-1., 1.] {
        let point = |x, y, z| vec3(s * x, y, z);
        sweep(
            m,
            PLATE,
            &[
                (point(0.116, 0.082, 0.589), 0.017),
                (point(0.221, 0.097, 0.42), 0.056),
                (point(0.301, 0.164, 0.278), 0.087),
                (point(0.351, 0.269, 0.074), 0.059),
                (point(0.48, 0.409, -0.36), 0.001),
            ],
            0.87,
            10,
        );
        sweep(
            m,
            HORN,
            &[
                (point(0.127, 0.137, 0.14), 0.127),
                (point(0.232, 0.282, -0.011), 0.132),
                (point(0.336, 0.47, -0.23), 0.093),
                (point(0.392, 0.67, -0.42), 0.06),
                (point(0.422, 0.842, -0.46), 0.026),
                (point(0.411, 0.973, -0.529), 0.001),
            ],
            1.09,
            13,
        );
        for j in 0..7 {
            let a = j as f32 / 6.;
            let p = point(
                0.219 + 0.059 * (1. - a),
                0.178 - 0.276 * a,
                0.198 + 0.104 * a,
            );
            let d = point(0.187 + 0.279 * a, 0.475 - 0.792 * a, -0.673 + 0.227 * a);
            spur(m, p, d, point(0.073, -0.067, 0.), 0.102 - 0.029 * a);
            scute(
                m,
                p + point(0.046, 0.008, 0.052),
                point(1., 0.31 - a, 0.32),
                d * 0.62,
                0.094,
            );
        }
        sweep(
            m,
            PLATE,
            &[
                (point(0.14, -0.032, 0.8), 0.024),
                (point(0.194, -0.033, 0.504), 0.047),
                (point(0.28, -0.034, 0.302), 0.053),
                (point(0.37, 0.009, 0.172), 0.022),
                (point(0.435, 0.038, 0.047), 0.001),
            ],
            0.72,
            9,
        );
        spur(
            m,
            point(0.105, 0.011, 0.86),
            point(0.025, 0.125, -0.074),
            point(0.01, 0.024, 0.),
            0.057,
        );
        sweep(
            m,
            GUM,
            &[
                (point(0.251, -0.058, 0.181), 0.032),
                (point(0.169, -0.059, 0.54), 0.028),
                (point(0.11, -0.09, 0.88), 0.023),
                (point(0.02, -0.10, 0.978), 0.011),
            ],
            0.68,
            9,
        );
        for i in 0..12 {
            let t = i as f32 / 11.;
            let a = point(0.211 - 0.102 * t, -0.041 - 0.04 * t, 0.355 + 0.525 * t);
            let len = match i {
                1 | 9 => 0.155,
                5 | 11 => 0.094,
                _ => 0.064 + 0.016 * (i as f32 * 3.).cos(),
            };
            sweep(
                m,
                TOOTH,
                &[
                    (a, 0.027),
                    (a + vec3(0., -len * 0.6, 0.004), 0.014),
                    (a + point(-0.019, -len, -0.029), 0.0006),
                ],
                1.,
                7,
            );
        }
    }
}

const HINGE: Vec3 = vec3(0., -0.071, 0.17);
fn jaw(m: &mut Mesh) {
    sweep(
        m,
        HIDE,
        &[
            (vec3(0., 0.006, -0.216), 0.083),
            (vec3(0., -0.019, -0.01), 0.254),
            (vec3(0., -0.048, 0.237), 0.205),
            (vec3(0., -0.044, 0.523), 0.143),
            (vec3(0., -0.031, 0.685), 0.112),
            (vec3(0., -0.011, 0.77), 0.003),
        ],
        0.47,
        17,
    );
    sweep(
        m,
        GUM,
        &[
            (Vec3::ZERO, 0.151),
            (vec3(0., 0.008, 0.293), 0.114),
            (vec3(0., 0.004, 0.604), 0.076),
            (vec3(0., 0.01, 0.701), 0.012),
        ],
        0.29,
        11,
    );
    for s in [-1., 1.] {
        for j in 0..8 {
            let t = j as f32 / 7.;
            let p = vec3(s * (0.186 - 0.104 * t), -0.011, 0.21 + t * 0.474);
            horn(
                m,
                TOOTH,
                p,
                p + vec3(0., if j % 3 == 1 { 0.099 } else { 0.063 }, -0.013),
                0.019,
                0.001,
            );
            spur(
                m,
                p - Vec3::Y * 0.043,
                vec3(s * 0.07, -0.164 + 0.092 * t, -0.119),
                -0.012 * Vec3::Y,
                0.032,
            );
        }
    }
}

const WRIST: Vec3 = vec3(1.38, 1.182, 0.576);
const TIPS: [Vec3; 6] = [
    vec3(4.60, 0.32, -0.69),
    vec3(3.72, -0.136, -1.37),
    vec3(2.65, -0.296, -1.70),
    vec3(1.54, -0.45, -1.98),
    vec3(0.08, -0.32, -1.28),
    Vec3::ZERO,
];
const CURVES: [Vec3; 6] = [
    vec3(0.52, 0.54, -0.037),
    vec3(0.379, 0.309, -0.04),
    vec3(0.257, 0.132, 0.08),
    vec3(0.134, 0.024, 0.115),
    vec3(0.025, -0.045, -0.077),
    vec3(-0.072, -0.116, -0.493),
];
fn rib(i: usize, t: f32) -> Vec3 {
    WRIST.lerp(TIPS[i], t) + CURVES[i] * (4. * t * (1. - t))
}
fn web(i: usize, u: f32, v: f32) -> Vec3 {
    let f = (u * PI).sin();
    let setback = [0.09, 0.143, 0.165, 0.124, 0.033][i];
    let ripple = (u * 34. + i as f32 * 6.).sin() * 0.009 + (u * 129.).cos() * 0.003;
    let t = v * (1. - f * (setback + ripple));
    let fold = 0.066 * (3.25 * t).sin() * f + 0.011 * (u * 25. + t * 0.75).sin() * f * t;
    rib(i, t).lerp(rib(i + 1, t), u) + vec3(0., fold, fold * 1.36)
}

fn wing(m: &mut Mesh) {
    let skin = Paint::new(0x320f22, 0.43, 0.19, 0., 9.);
    let p = rib(5, 0.56);
    sweep(
        m,
        HIDE,
        &[
            (Vec3::ZERO, 0.231),
            (rib(5, 0.862), 0.19),
            (p, 0.142),
            (rib(5, 0.27), 0.108),
            (WRIST, 0.103),
        ],
        0.96,
        15,
    );
    for i in 0..7 {
        let t = i as f32 / 7.;
        let a = rib(5, t);
        let r = 0.115 + 0.052 * t;
        spur(
            m,
            a,
            vec3(-0.16, 0.258 - t * 0.081, -0.025),
            vec3(0., 0.026, 0.06),
            r * 0.56,
        );
        scute(
            m,
            a + Vec3::Z * r,
            vec3(-0.418, 0.4, 0.88),
            vec3(0.168, 0.15, 0.),
            r * 0.81,
        );
    }
    spur(
        m,
        WRIST,
        vec3(-0.161, 0.397, 0.391),
        vec3(0.091, 0.046, 0.),
        0.106,
    );
    for (i, &tip) in TIPS[..5].iter().enumerate() {
        let radius = if i == 0 { 0.095 } else { 0.057 };
        let bones: Vec<_> = (0..=6)
            .map(|j| {
                let t = j as f32 / 6.;
                (rib(i, t), radius * (1. - t * 0.86))
            })
            .collect();
        sweep(m, PLATE, &bones, 1., 9);
        spur(
            m,
            tip,
            (tip - rib(i, 0.925)) * 0.88 - Vec3::Y * 0.025,
            Vec3::X * 0.027,
            0.023,
        );
        surface(m, skin, 38, 19, |u, v| web(i, u, v * 0.993 + 0.007));
        for j in 0..11 {
            let a = j as f32 / 11.;
            let p = rib(i, a);
            if i == 0 {
                spur(
                    m,
                    p,
                    vec3(0.157, 0.126 - 0.101 * a, -0.067),
                    vec3(0.013, 0.029, 0.),
                    0.047 - a * 0.033,
                );
            }
            // Vessels on the inner face radiate from the actual finger bones.
            let path: Vec<_> = (0..=6)
                .map(|k| {
                    let u = k as f32 / 6.;
                    (
                        web(
                            i,
                            u * (0.42 + 0.21 * (a * 45.).sin()),
                            a + (1. - a) * u * 0.37,
                        ) + Vec3::Z * 0.005,
                        0.0084 - 0.007 * u,
                    )
                })
                .collect();
            sweep(m, GUM, &path, 0.87, 5);
        }
    }
}
pub fn mesh(section: Section) -> Mesh {
    let mut m = Mesh::default();
    match section {
        Section::Head => head(&mut m),
        Section::Body => body(&mut m),
        Section::Tail => tail(&mut m),
        Section::Jaw => jaw(&mut m),
        Section::Wing => wing(&mut m),
    }
    m
}

// A birth pose belongs to the conjuration, never to the current viewer.
// Fit the wing stroke at creation/edits, testing intervening walls rather
// than just the two endpoints. A corridor admits a smaller silhouette.
#[derive(Clone, Copy)]
pub struct Flight {
    pub p: Vec2,
    yaw: f32,
    size: f32,
}
impl Flight {
    pub fn new(p: Vec2) -> Self {
        Self {
            p,
            yaw: 0.,
            size: 1.,
        }
    }
    pub fn fit(&mut self, eye: Vec2, previous: &[Self], solids: &[Solid], outside: bool) {
        let desired = previous
            .iter()
            .find(|d| d.p == self.p)
            .map_or_else(|| bearing(eye - self.p) + 0.135, |d| d.yaw);
        let ceiling = if outside || self.p.x.abs() > 10.85 || self.p.y > 8.2 {
            0.66
        } else {
            1.
        };
        let clearance = solids
            .iter()
            .filter(|b| b.center.y + b.size.y * 0.5 > 1.65)
            .map(|b| Solid::new(b.center, b.size + Vec3::splat(0.25)))
            .collect::<Vec<_>>();
        for size in [1.0, 0.85, 0.69, 0.55, 0.4] {
            if size > ceiling {
                continue;
            }
            for a in [0., -0.34, 0.34, 0.72, -0.72, 1.5, -1.5] {
                let root = crate::geometry::at(xz(self.p, 1.92 + 0.97 * size), desired + a);
                if [-1., 1.].iter().all(|s| {
                    let at = |x, z| root.transform_point3(vec3(x * size * s, 0., z * size));
                    [
                        (4.96, 0.),
                        (4.32, -1.27),
                        (3.6, -2.7),
                        (2.1, -3.4),
                        (0.65, 2.66),
                        (0.78, -1.42),
                    ]
                    .into_iter()
                    .all(|(x, z)| !clearance.iter().any(|b| b.crosses(at(0., 0.), at(x, z))))
                }) {
                    self.yaw = desired + a;
                    self.size = size;
                    return;
                }
            }
        }
        self.yaw = desired;
        self.size = 0.32;
    }
}

thread_local! {
    // Scatter over the span rather than outlining the scallops. Interleave
    // rubies, gold, green and violet in broken diffraction bands.
    static SPARKS:Vec<LightPoint>=(0..7120).map(|i|{
        use crate::geometry::hash;
        let t=hash(9*i);
        let k=(i/5)%5;
        let (p,run,edge)=if i%10<5 {
            (rib(0,t),3.4*t,true)
        }else{
            let v=if i%10<8 {t}else{1.-t*t*0.192};
            (web(k,hash(9*i+1).powi(2),v),k as f32*0.82+v*2.3,false)
        };
        let h=hash(9*i+2);
        let offset=vec3(h-0.5,hash(9*i+3)-0.5,hash(9*i+4)-0.33)*hash(i*9+5).powi(3)*if edge{0.412}else{0.27};
        let a=run*3.73+6.7*offset.y;
        let c=vec3(a.cos(),(a+2.1).cos(),(a+4.2).cos())*0.5+Vec3::splat(0.525);
        let sparkle=hash(i*9+6).powi(5);
        let light=if edge {3.78}else{2.64};
        LightPoint::new(p+offset+Vec3::Z*0.024,c*c*light*(0.32+sparkle*2.12)+Vec3::splat(1.78*sparkle),0.008+h*0.019+sparkle*0.018)
    }).collect();
}

impl Flight {
    pub fn draw(&self, b: &mut Batch, points: &mut Vec<LightPoint>, t: f32) {
        use Mat4 as M;
        let s = self.size;
        let phase = t * 2.31 + self.p.x * 0.2;
        let hover = 1.93 + s * (1.0 - 0.117 * (phase - 0.44).sin());
        let root = crate::geometry::at(xz(self.p, hover), self.yaw)
            * M::from_rotation_z(-0.046 + 0.039 * (t * 1.43).cos())
            * M::from_rotation_x(0.063 + 0.047 * phase.sin())
            * M::from_scale(Vec3::splat(s));
        let head = root
            * M::from_translation(NECK)
            * M::from_rotation_z(0.041 * (t * 2.).cos())
            * M::from_rotation_y(-0.26 + 0.184 * (t * 1.45).cos())
            * M::from_rotation_x(0.349 + 0.128 * (phase * 0.45).sin());
        let yawn = (0.5 - 0.5 * (t * 1.79).cos()).powi(4);
        let jaw = head * M::from_translation(HINGE) * M::from_rotation_x(0.136 + 0.439 * yawn);
        let tail = root
            * M::from_translation(TAIL)
            * M::from_rotation_y(0.289 * (t * 1.51).sin())
            * M::from_rotation_x(0.127 * (phase - 1.).cos());
        for (part, bind) in [
            (Section::Body, root),
            (Section::Head, head),
            (Section::Jaw, jaw),
            (Section::Tail, tail),
        ] {
            b.put(Shape::Dragon(part), bind, WHITE);
        }
        let glow = Paint::new(0xff993b, 0.22, 0.18, 6., 0.);
        for side in [-1., 1.] {
            let eye = vec3(0.246 * side, 0.05, 0.372);
            for (p, d, material) in [
                (eye, vec3(0.048, 0.023, 0.058), glow),
                (
                    eye + vec3(0.022 * side, 0., 0.047),
                    vec3(0.006, 0.024, 0.008),
                    STONE,
                ),
                (
                    vec3(0.108 * side, 0.022, 0.899),
                    vec3(0.029, 0.019, 0.032),
                    STONE,
                ),
                (
                    vec3(0., -0.054, 0.264),
                    vec3(0.147, 0.039, 0.147),
                    Paint::new(0xff4815, 0.55, 0., yawn * 3.7, 0.),
                ),
            ] {
                b.put(
                    Shape::Sphere,
                    head * M::from_translation(p)
                        * M::from_rotation_z(0.378 * side)
                        * M::from_scale(d),
                    material,
                );
            }
            let wing = root
                * M::from_translation(vec3(0.39 * side, 0.17, 0.226))
                * M::from_rotation_z(side * (0.047 + 0.174 * (phase + side * 0.085).sin()))
                * M::from_rotation_y(side * (0.023 + 0.083 * phase.cos()))
                * M::from_rotation_x(0.11 * phase.cos())
                * M::from_scale(vec3(side, 1., 1.));
            b.put(Shape::Dragon(Section::Wing), wing, WHITE);
            SPARKS.with(|sparks| {
                points.extend(sparks.iter().map(|pt| LightPoint {
                    pos: (wing * Vec4::from_array(pt.pos)).to_array(),
                    rgba: [pt.rgba[0], pt.rgba[1], pt.rgba[2], pt.rgba[3] * s],
                }));
            });
        }
    }
}
