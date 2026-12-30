//! Regression tests for loose-body reservations in placement/accommodate
//! and grounded reversion when clearing loose physics.
use crate::{
    data::{Change, bearing, xz},
    game::Game,
};
use glam::{Vec2, Vec3, Vec3Swizzles, vec2, vec3};

const BLOCK: &str = "box('wood',[0,0.08,0],[0.18,0.16,0.14],0.008)";
const FLAT_DISC: &str = "box('wood',[0,0.008,0],[0.22,0.016,0.22],0)";

fn hall() -> Game {
    let mut g = Game::new(1737324).unwrap();
    g.start();
    g.automatic = false;
    g.set.present.fill(false);
    g
}

fn tick(g: &mut Game, frames: usize) {
    for _ in 0..frames {
        g.tick();
    }
}

fn point(g: &mut Game, eye: Vec2, at: Vec3) {
    g.camera.p = eye;
    let d = at - xz(eye, g.camera.eye);
    g.camera.yaw = bearing(-d.xz());
    g.camera.pitch = (d.y / d.length()).asin();
    g.cut_camera();
}

fn find_body<'a>(g: &'a Game, name: &str) -> &'a crate::dynamics::Loose {
    g.world
        .bodies
        .iter()
        .find(|b| b.prop.name() == name)
        .unwrap_or_else(|| panic!("missing loose body '{name}'"))
}

fn find_prop<'a>(g: &'a Game, name: &str) -> &'a crate::data::Prop {
    g.mood
        .props
        .iter()
        .find(|p| p.name() == name)
        .unwrap_or_else(|| panic!("missing prop '{name}'"))
}

fn overlaps_solid(a: crate::navigation::Solid, b: crate::navigation::Solid) -> bool {
    (a.center - b.center)
        .abs()
        .cmplt((a.size + b.size) * 0.5)
        .all()
}

#[test]
fn accommodate_reserves_live_loose_bodies_at_moved_poses() {
    let mut g = hall();
    g.rule(
        &format!(
            "const r=craft('Roller',15,2,[{BLOCK}]); loose(r,{{velocity:[2.2,0,0],friction:0.4}});"
        ),
        0,
    )
    .unwrap();
    tick(&mut g, 40);
    let body_solid = find_body(&g, "Roller").reservation_solid();
    let live = body_solid.center.xz();
    assert!(
        live.x > 15.4,
        "Roller should have moved away from spawn: {live:?}"
    );

    // A stationary craft placed directly on the live loose body must slide clear.
    let stool_rule = format!(
        "craft('Stool',{:.3},{:.3},[box('wood',[0,0.24,0],[0.38,0.48,0.38])])",
        live.x, live.y
    );
    let mut change = Change::parse(&g.mood, &stool_rule).unwrap();
    let note = g
        .accommodate(&mut change)
        .unwrap()
        .expect("accommodate must slide craft away from live loose body");
    assert!(note.contains("Stool"));
    let stool = change.w.props.last().unwrap();
    assert_ne!(stool.at(), live);
    for s in g.hotel.footprint(stool) {
        assert!(
            !overlaps_solid(s, body_solid),
            "accommodated craft {s:?} must not overlap live loose body {body_solid:?}"
        );
    }

    // Sliding around a guest must also avoid landing on the live loose body.
    // Keep Mira outside Roller's own shoe-contact footprint (0.50 m > 0.32 + 0.09 m)
    // while staying inside guest clearance so SideTable still slides past Roller.
    g.set.present[0] = true;
    g.people[0].pos = live - vec2(0.50, 0.);
    let guest_rule = format!(
        "craft('SideTable',{:.3},{:.3},[box('wood',[0,0.24,0],[0.38,0.48,0.38])])",
        live.x - 0.50,
        live.y
    );
    let mut change2 = Change::parse(&g.mood, &guest_rule).unwrap();
    assert!(g.accommodate(&mut change2).unwrap().is_some());
    let side = change2.w.props.last().unwrap();
    for s in g.hotel.footprint(side) {
        assert!(
            !overlaps_solid(s, body_solid),
            "guest-avoiding slide {s:?} must not land on live loose body {body_solid:?}"
        );
    }

    // A catalog prop placed directly on the live loose body also slides clear,
    // while an unobstructed catalog prop elsewhere stays put (Ok(None)).
    let chair_on = format!("create('chair',{:.3},{:.3})", live.x, live.y);
    let mut chair_change = Change::parse(&g.mood, &chair_on).unwrap();
    assert!(g.accommodate(&mut chair_change).unwrap().is_some());
    let chair = chair_change.w.props.last().unwrap();
    for s in g.hotel.footprint(chair) {
        assert!(!overlaps_solid(s, body_solid));
    }

    let mut clear_chair = Change::parse(&g.mood, "create('chair',12,-3)").unwrap();
    assert!(g.accommodate(&mut clear_chair).unwrap().is_none());

    // Applying the guest-avoiding accommodated craft keeps the live loose body intact and calm.
    let handle_before = find_body(&g, "Roller").id;
    let pos_before = find_body(&g, "Roller").pose.w_axis.truncate();
    g.apply_change(change2, 0).unwrap();
    assert_eq!(find_body(&g, "Roller").id, handle_before);
    tick(&mut g, 20);
    assert!(
        find_body(&g, "Roller")
            .pose
            .w_axis
            .truncate()
            .distance(pos_before)
            < 0.05,
        "Roller must stay calm next to accommodated craft"
    );
}

