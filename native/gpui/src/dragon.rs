//! An obsidian wyvern. The shoulder, ribs and tattered skin follow one wing.
use crate::navigation::Solid;
use crate::{
    data::{bearing, heading, xz},
    geometry::{Batch, Mesh, Paint, Shape, WHITE, hash},
    sound::SoundKind,
};
use glam::{Mat4, Quat, Vec2, Vec3, Vec3Swizzles, Vec4, vec2, vec3};
use std::f32::consts::{PI, TAU};

/// Duration of the dragon's sweep-in and wing-flare catch arrival, in seconds.
const ARRIVAL: f32 = 1.2;
const DUST: f32 = 186.;
const CHANDELIERS: [f32; 3] = [-4.0, 2.1, 7.7];

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn streak(b: &mut Batch, from: Vec3, to: Vec3, width: f32, paint: Paint) {
    if paint.0[3] < 0.002 {
        return;
    }
    let mut m = Mat4::from_translation((from + to) * 0.5);
    m.x_axis = (to - from).extend(0.);
    m.z_axis.z = width;
    b.put(Shape::Plane, m, paint);
}

fn shadow_oval(b: &mut Batch, at: Vec2, yaw: f32, w: f32, d: f32, alpha: f32) {
    if alpha < 0.01 {
        return;
    }
    let m = Mat4::from_scale_rotation_translation(
        vec3(w, 1., d),
        Quat::from_rotation_y(yaw),
        xz(at, 0.015),
    );
    b.put(Shape::Plane, m, Paint([0., 0., 0., alpha], [1., 0., 0., 6.]));
}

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Hover,
    Lunge,
    Roar,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct DragonCue {
    pub(crate) sound: Option<(SoundKind, Vec3, f32, f32, f32)>,
    pub(crate) jolt: Option<(Vec3, f32)>,
}

struct Pose {
    body: Vec3,
    pitch: f32,
    roll: f32,
    scale: f32,
    neck_shift: Vec3,
    head_yaw: f32,
    head_pitch: f32,
    head_roll: f32,
    jaw_open: f32,
    throat_glow: f32,
    eye_glow: f32,
    wing_z: f32,
    wing_y: f32,
    wing_x: f32,
    wing_amp: f32,
    phase: f32,
    downstroke: f32,
    shadow_pos: Vec2,
    shadow_alpha: f32,
    shadow_span: f32,
    arrival_u: f32,
    roar_blast: f32,
    lunge_snap: f32,
}

// A birth pose belongs to the conjuration, never to the current viewer.
// Fit the wing stroke at creation/edits, testing intervening walls rather
// than just the two endpoints. A corridor admits a smaller silhouette.
#[derive(Clone, Copy)]
pub struct Flight {
    pub p: Vec2,
    yaw: f32,
    turn_yaw: f32,
    size: f32,
    hover_drop: f32,
    born: f32,
    seed: u32,
    entry: Vec3,
    body_at: Vec3,
    head_at: Vec3,
    aim_yaw: f32,
    aim_pitch: f32,
    target: Vec3,
    act: Act,
    act_start: f32,
    act_duration: f32,
    next_act: f32,
    act_count: u32,
    lunge_to: Vec2,
    last_flap: i32,
    arrival_cue: u8,
    act_cue: u8,
}
impl Flight {
    pub fn new(p: Vec2) -> Self {
        Self {
            p,
            yaw: 0.,
            turn_yaw: 0.,
            size: 1.,
            hover_drop: 0.,
            born: f32::NAN,
            seed: 0,
            entry: xz(p, 5.2),
            body_at: xz(p, 2.45),
            head_at: xz(p, 2.95),
            aim_yaw: 0.,
            aim_pitch: 0.16,
            target: xz(p + Vec2::Y * 4., 1.5),
            act: Act::Hover,
            act_start: 0.,
            act_duration: 0.,
            next_act: 0.,
            act_count: 0,
            lunge_to: p,
            last_flap: -1,
            arrival_cue: 0,
            act_cue: 0,
        }
    }

    fn hover_base(&self) -> f32 {
        1.48 + self.size * 0.96 - self.hover_drop
    }

    fn live_yaw(&self) -> f32 {
        self.yaw + self.turn_yaw
    }

