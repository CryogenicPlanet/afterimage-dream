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
            let grip = device.grip(&g.equipment, t, g.body.swing(), g.body.pace);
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
fn a_free_hand_wraps_the_stem_at_either_end_of_an_invention() {
    let mut g = Game::new(613998).unwrap();
    g.start();
    // Same name, action, proportions and offset. Only the shape changes.
    for sign in [-1., 1.] {
        let rule = format!(
            r#"
            const h = {sign};
            wield("Parcel",[
                spindle([.03,0,-.04],[.03,.13*h,-.04],[["wood",0,1,.017]]),
                oval("metal",[.03,.20*h,-.04],[.18,.16,.18])
            ],"w.dark=!w.dark")"#
        );
        g.rule(&rule, 0).unwrap();
        let d = g.equipment.device.as_ref().unwrap();
        assert!(matches!(d.mount, Mount::Gripped(_)));
        let grip = d.fit.inverse().transform_point3(Vec3::ZERO);
        assert!(grip.xz().abs_diff_eq(glam::vec2(0.03, -0.04), 0.001));
        assert!((0.04..0.07).contains(&(grip.y * sign)));
        let body = d.fit.transform_point3(vec3(0.03, 0.20 * sign, -0.04));
        let hand = d.grip(&g.equipment, g.time(), 0., 0.);
        assert!(hand.transform_vector3(body).y * sign > 0.11);
        assert!((d.tip.y - body.y) * sign > 0.06);
        g.use_equipment();
        g.advance(0.05);
        let d = g.equipment.device.as_ref().unwrap();
        let moving = d.grip(&g.equipment, g.time(), 0., 0.);
        assert!(
            moving
                .transform_point3(body)
                .distance(hand.transform_point3(body))
                > 0.025
        );
        g.advance(0.3);
    }
    g.rule(
        r#"wield("Parcel",[box("metal",[0,0,0],[.15,.2,.2])],"w.dark=true")"#,
        0,
    )
    .unwrap();
    assert!(matches!(
        g.equipment.device.as_ref().unwrap().mount,
        Mount::Socket
    ));
}

#[test]
fn a_staff_keeps_its_upright_axis_without_relaxing_barrel_checks() {
    let mut g = Game::new(613998).unwrap();
    g.start();
    let staff = r#"wield("Storm glass", [
         spindle([0,-.37,0],[0,.27,0],[["wood",0,1,.015]]),
         oval("glass",[0,.3,0],[.1,.1,.1])
    ],"w.dark=true",{length:.72})"#;
    g.rule(staff, 0).unwrap();
    let d = g.equipment.device.as_ref().unwrap();
    assert!(matches!(d.mount, Mount::Gripped(_)));
    let axis = d.fit.transform_vector3(Vec3::Y * 0.72);
    assert!(axis.abs_diff_eq(Vec3::Y * 0.72, 0.001));
    assert!(d.tip.y > 0.20 && d.tip.y < 0.26);
    for invalid in [
        staff.replace(".72}", "2.0}"),
        staff.replace(".72}", ".72,grip:[0,0,4]}"),
        staff.replace("\"w.dark=true\"", "firearm()"),
        staff.replace("\"w.dark=true\"", "swing('chop',1)"),
    ] {
        assert!(g.rule(&invalid, 0).is_err(), "{invalid}");
    }
    g.use_equipment();
    assert!(g.mood.dark);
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

// An angled shaft with a recessed core and a curved head. The straight
// extension of the shaft would miss the arch in depth.
const FORK: &str = r##"wield("Gauge",[
  spindle([0,-.35,.12],[0,.35,-.12],[["wood",0,1,.025],["leather",0,.28,.031],["brass",.28,.32,.033],["brass",.92,1,.032]]),
  rod("metal",[[-.12,.34,-.12],[-.12,.48,-.12],[-.09,.54,-.12],[0,.57,-.12],[.09,.54,-.12],[.12,.48,-.12],[.12,.34,-.12]],.024),
  box("porcelain#c52e35",[-.12,.36,-.12],[.05,.09,.05]),
  box("porcelain#c52e35",[.12,.36,-.12],[.05,.09,.05])
],"w.dark=true",{length:.9})"##;

