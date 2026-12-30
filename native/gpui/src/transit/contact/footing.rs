use super::*;
use glam::vec2;

fn scene() -> Game {
    let mut g = Game::new(613998).unwrap();
    g.start();
    g
}

#[test]
fn occupied_redo_waits_until_the_player_steps_clear() {
    let mut g = scene();
    let stone = "animate('Stone',box('stone',[0,1.4,0],[1.2,2.8,1.2]),[1.2,7.5])";
    g.rule(stone, 0).unwrap();
    let original = g.fleet.clone();
    g.tick();
    g.quick_effect("undo").unwrap().unwrap();
    g.tick();
    g.input.right = 1.;
    for _ in 0..13 {
        g.tick();
    }
    g.input.right = 0.;
    for _ in 0..12 {
        g.tick();
    }
    let at = g.camera.p;
    assert!(original.blocked(at, g.feet));
    let before = g.mood.clone();
    assert!(g.quick_effect("redo").unwrap().is_err());
    assert_eq!(g.camera.p, at);
    assert_eq!(g.mood, before);
    assert!(!g.fleet.active());
    g.camera.p = vec2(0., 7.5);
    g.quick_effect("redo").unwrap().unwrap();
    assert!(g.fleet.blocked(at, 0.));
}

#[test]
fn solid_joints_and_later_copies_respect_present_guests_on_their_floor() {
    let mut g = scene();
    g.set.present.fill(false);
    g.people[1].pos = vec2(0., 3.);
    g.people[1].floor = 2.;
    let rule = "animate('Pair',joint(box('metal',[0,.2,0],[1,.4,1]),{solid:true}),
        [[0,2,3],[0,2,7]],{count:2,spacing:2,speed:0,ground:false})";
    g.rule(rule, 0).unwrap();
    assert!(g.fleet.blocked(g.people[1].pos, 2.));
    g.rule("eraseMotion('Pair')", 0).unwrap();
    g.set.present[1] = true;
    assert!(g.quick_effect("undo").unwrap().is_err());
    assert!(!g.fleet.active());
    g.people[1].floor = 0.;
    g.quick_effect("undo").unwrap().unwrap();
    assert!(g.fleet.active());
}

#[test]
fn raised_props_respect_the_body_on_its_floor() {
    let mut g = scene();
    g.set.present.fill(false);
    let pos = vec2(0., 3.);
    g.people[1].pos = pos;
    g.people[1].floor = 2.;
    g.set.present[1] = true;
    let raised = "create('obelisk',0,3);styleProp('obelisk',0,3,{lift:2})";
    let before = g.mood.clone();
    assert!(g.rule(&format!("w.dark=true;{raised}"), 0).is_err());
    assert_eq!(g.mood, before);
    g.set.present[1] = false;
    g.camera.p = pos;
    g.feet = 2.;
    assert!(g.rule(raised, 0).is_err());
    g.feet = 0.;
    g.rule(raised, 0).unwrap();
    assert!(g.nav.clear(pos) && !g.nav.player(pos, 2.));

    // Existing contact must not veto an unrelated restage or mask a new hit.
    g.camera.p = vec2(0., 7.5);
    g.set.present[1] = true;
    g.rule("w.gravity=.5", 0).unwrap();
    assert!(g.rule("styleProp('obelisk',0,3,{lift:2.1})", 0).is_err());
}

const FLAT: &str = "landscape({relief:0,river:0,town:0,forest:0,rocks:0,water:-10})";
const WALL: &str = "animate('Wall',box('stone',[0,1,0],[1,2,1]),[0,-50])";

#[test]
fn fresh_landings_have_no_prior_contacts_even_during_a_refit() {
    let mut g = scene();
    g.rule(&format!("{FLAT};{WALL}"), 0).unwrap();
    let before = g.mood.clone();
    assert!(g.rule("w.dark=true;roam(0,-50)", 0).is_err());
    assert_eq!(g.mood, before);
    assert!(g.excursion.is_none());
    g.rule("roam(4,-50)", 0).unwrap();
    assert!(
        g.rule("animate('Bench','bench',[6,-50]);roam(0,-50)", 0)
            .is_err()
    );
    assert_eq!(g.mood, before);
    assert_eq!(g.viewpoint().p, vec2(4., -50.));
    g.rule("eraseMotion('Wall');roam(0,-50)", 0).unwrap();
    assert_eq!(g.viewpoint().p, vec2(0., -50.));
}

