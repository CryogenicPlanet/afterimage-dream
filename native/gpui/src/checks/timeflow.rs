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

#[test]
fn render_clock_spends_the_remainder_once_and_only_in_this_layer() {
    let mut g = Game::new(613998).unwrap();
    g.advance(0.5);
    assert_eq!(g.view().time, 0.);
    g.enable_frame();
    g.start();
    edit(&mut g, "w.gravity=.25;timeScale(.25)");
    g.advance(1. / 30.);
    assert_eq!((g.step_no, g.r.ticks, g.time()), (0, 0, 0.));
    let sample = |g: &Game| {
        let v = g.view();
        (v.time, v.flow)
    };
    let first = sample(&g);
    assert_eq!(first, (1. / 120., 1. / 240.));
    for mode in [Mode::Notes(None), Mode::Paused] {
        g.mode(mode);
        g.advance(30.);
        assert_eq!(sample(&g), first);
    }
    g.mode(Mode::Play);
    descend(&mut g, 0);
    assert_eq!(sample(&g), (0., 0.));
    g.advance(0.7);
    g.wake().unwrap();
    assert_eq!(sample(&g), first);
    for rate in [0.05, 0.25, 1., 3., 0.2] {
        g.mood.time_scale = rate;
        for hz in [30., 60., 144., 48.] {
            let a = sample(&g);
            g.advance(1. / hz);
            let b = sample(&g);
            let delta = (rate / hz) as f32;
            assert!((b.0 - a.0 - delta).abs() < 1e-6);
            assert!((b.1 - a.1 - 0.5 * delta).abs() < 1e-6);
        }
    }
}

#[test]
fn automatic_fire_is_independent_of_the_previous_display_fraction() {
    let fire = |intervals: &[f64]| {
        let mut g = scene(613998);
        edit(
            &mut g,
            r#"wield("Test",[box("wood",[0.,0.,0.],[.071,.08,.8],.008)],
            firearm({rate:15}),{length:.9,grip:[0.,0.,.22],muzzle:[0.,0.,-.4]})"#,
        );
        g.input.right = 1.;
        g.input.sprint = true;
        g.press_trigger();
        for dt in intervals {
            g.advance(dt / 60.);
        }
        assert_eq!((g.step_no, g.equipment.activations), (4, 2));
        // Sample the world-space emission of the second shot.
        let mut b = crate::geometry::Batch::default();
        g.equipment.report.draw(&mut b, g.viewpoint());
        b.alpha[&crate::geometry::Shape::Plane]
            .last()
            .unwrap()
            .transform
            .w_axis
    };
    assert_eq!(fire(&[4.]), fire(&[3.9, 0.1]));
}

#[test]
fn fractional_frame_samples_both_fronts_and_untouched_fountain_ticks() {
    use crate::precipitation::Frost;
    let mut g = scene(613998);
    edit(&mut g, "w.snow=1;timeScale(.25)");
    for seed in [1, 2] {
        g.world.snow.refresh(
            &g.hotel,
            Some(Frost {
                origin: glam::vec3(seed as f32, 0., -10.),
                normal: glam::Vec3::Y,
                age: 0.,
                seed,
            }),
        );
        g.advance(4. / 30.);
    }
    let before = g.view().freeze();
    g.advance(1. / 30.);
    let half = g.view().freeze();
    assert_eq!(g.step_no, 4);
    assert_eq!(g.world.snow.contacts().count(), 2);
    for (sim, front) in g.world.snow.contacts().zip(half.frost) {
        assert_eq!(front.point.w, sim.age + 1. / 120.);
        assert_eq!(front.point.truncate(), sim.origin);
    }
    assert!(half.snow > g.world.snow.cover);
    assert!(half.basin != before.basin);
    assert!(half.basin == g.view().basin);
    g.advance(3. / 30.);
    let next = g.view();
    assert_eq!(g.step_no, 6);
    assert!(next.snow > half.snow);
    for ((a, b), c) in before
        .basin
        .unwrap()
        .iter()
        .zip(half.basin.unwrap().iter())
        .zip(next.basin.unwrap().iter())
    {
        for i in 0..2 {
            assert!((b[i] as f32 - (0.75 * a[i] as f32 + 0.25 * c[i] as f32)).abs() <= 0.5);
        }
    }
}

