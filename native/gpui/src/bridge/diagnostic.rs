//! Optional, synthetic, headless live check. It exercises the very same
//! script and session path used by a double-clicked bundle. Never run this
//! from an offline check, normal launch, or CI.
use super::*;
use crate::{
    data::{NAMES, bearing, heading, xz},
    game::Follow,
    journal::Journal,
};

fn turn(company: &mut Company, game: &mut Game, who: Channel, line: &str) -> Result<()> {
    let key = (game.set.depth as i32, who);
    let model = company.models.for_channel(who);
    let start = Instant::now();
    company.ask(game, who, line, false);
    let mut last = start;
    loop {
        let now = Instant::now();
        game.advance(now.duration_since(last).as_secs_f64());
        last = now;
        company.poll(game);
        let session = company.sessions.get(&key).with_context(|| {
            format!(
                "{} lost its {} session. Check python3, the CLI and its login.",
                who.name(),
                model.id()
            )
        })?;
        if session.turn.is_none() {
            ensure!(
                !company.local_roles[usize::from(who != Channel::Architect)],
                "{} produced no reply or action",
                model.id()
            );
            println!(
                "{} · {} · {:.2}s",
                who.name(),
                model.id(),
                start.elapsed().as_secs_f32()
            );
            return Ok(());
        }
        ensure!(
            start.elapsed() < Duration::from_secs(55),
            "{} timed out",
            model.id()
        );
        thread::sleep(Duration::from_millis(10));
    }
}

pub fn agent_check(res: &Resources, models: Models, root: &Path) -> Result<()> {
    let mut c = Company::new(res, false).with_models(models);
    let mut g = Game::new(1737324)?;
    g.start();
    g.journal = Some(Journal::create(root, &g, Some(models))?);
    // Only the synthetic, player-initiated prompts below may use inference.
    g.automatic = false;
    let id = g.dream.witness;
    let who = Channel::Guest(id);
    let q = g.people[id].pos;
    g.camera.p = (0..16)
        .map(|i| q + heading(i as f32 * std::f32::consts::PI / 8.) * 1.34)
        .find(|&p| g.nav.clear(p) && g.nav.line(xz(p, 1.63), xz(q, 1.5)))
        .context("No place to talk")?;
    g.camera.yaw = bearing(g.camera.p - q);
    ensure!(g.can_talk(id), "Witness out of range");
    turn(
        &mut c,
        &mut g,
        who,
        "Hi, I'm Rowan. What happened to the two bags in the garage? Who loaded them?",
    )?;
    let witnessed = g.speech.contains(NAMES[g.dream.answer]);
    turn(
        &mut c,
        &mut g,
        who,
        "Please say my name and follow me to the garden.",
    )?;
    let remembered = g.speech.contains("Rowan");
    let following = g.people[id].follow == Some(Follow::Player);
    g.camera = crate::stage::Camera::default();
    turn(
        &mut c,
        &mut g,
        Channel::Architect,
        "Could you make a brass telescope standing on a wooden tripod, pointing at the stars, with a blue lens, on the aisle at x=1 z=-3?",
    )?;
    let designed = g.mood.props.iter().any(|p| p.design.is_some());
    g.save_frame();
    println!("Witness {witnessed} · recall {remembered} · follow {following} · design {designed}");
    ensure!(
        witnessed && remembered && following && designed && !g.save_issue,
        "Inspect the synthetic run for unsuccessful actions"
    );
    Ok(())
}

#[cfg(test)]
fn playtest() -> Result<(Company, Game)> {
    let mut g = Game::new(613998)?;
    g.start();
    g.automatic = false;
    let mut c = Company::new(&Resources::locate()?, false);
    c.prewarm_architect(&g);
    Ok((c, g))
}

#[test]
#[ignore = "live Terra, three synthetic player requests"]
fn architect_playtest_replay() -> Result<()> {
    let (mut c, mut g) = playtest()?;
    let mut ask = |g: &mut Game, at: f32, text: &str| -> Result<()> {
        if g.time() < at {
            g.advance((at - g.time()).into());
        }
        ensure!(
            g.r.outcome == 0,
            "Dream ended before {text} at {}",
            g.time()
        );
        turn(&mut c, g, Channel::Architect, text)?;
        println!(
            "{:.1}s · {}",
            g.time(),
            g.dialogue.context(Channel::Architect)
        );
        Ok(())
    };
    ask(&mut g, 74., "give me a gun")?;
    assert_eq!(g.equipment.tool, Some(crate::equipment::Tool::Pistol));
    assert!(g.equipment.ready());
    ask(&mut g, 104., "let the groom catch on fire")?;
    assert!(g.people[1].burning() && g.mood.fire);
    assert!(g.world.fire.origin.is_none());
    ask(&mut g, 124., "the groom should drop dead")?;
    assert!(!g.alive(1) && g.alive(0));
    Ok(())
}

#[test]
#[ignore = "live Terra, invent a new tool and use it twice"]
fn architect_playtest_invention() -> Result<()> {
    let (mut c, mut g) = playtest()?;
    turn(
        &mut c,
        &mut g,
        Channel::Architect,
        "Invent a working orrery I can carry in my hand. Delicate nested brass orbits, tiny glass planets and a star. First click makes it snow and slows time to a third, second click clears the snow and restores normal time.",
    )?;
    ensure!(
        g.equipment.ready() && g.equipment.tool.is_none(),
        "No new tool: {}",
        g.dialogue.context(Channel::Architect)
    );
    assert_eq!(g.mood.snow, 0.);
    g.use_equipment();
    ensure!(
        g.mood.snow > 0. && (g.mood.time_scale - 1. / 3.).abs() < 0.02,
        "First click failed: {}",
        g.speech
    );
    g.advance(1.2);
    g.use_equipment();
    ensure!(
        g.mood.snow == 0. && g.mood.time_scale == 1.,
        "Second click failed: {}",
        g.speech
    );
    Ok(())
}

