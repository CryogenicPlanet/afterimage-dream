use super::*;
use crate::liquid::{DRY, Form, GATHERED, SOAKS, Wish};

fn ask(g: &mut Game, words: &str) -> String {
    g.quick_effect(words)
        .unwrap_or_else(|| panic!("No offline answer to {words}"))
        .unwrap_or_else(|e| panic!("{words} failed: {e:#}"))
}
fn form(g: &Game) -> Option<Form> {
    let l = g.liquid.as_ref()?;
    Some(l.beat(l.tick).unwrap().form)
}
/// These tests are about the water, not about the alarm that it raises.
fn calm(g: &mut Game, rule: &str) {
    edit(g, rule);
    g.r.tension = 0;
}
fn her() -> Option<Wish> {
    Some(Wish::Figure { who: "Mira".into() })
}

#[test]
fn water_rules_accept_guests_and_reject_everything_else() {
    let mut g = scene(SEED);
    for bad in [
        "waterFigure('Nobody')",
        "waterFigure('')",
        "w.water={form:'figure',who:'guest 12'}",
        "w.water={form:'puddle'}",
        "releaseWater()",
    ] {
        assert!(g.rule(bad, 0).is_err(), "{bad}");
        assert_eq!(g.mood.water, None, "{bad}");
    }
    assert!(g.liquid.is_none());
    for (rule, wish) in [
        ("waterFigure()", her()),
        (
            "waterFigure('the groom')",
            Some(Wish::Figure {
                who: "Julian".into(),
            }),
        ),
        (
            "waterFigure(guest('Tess'))",
            Some(Wish::Figure { who: "Tess".into() }),
        ),
        ("liftWater()", Some(Wish::Lifted)),
        ("releaseWater()", None),
    ] {
        calm(&mut g, rule);
        assert_eq!(g.mood.water, wish, "{rule}");
        advance(&mut g, 0.1);
    }
}

#[test]
fn plain_words_shape_lift_and_drop_the_water() {
    let mut g = scene(SEED);
    // With nothing in the air these words are about something else.
    assert!(!matches!(g.local_rule("let it fall", None), Some(Ok(_))));
    ask(&mut g, "Make the water remember her.");
    assert_eq!(g.mood.water, her());
    advance(&mut g, 1.);
    let tick = g.liquid.as_ref().unwrap().tick;
    ask(&mut g, "make the water remember Mira");
    advance(&mut g, 0.5);
    assert!(
        g.liquid.as_ref().unwrap().tick > tick,
        "asking twice began again"
    );
    ask(&mut g, "lift the water");
    assert_eq!(g.mood.water, Some(Wish::Lifted));
    ask(&mut g, "Let it fall!");
    assert_eq!(g.mood.water, None);
    g.queue_request("make the water remember him in 1 second", true)
        .unwrap()
        .unwrap();
    advance(&mut g, 1.2);
    assert_eq!(
        g.mood.water,
        Some(Wish::Figure {
            who: "Julian".into()
        })
    );
}

#[test]
fn water_gathers_falls_soaks_away_and_leaves_nothing() {
    let mut g = scene(SEED);
    g.automatic = false;
    calm(&mut g, "waterFigure('Mira')");
    advance(&mut g, GATHERED);
    assert_eq!(form(&g), Some(Form::Figure(0)));
    let site = g.liquid.as_ref().unwrap().site;
    let run = g.liquid.as_ref().unwrap().run;
    assert!(g.nav.clear(vec2(site.x, site.z)));
    calm(&mut g, "releaseWater()");
    advance(&mut g, 1.);
    assert_eq!(form(&g), Some(Form::Loose));
    // Called back before it has soaked away, the same water rises again.
    calm(&mut g, "waterFigure('Mira')");
    advance(&mut g, 1.);
    assert_eq!(g.liquid.as_ref().unwrap().run, run);
    calm(&mut g, "releaseWater()");
    advance(&mut g, SOAKS + 1.);
    calm(&mut g, "liftWater()");
    advance(&mut g, 0.1);
    assert_ne!(g.liquid.as_ref().unwrap().run, run, "a puddle rose again");
    calm(&mut g, "releaseWater()");
    advance(&mut g, DRY + 0.2);
    assert!(g.liquid.is_none(), "a dry floor still costs something");
}

#[test]
fn undo_drops_the_figure_and_redo_calls_it_back() {
    let mut g = scene(SEED);
    let plain = g.mood.clone();
    edit(&mut g, "waterFigure('Mira')");
    advance(&mut g, 1.);
    ask(&mut g, "undo");
    assert_eq!(g.mood, plain);
    advance(&mut g, 0.1);
    assert_eq!(form(&g), Some(Form::Loose));
    ask(&mut g, "redo");
    advance(&mut g, 0.1);
    assert_eq!(form(&g), Some(Form::Figure(0)));
}

#[test]
fn she_comes_out_of_the_rain_only_under_the_open_sky() {
    for outside in [true, false] {
        let mut g = scene(SEED);
        if outside {
            let [left, _, right, edge] = g.hotel.uncovered.unwrap();
            g.camera.p = g.nav.nearest(vec2((left + right) * 0.5, edge - 2.));
            g.camera.yaw = 0.;
        }
        edit(&mut g, "shower('rain')");
        advance(&mut g, 0.1);
        calm(&mut g, "waterFigure()");
        g.tick();
        let overhead = g
            .liquid
            .as_ref()
            .unwrap()
            .springs
            .iter()
            .filter(|s| s.y > 3.)
            .count();
        assert_eq!(overhead > 0, outside, "{overhead} springs overhead");
    }
}

