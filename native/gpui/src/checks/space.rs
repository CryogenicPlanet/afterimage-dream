use super::*;
use glam::{Vec3, vec3};

const STILL: u32 = 613998;
#[test]
fn point_into_the_returning_district() {
    let mut g = scene(STILL);
    edit(
        &mut g,
        "fold({seconds:0});landscape({town:0,forest:0,rocks:0,relief:0,river:0});landmark('signal',0,-87,2,[oval('gold',[0,1,0],[1,1,1])])",
    );
    let center = Vec3::from_array({
        let world = crate::environment::survey(
            g.hotel.seed,
            g.hotel.footprint_site(),
            &g.mood.environment.landscape,
        )
        .unwrap();
        world.assemblies[0].anchors[0]
            .transform
            .transform_point3(Vec3::Y)
            .to_array()
    });
    g.camera.p = vec2(0., -16.);
    g.camera.eye = 2.35;
    let direction = (g.bend().point(center) - xz(g.camera.p, g.camera.eye)).normalize();
    g.camera.yaw = (-direction.x).atan2(-direction.z);
    g.camera.pitch = direction.y.asin();
    let brief: serde_json::Value = serde_json::from_str(&g.world_brief()).unwrap();
    assert_eq!(
        brief["aimedLandmark"]["name"], "signal",
        "{} {center} {direction}",
        brief["view"]
    );
    edit(&mut g, "eraseLandmark('signal')");
    let brief: serde_json::Value = serde_json::from_str(&g.world_brief()).unwrap();
    let z = brief["view"]["terrainHitXYZ"][2].as_f64().unwrap();
    assert!((z + 87.).abs() < 5., "{z}");
}

#[test]
fn curve_has_no_cut_at_interrupt_or_undo() {
    let mut g = scene(STILL);
    let p = vec3(17., 0., -85.);
    edit(&mut g, "fold({seconds:4})");
    assert_eq!(g.bend().point(p), p);
    advance(&mut g, 2.);
    let previous = g.bend().point(p);
    assert!(previous.y > 9.);
    edit(&mut g, "fold({angle:-92,azimuth:80,seconds:2})");
    assert!(g.bend().point(p).distance(previous) < 0.0001);
    advance(&mut g, 0.4);
    let before = g.bend().point(p);
    g.replay_edit(false, false).unwrap();
    assert!(g.bend().point(p).distance(before) < 0.0001);
    advance(&mut g, 4.1);
    assert!(g.folded());
    edit(&mut g, "unfold(1);timeScale(.2)");
    g.advance(2.5);
    assert!(g.bend().point(p).distance(previous) < 0.01);
    g.advance(2.5);
    assert_eq!(g.bend().point(p), p);
    assert!(!g.folded());
}

#[test]
fn upside_down_jump_stays_in_local_gravity_and_restores_without_teleporting() {
    let mut g = scene(STILL);
    edit(
        &mut g,
        "fold({seconds:0,radius:12});landscape({town:0,forest:0,rocks:0,relief:0,river:0,water:-12});roam(0,-65)",
    );
    let a = g.viewpoint();
    let old = xz(a.p, a.eye);
    assert!(g.bend().direction(old, Vec3::Y).y < -0.999);
    g.jump();
    advance(&mut g, 0.25);
    let b = g.viewpoint();
    let point = xz(b.p, b.eye);
    assert!(g.bend().point(point).y + 0.45 < g.bend().point(old).y);
    edit(&mut g, "unfold(1)");
    assert_eq!(b.eye, g.viewpoint().eye);
    advance(&mut g, 1.);
    assert!(
        (g.viewpoint().eye - a.eye).abs() < 1e-4,
        "first eye {} then {}, tension {} hits {}",
        a.eye,
        g.viewpoint().eye,
        g.r.tension,
        g.hits
    );
    assert_eq!(g.viewpoint().p, a.p);
    g.return_inside();
    assert!(g.excursion.is_none());
}

