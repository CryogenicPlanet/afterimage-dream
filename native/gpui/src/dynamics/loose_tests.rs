//! Focused tests for opt-in loose rigid-body physics on invented craft props.
use crate::{
    contact::Hit,
    data::{Dream, Mood, bearing, xz},
    game::Game,
    geometry::Shape,
};
use glam::{Vec2, Vec3, Vec3Swizzles, vec2, vec3};

fn room() -> Game {
    let mut g = Game::new(1737324).unwrap();
    g.start();
    g.automatic = false;
    g.set.present.fill(false);
    g
}

fn tick(g: &mut Game, frames: usize) {
    for _ in 0..frames {
        g.tick();
    }
}

fn point(g: &mut Game, eye: Vec2, at: Vec3) {
    g.camera.p = eye;
    let d = at - xz(eye, g.camera.eye);
    g.camera.yaw = bearing(-d.xz());
    g.camera.pitch = (d.y / d.length()).asin();
    g.cut_camera();
}

fn find_body<'a>(g: &'a Game, name: &str) -> &'a crate::dynamics::Loose {
    g.world
        .bodies
        .iter()
        .find(|b| b.prop.name() == name)
        .unwrap_or_else(|| panic!("missing loose body '{name}'"))
}

fn body_origin(b: &crate::dynamics::Loose) -> Vec3 {
    b.custom
        .as_ref()
        .map_or(b.pose.w_axis.truncate(), |c| {
            c.render_transform(b.pose).w_axis.truncate()
        })
}

const SMALL_BLOCK: &str = "box('wood',[0,0.08,0],[0.18,0.16,0.14],0.008)";
const TOP_PARTS: &str = "[drum('brass',[[0,0],[0.012,0.02],[0.08,0.075],[0.075,0.095],[0.018,0.12],[0.01,0.18],[0,0.185]])]";
const PIN_PARTS: &str = "[drum('metal',[[0.036,0],[0.044,0.05],[0.04,0.13],[0.024,0.20],[0.03,0.26],[0,0.28]])]";
const BALL_PARTS: &str = "[oval('brass',[0,0.12,0],[0.24,0.24,0.24])]";

#[test]
fn loose_validates_limits_and_rejects_unsafe_combos() {
    let mut g = room();
    let w = Mood::new(&Dream::new(42));

    // Reject catalog items via JS helper and direct JSON property mutation.
    for bad in [
        "const c=create('chair',2,2); loose(c);",
        "const c=create('gift',2,2); loose(c);",
        "const c=create('chair',2,2); c.loose={};",
        // Reject suspended custom props.
        "const s=craft('Float',2,2,[box('wood',[0,0.5,0],[0.2,0.2,0.2])],true); loose(s);",
        // Reject oversized props (> 0.80 m directly or via scale).
        "const big=craft('Big',2,2,[box('wood',[0,0.45,0],[0.9,0.9,0.3])]); loose(big);",
        "const scaled=craft('Scaled',2,2,[box('wood',[0,0.2,0],[0.4,0.4,0.4])]); styleProp('Scaled',2,2,{scale:2.2}); loose(scaled);",
        // Reject paper-thin 2D sheet for convex hull (< 0.012 m thickness).
        "const thin=craft('Card',2,2,[box('wood',[0,0.1,0],[0.25,0.2,0.004],0)]); loose(thin);",
        // Reject starting above the tallest deck plus hand clearance.
        "const hi=craft('High',2,2,[box('wood',[0,0.1,0],[0.2,0.2,0.2])]); styleProp('High',2,2,{lift:9.1}); loose(hi);",
        // Reject too many parts (> 24).
        "const many=craft('Many',2,2,Array.from({length:25},(_,i)=>box('wood',[0,0.02+i*0.02,0],[0.15,0.02,0.15],0))); loose(many);",
        // Reject invalid LooseSpec fields & bounds.
        &format!("loose(craft('B',2,2,[{SMALL_BLOCK}]),{{unknown:1}});"),
        &format!("loose(craft('B',2,2,[{SMALL_BLOCK}]),{{collider:'cylinder'}});"),
        &format!("loose(craft('B',2,2,[{SMALL_BLOCK}]),{{mass:0.01}});"),
        &format!("loose(craft('B',2,2,[{SMALL_BLOCK}]),{{mass:50}});"),
        &format!("loose(craft('B',2,2,[{SMALL_BLOCK}]),{{friction:3}});"),
        &format!("loose(craft('B',2,2,[{SMALL_BLOCK}]),{{restitution:1.1}});"),
        &format!("loose(craft('B',2,2,[{SMALL_BLOCK}]),{{linearDamping:-0.1}});"),
        &format!("loose(craft('B',2,2,[{SMALL_BLOCK}]),{{angularDamping:9}});"),
        &format!("loose(craft('B',2,2,[{SMALL_BLOCK}]),{{velocity:[20,0,0]}});"),
        &format!("loose(craft('B',2,2,[{SMALL_BLOCK}]),{{spin:[0,100,0]}});"),
        &format!("loose(craft('B',2,2,[{SMALL_BLOCK}]),{{velocity:[NaN,0,0]}});"),
        &format!("loose(craft('B',2,2,[{SMALL_BLOCK}]),'invalid');"),
    ] {
        assert!(
            crate::data::Change::parse(&w, bad).is_err(),
            "expected rejection for: {bad}"
        );
    }

    // Reject mounted motion on a loose prop (both JS link and raw mount index).
    assert!(
        g.rule(
            &format!(
                "const p=craft('Base',15,2,[{SMALL_BLOCK}]); loose(p); animate('Motor',[box('brass',[0,0.2,0],[0.1,0.1,0.1])],[15,0,2],{{solid:false,mount:p}});"
            ),
            0,
        )
        .is_err()
    );
    assert!(
        g.rule(
            &format!(
                "const p=craft('Base',15,2,[{SMALL_BLOCK}]); animate('Motor',[box('brass',[0,0.2,0],[0.1,0.1,0.1])],[15,0,2],{{solid:false,mount:p}}); loose(p);"
            ),
            0,
        )
        .is_err()
    );

    // Reject walkIn on a loose buildHere prop.
    g.camera.p = vec2(0., 3.5);
    g.camera.yaw = 0.;
    g.cut_camera();
    assert!(
        g.rule(
            &format!("const p=buildHere('Tile',[{SMALL_BLOCK}]); walkIn(p,[0,0],0); loose(p);"),
            0,
        )
        .is_err()
    );

    // Reject resting another prop on a loose prop.
    assert!(
        g.rule(
            &format!(
                "const a=buildHere('LoosePad',[box('wood',[0,0.1,0],[0.4,0.2,0.4])]); loose(a); buildHere('Topper',[{SMALL_BLOCK}],{{on:a}});"
            ),
            0,
        )
        .is_err()
    );
}

#[test]
fn loose_starts_at_authored_pose_falls_under_gravity_and_reacts_to_zero_g() {
    let mut g = room();
    // Place off the ballroom runner (x=15, z=2) so floor is exact y=0.
    g.rule(
        &format!(
            "const a=craft('FloorBlock',15,2,[{SMALL_BLOCK}]); loose(a);
             const b=craft('DropBlock',16.2,2,[{SMALL_BLOCK}]); styleProp('DropBlock',16.2,2,{{lift:1.4}}); loose(b);"
        ),
        0,
    )
    .unwrap();

    // Zero fake initial placement: FloorBlock starts at y=0, DropBlock at y=1.4.
    let floor_y0 = body_origin(find_body(&g, "FloorBlock")).y;
    let drop_y0 = body_origin(find_body(&g, "DropBlock")).y;
    assert!(floor_y0.abs() < 1e-4, "expected exact floor y=0, got {floor_y0}");
    assert!((drop_y0 - 1.4).abs() < 1e-4, "expected exact lift y=1.4, got {drop_y0}");

    tick(&mut g, 75);
    let floor_y1 = body_origin(find_body(&g, "FloorBlock")).y;
    let drop_y1 = body_origin(find_body(&g, "DropBlock")).y;
    assert!(floor_y1.abs() < 0.02, "FloorBlock should settle calmly at y≈0, got {floor_y1}");
    assert!(drop_y1 < 0.03 && drop_y1 > -0.02, "DropBlock should fall to floor, got {drop_y1}");

    // Zero-gravity holds a newly lifted prop in air; restoring gravity drops it.
    g.rule(
        &format!(
            "w.gravity=0; const c=craft('ZeroG',17.4,2,[{SMALL_BLOCK}]); styleProp('ZeroG',17.4,2,{{lift:1.2}}); loose(c);"
        ),
        0,
    )
    .unwrap();
    tick(&mut g, 35);
    assert!(
        (body_origin(find_body(&g, "ZeroG")).y - 1.2).abs() < 0.005,
        "ZeroG prop should float when gravity=0"
    );
    g.rule("w.gravity=1;", 0).unwrap();
    tick(&mut g, 70);
    let zg_landed = body_origin(find_body(&g, "ZeroG")).y;
    assert!(zg_landed < 0.03, "ZeroG prop should fall when gravity restored, got {zg_landed}");
}