/// Someone with nothing to do, moved to a place seen from the player.
fn bystander(g: &mut Game, ahead: f32, aside: f32) -> usize {
    let free = |i: &usize| !g.party.is_seated_or_claiming(*i) && !g.party.is_waiter(*i);
    let who = (1..g.people.len()).find(free).unwrap();
    let front = -heading(g.camera.yaw);
    let at = g.camera.p + front * ahead + vec2(-front.y, front.x) * aside;
    g.people[who].pos = g.nav.nearest(at);
    g.people[who].next = 60.;
    who
}

#[test]
fn guests_back_away_from_the_water_and_keep_their_eyes_on_it() {
    let mut g = scene(SEED);
    // On the side with free floor to step back onto.
    let who = bystander(&mut g, 0.6, -1.5);
    g.people[who].speaking = g.time() + 60.;
    let faces = |g: &Game, at: Vec2| {
        let p = &g.people[who];
        heading(p.yaw).dot((at - p.pos).normalize())
    };
    advance(&mut g, 1.5);
    assert!(faces(&g, g.camera.p) > 0.9);
    // The wish alarms the room, and the room looks at whoever made it.
    edit(&mut g, "waterFigure()");
    advance(&mut g, 1.);
    let site = g.liquid.as_ref().unwrap().site;
    let site = vec2(site.x, site.z);
    let stood = g.people[who].pos;
    for tick in 0..30 * 60 {
        g.tick();
        let facing = faces(&g, site);
        assert!(facing > 0.8, "turned away to {facing} after {tick} ticks");
    }
    let backed = g.people[who].pos.distance(site) - stood.distance(site);
    assert!(backed > 0.2, "made only {backed} m of room for it");
}

#[test]
fn passers_by_stop_to_look_at_her() {
    let mut g = scene(SEED);
    let who = bystander(&mut g, 2.9, -7.);
    edit(&mut g, "waterFigure()");
    advance(&mut g, GATHERED);
    let site = g.liquid.as_ref().unwrap().site;
    let site = vec2(site.x, site.z);
    // Straight through her, if nobody minded.
    let goal = g.nav.nearest(site + (site - g.people[who].pos) * 0.5);
    assert!(g.go(who, goal, "Crossing the room", 20.));
    advance(&mut g, 8.);
    let p = &g.people[who];
    let gap = p.pos.distance(site);
    assert!((2.5..5.).contains(&gap), "stopped {gap} m from her");
    assert!(p.route.is_empty() && heading(p.yaw).dot((site - p.pos) / gap) > 0.9);
}

#[test]
fn the_bride_and_her_double_hold_hands_and_part() {
    let mut g = scene(SEED);
    edit(&mut g, "waterFigure('Mira')");
    advance(&mut g, GATHERED);
    // Which of the two has a hand out, and when.
    let (mut first, mut second, mut held) = (None, None, 0);
    for tick in 0..14 * 60 {
        g.tick();
        let l = g.liquid.as_ref().unwrap();
        let (bride, double) = (&g.people[0], &l.beat(l.tick).unwrap().motion);
        if bride.lean.abs() > 0.5 {
            first.get_or_insert(tick);
        }
        if double.lean.abs() > 0.5 {
            second.get_or_insert(tick);
        }
        if bride.lean.abs() > 0.99 && double.lean.abs() > 0.99 {
            let apart = bride.pos.distance(double.pos);
            assert!((0.9..1.4).contains(&apart), "{apart} m apart");
            assert!((bride.lean + double.lean).abs() < 0.02, "not mirrored");
            assert!(bride.clasp.distance(double.clasp) < 0.06);
            assert!(heading(bride.yaw).dot(heading(double.yaw)) < -0.5);
            held += 1;
        }
    }
    let late = second.unwrap() - first.unwrap();
    assert!((25..=35).contains(&late), "{late} ticks late");
    assert!(held > 120, "they touched for {held} ticks");
    assert_eq!(g.people[0].lean, 0., "she never took her hand back");
}

#[test]
fn water_is_the_same_every_time_and_survives_the_other_layers() {
    let run = || {
        let mut g = scene(SEED);
        edit(&mut g, "waterFigure('Mira')");
        advance(&mut g, 9.);
        let l = g.liquid.as_ref().unwrap();
        let b = l.beat(l.tick).unwrap();
        (l.site, b.motion.pos, b.motion.yaw, b.bodies)
    };
    assert_eq!(run(), run());
    let mut g = Game::new(613998).unwrap();
    g.enable_frame();
    g.start();
    let p = g.people[0].pos;
    g.camera.p = p + vec2(0., 2.3);
    g.enter_dream().unwrap();
    advance(&mut g, 1.);
    edit(&mut g, "liftWater()");
    advance(&mut g, 1.);
    edit(&mut g, "releaseWater()");
    advance(&mut g, 1.);
}

#[test]
fn player_hands_in_liquid_do_not_reach_through_walls() {
    let mut g = scene(SEED);
    g.automatic = false;
    // Stand against the solid garage partition (z = 8.8..9.2) facing directly into it.
    g.camera.p = vec2(0., 8.55);
    g.camera.yaw = std::f32::consts::PI;
    g.cut_camera();
    assert!(g.nav.player(g.camera.p, g.feet));
    calm(&mut g, "liftWater()");
    g.tick();
    let l = g.liquid.as_ref().unwrap();
    let beat = l.beat(l.tick).unwrap();
    let chest = xz(g.camera.p, g.camera.eye - 0.36);
    for hand in beat.hands {
        let world = l.site + hand;
        assert!(
            g.nav.line(chest, world) && g.nav.body_clear(vec2(world.x, world.z), g.feet, 0.08),
            "hand {world:?} reached through wall from {chest:?}"
        );
    }
}
