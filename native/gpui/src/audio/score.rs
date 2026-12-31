//! Musical score, dream-layer soundscapes, and time-dilation warmth.
//!
//! Layers an original 1950s Parisian chanson (or an optional user-supplied local
//! kick track), an Inception-style time-dilated brass dream score, a dynamic
//! subconscious tension ostinato, and layer-aware ambience (Parisian night air
//! outdoors, cavernous room drone inside dreams).
use super::{Clip, Game, Mode, RATE, Voice, custom};
use crate::vigilance::{CHALLENGE, HUNT, WATCH};
use glam::{Vec2, vec2};

pub(super) const CHANSON: Clip = include_bytes!("../../audio/chanson.pcm");
pub(super) const DREAM_BRASS: Clip = include_bytes!("../../audio/dream_brass.pcm");
pub(super) const TENSION: Clip = include_bytes!("../../audio/tension.pcm");
pub(super) const OUTDOORS: Clip = include_bytes!("../../audio/outdoors.pcm");
pub(super) const SUBCONSCIOUS: Clip = include_bytes!("../../audio/subconscious.pcm");
pub(super) const DREAM_DROP: Clip = include_bytes!("../../audio/dream_drop.pcm");
pub(super) const DREAM_WAKE: Clip = include_bytes!("../../audio/dream_wake.pcm");
pub(super) const SAFE_BREACH: Clip = include_bytes!("../../audio/safe_breach.pcm");

/// Continuous musical & ambient mix targets. `Default` is completely silent so
/// isolated foley/pause tests using `Mix::default()` stay exact zero.
#[derive(Clone, Copy, Default)]
pub(super) struct ScoreMix {
    pub chanson: Vec2,
    pub chanson_speed: f64,
    pub dream: Vec2,
    pub dream_speed: f64,
    pub tension: Vec2,
    pub outdoors: Vec2,
    pub subconscious: Vec2,
    pub warmth: f32,
}

/// Compute the musical score and environmental soundscape targets for the current tick.
pub(super) fn direct(
    g: &Game,
    pressure_level: f32,
    shocked: bool,
    pianist_audible: bool,
) -> ScoreMix {
    let dream_depth = if g.set.memory.is_some() {
        g.dives.depth().max(1)
    } else {
        g.set.depth as usize
    };
    let outdoors = g.excursion.is_some();
    let chat_duck = if matches!(g.mode, Mode::Chat(_)) {
        0.42
    } else {
        1.0
    };

    // Subconscious tension score: rises smoothly from uneasy -> suspicious -> angry -> hunting.
    let tension_scalar = tension_level(g.r.tension, g.hunted(), pressure_level) * chat_duck;
    let tension = vec2(tension_scalar, tension_scalar * 0.96);

    // Subtle analog filter warmth as time slows down or dream layers deepen.
    let slow = (1.0 - g.mood.time_scale.clamp(0.05, 1.0) as f32).clamp(0.0, 1.0);
    let depth_warmth = (dream_depth as f32 * 0.18).min(0.54);
    let warmth = (slow * 0.62 + depth_warmth).clamp(0.0, 0.84);

    if dream_depth == 0 {
        // Hotel reception & grounds.
        let outdoor_gain = if outdoors {
            let wade_duck = if g.excursion.as_ref().is_some_and(|e| e.wet()) {
                0.72
            } else {
                1.0
            };
            0.125 * wade_duck
        } else {
            0.0
        };
        let chanson_gain = if g.mood.fire || g.hunted() || shocked {
            0.0
        } else if outdoors {
            // Faint warm ballroom music spilling outside into the night courtyard.
            0.032 * chat_duck
        } else if pianist_audible {
            // Soft orchestral cushion beneath the diegetic hotel pianist.
            0.056 * chat_duck
        } else {
            // Lush 1950s Parisian chandelier ballroom bed.
            0.115 * chat_duck
        };
        return ScoreMix {
            chanson: vec2(chanson_gain, chanson_gain * 0.98),
            chanson_speed: 1.0,
            dream: Vec2::ZERO,
            dream_speed: 1.0,
            tension,
            outdoors: Vec2::splat(outdoor_gain),
            subconscious: Vec2::ZERO,
            warmth,
        };
    }

    // Dream layers (Layer 1 Platform / Memory 1, Layer 2 Archive / Memory 2, Layer 3 Deep Memory).
    // Time-dilated brass deepens in pitch and weight with each layer; the Parisian chanson
    // (or custom personal kick track) bleeds downward slowed 2x -> 3x -> 4x, swelling when
    // the dream's kick/deadline approaches.
    let (dream_base, dream_speed, chanson_speed, bleed_base, sub_base) = match dream_depth {
        1 => (0.155, 0.96, 0.48, 0.054, 0.088),
        2 => (0.175, 0.78, 0.34, 0.066, 0.108),
        _ => (0.195, 0.62, 0.24, 0.078, 0.128),
    };

    let kick_warning = kick_swell(g);
    // Ease the dream brass slightly when pursuit tension or the kick cue rises to keep clarity.
    let tension_duck = (1.0 - tension_scalar * 1.4).clamp(0.45, 1.0);
    let dream_gain = dream_base * chat_duck * tension_duck;
    let chanson_gain = (bleed_base + kick_warning * 0.105) * chat_duck;

    let (outdoor_gain, sub_gain) = if outdoors {
        (0.105, sub_base * 0.55)
    } else {
        (0.0, sub_base)
    };

    ScoreMix {
        chanson: vec2(chanson_gain * 0.97, chanson_gain),
        chanson_speed,
        dream: vec2(dream_gain, dream_gain * 0.98),
        dream_speed,
        tension,
        outdoors: Vec2::splat(outdoor_gain),
        subconscious: Vec2::splat(sub_gain),
        warmth,
    }
}

