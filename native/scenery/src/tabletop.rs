//! What stands on a laid table. Outlines stay inside the volumes that the
//! host's loose service collides with.
use crate::candles::taper;
use crate::flora::Flora;
use crate::model::*;

const DISH: Finish = surface("porcelain", 0xf7efe4, 17, 3);
const CLEAR: Finish = surface("cut glass", 0xf4f4f2, 5, 0).alpha(11);
/// Nearly opaque to the eye. To a sweep it must count as glass, not as a wall.
const CLARET: Finish = surface("claret", 0x5a0a1c, 12, 0).alpha(99);
const CHAMPAGNE: Finish = surface("claret", 0xf0c878, 12, 0);
const SALVER: Finish = surface("steel", 0xeeeae2, 13, 94);
const GLOW: Finish = surface("caustic", 0xffffff, 90, 0).alpha(5);
const RED_GLOW: Finish = surface("caustic", 0xb01020, 90, 0).alpha(5);
/// Where something stands on the cloth and keeps the light out.
pub(crate) const CONTACT: Finish = surface("caustic", 0x000000, 90, 0).alpha(5);
const WINE: Finish = surface("wine", 0x8c132e, 15, 2).alpha(87);
/// On the skin of a loaf U starts at 2 and V says how brown it baked.
const CRUST: Finish = surface("bread", 0xa9672f, 55, 0);
const CRUMB: Finish = surface("bread", 0xe8cfa0, 95, 0);
const PAPER: Finish = surface("paper", 0xf6f0e2, 86, 0);
/// Pen strokes. U counts letters and V crosses the line of writing.
pub(crate) const INK: Finish = surface("handwriting", 0x33231f, 70, 0).alpha(98);
/// From here on U is a character in book type instead, one unit for each.
const PRINTED: f32 = 1000.;
/// Whose evening it is, and three courses of a dish and its sides.
const MENU: [&str; 10] = [
    "mira and julian",
    "smoked trout from the lake",
    "horseradish cream",
    "pickled cucumber, dill",
    "saddle of venison",
    "juniper and red wine",
    "chestnuts, braised cabbage",
    "alpine cherry parfait",
    "kirsch and dark chocolate",
    "coffee for those who wake",
];
/// How much of the line's height a character takes along it.
fn advance(c: char) -> f32 {
    match c {
        ',' => 0.14,
        ' ' => 0.18,
        'i' | 'l' | 'j' => 0.21,
        't' | 'f' | 'r' | 's' => 0.245,
        'o' | 'e' | 'c' | 'v' | 'y' => 0.31,
        'm' | 'w' => 0.41,
        _ => 0.365,
    }
}
/// Centre a line of the hotel book type on a page. The baseline may curve
/// with the paper, so callers supply the page surface in metres.
pub(crate) fn imprint(m: &mut Model, text: &str, em: f32, page: impl Fn(f32, f32) -> V) {
    let mut x = -0.5 * em * text.chars().map(advance).sum::<f32>();
    for c in text.chars() {
        let wide = advance(c);
        if c != ' ' {
            let middle = PRINTED + f32::from(c as u8) + 0.5;
            m.mapped(INK, 1, 1, false, |u, t| {
                (
                    page(x + u * wide * em, t * em),
                    [middle + (u - 0.5) * wide / 0.42, t],
                )
            });
        }
        x += wide * em;
    }
}

/// How many letters fill a word this long, on a line this tall.
pub(crate) fn letters(long: f32, tall: f32) -> f32 {
    (long / (0.42 * tall)).round().max(2.)
}

/// A smooth vessel of revolution about Y.
fn thrown(m: &mut Model, finish: Finish, sides: usize, profile: &[(f32, f32)]) {
    // Every kink shows in the outline of a clear wall.
    let fine = if finish == CLEAR && !m.distant { 2 } else { 1 };
    let rows = (profile.len() - 2) * fine;
    m.grid(finish, sides, rows, true, |u, t| {
        let (r, y) = turned(profile, t);
        radial(TAU * u) * r + V::Y * y
    });
}

/// A forged shape through (z, x, half width, y, half thickness) stations.
fn forged(m: &mut Model, finish: Finish, stations: &[[f32; 5]]) {
    let last = stations.len() - 1;
    let sides = if m.distant { 10 } else { 14 };
    let rows = last * if m.distant { 1 } else { 3 };
    m.grid(finish, sides, rows, true, |u, t| {
        let x = t * last as f32;
        let i = (x as usize).min(last - 1);
        let f = x - i as f32;
        let s = f * f * (3. - 2. * f);
        let at = |k: usize, w: f32| mix(stations[i][k], stations[i + 1][k], w);
        let (b, a) = (u * TAU).sin_cos();
        v(
            at(1, s) + round(a, 0.8) * at(2, s),
            at(3, s) + round(b, 0.8) * at(4, s),
            at(0, f),
        )
    });
}

