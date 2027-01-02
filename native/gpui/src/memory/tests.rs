use super::*;
use crate::{
    data::{bearing, heading},
    dream_layout::{GALLERY, LOFT, SLAB},
    mastery::Career,
    proof::face_guest as face_ground_guest,
};
use glam::Vec3Swizzles;

fn game(index: u32, tier: u8) -> Game {
    let mut g = Game::new(1737324 + index).unwrap();
    g.dives.loadout = crate::mastery::Loadout::staged(tier);
    g.start();
    g
}
fn face_guest(g: &mut Game, who: usize) -> Result<()> {
    let floor = g.people[who].floor;
    stand(g, floor);
    if floor == 0. {
        return face_ground_guest(g, who);
    }
    g.camera.p = g.people[who].pos + Vec2::Y;
    g.camera.yaw = 0.;
    g.camera.pitch = 0.;
    ensure!(
        g.focus() == Some(who) && g.can_talk(who),
        "unable to approach upstairs guest"
    );
    Ok(())
}

fn descend(g: &mut Game, who: usize) {
    face_guest(g, who).unwrap();
    assert!(g.focus_hint(who).contains("Enter dream"), "{}", NAMES[who]);
    g.enter_dream().unwrap();
    assert_eq!(g.set.memory.unwrap().owner, who);
}
fn stand(g: &mut Game, floor: f32) {
    g.feet = floor;
    g.camera.eye = floor + 1.63;
}

fn collect(g: &mut Game) {
    let floor = g.safe_floor();
    let p = g.set.memory.unwrap().mark();
    if let Some(panel) = g.set.memory.unwrap().panel()
        && g.has_sealed_safe()
    {
        let approach = g.vault_approach().unwrap();
        assert!(
            g.nav
                .path_3d(xz(g.camera.p, g.feet), xz(approach, floor))
                .is_some()
        );
        stand(g, floor);
        g.camera.p = approach;
        g.camera.yaw = bearing(approach - panel);
        g.camera.pitch = -0.32;
        assert_eq!(g.fixture().unwrap().0, "seam");
        assert!(g.use_fixture());
        assert!(g.safe_opened, "{}", g.speech);
    }
    let entry = g.camera.p;
    for i in 0..48 {
        let spot = p + heading(std::f32::consts::TAU * i as f32 / 48.) * 1.56;
        if !g.nav.player(spot, floor) || g.nav.path_3d(xz(entry, g.feet), xz(spot, floor)).is_none()
        {
            continue;
        }
        stand(g, floor);
        g.camera.p = spot;
        g.camera.yaw = bearing(spot - p);
        g.camera.pitch = -0.29;
        if let Some(("memory", _)) = g.fixture() {
            if g.has_sealed_safe() {
                assert!(g.use_fixture());
                assert!(!g.remembered(), "sealed safe must block keepsake");
                g.quick_effect("crack the safe")
                    .expect("safe breach rule")
                    .expect("safe breach succeeds");
                assert!(!g.has_sealed_safe());
            }
            assert!(g.use_fixture());
            assert!(g.remembered());
            return;
        }
    }
    panic!("{} has no way to the keepsake from {entry:?}", g.status());
}
#[test]
fn eight_hosts_have_reachable_clues_and_leave_the_reception_in_place() {
    for index in 0..=2 {
        let mut g = game(index, 0);
        let start = g.time();
        for (id, name) in NAMES.iter().enumerate() {
            descend(&mut g, id);
            assert!(g.set.present[id], "{name}");
            assert_eq!(g.r.deadline, 270 * 30);
            assert_eq!(g.dives.parent(), "the hotel");
            g.advance(0.25);
            assert!(g.set.room().unwrap().cast.len() >= 3);
            assert!(g.mood.environment.validate().is_ok());
            assert_eq!(g.r.outcome, 0);
            collect(&mut g);
            assert!(g.notes.last().unwrap().contains(NAMES[g.dream.answer]));
            assert!(!g.notes.last().unwrap().contains('{'));
            let n = g.notes.len();
            g.use_fixture();
            assert_eq!(g.notes.len(), n);
            for resident in &g.set.room().unwrap().cast {
                let other = slot(&resident.who);
                face_guest(&mut g, other).unwrap();
                assert!(g.enter_dream().is_err());
            }
            g.wake().unwrap();
            assert_eq!(g.notes.len(), id + 1);
            assert_eq!(g.time(), start);
        }
    }
}