fn tension_level(tension: i32, hunted: bool, pressure: f32) -> f32 {
    let from_state = if hunted || tension >= HUNT {
        0.23
    } else if tension >= CHALLENGE {
        let t = (tension - CHALLENGE) as f32 / (HUNT - CHALLENGE) as f32;
        0.13 + 0.07 * t.clamp(0.0, 1.0)
    } else if tension >= WATCH {
        let t = (tension - WATCH) as f32 / (CHALLENGE - WATCH) as f32;
        0.075 + 0.05 * t.clamp(0.0, 1.0)
    } else if tension > 0 {
        let t = tension as f32 / WATCH as f32;
        0.032 + 0.04 * t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let from_pressure = if pressure > 0.08 {
        ((pressure - 0.08) / 0.92).clamp(0.0, 1.0) * 0.24
    } else {
        0.0
    };
    from_state.max(from_pressure)
}

/// Returns `0.0..=1.0` indicating how strongly the kick warning music should bleed in
/// (approaching dive deadline or departing platform train).
fn kick_swell(g: &Game) -> f32 {
    if g.set.departure > 0.0 {
        return (g.set.departure * 0.45).clamp(0.35, 1.0);
    }
    if g.r.deadline > 0 {
        let remaining_s = (g.r.deadline - g.r.ticks).max(0) as f32 / 30.0;
        if remaining_s < 18.0 {
            return (1.0 - remaining_s / 18.0).clamp(0.0, 1.0);
        }
    }
    0.0
}

/// Audio-thread continuous music & ambience bus with stereo-decorrelated ambiences
/// and a smooth time-dilation warmth filter.
pub(super) struct ScoreBus {
    chanson: Voice,
    dream: Voice,
    tension: Voice,
    outdoors: [Voice; 2],
    subconscious: [Voice; 2],
    target: ScoreMix,
    warmth: f32,
    lp_state: Vec2,
    sample_rate: f32,
}

impl ScoreBus {
    pub(super) fn new(sample_rate: u32) -> Self {
        let chanson_clip = custom::kick_track().unwrap_or(CHANSON);
        Self {
            chanson: Voice::new(chanson_clip, Vec2::ZERO, 1.0),
            dream: Voice::new(DREAM_BRASS, Vec2::ZERO, 1.0),
            tension: Voice::new(TENSION, Vec2::ZERO, 1.0),
            outdoors: [
                Voice::new(OUTDOORS, Vec2::ZERO, 1.0),
                Voice {
                    cursor: RATE * 4.3,
                    ..Voice::new(OUTDOORS, Vec2::ZERO, 1.0)
                },
            ],
            subconscious: [
                Voice::new(SUBCONSCIOUS, Vec2::ZERO, 1.0),
                Voice {
                    cursor: RATE * 4.7,
                    ..Voice::new(SUBCONSCIOUS, Vec2::ZERO, 1.0)
                },
            ],
            target: ScoreMix::default(),
            warmth: 0.0,
            lp_state: Vec2::ZERO,
            sample_rate: sample_rate.max(8_000) as f32,
        }
    }

    pub(super) fn update(&mut self, target: ScoreMix) {
        self.target = target;
    }

    pub(super) fn reset_filter(&mut self) {
        self.lp_state = Vec2::ZERO;
    }

    /// Render one stereo frame of music + ambient beds.
    /// `fade` advances on device real-time; `dt` carries `time_scale`.
    pub(super) fn sample(&mut self, fade: f32, dt: f64, time_scale: f64) -> Vec2 {
        // Music beds follow time_scale smoothly (clamped softly so slow-mo feels rich
        // rather than stalling completely to DC).
        let music_dt = dt.max(fade as f64 * 0.12 * time_scale.signum().max(0.0));
        let chanson_speed = if self.target.chanson_speed > 0.0 {
            self.target.chanson_speed
        } else {
            1.0
        };
        let dream_speed = if self.target.dream_speed > 0.0 {
            self.target.dream_speed
        } else {
            1.0
        };
        // Smooth speed glides so layer/time transitions breathe like analog tape.
        let glide = (fade * 0.00055).min(1.0) as f64;
        self.chanson.speed += (chanson_speed - self.chanson.speed) * glide;
        self.dream.speed += (dream_speed - self.dream.speed) * glide;

        let mut bus = Vec2::ZERO;

        // Chanson / personal kick bed
        let ch_rate = if self.target.chanson == Vec2::ZERO {
            0.00065
        } else {
            0.00022
        };
        self.chanson.gain += (self.target.chanson - self.chanson.gain) * fade * ch_rate;
        if self.chanson.gain.length_squared() > 1e-8 {
            bus += self.chanson.gain * self.chanson.sample(music_dt, true);
        }

        // Inception dream brass score
        let dr_rate = if self.target.dream == Vec2::ZERO {
            0.00055
        } else {
            0.00018
        };
        self.dream.gain += (self.target.dream - self.dream.gain) * fade * dr_rate;
        if self.dream.gain.length_squared() > 1e-8 {
            bus += self.dream.gain * self.dream.sample(music_dt, true);
        }

        // Subconscious pursuit tension ostinato (runs at device time blended with gentle time_scale
        // response so urgency remains palpable even during slow-mo).
        let tn_rate = if self.target.tension == Vec2::ZERO {
            0.00085
        } else {
            0.00038
        };
        self.tension.gain += (self.target.tension - self.tension.gain) * fade * tn_rate;
        if self.tension.gain.length_squared() > 1e-8 {
            let tn_dt = fade as f64 * (0.45 + 0.55 * time_scale.clamp(0.15, 1.5));
            bus += self.tension.gain * self.tension.sample(tn_dt, true);
        }

        // Stereo-decorrelated Parisian night air (outdoors)
        for (voice, pan) in self
            .outdoors
            .iter_mut()
            .zip([vec2(1.0, 0.24), vec2(0.24, 1.0)])
        {
            let rate = if self.target.outdoors == Vec2::ZERO {
                0.0012
            } else {
                0.00032
            };
            voice.gain += (self.target.outdoors * pan - voice.gain) * fade * rate;
            if voice.gain.length_squared() > 1e-9 {
                bus += voice.gain * voice.sample(dt, true);
            }
        }

        // Stereo-decorrelated cavernous subconscious room drone (dreams)
        for (voice, pan) in self
            .subconscious
            .iter_mut()
            .zip([vec2(1.0, 0.28), vec2(0.28, 1.0)])
        {
            let rate = if self.target.subconscious == Vec2::ZERO {
                0.0011
            } else {
                0.00028
            };
            voice.gain += (self.target.subconscious * pan - voice.gain) * fade * rate;
            if voice.gain.length_squared() > 1e-9 {
                bus += voice.gain * voice.sample(music_dt, true);
            }
        }

        // Time-dilation & deep-layer analog warmth low-pass filter on the score bus.
        self.warmth += (self.target.warmth - self.warmth) * (fade * 0.00045).min(1.0);
        if self.warmth > 0.01 {
            // Cutoff smoothly sweeps from ~9.2 kHz (open) down to ~1.7 kHz (warm slowed dream).
            let cutoff = 9200.0 * (1.0 - self.warmth) + 1700.0 * self.warmth;
            let alpha =
                (1.0 - (-std::f32::consts::TAU * cutoff / self.sample_rate).exp()).clamp(0.02, 1.0);
            self.lp_state += (bus - self.lp_state) * alpha;
            self.lp_state
        } else {
            self.lp_state = bus;
            bus
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Listener, Mixer};
    use super::*;

    #[test]
    fn hotel_plays_chanson_and_outdoors_swells_night_breeze() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        let mut ear = Listener::default();
        let indoor = ear.hear(&g);
        assert!(indoor.score.chanson.x > 0.02, "expected hotel chanson");
        assert_eq!(indoor.score.dream, Vec2::ZERO);
        assert_eq!(indoor.score.outdoors, Vec2::ZERO);

        g.rule(
            "landscape({water:0,forest:0.5,town:0.3,rocks:0});roam(0,-45)",
            0,
        )
        .unwrap();
        let outside = ear.hear(&g);
        assert!(
            outside.score.outdoors.x > 0.08,
            "expected outdoor night breeze"
        );
        assert!(outside.score.chanson.x < indoor.score.chanson.x);
    }

    #[test]
    fn dream_layers_shift_brass_speed_slow_chanson_and_emit_crossing_foley() {
        let mut g = Game::new(1737324).unwrap();
        g.enable_frame();
        g.start();
        let mut ear = Listener::default();
        ear.hear(&g);

        g.camera.p = g.people[0].pos + Vec2::Y * 1.7;
        g.camera.yaw = 0.0;
        g.enter_dream().unwrap();
        let layer1 = ear.hear(&g);
        assert!(layer1.score.dream.x > 0.08, "expected dream brass in L1");
        assert!(layer1.score.subconscious.x > 0.04, "expected dream drone");
        assert!(
            layer1.score.chanson_speed < 0.6,
            "chanson should be time-dilated in dream layer"
        );
        assert!(
            layer1.effects.iter().any(|v| v.clip == DREAM_DROP),
            "descending into dream must emit dream drop foley"
        );

        // Kick warning (departing train) swells the slowed chanson bleed-through.
        g.set.departure = 1.0;
        let warning = ear.hear(&g);
        assert!(warning.score.chanson.x > layer1.score.chanson.x * 1.5);
    }

    #[test]
    fn tension_scales_with_suspicion_and_ducks_in_dialogue() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        let mut ear = Listener::default();
        let calm = ear.hear(&g).score.tension.x;
        assert_eq!(calm, 0.0);

        g.r.tension = 12;
        let uneasy = ear.hear(&g).score.tension.x;
        g.r.tension = WATCH + 5;
        let suspicious = ear.hear(&g).score.tension.x;
        g.r.tension = CHALLENGE + 5;
        let angry = ear.hear(&g).score.tension.x;
        g.r.tension = HUNT + 10;
        let hunting = ear.hear(&g).score.tension.x;
        assert!(
            0.0 < uneasy && uneasy < suspicious && suspicious < angry && angry < hunting,
            "expected monotonic tension ramp: {uneasy} < {suspicious} < {angry} < {hunting}"
        );

        g.mode = Mode::Chat(crate::game::Channel::Guest(0));
        let chat = ear.hear(&g).score.tension.x;
        assert!(chat < hunting * 0.55, "chat should duck tension cleanly");
    }

    #[test]
    fn safe_breach_emits_once_and_never_replays_on_entry() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        g.dives.loadout = crate::mastery::Loadout::staged(1);
        g.camera.p = g.people[0].pos + Vec2::Y * 1.7;
        g.camera.yaw = 0.0;
        g.enter_memory().unwrap();
        assert!(g.has_sealed_safe());

        let mut ear = Listener::default();
        let on_entry = ear.hear(&g);
        assert!(!on_entry.effects.iter().any(|v| v.clip == SAFE_BREACH));

        g.safe_opened = true;
        let breach = ear.hear(&g);
        assert!(
            breach.effects.iter().any(|v| v.clip == SAFE_BREACH),
            "cracking the subconscious safe should emit safe breach foley"
        );
        assert!(
            !ear.hear(&g).effects.iter().any(|v| v.clip == SAFE_BREACH),
            "safe breach should fire once"
        );

        // A fresh listener entering an already-open room must not replay the breach.
        let mut fresh = Listener::default();
        assert!(!fresh.hear(&g).effects.iter().any(|v| v.clip == SAFE_BREACH));
    }

    #[test]
    fn score_bus_renders_within_safe_headroom_and_silences_cleanly() {
        let mut g = Game::new(1737324).unwrap();
        g.enable_frame();
        g.start();
        g.camera.p = g.people[0].pos + Vec2::Y * 1.7;
        g.enter_dream().unwrap();
        g.r.tension = HUNT;
        g.set.departure = 1.0;

        let mut ear = Listener::default();
        let mut mixer = Mixer::new(48_000);
        let mut buf = [0.0_f32; 1600];
        let mut peak = 0.0_f32;
        for _ in 0..120 {
            mixer.update(ear.hear(&g));
            mixer.render(&mut buf, 2, true);
            for &s in &buf {
                peak = peak.max(s.abs());
            }
        }
        assert!(
            (0.05..0.88).contains(&peak),
            "dream + tension + kick mix peak out of safe range: {peak}"
        );
    }

    #[test]
    fn audition_preview_export_when_requested() {
        let Some(out_path) = std::env::var_os("VOWS_AUDIO_PREVIEW") else {
            return;
        };
        let hz: u32 = 48_000;
        let mut mixer = Mixer::new(hz);
        mixer.master = 1.0;
        let mut stereo = vec![0_i16; 2 * (hz as usize / 60)];
        let mut pcm: Vec<u8> = Vec::new();
        let mut push_ticks = |mixer: &mut Mixer, ticks: usize, mut m: super::super::Mix| {
            for i in 0..ticks {
                if i == 1 {
                    m.effects.fill(Voice::default());
                    m.new_layer = false;
                }
                mixer.update(m);
                mixer.render(&mut stereo, 2, true);
                for &s in &stereo {
                    pcm.extend_from_slice(&s.to_le_bytes());
                }
            }
        };

        // 1. Hotel Reception Chanson (0..9s)
        let mut m = super::super::Mix {
            time_scale: 1.0,
            score: ScoreMix {
                chanson: vec2(0.11, 0.108),
                chanson_speed: 1.0,
                ..Default::default()
            },
            ..Default::default()
        };
        push_ticks(&mut mixer, 9 * 60, m);

        // 2. Dream Crossing Drop -> Layer 1 Dream Brass + Slowed Chanson (9..18s)
        m = super::super::Mix {
            time_scale: 1.0,
            new_layer: true,
            score: ScoreMix {
                chanson: vec2(0.052, 0.054),
                chanson_speed: 0.48,
                dream: vec2(0.14, 0.138),
                dream_speed: 0.96,
                subconscious: Vec2::splat(0.085),
                warmth: 0.22,
                ..Default::default()
            },
            ..Default::default()
        };
        m.emit(DREAM_DROP, Vec2::splat(0.30), 1.0);
        push_ticks(&mut mixer, 9 * 60, m);

        // 3. Layer 2 Deep Brass + Subconscious Safe Crack (18..25s)
        m = super::super::Mix {
            time_scale: 0.85,
            score: ScoreMix {
                chanson: vec2(0.06, 0.062),
                chanson_speed: 0.34,
                dream: vec2(0.16, 0.158),
                dream_speed: 0.78,
                subconscious: Vec2::splat(0.105),
                warmth: 0.45,
                ..Default::default()
            },
            ..Default::default()
        };
        m.emit(SAFE_BREACH, vec2(0.46, 0.56), 1.0);
        push_ticks(&mut mixer, 7 * 60, m);

        // 4. Layer 3 Abyssal Time-Dilated Brass + Rising Pursuit Tension (25..34s)
        m = super::super::Mix {
            time_scale: 0.72,
            score: ScoreMix {
                chanson: vec2(0.072, 0.074),
                chanson_speed: 0.24,
                dream: vec2(0.14, 0.138),
                dream_speed: 0.62,
                tension: vec2(0.22, 0.21),
                subconscious: Vec2::splat(0.12),
                warmth: 0.65,
                ..Default::default()
            },
            ..Default::default()
        };
        push_ticks(&mut mixer, 9 * 60, m);

        // 5. Kick Warning Swell -> Dream Wake Rush (34..42s)
        m = super::super::Mix {
            time_scale: 1.0,
            score: ScoreMix {
                chanson: vec2(0.165, 0.17),
                chanson_speed: 0.48,
                dream: vec2(0.11, 0.108),
                dream_speed: 0.96,
                tension: vec2(0.18, 0.17),
                subconscious: Vec2::splat(0.07),
                warmth: 0.25,
                ..Default::default()
            },
            ..Default::default()
        };
        push_ticks(&mut mixer, 5 * 60, m);

        m.new_layer = true;
        m.score = ScoreMix {
            chanson: vec2(0.105, 0.103),
            chanson_speed: 1.0,
            outdoors: Vec2::splat(0.12),
            ..Default::default()
        };
        m.emit(DREAM_WAKE, Vec2::splat(0.28), 1.0);
        push_ticks(&mut mixer, 4 * 60, m);

        let path = std::path::Path::new(&out_path);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).unwrap();
        }
        let bytes = pcm.len() as u32;
        let mut wav = Vec::with_capacity(44 + pcm.len());
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
        wav.extend_from_slice(&hz.to_le_bytes());
        wav.extend_from_slice(&(4 * hz).to_le_bytes());
        wav.extend_from_slice(b"\x04\0\x10\0data");
        wav.extend_from_slice(&bytes.to_le_bytes());
        wav.extend_from_slice(&pcm);
        std::fs::write(path, wav).unwrap();
    }
}
