use super::*;
use crate::game::slide;
use glam::Vec3Swizzles;

const TICK: f64 = 1. / 60.;

fn stand(outside: bool) -> Game {
    let mut g = scene(613998);
    g.set.present.fill(false);
    if outside {
        edit(
            &mut g,
            "landscape({relief:0,river:0,town:0,forest:0,rocks:0,water:-10});roam(0,-50)",
        );
    }
    g
}
fn walk(outside: bool) -> Game {
    let mut g = stand(outside);
    g.input.forward = 1.;
    g
}
fn body(g: &Game) -> &crate::game::Body {
    g.excursion.as_ref().map_or(&g.body, |e| &e.body)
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
            g.advance(TICK);
            let now = g.player_camera().p;
            assert!((0.007..0.0115).contains(&now.distance(prior)));
            prior = now;
        }
        g.look(10., -20.);
        let c = g.player_camera();
        assert_eq!(
            (c.yaw, c.pitch),
            (g.viewpoint().yaw, g.viewpoint().pitch),
            "aim must not wait for the body"
        );
        assert!(c.roll.abs() < 0.03);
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
fn a_key_moves_the_feet_at_once_and_letting_go_carries_them_as_far() {
    for sprint in [false, true] {
        let mut g = walk(false);
        g.input.sprint = sprint;
        let start = g.camera.p;
        g.tick();
        let first = g.camera.p.distance(start) as f64 / TICK;
        assert!(first > 0.4, "{first}: no movement in the first tick");
        for _ in 1..40 {
            g.tick();
        }
        let p = g.camera.p;
        g.tick();
        let top = g.camera.p.distance(p) as f64 / TICK;
        assert!(
            (top - if sprint { 5.6 } else { 2.75 }).abs() < 0.12,
            "{top}"
        );
        g.input.forward = 0.;
        let let_go = g.camera.p;
        for _ in 0..60 {
            g.tick();
        }
        let slid = g.camera.p.distance(let_go);
        assert!((slid - top as f32 / 11.).abs() < 0.05, "{slid}");
        let rest = g.camera.p;
        g.advance(0.5);
        assert!(g.camera.p.distance(rest) < 1e-3);
    }
}

#[test]
fn one_gait_sets_the_bob_the_sway_and_the_sound() {
    for outside in [false, true] {
        for (sprint, rate) in [(false, 2.24), (true, 3.2)] {
            let mut g = walk(outside);
            g.input.sprint = sprint;
            let floor = g.viewpoint().eye;
            g.advance(0.7);
            let (mut low, mut last, mut sides) = (Vec::new(), [0.; 2], Vec::new());
            let (mut peak, mut contacts) = (0f32, Vec::new());
            let before = body(&g).steps();
            for tick in 0..90 {
                g.advance(TICK);
                assert!(
                    (g.viewpoint().eye - floor).abs() < 1e-4,
                    "the simulated eye stays level"
                );
                if let Some(t) = body(&g).tread {
                    contacts.push(tick);
                    sides.push(t.side);
                }
                let y = g.player_camera().eye - floor;
                peak = peak.max(y.abs());
                if last[1] < last[0] && last[1] <= y {
                    low.push(tick - 1);
                }
                last = [last[1], y];
            }
            let steps = body(&g).steps() - before;
            assert!((steps as f32 - 1.5 * rate).abs() <= 1., "{steps} {rate}");
            assert_eq!(steps as usize, contacts.len());
            assert!(sides.windows(2).all(|s| s[0] == -s[1]), "feet alternate");
            assert!((0.006..0.022).contains(&peak), "{peak}");
            // A walk is lowest as the heel lands. A run sinks into the knee
            // four tenths of a step later.
            let lag = if sprint { 7 } else { 0 };
            for t in &contacts[..contacts.len() - 1] {
                assert!(
                    low.iter().any(|l: &i32| (l - t - lag).abs() <= 3),
                    "{contacts:?} {low:?}"
                );
            }
            g.input.forward = 0.;
            g.advance(1.5);
            let steps = body(&g).steps();
            let p = g.player_camera();
            g.advance(2.);
            assert_eq!(body(&g).steps(), steps, "a stand has no steps");
            let q = g.player_camera();
            assert!(q.p.distance(p.p) < 0.02 && (q.eye - p.eye).abs() < 0.02);
        }
    }
}

