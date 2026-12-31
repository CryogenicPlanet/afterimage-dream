use super::*;
use crate::studies::available;
fn layer(depth: usize) -> Game {
    let mut g = Game::new(613998).unwrap();
    if depth > 0 {
        g.enable_frame();
    }
    g.start();
    for &(who, range) in [(0, 2.3), (2, 1.65)].iter().take(depth) {
        let p = g.people[who].pos;
        g.camera.p = p + vec2(0., range);
        g.camera.yaw = 0.;
        g.camera.pitch = 0.;
        g.enter_dream().unwrap();
        advance(&mut g, 1.);
    }
    g
}

fn ask(g: &mut Game, words: &str) {
    assert!(
        g.queue_request(words, true).is_none(),
        "Mistook {words} for a cue"
    );
    g.quick_effect(words)
        .unwrap_or_else(|| panic!("No offline recipe for {words}"))
        .unwrap_or_else(|e| panic!("{words} failed in {:?}: {e:#}", g.set.depth));
    advance(g, 0.5);
}

#[test]
fn every_offered_page_is_a_real_playable_request() {
    let mut errors = vec![];
    for depth in 0..3 {
        let pages = available(&layer(depth)).collect::<Vec<_>>();
        for s in pages {
            let mut g = layer(depth);
            let words = s.request;
            let before = (g.mood.environment.clone(), g.mood.water.clone());
            let picture = image::load_from_memory(s.picture).unwrap();
            assert_eq!((picture.width(), picture.height()), (640, 360));
            let request = g
                .queue_request(words, true)
                .or_else(|| g.quick_effect(words));
            match request {
                None => errors.push(format!("{depth} {words}: missing offline recipe")),
                Some(Err(e)) => errors.push(format!("{depth} {words} failed: {e:#}")),
                Some(Ok(_)) => {
                    advance(&mut g, 0.5);
                    if (&g.mood.environment, &g.mood.water) == (&before.0, &before.1) {
                        errors.push(format!("{depth} {words}: no change"))
                    }
                }
            }
        }
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[test]
fn gallery_pieces_can_share_a_room_and_be_undone_independently() {
    let mut g = layer(0);
    for (i, name) in [
        "Water music",
        "The clockwork nautilus",
        "The moving aperture",
        "The fourth lantern",
    ]
    .iter()
    .enumerate()
    {
        let next = available(&g).find(|s| s.title == *name).unwrap();
        ask(&mut g, next.request);
        let env = &g.mood.environment;
        eprintln!("{name} {} bytes", serde_json::to_vec(env).unwrap().len());
        assert_eq!(env.motion.len(), i + 1);
    }
    let all = g.mood.environment.clone();
    g.replay_edit(false, true).unwrap();
    assert_eq!(g.mood.environment.motion.len(), 3);
    g.replay_edit(true, true).unwrap();
    assert_eq!(g.mood.environment, all);
}

const JEWEL: &str = include_str!("../studies/afterlight.js");
const ECLIPSE: &str = include_str!("../studies/eclipse.js");

fn frames(g: &mut Game, n: u32) {
    for _ in 0..n {
        g.tick();
    }
}
#[test]
fn moving_seams_require_clear_uninterrupted_sight() {
    let mut g = layer(0);
    let clue = g.dream.mission().alignment_clue.as_deref().unwrap();
    g.rule(JEWEL, 2).unwrap();
    assert!(!g.opened.contains(clue));
    assert_eq!(g.queue.ids().len(), 1);
    // Walking past, looking away or being above the mark can't solve it.
    g.camera.p = vec2(1.48, 4.38);
    g.camera.pitch = 0.;
    g.camera.yaw = 0.;
    frames(&mut g, 27);
    assert!(!g.queue.is_empty());
    g.camera.p.x = 1.34;
    g.camera.yaw = 0.43;
    frames(&mut g, 27);
    assert!(!g.queue.is_empty());
    g.camera.yaw = 0.;
    frames(&mut g, 12);
    assert!(!g.queue.is_empty());
    let old = g.people[0].pos;
    g.people[0].pos = vec2(1.34, 4.02);
    frames(&mut g, 1);
    g.people[0].pos = old;
    frames(&mut g, 9);
    assert!(!g.queue.is_empty(), "A guest should interrupt the solution");
    assert!(!g.opened.contains(clue));
    frames(&mut g, 6);
    assert!(g.opened.contains(clue));
    let note = g.dream.fill(&g.dream.mission().clues[clue]);
    assert!(g.notes.contains(&note));
    assert!(g.inspect(clue));
    assert_eq!(g.notes.iter().filter(|s| **s == note).count(), 1);
    assert!(
        g.queue.is_empty(),
        "Standing at the marker should solve the jewel"
    );
    assert!(g.mood.news.contains("gold"));
    let solved = g.mood.environment.clone();
    frames(&mut g, 65);
    assert_eq!(g.mood.environment, solved);
}
#[test]
fn viewpoint_is_insufficient_if_the_geometry_has_been_edited() {
    let mut g = layer(0);
    g.rule(JEWEL, 2).unwrap();
    g.camera.p = vec2(1.34, 4.38);
    g.camera.yaw = 0.;
    g.camera.pitch = 0.;
    g.rule("retime('Afterlight',{yaw:20})", 0).unwrap();
    frames(&mut g, 47);
    assert!(!g.queue.is_empty());
    g.rule("retime('Afterlight',{yaw:0})", 0).unwrap();
    frames(&mut g, 23);
    assert!(g.queue.is_empty());
}
#[test]
fn two_breathing_moons_solve_from_a_different_angle() {
    let mut g = layer(0);
    g.rule(ECLIPSE, 2).unwrap();
    frames(&mut g, 40);
    assert_eq!(g.mood.time_scale, 1.);
    g.camera.p = vec2(3., 4.);
    g.camera.yaw = std::f32::consts::FRAC_PI_4;
    g.camera.pitch = (1.42f32 / 18_f32.sqrt()).atan();
    frames(&mut g, 24);
    assert_eq!(g.mood.time_scale, 0.5, "camera {:?}", g.camera.p);
}
#[test]
fn malformed_alignments_cannot_reserve_a_queue_slot_or_change_the_room() {
    for js in [
        "onAlign('absent',[1,1,1],[0,1,1],[[[0,0,0],[1,0,0]]],'w.dark=true')",
        "onAlign('absent',[1,1],[1,1],[],'w.dark=true')",
    ] {
        let mut g = layer(0);
        let before = g.mood.clone();
        assert!(g.rule(&format!("w.gravity=.3;{js}"), 0).is_err());
        assert_eq!(g.mood, before);
        assert!(g.queue.is_empty());
    }
}

#[test]
fn live_flight_needs_a_route_and_independently_rotating_gears() {
    let mut g = layer(0);
    let request = "Send a machine slowly back and forth above the aisle, gears turning in opposite directions";
    let code = "animate('Alarm',[gears('gold',[-.3,0,0],[.3,0,0],{spin:23})],[0,0,2],{travel:'shuttle',lift:3.2,speed:.28,solid:false,face:false})";
    // Regression: a live turn used a single point and claimed it was flying.
    let broken = code.replace(
        "gears('gold',[-.3,0,0],[.3,0,0],{spin:23})",
        "joint([oval('gold',[0,0,0],[.4,.4,.3])],{spin:23})",
    );
    let prior = g.mood.clone();
    assert!(
        g.execute_rule(&broken, 1, Some(request))
            .unwrap_err()
            .to_string()
            .contains("opposing")
    );
    assert_eq!(g.mood, prior);
    g.execute_rule(code, 1, Some(request)).unwrap();
    let before = g.fleet.summary()[0].clone();
    assert_eq!(before["route"], "aisle");
    frames(&mut g, 60);
    assert_ne!(before["position"], g.fleet.summary()[0]["position"]);
    g.rule("clearMotion()", 0).unwrap();
    g.execute_rule(code, 1, Some("Hold the machine still in this aisle"))
        .unwrap();
    assert_eq!(g.fleet.summary()[0]["route"], "points");
    assert_eq!(g.fleet.summary()[0]["speed"], 0.);
}

#[test]
fn undo_rearms_only_an_unsolved_attached_cue() {
    let mut g = layer(0);
    g.rule(JEWEL, 2).unwrap();
    let ids = g.queue.ids();
    g.camera.p = vec2(1.34, 4.38);
    g.camera.pitch = 0.;
    g.camera.yaw = 0.;
    frames(&mut g, 12);
    g.replay_edit(false, true).unwrap();
    assert!(g.queue.is_empty());
    g.replay_edit(true, true).unwrap();
    assert_eq!(g.queue.ids(), ids);
    frames(&mut g, 6);
    assert!(
        !g.queue.is_empty(),
        "Do not accumulate time looking at a missing jewel"
    );
    g.rule("eraseMotion('Afterlight')", 0).unwrap();
    assert!(g.queue.is_empty());
    g.replay_edit(false, true).unwrap();
    frames(&mut g, 15);
    assert!(g.queue.is_empty() && g.mood.news.contains("gold"));
    g.replay_edit(false, true).unwrap();
    assert!(
        g.queue.is_empty(),
        "Undoing a one-shot reward must not repeat it"
    );
}
#[test]
fn a_missing_puzzle_does_not_consume_queue_capacity() {
    let mut g = layer(0);
    g.rule(JEWEL, 2).unwrap();
    g.rule("clearMotion()", 1).unwrap();
    g.rule("for(let i=0;i<8;i++)inSeconds(i+1,'w.dark=true')", 0)
        .unwrap();
    assert_eq!(g.queue.ids().len(), 8);
    let before = g.mood.clone();
    assert!(
        g.replay_edit(false, true)
            .unwrap_err()
            .to_string()
            .contains("queue")
    );
    assert_eq!(g.mood, before);
    g.clear_queue(0);
    g.replay_edit(false, true).unwrap();
    assert_eq!(g.mood.environment.motion.len(), 1);
    assert!(
        g.queue.is_empty(),
        "Explicitly cleared cues must stay cleared"
    );
}
#[test]
fn moving_parts_explain_material_and_profile_errors() {
    let mut g = layer(0);
    let construct =
        |part: &str| format!("animate('Test',[{part}],[0,3,0],{{solid:false,ground:false}})");
    let msg = g
        .rule(&construct("oval('mythril',[0,0,0],[.23,.24,.26])"), 0)
        .unwrap_err()
        .to_string();
    assert!(msg.contains("mythril") && msg.contains("part 1"), "{msg}");
    let msg = g
        .rule(
            &construct("turn('amber',[[0,0],[.52,.32],[-.3,.4],[0,1]])"),
            0,
        )
        .unwrap_err()
        .to_string();
    assert!(msg.contains("nonnegative"), "{msg}");
    g.rule(
        &construct("turn('amber',[[0,0],[.52,.32],[.3,.55],[0,1],[-.3,.55],[-.52,.32],[0,0]])"),
        0,
    )
    .unwrap();
    let a = g.mood.environment.clone();
    g.rule("clearMotion()", 0).unwrap();
    g.rule(
        &construct("turn('amber',[[0,0],[.52,.32],[.3,.55],[0,1]])"),
        0,
    )
    .unwrap();
    assert_eq!(a, g.mood.environment);
}

#[test]
fn a_socket_alignment_observes_the_rendered_anchor_and_drops_replaced_seams() {
    let mut g = layer(0);
    let script = r#"
        animate("Seam",[
            socket([0,1.63,0],rod("gold",[[0,0,0],[.3,0,0]],.04)),
            joint(rod("gold",[[0,1.63,1],[.2,1.63,1]],.04))
        ],[0,4.5],{ground:false,face:false,solid:false});
        onAlign("Seam",[0,1.63,7.5],[0,1.63,4.5],[[[0,0,0],[1,0,0]]],"timeScale(.5)")
    "#;
    g.rule(&script.replace("socket([0,", "socket([.52,"), 0)
        .unwrap();
    frames(&mut g, 26);
    assert_eq!(g.queue.ids(), [1]);
    assert_eq!(g.mood.time_scale, 1.);
    g.rule(script, 0).unwrap();
    assert_eq!(g.queue.ids(), [2]);
    frames(&mut g, 26);
    assert!(g.queue.is_empty());
    assert_eq!(g.mood.time_scale, 0.5);
}

#[test]
fn replacement_with_the_same_pin_indices_restarts_the_hold_and_retires_the_old_reward() {
    let mut g = layer(0);
    let original = r#"animate("Test",[joint(rod("gold",[[0,1.63,0],[.3,1.63,0]],.04)),joint(rod("gold",[[0,1.63,1],[.2,1.63,1]],.04))],[0,4.5],{ground:false,face:false,solid:false});onAlign("Test",[0,1.63,7.5],[0,1.63,4.5],[[[0,0,0],[1,0,0]]],"w.gravity*=.5")"#;
    g.rule(original, 0).unwrap();
    let before = g.mood.clone();
    assert!(
        g.rule(original, 0)
            .unwrap_err()
            .to_string()
            .contains("already armed")
    );
    assert_eq!(g.queue.ids(), [1]);
    frames(&mut g, 10);
    let second = original
        .replace(".3,1.63,0", "0,1.93,0")
        .replace(".2,1.63,1", "0,1.83,1")
        .replace("w.gravity*=.5", "timeScale(.5)");
    g.rule(&second, 0).unwrap();
    assert_eq!(g.queue.ids(), [2]);
    assert_eq!(g.mood.gravity, before.gravity);
    frames(&mut g, 7);
    assert_eq!(g.mood.time_scale, 1.);
    g.replay_edit(false, true).unwrap();
    assert_eq!(g.queue.ids(), [1]);
    g.replay_edit(true, true).unwrap();
    assert_eq!(g.queue.ids(), [2]);
    frames(&mut g, 20);
    assert!(g.queue.is_empty());
    assert_eq!((g.mood.gravity, g.mood.time_scale), (before.gravity, 0.5));
}

#[test]
fn undo_owns_the_study_jobs_but_no_other_timers_and_redo_resumes_remaining_duration() {
    let mut g = layer(2);
    let request = "Light the negative with a lap of the clock";
    g.rule("inSeconds(20,'announce(\"independent\")')", 0)
        .unwrap();
    g.quick_effect(request).unwrap().unwrap();
    frames(&mut g, 22);
    assert_eq!(g.queue.ids(), [1, 2, 3, 4, 5, 6]);
    g.replay_edit(false, true).unwrap();
    assert_eq!(g.queue.ids(), [1]);
    frames(&mut g, 90);
    g.replay_edit(true, true).unwrap();
    frames(&mut g, 34);
    assert_eq!(g.queue.ids(), [1, 2, 3, 4, 5, 6]);
    frames(&mut g, 6);
    assert_eq!(g.queue.ids(), [1, 3, 4, 5, 6]);
    g.replay_edit(false, true).unwrap();
    assert_eq!(g.queue.ids(), [1]);
    g.replay_edit(true, true).unwrap();
    assert_eq!(g.queue.ids(), [1, 3, 4, 5, 6]);
    g.replay_edit(false, true).unwrap();
    g.quick_effect(request).unwrap().unwrap();
    assert_eq!(g.queue.ids(), [1, 7, 8, 9, 10, 11]);
}

#[test]
fn repeating_a_built_lift_keeps_one_pair_of_owned_clocks() {
    let mut g = layer(0);
    for _ in 0..5 {
        ask(&mut g, "Build the fifth lift with two clocks");
        assert_eq!(g.queue.ids(), [1, 2]);
    }
    g.replay_edit(false, true).unwrap();
    assert!(g.queue.is_empty());
    g.replay_edit(true, true).unwrap();
    assert_eq!(g.queue.ids().len(), 2);
}

#[test]
fn rebuilding_the_lift_does_not_fill_the_queue() {
    let mut g = layer(0);
    for _ in 0..8 {
        ask(&mut g, "Build the fifth lift with two clocks");
        assert_eq!(g.queue.ids().len(), 2);
        g.replay_edit(false, true).unwrap();
        assert!(g.queue.is_empty());
    }
    g.clear_queue(0);
    g.replay_edit(true, true).unwrap();
    assert!(g.queue.is_empty());
}

#[test]
fn invalid_queued_layer_edit_never_commits_the_setup() {
    for depth in [1, 2] {
        let mut g = layer(depth);
        let before = g.mood.clone();
        for op in ["mezzanine(true)", "create('gift',90,80)"] {
            let result = g.rule(
                &format!("timeScale(.5);inSeconds(1,\"{op};w.gravity=.25\")"),
                0,
            );
            assert!(result.is_err(), "{op}");
            assert_eq!(g.mood, before);
            assert!(g.queue.is_empty());
        }
    }
}

#[test]
fn reentering_and_removing_the_lift_preserve_the_right_clocks() {
    let mut g = layer(0);
    let request = "Build the fifth lift with two clocks";
    ask(&mut g, request);
    assert!(g.return_inside());
    ask(&mut g, request);
    assert!(g.excursion.as_ref().and_then(|e| e.lift()).is_some());
    assert_eq!(g.queue.ids(), [1, 2]);
    assert!(g.return_inside());
    g.rule("clearLift()", 0).unwrap();
    assert!(g.queue.is_empty());
    g.replay_edit(false, true).unwrap();
    assert_eq!(g.queue.ids(), [1, 2]);
    g.replay_edit(true, true).unwrap();
    ask(&mut g, request);
    assert_eq!(g.queue.ids(), [3, 4]);
}

#[test]
fn a_replacement_on_the_alignment_tick_cannot_claim_the_old_jewel() {
    let mut g = layer(0);
    g.rule(r#"inSeconds(1,"animate('Afterlight',[gears('gold',[-.3,0,0],[.3,0,0],{spin:23})],[0,0,2],{solid:false,face:false})")"#, 0).unwrap();
    g.rule(JEWEL, 2).unwrap();
    frames(&mut g, 45);
    g.camera.p = vec2(1.34, 4.38);
    g.camera.pitch = 0.;
    g.camera.yaw = 0.;
    frames(&mut g, 15);
    assert!(g.queue.is_empty());
    assert!(!g.mood.news.contains("turns to gold"));
    g.replay_edit(false, true).unwrap();
    assert_eq!(g.queue.ids(), [2]);
    frames(&mut g, 12);
    assert_eq!(g.queue.ids(), [2]);
    frames(&mut g, 3);
    assert!(g.mood.news.contains("turns to gold"));
}
