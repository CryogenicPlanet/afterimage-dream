use super::*;
use crate::design::Material;

const WAIST: [(f32, f32); 5] = [
    (0.04, 0.),
    (0.04, 0.05),
    (0.004, 0.08),
    (0.04, 0.11),
    (0.04, 0.16),
];

fn fill(profile: &[(f32, f32)], level: f32, drain: f32, repose: f32) -> Fill {
    assert!(valid(profile, level, drain, repose));
    let form = Shape::Fill {
        profile: profile.to_vec(),
        level,
        drain,
        repose,
    };
    Fill::new(&form, Material::Opal.surface(None), V::ZERO, Quat::IDENTITY).unwrap()
}

fn lie(up: V, volumes: Vec<f32>, pour: Option<(usize, usize)>) -> Lie {
    Lie {
        ups: [up; MAX_CHAMBERS],
        grav: up,
        heaps: [0.; MAX_CHAMBERS],
        volumes,
        pour,
    }
}

/// Signed volume of the closed cut, and how far it strays from the vessel.
fn measure(f: &Fill, lie: &Lie) -> f32 {
    let mut m = Model::default();
    f.cut(&mut m, lie);
    let y_min = f.profile[0].1;
    let y_max = f.profile[f.profile.len() - 1].1;
    let mut volume = 0.;
    for p in m.finish().parts {
        for v in &p.vertices {
            let at = V::from(v.position);
            assert!(at.is_finite() && V::from(v.normal).is_normalized());
            assert!(
                at.y >= y_min - 1e-5 && at.y <= y_max + 1e-5,
                "{at} leaves vertical bounds [{y_min}, {y_max}]"
            );
            assert!(
                at.x.hypot(at.z) <= f.radius(at.y) + 1e-5,
                "{at} leaves the wall"
            );
        }
        for t in p.indices.chunks(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| V::from(p.vertices[i as usize].position));
            volume += a.dot(b.cross(c)) / 6.;
        }
    }
    volume
}

#[test]
fn a_cut_is_closed_and_keeps_its_volume_at_every_attitude() {
    let globe = (0..=12)
        .map(|i| (PI * i as f32 / 12.).sin_cos())
        .map(|(s, c)| (s.max(0.) * 0.3, 0.3 - c * 0.3))
        .collect::<Vec<_>>();
    for (profile, drain) in [
        (vec![(0.02, 0.), (0.02, 0.12)], 0.),
        (globe, 0.),
        (WAIST.to_vec(), 0.),
        (WAIST.to_vec(), 5.),
    ] {
        let f = fill(&profile, 0.4, drain, 0.);
        let total = f.chambers.iter().map(|c| c.capacity).sum::<f32>() * 0.4;
        for degrees in [0, 1, 20, 45, 89, 90, 91, 130, 179, 180] {
            for heading in [0., 1.1] {
                let a = (degrees as f32).to_radians();
                let up = radial(heading) * a.sin() + V::Y * a.cos();
                let got = measure(&f, &lie(up, f.rest(up), None));
                assert!(
                    (got / total - 1.).abs() < 0.035,
                    "{} rows at {degrees}°: {got} for {total}",
                    profile.len()
                );
            }
        }
    }
}

fn run(f: &Fill, flow: &mut Flow, pose: impl Fn(f32) -> Mat4, gravity: f32, seconds: f32) -> usize {
    (1..=(seconds * 60.).round() as usize)
        .filter(|&i| f.step(flow, pose(i as f32 / 60.), gravity, 1. / 60.))
        .count()
}

#[test]
fn liquid_sways_then_rests_level_and_stops_cutting_meshes() {
    let f = fill(&[(0.03, 0.), (0.03, 0.2)], 0.5, 0., 0.);
    let mut flow = f.start(Mat4::IDENTITY);
    let tip = |t: f32| Mat4::from_rotation_z(1.2 * (t / 0.5).min(1.));
    let mut sway = 0_f32;
    let cuts = (1..=30)
        .filter(|&i| {
            let cut = f.step(&mut flow, tip(i as f32 / 60.), 1., 1. / 60.);
            sway = sway.max(flow.leans[0].angle_between(V::Y));
            cut
        })
        .count();
    assert!(
        cuts > 10 && (0.03..0.8).contains(&sway),
        "{cuts} cuts, {sway} sway"
    );
    run(&f, &mut flow, |_| tip(1.), 1., 4.);
    assert_eq!(flow.leans[0], V::Y);
    assert_eq!(run(&f, &mut flow, |_| tip(1.), 1., 1.), 0);
    // Without weight nothing pulls the surface level again.
    let before = flow.leans[0];
    run(&f, &mut flow, |_| Mat4::IDENTITY, 0., 1.);
    assert!(before.angle_between(flow.leans[0]) > 0.1);
}

