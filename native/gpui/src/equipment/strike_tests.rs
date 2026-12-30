use super::opaque_triangles;
use crate::{
    contact::Hit,
    data::{bearing, xz},
    game::Game,
    geometry::Shape,
    hotel::SurfaceOwner,
};
use dream_scenery::TablePart as Part;
use glam::{Mat4, Vec2, Vec3, Vec3Swizzles, vec2, vec3};
use std::sync::Arc;

fn last_table(g: &Game) -> (usize, u32, Mat4) {
    let idx = g.hotel.service.tables.len() - 1;
    let t = &g.hotel.service.tables[idx];
    (idx, t.seed, t.frame)
}

fn fixture_table(g: &Game, id: &str) -> (usize, u32, Mat4) {
    let f_idx = g
        .hotel
        .fixtures
        .all
        .iter()
        .position(|f| f.id == id)
        .unwrap();
    let idx = g.service_table_index(SurfaceOwner::Fixture(f_idx)).unwrap();
    let t = &g.hotel.service.tables[idx];
    (idx, t.seed, t.frame)
}

fn room() -> Game {
    let mut g = Game::new(1737324).unwrap();
    g.start();
    g.automatic = false;
    g
}

fn club(effect: &str) -> String {
    format!(
        r#"wield('Mallet',[
            spindle([0,0,0.1],[0,0,-0.69],[['wood',0,1,0.021]]),
            spindle([-0.12,0,-0.69],[0.12,0,-0.69],[['brass',0,1,0.045]])
        ],{effect},{{length:0.96,grip:[0,0,0.04],muzzle:[0,0,-0.69]}})"#
    )
}

fn long_club(effect: &str) -> String {
    format!(
        r#"wield('Staff',[
            spindle([0,0,0.1],[0,0,-1.25],[['wood',0,1,0.021]]),
            spindle([-0.10,0,-1.25],[0.10,0,-1.25],[['brass',0,1,0.04]])
        ],{effect},{{length:1.45,grip:[0,0,0.04],muzzle:[0,0,-1.25]}})"#
    )
}

fn point(g: &mut Game, eye: Vec2, at: Vec3) {
    g.camera.p = eye;
    let d = at - xz(eye, g.camera.eye);
    g.camera.yaw = bearing(-d.xz());
    g.camera.pitch = (d.y / d.length()).asin();
    g.cut_camera();
}

fn swing_once(g: &mut Game) {
    g.use_equipment();
    for _ in 0..9 {
        g.cycle_equipment();
    }
    for _ in 0..22 {
        g.cycle_equipment();
    }
}

fn tick(g: &mut Game, n: usize) {
    for _ in 0..n {
        g.tick();
    }
}

fn spill_kicks(spill: &crate::hotel::service::Spill) -> Vec<serde_json::Value> {
    serde_json::to_value(spill).unwrap()["kicks"]
        .as_array()
        .unwrap()
        .clone()
}

#[test]
fn physical_swing_moves_only_contacted_chair_and_tips_on_high_strong_blow() {
    let mut g = room();
    g.rule(&club("swing('sweep',0.7)"), 0).unwrap();

    // Place two chairs side by side in the open wing.
    g.rule("create('chair',18,2);create('chair',18.75,2)", 0)
        .unwrap();
    let idx_a = g.mood.props.len() - 2;
    let idx_b = g.mood.props.len() - 1;
    let owner_a = SurfaceOwner::Prop(idx_a);
    let owner_b = SurfaceOwner::Prop(idx_b);
    let frame_a = |g: &Game| g.hotel.surface_frame(owner_a).unwrap();
    let frame_b = |g: &Game| g.hotel.surface_frame(owner_b).unwrap();
    let before_a = frame_a(&g);
    let before_b = frame_b(&g);

    // Medium sweep hits only chair A; adjacent chair B stays completely still.
    g.camera.eye = 1.05;
    point(&mut g, vec2(18., 2.85), vec3(18., 0.55, 2.));
    swing_once(&mut g);
    assert!(g.equipment.struck, "{}", g.speech);
    assert!(g.speech.contains("chair slides"), "{}", g.speech);
    tick(&mut g, 35);

    let after_a = frame_a(&g);
    assert!(
        after_a.w_axis.z < before_a.w_axis.z - 0.20,
        "chair A should slide along -Z: {before_a:?} -> {after_a:?}"
    );
    assert!(after_a.y_axis.y > 0.99, "medium sweep should slide upright");
    assert_eq!(
        frame_b(&g),
        before_b,
        "adjacent untouched chair B must not move"
    );

    // Rebuilding the room preserves the moved chair's pose.
    g.rebuild();
    assert!(frame_a(&g).abs_diff_eq(after_a, 1e-4));

    // Strong high sweep on backrest tips chair B over; strong low sweep on a
    // third chair slides it upright.
    g.rule("create('chair',16,2)", 0).unwrap();
    let idx_c = g.mood.props.len() - 1;
    let owner_c = SurfaceOwner::Prop(idx_c);
    g.rule(&club("swing('sweep',1.6)"), 0).unwrap();

    // High backrest hit on chair B (backrest is at local z = -0.23, y ~ 0.85).
    g.camera.eye = 1.15;
    point(&mut g, vec2(18.75, 1.05), vec3(18.75, 0.84, 1.77));
    swing_once(&mut g);
    assert!(g.speech.contains("chair tips over"), "{}", g.speech);
    tick(&mut g, 40);
    assert!(
        frame_b(&g).y_axis.y.abs() < 0.02,
        "strong high sweep should tip chair B: {:?}",
        frame_b(&g)
    );

    // Low seat-rail hit on chair C slides instead of tipping.
    g.camera.eye = 0.65;
    point(&mut g, vec2(16., 1.10), vec3(16., 0.40, 1.8));
    swing_once(&mut g);
    assert!(g.speech.contains("chair slides"), "{}", g.speech);
    tick(&mut g, 40);
    let after_c = g.hotel.surface_frame(owner_c).unwrap();
    assert!(after_c.w_axis.z > 2.20 && after_c.y_axis.y > 0.99);

    // Built-in banquet fixture chair (chair.19) moves alone while neighbors
    // stay still, with hotel and navigation solids synchronized.
    let mut g_fix = room();
    g_fix.rule(&club("swing('sweep',0.85)"), 0).unwrap();
    let seat19 = g_fix.hotel.fixtures.get("chair.19").unwrap().clone();
    let seat18_before = g_fix.hotel.fixtures.get("chair.18").unwrap().pos;
    let seat20_before = g_fix.hotel.fixtures.get("chair.20").unwrap().pos;
    g_fix.camera.eye = 0.95;
    point(
        &mut g_fix,
        seat19.pos.xz() + vec2(-0.15, 0.68),
        seat19.pos + Vec3::Y * 0.48,
    );
    swing_once(&mut g_fix);
    assert!(g_fix.speech.contains("chair"), "{}", g_fix.speech);
    tick(&mut g_fix, 38);
    let seat19_after = g_fix.hotel.fixtures.get("chair.19").unwrap();
    assert!(
        seat19_after.pos.distance(seat19.pos) > 0.12,
        "chair.19 should move from its spot: {:?} -> {:?}",
        seat19.pos,
        seat19_after.pos
    );
    assert_eq!(
        g_fix.hotel.fixtures.get("chair.18").unwrap().pos,
        seat18_before
    );
    assert_eq!(
        g_fix.hotel.fixtures.get("chair.20").unwrap().pos,
        seat20_before
    );
    for j in seat19.solids.clone() {
        assert_eq!(g_fix.hotel.solids[j].center, g_fix.nav.solids[j].center);
    }
}

