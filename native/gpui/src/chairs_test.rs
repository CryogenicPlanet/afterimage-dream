use super::*;
use crate::game::Game;
use glam::Vec3Swizzles;

fn game() -> Game {
    let mut g = Game::new(1737324).unwrap();
    g.start();
    g
}
const HIT: &str = "blast({x:7.68,y:1.06,z:-4.85},2.2,1)";
fn seat(g: &Game) -> &crate::scenery_edit::Fixture {
    g.hotel.fixtures.get("chair.19").unwrap()
}
fn count(g: &Game) -> usize {
    g.hotel
        .room
        .opaque
        .iter()
        .filter(|(k, _)| matches!(k, Shape::Recipe("chair", ..)))
        .map(|(_, rows)| rows.len())
        .sum()
}
fn tick(g: &mut Game, n: usize) {
    for _ in 0..n {
        g.tick();
    }
}

#[test]
fn real_chair_mesh_anchor_and_two_boxes_roll_together() {
    let mut g = game();
    let was = seat(&g).clone();
    assert_eq!(count(&g), 32);
    assert!(!g.nav.player(was.pos.xz(), 0.));
    let old = g
        .hotel
        .surface_hit(was.pos + Vec3::Y * 0.65, -Vec3::Y, 0.3)
        .unwrap();
    g.rule(HIT, 0).unwrap();
    for i in 1..=30 {
        g.tick();
        let f = seat(&g);
        assert_eq!(count(&g), 32);
        assert_eq!(f.solids.len(), 2);
        let frame = g.hotel.surface_frame(old.owner).unwrap();
        let p = frame.transform_point3(old.local);
        let up = frame.y_axis.truncate().normalize();
        let hit = g.hotel.surface_hit(p + up * 0.1, -up, 0.14).unwrap();
        assert_eq!(hit.owner, old.owner);
        assert!(hit.point.distance(p) < 0.001, "stale mesh at tick {i}");
        for j in f.solids.clone() {
            let solid = g.hotel.solids[j];
            assert_eq!(solid.center, g.nav.solids[j].center);
            assert_eq!(solid.size, g.nav.solids[j].size);
            assert!(!g.nav.player(solid.center.xz(), 0.));
            assert!(solid.center.y - solid.size.y * 0.5 >= -1e-5);
        }
        if i == 10 {
            assert!((0.1..0.98).contains(&up.y));
            let pose = f.transform;
            g.rebuild();
            assert_eq!(pose, seat(&g).transform);
        }
    }
    assert!(seat(&g).transform.y_axis.y.abs() < 0.01);
    assert!(g.nav.player(was.pos.xz(), 0.));
    assert!(
        g.hotel
            .surface_hit(was.pos + Vec3::Y * 0.65, -Vec3::Y, 0.3)
            .is_none()
    );
    let after = seat(&g).transform;
    g.rule("w.gravity=.6", 0).unwrap();
    assert_eq!(after, seat(&g).transform);
    g.replay_edit(false, true).unwrap();
    g.replay_edit(false, true).unwrap();
    assert_eq!(seat(&g).transform, was.transform);
    assert!(!g.nav.player(was.pos.xz(), 0.));
    g.replay_edit(true, false).unwrap();
    assert_eq!(after, seat(&g).transform);
    assert_eq!(g.world.flight.serial, 1);
    g.rule("restoreFixture('chair')", 0).unwrap();
    assert_eq!(seat(&g).transform, was.transform);
}

#[test]
fn fresh_blast_can_be_undone_without_a_tick() {
    let mut g = game();
    g.rule(HIT, 0).unwrap();
    assert!(seat(&g).patch.fall.is_some());
    g.replay_edit(false, false).unwrap();
    tick(&mut g, 35);
    assert!(seat(&g).patch.fall.is_none());
    assert_eq!(seat(&g).transform, Mat4::IDENTITY);
}

#[test]
fn a_blast_on_a_laid_table_reaches_the_chairs_past_its_flowers() {
    let mut g = game();
    // Whoever is at dinner holds a chair down.
    for p in &mut g.people {
        (p.pos, p.seated) = (vec2(2., 2.), 0.);
    }
    g.rule("blast({x:6.4,y:1.1,z:-4.9},3,1.5)", 0).unwrap();
    let thrown = (g.mood.fixes.iter())
        .filter(|(id, f)| id.starts_with("chair.") && f.fall.is_some())
        .count();
    assert!(thrown > 4, "{thrown} chairs moved");
}

