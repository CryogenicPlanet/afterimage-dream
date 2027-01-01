//! Through the actual game loop. Pure geometric checks live with each surface.
use super::*;

#[test]
fn strata_walks_all_three_floors_and_survives_live_edits() {
    let mut g = scene(613998);
    let body = g.camera.p;
    assert!(g.rule("strata({width:3})", 0).is_err());
    assert!(g.excursion.is_none());
    edit(&mut g, "strata({},false)");
    assert!(g.excursion.is_none());
    edit(&mut g, "roam('strata');onLap(1,'timeScale(.5)')");
    let s = g.mood.environment.strata.unwrap();
    g.input.sprint = true;
    for (n, up) in [glam::Vec3::Y, glam::Vec3::Z, glam::Vec3::X]
        .into_iter()
        .enumerate()
    {
        g.input.forward = 1.;
        for _ in 0..360 {
            if -g.excursion.as_ref().unwrap().camera.p.y >= s.lap() * n as f32 / 3. {
                break;
            }
            g.tick();
        }
        g.input.forward = 0.;
        advance(&mut g, 0.35);
        let e = g.excursion.as_ref().unwrap();
        assert!(e.on_strata());
        assert!(s.frame(e.camera.p, 0.).y_axis.truncate().distance(up) < 0.001);
        let start = g.viewpoint();
        g.jump();
        advance(&mut g, 0.25);
        let high = g.viewpoint();
        let moved = xz(high.p, high.eye) - xz(start.p, start.eye);
        assert!(moved.dot(up) > 0.45, "{n}: {moved:?}");
        advance(&mut g, 0.58);
        assert_eq!(g.excursion.as_ref().unwrap().feet, 0.);
    }
    g.input.forward = 1.;
    for _ in 0..360 {
        g.tick();
        if g.mood.time_scale < 1. {
            break;
        }
    }
    assert_eq!(g.excursion.as_ref().unwrap().circuits(), 1);
    assert_eq!(g.mood.time_scale, 0.5);
    let before = g.excursion.as_ref().unwrap().camera.p.y / s.lap();
    edit(&mut g, "strata({radius:11,width:5,yaw:37,snow:0},false)");
    let after = g.excursion.as_ref().unwrap().camera.p.y / g.mood.environment.strata.unwrap().lap();
    assert!((before - after).abs() < 0.00001);
    edit(&mut g, "clearStrata()");
    assert!(g.excursion.is_none());
    assert_eq!(g.camera.p, body);
}

fn quiet() -> Game {
    let mut g = scene(613998);
    g.set.present.fill(false);
    g
}

#[test]
fn directional_door_transports_the_whole_stride_and_jump_backwards_too() {
    let mut g = quiet();
    edit(&mut g, "portal([0,5,0],[-3,2,90]);onCross(2,'w.dark=true')");
    g.camera.p = vec2(0., 5.5);
    g.camera.yaw = 0.;
    g.camera.pitch = -0.12;
    g.jump();
    g.input.forward = 1.;
    for _ in 0..25 {
        g.tick();
        if g.crossings > 0 {
            break;
        }
    }
    assert_eq!(g.crossings, 1);
    assert!(!g.mood.dark);
    assert!(g.feet > 0.35 && g.feet < 0.65);
    assert!(
        g.camera.p.distance(vec2(-3., 2.)) < 0.05,
        "{:?}",
        g.camera.p
    );
    assert!((g.camera.yaw + std::f32::consts::FRAC_PI_2).abs() < 0.0001);
    assert_eq!(g.camera.pitch, -0.12);
    let a = g.camera.p;
    g.tick();
    assert!(g.camera.p.x - a.x > 0.038 && (a.y - g.camera.p.y).abs() < 0.001);
    g.input.forward = -1.;
    advance(&mut g, 0.58);
    assert_eq!(g.crossings, 2);
    assert!(g.mood.dark);
    assert!(
        g.camera.p.y > 5.74 && g.camera.p.x.abs() < 0.001,
        "{:?}",
        g.camera.p
    );
    assert!((g.camera.yaw * 0.5).sin().abs() < 0.001);
    assert!(g.body.steps() < 5);
}

