//! Use the GPUI input path, with real Jolt bodies at normal gameplay scale.
use crate::{
    data::{bearing, xz},
    game::Game,
};
use glam::{Vec2, Vec3, Vec3Swizzles, vec2, vec3};
fn room() -> Game {
    let mut g = Game::new(613998).unwrap();
    g.start();
    g.automatic = false;
    g.set.present.fill(false);
    g.camera.p = vec2(0., 5.6);
    g.camera.eye = 1.63;
    g.cut_camera();
    g
}
fn point(g: &mut Game, eye: Vec2, target: Vec3) {
    g.camera.p = eye;
    let d = target - xz(eye, g.camera.eye);
    g.camera.yaw = bearing(-d.xz());
    g.camera.pitch = (d.y / d.length()).asin();
    g.cut_camera()
}
fn roll(g: &mut Game, n: usize) {
    for _ in 0..n {
        g.tick()
    }
}
const SEED: &str = "loose(craft('Bean',0,4.35,[oval('glass#33cca0',[0,0.12,0],[0.24,0.24,0.24])]),{mass:0.55,collider:'sphere'})";
fn setup() -> Game {
    let mut g = room();
    g.rule(SEED, 0).unwrap();
    roll(&mut g, 16);
    point(&mut g, vec2(0., 5.6), vec3(0., 0.12, 4.35));
    g
}
fn pos(g: &Game) -> Vec3 {
    g.world
        .bodies
        .iter()
        .find(|b| b.prop.name() == "Bean")
        .unwrap()
        .center()
}
#[test]
fn pickup_redirect_and_release_one_real_body() {
    let mut g = setup();
    let origin = pos(&g);
    assert!(g.grip_hint().is_some());
    assert!(g.operate());
    assert!(g.trigger_ready());
    point(&mut g, vec2(0.05, 5.6), vec3(0.05, 1.55, 0.35));
    roll(&mut g, 45);
    let raised = pos(&g);
    assert!(
        g.carrying() && raised.y > 1.1 && raised.y < 1.6,
        "{origin:?} -> {raised:?}"
    );
    let grip = g.world.grip.unwrap();
    g.rule("styleProp('Bean',0,4,{color:0xffc300});w.snow=0.1", 0)
        .unwrap();
    assert_eq!(g.world.grip.unwrap().id, grip.id);
    let n = g.world.bodies.len();
    g.press_trigger();
    assert!(!g.carrying() && !g.trigger_ready());
    assert_eq!(n, g.world.bodies.len());
    let (v, _) = g.world.engine.velocity(grip.id);
    assert!(v.z < -8., "{v:?}");
    roll(&mut g, 16);
    assert!(pos(&g).z < raised.z - 1., "{raised:?} -> {:?}", pos(&g));
}
#[test]
fn a_drop_does_not_fire_and_reequipping_leaves_gravity_in_charge() {
    let mut g = setup();
    g.rule("equip('pistol')", 0).unwrap();
    assert!(g.operate());
    assert!(!g.equipment.ready());
    point(&mut g, vec2(0., 5.6), vec3(0., 1.5, 0.2));
    roll(&mut g, 42);
    let y = pos(&g).y;
    assert!(y > 1.1);
    g.toggle_item();
    assert!(g.equipment.ready() && !g.carrying());
    roll(&mut g, 24);
    assert!(pos(&g).y < y - 0.4);
    assert_eq!(g.equipment.activations, 0);
    let body = pos(&g);
    point(&mut g, vec2(0., 5.6), body);
    assert!(g.operate());
    assert!(g.operate());
    assert!(!g.carrying());
}
#[test]
fn isolated_layer_identity_not_a_name_or_reused_slot() {
    let mut g = setup();
    assert!(g.operate());
    g.rule("removeProp('Bean',0,4)", 0).unwrap();
    assert!(!g.carrying());
    g.quick_effect("undo").unwrap().unwrap();
    assert!(!g.carrying());
    assert!(g.operate());
    g.crossings += 1;
    g.tick();
    assert!(!g.carrying());
}
#[test]
fn reject_occluded_and_distant_grabs() {
    let mut g = setup();
    point(&mut g, vec2(0., 7.9), vec3(0., 0.12, 4.35));
    assert!(!g.operate());
    g.rule(
        "craft('Shield',0,4.9,[box('wood',[0,1,0],[0.8,2,0.12])])",
        0,
    )
    .unwrap();
    point(&mut g, vec2(0., 5.6), vec3(0., 0.12, 4.35));
    assert!(!g.operate());
}
#[test]
fn native_velocity_changes_are_bounded_and_reject_stale_keys() {
    let g = setup();
    let b = g
        .world
        .bodies
        .iter()
        .find(|b| b.prop.name() == "Bean")
        .unwrap();
    let e = &g.world.engine;
    let v = e.velocity(b.id);
    assert!(!e.nudge(-1, Vec3::X, Vec3::ZERO));
    assert!(!e.nudge(b.id, Vec3::NAN, Vec3::ZERO));
    assert!(!e.nudge(b.id, Vec3::ZERO, Vec3::Y * 900.));
    assert_eq!(e.velocity(b.id), v);
}

