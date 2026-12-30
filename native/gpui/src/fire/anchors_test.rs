use super::*;
use crate::geometry::Shape;
use dream_scenery::TablePart;
use glam::vec3;

fn game() -> Game {
    let mut g = Game::new(613998).unwrap();
    g.start();
    g.automatic = false;
    g
}

fn twins() -> Game {
    let mut g = game();
    g.rule("create('wall',18,3);create('wall',18,6)", 0)
        .unwrap();
    g
}

fn ignite_wall(g: &mut Game) -> Vec3 {
    let hit = g.raycast(vec3(18., 1.2, 4.2), -Vec3::Z, 2., false).unwrap();
    assert_eq!(hit.prop(g).unwrap().z, 3.);
    g.rule(&format!("igniteSurface({})", hit.brief(g, 0)), 0)
        .unwrap();
    assert!(g.world.fire.origin.unwrap().distance(hit.at) < 0.001);
    hit.at
}

#[test]
fn fire_follows_the_struck_twin_after_move_and_index_change() {
    let mut g = twins();
    let at = ignite_wall(&mut g);
    g.rule("moveProp('wall',18,3,17,3); w.props.reverse()", 0)
        .unwrap();
    assert!(g.world.fire.origin.unwrap().distance(at - Vec3::X) < 0.001);
    g.rule("removeProp('wall',18,6)", 0).unwrap();
    assert!(g.world.fire.origin.unwrap().distance(at - Vec3::X) < 0.001);
}

#[test]
fn fire_does_not_transfer_to_a_twin_at_the_old_address() {
    let mut g = twins();
    ignite_wall(&mut g);
    g.rule("removeProp('wall',18,3);moveProp('wall',18,6,18,3)", 0)
        .unwrap();
    assert!(!g.mood.fire && g.world.fire.hot.is_empty());
}

fn volley(first: &str) -> Game {
    let mut g = twins();
    let code = format!(
        r#"const shot={{from:{{x:18,y:1.2,z:4.2}},to:{{x:18,y:1.2,z:3}},speed:60,gravity:0}};
        launch(shot,"{first}"); launch(shot,"announce(hit.aimedProp.name);igniteSurface(hit)")"#
    );
    g.rule(&code, 0).unwrap();
    for _ in 0..4 {
        g.step_flight();
    }
    assert_eq!(g.mood.news, "wall", "{}", g.speech);
    g
}

#[test]
fn simultaneous_fire_impacts_cannot_light_the_replacement() {
    let g = volley("removeProp('wall',18,3);moveProp('wall',18,6,18,3)");
    assert_eq!(g.mood.removed.len(), 1);
    assert!(!g.mood.fire && g.world.fire.hot.is_empty());
}

#[test]
fn simultaneous_fire_impacts_follow_the_original_local_face() {
    let g = volley("moveProp('wall',18,3,17,3);moveProp('wall',18,6,18,3)");
    let moved = g.world.fire.origin.unwrap();
    assert!((moved.x - 17.).abs() < 0.001, "{moved:?}");
}