    pub(crate) fn facing(&self) -> Vec2 {
        heading(self.live_yaw())
    }

    pub fn fit(&mut self, eye: Vec2, previous: &[Self], solids: &[Solid], outside: bool) {
        if let Some(prev) = previous.iter().find(|d| d.p == self.p) {
            *self = *prev;
            return;
        }
        let desired = bearing(eye - self.p) + 0.135;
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
        self.yaw = desired;
        self.size = 0.32;
        'fit: for size in [1.0, 0.85, 0.69, 0.55, 0.4] {
            if size > ceiling {
                continue;
            }
            for a in [0., -0.34, 0.34, 0.72, -0.72, 1.5, -1.5] {
                let root = crate::geometry::at(xz(self.p, 1.48 + 0.96 * size), desired + a);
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
                    break 'fit;
                }
            }
        }
        // Keep horns below the ballroom chandeliers (~3.85..4.15 m bottom).
        let in_ballroom =
            !outside && self.p.x.abs() < 10.5 && (-8.0..8.8).contains(&self.p.y);
        self.hover_drop = if in_ballroom
            && CHANDELIERS
                .iter()
                .any(|&cz| self.p.distance(vec2(0., cz)) < 2.4)
        {
            0.22
        } else {
            0.
        };
        let base_y = self.hover_base();
        let hover_pt = xz(self.p, base_y + 0.15);
        // Sweep in through the open garden doors when in the ballroom with a clear line;
        // otherwise drop down from ceiling/sky height without poking through walls.
        let arch = vec3((self.p.x * 0.35).clamp(-2.0, 2.0), 4.6, -8.5);
        self.entry = if in_ballroom
            && self.p.x.abs() < 8.5
            && !solids.iter().any(|b| b.crosses(arch, hover_pt))
        {
            arch
        } else {
            let back = xz(self.p - heading(self.yaw) * 1.4, base_y + 2.7);
            if !solids.iter().any(|b| b.crosses(back, hover_pt)) {
                back
            } else {
                xz(self.p, base_y + 2.5)
            }
        };
        self.body_at = self.entry;
        self.head_at = self.entry;
        self.target = xz(self.p + heading(self.yaw) * 5., 1.5);
    }

    /// World point guests recoil and flee from: uses the dragon's body center
    /// (fixed at `self.p` during arrival, shifting forward on lunge/roar) at head
    /// height so guests look up at it and always flee away from its belly.
    pub(crate) fn threat_anchor(&self, now: f32) -> Vec3 {
        let arriving = !self.born.is_nan() && now - self.born < ARRIVAL;
        let xz_pos = if arriving { self.p } else { self.body_at.xz() };
        xz(xz_pos, self.head_at.y.clamp(2.6, 3.4))
    }

    /// Sightline probe kept below the 3.05 m garage partition top so hidden
    /// dragons behind closed walls cannot trigger ballroom witnesses.
    pub(crate) fn threat_point(&self) -> Vec3 {
        xz(self.p, self.body_at.y.clamp(1.6, 2.45))
    }

    pub(crate) fn step(
        &mut self,
        now: f32,
        dt: f32,
        seed: u32,
        nearest: Option<Vec3>,
        solids: &[Solid],
    ) -> DragonCue {
        let mut cue = DragonCue::default();
        if self.born.is_nan() {
            self.born = (now - dt).max(0.);
            self.seed = seed
                ^ self.p.x.to_bits().wrapping_mul(2654435761)
                ^ self.p.y.to_bits().wrapping_mul(2246822519);
            // First real act arrives ~1.5..2.2 s after landing (well inside the first 6 s),
            // then every 4.0..5.2 s so the dragon stays visibly active.
            self.next_act = self.born + ARRIVAL + 1.5 + 0.7 * hash(self.seed as usize + 3);
            self.last_flap = ((now * 2.45 + self.p.x * 0.2 - PI * 0.5) / TAU).floor() as i32;
        }
        let age = (now - self.born).max(0.);

        // Arrival sound and fear-jolt cues.
        if age < ARRIVAL + 0.2 {
            if self.arrival_cue == 0 && age >= 0.04 {
                self.arrival_cue = 1;
                cue.sound = Some((SoundKind::Whoosh, xz(self.p, 2.8), 24., 0.92, 0.52));
                cue.jolt = Some((xz(self.p, 2.8), 25.));
            } else if self.arrival_cue == 1 && age >= 0.88 {
                self.arrival_cue = 2;
                cue.sound = Some((SoundKind::Strike, xz(self.p, 2.8), 24., 0.84, 0.54));
                cue.jolt = Some((xz(self.p, 2.8), 25.));
            }
        }

        // Update tracked target (keep locked during an active lunge).
        if self.act != Act::Lunge {
            if let Some(t) = nearest {
                self.target = t;
            } else {
                self.target = xz(self.p + heading(self.yaw) * 5.5, 1.5);
            }
        }

        // Turn the chest toward the tracked person or player within wall-safe wing clearance,
        // and steer the neck smoothly so the head stays clearly presented in front of the torso.
        let max_turn = if self.size >= 0.95 { 0.62 } else { 0.30 };
        let to_body = self.target.xz() - self.p;
        let want_turn = if to_body.length_squared() > 0.25 {
            let delta = bearing(to_body) - self.yaw;
            let wrapped = delta.sin().atan2(delta.cos());
            (wrapped * 0.78).clamp(-max_turn, max_turn)
        } else {
            0.
        };
        self.turn_yaw += (want_turn - self.turn_yaw) * (dt * 1.9).min(1.);

        let live_yaw = self.live_yaw();
        let fwd = heading(live_yaw);
        let left = vec2(live_yaw.cos(), -live_yaw.sin());
        let to_target = self.target - self.head_at;
        let lx = to_target.xz().dot(left);
        let lz = to_target.xz().dot(fwd);
        let want_yaw = lx.atan2(lz.max(0.25)).clamp(-0.68, 0.68);
        let want_pitch = (-to_target.y)
            .atan2(to_target.xz().length().max(0.5))
            .clamp(-0.14, 0.42);
        let slew = if self.act == Act::Hover { 4.2 } else { 8.0 };
        let step_k = (dt * slew).min(1.);
        self.aim_yaw += (want_yaw - self.aim_yaw) * step_k;
        self.aim_pitch += (want_pitch - self.aim_pitch) * step_k;

        // Finish an active act and schedule the next 4 to 5.2 s later.
        if self.act != Act::Hover && now >= self.act_start + self.act_duration {
            self.act = Act::Hover;
            self.act_count = self.act_count.wrapping_add(1);
            let gap = 4.0 + 1.2 * hash(self.seed as usize + self.act_count as usize * 97 + 13);
            self.next_act = self.act_start + gap.max(self.act_duration + 2.0);
        }

        // Start a deterministic lunge or roar every 4 to 5.2 s after arrival.
        if age >= ARRIVAL && self.act == Act::Hover && now >= self.next_act {
            let roll = hash(self.seed as usize + self.act_count as usize * 53 + 7);
            let want_lunge = if self.act_count == 0 {
                roll < 0.45
            } else {
                !self.act_count.is_multiple_of(2)
            };
            let lunge_site = nearest.and_then(|t| {
                let delta = t.xz() - self.p;
                let dist = delta.length();
                if !(2.1..13.5).contains(&dist) {
                    return None;
                }
                let dir = delta / dist;
                if dir.dot(fwd) < -0.15 {
                    return None;
                }
                // Snap short of the person (leave >= 1.95 m buffer) and clear of walls.
                let reach = (dist - 1.95).clamp(0.85, 2.8 * self.size);
                let end = self.p + dir * reach;
                let base_y = self.hover_base();
                let clear = !solids.iter().any(|b| {
                    b.crosses(xz(self.p, base_y), xz(end, base_y - 0.3))
                        || b.crosses(xz(end, 1.8), xz(end + dir * 1.1, 1.8))
                });
                clear.then_some((end, t))
            });
            if want_lunge
                && let Some((end, t)) = lunge_site
            {
                self.act = Act::Lunge;
                self.act_start = now;
                self.act_duration = 1.55;
                self.act_cue = 0;
                self.lunge_to = end;
                self.target = t;
            } else {
                self.act = Act::Roar;
                self.act_start = now;
                self.act_duration = 1.85;
                self.act_cue = 0;
            }
        }

        // Act-triggered sounds and witness jolts.
        match self.act {
            Act::Lunge => {
                let u = now - self.act_start;
                if self.act_cue == 0 && u >= 0.36 {
                    self.act_cue = 1;
                    cue.sound = Some((SoundKind::Whoosh, self.head_at, 22., 0.90, 0.62));
                } else if self.act_cue == 1 && u >= 0.70 {
                    self.act_cue = 2;
                    cue.sound = Some((SoundKind::Strike, xz(self.lunge_to, 2.1), 22., 0.88, 0.54));
                    cue.jolt = Some((xz(self.lunge_to, 2.1), 16.));
                }
            }
            Act::Roar => {
                let u = now - self.act_start;
                if self.act_cue == 0 && u >= 0.35 {
                    self.act_cue = 1;
                    cue.sound = Some((SoundKind::Hiss, self.head_at, 24., 1.0, 0.50));
                    cue.jolt = Some((self.head_at, 25.));
                } else if self.act_cue == 1 && u >= 0.75 {
                    self.act_cue = 2;
                    cue.sound = Some((SoundKind::Whoosh, self.head_at, 24., 0.86, 0.50));
                }
            }
            Act::Hover => {}
        }

        // Periodic wingbeat downstroke whoosh (every second stroke to keep audio clean).
        let cycle = ((now * 2.45 + self.p.x * 0.2 - PI * 0.5) / TAU).floor() as i32;
        if cycle > self.last_flap {
            self.last_flap = cycle;
            if age >= ARRIVAL && cue.sound.is_none() && (cycle & 1) == 0 {
                cue.sound = Some((SoundKind::Whoosh, self.body_at, 18., 0.54, 0.58));
            }
        }

        let pose = self.pose(now);
        self.body_at = pose.body;
        let root = crate::geometry::at(pose.body, self.live_yaw())
            * Mat4::from_rotation_z(pose.roll)
            * Mat4::from_rotation_x(pose.pitch)
            * Mat4::from_scale(Vec3::splat(pose.scale));
        self.head_at = root.transform_point3(NECK + pose.neck_shift + Vec3::Z * 0.45);
        cue
    }

    fn pose(&self, t: f32) -> Pose {
        let s = self.size;
        let live_yaw = self.live_yaw();
        let age = if self.born.is_nan() {
            ARRIVAL + 1.
        } else {
            (t - self.born).max(0.)
        };
        let phase = t * 2.45 + self.p.x * 0.2;
        let downstroke = (-phase.cos()).max(0.).powf(1.5);
        let hover_y = self.hover_base() - s * 0.115 * (phase - 0.44).sin();
        let hover_body = xz(self.p, hover_y);

        let arrival_u = (age / ARRIVAL).clamp(0., 1.);
        let mut body = hover_body;
        let mut pitch = 0.063 + 0.047 * phase.sin();
        let mut roll = -0.046 + 0.039 * (t * 1.43).cos();
        let mut scale = s;
        // Carry the head slightly proud and forward so it reads clearly in front of the chest.
        let mut neck_shift = vec3(0., 0.04, 0.07);
        let mut head_yaw = self.aim_yaw + 0.07 * (t * 1.45).cos();
        let mut head_pitch = self.aim_pitch + 0.05 * (phase * 0.45).sin();
        let mut head_roll = 0.041 * (t * 2.).cos();
        let mut jaw_open = 0.12 + 0.24 * (0.5 - 0.5 * (t * 1.79).cos()).powi(4);
        let mut throat_glow = (jaw_open - 0.12).max(0.) * 5.0;
        let mut eye_glow = 6.0;
        let mut wing_z = 0.047;
        let mut wing_y = 0.023;
        let mut wing_x = 0.11 * phase.cos();
        let mut wing_amp = 0.21;
        let mut roar_blast = 0.;
        let mut lunge_snap = 0.;

        let mut shadow_pos = self.p;
        let mut shadow_alpha = (0.34 + 0.08 * downstroke) * s;
        let mut shadow_span = 1.0;

        if arrival_u < 1. {
            // Sweeping floor shadow leads the dragon in from the archway/ceiling.
            let shadow_u = smoothstep(0.0, 0.78, arrival_u);
            shadow_pos = self.entry.xz().lerp(self.p, shadow_u);
            shadow_alpha = (0.14 + 0.32 * smoothstep(0.02, 0.65, arrival_u)) * s;
            shadow_span = 1.38 - 0.38 * shadow_u;

            // 0..0.10 s: shadow, gust, and mist arrive first; 0.10..1.0 s: swoop and wing-catch.
            let move_u = smoothstep(0.10, 1.0, arrival_u);
            let arc = (PI * move_u).sin();
            body = self.entry.lerp(hover_body, move_u) + Vec3::Y * (0.35 * arc);
            scale = s * smoothstep(0.05, 0.24, arrival_u);

            // Dive nose-down with wings swept back, then flare upright and throw wings forward/wide to catch itself.
            let flare = smoothstep(0.68, 0.88, arrival_u) * (1. - smoothstep(0.88, 1.0, arrival_u));
            let dive = (1. - move_u) * smoothstep(0.08, 0.35, arrival_u);
            pitch += 0.30 * dive - 0.34 * flare;
            wing_y += 0.46 * dive - 0.24 * flare;
            wing_z += 0.36 * dive - 0.42 * flare;
            wing_amp = 0.21 + 0.18 * flare;
            jaw_open = jaw_open.max(0.48 * flare);
            throat_glow = throat_glow.max(3.6 * flare);
            eye_glow += 2.5 * flare;
        } else {
            match self.act {
                Act::Hover => {}
                Act::Lunge => {
                    let u = ((t - self.act_start) / self.act_duration.max(0.1)).clamp(0., 1.);
                    let fwd = heading(live_yaw);
                    let lunge_delta = self.lunge_to - self.p;
                    let coil = smoothstep(0.0, 0.22, u) * (1. - smoothstep(0.22, 0.34, u));
                    let strike = smoothstep(0.24, 0.46, u) * (1. - smoothstep(0.48, 0.96, u));
                    let snap = smoothstep(0.40, 0.46, u) * (1. - smoothstep(0.46, 0.62, u));
                    let shift_xz = -fwd * (0.60 * s * coil) + lunge_delta * strike;
                    body += xz(shift_xz, 0.34 * s * coil - 0.52 * s * strike);
                    shadow_pos = body.xz();
                    pitch += -0.22 * coil + 0.26 * strike;
                    roll += 0.08 * (strike * PI).sin();
                    neck_shift = vec3(0., 0.03 - 0.06 * strike, 0.07 + 0.13 * strike - 0.09 * coil);
                    head_pitch += 0.16 * strike - 0.12 * coil;
                    // Open wide on the strike, then snap shut at u = 0.46.
                    let gape = smoothstep(0.18, 0.42, u) * (1. - smoothstep(0.43, 0.48, u));
                    jaw_open = if (0.44..0.56).contains(&u) {
                        0.05
                    } else {
                        jaw_open.max(0.64 * gape)
                    };
                    throat_glow = throat_glow.max(5.5 * gape);
                    eye_glow += 3.8 * (coil + strike).min(1.);
                    wing_z += 0.34 * coil - 0.32 * strike;
                    wing_y += 0.30 * strike - 0.20 * coil;
                    wing_amp = 0.21 + 0.16 * (coil + strike).min(1.);
                    lunge_snap = snap;
                }
                Act::Roar => {
                    let u = ((t - self.act_start) / self.act_duration.max(0.1)).clamp(0., 1.);
                    let fwd = heading(live_yaw);
                    let inhale = smoothstep(0.0, 0.20, u) * (1. - smoothstep(0.20, 0.34, u));
                    let roar = smoothstep(0.18, 0.32, u) * (1. - smoothstep(0.70, 0.98, u));
                    // Rear back on inhale, then thrust chest and neck forward into the roar.
                    let thrust = fwd * (0.65 * s * roar - 0.32 * s * inhale);
                    body += xz(thrust, 0.34 * s * inhale - 0.10 * s * roar);
                    shadow_pos = body.xz();
                    pitch += -0.26 * inhale + 0.14 * roar;
                    neck_shift = vec3(0., 0.05 * inhale - 0.02 * roar, 0.07 + 0.13 * roar - 0.08 * inhale);
                    head_pitch += -0.18 * inhale + 0.04 * roar;
                    head_roll += 0.05 * roar * (t * 46.).sin();
                    head_yaw += 0.05 * roar * (t * 27.).cos();
                    jaw_open = jaw_open.max(0.78 * roar + 0.20 * inhale);
                    throat_glow = throat_glow.max(9.5 * roar);
                    eye_glow += 4.8 * roar;
                    wing_z += 0.28 * inhale - 0.14 * roar;
                    wing_y += -0.30 * (inhale + roar).min(1.);
                    wing_x += 0.18 * roar * (t * 14.).sin();
                    wing_amp = 0.21 + 0.16 * roar;
                    roar_blast = roar;
                }
            }
        }

        Pose {
            body,
            pitch,
            roll,
            scale,
            neck_shift,
            head_yaw,
            head_pitch,
            head_roll,
            jaw_open,
            throat_glow,
            eye_glow,
            wing_z,
            wing_y,
            wing_x,
            wing_amp,
            phase,
            downstroke,
            shadow_pos,
            shadow_alpha,
            shadow_span,
            arrival_u,
            roar_blast,
            lunge_snap,
        }
    }

    /// Gust parameters for `traces.rs` (`[origin.xyz + radius, vel.xyz + radial_speed]`).
    /// Drives candle flames (`guttered`), fallen petals (`strewn`), chandeliers (`rattled`),
    /// tablecloths and napkins in `hotel.wgsl`.
    pub(crate) fn gust(&self, t: f32) -> [Vec4; 2] {
        let p = self.pose(t);
        let fwd = heading(self.live_yaw());
        let arrival_burst = if p.arrival_u < 1. {
            let sweep = (1. - p.arrival_u) * smoothstep(0.0, 0.18, p.arrival_u);
            let catch = smoothstep(0.70, 0.92, p.arrival_u);
            5.5 * sweep + 8.5 * catch
        } else {
            0.
        };
        let radial = (1.6 + 6.4 * p.downstroke + arrival_burst + 6.5 * p.roar_blast + 5.0 * p.lunge_snap)
            * self.size;
        let dir_mag = (1.0 + 3.6 * p.downstroke + 5.0 * p.roar_blast + 6.0 * p.lunge_snap) * self.size;
        let center = xz(p.shadow_pos, 1.25);
        let radius = (9.5 * self.size).max(5.5);
        [
            center.extend(radius),
            vec3(fwd.x * dir_mag, -0.8 * p.downstroke, fwd.y * dir_mag).extend(radial),
        ]
    }

    /// World-space wind velocity at `point` for the bride's tulle veil (`wardrobe/tulle.rs`).
    pub(crate) fn wind_at(&self, t: f32, point: Vec3) -> Vec3 {
        let [at, way] = self.gust(t);
        let radius = at.w.max(0.1);
        let d = point - at.truncate();
        let r2 = d.length_squared() / (radius * radius);
        if r2 >= 1. {
            return Vec3::ZERO;
        }
        let falloff = (1. - r2) * (1. - r2);
        (way.truncate() + way.w * d.normalize_or_zero()) * falloff
    }

    pub fn draw(&self, b: &mut Batch, t: f32) {
        use Mat4 as M;
        let pose = self.pose(t);
        let s = pose.scale;
        let live_yaw = self.live_yaw();

        // Grounding / sweeping winged shadow across the ballroom carpet.
        let sw = 2.6 * self.size * pose.shadow_span;
        let sd = 2.1 * self.size * pose.shadow_span;
        shadow_oval(b, pose.shadow_pos, live_yaw, sw, sd, pose.shadow_alpha);
        let side_dir = vec2(live_yaw.cos(), -live_yaw.sin());
        for sign in [-1., 1.] {
            let wing_p = pose.shadow_pos + side_dir * (sign * 2.5 * self.size * pose.shadow_span)
                - heading(live_yaw) * (0.45 * self.size);
            shadow_oval(
                b,
                wing_p,
                live_yaw + sign * 0.22,
                3.6 * self.size * pose.shadow_span,
                1.65 * self.size * pose.shadow_span,
                pose.shadow_alpha * 0.72,
            );
        }

        // Arrival mist/dust sweeping ahead of the drop and bursting outward on wing-catch.
        let age = if self.born.is_nan() {
            ARRIVAL + 1.
        } else {
            (t - self.born).max(0.)
        };
        if age < 1.65 {
            let fwd = (self.p - self.entry.xz()).normalize_or(heading(self.yaw));
            if age < 0.75 {
                let sweep_a = smoothstep(0.0, 0.14, age) * (1. - smoothstep(0.32, 0.75, age));
                for i in 0..8usize {
                    let u = hash(self.seed as usize + i * 19 + 41);
                    let side = (hash(self.seed as usize + i * 29 + 7) - 0.5) * 4.4 * self.size;
                    let across = fwd.perp();
                    let root = xz(
                        self.entry.xz().lerp(self.p, (0.25 + 0.75 * u) * smoothstep(0., 0.6, age))
                            + across * side,
                        0.08 + 0.35 * u,
                    );
                    let tip = root + xz(fwd * (1.4 + 1.8 * u) + across * (side * 0.25), 0.25 + 0.6 * age);
                    streak(
                        b,
                        root,
                        tip,
                        (0.45 + 0.55 * u + 0.4 * age) * self.size,
                        Paint([u, 0.04, 0.7, 0.36 * sweep_a], [age, 0., 0., DUST]),
                    );
                }
            }
            if age > 0.78 {
                let catch_t = age - 0.78;
                let burst_a = smoothstep(0.0, 0.14, catch_t) * (1. - smoothstep(0.35, 0.87, catch_t));
                for i in 0..12usize {
                    let u = hash(self.seed as usize + i * 31 + 101);
                    let dir = crate::geometry::radial(i as f32 * TAU / 12. + u * 0.4);
                    let r0 = (0.6 + 0.9 * u) * self.size;
                    let travel = (1.6 + 2.4 * u + catch_t * 2.2) * self.size;
                    let root = xz(self.p, 0.06) + dir * r0;
                    let tip = root + dir * travel + Vec3::Y * (0.14 + catch_t * (0.45 + 0.5 * u));
                    streak(
                        b,
                        root,
                        tip,
                        (0.42 + 0.5 * u + 0.55 * catch_t) * self.size,
                        Paint([u, 0.06, 0.65, 0.42 * burst_a], [catch_t, 0., 0., DUST]),
                    );
                }
            }
        }

        if s < 0.01 {
            return;
        }

        let root = crate::geometry::at(pose.body, live_yaw)
            * M::from_rotation_z(pose.roll)
            * M::from_rotation_x(pose.pitch)
            * M::from_scale(Vec3::splat(s));
        let head = root
            * M::from_translation(NECK + pose.neck_shift)
            * M::from_rotation_z(pose.head_roll)
            * M::from_rotation_y(pose.head_yaw)
            * M::from_rotation_x(pose.head_pitch);
        let jaw = head * M::from_translation(HINGE) * M::from_rotation_x(pose.jaw_open);
        let tail = root
            * M::from_translation(TAIL)
            * M::from_rotation_y(0.289 * (t * 1.51).sin() + 0.25 * pose.roar_blast * (t * 9.).sin())
            * M::from_rotation_x(0.127 * (pose.phase - 1.).cos());
        for (part, bind) in [
            (Section::Body, root),
            (Section::Head, head),
            (Section::Jaw, jaw),
            (Section::Tail, tail),
        ] {
            b.put(Shape::Dragon(part), bind, WHITE);
        }

        // Roar breath / lunge snap vapor streaks from the jaws.
        if pose.roar_blast > 0.08 || pose.lunge_snap > 0.08 {
            let intensity = pose.roar_blast.max(pose.lunge_snap);
            let mouth = head.transform_point3(vec3(0., -0.05, 0.72));
            let snout_dir = head.transform_vector3(Vec3::Z).normalize_or(Vec3::Z);
            let right_axis = head.transform_vector3(Vec3::X).normalize_or(Vec3::X);
            let up_axis = head.transform_vector3(Vec3::Y).normalize_or(Vec3::Y);
            let act_age = (t - self.act_start).max(0.);
            for i in 0..12usize {
                let u = hash(self.seed as usize + i * 23 + self.act_count as usize * 17);
                let spread_x = (hash(self.seed as usize + i * 41 + 3) - 0.5) * 0.48;
                let spread_y = (hash(self.seed as usize + i * 59 + 5) - 0.5) * 0.36;
                let jet_dir = (snout_dir + right_axis * spread_x + up_axis * spread_y).normalize();
                let reach = (0.8 + 2.1 * u) * self.size * (0.5 + 0.5 * intensity);
                let start = mouth + jet_dir * (0.12 + 0.25 * u);
                let end = start + jet_dir * reach;
                let heat = if pose.roar_blast > 0.1 { 0.62 * pose.roar_blast } else { 0.14 };
                streak(
                    b,
                    start,
                    end,
                    (0.20 + 0.36 * u) * self.size,
                    Paint([u, heat, 0.55, 0.52 * intensity], [act_age, 0., 0., DUST]),
                );
            }
        }

        let glow = Paint::new(0xff993b, 0.22, 0.18, pose.eye_glow, 0.);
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
                    Paint::new(0xff4815, 0.55, 0., pose.throat_glow, 0.),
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
                * M::from_rotation_z(
                    side * (pose.wing_z + pose.wing_amp * (pose.phase + side * 0.085).sin()),
                )
                * M::from_rotation_y(side * (pose.wing_y + 0.083 * pose.phase.cos()))
                * M::from_rotation_x(pose.wing_x)
                * M::from_scale(vec3(side, 1., 1.));
            b.put(Shape::Dragon(Section::Wing), wing, WHITE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;

    #[test]
    fn dragon_turns_chest_and_head_toward_player_when_room_empties() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        g.automatic = false;
        g.rule("create('dragon',0,-1)", 0).unwrap();
        // After guests clear the middle of the ballroom (~7..9 s), the dragon
        // locks onto the player at (0, 1.63, 7.5) with both chest and head.
        g.advance(8.0);
        let d = &g.hotel.dragons[0];
        let to_player = (g.camera.p - d.p).normalize();
        assert!(
            d.facing().dot(to_player) > 0.90,
            "dragon chest turned away from player: facing={:?} to_player={to_player:?}",
            d.facing()
        );
        let mut b = Batch::default();
        d.draw(&mut b, g.time());
        let body = b.opaque[&Shape::Dragon(Section::Body)][0].transform;
        let head = b.opaque[&Shape::Dragon(Section::Head)][0].transform;
        let head_fwd = head.transform_vector3(Vec3::Z).xz().normalize_or_zero();
        assert!(
            head_fwd.dot(to_player) > 0.85,
            "dragon head turned away from player: head_fwd={head_fwd:?} to_player={to_player:?}"
        );
        assert!(
            head.w_axis.z > body.w_axis.z + 0.9,
            "dragon head hidden behind body from entrance: head_z={:.2} body_z={:.2}",
            head.w_axis.z,
            body.w_axis.z
        );
    }

    #[test]
    fn dragon_performs_real_act_within_six_seconds_of_landing() {
        for seed in [1737324u32, 613998] {
            let mut g = Game::new(seed).unwrap();
            g.start();
            g.automatic = false;
            g.rule("create('dragon',0,-1)", 0).unwrap();
            // Finish the 1.2 s arrival first.
            g.advance(f64::from(ARRIVAL + 0.1));
            let mut saw_first = false;
            let mut max_motion = 0_f32;
            let mut max_jaw = 0_f32;
            let anchor = g.hotel.dragons[0].p;
            for _ in 0..(6 * 30) {
                g.advance(1. / 30.);
                let d = &g.hotel.dragons[0];
                if d.act != Act::Hover {
                    saw_first = true;
                }
                let p = d.pose(g.time());
                max_motion = max_motion.max(p.body.xz().distance(anchor));
                max_jaw = max_jaw.max(p.jaw_open);
            }
            assert!(
                saw_first && (max_motion > 0.45 || max_jaw > 0.55),
                "seed {seed}: no visible real act in first 6 s after landing (saw={saw_first} motion={max_motion:.2} jaw={max_jaw:.2})"
            );
            // A second act also fires in the following 6 s window (e.g. 7..10 s).
            let mut saw_second = false;
            let before = g.hotel.dragons[0].act_count;
            for _ in 0..(6 * 30) {
                g.advance(1. / 30.);
                if g.hotel.dragons[0].act_count > before || g.hotel.dragons[0].act != Act::Hover {
                    saw_second = true;
                }
            }
            assert!(
                saw_second,
                "seed {seed}: dragon stayed passive during the second 6 s window"
            );
        }
    }
}
