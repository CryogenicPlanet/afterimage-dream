use super::*;

fn hotel() -> Site {
    Site::new(Vec2::ZERO, vec2(24., 17.), 11.85)
}

#[test]
fn a_cleared_hillside_keeps_recessed_bays_and_a_sealed_deck_on_every_side() {
    let site = hotel();
    let spec = Landscape {
        town: 0.,
        forest: 0.,
        river: 0.,
        relief: 0.,
        ..Default::default()
    };
    let map = generate(613998, site, &spec).unwrap();
    assert!(map.parcels.is_empty());
    for n in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y] {
        let dir = vec3(-n.x, 0., -n.y);
        let along = n.perp() * (site.half - 0.5);
        let mut deepest = 0f32;
        for j in -30..=30 {
            let edge = n * site.half + along * (j as f32 / 30.);
            assert!(map.ground(edge + n * 0.45, 0., false).is_some());
            assert!(map.ground(edge + n * 0.4, 0., false).is_none());
            let eye = vec3(edge.x, -6., edge.y) - dir * 2.;
            let d = map.foundation_hit(eye, dir).unwrap();
            assert!((1.85..4.).contains(&d));
            deepest = deepest.max(d);
        }
        assert!(deepest > 3.);
    }
}

#[test]
fn cut_and_flood_keep_fittings_on_the_stone_and_below_the_floor() {
    let site = hotel();
    for water in [0., 36.] {
        let spec = Landscape {
            town: 0.,
            forest: 1.,
            water,
            brushes: vec![
                Brush {
                    x: -24.,
                    z: -17.,
                    radius: 3.,
                    rise: 26.,
                },
                Brush {
                    x: 14.,
                    z: -17.,
                    radius: 7.,
                    rise: -12.,
                },
            ],
            ..Default::default()
        };
        let f = Field::new(site, &spec, 613998);
        let mut g = Grid::build(&f);
        let mut parts = vec![];
        build(&f, &mut g, &mut parts);
        assert!(parts.len() < 1500);
        let mut lights = 0;
        for i in &parts {
            let m = i.transform;
            let p = m.w_axis.truncate();
            let r = (m.x_axis.abs() + m.y_axis.abs() + m.z_axis.abs()).truncate() * 0.5;
            assert!(m.is_finite() && m.determinant() > 0.);
            assert!(p.y + r.y < 0.);
            let q = vec2(p.x, p.z);
            assert!((q.abs() + vec2(r.x, r.z) - site.half).max_element() < 0.15);
            let seated = |at, supports: &[Piece]| {
                parts.iter().any(|a| {
                    supports.contains(&a.piece)
                        && a.transform
                            .inverse()
                            .transform_point3(at)
                            .abs()
                            .max_element()
                            < 0.501
                })
            };
            if i.piece == Piece::Lantern {
                lights += 1;
                assert!(p.y - r.y > g.sample(q).max(f.sea));
                assert!(seated(p, &[Piece::Iron]));
            } else if i.piece == Piece::Reed(1) {
                let root = m.transform_point3(vec3(0., -0.083, 0.));
                assert!(seated(root, &[Piece::Stone, Piece::Cornice]));
            }
        }
        assert_eq!(lights > 0, water == 0.);
        assert_eq!(!g.lighting.is_empty(), water == 0.);
    }
}

#[test]
fn the_track_side_coping_stays_behind_the_platform_edge() {
    let spec = Landscape {
        town: 0.,
        relief: 0.,
        river: 0.,
        forest: 0.,
        ..Default::default()
    };
    for side in [-1., 1.] {
        let mut site = Site::new(vec2(-2.695 * side, 0.), vec2(4.995, 14.4), 4.05);
        site.corridor = Some([side * 4.3, 3.46, -1.34]);
        let map = generate(613998, site, &spec).unwrap();
        for i in &map.instances[map.foundations.clone()] {
            let m = i.transform;
            let r = (m.x_axis.abs() + m.y_axis.abs() + m.z_axis.abs()) * 0.5;
            if m.w_axis.y + r.y > -1.34 + RAIL_HEAD + 0.001 {
                assert!(m.w_axis.x * side + r.x < 2.30 - 0.035);
            }
        }
        let train = site.train_at(0.).unwrap();
        for gauge in [-crate::line::HALF_GAUGE, crate::line::HALF_GAUGE] {
            let eye = vec3(train.x + gauge, 0., 0.);
            let top = -map.foundation_hit(eye, -Vec3::Y).unwrap();
            assert!((top - train.y - crate::line::TREAD).abs() < 0.0001);
        }
    }
}

#[test]
fn a_low_glass_gallery_has_a_capped_sill_even_on_cleared_ground() {
    let site = Site::new(Vec2::ZERO, vec2(5.69, 10.4), 2.15);
    let spec = Landscape {
        town: 0.,
        forest: 0.,
        river: 0.,
        relief: 0.,
        ..Default::default()
    };
    let map = generate(613998, site, &spec).unwrap();
    let wall = &map.instances[map.foundations.clone()];
    assert!(wall.len() < 100);
    assert!(
        wall.iter()
            .all(|i| matches!(i.piece, Piece::Stone | Piece::Cornice))
    );
    let above = map
        .foundation_hit(vec3(0., -0.1, 12.), Vec3::NEG_Z)
        .unwrap();
    let below = map
        .foundation_hit(vec3(0., -0.7, 12.), Vec3::NEG_Z)
        .unwrap();
    assert!(below > above + 0.1);
}
