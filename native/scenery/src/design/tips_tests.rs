use super::tests::{LIMB, check_mesh, cut_ends};
use super::tips::{DESIGN_WORK, open_ends};
use super::*;
use serde_json::{Value, json};

fn design(parts: Value) -> Design {
    serde_json::from_value(json!({"name": "tips", "parts": parts})).unwrap()
}

/// Which ends round, and how many triangles it took to tell.
fn open(design: &Design, mut work: usize) -> (Vec<[bool; 2]>, usize) {
    let solids: Vec<_> = design
        .parts
        .iter()
        .zip(design.prepare(None).unwrap())
        .map(|(piece, data)| {
            let mut part = Model::default();
            let mut single = piece.clone();
            single.repeat = 1;
            single.draw(&mut part, &data, false);
            let asset = part.finish();
            let points = asset.parts.iter().flat_map(|p| &p.vertices);
            let (lo, hi) = points.fold((V::INFINITY, V::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(v.position.into()), hi.max(v.position.into()))
            });
            (asset, lo, hi)
        })
        .collect();
    let before = work;
    let open = open_ends(&design.parts, &solids, true, &mut work);
    (open, before - work)
}

fn sweep(sections: &[[f32; 6]]) -> Value {
    json!({"finish": "porcelain", "form": {"kind": "sweep", "sections": sections}})
}
fn block(at: [f32; 3], size: [f32; 3]) -> Value {
    json!({"finish": "wood", "at": at, "form": {"kind": "box", "size": size}})
}
fn hoop(y: f32, radius: f32, tube: f32) -> Value {
    json!({"finish": "gold", "at": [0, y, 0], "form": {"kind": "ring", "radius": radius, "tube": tube}})
}
fn rod(from: [f32; 3], to: [f32; 3], radius: f32) -> Value {
    json!({"finish": "brass", "form": {"kind": "tube", "path": [from, to], "radius": radius}})
}
fn oval(at: [f32; 3], size: [f32; 3]) -> Value {
    json!({"finish": "opal", "at": at, "form": {"kind": "oval", "size": size}})
}
/// 140 fibres standing clear inside a dense fluted turn.
fn fibres_in_a_turn() -> Vec<Value> {
    let profile: Vec<_> = (0..26).map(|i| [2.1, 3. * i as f32 / 25.]).collect();
    let mut parts = vec![json!({"finish": "glass", "repeat": 5,
        "form": {"kind": "turn", "profile": profile, "flutes": [32, 45., 0.02]}})];
    for (repeat, orbit) in [(48, 0.7), (46, 0.8), (46, 0.9)] {
        let rows = [[1., 0.025], [1.3, 0.035], [1.6, 0.03]].map(|[y, r]| [0., y, 0., r, r, 0.]);
        parts.push(json!({"finish": "fibre", "repeat": repeat, "orbit": orbit,
            "form": {"kind": "sweep", "sections": rows}}));
    }
    parts
}

#[test]
fn fibres_in_a_dense_hollow_turn_cost_almost_nothing() {
    let mut parts = fibres_in_a_turn();
    let (ends, work) = open(&design(json!(parts)), DESIGN_WORK);
    assert_eq!(ends[1..], [[true; 2]; 3]);
    assert_eq!(work, 0);
    // A thin hoop through one row of tips needs only that row cut.
    parts[0]["repeat"] = json!(4);
    parts.push(hoop(1.595, 0.8, 0.005));
    let (ends, work) = open(&design(json!(parts)), DESIGN_WORK);
    assert_eq!(ends[1..4], [[true; 2], [true, false], [true; 2]]);
    assert!((1..25_000).contains(&work), "{work}");
}

#[test]
fn crowded_ends_stop_at_the_limit_and_stay_cut() {
    // Dense cloth in the corner of the search box, past the real rim.
    let rows: Vec<Vec<_>> = (0..20)
        .map(|y| {
            let y = 1.56 + 0.002 * y as f32;
            (0..20)
                .map(|x| x as f32 * 0.0006)
                .map(|t| [0.064 + t, y, 0.075 - t])
                .collect()
        })
        .collect();
    let mut parts = vec![sweep(&LIMB)];
    let cloth = |repeat| {
        json!({"finish": "velvet", "repeat": repeat,
            "array": {"pivot": [0.07, 1.57, 0.07], "axis": [0, 1, 0], "degrees": 4},
            "form": {"kind": "sheet", "rows": rows, "thickness": 0.002}})
    };
    parts.push(cloth(1));
    let (ends, one) = open(&design(json!(parts)), DESIGN_WORK);
    assert_eq!(ends[0], [true; 2]);
    assert!(one > 1_000);
    parts[1] = cloth(12);
    let (ends, work) = open(&design(json!(parts)), DESIGN_WORK);
    assert_eq!(ends[0], [true, false]);
    assert!(work <= 8_000 && work > one * 2, "{work}");
    // The whole design has a limit too. A clear end needs none of it.
    assert_eq!(
        open(&design(json!([parts[0], cloth(1)])), one - 1).0[0],
        [true, false]
    );
}

