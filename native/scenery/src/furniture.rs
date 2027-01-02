use crate::model::*;
use crate::tabletop::{self, bloom, drink, linen, plate, silver, spill, stem, votive};
const WOOD: Finish = surface("walnut", 0x734331, 33, 16);
const NAPERY: Finish = surface("table linen", 0xeddcc5, 82, 0);
const PIPING: Finish = surface("silk", 0xdcae7b, 47, 12);
/// Flowers in a centrepiece.
const HEADS: usize = 22;
fn velvet(seed: u32) -> Finish {
    surface(
        "velvet",
        [0x902443, 0x2f5368, 0x633851, 0x285659, 0x752340, 0xa56d58][seed as usize % 6],
        66,
        0,
    )
}
pub(crate) fn chair(m: &mut Model, seed: u32, shape: Form) {
    let textile = velvet(seed);
    let tall = shape.height;
    m.solid(v(0., 0.235, 0.), v(shape.width, 0.47, shape.depth));
    m.solid(v(0., 0.71, -0.215), v(0.455, tall - 0.47, 0.08));
    for side in [-1., 1.] {
        for face in [-1., 1.] {
            let p = v(0.213 * side, 0., 0.212 * face);
            let q = v(0.185 * side, 0.416, 0.174 * face);
            let bend = if face > 0. { 0.029 } else { -0.018 };
            let curve = [
                p,
                p + v(-0.04 * side, 0.16, -0.06 * face),
                q + v(0.02 * side, -0.128, bend),
                q,
            ];
            m.tube(WOOD, 10, 17, |t| {
                let r = 0.013 + t * 0.012 + 0.008 * (-(t - 0.84).powi(2) * 180.).exp();
                (bezier(curve, t), r)
            });
            m.rod(GOLD, p, p.lerp(curve[1], 0.29), 0.012, 0.016, 9);
            m.ring(GOLD, bezier(curve, 0.765), 0.025, 0.0037, 10);
            m.ring(GOLD, bezier(curve, 0.895), 0.03, 0.004, 10);
        }
        m.arc(
            WOOD,
            [
                v(0.188 * side, 0.39, -0.176),
                v(0.188 * side, 0.575, -0.196),
                v(0.13 * side, tall - 0.406, -0.211),
                v(0.176 * side, tall - 0.31, -0.223),
            ],
            0.019,
            0.015,
            10,
        );
    }
    let seat = |a: f32, r: f32| {
        let (s, c) = a.sin_cos();
        v(
            0.245 * round(s, 0.52) * (1. + 0.065 * c),
            0.,
            0.239 * round(c, 0.53),
        ) * r
    };
    m.grid(WOOD, 32, 4, true, |u, t| {
        seat(TAU * u, 0.965 + 0.032 * (t * PI).sin()) + V::Y * (0.364 + 0.055 * t)
    });
    m.grid(textile, 36, 12, true, |u, t| {
        let a = (t - 0.5) * PI;
        seat(TAU * u, a.cos().max(0.).powf(0.4)) + V::Y * (0.438 + round(a.sin(), 0.6) * 0.039)
    });
    for y in [0.373, 0.404, 0.44] {
        m.tube(if y > 0.42 { PIPING } else { GOLD }, 6, 36, |t| {
            (seat(TAU * t, 1.) + V::Y * y, 0.003)
        });
    }
    // Upholstered medallion, canted to match the lumbar curve.
    let z = -0.231;
    let o = v(0., tall - 0.234, z);
    let frame = |a: f32| {
        v(
            0.195 * a.cos(),
            0.215 * a.sin(),
            -0.021 * a.sin() + 0.028 * a.cos().powi(2),
        )
    };
    m.tube(WOOD, 10, 46, |t| (o + frame(t * TAU), 0.024));
    for (s, r) in [(1.06, 0.004), (0.94, 0.0038)] {
        m.tube(GOLD, 6, 46, |t| (o + frame(t * TAU) * s + V::Z * 0.017, r));
    }
    m.grid(textile, 44, 20, true, |u, t| {
        let a = (t - 0.5) * PI;
        let mut p = frame(u * TAU) * a.cos().abs().powf(0.56) * 0.942;
        let fold = (p.x * 45. + p.y * 32.).cos() + (p.x * 45. - p.y * 32.).cos();
        p.z = -0.096 * p.y
            + 0.75 * p.x * p.x
            + round(a.sin(), 0.6) * (0.033 - 0.0035 * fold.max(0.).powi(3));
        o + p
    });
    for i in -1..=1 {
        for j in -1..=1 {
            let x = i as f32 * PI / 45.;
            let y = j as f32 * PI / 32.;
            if (i + j) % 2 == 0 {
                m.oval(
                    PIPING,
                    o + v(x, y, 0.016 - 0.096 * y + 0.75 * x * x),
                    v(0.008, 0.006, 0.007),
                    7,
                );
            }
        }
    }
}

