use super::*;

fn site() -> Site {
    Site::new(vec2(4.32, -6.51), vec2(7.35, 11.53), 5.33)
}

#[test]
fn sample_measures_both_triangles_at_their_rendered_positions() {
    let s = Landscape::default();
    let grid = Grid::build(&Field::new(site(), &s, 1842));
    for tri in grid.part.indices.as_chunks::<3>().0.iter().step_by(37) {
        let p = |i: usize| Vec3::from_array(grid.part.vertices[tri[i] as usize].position);
        let q = p(0) * 0.26 + p(1) * 0.63 + p(2) * 0.11;
        let y = grid.sample(vec2(q.x, q.z));
        assert!((q.y - y).abs() < 0.0004, "{y} {q:?}");
        assert!((p(1) - p(0)).cross(p(2) - p(0)).y > 0.);
    }
}

#[test]
fn seed_repeatability_and_bounded_dense_growth() {
    let land = Landscape {
        seed: Some(u32::MAX),
        town: 1.,
        forest: 1.,
        ..Default::default()
    };
    let a = generate(1, site(), &land).unwrap();
    let b = generate(2, site(), &land).unwrap();
    assert_eq!(a.instances.len(), b.instances.len());
    for (i, j) in a.instances.iter().zip(&b.instances) {
        assert_eq!(i.transform, j.transform);
        assert_eq!(i.piece, j.piece);
        assert_eq!(i.color, j.color);
        assert!(i.transform.is_finite());
        assert!(i.transform.determinant() > 0.);
    }
    assert!(
        a.instances
            .iter()
            .any(|i| matches!(i.piece, Piece::Wall { .. }))
    );
    assert!(
        a.instances
            .iter()
            .any(|i| matches!(i.piece, Piece::Pine(_)))
    );
    assert!(a.instances.len() < 40000 && a.instances.len() > 1000);
    assert_eq!(a.land.triangles(), 2 * (N - 1) * (N - 1));
    assert!(a.water.triangles() > 0 && a.water.triangles() <= a.land.triangles());
}

#[test]
fn uneven_plots_trees_and_floods_obey_the_same_surface() {
    for (seed, level) in [(613998, 0.), (0, 36.), (u32::MAX, -36.), (643, 1.15)] {
        let mut s = site();
        s.corridor = Some([15., 2.5, -1.95]);
        let l = Landscape {
            water: level,
            relief: 2.3,
            town: 0.,
            forest: 1.,
            brushes: vec![
                Brush {
                    x: 2.,
                    z: -6.,
                    radius: 24.,
                    rise: 47.,
                },
                Brush {
                    x: 0.,
                    z: -43.,
                    radius: 18.,
                    rise: -41.,
                },
            ],
            ..Default::default()
        };
        let f = Field::new(s, &l, seed);
        let grid = Grid::build(&f);
        let vista = generate(seed, s, &l).unwrap();
        for p in &vista.land.parts[0].vertices {
            let [x, y, z] = p.position;
            assert!(Vec3::from_array(p.normal).is_normalized());
            if (x - 15.).abs() < 2.5 {
                assert!(y < -1.95);
            }
            if (vec2(x, z) - s.center).abs().cmplt(s.half).all() {
                assert!(y < -0.3);
            }
        }
        for v in vista.water.parts.iter().flat_map(|m| &m.vertices) {
            let [x, y, z] = v.position;
            assert!(y < -1.95);
            assert_eq!(y, f.sea);
            assert!((y - grid.sample(vec2(x, z)) - v.uv[0]).abs() < 0.001);
        }
        let mut n = 0;
        for i in &vista.instances {
            assert!(!matches!(i.piece, Piece::Wall { .. }));
            if matches!(i.piece, Piece::Pine(_)) {
                let pos = i.transform.w_axis;
                let p = vec2(pos.x, pos.z);
                let y = grid.sample(p);
                assert!(y > f.sea && s.distance(p) > 3.);
                assert!((pos.y + 0.13 - y).abs() < 0.001);
                n += 1;
            }
        }
        assert!(n > 10);
    }
}

#[test]
fn surface_can_be_emptied_repainted_and_reshaped() {
    let mut s = Landscape {
        town: 0.,
        forest: 0.,
        river: 0.,
        relief: 0.,
        ..Default::default()
    };
    let empty = generate(0, site(), &s).unwrap();
    assert_eq!(empty.instances.len(), 1); // only the foundation
    assert_eq!(empty.water.triangles(), 0);
    s.fields.rise = (0..SIDE * SIDE)
        .map(|k| if k % SIDE < SIDE / 2 { -800 } else { 400 })
        .collect();
    s.fields.forest = vec![1000; SIDE * SIDE];
    let painted = generate(0, site(), &s).unwrap();
    assert!(painted.water.triangles() > 0);
    assert!(
        painted
            .instances
            .iter()
            .any(|i| matches!(i.piece, Piece::Pine(_)))
    );
    assert!(
        painted
            .instances
            .iter()
            .filter(|i| matches!(i.piece, Piece::Pine(_)))
            .all(|i| i.transform.w_axis.x > -4.)
    );
    for i in -320..320 {
        let y = s.fields.rise_at(vec2(i as f32 * 0.1, 11.));
        assert!((-8. ..=4.).contains(&y));
    }
    s.fields.forest.pop();
    assert!(generate(0, site(), &s).is_err());
    s.fields = Default::default();
    s.relief = f32::NAN;
    assert!(generate(0, site(), &s).is_err());
}

