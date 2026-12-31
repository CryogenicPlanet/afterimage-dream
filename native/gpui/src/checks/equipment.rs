use super::*;
use crate::{equipment::Tool, navigation::Solid};
use glam::{Vec3, vec3};

fn aim(g: &mut Game, at: Vec3) {
    let eye = xz(g.camera.p, g.camera.eye);
    let d = at - eye;
    g.camera.yaw = bearing(glam::vec2(-d.x, -d.z));
    g.camera.pitch = (d.y / d.length()).asin();
    g.cut_camera();
}
fn aisle() -> Game {
    let mut g = scene(613998);
    g.automatic = false;
    g.camera.p = vec2(0., 4.2);
    for i in 0..g.people.len() {
        g.people[i].pos = vec2(7. + 0.02 * i as f32, -2.2);
    }
    g.people[1].pos = vec2(0., 0.);
    g.people[1].yaw = 0.;
    aim(&mut g, vec3(0., 1.25, 0.));
    g
}

#[test]
fn first_person_equipment_has_a_real_trigger_and_cannot_see_through_a_wall() {
    let mut g = aisle();
    g.quick_effect("give me a gun").unwrap().unwrap();
    assert_eq!(g.equipment.tool, Some(Tool::Pistol));
    g.equipment.toggle();
    g.use_equipment();
    assert!(g.alive(1));
    assert_eq!(g.equipment.recoil, 0.);
    g.equipment.toggle();
    g.nav.solids.push(Solid::base(0., 2., 2., 3., 0.35));
    g.use_equipment();
    assert!(g.alive(1));
    assert!(g.equipment.recoil > 0.);
    g.nav.solids.pop();
    g.use_equipment();
    assert!(g.alive(1), "recoil should prevent double fire");
    for _ in 0..18 {
        g.equipment.tick();
    }
    g.use_equipment();
    assert!(!g.alive(1));
    assert!(g.alive(0));
    assert!(!g.decide(1, "follow", "player", "Following", false));
    advance(&mut g, 1.4);
    assert!(g.people[1].collapse > 0.99);
    assert_eq!(g.people[1].pos, Vec2::ZERO);
}

#[test]
fn a_guest_is_a_moving_fire_source_even_when_downed() {
    let mut g = aisle();
    edit(&mut g, "igniteGuest('the groom')");
    let origin = g.people[1].cloth();
    assert!(g.mood.fire && g.people[1].burning() && g.world.fire.origin.is_none());
    advance(&mut g, 0.9);
    let now = g.people[1].cloth();
    assert!(now.distance(origin) > 0.1);
    let fire = g.mood.fire_site.as_ref().unwrap();
    assert_eq!(now, vec3(fire.x, fire.y, fire.z));
    edit(&mut g, "kill('Julian');equip('extinguisher')");
    advance(&mut g, 1.3);
    assert!(g.people[1].burning() && !g.alive(1));
    let at = g.people[1].cloth();
    aim(&mut g, at);
    g.use_equipment();
    assert!(!g.people[1].burning(), "{} at {at:?}", g.speech);
    assert!(!g.alive(1));
}

#[test]
fn programmable_handheld_reads_the_new_target_on_every_use() {
    let mut g = aisle();
    edit(
        &mut g,
        r#"wield("Glow Pin",[rod("gold",[[0,0,0],[0,0.24,0]],.012),oval("amber",[0,.25,0],[.04,.04,.04])],
    "if(hit.contact && guest(hit.who).alive){ w.snow=hit.uses===0?.7:0; timeScale(hit.uses===0?.33:1) }")"#,
    );
    assert_eq!(g.equipment.name(), Some("Glow Pin"));
    assert_eq!(g.mood.time_scale, 1.);
    g.use_equipment();
    assert_eq!(g.mood.snow, 0.7, "{}", g.speech);
    assert_eq!(g.mood.time_scale, 0.33);
    for _ in 0..18 {
        g.equipment.tick();
    }
    g.people[1].pos = vec2(3., 0.);
    g.people[8].pos = Vec2::ZERO;
    assert!(g.set.present[8]);
    g.use_equipment();
    assert_eq!(g.mood.time_scale, 1., "{}", g.speech);
    assert_eq!(g.mood.snow, 0.);
    edit(&mut g, "unequip()");
    assert!(g.equipment.name().is_none());
}

#[test]
fn handheld_actions_count_clicks_and_can_shadow_the_shorthand() {
    let mut g = aisle();
    edit(
        &mut g,
        r#"wield('Tempo',[rod('brass',[[0,0,0],[0,.14,0]],.012)],"if(uses%2===0)timeScale(.2);else timeScale(1)")"#,
    );
    for speed in [0.2, 1., 0.2] {
        g.use_equipment();
        assert_eq!(g.mood.time_scale, speed, "{}", g.speech);
        for _ in 0..20 {
            g.equipment.tick();
        }
    }
    edit(
        &mut g,
        r#"wield('Local',[rod('brass',[[0,0,0],[0,.14,0]],.012)],"const uses=3; w.dark=hit.uses===0 && uses===3")"#,
    );
    g.use_equipment();
    assert!(g.mood.dark, "{}", g.speech);
}

#[test]
fn a_launcher_rehearses_the_action_on_landing_and_scheduled_actions() {
    let mut g = aisle();
    let code = r#"const r=3;
        wield('Cannon', [rod('metal',[[0,0,0],[0,0,-.8]],.04)],
            "launch({speed:22,gravity:0,trail:'jet'}, 'blast(hit,r)')",
            {length:.8,muzzle:[0,0,-.8]})"#;
    for bad in [
        code.to_string(),
        code.replace("blast(hit,r)", "if(hit.who) timeScale(delayBy)"),
        code.replace(
            "launch({speed:22,gravity:0,trail:'jet'}, 'blast(hit,r)')",
            "inSeconds(1, 'timeScale(delayBy)')",
        ),
    ] {
        let error = g
            .execute_rule(&bad, 1, Some("a launcher"))
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("Cannon") && error.contains("not defined"),
            "{error}"
        );
        assert!(g.equipment.device.is_none() && g.queue.is_empty());
    }
    g.execute_rule(
        &code.replace("blast(hit,r)", "blast(hit,3)"),
        1,
        Some("a launcher"),
    )
    .unwrap();
    assert!(g.equipment.device.is_some());
}

