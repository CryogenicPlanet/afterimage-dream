//! A keyboard and mouse pilot for regression runs. Uses scene positions only to
//! aim and plan. All movement is integrated by the player controller.
use crate::{
    data::{bearing, heading, xz},
    game::{Game, Input, clearance},
};
use anyhow::{Context, Result, bail, ensure};
use glam::{Vec2, Vec3};

pub fn aim(g: &mut Game, target: Vec2, pitch: f32) {
    let yaw = bearing(g.camera.p - target);
    let a = g.camera.yaw - yaw;
    g.look(
        a.sin().atan2(a.cos()) / 0.0032,
        (g.camera.pitch - pitch) / 0.0032,
    );
}
fn drive(
    g: &mut Game,
    mut target: impl FnMut(&Game) -> Vec2,
    approach: f32,
    pitch: f32,
) -> Result<()> {
    let mut steering = Vec2::ZERO;
    let mut route = Vec::new();
    let mut previous = g.camera.p;
    for tick in 0..60 * 34 {
        let goal = target(g);
        let from = g.camera.p;
        if from.distance(goal) < approach {
            g.input = Input::default();
            for _ in 0..12 {
                g.tick();
            }
            aim(g, target(g), pitch);
            return Ok(());
        }
        if tick % 18 == 0 || route.is_empty() {
            let nearby = g
                .people
                .iter()
                .enumerate()
                .filter(|(i, b)| {
                    g.set.present[*i] && b.pos.distance(goal) > 0.72 && b.pos.distance(from) < 9.
                })
                .map(|(i, b)| (b.pos, clearance(i) + 0.135))
                .collect::<Vec<_>>();
            let end = if g.nav.clear(goal) {
                goal
            } else {
                g.nav.nearest(goal)
            };
            route = g
                .nav
                .around(from, end, &nearby)
                .or_else(|| g.nav.route(from, end))
                .unwrap_or_default();
            while route.len() > 1 && route.last().unwrap().distance(from) < 0.235 {
                route.pop();
            }
            steering = if tick > 0 && previous.distance(from) < 0.09 {
                (goal - from).normalize_or_zero().perp()
                    * if (tick / 90) % 2 == 0 { 1. } else { -1. }
            } else {
                Vec2::ZERO
            };
            previous = from;
        }
        let next = route.last().copied().unwrap_or(goal);
        if next.distance(from) < 0.16 && route.len() > 1 {
            route.pop();
            continue;
        }
        let wanted = if steering != Vec2::ZERO {
            from + steering
        } else {
            next
        };
        aim(g, wanted, -0.04);
        g.input = Input {
            forward: 1.,
            sprint: from.distance(goal) > 4.5 && next.distance(from) > 1.48,
            ..Default::default()
        };
        let dir = -heading(g.camera.yaw);
        ensure!(
            dir.dot((wanted - from).normalize_or_zero()) > 0.99,
            "camera drift"
        );
        g.tick();
        ensure!(
            g.nav.player(g.camera.p, 0.),
            "walked through a solid at {:?}",
            g.camera.p
        );
        ensure!(g.r.outcome == 0, "unexpected ending {}", g.ending());
    }
    bail!(
        "walk stopped at {:?} en route to {:?}, next {:?}",
        g.camera.p,
        target(g),
        route.last()
    );
}
pub fn face_actor(g: &mut Game, id: usize) -> Result<()> {
    drive(g, |s| s.people[id].pos, 2.49, -0.015)?;
    ensure!(
        g.focus() == Some(id) && g.can_talk(id),
        "could not address {id} at {:?}",
        g.camera.p
    );
    Ok(())
}
// A projected distance can put the pilot directly underneath a fixture.
// Keep the stair mouths and landings in order, braking before each turn.
fn walk_floors(g: &mut Game, goal: Vec3) -> Result<()> {
    let start = xz(g.camera.p, g.feet);
    let mut route = g
        .nav
        .path_3d(start, goal)
        .with_context(|| format!("no walk from {start:?} to {goal:?}"))?;
    for _ in 0..60 * 34 {
        let Some(&next) = route.last() else {
            g.input = Input::default();
            for _ in 0..12 {
                g.tick();
            }
            ensure!(
                xz(g.camera.p, g.feet).distance(goal) < 0.35,
                "missed landing {goal:?}"
            );
            return Ok(());
        };
        let d = next.distance(g.camera.p);
        if d < 0.09 {
            route.pop();
            continue;
        }
        aim(g, next, -0.04);
        g.input = Input {
            forward: (d * 1.75).min(1.),
            sprint: d > 1.48,
            ..Default::default()
        };
        g.tick();
        ensure!(
            g.nav.player(g.camera.p, g.feet),
            "walked through a solid at {:?}",
            xz(g.camera.p, g.feet)
        );
        ensure!(g.r.outcome == 0, "unexpected ending {}", g.ending());
    }
    bail!(
        "walk stopped at {:?} en route to {goal:?}, next {:?}",
        xz(g.camera.p, g.feet),
        route.last()
    )
}