#[test]
fn physical_swing_knocks_individual_glass_plate_and_candle_without_scattering_table() {
    let mut g = room();
    g.rule("create('table',18,1.5)", 0).unwrap();
    g.rule(&club("swing('sweep',0.7)"), 0).unwrap();

    let (table_idx, table_seed, table_frame) = last_table(&g);
    let form = dream_scenery::form("table", table_seed).unwrap();
    let items = g.hotel.service.tables[table_idx].items().to_vec();

    // 1. Bare tablecloth between settings glances off with zero spill.
    let table_top = table_frame.transform_point3(Vec3::Y * form.height);
    let open_cloth = table_top + vec3(0.45, 0., 0.);
    g.camera.eye = open_cloth.y + 0.45;
    point(&mut g, open_cloth.xz() + vec2(0.75, 0.), open_cloth);
    swing_once(&mut g);
    assert!(
        g.mood
            .props
            .iter()
            .find(|p| p.asset == "table")
            .unwrap()
            .finish
            .spill
            .is_none(),
        "bare tablecloth strike must not knock settings: {}",
        g.speech
    );

    // 2. Horizontal aim straight through a translucent full wineglass bowl
    //    (where opaque raycast misses the bowl and continues past!).
    let (glass_idx, glass) = items
        .iter()
        .enumerate()
        .find(|(_, it)| matches!(it.part, Part::Glass(true)))
        .unwrap();
    let glass_base = table_frame.transform_point3(glass.at);
    let outward = (glass_base.xz() - table_top.xz()).normalize();
    let bowl_center = glass_base + Vec3::Y * 0.135;
    g.camera.eye = bowl_center.y;
    point(&mut g, bowl_center.xz() + outward * 0.78, bowl_center);
    let rev_before = g.hotel.revision;
    swing_once(&mut g);
    assert!(g.equipment.struck, "glass strike must mark struck");
    assert!(g.speech.contains("glass tips over"), "{}", g.speech);
    assert_eq!(
        g.hotel.layout,
        Some(rev_before),
        "table split must happen in-place without full room rebuild"
    );

    let kicks = spill_kicks(
        g.mood
            .props
            .iter()
            .find(|p| p.asset == "table")
            .unwrap()
            .finish
            .spill
            .as_deref()
            .expect("table should record wineglass kick"),
    );
    assert_eq!(kicks.len(), 1, "only the 1 wineglass should be kicked");
    assert_eq!(kicks[0]["index"].as_u64().unwrap() as usize, glass_idx);
    assert!(
        !kicks[0]["broken"].as_bool().unwrap(),
        "medium sweep tips glass intact"
    );
    let wine_before = g
        .hotel
        .room
        .alpha
        .get(&Shape::Setting(Part::Wine, true))
        .map_or(0, Vec::len);
    assert!(wine_before > 0, "knocked full wineglass must spill wine");

    // Let it settle, then hit that settled glass again with a hard blow to shatter it
    // without duplicating the wine stain.
    tick(&mut g, 140);
    let settled_pose = g
        .service_setting_state(table_idx, glass_idx, false, *glass)
        .expect("settled intact glass must be strikeable again")
        .world_pose;
    let settled_bowl = settled_pose.transform_point3(Vec3::Y * 0.135);
    g.rule(&club("swing('sweep',1.5)"), 0).unwrap();
    g.camera.eye = settled_bowl.y + 0.12;
    point(&mut g, settled_bowl.xz() + vec2(0.65, 0.), settled_bowl);
    let cursor = g.world.service_contact_serial();
    swing_once(&mut g);
    assert!(g.speech.contains("glass shatters"), "{}", g.speech);
    assert_eq!(
        g.world
            .service_contacts_since(cursor)
            .filter(|c| c.shatter)
            .count(),
        1
    );
    let kicks_after = spill_kicks(
        g.mood
            .props
            .iter()
            .find(|p| p.asset == "table")
            .unwrap()
            .finish
            .spill
            .as_deref()
            .unwrap(),
    );
    assert_eq!(kicks_after.len(), 1);
    assert!(kicks_after[0]["broken"].as_bool().unwrap());
    assert!(kicks_after[0].get("start").is_some());
    assert_eq!(
        g.hotel
            .room
            .alpha
            .get(&Shape::Setting(Part::Wine, true))
            .map_or(0, Vec::len),
        wine_before,
        "second hit on already-spilled glass must not duplicate wine"
    );

    // 3. Strike a single plate rim on a fresh table: plate moves, napkin on it
    //    tumbles so it does not hover, and all other 70 items stay untouched.
    let mut g2 = room();
    g2.rule("create('table',18,1.5)", 0).unwrap();
    g2.rule(&club("swing('sweep',0.8)"), 0).unwrap();
    let (t2_idx, _, t2_frame) = last_table(&g2);
    let items2 = g2.hotel.service.tables[t2_idx].items().to_vec();
    let (plate_idx, plate) = items2
        .iter()
        .enumerate()
        .find(|(_, it)| it.part == Part::Plate)
        .unwrap();
    let plate_w = t2_frame.transform_point3(plate.at);
    let rim = plate_w + vec3(0.13, 0.024, 0.);
    let p_out = (plate_w.xz() - t2_frame.w_axis.truncate().xz()).normalize();
    g2.camera.eye = rim.y + 0.45;
    point(&mut g2, rim.xz() + p_out * 0.72, rim);
    swing_once(&mut g2);
    assert!(g2.speech.contains("plate slides"), "{}", g2.speech);
    let kicks2 = spill_kicks(
        g2.mood
            .props
            .iter()
            .find(|p| p.asset == "table")
            .unwrap()
            .finish
            .spill
            .as_deref()
            .unwrap(),
    );
    assert!(
        kicks2
            .iter()
            .any(|k| k["index"].as_u64().unwrap() as usize == plate_idx)
    );
    assert!(
        kicks2.len() <= 2,
        "only struck plate (+ resting napkin) should move, got {}",
        kicks2.len()
    );

    // 4. Strike a single lit candle on built-in table.3: only that candle moves
    //    and the table's candle lamp dims in place.
    let mut g3 = room();
    g3.rule(&club("swing('sweep',0.85)"), 0).unwrap();
    let (t3_idx, _, t3_frame) = fixture_table(&g3, "table.3");
    let items3 = g3.hotel.service.tables[t3_idx].items().to_vec();
    let (candle_idx, candle) = items3
        .iter()
        .enumerate()
        .find(|(_, it)| matches!(it.part, Part::Candle(_, true)))
        .unwrap();
    let candle_w = t3_frame.transform_point3(candle.at) + Vec3::Y * 0.14;
    let c_out = (candle_w.xz() - t3_frame.w_axis.truncate().xz()).normalize();
    let lamp_idx = g3
        .hotel
        .lamps
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            a.at.distance_squared(t3_frame.w_axis.truncate())
                .total_cmp(&b.at.distance_squared(t3_frame.w_axis.truncate()))
        })
        .unwrap()
        .0;
    let lamp_before = g3.hotel.lamps[lamp_idx].intensity;
    g3.camera.eye = candle_w.y + 0.35;
    point(&mut g3, candle_w.xz() + c_out * 0.85, candle_w);
    swing_once(&mut g3);
    assert!(g3.speech.contains("candle topples"), "{}", g3.speech);
    let kicks3 = spill_kicks(
        g3.hotel
            .fixtures
            .get("table.3")
            .unwrap()
            .patch
            .spill
            .as_deref()
            .unwrap(),
    );
    assert_eq!(kicks3.len(), 1);
    assert_eq!(kicks3[0]["index"].as_u64().unwrap() as usize, candle_idx);
    assert!(
        g3.hotel.lamps[lamp_idx].intensity.length() < lamp_before.length() * 0.85,
        "knocking a lit candle must dim the table lamp in place: {:?} -> {:?}",
        lamp_before,
        g3.hotel.lamps[lamp_idx].intensity
    );
}

