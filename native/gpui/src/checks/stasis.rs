use super::*;
use crate::{
    navigation::Solid,
    wardrobe::{Pose, Wardrobe},
};
use glam::{Vec3, vec3};

fn aim(g: &mut Game, at: Vec3) {
    let eye = xz(g.camera.p, g.camera.eye);
    let d = at - eye;
    g.camera.yaw = bearing(vec2(-d.x, -d.z));
    g.camera.pitch = (d.y / d.length()).asin();
    g.cut_camera();
}

fn aisle() -> Game {
    let mut g = scene(613998);
    g.automatic = false;
    g.camera.p = vec2(0., 4.2);
    for i in 0..g.people.len() {
        g.people[i].pos = vec2(7. + 0.02 * i as f32, -3.);
    }
    g.people[1].pos = vec2(0., 0.);
    g.people[1].yaw = 0.;
    aim(&mut g, vec3(0., 1.25, 0.));
    g
}

fn pose_eq(a: &Pose, b: &Pose) {
    assert_eq!(a.body, b.body, "body matrix drifted while frozen");
    assert_eq!(a.chest, b.chest, "chest matrix drifted while frozen");
    assert_eq!(a.palms, b.palms, "palm positions drifted while frozen");
    assert_eq!(a.held, b.held, "held prop drifted while frozen");
    for (i, (ba, bb)) in a.bones.iter().zip(&b.bones).enumerate() {
        assert_eq!(ba, bb, "bone {i} drifted while frozen");
    }
}

#[test]
fn stasis_api_accepts_names_roles_guest_objects_hits_and_rejects_invalid() {
    let mut g = aisle();
    let before = g.mood.clone();

    // Invalid calls reject the whole rule atomically.
    for bad in [
        "stasis()",
        "stasis('')",
        "stasis('   ')",
        "stasis(null)",
        "stasis(123)",
        "stasis([])",
        "stasis({})",
        "stasis({who:null})",
        "stasis('Julian', 1)",
        "stasis('Julian', 'yes')",
        "stasis('Julian', null)",
        "stasis('nobody', true)",
        "stasis('Guest 99', true)",
    ] {
        assert!(g.rule(&format!("w.dark=true;{bad}"), 1).is_err(), "{bad}");
        assert_eq!(g.mood, before, "{bad}");
        assert!(g.people.iter().all(|p| !p.frozen()), "{bad}");
    }

    // Name, role, guest object, dream.guests visibility, and toggle/explicit states.
    edit(&mut g, "stasis('the groom', true)");
    assert!(g.people[1].frozen());
    assert!(g.rule("stasis('Julian', true)", 1).is_err());

    // dream.guests and guest() expose frozen state accurately.
    edit(
        &mut g,
        "if (!guest('Julian').frozen || guest('Mira').frozen) throw Error('bad frozen flag'); stasis(guest('Julian'), false);",
    );
    assert!(!g.people[1].frozen());
    assert!(g.rule("stasis('Julian', false)", 1).is_err());

    // Default 'toggle' argument works on crowd guests and guest objects from dream.guests.
    edit(&mut g, "stasis('Guest 9')");
    assert!(g.people[8].frozen());
    edit(
        &mut g,
        "const g9 = dream.guests.find(p => p.name === 'Guest 9'); if (!g9 || !g9.frozen) throw Error('missing Guest 9'); stasis(g9);",
    );
    assert!(!g.people[8].frozen());

    // Scheduled freeze/thaw runs against live state.
    edit(
        &mut g,
        "stasis('Julian', true); inSeconds(1, \"stasis('Julian', false)\")",
    );
    assert!(g.people[1].frozen());
    advance(&mut g, 1.1);
    assert!(!g.people[1].frozen());
}