#[test]
fn impossible_footprints_fail_cleanly() {
    let mut s = site();
    s.half.x = -1.;
    assert!(generate(0, s, &Landscape::default()).is_err());
    let mut s = site();
    s.corridor = Some([2., 0., f32::NAN]);
    assert!(generate(0, s, &Landscape::default()).is_err());
}

#[test]
fn stable_parcels_remove_the_complete_object_and_just_its_light() {
    let site = Site::new(Vec2::ZERO, vec2(24., 17.), 11.85);
    let mut l = Landscape::default();
    let base = generate(613998, site, &l).unwrap();
    let ids = |s: &Vista| {
        s.parcels
            .iter()
            .map(Parcel::id)
            .collect::<std::collections::BTreeSet<_>>()
    };
    assert_eq!(ids(&base).len(), base.parcels.len());
    let lamp = base.parcels.iter().find(|p| p.kind == "lamp").unwrap();
    let [x, z] = lamp.base.to_array();
    l.districts.push(District {
        samples: Default::default(),
        target: "lamp".into(),
        area: Some([x, z, 0.3]),
        patch: Adjustment {
            hidden: Some(true),
            ..Default::default()
        },
    });
    let changed = generate(613998, site, &l).unwrap();
    assert_eq!(ids(&base), ids(&changed));
    assert_eq!(
        base.instances.len() - changed.instances.len(),
        lamp.range.len()
    );
    for (a, b) in base.parcels.iter().zip(&changed.parcels) {
        if a.id() == lamp.id() {
            assert!(b.range.is_empty());
            continue;
        }
        assert_eq!(a.id(), b.id());
        assert_eq!(a.range.len(), b.range.len());
        for (v, w) in base.instances[a.range.clone()]
            .iter()
            .zip(&changed.instances[b.range.clone()])
        {
            assert_eq!(v.transform, w.transform);
            assert_eq!(v.color, w.color);
        }
    }
    let mut dimmed = 0;
    for (a, b) in base.land.parts[0]
        .vertices
        .iter()
        .zip(&changed.land.parts[0].vertices)
    {
        assert_eq!(a.position, b.position);
        if a.uv[1] != b.uv[1] {
            assert!(vec2(a.position[0], a.position[2]).distance(lamp.base) < 4.71);
            assert!(a.uv[1] > b.uv[1]);
            dimmed += 1;
        }
    }
    assert!(dimmed > 0);
}

#[test]
fn picking_and_shadows_use_the_same_rigid_motion_for_all_parts() {
    let site = Site::new(Vec2::ZERO, vec2(24., 17.), 11.85);
    let mut l = Landscape::default();
    let base = generate(613998, site, &l).unwrap();
    let h = base
        .pick(vec3(1., 1.63, -16.5), Vec3::NEG_Z, 0., 66.)
        .unwrap();
    assert_eq!(h.kind, "building");
    let id = h.id();
    let patch = Adjustment {
        roll: Some(180.),
        lift: Some(23.),
        spin: Some(40.),
        bob: Some(3.),
        ..Default::default()
    };
    l.districts.push(District {
        samples: Default::default(),
        target: id.clone(),
        area: None,
        patch,
    });
    let changed = generate(613998, site, &l).unwrap();
    let next = changed.parcels.iter().find(|v| v.id() == id).unwrap();
    assert_eq!(h.range, next.range);
    assert!(((next.center.y - h.center.y) - 23.).abs() < 0.1);
    let [x, z, rate, bob] = changed.instances[next.range.start].motion;
    assert_eq!(rate, 40f32.to_radians());
    assert_eq!(bob, 3.);
    for i in &changed.instances[next.range.clone()] {
        assert_eq!(i.motion, [x, z, rate, bob]);
    }
    for time in [0., 1.4, 7.9] {
        let y = bob * (0.5 - 0.5 * (time * 0.86 + x * 0.23 + z * 0.19).cos());
        let eye = next.center + Vec3::Y * y + Vec3::Z * 10.;
        assert_eq!(changed.pick(eye, Vec3::NEG_Z, time, 25.).unwrap().id(), id);
        assert!(changed.pick(eye, Vec3::NEG_Z, time, 0.1).is_none());
    }
}

