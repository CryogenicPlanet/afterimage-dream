use super::*;

fn game() -> Game {
    let mut g = Game::new(1737324).unwrap();
    g.start();
    g
}

#[test]
fn both_axes_open_visible_walkable_shortcuts_and_survive_remesh() {
    for (p, n) in [
        (vec3(6.4, 1.22, -8.), Vec3::Z),
        (vec3(10., 1.1, 6.2), Vec3::X),
    ] {
        let mut g = game();
        let a = p - n * 0.82;
        let b = p + n * 0.82;
        assert!(!g.nav.line(a, b) && !g.nav.player(p.xz(), 0.));
        assert!(g.breach_wall(p + n * 0.16, 1.65).unwrap());
        for _ in 0..2 {
            assert!(g.nav.line(a, b) && g.nav.line(b, a));
            assert!(
                !g.nav.line(a + Vec3::Y * 2.1, b + Vec3::Y * 2.1),
                "entire panel vanished"
            );
            assert!(g.nav.clear(p.xz()) && g.nav.player(p.xz(), 0.));
            assert_eq!(g.nav.route(a.xz(), b.xz()).unwrap(), vec![b.xz()]);
            g.camera.p = a.xz();
            g.walk(b.xz() - a.xz());
            assert!(
                g.camera.p.distance(b.xz()) < 0.01,
                "{:?} -> {:?}",
                g.camera.p,
                b
            );
            g.walk(a.xz() - b.xz());
            assert!(g.camera.p.distance(a.xz()) < 0.01);
            g.rebuild();
        }
    }
}

#[test]
fn sight_only_hole_and_overlapping_impacts_are_distinct() {
    let mut g = game();
    let p = vec3(10., 1.54, 6.2);
    let eye = |g: &Game| g.nav.line(p - Vec3::X, p + Vec3::X);
    assert!(!eye(&g));
    assert!(g.breach_wall(p, 0.2).unwrap());
    assert!(eye(&g));
    assert!(!g.nav.clear(p.xz()) && !g.nav.player(p.xz(), 0.));
    let rev = g.hotel.revision;
    assert!(!g.breach_wall(p, 0.2).unwrap());
    assert_eq!(g.hotel.revision, rev);
    for y in [0.45, 1.34] {
        assert!(g.breach_wall(p.with_y(y), 0.77).unwrap());
    }
    assert!(g.nav.clear(p.xz()) && g.nav.player(p.xz(), 0.) && eye(&g));
}

#[test]
fn protected_boundaries_misses_and_bad_input_leave_everything_untouched() {
    let mut g = game();
    let original = g.mood.clone();
    let revision = g.hotel.revision;
    for p in [
        vec3(0., 1.4, 17.),
        vec3(23.96, 1.1, 0.2),
        vec3(-23.96, 1.1, 13.),
        vec3(0., 1., 0.),
        vec3(6., 7.3, -8.),
    ] {
        assert!(!g.breach_wall(p, 1.2).unwrap(), "{p:?}");
    }
    for r in [0., -0.1, f32::NAN, f32::INFINITY, 200.] {
        assert!(g.breach_wall(vec3(6., 1., -8.), r).is_err());
    }
    assert!(g.breach_wall(Vec3::NAN, 1.).is_err());
    assert_eq!(g.mood, original);
    assert_eq!(g.hotel.revision, revision);
    assert!(!g.nav.player(vec2(0., 17.), 0.));
}

#[test]
fn garage_apertures_keep_working_across_damage_and_script_remesh() {
    let mut g = game();
    g.rule("carve(-1.8,1.45,.18)", 0).unwrap();
    let peek = |g: &Game| g.nav.line(vec3(-1.8, 1.45, 8.), vec3(-1.8, 1.45, 10.));
    assert!(peek(&g));
    assert!(g.breach_wall(vec3(1., 1.1, 8.8), 1.38).unwrap());
    assert!(peek(&g) && g.nav.clear(vec2(1., 9.)) && !g.nav.clear(vec2(-1.8, 9.)));
    g.rule("w.gravity=.6;restoreWall()", 0).unwrap();
    assert!(!peek(&g) && g.nav.clear(vec2(1., 9.)));
    assert!(g.mood.cuts.is_empty() && g.mood.breaches.len() == 1);
    g.rule("carve(-1.8,1.,1.25)", 0).unwrap();
    assert!(g.nav.clear(vec2(-1.8, 9.)) && g.nav.clear(vec2(1., 9.)));
}

