use super::*;

const IRON: Paint = Paint::new(0x181f27, 0.34, 0.74, 0., 0.);
const ENAMEL: Paint = Paint::new(0x125d6d, 0.14, 0.28, 0., 0.);
const DIAL_GLOW: Paint = Paint::new(0xffde93, 0.18, 0.12, 3.1, 4.);

fn arch_pt(s: f32, t: f32, z: f32) -> Vec3 {
    let a = t * FRAC_PI_2;
    vec3(
        s * 6.38 * a.cos().max(0.).powf(0.88),
        4.98 + 5.64 * a.sin().max(0.).powf(0.85),
        z,
    )
}
fn strut(r: &mut Batch, a: Vec3, b: Vec3, w: f32, d: f32, p: Paint) {
    let v = b - a;
    let l = v.length();
    if l > 1e-4 {
        r.put(
            Shape::Block,
            transform(
                (a + b) * 0.5,
                vec3(w, l * 1.03, d),
                Quat::from_rotation_arc(Vec3::Y, v / l),
            ),
            p,
        );
    }
}
fn ring(r: &mut Batch, m: Mat4, rad: f32, n: usize, w: f32, t: f32, p: Paint) {
    let seg = TAU * rad / n as f32 * 1.04;
    for i in 0..n {
        let a = (i as f32 + 0.5) * TAU / n as f32;
        r.put(
            Shape::Block,
            m * Mat4::from_rotation_z(a)
                * transform(vec3(0., rad, 0.), vec3(seg, w, t), Quat::IDENTITY),
            p,
        );
    }
}
fn gear(r: &mut Batch, m: Mat4, rad: f32, teeth: usize, t: f32, p: Paint) {
    ring(r, m, rad, teeth, rad * 0.15, t, p);
    let tw = TAU * rad / teeth as f32 * 0.44;
    for i in 0..teeth {
        r.put(
            Shape::Block,
            m * Mat4::from_rotation_z(i as f32 * TAU / teeth as f32)
                * transform(
                    vec3(0., rad * 1.11, 0.),
                    vec3(tw, rad * 0.14, t * 0.85),
                    Quat::IDENTITY,
                ),
            p,
        );
    }
    for i in 0..3 {
        r.put(
            Shape::Block,
            m * Mat4::from_rotation_z(i as f32 * PI / 3.)
                * transform(
                    Vec3::ZERO,
                    vec3(rad * 0.08, rad * 1.94, t * 0.72),
                    Quat::IDENTITY,
                ),
            p,
        );
    }
    r.put(
        Shape::Cylinder,
        m * transform(
            Vec3::ZERO,
            vec3(rad * 0.22, t * 1.35, rad * 0.22),
            Quat::from_rotation_x(FRAC_PI_2),
        ),
        GOLD,
    );
}
fn rail(r: &mut Batch, a: Vec3, b: Vec3, h: f32) {
    let span = a.distance(b);
    let dir = (b - a) / span;
    let m = Mat4::from_cols(
        dir.extend(0.),
        Vec3::Y.extend(0.),
        dir.cross(Vec3::Y).extend(0.),
        ((a + b) * 0.5).extend(1.),
    );
    for (y, th, d, p) in [
        (h, 0.046, 0.056, GOLD),
        (h - 0.13, 0.022, 0.034, BRONZE),
        (0.04, 0.03, 0.042, GOLD),
    ] {
        r.put(
            Shape::Block,
            m * transform(vec3(0., y, 0.), vec3(span, th, d), Quat::IDENTITY),
            p,
        );
    }
    let n = (span / 0.44).round().max(3.) as usize;
    let step = span / n as f32;
    for i in 0..=n {
        let x = i as f32 * step - span * 0.5;
        r.put(
            Shape::Block,
            m * transform(
                vec3(x, h * 0.5, 0.),
                vec3(0.022, h - 0.05, 0.022),
                Quat::IDENTITY,
            ),
            if i % 2 == 0 { GOLD } else { BRONZE },
        );
        if i < n && i % 2 == 0 {
            strut(
                r,
                m.transform_point3(vec3(x, 0.08, 0.)),
                m.transform_point3(vec3(x + step, h - 0.15, 0.)),
                0.014,
                0.014,
                GOLD,
            );
            strut(
                r,
                m.transform_point3(vec3(x, h - 0.15, 0.)),
                m.transform_point3(vec3(x + step, 0.08, 0.)),
                0.014,
                0.014,
                GOLD,
            );
        }
    }
    let q = Quat::from_rotation_z(PI * 0.25);
    for (sz, d, p) in [(0.24, 0.03, GOLD), (0.18, 0.038, ENAMEL)] {
        r.put(
            Shape::Block,
            m * transform(vec3(0., h * 0.46, 0.), vec3(sz, sz, d), q),
            p,
        );
    }
    r.oval(
        m.transform_point3(vec3(0., h * 0.46, 0.)),
        Vec3::splat(0.036),
        GOLD,
    );
}
fn hand(r: &mut Batch, c: Vec3, cw: f32, len: f32, tail: f32, w: f32, z: f32) {
    let m = Mat4::from_rotation_translation(Quat::from_rotation_z(-cw), c + Vec3::Z * z);
    let tip = Quat::from_rotation_z(PI * 0.25);
    r.put(
        Shape::Block,
        m * transform(
            vec3(0., (len - tail) * 0.5, 0.),
            vec3(w, len + tail, 0.024),
            Quat::IDENTITY,
        ),
        IRON,
    );
    r.put(
        Shape::Block,
        m * transform(
            vec3(0., len * 0.45, 0.015),
            vec3(w * 0.5, len * 0.88, 0.018),
            Quat::IDENTITY,
        ),
        DIAL_GLOW,
    );
    r.put(
        Shape::Block,
        m * transform(vec3(0., len * 0.84, 0.), vec3(w * 1.9, w * 1.9, 0.026), tip),
        IRON,
    );
    r.put(
        Shape::Block,
        m * transform(
            vec3(0., len * 0.84, 0.015),
            vec3(w * 1.15, w * 1.15, 0.02),
            tip,
        ),
        DIAL_GLOW,
    );
    r.oval(
        m.transform_point3(vec3(0., -tail, 0.004)),
        vec3(w * 1.05, w * 1.05, 0.026),
        GOLD,
    );
}

