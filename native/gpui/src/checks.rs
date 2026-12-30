//! Cross-system regression checks. These run on the actual native libraries.
use crate::{
    data::*,
    events::Phase,
    game::{Channel, Game, Mode},
    wardrobe::Wardrobe,
};
use glam::{Vec2, vec2};

const SEED: u32 = 1737324;
fn scene(seed: u32) -> Game {
    let mut g = Game::new(seed).unwrap();
    g.start();
    g
}
fn advance(g: &mut Game, seconds: f32) {
    for _ in 0..(60. * seconds).round() as usize {
        g.tick();
    }
}
fn edit(g: &mut Game, s: &str) {
    g.rule(s, 0)
        .unwrap_or_else(|e| panic!("{} at {}: {e}", s, g.time()));
}
fn phase(g: &Game) -> Phase {
    g.director.current.as_ref().unwrap().phase
}

#[test]
fn intro_controls_clock_and_ending() {
    let mut g = Game::new(SEED).unwrap();
    assert_eq!(g.focus(), Some(0));
    g.camera.pitch = 1.1;
    assert_eq!(g.focus(), None);
    g.camera.pitch = -0.06;
    g.advance(0.5);
    assert_eq!(g.r.ticks, 0);
    g.start();
    g.input.forward = 1.;
    g.advance(1.0);
    assert!(g.can_talk(0));
    assert_eq!(g.focus(), Some(0));
    g.walk(vec2(0., -3.));
    assert!(g.camera.p.distance(g.people[0].pos) >= 0.949);
    g.mode(Mode::Chat(Channel::Guest(0)));
    g.advance(0.25);
    let at = g.r.ticks;
    assert!((36..=38).contains(&at));
    g.mode(Mode::Notes(None));
    g.advance(5.);
    assert_eq!(g.r.ticks, at);
    let correct = g.dream.answer;
    g.answer(if correct == 2 { 3 } else { 2 });
    assert_eq!(g.r.tension, 35);
    g.answer(correct);
    assert_eq!(g.r.outcome, 0);
    advance(&mut g, 12.1);
    g.answer(correct);
    assert_eq!(g.r.outcome, 1);
    assert!(g.ending().contains(NAMES[correct]));
}
#[test]
fn immediate_duet_directions_and_palms() {
    let mut g = scene(SEED);
    edit(&mut g, "postpone('toast',12)");
    assert_eq!(g.director.pending[0].at, 72.);
    edit(&mut g, "cancel('toast')");
    assert_eq!(g.director.pending[0].id, "portrait");
    g.quick_effect("Start the first dance!").unwrap().unwrap();
    assert_eq!(phase(&g), Phase::Assembling);
    assert_ne!(g.people[0].gesture, Gesture::Duet);
    advance(&mut g, 9.);
    assert_eq!(phase(&g), Phase::Live);
    assert_eq!(g.people[0].gesture, Gesture::Duet);
    assert!(g.mood.balcony);
    let rack = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
    let mut gap = 0_f32;
    for _ in 0..360 {
        g.tick();
        let [a, b] = [0, 1].map(|i| rack.sample(i, &g.people[i], g.time(), g.director.pose()));
        for k in 0..2 {
            gap = gap.max(a.palms[k].distance(b.palms[1 - k]));
        }
    }
    println!("Live duet maximum hand gap {:.3} mm", gap * 1000.);
    assert!(gap < 0.001, "hand gap {:.3} mm", gap * 1000.);
    assert!(!g.decide(4, "invite", "Mira", "Taking a walk", false));
    assert!(!g.decide(0, "visit", "garage", "Leaving", false));
    edit(&mut g, "gather('Mira','garden')");
    assert_eq!(phase(&g), Phase::Waiting);
    assert_ne!(g.people[0].gesture, Gesture::Duet);
    advance(&mut g, 6.);
    assert!(g.people[0].pos.y < -7.);
    edit(&mut g, "cancel('dance')");
    assert!(g.director.current.is_none());
}
#[test]
fn interrupted_reception_and_witnessed_key() {
    let mut g = scene(SEED);
    advance(&mut g, 179.);
    edit(&mut g, "ignite(1,2)");
    advance(&mut g, 2.);
    assert_eq!(phase(&g), Phase::Waiting);
    edit(&mut g, "extinguish()");
    advance(&mut g, 24.);
    assert_eq!(
        g.status(),
        "First dance",
        "at {}, {}",
        g.time(),
        g.director.summary()
    );
    assert!(g.people[0].pos.distance(g.people[1].pos) < 1.1);
    assert!(!g.opened.contains("observed"));
    advance(&mut g, 6.); // continue watching the duet before following the key
    g.camera.p = vec2(-0.2, 15.6);
    g.camera.pitch = 1.35;
    advance(&mut g, 8.);
    assert!(!g.opened.contains("observed"), "Looking at the ceiling");
    g.camera.pitch = -0.12;
    advance(&mut g, 2.);
    assert!(
        g.opened.contains("observed"),
        "{:?} {} {}",
        g.people[g.dream.answer].pos,
        g.people[g.dream.answer].activity,
        g.director.summary()
    );
    edit(&mut g, "ignite(0,1)");
    assert_eq!(phase(&g), Phase::Waiting);
    assert_ne!(g.people[1].gesture, Gesture::Duet);
    assert!(g.people[0].activity.contains("Escaping"));
}
#[test]
fn group_photo_needs_light() {
    let mut g = scene(SEED);
    edit(&mut g, "stage('toast')");
    advance(&mut g, 10.);
    assert_eq!(g.people[1].gesture, Gesture::Toast);
    edit(&mut g, "stage('portrait')");
    advance(&mut g, 10.);
    assert_eq!(g.people[2].gesture, Gesture::Camera);
    edit(&mut g, "w.dark=true");
    advance(&mut g, 1.);
    assert_eq!(phase(&g), Phase::Waiting);
    edit(&mut g, "w.dark=false");
    advance(&mut g, 3.);
    assert_eq!(phase(&g), Phase::Live);
    drop(g);
    let mut g = scene(SEED + 1);
    advance(&mut g, 37.);
    assert_eq!(g.r.deadline, 270 * 30);
    assert_eq!(phase(&g), Phase::Live);
    assert_eq!(
        g.director.current.as_ref().unwrap().cue.location(),
        "garden"
    );
}
#[test]
fn pursuit_and_game_over() {
    let mut g = scene(SEED);
    g.blood(75);
    assert_eq!(g.people.iter().filter(|a| a.hunter.is_some()).count(), 3);
    advance(&mut g, 0.42);
    assert_eq!(g.hits, 0);
    g.blood(25);
    assert_eq!(g.people.iter().filter(|a| a.hunter.is_some()).count(), 7);
    advance(&mut g, 16.);
    assert_eq!(g.r.outcome, 2);
    assert_eq!(g.hits, 3);
}
#[test]
fn seeing_through_a_hole_is_different_from_walking_through_it() {
    let mut g = scene(SEED);
    let eye = |z| glam::vec3(0., 1.54, z);
    let at = vec2(0., 9.);
    let approach = vec2(0., 7.5);
    let beyond = vec2(0., 10.3);
    assert!(!g.nav.line(eye(8.), eye(10.)));
    g.quick_effect("make a peephole in the garage wall")
        .unwrap()
        .unwrap();
    assert!(g.nav.line(eye(8.), eye(10.)));
    assert!(!g.nav.player(at, 0.) && !g.nav.clear(at));
    assert!(g.nav.route(approach, beyond).unwrap().len() > 1);
    g.camera.p = approach;
    g.walk(beyond - approach);
    assert!(g.camera.p.y < 8.6);
    // Neither additional opening is full height. Their union is.
    edit(&mut g, "carve(0,0.43,0.72); carve(0,1.34,0.74)");
    assert!(g.nav.player(at, 0.) && g.nav.clear(at));
    assert_eq!(g.nav.route(approach, beyond).unwrap().len(), 1);
    g.walk(at - g.camera.p);
    assert!(g.camera.p.distance(at) < 0.002);
    assert!(g.rule("restoreWall()", 0).is_err());
    assert_eq!(g.mood.cuts.len(), 3);
    g.walk(beyond - at);
    edit(&mut g, "restoreWall()");
    assert!(g.mood.cuts.is_empty());
    assert!(!g.nav.line(eye(8.), eye(10.)));
}

