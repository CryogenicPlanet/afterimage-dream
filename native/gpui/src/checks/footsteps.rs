use super::*;

fn walk(outside: bool) -> Game {
    let mut g = scene(613998);
    g.set.present.fill(false);
    if outside {
        edit(
            &mut g,
            "landscape({relief:0,river:0,town:0,forest:0,rocks:0,water:-10});roam(0,-50)",
        );
    }
    g.input.forward = 1.;
    g
}

#[test]
fn slow_walk_interpolates_translation_but_keeps_live_aim_and_exact_capture() {
    for outside in [false, true] {
        let mut g = walk(outside);
        g.mood.time_scale = 0.2;
        g.advance(1.);
        let sim = g.viewpoint();
        let mut prior = g.player_camera().p;
        for _ in 0..4 {
            g.advance(1. / 60.);
            let now = g.player_camera().p;
            assert!((0.008..0.010).contains(&now.distance(prior)));
            prior = now;
        }
        g.look(10., -20.);
        let c = g.player_camera();
        assert_eq!(
            (c.yaw, c.pitch, c.roll),
            (g.viewpoint().yaw, g.viewpoint().pitch, sim.roll)
        );
        assert_eq!(g.alignment_camera().unwrap().p, sim.p);
        assert_eq!(g.view().camera.p, sim.p);
        assert_eq!(g.view().camera.eye, sim.eye);
        g.mode(Mode::Paused);
        g.advance(1.);
        g.mode(Mode::Play);
        assert_eq!(c.p, g.player_camera().p);
    }
}

#[test]
fn walking_and_sprinting_match_between_rooms_and_streets_then_settle() {
    for outside in [false, true] {
        for sprint in [false, true] {
            let mut g = walk(outside);
            g.input.sprint = sprint;
            let floor = g.viewpoint().eye;
            let (mut last, mut peak, mut steps) = (0., 0f32, 0);
            for _ in 0..75 {
                g.advance(1. / 60.);
                let y = g.player_camera().eye - floor;
                steps += (y > 0. && last <= 0.) as usize;
                peak = peak.max(y.abs());
                last = y;
            }
            assert_eq!(steps, if sprint { 4 } else { 3 });
            assert!((peak - if sprint { 0.012 } else { 0.0088 }).abs() < 0.001);
            g.input.forward = 0.;
            g.advance(1.5);
            let p = g.player_camera().p;
            for _ in 0..24 {
                g.advance(1. / 144.);
                assert_eq!((g.player_camera().p, g.player_camera().eye), (p, floor));
            }
        }
    }
}

#[test]
fn airborne_eye_tracks_the_jump_then_compresses_once() {
    for outside in [false, true] {
        let mut g = walk(outside);
        let floor = g.viewpoint().eye;
        g.jump();
        let mut lowest = 0f32;
        for i in 0..110 {
            let height = g.excursion.as_ref().map_or(g.feet, |e| e.feet);
            g.advance(1. / 60.);
            let y = g.player_camera().eye - floor;
            if height > 0. {
                assert!((y - height).abs() < 1e-5);
            }
            if i == 10 {
                g.input.forward = 0.;
            }
            lowest = lowest.min(y);
        }
        assert!((-0.017..-0.006).contains(&lowest));
        assert_eq!(g.player_camera().eye, floor);
    }
}

#[test]
fn portal_and_roaming_layer_cuts_do_not_replay_the_last_step() {
    let mut g = walk(false);
    edit(&mut g, "portal([0,5,0],[-3,2,90])");
    g.camera.p = vec2(0., 5.5);
    for _ in 0..30 {
        g.advance(1. / 60.);
        if g.crossings > 0 {
            break;
        }
    }
    assert_eq!(g.crossings, 1);
    assert_eq!(g.player_camera().p, g.camera.p);
    assert_eq!(g.player_camera().eye, 1.63);
    drop(g);

    let mut g = scene(SEED);
    g.enable_frame();
    descend(&mut g, 0);
    edit(&mut g, "roam('bridge')");
    g.input.forward = 1.;
    g.advance(0.42);
    let p = g.viewpoint().p;
    assert_ne!(p, g.player_camera().p);
    g.wake().unwrap();
    descend(&mut g, 0);
    assert_eq!(p, g.player_camera().p);
}

#[test]
fn ducking_changes_sight_and_speed_without_moving_the_floor() {
    for outside in [false, true] {
        let mut g = walk(outside);
        g.input.forward = 0.;
        let start = g.viewpoint();
        g.input.crouch = true;
        let mut previous = start.eye;
        for _ in 0..24 {
            g.tick();
            let c = g.viewpoint();
            assert_eq!(c.p, start.p);
            assert!(c.eye <= previous && previous - c.eye < 0.056);
            previous = c.eye;
        }
        let low = g.viewpoint().eye;
        assert!((start.eye - 0.58 - low).abs() < 1e-5);
        assert_eq!(g.player_camera().eye, low);
        let context = g.rule_context(&g.mood,None);
        assert!((context["player"]["y"].as_f64().unwrap() - low as f64).abs() < 1e-5);
        g.input.sprint = true;
        g.input.forward = 1.;
        g.advance(0.5);
        assert!((0.47..0.67).contains(&g.viewpoint().p.distance(start.p)));
        g.input = Default::default();
        g.advance(1.3);
        assert_eq!(g.player_camera().eye, start.eye);
    }
}
