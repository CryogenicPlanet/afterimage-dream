//! Soft banks belonging to the crossing. A rooted clump is one reed
//! instance, including the leaves, stems and corollas above it.
use super::*;
use std::f32::consts::TAU;
use understory::{blade, radial, stem, vertex};

const ANEMONE: u8 = 3;
const SPIRE: u8 = 4;
const GRASS: u8 = 5;

// The inner lip starts under a raised pollen disk. Each petal has a
// cupped edge, a broader shoulder and a slight twist.
fn flower(m: &mut Part, head: Vec3, axis: Vec3, size: f32, angle: f32, petals: u32) {
    let u = axis.any_orthonormal_vector();
    let v = axis.cross(u);
    let ray = |i: u32| {
        let (s, c) = (angle + TAU * i as f32 / petals as f32).sin_cos();
        (u * s + v * c) * size
    };
    // Adjacent petals share the notch between their shoulders.
    let center = m.vertices.len() as u32;
    let steps = if petals == 7 { 4 } else { 3 };
    vertex(m, head, axis, [2.5, 0.]);
    for i in 0..petals {
        let d = ray(i);
        let w = d.cross(axis);
        let lift = if i % 2 == 0 { 0.29 } else { 0.42 };
        vertex(
            m,
            head + (d + ray((i + petals - 1) % petals)) * 0.316 + axis * (size * 0.12),
            axis - d / size * 0.42,
            [2.5, 0.48],
        );
        for sign in [-1., 1.] {
            let side = w * sign * (7. / petals as f32);
            vertex(
                m,
                head + d * 0.913 + side * 0.276 + axis * (size * (lift + sign * 0.055)),
                axis - side * (0.73 / size) + d * (0.24 / size),
                [2.5 + 0.5 * sign, 1.],
            );
        }
        let a = center + 1 + i * steps;
        let b = center + 1 + (i + 1) % petals * steps;
        m.indices
            .extend([center, a, a + 1, center, a + 1, a + 2, center, a + 2, b]);
        // The largest head has a second fold at the outer lip.
        if steps == 4 {
            vertex(
                m,
                head + d * 1.041 + axis * (size * (lift - 0.05)),
                axis + d * (0.48 / size),
                [2.5, 1.],
            );
            m.indices.extend([a + 1, a + 3, a + 2]);
        }
    }
    let k = m.vertices.len() as u32;
    vertex(m, head + axis * (size * 0.27), axis, [4.5, 1.]);
    for i in 0..petals {
        vertex(
            m,
            head + ray(i) * 0.32 + axis * (size * 0.046),
            axis + ray(i) / size,
            [4.5, 0.],
        );
        m.indices.extend([k, k + 1 + i, k + 1 + (i + 1) % petals]);
    }
}

// The flower spikes taper to buds. Lower bells open outwards and
// upwards along a spiral, rather than lying on a single flat fan.
fn spike(m: &mut Part, a: Vec3, b: Vec3, angle: f32) {
    for j in 0..8 {
        let t = j as f32 / 7.;
        let ray = radial(angle + 2.4 * j as f32);
        let center = a.lerp(b, t);
        let length = 0.137 - 0.081 * t;
        let side = Vec3::Y.cross(ray) * (length * 0.55);
        let tip = center + ray * length + Vec3::Y * 0.04;
        let k = m.vertices.len() as u32;
        for (p, s, h) in [
            (center, 0., 0.),
            (tip - side, -1., 0.72),
            (tip + side, 1., 0.72),
            (tip + Vec3::Y * 0.028 - ray * 0.013, 0., 1.),
        ] {
            vertex(
                m,
                p,
                ray + Vec3::Y * 0.85 + side * s / length,
                [2.5 + s * 0.5, h],
            );
        }
        m.indices.extend([0, 1, 3, 0, 3, 2, 0, 2, 1].map(|i| k + i));
    }
}

// A skirt of low, dark leaves holds the soil on the bank between
// clumps. The outer ring tucks back below the sampled ground.
fn cushion(m: &mut Part) {
    vertex(m, Vec3::Y * 0.128, Vec3::Y, [-1., 1.]);
    for i in 0..8 {
        let d = radial(i as f32 * TAU / 8.);
        let edge = d * (0.56 + 0.29 * noise(i + 93));
        vertex(m, edge - Vec3::Y * 0.085, Vec3::Y + d, [-1., 0.]);
        m.indices.extend([0, 1 + i, 1 + (i + 1) % 8]);
    }
}