#[test]
fn the_pin_meets_both_surfaces_in_three_dimensions() {
    use crate::dynamics::facets::Facets;
    let mut g = Game::new(613998).unwrap();
    g.start();
    g.rule(FORK, 0).unwrap();
    let d = g.equipment.device.as_ref().unwrap();
    let queries = Facets::new(&d.mesh);
    // Probe the real mesh from the front and side, at both shoulders and
    // every 2 mm along the exposed length. Neither tine can satisfy this.
    for i in 0..=112 {
        let p = vec3(0., 0.339 + 0.002 * i as f32, -0.12);
        for dir in [Vec3::X, Vec3::Z] {
            // The lengthwise ray is entirely inside the transverse bar.
            if dir == Vec3::X && p.y > 0.545 {
                continue;
            }
            let hit = queries.cast(&d.mesh, [p - dir * 0.05, dir], 0.10, 0., false, |v| v);
            assert!(hit.is_some(), "open at {p:?} along {dir:?}");
        }
        assert!(
            d.mesh.boxes.iter().any(|&[x, y, z, s, t, u]| {
                (p - vec3(x, y, z)).abs().cmple(vec3(s, t, u) * 0.5).all()
            }),
            "no contact volume at {p:?}"
        );
    }
    let (fit, tip, n) = (d.fit, d.tip, d.mesh.triangles());
    assert!(n <= 105_000);
    g.use_equipment();
    assert!(g.mood.dark);
    g.rule(&FORK.replace("{length:.9})", "{length:.9},true)"), 0)
        .unwrap();
    let free = g.equipment.device.as_ref().unwrap();
    assert_eq!((fit, tip), (free.fit, free.tip));
    assert!(n > free.mesh.triangles());
    assert!(
        Facets::new(&free.mesh)
            .cast(
                &free.mesh,
                [vec3(0., 0.45, -0.2), Vec3::Z],
                0.16,
                0.,
                false,
                |v| v
            )
            .is_none()
    );
}

#[test]
fn disconnected_tool_reports_both_indices_before_replacing_anything() {
    let mut g = Game::new(613998).unwrap();
    g.start();
    g.rule("equip('lantern')", 0).unwrap();
    let err = g
        .rule(
            r#"w.dark=true; wield('Gauge', [
        rod('wood',[[0,0,0],[0,.32,0]],.018),
        box('metal',[.31,.35,.29],[.09,.1,.15])
    ],'w.snow=1')"#,
            0,
        )
        .unwrap_err()
        .to_string();
    for text in ["parts[0]", "parts[1]", "gap", "XYZ"] {
        assert!(err.contains(text), "{err}");
    }
    assert!(!g.mood.dark);
    assert_eq!(g.equipment.name(), Some("Lantern"));
}

#[test]
fn tilted_stock_and_a_transverse_plate_fit_from_either_end() {
    use crate::dynamics::facets::Facets;
    let mut g = Game::new(613998).unwrap();
    g.start();
    for stock in [
        "rod('wood',[a,b],.021)",
        "spindle(b,a,[['metal',0,1,.021]])",
        "box('wood',[.3,.16,-.1],[.042,.4,.042],0,[0,0,-30])",
    ] {
        let script = format!(
            r#"
        const a=[.2,.16-.1*Math.sqrt(3),-.1], b=[.4,.16+.1*Math.sqrt(3),-.1]
        wield("Punch",[box('stone',[.45,.16+.15*Math.sqrt(3),-.1],[.22,.06,.07],0,[0,0,-30]),{stock}],"w.dark=true")"#
        );
        g.rule(&script, 0).unwrap();
        let d = g.equipment.device.as_ref().unwrap();
        let seat = vec3(0.425, 0.16 + 0.125 * 3_f32.sqrt(), -0.1);
        assert!(
            Facets::new(&d.mesh)
                .cast(
                    &d.mesh,
                    [seat - 0.05 * Vec3::Z, Vec3::Z],
                    0.1,
                    0.,
                    false,
                    |p| p
                )
                .is_some(),
            "{stock}"
        );
    }
}