#[test]
fn find_builds_reserves_same_rule_craft_moved_reverted_and_restored_loose_props() {
    // Probe the preferred floor landing spot from camera (0, 3.2) facing -Z.
    let mut probe = hall();
    probe.camera.p = vec2(0., 3.2);
    probe.camera.yaw = 0.;
    probe.cut_camera();
    probe
        .rule(&format!("loose(buildHere('Probe',[{BLOCK}]))"), 0)
        .unwrap();
    let target = find_prop(&probe, "Probe").at();

    // 1. Same-rule craft() + loose() + buildHere() must not overlap.
    let mut g = hall();
    g.camera.p = vec2(0., 3.2);
    g.camera.yaw = 0.;
    g.cut_camera();
    g.rule(
        &format!(
            "const a=craft('InlineA',{:.3},{:.3},[{BLOCK}]); loose(a);
             const b=buildHere('InlineB',[{BLOCK}]); loose(b);",
            target.x, target.y
        ),
        0,
    )
    .unwrap();
    let a_at = find_prop(&g, "InlineA").at();
    let b_at = find_prop(&g, "InlineB").at();
    assert!(
        a_at.distance(b_at) > 0.18,
        "same-rule craft+loose must be reserved for buildHere: a={a_at:?}, b={b_at:?}"
    );
    let a0 = find_body(&g, "InlineA").pose.w_axis.truncate();
    let b0 = find_body(&g, "InlineB").pose.w_axis.truncate();
    tick(&mut g, 25);
    assert!(
        find_body(&g, "InlineA").pose.w_axis.truncate().distance(a0) < 0.05
            && find_body(&g, "InlineB").pose.w_axis.truncate().distance(b0) < 0.05,
        "same-rule loose builds must settle calmly without interpenetration"
    );

    // 2. Same-rule moveProp() of an existing loose prop + buildHere() reserves its NEW destination.
    let mut g2 = hall();
    g2.camera.p = vec2(0., 3.2);
    g2.camera.yaw = 0.;
    g2.cut_camera();
    g2.rule(
        &format!("const c=craft('Cup1',15,2,[{BLOCK}]); loose(c);"),
        0,
    )
    .unwrap();
    g2.rule("impulse({x:15,y:0.12,z:2.05},0.9,0.5,[1,0,0])", 0)
        .unwrap();
    tick(&mut g2, 20);
    assert!(find_body(&g2, "Cup1").pose.w_axis.x > 15.1);
    g2.rule(
        &format!(
            "moveProp('Cup1',15,2,{:.3},{:.3});
             const c2=buildHere('Cup2',[{BLOCK}]); loose(c2);",
            target.x, target.y
        ),
        0,
    )
    .unwrap();
    let c1 = find_prop(&g2, "Cup1").at();
    let c2 = find_prop(&g2, "Cup2").at();
    assert!(
        c1.distance(c2) > 0.18,
        "moved loose prop destination must be reserved for buildHere: c1={c1:?}, c2={c2:?}"
    );
    let p1 = find_body(&g2, "Cup1").pose.w_axis.truncate();
    let p2 = find_body(&g2, "Cup2").pose.w_axis.truncate();
    tick(&mut g2, 25);
    assert!(
        find_body(&g2, "Cup1").pose.w_axis.truncate().distance(p1) < 0.05
            && find_body(&g2, "Cup2").pose.w_axis.truncate().distance(p2) < 0.05,
        "moved loose prop and same-rule buildHere must settle calmly"
    );

    // 3. Moving an existing loose prop AWAY from target in the same rule frees target.
    let mut g3 = hall();
    g3.camera.p = vec2(0., 3.2);
    g3.camera.yaw = 0.;
    g3.cut_camera();
    g3.rule(
        &format!(
            "const m=craft('Mover',{:.3},{:.3},[{BLOCK}]); loose(m);",
            target.x, target.y
        ),
        0,
    )
    .unwrap();
    g3.rule(
        &format!(
            "moveProp('Mover',{:.3},{:.3},15,2);
             buildHere('Replacer',[{BLOCK}]);",
            target.x, target.y
        ),
        0,
    )
    .unwrap();
    assert!(
        find_prop(&g3, "Replacer").at().distance(target) < 0.01,
        "vacated loose spot should be reusable when the loose prop moves away"
    );

    // 4. Flat floor-cover-height loose props (<= FLOOR_COVER) are still reserved in same-rule builds.
    let mut g4 = hall();
    g4.camera.p = vec2(0., 3.2);
    g4.camera.yaw = 0.;
    g4.cut_camera();
    g4.rule(
        &format!(
            "const d1=craft('Coin1',{:.3},{:.3},[{FLAT_DISC}]); loose(d1);
             const d2=buildHere('Coin2',[{FLAT_DISC}]); loose(d2);
             const d3=buildHere('Coin3',[{FLAT_DISC}]); loose(d3);",
            target.x, target.y
        ),
        0,
    )
    .unwrap();
    let x1 = find_prop(&g4, "Coin1").at();
    let x2 = find_prop(&g4, "Coin2").at();
    let x3 = find_prop(&g4, "Coin3").at();
    assert!(x1.distance(x2) > 0.20 && x1.distance(x3) > 0.20 && x2.distance(x3) > 0.20);

    // 5. Same-rule tabletop moveProp + lift onto table.1 reserves that spot for buildHere({on:'table.1'}).
    let mut probe_table = hall();
    point(
        &mut probe_table,
        vec2(-6.55, -2.2),
        vec3(-6.55, 0.85, -4.85),
    );
    probe_table
        .rule(
            &format!("loose(buildHere('TProbe',[{BLOCK}],{{on:'table.1'}}))"),
            0,
        )
        .unwrap();
    let t_prop = find_prop(&probe_table, "TProbe");
    let t_at = t_prop.at();
    let t_lift = t_prop.finish.lift.unwrap();

    let mut g5 = hall();
    point(&mut g5, vec2(-6.55, -2.2), vec3(-6.55, 0.85, -4.85));
    g5.rule(&format!("loose(craft('TableA',15,2,[{BLOCK}]))"), 0)
        .unwrap();
    g5.rule(
        &format!(
            "moveProp('TableA',15,2,{:.3},{:.3});
             styleProp('TableA',{:.3},{:.3},{{lift:{:.4}}});
             loose(buildHere('TableB',[{BLOCK}],{{on:'table.1'}}));",
            t_at.x, t_at.y, t_at.x, t_at.y, t_lift
        ),
        0,
    )
    .unwrap();
    let ta = find_prop(&g5, "TableA").at();
    let tb = find_prop(&g5, "TableB").at();
    assert!(
        ta.distance(tb) > 0.18,
        "tabletop moved loose prop must be reserved for same-rule buildHere: ta={ta:?}, tb={tb:?}"
    );

    // 6. Same-rule loose(p, null) + buildHere reserves p at its grounded static footprint,
    // and undoRemoval() of a loose prop + buildHere reserves the restored prop.
    let mut g6 = hall();
    g6.camera.p = vec2(0., 3.2);
    g6.camera.yaw = 0.;
    g6.cut_camera();
    g6.rule(
        &format!(
            "const r=craft('Rev',{:.3},{:.3},[{BLOCK}]);
             styleProp('Rev',{:.3},{:.3},{{lift:0.8}});
             loose(r);",
            target.x, target.y, target.x, target.y
        ),
        0,
    )
    .unwrap();
    g6.rule(
        &format!(
            "loose(nearestProp('Rev',{:.3},{:.3}), null);
             loose(buildHere('Beside',[{BLOCK}]));",
            target.x, target.y
        ),
        0,
    )
    .unwrap();
    assert!(find_prop(&g6, "Rev").finish.lift.is_none());
    assert!(
        find_prop(&g6, "Rev")
            .at()
            .distance(find_prop(&g6, "Beside").at())
            > 0.18,
        "grounded reverted prop must be reserved for same-rule buildHere"
    );

    let mut g7 = hall();
    g7.camera.p = vec2(0., 3.2);
    g7.camera.yaw = 0.;
    g7.cut_camera();
    g7.rule(
        &format!(
            "loose(craft('Restored',{:.3},{:.3},[{BLOCK}]))",
            target.x, target.y
        ),
        0,
    )
    .unwrap();
    g7.rule(
        &format!("removeProp('Restored',{:.3},{:.3})", target.x, target.y),
        0,
    )
    .unwrap();
    g7.rule(
        &format!("undoRemoval(); loose(buildHere('AfterUndo',[{BLOCK}]));"),
        0,
    )
    .unwrap();
    assert!(
        find_prop(&g7, "Restored")
            .at()
            .distance(find_prop(&g7, "AfterUndo").at())
            > 0.18,
        "restored loose prop must be reserved for same-rule buildHere"
    );
}

