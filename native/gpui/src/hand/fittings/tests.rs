use super::*;
use crate::equipment::{Blueprint, Equipment};
use dream_scenery::design::Design;
use glam::Mat4;
use serde_json::json;

fn drawing() -> Design {
    serde_json::from_value(json!({
        "name":"Survey level","suspended":true,"parts":[
            {"finish":"metal","at":[0.02,0.01,-0.12],"form":{"kind":"box","size":[0.076,0.07,0.48],"bevel":0.01}},
            {"finish":"wood","at":[0.02,0.01,0.192],"form":{"kind":"box","size":[0.057,0.063,0.176],"bevel":0.008}},
            {"finish":"metal","at":[0.02,0.056,0.048],"form":{"kind":"box","size":[0.04,0.026,0.04],"bevel":0.003}},
            {"finish":"brass","angles":[90,0,0],"at":[0.02,0.01,-0.55],"form":{"kind":"turn",
                "profile":[[0,0],[0.018,0],[0.02,0.005],[0.02,0.213],[0.018,0.218],[0,0.218]]}}
        ]
    })).unwrap()
}

fn bounds(mesh: &Asset) -> (Vec3, Vec3) {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    for p in &mesh.parts {
        assert!(p.indices.iter().all(|&i| (i as usize) < p.vertices.len()));
        for v in &p.vertices {
            let pos = Vec3::from(v.position);
            assert!(pos.is_finite() && Vec3::from(v.normal).is_normalized());
            lo = lo.min(pos);
            hi = hi.max(pos);
        }
    }
    (lo, hi)
}

#[test]
fn seated_sight_has_a_clear_notch_and_trim_is_bounded() {
    let design = drawing();
    let mut mesh = design.articulated().unwrap();
    let (lo, hi) = bounds(&mesh);
    let triangles = mesh.triangles();
    let original = mesh.boxes.clone();
    let mut available = 33_000;
    fit(&mut mesh, &design.parts, &mut available);
    let (a, b) = bounds(&mesh);
    assert_eq!(mesh.boxes, original);
    assert!(a.cmpge(lo - 0.008).all() && b.cmple(hi + 0.008).all());
    assert!(mesh.triangles() > triangles && mesh.triangles() <= triangles + 33_000 - available);
    // A flat lid or an intact box under two decorative dots blocks this ray.
    let mut ears = [false; 2];
    for part in &mesh.parts {
        for triangle in part.indices.as_chunks::<3>().0 {
            let points = triangle.map(|i| Vec3::from(part.vertices[i as usize].position));
            if points.iter().any(|v| v.y > 0.063) {
                let left = points.iter().all(|v| v.x < 0.018);
                let right = points.iter().all(|v| v.x > 0.022);
                assert!(left || right);
                ears[0] |= left;
                ears[1] |= right;
            }
        }
    }
    assert_eq!(ears, [true, true]);
}

#[test]
fn details_never_refit_the_grip_or_emitter() {
    let build = |detail: bool| {
        let plan: Blueprint = serde_json::from_value(json!({
            "design":drawing(),"onUse":"w.dark=true",
            "hold":{"detail":detail,"length":0.82}
        }))
        .unwrap();
        plan.build().unwrap()
    };
    let (plain, trimmed) = (build(false), build(true));
    let gear = Equipment::default();
    for t in [0., 0.74, 2.31] {
        assert_eq!(plain.grip(&gear, t, t, 0.7), trimmed.grip(&gear, t, t, 0.7));
    }
    assert_eq!(
        plain.emitter(Mat4::IDENTITY),
        trimmed.emitter(Mat4::IDENTITY)
    );
}

#[test]
fn thin_budget_never_removes_the_authored_part() {
    let mut design = drawing();
    let mut dense = design.clone();
    for (repeat, orbit) in [(39, 0.13), (38, 0.22)] {
        dense.parts.push(
            serde_json::from_value(json!({
                "finish":"brass","repeat":repeat,"orbit":orbit,
                "form":{"kind":"ring","radius":0.08,"tube":0.004}
            }))
            .unwrap(),
        );
    }
    let mut loaded = dense.articulated().unwrap();
    let triangles = loaded.triangles();
    let mut left = 105_000 - triangles;
    assert!((1..1000).contains(&left));
    let original = bounds(&loaded);
    fit(&mut loaded, &dense.parts, &mut left);
    assert_eq!(left, 105_000 - triangles);
    assert_eq!(loaded.triangles(), triangles);
    assert_eq!(bounds(&loaded), original);

    // A detached box, repeated arms and a tapered turn are not a sight,
    // stock or straight barrel, even with plenty of budget.
    design.parts.remove(0);
    design.parts[0].repeat = 3;
    let Shape::Turn { profile, .. } = &mut design.parts[2].form else {
        unreachable!()
    };
    profile[3].0 *= 0.72;
    let mut other = design.articulated().unwrap();
    let mut full = 33_000;
    fit(&mut other, &design.parts, &mut full);
    assert_eq!(full, 33_000);
}

#[test]
fn enamel_and_glass_turn_on_their_own_bearing() {
    use crate::geometry::{Batch, Shape as Mesh};
    let mut design = drawing();
    let pivot = vec3(0.02, 0.14, -0.04);
    design.parts.push(serde_json::from_value(json!({
        "finish":"opal","angles":[90,0,0],"at":pivot,"form":{"kind":"ring","radius":0.093,"tube":0.007}
    })).unwrap());
    let plan: Blueprint = serde_json::from_value(json!({
        "design":design,"onUse":"w.dark=true","hold":{},
        "joints":[{"first":4,"parent":0,"pivot":pivot,"axis":[0,1,0],"spin":90}]
    }))
    .unwrap();
    let device = plan.build().unwrap();
    let body_id = device.id;
    let mut held = Equipment::default();
    held.wield(device);
    for t in [0., 0.5, 1.] {
        let mut batch = Batch::default();
        held.draw(&mut batch, Mat4::IDENTITY, t, 0., 0.);
        let (&key, glass) = batch
            .alpha
            .iter()
            .find(|(k, _)| {
                batch
                    .source(**k)
                    .is_some_and(|mesh| mesh.parts.iter().any(|p| p.material == "fire opal"))
            })
            .unwrap();
        let Mesh::Moving(id, slot, true) = key else {
            panic!("expected articulated ring")
        };
        let trim = &batch.opaque[&Mesh::Moving(id, slot, false)];
        assert_eq!(trim[0].transform, glass[0].transform);
        let (&body, solid) = batch
            .opaque
            .iter()
            .find(|(k, _)| matches!(k,Mesh::Moving(k,_,false) if *k==body_id))
            .unwrap();
        let relative = solid[0].transform.inverse() * trim[0].transform;
        assert!(relative.transform_point3(pivot).distance(pivot) < 1e-5);
        let expected = Quat::from_rotation_y(t * TAU / 4.) * Vec3::X;
        assert!(relative.transform_vector3(Vec3::X).distance(expected) < 1e-5);
        let wheel = batch.source(key).unwrap();
        bounds(&wheel);
        assert!(wheel.triangles() + batch.source(body).unwrap().triangles() <= 105_000);
    }
}