#[test]
fn missing_names_in_generated_actions_get_a_repair_before_delivery() {
    let mut g = aisle();
    edit(&mut g, "equip('hammer')");
    let bad = r#"const speed=.25;w.dark=true;
        wield('Delay',[rod('metal',[[0,0,0],[0,.18,0]],.015)],'if (hit.who && uses) timeScale(speed)')"#;
    let error = g
        .execute_rule(bad, 1, Some("press the button to slow the guests down"))
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("speed") && error.contains("Delay"),
        "{error}"
    );
    assert!(!g.mood.dark);
    assert_eq!(g.equipment.tool, Some(crate::equipment::Tool::Hammer));
    let queued = format!("inSeconds(1,{})", serde_json::to_string(bad).unwrap());
    let error = g
        .execute_rule(&queued, 1, Some("make me the device in a moment"))
        .unwrap_err()
        .to_string();
    assert!(error.contains("speed"), "{error}");
    assert!(g.queue.is_empty());
    let live = r#"wield('Switch',[rod('gold',[[0,0,0],[0,.14,0]],.012)],
        "if(!hit.who) throw Error('aim at a guest'); w.dark=uses===0; stasis(hit)")"#;
    g.execute_rule(live, 1, Some("give me a switch")).unwrap();
    assert!(!g.mood.dark && !g.people[1].frozen());
    g.use_equipment();
    assert!(g.mood.dark && g.people[1].frozen(), "{}", g.speech);
}

#[test]
fn a_queued_script_reads_live_positions_and_target_roles() {
    let mut g = aisle();
    edit(
        &mut g,
        r#"inSeconds(1,"const p=guest('the groom');w.snow=p.x>0.1 && p.alive && !p.burning ? .81:.14;")"#,
    );
    g.people[1].pos = vec2(3.5, 0.);
    advance(&mut g, 1.2);
    assert_eq!(g.mood.snow, 0.81);
    assert!(g.rule("w.dark=true;kill('a stranger')", 1).is_err());
    assert!(!g.mood.dark && g.alive(1));
    edit(&mut g, "igniteGuest('groom');igniteGuest('bride')");
    edit(&mut g, "extinguish()");
    assert!(!g.people[0].burning() && !g.people[1].burning() && !g.mood.fire);
}

#[test]
fn a_broken_device_cannot_change_the_room_or_replace_the_equipped_tool() {
    let mut g = scene(SEED);
    edit(&mut g, "equip('lantern')");
    for bad in [
        "wield('Invalid',[oval('gold',[0,0,0],[.1,.1,.1])],'broken(')",
        "equip('pistol');equip('hammer')",
        "for(let k=0;k<15;k++) wield('Broken',[], 'invalid(')",
        "wield('Invisible',[], 'w.snow=1')",
    ] {
        assert!(g.rule(&format!("w.dark=true;{bad}"), 1).is_err(), "{bad}");
        assert_eq!(g.equipment.tool, Some(Tool::Lantern));
        assert!(!g.mood.dark);
    }
}

#[test]
fn recovery_can_include_a_new_instruction_and_releases_the_dance_floor() {
    let mut g = scene(SEED);
    g.people[1].pos = Vec2::ZERO;
    let mut facts = crate::perception::Changes::default();
    g.affect(1, crate::life::Effect::Kill, &mut facts).unwrap();
    edit(&mut g, "stage('dance')");
    advance(&mut g, 0.2);
    assert_eq!(phase(&g), Phase::Waiting);
    edit(&mut g, "revive('Julian');gather('Julian','bar')");
    assert!(g.alive(1));
    assert!(!g.people[1].route.is_empty());
}

#[test]
fn equipment_and_device_context_stay_in_the_current_dream() {
    let mut g = scene(SEED);
    g.enable_frame();
    edit(&mut g, "equip('hammer')");
    descend(&mut g, 0);
    assert!(g.equipment.name().is_none());
    edit(&mut g, "equip('lantern')");
    g.wake().unwrap();
    assert_eq!(g.equipment.tool, Some(Tool::Hammer));
}

#[test]
fn a_tool_can_advance_past_a_mode_that_was_already_set() {
    let mut g = aisle();
    edit(
        &mut g,
        r#"wield("Switch",[rod("gold",[[0,0,0],[0,.14,0]],.012)],"w.dark=hit.uses%2===1")"#,
    );
    g.use_equipment();
    assert!(!g.mood.dark);
    advance(&mut g, 0.42);
    g.use_equipment();
    assert!(g.mood.dark, "{}", g.speech);
}

#[test]
fn absent_people_cannot_be_substituted_by_the_model() {
    let mut g = Game::new(613998).unwrap();
    g.enable_frame();
    g.start();
    g.camera.p = g.people[0].pos + vec2(0., 1.96);
    g.camera.yaw = 0.;
    g.camera.pitch = -0.36;
    g.enter_dream().unwrap();
    assert!(!g.set.present[1] && g.alive(0));
    for request in [
        "kill Julian",
        "the groom should drop dead",
        "Could you kill Julian?",
        "Can you please kill the groom, please?",
    ] {
        assert!(
            g.execute_aimed_rule("kill('Mira')", 1, Some(request), None)
                .is_err()
        );
        assert!(g.alive(0));
    }
}

#[test]
fn impact_slides_along_an_intact_wall_instead_of_falling_through_it() {
    let mut g = aisle();
    g.nav.solids.push(Solid::base(0., -0.75, 6., 3., 0.2));
    g.rule("equip('pistol')", 0).unwrap();
    g.use_equipment();
    assert!(!g.alive(1));
    for _ in 0..45 {
        advance(&mut g, 1. / 30.);
        let body = g.people[1].strike_centers().unwrap();
        assert!(body.iter().all(|p| p.z > -0.54), "{body:?}");
    }
    let head = g.people[1].strike_centers().unwrap()[5];
    assert!(head.x.abs() > 0.85, "{head:?}");
}

#[test]
fn device_hit_is_on_drawn_diagonal_panel_and_passes_through_after_breach() {
    let mut g = aisle();
    g.rule(
        "create('wall',18,3);styleProp('wall',18,3,{yaw:45,scale:1.15})",
        0,
    )
    .unwrap();
    let n = glam::Quat::from_rotation_y(45f32.to_radians()) * Vec3::Z;
    let at = vec3(18., 1.24, 3.);
    g.camera.p = vec2(at.x + n.x * 2., at.z + n.z * 2.);
    aim(&mut g, at);
    let cast = g.sightline(3.);
    assert_eq!(cast.prop(&g).unwrap().name(), "wall");
    assert!(
        cast.normal.dot(n) > 0.99 && cast.at.distance(at) < 0.35,
        "{cast:?}"
    );
    g.rule(&format!("fracture({},1.6)", cast.brief(&g, 1)), 0)
        .unwrap();
    assert!(g.sightline(3.).prop(&g).is_none());
}

