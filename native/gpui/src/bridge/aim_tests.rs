use super::*;
use glam::vec2;
use std::f32::consts::PI;

const ARCH: Channel = Channel::Architect;

// Hold one synthetic turn open while the player submits other requests.
fn busy() -> (Game, Company, Receiver<Value>, mpsc::Sender<Value>) {
    let mut g = Game::new(613998).unwrap();
    g.start();
    let mut c = Company::new(&Resources::locate().unwrap(), false);
    let (session, sent, reply) = pipe();
    c.sessions.insert((0, ARCH), session);
    c.ask(&mut g, ARCH, "Describe the room", false);
    sent.try_recv().unwrap();
    (g, c, sent, reply)
}

fn prompt(sent: &Receiver<Value>) -> (String, Value) {
    let text = sent.try_recv().unwrap()["text"]
        .as_str()
        .unwrap()
        .to_owned();
    let brief = serde_json::Deserializer::from_str(text.split_once("World ").unwrap().1)
        .into_iter::<Value>()
        .next()
        .unwrap()
        .unwrap();
    (text, brief)
}

fn car(g: &mut Game) {
    g.camera.p = vec2(-6., 10.);
    g.camera.yaw = PI;
    g.camera.pitch = -0.27;
}

#[test]
fn backlog_preserves_each_pointer_but_refreshes_the_world_and_unrelated_turns() {
    let (mut g, mut c, sent, reply) = busy();
    car(&mut g);
    c.ask(&mut g, ARCH, "Make THAT car silver!", false);
    c.ask(&mut g, ARCH, "Change the sky to lavender", false);
    // The first car also moves off the original ray before dispatch.
    g.rule("w.dark=true;alter('car.1',{lift:2.5})", 0).unwrap();
    g.camera.p.x = -12.;
    g.camera.pitch = -0.31;
    reply.send(json!({"done":true})).unwrap();
    c.poll(&mut g);
    let (text, brief) = prompt(&sent);
    assert!(text.contains("Player x=-6 z=10,"));
    assert_eq!(brief["aimedFixture"], "car.1");
    assert_eq!(brief["view"]["pitch"], -15.5);
    assert_eq!(brief["dark"], true);
    assert_eq!(brief["fixes"]["car.1"]["lift"], 2.5);
    reply.send(json!({"done":true})).unwrap();
    c.poll(&mut g);
    let (text, brief) = prompt(&sent);
    assert!(text.contains("Player x=-12 z=10,"));
    assert_eq!(brief["aimedFixture"], "car.2");
    assert_eq!(g.camera.p, vec2(-12., 10.));
}

#[test]
fn scheduled_pointing_follows_a_moved_house_but_rejects_its_removal_at_release() {
    let (mut g, mut c, sent, reply) = busy();
    g.camera.p = vec2(1., -16.6);
    g.camera.yaw = 0.;
    g.camera.pitch = 0.;
    let initial: Value = serde_json::from_str(&g.world_brief()).unwrap();
    let id = initial["aimedOutside"].as_str().unwrap();
    c.ask(
        &mut g,
        ARCH,
        "In two seconds, tint this building red",
        false,
    );
    g.rule(&format!("outside('{id}',{{lift:23}})"), 0).unwrap();
    g.camera.yaw = PI;
    reply.send(json!({"done":true})).unwrap();
    c.poll(&mut g);
    let (text, brief) = prompt(&sent);
    assert!(text.contains("queued action #1"));
    assert_eq!(brief["aimedOutside"], id);
    let rule = format!("outside('{id}',{{color:0xff0000}})");
    reply.send(json!({"action":"rewrite","code":rule})).unwrap();
    reply.send(json!({"done":true})).unwrap();
    c.poll(&mut g);
    assert_eq!(sent.try_recv().unwrap()["ok"], true);
    g.rule(&format!("outside('{id}',{{hidden:true}})"), 0)
        .unwrap();
    let old = g.mood.environment.clone();
    g.advance(2.1);
    assert!(g.queue.is_empty());
    assert_eq!(g.mood.environment, old);
    assert!(g.dialogue.context(ARCH).contains("original target"));
}

