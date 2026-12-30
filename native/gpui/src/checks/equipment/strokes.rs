//! A contact stroke is an action of the layer. It should neither reserve
//! a target at click time nor turn a short implement into a ranged tool.

use super::*;

fn fixture(effect: &str) -> String {
    format!(
        r#"wield('Leverage',[
        spindle([0,0,0.1],[0,0,-0.69],[['wood',0,1,0.021]]),
        spindle([-0.12,0,-0.69],[0.12,0,-0.69],[['brass',0,1,0.045]])
    ],{effect},{{length:0.96,grip:[0,0,0.04],muzzle:[0,0,-0.69]}})"#
    )
}

fn beats(g: &mut Game, n: usize) {
    for _ in 0..n {
        g.cycle_equipment();
    }
}

#[test]
fn contact_is_once_on_the_ninth_tick_and_depends_on_current_aim_and_cover() {
    let mut g = aisle();
    g.people[1].pos = vec2(0., 3.);
    let close = vec3(0., 1.29, 3.);
    let use_rule = fixture(r#"swing('thrust',"if(hit.who && hit.swing.z < 0)w.dark=!w.dark")"#);
    edit(&mut g, &use_rule);
    aim(&mut g, close);
    assert!(g.equipment.swings());
    g.use_equipment();
    beats(&mut g, 8);
    assert!(!g.mood.dark);
    aim(&mut g, vec3(2., 1., 4.2));
    beats(&mut g, 22);
    assert!(!g.mood.dark, "turned away before contact");
    aim(&mut g, close);
    g.use_equipment();
    g.nav.solids.push(Solid::base(0., 3.64, 2., 3., 0.15));
    beats(&mut g, 30);
    assert!(!g.mood.dark, "cover blocks contact");
    g.nav.solids.pop();
    g.use_equipment();
    beats(&mut g, 8);
    assert!(!g.mood.dark);
    g.use_equipment();
    beats(&mut g, 1);
    assert!(g.mood.dark, "{}", g.speech);
    beats(&mut g, 25);
    assert!(g.mood.dark);
    assert_eq!(g.equipment.activations, 3);
    assert_eq!(g.equipment.device.as_ref().unwrap().uses, 3);
}

#[test]
fn out_of_reach_and_stowing_cancel_a_blow_and_a_bad_stroke_cannot_replace_one() {
    let mut g = aisle();
    edit(
        &mut g,
        &fixture(r#"swing('chop',"if(hit.contact)w.dark=true")"#),
    );
    let id = g.equipment.device.as_ref().unwrap().id;
    for bad in [
        "swing('unknown')",
        "swing('sweep',0)",
        "swing('chop',3)",
        "swing('thrust','(')",
    ] {
        assert!(g.rule(&fixture(bad), 1).is_err(), "{bad}");
        assert_eq!(g.equipment.device.as_ref().unwrap().id, id);
    }
    g.use_equipment();
    beats(&mut g, 30);
    assert!(!g.mood.dark, "guest is four metres away");
    g.people[1].pos = vec2(0., 3.);
    aim(&mut g, vec3(0., 1.29, 3.));
    g.use_equipment();
    beats(&mut g, 7);
    g.equipment.toggle();
    g.equipment.toggle();
    let previous = g.equipment.activations;
    g.use_equipment();
    assert_eq!(
        g.equipment.activations, previous,
        "redrawing cannot erase recovery"
    );
    beats(&mut g, 30);
    assert_eq!(g.equipment.device.as_ref().unwrap().uses, 1);
    assert!(!g.mood.dark);
    g.use_equipment();
    beats(&mut g, 6);
    edit(&mut g, "equip('lantern')");
    beats(&mut g, 16);
    assert!(!g.mood.dark);
    assert_eq!(g.equipment.tool, Some(Tool::Lantern));
}

#[test]
fn sweep_moves_a_loose_sphere_across_the_floor_and_the_drawn_tip_meets_it() {
    let mut g = aisle();
    edit(&mut g, &fixture("swing('sweep',0.55)"));
    edit(
        &mut g,
        "const p=craft('Round',0,3.41,[oval('wood',[0,0.06,0],[0.12,0.12,0.12])]);loose(p,{collider:'sphere',mass:0.45})",
    );
    let pos = |g: &Game| {
        g.world
            .location(g.mood.props.iter().find(|p| p.name() == "Round").unwrap())
            .unwrap()
    };
    let tip = |g: &Game| g.outlet(g.player_camera()).unwrap().w_axis.truncate();
    aim(&mut g, vec3(0., 0.06, 3.41));
    // The ball lies beyond a standing arm. A crouch moves the real eye
    // and brings it within reach rather than stretching the sleeve.
    g.use_equipment();
    beats(&mut g, 29);
    assert!(!g.equipment.struck, "standing contact is too far away");
    g.input.crouch = true;
    advance(&mut g, 0.36);
    aim(&mut g, vec3(0., 0.06, 3.41));
    let before = pos(&g);
    let rest = tip(&g);
    let sight = g.sightline(1.92);
    assert!(
        matches!(sight.contact, crate::contact::Hit::Body(_)),
        "{:?}",
        sight.contact
    );
    g.use_equipment();
    beats(&mut g, 4);
    let drawn = tip(&g);
    assert!(drawn.distance(rest) > 0.19);
    beats(&mut g, 5);
    assert!(
        tip(&g).distance(sight.at) < 0.065,
        "tip {:?} contact {:?}",
        tip(&g),
        sight.at
    );
    advance(&mut g, 0.5);
    assert!(
        pos(&g).z < before.z - 0.24,
        "before {before:?} later {:?} {}",
        pos(&g),
        g.speech
    );
    assert!(pos(&g).x.abs() < 0.08);
    assert!(tip(&g).distance(rest) < 0.025);
}

#[test]
fn resting_windup_is_independent_of_previous_distance_and_fractional_while_slowed() {
    for style in ["chop", "sweep", "thrust"] {
        let mut g = aisle();
        edit(&mut g, &fixture(&format!("swing('{style}',0.6)")));
        let grip = |g: &Game, f: f32| {
            let d = g.equipment.device.as_ref().unwrap();
            d.grip(&g.equipment, g.time() + f / 60., 0., 0.)
        };
        g.use_equipment();
        let rest = grip(&g, 0.);
        beats(&mut g, 2);
        let a = grip(&g, 0.);
        let b = grip(&g, 0.5);
        beats(&mut g, 1);
        let c = grip(&g, 0.);
        let travel = |m: glam::Mat4| m.w_axis.truncate().distance(rest.w_axis.truncate());
        assert!(travel(a) < travel(b) && travel(b) < travel(c));
        beats(&mut g, 1);
        let angle =
            |x: glam::Mat4, y: glam::Mat4| x.z_axis.truncate().angle_between(y.z_axis.truncate());
        let loaded = grip(&g, 0.);
        beats(&mut g, 1);
        assert!(
            angle(loaded, grip(&g, 0.)) < 0.13,
            "windup teleported {style}"
        );
        for _ in 5..29 {
            assert!(
                -grip(&g, 0.).w_axis.z < 0.64,
                "sleeve too far from eye, {style}"
            );
            beats(&mut g, 1);
        }
        g.nav.solids.push(Solid::base(0., 3.67, 2., 3., 0.15));
        g.use_equipment();
        beats(&mut g, 4);
        assert!(
            angle(loaded, grip(&g, 0.)) < 0.01,
            "the windup should not depend on the obstacle"
        );
        beats(&mut g, 5);
        assert!(g.equipment.struck);
        g.nav.solids.pop();
    }
}
