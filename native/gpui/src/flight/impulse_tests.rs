use super::*;
use crate::data::bearing;
use glam::{Vec2, vec2};

fn room() -> Game {
    let mut g = Game::new(1737324).unwrap();
    g.start();
    g.automatic = false;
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
fn tool(g: &mut Game, action: &str) {
    g.rule(
        &format!(r#"wield("Bellows",[rod("gold",[[0,0,0],[0,0,-0.42]],0.03)],"{action}")"#),
        0,
    )
    .unwrap();
    g.press_trigger();
    g.release_trigger();
}

#[test]
fn click_pulls_a_real_seat_then_undo_restores_both_boxes() {
    let mut g = room();
    let seat = |g: &Game| g.hotel.fixtures.get("chair.19").unwrap().clone();
    let old = seat(&g);
    point(&mut g, vec2(9.54, -4.85), old.pos + Vec3::Y * 0.68);
    let hit = g.sightline(12.);
    assert_eq!(
        hit.brief(&g, 0)["aimedFixture"],
        "chair.19",
        "{hit:?} {:?}",
        old.pos
    );
    let pressure = g.r.tension;
    tool(&mut g, "impulse(hit,-1.65,0.8)");
    assert!((1..=7).contains(&(g.r.tension - pressure)));
    assert!(seat(&g).patch.fall.is_some(), "{}", g.speech);
    assert_eq!(old.pos, seat(&g).pos);
    tick(&mut g, 6);
    let mid = seat(&g).pos;
    tick(&mut g, 28);
    let end = seat(&g);
    assert!(mid.x > old.pos.x + 0.04 && mid.x < end.pos.x);
    assert!(
        end.pos.x > old.pos.x + 0.35 && end.transform.y_axis.y > 0.99,
        "{:?} {:?}",
        old.pos,
        end.pos
    );
    assert_eq!(g.world.flight.serial, 0);
    for j in old.solids.clone() {
        assert_eq!(g.nav.solids[j].center, g.hotel.solids[j].center);
        assert!(g.nav.solids[j].center.x > old.pos.x);
    }
    g.replay_edit(false, false).unwrap();
    assert_eq!(g.r.tension, pressure);
    assert_eq!(seat(&g).pos, old.pos);
    assert!(seat(&g).patch.fall.is_none());
    g.replay_edit(true, false).unwrap();
    assert_eq!(seat(&g).pos, end.pos);
    assert_eq!(g.world.flight.serial, 0);
}

#[test]
fn a_late_orb_pushes_the_live_box_without_replaying_the_launch() {
    let mut g = room();
    g.rule("create('gift',18,2)", 0).unwrap();
    tick(&mut g, 90);
    let pos = |g: &Game| g.world.bodies.last().unwrap().pose.w_axis.truncate();
    let before = pos(&g);
    point(&mut g, vec2(18., 5.), before);
    assert!(matches!(g.sightline(8.).contact, Hit::Body(_)));
    tool(
        &mut g,
        "launch({speed:8,gravity:0,trail:'orb'},'impulse(hit,1.6,0.6)')",
    );
    tick(&mut g, 6);
    assert!(pos(&g).distance(before) < 0.01);
    g.rule("unequip()", 0).unwrap();
    tick(&mut g, 34);
    assert!(
        pos(&g).z < before.z - 0.28,
        "{before:?} {:?} {}",
        pos(&g),
        g.speech
    );
    assert!(g.replay_edit(false, false).is_err());
    assert_eq!(g.world.flight.serial, 0);
}

#[test]
fn cover_blocks_nonlethal_force_and_a_clear_path_allows_a_recovery_step() {
    let mut g = room();
    g.rule("create('wall',18,3)", 0).unwrap();
    let pos = vec2(18., 1.82);
    g.people[8].pos = pos;
    g.people[8].direct(vec![], "Waiting", 100.);
    let rule = "impulse({x:18,y:1.2,z:3.21},2.2,3,[1,0,0])";
    let _ = g.rule(rule, 0);
    assert!(g.people[8].reaction.is_none());
    assert_eq!(g.world.flight.serial, 0);
    assert!(g.mood.breaches.is_empty());
    g.rule("removeProp('wall',18,3)", 0).unwrap();
    g.rule(rule, 0).unwrap();
    assert!(g.people[8].reaction.is_some());
    tick(&mut g, 7);
    assert!(g.people[8].reaction.unwrap().recoil > 0.2);
    tick(&mut g, 25);
    assert!(g.people[8].pos.x > pos.x + 0.15, "{:?}", g.people[8].pos);
    assert!(g.alive(8) && g.people[8].strike.is_none() && g.people[8].collapse == 0.);
}

#[test]
fn malformed_impulses_reject_the_whole_edit_including_an_earlier_push() {
    let mut g = room();
    g.rule("create('gift',18,2)", 0).unwrap();
    tick(&mut g, 100);
    let before = g.world.bodies.last().unwrap().pose;
    let mark = g.history.mark();
    for bad in [
        "impulse(p,0,1,[1,0,0])",
        "impulse(p,-4,1,[1,0,0])",
        "impulse(p,1,0,[1,0,0])",
        "impulse(p,1,7,[1,0,0])",
        "impulse(p,1,1,[0,0,0])",
        "impulse(p,1,1,[0,1e20,0])",
        "impulse(p,1,1,{x:NaN,y:0,z:0})",
        "impulse(p,1,1,[1,0])",
        "impulse({...p,z:500},1,1,[0,1,0])",
        "impulse({...p,normal:[0,2,0]},1,1,[1,0,0])",
        "edits[0].push.extra=true",
    ] {
        let mixed =
            format!("w.dark=true; const p={{x:18,y:0.25,z:2.29}};impulse(p,1,1,[0,0,1]);{bad}");
        assert!(g.rule(&mixed, 0).is_err(), "{bad}");
        assert!(!g.mood.dark);
        assert_eq!(mark, g.history.mark());
    }
    tick(&mut g, 15);
    assert!(
        g.world
            .bodies
            .last()
            .unwrap()
            .pose
            .abs_diff_eq(before, 0.002)
    );
    g.rule("impulse({x:18,y:0.25,z:2.29},1,1,[0,0,1])", 0)
        .unwrap();
    tick(&mut g, 15);
    assert!(g.world.bodies.last().unwrap().pose.w_axis.z > before.w_axis.z + 0.15);
}

#[test]
fn a_created_rotated_chair_slides_in_world_space_and_can_be_restored() {
    let mut g = room();
    g.rule(
        "create('chair',18,2);styleProp('chair',18,2,{yaw:90,color:0xee1234})",
        0,
    )
    .unwrap();
    let id = g.mood.props.len() - 1;
    let x = |g: &Game| {
        g.hotel
            .surface_frame(crate::hotel::SurfaceOwner::Prop(id))
            .unwrap()
            .w_axis
            .x
    };
    g.rule("impulse({x:18,y:0.6,z:2},1.7,0.6,[1,0,0])", 0)
        .unwrap();
    tick(&mut g, 7);
    let mid = x(&g);
    assert!(mid > 18.05);
    g.rebuild();
    assert_eq!(mid, x(&g));
    tick(&mut g, 30);
    let end = x(&g);
    assert!(end > mid);
    assert!(g.rule("w.props.at(-1).finish.fall.skid=[6,2]", 0).is_err());
    g.replay_edit(false, false).unwrap();
    assert_eq!(x(&g), 18.);
    g.replay_edit(true, false).unwrap();
    assert_eq!(x(&g), end);
    g.rule("moveProp('chair',18,2,17,2)", 0).unwrap();
    assert_eq!(x(&g), 17.);
    assert_eq!(g.mood.props[id].finish.color, Some(0xee1234));
}

#[test]
fn a_moving_design_takes_only_the_along_track_component_then_resumes_its_pace() {
    let mut g = room();
    g.rule(
        r#"animate("Trolley",box("wood",[0,1,0],[0.45,0.6,0.45]),
        [[18,0,3],[18,0,-5]],{speed:0.5,ground:false,face:false})"#,
        0,
    )
    .unwrap();
    point(&mut g, vec2(18., 5.), vec3(18., 1., 3.));
    let Hit::Surface(crate::contact::Surface::Vehicle(anchor)) = g.sightline(4.).contact else {
        panic!("missing trolley")
    };
    let pos = |g: &Game| g.fleet.surface_at(&anchor).unwrap().0;
    let start = pos(&g);
    tool(&mut g, "impulse(hit,1.5,0.5,[0.6,0,-0.8])");
    tick(&mut g, 30);
    let mid = pos(&g);
    assert!(
        mid.z < start.z - 0.55 && (mid.x - start.x).abs() < 0.001,
        "{start:?} {mid:?} {}",
        g.speech
    );
    tick(&mut g, 75);
    let later = pos(&g);
    tick(&mut g, 30);
    assert!((later.z - pos(&g).z - 0.25).abs() < 0.01);
}

#[test]
fn contact_radius_and_falloff_are_measured_from_the_hit_not_the_clearance_bias() {
    let mut g = room();
    g.rule("for(let x of [16,17,18,19])create('gift',x,2)", 0)
        .unwrap();
    tick(&mut g, 105);
    let positions = |g: &Game| {
        g.world
            .bodies
            .iter()
            .rev()
            .take(4)
            .map(|b| b.pose.w_axis.truncate())
            .collect::<Vec<_>>()
    };
    let before = positions(&g);
    g.rule(
        "impulse({x:16,y:0.25,z:2.55,normal:[1,0,0]},2,2.25,[0,0,1])",
        0,
    )
    .unwrap();
    tick(&mut g, 8);
    let after = positions(&g);
    let dz = |i: usize| after[i].z - before[i].z;
    assert!(
        dz(3) > dz(2) && dz(2) > dz(1) && dz(1) > 0.001 && dz(0).abs() < 0.001,
        "{before:?} {after:?}"
    );
    // The nearest point of the last gift is 12 cm away. Offsetting
    // the ray origin by 3.6 cm must not extend the 10 cm radius.
    assert!(
        g.rule(
            "impulse({x:18.57,y:0.25,z:2,normal:[1,0,0]},2,0.1,[0,0,1])",
            0
        )
        .is_err()
    );
    tick(&mut g, 8);
    assert!((positions(&g)[0] - after[0]).length() < 0.0001);
}

#[test]
fn an_invalid_impact_cannot_half_apply_or_charge_for_a_push() {
    let mut g = room();
    g.rule("create('gift',18,2)", 0).unwrap();
    tick(&mut g, 100);
    let before = g.world.bodies.last().unwrap().pose;
    let pressure = g.r.tension;
    g.rule(
        r#"launch({from:{x:18,y:0.24,z:4},to:{x:18,y:0.24,z:2},gravity:0},
        "w.dark=true;impulse(hit);impulse(hit,12)")"#,
        0,
    )
    .unwrap();
    tick(&mut g, 25);
    assert!(!g.mood.dark);
    assert_eq!(g.r.tension, pressure);
    assert!(
        g.world
            .bodies
            .last()
            .unwrap()
            .pose
            .abs_diff_eq(before, 0.002)
    );
    assert!(g.speech.contains("impulse"), "{}", g.speech);
}