#[test]
fn loose_spinning_top_hull_and_fitted_sphere_roll_and_settle() {
    let mut g = room();
    g.rule(
        &format!(
            "const top=craft('Top',15,2,{TOP_PARTS}); loose(top,{{spin:[0,34,0],angularDamping:0.03,friction:0.3}});
             const orb=craft('Orb',16.2,2,{BALL_PARTS}); loose(orb,{{collider:'sphere',velocity:[2.2,0,0],friction:0.55,angularDamping:0.04}});"
        ),
        0,
    )
    .unwrap();

    // Check fitted sphere starts with zero initial mesh jump (mesh origin at y=0, body center at y=0.12).
    let orb0 = find_body(&g, "Orb");
    let orb_m0 = orb0.custom.as_ref().unwrap().render_transform(orb0.pose);
    assert!(
        orb_m0.w_axis.truncate().distance(vec3(16.2, 0., 2.)) < 1e-3,
        "sphere render origin should match authored pose: {:?}",
        orb_m0.w_axis
    );

    let top_x0 = find_body(&g, "Top").pose.x_axis.truncate();
    tick(&mut g, 6);
    let top_x1 = find_body(&g, "Top").pose.x_axis.truncate();
    // 34 rad/s * 0.1s = 3.4 rad -> horizontal basis rotates substantially.
    assert!(
        top_x0.dot(top_x1) < 0.4,
        "spinning top should rotate visibly around Y: dot={}",
        top_x0.dot(top_x1)
    );

    tick(&mut g, 45);
    let orb1 = find_body(&g, "Orb");
    let orb_pos = orb1.pose.w_axis.truncate();
    assert!(orb_pos.x > 16.8, "rolling sphere should travel along +X: {orb_pos:?}");
    assert!(
        (orb_pos.y - 0.12).abs() < 0.025,
        "rolling sphere should stay on floor at radius height: {orb_pos:?}"
    );
    // Rolling forward along +X rotates the sphere around -Z so its local Y axis tilts.
    assert!(
        orb1.pose.y_axis.y < 0.9,
        "sphere should physically roll (rotate), not just slide: y_axis={:?}",
        orb1.pose.y_axis
    );
}

#[test]
fn loose_impulses_blasts_shots_and_mass_differentiation() {
    let mut g = room();
    // Light tin pin vs heavy stone block at symmetric offsets from an impulse.
    g.rule(
        &format!(
            "const pin=craft('Pin',15,2,{PIN_PARTS}); loose(pin,{{mass:0.35,restitution:0.25}});
             const stone=craft('Stone',16.4,2,[box('stone',[0,0.12,0],[0.24,0.24,0.24])]); loose(stone,{{mass:12.0}});"
        ),
        0,
    )
    .unwrap();
    tick(&mut g, 20);

    let pin_start = find_body(&g, "Pin").pose.w_axis.truncate();
    let stone_start = find_body(&g, "Stone").pose.w_axis.truncate();

    // Strike each with an identical off-center directed impulse along -Z.
    g.rule("impulse({x:15,y:0.22,z:2.05},0.9,0.5,[0,0,-1])", 0)
        .unwrap();
    g.rule("impulse({x:16.4,y:0.22,z:2.05},0.9,0.5,[0,0,-1])", 0)
        .unwrap();
    tick(&mut g, 35);

    let pin_end = find_body(&g, "Pin").pose;
    let stone_end = find_body(&g, "Stone").pose;
    let pin_travel = pin_end.w_axis.truncate().distance(pin_start);
    let stone_travel = stone_end.w_axis.truncate().distance(stone_start);
    assert!(
        pin_travel > 0.35 && pin_end.y_axis.y < 0.65,
        "light pin should knock over and travel: travel={pin_travel:.3}, up={:.3}",
        pin_end.y_axis.y
    );
    assert!(
        pin_travel > stone_travel * 2.5,
        "light pin ({pin_travel:.3}m) should fly much further than 12kg stone ({stone_travel:.3}m)"
    );

    // Cover wall blocks non-fracturing directed impulse, while an exposed prop scatters.
    g.rule(
        &format!(
            "const exp=craft('Exposed',18,3,{PIN_PARTS}); loose(exp,{{mass:0.4}});
             const hid=craft('Shielded',18,1,{PIN_PARTS}); loose(hid,{{mass:0.4}});
             create('wall',18,2);"
        ),
        0,
    )
    .unwrap();
    tick(&mut g, 10);
    let exp_before = find_body(&g, "Exposed").pose.w_axis.truncate();
    let hid_before = find_body(&g, "Shielded").pose.w_axis.truncate();
    g.rule("impulse({x:18,y:0.2,z:2.55},1.4,2.8,[0,0,-1])", 0)
        .unwrap();
    tick(&mut g, 30);
    assert!(
        find_body(&g, "Exposed").pose.w_axis.truncate().distance(exp_before) > 0.25,
        "exposed loose prop should scatter from impulse"
    );
    assert!(
        find_body(&g, "Shielded").pose.w_axis.truncate().distance(hid_before) < 0.02,
        "wall should shield loose prop behind it from directed impulse"
    );

    // Blast scatters exposed loose prop in open space.
    let exp_mid = find_body(&g, "Exposed").pose.w_axis.truncate();
    g.rule(
        &format!(
            "blast({{x:{},y:0.2,z:{}}},2.5,1.0)",
            exp_mid.x + 0.4,
            exp_mid.z
        ),
        0,
    )
    .unwrap();
    tick(&mut g, 25);
    assert!(
        find_body(&g, "Exposed").pose.w_axis.truncate().distance(exp_mid) > 0.2,
        "blast should scatter loose prop"
    );
}

#[test]
fn loose_renders_with_live_transform_design_shadows_style_and_no_static_duplicate() {
    let mut g = room();
    let base_solids = g.hotel.solids.len();
    let base_room_draws = g.hotel.room.opaque.len();

    g.rule(
        "const p=craft('LanternBlock',15,2,[
                box('wood',[0,0.08,0],[0.2,0.16,0.2]),
                lit(oval('glass#ffd28a',[0,0.2,0],[0.09,0.09,0.09]),2.5)
             ]);
             styleProp('LanternBlock',15,2,{color:0xcc4422,glow:3,scale:1.2,yaw:30});
             loose(p,{velocity:[1.2,0.4,-0.8],spin:[2,5,-3]});",
        0,
    )
    .unwrap();

    // No invisible static duplicate colliders or static room geometry.
    assert_eq!(g.hotel.solids.len(), base_solids);
    assert_eq!(g.hotel.room.opaque.len(), base_room_draws);
    assert!(g.hotel.prop_solids.last().unwrap().is_empty());

    let mesh_id0 = find_body(&g, "LanternBlock").custom.as_ref().unwrap().mesh_id;
    tick(&mut g, 25);
    let body = find_body(&g, "LanternBlock");
    let custom = body.custom.as_ref().unwrap();
    assert_eq!(custom.mesh_id, mesh_id0, "mesh_id must stay stable across ticks");

    let view = g.view();
    let (&key, list) = view
        .foreground
        .opaque
        .iter()
        .find(|(k, _)| matches!(k, Shape::Moving(id, _, false) if *id == mesh_id0))
        .expect("loose custom prop must render in foreground as Shape::Moving");
    assert_eq!(list.len(), 1);
    assert!(
        view.foreground.designs.contains(&key),
        "loose custom prop must register in foreground.designs for real shadows and emissive lights"
    );

    let inst = list[0];
    let expected = custom.render_transform(body.pose);
    assert!(
        inst.transform.abs_diff_eq(expected, 1e-5),
        "rendered transform must equal live Jolt transform"
    );
    // Verify uniform scale & orthogonal rotation so shader cofactors yield exact normals.
    let sx = inst.transform.x_axis.truncate().length();
    let sy = inst.transform.y_axis.truncate().length();
    let sz = inst.transform.z_axis.truncate().length();
    assert!((sx - 1.2).abs() < 1e-4 && (sy - 1.2).abs() < 1e-4 && (sz - 1.2).abs() < 1e-4);
    assert!(inst.transform.x_axis.truncate().dot(inst.transform.y_axis.truncate()).abs() < 1e-4);
    // Verify styleProp color override applied to the moving instance.
    assert_eq!(inst.params[0], -2.);
}

