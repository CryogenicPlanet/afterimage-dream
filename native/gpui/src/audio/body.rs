//! Embodied player sound: stride-synced suit cloth rustle, exertion breathing,
//! and subconscious heartbeat cadence under sprint recovery or pursuit pressure.
//!
//! All synthesis runs zero-allocation on the audio thread and stays completely
//! silent (`0.0`) when the listener is standing calmly out of danger.
use super::{Game, Mode};
use crate::vigilance::{CHALLENGE, HUNT, WATCH};
use glam::{Vec2, vec2};
use std::f32::consts::TAU;

/// Continuous embodied-body parameters passed from `Listener::hear()` to `Mixer::update()`.
///
/// `Default` is silent so isolated tests using `Mix::default()` emit exact zero.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct BodyMix {
    /// Physical exertion from sprinting and sprint recovery (`0.0..=1.0`).
    pub exertion: f32,
    /// Subconscious stress from pursuit, hunting, or pressure (`0.0..=1.0`).
    pub stress: f32,
    /// Normalized grounded locomotion speed (`0.0..=1.0`), drives subtle cloth rustle.
    pub move_speed: f32,
    /// Current stride phase (radians) for syncing suit brush and sprint exhales.
    pub stride_phase: f32,
    /// Dialogue ducking multiplier (`1.0` normal, lower in conversation).
    pub chat_duck: f32,
    /// True while actively sprinting (couples breath rhythm gently to stride).
    pub sprinting: bool,
}

/// Simulation-thread tracker that smoothly accumulates/recovers exertion and stress.
#[derive(Clone, Copy, Default)]
pub(super) struct BodyTracker {
    last_pos: Option<Vec2>,
    last_time: f32,
    exertion: f32,
    stress: f32,
}

impl BodyTracker {
    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }

    pub(super) fn sense(
        &mut self,
        g: &Game,
        entering: bool,
        pressure_level: f32,
        grounded: bool,
    ) -> BodyMix {
        let now = g.time();
        let eye = g.viewpoint();
        let stride_phase = g.excursion.as_ref().map_or(g.stride, |e| e.stride);

        if entering || self.last_pos.is_none() {
            self.last_pos = Some(eye.p);
            self.last_time = now;
            self.exertion *= 0.35;
            self.stress *= 0.35;
            return BodyMix::default();
        }

        let dt = (now - self.last_time).clamp(0.0, 0.1);
        let prev = self.last_pos.unwrap_or(eye.p);
        self.last_pos = Some(eye.p);
        self.last_time = now;

        let dist = eye.p.distance(prev);
        // Ignore teleports/cuts; compute physical ground speed in m/s.
        let speed = if dt > 1e-4 && dist < 1.5 && grounded {
            dist / dt
        } else {
            0.0
        };
        let moving_input = g.input.forward.abs() + g.input.right.abs() > 0.1;
        let sprinting = grounded && g.input.sprint && (speed > 3.1 || moving_input);

        if dt > 0.0 {
            if sprinting {
                // Builds realistically over ~4 seconds of continuous sprinting.
                self.exertion = (self.exertion + 0.25 * dt).min(1.0);
            } else if speed > 0.6 {
                // Calm walking recovers exertion smoothly.
                self.exertion = (self.exertion - 0.15 * dt).max(0.0);
            } else {
                // Standing still or hiding out of sight calms more rapidly.
                let crouch_bonus = if g.input.crouch { 0.08 } else { 0.0 };
                self.exertion = (self.exertion - (0.24 + crouch_bonus) * dt).max(0.0);
            }

            let tension_drive = if g.hunted() || g.r.tension >= HUNT {
                0.92
            } else if g.r.tension >= CHALLENGE {
                let t = (g.r.tension - CHALLENGE) as f32 / (HUNT - CHALLENGE) as f32;
                0.52 + 0.34 * t.clamp(0.0, 1.0)
            } else if g.r.tension >= WATCH {
                let t = (g.r.tension - WATCH) as f32 / (CHALLENGE - WATCH) as f32;
                0.20 + 0.30 * t.clamp(0.0, 1.0)
            } else {
                0.0
            };
            let target_stress = tension_drive.max(pressure_level.clamp(0.0, 1.0));
            let rate = if target_stress > self.stress {
                1.15 * dt
            } else {
                0.42 * dt
            };
            self.stress += (target_stress - self.stress) * rate.min(1.0);
        }

        let chat_duck = if matches!(g.mode, Mode::Chat(_)) {
            0.32
        } else {
            1.0
        };
        let move_speed = if grounded && speed > 0.25 {
            (speed / 5.6).clamp(0.0, 1.0)
        } else {
            0.0
        };

        BodyMix {
            exertion: self.exertion,
            stress: self.stress,
            move_speed,
            stride_phase,
            chat_duck,
            sprinting,
        }
    }
}

