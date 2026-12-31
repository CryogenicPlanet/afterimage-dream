//! Gameplay, validation, rehearsal, simulation, and brief checks for `sound(...)`.
use super::*;
use crate::{
    navigation::Solid,
    sound::{SoundKind, WALL_TRANSMISSION},
};
use glam::{Vec3, Vec3Swizzles, vec2, vec3};

fn facing_dot(person: &crate::game::Person, target: Vec2) -> f32 {
    let dir = (target - person.pos).normalize_or_zero();
    heading(person.yaw).dot(dir)
}

fn clear_hall() -> Game {
    let mut g = scene(613998);
    g.automatic = false;
    g.camera.p = vec2(0., 2.);
    g.camera.yaw = 0.;
    g.camera.pitch = 0.;
    g.cut_camera();
    g
}

#[test]
fn handbell_tool_rings_and_turns_nearby_guests_without_moving_or_alarming() {
    let mut g = clear_hall();
    // Place Mira nearby (facing away) and Omar far away (beyond default 8m range).
    g.people[0].pos = vec2(0., -1.5);
    g.people[0].route.clear();
    g.people[0].intent.cancel();
    g.people[0].yaw = bearing(vec2(0., -1.)); // facing north, away from player at (0, 2)
    g.people[0].next = g.time() + 30.;
    g.people[0].observation = None;
    g.people[0].notice = Default::default();
    let mira_pos = g.people[0].pos;

    g.people[7].pos = vec2(0., -12.5);
    g.people[7].route.clear();
    g.people[7].intent.cancel();
    g.people[7].yaw = bearing(vec2(0., -1.));
    g.people[7].next = g.time() + 30.;
    g.people[7].observation = None;
    g.people[7].notice = Default::default();
    let omar_yaw_before = g.people[7].yaw;

    g.execute_rule(
        r#"wield("Silver bell", [
            rod("metal", [[0,0,0],[0,.11,0]], .011),
            oval("metal", [0,.15,0], [.052,.048,.052])
        ], "sound('bell')")"#,
        1,
        Some("Give me a little silver bell in one hand that I can ring to turn nearby guests toward me."),
    )
    .unwrap();
    assert_eq!(g.sound_serial(), 0, "equipping must not emit sound yet");
    assert!(facing_dot(&g.people[0], g.camera.p) < -0.9);

    let tension_before = g.r.tension;
    g.use_equipment();
    assert_eq!(g.sound_serial(), 1);
    let event = g.sounds_since(0).next().unwrap();
    assert_eq!(event.kind, SoundKind::Bell);
    assert!(event.at.xz().distance(g.camera.p) < 0.01);
    assert_eq!(g.r.tension, tension_before, "bell must not raise tension");
    assert!(g.alarm.is_none(), "bell must not trigger alarm");
    assert!(
        g.people[0].reaction.is_none(),
        "bell must not cause panic reaction"
    );
    assert!(g.people[0].notice.unusual.is_none());
    assert_eq!(
        g.people[0].observation.as_deref(),
        Some("Heard a bell nearby.")
    );
    assert!(
        g.people[0].route.is_empty(),
        "bell must not assign a movement route"
    );
    assert!(
        g.people[7].notice.glance.is_none(),
        "distant guest should not hear"
    );
    assert!(g.people[7].observation.is_none());

    advance(&mut g, 1.2);
    assert!(
        facing_dot(&g.people[0], g.camera.p) > 0.9,
        "Mira should turn toward the bell; dot={}",
        facing_dot(&g.people[0], g.camera.p)
    );
    assert!(
        g.people[0].pos.distance(mira_pos) < 0.05,
        "Mira must not be forcibly moved"
    );
    assert!(
        (g.people[7].yaw - omar_yaw_before).abs() < 0.05,
        "out-of-range guest must stay facing away"
    );
}