#[test]
fn braced_invention_breaks_real_panel_after_flight_even_after_unequipping() {
    let mut g = aisle();
    g.camera.p = vec2(6.4, -2.6);
    aim(&mut g, vec3(6.4, 1.24, -8.));
    edit(
        &mut g,
        r#"wield("Aurora tube",[rod("gold",[[0,0,.24],[0,0,-.54]],.066),rod("wood",[[0,0,0],[0,-.18,.06]],.03)],"launch({speed:15,gravity:0,trail:'jet'},'blast(hit,3)')",{length:.9})"#,
    );
    assert_eq!(g.equipment.name(), Some("Aurora tube"));
    let a = vec3(6.4, 1.24, -7.);
    let b = vec3(6.4, 1.24, -9.);
    assert!(!g.nav.line(a, b));
    g.use_equipment();
    assert_eq!(g.world.flight.serial, 0, "{}", g.speech);
    advance(&mut g, 0.1);
    assert!(!g.nav.line(a, b), "{}", g.speech);
    edit(&mut g, "unequip()");
    advance(&mut g, 0.32);
    assert_eq!(g.world.flight.serial, 1, "{}", g.speech);
    assert!(g.world.flight.bursts[0].fractured, "{}", g.speech);
    assert!(
        g.nav.line(a, b) && g.nav.clear(vec2(6.4, -8.)),
        "{}",
        g.speech
    );
    g.replay_edit(false, true).unwrap();
    assert!(!g.nav.line(a, b));
    assert_eq!(g.world.flight.serial, 1);
}

#[test]
fn detaching_the_camera_keeps_the_projectile_in_its_world() {
    let mut g = aisle();
    edit(&mut g, "create('wall',18,3);mobius({},false)");
    let wall = g
        .raycast(vec3(18., 1.2, 4.2), Vec3::NEG_Z, 2., true)
        .unwrap();
    edit(
        &mut g,
        r#"launch({from:{x:18,y:1.2,z:4.2},to:{x:18,y:1.2,z:3},speed:4,gravity:0,life:.65},
            "if(hit.aimedProp?.name==='wall' && hit.seconds<.4) blast(hit,3)")"#,
    );
    advance(&mut g, 4. / 60.);
    assert_eq!(g.world.flight.serial, 0);
    edit(&mut g, "roam('mobius')");
    advance(&mut g, 0.7);
    assert!(g.excursion.as_ref().unwrap().detached());
    assert_eq!(g.world.flight.serial, 1, "{}", g.speech);
    assert!(g.world.flight.bursts[0].at.distance(wall.at) < 0.001);
}

#[test]
fn detached_flight_rules_fail_before_any_setup_commits() {
    let mut g = aisle();
    let before = g.mood.clone();
    for rule in [
        "mobius();launch({life:.05},'w.snow=.4')",
        "launch({life:.05},'w.snow=.4');stairs()",
        "mobius();blast({x:0,y:1,z:0},2)",
        r#"mobius();inSeconds(1, "launch({},'w.snow=.4')")"#,
        r#"inSeconds(1, "mobius();launch({},'w.snow=.4')")"#,
    ] {
        let error = g.rule(&format!("w.dark=true;{rule}"), 0).unwrap_err();
        assert!(
            error.to_string().contains("solid surface"),
            "{rule}: {error}"
        );
        assert_eq!(g.mood, before);
        assert!(g.excursion.is_none() && g.queue.is_empty());
    }
    // A separately scheduled shot must also recheck the camera at release.
    edit(
        &mut g,
        r#"inSeconds(1, "w.dark=true;launch({life:.05},'w.snow=.4')")"#,
    );
    edit(&mut g, "mobius()");
    advance(&mut g, 1.25);
    assert!(g.queue.is_empty() && !g.mood.dark);
    assert_eq!(g.mood.snow, 0.);
    assert_eq!(g.world.flight.serial, 0);
    assert!(g.rule("w.dark=true;launch({},'w.snow=.4')", 0).is_err());
    assert!(!g.mood.dark);
    edit(&mut g, "returnInside();launch({life:.05},'w.snow=.4')");
    advance(&mut g, 0.1);
    assert_eq!(g.mood.snow, 0.4);
}

#[test]
fn only_the_real_platform_contact_can_blast_beyond_the_walkable_floor() {
    let mut g = scene(SEED);
    g.enable_frame();
    g.automatic = false;
    descend(&mut g, 0);
    let wall = g
        .raycast(vec3(-5.6, 0.44, 4.65), Vec3::NEG_X, 2., false)
        .unwrap();
    assert!(wall.at.x < g.hotel.bounds.unwrap()[0]);
    let fire = |g: &mut Game, impact: &str| {
        let spec =
            "{from:{x:-5.6,y:.44,z:4.65},to:{x:-7.4,y:.44,z:4.65},speed:10,gravity:0,life:.4}";
        edit(g, &format!(r#"launch({spec},"{impact}")"#));
        advance(g, 0.5);
    };
    edit(
        &mut g,
        r#"launch({from:{x:-6.5,y:40,z:4.65},to:{x:-10,y:40,z:4.65},speed:10,gravity:0,life:.4},
        "if(hit.kind==='air'){w.dark=true;blast(hit,2)}")"#,
    );
    advance(&mut g, 0.5);
    assert!(g.speech.contains("in this room") && !g.mood.dark && g.world.flight.serial == 0);
    fire(&mut g, "w.dark=true;blast({...hit,x:hit.x-.1},2)");
    assert!(!g.mood.dark && g.world.flight.serial == 0, "{}", g.speech);
    fire(&mut g, "w.dark=true;igniteSurface({...hit,y:hit.y+.1})");
    assert!(!g.mood.dark, "{}", g.speech);
    fire(&mut g, "w.dark=true;igniteSurface(hit)");
    assert!(g.mood.dark, "{}", g.speech);
    edit(&mut g, "w.dark=false");
    fire(&mut g, "blast(hit,2)");
    assert_eq!(g.world.flight.serial, 1, "{}", g.speech);
    assert!(g.world.flight.bursts[0].at.distance(wall.at) < 0.001);
    let p = g.world.flight.bursts[0].at;
    let replay = format!("blast({{x:{},y:{},z:{}}},2)", p.x, p.y, p.z);
    for rule in [
        replay.as_str(),
        "roam(0,-50);launch({life:.05},'w.snow=.4')",
        "launch({from:{x:-7.04,y:.44,z:4.65}},'w.dark=true')",
    ] {
        assert!(g.rule(&format!("w.dark=true;{rule}"), 0).is_err());
        assert!(!g.mood.dark);
    }
    assert_eq!(g.world.flight.serial, 1);

    g.camera.p = vec2(-5.6, 4.65);
    aim(&mut g, wall.at);
    edit(
        &mut g,
        r#"wield("Flash",[rod("gold",[[0,0,0],[0,.2,0]],.02)],"blast(hit,2)")"#,
    );
    g.use_equipment();
    assert_eq!(g.world.flight.serial, 2, "{}", g.speech);
    assert!(g.world.flight.bursts[1].at.distance(wall.at) < 0.001);
}

#[test]
fn invented_orb_uses_live_guest_and_not_the_original_aim() {
    let mut g = aisle();
    edit(
        &mut g,
        r#"wield("Weather needle",[rod("gold",[[0,0,0],[0,.21,0]],.011),oval("amber",[0,.21,0],[.035,.03,.035])],
    "launch({speed:8,gravity:0,trail:'orb'}, 'w.snow=hit.who===\"Guest 9\" && hit.uses===0 ? .74:.13;')")"#,
    );
    g.use_equipment();
    assert_eq!(g.mood.snow, 0.);
    g.people[1].pos = vec2(-3., 0.);
    g.people[8].pos = vec2(0., 0.45);
    assert!(g.set.present[8]);
    for _ in 0..28 {
        g.step_flight();
    }
    assert_eq!(g.mood.snow, 0.74, "{}", g.speech);
    assert!(g.alive(1) && g.alive(8));
}

