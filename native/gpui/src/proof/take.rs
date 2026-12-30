//! Replay player input. A take sets the start camera once. After that the
//! simulation owns the viewpoint, including landings and portal crossings.
use crate::game::{Game, Input};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::{fs, path::Path};

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct Segment {
    frames: u32,
    forward: f32,
    right: f32,
    sprint: bool,
    jump: bool,
    // Relative mouse movement in degrees, eased across this segment.
    look_right: f32,
    look_up: f32,
    press: Option<Key>,
    request: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Key {
    Q,
    E,
    V,
    X,
}

fn parse(bytes: &[u8]) -> Result<Vec<Segment>> {
    let segments: Vec<Segment> = serde_json::from_slice(bytes)?;
    ensure!((1..=96).contains(&segments.len()), "Use 1–96 segments");
    let mut frames = 0;
    for s in &segments {
        ensure!(
            (1..=900).contains(&s.frames) && frames + s.frames <= 900,
            "Use 1–900 frames total at 30 fps"
        );
        frames += s.frames;
        ensure!(
            s.forward.abs() <= 1. && s.right.abs() <= 1.,
            "Movement axes are between -1 and 1"
        );
        ensure!(
            s.look_right.abs() <= 720. && s.look_up.abs() <= 180.,
            "Use degrees for mouse turns"
        );
        ensure!(
            s.request
                .as_ref()
                .is_none_or(|r| !r.trim().is_empty() && r.len() <= 4096),
            "Empty or oversized request"
        );
    }
    Ok(segments)
}
impl Segment {
    fn start(&self, g: &mut Game) -> Result<()> {
        if let Some(words) = &self.request {
            let result = g
                .queue_request(words, true)
                .or_else(|| g.quick_effect(words))
                .context("Takes need an offline Architect request")??;
            println!("Architect   {result}");
        }
        match self.press {
            Some(Key::V) => {
                let before = g.equipment.activations;
                g.use_equipment();
                ensure!(before != g.equipment.activations, "V had no ready item");
                println!("Trigger   {}", g.speech);
            }
            Some(Key::X) => g.equipment.toggle(),
            Some(Key::Q) => ensure!(g.operate(), "Q had no target"),
            Some(Key::E) => ensure!(
                g.return_inside() || g.use_fixture(),
                "E had no scenery target"
            ),
            None => (),
        }
        g.input = Input {
            forward: self.forward,
            right: self.right,
            sprint: self.sprint,
            ..Default::default()
        };
        if self.jump {
            g.jump()
        }
        Ok(())
    }
}
pub(super) fn run(
    file: &Path,
    g: &mut Game,
    mut frame: impl FnMut(u32, &Game) -> Result<()>,
) -> Result<()> {
    ensure!(
        file.is_file() && fs::metadata(file)?.len() <= 65536,
        "Use a take file up to 64 KiB"
    );
    play(&parse(&fs::read(file)?)?, g, &mut frame)
}

fn play(
    segments: &[Segment],
    g: &mut Game,
    frame: &mut impl FnMut(u32, &Game) -> Result<()>,
) -> Result<()> {
    let start = g.ui_tick();
    let mut index = 0;
    for s in segments {
        s.start(g).with_context(|| format!("At frame {index}"))?;
        let ticks = 2 * s.frames;
        let eased = |n: u32| {
            let t = n as f32 / ticks as f32;
            t * t * (3. - 2. * t)
        };
        for tick in 0..ticks {
            let step = eased(tick + 1) - eased(tick);
            g.look(
                step * s.look_right.to_radians() / Game::MOUSE_SCALE,
                -step * s.look_up.to_radians() / Game::MOUSE_SCALE,
            );
            g.advance(1. / 60.);
            if tick % 2 == 1 {
                ensure!(
                    g.ui_tick() == start + 2 * (index + 1),
                    "Dream ended during frame {index}"
                );
                frame(index, g)?;
                index += 1;
            }
        }
        let view = g.excursion.as_ref().map_or(g.camera, |e| e.camera);
        println!(
            "#{index:04}  eye {:.3},{:.3},{:.3}  yaw {:.1}  pitch {:.1}  t={:.2}  rate {}  gravity {}  pressure {}  queued {:?}  lobby {:?}  crossings {}",
            view.p.x,
            view.eye,
            view.p.y,
            view.yaw.to_degrees(),
            view.pitch.to_degrees(),
            g.time(),
            g.mood.time_scale,
            g.mood.gravity,
            g.r.tension,
            g.queue.ids(),
            g.excursion.as_ref().and_then(|e| e.lobby()),
            g.crossings
        );
    }
    g.input = Input::default();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_jewels_can_be_solved_on_foot_from_the_invitation() {
        for (words, path, rate) in [
            (
                "Scatter a sapphire into twelve pieces",
                r#"[{"frames":15,"right":0.97455},{"frames":34,"forward":1,"look_up":3.44},{"frames":35}]"#,
                1.,
            ),
            (
                "Slow time when the moons align",
                r#"[{"frames":15,"right":0.97455},{"frames":38,"forward":1,"look_up":3.44},{"frames":18,"right":1},{"frames":26,"look_right":-45,"look_up":18.5},{"frames":42}]"#,
                0.5,
            ),
        ] {
            let mut g = Game::new(613998).unwrap();
            g.start();
            g.quick_effect(words).unwrap().unwrap();
            assert_eq!(g.queue.ids().len(), 1);
            assert_eq!(g.queue.sight_hint(g.camera), None);
            let mut held = false;
            play(&parse(path.as_bytes()).unwrap(), &mut g, &mut |_, g| {
                held |= g
                    .queue
                    .sight_hint(g.camera)
                    .is_some_and(|s| s.contains("Hold the join"));
                Ok(())
            })
            .unwrap();
            assert!(held && g.queue.is_empty(), "{words} at {:?}", g.camera.p);
            assert_eq!(g.mood.time_scale, rate);
            if rate == 1. {
                assert!(g.mood.news.contains("gold"));
            }
        }
    }
    #[test]
    fn rejects_cut_corner_inputs() {
        for s in [
            "[]",
            r#"[{"frames":2,"teleport":[1,2,3]}]"#,
            r#"[{"frames":3,"right":-1.1}]"#,
            r#"[{"frames":501},{"frames":400}]"#,
        ] {
            assert!(parse(s.as_bytes()).is_err());
        }
    }
    #[test]
    fn motion_and_time_are_sampled_through_the_play_loop() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        let at = g.camera.p;
        let mut frames = vec![];
        let take=parse(br#"[{"frames":18,"right":1},{"frames":12,"look_right":45,"request":"js:timeScale(.5);w.gravity=.2","jump":true}]"#).unwrap();
        play(&take, &mut g, &mut |i, g| {
            frames.push((i, g.step_no));
            Ok(())
        })
        .unwrap();
        assert_eq!(frames.len(), 30);
        assert_eq!(frames[29], (29, 48));
        assert!(g.camera.p.x - at.x > 1. && g.camera.eye > 1.82);
        assert!((g.camera.yaw.to_degrees() + 45.).abs() < 0.05);
        assert_eq!(g.input.right, 0.);
    }
}