#[test]
fn a_crossing_remembers_only_the_departing_room_and_is_absent_from_exposures() {
    let mut g = game(1, 1);
    let lobby = g.view().scene_id;
    assert_eq!(g.view().transition_from, None);
    descend(&mut g, 0);
    let first = g.view().scene_id;
    assert_ne!(first, lobby);
    assert_eq!(g.view().transition_from, Some(lobby));
    assert!(!g.view().returning);
    assert!(g.view().transition > 0.99);
    g.advance(0.3);
    assert!((0.5..0.8).contains(&g.view().transition));
    let still = g.view().freeze();
    assert_eq!(still.transition, 0.);
    assert_eq!(still.transition_from, None);
    descend(&mut g, 2);
    let second = g.view().scene_id;
    assert_eq!(g.view().transition_from, Some(first));
    g.wake().unwrap();
    assert!(g.view().returning);
    assert_eq!(g.view().scene_id, first);
    assert_eq!(g.view().transition_from, Some(second));
    g.advance(1.);
    assert_eq!(g.view().transition, 0.);
    g.wake().unwrap();
    assert_eq!(g.view().transition_from, Some(first));
    assert_eq!(g.view().scene_id, lobby);
}

#[test]
fn a_crossing_releases_completely_and_respects_stronger_construction() {
    use crate::construction::Optics;
    for returning in [true, false] {
        let mut optics = Optics::default();
        optics.crossing(0., returning, 2);
        assert_eq!(optics.state, [0.; 4]);
        optics.crossing(0.87, returning, 2);
        assert!(optics.state[0] > 0.7);
        let mut build = Optics {
            state: [1., 0.2, 0.5, 0.6],
            anchor: [1.; 4],
            serial: 3,
        };
        let original = build;
        build.crossing(0.87, returning, 2);
        assert_eq!(build.state, original.state);
        assert_eq!(build.anchor, original.anchor);
        assert_eq!(build.serial, original.serial);
    }
}

#[test]
fn three_layers_have_independent_times_and_branches() {
    let mut g = game(1, 2);
    g.rule("afterSeconds(1,'w.dark=true')", 0).unwrap();
    descend(&mut g, 0);
    assert_eq!(g.r.deadline, 330 * 30);
    g.rule("afterSeconds(2,'w.snow=.82')", 0).unwrap();
    g.advance(0.5);
    let moment = g.step_no;
    descend(&mut g, 2);
    face_guest(&mut g, 0).unwrap();
    assert!(g.enter_dream().is_err(), "no cycle");
    g.advance(3.);
    collect(&mut g);
    descend(&mut g, 3);
    assert_eq!(g.dives.depth(), 3);
    let answer = g.dream.answer;
    g.answer(answer);
    assert_eq!(g.r.outcome, 0, "accuse only at the hotel");
    collect(&mut g);
    g.advance(4.);
    g.wake().unwrap();
    assert!((g.time() - 3.).abs() < 1e-5);
    assert_eq!(g.notes.len(), 2);
    g.wake().unwrap();
    assert_eq!(g.step_no, moment);
    assert!(g.mood.snow < 0.4);
    let eye = g.camera.p;
    g.wake().unwrap();
    assert_eq!(g.time(), 0.);
    assert!(!g.mood.dark);
    assert_eq!(g.notes.len(), 2);
    descend(&mut g, 6);
    assert_eq!(g.time(), 0.);
    g.advance(2.1);
    assert!(g.mood.snow < 0.1);
    g.wake().unwrap();
    descend(&mut g, 0);
    assert_eq!(g.camera.p, eye);
    assert_eq!(g.step_no, moment);
    g.advance(1.7);
    assert!((g.mood.snow - 0.82).abs() < 1e-4);
    g.wake().unwrap();
    g.advance(1.1);
    assert!(g.mood.dark);
    g.answer(answer);
    assert_eq!(g.r.outcome, 1);
}

