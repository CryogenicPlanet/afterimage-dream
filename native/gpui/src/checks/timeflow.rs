use super::*;
use crate::construction::Stage;

#[test]
fn invalid_clock_changes_reject_the_whole_rule() {
    let mut g = scene(SEED);
    let before = g.mood.clone();
    for bad in [
        "timeScale(0)",
        "timeScale(.04999)",
        "timeScale(3.000001)",
        "timeScale(NaN)",
        "timeScale(Infinity)",
        "timeScale('0.5')",
        "timeScale()",
        "w.timeScale=null",
        "w.timeScale=-1",
        "delete w.timeScale",
        "inSeconds(1,'timeScale(4)')",
    ] {
        assert!(g.rule(&format!("w.dark=true;{bad}"), 0).is_err(), "{bad}");
        assert_eq!(g.mood, before);
    }
    assert!(g.rule("inSeconds(1,'timeScale(4)')", 0).is_err());
    assert!(g.queue.is_empty());
    assert!(g.quick_effect("slow time to 0%").unwrap().is_err());
    for text in [
        "don't slow time",
        "slow time to 20% and turn chairs into roses",
        "slow time to 20% for the pianist",
        "slow time and normal speed",
    ] {
        assert!(g.quick_effect(text).is_none(), "{text}");
    }
    assert_eq!(g.mood, before);
    assert!(g.quick_effect("undo").unwrap().is_err());
}

#[test]
fn speed_and_gravity_compose_and_undo_without_rewinding() {
    let mut g = scene(SEED);
    let original = g.mood.clone();
    let revision = g.hotel.revision;
    let line = g.quick_effect("Slow time to 20%!").unwrap().unwrap();
    assert!(line.contains("0.2×"));
    assert_eq!(g.hotel.revision, revision);
    assert!(g.people.iter().all(|p| p.observation.is_none()));
    g.quick_effect("time 0.2x").unwrap().unwrap();
    assert_eq!(g.results().next().unwrap().stage, Stage::Unchanged);
    g.quick_effect("undo").unwrap().unwrap();
    assert_eq!(g.mood, original);
    let line = g
        .quick_effect("Half speed and gravity 25%")
        .unwrap()
        .unwrap();
    assert!(line.contains("0.5×") && line.contains("Gravity"));
    g.advance(1.);
    g.quick_effect("undo").unwrap().unwrap();
    assert_eq!(g.mood, original);
    g.quick_effect("redo").unwrap().unwrap();
    assert_eq!((g.mood.time_scale, g.mood.gravity), (0.5, 0.25));
    assert_eq!(g.step_no, 30);
    g.quick_effect("normal speed").unwrap().unwrap();
    assert_eq!((g.mood.time_scale, g.mood.gravity), (1., 0.25));
}

#[test]
fn fixed_steps_match_the_same_jump_walk_and_jolt_drop_at_any_rate() {
    // Drop each Game before constructing the next one. Jolt has one owner.
    let run = |rate: f64| {
        let mut g = scene(SEED);
        edit(
            &mut g,
            &format!("timeScale({rate});w.gravity=.25;create('gift',-.7,12.35)"),
        );
        let start = g.camera.p;
        g.input.forward = 1.;
        g.jump();
        g.advance(0.5 / rate);
        let gift = g.world.bodies.last().unwrap().pose.w_axis.y;
        assert_eq!((g.step_no, g.r.ticks), (30, 15));
        assert!(g.feet > 1. && g.camera.p.distance(start) > 0.5 && gift < 1.35);
        (g.feet, g.camera.p, gift, g.view().flow)
    };
    let normal = run(1.);
    for rate in [0.05, 0.2, 3.] {
        let state = run(rate);
        assert_eq!((state.0, state.1, state.3), (normal.0, normal.1, normal.3));
        assert!((state.2 - normal.2).abs() < 1e-5);
    }
}