#[test]
fn tall_mechanism_and_furniture_use_bounds_center_without_self_occlusion() {
    let mut g = clear_hall();
    g.camera.p = vec2(-2., 0.);
    g.camera.yaw = -std::f32::consts::FRAC_PI_2; // look toward +X
    g.camera.pitch = -0.15;
    g.cut_camera();

    // Tall thick mechanism (2.0m body + bell crown): floor pivot or unexcluded
    // own solid would self-occlude and slash hearing range from 7m down to 1.54m.
    g.execute_rule(
        r#"const b = craft("Grand bell", -0.6, 0, [
            box("wood", [0, 1.0, 0], [0.8, 2.0, 0.8]),
            oval("metal", [0, 2.05, 0], [0.18, 0.12, 0.18])
        ]);
        interact(b, {
            label: "Ring grand bell",
            onUse: "sound('bell', {at: self, range: 7, volume: .8, pitch: 1.15})",
            onHit: "sound('metal', {at: hit, range: 9, volume: .9, pitch: .9})"
        })"#,
        1,
        Some("put a tall bell cabinet I can ring"),
    )
    .unwrap();

    // Julian stands 2.8m north — well inside 7m clear range, well outside 1.54m muffled range.
    g.people[1].pos = vec2(-0.6, -2.8);
    g.people[1].route.clear();
    g.people[1].intent.cancel();
    g.people[1].yaw = bearing(vec2(0., -1.));
    g.people[1].next = g.time() + 30.;
    g.people[1].notice = Default::default();
    g.people[1].observation = None;

    assert!(g.use_mechanism(), "tall bell mechanism should be reachable");
    assert_eq!(g.sound_serial(), 1);
    let ring = g.sounds_since(0).next().unwrap();
    assert_eq!(ring.kind, SoundKind::Bell);
    assert!(ring.at.xz().distance(vec2(-0.6, 0.)) < 0.05);
    assert!(
        ring.at.y > 0.9,
        "at:self should emit from bounds center, got y={}",
        ring.at.y
    );
    assert!(ring.emitter.is_some(), "emitting prop must be tracked");
    assert!((ring.pitch - 1.15).abs() < 1e-4);
    assert!(
        g.people[1].notice.glance.is_some(),
        "tall mechanism must not self-occlude guest hearing at 2.8m"
    );

    advance(&mut g, 1.6);
    assert!(
        facing_dot(&g.people[1], vec2(-0.6, 0.)) > 0.9,
        "Julian should turn toward the tall bell"
    );

    // Built-in furniture (chair & upright candelabra) emitting via at:prop uses
    // bounds center and excludes its own solids.
    g.people[1].notice = Default::default();
    g.people[1].observation = None;
    let before_furn = g.sound_serial();
    edit(
        &mut g,
        r#"const ch = create("chair", -0.6, -1.4);
        const ca = create("candelabra", 0.4, -1.4);
        sound('knock', {at: ch, range: 6});
        sound('metal', {at: ca, range: 6})"#,
    );
    let furn: Vec<_> = g.sounds_since(before_furn).collect();
    assert_eq!(furn.len(), 2);
    assert!(furn[0].at.y > 0.3 && furn[0].emitter.is_some());
    assert!(furn[1].at.y > 0.5 && furn[1].emitter.is_some());
    assert!(
        g.people[1].notice.glance.is_some(),
        "furniture prop sound must reach nearby guest without self-occlusion"
    );

    // Tool callback with at: hit targeting a surface.
    g.execute_rule(
        r#"wield("Knocker", [rod("wood", [[0,0,0],[0,.16,0]], .015)],
            "sound('knock', {at: hit, range: 7, volume: .8, pitch: .95})")"#,
        1,
        Some("give me a wooden knocker"),
    )
    .unwrap();
    let before_knock = g.sound_serial();
    g.use_equipment();
    assert_eq!(g.sound_serial(), before_knock + 1);
    let knock = g.sounds_since(before_knock).next().unwrap();
    assert_eq!(knock.kind, SoundKind::Knock);
    assert!((knock.pitch - 0.95).abs() < 1e-4);

    // onHit mechanism trigger via pistol shot on the tall bell.
    let before_shot = g.sound_serial();
    edit(&mut g, "equip('pistol')");
    g.use_equipment();
    assert_eq!(g.sound_serial(), before_shot + 1);
    let metal = g.sounds_since(before_shot).next().unwrap();
    assert_eq!(metal.kind, SoundKind::Metal);
    assert!((metal.pitch - 0.9).abs() < 1e-4);

    // buildHere + at: prop resolves to the surveyed prop bounds center, and at: player / [x,y,z] work.
    let before_mix = g.sound_serial();
    edit(
        &mut g,
        r#"const p = buildHere("Chime stand", [box("metal", [0,.35,0], [.2,.7,.2])]);
        sound('glass', {at: p, range: 6});
        sound('bell', {at: player});
        sound('clatter', {at: [1.5, 1.2, -1.5]})"#,
    );
    let recent: Vec<_> = g.sounds_since(before_mix).collect();
    assert_eq!(recent.len(), 3);
    assert_eq!(recent[0].kind, SoundKind::Glass);
    assert!(recent[0].at.y > 0.25, "buildHere prop uses bounds center");
    assert_eq!(recent[1].kind, SoundKind::Bell);
    assert!(recent[1].at.xz().distance(g.camera.p) < 0.01);
    assert_eq!(recent[2].kind, SoundKind::Clatter);
    assert!((recent[2].at - glam::vec3(1.5, 1.2, -1.5)).length() < 0.01);

    // Projectile impact callback hitting the tall bell emits both projectile clatter
    // and mechanism onHit metal sound.
    let before_proj = g.sound_serial();
    g.execute_rule(
        r#"launch({speed:24,gravity:0,life:.5,trail:'orb'},"sound('clatter',{at:hit,range:8})")"#,
        1,
        Some("toss a noisy pebble"),
    )
    .unwrap();
    advance(&mut g, 0.55);
    let impact_sounds: Vec<_> = g.sounds_since(before_proj).map(|e| e.kind).collect();
    assert!(
        impact_sounds.contains(&SoundKind::Clatter) && impact_sounds.contains(&SoundKind::Metal),
        "expected both projectile clatter and tall bell onHit metal: {impact_sounds:?}"
    );
}

#[test]
fn detached_excursions_do_not_leak_to_guests_and_fifth_lift_supports_at_player() {
    let mut g = clear_hall();
    g.people[0].pos = vec2(0., 0.);
    g.people[0].route.clear();
    g.people[0].intent.cancel();
    g.people[0].yaw = bearing(vec2(0., -1.));
    g.people[0].next = g.time() + 30.;
    g.people[0].notice = Default::default();
    g.people[0].observation = None;

    // Detached stairs excursion: ringing even at max range or at ballroom coords must not disturb guests inside.
    edit(&mut g, "stairs()");
    assert!(g.excursion.as_ref().is_some_and(|e| e.detached()));
    // The architecture itself may already have drawn the guest's eye.
    let prior = (g.people[0].notice.glance, g.people[0].observation.clone());
    let before_stairs = g.sound_serial();
    edit(
        &mut g,
        "sound('bell', {at: player, range: 24}); sound('knock', {at: [0, 1.5, 0], range: 24})",
    );
    let stairs_events: Vec<_> = g.sounds_since(before_stairs).collect();
    assert_eq!(stairs_events.len(), 2);
    assert!(stairs_events.iter().all(|e| e.detached));
    assert_eq!(
        (g.people[0].notice.glance, g.people[0].observation.clone()),
        prior,
        "detached stairs sound must not leak to guests inside"
    );

    // fifthLift sits at y ≈ 217.65 (> 200 m): at: player, ahead(2), and explicit
    // [player.x, player.y, player.z] must all succeed and never leak inside.
    edit(&mut g, "fifthLift()");
    assert!(g.excursion.as_ref().is_some_and(|e| e.detached()));
    // The architecture itself may already have drawn the guest's eye.
    let prior = (g.people[0].notice.glance, g.people[0].observation.clone());
    let before_lift = g.sound_serial();
    edit(
        &mut g,
        "sound('bell', {at: player, range: 12});\
         sound('knock', {at: ahead(2), range: 12});\
         sound('glass', {at: [player.x, player.y, player.z], range: 12})",
    );
    let lift_events: Vec<_> = g.sounds_since(before_lift).collect();
    assert_eq!(lift_events.len(), 3);
    for e in &lift_events {
        assert!(e.detached);
        assert!(e.at.y > 200., "expected fifthLift height, got {:?}", e.at);
    }
    assert_eq!(
        (g.people[0].notice.glance, g.people[0].observation.clone()),
        prior,
        "fifthLift sounds must not leak to guests inside"
    );
}

