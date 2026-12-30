use super::*;

const HOTEL: u32 = 613998;
const FIELD: &str = "landscape({relief:0,river:0,town:0,forest:0,rocks:0,water:-10});";

#[test]
fn requested_bridges_need_two_landings_and_a_clear_span() {
    let mut g = scene(HOTEL);
    let original = g.mood.clone();
    for bad in [
        "landscape({bridges:'stone',river:1})",
        "landscape({crossings:[{x:-5,style:'garden'}],river:0})",
        "landscape({crossings:[{x:-4,style:'stone'},{x:-3,style:'garden'}]})",
    ] {
        let err = g.rule(&format!("w.dark=true;{bad}"), 0).unwrap_err();
        assert!(
            err.to_string().contains("bridge") || err.to_string().contains("crossing"),
            "{err}"
        );
        assert!(g.mood == original);
    }
    edit(
        &mut g,
        "landscape({town:0,river:5,crossings:[{x:-5,style:'garden'},{x:44,style:'stone'}]})",
    );
    edit(&mut g, "outside('bridge.1',{hidden:true})");
    edit(&mut g, "outside('bridge.1',{hidden:false})");
    // An independent weather change can submerge earlier work.
    edit(&mut g, "landscape({water:5})");
    edit(&mut g, "landscape({water:0});roam('bridge')");
    assert!(g.excursion.is_some());
}

#[test]
fn walk_off_the_bridge_and_return_to_the_same_body() {
    let mut g = scene(HOTEL);
    let body = g.camera;
    edit(&mut g, "roam('bridge')");
    let start = g.viewpoint();
    let forward = -heading(start.yaw);
    g.input.right = 1.;
    advance(&mut g, 1.);
    assert!((1.1..1.44).contains(&g.viewpoint().p.distance(start.p)));
    g.input.right = -1.;
    advance(&mut g, 0.52);
    g.input.right = 0.;
    g.input.forward = 1.;
    g.input.sprint = true;
    advance(&mut g, 3.85);
    let distance = (g.viewpoint().p - start.p).dot(forward);
    assert!(distance > 19.2, "only walked {distance}");
    assert!(!g.excursion.as_ref().unwrap().wet());
    assert!(g.time() > 5. && g.focus().is_none());
    assert_eq!(g.camera.p, body.p);
    assert!(g.return_inside());
    assert_eq!(g.input.forward, 0.);
    assert_eq!(g.viewpoint().p, body.p);
    assert_eq!(g.viewpoint().yaw, body.yaw);
}

#[test]
fn walkers_and_swimmers_can_cross_under_the_arch() {
    for style in ["stone", "garden"] {
        let mut g = scene(HOTEL);
        edit(
            &mut g,
            &format!("landscape({{bridges:'{style}'}});roam('bridge.2')"),
        );
        let map = g.excursion.as_ref().unwrap().surface.clone();
        let center = map.span(2, 0.).unwrap().center;
        let sea = map.terrain(center).unwrap().1.unwrap();
        for (sign, walk) in [(1., true), (-1., false)] {
            let start = center - Vec2::X * sign * 3.;
            edit(&mut g, &format!("roam({},{},{walk})", start.x, start.y));
            g.excursion.as_mut().unwrap().camera.yaw = 0.;
            g.input.right = sign;
            for _ in 0..300 {
                g.tick();
                let view = g.viewpoint();
                assert!(view.eye < sea + 1.7, "snapped onto {style} at {:?}", view.p);
                if (view.p.x - center.x) * sign > 2.5 {
                    break;
                }
            }
            let end = g.viewpoint().p;
            assert!(
                (end.x - center.x) * sign > 2.5,
                "{style} walk={walk} stuck at {end:?}"
            );
            assert_eq!(g.excursion.as_ref().unwrap().wet(), !walk);
        }
    }
}

#[test]
fn jumping_under_a_bridge_hits_its_soffit() {
    let mut g = scene(HOTEL);
    edit(&mut g, "roam('bridge.2')");
    let map = g.excursion.as_ref().unwrap().surface.clone();
    let p = map.span(2, 0.).unwrap().center;
    let sea = map.terrain(p).unwrap().1.unwrap();
    edit(&mut g, &format!("w.gravity=0;roam({},{},true)", p.x, p.y));
    assert_eq!(g.viewpoint().eye, sea + 1.63);
    let headroom = map.support(p, 0., true, None).unwrap().ceiling - sea - 1.78;
    assert!((0.5..0.7).contains(&headroom));
    g.jump();
    let mut peak = 0f32;
    for _ in 0..40 {
        g.tick();
        peak = peak.max(g.excursion.as_ref().unwrap().feet);
    }
    assert!((peak - headroom).abs() < 0.001);
    assert_eq!(g.viewpoint().eye, sea + 1.63);
}