#[test]
fn moved_parcels_cannot_swallow_the_playable_deck_or_railway() {
    let mut s = site();
    s.corridor = Some([3.5, 2.63, -1.41]);
    let mut l = Landscape::default();
    let scene = generate(613998, s, &l).unwrap();
    let h = scene
        .parcels
        .iter()
        .filter(|p| p.kind == "building")
        .min_by(|a, b| a.base.length().total_cmp(&b.base.length()))
        .unwrap();
    let target = h.id();
    l.districts.push(District {
        samples: Default::default(),
        target: target.clone(),
        area: None,
        patch: Adjustment {
            dx: Some(3.5 - h.center.x),
            dz: Some(-6. - h.center.z),
            scale: Some(1.8),
            spin: Some(1.),
            ..Default::default()
        },
    });
    let scene = generate(613998, s, &l).unwrap();
    let moved = scene.parcels.iter().find(|p| p.id() == target).unwrap();
    let r = vec2(moved.half.x, moved.half.z).length();
    assert!(s.distance(vec2(moved.center.x, moved.center.z)) > r);
    for field in ["train", "building.nonsense", "creature.2"] {
        l.districts[0].target = field.into();
        assert!(generate(613998, s, &l).is_err());
    }
}

#[test]
fn even_coarse_triangles_keep_the_edges_of_a_distant_track_clear() {
    let mut s = Site::new(vec2(100., 0.), vec2(5., 8.), 3.);
    s.corridor = Some([109.6, 0.85, -1.34]);
    let l = Landscape {
        river: 0.,
        relief: 0.,
        fields: Fields::default(),
        brushes: vec![Brush {
            x: 110.,
            z: 0.,
            radius: 21.,
            rise: 10.,
        }],
        ..Default::default()
    };
    let grid = Grid::build(&Field::new(s, &l, 13));
    for j in -112..=112 {
        for x in [108.75, 109.6, 110.45] {
            assert!(grid.sample(vec2(x, j as f32)) <= -1.5599);
        }
    }
    for j in -8..=8 {
        for x in [95., 102.5, 105.] {
            assert!(grid.sample(vec2(x, j as f32)) <= -0.3099);
        }
    }
}

#[test]
fn both_bridge_landings_meet_the_walk_and_water_is_below_the_deck() {
    let site = Site::new(Vec2::ZERO, vec2(24., 17.), 11.85);
    let scene = generate(613998, site, &Landscape::default()).unwrap();
    let b = scene
        .parcels
        .iter()
        .find(|p| p.kind == "bridge" && p.base.x.abs() < 6.)
        .unwrap();
    let mut prev: Option<f32> = None;
    for i in -100..=100 {
        let p = b.base + Vec2::Y * i as f32 * 0.1;
        let g = scene
            .ground(p, 0., false)
            .unwrap_or_else(|| panic!("Bridge blocked at {p:?}"));
        assert!(!g.water);
        if let Some(y) = prev {
            assert!((g.floor - y).abs() < 0.3, "Broken step at {p:?}");
        }
        prev = Some(g.floor);
    }
    // The arched deck and its handrail must be continuous. A stair every
    // 30 cm looks fine from a roof and makes the walking camera judder.
    for i in -300..300 {
        let p = b.base + Vec2::Y * i as f32 * 0.02;
        let a = scene.ground(p, 0., false).unwrap();
        let next = scene.ground(p + Vec2::Y * 0.02, 0., false).unwrap();
        assert!((next.floor - a.floor).abs() < 0.014, "Uneven deck at {p:?}");
        assert!(scene.ground(p + Vec2::X * 1.56, 0., false).is_none());
    }
    let w = b.base + Vec2::X * 3.;
    let sea = scene.terrain(w).unwrap().1.unwrap();
    assert_eq!(scene.ground(w, 0., true).unwrap().floor, sea);
    assert!(scene.ground(w, 0., false).unwrap().floor < sea);
    assert!(scene.ground(b.base + Vec2::X * 1.56, 0., false).is_none());
    assert!(scene.ground(vec2(1., -8.), 0., false).is_none());
    let wall = scene
        .parcels
        .iter()
        .find(|p| p.kind == "building" && p.base.length() < 65.)
        .unwrap();
    assert!(scene.ground(wall.base, 0., false).is_none());
}