#[test]
fn a_timeout_wakes_one_layer_and_cannot_be_reset_by_reentry() {
    let mut g = game(2, 1);
    descend(&mut g, 6);
    descend(&mut g, 2);
    assert_eq!(g.r.deadline, 300 * 30);
    g.r.ticks = g.r.deadline - 1;
    g.mode(Mode::Notes(None));
    g.advance(2.);
    assert_eq!(g.dives.depth(), 2);
    g.mode(Mode::Play);
    g.advance(0.1);
    assert_eq!(g.dives.depth(), 1);
    assert_eq!(g.r.outcome, 0);
    face_guest(&mut g, 2).unwrap();
    assert!(g.enter_dream().is_err());
    g.wake().unwrap();
    assert_eq!(g.r.outcome, 0);
}
#[test]
fn all_extractions_support_diving_and_easy_wins_never_unlock_deep_dives() {
    let mut career = Career::open(None);
    let mut g = game(0, 0);
    assert!(g.can_dive());
    descend(&mut g, 2);
    assert!(g.has_sealed_safe());
    collect(&mut g);
    g.wake().unwrap();
    g.complete_story(&mut career);
    assert_eq!(career.unlocked(), crate::mastery::Sedative::Light);
    for i in [0, 0, 1, 2] {
        let mut g = game(i, 0);
        g.answer(g.dream.answer);
        assert_eq!(g.r.outcome, 1);
        g.complete_story(&mut career);
        assert_eq!(career.unlocked(), crate::mastery::Sedative::Light);
    }
}

#[test]
fn only_secure_round_trips_on_winning_runs_count() {
    use crate::mastery::Sedative;
    let mut career = Career::open(None);
    let mut tutorial = game(0, 0);
    tutorial.answer(tutorial.dream.answer);
    tutorial.complete_story(&mut career);
    let mut lost = game(1, 0);
    descend(&mut lost, 2);
    collect(&mut lost);
    lost.wake().unwrap();
    lost.r.outcome = 2;
    lost.complete_story(&mut career);

    let mut g = game(1, 0);
    descend(&mut g, 0);
    collect(&mut g);
    g.wake().unwrap();
    descend(&mut g, 2);
    collect(&mut g);
    g.r.outcome = 2;
    g.kick_if_needed();
    assert_eq!(g.dives.depth(), 0);
    assert_eq!(g.notes.len(), 2);
    g.answer(g.dream.answer);
    g.complete_story(&mut career);
    assert_eq!(career.unlocked(), Sedative::Light);
    assert!(career.progress().unwrap().contains("1/2 dreamers"));
    // Revisiting a solved story can earn new experience, but waking
    // involuntarily on the outer leg loses every return in that chain.
    let mut chain = game(1, 1);
    descend(&mut chain, 0);
    descend(&mut chain, 2);
    collect(&mut chain);
    chain.wake().unwrap();
    chain.r.outcome = 2;
    chain.kick_if_needed();
    chain.answer(chain.dream.answer);
    chain.complete_story(&mut career);
    assert_eq!(career.unlocked(), Sedative::Light);

    let mut retry = game(1, 0);
    descend(&mut retry, 2);
    collect(&mut retry);
    retry.wake().unwrap();
    retry.answer(retry.dream.answer);
    retry.complete_story(&mut career);
    assert_eq!(career.unlocked(), Sedative::Sustained);
    let mut plant = Game::new(1737324).unwrap();
    plant.select_planting();
    plant.cycle_sedative();
    plant.start();
    assert!(!plant.started);
    plant.dives.loadout = crate::mastery::Loadout::from_career(&career);
    assert!(!plant.dives.loadout.equip(Sedative::Deep));
    plant.start();
    assert!(!plant.started);
    plant.cycle_sedative();
    plant.start();
    assert!(plant.started);
    plant.cycle_sedative();
    assert_eq!(plant.dives.loadout.selected(), Sedative::Sustained);
}

