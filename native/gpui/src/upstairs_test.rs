use super::*;
use crate::game::Game;

fn arrival(seed: u32) -> Game {
    let mut g = Game::new(seed).unwrap();
    g.start();
    // Nobody stands in the way of a walk through the building.
    g.set.present.fill(false);
    g.world.stands.clear();
    g.replan();
    g
}

/// Walk to each point in turn with the controls, and fail on the first snag.
fn stroll(g: &mut Game, way: &[Vec3]) {
    g.input.forward = 1.;
    for &goal in way {
        let mut still = 0;
        for _ in 0..2400 {
            let d = xz(goal_xz(goal) - g.camera.p, 0.);
            if d.length() < 0.12 {
                break;
            }
            g.camera.yaw = (-d.x).atan2(-d.z);
            let before = (g.camera.p, g.feet);
            g.tick();
            assert!(
                (g.feet - before.1).abs() < 0.22 && g.lift == 0.,
                "fell from {before:?} to {} on the way to {goal}",
                g.feet
            );
            still = if g.camera.p.distance(before.0) < 0.004 {
                still + 1
            } else {
                0
            };
            assert!(still < 30, "stuck at {before:?} on the way to {goal}");
        }
        assert!(
            goal_xz(goal).distance(g.camera.p) < 0.13 && (g.feet - goal.y).abs() < 0.03,
            "wanted {goal}, reached {} at {}",
            g.camera.p,
            g.feet
        );
    }
    g.input.forward = 0.;
}
fn goal_xz(p: Vec3) -> Vec2 {
    vec2(p.x, p.z)
}

#[test]
fn both_flights_lead_round_the_gallery_into_the_rooms_and_back() {
    for seed in [1737324, 1737325, 7, 13, 14, 613998] {
        tour(seed);
    }
}
fn tour(seed: u32) {
    let mut g = arrival(seed);
    g.camera.p = Vec2::ZERO;
    for s in [1., -1.] {
        let p = |x: f32, y: f32, z: f32| vec3(x * s, y, z);
        let lane = FLIGHT - 0.7;
        let stair = FLIGHT + flight(s) * 0.5;
        let up = [
            p(9., 0., 0.),
            p(lane, 0., 0.5),
            p(lane, 0., 7.95),
            p(stair, 0., 7.95),
            p(stair, GALLERY, 1.6),
            p(11.2, GALLERY, 0.),
            p(8.7, GALLERY, 0.),
        ];
        stroll(&mut g, &up);
        // Out to the box by the garden arch, and round the whole south end.
        stroll(
            &mut g,
            &[
                p(8.7, GALLERY, -6.3),
                p(5.4, GALLERY, -6.5),
                p(8.7, GALLERY, -6.3),
                p(8.7, GALLERY, 7.9),
                p(-8.7, GALLERY, 7.9),
                p(-8.7, GALLERY, -6.3),
                p(-8.7, GALLERY, 7.9),
                p(8.7, GALLERY, 7.9),
                p(8.7, GALLERY, 0.),
            ],
        );
        // Up the short flight and through every room.
        stroll(
            &mut g,
            &[
                p(11.4, GALLERY, 0.),
                p(16., SUITE, 0.),
                p(17., SUITE, 0.),
                p(17., SUITE, -4.2),
                p(13.6, SUITE, -4.2),
                p(11.3, SUITE, -4.2),
                p(14.2, SUITE, -4.2),
                p(14.2, SUITE, -2.),
                p(16., SUITE, -1.9),
                p(16., SUITE, 2.),
                p(14.2, SUITE, 2.2),
                p(13.6, SUITE, 6.6),
                p(17., SUITE, 6.6),
                p(17., SUITE, 0.),
                p(16., SUITE, 0.),
                p(11.4, GALLERY, 0.),
            ],
        );
        let down: Vec<_> = up.iter().rev().skip(2).copied().collect();
        stroll(&mut g, &down);
        stroll(&mut g, &[vec3(0., 0., 0.)]);
    }
}