#[test]
fn rotated_prop_keeps_local_damage_when_moved_removed_and_restored() {
    let mut g = game();
    g.rule(
        "create('wall',18,3);styleProp('wall',18,3,{yaw:90,scale:1.15})",
        0,
    )
    .unwrap();
    let p = vec3(18., 1.14, 3.);
    let visible = |g: &Game, p: Vec3| g.nav.line(p - Vec3::X, p + Vec3::X);
    assert!(!visible(&g, p));
    assert!(g.breach_wall(p + Vec3::X * 0.18, 1.43).unwrap());
    assert!(visible(&g, p) && g.nav.clear(p.xz()));
    g.rule(
        "moveProp('wall',18,3,18,4);styleProp('wall',18,4,{color:0x732391})",
        0,
    )
    .unwrap();
    let q = p + Vec3::Z;
    assert!(visible(&g, q) && g.nav.clear(q.xz()));
    assert!(!visible(&g, q + Vec3::Y * 1.86));
    g.rule("removeProp('wall',18,4)", 0).unwrap();
    assert!(visible(&g, q + Vec3::Y * 1.86));
    g.rule("undoRemoval()", 0).unwrap();
    assert!(visible(&g, q) && !visible(&g, q + Vec3::Y * 1.86));
}

#[test]
fn nested_layers_keep_separate_wall_state_and_bounds() {
    let mut g = Game::new(1737324).unwrap();
    g.enable_frame();
    g.start();
    assert!(g.breach_wall(vec3(6.4, 1.1, -8.), 1.6).unwrap());
    for (who, range) in [(0, 2.3), (2, 1.65)] {
        g.camera.p = g.people[who].pos + vec2(0., range);
        g.camera.yaw = 0.;
        g.camera.pitch = -0.1;
        g.enter_dream().unwrap();
        assert!(g.mood.breaches.is_empty());
        let [x, _, _, _] = g.hotel.bounds.unwrap();
        assert!(!g.breach_wall(vec3(x, 1.2, 0.), 1.4).unwrap());
        assert!(!g.nav.player(vec2(x, 0.), 0.));
        g.rule("create('wall',0,5.4)", 0).unwrap();
        let p = vec3(0., 1.1, 5.4);
        assert!(!g.nav.line(p - Vec3::Z, p + Vec3::Z));
        assert!(g.breach_wall(p, 1.43).unwrap());
        assert!(g.nav.line(p - Vec3::Z, p + Vec3::Z) && g.nav.clear(p.xz()));
        g.rebuild();
        assert!(g.nav.clear(p.xz()));
    }
    g.wake().unwrap();
    assert!(g.nav.clear(vec2(0., 5.4)));
    assert_eq!(g.mood.props[0].breaches.len(), 1);
    g.wake().unwrap();
    assert_eq!(g.mood.breaches.len(), 1);
    assert!(g.nav.clear(vec2(6.4, -8.)));
}

#[test]
fn cleared_lamp_mount_removes_both_fixtures_and_their_lighting() {
    let mut g = game();
    let count =
        |g: &Game| g.hotel.room.opaque[&Shape::Recipe("sconce", 1, 1f32.to_bits(), false)].len();
    let (lamps, bulbs, fixtures) = (g.hotel.lamps.len(), g.hotel.bulbs.len(), count(&g));
    let p = vec3(7.6975, 2.02, -8.);
    assert!(g.breach_wall(p, 0.54).unwrap());
    assert!(g.nav.line(p - Vec3::Z, p + Vec3::Z));
    assert_eq!(g.hotel.lamps.len(), lamps - 2);
    assert_eq!(g.hotel.bulbs.len(), bulbs - 4);
    assert_eq!(count(&g), fixtures - 2);
}