#[test]
fn recursive_door_repeats_in_both_directions_and_queues_relative_to_submission() {
    let mut g = quiet();
    edit(&mut g, "portal([0,2,0],[0,7.8,180])");
    g.camera.p = vec2(0., 6.);
    let d = 5.8 * 4.;
    assert!((g.walk(Vec2::NEG_Y * d) - d).abs() < 0.001);
    assert_eq!(g.crossings, 4);
    assert!(g.camera.p.distance(vec2(0., 6.)) < 0.001);
    edit(
        &mut g,
        "onCross(2,'w.dark=true');onCross(2,'clearPortals()')",
    );
    g.tick();
    assert!(!g.mood.dark);
    for n in 1..=2 {
        g.walk(Vec2::Y * 5.8);
        advance(&mut g, 0.05);
        assert_eq!(g.mood.dark, n == 2);
        assert_eq!(g.crossings, 4 + n);
        assert!(g.camera.p.distance(vec2(0., 6.)) < 0.002);
    }
    assert!(g.mood.environment.portals.is_empty());
    g.walk(Vec2::Y * 2.);
    assert_eq!(g.crossings, 6);
    assert!(g.camera.p.y > 7.95);
    g.replay_edit(false, false).unwrap();
    g.walk(Vec2::NEG_Y);
    assert_eq!(g.crossings, 7);
}

#[test]
fn doors_are_solid_at_the_frame_and_do_not_telefrag_the_bride() {
    let mut g = quiet();
    edit(&mut g, "portal([0,2,0],[0,7.8,180],{height:2.05})");
    g.camera.p = vec2(1.09, 3.);
    g.walk(Vec2::NEG_Y * 2.);
    assert!(g.camera.p.y > 2.3);
    g.camera.p = vec2(0., 2.25);
    g.jump();
    advance(&mut g, 0.2);
    assert!(g.feet <= 0.281 && g.feet > 0.);
    g.set.present[0] = true;
    g.people[0].pos = vec2(0., 7.4);
    g.walk(Vec2::NEG_Y * 0.6);
    assert_eq!(g.crossings, 0);
    assert!(g.camera.p.y >= 2.);
    assert_eq!(g.people[0].pos, vec2(0., 7.4));
    g.set.present[0] = false;
    g.walk(Vec2::NEG_Y * 0.6);
    assert_eq!(g.crossings, 1);
    assert!(g.camera.p.y > 7.15);
}

#[test]
fn a_scheduled_door_cannot_crush_you_or_open_onto_a_wall() {
    let mut g = quiet();
    g.camera.p = vec2(1.08, 2.);
    let base = g.mood.clone();
    assert!(
        g.rule("w.dark=true;portal([0,2,0],[0,7.8,180])", 0)
            .is_err()
    );
    assert_eq!(g.mood, base);
    g.camera.p = vec2(0., 6.);
    assert!(g.rule("portal([0,2,0],[0,9,180])", 0).is_err());
    assert_eq!(g.mood, base);
    edit(
        &mut g,
        "inSeconds(1,'w.dark=true;portal([0,2,0],[0,7.8,180])')",
    );
    g.camera.p = vec2(1.08, 2.);
    advance(&mut g, 1.2);
    assert_eq!(g.mood, base);
    assert!(g.nav.player(g.camera.p, 0.));
    assert!(g.rule("onCross(0,'w.dark=true')", 0).is_err());
}

#[test]
fn ribbon_triggers_a_change_on_its_far_side_then_rejoins_the_room() {
    let mut g = scene(613998);
    let start = g.camera.p;
    edit(
        &mut g,
        "mobius();onLap(1,'timeScale(.3)');onLap(2,'returnInside()')",
    );
    let surface = g.mood.environment.mobius.unwrap();
    g.input.forward = 1.;
    g.input.sprint = true;
    for _ in 0..1300 {
        g.tick();
        if g.mood.time_scale < 1. {
            break;
        }
    }
    assert!(g.excursion.as_ref().unwrap().on_ribbon());
    assert_eq!(g.excursion.as_ref().unwrap().circuits(), 1);
    assert!((g.mood.time_scale - 0.3).abs() < 1e-4);
    let h = surface.world_camera(g.viewpoint()).eye;
    g.jump();
    advance(&mut g, 0.26);
    assert!(surface.world_camera(g.viewpoint()).eye < h - 0.36);
    for _ in 0..1300 {
        g.tick();
        if g.excursion.is_none() {
            break;
        }
    }
    assert!(g.excursion.is_none());
    assert_eq!(g.camera.p, start);
}

