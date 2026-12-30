use super::*;
use std::sync::Arc;

const WALL: &str = "blast({x:6.4,y:1.21274,z:-7.84,normal:[0,0,1]},3,2)";
fn game() -> Game {
    let mut g = Game::new(613998).unwrap();
    g.start();
    g
}
fn advance(g: &mut Game, n: usize) {
    for _ in 0..n {
        g.tick();
    }
}
fn table(g: &Game) -> &Table {
    g.hotel.service.tables.iter().find(|t| matches!(t.owner, SurfaceOwner::Fixture(i) if g.hotel.fixtures.all[i].id=="table.3")).unwrap()
}
fn transforms(g: &Game) -> Vec<Mat4> {
    table(g)
        .rows
        .iter()
        .map(|r| g.hotel.room.opaque[&r.shape][r.slot].transform)
        .collect()
}
fn spill(g: &Game) -> &Spill {
    g.hotel
        .fixtures
        .get("table.3")
        .unwrap()
        .patch
        .spill
        .as_deref()
        .unwrap()
}

#[test]
fn settings_react_to_the_same_pressure_that_hits_the_wall() {
    let mut g = game();
    let before = g.hotel.fixtures.get("table.3").unwrap().patch.clone();
    let untouched = Shape::Recipe("table", 1, 1_f32.to_bits(), false);
    let original = g.hotel.room.opaque[&untouched][0].transform;
    g.rule(WALL, 0).unwrap();
    let f = g.hotel.fixtures.get("table.3").unwrap();
    assert_ne!(before, f.patch);
    assert_eq!(f.solids.len(), 1);
    let b = g.world.flight.bursts.last().unwrap();
    assert!(b.fractured && b.furniture && b.glass.is_some());
    let items = table_items(table(&g).seed);
    let changed = |i: usize| spill(&g).kicks.iter().any(|k| k.index as usize == i);
    assert_eq!(table(&g).rows.len(), items.len());
    let nearest = items
        .iter()
        .enumerate()
        .filter(|(_, p)| p.part == Part::Plate)
        .min_by(|(_, a), (_, b)| a.at.z.total_cmp(&b.at.z))
        .unwrap()
        .0;
    assert!(!changed(nearest), "the high chair shields this plate");
    assert!(spill(&g).kicks.iter().any(|k| {
        table(&g)
            .frame
            .transform_point3(items[k.index as usize].at)
            .distance(b.at)
            > b.radius
    }));
    for p in [
        Part::Plate,
        Part::Linen(true),
        Part::Glass(false),
        Part::Candle(0, true),
    ] {
        assert!(
            items
                .iter()
                .enumerate()
                .any(|(i, it)| it.part == p && changed(i)),
            "{p:?}"
        );
    }
    assert!(
        items
            .iter()
            .enumerate()
            .any(|(i, it)| matches!(it.part, Part::Bloom(_)) && changed(i))
    );
    assert_eq!(
        g.mood.fixes.values().filter(|f| f.spill.is_some()).count(),
        1
    );
    let start = transforms(&g);
    advance(&mut g, 9);
    let mid = transforms(&g);
    assert_ne!(start, mid);
    assert_eq!(start[nearest], mid[nearest]);
    for r in &table(&g).rows {
        if let Some(i) = r.alpha
            && let Shape::Setting(p, _) = r.shape
        {
            assert_eq!(
                g.hotel.room.alpha[&Shape::Setting(p, true)][i].transform,
                g.hotel.room.opaque[&r.shape][r.slot].transform
            );
        }
    }
    g.rebuild();
    assert_eq!(mid, transforms(&g));
    advance(&mut g, 150);
    let end = transforms(&g);
    assert!(g.hotel.service.still());
    assert_ne!(start, end);
    assert_ne!(mid, end);
    assert_eq!(original, g.hotel.room.opaque[&untouched][0].transform);
    assert_eq!(end[nearest], start[nearest]);
    g.replay_edit(false, true).unwrap();
    assert!(
        g.mood.breaches.is_empty()
            && g.hotel
                .fixtures
                .get("table.3")
                .unwrap()
                .patch
                .spill
                .is_none()
    );
    g.replay_edit(true, false).unwrap();
    assert_eq!(transforms(&g), end);
    assert_eq!(g.world.flight.serial, 1);
}

#[test]
fn intact_partition_shields_a_moved_and_scaled_table() {
    let mut g = game();
    g.rule(
        "alter('table.3',{x:18,z:1.5,yaw:26,scale:.8,color:0xa04d33});create('wall',18,3)",
        0,
    )
    .unwrap();
    g.rule("blast({x:18,y:.96,z:5.3},4,.8)", 0).unwrap();
    let burst = g.world.flight.bursts.last().unwrap();
    assert!(!burst.fractured && burst.glass.is_none());
    assert!(
        g.hotel
            .fixtures
            .get("table.3")
            .unwrap()
            .patch
            .spill
            .is_none()
    );
    g.rule("removeProp('wall',18,3);blast({x:18,y:.96,z:5.3},4,1.5)", 0)
        .unwrap();
    assert!(!spill(&g).kicks.is_empty());
    advance(&mut g, 130);
    let saved = spill(&g).clone();
    g.rule("alter('table.3',{hidden:true})", 0).unwrap();
    assert!(g.hotel.fixtures.get("table.3").unwrap().solids.is_empty());
    assert!(
        g.hotel
            .room
            .opaque
            .keys()
            .all(|k| !matches!(k, Shape::Setting(..)))
    );
    g.rule("alter('table.3',{hidden:false,yaw:-60})", 0)
        .unwrap();
    assert_eq!(spill(&g), &saved);
    assert_eq!(
        g.hotel.fixtures.get("table.3").unwrap().patch.color,
        Some(0xa04d33)
    );
    assert!(
        g.rule("w.fixes['table.3'].spill.kicks[0].travel=99", 0)
            .is_err()
    );
    g.rule("restoreFixture('table.3')", 0).unwrap();
    assert_eq!(table(&g).rows.len(), 1);
}

#[test]
fn prop_identity_moves_removes_and_restores_without_reseeding() {
    let mut g = game();
    g.rule("create('table',18,1.5)", 0).unwrap();
    let id = g.mood.props.last().unwrap().instance.clone();
    g.rule("blast({x:18,y:1.3,z:1.6},2.4,1.2)", 0).unwrap();
    let saved = g.mood.props.last().unwrap().finish.spill.clone().unwrap();
    assert!(g.rule("w.props.at(-1).finish.spill.seed=9999", 0).is_err());
    g.replay_edit(false, false).unwrap();
    assert!(g.mood.props.last().unwrap().finish.spill.is_none());
    g.replay_edit(true, false).unwrap();
    advance(&mut g, 90);
    g.rule(
        "moveProp('table',18,1.5,18,2);styleProp('table',18,2,{yaw:30,scale:.85})",
        0,
    )
    .unwrap();
    g.rule("styleProp('table',18,2,null)", 0).unwrap();
    g.rule("removeProp('table',18,2)", 0).unwrap();
    assert_eq!(
        g.mood.removed.last().unwrap().finish.spill.as_ref(),
        Some(&saved)
    );
    g.rule("create('table',18,2)", 0).unwrap();
    assert!(g.mood.props.last().unwrap().finish.spill.is_none());
    g.replay_edit(false, false).unwrap();
    g.rule("undoRemoval()", 0).unwrap();
    let p = g.mood.props.last().unwrap();
    assert!(Arc::ptr_eq(&p.instance, &id));
    assert_eq!(p.finish.spill.as_ref(), Some(&saved));
    let t = g.hotel.service.tables.last().unwrap();
    assert_eq!(t.seed, saved.seed);
    assert!((t.frame.w_axis.z - 2.).abs() < 0.001);
    let mut decoded: Mood = serde_json::from_slice(&serde_json::to_vec(&g.mood).unwrap()).unwrap();
    decoded.origin = g.mood.origin;
    assert!(decoded == g.mood);
    let brief = g.world_brief();
    assert!(brief.contains("scattered") && !brief.contains("kicks"));
}

#[test]
fn service_on_the_inverted_floor_and_in_a_suspended_layer() {
    let mut g = game();
    g.enable_frame();
    g.rule("mezzanine(true)", 0).unwrap();
    assert!(g.scatter_service(vec3(6.7, 10.74, -5.85), 2., 1.).changed);
    advance(&mut g, 7);
    let mid = transforms(&g);
    assert!(!g.hotel.service.still());
    for row in &table(&g).rows {
        let m = &g.hotel.room.opaque[&row.shape];
        assert_eq!(
            crate::mezzanine::reflect() * m[row.slot].transform,
            m[row.upper.unwrap().0].transform
        );
    }
    g.camera.p = g.people[0].pos + vec2(0., 2.3);
    g.camera.yaw = 0.;
    g.camera.pitch = -0.1;
    g.enter_dream().unwrap();
    advance(&mut g, 40);
    assert!(g.hotel.service.still());
    g.wake().unwrap();
    assert_eq!(mid, transforms(&g));
    advance(&mut g, 130);
    assert_ne!(mid, transforms(&g));
}

#[test]
fn visible_surfaces_follow_the_flight_and_rest_on_a_real_support() {
    let mut g = game();
    g.rule(WALL, 0).unwrap();
    let owner = table(&g).owner;
    let mut cloth = 0;
    let mut fallen = 0;
    let mut over_plate = 0;
    for m in &g.hotel.service.moving {
        let path = m.path;
        let mesh = g.hotel.room.source(m.row.shape).unwrap();
        for step in 0..=12 {
            let t = path.end * step as f32 / 12.;
            let pose = path.pose(t);
            assert!(pose.is_finite());
            let low = mesh
                .parts
                .iter()
                .flat_map(|p| &p.vertices)
                .map(|v| pose.transform_point3(Vec3::from(v.position)).y)
                .fold(f32::INFINITY, f32::min);
            let surface = if path.horizontal(t.min(path.hit)).length() <= path.radius {
                path.top
            } else {
                path.floor
            };
            assert!(
                low >= surface - 0.0001,
                "{:?} at {t}: {low} below {surface}",
                path.item.part
            );
            if step == 12 {
                let top = surface + if path.on_plate { 0.032 } else { 0. };
                assert!(
                    (low - top).abs() <= 0.0011,
                    "{:?} at {low}, expected {top}",
                    path.item.part
                );
                if path.on_plate {
                    over_plate += 1;
                } else if surface == path.floor {
                    fallen += 1;
                } else {
                    cloth += 1;
                }
            }
        }
    }
    assert!(cloth > 0 && fallen > 0 && over_plate > 0);
    // Build the aim cache before the motion tick, then query the flying plate.
    g.hotel.surface_hit(vec3(6., 2., -4.), -Vec3::Y, 2.);
    advance(&mut g, 6);
    let flying = g
        .hotel
        .service
        .moving
        .iter()
        .find(|m| m.path.item.part == Part::Plate)
        .unwrap();
    let pose = g.hotel.room.opaque[&flying.row.shape][flying.row.slot].transform;
    let eye = pose.transform_point3(vec3(0., 0.06, 0.));
    let hit = g
        .hotel
        .surface_hit(eye, -pose.y_axis.truncate(), 0.055)
        .unwrap();
    assert_eq!(hit.owner, owner);
    assert!((hit.distance - 0.04).abs() < 0.001);
}