#[test]
fn leave_sights_effects_and_existing_bearings_clear() {
    let mut g = Game::new(613998).unwrap();
    g.start();
    for rule in [
        r#"wield("Optic",[rod('wood',[[0,0,0],[0,.3,0]],.014),oval('light',[0,.4,0],[.08,.08,.08])],"w.dark=true",null)"#,
        r#"wield("Dial",[turn("wood",[[.035,0],[.04,.12],[.065,.14],[.07,.15]]),spindle([0,.14,0],[0,.42,0],[["brass",0,1,.012]]),oval("light",[0,.43,0],[.065,.065,.065]),hoop("brass",[0,.43,0],.14,.004,[70,0,0])],"w.dark=true",null)"#,
        r#"wield("Level",[box("metal",[0,0,0],[.06,.05,.42],0),box("metal",[0,.039,.12],[.024,.02,.022],0),box("brass",[0,.039,-.12],[.024,.02,.022],0)],"w.dark=true",{length:.55})"#,
        r#"wield("Arc",[spindle([0,0,.25],[0,0,-.55],[["brass",0,1,.042]]),rod("metal",[[-.14,0,0],[-.14,.17,0],[0,.24,0],[.14,.17,0],[.14,0,0]],.012)],"w.dark=true",{length:.8})"#,
    ] {
        g.rule(rule, 0).unwrap();
        let fitted = g.equipment.device.as_ref().unwrap();
        let signature = (fitted.mesh.triangles(), fitted.mesh.boxes.clone());
        let free = format!("{},true)", rule.strip_suffix(')').unwrap());
        g.rule(&free, 0).unwrap();
        let authored = g.equipment.device.as_ref().unwrap();
        assert_eq!(
            signature,
            (authored.mesh.triangles(), authored.mesh.boxes.clone()),
            "{rule}"
        );
    }
}

#[test]
fn a_centreline_through_a_hole_is_not_a_seat() {
    let mut g = Game::new(613998).unwrap();
    g.start();
    let rule = r#"wield("Ring",[rod("metal",[[0,0,0],[0,.4,0]],.023),hoop("brass",[0,.47,0],.11,.007)],"w.dark=true")"#;
    assert!(
        g.rule(rule, 0)
            .unwrap_err()
            .to_string()
            .contains("parts[1]")
    );
}

#[test]
fn short_missing_piece_between_straight_rods_gets_a_coupling() {
    use crate::dynamics::facets::Facets;
    let mut g = Game::new(613998).unwrap();
    g.start();
    g.rule(r#"wield('Level',[rod('wood',[[0,0,0],[0,.4,0]],.023),rod('metal',[[0,.64,0],[0,.46,0]],.021)],"w.dark=true")"#,0).unwrap();
    let d = g.equipment.device.as_ref().unwrap();
    let query = Facets::new(&d.mesh);
    for y in [0.40, 0.43, 0.46] {
        assert!(
            query
                .cast(&d.mesh, [vec3(0., y, -0.1), Vec3::Z], 0.2, 0., false, |p| p)
                .is_some()
        );
    }
}

#[test]
fn the_pin_shares_the_design_budget() {
    let mut g = Game::new(613998).unwrap();
    g.start();
    let tool = r#"wield("Gauge",[
        spindle([0,0,0],[0,.44,0],[['wood',0,1,.02]]),
        radial(39,0,hoop("brass",[0,.1,0],.021,.004)),
        radial(38,0,hoop("brass",[0,.2,0],.021,.004)),
        box("metal",[0,.55,0],[.09,.1,.09])
    ],"w.dark=true")"#;
    let error = g.rule(tool, 0).unwrap_err().to_string();
    assert!(error.contains("handle joint"), "{error}");
    g.rule(&tool.replace("radial(39", "radial(38"), 0).unwrap();
    assert!(g.equipment.device.as_ref().unwrap().mesh.triangles() <= 105_000);
}