/// Down the outside from the rim, or up it, a stemmed glass is one skin: foot,
/// stem, bowl, a rolled rim and the inner wall.
const GOBLET: [(f32, f32); 27] = [
    (0., 0.0006),
    (0.032, 0.),
    (0.0352, 0.0009),
    (0.0348, 0.0024),
    (0.02, 0.0042),
    (0.008, 0.0085),
    (0.0038, 0.016),
    (0.0031, 0.03),
    (0.003, 0.06),
    (0.0034, 0.08),
    (0.0058, 0.0905),
    (0.014, 0.0975),
    (0.027, 0.106),
    (0.0378, 0.1195),
    (0.041, 0.135),
    (0.0406, 0.148),
    (0.0372, 0.168),
    (0.0324, 0.1815),
    (0.0316, 0.183),
    (0.0309, 0.1822),
    (0.0358, 0.168),
    (0.0393, 0.148),
    (0.0397, 0.135),
    (0.0364, 0.1205),
    (0.026, 0.1078),
    (0.013, 0.0998),
    (0., 0.0968),
];

/// Every loose piece needs an opaque part, which the host tracks it by.
fn gilt_line(m: &mut Model, r: f32, y: f32) {
    m.ring(GOLD, V::Y * y, r, 0.00055, 30);
}

pub(crate) fn drink(m: &mut Model, wine: bool) {
    thrown(m, CLEAR, 40, &GOBLET);
    gilt_line(m, 0.0317, 0.1828);
    gilt_line(m, 0.0349, 0.0016);
    // The bowl is a lens. The host finds where its light falls.
    let glow = if wine { RED_GLOW } else { GLOW };
    m.mapped(glow, 32, 5, true, |u, t| {
        let p = radial(u * TAU) * (0.17 * t);
        (p + V::Y * 0.0009, [p.x, p.z])
    });
    if !wine {
        return;
    }
    // The wine climbs the glass where it touches. V is how thin it gets.
    let fill = [
        (0., 0.0975, 0.),
        (0.012, 0.1003, 0.1),
        (0.0252, 0.1085, 0.2),
        (0.0354, 0.121, 0.25),
        (0.0386, 0.133, 0.45),
        (0.0392, 0.1402, 1.),
        (0.0378, 0.1388, 0.9),
        (0.035, 0.1382, 0.5),
        (0.028, 0.138, 0.2),
        (0., 0.138, 0.),
    ];
    let last = fill.len() - 1;
    m.mapped(CLARET, 32, last, true, |u, t| {
        let (r, y, thin) = fill[(t * last as f32).round() as usize];
        (radial(TAU * u) * r + V::Y * y, [u, thin])
    });
    // Somebody has drunk from this one.
    let print = surface("lipstick", 0xb9515f, 62, 0).alpha(58);
    for (a, width, low) in [(0.5, 0.2, 0.0052), (0.54, 0.17, 0.0108)] {
        m.grid(print, 18, 4, false, |u, t| {
            let s = 2. * u - 1.;
            let y = 0.1816 - low + 0.0042 * (1. - s * s) * (t - 0.4);
            let r = 0.0324 + (0.1815 - y) * 0.36 + 0.0002;
            radial(a + s * width) * r + V::Y * y
        });
    }
}

/// A tulip flute of champagne, held at the origin by its stem.
const TULIP: [(f32, f32); 27] = [
    (0., -0.0612),
    (0.031, -0.062),
    (0.0335, -0.0611),
    (0.033, -0.0597),
    (0.018, -0.0578),
    (0.0075, -0.0535),
    (0.0036, -0.046),
    (0.0027, -0.03),
    (0.0026, 0.02),
    (0.003, 0.045),
    (0.0055, 0.0575),
    (0.0115, 0.068),
    (0.019, 0.082),
    (0.0245, 0.1),
    (0.0272, 0.122),
    (0.027, 0.14),
    (0.0252, 0.16),
    (0.024, 0.1705),
    (0.0234, 0.1715),
    (0.0228, 0.1706),
    (0.024, 0.16),
    (0.0258, 0.14),
    (0.026, 0.122),
    (0.0233, 0.1008),
    (0.0178, 0.0835),
    (0.0102, 0.0705),
    (0., 0.0675),
];