#[test]
fn body_blocking_and_low_gravity() {
    let mut g = scene(SEED);
    g.walk(vec2(0., 4.));
    assert!(g.camera.p.y < 9.);
    let prev = g.mood.clone();
    assert!(g.rule("create('wall',0,8.62); w.dark=true", 0).is_err());
    assert_eq!(g.mood, prev);
    edit(&mut g, "carve()");
    g.walk(vec2(0., 0.5));
    assert!((g.camera.p.y - 9.).abs() < 0.35);
    assert!(g.rule("restoreWall()", 0).is_err());
    g.walk(vec2(0., 2.));
    assert!(g.camera.p.y > 10.);
    edit(&mut g, "restoreWall()");
    g.quick_effect("Set gravity to 20%").unwrap().unwrap();
    g.jump();
    advance(&mut g, 1.);
    assert!(g.feet > 2.4);
    advance(&mut g, 3.);
    assert_eq!(g.feet, 0.);
    g.quick_effect("no gravity").unwrap().unwrap();
    g.jump();
    advance(&mut g, 3.);
    assert_eq!(g.feet, 0.);
    g.camera.p = Vec2::ZERO;
    g.look(40., 10.);
    assert!(g.camera.yaw < 0.);
}
#[test]
fn evidence_on_every_route() {
    for seed in SEED..SEED + 3 {
        let mut g = scene(seed);
        assert_eq!(g.dream.mission().clues.len(), g.hotel.traces.len());
        for trace in g.hotel.traces.clone() {
            let p = vec2(trace.point.x, trace.point.z);
            let offset = match trace.room {
                "garage" => vec2(-1.1, -1.3),
                "suites" => vec2(-1.6, 0.),
                _ => vec2(0., 1.55),
            };
            face(&mut g, p, offset);
            g.camera.pitch = -0.53;
            g.tick();
            assert!(!g.opened.contains(trace.room));
            assert_eq!(
                g.fixture().map(|t| t.0),
                Some(trace.room),
                "{} at {:?}",
                trace.room,
                p
            );
            assert!(g.use_fixture());
            assert!(g.opened.contains(trace.room));
            let before = g.notes.len();
            assert!(g.use_fixture());
            assert_eq!(g.notes.len(), before);
        }
        assert_eq!(g.notes.len(), g.dream.mission().clues.len());
    }
}
#[test]
fn both_programmes_run_in_real_time() {
    for seed in SEED..SEED + 3 {
        let mut g = scene(seed);
        let mut events = Vec::new();
        for _ in 0..g.dream.program().seconds as usize * 60 {
            g.tick();
            if let Some(r) = &g.director.current
                && r.phase == Phase::Live
                && events.last() != Some(&r.cue.id)
            {
                println!("{seed} {} {:.2}s {}", r.cue.id, g.time(), r.cue.location());
                events.push(r.cue.id.clone());
            }
        }
        assert_eq!(
            events,
            g.dream
                .program()
                .cues
                .iter()
                .map(|c| c.id.clone())
                .collect::<Vec<_>>()
        );
        assert_eq!(g.r.outcome, 3);
    }
}

#[test]
fn entrances_and_all_clue_routes_across_seeds() {
    for seed in (0..48).chain([SEED, u32::MAX]) {
        let g = scene(seed);
        assert_eq!(g.focus(), Some(0), "seed {seed}, no initial lead");
        for room in g.dream.mission().clues.keys() {
            let where_at = g
                .hotel
                .traces
                .iter()
                .find(|t| t.room == room.as_str())
                .unwrap()
                .point;
            let target = vec2(where_at.x, where_at.z);
            let goal = g.nav.nearest(target);
            assert!(
                goal.distance(target) < 1.6,
                "seed {seed}, {room} out of reach"
            );
            assert!(
                g.nav.route(g.camera.p, goal).is_some(),
                "seed {seed}, {room} disconnected"
            );
            assert!(
                g.nav.line(xz(goal, 1.45), xz(target, 1.25)),
                "seed {seed}, {room} sightline blocked"
            );
        }
    }
}

#[test]
fn all_architect_props_have_a_representation() {
    use crate::{dragon::Section, geometry::Shape, hotel::Hotel};
    let d = Dream::new(SEED);
    let mut w = Mood::new(&d);
    for (i, asset) in ASSETS.iter().enumerate() {
        w.props.push(Prop::new(
            asset,
            (i % 7) as f32 * 4. - 12.,
            (i / 7) as f32 * 4. - 4.,
        ));
    }
    let h = Hotel::new(&d, &w);
    assert!(h.loose.iter().any(|p| p.asset == "case"));
    assert!(h.loose.iter().any(|p| p.asset == "gift"));
    assert_eq!(h.dragons.len(), 1);
    assert!(!h.stands.is_empty());
    for &kind in &[
        "chair",
        "camera",
        "rangefinder",
        "bench",
        "door",
        "tree",
        "table",
        "car",
        "fountain",
        "waterfall",
        "rug",
    ] {
        assert!(
            h.room
                .opaque
                .keys()
                .chain(h.room.alpha.keys())
                .any(|shape| matches!(shape,Shape::Recipe(used,..) if *used==kind)),
            "missing {kind}"
        );
    }
    for part in [
        Section::Head,
        Section::Jaw,
        Section::Body,
        Section::Tail,
        Section::Wing,
    ] {
        let m = crate::geometry::Mesh::make(Shape::Dragon(part), &Default::default());
        assert!(
            !m.indices.is_empty() && m.indices.iter().all(|&i| (i as usize) < m.vertices.len())
        );
        assert!(
            m.vertices
                .iter()
                .all(|v| v.position.iter().chain(&v.normal).all(|n| n.is_finite()))
        );
    }
}

