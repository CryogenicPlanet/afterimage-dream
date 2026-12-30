use dream_scenery::{Detail, design::Design};
use serde_json::json;
const ORRERY: &str = include_str!("../examples/orrery.json");

#[test]
fn new_asset_works_at_both_distances() {
    let d = Design::parse(ORRERY).unwrap();
    let near = d.generate(Detail::Near).unwrap();
    let far = d.generate(Detail::Far).unwrap();
    assert!(near.triangles() > far.triangles());
    assert_eq!(near.boxes, far.boxes);
    // Sweeps and rings must keep their centres open. A box per
    // component would turn all of the intersecting rings into solids.
    let copies = d.parts.iter().map(|p| p.repeat as usize).sum::<usize>();
    assert!((copies + 1..=32 * copies).contains(&near.boxes.len()));
    for asset in [&near, &far] {
        for vert in asset
            .parts
            .iter()
            .flat_map(|p| &p.vertices)
            .filter(|v| v.position[1] > 0.055)
        {
            assert!(
                asset
                    .boxes
                    .iter()
                    .any(|b| (0..3)
                        .all(|i| (vert.position[i] - b[i]).abs() <= 0.5 * b[i + 3] + 1e-5)),
                "uncovered vertex {:?}",
                vert.position
            );
        }
    }
    assert_eq!(near.parts.iter().filter(|p| p.emission > 0.).count(), 1);
    let recovered = Design::parse(&serde_json::to_string(&d).unwrap()).unwrap();
    assert_eq!(near.boxes, recovered.generate(Detail::Near).unwrap().boxes);
}

#[test]
fn leaves_the_path_under_an_arch_open() {
    let d=Design::parse(r#"{"name":"Gate","parts":[
      {"at":[0,1.2,0],"orbit":1.5,"repeat":2,"finish":"stone","form":{"kind":"box","size":[0.3,2.4,0.3]}},
      {"at":[0,2.55,0],"finish":"wood","form":{"kind":"box","size":[0.3,0.3,3.5]}}
    ]}"#).unwrap().generate(Detail::Near).unwrap();
    assert_eq!(d.boxes.len(), 3);
    assert!(
        !d.boxes
            .iter()
            .any(|b| b[2].abs() < b[5] / 2. + 0.3 && b[1] - b[4] * 0.5 < 1.8)
    );
}

#[test]
fn rejects_unbounded_and_invalid_input() {
    for bad in [
        json!({"finish":"wood","form":{"kind":"ring","tube":2,"radius":1}}),
        json!({"finish":"ink","form":{"kind":"oval","size":[-1,1,1]}}),
        json!({"finish":"wood","form":{"kind":"tube","path":[[0,0,0],[0,0,0]],"radius":0.05}}),
        json!({"finish":"wood","repeat":49,"form":{"kind":"box","size":[1,1,1]}}),
        json!({"finish":"light","color":"special","form":{"kind":"box","size":[1,1,1]}}),
        json!({"finish":"glass","form":{"kind":"turn","profile":[[0,2],[0,3]]}}),
        json!({"finish":"glass","form":{"kind":"turn","profile":[[0,2],[1,3]]},"extra":false}),
    ] {
        assert!(Design::parse(&json!({"name":"Bad","parts":[bad]}).to_string()).is_err());
    }
    assert!(Design::parse(&"X".repeat(25000)).is_err());
    let mut d = Design::parse(ORRERY).unwrap();
    d.parts[0].at[1] = 6.95;
    assert!(d.generate(Detail::Near).is_err());
    d.parts[0].at[1] = 0.;
    for p in &mut d.parts {
        p.repeat = 30;
    }
    assert!(d.generate(Detail::Near).is_err());
}

#[test]
fn keeps_supported_assemblies_at_the_requested_location() {
    let mut design = Design::parse(
        r#"{"name":"Bracket","parts":[
      {"finish":"wood","at":[1,0.42,-3],"form":{"kind":"box","size":[0.1,0.84,0.1]}},
      {"finish":"gold","at":[1,1.21,-3],"form":{"kind":"oval","size":[0.2,0.2,0.2]}}
    ]}"#,
    )
    .unwrap();
    assert!(design.generate(Detail::Near).is_err());
    design.suspended = true;
    assert!(design.generate(Detail::Near).is_ok());
    design.suspended = false;
    design.parts[1].at[1] = 0.92;
    let made = design.generate(Detail::Near).unwrap();
    assert!(
        made.boxes
            .iter()
            .all(|b| b[0].abs() < 0.005 && b[2].abs() < 0.005)
    );
    assert!(
        made.parts
            .iter()
            .flat_map(|p| &p.vertices)
            .all(|v| v.position[0].abs() < 0.11 && v.position[2].abs() < 0.11)
    );
}

#[test]
fn model_generated_tripod_has_connected_mount_and_three_feet() {
    let live = Design::parse(include_str!("../examples/telescope.json")).unwrap();
    let mesh = live.generate(Detail::Near).unwrap();
    // The feet are thinner than the collider cutoff. Check the contact points
    // on the visible mesh directly, coalescing the vertices along each seam.
    let mut feet = Vec::<[f32; 3]>::new();
    for v in mesh.parts.iter().flat_map(|p| &p.vertices) {
        let [x, y, z] = v.position;
        if y < 0.001 && !feet.iter().any(|p| (p[0] - x).hypot(p[2] - z) < 0.06) {
            feet.push(v.position);
        }
    }
    assert_eq!(feet.len(), 3);
    assert!(feet.iter().all(|p| p[0].hypot(p[2]) > 0.3));
    assert!(mesh.triangles() > 500);
}