#[test]
fn removed_tables_share_the_budget_and_a_full_room_stays_editable() {
    let mut g = game();
    let mut used = 0;
    for _ in 0..9 {
        g.rule("create('table',18,1.5)", 0).unwrap();
        let solids = g.hotel.solids.len();
        let hit = g.scatter_service(vec3(18., 1.34, 1.5), 2., 3.);
        assert_eq!(g.hotel.solids.len(), solids);
        let finish = &g.mood.props.last().unwrap().finish;
        if used == LIMIT {
            assert!(!hit.changed && !hit.clatter && hit.glass.is_none());
            assert!(finish.spill.is_none());
            g.rule("w.snow=.25", 0).unwrap();
            assert_eq!(g.mood.snow, 0.25);
            return;
        }
        used += finish.spill.as_ref().unwrap().kicks.len();
        assert!(used <= LIMIT);
        g.rule("removeProp('table',18,1.5)", 0).unwrap();
    }
    panic!("did not reach the service budget");
}

#[test]
fn a_second_wave_uses_the_resting_pose_and_never_duplicates_shards_or_wine() {
    let mut g = game();
    g.rule("create('table',18,1.5)", 0).unwrap();
    let centre = vec3(18., 1.34, 1.5);
    let weak = g.scatter_service(centre, 2., 0.21);
    assert!(weak.changed && weak.glass.is_none());
    let first = g.mood.props.last().unwrap().finish.spill.clone().unwrap();
    let wine = |g: &Game| {
        g.hotel.room.alpha[&Shape::Setting(Part::Wine, true)]
            .iter()
            .map(|r| r.transform)
            .collect::<Vec<_>>()
    };
    let stains = wine(&g);
    assert!(!stains.is_empty());
    advance(&mut g, 110);
    let t = g.hotel.service.tables.last().unwrap();
    let old = t
        .rows
        .iter()
        .map(|r| t.frame.inverse() * g.hotel.room.opaque[&r.shape][r.slot].transform)
        .collect::<Vec<_>>();
    let strong = g.scatter_service(centre, 2., 3.);
    assert!(strong.changed && strong.clatter && strong.glass.is_some());
    assert_eq!(stains, wine(&g));
    let s = g.mood.props.last().unwrap().finish.spill.as_ref().unwrap();
    assert!(s.kicks.iter().any(|k| k.start.is_some()));
    for k in &s.kicks {
        if let Some((at, rot)) = k.start {
            let before = old[k.index as usize];
            assert!(at.abs_diff_eq(before.w_axis.truncate(), 1e-5));
            assert!(rot.is_normalized());
        }
    }
    assert!(s.kicks.len() > first.kicks.len());
    let mut seen = std::collections::BTreeSet::new();
    assert!(s.kicks.iter().all(|k| seen.insert(k.index)));
    let shards = g
        .hotel
        .room
        .opaque
        .get(&Shape::Setting(Part::Shard, false))
        .map_or(0, Vec::len);
    assert!(shards > 0);
    assert_eq!(shards, s.kicks.iter().filter(|k| k.broken).count() * SHARDS);
    advance(&mut g, 110);
    let _ = g.scatter_service(centre, 2., 0.3);
    assert_eq!(
        shards,
        g.hotel.room.opaque[&Shape::Setting(Part::Shard, false)].len()
    );
    assert_eq!(stains, wine(&g));
}

#[test]
fn a_wall_behind_the_receivers_stops_flying_pieces_including_glass() {
    let mut g = game();
    g.rule(
        "create('table',18,1.5);create('wall',18,3.27);styleProp('wall',18,3.27,{scale:3})",
        0,
    )
    .unwrap();
    let wall = g.hotel.solids[g.hotel.prop_solids.last().unwrap().start];
    let face = wall.center.z - wall.size.z * 0.5;
    let hit = g.scatter_service(vec3(18., 1.28, 0.4), 3., 2.6);
    assert!(hit.changed && hit.glass.is_some());
    for m in &g.hotel.service.moving {
        let mesh = g.hotel.room.source(m.row.shape).unwrap();
        for step in 0..=12 {
            let pose = m.frame * m.path.pose(m.path.end * (step as f32 / 12.));
            let z = mesh
                .parts
                .iter()
                .flat_map(|p| &p.vertices)
                .map(|v| pose.transform_point3(Vec3::from(v.position)).z)
                .fold(f32::NEG_INFINITY, f32::max);
            assert!(
                z <= face + 0.0001,
                "{:?} reached {z} past {face}, trajectory starts at {:?} with {:?} capped at {}",
                m.path.item.part,
                m.path.item.at,
                m.path.kick.velocity,
                m.path.kick.travel
            );
        }
    }
}

#[test]
fn no_gravity_drifts_to_a_bounded_pose_while_tiny_waves_leave_no_event() {
    let mut g = game();
    g.rule("w.gravity=0;create('table',18,1.5)", 0).unwrap();
    let centre = vec3(18., 1.34, 1.5);
    let weak = g.scatter_service(centre, 2., 0.05);
    assert!(!weak.changed && !weak.clatter && weak.glass.is_none());
    assert!(g.mood.props.last().unwrap().finish.spill.is_none());
    assert!(g.scatter_service(centre, 2., 1.2).changed);
    let m = g.hotel.service.moving[0];
    advance(&mut g, 130);
    assert!(g.hotel.service.still());
    let pose = g.hotel.room.opaque[&m.row.shape][m.row.slot].transform;
    assert!(pose.is_finite() && pose.w_axis.y > 0.9);
    g.rebuild();
    assert_eq!(
        g.hotel.room.opaque[&m.row.shape][m.row.slot].transform,
        pose
    );
    let current = |g: &Game| g.hotel.room.opaque[&m.row.shape][m.row.slot].transform;
    // Undo also swaps the prop list. The same falling plate must not rewind.
    g.rule("w.gravity=1;create('gift',15,2.35)", 0).unwrap();
    assert!(current(&g).abs_diff_eq(pose, 1e-5));
    assert!(!g.hotel.service.still());
    advance(&mut g, 10);
    let falling = current(&g);
    assert!(falling.w_axis.y < pose.w_axis.y);
    g.replay_edit(false, false).unwrap();
    assert!(current(&g).abs_diff_eq(falling, 1e-5));
    g.replay_edit(true, false).unwrap();
    advance(&mut g, 120);
    assert!(current(&g).w_axis.y < 0.9);
    assert!(g.hotel.service.still());
}

#[test]
fn scheduled_gravity_brings_airborne_settings_down_with_loose_props() {
    let mut g = game();
    g.rule(
        "w.gravity=0;create('table',18,1.5);create('gift',15,2.35)",
        0,
    )
    .unwrap();
    g.rule(
        "blast({x:18,y:1.34,z:1.5},2,1.2);inSeconds(1,'w.gravity=1')",
        0,
    )
    .unwrap();
    let plate = *g
        .hotel
        .service
        .moving
        .iter()
        .find(|m| m.path.item.part == Part::Plate)
        .unwrap();
    let pose = |g: &Game| g.hotel.room.opaque[&plate.row.shape][plate.row.slot].transform;
    advance(&mut g, 59);
    assert_eq!(g.mood.gravity, 0.);
    g.tick();
    let mid = pose(&g);
    assert_eq!(g.mood.gravity, 1.);
    assert!(mid.w_axis.y > 1. && mid.abs_diff_eq(plate.frame * plate.path.pose(1.), 1e-5));
    advance(&mut g, 240);
    let gift = g.world.bodies.last().unwrap().pose.w_axis.y;
    let y = pose(&g).w_axis.y;
    assert!((0.2..0.3).contains(&gift));
    assert!(y.abs() < 0.01, "plate at {y} with the gift at {gift}");
    assert!(g.hotel.service.still());
}

#[test]
fn undoing_gravity_keeps_the_current_flight_and_the_original_blast() {
    let mut g = game();
    g.rule("w.gravity=0", 0).unwrap();
    g.rule(WALL, 0).unwrap();
    let pieces = |g: &Game| {
        let room = &g.hotel.room;
        room.opaque
            .iter()
            .chain(&room.alpha)
            .filter(|(shape, _)| matches!(shape, Shape::Setting(..)))
            .flat_map(|(shape, rows)| rows.iter().map(move |r| (*shape, r.transform)))
            .collect::<Vec<_>>()
    };
    let kicks = spill(&g).kicks.clone();
    assert!(kicks.iter().any(|k| k.broken));
    let check = |g: &Game, before: Vec<(Shape, Mat4)>| {
        let after = pieces(g);
        assert_eq!(before.len(), after.len());
        for ((part, prev), (next, pose)) in before.into_iter().zip(after) {
            assert_eq!(part, next);
            assert!(prev.abs_diff_eq(pose, 1e-5), "{part:?}: {prev} -> {pose}");
        }
        assert_eq!(g.world.flight.serial, 1);
        assert_eq!(spill(g).kicks, kicks);
    };
    advance(&mut g, 37);
    let mid = pieces(&g);
    g.rule("w.gravity=1;alter('table.3',{color:0xa04d33})", 0)
        .unwrap();
    check(&g, mid);
    advance(&mut g, 10);
    let falling = pieces(&g);
    g.replay_edit(false, false).unwrap();
    assert_eq!(g.mood.gravity, 0.);
    check(&g, falling);
    advance(&mut g, 4);
    let drift = pieces(&g);
    g.replay_edit(true, false).unwrap();
    assert_eq!(g.mood.gravity, 1.);
    check(&g, drift);
    advance(&mut g, 2);
    let mid = pieces(&g);
    g.rebuild();
    assert_eq!(mid, pieces(&g));
    advance(&mut g, 150);
    assert!(g.hotel.service.still());
    let settled = pieces(&g);
    g.replay_edit(false, false).unwrap();
    assert!(g.hotel.service.still());
    assert_eq!(settled, pieces(&g));
    assert_eq!(
        spill(&g).flights.len(),
        kicks.len() + SHARDS * kicks.iter().filter(|k| k.broken).count()
    );
}

#[test]
fn directed_sweep_clears_a_rotated_table_without_breaking_glass() {
    let mut g = game();
    g.rule(
        "create('table',18,1.5);styleProp('table',18,1.5,{yaw:71})",
        0,
    )
    .unwrap();
    let before = g.mood.props.clone();
    g.rule("impulse({x:18,y:1.25,z:1.5},2.7,2.4,[0,0,1])", 0)
        .unwrap();
    let t = g.hotel.service.tables.last().unwrap();
    let kicks = &g
        .mood
        .props
        .last()
        .unwrap()
        .finish
        .spill
        .as_ref()
        .unwrap()
        .kicks;
    let count = kicks.len();
    assert!(count > 40 && kicks.iter().all(|k| !k.broken));
    assert!(kicks.iter().all(|k| {
        let velocity = t.frame.transform_vector3(k.velocity);
        velocity.z > 0. && velocity.x.abs() < 1e-4
    }));
    let landed_on_floor = g
        .hotel
        .service
        .moving
        .iter()
        .filter(|m| {
            let path = &m.path;
            (path.pose(path.end).w_axis.y - path.floor).abs() < 0.22
        })
        .count();
    assert!(landed_on_floor > count / 2, "{landed_on_floor} of {count}");
    assert_eq!(g.world.flight.serial, 0);
    advance(&mut g, 9);
    assert!(!g.hotel.service.still());
    g.replay_edit(false, false).unwrap();
    assert_eq!(g.mood.props, before);
    assert!(g.hotel.service.still());
    g.replay_edit(true, false).unwrap();
    assert_eq!(
        g.mood
            .props
            .last()
            .unwrap()
            .finish
            .spill
            .as_ref()
            .unwrap()
            .kicks
            .len(),
        count
    );
    advance(&mut g, 180);
    assert!(g.hotel.service.still());
}