#[test]
fn fire_rides_the_same_plate_in_flight_and_at_rest() {
    let mut g = game();
    g.rule("blast({x:6.4,y:1.21274,z:-7.84,normal:[0,0,1]},3,2)", 0)
        .unwrap();
    let shape = Shape::Setting(TablePart::Plate, false);
    for _ in 0..6 {
        g.tick();
    }
    let plates = &g.hotel.room.opaque[&shape];
    let (mut i, pose) = plates
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a.transform.w_axis.y.total_cmp(&b.transform.w_axis.y))
        .map(|(i, p)| (i, p.transform))
        .unwrap();
    let up = pose.y_axis.truncate().normalize();
    let eye = pose.transform_point3(vec3(0., 0.06, 0.));
    let hit = g.raycast(eye, -up, 0.055, false).unwrap();
    let local = pose.inverse().transform_point3(hit.at);
    assert!(local.distance(vec3(0., 0.02, 0.)) < 0.001, "{local:?}");
    g.rule(&format!("igniteSurface({})", hit.brief(&g, 0)), 0)
        .unwrap();
    for tick in 0..100 {
        if tick == 10 {
            // An earlier table now owns the old draw slot.
            let count = g.hotel.room.opaque[&shape].len();
            assert!(g.scatter_service(vec3(-6.55, 1.34, -4.85), 2., 3.).changed);
            let extra = g.hotel.room.opaque[&shape].len() - count;
            assert!(extra > 0);
            i += extra;
        }
        let frame = g.hotel.room.opaque[&shape][i].transform;
        let at = frame.transform_point3(local);
        assert!(
            g.world.fire.marks.iter().any(|m| m.lit()
                && m.at.distance(at) < 0.001
                && m.normal.dot(frame.y_axis.truncate().normalize()) > 0.999),
            "plate at tick {tick}: expected {at:?}, got {:?}",
            g.world.fire.hot
        );
        g.tick();
    }
}

#[test]
fn a_tool_cannot_retarget_a_replacement_and_releases_the_contact_afterwards() {
    let mut g = twins();
    g.camera.p = glam::vec2(18., 4.2);
    g.camera.yaw = 0.;
    g.camera.pitch = 0.;
    g.cut_camera();
    g.rule(r#"wield("Swap", [box("wood",[0,0,0],[.08,.08,.4])],
        "announce(hit.aimedProp.name);removeProp('wall',18,3);moveProp('wall',18,6,18,3);igniteSurface(hit)")"#, 0).unwrap();
    g.use_equipment();
    assert_eq!(g.mood.news, "wall", "{}", g.speech);
    assert_eq!(g.mood.removed.len(), 1);
    assert!(!g.mood.fire && g.world.fire.hot.is_empty());
    let next = g.sightline(3.);
    g.rule(&format!("igniteSurface({})", next.brief(&g, 0)), 0)
        .unwrap();
    assert!(g.world.fire.origin.unwrap().distance(next.at) < 0.001);
}

#[test]
fn fresh_instance_with_unchanged_geometry_cannot_inherit_fire() {
    let mut g = twins();
    ignite_wall(&mut g);
    g.rule(
        "w.props[w.props.length-2]={asset:'wall',x:18,z:3}; w.snow=.25",
        0,
    )
    .unwrap();
    assert_eq!(g.mood.snow, 0.25);
    assert!(!g.mood.fire && g.world.fire.hot.is_empty());
}

#[test]
fn fire_on_a_set_plate_follows_it_when_the_table_splits() {
    let mut g = game();
    g.rule("create('table',18,1.5)", 0).unwrap();
    let at = vec3(18., 0., 1.5) + dream_scenery::table_items(0)[0].at;
    let eye = at + vec3(0.12, 0.11, 0.);
    let hit = g.raycast(eye, -Vec3::Y, 0.12, false).unwrap();
    let local = hit.at - at;
    assert!(local.y > 0.02 && local.y < 0.04, "{local:?}");
    g.rule(&format!("igniteSurface({})", hit.brief(&g, 0)), 0)
        .unwrap();
    assert!(g.scatter_service(vec3(18., 1.34, 1.5), 2., 3.).changed);
    for _ in 0..9 {
        g.tick();
    }
    let frame = g.hotel.room.opaque[&Shape::Setting(TablePart::Plate, false)][0].transform;
    let expected = frame.transform_point3(local);
    assert!(expected.distance(hit.at) > 0.05, "plate did not fly");
    assert!(
        g.world
            .fire
            .hot
            .iter()
            .any(|p| p.distance(expected) < 0.001),
        "expected {expected:?}, got {:?}",
        g.world.fire.hot
    );
}