#[test]
fn loose_raycast_hit_locations_clear_ray_loose_hit_and_interact() {
    let mut g = room();
    g.rule(
        "const p=craft('SwitchCube',15,2,[box('wood',[0,0.12,0],[0.24,0.24,0.24])]);
             loose(p,{mass:1.4,velocity:[2.2,0,0],friction:0.45});
             interact(p,{label:'Tap cube',onUse:'self.state+=1',onHit:'self.state+=10'});",
        0,
    )
    .unwrap();

    let id_before = find_body(&g, "SwitchCube").id;
    tick(&mut g, 45);
    let body = find_body(&g, "SwitchCube");
    let live_center = body.pose.w_axis.truncate();
    assert!(live_center.x > 15.5, "cube should slide away from spawn: {live_center:?}");

    // Old spawn point is now clear to both raycast and clear_ray.
    let old_eye = vec3(15., 0.12, 3.2);
    let old_target = vec3(15., 0.12, 2.0);
    assert!(g.world.clear_ray(old_eye, old_target));
    assert!(g.world.surface_hit(old_eye, Vec3::NEG_Z, 1.5).is_none());

    // Raycast at the live moved location hits exact mesh triangles & resolves prop.
    let eye = live_center + vec3(0., 0., 1.4);
    assert!(!g.world.clear_ray(eye, live_center));
    let (_, picked) = g.world.loose_hit(eye, live_center - Vec3::Z * 0.5).unwrap();
    assert_eq!(picked.unwrap().name(), "SwitchCube");

    let hit = g.raycast(eye, Vec3::NEG_Z, 2.0, false).unwrap();
    assert!(matches!(hit.contact, Hit::Body(_)));
    assert_eq!(hit.prop(&g).unwrap().name(), "SwitchCube");
    assert!(hit.normal.z > 0.3, "hit normal should face incoming ray: {:?}", hit.normal);
    assert!(hit.at.distance(live_center) < 0.25);

    // interact() onUse works at the live tumbled position without resetting the Jolt body!
    point(&mut g, live_center.xz() + vec2(0., 1.1), live_center);
    assert_eq!(g.mechanism_label(), Some("Tap cube"));
    assert!(g.use_mechanism());
    let prop_after_use = g
        .mood
        .props
        .iter()
        .find(|p| p.name() == "SwitchCube")
        .unwrap();
    assert_eq!(prop_after_use.mechanism.as_ref().unwrap().state, 1);
    assert_eq!(
        find_body(&g, "SwitchCube").id,
        id_before,
        "mechanism state change must keep the same live Jolt body"
    );

    // Shooting the live loose prop triggers both physical knock AND onHit!
    let pos_before_shot = find_body(&g, "SwitchCube").pose.w_axis.truncate();
    g.rule(
        r#"wield("Tester",[rod("gold",[[0,0,0],[0,0,-0.4]],0.02)],firearm({impulse:1.4}))"#,
        0,
    )
    .unwrap();
    point(&mut g, live_center.xz() + vec2(0., 1.2), live_center);
    g.press_trigger();
    g.release_trigger();
    tick(&mut g, 25);
    let prop_after_hit = g
        .mood
        .props
        .iter()
        .find(|p| p.name() == "SwitchCube")
        .unwrap();
    assert_eq!(prop_after_hit.mechanism.as_ref().unwrap().state, 11);
    assert!(
        find_body(&g, "SwitchCube")
            .pose
            .w_axis
            .truncate()
            .distance(pos_before_shot)
            > 0.15,
        "shot should physically knock the loose prop"
    );

    // A launched projectile also hits the moved loose prop at its CURRENT position!
    let live2 = find_body(&g, "SwitchCube").pose.w_axis.truncate();
    point(&mut g, live2.xz() + vec2(0., 1.8), live2);
    g.rule(
        r#"wield("Launcher",[rod("gold",[[0,0,0],[0,0,-0.4]],0.02)],"launch({speed:10,gravity:0,trail:'orb'},'impulse(hit,1.2,0.5)')")"#,
        0,
    )
    .unwrap();
    g.press_trigger();
    g.release_trigger();
    tick(&mut g, 30);
    let prop_after_orb = g
        .mood
        .props
        .iter()
        .find(|p| p.name() == "SwitchCube")
        .unwrap();
    assert_eq!(prop_after_orb.mechanism.as_ref().unwrap().state, 21);
    assert!(
        find_body(&g, "SwitchCube").pose.w_axis.truncate().z < live2.z - 0.15,
        "launched orb should strike and push the moved loose prop"
    );
}

#[test]
fn loose_tabletop_buildhere_rests_and_falls_off_edge() {
    let mut g = room();
    // Stand facing table.1 at (-6.55, -4.85).
    point(&mut g, vec2(-6.55, -2.2), vec3(-6.55, 0.85, -4.85));
    g.rule(
        &format!(
            "const cup=buildHere('TableCup',{PIN_PARTS},{{on:'table'}});
             loose(cup,{{mass:0.4,friction:0.4}});"
        ),
        0,
    )
    .unwrap();

    let cup_prop = g.mood.props.iter().find(|p| p.name() == "TableCup").unwrap();
    assert!(cup_prop.support.is_none(), "loose tabletop prop should not bind static support");
    let lift = cup_prop.finish.lift.expect("tabletop buildHere sets real lift");
    assert!(lift > 0.7 && lift < 0.9, "expected tabletop height, got {lift}");

    // Rests calmly on the tabletop in Jolt without falling through.
    tick(&mut g, 40);
    let rest_pos = body_origin(find_body(&g, "TableCup"));
    assert!(
        (rest_pos.y - lift).abs() < 0.04,
        "TableCup should rest on tabletop at y≈{lift:.2}, got {rest_pos:?}"
    );

    // Push it off the table edge — Jolt gravity drops it to the floor!
    g.rule(
        &format!(
            "impulse({{x:{},y:{},z:{}}},2.5,0.6,[0,0,1])",
            rest_pos.x,
            rest_pos.y + 0.12,
            rest_pos.z - 0.05
        ),
        0,
    )
    .unwrap();
    tick(&mut g, 120);
    let fallen_pos = body_origin(find_body(&g, "TableCup"));
    assert!(
        fallen_pos.y < 0.25,
        "knocked tabletop prop should fall off the table onto the floor, got {fallen_pos:?}"
    );
}

#[test]
fn loose_preserves_instance_across_unrelated_edits_remove_undo_and_revert() {
    let mut g = room();
    g.rule(
        &format!(
            "const p=craft('Keeper',15,2,[{SMALL_BLOCK}]); loose(p,{{velocity:[1.8,0,0]}});"
        ),
        0,
    )
    .unwrap();
    tick(&mut g, 35);
    let handle0 = find_body(&g, "Keeper").id;
    let pose0 = find_body(&g, "Keeper").pose;
    assert!(pose0.w_axis.x > 15.3);

    // Unrelated edits must NOT reset handle or position!
    g.rule("w.dark=true; create('chair',12,-3);", 0).unwrap();
    let after_unrelated = find_body(&g, "Keeper");
    assert_eq!(after_unrelated.id, handle0);
    assert!(after_unrelated.pose.abs_diff_eq(pose0, 1e-4));

    // Undoing the unrelated edit also keeps the exact live body intact!
    g.replay_edit(false, true).unwrap();
    assert_eq!(find_body(&g, "Keeper").id, handle0);

    // Removing the prop removes its Jolt body and foreground visual.
    g.rule("removeProp('Keeper',15,2)", 0).unwrap();
    assert!(!g.world.bodies.iter().any(|b| b.prop.name() == "Keeper"));

    // Undo of removal restores it cleanly as a live loose body.
    g.replay_edit(false, true).unwrap();
    assert!(g.world.bodies.iter().any(|b| b.prop.name() == "Keeper"));

    // Reverting to stationary via loose(p, null) removes it from Jolt bodies and adds static solids.
    let solids_before = g.hotel.solids.len();
    g.rule("loose(nearestProp('Keeper',15,2), null)", 0).unwrap();
    assert!(!g.world.bodies.iter().any(|b| b.prop.name() == "Keeper"));
    assert!(g.hotel.solids.len() > solids_before);

    // Undo revert -> back to loose; undo back to before creation -> gone; redo -> back!
    g.replay_edit(false, true).unwrap();
    assert!(g.world.bodies.iter().any(|b| b.prop.name() == "Keeper"));
    g.replay_edit(false, true).unwrap();
    assert!(!g.world.bodies.iter().any(|b| b.prop.name() == "Keeper"));
    g.replay_edit(true, true).unwrap();
    assert!(g.world.bodies.iter().any(|b| b.prop.name() == "Keeper"));
}