#[test]
fn no_through_cover_through_table_or_out_of_reach_hits() {
    // 1. Wall blocks a chair behind it.
    let mut g = room();
    g.rule("create('chair',18,2);create('wall',18,2.45)", 0)
        .unwrap();
    g.rule(&club("swing('sweep',1.2)"), 0).unwrap();
    let chair_idx = g.mood.props.len() - 2;
    let chair_before = g
        .hotel
        .surface_frame(SurfaceOwner::Prop(chair_idx))
        .unwrap();
    g.camera.eye = 1.05;
    point(&mut g, vec2(18., 2.95), vec3(18., 0.6, 2.));
    swing_once(&mut g);
    assert!(g.speech.contains("glances off"), "{}", g.speech);
    tick(&mut g, 25);
    assert_eq!(
        g.hotel
            .surface_frame(SurfaceOwner::Prop(chair_idx))
            .unwrap(),
        chair_before
    );

    // 2. Wall blocks a wineglass behind it.
    let mut g2 = room();
    g2.rule("create('table',18,1.5)", 0).unwrap();
    let (t_idx, _, t_frame) = last_table(&g2);
    let items = g2.hotel.service.tables[t_idx].items().to_vec();
    let (_, glass) = items
        .iter()
        .enumerate()
        .find(|(_, it)| matches!(it.part, Part::Glass(true)))
        .unwrap();
    let glass_w = t_frame.transform_point3(glass.at) + Vec3::Y * 0.135;
    let out = (glass_w.xz() - t_frame.w_axis.truncate().xz()).normalize();
    let wall_xz = glass_w.xz() + out * 0.40;
    let wall_yaw = out.x.atan2(out.y).to_degrees();
    g2.rule(
        &format!(
            "create('wall',{:.3},{:.3});styleProp('wall',{:.3},{:.3},{{yaw:{:.2}}})",
            wall_xz.x, wall_xz.y, wall_xz.x, wall_xz.y, wall_yaw
        ),
        0,
    )
    .unwrap();
    g2.rule(&club("swing('sweep',1.2)"), 0).unwrap();
    g2.camera.eye = glass_w.y;
    point(&mut g2, glass_w.xz() + out * 0.85, glass_w);
    swing_once(&mut g2);
    assert!(
        g2.mood
            .props
            .iter()
            .find(|p| p.asset == "table")
            .unwrap()
            .finish
            .spill
            .is_none(),
        "wall must block translucent glass strike"
    );

    // 3. Aiming from below the tabletop through the tablecloth skirt toward a
    //    wineglass on top of the table must NOT hit through the table.
    let mut g3 = room();
    g3.rule("create('table',18,1.5)", 0).unwrap();
    let (t3_idx, t3_seed, t3_frame) = last_table(&g3);
    let form3 = dream_scenery::form("table", t3_seed).unwrap();
    let (_, glass3) = g3.hotel.service.tables[t3_idx]
        .items()
        .iter()
        .copied()
        .enumerate()
        .find(|(_, it)| matches!(it.part, Part::Glass(true)))
        .unwrap();
    let glass3_w = t3_frame.transform_point3(glass3.at) + Vec3::Y * 0.13;
    let out3 = (glass3_w.xz() - t3_frame.w_axis.truncate().xz()).normalize();
    g3.rule(&club("swing('sweep',1.2)"), 0).unwrap();
    g3.camera.eye = form3.height - 0.35;
    point(&mut g3, glass3_w.xz() + out3 * 0.55, glass3_w);
    swing_once(&mut g3);
    assert!(
        g3.mood
            .props
            .iter()
            .find(|p| p.asset == "table")
            .unwrap()
            .finish
            .spill
            .is_none(),
        "swing from below tabletop must not pass through table cloth: {}",
        g3.speech
    );

    // 4. Out-of-reach chair must not be struck.
    let mut g4 = room();
    g4.rule("create('chair',18,2)", 0).unwrap();
    g4.rule(&club("swing('sweep',1.0)"), 0).unwrap();
    let chair4 = g4.mood.props.len() - 1;
    let before4 = g4.hotel.surface_frame(SurfaceOwner::Prop(chair4)).unwrap();
    point(&mut g4, vec2(18., 5.2), vec3(18., 0.55, 2.));
    swing_once(&mut g4);
    assert!(g4.speech.contains("Out of reach"), "{}", g4.speech);
    tick(&mut g4, 20);
    assert_eq!(
        g4.hotel.surface_frame(SurfaceOwner::Prop(chair4)).unwrap(),
        before4
    );
}

#[test]
fn portal_line_of_sight_hits_visible_exit_setting_and_never_acts_behind_entry() {
    let mut g = room();
    // Portal A at (16, 4) facing +Z (0 deg), Portal B at (20, -4) facing +X (90 deg).
    // Passing through A from +Z -> -Z exits B going +X (rotated by -90 deg around Y).
    g.rule("portal([16,4,0],[20,-4,90],{width:2,height:2.8})", 0)
        .unwrap();

    // Place a table physically BEHIND portal A at (16, 2.05) (occluded by portal A!),
    // and a second table right outside portal B at (21.95, -4) visible through portal A.
    g.rule("create('table',16,2.05);create('table',21.95,-4)", 0)
        .unwrap();
    g.rule(&long_club("swing('sweep',0.85)"), 0).unwrap();

    let (exit_table_idx, exit_frame) = g
        .hotel
        .service
        .tables
        .iter()
        .enumerate()
        .find_map(|(i, t)| ((t.frame.w_axis.x - 21.95).abs() < 0.1).then_some((i, t.frame)))
        .unwrap();
    let exit_items = g.hotel.service.tables[exit_table_idx].items().to_vec();

    // Pick the wineglass on the exit table closest to portal B at (20, -4).
    let (glass_idx, glass) = exit_items
        .iter()
        .enumerate()
        .filter(|(_, it)| matches!(it.part, Part::Glass(_)))
        .min_by(|(_, a), (_, b)| {
            let wa = exit_frame.transform_point3(a.at);
            let wb = exit_frame.transform_point3(b.at);
            wa.distance_squared(vec3(20., wa.y, -4.))
                .total_cmp(&wb.distance_squared(vec3(20., wb.y, -4.)))
        })
        .unwrap();
    let glass_world_b = exit_frame.transform_point3(glass.at) + Vec3::Y * 0.135;

    // Map the exit-side glass back into portal A's apparent view so we aim straight
    // through portal A at that glass within reach.
    let link_ab = g.mood.environment.portals[0].links()[0];
    let apparent_glass = link_ab.map.inverse().transform_point3(glass_world_b);
    let eye_a = vec2(apparent_glass.x, 4.25);
    let dist_through = eye_a.distance(apparent_glass.xz());
    assert!(
        dist_through < 1.75,
        "test setup must put exit glass within reach: {dist_through}"
    );
    g.camera.eye = apparent_glass.y;
    point(&mut g, eye_a, apparent_glass);
    swing_once(&mut g);

    assert!(
        g.equipment.struck,
        "swing through portal should strike glass"
    );
    assert!(g.speech.contains("glass"), "{}", g.speech);

    // Table physically behind portal A must be completely untouched.
    let behind_prop = g
        .mood
        .props
        .iter()
        .find(|p| p.asset == "table" && (p.x - 16.).abs() < 0.1)
        .unwrap();
    assert!(
        behind_prop.finish.spill.is_none(),
        "table behind portal entry must never be struck"
    );

    // Only the targeted glass on the exit table was kicked, and its world velocity
    // runs along +X (the exit-side ray direction, NOT entry-side -Z!).
    let exit_prop = g
        .mood
        .props
        .iter()
        .find(|p| p.asset == "table" && (p.x - 21.95).abs() < 0.1)
        .unwrap();
    let kicks = spill_kicks(
        exit_prop
            .finish
            .spill
            .as_deref()
            .expect("exit table glass must be knocked"),
    );
    assert_eq!(kicks.len(), 1);
    assert_eq!(kicks[0]["index"].as_u64().unwrap() as usize, glass_idx);

    let before_x = glass_world_b.x;
    tick(&mut g, 60);
    let after_pose = g
        .service_setting_state(exit_table_idx, glass_idx, false, *glass)
        .unwrap()
        .world_pose;
    assert!(
        after_pose.w_axis.x > before_x + 0.05,
        "exit glass should move along exit +X, before={before_x:.3} after={:.3}",
        after_pose.w_axis.x
    );
}