pub(crate) fn flute(m: &mut Model) {
    thrown(m, CLEAR, 36, &TULIP);
    gilt_line(m, 0.0235, 0.1713);
    let fill = [
        (0., 0.0682, 0.),
        (0.0098, 0.0712, 0.),
        (0.0174, 0.0841, 0.1),
        (0.0229, 0.1013, 0.15),
        (0.0255, 0.122, 0.3),
        (0.0256, 0.1338, 1.),
        (0.0245, 0.1324, 0.9),
        (0.022, 0.1317, 0.5),
        (0.016, 0.1315, 0.2),
        (0., 0.1315, 0.),
    ];
    let last = fill.len() - 1;
    m.mapped(CHAMPAGNE, 30, last, true, |u, t| {
        let (r, y, thin) = fill[(t * last as f32).round() as usize];
        (radial(TAU * u) * r + V::Y * y, [u, thin])
    });
}

/// A waiter's silver salver, raised at the rim and chased with two lines.
pub(crate) fn salver(m: &mut Model) {
    thrown(
        m,
        SALVER,
        56,
        &[
            (0., 0.0104),
            (0.1, 0.0104),
            (0.194, 0.0104),
            (0.206, 0.0118),
            (0.221, 0.0196),
            (0.231, 0.0242),
            (0.2365, 0.0248),
            (0.2368, 0.0226),
            (0.226, 0.0165),
            (0.21, 0.0058),
            (0.195, 0.002),
            (0.1, 0.001),
            (0., 0.001),
        ],
    );
    for (r, y) in [(0.236, 0.0246), (0.186, 0.0106), (0.128, 0.0106)] {
        m.ring(GOLD, V::Y * y, r, 0.0011, 56);
    }
}

/// The foot and stem that stay when the bowl breaks off.
pub(crate) fn stem(m: &mut Model) {
    thrown(m, CLEAR, 30, &GOBLET[..12]);
    gilt_line(m, 0.0349, 0.0016);
    m.grid(CLEAR, 14, 2, true, |u, t| {
        let a = u * TAU;
        let jag = 0.0022 * (3. * a).sin() + 0.0016 * (7. * a + 1.).sin();
        radial(a) * mix(0.0125, 0.004, t) + V::Y * (0.0945 + jag * (1. - t) - 0.004 * t)
    });
}

/// A fifth of the bowl, with the same curved rim as the glass.
pub(crate) fn shard(m: &mut Model) {
    let side = |u: f32, t: f32| {
        let r = mix(0.012, 0.032, t) + 0.021 * (t * PI).sin();
        let crack = 0.004 * (u * 21.).sin() * (1. - t);
        radial((u - 0.5 + crack) * TAU / 5.) * r + V::Y * (0.085 * t)
    };
    m.grid(CLEAR, 8, 9, false, side);
    m.tube(GOLD, 5, 8, |u| (side(u, 1.), 0.0008));
}

pub(crate) fn spill(m: &mut Model) {
    let edge = |a: f32| {
        radial(a) * v(0.064, 0., 0.116) * (1. + 0.16 * (5. * a).sin() + 0.08 * (9. * a).cos())
    };
    m.grid(WINE.alpha(66), 42, 1, true, |u, t| edge(u * TAU) * t);
    m.grid(WINE.alpha(32), 42, 1, true, |u, t| {
        edge(u * TAU) * (1. + t * 0.12)
    });
    for (x, z, r) in [
        (0.042, 0.141, 0.012),
        (-0.01, 0.163, 0.007),
        (-0.05, 0.119, 0.009),
        (0.08, 0.057, 0.006),
    ] {
        m.grid(WINE.alpha(62), 9, 1, true, |u, t| {
            v(x, 0., z) + radial(u * TAU) * (r * t)
        });
    }
}

/// The dark line around the foot of anything solid, `r` wide at the cloth.
/// V fades it out.
fn contact(m: &mut Model, r: f32, reach: f32) {
    m.mapped(CONTACT, 40, 3, true, |u, t| {
        (
            radial(u * TAU) * (r - 0.006 + (reach + 0.006) * t) + V::Y * 0.0007,
            [0., 1. - t],
        )
    });
}