#[test]
fn wheel_can_reverse_while_the_clock_and_walk_continue() {
    let mut g = scene(613998);
    edit(&mut g, "waterLoop()");
    assert!(g.excursion.as_ref().unwrap().aqueduct());
    let flow = g.mood.environment.cascade.unwrap().flow;
    let start = g.viewpoint().p;
    advance(&mut g, 0.35);
    edit(&mut g, "reverseWater()");
    assert_eq!(g.mood.environment.cascade.unwrap().flow, -flow);
    assert_eq!(g.viewpoint().p, start);
    g.replay_edit(false, false).unwrap();
    assert_eq!(g.mood.environment.cascade.unwrap().flow, flow);
    g.input.forward = 1.;
    advance(&mut g, 1.);
    assert!(g.viewpoint().p.distance(start) > 0.5);
    edit(&mut g, "clearWaterLoop()");
    assert!(g.excursion.is_none());
}

#[test]
fn guests_choose_a_shortcut_then_walk_off_the_other_side() {
    let mut g = quiet();
    edit(&mut g, "portal([0,5,0],[0,-3,180])");
    g.set.present[1] = true;
    g.camera.p = vec2(-2., 4.);
    g.people[1].pos = vec2(0., 6.);
    let goal = vec2(0., -4.6);
    assert!(g.go(1, goal, "Finding a shortcut", 20.));
    let mut passed = 0;
    for _ in 0..210 {
        let before = g.people[1].pos;
        g.tick();
        if g.people[1].pos.distance(before) > 1. {
            passed += 1;
        }
    }
    assert_eq!(passed, 1, "{:?} {:?}", g.people[1].pos, g.people[1].route);
    assert_eq!(g.crossings, 0, "A guest crossed, not the player");
    assert!(g.people[1].pos.distance(goal) < 0.4);
    assert!(g.people[1].travel < 4.);
}

#[test]
fn the_dance_is_still_reachable_with_a_repeating_corridor() {
    let mut g = scene(613998);
    edit(&mut g, "portal([0,2,0],[0,7.8,180]);stage('dance')");
    for _ in 0..900 {
        g.tick();
        if g.director.live() && g.people[0].gesture == Gesture::Duet {
            assert_eq!(g.people[1].gesture, Gesture::Duet);
            return;
        }
    }
    panic!(
        "Mira {:?} {:?}. Julian {:?} {:?}. {}",
        g.people[0].pos, g.people[0].route, g.people[1].pos, g.people[1].route, g.latest
    );
}

#[test]
fn the_fifth_lift_opens_different_lobbies_in_the_same_place() {
    // Approach the lift, step around its corner and walk through the hall.
    // Use only normal movement. The chart changes in the hall but a cue
    // should fire only when you reach the room itself.
    fn walk(g: &mut Game, room: u16, goal: Vec2) {
        for _ in 0..230 {
            let e = g.excursion.as_mut().unwrap();
            let v = e.lift().unwrap();
            let mut delta = goal - e.camera.p;
            if v.room() != room {
                let along = if goal.y.abs() < 0.01 { 0 } else { 1 };
                delta[along] = -goal[along].signum() * 3.2;
            }
            if v.room() == room && delta.length() < 0.04 {
                g.input.forward = 0.;
                advance(g, 0.24);
                return;
            }
            e.camera.yaw = bearing(-delta);
            g.input.forward = (delta.length() * 0.69).min(1.);
            let steps = e.body.steps();
            let before = g.mood.time_scale;
            g.tick();
            let e = g.excursion.as_ref().unwrap();
            assert!(e.body.steps() - steps < 2);
            if before != g.mood.time_scale {
                assert!(matches!(e.lobby(), Some(211 | 511)));
            }
        }
        panic!("missed {room} at {goal:?}");
    }
    for (dir, path) in [(1., [121, 222, 212, 211]), (-1., [151, 552, 512, 511])] {
        let mut g = scene(SEED);
        let original = g.camera.p;
        assert!(g.rule("fifthLift();onRoom(601,'w.dark=true')", 0).is_err());
        assert!(g.mood.environment.lift.is_none());
        edit(
            &mut g,
            "fifthLift();onRoom(211,'timeScale(.5)');onRoom(511,'timeScale(.25)')",
        );
        g.input.sprint = true;
        let mut here = 111;
        let s = 3.2;
        let dirs = [Vec2::X * dir, Vec2::NEG_Y, Vec2::NEG_X * dir, Vec2::Y];
        let mut prev = Vec2::Y * s;
        walk(&mut g, here, prev);
        for (i, d) in dirs.into_iter().enumerate() {
            walk(&mut g, here, prev + d * s);
            walk(&mut g, here, d * s);
            prev = -d * s;
            here = path[i];
            walk(&mut g, here, prev);
            if i == 1 {
                let local = g.excursion.as_ref().unwrap().camera.p;
                edit(&mut g, "fifthLift({brass:0x94ffea},false)");
                assert_eq!(g.excursion.as_ref().unwrap().camera.p, local);
            }
        }
        assert_eq!(g.mood.time_scale, if dir > 0. { 0.5 } else { 0.25 });
        assert!(
            g.excursion
                .as_ref()
                .unwrap()
                .camera
                .p
                .distance(vec2(0., -s))
                < 0.08
        );
        edit(&mut g, "clearLift()");
        assert!(g.excursion.is_none());
        assert_eq!(g.camera.p, original);
    }
}