#[test]
fn entry_side_glass_in_front_of_portal_uses_entry_frame_not_exit_frame() {
    let mut g = room();
    // Portal A at (16, 4) facing +Z (0 deg), Portal B at (20, -4) facing +X (90 deg).
    g.rule("portal([16,4,0],[20,-4,90],{width:2,height:2.8})", 0)
        .unwrap();
    // Table on side A IN FRONT of portal A at (16, 5.95).
    g.rule("create('table',16,5.95)", 0).unwrap();
    g.rule(&long_club("swing('sweep',0.85)"), 0).unwrap();

    let (table_idx, _, table_frame) = last_table(&g);
    let items = g.hotel.service.tables[table_idx].items().to_vec();
    let (glass_idx, glass) = items
        .iter()
        .enumerate()
        .filter(|(_, it)| matches!(it.part, Part::Glass(_)))
        .min_by(|(_, a), (_, b)| {
            let wa = table_frame.transform_point3(a.at);
            let wb = table_frame.transform_point3(b.at);
            wa.z.total_cmp(&wb.z)
        })
        .unwrap();
    let glass_w = table_frame.transform_point3(glass.at) + Vec3::Y * 0.135;
    // Stand on +Z side looking straight in -Z through the glass toward portal A.
    // The opaque ray passes through the translucent bowl and crosses portal A into B,
    // so the glass must be knocked in side A's -Z direction, not rotated by portal B.
    g.camera.eye = glass_w.y;
    point(&mut g, vec2(glass_w.x, glass_w.z + 0.65), glass_w);
    swing_once(&mut g);
    assert!(g.speech.contains("glass"), "{}", g.speech);
    tick(&mut g, 60);
    let after_pose = g
        .service_setting_state(table_idx, glass_idx, false, *glass)
        .unwrap()
        .world_pose;
    assert!(
        after_pose.w_axis.z < glass_w.z - 0.05,
        "entry glass should move in -Z (entry frame), before={:.3} after={:.3}",
        glass_w.z,
        after_pose.w_axis.z
    );
    assert!(
        (after_pose.w_axis.x - glass_w.x).abs() < 0.08,
        "entry glass must not be deflected by portal rotation: before={:.3} after={:.3}",
        glass_w.x,
        after_pose.w_axis.x
    );
}