#[test]
fn water_and_deck_landings_are_distinct_on_a_moving_bridge() {
    let site = Site::new(Vec2::ZERO, vec2(24., 17.), 11.85);
    let mut land = Landscape::default();
    land.districts.push(District {
        target: "bridge.2".into(),
        area: None,
        samples: Default::default(),
        patch: Adjustment {
            yaw: Some(24.),
            spin: Some(18.),
            bob: Some(0.5),
            lift: Some(0.3),
            ..Default::default()
        },
    });
    let scene = generate(613998, site, &land).unwrap();
    for t in [0., 1.5, 4.] {
        let span = scene.span(2, t).unwrap();
        let p = span.center + span.axis * 0.7;
        let sea = scene.terrain(p).unwrap().1.unwrap();
        let bottom = scene.support(p, t, true, None).unwrap();
        let top = scene.support(p, t, true, Some(2)).unwrap();
        assert!(bottom.water && bottom.bridge.is_none());
        assert_eq!(bottom.floor, sea);
        assert!(bottom.ceiling > sea + 1.78 && bottom.ceiling < top.floor);
        assert_eq!(top.bridge, Some(2));
        assert!(!top.water);
    }
}

#[test]
fn moving_bridge_stone_and_lamp_coordinates_survive_edits() {
    let site = Site::new(Vec2::ZERO, vec2(24., 17.), 11.85);
    let build = |patch| {
        // Keep other variable light sources out. Moving a bridge legitimately
        // displaces nearby plant and rock occlusion under its swept bounds.
        let mut spec = Landscape {
            forest: 0.,
            rocks: 0.,
            ..Default::default()
        };
        spec.districts.push(District {
            target: "bridge.2".into(),
            area: None,
            samples: Default::default(),
            patch,
        });
        generate(613998, site, &spec).unwrap()
    };
    let moved = build(Adjustment {
        lift: Some(8.),
        spin: Some(27.),
        bob: Some(1.8),
        yaw: Some(41.),
        pitch: Some(9.),
        roll: Some(13.),
        scale: Some(1.23),
        stretch: Some(1.6),
        ..Default::default()
    });
    let lot = moved.parcels.iter().find(|p| p.id() == "bridge.2").unwrap();
    let parts = &moved.instances[lot.range.clone()];
    let deck: Vec<_> = parts.iter().filter(|v| v.piece == Piece::Deck).collect();
    assert!(deck.len() > 1);
    let [step, pitch] = deck[0].course;
    assert!(step > 0. && pitch > step);
    let first = deck[0].transform;
    let along = first
        .x_axis
        .truncate()
        .cross(first.y_axis.truncate())
        .normalize()
        / 1.23;
    let centre = (first.w_axis + deck.last().unwrap().transform.w_axis).truncate() * 0.5;
    for pair in deck.windows(2) {
        assert_eq!(pair[0].course, pair[1].course);
        assert!((pair[1].seed - pair[0].seed - step).abs() < 0.00001);
    }
    let mut counts = [0; 5];
    for part in parts {
        let station = (part.transform.w_axis.truncate() - centre).dot(along);
        if part.course[1] != 0. {
            assert!((station - part.seed).abs() < 0.0001);
        }
        if part.piece == Piece::Lantern {
            let k = (station / pitch).round();
            assert!((station - k * pitch).abs() < 0.0001);
            counts[(k + 2.) as usize] += 1;
        }
    }
    assert_eq!(counts, [2; 5]);

    // Static river and ground light maps must have no baked impression of
    // the moving bridge. The unlit comparison shares the reserved lot.
    let hidden = build(Adjustment {
        hidden: Some(true),
        ..Default::default()
    });
    for (a, b) in moved.land.parts[0]
        .vertices
        .iter()
        .zip(&hidden.land.parts[0].vertices)
    {
        assert_eq!(a.uv, b.uv, "Static pool left at {:?}", a.position);
    }
}

#[test]
fn outside_samples_validate_every_patch_and_limit_total_recipe_bytes() {
    let mut l = Landscape::default();
    let item = Adjustment {
        color: Some(0x336699),
        lift: Some(1.),
        ..Default::default()
    };
    let mut d = District {
        target: "building".into(),
        area: Some([5., 2., 1.]),
        patch: Default::default(),
        samples: [(2, item), (11, item)].into(),
    };
    assert!(d.matches("building", 2, vec2(5., 2.)));
    assert!(!d.matches("building", 3, vec2(5., 2.)));
    assert!(!d.matches("building", 11, vec2(5., 5.)));
    assert!(!d.matches("tree", 2, vec2(5., 2.)));
    l.districts.push(d.clone());
    assert!(l.validate().is_ok());
    l.districts[0].samples.get_mut(&11).unwrap().lift = Some(65.);
    assert!(l.validate().is_err());
    d.samples.insert(0, item);
    l.districts[0] = d.clone();
    assert!(l.validate().is_err());
    d.samples = (1..=900).map(|key| (key, item)).collect();
    l.districts[0] = d.clone();
    assert!(l.validate().is_ok());
    l.districts.push(d);
    assert!(l.validate().is_err());
}

