use super::*;
use crate::data::Resources;
use crate::wardrobe::{Performance, Wardrobe};
fn fired(id: usize, direction: Vec3, offset: Vec3, seated: f32) -> Motion {
    let mut motion = Motion {
        floor: 2.4,
        seated,
        yaw: 1.1,
        ..Default::default()
    };
    let yaw = Quat::from_rotation_y(motion.yaw);
    let mut hit = Strike::capture(id, &motion, 1.06, Performance::default());
    hit.impulse(
        &motion,
        yaw * direction,
        xz(motion.pos, motion.floor) + yaw * offset,
        1.,
    );
    motion.strike = Some(hit);
    motion
}
#[test]
fn shoulder_follows_ray_and_contact_is_stable() {
    let wardrobe = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
    for (id, actor) in wardrobe.actors().iter().enumerate() {
        for dir in [Vec3::Z, Vec3::NEG_Z, Vec3::X, Vec3::NEG_X] {
            let mut m = fired(id, dir, vec3(0.08, 1.31, 0.), 0.);
            let at = |m: &Motion, i: usize| {
                let pose = wardrobe.sample(id, m, 8., Performance::default());
                pose.bones[i].transform_point3(actor.joints[i]) - Vec3::Y * m.floor
            };
            let origin = at(&m, 25);
            let ray = Quat::from_rotation_y(m.yaw) * dir;
            m.collapse = 0.13 / Strike::DURATION;
            assert!(
                (at(&m, 25) - origin).dot(ray) > 0.055,
                "failed to react {id} {dir}"
            );
            m.collapse = 1.;
            assert!(
                (at(&m, 26) - origin).dot(ray) > 0.88,
                "wrong way {id} {dir}"
            );
            assert!(
                (0.06..0.21).contains(&at(&m, 26).y),
                "head clearance {id} {dir} {}",
                at(&m, 26).y
            );
            let end = wardrobe.sample(id, &m, 2., Performance::default());
            let later = wardrobe.sample(id, &m, 20., Performance::default());
            assert_eq!(end.bones, later.bones);
            assert!(end.held.is_none());
        }
    }
}

#[test]
fn interrupted_performance_matches_the_live_mesh_and_off_axis_hits_reverse_the_twist() {
    let wardrobe = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
    let alive = Motion {
        gait: 0.83,
        travel: 0.56,
        social: 0.18,
        gesture: Gesture::Camera,
        ..Default::default()
    };
    let show = Performance {
        clock: 2.7,
        ..Default::default()
    };
    let prior = wardrobe.sample(2, &alive, 0.44, show);
    let release = Strike::capture(2, &alive, 0.44, show);
    let turns = [-0.15, 0.15].map(|x| {
        let mut s = release;
        s.impulse(&alive, Vec3::Z, vec3(x, 1.31, -0.16), 1.);
        let mut m = Motion {
            strike: Some(s),
            travel: alive.travel,
            ..Default::default()
        };
        let start = wardrobe.sample(2, &m, 11., Performance::default());
        for (a, b) in prior.bones.iter().zip(start.bones) {
            assert!(a.abs_diff_eq(b, 0.0001), "lost the camera pose on release");
        }
        assert!(start.held.is_none());
        m.collapse = 0.125 / Strike::DURATION;
        let frame = wardrobe.sample(2, &m, 0.565, Performance::default());
        (frame.bones[4].z_axis - start.bones[4].z_axis).x
    });
    assert!(turns[0] > 0.08 && turns[1] < -0.08, "torque {turns:?}");
}