#[test]
fn spinning_top_demo_script_runs_physically_end_to_end() {
    let mut g = room();
    g.camera.p = vec2(0., 3.2);
    g.camera.yaw = 0.;
    g.cut_camera();

    let solids_before = g.hotel.solids.len();
    g.rule(include_str!("../studies/spinning_top.js"), 0).unwrap();

    // All 4 invented objects are loose bodies with zero static duplicate colliders.
    assert_eq!(g.hotel.solids.len(), solids_before);
    for name in ["Wooden Top", "Tin Pin A", "Tin Pin B", "Timber Block"] {
        assert!(find_body(&g, name).custom.is_some(), "{name} missing");
    }

    let top_x0 = find_body(&g, "Wooden Top").pose.x_axis.truncate();
    tick(&mut g, 8);
    let top_x1 = find_body(&g, "Wooden Top").pose.x_axis.truncate();
    assert!(top_x0.dot(top_x1) < 0.4, "demo top should spin");

    // Knock Tin Pin A with an impulse and confirm it tips over.
    let pin_pos = body_origin(find_body(&g, "Tin Pin A"));
    g.rule(
        &format!(
            "impulse({{x:{},y:{},z:{}}},1.2,0.5,[1,0,0])",
            pin_pos.x - 0.04,
            pin_pos.y + 0.22,
            pin_pos.z
        ),
        0,
    )
    .unwrap();
    tick(&mut g, 40);
    assert!(
        find_body(&g, "Tin Pin A").pose.y_axis.y < 0.7,
        "demo Tin Pin A should knock over"
    );

    // Every loose custom body renders in foreground with shadow/design registration.
    let view = g.view();
    for name in ["Wooden Top", "Tin Pin A", "Tin Pin B", "Timber Block"] {
        let mid = find_body(&g, name).custom.as_ref().unwrap().mesh_id;
        let (&key, _) = view
            .foreground
            .opaque
            .iter()
            .find(|(k, _)| matches!(k, Shape::Moving(id, _, false) if *id == mid))
            .unwrap_or_else(|| panic!("{name} missing from foreground batch"));
        assert!(view.foreground.designs.contains(&key));
    }

    // Undo cleanly removes all 4 loose props.
    g.replay_edit(false, true).unwrap();
    for name in ["Wooden Top", "Tin Pin A", "Tin Pin B", "Timber Block"] {
        assert!(!g.world.bodies.iter().any(|b| b.prop.name() == name));
    }
}

#[test]
fn loose_body_to_body_collision_knocks_pin_and_rejects_coplanar_hull() {
    // Coplanar point cloud is rejected cleanly by the Jolt convex-hull check.
    let flat = [
        vec3(0., 0., 0.),
        vec3(0.2, 0., 0.),
        vec3(0.2, 0., 0.2),
        vec3(0., 0., 0.2),
    ];
    assert!(crate::native::hull_volume(&flat, 0.01).is_none());

    let mut g = room();
    // Roll a fitted brass sphere directly into a standing tin pin in Jolt.
    g.rule(
        &format!(
            "const ball=craft('Roller',15,2,{BALL_PARTS});
             loose(ball,{{collider:'sphere',mass:1.6,velocity:[3.4,0,0],friction:0.35}});
             const pin=craft('TargetPin',15.65,2,{PIN_PARTS});
             loose(pin,{{mass:0.35,restitution:0.25}});"
        ),
        0,
    )
    .unwrap();
    let pin0 = find_body(&g, "TargetPin").pose.w_axis.truncate();
    tick(&mut g, 45);
    let pin1 = find_body(&g, "TargetPin").pose;
    assert!(
        pin1.w_axis.truncate().distance(pin0) > 0.25 && pin1.y_axis.y < 0.7,
        "rolling sphere should collide with and topple the tin pin: pos={:?} up={:.3}",
        pin1.w_axis.truncate(),
        pin1.y_axis.y
    );

    // Walking the player into a loose prop nudges it via Jolt's kinematic capsule.
    let mut g2 = room();
    g2.rule(
        &format!(
            "const p=craft('KickBlock',15,2,[{SMALL_BLOCK}]); loose(p,{{mass:0.5,friction:0.35}});"
        ),
        0,
    )
    .unwrap();
    tick(&mut g2, 10);
    let before = find_body(&g2, "KickBlock").pose.w_axis.truncate();
    g2.camera.p = vec2(15., 2.65);
    g2.cut_camera();
    tick(&mut g2, 3);
    for _ in 0..24 {
        g2.camera.p.y -= 0.04;
        g2.tick();
    }
    let after = find_body(&g2, "KickBlock").pose.w_axis.truncate();
    assert!(
        after.distance(before) > 0.15,
        "player capsule should physically bump loose prop: before={before:?} after={after:?}"
    );
}

#[test]
fn sequential_buildhere_reserves_loose_bodies_and_rejects_loosening_active_support() {
    let mut g = room();
    g.camera.p = vec2(0., 3.2);
    g.camera.yaw = 0.;
    g.cut_camera();

    // Two sequential floor buildHere + loose rules must pick distinct spots and stay calm.
    g.rule(
        &format!("loose(buildHere('Pin1',[{SMALL_BLOCK}]))"),
        0,
    )
    .unwrap();
    g.rule(
        &format!("loose(buildHere('Pin2',[{SMALL_BLOCK}]))"),
        0,
    )
    .unwrap();
    let p1 = g.mood.props.iter().find(|p| p.name() == "Pin1").unwrap().at();
    let p2 = g.mood.props.iter().find(|p| p.name() == "Pin2").unwrap().at();
    assert!(
        p1.distance(p2) > 0.18,
        "sequential floor loose buildHere must not overlap: p1={p1:?}, p2={p2:?}"
    );
    let pos1_0 = find_body(&g, "Pin1").pose.w_axis.truncate();
    let pos2_0 = find_body(&g, "Pin2").pose.w_axis.truncate();
    tick(&mut g, 25);
    assert!(
        find_body(&g, "Pin1").pose.w_axis.truncate().distance(pos1_0) < 0.05
            && find_body(&g, "Pin2").pose.w_axis.truncate().distance(pos2_0) < 0.05,
        "sequential floor loose builds must not interpenetrate or explode"
    );

    // Two sequential tabletop buildHere + loose rules on table.1 must pick distinct spots.
    point(&mut g, vec2(-6.55, -2.2), vec3(-6.55, 0.85, -4.85));
    g.rule(
        &format!("loose(buildHere('Cup1',[{SMALL_BLOCK}],{{on:'table.1'}}))"),
        0,
    )
    .unwrap();
    g.rule(
        &format!("loose(buildHere('Cup2',[{SMALL_BLOCK}],{{on:'table.1'}}))"),
        0,
    )
    .unwrap();
    let c1 = g.mood.props.iter().find(|p| p.name() == "Cup1").unwrap().at();
    let c2 = g.mood.props.iter().find(|p| p.name() == "Cup2").unwrap().at();
    assert!(
        c1.distance(c2) > 0.18,
        "sequential tabletop loose buildHere must not overlap: c1={c1:?}, c2={c2:?}"
    );
    let cup1_y0 = body_origin(find_body(&g, "Cup1")).y;
    let cup2_y0 = body_origin(find_body(&g, "Cup2")).y;
    tick(&mut g, 25);
    assert!(
        (body_origin(find_body(&g, "Cup1")).y - cup1_y0).abs() < 0.04
            && (body_origin(find_body(&g, "Cup2")).y - cup2_y0).abs() < 0.04,
        "sequential tabletop loose builds must settle calmly on table"
    );

    // Turning a stationary prop loose while another prop rests on it must be rejected.
    let mut g2 = room();
    g2.camera.p = vec2(0., 3.2);
    g2.camera.yaw = 0.;
    g2.cut_camera();
    g2.rule(
        &format!(
            "const pad=buildHere('Pad',[box('wood',[0,0.1,0],[0.5,0.2,0.5])]);
             buildHere('Topper',[{SMALL_BLOCK}],{{on:pad}});"
        ),
        0,
    )
    .unwrap();
    let err = g2
        .rule("loose(w.props.find(p=>p.design?.name==='Pad'))", 0)
        .unwrap_err();
    assert!(
        err.to_string().contains("Move supported objects off"),
        "expected support-blocking error, got: {err}"
    );

    // Making BOTH the topper and the pad loose together is allowed (stacked dynamic bodies).
    g2.rule(
        "loose(w.props.find(p=>p.design?.name==='Topper')); loose(w.props.find(p=>p.design?.name==='Pad'));",
        0,
    )
    .unwrap();
    assert!(find_body(&g2, "Pad").custom.is_some());
    assert!(find_body(&g2, "Topper").custom.is_some());
}