pub(crate) fn plate(m: &mut Model) {
    contact(m, 0.135, 0.062);
    // A gilt charger under a porcelain plate with a turned foot.
    thrown(
        m,
        GOLD,
        64,
        &[
            (0., 0.0014),
            (0.104, 0.0012),
            (0.118, 0.002),
            (0.15, 0.0105),
            (0.17, 0.0155),
            (0.1772, 0.0182),
            (0.1772, 0.0208),
            (0.1725, 0.0214),
            (0.15, 0.0166),
            (0.118, 0.0076),
            (0.10, 0.006),
            (0., 0.006),
        ],
    );
    if !m.distant {
        for i in 0..52 {
            let d = radial(TAU * i as f32 / 52.);
            m.oval(
                GOLD,
                d * 0.1728 + V::Y * 0.0212,
                v(0.0036, 0.0019, 0.0036),
                4,
            );
        }
    }
    // Contacts and flames expect the food to sit 20 mm above the cloth.
    let rim = [(0.1475, 0.0325), (0.122, 0.0274), (0.104, 0.0213)];
    thrown(
        m,
        DISH,
        72,
        &[
            (0., 0.0125),
            (0.058, 0.0125),
            (0.0605, 0.0066),
            (0.067, 0.0066),
            (0.069, 0.0134),
            (0.10, 0.0172),
            (0.125, 0.0244),
            (0.152, 0.0292),
            (0.1562, 0.0306),
            (0.1545, 0.0328),
            rim[0],
            rim[1],
            rim[2],
            (0.096, 0.02),
            (0., 0.02),
        ],
    );
    // Hand painting follows the slope of the rim.
    let glaze = |r: f32| {
        let t = (rim[0].0 - r) / (rim[0].0 - rim[1].0);
        mix(rim[0].1, rim[1].1, t) + 0.0004
    };
    for (a, b) in [(0.1255, 0.1268), (0.1438, 0.1476)] {
        m.grid(GOLD, 72, 1, true, |u, t| {
            let r = mix(b, a, t);
            radial(TAU * u) * r + V::Y * glaze(r)
        });
    }
    if m.distant {
        return;
    }
    let (green, rose) = (
        surface("glaze", 0x4f6e55, 24, 0),
        surface("glaze", 0xb7566a, 24, 0),
    );
    for i in 0..48 {
        let a = TAU * i as f32 / 48.;
        let lean = if i % 2 == 0 { 0.045 } else { -0.045 };
        let finish = if i % 6 == 0 { rose } else { green };
        m.grid(finish, 2, 2, false, |u, t| {
            let half = 0.012 * (PI * (0.08 + 0.84 * t)).sin() * (2. * u - 1.);
            let r = 0.1395 - 0.0082 * t;
            radial(a + half + lean * t) * r + V::Y * glaze(r)
        });
    }
}

pub(crate) fn silver(m: &mut Model, knife: bool) {
    if knife {
        // A thin blade with a straight back, a bolster and a pistol handle.
        forged(
            m,
            STEEL,
            &[
                [-0.108, -0.0055, 0.0004, 0.0036, 0.0003],
                [-0.104, -0.0048, 0.0034, 0.0036, 0.0006],
                [-0.090, -0.0026, 0.0068, 0.0036, 0.0008],
                [-0.050, -0.0012, 0.0086, 0.0036, 0.0010],
                [-0.012, -0.0010, 0.0080, 0.0037, 0.0011],
                [-0.004, 0., 0.0048, 0.0039, 0.0030],
                [0.002, 0., 0.0054, 0.0040, 0.0037],
                [0.008, 0., 0.0044, 0.0039, 0.0032],
                [0.050, 0., 0.0056, 0.0040, 0.0036],
                [0.086, 0.0006, 0.0078, 0.0042, 0.0040],
                [0.099, 0.0012, 0.0074, 0.0042, 0.0037],
                [0.1035, 0.0014, 0.0004, 0.0042, 0.0004],
            ],
        );
        return;
    }
    forged(
        m,
        STEEL,
        &[
            [-0.058, 0., 0.0102, 0.0034, 0.0012],
            [-0.047, 0., 0.0124, 0.0027, 0.0014],
            [-0.034, 0., 0.0118, 0.0030, 0.0016],
            [-0.020, 0., 0.0066, 0.0052, 0.0019],
            [-0.006, 0., 0.0033, 0.0079, 0.0022],
            [0.020, 0., 0.0030, 0.0092, 0.0022],
            [0.050, 0., 0.0041, 0.0081, 0.0022],
            [0.078, 0., 0.0066, 0.0051, 0.0020],
            [0.094, 0., 0.0081, 0.0028, 0.0018],
            [0.101, 0., 0.0062, 0.0022, 0.0015],
            [0.1035, 0., 0.0004, 0.0021, 0.0003],
        ],
    );
    for i in 0..4 {
        let x = (i as f32 - 1.5) * 0.0062;
        m.tube(STEEL, 7, if m.distant { 2 } else { 6 }, |t| {
            let p = v(
                x * (1. - 0.05 * t),
                0.0034 + 0.0085 * t * t,
                -0.054 - 0.047 * t,
            );
            (p, 0.0019 * (1. - 0.62 * t * t))
        });
    }
}