#[test]
fn contact_and_joint_speed_across_oblique_falls() {
    let wardrobe = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
    for (id, actor) in wardrobe.actors().iter().enumerate() {
        for (direction, seated) in [
            (vec3(0.58, -0.11, 0.81), 0.),
            (Vec3::NEG_X, 0.),
            (vec3(0.33, 0., -0.94), 0.),
            (vec3(-0.50, -0.11, 0.87), 1.),
            (vec3(0.50, -0.11, 0.87), 1.),
        ] {
            let mut m = fired(id, direction, vec3(-0.1, 1.29 - 0.4 * seated, 0.), seated);
            let hit = m.strike.unwrap();
            let phase = hit.impact_phase();
            let height = |at| hit.solve(at).hip.y;
            assert!(height(phase - 0.002) > height(phase) && height(phase + 0.002) > height(phase));
            let mut last = None::<[Vec3; 8]>;
            for frame in 0..=80 {
                m.collapse = (frame as f32 / (60. * Strike::DURATION)).min(1.);
                let pose = wardrobe.sample(id, &m, frame as f32 / 60., Performance::default());
                assert!(pose.bones.iter().all(|q| q.is_finite()));
                let p = |i: usize| pose.bones[i].transform_point3(actor.joints[i]);
                let joints = [8, 18, 26, 28, 29, 31, 32, 1].map(p);
                assert!(
                    joints.iter().all(|v| v.y >= m.floor - 0.01),
                    "underground {id} {direction} {frame}"
                );
                if let Some(previous) = last {
                    for (i, (x, y)) in previous.into_iter().zip(joints).enumerate() {
                        assert!(
                            x.distance(y) < 0.19,
                            "joint {i} jumped on {id} {direction} at tick {frame}"
                        );
                    }
                }
                last = Some(joints);
                if frame == 80 {
                    let centers = m.strike_centers().unwrap();
                    assert!(
                        centers[5].distance(p(26)) < 0.095,
                        "aim slipped off the head {id} {direction} {}",
                        centers[5].distance(p(26))
                    );
                    assert!(
                        centers[3].distance(p(3)) < 0.06,
                        "cloth source detached {id}"
                    );
                    assert!(p(8).y.min(p(18).y) < m.floor + 0.075);
                    assert!(
                        p(29).y.min(p(32).y) < m.floor + 0.14,
                        "shoe clearance {id} {direction} {} {}",
                        p(29).y - m.floor,
                        p(32).y - m.floor
                    );
                }
            }
        }
    }
}

#[test]
fn a_forward_strike_lands_on_one_knee_then_rolls_onto_one_shoulder() {
    let wardrobe = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
    let actor = &wardrobe.actors()[1];
    for lateral in [-0.24, 0.24] {
        let mut m = fired(1, Vec3::Z, vec3(lateral, 1.29, -0.12), 0.);
        let s = m.strike.unwrap();
        let b = s.solve(1.);
        assert_eq!(b.sign, -lateral.signum());
        let forward = Quat::from_rotation_y(m.yaw) * b.direction;
        let mut at = |time: f32| {
            m.collapse = time / Strike::DURATION;
            let pose = wardrobe.sample(1, &m, time, Performance::default());
            let point =
                |i: usize| pose.bones[i].transform_point3(actor.joints[i]) - Vec3::Y * m.floor;
            let mut sides = [[28, 6, 8], [31, 16, 18]];
            if b.sign > 0. {
                sides.reverse();
            }
            sides.map(|joints| joints.map(point))
        };
        let [[first, ..], [other, ..]] = at(b.knee + 0.018);
        assert!(first.y < 0.085 && other.y > first.y + 0.07);
        assert!(first.distance(other) < 0.55);
        let [[_, low, folded], [last, high, out]] = at(b.shoulder);
        assert!(last.y < 0.10 && high.y - low.y > 0.14);
        assert!((out - high).dot(forward) > 0.26 && (folded - low).dot(forward) < 0.);
    }
}

#[test]
fn scripted_release_gravity_and_revival_keep_separate_clocks() {
    let mut scripted = Motion::default();
    scripted.strike = Some(Strike::capture(1, &scripted, 0., Performance::default()));
    let mut normal = fired(1, Vec3::Z, vec3(0., 1.29, -0.1), 0.);
    let mut suspended = normal;
    let dt = 1. / 60.;
    for _ in 0..90 {
        scripted.step_collapse(true, 1., dt);
        normal.step_collapse(true, 1., dt);
        suspended.step_collapse(true, 0., dt);
    }
    assert!(scripted.strike_centers().is_none());
    assert_eq!(normal.collapse, 1.);
    assert!(normal.strike_centers().unwrap()[5].y < normal.floor + 0.25);
    assert!(
        suspended.collapse > 0. && suspended.strike_centers().unwrap()[5].y > suspended.floor + 1.
    );
    let mut normal_copy = normal;
    for _ in 0..72 {
        normal.step_collapse(false, 1., dt);
        normal_copy.step_collapse(true, 1., dt);
    }
    assert_eq!(normal.collapse, 0.);
    assert!(normal.strike.is_none());
    assert_eq!(normal_copy.collapse, 1.);
    assert!(normal_copy.strike_centers().is_some());
}

