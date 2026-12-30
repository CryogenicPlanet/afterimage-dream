//! Sculptural organ-pipe and curling piano-key shell for Nico's dream recital hall.
use super::*;

const EBONY: Paint = Paint::new(0x13151d, 0.16, 0.22, 0., 0.);
const WALNUT: Paint = Paint::new(0x3a201c, 0.36, 0.08, 0., 5.);
const CREAM: Paint = Paint::new(0xf3e4c8, 0.24, 0.04, 0., 0.);
const BRASS: Paint = Paint::new(0xdca856, 0.22, 0.88, 0., 0.);
const MOUTH: Paint = Paint::new(0x0b0c12, 0.42, 0.10, 0., 0.);

fn wave(s: f32, z: f32, t: f32) -> Vec3 {
    let zn = (z / 9.2).clamp(-1., 1.);
    let eye = (1. - zn * zn).max(0.).powf(0.75);
    let gap = 0.72 + 1.98 * eye;
    let rise = 3.6 + 1.7 * eye + 0.35 * (z * 0.42).sin();
    let (sin, cos) = (t * FRAC_PI_2).sin_cos();
    let w = ((t - 0.55) / 0.45).max(0.);
    let lip = w * w;
    let x = (gap + (6.38 - gap) * cos.max(0.).powf(1.35) - 0.52 * (w * PI).sin() + 0.32 * lip)
        .max(0.45);
    let y = 4.95 + rise * sin.max(0.).powf(0.85) - 1.02 * lip * (0.65 + 0.35 * eye);
    vec3(s * x, y, z)
}

fn beam(room: &mut Batch, a: Vec3, b: Vec3, w: f32, h: f32, paint: Paint) {
    let v = b - a;
    if v.length_squared() > 1e-8 {
        room.put(
            Shape::Block,
            transform(
                (a + b) * 0.5,
                vec3(w, v.length() + w * 0.35, h),
                Quat::from_rotation_arc(Vec3::Y, v.normalize()),
            ),
            paint,
        );
    }
}

fn key_seg(room: &mut Batch, a: Vec3, b: Vec3, thick: f32, width: f32, off: f32, p: Paint) {
    let v = b - a;
    let len = v.length();
    if len < 1e-4 {
        return;
    }
    let rot = Quat::from_rotation_z((-v.x).atan2(v.y));
    let normal = rot * Vec3::X;
    room.put(
        Shape::Block,
        transform(
            (a + b) * 0.5 + normal * off,
            vec3(thick, len + 0.03, width),
            rot,
        ),
        p,
    );
}

fn pipe(room: &mut Batch, base: Vec3, r: f32, foot: f32, top: f32, inward: Vec3, paint: Paint) {
    let mouth = base.y + foot;
    let body = (top - mouth).max(0.2);
    room.put(
        Shape::Cone,
        transform(
            vec3(base.x, base.y + foot * 0.5, base.z),
            vec3(r, foot, r),
            Quat::from_rotation_x(PI),
        ),
        paint,
    );
    room.disc(vec3(base.x, mouth + body * 0.5, base.z), r, body, paint);
    room.block(
        vec3(base.x, mouth, base.z),
        vec3(r * 2.18, 0.08, r * 2.18),
        BRASS,
    );
    room.block(
        vec3(base.x, top - 0.05, base.z),
        vec3(r * 2.14, 0.06, r * 2.14),
        BRASS,
    );
    let lip = if inward.z.abs() > 0.5 {
        vec3(r * 0.92, 0.22, 0.03)
    } else {
        vec3(0.03, 0.22, r * 0.92)
    };
    room.block(
        vec3(base.x, mouth + 0.16, base.z) + inward * (r * 0.94),
        lip,
        MOUTH,
    );
}

fn candle(room: &mut Batch, base: Vec3, h: f32) {
    room.block(base + Vec3::Y * 0.02, vec3(0.11, 0.04, 0.11), BRASS);
    room.disc(base + Vec3::Y * (0.04 + h * 0.5), 0.026, h, IVORY);
    room.oval(base + Vec3::Y * (0.085 + h), vec3(0.026, 0.06, 0.026), FIRE);
}