#[test]
fn foundation_windows_clear_local_grade_on_every_face_and_retreat_above_a_flood() {
    let s = Site::new(vec2(14.7, -26.1), vec2(11.57, 8.43), 11.85);
    for water in [0., 36.] {
        let spec = Landscape {
            water,
            forest: 0.,
            river: 0.,
            relief: 0.,
            brushes: vec![Brush {
                x: 3.1,
                z: -26.1,
                radius: 3.5,
                rise: 12.,
            }],
            ..Default::default()
        };
        let field = Field::new(s, &spec, 613998);
        let mut grid = Grid::build(&field);
        let mut pieces = vec![];
        foundation::build(&field, &mut grid, &mut pieces);
        let mut faces = [false; 4];
        for i in pieces {
            let m = i.transform;
            let p = vec2(m.w_axis.x, m.w_axis.z);
            let half = vec2(m.x_axis.x, m.z_axis.z) * 0.5;
            assert!(m.is_finite() && m.determinant() > 0.);
            assert!(((p - s.center).abs() + half - s.half).max_element() < 0.15);
            assert!(m.w_axis.y + 0.5 * m.y_axis.y < 0.);
            if let Piece::Wall { floors, .. } = i.piece {
                let sill = m.w_axis.y - m.y_axis.y * 0.5;
                assert!(sill > grid.span(p, half).1.max(field.sea));
                assert!((1..=3).contains(&floors));
                let axis = usize::from(half.x > half.y);
                faces[axis * 2 + usize::from(p[axis] > s.center[axis])] = true;
            }
        }
        assert_eq!(faces, [water == 0.; 4]);
    }
}

#[test]
fn the_same_rails_carry_the_train_beyond_the_near_set() {
    let mut s = Site::new(vec2(14., 0.), vec2(5., 14.), 4.05);
    s.corridor = Some([21., 3.4, -1.34]);
    let map = generate(613998, s, &Landscape::default()).unwrap();
    for z in [-96., -44., -35.1, -34.9, 0., 34.9, 35.1, 44., 96.] {
        let train = s.train_at(z).unwrap();
        assert!((train.y + 1.09).abs() < 0.0001);
        for side in [-1., 1.] {
            let eye = vec3(train.x + side * crate::line::HALF_GAUGE, 0., z);
            let contact = -map.foundation_hit(eye, -Vec3::Y).unwrap();
            assert!((contact - train.y - crate::line::TREAD).abs() < 0.0001);
            let outside = eye + Vec3::X * (0.19 * side);
            assert!(-map.foundation_hit(outside, -Vec3::Y).unwrap() < contact - 0.1);
        }
    }
}

#[test]
fn narrow_offset_sites_keep_their_walls_inside_the_setback_on_the_coarsest_cells() {
    let spec = Landscape {
        forest: 0.,
        river: 0.,
        relief: 0.,
        ..Default::default()
    };
    for s in [
        Site::new(vec2(111.7, -78.), vec2(0.25, 22.), 48.),
        Site::new(vec2(-101., 111.7), vec2(9.5, 0.25), 12.),
        Site::new(vec2(111.7, 111.7), vec2(0.25, 0.25), 0.),
    ] {
        s.validate().unwrap();
        let f = Field::new(s, &spec, u32::MAX);
        let mut grid = Grid::build(&f);
        let mut pieces = vec![];
        foundation::build(&f, &mut grid, &mut pieces);
        assert!(!pieces.is_empty());
        for i in pieces {
            let m = i.transform;
            let p = vec2(m.w_axis.x, m.w_axis.z);
            let half = vec2(m.x_axis.x, m.z_axis.z) * 0.5;
            assert!(m.is_finite() && m.determinant() > 0.);
            assert!(((p - s.center).abs() + half - s.half).max_element() < 0.15);
            assert!(m.w_axis.y + 0.5 * m.y_axis.y < 0.);
        }
    }
}

#[test]
fn landmark_clearance_follows_the_slope_over_the_walkers_footprint() {
    // Seat the lower face of a 1 cm thick, 45 degree sheet on Y = X + 2.
    let lift = 0.005 * std::f32::consts::FRAC_1_SQRT_2;
    let spec: Landscape = serde_json::from_value(serde_json::json!({
        "relief": 0, "river": 0, "town": 0, "forest": 0, "rocks": 0,
        "landmarks": [{
            "design": {"name": "slope", "parts": [{"finish": "stone", "form": {
                "kind": "sheet", "thickness": 0.01,
                "rows": [[[-2,0,-2],[2,4,-2]], [[-2,0,2],[2,4,2]]]
            }}]},
            "placements": [
                {"x": 0, "z": 0, "scale": 1, "lift": lift},
                {"x": 12, "z": 0, "scale": 2, "yaw": 90, "lift": 2. * lift}
            ]
        }]
    }))
    .unwrap();
    let scene = generate(0, Site::new(vec2(32., 0.), Vec2::ONE, 1.), &spec).unwrap();
    let clearance = |x, z| {
        scene
            .ground(vec2(x, z), 0., false)
            .map(|g| g.ceiling - g.floor)
    };
    assert!((clearance(1., 0.).unwrap() - 2.77).abs() < 0.0001);
    assert!((clearance(12., -2.).unwrap() - 5.77).abs() < 0.0001);
    assert!(clearance(0., 0.).is_none()); // Shoulder touches even though the centre clears.
    assert!((clearance(0.02, 0.).unwrap() - 1.79).abs() < 0.0001);
    // The disk clips just one edge, or misses the corner entirely.
    let chord = (0.23f32.powi(2) - 0.2f32.powi(2)).sqrt();
    assert!((clearance(1., 2.2).unwrap() - (3. - chord)).abs() < 0.0001);
    assert!(clearance(2.2, 2.2).unwrap().is_infinite());
    assert!(clearance(-2.1, 0.).unwrap().is_infinite()); // Below step height.
}