#[test]
fn grains_hold_their_slope() {
    let f = fill(&[(0.03, 0.), (0.03, 0.2)], 0.5, 0., 32.);
    for (degrees, expected) in [(20_f32, 20_f32), (75., 32.), (180., 32.)] {
        let mut flow = f.start(Mat4::IDENTITY);
        let pose = Mat4::from_rotation_z(degrees.to_radians());
        run(
            &f,
            &mut flow,
            |t| Mat4::from_rotation_z(degrees.to_radians() * t.min(1.)),
            1.,
            3.,
        );
        run(&f, &mut flow, |_| pose, 1., 1.);
        let slope = flow.leans[0].angle_between(V::Y).to_degrees();
        assert!((slope - expected).abs() < 0.5, "{degrees}: {slope}");
    }
}

#[test]
fn pouring_grains_bury_the_slope_of_the_last_turn() {
    let f = fill(&WAIST, 0.4, 6., 32.);
    let mut flow = f.start(Mat4::IDENTITY);
    run(
        &f,
        &mut flow,
        |t| Mat4::from_rotation_z(PI * t.min(1.)),
        1.,
        1.5,
    );
    assert!(flow.leans[0].angle_between(V::Y) > 0.3);
    run(&f, &mut flow, |_| Mat4::from_rotation_z(PI), 1., 7.);
    assert!(flow.pour.is_none() && flow.leans[0].angle_between(V::Y) < 0.06);
}

#[test]
fn a_neck_meters_the_whole_load_once_per_turn() {
    let f = fill(&WAIST, 0.4, 6., 0.);
    assert_eq!(f.chambers.len(), 2);
    let mut flow = f.start(Mat4::IDENTITY);
    let total = flow.volumes[0];
    assert_eq!(flow.volumes[1], 0.);
    let over = |_| Mat4::from_rotation_z(PI);
    run(&f, &mut flow, over, 1., 3.);
    assert!(
        (flow.volumes[0] / total - 0.5).abs() < 0.03,
        "{:?}",
        flow.volumes
    );
    assert_eq!(flow.pour, Some((0, 1)));
    // On its side nothing crosses, once the surface has settled.
    let side = |_| Mat4::from_rotation_z(PI / 2.);
    run(&f, &mut flow, side, 1., 3.);
    let held = flow.volumes.clone();
    run(&f, &mut flow, side, 1., 2.);
    assert_eq!(flow.volumes, held);
    run(&f, &mut flow, over, 0., 1.);
    assert_eq!(flow.volumes, held);
    run(&f, &mut flow, over, 1., 4.);
    assert!(flow.volumes[0] < total * 0.02 && flow.pour.is_none());
    assert!((flow.volumes.iter().sum::<f32>() / total - 1.).abs() < 1e-4);
}

