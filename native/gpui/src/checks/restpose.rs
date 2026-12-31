//! Focused regression tests for bounded actuator undo/redo and parked
//! mounted-motion pose restoration, while preserving live clock semantics
//! for unrelated and continuous motion.
use super::*;
use glam::vec3;

fn hall() -> Game {
    let mut g = scene(613998);
    g.automatic = false;
    g.camera.p = vec2(0., 5.2);
    for (i, p) in g.people.iter_mut().enumerate() {
        p.pos = vec2(7. + 0.022 * i as f32, -2.2);
        p.route.clear();
        p.directed = 120.;
        p.next = 120.;
    }
    focus(&mut g, 0., 1.2, 3.3);
    g
}

fn focus(g: &mut Game, x: f32, y: f32, z: f32) {
    let d = vec3(x, y, z) - xz(g.camera.p, g.camera.eye);
    g.camera.yaw = bearing(vec2(-d.x, -d.z));
    g.camera.pitch = (d.y / d.length()).asin();
    g.cut_camera();
}

const KNOB: &str = r#"const p=craft("Switch",0,3.3,[
    box("wood",[0,.55,0],[.22,1.1,.23]),
    box("brass",[0,1.2,0],[.38,.24,.28])
]);"#;

const LEVER: &str = r#"
  const p=craft('Base',0,3.3,[box('wood',[0,.1,0],[.3,.2,.2])]);
  animate('Lever',[box('brass',[0,1.2,0],[.6,.33,.22])],[p.x,0,p.z],{solid:false,mount:p});
  interact(p,{label:'Base control',onUse:"self.state++",onHit:"self.state++"});
"#;

fn state(g: &Game) -> u16 {
    g.mood
        .props
        .iter()
        .find_map(|p| p.mechanism.as_ref())
        .unwrap()
        .state
}

fn pos_y(g: &Game, name: &str) -> f32 {
    g.fleet
        .summary()
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["name"] == name)
        .unwrap()["position"][1]
        .as_f64()
        .unwrap() as f32
}

#[test]
fn gate_undo_restores_closed_pose_and_stays_operable_across_undo_redo() {
    let mut g = hall();
    edit(
        &mut g,
        &format!(
            r#"{KNOB}
    animate("Screen",[box("metal",[0,1,0],[2,2,.12])],[[1.6,0,2.4],[1.6,2.5,2.4]],{{speed:0,ground:false,face:false,solid:true}})
    interact(p,{{label:"Lift",onUse:"self.state^=1;retime('Screen',self.state?1.8:-1.8)"}})"#
        ),
    );
    let closed = |g: &Game| g.fleet.blocked(vec2(1.6, 2.4), 0.);
    assert!(closed(&g));
    assert!(g.use_fixture());
    advance(&mut g, 1.6);
    assert_eq!(state(&g), 1);
    assert!(!closed(&g));

    // Undo open -> state returns 0 and live gate returns closed.
    g.replay_edit(false, true).unwrap();
    assert_eq!(state(&g), 0);
    assert!(closed(&g));

    // Next activation must open the gate again (not a no-op).
    let was_closed = closed(&g);
    assert!(g.use_fixture());
    advance(&mut g, 1.6);
    assert_eq!(state(&g), 1);
    assert_ne!(was_closed, closed(&g));

    // Close, then undo close -> immediately open matching state=1; immediate E closes it.
    assert!(g.use_fixture());
    advance(&mut g, 1.6);
    assert_eq!(state(&g), 0);
    assert!(closed(&g));
    g.replay_edit(false, true).unwrap();
    assert_eq!(state(&g), 1);
    assert!(!closed(&g));

    // Redo close -> closed again; undo -> open again; E -> closes.
    g.replay_edit(true, true).unwrap();
    assert_eq!(state(&g), 0);
    assert!(closed(&g));
    g.replay_edit(false, true).unwrap();
    assert_eq!(state(&g), 1);
    assert!(!closed(&g));
    assert!(g.use_fixture());
    advance(&mut g, 1.6);
    assert_eq!(state(&g), 0);
    assert!(closed(&g));
}

#[test]
fn gate_undo_rejects_atomically_when_player_occupies_restored_gateway() {
    let mut g = hall();
    edit(
        &mut g,
        &format!(
            r#"{KNOB}
    animate("Screen",[box("metal",[0,1,0],[2,2,.12])],[[1.6,0,2.4],[1.6,2.5,2.4]],{{speed:0,ground:false,face:false,solid:true}})
    interact(p,{{label:"Lift",onUse:"self.state^=1;retime('Screen',self.state?1.8:-1.8)"}})"#
        ),
    );
    let closed = |g: &Game| g.fleet.blocked(vec2(1.6, 2.4), 0.);
    assert!(g.use_fixture());
    advance(&mut g, 1.6);
    assert!(!closed(&g));

    // Step into the open gateway: undo must refuse to drop the solid gate on the player.
    g.camera.p = vec2(1.6, 2.4);
    assert!(g.replay_edit(false, true).is_err());
    assert_eq!(state(&g), 1);
    assert!(!closed(&g));

    // Step clear: the same undo now succeeds and restores both state and gate.
    g.camera.p = vec2(0., 5.2);
    g.replay_edit(false, true).unwrap();
    assert_eq!(state(&g), 0);
    assert!(closed(&g));
}