#[test]
fn sprinting_leaves_the_player_out_of_breath() {
    let sway = |g: &mut Game| {
        let ys: Vec<f32> = (0..240)
            .map(|_| {
                g.advance(TICK);
                g.player_camera().eye
            })
            .collect();
        ys.iter().copied().fold(f32::MIN, f32::max) - ys.iter().copied().fold(f32::MAX, f32::min)
    };
    let mut g = stand(true);
    let calm = sway(&mut g);
    g.input = crate::game::Input {
        forward: 1.,
        sprint: true,
        ..Default::default()
    };
    g.advance(6.);
    g.input = Default::default();
    g.advance(1.);
    let spent = sway(&mut g);
    g.advance(24.);
    let rested = sway(&mut g);
    assert!((0.001..0.006).contains(&calm), "{calm}");
    assert!((2.0 * calm..0.02).contains(&spent), "{spent}");
    assert!(rested < 0.6 * spent, "{rested}");
}

#[test]
fn airborne_eye_tracks_the_jump_then_bends_with_the_fall() {
    let mut dips = Vec::new();
    for outside in [false, true] {
        for gravity in [1., 0.4] {
            let mut g = stand(outside);
            g.mood.gravity = gravity;
            let floor = g.viewpoint().eye;
            g.jump();
            let mut lowest = 0f32;
            for _ in 0..240 {
                let height = g.excursion.as_ref().map_or(g.feet, |e| e.feet);
                g.advance(TICK);
                let y = g.player_camera().eye - floor;
                if height > 0. {
                    assert!((y - height).abs() < 0.006);
                }
                lowest = lowest.min(y);
            }
            assert!((-0.06..-0.02).contains(&lowest), "{lowest}");
            assert!((g.player_camera().eye - floor).abs() < 0.004);
            dips.push(lowest);
        }
    }
    // The same jump lands at the same speed however long it hung.
    assert!((dips[0] - dips[1]).abs() < 0.008 && (dips[0] - dips[2]).abs() < 0.004);
}

#[test]
fn a_jump_forgives_a_late_and_an_early_press() {
    let mut g = stand(false);
    g.jump();
    while g.lift >= 0. || g.feet > 0.25 {
        g.tick();
    }
    g.jump();
    assert!(g.lift < 0., "no second jump in the air");
    for _ in 0..12 {
        g.tick();
    }
    assert!(g.lift > 0. && g.feet > 0., "the early press was dropped");
    let mut lift = -0.4;
    let mut late = crate::game::Body::default();
    late.jump(false, &mut lift);
    assert!(lift > 3., "a step off a ledge still jumps");
    let mut again = -0.4;
    late.jump(false, &mut again);
    assert_eq!(again, -0.4);
}

#[test]
fn obstacles_turn_a_shoulder_and_walls_stop_it() {
    // A flat wall at x = 1, then a round table two metres across.
    let run = |clear: &dyn Fn(Vec2) -> bool, from: Vec2, step: Vec2| {
        let mut p = from;
        for _ in 0..90 {
            slide(step, |d, probe| {
                let free = clear(p + d);
                if free && !probe {
                    p += d;
                }
                free
            });
            assert!(clear(p));
        }
        p
    };
    let wall = |p: Vec2| p.x < 1.;
    let square = run(&wall, Vec2::ZERO, vec2(0.04, 0.));
    assert!(square.x > 0.95 && square.y.abs() < 1e-4, "{square}");
    let glancing = run(&wall, Vec2::ZERO, vec2(0.028, 0.028));
    assert!(glancing.x > 0.95 && glancing.y > 2.4, "{glancing}");
    let table = |p: Vec2| p.distance(vec2(2., 0.)) > 1.;
    let around = run(&table, vec2(0., 0.4), vec2(0.04, 0.));
    assert!(around.x > 2.3, "caught on a round edge at {around}");
}