#[test]
fn grains_never_pour_uphill_and_stream_falls_vertically_inside_shell() {
    let f = fill(&WAIST, 0.4, 4., 32.);
    let mut flow = f.start(Mat4::IDENTITY);
    let total = flow.volumes.iter().sum::<f32>();
    // Drain halfway upside down so both chambers hold grains.
    let over = |_| Mat4::from_rotation_z(PI);
    run(&f, &mut flow, over, 1., 2.);
    assert!(flow.volumes[0] > total * 0.2 && flow.volumes[1] > total * 0.2);

    // Tilt smoothly from upright to 110° (past horizontal, inside 90° + repose):
    // chamber 1 is physically BELOW chamber 0, so chamber 1 must never drain uphill into 0.
    for degrees in [105_f32, 110., 115.] {
        let mut tilted = f.start(Mat4::IDENTITY);
        tilted.volumes = vec![total * 0.5, total * 0.5];
        let pose = |t: f32| Mat4::from_rotation_z(degrees.to_radians() * t.min(1.));
        run(&f, &mut tilted, pose, 1., 1.0);
        let after_tilt = tilted.volumes.clone();
        run(&f, &mut tilted, |_| pose(1.), 1., 1.5);
        assert!(
            tilted.volumes[1] >= after_tilt[1] - 1e-6 && tilted.volumes[0] <= after_tilt[0] + 1e-6,
            "grains poured uphill at {degrees}°: {after_tilt:?} -> {:?}",
            tilted.volumes
        );
    }

    // At 135° with repose 32°, chamber 0 pours downhill into chamber 1 while
    // flow.lean stays tilted at ~32°. Verify the falling stream is vertical in
    // world space and every mesh vertex stays strictly inside the vessel shell.
    let mut pouring = f.start(Mat4::IDENTITY);
    let pose = Mat4::from_rotation_z(135_f32.to_radians());
    run(
        &f,
        &mut pouring,
        |t| Mat4::from_rotation_z(135_f32.to_radians() * t.min(1.)),
        1.,
        1.1,
    );
    assert_eq!(pouring.pour, Some((0, 1)));
    assert!(pouring.leans[0].angle_between(V::Y).to_degrees() > 15.);
    let asset = f.mesh(&pouring);
    let y_min = WAIST[0].1;
    let y_max = WAIST[WAIST.len() - 1].1;
    for v in asset.parts.iter().flat_map(|p| &p.vertices) {
        let at = V::from(v.position);
        assert!(at.is_finite() && V::from(v.normal).is_normalized());
        assert!(
            at.y >= y_min - 1e-5 && at.y <= y_max + 1e-5,
            "vertex {at} outside vertical bounds [{y_min}, {y_max}]"
        );
        assert!(
            at.x.hypot(at.z) <= f.radius(at.y) + 1e-5,
            "vertex {at} pokes outside vessel wall (r={})",
            f.radius(at.y)
        );
    }
    // Check the pouring rod points straight down in world space (not at repose angle).
    let mut rod_only = Model::default();
    f.cut(
        &mut rod_only,
        &Lie {
            volumes: vec![0., 0.],
            ..pouring.shown.clone()
        },
    );
    let rod = rod_only.finish();
    let verts: Vec<V> = rod
        .parts
        .iter()
        .flat_map(|p| &p.vertices)
        .map(|v| pose.transform_point3(V::from(v.position)))
        .collect();
    assert!(!verts.is_empty(), "expected a visible pouring stream");
    // Look at the thread itself. A few grains bounce where it lands.
    let verts = &verts[..13 * 8];
    let neck_world = pose.transform_point3(V::Y * WAIST[2].1);
    let tip = verts
        .iter()
        .copied()
        .max_by(|a, b| a.distance(neck_world).total_cmp(&b.distance(neck_world)))
        .unwrap();
    let stream_dir = (neck_world - tip).normalize();
    assert!(
        stream_dir.angle_between(V::Y).to_degrees() < 4.,
        "stream fell at {:.1}° off vertical (world dir {stream_dir:?})",
        stream_dir.angle_between(V::Y).to_degrees()
    );
}

#[test]
fn dry_waist_tangent_and_near_tangent_never_bridge_outside_glass() {
    // Single-chamber hourglass (drain = 0) lying horizontally (90°).
    let f = fill(&WAIST, 0.4, 0., 0.);
    let up = V::X;
    let plane = lean(up);
    let heading = up.x.atan2(up.z);
    let waist_y = WAIST[2].1;
    let waist_r = WAIST[2].0;
    // Exact tangent (a == 0), barely-inside-epsilon near-tangent, and barely dry.
    for h in [-waist_r, -waist_r + 1e-6, -waist_r - 1e-6, -waist_r - 0.002] {
        let mut m = Model::default();
        f.solid(
            &mut m,
            &f.chambers[0],
            plane,
            h,
            heading,
            MAX_TRIANGLES,
            None,
        );
        let asset = m.finish();
        for p in &asset.parts {
            for t in p.indices.chunks(3) {
                let pts = [t[0], t[1], t[2]].map(|i| V::from(p.vertices[i as usize].position));
                for q in pts {
                    assert!(q.x.hypot(q.z) <= f.radius(q.y) + 1e-5, "{q} leaves wall");
                }
                // No triangle may span across the dry waist from one bulb to the other.
                let min_y = pts.iter().map(|q| q.y).fold(f32::INFINITY, f32::min);
                let max_y = pts.iter().map(|q| q.y).fold(f32::NEG_INFINITY, f32::max);
                assert!(
                    !(min_y < waist_y - 1e-4 && max_y > waist_y + 1e-4),
                    "h={h}: triangle bridges dry waist ({min_y}..{max_y})"
                );
                // Any triangle touching y = waist_y must stay within waist_r there.
                let mid = (pts[0] + pts[1] + pts[2]) / 3.;
                assert!(
                    mid.x.hypot(mid.z) <= f.radius(mid.y) + 2e-4,
                    "h={h}: triangle centroid {mid} leaves wall (r={})",
                    f.radius(mid.y)
                );
            }
        }
    }
}