#[test]
fn jumping_free_and_landing_on_a_floating_deck() {
    let mut g = scene(HOTEL);
    edit(&mut g, "outside('bridge.2',{lift:8});roam('bridge.2')");
    let start = g.viewpoint();
    g.jump();
    advance(&mut g, 0.17);
    let air = g.viewpoint();
    assert!(air.eye > start.eye + 0.3);
    edit(&mut g, "outside('bridge.2',{lift:20})");
    assert!((g.viewpoint().eye - air.eye).abs() < 0.001);
    edit(&mut g, "outside('bridge.2',{lift:6})");
    advance(&mut g, 1.45);
    assert_eq!(g.viewpoint().p, start.p);
    assert!((g.viewpoint().eye - (start.eye - 2.)).abs() < 0.001);
    assert_eq!(g.excursion.as_ref().unwrap().feet, 0.);
}

#[test]
fn removing_the_upper_span_leaves_a_fall_to_the_lower_one() {
    let mut g = scene(HOTEL);
    edit(&mut g, "outside('bridge.2',{lift:16});roam('bridge.2')");
    let start = g.viewpoint();
    let map = &g.excursion.as_ref().unwrap().surface;
    let shift = start.p - map.span(1, 0.).unwrap().center;
    edit(
        &mut g,
        &format!(
            "outside('bridge.1',{{lift:5,dx:{},dz:{}}})",
            shift.x, shift.y
        ),
    );
    let map = &g.excursion.as_ref().unwrap().surface;
    let lower = map.support(start.p, 0., false, Some(1)).unwrap();
    assert_eq!(lower.bridge, Some(1));
    edit(&mut g, "outside('bridge.2',{hidden:true})");
    assert!((g.viewpoint().eye - start.eye).abs() < 0.001);
    advance(&mut g, 2.);
    assert!((g.viewpoint().eye - lower.floor - 1.63).abs() < 0.001);
}

#[test]
fn a_raised_bridge_carries_the_walker_but_the_underpass_stays_open() {
    let mut g = scene(HOTEL);
    edit(&mut g, "outside('bridge',{lift:15});roam('bridge')");
    let top = g.viewpoint();
    assert!(top.eye > 4., "landed under the bridge: {}", top.eye);
    let map = crate::environment::survey(
        g.hotel.seed,
        g.hotel.footprint_site(),
        &g.mood.environment.landscape,
    )
    .unwrap();
    let below = map.ground(top.p, 0., false).unwrap();
    assert!(below.floor < -9. && below.ceiling > 0.);
    let bridge = map
        .parcels
        .iter()
        .find(|p| p.kind == "bridge" && p.base.x.abs() < 8.)
        .unwrap();
    let radius = top.p.distance(bridge.base);
    edit(&mut g, "outside('bridge',{bob:4,spin:31})");
    advance(&mut g, 1.7);
    let ride = g.viewpoint();
    assert!(ride.p.distance(top.p) > 5.);
    assert!((ride.p.distance(bridge.base) - radius).abs() < 0.02);
    assert!(ride.eye >= top.eye - 0.01);
    edit(&mut g, "outside('bridge',{hidden:true})");
    advance(&mut g, 2.6);
    assert!(g.viewpoint().eye < -8.);
}

#[test]
fn a_colour_edit_mid_jump_preserves_height_and_zero_gravity_recovers() {
    let mut g = scene(HOTEL);
    edit(&mut g, &format!("{FIELD}w.gravity=0;roam(0,-50)"));
    g.jump();
    advance(&mut g, 0.35);
    let height = g.excursion.as_ref().unwrap().feet;
    assert!(height > 1.);
    edit(&mut g, "landscape({ground:0xee9000})");
    assert_eq!(height, g.excursion.as_ref().unwrap().feet);
    advance(&mut g, 13.);
    assert_eq!(g.excursion.as_ref().unwrap().feet, 0.);
    g.jump();
    advance(&mut g, 0.1);
    assert!(g.excursion.as_ref().unwrap().feet > 0.);
}