#[test]
fn preserves_script_swing_guest_loose_body_and_mechanism_behavior() {
    // 1. Script swing aimed at a chair runs JS and does NOT move the chair.
    let mut g = room();
    g.rule("create('chair',18,2)", 0).unwrap();
    let chair_idx = g.mood.props.len() - 1;
    let chair_before = g
        .hotel
        .surface_frame(SurfaceOwner::Prop(chair_idx))
        .unwrap();
    g.rule(&club(r#"swing('sweep',"if(hit.contact)w.dark=true")"#), 0)
        .unwrap();
    g.camera.eye = 1.05;
    point(&mut g, vec2(18., 2.85), vec3(18., 0.55, 2.));
    swing_once(&mut g);
    assert!(g.mood.dark, "script swing callback must still run");
    tick(&mut g, 20);
    assert_eq!(
        g.hotel
            .surface_frame(SurfaceOwner::Prop(chair_idx))
            .unwrap(),
        chair_before,
        "script swing must not trigger physical chair motion"
    );

    // 2. Guest standing in front of a chair takes the stumble; chair stays still.
    let mut g2 = room();
    g2.rule("create('chair',18,2)", 0).unwrap();
    let chair2 = g2.mood.props.len() - 1;
    let before2 = g2.hotel.surface_frame(SurfaceOwner::Prop(chair2)).unwrap();
    g2.people[8].pos = vec2(18., 2.65);
    g2.people[8].direct(vec![], "Waiting", 60.);
    g2.rule(&club("swing('sweep',0.9)"), 0).unwrap();
    point(&mut g2, vec2(18., 3.45), vec3(18., 1.15, 2.65));
    swing_once(&mut g2);
    assert!(g2.people[8].reaction.is_some(), "guest must stumble");
    tick(&mut g2, 20);
    assert_eq!(
        g2.hotel.surface_frame(SurfaceOwner::Prop(chair2)).unwrap(),
        before2
    );

    // 3. Reactive mechanism prop still triggers its impact handler.
    let mut g3 = room();
    g3.rule(
        "const p=craft('Gong',18,2,[box('brass',[0,0.6,0],[0.6,1.2,0.12])]);interact(p,{label:'Gong',onHit:'w.dark=true'})",
        0,
    )
    .unwrap();
    g3.rule(&club("swing('thrust',0.9)"), 0).unwrap();
    g3.camera.eye = 1.1;
    point(&mut g3, vec2(18., 2.85), vec3(18., 0.8, 2.));
    swing_once(&mut g3);
    assert!(g3.mood.dark, "reactive mechanism must still trigger");

    // 4. Loose sphere still gets struck normally.
    let mut g4 = room();
    g4.rule(
        "const p=craft('Ball',18,2.6,[oval('wood',[0,0.08,0],[0.16,0.16,0.16])]);loose(p,{collider:'sphere',mass:0.45})",
        0,
    )
    .unwrap();
    g4.rule(&club("swing('sweep',0.7)"), 0).unwrap();
    let ball_before = g4.world.location(g4.mood.props.last().unwrap()).unwrap();
    g4.camera.eye = 0.6;
    point(&mut g4, vec2(18., 3.35), vec3(18., 0.08, 2.6));
    swing_once(&mut g4);
    tick(&mut g4, 25);
    let ball_after = g4.world.location(g4.mood.props.last().unwrap()).unwrap();
    assert!(ball_after.z < ball_before.z - 0.15);
}

#[test]
fn translucent_wineglass_and_candle_win_over_guest_body_stand_and_onhit_behind() {
    let setup_glass_ray = |g: &mut Game| -> (usize, Vec3, Vec2, Vec2, f32) {
        g.rule("create('table',18,1.5)", 0).unwrap();
        let (table_idx, _, frame) = last_table(g);
        let center = frame.w_axis.truncate().xz();
        let items = g.hotel.service.tables[table_idx].items().to_vec();
        let (glass_idx, glass) = items
            .iter()
            .enumerate()
            .filter(|(_, it)| matches!(it.part, Part::Glass(true)))
            .max_by(|(_, a), (_, b)| {
                let da = frame.transform_point3(a.at).xz().distance_squared(center);
                let db = frame.transform_point3(b.at).xz().distance_squared(center);
                da.total_cmp(&db)
            })
            .unwrap();
        let bowl = frame.transform_point3(glass.at) + Vec3::Y * 0.145;
        let out = (bowl.xz() - center).normalize();
        // Aim tangentially across the outer rim so the space 0.55m past the glass is open floor.
        let ray_dir = vec2(-out.y, out.x);
        let eye_xz = bowl.xz() - ray_dir * 0.65;
        let behind_xz = bowl.xz() + ray_dir * 0.55;
        g.camera.eye = bowl.y;
        point(g, eye_xz, bowl);
        (glass_idx, bowl, eye_xz, behind_xz, 0.65)
    };

    // 1. Wineglass in front of a Guest: physical swing hits glass, tracks glass depth, guest does not stumble.
    let mut g = room();
    let (glass_idx, bowl, eye_xz, behind_xz, glass_dist) = setup_glass_ray(&mut g);
    g.people[8].pos = behind_xz;
    g.people[8].direct(vec![], "Waiting", 60.);
    g.rule(&long_club("swing('sweep',0.8)"), 0).unwrap();
    let reach = g.equipment.device.as_ref().unwrap().reach();
    assert!(
        matches!(g.aimed_contact(reach).0.contact, Hit::Guest(8)),
        "regular raycast must pass through translucent bowl to guest behind"
    );
    g.use_equipment();
    let depth = g.equipment.motion.unwrap().depth;
    assert!(
        (depth - glass_dist).abs() < 0.08,
        "swing depth should track foreground glass ({glass_dist:.2}m), not guest behind: {depth:.3}"
    );
    for _ in 0..31 {
        g.cycle_equipment();
    }
    assert!(g.equipment.struck);
    assert!(g.speech.contains("glass tips over"), "{}", g.speech);
    assert!(
        g.people[8].reaction.is_none(),
        "guest behind foreground wineglass must not stumble"
    );
    let kicks = spill_kicks(
        g.mood
            .props
            .iter()
            .find(|p| p.asset == "table")
            .unwrap()
            .finish
            .spill
            .as_deref()
            .unwrap(),
    );
    assert_eq!(kicks.len(), 1);
    assert_eq!(kicks[0]["index"].as_u64().unwrap() as usize, glass_idx);

    // 2. Wineglass in front of a loose Body: glass tips, loose body behind stays still.
    let mut g2 = room();
    let (_, bowl2, eye_xz2, behind_xz2, _) = setup_glass_ray(&mut g2);
    g2.camera.p = vec2(0., 0.);
    let crate_lift = (bowl2.y - 0.14).max(0.80);
    g2.rule(
        &format!(
            "w.gravity=0;const b=craft('Crate',{:.4},{:.4},[box('wood',[0,0.25,0],[0.35,0.50,0.35])]);styleProp('Crate',{:.4},{:.4},{{lift:{:.4}}});loose(b,{{mass:0.8}})",
            behind_xz2.x, behind_xz2.y, behind_xz2.x, behind_xz2.y, crate_lift
        ),
        0,
    )
    .unwrap();
    g2.rule(&long_club("swing('sweep',0.8)"), 0).unwrap();
    g2.camera.eye = bowl2.y;
    point(&mut g2, eye_xz2, bowl2);
    let reach2 = g2.equipment.device.as_ref().unwrap().reach();
    assert!(matches!(g2.aimed_contact(reach2).0.contact, Hit::Body(_)));
    let crate_before = g2.world.location(g2.mood.props.last().unwrap()).unwrap();
    swing_once(&mut g2);
    assert!(g2.speech.contains("glass tips over"), "{}", g2.speech);
    tick(&mut g2, 15);
    let crate_after = g2.world.location(g2.mood.props.last().unwrap()).unwrap();
    assert!(
        crate_after.distance(crate_before) < 0.02,
        "loose body behind glass must not be struck: {crate_before:?} -> {crate_after:?}"
    );

    // 3. Wineglass in front of an upright Candelabra Stand: glass tips, stand stays upright.
    let mut g3 = room();
    let (_, bowl3, eye_xz3, behind_xz3, _) = setup_glass_ray(&mut g3);
    g3.camera.p = vec2(0., 0.);
    g3.rule(
        &format!(
            "create('candelabra',{:.4},{:.4})",
            behind_xz3.x, behind_xz3.y
        ),
        0,
    )
    .unwrap();
    g3.rule(&long_club("swing('sweep',0.8)"), 0).unwrap();
    g3.camera.eye = bowl3.y;
    point(&mut g3, eye_xz3, bowl3);
    let reach3 = g3.equipment.device.as_ref().unwrap().reach();
    let stand_hit = g3.aimed_contact(reach3).0.contact;
    assert!(
        matches!(stand_hit, Hit::Body(b) if g3.world.stand_at(&b).is_some_and(|s| s.upright)),
        "regular raycast must hit upright candelabra stand behind glass: {stand_hit:?}"
    );
    swing_once(&mut g3);
    assert!(g3.speech.contains("glass tips over"), "{}", g3.speech);
    assert!(
        g3.world.stands.last().unwrap().upright,
        "candelabra stand behind foreground wineglass must remain upright"
    );

    // 4. Wineglass in front of an onHit mechanism prop: glass tips, onHit behind does not fire.
    let mut g4 = room();
    let (_, bowl4, eye_xz4, behind_xz4, _) = setup_glass_ray(&mut g4);
    g4.camera.p = vec2(0., 0.);
    g4.rule(
        &format!(
            "const p=craft('Gong',{:.4},{:.4},[box('brass',[0,0.6,0],[0.5,1.2,0.5])]);interact(p,{{label:'Gong',onHit:'w.dark=true'}})",
            behind_xz4.x, behind_xz4.y
        ),
        0,
    )
    .unwrap();
    g4.rule(&long_club("swing('sweep',0.8)"), 0).unwrap();
    g4.camera.eye = bowl4.y;
    point(&mut g4, eye_xz4, bowl4);
    let reach4 = g4.equipment.device.as_ref().unwrap().reach();
    assert!(
        g4.aimed_contact(reach4)
            .0
            .prop(&g4)
            .and_then(|p| p.mechanism.as_ref())
            .is_some_and(|m| m.reacts_to_impact()),
        "regular raycast must hit onHit mechanism behind glass"
    );
    swing_once(&mut g4);
    assert!(g4.speech.contains("glass tips over"), "{}", g4.speech);
    assert!(
        !g4.mood.dark,
        "onHit mechanism behind foreground wineglass must not activate"
    );

    // 5. Translucent upper hurricane of a Candle in front of an onHit mechanism: candle topples, onHit does not fire.
    let mut g5 = room();
    g5.rule("create('table',18,1.5)", 0).unwrap();
    let (t5_idx, _, t5_frame) = last_table(&g5);
    let (candle_idx, candle) = g5.hotel.service.tables[t5_idx]
        .items()
        .iter()
        .copied()
        .enumerate()
        .find(|(_, it)| matches!(it.part, Part::Candle(0, true)))
        .unwrap();
    let candle_w = t5_frame.transform_point3(candle.at);
    let out5 = (candle_w.xz() - t5_frame.w_axis.truncate().xz()).normalize();
    let tan5 = vec2(-out5.y, out5.x);
    // Aim tangentially through the upper translucent glass wall (y = +0.212, offset radially from flame).
    let glass_top = candle_w + xz(out5 * 0.032, 0.212);
    let eye5 = glass_top.xz() + tan5 * 0.72;
    let behind5 = glass_top.xz() - tan5 * 0.42;
    g5.rule(
        &format!(
            "const p=craft('Bell',{:.4},{:.4},[box('brass',[0,0.6,0],[0.35,1.2,0.35])]);styleProp('Bell',{:.4},{:.4},{{lift:0.75}});interact(p,{{label:'Bell',onHit:'w.dark=true'}})",
            behind5.x, behind5.y, behind5.x, behind5.y
        ),
        0,
    )
    .unwrap();
    g5.rule(&long_club("swing('sweep',0.85)"), 0).unwrap();
    g5.camera.eye = glass_top.y;
    point(&mut g5, eye5, glass_top);
    let reach5 = g5.equipment.device.as_ref().unwrap().reach();
    assert!(
        g5.aimed_contact(reach5)
            .0
            .prop(&g5)
            .and_then(|p| p.mechanism.as_ref())
            .is_some_and(|m| m.reacts_to_impact()),
        "regular raycast must pass through upper candle glass to Bell behind"
    );
    swing_once(&mut g5);
    assert!(g5.speech.contains("candle topples"), "{}", g5.speech);
    assert!(
        !g5.mood.dark,
        "onHit prop behind candle glass must not fire"
    );
    let c_kicks = spill_kicks(
        g5.mood
            .props
            .iter()
            .find(|p| p.asset == "table")
            .unwrap()
            .finish
            .spill
            .as_deref()
            .unwrap(),
    );
    assert_eq!(c_kicks.len(), 1);
    assert_eq!(c_kicks[0]["index"].as_u64().unwrap() as usize, candle_idx);

    // 6. Scripted swing and pistol remain unchanged when aiming through a translucent glass at a guest behind.
    let mut g6 = room();
    let (_, _, _, behind_xz6, _) = setup_glass_ray(&mut g6);
    g6.people[8].pos = behind_xz6;
    g6.people[8].direct(vec![], "Waiting", 60.);
    g6.rule(&long_club(r#"swing('sweep',"if(hit.who)w.dark=true")"#), 0)
        .unwrap();
    swing_once(&mut g6);
    assert!(
        g6.mood.dark,
        "scripted swing must still hit guest behind glass"
    );
    assert!(
        g6.mood
            .props
            .iter()
            .find(|p| p.asset == "table")
            .unwrap()
            .finish
            .spill
            .is_none(),
        "scripted swing must leave foreground glass untouched"
    );

    let mut g7 = room();
    let (_, _, _, behind_xz7, _) = setup_glass_ray(&mut g7);
    g7.people[8].pos = behind_xz7;
    g7.people[8].direct(vec![], "Waiting", 60.);
    g7.rule("equip('pistol')", 0).unwrap();
    g7.use_equipment();
    assert!(!g7.alive(8), "pistol must still hit guest behind glass");
    assert!(
        g7.mood
            .props
            .iter()
            .find(|p| p.asset == "table")
            .unwrap()
            .finish
            .spill
            .is_none(),
        "pistol shot must leave foreground glass untouched"
    );
    let _ = (bowl, eye_xz);
}

#[test]
fn foreground_glass_resolves_before_non_direct_portal_link_while_preserving_portal_occlusion() {
    let mut g = room();
    // Portal A at (16, 4, 0) height 2.8 => lintel spans y in [2.8, 3.16], z in [3.86, 4.14].
    g.rule("portal([16,4,0],[20,-4,90],{width:2,height:2.8})", 0)
        .unwrap();
    // Lift foreground table on +Z side so its wineglasses sit at lintel height (y ~ 2.94).
    g.rule(
        "create('table',16,5.55);styleProp('table',16,5.55,{lift:2.05})",
        0,
    )
    .unwrap();
    g.rule(&long_club("swing('sweep',0.85)"), 0).unwrap();

    let (table_idx, _, frame) = last_table(&g);
    let (glass_idx, glass) = g.hotel.service.tables[table_idx]
        .items()
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, it)| matches!(it.part, Part::Glass(_)))
        .min_by(|(_, a), (_, b)| {
            frame
                .transform_point3(a.at)
                .z
                .total_cmp(&frame.transform_point3(b.at).z)
        })
        .unwrap();
    let glass_w = frame.transform_point3(glass.at) + Vec3::Y * 0.14;
    let eye_xz = vec2(glass_w.x, glass_w.z + 0.65);
    g.camera.eye = glass_w.y;
    point(&mut g, eye_xz, glass_w);

    let reach = g.equipment.device.as_ref().unwrap().reach();
    let eye = xz(eye_xz, glass_w.y);
    let dir = (glass_w - eye).normalize();
    let ray = g.raycast(eye, dir, reach, true);
    assert!(
        matches!(ray, Some(ref s) if matches!(s.contact, Hit::Air)),
        "setup must trigger !nav.direct Hit::Air farther along at the portal lintel: {ray:?}"
    );

    g.use_equipment();
    let depth = g.equipment.motion.unwrap().depth;
    assert!(
        (depth - 0.65).abs() < 0.08,
        "swing depth must resolve foreground glass despite !nav.direct farther along: {depth:.3}"
    );
    for _ in 0..31 {
        g.cycle_equipment();
    }
    assert!(g.equipment.struck);
    assert!(g.speech.contains("glass"), "{}", g.speech);
    let kicks = spill_kicks(
        g.mood
            .props
            .iter()
            .find(|p| p.asset == "table")
            .unwrap()
            .finish
            .spill
            .as_deref()
            .expect("foreground glass before !nav.direct lintel must be knocked"),
    );
    assert_eq!(kicks.len(), 1);
    assert_eq!(kicks[0]["index"].as_u64().unwrap() as usize, glass_idx);

    // Portal occlusion preserved: a glass BEHIND the portal lintel must never be hit.
    let mut g2 = room();
    g2.rule("portal([16,4,0],[20,-4,90],{width:2,height:2.8})", 0)
        .unwrap();
    g2.rule(
        "create('table',16,2.45);styleProp('table',16,2.45,{lift:2.05})",
        0,
    )
    .unwrap();
    g2.rule(&long_club("swing('sweep',0.85)"), 0).unwrap();
    let (t2_idx, _, t2_frame) = last_table(&g2);
    let (_, behind_glass) = g2.hotel.service.tables[t2_idx]
        .items()
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, it)| matches!(it.part, Part::Glass(_)))
        .max_by(|(_, a), (_, b)| {
            t2_frame
                .transform_point3(a.at)
                .z
                .total_cmp(&t2_frame.transform_point3(b.at).z)
        })
        .unwrap();
    let behind_w = t2_frame.transform_point3(behind_glass.at) + Vec3::Y * 0.14;
    let eye2 = vec2(behind_w.x, 4.35);
    assert!(eye2.distance(behind_w.xz()) < 1.5);
    g2.camera.eye = behind_w.y;
    point(&mut g2, eye2, behind_w);
    swing_once(&mut g2);
    assert!(
        g2.mood
            .props
            .iter()
            .find(|p| p.asset == "table")
            .unwrap()
            .finish
            .spill
            .is_none(),
        "glass occluded behind portal lintel must not be struck"
    );
}