#[test]
fn wavy_26_row_vessel_stays_within_triangle_and_chamber_caps() {
    let profile: Vec<(f32, f32)> = (0..26)
        .map(|i| {
            let r = if i % 2 == 0 { 0.08 } else { 0.01 };
            (r, i as f32 * 0.02)
        })
        .collect();
    let f = fill(&profile, 0.5, 5., 0.);
    assert!(
        f.chambers.len() <= MAX_CHAMBERS,
        "expected <= {MAX_CHAMBERS} chambers, got {}",
        f.chambers.len()
    );
    let mut flow = f.start(Mat4::IDENTITY);
    for deg in [0_f32, 35., 89., 90., 135., 180.] {
        let a = deg.to_radians();
        let up = radial(0.7) * a.sin() + V::Y * a.cos();
        let vols = vec![
            f.chambers.iter().map(|c| c.capacity).sum::<f32>() * 0.5
                / f.chambers.len() as f32;
            f.chambers.len()
        ];
        flow.shown = lie(up, vols, (f.chambers.len() >= 2).then_some((1, 0)));
        let near = f.mesh_detail(&flow, false);
        let far = f.mesh_detail(&flow, true);
        assert!(
            near.triangles() <= MAX_TRIANGLES,
            "near triangles {} > {MAX_TRIANGLES} at {deg}°",
            near.triangles()
        );
        assert!(
            far.triangles() < near.triangles(),
            "far detail ({}) should be lighter than near ({}) at {deg}°",
            far.triangles(),
            near.triangles()
        );
    }
}

#[test]
fn high_rate_substepping_drains_proportionally_and_still_shoulder_stalls() {
    let f = fill(&WAIST, 0.4, 6., 0.);
    let over = Mat4::from_rotation_z(PI);
    let mut normal = f.start(Mat4::IDENTITY);
    for _ in 0..120 {
        f.step(&mut normal, over, 1., 1. / 60.);
    }
    let mut fast = f.start(Mat4::IDENTITY);
    for _ in 0..15 {
        f.step(&mut fast, over, 1., 8. / 60.);
    }
    let total = normal.volumes.iter().sum::<f32>();
    assert!(
        (fast.volumes[0] - normal.volumes[0]).abs() < total * 0.05,
        "rate 8 substepped drain diverged: normal={:?} fast={:?}",
        normal.volumes,
        fast.volumes
    );
    // Moving at 6 m/s with dt = 8/60 must not inflate speed 4x.
    let mut moved = f.start(Mat4::IDENTITY);
    f.step(
        &mut moved,
        Mat4::from_translation(V::X * (6. * 8. / 60.)),
        1.,
        8. / 60.,
    );
    assert!(
        (moved.speed.x - 6.).abs() < 0.05,
        "unexpected speed {:?}",
        moved.speed
    );
    // Shoulder-caught vessel caches stalled state when stationary.
    let mut caught = f.start(Mat4::IDENTITY);
    caught.volumes = vec![total * 0.25, total * 0.75];
    let tilt = Mat4::from_rotation_z(100_f32.to_radians());
    run(&f, &mut caught, |_| tilt, 1., 2.);
    assert!(
        caught.stalled.is_some(),
        "expected still vessel to cache stalled pour"
    );
}

#[test]
fn non_vertical_around_fill_checks_each_copy_floor_and_bounds() {
    use crate::{
        Detail,
        design::{Design, Piece, PolarArray},
    };
    let fill_piece = |y0: f32, y1: f32, pivot_y: f32| Piece {
        form: Shape::Fill {
            profile: vec![(0.05, y0), (0.05, y1)],
            level: 0.4,
            drain: 0.,
            repose: 0.,
        },
        finish: Material::Opal,
        color: None,
        glow: None,
        at: [0., 0., 0.],
        angles: [0., 0., 0.],
        orbit: 0.,
        repeat: 2,
        array: Some(PolarArray {
            pivot: [0., pivot_y, 0.],
            axis: [0., 0., 1.],
            degrees: 360.,
        }),
    };
    // Copy 0 sits in y=[0.3, 0.7] with contents at [0.3, 0.46].
    // Rotating copy 0 by 180° around pivot y=0.3 puts rotated copy 0's contents
    // at y=[0.14, 0.3] (above floor), while copy 1's actual settled contents sit
    // at the bottom of copy 1 at y=[-0.1, 0.06] (below floor).
    let bad = Design {
        name: "TiltedArrayBad".into(),
        parts: vec![fill_piece(0.3, 0.7, 0.3)],
        suspended: true,
        keep_origin: true,
    };
    let err = bad.generate(Detail::Near).unwrap_err();
    assert!(
        err.contains("below the floor"),
        "expected floor rejection for inverted copy 1, got: {err}"
    );

    // Raise pivot so both copies clear the floor; collision boxes must enclose
    // copy 1's actual bottom contents (y=[0.1, 0.26]), not rotated copy 0's top.
    let ok = Design {
        name: "TiltedArrayOk".into(),
        parts: vec![fill_piece(0.5, 0.9, 0.5)],
        suspended: true,
        keep_origin: true,
    };
    let asset = ok.generate(Detail::Near).unwrap();
    let min_box_y = asset
        .boxes
        .iter()
        .map(|b| b[1] - b[4] * 0.5)
        .fold(f32::INFINITY, f32::min);
    assert!(
        min_box_y < 0.15,
        "collision boxes missed inverted copy 1 bottom contents: min_box_y={min_box_y}"
    );
}