#[test]
fn helper_js_avoids_global_leaks_and_preserves_transit_hooks() {
    let mut g = clear_hall();
    // Verify no internal sound helper identifiers leak into global scope and
    // transit/controls.js hooks still serialize lazy motions cleanly.
    edit(
        &mut g,
        r#"if (typeof sound !== "function") throw Error("missing sound");
        for (const leaked of [
            "SOUND_KINDS", "SOUND_OPTIONS", "MAX_SOUNDS_PER_RULE", "soundError",
            "KINDS", "OPTIONS", "MAX_PER_RULE", "MAX_COORD", "fail"
        ]) {
            if (leaked in globalThis) throw Error("leaked global: " + leaked);
        }
        sound('bell', {range: 6})"#,
    );
    assert_eq!(g.sound_serial(), 1);
    // Re-evaluating with a motion verifies transit's return-value IIFE hooks remain intact.
    edit(
        &mut g,
        r#"animate("Cube", tesseract(), [0, -1]);
        sound('glass', {at: [0, 1.6, -1]})"#,
    );
    assert_eq!(g.sound_serial(), 2);
    assert_eq!(g.mood.environment.motion.len(), 1);
}

#[test]
fn queued_sound_fires_only_at_trigger_with_live_position() {
    let mut g = clear_hall();
    g.people[0].pos = vec2(2.5, 2.0);
    g.people[0].route.clear();
    g.people[0].intent.cancel();
    g.people[0].yaw = bearing(vec2(1., 0.));
    g.people[0].next = g.time() + 30.;
    g.people[0].notice = Default::default();
    g.people[0].observation = None;

    g.execute_rule(
        r#"inSeconds(1, "sound('shutter', {range: 8, volume: .85})")"#,
        1,
        Some("snap a shutter sound in a second"),
    )
    .unwrap();
    assert_eq!(g.sound_serial(), 0, "queued sound must not fire early");
    assert!(g.people[0].notice.glance.is_none());

    // Walk closer before the timer releases.
    g.camera.p = vec2(0.5, 2.0);
    advance(&mut g, 1.05);
    assert_eq!(g.sound_serial(), 1, "queued sound should fire at 1 s");
    let ev = g.sounds_since(0).next().unwrap();
    assert_eq!(ev.kind, SoundKind::Shutter);
    assert!(
        ev.at.xz().distance(vec2(0.5, 2.0)) < 0.05,
        "queued default at should use live player pose"
    );
    assert_eq!(
        g.people[0].observation.as_deref(),
        Some("Heard a shutter click nearby.")
    );
}

#[test]
fn walls_muffle_hearing_while_open_space_and_openings_carry_sound() {
    let mut g = clear_hall();
    // Sound at (0, 6.5) inside ballroom, just south of the garage partition at z = 9.
    // Guest A (Leon, 5) is on the far side of the garage wall at (0, 11.0): distance 4.5 m behind wall.
    // Guest B (Mira, 0) is on the same side in the ballroom at (0, 2.0): distance 4.5 m clear.
    g.camera.p = vec2(0., 6.5);
    g.people[0].pos = vec2(0., 2.0);
    g.people[0].route.clear();
    g.people[0].intent.cancel();
    g.people[0].yaw = bearing(vec2(0., -1.));
    g.people[0].next = g.time() + 30.;
    g.people[0].notice = Default::default();
    g.people[0].observation = None;

    g.people[5].pos = vec2(0., 11.0);
    g.people[5].route.clear();
    g.people[5].intent.cancel();
    g.people[5].yaw = bearing(vec2(0., 1.));
    g.people[5].next = g.time() + 30.;
    g.people[5].notice = Default::default();
    g.people[5].observation = None;
    let leon_yaw = g.people[5].yaw;

    edit(&mut g, "sound('bell', {range: 8, volume: .8})");
    assert!(
        g.people[0].notice.glance.is_some(),
        "clear-line guest within 8m should hear"
    );
    assert!(
        g.people[5].notice.glance.is_none() && g.people[5].observation.is_none(),
        "guest behind solid garage partition should be muffled out of range"
    );
    advance(&mut g, 1.6);
    assert!(facing_dot(&g.people[0], vec2(0., 6.5)) > 0.85);
    assert!((g.people[5].yaw - leon_yaw).abs() < 0.05);

    // Carve an opening through the garage partition -> now sound carries through.
    edit(&mut g, "carve(0, 1.5, 1.15)");
    g.people[5].notice = Default::default();
    g.people[5].observation = None;
    edit(&mut g, "sound('bell', {range: 8, volume: .8})");
    assert!(
        g.people[5].notice.glance.is_some(),
        "opening in wall should let sound carry to Leon"
    );
}