#[test]
fn a_mixed_action_charges_once_and_undo_leaves_momentum_and_its_witnesses_alone() {
    let mut g = room();
    g.rule("create('gift',18,2)", 0).unwrap();
    tick(&mut g, 100);
    let pos = |g: &Game| g.world.bodies.last().unwrap().pose.w_axis.truncate();
    let start = pos(&g);
    g.people[8].pos = vec2(16., 2.9);
    let before = g.r.tension;
    g.rule(
        "timeScale(.5);impulse({x:18,y:0.24,z:2.29},1.2,0.55,[0,0,-1])",
        0,
    )
    .unwrap();
    let paid = g.r.tension;
    assert!((1..=7).contains(&(paid - before)), "{paid} {before}");
    assert_eq!(g.mood.time_scale, 0.5);
    g.replay_edit(false, false).unwrap();
    assert_eq!(g.mood.time_scale, 1.);
    assert_eq!(g.r.tension, paid);
    tick(&mut g, 115);
    let end = pos(&g);
    assert!(end.z < start.z - 0.25);
    g.replay_edit(true, false).unwrap();
    tick(&mut g, 40);
    assert!(end.distance(pos(&g)) < 0.002);
    assert_eq!(g.world.flight.serial, 0);
}

#[test]
fn a_moving_body_shields_the_next_until_it_moves_aside() {
    let mut g = room();
    g.rule("create('gift',18,2);create('gift',18,3.2)", 0)
        .unwrap();
    tick(&mut g, 100);
    let pos = |g: &Game, i: usize| {
        g.world.bodies[g.world.bodies.len() - 1 - i]
            .pose
            .w_axis
            .truncate()
    };
    let near = pos(&g, 0);
    let far = pos(&g, 1);
    let rule = "impulse({x:18,y:0.25,z:3.6},2,3,[1,0,0])";
    g.rule(rule, 0).unwrap();
    tick(&mut g, 75);
    assert!(pos(&g, 0).x > near.x + 0.6);
    assert!(pos(&g, 1).distance(far) < 0.001);
    g.rule(rule, 0).unwrap();
    tick(&mut g, 12);
    assert!(pos(&g, 1).x > far.x + 0.06);
}