#[test]
fn flashlight_and_projectile_identify_target_freeze_and_thaw_on_second_click() {
    let mut g = aisle();
    edit(
        &mut g,
        r#"wield("Stasis Lamp",[rod("brass",[[0,0,0],[0,.22,0]],.024),oval("amber",[0,.23,0],[.03,.016,.03])],"if(hit.who) stasis(hit)")"#,
    );

    // Occluded by a wall: shining does not freeze Julian.
    g.nav.solids.push(Solid::base(0., 2., 2., 3., 0.35));
    g.use_equipment();
    assert!(!g.people[1].frozen());
    g.nav.solids.pop();
    for _ in 0..18 {
        g.equipment.tick();
    }

    // First click on Julian freezes only Julian.
    g.use_equipment();
    assert!(g.people[1].frozen(), "{}", g.speech);
    assert!(
        g.people
            .iter()
            .enumerate()
            .all(|(i, p)| i == 1 || !p.frozen())
    );
    for _ in 0..18 {
        g.equipment.tick();
    }

    // Second click on Julian thaws Julian.
    g.use_equipment();
    assert!(!g.people[1].frozen(), "{}", g.speech);
    for _ in 0..18 {
        g.equipment.tick();
    }

    // Aim at unnamed crowd guest (Guest 9).
    g.people[1].pos = vec2(4., -2.);
    g.people[8].pos = Vec2::ZERO;
    g.people[8].yaw = 0.;
    aim(&mut g, vec3(0., 1.25, 0.));
    g.use_equipment();
    assert!(g.people[8].frozen(), "{}", g.speech);
    assert!(!g.people[1].frozen());
    for _ in 0..18 {
        g.equipment.tick();
    }
    g.use_equipment();
    assert!(!g.people[8].frozen(), "{}", g.speech);

    // Projectile impact identification: freeze on first hit, thaw on second hit.
    edit(
        &mut g,
        r#"launch({speed:40,gravity:0,life:2,trail:'orb'},"if(hit.who) stasis(hit)")"#,
    );
    advance(&mut g, 0.3);
    assert!(g.people[8].frozen(), "projectile failed to freeze Guest 9");
    edit(
        &mut g,
        r#"launch({speed:40,gravity:0,life:2,trail:'orb'},"if(hit.who) stasis(hit)")"#,
    );
    advance(&mut g, 0.3);
    assert!(!g.people[8].frozen(), "second projectile failed to thaw");
}

#[test]
fn stasis_freezes_behavior_routes_schedule_and_pose_while_world_runs() {
    let mut g = scene(SEED);
    let wardrobe = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
    edit(&mut g, "stage('dance')");
    advance(&mut g, 9.);
    assert_eq!(phase(&g), Phase::Live);
    assert_eq!(g.people[0].gesture, Gesture::Duet);
    assert_eq!(g.people[1].gesture, Gesture::Duet);

    // Freeze Mira mid-duet.
    edit(&mut g, "stasis('Mira', true)");
    assert!(g.people[0].frozen());
    assert!(!g.people[1].frozen());
    assert_eq!(phase(&g), Phase::Waiting);
    assert!(!g.can_talk(0));
    assert!(g.focus_hint(0).contains("Frozen in stasis"));

    let locked_pos = g.people[0].pos;
    let locked_yaw = g.people[0].yaw;
    let locked_floor = g.people[0].floor;
    let locked_gesture = g.people[0].gesture;
    let v0 = g.view();
    let mira_pose_0 = wardrobe.sample(0, &v0.cast[0], v0.time, v0.show);
    let julian_pose_0 = wardrobe.sample(1, &v0.cast[1], v0.time, v0.show);
    let julian_start = g.people[1].pos;

    // Forced routes, decisions, impulses, startles, and new shows cannot move Mira.
    assert!(!g.go(0, vec2(0., -10.), "Forced", 10.));
    assert!(!g.decide(0, "visit", "garden", "Going to garden", true));
    assert_eq!(g.gather("Mira", "bar"), 0);
    g.startle_at(xz(locked_pos, 1.4), true);
    assert!(g.people[0].reaction.is_none());
    assert!(!g.catch_balance(0, xz(locked_pos + vec2(0., 1.), 1.2), vec3(0., 0., -1.)));

    // Substep advance must not drift or interpolate Mira's frozen pose.
    g.advance(1. / 120.);
    let v_half = g.view();
    pose_eq(
        &mira_pose_0,
        &wardrobe.sample(0, &v_half.cast[0], v_half.time, v_half.show),
    );

    // Advance world 3.5 seconds, including staging another show and starting a fire.
    edit(&mut g, "stage('toast')");
    advance(&mut g, 2.0);
    edit(&mut g, "ignite(0, 0, 0)");
    advance(&mut g, 1.5);

    assert_eq!(g.people[0].pos, locked_pos);
    assert_eq!(g.people[0].yaw, locked_yaw);
    assert_eq!(g.people[0].floor, locked_floor);
    assert_eq!(g.people[0].gesture, locked_gesture);
    assert!(g.people[0].route.is_empty());
    assert!(g.people[0].observation.is_none());

    let v1 = g.view();
    let mira_pose_1 = wardrobe.sample(0, &v1.cast[0], v1.time, v1.show);
    pose_eq(&mira_pose_0, &mira_pose_1);

    // Rest of the world kept running and moving.
    let julian_pose_1 = wardrobe.sample(1, &v1.cast[1], v1.time, v1.show);
    assert!(
        g.people[1].pos.distance(julian_start) > 0.25 || julian_pose_0.bones != julian_pose_1.bones,
        "Unfrozen guests should keep running while Mira is frozen"
    );

    // Frozen guest cannot overhear a private conversation.
    g.people[2].pos = locked_pos + vec2(1.0, 0.);
    for i in 0..g.people.len() {
        if i != 0 && i != 2 {
            g.people[i].pos = vec2(18., 0.);
        }
    }
    assert!(!g.overheard(2));

    // Thaw Mira and extinguish fire; she resumes pose advancement and can be directed.
    edit(&mut g, "extinguish(); stasis('Mira', false)");
    assert!(!g.people[0].frozen());
    advance(&mut g, 0.8);
    let v2 = g.view();
    let mira_pose_2 = wardrobe.sample(0, &v2.cast[0], v2.time, v2.show);
    assert_ne!(
        mira_pose_0.bones, mira_pose_2.bones,
        "Thawed guest pose must resume advancing"
    );
    assert!(g.gather("Mira", "bar") == 1);
    assert!(!g.people[0].route.is_empty());
}