#[test]
fn projected_terrain_point_survives_a_return_inside() {
    let (mut g, mut c, sent, reply) = busy();
    g.rule(
        "landscape({relief:0,river:0,town:0,forest:0,rocks:0,water:-10});roam(0,-40)",
        0,
    )
    .unwrap();
    let camera = &mut g.excursion.as_mut().unwrap().camera;
    camera.pitch = -0.65;
    camera.yaw = 0.;
    let initial: Value = serde_json::from_str(&g.world_brief()).unwrap();
    assert!(initial["view"]["terrainHitXYZ"].is_array());
    c.ask(&mut g, ARCH, "Build a hill where I’m pointing", false);
    assert!(g.return_inside());
    reply.send(json!({"done":true})).unwrap();
    c.poll(&mut g);
    let (text, brief) = prompt(&sent);
    assert!(text.contains("Player x=0 z=-40,"));
    assert_eq!(
        brief["view"]["terrainHitXYZ"],
        initial["view"]["terrainHitXYZ"]
    );
    assert_eq!(brief["view"]["projected"], true);
    assert!(brief["projected"].is_null());
    assert!(g.excursion.is_none());
}

#[test]
fn pointed_plan_can_restore_what_it_hid_but_cannot_erase_a_later_change() {
    for intervening_edit in [false, true] {
        let (mut g, mut c, sent, reply) = busy();
        car(&mut g);
        c.ask(
            &mut g,
            ARCH,
            "Hide that car now and bring it back in five seconds",
            false,
        );
        reply.send(json!({"done":true})).unwrap();
        c.poll(&mut g);
        assert_eq!(prompt(&sent).1["aimedFixture"], "car.1");
        let code = r#"alter('car.1',{hidden:true});inSeconds(5,"restoreFixture('car.1')")"#;
        reply
            .send(json!({"action":"rewrite","code":code,"weight":1}))
            .unwrap();
        reply.send(json!({"done":true})).unwrap();
        c.poll(&mut g);
        let receipt = sent.try_recv().unwrap();
        assert_eq!(receipt["ok"], true, "{receipt}");
        assert!(g.hotel.fixtures.get("car.1").unwrap().hidden());
        g.camera.p.x = -12.;
        g.advance(4.8);
        assert!(g.hotel.fixtures.get("car.1").unwrap().hidden());
        if intervening_edit {
            g.rule("alter('car.1',{hidden:false,color:0xa04d33})", 0)
                .unwrap();
        }
        g.advance(0.4);
        assert!(g.queue.is_empty());
        let car = g.hotel.fixtures.get("car.1").unwrap();
        assert!(!car.hidden());
        assert_eq!(car.patch.color, intervening_edit.then_some(0xa04d33));
        assert!(!g.hotel.fixtures.get("car.2").unwrap().hidden());
    }
}

#[test]
fn deleted_targets_skip_both_queues_and_do_not_block_later_commands() {
    let (mut g, mut c, sent, reply) = busy();
    car(&mut g);
    c.ask(&mut g, ARCH, "Make this car silver", false);
    c.ask(&mut g, ARCH, "In 5 seconds, shrink that car", false);
    c.ask(&mut g, ARCH, "lights out", false);
    g.rule("alter('car.1',{hidden:true})", 0).unwrap();
    g.camera.p.x = -12.;
    reply.send(json!({"done":true})).unwrap();
    c.poll(&mut g);
    assert!(!g.mood.dark && g.queue.is_empty());
    assert!(
        g.dialogue
            .history
            .iter()
            .any(|h| h.question.contains("silver") && h.said.contains("original target"))
    );
    assert!(prompt(&sent).0.contains("lights out"));
    reply
        .send(json!({"action":"rewrite","code":"w.dark=true"}))
        .unwrap();
    reply.send(json!({"done":true})).unwrap();
    c.poll(&mut g);
    assert!(g.mood.dark);
    assert_eq!(sent.try_recv().unwrap()["ok"], true);
    assert!(sent.try_recv().is_err());
}

#[test]
fn disconnected_local_spawn_uses_the_original_view_and_live_clearance() {
    let (mut g, mut c, _sent, reply) = busy();
    let request = "summon a lantern in front of me";
    let planned = |g: &Game| {
        let (code, _) = g.local_rule(request, None).unwrap().unwrap();
        crate::data::Change::parse(&g.mood, &code)
            .unwrap()
            .w
            .props
            .pop()
            .unwrap()
    };
    let wanted = planned(&g);
    c.ask(&mut g, ARCH, request, false);
    g.camera.p = vec2(0., -3.);
    g.camera.yaw = PI;
    assert_ne!(planned(&g), wanted);
    drop(reply);
    c.poll(&mut g);
    assert_eq!(g.mood.props.last(), Some(&wanted));
}

