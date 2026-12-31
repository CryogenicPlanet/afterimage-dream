//! Exercise the same E and trigger path as GPUI, with no model in the loop.
use super::*;
use glam::vec3;

fn hall() -> Game {
    let mut g = scene(613998);
    g.automatic = false;
    g.camera.p = vec2(0., 5.2);
    for (i, p) in g.people.iter_mut().enumerate() {
        p.pos = vec2(7. + 0.022 * i as f32, -2.2);
        p.route.clear();
        p.directed = 120.;
        p.next = 120.;
    }
    focus(&mut g, 0., 1.2, 3.3);
    g
}
fn focus(g: &mut Game, x: f32, y: f32, z: f32) {
    let d = vec3(x, y, z) - xz(g.camera.p, g.camera.eye);
    g.camera.yaw = bearing(vec2(-d.x, -d.z));
    g.camera.pitch = (d.y / d.length()).asin();
    g.cut_camera();
}
const KNOB: &str = r#"const p=craft("Switch",0,3.3,[
    box("wood",[0,.55,0],[.22,1.1,.23]),
    box("brass",[0,1.2,0],[.38,.24,.28])
]);"#;
fn state(g: &Game) -> u16 {
    g.mood
        .props
        .iter()
        .find_map(|p| p.mechanism.as_ref())
        .unwrap()
        .state
}

#[test]
fn a_self_removing_switch_does_not_hide_its_second_callback() {
    let mut g = hall();
    let bad = format!(
        r#"{KNOB}interact(p,{{label:'Break', onUse:"removeProp(self.name,self.x,self.z)",onHit:"if (self.state===0) missingFn()"}})"#
    );
    let error = g
        .execute_rule(&bad, 1, Some("break the switch"))
        .unwrap_err()
        .to_string();
    assert!(error.contains("missingFn"), "{error}");
}

#[test]
fn a_rehearsal_detects_missing_prop_bindings_without_moving_the_switch() {
    let mut g = hall();
    let bad = format!(
        r#"{KNOB}interact(p,{{label:'Press', onUse:"self.state++",onHit:"changeMe(self)"}})"#
    );
    let count = g.mood.props.len();
    let error = g
        .execute_rule(&bad, 1, Some("a switch that changes when hit"))
        .unwrap_err()
        .to_string();
    assert!(error.contains("changeMe"), "{error}");
    assert_eq!(count, g.mood.props.len());
    g.execute_rule(
        &bad.replace("changeMe(self)", "self.state++"),
        1,
        Some("a switch"),
    )
    .unwrap();
    assert_eq!(state(&g), 0);
}

#[test]
fn switch_remembers_its_local_lens_even_after_move_and_history() {
    let mut g = hall();
    let code = format!(
        r#"{KNOB}spotlight(p,{{from:[0,1.3,.18],to:[0,.6,3],power:3,mounted:true}});
        interact(p,{{label:"Switch",onUse:"self.state=self.light()?1:0"}})"#
    );
    edit(&mut g, &code);
    let (from, to, lens) = g.scene_lights()[0].unwrap();
    assert!(g.use_fixture());
    assert!(g.scene_lights()[0].is_none());
    g.quick_effect("undo").unwrap().unwrap();
    assert_eq!(g.scene_lights()[0], Some((from, to, lens)));
    assert!(g.use_fixture());
    assert!(g.scene_lights()[0].is_none());
    edit(&mut g, "moveProp('Switch',0,3.3,1,3.3)");
    focus(&mut g, 1., 1.2, 3.3);
    assert!(g.use_fixture());
    let (moved, aim, light) = g.scene_lights()[0].unwrap();
    assert_eq!(state(&g), 1);
    assert_eq!(light, lens);
    assert!(moved.distance(from + glam::Vec3::X) < 0.01);
    assert!(aim.distance(to + glam::Vec3::X) < 0.01);
    assert!(g.scene_lights()[1].is_none());
}

#[test]
fn mismatched_light_anchor_fails_rehearsal() {
    let mut g = hall();
    let code = format!(
        r#"{KNOB}spotlight(p);interact(p,{{label:"Off",onUse:"spotlight([self.x,0,self.z],false)"}})"#
    );
    let error = g
        .execute_rule(&code, 1, Some("give me a working switch"))
        .unwrap_err();
    assert!(error.to_string().contains("No such spotlight"), "{error}");
    assert!(g.scene_lights()[0].is_none());
}

#[test]
fn state_lives_on_the_object_and_undo_does_not_run_the_callback_again() {
    let mut g = hall();
    edit(
        &mut g,
        &format!(
            "{KNOB}{}",
            r#"interact(p, {label:"Turn once",onUse:"self.state++;self.label='Turn again';w.news=hit.action+self.name+self.state"})"#
        ),
    );
    assert_eq!(g.mechanism_label(), Some("Turn once"));
    let revision = g.hotel.revision;
    for i in 1..=2 {
        assert!(g.use_fixture());
        assert_eq!(state(&g), i, "{}", g.speech);
        assert_eq!(g.mechanism_label(), Some("Turn again"));
        assert_eq!(g.mood.news, format!("useSwitch{i}"));
        assert_eq!(g.hotel.revision, revision);
    }
    g.replay_edit(false, true).unwrap();
    assert_eq!(state(&g), 1);
    g.replay_edit(true, true).unwrap();
    assert_eq!(state(&g), 2);
    assert_eq!(g.hotel.revision, revision);
    edit(&mut g, "moveProp('Switch',0,3.3,1,3.3)");
    assert!(g.mechanism_label().is_none());
    focus(&mut g, 1., 1.2, 3.3);
    assert!(g.use_fixture());
    assert_eq!(state(&g), 3);
    edit(&mut g, "interact(nearestProp('Switch',1,3),null)");
    assert!(g.mechanism_label().is_none());
}
#[test]
fn only_the_first_reachable_surface_offers_a_control() {
    let mut g = hall();
    edit(
        &mut g,
        &format!(
            "{KNOB}{}",
            r#"interact(p,{label:"Ring",onUse:"self.state++"})"#
        ),
    );
    g.camera.p.y += 1.6;
    focus(&mut g, 0., 1.2, 3.3);
    assert!(g.mechanism_label().is_none());
    g.camera.p.y -= 1.6;
    focus(&mut g, 0., 1.2, 3.3);
    g.people[1].pos = vec2(0., 4.2);
    assert!(g.mechanism_label().is_none());
    g.people[1].pos = vec2(7., -2.2);
    edit(&mut g, "create('wall',0,4.2)");
    assert!(g.mechanism_label().is_none());
    assert_eq!(state(&g), 0);
    edit(&mut g, "removeProp('wall',0,4.2)");
    assert!(g.use_fixture());
    assert_eq!(state(&g), 1);
}

