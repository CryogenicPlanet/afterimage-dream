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
        g.people[i].pos = vec2(7. + 0.02 * i as f32, -3.);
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
    advance(&mut g, 0.55);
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