#[test]
fn walk_three_circuits_backtrack_jump_and_remove_the_stair() {
    let mut g = scene(STILL);
    let inside = g.camera.p;
    edit(&mut g, "stairs({steps:20,side:9,yaw:23})");
    let s = g.mood.environment.stairs.unwrap();
    let (start, yaw) = s.spawn();
    assert_eq!(g.viewpoint().p, start);
    let degree = std::f32::consts::FRAC_PI_2;
    for lap in 0..4 {
        let up = lap != 3;
        for i in 0..4 {
            let angle = yaw
                + if up {
                    -(i as f32) * degree
                } else {
                    (i as f32 - 1.) * degree
                };
            let at = g.viewpoint().p;
            let e = g.excursion.as_mut().unwrap();
            e.stop();
            e.camera.yaw = angle;
            g.input.forward = 1.;
            for _ in 0..240 {
                g.tick();
                if at.distance(g.viewpoint().p) >= s.side - 0.02 {
                    break;
                }
            }
            assert!(
                (at.distance(g.viewpoint().p) - s.side).abs() < 0.05,
                "{lap} {i} {:?} {at:?}",
                g.viewpoint().p
            );
        }
        assert!(g.viewpoint().p.distance(start) < 0.03);
        assert_eq!(
            g.excursion.as_ref().unwrap().circuits(),
            if up { lap + 1 } else { 2 }
        );
        assert!((g.viewpoint().eye - s.base_y - 1.63).abs() < 0.025);
    }
    g.input.forward = 0.;
    g.jump();
    advance(&mut g, 0.28);
    let height = g.viewpoint().eye;
    assert!(height > s.base_y + 2.);
    edit(&mut g, "sky({aurora:2})");
    assert_eq!(height, g.viewpoint().eye);
    edit(&mut g, "clearStairs()");
    assert!(g.excursion.is_none());
    assert_eq!(g.viewpoint().p, inside);
    g.replay_edit(false, false).unwrap();
    edit(&mut g, "roam('stairs')");
    assert_eq!(g.viewpoint().p, start);
}

#[test]
fn invalid_space_rules_cannot_leave_half_edits() {
    let mut g = scene(STILL);
    let before = g.mood.clone();
    for change in [
        "stairs({width:4})",
        "stairs({steps:60,side:8})",
        "fold({radius:-1})",
        "fold({angle:361})",
        "fold({seconds:Infinity})",
        "roam('stairs')",
        "stairs(); clearStairs()",
    ] {
        assert!(
            g.rule(&format!("timeScale(.5);{change}"), 4).is_err(),
            "{change}"
        );
        assert_eq!(g.mood, before);
        assert!(g.excursion.is_none());
        assert_eq!(g.view().flux.state[0], 0.);
        assert_eq!(g.r.tension, 0);
    }
}

#[test]
fn optics_follow_pending_success_and_the_interface_clock() {
    let mut g = scene(STILL);
    g.construction.flux.pending(true, g.ui_tick());
    g.advance(1.);
    let expected = g.view().flux.state;
    assert!((0.4..0.57).contains(&expected[0]));
    g.construction.flux.pending(false, g.ui_tick());
    g.advance(0.6);
    assert_eq!(g.view().flux.state[0], 0.);
    edit(&mut g, "timeScale(.05)");
    g.advance(0.25);
    assert!(g.view().flux.state[0] > 0.99);
    assert!(g.view().flux.state[1] > 0.23);
    assert_eq!(g.view().freeze().flux.state[0], 0.);
    g.advance(2.);
    assert_eq!(g.view().flux.state[0], 0.);
    edit(&mut g, "inSeconds(1,'sky({aurora:1})')");
    assert_eq!(g.view().flux.state[0], 0.);
    g.advance(19.);
    assert_eq!(g.view().flux.state[0], 0.);
    g.advance(1.);
    assert!(g.view().flux.state[0] > 0.2);
}