#[test]
fn hidden_seats_obstructions_and_occupied_places() {
    let mut g = game();
    g.rule("alter('chair.19',{hidden:true})", 0).unwrap();
    g.rule(HIT, 0).unwrap();
    assert_eq!(count(&g), 31);
    assert!(seat(&g).solids.is_empty() && seat(&g).patch.fall.is_none());
    g.rule("restoreFixture('chair')", 0).unwrap();
    let p = seat(&g).pos.xz();
    g.people[8].pos = p;
    g.people[8].seated = 1.;
    g.rule("blast({x:7.68,y:1.06,z:-4.85},2.2,.24)", 0).unwrap();
    assert!(seat(&g).patch.fall.is_none());
    assert_eq!(g.people[8].seated, 1.);
    g.people[8].pos = vec2(2., 2.);
    g.camera.p = p + Vec2::X * 0.56;
    assert!(g.nav.player(g.camera.p, 0.));
    g.rule(HIT, 0).unwrap();
    assert!(seat(&g).patch.fall.is_none());
    tick(&mut g, 30);
    assert!(g.nav.player(g.camera.p, 0.));
}

#[test]
fn pressure_respects_cover_on_a_relocated_fixture() {
    let mut g = game();
    g.rule(
        "alter('chair.19',{x:18,z:2.52,yaw:90,scale:.9,color:0xcd2233});create('wall',18,3)",
        0,
    )
    .unwrap();
    g.rule("blast({x:18,y:.96,z:5.3},4,.8)", 0).unwrap();
    assert!(seat(&g).patch.fall.is_none());
    assert!(!g.world.flight.bursts[0].fractured);
    g.rule("removeProp('wall',18,3);blast({x:18,y:.96,z:5.3},4,1.5)", 0)
        .unwrap();
    assert!(seat(&g).patch.fall.is_some());
    tick(&mut g, 40);
    assert!(seat(&g).pos.z < 2.34);
    assert_eq!(seat(&g).patch.color, Some(0xcd2233));
    let stored = serde_json::to_vec(&g.mood).unwrap();
    let mut restored = serde_json::from_slice::<Mood>(&stored).unwrap();
    restored.origin = g.mood.origin;
    assert_eq!(restored, g.mood);
    assert!(g.rule("w.fixes['chair.19'].fall.skid=[30,0]", 0).is_err());
}

#[test]
fn falling_seat_resumes_in_the_same_layer_only() {
    let mut g = game();
    g.enable_frame();
    g.rule(HIT, 0).unwrap();
    tick(&mut g, 8);
    let pose = seat(&g).transform;
    g.camera.p = g.people[0].pos + vec2(0., 2.3);
    g.camera.yaw = 0.;
    g.camera.pitch = -0.1;
    g.enter_dream().unwrap();
    tick(&mut g, 36);
    assert!(g.mood.fixes.is_empty());
    g.wake().unwrap();
    assert_eq!(seat(&g).transform, pose);
    tick(&mut g, 22);
    assert!(seat(&g).transform.y_axis.y.abs() < 0.01);
}

