//! Sculpted keepsakes for the chapel, recital, orchard, and board dreams.
use crate::geometry::{Batch, Paint, Shape, transform};
use crate::memory::Hall;
use Shape::*;
use glam::{Mat4, Quat, Vec3, vec3};
use std::f32::consts::{PI, TAU};

const GOLD: Paint = Paint::new(0xe2b45d, 0.19, 0.92, 0., 0.);
const ONYX: Paint = Paint::new(0x151822, 0.18, 0.16, 0., 0.);
const IVORY: Paint = Paint::new(0xf5e8cf, 0.28, 0.05, 0., 0.);
const SAPPHIRE: Paint = Paint::new(0x1844ba, 0.08, 0.36, 0., 0.);
const DIAMOND: Paint = Paint::new(0xebf5ff, 0.05, 0.30, 0.22, 0.);
const TEAL: Paint = Paint::new(0x289eb5, 0.15, 0.74, 0., 0.);

pub(super) fn draw(hall: Hall, b: &mut Batch, center: Vec3, t: f32, enamel: Paint, rim: Paint) {
    match hall {
        Hall::Chapel => chapel(b, center, t, enamel, rim),
        Hall::Recital => recital(b, center, t, enamel, rim),
        Hall::Orchard => orchard(b, center, t, enamel, rim),
        Hall::Board => board(b, center, t, enamel, rim),
        _ => unreachable!("jewel keepsake only handles chapel, recital, orchard, and board"),
    }
}

struct Pen<'a>(&'a mut Batch, Mat4);
impl<'a> Pen<'a> {
    fn new(b: &'a mut Batch, y: f32, x: f32, z: f32, p: Vec3) -> Self {
        let q = Quat::from_rotation_y(y) * Quat::from_rotation_x(x) * Quat::from_rotation_z(z);
        Self(b, Mat4::from_rotation_translation(q, p))
    }
    fn sub(&mut self, y: f32, x: f32, p: [f32; 3]) -> Pen<'_> {
        let q = Quat::from_rotation_y(y) * Quat::from_rotation_x(x);
        Pen(self.0, self.1 * transform(p.into(), Vec3::ONE, q))
    }
    fn z(&mut self, s: Shape, p: [f32; 3], k: [f32; 3], a: f32, c: Paint) {
        let q = Quat::from_rotation_z(a);
        self.0.put(s, self.1 * transform(p.into(), k.into(), q), c);
    }
    fn at(&mut self, s: Shape, p: [f32; 3], k: [f32; 3], c: Paint) {
        self.z(s, p, k, 0., c);
    }
    fn seg(&mut self, a: Vec3, c: Vec3, r: [f32; 2], pt: Paint) {
        let v = c - a;
        let (len, y) = (v.length(), v.normalize_or_zero());
        let ax = if y.z.abs() < 0.99 { Vec3::Z } else { Vec3::X };
        let (x, mid) = (y.cross(ax).normalize_or_zero(), (a + c) * 0.5);
        let (cx, cy) = ((x * r[0]).extend(0.), (y * len).extend(0.));
        let cz = (x.cross(y) * r[1]).extend(0.);
        let m = Mat4::from_cols(cx, cy, cz, mid.extend(1.));
        self.0.put(Cylinder, self.1 * m, pt);
    }
    fn ring(&mut self, rad: f32, r: [f32; 2]) {
        let half = (rad + r[0]) * (PI / 20.).tan();
        for i in 0..20 {
            let (s, c) = ((i as f32 + 0.5) * TAU / 20.).sin_cos();
            let (m, d) = (vec3(c, s, 0.) * rad, vec3(-s, c, 0.) * half);
            self.seg(m - d, m + d, r, GOLD);
        }
    }
}