#[test]
fn stasis_stops_hunter_pursuit_attack_and_breaks_sight() {
    // Part 1: In the hotel, freezing a hunter right in front of the player
    // mid-swing stops them from attacking, moving, or being re-recruited.
    let mut g = scene(613998);
    g.blood(crate::vigilance::HUNT);
    assert!(g.hunted());
    let first = (0..g.people.len())
        .find(|&i| g.people[i].hunter.is_some())
        .unwrap();
    g.people[first].pos = g.camera.p + vec2(0., -0.82);
    g.people[first].yaw = 0.;
    g.people[first].swing = 0.6;
    let locked_pos = g.people[first].pos;
    edit(
        &mut g,
        &format!("stasis('{}', true)", crate::life::actor_name(first)),
    );
    assert!(g.people[first].frozen());
    assert!(g.people[first].hunter.is_none());
    assert_eq!(g.people[first].swing, 0.6);
    advance(&mut g, 0.6);
    assert!(g.people[first].hunter.is_none());
    assert_eq!(g.people[first].pos, locked_pos);
    assert_eq!(g.people[first].swing, 0.6);
    edit(
        &mut g,
        &format!("stasis('{}', false)", crate::life::actor_name(first)),
    );
    assert!(!g.people[first].frozen());
    assert_eq!(g.people[first].swing, 0.);
    drop(g);

    // Part 2: In the Archive (two crowd hunters: Guest 9 and Guest 10),
    // freezing both hunters stops all pursuit and breaks sight so the crowd stands down.
    let mut g = scene(613998);
    g.enable_frame();
    g.automatic = false;
    descend(&mut g, 0);
    descend(&mut g, 2);
    g.blood(crate::vigilance::HUNT);
    assert!(g.hunted());
    g.people[8].pos = g.camera.p + vec2(0., -0.82);
    g.people[8].swing = 0.5;
    let locked = g.people[8].pos;
    edit(&mut g, "stasis('Guest 9', true); stasis('Guest 10', true)");
    assert!(g.people[8].frozen() && g.people[9].frozen());
    assert!(g.people.iter().all(|p| p.hunter.is_none()));
    advance(&mut g, 5.4);
    assert_eq!(g.hits, 0);
    assert_eq!(g.people[8].pos, locked);
    assert_eq!(g.people[8].swing, 0.5);
    assert!(!g.hunted(), "Freezing all hunters must break pursuit sight");
}

