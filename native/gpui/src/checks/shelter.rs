use super::*;

fn terrace(g: &mut Game, id: usize, dx: f32) -> Vec2 {
    let [left, _, right, edge] = g.hotel.uncovered.unwrap();
    let p = g.nav.nearest(vec2((left + right) * 0.5 + dx, edge - 2.5));
    assert!(p.y < edge && g.nav.clear(p));
    g.people[id].pos = p;
    g.people[id].next = 60.;
    p
}

#[test]
fn shelter_is_staggered_reachable_and_released_after_the_storm() {
    let mut g = scene(SEED);
    let edge = g.hotel.uncovered.unwrap()[3];
    let ids = [8, 9, 10];
    for a in &mut g.people {
        a.next = 60.;
    }
    let from = ids.map(|id| terrace(&mut g, id, (id as f32 - 9.) * 1.6));
    for shower in ["shower('petals')", "shower('rain',{density:0.69})"] {
        edit(&mut g, shower);
        advance(&mut g, 1.5);
        assert_eq!(ids.map(|i| g.people[i].pos), from);
    }
    edit(&mut g, "shower('rain')");
    let mut started = [0; 3];
    for frame in 1..=90 {
        g.tick();
        for (k, id) in ids.into_iter().enumerate() {
            let a = &g.people[id];
            if started[k] == 0 && a.pos != from[k] {
                assert_eq!(a.activity, "Taking shelter");
                assert!(a.pos.distance(from[k]) < 0.05);
                assert!(a.route[0].y > edge + 1.);
                started[k] = frame;
            }
        }
    }
    started.sort();
    assert!(started[0] > 0 && started[0] < started[1] && started[1] < started[2]);
    advance(&mut g, 3.5);
    for i in ids {
        let a = &g.people[i];
        assert!(a.pos.y > edge && g.nav.clear(a.pos), "{i} at {:?}", a.pos);
        assert_eq!(a.epoch, 1);
    }
    edit(&mut g, "clearWeather()");
    advance(&mut g, 1.5);
    assert!(
        ids.iter()
            .all(|&i| g.people[i].activity != "Taking shelter")
    );
}

#[test]
fn shelter_turns_an_outbound_guest_back_but_keeps_an_inbound_route() {
    let mut g = scene(SEED);
    let edge = g.hotel.uncovered.unwrap()[3];
    let inside = g.nav.nearest(vec2(1., edge + 4.));
    let outside = terrace(&mut g, 2, 1.);
    g.people[2].pos = inside;
    assert!(g.go(2, outside, "Going out", 30.));
    terrace(&mut g, 4, -1.);
    assert!(g.go(4, g.nav.nearest(vec2(-1., edge + 4.)), "Coming in", 30.));
    edit(&mut g, "w.snow=1");
    advance(&mut g, 1.5);
    assert_eq!(g.people[2].activity, "Taking shelter");
    assert!(g.people[2].pos.y > edge);
    assert_eq!(g.people[4].activity, "Coming in");
    assert_eq!(g.people[4].epoch, 1);
}

#[test]
fn shelter_yields_to_conversations_and_new_orders_including_crowds() {
    let mut g = scene(SEED);
    let ada = terrace(&mut g, 2, -1.5);
    let tess = terrace(&mut g, 4, 1.5);
    g.mode(Mode::Chat(Channel::Guest(2)));
    g.dialogue.waiting[4] = 4.;
    edit(&mut g, "shower('ash')");
    advance(&mut g, 1.5);
    assert_eq!(g.people[2].pos, ada);
    assert_eq!(g.people[4].pos, tess);
    g.mode(Mode::Play);
    advance(&mut g, 1.5);
    assert_eq!(g.people[2].activity, "Taking shelter");
    assert!(g.decide(2, "visit", "garden", "Meeting outside", true));
    assert!(g.decide(4, "invite", "Leon", "Calling Leon", true));
    g.set.present[9..].fill(false);
    edit(&mut g, "gather('crowd','garden')");
    advance(&mut g, 2.);
    assert_eq!(g.people[2].activity, "Meeting outside");
    assert!(g.people[5].activity.starts_with("Accepting an invitation"));
    assert_eq!(g.people[8].activity, "Joining the gathering");
}

#[test]
fn shelter_uses_the_current_footprint_and_visit_clock() {
    let mut g = scene(SEED);
    g.enable_frame();
    let p = g.people[8].pos;
    g.people[8].next = 60.;
    g.hotel.uncovered = Some([p.x - 1., p.y - 1., p.x + 1., p.y + 1.]);
    edit(&mut g, "shower('embers')");
    descend(&mut g, 0);
    assert!(g.hotel.uncovered.is_none());
    edit(&mut g, "shower('rain')");
    advance(&mut g, 2.);
    g.wake().unwrap();
    assert_eq!(g.people[8].pos, p);
    advance(&mut g, 1.5);
    assert_eq!(g.people[8].activity, "Taking shelter");
    assert!(g.people[8].pos != p);
}

