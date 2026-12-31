use super::*;
use crate::{data::Resources, reaction::Reaction};

fn wardrobe() -> Wardrobe {
    Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap()
}

fn planted(a: &Pose, b: &Pose) {
    for foot in [29, 32] {
        assert!(
            a.bones[foot].abs_diff_eq(b.bones[foot], 0.0003),
            "foot {foot} moved"
        );
    }
}

#[test]
fn a_free_palm_can_signal_stop_even_at_the_keyboard() {
    let cast = wardrobe();
    for id in 8..16 {
        for seated in [0., 1.] {
            let m = Motion {
                alarm: true,
                seated,
                gesture: if seated == 1. {
                    Gesture::Piano
                } else {
                    Gesture::Watch
                },
                ..Default::default()
            };
            let before = cast.sample(id, &m, 1.3, Default::default());
            let stop = cast.sample(id, &Motion { warning: 1., ..m }, 1.3, Default::default());
            let j = &cast.actors()[id].joints;
            let hand = stop.bones[8];
            let finger = hand.transform_vector3(j[9] - j[8]).normalize();
            let thumb = hand.transform_vector3(j[12] - j[8]);
            let head = stop.bones[26].transform_point3(j[26]);
            assert!(
                finger.y > 0.93 && finger.cross(thumb).normalize().z > 0.9,
                "guest {id} seated {seated} {finger}"
            );
            let lift = stop.palms[1] - head;
            assert!(
                lift.z > 0.23 && lift.y > -0.19 && lift.y < 0.02,
                "guest {id} {lift}"
            );
            assert!(
                stop.palms[0].y < stop.palms[1].y - if seated > 0. { 0.18 } else { 0.29 },
                "guest {id} seated {seated} {:?}",
                stop.palms
            );
            if seated > 0. {
                assert!(before.palms[0].distance(stop.palms[0]) < 0.001);
            }
            planted(&before, &stop);
        }
    }
}

#[test]
fn both_open_hands_meet_the_same_chest_before_the_elbows_lock() {
    let cast = wardrobe();
    for id in 8..16 {
        let j = &cast.actors()[id].joints;
        for t in [0., 1.3, 3.1] {
            let m = Motion {
                alarm: true,
                warning: 1.,
                ..Default::default()
            };
            let start = cast.sample(id, &m, t, Default::default());
            let push = cast.sample(id, &Motion { shove: 1., ..m }, t, Default::default());
            planted(&start, &push);
            assert!(
                push.bones[1].transform_point3(j[1]).z
                    > start.bones[1].transform_point3(j[1]).z + 0.035
            );
            assert!(
                (push.palms[0].z - push.palms[1].z).abs() < 0.01,
                "guest {id} {:?}",
                push.palms
            );
            for (i, wrist) in [18, 8].into_iter().enumerate() {
                let sign = i as f32 * 2. - 1.;
                let at = |k: usize| push.bones[k].transform_point3(j[k]);
                let palm = push.palms[i];
                let fingers = (at(wrist + 1) - at(wrist)).normalize();
                let thumb = at(wrist + 4) - at(wrist);
                assert!(
                    palm.z > 0.53 && (0.065..0.19).contains(&(sign * palm.x)),
                    "guest {id} {palm}"
                );
                assert!(fingers.y > 0.9 && sign * fingers.cross(thumb).normalize().z > 0.91);
                let fore = at(wrist) - at(wrist - 1);
                assert!(fore.angle_between(at(wrist - 1) - at(wrist - 2)) > 0.16);
                assert!(fore.angle_between(fingers) < 1.46);
            }
        }
    }
}

#[test]
fn either_fist_can_strike_the_centerline_while_the_other_guards() {
    let cast = wardrobe();
    let mut guard = Reaction::default();
    guard.guard = 1.;
    guard.look = 1.;
    guard.cover = 0.91;
    guard.brace = 0.36;
    for id in 8..16 {
        let j = &cast.actors()[id].joints;
        for reaction in [Some(guard), None] {
            let m = Motion {
                alarm: true,
                reaction,
                ..Default::default()
            };
            let rest = cast.sample(id, &m, 1., Default::default());
            for offhand in [true, false] {
                let p = cast.sample(
                    id,
                    &Motion {
                        offhand,
                        swing: 1.,
                        ..m
                    },
                    1.,
                    Default::default(),
                );
                let strike = p.palms[usize::from(!offhand)];
                let cheek = p.bones[26].transform_point3(j[26]);
                assert!(
                    strike.z > 0.65 && strike.x.abs() < 0.09 && strike.y > 1.35,
                    "guest {id} {offhand} {strike}"
                );
                assert!(cheek.distance(p.palms[usize::from(offhand)]) < 0.29);
                planted(&rest, &p);
            }
        }
    }
}