pub(in crate::vista) fn clump(kind: u8) -> Asset {
    let mut m = surface("sedge");
    let r = |i: u32| noise(i * 173 + kind as u32 * 13011);
    let root = -Vec3::Y * 0.088;
    let grass = kind == GRASS;
    if grass {
        cushion(&mut m);
        // Trailing rosettes break up the lower edge of each mound.
        for i in 0..9 {
            let d = radial(i as f32 * 2.4);
            let side = Vec3::Y.cross(d);
            blade(
                &mut m,
                d * 0.187,
                d * (0.49 + r(527 + i) * 0.24) + Vec3::Y * (0.16 + r(601 + i) * 0.09),
                d * (0.68 + r(655 + i) * 0.39) + Vec3::Y * (0.07 + r(707 + i) * 0.145),
                side * 0.067,
            );
        }
    }
    for j in 0..if grass { 16 } else { 5 } {
        let i = 7 * j;
        let dir = radial(2.4 * j as f32 + r(i));
        let side = dir.cross(Vec3::Y);
        let length = 0.39 + r(i + 1) * 0.61;
        let h = (1.07 - 0.65 * length + r(i + 2) * 0.16) * if grass { 0.92 } else { 0.49 };
        let width = (0.68 + 0.52 * r(i + 3)) * if grass { 0.023 } else { 0.073 };
        let foot = if grass {
            root + dir * (length * 0.46)
        } else {
            root + dir * 0.102
        };
        let knee = dir * (length * if grass { 0.68 } else { 0.41 })
            + Vec3::Y * (h * 0.72 + length * 0.062);
        let tip = dir * length + Vec3::Y * (h - r(i + 5) * 0.084) + side * (r(i + 4) - 0.5) * 0.39;
        if grass {
            let k = m.vertices.len() as u32;
            let n = dir + Vec3::Y * 0.57;
            vertex(&mut m, foot, n, [0.5, 0.]);
            vertex(&mut m, knee - side * width, n - side * 0.5, [0., 0.65]);
            vertex(&mut m, knee + side * width, n + side * 0.5, [1., 0.65]);
            vertex(&mut m, tip, dir * 0.37 + Vec3::Y, [0.5, 1.]);
            m.indices.extend([k, k + 1, k + 2, k + 2, k + 1, k + 3]);
        } else {
            blade(&mut m, foot, knee, tip, side * width);
        }
    }
    let stalks = match kind {
        ANEMONE => 3,
        SPIRE => 2,
        _ => 1,
    };
    for j in 0..stalks {
        let i = 210 + j * 13;
        let angle = 2.4 * j as f32 + r(i) * 1.24;
        let dir = radial(angle);
        let side = dir.cross(Vec3::Y);
        let tip = dir * (0.23 + r(i + 1) * 0.53) + Vec3::Y * (0.58 + 0.276 * r(i + 2));
        let elbow = tip * 0.43 + side * (r(i + 3) - 0.5) * 0.21;
        for w in [side, dir] {
            stem(&mut m, root, elbow, w * 0.014);
            stem(&mut m, elbow, tip, w * 0.011);
        }
        if !grass {
            blade(
                &mut m,
                elbow,
                elbow + dir * 0.15 + Vec3::Y * 0.068,
                elbow + dir * 0.31 + Vec3::Y * 0.094,
                side * 0.062,
            );
        }
        match kind {
            ANEMONE => flower(
                &mut m,
                tip,
                (Vec3::Y + dir * (0.19 + 1.41 * r(i + 4))).normalize(),
                0.16 + 0.071 * r(i + 5),
                angle,
                7 - j,
            ),
            SPIRE => spike(&mut m, elbow.lerp(tip, 0.35), tip, angle),
            _ => {
                let base = elbow.lerp(tip, 0.69);
                for w in [side, dir] {
                    let k = m.vertices.len() as u32;
                    let mid = base.lerp(tip, 0.38);
                    for (p, t) in [
                        (base, 0.),
                        (mid - w * 0.041, 0.38),
                        (mid + w * 0.041, 0.38),
                        (tip, 1.),
                    ] {
                        vertex(&mut m, p, dir + Vec3::Y, [6.5, t]);
                    }
                    m.indices.extend([k, k + 1, k + 2, k + 2, k + 1, k + 3]);
                }
            }
        }
    }
    Asset {
        parts: vec![m],
        ..Default::default()
    }
}