#[test]
fn shelter_does_not_release_an_outdoor_event() {
    let mut g = scene(SEED);
    edit(&mut g, "stage('portrait','garden');shower('rain')");
    assert!(g.director.owns(2));
    advance(&mut g, 2.);
    for i in [0, 1, 2] {
        assert!(g.director.owns(i));
        assert_eq!(
            g.people[i].activity,
            g.director.current.as_ref().unwrap().cue.event().call
        );
    }
}

#[test]
fn shelter_cannot_cancel_a_search_or_replace_a_fire_escape() {
    let mut g = scene(SEED);
    let spot = terrace(&mut g, 4, 0.);
    face(&mut g, spot, vec2(0., 1.35));
    assert!(g.investigate(4, "garden"));
    edit(&mut g, "shower('rain')");
    advance(&mut g, 1.5);
    assert!(g.people[4].errand.is_some());
    edit(&mut g, "ignite(0,1)");
    advance(&mut g, 1.5);
    assert!(g.mood.fire);
    assert!(g.people[4].activity.starts_with("Escaping"));
}

#[test]
fn frozen_weather_halts_wetting_and_lightning_and_clear_weather_returns_to_zero() {
    let mut g = scene(SEED);
    edit(&mut g, "storm()");
    advance(&mut g, 2.5);
    assert!(g.world.snow.state.wetness > 0.4);
    assert!(g.world.snow.state.storm_dark > 0.3);

    // Freezing the storm (speed: 0) must not keep wetting, firing new bolts or dripping.
    edit(
        &mut g,
        "shower('rain',{density:1.6,wind:[7,-4],lightning:1,speed:0})",
    );
    advance(&mut g, 0.7); // let any in-flight flash finish
    let wet = g.world.snow.state.wetness;
    let puddle = g.world.snow.state.puddle_fill;
    for _ in 0..240 {
        g.tick();
        assert_eq!(g.world.snow.state.wetness, wet, "frozen rain kept wetting");
        assert_eq!(
            g.world.snow.state.puddle_fill, puddle,
            "frozen rain kept filling puddles"
        );
        let frame = g.world.snow.storm_frame(&g.mood.weather(), 0.0);
        assert_eq!(frame.bolt[3], 0.0, "frozen storm fired lightning");
    }

    // Clearing weather must eventually decay storm_dark to exact zero as well.
    edit(&mut g, "clearWeather()");
    advance(&mut g, 50.0);
    let frame = g.world.snow.storm_frame(&g.mood.weather(), 0.0);
    assert_eq!(frame.state[0], 0.0, "wetness did not dry");
    assert_eq!(frame.sky[0], 0.0, "puddle did not dry");
    assert_eq!(frame.sky[2], 0.0, "storm_dark never returned to zero");
}

#[test]
fn snow_footprints_ignore_airborne_dead_and_teleported_bodies() {
    let mut g = scene(SEED);
    g.automatic = false;
    g.set.present.fill(false);
    g.set.present[8] = true;
    g.people[8].pos = vec2(0., 0.);
    g.people[8].route.clear();
    g.people[8].next = 1e6;
    edit(&mut g, "w.snow=1");
    advance(&mut g, 3.0);
    assert!(g.world.snow.cover > 0.15);
    let [left, _, right, edge] = g.hotel.uncovered.unwrap();
    let z = edge - 2.5;
    let x0 = (left + right) * 0.5 - 4.0;

    // Airborne player flying across the snowy terrace leaves no footprints.
    edit(&mut g, "w.gravity=0");
    g.camera.p = vec2(x0, z);
    g.feet = 2.0;
    g.camera.eye = 3.63;
    g.cut_camera();
    for step in 0..6 {
        g.camera.p = vec2(x0 + step as f32 * 0.6, z);
        g.tick();
    }
    assert_eq!(
        g.world.snow.storm_frame(&g.mood.weather(), 0.0).prints[0][3],
        0.0,
        "airborne player left snow footprints"
    );

    // Dead guest dragged across the terrace leaves no footprints.
    g.people[8].pos = vec2(x0 + 1.0, z);
    g.people[8].fallen = true;
    for step in 0..5 {
        g.people[8].pos = vec2(x0 + 1.0 + step as f32 * 0.6, z);
        g.tick();
    }
    assert_eq!(
        g.world.snow.storm_frame(&g.mood.weather(), 0.0).prints[0][3],
        0.0,
        "dead guest left snow footprints"
    );

    // Grounded player walking leaves footprints, then a teleport across the terrace does not.
    g.feet = 0.0;
    g.camera.eye = 1.63;
    g.camera.p = vec2(x0, z);
    g.camera.yaw = 0.;
    g.cut_camera();
    g.tick();
    g.camera.p = vec2(x0 + 0.6, z);
    g.tick();
    let count_before = g
        .world
        .snow
        .storm_frame(&g.mood.weather(), 0.0)
        .prints
        .iter()
        .filter(|p| p[3] > 0.)
        .count();
    assert_eq!(count_before, 1);
    g.camera.p = vec2(x0 + 8.0, z);
    g.tick();
    let count_after = g
        .world
        .snow
        .storm_frame(&g.mood.weather(), 0.0)
        .prints
        .iter()
        .filter(|p| p[3] > 0.)
        .count();
    assert_eq!(count_after, 1, "teleport stamped a bogus snow footprint");
}