fn chapel(b: &mut Batch, center: Vec3, t: f32, enamel: Paint, rim: Paint) {
    let mut root = Pen::new(b, 0.3 * (t * 0.82).sin(), 0.26, -0.1, center);
    let mut a = root.sub(0., 0., [-0.064, 0.004, 0.]);
    a.ring(0.114, [0.009, 0.015]);
    for s in [-1., 1.] {
        let (sn, cs) = (s * 0.31_f32).sin_cos();
        let (p0, p1) = ([sn * 0.125, cs * 0.125, 0.], [sn * 0.135, cs * 0.135, 0.]);
        a.z(Cylinder, p0, [0.013, 0.01, 0.013], -s * 0.31, GOLD);
        a.z(Gem, p1, [0.013, 0.014, 0.013], -s * 0.31, DIAMOND);
    }
    a.at(Cylinder, [0., 0.133, 0.], [0.019, 0.018, 0.018], ONYX);
    a.at(Ferrule, [0., 0.132, 0.], [0.017, 0.024, 0.016], GOLD);
    let mut sg = a.sub(0.39, 0., [0., 0.151, 0.]);
    sg.at(Gem, [0.; 3], [0.027, 0.025, 0.024], SAPPHIRE);
    a.at(Gem, [0., 0.132, 0.], [0.011, 0.011, 0.028], enamel);
    for (x, z) in [(1., 1.), (-1., 1.), (-1., -1.), (1., -1.)] {
        let p0 = vec3(x * 0.0156, 0.124, z * 0.0141);
        let p1 = vec3(x * 0.0177, 0.165, z * 0.0163);
        a.seg(p0, p1, [0.0032; 2], GOLD);
        a.at(Sphere, [p1.x, 0.167, p1.z], [0.0046; 3], rim);
    }
    let mut rb = root.sub(0., -0.92, [0.064, -0.008, 0.]);
    rb.ring(0.108, [0.0085, 0.0155]);
    for k in 0..4 {
        let a0 = k as f32 * PI * 0.5 + 0.2;
        let ((s0, c0), (s1, c1)) = (a0.sin_cos(), (a0 + PI * 0.25).sin_cos());
        let (p0, p1) = ([c0 * 0.108, s0 * 0.108, 0.], [c1 * 0.118, s1 * 0.118, 0.]);
        rb.z(Cylinder, p0, [0.01, 0.006, 0.0175], a0, ONYX);
        rb.at(Sphere, [p0[0], p0[1], 0.018], [0.0042; 3], rim);
        let st = if k % 2 == 1 { enamel } else { DIAMOND };
        rb.z(Gem, p1, [0.009, 0.009, 0.011], a0 + PI * 0.25, st);
    }
}

fn recital(b: &mut Batch, center: Vec3, t: f32, enamel: Paint, rim: Paint) {
    let (yaw, pitch) = (0.3 * (t * 0.78).sin(), 0.06 * (t * 1.1).cos());
    let mut p = Pen::new(b, yaw, pitch, 0., center);
    p.at(Sphere, [0., -0.13, 0.], [0.112, 0.066, 0.036], GOLD);
    p.at(Sphere, [0., -0.13, 0.], [0.082, 0.046, 0.043], ONYX);
    p.at(Gem, [0., -0.13, 0.], [0.019, 0.019, 0.049], enamel);
    p.at(Block, [0., -0.097, 0.], [0.126, 0.011, 0.078], IVORY);
    p.at(Ferrule, [0., -0.199, 0.], [0.015, 0.02, 0.015], GOLD);
    p.at(Sphere, [0., -0.211, 0.], [0.0085; 3], rim);
    p.at(Gem, [0., 0.175, 0.], [0.015, 0.022, 0.013], enamel);
    let (xl, xr) = (vec3(-0.146, 0.149, 0.), vec3(0.146, 0.149, 0.));
    p.seg(xl, xr, [0.0105; 2], GOLD);
    for s in [-1., 1.] {
        let pt = |k: f32| {
            let (u, w) = (k / 8., (k - 8.) / 3.);
            let (sw, sp) = ((u * PI).sin(), (w * PI).sin());
            let (x, y, z) = if k <= 8. {
                (0.092 + 0.032 * u + 0.068 * sw, -0.1 + 0.249 * u, 0.008 * sw)
            } else {
                (0.124 + 0.048 * w, 0.149 + 0.047 * sp + 0.025 * w, 0.002)
            };
            vec3(s * x, y, z)
        };
        for i in 0..11 {
            let f = i as f32;
            let (a, c) = (pt((f - 0.12).max(0.)), pt((f + 1.12).min(11.)));
            p.seg(a, c, [0.0155 - 0.0008 * f; 2], GOLD);
        }
        let fp = [s * 0.124, 0.149, 0.];
        p.z(Ferrule, fp, [0.01, 0.016, 0.01], s * 0.35, ONYX);
        p.at(Sphere, [s * 0.156, 0.178, 0.002], [0.0105; 3], rim);
    }
    for i in 0..7 {
        let (f, x) = (i as f32, (i as f32 - 3.) * 0.023);
        let vib = (t * (18. + f * 3.3)).sin() * (0.5 + 0.5 * (t * 1.45 - f * 0.72).sin()).powi(2);
        let mid = vec3(x + 0.006 * vib, 0.027, 0.0045 * vib);
        p.seg(vec3(x, -0.095, 0.), mid, [0.0026; 2], rim);
        p.seg(mid, vec3(x, 0.149, 0.), [0.0026; 2], rim);
        p.at(Cylinder, [x, 0.163, 0.], [0.0038, 0.02, 0.0038], IVORY);
    }
}