#[test]
fn architect_presents_a_throwable_in_the_current_players_hand() {
    let mut g = room();
    let count = g.world.bodies.len();
    let line = "holdHere('Pearl',[oval('glass#2266BB',[0,.12,0],[.24,.24,.24])],{mass:3,collider:'sphere'})";
    g.rule(line, 0).unwrap();
    assert!(g.carrying());
    assert_eq!(g.world.bodies.len(), count + 1);
    roll(&mut g, 20);
    assert!(g.carrying());
    let grip = g.world.grip.unwrap();
    assert!(g.throw_carried());
    let (v, _) = g.world.engine.velocity(grip.id);
    let forward = -g.player_camera().lens().z_axis.truncate();
    assert!(v.dot(forward) > 7.);
    assert_eq!(g.world.bodies.len(), count + 1);
    g.quick_effect("undo").unwrap().unwrap();
    assert_eq!(g.world.bodies.len(), count);
    g.quick_effect("redo").unwrap().unwrap();
    assert_eq!(g.world.bodies.len(), count + 1);
    assert!(!g.carrying());
}
#[test]
fn grip_validation_rejects_stale_slots_and_duplicate_actions_atomically() {
    let mut g = room();
    let count = g.world.bodies.len();
    for line in [
        "edits.push({kind:'grip',slot:999});w.snow=.4",
        "holdHere('Box',[box('wood',[0,.1,0],[.2,.2,.2])]);equip('pistol')",
        "const p=holdHere('Box',[box('wood',[0,.1,0],[.2,.2,.2])]);p.x+=4",
        "const p=holdHere('Box',[box('wood',[0,.1,0],[.2,.2,.2])]);p.loose=null",
        "holdHere('Box',[box('wood',[0,.1,0],[.2,.2,.2])]);w.props.pop()",
    ] {
        let old = g.mood.clone();
        assert!(g.rule(line, 0).is_err(), "{line}");
        assert!(!g.carrying() && !g.equipment.ready());
        assert_eq!(g.world.bodies.len(), count);
        assert_eq!(g.mood, old);
    }
}
#[test]
fn one_push_starts_a_chain_in_the_measured_layout() {
    let mut g = room();
    g.rule("const a=buildGroup(Array.from({length:8},(_,i)=>({name:'Fin '+i,parts:[box('wood',[0,.12,0],[.075,.24,.028],.003)],at:[(i-3.5)*.12,0],yaw:90,loose:true})),{yaw:90});tipToward(a[0],a[1]);",0).unwrap();
    let last = |g: &Game| {
        g.world
            .bodies
            .iter()
            .find(|b| b.prop.name() == "Fin 7")
            .unwrap()
            .center()
    };
    let start = last(&g);
    roll(&mut g, 2);
    assert!(last(&g).distance(start) < 0.035);
    roll(&mut g, 76);
    let end = last(&g);
    assert!(
        end.y < start.y - 0.036 && end.xz().distance(start.xz()) > 0.055,
        "{start:?} -> {end:?}"
    );
}

