use super::*;
use crate::navigation::{mesh_builds, reset_mesh_builds};

fn fresh_game() -> Game {
    let mut g = Game::new(613998).unwrap();
    g.start();
    g
}

fn assert_nav_matches_world(g: &Game) {
    let fresh = g.world.routes(&g.hotel).unwrap();
    g.nav.assert_equivalent(&fresh);
}

#[test]
fn simple_recolor_skips_mesh_rebuild_while_geometry_edit_builds_once() {
    let mut g = fresh_game();
    g.rule("gather('Mira','garden')", 0).unwrap();
    g.tick();
    assert!(!g.people[0].route.is_empty());
    g.people[0].route.push(vec2(0.123, -0.456));
    let before_route = g.people[0].route.clone();
    let before_next_heat = g.next_heat_route;

    reset_mesh_builds();
    let rev = g.hotel.revision;
    g.rule("styleProp('piano',-3,-5,{color:0x2b4c6f})", 0)
        .unwrap();
    assert_eq!(mesh_builds(), 0, "prop recolor should reuse existing mesh");
    assert_ne!(g.hotel.revision, rev);
    assert_eq!(
        g.people[0].route, before_route,
        "no-op reuse should not reroute walkers"
    );
    assert_eq!(
        g.next_heat_route, before_next_heat,
        "no-op reuse should not shift next_heat_route"
    );
    assert_nav_matches_world(&g);

    reset_mesh_builds();
    g.quick_effect("undo").unwrap().unwrap();
    assert_eq!(
        mesh_builds(),
        0,
        "undoing prop recolor should reuse existing mesh"
    );
    assert_eq!(g.people[0].route, before_route);
    assert_eq!(g.next_heat_route, before_next_heat);
    assert_nav_matches_world(&g);

    reset_mesh_builds();
    g.quick_effect("redo").unwrap().unwrap();
    assert_eq!(
        mesh_builds(),
        0,
        "redoing prop recolor should reuse existing mesh"
    );
    assert_eq!(g.people[0].route, before_route);
    assert_nav_matches_world(&g);

    reset_mesh_builds();
    g.rule("alter('wall.1',{color:0x34495e})", 0).unwrap();
    assert_eq!(
        mesh_builds(),
        0,
        "fixture finish edit should reuse existing mesh"
    );
    assert_eq!(g.people[0].route, before_route);
    assert_nav_matches_world(&g);

    reset_mesh_builds();
    g.quick_effect("undo").unwrap().unwrap();
    assert_eq!(
        mesh_builds(),
        0,
        "undoing fixture finish edit should reuse existing mesh"
    );
    assert_nav_matches_world(&g);

    // A rejected rule with unchanged static geometry should build 0 times.
    reset_mesh_builds();
    assert!(
        g.rule("styleProp('piano',-3,-5,{color:0x7c3b2a}); holdTrain()", 0)
            .is_err()
    );
    assert_eq!(
        mesh_builds(),
        0,
        "rejected recolor rule should not build Routes"
    );
    assert_nav_matches_world(&g);

    reset_mesh_builds();
    g.rule("create('table',15,0)", 0).unwrap();
    assert_eq!(
        mesh_builds(),
        1,
        "geometry addition should install candidate Routes without replanning twice"
    );
    assert_ne!(
        g.people[0].route, before_route,
        "real nav change should replan active walker routes"
    );
    assert_nav_matches_world(&g);

    reset_mesh_builds();
    g.quick_effect("undo").unwrap().unwrap();
    assert_eq!(
        mesh_builds(),
        1,
        "undoing geometry addition should build Routes once"
    );
    assert_nav_matches_world(&g);

    reset_mesh_builds();
    g.quick_effect("redo").unwrap().unwrap();
    assert_eq!(
        mesh_builds(),
        1,
        "redoing geometry addition should build Routes once"
    );
    assert_nav_matches_world(&g);

    // A rejected geometry edit on the player builds only the candidate once.
    let p = g.camera.p;
    reset_mesh_builds();
    assert!(
        g.rule(&format!("create('wall',{},{})", p.x, p.y), 0)
            .is_err()
    );
    assert_eq!(
        mesh_builds(),
        1,
        "rejected geometry edit should build candidate Routes once"
    );
    assert_nav_matches_world(&g);

    // Procedural craft placement + undo also builds once each.
    let craft = r#"buildHere("Plinth",[box("stone",[0,0.4,0],[0.8,0.8,0.8])])"#;
    reset_mesh_builds();
    g.rule(craft, 0).unwrap();
    assert_eq!(
        mesh_builds(),
        1,
        "procedural craft placement should build Routes once"
    );
    assert_nav_matches_world(&g);

    reset_mesh_builds();
    g.quick_effect("undo").unwrap().unwrap();
    assert_eq!(
        mesh_builds(),
        1,
        "undoing procedural craft placement should build Routes once"
    );
    assert_nav_matches_world(&g);
}

