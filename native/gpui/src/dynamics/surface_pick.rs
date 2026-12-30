use super::*;
use glam::Quat;

fn close(a: Vec3, b: Vec3) {
    assert!(a.distance(b) < 0.0001, "{a} vs {b}");
}

#[test]
fn pile_and_rotated_case_obey_range_and_body_identity() {
    let mut h = Hotel::default();
    h.loose.push(Prop::new("case", -2., -2.));
    let mut w = Dynamics::new(&h);
    let eye = vec3(2.75, 0.26, 7.);
    let (d, n, gift) = w.surface_hit(eye, Vec3::NEG_Z, 2.).unwrap();
    assert!((d - 1.26).abs() < 1e-5);
    close(n, Vec3::Z);
    assert!(w.surface_hit(eye, Vec3::NEG_Z, d - 0.001).is_none());
    assert!(!w.clear_ray(eye, eye - Vec3::Z * (d + 0.001)));
    let case = w.bodies.last_mut().unwrap();
    let pose = Mat4::from_rotation_translation(
        Quat::from_rotation_y(0.67) * Quat::from_rotation_x(-0.42),
        vec3(-1., 1., -2.),
    );
    case.pose = pose;
    let face = Vec3::new(0.12, 0.076, case.size.z * 0.5);
    let normal = pose.transform_vector3(Vec3::Z);
    let eye = pose.transform_point3(face) + normal * 1.25;
    let (d, n, anchor) = w.surface_hit(eye, -normal, 2.).unwrap();
    assert!((d - 1.25).abs() < 1e-5);
    close(n, normal);
    let next = at(vec3(4., 2., 1.), -1.2);
    w.bodies.last_mut().unwrap().pose = next;
    w.apply(&h, &h.solids).unwrap();
    let (q, n) = w.surface_at(&anchor).unwrap();
    close(q, next.transform_point3(face));
    close(n, next.transform_vector3(Vec3::Z));
    h.loose.clear();
    w.apply(&h, &h.solids).unwrap();
    h.loose.push(Prop::new("case", -2., -2.));
    w.apply(&h, &h.solids).unwrap();
    assert!(w.surface_at(&anchor).is_none());
    close(w.surface_at(&gift).unwrap().0, vec3(2.75, 0.26, 5.74));
}

#[test]
fn stand_and_wax_follow_topple_then_separate_and_disarm_on_restore() {
    let mut h = Hotel::default();
    h.gravity = 1.;
    h.stands.push(Prop::new("candelabra", 0., 0.));
    let mut w = Dynamics::new(&h);
    let [x, y, z, height] = dream_scenery::wick(4).unwrap();
    let center = vec3(x, y - height * 0.5, z);
    let (d, n, wax) = w.surface_hit(center + Vec3::Z, Vec3::NEG_Z, 1.).unwrap();
    assert!((d - 0.969).abs() < 1e-4);
    close(n, Vec3::Z);
    let (_, _, metal) = w.surface_hit(vec3(0., 0.44, 1.), Vec3::NEG_Z, 1.).unwrap();
    let (base, normal) = w.surface_at(&metal).unwrap();
    assert!(
        w.surface_hit(vec3(0.18, 0.44, 1.), Vec3::NEG_Z, 2.)
            .is_none()
    );
    assert!(
        w.surface_hit(vec3(x, y + 0.035, 1.), Vec3::NEG_Z, 2.)
            .is_none()
    );
    assert!(w.tip(Vec2::ZERO, Some(Vec2::X), 1.));
    let mut detached = 0;
    for tick in 0..120 {
        w.step(Vec2::splat(-5.), 0., 1. / 60., tick as f32 / 60.);
        let stand = &w.stands[0];
        let (p, n) = w.surface_at(&metal).unwrap();
        close(p, stand.pose.transform_point3(base));
        close(n, stand.pose.transform_vector3(normal));
        let taper = if stand.pieces.is_empty() {
            stand.pose * Mat4::from_translation(center)
        } else {
            detached += 1;
            stand.pieces[4].pose
        };
        let (p, n) = w.surface_at(&wax).unwrap();
        close(p, taper.transform_point3(Vec3::Z * 0.031));
        close(n, taper.transform_vector3(Vec3::Z));
    }
    assert!(detached > 10);
    let pose = w.stands[0].pieces[4].pose;
    let dir = pose.transform_vector3(Vec3::Y);
    let tip = pose.transform_point3(Vec3::Y * (height * 0.5));
    let (d, n, fallen) = w.surface_hit(tip + dir * 0.01, -dir, 0.015).unwrap();
    assert!((d - 0.01).abs() < 0.0001);
    close(n, dir);
    assert!(w.restore(|_| true));
    for hit in [metal, wax, fallen] {
        assert!(w.surface_at(&hit).is_none());
    }
}

#[test]
fn a_ray_inside_a_box_meets_the_exit_and_a_bad_ray_never_attaches() {
    let w = Dynamics::new(&Hotel::default());
    let eye = vec3(2.75, 0.26, 5.45);
    assert!(w.surface_hit(eye, Vec3::NEG_X, 0.1).is_none());
    let (d, n, a) = w.surface_hit(eye, Vec3::NEG_X, 2.).unwrap();
    assert!((d - 0.31).abs() < 1e-5);
    close(n, Vec3::X);
    close(w.surface_at(&a).unwrap().0, eye + Vec3::NEG_X * d);
    assert!(w.surface_hit(eye, Vec3::ZERO, 1.).is_none());
    assert!(w.surface_hit(eye, Vec3::Z, f32::NAN).is_none());
}

#[test]
fn radial_impulse_rotates_nearby_gifts_and_falls_off_before_the_edge() {
    let mut h = Hotel::default();
    h.loose
        .extend([1.25, 2.6, 4.7].map(|x| Prop::new("gift", x, 0.)));
    let mut w = Dynamics::new(&h);
    let origin = vec3(0., 1.45, 0.12);
    let (_, _, anchor) = w.surface_hit(origin, Vec3::X, 1.).unwrap();
    assert_eq!(w.radial_impulse(origin, 0., 140.), 0);
    assert_eq!(w.radial_impulse(origin, 3., f32::NAN), 0);
    assert_eq!(w.radial_impulse(origin, 3., 140.), 2);
    for i in 0..12 {
        w.step(Vec2::splat(-8.), 0., 1. / 60., i as f32 / 60.);
    }
    let moved = |i: usize| {
        let b = &w.bodies[i + 3];
        b.pose.w_axis.x - b.prop.at().x
    };
    assert!(moved(0) > moved(1) && moved(1) > 0.001);
    let pose = w.bodies[3].pose;
    assert!(pose.x_axis.z.abs() > 0.01);
    let (p, n) = w.surface_at(&anchor).unwrap();
    close(p, pose.transform_point3(vec3(-0.31, 0., 0.12)));
    close(n, pose.transform_vector3(Vec3::NEG_X));
    assert!(moved(2).abs() < 0.00001);
}