#[test]
fn strike_service_and_chair_survive_unrelated_undo_redo_rebuild_sync_registry_and_startle_on_shatter()
 {
    // 1. Fixture table shatter: startles nearby witness, syncs Registry.edits, survives unrelated undo/redo & rebuild.
    let mut g = room();
    g.rule("alter('table.1',{color:0x334455})", 0).unwrap();
    g.rule(&club("swing('sweep',1.5)"), 0).unwrap();
    let (t3_idx, _, t3_frame) = fixture_table(&g, "table.3");
    let (glass_idx, glass) = g.hotel.service.tables[t3_idx]
        .items()
        .iter()
        .copied()
        .enumerate()
        .find(|(_, it)| matches!(it.part, Part::Glass(true)))
        .unwrap();
    let glass_w = t3_frame.transform_point3(glass.at) + Vec3::Y * 0.135;
    let out = (glass_w.xz() - t3_frame.w_axis.truncate().xz()).normalize();
    // Place a clear-line-of-sight witness facing the glass so shatter startles them.
    let witness_origin = g.people[8].pos;
    let witness_pos = glass_w.xz() + vec2(-out.y, out.x) * 1.4;
    g.people[8].pos = witness_pos;
    g.people[8].yaw = bearing(glass_w.xz() - witness_pos);
    g.people[8].reaction = None;
    g.camera.eye = glass_w.y;
    point(&mut g, glass_w.xz() + out * 0.72, glass_w);
    let cursor = g.world.service_contact_serial();
    swing_once(&mut g);
    assert!(g.speech.contains("glass shatters"), "{}", g.speech);
    assert_eq!(
        g.world
            .service_contacts_since(cursor)
            .filter(|c| c.shatter)
            .count(),
        1
    );
    assert!(
        g.people[8].reaction.is_some(),
        "shattering a wineglass with a swing must startle a nearby witness"
    );
    assert!(g.hotel.fixtures.validate().is_ok());
    g.people[8].pos = witness_origin;

    let saved_spill = g
        .mood
        .fixes
        .get("table.3")
        .and_then(|a| a.spill.clone())
        .expect("table.3 shatter spill recorded");
    assert_eq!(
        spill_kicks(&saved_spill)[0]["index"].as_u64().unwrap() as usize,
        glass_idx
    );
    g.rebuild();
    assert_eq!(
        g.hotel
            .fixtures
            .get("table.3")
            .unwrap()
            .patch
            .spill
            .as_ref(),
        Some(&saved_spill)
    );

    // Unrelated undo and redo both preserve the strike shatter on table.3.
    g.camera.p = vec2(0., 0.);
    g.replay_edit(false, true).unwrap();
    assert!(!g.mood.fixes.contains_key("table.1"));
    assert_eq!(
        g.hotel
            .fixtures
            .get("table.3")
            .unwrap()
            .patch
            .spill
            .as_ref(),
        Some(&saved_spill)
    );
    g.replay_edit(true, true).unwrap();
    assert_eq!(
        g.mood.fixes.get("table.1").and_then(|a| a.color),
        Some(0x334455)
    );
    assert_eq!(
        g.hotel
            .fixtures
            .get("table.3")
            .unwrap()
            .patch
            .spill
            .as_ref(),
        Some(&saved_spill)
    );

    // Explicit restoreFixture('table.3') works cleanly (registry edits synced) and undoes/redoes.
    g.rule("restoreFixture('table.3')", 0).unwrap();
    assert!(!g.mood.fixes.contains_key("table.3"));
    g.replay_edit(false, true).unwrap();
    assert_eq!(
        g.mood.fixes.get("table.3").and_then(|a| a.spill.as_ref()),
        Some(&saved_spill)
    );
    g.replay_edit(true, true).unwrap();
    assert!(!g.mood.fixes.contains_key("table.3"));

    // 2. Fixture chair and placed prop chair both survive unrelated undo/redo and mid-slide rebuild.
    let mut gc = room();
    gc.rule("alter('table.1',{color:0x334455})", 0).unwrap();
    gc.rule(&club("swing('sweep',0.85)"), 0).unwrap();
    let seat19 = gc.hotel.fixtures.get("chair.19").unwrap().clone();
    gc.camera.eye = 0.95;
    point(
        &mut gc,
        seat19.pos.xz() + vec2(-0.15, 0.68),
        seat19.pos + Vec3::Y * 0.48,
    );
    swing_once(&mut gc);
    assert!(gc.speech.contains("chair"), "{}", gc.speech);
    assert!(gc.hotel.fixtures.validate().is_ok());
    tick(&mut gc, 8);
    let mid_pose = gc.hotel.fixtures.get("chair.19").unwrap().transform;
    gc.rebuild();
    assert_eq!(
        gc.hotel.fixtures.get("chair.19").unwrap().transform,
        mid_pose
    );
    tick(&mut gc, 35);
    let settled_fall = gc
        .mood
        .fixes
        .get("chair.19")
        .and_then(|a| a.fall)
        .expect("chair.19 fall recorded");
    let settled_pos = gc.hotel.fixtures.get("chair.19").unwrap().pos;
    assert!(settled_pos.distance(seat19.pos) > 0.12);
    gc.camera.p = vec2(0., 0.);

    gc.replay_edit(false, true).unwrap();
    assert!(!gc.mood.fixes.contains_key("table.1"));
    assert_eq!(
        gc.mood.fixes.get("chair.19").and_then(|a| a.fall),
        Some(settled_fall)
    );
    assert!(
        gc.hotel
            .fixtures
            .get("chair.19")
            .unwrap()
            .pos
            .distance(settled_pos)
            < 1e-4
    );

    gc.replay_edit(true, true).unwrap();
    assert_eq!(
        gc.mood.fixes.get("table.1").and_then(|a| a.color),
        Some(0x334455)
    );
    assert_eq!(
        gc.mood.fixes.get("chair.19").and_then(|a| a.fall),
        Some(settled_fall)
    );

    // Placed prop chair survives unrelated prop edit undo/redo.
    let mut gp = room();
    gp.rule("create('chair',18,2)", 0).unwrap();
    gp.rule("create('wall',12,2)", 0).unwrap();
    gp.rule(&club("swing('sweep',0.8)"), 0).unwrap();
    gp.camera.eye = 1.05;
    point(&mut gp, vec2(18., 2.85), vec3(18., 0.55, 2.));
    swing_once(&mut gp);
    tick(&mut gp, 35);
    let chair_fall = gp
        .mood
        .props
        .iter()
        .find(|p| p.asset == "chair")
        .unwrap()
        .finish
        .fall
        .expect("prop chair fall recorded");
    gp.replay_edit(false, true).unwrap();
    assert!(gp.mood.props.iter().all(|p| p.asset != "wall"));
    assert_eq!(
        gp.mood
            .props
            .iter()
            .find(|p| p.asset == "chair")
            .unwrap()
            .finish
            .fall,
        Some(chair_fall)
    );
    gp.replay_edit(true, true).unwrap();
    assert!(gp.mood.props.iter().any(|p| p.asset == "wall"));
    assert_eq!(
        gp.mood
            .props
            .iter()
            .find(|p| p.asset == "chair")
            .unwrap()
            .finish
            .fall,
        Some(chair_fall)
    );
}