#[test]
fn joints_that_rounding_would_break_stay_cut() {
    let thin = |y: f32| {
        let rows = [-0.2, 0.2].map(|z| [[-0.2, y, z], [0.2, y, z]]);
        json!({"finish": "velvet", "form": {"kind": "sheet", "rows": rows, "thickness": 0.003}})
    };
    let (s, c) = 22.5f32.to_radians().sin_cos();
    let bracket = block([0.055 * c, 1.615, 0.055 * s], [0.02, 0.03, 0.02]);
    let top = [
        ("sheet flush with the cut", json!([thin(1.5985)])),
        (
            "thin plate flush with the cut",
            json!([block([0., 1.598, 0.], [0.3, 0.004, 0.3])]),
        ),
        (
            "flush socket",
            json!([block([0., 1.5, 0.], [0.3, 0.2, 0.3])]),
        ),
        ("flush collar outside", json!([hoop(1.595, 0.065, 0.005)])),
        (
            "collar just below the cut",
            json!([hoop(1.585, 0.06, 0.002)]),
        ),
        ("collar on the shoulder", json!([hoop(1.57, 0.063, 0.004)])),
        ("bracket between compass points", json!([bracket])),
        (
            "end inside a block",
            json!([block([0., 1.65, 0.], [0.3, 0.2, 0.3])]),
        ),
        (
            "post on the pole",
            json!([block([0., 1.615, 0.], [0.03, 0.03, 0.03])]),
        ),
        (
            "block over part of the rim",
            json!([block([0.17, 1.69, 0.], [0.3, 0.2, 0.3])]),
        ),
        (
            "bracket beside a gem",
            json!([oval([0., 1.6, 0.01], [0.05, 0.07, 0.02]), bracket]),
        ),
        // Eight beads touch at points and none has another hold.
        (
            "beads round the rim",
            json!([{"finish": "gold", "at": [0, 1.6, 0], "repeat": 8,
            "orbit": 0.066, "form": {"kind": "oval", "size": [0.012, 0.012, 0.012]}}]),
        ),
    ];
    for (name, others) in top {
        assert_eq!(cut_ends(&LIMB, others, true), [false, true], "{name}");
    }
    let sleeve = json!([{"finish": "brass", "form": {"kind": "turn", "profile": [[0.062, 1.], [0.062, 1.6]]}}]);
    assert_eq!(cut_ends(&LIMB, sleeve, true), [true; 2]);
    // A wide rod has no cap in its mesh, but carries this end on its face.
    let wide = json!([rod([0., 0.5, 0.], [0., 1., 0.], 0.12)]);
    assert_eq!(cut_ends(&LIMB, wide, true), [true, false]);
}