#[test]
fn residents_have_no_hotel_secret_and_watchers_only_turn_here() {
    for (id, name) in NAMES.iter().enumerate() {
        let mut g = game(2, 1);
        descend(&mut g, id);
        assert!(!g.can_confide(0));
        assert!(!g.hunted());
        assert!(g.people.iter().all(|p| p.hunter.is_none()));
        g.evidence("private", "Only on this side of the glass".into());
        g.advance(5.8);
        g.blood(crate::vigilance::HUNT - g.r.tension);
        g.advance(0.25);
        assert!(g.hunted(), "{}", g.status());
        assert!(g.people.iter().any(|p| p.hunter.is_some()), "{name}");
        g.wake().unwrap();
        assert!(!g.hunted());
        assert!(g.notes.is_empty());
        assert_eq!(g.r.tension, 0);
    }
}

#[test]
fn a_style_is_editable_reversible_and_local_to_its_dream() {
    use crate::environment::ArtStyle;
    let mut g = game(1, 2);
    let home = g.mood.environment.lens;
    descend(&mut g, 0);
    let original = g.mood.environment.lens;
    assert_eq!(original.style, ArtStyle::Afterglow);
    let rev = g.hotel.revision;
    g.rule("lens({style:'noir'})", 0).unwrap();
    assert_eq!(g.mood.environment.lens.style, ArtStyle::Noir);
    assert_eq!(rev, g.hotel.revision);
    assert!(g.rule("lens({style:'missing'});timeScale(.2)", 0).is_err());
    assert_eq!(g.mood.time_scale, 1.);
    assert_eq!(g.mood.environment.lens.style, ArtStyle::Noir);
    descend(&mut g, 2);
    assert_eq!(g.mood.environment.lens.style, ArtStyle::Cyanotype);
    g.wake().unwrap();
    assert_eq!(g.mood.environment.lens.style, ArtStyle::Noir);
    g.rule("lens('reset')", 0).unwrap();
    assert_eq!(g.mood.environment.lens, original);
    g.wake().unwrap();
    assert_eq!(g.mood.environment.lens, home);
}

#[test]
fn the_notebook_follows_the_player_but_local_notes_do_not() {
    let mut g = game(1, 2);
    g.notes.push("hotel note".into());
    descend(&mut g, 0);
    assert!(g.notes.is_empty());
    collect(&mut g);
    let mira = g.notes[0].clone();
    g.notes.push("station note".into());
    g.wake().unwrap();
    assert_eq!(g.notes, ["hotel note", &mira]);
    descend(&mut g, 4);
    assert_eq!(g.notes, [mira.as_str()]);
    descend(&mut g, 0);
    g.wake().unwrap();
    assert!(!g.speech.contains("New evidence"));
    assert_eq!(g.notes, [mira.as_str()]);
    descend(&mut g, 0);
    // The same object reveals more when we reach it a layer deeper.
    collect(&mut g);
    assert_eq!(g.notes.len(), 3);
    g.wake().unwrap();
    assert!(g.speech.contains("New evidence"));
    assert_eq!(g.notes.len(), 2);
    g.wake().unwrap();
    assert_eq!(g.notes.len(), 3);
    assert!(!g.notes.iter().any(|s| s == "station note"));
    descend(&mut g, 2);
    assert_eq!(g.notes.len(), 2);
}