#[test]
fn picking_through_faceted_parcels_keeps_the_nearest_real_hit() {
    let transform = Mat4::from_scale_rotation_translation(
        vec3(1.7, 3., 2.),
        Quat::from_rotation_x(0.42),
        vec3(4., 1., -2.),
    );
    let pivot = vec3(3., 0., -1.);
    let motion = [pivot.x, pivot.z, 0.8, 2.];
    let spin = Quat::from_rotation_y(motion[2]);
    let lift = 1. - (0.86 + pivot.x * 0.23 + pivot.z * 0.19).cos();
    let dir = spin * transform.transform_vector3(Vec3::NEG_Z).normalize();
    for (piece, gap, solid) in [
        (Piece::Pine(0), vec2(0.8, 0.91), vec2(0.02, 0.06)),
        (Piece::Broadleaf(1), vec2(0.96, 0.12), vec2(0., 0.1)),
        (Piece::Rock(2), vec2(1.2, 0.89), vec2(0.1, 0.35)),
        (Piece::Reed(0), vec2(1.1, 0.95), vec2(0., 0.)),
        (Piece::Spire, vec2(0.75, 0.38), vec2(0.12, 0.08)),
        (Piece::Roof, vec2(0.47, 0.4), vec2(0.1, 0.3)),
        (Piece::Post, vec2(0.44, 0.44), vec2(0.1, 0.1)),
    ] {
        let mut scene = Vista::default();
        let front = if piece == Piece::Post {
            Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2)
        } else {
            Mat4::IDENTITY
        };
        let back = Mat4::from_translation(Vec3::NEG_Z * 3.) * Mat4::from_scale(Vec3::splat(3.));
        for (i, (shape, local)) in [(piece, front), (Piece::Stone, back)]
            .into_iter()
            .enumerate()
        {
            let m = transform * local;
            let (base, half) = shape.size();
            scene.instances.push(Instance {
                piece: shape,
                transform: m,
                color: 0,
                course: [0.; 2],
                seed: 0.,
                motion,
            });
            scene.parcels.push(Parcel {
                kind: "building",
                key: i as u32 + 1,
                base: Vec2::ZERO,
                range: i..i + 1,
                center: m.transform_point3(base),
                half: district::span(m, half),
            });
        }
        let pick = |scene: &Vista, point: Vec2, limit| {
            let start = transform.transform_point3(point.extend(3.));
            let eye = pivot + spin * (start - pivot) + Vec3::Y * lift;
            scene.pick(eye, dir, 1., limit).map(|p| p.key)
        };
        assert_eq!(pick(&scene, gap, 12.), Some(2), "{piece:?} gap");
        assert_eq!(pick(&scene, gap, 8.), None, "{piece:?} gap before wall");
        assert_eq!(pick(&scene, solid, 8.), Some(1), "{piece:?} face");
        if matches!(piece, Piece::Pine(_)) {
            assert_eq!(
                pick(&scene, solid, 5.),
                None,
                "ray ends between bounds and trunk"
            );
            // This spray is absent from the distant pine template.
            let spray = vec2(0.44, 0.42);
            assert_eq!(pick(&scene, spray, 12.), Some(1));
            scene.site = Some(Site::new(vec2(60., 0.), Vec2::ONE, 0.));
            assert_eq!(pick(&scene, spray, 12.), Some(2));
        }
    }
}