#[test]
fn shockwave_strikes_a_person_and_stops_at_an_intact_partition() {
    let mut g = aisle();
    edit(&mut g, "create('wall',18,3)");
    g.people[8].pos = vec2(18., 2.52);
    g.people[1].pos = vec2(18., 4.06);
    // A 4 m shock front reaches both actors but its 2.08 m fracture
    // radius cannot open the wall. Moving the wall must change that.
    edit(&mut g, "blast({x:18,y:0.96,z:5.3},4,.8)");
    assert!(!g.alive(1) && g.people[1].strike.is_some());
    assert!(g.alive(8));
    assert!(!g.world.flight.bursts[0].fractured);
    edit(
        &mut g,
        "removeProp('wall',18,3);blast({x:18,y:0.96,z:5.3},4,.8)",
    );
    assert!(!g.alive(8));
    advance(&mut g, 1.42);
    assert!(g.people[1].collapse > 0.99);
}

#[test]
fn a_clear_reticle_cannot_shoot_through_cover_outside_the_barrel() {
    for code in [
        r#"equip('pistol')"#,
        r#"wield("Tide",[box("metal",[0,0,0],[.06,.07,.7])],firearm({rate:9}),{length:.93})"#,
    ] {
        let mut g = aisle();
        edit(&mut g, code);
        let tip = g.outlet(g.player_camera()).unwrap().w_axis.truncate();
        let target = g.sightline(45.);
        let exposed = g.fire_line(tip, 45.);
        assert!(matches!(exposed.contact, crate::contact::Hit::Guest(1)));
        assert!(exposed.direction.dot((exposed.at - tip).normalize()) > 0.99999);
        let at = tip.lerp(target.at, 0.25);
        g.nav.solids.push(Solid::new(at, Vec3::splat(0.04)));
        assert!(matches!(
            g.sightline(45.).contact,
            crate::contact::Hit::Guest(1)
        ));
        assert!(matches!(
            g.fire_line(tip, 45.).contact,
            crate::contact::Hit::Surface(_)
        ));
        g.press_trigger();
        assert!(g.alive(1), "{code}: {}", g.speech);
    }
}

#[test]
fn reticle_and_shot_share_the_exit_chart_through_a_door() {
    for z in [4.2, 2.2] {
        let mut g = aisle();
        edit(&mut g, "portal([0,2,0],[3,0,90]);equip('pistol')");
        g.camera.p = vec2(0., z);
        g.people[1].pos = vec2(5., 0.);
        // The apparent target is straight ahead. The real guest is on
        // our right, visible only through the ninety-degree turn.
        aim(&mut g, vec3(0., 1.25, 0.));
        let (hit, target) = g.aimed_contact(45.);
        assert!(
            matches!(hit.contact, crate::contact::Hit::Guest(1)),
            "{hit:?}"
        );
        assert!(target.x.abs() < 0.001 && target.z < 0.3);
        let tip = g.outlet(g.player_camera()).unwrap().w_axis.truncate();
        let ray = g.fire_line(tip, 45.);
        assert!(
            matches!(ray.contact, crate::contact::Hit::Guest(1)) && ray.direction.x > 0.95,
            "{ray:?}"
        );
        g.press_trigger();
        assert!(!g.alive(1));
    }
}

#[test]
fn held_barrel_cannot_launch_through_cover() {
    let mut g = aisle();
    edit(
        &mut g,
        r#"wield("Tint",[rod("gold",[[0,0,0],[0,0,-.8]],.055)],"launch({speed:110},'w.snow=hit.kind===\"barrier\"?.68:.13')",{length:1.2})"#,
    );
    g.nav.solids.push(Solid::base(0., 4., 3., 3., 0.05));
    g.use_equipment();
    g.step_flight();
    assert_eq!(g.mood.snow, 0.68, "{}", g.speech);
}