#[test]
fn a_real_gate_reverses_on_each_use() {
    let mut g = hall();
    edit(
        &mut g,
        &format!(
            "{KNOB}{}",
            r#"
    animate("Screen",[box("metal",[0,1,0],[2,2,.12])],[[1.6,0,2.4],[1.6,2.5,2.4]],{speed:0,ground:false,face:false,solid:true})
    interact(p,{label:"Lift",onUse:"self.state^=1;retime('Screen',self.state?1.8:-1.8)"})"#
        ),
    );
    let closed = |g: &Game| g.fleet.blocked(vec2(1.6, 2.4), 0.);
    assert!(closed(&g));
    assert!(g.use_fixture());
    assert_eq!(state(&g), 1, "{}", g.speech);
    advance(&mut g, 1.6);
    assert!(!closed(&g));
    assert!(g.use_fixture());
    advance(&mut g, 1.6);
    assert!(closed(&g));
}
#[test]
fn hitscan_hammer_and_projectiles_activate_the_same_object() {
    let mut g = hall();
    edit(
        &mut g,
        &format!(
            "{KNOB}{}",
            r#"interact(p,{label:"Ring",onHit:"self.state++;announce(hit.action)"});equip('pistol')"#
        ),
    );
    assert_eq!(g.mechanism_label(), None);
    for (i, verb) in ["shot", "hammer", "projectile"].into_iter().enumerate() {
        match verb {
            "shot" => g.use_equipment(),
            "hammer" => {
                edit(&mut g, "equip('hammer')");
                g.use_equipment()
            }
            _ => {
                edit(
                    &mut g,
                    "launch({from:[0,1.2,4.7],to:[0,1.2,3.3],gravity:0},'w.snow=.5')",
                );
                advance(&mut g, 0.3);
            }
        }
        assert_eq!(state(&g), i as u16 + 1, "{verb} {}", g.speech);
        assert_eq!(g.mood.news, verb);
    }
    assert_eq!(g.mood.snow, 0.5);
}
#[test]
fn impact_receipt_shows_the_live_score_even_when_the_finish_changes() {
    let mut g = hall();
    edit(
        &mut g,
        &format!(
            "{KNOB}{}",
            r#"interact(p,{label:"Points 0",onHit:"self.state++;self.label='Points '+self.state;styleProp(self.name,self.x,self.z,{color:0x22aadd})"});equip('pistol')"#
        ),
    );
    g.use_equipment();
    assert_eq!(g.speech, "Points 1");
    assert_eq!(g.mechanism_label(), None);
}

#[test]
fn a_removed_object_cannot_trigger_its_replacement() {
    let mut g = hall();
    edit(
        &mut g,
        r#"
    interact(create('wall',0,3.3),{label:"Trip",onHit:"w.dark=true"})
    interact(create('wall',0,1.4),{label:"Trap",onHit:"w.dark=true"})
    launch({from:[0,1.2,4.7],to:[0,1.2,3.3],gravity:0},"removeProp('wall',0,3.3);moveProp('wall',0,1.4,0,3.3);w.snow=.4")
    "#,
    );
    advance(&mut g, 0.3);
    assert_eq!(g.mood.snow, 0.4, "{}", g.speech);
    assert!(!g.mood.dark);
    assert_eq!(g.mood.props.last().unwrap().at(), vec2(0., 3.3));
}

#[test]
fn invalid_controls_fail_before_install_and_faults_are_atomic() {
    let mut g = hall();
    let before = g.mood.props.clone();
    for settings in [
        "{label:'Bad'}",
        "{label:'Bad',onUse:'while ('}",
        "{label:'Bad',onUse:'x',state:-1}",
        "{label:'Bad',onUse:'x',onWalk:'x'}",
        "{label:'Bad',onHit:'x'.repeat(2401)}",
        "{label:'two\\nlines',onUse:'x'}",
    ] {
        assert!(
            g.rule(&format!("{KNOB}interact(p,{settings})"), 1).is_err(),
            "{settings}"
        );
        assert_eq!(g.mood.props, before);
    }
    edit(
        &mut g,
        &format!(
            "{KNOB}{}",
            r#"interact(p,{label:"Jam",onUse:"self.state++;while(true){}",onHit:"self.state++;launch({},'w.dark=true')"});equip('pistol')"#
        ),
    );
    assert!(g.use_fixture());
    assert_eq!(state(&g), 0);
    assert!(g.speech.contains("Jam"), "{}", g.speech);
    g.use_equipment();
    assert_eq!(state(&g), 0);
    assert!(g.speech.contains("second flight"), "{}", g.speech);
    assert!(g.equipment.recoil > 0.);
}

