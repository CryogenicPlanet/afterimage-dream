use super::*;
use glam::vec2;

fn hall() -> Game {
    let mut g = Game::new(613998).unwrap();
    g.start();
    g
}

fn look(c: Camera) -> Vec2 {
    vec2(c.yaw, c.pitch)
}

#[test]
fn projected_zoom_runs_on_the_player_clock_and_respects_pause() {
    let mut g = hall();
    let eye = g.camera;
    g.rule("timeScale(.05);magnify(5)", 0).unwrap();
    g.advance(0.04);
    assert!((1.01..5.).contains(&g.view().zoom));
    let z = g.view().zoom;
    g.mode(crate::game::Mode::Paused);
    g.advance(0.7);
    assert_eq!(g.view().zoom, z);
    g.start();
    g.advance(0.42);
    assert_eq!(g.view().zoom, 5.);
    assert!(g.step_no < 4);
    assert_eq!(g.camera.p, eye.p);
    assert_eq!(look(g.camera), look(eye));
    g.look(10., 0.);
    assert!((g.camera.yaw - eye.yaw + 2. * Game::MOUSE_SCALE).abs() < 1e-6);
    assert!(g.lower_optics());
    assert!(!g.lower_optics());
    assert_eq!(g.speech, "Lens lowered.");
    g.advance(0.3);
    assert_eq!(g.view().zoom, 1.);
}

#[test]
fn actor_turn_is_once_only_and_stops_when_the_player_takes_over() {
    let mut g = hall();
    let eye = g.camera;
    let id = g.guest_id("Julian").unwrap();
    let d = g.lens_target(id) - xz(eye.p, eye.eye);
    g.rule("magnify(4,'the groom')", 0).unwrap();
    g.advance(1.);
    assert!((g.camera.yaw - bearing(-d.xz())).abs() < 1e-4);
    assert!((g.camera.pitch - d.y.atan2(d.xz().length())).abs() < 1e-4);
    assert!(g.lower_optics());
    g.advance(1.);
    assert!(look(g.camera).abs_diff_eq(look(eye), 1e-5));
    for keyboard in [false, true] {
        g.rule("magnify(4, [5,2,2])", 0).unwrap();
        g.advance(if keyboard { 0.8 } else { 0.12 });
        if keyboard {
            g.input.turn = 1.;
            g.advance(0.15);
            g.input.turn = 0.;
        } else {
            g.look(40., 20.);
        }
        let aimed = look(g.camera);
        g.advance(0.8);
        assert!(g.lower_optics());
        g.advance(0.8);
        assert!(look(g.camera).abs_diff_eq(aimed, 1e-5));
    }
}

#[test]
fn table_scope_can_cycle_in_place_then_clear_on_camera_cut() {
    let mut g = hall();
    g.camera.p = vec2(0., 8.32);
    g.camera.pitch = -0.216;
    g.rule(
        r#"const p=craft("Scope",0,6.42,[box("wood",[0,.55,0],[.22,1.1,.23]),box("brass",[0,1.2,0],[.38,.24,.28])]);
    interact(p,{label:"Turn dial",onUse:"magnify(player.zoom===1?3:player.zoom===3?6:1)"})"#,
        0,
    )
    .unwrap();
    assert!(g.use_fixture());
    for power in [3., 6., 1.] {
        g.advance(0.4);
        assert_eq!(g.view().zoom, power);
        assert_eq!(g.use_lens_control(), power > 1.);
    }
    g.rule("magnify(2,w.props[w.props.length-1])", 0).unwrap();
    g.advance(0.15);
    g.cut_camera();
    assert_eq!(g.view().zoom, 1.);
    assert_eq!(g.optical_power(), 1.);
}

#[test]
fn handheld_control_toggles_with_real_trigger_and_stow() {
    let mut g = hall();
    g.rule(
        r#"wield("Loupe",[box("brass",[0,0,0],[.08,.1,.22])],"magnify(player.zoom>1?1:4)")"#,
        0,
    )
    .unwrap();
    for power in [4., 1., 4.] {
        g.use_equipment();
        g.advance(0.6);
        assert_eq!(g.view().lens_power, power);
    }
    g.toggle_item();
    g.advance(0.3);
    assert!(!g.equipment.ready());
    assert_eq!(g.view().zoom, 1.);
}

#[test]
fn queued_lens_validates_the_destination_and_rechecks_on_release() {
    let mut g = hall();
    for bad in [
        "magnify(9)",
        "magnify(NaN)",
        "magnify(4,'imaginary')",
        "magnify(2,[1,2,301])",
        "magnify(3);magnify(4)",
        "magnify(1,'Mira')",
        "magnify(2);roam('river')",
        "roam('river');inSeconds(2,\"magnify(4,'Mira')\")",
    ] {
        assert!(g.rule(&format!("timeScale(.5);{bad}"), 0).is_err(), "{bad}");
        assert_eq!(g.mood.time_scale, 1.);
        assert_eq!(g.optical_power(), 1.);
        assert!(g.excursion.is_none());
    }
    g.rule("roam('river')", 0).unwrap();
    g.rule("magnify(2.75)", 0).unwrap();
    g.advance(0.5);
    assert_eq!(g.view().zoom, 2.75);
    assert_eq!(g.lens_label(), "2.75×");
    g.rule("returnInside();inSeconds(1,\"magnify(3,'Mira')\")", 0)
        .unwrap();
    assert_eq!(g.view().zoom, 1.);
    g.advance(2.);
    assert_eq!(g.view().zoom, 3.);
}
