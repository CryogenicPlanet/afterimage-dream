//! Embodied player sound: stride-synced suit cloth rustle, exertion breathing,
//! and subconscious heartbeat cadence under sprint recovery or pursuit pressure.
//!
//! All synthesis runs zero-allocation on the audio thread and stays completely
//! silent (`0.0`) when the listener is standing calmly out of danger.
use super::{Game, Mode};
use crate::game::Body;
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
        body: &Body,
        entering: bool,
        pressure_level: f32,
    ) -> BodyMix {
        let now = g.time();
        let eye = g.viewpoint();
        let stride_phase = body.swing();
        let grounded = body.grounded();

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
/// and low-passed subconscious heartbeat with silky envelopes and zero DC drift.
pub(super) struct BodyBus {
    sample_rate: f32,
    target: BodyMix,
    cur_exertion: f32,
    cur_stress: f32,
    cur_move: f32,
    cur_duck: f32,
    cur_brush: f32,
    cur_swing: f32,
    cloth_env: f32,
    breath_env: f32,
    heart_env: f32,
    breath_phase: f32,
    heart_phase: f32,
    cloth_lp: f32,
    cloth_hp: f32,
    breath_f1_low: f32,
    breath_f1_band: f32,
    breath_f2_low: f32,
    breath_f2_band: f32,
    heart_lp: f32,
    dc_in: Vec2,
    dc_out: Vec2,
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
            cur_brush: 0.22,
            cur_swing: 0.0,
            cloth_env: 0.0,
            breath_env: 0.0,
            heart_env: 0.0,
            breath_phase: 0.0,
            heart_phase: 0.0,
            cloth_lp: 0.0,
            cloth_hp: 0.0,
            breath_f1_low: 0.0,
            breath_f1_band: 0.0,
            breath_f2_low: 0.0,
            breath_f2_band: 0.0,
            heart_lp: 0.0,
            dc_in: Vec2::ZERO,
            dc_out: Vec2::ZERO,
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
        self.cur_brush = 0.22;
        self.cur_swing = 0.0;
        self.cloth_env = 0.0;
        self.breath_env = 0.0;
        self.heart_env = 0.0;
        self.breath_phase = 0.0;
        self.heart_phase = 0.0;
        self.cloth_lp = 0.0;
        self.cloth_hp = 0.0;
        self.breath_f1_low = 0.0;
        self.breath_f1_band = 0.0;
        self.breath_f2_low = 0.0;
        self.breath_f2_band = 0.0;
        self.heart_lp = 0.0;
        self.dc_in = Vec2::ZERO;
        self.dc_out = Vec2::ZERO;
    }

    /// Synthesize one stereo frame of dry embodied player sound.
    pub(super) fn sample(&mut self, fade: f32, time_scale: f64) -> Vec2 {
        let dt_s = (fade / 24_000.0).clamp(1e-6, 0.05);
        let smooth = (1.0 - (-dt_s / 0.024).exp()).clamp(0.0001, 0.25);
        let stride_smooth = (1.0 - (-dt_s / 0.018).exp()).clamp(0.0002, 0.30);
        let env_smooth = (1.0 - (-dt_s / 0.040).exp()).clamp(0.0001, 0.20);

        self.cur_exertion += (self.target.exertion - self.cur_exertion) * smooth;
        self.cur_stress += (self.target.stress - self.cur_stress) * smooth;
        self.cur_move += (self.target.move_speed - self.cur_move) * stride_smooth;
        self.cur_duck += (self.target.chat_duck - self.cur_duck) * smooth;

        let breath_drive = ((self.cur_exertion.max(self.cur_stress * 0.88) - 0.14) / 0.86).max(0.0);
        let heart_drive = ((self.cur_stress.max(self.cur_exertion * 0.72) - 0.24) / 0.76).max(0.0);

        self.cloth_env += (self.cur_move - self.cloth_env) * env_smooth;
        self.breath_env += (breath_drive - self.breath_env) * env_smooth;
        self.heart_env += (heart_drive - self.heart_env) * env_smooth;

        // Fast-path exact zero only when calm, motionless, and all envelopes & DC state have settled.
        if self.cloth_env <= 1e-6
            && self.breath_env <= 1e-6
            && self.heart_env <= 1e-6
            && self.dc_out.length_squared() <= 1e-12
        {
            self.cloth_env = 0.0;
            self.breath_env = 0.0;
            self.heart_env = 0.0;
            self.dc_in = Vec2::ZERO;
            self.dc_out = Vec2::ZERO;
            return Vec2::ZERO;
        }

        let inv_sr = 1.0 / self.sample_rate;
        let ts = time_scale.clamp(0.2, 1.5) as f32;
        let mut raw = Vec2::ZERO;

        // 1. Ultra-subtle stride-synced suit/fabric brush while walking or sprinting.
        // Smooth brush & stereo swing per sample so tick-rate stride updates never zipper.
        let s = self.target.stride_phase;
        let target_brush = 0.22 + 0.78 * s.sin().abs().powi(2);
        let target_swing = 0.14 * s.cos();
        self.cur_brush += (target_brush - self.cur_brush) * stride_smooth;
        self.cur_swing += (target_swing - self.cur_swing) * stride_smooth;
        if self.cloth_env > 1e-6 {
            let n = next_noise(&mut self.rng);
            let a_lo = (1.0 - (-TAU * 1150.0 * inv_sr).exp()).clamp(0.02, 0.95);
            let a_hi = (1.0 - (-TAU * 3600.0 * inv_sr).exp()).clamp(0.06, 0.98);
            self.cloth_lp = flush_denormal(self.cloth_lp + (n - self.cloth_lp) * a_hi);
            self.cloth_hp = flush_denormal(self.cloth_hp + (self.cloth_lp - self.cloth_hp) * a_lo);
            let fabric = flush_denormal(self.cloth_lp - self.cloth_hp);

            let level = 0.020 * self.cloth_env.powf(0.85) * self.cur_brush;
            raw += vec2(1.0 + self.cur_swing, 1.0 - self.cur_swing) * (fabric * level);
        }

        // 2. Soft formant-shaped exertion breathing with C1-continuous Hann envelopes.
        if self.breath_env > 1e-6 {
            let rate_hz = (0.31 + 0.27 * self.breath_env) * (0.55 + 0.45 * ts);
            self.breath_phase = (self.breath_phase + rate_hz * inv_sr) % 1.0;
            if self.target.sprinting {
                // Gently lock exhale phase toward alternate strides without discontinuities.
                let stride_cycle = (self.target.stride_phase / (2.0 * TAU)).rem_euclid(1.0);
                let err = (stride_cycle - self.breath_phase + 0.5).rem_euclid(1.0) - 0.5;
                self.breath_phase = (self.breath_phase + err * 0.35 * inv_sr).rem_euclid(1.0);
            }

            // Smooth raised-cosine inhale (0.0..0.36) and fuller, C1-smooth exhale (0.42..0.92).
            let p = self.breath_phase;
            let (env, bright) = if p < 0.36 {
                let u = p / 0.36;
                (0.38 * (u * std::f32::consts::PI).sin().powi(2), 1.0)
            } else if (0.42..0.92).contains(&p) {
                let u = (p - 0.42) / 0.50;
                // Exact zero value and zero slope at both ends for click-free sigh tails.
                let shape = (u * std::f32::consts::PI).sin().powi(2) * (1.18 - 0.38 * u);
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
            let gain = 0.036 * self.breath_env * env * self.cur_duck;
            raw += vec2(1.0, 0.985) * (air * gain);
        }

        // 3. Soft low-passed chest heartbeat ("lub-dub") with smoothly tapered pulse windows.
        if self.heart_env > 1e-6 {
            // 68 BPM calm-edge up to 132 BPM at peak hunted/pressure.
            let bpm_hz = (1.13 + 1.07 * self.heart_env) * (0.40 + 0.60 * ts);
            self.heart_phase = (self.heart_phase + bpm_hz * inv_sr) % 1.0;
            let period = 1.0 / bpm_hz.max(0.4);
            let t = self.heart_phase * period;

            let s1 = if t < 0.12 {
                let win = (t / 0.12 * std::f32::consts::PI).sin();
                (TAU * 52.0 * t).sin() * (-24.0 * t).exp() * win * win
            } else {
                0.0
            };
            let t2 = t - 0.27 * period;
            let s2 = if (0.0..0.092).contains(&t2) {
                let win = (t2 / 0.092 * std::f32::consts::PI).sin();
                0.68 * (TAU * 68.0 * t2).sin() * (-30.0 * t2).exp() * win * win
            } else {
                0.0
            };

            let raw_pulse = s1 + s2;
            let lp_a = (1.0 - (-TAU * 135.0 * inv_sr).exp()).clamp(0.004, 0.45);
            self.heart_lp = flush_denormal(self.heart_lp + (raw_pulse - self.heart_lp) * lp_a);
            let gain = 0.068 * self.heart_env * self.cur_duck;
            raw += vec2(1.0, 0.96) * (self.heart_lp * gain);
        } else {
            self.heart_lp = flush_denormal(self.heart_lp * 0.992);
        }

        // 4. Dedicated 16 Hz DC blocker guarantees zero DC offset across all transitions.
        let dc_r = 1.0 - (TAU * 16.0 * inv_sr).clamp(0.0005, 0.02);
        let out = raw - self.dc_in + self.dc_out * dc_r;
        self.dc_in = raw;
        self.dc_out = vec2(flush_denormal(out.x), flush_denormal(out.y));

        if self.dc_out.is_finite() {
            self.dc_out
        } else {
            self.reset();
            Vec2::ZERO
        }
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
        let _ = tracker.sense(&g, &g.body, true, 0.0);

        // Standing calmly stays completely silent.
        for _ in 0..30 {
            g.tick();
            let m = tracker.sense(&g, &g.body, false, 0.0);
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
            let m = tracker.sense(&g, &g.body, false, 0.0);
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
            after_rest = tracker.sense(&g, &g.body, false, 0.0).exertion;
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

    #[test]
    fn body_bus_has_zero_dc_offset_and_silky_transitions_without_clicks() {
        let mut bus = BodyBus::new(48_000);
        let states = [
            BodyMix::default(),
            BodyMix {
                exertion: 0.9,
                stress: 0.95,
                move_speed: 1.0,
                stride_phase: 0.0,
                chat_duck: 1.0,
                sprinting: true,
            },
            BodyMix {
                exertion: 0.85,
                stress: 0.9,
                move_speed: 0.0,
                stride_phase: 0.0,
                chat_duck: 0.32,
                sprinting: false,
            },
            BodyMix::default(),
        ];

        let mut prev = Vec2::ZERO;
        let mut max_delta = 0.0_f32;
        let mut active_sum = Vec2::ZERO;
        let mut active_count = 0_usize;

        for (idx, &base) in states.iter().enumerate() {
            let mut m = base;
            // 2 seconds per state, simulating 30 Hz tick-rate stride_phase updates.
            for tick in 0..60 {
                if base.move_speed > 0.0 {
                    m.stride_phase = tick as f32 * 0.42;
                }
                bus.update(m);
                for _ in 0..1600 {
                    let s = bus.sample(0.5, 1.0);
                    assert!(s.is_finite(), "non-finite BodyBus sample in state {idx}");
                    let delta = (s - prev).abs().max_element();
                    max_delta = max_delta.max(delta);
                    prev = s;
                    if idx == 1 || idx == 2 {
                        active_sum += s;
                        active_count += 1;
                    }
                }
            }
        }

        let dc = (active_sum / active_count as f32).abs().max_element();
        assert!(dc < 1e-4, "BodyBus DC offset too high: {dc}");
        assert!(
            max_delta < 0.015,
            "BodyBus transition click/zipper spike detected: max_delta={max_delta}"
        );
        // After 2 seconds back at calm default, output should have faded smoothly to silence.
        assert!(
            bus.sample(0.5, 1.0).abs().max_element() < 1e-5,
            "BodyBus did not return cleanly to silence"
        );
    }
}