#[test]
fn a_shoulder_slides_at_an_even_pace() {
    // Metres a second gained or lost from one tick to the next in contact.
    let jolt = |clear: &dyn Fn(Vec2) -> bool, from: Vec2, step: Vec2| {
        let (mut p, mut last, mut worst, mut touched) = (from, 0_f32, 0_f32, 0);
        for _ in 0..110 {
            let before = p;
            slide(step, |d, probe| {
                let free = clear(p + d);
                if free && !probe {
                    p += d;
                }
                free
            });
            let speed = p.distance(before) * 60.;
            // The touch itself takes speed away, over two ticks.
            if touched > 2 {
                worst = worst.max((speed - last).abs());
            }
            if touched > 0 || speed < step.length() * 59. {
                touched += 1;
            }
            last = speed;
        }
        worst
    };
    let wall = |p: Vec2| p.dot(crate::data::heading(1.22)) < 1.;
    let table = |p: Vec2| p.distance(vec2(2., 0.)) > 1.42;
    let along = jolt(&wall, Vec2::ZERO, vec2(0., 0.046));
    let around = jolt(&table, vec2(0., 0.5), vec2(0.046, 0.));
    assert!(along < 0.1 && around < 0.25, "{along} {around}");
}

#[test]
fn stairs_lift_the_eye_smoothly() {
    let mut g = walk(false);
    g.advance(1.);
    g.input.forward = 0.;
    g.advance(1.);
    let (start, stance) = (g.camera, crate::game::Stance::default());
    let mut eye = start;
    let mut last = 0.;
    let mut body = g.body.clone();
    for tick in 0..40 {
        let rise = if tick == 0 { 0. } else { 0.17 };
        let from = eye;
        eye.eye = start.eye + rise;
        body.step(
            from,
            eye,
            stance,
            crate::game::Footing {
                soles: g.feet + rise,
                head: stance.eye(),
                air: 0.,
                fall: 0.,
                travel: 0.,
                gravity: 1.,
                ground: &|_| g.feet + rise,
            },
        );
        let y = body.present(eye, 1., 1.).eye - start.eye;
        assert!(y - last < 0.045, "{tick}: {}", y - last);
        last = y;
    }
    assert!((last - 0.17).abs() < 0.004);
}

#[test]
fn reduced_motion_keeps_the_lens_on_the_simulated_eye() {
    let run = |steady: bool| {
        let mut g = walk(false);
        g.steady = steady;
        g.input.sprint = true;
        (0..80).fold(0f32, |worst, i| {
            if i == 50 {
                g.input.right = 1.;
            }
            g.tick();
            let (c, v) = (g.player_camera(), g.viewpoint());
            let track = v.p.distance(c.p);
            worst.max((c.eye - v.eye).abs() + c.roll.abs() + (track - 0.0934).max(0.))
        })
    };
    let (full, reduced) = (run(false), run(true));
    assert!(reduced < 0.2 * full && reduced < 0.006, "{reduced} {full}");
}

#[test]
fn portal_and_roaming_layer_cuts_do_not_replay_the_last_step() {
    let mut g = walk(false);
    edit(&mut g, "portal([0,5,0],[-3,2,90])");
    g.camera.p = vec2(0., 5.5);
    for _ in 0..30 {
        g.advance(TICK);
        if g.crossings > 0 {
            break;
        }
    }
    assert_eq!(g.crossings, 1);
    // Nothing between the rooms, only the lean the body carried through.
    assert!(g.player_camera().p.distance(g.camera.p) < 0.1);
    assert!((g.player_camera().eye - 1.63).abs() < 0.02);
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
        assert!((g.player_camera().eye - low).abs() < 0.004);
        let context = g.rule_context(&g.mood, None);
        assert!((context["player"]["y"].as_f64().unwrap() - low as f64).abs() < 1e-5);
        g.input.sprint = true;
        g.input.forward = 1.;
        g.advance(0.5);
        assert!((0.47..0.67).contains(&g.viewpoint().p.distance(start.p)));
        g.input = Default::default();
        g.advance(1.3);
        assert!((g.viewpoint().eye - start.eye).abs() < 1e-5);
    }
}