#[test]
fn free_ends_round_beside_inside_and_around_other_parts() {
    let ring = |r: f32, y: f32| {
        json!([{"finish": "stone", "form": {"kind": "turn",
        "profile": [[r, y], [0.6, y], [0.6, 1.8], [r, 1.8], [r, y]]}}])
    };
    let cases = [
        (
            "stem sunk into the end",
            json!([rod([0., 0.5, 0.], [0., 1.04, 0.], 0.02)]),
        ),
        ("open middle of a thick ring", ring(0.4, 0.8)),
        ("ring round the middle", json!([hoop(1.3, 0.07, 0.01)])),
        (
            "plate the body passes through",
            json!([block([0., 1.48, 0.], [0.3, 0.03, 0.3])]),
        ),
        (
            "post fused along one side",
            json!([block([0.06, 1.5, 0.], [0.08, 0.6, 0.08])]),
        ),
        (
            "bead set into the side",
            json!([oval([0.05, 1.57, 0.], [0.02, 0.02, 0.02])]),
        ),
        // A beak continues well past the end it is set into.
        (
            "beak",
            json!([sweep(&[
                [0., 1.57, 0., 0.03, 0.02, 0.],
                [0., 1.66, 0., 0.02, 0.012, 0.],
                [0., 1.75, 0., 0., 0., 0.],
            ])]),
        ),
    ];
    for (name, others) in cases {
        let mut parts = vec![sweep(&LIMB)];
        parts.extend(others.as_array().unwrap().iter().cloned());
        assert_eq!(
            open(&design(json!(parts)), DESIGN_WORK).0[0],
            [true; 2],
            "{name}"
        );
    }
    // A plate cut round the end is clear until the end meets one side.
    let plate = json!([{"finish": "metal", "at": [0, 1.6, 0], "angles": [90, 0, 0], "form": {
        "kind": "extrude", "thickness": 0.04,
        "outline": [[-0.4, -0.4], [0.4, -0.4], [0.4, 0.4], [-0.4, 0.4]],
        "holes": [[[-0.2, -0.2], [0.2, -0.2], [0.2, 0.2], [-0.2, 0.2]]]}}]);
    assert_eq!(cut_ends(&LIMB, plate.clone(), true), [false; 2]);
    let near = LIMB.map(|[x, y, z, a, b, roll]| [x + 0.14, y, z, a, b, roll]);
    assert_eq!(cut_ends(&near, plate, true), [false, true]);
}

#[test]
fn a_feather_rounds_beside_an_eye_that_its_neighbour_holds() {
    let feather = |x: f32| {
        sweep(&[
            [0., 0., 0., 0.025, 0.025, 0.],
            [x * 0.5, 0.35, 0., 0.07, 0.07, 0.],
            [x, 0.72, 0., 0.1, 0.1, 0.],
        ])
    };
    let eye = oval([0.15, 0.72, 0.012], [0.09, 0.12, 0.03]);
    let pair = design(json!([feather(0.), feather(0.15), eye]));
    let (ends, _) = open(&pair, DESIGN_WORK);
    assert!(ends[0][1] && ends[1][1]);
    // Nothing else holds this one, so its only seat must stay.
    let single = design(json!([feather(0.), eye]));
    assert!(!open(&single, DESIGN_WORK).0[0][1]);
}

#[test]
fn a_swan_keeps_its_smooth_head_and_tail() {
    let swan = design(json!([
        block([0., 0.1, 0.], [0.6, 0.2, 0.8]),
        sweep(&[
            [0., 0.2, -0.15, 0.14, 0.14, 0.],
            [0., 0.34, 0.05, 0.18, 0.15, 0.],
            [0., 0.42, 0.3, 0.08, 0.07, 0.],
        ]),
        sweep(&[
            [0., 0.34, -0.12, 0.06, 0.06, 0.],
            [0., 0.58, -0.22, 0.045, 0.045, 0.],
            [0., 0.84, -0.14, 0.04, 0.04, 0.],
            [0., 0.94, -0.22, 0.05, 0.05, 0.],
        ]),
        sweep(&[
            [0., 0.92, -0.2, 0.022, 0.014, 0.],
            [0., 0.95, -0.26, 0.018, 0.01, 0.],
            [0., 0.95, -0.32, 0., 0., 0.],
        ]),
        oval([0.04, 0.915, -0.195], [0.014, 0.014, 0.014]),
        oval([-0.04, 0.915, -0.195], [0.014, 0.014, 0.014]),
    ]));
    let (ends, work) = open(&swan, DESIGN_WORK);
    // The rear of the body leans into the plinth but shows above it.
    assert_eq!(ends[1..3], [[true, true], [false, true]]);
    assert!(work < 12_000, "{work}");
    let root = glam::Mat4::from_rotation_y(0.5);
    let survey = swan.survey(root).unwrap();
    for detail in [Detail::Near, Detail::Far] {
        let (mesh, boxes) = swan.instance(detail, root).unwrap();
        assert_eq!(boxes, survey);
        check_mesh(&mesh, root, &boxes);
    }
}

#[test]
fn feet_and_collision_follow_the_tip_that_is_drawn() {
    // A shallow foot stands on its rim, which rounding would lift.
    let foot = design(json!([sweep(&[
        [0., 0.145, 0., 0.15, 0.15, 0.],
        [0.98, 0.3, 0., 0.14, 0.14, 0.],
        [1.96, 0.45, 0., 0.12, 0.12, 0.],
    ])]));
    assert_eq!(open(&foot, DESIGN_WORK).0[0], [false, true]);
    foot.validate_craft().unwrap();

    let column = [[0., 0.14], [0.5, 0.16], [1., 0.15]].map(|[y, r]| [0., y, 0., r, r, 0.]);
    let mesh = design(json!([sweep(&column)]))
        .local_mesh(Detail::Near)
        .unwrap();
    check_mesh(&mesh, glam::Mat4::IDENTITY, &mesh.boxes);
    let corner = v(0.14, 0.99, 0.);
    assert!(
        !mesh.boxes.iter().any(|&[x, y, z, w, h, d]| {
            (corner - v(x, y, z)).abs().cmple(v(w, h, d) * 0.5).all()
        })
    );
}