#[test]
fn each_answer_has_three_consistent_pairs_and_personal_clues_for_both_missions() {
    for seed in [1737325, 1737326] {
        let mut dream = crate::data::Dream::new(seed);
        for (answer, &name) in NAMES.iter().enumerate().take(6).skip(2) {
            dream.answer = answer;
            let mut partners = std::collections::BTreeSet::new();
            for world in WORLDS.iter() {
                let [first, second, third] = [1, 2, 3].map(|depth| world.finding(&dream, depth));
                let text = first.split_once("  /  ").unwrap().1;
                let names: Vec<_> = (2..6).filter(|&id| text.contains(NAMES[id])).collect();
                assert_eq!(names.len(), 2, "{text}");
                assert!(names.contains(&answer));
                partners.insert(*names.iter().find(|&&id| id != answer).unwrap());
                assert!(third.split_once("  /  ").unwrap().1.contains(name));
                assert!(
                    [first, second, third]
                        .iter()
                        .all(|s| !s.contains(['{', '}']))
                );
            }
            assert_eq!(partners.len(), 3);
        }
    }
}

#[test]
fn inner_dream_exit_names_exact_cause_for_timeout_capture_and_wake() {
    let mut g = game(1, 0);
    descend(&mut g, 0);
    g.r.ticks = g.r.deadline - 1;
    g.advance(0.1);
    assert_eq!(g.dives.depth(), 0);
    assert!(
        g.speech.contains("Mira’s dream ran out of time"),
        "{}",
        g.speech
    );
    assert!(
        g.alarm
            .as_ref()
            .is_some_and(|(_, text)| text.contains("timed out")),
        "{:?}",
        g.alarm
    );

    descend(&mut g, 2);
    g.r.outcome = 2;
    g.kick_if_needed();
    assert_eq!(g.dives.depth(), 0);
    assert!(
        g.speech.contains("Ada’s subconscious forced you awake"),
        "{}",
        g.speech
    );
    assert!(
        g.alarm
            .as_ref()
            .is_some_and(|(_, text)| text.contains("Caught in Ada’s dream")),
        "{:?}",
        g.alarm
    );

    descend(&mut g, 4);
    g.wake().unwrap();
    assert!(g.speech.contains("Woke from Tess’s dream"), "{}", g.speech);
}

