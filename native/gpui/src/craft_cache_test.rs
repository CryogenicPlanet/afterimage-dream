use super::*;
use crate::game::Game;
use dream_scenery::{
    Asset,
    design::{Design, Material, Piece, Shape as DesignShape},
};
use glam::{Mat4, Quat, vec3};
use std::{rc::Rc, time::Instant};

fn asset_bit_eq(a: &Asset, b: &Asset) -> bool {
    a.boxes.len() == b.boxes.len()
        && a.boxes
            .iter()
            .zip(&b.boxes)
            .all(|(x, y)| x.map(f32::to_bits) == y.map(f32::to_bits))
        && a.parts.len() == b.parts.len()
        && a.parts.iter().zip(&b.parts).all(|(p, q)| {
            p.material == q.material
                && p.color.map(f32::to_bits) == q.color.map(f32::to_bits)
                && p.roughness.to_bits() == q.roughness.to_bits()
                && p.metal.to_bits() == q.metal.to_bits()
                && p.emission.to_bits() == q.emission.to_bits()
                && p.indices == q.indices
                && p.vertices.len() == q.vertices.len()
                && p.vertices.iter().zip(&q.vertices).all(|(u, v)| {
                    u.position.map(f32::to_bits) == v.position.map(f32::to_bits)
                        && u.normal.map(f32::to_bits) == v.normal.map(f32::to_bits)
                        && u.uv.map(f32::to_bits) == v.uv.map(f32::to_bits)
                })
        })
}

fn solids_bit_eq(a: &[Solid], b: &[Solid]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            x.step == y.step
                && x.center.to_array().map(f32::to_bits) == y.center.to_array().map(f32::to_bits)
                && x.size.to_array().map(f32::to_bits) == y.size.to_array().map(f32::to_bits)
        })
}

fn craft_assets(h: &Hotel) -> Vec<Rc<Asset>> {
    h.room
        .designs
        .iter()
        .filter_map(|&shape| h.room.source(shape))
        .collect()
}

fn sample_lamp_design() -> Design {
    Design::parse(
        r#"{
            "name": "lantern-arch",
            "parts": [
                {
                    "finish": "brass",
                    "form": {
                        "kind": "sweep",
                        "sections": [
                            [-0.9, 0.0, 0.0, 0.08, 0.08, 0.0],
                            [-0.9, 1.4, 0.0, 0.09, 0.08, 15.0],
                            [0.0, 2.2, 0.0, 0.11, 0.09, 0.0],
                            [0.9, 1.4, 0.0, 0.09, 0.08, -15.0],
                            [0.9, 0.0, 0.0, 0.08, 0.08, 0.0]
                        ]
                    }
                },
                {
                    "finish": "light",
                    "at": [0.0, 2.08, 0.0],
                    "form": { "kind": "oval", "size": [0.18, 0.22, 0.18] }
                },
                {
                    "finish": "glass",
                    "at": [0.0, 2.08, 0.0],
                    "form": { "kind": "ring", "radius": 0.16, "tube": 0.025 }
                }
            ]
        }"#,
    )
    .unwrap()
}