#[test]
fn directed_force_releases_a_stand_and_moves_the_fallen_frame() {
    let mut g = room();
    g.rule("create('candelabra',18,2)", 0).unwrap();
    let pivot = vec2(18., 2.);
    let pos = |g: &Game| g.world.stands.last().unwrap().pose.w_axis.truncate();
    assert!(!g.nav.player(pivot, 0.));
    g.rule("impulse({x:18,y:0.93,z:2},1,0.5,[1,0,0])", 0)
        .unwrap();
    assert!(g.nav.player(pivot, 0.));
    tick(&mut g, 140);
    let s = g.world.stands.last().unwrap();
    assert!(
        !s.upright && s.pose.y_axis.x > 0.5 && s.pieces.len() == 5,
        "{:?}",
        s.pose
    );
    let at = pos(&g);
    g.rule(
        &format!(
            "impulse({{x:{},y:{},z:{}}},1.25,0.6,[0,0,-1])",
            at.x, at.y, at.z
        ),
        0,
    )
    .unwrap();
    tick(&mut g, 15);
    assert!(pos(&g).z < at.z - 0.02, "{at:?} {:?}", pos(&g));
}

#[test]
fn invalid_queued_or_detached_push_rejects_the_setup_before_commit() {
    let mut g = room();
    let mark = g.history.mark();
    for bad in [
        "w.dark=true;inSeconds(1,'impulse({x:18,y:0.24,z:2.29},0,1,[1,0,0])')",
        "w.dark=true;mobius();impulse({x:18,y:0.24,z:2.29},1,1,[1,0,0])",
        "w.dark=true;mobius();inSeconds(1,'impulse({x:18,y:0.24,z:2.29},1,1,[1,0,0])')",
    ] {
        assert!(g.rule(bad, 0).is_err(), "{bad}");
        assert!(!g.mood.dark && g.excursion.is_none());
        assert_eq!(g.history.mark(), mark);
    }
}