#[test]
fn craft_rejects_disconnected_parts_then_projects_undo_and_collision() {
    use crate::geometry::{Mesh, Shape};
    let mut g = scene(SEED);
    let p = vec2(1., -3.);
    assert!(g.nav.clear(p));
    let before = g.hotel.revision;
    assert!(
        g.rule("craft('scope',1,-3,[box('wood',[0,1,0],[1,1,1])])", 1)
            .is_err()
    );
    assert_eq!(g.hotel.revision, before);
    let result = g.rule(r#"const a = [0,1.3,0];
        craft('brass telescope',1,-3,[
            tripod('wood',a,.47),
            spindle(a,[.55,2.65,.25],[['brass',0,.12,.1],['wood',.12,.82,.075],['brass',.82,.94,.11],['glass#143D81',.94,1,.09]])])"#, 1).unwrap();
    assert!(result.contains("brass telescope"));
    assert!(g.world_brief().contains("brass telescope"));
    assert!(!g.world_brief().contains("profile"));
    assert!(!g.nav.clear(p));
    for alpha in [false, true] {
        let part = Mesh::make(Shape::Craft(0, alpha), &g.hotel.room);
        assert!(!part.indices.is_empty());
    }
    edit(&mut g, "removeProp('brass telescope',1,-3)");
    assert!(g.nav.clear(p));
    edit(&mut g, "undoRemoval()");
    assert!(!g.nav.clear(p));
    edit(&mut g, "clearProps()");
    assert!(g.nav.clear(p));
}

#[test]
fn frozen_jolt_world_resumes_in_flight() {
    let hotel = crate::native::Physics::new();
    let id = hotel.cuboid(glam::vec3(4., 2., -1.), glam::Vec3::splat(0.2), true);
    for _ in 0..12 {
        hotel.step(1. / 60., Vec2::ZERO, 0.);
    }
    let y = hotel.pose(id).w_axis.y;
    assert!(y > 1.65 && y < 1.92);
    let platform = hotel.layer(1);
    platform.gravity(0.);
    let near = platform.cuboid(glam::vec3(4., 5., -1.), glam::Vec3::splat(0.2), true);
    for _ in 0..120 {
        platform.step(1. / 60., Vec2::ZERO, 0.);
    }
    assert_eq!(platform.pose(near).w_axis.y, 5.);
    assert_eq!(hotel.pose(id).w_axis.y, y);
    hotel.step(1. / 60., Vec2::ZERO, 0.);
    assert!(hotel.pose(id).w_axis.y < y - 0.023);
    assert_eq!(platform.pose(near).w_axis.y, 5.);
}

fn face(g: &mut Game, point: Vec2, offset: Vec2) {
    g.camera.p = point + offset;
    g.camera.yaw = bearing(offset);
    g.camera.pitch = -0.36;
}
fn descend(g: &mut Game, i: usize) {
    face(g, g.people[i].pos, vec2(0., 1.96));
    assert_eq!(g.focus(), Some(i));
    assert!(g.can_talk(i));
    g.enter_dream().unwrap();
}
fn use_at(g: &mut Game, id: &str, offset: Vec2) {
    let p = g.location(id).unwrap();
    face(g, p, offset);
    assert!(g.nav.player(g.camera.p, 0.), "{id} at {:?}", g.camera.p);
    assert!(
        g.fixture().is_some_and(|(k, _)| k == id),
        "{id} at {:?} instead {:?}",
        g.camera.p,
        g.fixture()
    );
    assert!(g.use_fixture());
}
#[test]
fn the_whole_album_in_three_directions() {
    use dream_layers::{Depth, Method};
    for (id, method) in [
        ("camera", Method::Timer),
        ("bell", Method::StandIn),
        ("window", Method::Reflection),
    ] {
        let mut g = scene(SEED);
        g.enable_frame();
        assert!(g.enter_dream().is_err());
        descend(&mut g, 0);
        let v = g.visit();
        edit(&mut g, "w.gravity=0.2");
        advance(&mut g, 1.);
        let left = g.contract().unwrap().platform_seconds();
        descend(&mut g, 2);
        assert_eq!(g.set.depth, Depth::Archive);
        assert_eq!(g.mood.gravity, 1.);
        advance(&mut g, 2.);
        use_at(&mut g, "lamp", vec2(1.45, 0.));
        use_at(&mut g, "negative", vec2(0., 1.36));
        assert!(g.contract().unwrap().memory().is_some());
        g.wake().unwrap();
        assert_eq!(g.set.depth, Depth::Platform);
        assert_ne!(v, g.visit());
        assert_eq!(g.mood.gravity, 0.2);
        assert_eq!(g.contract().unwrap().platform_seconds(), left);
        use_at(
            &mut g,
            id,
            match id {
                "camera" => vec2(1.46, 0.),
                "bell" => vec2(1.22, 0.),
                _ => vec2(-1.43, 0.),
            },
        );
        g.camera.p = vec2(-3.77, 7.9);
        advance(&mut g, 24.);
        assert_eq!(
            g.contract().unwrap().idea(),
            Some(method),
            "{id}, {:?} {:?} {:?}, {}",
            g.people[0].pos,
            g.people[2].pos,
            g.people[7].pos,
            g.speech
        );
        g.wake().unwrap();
        assert_eq!(g.time(), 0.);
        assert_eq!(g.mood.gravity, 1.);
        let mut held = 0;
        for _ in 0..1800 {
            g.tick();
            if g.r.outcome != 0 {
                break;
            }
            if g.people[0].lean.abs() > 0.12 {
                for i in [0, 2] {
                    assert_eq!(
                        g.people[i].gesture,
                        Gesture::Pose,
                        "lost handclasp on step {}",
                        g.step_no
                    );
                }
                assert!(g.people[0].clasp.distance(g.people[2].clasp) < 0.04);
                held += 1;
            }
        }
        assert!(held > 54, "No sustained clasp");
        assert_eq!(
            g.r.outcome, 1,
            "{id} {:?} {:?} {}",
            g.people[0].pos, g.people[2].pos, g.speech
        );
    }
}

#[test]
fn revisiting_the_hotel_does_not_softlock_the_final_photo() {
    let mut g = scene(SEED);
    g.enable_frame();
    descend(&mut g, 0);

    let old = g.contract().unwrap().platform_seconds().unwrap();
    assert!(g.quick_effect("Is the train delayed?").is_none());
    assert!(g.quick_effect("Do not release the train").is_none());
    g.quick_effect("Delay the train by one minute and thirty seconds")
        .unwrap()
        .unwrap();
    assert_eq!(g.contract().unwrap().platform_seconds(), Some(old + 90));
    descend(&mut g, 2);
    face(&mut g, vec2(0.82, 2.17), vec2(0., 1.82));
    assert!(g.can_talk(2));
    assert!(!g.decide(2, "confide", "Nico", "Speaking to the printer", true));
    assert!(!g.decide(2, "confide", "player", "A private decision", false));
    assert!(g.contract().unwrap().memory().is_none());
    assert!(g.decide(2, "confide", "player", "Sharing a photograph", true));
    g.wake().unwrap();
    let porter = g.people[7].pos;
    face(&mut g, porter, vec2(1.24, 0.));
    assert!(!g.decide(0, "photograph", "camera", "Watching", true));
    assert!(g.decide(7, "photograph", "camera", "Taking a picture", true));
    advance(&mut g, 18.);
    assert_eq!(
        g.contract().unwrap().idea(),
        Some(dream_layers::Method::StandIn)
    );
    advance(&mut g, 7.);
    assert_eq!(g.contract().unwrap().platform_seconds(), None);
    g.wake().unwrap();
    g.camera.p = vec2(0.48, -0.52);
    advance(&mut g, 45.);
    assert_eq!(
        g.r.outcome, 1,
        "{} / {:?} {:?}",
        g.speech, g.people[0].pos, g.people[2].pos
    );
}

#[test]
fn stop_means_stop_and_hunters_can_lose_sight() {
    let mut g = scene(SEED);
    assert!(g.decide(7, "follow", "player", "Following", true));
    assert!(g.people[7].follow.is_some());
    assert!(g.decide(7, "stay", "here", "Waiting", true));
    assert!(g.people[7].follow.is_none() && g.people[7].route.is_empty());
    g.blood(80);
    advance(&mut g, 0.3);
    assert!(g.hunted());
    g.camera.p = g.nav.nearest(vec2(-19., 10.));
    advance(&mut g, 5.6);
    assert!(!g.hunted());
    assert_eq!(g.r.tension, 48);
    g.blood(27);
    assert!(g.hunted());
}

#[test]
#[ignore = "long full-cast simulation, set VOWS_STRESS_SEEDS for more runs"]
fn varied_full_receptions() {
    let n = std::env::var("VOWS_STRESS_SEEDS")
        .ok()
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(24);
    let mut failures = vec![];
    let trace = std::env::var("VOWS_TRACE_SEED")
        .ok()
        .map(|s| s.parse::<u32>().unwrap());
    for run in 0..n {
        let seed = trace.unwrap_or(SEED) + run * 733;
        let mut g = scene(seed);
        let schedule = g.dream.program();
        let opportunity = g.dream.mission().opportunity.as_ref().unwrap();
        let mut shows = vec![];
        let mut seen = 0;
        let mut gap = f32::MAX;
        let mut last = String::new();
        let mut maximum = 0.;
        for tick in 0..(schedule.seconds * 60) {
            g.tick();
            if tick % 6 != 0 {
                continue;
            }
            if trace.is_some() && tick % 180 == 0 {
                let state = (0..8)
                    .filter_map(|i| {
                        let a = &g.people[i];
                        let goal = g.director.mark(i);
                        if i > 2 && i != g.dream.answer && !goal.is_some_and(|v| v.required) {
                            return None;
                        }
                        let q = a.route.last().copied().unwrap_or(a.pos);
                        let near = g
                            .people
                            .iter()
                            .enumerate()
                            .filter(|(j, b)| *j != i && b.pos.distance(a.pos) < 0.78)
                            .map(|(j, _)| j)
                            .collect::<Vec<_>>();
                        Some(format!(
                            "{i}: {:.2},{:.2}{} to {:.2},{:.2} #{} {:?}",
                            a.pos.x,
                            a.pos.y,
                            if goal.is_some() { "*" } else { "" },
                            q.x,
                            q.y,
                            a.route.len(),
                            near
                        ))
                    })
                    .collect::<Vec<_>>()
                    .join(" | ");
                println!("{:3} {} {state}", tick / 60, g.director.status());
            }
            for (i, p) in g.people.iter().enumerate() {
                for other in &g.people[..i] {
                    gap = gap.min(p.pos.distance(other.pos));
                }
                assert!(
                    g.nav.player(p.pos, 0.),
                    "seed {seed} guest {i} at {tick} doing {} inside solid at {:?} route {:?} obstacles {:?}",
                    p.activity,
                    p.pos,
                    p.route,
                    g.nav
                        .solids
                        .iter()
                        .filter(|s| s.hits(p.pos, 0., 0.22))
                        .collect::<Vec<_>>()
                );
            }
            if let Some(r) = &g.director.current
                && r.phase == Phase::Live
            {
                if shows.last() != Some(&r.cue.id) {
                    shows.push(r.cue.id.clone());
                }
                let a = &g.people[g.dream.answer];
                if r.cue.id == opportunity.during {
                    let d = a.pos.distance(place(&opportunity.place).unwrap());
                    last = format!(
                        "{} {} @ {:.1},{:.1} {d:.1}m to go",
                        g.dream.answer, a.activity, a.pos.x, a.pos.y
                    );
                    if d < 1.6 && a.gesture == opportunity.action {
                        seen += 1;
                    }
                    if a.activity == "Stepping away" {
                        maximum = f32::max(maximum, r.clock);
                    }
                }
            }
        }
        if seen < 15 || shows.len() != schedule.cues.len() || gap < 0.547 {
            failures.push(seed);
            println!(
                "MISS {seed} {:?}, {seen} sightings, gap {gap:.3}, {last}",
                shows
            );
        } else {
            println!(
                "PASS {seed} gap {gap:.3}, errand {maximum:.1}s, visible {:.1}s",
                seen as f32 * 0.1
            );
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {n} failed {failures:?}",
        failures.len()
    );
}

#[test]
fn local_changes_have_local_witnesses() {
    let mut g = scene(SEED);
    g.automatic = true;
    let target = vec2(-0.7, 12.35);
    assert!(g.sees(7, target, 0.29));
    assert!(!g.sees(0, target, 0.29));
    edit(&mut g, "create('gift',-0.7,12.35)");
    assert!(
        g.people[7]
            .observation
            .as_ref()
            .is_some_and(|s| s.contains("gift"))
    );
    assert!(g.requests.contains(&7));
    assert!(g.people[0].observation.is_none());
    assert!(
        !g.prompt_for(Channel::Guest(0), "Hi", false)
            .contains("gift")
    );
    assert!(g.people[7].notice.glance.is_some());
    edit(&mut g, "create('lantern',-0.8,14.7);w.gravity=0.2");
    let mira = g.prompt_for(Channel::Guest(0), "What just happened?", false);
    assert!(
        mira.contains("Gravity") && !mira.contains("lantern"),
        "{mira}"
    );
    let omar = g.prompt_for(Channel::Guest(7), "Did you see that?", false);
    assert!(
        omar.contains("Gravity") && omar.contains("lantern"),
        "{omar}"
    );
    assert_eq!(g.people[0].anxiety, 0);
    assert_eq!(g.requests.iter().filter(|i| **i == 7).count(), 1);
    let events = g.requests.clone();
    let old = g.people[0].observation.clone();
    assert!(g.rule("create('wall',0,3.3)", 4).is_err());
    assert_eq!(g.requests, events);
    assert_eq!(g.people[0].observation, old);
    assert_eq!(g.r.tension, 0);
}

#[test]
fn evacuation_distributes_real_walks() {
    let mut g = scene(SEED);
    edit(&mut g, "ignite(1,2)");
    let mut exits = std::collections::BTreeSet::new();
    for (i, a) in g.people.iter().enumerate() {
        assert!(
            a.activity.starts_with("Escaping"),
            "guest {i} at {:?} clear {}, nearest {:?}, reach {:?}: {}",
            a.pos,
            g.nav.clear(a.pos),
            g.nav.nearest(a.pos),
            g.nav.route(a.pos, Vec2::ZERO),
            a.activity
        );
        let q = *a.route.first().unwrap_or(&a.pos);
        assert!(g.nav.clear(q));
        for p in &g.people[..i] {
            assert!(q.distance(*p.route.first().unwrap_or(&p.pos)) > 0.93);
        }
        exits.insert(a.activity.clone());
    }
    assert!(exits.len() >= 3, "{exits:?}");
    advance(&mut g, 12.);
    let outside = g
        .people
        .iter()
        .filter(|a| a.pos.x.abs() > 10. || a.pos.y.abs() > 8.)
        .count();
    println!(
        "{outside} out of {} guests outside by 12s, via {exits:?}",
        g.people.len()
    );
    assert!(outside >= 30);
    edit(&mut g, "extinguish()");
    assert!(!g.mood.fire);
    assert!(g.people.iter().all(|a| !a.activity.starts_with("Escaping")));
}

#[test]
fn local_danger_interrupts_the_party_and_leaves_the_room_to_escape() {
    let mut g = scene(SEED);
    let site = vec2(0., 1.5);
    let from = g.people[0].pos;
    g.rule("create('dragon',0,1.5)", 0).unwrap();
    assert!(g.people[0].notice.startled(0.0).is_some());
    let witnesses = g.people.iter().filter(|a| a.notice.shock.is_some()).count();
    assert!((6..g.people.len()).contains(&witnesses));
    let projected = g
        .people
        .iter()
        .filter(|a| a.notice.shock.is_some() && !a.route.is_empty())
        .count();
    assert!(projected >= 3, "{projected} retreats");
    advance(&mut g, 1.4);
    assert!(g.people[0].pos.distance(site) > from.distance(site) + 0.32);
    assert!(g.people[0].look_at.y > 2.5);
    let flight = g.hotel.dragons[0];
    let pose = |d: crate::dragon::Flight| {
        let mut b = crate::geometry::Batch::default();
        let mut lights = vec![];
        d.draw(&mut b, &mut lights, 1.);
        lights[35].pos
    };
    g.camera.p = vec2(3., 2.);
    g.rule("w.gravity=0.66", 0).unwrap();
    assert_eq!(pose(flight), pose(g.hotel.dragons[0]));
    advance(&mut g, 6.);
    assert!(g.people[0].notice.startled(g.time()).is_none());
}

#[test]
fn familiar_combinations_use_one_validated_change_or_no_changes() {
    let mut g = scene(SEED);
    g.enable_frame();
    descend(&mut g, 0);

    assert_eq!(g.contract().unwrap().platform_seconds(), Some(210));
    let before = g.mood.clone();
    for s in [
        "Delay the train and conjure a violet storm",
        "Delay the train and don't change gravity",
        "Make it snow and freeze the tracks",
        "Set gravity to 20% and restore gravity",
        "Hold the train and release the train",
        "Is the train delayed?",
    ] {
        assert!(g.quick_effect(s).is_none(), "{s}");
    }
    assert_eq!(g.mood, before);
    assert_eq!(g.contract().unwrap().platform_seconds(), Some(210));
    g.quick_effect("Delay the train by 90 seconds and make gravity 20 percent of normal.")
        .unwrap()
        .unwrap();
    assert_eq!(g.contract().unwrap().platform_seconds(), Some(300));
    assert!((g.mood.gravity - 0.2).abs() < 0.001);
    g.quick_effect(
        "Reset gravity, delay the train by one minute and thirty seconds and make it snow",
    )
    .unwrap()
    .unwrap();
    assert_eq!(g.contract().unwrap().platform_seconds(), Some(390));
    assert!(g.mood.gravity == 1. && g.mood.snow > 0.);
}

#[test]
fn house_props_and_performer_share_a_stage() {
    use dream_scenery::piano::STAND_Z;
    let mut g = scene(SEED);
    let piano = g
        .mood
        .props
        .iter()
        .find(|p| p.asset == "piano")
        .unwrap()
        .clone();
    let spot = piano.at() + Vec2::Y * STAND_Z;
    assert!(g.nav.clear(spot));
    assert!(!g.nav.player(piano.at(), 0.));
    assert!(g.nav.approach(spot, Vec2::ZERO).is_some());
    advance(&mut g, 1.);
    assert_eq!(g.people[3].gesture, Gesture::Piano);
    assert_eq!(g.people[3].pos, spot);
    assert_eq!(g.people[3].seated, 1.);
    edit(&mut g, "removeProp('piano',-3,-6)");
    assert!(g.nav.player(piano.at(), 0.));
    advance(&mut g, 0.65);
    assert_eq!(g.people[3].seated, 0.);
    assert_ne!(g.people[3].gesture, Gesture::Piano);
    edit(&mut g, "undoRemoval(); clearProps()");
    assert!(!g.nav.player(piano.at(), 0.));
    assert!(g.mood.props.contains(&piano));
    for i in 0..g.people.len() {
        let p = g.people[i].pos;
        assert!(
            g.nav.approach(p, Vec2::ZERO).is_some(),
            "{i} starts in a pocket at {p:?}"
        );
    }
    assert!(g.go(3, Vec2::ZERO, "Taking a bow", 10.));
    advance(&mut g, 5.);
    assert!(g.people[3].pos.distance(spot) > 2.);
    assert!(g.people[3].seated < 0.01);
}

#[test]
fn freeform_stand_fits_feet_and_joins_the_head() {
    use dream_scenery::Detail;
    let w = Mood::new(&Dream::new(SEED));
    // Short, collinear braces with an omitted swivel came from a live turn.
    let rule = r##"craft("brass telescope",1,-3,[
        rod("wood",[[0,0,0],[0,0.78,0]],0.045),
        rod("wood",[[-0.42,0,0],[0,0.78,0]],0.045),
        rod("wood",[[0.42,0,0],[0,0.78,0]],0.045),
        spindle([0,1.05,0],[0.45,1.42,-0.25],[["brass",0,0.08,0.13],["brass",0.08,0.88,0.105],["brass",0.88,1,0.15],["glass#143D81",0.98,1,0.12]]),
        hoop("brass",[0.43,1.42,-0.25],0.15,0.025)])"##;
    let change = Change::parse(&w, rule).unwrap();
    let prop = change.w.props.last().unwrap();
    let design = prop.design.as_ref().unwrap();
    let a = design.generate(Detail::Near).unwrap();
    assert_eq!(a.boxes, design.generate(Detail::Far).unwrap().boxes);
    let mut legs = vec![];
    for v in a.parts.iter().flat_map(|p| &p.vertices) {
        assert!(v.position[1] >= 0.);
        if v.position[1] < 0.001 {
            let p = vec2(v.position[0], v.position[2]);
            if legs.iter().all(|&q| p.distance(q) > 0.12) {
                legs.push(p);
            }
        }
    }
    assert_eq!(legs.len(), 3);
    assert!(((legs[1] - legs[0]).perp_dot(legs[2] - legs[0])).abs() > 0.22);
    assert!(
        Change::parse(
            &w,
            r#"craft("ruin",1,1,[rod("wood",[[0,-1,0],[0,1,0]],0.1)])"#
        )
        .is_err()
    );
}