#[test]
fn sphere_collider_rejects_nonspherical_shapes_and_guards_base_contact() {
    let mut g = room();

    // Flat card, cube, and tall cylinder must be rejected for collider:'sphere'.
    for bad in [
        "loose(craft('Card',15,2,[box('wood',[0,0.002,0],[0.25,0.004,0.20],0)]),{collider:'sphere'})",
        "loose(craft('Cube',15,2,[box('wood',[0,0.12,0],[0.24,0.24,0.24])]),{collider:'sphere'})",
        "loose(craft('Pillar',15,2,[oval('brass',[0,0.15,0],[0.12,0.30,0.12])]),{collider:'sphere'})",
    ] {
        let err = g.rule(bad, 0).unwrap_err().to_string();
        assert!(
            err.contains("roughly spherical"),
            "expected sphericity rejection for {bad}, got: {err}"
        );
    }

    // Coplanar/degenerate hull error must NOT suggest collider:'sphere'.
    let flat_err = g
        .rule(
            "loose(craft('Flat',15,2,[box('wood',[0,0.002,0],[0.25,0.004,0.20],0)]))",
            0,
        )
        .unwrap_err()
        .to_string();
    assert!(
        !flat_err.contains("sphere"),
        "hull error should not suggest sphere: {flat_err}"
    );

    // Slightly oblate valid sphere spawns with bottom >= floor and does not violently eject.
    g.rule(
        "loose(craft('Pebble',15,2,[oval('brass',[0,0.11,0],[0.24,0.22,0.24])]),{collider:'sphere'})",
        0,
    )
    .unwrap();
    let b0 = find_body(&g, "Pebble");
    let r = b0.custom.as_ref().unwrap().sphere_radius.unwrap();
    assert!(
        b0.pose.w_axis.y - r >= -1e-4,
        "sphere collider bottom must not penetrate floor: y={}, r={}",
        b0.pose.w_axis.y,
        r
    );
    tick(&mut g, 20);
    let y1 = find_body(&g, "Pebble").pose.w_axis.y;
    assert!(
        (y1 - r).abs() < 0.02,
        "valid slightly oblate sphere must settle calmly without launching: y={y1}, r={r}"
    );
}

#[test]
fn loose_hit_selects_translucent_props_and_depth_sorts_front_face() {
    let mut g = room();
    g.rule(
        "loose(craft('Crystal',15,2,[oval('glass',[0,0.12,0],[0.24,0.24,0.24])]),{collider:'sphere'})",
        0,
    )
    .unwrap();

    // Translucent glass loose prop must be selectable via loose_hit and Aim, while opaque sight sees through.
    let start = vec3(15., 0.12, 3.2);
    let end = vec3(15., 0.12, 1.0);
    let (_, picked) = g
        .world
        .loose_hit(start, end)
        .expect("translucent loose prop must be picked by loose_hit");
    assert_eq!(picked.unwrap().name(), "Crystal");
    assert!(
        g.world.clear_ray(start, end),
        "translucent glass should not block opaque clear_ray"
    );

    // Depth-ordering check: back part authored BEFORE front part in a custom prop,
    // with a second body positioned between them. Front face must win!
    g.rule(
        "loose(craft('Split',17,2,[
            box('wood',[0,0.12,-0.25],[0.20,0.24,0.10]),
            box('wood',[0,0.02,0],[0.20,0.04,0.50]),
            box('wood',[0,0.12,0.25],[0.20,0.24,0.10])
         ]));
         loose(craft('Middle',17,2,[box('brass',[0,0.07,0],[0.14,0.14,0.14])]));",
        0,
    )
    .unwrap();
    let (_, nearest) = g
        .world
        .loose_hit(vec3(17., 0.10, 3.2), vec3(17., 0.10, 1.0))
        .expect("expected hit on Split front face");
    assert_eq!(
        nearest.unwrap().name(),
        "Split",
        "nearest front face of Split must beat Middle even though back part is listed first"
    );
}

#[test]
fn radial_blast_inside_aabb_and_self_occlusion() {
    let mut g = room();
    // Off-center custom prop with keep_origin=true: blast inside AABB left of center must push +X.
    g.rule(
        "const p=craft('Off',15,2,[box('wood',[0.3,0.12,0],[0.24,0.24,0.24])]);
         p.design.keep_origin=true;
         loose(p,{mass:0.5,friction:0.2});",
        0,
    )
    .unwrap();
    tick(&mut g, 5);
    let x0 = find_body(&g, "Off").pose.w_axis.x;
    g.rule("blast({x:15.19,y:0.12,z:2},1.2,1.2)", 0).unwrap();
    tick(&mut g, 15);
    let x1 = find_body(&g, "Off").pose.w_axis.x;
    assert!(
        x1 > x0 + 0.1,
        "blast inside left side of Off AABB must push +X away from blast: x0={x0:.3}, x1={x1:.3}"
    );

    // Centered cube: blast near bottom inside AABB must push +Y (upward), not downward into floor.
    let mut g2 = room();
    g2.rule(
        "const c=craft('UpCube',15,2,[box('wood',[0,0.12,0],[0.24,0.24,0.24])]);
         loose(c,{mass:0.4});",
        0,
    )
    .unwrap();
    tick(&mut g2, 5);
    let y0 = find_body(&g2, "UpCube").pose.w_axis.y;
    g2.rule("blast({x:15,y:0.02,z:2},1.2,1.4)", 0).unwrap();
    tick(&mut g2, 6);
    let y1 = find_body(&g2, "UpCube").pose.w_axis.y;
    assert!(
        y1 > y0 + 0.05,
        "blast near floor inside cube AABB must lift cube upward: y0={y0:.3}, y1={y1:.3}"
    );

    // Irregular L-shaped prop: directed impulse hitting its face must not be self-occluded by clear_impulse.
    let mut g3 = room();
    g3.rule(
        "const l=craft('Overhang',15,2,[
            box('wood',[0,0.06,0],[0.24,0.12,0.24]),
            box('wood',[0,0.18,0.08],[0.24,0.12,0.08])
         ]);
         loose(l,{mass:0.4,friction:0.25});",
        0,
    )
    .unwrap();
    tick(&mut g3, 5);
    let z0 = find_body(&g3, "Overhang").pose.w_axis.z;
    g3.rule(
        "impulse({x:15,y:0.18,z:2.35},1.2,0.9,[0,0,-1])",
        0,
    )
    .unwrap();
    tick(&mut g3, 25);
    let z1 = find_body(&g3, "Overhang").pose.w_axis.z;
    assert!(
        z1 < z0 - 0.15,
        "irregular loose prop must not self-occlude directed impulse: z0={z0:.3}, z1={z1:.3}"
    );
}

#[test]
fn centered_off_origin_hulls_room_bounds_and_support_immutability() {
    let mut g = room();
    // off-origin hull beyond ±4m local (x=4.2) must succeed because hull points are centered.
    g.rule(
        "const p=craft('Far',10,2,[box('wood',[4.2,0.1,0],[0.2,0.2,0.2])]);
         p.design.keep_origin=true;
         loose(p);",
        0,
    )
    .unwrap();
    let far = find_body(&g, "Far");
    assert!(
        (far.pose.w_axis.x - 14.2).abs() < 0.01,
        "centered hull body should sit at world x=14.2, got {:?}",
        far.pose.w_axis
    );
    assert!(
        (body_origin(far).x - 10.0).abs() < 0.01,
        "render origin should match authored prop x=10.0"
    );

    // scaled off-origin sphere escaping ±24 m hotel bounds must be rejected.
    assert!(
        g.rule(
            "const p=craft('Escape',0,0,[oval('brass',[3.0,0.05,0],[0.1,0.1,0.1])]);
             p.design.keep_origin=true;
             styleProp('Escape',0,0,{scale:8});
             loose(p,{collider:'sphere'});",
            0,
        )
        .is_err(),
        "scaled off-origin sphere escaping hotel walls must be rejected"
    );

    // off-origin loose prop escaping Archive room bounds must be rejected by check_layer_rule.
    let mut archive = Game::new(1737324).unwrap();
    archive.start();
    archive.automatic = false;
    archive.set.present.fill(false);
    archive.set.depth = dream_layers::Depth::Archive;
    let room_bounds = archive.set.room().unwrap().bounds;
    let near_edge_x = room_bounds[2] - 0.5;
    let mid_z = (room_bounds[1] + room_bounds[3]) * 0.5;
    assert!(
        archive
            .rule(
                &format!(
                    "const p=craft('Out',{near_edge_x},{mid_z},[oval('brass',[2.0,0.12,0],[0.24,0.24,0.24])]);
                     p.design.keep_origin=true;
                     loose(p,{{collider:'sphere'}});"
                ),
                0,
            )
            .is_err(),
        "off-origin loose prop escaping bounded layer room must be rejected"
    );

    // buildHere(..., {on: 'table.1'}) + loose() + hiding table.1 in the same rule must fail!
    let mut g2 = room();
    point(&mut g2, vec2(-6.55, -2.2), vec3(-6.55, 0.85, -4.85));
    assert!(
        g2.rule(
            "const c=buildHere('Cup',[box('brass',[0,0.1,0],[0.12,0.2,0.12])],{on:'table.1'});
             loose(c);
             alter('table.1',{hidden:true});",
            0,
        )
        .is_err(),
        "hiding supporting table in the same rule as loose tabletop buildHere must be rejected"
    );
}

