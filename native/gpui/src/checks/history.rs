use super::*;
use crate::{construction::Stage, photograph::Film};

fn ask(g: &mut Game, text: &str) -> anyhow::Result<String> {
    g.quick_effect(text)
        .unwrap_or_else(|| panic!("Expected a local command: {text}"))
}

#[test]
fn generic_undo_and_explicit_removal_restore_different_edits() {
    let mut g = scene(SEED);
    let initial = g.mood.clone();
    edit(&mut g, "removeProp('piano',-3,-6)");
    let minus_piano = g.mood.clone();
    edit(&mut g, "sky({aurora:1.5});sculpt(5,-54,14,11)");
    let view = g.mood.clone();
    ask(&mut g, "Please undo that.").unwrap();
    assert_eq!(g.mood, minus_piano);
    ask(&mut g, "redo").unwrap();
    assert_eq!(g.mood, view);
    ask(&mut g, "undo removal").unwrap();
    assert!(g.mood.props.contains(&initial.props[0]));
    assert_eq!(g.mood.environment, view.environment);
    ask(&mut g, "undo").unwrap();
    assert_eq!(g.mood, view);
    ask(&mut g, "undo").unwrap();
    ask(&mut g, "undo").unwrap();
    assert_eq!(g.mood, initial);
}

#[test]
fn blocked_replays_keep_their_place_and_recheck_the_current_cast() {
    let mut g = scene(613998);
    let garage = vec2(-6., 13.5);
    let start = vec2(-6., 10.);
    g.camera.p = start;
    edit(&mut g, "alter('car.1',{lift:2.5}); sky({stars:3})");
    let before = g.mood.clone();
    let revision = g.hotel.revision;
    g.camera.p = garage;
    assert!(ask(&mut g, "undo").is_err());
    assert_eq!(g.camera.p, garage);
    assert_eq!(g.mood, before);
    assert_eq!(g.hotel.revision, revision);
    g.camera.p = start;
    let previous = g.people[1].pos;
    g.people[1].pos = garage;
    assert!(ask(&mut g, "undo").is_err());
    assert_eq!(g.people[1].pos, garage);
    g.people[1].pos = previous;
    ask(&mut g, "undo").unwrap();
    assert!(!g.nav.player(garage, 0.));
    ask(&mut g, "redo").unwrap();
    assert!(g.nav.player(garage, 0.));
    assert_eq!(g.mood, before);
}

#[test]
fn occupied_landmark_redo_does_not_move_the_walker() {
    let mut g = scene(613998);
    edit(
        &mut g,
        "landscape({relief:0,river:0,town:0,forest:0,rocks:0,water:-10});roam(0,-50)",
    );
    edit(
        &mut g,
        "landmark('Block',0,-50,1,[box('stone',[0,1.5,0],[3,3,3],0)])",
    );
    ask(&mut g, "undo").unwrap();
    edit(&mut g, "roam(0,-50)");
    assert!(ask(&mut g, "redo").is_err());
    assert_eq!(g.viewpoint().p, vec2(0., -50.));
    assert!(g.mood.environment.landscape.landmarks.is_empty());
    edit(&mut g, "roam(6,-50)");
    ask(&mut g, "redo").unwrap();
    assert_eq!(g.viewpoint().p, vec2(6., -50.));
    assert_eq!(g.mood.environment.landscape.landmarks.len(), 1);
}

#[test]
fn mixed_actions_report_scenery_only_and_preserve_the_live_layer() {
    let mut g = scene(SEED);
    g.enable_frame();
    let hotel = g.mood.clone();
    edit(&mut g, "sky({stars:2})");
    descend(&mut g, 0);
    assert!(ask(&mut g, "undo").is_err());
    let rail = g.mood.clone();
    edit(&mut g, "sky({stars:4});jamCamera();delayTrain(23)");
    edit(&mut g, "inSeconds(4,'sky({aurora:1})')");
    g.evidence("clue", "The shutter stuck.".into());
    advance(&mut g, 1.);
    let departure = g.contract().unwrap().platform_seconds();
    let time = g.time();
    let p = g.camera.p;
    let answer = ask(&mut g, "undo").unwrap();
    assert!(answer.contains("only the scenery"), "{answer}");
    assert_eq!(g.results().next().unwrap().stage, Stage::Partial);
    assert_eq!(g.results().next().unwrap().action, answer);
    assert_eq!(g.mood, rail);
    assert_eq!(g.set.film, Film::Jammed);
    assert!(g.opened.contains("clue"));
    assert_eq!((g.camera.p, g.time()), (p, time));
    edit(&mut g, "reloadCamera()");
    ask(&mut g, "redo").unwrap();
    assert_eq!(g.mood.environment.sky.stars, 4.);
    assert_eq!(g.set.film, Film::Ready);
    assert_eq!(g.contract().unwrap().platform_seconds(), departure);
    assert!(!g.queue.is_empty());
    advance(&mut g, 3.1);
    assert_eq!(g.mood.environment.sky.aurora, 1.);
    ask(&mut g, "undo").unwrap();
    assert!(g.queue.is_empty());
    assert_eq!(g.mood.environment.sky.stars, 4.);
    g.wake().unwrap();
    ask(&mut g, "undo").unwrap();
    assert_eq!(g.mood, hotel);
}

#[test]
fn actions_do_not_undo_older_objects_or_close_the_live_balcony() {
    let mut g = scene(SEED);
    edit(&mut g, "w.balcony=true; sky({stars:3})");
    edit(&mut g, "stage('dance')");
    advance(&mut g, 9.);
    assert_eq!(phase(&g), Phase::Live);
    let now = g.director.current.as_ref().unwrap().clock;
    assert!(ask(&mut g, "undo").is_err());
    assert!(ask(&mut g, "undo and jam the camera").is_err());
    assert_eq!(g.set.film, Film::Ready);
    assert_eq!(g.mood.environment.sky.stars, 3.);
    ask(&mut g, "undo scenery").unwrap();
    assert_eq!(g.mood.environment.sky.stars, 1.);
    assert!(g.mood.balcony);
    assert_eq!(g.director.current.as_ref().unwrap().clock, now);
    assert_eq!(phase(&g), Phase::Live);
}

#[test]
fn bounded_history_skips_no_ops_and_only_real_edits_branch() {
    let mut g = scene(613998);
    for i in 2..=15 {
        edit(&mut g, &format!("sky({{moon:{i}}})"));
    }
    for _ in 0..12 {
        ask(&mut g, "undo").unwrap();
    }
    assert!(ask(&mut g, "undo").is_err());
    assert_eq!(g.mood.environment.sky.moon, 3.);
    let before = g.mood.clone();
    for code in [
        "sky({moon:3})",
        "sky({moon:50})",
        "alter('car.1',{hidden:false,lift:0,scale:1})",
        "removeProp('piano',-3,-6);undoRemoval()",
        "styleProp('tree',5,-12,{lift:0,scale:1})",
    ] {
        assert!(g.rule(code, 0).is_err(), "{code}");
        assert_eq!(g.mood, before);
    }
    ask(&mut g, "redo").unwrap();
    assert_eq!(g.mood.environment.sky.moon, 4.);
    edit(
        &mut g,
        "craft('column',-6,10,[box('stone',[0,1,0],[1,2,1])])",
    );
    assert!(ask(&mut g, "redo").is_err());
    assert!(!g.nav.player(vec2(-6., 10.), 0.));
    ask(&mut g, "undo").unwrap();
    assert!(g.nav.player(vec2(-6., 10.), 0.));
}
