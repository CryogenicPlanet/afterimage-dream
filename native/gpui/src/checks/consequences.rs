use super::*;
use crate::vigilance::{HUNT, WATCH};

const BALLROOM: &str = "create('dragon',0,1.5)";
const GARAGE: &str = "create('dragon',0,12.35)";

#[test]
fn only_committed_effects_matter_independent_of_the_requested_weight() {
    let run = |weight, extra| {
        let mut g = scene(SEED);
        if extra {
            assert!(g.rule("create('dragon',0,1.5);timeScale(4)", 4).is_err());
            assert!(g.hotel.dragons.is_empty() && g.alarm.is_none());
            g.rule("timeScale(.5);jamCamera();announce('Dinner is served')", 4)
                .unwrap();
            assert_eq!(g.r.tension, 0);
            assert!(
                g.people[0]
                    .observation
                    .as_deref()
                    .is_some_and(|s| s.contains("Dinner")
                        && !s.contains("film")
                        && !s.contains("Time"))
            );
        }
        g.rule(BALLROOM, weight).unwrap();
        assert!((WATCH..HUNT).contains(&g.r.tension));
        assert!(!g.hunted());
        (g.r.tension, g.rng(1 << 24))
    };
    let baseline = run(0, false);
    assert_eq!(run(4, false), baseline);
    assert_eq!(run(4, true), baseline);
}

#[test]
fn a_public_announcement_cannot_supply_witnesses_to_a_hidden_dragon() {
    let mut g = scene(SEED);
    let site = vec2(0., 12.35);
    g.set.present.fill(false);
    g.set.present[0] = true;
    assert!(!g.sees(0, site, 1.9) && g.sees(7, site, 1.9));
    edit(&mut g, &format!("announce('To the couple!');{GARAGE}"));
    assert_eq!(g.hotel.dragons.len(), 1);
    assert!(
        g.people[0]
            .observation
            .as_deref()
            .is_some_and(|s| s.contains("couple") && !s.contains("dragon"))
    );
    assert!(g.people[7].observation.is_none());
    assert!(g.alarm.is_none() && g.r.tension == 0);
}

#[test]
fn redo_recounts_the_guests_who_can_see_the_edit_now() {
    let mut g = scene(SEED);
    g.set.present.fill(false);
    g.set.present[0] = true;
    edit(&mut g, GARAGE);
    assert_eq!(g.r.tension, 0);
    g.quick_effect("undo").unwrap().unwrap();
    g.set.present[7] = true;
    g.quick_effect("redo").unwrap().unwrap();
    assert!((1..WATCH).contains(&g.r.tension));
    assert!(g.alarm.as_ref().unwrap().1.contains("1 guest saw"));
    assert!(g.people[7].notice.startled(g.time()).is_some());
    assert!(g.people[0].notice.startled(g.time()).is_none());
    g.quick_effect("undo").unwrap().unwrap();
    assert_eq!(g.r.tension, 0);
    g.set.present[7] = false;
    g.quick_effect("redo").unwrap().unwrap();
    assert_eq!(g.r.tension, 0);
}

#[test]
fn undo_preserves_a_wrong_guess_and_personal_distrust() {
    let mut g = scene(SEED);
    g.assess(0, 4);
    let distrust = g.people[0].anxiety;
    assert!(distrust > 0 && g.r.tension == 0);
    edit(&mut g, BALLROOM);
    let cost = g.r.tension;
    assert!((WATCH..HUNT).contains(&cost));
    g.answer(if g.dream.answer == 2 { 3 } else { 2 });
    assert_eq!(g.r.tension, cost + 35);
    for command in ["undo", "redo", "undo"] {
        g.quick_effect(command).unwrap().unwrap();
        if command == "redo" {
            assert!(g.r.tension > 35);
        } else {
            assert_eq!(g.r.tension, 35);
            assert!(!g.hunted());
        }
        assert_eq!(g.people[0].anxiety, distrust);
    }
}

#[test]
fn repeated_public_edits_allow_escape_and_cannot_refund_twice() {
    let mut g = scene(SEED);
    edit(&mut g, BALLROOM);
    assert!((WATCH..HUNT).contains(&g.r.tension));
    assert!(!g.hunted());
    edit(&mut g, "removeProp('dragon',0,1.5)");
    edit(&mut g, BALLROOM);
    assert!(g.hunted() && g.r.tension >= HUNT);
    advance(&mut g, 0.3);
    g.camera.p = g.nav.nearest(vec2(-19., 10.));
    advance(&mut g, 1.);
    assert_eq!(g.status(), "Searching");
    advance(&mut g, 4.6);
    assert!(!g.hunted());
    assert_eq!((g.r.tension, g.hits, g.r.outcome), (48, 0, 0));
    g.quick_effect("undo").unwrap().unwrap();
    assert!(g.hotel.dragons.is_empty());
    assert_eq!(g.r.tension, 48);
}