#[test]
fn every_wing_is_connected_and_every_vault_is_hidden() {
    for owner in [1, 3, 4, 5, 6, 7] {
        let mut floors = std::collections::BTreeSet::new();
        let mut kinds = std::collections::BTreeSet::new();
        let mut vaults = std::collections::BTreeSet::new();
        let mut junctions = std::collections::BTreeSet::new();
        for seed in 0..64 {
            let world = World::for_run(seed, owner, VaultState::Hidden);
            let plan = world.layout.as_ref().unwrap();
            let repeat = DreamLayout::generate(seed, world.hall, owner);
            assert_eq!(repeat.walls, plan.walls);
            assert_eq!(repeat.doors, plan.doors);
            assert_eq!(repeat.vault_pos, world.mark());
            assert_eq!(plan.stops.len(), 6);
            assert_eq!(plan.leads.len(), 3);
            kinds.insert(plan.concealment as usize);
            vaults.insert(plan.vault_pos.to_array().map(f32::to_bits));
            junctions.insert(
                plan.doors
                    .iter()
                    .filter(|d| d.side)
                    .map(|d| (d.at.x > 0., d.at.y > plan.foyer))
                    .collect::<Vec<_>>(),
            );
            let mut g = Game::load_scene(seed, world.stage(), None).unwrap();
            let entry = xz(g.camera.p, 0.);
            let detail = format!(
                "{} seed {seed} {:?} at {}",
                world.room.host, plan.concealment, plan.vault_floor
            );
            assert_eq!(plan.stairs, repeat.stairs);
            assert_eq!(plan.decks, repeat.decks);
            assert_eq!(plan.stairs, g.nav.stairs);
            assert!(plan.decks.iter().any(|(p, _)| p.y == GALLERY));
            assert_eq!(plan.decks.iter().any(|(p, _)| p.y == LOFT), plan.loft);
            assert!(plan.stairs.iter().any(|s| s.top.y == GALLERY));
            assert_eq!(plan.stairs.iter().any(|s| s.top.y == LOFT), plan.loft);
            assert!(plan.leads.iter().any(|l| l.floor == 0.));
            assert!(plan.leads.iter().any(|l| l.floor == GALLERY));
            for stops in [&plan.stop_floors[..4], &plan.stop_floors[4..]] {
                assert!(stops.contains(&0.) && stops.contains(&GALLERY));
            }
            for &[a, b] in &plan.rails {
                assert!(
                    !g.nav.player(a.lerp(b, 0.5).xz(), a.y),
                    "{detail} missing rail {a:?} -> {b:?}"
                );
            }
            floors.insert(plan.vault_floor.to_bits());
            let goal = g.vault_approach_3d().unwrap();
            // Check exact support and exercise the whole patrol, including
            // transitions between floors and every dreamer's escape route.
            let points = plan
                .stops
                .iter()
                .zip(plan.stop_floors)
                .map(|(p, y)| xz(Vec2::from_array(*p), y))
                .chain(plan.leads.iter().map(|l| xz(l.at, l.floor)))
                .chain([goal, entry]);
            let mut from = entry;
            for p in points {
                assert!(
                    world.room.contains(p.xz().into())
                        && g.nav.floor_clear(p.xz(), p.y)
                        && g.nav.player(p.xz(), p.y),
                    "{detail} blocked {p:?}"
                );
                for (a, b) in [(from, p), (entry, p), (p, goal)] {
                    assert!(
                        g.nav.path_3d(a, b).is_some(),
                        "{detail} unreachable {a:?} -> {b:?}"
                    );
                }
                from = p;
            }
            let eye = entry + Vec3::Y * 1.62;
            let safe = world.mark_3d() + Vec3::Y * 1.36;
            assert!(safe.distance(entry) >= 8.);
            assert!(!g.nav.line(eye, safe), "{detail} exposed");
            assert!(
                plan.walls.iter().any(|w| {
                    let d = if w.side {
                        vec3(0.32, GALLERY - SLAB, w.length)
                    } else {
                        vec3(w.length, GALLERY - SLAB, 0.32)
                    };
                    crate::navigation::Solid::new(xz(w.at, w.floor + d.y * 0.5), d)
                        .crosses(eye, safe)
                }) || plan
                    .decks
                    .iter()
                    .any(
                        |&(p, d)| crate::navigation::Solid::new(p - Vec3::Y * d.y * 0.5, d)
                            .crosses(eye, safe)
                    ),
                "{detail} no architectural occlusion"
            );
            let front = world.mark_3d() + Vec3::Z * 1.35;
            assert!(
                g.nav.floor_clear(front.xz(), front.y),
                "{detail} blocked safe front"
            );
            assert_eq!(
                g.nav.path_3d(entry, front).is_none(),
                plan.wall_panel_pos.is_some(),
                "{detail}"
            );
            for lead in &plan.leads {
                assert!(!lead.note.contains("{who}"));
            }
            if goal.y > 0. {
                g.camera.p = front.xz();
                assert!(!g.sees_vault(world, 4.2));
                assert!(!g.maybe_breach_safe(&[safe.xz()], true, &mut Default::default()));
                assert!(g.has_sealed_safe());
                g.camera.p = entry.xz();
            }
            // Walk the actual route from the threshold onto each landing.
            // Remove moving actors only, leaving all furnishings and rails.
            g.set.present.fill(false);
            for y in plan.floors().skip(1) {
                let stair = plan.stairs.iter().find(|s| s.top.y == y).unwrap();
                let end = stair.top + xz((stair.top - stair.bottom).xz().normalize(), 0.) * 0.75;
                let start = xz(g.camera.p, g.feet);
                let path = g
                    .nav
                    .path_3d(start, end)
                    .unwrap_or_else(|| panic!("{detail} no climb {start:?} -> {end:?}"));
                for &p in path.iter().rev() {
                    g.walk(p - g.camera.p);
                    assert!(
                        g.camera.p.distance(p) < 0.03,
                        "{detail} snagged {:?} -> {p:?} path {path:?}",
                        xz(g.camera.p, g.feet)
                    );
                }
                assert!((g.feet - y).abs() < 0.01, "{detail} feet {}", g.feet);
            }
        }
        assert_eq!(floors.len(), 3);
        assert_eq!(kinds.len(), 3);
        assert!(vaults.len() >= 60);
        assert!(junctions.len() >= 4);
    }
}