#[test]
fn paused_lift_preserves_pose_across_remove_restore_and_history_undo() {
    let mut g = hall();
    edit(&mut g, LEVER);
    edit(&mut g, "retime('Lever',{lift:2,seconds:2})");
    advance(&mut g, 1.);
    edit(&mut g, "retime('Lever',{rate:0})");
    let before = g.fleet.summary()[0]["position"].clone();
    assert!((pos_y(&g, "Lever") - 2.2).abs() < 0.01, "{before}");

    // Remove, do an unrelated edit, then restore via undoRemoval().
    edit(&mut g, "removeProp('Base',0,3.3)");
    assert!(!g.fleet.active());
    edit(&mut g, "w.dark=true");
    edit(&mut g, "undoRemoval()");
    assert_eq!(g.fleet.summary()[0]["position"], before);

    // Undo undoRemoval() and undo w.dark and undo removeProp() via Z: still at 2.2.
    g.replay_edit(false, true).unwrap();
    assert!(!g.fleet.active());
    g.replay_edit(false, true).unwrap();
    g.replay_edit(false, true).unwrap();
    assert_eq!(g.fleet.summary()[0]["position"], before);

    // Redo removeProp() then undo again: still preserved.
    g.replay_edit(true, true).unwrap();
    assert!(!g.fleet.active());
    g.replay_edit(false, true).unwrap();
    assert_eq!(g.fleet.summary()[0]["position"], before);

    // Resuming finishes the remaining 1s slide smoothly instead of snapping.
    edit(&mut g, "retime('Lever',{rate:1})");
    assert_eq!(g.fleet.summary()[0]["position"], before);
    advance(&mut g, 0.5);
    let mid = pos_y(&g, "Lever");
    assert!(mid > 2.3 && mid < 3.1, "expected smooth slide, got {mid}");
    advance(&mut g, 0.6);
    assert!((pos_y(&g, "Lever") - 3.2).abs() < 0.005);

    // Undoing the resume restores the paused mid-slide pose (rate=0, y=2.2).
    g.replay_edit(false, true).unwrap();
    assert_eq!(g.fleet.summary()[0]["position"], before);
}

#[test]
fn paused_lift_restore_with_retime_or_relocate_starts_from_paused_height() {
    let mut g = hall();
    edit(&mut g, LEVER);
    edit(&mut g, "retime('Lever',{lift:2,seconds:2})");
    advance(&mut g, 1.);
    edit(&mut g, "retime('Lever',{rate:0})");
    let paused_y = pos_y(&g, "Lever");
    assert!((paused_y - 2.2).abs() < 0.01);

    // Relocate during restore: keeps paused height at the new X.
    edit(&mut g, "removeProp('Base',0,3.3)");
    edit(&mut g, "undoRemoval();moveProp('Base',0,3.3,1,3.3)");
    let pos = g.fleet.summary()[0]["position"].clone();
    assert!((pos[0].as_f64().unwrap() - 1.0).abs() < 1e-4, "{pos}");
    assert!(
        (pos[1].as_f64().unwrap() as f32 - paused_y).abs() < 1e-4,
        "{pos}"
    );

    // Reverse lift during restore: starts lowering from paused height (1.0), not target (2.0).
    edit(&mut g, "removeProp('Base',1,3.3)");
    edit(
        &mut g,
        "undoRemoval();retime('Lever',{lift:0,seconds:1,rate:1})",
    );
    assert!((pos_y(&g, "Lever") - paused_y).abs() < 1e-4);
    advance(&mut g, 0.5);
    let mid = pos_y(&g, "Lever");
    assert!((mid - 1.7).abs() < 0.02, "expected 1.7, got {mid}");
}

#[test]
fn paused_mounted_drive_survives_removal_and_undo() {
    let mut g = hall();
    edit(
        &mut g,
        r#"
        const p=craft('Base',0,3.3,[box('wood',[0,.1,0],[.3,.2,.2])]);
        animate('Dial',joint(box('brass',[0,.9,0],[.12,.8,.12]),{pivot:[0,.5,0],axis:[0,0,1],spin:90}),[p.x,0,p.z],{solid:false,mount:p,rate:1});
        "#,
    );
    advance(&mut g, 0.5);
    edit(&mut g, "retime('Dial',{rate:0})");
    let before = g.fleet.summary()[0]["position"].clone();
    edit(&mut g, "removeProp('Base',0,3.3)");
    edit(&mut g, "undoRemoval()");
    assert_eq!(g.fleet.summary()[0]["position"], before);
}

