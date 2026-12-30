use dream_scenery::{
    Asset, Detail, KINDS, Library, build, fall, form, generate, wick, with_gravity,
};
use glam::Vec3;
use std::sync::Arc;

fn check(asset: &Asset, kind: &str) {
    assert!(
        asset.triangles() > 0 && asset.triangles() < 350_000,
        "{kind} exceeds the instance budget"
    );
    assert!(asset.parts.len() < 42);
    for p in &asset.parts {
        assert!(!p.vertices.is_empty() && !p.indices.is_empty());
        assert_eq!(p.indices.len() % 3, 0, "{kind} has a partial triangle");
        assert!(p.indices.iter().all(|&i| (i as usize) < p.vertices.len()));
        assert!(p.color.iter().all(|c| (0.0..=1.).contains(c)));
        for v in &p.vertices {
            assert!(
                v.position.iter().all(|x| x.is_finite() && x.abs() < 25.),
                "Bad {kind} vertex"
            );
            assert!(v.uv.iter().all(|u| u.is_finite()));
            assert!(
                (Vec3::from_array(v.normal).length() - 1.).abs() < 0.0001,
                "Bad {kind} normal"
            );
        }
    }
    for b in &asset.boxes {
        assert!(b.iter().all(|v| v.is_finite()));
        assert!(b[3..].iter().all(|v| *v > 0.));
    }
}
#[test]
fn variants_and_levels() {
    for &kind in KINDS {
        for seed in [0, 1, 2, 3, 4, 5, 6, 11, 1737324, u32::MAX] {
            let a = generate(kind, seed).unwrap();
            check(&a, kind);
            let b = build(kind, seed, 1., Detail::Far).unwrap();
            check(&b, kind);
            assert_eq!(a.boxes, b.boxes);
            assert!(b.triangles() <= a.triangles());
            let c = generate(kind, seed).unwrap();
            assert_eq!(c.triangles(), a.triangles());
            assert_eq!(a.parts.len(), c.parts.len());
            for (p, q) in a.parts.iter().zip(c.parts.iter()) {
                assert_eq!(p.color, q.color);
                assert_eq!(p.indices, q.indices);
                assert!(
                    p.vertices
                        .iter()
                        .zip(&q.vertices)
                        .all(|(v, w)| v.position == w.position)
                );
            }
        }
    }
}
#[test]
fn doors_swing_and_rugs_clear() {
    let clear = |kind| {
        !generate(kind, 1)
            .unwrap()
            .boxes
            .iter()
            .any(|b| b[0].abs() < b[3] / 2. + 0.24 && b[1] - b[4] * 0.5 < 1.8)
    };
    assert!(!clear("door"));
    assert!(!clear("leaf"));
    assert!(clear("jamb"));
    assert!(clear("runner") && clear("rug"));
    for i in 0..5 {
        let [x, y, z, h] = wick(i).unwrap();
        assert!(x.abs() < 0.45 && z.abs() < 0.1 && y > 1.3 && y < 1.7 && h > 0.19);
    }
    assert!(wick(-1).is_none() && wick(5).is_none());
}
#[test]
fn vehicle_and_occupants_fit() {
    for seed in 0..48 {
        let a = generate("car", seed).unwrap();
        let height = |part: &str| {
            a.parts
                .iter()
                .filter(|p| p.material == part)
                .flat_map(|p| &p.vertices)
                .map(|v| v.position[1])
                .fold(-1., f32::max)
        };
        let top = height("enamel");
        assert!((1.27..1.61).contains(&top));
        assert!(height("leather") < top - 0.11);
        let bottom = a
            .parts
            .iter()
            .filter(|p| p.material == "tyre")
            .flat_map(|p| &p.vertices)
            .map(|v| v.position[1])
            .fold(1., f32::min);
        assert!(bottom.abs() < 0.001);
    }
}
#[test]
fn water_responds_to_gravity() {
    for g in [0., 0.2, 1., 2., 4.] {
        let p = fall(2.1, 0.3, g, 24);
        assert_eq!(p.len(), 24);
        let [z, y, t] = *p.last().unwrap();
        if g == 0. {
            assert!(p.iter().all(|sample| sample[1] == 0.));
        } else {
            assert!((y - 2.1).abs() < 0.00001);
        }
        assert!((z - 0.3 * t).abs() < 0.0001);
        assert!(p.windows(2).all(|q| q[1][2] > q[0][2]));
        for kind in ["waterfall", "fountain"] {
            let a = with_gravity(kind, 31, g).unwrap();
            check(&a, kind);
            assert_eq!(a.boxes, generate(kind, 31).unwrap().boxes);
        }
    }
    let normal = fall(2., 0.45, 1., 24);
    let moon = fall(2., 0.45, 0.2, 24);
    assert!(moon[23][0] > 2. * normal[23][0]);
    assert!(with_gravity("fountain", 1, f32::NAN).is_none());
    assert!(form("unknown", 0).is_none());
}
#[test]
fn shared_cached_assets_survive_eviction() {
    let cap = generate("car", 0).unwrap().bytes();
    let mut lib = Library::new(cap);
    let a = lib.get("car", 0, 1., Detail::Near).unwrap();
    let b = lib.get("car", 0, 0.2, Detail::Near).unwrap();
    assert!(Arc::ptr_eq(&a, &b));
    for seed in 0..12 {
        lib.get("chair", seed, 1., Detail::Near).unwrap();
    }
    assert!(lib.cached_bytes() <= cap);
    assert!(a.triangles() > 1000);
    let c = lib.get("car", 0, 1., Detail::Near).unwrap();
    assert!(!Arc::ptr_eq(&a, &c));
    assert_eq!(a.parts[0].indices, c.parts[0].indices);
}
