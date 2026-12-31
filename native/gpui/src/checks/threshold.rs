//! Low step-over floor details (4-14 cm), sills and runners: placement,
//! traversal, ground contact, ray/impact preservation and boundary safety.
use super::*;
use crate::contact::{Hit, Surface};
use crate::hotel::SurfaceOwner;
use crate::navigation::Solid;
use glam::{Vec3, vec3};

const ZIPPER_0_0: &str = "craft('Enormous half-open zipper',0,0,[ribbon('leather#292D35',[[-.45,.025,4.7,.5],[-.45,.025,2,.5],[-.45,.025,0,.5],[-1.4,.025,-2,.5],[-2.8,.025,-4.7,.5]],.012),ribbon('leather#292D35',[[.45,.025,4.7,.5],[.45,.025,2,.5],[.45,.025,0,.5],[1.4,.025,-2,.5],[2.8,.025,-4.7,.5]],.012),rod('metal',[[-.2,.055,4.7],[-.2,.055,2],[-.2,.055,0],[-1.15,.055,-2],[-2.55,.055,-4.7]],.055),rod('metal',[[.2,.055,4.7],[.2,.055,2],[.2,.055,0],[1.15,.055,-2],[2.55,.055,-4.7]],.055),...Array.from({length:12},(_,i)=>box('brass',[0,.075,.15+i*.38],[.48,.07,.16],.02)),box('metal',[0,.11,.1],[.8,.17,.65],.08),hoop('brass',[0,.15,-.55],.3,.055)]);";
const ZIPPER_M16_0: &str = "craft('Enormous half-open zipper',-16,0,[ribbon('leather#292D35',[[-.45,.025,4.7,.5],[-.45,.025,2,.5],[-.45,.025,0,.5],[-1.4,.025,-2,.5],[-2.8,.025,-4.7,.5]],.012),ribbon('leather#292D35',[[.45,.025,4.7,.5],[.45,.025,2,.5],[.45,.025,0,.5],[1.4,.025,-2,.5],[2.8,.025,-4.7,.5]],.012),rod('metal',[[-.2,.055,4.7],[-.2,.055,2],[-.2,.055,0],[-1.15,.055,-2],[-2.55,.055,-4.7]],.055),rod('metal',[[.2,.055,4.7],[.2,.055,2],[.2,.055,0],[1.15,.055,-2],[2.55,.055,-4.7]],.055),...Array.from({length:12},(_,i)=>box('brass',[0,.075,.15+i*.38],[.48,.07,.16],.02)),box('metal',[0,.11,.1],[.8,.17,.65],.08),hoop('brass',[0,.15,-.55],.3,.055)]);";

fn quiet_hall() -> Game {
    let mut g = scene(613998);
    g.automatic = false;
    g.set.present.fill(false);
    g.camera.p = vec2(0., 6.2);
    g.camera.yaw = 0.;
    g.camera.pitch = 0.;
    g
}

