use super::*;
use crate::data::Resources;
use std::f32::consts::TAU;

pub(super) fn check(rack: &Wardrobe, id: usize, bones: &[Mat4; PALETTE]) {
    let rest = &rack.actors()[model_id(id)].joints;
    let at = |j: usize| bones[j].transform_point3(rest[j]);
    for (j, m) in bones.iter().enumerate() {
        // The train is a cloth deformation channel.
        if j == BONES {
            continue;
        }
        let r = Mat3::from_mat4(*m);
        assert!(
            m.is_finite()
                && (r.determinant() - 1.).abs() < 0.00004
                && (r.transpose() * r).abs_diff_eq(Mat3::IDENTITY, 0.00004),
            "nonrigid {id} joint {j}: {r}"
        );
        if (1..33).contains(&j) {
            let p = rack.index.parents[j] as usize;
            assert!(
                (at(j).distance(at(p)) - rest[j].distance(rest[p])).abs() < 0.00003,
                "length {id} joint {j}"
            );
        }
    }
    let limits = |j: usize, axis: Vec3, swing: f32, roll: f32| {
        let parent = rack.index.parents[j] as usize;
        let rel = Quat::from_mat4(&bones[parent]).inverse() * Quat::from_mat4(&bones[j]);
        let angle = 2. * rel.xyz().dot(axis).abs().atan2(rel.w.abs());
        assert!(
            axis.angle_between(rel * axis) <= swing + 0.0001 && angle <= roll + 0.0001,
            "joint {id} {j} roll {angle}"
        );
    };
    for j in 2..=4 {
        limits(j, Vec3::Y, 0.46, 0.46);
    }
    for j in [5, 15] {
        limits(j, Vec3::X, 0.62, 0.36);
    }
    for j in [25, 26] {
        limits(j, Vec3::Y, 0.94, 1.1);
    }
    for j in [29, 32] {
        limits(j, Vec3::X, 0.61, 0.88);
    }
    for u in [6, 16, 27, 30] {
        let a = rest[u + 1] - rest[u];
        let b = rest[u + 2] - rest[u + 1];
        if u < 27 {
            limits(u, a.normalize(), 2.69, 2.32);
        } else {
            limits(u, a.normalize(), 2.32, 1.28);
        }
        let first = (at(u + 1) - at(u)).normalize();
        let second = (at(u + 2) - at(u + 1)).normalize();
        if u < 27 {
            // Reconstruct the neutral frame from the segment directions,
            // independently of the solver's quaternions. Axial motion is
            // pronation/supination only, with no twist left in the wrist.
            let w = u + 2;
            let thumb = (-first).reject_from_normalized(second).normalize();
            let fore = Quat::from_mat4(&bones[u + 1]).normalize();
            let rolled = fore * (-a).reject_from_normalized(b.normalize()).normalize();
            assert!(thumb.angle_between(rolled) < 1.481, "forearm {id} {u}");
            let bind = hand_frame(rest[w + 1] - rest[w], rest[w + 4] - rest[w]);
            let basis = hand_frame(second, rolled);
            let hand = Mat3::from_mat4(bones[w]) * bind;
            let q = Quat::from_mat3(&(basis.transpose() * hand)).normalize();
            let v = if q.w < 0. { -q } else { q }.to_scaled_axis();
            let radial = if v.x < 0. { 20. } else { 32. };
            let flex = if v.y * rest[u].x.signum() < 0. {
                75.
            } else {
                70.
            };
            assert!(
                v.z.abs() < 0.0002
                    && (v.x.to_degrees() / radial).hypot(v.y.to_degrees() / flex) < 1.001,
                "wrist {id} {w} {v}"
            );
            for (k, limit) in [1.20, 1.70, 1.16].into_iter().enumerate() {
                let i = w + k;
                let flex = Quat::from_mat4(&bones[i]).inverse() * Quat::from_mat4(&bones[i + 1]);
                let hinge = -rest[u].x.signum() * bind.y_axis;
                let angle = 2. * hinge.dot(flex.xyz()).atan2(flex.w);
                let angle = (angle + TAU * 0.5).rem_euclid(TAU) - TAU * 0.5;
                let min = [-0.70, -0.08, 0.][k];
                assert!(
                    flex.xyz().cross(hinge).length() < 0.0001
                        && angle >= min - 0.0001
                        && angle < limit + 0.0001,
                    "finger {id} {i} {angle}"
                );
            }
        }
        let normal = bones[u].transform_vector3(a.cross(b).normalize());
        let angle = normal
            .dot(first.cross(second))
            .atan2(first.dot(second))
            .to_degrees();
        assert!(
            normal.dot(second).abs() < 0.0002 && (0.1..=150.01).contains(&angle),
            "hinge {id} {u} {angle} off plane {}",
            normal.dot(second)
        );
    }
}

