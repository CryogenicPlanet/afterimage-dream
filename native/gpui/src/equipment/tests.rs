use super::*;
use crate::geometry::Shape;
use glam::{EulerRot, Quat};

const CLOCK: &str = r#"
const p=[.13,-.08,-.41], q=[.13,.06,-.41]
wield("Tide clock",[
  box("wood",[.13,-.08,-.2],[.08,.08,1.6],0),
  joint([hoop("gold",p,.14,.01,[90,0,0]),oval("glass",q,[.03,.03,.03]),
         joint(rod("metal",[q,[.18,.06,-.41]],.01),
               {pivot:q,axis:[1,0,0],swing:30,frequency:.5,phase:90})],
        {pivot:p,axis:[1,2,2],spin:90}),
  joint(hoop("brass",p,.09,.006),{pivot:p,spin:-180,swing:45,frequency:1})
],"timeScale(hit.uses%2===0?.5:1)",{length:.8,grip:[.13,-.08,.25],muzzle:[.13,-.08,-1]})"#;

fn frame(g: &Game, lens: Mat4) -> Vec<(u64, Rc<Asset>, Mat4)> {
    let mut batch = Batch::default();
    let view = g.view();
    let (gear, stride, pace) = view.hand.unwrap();
    gear.draw(&mut batch, lens, view.time, stride, pace);
    let mut parts = vec![];
    for (&key, instances) in batch.opaque.iter().chain(&batch.alpha) {
        let Shape::Moving(id, slot, _) = key else {
            continue;
        };
        let instance = &instances[0];
        if (instance.transform.x_axis.length() - 0.5).abs() > 1e-5 {
            continue;
        }
        assert_eq!(instance.motion, crate::hand::HELD);
        assert_eq!(instances.len(), 1);
        parts.push((slot, id, batch.source(key).unwrap(), instance.transform));
    }
    parts.sort_by_key(|p| p.0);
    assert_eq!(parts.len(), 5);
    // The glass and metal passes of the same joint must stay together.
    assert_eq!(parts[1].1, parts[2].1);
    assert_eq!(parts[1].3, parts[2].3);
    assert!(Rc::ptr_eq(&parts[1].2, &parts[2].2));
    parts.dedup_by_key(|p| p.0);
    assert_eq!(parts.len(), 4);
    parts
        .into_iter()
        .map(|(_, id, mesh, m)| (id, mesh, m))
        .collect()
}

#[test]
fn original_pivots_survive_pov_kick_and_dilation_without_remeshing() {
    let mut g = Game::new(1737324).unwrap();
    g.start();
    g.rule(CLOCK, 0).unwrap();
    let initial = frame(&g, Mat4::IDENTITY);
    let p = vec3(0.13, -0.08, -0.41);
    let q = vec3(0.13, 0.06, -0.41);
    let turn = |pivot: Vec3, axis: Vec3, angle: f32| {
        Mat4::from_translation(pivot)
            * Mat4::from_axis_angle(axis.normalize(), angle.to_radians())
            * Mat4::from_translation(-pivot)
    };
    g.use_equipment();
    g.use_equipment();
    assert_eq!(g.equipment.activations, 1);
    assert_eq!(g.mood.time_scale, 0.5);
    g.input.forward = 1.;
    let lens = Mat4::from_rotation_translation(
        Quat::from_euler(EulerRot::YXZ, 2.1, 1.47, -0.45),
        vec3(8., 13., -9.),
    );
    for ticks in [0, 2, 13, 4, 11] {
        g.advance(ticks as f64 / 30.);
        let parts = frame(&g, lens);
        let t = g.time();
        let base = parts[0].2;
        let outer = base * turn(p, vec3(1., 2., 2.), 90. * t);
        let balance = outer * turn(q, Vec3::X, 30. * (std::f32::consts::PI * t).cos());
        let inner = base
            * turn(
                p,
                Vec3::Y,
                -180. * t + 45. * (std::f32::consts::TAU * t).sin(),
            );
        for ((a, b), expected) in initial
            .iter()
            .zip(&parts)
            .zip([base, outer, balance, inner])
        {
            assert_eq!(a.0, b.0);
            assert!(Rc::ptr_eq(&a.1, &b.1));
            assert!(b.2.abs_diff_eq(expected, 1e-5), "t={t}");
        }
        if ticks == 0 {
            let device = g.equipment.device.as_ref().unwrap();
            let grip = device.grip(&g.equipment, t, g.stride, g.pace);
            let outlet = device.emitter(lens * grip).w_axis.truncate();
            assert!(outlet.distance(base.transform_point3(vec3(0.13, -0.08, -1.))) < 1e-5);
        }
    }
    assert_eq!(g.step_no, 30);
    g.use_equipment();
    assert_eq!(g.equipment.activations, 2);
    assert_eq!(g.mood.time_scale, 1.);
}

