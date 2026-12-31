//! Playtest stress suite: cruel rule combinations, edge-case inputs,
//! repeated commands, collision/railing/fountain bounds, multi-layer
//! wake cleanup, determinism, guest invariants and live preset switching.
use super::*;
use crate::{
    bridge::Company,
    game::Input,
    graphics::Preset,
    liquid::{Form, Wish},
    render::Renderer,
    wardrobe::CAST,
};

fn assert_finite_game(g: &Game, label: &str) {
    assert!(
        g.camera.p.is_finite()
            && g.camera.eye.is_finite()
            && g.camera.yaw.is_finite()
            && g.camera.pitch.is_finite()
            && g.camera.roll.is_finite(),
        "{label}: non-finite camera {:?}",
        (g.camera.p, g.camera.eye, g.camera.yaw, g.camera.pitch)
    );
    assert!(
        g.feet.is_finite() && g.lift.is_finite(),
        "{label}: non-finite feet/lift"
    );
    for (i, p) in g.people.iter().enumerate() {
        if !g.set.present[i] {
            continue;
        }
        assert!(
            p.pos.is_finite() && p.yaw.is_finite() && p.floor.is_finite() && p.collapse.is_finite(),
            "{label}: guest {i} non-finite {:?}",
            (p.pos, p.yaw, p.floor, p.collapse)
        );
        assert!(
            p.floor >= -0.02 && p.floor <= g.headroom(p.pos) + 0.5,
            "{label}: guest {i} bad floor {} at {:?}",
            p.floor,
            p.pos
        );
    }
}

#[test]
fn empty_whitespace_huge_and_hostile_requests_never_panic_or_corrupt() {
    let mut g = scene(SEED);
    let mut company = Company::new(&Resources::locate().unwrap(), true);
    let huge_words = "make it snow ".repeat(8_000);
    let huge_js = format!("js:{}", "w.snow=1;".repeat(2_000));
    let huge_and = "make it snow and ".repeat(400);
    let emoji = "🔥🌊✨".repeat(2_000);
    let cases: Vec<&str> = vec![
        "",
        "   ",
        "\n\t\r  ",
        "js:",
        "js:   ",
        "js:\0",
        "js:while(true){}",
        "js:function f(){return f()}f()",
        "js:w.gravity=NaN",
        "js:w.gravity=Infinity",
        "js:w.gravity=-5",
        "js:timeScale(0)",
        "js:timeScale(-1)",
        "js:timeScale(NaN)",
        "js:timeScale(999)",
        "js:lens({style:'nonexistent'})",
        "js:craft('x',NaN,0,[box('wood',[0,0,0],[1,1,1])])",
        "js:ignite(NaN,0,0)",
        "js:roam('nowhere')",
        "in 0 seconds make it snow",
        "in 999999 seconds make it snow",
        "cancel 0",
        "cancel 999",
        "cancel last",
        "clear queue",
        &huge_words,
        &huge_js,
        &huge_and,
        &emoji,
    ];
    for req in cases {
        let _ = g.queue_request(req, true);
        let _ = g.quick_effect(req);
        company.ask(&mut g, Channel::Architect, req, false);
        g.tick();
        let label: String = req.chars().take(32).collect();
        assert_finite_game(&g, &label);
    }
}

#[test]
fn repeating_every_offline_request_ten_times_stays_stable() {
    let commands = [
        "start the first dance",
        "take a group photo",
        "start the toast",
        "make it snow",
        "stop snow",
        "make it rain",
        "clear weather",
        "lights out",
        "turn on the lights",
        "open garage",
        "restore wall",
        "open balcony",
        "close balcony",
        "tip a candle",
        "extinguish",
        "restore the candles",
        "soak the carpet",
        "ignite the carpet",
        "summon a dragon",
        "lift the water",
        "make the water remember Mira",
        "let the water fall",
        "fold the city",
        "unfold the city",
        "open a portal",
        "clear portals",
        "build a mezzanine",
        "clear mezzanine",
        "build endless stairs",
        "clear stairs",
        "build a mobius strip",
        "clear mobius strip",
        "build fifth lift",
        "clear fifth lift",
        "build three galleries",
        "clear three galleries",
        "build water loop",
        "reverse water",
        "clear water loop",
        "raise mountains",
        "make rolling hills",
        "flatten hills",
        "reset environment",
        "slow time to 20%",
        "normal speed",
        "gravity 20%",
        "zero gravity",
        "normal gravity",
        "give me a lantern",
        "give me a hammer",
        "give me an extinguisher",
        "give me a pistol",
        "unequip",
        "freeze Mira",
        "thaw Mira",
        "kill Julian",
        "revive Julian",
        "tear Mira's dress",
        "mend Mira's dress",
        "undo",
        "redo",
    ];
    for cmd in commands {
        let mut g = scene(SEED);
        g.automatic = false;
        for rep in 0..10 {
            g.r.tension = 0;
            let _ = g.quick_effect(cmd);
            for _ in 0..3 {
                g.tick();
            }
            assert_finite_game(&g, &format!("{cmd} #{rep}"));
            assert_eq!(g.r.outcome, 0, "{cmd} #{rep} ended dream unexpectedly");
        }
    }
}