#[test]
fn changing_lenses_is_a_private_reversible_edit_in_the_room() {
    let mut g = scene(SEED);
    let base = g.mood.environment.lens;
    let pressure = g.r.tension;
    let rev = g.hotel.revision;
    assert!(g.quick_effect("Add chromatic aberration").unwrap().is_ok());
    let colour = g.mood.environment.lens;
    assert!(colour.prism > base.prism);
    assert_eq!(pressure, g.r.tension);
    assert_eq!(g.hotel.revision, rev);
    assert!(g.rule("lens({grain:3.1});timeScale(.35)", 0).is_err());
    assert_eq!(g.mood.time_scale, 1.);
    g.quick_effect("undo").unwrap().unwrap();
    assert_eq!(g.mood.environment.lens, base);
    g.quick_effect("redo").unwrap().unwrap();
    assert_eq!(g.mood.environment.lens, colour);
    g.quick_effect("use the clear lens").unwrap().unwrap();
    assert_eq!(g.mood.environment.lens.prism, 0.);
    g.quick_effect("reset the lens").unwrap().unwrap();
    assert_eq!(g.mood.environment.lens, base);
}

#[test]
fn anamorphic_glass_goes_on_and_off_by_name_over_any_look() {
    let mut g = scene(SEED);
    let base = g.mood.environment.lens;
    assert_eq!(base.anamorphic, None);
    assert_eq!((base.glass(false), base.glass(true)), (0., 1.));
    use crate::environment::ArtStyle::{Ink, Natural, Sodium};
    for (on, style) in [
        ("anamorphic", Natural),
        ("Anamorphic lens", Natural),
        ("use the anamorphic lens", Natural),
        ("batman look", Sodium),
        ("The Batman", Sodium),
    ] {
        g.quick_effect(on).expect(on).unwrap();
        let worn = g.mood.environment.lens;
        assert_eq!((worn.anamorphic, worn.style), (Some(1.), style), "{on}");
        g.quick_effect("undo").unwrap().unwrap();
        assert_eq!(g.mood.environment.lens, base, "{on}");
    }
    // The dream can refuse the glass a player has chosen in the menu.
    g.quick_effect("turn off anamorphic").unwrap().unwrap();
    assert_eq!(g.mood.environment.lens.glass(true), 0.);
    // Glass and art style are separate, and restoring the optics takes neither.
    edit(&mut g, "lens({style:\"ink\",prism:2});lens(\"anamorphic\")");
    edit(&mut g, "lens(\"dream\")");
    let both = g.mood.environment.lens;
    assert_eq!(both.style, Ink);
    assert_eq!(both.anamorphic, Some(1.));
    edit(&mut g, "lens(\"spherical\")");
    assert_eq!(g.mood.environment.lens.anamorphic, Some(0.));
    edit(&mut g, "lens({anamorphic:null})");
    assert_eq!(g.mood.environment.lens.anamorphic, None);
    assert!(g.rule("lens({anamorphic:4})", 0).is_err());
    for other in [
        "a glass of wine",
        "give me batman",
        "remove the glass",
        "make it rain",
    ] {
        let _ = g.quick_effect(other);
        assert_eq!(g.mood.environment.lens.anamorphic, None, "{other}");
    }
}

