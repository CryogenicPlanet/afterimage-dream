//! Guests have weight: they gather speed, brake into an arrival and turn at
//! the rate a body can.
use super::*;
use crate::game::DT;

#[test]
fn a_guest_comes_round_gathers_speed_and_brakes_into_the_arrival() {
    let mut g = scene(1737324);
    let i = 8;
    // An empty stretch of terrace, with the destination behind them.
    let start = vec2(-6., -14.6);
    let a = &mut g.people[i];
    a.pos = start;
    a.yaw = std::f32::consts::FRAC_PI_2;
    a.route.clear();
    a.speed = 0.;
    g.camera.p = vec2(6., -14.6);
    assert!(g.go(i, start - vec2(5., 0.), "Strolling", 30.));
    let (mut speed, mut spin, mut top) = (0_f32, 0_f32, 0_f32);
    let mut away = None;
    let mut arrived = None;
    for tick in 0..480 {
        let (was, yaw) = (g.people[i].pos, g.people[i].yaw);
        g.tick();
        let a = &g.people[i];
        let moved = a.pos.distance(was) / DT;
        let turned = (a.yaw - yaw) / DT;
        assert!(
            moved - speed < 2.3 * DT,
            "tick {tick}: leapt to {moved} from {speed}"
        );
        assert!(speed - moved < 0.25, "tick {tick}: stopped dead at {speed}");
        assert!(turned.abs() < 2.65, "tick {tick}: spun at {turned}");
        assert!(
            (turned - spin).abs() < 40. * DT,
            "tick {tick}: jerked round"
        );
        if moved > 0.5 && away.is_none() {
            away = Some((tick, (-heading(a.yaw).x).acos()));
        }
        top = top.max(moved);
        (speed, spin) = (moved, turned);
        if a.route.is_empty() && moved == 0. {
            arrived = Some(tick);
            break;
        }
    }
    let (tick, off) = away.unwrap();
    assert!(
        (20..75).contains(&tick) && off < 1.2,
        "left at {tick}, {off} off"
    );
    assert!((1.45..1.6).contains(&top), "{top}");
    let tick = arrived.expect("never arrived");
    assert!((230..400).contains(&tick), "{tick}");
    assert!(g.people[i].pos.distance(start - vec2(5., 0.)) < 0.05);
}

#[test]
fn duet_feet_ignore_standing_pivot_and_coasting_stops_on_rooftops_and_cancels() {
    // Live waltz must not accumulate standing Pivot rotations on the couple.
    let mut g = scene(1737324);
    edit(&mut g, "stage('dance')");
    for _ in 0..(40 * 60) {
        g.tick();
        if g.director.live() && g.people[0].gesture == Gesture::Duet {
            break;
        }
    }
    assert_eq!(g.people[0].gesture, Gesture::Duet);
    for _ in 0..(12 * 60) {
        g.tick();
        if g.people[0].gesture != Gesture::Duet {
            break;
        }
        assert_eq!(g.people[0].pivot, Default::default());
        assert_eq!(g.people[1].pivot, Default::default());
    }

    // Cancelling a walk with direct(vec![], ...) must zero speed and push
    // instead of coasting in place with a phantom backward lean.
    let mut g = scene(1737324);
    let i = 8;
    let start = vec2(-6., -14.6);
    g.people[i].pos = start;
    g.people[i].yaw = -std::f32::consts::FRAC_PI_2;
    g.camera.p = vec2(6., -14.6);
    assert!(g.go(i, start - vec2(5., 0.), "Strolling", 30.));
    advance(&mut g, 1.0);
    assert!(g.people[i].speed > 1.2);
    g.people[i].direct(vec![], "Stopped", 60.);
    let stopped_at = g.people[i].pos;
    g.tick();
    assert_eq!(g.people[i].speed, 0.);
    assert_eq!(g.people[i].push, 0.);
    assert_eq!(g.people[i].pos, stopped_at);

    // An elevated guest on a rooftop/vehicle must not coast horizontally in mid-air.
    assert!(g.go(i, start - vec2(5., 0.), "Strolling", 30.));
    advance(&mut g, 0.8);
    g.people[i].route.clear();
    let roof_pos = g.people[i].pos;
    g.people[i].floor = 2.0;
    g.coast(i);
    assert_eq!(g.people[i].pos, roof_pos);
    assert_eq!(g.people[i].speed, 0.);

    // Degenerate zero-length and collinear IK targets must never produce NaN bones.
    // Use id = 1 (Julian, empty-handed) so point_out -> lay_hand -> Rig::chain runs.
    let (elbow, end_point) =
        crate::wardrobe::bend_for_test(0.3, 0.3, glam::vec3(0., 0., 0.3 * 2.0_f32.sqrt()), glam::Vec3::Z);
    assert!((end_point - elbow).length() > 0.25 && elbow.is_finite());
    for (f, t) in [
        (glam::Vec3::ZERO, glam::Vec3::Y),
        (glam::Vec3::Z, glam::Vec3::Z),
    ] {
        let m = crate::wardrobe::hand_frame(f, t);
        assert!(m.to_cols_array().iter().all(|v| v.is_finite()));
    }
    let wardrobe =
        Wardrobe::load(&crate::data::Resources::locate().unwrap().wardrobe).unwrap();
    let shoulder = wardrobe.actors()[1].joints[6];
    for target in [
        shoulder,
        shoulder + glam::vec3(0.72, -1., -0.35).normalize() * 0.42,
    ] {
        let mut r = crate::reaction::Reaction::default();
        r.look = 1.;
        r.point = 1.;
        r.at = target;
        r.friend = Some((0, target));
        let m = crate::wardrobe::Motion {
            reaction: Some(r),
            ..Default::default()
        };
        let pose = wardrobe.sample(1, &m, 1.0, Default::default());
        assert!(
            pose.bones
                .iter()
                .all(|b| b.to_cols_array().iter().all(|v| v.is_finite())),
            "NaN bone for target {target:?}"
        );
    }
}