#[test]
fn cruel_combinations_hold_invariants_across_ticks() {
    // 1. Gravity off during the dance + jumping player
    {
        let mut g = scene(SEED);
        edit(&mut g, "stage('dance')");
        advance(&mut g, 9.5);
        assert_eq!(g.people[0].gesture, Gesture::Duet);
        edit(&mut g, "w.gravity=0");
        g.jump();
        g.input.forward = 1.;
        for _ in 0..180 {
            g.tick();
            assert_finite_game(&g, "dance_nograv");
            assert!(g.feet >= 0. && g.feet <= g.headroom(g.camera.p) + 0.01);
        }
        edit(&mut g, "w.gravity=1");
        advance(&mut g, 2.);
        assert_finite_game(&g, "dance_nograv_restore");
    }

    // 2. Fire next to water figure + swapping water figures
    {
        let mut g = scene(SEED);
        g.automatic = false;
        edit(&mut g, "waterFigure('Mira');ignite(0,2.5,0)");
        g.r.tension = 0;
        advance(&mut g, 3.);
        assert!(g.liquid.is_some() && g.mood.fire);
        assert_finite_game(&g, "fire_waterfig");
        edit(&mut g, "waterFigure('Julian')");
        g.r.tension = 0;
        advance(&mut g, 2.);
        assert_eq!(
            g.mood.water,
            Some(Wish::Figure {
                who: "Julian".into()
            })
        );
        assert_finite_game(&g, "fire_waterfig_swap");
    }

    // 3. Fold the city while it rains (indoors + roaming on street)
    {
        let mut g = scene(SEED);
        g.automatic = false;
        edit(&mut g, "fold({angle:90});shower('rain')");
        g.r.tension = 0;
        advance(&mut g, 2.);
        assert_finite_game(&g, "fold_rain_hotel");
        edit(&mut g, "roam('street')");
        g.r.tension = 0;
        g.input.forward = 1.;
        advance(&mut g, 2.);
        assert!(g.excursion.is_some());
        assert_finite_game(&g, "fold_rain_street");
    }

    // 4. Freeze time while a guest falls, stasis mid-collapse/panic, then revive/thaw
    {
        let mut g = scene(SEED);
        g.r.tension = 0;
        edit(&mut g, "kill('Julian')");
        advance(&mut g, 0.25);
        assert!(g.people[1].collapse > 0. && g.people[1].collapse < 1.);
        edit(&mut g, "timeScale(0.05);w.gravity=0.2;stasis('Mira',true)");
        let c0 = g.people[1].collapse;
        g.advance(1.0); // 1 real second = 0.05 dream seconds
        assert!(g.people[1].collapse >= c0);
        assert!(g.people[0].frozen());
        edit(
            &mut g,
            "revive('Julian');stasis('Mira',false);timeScale(1);w.gravity=1",
        );
        advance(&mut g, 1.5);
        assert!(g.alive(1) && !g.people[0].frozen());
        assert_finite_game(&g, "freeze_fall");
    }
}