#[test]
fn skinned_visitors_keep_their_footing_while_the_player_climbs() {
    let mut g = scene(SEED);
    edit(&mut g, "strata({width:5,guests:18,radius:7})");
    let mut travel = false;
    let mut on_wall = false;
    let mut on_far_floor = false;
    for i in 0..200 {
        if i % 12 == 0 {
            let view = g.view();
            assert_eq!(view.visitors.len(), 18);
            for (n, v) in view.visitors.iter().enumerate() {
                let up = v.frame.y_axis.truncate();
                assert!(v.frame.determinant() > 0.995);
                if v.motion.gait > 0.52 {
                    travel |= v.motion.travel > 5.;
                    on_wall |= up.z > 0.99;
                    on_far_floor |= up.x > 0.99;
                }
                for other in &view.visitors[..n] {
                    let a = v.frame.transform_point3(glam::Vec3::Y);
                    let b = other.frame.transform_point3(glam::Vec3::Y);
                    assert!(a.distance(b) > 0.57, "visitor {n} overlap in sample {i}");
                }
            }
        }
        g.input.sprint = true;
        g.input.forward = 1.;
        for _ in 0..12 {
            g.tick()
        }
    }
    assert!(on_wall && on_far_floor && travel);
    assert!(g.excursion.as_ref().unwrap().circuits() >= 2);
    edit(&mut g, "strata({guests:0},false)");
    assert!(g.view().visitors.is_empty());
    assert!(g.rule("strata({guests:19})", 0).is_err());
}

// Use the kit collision roofs, including a train scaled to fit the 5 m opening.
fn rooftop(vehicle: &str, height: f32, guest: bool, z: f32) -> (Game, f32) {
    let mut g = quiet();
    g.camera.p = vec2(3., 4.);
    let scale = if vehicle == "train" { 0.72 } else { 1. };
    let asset = dream_scenery::generate(vehicle, g.hotel.seed).unwrap();
    let roof = asset
        .boxes
        .iter()
        .map(|b| b[1] + b[4] * 0.5)
        .fold(0., f32::max)
        * scale;
    let code = format!(
        "portal([0,5,0],[-3,2,90],{{height:{height}}});
         animate('From','{vehicle}',[0,5],{{scale:{scale},ground:false,rails:false}});
         animate('To','{vehicle}',[-3,2],{{scale:{scale},ground:false,rails:false}})"
    );
    edit(&mut g, &code);
    let p = vec2(0., z);
    assert!(g.fleet.supported(p, roof) && g.fleet.supported(vec2(-3., 2.), roof));
    if guest {
        g.set.present[1] = true;
        g.people[1].pos = p;
        g.people[1].floor = roof;
        g.people[1].direct(vec![], "Riding", 10.);
    } else {
        g.camera.p = p;
        g.camera.yaw = 0.;
        g.camera.pitch = 0.;
        g.feet = roof;
        g.camera.eye = roof + 1.63;
    }
    (g, roof)
}

#[test]
fn rooftop_guest_walks_out_of_both_faces_after_a_quarter_turn() {
    for vehicle in ["car", "train"] {
        for side in [-1., 1.] {
            let (mut g, roof) = rooftop(vehicle, 5., true, 5. + side * 0.48);
            let goal = vec2(-3. + side * 0.48, 2.);
            assert!(g.go(1, goal, "Cross", 10.));
            for _ in 0..150 {
                g.tick();
                let a = &g.people[1];
                assert!((a.floor - roof).abs() < 0.002 && g.fleet.supported(a.pos, a.floor));
            }
            assert!(
                g.people[1].pos.distance(goal) < 0.04,
                "{vehicle}, side {side}"
            );
        }
    }
}

#[test]
fn rooftop_player_can_jump_on_the_crossing_tick() {
    for vehicle in ["car", "train"] {
        let (mut g, roof) = rooftop(vehicle, 5., false, 5.005);
        g.input.forward = 1.;
        g.tick();
        assert_eq!(g.crossings, 1);
        assert!((g.feet - roof).abs() < 0.0002);
        g.jump();
        g.tick();
        assert!(g.feet > roof + 0.04);
    }
}

#[test]
fn rooftop_guest_stops_at_a_low_lintel_without_sinking() {
    for (vehicle, height) in [("car", 2.8), ("train", 2.)] {
        let (mut g, roof) = rooftop(vehicle, height, true, 5.48);
        assert!(g.go(1, vec2(-2.52, 2.), "Cross", 10.));
        for _ in 0..25 {
            g.tick();
            let a = &g.people[1];
            assert!((a.floor - roof).abs() < 0.002 && a.pos.y > 5.35);
        }
        assert!(g.people[1].pos.y < 5.4);
    }
}

