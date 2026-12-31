use super::*;

fn project(lamps: &[Lamp], solids: &[Solid], blocks: &[Instance]) -> [Image; 2] {
    let mut p = Projection::default();
    assert_eq!(p.update(lamps, solids, blocks), [true, true]);
    [p.direct, p.bounce]
}

#[test]
fn shaders_find_the_box_of_baked_light_where_it_is() {
    let [x, y, z] = ORIGIN.to_array();
    let place =
        format!("const FIELD_CORNER=vec3f({x:?},{y:?},{z:?});\nconst FIELD_CELL={SPACING:?};");
    assert!(include_str!("../frame.wgsl").contains(&place), "{place}");
    let [x, y, z] = GRID.map(|n| n / 4);
    let lists = format!("const LAMP_GRID=vec3i({x},{y},{z});");
    assert!(include_str!("../rays.wgsl").contains(&lists), "{lists}");
}

#[test]
fn static_fields_follow_edits_without_reuploading_untouched_levels() {
    let mut game = crate::game::Game::new(613998).unwrap();
    game.start();
    let mut current = Projection::default();
    for (label, dirty) in [
        ("", [true, true]),
        ("w.dark=true", [false, false]),
        ("alter('car.1',{lift:2.5})", [true, false]),
        ("create('wall',0,-2)", [true, true]),
        ("create('lantern',2,-2)", [true, true]),
    ] {
        if !label.is_empty() {
            game.rule(label, 0).unwrap();
        }
        let venue = &game.hotel;
        let blocks = &venue.room.opaque[&Shape::Block];
        assert_eq!(
            current.update(&venue.lamps, &venue.solids, blocks),
            dirty,
            "{label}"
        );
        let expected = reference_project(&venue.lamps, &venue.solids, blocks);
        for (level, actual) in [&current.direct, &current.bounce].into_iter().enumerate() {
            for (i, data) in actual.iter().enumerate() {
                let pixels = &expected[level][i];
                assert_eq!(data.len(), pixels.len());
                if let Some(at) = data.iter().zip(pixels).position(|(a, b)| a != b) {
                    panic!(
                        "{label} level {level} field {i} voxel {at}: {} != {}",
                        data[at], pixels[at]
                    );
                }
            }
        }
    }
}
#[test]
fn paint_bounces_through_air_but_stops_at_a_partition() {
    use crate::geometry::{Batch, Paint};
    let mut room = Batch::default();
    room.block(
        vec3(-1.6, -0.04, 0.),
        vec3(2.56, 0.1, 8.),
        Paint::plain(0xff0000),
    );
    let sample = |room: &Batch| {
        let [[_, _], [lamp, sky]] = project(&[], &[], &room.opaque[&Shape::Block]);
        assert_eq!(lamp.len(), COUNT);
        assert_eq!(sky.len(), COUNT);
        let probe = |x: usize| x + 3 * WIDTH + 28 * SLICE;
        assert_eq!(lamp[probe(38)] & 0xffff00, 0);
        assert!(lamp[probe(38)] & 255 > 0);
        sky[probe(41)] & 255
    };
    let open = sample(&room);
    room.block(vec3(0., 2.5, 0.), vec3(0.32, 6., 16.), Paint::plain(0));
    assert!(open > 0 && sample(&room) == 0);
}

#[test]
fn contact_measures_the_second_nearest_solid() {
    use crate::navigation::Solid;
    let wall = Solid::base(0., 0., 0.32, 4., 6.);
    let end = Solid::base(0., 0., 6., 4., 0.32);
    let [[_, one], _] = project(&[], &[wall], &[]);
    let [[_, two], _] = project(&[], &[wall, end], &[]);
    let at = 80 + (8 + 56 * 32) * 160;
    assert_eq!(one[at] >> 24, 0);
    assert!(two[at] >> 24 > 240);
    assert_eq!(two[at + 6 * 160 * 32] >> 24, 0);
}

