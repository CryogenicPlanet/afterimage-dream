//! Queue actual releases on the dream clock. A slow display frame can
//! contain several shots, and one device callback can drain several frames.
use super::{Game, RATE, Voice, shot};
use crate::{game::DT, hand::report::Exhaust};
use glam::Vec2;

// Two 80 ms frames at 3x, including a lost update. Ignore older history.
const WINDOW: f64 = RATE * 0.5;
const PER_TICK: f64 = RATE / 60.;

#[derive(Clone, Copy)]
struct Round {
    tick: u32,
    // Source frames since ignition. Negative while waiting. Independent
    // of the pitch variation of the individual report and its echoes.
    elapsed: f64,
    voices: [Voice; 3],
}

#[derive(Clone, Copy, Default)]
pub(super) struct Batch([Option<Round>; 8]);

impl Batch {
    // The activation counter also covers non-firearms. Only play releases
    // the simulation kept, even if the player switched tools before polling.
    pub(super) fn collect(&mut self, g: &Game, delta: u32) {
        let e = &g.equipment;
        let mut slots = self.0.iter_mut().rev();
        for (id, age, pulse) in e.report.releases().rev() {
            if e.activations.wrapping_sub(id) >= delta {
                break;
            }
            if pulse.exhaust != Exhaust::Powder {
                continue;
            }
            let ticks = (age / DT).round() as u32;
            if ticks as f64 * PER_TICK > WINDOW {
                break;
            }
            let Some(slot) = slots.next() else { break };
            *slot = Some(Round {
                tick: g.step_no.saturating_sub(ticks),
                elapsed: 0.,
                voices: shot::sound(g, id, pulse),
            });
        }
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.0.iter().flatten().count()
    }
}

// Separate from the room, contacts and crowd. Keep a full 1.4 s decay at
// 15 rounds/s plus the small backlog above, without stealing their slots.
#[derive(Default)]
pub(super) struct Gunfire {
    playing: [Option<Round>; 30],
    last: Option<usize>,
}

impl Gunfire {
    pub(super) fn push(&mut self, batch: Batch) {
        for mut round in batch.0.into_iter().flatten() {
            if let Some(last) = self.last.and_then(|i| self.playing[i].as_ref()) {
                // If a callback drains a whole stale queue, drop unheard
                // attacks outside the window instead of stacking them.
                let gap = round.tick.saturating_sub(last.tick) as f64 * PER_TICK;
                let delay = (gap - last.elapsed).max(0.);
                round.elapsed = -delay;
                if delay > WINDOW {
                    let excess = if gap > WINDOW { delay } else { delay - WINDOW };
                    round.elapsed += excess;
                    for slot in &mut self.playing {
                        if let Some(waiting) = slot
                            && waiting.elapsed <= 0.
                        {
                            waiting.elapsed += excess;
                            if waiting.elapsed > 0. {
                                *slot = None;
                            }
                        }
                    }
                }
            }
            let next = self.last.map_or(0, |i| (i + 1) % self.playing.len());
            self.playing[next] = Some(round);
            self.last = Some(next);
        }
    }

    pub(super) fn release(&mut self) {
        self.last = None;
        for slot in &mut self.playing {
            if let Some(round) = slot {
                if round.elapsed <= 0. {
                    *slot = None;
                } else {
                    for voice in &mut round.voices {
                        voice.release();
                    }
                }
            }
        }
    }

    pub(super) fn sample(&mut self, dt: f64) -> Vec2 {
        let mut sum = Vec2::ZERO;
        for slot in &mut self.playing {
            let Some(round) = slot else { continue };
            let due = round.elapsed >= -0.5 * dt;
            round.elapsed += dt;
            if !due {
                continue;
            }
            for v in &mut round.voices {
                sum += v.gain * v.sample(dt, false);
            }
            if round.voices.iter().all(|v| v.clip.is_empty()) {
                *slot = None;
            }
        }
        sum
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.playing.iter().flatten().count()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Audio, Game, Listener, Mix, Mixer, Output};
    use crate::game::Mode;
    use std::sync::{Arc, atomic::AtomicBool, mpsc};