#[test]
fn simultaneous_impacts_keep_the_hit_prop_even_after_the_first_removal() {
    for (neighbour, z) in [("gift", 3.), ("wall", 3.), ("wall", 3.001)] {
        let mut g = aisle();
        edit(
            &mut g,
            &format!("create('wall',18,{z});create('{neighbour}',18,6)"),
        );
        edit(
            &mut g,
            r#"for(let i=0;i<2;i++) launch({from:{x:18,y:1.2,z:4.2},to:{x:18,y:1.2,z:3},speed:60,gravity:0},`
                const p=hit.aimedProp;
                announce(w.news+p.name+p.z);
                removeProp(p.name,p.x,Math.round(p.z));
            `)"#,
        );
        advance(&mut g, 0.1);
        assert_eq!(g.mood.news, format!("wall{z}wall{z}"), "{}", g.speech);
        assert_eq!(g.mood.removed.len(), 1, "{neighbour}");
        assert_eq!(g.mood.removed[0].at(), vec2(18., z));
    }
}

#[test]
fn blocked_barrel_freezes_the_contact_before_the_first_step() {
    let mut g = aisle();
    g.camera.p = vec2(18., 3.6);
    aim(&mut g, vec3(18., 1.6, 3.));
    edit(&mut g, "create('wall',18,3);create('wall',18,6)");
    edit(
        &mut g,
        r#"wield("Gate",[rod("gold",[[0,0,0],[0,0,-.9]],.05)],
            "launch({},'const p=hit.aimedProp;announce(p.name+p.z);removeProp(p.name,p.x,p.z)')",{length:.9})"#,
    );
    g.use_equipment();
    edit(&mut g, "removeProp('wall',18,3)");
    g.step_flight();
    assert_eq!(g.mood.news, "wall3", "{}", g.speech);
    assert_eq!(g.mood.removed.len(), 1);
}

#[test]
fn a_replacement_at_the_same_address_does_not_inherit_an_impact() {
    let mut g = aisle();
    edit(&mut g, "create('wall',18,3);create('wall',18,6)");
    edit(
        &mut g,
        r#"const shot={from:{x:18,y:1.2,z:4.2},to:{x:18,y:1.2,z:3},speed:60,gravity:0};
           launch(shot,"removeProp('wall',18,3);moveProp('wall',18,6,18,3)");
           launch(shot,"const p=hit.aimedProp;announce(p.name+p.z);removeProp(p.name,p.x,p.z)")"#,
    );
    advance(&mut g, 0.1);
    assert_eq!(g.mood.news, "wall3", "{}", g.speech);
    assert_eq!(g.mood.removed.len(), 1);
}

#[test]
fn queued_launcher_uses_the_live_muzzle_and_aim_once() {
    let mut g = aisle();
    edit(
        &mut g,
        r#"wield("Fuse",[rod("gold",[[0,0,0],[0,0,-.8]],.055)],
            "inSeconds(1,`launch({trail:'jet',gravity:0},'announce(hit.who)')`)",{length:.9})"#,
    );
    let id = g.equipment.device.as_ref().unwrap().id;
    g.use_equipment();
    for _ in 0..59 {
        g.tick();
    }
    assert_eq!(g.equipment.report.illuminate(id), 0.);
    g.people[8].pos = vec2(1.2, 0.);
    aim(&mut g, vec3(1.2, 1.25, 0.));
    g.tick();
    let outlet = g.outlet(g.player_camera()).unwrap().w_axis.truncate();
    let light = g.world.flight.radiance(outlet).0;
    assert!(light.w > 0. && light.truncate().distance(outlet) < 0.001);
    assert!(g.equipment.report.illuminate(id) > 8.);
    assert_eq!(g.equipment.activations, 1);
    assert_eq!(g.equipment.device.as_ref().unwrap().uses, 1);
    g.equipment.tick();
    assert_ne!(g.equipment.report.kick(id), glam::Mat4::IDENTITY);
    for _ in 0..20 {
        g.step_flight();
    }
    assert_eq!(g.mood.news, "Guest 9", "{}", g.speech);
}

#[test]
fn queued_launcher_and_world_edits_never_borrow_another_barrel() {
    for source in ["queued", "world", "same rule"] {
        let mut g = aisle();
        let next = "wield('Fuse',[box('wood',[0,0,0],[.1,.1,1])],firearm(),{length:1.2})";
        let shot = "launch({trail:'jet',life:.05},'w.snow=.5')";
        if source == "world" {
            edit(&mut g, next);
            edit(&mut g, shot);
        } else {
            let action = if source == "queued" {
                format!("inSeconds(1,`{shot}`)")
            } else {
                format!("{next};{shot}")
            };
            edit(
                &mut g,
                &format!(r#"wield("Fuse",[rod("gold",[[0,0,0],[0,.18,0]],.014)],"{action}")"#),
            );
            g.use_equipment();
            if source == "queued" {
                edit(&mut g, next);
                advance(&mut g, 1.);
            }
        }
        let id = g.equipment.device.as_ref().unwrap().id;
        let muzzle = g.outlet(g.player_camera()).unwrap().w_axis.truncate();
        let light = g.world.flight.radiance(muzzle).0;
        assert!(
            light.w > 0. && light.truncate().distance(muzzle) > 0.2,
            "{source}"
        );
        assert_eq!(g.equipment.report.illuminate(id), 0., "{source}");
        advance(&mut g, 0.1);
        assert_eq!(g.mood.snow, 0.5, "{source}");
    }
}

#[test]
fn queued_launcher_respects_an_explicit_world_point() {
    let mut g = aisle();
    edit(
        &mut g,
        r#"wield("Relay",[rod("gold",[[0,0,0],[0,.18,0]],.014)],
            "if(hit.uses) inSeconds(1,`launch({from:{x:18,y:2,z:3},life:.05},'announce(String(hit.uses))')`); else w.dark=true")"#,
    );
    let id = g.equipment.device.as_ref().unwrap().id;
    g.use_equipment();
    advance(&mut g, 0.4);
    g.use_equipment();
    advance(&mut g, 1.);
    let at = vec3(18., 2., 3.);
    assert_eq!(g.world.flight.radiance(at).0.truncate(), at);
    assert_eq!(g.equipment.report.illuminate(id), 0.);
    advance(&mut g, 0.1);
    assert_eq!(g.mood.news, "1");
}

#[test]
fn launch_and_queue_validate_the_untrimmed_body_before_any_edit() {
    let mut g = aisle();
    for bad in [
        "launch({life:.05},' '.repeat(13000)+'w.snow=.5')",
        "launch({},'w.snow=.5'.padEnd(4097))",
        "launch({},'　'.repeat(1363)+'w.snow=.5')",
        "launch({},'w.snow=.5');edits[0].payload.onImpact='w.snow=.5'.padStart(4097)",
        "inSeconds(1,`launch({},' '.repeat(13000)+'w.snow=.5')`)",
        "inSeconds(1,' '.repeat(13000)+'w.snow=.5')",
        "deferred=[{when:{seconds:1},code:' '}]",
        "launch({trigger:{device:7,uses:9}},'w.snow=.5')",
        "launch({uses:9},'w.snow=.5')",
    ] {
        assert!(g.rule(&format!("w.dark=true;{bad}"), 0).is_err(), "{bad}");
        assert!(!g.mood.dark && g.queue.is_empty(), "{bad}");
    }
    edit(&mut g, "launch({life:.05},'w.snow=.5'.padEnd(4096))");
    advance(&mut g, 0.1);
    assert_eq!(g.mood.snow, 0.5);
}

#[test]
fn delayed_shots_keep_the_initiating_click_count() {
    for hand in ["drawn", "stowed", "unequipped", "swapped"] {
        let mut g = aisle();
        edit(
            &mut g,
            r#"wield("Counter",[rod("gold",[[0,.05,0],[0,.05,-.3]],.05)],
                "inSeconds(1,`launch({life:.1},'announce(w.news+hit.uses)')`)")"#,
        );
        let id = g.equipment.device.as_ref().unwrap().id;
        g.use_equipment();
        advance(&mut g, 0.4);
        g.use_equipment();
        match hand {
            "stowed" => g.equipment.toggle(),
            "unequipped" => edit(&mut g, "unequip()"),
            "swapped" => edit(&mut g, "equip('lantern')"),
            _ => {}
        }
        advance(&mut g, 1.2);
        assert_eq!(g.mood.news, "01", "{hand}: {}", g.speech);
        assert_eq!(g.equipment.report.emission(id).is_some(), hand == "drawn");
    }
}

#[test]
fn a_trigger_can_unequip_before_launch_without_losing_its_count() {
    let mut g = aisle();
    edit(
        &mut g,
        r#"wield("Bolt",[rod("gold",[[0,.05,0],[0,.05,-.3]],.05)],
            "if(hit.uses){unequip();launch({life:.1},'announce(String(hit.uses))')}else w.dark=true")"#,
    );
    g.use_equipment();
    advance(&mut g, 0.4);
    g.use_equipment();
    advance(&mut g, 0.2);
    assert_eq!(g.mood.news, "1", "{}", g.speech);
}

#[test]
fn impact_rules_cannot_chain_or_mutate_the_scene_on_a_bad_rule() {
    let mut g = aisle();
    for src in [
        "w.dark=true; launch({speed:Infinity},'w.dark=true')",
        "w.dark=true; launch({speed:999},'w.snow=.5')",
        "w.dark=true; launch({trail:'misspelt'},'w.snow=.5')",
        "w.dark=true; launch({},'not + valid ?')",
        "w.dark=true; blast({x:1,y:0,z:0},2,-1)",
        "w.dark=true; for(let i=0;i<6;i++)launch({},'w.dark=true')",
    ] {
        assert!(g.rule(src, 0).is_err(), "{src}");
        assert!(!g.mood.dark);
    }
    edit(
        &mut g,
        r#"launch({life:.1},"w.dark=true; launch({},'w.snow=1')")"#,
    );
    advance(&mut g, 0.22);
    assert!(
        !g.mood.dark && g.speech.contains("second flight"),
        "{}",
        g.speech
    );
}

#[test]
fn fire_follows_an_edited_panel_but_not_an_open_hole() {
    let mut g = aisle();
    edit(&mut g, "create('wall',18,3)");
    g.camera.p = vec2(18., 5.);
    let center = vec3(18., 1.24, 3.);
    aim(&mut g, center);
    let s = g.sightline(4.);
    let at = s.at;
    let js = format!("igniteSurface({})", s.brief(&g, 0));
    edit(&mut g, &js);
    assert!(g.world.fire.origin.unwrap().distance(at) < 0.004);
    edit(
        &mut g,
        "moveProp('wall',18,3,17,3);styleProp('wall',17,3,{yaw:45})",
    );
    let moved = g.world.fire.origin.unwrap();
    assert!(
        (moved.x - 17.).abs() < 0.25 && (moved.y - at.y).abs() < 0.02,
        "{moved:?}"
    );
    edit(&mut g, "fracture({x:17,y:1.2,z:3},1.7)");
    assert!(g.world.fire.origin.is_none() && !g.mood.fire);
}
#[test]
fn foam_hits_the_visible_wall_but_does_not_douse_through_it() {
    let mut g = aisle();
    edit(&mut g, "create('wall',18,3);equip('extinguisher')");
    for z in [1., 5.] {
        g.camera.p = vec2(18., z);
        aim(&mut g, vec3(18., 1.31, 3.));
        let s = g.sightline(3.);
        let js = format!("igniteSurface({})", s.brief(&g, 0));
        edit(&mut g, &js);
    }
    assert_eq!(g.world.fire.hot.len(), 2);
    g.use_equipment();
    assert_eq!(g.world.fire.hot.len(), 1);
    assert!(g.world.fire.origin.unwrap().z < 3.);
    edit(&mut g, "removeProp('wall',18,3)");
    assert!(!g.mood.fire);
}
#[test]
fn heat_requires_prolonged_contact_and_shared_space() {
    let mut g = aisle();
    edit(&mut g, "ignite(0,0,0)");
    for _ in 0..25 {
        g.track_fire(crate::game::DT);
    }
    assert!(!g.people[1].burning());
    for _ in 0..24 {
        g.track_fire(crate::game::DT);
    }
    assert!(g.people[1].burning());
    edit(&mut g, "douse('Julian')");
    for _ in 0..95 {
        g.track_fire(crate::game::DT);
    }
    assert!(!g.people[1].burning(), "damp clothes immediately reignited");
    edit(&mut g, "extinguish()");
    assert!(g.rule("ignite(1,2,4.3)", 1).is_err());
}

#[test]
fn a_muzzle_straddling_a_portal_is_not_a_point_blank_hit() {
    for z in [4.2, 3., 2.2] {
        let mut g = aisle();
        g.people[1].pos = vec2(7., -2.2);
        edit(&mut g, "portal([0,2,0],[0,7.8,180])");
        g.camera.p = vec2(0., z);
        g.camera.yaw = 0.;
        g.camera.pitch = 0.;
        g.cut_camera();
        edit(
            &mut g,
            r#"wield('Wormhole',[rod('gold',[[0,0,0],[0,0,-.9]],.05)],"launch({speed:8,gravity:0,life:.25},'w.snow=hit.z>4&&hit.seconds>.2?.5:.1')",{length:.9})"#,
        );
        g.use_equipment();
        for _ in 0..20 {
            g.step_flight();
        }
        assert_eq!(g.mood.snow, 0.5, "fired from {z}: {}", g.speech);
    }
}
#[test]
fn structural_capacity_does_not_cancel_the_pressure_wave() {
    let mut g = scene(SEED);
    for y in [0.68, 2.15, 3.68] {
        for sign in [-1., 1.] {
            for (x, z) in [(10., -5.), (10., 5.), (6., -8.), (6., 9.)] {
                edit(
                    &mut g,
                    &format!("fracture({{x:{},y:{y},z:{z}}},.77)", x * sign),
                );
            }
        }
    }
    assert_eq!(g.mood.breaches.len(), 24);
    let code = "const p={x:10,y:1.4,z:7};fracture(p,.45);blast(p,.8)";
    edit(&mut g, code);
    assert_eq!(g.world.flight.serial, 1);
    assert!(!g.world.flight.bursts[0].fractured);
    edit(&mut g, &format!("inSeconds(1,'{code}')"));
    advance(&mut g, 1.26);
    assert_eq!(g.world.flight.serial, 2);
    assert_eq!(g.mood.breaches.len(), 24);
}
#[test]
fn cold_front_starts_at_impact_without_instantly_painting_the_map() {
    let mut g = aisle();
    edit(
        &mut g,
        r#"create('wall',18,3);launch({from:{x:18,y:1.2,z:4.2},to:{x:18,y:1.2,z:3},speed:8,gravity:0,life:.65},"w.snow=1;timeScale(.25)")"#,
    );
    advance(&mut g, 0.08);
    assert!(g.world.snow.contact.is_none() && g.mood.snow == 0.);
    advance(&mut g, 0.15);
    let hit = g.world.snow.contact.unwrap();
    assert!(hit.origin.distance(vec3(18., 1.2, 3.)) < 0.24);
    assert!(g.mood.snow > 0.99 && g.world.snow.cover < 0.025);
    g.world.snow.step(&g.mood.weather(), 1., 0.63);
    let fresh = g.world.snow.cover;
    assert!(fresh > 0.024 && fresh < 0.35);
    // Reapplying the same weather on another target has its own visible
    // contact even when the global snow rate is already at the maximum.
    assert!(crate::data::Change::at_contact(&g, "const read = w.snow", true).is_err());
    assert!(crate::data::Change::at_contact(&g, "if(false){ w.snow=1 }", true).is_err());
    edit(
        &mut g,
        r#"launch({from:{x:17.25,y:1.2,z:4.2},to:{x:17.25,y:1.2,z:3},speed:12,gravity:0,life:.65},"w.snow=1")"#,
    );
    advance(&mut g, 0.64);
    let contacts: Vec<_> = g.world.snow.contacts().collect();
    assert_eq!(contacts.len(), 2);
    assert!((contacts[0].origin.x - 17.25).abs() < 0.10);
    assert_eq!(contacts[1].origin, hit.origin);
    edit(&mut g, "w.snow=0");
    for _ in 0..50 {
        g.world.snow.step(&g.mood.weather(), 1., 0.1);
    }
    assert_eq!(g.world.snow.cover, 0.);
    assert!(g.world.snow.contact.is_none());
}

#[test]
fn an_unfamiliar_automatic_has_no_name_dispatch_and_keeps_cadence() {
    let make = |label: &str| {
        let mut g = aisle();
        edit(
            &mut g,
            &format!(
                r#"wield("{label}",[box("wood",[0.,0.,0.],[.071,.08,.8],.008)],
            firearm({{rate:9,impulse:.72}}),{{length:.9,grip:[0,0,.22],muzzle:[0,0,-.4]}})"#
            ),
        );
        g
    };
    let mut g = make("London rain");
    let cam = g.player_camera();
    let initial = g.outlet(cam).unwrap().w_axis.truncate();
    assert_eq!(g.equipment.activations, 0);
    g.press_trigger();
    assert!(!g.alive(1));
    assert_eq!(g.equipment.activations, 1);
    let counter = &g.equipment.device.as_ref().unwrap().uses;
    assert_eq!(*counter, 1);
    assert_eq!(
        g.outlet(g.player_camera()).unwrap().w_axis.truncate(),
        initial
    );
    g.press_trigger();
    assert_eq!(g.equipment.activations, 1);
    advance(&mut g, 2. / 60.);
    assert!(g.player_camera().pitch > cam.pitch + 0.009);
    assert!((g.outlet(g.player_camera()).unwrap().w_axis.truncate() - initial).length() > 0.047);
    advance(&mut g, 57. / 60.);
    // Nine shots, despite 60/9 not being an integer number of steps.
    assert_eq!(g.equipment.activations, 9);
    g.release_trigger();
    advance(&mut g, 0.61);
    assert_eq!(g.equipment.activations, 9);
    drop(g);
    let mut slower = make("Kestrel");
    edit(&mut slower, "timeScale(.25)");
    slower.press_trigger();
    slower.advance(1.);
    assert_eq!(slower.equipment.activations, 3);
    slower.mode(Mode::Paused);
    slower.mode(Mode::Play);
    slower.advance(1.);
    assert_eq!(slower.equipment.activations, 3);
    slower.press_trigger();
    slower.equipment.toggle();
    slower.equipment.toggle();
    slower.advance(1.);
    assert_eq!(slower.equipment.activations, 4);
    slower.press_trigger();
    edit(&mut slower, "equip('lantern')");
    assert!(!slower.equipment.held);
    assert!(slower.equipment.active);
}

#[test]
fn trigger_parameters_are_checked_before_the_hand_or_room_changes() {
    let mut g = aisle();
    edit(&mut g, "equip('lantern')");
    for arg in [
        "rate:99",
        "rate:-1",
        "rate:.01",
        "impulse:0",
        "impulse:20",
        "other:1",
        "rate:'8'",
    ] {
        let rule = format!(
            "w.dark=true; wield('Bloom',[box('brass',[0,0,0],[.1,.1,1])],firearm({{{arg}}}),{{length:.85}})"
        );
        assert!(g.rule(&rule, 0).is_err(), "{arg}");
        assert!(!g.mood.dark && g.equipment.active);
    }
    edit(
        &mut g,
        "wield('Clock',[box('brass',[0,0,0],[.1,.1,1])],firearm())",
    );
    g.press_trigger();
    advance(&mut g, 0.54);
    assert_eq!(g.equipment.activations, 1);
}

#[test]
fn neither_a_remote_launch_nor_changing_tools_should_fire_the_new_barrel() {
    let mut g = aisle();
    let shot = "wield('New form',[box('wood',[0,0,0],[.1,.1,1])],firearm({rate:8}))";
    edit(&mut g, shot);
    let id = g.equipment.device.as_ref().unwrap().id;
    edit(
        &mut g,
        "launch({from:{x:3,y:2,z:3},to:{x:4,y:1,z:2},trail:'jet'},'w.dark=true')",
    );
    assert_eq!(g.equipment.report.illuminate(id), 0.);
    g.press_trigger();
    assert!(g.equipment.report.illuminate(id) > 8.);
    edit(&mut g, shot);
    let next = g.equipment.device.as_ref().unwrap().id;
    assert_ne!(id, next);
    assert_eq!(g.equipment.report.illuminate(next), 0.);
    advance(&mut g, 0.26);
    assert_eq!(g.equipment.activations, 1);
}

#[test]
fn projectile_trails_do_not_steal_a_scheduled_launch_slot() {
    let mut g = aisle();
    edit(
        &mut g,
        "inSeconds(1,`launch({life:.05},'announce(String(123))')`)",
    );
    advance(&mut g, 0.8);
    for _ in 0..3 {
        edit(
            &mut g,
            "for(let i=0;i<4;i++)launch({life:.05,trail:'none'},'w.dark=!w.dark')",
        );
    }
    assert!(g.rule("launch({},'w.snow=.75')", 0).is_err());
    advance(&mut g, 0.4);
    assert_eq!(g.mood.news, "123", "{}", g.speech);
}
#[test]
fn six_ricochets_in_a_narrow_gap_end_on_the_wall() {
    for speed in [20, 70, 120] {
        let mut g = aisle();
        edit(&mut g, "create('wall',18,3);create('wall',18,3.41)");
        edit(
            &mut g,
            &format!(
                "launch({{from:{{x:18,y:1.2,z:3.205}},to:{{x:18,y:1.2,z:3}},speed:{speed},life:1,bounces:6,gravity:0}},'announce(hit.kind)')"
            ),
        );
        advance(&mut g, 1.1);
        assert_eq!(g.mood.news, "room", "{speed} {}", g.speech);
    }
}
#[test]
fn a_replacement_in_the_same_spot_does_not_inherit_a_body() {
    for asset in ["gift", "candelabra"] {
        let mut g = aisle();
        edit(
            &mut g,
            &format!("create('{asset}',18,3);create('{asset}',18,6)"),
        );
        let second = g.mood.props.last().unwrap().clone();
        if asset == "candelabra" {
            assert!(g.world.tip(vec2(18., 3.), None, g.mood.gravity));
        }
        edit(
            &mut g,
            &format!("removeProp('{asset}',18,3);moveProp('{asset}',18,6,18,3)"),
        );
        if asset == "candelabra" {
            let stand = g
                .world
                .stands
                .iter()
                .find(|p| p.prop.at() == vec2(18., 3.))
                .unwrap();
            assert!(stand.upright);
            assert!(std::sync::Arc::ptr_eq(
                &stand.prop.instance,
                &second.instance
            ));
        } else {
            edit(
                &mut g,
                r#"launch({from:{x:18,y:1.45,z:4.2},to:{x:18,y:1.45,z:3},speed:60,gravity:0},'const p=hit.aimedProp;removeProp(p.name,p.x,p.z);')"#,
            );
            advance(&mut g, 0.1);
            assert!(
                !g.mood
                    .props
                    .iter()
                    .any(|p| std::sync::Arc::ptr_eq(&p.instance, &second.instance)),
                "{}",
                g.speech
            );
        }
    }
}

#[test]
fn a_short_beam_can_reach_one_metre_past_a_long_barrel() {
    let mut g = aisle();
    edit(
        &mut g,
        r#"wield('Probe',[rod('brass',[[0,0,0],[0,0,-1.4]],.025)],
        "if(hit.who) stasis(hit)",{length:1.4,muzzle:[0,0,-1.4],beam:{range:1}})"#,
    );
    let eye = xz(g.camera.p, g.camera.eye);
    let tip = g.outlet(g.player_camera()).unwrap().w_axis.truncate();
    let (end, landed) = g.view().beam_target.unwrap();
    assert!(!landed && (end.distance(tip) - 1.).abs() < 0.002);
    assert!(end.distance(eye) > 1.35);
    g.people[1].pos = vec2(0., end.z + 0.1);
    let (target, landed) = g.view().beam_target.unwrap();
    assert!(landed && target.distance(tip) < 1., "{tip:?} {target:?}");
    g.use_equipment();
    assert!(g.people[1].frozen(), "{}", g.speech);
}

#[test]
fn generated_beam_and_click_agree_about_range_cover_and_stowing() {
    let mut g = aisle();
    let equip = |settings: &str| {
        format!(
            r#"wield('Lamp',[rod('brass',[[0,0,0],[0,0,-.32]],.025)],
    "if(hit.who)stasis(hit)",{{length:.32,muzzle:[0,0,-.32],beam:{settings}}})"#
        )
    };
    for settings in [
        "{power:5}",
        "{angle:-1}",
        "{range:65}",
        "{color:0}",
        "{arbitrary:1}",
    ] {
        assert!(g.rule(&equip(settings), 0).is_err(), "{settings}");
        assert!(g.view().beam_target.is_none());
    }
    edit(&mut g, &equip("{range:1}"));
    let tip = g.outlet(g.player_camera()).unwrap().w_axis.truncate();
    let (end, landed) = g.view().beam_target.unwrap();
    assert!(!landed);
    assert!((end.distance(tip) - 1.).abs() < 0.002);
    g.use_equipment();
    assert!(!g.people[1].frozen());
    edit(&mut g, &equip("true"));
    let (target, landed) = g.view().beam_target.unwrap();
    assert!(landed);
    assert!(target.z.abs() < 0.46, "{target:?}");
    assert!(g.world_brief().contains("\"lit\":true"));
    g.equipment.toggle();
    assert!(g.view().beam_target.is_none());
    assert!(g.world_brief().contains("\"lit\":false"));
    g.equipment.toggle();
    g.use_equipment();
    assert!(g.people[1].frozen(), "{}", g.speech);
    assert!(!g.people[0].frozen());
    g.camera.p = vec2(18., 3.6);
    aim(&mut g, vec3(18., 1.6, 3.));
    edit(&mut g, "create('wall',18,3)");
    assert!(
        g.view().beam_target.is_none(),
        "a tool through cover must go dark"
    );
}

mod strokes;
