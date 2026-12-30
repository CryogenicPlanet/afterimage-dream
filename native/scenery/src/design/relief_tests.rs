use super::*;
use glam::{Mat4, Vec2, vec2};
use serde_json::json;
use std::collections::HashMap;

type Loop = Vec<[f32; 2]>;

fn panel(outline: &[[f32; 2]], holes: &[Loop], bevel: f32) -> Result<Design, &'static str> {
    Design::parse(
        &json!({"name":"pierced","parts":[{"finish":"brass",
            "form":{"kind":"extrude","outline":outline,"holes":holes,
                    "thickness":0.12,"bevel":bevel}}]})
        .to_string(),
    )
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Loop {
    vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

// Compare geometric edges across the independent surface/normal seams.
fn closed(mesh: &Asset) -> f64 {
    let mut edges = HashMap::new();
    let mut volume = 0.;
    for part in &mesh.parts {
        for tri in part.indices.as_chunks::<3>().0 {
            let verts = tri.map(|i| part.vertices[i as usize]);
            let [a, b, c] = verts.map(|p| V::from(p.position).as_dvec3());
            let n = (b - a).cross(c - a);
            volume += a.dot(n) / 6.;
            for i in 0..3 {
                let v = verts[i];
                let normal = V::from(v.normal);
                assert!(
                    normal.is_normalized() && n.dot(normal.as_dvec3()) > 0.,
                    "{verts:?}"
                );
                assert!(v.uv.iter().all(|t| t.is_finite()));
                let key = |i: usize| verts[i].position.map(f32::to_bits);
                *edges.entry((key(i), key((i + 1) % 3))).or_insert(0) += 1;
            }
        }
    }
    for (&(a, b), &count) in &edges {
        assert_eq!(count, 1);
        assert_eq!(edges.get(&(b, a)), Some(&1));
    }
    assert!(volume > 0.);
    volume
}

// An unobstructed ray along Z must miss the caps, bevel and side walls.
fn hit(mesh: &Asset, p: Vec2) -> bool {
    mesh.parts.iter().any(|part| {
        part.indices.as_chunks::<3>().0.iter().any(|tri| {
            let [a, b, c] = tri.map(|i| {
                V::from(part.vertices[i as usize].position)
                    .truncate()
                    .as_dvec2()
            });
            let p = p.as_dvec2();
            let area = (b - a).perp_dot(c - a);
            area != 0.
                && [(a, b), (b, c), (c, a)]
                    .iter()
                    .all(|&(u, v)| (v - u).perp_dot(p - u) * area.signum() >= 0.)
        })
    })
}

#[test]
fn concave_plate_has_true_holes_and_consistent_winding() {
    let outline = vec![
        [-2., 0.],
        [2., 0.],
        [2., 3.],
        [0.5, 3.],
        [0.5, 2.],
        [-0.5, 2.],
        [-0.5, 3.],
        [-2., 3.],
    ];
    for mask in 0..8 {
        let mut outer = outline.clone();
        let mut holes = vec![rect(-1.8, 0.6, 1., 1.5), rect(0.8, 0.6, 1., 1.5)];
        if mask & 1 != 0 {
            outer.reverse()
        }
        if mask & 2 != 0 {
            holes[0].reverse()
        }
        if mask & 4 != 0 {
            holes[1].reverse()
        }
        let bevel = if mask < 4 { 0. } else { 0.04 };
        let design = panel(&outer, &holes, bevel).unwrap();
        for detail in [Detail::Near, Detail::Far] {
            let mesh = design.local_mesh(detail).unwrap();
            let volume = closed(&mesh);
            if bevel == 0. {
                assert!((volume - 8. * 0.12).abs() < 1e-6);
            } else {
                assert!(volume > 0.85 && volume < 8. * 0.12);
            }
            for p in [vec2(-1.3, 1.3), vec2(1.3, 1.3), vec2(0., 2.5)] {
                assert!(!hit(&mesh, p));
            }
            assert!(hit(&mesh, vec2(0.2, 1.3)));
            assert!(hit(&mesh, vec2(-1.9, 1.3)));
        }
    }
}

#[test]
fn arch_clearance_and_support_follow_the_opening_in_world_space() {
    let outer = rect(-2., 0., 4., 3.);
    let holes = [rect(-1.1, 0.04, 2.2, 2.33)];
    let mut arch = panel(&outer, &holes, 0.02).unwrap();
    let root = Mat4::from_rotation_translation(Quat::from_rotation_y(0.79), v(4., 0., -3.));
    for detail in [Detail::Near, Detail::Far] {
        let (mesh, world) = arch.instance(detail, root).unwrap();
        for (tr, bounds) in [(Mat4::IDENTITY, &mesh.boxes), (root, &world)] {
            assert!((4..=SEGMENTS).contains(&bounds.len()));
            let at = tr.transform_point3(V::ZERO);
            assert!(bounds.iter().all(|&[x, y, z, w, h, d]| y + h / 2. <= 0.055
                || y - h / 2. > 1.85
                || (x - at.x).abs() > w / 2. + 0.33
                || (z - at.z).abs() > d / 2. + 0.33));
            tests::check_mesh(&mesh, tr, bounds);
        }
    }
    arch.parts.push(
        serde_json::from_value(json!({
            "finish":"gold","at":[0,1.2,0],"form":{"kind":"oval","size":[0.1,0.1,0.1]}
        }))
        .unwrap(),
    );
    assert!(matches!(arch.generate(Detail::Near),Err(e) if e.contains("detached")));
}

fn ring(n: usize, f: impl Fn(f32) -> [f32; 2]) -> Loop {
    (0..n).map(|i| f(i as f32 * TAU / n as f32)).collect()
}

#[test]
fn angled_holes_are_not_filled_by_their_enclosing_boxes() {
    let a = rect(-2., 0., 4., 4.);
    let diamond = vec![[0., 0.4], [1.6, 2.], [0., 3.6], [-1.6, 2.]];
    for hole in [diamond, rect(-1., 1., 2., 2.)] {
        let mut d = panel(&a, &[hole], 0.05).unwrap();
        d.suspended = true;
        for roll in [0., 30., 45., 65., 90.] {
            d.parts[0].angles = [0., 0., roll];
            let rotation = Quat::from_rotation_z(roll.to_radians());
            let eye = v(0., 3., 0.);
            d.parts[0].at = (eye - rotation * v(0., 2., 0.)).into();
            let mesh = d.local_mesh(Detail::Near).unwrap();
            tests::check_mesh(&mesh, Mat4::IDENTITY, &mesh.boxes);
            assert!(!hit(&mesh, eye.truncate()));
            for &[x, y, _, w, h, _] in &mesh.boxes {
                assert!(
                    x.abs() > w / 2. + 0.02 || (y - eye.y).abs() > h / 2. + 0.02,
                    "roll={roll} blocked by {:?}",
                    [x, y, w, h]
                );
            }
        }
    }
}

#[test]
fn scallops_and_many_holes_respect_all_budgets() {
    let outline = ring(64, |a| {
        let r = 0.94 + 0.06 * (a * 16.).cos();
        [r * a.cos(), 1. + r * a.sin()]
    });
    let holes = (0..16)
        .map(|i| {
            let a = i as f32 * TAU / 16.;
            ring(8, |b| {
                [
                    0.62 * a.cos() + 0.09 * b.cos(),
                    1. + 0.62 * a.sin() + 0.09 * b.sin(),
                ]
            })
        })
        .collect::<Vec<_>>();
    let mut d = panel(&outline, &holes, 0.03).unwrap();
    d.suspended = true;
    let mesh = d.local_mesh(Detail::Near).unwrap();
    assert_eq!(mesh.boxes, d.local_mesh(Detail::Far).unwrap().boxes);
    assert!(mesh.triangles() <= 8040);
    assert!(mesh.parts[0].vertices.len() <= 9936);
    assert!((1..=SEGMENTS).contains(&mesh.boxes.len()));
    closed(&mesh);
    for hole in &holes {
        let p = (Vec2::from(hole[0]) + Vec2::from(hole[4])) * 0.5;
        assert!(!hit(&mesh, p));
    }
    d.parts[0].repeat = 48;
    assert_eq!(
        d.generate(Detail::Far).unwrap_err(),
        "Design exceeds triangle budget"
    );
}

#[test]
fn reject_invalid_loops_and_parameters() {
    let a = rect(-2., 0., 4., 4.);
    let b = rect(-0.6, 1., 1.2, 2.);
    for outline in [
        vec![],
        vec![[0., 0.], [1., 1.]],
        vec![[0., 0.], [1., 0.], [2., 0.]],
        vec![[0., 0.], [1., 1.], [0., 1.], [1.3, 0.]],
        vec![[0., 0.], [1., 0.], [1., 0.], [1., 1.], [0., 1.]],
        vec![[0., 0.], [2., 0.], [1., 0.], [1., 1.], [0., 1.]],
        rect(0., 0., 7.1, 1.),
        ring(193, |a| [a.cos(), 1. + a.sin()]),
    ] {
        assert!(panel(&outline, &[], 0.).is_err(), "{outline:?}");
    }
    for holes in [
        vec![vec![]],
        vec![rect(2.1, 0., 1., 1.)],
        vec![rect(1.2, 0.4, 1., 1.)],
        vec![rect(-1., 0., 1., 1.)],
        vec![b.clone(), rect(-0.2, 1.2, 0.3, 0.3)],
        vec![b.clone(), rect(-1., 1.9, 0.73, 1.)],
        vec![b.clone(), rect(0.6, 1.2, 0.7, 0.5)],
        vec![vec![[0., 1.], [1., 2.], [0., 2.], [1., 1.]]],
        (0..17)
            .map(|i| rect(-1.9 + i as f32 * 0.2, 0.5, 0.1, 0.1))
            .collect(),
    ] {
        assert!(panel(&a, &holes, 0.).is_err(), "{holes:?}");
    }
    for (thickness, bevel) in [
        (0., 0.),
        (6.1, 0.),
        (0.1, -0.01),
        (0.2, 1.01),
        (f32::NAN, 0.),
        (0.2, f32::INFINITY),
    ] {
        assert!(relief::Relief::new(&a, &[], thickness, bevel).is_err());
    }
    let mut bad = a.clone();
    bad[1][1] = f32::NAN;
    assert!(relief::Relief::new(&bad, &[], 0.02, 0.).is_err());
}

#[test]
fn deep_bevel_preserves_fine_webs_and_faces_into_the_hole() {
    let outer = rect(-1., 0., 2., 2.);
    // Only 3 mm of metal between windows. The requested bevel is wider.
    let holes = [rect(-0.8, 0.2, 0.7985, 1.6), rect(0.0015, 0.2, 0.7985, 1.6)];
    let d = panel(&outer, &holes, 1.).unwrap();
    let mesh = d.generate(Detail::Near).unwrap();
    closed(&mesh);
    assert!(hit(&mesh, vec2(0., 1.)));
    assert!(!hit(&mesh, vec2(0.4, 1.)));
    let vertices = &mesh.parts[0].vertices;
    for (x, normal) in [(0.0015, V::X), (0.8, -V::X), (1., V::X)] {
        assert!(vertices.iter().any(|p| (p.position[0] - x).abs() < 1e-6
            && (p.position[1] - 1.).abs() < 1e-6
            && V::from(p.normal).dot(normal) > 0.99));
    }
    assert!(
        vertices
            .iter()
            .any(|p| V::from(p.normal).z.abs() > 0.3 && V::from(p.normal).z.abs() < 0.9)
    );
}

#[test]
fn dense_miniature_and_repeated_tilted_copies_are_closed() {
    let tiny = ring(192, |a| [0.005 * a.cos(), 0.005 * a.sin()]);
    let mut d = panel(&tiny, &[], 0.001).unwrap();
    d.suspended = true;
    let p = &mut d.parts[0];
    let Shape::Extrude { thickness, .. } = &mut p.form else {
        unreachable!()
    };
    *thickness = 0.002;
    p.angles = [37., 22., 11.];
    p.orbit = 0.2;
    p.repeat = 3;
    p.at = [0., 3.8, 0.];
    let root = Mat4::from_scale_rotation_translation(
        v(1.4, 0.7, 1.3),
        Quat::from_rotation_y(0.65) * Quat::from_rotation_x(-0.43),
        v(-3., 1., 5.),
    );
    let (mesh, world) = d.instance(Detail::Far, root).unwrap();
    closed(&mesh);
    tests::check_mesh(&mesh, root, &world);
    assert!(world.len() <= 3 * SEGMENTS);
    d.parts[0].at[1] = 0.;
    assert!(d.generate(Detail::Near).is_err());
    closed(&d.articulated().unwrap());
    closed(&d.landmark().unwrap());
}

#[test]
fn continuous_arch_preserves_a_narrow_curve_without_a_separate_hole() {
    // 192 points in a single loop just 10 mm across. Greedily cutting
    // short chords on the outer curve used to strand nearly flat ears.
    let r = 0.005;
    let inner = r * 0.75;
    let arc = |radius: f32, i| {
        let a = PI * i as f32 / 93.;
        [radius * a.cos(), r + radius * a.sin()]
    };
    let mut outline = vec![[r, 0.]];
    outline.extend((0..=93).map(|i| arc(r, i)));
    outline.extend([[-r, 0.], [-inner, 0.]]);
    outline.extend((0..=93).rev().map(|i| arc(inner, i)));
    outline.push([inner, 0.]);
    let d = panel(&outline, &[], 0.).unwrap();
    let mesh = d.generate(Detail::Far).unwrap();
    closed(&mesh);
    assert!(!hit(&mesh, vec2(0., r)));
    assert!(hit(&mesh, vec2(0., 1.9 * r)));
}

#[test]
fn dense_miniature_rims_can_surround_sparse_cutouts() {
    for (n, m, radius, web) in [
        (160, 3, 0.005, 0.0009),
        (120, 6, 0.005, 0.00013),
        (160, 6, 0.011, 0.002),
    ] {
        let circle = |k, r| ring(k, |a| [r * a.cos(), r * a.sin()]);
        let outer = circle(n, radius);
        let hole = circle(m, radius * (PI / n as f32).cos() - web);
        let d = panel(&outer, &[hole], 0.044).unwrap();
        let mesh = d.articulated().unwrap();
        closed(&mesh);
        assert!(!hit(&mesh, Vec2::ZERO));
        assert!(hit(&mesh, vec2(radius - web / 2., 0.)));
    }
}

#[test]
fn default_sharp_prism_accepts_a_closing_point_and_round_trips() {
    let d = Design::parse(
        r#"{"name":"Wedge","parts":[{"finish":"stone","form":{
        "kind":"extrude","outline":[[-1,0],[0,0],[1,0],[0,1],[-1,0]],"thickness":0.25}}]}"#,
    )
    .unwrap();
    let restored = Design::parse(&serde_json::to_string(&d).unwrap()).unwrap();
    let mesh = restored.generate(Detail::Near).unwrap();
    assert!((closed(&mesh) - 0.25).abs() < 1e-6);
    assert_eq!(mesh.boxes, d.generate(Detail::Far).unwrap().boxes);
}

#[test]
fn horizontal_frame_stays_open_under_placement_yaw() {
    let mut frame = panel(&rect(-2., -2., 4., 4.), &[rect(-1., -1., 2., 2.)], 0.01).unwrap();
    frame.parts[0].angles = [90., 0., 0.];
    frame.parts[0].at = [0., 0.06, 0.];
    for yaw in [0.0f32, 27., 45., 63.] {
        let root = Mat4::from_rotation_y(yaw.to_radians());
        let (mesh, world) = frame.instance(Detail::Near, root).unwrap();
        tests::check_mesh(&mesh, root, &world);
        assert!(
            world
                .iter()
                .all(|&[x, _, z, w, _, d]| x.abs() - w / 2. > 0.32 || z.abs() - d / 2. > 0.32),
            "yaw={yaw} {world:?}"
        );
    }
}