#[test]
fn ffi_velocity_caps_graceful_spawn_and_fire_anchor_invalidation() {
    // Jolt FFI rejects excessive velocities and NaN without panicking or asserting.
    let physics = crate::native::Physics::new();
    let tetra = [
        vec3(0., 0., 0.),
        vec3(0.2, 0., 0.),
        vec3(0., 0.2, 0.),
        vec3(0., 0., 0.2),
    ];
    assert!(
        physics
            .hull(
                &tetra,
                0.01,
                vec3(0., 1., 0.),
                glam::Quat::IDENTITY,
                vec3(600., 0., 0.),
                Vec3::ZERO,
                Some(1.0),
                900.,
                0.12,
                18.,
                0.5,
                0.2,
                0.05,
                0.08,
            )
            .is_none(),
        "linear velocity > 500 m/s must be rejected cleanly by FFI"
    );
    assert!(
        physics
            .sphere(
                0.12,
                vec3(0., 1., 0.),
                glam::Quat::IDENTITY,
                Vec3::ZERO,
                vec3(0., 100., 0.),
                1.0,
                0.5,
                0.2,
                0.05,
                0.08,
            )
            .is_none(),
        "angular velocity > 80 rad/s must be rejected cleanly by FFI"
    );

    // CustomBody::spawn returns None instead of panicking on unvalidated Prop.
    let mut bad = crate::data::Prop::new("custom", 0., 0.);
    bad.loose = Some(crate::dynamics::loose::LooseSpec::default());
    assert!(crate::dynamics::loose::CustomBody::spawn(&physics, &bad, &[]).is_none());

    // Fire mark on a loose custom prop does not hover in mid-air if design shrinks in place.
    let mut g = room();
    g.rule(
        "const p=craft('Tower',15,2,[box('wood',[0,0.35,0],[0.24,0.70,0.24])]);
         loose(p,{mass:2.0});",
        0,
    )
    .unwrap();
    tick(&mut g, 5);
    let top_hit = g
        .world
        .surface_hit(vec3(15., 1.2, 2.), Vec3::NEG_Y, 1.0)
        .expect("should hit top of Tower");
    let anchor = top_hit.2;
    let instance = g
        .mood
        .props
        .iter()
        .find(|p| p.name() == "Tower")
        .unwrap()
        .instance
        .clone();
    assert!(g.world.surface_on(&anchor, Some(&instance)).is_some());

    // Recoloring replaces the body with identical geometry -> flame stays attached!
    g.rule("styleProp('Tower',15,2,{color:0xaa3322})", 0).unwrap();
    assert!(
        g.world.surface_on(&anchor, Some(&instance)).is_some(),
        "recoloring same geometry should preserve surface anchor"
    );

    // Replacing design with a 0.1m pebble in place invalidates the old y=0.7m anchor!
    g.rule(
        "const p=w.props.find(q=>q.design?.name==='Tower');
         p.design.parts=[box('wood',[0,0.05,0],[0.1,0.1,0.1])];",
        0,
    )
    .unwrap();
    assert!(
        g.world.surface_on(&anchor, Some(&instance)).is_none(),
        "shrunk loose prop must invalidate old top flame anchor rather than hovering in mid-air"
    );
}

#[test]
fn round_table_diagonal_drop_vs_staying_on_edge() {
    let mut g = room();
    // Clear banquet chairs around table.1 so diagonal drops reach the floor
    // unobstructed (chairs sit right at the 45° diagonal at r=1.47 m).
    g.rule("alter('chair',{hidden:true})", 0).unwrap();
    let table = g.hotel.fixtures.get("table.1").unwrap();
    assert_eq!(table.solids.len(), 1);
    let table_solid = g.hotel.solids[table.solids.start];
    assert!(
        table_solid.radius > 1.1 && table_solid.radius < 1.2,
        "round table solid should carry circular rim radius, got {}",
        table_solid.radius
    );
    let center = table_solid.center.xz();
    let top = table_solid.top();
    let diag = vec2(1., 1.).normalize();

    // 1) Loose block placed diagonally near the rim (inside the visual circular
    //    edge) stays calmly on the tabletop.
    let on_edge = center + diag * (table_solid.radius - 0.12);
    // 2) Loose block placed in the former invisible square corner (|dx|,|dz| < 1.20
    //    but r > table_solid.radius) drops straight to the floor instead of floating.
    let corner_air = center + vec2(0.95, 0.95);
    assert!(corner_air.distance(center) > table_solid.radius + 0.1);
    g.rule(
        &format!(
            "const edge=craft('EdgeBlock',{},{},[box('wood',[0,0.07,0],[0.14,0.14,0.14])]);
             styleProp('EdgeBlock',{},{},{{lift:{top}}});
             loose(edge,{{mass:2.0,friction:0.45}});
             const air=craft('CornerAir',{},{},[box('wood',[0,0.07,0],[0.14,0.14,0.14])]);
             styleProp('CornerAir',{},{},{{lift:{top}}});
             loose(air,{{mass:0.4,friction:0.45}});",
            on_edge.x,
            on_edge.y,
            on_edge.x,
            on_edge.y,
            corner_air.x,
            corner_air.y,
            corner_air.x,
            corner_air.y,
        ),
        0,
    )
    .unwrap();

    tick(&mut g, 75);
    let edge_rest = body_origin(find_body(&g, "EdgeBlock"));
    let corner_fallen = body_origin(find_body(&g, "CornerAir"));
    assert!(
        (edge_rest.y - top).abs() < 0.04,
        "block inside circular diagonal rim must stay on tabletop (top={top:.3}): {edge_rest:?}"
    );
    assert!(
        corner_fallen.y < 0.08,
        "block above square corner outside round rim must fall to floor: {corner_fallen:?}"
    );

    // 3) Pushing the edge block gently outward along the 45° diagonal drops it
    //    below tabletop height while STILL inside the old square AABB footprint
    //    (|dx|, |dz| < 1.20), then lands cleanly on the floor.
    let push_origin = edge_rest + vec3(-diag.x * 0.06, 0.07, -diag.y * 0.06);
    g.rule(
        &format!(
            "impulse({{x:{},y:{},z:{}}},0.11,0.5,[{},0,{}])",
            push_origin.x, push_origin.y, push_origin.z, diag.x, diag.y
        ),
        0,
    )
    .unwrap();
    let mut dropped_in_old_square_corner = false;
    for _ in 0..120 {
        g.tick();
        let p = body_origin(find_body(&g, "EdgeBlock"));
        let rel = (p.xz() - center).abs();
        if rel.x < 1.15 && rel.y < 1.15 && p.xz().distance(center) > table_solid.radius && p.y < top - 0.15 {
            dropped_in_old_square_corner = true;
        }
    }
    let edge_after = body_origin(find_body(&g, "EdgeBlock"));
    assert!(
        dropped_in_old_square_corner && edge_after.y < 0.12,
        "diagonally pushed block must drop inside old square AABB corner and land on floor: dropped_in_corner={dropped_in_old_square_corner}, end={edge_after:?}"
    );

    // 4) Moved, rotated (yaw=45), and scaled user-created table obeys the same
    //    circular rim without any special coordinates.
    let mut g2 = room();
    g2.rule(
        "create('table',15,2); styleProp('table',15,2,{yaw:45,scale:0.85});",
        0,
    )
    .unwrap();
    let prop_range = g2.hotel.prop_solids.last().unwrap().clone();
    assert_eq!(prop_range.len(), 1);
    let s2 = g2.hotel.solids[prop_range.start];
    let c2 = s2.center.xz();
    let top2 = s2.top();
    let inside2 = c2 + diag * (s2.radius - 0.12);
    let outside2 = c2 + diag * (s2.radius + 0.14);
    g2.rule(
        &format!(
            "const a=craft('ScaledEdge',{},{},[box('wood',[0,0.06,0],[0.12,0.12,0.12])]);
             styleProp('ScaledEdge',{},{},{{lift:{top2}}});
             loose(a,{{mass:0.4,friction:0.45}});
             const b=craft('ScaledDrop',{},{},[box('wood',[0,0.06,0],[0.12,0.12,0.12])]);
             styleProp('ScaledDrop',{},{},{{lift:{top2}}});
             loose(b,{{mass:0.4,friction:0.45}});",
            inside2.x,
            inside2.y,
            inside2.x,
            inside2.y,
            outside2.x,
            outside2.y,
            outside2.x,
            outside2.y,
        ),
        0,
    )
    .unwrap();
    tick(&mut g2, 80);
    assert!(
        (body_origin(find_body(&g2, "ScaledEdge")).y - top2).abs() < 0.04,
        "block inside rotated/scaled table rim should stay on tabletop"
    );
    assert!(
        body_origin(find_body(&g2, "ScaledDrop")).y < 0.08,
        "block outside rotated/scaled table rim should drop to floor"
    );
}