#[test]
fn walk_on_a_flooded_level_without_rounding_onto_dry_ground() {
    let mut g = scene(HOTEL);
    edit(
        &mut g,
        &format!("{FIELD}landscape({{water:36}});mapField('rise',()=>5);roam('water')"),
    );
    assert!((g.viewpoint().eye - 1.36).abs() < 0.001);
    assert!(!g.excursion.as_ref().unwrap().wet());
    edit(&mut g, "roam(0,-50)");
    assert!(g.excursion.as_ref().unwrap().wet());
    let view = g.view().freeze();
    assert_eq!(view.wakes[0][3], 1.);
    g.input.forward = 1.;
    advance(&mut g, 1.2);
    let wakes = g.view().wakes;
    assert!(wakes[0][2] > wakes[1][2] && wakes[1][2] > 0.);
    assert!((wakes[0][1] - view.wakes[0][1]).abs() > 1.);
    g.input.forward = 0.;
    g.jump();
    advance(&mut g, 0.85);
    assert!(g.view().wakes[0][3] > 1.);
    g.return_inside();
    assert_eq!(g.view().wakes, [[0.; 4]; 6]);
    assert_eq!(view.wakes[0][1], -50.);
}

#[test]
fn closing_a_solid_around_a_walker_finds_space_but_a_hollow_gate_stays_open() {
    let mut g = scene(HOTEL);
    let p = vec2(0., -50.);
    edit(&mut g, &format!("{FIELD}roam(0,-50)"));
    let block = "landmark('Block',0,-50,1,[box('stone',[0,1.5,0],[3,3,3],0)])";
    edit(&mut g, block);
    assert!(g.viewpoint().p.distance(p) > 1.69);
    edit(
        &mut g,
        "clearLandmarks();landmark('Hoop',0,-50,1,[hoop('gold',[0,0,0],2.,.045,[90,0,0])]);roam(0,-50)",
    );
    assert_eq!(g.viewpoint().p, p); // exactly within the opening
    g.input.forward = 1.;
    advance(&mut g, 0.42);
    assert!(g.viewpoint().p.distance(p) > 0.6);
}

#[test]
fn look_at_the_copy_you_can_reach() {
    let mut g = scene(HOTEL);
    edit(
        &mut g,
        &format!(
            "{FIELD}landmark('Iris',102,0,1,[box('gold',[0,1,0],[1,2,1])]);echoLandmark('Iris',-40,0,1);roam('Iris')"
        ),
    );
    let eye = g.viewpoint();
    let dir = (vec2(-40., 0.) - eye.p).normalize();
    assert!(
        (-heading(eye.yaw)).dot(dir) > 0.997,
        "aimed in the wrong direction"
    );
}

#[test]
fn an_impossible_trip_leaves_the_whole_compound_request_untouched() {
    let mut g = scene(HOTEL);
    let original = g.mood.clone();
    for rule in [
        "w.dark=true;roam('frobnitz')",
        "landscape({town:0});roam('bridge')",
        "w.gravity=0;roam(0,0)",
        "sky({moon:0});roam('bridge');roam('street')",
    ] {
        assert!(g.rule(rule, 0).is_err(), "{rule}");
        assert_eq!(g.mood, original);
        assert!(g.excursion.is_none());
    }
}

#[test]
fn aim_stops_at_the_foundation_and_at_a_nearer_exterior_object() {
    let mut g = scene(HOTEL);
    let brief = |g: &Game| serde_json::from_str::<serde_json::Value>(&g.world_brief()).unwrap();
    edit(
        &mut g,
        &format!("{FIELD}landmark('Far',0,42,2,[box('stone',[0,1,0],[1,2,1])]);roam(0,-40)"),
    );
    let c = &mut g.excursion.as_mut().unwrap().camera;
    c.yaw = std::f32::consts::PI;
    c.pitch = 0.;
    let b = brief(&g);
    assert!(b["aimedLandmark"].is_null(), "pointed through the hotel");
    assert_eq!(b["view"]["blockedBySet"], true);
    edit(
        &mut g,
        "landmark('Near',0,-30,2,[box('stone',[0,1,0],[1,2,1])])",
    );
    let b = brief(&g);
    assert_eq!(b["aimedLandmark"]["name"], "Near");
    assert!(b["aimedFixture"].is_null());
    assert_eq!(b["view"]["blockedBySet"], false);
    edit(&mut g, "sculpt(0,-35,3,9)");
    let b = brief(&g);
    assert!(b["aimedLandmark"].is_null());
    assert!(b["view"]["terrainHitXYZ"][2].as_f64().unwrap() < -34.);
}