#[test]
fn stow_advances_with_this_dream_and_descent_suspends_it() {
    let mut g = Game::new(1737324).unwrap();
    g.enable_frame();
    g.start();
    g.rule(CLOCK, 0).unwrap();
    let held = frame(&g, Mat4::IDENTITY);
    g.equipment.toggle();
    g.use_equipment();
    g.advance(0.25);
    assert!(g.view().hand.is_none());
    assert_eq!(g.equipment.activations, 0);
    g.equipment.toggle();
    let resumed = frame(&g, Mat4::IDENTITY);
    assert!(Rc::ptr_eq(&held[1].1, &resumed[1].1));
    let relative = |p: &[(u64, Rc<Asset>, Mat4)]| p[0].2.inverse() * p[1].2;
    assert!(!relative(&resumed).abs_diff_eq(relative(&held), 1e-3));

    g.camera.p = g.people[0].pos + glam::vec2(0., 1.96);
    g.camera.yaw = 0.;
    g.camera.pitch = -0.36;
    g.enter_dream().unwrap();
    assert!(g.view().hand.is_none());
    g.rule(
        r#"wield("Pin",[
        rod("wood",[[0,-.1,0],[0,.2,0]],.014),
        joint(hoop("gold",[0,.2,0],.09,.01),{pivot:[0,.2,0],spin:60})
    ],"unequip()")"#,
        0,
    )
    .unwrap();
    g.advance(0.5);
    assert_eq!(g.equipment.name(), Some("Pin"));
    g.use_equipment();
    assert!(g.view().hand.is_none());
    g.wake().unwrap();
    assert_eq!(g.time(), 0.25);
    let awake = frame(&g, Mat4::IDENTITY);
    assert!(Rc::ptr_eq(&resumed[1].1, &awake[1].1));
    assert!(relative(&resumed).abs_diff_eq(relative(&awake), 1e-5));
}