#[test]
fn a_glass_control_accepts_first_contact_and_stays_transparent_to_sight() {
    let mut g = hall();
    edit(
        &mut g,
        r#"
        const p=craft('Casing',0,3.3,[box('glass',[0,.8,0],[1,1.6,.025])]);
        interact(p,{label:'Tap glass',onUse:"self.state++;self.label='Rung '+self.state",onHit:"self.state+=3"});
        equip('pistol')
    "#,
    );
    assert_eq!(g.mechanism_label(), Some("Tap glass"));
    let h = g.sightline(2.65);
    assert_eq!(h.prop(&g).unwrap().name(), "Casing");
    assert!((h.at.z - 3.3125).abs() < 0.003, "{h:?}");
    assert!(
        g.hotel
            .surface_hit(vec3(0., 1., 4.), -glam::Vec3::Z, 1.)
            .is_none()
    );
    assert!(g.use_fixture());
    assert_eq!(g.speech, "Rung 1");
    g.use_equipment();
    assert_eq!(state(&g), 4);
    edit(&mut g, "interact(nearestProp('Casing',0,3.3),null)");
    assert!(g.sightline(2.65).prop(&g).is_none());
}

#[test]
fn the_handle_can_be_part_of_a_separate_moving_mesh() {
    let mut g = hall();
    edit(
        &mut g,
        r#"
        const p=craft('Spindle',0,3.3,[box('wood',[0,.1,0],[.3,.2,.2])]);
        animate('Lever',[box('brass',[0,1.2,0],[.6,.33,.22])],[p.x,0,p.z],{solid:false,mount:p});
        interact(p,{label:'Throw',onUse:"self.state++"})
    "#,
    );
    assert_eq!(g.mechanism_label(), Some("Throw"));
    assert!(g.use_fixture());
    assert_eq!(state(&g), 1);
    edit(&mut g, "moveProp('Spindle',0,3.3,.6,3.3)");
    assert!(g.mechanism_label().is_none());
    focus(&mut g, 0.6, 1.2, 3.3);
    assert!(g.use_fixture());
    assert_eq!(state(&g), 2);
    edit(&mut g, "removeProp('Spindle',.6,3.3)");
    assert!(g.mood.environment.motion.is_empty());
    assert!(g.mechanism_label().is_none());
    edit(&mut g, "undoRemoval()");
    assert!(g.use_fixture());
    assert_eq!(state(&g), 3);
}

#[test]
fn identical_replacement_keeps_distinct_identity_across_history_and_impact() {
    let mut g = hall();
    let make = "interact(create('wall',0,3.3),{label:'Old',onHit:'w.dark=true'})";
    edit(&mut g, make);
    let id = g.mood.props.last().unwrap().instance.clone();
    let before_props = g.mood.props.len();
    let before_removed = g.mood.removed.len();
    let mark = g.history.mark();
    edit(&mut g, &format!("removeProp('wall',0,3.3);{make}"));
    assert_ne!(g.history.mark(), mark);
    assert!(!std::sync::Arc::ptr_eq(
        &id,
        &g.mood.props.last().unwrap().instance
    ));
    g.replay_edit(false, true).unwrap();
    assert_eq!(g.mood.props.len(), before_props);
    assert_eq!(g.mood.removed.len(), before_removed);
    assert!(std::sync::Arc::ptr_eq(
        &id,
        &g.mood.props.last().unwrap().instance
    ));

    edit(
        &mut g,
        &format!("removeProp('wall',0,3.3);{make};w.snow=.4"),
    );
    g.replay_edit(false, true).unwrap();
    assert_eq!(g.mood.snow, 0.);
    assert_eq!(g.mood.removed.len(), before_removed);
    assert!(std::sync::Arc::ptr_eq(
        &id,
        &g.mood.props.last().unwrap().instance
    ));

    edit(
        &mut g,
        &format!(
            r#"
        create('chair',1.5,1.4);
        launch({{from:[0,1.2,4.7],to:[0,1.2,3.3],gravity:0}},"removeProp('wall',0,3.3);{make};w.snow=.4")
    "#
        ),
    );
    advance(&mut g, 0.3);
    assert_eq!(g.mood.snow, 0.4, "{}", g.speech);
    assert!(!g.mood.dark);
}

#[test]
fn restored_mounts_keep_their_parent_across_relocation_and_retime() {
    let mut g = hall();
    edit(
        &mut g,
        r#"
        animate('Free',[box('brass',[0,1.2,0],[.6,.33,.22])],[0,0,3.3],{solid:false,mount:false});
        const p=craft('Base',0,3.3,[box('wood',[0,.1,0],[.3,.2,.2])]);
        animate('Lever',[box('brass',[0,1.2,0],[.6,.33,.22])],[p.x,0,p.z],{solid:false,mount:p});
        interact(p,{label:'Base control',onUse:'self.state++'});
        create('chair',1.5,3.3)
    "#,
    );
    edit(&mut g, "removeProp('Base',0,3.3);undoRemoval();w.snow=.2");
    assert_eq!(g.mechanism_label(), Some("Base control"));
    assert!(g.use_fixture());
    assert_eq!(state(&g), 1);
    assert!(g.rule("w.dark=true", 0).is_ok());

    edit(
        &mut g,
        "moveProp('Base',0,3.3,1,3.3);removeProp('Base',1,3.3)",
    );
    assert_eq!(g.mood.environment.motion.len(), 1);
    assert_eq!(g.mood.environment.motion[0].name, "Free");
    let brief: serde_json::Value = serde_json::from_str(&g.world_brief()).unwrap();
    assert_eq!(brief["removed"][0]["parked"], serde_json::json!(["Lever"]));

    edit(&mut g, "undoRemoval()");
    assert!(g.mechanism_label().is_none());
    focus(&mut g, 1., 1.2, 3.3);
    assert_eq!(g.mechanism_label(), Some("Base control"));
    assert!(g.use_fixture());
    assert_eq!(state(&g), 2);

    edit(&mut g, "removeProp('Base',1,3.3)");
    edit(
        &mut g,
        "undoRemoval();moveProp('Base',1,3.3,0,3.3);retime('Lever',{rate:0})",
    );
    assert!(g.mechanism_label().is_none());
    focus(&mut g, 0., 1.2, 3.3);
    assert_eq!(g.mechanism_label(), Some("Base control"));
    assert!(g.use_fixture());
    assert_eq!(state(&g), 3);
    let lever = g
        .fleet
        .summary()
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["name"] == "Lever")
        .cloned()
        .unwrap();
    assert_eq!(lever["rate"], 0.0);
}