#[test]
fn portals_build_once_and_reject_stale_orientation_reuse() {
    let mut g = fresh_game();

    reset_mesh_builds();
    g.rule("portal([0,2,0],[0,7.8,180])", 0).unwrap();
    assert_eq!(mesh_builds(), 1, "portal creation should build Routes once");
    assert_nav_matches_world(&g);

    // Recoloring a prop while portals are active must keep portal links and gates intact.
    reset_mesh_builds();
    g.rule("styleProp('piano',-3,-5,{color:0x7c3b2a})", 0)
        .unwrap();
    assert_eq!(
        mesh_builds(),
        0,
        "recolor with active portals should reuse matching linked Routes"
    );
    assert_nav_matches_world(&g);

    // Rotating a portal by 180 degrees keeps identical post solids, so pair
    // comparison must detect the orientation change and rebuild once.
    reset_mesh_builds();
    g.rule("clearPortals(); portal([0,2,180],[0,7.8,0])", 0)
        .unwrap();
    assert_eq!(
        mesh_builds(),
        1,
        "portal orientation flip must not reuse stale portal Routes"
    );
    assert_nav_matches_world(&g);

    reset_mesh_builds();
    g.quick_effect("undo").unwrap().unwrap();
    assert_eq!(
        mesh_builds(),
        1,
        "undoing portal orientation flip should rebuild once"
    );
    assert_nav_matches_world(&g);

    // Invalid portal pair fails portal::validate before building Routes.
    reset_mesh_builds();
    assert!(
        g.rule("clearPortals(); portal([0,2,0],[0,2,0])", 0)
            .is_err()
    );
    assert_eq!(
        mesh_builds(),
        0,
        "portal validation rejection should not build Routes"
    );
    assert_nav_matches_world(&g);

    // Blocking an active portal approach rejects after 1 candidate build.
    reset_mesh_builds();
    assert!(g.rule("create('wall',0,2)", 0).is_err());
    assert_eq!(
        mesh_builds(),
        1,
        "rejected wall blocking portal approach should build once"
    );
    assert_nav_matches_world(&g);

    reset_mesh_builds();
    g.rule("clearPortals()", 0).unwrap();
    assert_eq!(mesh_builds(), 1, "clearing portals should build once");
    assert_nav_matches_world(&g);

    reset_mesh_builds();
    g.quick_effect("undo").unwrap().unwrap();
    assert_eq!(
        mesh_builds(),
        1,
        "undoing clearPortals should rebuild linked portal Routes once"
    );
    assert_nav_matches_world(&g);
}

