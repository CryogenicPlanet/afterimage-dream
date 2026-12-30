use super::*;

const BEACONS: &str = r#"
    landmark("Beacon",-18,-55,2,[box("stone",[0,2.5,0],[1.5,5,.5],0)],{spin:9});
    echoLandmark("Beacon",1,-24,3);
    echoLandmark("Beacon",18,-55,2);
"#;

#[test]
fn tint_and_erase_only_the_aimed_landmark_copy() {
    let mut g = scene(613998);
    let original = g.mood.clone();
    g.camera.p = vec2(1., -16.6);
    g.camera.yaw = 0.;
    g.camera.pitch = 0.;
    edit(&mut g, BEACONS);
    let built = g.mood.clone();
    let copies = &built.environment.landscape.landmarks[0].placements;
    let b: serde_json::Value = serde_json::from_str(&g.world_brief()).unwrap();
    assert_eq!(b["aimedLandmark"]["name"], "Beacon");
    assert_eq!(b["aimedLandmark"]["index"], 2);
    let line = g
        .rule("adjustLandmark('Beacon',{color:'#e11249'},2)", 0)
        .unwrap();
    assert!(line.contains("Beacon #2 changes colour"), "{line}");
    let env = &g.mood.environment;
    assert_eq!(env.landmark_focus(&built.environment), Some(vec2(1., -24.)));
    let view =
        crate::environment::survey(g.hotel.seed, g.hotel.footprint_site(), &env.landscape).unwrap();
    assert_eq!(view.assemblies.len(), 1);
    let anchors = &view.assemblies[0].anchors;
    assert_eq!(
        anchors.iter().map(|a| a.color).collect::<Vec<_>>(),
        [None, Some(0xe11249), None]
    );
    edit(&mut g, "adjustLandmark('Beacon',{color:null},2)");
    assert_eq!(g.mood, built);

    let line = g.rule("eraseLandmark('Beacon',2)", 0).unwrap();
    assert!(
        line.contains("2 copies of Beacon") && !line.contains("appear"),
        "{line}"
    );
    let env = &g.mood.environment;
    assert_eq!(env.landmark_focus(&built.environment), Some(vec2(1., -24.)));
    assert_eq!(
        env.landscape.landmarks[0].placements,
        [copies[0], copies[2]]
    );
    let receipt = env.receipt(&built.environment, g.hotel.seed, g.hotel.footprint_site());
    assert!(receipt.contains("Beacon · 2 total, 1 moving"), "{receipt}");
    edit(
        &mut g,
        "eraseLandmark('Beacon',1);eraseLandmark('Beacon',1)",
    );
    assert_eq!(g.mood, original);
}

#[test]
fn remodeling_a_landmark_preserves_positions_and_other_designs() {
    let mut g = scene(613998);
    edit(&mut g, BEACONS);
    let original = g.mood.environment.landscape.landmarks[0].clone();
    edit(
        &mut g,
        r#"reshapeLandmark("Beacon",parts=>{
        parts[0].finish="gold";
        return [...parts,oval("light#278bff",[0,5,0],[.4,.4,.4])];
    },2,"Blue beacon")"#,
    );
    let groups = &g.mood.environment.landscape.landmarks;
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].design, original.design);
    assert_eq!(
        groups[0].placements,
        [original.placements[0], original.placements[2]]
    );
    assert_eq!(groups[1].design.name, "Blue beacon");
    assert_eq!(groups[1].design.parts.len(), 2);
    assert_eq!(groups[1].placements, [original.placements[1]]);
    let split = groups.clone();
    edit(
        &mut g,
        "reshapeLandmark('Beacon',p=>[...p,hoop('gold',[0,2,0],1,.05)])",
    );
    let groups = &g.mood.environment.landscape.landmarks;
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].placements, split[0].placements);
    assert_eq!(groups[0].design.parts.len(), 2);
    assert_eq!(groups[1], split[1]);
    edit(&mut g, "reshapeLandmark('Blue beacon',p=>p.slice(0,1),1)");
    let groups = &g.mood.environment.landscape.landmarks;
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[1].placements, split[1].placements);
    assert_eq!(groups[1].design.parts.len(), 1);
}

#[test]
fn invalid_landmark_targets_abort_the_whole_edit() {
    let mut g = scene(613998);
    edit(&mut g, BEACONS);
    let built = g.mood.clone();
    for bad in [
        "eraseLandmark('Beakon')",
        "eraseLandmark('Beacon',0)",
        "eraseLandmark('Beacon',4)",
        "eraseLandmark('Beacon',null)",
        "adjustLandmark('Beacon',{color:0x1000000},2)",
        "reshapeLandmark('Beacon',p=>[...p,...p],2)",
        "reshapeLandmark('Beacon',p=>[...p,...p],2,'Beacon')",
        "reshapeLandmark('Beacon',p=>[],2,'New')",
        "reshapeLandmark('Beacon',p=>[box('stone',[0,1,0],[1,30,1])],2,'New')",
    ] {
        assert!(
            g.rule(&format!("w.dark=!w.dark;{bad}"), 0).is_err(),
            "{bad}"
        );
        assert_eq!(g.mood, built);
    }
}