#[test]
fn shuttle_fitting_leaves_mounts_intact_and_obeys_retime() {
    let mut g = hall();
    let mounted = g.execute_rule(
        r#"
        const p=craft('Base',0,3.3,[box('wood',[0,.1,0],[.3,.2,.2])]);
        animate('Moth',[box('brass',[0,0,0],[.4,.1,.1])],[p.x,0,p.z],{solid:false,mount:p,lift:3.2,face:false});
        interact(p,{label:'Fly',onUse:'self.state++'})
    "#,
        0,
        Some("make it float back and forth along the aisle"),
    );
    assert!(mounted.is_err());
    assert!(g.mood.environment.motion.is_empty());
    assert!(g.rule("w.dark=true", 0).is_ok());

    g.execute_rule(
        "animate('Moth',[box('brass',[0,0,0],[.4,.1,.1])],[0,0,3.3],{solid:false,lift:3.2,face:false})",
        0,
        Some("make it float back and forth along the aisle"),
    )
    .unwrap();
    advance(&mut g, 0.8);
    let before = g.fleet.summary()[0]["distance"].as_f64().unwrap();
    assert!(before > 0.5);
    edit(&mut g, "retime('Moth',-1)");
    advance(&mut g, 0.4);
    let after = g.fleet.summary()[0]["distance"].as_f64().unwrap();
    assert!(after < before - 0.2, "before {before} after {after}");
}

#[test]
fn pinned_lift_arrival_waits_while_paused_and_clears_collision_when_done() {
    let mut g = hall();
    edit(
        &mut g,
        &format!(
            "{KNOB}{}",
            r#"
        animate('Screen',[box('metal',[0,1,0],[2,2,.12])],[1.6,0,2.4],{ground:false,face:false,solid:true});
        interact(p,{label:'Lift',onUse:"retime('Screen',{lift:2.5,seconds:.6});onArrival('Screen','w.dark=true')"})
    "#
        ),
    );
    assert!(g.fleet.blocked(vec2(1.6, 2.4), 0.));
    assert!(g.use_fixture());
    assert_eq!(g.queue.ids().len(), 1);

    advance(&mut g, 0.3);
    edit(&mut g, "retime('Screen',{rate:0})");
    advance(&mut g, 0.9);
    assert!(!g.mood.dark);
    assert_eq!(g.queue.ids().len(), 1);

    edit(&mut g, "retime('Screen',{rate:1})");
    advance(&mut g, 0.35);
    assert!(!g.fleet.blocked(vec2(1.6, 2.4), 0.));
    assert!(g.mood.dark);
    assert!(g.queue.is_empty());
}