#[test]
fn a_deleted_prop_cannot_redirect_a_late_tool_to_another_copy() {
    let (mut g, mut c, sent, reply) = busy();
    g.rule("create('obelisk',0,-3);create('obelisk',0,0)", 0)
        .unwrap();
    g.camera.p = vec2(0., 2.);
    g.camera.yaw = 0.;
    g.camera.pitch = 0.;
    c.ask(&mut g, ARCH, "Remove that obelisk", false);
    g.camera.yaw = PI;
    reply.send(json!({"done":true})).unwrap();
    c.poll(&mut g);
    assert_eq!(
        prompt(&sent).1["aimedProp"],
        json!({"name":"obelisk","x":0,"z":0})
    );
    g.rule("removeProp('obelisk',0,0)", 0).unwrap();
    let remaining = g.mood.props.clone();
    reply
        .send(json!({"action":"rewrite","code":"removeProp('obelisk',0,0)"}))
        .unwrap();
    reply.send(json!({"done":true})).unwrap();
    c.poll(&mut g);
    assert_eq!(sent.try_recv().unwrap()["ok"], false);
    assert_eq!(g.mood.props, remaining);
}

#[test]
fn the_settled_gift_wins_over_the_obelisk_behind_it() {
    let (mut g, mut c, sent, reply) = busy();
    g.rule("create('obelisk',0,-3);create('gift',0,0)", 0)
        .unwrap();
    g.advance(1.2);
    let center = g.world.bodies.last().unwrap().pose.w_axis.truncate();
    assert!(center.y < 0.6, "the gift should have fallen");
    g.camera.p = vec2(center.x, center.z + 2.);
    g.camera.yaw = 0.;
    g.camera.pitch = (center.y - g.camera.eye).atan2(2.);
    c.ask(&mut g, ARCH, "Move that gift", false);
    // At eye level the gift is no longer there. The old ray still identifies it.
    g.camera.pitch = 0.;
    let now: Value = serde_json::from_str(&g.world_brief()).unwrap();
    assert_eq!(now["aimedProp"]["name"], "obelisk");
    reply.send(json!({"done":true})).unwrap();
    c.poll(&mut g);
    // Resolve the original aim to the real resting position, including the
    // small horizontal drift that happens while a rigid body settles.
    let target = &prompt(&sent).1["aimedProp"];
    assert_eq!(target["name"], "gift");
    assert_eq!(target["x"].as_f64().unwrap() as f32, center.x);
    assert_eq!(target["z"].as_f64().unwrap() as f32, center.z);
}

#[test]
fn a_pointed_candle_is_not_the_nearest_at_dispatch_or_release() {
    for timed in [false, true] {
        let (mut g, mut c, sent, reply) = busy();
        g.rule("create('candelabra',0,-2);create('candelabra',0,0)", 0)
            .unwrap();
        g.camera.p = vec2(0., 1.);
        g.camera.eye = crate::dynamics::Stand::solid(glam::Vec2::ZERO).center.y;
        g.camera.pitch = 0.;
        g.camera.yaw = 0.;
        let request = if timed {
            "In 1 second, tip that candle"
        } else {
            "Tip the candle I'm facing"
        };
        c.ask(&mut g, ARCH, request, false);
        g.camera.p = vec2(0., -3.);
        reply.send(json!({"done":true})).unwrap();
        c.poll(&mut g);
        assert_eq!(
            prompt(&sent).1["aimedProp"],
            json!({"name":"candelabra","x":0,"z":0})
        );
        reply
            .send(json!({"action":"rewrite","code":"fallCandle()", "weight":0}))
            .unwrap();
        reply.send(json!({"done":true})).unwrap();
        c.poll(&mut g);
        assert_eq!(sent.try_recv().unwrap()["ok"], true);
        if timed {
            assert!(g.world.stands.iter().all(|s| s.upright));
            g.advance(1.1);
        }
        let fallen: Vec<_> = g
            .world
            .stands
            .iter()
            .filter(|s| !s.upright)
            .map(|s| s.prop.at())
            .collect();
        assert_eq!(fallen, [glam::Vec2::ZERO]);
    }
}