impl Hotel {
    pub(super) fn meridian(&mut self) {
        const BAYS: [f32; 6] = [-9.35, -5.61, -1.87, 1.87, 5.61, 9.35];
        let r = &mut self.room;
        // Side piers, teal enamel dados, dual-tier engraved rails, lancets, and blackened vault ribs.
        for s in [-1.0_f32, 1.0] {
            for (x, y, sz, p) in [
                (6.40, 0.07, vec3(0.36, 0.14, 19.04), IRON),
                (6.38, 0.30, vec3(0.24, 0.32, 18.88), ENAMEL),
                (6.38, 0.47, vec3(0.30, 0.04, 18.96), GOLD),
                (6.39, 4.86, vec3(0.34, 0.12, 19.04), IRON),
                (6.36, 4.80, vec3(0.36, 0.032, 19.02), GOLD),
                (6.36, 4.93, vec3(0.36, 0.032, 19.02), GOLD),
                (6.46, 2.66, vec3(0.02, 4.30, 18.70), GLASS.alpha(0.09)),
            ] {
                r.block(vec3(s * x, y, 0.), sz, p);
            }
            for &z in &BAYS {
                r.block(vec3(s * 6.40, 0.24, z), vec3(0.36, 0.48, 0.44), IRON);
                r.block(vec3(s * 6.36, 2.68, z), vec3(0.16, 4.36, 0.18), ENAMEL);
                for dz in [-0.14, 0.14] {
                    r.block(vec3(s * 6.40, 2.50, z + dz), vec3(0.24, 5.00, 0.10), IRON);
                    r.block(
                        vec3(s * 6.29, 2.68, z + dz * 0.68),
                        vec3(0.028, 4.32, 0.024),
                        GOLD,
                    );
                }
                r.put(
                    Shape::Ferrule,
                    transform(
                        vec3(s * 6.40, 4.94, z),
                        vec3(0.11, 0.24, 0.11),
                        Quat::IDENTITY,
                    ),
                    GOLD,
                );
                for j in 0..8 {
                    let (a, b) = (
                        arch_pt(s, j as f32 / 8., z),
                        arch_pt(s, (j + 1) as f32 / 8., z),
                    );
                    strut(r, a, b, 0.20, 0.22, IRON);
                    strut(r, a - Vec3::Y * 0.11, b - Vec3::Y * 0.11, 0.055, 0.07, GOLD);
                }
            }
            r.oval(vec3(s * 6.27, 5.55, -1.87), vec3(0.085, 0.13, 0.085), BULB);
            for t in [0.45, 0.72] {
                r.block(arch_pt(s, t, 0.), vec3(0.14, 0.14, 18.86), IRON);
            }
            for w in BAYS.windows(2) {
                let (z0, z1, zm) = (w[0], w[1], (w[0] + w[1]) * 0.5);
                rail(
                    r,
                    vec3(s * 6.36, 0.49, z0 + 0.22),
                    vec3(s * 6.36, 0.49, z1 - 0.22),
                    0.68,
                );
                rail(
                    r,
                    vec3(s * 6.29, 4.95, z0 + 0.22),
                    vec3(s * 6.29, 4.95, z1 - 0.22),
                    0.72,
                );
                for dz in [-0.62, 0.62] {
                    r.block(vec3(s * 6.42, 2.65, zm + dz), vec3(0.07, 4.32, 0.06), IRON);
                }
                for j in 0..8 {
                    let q = |k: usize| {
                        let a = k as f32 * PI / 8.;
                        vec3(s * 6.41, 3.68 + 1.12 * a.sin(), zm - 1.65 * a.cos())
                    };
                    strut(r, q(j), q(j + 1), 0.09, 0.09, IRON);
                }
                r.put(
                    Shape::Block,
                    transform(
                        vec3(s * 6.41, 4.46, zm),
                        vec3(0.06, 0.34, 0.34),
                        Quat::from_rotation_x(PI * 0.25),
                    ),
                    ENAMEL,
                );
                for z in [z0, z1] {
                    strut(
                        r,
                        arch_pt(s, 0.34, z),
                        vec3(0., 10.60, zm),
                        0.08,
                        0.08,
                        IRON,
                    );
                }
            }
        }
        r.block(vec3(0., 10.64, 0.), vec3(0.22, 0.20, 18.88), IRON);
        r.block(vec3(0., 10.52, 0.), vec3(0.08, 0.05, 18.86), GOLD);
        for &z in &BAYS {
            r.oval(vec3(0., 10.58, z), vec3(0.20, 0.15, 0.20), GOLD);
            if z < 4. {
                r.block(vec3(0., 10.04, z), vec3(0.07, 1.02, 0.07), IRON);
            }
        }
        r.rod(vec3(0., 9.55, -9.44), vec3(0., 9.55, 1.87), 0.042, GOLD);
        // Giant skeleton clock dial on far end (z = -9.36) with warm sky behind.
        let (dc, dm) = (
            vec3(0., 5.25, -9.36),
            Mat4::from_translation(vec3(0., 5.25, -9.36)),
        );
        for (rad, n, w, t, p) in [
            (4.46, 48, 0.22, 0.22, IRON),
            (4.33, 48, 0.055, 0.24, GOLD),
            (3.84, 48, 0.055, 0.24, GOLD),
            (2.38, 36, 0.12, 0.14, IRON),
            (2.31, 36, 0.036, 0.16, GOLD),
            (0.72, 24, 0.09, 0.16, IRON),
        ] {
            ring(r, dm, rad, n, w, t, p);
        }
        for i in 0..12 {
            let (a, card) = (i as f32 * TAU / 12., i % 3 == 0);
            let rot = dm * Mat4::from_rotation_z(-a);
            r.put(
                Shape::Block,
                rot * transform(
                    vec3(0., 2.54, 0.),
                    vec3(if card { 0.095 } else { 0.068 }, 3.72, 0.10),
                    Quat::IDENTITY,
                ),
                IRON,
            );
            r.put(
                Shape::Block,
                rot * transform(vec3(0., 4.08, 0.02), vec3(0.62, 0.42, 0.07), Quat::IDENTITY),
                ENAMEL,
            );
            for d in [-1.0_f32, 1.0] {
                strut(
                    r,
                    dc + vec3(2.38 * a.sin(), 2.38 * a.cos(), 0.01),
                    dc + vec3(
                        3.84 * (a + d * TAU / 24.).sin(),
                        3.84 * (a + d * TAU / 24.).cos(),
                        0.01,
                    ),
                    0.032,
                    0.04,
                    GOLD,
                );
            }
            let xs: &[f32] = if card { &[-0.085, 0.085] } else { &[0.] };
            for &dx in xs {
                r.put(
                    Shape::Block,
                    rot * transform(
                        vec3(dx, 4.08, 0.068),
                        vec3(if card { 0.072 } else { 0.095 }, 0.34, 0.034),
                        Quat::IDENTITY,
                    ),
                    DIAL_GLOW,
                );
            }
        }
        for i in 0..60 {
            r.put(
                Shape::Block,
                dm * Mat4::from_rotation_z(-(i as f32 * TAU / 60.))
                    * transform(
                        vec3(0., 3.88, 0.05),
                        vec3(0.026, 0.12, 0.045),
                        Quat::IDENTITY,
                    ),
                BRONZE,
            );
        }
        hand(r, dc, -55_f32.to_radians(), 2.48, 0.78, 0.21, 0.08);
        hand(r, dc, 60_f32.to_radians(), 3.55, 0.94, 0.145, 0.115);
        r.put(
            Shape::Block,
            Mat4::from_rotation_translation(
                Quat::from_rotation_z(-148_f32.to_radians()),
                dc + Vec3::Z * 0.138,
            ) * transform(vec3(0., 1.25, 0.), vec3(0.034, 4.20, 0.014), Quat::IDENTITY),
            GOLD,
        );
        r.put(
            Shape::Cylinder,
            dm * transform(
                Vec3::ZERO,
                vec3(0.32, 0.26, 0.32),
                Quat::from_rotation_x(FRAC_PI_2),
            ),
            BRONZE,
        );
        r.put(
            Shape::Ferrule,
            dm * transform(
                Vec3::Z * 0.03,
                vec3(0.15, 0.24, 0.15),
                Quat::from_rotation_x(FRAC_PI_2),
            ),
            GOLD,
        );
        r.oval(dc + Vec3::Z * 0.135, vec3(0.12, 0.12, 0.024), BULB);
        for (p, rad, t, mat) in [
            (vec3(-1.35, 3.85, -9.47), 1.12, 20, BRONZE),
            (vec3(1.18, 6.45, -9.47), 0.86, 16, GOLD),
            (vec3(0., 9.52, -9.45), 0.56, 14, GOLD),
        ] {
            gear(r, Mat4::from_translation(p), rad, t, 0.08, mat);
        }
        for (c, sz, p) in [
            (vec3(0., 0.14, -9.40), vec3(3.60, 0.28, 0.34), IRON),
            (vec3(0., 0.48, -9.40), vec3(3.10, 0.40, 0.22), ENAMEL),
            (vec3(0., 0.70, -9.39), vec3(3.26, 0.05, 0.28), GOLD),
            (vec3(0., 10.20, -9.36), vec3(0.14, 0.82, 0.14), GOLD),
        ] {
            r.block(c, sz, p);
        }
        for s in [-1.0_f32, 1.0] {
            strut(
                r,
                vec3(s * 3.55, 0.02, -9.40),
                vec3(s * 2.40, 1.56, -9.40),
                0.18,
                0.22,
                IRON,
            );
            for (x, y, z, sz, p) in [
                (5.45, 5.25, -9.38, vec3(1.86, 0.16, 0.18), IRON),
                (4.02, 0.07, -9.40, vec3(4.56, 0.14, 0.34), IRON),
                (4.02, 0.30, -9.40, vec3(4.48, 0.32, 0.22), ENAMEL),
                (4.02, 0.47, -9.40, vec3(4.54, 0.04, 0.28), GOLD),
                (4.74, 4.46, -9.40, vec3(0.14, 8.92, 0.18), IRON),
                (5.56, 3.92, -9.40, vec3(0.12, 7.84, 0.16), IRON),
                (5.32, 6.35, -9.42, vec3(1.02, 0.64, 0.10), ENAMEL),
            ] {
                r.block(vec3(s * x, y, z), sz, p);
            }
            rail(
                r,
                vec3(s * 1.82, 0.49, -9.38),
                vec3(s * 6.20, 0.49, -9.38),
                0.68,
            );
        }
        // Overhead brass astrolabe crowning Inez's desk at (0, -3).
        let ac = vec3(0., 7.05, -3.15);
        let mk = |q: Quat| Mat4::from_rotation_translation(q, ac);
        let (m_mer, m_hor, m_ecl, m_ret) = (
            mk(Quat::from_rotation_y(0.32)),
            mk(Quat::from_rotation_x(FRAC_PI_2 - 0.14) * Quat::from_rotation_y(0.10)),
            mk(Quat::from_rotation_y(-0.46) * Quat::from_rotation_x(FRAC_PI_2 + 0.42)),
            mk(Quat::from_rotation_y(-0.82) * Quat::from_rotation_x(0.62)),
        );
        for (m, rad, n, w, t, p) in [
            (m_mer, 1.82, 32, 0.095, 0.055, GOLD),
            (m_mer, 1.75, 32, 0.028, 0.065, IRON),
            (m_hor, 1.72, 32, 0.105, 0.048, BRONZE),
            (m_hor, 1.65, 32, 0.036, 0.056, GOLD),
            (m_ecl, 1.56, 32, 0.18, 0.04, GOLD),
            (m_ecl, 1.56, 32, 0.11, 0.048, ENAMEL),
            (m_ret, 1.12, 24, 0.065, 0.035, GOLD),
            (
                mk(Quat::from_rotation_x(0.68) * Quat::from_rotation_y(0.45)),
                0.54,
                20,
                0.045,
                0.028,
                GOLD,
            ),
            (
                mk(Quat::from_rotation_x(-0.74) * Quat::from_rotation_y(-0.55)),
                0.44,
                20,
                0.04,
                0.026,
                GOLD,
            ),
        ] {
            ring(r, m, rad, n, w, t, p);
        }
        for i in 0..12 {
            let a = i as f32 * TAU / 12.;
            r.oval(
                m_ecl.transform_point3(vec3(1.56 * a.cos(), 1.56 * a.sin(), 0.)),
                Vec3::splat(0.045),
                DIAL_GLOW,
            );
        }
        for i in 0..8 {
            let a = i as f32 * TAU / 8.;
            strut(
                r,
                m_ret.transform_point3(vec3(1.10 * a.cos(), 1.10 * a.sin(), 0.)),
                m_ret.transform_point3(vec3(
                    0.68 * (a + 0.18).cos(),
                    0.68 * (a + 0.18).sin(),
                    0.06,
                )),
                0.024,
                0.018,
                GOLD,
            );
        }
        strut(
            r,
            m_mer.transform_point3(vec3(-1.72, -0.52, 0.)),
            m_mer.transform_point3(vec3(1.72, 0.52, 0.)),
            0.032,
            0.024,
            GOLD,
        );
        r.oval(ac, Vec3::splat(0.22), BULB);
        for sy in [-0.24, 0.24] {
            r.put(
                Shape::Ferrule,
                transform(ac + Vec3::Y * sy, vec3(0.06, 0.12, 0.06), Quat::IDENTITY),
                GOLD,
            );
        }
        for (i, (rad, p)) in [(0.82, ENAMEL), (0.94, IVORY), (0.72, ENAMEL)]
            .into_iter()
            .enumerate()
        {
            let q = ac + radial(i as f32 * 2.1 + 0.4) * rad + Vec3::Y * (0.14 * (i as f32 - 1.));
            strut(r, ac, q, 0.014, 0.014, GOLD);
            r.oval(q, Vec3::splat(0.075), p);
        }
        r.put(
            Shape::Cone,
            transform(
                ac - Vec3::Y * 1.94,
                vec3(0.08, 0.16, 0.08),
                Quat::from_rotation_x(PI),
            ),
            GOLD,
        );
        r.rod(ac + Vec3::Y * 1.82, vec3(0., 10.60, -3.15), 0.052, IRON);
        for (y, rad, t, p) in [(9.18, 0.84, 18, GOLD), (9.55, 0.46, 12, BRONZE)] {
            gear(
                r,
                Mat4::from_rotation_translation(
                    Quat::from_rotation_x(FRAC_PI_2),
                    vec3(0., y, -3.15),
                ),
                rad,
                t,
                0.075,
                p,
            );
        }
        for s in [-1.0_f32, 1.0] {
            for z in [-5.61, -1.87] {
                r.rod(ac + Vec3::Y * 1.84, arch_pt(s, 0.68, z), 0.022, BRONZE);
            }
        }
        // Rear choir wall (z = 9.38) with rose oculus, brass rails, and hanging clock weights.
        for (y, w, h, d, p) in [
            (0.07, 12.80, 0.14, 0.34, IRON),
            (0.30, 12.64, 0.32, 0.22, ENAMEL),
            (0.47, 12.72, 0.04, 0.28, GOLD),
        ] {
            r.block(vec3(0., y, 9.40), vec3(w, h, d), p);
        }
        for (x0, x1) in [(-6.20, -2.48), (-2.42, 2.42), (2.48, 6.20)] {
            rail(r, vec3(x0, 0.49, 9.38), vec3(x1, 0.49, 9.38), 0.68);
        }
        let rm = Mat4::from_translation(vec3(0., 5.45, 9.38));
        for (rad, w, t, p) in [(2.25, 0.16, 0.18, IRON), (2.12, 0.045, 0.20, GOLD)] {
            ring(r, rm, rad, 24, w, t, p);
        }
        for i in 0..4 {
            r.put(
                Shape::Block,
                rm * Mat4::from_rotation_z(i as f32 * PI * 0.25)
                    * transform(Vec3::ZERO, vec3(0.06, 4.32, 0.08), Quat::IDENTITY),
                IRON,
            );
        }
        r.put(
            Shape::Cylinder,
            rm * transform(
                Vec3::ZERO,
                vec3(0.46, 0.14, 0.46),
                Quat::from_rotation_x(FRAC_PI_2),
            ),
            ENAMEL,
        );
        r.oval(vec3(0., 5.45, 9.32), vec3(0.16, 0.16, 0.05), GOLD);
        for (s, wy) in [(-1.0_f32, 2.25), (1.0, 3.15)] {
            r.block(vec3(s * 2.45, 5.10, 9.40), vec3(0.14, 10.20, 0.18), IRON);
            r.block(vec3(s * 4.55, 4.55, 9.40), vec3(0.12, 9.10, 0.16), IRON);
            r.rod(
                vec3(s * 5.35, wy + 0.46, 9.38),
                vec3(s * 5.35, 8.40, 9.38),
                0.018,
                BRONZE,
            );
            r.disc(vec3(s * 5.35, wy, 9.38), 0.16, 0.92, BRONZE);
            r.put(
                Shape::Cone,
                transform(
                    vec3(s * 5.35, wy + 0.52, 9.38),
                    vec3(0.16, 0.14, 0.16),
                    Quat::IDENTITY,
                ),
                GOLD,
            );
        }
        // Five local lights/washes sculpting dial heart, astrolabe, galleries, and vault.
        self.wash(vec3(0., 5.25, -9.21), 1.95, vec3(0., -0.22, 0.97));
        self.wash(ac, 1.85, vec3(0., -0.92, 0.38));
        self.wash(vec3(-6.27, 5.55, -1.87), 1.45, vec3(0.86, -0.51, 0.));
        self.wash(vec3(6.27, 5.55, -1.87), 1.45, vec3(-0.86, -0.51, 0.));
        self.lamp(
            vec3(0., 8.65, 3.2),
            vec3(1.15, 2.35, 3.10),
            vec3(0., -0.62, -0.78),
            11.5,
            1.8,
        );
    }
}