#[test]
fn the_final_palette_obeys_the_rig_even_during_abrupt_transitions() {
    let rack = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
    let mut momentum = momentum::Momentum::default();
    for id in 0..CAST {
        for i in 0..190 {
            let t = i as f32 / 60.;
            let phase = (i % 10) as f32 / 9.;
            let mut m = Motion::default();
            match i / 10 {
                0 => m.ease = 1.,
                1 | 2 => {
                    m.travel = t * 3.;
                    m.gait = 1.;
                    m.pump = phase;
                    m.speed = 4. * phase;
                }
                3 => m.dance = 1.,
                4 => {
                    m.gesture = Gesture::Sit;
                    m.seated = phase;
                }
                5 => {
                    m.gesture = Gesture::Piano;
                    m.seated = 1.;
                }
                6 => {
                    m.shove = phase;
                    m.warning = 1.;
                }
                7 => m.swing = phase,
                8 => m.burn_for = t,
                9 => m.collapse = phase,
                10 => m.applause = phase,
                11 => m.social = phase,
                12 => m.tray = true,
                13 => {
                    m.gesture = Gesture::Pose;
                    m.lean = phase;
                    m.clasp = vec3(0.33, 1.17, 0.25);
                }
                18 => {
                    let mut reaction = crate::reaction::Reaction::default();
                    reaction.cover = phase;
                    reaction.brace = phase;
                    reaction.look = 1.;
                    reaction.loud = true;
                    m.reaction = Some(reaction);
                    m.alarm = true;
                }
                _ => {
                    m.gesture = [
                        Gesture::Camera,
                        Gesture::Toast,
                        Gesture::Key,
                        Gesture::Tickets,
                    ][i / 10 - 14]
                }
            }
            let mut pose = rack.sample(
                id,
                &m,
                t,
                Performance {
                    clock: t,
                    ..Default::default()
                },
            );
            check(&rack, id, &pose.bones);
            momentum.carry(&rack, id, &m, t, &mut pose);
            check(&rack, id, &pose.bones);
        }
    }
}

#[test]
fn joined_palms_survive_the_turn_and_dip() {
    let rack = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
    let mut previous = None::<[Quat; 2]>;
    let mut momentum = momentum::Momentum::default();
    for i in 0..=2200 {
        let beats = i as f32 / 40.;
        let clock = beats * 60. / 86.;
        let show = Performance {
            clock,
            beat: beats * TAU,
            yaw: waltz::path(beats).1,
            ..Default::default()
        };
        let [a, b] = [0, 1].map(|id| {
            let (pos, yaw) = waltz::place(&show, id == 0);
            let m = Motion {
                gesture: Gesture::Duet,
                pos,
                yaw,
                ..Default::default()
            };
            let mut p = rack.sample(id, &m, clock, show);
            momentum.carry(&rack, id, &m, clock, &mut p);
            check(&rack, id, &p.bones);
            p
        });
        let wrists = [a.bones[18], b.bones[8]].map(|m| Quat::from_mat4(&m));
        if (2.6..52.8).contains(&beats) {
            let line = b.palms[1] - a.palms[0];
            let gap = line.length();
            let normals = [0, 1].map(|id| {
                let rest = &rack.actors()[id].joints;
                let w = [18, 8][id];
                let bind = hand_frame(rest[w + 1] - rest[w], rest[w + 4] - rest[w]);
                wrists[id] * bind.x_axis * [1., -1.][id]
            });
            assert!(
                normals[0].dot(normals[1]) < -0.70,
                "palms turned away at {beats}"
            );
            assert!(
                normals[0].dot(line) > 0.015 && normals[1].dot(-line) > 0.015,
                "palms crossed at {beats}"
            );
            assert!((0.021..0.031).contains(&gap), "{beats} gap {gap}");
            for (w, last) in wrists.into_iter().zip(previous.unwrap()) {
                assert!(
                    w.angle_between(last) < 0.18,
                    "beat {beats} turn {}",
                    w.angle_between(last)
                );
            }
        }
        previous = Some(wrists);
    }
}