fn relief(f: &Fill, lie: &Lie, chamber: usize) -> Crown {
    f.crown(chamber, lie).expect("no cone")
}

#[test]
fn piles_and_pits_keep_the_volume_the_wall_and_the_repose() {
    let globe = (0..=12)
        .map(|i| (PI * i as f32 / 12.).sin_cos())
        .map(|(s, c)| (s.max(0.) * 0.3, 0.3 - c * 0.3))
        .collect::<Vec<_>>();
    let (mut seen, mut worst) = (0, 0_f32);
    for (profile, drain) in [
        (vec![(0.05, 0.), (0.05, 0.12)], 0.),
        (globe, 0.),
        (WAIST.to_vec(), 5.),
    ] {
        let f = fill(&profile, 0.4, drain, 32.);
        let steep = 32_f32.to_radians().tan();
        for share in [0.004, 0.05, 0.3, 0.6, 0.93] {
            for degrees in [0_f32, 5., 20., 40., 140., 175., 180.] {
                for slope in [-steep, -0.2, 0.2, steep] {
                    let a = degrees.to_radians();
                    let up = radial(0.7) * a.sin() + V::Y * a.cos();
                    let volumes = f.chambers.iter().map(|c| c.capacity * share).collect();
                    let mut lie = lie(up, volumes, None);
                    lie.heaps.fill(slope);
                    let total = lie.volumes.iter().sum::<f32>();
                    let got = measure(&f, &lie);
                    // A film thinner than one slice is only as good as the slice.
                    let slack = (0.05 * total).max(0.002 * total / share);
                    worst = worst.max((got - total).abs() / slack);
                    assert!(
                        (got - total).abs() < slack,
                        "{} rows, {share} full at {degrees}° and {slope}: {got} for {total}",
                        profile.len()
                    );
                    for i in 0..f.chambers.len() {
                        if let Some(crown) = f.crown(i, &lie) {
                            seen += 1;
                            assert!(crown.rise * slope > 0.);
                        }
                    }
                    let mut m = Model::default();
                    f.cut(&mut m, &lie);
                    assert!(m.finish().triangles() <= MAX_TRIANGLES);
                }
            }
        }
    }
    assert!(seen > 300, "only {seen} cones were drawn, worst {worst}");
}

#[test]
fn an_hourglass_piles_below_sinks_above_and_a_shake_levels_it() {
    let f = fill(&WAIST, 0.4, 6., 32.);
    // It stands in the pile it ran into, no steeper than its repose.
    let mut flow = f.start(Mat4::IDENTITY);
    let still = relief(&f, &flow.shown, 0);
    assert!(still.rise > 0.004, "{still:?}");
    let steepest = |flow: &Flow| {
        let mesh = f.mesh(flow);
        let n = mesh.parts.iter().flat_map(|p| &p.vertices);
        let open = n.filter(|v| v.normal[1].abs() > 0.5 && v.normal[1].abs() < 0.9999);
        open.map(|v| v.normal[1].abs().acos().to_degrees())
            .fold(0., f32::max)
    };
    assert!(
        (20.0..34.).contains(&steepest(&flow)),
        "{}",
        steepest(&flow)
    );
    let over = |t: f32| Mat4::from_rotation_z(PI * t.min(1.));
    run(&f, &mut flow, over, 1., 1.05);
    run(&f, &mut flow, |_| over(1.), 1., 2.5);
    assert!(flow.pour.is_some());
    let (above, below) = (relief(&f, &flow.shown, 0), relief(&f, &flow.shown, 1));
    assert!(
        above.rise < -0.002 && below.rise > 0.002,
        "{above:?} {below:?}"
    );
    // The empty bulb had no slope to inherit. Its pile stands upright.
    assert!(flow.leans[1].angle_between(V::Y) < 0.06, "{:?}", flow.leans);
    // Still glass stops cutting meshes once the last grain is through.
    run(&f, &mut flow, |_| over(1.), 1., 6.);
    assert_eq!(run(&f, &mut flow, |_| over(1.), 1., 1.), 0);
    let before = flow.heaps[1];
    let shake = |t: f32| Mat4::from_translation(V::X * 0.05 * (t * 40.).sin()) * over(1.);
    run(&f, &mut flow, shake, 1., 0.5);
    assert!(flow.heaps[1] < before * 0.5, "{before} {:?}", flow.heaps);
}