#[inline]
fn next_noise(rng: &mut u32) -> f32 {
    *rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
    (*rng as i32) as f32 / i32::MAX as f32
}

#[inline]
fn flush_denormal(x: f32) -> f32 {
    if x.abs() < 1e-18 { 0.0 } else { x }
}

/// Zero-allocation audio-thread synthesizer for cloth rustle, exertion breath,
/// and low-passed subconscious heartbeat.
pub(super) struct BodyBus {
    sample_rate: f32,
    target: BodyMix,
    cur_exertion: f32,
    cur_stress: f32,
    cur_move: f32,
    cur_duck: f32,
    breath_phase: f32,
    heart_phase: f32,
    cloth_lp: f32,
    cloth_hp: f32,
    breath_f1_low: f32,
    breath_f1_band: f32,
    breath_f2_low: f32,
    breath_f2_band: f32,
    heart_lp: f32,
    rng: u32,
}

impl BodyBus {
    pub(super) fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate: sample_rate.max(8_000) as f32,
            target: BodyMix::default(),
            cur_exertion: 0.0,
            cur_stress: 0.0,
            cur_move: 0.0,
            cur_duck: 1.0,
            breath_phase: 0.0,
            heart_phase: 0.0,
            cloth_lp: 0.0,
            cloth_hp: 0.0,
            breath_f1_low: 0.0,
            breath_f1_band: 0.0,
            breath_f2_low: 0.0,
            breath_f2_band: 0.0,
            heart_lp: 0.0,
            rng: 0x3b17_c49d,
        }
    }

    pub(super) fn update(&mut self, mix: BodyMix) {
        self.target = mix;
    }

    pub(super) fn reset(&mut self) {
        self.target = BodyMix::default();
        self.cur_exertion = 0.0;
        self.cur_stress = 0.0;
        self.cur_move = 0.0;
        self.cur_duck = 1.0;
        self.breath_phase = 0.0;
        self.heart_phase = 0.0;
        self.cloth_lp = 0.0;
        self.cloth_hp = 0.0;
        self.breath_f1_low = 0.0;
        self.breath_f1_band = 0.0;
        self.breath_f2_low = 0.0;
        self.breath_f2_band = 0.0;
        self.heart_lp = 0.0;
    }

    /// Synthesize one stereo frame of dry embodied player sound.
    pub(super) fn sample(&mut self, fade: f32, time_scale: f64) -> Vec2 {
        let smooth = (fade * 0.0018).clamp(0.0001, 0.2);
        self.cur_exertion += (self.target.exertion - self.cur_exertion) * smooth;
        self.cur_stress += (self.target.stress - self.cur_stress) * smooth;
        self.cur_move += (self.target.move_speed - self.cur_move) * (smooth * 2.4).min(0.4);
        self.cur_duck += (self.target.chat_duck - self.cur_duck) * smooth;

        // Fast-path exact zero when calm and motionless.
        let breath_drive = ((self.cur_exertion.max(self.cur_stress * 0.88) - 0.14) / 0.86).max(0.0);
        let heart_drive = ((self.cur_stress.max(self.cur_exertion * 0.72) - 0.24) / 0.76).max(0.0);
        if breath_drive <= 1e-4 && heart_drive <= 1e-4 && self.cur_move <= 1e-3 {
            return Vec2::ZERO;
        }

        let inv_sr = 1.0 / self.sample_rate;
        let ts = time_scale.clamp(0.2, 1.5) as f32;
        let mut out = Vec2::ZERO;

        // 1. Ultra-subtle stride-synced suit/fabric brush while walking or sprinting.
        if self.cur_move > 1e-3 {
            let n = next_noise(&mut self.rng);
            let a_lo = (1.0 - (-TAU * 1150.0 * inv_sr).exp()).clamp(0.02, 0.95);
            let a_hi = (1.0 - (-TAU * 3600.0 * inv_sr).exp()).clamp(0.06, 0.98);
            self.cloth_lp += (n - self.cloth_lp) * a_hi;
            self.cloth_hp += (self.cloth_lp - self.cloth_hp) * a_lo;
            let fabric = flush_denormal(self.cloth_lp - self.cloth_hp);

            let s = self.target.stride_phase;
            let brush = 0.22 + 0.78 * s.sin().abs().powi(2);
            let swing = 0.14 * s.cos();
            let level = 0.020 * self.cur_move.powf(0.85) * brush;
            out += vec2(1.0 + swing, 1.0 - swing) * (fabric * level);
        }

        // 2. Soft formant-shaped exertion breathing (stride-coupled while sprinting).
        if breath_drive > 1e-4 {
            let rate_hz = (0.31 + 0.27 * breath_drive) * (0.55 + 0.45 * ts);
            self.breath_phase = (self.breath_phase + rate_hz * inv_sr) % 1.0;
            if self.target.sprinting {
                // Gently lock exhale phase toward alternate strides without discontinuities.
                let stride_cycle = (self.target.stride_phase / (2.0 * TAU)).rem_euclid(1.0);
                let err = (stride_cycle - self.breath_phase + 0.5).rem_euclid(1.0) - 0.5;
                self.breath_phase = (self.breath_phase + err * 0.35 * inv_sr).rem_euclid(1.0);
            }

            // Soft inhale (0.0..0.36) and fuller, warmer exhale (0.42..0.92).
            let p = self.breath_phase;
            let (env, bright) = if p < 0.36 {
                let u = p / 0.36;
                (0.36 * (u * std::f32::consts::PI).sin().powi(2), 1.0)
            } else if (0.42..0.92).contains(&p) {
                let u = (p - 0.42) / 0.50;
                // Faster onset, natural soft sigh tail.
                let shape = (u * std::f32::consts::PI).sin() * (1.0 - 0.35 * u);
                (shape.max(0.0), 0.55)
            } else {
                (0.0, 0.0)
            };

            let n = next_noise(&mut self.rng);
            // Two soft vocal-tract bandpass formants (~520 Hz warm throat + ~1420 Hz air).
            let f1 = (TAU * (490.0 + 110.0 * bright) * inv_sr).min(0.45);
            let h1 = n - self.breath_f1_low - 0.52 * self.breath_f1_band;
            self.breath_f1_band = flush_denormal(self.breath_f1_band + f1 * h1);
            self.breath_f1_low = flush_denormal(self.breath_f1_low + f1 * self.breath_f1_band);

            let f2 = (TAU * (1350.0 + 380.0 * bright) * inv_sr).min(0.65);
            let h2 = n - self.breath_f2_low - 0.48 * self.breath_f2_band;
            self.breath_f2_band = flush_denormal(self.breath_f2_band + f2 * h2);
            self.breath_f2_low = flush_denormal(self.breath_f2_low + f2 * self.breath_f2_band);

            let air = self.breath_f1_band * 0.68 + self.breath_f2_band * (0.26 + 0.18 * bright);
            let gain = 0.036 * breath_drive * env * self.cur_duck;
            out += Vec2::splat(air * gain);
        }

        // 3. Soft low-passed chest heartbeat ("lub-dub") under pursuit or peak sprint.
        if heart_drive > 1e-4 {
            // 68 BPM calm-edge up to 132 BPM at peak hunted/pressure.
            let bpm_hz = (1.13 + 1.07 * heart_drive) * (0.40 + 0.60 * ts);
            self.heart_phase = (self.heart_phase + bpm_hz * inv_sr) % 1.0;
            let period = 1.0 / bpm_hz.max(0.4);
            let t = self.heart_phase * period;

            let s1 = if t < 0.11 {
                (TAU * 52.0 * t).sin() * (-28.0 * t).exp() * (1.0 - (-180.0 * t).exp())
            } else {
                0.0
            };
            let t2 = t - 0.27 * period;
            let s2 = if (0.0..0.085).contains(&t2) {
                0.66 * (TAU * 68.0 * t2).sin() * (-36.0 * t2).exp() * (1.0 - (-220.0 * t2).exp())
            } else {
                0.0
            };

            let raw_pulse = s1 + s2;
            let lp_a = (1.0 - (-TAU * 135.0 * inv_sr).exp()).clamp(0.004, 0.45);
            self.heart_lp = flush_denormal(self.heart_lp + (raw_pulse - self.heart_lp) * lp_a);
            let gain = 0.062 * heart_drive * self.cur_duck;
            out += vec2(1.0, 0.96) * (self.heart_lp * gain);
        }

        if out.is_finite() { out } else { Vec2::ZERO }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exertion_rises_during_sprint_and_calms_when_standing_still() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        let mut tracker = BodyTracker::default();
        let _ = tracker.sense(&g, true, 0.0, true);

        // Standing calmly stays completely silent.
        for _ in 0..30 {
            g.tick();
            let m = tracker.sense(&g, false, 0.0, true);
            assert_eq!(m.exertion, 0.0);
            assert_eq!(m.stress, 0.0);
            assert_eq!(m.move_speed, 0.0);
        }

        // Sprinting builds exertion and cloth rustle speed.
        g.input.forward = 1.0;
        g.input.sprint = true;
        let mut peak_exertion = 0.0_f32;
        let mut peak_move = 0.0_f32;
        for _ in 0..180 {
            g.tick();
            let m = tracker.sense(&g, false, 0.0, true);
            peak_exertion = peak_exertion.max(m.exertion);
            peak_move = peak_move.max(m.move_speed);
        }
        assert!(
            peak_exertion > 0.5,
            "expected sprint exertion, got {peak_exertion}"
        );
        assert!(peak_move > 0.3, "expected movement speed, got {peak_move}");

        // Stopping calms exertion smoothly back toward zero.
        g.input.forward = 0.0;
        g.input.sprint = false;
        let mut after_rest = peak_exertion;
        for _ in 0..240 {
            g.tick();
            after_rest = tracker.sense(&g, false, 0.0, true).exertion;
        }
        assert!(
            after_rest < peak_exertion * 0.35,
            "exertion did not recover: peak={peak_exertion}, rest={after_rest}"
        );
    }

    #[test]
    fn body_bus_renders_clean_breath_and_heartbeat_under_stress_and_zero_at_rest() {
        let mut bus = BodyBus::new(48_000);
        // Calm default stays exact zero.
        for _ in 0..2000 {
            assert_eq!(bus.sample(0.5, 1.0), Vec2::ZERO);
        }

        // High stress + exertion produces audible, bounded, finite stereo output.
        bus.update(BodyMix {
            exertion: 0.75,
            stress: 0.85,
            move_speed: 0.9,
            stride_phase: 1.1,
            chat_duck: 1.0,
            sprinting: true,
        });
        let mut energy = 0.0_f32;
        let mut peak = 0.0_f32;
        for _ in 0..48_000 {
            let s = bus.sample(0.5, 1.0);
            assert!(s.is_finite());
            peak = peak.max(s.abs().max_element());
            energy += s.length_squared();
        }
        assert!(
            energy > 0.02 && peak < 0.25,
            "unexpected embodied audio level: energy={energy}, peak={peak}"
        );
    }
}