#[test]
#[ignore = "live Terra, an original automatic with sustained fire"]
fn architect_playtest_automatic() -> Result<()> {
    let (mut c, mut g) = playtest()?;
    turn(
        &mut c,
        &mut g,
        Channel::Architect,
        "Give me an AK-47 in my hands. I want to hold down fire.",
    )?;
    ensure!(
        g.equipment.ready() && g.equipment.automatic(),
        "Expected a functioning automatic rifle, got {:?}.",
        g.equipment.name()
    );
    ensure!(g.equipment.activations == 0, "Weapon fired while equipping");
    g.camera.pitch = 0.52;
    g.cut_camera();
    g.press_trigger();
    g.advance(0.59);
    g.release_trigger();
    let count = g.equipment.activations;
    ensure!((3..=10).contains(&count), "{count} activations");
    g.advance(0.55);
    ensure!(count == g.equipment.activations, "Didn't stop on release");
    Ok(())
}

#[test]
#[ignore = "live Terra, delayed actions on two first-person creations"]
fn architect_playtest_projectiles() -> Result<()> {
    for explosive in [true, false] {
        let (mut c, mut g) = playtest()?;
        turn(
            &mut c,
            &mut g,
            Channel::Architect,
            if explosive {
                "Give me an ornate brass rocket launcher in my hands. On click it should shoot a real rocket, blow a walkable hole in a wall and hit anyone behind that breach."
            } else {
                "Invent a long hand-held frost astrolabe with opals and spinning brass rings. On click it fires a blue ball that travels through the air. Only when the ball hits a surface, make it snow heavily and put the dream into quarter speed."
            },
        )?;
        ensure!(
            g.equipment.ready() && g.equipment.tool.is_none(),
            "Missing invention. {}",
            g.speech
        );
        ensure!(
            g.world.flight.serial == 0 && g.mood.snow == 0. && g.mood.time_scale == 1.,
            "Changed before click"
        );
        // Aim after generation so no inference call needs to know the test's target.
        for (i, a) in g.people.iter_mut().enumerate() {
            a.pos = glam::vec2(0.015 * i as f32, 4.7);
            a.floor = 0.;
        }
        // A nearby guest should be hit only after the wall stops shielding them.
        g.people[8].pos = glam::vec2(6.4, -8.66);
        g.camera.p = glam::vec2(6.4, -2.6);
        ensure!(g.nav.player(g.camera.p, 0.), "Invalid firing point");
        g.camera.yaw = 0.;
        g.camera.pitch = -0.084;
        g.cut_camera();
        g.use_equipment();
        ensure!(
            g.world.flight.serial == 0 && g.mood.snow == 0. && g.mood.time_scale == 1.,
            "Skipped the flight"
        );
        for _ in 0..180 {
            g.step_flight();
            if g.world.flight.serial > 0 || g.mood.snow > 0. {
                break;
            }
        }
        let success = if explosive {
            g.world.flight.bursts.first().is_some_and(|v| v.fractured)
                && g.nav.clear(glam::vec2(6.4, -8.))
                && !g.alive(8)
        } else {
            g.mood.snow >= 0.5 && (g.mood.time_scale - 0.25).abs() < 0.01
        };
        ensure!(success, "Impact of {:?}: {}", g.equipment.name(), g.speech);
        println!("{} · {}", g.equipment.name().unwrap_or("Tool"), g.speech);
    }
    Ok(())
}

/// One fresh session for an unassisted invention. Keep the subject out of
/// the prompt library and capture tool retries as well as the final reply.
#[test]
#[ignore = "live Terra, set DREAM_TEST_PLAYER_LINE to one synthetic request"]
fn architect_probe() -> Result<()> {
    let line = std::env::var("DREAM_TEST_PLAYER_LINE").context("Set DREAM_TEST_PLAYER_LINE")?;
    ensure!(!line.trim().is_empty(), "Empty playtest");
    let (mut c, mut g) = playtest()?;
    let before = g.mood.props.len();
    let before_lights = g.scene_lights();
    println!("View {:?}, yaw {:.3}  ·  {line}", g.camera.p, g.camera.yaw);
    turn(&mut c, &mut g, Channel::Architect, &line)?;
    println!("Reply  ·  {}", g.dialogue.context(Channel::Architect));
    for p in g.mood.props.iter().skip(before) {
        println!(
            "Placed  ·  {} at {:?}  lift {:.3}  support {:?}",
            p.name(),
            p.at(),
            p.finish.lift.unwrap_or_default(),
            p.support.as_ref().and_then(|s| s.name(&g.mood))
        );
    }
    for (i, person) in g.people.iter().enumerate().filter(|(_, p)| p.frozen()) {
        println!(
            "Stopped  ·  {} at {:?}",
            crate::life::actor_name(i),
            person.pos
        );
    }
    let lights = g.scene_lights();
    for (from, to, lens) in lights.iter().flatten() {
        println!("Light  ·  {from:?} → {to:?}  {lens:?}");
    }
    ensure!(
        lights != before_lights
            || g.mood.props.iter().skip(before).any(|p| p.design.is_some())
            || g.fleet.active()
            || g.equipment.ready()
            || g.people.iter().any(|p| p.frozen()),
        "No new design, tool, vehicle, light change or stopped person in the scene"
    );
    Ok(())
}