#[test]
fn clearing_loose_grounds_reverted_prop_without_breaking_supported_builds_or_undo() {
    // 1. Finding 7 repro: Pad + Topper({on: pad}) -> loose both -> loose(Topper, null)
    // must ground Topper (lift cleared) rather than floating statically at y=0.201.
    let mut g = hall();
    g.camera.p = vec2(0., 3.2);
    g.camera.yaw = 0.;
    g.cut_camera();
    g.rule(
        &format!(
            "const pad=buildHere('Pad',[box('wood',[0,0.1,0],[0.5,0.2,0.5])]);
             buildHere('Topper',[{BLOCK}],{{on:pad}});"
        ),
        0,
    )
    .unwrap();
    let initial_lift = find_prop(&g, "Topper").finish.lift.unwrap();
    assert!(initial_lift > 0.19 && initial_lift < 0.22);
    assert!(find_prop(&g, "Topper").support.is_some());

    g.rule(
        "loose(w.props.find(p=>p.design?.name==='Topper'));
         loose(w.props.find(p=>p.design?.name==='Pad'));",
        0,
    )
    .unwrap();
    assert!(find_prop(&g, "Topper").support.is_none());
    assert!(find_prop(&g, "Topper").loose.is_some());

    // Reverting Topper to static over a loose Pad must ground it to y=0.
    g.rule(
        "loose(w.props.find(p=>p.design?.name==='Topper'), null);",
        0,
    )
    .unwrap();
    let top = find_prop(&g, "Topper");
    assert!(top.loose.is_none());
    assert!(top.support.is_none());
    assert!(
        top.finish.lift.is_none(),
        "reverted Topper must be grounded, not floating at {:?}",
        top.finish.lift
    );
    let top_slot = g
        .mood
        .props
        .iter()
        .position(|p| p.name() == "Topper")
        .unwrap();
    let top_solids = &g.hotel.solids[g.hotel.prop_solids[top_slot].clone()];
    assert!(!top_solids.is_empty());
    assert!(
        top_solids.iter().all(|s| s.bottom().abs() < 0.01),
        "reverted static solids must sit on the floor: {top_solids:?}"
    );

    // Unrelated edits succeed, and undo/redo cleanly restores loose lifted state & static support!
    g.rule("w.dark=true; create('chair',12,-3);", 0).unwrap();
    g.replay_edit(false, true).unwrap(); // undo unrelated
    assert!(find_prop(&g, "Topper").finish.lift.is_none());
    g.replay_edit(false, true).unwrap(); // undo loose(Topper, null)
    assert!(find_prop(&g, "Topper").loose.is_some());
    assert!((find_prop(&g, "Topper").finish.lift.unwrap() - initial_lift).abs() < 1e-4);
    g.replay_edit(false, true).unwrap(); // undo loose(Topper); loose(Pad)
    assert!(find_prop(&g, "Pad").loose.is_none());
    assert!(find_prop(&g, "Topper").loose.is_none());
    assert!(find_prop(&g, "Topper").support.is_some());
    assert!((find_prop(&g, "Topper").finish.lift.unwrap() - initial_lift).abs() < 1e-4);
    g.replay_edit(true, true).unwrap(); // redo both loose
    g.replay_edit(true, true).unwrap(); // redo loose(Topper, null)
    assert!(find_prop(&g, "Topper").loose.is_none());
    assert!(find_prop(&g, "Topper").finish.lift.is_none());

    // 2. Removing Pad then clearing Topper via direct JS mutation (delete p.loose / p.loose=null)
    // must ALSO ground Topper even when controls.js loose() is bypassed, while preserving color/yaw.
    let mut g2 = hall();
    g2.camera.p = vec2(0., 3.2);
    g2.camera.yaw = 0.;
    g2.cut_camera();
    g2.rule(
        &format!(
            "const pad=buildHere('Pad',[box('wood',[0,0.1,0],[0.5,0.2,0.5])]);
             const top=buildHere('Topper',[{BLOCK}],{{on:pad}});
             styleProp('Topper',top.x,top.z,{{color:0xcc4422}});"
        ),
        0,
    )
    .unwrap();
    g2.rule(
        "loose(w.props.find(p=>p.design?.name==='Topper'));
         loose(w.props.find(p=>p.design?.name==='Pad'));",
        0,
    )
    .unwrap();
    g2.rule(
        "const pad=w.props.find(p=>p.design?.name==='Pad');
         removeProp('Pad',pad.x,pad.z);
         const top=w.props.find(p=>p.design?.name==='Topper');
         delete top.loose;",
        0,
    )
    .unwrap();
    let top2 = find_prop(&g2, "Topper");
    assert!(top2.loose.is_none());
    assert!(
        top2.finish.lift.is_none(),
        "delete top.loose must not leave prop floating"
    );
    assert_eq!(
        top2.finish.color,
        Some(0xcc4422),
        "surface style must survive grounding"
    );

    // 3. Tabletop loose prop -> hide table -> loose(cup, false) grounds cleanly and keeps color.
    let mut g3 = hall();
    point(&mut g3, vec2(-6.55, -2.2), vec3(-6.55, 0.85, -4.85));
    g3.rule(
        &format!(
            "const cup=buildHere('TableCup',[{BLOCK}],{{on:'table.1'}});
             styleProp('TableCup',cup.x,cup.z,{{color:0x2266aa}});
             loose(cup);"
        ),
        0,
    )
    .unwrap();
    assert!(find_prop(&g3, "TableCup").finish.lift.unwrap() > 0.7);
    g3.rule(
        "alter('table.1',{hidden:true});
         loose(w.props.find(p=>p.design?.name==='TableCup'), false);",
        0,
    )
    .unwrap();
    let cup3 = find_prop(&g3, "TableCup");
    assert!(cup3.loose.is_none());
    assert!(cup3.finish.lift.is_none());
    assert_eq!(cup3.finish.color, Some(0x2266aa));

    // 4. Legitimate supported placement and no-op loose(staticSupported, null) keep support + lift.
    let mut g4 = hall();
    point(&mut g4, vec2(-6.55, -2.2), vec3(-6.55, 0.85, -4.85));
    g4.rule(
        &format!(
            "const cup=buildHere('StaticCup',[{BLOCK}],{{on:'table.1'}});
             loose(cup);
             loose(cup, null);"
        ),
        0,
    )
    .unwrap();
    let lift4 = find_prop(&g4, "StaticCup").finish.lift.unwrap();
    assert!(lift4 > 0.7 && find_prop(&g4, "StaticCup").support.is_some());
    // Calling loose(staticSupported, null) on an already-static supported prop must not drop it.
    g4.rule(
        "loose(w.props.find(p=>p.design?.name==='StaticCup'), null); w.dark=true;",
        0,
    )
    .unwrap();
    assert!(find_prop(&g4, "StaticCup").support.is_some());
    assert!((find_prop(&g4, "StaticCup").finish.lift.unwrap() - lift4).abs() < 1e-4);
}

