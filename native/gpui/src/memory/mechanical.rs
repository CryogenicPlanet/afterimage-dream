use crate::geometry::{Batch, Paint, Shape};
use crate::memory::Hall;
use Shape::{Block, Cone, Cylinder, Ferrule, Gem, Roof, Sphere};
use glam::{Mat4, Quat, Vec3, vec3};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

const DARK: Paint = Paint::new(0x1b1d26, 0.30, 0.32, 0., 0.);
const BRASS: Paint = Paint::new(0x704c2f, 0.34, 0.78, 0., 0.);
const STEEL: Paint = Paint::new(0xcbd3dc, 0.16, 0.90, 0., 0.);
const IVORY: Paint = Paint::new(0xf7ead6, 0.36, 0.04, 0., 0.);
const WOOD: Paint = Paint::new(0x5c291d, 0.34, 0.06, 0., 2.);
const GLASS: Paint = Paint([0.72, 0.86, 0.92, 0.30], [0.08, 0.30, 0., 0.]);

pub(super) fn draw(hall: Hall, b: &mut Batch, center: Vec3, t: f32, enamel: Paint, rim: Paint) {
    let (s, c) = (|k: f32| (t * k).sin(), |k: f32| (t * k).cos());
    let qm = (((t / 8.).rem_euclid(1.) - 0.8) / 0.2).clamp(0., 1.);
    let e = match hall {
        Hall::Tracks => [c(0.55) * 0.07, s(0.85) * 0.38, s(1.15) * 0.06],
        Hall::Gallery => [s(0.55) * 0.07, s(0.8) * 0.42, c(0.65) * 0.04],
        Hall::Meridian => [0.09, t * 0.55, PI * qm * qm * (3. - 2. * qm)],
        Hall::MotorCourt => [-0.14, s(0.85) * 0.4, s(0.95) * 0.48 + s(1.9) * 0.1],
        Hall::Chapel | Hall::Recital | Hall::Orchard | Hall::Board => unreachable!(),
    };
    let q = Quat::from_rotation_y(e[1]) * Quat::from_rotation_x(e[0]) * Quat::from_rotation_z(e[2]);
    let mut g = Rig(b, Mat4::from_rotation_translation(q, center));
    match hall {
        Hall::Tracks => watch(&mut g, t, enamel, rim),
        Hall::Gallery => camera(&mut g, t, enamel, rim),
        Hall::Meridian => hourglass(&mut g, t, enamel, rim),
        Hall::MotorCourt => wheel(&mut g, enamel, rim),
        _ => unreachable!(),
    }
}

struct Rig<'a>(&'a mut Batch, Mat4);
impl Rig<'_> {
    fn p(&mut self, s: Shape, p: Vec3, sc: [f32; 3], q: Quat, m: Paint) {
        let x = self.1 * Mat4::from_scale_rotation_translation(sc.into(), q, p);
        self.0.put(s, x, m);
    }
    fn a(&mut self, s: Shape, p: [f32; 3], sc: [f32; 3], m: Paint) {
        self.p(s, p.into(), sc, Quat::IDENTITY, m);
    }
    fn z(&mut self, p: [f32; 3], r: f32, h: f32, m: Paint) {
        let q = Quat::from_rotation_x(FRAC_PI_2);
        self.p(Cylinder, p.into(), [r, h, r], q, m);
    }
    fn r(&mut self, a: Vec3, c: Vec3, rad: f32, pad: f32, m: Paint) {
        let (v, len) = (c - a, (c - a).length());
        if len > 1e-6 {
            let q = Quat::from_rotation_arc(Vec3::Y, v / len);
            self.p(Cylinder, (a + c) * 0.5, [rad, len + pad, rad], q, m);
        }
    }
    fn arc(&mut self, yz: [f32; 2], rt: [f32; 2], a: [f32; 2], n: usize, m: Paint) {
        let (o, da) = (vec3(0., yz[0], yz[1]), a[1] / n as f32);
        let pad = rt[1] * (da * 0.5).tan() * 2.;
        let mut p0 = o + vec3(a[0].cos(), a[0].sin(), 0.) * rt[0];
        for i in 1..=n {
            let (s, c) = (a[0] + i as f32 * da).sin_cos();
            let p1 = o + vec3(c, s, 0.) * rt[0];
            self.r(p0, p1, rt[1], pad, m);
            p0 = p1;
        }
    }
}