#[test]
fn respects_frozen_fallen_scripted_and_absent_guests() {
    let mut g = clear_hall();
    g.camera.p = vec2(0., 2.0);

    // Stage the first dance and let it go live so Mira (0) & Julian (1) are
    // owned by an active scripted event, while a free guest stands nearby.
    edit(&mut g, "stage('dance')");
    advance(&mut g, 9.5);
    assert_eq!(phase(&g), Phase::Live);
    assert!(g.director.owns(0), "Mira should be owned by scripted dance");
    let dance_center = g.director.current.as_ref().unwrap().center;
    g.camera.p = dance_center + vec2(0., 2.0);
    g.people[0].notice = Default::default();
    g.people[0].observation = None;

    // Ada (2) frozen in stasis and Omar (7) fallen, both within range.
    g.people[2].pos = g.camera.p + vec2(1.5, 0.);
    g.people[2].route.clear();
    g.people[2].yaw = bearing(vec2(1., 0.));
    g.people[2].next = g.time() + 30.;
    edit(&mut g, "stasis('Ada', true)");
    let ada_yaw = g.people[2].yaw;
    g.people[2].notice = Default::default();
    g.people[2].observation = None;

    g.people[7].pos = g.camera.p + vec2(-1.5, 0.);
    g.people[7].fallen = true;
    g.people[7].notice = Default::default();
    g.people[7].observation = None;

    let free = (0..crate::wardrobe::CAST)
        .find(|&i| {
            i != 2 && i != 7 && g.alive(i) && !g.director.owns(i) && g.people[i].seated == 0.
        })
        .expect("at least one free standing guest in the hotel");
    g.people[free].pos = g.camera.p + vec2(0., 1.8);
    g.people[free].route.clear();
    g.people[free].intent.cancel();
    g.people[free].yaw = bearing(vec2(0., 1.));
    g.people[free].next = g.time() + 30.;
    g.people[free].notice = Default::default();
    g.people[free].observation = None;
    g.people[free].reaction = None;

    g.people[0].notice = Default::default();
    g.people[0].observation = None;

    edit(&mut g, "sound('bell', {range: 10})");
    assert!(g.people[2].frozen(), "sound must not wake frozen guest");
    assert!(g.people[2].notice.glance.is_none() && g.people[2].observation.is_none());
    assert!(
        !g.alive(7) && g.people[7].notice.glance.is_none() && g.people[7].observation.is_none()
    );
    assert!(
        g.people[0].notice.glance.is_none() && g.people[0].observation.is_none(),
        "scripted event participant must not be interrupted by bell"
    );
    assert!(
        g.people[free].notice.glance.is_some(),
        "free nearby guest should still turn"
    );

    advance(&mut g, 1.6);
    assert_eq!(g.people[2].yaw, ada_yaw, "frozen guest yaw must not change");
    assert_eq!(g.people[0].gesture, Gesture::Duet, "dance must stay live");
    assert!(facing_dot(&g.people[free], g.camera.p) > 0.85);

    // Layer absence & re-entry: enter Platform where Julian (1) is absent.
    let mut g2 = scene(1737324);
    g2.enable_frame();
    g2.camera.p = g2.people[0].pos + vec2(0., 1.7);
    g2.camera.yaw = 0.;
    edit(&mut g2, "sound('bell')");
    let hotel_serial = g2.sound_serial();
    assert_eq!(hotel_serial, 1);

    g2.enter_dream().unwrap();
    assert!(!g2.set.present[1], "Julian is absent on the platform");
    g2.people[1].notice = Default::default();
    g2.people[1].observation = None;
    edit(&mut g2, "sound('bell', {range: 24})");
    assert!(g2.people[1].notice.glance.is_none() && g2.people[1].observation.is_none());

    // Re-entering Hotel must not replay or advance hotel sound_serial.
    g2.wake().unwrap();
    assert_eq!(g2.sound_serial(), hotel_serial);
}

#[test]
fn validates_bounds_rejects_bad_scripts_and_never_replays_on_undo_or_rejection() {
    let mut g = clear_hall();
    g.people[0].pos = vec2(0., -1.);
    g.people[0].notice = Default::default();
    g.people[0].observation = None;

    // All supported short foley kinds work.
    for kind in [
        "bell", "knock", "clatter", "shutter", "click", "glass", "metal", "ceramic", "step",
        "scuff", "strike", "whoosh", "hiss", "rattle",
    ] {
        let before = g.sound_serial();
        edit(&mut g, &format!("sound('{kind}')"));
        assert_eq!(g.sound_serial(), before + 1, "kind {kind}");
    }

    // Invalid names, music, bad options, non-finite values, out-of-range bounds, forged slot, and count cap fail.
    let serial_before = g.sound_serial();
    g.people[0].notice = Default::default();
    g.people[0].observation = None;
    for bad in [
        "sound()",
        "sound('')",
        "sound('piano')",
        "sound('lounge')",
        "sound('water')",
        "sound('trumpet')",
        "sound('bell', null)",
        "sound('bell', [])",
        "sound('bell', {loud: true})",
        "sound('bell', {at: 'player'})",
        "sound('bell', {at: [1, 2]})",
        "sound('bell', {at: [NaN, 1, 0]})",
        "sound('bell', {at: [Infinity, 1, 0]})",
        "sound('bell', {at: [600, 1, 0]})",
        "sound('bell', {range: 0.1})",
        "sound('bell', {range: 25})",
        "sound('bell', {range: Infinity})",
        "sound('bell', {volume: 0})",
        "sound('bell', {volume: 1.5})",
        "sound('bell', {pitch: 0.2})",
        "sound('bell', {pitch: 2.5})",
        "sound('bell');sound('bell');sound('bell');sound('bell');sound('bell')",
        // Bypass JS helper to test native Rust Edit validation directly.
        "edits.push({kind:'sound',cue:{kind:'bell',range:50,volume:.8,pitch:1}})",
        "edits.push({kind:'sound',cue:{kind:'bell',slot:999,range:8,volume:.8,pitch:1}})",
        "for(let i=0;i<5;i++)edits.push({kind:'sound',cue:{kind:'bell',range:8,volume:.8,pitch:1}})",
        // Compound rule that fails validation must not emit sound or disturb guests.
        "sound('bell'); w.gravity = 99",
    ] {
        assert!(g.rule(bad, 0).is_err(), "expected rejection for: {bad}");
    }
    assert_eq!(
        g.sound_serial(),
        serial_before,
        "rejected rules must never record a sound"
    );
    assert!(g.people[0].notice.glance.is_none());

    // Rehearsal rejects invalid sound calls inside wield / interact / queued actions.
    for bad_callback in [
        r#"wield("Bad bell", [rod("metal", [[0,0,0],[0,.14,0]], .012)], "sound('piano')")"#,
        r#"wield("Bad bell", [rod("metal", [[0,0,0],[0,.14,0]], .012)], "sound('bell', {range: 99})")"#,
        r#"const p = craft("Box", 1, 1, [box("wood", [0,.4,0], [.4,.8,.4])]); interact(p, {label: "Ring", onUse: "sound('lounge')"})"#,
        r#"inSeconds(1, "sound('piano')")"#,
    ] {
        assert!(
            g.execute_rule(bad_callback, 1, Some("make a bell"))
                .is_err(),
            "rehearsal/validation must reject: {bad_callback}"
        );
    }
    assert_eq!(g.sound_serial(), serial_before);

    // Undo and redo must never replay sound().
    edit(&mut g, "w.dark = true; sound('bell')");
    let after_mixed = g.sound_serial();
    assert_eq!(after_mixed, serial_before + 1);
    g.people[0].notice = Default::default();
    g.people[0].observation = None;

    g.replay_edit(false, true).unwrap();
    assert!(!g.mood.dark);
    assert_eq!(g.sound_serial(), after_mixed, "undo must not replay sound");
    assert!(g.people[0].notice.glance.is_none());

    g.replay_edit(true, true).unwrap();
    assert!(g.mood.dark);
    assert_eq!(g.sound_serial(), after_mixed, "redo must not replay sound");
    assert!(g.people[0].notice.glance.is_none());

    // Standalone sound is an action, not an undoable scenery edit.
    edit(&mut g, "sound('knock')");
    let after_action = g.sound_serial();
    assert!(g.replay_edit(false, false).is_err());
    assert_eq!(g.sound_serial(), after_action);
}