#[test]
fn puck_hits_only_intersected_setting_and_feels_resistance() {
    // Compare two identical pucks on identical placed tables: one aims straight
    // through a full wineglass + place setting, the other glides over clear cloth.
    let mut hit_game = game();
    hit_game.rule("create('table',18,1.5)", 0).unwrap();
    let t = hit_game.hotel.service.tables.last().unwrap();
    let form = dream_scenery::form("table", t.seed).unwrap();
    let items = table_items(t.seed);
    let (glass_idx, glass) = items
        .iter()
        .enumerate()
        .find(|(_, it)| matches!(it.part, Part::Glass(true)))
        .unwrap();
    let glass_world = t.frame.transform_point3(glass.at);
    let table_center = t.frame.transform_point3(Vec3::Y * form.height);
    let radial_dir = (glass_world - table_center).xz().normalize();
    let start_xz = glass_world.xz() - radial_dir * 0.34;
    let vel_xz = radial_dir * 2.1;

    let puck_rule = format!(
        "const p=craft('Puck',{:.4},{:.4},[box('brass',[0,0.024,0],[0.15,0.048,0.15],0.006)]);
         styleProp('Puck',{:.4},{:.4},{{lift:{:.4}}});
         loose(p,{{mass:0.45,friction:0.04,restitution:0.15,linearDamping:0.02,velocity:[{:.4},0,{:.4}]}});",
        start_xz.x,
        start_xz.y,
        start_xz.x,
        start_xz.y,
        form.height + 0.002,
        vel_xz.x,
        vel_xz.y
    );
    hit_game.rule(&puck_rule, 0).unwrap();

    // Control puck: same launch offset/speed aimed at an open lane between two settings.
    let mut clear_game = game();
    clear_game.rule("create('table',18,1.5)", 0).unwrap();
    let clear_dir = Vec2::from_angle(std::f32::consts::PI / 8.).rotate(Vec2::Y);
    let clear_start = table_center.xz() + clear_dir * 0.25;
    let clear_vel = clear_dir * 2.1;
    let clear_rule = format!(
        "const p=craft('Puck',{:.4},{:.4},[box('brass',[0,0.024,0],[0.15,0.048,0.15],0.006)]);
         styleProp('Puck',{:.4},{:.4},{{lift:{:.4}}});
         loose(p,{{mass:0.45,friction:0.04,restitution:0.15,linearDamping:0.02,velocity:[{:.4},0,{:.4}]}});",
        clear_start.x,
        clear_start.y,
        clear_start.x,
        clear_start.y,
        form.height + 0.002,
        clear_vel.x,
        clear_vel.y
    );
    clear_game.rule(&clear_rule, 0).unwrap();

    let rev_before = hit_game.hotel.revision;
    advance(&mut hit_game, 18);
    advance(&mut clear_game, 18);

    // Intersected wineglass must react and spill wine without exploding the table.
    let prop_spill = hit_game
        .mood
        .props
        .iter()
        .find(|p| p.asset == "table")
        .unwrap()
        .finish
        .spill
        .as_deref()
        .expect("table should record spill on puck impact");
    assert!(
        prop_spill.kicks.iter().any(|k| k.index as usize == glass_idx),
        "intersected wineglass {glass_idx} must be kicked"
    );
    assert!(
        prop_spill.kicks.len() <= 8,
        "puck must not explode all settings, got {} kicks",
        prop_spill.kicks.len()
    );
    assert!(
        hit_game
            .hotel
            .room
            .alpha
            .get(&Shape::Setting(Part::Wine, true))
            .is_some_and(|v| !v.is_empty()),
        "knocked full wineglass must spill wine"
    );
    // Distant opposite settings must remain untouched.
    let opposite_plate = items
        .iter()
        .enumerate()
        .filter(|(_, it)| it.part == Part::Plate)
        .max_by(|(_, a), (_, b)| {
            a.at.distance_squared(glass.at)
                .total_cmp(&b.at.distance_squared(glass.at))
        })
        .unwrap()
        .0;
    assert!(
        !prop_spill
            .kicks
            .iter()
            .any(|k| k.index as usize == opposite_plate),
        "opposite plate must stay untouched"
    );
    // In-place update preserves pre-contact layout revision during flight (no full room rebuild).
    assert_eq!(hit_game.hotel.layout, Some(rev_before));
    assert_ne!(hit_game.hotel.revision, rev_before);

    // Puck hitting glass/setting must travel noticeably less far than the unobstructed puck.
    let puck_pos = |g: &Game| {
        g.world
            .bodies
            .iter()
            .find(|b| b.prop.name() == "Puck")
            .unwrap()
            .pose
            .w_axis
            .truncate()
            .xz()
    };
    let hit_dist = (puck_pos(&hit_game) - start_xz).dot(radial_dir);
    let clear_dist = (puck_pos(&clear_game) - clear_start).dot(clear_dir);
    assert!(
        hit_dist < clear_dist - 0.04,
        "setting contact should resist the puck: hit_dist={hit_dist:.3}, clear_dist={clear_dist:.3}"
    );
    // In-place transforms must match a full rebuild identically.
    let live_table = hit_game.hotel.service.tables.last().unwrap();
    let before_rebuild: Vec<Mat4> = live_table
        .rows
        .iter()
        .map(|r| hit_game.hotel.room.opaque[&r.shape][r.slot].transform)
        .collect();
    hit_game.rebuild();
    let after_table = hit_game.hotel.service.tables.last().unwrap();
    let after_rebuild: Vec<Mat4> = after_table
        .rows
        .iter()
        .map(|r| hit_game.hotel.room.opaque[&r.shape][r.slot].transform)
        .collect();
    assert_eq!(before_rebuild, after_rebuild);
}

#[test]
fn fast_body_swept_contact_catches_single_glass_without_tunneling_or_false_hits() {
    let mut g = game();
    g.rule("create('table',18,1.5)", 0).unwrap();
    let t = g.hotel.service.tables.last().unwrap();
    let form = dream_scenery::form("table", t.seed).unwrap();
    let items = table_items(t.seed);
    let (glass_idx, glass) = items
        .iter()
        .enumerate()
        .find(|(_, it)| matches!(it.part, Part::Glass(true)))
        .unwrap();
    let glass_world = t.frame.transform_point3(glass.at);
    // Tangent direction perpendicular to the table radius so we sweep cleanly
    // through JUST this one wineglass at 11.5 m/s (~0.19 m in a single tick).
    let radial_dir = (glass_world - t.frame.transform_point3(Vec3::Y * form.height))
        .xz()
        .normalize();
    let tangent = vec2(-radial_dir.y, radial_dir.x);
    let start_xz = glass_world.xz() - tangent * 0.095;
    let vel_xz = tangent * 11.5;

    let rule = format!(
        "const b=craft('Slug',{:.4},{:.4},[oval('brass',[0,0.032,0],[0.064,0.064,0.064])]);
         styleProp('Slug',{:.4},{:.4},{{lift:{:.4}}});
         loose(b,{{collider:'sphere',mass:0.55,friction:0.04,linearDamping:0,velocity:[{:.4},0,{:.4}]}});",
        start_xz.x,
        start_xz.y,
        start_xz.x,
        start_xz.y,
        form.height + 0.075,
        vel_xz.x,
        vel_xz.y
    );
    g.rule(&rule, 0).unwrap();

    // Advance exactly 1 tick: the slug crosses from -0.095m to +0.095m past the glass
    // (neither start nor end overlaps the r=0.041m glass with r=0.032m slug!).
    g.tick();

    let s = g
        .mood
        .props
        .iter()
        .find(|p| p.asset == "table")
        .unwrap()
        .finish
        .spill
        .as_deref()
        .expect("swept motion must catch fast slug in 1 tick");
    let glass_kick = s
        .kicks
        .iter()
        .find(|k| k.index as usize == glass_idx)
        .expect("fast slug must hit the exact wineglass it crossed");
    assert!(
        glass_kick.broken,
        "high-speed heavy slug should shatter the wineglass"
    );
    assert_eq!(
        s.kicks.len(),
        1,
        "only the single intersected wineglass should be kicked in this tick, got {:?}",
        s.kicks
    );
    assert_eq!(
        g.hotel
            .room
            .opaque
            .get(&Shape::Setting(Part::Shard, false))
            .map_or(0, Vec::len),
        SHARDS
    );

    // Separate check: a fast slug flying OVER the plates (above y=0.033) and beside
    // the wineglass must not trigger false contacts.
    let mut miss = game();
    miss.rule("create('table',18,1.5)", 0).unwrap();
    let plate = items.iter().find(|it| it.part == Part::Plate).unwrap();
    let plate_world = miss
        .hotel
        .service
        .tables
        .last()
        .unwrap()
        .frame
        .transform_point3(plate.at);
    let miss_start = plate_world.xz() - vec2(0.10, 0.);
    let miss_rule = format!(
        "const b=craft('High',{:.4},{:.4},[oval('brass',[0,0.025,0],[0.05,0.05,0.05])]);
         styleProp('High',{:.4},{:.4},{{lift:{:.4}}});
         loose(b,{{collider:'sphere',mass:0.3,linearDamping:0,velocity:[10,0,0]}});",
        miss_start.x,
        miss_start.y,
        miss_start.x,
        miss_start.y,
        form.height + 0.16
    );
    miss.rule(&miss_rule, 0).unwrap();
    miss.tick();
    assert!(
        miss.mood
            .props
            .iter()
            .find(|p| p.asset == "table")
            .unwrap()
            .finish
            .spill
            .is_none(),
        "body passing clear above plate and linen must not trigger contact"
    );
}

