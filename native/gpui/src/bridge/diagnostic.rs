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