#[test]
fn identical_rebind_is_a_new_contact_and_history_restores_the_old_binding() {
    let mut g = hall();
    let bind = "interact(nearestProp('Switch',0,3.3),{label:'Old',onHit:'self.state++'})";
    edit(&mut g, &format!("{KNOB}{bind}"));
    let binding = |g: &Game| {
        g.mood
            .props
            .iter()
            .find_map(|p| p.mechanism.as_ref())
            .unwrap()
            .binding
            .clone()
    };
    let original = binding(&g);
    edit(
        &mut g,
        &format!(r#"launch({{from:[0,1.2,4.7],to:[0,1.2,3.3],gravity:0}},"{bind}")"#),
    );
    advance(&mut g, 0.3);
    assert_eq!(state(&g), 0, "the contact predates its replacement");
    let second = binding(&g);
    assert!(!std::sync::Arc::ptr_eq(&original, &second));
    edit(&mut g, bind);
    assert!(!std::sync::Arc::ptr_eq(&second, &binding(&g)));
    g.replay_edit(false, true).unwrap();
    assert!(std::sync::Arc::ptr_eq(&second, &binding(&g)));
}

#[test]
fn impact_rewrites_do_not_arm_a_control_retroactively() {
    {
        // A different binding can have exactly the same source code.
        let mut g = hall();
        edit(
            &mut g,
            &format!(
                "{KNOB}{}",
                r#"
            interact(p,{label:'Old',onHit:'self.state++'});
            launch({from:[0,1.2,4.7],to:[0,1.2,3.3],gravity:0},"interact(nearestProp('Switch',0,3.3),{label:'New',state:10,onHit:'self.state++'})")
        "#
            ),
        );
        advance(&mut g, 0.3);
        assert_eq!(state(&g), 10);
    }
    {
        let mut g = hall();
        edit(
            &mut g,
            &format!(
                "{KNOB}{}",
                r#"launch({from:[0,1.2,4.7],to:[0,1.2,3.3],gravity:0},"interact(nearestProp('Switch',0,3.3),{label:'New',onHit:'self.state++'})")"#
            ),
        );
        advance(&mut g, 0.3);
        assert_eq!(state(&g), 0);
    }
    {
        let mut g = hall();
        edit(
            &mut g,
            &format!(
                "{KNOB}{}",
                r#"
            interact(p,{label:'Original',onHit:'w.snow=.5'});
            launch({from:[0,1.2,4.7],to:[0,1.2,3.3],gravity:0},"interact(nearestProp('Switch',0,3.3),{label:'New',onHit:'w.dark=true'})")
        "#
            ),
        );
        advance(&mut g, 0.3);
        assert!(!g.mood.dark);
        assert_eq!(g.mood.snow, 0.);
    }
    {
        let mut g = hall();
        edit(
            &mut g,
            r#"
            const p=create('wall',0,3.3);
            interact(p,{label:'Original',onHit:'w.snow=.5'});
            launch({from:[0,1.2,4.7],to:[0,1.2,3.3],gravity:0},"const p=nearestProp('wall',0,3.3);p.asset='chair';interact(p,{label:'New',onHit:'w.dark=true'})")
        "#,
        );
        advance(&mut g, 0.3);
        assert!(!g.mood.dark);
        assert_eq!(g.mood.snow, 0.);
    }
}

#[test]
fn bouncing_projectiles_count_every_physical_control_contact() {
    {
        let mut g = hall();
        edit(
            &mut g,
            &format!(
                "{KNOB}{}",
                r#"
            interact(p,{label:'Ring',onHit:'self.state++'});
            launch({from:[0,1.2,4.7],to:[0,1.2,3.3],speed:10,gravity:0,bounces:1,life:.25},"announce(hit.kind)")
        "#
            ),
        );
        advance(&mut g, 0.35);
        assert_eq!(state(&g), 1);
    }
    {
        let mut g = hall();
        edit(
            &mut g,
            r#"
            for (const [name,z] of [['Front',3.3],['Back',3.39]]) {
                const p=craft(name,0,z,[box('brass',[0,.8,0],[.6,1.6,.025],0)]);
                interact(p,{label:name,onHit:'self.state++'})
            }
            for(let i=0;i<4;i++) launch({from:[0,1.2,3.345],to:[0,1.2,3.3],gravity:0,radius:.012,speed:120,bounces:6},'w.dark=!w.dark')
        "#,
        );
        let counts = |g: &Game| {
            g.mood
                .props
                .iter()
                .filter_map(|p| p.mechanism.as_ref().map(|m| m.state))
                .collect::<Vec<_>>()
        };
        g.step_flight();
        assert_eq!(counts(&g), [2, 2]);
        for _ in 0..7 {
            g.step_flight();
        }
        assert_eq!(counts(&g), [16, 12]);
        assert!(!g.mood.dark);
    }
}

#[test]
fn handler_scope_validation_and_state_bounds_stay_atomic() {
    {
        let mut g = hall();
        edit(
            &mut g,
            &format!(
                "{KNOB}{}",
                r#"interact(p,{label:'Switch',onUse:'var hit;self.state++'})"#
            ),
        );
        assert!(g.use_fixture());
        assert_eq!(state(&g), 1);
    }
    {
        let mut g = hall();
        edit(
            &mut g,
            &format!(
                "{KNOB}{}",
                r#"interact(p,{label:'Me',state:6,onUse:'self.state=undefined'})"#
            ),
        );
        assert!(g.use_fixture());
        assert_eq!(state(&g), 6);
        assert!(g.speech.contains("integer from 0 to 65535"), "{}", g.speech);
    }
}

#[test]
fn inferred_mount_follows_a_parent_moved_in_the_same_edit() {
    let mut g = hall();
    edit(
        &mut g,
        r#"
        const p=craft('Base',0,3.3,[box('wood',[0,.1,0],[.3,.2,.2])]);
        animate('Lever',box('brass',[0,1.2,0],[.6,.33,.22]),[0,0,3.3],{solid:false});
        interact(p,{label:'Crank',onUse:'self.state++'});
        moveProp('Base',0,3.3,1,3.3)
    "#,
    );
    focus(&mut g, 1., 1.2, 3.3);
    assert_eq!(g.mechanism_label(), Some("Crank"));
}

#[test]
fn a_switch_lights_the_marked_part_of_the_lamp_in_use() {
    let mut g = hall();
    edit(
        &mut g,
        r##"
        for(const x of [-.4,.4]) {
            const p=craft("Lamp",x,3.3,[
                box("porcelain#1A4D9B",[0,.5,0],[.2,1,.2]),
                lit(box("glass#FFD9A0",[0,1.2,0],[.3,.4,.3]))]);
            interact(p,{label:"Switch",onUse:"self.state^=1;styleProp(self.name,self.x,self.z,{glow:self.state?2:0})"});
        }"##,
    );
    // Emission of the body and the shade of each lamp, as drawn.
    let glow = |g: &Game| {
        let room = &g.hotel.room;
        room.designs
            .iter()
            .map(|&key| {
                let row = &room.opaque[&key][0];
                assert!(row.params[0] > -2., "whole-object glow");
                let mesh = room.source(key).unwrap();
                assert_eq!(mesh.parts.len(), 2);
                [mesh.parts[0].emission, mesh.parts[1].emission]
            })
            .collect::<Vec<_>>()
    };
    let (off, on) = ([0., 0.], [0., 2.]);
    assert_eq!(glow(&g), [off, off]);
    focus(&mut g, 0.4, 1.2, 3.3);
    assert!(g.use_fixture());
    assert_eq!(glow(&g), [off, on], "{}", g.speech);
    assert_eq!(g.speech, "The Lamp changes.");
    focus(&mut g, -0.4, 1.2, 3.3);
    assert!(g.use_fixture());
    assert_eq!(glow(&g), [on, on]);
    assert!(g.use_fixture());
    assert_eq!(glow(&g), [off, on]);
    g.replay_edit(false, true).unwrap();
    assert_eq!(glow(&g), [on, on]);

    // The switch survives a save, still lit, and can be turned off.
    let saved = serde_json::to_string(&g.mood).unwrap();
    g.mood = serde_json::from_str(&saved).unwrap();
    edit(&mut g, "moveProp('Lamp',.4,3.3,.4,3.2)");
    assert_eq!(glow(&g), [on, on]);
    assert!(g.use_fixture());
    assert_eq!(glow(&g), [off, on]);
}

#[test]
fn exact_placements_check_the_combined_walls_and_preserve_a_real_exit() {
    let mut g = hall();
    let arch = r#"animate("Sides",[
       box("wood",[0,.9,-1.3],[2.7,1.8,.1]),
       box("wood",[-1.3,.9,0],[.1,1.8,2.7]),
       box("wood",[1.3,.9,0],[.1,1.8,2.7])
    ],[0,5.2],{face:false,solid:true,ground:false})"#;
    let back = r#"animate("Back",[box("wood",[0,.9,0],[2.7,1.8,.1])],[0,6.5],{face:false,solid:true,ground:false})"#;
    edit(&mut g, arch);
    let trapped = g.rule(back, 0).unwrap_err();
    assert!(trapped.to_string().contains("opening"), "{trapped}");
    assert!(!g.fleet.blocked(vec2(0., 6.5), 0.));
    // Adding built scenery can also close a gap left by a previous motion.
    let wall = r#"craft("Fence",0,6.5,[box("wood",[0,.9,0],[2.7,1.8,.1])])"#;
    let trapped = g.rule(wall, 0).unwrap_err();
    assert!(trapped.to_string().contains("opening"), "{trapped}");
    // A traversable sill, even at the very same address, leaves a way out.
    edit(&mut g, &back.replace(".9,0],[2.7,1.8", ".06,0],[2.7,.12"));
}

