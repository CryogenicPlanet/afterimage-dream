use crate::model::*;
const OAK: Finish = surface("oak", 0x613125, 38, 8);
const EBONY: Finish = surface("rosewood", 0x341d23, 34, 5);
const INLAY: Finish = surface("gilt", 0xefcb80, 29, 69);
const GLAZE: Finish = surface("blue enamel", 0x162030, 18, 30);

#[allow(clippy::too_many_arguments)]
fn molding(m: &mut Model, y: f32, w: f32, h: f32, z: f32, th: f32, depth: f32, finish: Finish) {
    // Each rail mitres into its neighbours. Two bevels catch grazing light.
    let sequence = [
        (0., 0.),
        (0., 0.3),
        (0.16, 0.72),
        (0.31, 1.),
        (0.57, 1.),
        (0.63, 0.63),
        (0.75, 0.56),
        (0.94, 0.26),
        (1., 0.),
    ];
    for (a, b) in [
        ((-1., -1.), (1., -1.)),
        ((1., -1.), (1., 1.)),
        ((1., 1.), (-1., 1.)),
        ((-1., 1.), (-1., -1.)),
    ] {
        m.grid(finish, 1, 8, false, |s, t| {
            let (d, p) = sequence[(t * 8.).round() as usize];
            v(
                mix(a.0, b.0, s) * (w * 0.5 - d * th),
                y + mix(a.1, b.1, s) * (h * 0.5 - d * th),
                z + p * depth,
            )
        });
    }
}

pub(crate) fn jamb(m: &mut Model, f: Form) {
    for s in [-1., 1.] {
        let x = s * (f.width * 0.5 - 0.069);
        let p = v(x, 1.246, 0.);
        let dims = v(0.138, 2.492, 0.215);
        m.block(EBONY, p, dims, 0.009);
        m.solid(p, dims);
        m.block(OAK, p + V::Z * 0.096, v(0.102, 2.49, 0.053), 0.0095);
        m.block(OAK, v(x, 0.121, 0.), v(0.167, 0.242, 0.263), 0.009);
        for j in -2..=2 {
            let u = x + j as f32 * 0.015;
            m.rod(
                if j == 0 { GOLD } else { EBONY },
                v(u, 0.245, 0.118),
                v(u, 2.387, 0.118),
                0.0065,
                0.0065,
                6,
            );
        }
        for side in [-1., 1.] {
            m.block(
                GOLD,
                p + v(side * 0.057, 0., 0.113),
                v(0.007, 2.48, 0.014),
                0.002,
            );
        }
        for y in [0.235, 2.382, 2.4] {
            m.block(GOLD, v(x, y, 0.025), v(0.156, 0.012, 0.219), 0.002);
        }
        m.block(OAK, v(x, 2.445, 0.097), v(0.15, 0.136, 0.069), 0.007);
        m.apply(v(x, 2.447, 0.131), Quat::from_rotation_x(HALF_PI), |m| {
            m.ring(GOLD, V::ZERO, 0.047, 0.004, 20);
            m.oval(BRONZE, V::ZERO, v(0.038, 0.012, 0.038), 12);
        });
    }
    m.solid(v(0., 2.547, 0.), v(f.width, 0.205, f.depth));
    for (y, w, h, d, wood) in [
        (2.493, 1.427, 0.128, 0.226, OAK),
        (2.434, 1.342, 0.021, 0.236, GOLD),
        (2.543, 1.482, 0.031, 0.252, EBONY),
        (2.57, 1.53, 0.026, 0.283, GOLD),
        (2.601, 1.582, 0.049, 0.297, OAK),
        (2.636, 1.62, 0.028, 0.304, EBONY),
    ] {
        m.block(wood, v(0., y, 0.), v(w, h, d), 0.005);
    }
    for j in -17..=17 {
        m.block(
            BRONZE,
            v(j as f32 * 0.038, 2.542, 0.123),
            v(0.023, 0.034, 0.021),
            0.,
        );
    }
}
fn escutcheon(m: &mut Model) {
    m.block(INK, V::ZERO, v(0.086, 0.28, 0.031), 0.012);
    m.block(GOLD, V::Z * 0.014, v(0.079, 0.268, 0.019), 0.008);
    m.block(GLAZE, v(0., 0.059, 0.023), v(0.063, 0.096, 0.01), 0.003);
    m.block(
        surface("reading light", 0x8cdbca, 30, 10).lit(9),
        v(0., 0.089, 0.029),
        v(0.028, 0.003, 0.003),
        0.,
    );
    m.apply(v(0., -0.033, 0.028), Quat::from_rotation_x(HALF_PI), |m| {
        m.turn(
            GOLD,
            V::ZERO,
            16,
            &[
                (0.03, 0.),
                (0.028, 0.008),
                (0.019, 0.013),
                (0.016, 0.061),
                (0.021, 0.067),
                (0., 0.071),
            ],
        );
        m.ring(BRONZE, V::Y * 0.017, 0.017, 0.002, 12);
    });
    m.arc(
        GOLD,
        [
            v(0., -0.033, 0.092),
            v(-0.015, -0.033, 0.127),
            v(-0.108, -0.051, 0.105),
            v(-0.164, -0.041, 0.105),
        ],
        0.018,
        0.014,
        16,
    );
    m.oval(GOLD, v(-0.164, -0.041, 0.105), v(0.015, 0.014, 0.014), 10);
    for i in 0..8 {
        let x = -0.095 - i as f32 * 0.006;
        m.apply(v(x, -0.045, 0.109), Quat::from_rotation_z(HALF_PI), |m| {
            m.ring(BRONZE, V::ZERO, 0.015, 0.0012, 10)
        });
    }
    for a in [-0.119, 0.119] {
        m.oval(BRONZE, v(0., a, 0.024), v(0.004, 0.004, 0.002), 8);
    }
}