#[test]
fn idle_tabletop_body_stays_calm_and_sequential_contacts_avoid_room_rebuilds() {
    let mut g = game();
    let form = dream_scenery::form("table", table(&g).seed).unwrap();
    let table_c = table(&g).frame.transform_point3(Vec3::Y * form.height);

    // Calm resting block on an open patch of table.3 must leave it intact and untouched.
    let calm_xz = table_c.xz() + vec2(0., 0.30);
    let calm_rule = format!(
        "const b=craft('Calm',{:.4},{:.4},[box('wood',[0,0.04,0],[0.10,0.08,0.10])]);
         styleProp('Calm',{:.4},{:.4},{{lift:{:.4}}});
         loose(b,{{mass:0.5}});",
        calm_xz.x,
        calm_xz.y,
        calm_xz.x,
        calm_xz.y,
        form.height + 0.002
    );
    g.rule(&calm_rule, 0).unwrap();
    let rev_idle = g.hotel.revision;
    advance(&mut g, 25);
    assert_eq!(table(&g).rows.len(), 1);
    assert!(g.hotel.fixtures.get("table.3").unwrap().patch.spill.is_none());
    assert!(g.hotel.service.still());
    assert_eq!(g.hotel.revision, rev_idle);

    // Now launch a puck into a lit candle, then let a second puck hit a plate after
    // the table is already split. Verify in-place lamp dimming, surface_hit, and no rebuild.
    let items = table_items(table(&g).seed);
    let (candle_idx, candle) = items
        .iter()
        .enumerate()
        .find(|(_, it)| matches!(it.part, Part::Candle(_, true)))
        .unwrap();
    let candle_w = table(&g).frame.transform_point3(candle.at);
    let dir = (candle_w - table_c).xz().normalize();
    let start_c = candle_w.xz() - dir * 0.22;
    let lamp_before = g.hotel.lamps[table(&g).lamps.clone()][0].intensity;
    let rule_c = format!(
        "const p=craft('Striker',{:.4},{:.4},[box('brass',[0,0.03,0],[0.14,0.06,0.14])]);
         styleProp('Striker',{:.4},{:.4},{{lift:{:.4}}});
         loose(p,{{mass:0.7,friction:0.04,velocity:[{:.4},0,{:.4}]}});",
        start_c.x,
        start_c.y,
        start_c.x,
        start_c.y,
        form.height + 0.002,
        dir.x * 2.2,
        dir.y * 2.2
    );
    g.rule(&rule_c, 0).unwrap();
    let layout_before = g.hotel.revision;
    advance(&mut g, 12);

    assert!(
        spill(&g)
            .kicks
            .iter()
            .any(|k| k.index as usize == candle_idx),
        "candle must be knocked over"
    );
    let lamp_after = g.hotel.lamps[table(&g).lamps.clone()][0].intensity;
    assert!(
        lamp_after.length() < lamp_before.length() * 0.85,
        "extinguishing a candle must dim the table lamp in place: {lamp_before:?} -> {lamp_after:?}"
    );
    assert_eq!(
        g.hotel.layout,
        Some(layout_before),
        "in-place split must not trigger a full room layout rebuild"
    );
    // Surface picking must resolve the newly split table fixture cleanly.
    let plate_idx = items
        .iter()
        .position(|it| it.part == Part::Plate)
        .unwrap();
    let plate_row = table(&g).rows[plate_idx];
    let plate_pose = g.hotel.room.opaque[&plate_row.shape][plate_row.slot].transform;
    let eye = plate_pose.transform_point3(vec3(0., 0.08, 0.));
    let hit = g.hotel.surface_hit(eye, -Vec3::Y, 0.12).unwrap();
    assert_eq!(hit.owner, table(&g).owner);

    // Let everything settle, then ensure a second contact on an already-split table
    // still updates cleanly without rebuilding the room.
    advance(&mut g, 140);
    assert!(g.hotel.service.still());
    assert_eq!(g.hotel.layout, None);
    let plate_w = plate_pose.w_axis.truncate();
    let p_dir = (plate_w - table_c).xz().normalize();
    let p_start = plate_w.xz() - p_dir * 0.28;
    let rule_p = format!(
        "const p2=craft('Second',{:.4},{:.4},[box('brass',[0,0.03,0],[0.14,0.06,0.14])]);
         styleProp('Second',{:.4},{:.4},{{lift:{:.4}}});
         loose(p2,{{mass:0.6,friction:0.04,velocity:[{:.4},0,{:.4}]}});",
        p_start.x,
        p_start.y,
        p_start.x,
        p_start.y,
        form.height + 0.002,
        p_dir.x * 2.4,
        p_dir.y * 2.4
    );
    g.rule(&rule_p, 0).unwrap();
    let layout_second = g.hotel.revision;
    advance(&mut g, 12);
    assert!(
        spill(&g).kicks.iter().any(|k| k.index as usize == plate_idx),
        "second contact must kick the intersected plate"
    );
    assert_eq!(
        g.hotel.layout,
        Some(layout_second),
        "second contact on already-split table must not rebuild the room"
    );
}

#[test]
fn light_body_bounces_or_stalls_on_heavy_plate_and_never_exceeds_service_budget() {
    let mut g = game();
    g.rule("create('table',18,1.5)", 0).unwrap();
    let t = g.hotel.service.tables.last().unwrap();
    let form = dream_scenery::form("table", t.seed).unwrap();
    let items = table_items(t.seed);
    let (plate_idx, plate) = items
        .iter()
        .enumerate()
        .find(|(_, it)| it.part == Part::Plate)
        .unwrap();
    let plate_w = t.frame.transform_point3(plate.at);
    let table_c = t.frame.transform_point3(Vec3::Y * form.height);
    let dir = (plate_w - table_c).xz().normalize();
    let start_xz = plate_w.xz() - dir * 0.25;
    let rule = format!(
        "const m=craft('Marble',{:.4},{:.4},[oval('glass',[0,0.018,0],[0.036,0.036,0.036])]);
         styleProp('Marble',{:.4},{:.4},{{lift:{:.4}}});
         loose(m,{{collider:'sphere',mass:0.06,friction:0.04,restitution:0.25,linearDamping:0.02,velocity:[{:.4},0,{:.4}]}});",
        start_xz.x,
        start_xz.y,
        start_xz.x,
        start_xz.y,
        form.height + 0.002,
        dir.x * 2.0,
        dir.y * 2.0
    );
    g.rule(&rule, 0).unwrap();
    advance(&mut g, 20);
    let s = g
        .mood
        .props
        .iter()
        .find(|p| p.asset == "table")
        .unwrap()
        .finish
        .spill
        .as_deref()
        .expect("marble should register contact with heavy plate");
    let pk = s
        .kicks
        .iter()
        .find(|k| k.index as usize == plate_idx)
        .expect("plate should be nudged");
    assert!(
        pk.velocity.xz().length() < 0.75,
        "light marble should only nudge heavy plate gently, got {:?}",
        pk.velocity
    );
    let marble_pos = g
        .world
        .bodies
        .iter()
        .find(|b| b.prop.name() == "Marble")
        .unwrap()
        .pose
        .w_axis
        .truncate()
        .xz();
    let forward_travel = (marble_pos - start_xz).dot(dir);
    assert!(
        forward_travel < 0.28,
        "light marble should stall/rebound on heavy plate instead of sailing through: forward_travel={forward_travel:.3}"
    );

    // Exhaust the service budget, then confirm a fresh tabletop puck stays bounded at LIMIT.
    let mut g_full = game();
    let mut used = 0;
    for _ in 0..9 {
        g_full.rule("create('table',18,1.5)", 0).unwrap();
        let hit = g_full.scatter_service(vec3(18., 1.34, 1.5), 2., 3.);
        let finish = &g_full.mood.props.last().unwrap().finish;
        if used == LIMIT {
            assert!(!hit.changed);
            break;
        }
        used += finish.spill.as_ref().unwrap().kicks.len();
        g_full.rule("removeProp('table',18,1.5)", 0).unwrap();
    }
    assert_eq!(used, LIMIT);
    let t_full = g_full.hotel.service.tables.last().unwrap();
    let f_full = dream_scenery::form("table", t_full.seed).unwrap();
    let g_item = table_items(t_full.seed)
        .into_iter()
        .find(|it| matches!(it.part, Part::Glass(_)))
        .unwrap();
    let gw = t_full.frame.transform_point3(g_item.at);
    let tc = t_full.frame.transform_point3(Vec3::Y * f_full.height);
    let gdir = (gw - tc).xz().normalize();
    let gstart = gw.xz() - gdir * 0.22;
    let budget_rule = format!(
        "const b=craft('Capped',{:.4},{:.4},[box('brass',[0,0.03,0],[0.14,0.06,0.14])]);
         styleProp('Capped',{:.4},{:.4},{{lift:{:.4}}});
         loose(b,{{mass:0.5,friction:0.04,velocity:[{:.4},0,{:.4}]}});",
        gstart.x,
        gstart.y,
        gstart.x,
        gstart.y,
        f_full.height + 0.002,
        gdir.x * 3.0,
        gdir.y * 3.0
    );
    g_full.rule(&budget_rule, 0).unwrap();
    advance(&mut g_full, 12);
    assert!(
        g_full
            .mood
            .props
            .iter()
            .find(|p| p.asset == "table")
            .unwrap()
            .finish
            .spill
            .is_none(),
        "loose-body contact must respect LIMIT once the service budget is full"
    );
}

#[test]
fn scaled_rotated_and_mezzanine_tables_respond_in_place_without_duplicating_wine() {
    let mut g = game();
    g.enable_frame();
    g.rule("mezzanine(true)", 0).unwrap();
    g.rule(
        "alter('table.3',{x:18,z:1.5,yaw:37,scale:0.85,color:0xa04d33})",
        0,
    )
    .unwrap();
    let t = table(&g);
    let form = dream_scenery::form("table", t.seed).unwrap();
    let items = table_items(t.seed);
    let (glass_idx, glass) = items
        .iter()
        .enumerate()
        .find(|(_, it)| matches!(it.part, Part::Glass(true)))
        .unwrap();
    let gw = t.frame.transform_point3(glass.at);
    let tc = t.frame.transform_point3(Vec3::Y * form.height);
    let dir = (gw - tc).xz().normalize();
    let start_xz = gw.xz() - dir * 0.24;
    let top_y = tc.y + 0.002;
    let rule1 = format!(
        "const p=craft('P1',{:.4},{:.4},[box('brass',[0,0.025,0],[0.12,0.05,0.12])]);
         styleProp('P1',{:.4},{:.4},{{lift:{:.4}}});
         loose(p,{{mass:0.35,friction:0.04,velocity:[{:.4},0,{:.4}]}});",
        start_xz.x,
        start_xz.y,
        start_xz.x,
        start_xz.y,
        top_y,
        dir.x * 1.6,
        dir.y * 1.6
    );
    g.rule(&rule1, 0).unwrap();
    let rev0 = g.hotel.revision;
    advance(&mut g, 14);

    assert_eq!(g.hotel.layout, Some(rev0));
    let k1 = spill(&g)
        .kicks
        .iter()
        .find(|k| k.index as usize == glass_idx)
        .expect("rotated scaled wineglass must be knocked");
    assert!(!k1.broken, "gentle knock should tip wineglass intact");
    let wine_count = g
        .hotel
        .room
        .alpha
        .get(&Shape::Setting(Part::Wine, true))
        .map_or(0, Vec::len);
    assert!(wine_count > 0);
    // Mezzanine mirror draws must remain synchronized in-place.
    for row in &table(&g).rows {
        let m = &g.hotel.room.opaque[&row.shape];
        assert_eq!(
            crate::mezzanine::reflect() * m[row.slot].transform,
            m[row.upper.unwrap().0].transform
        );
    }

    // Wait for the tipped glass to settle, then hit it again at its resting pose
    // with a fast slug so it shatters without duplicating the wine stain.
    advance(&mut g, 140);
    assert!(g.hotel.service.still());
    let g_row = table(&g).rows[glass_idx];
    let resting_pose = g.hotel.room.opaque[&g_row.shape][g_row.slot].transform;
    let resting = resting_pose.transform_point3(Vec3::Y * 0.092);
    let s2 = resting.xz() - dir * 0.14;
    let rule2 = format!(
        "const p2=craft('P2',{:.4},{:.4},[oval('brass',[0,0.03,0],[0.06,0.06,0.06])]);
         styleProp('P2',{:.4},{:.4},{{lift:{:.4}}});
         loose(p2,{{collider:'sphere',mass:0.75,friction:0.04,linearDamping:0,velocity:[{:.4},0,{:.4}]}});",
        s2.x,
        s2.y,
        s2.x,
        s2.y,
        (resting.y - 0.03).max(0.01),
        dir.x * 7.5,
        dir.y * 7.5
    );
    g.rule(&rule2, 0).unwrap();
    advance(&mut g, 5);
    let k2 = spill(&g)
        .kicks
        .iter()
        .find(|k| k.index as usize == glass_idx)
        .unwrap();
    assert!(k2.start.is_some(), "second hit must start from resting pose");
    assert!(k2.broken, "hard second hit must shatter the settled glass");
    assert_eq!(
        g.hotel.room.alpha[&Shape::Setting(Part::Wine, true)].len(),
        wine_count,
        "second hit on already-spilled glass must never duplicate wine stain"
    );
}