#[test]
fn architect_brief_documents_sound_without_hardcoding_bell_routing() {
    let mut g = scene(1737324);
    let hotel_brief = g.persona(Channel::Architect);
    assert!(hotel_brief.contains("sound(\"bell\""));
    assert!(hotel_brief.contains("Never fake a sound with announce()"));
    assert!(hotel_brief.contains("knock"));
    assert!(hotel_brief.contains("clatter"));
    assert!(hotel_brief.contains("shutter"));

    g.enable_frame();
    g.camera.p = g.people[0].pos + vec2(0., 1.7);
    g.camera.yaw = 0.;
    g.enter_dream().unwrap();
    let room_brief = g.persona(Channel::Architect);
    assert!(room_brief.contains("sound(\"bell\""));
}

#[test]
fn reordered_props_canonicalization_remaps_sound_slot() {
    let mut g = clear_hall();
    for p in &mut g.people {
        p.pos = vec2(18., 0.);
        p.route.clear();
        p.intent.cancel();
    }
    g.camera.p = vec2(0., 2.5);
    g.camera.yaw = 0.;
    g.cut_camera();

    // Two distinct tall crafted props: Front pillar at (0, 0) and Back bell at (0, -2.5).
    edit(
        &mut g,
        r#"craft("Front pillar", 0, 0, [box("wood", [0, 1.0, 0], [0.8, 2.0, 0.8])]);
        craft("Back bell", 0, -2.5, [box("wood", [0, 1.0, 0], [0.8, 2.0, 0.8])])"#,
    );
    let front_slot = g.mood.props.len() - 2;
    let back_slot = g.mood.props.len() - 1;
    let front_id = g.mood.props[front_slot].instance.clone();
    let back_id = g.mood.props[back_slot].instance.clone();

    // Place Julian behind Back bell at (0, -4.5) with clear line to Back bell, facing away.
    g.people[1].pos = vec2(0., -4.5);
    g.people[1].route.clear();
    g.people[1].intent.cancel();
    g.people[1].yaw = bearing(vec2(0., -1.));
    g.people[1].next = g.time() + 30.;
    g.people[1].notice = Default::default();
    g.people[1].observation = None;

    // Reverse w.props and emit from Back bell (submitted slot 0 -> canonical back_slot).
    let before = g.sound_serial();
    edit(
        &mut g,
        r#"w.props.reverse();
        const target = nearestProp("Back bell", 0, -2.5);
        sound('bell', {at: target, range: 7, volume: 0.8})"#,
    );
    // Canonicalization must keep original prop order while remapping cue.slot to back_slot.
    assert!(std::sync::Arc::ptr_eq(
        &g.mood.props[front_slot].instance,
        &front_id
    ));
    assert!(std::sync::Arc::ptr_eq(
        &g.mood.props[back_slot].instance,
        &back_id
    ));
    let ev = g.sounds_since(before).next().unwrap().clone();
    assert!(
        ev.at.xz().distance(vec2(0., -2.5)) < 0.05 && ev.at.y > 0.9,
        "reordered sound must emit from Back bell bounds center, got {:?}",
        ev.at
    );
    assert!(
        ev.emitter
            .as_ref()
            .and_then(|w| w.upgrade())
            .is_some_and(|id| std::sync::Arc::ptr_eq(&id, &back_id)),
        "emitter identity must track Back bell, not Front pillar"
    );
    assert!(
        g.people[1].notice.glance.is_some(),
        "Back bell must not self-occlude Julian after slot remap"
    );
    // Front pillar at (0, 0) sits between player at (0, 2.5) and Back bell at (0, -2.5);
    // if cue.slot had not been remapped it would have skipped Front pillar instead!
    let eye = g.viewpoint();
    let ear = xz(eye.p, eye.eye);
    assert!(
        (g.sound_transmission(ear, ev.at, ev.emitter.as_ref(), ev.detached) - WALL_TRANSMISSION)
            .abs()
            < 1e-6,
        "Front pillar must still occlude Back bell from player"
    );

    // Also verify calling sound() BEFORE reversing w.props in the same rule.
    let before2 = g.sound_serial();
    edit(
        &mut g,
        r#"const target = nearestProp("Back bell", 0, -2.5);
        sound('knock', {at: target, range: 7, volume: 0.8});
        w.props.reverse()"#,
    );
    let ev2 = g.sounds_since(before2).next().unwrap().clone();
    assert!(ev2.at.xz().distance(vec2(0., -2.5)) < 0.05 && ev2.at.y > 0.9);
    assert!(
        ev2.emitter
            .as_ref()
            .and_then(|w| w.upgrade())
            .is_some_and(|id| std::sync::Arc::ptr_eq(&id, &back_id)),
        "sound() before w.props.reverse() must also remap to Back bell"
    );
}