#[test]
fn pinned_pieces_cannot_box_in_an_occupied_guest() {
    let mut g = hall();
    let id = g.set.present.iter().position(|&here| here).unwrap();
    g.people[id].pos = vec2(0., 2.);
    let cage = r#"animate("Frame",[
        box("wood",[0,.9,-1.3],[2.7,1.8,.1]),
        box("wood",[0,.9,1.3],[2.7,1.8,.1]),
        box("wood",[-1.3,.9,0],[.1,1.8,2.7]),
        box("wood",[1.3,.9,0],[.1,1.8,2.7])
    ],[0,2],{face:false,solid:true})"#;
    // A path with a motor at rest is just as solid as a pinned partition.
    let stopped = cage.replace(
        "[0,2],{face:",
        "[[0,0,2],[0,2.5,2]],{speed:0,ground:false,face:",
    );
    let trapped = g.rule(&stopped, 0).unwrap_err();
    assert!(trapped.to_string().contains("guest"), "{trapped}");
    assert!(!g.fleet.active());
    let trapped = g.rule(cage, 0).unwrap_err();
    assert!(trapped.to_string().contains("guest"), "{trapped}");
    assert!(!g.fleet.active());
}

#[test]
fn impact_binding_respects_explicit_exact_replacements_without_retargeting() {
    let color_at = |g: &Game, x: f32, z: f32| {
        g.mood
            .props
            .iter()
            .find(|p| p.name() == "Switch" && (p.x - x).abs() < 1e-4 && (p.z - z).abs() < 1e-4)
            .and_then(|p| p.finish.color)
    };
    // 1. Removing the struck Switch and crafting a replacement onto its exact old
    // position lets styleProp('Switch', oldX, oldZ, ...) style the replacement.
    {
        let mut g = hall();
        edit(
            &mut g,
            &format!(
                "{KNOB}{}",
                r#"
            craft("Switch",1,3.3,[box("wood",[0,.55,0],[.22,1.1,.23])]);
            interact(p,{label:"Swap",onUse:`
                removeProp('Switch',0,3.3);
                craft('Switch',0,3.3,[box('wood',[0,.55,0],[.22,1.1,.23])]);
                styleProp('Switch',0,3.3,{color:0x22aadd});
            `})
        "#
            ),
        );
        assert!(g.use_fixture());
        assert_eq!(color_at(&g, 0., 3.3), Some(0x22aadd), "{}", g.speech);
        assert_eq!(color_at(&g, 1., 3.3), None);
    }
    // 2. Removing the struck Switch and moving another Switch onto its old position
    // styles the moved-in replacement rather than throwing.
    {
        let mut g = hall();
        edit(
            &mut g,
            &format!(
                "{KNOB}{}",
                r#"
            craft("Switch",1,3.3,[box("wood",[0,.55,0],[.22,1.1,.23])]);
            interact(p,{label:"Pull",onHit:`
                removeProp('Switch',0,3.3);
                moveProp('Switch',1,3.3,0,3.3);
                styleProp('Switch',0,3.3,{color:0x33bb66});
            `});
            equip('pistol')
        "#
            ),
        );
        g.use_equipment();
        assert_eq!(color_at(&g, 0., 3.3), Some(0x33bb66), "{}", g.speech);
        assert_eq!(color_at(&g, 1., 3.3), None);
    }
    // 3. Moving the struck Switch away and crafting or moving a different Switch
    // onto the old position styles the replacement, not the moved original.
    for replace in [
        "craft('Switch',0,3.3,[box('wood',[0,.55,0],[.22,1.1,.23])]);",
        "moveProp('Switch',1,3.3,0,3.3);",
    ] {
        let mut g = hall();
        edit(
            &mut g,
            &format!(
                "{KNOB}craft('Switch',1,3.3,[box('wood',[0,.55,0],[.22,1.1,.23])]);\
                 interact(p,{{label:'Shift',onUse:`moveProp('Switch',0,3.3,2,3.3);{replace}styleProp('Switch',0,3.3,{{color:0xcc5522}});`}})"
            ),
        );
        assert!(g.use_fixture());
        assert_eq!(
            color_at(&g, 0., 3.3),
            Some(0xcc5522),
            "{replace} {}",
            g.speech
        );
        assert_eq!(color_at(&g, 2., 3.3), None, "{replace}");
    }
    // 4. Safeguards remain: removing without an exact replacement still throws and
    // never silently retargets a neighbour; moving without a replacement keeps the
    // struck identity; rounded coordinates still match the struck prop.
    {
        let mut g = hall();
        edit(
            &mut g,
            r#"
            const p=craft("Switch",0,3.001,[
                box("wood",[0,.55,0],[.22,1.1,.23]),
                box("brass",[0,1.2,0],[.38,.24,.28])
            ]);
            craft("Switch",.6,3.0,[box("wood",[0,.55,0],[.22,1.1,.23])]);
            interact(p,{label:"Vanish",onUse:"removeProp('Switch',0,3);styleProp('Switch',0,3,{color:0xff0000})"})
        "#,
        );
        assert!(g.use_fixture());
        assert!(g.speech.contains("gone"), "{}", g.speech);
        assert_eq!(color_at(&g, 0.6, 3.0), None);
    }
    {
        let mut g = hall();
        edit(
            &mut g,
            &format!(
                "{KNOB}{}",
                r#"
            craft("Switch",.5,3.3,[box("wood",[0,.55,0],[.22,1.1,.23])]);
            interact(p,{label:"Slide",onUse:"moveProp('Switch',0,3.3,2,3.3);styleProp('Switch',0,3.3,{color:0x4488ff})"})
        "#
            ),
        );
        assert!(g.use_fixture());
        assert_eq!(color_at(&g, 2., 3.3), Some(0x4488ff), "{}", g.speech);
        assert_eq!(color_at(&g, 0.5, 3.3), None);
    }
}