#[test]
#[ignore = "Test the whole family of hotel schedules, memories and camera positions"]
fn varied_albums() {
    use dream_layers::Method;
    let n = std::env::var("VOWS_ALBUM_SEEDS")
        .ok()
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(24);
    let begin = std::env::var("VOWS_FIRST_ALBUM")
        .ok()
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    let mut misses = vec![];
    for run in begin..begin + n {
        let mut g = scene(SEED + run * 3413);
        g.enable_frame();
        let near = |g: &mut Game, id: usize| {
            let at = g.people[id].pos;
            for r in [1.9, 1.4, 1.06] {
                for i in 0..24 {
                    let offset = heading(i as f32 * std::f32::consts::TAU / 24.) * r;
                    face(g, at, offset);
                    if g.nav.player(g.camera.p, 0.)
                        && g.focus() == Some(id)
                        && g.can_talk(id)
                        && !g.people.iter().enumerate().any(|(j, a)| {
                            g.set.present[j]
                                && a.pos.distance(g.camera.p) < crate::game::clearance(j)
                        })
                    {
                        g.enter_dream().unwrap();
                        return true;
                    }
                }
            }
            false
        };
        let start = (run * 29) % 233;
        advance(&mut g, start as f32);
        if !near(&mut g, 0) {
            advance(&mut g, 4.);
            assert!(near(&mut g, 0), "Mira not reachable, case {run}");
        }
        let held = g.contract().unwrap().platform_seconds();
        advance(&mut g, ((run * 21) % 58) as f32);
        if !near(&mut g, 2) {
            advance(&mut g, 4.);
            assert!(near(&mut g, 2), "Ada not reachable, case {run}");
        }
        advance(&mut g, ((run * 17) % 25) as f32);
        if run % 2 == 0 {
            use_at(&mut g, "lamp", vec2(1.45, 0.));
            use_at(&mut g, "negative", vec2(0., 1.36));
        } else {
            assert!(g.perceive(dream_layers::Perception::Confession { by_keeper: true }));
        }
        assert!(g.contract().unwrap().memory().is_some());
        g.wake().unwrap();
        let method = [Method::Timer, Method::StandIn, Method::Reflection][run as usize % 3];
        g.request_picture(method).unwrap();
        g.camera.p = vec2(-3.77, 7.9);
        for _ in 0..45 * 60 {
            g.tick();
            if g.contract().unwrap().idea().is_some() {
                break;
            }
        }
        if g.contract().unwrap().idea() != Some(method) {
            println!(
                "MISS {run} {method:?} platform {:?} reason {:?} {} {:?}",
                g.set.shoot.as_ref().map(|s| s.method),
                g.latest,
                g.speech,
                [0, 2, 7].map(|i| (g.people[i].pos, g.people[i].route.last()))
            );
            misses.push(run);
            continue;
        }
        g.wake().unwrap();
        assert!(g.step_no >= start * 60);
        let pos = g.nav.nearest(vec2(0., 6.8));
        g.camera.p = pos;
        for _ in 0..85 * 60 {
            g.tick();
            if g.r.outcome != 0 {
                break;
            }
        }
        if g.r.outcome != 1 {
            println!(
                "MISS {run} {method:?} hotel {start}s {:?} reason {:?} {} {:?} {held:?}",
                g.set.shoot.as_ref().map(|s| s.method),
                g.latest,
                g.speech,
                [0, 2].map(|i| (
                    g.people[i].pos,
                    g.people[i].route.last(),
                    &g.people[i].activity
                ))
            );
            misses.push(run);
        } else {
            println!("PASS {run} {method:?} {start}s → {:.1}s", g.time());
        }
    }
    assert!(
        misses.is_empty(),
        "{}/{} failed {misses:?}",
        misses.len(),
        n
    );
}