#[test]
fn low_floor_details_are_walkable_grounded_interactive_and_bounded() {
    let mut g = quiet_hall();
    g.set.present[1] = true;
    g.people[1].pos = vec2(0., 3.0);
    g.people[1].route.clear();
    g.people[1].directed = 120.;

    // A 12 cm sill/runner placed right over a guest and the ballroom runner
    // succeeds in place, lifts the guest onto its surface, and stays walkable.
    let script = r#"
        const p = craft('Threshold Runner', 0, 3.0, [
            box('velvet', [0, 0.02, 0], [1.8, 0.04, 2.2]),
            box('brass', [0, 0.06, 0], [1.4, 0.12, 1.2])
        ]);
        interact(p, { label: 'Tap runner', onUse: 'self.state++', onHit: 'self.state += 10' });
    "#;
    g.execute_rule(script, 1, Some("Lay a low brass runner across the aisle"))
        .unwrap();
    let placed = g.mood.props.last().unwrap().at();
    assert!(
        placed.distance(vec2(0., 3.0)) < 0.01,
        "shifted to {placed:?}"
    );
    assert!(
        (g.people[1].floor - 0.12).abs() < 0.002,
        "guest floor {}",
        g.people[1].floor
    );
    assert!(g.nav.clear(vec2(0., 3.0)));
    assert!(g.nav.player(vec2(0., 3.0), 0.));
    assert!(g.nav.route(vec2(0., 5.0), vec2(0., 1.0)).is_some());

    // Walk the guest off the runner via real navigation and confirm their floor returns to 0.
    assert!(g.go(1, vec2(3.5, 3.0), "Stepping off", 30.));
    for _ in 0..180 {
        g.tick();
        if g.people[1].pos.x > 2.2 {
            break;
        }
    }
    assert!(
        g.people[1].pos.x > 2.2,
        "guest did not walk off runner: {:?}",
        g.people[1].pos
    );
    assert!(
        g.people[1].floor.abs() < 0.001,
        "guest stayed elevated: {}",
        g.people[1].floor
    );

    // Player walks onto the 12 cm runner, stays grounded, can jump and land on it,
    // and steps back down to 0 when walking off.
    g.camera.p = vec2(0., 4.6);
    g.camera.yaw = 0.;
    g.input.forward = 1.;
    for _ in 0..45 {
        g.tick();
    }
    g.input.forward = 0.;
    assert!(
        g.camera.p.y < 3.4 && g.camera.p.y > 2.6,
        "camera {:?}",
        g.camera.p
    );
    assert!((g.feet - 0.12).abs() < 0.002, "player feet {}", g.feet);
    assert!(
        g.body.steps() > 0,
        "walking on a low surface should still take steps"
    );

    // Come to rest first. A running jump would carry past the edge.
    advance(&mut g, 0.5);
    g.jump();
    for _ in 0..12 {
        g.tick();
    }
    assert!(g.feet > 0.4, "jump from low surface failed: {}", g.feet);
    for _ in 0..60 {
        g.tick();
    }
    assert!(
        (g.feet - 0.12).abs() < 0.002,
        "did not land on low surface: {}",
        g.feet
    );

    // Real rays and impacts still hit the crafted runner mesh and trigger handlers.
    let hit = g
        .raycast(vec3(0., 1.5, 3.0), -Vec3::Y, 2.0, false)
        .expect("raycast should hit low runner");
    assert!((hit.at.y - 0.12).abs() < 0.005, "hit at {:?}", hit.at);
    assert!(hit.normal.y > 0.9);
    assert!(matches!(
        hit.contact,
        Hit::Surface(Surface::Room(h)) if matches!(h.owner, SurfaceOwner::Prop(_))
    ));
    let prop_slot = g.mood.props.len() - 1;
    edit(
        &mut g,
        "launch({from:[0,1.2,3.0],to:[0,0.05,3.0],gravity:0,radius:.02,speed:30},'w.news=\"hit\"')",
    );
    for _ in 0..10 {
        g.step_flight();
    }
    assert_eq!(
        g.mood.props[prop_slot].mechanism.as_ref().unwrap().state,
        10
    );

    // Walk off the runner; feet return to 0.
    g.input.forward = 1.;
    for _ in 0..65 {
        g.tick();
    }
    g.input.forward = 0.;
    assert!(g.camera.p.y < 1.5, "camera {:?}", g.camera.p);
    assert!(g.feet.abs() < 0.001, "feet did not step down: {}", g.feet);

    // Above 14 cm (e.g. stacked 24 cm stair riser) still blocks walking.
    edit(
        &mut g,
        "craft('Stair', 0, -2.0, [box('stone',[0,0.06,0.5],[1.4,0.12,1.0]), box('stone',[0,0.12,-0.5],[1.4,0.24,1.0])])",
    );
    assert!(g.nav.player(vec2(0., -1.5), 0.));
    assert!(!g.nav.player(vec2(0., -2.5), 0.));
    assert!(!g.nav.clear(vec2(0., -2.5)));
}