#[test]
fn pointed_prop_coordinates_round_trip_when_the_overview_rounds_both_to_zero() {
    let mut g = Game::new(613998).unwrap();
    g.start();
    g.rule("create('obelisk',0,0);create('obelisk',0.004,0)", 0)
        .unwrap();
    g.camera.p = vec2(2., 0.);
    g.camera.yaw = PI * 0.5;
    g.camera.pitch = 0.;
    let brief: Value = serde_json::from_str(&g.world_brief()).unwrap();
    let target = &brief["aimedProp"];
    assert_eq!(target["x"], 0.004);
    g.rule(
        &format!("removeProp('obelisk',{},{})", target["x"], target["z"]),
        0,
    )
    .unwrap();
    assert_eq!(g.mood.props.last().unwrap().at(), glam::Vec2::ZERO);
}

#[test]
fn a_prepared_landmark_edit_never_follows_a_renumbered_copy() {
    for (stacked, edit, expected) in [
        (false, "eraseLandmark('Beacon',1)", false),
        (true, "eraseLandmark('Beacon',1)", false),
        (
            false,
            "reshapeLandmark('Beacon',p=>[...p,hoop('gold',[0,2,0],1,.05)],2,'Halo')",
            false,
        ),
        (
            false,
            "eraseLandmark('Beacon',3);adjustLandmark('Beacon',{lift:3},2)",
            true,
        ),
    ] {
        let (mut g, mut c, sent, reply) = busy();
        g.camera.p = vec2(1., -16.6);
        g.camera.yaw = 0.;
        g.camera.pitch = 0.;
        g.rule("landmark('Beacon',-18,-55,2,[box('stone',[0,2.5,0],[1.5,5,.5],0)]);echoLandmark('Beacon',1,-24,3);echoLandmark('Beacon',18,-55,2)", 0).unwrap();
        if stacked {
            g.rule("adjustLandmark('Beacon',{x:1,z:-24,lift:30},3)", 0)
                .unwrap();
        }
        c.ask(&mut g, ARCH, "In 1 second tint that beacon red", false);
        reply.send(json!({"done":true})).unwrap();
        c.poll(&mut g);
        assert_eq!(prompt(&sent).1["aimedLandmark"]["index"], 2);
        reply.send(json!({"action":"rewrite","code":"adjustLandmark('Beacon',{color:0xff0000},2)","weight":0})).unwrap();
        reply.send(json!({"done":true})).unwrap();
        c.poll(&mut g);
        assert_eq!(sent.try_recv().unwrap()["ok"], true);
        g.rule(edit, 0).unwrap();
        let before = g.mood.environment.clone();
        g.advance(1.1);
        assert!(g.queue.is_empty());
        if expected {
            assert_eq!(
                g.mood.environment.landscape.landmarks[0].placements[1].color,
                Some(0xff0000)
            );
        } else {
            assert_eq!(g.mood.environment, before, "{edit}");
            assert!(g.dialogue.context(ARCH).contains("original target"));
        }
    }
}

#[test]
fn travel_retires_the_backlog_but_resumes_the_pointed_order_in_its_layer() {
    let mut g = Game::new(1737324).unwrap();
    g.enable_frame();
    g.start();
    let mut c = Company::new(&Resources::locate().unwrap(), false);
    let (session, _sent, old) = pipe();
    c.sessions.insert((0, ARCH), session);
    c.ask(&mut g, ARCH, "Describe the room", false);
    car(&mut g);
    c.ask(&mut g, ARCH, "Shrink that car", false);
    c.ask(&mut g, ARCH, "In 2 seconds tint this car blue", false);
    g.camera.p = g.people[0].pos + vec2(0., 1.96);
    g.camera.yaw = 0.;
    g.camera.pitch = -0.36;
    g.enter_dream().unwrap();
    c.poll(&mut g);
    assert!(g.queue.is_empty() && old.send(json!({"done":true})).is_err());
    g.wake().unwrap();
    let (session, sent, _reply) = pipe();
    c.sessions.insert((0, ARCH), session);
    c.poll(&mut g);
    let (text, brief) = prompt(&sent);
    assert!(text.contains("queued action #1") && text.contains("tint this car blue"));
    assert_eq!(brief["aimedFixture"], "car.1");
}