#[test]
fn exterior_cast_tracks_sculpted_faces_water_and_high_eyes() {
    let site = Site::new(Vec2::ZERO, Vec2::ONE, 3.);
    let mut recipe = Landscape {
        river: 0.,
        town: 0.,
        forest: 0.,
        rocks: 0.,
        relief: 0.,
        water: -10.,
        ..Default::default()
    };
    let xz = vec2(45.14, -22.26);
    let eye = vec3(xz.x, 242., xz.y);
    let first = generate(4, site, &recipe).unwrap();
    let (t, n, anchor) = first.exterior_hit(eye, -Vec3::Y, 0., 0., 300.).unwrap();
    assert!(t > 240. && n.distance(Vec3::Y) < 0.0001);
    assert!(
        first
            .exterior_hit(eye, -Vec3::Y, 0., 0., t - 0.01)
            .is_none()
    );
    assert!(first.exterior_hit(eye, Vec3::ZERO, 0., 0., 300.).is_none());
    assert!(
        first
            .exterior_hit(eye, -Vec3::Y, f32::NAN, 0., 300.)
            .is_none()
    );
    recipe.brushes.push(Brush {
        x: 48.,
        z: -21.,
        radius: 13.,
        rise: 8.,
    });
    let hill = generate(4, site, &recipe).unwrap();
    let (point, n) = hill.exterior_at(&anchor, 0., 0.).unwrap();
    let height = |p| hill.terrain(p).unwrap().0;
    assert!(point.distance(vec3(xz.x, height(xz), xz.y)) < 0.0001);
    assert!(point.y > eye.y - t + 5.);
    let slope = |axis| height(xz + axis * 0.001) - height(xz - axis * 0.001);
    let expected = vec3(-slope(Vec2::X), 0.002, -slope(Vec2::Y)).normalize();
    assert!(n.distance(expected) < 0.003, "{n:?} {expected:?}");
    recipe.brushes[0].rise = -20.;
    let lake = generate(4, site, &recipe).unwrap();
    let (t, normal, water) = lake.exterior_hit(eye, -Vec3::Y, 0., 0., 300.).unwrap();
    let (initial, _) = lake.exterior_at(&water, 0., 0.).unwrap();
    assert!(normal.y > 0.98 && (eye.y - t - initial.y).abs() < 0.0001);
    let (wave, n) = lake.exterior_at(&water, 0., 1.4).unwrap();
    assert!((wave.y - initial.y).abs() > 0.001);
    let (t, hit_n, _) = lake.exterior_hit(eye, -Vec3::Y, 0., 1.4, 300.).unwrap();
    assert!((wave.y - (eye.y - t)).abs() < 0.0001 && n.distance(hit_n) < 0.0001);
    assert!(hill.exterior_at(&water, 0., 0.).is_none());
    assert!(
        generate(5, site, &recipe)
            .unwrap()
            .exterior_at(&anchor, 0., 0.)
            .is_none()
    );
}

#[test]
fn exterior_cast_follows_a_parcel_through_animated_affine_edits() {
    let site = Site::new(Vec2::ZERO, vec2(24., 17.), 11.85);
    let mut recipe = Landscape::default();
    let scene = generate(613998, site, &recipe).unwrap();
    let eye = vec3(1., 1.63, -16.5);
    let dir = Vec3::NEG_Z;
    let lot = scene.pick(eye, dir, 0., 66.).unwrap();
    let (dist, normal, anchor) = scene.exterior_hit(eye, dir, 0., 0., 66.).unwrap();
    let q = eye + dist * dir;
    assert_eq!(lot.kind, "building");
    assert!(normal.dot(dir) < -0.1 && normal.is_normalized());
    let patch = Adjustment {
        yaw: Some(29.),
        pitch: Some(-17.),
        roll: Some(10.),
        scale: Some(0.8),
        stretch: Some(1.25),
        lift: Some(32.),
        spin: Some(41.),
        bob: Some(5.),
        dx: Some(8.),
        ..Default::default()
    };
    recipe.districts.push(District {
        target: lot.id(),
        area: None,
        patch,
        samples: Default::default(),
    });
    let moved = generate(613998, site, &recipe).unwrap();
    let next = moved.parcels.iter().find(|p| p.id() == lot.id()).unwrap();
    let part = moved.instances[next.range.start];
    let edit = part.transform * scene.instances[lot.range.start].transform.inverse();
    let [x, z, rate, bob] = part.motion;
    let pivot = vec3(x, 0., z);
    for time in [0.2, 1.6, 7.8] {
        let spin = Quat::from_rotation_y(rate * time);
        let lift = bob * (0.5 - 0.5 * (time * 0.86 + x * 0.23 + z * 0.19).cos());
        let expected = pivot + spin * (edit.transform_point3(q) - pivot) + Vec3::Y * lift;
        let expected_n = spin
            * edit
                .inverse()
                .transpose()
                .transform_vector3(normal)
                .normalize();
        let (p, n) = moved.exterior_at(&anchor, time, 0.).unwrap();
        assert!(p.distance(expected) < 0.001, "{p:?} {expected:?}");
        assert!(n.distance(expected_n) < 0.0001);
        let (t, hit_n, _) = moved.exterior_hit(p + n * 0.03, -n, time, 0., 0.1).unwrap();
        assert!((t - 0.03).abs() < 0.0001 && hit_n.distance(n) < 0.0001);
    }
    recipe.districts[0].patch.hidden = Some(true);
    assert!(
        generate(613998, site, &recipe)
            .unwrap()
            .exterior_at(&anchor, 0., 0.)
            .is_none()
    );
}