#[test]
fn in_place_candle_extinguish_bumps_lamps_revision_while_layout_stays_pinned() {
    let mut g = game();
    g.rule("w.gravity=0", 0).unwrap();
    let form = dream_scenery::form("table", table(&g).seed).unwrap();
    let tc = table(&g).frame.transform_point3(Vec3::Y * form.height);
    let items = table_items(table(&g).seed);
    let candle = items
        .iter()
        .find(|it| matches!(it.part, Part::Candle(_, true)))
        .unwrap();
    let cw = table(&g).frame.transform_point3(candle.at);
    let dir = (cw - tc).xz().normalize();
    let start = cw.xz() - dir * 0.20;
    let rule = format!(
        "const p=craft('Snuffer',{:.4},{:.4},[box('brass',[0,0.04,0],[0.14,0.08,0.14])]);
         styleProp('Snuffer',{:.4},{:.4},{{lift:{:.4}}});
         loose(p,{{mass:0.7,friction:0.04,linearDamping:0,velocity:[{:.4},0,{:.4}]}});",
        start.x,
        start.y,
        start.x,
        start.y,
        form.height + 0.01,
        dir.x * 2.5,
        dir.y * 2.5
    );
    g.rule(&rule, 0).unwrap();
    let rev_before = g.hotel.revision;
    let lamps_rev_before = g.hotel.lamps_revision;
    let lamp_before = g.hotel.lamps[table(&g).lamps.clone()][0].intensity;
    advance(&mut g, 12);
    assert!(!g.hotel.service.still());
    assert_eq!(g.hotel.layout, Some(rev_before));
    assert!(
        g.hotel.lamps[table(&g).lamps.clone()][0].intensity.length() < lamp_before.length() * 0.85,
        "candle lamp must dim in place"
    );
    assert_ne!(
        g.hotel.lamps_revision, lamps_rev_before,
        "extinguishing a candle must bump lamps_revision so Renderer re-bakes light fields while layout is pinned"
    );
}

#[test]
fn unrelated_undo_preserves_natural_spills_for_both_fixtures_and_props() {
    // 1. Unrelated fixture edit undone after a loose puck spills table.3.
    let mut g = game();
    g.rule("alter('table.1',{color:0x334455})", 0).unwrap();
    let form = dream_scenery::form("table", table(&g).seed).unwrap();
    let tc = table(&g).frame.transform_point3(Vec3::Y * form.height);
    let items = table_items(table(&g).seed);
    let (glass_idx, glass) = items
        .iter()
        .enumerate()
        .find(|(_, it)| matches!(it.part, Part::Glass(true)))
        .unwrap();
    let gw = table(&g).frame.transform_point3(glass.at);
    let dir = (gw - tc).xz().normalize();
    let start = gw.xz() - dir * 0.24;
    let puck_rule = format!(
        "const p=craft('Puck',{:.4},{:.4},[box('brass',[0,0.03,0],[0.14,0.06,0.14])]);
         styleProp('Puck',{:.4},{:.4},{{lift:{:.4}}});
         loose(p,{{mass:0.8,friction:0.04,velocity:[{:.4},0,{:.4}]}});",
        start.x,
        start.y,
        start.x,
        start.y,
        form.height + 0.002,
        dir.x * 5.0,
        dir.y * 5.0
    );
    g.rule(&puck_rule, 0).unwrap();
    advance(&mut g, 12);
    let saved_spill = spill(&g).clone();
    assert!(saved_spill.kicks.iter().any(|k| k.index as usize == glass_idx));
    assert!(g.hotel.fixtures.validate().is_ok());

    // Undo puck spawn, then undo unrelated table.1 recolor: table.3 spill must survive both.
    g.replay_edit(false, true).unwrap();
    assert_eq!(spill(&g), &saved_spill);
    g.replay_edit(false, true).unwrap();
    assert!(!g.mood.fixes.contains_key("table.1"));
    assert_eq!(spill(&g), &saved_spill);
    // Redo table.1 recolor: table.3 spill still survives.
    g.replay_edit(true, true).unwrap();
    assert_eq!(
        g.mood.fixes.get("table.1").and_then(|f| f.color),
        Some(0x334455)
    );
    assert_eq!(spill(&g), &saved_spill);

    // Explicit restoreFixture after natural spill still undoes and redoes cleanly.
    g.rule("restoreFixture('table.3')", 0).unwrap();
    assert!(!g.mood.fixes.contains_key("table.3"));
    g.replay_edit(false, true).unwrap();
    assert_eq!(spill(&g), &saved_spill);
    g.replay_edit(true, true).unwrap();
    assert!(!g.mood.fixes.contains_key("table.3"));

    // 2. Placed table prop keeps its natural spill when the puck's own rule is undone.
    let mut g2 = game();
    g2.rule("create('table',18,1.5)", 0).unwrap();
    let t2 = g2.hotel.service.tables.last().unwrap();
    let f2 = dream_scenery::form("table", t2.seed).unwrap();
    let g2_items = table_items(t2.seed);
    let g2_glass = g2_items
        .iter()
        .find(|it| matches!(it.part, Part::Glass(true)))
        .unwrap();
    let gw2 = t2.frame.transform_point3(g2_glass.at);
    let tc2 = t2.frame.transform_point3(Vec3::Y * f2.height);
    let d2 = (gw2 - tc2).xz().normalize();
    let s2 = gw2.xz() - d2 * 0.24;
    let p2_rule = format!(
        "const p=craft('Puck',{:.4},{:.4},[box('brass',[0,0.03,0],[0.14,0.06,0.14])]);
         styleProp('Puck',{:.4},{:.4},{{lift:{:.4}}});
         loose(p,{{mass:0.7,friction:0.04,velocity:[{:.4},0,{:.4}]}});",
        s2.x,
        s2.y,
        s2.x,
        s2.y,
        f2.height + 0.002,
        d2.x * 3.5,
        d2.y * 3.5
    );
    g2.rule(&p2_rule, 0).unwrap();
    advance(&mut g2, 12);
    let prop_spill = g2
        .mood
        .props
        .iter()
        .find(|p| p.asset == "table")
        .unwrap()
        .finish
        .spill
        .clone()
        .expect("placed table should be spilled");
    // Undo puck creation: placed table must keep its spill (matching fixture behavior).
    g2.replay_edit(false, true).unwrap();
    assert!(g2.mood.props.iter().all(|p| p.name() != "Puck"));
    assert_eq!(
        g2.mood
            .props
            .iter()
            .find(|p| p.asset == "table")
            .unwrap()
            .finish
            .spill
            .as_ref(),
        Some(&prop_spill)
    );
    // Undo table creation removes the table; redo restores it with its spill intact.
    g2.replay_edit(false, true).unwrap();
    assert!(g2.mood.props.iter().all(|p| p.asset != "table"));
    g2.replay_edit(true, true).unwrap();
    assert_eq!(
        g2.mood
            .props
            .iter()
            .find(|p| p.asset == "table")
            .unwrap()
            .finish
            .spill
            .as_ref(),
        Some(&prop_spill)
    );
}

#[test]
fn portal_crossing_hits_exit_glass_without_tunneling_or_phantom_wall_chords() {
    // 1. Long-distance portal (> 1m) whose exit opens at tabletop height right before a wineglass.
    // Lift table above floor standing clearance (2.0m) so the portal opens right at tabletop level.
    let mut g = game();
    g.rule(
        "w.gravity=0;create('table',18,1.5);styleProp('table',18,1.5,{lift:2.0})",
        0,
    )
    .unwrap();
    let t = g.hotel.service.tables.last().unwrap();
    let items = table_items(t.seed);
    let (glass_idx, glass) = items
        .iter()
        .enumerate()
        .find(|(_, it)| matches!(it.part, Part::Glass(true)))
        .unwrap();
    let gw = t.frame.transform_point3(glass.at);
    // Place exit portal 0.08m in front of the wineglass along -Z (facing +Z toward glass),
    // and entry portal 6m away at (12, 1.5) facing +Z so crossing entry at +9 m/s exits into the glass.
    let exit_x = gw.x;
    let exit_z = gw.z - 0.08;
    let entry_x = 12.0;
    let entry_z = 1.5;
    let portal_rule = format!(
        "portal([{entry_x:.4},{entry_z:.4},0],[{exit_x:.4},{exit_z:.4},180],{{width:1.4,height:3.6}});"
    );
    g.rule(&portal_rule, 0).unwrap();
    let slug_rule = format!(
        "const s=craft('PortalSlug',{entry_x:.4},{:.4},[oval('brass',[0,0.032,0],[0.064,0.064,0.064])]);
         styleProp('PortalSlug',{entry_x:.4},{:.4},{{lift:{:.4}}});
         loose(s,{{collider:'sphere',mass:0.6,linearDamping:0,velocity:[0,0,9.0]}});",
        entry_z - 0.05,
        entry_z - 0.05,
        gw.y + 0.08,
    );
    g.rule(&slug_rule, 0).unwrap();
    g.tick();
    let prop_spill = g
        .mood
        .props
        .iter()
        .find(|p| p.asset == "table")
        .unwrap()
        .finish
        .spill
        .as_deref()
        .expect("exit leg on portal crossing tick must catch the wineglass without tunneling");
    assert!(
        prop_spill.kicks.iter().any(|k| k.index as usize == glass_idx),
        "wineglass {glass_idx} directly past exit portal must be hit on the crossing tick"
    );

    // 2. Close-distance portal (<= 1.0m) straddling a table setting: chord crosses glass,
    // but entry and exit legs stay clear of it -> zero phantom hits.
    let mut g2 = game();
    g2.rule(
        "w.gravity=0;create('table',18,1.5);styleProp('table',18,1.5,{lift:2.0})",
        0,
    )
    .unwrap();
    let t2 = g2.hotel.service.tables.last().unwrap();
    let glass2 = table_items(t2.seed)
        .into_iter()
        .find(|it| matches!(it.part, Part::Glass(true)))
        .unwrap();
    let gw2 = t2.frame.transform_point3(glass2.at);
    // Entry at gw2.x - 0.48 facing +X (yaw = -90 deg), exit at gw2.x + 0.48 facing +X (0.96m <= 1.0m apart).
    // Moving from gw2.x - 0.53 in +X enters at -0.48 and exits at +0.48 -> never visits gw2.x!
    let p2_rule = format!(
        "portal([{:.4},{:.4},-90],[{:.4},{:.4},90],{{width:1.4,height:3.6}});",
        gw2.x - 0.48,
        gw2.z,
        gw2.x + 0.48,
        gw2.z
    );
    g2.rule(&p2_rule, 0).unwrap();
    let s2_rule = format!(
        "const s=craft('Chord',{:.4},{:.4},[oval('brass',[0,0.03,0],[0.06,0.06,0.06])]);
         styleProp('Chord',{:.4},{:.4},{{lift:{:.4}}});
         loose(s,{{collider:'sphere',mass:0.5,linearDamping:0,velocity:[6.0,0,0]}});",
        gw2.x - 0.53,
        gw2.z,
        gw2.x - 0.53,
        gw2.z,
        gw2.y + 0.08
    );
    g2.rule(&s2_rule, 0).unwrap();
    g2.tick();
    assert!(
        g2.mood
            .props
            .iter()
            .find(|p| p.asset == "table")
            .unwrap()
            .finish
            .spill
            .is_none(),
        "close portal jump must never sweep a phantom chord through settings between entry and exit"
    );

    // 3. Blocked portal bounce resets b.pose = prev_pose, yet entry leg still catches a glass before the door.
    let mut g3 = game();
    g3.rule(
        "w.gravity=0;create('table',18,1.5);styleProp('table',18,1.5,{lift:2.0})",
        0,
    )
    .unwrap();
    let t3 = g3.hotel.service.tables.last().unwrap();
    let (glass3_idx, glass3) = table_items(t3.seed)
        .into_iter()
        .enumerate()
        .find(|(_, it)| matches!(it.part, Part::Glass(true)))
        .unwrap();
    let gw3 = t3.frame.transform_point3(glass3.at);
    // Entry portal 0.07m past the wineglass, with height=2.7 so the slug at y=gw3.y+0.08 (~2.86m)
    // hits the lintel (height..height+0.36) and bounces back to prev_pose on the same tick!
    let p3_rule = format!(
        "portal([{:.4},{:.4},0],[12,1.5,0],{{width:1.4,height:2.7}});",
        gw3.x,
        gw3.z + 0.07
    );
    g3.rule(&p3_rule, 0).unwrap();
    let s3_rule = format!(
        "const s=craft('Bounce',{:.4},{:.4},[oval('brass',[0,0.032,0],[0.064,0.064,0.064])]);
         styleProp('Bounce',{:.4},{:.4},{{lift:{:.4}}});
         loose(s,{{collider:'sphere',mass:0.55,linearDamping:0,velocity:[0,0,9.0]}});",
        gw3.x,
        gw3.z - 0.06,
        gw3.x,
        gw3.z - 0.06,
        gw3.y + 0.08
    );
    g3.rule(&s3_rule, 0).unwrap();
    let before_z = g3.world.bodies.last().unwrap().pose.w_axis.z;
    let bounce_id = g3.world.bodies.last().unwrap().id;
    g3.tick();
    let after_z = g3.world.bodies.last().unwrap().pose.w_axis.z;
    let (bounce_vel, _) = g3.world.body_velocity(bounce_id);
    assert!(
        (after_z - before_z).abs() < 1e-4,
        "blocked lintel should bounce body back to prev_pose on crossing tick: {before_z} -> {after_z}"
    );
    assert!(
        bounce_vel.z <= 0.05 && -bounce_vel.z <= 0.16 * 9.0 + 0.05,
        "blocked entry dish hit must not accelerate reflected body away from portal: vel={bounce_vel:?}"
    );
    let bounce_spill = g3
        .mood
        .props
        .iter()
        .find(|p| p.asset == "table")
        .unwrap()
        .finish
        .spill
        .as_deref()
        .expect("entry leg before bounced portal must still catch the wineglass");
    assert!(
        bounce_spill
            .kicks
            .iter()
            .any(|k| k.index as usize == glass3_idx),
        "wineglass {glass3_idx} before bounced portal must be hit"
    );
}