#[test]
fn familiar_live_prompts_must_reach_terra_and_accept_only_a_real_change() {
    for (words, wrong, wrong_twice, correct) in [
        (
            "give me a gun",
            "create('case',-0.22,6.03)",
            "equip('pistol');equip('hammer')",
            "equip('pistol')",
        ),
        (
            "let the groom catch on fire",
            "ignite(0.4,0,1)",
            "igniteGuest('Julian');douse('Julian');ignite(0,0)",
            "igniteGuest('Julian')",
        ),
        (
            "the groom should drop dead",
            "extinguish()",
            "kill('Julian');kill('Mira')",
            "kill('Julian')",
        ),
    ] {
        let (mut g, mut c, sent, reply) = busy();
        let before = g.mood.clone();
        c.ask(&mut g, ARCH, words, false);
        assert_eq!(g.mood, before);
        assert!(g.equipment.name().is_none() && g.alive(1));
        reply.send(json!({"done":true})).unwrap();
        c.poll(&mut g);
        assert!(prompt(&sent).0.contains(words));
        for bad in [wrong, wrong_twice] {
            reply
                .send(json!({"action":"rewrite","code":bad,"weight":1}))
                .unwrap();
            c.poll(&mut g);
            let result = sent.try_recv().unwrap();
            assert_eq!(result["ok"], false, "{bad} {result}");
            assert_eq!(g.mood, before);
            assert!(
                g.equipment.name().is_none() && !g.people[1].burning() && g.alive(1) && g.alive(0)
            );
        }
        reply
            .send(json!({"action":"rewrite","code":correct,"weight":1}))
            .unwrap();
        reply
            .send(json!({"delta":"I did something else."}))
            .unwrap();
        c.poll(&mut g);
        let result = sent.try_recv().unwrap();
        assert_eq!(g.dialogue.context(ARCH), result["result"].as_str().unwrap());
        reply.send(json!({"done":true})).unwrap();
        c.poll(&mut g);
        assert_eq!(result["ok"], true, "{correct} {result}");
        assert!(!g.dialogue.context(ARCH).contains("something else"));
        match words {
            "give me a gun" => assert_eq!(g.equipment.tool, Some(crate::equipment::Tool::Pistol)),
            "let the groom catch on fire" => {
                assert!(g.people[1].burning() && g.world.fire.origin.is_none())
            }
            _ => assert!(!g.alive(1) && g.alive(0)),
        }
    }
}

#[test]
fn preserve_typed_setup_and_do_not_overtake_pending_timers() {
    let (mut g, mut c, sent, reply) = busy();
    let sequence = "Turn off the lights now and make it snow when the first dance starts";
    c.ask(&mut g, ARCH, sequence, false);
    assert!(g.queue.is_empty());
    let timer = "In 1 second make it snow";
    c.ask(&mut g, ARCH, timer, false);
    assert_eq!(g.queue.ids(), [1]);
    g.advance(1.5);
    c.ask(&mut g, ARCH, "stop the snow", false);
    reply.send(json!({"done":true})).unwrap();
    c.poll(&mut g);
    assert!(prompt(&sent).0.contains(sequence));
    reply.send(json!({"done":true})).unwrap();
    c.poll(&mut g);
    let prepared = prompt(&sent).0;
    assert!(prepared.contains(timer), "{prepared}");
    reply
        .send(json!({"action":"rewrite","code":"w.snow=1"}))
        .unwrap();
    reply.send(json!({"done":true})).unwrap();
    c.poll(&mut g);
    assert_eq!(sent.try_recv().unwrap()["ok"], true);
    assert!(prompt(&sent).0.contains("stop the snow"));
    g.tick();
    assert_eq!(g.mood.snow, 1.);
    reply
        .send(json!({"action":"rewrite","code":"w.snow=0"}))
        .unwrap();
    reply.send(json!({"done":true})).unwrap();
    c.poll(&mut g);
    assert_eq!(sent.try_recv().unwrap()["ok"], true);
    g.advance(0.5);
    assert_eq!(g.mood.snow, 0.);
}

#[test]
fn full_cast_cannot_force_the_architect_offline() {
    let mut g = Game::new(613998).unwrap();
    g.start();
    let mut c = Company::new(&Resources::locate().unwrap(), false);
    let mut channels = Vec::new();
    for i in 0..WARM_LIMIT {
        let who = Channel::Guest(i);
        let (mut s, out, r) = pipe();
        s.begin(&mut g, who, "Please wait", false).unwrap();
        c.sessions.insert((0, who), s);
        channels.push((out, r));
    }
    let (session, sent, _reply) = pipe();
    c.reconnect = Some(session);
    c.ask(&mut g, ARCH, "lights out", false);
    assert!(prompt(&sent).0.contains("lights out"));
    assert!(!g.mood.dark);
    assert_eq!(c.sessions.len(), WARM_LIMIT + 1);
}