#[test]
fn stasis_survives_reedits_and_supports_undo_redo_and_nested_wake() {
    let mut g = scene(SEED);
    g.enable_frame();
    let initial = g.mood.clone();

    // Freeze Julian, then apply multiple re-edits; Julian must stay frozen.
    edit(&mut g, "stasis('Julian', true)");
    let locked_pos = g.people[1].pos;
    edit(&mut g, "w.snow=1; sky({stars:3})");
    edit(&mut g, "create('lantern', 4, 4)");
    advance(&mut g, 1.0);
    assert!(g.people[1].frozen());
    assert_eq!(g.people[1].pos, locked_pos);

    // Undo the two scenery re-edits: Julian stays frozen.
    g.quick_effect("undo").unwrap().unwrap();
    assert!(g.people[1].frozen());
    g.quick_effect("undo").unwrap().unwrap();
    assert_eq!(g.mood, initial);
    assert!(g.people[1].frozen());

    // Undo the stasis edit itself: Julian thaws; redo freezes him again.
    g.quick_effect("undo").unwrap().unwrap();
    assert!(!g.people[1].frozen());
    g.quick_effect("redo").unwrap().unwrap();
    assert!(g.people[1].frozen());

    // Mixed scenery + stasis edit undoes and redoes both together (including pressure refund).
    edit(&mut g, "sky({moon:4}); stasis('Ada', true)");
    assert!(g.people[2].frozen());
    assert_eq!(g.mood.environment.sky.moon, 4.);
    g.quick_effect("undo").unwrap().unwrap();
    assert!(!g.people[2].frozen());
    assert_eq!(g.mood.environment.sky.moon, initial.environment.sky.moon);
    g.quick_effect("redo").unwrap().unwrap();
    assert!(g.people[2].frozen());
    assert_eq!(g.mood.environment.sky.moon, 4.);
    g.quick_effect("undo").unwrap().unwrap();
    assert!(!g.people[2].frozen());
    assert!(!g.hunted());

    // Descend into Platform (Mira is unfrozen): Julian is absent here, Omar is Porter.
    descend(&mut g, 0);
    assert!(g.rule("stasis('Julian', true)", 1).is_err());
    assert!(
        g.execute_aimed_rule("stasis('Mira', true)", 1, Some("freeze Julian"), None)
            .is_err()
    );
    assert!(!g.people[0].frozen());
    edit(&mut g, "stasis('porter', true)");
    let omar = crate::journey::slot(&crate::journey::SCRIPT.helper);
    assert!(g.people[omar].frozen());
    assert!(g.request_picture(dream_layers::Method::StandIn).is_err());
    // Freezing Ada interrupts an active platform portrait sitting; undo restores calm.
    g.request_picture(dream_layers::Method::Timer).unwrap();
    assert!(g.set.shoot.is_some());
    edit(&mut g, "stasis('Ada', true)");
    assert!(g.set.shoot.is_none());
    g.quick_effect("undo").unwrap().unwrap();
    assert!(!g.people[crate::journey::slot(&crate::journey::SCRIPT.keeper)].frozen());
    assert!(!g.hunted());

    // Descend into Archive: freezing Ada stops archive_tick drawer control.
    descend(&mut g, 2);
    let ada = crate::journey::slot(&crate::journey::SCRIPT.keeper);
    g.people[ada].pos = g.location("cabinet").unwrap();
    edit(&mut g, "stasis('photographer', true)");
    advance(&mut g, 0.5);
    assert!(!g.set.drawer);

    // Wake back to Platform and then Hotel: each layer preserves its own stasis state.
    g.wake().unwrap();
    assert!(g.people[omar].frozen());
    g.wake().unwrap();
    assert!(g.people[1].frozen());
    assert_eq!(g.people[1].pos, locked_pos);
    g.quick_effect("undo").unwrap().unwrap();
    assert!(!g.people[1].frozen());
}