#[test]
fn a_walk_interpolates_on_screen_but_the_shutter_freezes_the_simulated_guest() {
    let mut g = scene(613998);
    g.set.present.fill(false);
    g.set.present[0] = true;
    g.people[0].pos = vec2(0., 1.5);
    g.people[0].yaw = std::f32::consts::PI;
    assert!(g.go(0, Vec2::ZERO, "Taking a bow", 10.));
    g.advance(0.3);
    let old = g.people[0].motion;
    g.advance(1.5 / 60.);
    let now = g.people[0].motion;
    assert!(now.pos.distance(old.pos) > 0.01);
    let screen = g.view().cast[0];
    assert!(screen.pos.distance((old.pos + now.pos) * 0.5) < 1e-6);
    assert!((screen.travel - (old.travel + now.travel) * 0.5).abs() < 1e-6);
    let marks =
        dream_layers::Framing::platform(&crate::journey::SCRIPT, dream_layers::Method::Timer);
    let still = crate::photograph::Exposure::take(&g, marks).image;
    assert_eq!(still.cast[0].pos, now.pos);
    assert_eq!(still.time, g.time());
    g.people[0].pos += Vec2::X * 6.;
    assert_eq!(g.view().cast[0].pos, g.people[0].pos);
    assert_eq!(still.cast[0].pos, now.pos);
}

#[test]
fn a_rate_cue_splits_the_render_interval_at_its_fixed_tick() {
    let mut g = scene(613998);
    edit(&mut g, "inSeconds(1, 'timeScale(.25)')");
    g.advance(59.6 / 60.);
    let t = g.view().time;
    assert_eq!(g.step_no, 59);
    assert!((t - 59.6 / 60.).abs() < 1e-6);
    g.advance(1.2 / 60.);
    assert_eq!((g.step_no, g.mood.time_scale), (60, 0.25));
    let frame = g.view().freeze();
    // Four tenths at full speed, then eight tenths at quarter speed.
    assert!((frame.time - t - 0.6 / 60.).abs() < 1e-6);
    g.advance(0.);
    assert_eq!(g.view().time, frame.time);
    assert!(g.view().basin == frame.basin);
    g.advance(1. / 30.);
    assert!((g.view().time - frame.time - 1. / 120.).abs() < 1e-6);
}

#[test]
fn sampling_a_burst_does_not_advance_its_lifetime() {
    let mut g = scene(613998);
    edit(&mut g, "blast({x:1,y:1,z:0},1);timeScale(.25)");
    let eye = glam::Vec3::ZERO;
    let initial = g.world.flight.radiance(eye).0.w;
    g.advance(1. / 30.);
    let frame = g.view().radiance.0.w;
    assert!(frame > 0. && frame < initial);
    assert_eq!(g.world.flight.radiance(eye).0.w, initial);
    g.advance(1. / 30.);
    assert!(g.world.flight.radiance(eye).0.w < frame);
}

#[test]
fn slow_duet_keeps_both_hands_together_between_steps() {
    let mut g = scene(613998);
    edit(&mut g, "stage('dance');timeScale(.25)");
    advance(&mut g, 9.);
    assert_eq!(g.people[0].gesture, Gesture::Duet);
    let rack = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
    g.advance(4. / 60.);
    let mut clock = g.view().show.clock;
    for _ in 0..64 {
        g.advance(1. / 30.);
        let v = g.view();
        assert!((v.show.clock - clock - 1. / 120.).abs() < 1e-6);
        clock = v.show.clock;
        let [a, b] = [0, 1].map(|i| rack.sample(i, &v.cast[i], v.time, v.show));
        for k in 0..2 {
            assert!(a.palms[k].distance(b.palms[1 - k]) < 0.001);
        }
    }
}