#[test]
fn craft_cache_reuses_rc_and_solids_across_restage_undo_redo_and_glow() {
    let mut g = Game::new(1).unwrap();
    let pedestal = r#"
        craft("pedestal", 2, -2, [
            box("wood", [0, 0.45, 0], [0.9, 0.9, 0.9], 0.03),
            oval("light", [0, 0.98, 0], [0.22, 0.22, 0.22]),
            hoop("glass", [0, 0.98, 0], 0.24, 0.03)
        ]);
    "#;
    g.rule(pedestal, 0).unwrap();
    let initial_assets = craft_assets(&g.hotel);
    assert_eq!(initial_assets.len(), 1);
    let (hits0, misses0, entries0, bytes0) = g.hotel.crafts.stats();
    assert_eq!(misses0, 1);
    assert_eq!(entries0, 1);
    assert!(bytes0 > 0);

    // footprint/single_prop on the same prop hits the warm cache.
    let placed_prop = g.mood.props.last().unwrap().clone();
    let fp = g.hotel.footprint(&placed_prop);
    assert!(!fp.is_empty());
    let (hits_fp, misses_fp, _, _) = g.hotel.crafts.stats();
    assert_eq!(misses_fp, misses0);
    assert_eq!(hits_fp, hits0 + 1);

    // Unrelated fixture edit restages the whole room: craft must be a warm hit.
    g.rule(r#"alter("chair.1", {color: 0x336699})"#, 0).unwrap();
    let (hits1, misses1, _, _) = g.hotel.crafts.stats();
    assert_eq!(misses1, misses_fp, "unrelated restage must not rebuild craft");
    assert_eq!(hits1, hits_fp + 1);
    let after_fixture = craft_assets(&g.hotel);
    assert_eq!(after_fixture.len(), 1);
    assert!(
        Rc::ptr_eq(&initial_assets[0], &after_fixture[0]),
        "warm restage must share Rc<Asset>"
    );

    // Cosmetic styleProp (color/roughness/metal) keeps transform and design identical.
    g.rule(
        r#"styleProp("pedestal", 2, -2, {color: 0xaa3344, roughness: 0.25, metal: 0.7})"#,
        0,
    )
    .unwrap();
    let (hits2, misses2, _, _) = g.hotel.crafts.stats();
    assert_eq!(misses2, misses1, "cosmetic styleProp must reuse craft");
    assert_eq!(hits2, hits1 + 1);
    assert!(Rc::ptr_eq(&initial_assets[0], &craft_assets(&g.hotel)[0]));

    // Exact parity against a fresh uncached Hotel::stage.
    let fresh = Hotel::stage(&g.dream, &g.mood, &g.set);
    assert!(solids_bit_eq(&g.hotel.solids, &fresh.solids));
    assert!(asset_bit_eq(
        &craft_assets(&g.hotel)[0],
        &craft_assets(&fresh)[0]
    ));

    // Glow on a light-bearing design produces a distinct powered mesh.
    g.rule(r#"styleProp("pedestal", 2, -2, {glow: 4})"#, 0)
        .unwrap();
    let lit_asset = craft_assets(&g.hotel)[0].clone();
    assert!(!Rc::ptr_eq(&initial_assets[0], &lit_asset));
    let fresh_lit = Hotel::stage(&g.dream, &g.mood, &g.set);
    assert!(asset_bit_eq(&lit_asset, &craft_assets(&fresh_lit)[0]));
    let (hits_lit, misses_lit, _, _) = g.hotel.crafts.stats();
    assert_eq!(misses_lit, misses2 + 1);

    // Undo glow -> returns to original unlit Rc<Asset> on a warm hit.
    g.quick_effect("undo").unwrap().unwrap();
    let (hits_u, misses_u, _, _) = g.hotel.crafts.stats();
    assert_eq!(misses_u, misses_lit, "undo glow must hit cached unlit craft");
    assert_eq!(hits_u, hits_lit + 1);
    assert!(Rc::ptr_eq(&initial_assets[0], &craft_assets(&g.hotel)[0]));

    // Redo glow -> returns to cached lit Rc<Asset> on a warm hit.
    g.quick_effect("redo").unwrap().unwrap();
    let (hits_r, misses_r, _, _) = g.hotel.crafts.stats();
    assert_eq!(misses_r, misses_u, "redo glow must hit cached lit craft");
    assert_eq!(hits_r, hits_u + 1);
    assert!(Rc::ptr_eq(&lit_asset, &craft_assets(&g.hotel)[0]));

    // Remove craft, then undo -> restored craft is still warm in the world cache.
    g.rule(r#"removeProp("pedestal", 2, -2)"#, 0).unwrap();
    assert!(craft_assets(&g.hotel).is_empty());
    let (hits_rm, misses_rm, _, _) = g.hotel.crafts.stats();
    g.quick_effect("undo").unwrap().unwrap();
    let (hits_back, misses_back, _, _) = g.hotel.crafts.stats();
    assert_eq!(misses_back, misses_rm, "undo removal must hit world cache");
    assert_eq!(hits_back, hits_rm + 1);
    assert!(Rc::ptr_eq(&lit_asset, &craft_assets(&g.hotel)[0]));
}

#[test]
fn craft_cache_preserves_transform_edits_and_followup_support_builds() {
    let mut g = Game::new(1).unwrap();
    let base_props = g.mood.props.len();
    // Place a plinth and a follow-up ornament resting on it in one edit.
    let rule = r#"
        buildHere("plinth", [
            box("stone", [0, 0.4, 0], [1.2, 0.8, 1.2], 0.02)
        ]);
        buildHere("urn", [
            turn("porcelain", [[0.0, 0.0], [0.14, 0.0], [0.18, 0.25], [0.1, 0.45], [0.0, 0.45]])
        ], { on: "plinth" });
    "#;
    g.rule(rule, 0).unwrap();
    assert_eq!(g.mood.props.len(), base_props + 2);
    assert!(g.mood.props[base_props + 1].support.is_some());
    let assets_before = craft_assets(&g.hotel);
    assert_eq!(assets_before.len(), 2);
    // `sites/support.rs` built `plinth` via `single_prop`, so `staged_hotel`
    // already got a warm hit for it!
    assert!(
        g.hotel.crafts.stats().0 >= 1,
        "expected support single_prop -> staged_hotel warm hit"
    );

    // Move the plinth (carries the supported urn) -> new transforms must miss
    // and produce exact collisions matching a fresh uncached stage.
    let p0 = g.mood.props[base_props].at();
    let target_x = if p0.x > 0. { p0.x - 1.2 } else { p0.x + 1.2 };
    let move_rule = format!(
        r#"moveProp("plinth", {}, {}, {}, {}); styleProp("plinth", {}, {}, {{yaw: 35}})"#,
        p0.x, p0.y, target_x, p0.y, target_x, p0.y
    );
    g.rule(&move_rule, 0).unwrap();
    let fresh = Hotel::stage(&g.dream, &g.mood, &g.set);
    assert!(solids_bit_eq(&g.hotel.solids, &fresh.solids));
    for (cached, raw) in craft_assets(&g.hotel).iter().zip(craft_assets(&fresh)) {
        assert!(asset_bit_eq(cached, &raw));
    }

    // Undo and redo the move+yaw: both directions hit cached entries.
    let (h0, m0, _, _) = g.hotel.crafts.stats();
    g.quick_effect("undo").unwrap().unwrap();
    let (h1, m1, _, _) = g.hotel.crafts.stats();
    assert_eq!(m1, m0, "undo move+yaw must hit prior cached entries");
    assert_eq!(h1, h0 + 2);
    for (a, b) in assets_before.iter().zip(craft_assets(&g.hotel)) {
        assert!(Rc::ptr_eq(a, &b));
    }
    g.quick_effect("redo").unwrap().unwrap();
    let (h2, m2, _, _) = g.hotel.crafts.stats();
    assert_eq!(m2, m1, "redo move+yaw must hit moved cached entries");
    assert_eq!(h2, h1 + 2);
}

#[test]
fn craft_cache_rejects_invalid_inputs_distinguishes_signed_zero_and_bounds_lru() {
    let cache = CraftCache::default();
    let valid = sample_lamp_design();
    let root = Mat4::from_rotation_translation(Quat::from_rotation_y(0.42), vec3(1.5, 0., -2.0));

    let (m1, s1) = cache.instance(&valid, root).unwrap();
    let (m2, s2) = cache.instance(&valid, root).unwrap();
    assert!(Rc::ptr_eq(&m1, &m2));
    assert!(Rc::ptr_eq(&s1, &s2));
    assert_eq!(cache.stats().0, 1);
    assert_eq!(cache.stats().1, 1);

    // Non-finite transform is rejected and never cached.
    let bad_root = Mat4::from_translation(vec3(f32::NAN, 0., 0.));
    assert_eq!(
        cache.instance(&valid, bad_root).unwrap_err(),
        "Invalid transform"
    );
    let inf_root = Mat4::from_translation(vec3(f32::INFINITY, 0., 0.));
    assert_eq!(
        cache.instance(&valid, inf_root).unwrap_err(),
        "Invalid transform"
    );

    // Invalid designs (NaN, detached, below floor) are rejected even when
    // derived from a warm cached design.
    let mut nan_design = valid.clone();
    nan_design.parts[1].at[0] = f32::NAN;
    assert!(cache.instance(&nan_design, root).is_err());

    let mut below_floor = valid.clone();
    below_floor.parts[1].at[1] = -0.5;
    assert!(cache.instance(&below_floor, root).is_err());

    let mut detached = valid.clone();
    detached.parts.push(Piece {
        at: [0., 1.0, 0.],
        angles: [0.; 3],
        repeat: 1,
        orbit: 0.,
        array: None,
        finish: Material::Gold,
        color: None,
        glow: None,
        form: DesignShape::Box {
            size: [0.1, 0.1, 0.1],
            bevel: 0.,
        },
    });
    assert!(cache.instance(&detached, root).is_err());

    // Signed zero in either root or Design must not false-hit.
    let mut neg_zero_cols = root.to_cols_array();
    neg_zero_cols[13] = -0.0;
    let neg_zero_root = Mat4::from_cols_array(&neg_zero_cols);
    let hits_before = cache.stats().0;
    let (m_nz_root, _) = cache.instance(&valid, neg_zero_root).unwrap();
    assert_eq!(cache.stats().0, hits_before);
    assert!(!Rc::ptr_eq(&m1, &m_nz_root));

    let mut neg_zero_design = valid.clone();
    neg_zero_design.parts[1].at[0] = -0.0;
    assert_eq!(valid, neg_zero_design); // PartialEq equates +0.0 and -0.0
    let hits_before = cache.stats().0;
    let (m_nz_design, _) = cache.instance(&neg_zero_design, root).unwrap();
    assert_eq!(
        cache.stats().0,
        hits_before,
        "-0.0 design must not false-hit +0.0"
    );
    assert!(!Rc::ptr_eq(&m1, &m_nz_design));

    // Bounded LRU eviction: inserting > CRAFT_CACHE_ENTRIES never exceeds caps.
    let isolated = CraftCache::default();
    for i in 0..(CRAFT_CACHE_ENTRIES + 5) {
        let shifted = Mat4::from_translation(vec3(i as f32 * 0.25, 0., 0.));
        isolated.instance(&valid, shifted).unwrap();
        let (_, _, count, bytes) = isolated.stats();
        assert!(count <= CRAFT_CACHE_ENTRIES);
        assert!(bytes <= CRAFT_CACHE_BYTES);
    }
    // Isolated caches share no process-global state.
    assert_eq!(isolated.stats().0, 0);
}

#[test]
fn craft_cache_preserves_joint_identity_and_all_shapes_including_extrude_fill_leather() {
    let mut g = Game::new(1).unwrap();
    // Combine a stationary craft exercising extrude (with hole), fill, leather,
    // opal, and fibre alongside a moving articulated craft (joint).
    let setup = r#"
        craft("cabinet-relic", -11.0, -12.5, [
            extrude("leather", [[-0.6, 0.0], [0.6, 0.0], [0.6, 1.2], [-0.6, 1.2]], {
                thickness: 0.16,
                holes: [[[-0.25, 0.35], [0.25, 0.35], [0.25, 0.85], [-0.25, 0.85]]],
                bevel: 0.02
            }),
            ...filled("glass", "opal", [[0.0, 0.0], [0.16, 0.02], [0.18, 0.28], [0.12, 0.36], [0.0, 0.38]], {
                level: 0.65,
                drain: 12,
                repose: 20,
                at: [0, 0.35, 0]
            }),
            sweep("fibre", [[-0.2, 1.2, 0, 0.02, 0.02, 0], [0, 1.5, 0, 0.025, 0.025, 0], [0.2, 1.2, 0, 0.02, 0.02, 0]])
        ]);
        animate("spinner", [
            box("wood", [0, 0.4, 0], [0.4, 0.8, 0.4]),
            joint([box("gold", [0, 0.9, 0], [0.5, 0.08, 0.08])], { pivot: [0, 0.9, 0], axis: [0, 1, 0], spin: 30 })
        ], [-5.0, -12.5]);
    "#;
    g.rule(setup, 0).unwrap();
    let static_before = craft_assets(&g.hotel);
    assert_eq!(static_before.len(), 1);
    assert_eq!(g.mood.environment.motion.len(), 1);
    assert!(g.fleet.active());
    let motion_before = g.mood.environment.motion.clone();

    let (h0, m0, _, _) = g.hotel.crafts.stats();
    g.rule(r#"alter("chair.1", {color: 0x445566})"#, 0).unwrap();
    let (h1, m1, _, _) = g.hotel.crafts.stats();
    assert_eq!(m1, m0);
    assert_eq!(h1, h0 + 1);
    assert!(Rc::ptr_eq(&static_before[0], &craft_assets(&g.hotel)[0]));
    assert_eq!(g.mood.environment.motion, motion_before);
    assert!(g.fleet.active());

    let fresh = Hotel::stage(&g.dream, &g.mood, &g.set);
    assert!(solids_bit_eq(&g.hotel.solids, &fresh.solids));
    assert!(asset_bit_eq(
        &craft_assets(&g.hotel)[0],
        &craft_assets(&fresh)[0]
    ));
}

#[test]
fn craft_cache_measure_dense_restage_undo_redo() {
    let mut g = Game::new(1).unwrap();
    // Four dense stationary custom crafts exercising sweeps, fluted turns,
    // sheets, extrusions with holes, and rings.
    let setup = r#"
        const arch = samples(24, t => {
            const a = t * Math.PI;
            return [Math.cos(a) * 1.6, Math.sin(a) * 2.4, 0, 0.08 + 0.04 * Math.sin(a), 0.07, t * 180];
        });
        craft("pavilion-arch", -14.0, -12.5, [
            sweep("brass", arch),
            radial(16, 0.85, sweep("gold", samples(20, t => [0, t * 2.1, 0, 0.04 + 0.02 * Math.sin(t * 3), 0.03, t * 120]))),
            hoop("light", [0, 2.35, 0], 0.35, 0.03)
        ]);
        craft("fluted-urn", -8.0, -12.5, [
            ...fluted("porcelain", [[0, 0], [0.45, 0], [0.55, 0.7], [0.32, 1.35], [0.48, 1.85], [0.0, 1.85]], { count: 24, twist: 60, scallop: 0.04 }),
            radial(16, 0.38, hoop("brass", [0, 0.9, 0], 0.14, 0.02))
        ]);
        craft("canopy-sail", -2.5, -12.5, [
            box("wood", [-1.4, 1.2, 0], [0.14, 2.4, 0.14]),
            box("wood", [1.4, 1.2, 0], [0.14, 2.4, 0.14]),
            sheet("velvet", grid(22, 18, (u, v) => [(u - 0.5) * 2.8, 2.35 + 0.35 * Math.sin(u * Math.PI) * Math.sin(v * Math.PI), (v - 0.5) * 1.8]), 0.02)
        ]);
        craft("pierced-screen", -19.0, -12.5, [
            radial(6, 0.6, extrude("stone", [[-0.55, 0.0], [0.55, 0.0], [0.55, 2.2], [-0.55, 2.2]], {
                thickness: 0.12,
                holes: [
                    [[-0.3, 0.3], [0.3, 0.3], [0.3, 0.9], [-0.3, 0.9]],
                    [[-0.3, 1.2], [0.3, 1.2], [0.3, 1.8], [-0.3, 1.8]]
                ],
                bevel: 0.015
            }))
        ]);
    "#;
    g.rule(setup, 0).unwrap();
    let tris: usize = craft_assets(&g.hotel).iter().map(|a| a.triangles()).sum();
    let craft_bytes: usize = craft_assets(&g.hotel).iter().map(|a| a.bytes()).sum();
    let custom_props: Vec<_> = g
        .mood
        .props
        .iter()
        .filter(|p| p.design.is_some())
        .cloned()
        .collect();
    assert_eq!(custom_props.len(), 4);

    // 1. Direct craft-only cold vs warm instance cost.
    let iters = 10;
    let t_craft_cold = Instant::now();
    for _ in 0..iters {
        for p in &custom_props {
            let root = at(xz(p.at(), 0.), 0.);
            let _ = p
                .design
                .as_ref()
                .unwrap()
                .instance(dream_scenery::Detail::Near, root)
                .unwrap();
        }
    }
    let craft_cold_ms = t_craft_cold.elapsed().as_secs_f64() * 1e3 / iters as f64;

    let t_craft_warm = Instant::now();
    for _ in 0..iters {
        for p in &custom_props {
            let root = at(xz(p.at(), 0.), 0.);
            let _ = g
                .hotel
                .crafts
                .instance(p.design.as_ref().unwrap(), root)
                .unwrap();
        }
    }
    let craft_warm_ms = t_craft_warm.elapsed().as_secs_f64() * 1e3 / iters as f64;

    // 2. Full Hotel::stage (uncached) vs Game::staged_hotel (cached).
    let t_cold = Instant::now();
    for _ in 0..iters {
        let h = Hotel::stage(&g.dream, &g.mood, &g.set);
        assert_eq!(craft_assets(&h).len(), 4);
    }
    let cold_stage_ms = t_cold.elapsed().as_secs_f64() * 1e3 / iters as f64;

    let (h_before, m_before, _, _) = g.hotel.crafts.stats();
    let t_warm = Instant::now();
    for _ in 0..iters {
        let h = g.staged_hotel(&g.mood);
        assert_eq!(craft_assets(&h).len(), 4);
    }
    let warm_stage_ms = t_warm.elapsed().as_secs_f64() * 1e3 / iters as f64;
    let (h_after, m_after, entries, cached_bytes) = g.hotel.crafts.stats();
    assert_eq!(m_after, m_before);
    assert_eq!(h_after, h_before + (iters as u64) * 4);

    // 3. End-to-end restage + undo + redo through Game.
    let t_edit = Instant::now();
    g.rule(r#"alter("chair.1", {color: 0x224466})"#, 0).unwrap();
    let edit_ms = t_edit.elapsed().as_secs_f64() * 1e3;
    let t_undo = Instant::now();
    g.quick_effect("undo").unwrap().unwrap();
    let undo_ms = t_undo.elapsed().as_secs_f64() * 1e3;
    let t_redo = Instant::now();
    g.quick_effect("redo").unwrap().unwrap();
    let redo_ms = t_redo.elapsed().as_secs_f64() * 1e3;

    let (h_end, m_end, _, _) = g.hotel.crafts.stats();
    assert_eq!(
        m_end, m_before,
        "alter + undo + redo must incur zero craft misses"
    );
    eprintln!(
        "SHAREDMESH_BENCH tris={tris} asset_kb={} craft_cold_ms={craft_cold_ms:.3} craft_warm_ms={craft_warm_ms:.3} craft_speedup={:.1}x cold_stage_ms={cold_stage_ms:.2} warm_stage_ms={warm_stage_ms:.2} stage_speedup={:.2}x edit_ms={edit_ms:.2} undo_ms={undo_ms:.2} redo_ms={redo_ms:.2} hits={h_end} misses={m_end} entries={entries} cache_kb={}",
        craft_bytes / 1024,
        craft_cold_ms / craft_warm_ms.max(1e-6),
        cold_stage_ms / warm_stage_ms.max(1e-6),
        cached_bytes / 1024,
    );
}

#[test]
fn craft_cache_holds_twelve_stationary_designs_across_transform_undo_and_redo() {
    let mut g = Game::new(1).unwrap();
    // Place a custom supporting bench + 11 stationary pieces on it (12 total).
    g.rule(
        r#"
        const bench = buildHere('Bench', [
            box('wood', [0, 0.35, 0], [1.4, 0.08, 0.7], 0.005),
            box('wood', [-0.6, 0.175, -0.25], [0.08, 0.35, 0.08], 0),
            box('wood', [0.6, 0.175, -0.25], [0.08, 0.35, 0.08], 0),
            box('wood', [-0.6, 0.175, 0.25], [0.08, 0.35, 0.08], 0),
            box('wood', [0.6, 0.175, 0.25], [0.08, 0.35, 0.08], 0),
        ]);
        buildGroup(Array.from({length: 11}, (_, i) => ({
            name: 'Statuette ' + i,
            at: [(i - 5) * 0.11, 0],
            parts: [box('porcelain', [0, 0.06, 0], [0.05, 0.12, 0.05], 0.004)],
        })), {on: bench, yaw: 0});
        "#,
        0,
    )
    .unwrap();
    assert_eq!(craft_assets(&g.hotel).len(), 12);

    // Rotate the bench by 90°, carrying all 11 supported pieces to new transforms.
    let bench = g
        .mood
        .props
        .iter()
        .find(|p| p.name() == "Bench")
        .unwrap()
        .at();
    let (_, misses_before_rotate, _, _) = g.hotel.crafts.stats();
    g.rule(
        &format!("styleProp('Bench', {}, {}, {{yaw: 90}})", bench.x, bench.y),
        0,
    )
    .unwrap();
    let (hits_after_rotate, misses_after_rotate, entries, bytes) = g.hotel.crafts.stats();
    assert!(misses_after_rotate > misses_before_rotate);
    assert!(entries >= 24 && entries <= CRAFT_CACHE_ENTRIES);
    assert!(bytes <= CRAFT_CACHE_BYTES);

    // Alternating undo/redo must hit all 12 cached entries every time without thrashing.
    for _ in 0..2 {
        g.quick_effect("undo").unwrap().unwrap();
        let (_, misses_undo, _, _) = g.hotel.crafts.stats();
        assert_eq!(
            misses_undo, misses_after_rotate,
            "undo of 12-design transform must not evict prior cached entries"
        );
        g.quick_effect("redo").unwrap().unwrap();
        let (_, misses_redo, _, _) = g.hotel.crafts.stats();
        assert_eq!(
            misses_redo, misses_after_rotate,
            "redo of 12-design transform must not evict rotated cached entries"
        );
    }
    let (hits_end, _, _, _) = g.hotel.crafts.stats();
    assert!(hits_end >= hits_after_rotate + 48);
}