#[test]
fn a_hand_occupied_by_a_prop_keeps_its_grip() {
    let cast = wardrobe();
    for (id, gesture, grips) in [
        (0, Gesture::Idle, &[0][..]),
        (2, Gesture::Idle, &[0][..]),
        (13, Gesture::Idle, &[1][..]),
        (2, Gesture::Camera, &[0, 1][..]),
        (7, Gesture::Tickets, &[0, 1][..]),
    ] {
        let m = Motion {
            gesture,
            ..Default::default()
        };
        let normal = cast.sample(id, &m, 1., Default::default());
        let stop = cast.sample(
            id,
            &Motion {
                warning: 1.,
                shove: 1.,
                ..m
            },
            1.,
            Default::default(),
        );
        assert_eq!(normal.held.unwrap(), stop.held.unwrap());
        for &s in grips {
            assert!(normal.palms[s].distance(stop.palms[s]) < 0.001);
        }
    }
}

#[test]
fn an_interrupted_shove_or_cross_keeps_the_captured_hand_pose() {
    let cast = wardrobe();
    for live in [
        Motion {
            warning: 1.,
            shove: 0.91,
            ..Default::default()
        },
        Motion {
            offhand: true,
            swing: 0.95,
            ..Default::default()
        },
    ] {
        let before = cast.sample(9, &live, 1., Default::default());
        let mut hit = Strike::capture(9, &live, 1., Default::default());
        hit.impulse(&live, Vec3::X, vec3(0., 1.3, 0.), 1.);
        let after = cast.sample(
            9,
            &Motion {
                strike: Some(hit),
                ..Default::default()
            },
            1.5,
            Default::default(),
        );
        for (a, b) in before.palms.into_iter().zip(after.palms) {
            assert!(a.distance(b) < 0.001, "{a} {b}");
        }
    }
}

#[test]
fn the_hand_turns_without_flipping_or_moving_the_feet() {
    let cast = wardrobe();
    for id in 8..16 {
        let mut last = None::<Pose>;
        for tick in 0..=60 {
            let t = tick as f32 / 60.;
            let m = Motion {
                alarm: true,
                yaw: 0.87,
                warning: (2. * t).min(1.),
                shove: (2. * t - 1.).max(0.),
                ..Default::default()
            };
            let p = cast.sample(id, &m, t, Default::default());
            let idle = cast.sample(
                id,
                &Motion {
                    warning: 0.,
                    shove: 0.,
                    ..m
                },
                t,
                Default::default(),
            );
            planted(&p, &idle);
            if let Some(prev) = last {
                for wrist in [8, 18] {
                    let turn = Quat::from_mat4(&p.bones[wrist])
                        .angle_between(Quat::from_mat4(&prev.bones[wrist]));
                    assert!(turn < 0.47, "guest {id} tick {tick} turned {turn}");
                }
                for (a, b) in p.palms.into_iter().zip(prev.palms) {
                    assert!(
                        a.distance(b) < 0.11,
                        "guest {id} tick {tick} moved {}",
                        a.distance(b)
                    );
                }
            }
            last = Some(p);
        }
    }
}

#[test]
fn close_contact_stays_in_front_of_the_eyes_and_on_the_committed_line() {
    let cast = wardrobe();
    for id in 8..16 {
        let j = &cast.actors()[id].joints;
        let m = Motion {
            alarm: true,
            look_at: vec3(0., 1.63, 0.68),
            attention: 1.,
            ..Default::default()
        };
        let push = cast.sample(
            id,
            &Motion {
                warning: 1.,
                shove: 1.,
                ..m
            },
            1.,
            Default::default(),
        );
        for h in push.palms {
            assert!((h.z - 0.514).abs() < 0.006 && h.y > 1.47, "guest {id} {h}");
        }
        for offhand in [true, false] {
            let motion = Motion {
                offhand,
                swing: 1.,
                ..m
            };
            let p = cast.sample(id, &motion, 1., Default::default());
            let dodge = cast.sample(
                id,
                &Motion {
                    look_at: m.look_at + 0.5 * Vec3::X,
                    ..motion
                },
                1.,
                Default::default(),
            );
            let k = usize::from(!offhand);
            let h = p.palms[k];
            assert!(h.y > 1.56 && (0.50..0.58).contains(&h.z), "guest {id} {h}");
            assert!(
                h.distance(dodge.palms[k]) < 0.004,
                "guest {id} {h} {:?}",
                dodge.palms[k]
            );
            let wrist = [18, 8][k];
            let at = |i: usize| p.bones[i].transform_point3(j[i]);
            assert!((h - at(wrist)).angle_between(at(wrist) - at(wrist - 1)) < 0.16);
        }
    }
}