#[test]
fn same_rule_ignite_and_extinguish_use_live_flame_origin_for_glance_logic() {
    let mut g = clear_hall();
    g.camera.p = vec2(0., 2.0);
    // Blackout limits vision to 4.5 m. Keep the fire out of sight and
    // the bell within earshot, so seeing the fire cannot mask a sound bug.
    edit(&mut g, "w.dark=true");
    g.people[0].pos = vec2(0., -4.5);
    assert!(!g.sees(0, vec2(0., 1.), 0.15));
    g.people[0].route.clear();
    g.people[0].intent.cancel();
    g.people[0].yaw = bearing(vec2(0., -1.));
    g.people[0].next = g.time() + 30.;
    g.people[0].notice = Default::default();
    g.people[0].observation = None;
    g.people[0].reaction = None;

    assert!(g.flame_origin().is_none() && !g.mood.fire);

    // Same-rule ignite + sound: live flame_origin() is Some(_) even before mood.fire syncs,
    // so Mira must NOT receive a calm bell glance or bell observation.
    let before_ign = g.sound_serial();
    edit(
        &mut g,
        "ignite(0, 1); sound('bell', {at: [0, 1.5, 0], range: 8})",
    );
    assert_eq!(g.sound_serial(), before_ign + 1);
    assert!(g.mood.fire && g.flame_origin().is_some());
    assert!(
        g.people[0].notice.glance.is_none(),
        "same-rule ignite must suppress calm bell glance via live flame_origin()"
    );
    assert_ne!(
        g.people[0].observation.as_deref(),
        Some("Heard a bell nearby.")
    );

    // Now fire is active (mood.fire == true). Same-rule extinguish + sound:
    // live flame_origin() becomes None before mood.fire syncs, so Mira MUST hear and glance!
    g.people[0].pos = vec2(0., -4.5);
    g.people[0].yaw = bearing(vec2(0., -1.));
    g.people[0].notice = Default::default();
    g.people[0].observation = None;
    g.people[0].reaction = None;
    let before_ext = g.sound_serial();
    edit(
        &mut g,
        "extinguish(); sound('bell', {at: [0, 1.5, 0], range: 8})",
    );
    assert_eq!(g.sound_serial(), before_ext + 1);
    assert!(!g.mood.fire && g.flame_origin().is_none());
    assert!(
        g.people[0]
            .notice
            .glance
            .is_some_and(|p| p.distance(vec2(0., 0.)) < 0.05),
        "same-rule extinguish must allow guest glance via live flame_origin()"
    );
    advance(&mut g, 1.1);
    assert!(
        facing_dot(&g.people[0], vec2(0., 0.)) > 0.85,
        "Mira should turn toward the bell after same-rule extinguish + sound"
    );
}

#[test]
fn guest_hearing_ignores_low_chair_checks_far_wall_face_and_cuts_off_at_two_walls() {
    let mut g = clear_hall();
    g.camera.p = vec2(0., 2.5);
    // Low chair at (0, -1.9) directly on the line from Mira's ear at (0, 1.56, 0.5)
    // to a low sound at (0, 0.20, -2.5).
    edit(&mut g, "create('chair', 0, -1.9)");
    g.people[0].pos = vec2(0., 0.5);
    g.people[0].route.clear();
    g.people[0].intent.cancel();
    g.people[0].yaw = bearing(vec2(0., 1.)); // facing away
    g.people[0].next = g.time() + 30.;
    g.people[0].notice = Default::default();
    g.people[0].observation = None;
    let ear = g.people[0].sight_point(1.56);
    let low_origin = vec3(0., 0.20, -2.5);
    assert!(
        g.nav.solids.iter().any(|s| s.top() <= 1.35
            && s.crosses(ear, low_origin)
            && !s.crosses(low_origin, low_origin)),
        "guest hearing ray should intersect the low chair"
    );
    assert!((g.sound_transmission(ear, low_origin, None, false) - 1.).abs() < 1e-6);
    // Distance ~3.3 m: clear range 6 m hears, muffled (1.32 m) would NOT hear.
    edit(&mut g, "sound('bell', {at: [0, 0.20, -2.5], range: 6})");
    assert!(
        g.people[0].notice.glance.is_some(),
        "low chair must not muffle guest hearing"
    );

    // Near vs far face of a single wall, then 2-wall cutoff.
    g.nav.solids.clear();
    g.nav.solids.push(Solid::base(0., -1.5, 6., 3., 0.4)); // z in [-1.7, -1.3]
    g.people[0].pos = vec2(0., 0.5);
    g.people[0].notice = Default::default();
    g.people[0].observation = None;
    // Near face at z = -1.3 (distance 1.8 m, range 4 m -> heard clearly).
    edit(&mut g, "sound('bell', {at: [0, 1.5, -1.3], range: 4})");
    assert!(
        g.people[0].notice.glance.is_some(),
        "sound on near wall face should be heard clearly"
    );
    // Far face at z = -1.7 (distance 2.2 m, muffled range 4 * 0.22 = 0.88 m -> NOT heard).
    g.people[0].notice = Default::default();
    g.people[0].observation = None;
    edit(&mut g, "sound('bell', {at: [0, 1.5, -1.7], range: 4})");
    assert!(
        g.people[0].notice.glance.is_none(),
        "sound on far wall face must be muffled out of range"
    );

    // Two walls cut off even a max-range (24 m) sound at 3.5 m distance!
    g.nav.solids.push(Solid::base(0., -2.5, 6., 3., 0.4));
    g.people[0].notice = Default::default();
    g.people[0].observation = None;
    edit(
        &mut g,
        "sound('bell', {at: [0, 1.5, -3.0], range: 24, volume: 1})",
    );
    assert!(
        g.people[0].notice.glance.is_none() && g.people[0].observation.is_none(),
        "two walls must completely cut off guest hearing"
    );
}