#[test]
fn walked_surface_never_bypasses_entrapment_wall_overlap_or_headroom() {
    {
        let mut g = quiet_hall();
        g.set.present[1] = true;
        g.people[1].pos = vec2(0., 3.0);
        g.camera.p = vec2(0., 5.2);

        // Place a 10 cm walked floor under both the player and guest 1.
        edit(
            &mut g,
            "craft('Low Floor', 0, 4.0, [box('wood', [0, 0.05, 0], [4.0, 0.10, 4.0])])",
        );
        assert!((g.feet - 0.10).abs() < 0.002);
        assert!((g.people[1].floor - 0.10).abs() < 0.002);

        // 1. Crafted 4-wall cage around the player standing on the 10 cm floor must still fail.
        let cage = "craft('Cage', 0, 5.2, [
            box('wood',[0,.9,-1.2],[2.5,1.8,.1]),
            box('wood',[0,.9, 1.2],[2.5,1.8,.1]),
            box('wood',[-1.2,.9,0],[.1,1.8,2.5]),
            box('wood',[ 1.2,.9,0],[.1,1.8,2.5])
        ])";
        assert!(
            g.rule(cage, 0).is_err(),
            "crafted cage trapped player on walked floor"
        );

        // 2. Stationary animated gate boxing in a guest on the 10 cm floor must still fail.
        let anim_cage = r#"animate("GateCage",[
            box("wood",[0,.9,-1.2],[2.5,1.8,.1]),
            box("wood",[0,.9, 1.2],[2.5,1.8,.1]),
            box("wood",[-1.2,.9,0],[.1,1.8,2.5]),
            box("wood",[ 1.2,.9,0],[.1,1.8,2.5])
        ],[0,3.0],{face:false,solid:true,ground:false})"#;
        assert!(
            g.rule(anim_cage, 0).is_err(),
            "stationary animated cage bypassed check_exits on walked floor"
        );

        // 3. A low floor detail spanning straight across the solid ballroom wall cannot overlap it.
        let through_wall =
            "craft('Wall Mat', 10.0, 5.6, [box('velvet', [0, 0.05, 0], [4.0, 0.10, 1.0])])";
        assert!(
            g.execute_rule(through_wall, 1, Some("Lay a mat here"))
                .is_err()
                || {
                    let p = g.mood.props.last().unwrap();
                    let blocks = g.hotel.footprint(p);
                    blocks.iter().all(|b| {
                        g.hotel
                            .solids
                            .iter()
                            .take(g.hotel.prop_solids.first().map_or(0, |r| r.start))
                            .all(|s| {
                                !s.above_floor(0.)
                                    || !(b.center - s.center)
                                        .abs()
                                        .cmplt((b.size + s.size) * 0.5)
                                        .all()
                            })
                    })
                },
            "low floor detail overlapped a solid wall"
        );
    }

    // 4. Open walk-through structure with a 10 cm floor allows placement around a guest
    //    and traversal in at the waist and out either leg.
    {
        let mut g = quiet_hall();
        g.set.present[1] = true;
        g.people[1].pos = vec2(0., 0.);
        let open_jeans = "craft('Open Jeans', 0, 0, [
            box('ink', [0, 0.05, 0], [4.6, 0.10, 3.0]),
            box('ink', [-1.55, 0.05, -2.5], [1.4, 0.10, 2.2]),
            box('ink', [1.55, 0.05, -2.5], [1.4, 0.10, 2.2]),
            box('ink', [-2.25, 1.25, 0], [0.1, 2.5, 3.0]),
            box('ink', [2.25, 1.25, 0], [0.1, 2.5, 3.0]),
            box('ink', [0, 1.25, -1.45], [1.6, 2.5, 0.1]),
            box('ink', [-2.2, 1.25, -2.5], [0.1, 2.5, 2.2]),
            box('ink', [-0.85, 1.25, -2.5], [0.1, 2.5, 2.2]),
            box('ink', [0.85, 1.25, -2.5], [0.1, 2.5, 2.2]),
            box('ink', [2.2, 1.25, -2.5], [0.1, 2.5, 2.2])
        ])";
        g.execute_rule(open_jeans, 1, Some("Lay out walk-through jeans"))
            .unwrap();
        assert!(g.nav.route(vec2(0., 2.5), vec2(-1.55, -4.2)).is_some());
        assert!(g.nav.route(vec2(0., 2.5), vec2(1.55, -4.2)).is_some());
        assert!((g.people[1].floor - 0.10).abs() < 0.002);
    }

    // 5. Headroom check: a low lintel at y=1.84 above a 12 cm floor leaves only 1.72 m < 1.77 m.
    {
        let mut g = quiet_hall();
        edit(
            &mut g,
            "craft('Low Arch', 0, 2.0, [
                box('stone',[0,0.06,0],[2.0,0.12,1.2]),
                box('stone',[-0.9,0.98,0],[0.2,1.72,1.2]),
                box('stone',[0.9,0.98,0],[0.2,1.72,1.2]),
                box('stone',[0,1.94,0],[2.0,0.20,1.2])
            ])",
        );
        g.camera.p = vec2(0., 3.2);
        g.camera.yaw = 0.;
        g.input.forward = 1.;
        for _ in 0..45 {
            g.tick();
        }
        assert!(
            g.camera.p.y > 2.55,
            "player clipped head under low lintel above 12 cm floor: {:?}",
            g.camera.p
        );
    }
}