/// A napkin drawn through its ring, so the pleats fan out at both ends.
pub(crate) fn linen(m: &mut Model, red: bool) {
    let cloth = surface("linen", if red { 0x86203a } else { 0xeddcc5 }, 84, 0);
    let (w, h) = if m.distant { (20, 6) } else { (40, 13) };
    for layer in [0., 1.] {
        m.grid(cloth, w, h, false, |u, t| {
            let s = 2. * u - 1.;
            // Front to back, so the upper side of the cloth faces up.
            let z = (0.5 - t) * (0.212 - 0.012 * layer);
            let pinch = (-(z / 0.032).powi(2)).exp();
            let half = mix(0.0425, 0.0155, pinch) * (1. - 0.05 * layer);
            let deep = mix(0.0048, 0.0068, pinch);
            let slack = 0.7 * (z * 23. + 2. * layer).sin();
            let fold = (s * 14.5 + slack + 2.3 * layer).cos();
            // The free corners sink onto the plate.
            let sink = 1. - 0.6 * (z.abs() / 0.106).powi(3);
            let y = 0.0012 + (0.0085 + 0.007 * layer + 0.007 * pinch) * sink;
            let edge = 0.0022 * (s * 9. + 5. * layer).sin() * (z.abs() / 0.106).powi(6);
            v(
                s * half,
                y + deep * fold * (0.55 + 0.45 * sink),
                z + edge * z.signum(),
            )
        });
    }
    let ring = |a: f32, r: f32, z: f32| v(r * a.cos(), 0.0232 + r * a.sin(), z);
    let sides = if m.distant { 14 } else { 26 };
    m.grid(GOLD, sides, 10, true, |u, t| {
        let (b, a) = (t * TAU).sin_cos();
        let bead = 0.0009 * (b.abs() - 0.5).max(0.) * 2.;
        ring(
            -u * TAU,
            0.0203 + round(a, 0.7) * 0.0011 + bead,
            0.0072 * round(b, 0.7),
        )
    });
}

/// A lobed silver-gilt bowl on a turned foot, for the centrepiece.
pub(crate) fn bowl(m: &mut Model, c: V) {
    m.apply(c, Quat::IDENTITY, |m| contact(m, 0.136, 0.045));
    let profile = [
        (0., 0.001),
        (0.128, 0.),
        (0.137, 0.001),
        (0.139, 0.007),
        (0.132, 0.013),
        (0.118, 0.016),
        (0.092, 0.026),
        (0.056, 0.046),
        (0.038, 0.072),
        (0.034, 0.086),
        (0.046, 0.092),
        (0.047, 0.10),
        (0.036, 0.106),
        (0.046, 0.115),
        (0.098, 0.13),
        (0.146, 0.158),
        (0.164, 0.192),
        (0.157, 0.222),
        (0.158, 0.229),
        (0.172, 0.236),
        (0.174, 0.242),
        (0.167, 0.244),
        (0.154, 0.234),
        (0.15, 0.2),
        (0., 0.2),
    ];
    let (w, h) = if m.distant { (64, 23) } else { (120, 69) };
    m.grid(BRONZE, w, h, true, |u, t| {
        let (r, y) = turned(&profile, t);
        let a = u * TAU;
        let belly = ((y - 0.118) / 0.098).clamp(0., 1.);
        let lobes = (PI * belly).sin() * (a * 10.).cos().abs().sqrt() * 0.009;
        let petals = (-((y - 0.03) / 0.016).powi(2)).exp() * 0.004 * (a * 16.).cos().abs();
        let outside = f32::from(t < 0.8);
        c + radial(a) * (r + (lobes + petals) * outside) + V::Y * y
    });
}

pub(crate) fn votive(m: &mut Model, i: u32, lit: bool) {
    contact(m, 0.066, 0.026);
    thrown(
        m,
        GOLD,
        44,
        &[
            (0., 0.001),
            (0.062, 0.),
            (0.0685, 0.0008),
            (0.0695, 0.0034),
            (0.0665, 0.0066),
            (0.0615, 0.0072),
            (0.0585, 0.0105),
            (0.0525, 0.0135),
            (0.0508, 0.0125),
            (0.0475, 0.0155),
            (0.0455, 0.0235),
            (0.0435, 0.0245),
            (0.041, 0.0205),
            (0., 0.0205),
        ],
    );
    let tall = 0.155 + 0.023 * (i % 2) as f32;
    taper(m, V::Y * 0.02, 0.04, tall, i, lit);
    // A blown chimney with a fire-polished lip and a wall you can see.
    thrown(
        m,
        CLEAR,
        40,
        &[
            (0.0528, 0.0135),
            (0.0545, 0.0135),
            (0.0552, 0.03),
            (0.055, 0.12),
            (0.0548, 0.20),
            (0.0556, 0.2205),
            (0.0562, 0.2245),
            (0.0552, 0.226),
            (0.0538, 0.2245),
            (0.0532, 0.2205),
            (0.0526, 0.20),
            (0.0528, 0.12),
            (0.0528, 0.0135),
        ],
    );
}