#[test]
fn rooftop_guest_waits_for_an_overhead_blocker_then_falls_off_the_far_side() {
    let (mut g, roof) = rooftop("car", 4., true, 5.48);
    edit(
        &mut g,
        "eraseMotion('To');
        animate('Beam',box('metal',[0,.1,0],[1,.2,1]),[-3,2.4,2],{ground:false})",
    );
    assert!(!g.fleet.blocked(vec2(-3., 2.), 0.));
    assert!(g.fleet.blocked(vec2(-3., 2.), roof));
    assert!(g.go(1, vec2(-2.52, 2.), "Cross", 10.));
    advance(&mut g, 1.6);
    assert!((5.0..5.04).contains(&g.people[1].pos.y));
    edit(&mut g, "eraseMotion('Beam')");
    advance(&mut g, 0.6);
    let a = &g.people[1];
    assert!(a.pos.x > -3. && a.pos.y < 2.1 && a.floor < roof);
}

#[test]
fn rooftop_riders_cross_on_a_moving_car_without_a_phantom_stride() {
    for guest in [false, true] {
        let (mut g, _) = rooftop("car", 4., guest, 5.28);
        edit(&mut g, "retime('From',{route:[[0,5],[0,4]],speed:3})");
        advance(&mut g, 0.1);
        let (p, travel) = if guest {
            (g.people[1].pos, g.people[1].travel)
        } else {
            (g.camera.p, g.body.steps() as f32)
        };
        assert!(p.distance(vec2(-2.98, 2.)) < 0.003 && travel < 0.001);
        assert_eq!(g.crossings, u32::from(!guest));
    }
}

#[test]
fn rooftop_riders_prevent_lowering_the_lintel_through_them() {
    for guest in [false, true] {
        let (mut g, _) = rooftop("car", 5., guest, 5.24);
        let code = "clearPortals();portal([0,5,0],[-3,2,90],{height:2.8})";
        assert!(g.rule(code, 0).is_err());
        assert_eq!(g.mood.environment.portals[0].height, 5.);
    }
}

#[test]
fn rooftop_sight_passes_over_a_low_portal() {
    let (mut g, roof) = rooftop("train", 2.8, false, 5.7);
    g.set.present[1] = true;
    g.people[1].pos = vec2(0., 4.3);
    g.people[1].floor = roof;
    assert!(g.can_talk(1));
    assert_eq!(g.focus(), Some(1));
}

#[test]
fn portal_sight_stops_at_the_image_and_lintel() {
    let mut g = quiet();
    edit(&mut g, "portal([0,5,0],[-3,2,90])");
    g.camera.p = vec2(0., 5.7);
    g.set.present[1] = true;
    g.people[1].pos = vec2(0., 4.3);
    assert!(!g.can_talk(1));
    for d in g.mood.environment.portals[0].doors() {
        let v = d.normal() * 0.6;
        let ray = |y| g.nav.line(xz(d.p + v, y), xz(d.p - v, y));
        assert!(!ray(1.6) && !ray(d.height + 0.12) && ray(d.height + 0.55));
    }
    edit(&mut g, "clearPortals()");
    assert!(g.can_talk(1));
}

fn exit_step(step: f32, height: f32) -> Game {
    let mut g = quiet();
    let half = step * 0.5;
    let code = format!(
        "portal([0,5,0],[-3,2,90],{{height:{height}}});
         animate('Plate',box('wood',[0,{half},0],[1,{step},1]),[-3,2],{{ground:false}})"
    );
    edit(&mut g, &code);
    g.camera.p = vec2(0., 5.005);
    g.camera.yaw = 0.;
    g.input.forward = 1.;
    g
}

#[test]
fn portal_step_requires_enough_headroom() {
    for (step, crossings, feet) in [(0.2, 1, 0.2), (0.24, 0, 0.)] {
        let mut g = exit_step(step, 2.);
        g.tick();
        assert_eq!(g.crossings, crossings);
        assert!((g.feet - feet).abs() < 0.0002);
    }
}

#[test]
fn portal_jump_waits_for_the_feet_to_clear_the_step() {
    let mut g = exit_step(0.2, 2.8);
    g.jump();
    for _ in 0..6 {
        g.tick();
        assert!(g.crossings == 0 || g.feet >= 0.199);
    }
    assert!(g.crossings == 1 && g.feet > 0.28);
}

#[test]
fn portal_sprint_stops_at_the_panel_just_beyond_the_exit() {
    let mut g = quiet();
    edit(
        &mut g,
        "portal([0,5,0],[-3,2,90]);
        animate('Panel',box('wood',[0,1,0],[.06,2,1]),[-2.7,2],{ground:false})",
    );
    g.camera.p = vec2(0., 5.01);
    g.walk(Vec2::NEG_Y * 0.093);
    assert_eq!(g.crossings, 1);
    assert!(!g.fleet.blocked(g.camera.p, g.feet));
}