#[test]
fn a_pull_to_the_departure_stop_does_not_complete_a_delivery() {
    let mut g = room();
    g.rule(
        r#"animate('Parcel',box('wood',[0,1,0],[.45,.6,.45]),[[18,0,3],[18,0,1]],
        {start:.20,speed:.5,ground:false,face:false});onArrival('Parcel','w.dark=true')"#,
        0,
    )
    .unwrap();
    point(&mut g, vec2(18., 5.), vec3(18., 1., 2.8));
    tool(&mut g, "impulse(hit,-1.8,.6)");
    tick(&mut g, 25);
    assert!(!g.mood.dark && !g.queue.is_empty(), "{}", g.speech);
    tick(&mut g, 250);
    assert!(g.mood.dark && g.queue.is_empty());
}

#[test]
fn a_click_on_a_guest_moves_them_toward_the_tool_but_cannot_cross_a_barrier() {
    let mut g = room();
    let p = vec2(18., 2.);
    g.people[8].pos = p;
    g.people[8].direct(vec![], "Waiting", 60.);
    point(&mut g, vec2(18., 5.), xz(p, 1.25));
    assert!(matches!(g.sightline(7.).contact, Hit::Guest(8)));
    tool(&mut g, "impulse(hit,hit.uses?2:-2,hit.uses?2:.45)");
    tick(&mut g, 35);
    let q = g.people[8].pos;
    assert!(q.y > p.y + 0.25 && (q.x - p.x).abs() < 0.03, "{p:?} {q:?}");
    assert!(g.alive(8) && !g.people[8].burning() && g.people[8].strike.is_none());
    tick(&mut g, 65);
    assert!(g.people[8].reaction.is_none());
    let paid = g.r.tension;
    g.nav.solids.push(crate::navigation::Solid::new(
        xz(q, 1.) + Vec3::Z * 0.6,
        vec3(3., 2., 0.14),
    ));
    assert!(matches!(
        g.sightline(7.).contact,
        Hit::Surface(crate::contact::Surface::Barrier)
    ));
    g.press_trigger();
    g.release_trigger();
    assert_eq!(g.equipment.activations, 2);
    assert!(g.people[8].reaction.is_none(), "{}", g.speech);
    assert_eq!(g.r.tension, paid);
}