#[test]
fn tilted_thin_hull_rejected_while_real_objects_accepted() {
    let mut g = room();

    // Grounded tilted thin sheets/rods pass Design::validate (min Y ≈ 0) and have
    // a large AABB (~0.14-0.21 m per axis), yet must be rejected by oriented thickness.
    for bad in [
        "loose(craft('TiltedCard',15,2,[box('wood',[0,0.072,0],[0.30,0.20,0.002],0,[45,45,0])]))",
        "loose(craft('TiltedWafer',15,2,[box('wood',[0,0.088,0],[0.24,0.24,0.008],0,[45,45,0])]))",
        "loose(craft('TiltedNeedle',15,2,[box('metal',[0,0.078,0],[0.30,0.005,0.005],0,[45,45,45])]))",
    ] {
        let err = g
            .rule(bad, 0)
            .expect_err(&format!("expected thin tilted hull rejection for: {bad}"))
            .to_string();
        assert!(
            err.contains("thickness") && !err.contains("sphere"),
            "unexpected error for {bad}: {err}"
        );
    }

    // Direct FFI hull_metrics reports true face-plane thickness (~0.002 m), not AABB (~0.21 m).
    let rot = glam::Quat::from_euler(glam::EulerRot::XYZ, 45_f32.to_radians(), 45_f32.to_radians(), 0.);
    let mut tilted_card = Vec::with_capacity(8);
    for sx in [-0.15_f32, 0.15] {
        for sy in [-0.10_f32, 0.10] {
            for sz in [-0.001_f32, 0.001] {
                tilted_card.push(rot * vec3(sx, sy, sz));
            }
        }
    }
    let (_, plane_thickness) = crate::native::hull_metrics(&tilted_card, 0.015)
        .expect("finite tilted card still has measurable thickness in FFI");
    assert!(
        (plane_thickness - 0.002).abs() < 5e-4,
        "expected true tilted card thickness ≈0.002 m, got {plane_thickness}"
    );

    // Real tilted and sculpted solid objects (>= 0.012 m true thickness) must pass
    // and settle calmly under Jolt physics.
    g.rule(
        &format!(
            "loose(craft('TiltedBoard',15,2,[box('wood',[0,0.071,0],[0.24,0.18,0.020],0,[45,45,0])]));
             loose(craft('TiltedBevel',16,2,[box('wood',[0,0.060,0],[0.20,0.14,0.028],0.004,[45,30,0])]));
             loose(craft('RealTop',17,2,{TOP_PARTS}));
             loose(craft('RealPin',18,2,{PIN_PARTS}));"
        ),
        0,
    )
    .unwrap();
    tick(&mut g, 60);
    for name in ["TiltedBoard", "TiltedBevel", "RealTop", "RealPin"] {
        let pos = find_body(&g, name).pose.w_axis.truncate();
        assert!(
            pos.is_finite() && pos.y > -0.02 && pos.y < 0.4,
            "real loose object '{name}' should settle calmly on floor: {pos:?}"
        );
    }
}

#[test]
fn sleepers_wake_after_fixed_changes() {
    // 1) Direct Jolt world test: removing a static support wakes a sleeping dynamic
    //    body resting on it without disturbing a distant sleeping body.
    //    Keep shelves away from the player capsule at (0, 0).
    let sim = crate::native::Physics::new();
    let shelf1 = sim.cuboid(vec3(2., 0.95, 0.), vec3(0.6, 0.1, 0.6), false);
    let shelf2 = sim.cuboid(vec3(8., 0.95, 0.), vec3(0.6, 0.1, 0.6), false);
    let prop1 = sim.cuboid(vec3(2., 1.12, 0.), vec3(0.2, 0.2, 0.2), true);
    let prop2 = sim.cuboid(vec3(8., 1.12, 0.), vec3(0.2, 0.2, 0.2), true);

    for _ in 0..180 {
        sim.step(1. / 60., Vec2::ZERO, 0.);
    }
    let y1_sleep = sim.pose(prop1).w_axis.y;
    let y2_sleep = sim.pose(prop2).w_axis.y;
    assert!(
        (y1_sleep - 1.10).abs() < 0.03 && (y2_sleep - 1.10).abs() < 0.03,
        "props should rest on shelves: y1={y1_sleep}, y2={y2_sleep}"
    );
    for _ in 0..10 {
        sim.step(1. / 60., Vec2::ZERO, 0.);
    }
    assert!((sim.pose(prop1).w_axis.y - y1_sleep).abs() < 1e-4);

    // Remove shelf1 only (no gravity() call, no impulse()).
    sim.remove(shelf1);
    for _ in 0..60 {
        sim.step(1. / 60., Vec2::ZERO, 0.);
    }
    assert!(
        sim.pose(prop1).w_axis.y < 0.25,
        "sleeping body must wake and fall when its static support is removed: y={}",
        sim.pose(prop1).w_axis.y
    );
    assert!(
        (sim.pose(prop2).w_axis.y - y2_sleep).abs() < 1e-3,
        "distant sleeping body should remain resting on shelf2"
    );
    sim.remove(shelf2);

    // 2) Full Game test: sleeping loose prop on a chair seat wakes and drops to the
    //    floor when the chair tips underneath via move_fixed, even when the chair
    //    impulse is strictly out of range of the loose prop.
    let mut g = room();
    let chair = g.hotel.fixtures.get("chair.19").unwrap().clone();
    let seat_solid = g.hotel.solids[chair.solids.clone()]
        .iter()
        .copied()
        .min_by(|a, b| a.top().total_cmp(&b.top()))
        .expect("chair seat solid");
    let seat_xy = seat_solid.center.xz();
    let seat_top = seat_solid.top();
    assert!(
        seat_top > 0.35 && seat_top < 0.65,
        "unexpected chair seat height: {seat_top}"
    );

    g.rule(
        &format!(
            "const cup=craft('ChairSleeper',{},{},[box('wood',[0,0.06,0],[0.14,0.12,0.14])]);
             styleProp('ChairSleeper',{},{},{{lift:{seat_top}}});
             loose(cup,{{mass:0.4,friction:0.55}});",
            seat_xy.x, seat_xy.y, seat_xy.x, seat_xy.y
        ),
        0,
    )
    .unwrap();

    // Let Jolt settle and sleep the prop on the chair seat (~3 s).
    tick(&mut g, 180);
    let sleep_pos = body_origin(find_body(&g, "ChairSleeper"));
    assert!(
        (sleep_pos.y - seat_top).abs() < 0.05,
        "prop should settle onto chair seat (top={seat_top:.3}): {sleep_pos:?}"
    );
    tick(&mut g, 10);
    assert!(
        body_origin(find_body(&g, "ChairSleeper")).distance(sleep_pos) < 1e-4,
        "prop should be completely still (sleeping) before chair moves"
    );

    let back_solid = g.hotel.solids[chair.solids.clone()]
        .iter()
        .copied()
        .max_by(|a, b| a.top().total_cmp(&b.top()))
        .expect("chair backrest solid");
    // Strike the top of the backrest away from table.3 (+X) with radius 0.25 m
    // — strictly above the sleeping prop (top y ≈ seat_top + 0.12) so push_loose
    // cannot reach it directly. The chair tips away via move_fixed.
    let strike_y = back_solid.top() - 0.04;
    assert!(
        strike_y - (sleep_pos.y + 0.12) > 0.26,
        "impulse must be strictly out of range of sleeping prop: strike_y={strike_y}, sleep_top={}",
        sleep_pos.y + 0.12
    );
    g.rule(
        &format!(
            "impulse({{x:{},y:{strike_y},z:{}}},2.2,0.25,[1,0,0])",
            back_solid.center.x, back_solid.center.z
        ),
        0,
    )
    .unwrap();
    assert!(
        g.hotel
            .fixtures
            .get("chair.19")
            .unwrap()
            .patch
            .fall
            .is_some(),
        "chair.19 should begin toppling from backrest impulse"
    );

    tick(&mut g, 100);
    assert!(
        g.hotel.fixtures.get("chair.19").unwrap().transform.y_axis.y.abs() < 0.1,
        "chair.19 should finish tipping onto its side"
    );
    let final_pos = body_origin(find_body(&g, "ChairSleeper"));
    assert!(
        final_pos.y < 0.15,
        "sleeping prop on moving chair must wake and fall via move_fixed, got {final_pos:?}"
    );
}