#[test]
fn even_a_nearby_hunter_gives_real_time_to_undo_at_triple_speed() {
    for outside in [false, true] {
        let mut g = scene(SEED);
        edit(&mut g, "timeScale(3)");
        if outside {
            edit(&mut g, "roam('bridge')");
        }
        g.people[8].pos = g.camera.p - Vec2::Y * 0.95;
        assert!(g.visible(g.people[8].pos));
        g.blood(HUNT - 1);
        edit(&mut g, BALLROOM);
        assert!(g.people[8].hunter.is_some());
        assert_eq!(g.r.tension, 100);
        g.advance(if outside { 2. } else { 0.8 });
        assert_eq!(g.hits, 0);
        assert_eq!(g.excursion.is_some(), outside);
        g.quick_effect("undo").unwrap().unwrap();
        assert_eq!(g.r.tension, HUNT - 1);
        assert!(!g.hunted());
        g.advance(1.);
        assert_eq!((g.hits, g.r.outcome), (0, 0));
    }
}

#[test]
fn scheduled_edits_charge_only_witnesses_present_at_execution() {
    let mut g = scene(SEED);
    g.set.present.fill(false);
    g.set.present[0] = true;
    edit(&mut g, &format!(r#"inSeconds(1,"{GARAGE}")"#));
    assert!(g.hotel.dragons.is_empty() && g.alarm.is_none());
    advance(&mut g, 0.5);
    assert_eq!(g.r.tension, 0);
    g.set.present[7] = true;
    advance(&mut g, 0.5);
    assert!(g.queue.is_empty() && g.hotel.dragons.len() == 1);
    assert!((1..WATCH).contains(&g.r.tension));
    assert!(
        g.people[7]
            .observation
            .as_deref()
            .is_some_and(|s| s.contains("dragon"))
    );
}
#[test]
fn a_second_unseen_dragon_cannot_escalate_the_visible_one_in_either_order() {
    let run = |code: &str| {
        let mut g = scene(SEED);
        g.set.present.fill(false);
        g.set.present[0] = true;
        assert!(g.sees(0, vec2(0., 1.5), 1.9));
        assert!(!g.sees(0, vec2(0., 12.35), 1.9));
        edit(&mut g, code);
        g.r.tension
    };
    let one = run(BALLROOM);
    assert!((1..WATCH).contains(&one));
    assert_eq!(run(&format!("{BALLROOM};{GARAGE}")), one);
    assert_eq!(run(&format!("{GARAGE};{BALLROOM}")), one);
}

#[test]
fn undoing_scenery_does_not_refund_a_fire_that_is_still_burning() {
    let mut g = scene(SEED);
    edit(&mut g, "timeScale(.5);ignite(0,0,0)");
    let cost = g.r.tension;
    assert!(cost > 0 && g.mood.fire);
    g.quick_effect("undo").unwrap().unwrap();
    assert_eq!(g.mood.time_scale, 1.);
    assert!(g.mood.fire);
    assert_eq!(g.r.tension, cost);
    g.quick_effect("redo").unwrap().unwrap();
    assert_eq!(g.r.tension, cost);
}
#[test]
fn a_town_vanishing_into_a_fold_can_start_a_hunt_only_with_a_crowd() {
    // This seed rolls high enough to cross the threshold for seven witnesses.
    for crowd in [false, true] {
        let mut g = scene(SEED);
        if !crowd {
            g.set.present.fill(false);
            g.set.present[0] = true;
        }
        for i in 0..7 {
            g.people[i].pos = g.nav.nearest(vec2(i as f32 - 3., -15.7));
        }
        let before = g.mood.environment.clone();
        edit(&mut g, "fold({angle:145,seconds:0});landscape({town:0})");
        assert!(g.people[0].observation.is_some());
        if crowd {
            assert!(g.people[..7].iter().all(|p| p.observation.is_some()));
            assert!((HUNT..=85).contains(&g.r.tension));
            assert!(g.hunted());
        } else {
            assert!((WATCH..HUNT).contains(&g.r.tension));
            assert!(!g.hunted());
        }
        g.quick_effect("undo").unwrap().unwrap();
        assert_eq!(g.mood.environment, before);
        assert_eq!((g.r.tension, g.hits), (0, 0));
        assert!(!g.hunted());
    }
}