fn orchard(b: &mut Batch, center: Vec3, t: f32, enamel: Paint, rim: Paint) {
    let beat = t * 2.85;
    let (ff, fh) = (0.28 + 0.38 * beat.sin(), 0.28 + 0.38 * (beat - 0.32).sin());
    let org = center - Vec3::Y * (0.014 * beat.sin());
    let mut p = Pen::new(b, 0.26 * (t * 0.76).sin(), -0.22, 0., org);
    p.at(Sphere, [0., 0.072, 0.004], [0.015, 0.014, 0.014], ONYX);
    p.at(Sphere, [0., 0.032, 0.], [0.02, 0.036, 0.019], ONYX);
    p.at(Sphere, [0., 0.057, 0.002], [0.016, 0.007, 0.016], GOLD);
    for k in 0..3 {
        let (f, r) = (k as f32, 0.016 - k as f32 * 0.0025);
        let (y, z) = (-0.014 - f * 0.026, -0.004 - f * 0.0045);
        p.at(Sphere, [0., y, z], [r, 0.019, r * 0.95], ONYX);
        let gp = [0., y - 0.013, z - 0.002];
        p.at(Sphere, gp, [r * 1.06, 0.0045, r * 1.02], GOLD);
    }
    p.at(Sphere, [0., -0.092, -0.0175], [0.0085, 0.019, 0.008], ONYX);
    let (rv, rh) = ([0.0026, 0.0108], [0.0024, 0.0092]);
    for s in [-1., 1.] {
        let v = |x, y| vec3(s * x, y, 0.);
        let (a0, a1) = (vec3(s * 0.006, 0.083, 0.006), vec3(s * 0.024, 0.132, 0.024));
        let a2 = vec3(s * 0.052, 0.166, 0.036);
        p.at(Sphere, [s * 0.011, 0.076, 0.01], [0.0052; 3], rim);
        p.seg(a0, a1, [0.0024; 2], GOLD);
        p.seg(a1, a2, [0.0018; 2], GOLD);
        p.at(Sphere, a2.into(), [0.006; 3], rim);
        let mut fw = p.sub(-s * ff, 0., [s * 0.015, 0.034, 0.004]);
        for (sh, x, y, k, a, pt) in [
            (Sphere, 0.114, 0.056, [0.128, 0.066, 0.0055], 0.44, ONYX),
            (Sphere, 0.172, 0.094, [0.068, 0.042, 0.0046], 0.25, ONYX),
            (Gem, 0.108, 0.06, [0.092, 0.043, 0.0076], 0.42, enamel),
            (Gem, 0.084, 0.03, [0.064, 0.03, 0.0094], 0.28, TEAL),
            (Sphere, 0.208, 0.106, [0.012, 0.009, 0.0085], 0., rim),
        ] {
            fw.z(sh, [s * x, y, 0.], k, s * a, pt);
        }
        fw.seg(v(0., 0.01), v(0.114, 0.104), [0.0055; 2], GOLD);
        fw.seg(v(0.114, 0.104), v(0.224, 0.126), [0.0036; 2], GOLD);
        fw.seg(v(0.006, 0.006), v(0.168, 0.076), rv, GOLD);
        fw.seg(v(0.006, 0.002), v(0.162, 0.03), rv, GOLD);
        let mut hw = p.sub(-s * fh, 0., [s * 0.013, -0.004, -0.003]);
        for (sh, x, y, k, a, pt) in [
            (Sphere, 0.084, -0.074, [0.09, 0.058, 0.0055], -0.52, ONYX),
            (Sphere, 0.104, -0.144, [0.014, 0.042, 0.0045], 0.3, ONYX),
            (Gem, 0.078, -0.068, [0.06, 0.039, 0.0078], -0.48, TEAL),
            (Sphere, 0.116, -0.182, [0.0065; 3], 0., GOLD),
            (Gem, 0.094, -0.09, [0.021, 0.021, 0.0098], 0., enamel),
            (Sphere, 0.094, -0.09, [0.0085, 0.0085, 0.0116], 0., rim),
        ] {
            hw.z(sh, [s * x, y, 0.], k, s * a, pt);
        }
        hw.seg(v(0.006, -0.006), v(0.114, -0.058), rh, GOLD);
        hw.seg(v(0.006, -0.012), v(0.072, -0.108), rh, GOLD);
    }
}