#[test]
fn stasis_honors_death_revive_burning_and_interruptions() {
    let mut g = aisle();
    // Freeze a burning guest: burn timer pauses while frozen, douse still works.
    edit(&mut g, "igniteGuest('Julian'); stasis('Julian', true)");
    assert!(g.people[1].burning() && g.people[1].frozen());
    let burn_start = g.people[1].burn_for;
    advance(&mut g, 1.0);
    assert_eq!(g.people[1].burn_for, burn_start);
    edit(&mut g, "douse('Julian')");
    assert!(!g.people[1].burning() && g.people[1].frozen());

    // Shoot frozen Julian dead: death clears stasis and body collapses.
    edit(&mut g, "equip('pistol')");
    let stopped = g.people[1].clock(g.time());
    g.use_equipment();
    assert!(!g.alive(1));
    assert!(!g.people[1].frozen());
    assert!((g.people[1].clock(g.time()) - stopped).abs() < 1e-5);
    advance(&mut g, 1.4);
    assert!(g.people[1].collapse > 0.99);

    // Dead guest cannot be frozen or toggled; stale pre-death undo is pruned.
    assert!(g.rule("stasis('Julian', true)", 1).is_err());
    assert!(g.rule("stasis('Julian')", 1).is_err());
    assert!(g.quick_effect("undo").unwrap().is_err());

    // Reviving brings Julian back unfrozen and freezeable again.
    edit(&mut g, "revive('Julian')");
    assert!(g.alive(1) && !g.people[1].frozen());
    edit(&mut g, "stasis('Julian', true)");
    assert!(g.people[1].frozen());

    // Blast also kills a frozen guest cleanly.
    let at = g.people[1].pos;
    edit(
        &mut g,
        &format!("blast({{x:{},y:1.0,z:{}}}, 3, 2)", at.x, at.y),
    );
    assert!(!g.alive(1) && !g.people[1].frozen());

    // Freezing a guest currently in chat or on an errand cancels both cleanly.
    let mut g2 = scene(SEED);
    let leon = 5;
    let pos = g2.people[leon].pos;
    g2.camera.p = (0..24)
        .map(|j| pos + heading(j as f32 * 0.261799) * 1.59)
        .find(|&p| g2.nav.player(p, 0.) && g2.nav.line(xz(p, 1.63), xz(pos, 1.57)))
        .unwrap();
    g2.camera.yaw = bearing(g2.camera.p - pos);
    assert!(g2.investigate(leon, "kitchen"));
    assert!(g2.people[leon].errand.is_some());
    g2.mode(Mode::Chat(Channel::Guest(leon)));
    assert!(g2.at_chat(leon));
    edit(&mut g2, "stasis('Leon', true)");
    assert_eq!(g2.mode, Mode::Play);
    assert!(g2.people[leon].frozen());
    assert!(g2.people[leon].errand.is_none());
}

#[test]
fn stasis_personal_target_rejects_toggle_for_explicit_freeze_and_thaw() {
    let mut g = aisle();
    // Explicit freeze must reject Toggle so it cannot invert an already-frozen guest.
    assert!(
        g.execute_aimed_rule("stasis('Julian')", 1, Some("freeze Julian"), None)
            .is_err()
    );
    assert!(!g.people[1].frozen());
    g.execute_aimed_rule("stasis('Julian', true)", 1, Some("freeze Julian"), None)
        .unwrap();
    assert!(g.people[1].frozen());
    assert!(
        g.execute_aimed_rule("stasis('Julian')", 1, Some("freeze Julian"), None)
            .is_err()
    );
    assert!(
        g.people[1].frozen(),
        "Toggle must not unfreeze an already-frozen guest on an explicit freeze request"
    );

    // Explicit thaw must reject Toggle so it cannot freeze an already-thawed guest.
    assert!(
        g.execute_aimed_rule("stasis('Julian')", 1, Some("unfreeze Julian"), None)
            .is_err()
    );
    assert!(g.people[1].frozen());
    g.execute_aimed_rule("stasis('Julian', false)", 1, Some("unfreeze Julian"), None)
        .unwrap();
    assert!(!g.people[1].frozen());
    assert!(
        g.execute_aimed_rule("stasis('Julian')", 1, Some("unfreeze Julian"), None)
            .is_err()
    );
    assert!(
        !g.people[1].frozen(),
        "Toggle must not freeze an unfrozen guest on an explicit unfreeze request"
    );
}

