use super::*;

fn immediate(g: &mut Game, s: &str) {
    assert!(g.queue_request(s, false).is_none(), "{s}");
    g.quick_effect(s)
        .unwrap_or_else(|| panic!("not local: {s}"))
        .unwrap_or_else(|e| panic!("{s}: {e}"));
}
fn queued(g: &mut Game, s: &str) {
    let reply = g
        .queue_request(s, true)
        .unwrap_or_else(|| panic!("not queued: {s}"))
        .unwrap_or_else(|e| panic!("{s}: {e}"));
    assert!(reply.starts_with("Queued"), "{s}: {reply}");
}

#[test]
fn spoken_cues_follow_real_laps_folds_and_relative_crossings() {
    let mut g = scene(613998);
    g.set.present.fill(false);
    immediate(&mut g, "Open a portal.");
    g.camera.p = vec2(0., 6.);
    g.walk(Vec2::NEG_Y * 5.8 * 3.);
    assert_eq!(g.crossings, 3);
    queued(
        &mut g,
        "Please turn off the lights after the next two portal crossings.",
    );
    queued(
        &mut g,
        "After I go through the portal twice, clear portals.",
    );
    for n in 1..=2 {
        g.walk(Vec2::Y * 5.8);
        g.tick();
        assert_eq!(g.crossings, 3 + n);
        assert_eq!(g.mood.dark, n == 2);
        assert_eq!(g.mood.environment.portals.is_empty(), n == 2);
    }
    immediate(&mut g, "Build an endless staircase.");
    queued(&mut g, "After lap 2, return inside.");
    queued(&mut g, "Slow time to twenty percent after my first lap.");
    let rise = g.mood.environment.stairs.unwrap().lap_rise();
    g.excursion.as_mut().unwrap().climb = rise;
    g.run_queue();
    assert!(g.excursion.is_some() && g.mood.time_scale == 0.2);
    g.excursion.as_mut().unwrap().climb = 2. * rise;
    g.run_queue();
    assert!(g.excursion.is_none());
    immediate(&mut g, "Fold the city");
    queued(
        &mut g,
        "When the fold settles, normal speed and half gravity.",
    );
    g.run_queue();
    assert_eq!(g.mood.time_scale, 0.2);
    advance(&mut g, 10.);
    assert!(g.folded() && g.queue.is_empty());
    assert_eq!((g.mood.time_scale, g.mood.gravity), (1., 0.5));
}

#[test]
fn spoken_movers_are_separate_from_the_platform_timetable() {
    let mut g = scene(SEED);
    g.enable_frame();
    descend(&mut g, 0);
    let clock = g.contract().unwrap().platform_seconds();
    immediate(&mut g, "Create a train on the street");
    assert!(g.fleet.active());
    assert_eq!(g.contract().unwrap().platform_seconds(), clock);
    queued(&mut g, "When the street train arrives, hold the train");
    assert_eq!(g.contract().unwrap().platform_seconds(), clock);
    for _ in 0..3600 {
        g.tick();
        if g.queue.is_empty() {
            break;
        }
    }
    assert!(g.arrived("Street train") && g.queue.is_empty());
    assert_eq!(g.contract().unwrap().platform_seconds(), None);
    immediate(&mut g, "Release the train in one minute");
    assert_eq!(g.contract().unwrap().platform_seconds(), Some(60));
    immediate(&mut g, "Clear moving objects");
    assert!(!g.fleet.active());
}

#[test]
fn spoken_named_arrivals_and_surface_controls() {
    let mut g = scene(613998);
    edit(
        &mut g,
        "animate('Night Cab','car',[[0,-50],[0,-44]],{speed:2})",
    );
    queued(&mut g, "Gravity 0.25x when Night Cab arrives.");
    advance(&mut g, 2.);
    assert_eq!(g.mood.gravity, 1.);
    advance(&mut g, 1.1);
    assert_eq!(g.mood.gravity, 0.25);
    immediate(&mut g, "Build a Möbius strip");
    assert!(g.excursion.as_ref().unwrap().on_ribbon());
    immediate(&mut g, "Clear the Möbius strip");
    assert!(g.excursion.is_none());
    immediate(&mut g, "Build a water loop");
    let flow = g.mood.environment.cascade.unwrap().flow;
    immediate(&mut g, "Reverse the water");
    assert_eq!(g.mood.environment.cascade.unwrap().flow, -flow);
    immediate(&mut g, "Reset the environment");
    assert!(g.excursion.is_none() && !g.fleet.active());
}

#[test]
fn spoken_ambiguous_phrases_reach_the_architect_together() {
    let mut g = scene(SEED);
    g.enable_frame();
    descend(&mut g, 0);
    let before = g.mood.clone();
    for s in [
        "After I cross the portal twice",
        "After I go through the portal 3 times",
        "After I cross the portal -1 times lights out",
        "After I cross the portal 2.5 times lights out",
        "Hold the train on the street, please",
        "When Ada arrives, dim the lights",
        "When the train arrives, make it snow",
        "Make a delayed train on the street",
        "Hold the train on the street",
        "Don't fold the city",
        "When the fold starts, make it snow",
        "After the next lap, turn on the lights",
        "After -2 portal crossings, make it snow",
        "After 2.8 laps, lights out",
        "Build stairs and make a ruby storm",
        "Reset the environment and hold the train",
        "Fold the city and make it snow when the fold settles",
        "After lap 1, lights out and after lap 2, snow",
        "Lights out after two portal crossings and snow after one lap",
        "Hold the train after the fold settles and release the train after two laps",
        "When the fold settles, don't change gravity",
        "Make it snow when I cross the portal unless I jump",
    ] {
        assert!(g.queue_request(s, false).is_none(), "queue: {s}");
        assert!(g.quick_effect(s).is_none(), "quick: {s}");
    }
    assert!(g.queue.is_empty() && g.mood == before);
    assert_eq!(g.contract().unwrap().platform_seconds(), Some(210));
    for bad in [
        "After 0 laps, make it snow",
        "After zero portal crossings, lights out",
        "After lap 2, time 4x",
    ] {
        assert!(g.queue_request(bad, true).unwrap().is_err(), "{bad}");
    }
    assert!(g.queue.is_empty());
}
#[test]
fn spoken_reserves_one_unfamiliar_effect_at_submission() {
    let mut g = scene(SEED);
    g.crossings = 3;
    let receipt = g
        .queue_request("After one portal crossing, cut the Ballroom power", false)
        .unwrap()
        .unwrap();
    assert!(receipt.contains("Preparing"), "{receipt}");
    let (id, action, _) = g.queue.unprepared().unwrap();
    assert_eq!(action, "cut the Ballroom power");
    g.crossings += 1;
    g.run_queue();
    g.prepare_job(id, "w.dark=true", 0).unwrap();
    g.run_queue();
    assert!(g.queue.is_empty() && g.mood.dark);
}