#[test]
fn dynamic_acoustic_query_muffles_solid_glass_ignores_nonsolid_and_low_and_preserves_visual_rays() {
    let mut g = clear_hall();
    g.set.present.fill(false);
    g.camera.p = vec2(0., 2.0);
    g.camera.yaw = 0.;
    g.camera.pitch = 0.;
    g.cut_camera();
    let eye = g.viewpoint();
    let ear = xz(eye.p, eye.eye);
    let origin = vec3(0., 1.5, -2.0);
    assert!((g.sound_transmission(ear, origin, None, false) - 1.).abs() < 1e-6);

    // Listen from either side of a thin pane. Backing up by even a few
    // centimetres would put both contact points on the listener's side.
    let verify = |g: &Game| {
        let source = |z| g.sound_transmission(ear, vec3(0., 1.5, z), None, false);
        assert_eq!(source(0.0125), 1.);
        assert_eq!(source(-0.0125), crate::sound::WALL_TRANSMISSION);
    };
    g.nav
        .solids
        .push(crate::navigation::Solid::base(0., 0., 3., 3., 0.025));
    verify(&g);
    g.nav.solids.pop();
    // 1. Solid tall glass moving pane: visual sight ray passes through, acoustic muffles.
    edit(
        &mut g,
        r#"animate("GlassPane", box("glass", [0, 1.5, 0], [3, 3, 0.025]), [0, 0],
            {solid: true, ground: false, face: false})"#,
    );
    verify(&g);
    assert!(
        g.fleet.clear_ray(ear, origin, None),
        "visual sight ray must still pass through glass"
    );
    assert!(
        (g.sound_transmission(ear, origin, None, false) - WALL_TRANSMISSION).abs() < 1e-6,
        "solid tall glass moving barrier must muffle sound"
    );

    // 2. Non-solid opaque moving ornament: visual sight ray blocks, acoustic passes through.
    edit(
        &mut g,
        r#"eraseMotion("GlassPane");
        animate("Ornament", box("stone", [0, 1.5, 0], [3, 3, 0.12]), [0, 0],
            {solid: false, ground: false, face: false})"#,
    );
    assert!(
        !g.fleet.clear_ray(ear, origin, None),
        "visual sight ray must still be blocked by opaque non-solid ornament"
    );
    assert!(
        (g.sound_transmission(ear, origin, None, false) - 1.).abs() < 1e-6,
        "non-solid moving ornament must not muffle sound"
    );

    // 3. Solid low moving barrier (top <= 1.35 m): ray crosses mesh, acoustic ignores it.
    let low_origin = vec3(0., 0.25, -2.0);
    edit(
        &mut g,
        r#"eraseMotion("Ornament");
        animate("LowCart", box("wood", [0, 0.5, 0], [1.4, 1.0, 0.6]), [0, -1.0],
            {solid: true, ground: false, face: false})"#,
    );
    assert!(
        !g.fleet.clear_ray(ear, low_origin, None),
        "ray to low sound should physically cross LowCart"
    );
    assert!(
        (g.sound_transmission(ear, low_origin, None, false) - 1.).abs() < 1e-6,
        "solid moving barrier below static height threshold must not muffle sound"
    );

    // 4. Solid glass door mounted on emitting prop skips self-occlusion while muffling others.
    edit(
        &mut g,
        r#"eraseMotion("LowCart");
        const cab = craft("GlassCase", 0, -2, [box("wood", [0, 1.0, 0], [0.5, 2.0, 0.5])]);
        animate("GlassDoor", [
            joint([box("glass", [0, 1.0, 0.45], [1.0, 1.8, 0.08])], {pivot: [0, 1.0, 0.45], slide: [0, 0.1, 0], solid: true})
        ], [cab.x, 0, cab.z], {mount: cab, pose: 0, solid: true})"#,
    );
    let before = g.sound_serial();
    edit(
        &mut g,
        r#"sound('bell', {at: nearestProp("GlassCase", 0, -2), range: 8})"#,
    );
    let ev = g.sounds_since(before).next().unwrap().clone();
    assert!(
        (g.sound_transmission(ear, ev.at, ev.emitter.as_ref(), ev.detached) - 1.).abs() < 1e-6,
        "emitting prop must still skip its own mounted solid glass door"
    );
    let behind_glass = vec3(0.4, 1.0, -2.5);
    assert!(
        g.fleet.clear_ray(ear, behind_glass, None),
        "visual ray still passes through mounted glass door"
    );
    assert!(
        (g.sound_transmission(ear, behind_glass, None, false) - WALL_TRANSMISSION).abs() < 1e-6,
        "unrelated sound behind mounted glass door must be muffled"
    );
}

#[test]
fn slotted_prop_uses_live_or_fallen_stand_pose_never_stale_cue_at() {
    let mut g = clear_hall();
    g.set.present.fill(false);

    // 1. Fallen candelabra stand resolves from live fallen stand.pose, not stale cue.at.
    edit(&mut g, "create('candelabra', 0, -2)");
    edit(&mut g, "impulse({x: 0, y: 0.93, z: -2}, 1, 0.5, [1, 0, 0])");
    advance(&mut g, 2.35);
    let stand = g
        .world
        .stands
        .iter()
        .find(|s| s.prop.at().distance(vec2(0., -2.)) < 0.05)
        .expect("created candelabra stand");
    assert!(!stand.upright, "candelabra should have toppled");
    let half_h = crate::dynamics::Stand::solid(Vec2::ZERO).center.y;
    let expected_fallen = stand.pose.transform_point3(Vec3::Y * half_h);
    assert!(
        expected_fallen.distance(vec3(0., 0., -2.)) > 0.25
            && expected_fallen.distance(crate::dynamics::Stand::solid(vec2(0., -2.)).center) > 0.25,
        "fallen stand pose should diverge from upright/base coordinates: {expected_fallen:?}"
    );
    let before_stand = g.sound_serial();
    edit(
        &mut g,
        "sound('metal', {at: nearestProp('candelabra', 0, -2), range: 8})",
    );
    let ev_stand = g.sounds_since(before_stand).next().unwrap().clone();
    assert!(
        ev_stand.at.distance(expected_fallen) < 1e-4,
        "fallen stand sound must emit at live fallen pose {expected_fallen:?}, got {:?}",
        ev_stand.at
    );

    // 2. Non-solid slotted prop moved/lifted after sound() in the same rule (and forged
    //    cue.at alongside valid slot) must resolve to current prop.at() + lift, never cue.at.
    edit(&mut g, "create('flowers', -2, -2)");
    let flowers_slot = g
        .mood
        .props
        .iter()
        .position(|p| p.asset == "flowers" && p.at().distance(vec2(-2., -2.)) < 0.05)
        .expect("flowers prop slot");
    assert!(g.hotel.prop_solids[flowers_slot].is_empty());

    let before_move = g.sound_serial();
    edit(
        &mut g,
        r#"const d = nearestProp('flowers', -2, -2);
        sound('whoosh', {at: d, range: 8});
        moveProp('flowers', -2, -2, 3, -4);
        styleProp('flowers', 3, -4, {lift: 1.5})"#,
    );
    let ev_moved = g.sounds_since(before_move).next().unwrap().clone();
    assert!(
        ev_moved.at.distance(vec3(3., 1.5, -4.)) < 1e-4,
        "slotted prop moved after sound() must use current prop.at()+lift, got {:?}",
        ev_moved.at
    );

    let before_forged = g.sound_serial();
    edit(
        &mut g,
        &format!(
            "edits.push({{kind:'sound',cue:{{kind:'bell',slot:{flowers_slot},at:[12,4,12],range:8,volume:.8,pitch:1}}}})"
        ),
    );
    let ev_forged = g.sounds_since(before_forged).next().unwrap().clone();
    assert!(
        ev_forged.at.distance(vec3(3., 1.5, -4.)) < 1e-4,
        "valid slot must ignore stale/forged cue.at, got {:?}",
        ev_forged.at
    );
}