pub(super) fn plant(f: &Field, g: &mut Grid, out: &mut Vec<Instance>, x: f32, lots: &[Lot]) {
    // Related colours stay together for several metres, with just a few
    // paler flowers at the edges of a drift.
    let palettes = [
        [0xff3835, 0xff632c, 0xffb354],
        [0x8d59ff, 0xbd6cff, 0xf59fff],
        [0xff386f, 0xf868a6, 0xffb0a8],
        [0x6b91ff, 0x74c4ff, 0xd3ddff],
        [0xffb229, 0xffdd74, 0xfff5d2],
    ];
    for bank in [-1., 1.] {
        for along in [-1., 1.] {
            let id = f.seed
                ^ ((x + 125.) as u32 * 10513)
                ^ if bank < 0. { 8713 } else { 0 }
                ^ if along < 0. { 35327 } else { 0 };
            let warm = (bank < 0.) ^ (noise(f.seed ^ 751) < 0.5);
            let order = if warm {
                [0, 4, 0, 2, 1]
            } else {
                [3, 1, 2, 3, 4]
            };
            let gap = 1 + (noise(id ^ 3011) * 2.7) as u32;
            for j in 0..5 {
                let key = id ^ (j * 32143);
                let r = |k| noise(key ^ k);
                let center = 2.75 + j as f32 * 2.52 + 0.91 * (r(4) - 0.5);
                let run = 1.08 + 0.86 * r(7);
                let palette = palettes[order[j as usize]];
                let bright = if j == gap { 0.17 } else { 0.99 + r(11) * 0.13 };
                for k in 0..if j == gap { 10 } else { 20 } {
                    let q = |n: u32| r(151 + k * 157 + n);
                    let grass = k < 8;
                    let t = if grass {
                        (k as f32 + q(1) * 0.55 - 3.78) * 0.275
                    } else {
                        (q(0) + q(1) - 1.) * 1.21
                    };
                    let u = x + along * (center + t * if grass { 1.42 } else { run });
                    let (z, w) = f.river(u);
                    // Natural banks have a low shelf below the nominal quay.
                    // Follow the waterline over that shelf and let the rear
                    // of a drift spread into the meadow, clear of any walk.
                    let edge = vec2(u, z + bank * w);
                    let open = 1. - fade(0.025, 0.13, f.town(edge));
                    let toe = ((f.sea - g.sample(edge)) * 0.83).clamp(-0.48, 0.61);
                    let reach = if grass {
                        0.36 + q(2) * 0.36
                    } else {
                        0.285 + q(2) * 0.505
                    };
                    // Occasional low sprays sit just above the water.
                    let low = open > 0.5 && !grass && k % 5 == 1;
                    let shore = if low {
                        toe + 0.26 + 0.13 * q(2)
                    } else {
                        toe + reach + open * (q(2) * 1.31 - 0.11)
                    };
                    let p = edge + Vec2::Y * bank * shore;
                    let vigor = 1. - 0.31 * t.abs();
                    let width = if grass {
                        0.57 + q(3) * 0.14 + open * 0.13
                    } else if low {
                        0.253 + 0.084 * q(3)
                    } else {
                        (0.355 + 0.168 * q(3)) * vigor
                    };
                    if p.abs().max_element() > RANGE - 1.
                        || (u - x).abs() < 1.24 + width * 1.10
                        || f.site.distance(p) < 1.03
                        || lots.iter().any(|l| l.contains(p, width))
                    {
                        continue;
                    }
                    // Another requested crossing may not have been built yet.
                    // Meet the next garden half way and leave all decks clear.
                    if f.spec.crossings.iter().any(|other| {
                        let dx = (u - other.x).abs();
                        other.x != x
                            && other.style != Bridges::None
                            && (dx < 2.12 + width * 1.10
                                || (other.style == Bridges::Garden && dx < (u - x).abs()))
                    }) {
                        continue;
                    }
                    let y = g.sample(p);
                    if y < f.sea + 0.19 || y > f.sea + 1.73 {
                        continue;
                    }
                    let (piece, height) = if grass {
                        (GRASS, 0.58)
                    } else if low {
                        (ANEMONE, 0.48)
                    } else if q(2) > 0.62 && q(8) < 0.68 {
                        (SPIRE, 0.91)
                    } else {
                        (ANEMONE, 0.68)
                    };
                    let light = (0.57 + 0.54 * q(4)) * bright * vigor;
                    let h = height
                        * (0.73 + 0.57 * q(5))
                        * vigor
                        * (0.79 + 0.21 * fade(0.25, 0.96, y - f.sea));
                    let tint = if q(6) < 0.69 {
                        0
                    } else if q(7) < 0.78 {
                        1
                    } else {
                        2
                    };
                    let depth = if grass {
                        width.min((shore - toe) * 0.96 + 0.11)
                    } else {
                        width
                    };
                    let mut bed = Mat4::from_scale_rotation_translation(
                        vec3(width, h, depth),
                        Quat::IDENTITY,
                        vec3(u, y, p.y),
                    );
                    if grass {
                        let rise = |v| (g.sample(p + v) - g.sample(p - v)) * 0.5;
                        bed.x_axis.y = rise(Vec2::X * width);
                        bed.z_axis.y = rise(Vec2::Y * depth);
                        // Fit the entire sheared skirt above water, including
                        // the buried foot. Its radius in local XZ is 1.10.
                        let drop = 1.10 * bed.x_axis.y.hypot(bed.z_axis.y);
                        let fit = ((y - f.sea - 0.12 * h - 0.032) / drop.max(0.01)).min(1.);
                        if fit < 0.42 {
                            continue;
                        }
                        bed.x_axis *= fit;
                        bed.z_axis *= fit;
                        g.light(p, width * fit * 1.26, -0.42);
                    }
                    out.push(Instance {
                        piece: Piece::Reed(piece),
                        transform: bed * Mat4::from_rotation_y(q(9) * TAU),
                        color: palette[tint],
                        seed: light,
                        course: [0.; 2],
                        motion: [0.; 4],
                    });
                }
            }
        }
    }
}