#[test]
fn live_contact_preserves_legitimate_undo_of_prior_blast_and_restore_edits() {
    // 1. Blast on chair.19 -> unrelated edit -> strike chair.19:
    //    undoing unrelated edit preserves strike; undoing blast restores chair upright!
    let mut g = room();
    g.rule("blast({x:7.68,y:1.06,z:-4.85},2.2,1)", 0).unwrap();
    tick(&mut g, 35);
    let after_blast = g.mood.fixes.get("chair.19").and_then(|a| a.fall).unwrap();
    g.rule("alter('table.1',{color:0x334455})", 0).unwrap();
    g.rule(&club("swing('sweep',0.85)"), 0).unwrap();
    let seat19 = g.hotel.fixtures.get("chair.19").unwrap().clone();
    g.camera.eye = 0.65;
    point(
        &mut g,
        seat19.pos.xz() + vec2(0., 0.72),
        seat19.pos + Vec3::Y * 0.25,
    );
    swing_once(&mut g);
    tick(&mut g, 35);
    let after_strike = g.mood.fixes.get("chair.19").and_then(|a| a.fall).unwrap();
    assert_ne!(after_strike, after_blast);
    g.camera.p = vec2(0., 0.);

    // Undo unrelated table.1 recolor -> chair.19 keeps after_strike.
    g.replay_edit(false, true).unwrap();
    assert!(!g.mood.fixes.contains_key("table.1"));
    assert_eq!(
        g.mood.fixes.get("chair.19").and_then(|a| a.fall),
        Some(after_strike)
    );
    // Undo the prior blast -> chair.19 cleanly restores to upright!
    g.replay_edit(false, true).unwrap();
    assert!(
        g.mood.fixes.get("chair.19").and_then(|a| a.fall).is_none(),
        "legitimate undo of prior blast must restore chair.19"
    );

    // 2. Strike table.3 -> restoreFixture('table.3') -> strike table.3 again:
    //    undoing restoreFixture restores the first strike; redoing restores intact.
    let mut gt = room();
    gt.rule(&club("swing('sweep',0.85)"), 0).unwrap();
    let (t3_idx, _, t3_frame) = fixture_table(&gt, "table.3");
    let glasses: Vec<_> = gt.hotel.service.tables[t3_idx]
        .items()
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, it)| matches!(it.part, Part::Glass(_)))
        .collect();
    let hit_glass = |game: &mut Game, at_local: Vec3| {
        let w = t3_frame.transform_point3(at_local) + Vec3::Y * 0.135;
        let out = (w.xz() - t3_frame.w_axis.truncate().xz()).normalize();
        game.camera.eye = w.y;
        point(game, w.xz() + out * 0.72, w);
        swing_once(game);
        game.camera.p = vec2(0., 0.);
    };
    hit_glass(&mut gt, glasses[0].1.at);
    let spill_first = gt
        .mood
        .fixes
        .get("table.3")
        .and_then(|a| a.spill.clone())
        .unwrap();
    gt.rule("restoreFixture('table.3')", 0).unwrap();
    assert!(!gt.mood.fixes.contains_key("table.3"));
    hit_glass(&mut gt, glasses[1].1.at);
    let spill_second = gt
        .mood
        .fixes
        .get("table.3")
        .and_then(|a| a.spill.clone())
        .unwrap();
    assert_ne!(spill_first, spill_second);
    // Undoing restoreFixture('table.3') must bring back spill_first (pre-restore state).
    gt.replay_edit(false, true).unwrap();
    assert_eq!(
        gt.mood.fixes.get("table.3").and_then(|a| a.spill.as_ref()),
        Some(&spill_first)
    );
    // While restoreFixture is on the redo stack, strike another glass on table.3:
    // redoing restoreFixture must still cleanly restore table.3 to spill_second (not leak into redo).
    hit_glass(&mut gt, glasses[2].1.at);
    assert_eq!(
        spill_kicks(
            gt.mood
                .fixes
                .get("table.3")
                .unwrap()
                .spill
                .as_deref()
                .unwrap()
        )
        .len(),
        2
    );
    gt.replay_edit(true, true).unwrap();
    assert_eq!(
        gt.mood.fixes.get("table.3").and_then(|a| a.spill.as_ref()),
        Some(&spill_second),
        "redoing restoreFixture must not absorb a post-undo strike"
    );
}