#[test]
fn vertical_drops_hit_plates_cutlery_and_napkins_off_center() {
    // 1. Small 0.036m die dropped 0.20m above a Plate at 0.06m off center with velocity [0, -3, 0].
    let mut g = game();
    g.rule("create('table',18,1.5)", 0).unwrap();
    let t = g.hotel.service.tables.last().unwrap();
    let form = dream_scenery::form("table", t.seed).unwrap();
    let items = table_items(t.seed);
    let (plate_idx, plate) = items
        .iter()
        .enumerate()
        .find(|(_, it)| it.part == Part::Plate)
        .unwrap();
    let pw = t.frame.transform_point3(plate.at);
    // Offset 0.08m along plate local X (outside the 0.046m napkin, well inside r=0.172m plate).
    let off = (t.frame.transform_vector3(plate.rotation * Vec3::X))
        .xz()
        .normalize()
        * 0.08;
    let drop_xz = pw.xz() + off;
    let rule = format!(
        "const d=craft('Die',{:.4},{:.4},[box('brass',[0,0.018,0],[0.036,0.036,0.036])]);
         styleProp('Die',{:.4},{:.4},{{lift:{:.4}}});
         loose(d,{{mass:0.15,linearDamping:0,velocity:[0,-3.0,0]}});",
        drop_xz.x,
        drop_xz.y,
        drop_xz.x,
        drop_xz.y,
        form.height + 0.10
    );
    g.rule(&rule, 0).unwrap();
    advance(&mut g, 6);
    let s = g
        .mood
        .props
        .iter()
        .find(|p| p.asset == "table")
        .unwrap()
        .finish
        .spill
        .as_deref()
        .expect("vertical drop onto off-center plate must register impact");
    assert!(
        s.kicks.iter().any(|k| k.index as usize == plate_idx),
        "off-center falling die must kick the plate"
    );

    // 2. Vertical drop onto cutlery (Silver).
    let mut g_silver = game();
    g_silver.rule("create('table',18,1.5)", 0).unwrap();
    let ts = g_silver.hotel.service.tables.last().unwrap();
    let (silver_idx, silver) = items
        .iter()
        .enumerate()
        .find(|(_, it)| matches!(it.part, Part::Silver(_)))
        .unwrap();
    let sw = ts.frame.transform_point3(silver.at);
    let silver_rule = format!(
        "const b=craft('Ball',{:.4},{:.4},[oval('brass',[0,0.03,0],[0.06,0.06,0.06])]);
         styleProp('Ball',{:.4},{:.4},{{lift:{:.4}}});
         loose(b,{{collider:'sphere',mass:0.3,linearDamping:0,velocity:[0,-3.0,0]}});",
        sw.x,
        sw.z,
        sw.x,
        sw.z,
        form.height + 0.08
    );
    g_silver.rule(&silver_rule, 0).unwrap();
    advance(&mut g_silver, 5);
    let ss = g_silver
        .mood
        .props
        .iter()
        .find(|p| p.asset == "table")
        .unwrap()
        .finish
        .spill
        .as_deref()
        .expect("vertical drop onto cutlery must register impact");
    assert!(
        ss.kicks.iter().any(|k| k.index as usize == silver_idx),
        "falling sphere must kick cutlery"
    );

    // 3. Vertical drop onto napkin (Linen).
    let mut g_linen = game();
    g_linen.rule("create('table',18,1.5)", 0).unwrap();
    let tl = g_linen.hotel.service.tables.last().unwrap();
    let (linen_idx, linen) = items
        .iter()
        .enumerate()
        .find(|(_, it)| matches!(it.part, Part::Linen(_)))
        .unwrap();
    let lw = tl.frame.transform_point3(linen.at);
    let linen_rule = format!(
        "const b=craft('Ball',{:.4},{:.4},[oval('brass',[0,0.03,0],[0.06,0.06,0.06])]);
         styleProp('Ball',{:.4},{:.4},{{lift:{:.4}}});
         loose(b,{{collider:'sphere',mass:0.3,linearDamping:0,velocity:[0,-3.0,0]}});",
        lw.x,
        lw.z,
        lw.x,
        lw.z,
        form.height + 0.14
    );
    g_linen.rule(&linen_rule, 0).unwrap();
    advance(&mut g_linen, 5);
    let sl = g_linen
        .mood
        .props
        .iter()
        .find(|p| p.asset == "table")
        .unwrap()
        .finish
        .spill
        .as_deref()
        .expect("vertical drop onto napkin must register impact");
    assert!(
        sl.kicks.iter().any(|k| k.index as usize == linen_idx),
        "falling sphere must kick napkin"
    );
}

#[test]
fn inverted_mezzanine_vertical_hit_gives_downward_reaction_and_clean_surfaces() {
    let mut g = game();
    g.enable_frame();
    g.rule("mezzanine(true);w.gravity=0", 0).unwrap();
    let t = table(&g);
    let owner = t.owner;
    let items = table_items(t.seed);
    let (plate_idx, plate) = items
        .iter()
        .enumerate()
        .find(|(_, it)| it.part == Part::Plate)
        .unwrap();
    let upper_frame = crate::mezzanine::reflect() * t.frame;
    let pw = upper_frame.transform_point3(plate.at);
    let off = (upper_frame.transform_vector3(plate.rotation * Vec3::X))
        .xz()
        .normalize()
        * 0.08;
    let hit_xz = pw.xz() + off;
    // Launch upward (+Y) in 0g from lift=3.5 at 9.0 m/s until it strikes the
    // downward-facing top of the upper mirrored plate (y ~ 11.0m).
    let rule = format!(
        "const b=craft('UpBall',{:.4},{:.4},[oval('brass',[0,0.04,0],[0.08,0.08,0.08])]);
         styleProp('UpBall',{:.4},{:.4},{{lift:3.5}});
         loose(b,{{collider:'sphere',mass:0.35,linearDamping:0,velocity:[0,9.0,0]}});",
        hit_xz.x,
        hit_xz.y,
        hit_xz.x,
        hit_xz.y
    );
    g.rule(&rule, 0).unwrap();
    let mut impact_vy_before = None;
    let mut impact_vy_after = None;
    for _ in 0..80 {
        let prev_y = g.world.bodies.last().unwrap().pose.w_axis.y;
        let had_hit = g
            .hotel
            .fixtures
            .get("table.3")
            .unwrap()
            .patch
            .spill
            .is_some();
        g.tick();
        let next_y = g.world.bodies.last().unwrap().pose.w_axis.y;
        if !had_hit
            && g.hotel
                .fixtures
                .get("table.3")
                .unwrap()
                .patch
                .spill
                .is_some()
        {
            impact_vy_before = Some((next_y - prev_y) / DT);
            g.tick();
            let post_y = g.world.bodies.last().unwrap().pose.w_axis.y;
            impact_vy_after = Some((post_y - next_y) / DT);
            break;
        }
    }
    assert!(
        spill(&g).kicks.iter().any(|k| k.index as usize == plate_idx),
        "upward ball must hit the inverted mezzanine plate"
    );
    let vy_before = impact_vy_before.expect("should record impact tick");
    let vy_after = impact_vy_after.expect("should record post-impact tick");
    assert!(
        vy_after < vy_before - 1.0,
        "inverted mezzanine reaction impulse must oppose upward velocity along -Y: vy_before={vy_before:.2}, vy_after={vy_after:.2}"
    );

    // Hidden intact table must contribute zero triangles at origin in visit_support.
    let mut origin_tris = 0usize;
    g.hotel.visit_support(owner, |tri| {
        if tri.iter().all(|v| v.length_squared() < 1e-6) {
            origin_tris += 1;
        }
    });
    assert_eq!(origin_tris, 0, "hidden Mat4::ZERO draws must be skipped in visit_support");

    // Upper split draws must belong to SurfaceOwner::Room (matching mezzanine::build),
    // while lower split draws belong to `owner`.
    let untouched_plate = items
        .iter()
        .enumerate()
        .find(|&(i, it)| it.part == Part::Plate && i != plate_idx)
        .unwrap()
        .0;
    let row = table(&g).rows[untouched_plate];
    let lower_pose = g.hotel.room.opaque[&row.shape][row.slot].transform;
    let upper_pose = g.hotel.room.opaque[&row.shape][row.upper.unwrap().0].transform;
    let lower_hit = g
        .hotel
        .surface_hit(lower_pose.transform_point3(vec3(0., 0.08, 0.)), -Vec3::Y, 0.12)
        .unwrap();
    assert_eq!(lower_hit.owner, owner);
    let upper_hit = g
        .hotel
        .surface_hit(upper_pose.transform_point3(vec3(0., 0.08, 0.)), Vec3::Y, 0.12)
        .unwrap();
    assert_eq!(upper_hit.owner, SurfaceOwner::Room);
}