#[test]
fn emitting_face_and_bounds() {
    let pos = vec3(0., 2.2, 0.);
    let lamp = Lamp {
        at: pos,
        intensity: Vec3::ONE,
        axis: Vec3::X,
        radius: 2.,
        core: 0.5,
        flame: false,
    };
    let [[data, _], _] = project(&[lamp], &[], &[]);
    let at = |x: usize| data[80 + x + (10 + 56 * 32) * 160] & 255;
    assert!(at(0) > at(2) && at(2) > at(5));
    assert_eq!(data[76 + (10 + 56 * 32) * 160] & 255, 0);
    assert_eq!(at(7), 0);
    visit(GRID, SPACING, Vec3::splat(-80.), Vec3::ONE, |_, d| {
        assert!(d.length() > 1.)
    });
    visit(GRID, SPACING, Vec3::splat(80.), Vec3::ONE, |_, _| {
        panic!("off-grid sample")
    });
}

/// Compare CPU work on the same inputs in alternating order. Excludes
/// model calls, collision and GPU upload. Run this with --release.
#[test]
#[ignore]
fn bench_bake() {
    use std::{hint::black_box, time::Instant};
    let mut game = crate::game::Game::new(613998).unwrap();
    game.start();
    let mut current = Projection::default();
    let mut samples = [const { Vec::new() }; 4];
    let original = game.hotel.solids.clone();
    game.rule("alter('car.1',{lift:2.5})", 0).unwrap();
    let h = &game.hotel;
    let l = &h.lamps;
    let b = &h.room.opaque[&Shape::Block];
    for i in 0..34 {
        let s = if i % 2 == 0 { &original } else { &h.solids };
        for index in if i % 2 == 0 {
            [0, 1, 2, 3]
        } else {
            [2, 3, 1, 0]
        } {
            let start = Instant::now();
            match index {
                0 => {
                    black_box(reference_project(l, s, b));
                }
                1 => {
                    black_box(project(l, s, b));
                }
                _ => {
                    let dirty = black_box(current.update(l, s, b));
                    if i != 0 {
                        assert_eq!(dirty, [index == 2, false]);
                    }
                }
            }
            if i >= 2 {
                samples[index].push(start.elapsed().as_secs_f64() * 1000.);
            }
        }
    }
    for (label, mut data) in ["reference", "cold", "edit", "unchanged"]
        .into_iter()
        .zip(samples)
    {
        data.sort_unstable_by(f64::total_cmp);
        eprintln!(
            "bake {label} median {:.3} ms, p95 {:.3} ms",
            data[16], data[30]
        );
    }
}