fn base(m: &mut Model, f: Form) {
    let top = f.height;
    let r = f.width / 2.;
    m.solid(v(0., top * 0.5, 0.), v(f.width, top, f.depth));
    let phase = f.variation * TAU;
    let hem = |u: f32, t: f32| {
        let a = TAU * u;
        // No two folds are as wide or as deep as each other. They hang from the
        // edge and stay under it, or a lamp above would pick out every crest.
        let k = a * 23. + phase + 1.1 * (a * 2. + phase).sin() + 0.8 * (a * 5.).sin();
        let deep = 0.7 + 0.3 * (a * 7. + 2. * phase).sin();
        let fold = (k.cos() * 0.038 + (2. * k).cos() * 0.012) * deep + 0.013 * (a * 9.).sin();
        radial(a) * (r - 0.023 + (1. - t).powf(0.7) * (fold - 0.052))
            + V::Y * mix(0.037 + fold * 0.3, top - 0.014, t)
    };
    m.grid(NAPERY, 224, 10, true, hem);
    m.turn(
        NAPERY,
        V::Y * top,
        128,
        &[
            (r - 0.023, -0.015),
            (r - 0.028, -0.007),
            (r - 0.044, -0.002),
            (r - 0.075, 0.),
            (0., 0.),
        ],
    );
    for y in [0.036, 0.058] {
        m.grid(PIPING, 224, 1, true, |u, t| {
            hem(u, y + 0.011 * t) + radial(TAU * u) * 0.0015
        });
    }
    tabletop::bowl(m, V::Y * top);
}

/// Local sockets and reusable meshes for the very same service as the
/// single, batched table. The bowl and cloth remain on the solid support.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TablePart {
    Base(u32),
    Plate,
    Silver(bool),
    Glass(bool),
    Flute,
    Salver,
    Stem,
    Shard,
    Wine,
    Linen(bool),
    Candle(u32, bool),
    Bloom(u32),
}

impl TablePart {
    fn draw(self, m: &mut Model, scale: f32) {
        match self {
            Self::Base(seed) => {
                let f = crate::form("table", seed).unwrap();
                base(m, f);
                remains(m, seed, f);
                layout(seed, f, |item| stems(m, f, item));
            }
            Self::Plate => plate(m),
            Self::Silver(knife) => silver(m, knife),
            Self::Glass(full) => drink(m, full),
            Self::Flute => tabletop::flute(m),
            Self::Salver => tabletop::salver(m),
            Self::Stem => stem(m),
            Self::Shard => tabletop::shard(m),
            Self::Wine => spill(m),
            Self::Linen(red) => linen(m, red),
            Self::Candle(i, lit) => votive(m, i, lit),
            Self::Bloom(seed) => m.dyed(scale, 0xffffff, |m| bloom(m, seed)),
        }
    }