const CHAIN: &str = r#"buildGroup([0,1,2].map(i=>({
    name:'Tile '+i, at:[(i-1)*.051,0],
    parts:[box('porcelain',[0,.045,0],[.014,.09,.045],.002)],
    loose:{mass:.06,friction:.7,spin:i===0?[0,0,-12]:[0,0,0]}
  })),{on:'table',yaw:90})"#;

#[test]
fn common_site_and_local_launch_rotate_together_and_start_a_chain_reaction() {
    let mut g = hall();
    g.rule(CHAIN, 0).unwrap();
    let before = [0, 1, 2].map(|i| {
        let b = find_body(&g, &format!("Tile {i}"));
        (
            b.id,
            b.center(),
            Vec3::from_array(b.prop.loose.as_ref().unwrap().spin),
        )
    });
    for pair in before.windows(2) {
        assert!((pair[1].1 - pair[0].1).abs_diff_eq(vec3(0., 0., -0.051), 1e-4));
        assert_eq!(pair[1].2, Vec3::ZERO);
    }
    assert!(before[0].1.y > 0.8);
    assert!(before[0].2.abs_diff_eq(vec3(-12., 0., 0.), 0.001));
    let mut onset = [None; 3];
    for t in 1..=90 {
        g.tick();
        for (i, (id, _, _)) in before.iter().enumerate() {
            let pose = g.world.bodies.iter().find(|b| b.id == *id).unwrap().pose;
            if pose.y_axis.y < 0.96 {
                onset[i].get_or_insert(t);
            }
        }
    }
    assert!(
        onset.iter().all(Option::is_some) && onset[0] < onset[1] && onset[1] < onset[2],
        "{onset:?}"
    );
}