/// Exact unmodified reference implementation used to prove bit-identity.
fn reference_project(lamps: &[Lamp], solids: &[Solid], blocks: &[Instance]) -> [[Vec<u32>; 2]; 2] {
    let mut energy = vec![Vec4::ZERO; CELLS];
    let mut direction = vec![Vec4::ZERO; CELLS];
    for l in lamps {
        let r2 = l.radius * l.radius;
        visit(
            GRID,
            SPACING,
            l.at,
            Vec3::splat(l.radius),
            |i, to_source| {
                let d2 = to_source.length_squared();
                if d2 >= r2 {
                    return;
                }
                let unit = to_source / (d2 + 0.008).sqrt();
                let facing = if l.axis == Vec3::ZERO {
                    1.
                } else {
                    let cosine = -l.axis.dot(unit);
                    (cosine * 1.32 + 0.59).clamp(0., 1.)
                };
                let fade = 1. - d2 / r2;
                let energy_here = l.intensity * (facing * fade * fade / (d2 + l.core * l.core));
                let w = energy_here.dot(vec3(0.28, 0.61, 0.11));
                energy[i] += energy_here.extend(0.);
                direction[i] += unit.extend(1.) * w;
            },
        );
    }
    let mut contact = vec![0_f32; CELLS];
    for s in solids {
        if s.size.y < 0.070 {
            continue;
        }
        let extent = s.size * 0.5;
        let radius = (s.size.max_element() * 0.45).clamp(0.42, 1.52);
        visit(
            GRID,
            SPACING,
            s.center,
            extent + Vec3::splat(radius),
            |i, v| {
                let gap = (v.abs() - extent).max(Vec3::ZERO).length_squared();
                let ao = (1. - gap / (radius * radius)).max(0.);
                contact[i] = contact[i].max(energy[i].w.min(ao * ao));
                energy[i].w = energy[i].w.max(ao * ao);
            },
        );
    }
    let surface = surfaces(blocks);
    let sky_acc = sky_access(&surface);
    let mut source = vec![[Vec4::ZERO; 2]; COUNT];
    let mut cells = Vec::with_capacity(COUNT);
    for z in 1..COARSE[2] as usize - 1 {
        for y in 1..ROWS - 1 {
            for x in 1..WIDTH - 1 {
                let i = z * SLICE + y * WIDTH + x;
                if surface[i].w != 0. {
                    continue;
                }
                cells.push(i);
                let neighbours = [i - 1, i + 1, i - WIDTH, i + WIDTH, i - SLICE, i + SLICE];
                if neighbours.iter().all(|&j| surface[j].w == 0.) {
                    continue;
                }
                let a = 2 * x + 4 * y * WIDTH + 8 * z * SLICE;
                let avg = |v: &[Vec4]| {
                    let layer =
                        |j: usize| v[j] + v[j + 1] + v[j + 2 * WIDTH] + v[j + 2 * WIDTH + 1];
                    (layer(a) + layer(a + 4 * SLICE)) * 0.125
                };
                let light = avg(&energy).truncate();
                let d = avg(&direction);
                let incoming = d.truncate() / d.w.max(0.001);
                let normals = [
                    Vec3::X,
                    Vec3::NEG_X,
                    Vec3::Y,
                    Vec3::NEG_Y,
                    Vec3::Z,
                    Vec3::NEG_Z,
                ];
                for (j, n) in neighbours.into_iter().zip(normals) {
                    if surface[j].w == 0. {
                        continue;
                    }
                    let albedo = surface[j].truncate();
                    let e = light * (0.28 + 0.72 * incoming.dot(n)).max(0.);
                    let key = vec3(-0.41, 1., 0.28).normalize().dot(n).max(0.);
                    let ambient = vec3(0.018, 0.017, 0.040) * (0.81 + 0.36 * n.y)
                        + vec3(0.081, 0.056, 0.042) * key;
                    let lamp = e / (1. + 0.32 * e.max_element()) + ambient;
                    let sky =
                        vec3(0.69, 0.85, 1.) * ((0.45 + n.y * 0.41) * (0.14 + 0.86 * sky_acc[i]));
                    let lit = albedo * lamp * (1. / 6.);
                    let sun = albedo * sky * (1. / 6.);
                    let weight = (lit + sun).element_sum();
                    source[i][0] += lit.extend(n.x.abs() * weight);
                    source[i][1] += sun.extend(n.z.abs() * weight);
                }
            }
        }
    }
    let mut flux = source.clone();
    let mut next = vec![[Vec4::ZERO; 2]; COUNT];
    for _ in 0..10 {
        for &i in &cells {
            for k in 0..2 {
                let sum = flux[i - 1][k]
                    + flux[i + 1][k]
                    + flux[i - WIDTH][k]
                    + flux[i + WIDTH][k]
                    + flux[i - SLICE][k]
                    + flux[i + SLICE][k];
                next[i][k] = source[i][k] + sum * (0.88 / 6.);
            }
        }
        std::mem::swap(&mut flux, &mut next);
    }
    let mut bl = Vec::with_capacity(COUNT);
    let mut bs = Vec::with_capacity(COUNT);
    for [a, s] in flux {
        let total = (a + s).truncate().element_sum().max(0.00001);
        bl.push(encode(a.map(f32::sqrt).with_w(a.w / total)));
        bs.push(encode(s.map(f32::sqrt).with_w(s.w / total)));
    }
    let mut rgb = Vec::with_capacity(CELLS);
    let mut n = Vec::with_capacity(CELLS);
    for ((e, d), near) in energy.into_iter().zip(direction).zip(contact) {
        let c = e.truncate();
        let compressed = c / (Vec3::ONE + c);
        rgb.push(encode(compressed.extend(e.w)));
        let avg = d.truncate() / d.w.max(0.001);
        n.push(encode((avg * 0.5 + Vec3::splat(0.5)).extend(near)));
    }
    [[rgb, n], [bl, bs]]
}
