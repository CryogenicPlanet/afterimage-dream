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