/// Both shoes at the last tick.
fn shoes(g: &Game) -> [crate::game::Shoe; 2] {
    let sim = g.viewpoint();
    body(g).wearer(sim, sim, 1.).unwrap().shoes
}

#[test]
fn a_shoe_stays_where_it_lands_until_the_body_has_passed_it() {
    for (outside, sprint) in [(false, false), (true, false), (true, true)] {
        let mut g = walk(outside);
        g.input.sprint = sprint;
        g.advance(1.);
        let (mut last, mut down, mut landings) = (shoes(&g), [0; 2], vec![]);
        let mut steps = body(&g).steps();
        const TICKS: usize = 60;
        for _ in 0..TICKS {
            g.tick();
            let now = shoes(&g);
            for k in 0..2 {
                down[k] += usize::from(now[k].at.xz().distance(last[k].at.xz()) < 0.001);
            }
            if body(&g).steps() > steps {
                steps = body(&g).steps();
                let k = usize::from(body(&g).since(steps - 1).next().unwrap().side > 0.);
                landings.push(now[k].at.xz());
                let ahead = (now[k].at.xz() - g.viewpoint().p).dot(-heading(g.viewpoint().yaw));
                assert!((0.05..0.45).contains(&ahead), "landed {ahead} m ahead");
            }
            last = now;
        }
        let share = (down[0] + down[1]) as f32 / TICKS as f32;
        assert!(
            (0.3..1.3).contains(&share),
            "feet down for {share} of the time"
        );
        let speed: f32 = if sprint { 5.6 } else { 2.75 };
        let stride = landings.windows(2).map(|w| w[0].distance(w[1]));
        for step in stride {
            let expected = speed / (1.35 * speed.sqrt());
            assert!((step / expected - 1.).abs() < 0.25, "a step of {step} m");
        }
        g.input = Default::default();
        g.advance(1.5);
        let rest = shoes(&g);
        g.advance(1.);
        assert_eq!(rest, shoes(&g), "shuffled at rest");
        assert!(rest[0].at.distance(rest[1].at) < 0.5);
        assert!(rest.iter().all(|s| s.pitch.abs() < 0.12), "{rest:?}");
    }
}

#[test]
fn player_body_and_neck_never_push_the_lens_into_a_wall() {
    let mut g = stand(false);
    // Back right up against the solid garage partition at z = 9.0, facing -Z (hips = 0).
    g.camera.p = vec2(0., 8.2);
    g.camera.yaw = 0.;
    g.cut_camera();
    g.input.forward = -1.;
    g.input.sprint = true;
    for _ in 0..45 {
        g.tick();
    }
    assert!(g.camera.p.y > 8.5 && g.nav.player(g.camera.p, g.feet));
    // Whip the head 180 degrees toward +Z (into the wall) and crouch: neck (+11 cm)
    // plus crouch bow (+5.6 cm) must never cross the near-plane clearance or wall.
    g.input.forward = 0.;
    g.input.crouch = true;
    for step in 0..30 {
        if step == 2 {
            g.camera.yaw = std::f32::consts::PI;
        }
        g.tick();
        let sim = xz(g.camera.p, g.camera.eye);
        let cam = g.player_camera();
        let eye = xz(cam.p, cam.eye);
        assert!(
            g.nav.line(sim, eye) && g.nav.body_clear(cam.p, g.feet, 0.075),
            "step {step}: lens poked into wall at {eye:?} from {sim:?}"
        );
    }
}

#[test]
fn rotated_portal_crossing_does_not_whip_neck_or_sway() {
    let mut g = walk(false);
    edit(&mut g, "portal([0,5,0],[-3,2,180])");
    g.mood.time_scale = 0.2;
    g.camera.p = vec2(0., 5.5);
    g.cut_camera();
    for _ in 0..120 {
        g.advance(TICK);
        if g.crossings > 0 {
            break;
        }
    }
    assert_eq!(g.crossings, 1);
    let mut last = g.player_camera().p;
    for _ in 0..5 {
        g.advance(TICK);
        let now = g.player_camera().p;
        assert!(
            now.distance(last) < 0.03,
            "neck/sway jumped {} m after 180-deg portal",
            now.distance(last)
        );
        last = now;
    }
}