#[test]
fn fire_active_reuses_unchanged_danger_and_rebuilds_when_danger_changes() {
    let mut g = fresh_game();
    g.rule("ignite(0,0,0)", 0).unwrap();
    assert!(g.mood.fire);
    assert!(g.nav.has_danger());
    assert_nav_matches_world(&g);

    // Pure recolor + undo during unchanged active fire reuse live danger Routes.
    let before_next_heat = g.next_heat_route;
    reset_mesh_builds();
    g.rule("styleProp('piano',-3,-5,{color:0x2b4c6f})", 0)
        .unwrap();
    assert_eq!(
        mesh_builds(),
        0,
        "pure recolor during unchanged active fire should reuse live Routes"
    );
    assert_eq!(
        g.next_heat_route, before_next_heat,
        "no-op reuse during fire should not postpone next_heat_route"
    );
    assert!(g.nav.has_danger());
    assert_nav_matches_world(&g);

    reset_mesh_builds();
    g.quick_effect("undo").unwrap().unwrap();
    assert_eq!(
        mesh_builds(),
        0,
        "undoing pure recolor during unchanged active fire should reuse Routes"
    );
    assert!(g.nav.has_danger());
    assert_nav_matches_world(&g);

    // Geometry edit + undo during unchanged active fire build live danger Routes once.
    reset_mesh_builds();
    g.rule("create('table',15,0)", 0).unwrap();
    assert_eq!(
        mesh_builds(),
        1,
        "geometry edit during unchanged active fire should build once"
    );
    assert!(g.nav.has_danger());
    assert_nav_matches_world(&g);

    reset_mesh_builds();
    g.quick_effect("undo").unwrap().unwrap();
    assert_eq!(
        mesh_builds(),
        1,
        "undoing geometry edit during unchanged active fire should build once"
    );
    assert!(g.nav.has_danger());
    assert_nav_matches_world(&g);

    // Rejected geometry edit during active fire builds only the candidate once.
    let p = g.camera.p;
    reset_mesh_builds();
    assert!(
        g.rule(&format!("create('wall',{},{})", p.x, p.y), 0)
            .is_err()
    );
    assert_eq!(
        mesh_builds(),
        1,
        "rejected edit during active fire should build candidate once"
    );
    assert!(g.nav.has_danger());
    assert_nav_matches_world(&g);

    // Dynamic danger expansion while has_danger is already true must rebuild once.
    g.rule("create('rug',15,3)", 0).unwrap();
    assert!(g.light_surface(vec3(15., 0.026, 3.), None));
    assert!(g.nav.has_danger());
    assert!(!g.nav.matches_danger(&g.world.fire.hot));
    reset_mesh_builds();
    g.rule("styleProp('piano',-3,-5,{color:0x3b6f4c})", 0)
        .unwrap();
    assert_eq!(
        mesh_builds(),
        1,
        "recolor after fire danger expands should rebuild once"
    );
    assert!(g.nav.has_danger());
    assert_nav_matches_world(&g);

    // Even if fire starts in world.fire without a prior replan, routes_match
    // must detect the danger mismatch after world.apply and rebuild once.
    g.rule("extinguish()", 0).unwrap();
    assert!(!g.nav.has_danger());
    assert!(g.world.fire.hot.is_empty());
    assert!(g.light_surface(vec3(0., 0.026, 0.), None));
    assert!(!g.world.fire.hot.is_empty());
    assert!(!g.nav.has_danger());
    reset_mesh_builds();
    g.rule("styleProp('piano',-3,-5,{color:0x7c3b2a})", 0)
        .unwrap();
    assert_eq!(
        mesh_builds(),
        1,
        "recolor after unreplanned ignition should rebuild once"
    );
    assert!(g.nav.has_danger());
    assert_nav_matches_world(&g);

    // Removing the only burning fabric prop clears world.fire.hot inside world.apply.
    g.rule("extinguish()", 0).unwrap();
    g.rule("ignite(15,3,0)", 0).unwrap();
    assert!(g.nav.has_danger());
    reset_mesh_builds();
    g.rule("removeProp('rug',15,3)", 0).unwrap();
    assert_eq!(
        mesh_builds(),
        1,
        "removing the only burning rug should skip candidate build and rebuild fire-free live Routes once"
    );
    assert!(!g.nav.has_danger());
    assert_nav_matches_world(&g);

    // Static validation must not falsely reject a distant geometry edit when
    // unreplanned fire sits under a guest, while still blocking a wall on them.
    let mut g2 = fresh_game();
    let mira = g2.people[0].pos;
    assert!(g2.nav.clear(mira));
    assert!(g2.light_surface(vec3(mira.x, 0.026, mira.y), None));
    assert!(!g2.nav.has_danger());
    reset_mesh_builds();
    g2.rule("create('table',15,0)", 0).unwrap();
    assert_eq!(
        mesh_builds(),
        1,
        "distant geometry edit with unreplanned fire under guest should pass static validation and build once"
    );
    assert!(g2.nav.has_danger());
    assert!(!g2.nav.clear(mira));
    assert_nav_matches_world(&g2);

    reset_mesh_builds();
    assert!(
        g2.rule(&format!("create('wall',{},{})", mira.x, mira.y), 0)
            .is_err()
    );
    assert_eq!(mesh_builds(), 1);
    assert_nav_matches_world(&g2);
}

#[test]
fn a_spreading_fire_and_moving_objects_share_one_geometry_rebuild() {
    let mut g = fresh_game();
    g.rule(
        r#"animate('Rotor', [joint(box('metal',[0,1,0],[.1,.62,.05]),
        {pivot:[0,1,0],axis:[0,0,1],spin:90})],[0,0,2.4],{ground:false,face:false})"#,
        0,
    )
    .unwrap();
    assert!(g.fleet.active());
    g.rule("ignite(0,0,0)", 0).unwrap();
    // Start a second real patch on the runner between replans. Editing
    // the room rebinds the fabric and regenerates its hot-cell list.
    assert!(g.light_surface(vec3(0., 0.026, 4.), None));
    assert!(!g.nav.matches_danger(&g.world.fire.hot));
    reset_mesh_builds();
    g.rule("create('table',15,0)", 0).unwrap();
    assert_eq!(mesh_builds(), 1);
    assert_nav_matches_world(&g);
}