fn watch(g: &mut Rig<'_>, t: f32, enamel: Paint, rim: Paint) {
    let y = -0.03;
    g.a(Sphere, [0., y, -0.016], [0.136, 0.136, 0.032], BRASS);
    g.a(Sphere, [0., y, 0.04], [0.01; 3], rim);
    g.a(Ferrule, [0., y + 0.15, 0.], [0.013, 0.024, 0.013], rim);
    g.a(Cylinder, [0., y + 0.174, 0.], [0.02, 0.016, 0.02], rim);
    g.a(Gem, [0., y + 0.186, 0.], [0.013, 0.008, 0.013], enamel);
    g.z([0., y, -0.046], 0.066, 0.008, enamel);
    g.z([0., y, 0.], 0.139, 0.034, BRASS);
    g.z([0., y, 0.02], 0.123, 0.006, IVORY);
    g.arc([y, 0.02], [0.137, 0.012], [0., TAU], 18, rim);
    g.arc([y + 0.186, 0.], [0.036, 0.0062], [-1.05, PI + 2.1], 12, rim);
    for i in 0..12 {
        let a = i as f32 * (TAU / 12.);
        let (s, c) = a.sin_cos();
        let p = vec3(s * 0.1, y + c * 0.1, 0.0255);
        let q = Quat::from_rotation_z(-a);
        let k = if i % 3 == 0 { 1. } else { 0.58 };
        let m = if i % 3 == 0 { enamel } else { DARK };
        g.p(Block, p, [0.009 * k, 0.021 * k, 0.003], q, m);
    }
    let tick = |u: f32| u.floor() + (u.rem_euclid(1.) * 6.).min(1.).powi(2);
    let (sw, ha) = (-(t * PI).sin() * 0.95, 0.72 + t * 0.07);
    let (ma, sa) = (2.15 + tick(t * 0.5) * 0.1, tick(t) * (TAU / 20.));
    for (a, cy, z, l, tl, w, m) in [
        (sw, y - 0.05, 0.0265, 0.022, 0.002, 0.0032, rim),
        (ha, y, 0.0305, 0.062, 0.01, 0.0075, DARK),
        (ma, y, 0.0345, 0.092, 0.014, 0.0052, DARK),
        (sa, y, 0.0385, 0.102, 0.024, 0.0028, enamel),
    ] {
        let q = Quat::from_rotation_z(-a);
        let p = vec3(0., cy, z) + q * vec3(0., (l - tl) * 0.5, 0.);
        g.p(Block, p, [w, l + tl, 0.0022], q, m);
    }
}