#[test]
fn nudge_chair_torque_arm_uses_prior_slide_offset() {
    let mut g = room();
    // Place chair A at (18, 2) and slide it upright along -Z twice so slide.offset.y is ~ -0.7m.
    g.rule("create('chair',18,2)", 0).unwrap();
    let idx_a = g.mood.props.len() - 1;
    let owner_a = SurfaceOwner::Prop(idx_a);
    g.rule(&club("swing('sweep',0.9)"), 0).unwrap();
    for _ in 0..2 {
        let pos = g.hotel.surface_frame(owner_a).unwrap().w_axis.truncate();
        g.camera.eye = 0.72;
        point(&mut g, vec2(pos.x, pos.z + 0.85), vec3(pos.x, 0.45, pos.z));
        swing_once(&mut g);
        assert!(g.speech.contains("chair slides"), "{}", g.speech);
        tick(&mut g, 35);
    }
    let pos_a = g.hotel.surface_frame(owner_a).unwrap().w_axis.truncate();
    assert!(
        pos_a.z < 1.35 && g.hotel.surface_frame(owner_a).unwrap().y_axis.y > 0.99,
        "chair A must have slid upright along -Z: {pos_a:?}"
    );

    // Place fresh chair B at (16, pos_a.z) with zero prior slide offset.
    g.rule(&format!("create('chair',16,{:.4})", pos_a.z), 0)
        .unwrap();
    let idx_b = g.mood.props.len() - 1;
    let owner_b = SurfaceOwner::Prop(idx_b);

    // Deliver the exact same downward-angled chop onto the rear seat/lower back of both chairs.
    // A downward chop behind the leading feet resists tipping: both chairs must slide upright
    // identically (without prior slide offset in the pivot, chair A's arm flipped sign and falsely tipped).
    g.rule(&club("swing('chop',1.65)"), 0).unwrap();
    for (label, owner) in [("slid chair A", owner_a), ("fresh chair B", owner_b)] {
        let pos = g.hotel.surface_frame(owner).unwrap().w_axis.truncate();
        g.camera.eye = 0.92;
        point(
            &mut g,
            vec2(pos.x, pos.z + 0.82),
            vec3(pos.x, 0.56, pos.z + 0.16),
        );
        swing_once(&mut g);
        assert!(
            g.speech.contains("chair slides"),
            "{label} should slide upright on rear downward chop: {}",
            g.speech
        );
        tick(&mut g, 40);
        let frame = g.hotel.surface_frame(owner).unwrap();
        assert!(
            frame.y_axis.y > 0.99,
            "{label} must stay upright after rear downward chop: {frame:?}"
        );
    }
}

#[test]
fn identify_intact_setting_reuses_cached_triangles_and_table_bounds() {
    let a = opaque_triangles(Part::Plate);
    let b = opaque_triangles(Part::Plate);
    assert!(
        Arc::ptr_eq(&a, &b),
        "opaque setting triangles must be cached without remeshing"
    );

    let mut g = room();
    g.rule("create('table',18,1.5)", 0).unwrap();
    let (table_idx, _, frame) = last_table(&g);
    let bounds = g.hotel.service.tables[table_idx].bounds();
    // Point on the lower tablecloth skirt well below Table.bounds is rejected immediately.
    let skirt_local = vec3(0.5, bounds[0].y - 0.25, 0.5);
    let skirt_world = frame.transform_point3(skirt_local);
    let skirt_origin = skirt_world + vec3(0.5, 0., 0.);
    let skirt_dir = (skirt_world - skirt_origin).normalize();
    assert!(
        g.identify_intact_setting(table_idx, frame, skirt_world, skirt_origin, skirt_dir, 0.5)
            .is_none(),
        "hit below Table.bounds must reject immediately"
    );

    // Intact plate rim hit (clear of the napkin resting on center) resolves to the exact Table.items plate index.
    let (plate_idx, plate) = g.hotel.service.tables[table_idx]
        .items()
        .iter()
        .copied()
        .enumerate()
        .find(|(_, it)| it.part == Part::Plate)
        .unwrap();
    let plate_w = frame.transform_point3(plate.at + vec3(0.13, 0.024, 0.));
    let origin = plate_w + Vec3::Y * 0.5;
    let dir = -Vec3::Y;
    let hit = g.hotel.surface_hit(origin, dir, 0.7).unwrap();
    let found = g.identify_intact_setting(table_idx, frame, hit.point, origin, dir, hit.distance);
    assert_eq!(found, Some(plate_idx));
}