pub fn face_fixture(g: &mut Game, id: &str) -> Result<()> {
    let point = g.location(id).unwrap();
    let floor = g.set.memory.map_or(0., |world| world.place_floor(id));
    if floor > 0. || g.feet > 0. {
        let goal = match id {
            // The route to the seam ends outside the false wall. Once the
            // panel is gone, walk through the opening to the safe itself.
            "memory" if g.safe_opened => xz(point + Vec2::Y * 1.35, floor),
            "memory" | "seam" => g.vault_approach_3d().context("missing vault approach")?,
            _ => xz(point, floor),
        };
        walk_floors(g, goal)?;
        aim(g, point, -0.39);
    } else {
        drive(g, |_| point, 1.94, -0.39)?;
    }
    ensure!(
        g.fixture().is_some_and(|(key, _)| key == id),
        "expected {id} at {point:?}, got {:?} from {:?}",
        g.fixture(),
        g.camera.p
    );
    Ok(())
}
pub fn walk_to(g: &mut Game, point: Vec2) -> Result<()> {
    drive(g, |_| point, 1.25, 0.)
}

// Step through the graph with normal player movement. The destination
// changes only when the controller actually clears a threshold.
pub fn walk_lift(g: &mut Game, room: u16, goal: Vec2) {
    for _ in 0..245 {
        let e = g.excursion.as_mut().unwrap();
        let v = e.lift().unwrap();
        let mut delta = goal - e.camera.p;
        if v.room() != room {
            let along = if goal.y.abs() < 0.01 { 0 } else { 1 };
            delta[along] = -goal[along].signum() * 3.2;
        }
        if v.room() == room && delta.length() < 0.04 {
            g.input.forward = 0.;
            for _ in 0..18 {
                g.tick();
            }
            return;
        }
        e.camera.yaw = bearing(-delta);
        g.input.forward = (delta.length() * 0.69).min(1.);
        let steps = e.body.steps();
        g.tick();
        assert!(g.excursion.as_ref().unwrap().body.steps() - steps < 2);
    }
    panic!(
        "missed {room} at {goal:?}, got {:?}",
        g.excursion.as_ref().unwrap().camera.p
    );
}
pub fn lift_circuit(g: &mut Game, dir: f32) -> u16 {
    g.input.sprint = true;
    let path = if dir > 0. {
        [121, 222, 212, 211]
    } else {
        [151, 552, 512, 511]
    };
    let mut here = 111;
    let mut previous = Vec2::Y * 3.2;
    walk_lift(g, here, previous);
    for (n, next) in [Vec2::X * dir, Vec2::NEG_Y, Vec2::NEG_X * dir, Vec2::Y]
        .into_iter()
        .zip(path)
    {
        let exit = n * 3.2;
        walk_lift(g, here, previous + exit);
        walk_lift(g, here, exit);
        previous = -exit;
        here = next;
        walk_lift(g, here, previous);
    }
    g.input.sprint = false;
    walk_lift(g, here, Vec2::NEG_Y * 2.96);
    here
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{data::*, game::Mode};
    use glam::vec2;
    const SEED: u32 = 1737324;

    #[test]
    fn hotel_on_foot() -> Result<()> {
        for (index, clue, goal) in [
            (0, "garage", vec2(0., 13.3)),
            (1, "suites", vec2(21.95, -1.6)),
            (2, "garage", vec2(0., 13.3)),
        ] {
            let mut g = Game::new(SEED + index)?;
            g.start();
            if clue == "garage" {
                g.quick_effect("open garage").unwrap()?;
            }
            walk_to(&mut g, goal)?;
            ensure!(g.notes.is_empty(), "knowledge from proximity alone");
            let q = g
                .hotel
                .traces
                .iter()
                .find(|t| t.room == clue)
                .unwrap()
                .point;
            drive(&mut g, |_| vec2(q.x, q.z), 2.08, -0.64)?;
            if g.has_sealed_safe() && clue == "suites" {
                ensure!(g.use_fixture(), "sealed strongbox did not respond");
                ensure!(!g.opened.contains(clue), "strongbox opened without breach");
                g.quick_effect("crack the safe").unwrap()?;
            }
            ensure!(
                g.use_fixture(),
                "cannot inspect {} from {:?} (aim {:?})",
                clue,
                g.camera.p,
                q
            );
            ensure!(
                g.opened.contains(clue),
                "never saw {clue}, at {:?}",
                g.camera.p
            );
            let proof = g.notes.iter().find_map(|line| {
                (2..=5).find(|&i| {
                    line.contains(NAMES[i])
                        || (index == 0 && line.contains(&format!("tagged {}", &NAMES[i][..1])))
                })
            });
            println!(
                "{} · {clue} via WASD in {:.2} seconds {:?}",
                g.title(),
                g.time(),
                g.notes
            );
            let id = proof.ok_or_else(|| anyhow::anyhow!("no identification from {clue}"))?;
            g.mode(Mode::Notes(Some(id)));
            g.answer(id);
            ensure!(g.r.outcome == 1, "incorrect identification");
        }
        Ok(())
    }

    #[test]
    fn private_conversations_on_foot() -> Result<()> {
        use crate::{
            bridge::Company,
            game::{Channel, Follow},
        };
        for i in 0..3 {
            let mut g = Game::new(SEED + i)?;
            let mut c = Company::new(&Resources::locate()?, true);
            g.start();
            let who = Channel::Guest(0);
            let question = &g.dream.mission().confidence.as_ref().unwrap().request;
            face_actor(&mut g, 0)?;
            c.ask(&mut g, who, "Hi", false);
            assert!(g.overheard(0));
            c.ask(&mut g, who, question, false);
            assert!(!g.opened.contains("confidence"));
            c.ask(&mut g, who, "Could we talk in private?", false);
            assert_eq!(g.people[0].follow, Some(Follow::Player));
            c.ask(&mut g, Channel::Architect, "Open the balcony", false);
            walk_to(&mut g, vec2(8., -12.9))?;
            for _ in 0..28 * 60 {
                if g.can_talk(0) && !g.overheard(0) {
                    break;
                }
                g.tick();
            }
            println!(
                "Walked to {:?}. Mira at {:?}. Listeners {:?}. {}s",
                g.camera.p,
                g.people[0].pos,
                g.people
                    .iter()
                    .enumerate()
                    .filter(|(i, p)| *i != 0 && p.pos.distance(g.people[0].pos) < 3.65)
                    .map(|(i, p)| (i, p.pos))
                    .collect::<Vec<_>>(),
                g.time()
            );
            ensure!(
                g.can_talk(0) && !g.overheard(0),
                "Could not get a private moment away from the ballroom"
            );
            face_actor(&mut g, 0)?;
            c.ask(&mut g, who, question, false);
            assert!(!g.opened.contains("confidence"));
            for site in ["garden", "kitchen", "garage"] {
                assert!(g.inspect(site));
                c.ask(
                    &mut g,
                    who,
                    &format!("Explain what I found in the {site}."),
                    false,
                );
            }
            ensure!(
                g.opened.contains("confidence"),
                "Did not confide: {}",
                g.speech
            );
            let response = g.dialogue.context(who);
            let choice = (2..=5)
                .find(|&n| response.contains(NAMES[n]))
                .ok_or_else(|| anyhow::anyhow!("no name in reply"))?;
            g.answer(choice);
            ensure!(g.r.outcome == 1, "bad confidence");
        }
        Ok(())
    }

    fn play_nested(seed: u32, settle: bool) -> Result<()> {
        let mut g = Game::new(seed)?;
        g.enable_frame();
        g.start();
        face_actor(&mut g, 0)?;
        g.enter_dream()?;
        if settle {
            for _ in 0..66 {
                g.tick();
            }
        }
        face_actor(&mut g, 2)?;
        g.enter_dream()?;
        if settle {
            for _ in 0..66 {
                g.tick();
            }
        }
        for key in ["caption", "sheet"] {
            face_fixture(&mut g, key)?;
            ensure!(g.use_fixture());
        }
        ensure!(g.contract().unwrap().memory().is_some());
        g.wake()?;
        face_fixture(&mut g, "camera")?;
        ensure!(g.use_fixture());
        walk_to(&mut g, vec2(-1., 7.))?;
        g.advance(18.);
        ensure!(
            g.contract().unwrap().idea().is_some() && g.set.exposure.is_some(),
            "seed {seed} (settle={settle}) missed the shutter: {}",
            g.speech
        );
        g.wake()?;
        g.advance(25.);
        ensure!(
            g.r.outcome == 1 && g.set.exposure.is_some(),
            "seed {seed} (settle={settle}) missed the wedding: {}",
            g.speech
        );
        Ok(())
    }

    #[test]
    fn nested_on_foot() -> Result<()> {
        play_nested(SEED, false)
    }

    #[test]
    fn nested_hotel_portrait_clears_bystanders() -> Result<()> {
        play_nested(2061001, false)?;
        for seed in [
            2061001, 1987000, 2002838, 3277797, 3499529, 100000, 1234567, 2500000, 3999999,
        ] {
            play_nested(seed, true)?;
        }
        Ok(())
    }
}