#[test]
fn pinned_lift_gate_undoes_cleanly() {
    // Pinned lift gate: open -> close -> undo immediately re-opens, immediate E closes.
    let mut g = hall();
    edit(
        &mut g,
        &format!(
            r#"{KNOB}
    animate("Screen",[box("metal",[0,1,0],[2,2,.12])],[1.6,0,2.4],{{ground:false,face:false,solid:true}})
    interact(p,{{label:"Lift",onUse:"self.state^=1;retime('Screen',{{lift:self.state?2.5:0,seconds:.6}})"}})"#
        ),
    );
    let closed = |g: &Game| g.fleet.blocked(vec2(1.6, 2.4), 0.);
    assert!(g.use_fixture());
    advance(&mut g, 0.7);
    assert!(!closed(&g));
    assert!(g.use_fixture());
    advance(&mut g, 0.7);
    assert!(closed(&g));
    g.replay_edit(false, true).unwrap();
    assert_eq!(state(&g), 1);
    assert!(!closed(&g));
    assert!(g.use_fixture());
    advance(&mut g, 0.7);
    assert_eq!(state(&g), 0);
    assert!(closed(&g));
}

#[test]
fn gate_undo_and_speed_tweaks_preserve_live_clock_for_other_motion() {
    let mut g = hall();
    edit(
        &mut g,
        &format!(
            r#"{KNOB}
    animate("Screen",[box("metal",[0,1,0],[2,2,.12])],[[1.6,0,2.4],[1.6,2.5,2.4]],{{speed:0,ground:false,face:false,solid:true}})
    animate("Ferry","bench",[[0,-50],[0,-46]],{{speed:4,travel:"shuttle"}})
    animate("Cab","car",[[10,-50],[10,-30]],{{speed:2,travel:"once"}})
    interact(p,{{label:"Lift",onUse:"self.state^=1;retime('Screen',self.state?1.8:-1.8)"}})"#
        ),
    );
    let dist = |g: &Game, name: &str| {
        g.fleet
            .summary()
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["name"] == name)
            .unwrap()["distance"]
            .as_f64()
            .unwrap()
    };

    // Open gate while Ferry and Cab move independently.
    assert!(g.use_fixture());
    advance(&mut g, 1.5);
    let ferry_before = dist(&g, "Ferry");
    let cab_before = dist(&g, "Cab");
    assert!(!g.fleet.blocked(vec2(1.6, 2.4), 0.));

    // Undoing the gate restores Screen without rewinding Ferry or Cab.
    g.replay_edit(false, true).unwrap();
    assert!(g.fleet.blocked(vec2(1.6, 2.4), 0.));
    assert!((dist(&g, "Ferry") - ferry_before).abs() < 1e-6);
    assert!((dist(&g, "Cab") - cab_before).abs() < 1e-6);

    // Same-sign speedup on live Travel::Once Cab + undo keeps Cab's live position.
    edit(&mut g, "retime('Cab',4)");
    advance(&mut g, 1.0);
    let cab_after = dist(&g, "Cab");
    assert!(cab_after > cab_before + 3.5);
    g.replay_edit(false, true).unwrap();
    assert!((dist(&g, "Cab") - cab_after).abs() < 1e-6);
    advance(&mut g, 0.5);
    assert!((dist(&g, "Cab") - (cab_after + 1.0)).abs() < 0.05);
}

#[test]
fn erased_mounted_slide_recovers_its_height_and_arrival_on_undo() {
    for erase in ["eraseMotion('Lever')", "clearMotion()", "clearProps()"] {
        let mut g = hall();
        edit(&mut g, LEVER);
        edit(
            &mut g,
            "retime('Lever',{lift:2,seconds:1});onArrival('Lever','w.dark=true')",
        );
        advance(&mut g, 0.3);
        let y = pos_y(&g, "Lever");
        edit(&mut g, erase);
        assert!(!g.fleet.active());
        g.replay_edit(false, true).unwrap();
        assert!(
            (pos_y(&g, "Lever") - y).abs() < 1e-4,
            "{erase} lost the height"
        );
        advance(&mut g, 0.35);
        assert!(!g.mood.dark);
        advance(&mut g, 0.5);
        assert!(
            g.mood.dark && g.queue.is_empty(),
            "{erase} lost the arrival"
        );
    }
}

#[test]
fn erasing_unmounted_mid_slide_lift_and_undoing_preserves_slide() {
    let mut g = hall();
    edit(
        &mut g,
        "animate('Port',[box('wood',[0,1,0],[2,2,.1])],[0,0,-40],{ground:false})",
    );
    edit(&mut g, "retime('Port',{lift:2,seconds:2})");
    advance(&mut g, 1.);
    edit(&mut g, "retime('Port',{rate:0})");
    let paused_y = pos_y(&g, "Port");
    assert!((paused_y - 2.0).abs() < 0.01);

    edit(&mut g, "eraseMotion('Port')");
    assert!(!g.fleet.active());
    g.replay_edit(false, true).unwrap();
    assert!((pos_y(&g, "Port") - paused_y).abs() < 1e-4);
    g.replay_edit(true, true).unwrap();
    assert!(!g.fleet.active());
    g.replay_edit(false, true).unwrap();
    assert!((pos_y(&g, "Port") - paused_y).abs() < 1e-4);
}