/// One head of the centrepiece, one unit in radius.
pub(crate) fn bloom(m: &mut Model, seed: u32) {
    let hex = [0xf2b9ae, 0xc9606a, 0xfaead2, 0x9c2440, 0xf0c3b4, 0xf7e6d6][seed as usize % 6];
    let kind = match seed % 7 {
        0 | 3 | 5 => Flora::Rose(1 + (seed / 7 % 3) as u8),
        1 => Flora::Peony((seed / 7 % 3) as u8),
        2 | 6 => Flora::Ranunculus((seed / 7 % 2) as u8),
        _ => Flora::Rose((seed / 7 % 4) as u8),
    };
    let level = usize::from(m.distant);
    m.dyed(1., hex, |m| kind.draw(m, level));
    if matches!(kind, Flora::Rose(3) | Flora::Peony(2)) {
        m.dyed(1., 0xe3a53c, |m| Flora::Stamens.draw(m, level));
    }
}

/// The stalk of one head, from inside the bowl, and a leaf in the gap by it.
pub(crate) fn stalk(m: &mut Model, bowl: V, head: V, turn: Quat, pick: usize) {
    let green = surface("leaf", 0x44603a, 57, 0);
    let out = (head - bowl).with_y(0.);
    let foot = bowl + out * 0.45;
    let bend = [foot, foot + V::Y * 0.09, head - turn * V::Y * 0.11, head];
    m.tube(green, 5, if m.distant { 2 } else { 6 }, |t| {
        (bezier(bend, t), 0.0036 - 0.001 * t)
    });
    if pick.is_multiple_of(4) {
        return;
    }
    let level = usize::from(m.distant);
    let hex = [0x3d6230, 0x54782f, 0x2b4a38, 0x7e9184, 0x6f8f38][pick % 5];
    let kind = if pick % 5 == 3 {
        Flora::Eucalyptus
    } else {
        Flora::RoseLeaf
    };
    let a = pick as f32 * 2.399963 + 1.2;
    let lean = radial(a) * (0.35 + 2.2 * out.length()) + V::Y * 0.42;
    let look = Quat::from_rotation_arc(V::Z, lean.normalize());
    let spot = bowl + radial(a) * (0.6 * out.length() + 0.05) + V::Y * 0.02;
    m.apply(spot, look, |m| m.dyed(0.115, hex, |m| kind.draw(m, level)));
}

/// Half a dinner roll on its base, pulled apart along the plane X = 0.
fn torn(m: &mut Model, size: f32) {
    // From the middle of the base round the back of the loaf to its crown.
    let skin = |u: f32, t: f32| {
        let (b, a) = (PI * (t - 0.5)).sin_cos();
        let s = 2. * u - 1.;
        let (z, x) = (s * PI / 2.).sin_cos();
        let lump = 1. + 0.03 * (3. * z + 5. * b).sin() + 0.025 * (4. * x - 3. * b).cos();
        let r = 0.035 * round(a.max(0.), 0.8) * lump;
        let y = if b > 0. {
            0.0144 + 0.026 * b * lump
        } else {
            0.0008 + 0.0136 * (1. + b).powi(2)
        };
        // The skin gives way in steps, never along a line.
        let rip = 0.0022 * (17. * t + 2. * s).sin() + 0.0014 * (41. * t - s).sin();
        v(rip * s.powi(6) - r * x, y, r * z) * size
    };
    let (w, h) = if size > 0.6 { (26, 16) } else { (14, 9) };
    m.mapped(CRUST, w, h, false, |u, t| {
        let p = skin(u, t);
        (p, [2. + u, p.y / (0.0404 * size)])
    });
    // The crumb starts on the broken edge and stands out in soft lumps.
    m.grid(CRUMB, w - 8, h, false, |u, t| {
        let (a, b) = (skin(1., t), skin(0., t));
        let p = a.lerp(b, u) / size;
        let swell = (PI * u).sin().max(0.).sqrt() * (PI * t).sin();
        let lump = 0.0045
            + 0.0022 * (p.z * 330. + 1.).sin() * (p.y * 290.).cos()
            + 0.0013 * (p.z * 700. + p.y * 410.).sin();
        (p + V::X * swell * lump) * size
    });
}

