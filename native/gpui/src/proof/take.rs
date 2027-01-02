//! Replay player input. A take sets the start camera once. After that the
//! simulation owns the viewpoint, including landings and portal crossings.
use crate::game::{Game, Input};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::{fs, path::Path, time::Instant};

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct Segment {
    frames: u32,
    forward: f32,
    right: f32,
    sprint: bool,
    crouch: bool,
    jump: bool,
    // Relative mouse movement in degrees, eased across this segment.
    look_right: f32,
    look_up: f32,
    press: Option<Key>,
    // Adjacent segments with hold: "v" share one continuous press.
    hold: Option<Key>,
    request: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Key {
    F,
    R,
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
        ensure!(matches!(s.hold, None | Some(Key::V)), "Only V can be held");
        ensure!(
            s.hold.is_none() || !matches!(s.press, Some(Key::V)),
            "Use either press or hold for V"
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
    fn start(&self, g: &mut Game, trace: bool) -> Result<()> {
        if let Some(words) = &self.request {
            let result = g
                .queue_request(words, true)
                .or_else(|| g.quick_effect(words))
                .context("Takes need an offline Architect request")??;
            if trace {
                println!("Architect   {result}");
            }
        }
        match self.press {
            Some(Key::F) => g.enter_dream()?,
            Some(Key::R) => g.wake()?,
            Some(Key::V) if g.carrying() => {
                ensure!(g.throw_carried(), "V could not throw this object");
                if trace {
                    println!("Throw");
                }
            }
            Some(Key::V) => {
                let before = g.equipment.activations;
                g.use_equipment();
                ensure!(before != g.equipment.activations, "V had no ready item");
                if trace {
                    if g.equipment.swings() {
                        println!("Swing     {}", g.equipment.name().unwrap_or_default());
                    } else {
                        println!("Trigger   {}", g.speech);
                    }
                }
            }
            Some(Key::X) => g.toggle_item(),
            Some(Key::Q) => ensure!(g.operate(), "Q had no target"),
            Some(Key::E) => {
                ensure!(
                    g.use_lens_control() || g.return_inside() || g.use_fixture(),
                    "E had no scenery target; looking at {}",
                    g.sightline(2.65).brief(g, 0)
                );
                if trace {
                    println!("Interact   {}", g.speech);
                }
            }
            None => (),
        }
        g.input = Input {
            forward: self.forward,
            right: self.right,
            sprint: self.sprint,
            crouch: self.crouch,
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
    sample: &mut dyn FnMut(&Game) -> Result<()>,
) -> Result<()> {
    play(&load(file)?, g, sample, &mut frame)
}

fn load(file: &Path) -> Result<Vec<Segment>> {
    ensure!(
        file.is_file() && fs::metadata(file)?.len() <= 65536,
        "Use a take file up to 64 KiB"
    );
    parse(&fs::read(file)?)
}

fn play(
    segments: &[Segment],
    g: &mut Game,
    sample: &mut dyn FnMut(&Game) -> Result<()>,
    frame: &mut impl FnMut(u32, &Game) -> Result<()>,
) -> Result<()> {
    replay(segments, g, sample, frame, true)
}

fn replay(
    segments: &[Segment],
    g: &mut Game,
    sample: &mut dyn FnMut(&Game) -> Result<()>,
    frame: &mut impl FnMut(u32, &Game) -> Result<()>,
    trace: bool,
) -> Result<()> {
    let mut index = 0;
    let mut held = false;
    let result = segments.iter().try_for_each(|s| {
        if held && (s.hold.is_none() || matches!(s.press, Some(Key::F | Key::R))) {
            g.release_trigger();
            held = false;
        }
        s.start(g, trace).with_context(|| format!("At frame {index}"))?;
        if trace && matches!(s.press, Some(Key::F | Key::R)) {
            println!("Frame {index} · {} · {}", g.dives.path_label(), g.status());
        }
        if !held && s.hold.is_some() {
            ensure!(g.trigger_ready(), "At frame {index}: V had no ready item");
            g.press_trigger();
            held = true;
        }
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
            // The active scene owns the clock. A dive resumes a guest’s
            // suspended time, and a kick swaps back during advance itself.
            let before = g.ui_tick();
            let epoch = g.dives.epoch;
            g.advance(1. / 60.);
            let woke = epoch != g.dives.epoch;
            ensure!(
                g.r.outcome == 0 && (woke || g.ui_tick() == before + 1),
                "Dream ended during frame {index}"
            );
            if woke {
                held = false;
                g.release_trigger();
            }
            sample(g)?;
            if tick % 2 == 1 {
                frame(index, g)?;
                index += 1;
            }
        }
        if !trace {
            return Ok(());
        }
        let view = g.excursion.as_ref().map_or(g.camera, |e| e.camera);
        println!(
            "#{index:04}  eye {:.3},{:.3},{:.3}  yaw {:.1}  pitch {:.1}  t={:.2}  rate {}  gravity {}  pressure {}  stage {}  hits {}  queued {:?}  lobby {:?}  crossings {}",
            view.p.x,
            view.eye,
            view.p.y,
            view.yaw.to_degrees(),
            view.pitch.to_degrees(),
            g.time(),
            g.mood.time_scale,
            g.mood.gravity,
            g.r.tension,
            g.status(),
            g.hits,
            g.queue.ids(),
            g.excursion.as_ref().and_then(|e| e.lobby()),
            g.crossings
        );
        Ok(())
    });
    // A failed sample or frame write must also let go.
    if held {
        g.release_trigger();
    }
    g.input = Input::default();
    result
}

#[derive(Clone, Copy)]
struct Timing {
    scene: i32,
    depth: usize,
    crossing: bool,
    step_ms: f64,
    frame_ms: f64,
}

// Use the same two simulation ticks per image as --sequence. Include the
// input at a segment boundary (especially F/R) in that first frame. Keep
// file parsing, warmup, readback and printing out of the measurements.
fn measure(
    segments: &[Segment],
    g: &mut Game,
    mut draw: impl FnMut(&Game) -> Result<()>,
) -> Result<Vec<Timing>> {
    let mut times = Vec::with_capacity(segments.iter().map(|s| s.frames as usize).sum());
    let mut previous = g.scene_id();
    let mut start = Instant::now();
    replay(
        segments,
        g,
        &mut |_| Ok(()),
        &mut |_, g| {
            let render = Instant::now();
            draw(g)?;
            let frame_ms = render.elapsed().as_secs_f64() * 1000.;
            let scene = g.scene_id();
            times.push(Timing {
                scene,
                depth: if g.set.memory.is_some() {
                    g.dives.depth()
                } else {
                    g.set.depth as usize
                },
                crossing: scene != previous,
                step_ms: (render - start).as_secs_f64() * 1000.,
                frame_ms,
            });
            previous = scene;
            start = Instant::now();
            Ok(())
        },
        false,
    )?;
    Ok(times)
}

pub(super) fn benchmark(
    path: &Path,
    g: &mut Game,
    renderer: &mut super::Renderer,
    seed: u32,
    quality: &str,
) -> Result<()> {
    use serde_json::json;
    let segments = load(path)?;
    let mut draw = |game: &Game| {
        let mut view = game.view();
        view.camera = game.player_camera();
        renderer.offscreen(view)
    };
    // Prime the starting view without advancing the game or visiting any
    // of the destinations. First visits and returns remain distinguishable.
    for _ in 0..12 {
        draw(g)?;
    }
    let times = measure(&segments, g, draw)?;
    let meta = json!({
        "kind": "meta", "bench": "take", "seed": seed, "quality": quality,
        "adapter": renderer.description, "size": renderer.size(), "n": times.len(),
        "ticks_per_frame": 2,
    });
    println!("{meta}");
    for (frame, t) in times.iter().enumerate() {
        let sample = json!({
            "kind": "sample", "frame": frame, "scene": t.scene, "depth": t.depth,
            "crossing": t.crossing, "step_ms": t.step_ms, "frame_ms": t.frame_ms,
            "total_ms": t.step_ms + t.frame_ms,
        });
        println!("{sample}");
    }
    let mut summary = json!({"kind": "summary", "bench": "take", "n": times.len()});
    for (key, values) in [
        ("step", times.iter().map(|t| t.step_ms).collect::<Vec<_>>()),
        ("frame", times.iter().map(|t| t.frame_ms).collect()),
        (
            "total",
            times.iter().map(|t| t.step_ms + t.frame_ms).collect(),
        ),
    ] {
        super::edits::distribution(&mut summary, key, values);
    }
    println!("{summary}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn benchmark_follows_the_player_and_labels_only_the_first_frame_after_each_crossing() {
        let mut g = Game::new(1737325).unwrap();
        g.dives.loadout = crate::mastery::Loadout::staged(2);
        g.start();
        let take = parse(include_bytes!("../../takes/descend.json")).unwrap();
        let times = measure(&take, &mut g, |_| Ok(())).unwrap();
        assert_eq!(times.len(), 831);
        let crossings: Vec<_> = times
            .iter()
            .enumerate()
            .filter(|(_, t)| t.crossing)
            .map(|(i, t)| (i, t.depth))
            .collect();
        assert_eq!(
            crossings,
            [(99, 1), (212, 2), (356, 3), (691, 2), (731, 1), (771, 0)]
        );
        assert_eq!(g.notes.len(), 1);
        assert_eq!(g.scene_id(), times[0].scene);
    }

    #[test]
    fn lantern_take_rebuilds_only_the_deepest_room_and_returns_through_every_parent() {
        let mut g = Game::new(1737325).unwrap();
        g.dives.loadout = crate::mastery::Loadout::staged(2);
        g.start();
        let take = parse(include_bytes!("../../takes/lanterns.json")).unwrap();
        let mut parents = [None; 3];
        let mut props = Vec::new();
        let times = measure(&take, &mut g, |game| {
            let depth = game.dives.depth();
            let count = game.mood.props.len();
            if let Some(slot) = parents.get_mut(depth) {
                let key = (game.scene_id(), count);
                assert_eq!(*slot.get_or_insert(key), key);
            } else if props.last() != Some(&count) {
                props.push(count);
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(times.len(), 403);
        assert_eq!(props.len(), 9);
        for (i, count) in props.iter().enumerate() {
            assert_eq!(*count, props[0] + i % 2);
        }
        let wakes: Vec<_> = times
            .iter()
            .enumerate()
            .skip(357)
            .filter(|(_, t)| t.crossing)
            .map(|(i, t)| (i, t.depth))
            .collect();
        assert_eq!(wakes, [(388, 2), (393, 1), (398, 0)]);
    }

    #[test]
    fn benchmark_tracks_the_portrait_contract_outside_the_guest_stack() {
        let mut g = Game::new(1737324).unwrap();
        g.enable_frame();
        g.start();
        super::super::face_guest(&mut g, 0).unwrap();
        let take = parse(br#"[{"frames":2,"press":"f"},{"frames":1,"press":"r"}]"#).unwrap();
        let times = measure(&take, &mut g, |_| Ok(())).unwrap();
        assert_eq!(
            times
                .iter()
                .map(|t| (t.depth, t.crossing))
                .collect::<Vec<_>>(),
            [(1, true), (1, false), (0, true)]
        );
    }

    #[test]
    fn descend_take_extracts_a_clue_on_foot_and_walks_the_entire_stack_back() {
        let mut g = Game::new(1737325).unwrap();
        g.dives.loadout = crate::mastery::Loadout::staged(2);
        g.start();
        let take = parse(include_bytes!("../../takes/descend.json")).unwrap();
        let mut sequence = Vec::new();
        let mut found_sealed_vault = false;
        play(&take, &mut g, &mut |_| Ok(()), &mut |_, g| {
            found_sealed_vault |=
                g.dives.depth() == 3 && g.feet >= 3.7 && g.safe_discovered && g.has_sealed_safe();
            let owner = g.set.memory.map(|w| w.room.host.as_str());
            if sequence.last() != Some(&owner) {
                sequence.push(owner);
            }
            Ok(())
        })
        .unwrap();
        assert!(found_sealed_vault);
        assert_eq!(
            sequence,
            [
                None,
                Some("Mira"),
                Some("Ada"),
                Some("Nico"),
                Some("Ada"),
                Some("Mira"),
                None
            ]
        );
        assert_eq!(g.notes.len(), 1);
        assert!(
            g.notes[0].starts_with("Nico")
                && g.notes[0].contains(crate::data::NAMES[g.dream.answer])
        );
        assert_eq!(g.r.outcome, 0);
    }
    #[test]
    fn a_take_wakes_to_the_suspended_clock_and_can_resume_it() {
        let mut g = Game::new(1737325).unwrap();
        g.start();
        g.advance(4.2);
        super::super::face_guest(&mut g, 0).unwrap();
        let take = parse(
            br#"[{"frames":8,"press":"f"},{"frames":3,"press":"r"},{"frames":2,"press":"f"}]"#,
        )
        .unwrap();
        let mut clocks = Vec::new();
        play(&take, &mut g, &mut |_| Ok(()), &mut |_, g| {
            clocks.push((g.dives.depth(), g.ui_tick()));
            Ok(())
        })
        .unwrap();
        assert_eq!(clocks[7], (1, 16));
        assert_eq!(clocks[10], (0, 258));
        assert_eq!(clocks[12], (1, 20));
        g.r.ticks = g.r.deadline - 1;
        play(
            &parse(br#"[{"frames":4}]"#).unwrap(),
            &mut g,
            &mut |_| Ok(()),
            &mut |_, _| Ok(()),
        )
        .unwrap();
        assert_eq!(g.dives.depth(), 0);
    }
    #[test]
    fn press_past_a_guard_and_escape_by_rebuilding_the_partition() {
        // A live dragon within 15 m now outranks warning and hunting, so rehearse
        // the guard-warning -> shove -> 2 hits -> rebuild-partition escape with a
        // non-threat Impossible edit, and verify the dragon take stays peaceful.
        let dragon_take = parse(include_bytes!("../../takes/attention.json")).unwrap();
        let mut dragon_game = Game::new(1737324).unwrap();
        dragon_game.start();
        let mut dragon_stop = false;
        play(
            &dragon_take,
            &mut dragon_game,
            &mut |_| Ok(()),
            &mut |_, g| {
                dragon_stop |= g.people.iter().any(|p| p.warning > 0. || p.shove > 0.);
                Ok(())
            },
        )
        .unwrap();
        assert!(
            !dragon_stop && dragon_game.hits == 0,
            "guests warned or struck the player with a live dragon 8.5 m behind them"
        );

        let guard_json = include_str!("../../takes/attention.json")
            .replace("create('dragon',0,-1)", "mezzanine(true)")
            .replace(
                r#"{"forward":-1,"right":0.2,"sprint":true,"frames":18}"#,
                r#"{"forward":-1,"right":0.65,"sprint":true,"frames":22}"#,
            )
            .replace(
                r#"{"request":"js:restoreWall()","frames":173}"#,
                r#"{"request":"js:restoreWall()","frames":169}"#,
            );
        let take = parse(guard_json.as_bytes()).unwrap();
        let mut g = Game::new(1737324).unwrap();
        g.start();
        let (mut looking, mut stop, mut shoves, mut hits, mut hidden) = (false, false, 0, 0, 0.);
        let mut event = None;
        let wardrobe =
            crate::wardrobe::Wardrobe::load(&crate::data::Resources::locate().unwrap().wardrobe)
                .unwrap();
        let mut warning = None;
        let mut transition = 0;
        play(&take, &mut g, &mut |_| Ok(()), &mut |_, g| {
            // Use the same skin as the renderer. Clearing the warning on the
            // first tick of pursuit used to pop a hand down nearly a metre.
            let palms = |i: usize| {
                wardrobe
                    .sample(i, &g.people[i].motion, g.time(), Default::default())
                    .palms
            };
            if !g.hunted() {
                if let Some(i) = g.people.iter().position(|p| p.warning > 0.9) {
                    warning = Some((i, palms(i)));
                }
            } else if let Some((i, prev)) = &mut warning
                && transition < 12
            {
                let current = palms(*i);
                for (before, after) in prev.iter().zip(current) {
                    assert!(
                        before.distance(after) < 0.16,
                        "jumped from {before:?} to {after:?}"
                    );
                }
                *prev = current;
                transition += 1;
            }
            if g.r.tension < crate::vigilance::CHALLENGE {
                looking |= (crate::data::NAMES.len()..g.people.len())
                    .any(|i| g.unrest.looks(i, g.time()) && g.people[i].attention > 0.65);
            }
            stop |= g.people.iter().any(|a| a.warning > 0.85);
            if let Some((id, _, violent)) = g.pressure_sound().1
                && Some(id) != event
            {
                event = Some(id);
                if violent {
                    hits += 1;
                } else {
                    shoves += 1;
                    assert_eq!(g.hits, 0);
                    assert!(!g.hunted());
                }
            }
            if g.hunted() && g.status() == "Searching" {
                assert!(g.camera.p.y > 9.);
                hidden += 1. / 30.;
            }
            Ok(())
        })
        .unwrap();
        assert!(looking && stop && hidden > 4.5);
        assert_eq!(transition, 12);
        assert_eq!((shoves, hits), (1, 2));
        assert_eq!(
            (g.hunted(), g.hits, g.r.tension, g.r.outcome),
            (false, 0, 48, 0)
        );
    }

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
            let take = parse(path.as_bytes()).unwrap();
            play(&take, &mut g, &mut |_| Ok(()), &mut |_, g| {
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
            r#"[{"frames":1,"hold":"q"}]"#,
            r#"[{"frames":1,"hold":"v","press":"v"}]"#,
        ] {
            assert!(parse(s.as_bytes()).is_err());
        }
    }
    #[test]
    fn a_hold_spans_camera_moves_and_releases_on_stop_or_error() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        let take = parse(
            br#"[
                {"frames":12,"request":"js:equip('lantern')","press":"v"},
                {"frames":12,"hold":"v"},
                {"frames":1,"hold":"v","look_right":5},
                {"frames":1},
                {"frames":1,"hold":"v"}
            ]"#,
        )
        .unwrap();
        let mut ticks = 0;
        play(
            &take,
            &mut g,
            &mut |g| {
                let uses = match ticks {
                    0..24 => 1,
                    24..52 => 2,
                    _ => 3,
                };
                assert_eq!(g.equipment.activations, uses, "tick {ticks}");
                if ticks < 24 || (50..52).contains(&ticks) {
                    assert!(!g.equipment.held, "tick {ticks}");
                }
                ticks += 1;
                Ok(())
            },
            &mut |_, _| Ok(()),
        )
        .unwrap();
        assert_eq!(ticks, 54);
        assert!(!g.equipment.held);

        g.advance(0.5);
        let take = parse(br#"[{"frames":1,"hold":"v","right":1}]"#).unwrap();
        let result = play(
            &take,
            &mut g,
            &mut |_| anyhow::bail!("sample failed"),
            &mut |_, _| Ok(()),
        );
        assert_eq!(result.unwrap_err().to_string(), "sample failed");
        assert_eq!(g.equipment.activations, 4);
        assert!(!g.equipment.held);
        assert_eq!(g.input.right, 0.);
    }
    #[test]
    fn motion_and_time_are_sampled_through_the_play_loop() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        let at = g.camera.p;
        let mut frames = vec![];
        let take=parse(br#"[{"frames":18,"right":1},{"frames":12,"look_right":45,"request":"js:timeScale(.5);w.gravity=.2","jump":true}]"#).unwrap();
        let mut ticks = 0;
        let mut sample = |g: &Game| {
            ticks += 1;
            assert_eq!(g.ui_tick(), ticks);
            Ok(())
        };
        play(&take, &mut g, &mut sample, &mut |i, g| {
            frames.push((i, g.step_no));
            Ok(())
        })
        .unwrap();
        assert_eq!(ticks, 60);
        assert_eq!(frames.len(), 30);
        assert_eq!(frames[29], (29, 48));
        assert!(g.camera.p.x - at.x > 1. && g.camera.eye > 1.82);
        assert!((g.camera.yaw.to_degrees() + 45.).abs() < 0.05);
        assert_eq!(g.input.right, 0.);
    }
}