#[test]
fn revival_releases_the_body_and_the_next_scripted_death_has_no_impulse() {
    use crate::{game::Game, life::Effect, perception::Changes};
    let mut g = Game::new(613998).unwrap();
    g.start();
    g.automatic = false;
    let mut facts = Changes::default();
    let i = 1;
    let hit = g.people[i].cloth();
    g.affect(i, Effect::Kill, &mut facts).unwrap();
    g.strike_person(i, Vec3::X, hit, 1.);
    for _ in 0..90 {
        g.tick();
    }
    let fallen = g.people[i].strike_centers().unwrap();
    assert_eq!(g.people[i].collapse, 1.);
    assert_eq!(g.people[i].cloth(), fallen[3]);
    assert!(fallen[5].x - hit.x > 0.85);
    g.affect(i, Effect::Revive, &mut facts).unwrap();
    for _ in 0..72 {
        g.tick();
    }
    assert!(g.alive(i) && g.people[i].strike_centers().is_none());
    assert_eq!(g.people[i].collapse, 0.);
    g.affect(i, Effect::Kill, &mut facts).unwrap();
    for _ in 0..68 {
        g.tick();
    }
    assert!(g.people[i].strike.is_none());
    assert_eq!(g.people[i].collapse, 1.);
}

#[test]
fn a_startled_guest_keeps_the_duck_and_cover_until_their_weight_transfers() {
    let wardrobe = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
    let mut reflex = crate::reaction::Reaction::default();
    reflex.look = 0.81;
    reflex.recoil = 0.92;
    reflex.cover = 0.67;
    reflex.loud = true;
    let live = Motion {
        reaction: Some(reflex),
        alarm: true,
        ..Default::default()
    };
    let show = Performance::default();
    let before = wardrobe.sample(1, &live, 1.2, show);
    let mut impact = Strike::capture(1, &live, 1.2, show);
    impact.impulse(&live, Vec3::X, vec3(0., 1.34, 0.), 1.);
    let mut m = Motion {
        strike: Some(impact),
        ..Default::default()
    };
    let start = wardrobe.sample(1, &m, 2., show);
    m.collapse = 1. / (60. * Strike::DURATION);
    let next = wardrobe.sample(1, &m, 2., show);
    for (i, p) in wardrobe.actors()[1].joints.iter().enumerate() {
        assert!(before.bones[i].abs_diff_eq(start.bones[i], 0.0001));
        assert!(
            next.bones[i]
                .transform_point3(*p)
                .distance(start.bones[i].transform_point3(*p))
                < 0.088,
            "joint {i}"
        );
    }
}

#[test]
fn ribs_lead_the_head_and_one_foot_unweights_before_the_fall() {
    let wardrobe = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
    let actor = &wardrobe.actors()[1];
    for lateral in [-0.24, 0.24] {
        let mut m = fired(1, Vec3::Z, vec3(lateral, 1.29, -0.12), 0.);
        let b = m.strike.unwrap().solve(1.);
        let yaw = Quat::from_rotation_y(m.yaw);
        let (plant, free, wrist) = if b.sign > 0. {
            (32, 29, 18)
        } else {
            (29, 32, 8)
        };
        let mut at = |time: f32| {
            m.collapse = time / Strike::DURATION;
            let pose = wardrobe.sample(1, &m, time, Performance::default());
            let p = |j: usize| {
                yaw.inverse()
                    * (pose.bones[j].transform_point3(actor.joints[j]) - Vec3::Y * m.floor)
            };
            [
                p(1),
                (p(6) + p(16)) * 0.5,
                p(26),
                p(7) - p(17),
                p(plant),
                p(free),
                p(wrist),
            ]
        };
        let [hip, chest, head, elbows, anchor, shoe, _] = at(0.);
        let [_, ribs, skull, ..] = at(0.067);
        assert!(ribs.z - chest.z > 0.15 && ribs.z - chest.z > skull.z - head.z + 0.026);
        assert!(at(0.118)[3].length() > elbows.length() + 0.16);
        let [dip, _, _, _, planted, lifted, _] = at(0.158);
        assert!(hip.y - dip.y > 0.06);
        assert!(planted.distance(anchor) < 0.026 && lifted.y - shoe.y > 0.085);
        let stride = (at(0.26)[5] - shoe).with_y(0.).length();
        assert!((0.10..0.21).contains(&stride));

        // The shoulder unloads first. The head and folded wrist bounce
        // separately, then the wrist and trailing foot come to rest.
        let hit = at(b.shoulder);
        let contact = at(b.head_contact());
        let bounce = at(b.head_contact() + 0.09);
        let rest = at(b.shoulder + 0.23);
        assert!(bounce[1].y > hit[1].y + 0.025);
        assert!(bounce[2].y > contact[2].y + 0.02);
        assert!(bounce[6].y > rest[6].y + 0.025);
        assert!(bounce[5].y > rest[5].y + 0.025);
    }
}