#[test]
fn openings_are_bounded_and_duplicate_hits_do_not_grow_the_recipe() {
    let mut g = game();
    let p = vec3(6.4, 1.5, -8.);
    assert!(g.breach_wall(p, 0.45).unwrap());
    let original = g.mood.clone();
    for i in 1..=50 {
        assert!(!g.breach_wall(p, 0.1 + i as f32 * 0.005).unwrap());
    }
    assert_eq!(original, g.mood);
    assert!(g.breach_wall(p, 0.73).unwrap());
    assert_eq!(g.mood.breaches.len(), 1, "expanding a cut wasted a slot");
    let mut invalid = g.mood.clone();
    invalid.breaches[0].cut.radius = -1.;
    assert!(validate(&invalid).is_err());
    invalid.breaches = vec![g.mood.breaches[0].clone(); LIMIT + 1];
    assert!(validate(&invalid).is_err());
    let mut invalid = g.mood.clone();
    invalid.props[0]
        .breaches
        .push(g.mood.breaches[0].cut.clone());
    assert!(validate(&invalid).is_err());
}

#[test]
fn jolt_releases_a_box_blocked_by_the_intact_panel() {
    let mut g = game();
    g.rule("create('wall',18,3);create('gift',18,2.33)", 0)
        .unwrap();
    let push = |g: &mut Game, z: f32| {
        g.world.step(vec2(18., z), 0., 1. / 60., 0.);
        g.world.bodies.last().unwrap().pose.w_axis.z
    };
    for _ in 0..90 {
        push(&mut g, 1.42);
    }
    for i in 0..30 {
        push(&mut g, 1.42 + 0.02 * i as f32);
    }
    let before = push(&mut g, 2.02);
    assert!((2.4..2.62).contains(&before), "stopped at {before}");
    assert!(g.breach_wall(vec3(18., 1.1, 2.84), 1.48).unwrap());
    for i in 0..93 {
        push(&mut g, 2.02 + 0.02 * i as f32);
    }
    let after = push(&mut g, 3.88);
    assert!(after > 3.9, "gift stopped at {after}");
}

#[test]
fn no_unsupported_fragments_survive_a_severed_screen() {
    let mut g = game();
    let screen = &g.dream.screens[0];
    let p = vec3(screen.x, 1.28, screen.z);
    let depth = screen.depth;
    assert!(!g.nav.line(
        p.with_y(2.85) - Vec3::X * 0.4,
        p.with_y(2.85) + Vec3::X * 0.4
    ));
    for dz in [-0.35, 0., 0.35] {
        assert!(g.breach_wall(p + Vec3::Z * (depth * dz), 1.04).unwrap());
    }
    assert!(g.nav.line(
        p.with_y(2.85) - Vec3::X * 0.4,
        p.with_y(2.85) + Vec3::X * 0.4
    ));
}

#[test]
fn intersecting_walls_share_one_blast_at_a_corner() {
    let mut g = game();
    let before = g.hotel.revision;
    let p = vec3(-9.84, 1.3, 8.84);
    assert!(g.breach_wall(p, 1.73).unwrap());
    assert_ne!(g.hotel.revision, before);
    for (q, dir) in [
        (vec3(-8.95, 1.3, 9.), Vec3::Z),
        (vec3(-10., 1.3, 7.9), Vec3::X),
    ] {
        assert!(g.nav.line(q - dir * 0.42, q + dir * 0.42));
    }
    let column = vec3(-10., 1.3, 9.);
    assert!(!g.nav.line(column - Vec3::X, column + Vec3::X));
}

#[test]
fn a_burst_without_physics_ticks_reuses_colliders_and_rejects_overflow_atomically() {
    let mut g = game();
    for y in [0.68, 2.15, 3.68] {
        for sign in [-1., 1.] {
            for (x, z) in [(10., -5.), (10., 5.), (6., -8.), (6., 9.)] {
                assert!(g.breach_wall(vec3(x * sign, y, z), 0.77).unwrap());
            }
        }
    }
    assert_eq!(g.mood.breaches.len(), LIMIT);
    let stored = serde_json::to_vec(&g.mood).unwrap();
    let mut restored = serde_json::from_slice::<Mood>(&stored).unwrap();
    restored.origin = g.mood.origin;
    assert_eq!(restored, g.mood);
    let revision = g.hotel.revision;
    assert!(g.breach_wall(vec3(10., 1.4, 7.), 0.45).is_err());
    assert_eq!(g.hotel.revision, revision);
    assert_eq!(g.mood, restored);
    g.tick();
    assert!(g.nav.line(vec3(9.25, 2.15, -5.), vec3(10.75, 2.15, -5.)));
}