#[test]
fn repro_half_open_zipper_places_in_ballroom_and_respects_kitchen_buffets() {
    // rawI13.log tick 425: ballroom (0, 0) previously failed because 10.7-11 cm tracks/teeth
    // blocked three standing guests; it now places clear of the piano bench and lets everyone
    // cross the tracks/teeth while the ~20 cm slider stays solid.
    {
        let mut g = scene(613998);
        g.automatic = false;
        for _ in 0..425 {
            g.tick();
        }
        g.execute_rule(
            ZIPPER_0_0,
            1,
            Some("Lay an enormous half-open zipper across the floor."),
        )
        .expect("ballroom zipper should place within 1.8 m");
        let placed = g.mood.props.last().unwrap().at();
        assert!(placed.distance(Vec2::ZERO) <= 1.8);
        assert!(g.nav.clear(vec2(placed.x, placed.y + 3.0)));
        assert!(!g.nav.player(vec2(placed.x, placed.y + 0.1), 0.));
        assert!(
            g.people[0].floor > 0.09 && g.people[0].floor <= Solid::STEP_OVER,
            "guest on teeth floor={}",
            g.people[0].floor
        );
        // Raycast still hits the zipper's continuous metal track rod cleanly.
        let hit = g
            .raycast(
                vec3(placed.x + 0.2, 1.5, placed.y + 2.0),
                -Vec3::Y,
                2.0,
                false,
            )
            .expect("zipper track should remain ray-hittable");
        assert!(hit.at.y > 0.08 && hit.at.y < 0.14, "hit {:?}", hit.at);
        assert!(matches!(
            hit.contact,
            Hit::Surface(Surface::Room(h)) if matches!(h.owner, SurfaceOwner::Prop(_))
        ));
    }

    // rawI13.log tick 575: kitchen (-16, 0) has only 9.2 m between the two solid buffets
    // at z=±5.4 (depth 1.6 m), so a 9.5 m zipper genuinely cannot fit without overlapping them.
    {
        let mut g = scene(613998);
        g.automatic = false;
        for _ in 0..575 {
            g.tick();
        }
        assert!(
            g.execute_rule(
                ZIPPER_M16_0,
                1,
                Some("Lay an enormous half-open zipper across the floor."),
            )
            .is_err(),
            "9.5 m zipper must not overlap solid kitchen buffets"
        );
    }
}