#[test]
fn grief_and_a_loud_reflex_take_priority_over_the_warning() {
    let cast = wardrobe();
    for (id, partner) in [(0, true), (9, false)] {
        let mut r = Reaction::default();
        r.look = 1.;
        r.cover = 0.81;
        r.partner = partner;
        r.witnessed = partner;
        r.loud = !partner;
        let m = Motion {
            reaction: Some(r),
            ..Default::default()
        };
        let expected = cast.sample(id, &m, 1., Default::default());
        let interrupted = cast.sample(
            id,
            &Motion {
                warning: 1.,
                shove: 1.,
                ..m
            },
            1.,
            Default::default(),
        );
        assert_eq!(expected.bones, interrupted.bones);
    }
}

/// Frightened, covering and striking bodies, from arms down through the gather
/// to a full swing at someone within reach.
/// `check` can ask where a bone takes the direction from one joint to the next.
fn alarmed(mut check: impl FnMut(usize, &Motion, &dyn Fn(usize, usize) -> Vec3)) {
    let cast = wardrobe();
    for id in [3, 5, 8, 9, 10, 12, 13, 14, 18, 22] {
        let j = &cast.actors()[model_id(id)].joints;
        for n in 0..72 {
            let part = |k: usize| ((n * k) % 7) as f32 / 6.;
            let mut r = Reaction::default();
            r.guard = [0., 1., 1.][n % 3];
            r.look = 1.;
            r.cover = part(1);
            r.brace = 0.36;
            r.run = part(3) * (1. - r.guard);
            r.ears = n % 4 == 0;
            let m = Motion {
                alarm: true,
                reaction: Some(r),
                offhand: n % 2 == 0,
                swing: [-0.3, 0., 0.3, 0.6, 1.][(n / 7 + id) % 5] * r.guard,
                gait: part(5) * 0.5,
                look_at: vec3(0., 1.63, [0.68, 0.9, 1.3][n / 3 % 3]),
                ..Default::default()
            };
            let p = cast.sample(id, &m, 0.31 * n as f32, Default::default());
            check(id, &m, &|bone, from| {
                p.bones[bone].transform_vector3(j[from + 1] - j[from])
            });
        }
    }
}

#[test]
fn a_strike_is_a_closed_fist() {
    alarmed(|id, m, turned| {
        let r = m.reaction.unwrap();
        for wrist in [8, 18] {
            // The fingers are a little bent at rest, so follow the hand's own
            // direction through the middle joint.
            let [hand, finger] = [wrist, wrist + 2].map(|bone| turned(bone, wrist));
            let fold = hand.angle_between(finger).to_degrees();
            let closed = r.guard < 1. || r.cover < 1. || fold > 160.;
            assert!(closed, "guest {id}: the fingers stop at {fold}");
        }
    });
}

#[test]
fn no_wrist_folds_back_and_a_striking_one_is_straight() {
    let mut most = 0_f32;
    let mut hits = 0;
    alarmed(|id, m, turned| {
        let r = m.reaction.unwrap();
        for wrist in [8, 18] {
            let [arm, hand] = [wrist - 1, wrist].map(|bone| turned(bone, bone));
            let bend = arm.angle_between(hand).to_degrees();
            let strikes = (wrist == 18) == m.offhand && m.swing == 1.;
            let fist = strikes && r.guard == 1. && r.cover == 1.;
            hits += usize::from(fist);
            let limit = if fist { 26. } else { 72. };
            assert!(bend < limit, "guest {id} bends wrist {wrist} by {bend}");
            most = most.max(bend);
        }
    });
    assert!(most > 30. && hits > 5, "{most} {hits}");
}