#[test]
fn invalid_motion_cannot_replace_a_device_or_apply_the_rest_of_a_rule() {
    let mut g = Game::new(1737324).unwrap();
    g.start();
    g.rule(CLOCK, 0).unwrap();
    let id = g.equipment.device.as_ref().unwrap().id;
    for broken in [
        "joint(b,{spin:90,axis:[0,0,0]})",
        "joint(b,{spin:90,axis:[1,2]})",
        "joint(b,{spin:90,pivot:[0,0,0,1]})",
        "joint(b,{spin:90,pivot:[1,0,0]})",
        "joint(b,{spin:90,pivot:[0,9,0]})",
        "joint(b,{spin:90,axis:[0,1025,0]})",
        "joint(b,{spin:1e100})",
        "joint(b,{spin:-1441})",
        "joint(b,{swing:361})",
        "joint(b,{swing:90,frequency:8.1})",
        "joint(b,{spin:90,phase:-3601})",
        "joint(b,{swing:10,frequency:NaN})",
        "joint(b,{swing:10,frequency:0})",
        "joint(b,{spin:1,typo:90})",
        "joint(b,{spin:1,parent:0})",
        "joint(b,{spin:1,first:1})",
        "joint([],{spin:10})",
        "Array(17).fill(joint(b,{spin:10}))",
        "joint(Array(48).fill(b),{spin:10})",
        "joint(Array(4).fill(radial(48,0,b)),{spin:10})",
        "Array(2).fill(joint(radial(40,0,hoop('gold',p,.09,.01)),{spin:10}))",
        "joint(Array(45).fill(rod('wood',samples(28,t=>[t*.1,.1,0]),.004)),{spin:10})",
    ] {
        let code = format!(
            "w.dark=true;const p=[0,.1,0],b=box('wood',p,[.05,.2,.05],0);wield('Test',[b,{broken}],'w.dark=true')"
        );
        assert!(g.rule(&code, 0).is_err(), "{broken}");
        assert!(!g.mood.dark);
        assert_eq!(g.equipment.device.as_ref().unwrap().id, id);
    }
    // A rule can write the edit data directly and bypass the JS helper.
    for damage in [
        "j[0].parent=1",
        "j[1].first=j[0].first",
        "j[0].first=0",
        "j[2].first=999",
        "j[0].axis=[0,0,0]",
        "j[1].unknown=1",
        "j.push(...Array(14).fill(j[2]))",
    ] {
        let code = format!("w.dark=true;{CLOCK};const j=edits[0].blueprint.joints;{damage}");
        assert!(g.rule(&code, 0).is_err(), "{damage}");
        assert!(!g.mood.dark);
        assert_eq!(g.equipment.device.as_ref().unwrap().id, id);
    }
}

#[test]
fn translating_a_pivot_along_its_axis_does_not_increase_the_orbit() {
    let mut g = Game::new(1737324).unwrap();
    g.start();
    g.advance(0.37);
    g.rule(CLOCK, 0).unwrap();
    let a = frame(&g, Mat4::IDENTITY);
    // Adding 3 * [1,2,2] to the pivot describes exactly the same axis.
    let shifted = CLOCK.replace(
        "pivot:p,axis:[1,2,2]",
        "pivot:[3.13,5.92,5.59],axis:[1,2,2]",
    );
    assert_ne!(shifted, CLOCK);
    g.rule(&shifted, 0).unwrap();
    let b = frame(&g, Mat4::IDENTITY);
    for (original, moved) in a.iter().zip(&b) {
        assert!(original.2.abs_diff_eq(moved.2, 1e-5));
    }
}

#[test]
fn a_one_handed_wheel_fits_at_the_top_of_its_orbit() {
    let mut g = Game::new(1737324).unwrap();
    g.start();
    g.rule(
        r#"wield("Balance",[
        box("wood",[0,.1,0],[.05,.2,.05],0),
        joint(rod("gold",[[0,.2,0],[.1,.2,0]],.01),
              {pivot:[0,.2,0],axis:[0,0,1],spin:90})
    ],"unequip()")"#,
        0,
    )
    .unwrap();
    let d = g.equipment.device.as_ref().unwrap();
    // A quarter turn raises the end from .20 to .30 above the fixed foot.
    assert!(d.fit.transform_vector3(Vec3::Y * 0.30).length() <= 0.279);
}

#[test]
fn an_offset_nozzle_emits_from_solid_geometry() {
    let mut g = Game::new(1737324).unwrap();
    g.start();
    g.rule(r#"wield("Rain hook",[box("gold",[0,0,0],[.22,.045,.034],0),box("metal",[.098,.12,0],[.021,.26,.021],0)],"w.snow=1")"#,0).unwrap();
    let d = g.equipment.device.as_ref().unwrap();
    let point = d.fit.inverse().transform_point3(d.tip);
    assert!((0.087..0.109).contains(&point.x));
    assert!((point.y - 0.25).abs() < 1e-5 && point.z.abs() < 0.011);
}