/// What a guest leaves on the cloth. The frame is a seat, +Z toward the chair.
pub(crate) fn place(m: &mut Model, rng: &mut Random, used: bool) {
    // A folded menu lies behind each plate, sprung a little open. It has to
    // stay low, because nothing here gives way to what flies over the cloth.
    let turn = Quat::from_rotation_y(rng.span(-0.5, 0.5));
    let spring = rng.span(0.007, 0.0105);
    m.apply(v(0.055, 0., -0.225), turn, |m| {
        let leaf = |u: f32, t: f32, open: f32, lift: f32| {
            let y = 0.0011 + open * u.powf(1.5) * (1. - 0.25 * t) + lift;
            v((u - 0.5) * 0.086, y, (0.5 - t) * 0.118)
        };
        m.grid(PAPER, 1, 1, false, |u, t| leaf(u, t, 0., -0.0004));
        m.grid(PAPER, 6, 2, false, |u, t| leaf(u, t, spring, 0.));
        if m.distant {
            return;
        }
        let mut line = |finish: Finish, x: f32, y: f32, half: f32, tall: f32| {
            m.grid(finish, 2, 1, false, |u, t| {
                leaf(0.5 + x + (u - 0.5) * half, y + t * tall, spring, 0.0004)
            });
        };
        line(GOLD, 0., 0.955, 0.92, 0.006);
        line(GOLD, 0., 0.04, 0.92, 0.006);
        for (i, text) in MENU.iter().enumerate() {
            // Each dish is set larger than its sides.
            let tall = if i % 3 == 1 || i == 0 { 0.056 } else { 0.046 };
            let y = 0.84 - 0.062 * i as f32 - 0.045 * i.div_ceil(3) as f32;
            imprint(m, text, tall * 0.118, |x, h| {
                leaf(0.5 + x / 0.086, y + h / 0.118, spring, 0.0004)
            });
        }
    });
    if !used || m.distant {
        return;
    }
    // Torn bread, its crumbs and the ring under a glass set down wet.
    let bread = v(-0.245, 0., 0.045);
    let knob = rng.span(0., TAU);
    m.apply(bread, Quat::from_rotation_y(knob), |m| torn(m, 1.));
    // A morsel off it lies on its crust.
    let morsel = bread + radial(knob + 0.7) * 0.052 + V::Y * 0.0155;
    let tipped = Quat::from_rotation_y(knob + 0.9) * Quat::from_rotation_z(1.2);
    m.apply(morsel, tipped, |m| torn(m, 0.45));
    for i in 0..34 {
        let near = if i % 3 == 0 { bread } else { v(-0.1, 0., 0.16) };
        let p = near + radial(rng.span(0., TAU)) * (0.11 * rng.unit() + 0.02);
        let size = rng.span(0.0007, 0.0024);
        let finish = if i % 4 == 0 { CRUST } else { CRUMB };
        m.oval(finish, p + V::Y * size * 0.6, v(1.2, 0.7, 0.9) * size, 4);
    }
    let stain = WINE.alpha(30);
    let at = v(-0.14 + rng.span(-0.02, 0.02), 0.0011, -0.28);
    m.grid(stain, 40, 1, true, |u, t| {
        let a = u * TAU;
        let wet = 0.0016 + 0.0013 * (a + knob).sin() + 0.0005 * (7. * a).sin();
        at + radial(a) * (0.0335 + wet * (1. - 2. * t))
    });
}

/// Petals that dropped from the centrepiece onto the cloth.
pub(crate) fn dropped(m: &mut Model, rng: &mut Random) {
    let level = if m.distant { 2 } else { 0 };
    for i in 0..9 {
        let p = radial(rng.span(0., TAU)) * rng.span(0.2, 0.62) + V::Y * 0.0008;
        let turn = Quat::from_rotation_y(rng.span(0., TAU));
        let hex = [0xf2b9ae, 0xc9606a, 0xfaead2, 0x9c2440][i % 4];
        let size = rng.span(0.017, 0.025);
        m.apply(p, turn, |m| {
            m.dyed(size, hex, |m| Flora::Fallen(i as u8 % 5).draw(m, level));
        });
    }
}