    pub fn asset(self) -> crate::Asset {
        let mut m = Model::default();
        self.draw(&mut m, 1.);
        m.finish()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct TableItem {
    pub part: TablePart,
    pub at: V,
    pub rotation: Quat,
    pub scale: f32,
}

pub fn table_items(seed: u32) -> Vec<TableItem> {
    let mut items = Vec::new();
    layout(seed, crate::form("table", seed).unwrap(), |item| {
        items.push(item)
    });
    items
}

fn layout(seed: u32, f: Form, mut add: impl FnMut(TableItem)) {
    use TablePart::*;
    let c = V::Y * f.height;
    for i in 0..f.repeat {
        let n = seed.wrapping_add(i as u32);
        let yaw = Quat::from_rotation_y(i as f32 * TAU / f.repeat as f32);
        let p = V::Z * 0.905;
        for (part, offset) in [
            (Plate, V::ZERO),
            (Silver(true), -V::X * 0.202),
            (Silver(false), V::X * 0.202),
            (Glass(n.is_multiple_of(3)), v(-0.17, 0., -0.205)),
            (Linen(n.is_multiple_of(2)), V::Y * 0.035),
        ] {
            add(TableItem {
                part,
                at: c + yaw * (p + offset),
                rotation: if matches!(part, Linen(_)) {
                    yaw * Quat::from_rotation_y(0.41)
                } else {
                    yaw
                },
                scale: 1.,
            });
        }
    }
    for i in 0..4 {
        add(TableItem {
            part: Candle(i, true),
            at: c + radial(i as f32 * HALF_PI + PI / 4.) * 0.443,
            rotation: Quat::IDENTITY,
            scale: 1.,
        });
    }
    let mut rng = Random::new(seed);
    let dome = |p: V| p.with_y(0.428 - 2.71 * (p.x * p.x + p.z * p.z).min(0.0625));
    let mut heads: Vec<(V, f32)> = (0..HEADS)
        .map(|j| {
            let s = 0.225 * (j as f32 / HEADS as f32).sqrt();
            (
                dome(radial(j as f32 * 2.399963) * s),
                rng.span(0.052, 0.076),
            )
        })
        .collect();
    // They crowd against each other and never pass through.
    for _ in 0..16 {
        for i in 1..HEADS {
            for j in 0..i {
                let gap = heads[i].0 - heads[j].0;
                let need = 0.82 * (heads[i].1 + heads[j].1);
                let push = gap.normalize_or_zero() * (0.5 * (need - gap.length()).max(0.));
                heads[i].0 = dome(heads[i].0 + push);
                heads[j].0 = dome(heads[j].0 - push);
            }
        }
    }
    for (j, (at, scale)) in heads.into_iter().enumerate() {
        let out = at.with_y(0.);
        let lean = Quat::from_rotation_arc(V::Y, (V::Y + out * 5.4).normalize());
        add(TableItem {
            part: Bloom(j as u32 + seed % 64),
            at: c + at,
            rotation: lean * Quat::from_rotation_y(j as f32 * 2.399963),
            scale,
        });
    }
}

fn stems(m: &mut Model, f: Form, item: TableItem) {
    if let TablePart::Bloom(pick) = item.part {
        let bowl = V::Y * (f.height + 0.2);
        tabletop::stalk(m, bowl, item.at, item.rotation, pick as usize);
    }
}

/// Everything lying on the cloth that is not a loose piece of the service.
fn remains(m: &mut Model, seed: u32, f: Form) {
    let mut rng = Random::new(seed ^ 0x51);
    for i in 0..f.repeat {
        let yaw = Quat::from_rotation_y(i as f32 * TAU / f.repeat as f32);
        let seat = V::Y * f.height + yaw * (V::Z * 0.905);
        // The same seats that have wine in the glass.
        let used = seed.wrapping_add(i as u32).is_multiple_of(3);
        m.apply(seat, yaw, |m| tabletop::place(m, &mut rng, used));
    }
    m.apply(V::Y * f.height, Quat::IDENTITY, |m| {
        tabletop::dropped(m, &mut rng);
        // A single setting in the ballroom, occasional repeats in dreams.
        if !m.distant && seed % 11 == 2 {
            tabletop::curios(m);
        }
    });
}

pub(crate) fn table(m: &mut Model, seed: u32, f: Form) {
    base(m, f);
    remains(m, seed, f);
    layout(seed, f, |item| {
        stems(m, f, item);
        m.apply(item.at, item.rotation, |m| item.part.draw(m, item.scale));
    });
}

#[cfg(test)]
#[test]
fn loose_service_uses_every_part_of_the_intact_table_once() {
    use std::collections::BTreeMap;
    let counts = |assets: &[crate::Asset]| {
        let mut parts = BTreeMap::new();
        for p in assets.iter().flat_map(|a| &a.parts) {
            let key = (p.material.clone(), p.color.map(f32::to_bits));
            *parts.entry(key).or_insert(0) += p.indices.len();
        }
        parts
    };
    for seed in [0, 2, 11] {
        let table = crate::generate("table", seed).unwrap();
        let mut split = vec![TablePart::Base(seed).asset()];
        assert_eq!(split[0].boxes, table.boxes);
        for item in table_items(seed) {
            let mesh = item.part.asset();
            assert!(mesh.boxes.is_empty());
            split.push(mesh);
        }
        assert_eq!(counts(&split), counts(&[table]));
    }
}

// `Cover` in the game lets the foot of a new object stand on what lies less
// than 12 mm high. Paper or a petal above that keeps a clear patch from use.
#[cfg(test)]
#[test]
fn paper_and_petals_lie_low_enough_to_stand_something_on() {
    for seed in 0..40 {
        let top = crate::form("table", seed).unwrap().height;
        let mut seen = 0;
        for part in TablePart::Base(seed).asset().parts {
            if matches!(part.material.as_str(), "paper" | "handwriting" | "petal") {
                seen += 1;
                let high = part.vertices.iter().map(|v| v.position[1] - top);
                let high = high.fold(0., f32::max);
                assert!(high < 0.012, "{} on table {seed}: {high} m", part.material);
            }
        }
        assert!(seen > 2, "table {seed} has nothing lying on it");
    }
}