#[test]
fn outdoor_landings_need_headroom_above_the_support() {
    let mut g = scene();
    g.rule(
        &format!(
            "{FLAT};
             animate('Step',box('wood',[0,.1,0],[2,.2,2]),[0,-50]);
             animate('Beam',box('metal',[0,1.95,0],[2,.2,2]),[0,-50])"
        ),
        0,
    )
    .unwrap();
    assert!(g.rule("roam(0,-50)", 0).is_err());
    assert!(g.excursion.is_none());
    g.rule("eraseMotion('Beam');roam(0,-50)", 0).unwrap();
    assert!((g.excursion.as_ref().unwrap().feet - 0.2).abs() < 0.001);
}

#[test]
fn compound_edits_check_the_actual_outdoor_landing_and_the_hotel_body() {
    let mut g = scene();
    let before = g.mood.clone();
    assert!(g.rule(&format!("{FLAT};roam(0,-50);{WALL}"), 0).is_err());
    assert_eq!(g.mood, before);
    assert!(g.excursion.is_none());
    g.rule(&format!("{FLAT};roam(0,-50)"), 0).unwrap();
    assert!(g.rule(WALL, 0).is_err());
    assert!(g.rule("animate('Cab','car',[0,7.5])", 0).is_err());
    g.rule(&format!("{WALL};roam(4,-50)"), 0).unwrap();
    assert_eq!(g.viewpoint().p, vec2(4., -50.));
    g.quick_effect("undo").unwrap().unwrap();
    g.rule("roam(0,-50)", 0).unwrap();
    assert!(g.quick_effect("redo").unwrap().is_err());
    g.rule("roam(4,-50)", 0).unwrap();
    g.quick_effect("redo").unwrap().unwrap();
    assert!(g.fleet.active());
}

#[test]
fn retimes_preserve_existing_contacts_but_reject_a_new_solid() {
    let mut g = scene();
    g.set.present.fill(false);
    g.rule(
        "animate('Existing',box('wood',[0,1,0],[1,2,1]),[0,3]);
         animate('Mist','car',[0,3],{solid:false})",
        0,
    )
    .unwrap();
    g.camera.p = vec2(0., 3.);
    assert!(g.fleet.blocked(g.camera.p, 0.));
    g.rule(
        "retime('Existing',{speed:1});animate('Extra','bench',[5,5]);
         reshapeMotion('Existing', parts=>{parts.push(box('metal',[3,1,0],[1,2,1]))})",
        0,
    )
    .unwrap();
    let before = g.mood.clone();
    for change in [
        "retime('Mist',{solid:true})",
        "reshapeMotion('Existing',parts=>{parts.push(box('metal',[.2,1,0],[1,2,1]))})",
    ] {
        assert!(g.rule(&format!("w.dark=true;{change}"), 0).is_err());
        assert_eq!(g.mood, before);
    }
    g.rule(
        "eraseMotion('Existing');retime('Mist',{solid:true,route:[4,3]})",
        0,
    )
    .unwrap();
    assert!(!g.fleet.blocked(g.camera.p, 0.));
}

#[test]
fn an_outdoor_terrain_edit_checks_the_new_ground_and_can_return_inside() {
    let mut g = scene();
    g.rule(&format!("{FLAT};roam(0,-50)"), 0).unwrap();
    let before = g.viewpoint().eye;
    let raise = "sculpt(0,-50,15,9)";
    assert!(g.rule(&format!("{raise};{WALL}"), 0).is_err());
    assert_eq!(g.viewpoint().eye, before);
    g.rule(raise, 0).unwrap();
    assert!(g.viewpoint().eye > before + 2.);
    g.rule(&format!("returnInside();{WALL}"), 0).unwrap();
    assert!(g.excursion.is_none());
}

#[test]
fn queued_placements_check_occupancy_only_on_release() {
    let mut g = scene();
    let request = r#"inSeconds(1,"animate('Gate',box('metal',[0,1,0],[1,2,1]),[0,7.5])")"#;
    g.rule(request, 0).unwrap();
    g.camera.p.x = 2.;
    g.advance(1.);
    assert!(g.fleet.active());
    g.rule("clearMotion()", 0).unwrap();
    g.rule(request, 0).unwrap();
    g.camera.p.x = 0.;
    g.advance(1.);
    assert!(!g.fleet.active() && g.queue.is_empty());
}