const PEARL: &str =
    "holdHere('Pearl',oval('glass',[0,.12,0],[.24,.24,.24]),{mass:1,collider:'sphere'})";

#[test]
fn replace_the_carried_body_in_the_same_edit() {
    let mut g = room();
    g.rule(PEARL, 0).unwrap();
    roll(&mut g, 24);
    let original = g.world.grip.unwrap().id;
    let count = g.world.bodies.len();
    let line = "holdHere('Cube',box('wood',[0,.1,0],[.2,.2,.2]))";
    let error = g.rule(line, 0).unwrap_err().to_string();
    assert!(error.contains("drop"), "{error}");
    assert_eq!(g.world.grip.unwrap().id, original);
    g.rule(&format!("clearProps(); {line}"), 0).unwrap();
    assert_eq!(g.world.bodies.len(), count);
    assert_ne!(g.world.grip.unwrap().id, original);
    assert_eq!(g.world.bodies.last().unwrap().prop.name(), "Cube");
    roll(&mut g, 15);
    assert!(g.throw_carried());
}

#[test]
fn queued_pickup_checks_the_hand_at_release() {
    let mut g = room();
    g.rule(PEARL, 0).unwrap();
    roll(&mut g, 20);
    g.rule(
        r#"inSeconds(1,"holdHere('Ring',box('wood',[0,.1,0],[.2,.2,.2]))")"#,
        0,
    )
    .unwrap();
    assert!(g.toggle_grip());
    g.camera.p = vec2(0., 3.3);
    g.cut_camera();
    roll(&mut g, 76);
    assert!(g.carrying(), "{}", g.latest);
    let b = g
        .world
        .bodies
        .iter()
        .find(|b| b.id == g.world.grip.unwrap().id)
        .unwrap();
    assert_eq!(b.prop.name(), "Ring");
    assert!(b.center().distance(g.grip_site()) < 0.5);
}

#[test]
fn switch_to_an_exterior_view_without_a_stale_throw() {
    let mut g = room();
    g.rule(PEARL, 0).unwrap();
    roll(&mut g, 12);
    assert!(g.trigger_ready());
    g.rule("roam('outside')", 0).unwrap();
    assert!(g.excursion.is_some());
    assert!(!g.carrying() && !g.trigger_ready());
    assert!(g.grip_hint().is_none());
}

#[test]
fn handhelds_work_on_a_high_deck_and_reject_invalid_options() {
    let mut g = room();
    assert!(
        g.rule("holdHere('Bad',box('wood',[0,.1,0],[.2,.2,.2]),null)", 0)
            .is_err()
    );
    g.feet = 4.25;
    g.camera.eye = g.feet + 1.63;
    g.cut_camera();
    assert!(g.grip_site().y > 4.);
    g.rule(PEARL, 0).unwrap();
    assert!(g.carrying());
    assert!(g.world.bodies.last().unwrap().center().y > 4.);
}

#[test]
fn tip_toward_rejects_independent_sites_before_measuring_placeholder_positions() {
    let mut g = room();
    let before = g.mood.clone();
    let e=g.rule("const a=loose(buildHere('Fin', [box('wood',[0,.12,0],[.075,.24,.028])]));const b=craft('Post',2,4,[box('wood',[0,.12,0],[.1,.24,.1])]);tipToward(a,b)",0).unwrap_err();
    assert!(e.to_string().contains("buildGroup"), "{e}");
    assert!(g.mood == before);
}