fn board(b: &mut Batch, center: Vec3, t: f32, enamel: Paint, rim: Paint) {
    let (yaw, roll) = (0.34 * (t * 0.74).sin(), 0.07 * (t * 0.95).cos());
    let mut p = Pen::new(b, yaw, 0.08, roll, center);
    for (sh, y, r, h, pt) in [
        (Cylinder, -0.194, 0.106, 0.024, ONYX),
        (Sphere, -0.175, 0.1, 0.014, IVORY),
        (Cone, -0.128, 0.092, 0.088, ONYX),
        (Sphere, -0.144, 0.07, 0.009, GOLD),
        (Cone, -0.044, 0.056, 0.15, ONYX),
        (Cylinder, -0.012, 0.03, 0.098, ONYX),
        (Ferrule, -0.032, 0.026, 0.056, IVORY),
        (Sphere, 0.046, 0.07, 0.014, IVORY),
        (Sphere, 0.118, 0.074, 0.0095, GOLD),
        (Sphere, 0.122, 0.062, 0.024, IVORY),
        (Sphere, 0.148, 0.016, 0.013, GOLD),
    ] {
        p.at(sh, [0., y, 0.], [r, h, r], pt);
    }
    p.z(Cone, [0., 0.05, 0.], [0.07, 0.136, 0.07], PI, ONYX);
    for i in 0..8 {
        let (s, c) = (i as f32 * TAU / 8.).sin_cos();
        let r = |d, y| vec3(c * d, y, s * d);
        p.seg(r(0.045, 0.062), r(0.07, 0.118), [0.0042; 2], GOLD);
        let (bp, jp) = (r(0.066, 0.13).into(), r(0.075, 0.118).into());
        p.at(Cylinder, bp, [0.0095, 0.015, 0.0095], IVORY);
        let j = if i % 2 == 0 { enamel } else { rim };
        p.at(Gem, jp, [0.0085, 0.0095, 0.0085], j);
    }
    p.at(Block, [0., 0.186, 0.], [0.014, 0.052, 0.014], IVORY);
    p.at(Block, [0., 0.19, 0.], [0.052, 0.014, 0.012], IVORY);
    p.at(Block, [0., 0.212, 0.], [0.02, 0.007, 0.016], GOLD);
    p.at(Block, [-0.027, 0.19, 0.], [0.007, 0.02, 0.016], GOLD);
    p.at(Block, [0.027, 0.19, 0.], [0.007, 0.02, 0.016], GOLD);
    p.at(Gem, [0., 0.19, 0.], [0.01, 0.01, 0.011], enamel);
}