#[test]
fn a_narrow_hit_on_an_attached_taper_releases_the_stand() {
    let mut g = room();
    g.rule("create('candelabra',18,2)", 0).unwrap();
    let [x, y, z, h] = dream_scenery::wick(2).unwrap();
    point(
        &mut g,
        vec2(18. + x, 4.),
        vec3(18. + x, y - h * 0.18, 2. + z),
    );
    let sight = g.sightline(5.);
    assert!(matches!(sight.contact, Hit::Body(_)), "{sight:?}");
    tool(&mut g, "impulse(hit,1.6,.1)");
    assert!(
        !g.world.stands.last().unwrap().upright,
        "{sight:?} {}",
        g.speech
    );
}

#[test]
fn the_stand_shields_a_guest_through_its_stem_only() {
    for (x, covered) in [(18., true), (18.17, false)] {
        let mut g = room();
        g.rule("create('candelabra',18,3)", 0).unwrap();
        g.people[8].pos = vec2(x, 2.);
        g.people[8].direct(vec![], "Waiting", 60.);
        // Both rays cross the navigation box. Only one touches the metal.
        let from = vec3(x, 0.45, 3.6);
        assert!(crate::dynamics::Stand::solid(vec2(18., 3.)).crosses(from, from - Vec3::Z * 1.4));
        assert_eq!(
            g.world.surface_hit(from, Vec3::NEG_Z, 1.4).is_some(),
            covered
        );
        g.rule(
            &format!("impulse({{x:{x},y:0.45,z:3.6}},1.9,2.5,[1,0,0])"),
            0,
        )
        .unwrap();
        assert!(!g.world.stands.last().unwrap().upright);
        assert_eq!(g.people[8].reaction.is_none(), covered, "x={x}");
    }
}

#[test]
fn a_high_gust_tips_while_a_floor_level_push_slides() {
    for (y, force, tips) in [(0.91, 2.65, true), (0.2, 2.65, false), (0.91, 0.7, false)] {
        let mut g = room();
        g.rule("create('chair',18,2)", 0).unwrap();
        let id = g.mood.props.len() - 1;
        let line = g
            .rule(
                &format!("impulse({{x:18,y:{y},z:1.77}},{force},1.2,[0,0,1])"),
                0,
            )
            .unwrap();
        assert!(
            line.contains(if tips { "tips over" } else { "slides" }),
            "{line}"
        );
        tick(&mut g, 52);
        let slot = crate::hotel::SurfaceOwner::Prop(id);
        let transform = g.hotel.surface_frame(slot).unwrap();
        assert_eq!(transform.y_axis.y.abs() < 1e-3, tips, "{line}");
        assert_eq!(g.world.flight.serial, 0);
    }
}