#[test]
fn nobody_stoops_on_either_floor() {
    let g = arrival(1737324);
    let free = |p: Vec3, low: f32| {
        let q = goal_xz(p);
        assert_eq!(g.nav.support_floor(q, p.y, 0.19), p.y, "no floor at {p}");
        let roof = g.nav.ceiling_above(q, p.y, 0.19).unwrap_or(f32::MAX);
        assert!(roof - p.y >= low, "{} m at {p}", roof - p.y);
        // A jump still has room on the gallery and below it.
        assert!(g.headroom_at(q, p.y, 1.8) >= 0.6, "no lift at {p}");
    };
    for s in [-1., 1.] {
        for k in 0..32 {
            let z = -7.4 + 0.5 * k as f32;
            free(vec3(8.72 * s, 0., z), 3.7);
            free(vec3(8.72 * s, GALLERY, z), 3.2);
            free(vec3(17. * s, SUITE, z.min(6.6)), 2.4);
        }
        for k in 0..16 {
            free(vec3(0.5 * k as f32 * s, GALLERY, 7.9), 3.2);
        }
        // Each tread of both flights, and the way through the two arches.
        for k in 0..60 {
            let t = k as f32 / 60.;
            for (from, to) in [
                (
                    vec3(FLIGHT + 0.5, 0., FOOT),
                    vec3(FLIGHT + 0.5, GALLERY, LANDING),
                ),
                (vec3(WELL, GALLERY, 0.), vec3(RISE, SUITE, 0.)),
                (vec3(9., GALLERY, 0.), vec3(WELL, GALLERY, 0.)),
            ] {
                let p = from.lerp(to, t) * vec3(s, 1., 1.);
                let q = goal_xz(p);
                let feet = g.nav.support_floor(q, p.y, 0.19);
                let roof = g.nav.ceiling_above(q, feet, 0.19).unwrap_or(f32::MAX);
                assert!(roof - feet >= 2.4, "{} m over {p}", roof - feet);
            }
        }
    }
}

#[test]
fn guests_climb_to_the_gallery_and_the_rooms() {
    for (i, to) in [
        (0, vec3(8.7, GALLERY, 5.)),
        (1, vec3(-8.7, GALLERY, 7.9)),
        (2, vec3(17., SUITE, 0.)),
        (3, vec3(-17., SUITE, 6.6)),
    ] {
        let mut g = arrival(1737324);
        g.set.present[i] = true;
        let gone = |g: &Game| {
            let p = &g.people[i];
            xz(p.pos, p.floor).distance(to)
        };
        assert!(
            g.go_3d(i, to, "Looking down at the waltz", 120.),
            "no way up to {to}"
        );
        for _ in 0..60 * 60 {
            g.tick();
            if gone(&g) < 0.5 {
                break;
            }
        }
        assert!(
            gone(&g) < 0.5,
            "{i} stopped at {} {}",
            g.people[i].pos,
            g.people[i].floor
        );
        assert!(
            g.go_3d(i, vec3(0., 0., 1.), "Back to the waltz", 120.),
            "no way down"
        );
    }
}

#[test]
fn the_inverted_ballroom_lets_everyone_down_from_the_gallery() {
    for at in [
        vec3(8.7, GALLERY, 5.),
        vec3(-8.7, GALLERY, -6.3),
        vec3(0., GALLERY, 7.9),
        vec3(12.3, 2., 4.8),
        vec3(-11.3, GALLERY, 0.),
        vec3(17., SUITE, 0.),
        vec3(-17., SUITE, 6.6),
    ] {
        let mut g = arrival(1737324);
        g.camera.p = goal_xz(at);
        g.feet = at.y;
        g.tick();
        g.feet = g.nav.support_floor(g.camera.p, at.y + 0.1, 0.19);
        g.rule("mezzanine(true)", 0).unwrap();
        assert!(g.hotel.stairs.is_empty(), "the gallery stands in the way");
        for _ in 0..240 {
            g.tick();
        }
        assert!(
            g.feet < 1.2 && g.lift == 0.,
            "{at} left the feet at {}",
            g.feet
        );
        let (from, mut far) = (g.camera.p, 0_f32);
        g.input.forward = 1.;
        for turn in 0..8 {
            g.camera.p = from;
            g.camera.yaw = turn as f32 * FRAC_PI_2 * 0.5;
            for _ in 0..40 {
                g.tick();
            }
            far = far.max(g.camera.p.distance(from));
        }
        assert!(far > 0.5, "stuck at {from} under {at}");
        // The gallery comes back, but never through whoever stands in its stairs.
        g.input.forward = 0.;
        g.camera.p = vec2(12.3, 4.8);
        g.feet = 0.;
        assert!(g.rule("mezzanine(false)", 0).is_err());
        g.camera.p = vec2(8.7, 5.);
        g.rule("mezzanine(false)", 0).unwrap();
        assert!(!g.hotel.stairs.is_empty());
    }
}