    fn automatic() -> Game {
        let mut g = Game::new(613998).unwrap();
        g.start();
        g.automatic = false;
        g.camera.pitch = 1.;
        g.rule(
            r#"timeScale(3);wield('Rain',[box('wood',[0,0,0],[.071,.08,.8],.008)],
              firearm({rate:15,impulse:.78}),{length:.9,grip:[0,0,.22],muzzle:[0,0,-.4]})"#,
            0,
        )
        .unwrap();
        g
    }

    // Listen only to the reports, so unrelated movement and crowd cues
    // sampled at different frame rates cannot change the comparison.
    fn render(blocks: &[usize]) -> Vec<f32> {
        let mut g = automatic();
        let mut ear = Listener::default();
        let mut mixer = Mixer::new(48000);
        mixer.master = 1.;
        ear.hear(&g);
        g.press_trigger();
        let mut pcm = Vec::<f32>::new();
        let mut total = 0;
        for &n in blocks {
            g.advance(n as f64 / 48000.);
            let mix = ear.hear(&g);
            total += mix.rounds.len();
            if g.step_no == 14 {
                assert_eq!((total, g.equipment.activations), (4, 4));
            }
            assert_eq!(ear.hear(&g).rounds.len(), 0);
            mixer.update(Mix {
                rounds: mix.rounds,
                time_scale: mix.time_scale,
                ..Default::default()
            });
            let start = pcm.len();
            pcm.resize(start + 2 * n, 0.);
            mixer.render(&mut pcm[start..], 2, true);
        }
        g.release_trigger();
        assert_eq!((total, g.equipment.activations), (19, 19));
        assert!(!pcm.iter().any(|x| !x.is_finite() || x.abs() > 0.94));
        assert!(pcm.iter().any(|x| x.abs() > 0.25));
        pcm
    }

    #[test]
    fn stalled_presentation_hears_every_real_shot_in_order() {
        let reference = render(&[800; 24]);
        for blocks in [&[3840; 5][..], &[7680, 3840, 3840, 3840][..]] {
            let slow = render(blocks);
            let mismatch = reference.iter().zip(&slow).position(|(a, b)| a != b);
            assert_eq!(
                mismatch, None,
                "first divergent stereo sample at {mismatch:?}"
            );
        }
    }

    #[test]
    fn subsequent_rate_changes_stretch_the_spacing_without_changing_the_shot_count() {
        let mut g = automatic();
        let mut ear = Listener::default();
        let mut mixer = Mixer::new(24000);
        ear.hear(&g);
        g.press_trigger();
        g.advance(0.08);
        mixer.update(ear.hear(&g));
        mixer.render(&mut [0f32; 400], 1, true); // Three ticks at 3x.
        g.rule("timeScale(.25)", 0).unwrap();
        mixer.update(ear.hear(&g));
        mixer.render(&mut [0f32; 1600], 1, true); // One tick at 0.25x.
        let started = |m: &Mixer| {
            m.gunfire
                .playing
                .iter()
                .flatten()
                .filter(|r| r.voices[0].cursor > 0.)
                .count()
        };
        assert_eq!(started(&mixer), 1);
        mixer.render(&mut [0f32; 1], 1, true);
        assert_eq!(started(&mixer), 2);
        assert_eq!(mixer.gunfire.len(), 4);
    }

    #[test]
    fn full_device_queue_recovers_recent_shots_once_and_pause_cancels_waiting_ones() {
        let mut g = automatic();
        let (tx, rx) = mpsc::sync_channel(1);
        let mut audio = Audio {
            output: Some(Output {
                live: Arc::new(AtomicBool::new(false)),
                tx,
                _hold: mpsc::channel().0,
            }),
            muted: false,
            listener: Listener::default(),
        };
        audio.tick(&g); // Leave the priming update queued.
        g.press_trigger();
        g.advance(0.08);
        audio.tick(&g);
        assert_eq!(rx.try_recv().unwrap().rounds.len(), 0);
        g.advance(0.08);
        audio.tick(&g);
        let mix = rx.try_recv().unwrap();
        assert_eq!(mix.rounds.len(), 8);
        let mut mixer = Mixer::new(48000);
        mixer.master = 1.;
        mixer.update(mix);
        mixer.render(&mut [0f32; 100], 1, true);
        assert_eq!(mixer.gunfire.len(), 8);
        g.mode(Mode::Paused);
        audio.tick(&g);
        g.advance(2.);
        mixer.render(&mut [0f32; 1024], 1, false);
        assert_eq!(mixer.gunfire.len(), 0);
        assert!(rx.try_recv().is_err());
        g.mode(Mode::Play);
        g.advance(0.08);
        audio.tick(&g);
        assert_eq!(rx.try_recv().unwrap().rounds.len(), 0);
        assert_eq!(g.equipment.activations, 8);
    }

    #[test]
    fn only_recorded_releases_survive_switches_wrap_and_stale_frames() {
        let mut g = automatic();
        let mut ear = Listener::default();
        g.equipment.activations = u32::MAX - 1;
        ear.hear(&g);
        g.press_trigger();
        g.advance(0.08);
        g.rule("equip('extinguisher')", 0).unwrap();
        let mix = ear.hear(&g);
        assert_eq!(mix.rounds.len(), 4);
        assert!(mix.effects.iter().all(|v| v.clip.is_empty()));
        g.use_equipment();
        g.rule("equip('pistol')", 0).unwrap();
        assert_eq!(ear.hear(&g).rounds.len(), 0);
        g.press_trigger();
        g.advance(0.6);
        assert_eq!(ear.hear(&g).rounds.len(), 0);
        g.equipment.activations = 0;
        assert_eq!(ear.hear(&g).rounds.len(), 0);
    }

    #[test]
    fn a_stalled_device_keeps_only_recent_distinct_attacks() {
        let mut g = automatic();
        let mut ear = Listener::default();
        let mut mixer = Mixer::new(48000);
        ear.hear(&g);
        g.press_trigger();
        for _ in 0..16 {
            g.advance(0.08);
            mixer.update(ear.hear(&g));
        }
        let mut pending: Vec<_> = mixer
            .gunfire
            .playing
            .iter()
            .flatten()
            .map(|r| -r.elapsed)
            .collect();
        pending.sort_by(f64::total_cmp);
        assert_eq!(pending.len(), 8);
        assert!(pending.windows(2).all(|p| p[1] - p[0] == 1600.));
        assert!(pending[7] <= 12000.);
    }

    #[test]
    fn a_room_change_discards_future_reports_and_never_replays_them_on_return() {
        let mut g = automatic();
        let mut ear = Listener::default();
        ear.hear(&g);
        g.press_trigger();
        g.advance(0.08);
        let mut mixer = Mixer::new(48000);
        mixer.update(ear.hear(&g));
        assert_eq!(mixer.gunfire.len(), 4);
        let room = g.set.depth;
        g.set.depth = dream_layers::Depth::Platform;
        mixer.update(ear.hear(&g));
        assert_eq!(mixer.gunfire.len(), 0);
        g.set.depth = room;
        assert_eq!(ear.hear(&g).rounds.len(), 0);
        assert_eq!(ear.hear(&g).rounds.len(), 0);
        g.advance(0.08);
        assert_eq!(ear.hear(&g).rounds.len(), 4);
    }
}