#[test]
fn self_control_tracks_live_rebind_and_disarm() {
    let mut g = hall();
    edit(
        &mut g,
        &format!(
            "{KNOB}{}",
            r#"interact(p,{label:"Arm",onUse:`
                interact(nearestProp(self.name,self.x,self.z),{label:"Armed",state:5,onUse:"self.state+=2"});
                self.state++;
                self.label="Ready "+self.state;
            `})"#
        ),
    );
    assert!(g.use_fixture());
    assert_eq!(state(&g), 6, "{}", g.speech);
    assert_eq!(g.mechanism_label(), Some("Ready 6"));
    assert_eq!(g.speech, "Ready 6");
    assert!(g.use_fixture());
    assert_eq!(state(&g), 8, "{}", g.speech);

    // Writing to self after interact(p, null) fails atomically rather than
    // mutating a detached mechanism object.
    edit(
        &mut g,
        r#"interact(nearestProp('Switch',0,3.3),{label:"Fault",state:4,onUse:"interact(nearestProp(self.name,self.x,self.z),null);self.state++"})"#,
    );
    assert!(g.use_fixture());
    assert_eq!(state(&g), 4, "{}", g.speech);
    assert!(g.speech.contains("no longer has a control"), "{}", g.speech);

    // Cleanly disarming self without further self.state/label access succeeds.
    edit(
        &mut g,
        r#"interact(nearestProp('Switch',0,3.3),{label:"Once",onUse:"interact(nearestProp(self.name,self.x,self.z),null)"})"#,
    );
    assert!(g.use_fixture());
    assert!(g.mechanism_label().is_none());
}

#[test]
fn retime_unmounts_and_parent_scale_rescales_mounted_lift() {
    let mut g = hall();
    edit(
        &mut g,
        r#"
        const p=craft('Base',0,3.3,[box('wood',[0,.6,0],[.5,1.2,.5])]);
        animate('Dial',[box('brass',[0,.1,0],[.2,.2,.2])],[p.x,0,p.z],{solid:false,mount:p,lift:1.2});
        interact(p,{label:'Base',onUse:'self.state++'})
    "#,
    );
    let dial = |g: &Game| {
        g.fleet
            .summary()
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["name"] == "Dial")
            .cloned()
            .unwrap()
    };
    assert!(dial(&g)["mount"].is_u64());
    assert!((dial(&g)["lift"].as_f64().unwrap() - 1.2).abs() < 1e-4);
    assert!((dial(&g)["position"][1].as_f64().unwrap() - 1.3).abs() < 1e-3);

    // Scaling the parent 2x must also scale m.lift so the dial stays on top
    // of the 2.4m base rather than sinking to y=1.2 inside it.
    edit(&mut g, "styleProp('Base',0,3.3,{scale:2})");
    let scaled = dial(&g);
    assert!((scaled["scale"].as_f64().unwrap() - 2.0).abs() < 1e-4);
    assert!((scaled["lift"].as_f64().unwrap() - 2.4).abs() < 1e-4);
    assert!(
        (scaled["position"][1].as_f64().unwrap() - 2.6).abs() < 1e-3,
        "{scaled}"
    );

    // Even after a previous retime left a nonzero slide duration on the spec,
    // rescaling the parent updates the mounted dial's live height immediately.
    edit(&mut g, "retime('Dial',{lift:3.0})");
    advance(&mut g, 0.5);
    assert!((dial(&g)["position"][1].as_f64().unwrap() - 3.2).abs() < 1e-3);
    edit(&mut g, "styleProp('Base',0,3.3,{scale:1})");
    let rescaled = dial(&g);
    assert!((rescaled["scale"].as_f64().unwrap() - 1.0).abs() < 1e-4);
    assert!((rescaled["lift"].as_f64().unwrap() - 1.5).abs() < 1e-4);
    assert!(
        (rescaled["position"][1].as_f64().unwrap() - 1.6).abs() < 1e-3,
        "{rescaled}"
    );

    // retime('Dial', {mount: false}) must detach instead of being overwritten by
    // mounts.finish(); moving or removing the old parent must leave Dial intact.
    edit(&mut g, "retime('Dial',{mount:false})");
    assert!(dial(&g)["mount"].is_null(), "{}", dial(&g));
    edit(
        &mut g,
        "moveProp('Base',0,3.3,2,3.3);removeProp('Base',2,3.3)",
    );
    let detached = dial(&g);
    assert!(detached["mount"].is_null());
    assert!((detached["position"][0].as_f64().unwrap() - 0.0).abs() < 1e-3);
    assert!((detached["position"][2].as_f64().unwrap() - 3.3).abs() < 1e-3);

    // Re-mounting via retime and preventing same-edit inferred mount both work.
    edit(
        &mut g,
        "undoRemoval();moveProp('Base',2,3.3,0,3.3);retime('Dial',{mount:nearestProp('Base',0,3.3)})",
    );
    assert!(dial(&g)["mount"].is_u64(), "{}", dial(&g));
    edit(
        &mut g,
        r#"
        const q=craft('Fresh',1.5,3.3,[box('wood',[0,.2,0],[.3,.4,.3])]);
        animate('Loose',[box('brass',[0,.6,0],[.2,.2,.2])],[q.x,0,q.z],{solid:false});
        retime('Loose',{mount:false})
    "#,
    );
    let loose = g
        .fleet
        .summary()
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["name"] == "Loose")
        .cloned()
        .unwrap();
    assert!(loose["mount"].is_null(), "{loose}");
}

#[test]
fn rider_can_work_the_deck_without_staring_at_the_floor() {
    let mut g = hall();
    edit(
        &mut g,
        r#"
        const p=craft('Lift',0,3.25,[box('metal',[0,.04,0],[1.65,.08,1.65])]);
        animate('Deck',[joint([box('wood',[0,.09,0],[1.5,.18,1.5])],{pivot:[0,0,0],slide:[0,1,0],solid:true})],[0,0,3.25],{mount:p,pose:0,solid:true});
        interact(p,{label:'Ride',state:0,onUse:"self.state^=1;servo('Deck',self.state)"});
    "#,
    );
    focus(&mut g, 0., 1.63, 1.);
    assert!(g.mechanism_label().is_none());
    g.camera.p = vec2(0., 3.25);
    g.feet = 0.18;
    focus(&mut g, 0., 1.63, 0.);
    assert_eq!(g.mechanism_label(), Some("Ride"));
    assert!(g.use_fixture());
    advance(&mut g, 1.4);
    assert!(g.feet > 1.1, "feet {} / {}", g.feet, g.speech);
    assert!(g.use_fixture());
    advance(&mut g, 1.4);
    assert!((g.feet - 0.18).abs() < 0.01);
    g.feet = 0.45;
    assert!(g.mechanism_label().is_none(), "jumped off");
}

#[test]
fn small_control_forgiveness_covers_near_miss_occlusion_motion_and_portals() {
    let mut g = hall();
    edit(
        &mut g,
        r#"const p=craft('Toy key',0,4.725,[box('brass',[0,.025,0],[.15,.05,.15])]);
        interact(p,{label:'Wind train',onUse:'self.state++',onHit:'self.state+=10'})"#,
    );
    let aim = |g: &mut Game, z: f32| {
        g.camera.p = vec2(0., z);
        g.camera.yaw = 0.;
        g.camera.pitch = -std::f32::consts::FRAC_PI_4;
        g.cut_camera();
    };
    aim(&mut g, 6.309);
    assert!(g.use_fixture() && state(&g) == 1);
    aim(&mut g, 6.217);
    assert!(
        g.sightline(2.65).prop(&g).is_none()
            && g.mechanism_label() == Some("Wind train")
            && g.use_fixture()
            && state(&g) == 2
    );
    edit(&mut g, "equip('pistol')");
    g.use_equipment();
    assert_eq!(state(&g), 2);
    aim(&mut g, 5.95);
    assert!(g.mechanism_label().is_none());
    g.camera.p = vec2(0., 6.95);
    focus(&mut g, 0., 0.025, 4.725);
    assert!(g.mechanism_label().is_none());
    aim(&mut g, 6.217);
    edit(&mut g, "create('wall',0,5.4)");
    assert!(g.mechanism_label().is_none());
    edit(&mut g, "removeProp('wall',0,5.4)");
    g.people[1].pos = vec2(0., 5.4);
    assert!(g.mechanism_label().is_none());
    g.people[1].pos = vec2(7., -2.2);
    edit(&mut g, "moveProp('Toy key',0,4.725,.45,4.725)");
    g.camera.p = vec2(0., 6.625);
    focus(&mut g, 0.35, 0.025, 4.725);
    assert!(g.sightline(2.65).prop(&g).is_none() && g.mechanism_label() == Some("Wind train"));
    g.people[1].pos = vec2(0., 4.725);
    assert!(g.talk_target() == Ok(1) && g.mechanism_label().is_none());
    g.people[1].pos = vec2(7., -2.2);
    edit(
        &mut g,
        r#"animate('Key',[box('brass',[0,.45,0],[.1,.12,.04])],[.45,0,4.725],{solid:false,mount:nearestProp('Toy key',.45,4.725)})"#,
    );
    g.camera.p = vec2(0., 6.217);
    focus(&mut g, 0.45, 0.55, 4.725);
    assert!(g.sightline(2.65).prop(&g).is_none() && g.mechanism_label() == Some("Wind train"));
    edit(
        &mut g,
        "animate('Gate',[box('metal',[0,.6,0],[1,1.2,.1])],[0,0,5.4],{solid:true,face:false})",
    );
    assert!(g.mechanism_label().is_none());
    let mut p = hall();
    p.camera.p = vec2(0., 6.217);
    edit(
        &mut p,
        r#"interact(craft('Hidden',0,4.725,[box('brass',[0,.025,0],[.15,.05,.15])]),{label:'Hidden',onUse:'self.state++'});
        interact(craft('Portal key',0,1.325,[box('brass',[0,.025,0],[.15,.05,.15])]),{label:'Portal key',onUse:'self.state++'});portal([0,5.4,0],[0,2,180])"#,
    );
    aim(&mut p, 6.217);
    assert!(
        p.sightline(2.65).prop(&p).is_none()
            && p.mechanism_label() == Some("Portal key")
            && p.use_fixture()
    );
    edit(&mut p, "removeProp('Portal key',0,1.325)");
    assert!(p.mechanism_label().is_none());
}

#[test]
fn a_mounted_handle_can_be_smaller_than_its_cabinet() {
    let mut g = hall();
    edit(
        &mut g,
        r#"const p=craft('Cabinet',0,4.725,[box('wood',[0,.16,0],[1.08,.32,.45])]);
        interact(p,{label:'Open cabinet',onUse:'self.state++'});
        animate('Knob',[box('brass',[0,.45,0],[.1,.12,.04])],[0,0,4.725],{solid:false,mount:p})"#,
    );
    g.camera.p = vec2(0., 6.217);
    focus(&mut g, 0., 0.55, 4.725);
    assert!(g.sightline(2.65).prop(&g).is_none());
    assert_eq!(g.mechanism_label(), Some("Open cabinet"));
    assert!(g.use_fixture());
    assert_eq!(state(&g), 1);
}
