use super::*;
use crate::dynamics::facets::Facets;

// Draw the pin backwards, offset the centre from the design origin and
// slide the pivot along a reversed axis. All three leave the fit unchanged.
const FRAME: &str = r#"
const p=[.025,.115,-.09], a=[-.16,.115,-.09], b=[.21,.115,-.09]
wield("Compass",[
  box("wood",[.025,-.05,-.09],[.082,.1,1],0),
  rod("metal",[[a[0],-.02,p[2]],[a[0],.26,p[2]],[b[0],.26,p[2]],[b[0],-.02,p[2]]],.011),
  spindle(b,a,[["gold",0,1,.007]]),
  joint([oval("opal",p,[.048,.048,.048]),hoop("glass",p,.083,.006),
         hoop("brass",p,.145,.009,[90,0,0])],
        {pivot:[.025,2,-.09],axis:[0,-3,0],spin:-80,swing:23,frequency:.7})
],"timeScale(.5)",{length:.83,grip:[.025,-.05,.23],muzzle:[.025,-.05,-.59]})"#;

fn device(rule: &str) -> Device {
    let mut game = Game::new(613998).unwrap();
    game.start();
    game.rule(rule, 0).unwrap();
    game.equipment.device.take().unwrap()
}

#[test]
fn ring_set_turns_inside_its_frame_without_moving_the_anchors() {
    let p = vec3(0.025, 0.115, -0.09);
    let d = device(FRAME);
    let raw = device(&FRAME.replace("length:", "detail:false,length:"));
    assert_eq!(d.fit, raw.fit);
    assert_eq!(d.tip, raw.tip);
    let rotor = &d.joints[0];
    let support = Facets::new(&d.mesh);
    let radius = rotor
        .mesh
        .parts
        .iter()
        .flat_map(|p| &p.vertices)
        .map(|v| Vec3::from(v.position).distance(p))
        .fold(0., f32::max);
    assert!((0.09..0.115).contains(&radius), "rotor radius {radius}");
    let gear = Equipment::default();
    for i in 0..=72 {
        let t = i as f32 / 16.;
        let pose = rotor.joint.matrix(t);
        assert_eq!(pose, raw.joints[0].joint.matrix(t));
        assert_eq!(d.grip(&gear, t, t, 0.7), raw.grip(&gear, t, t, 0.7));
        assert!(pose.transform_point3(p).distance(p) < 1e-5);
        // Sample the whole meridian, including the static posts and both
        // end bearings. No static solid should run through the moving hub.
        for j in 0..64 {
            let (s, c) = (std::f32::consts::TAU * j as f32 / 64.).sin_cos();
            let dir = pose.transform_vector3(vec3(s, c, 0.));
            assert!(
                support
                    .cast(&d.mesh, [p, dir], radius, 0., false, |v| v)
                    .is_none(),
                "{i} {j}"
            );
        }
    }
    for dir in [-Vec3::Y, Vec3::Y] {
        let distance = support
            .cast(&d.mesh, [p, dir], radius + 0.003, 0., false, |v| v)
            .unwrap()
            .0;
        assert!(distance > radius);
    }
    let total = |d: &Device| d.mesh.triangles() + d.joints[0].mesh.triangles();
    assert!(total(&d) <= 105_000 && total(&d) <= total(&raw) + 33_000);
}

const PIN: &str = r#"spindle(b,a,[["gold",0,1,.007]]),"#;