// Keep physics, navigation, social orders and the photograph in one run.
#[test]
fn the_shutter_and_the_railway_are_independent() {
    let mut g = scene(SEED);
    g.enable_frame();
    descend(&mut g, 0);
    g.quick_effect("Hold the train").unwrap().unwrap();
    g.quick_effect("Release the shutter before the train leaves.")
        .unwrap()
        .unwrap();
    assert_eq!(
        g.set.shoot.as_ref().unwrap().method,
        dream_layers::Method::Timer
    );
    advance(&mut g, 21.);
    assert_eq!(g.contract().unwrap().platform_seconds(), None);
    g.quick_effect("Release the train in 15 seconds")
        .unwrap()
        .unwrap();
    assert_eq!(g.contract().unwrap().platform_seconds(), Some(15));
}

#[test]
fn witnessing_the_drawer_uses_pitch_and_keeps_the_print_in_hand() {
    let mut g = scene(SEED);
    g.enable_frame();
    descend(&mut g, 0);
    descend(&mut g, 2);
    let cabinet = g.location("cabinet").unwrap();
    face(&mut g, cabinet, vec2(0., 2.2));
    g.camera.pitch = 1.35;
    g.people[2].pos = cabinet;
    g.people[2].direct(vec![], "Holding a print", 9.);
    for _ in 0..60 {
        g.tick();
        assert!(g.set.drawer);
        assert_eq!(g.people[2].gesture, Gesture::Print);
    }
    assert!(g.contract().unwrap().memory().is_none());
    g.camera.pitch = -0.15;
    advance(&mut g, 0.1);
    assert!(g.contract().unwrap().memory().is_some());
}