fn camera(g: &mut Rig<'_>, t: f32, enamel: Paint, rim: Paint) {
    let (bz, lx, ly) = (-0.015, 0.012, 0.02);
    for (y, h, d, m) in [(0.022, 0.122, 0.08, DARK), (0.1, 0.034, 0.082, STEEL)] {
        g.a(Block, [0., y, bz], [0.246, h, d], m);
        for sx in [-0.123, 0.123] {
            g.a(Cylinder, [sx, y, bz], [d * 0.495, h - 0.001, d * 0.495], m);
        }
    }
    g.a(Block, [0., -0.047, bz], [0.252, 0.016, 0.084], rim);
    g.a(Roof, [-0.012, 0.132, bz], [0.056, 0.022, 0.048], BRASS);
    g.a(Ferrule, [-0.112, 0.132, bz], [0.013, 0.024, 0.013], rim);
    g.a(Cylinder, [0.054, 0.129, -0.01], [0.021, 0.018, 0.021], rim);
    g.a(Cylinder, [0.11, 0.136, -0.01], [0.01, 0.024, 0.01], enamel);
    g.a(Sphere, [lx, ly, 0.122], [0.041, 0.041, 0.011], enamel);
    g.a(Sphere, [lx, ly, 0.127], [0.045, 0.045, 0.015], GLASS);
    g.z([lx, ly, 0.034], 0.061, 0.014, STEEL);
    g.z([lx, ly, 0.096], 0.055, 0.024, DARK);
    g.z([lx, ly, 0.117], 0.058, 0.018, rim);
    g.a(Block, [-0.082, 0.1, 0.03], [0.034, 0.016, 0.004], enamel);
    g.a(Block, [0.048, 0.1, 0.03], [0.022, 0.016, 0.004], IVORY);
    let rw = vec3(-0.112, 0.143, bz);
    let arm = Quat::from_rotation_y(t * 0.9) * vec3(0.026, 0.008, 0.);
    g.r(rw, rw + arm, 0.0035, 0., STEEL);
    g.a(Block, [0.134, 0.131, -0.028], [0.044, 0.005, 0.01], STEEL);
    let qx = Quat::from_rotation_x(FRAC_PI_2);
    g.p(Ferrule, vec3(lx, ly, 0.062), [0.037, 0.042, 0.037], qx, rim);
    let (cx, cz) = (-0.172, 0.024);
    g.a(Cylinder, [cx, -0.138, cz], [0.021, 0.056, 0.021], DARK);
    g.a(Cylinder, [cx, -0.108, cz], [0.023, 0.006, 0.023], rim);
    let mut p0 = vec3(-0.152, -0.138, cz);
    for i in 1..=8 {
        let (u, s) = (i as f32 / 8., (i as f32 * PI / 8.).sin());
        let z = cz + s * 0.028 + (t * 2.1 - u * 4.5).sin() * 0.01 * s;
        let p1 = vec3(-0.152 + u * 0.28, -0.138 - s * 0.024 + u * 0.086, z);
        let (v, mid) = (p1 - p0, (p0 + p1) * 0.5);
        let q = Quat::from_rotation_arc(Vec3::X, v.normalize());
        let len = v.length() * 1.08;
        g.p(Block, mid, [len, 0.048, 0.0032], q, DARK);
        if i % 2 == 0 {
            g.p(Block, mid, [len * 0.72, 0.03, 0.0055], q, enamel);
        }
        p0 = p1;
    }
}

