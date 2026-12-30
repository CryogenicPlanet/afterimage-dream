use super::super::*;

fn fitted(cast: &Wardrobe, id: usize) -> StrikeMesh {
    let dir = crate::data::Resources::locate().unwrap().wardrobe;
    let actor = &cast.actors()[model_id(id)];
    let (mut v, mut i) = actor.mesh(&dir).unwrap();
    let mut parts = actor.parts.clone();
    crate::wardrobe::satin::fit(&mut v, &mut i, &mut parts).unwrap();
    StrikeMesh::new(&v, i, &parts)
}

#[test]
fn deep_graze_seats_on_the_facing_panel_and_stays_there() {
    // The cast and sightline just before the recorded trigger, before recoil.
    let cast = Wardrobe::load(&crate::data::Resources::locate().unwrap().wardrobe).unwrap();
    let mesh = fitted(&cast, 1);
    let mut m = Motion {
        pos: Vec2::new(-1.5, 2.5),
        yaw: 2.6011732,
        ..Motion::default()
    };
    let time = 64. / 60.;
    let at = vec3(-1.715229, 1.303046, 2.60412);
    let ray = vec3(0.489235, -0.097847, -0.866646);
    let mut strike = Strike::capture(1, &m, time, Performance::default());
    strike.impulse(&m, ray, at, 1.);
    m.strike = Some(strike);
    // Compare fully opened projections on both sides of the move.
    m.collapse = 0.1 / Strike::DURATION;
    let frame = Tear::default().sample(&cast, 1, &m, &mesh);
    assert_eq!(frame[0].w, 1.);
    let p = frame[0].truncate();
    let normal = frame[1].truncate().cross(frame[2].truncate());
    assert!(
        p.z < -0.065 && (0.03..0.11).contains(&p.x) && normal.z < -0.8,
        "{frame:?}"
    );
    m.collapse = 1.;
    m.pos.x += 1.2;
    m.yaw -= 1.;
    assert_eq!(Tear::default().sample(&cast, 1, &m, &mesh), frame);
}

#[test]
fn projection_respects_panel_boundaries_and_non_fabric_occlusion() {
    // The first triangle slopes into a broad second face. Both are in
    // world space here, so distances can be checked without a skeleton.
    let world = [
        vec3(-0.03, -0.05, 0.22),
        vec3(0.02, -0.05, 0.12),
        vec3(0.02, 0.05, 0.12),
        vec3(0.08, -0.05, 0.12),
    ];
    let mut mesh = StrikeMesh {
        points: world.map(|p| (p, [0; 4], [1., 0., 0., 0.])).into(),
        indices: Box::new([0, 1, 2, 1, 3, 2]),
        cloth: vec![0..3, 3..6],
    };
    let cast = |m: &StrikeMesh, origin| m.attach(&world, origin, Vec3::Z)[0];
    let first = vec3(0., 0., 0.16).extend(1.);
    assert!(cast(&mesh, Vec3::ZERO).abs_diff_eq(first, 1e-5));
    mesh.cloth.pop();
    assert!(cast(&mesh, Vec3::ZERO).abs_diff_eq(first, 1e-5));
    mesh.cloth[0] = 3..6;
    assert_eq!(cast(&mesh, Vec3::ZERO), Vec4::ZERO);
    mesh.cloth[0] = 0..6;
    let seated = cast(&mesh, Vec3::ZERO);
    assert!(seated.x > 0.02 && (seated.z - 0.12).abs() < 1e-5);
    assert!(cast(&mesh, Vec3::Z * 0.12).abs_diff_eq(first, 1e-5));
    assert_eq!(cast(&mesh, Vec3::Y), Vec4::ZERO);
}
