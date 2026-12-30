use super::*;
use glam::vec3;

fn close(a: Vec3, b: Vec3) {
    assert!(a.distance(b) < 0.0002, "{a} vs {b}");
}

#[test]
fn nearest_copy_follows_motion_and_cannot_rebind_to_new_geometry() {
    let mut g = Game::new(613998).unwrap();
    g.start();
    let script = r#"animate("Cars",box("wood",[0,1,0],[1,1,.5],0),
        [[0,0,-60],[0,0,-40]],{count:2,spacing:3,delay:.25,speed:2,
        spin:90,ground:false,face:false,solid:false})"#;
    g.rule(script, 0).unwrap();
    let eye = vec3(0.17, 1., -63.);
    let (d, n, a) = g.fleet.surface_hit(eye, Vec3::Z, 10.).unwrap();
    assert!((d - 2.75).abs() < 1e-5);
    close(n, Vec3::NEG_Z);
    close(g.fleet.surface_at(&a).unwrap().0, eye + Vec3::Z * d);
    assert!(g.fleet.surface_hit(eye, Vec3::Z, 2.74).is_none());
    assert!(g.fleet.surface_hit(eye, Vec3::Z, 2.75).is_some());
    for i in 0..75 {
        g.fleet.advance(i as f32 / 60.);
    }
    let (p, n) = g.fleet.surface_at(&a).unwrap();
    close(p, vec3(-0.25, 1., -58.17));
    close(n, Vec3::NEG_X);
    g.rule("retime('Cars',{scale:2,yaw:90})", 0).unwrap();
    let (p, n) = g.fleet.surface_at(&a).unwrap();
    close(p, vec3(-0.34, 2., -57.5));
    close(n, Vec3::Z);
    g.rule("eraseMotion('Cars')", 0).unwrap();
    g.rule(script, 0).unwrap();
    assert!(g.fleet.surface_at(&a).is_none());
    let (_, _, other) = g.fleet.surface_hit(eye, Vec3::Z, 10.).unwrap();
    g.rule("retime('Cars',{count:1})", 0).unwrap();
    assert!(g.fleet.surface_at(&other).is_none());
}

#[test]
fn moving_flex_attachment_stays_on_the_bending_face() {
    let mut g = Game::new(613998).unwrap();
    g.start();
    g.rule(
        r#"animate("Flag",joint(box("wood",[0,1.45,0],[1,1.2,.08],0),
        {flex:.55,spin:48,frequency:.73,slide:[.18,0,0],pulse:.25}),
        [0,-60],{ground:false,face:false,solid:false})"#,
        0,
    )
    .unwrap();
    let eye = vec3(0.12, 1.45, -58.);
    let (d, n, hit) = g.fleet.surface_hit(eye, Vec3::NEG_Z, 3.).unwrap();
    close(g.fleet.surface_at(&hit).unwrap().0, eye - Vec3::Z * d);
    assert!(n.z > 0.9);
    for i in 0..60 {
        g.fleet.advance(i as f32 / 60.);
        let (p, n) = g.fleet.surface_at(&hit).unwrap();
        let (d, found, _) = g.fleet.surface_hit(p + n * 0.02, -n, 0.03).unwrap();
        assert!((d - 0.02).abs() < 0.0001, "tick {i}: {d}");
        close(n, found);
    }
    g.rule("retime('Flag',{parts:box('metal',[0,1,0],[1,1,1])})", 0)
        .unwrap();
    assert!(g.fleet.surface_at(&hit).is_none());
}

#[test]
fn a_real_opening_and_cosmetic_light_pass_but_a_glass_pane_counts() {
    let mut g = Game::new(613998).unwrap();
    g.start();
    g.rule(
        r#"animate("Frame",[hoop("stone",[0,1,0],.65,.065,[90,0,0]),
        box("light",[0,1,.2],[1.4,1.4,.05],0)],[0,-60],
        {ground:false,face:false,solid:true})"#,
        0,
    )
    .unwrap();
    let eye = vec3(0., 1., -58.);
    assert!(g.fleet.surface_hit(eye, Vec3::NEG_Z, 3.).is_none());
    assert!(
        g.fleet
            .surface_hit(eye + Vec3::X * 0.65, Vec3::NEG_Z, 3.)
            .is_some()
    );
    g.rule(
        "retime('Frame',{parts:box('glass',[0,1,0],[1.4,1.4,.1],0)})",
        0,
    )
    .unwrap();
    assert!(g.fleet.clear_ray(eye, eye - Vec3::Z * 3., None));
    let (d, n, _) = g.fleet.surface_hit(eye, Vec3::NEG_Z, 3.).unwrap();
    assert!((d - 1.95).abs() < 1e-5);
    close(n, Vec3::Z);
}

#[test]
fn a_rolling_wheel_on_the_trailing_coach_uses_its_axle_pose() {
    use dream_scenery::line::{AXLE, HALF_GAUGE, JOURNAL, TRUCKS, WHEEL};
    let mut g = Game::new(613998).unwrap();
    g.start();
    g.rule(
        r#"animate("Midnight","train",[[0,-85],[0,-20]],
        {count:2,spacing:18,rails:false,ground:false,face:false,speed:2})"#,
        0,
    )
    .unwrap();
    let axle = vec3(0., AXLE, -85. + TRUCKS[0] - JOURNAL);
    let eye = axle + vec3(HALF_GAUGE, -0.55, 0.031);
    let (d, n, hit) = g.fleet.surface_hit(eye, Vec3::Y, 0.25).unwrap();
    assert!((d - (0.55 - WHEEL)).abs() < 0.005);
    let local = eye + Vec3::Y * d - axle;
    for i in 0..15 {
        g.fleet.advance(i as f32 / 60.);
    }
    let roll = Quat::from_rotation_x(0.5 / WHEEL);
    let (q, normal) = g.fleet.surface_at(&hit).unwrap();
    close(q, axle + Vec3::Z * 0.5 + roll * local);
    close(normal, roll * n);
}

#[test]
fn oblique_casts_resolve_the_front_face_across_the_diagonal() {
    let mut g = Game::new(613998).unwrap();
    g.start();
    g.rule(
        r#"animate("Post",box("wood",[0,0,0],[1,1,.5],0),[0,-60],
        {ground:false,face:false,solid:false})"#,
        0,
    )
    .unwrap();
    for i in 0..240 {
        let angle = i as f32 * 0.172;
        let scale = [0.025, 1., 14.][i % 3];
        let pose = Mat4::from_scale_rotation_translation(
            Vec3::splat(scale),
            Quat::from_rotation_y(angle) * Quat::from_rotation_x(angle * 0.31),
            vec3(105., 5., -131.),
        );
        g.fleet.runs[0].frames[0].to = pose;
        let center = pose.transform_point3(Vec3::Z * 0.25);
        let out = pose.transform_vector3(vec3(0.21, -0.35, 1.)).normalize();
        let eye = center + out * 24.;
        let (d, n, anchor) = g.fleet.surface_hit(eye, -out, 25.).unwrap();
        assert!((d - 24.).abs() < 0.0001, "sample {i}: {d}");
        close(n, pose.z_axis.truncate().normalize());
        close(g.fleet.surface_at(&anchor).unwrap().0, center);
    }
}