#[test]
fn altered_frame_still_requires_two_visible_people() {
    use crate::game::Follow;
    use dream_layers::Method;
    let mut g = scene(SEED);
    g.enable_frame();
    descend(&mut g, 0);
    g.quick_effect("Release the train in 90 seconds")
        .unwrap()
        .unwrap();
    assert_eq!(g.contract().unwrap().platform_seconds(), Some(90));
    descend(&mut g, 2);
    face(&mut g, vec2(0.82, 2.17), vec2(0., 1.82));
    assert!(g.decide(2, "confide", "player", "Sharing a photograph", true));
    g.wake().unwrap();
    g.camera.p = vec2(-3.77, 7.9);
    edit(&mut g, "w.gravity=0; create('gift',-2,2.35)");
    assert!(!g.decide(6, "follow", "Inez", "", true));
    assert!(!g.decide(6, "follow", "bench", "", true));
    g.request_picture(Method::Timer).unwrap();
    advance(&mut g, 16.);
    assert_eq!(g.contract().unwrap().idea(), None);
    assert!(g.set.exposure.is_none());
    // A directed follower stands between the lens and Mira. The gift
    // falls out of shot when gravity returns. The follower makes way.
    g.people[6].pos = vec2(-1.74, 0.63);
    g.people[6].route.clear();
    g.people[6].follow = Some(Follow::Guest(0));
    edit(&mut g, "w.gravity=1");
    advance(&mut g, 13.);
    assert_eq!(g.people[6].follow, Some(Follow::Guest(0)));
    assert!(g.set.stepped_aside[6]);
    assert_eq!(
        g.contract().unwrap().idea(),
        Some(Method::Timer),
        "{}",
        g.speech
    );
    g.wake().unwrap();
    for (id, p) in [(2, vec2(0., 0.)), (0, vec2(0., 1.32))] {
        g.people[id].pos = p;
        g.people[id].direct(Vec::new(), "Waiting", 12.);
    }
    edit(&mut g, "create('wall',0,0.66)");
    advance(&mut g, 41.);
    assert_eq!(
        g.r.outcome, 1,
        "{:?} {:?} {}",
        g.people[0].pos, g.people[2].pos, g.speech
    );
}

#[test]
fn explicit_train_times_survive_the_whole_command_path() {
    let mut g = scene(SEED);
    g.enable_frame();
    descend(&mut g, 0);
    for (phrase, seconds) in [
        ("Release the train in twenty-five seconds.", 25),
        (
            "Release the train in one hundred and twenty-four seconds.",
            124,
        ),
        ("Release the train in two and a half minutes.", 150),
    ] {
        g.quick_effect("Hold the train").unwrap().unwrap();
        assert_eq!(g.contract().unwrap().platform_seconds(), None);
        g.quick_effect(phrase)
            .unwrap_or_else(|| panic!("{phrase}"))
            .unwrap();
        assert_eq!(
            g.contract().unwrap().platform_seconds(),
            Some(seconds),
            "{phrase}"
        );
    }
}

#[test]
fn negative_requests_leave_the_dance_intact() {
    let mut g = scene(SEED);
    edit(&mut g, "stage('dance')");
    advance(&mut g, 10.);
    assert_eq!(g.people[0].gesture, Gesture::Duet);
    let books = g.opened.clone();
    for phrase in [
        "Don’t inspect the garage.",
        "Don't check the cases.",
        "Do not go to the car.",
        "Please don’t follow me.",
        "DON'T inspect the garage and report back.",
    ] {
        let line = g.local_reply(0, phrase);
        assert!(!line.contains("case"), "{line}");
        advance(&mut g, 0.5);
        assert!(g.people[0].errand.is_none(), "{phrase}");
        assert_eq!(g.people[0].gesture, Gesture::Duet);
        assert!(g.director.live());
        assert_eq!(g.opened, books);
    }
}

#[test]
fn before_inception_the_subject_stays_behind_the_lens() {
    for staged in [false, true] {
        let mut g = Game::new(1737325).unwrap();
        g.enable_frame();
        g.start();
        if staged {
            g.quick_effect("group photo").unwrap().unwrap();
        }
        let mut live = false;
        for _ in 0..(if staged { 18 } else { 37 }) * 60 {
            g.tick();
            assert_ne!(g.people[0].gesture, Gesture::Pose);
            if g.director.live() {
                let mark = g.director.mark(0).unwrap();
                let lens = g.director.mark(2).unwrap();
                assert_eq!(mark.action, Gesture::Watch);
                assert_eq!(lens.action, Gesture::Camera);
                let center = g.director.current.as_ref().unwrap().center;
                assert!((mark.point - lens.point).dot(center - lens.point) < 0.);
                live = true;
            }
        }
        assert!(live, "staged={staged}: {}", g.director.summary());
        assert!(g.director.summary().contains("behind the lens"));
    }
    let mut g = scene(1737325);
    advance(&mut g, 37.);
    assert_eq!(g.people[0].gesture, Gesture::Pose);
}

#[test]
fn train_and_picture_orders_belong_to_their_own_subjects() {
    use dream_layers::Method;
    let mut g = scene(SEED);
    g.enable_frame();
    descend(&mut g, 0);
    g.quick_effect("Hold the train.").unwrap().unwrap();
    let before = g.r.tension;
    let answer = g
        .quick_effect("Don’t let anyone release the train.")
        .unwrap()
        .unwrap();
    assert!(answer.contains("still held"));
    assert_eq!(g.r.tension, before);
    advance(&mut g, 20.);
    assert_eq!(g.contract().unwrap().platform_seconds(), None);
    assert_eq!(g.r.outcome, 0);
    let porter = g.people[7].pos;
    face(&mut g, porter, vec2(1.24, 0.));
    g.request_picture(Method::Reflection).unwrap();
    for question in [
        "How long does the train take?",
        "Where is the camera?",
        "Did you take this picture?",
        "What does the camera do?",
    ] {
        g.local_reply(7, question);
        assert_eq!(
            g.set.shoot.as_ref().unwrap().method,
            Method::Reflection,
            "{question}"
        );
    }
    g.local_reply(7, "Can you please take the photo?");
    assert_eq!(g.set.shoot.as_ref().unwrap().method, Method::StandIn);
}

#[test]
fn ambient_portrait_respects_the_subjects_choice() {
    for seed in 1737324..1737332 {
        let mut g = Game::new(seed).unwrap();
        g.enable_frame();
        g.start();
        for _ in 0..35 * 60 {
            g.tick();
            assert_ne!(g.people[0].gesture, Gesture::Pose, "{seed}");
            assert_ne!(g.people[0].activity, "Standing for a portrait", "{seed}");
        }
    }
}