#[test]
fn the_first_grains_stand_on_the_floor_and_reach_the_wall_without_a_jump() {
    let f = fill(&WAIST, 0.4, 6., 32.);
    let steep = 32_f32.to_radians().tan();
    let at = |share: f32| {
        let mut lie = lie(V::Y, vec![f.chambers[0].capacity * share, 0.], None);
        lie.heaps[0] = steep;
        (relief(&f, &lie, 0), measure(&f, &lie))
    };
    let (small, _) = at(0.01);
    assert!(small.pile.is_some_and(|r| r < 0.03) && small.level == 0.);
    let mut last = at(0.01).0;
    let mut covered = false;
    for i in 1..200 {
        let (next, _) = at(0.01 + i as f32 * 0.002);
        let tip = |c: &Crown| c.level + c.rise;
        assert!(
            (tip(&next) - tip(&last)).abs() < 0.0012,
            "{last:?} {next:?}"
        );
        covered |= next.pile.is_none();
        last = next;
    }
    assert!(covered);
}

#[test]
fn liquids_never_pile_and_only_matte_contents_turn_to_sand() {
    let liquid = fill(&WAIST, 0.4, 6., 0.);
    let mut flow = liquid.start(Mat4::IDENTITY);
    run(&liquid, &mut flow, |_| Mat4::from_rotation_z(PI), 1., 3.);
    assert_eq!(flow.heaps, [0.; MAX_CHAMBERS]);
    let look = |material: Material, repose: f32| {
        let form = Shape::Fill {
            profile: WAIST.to_vec(),
            level: 0.4,
            drain: 0.,
            repose,
        };
        let f = Fill::new(&form, material.surface(None), V::ZERO, Quat::IDENTITY).unwrap();
        f.mesh(&f.start(Mat4::IDENTITY)).parts[0]
            .material
            .to_string()
    };
    assert_eq!(look(Material::Canvas, 32.), "sand");
    assert_eq!(look(Material::Canvas, 0.), "canvas");
    assert_eq!(look(Material::Gold, 32.), "gilt");
    assert_eq!(look(Material::Opal, 32.), "fire opal");
}