#[test]
fn real_jet_impact_changes_physical_support() {
    let mut g = game();
    g.rule(r#"launch({from:{x:7.59,y:3.32,z:-4.85},to:{x:7.59,y:.73,z:-4.85},trail:"jet",speed:9,gravity:0},"blast(hit,2.2,1)")"#,0).unwrap();
    tick(&mut g, 8);
    assert_eq!(g.world.flight.serial, 0);
    assert!(seat(&g).patch.fall.is_none());
    tick(&mut g, 46);
    assert_eq!(g.world.flight.serial, 1);
    assert!(seat(&g).transform.y_axis.y.abs() < 0.01);
    g.rule("create('gift',8.8,-4.85)", 0).unwrap();
    tick(&mut g, 105);
    let gift = g.world.bodies.last().unwrap().pose.w_axis.truncate();
    assert!((0.72..0.90).contains(&gift.y), "gift fell through {gift:?}");
}

#[test]
fn a_later_pulse_can_move_a_settled_chair() {
    let mut g = game();
    g.rule(HIT, 0).unwrap();
    tick(&mut g, 34);
    let last = seat(&g).pos;
    g.rule("blast({x:8.79,y:.4,z:-5.45},1.6,.9)", 0).unwrap();
    tick(&mut g, 40);
    assert!(seat(&g).pos.z > last.z + 0.075);
    assert!(seat(&g).transform.y_axis.y.abs() < 0.01);
    g.replay_edit(false, true).unwrap();
    assert_eq!(seat(&g).pos, last);
}

#[test]
fn somebody_steps_into_the_sweep_after_impact() {
    let mut g = game();
    g.rule(HIT, 0).unwrap();
    tick(&mut g, 2);
    let p = g.camera.p;
    g.camera.p = vec2(8.98, -4.85);
    assert!(g.nav.player(g.camera.p, 0.));
    tick(&mut g, 29);
    assert!(g.nav.player(g.camera.p, 0.));
    let pose = seat(&g).transform;
    g.rebuild();
    assert!(seat(&g).transform.abs_diff_eq(pose, 0.0001));
    g.camera.p = p;
    tick(&mut g, 33);
    assert!(seat(&g).transform.y_axis.y.abs() < 0.01);
}

#[test]
fn a_glancing_jet_hit_deflects_along_the_table() {
    let mut g = game();
    let was = seat(&g).pos;
    g.rule(r#"launch({from:{x:9.45,y:1.13,z:-4.68},to:{x:8.2,y:.73,z:-4.88},trail:"jet",speed:9,gravity:0},"blast(hit,2.2,1)")"#, 0).unwrap();
    tick(&mut g, 37);
    assert_eq!(g.world.flight.serial, 1);
    assert!((seat(&g).pos.x - was.x).abs() < 0.001);
    assert!(seat(&g).pos.z > was.z + 0.065);
}

#[test]
fn reflected_seats_match_their_lower_draws_and_collisions() {
    let mut g = game();
    g.rule("mezzanine(true)", 0).unwrap();
    assert!(g.hotel.fixtures.get("chair.1").unwrap().solids.is_empty());
    let was = seat(&g).pos.xz();
    let upper = crate::mezzanine::HEIGHT - 1.80;
    assert!(!g.nav.player(was, upper));
    g.rule("blast({x:7.68,y:10.74,z:-4.85},2.2,1)", 0).unwrap();
    for i in 0..32 {
        if i == 7 {
            g.rebuild();
        }
        g.tick();
        assert_eq!(count(&g), 48);
        let reflected = crate::mezzanine::reflect();
        let rows = &g.hotel.room.opaque[&Shape::Recipe("chair", 2, 1_f32.to_bits(), false)];
        for j in 0..8 {
            assert_eq!(reflected * rows[j].transform, rows[j + 8].transform);
        }
        for j in seat(&g).solids.clone() {
            let b = g.hotel.solids[j];
            let p = reflected.transform_point3(b.center);
            assert!(
                g.nav
                    .solids
                    .iter()
                    .any(|s| s.center.distance(p) < 0.001 && s.size == b.size)
            );
        }
    }
    assert!(g.nav.player(was, upper));
}

#[test]
fn one_undo_restores_both_a_breached_wall_and_the_chair_behind_it() {
    let mut g = game();
    g.rule(
        "alter('chair.19',{x:18,z:2.02,yaw:90});create('wall',18,3)",
        0,
    )
    .unwrap();
    let before = seat(&g).transform;
    g.rule("blast({x:18,y:.8,z:3.23},2.2,1.2)", 0).unwrap();
    assert!(g.world.flight.bursts.last().unwrap().fractured);
    tick(&mut g, 38);
    let after = seat(&g).transform;
    assert!(after.y_axis.y.abs() < 0.01);
    g.replay_edit(false, true).unwrap();
    assert_eq!(seat(&g).transform, before);
    assert!(g.mood.props.last().unwrap().breaches.is_empty());
    g.replay_edit(true, false).unwrap();
    assert_eq!(seat(&g).transform, after);
    assert!(!g.mood.props.last().unwrap().breaches.is_empty());
    assert_eq!(g.world.flight.serial, 1);
}