#[test]
fn a_design_that_only_stands_with_cut_ends_keeps_them() {
    // Joined by bounds alone, at a corner of the column where nothing is.
    let column = [[0., 0.14], [0.5, 0.16], [1., 0.15]].map(|[y, r]| [0., y, 0., r, r, 0.]);
    let orphan = design(json!([
        sweep(&column),
        block([0.17, 1.03, 0.17], [0.05, 0.05, 0.05])
    ]));
    assert_eq!(open(&orphan, DESIGN_WORK).0[0], [false, true]);
    let root = glam::Mat4::from_rotation_y(0.3);
    let survey = orphan.survey(root).unwrap();
    let (mesh, boxes) = orphan.instance(Detail::Near, root).unwrap();
    assert_eq!(boxes, survey);
    check_mesh(&mesh, root, &boxes);
    let mut skin = mesh.parts.iter().flat_map(|p| &p.vertices);
    assert!(skin.any(|a| {
        let [x, y, z] = a.position;
        y == 1. && x.hypot(z) > 0.149
    }));
    // A part that is loose either way is still refused, with the same advice.
    let loose = design(json!([
        sweep(&column),
        block([0.17, 1.3, 0.17], [0.05, 0.05, 0.05])
    ]));
    assert!(
        loose
            .validate_craft()
            .unwrap_err()
            .contains("parts[1] box to nearest supported parts[0]")
    );
}

#[test]
fn no_box_that_touches_a_cut_end_is_left_hanging() {
    // Compare against point samples of the exact cut and rounded solids.
    let rows = [[1., 0.1], [1.3, 0.101], [1.6, 0.1]].map(|[y, r]| [0., y, 0., r, r, 0.]);
    let depth = end_depth(&rows, 1).unwrap();
    let mut seed = 7u32;
    let mut random = |lo: f32, hi: f32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        mix(lo, hi, (seed >> 8) as f32 / (1 << 24) as f32)
    };
    let (mut held, mut clear) = (0, 0);
    for i in 0..1_500 {
        // Work outwards from the cut at the top or at the bottom.
        let end = i % 2;
        let out = |y: f32| if end == 0 { 1. - y } else { y - 1.6 };
        let y = random(-0.1, 0.15);
        let y = if end == 0 { 1. - y } else { 1.6 + y };
        let at = v(random(-0.2, 0.2), y, random(-0.2, 0.2));
        let size = v(random(0.01, 0.2), random(0.01, 0.2), random(0.01, 0.2));
        let angles = [0; 3].map(|_| random(-180., 180.));
        let mut part = block(at.into(), size.into());
        part["angles"] = json!(angles);
        let test = design(json!([sweep(&rows), part]));
        let (at, ori) = test.parts[1].pose();
        let (mut cut_gap, mut round_gap) = (f32::INFINITY, f32::INFINITY);
        let n = 30;
        for i in 0..n * n * n {
            let t = v((i % n) as f32, (i / n % n) as f32, (i / n / n) as f32) / (n - 1) as f32;
            let p = at + ori * ((t - V::splat(0.5)) * size);
            let r = p.x.hypot(p.z);
            cut_gap = cut_gap.min((r - 0.1).max(0.).hypot(out(p.y).max(0.)));
            let over = (out(p.y) + depth).max(0.);
            round_gap = round_gap.min((r.hypot(over) - 0.1).max(0.));
        }
        let open = open(&test, DESIGN_WORK).0[0][end];
        if cut_gap == 0. && round_gap > 0.005 {
            assert!(!open, "left hanging by {round_gap}: {:?}", test.parts[1]);
            held += 1;
        }
        if cut_gap > JOIN_TOLERANCE * 1.5 + 0.01 {
            assert!(open, "cut for nothing {cut_gap} away: {:?}", test.parts[1]);
            clear += 1;
        }
    }
    assert!(held > 100 && clear > 100, "{held} {clear}");
}