#[test]
fn player_cannot_climb_terrace_railing_or_clip_into_fountain_or_walls() {
    let mut g = scene(SEED);
    g.automatic = false;
    // Place on terrace right in front of north railing (z = -16.94)
    g.camera.p = vec2(0., -15.5);
    g.camera.yaw = 0.; // facing -Z toward railing
    g.cut_camera();
    for grav in [1.0_f32, 0.15, 0.0] {
        g.mood.gravity = grav;
        g.input = Input {
            forward: 1.,
            sprint: true,
            ..Default::default()
        };
        for tick in 0..90 {
            if tick % 20 == 0 {
                g.jump();
            }
            g.tick();
            assert!(
                g.camera.p.y > -16.85,
                "escaped over terrace railing at gravity={grav}: {:?}",
                g.camera.p
            );
            assert!(
                g.nav.player(g.camera.p, 0.),
                "stuck in railing solid at gravity={grav}: {:?}",
                g.camera.p
            );
        }
        g.feet = 0.;
        g.lift = 0.;
        g.camera.p = vec2(0., -15.5);
    }

    // Jump into the fountain in normal and low gravity
    if let Some(&f) = g.hotel.fountains.first() {
        for grav in [1.0_f32, 0.2, 0.0] {
            g.mood.gravity = grav;
            g.camera.p = g.nav.nearest(f + vec2(0., 2.2));
            g.camera.yaw = bearing(g.camera.p - f);
            g.cut_camera();
            g.input = Input {
                forward: 1.,
                sprint: true,
                ..Default::default()
            };
            for tick in 0..90 {
                if tick % 18 == 0 {
                    g.jump();
                }
                g.tick();
                assert!(
                    g.nav.player(g.camera.p, 0.),
                    "stuck inside fountain at gravity={grav}: {:?} (fountain {f:?})",
                    g.camera.p
                );
                assert!(g.feet >= 0., "sank under floor at fountain: {}", g.feet);
            }
        }
    }
}

#[test]
fn guests_never_clip_walls_sink_float_or_vibrate_across_seeds() {
    for seed in [1737324, 1737325, 1737326, 613998] {
        let mut g = scene(seed);
        g.automatic = false;
        let mut last_dir = [Vec2::ZERO; CAST];
        let mut reversals = [0u32; CAST];
        for tick in 0..600 {
            let before: [Vec2; CAST] = std::array::from_fn(|i| g.people[i].pos);
            g.tick();
            assert_finite_game(&g, &format!("seed {seed} tick {tick}"));
            for i in 0..CAST {
                if !g.alive(i) {
                    continue;
                }
                let p = g.people[i].pos;
                // Halfway into a chair they are still on open floor.
                let clear = g.nav.player(p, 0.)
                    || g.party.is_chair_seated(i)
                        && g.party.seated_clear_in(i, &g.hotel, &g.nav, p);
                assert!(
                    clear,
                    "seed {seed} tick {tick}: guest {i} inside wall/solid at {p:?}"
                );
                let step = p - before[i];
                if step.length_squared() > 1e-6 {
                    let dir = step.normalize();
                    if last_dir[i] != Vec2::ZERO && dir.dot(last_dir[i]) < -0.5 {
                        reversals[i] += 1;
                    }
                    last_dir[i] = dir;
                }
            }
            // Check non-dancing alive guests never collapse onto the exact same point
            if tick % 30 == 0 {
                for i in 0..CAST {
                    if !g.alive(i) || g.people[i].gesture == Gesture::Duet {
                        continue;
                    }
                    for j in (i + 1)..CAST {
                        if !g.alive(j) || g.people[j].gesture == Gesture::Duet {
                            continue;
                        }
                        let d = g.people[i].pos.distance(g.people[j].pos);
                        assert!(
                            d > 0.25,
                            "seed {seed} tick {tick}: guests {i} and {j} overlapping ({d:.3}m) at {:?}",
                            g.people[i].pos
                        );
                    }
                }
            }
        }
        let max_rev = reversals.iter().copied().max().unwrap_or(0);
        assert!(
            max_rev < 40,
            "seed {seed}: guest vibrating in place ({max_rev} direction reversals in 600 ticks)"
        );
    }
}