#[test]
fn queued_rate_changes_take_effect_inside_one_advance() {
    for frames in [1, 240, 1152] {
        let mut g = scene(SEED);
        for order in [
            "In 1 second, slow time to 20%",
            "In 2 seconds, normal speed",
            "In 3 seconds, double speed",
        ] {
            g.queue_request(order, true).unwrap().unwrap();
        }
        for _ in 0..frames {
            g.advance(8. / frames as f64);
        }
        // Real seconds 0..1, 1..6, 6..7, 7..8 contribute 1+1+1+2.
        assert_eq!((g.step_no, g.r.ticks, g.ui_tick()), (300, 150, 480));
        assert!(g.queue.is_empty());
        assert_eq!(g.mood.time_scale, 2.);
    }
    let mut g = scene(SEED);
    edit(&mut g, "timeScale(2.5)");
    edit(&mut g, "inSeconds(125, 'timeScale(1)')");
    g.advance(50.);
    assert_eq!(
        (g.step_no, g.ui_tick(), g.mood.time_scale),
        (7500, 3000, 1.)
    );
    assert!(g.queue.is_empty());
}

#[test]
fn look_input_and_receipts_stay_responsive_but_pause_freezes_every_clock() {
    for outside in [false, true] {
        let mut g = scene(613998);
        if outside {
            edit(&mut g, "roam('bridge')");
        }
        edit(&mut g, "timeScale(.05)");
        let camera = g.viewpoint();
        g.input.turn = 1.;
        g.advance(0.1);
        assert!((g.viewpoint().yaw - camera.yaw - 0.22).abs() < 1e-5);
        g.look(10., 20.);
        assert!((g.viewpoint().pitch - camera.pitch + 0.064).abs() < 1e-5);
        for pause in [Mode::Notes(None), Mode::Paused] {
            g.mode(pause);
            g.advance(90.);
            assert_eq!((g.step_no, g.ui_tick()), (0, 6));
        }
        g.mode(Mode::Play);
        g.advance(14. / 60.);
        assert_eq!((g.step_no, g.ui_tick()), (1, 20));
        g.tick();
        assert_eq!((g.step_no, g.ui_tick()), (2, 21));
        g.advance(4.);
        assert!(g.results().next().is_none());
    }
}

#[test]
fn nested_clocks_keep_their_fraction_queue_history_and_departure() {
    let mut g = scene(SEED);
    g.enable_frame();
    edit(&mut g, "w.timeScale=.5");
    edit(&mut g, "inSeconds(1,'timeScale(1)')");
    g.advance(1.99);
    assert_eq!(g.step_no, 59);
    descend(&mut g, 0);
    assert_eq!((g.mood.time_scale, g.ui_tick()), (1., 0));
    assert!(g.queue.is_empty());
    let start = g.contract().unwrap().platform_seconds().unwrap();
    edit(&mut g, "timeScale(2)");
    g.advance(0.5);
    descend(&mut g, 2);
    assert_eq!(g.mood.time_scale, 1.);
    assert!(g.quick_effect("undo").unwrap().is_err());
    edit(&mut g, "timeScale(.05)");
    g.advance(2.);
    assert_eq!(g.step_no, 6);
    g.wake().unwrap();
    assert_eq!((g.mood.time_scale, g.step_no, g.ui_tick()), (2., 60, 30));
    assert_eq!(g.contract().unwrap().platform_seconds(), Some(start - 1));
    g.quick_effect("undo").unwrap().unwrap();
    assert_eq!(g.mood.time_scale, 1.);
    g.wake().unwrap();
    assert_eq!((g.mood.time_scale, g.step_no), (0.5, 59));
    assert_eq!(g.queue.ids(), vec![1]);
    g.advance(0.01);
    assert_eq!((g.mood.time_scale, g.step_no, g.ui_tick()), (1., 60, 120));
    assert!(g.queue.is_empty());
    g.quick_effect("undo").unwrap().unwrap();
    assert_eq!(g.mood.time_scale, 0.5);
}