#[test]
fn a_seated_foot_does_not_reverse_when_the_shin_passes_vertical() {
    let wardrobe = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
    let mut m = Motion {
        floor: 2.4,
        seated: 1.,
        travel: 0.74,
        ..Default::default()
    };
    let angle = 20_f32.to_radians();
    let ray = vec3(angle.sin(), -0.108, angle.cos());
    let mut hit = Strike::capture(8, &m, 1.067, Performance::default());
    hit.impulse(
        &m,
        ray,
        vec3(-0.136, m.floor + 0.89, 0.) - ray * 0.136,
        0.18,
    );
    m.strike = Some(hit);
    let mut foot = |tick: usize| {
        m.collapse = tick as f32 / (60. * Strike::DURATION);
        let pose = wardrobe.sample(8, &m, 0., Performance::default());
        pose.bones[29].transform_point3(wardrobe.actors()[8].joints[29])
    };
    let mut last = foot(0);
    for tick in 1..=36 {
        let next = foot(tick);
        assert!(next.distance(last) < 0.19, "ankle jumped on tick {tick}");
        last = next;
    }
}

#[test]
fn the_weight_bearing_knee_is_the_pivot_on_the_carpet_and_a_raised_floor() {
    let cast = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
    for (id, actor) in cast.actors().iter().enumerate() {
        for side in [-1., 1.] {
            let mut m = fired(id, Vec3::Z, vec3(side * 0.21, 1.29, -0.12), 0.);
            let strike = m.strike.unwrap();
            let b = strike.solve(1.);
            let [first, hip, chest] = strike.contact_phases();
            assert!(first < hip && hip < chest && chest < 1.);
            assert_eq!(strike.impact_phase(), hip);
            m.floor = if side > 0. { 2.4 } else { 0. };
            let floor = m.floor.max(crate::wardrobe::footing(m.pos));
            let knee = if b.sign > 0. { 31 } else { 28 };
            let mut pose = |t: f32| {
                m.collapse = (t / Strike::DURATION).min(1.);
                let frame = cast.sample(id, &m, t, Performance::default());
                let head = frame.bones[26].transform_point3(actor.joints[26]);
                let center = m.strike_centers().unwrap()[5];
                assert!(
                    head.distance(center) < 0.09,
                    "head {id} {t} {head} {center}"
                );
                [1, knee, knee + 1]
                    .map(|j| frame.bones[j].transform_point3(actor.joints[j]) - Vec3::Y * floor)
            };
            let [hips, plant, shoe] = pose(first * Strike::DURATION);
            let [caught, ..] = pose(b.knee + 2. / 30.);
            assert!(
                caught.y - pose(b.knee + 6. / 30.)[0].y > 0.08,
                "kneeling too long {id}"
            );
            assert!((0.05..0.085).contains(&plant.y), "floor {id} {plant}");
            assert!(
                (hips.y - caught.y).abs() < 0.06 && caught.y > 0.37,
                "uncaught {id} {hips} {caught}"
            );
            for tick in 1..=54 {
                let [_, pad, toe] = pose(b.knee + tick as f32 / 60.);
                assert!(
                    (pad - plant).with_y(0.).length() < 0.002 && (0.05..0.085).contains(&pad.y),
                    "knee {id} {tick} {pad} {plant}"
                );
                assert!((toe - shoe).with_y(0.).length() < 0.06, "shoe {id} {tick}");
            }
        }
    }
}

