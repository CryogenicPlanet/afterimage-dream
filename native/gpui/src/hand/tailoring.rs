//! Fitted grips with opposing thumbs and articulated evening sleeves.
//! Coordinates in this drawing are millimetres. +X faces out of the palm,
//! +Y faces the thumb and +Z runs back along the tool towards the player.
use super::super::{form::*, glove};
use crate::geometry::Batch;
use glam::{Mat4, Quat, Vec3, vec3};
use std::f32::consts::{FRAC_PI_2, PI};

const HIDE: Finish = Finish("leather", 0xa15d38, 0.36, 0.035, 0.24);
const CREASE: Finish = Finish("leather", 0x81452f, 0.51, 0.01, 0.19);
const WELT: Finish = Finish("leather", 0x522922, 0.47, 0.02, 0.18);
const THREAD: Finish = Finish("leather", 0xc79260, 0.45, 0.04, 0.29);
const SHIRT: Finish = Finish("linen", 0xe5d6bb, 0.64, 0.02, 0.16);
const COAT: Finish = Finish("velvet", 0x344158, 0.59, 0.02, 0.24);
const SEAM: Finish = Finish("silk", 0x1c2438, 0.48, 0.05, 0.18);

thread_local! {
    static SLEEVE: Model = sleeve();
    static UPPER: Model = upper();
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Grasp {
    Support,
    Stock,
    Post { axis: Vec3, gap: f32 },
}

impl Grasp {
    fn frame(self) -> Mat4 {
        match self {
            Self::Support => Mat4::from_rotation_z(0.42) * Mat4::from_scale(vec3(-1., 1., 1.)),
            Self::Stock => Mat4::from_rotation_z(-0.84),
            Self::Post { axis, .. } => {
                Mat4::from_quat(Quat::from_rotation_arc(Vec3::Y, axis))
                    * Mat4::from_rotation_x(FRAC_PI_2)
                    * Mat4::from_rotation_z(1.36)
            }
        }
    }

    // Two-link reach in eye space. The forward shoulder is protracted
    // and the rear elbow flares out. Ease the shoulder forward at full reach
    // instead of locking the arm or pulling the hand off its contact.
    fn arm(self, wrist: Vec3) -> (Vec3, Vec3) {
        let (shoulder, pole) = match self {
            Self::Support => (vec3(-0.082, -0.230, -0.19), vec3(-0.56, -1., 0.)),
            _ => (vec3(0.211, -0.234, 0.103), vec3(0.85, -1., 0.)),
        };
        let ray = shoulder - wrist;
        let z = ray.normalize_or(Vec3::Z);
        let y = (pole - z * pole.dot(z)).normalize_or(z.any_orthonormal_vector());
        let (arm, forearm) = (0.33, 0.30);
        let reach = ray.length().clamp(0.14, 0.59);
        let along = (reach * reach + forearm * forearm - arm * arm) / (2. * reach);
        let joint = wrist + z * along + y * (forearm * forearm - along * along).sqrt();
        (joint, wrist + z * reach)
    }
}

#[derive(Debug)]
pub(super) struct Hand {
    grasp: Grasp,
    local: Mat4,
    wrist: Vec3,
    model: Model,
}

impl Hand {
    pub(super) fn cup(mut edge: Vec<Vec3>, fit: Mat4, grasp: Grasp, rest: Vec3) -> Self {
        if edge.is_empty() {
            return Self {
                grasp,
                local: Mat4::IDENTITY,
                wrist: glove::WRIST,
                model: glove::grasp(0.018),
            };
        }
        let frame = grasp.frame();
        let map = frame.transpose() * fit;
        for p in &mut edge {
            *p = map.transform_point3(*p);
        }
        // Project a horizontal cut onto the actual plane of the knuckles.
        let lo = edge.iter().map(|p| p.z).fold(f32::INFINITY, f32::min);
        let hi = edge.iter().map(|p| p.z).fold(f32::NEG_INFINITY, f32::max);
        for p in &mut edge {
            p.z = (lo + hi) * 0.5;
        }
        let post = matches!(grasp, Grasp::Post { .. });
        let (seat, curl, thumb_span, at) = contour(&edge, post);
        let mut m = Form::default();
        let wrist = match grasp {
            Grasp::Post { gap, .. } => {
                // Cock the wrist outward when the stock crowds the heel.
                let free = super::ease(0.052, 0.106, gap);
                vec3(34., -49., 38.).lerp(vec3(56., -19., 26.), free)
            }
            _ => vec3(54., -15., 54.),
        };
        let local = frame * Mat4::from_translation(seat);
        let joint = local.transform_point3(wrist * 0.001) + rest;
        let forearm = local
            .inverse()
            .transform_vector3(grasp.arm(joint).0 - joint)
            .normalize();
        let tuck = |point: Vec3, thickness: f32| {
            let along = (point - wrist).dot(forearm);
            let axis = wrist + along * forearm;
            let opening = 24. - thickness + (-along - 11.).max(0.) * 1.40;
            axis + (point - axis).clamp_length_max(opening)
        };
        // Continuous leather from the heel through the metacarpals. The
        // transverse section turns down into the row of flexed knuckles.
        let stations = [
            (wrist + forearm * 12., 0.78, 0.00, 18., 15.),
            (wrist, 0.78, 0.00, 27., 21.),
            (wrist.lerp(vec3(42., -2., 18.), 0.45), 0.60, 0.04, 31., 24.),
            (wrist.lerp(vec3(35., -1., 15.), 0.77), 0.47, 0.13, 36., 27.),
            (vec3(32., 0., 15.), 0.36, 0.24, 39., 28.),
            (vec3(24., 0., 8.), 0.25, 0.39, 41., 26.),
            (vec3(17., -2., 4.), 0.17, 0.65, 42., 23.),
            (vec3(12., -8., 1.), 0.09, 1.01, 41., 19.),
            (vec3(10., -14., 0.), 0.05, 1.31, 40., 15.),
            (at(21., 0., 11.), 0.00, 1.55, 39., 10.8),
            (at(26., 0., 10.), 0.00, 1.69, 36., 8.),
            (at(29., 0., 10.), 0.00, 1.71, 30., 2.),
        ];
        let across = forearm.cross(Vec3::Y).normalize_or(Vec3::Z);
        let dorsal = across.cross(forearm);
        let palm = |i: usize, a: f32| {
            let (p, turn, bend, w, h): (Vec3, f32, f32, f32, f32) = stations[i];
            let width = vec3(-turn.sin(), 0., turn.cos());
            let high = vec3(
                -bend.sin() * turn.cos(),
                bend.cos(),
                -bend.sin() * turn.sin(),
            );
            let u = (i as f32 * 0.25).clamp(0., 1.);
            let width = across.lerp(width, u).normalize_or(width);
            let high = dorsal.lerp(high, u).normalize_or(high);
            let vertex = p + width * (w * a.cos()) + high * (h * a.sin());
            let v = if i < 6 { tuck(vertex, 0.) } else { vertex };
            if i < 9 { v.with_x(v.x.max(0.65)) } else { v }
        };
        m.rings(HIDE, 32, stations.len(), palm);
        for j in 0..4 {
            let z = [-30., -9.8, 10.9, 30.][j];
            let size = [10., 10.3, 9.85, 8.9][j];
            let extent = [80., 84., 78., 64.][j] * curl;
            let shape = [
                (0., 0.87),
                (0.12, 1.08),
                (0.23, 1.),
                (0.37, 0.92),
                (0.45, 1.03),
                (0.52, 0.96),
                (0.65, 0.86),
                (0.72, 0.91),
                (0.79, 0.86),
                (0.9, 0.8),
                (0.96, 0.61),
                (0.99, 0.36),
                (1., 0.06),
            ];
            let clearance = |r: f32| (r * size).max(size * 0.8) + 0.65;
            let finger = shape.map(|(t, r)| {
                let h = r * size;
                (at(14. + extent * t, z * (1. - 0.012 * t), clearance(r)), h)
            });
            m.tube(HIDE, 14, finger.len(), |k| finger[k]);
            let seam = shape.map(|(t, r)| {
                let h = r * size;
                at(
                    14. + extent * t,
                    z * (1. - 0.012 * t) + h * 0.86,
                    clearance(r) + h * 0.48,
                )
            });
            m.line(CREASE, 0.63, &seam[1..12]);
            for k in [5, 8] {
                let (t, r) = shape[k];
                let h = r * size;
                let fold: [Vec3; 7] = std::array::from_fn(|j| {
                    let theta = (j as f32 - 3.) * 0.35;
                    at(
                        14. + extent * t + theta * theta * 1.5,
                        z * (1. - 0.012 * t) + h * theta.sin(),
                        clearance(r) + h * theta.cos() - 0.1,
                    )
                });
                m.line(CREASE, 0.44, &fold);
            }
        }
        // The thumb on a post opposes the fingers across the near side.
        // On a horizontal shaft it rests farther forward along the rail.
        let mut thumb = if post {
            [
                (vec3(27., -17., 20.), 15.),
                (vec3(27., 0., 15.), 20.),
                (at(-thumb_span * 0.22, 3., 23.), 21.),
                (at(-thumb_span * 0.39, -3., 20.5), 19.),
                (at(-thumb_span * 0.52, -10., 17.4), 16.),
                (at(-thumb_span * 0.64, -16., 14.9), 13.8),
                (at(-thumb_span * 0.74, -20., 14.8), 13.9),
                (at(-thumb_span * 0.82, -22., 13.6), 12.5),
                (at(-thumb_span * 0.90, -23., 12.4), 11.4),
                (at(-thumb_span * 0.96, -23., 12.1), 9.4),
                (at(-thumb_span * 0.99, -22., 11.9), 5.5),
                (at(-thumb_span, -21., 11.7), 0.25),
            ]
        } else {
            [
                (wrist + vec3(-4., 4., -8.), 13.),
                (vec3(39., 8., 21.), 18.),
                (vec3(29., 15., 9.), 19.),
                (vec3(22., 21., -2.), 17.),
                (at(-28., -12., 16.), 14.8),
                (at(-35., -21., 13.4), 12.5),
                (at(-42., -30., 13.7), 12.9),
                (at(-47., -39., 12.3), 11.4),
                (at(-49., -46., 11.4), 10.5),
                (at(-50., -51., 11.), 8.7),
                (at(-50., -54., 10.8), 5.3),
                (at(-50., -56., 10.8), 0.2),
            ]
        };
        if !post {
            for (p, r) in &mut thumb[..2] {
                *p = tuck(*p, *r);
                p.x = p.x.max(*r + 1.);
            }
        }
        m.tube(HIDE, 20, thumb.len(), |i| thumb[i]);
        for i in [5, 7] {
            let (p, r) = thumb[i];
            let axis = (thumb[i + 1].0 - thumb[i - 1].0).normalize();
            let across = axis
                .cross(Vec3::X)
                .normalize_or(axis.any_orthonormal_vector());
            let n = across.cross(axis);
            let crease: [Vec3; 8] = std::array::from_fn(|j| {
                let t = (j as f32 - 3.5) * 0.25;
                p + (n * t.cos() + across * t.sin()) * (r - 0.05) + axis * (t * t * 1.5)
            });
            m.line(CREASE, 0.34, &crease);
        }
        let gusset: [Vec3; 9] = std::array::from_fn(|i| {
            let (p, r) = thumb[i + 1];
            let axis = (thumb[i + 2].0 - thumb[i].0).normalize();
            let outward = if post {
                vec3(0.76, 0.55, -0.39)
            } else {
                vec3(1., -0.43, 0.22)
            };
            p + (outward - axis * axis.dot(outward)).normalize_or(axis.any_orthonormal_vector()) * r
        });
        m.line(WELT, 0.85, &gusset);
        for (i, p) in gusset.windows(2).enumerate() {
            let lift = (p[0] - thumb[i + 1].0).normalize() * 0.95;
            m.line(
                THREAD,
                0.44,
                &[p[0].lerp(p[1], 0.19) + lift, p[0].lerp(p[1], 0.8) + lift],
            );
        }
        for j in 0..3 {
            let line: [Vec3; 7] = std::array::from_fn(|i| {
                palm(i + 1, 0.90 + (j as f32 - 1.) * (0.25 + 0.025 * i as f32))
            });
            m.line(WELT, 0.82, &line);
            m.line(THREAD, 0.42, &line.map(|p| p + vec3(0.0, 0.7, 0.7)));
        }
        Self {
            grasp,
            local,
            wrist: wrist * 0.001,
            model: m.finish(),
        }
    }

    pub(super) fn draw(&self, batch: &mut Batch, lens: Mat4, pose: Mat4) {
        let hand = pose * self.local;
        self.model.draw(batch, lens * hand);
        let wrist = hand.transform_point3(self.wrist);
        let (elbow, shoulder) = self.grasp.arm(wrist);
        let z = (elbow - wrist).normalize();
        let up = Vec3::Z + 0.24 * hand.transform_vector3(Vec3::Y);
        let x = up.cross(z).normalize_or(z.any_orthonormal_vector());
        let y = z.cross(x);
        let arm = Mat4::from_cols(x.extend(0.), y.extend(0.), z.extend(0.), wrist.extend(1.));
        SLEEVE.with(|m| m.draw(batch, lens * arm));
        let turn = Quat::from_rotation_arc(Vec3::Z, (shoulder - elbow).normalize());
        UPPER.with(|m| m.draw(batch, lens * Mat4::from_rotation_translation(turn, elbow)));
    }
}

// The returned sampler takes distance around the grip, position along the
// shaft and clearance from its surface in millimetres.
fn contour(points: &[Vec3], post: bool) -> (Vec3, f32, f32, impl Fn(f32, f32, f32) -> Vec3) {
    // Follow the convex envelope like rolling a fingertip around the
    // section. Walk by arc length so the same fingers fit a flat or a rod.
    let mut arc = Vec::with_capacity(73);
    let mut length = 0.;
    let mut origin = 0.;
    let mut seat = Vec3::ZERO;
    for i in -24..=48 {
        let angle = i as f32 * PI / 24.;
        let outward = vec3(angle.cos(), -angle.sin(), 0.);
        let p = *points
            .iter()
            .max_by(|a, b| a.dot(outward).total_cmp(&b.dot(outward)))
            .unwrap();
        let centre = p * 1000. + outward * 10.;
        if let Some(&(_, prev, _)) = arc.last() {
            length += centre.distance(prev);
        }
        if i == 0 {
            seat = p;
            origin = length;
        }
        arc.push((length, centre, outward));
    }
    // On very thin wires stop the curl before the fingers return to the palm.
    let circumference = length - origin;
    let curl = ((circumference * if post { 0.59 } else { 0.74 } - 14.) / 84.).clamp(0.32, 1.);
    let thumb_span = (circumference * 0.37).clamp(34., 91.);
    let at = move |s: f32, z: f32, h: f32| {
        let distance = (s + origin).clamp(0., length);
        let i = arc
            .partition_point(|&(v, _, _)| v < distance)
            .clamp(1, arc.len() - 1);
        let (a, p, u) = arc[i - 1];
        let (b, q, v) = arc[i];
        let t = (distance - a) / (b - a).max(0.001);
        (p.lerp(q, t) - seat * 1000. + u.lerp(v, t) * (h - 10.)).with_z(z)
    };

    (seat, curl, thumb_span, at)
}

fn sleeve() -> Model {
    let mut m = Form::default();
    let band = |m: &mut Form, finish, profile: &[(f32, f32, f32)]| {
        m.rings(finish, 36, profile.len(), |i, a| {
            let (z, w, h) = profile[i];
            vec3(a.cos() * w, a.sin() * h, z + 3. * a.cos())
        });
    };
    band(
        &mut m,
        WELT,
        &[
            (-13., 21., 18.),
            (-10., 31., 27.),
            (-8., 33., 28.),
            (3., 33., 28.),
            (8., 29., 26.),
        ],
    );
    band(
        &mut m,
        THREAD,
        &[(-8., 32., 27.), (-6., 33.7, 28.7), (-5., 33., 28.)],
    );
    band(
        &mut m,
        SHIRT,
        &[
            (2., 29., 25.),
            (2., 36., 32.),
            (4., 37., 33.),
            (9., 37., 33.),
            (24., 38., 34.),
            (32., 38., 35.),
        ],
    );
    band(
        &mut m,
        IVORY,
        &[(4., 36., 32.), (5., 37.7, 33.7), (6., 37., 33.)],
    );
    let pin = vec3(1., 33., 17.);
    let n = vec3(0.03, 0.98, 0.06).normalize();
    m.collar(GOLD, pin, n, 7.7, 3.1);
    m.collar(DARK, pin + 2. * n, n, 6.3, 1.4);
    m.collar(JADE, pin + 3. * n, n, 4.6, 1.65);
    let cut = |z: f32, a: f32| {
        // Bias folds across the inside of the arm. The far outside is taut.
        let t = (z - 31.).max(0.);
        let crease = |c: f32, w: f32| (-((t - c) / w).powi(2)).exp();
        let cross = a.cos();
        let fold = 2.7 * crease(57. + 21. * cross, 12.) - 1.9 * crease(73. + 17. * cross, 8.)
            + 4.6 * crease(121. - 29. * cross, 15.)
            - 2.9 * crease(141. - 25. * cross, 10.)
            + 5.7 * crease(180. + 31. * (a - 0.65).cos(), 14.)
            - 4.1 * crease(201. + 23. * cross, 10.)
            + 5.5 * crease(226. - 32. * cross, 15.);
        let r = 39.9
            + 0.089 * t.min(248.)
            + fold * (0.60 + 0.39 * a.sin())
            + (a * 5. + t * 0.019).sin() * 1.36;
        let bow = (t / 265. * PI).sin() * 4.5;
        vec3(
            (r + 1.) * a.cos() + bow,
            (r - 1.) * a.sin() + bow,
            z + 3. * a.cos(),
        )
    };
    band(
        &mut m,
        SEAM,
        &[
            (28., 36., 31.),
            (28., 41., 38.),
            (30., 42., 39.),
            (35., 42., 39.),
        ],
    );
    let cloth = |i: usize, a: f32| {
        let p = cut(31. + i as f32 * 6., a);
        let cap = ((p.z - 296.) / 59.).clamp(0., 1.);
        (p * (1. - cap * cap).max(0.0001).sqrt()).with_z(p.z)
    };
    m.rings(COAT, 32, 56, cloth);
    let seam = |a: f32| -> [Vec3; 45] { std::array::from_fn(|i| cloth(i, a)) };
    m.line(SEAM, 0.87, &seam(1.83));
    m.line(COAT, 1.29, &seam(1.89));
    for i in 0..3 {
        let a: f32 = 2.11;
        let pos = cut(50. + i as f32 * 19., a);
        let axis = vec3(a.cos(), a.sin(), 0.);
        m.collar(DARK, pos + axis, axis, 6.9, 3.2);
        m.collar(BRASS, pos + 2.7 * axis, axis, 5.4, 0.9);
        m.collar(SEAM, pos + 3.2 * axis, axis, 4.5, 0.8);
    }
    m.finish()
}

// Overlapping rounded cloth at the fold hides the joint as the elbow closes.
fn upper() -> Model {
    let mut m = Form::default();
    let profile = [
        (-56., 0.1),
        (-53., 19.),
        (-44., 35.),
        (-30., 49.),
        (-14., 57.),
        (4., 60.),
        (28., 62.),
        (43., 64.),
        (50., 61.),
        (62., 66.),
        (79., 63.),
        (145., 69.),
        (218., 76.),
        (272., 77.),
        (305., 70.),
        (330., 54.),
        (350., 33.),
        (357., 0.1),
    ];
    m.rings(COAT, 24, profile.len(), |i, a| {
        let (z, r) = profile[i];
        let fold = (a * 4. + z * 0.031).sin() * 0.026;
        vec3(
            a.cos() * r * (1. + fold),
            a.sin() * r * (0.99 + fold),
            z + (a + 0.35).cos() * r * 0.22,
        )
    });
    m.finish()
}