#[test]
fn a_moving_lamp_keeps_its_pose_and_momentum_through_repaint_and_undo() {
    let mut g = room();
    g.rule(
        "const p=craft('Lantern',15,2,[box('wood',[0,.12,0],[.24,.24,.24]),
          lit(oval('glass#ffd28a',[0,.26,0],[.04,.04,.04]),2.5)]);
          loose(p,{mass:.4,velocity:[2.5,0,0],friction:.05});
          interact(p,{label:'Check', onUse:'self.state = self.x>15.45 && self.y>0 && self.z>1.9 ? 1 : 0'});",0
    ).unwrap();
    tick(&mut g,30);
    let b = find_body(&g,"Lantern");
    let (id,pose)=(b.id,b.pose);
    let at=b.center();
    let vel=g.world.engine.velocity(id);
    assert!(at.x>15.45 && vel.0.x>0.1);
    let mesh=b.custom.as_ref().unwrap().mesh_id;
    assert_eq!(g.world.location(&b.prop),Some(at));
    let facts:serde_json::Value=serde_json::from_str(&g.world_brief()).unwrap();
    let item=facts["props"].as_array().unwrap().iter().find(|p|p["name"]=="Lantern").unwrap();
    let sent:[f32;3]=serde_json::from_value(item["live"].clone()).unwrap();
    assert!(Vec3::from_array(sent).abs_diff_eq(at,0.0051));
    g.rule("const p=nearestProp('Lantern',15,2);if(positionOf(p).x<15.45)throw Error('stale position');
         styleProp('Lantern',15,2,{color:0x32c2d8,glow:6})",0).unwrap();
    assert_ne!(find_body(&g,"Lantern").custom.as_ref().unwrap().mesh_id,mesh);
    for redo in [false,true]{
        g.replay_edit(redo,true).unwrap();
        let b=find_body(&g,"Lantern");
        assert_eq!(b.id,id);
        assert_eq!(b.pose,pose);
        assert_eq!(g.world.engine.velocity(id),vel);
        assert_eq!(b.prop.finish.glow,redo.then_some(6.));
    }
    point(&mut g,at.xz()+vec2(0.,1.1),at);
    assert!(g.use_mechanism());
    let lamp = g.mood.props.iter().find(|p|p.name()=="Lantern").unwrap();
    assert_eq!(lamp.mechanism.as_ref().unwrap().state,1);
}

#[test]
fn failed_creation_preserves_all_prior_rigid_bodies() {
    let mut g = room();
    g.rule(&format!("loose(craft('Moving',15,2,[{SMALL_BLOCK}]),{{velocity:[1,0,0]}})"),0).unwrap();
    tick(&mut g,15);
    let b=find_body(&g,"Moving");
    let (id,pose,count)=(b.id,b.pose,g.world.bodies.len());
    let mut h=g.staged_hotel(&g.mood);
    let mut other=b.prop.clone();
    other.x=13.;
    let mut bad=crate::data::Prop::new("custom",16.,2.);
    bad.loose=Some(Default::default());
    h.loose=vec![other,bad];
    assert!(g.world.apply(&h,&g.hotel.solids).is_err());
    assert_eq!(g.world.bodies.len(),count);
    let b=find_body(&g,"Moving");
    assert_eq!(b.id,id);
    assert_eq!(b.pose,pose);
    tick(&mut g,1);
    assert!(find_body(&g,"Moving").pose.w_axis.x>pose.w_axis.x);
}

#[test]
fn duplicate_names_follow_live_positions_and_click_keeps_the_hit_identity() {
    let mut g=room();
    g.rule(&format!(r#"for(const x of [15,17])loose(craft("Tile",x,2,[{SMALL_BLOCK}]));
         wield("Pincer",[rod("gold",[[0,0,0],[0,.22,0]],.015)],"removeProp('Tile',hit.x,hit.z)")"#),0).unwrap();
    for b in &mut g.world.bodies {
        if b.prop.name()=="Tile" {
            assert!(g.world.engine.teleport(b.id,vec3(32.-b.prop.x,0.09,2.),glam::Quat::IDENTITY,Vec3::ZERO,Vec3::ZERO));
        }
    }
    tick(&mut g,5);
    g.rule("if(nearestProp('Tile',15,2).x!==17)throw Error('wrong tile');styleProp('Tile',15,2,{color:0xbb5555})",0).unwrap();
    let b=g.world.bodies.iter().find(|b|b.prop.name()=="Tile"&&b.prop.finish.color.is_some()).unwrap();
    assert_eq!(b.prop.x,17.);
    let center=b.center();
    assert!((center.x-15.).abs()<0.01);
    point(&mut g,center.xz()+vec2(0.,1.15),center);
    g.use_equipment();
    let remaining:Vec<_>=g.world.bodies.iter().filter(|b|b.prop.name()=="Tile").map(|b|b.prop.x).collect();
    assert_eq!(remaining,[15.]);
}

#[test]
fn a_loose_lamp_is_a_target_even_when_all_its_faces_emit_light() {
    let mut g=room();
    g.rule(r#"const p=loose(craft('Orb',15,2,[lit(oval('glass',[0,.12,0],[.24,.24,.24]),2.5)]),{collider:'sphere'});
        interact(p,{label:'Tap orb', onUse:'self.state++'})"#,0).unwrap();
    let center=find_body(&g,"Orb").center();
    let eye=center+Vec3::Z;
    let (_,prop)=g.world.loose_hit(eye,center).unwrap();
    assert_eq!(prop.unwrap().name(),"Orb");
    point(&mut g,center.xz()+vec2(0.,1.1),center);
    assert_eq!(g.mechanism_label(),Some("Tap orb"));
    assert!(g.use_mechanism());
    assert!(g.world.surface_hit(eye,Vec3::NEG_Z,1.2).is_some());
}

#[test]
fn switching_off_a_lamp_can_merge_its_ray_query_batches() {
    let mut g=room();
    g.rule("loose(craft('Lamp',15,2,[box('wood',[0,.1,0],[.2,.2,.2]),
            lit(box('wood',[0,.24,0],[.1,.08,.10]),2)]))",0).unwrap();
    let from=vec3(15.,0.24,3.);
    for glow in [0,3,0]{
        g.rule(&format!("styleProp('Lamp',15,2,{{glow:{glow}}})"),0).unwrap();
        let (_,prop)=g.world.loose_hit(from,from-Vec3::Z).unwrap();
        assert_eq!(prop.unwrap().name(),"Lamp");
        assert!(!g.world.clear_ray(from,from-Vec3::Z));
    }
}

#[test]
fn a_pointed_edit_uses_the_moving_address_at_submission_even_after_a_swap() {
    let mut g=room();
    g.rule(&format!("for(const x of [15,17])loose(craft('Twin',x,2,[{SMALL_BLOCK}]))"),0).unwrap();
    let place=|g:&mut Game, swapped:bool| {
        for b in &mut g.world.bodies {
            if b.prop.name()=="Twin" {
                let x=if (b.prop.x==15.)==swapped {17.125}else{15.125};
                assert!(g.world.engine.teleport(b.id,vec3(x,0.085,2.),glam::Quat::IDENTITY,Vec3::ZERO,Vec3::ZERO));
            }
        }
        tick(g,1);
    };
    place(&mut g,true);
    point(&mut g,vec2(17.125,3.1),vec3(17.125,0.085,2.));
    let aim=crate::persona::Aim::requested(&g,"Repaint this tile").unwrap();
    let mut brief=serde_json::json!({});
    aim.describe(&mut brief);
    assert_eq!(brief["aimedProp"]["x"],17.125);
    place(&mut g,false);
    g.execute_aimed_rule("styleProp('Twin',17.125,2,{color:0xbb5555})",0,None,Some(&aim)).unwrap();
    let tile=g.world.bodies.iter().find(|b|b.prop.name()=="Twin"&&b.prop.finish.color.is_some()).unwrap();
    assert_eq!(tile.prop.x,15.);
}

#[test]
fn an_explicit_lift_can_replace_the_live_body_with_a_stationary_prop() {
    let mut g=room();
    g.rule(&format!("loose(craft('Block',15,2,[{SMALL_BLOCK}]))"),0).unwrap();
    g.rule("loose(nearestProp('Block',15,2),null);styleProp('Block',15,2,{lift:1.5})",0).unwrap();
    let p=g.mood.props.iter().find(|p|p.name()=="Block").unwrap();
    assert_eq!(p.finish.lift,Some(1.5));
}