#[test]
fn the_roll_unwinds_after_impact_before_the_hands_and_head_come_to_rest() {
    let cast = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
    let actor = &cast.actors()[1];
    for ray in [Vec3::Z, Vec3::NEG_Z, Vec3::X, Vec3::NEG_X] {
        let mut m = fired(1, ray, vec3(0.18, 1.3, -0.12), 0.);
        let b = m.strike.unwrap().solve(1.);
        let mut at = |t: f32| {
            m.collapse = t / Strike::DURATION;
            let pose = cast.sample(1, &m, t, Performance::default());
            let p = |j: usize| pose.bones[j].transform_point3(actor.joints[j]);
            (
                p(6) - p(16),
                Quat::from_mat4(&pose.bones[26]),
                [p(11), p(21)],
            )
        };
        let (shoulders, skull, fingers) = at(b.shoulder + 0.22);
        let (rest, head, hands) = at(Strike::DURATION);
        assert!(shoulders.distance(rest) > 0.015, "shoulders {ray}");
        assert!(skull.angle_between(head) > 0.09, "head {ray}");
        assert!(
            fingers
                .into_iter()
                .zip(hands)
                .any(|(a, b)| a.distance(b) > 0.02),
            "hand {ray}"
        );
    }
}

#[test]
fn a_weak_oblique_hit_during_a_step_does_not_flip_the_knee() {
    let cast = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
    let actor = &cast.actors()[2];
    let mut m = Motion {
        floor: 2.4,
        gait: 0.63,
        travel: 0.74,
        ..Default::default()
    };
    let mut s = Strike::capture(2, &m, 1.06667, Performance::default());
    let angle = 100_f32.to_radians();
    let ray = vec3(angle.sin(), -0.108, angle.cos());
    s.impulse(
        &m,
        ray,
        vec3(-0.136, m.floor + 1.29, 0.) - ray * 0.136,
        0.18,
    );
    m.strike = Some(s);
    let mut previous = None::<[Vec3; 2]>;
    for tick in 0..=79 {
        m.collapse = tick as f32 / (60. * Strike::DURATION);
        let pose = cast.sample(2, &m, 0., Performance::default());
        let knees = [28, 31].map(|j| pose.bones[j].transform_point3(actor.joints[j]));
        if let Some(before) = previous {
            for (a, b) in before.into_iter().zip(knees) {
                assert!(a.distance(b) < 0.15, "knee flipped at {tick} {a} {b}");
            }
        }
        previous = Some(knees);
    }
}

#[test]
fn the_brace_folds_over_the_planted_hand() {
    let cast = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
    for (id, actor) in cast.actors().iter().enumerate() {
        for (side, seated) in [(-1., 0.), (1., 0.), (-1., 1.), (1., 1.)] {
            let mut m = fired(
                id,
                Vec3::Z,
                vec3(side * 0.21, 1.29 - 0.4 * seated, -0.12),
                seated,
            );
            let b = m.strike.unwrap().solve(1.);
            let arm = if b.sign > 0. { 16 } else { 6 };
            let out = Quat::from_rotation_y(m.yaw) * b.axis * -b.sign;
            let mut at = |t: f32| {
                m.collapse = t / Strike::DURATION;
                let pose = cast.sample(id, &m, t, Performance::default());
                [arm, arm + 1, arm + 2, arm + 5, 26]
                    .map(|j| pose.bones[j].transform_point3(actor.joints[j]) - Vec3::Y * m.floor)
            };
            let [catch, high, palm, finger, head] = at(b.land - 0.1);
            for step in 0..=9 {
                let [shoulder, elbow, wrist, tip, _] = at(b.land - 0.1 + step as f32 / 60.);
                assert!(
                    (palm - wrist).with_y(0.).length() < 0.005,
                    "wrist slid {id} {step}"
                );
                assert!(
                    (finger - tip).with_y(0.).length() < 0.012,
                    "fingers slid {id} {step}"
                );
                assert!((0.05..0.10).contains(&wrist.y) && elbow.y > 0.06);
                assert!(
                    (elbow - shoulder).dot(out) > 0.04,
                    "elbow tucked {id} {step}"
                );
                let bend = (elbow - shoulder).angle_between(wrist - elbow);
                assert!((0.42..2.60).contains(&bend), "elbow {id} {step} {bend}");
            }
            let [low, folded, _, _, skull] = at(b.shoulder);
            assert!(
                high.y > folded.y + 0.06 && catch.y > low.y + 0.15 && head.y > skull.y + 0.20,
                "stalled {id}"
            );
        }
    }
}