#[test]
fn waking_clears_dream_layer_water_fire_snow_and_lens_and_separates_liquid_runs() {
    let mut g = scene(1737325);
    g.dives.loadout = crate::mastery::Loadout::staged(2);
    // Start water in Hotel first
    g.automatic = false;
    edit(&mut g, "waterFigure('Julian')");
    g.r.tension = 0;
    advance(&mut g, 0.5);
    let hotel_run = g.liquid.as_ref().unwrap().run;
    assert_eq!(
        g.liquid
            .as_ref()
            .unwrap()
            .beat(g.liquid.as_ref().unwrap().tick)
            .unwrap()
            .form,
        Form::Figure(1)
    );

    // Dive into Mira's dream and start water, snow, rain, lens, low grav, slow time
    crate::proof::face_guest(&mut g, 0).unwrap();
    g.enter_dream().unwrap();
    g.automatic = false;
    advance(&mut g, 0.5);
    edit(
        &mut g,
        "waterFigure('Ada');w.snow=1;lens({style:'cyanotype'});timeScale(0.25);w.gravity=0.3",
    );
    g.r.tension = 0;
    advance(&mut g, 0.5);
    let mira_run = g.liquid.as_ref().unwrap().run;
    assert_ne!(
        hotel_run, mira_run,
        "different dream layers must not collide on Liquid::run={hotel_run}"
    );

    // Wake back to Hotel: Mira's dream's snow, lens, timeScale, gravity must not leak
    g.wake().unwrap();
    assert_eq!(g.mood.snow, 0.);
    assert_eq!(
        g.mood.environment.lens.style,
        crate::environment::ArtStyle::Natural
    );
    assert_eq!(g.mood.time_scale, 1.0);
    assert_eq!(g.mood.gravity, 1.0);
    assert_eq!(g.liquid.as_ref().unwrap().run, hotel_run);
}

#[test]
#[ignore = "Metal GPU readback check; run with --ignored"]
fn water_and_quality_preset_switching_render_cleanly_on_gpu() {
    let res = Resources::locate().unwrap();
    let inst = wgpu::Instance::default();
    let mut r = Renderer::with_quality(
        &res,
        &inst,
        None,
        320,
        180,
        Preset::Balanced.graphics().quality_args(),
    )
    .unwrap();

    // 1. After 32s (> MEMORY = 1500 ticks), a fresh renderer must still draw the water figure.
    let mut wet = scene(SEED);
    wet.automatic = false;
    wet.camera.p = vec2(0., 6.2);
    wet.camera.yaw = 0.;
    wet.camera.pitch = -0.13;
    wet.cut_camera();
    edit(&mut wet, "waterFigure('Mira')");
    wet.r.tension = 0;
    advance(&mut wet, 32.0);
    assert!(
        wet.liquid.as_ref().unwrap().tick > 1500,
        "expected wrapped beat history"
    );
    let wet_img = r.readback(wet.view(), false).unwrap();
    wet.liquid = None;
    let dry_img = r.readback(wet.view(), false).unwrap();
    let changed = dry_img
        .pixels()
        .zip(wet_img.pixels())
        .filter(|(a, b)| {
            (u32::from(a[0].abs_diff(b[0]))
                + u32::from(a[1].abs_diff(b[1]))
                + u32::from(a[2].abs_diff(b[2])))
                > 36
        })
        .count();
    assert!(
        changed > 400,
        "water figure vanished past beat memory (only {changed} changed pixels)"
    );

    // 2. Swapping Mira -> Julian on the same Liquid::run must rebuild Fluid with Julian's actor.
    let mut g = scene(SEED);
    g.automatic = false;
    edit(&mut g, "waterFigure('Mira')");
    g.r.tension = 0;
    advance(&mut g, 1.0);
    let _ = r.readback(g.view(), false).unwrap();
    assert_eq!(r.water_actor(), Some(0));
    edit(&mut g, "waterFigure('Julian')");
    g.r.tension = 0;
    advance(&mut g, 0.5);
    let _ = r.readback(g.view(), false).unwrap();
    assert_eq!(
        r.water_actor(),
        Some(1),
        "Fluid kept Mira's costume after swapping to Julian"
    );

    // 3. Live quality preset switching with active water, fire, and snow.
    edit(&mut g, "ignite(0,2.5,0);w.snow=1");
    g.r.tension = 0;
    advance(&mut g, 1.0);
    for preset in [
        Preset::High,
        Preset::Ultra,
        Preset::Balanced,
        Preset::Performance,
        Preset::Ultra,
        Preset::Performance,
        Preset::High,
    ] {
        let gfx = preset.graphics();
        let [w, h] = gfx.scaled_size([640, 360]);
        gfx.apply_to_renderer(&mut r);
        r.resize(w, h, None).unwrap();
        g.tick();
        let frame = r.readback(g.view(), false).unwrap();
        let (min, max) = frame
            .pixels()
            .fold((255u8, 0u8), |(lo, hi), p| (lo.min(p[1]), hi.max(p[1])));
        assert!(
            max - min >= 20,
            "blank frame after switching to {preset:?} ({w}x{h})"
        );
    }
}