/// A polished bell, undercut at the shoulder. The steel point alone touches
/// the linen. Keep the two sharp lips separate from the broad curved flank.
fn totem_top(m: &mut Model) {
    m.turn(
        surface("steel", 0x79777a, 27, 82),
        V::ZERO,
        24,
        &[
            (0., 0.),
            (0.0008, 0.0007),
            (0.0022, 0.005),
            (0.005, 0.009),
            (0.010, 0.013),
            (0.016, 0.016),
            (0.022, 0.018),
            (0.023, 0.0188),
        ],
    );
    m.turn(
        STEEL,
        V::ZERO,
        24,
        &[
            (0.023, 0.0188),
            (0.023, 0.0206),
            (0.0222, 0.0212),
            (0.0205, 0.0212),
            (0.0202, 0.022),
            (0.014, 0.023),
            (0.008, 0.0245),
            (0.004, 0.027),
            (0.0032, 0.029),
            (0.0027, 0.042),
            (0.0036, 0.044),
            (0.0036, 0.0458),
            (0.0029, 0.0465),
            (0., 0.0465),
        ],
    );
}

fn loaded_die(m: &mut Model) {
    let enamel = surface("porcelain", 0xb21029, 18, 4);
    let centre = V::Y * 0.013;
    m.block(enamel, centre, V::splat(0.026), 0.0022);
    // Opposite faces sum to seven. The ace is weighted down, flat on the cloth.
    for (n, face) in [(6, V::Y), (2, V::X), (5, -V::X), (3, V::Z), (4, -V::Z)] {
        let turn = Quat::from_rotation_arc(V::Y, face);
        m.apply(centre + face * 0.013, turn, |m| {
            for x in -1..=1 {
                for z in -1..=1 {
                    if match n {
                        2 => x == z && x != 0,
                        3 => x == z,
                        4 => x * z != 0,
                        5 => x * z != 0 || (x == 0 && z == 0),
                        _ => x != 0,
                    } {
                        let at = v(x as f32, 0., z as f32) * 0.0069;
                        m.grid(DISH, 10, 1, true, |u, t| {
                            at + radial(TAU * u) * ((1. - t) * 0.0021) + V::Y * 0.00016
                        });
                    }
                }
            }
        });
    }
}

fn bishop_totem(m: &mut Model) {
    m.turn(
        GOLD,
        V::ZERO,
        16,
        &[
            (0., 0.),
            (0.012, 0.),
            (0.014, 0.0015),
            (0.014, 0.004),
            (0.012, 0.005),
            (0.0125, 0.007),
            (0.010, 0.009),
            (0.007, 0.012),
            (0.0045, 0.021),
            (0.004, 0.029),
            (0.009, 0.031),
            (0.009, 0.033),
            (0.006, 0.034),
            (0.007, 0.036),
            (0.005, 0.037),
            (0.008, 0.040),
            (0.009, 0.044),
            (0.008, 0.048),
            (0.005, 0.053),
            (0.0015, 0.057),
            (0., 0.057),
        ],
    );
    m.oval(GOLD, V::Y * 0.058, V::splat(0.0027), 10);
    // Patinated diagonal cut following the curve of the mitre.
    m.grid(BRONZE, 1, 8, false, |u, t| {
        let y = 0.043 + 0.010 * t;
        let x = 0.0015 * (u - 0.5) + 0.006 * t - 0.002;
        let r = 0.009 - 0.25 * (y - 0.044).abs() - 0.35 * (y - 0.048).max(0.);
        v(x, y, (r * r - x * x).max(0.).sqrt() + 0.0002)
    });
}

/// One place by the wineglass, clear of the charger and sprung menu.
pub(crate) fn curios(m: &mut Model) {
    m.apply(v(-0.072, 0., 0.665), Quat::IDENTITY, totem_top);
    m.apply(
        v(-0.037, 0., 0.685),
        Quat::from_rotation_y(-0.36),
        loaded_die,
    );
    m.apply(v(-0.119, 0., 0.657), Quat::IDENTITY, bishop_totem);
}

#[cfg(test)]
#[test]
fn curios_are_grounded_and_clear_the_place_setting() {
    let mut m = Model::default();
    curios(&mut m);
    let asset = m.finish();
    let vertices = asset.parts.iter().flat_map(|p| &p.vertices);
    assert!((1..1600).contains(&vertices.clone().count()));
    let mut feet = [false; 3];
    for vertex in vertices {
        let p = V::from_array(vertex.position);
        assert!((0.0..0.062).contains(&p.y));
        let foot = p.with_y(0.);
        assert!(foot.distance(V::Z * 0.905) > 0.178);
        assert!(foot.distance(v(-0.17, 0., 0.70)) > 0.044);
        assert!(foot.distance(v(0.055, 0., 0.68)) > 0.074);
        if p.y == 0. {
            let i = if p.x < -0.098 {
                0
            } else if p.x < -0.05 {
                1
            } else {
                2
            };
            feet[i] = true;
        }
    }
    assert_eq!(feet, [true; 3]);
}