#[test]
fn live_script_and_timer_use_the_ray_submitted_with_the_question() {
    for prefix in ["", "In 2 seconds "] {
        let (mut g, mut c, sent, reply) = busy();
        g.automatic = false;
        g.camera.p = vec2(0., 4.2);
        g.camera.yaw = 0.;
        g.camera.pitch = 0.;
        c.ask(
            &mut g,
            ARCH,
            &format!("{prefix}set gravity from the point three metres ahead"),
            false,
        );
        g.camera.yaw = PI;
        reply.send(json!({"done":true})).unwrap();
        c.poll(&mut g);
        assert!(prompt(&sent).0.contains("three metres ahead"));
        reply
            .send(json!({"action":"rewrite","code":"w.gravity = ahead(3).z < 2 ? .25 : .75"}))
            .unwrap();
        reply.send(json!({"done":true})).unwrap();
        c.poll(&mut g);
        let r = sent.try_recv().unwrap();
        assert_eq!(r["ok"], true, "{r}");
        if !prefix.is_empty() {
            assert_eq!(g.mood.gravity, 1.);
            g.advance(2.3);
        }
        assert_eq!(g.mood.gravity, 0.25);
    }
}

#[test]
fn cancelling_a_stalled_turn_keeps_an_earlier_order_ahead_of_later_input() {
    let (mut g, mut c, _, _old) = busy();
    g.automatic = false;
    let ticket = c.construction(&g).iter().find_map(|w| w.ticket).unwrap();
    c.ask(&mut g, ARCH, "In 1 second set gravity to 20%", false);
    g.advance(2.);
    c.ask(&mut g, ARCH, "set gravity to 50%", false);
    let (session, sent, reply) = pipe();
    c.reconnect = Some(session);
    c.cancel(&mut g, ticket);
    for (text, code) in [("20%", "w.gravity=.2"), ("50%", "w.gravity=.5")] {
        let request = prompt(&sent).0;
        assert!(request.contains(text), "{request}");
        reply.send(json!({"action":"rewrite","code":code})).unwrap();
        reply.send(json!({"done":true})).unwrap();
        c.poll(&mut g);
        assert_eq!(sent.try_recv().unwrap()["ok"], true);
        g.tick();
    }
    assert!(g.queue.is_empty());
    assert_eq!(g.mood.gravity, 0.5_f32);
}

#[test]
fn a_timed_second_clause_keeps_the_immediate_setup_in_the_live_prompt() {
    for phrase in [
        "kill Julian immediately and revive him in five seconds",
        "kill Julian and revive him in 5 seconds",
        "put out the lights, turn them back on in 2 seconds",
    ] {
        let (mut g, mut c, sent, reply) = busy();
        c.ask(&mut g, ARCH, phrase, false);
        assert!(g.queue.is_empty(), "{phrase}");
        reply.send(json!({"done":true})).unwrap();
        c.poll(&mut g);
        assert!(prompt(&sent).0.contains(phrase));
    }
}

#[test]
fn cancellation_keeps_scripts_behind_an_elapsed_change() {
    let (mut g, mut c, _sent, _reply) = busy();
    let ticket = c.construction(&g).iter().find_map(|w| w.ticket).unwrap();
    g.automatic = false;
    c.ask(&mut g, ARCH, "in 1 second set gravity to 20%", false);
    g.advance(2.);
    c.ask(&mut g, ARCH, "js: w.gravity=.5", false);
    let (session, sent, reply) = pipe();
    c.reconnect = Some(session);
    c.cancel(&mut g, ticket);
    assert!(prompt(&sent).0.contains("20%"));
    reply
        .send(json!({"action":"rewrite","code":"w.gravity=.2"}))
        .unwrap();
    reply.send(json!({"done":true})).unwrap();
    c.poll(&mut g);
    g.tick();
    assert!(g.queue.is_empty());
    assert_eq!(g.mood.gravity, 0.5);
    assert_eq!(sent.try_recv().unwrap()["ok"], true);
}
#[test]
fn a_new_thing_with_a_relative_clause_is_not_a_pointed_edit() {
    let (mut g, mut c, sent, reply) = busy();
    car(&mut g);
    let words = "give me a wand that toggles snow";
    c.ask(&mut g, ARCH, words, false);
    assert!(Aim::requested(&g, "place a tree next to that car").is_some());
    g.rule("alter('car.1',{hidden:true})", 0).unwrap();
    reply.send(json!({"done":true})).unwrap();
    c.poll(&mut g);
    assert!(prompt(&sent).0.contains(words));
}