pub(crate) fn leaf(m: &mut Model, seed: u32) {
    let stain = surface(
        "walnut",
        [0x814738, 0x58352c, 0x653c32, 0x583540][seed as usize % 4],
        31,
        8,
    );
    m.solid(v(0., 1.213, 0.), v(1.127, 2.416, 0.122));
    m.block(EBONY, v(0., 1.213, 0.), v(1.127, 2.416, 0.096), 0.007);
    for s in [-1., 1.] {
        m.block(
            stain,
            v(0.49 * s, 1.216, 0.045),
            v(0.129, 2.393, 0.039),
            0.003,
        );
    }
    for (y, h) in [(0.115, 0.2), (0.927, 0.136), (2.338, 0.14)] {
        m.block(stain, v(0., y, 0.045), v(0.853, h, 0.039), 0.003);
    }
    m.block(BRONZE, v(0., 0.088, 0.076), v(1.085, 0.128, 0.011), 0.003);
    for i in -3..=3 {
        for y in [0.035, 0.141] {
            m.oval(
                GOLD,
                v(i as f32 * 0.167, y, 0.082),
                v(0.004, 0.004, 0.002),
                7,
            );
        }
    }
    for (y, h) in [(0.535, 0.665), (1.63, 1.296)] {
        molding(m, y, 0.875, h, 0.06, 0.012, 0.005, GOLD);
        molding(m, y, 0.847, h - 0.028, 0.048, 0.057, 0.028, OAK);
        molding(m, y, 0.76, h - 0.115, 0.053, 0.011, 0.007, BRONZE);
        m.block(stain, v(0., y, 0.044), v(0.724, h - 0.141, 0.035), 0.013);
        molding(m, y, 0.672, h - 0.197, 0.061, 0.005, 0.002, INLAY);
        for s in [-1., 1.] {
            for d in [-1., 1.] {
                let p = v(s * 0.319, y + d * (h * 0.5 - 0.116), 0.063);
                m.rod(INLAY, p - V::X * (0.081 * s), p, 0.0026, 0.0026, 5);
                m.rod(INLAY, p - V::Y * (0.087 * d), p, 0.0026, 0.0026, 5);
            }
        }
    }
    // Brass sunray inlay rising cleanly above the door number plate.
    for i in -11..=11 {
        let a = i as f32 * 0.111;
        let d = v(a.sin(), a.cos(), 0.);
        let p = v(0., 1.848, 0.0635);
        let b = p + d * (0.215 - 0.003 * (i as f32).abs() + if i % 2 == 0 { 0.028 } else { 0. });
        m.rod(INLAY, p + d * 0.042, b, 0.0014, 0.0022, 5);
        m.oval(INLAY, b, v(0.0028, 0.0044, 0.0022), 6);
    }
    m.block(GOLD, v(0., 1.775, 0.072), v(0.32, 0.076, 0.016), 0.006);
    m.block(GLAZE, v(0., 1.775, 0.081), v(0.296, 0.058, 0.007), 0.002);
    m.apply(v(0.488, 1.053, 0.072), Quat::IDENTITY, escutcheon);
    for y in [0.255, 1.22, 2.18] {
        m.turn(
            GOLD,
            v(-0.565, y, 0.062),
            10,
            &[(0., -0.069), (0.012, -0.069), (0.012, 0.069), (0., 0.069)],
        );
    }
}