#[test]
fn gravity_changes_the_impact_clock_without_breaking_the_links() {
    let rack = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
    for (id, gravity) in [(0, 0.), (1, 0.01), (9, 1.), (14, 16.)] {
        let mut m = Motion {
            yaw: 1.1,
            floor: 2.4,
            ..Default::default()
        };
        let mut plain = m;
        let mut impact = Strike::capture(id, &m, 1., Default::default());
        impact.impulse(&m, vec3(0.9, 0.8, -0.6), vec3(0.13, 3.7, -0.1), 100.);
        m.strike = Some(impact);
        let mut momentum = momentum::Momentum::default();
        for i in 0..180 {
            let t = i as f32 / 60.;
            plain.step_collapse(true, gravity, 1. / 60.);
            check(
                &rack,
                id,
                &rack.sample(id, &plain, t, Default::default()).bones,
            );
            m.step_collapse(true, gravity, 1. / 60.);
            let mut p = rack.sample(id, &m, t, Default::default());
            check(&rack, id, &p.bones);
            momentum.carry(&rack, id, &m, t, &mut p);
            let room = Mat4::from_rotation_z(std::f32::consts::PI) * Mat4::from_rotation_x(t);
            check(&rack, id, &p.bones.map(|b| room * b));
        }
        if gravity < 1. {
            assert!((0.11..0.5).contains(&m.collapse));
            assert!((0.05..0.5).contains(&plain.collapse));
            for _ in 0..90 {
                plain.step_collapse(true, 1., 1. / 60.);
            }
        } else {
            assert_eq!(m.collapse, 1.);
        }
        assert_eq!(plain.collapse, 1.);
    }
}

#[test]
fn a_water_figure_and_the_sleeves_follow_the_same_joints() {
    let dir = Resources::locate().unwrap().wardrobe;
    let rack = Wardrobe::load(&dir).unwrap();
    let id = 9;
    let actor = &rack.actors()[id];
    let (mut vertices, _) = actor.mesh(&dir).unwrap();
    actor.fit_forearms(&mut vertices);
    for sleeve in EYES + 2..PALETTE {
        assert!(vertices.iter().any(|v| v.joints[0] as usize == sleeve));
    }
    let samples = [
        Motion::default(),
        Motion {
            warning: 1.,
            shove: 1.,
            ..Default::default()
        },
    ]
    .map(|m| rack.sample(id, &m, 1., Default::default()).bones);
    for i in 0..=24 {
        let bones = rack.between_poses(id, &samples, i as f32 / 24.);
        check(&rack, id, &bones);
        for (k, e) in [7, 17].into_iter().enumerate() {
            let near = EYES + 2 + k * 2;
            for j in [e, e + 1] {
                let p = actor.joints[j];
                for sleeve in [near, near + 1] {
                    assert!(
                        bones[sleeve]
                            .transform_point3(p)
                            .distance(bones[e].transform_point3(p))
                            < 0.00001
                    );
                }
            }
            let [a, b, c] = [near, near + 1, e].map(|j| Quat::from_mat4(&bones[j]));
            assert!(a.slerp(c, 0.5).angle_between(b) < 0.003);
        }
    }
}
#[test]
fn the_pole_selects_a_bend_even_at_the_reach_limits() {
    let (a, b) = (0.29, 0.23);
    for direction in [Vec3::X, Vec3::NEG_Y, Vec3::Z] {
        for pole in [direction, Vec3::ZERO, Vec3::Y, Vec3::NEG_X] {
            let mut previous = 0.;
            for d in [0., 0.01, 0.14, 0.26, 0.518, 0.519, 0.520, 0.521, 12.] {
                let (elbow, end) = Rig::bend(a, b, direction * d, pole);
                assert!((elbow.length() - a).abs() < 0.00001);
                assert!((elbow.distance(end) - b).abs() < 0.00001);
                assert!(end.length() >= previous);
                previous = end.length();
                assert!(elbow.angle_between(end - elbow).to_degrees() <= 150.01);
                if d > 0. && pole.cross(direction).length() > 0.1 {
                    assert!(elbow.dot(pole) > 0.);
                }
            }
        }
    }
}