fn hourglass(g: &mut Rig<'_>, t: f32, enamel: Paint, rim: Paint) {
    let u = (t / 8.).rem_euclid(1.);
    let (p, flow) = ((u / 0.8).clamp(0., 1.), ((0.8 - u) / 0.04).clamp(0., 1.));
    let fx = Quat::from_rotation_x(PI);
    for s in [-1., 1.] {
        g.a(Cylinder, [0., s * 0.168, 0.], [0.104, 0.014, 0.104], rim);
        g.a(Cylinder, [0., s * 0.155, 0.], [0.088, 0.012, 0.088], BRASS);
        g.a(Gem, [0., s * 0.184, 0.], [0.016, 0.012, 0.016], rim);
        g.a(Sphere, [0., s * 0.12, 0.], [0.066, 0.032, 0.066], GLASS);
        let rot = if s > 0. { fx } else { Quat::IDENTITY };
        let gp = vec3(0., s * 0.064, 0.);
        g.p(Cone, gp, [0.066, 0.108, 0.066], rot, GLASS);
    }
    let mut a = vec3(0.0608, 0., 0.0608);
    for i in 1..=4 {
        let (s, c) = (i as f32 * FRAC_PI_2 + PI * 0.25).sin_cos();
        let b = vec3(c * 0.086, 0., s * 0.086);
        g.a(Cylinder, a.to_array(), [0.0062, 0.308, 0.0062], rim);
        g.r(a, b, 0.0036, 0., BRASS);
        a = b;
    }
    g.a(Ferrule, [0.; 3], [0.013, 0.026, 0.013], rim);
    if p < 0.98 {
        let k = (1. - p).powf(0.55);
        let (h, r) = (0.02 + 0.094 * k, 0.013 + 0.039 * k);
        g.p(Cone, vec3(0., 0.012 + h * 0.5, 0.), [r, h, r], fx, enamel);
    }
    let hb = (p > 0.02) as u8 as f32 * (0.016 + 0.088 * p.powf(0.55));
    if hb > 0. {
        let r = 0.016 + 0.034 * p.powf(0.45);
        g.a(Cone, [0., -0.136 + hb * 0.5, 0.], [r, hb, r], enamel);
    }
    if flow > 0.05 {
        let yh = -0.136 + hb;
        g.r(Vec3::Y * 0.01, Vec3::Y * yh, 0.003 * flow, 0., enamel);
        for i in 0..6 {
            let y = 0.004 + (yh - 0.004) * (t * 2.5 + i as f32 / 6.).rem_euclid(1.).powi(2);
            g.a(Gem, [0., y, 0.], [0.0052 * flow; 3], enamel);
        }
    }
}

fn wheel(g: &mut Rig<'_>, enamel: Paint, rim: Paint) {
    let (rr, zr) = (0.188, 0.028);
    g.arc([0., zr], [rr, 0.017], [0., TAU], 24, WOOD);
    for i in 0..6 {
        let (s, c) = (i as f32 * (TAU / 6.) + 0.26).sin_cos();
        g.a(Sphere, [c * rr, s * rr, zr + 0.015], [0.0048; 3], rim);
        g.a(Sphere, [c * 0.057, s * 0.057, 0.002], [0.0035; 3], rim);
    }
    for ang in [-0.18_f32, PI + 0.18, -FRAC_PI_2] {
        let (s, c) = ang.sin_cos();
        let (dir, perp) = (vec3(c, s, 0.), vec3(-s, c, 0.));
        let a0 = dir * 0.054 - vec3(0., 0., 0.006);
        let a1 = dir * 0.18 + vec3(0., 0., zr);
        for d in [-0.012, 0.012] {
            g.r(a0 + perp * d, a1 + perp * d, 0.0072, 0., STEEL);
        }
        let (m, q) = (a0.lerp(a1, 0.56), Quat::from_rotation_z(ang));
        g.r(m - perp * 0.013, m + perp * 0.013, 0.005, 0., BRASS);
        g.p(Block, a1, [0.016, 0.036, 0.024], q, rim);
    }
    g.z([0., 0., -0.01], 0.062, 0.022, DARK);
    g.z([0., 0., 0.004], 0.053, 0.007, rim);
    g.a(Sphere, [0., 0., 0.005], [0.046, 0.046, 0.012], DARK);
    g.a(Gem, [0., 0., 0.0185], [0.016, 0.024, 0.006], enamel);
    let rx = Quat::from_rotation_x(-FRAC_PI_2);
    let rz = Quat::from_rotation_z(FRAC_PI_2);
    let (top, col) = (vec3(0., rr, zr), vec3(0., 0., -0.06));
    g.p(Cylinder, top, [0.0195, 0.022, 0.0195], rz, enamel);
    g.p(Cone, vec3(0., 0., -0.045), [0.056, 0.048, 0.056], rx, DARK);
    g.p(Ferrule, col, [0.017, 0.02, 0.017], rx, BRASS);
    for sx in [-1., 1.] {
        let p = vec3(sx * 0.026, 0.002, 0.0175);
        let q = Quat::from_rotation_z(sx * 0.14);
        g.p(Block, p, [0.022, 0.006, 0.004], q, rim);
    }
}