#[test]
fn a_bystander_crossing_the_aisle_during_craft_keeps_their_space() {
    // A live recipe had an airborne base and braces meeting at the bottom.
    let rule = r##"craft("brass instrument",1,-3,[
        box("wood",[0,0.45,0],[0.9,0.08,0.9]),
        rod("wood",[[0,0.48,0],[-0.42,1.3,0.35]],0.045),
        rod("wood",[[0,0.48,0],[0.42,1.3,0.35]],0.045),
        rod("wood",[[0,0.48,0],[0,1.3,-0.42]],0.045),
        spindle([-0.35,1.28,0],[0.4,1.92,-0.55],[["brass",0,1,0.09],["brass",0.05,0.12,0.12],["brass",0.88,0.94,0.12],["glass#143D81",0.94,1,0.085]])])"##;
    for (seed, t) in [(SEED, 9.), (SEED, 16.), (SEED + 1, 3.), (SEED + 2, 11.)] {
        let mut g = scene(seed);
        advance(&mut g, t);
        let requested = vec2(1., -3.);
        assert!(g.nav.clear(requested));
        g.people[3].pos = requested;
        let base = g.mood.props.len();
        assert!(
            g.rule(rule, 1).is_err(),
            "an exact script must preserve its anchor"
        );
        assert_eq!(g.mood.props.len(), base);
        let mut change = Change::parse(&g.mood, rule).unwrap();
        let receipt = g
            .accommodate(&mut change)
            .unwrap()
            .unwrap_or_else(|| panic!("seed={seed} t={t}"));
        let object = change.w.props.last().unwrap();
        let actual = object.at();
        assert!(receipt.contains(&format!("x={:.2}, z={:.2}", actual.x, actual.y)));
        assert!(actual.distance(requested) <= 1.801);
        assert!(g.nav.straight(requested, actual));
        assert!(object.design.as_ref().unwrap().parts.len() >= 20);
        g.apply_change(change, 1).unwrap();
        assert_eq!(g.mood.props.len(), base + 1);
        assert!(g.nav.clear(requested));
        assert!(!g.nav.clear(actual));
        assert_eq!(g.people[3].pos, requested);
    }
}

#[test]
fn fitting_the_outside_of_a_hollow_prop_preserves_an_exit() {
    let code = "craft('planter',0,-3,[radial(4,0,box('wood',[0,.4,.55],[1.2,.8,.1],0))])";
    for is_guest in [true, false] {
        for pos in [vec2(0., -2.65), vec2(0., -3.)] {
            let mut g = scene(SEED);
            if is_guest {
                g.people[0].pos = pos;
            } else {
                g.camera.p = pos;
            }
            let mut change = Change::parse(&g.mood, code).unwrap();
            assert!(g.accommodate(&mut change).unwrap().is_some());
            g.apply_change(change, 0).unwrap();
            let footprint = g.mood.props.last().unwrap().at();
            assert!((pos - footprint).abs().max_element() > 0.8);
            assert!(g.nav.approach(pos, vec2(0., 1.)).is_some());
        }
    }
}

#[test]
fn an_aimed_mount_keeps_its_lens_and_collars_on_the_sight_line() {
    use dream_scenery::{
        Detail,
        design::{Material, Shape},
    };
    let w = Mood::new(&Dream::new(SEED));
    for pitch in [-28., 0., 35., 76.] {
        let rule = format!(
            r##"craft('signal lamp',1,-3,mounted('wood',1.26,1.0,{pitch},180,[
            ['leather',0,.16,.07],['brass',.16,.83,.08,.1],['metal',.2,.26,.095],['brass',.83,.98,.12],['glass#5898FA',.98,1,.104]
        ]))"##
        );
        let change = Change::parse(&w, &rule).unwrap();
        let design = change.w.props.last().unwrap().design.as_ref().unwrap();
        let near = design.generate(Detail::Near).unwrap();
        assert_eq!(near.boxes, design.generate(Detail::Far).unwrap().boxes);
        let lens = design
            .parts
            .iter()
            .find(|p| p.finish == Material::Glass)
            .unwrap();
        assert!(matches!(lens.form, Shape::Turn { .. }));
        assert!((90. - lens.angles[0] - pitch).abs() < 0.001);
        assert!((180. - lens.angles[1].abs()).abs() < 0.001);
        assert!(
            design
                .parts
                .iter()
                .rev()
                .take(5)
                .all(|p| p.angles == lens.angles && p.at == lens.at)
        );
    }
}

#[test]
fn queued_jobs_stay_in_their_layer_and_apply_to_current_state_only() {
    let mut g = scene(SEED);
    g.enable_frame();
    edit(&mut g, "inSeconds(2,'w.dark=true')");
    edit(&mut g, "w.gravity=.2");
    advance(&mut g, 1.);
    descend(&mut g, 0);
    advance(&mut g, 4.);
    assert!(g.queue.is_empty() && !g.mood.dark);
    assert!(g.results().next().is_none());
    g.wake().unwrap();
    assert_eq!(
        g.results().next().unwrap().stage,
        crate::construction::Stage::Applied
    );
    assert_eq!(g.queue.ids(), vec![1]);
    assert!(!g.mood.dark);
    advance(&mut g, 1.1);
    assert!(g.queue.is_empty() && g.mood.dark && g.mood.gravity == 0.2);
}

#[test]
fn an_assembly_order_cannot_reserve_the_floor_or_fire_after_the_dance_begins() {
    let mut g = scene(613998);
    assert!(
        g.queue_request("as they prepare to dance, start the toast", true)
            .unwrap()
            .is_err()
    );
    assert!(!g.queue.wants_floor());
    g.queue_request("as they prepare to dance turn the air to frost", false)
        .unwrap()
        .unwrap();
    advance(&mut g, 176.);
    assert!(g.queue.contains(1) && phase(&g) == Phase::Assembling);
    advance(&mut g, 5.);
    assert!(!g.queue.contains(1) && g.director.live());
    assert!(g.prepare_job(1, "w.snow=1", 0).is_err());
    assert_eq!(g.mood.snow, 0.);
    assert!(g.dialogue.context(Channel::Architect).contains("Too late"));
    assert!(
        g.queue_request("make it snow as they prepare to dance", true)
            .unwrap()
            .is_err()
    );
}

#[test]
fn scheduled_assembly_tracks_the_actual_call_after_postponement() {
    let mut g = scene(613998);
    edit(&mut g, "onAssemble('dance','w.snow=1')");
    edit(&mut g, "postpone('dance',12)");
    advance(&mut g, 165.);
    assert_eq!(g.mood.snow, 0.);
    advance(&mut g, 15.);
    assert_eq!(phase(&g), Phase::Assembling);
    assert_eq!(g.mood.snow, 1.);
    assert!(g.queue.is_empty() && !g.queue.wants_floor());
}

#[test]
fn nearby_edits_mark_the_real_site_and_point_back_only_when_out_of_view() {
    let mut g = scene(613998);
    g.camera.p = vec2(0., 4.);
    edit(&mut g, "ignite(0,0,0)");
    let mut points = Vec::new();
    crate::effects::construction(&mut points, &g.construction, g.step_no);
    assert!(!points.is_empty() && points.iter().all(|p| p.pos[0].hypot(p.pos[2]) < 0.75));
    assert!(g.results().next().unwrap().hint.is_empty());
    g.camera.yaw = std::f32::consts::PI;
    assert!(g.results().next().unwrap().hint.contains("behind"));
    edit(&mut g, "w.gravity=0.5");
    assert!(g.results().next().unwrap().hint.is_empty());
    points.clear();
    advance(&mut g, 1.2);
    crate::effects::construction(&mut points, &g.construction, g.step_no);
    assert!(points.is_empty());
    let n = g.step_no;
    g.mode(Mode::Paused);
    g.advance(10.);
    assert_eq!(g.step_no, n);
    assert!(g.results().next().is_some());
    g.mode(Mode::Play);
    advance(&mut g, 4.);
    assert!(g.results().next().is_none());
}