#[test]
fn discovery_needs_sight_and_breaching_needs_a_local_edit_or_a_real_passage() {
    let mut g = game(0, 0);
    assert_eq!(g.vault_approach(), None);
    for owner in 0..8 {
        descend(&mut g, owner);
        let world = g.set.memory.unwrap();
        let p = world.mark();
        assert!(!g.safe_discovered);
        assert_eq!(g.safe_position(), None);
        assert!(g.goal().contains("hidden vault"));
        assert!(
            !g.nav
                .line(xz(g.camera.p, 1.62), world.mark_3d() + Vec3::Y * 1.36),
            "{} exposed",
            world.room.host
        );
        assert!(g.quick_effect("crack the safe").is_none());
        g.rule("w.gravity=.45", 0).unwrap();
        assert!(!g.safe_discovered && g.has_sealed_safe());
        if let Some(plan) = &world.layout {
            for lead in &plan.leads {
                stand(&mut g, lead.floor);
                g.camera.p = lead.at + Vec2::Y * 1.1;
                g.camera.yaw = 0.;
                g.camera.pitch = -0.38;
                assert!(g.nav.player(g.camera.p, lead.floor));
                assert_eq!(g.fixture().unwrap().0, lead.id);
                assert!(g.use_fixture());
                assert!(g.notes.contains(&lead.note));
                assert!(g.has_sealed_safe() && !g.remembered());
            }
        }
        let approach = g.vault_approach().unwrap();
        g.camera.p = approach;
        stand(&mut g, world.place_floor("memory"));
        g.camera.yaw = bearing(approach - p);
        g.camera.pitch = -0.3;
        g.advance(0.05);
        if let Some(panel) = world.panel() {
            assert!(!g.safe_discovered);
            g.rule(
                &format!(
                    "fracture({{x:{},y:{},z:{}}},0.21)",
                    panel.x,
                    world.place_floor("seam") + 1.3,
                    panel.y
                ),
                1,
            )
            .unwrap();
            assert!(g.has_sealed_safe());
            assert!(g.use_fixture());
            assert!(g.vault_passage_open(world), "{}", g.speech);
            assert!(g.safe_opened && g.safe_discovered);
        } else {
            assert!(
                g.safe_discovered && g.has_sealed_safe(),
                "{}",
                world.room.host
            );
            assert_eq!(g.safe_position(), Some(p));
            assert!(g.goal().contains("crack"));
        }
        collect(&mut g);
        assert!(g.remembered());
        g.wake().unwrap();
        assert!(!g.safe_discovered);
    }
}

#[test]
fn a_dreamer_can_give_away_the_vault_without_cracking_it() {
    let mut g = game(0, 0);
    descend(&mut g, 1);
    let approach = g.vault_approach().unwrap();
    assert!(g.go_3d(
        1,
        g.vault_approach_3d().unwrap(),
        "Checking the gallery",
        3.
    ));
    g.reveal_vault("Julian checks the passage.");
    assert!(g.safe_discovered && g.has_sealed_safe());
    assert!(!g.goal().contains("Search"));
    assert_eq!(g.safe_position(), None);
    g.rule("timeScale(.5)", 1).unwrap();
    assert!(g.has_sealed_safe());
    g.wake().unwrap();
    descend(&mut g, 1);
    assert_eq!(g.vault_approach(), Some(approach));
    assert!(g.safe_discovered && g.has_sealed_safe());
    collect(&mut g);
}