/// Test the skinned hands too. A pair of bone landmarks can be in
/// exactly the right place while a pre-curled finger goes through skin.
#[test]
fn flat_holds_clear_the_other_hand() {
    let dir = Resources::locate().unwrap().wardrobe;
    let rack = Wardrobe::load(&dir).unwrap();
    let mesh = [0, 1].map(|id| {
        let (mut v, _) = rack.actors()[id].mesh(&dir).unwrap();
        rack.actors()[id].fit_forearms(&mut v);
        let w = if id == 0 { 18 } else { 8 };
        v.into_iter()
            .filter(|v| (w..w + 7).contains(&v.joints[0]))
            .collect::<Vec<_>>()
    });

    for step in 11..=211 {
        let beat = step as f32 * 0.25;
        let show = Performance {
            clock: beat * 60. / 86.,
            beat: beat * TAU,
            ..Default::default()
        };
        let poses = [0, 1].map(|id| {
            let (pos, yaw) = waltz::place(&show, id == 0);
            let m = Motion {
                pos,
                yaw,
                gesture: Gesture::Duet,
                ..Default::default()
            };
            rack.sample(id, &m, show.clock, show)
        });
        let origin = poses[0].palms[0];
        let basis = hand_frame(poses[1].palms[1] - origin, Vec3::X);
        // Compare the two opposing depth envelopes in 4 mm cells.
        let mut plane = [[f32::NEG_INFINITY; 64]; 64];
        let mut overlap = f32::NEG_INFINITY;
        for id in 0..2 {
            for v in &mesh[id] {
                let p = v
                    .joints
                    .into_iter()
                    .zip(v.weights)
                    .map(|(j, w)| poses[id].bones[j as usize].transform_point3(v.pos.into()) * w)
                    .sum::<Vec3>();
                let p = basis.transpose() * (p - origin);
                let (x, y) = (
                    (p.x / 0.004 + 32.).round() as i32,
                    (p.y / 0.004 + 32.).round() as i32,
                );
                if (0..64).contains(&x) && (0..64).contains(&y) {
                    let cell = &mut plane[x as usize][y as usize];
                    if id == 0 {
                        *cell = cell.max(p.z);
                    } else {
                        overlap = overlap.max(*cell - p.z);
                    }
                }
            }
        }
        // Allow one cell for vertex spacing and soft tissue.
        assert!(
            (-0.016..0.004).contains(&overlap),
            "beat {beat} skin overlap {overlap}"
        );
    }
}

#[test]
fn a_shielding_palm_has_room_in_front_of_the_nose() {
    let dir = Resources::locate().unwrap().wardrobe;
    let rack = Wardrobe::load(&dir).unwrap();
    let actor = &rack.actors()[9];
    let (vertices, _) = actor.mesh(&dir).unwrap();
    let head = actor.joints[26];
    let nose = vertices
        .iter()
        .filter(|v| v.joints[0] == 26 && v.pos[0].abs() < 0.02)
        .map(|v| v.pos[2] - head.z)
        .fold(0., f32::max);
    let mut reaction = crate::reaction::Reaction::default();
    reaction.look = 1.;
    reaction.cover = 0.96;
    reaction.loud = true;
    reaction.brace = 0.8;
    let m = Motion {
        alarm: true,
        reaction: Some(reaction),
        ..Default::default()
    };
    let pose = rack.sample(9, &m, 0., Default::default());
    let face = pose.bones[26].inverse();
    let shielding = pose
        .palms
        .map(|p| face.transform_point3(p) - head)
        .into_iter()
        .min_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
        .unwrap();
    assert!(
        shielding.z > nose + 0.03 && shielding.length() < 0.25,
        "nose {nose}, hand {shielding}"
    );
}