#[test]
fn partially_applied_edits_include_the_skipped_effect() {
    let mut g = scene(613998);
    let result = g
        .quick_effect("soak the carpet and ignite the carpet")
        .unwrap()
        .unwrap();
    assert!(!g.mood.fire && result.contains("won't catch"));
    let change = g.results().next().unwrap();
    assert_eq!(change.stage, crate::construction::Stage::Partial);
    assert_eq!(change.action, result);
}

#[test]
fn queued_mixed_actions_show_the_same_outcome_in_tab_and_history() {
    let mut g = scene(613998);
    g.queue_request("in 1 second soak the carpet and ignite the carpet", true)
        .unwrap()
        .unwrap();
    advance(&mut g, 1.1);
    let change = g.results().next().unwrap();
    assert_eq!(change.stage, crate::construction::Stage::Partial);
    assert!(change.action.contains("won't catch") && !g.mood.fire);
    let receipt = g.dialogue.context(Channel::Architect);
    assert!(receipt.starts_with("Partly applied #1"), "{receipt}");
    assert_eq!(g.dialogue.history.front().unwrap().said, receipt);
}

#[test]
fn held_delayed_and_cancelled_photos_do_not_fire_early() {
    let mut g = scene(613998);
    edit(&mut g, "after('portrait','hem(true)')");
    edit(&mut g, "onStart('portrait','w.gravity=.5')");
    advance(&mut g, 121.);
    assert_eq!(g.mood.gravity, 0.5);
    edit(&mut g, "w.dark=true");
    advance(&mut g, 6.);
    assert!(!g.director.live() && g.people[0].hem_since.is_none());
    edit(&mut g, "w.dark=false");
    advance(&mut g, 16.);
    assert!(g.people[0].hem_since.is_none());
    advance(&mut g, 10.);
    assert!(g.people[0].hem_since.is_some());
    edit(&mut g, "hem(false)");
    edit(&mut g, "stage('portrait')");
    advance(&mut g, 4.);
    assert!(g.people[0].hem_since.is_none());
    edit(&mut g, "after('portrait','hem(true)')");
    edit(&mut g, "postpone('portrait',10)");
    assert_eq!(g.queue.ids(), vec![3]);
    edit(&mut g, "cancel('portrait')");
    assert!(g.queue.is_empty() && g.people[0].hem_since.is_none());
}

#[test]
fn validate_orders_before_mutating_the_world() {
    let mut g = scene(613998);
    for invalid in [
        "inSeconds(0,'w.dark=true')",
        "inSeconds(300,'w.dark=true')",
        "after('curtain','hem(true)')",
        "after('portrait','broken(')",
        "w.dark=true; after('portrait','hem(true)')",
        r#"after('portrait',"inSeconds(2,'hem(true)')")"#,
    ] {
        assert!(g.rule(invalid, 0).is_err(), "{invalid}");
        assert!(g.queue.is_empty() && !g.mood.dark);
    }
    for i in 1..=8 {
        edit(&mut g, &format!("inSeconds({i},'w.dark=true')"));
    }
    assert!(g.rule("inSeconds(9,'w.dark=true')", 0).is_err());
    g.queue_request("cancel 1", true).unwrap().unwrap();
    advance(&mut g, 1.5);
    assert!(!g.mood.dark);
    g.queue_request("clear the queue", true).unwrap().unwrap();
    advance(&mut g, 8.);
    assert!(!g.mood.dark && g.queue.is_empty());
    assert!(g.queue_request("cancel last", true).unwrap().is_err());
}

#[test]
fn timed_cue_cannot_restart_a_photo_or_acquire_its_own_trigger() {
    let mut g = scene(613998);
    advance(&mut g, 90.);
    g.queue_request("start the photo in 30 seconds", true)
        .unwrap()
        .unwrap();
    edit(
        &mut g,
        r#"after("portrait","if(w.gravity<1)stage('portrait');else hem(true)")"#,
    );
    edit(&mut g, "w.gravity=.2");
    advance(&mut g, 31.);
    assert_eq!(g.queue.ids(), vec![2]);
    advance(&mut g, 23.);
    assert!(
        g.director.current.is_none(),
        "The original photo was repeated"
    );
    assert!(g.queue.is_empty() && g.people[0].hem_since.is_none());
}

#[test]
fn interrupted_photo_only_starts_once() {
    let mut g = scene(613998);
    advance(&mut g, 122.);
    assert!(g.director.live());
    edit(&mut g, "w.dark=true");
    advance(&mut g, 1.);
    assert_eq!(phase(&g), Phase::Waiting);
    assert!(
        g.queue_request("when the photo starts, make it snow", true)
            .unwrap()
            .is_err()
    );
    assert!(g.queue.is_empty());
}

#[test]
fn a_busy_floor_does_not_own_an_independent_timer() {
    let mut g = scene(613998);
    advance(&mut g, 62.);
    g.queue_request("in 1 second start the first dance", true)
        .unwrap()
        .unwrap();
    g.queue_request("after the toast make it snow", true)
        .unwrap()
        .unwrap();
    advance(&mut g, 2.);
    assert_eq!(g.queue.ids(), vec![1, 2]);
    edit(&mut g, "cancel('toast')");
    assert_eq!(g.queue.ids(), vec![1]);
    g.tick();
    assert_eq!(g.director.current.as_ref().unwrap().cue.id, "dance");
    assert!(g.queue.is_empty());
}

#[test]
fn a_train_duration_in_a_compound_request_is_not_an_action_delay() {
    let mut g = scene(SEED);
    g.enable_frame();
    descend(&mut g, 0);
    edit(&mut g, "holdTrain()");
    let s = "turn off the lights and release the train in 30 seconds";
    assert!(g.queue_request(s, true).is_none());
    g.quick_effect(s).unwrap().unwrap();
    assert_eq!(g.contract().unwrap().platform_seconds(), Some(30));
    assert!(g.mood.dark && g.queue.is_empty());
}

#[test]
fn platform_orders_wait_for_the_real_exposure() {
    let mut g = scene(SEED);
    g.enable_frame();
    descend(&mut g, 0);
    edit(&mut g, "holdTrain()");
    g.queue_request("after the photo, lights out", true)
        .unwrap()
        .unwrap();
    g.queue_request("when the photo starts, set gravity to 20%", true)
        .unwrap()
        .unwrap();
    assert!(
        g.queue_request("after the dance, make it snow", true)
            .unwrap()
            .is_err()
    );
    g.request_picture(dream_layers::Method::Timer).unwrap();
    assert!(g.set.exposure.is_none() && !g.mood.dark);
    for _ in 0..24 * 60 {
        g.tick();
        if g.set.exposure.is_some() {
            break;
        }
        assert!(!g.mood.dark);
    }
    assert!(g.set.exposure.is_some() && g.mood.dark && g.queue.is_empty());
    assert!((g.mood.gravity - 0.2).abs() < 0.001);
}

#[test]
fn an_invited_dance_gets_time_to_finish_before_the_next_automatic_call() {
    let mut g = scene(613998);
    g.queue_request("after the toast start the first dance", true)
        .unwrap()
        .unwrap();
    g.queue_request("after the dance set gravity to 20%", true)
        .unwrap()
        .unwrap();
    advance(&mut g, 130.);
    assert!((g.mood.gravity - 0.2).abs() < 0.001, "{}", g.speech);
    assert_eq!(g.director.current.as_ref().unwrap().cue.id, "portrait");
}

#[test]
fn queued_performances_take_priority_over_a_late_automatic_photo() {
    let mut g = scene(613998);
    for order in [
        "after the toast start the first dance",
        "after the toast call the cars",
    ] {
        g.queue_request(order, true).unwrap().unwrap();
    }
    advance(&mut g, 130.);
    assert!(g.queue.is_empty());
    assert_eq!(g.director.current.as_ref().unwrap().cue.id, "departure");
    assert_eq!(g.director.pending.first().unwrap().id, "portrait");
    advance(&mut g, 53.);
    assert_eq!(g.director.current.as_ref().unwrap().cue.id, "portrait");
}
