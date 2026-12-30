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