#[test]
fn stands_repairs_and_dynamic_chair_patches_stay_synchronized() {
    let mut g = fresh_game();

    // Tip a candelabra, then verify subsequent edits match live upright stands.
    g.rule("fallCandle()", 0).unwrap();
    assert!(g.world.stands.iter().any(|s| !s.upright));
    assert_nav_matches_world(&g);

    reset_mesh_builds();
    g.rule("styleProp('piano',-3,-5,{color:0x2b4c6f})", 0)
        .unwrap();
    assert_eq!(mesh_builds(), 0);
    assert_nav_matches_world(&g);

    reset_mesh_builds();
    g.rule("create('table',15,0)", 0).unwrap();
    assert_eq!(mesh_builds(), 1);
    assert_nav_matches_world(&g);

    g.rule("restoreCandles()", 0).unwrap();
    assert_nav_matches_world(&g);

    // Wall fracture + undo repair.
    reset_mesh_builds();
    g.rule("fracture({x:6.4,y:1.2,z:-8},1.65)", 0).unwrap();
    assert_eq!(mesh_builds(), 1);
    assert!(g.nav.player(vec2(6.4, -8.), 0.));
    assert_nav_matches_world(&g);

    reset_mesh_builds();
    g.quick_effect("undo").unwrap().unwrap();
    assert_eq!(mesh_builds(), 1);
    assert!(!g.nav.player(vec2(6.4, -8.), 0.));
    assert_nav_matches_world(&g);

    // Garage carve + restoreWall repair.
    reset_mesh_builds();
    g.rule("carve()", 0).unwrap();
    assert_eq!(mesh_builds(), 1);
    assert!(g.nav.player(vec2(0., 9.), 0.));
    assert_nav_matches_world(&g);

    reset_mesh_builds();
    g.rule("restoreWall()", 0).unwrap();
    assert_eq!(mesh_builds(), 1);
    assert!(!g.nav.player(vec2(0., 9.), 0.));
    assert_nav_matches_world(&g);

    // Dynamic chair scatter mid-fall + concurrent edit + restoreFixture repair.
    g.rule("blast({x:7.68,y:1.06,z:-4.85},2.2,1)", 0).unwrap();
    g.tick();
    g.tick();
    assert!(
        g.hotel
            .fixtures
            .get("chair.19")
            .unwrap()
            .patch
            .fall
            .is_some()
    );
    g.rule("styleProp('piano',-3,-5,{color:0x7c3b2a})", 0)
        .unwrap();
    assert_nav_matches_world(&g);
    g.rule("restoreFixture('chair')", 0).unwrap();
    assert!(
        g.hotel
            .fixtures
            .get("chair.19")
            .unwrap()
            .patch
            .fall
            .is_none()
    );
    assert_nav_matches_world(&g);
}

#[test]
fn recolor_and_geometry_edits_preserve_hooks_and_replanning() {
    let mut g = fresh_game();
    g.rule(
        r#"const p = craft("Switch", 15, 0, [box("wood",[0,.55,0],[.22,1.1,.23])]); interact(p, {label:'Flip lights', onUse:"w.dark = !w.dark"});"#,
        0,
    )
    .unwrap();
    assert!(g.mood.props.last().unwrap().mechanism.is_some());

    reset_mesh_builds();
    g.rule("styleProp('Switch',15,0,{color:0x336699})", 0)
        .unwrap();
    assert_eq!(mesh_builds(), 0);
    assert!(g.mood.props.last().unwrap().mechanism.is_some());
    assert_nav_matches_world(&g);

    reset_mesh_builds();
    g.rule("create('table',15,4)", 0).unwrap();
    assert_eq!(mesh_builds(), 1);
    assert!(
        g.mood
            .props
            .iter()
            .any(|p| p.name() == "Switch" && p.mechanism.is_some())
    );
    assert_nav_matches_world(&g);
}

#[test]
fn smoky_room_phrases_adjust_indoor_haze_and_confirm_clearly() {
    let mut g = fresh_game();
    assert!((g.mood.environment.sky.haze - 1.0).abs() < 1e-4);

    let reply = g
        .quick_effect("make the room smokey")
        .expect("smokey quick effect")
        .expect("smokey rule succeeds");
    assert!(
        g.mood.environment.sky.haze >= 3.0,
        "haze={}",
        g.mood.environment.sky.haze
    );
    assert!(reply.contains("room"), "reply={reply}");

    let clear = g
        .quick_effect("clear the smoke")
        .expect("clear smoke quick effect")
        .expect("clear smoke succeeds");
    assert!((g.mood.environment.sky.haze - 1.0).abs() < 1e-4);
    assert!(clear.contains("clears"), "reply={clear}");

    let reply2 = g
        .quick_effect("fill the room with smoke")
        .expect("fill room with smoke quick effect")
        .expect("fill room with smoke succeeds");
    assert!(g.mood.environment.sky.haze >= 3.0);
    assert!(
        reply2.contains("smoke") || reply2.contains("Smoke"),
        "reply={reply2}"
    );
}