#[test]
fn picking_a_folded_slope_stops_before_the_hidden_landmark() {
    let mut g = scene(HOTEL);
    edit(
        &mut g,
        &format!(
            "{FIELD}landmark('Near',0,-29,2,[box('stone',[0,1.5,0],[3,3,3])]);roam(0,-41);fold({{seconds:1}})"
        ),
    );
    advance(&mut g, 1.2);
    let c = &mut g.excursion.as_mut().unwrap().camera;
    c.yaw = std::f32::consts::PI;
    c.pitch = 0.;
    let b: serde_json::Value = serde_json::from_str(&g.world_brief()).unwrap();
    assert!(b["aimedLandmark"].is_null());
    assert!(b["view"]["terrainHitXYZ"][2].as_f64().unwrap() < -32.);
}

#[test]
fn travel_phrases_and_queued_returns_use_the_active_visit() {
    let mut g = scene(HOTEL);
    for order in [
        "Take me to the bridge",
        "Put me on the street",
        "let me walk on water",
    ] {
        g.quick_effect(order).unwrap().unwrap();
        assert!(g.excursion.is_some());
        assert!(g.quick_effect("make a fountain here").is_none());
        g.quick_effect("bring me back inside").unwrap().unwrap();
        assert!(g.excursion.is_none());
    }
    assert!(
        g.quick_effect("take me outside and make everything dance")
            .is_none()
    );
    g.queue_request("in 1 second take me outside", true)
        .unwrap()
        .unwrap();
    advance(&mut g, 1.3);
    assert!(g.excursion.is_some());
    edit(&mut g, "inSeconds(1,'returnInside()')");
    advance(&mut g, 1.3);
    assert!(g.excursion.is_none());
}

#[test]
fn mountain_edits_queue_and_undo_on_the_same_terrain() {
    let mut g = scene(HOTEL);
    let original = g.mood.environment.landscape.clone();
    g.quick_effect("Raise mountains").unwrap().unwrap();
    assert!(g.mood.environment.landscape.relief > original.relief);
    edit(
        &mut g,
        "mountains({spacing:86, bearing:37, seed:90, offset:[8,-3]});ridge('High pass',[[-60,-60],[0,-72],[54,-64]],24,18,25)",
    );
    let sculpted = g.mood.environment.landscape.clone();
    let h = &sculpted.highlands;
    assert_eq!(h.seed, Some(90));
    assert_eq!(h.offset, [8., -3.]);
    assert_eq!(h.ranges.len(), 1);
    assert_eq!(sculpted.seed, original.seed);
    assert_eq!(sculpted.town, original.town);
    assert!(g.rule("moveRidge('High pass',320,0)", 0).is_err());
    assert!(g.rule("mountains({spacing:2})", 0).is_err());
    assert_eq!(g.mood.environment.landscape, sculpted);
    edit(&mut g, "inSeconds(1,\"moveRidge('High pass',5,2)\")");
    advance(&mut g, 0.9);
    assert_eq!(g.mood.environment.landscape, sculpted);
    advance(&mut g, 0.2);
    assert_eq!(
        g.mood.environment.landscape.highlands.ranges[0].path[1],
        [5., -70.]
    );
    g.replay_edit(false, true).unwrap();
    assert_eq!(g.mood.environment.landscape, sculpted);
    edit(&mut g, "removeRidge('High pass')");
    assert!(g.mood.environment.landscape.highlands.ranges.is_empty());
    g.quick_effect("Flatten hills").unwrap().unwrap();
    assert_eq!(g.mood.environment.landscape.relief, 0.);
}

#[test]
fn a_trip_to_the_mountains_unfolds_a_previous_city() {
    let mut g = scene(HOTEL);
    g.quick_effect("Fold the city over the river and take me there")
        .unwrap()
        .unwrap();
    advance(&mut g, 6.5);
    assert!(g.return_inside());
    g.quick_effect("Take me to the mountains").unwrap().unwrap();
    advance(&mut g, 0.5);
    assert!(g.excursion.is_some());
    assert!(g.mood.environment.fold.is_none_or(|fold| fold.angle == 0.));
    assert!(g.return_inside());
}