#[test]
fn tight_table_bounds_glass_startle_fixture_limit_and_multi_tick_on_plate() {
    // 1. Tight bounds + guest startle on shattered wineglass.
    let mut g = game();
    let form = dream_scenery::form("table", table(&g).seed).unwrap();
    let tc = table(&g).frame.transform_point3(Vec3::Y * form.height);
    let items = table_items(table(&g).seed);
    let (glass_idx, glass) = items
        .iter()
        .enumerate()
        .find(|(_, it)| matches!(it.part, Part::Glass(true)))
        .unwrap();
    let gw = table(&g).frame.transform_point3(glass.at);
    // Aim a watching guest right at the wineglass from 2.2m away.
    let watcher = 8;
    let watch_pos = gw.xz() + vec2(0., 2.2);
    g.people[watcher].pos = watch_pos;
    g.people[watcher].yaw = crate::data::bearing(gw.xz() - watch_pos);
    g.people[watcher].motion.reaction = None;

    let radial_dir = (gw - tc).xz().normalize();
    let tangent = vec2(-radial_dir.y, radial_dir.x);
    let start_xz = gw.xz() - tangent * 0.095;
    let vel_xz = tangent * 10.5;
    let rule = format!(
        "const b=craft('ShardSlug',{:.4},{:.4},[oval('brass',[0,0.032,0],[0.064,0.064,0.064])]);
         styleProp('ShardSlug',{:.4},{:.4},{{lift:{:.4}}});
         loose(b,{{collider:'sphere',mass:0.55,linearDamping:0,velocity:[{:.4},0,{:.4}]}});",
        start_xz.x,
        start_xz.y,
        start_xz.x,
        start_xz.y,
        form.height + 0.075,
        vel_xz.x,
        vel_xz.y
    );
    g.rule(&rule, 0).unwrap();
    g.people[watcher].motion.reaction = None;
    let tension_before = g.r.tension;
    g.tick();
    assert!(
        spill(&g)
            .kicks
            .iter()
            .any(|k| k.index as usize == glass_idx && k.broken),
        "fast slug must shatter glass"
    );
    assert!(
        g.people[watcher].motion.reaction.is_some(),
        "watching guest must startle when loose body shatters wineglass"
    );
    assert_eq!(g.r.tension, tension_before);
    // Only the glass shattered (broken stem is skipped in bounds); tabletop bounds stay off the floor.
    let bounds = table(&g).bounds;
    assert!(
        bounds[0].y > form.height - 0.05,
        "bounds must stay on tabletop when no intact piece landed on floor: {bounds:?}"
    );
    assert!(
        bounds[1].x < 1.5 && bounds[0].x > -1.5,
        "bounds must stay tight instead of expanding to a 4.25m cylinder: {bounds:?}"
    );

    // 2. Simultaneous multi-table hits in one tick must never exceed FIXTURE_LIMIT.
    let mut g_lim = game();
    let hit_spec = |g: &Game, id: &str| {
        let t = g
            .hotel
            .service
            .tables
            .iter()
            .find(|t| matches!(t.owner, SurfaceOwner::Fixture(i) if g.hotel.fixtures.all[i].id == id))
            .unwrap();
        let f = dream_scenery::form("table", t.seed).unwrap();
        let gl = table_items(t.seed)
            .into_iter()
            .find(|it| matches!(it.part, Part::Glass(_)))
            .unwrap();
        let gw = t.frame.transform_point3(gl.at);
        let tc = t.frame.transform_point3(Vec3::Y * f.height);
        let r = (gw - tc).xz().normalize();
        let tan = vec2(-r.y, r.x);
        (gw.xz() - tan * 0.08, tan * 10.0, f.height + 0.075)
    };
    let (s3, v3, y3) = hit_spec(&g_lim, "table.3");
    let (s4, v4, y4) = hit_spec(&g_lim, "table.4");
    let dual_rule = format!(
        "const a=craft('Hit3',{:.4},{:.4},[oval('brass',[0,0.032,0],[0.064,0.064,0.064])]);
         styleProp('Hit3',{:.4},{:.4},{{lift:{:.4}}});
         loose(a,{{collider:'sphere',mass:0.5,linearDamping:0,velocity:[{:.4},0,{:.4}]}});
         const b=craft('Hit4',{:.4},{:.4},[oval('brass',[0,0.032,0],[0.064,0.064,0.064])]);
         styleProp('Hit4',{:.4},{:.4},{{lift:{:.4}}});
         loose(b,{{collider:'sphere',mass:0.5,linearDamping:0,velocity:[{:.4},0,{:.4}]}});",
        s3.x, s3.y, s3.x, s3.y, y3, v3.x, v3.y, s4.x, s4.y, s4.x, s4.y, y4, v4.x, v4.y
    );
    g_lim.rule(&dual_rule, 0).unwrap();
    while g_lim.mood.fixes.len() + 1 < crate::data::FIXTURE_LIMIT {
        let idx = g_lim.mood.fixes.len();
        g_lim.mood.fixes.insert(
            format!("dummy.{idx}"),
            Alteration {
                color: Some(0x223344),
                ..Default::default()
            },
        );
    }
    assert_eq!(g_lim.mood.fixes.len(), crate::data::FIXTURE_LIMIT - 1);
    g_lim.tick();
    assert_eq!(
        g_lim.mood.fixes.len(),
        crate::data::FIXTURE_LIMIT,
        "simultaneous multi-table hits must cap at FIXTURE_LIMIT ({})",
        crate::data::FIXTURE_LIMIT
    );

    // 3. Multi-tick plate kick updates on_plate for already-flying pieces identically to rebuild().
    let mut g_mp = game();
    g_mp.rule("create('table',18,1.5)", 0).unwrap();
    let table_idx = g_mp.hotel.service.tables.len() - 1;
    let seed = g_mp.hotel.service.tables[table_idx].seed;
    let t_items = table_items(seed);
    let plate_idx = t_items.iter().position(|it| it.part == Part::Plate).unwrap();
    let silver_idx = plate_idx + 1;
    assert!(matches!(t_items[silver_idx].part, Part::Silver(_)));
    let to_plate = (t_items[plate_idx].at - t_items[silver_idx].at).xz();
    // Tick 1: kick the fork onto the stationary plate's position.
    let fork_kick = Kick {
        index: silver_idx as u8,
        tick: g_mp.step_no,
        velocity: xz(to_plate * 5.0, 0.9),
        gravity: 9.81,
        travel: 1.5,
        spin: 0.4,
        broken: false,
        start: None,
        wine: None,
    };
    let owner = g_mp.hotel.service.tables[table_idx].owner;
    let SurfaceOwner::Prop(prop_i) = owner else {
        unreachable!()
    };
    record_kicks(&mut g_mp.mood.props[prop_i].finish, seed, &[fork_kick]);
    let sp1 = (**g_mp.mood.props[prop_i].finish.spill.as_ref().unwrap()).clone();
    let pt1 = g_mp.mood.props[prop_i].finish.clone();
    g_mp.hotel
        .apply_service_kicks(table_idx, &[fork_kick], &sp1, &pt1, g_mp.step_no);
    assert!(
        g_mp.hotel
            .service
            .moving
            .iter()
            .find(|m| m.piece == silver_idx * STRIDE)
            .unwrap()
            .path
            .on_plate,
        "fork aimed onto plate should initially have on_plate = true"
    );
    advance(&mut g_mp, 2);
    // Tick 3: while fork is still airborne, kick the plate far out from underneath it.
    let plate_kick = Kick {
        index: plate_idx as u8,
        tick: g_mp.step_no,
        velocity: vec3(2.8, 0.9, 0.),
        gravity: 9.81,
        travel: 2.5,
        spin: 0.5,
        broken: false,
        start: None,
        wine: None,
    };
    record_kicks(&mut g_mp.mood.props[prop_i].finish, seed, &[plate_kick]);
    let sp2 = (**g_mp.mood.props[prop_i].finish.spill.as_ref().unwrap()).clone();
    let pt2 = g_mp.mood.props[prop_i].finish.clone();
    g_mp.hotel
        .apply_service_kicks(table_idx, &[plate_kick], &sp2, &pt2, g_mp.step_no);
    assert!(
        !g_mp
            .hotel
            .service
            .moving
            .iter()
            .find(|m| m.piece == silver_idx * STRIDE)
            .unwrap()
            .path
            .on_plate,
        "kicking plate out from under airborne fork must clear on_plate in place"
    );
    advance(&mut g_mp, 120);
    assert!(g_mp.hotel.service.still());
    let live_poses: Vec<Mat4> = g_mp
        .hotel
        .service
        .tables
        .last()
        .unwrap()
        .rows
        .iter()
        .map(|r| g_mp.hotel.room.opaque[&r.shape][r.slot].transform)
        .collect();
    g_mp.rebuild();
    let rebuilt_poses: Vec<Mat4> = g_mp
        .hotel
        .service
        .tables
        .last()
        .unwrap()
        .rows
        .iter()
        .map(|r| g_mp.hotel.room.opaque[&r.shape][r.slot].transform)
        .collect();
    assert_eq!(
        live_poses, rebuilt_poses,
        "in-place multi-tick on_plate updates must match rebuild() identically"
    );
}