impl Game {
    fn breach_wall(&mut self, p: Vec3, radius: f32) -> Result<bool> {
        let mut w = self.mood.clone();
        if !self.hotel.walls.project(&mut w, p, radius)? {
            return Ok(false);
        }
        validate(&w)?;
        let next = self.staged_hotel(&w);
        if !self.hotel.has_new_opening(&next) {
            return Ok(false);
        }
        self.check_solid_budget(&next)?;
        let nav = self.world.routes(&next)?;
        self.world.apply(&next, &self.hotel.solids).unwrap();
        self.hotel = next;
        self.mood = w;
        self.install_routes(nav);
        Ok(true)
    }
}

#[test]
fn architect_opening_is_traversable_reversible_and_atomic() {
    let mut g = game();
    let p = vec2(6.4, -8.);
    let cast = "fracture({x:6.4,y:1.2,z:-8},1.65)";
    assert!(!g.nav.player(p, 0.));
    assert!(g.rule(&format!("{cast}; kill('nobody')"), 0).is_err());
    assert!(!g.nav.player(p, 0.) && g.mood.breaches.is_empty());
    g.rule(cast, 0).unwrap();
    assert!(g.nav.player(p, 0.));
    assert!(g.rule(cast, 0).is_err());
    g.replay_edit(false, false).unwrap();
    assert!(!g.nav.player(p, 0.));
    g.replay_edit(true, false).unwrap();
    assert!(g.nav.player(p, 0.));
}

#[test]
fn damage_resolves_in_proposed_layout_and_can_cut_created_walls() {
    let mut g = game();
    g.rule("create('wall',18,3); fracture({x:18,y:1.1,z:3},1.31)", 0)
        .unwrap();
    assert_eq!(g.mood.props.last().unwrap().breaches.len(), 1);
    assert!(g.nav.player(vec2(18., 3.), 0.));
}

#[test]
fn only_geometry_can_author_damage_and_undo_repairs_an_existing_prop() {
    let mut g = game();
    assert!(
        g.rule(
            "w.breaches=Array(24).fill({panel:[0,0],cut:{x:0,y:1,radius:.25}})",
            0
        )
        .is_err()
    );
    g.rule("create('wall',18,3)", 0).unwrap();
    assert!(
        g.rule("w.props[w.props.length-1].breaches=[{x:0,y:1,radius:1}]", 0)
            .is_err()
    );
    g.rule("fracture({x:18,y:1.1,z:3},1.31)", 0).unwrap();
    assert!(g.nav.player(vec2(18., 3.), 0.));
    g.replay_edit(false, false).unwrap();
    assert!(g.mood.props.last().unwrap().breaches.is_empty());
    assert!(!g.nav.player(vec2(18., 3.), 0.));
    g.replay_edit(true, false).unwrap();
    assert!(g.nav.player(vec2(18., 3.), 0.));
}

#[test]
fn launcher_passage_matches_both_surface_rays_and_walking_after_the_dust_settles() {
    let mut g = Game::new(613998).unwrap();
    g.start();
    g.rule("blast({x:6.4,y:1.2,z:-7.84,normal:{x:0,y:0,z:1}},3,2)", 0)
        .unwrap();
    assert!(g.world.flight.bursts.iter().any(|b| b.fractured));
    for _ in 0..140 {
        g.tick();
    }
    assert!(g.world.flight.bursts.is_empty());
    for _ in 0..2 {
        let a = vec3(6.17, 1.2, -7.32);
        let b = vec3(6.63, 1.2, -8.68);
        for (from, to) in [(a, b), (b, a)] {
            for height in [0.025, 1.2, 1.76] {
                let start = from.with_y(height);
                let end = to.with_y(height);
                assert!(g.nav.line(start, end));
                assert!(
                    g.hotel
                        .surface_hit(start, (end - start).normalize(), start.distance(end))
                        .is_none()
                );
            }
            assert_eq!(g.nav.route(from.xz(), to.xz()).unwrap(), vec![to.xz()]);
            g.camera.p = from.xz();
            g.walk(to.xz() - from.xz());
            assert!(g.camera.p.distance(to.xz()) < 0.01);
        }
        g.rebuild();
    }
}