#[test]
fn stasis_pauses_fire_prevents_heat_transfer_and_resumes_flames_on_thaw() {
    let wardrobe = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();

    // Part 1: Freezing a burning guest pauses flames, ends room evacuation,
    // prevents giving heat to bystanders, holds pose, and resumes same flames on thaw.
    let mut g = aisle();
    g.people[0].pos = vec2(0.32, 0.);
    edit(&mut g, "igniteGuest('Julian')");
    assert!(g.people[1].burning() && g.mood.fire);
    advance(&mut g, 0.5);
    let burn_left = g.people[1].burn_for;
    assert!(burn_left > 0. && burn_left < 9.);
    edit(&mut g, "stasis('Julian', true)");
    assert!(g.people[1].frozen() && g.people[1].burning());
    assert!(
        !g.mood.fire,
        "freezing the only burning guest must clear room fire evacuation"
    );
    let v0 = g.view();
    let frozen_burn_pose = wardrobe.sample(1, &v0.cast[1], v0.time, v0.show);

    // Standing right next to frozen burning Julian must not ignite Mira, and room can resume.
    g.people[0].pos = g.people[1].pos + vec2(0.3, 0.);
    advance(&mut g, 1.5);
    assert_eq!(g.people[1].burn_for, burn_left);
    assert!(!g.mood.fire);
    assert!(
        !g.people[0].burning(),
        "frozen burning guest must not transfer heat to nearby guests"
    );
    assert_eq!(g.gather("Mira", "bar"), 1);
    let v1 = g.view();
    pose_eq(
        &frozen_burn_pose,
        &wardrobe.sample(1, &v1.cast[1], v1.time, v1.show),
    );

    // Thawing resumes the same prior flames and fire response.
    edit(&mut g, "stasis('Julian', false)");
    assert!(!g.people[1].frozen() && g.people[1].burning());
    assert!(g.mood.fire);
    assert!((g.people[1].burn_for - burn_left).abs() < 1e-4);
    advance(&mut g, 1.0);
    assert!(g.people[1].burn_for < burn_left - 0.8);

    // Part 2: Dousing a frozen burning guest clears flames without snapping held pose.
    edit(&mut g, "stasis('Julian', true)");
    let v_pre_douse = g.view();
    let pose_pre_douse =
        wardrobe.sample(1, &v_pre_douse.cast[1], v_pre_douse.time, v_pre_douse.show);
    edit(&mut g, "douse('Julian')");
    assert!(!g.people[1].burning() && g.people[1].frozen());
    let v_post_douse = g.view();
    pose_eq(
        &pose_pre_douse,
        &wardrobe.sample(
            1,
            &v_post_douse.cast[1],
            v_post_douse.time,
            v_post_douse.show,
        ),
    );

    // Part 3: A frozen calm guest cannot be ignited by rule or nearby fire and never enters rig panic.
    let mut g2 = aisle();
    edit(&mut g2, "stasis('Julian', true)");
    let v_calm = g2.view();
    let calm_pose = wardrobe.sample(1, &v_calm.cast[1], v_calm.time, v_calm.show);
    assert!(g2.rule("igniteGuest('Julian')", 1).is_err());
    assert!(!g2.people[1].burning());
    edit(&mut g2, "ignite(0, 0, 0)");
    advance(&mut g2, 1.6);
    assert!(
        !g2.people[1].burning(),
        "frozen guest must not take heat or catch fire from nearby flames"
    );
    let v_after_fire = g2.view();
    pose_eq(
        &calm_pose,
        &wardrobe.sample(
            1,
            &v_after_fire.cast[1],
            v_after_fire.time,
            v_after_fire.show,
        ),
    );
}