#[test]
fn split_touching_walls_and_same_prop_dedup_regardless_of_nav_order_while_separate_walls_silence() {
    let mut g = clear_hall();
    g.set.present.fill(false);
    let ear = vec3(0., 1.5, 2.0);
    let origin = vec3(0., 1.5, -3.0);

    // 1. Single wall split into 3 touching/near-touching slices (5 mm seam) must muffle as
    //    ONE wall regardless of nav.solids order, including when the bridging slice is last.
    let slice_a = Solid::base(0., -0.20, 4., 3., 0.20); // z in [-0.30, -0.10]
    let slice_b = Solid::base(0., -0.405, 4., 3., 0.20); // z in [-0.505, -0.305] (5 mm gap)
    let slice_c = Solid::base(0., -0.605, 4., 3., 0.20); // z in [-0.705, -0.505] (touching)
    for order in [
        [slice_a, slice_b, slice_c],
        [slice_a, slice_c, slice_b],
        [slice_c, slice_a, slice_b],
    ] {
        g.nav.solids.clear();
        g.nav.solids.extend(order);
        assert!(
            (g.sound_transmission(ear, origin, None, false) - WALL_TRANSMISSION).abs() < 1e-6,
            "touching slices of one wall must count as 1 wall regardless of nav order"
        );
    }

    // 2. Side-by-side split wall crossed obliquely or along the seam counts as 1 wall.
    g.nav.solids.clear();
    g.nav.solids.push(Solid::base(-1.5, -0.5, 3., 3., 0.4)); // x in [-3, 0]
    g.nav.solids.push(Solid::base(1.5, -0.5, 3., 3., 0.4)); // x in [0, 3]
    assert!(
        (g.sound_transmission(vec3(-0.6, 1.5, 1.5), vec3(0.6, 1.5, -2.5), None, false)
            - WALL_TRANSMISSION)
            .abs()
            < 1e-6,
        "oblique ray crossing side-by-side wall seam must count as 1 wall"
    );
    assert!(
        (g.sound_transmission(ear, origin, None, false) - WALL_TRANSMISSION).abs() < 1e-6,
        "ray along side-by-side wall seam must count as 1 wall"
    );

    // 3. Genuinely separate walls (gap > 1 cm) still silence completely (0.0).
    g.nav.solids.clear();
    g.nav.solids.push(Solid::base(0., -0.20, 4., 3., 0.20)); // z in [-0.30, -0.10]
    g.nav.solids.push(Solid::base(0., -0.48, 4., 3., 0.20)); // z in [-0.58, -0.38] (8 cm gap)
    assert_eq!(
        g.sound_transmission(ear, origin, None, false),
        0.,
        "genuinely separate walls with 8 cm air gap must still silence sound"
    );

    // 4. Multi-solid single prop deduplicates by prop owner without swallowing an unrelated wall.
    let mut g2 = clear_hall();
    g2.set.present.fill(false);
    g2.camera.p = vec2(0., 2.0);
    g2.camera.yaw = 0.;
    g2.camera.pitch = 0.;
    g2.cut_camera();
    edit(
        &mut g2,
        r#"craft("DoubleScreen", 0, -0.5, [
            box("wood", [0, 1.5, 0.25], [2.4, 3.0, 0.12]),
            box("wood", [0, 1.5, -0.25], [2.4, 3.0, 0.12])
        ])"#,
    );
    let slot = g2
        .mood
        .props
        .iter()
        .position(|p| p.name() == "DoubleScreen")
        .expect("DoubleScreen prop");
    assert_eq!(g2.hotel.prop_solids[slot].len(), 2);
    assert!(
        (g2.sound_transmission(ear, origin, None, false) - WALL_TRANSMISSION).abs() < 1e-6,
        "spaced solids owned by one prop must deduplicate to 1 wall"
    );
    g2.nav.solids.push(Solid::base(0., -0.5, 2.4, 3., 0.12));
    assert_eq!(
        g2.sound_transmission(ear, origin, None, false),
        0.,
        "unrelated separate wall inside air gap of multi-solid prop must still silence"
    );

    // 5. Real hotel carved/jamb partition: oblique ray across touching jamb + infill + panel
    //    at z = 9 muffles as 1 wall instead of silencing.
    let mut g3 = clear_hall();
    g3.set.present.fill(false);
    edit(&mut g3, "carve(0, 1.5, 1.15)");
    let p_from = vec3(2.5, 1.5, 8.0);
    let p_to = vec3(3.5, 1.5, 10.0);
    let raw_hits = g3
        .nav
        .solids
        .iter()
        .filter(|s| s.top() > 1.35 && s.crosses(p_from, p_to))
        .count();
    assert!(
        raw_hits >= 2,
        "ray across z=9 partition jamb should intersect multiple touching solids, got {raw_hits}"
    );
    assert!(
        (g3.sound_transmission(p_from, p_to, None, false) - WALL_TRANSMISSION).abs() < 1e-6,
        "oblique ray through touching jamb + infill + panel of one partition must muffle as 1 wall"
    );
}