#[test]
fn meadow_belongs_to_a_single_crossing_and_keeps_both_paths_clear() {
    let site = Site::new(Vec2::ZERO, vec2(24., 17.), 11.85);
    let mut land = Landscape {
        town: 0.,
        forest: 0.,
        rocks: 0.,
        river: 4.3,
        relief: 0.14,
        crossings: vec![
            Crossing {
                x: -4.,
                style: Bridges::Garden,
            },
            Crossing {
                x: 4.,
                style: Bridges::Stone,
            },
        ],
        ..Default::default()
    };
    let map = generate(613998, site, &land).unwrap();
    let lot = map
        .parcels
        .iter()
        .find(|p| p.kind == "bridge" && p.key == 1)
        .unwrap();
    let garden = |i: &Instance| matches!(i.piece, Piece::Reed(ANEMONE..=GRASS));
    let mut species = [0; 3];
    for (index, part) in map
        .instances
        .iter()
        .enumerate()
        .filter(|(_, part)| garden(part))
    {
        assert!(lot.range.contains(&index));
        let Piece::Reed(n) = part.piece else {
            unreachable!()
        };
        species[(n - ANEMONE) as usize] += 1;
        let p = part.transform.w_axis;
        let (soil, water) = map.terrain(vec2(p.x, p.z)).unwrap();
        assert!((p.y - soil).abs() < 1e-4 && p.y > water.unwrap() + 0.18);
        assert!((p.x + 4.).abs() > 1.24 && (p.x - 4.).abs() > 2.12);
    }
    assert!(species.iter().all(|&n| n > 0));
    for key in [1, 2] {
        let deck = map.span(key, 0.).unwrap();
        assert_eq!(
            map.ground(deck.center, 0., false).unwrap().bridge,
            Some(key)
        );
    }
    land.districts.push(District {
        target: "bridge.1".into(),
        area: None,
        samples: Default::default(),
        patch: Adjustment {
            hidden: Some(true),
            ..Default::default()
        },
    });
    let hidden = generate(613998, site, &land).unwrap();
    assert!(!hidden.instances.iter().any(garden));
    assert!(hidden.span(2, 0.).is_some());

    land.districts[0].patch = Adjustment {
        spin: Some(41.),
        ..Default::default()
    };
    let moved = generate(613998, site, &land).unwrap();
    let a = moved.span(1, 0.).unwrap().center;
    let b = moved.span(1, 1.).unwrap().center;
    assert!(a.distance(lot.base) < 0.001);
    assert!(
        a.distance(b) < 0.001,
        "asymmetric planting shifted pivot {a:?} to {b:?}"
    );
    let motion = moved
        .instances
        .iter()
        .find(|part| part.piece.is_deck())
        .unwrap()
        .motion;
    assert!(
        motion[2] > 0.
            && moved
                .instances
                .iter()
                .filter(|part| garden(part))
                .all(|part| part.motion == motion)
    );
}