#[test]
fn stasis_focus_and_hud_identify_frozen_guest_and_block_talk_and_entry() {
    let mut g = aisle();
    g.enable_frame();
    // Place Mira (next host) frozen directly in front of the player, with unfrozen Julian behind her.
    g.camera.p = vec2(0., 3.2);
    g.people[0].pos = vec2(0., 1.4);
    g.people[1].pos = vec2(0., 0.2);
    aim(&mut g, vec3(0., 1.45, 1.4));
    edit(&mut g, "stasis('Mira', true)");

    assert_eq!(
        g.focus(),
        Some(0),
        "focus must identify the frozen guest instead of looking through them"
    );
    assert!(!g.can_talk(0));
    assert!(g.focus_hint(0).contains("Frozen in stasis"));
    let talk_err = g.talk_target().unwrap_err();
    assert!(
        talk_err.contains("Mira") && talk_err.contains("stasis"),
        "unexpected E feedback: {talk_err}"
    );
    let enter_err = g.enter_dream().unwrap_err().to_string();
    assert!(
        enter_err.contains("Mira") && enter_err.contains("stasis"),
        "unexpected F feedback: {enter_err}"
    );

    // Frozen Julian standing in front of unfrozen Mira must block both E and F through Julian's body.
    edit(&mut g, "stasis('Mira', false); stasis('Julian', true)");
    g.people[1].pos = vec2(0., 1.5);
    g.people[0].pos = vec2(0., 0.2);
    aim(&mut g, vec3(0., 1.45, 1.5));
    assert_eq!(g.focus(), Some(1));
    assert!(g.talk_target().unwrap_err().contains("Julian"));
    assert!(g.enter_dream().is_err());
}

#[test]
fn stasis_history_handles_death_refund_net_zero_and_mixed_prefixes() {
    // Part 1: Clearing stasis on death zeroes step.paid on mixed steps so undoing scenery gives no free refund.
    let mut g = aisle();
    g.people[0].pos = vec2(1.2, 0.);
    g.people[2].pos = vec2(-1.2, 0.);
    g.people[3].pos = vec2(0., -1.2);
    let before_tension = g.r.tension;
    edit(&mut g, "w.snow = 1; stasis('Julian', true)");
    assert!(
        g.r.tension > before_tension,
        "expected stasis to raise dream pressure"
    );
    edit(&mut g, "equip('pistol')");
    g.use_equipment();
    assert!(!g.alive(1) && !g.people[1].frozen());
    let after_kill_tension = g.r.tension;
    let undone = g.quick_effect("undo scenery").unwrap().unwrap();
    assert_eq!(g.mood.snow, 0.);
    assert!(
        g.r.tension >= after_kill_tension,
        "undoing scenery after frozen guest died must not refund superseded stasis pressure: {undone}"
    );

    // Part 2: Net-zero stasis edit must not let plain 'undo' silently revert an older unrelated edit.
    let mut g2 = aisle();
    edit(&mut g2, "w.snow = 1");
    edit(&mut g2, "stasis('Julian', true); stasis('Julian', false)");
    assert!(!g2.people[1].frozen());
    assert!(
        g2.quick_effect("undo").unwrap().is_err(),
        "plain undo must not skip a net-zero stasis rule to revert older scenery"
    );
    assert_eq!(g2.mood.snow, 1.);
    g2.quick_effect("undo scenery").unwrap().unwrap();
    assert_eq!(g2.mood.snow, 0.);

    // Part 3: Mixed stasis-only step must report stasis (not scenery) on undo and redo.
    let mut g3 = aisle();
    edit(&mut g3, "stasis('Julian', true); announce('Quiet please')");
    assert!(g3.people[1].frozen());
    let undo_line = g3.quick_effect("undo").unwrap().unwrap();
    assert!(
        undo_line.contains("stasis") && !undo_line.contains("scenery"),
        "wrong mixed undo prefix: {undo_line}"
    );
    let redo_line = g3.quick_effect("redo").unwrap().unwrap();
    assert!(
        redo_line.contains("stasis") && !redo_line.contains("scenery"),
        "wrong mixed redo prefix: {redo_line}"
    );
}