#[test]
fn exterior_cast_respects_landmark_openings_placement_edits_and_erasure() {
    let site = Site::new(Vec2::ZERO, Vec2::ONE, 3.);
    let mut recipe: Landscape = serde_json::from_value(serde_json::json!({
        "town":0,"forest":0,"rocks":0,"river":0,"relief":0,
        "landmarks":[{"design":{"name":"arch","parts":[
            {"finish":"stone","at":[-1,1,0],"form":{"kind":"box","size":[0.3,2,0.2]}},
            {"finish":"glass","at":[1,1,0],"form":{"kind":"box","size":[0.3,2,0.2]}},
            {"finish":"gold","at":[0,2,0],"form":{"kind":"box","size":[2.4,0.3,0.2]}}
        ]},"placements":[{"x":0,"z":-40,"scale":2,"lift":42},{"x":15,"z":-40,"scale":2,"lift":42}]}]
    }))
    .unwrap();
    let map = generate(9, site, &recipe).unwrap();
    let base = map.assemblies[0].anchors[0].transform;
    let eye = base.transform_point3(vec3(0., 1., 2.));
    assert!(map.exterior_hit(eye, Vec3::NEG_Z, 0., 0., 9.).is_none());
    let (t, n, a) = map
        .exterior_hit(eye + Vec3::X * 2., Vec3::NEG_Z, 0., 0., 9.)
        .unwrap();
    assert!((t - 3.8).abs() < 0.0001 && n.distance(Vec3::Z) < 0.0001);
    // An erased arch must not hand its contact to another copy below it,
    // even if both were originally placed at exactly the same X,Z.
    let mut stacked = recipe.clone();
    stacked.landmarks[0].placements[1].x = 0.;
    stacked.landmarks[0].placements[1].lift = 0.;
    let pair = generate(9, site, &stacked).unwrap();
    let (_, _, above) = pair
        .exterior_hit(eye + Vec3::X * 2., Vec3::NEG_Z, 0., 0., 9.)
        .unwrap();
    let foot = pair.assemblies[0].anchors[1].transform.w_axis.truncate();
    let (t, n, plinth) = pair
        .exterior_hit(foot + Vec3::Y, -Vec3::Y, 0., 0., 2.)
        .unwrap();
    assert!((t - 1.).abs() < 0.0001 && n.distance(Vec3::Y) < 0.0001);
    assert!(pair.exterior_at(&plinth, 0., 0.).unwrap().0.distance(foot) < 0.0001);
    stacked.landmarks[0].placements.remove(0);
    let one = generate(9, site, &stacked).unwrap();
    assert!(one.exterior_at(&above, 0., 0.).is_none());
    let copy = &mut recipe.landmarks[0].placements[0];
    (copy.x, copy.z, copy.scale, copy.yaw, copy.spin, copy.bob) = (-8., -31., 4., 90., 45., 4.);
    let moved = generate(9, site, &recipe).unwrap();
    let (q, n) = moved.exterior_at(&a, 2., 0.).unwrap();
    let origin = moved.assemblies[0].anchors[0].transform.w_axis.truncate();
    let rise = 2. - 2. * (2. * 0.86 + origin.x * 0.23 + origin.z * 0.19).cos();
    assert!(
        q.distance(origin + vec3(-4., 4. + rise, -0.4)) < 0.0001 && n.distance(-Vec3::Z) < 0.0001
    );
    let (_, _, shifted) = moved.exterior_hit(q + n, -n, 2., 0., 2.).unwrap();
    recipe.landmarks[0].placements.remove(0);
    assert!(
        generate(9, site, &recipe)
            .unwrap()
            .exterior_at(&shifted, 2., 0.)
            .is_none()
    );
}

#[test]
fn exterior_cast_meets_unassigned_quay_stone_above_the_bank() {
    let map = generate(
        613998,
        Site::new(Vec2::ZERO, vec2(24., 17.), 11.85),
        &Landscape {
            town: 1.,
            river: 2.5,
            ..Default::default()
        },
    )
    .unwrap();
    let stone = map.instances[map.foundations.end..]
        .iter()
        .find(|i| {
            i.piece == Piece::Stone
                && i.seed == 0.41
                && (i.transform.z_axis.z - 0.354).abs() < 0.0001
        })
        .unwrap();
    let p = stone.transform.transform_point3(vec3(0., 0.5, 0.38));
    let n = stone
        .transform
        .z_axis
        .truncate()
        .cross(stone.transform.x_axis.truncate())
        .normalize();
    let (t, hit, anchor) = map.exterior_hit(p + n * 0.01, -n, 0., 0., 0.02).unwrap();
    assert!((t - 0.01).abs() < 0.0001 && hit.distance(n) < 0.0001);
    assert!(map.exterior_at(&anchor, 5., 0.).unwrap().0.distance(p) < 0.0001);
}