#[test]
fn coaxial_contacts_and_ambiguous_or_clear_assemblies_are_untouched() {
    let bare = FRAME.replace(PIN, "");
    let clear = bare
        .replace(".145,.009", ".093,.005")
        .replace(".083,.006", ".06,.004");
    let dense = concat!(
        "radial(39,0,hoop('brass',[0,-.1,0],.052,.003)),",
        "radial(36,0,hoop('brass',[0,-.13,0],.046,.003)),joint(["
    );
    for (name, rule) in [
        ("clear", clear.clone()),
        (
            "intended polar journal",
            clear.replace(
                "joint([",
                "rod('gold',[[.025,.19,-.09],[.025,.27,-.09]],.005),joint([",
            ),
        ),
        (
            "enclosed detail",
            clear.replace(
                "joint([",
                "oval('wood',[.025,.115,-.022],[.012,.012,.012]),joint([",
            ),
        ),
        (
            "axle",
            FRAME.replace(PIN, "rod('brass',[[.025,-.02,-.09],[.025,.26,-.09]],.007),"),
        ),
        ("dial", bare.replace("[90,0,0]", "[0,90,0]")),
        ("hinge", bare.replace("spin:-80", "spin:0")),
        ("eccentric", bare.replace("[.025,2,-.09]", "[.045,2,-.09]")),
        ("tapered", FRAME.replace("1,.007", "1,.007,.005")),
        (
            "free pin ends",
            FRAME.replace(PIN, "rod('brass',[[-.14,.115,-.09],[.19,.115,-.09]],.007),"),
        ),
        ("no second seat", bare.replace(".26,p[2]", "-.04,p[2]")),
        (
            "sibling rotor",
            bare.replace(
                "joint([",
                "joint(hoop('gold',p,.045,.006),{axis:[1,0,0],pivot:p,spin:13}),joint([",
            ),
        ),
        (
            "two crossing shafts",
            FRAME.replace("joint([", "rod('brass',[a,b],.006),joint(["),
        ),
        (
            "large obstruction",
            bare.replace(".025,-.05,-.09", ".025,.025,-.09"),
        ),
        ("near budget", bare.replace("joint([", dense)),
        (
            "spur",
            FRAME.replace("joint([", "joint([rod('gold',[p,[0,0,0]],.005),"),
        ),
        (
            "grip on axle",
            FRAME.replace("grip:[.025,-.05,.23]", "grip:p"),
        ),
        (
            "muzzle on axle",
            FRAME.replace("muzzle:[.025,-.05,-.59]", "muzzle:p"),
        ),
        ("inferred grip", FRAME.replace("grip:[.025,-.05,.23],", "")),
        (
            "inferred muzzle",
            FRAME.replace(",muzzle:[.025,-.05,-.59]", ""),
        ),
    ] {
        let raw = device(&rule.replace("length:", "detail:false,length:"));
        let result = device(&rule);
        assert!(raw.mesh.boxes == result.mesh.boxes, "{name}: changed frame");
        assert_eq!(raw.joints.len(), result.joints.len(), "{name}");
        for (a, b) in raw.joints.iter().zip(&result.joints) {
            assert!(a.mesh.boxes == b.mesh.boxes, "{name}: changed rotor");
        }
    }
}

#[test]
fn child_bearings_move_with_the_parent_and_clear_the_inner_rim() {
    let nested = FRAME.replace(PIN, "").replace(
        r#"oval("opal",p,[.048,.048,.048]),hoop("glass",p,.083,.006)"#,
        r#"joint(hoop("glass",p,.083,.006),{pivot:p,axis:[1,0,0],spin:97})"#,
    );
    let d = device(&nested);
    let raw = device(&nested.replace("length:", "detail:false,length:"));
    let p = vec3(0.025, 0.115, -0.09);
    let [outer, inner] = &d.joints[..] else {
        panic!("lost a moving ring")
    };
    let extent = |mesh: &Asset| {
        mesh.parts
            .iter()
            .flat_map(|p| &p.vertices)
            .map(|v| Vec3::from(v.position).distance(p))
            .fold(0., f32::max)
    };
    let big = extent(&outer.mesh);
    let small = extent(&inner.mesh);
    assert!(big < 0.115 && small < big);
    assert_eq!(inner.joint.parent, 1);
    let carrier = Facets::new(&outer.mesh);
    for axis in [-Vec3::X, Vec3::X] {
        let t = carrier
            .cast(&outer.mesh, [p, axis], small + 0.003, 0., false, |v| v)
            .unwrap()
            .0;
        assert!(t > small);
    }
    for i in 0..120 {
        let t = i as f32 / 19.;
        let parent = outer.joint.matrix(t);
        let child = parent * inner.joint.matrix(t);
        assert_eq!(
            child,
            raw.joints[0].joint.matrix(t) * raw.joints[1].joint.matrix(t)
        );
        let contact = p + Vec3::X * small;
        assert!(
            parent
                .transform_point3(contact)
                .distance(child.transform_point3(contact))
                < 1e-5
        );
    }
}

#[test]
fn a_pin_only_interference_keeps_the_full_ring_diameter() {
    let clear = FRAME
        .replace(".145,.009", ".098,.006")
        .replace(".083,.006", ".065,.004");
    let free = device(&clear.replace(PIN, ""));
    let d = device(&clear);
    let p = vec3(0.025, 0.115, -0.09);
    let static_mesh = Facets::new(&d.mesh);
    assert!(
        static_mesh
            .cast(&d.mesh, [p, Vec3::Y], 0.09, 0., false, |v| v)
            .is_none()
    );
    assert!(
        d.joints[0]
            .mesh
            .boxes
            .starts_with(&free.joints[0].mesh.boxes)
    );
    assert!(d.joints[0].mesh.boxes.len() > free.joints[0].mesh.boxes.len());
}

#[test]
fn a_watch_with_a_beam_still_ticks_and_uses_the_upper_rim() {
    for hold in [
        "{beam:true}",
        "{readFrom:[0,1,0]}",
        "{beam:true,readFrom:[0,1,0]}",
    ] {
        let d = device(&format!(
            r#"const w1=dial('porcelain',[0,0,0],.12,{{normal:[0,1,0]}});
                    wield('Watch',[w1],'timeScale(.3)',{hold})"#
        ));
        assert!(d.joints.len() >= 2, "{hold}");
        assert!(d.tip.y > 0.19, "{hold} {:?}", d.tip);
    }
}