impl Hotel {
    pub(super) fn recital(&mut self) {
        let r = &mut self.room;
        let tones = [EBONY, CREAM, BRASS, EBONY, CREAM];
        for s in [-1_f32, 1.] {
            let x = s * 6.40;
            // Grounded perimeter windchest plinths, upper cornices and corner bastions inside ±6.6 x ±9.6.
            r.block(vec3(x, 0.13, 0.), vec3(0.38, 0.26, 19.16), EBONY);
            r.block(vec3(x, 0.55, 0.), vec3(0.32, 0.58, 19.04), WALNUT);
            r.block(vec3(x, 0.88, 0.), vec3(0.39, 0.08, 19.18), BRASS);
            r.block(vec3(x, 4.92, 0.), vec3(0.38, 0.18, 19.16), EBONY);
            r.block(vec3(x, 4.82, 0.), vec3(0.39, 0.05, 19.18), BRASS);
            for ez in [-9.40_f32, 9.40] {
                r.block(vec3(s * 4.69, 0.13, ez), vec3(3.80, 0.26, 0.38), EBONY);
                r.block(vec3(s * 4.69, 0.55, ez), vec3(3.74, 0.58, 0.32), WALNUT);
                r.block(vec3(s * 4.69, 0.88, ez), vec3(3.82, 0.08, 0.39), BRASS);
                r.block(vec3(x, 2.55, ez), vec3(0.38, 5.10, 0.38), EBONY);
                for y in [1.05_f32, 3.10, 4.86] {
                    r.block(vec3(x, y, ez), vec3(0.39, 0.09, 0.39), BRASS);
                }
            }
            // Monumental North proscenium organ-pipe towers framing the central vista.
            for i in 0..9 {
                let u = i as f32 / 8.;
                let dip = (u * PI).sin();
                let top = 9.1 + 2.3 * u - 3.2 * dip;
                pipe(
                    r,
                    vec3(s * (3.00 + u * 3.00), 0.92, -9.40),
                    0.11 + 0.045 * (1. - dip),
                    0.72 + 0.24 * (1. - dip),
                    top,
                    Vec3::Z,
                    tones[i % 5],
                );
            }
            for y in [3.15_f32, 5.45] {
                r.block(vec3(s * 4.50, y, -9.40), vec3(3.38, 0.10, 0.22), BRONZE);
            }
            // South entry organ-pipe towers behind the camera.
            for i in 0..5 {
                let u = i as f32 / 4.;
                let top = 6.9 + 2.7 * (u - 0.35).abs() * 1.4;
                pipe(
                    r,
                    vec3(s * (3.15 + u * 2.85), 0.92, 9.40),
                    0.12 + 0.03 * u,
                    0.76,
                    top,
                    Vec3::NEG_Z,
                    tones[(i + 1) % 5],
                );
            }
            // East/West open colonnade piers, flanking organ pipes and skyline brass trumpets.
            for (idx, z) in [-7.8_f32, -5.2, -2.6, 0., 2.6, 5.2, 7.8]
                .into_iter()
                .enumerate()
            {
                r.block(vec3(x, 2.98, z), vec3(0.34, 4.13, 0.34), EBONY);
                r.block(vec3(s * 6.23, 2.90, z), vec3(0.05, 3.85, 0.14), CREAM);
                r.block(vec3(x, 4.86, z), vec3(0.38, 0.14, 0.44), BRASS);
                for (k, dz) in [-0.34_f32, 0.34].into_iter().enumerate() {
                    let h = 6.1 + 1.4 * (z / 9.2).abs() + if k == 0 { 0.45 } else { 0. };
                    let mat = if (idx + k) % 3 == 0 {
                        EBONY
                    } else if k == 0 {
                        CREAM
                    } else {
                        BRASS
                    };
                    pipe(
                        r,
                        vec3(x, 0.92, z + dz),
                        0.115 + 0.015 * k as f32,
                        0.68,
                        h,
                        vec3(-s, 0., 0.),
                        mat,
                    );
                }
                let root = wave(s, z, 0.28);
                let tilt = Quat::from_rotation_z(s * 0.22);
                let axis = tilt * Vec3::Y;
                let sh = 2.9 + 1.3 * (1. - (z / 9.2).powi(2));
                r.put(
                    Shape::Cylinder,
                    transform(root + axis * (sh * 0.5), vec3(0.11, sh, 0.11), tilt),
                    EBONY,
                );
                r.put(
                    Shape::Cone,
                    transform(
                        root + axis * (sh + 0.36),
                        vec3(0.21, 0.72, 0.21),
                        tilt * Quat::from_rotation_x(PI),
                    ),
                    BRASS,
                );
            }
            // Grounded candles in open side bays and proscenium thresholds.
            for (idx, z) in [-6.5_f32, -3.9, -1.3, 1.3, 3.9, 6.5]
                .into_iter()
                .enumerate()
            {
                candle(r, vec3(s * 6.34, 0.92, z), 0.34 + 0.09 * (idx % 2) as f32);
            }
            for (k, (px, pz)) in [
                (2.84_f32, -9.38_f32),
                (3.19, -9.26),
                (3.56, -9.26),
                (2.94, 9.38),
                (3.51, 9.26),
            ]
            .into_iter()
            .enumerate()
            {
                candle(r, vec3(s * px, 0.92, pz), 0.32 + 0.07 * (k % 3) as f32);
            }
            // Paired 5-octave curling piano-key waves overhead framing the almond eye of blue sky.
            for k in 0..35 {
                let z = -8.84 + k as f32 * 0.52;
                for j in 0..8 {
                    let (t0, t1) = (j as f32 / 8., (j + 1) as f32 / 8.);
                    key_seg(
                        r,
                        wave(s, z, t0),
                        wave(s, z, t1),
                        0.12 - 0.04 * t0,
                        0.43,
                        0.,
                        CREAM,
                    );
                }
                if k < 34 && matches!(k % 7, 0 | 1 | 3 | 4 | 5) {
                    for j in 0..4 {
                        let (t0, t1) = (0.10 + j as f32 * 0.155, 0.10 + (j + 1) as f32 * 0.155);
                        key_seg(
                            r,
                            wave(s, z + 0.26, t0),
                            wave(s, z + 0.26, t1),
                            0.17,
                            0.22,
                            -s * 0.11,
                            EBONY,
                        );
                    }
                }
                if k < 34 {
                    beam(
                        r,
                        wave(s, z, 0.78),
                        wave(s, z + 0.52, 0.78),
                        0.11,
                        0.11,
                        EBONY,
                    );
                    beam(
                        r,
                        wave(s, z, 1.00),
                        wave(s, z + 0.52, 1.00),
                        0.10,
                        0.10,
                        BRASS,
                    );
                }
            }
            beam(
                r,
                wave(s, -8.84, 1.00),
                vec3(0., 8.65, -9.38),
                0.11,
                0.11,
                BRASS,
            );
            beam(
                r,
                wave(s, 8.84, 1.00),
                vec3(0., 8.25, 9.38),
                0.11,
                0.11,
                BRASS,
            );
        }
        // High North proscenium harp-arch & golden strings (y >= 5.5) plus South entry arch.
        let n_arch = |u: f32| vec3(u * 3.02, 5.55 + 3.10 * (1. - u * u), -9.38);
        for j in 0..14 {
            let (u0, u1) = (-1. + j as f32 / 7., -1. + (j + 1) as f32 / 7.);
            beam(r, n_arch(u0), n_arch(u1), 0.22, 0.28, EBONY);
            beam(
                r,
                n_arch(u0) - Vec3::Y * 0.14,
                n_arch(u1) - Vec3::Y * 0.14,
                0.10,
                0.14,
                BRASS,
            );
        }
        r.block(vec3(0., 5.55, -9.38), vec3(6.04, 0.11, 0.14), BRASS);
        for i in -4_i32..=4 {
            let u = i as f32 / 4.8;
            beam(
                r,
                vec3(u * 3.02, 5.55, -9.38),
                n_arch(u),
                0.028,
                0.028,
                BRASS,
            );
        }
        let s_arch = |u: f32| vec3(u * 3.15, 5.60 + 2.65 * (1. - u * u), 9.38);
        for j in 0..10 {
            let (u0, u1) = (-1. + j as f32 / 5., -1. + (j + 1) as f32 / 5.);
            beam(r, s_arch(u0), s_arch(u1), 0.20, 0.24, EBONY);
            beam(
                r,
                s_arch(u0) - Vec3::Y * 0.12,
                s_arch(u1) - Vec3::Y * 0.12,
                0.09,
                0.12,
                BRASS,
            );
        }
        // Five warm local lamps washing the North organ towers, nave curling waves and high harp crown.
        self.wash(vec3(-3.3, 2.4, -9.22), 1.65, vec3(0.25, 0.45, 0.85));
        self.wash(vec3(3.3, 2.4, -9.22), 1.65, vec3(-0.25, 0.45, 0.85));
        self.wash(vec3(-6.25, 2.1, -2.6), 1.55, vec3(0.75, 0.65, 0.0));
        self.wash(vec3(6.25, 2.1, -2.6), 1.55, vec3(-0.75, 0.65, 0.0));
        self.light(vec3(0.0, 6.2, -9.1), 1.45);
    }
}