#[test]
fn a_burning_shard_keeps_its_own_flight() {
    let mut g = game();
    g.rule("create('table',18,1.5)", 0).unwrap();
    assert!(g.scatter_service(vec3(18., 1.34, 1.5), 2., 3.).changed);
    for _ in 0..9 {
        g.tick();
    }
    let shape = Shape::Setting(TablePart::Shard, false);
    let mesh = g.hotel.room.source(shape).unwrap();
    let part = mesh
        .parts
        .iter()
        .find(|p| !crate::geometry::translucent(p))
        .unwrap();
    let [a, b, c] =
        part.indices.as_chunks::<3>().0[0].map(|i| Vec3::from(part.vertices[i as usize].position));
    let local = (a + b + c) / 3.;
    let frame = g.hotel.room.opaque[&shape][0].transform;
    let at = frame.transform_point3(local);
    let n = frame.transform_vector3((b - a).cross(c - a)).normalize();
    let point = |p: Vec3| serde_json::json!({"x":p.x,"y":p.y,"z":p.z});
    let launch = format!(
        "launch({{from:{},to:{},speed:10,gravity:0}},'igniteSurface(hit)')",
        point(at + n * 0.0002),
        point(at - n * 0.01)
    );
    g.rule(&launch, 0).unwrap();
    g.step_flight();
    assert!(
        g.world.fire.origin.is_some_and(|p| p.distance(at) < 0.0001),
        "expected {at:?}, got {:?}: {}",
        g.world.fire.hot,
        g.speech
    );
    for _ in 0..8 {
        g.tick();
        let frame = g.hotel.room.opaque[&shape][0].transform;
        let expected = frame.transform_point3(local);
        assert!(
            g.world
                .fire
                .hot
                .iter()
                .any(|p| p.distance(expected) < 0.0001),
            "expected {expected:?}, got {:?}",
            g.world.fire.hot
        );
    }
}

#[test]
fn projectile_control_keeps_the_original_face_when_the_launch_callback_moves_it() {
    let mut g = game();
    g.rule(
        r#"interact(create('wall',18,3),{label:"Heat",onHit:"announce(hit.action);igniteSurface(hit)"});
        create('wall',18,6);
        launch({from:[18,1.2,4.2],to:[18,1.2,3],speed:60,gravity:0},
            "moveProp('wall',18,3,17,3);moveProp('wall',18,6,18,3)")"#,
        0,
    )
    .unwrap();
    for _ in 0..4 {
        g.step_flight();
    }
    assert_eq!(g.mood.news, "projectile", "{}", g.speech);
    let moved = g.world.fire.origin.unwrap();
    assert!((moved.x - 17.).abs() < 0.001, "{moved:?}");
}

#[test]
fn a_control_cannot_ignite_its_own_replacement() {
    let mut g = game();
    g.camera.p = glam::vec2(18., 4.2);
    g.camera.yaw = 0.;
    g.camera.pitch = 0.;
    g.cut_camera();
    g.rule(
        r#"interact(create('wall',18,3),{label:"Switch",onUse:
        "announce(hit.action);removeProp('wall',18,3);moveProp('wall',18,6,18,3);igniteSurface(hit)"});
        create('wall',18,6)"#,
        0,
    )
    .unwrap();
    assert!(g.use_mechanism());
    assert_eq!(g.mood.news, "use", "{}", g.speech);
    assert_eq!(g.mood.removed.len(), 1);
    assert!(!g.mood.fire && g.world.fire.hot.is_empty());
}