#[test]
fn small_pile_respects_shallow_lids_and_tapered_walls() {
    let profiles = [
        vec![(0.3, 0.), (0.3, 0.02)],
        vec![(0.12, 0.), (0.02, 0.12)],
        vec![(0.12, 0.), (0.02, 0.05)],
        vec![(0.12, 0.), (0.03, 0.02), (0.08, 0.08)],
    ];
    let steep = 33_f32.to_radians().tan();
    for profile in profiles {
        let f = fill(&profile, 0.5, 0., 33.);
        let y_min = profile[0].1;
        let y_max = profile[profile.len() - 1].1;
        for share in [0.02, 0.1, 0.3, 0.5] {
            for up in [V::Y, -V::Y] {
                let target = f.chambers[0].capacity * share;
                let mut l = lie(up, vec![target], None);
                l.heaps[0] = steep;
                let got = measure(&f, &l);
                let slack = (0.06 * target).max(0.002 * target / share);
                assert!(
                    (got - target).abs() < slack,
                    "{profile:?} share={share} up={up}: got {got} for {target}"
                );
                for distant in [false, true] {
                    let mut m = Model::default();
                    m.distant = distant;
                    f.cut(&mut m, &l);
                    for v in m.finish().parts.iter().flat_map(|p| &p.vertices) {
                        let at = V::from(v.position);
                        assert!(at.is_finite() && V::from(v.normal).is_normalized());
                        assert!(
                            at.y >= y_min - 1e-5 && at.y <= y_max + 1e-5,
                            "{profile:?} distant={distant}: {at} breaches [{y_min}, {y_max}]"
                        );
                        assert!(
                            at.x.hypot(at.z) <= f.radius(at.y) + 1e-5,
                            "{profile:?} distant={distant}: {at} breaches wall (r={})",
                            f.radius(at.y)
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn tilted_and_flipped_grains_stay_finite_and_sign_consistent() {
    let f = fill(&WAIST, 0.4, 6., 32.);
    let steep = 32_f32.to_radians().tan();
    let y_min = WAIST[0].1;
    let y_max = WAIST[WAIST.len() - 1].1;

    // Issue 3a: 90° tilt (grav.y == 0) while grains sit ~12.5° off axis (plane[1] > 0.97).
    let up = V::new(0.216, 0.976, 0.).normalize();
    let tilted = Lie {
        ups: [up; MAX_CHAMBERS],
        grav: V::X,
        heaps: [steep; MAX_CHAMBERS],
        volumes: vec![f.chambers[0].capacity * 0.02, 0.],
        pour: None,
    };
    assert!(
        f.crown(0, &tilted).is_none_or(|c| c.pile.is_none()),
        "small-pile branch must not run with grav.y == 0"
    );
    let _ = measure(&f, &tilted);

    // Issue 3b: rapid 180° flip where grav.y flips before ups crosses horizontal.
    let flipped = Lie {
        ups: [V::Y; MAX_CHAMBERS],
        grav: -V::Y,
        heaps: [steep; MAX_CHAMBERS],
        volumes: vec![
            f.chambers[0].capacity * 0.4,
            f.chambers[1].capacity * 0.02,
        ],
        pour: Some((0, 1)),
    };
    assert!(
        f.crown(1, &flipped).is_none_or(|c| c.pile.is_none()),
        "small-pile branch must not run when plane[1] and grav.y disagree in sign"
    );
    let mut m = Model::default();
    f.cut(&mut m, &flipped);
    for v in m.finish().parts.iter().flat_map(|p| &p.vertices) {
        let at = V::from(v.position);
        assert!(at.is_finite() && V::from(v.normal).is_normalized());
        assert!(at.y >= y_min - 1e-5 && at.y <= y_max + 1e-5);
        assert!(at.x.hypot(at.z) <= f.radius(at.y) + 1e-5);
    }

    // Issue 6c: horizontal vessel (plane[1] == 0) must not divide by zero in fit().
    for share in [0.05, 0.3, 0.7] {
        let horiz = Lie {
            ups: [V::X; MAX_CHAMBERS],
            grav: V::X,
            heaps: [steep; MAX_CHAMBERS],
            volumes: vec![
                f.chambers[0].capacity * share,
                f.chambers[1].capacity * share,
            ],
            pour: None,
        };
        let _ = measure(&f, &horiz);
    }

    // Issue 6b: antiparallel lean and rise at bury == 0.5 must never yield NaN.
    let mut flow = f.start(Mat4::IDENTITY);
    let wide = f.chambers[0].slices.iter().map(|s| s.1).fold(0., f32::max);
    let cone = (BULK * steep * PI * wide.powi(3))
        .min(flow.volumes[0])
        .max(1e-12);
    let exact_half = cone * 0.5 * 2_f32.ln();
    for moved in [exact_half, -exact_half * 2.5, flow.volumes[0] * 0.5] {
        flow.leans[0] = -V::Y;
        f.heap(&mut flow, 0, moved, V::Y);
        assert!(
            flow.leans[0].is_finite() && flow.leans[0].is_normalized(),
            "heap produced invalid lean {:?} for moved={moved}",
            flow.leans[0]
        );
    }
}

#[test]
fn wavy_grain_vessel_and_trickle_stay_within_triangle_budget() {
    let profile: Vec<(f32, f32)> = (0..26)
        .map(|i| {
            let r = if i % 2 == 0 { 0.08 } else { 0.01 };
            (r, i as f32 * 0.02)
        })
        .collect();
    let f = fill(&profile, 0.5, 5., 32.);
    assert_eq!(f.chambers.len(), MAX_CHAMBERS);
    let steep = 32_f32.to_radians().tan();
    let mut flow = f.start(Mat4::IDENTITY);
    for deg in [0_f32, 15., 35., 60., 89., 90., 135., 180.] {
        let a = deg.to_radians();
        let up = radial(0.7) * a.sin() + V::Y * a.cos();
        let vols = f
            .chambers
            .iter()
            .map(|c| c.capacity * 0.5)
            .collect::<Vec<_>>();
        for slope in [-steep, steep] {
            flow.shown = Lie {
                ups: [up; MAX_CHAMBERS],
                grav: up,
                heaps: [slope; MAX_CHAMBERS],
                volumes: vols.clone(),
                pour: Some((1, 0)),
            };
            let near = f.mesh_detail(&flow, false);
            let far = f.mesh_detail(&flow, true);
            assert!(
                near.triangles() <= MAX_TRIANGLES,
                "near triangles {} > {MAX_TRIANGLES} at {deg}° slope={slope}",
                near.triangles()
            );
            assert!(
                far.triangles() <= MAX_TRIANGLES,
                "far triangles {} > {MAX_TRIANGLES} at {deg}° slope={slope}",
                far.triangles()
            );
            for v in near.parts.iter().flat_map(|p| &p.vertices) {
                assert!(V::from(v.position).is_finite() && V::from(v.normal).is_normalized());
            }
        }
    }
}

#[test]
fn trickle_winds_outward_and_keeps_splash_grains_inside_chamber() {
    // Include a short chamber where a tilted stream lands right on the floor/ceiling.
    let short_waist = [
        (0.04, 0.0),
        (0.04, 0.015),
        (0.006, 0.025),
        (0.04, 0.035),
        (0.04, 0.05),
    ];
    for profile in [&WAIST[..], &short_waist[..]] {
        let f = fill(profile, 0.4, 5., 32.);
        let y_min = profile[0].1;
        let y_max = profile[profile.len() - 1].1;
        for (deg, pour) in [
            (0_f32, (1, 0)),
            (25., (1, 0)),
            (45., (1, 0)),
            (135., (0, 1)),
            (180., (0, 1)),
        ] {
            let a = deg.to_radians();
            let grav = radial(0.3) * a.sin() + V::Y * a.cos();
            let c = &f.chambers[pour.1];
            for step in 0..20 {
                let mut m = Model::default();
                let sown = step as f32 / 20.;
                let mut vols = vec![0., 0.];
                // Keep chamber volumes below 1e-3 * capacity so cut() emits only the trickle.
                vols[pour.1] = f.chambers[pour.1].capacity * 1e-4 * (step as f32 + 1.) / 20.;
                vols[pour.0] = (vols[pour.1] / sown.max(0.02) - vols[pour.1]).min(
                    f.chambers[pour.0].capacity * 5e-4,
                );
                let l = Lie {
                    ups: [grav; MAX_CHAMBERS],
                    grav,
                    heaps: [0.; MAX_CHAMBERS],
                    volumes: vols,
                    pour: Some(pour),
                };
                f.cut(&mut m, &l);
                let asset = m.finish();
                assert!(
                    asset.triangles() <= TRICKLE_TRIANGLES,
                    "trickle emitted {} > {TRICKLE_TRIANGLES}",
                    asset.triangles()
                );
                for p in &asset.parts {
                    for t in p.indices.chunks(3) {
                        let [pa, pb, pc] =
                            [t[0], t[1], t[2]].map(|i| V::from(p.vertices[i as usize].position));
                        let [na, nb, nc] =
                            [t[0], t[1], t[2]].map(|i| V::from(p.vertices[i as usize].normal));
                        let face = (pb - pa).cross(pc - pa);
                        assert!(
                            face.dot(na + nb + nc) > 0.,
                            "inverted trickle triangle at {deg}°: face={face:?} n={:?}",
                            na + nb + nc
                        );
                    }
                    // Splash grain vertices come after the (12 + 1) * (7 + 1) = 104 tube vertices.
                    let tube_verts = 13 * 8;
                    for (idx, v) in p.vertices.iter().enumerate() {
                        let at = V::from(v.position);
                        assert!(at.is_finite() && V::from(v.normal).is_normalized());
                        assert!(
                            at.y >= y_min - 1e-5 && at.y <= y_max + 1e-5,
                            "trickle vertex {idx} {at} leaves [{y_min}, {y_max}] at {deg}°"
                        );
                        if idx >= tube_verts {
                            assert!(
                                at.y >= c.y[0] - 1e-5 && at.y <= c.y[1] + 1e-5,
                                "splash grain {at} leaves chamber [{}, {}] at {deg}°",
                                c.y[0],
                                c.y[1]
                            );
                            assert!(
                                at.x.hypot(at.z) <= f.radius(at.y) + 1e-5,
                                "splash grain {at} leaves wall at {deg}°"
                            );
                        }
                    }
                }
            }
        }
    }
}