#[test]
fn upstairs_safe_and_lead_require_their_own_storey_even_with_an_open_panel() {
    let mut world = World::build(
        RECIPES.iter().find(|r| r.mark.is_none()).unwrap().clone(),
        613998,
        VaultState::Hidden,
    );
    let p = world.mark();
    let plan = world.layout.as_mut().unwrap();
    plan.vault_floor = 3.85;
    plan.leads[0].floor = 3.85;
    let lead = plan.leads[0].at;
    plan.wall_panel_pos = Some(p + Vec2::Y * 2.);
    plan.vault_approach = p + Vec2::Y * 3.;
    let world = Box::leak(Box::new(world));
    let mut g = game(0, 0);
    g.set = world.stage();
    g.set.present.fill(false);
    let mut h = crate::hotel::Hotel::default();
    h.bounds = Some(dream_layout::BOUNDS);
    h.deck(p.x, 3.85, p.y + 1., 6., 0.25, 5.);
    h.deck(lead.x, 3.85, lead.y, 4., 0.25, 4.);
    h.staircase(xz(p + Vec2::Y * 9.5, 0.), xz(p + Vec2::Y * 3.5, 3.85), 1.6);
    g.world.stands.clear();
    g.nav = g.world.routes(&h).unwrap();
    g.camera.yaw = 0.;
    g.camera.p = lead + Vec2::Y;
    assert!(g.fixture().is_none());
    g.camera.p = p;
    assert!(g.vault_passage_open(world));
    assert_eq!(g.safe_position_3d(), None);
    assert!(!g.maybe_breach_safe(&[p], true, &mut Default::default()));
    g.camera.p = p + Vec2::Y;
    g.spot_vault();
    assert!(!g.safe_discovered && !g.safe_opened && g.fixture().is_none());
    g.camera.p = p + Vec2::Y * 10.5;
    assert!(g.walk(-Vec2::Y * 9.5) > 9.49);
    assert!((g.feet - 3.85).abs() < 0.001);
    g.camera.eye = g.feet + 1.63;
    let front = g.camera.p;
    g.camera.p = lead + Vec2::Y;
    assert_eq!(g.fixture().unwrap().0, "draft");
    g.camera.p = front;
    assert_eq!(g.fixture().unwrap().0, "memory");
    assert_eq!(g.vault_approach_3d(), Some(xz(p + Vec2::Y * 3., 3.85)));
    assert!(g.safe_position_3d().unwrap().distance(xz(p, 5.10)) < 1e-4);
    assert!(g.maybe_breach_safe(&[p], false, &mut Default::default()));
    assert!(g.safe_discovered && g.safe_opened);
}

#[test]
fn a_rattled_host_climbs_to_the_hidden_study() {
    for (index, owner) in [(0, 3), (0, 6), (1, 5)] {
        let mut g = game(index, 0);
        assert!(g.inspect("kitchen"));
        descend(&mut g, owner);
        let at = g.vault_approach_3d().unwrap();
        assert!(at.y > 3.7);
        assert_eq!(g.people[owner].floor, 0.);
        face_guest(&mut g, owner).unwrap();
        g.local_reply(owner, "The kitchen ledger contradicts that.");
        assert_eq!(g.mind.cast[owner].stage, crate::mind::RevealStage::Rattled);
        assert!(g.dialogue.check.is_some());
        g.camera.p = glam::vec2(0., 17.);
        for _ in 0..48 * 60 {
            g.tick();
            let host = &g.people[owner];
            if xz(host.pos, host.floor).distance(at) < 1.1 {
                break;
            }
        }
        let host = &g.people[owner];
        assert!(
            xz(host.pos, host.floor).distance(at) < 1.1,
            "{} at {:?}, target {:?}, route {:?}",
            NAMES[owner],
            xz(host.pos, host.floor),
            at,
            host.route
        );
    }
}

#[test]
fn the_player_can_walk_through_a_breached_loft_panel() -> Result<()> {
    let mut g = game(0, 0);
    descend(&mut g, 7);
    assert_eq!(g.safe_floor(), LOFT);
    crate::playtest::face_fixture(&mut g, "seam")?;
    assert_eq!(g.feet, LOFT);
    assert!(g.use_fixture());
    assert!(g.safe_opened, "{}", g.speech);
    crate::playtest::face_fixture(&mut g, "memory")?;
    assert!(g.use_fixture() && g.remembered());
    Ok(())
}