#[test]
fn common_site_follows_a_new_support_and_can_undo_a_single_member() {
    let mut g = hall();
    g.rule(r#"const base=buildHere("Bench",[box("wood",[0,.36,0],[1,.72,.65])],0);
        const [a,b]=buildGroup([-.25,.25].map((x,i)=>({name:"Mug "+i,at:[x,0],
          parts:[box('brass',[0,.055,0],[.12,.11,.12])]})),{on:base,yaw:0});
        if(a.x!==0 && (positionOf(b).y<.7 || Math.abs(b.x-a.x-.5)>.001))throw Error('Wrong placement')"#,0).unwrap();
    let a = find_prop(&g, "Mug 0");
    let b = find_prop(&g, "Mug 1");
    assert!(a.support.is_some() && b.support.is_some() && a.finish.lift == b.finish.lift);
    let old = find_prop(&g, "Bench").at();
    assert!((b.at() - a.at()).abs_diff_eq(vec2(0.5, 0.), 0.001));
    let turned = [a, b].map(|p| {
        let d = p.at() - old;
        old + vec2(d.y, -d.x)
    });
    g.rule("styleProp('Bench',0,0,{yaw:90})", 0).unwrap();
    let a = find_prop(&g, "Mug 0");
    assert!(a.at().abs_diff_eq(turned[0], 0.001));
    g.rule("removeProp('Mug 1',0,0)", 0).unwrap();
    assert!(g.mood.props.iter().all(|p| p.name() != "Mug 1"));
    g.replay_edit(false, true).unwrap();
    assert!(find_prop(&g, "Mug 1").at().abs_diff_eq(turned[1], 0.001));
}

#[test]
fn group_placement_rejects_interpenetration_and_does_not_commit_part_of_a_set() {
    let mut g = hall();
    let n = g.mood.props.len();
    for bad in [
        CHAIN.replace(".051", ".008"),
        CHAIN.replace(".051", "8"),
        CHAIN.replace("yaw:90", "yaw:90,on:'nowhere'"),
    ] {
        let result = g.rule(&bad, 0);
        assert!(result.is_err(), "{result:?}");
        assert_eq!(g.mood.props.len(), n);
    }
}

#[test]
fn deferred_group_uses_one_new_site_on_release() {
    let mut g = hall();
    g.rule(
        &format!("inSeconds(1,{})", serde_json::to_string(CHAIN).unwrap()),
        0,
    )
    .unwrap();
    assert!(!g.world.bodies.iter().any(|b| b.prop.name() == "Tile 0"));
    tick(&mut g, 61);
    let a = find_body(&g, "Tile 0");
    let c = find_body(&g, "Tile 2");
    assert!(a.center().y > 0.7);
    assert!((a.center().distance(c.center()) - 0.102).abs() < 0.01);
}

#[test]
fn grouped_placement_checks_every_pivot_not_the_invisible_origin() {
    let bounds = [-4., -4., 4., 4.];
    let layout = super::Layout {
        pivots: vec![(vec3(1., 0., 0.), 12.), (vec3(2., -0.3, 0.), 4.)],
        ..Default::default()
    };
    assert!(!layout.fits_height(0.2));
    assert!(layout.fits_height(1.));
    assert!(!layout.fits_height(4.5));
    assert!(layout.fits_room(vec2(-4.5, 0.), bounds));
    assert!(!layout.fits_room(vec2(2.5, 0.), bounds));
    assert!(!layout.fits_room(vec2(22., 0.), [-24., -17., 24., 17.]));
}

#[test]
fn grouped_placement_requires_a_real_physics_description() {
    let mut g = hall();
    for bad in ["1", "0", "'true'", "[]"] {
        let code = format!(
            "buildGroup([{{name:'One',at:[0,0],parts:[{BLOCK}],loose:{bad}}},{{name:'Two',at:[1,0],parts:[{BLOCK}]}}])"
        );
        let err = g.rule(&code, 0).unwrap_err();
        assert!(err.to_string().contains("Set loose"), "{err}");
    }
}

#[test]
fn explicitly_lifted_reversions_reserve_their_true_height_on_a_table() {
    let mut baseline = hall();
    baseline
        .rule(
            &format!("loose(buildHere('First',[{BLOCK}],{{on:'table.1'}}))"),
            0,
        )
        .unwrap();
    let p = find_prop(&baseline, "First");
    let (x, z, y) = (p.x, p.z, p.finish.lift.unwrap());
    for removed in [false, true] {
        let mut g = hall();
        g.rule(&format!("loose(craft('Cube',{x},{z},[{BLOCK}]))"), 0)
            .unwrap();
        if removed {
            g.rule(&format!("removeProp('Cube',{x},{z})"), 0).unwrap();
        }
        let restore = if removed { "undoRemoval();" } else { "" };
        g.rule(
            &format!(
                "{restore}
            loose(nearestProp('Cube',{x},{z}),null);
            styleProp('Cube',{x},{z},{{lift:{y}}});
            loose(buildHere('Second',[{BLOCK}],{{on:'table.1'}}));"
            ),
            0,
        )
        .unwrap();
        let cube = find_prop(&g, "Cube");
        assert_eq!(cube.finish.lift, Some(y));
        assert!(cube.at().distance(find_prop(&g, "Second").at()) > 0.18);
    }
}