#[test]
fn bounced_portal_entry_plate_hit_never_accelerates_rebound_while_traversal_preserves_drag() {
    // 1. Blocked portal entry hitting a heavy plate must not accelerate the reflected body away.
    let mut g = game();
    g.rule(
        "w.gravity=0;create('table',18,1.5);styleProp('table',18,1.5,{lift:2.0})",
        0,
    )
    .unwrap();
    let t = g.hotel.service.tables.last().unwrap();
    let (plate_idx, plate) = table_items(t.seed)
        .into_iter()
        .enumerate()
        .find(|(_, it)| it.part == Part::Plate)
        .unwrap();
    let pw = t.frame.transform_point3(plate.at);
    // Entry portal 0.12m before plate center (past the plate's -Z rim at -0.172m),
    // with height=2.7 so slug at y=pw.y+0.034 (~2.79m) hits the plate rim then the lintel on tick 1.
    let p_rule = format!(
        "portal([{:.4},{:.4},0],[12,1.5,0],{{width:1.4,height:2.7}});",
        pw.x,
        pw.z - 0.12
    );
    g.rule(&p_rule, 0).unwrap();
    let s_rule = format!(
        "const s=craft('PlateBounce',{:.4},{:.4},[oval('brass',[0,0.032,0],[0.064,0.064,0.064])]);
         styleProp('PlateBounce',{:.4},{:.4},{{lift:{:.4}}});
         loose(s,{{collider:'sphere',mass:0.55,restitution:0.35,linearDamping:0,velocity:[0,0,9.0]}});",
        pw.x,
        pw.z - 0.23,
        pw.x,
        pw.z - 0.23,
        pw.y + 0.002
    );
    g.rule(&s_rule, 0).unwrap();
    let id = g.world.bodies.last().unwrap().id;
    let start_z = g.world.bodies.last().unwrap().pose.w_axis.z;
    g.tick();
    let (vel, _) = g.world.body_velocity(id);
    let pure_bounce_speed = 0.35 * 9.0;
    let plate_spill = g
        .mood
        .props
        .iter()
        .find(|p| p.asset == "table")
        .unwrap()
        .finish
        .spill
        .as_deref()
        .expect("blocked entry leg must hit the plate before the portal");
    assert!(
        plate_spill.kicks.iter().any(|k| k.index as usize == plate_idx),
        "plate {plate_idx} before blocked portal must be kicked"
    );
    assert!(
        vel.z <= 0.05,
        "bounced body must not reverse back into blocked portal: vel={vel:?}"
    );
    assert!(
        -vel.z < pure_bounce_speed - 0.15,
        "plate collision before blocked portal must slow rebound instead of accelerating it away: rebound={} vs pure={pure_bounce_speed}",
        -vel.z
    );
    advance(&mut g, 3);
    let later_z = g.world.bodies.last().unwrap().pose.w_axis.z;
    assert!(
        later_z <= start_z + 0.02,
        "bounced body must stay on entry side after rebound: start={start_z} later={later_z}"
    );

    // 2. Successful portal traversal hitting the same plate on the entry leg preserves transformed drag.
    let run_traversal = |with_table: bool| -> (Vec3, bool) {
        let mut gt = game();
        if with_table {
            gt.rule(
                "w.gravity=0;create('table',18,1.5);styleProp('table',18,1.5,{lift:2.0})",
                0,
            )
            .unwrap();
        } else {
            gt.rule("w.gravity=0", 0).unwrap();
        }
        // Entry at (pw.x, pw.z - 0.12, yaw 0°) -> Exit at (12, 1.5, yaw 90°): +Z maps to -X.
        let pr = format!(
            "portal([{:.4},{:.4},0],[12,1.5,90],{{width:1.4,height:3.6}});",
            pw.x,
            pw.z - 0.12
        );
        gt.rule(&pr, 0).unwrap();
        let sr = format!(
            "const s=craft('PlatePass',{:.4},{:.4},[oval('brass',[0,0.032,0],[0.064,0.064,0.064])]);
             styleProp('PlatePass',{:.4},{:.4},{{lift:{:.4}}});
             loose(s,{{collider:'sphere',mass:0.55,restitution:0.35,linearDamping:0,velocity:[0,0,9.0]}});",
            pw.x,
            pw.z - 0.23,
            pw.x,
            pw.z - 0.23,
            pw.y + 0.002
        );
        gt.rule(&sr, 0).unwrap();
        let bid = gt.world.bodies.last().unwrap().id;
        gt.tick();
        let pos = gt.world.bodies.last().unwrap().pose.w_axis.truncate();
        assert!(pos.x < 13.5, "body must cross to exit portal: pos={pos:?}");
        let (v, _) = gt.world.body_velocity(bid);
        let hit_plate = gt
            .mood
            .props
            .iter()
            .find(|p| p.asset == "table")
            .and_then(|p| p.finish.spill.as_deref())
            .is_some_and(|s| s.kicks.iter().any(|k| k.index as usize == plate_idx));
        (v, hit_plate)
    };
    let (v_clear, _) = run_traversal(false);
    let (v_plate, hit_plate) = run_traversal(true);
    assert!(hit_plate, "entry leg on open traversal must hit plate");
    let exit_dir = v_clear.normalize();
    let clear_speed = v_clear.dot(exit_dir);
    let plate_speed = v_plate.dot(exit_dir);
    assert!(
        plate_speed > 0.5 && plate_speed < clear_speed - 0.5,
        "transformed plate drag must slow traversal along exit direction: plate={plate_speed:.2} clear={clear_speed:.2} (v_plate={v_plate:?}, v_clear={v_clear:?})"
    );
}

#[test]
fn added_table_candle_extinguish_skips_empty_lamp_rebake() {
    let mut g = game();
    g.rule("create('table',18,1.5)", 0).unwrap();
    let t = g.hotel.service.tables.last().unwrap();
    assert!(
        t.lamps.is_empty(),
        "added prop table should have an empty lamps range"
    );
    let form = dream_scenery::form("table", t.seed).unwrap();
    let tc = t.frame.transform_point3(Vec3::Y * form.height);
    let (candle_idx, candle) = table_items(t.seed)
        .into_iter()
        .enumerate()
        .find(|(_, it)| matches!(it.part, Part::Candle(_, true)))
        .unwrap();
    let cw = t.frame.transform_point3(candle.at);
    let radial_dir = (cw - tc).xz().normalize();
    let tangent = vec2(-radial_dir.y, radial_dir.x);
    let start_xz = cw.xz() - tangent * 0.11;
    let vel_xz = tangent * 8.0;
    let rule = format!(
        "const b=craft('Snuffer',{:.4},{:.4},[oval('brass',[0,0.032,0],[0.064,0.064,0.064])]);
         styleProp('Snuffer',{:.4},{:.4},{{lift:{:.4}}});
         loose(b,{{collider:'sphere',mass:0.55,linearDamping:0,velocity:[{:.4},0,{:.4}]}});",
        start_xz.x,
        start_xz.y,
        start_xz.x,
        start_xz.y,
        form.height + 0.09,
        vel_xz.x,
        vel_xz.y
    );
    g.rule(&rule, 0).unwrap();
    let lamps_before = g.hotel.lamps_revision;
    let lit_before = g.hotel.service.tables.last().unwrap().lit_candles;
    advance(&mut g, 3);
    let after = g.hotel.service.tables.last().unwrap();
    assert!(
        after.lit_candles < lit_before,
        "candle {candle_idx} on added table must extinguish"
    );
    assert_eq!(
        g.hotel.lamps_revision, lamps_before,
        "extinguishing a candle on an added table with empty lamps range must not bump lamps_revision"
    );
}

#[test]
fn settled_fork_restores_to_cloth_when_underlying_plate_moves_later() {
    let mut g = game();
    g.enable_frame();
    g.rule("mezzanine(true)", 0).unwrap();
    let table_idx = g
        .hotel
        .service
        .tables
        .iter()
        .position(|t| matches!(t.owner, SurfaceOwner::Fixture(i) if g.hotel.fixtures.all[i].id == "table.3"))
        .unwrap();
    let seed = g.hotel.service.tables[table_idx].seed;
    let owner = g.hotel.service.tables[table_idx].owner;
    let SurfaceOwner::Fixture(fix_i) = owner else {
        unreachable!()
    };
    let fix_id = g.hotel.fixtures.all[fix_i].id.clone();
    let t_items = table_items(seed);
    let plate_idx = t_items.iter().position(|it| it.part == Part::Plate).unwrap();
    let silver_idx = plate_idx + 1;
    assert!(matches!(t_items[silver_idx].part, Part::Silver(_)));
    let to_plate = (t_items[plate_idx].at - t_items[silver_idx].at).xz();

    // 1. Kick the fork onto the stationary plate and let it completely settle.
    let fork_kick = Kick {
        index: silver_idx as u8,
        tick: g.step_no,
        velocity: xz(to_plate * 5.0, 0.9),
        gravity: 9.81,
        travel: 1.5,
        spin: 0.4,
        broken: false,
        start: None,
        wine: None,
    };
    {
        let target = g.mood.fixes.entry(fix_id.clone()).or_default();
        record_kicks(target, seed, &[fork_kick]);
    }
    let sp1 = (**g.mood.fixes[&fix_id].spill.as_ref().unwrap()).clone();
    g.hotel.fixtures.set_spill(fix_i, sp1.clone());
    let pt1 = g.hotel.fixtures.all[fix_i].patch.clone();
    g.hotel
        .apply_service_kicks(table_idx, &[fork_kick], &sp1, &pt1, g.step_no);
    advance(&mut g, 120);
    assert!(
        g.hotel.service.still(),
        "fork must be completely settled before plate moves"
    );
    let fork_row = g.hotel.service.tables[table_idx].rows[silver_idx];
    let y_on_plate = g.hotel.room.opaque[&fork_row.shape][fork_row.slot]
        .transform
        .w_axis
        .y;
    let upper_y_on_plate = g.hotel.room.opaque[&fork_row.shape][fork_row.upper.unwrap().0]
        .transform
        .w_axis
        .y;

    // 2. Later kick the underlying plate away while the fork is settled (not in `moving`).
    let plate_kick = Kick {
        index: plate_idx as u8,
        tick: g.step_no,
        velocity: vec3(2.8, 0.9, 0.),
        gravity: 9.81,
        travel: 2.5,
        spin: 0.5,
        broken: false,
        start: None,
        wine: None,
    };
    {
        let target = g.mood.fixes.entry(fix_id.clone()).or_default();
        record_kicks(target, seed, &[plate_kick]);
    }
    let sp2 = (**g.mood.fixes[&fix_id].spill.as_ref().unwrap()).clone();
    g.hotel.fixtures.set_spill(fix_i, sp2.clone());
    let pt2 = g.hotel.fixtures.all[fix_i].patch.clone();
    g.hotel
        .apply_service_kicks(table_idx, &[plate_kick], &sp2, &pt2, g.step_no);

    let y_on_cloth = g.hotel.room.opaque[&fork_row.shape][fork_row.slot]
        .transform
        .w_axis
        .y;
    let upper_y_on_cloth = g.hotel.room.opaque[&fork_row.shape][fork_row.upper.unwrap().0]
        .transform
        .w_axis
        .y;
    assert!(
        (y_on_plate - y_on_cloth - 0.032).abs() < 1e-3,
        "settled fork must drop 0.032m from plate back onto cloth: before={y_on_plate:.4} after={y_on_cloth:.4}"
    );
    assert!(
        (upper_y_on_cloth - upper_y_on_plate - 0.032).abs() < 1e-3,
        "mirrored upper settled fork must drop in lockstep: before={upper_y_on_plate:.4} after={upper_y_on_cloth:.4}"
    );

    // 3. Let the plate settle, then verify every lower and upper draw matches rebuild() identically.
    advance(&mut g, 120);
    assert!(g.hotel.service.still());
    let live_poses: Vec<(Mat4, Mat4)> = g.hotel.service.tables[table_idx]
        .rows
        .iter()
        .map(|r| {
            (
                g.hotel.room.opaque[&r.shape][r.slot].transform,
                g.hotel.room.opaque[&r.shape][r.upper.unwrap().0].transform,
            )
        })
        .collect();
    g.rebuild();
    let rebuilt_idx = g
        .hotel
        .service
        .tables
        .iter()
        .position(|t| matches!(t.owner, SurfaceOwner::Fixture(i) if g.hotel.fixtures.all[i].id == "table.3"))
        .unwrap();
    let rebuilt_poses: Vec<(Mat4, Mat4)> = g.hotel.service.tables[rebuilt_idx]
        .rows
        .iter()
        .map(|r| {
            (
                g.hotel.room.opaque[&r.shape][r.slot].transform,
                g.hotel.room.opaque[&r.shape][r.upper.unwrap().0].transform,
            )
        })
        .collect();
    assert_eq!(
        live_poses, rebuilt_poses,
        "settled fork restoration after later plate kick must match rebuild() identically"
    );
}