#[test]
fn moving_a_rug_keeps_its_heat_and_leaves_the_twin_cold() {
    let mut g = game();
    g.rule("create('rug',18,3);create('rug',18,7)", 0).unwrap();
    let hit = g
        .raycast(vec3(18., 0.3, 3.), -Vec3::Y, 0.32, false)
        .unwrap();
    assert_eq!(hit.prop(&g).unwrap().asset, "rug");
    g.rule(&format!("igniteSurface({})", hit.brief(&g, 0)), 0)
        .unwrap();
    let at = g.world.fire.origin.unwrap();
    g.rule("moveProp('rug',18,3,15,3);moveProp('rug',18,7,18,3)", 0)
        .unwrap();
    assert!(
        g.world
            .fire
            .origin
            .is_some_and(|p| p.distance(at - Vec3::X * 3.) < 0.001),
        "expected heat on the moved rug, got {:?}",
        g.world.fire.hot
    );
    g.rule("removeProp('rug',15,3)", 0).unwrap();
    assert!(!g.mood.fire && g.world.fire.hot.is_empty());
}

#[test]
fn a_burning_gift_or_taper_stays_with_the_prop_after_a_body_rebuild() {
    for asset in ["gift", "candelabra"] {
        let mut g = game();
        g.rule(&format!("create('{asset}',18,3);create('{asset}',18,6)"), 0)
            .unwrap();
        let hit = if asset == "gift" {
            g.raycast(vec3(18., 1.45, 4.2), -Vec3::Z, 2., false)
        } else {
            let [x, y, z, _] = dream_scenery::wick(2).unwrap();
            g.raycast(vec3(18. + x, y + 0.05, 3. + z), -Vec3::Y, 0.08, false)
        }
        .unwrap();
        assert_eq!(hit.prop(&g).unwrap().asset, asset);
        g.rule(&format!("igniteSurface({})", hit.brief(&g, 0)), 0)
            .unwrap();
        assert!(g.world.fire.origin.unwrap().distance(hit.at) < 0.001);
        g.rule(
            &format!("moveProp('{asset}',18,3,17,3);moveProp('{asset}',18,6,18,3)"),
            0,
        )
        .unwrap();
        assert!(
            g.world
                .fire
                .origin
                .is_some_and(|p| p.distance(hit.at - Vec3::X) < 0.001),
            "{asset} moved, got {:?}",
            g.world.fire.hot
        );
        g.rule(
            &format!("removeProp('{asset}',17,3);moveProp('{asset}',18,3,17,3)"),
            0,
        )
        .unwrap();
        assert!(!g.mood.fire && g.world.fire.hot.is_empty());
    }
}

#[test]
fn a_blocked_muzzle_keeps_the_receiver_across_the_gap_before_stepping() {
    let mut g = twins();
    g.camera.p = glam::vec2(18., 3.6);
    g.camera.yaw = 0.;
    g.camera.pitch = 0.;
    g.cut_camera();
    g.rule(
        r#"wield("Spark",[rod("gold",[[0,0,0],[0,0,-.9]],.05)],
            "launch({},'announce(hit.aimedProp.name);igniteSurface(hit)')",{length:.9})"#,
        0,
    )
    .unwrap();
    g.use_equipment();
    g.rule("removeProp('wall',18,3);moveProp('wall',18,6,18,3)", 0)
        .unwrap();
    g.step_flight();
    assert_eq!(g.mood.news, "wall", "{}", g.speech);
    assert!(!g.mood.fire && g.world.fire.hot.is_empty());
}

#[test]
fn moving_a_clear_control_keeps_its_struck_glass_face() {
    let mut g = game();
    g.rule(
        r#"const p=craft("Pane",18,3,[box("glass",[0,.8,0],[.5,1.6,.2])]);
        interact(p,{label:"Warm", onHit:"announce(hit.action);igniteSurface(hit)"});
        launch({from:[18,1.2,4.2],to:[18,1.2,3],speed:60,gravity:0},
            "moveProp('Pane',18,3,17,3)")"#,
        0,
    )
    .unwrap();
    for _ in 0..4 {
        g.step_flight();
    }
    assert_eq!(g.mood.news, "projectile", "{}", g.speech);
    assert!(
        g.world
            .fire
            .origin
            .is_some_and(|p| (p.x - 17.).abs() < 0.001),
        "got {:?}",
        g.world.fire.hot
    );
}
