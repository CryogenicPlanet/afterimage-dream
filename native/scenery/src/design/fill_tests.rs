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

/// Signed volume of the closed cut, and how far it strays from the vessel.
fn measure(f: &Fill, up: V, volumes: &[f32]) -> f32 {
    let mut m = Model::default();
    f.cut(&mut m, up, up, volumes, None);
    let mut volume = 0.;
    for p in m.finish().parts {
        for v in &p.vertices {
            let at = V::from(v.position);
            assert!(at.is_finite() && V::from(v.normal).is_normalized());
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
                let got = measure(&f, up, &f.rest(up));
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
            sway = sway.max(flow.lean.angle_between(V::Y));
            cut
        })
        .count();
    assert!(
        cuts > 10 && (0.03..0.8).contains(&sway),
        "{cuts} cuts, {sway} sway"
    );
    run(&f, &mut flow, |_| tip(1.), 1., 4.);
    assert_eq!(flow.lean, V::Y);
    assert_eq!(run(&f, &mut flow, |_| tip(1.), 1., 1.), 0);
    // Without weight nothing pulls the surface level again.
    let before = flow.lean;
    run(&f, &mut flow, |_| Mat4::IDENTITY, 0., 1.);
    assert!(before.angle_between(flow.lean) > 0.1);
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
        let slope = flow.lean.angle_between(V::Y).to_degrees();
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
    assert!(flow.lean.angle_between(V::Y) > 0.3);
    run(&f, &mut flow, |_| Mat4::from_rotation_z(PI), 1., 7.);
    assert!(flow.pour.is_none() && flow.lean.angle_between(V::Y) < 0.06);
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
    assert!(pouring.lean.angle_between(V::Y).to_degrees() > 15.);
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
    f.cut(&mut rod_only, pouring.cut.0, pouring.cut.1, &[0., 0.], Some((0, 1)));
    let rod = rod_only.finish();
    let verts: Vec<V> = rod
        .parts
        .iter()
        .flat_map(|p| &p.vertices)
        .map(|v| pose.transform_point3(V::from(v.position)))
        .collect();
    assert!(!verts.is_empty(), "expected a visible pouring stream");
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
        f.solid(&mut m, &f.chambers[0], plane, h, heading, MAX_TRIANGLES);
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
            f.chambers.iter().map(|c| c.capacity).sum::<f32>() * 0.5 / f.chambers.len() as f32;
            f.chambers.len()
        ];
        flow.cut = (up, up, vols, (f.chambers.len() >= 2).then_some((1, 0)));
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
    f.step(&mut moved, Mat4::from_translation(V::X * (6. * 8. / 60.)), 1., 8. / 60.);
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
    assert!(caught.stalled.is_some(), "expected still vessel to cache stalled pour");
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