#[test]
fn stasis_thaw_clears_stale_shock_and_preserves_hem_tear_progress() {
    let mut g = aisle();
    g.people[0].pos = vec2(0., 0.);
    g.startle_at(vec3(0., 1.4, 1.0), true);
    advance(&mut g, 0.55);
    edit(&mut g, "hem(true)");
    let hem_start = g.people[0].hem_since.unwrap();
    advance(&mut g, 0.15);
    assert!(g.people[0].notice.shock.is_some());
    assert!(g.people[0].reaction.is_some());

    let freeze_time = g.time();
    let expected_elapsed = freeze_time - hem_start;
    edit(&mut g, "stasis('Mira', true)");
    advance(&mut g, 3.0);
    edit(&mut g, "stasis('Mira', false)");

    assert!(
        g.people[0].notice.shock.is_none() && g.people[0].notice.startled(g.time()).is_none(),
        "stale shock timer must be cleared at thaw"
    );
    let thawed_elapsed = g.time() - g.people[0].hem_since.unwrap();
    assert!(
        (thawed_elapsed - expected_elapsed).abs() < 1e-3,
        "hem tear progress jumped on thaw: expected {expected_elapsed}, got {thawed_elapsed}"
    );
    advance(&mut g, 1.0);
    assert!(
        g.people[0].reaction.is_none(),
        "thawed reaction must relax cleanly"
    );
}

#[test]
fn stasis_obstruction_detects_frozen_bystander_in_portrait_lens() {
    let mut g = scene(SEED);
    g.enable_frame();
    g.automatic = false;
    descend(&mut g, 0);
    g.request_picture(dream_layers::Method::Timer).unwrap();
    let marks = g.set.shoot.as_ref().unwrap().marks;
    let mid = Vec2::from_array(marks.camera).lerp(Vec2::from_array(marks.subject), 0.5);
    let omar = crate::journey::slot(&crate::journey::SCRIPT.helper);
    g.people[omar].pos = mid;
    edit(&mut g, "stasis('porter', true)");

    advance(&mut g, 1.2);
    assert!(
        g.speech.contains("stasis") && g.speech.contains("lens"),
        "expected portrait lens obstruction guidance for frozen bystander, got: {}",
        g.speech
    );

    edit(&mut g, "stasis('porter', false)");
    g.speech.clear();
    advance(&mut g, 2.5);
    assert!(
        !g.speech.contains("stasis"),
        "obstruction should clear after thawing bystander: {}",
        g.speech
    );
}

#[test]
fn thawing_before_the_next_tick_also_releases_a_warning() {
    let mut g = aisle();
    g.people[1].warning = 0.8;
    g.people[1].shove = 0.5;
    edit(&mut g, "stasis('Julian',true)");
    edit(&mut g, "stasis('Julian',false)");
    assert_eq!(g.people[1].paused_for, 0.);
    advance(&mut g, 0.4);
    let p = &g.people[1];
    assert!(p.warning == 0. && p.shove == 0.);
}

#[test]
fn stasis_resumes_local_time_and_only_reactions_already_in_progress() {
    let mut g = aisle();
    advance(&mut g, 0.15);
    g.startle_at(vec3(0., 1.4, 1.0), true);
    let now = g.time();
    let p = &mut g.people[1];
    let mut pending = crate::reaction::Reaction::default();
    pending.start = now + 0.25;
    pending.partner = true;
    pending.witnessed = true;
    p.reaction = Some(pending);
    p.warning = 0.75;
    p.shove = 0.55;
    p.lean = -0.6;
    for _ in 0..2 {
        let t = g.people[1].clock(g.time());
        edit(&mut g, "stasis('Julian',true)");
        advance(&mut g, 1.3);
        assert!((g.people[1].clock(g.time()) - t).abs() < 0.0001);
        edit(&mut g, "stasis('Julian',false)");
        assert!((g.people[1].clock(g.time()) - t).abs() < 0.0001);
        assert!(g.people[1].reaction.is_none());
    }
    assert!(g.people[1].warning > 0.5 && g.people[1].shove > 0.4 && g.people[1].lean < -0.3);
    advance(&mut g, 0.4);
    let p = &g.people[1];
    assert!(p.warning == 0. && p.shove == 0. && p.lean == 0.);
    assert!(p.clock(g.time()) > now + 0.3);
}
