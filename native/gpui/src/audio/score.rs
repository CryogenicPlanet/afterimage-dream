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
    /// Normalized dream depth (`0.0` hotel, `0.35` L1, `0.68` L2, `1.0` L3) for stereo width & tape feel.
    pub dream_depth: f32,
    /// Kick-warning urgency (`0.0..=1.0`) when a dream deadline (< 18 s) or train departure nears.
    pub kick_warning: f32,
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
            dream_depth: 0.0,
            kick_warning: 0.0,
        };
    }

    // Dream layers (Layer 1 Platform / Memory 1, Layer 2 Archive / Memory 2, Layer 3 Deep Memory).
    // Time-dilated brass deepens in pitch and weight with each layer; the Parisian chanson
    // (or custom personal kick track) bleeds downward slowed 2x -> 3x -> 4x, swelling when
    // the dream's kick/deadline approaches.
    let (dream_base, dream_speed, chanson_speed, bleed_base, sub_base, depth_norm) =
        match dream_depth {
            1 => (0.155, 0.96, 0.48, 0.054, 0.088, 0.35),
            2 => (0.175, 0.78, 0.34, 0.066, 0.108, 0.68),
            _ => (0.195, 0.62, 0.24, 0.078, 0.128, 1.0),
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
        dream_depth: depth_norm,
        kick_warning: kick_warning * chat_duck,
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

#[inline]
fn flush_denormal(x: f32) -> f32 {
    if x.abs() < 1e-18 { 0.0 } else { x }
}

/// Advance a critically-damped second-order flywheel (`zeta = 1.0`) for realistic
/// analog tape transport inertia without overshoot or pitch snaps.
#[inline]
fn step_tape_inertia(pos: &mut f64, vel: &mut f64, target: f64, dt_s: f64, omega: f64) {
    let acc = omega * omega * (target - *pos) - 2.0 * omega * *vel;
    *vel += acc * dt_s;
    *pos = (*pos + *vel * dt_s).clamp(0.08, 2.0);
}

/// Warm analog tape saturation with unity small-signal gain and smooth harmonic compression.
#[inline]
fn tape_saturate(x: f32, drive: f32) -> f32 {
    let k = 1.0 + drive * 1.15;
    let norm = k.tanh().max(1e-4);
    let biased = x * k + 0.032 * drive * x * x;
    biased.tanh() / norm
}

/// Audio-thread continuous music & ambience bus with analog tape transport inertia,
/// dream-depth stereo width expansion, kick-warning harmonic swell, warm saturation,
/// and linked-stereo soft-knee bus limiting.
pub(super) struct ScoreBus {
    chanson: Voice,
    dream: Voice,
    tension: Voice,
    outdoors: [Voice; 2],
    subconscious: [Voice; 2],
    target: ScoreMix,
    chanson_vel: f64,
    dream_vel: f64,
    tape_scale: f64,
    tape_scale_vel: f64,
    wow_phase: f32,
    warmth: f32,
    cur_depth: f32,
    cur_kick: f32,
    kick_pulse_phase: f32,
    kick_osc_phase: [f32; 3],
    kick_lp1: Vec2,
    kick_lp2: Vec2,
    spread_buf: Box<[f32]>,
    spread_pos: usize,
    spread_lp: f32,
    spread_hp: f32,
    lp_state: Vec2,
    dc_in: Vec2,
    dc_out: Vec2,
    lim_env: f32,
    sample_rate: f32,
}

impl ScoreBus {
    pub(super) fn new(sample_rate: u32) -> Self {
        let sr = sample_rate.max(8_000) as f32;
        let spread_len = ((sr * 0.012).ceil() as usize).max(64);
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
            chanson_vel: 0.0,
            dream_vel: 0.0,
            tape_scale: 1.0,
            tape_scale_vel: 0.0,
            wow_phase: 0.0,
            warmth: 0.0,
            cur_depth: 0.0,
            cur_kick: 0.0,
            kick_pulse_phase: 0.0,
            kick_osc_phase: [0.0; 3],
            kick_lp1: Vec2::ZERO,
            kick_lp2: Vec2::ZERO,
            spread_buf: vec![0.0_f32; spread_len].into_boxed_slice(),
            spread_pos: 0,
            spread_lp: 0.0,
            spread_hp: 0.0,
            lp_state: Vec2::ZERO,
            dc_in: Vec2::ZERO,
            dc_out: Vec2::ZERO,
            lim_env: 0.0,
            sample_rate: sr,
        }
    }

    pub(super) fn update(&mut self, target: ScoreMix) {
        self.target = target;
    }

    pub(super) fn reset_filter(&mut self) {
        self.chanson_vel = 0.0;
        self.dream_vel = 0.0;
        self.tape_scale_vel = 0.0;
        self.kick_lp1 = Vec2::ZERO;
        self.kick_lp2 = Vec2::ZERO;
        self.spread_buf.fill(0.0);
        self.spread_pos = 0;
        self.spread_lp = 0.0;
        self.spread_hp = 0.0;
        self.lp_state = Vec2::ZERO;
        self.dc_in = Vec2::ZERO;
        self.dc_out = Vec2::ZERO;
        self.lim_env = 0.0;
    }

    /// Render one stereo frame of music + ambient beds.
    /// `fade` advances on device real-time; `dt` carries `time_scale`.
    pub(super) fn sample(&mut self, fade: f32, dt: f64, time_scale: f64) -> Vec2 {
        let dt_s = (fade as f64 / RATE).clamp(1e-6, 0.05);
        let dt_f = dt_s as f32;
        let inv_sr = 1.0 / self.sample_rate;

        // Smoothly glide tape transport flywheel speed & dream-layer voice speeds.
        let target_scale = time_scale.clamp(0.12, 1.5);
        step_tape_inertia(
            &mut self.tape_scale,
            &mut self.tape_scale_vel,
            target_scale,
            dt_s,
            3.6,
        );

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
        step_tape_inertia(
            &mut self.chanson.speed,
            &mut self.chanson_vel,
            chanson_speed,
            dt_s,
            2.8,
        );
        step_tape_inertia(
            &mut self.dream.speed,
            &mut self.dream_vel,
            dream_speed,
            dt_s,
            2.5,
        );

        // Smooth analog warmth, dream depth, and kick-warning urgency.
        let smooth_slow = (1.0 - (-dt_f / 0.14).exp()).clamp(0.0001, 0.20);
        self.warmth += (self.target.warmth - self.warmth) * smooth_slow;
        self.cur_depth += (self.target.dream_depth.clamp(0.0, 1.0) - self.cur_depth) * smooth_slow;
        self.cur_kick += (self.target.kick_warning.clamp(0.0, 1.0) - self.cur_kick) * smooth_slow;

        // Subtle analog tape wow (0.37 Hz, max +/-0.22% pitch drift inside warm dreams).
        self.wow_phase = (self.wow_phase + 0.37 * dt_f) % 1.0;
        let wow_depth = (0.0022 * (self.warmth * 0.55 + self.cur_depth * 0.45)) as f64;
        let wow = 1.0 + wow_depth * (std::f32::consts::TAU * self.wow_phase).sin() as f64;
        let music_dt = (fade as f64 * self.tape_scale * wow)
            .max(fade as f64 * 0.12 * time_scale.signum().max(0.0));

        // 1. Melodic score voices (chanson + Inception brass).
        let mut melodic = Vec2::ZERO;
        let ch_rate = if self.target.chanson == Vec2::ZERO {
            0.00065
        } else {
            0.00022
        };
        self.chanson.gain += (self.target.chanson - self.chanson.gain) * fade * ch_rate;
        if self.chanson.gain.length_squared() > 1e-8 {
            melodic += self.chanson.gain * self.chanson.sample(music_dt, true);
        }

        let dr_rate = if self.target.dream == Vec2::ZERO {
            0.00055
        } else {
            0.00018
        };
        self.dream.gain += (self.target.dream - self.dream.gain) * fade * dr_rate;
        if self.dream.gain.length_squared() > 1e-8 {
            melodic += self.dream.gain * self.dream.sample(music_dt, true);
        }

        // Gentle mono-compatible stereo width expansion as dream depth deepens (L1 -> L2 -> L3).
        // Complementary +/- side bloom sums identically to zero in mono (zero comb cancellation).
        let mono_melodic = 0.5 * (melodic.x + melodic.y);
        let spread_len = self.spread_buf.len();
        self.spread_buf[self.spread_pos] = flush_denormal(mono_melodic);
        let delay_samples = ((0.0058 * self.sample_rate) as usize).clamp(8, spread_len - 1);
        let read_idx = (self.spread_pos + spread_len - delay_samples) % spread_len;
        let delayed = self.spread_buf[read_idx];
        self.spread_pos = (self.spread_pos + 1) % spread_len;

        // Band-limit the stereo bloom (220 Hz..4.8 kHz) so sub-bass stays tight and centered.
        let a_hi = (1.0 - (-std::f32::consts::TAU * 4800.0 * inv_sr).exp()).clamp(0.05, 0.96);
        let a_lo = (1.0 - (-std::f32::consts::TAU * 220.0 * inv_sr).exp()).clamp(0.005, 0.50);
        self.spread_lp = flush_denormal(self.spread_lp + (delayed - self.spread_lp) * a_hi);
        self.spread_hp = flush_denormal(self.spread_hp + (self.spread_lp - self.spread_hp) * a_lo);
        let spread_band = self.spread_lp - self.spread_hp;
        let width_amount = (self.cur_depth * 0.44).clamp(0.0, 0.44);
        let mut bus = melodic + vec2(spread_band, -spread_band) * width_amount;

        // 2. Subconscious pursuit tension ostinato (blended device + time_scale clock).
        let tn_rate = if self.target.tension == Vec2::ZERO {
            0.00085
        } else {
            0.00038
        };
        self.tension.gain += (self.target.tension - self.tension.gain) * fade * tn_rate;
        if self.tension.gain.length_squared() > 1e-8 {
            let tn_dt = fade as f64 * (0.45 + 0.55 * self.tape_scale.clamp(0.15, 1.5));
            bus += self.tension.gain * self.tension.sample(tn_dt, true);
        }

        // 3. Kick-warning harmonic brass/sub-octave swell & accelerating chronometer pulse
        //    when a dream deadline (< 18 s) or platform train departure approaches.
        let mut kick_duck = 1.0_f32;
        if self.cur_kick > 1e-4 {
            let pulse_hz = 0.68 + 0.72 * self.cur_kick;
            self.kick_pulse_phase = (self.kick_pulse_phase + pulse_hz * dt_f) % 1.0;
            let swell_wave = 0.5 - 0.5 * (std::f32::consts::TAU * self.kick_pulse_phase).cos();
            let pulse = 0.42 + 0.58 * swell_wave.powf(1.55);

            // Warm low-brass chordal stack: A1 (55 Hz), E2 (82.41 Hz), A2 (110 Hz) with subtle stereo detune.
            let freqs = [55.0_f32, 82.41_f32, 110.0_f32];
            for (p, &f) in self.kick_osc_phase.iter_mut().zip(&freqs) {
                *p = (*p + f * inv_sr) % 1.0;
            }
            let p0 = std::f32::consts::TAU * self.kick_osc_phase[0];
            let p1 = std::f32::consts::TAU * self.kick_osc_phase[1];
            let p2 = std::f32::consts::TAU * self.kick_osc_phase[2];
            // Softly detuned stereo ensemble spread for warm orchestral brass swell.
            let detune = 0.28 * (std::f32::consts::TAU * self.wow_phase).sin();
            let raw_l =
                0.52 * p0.sin() + 0.30 * (p1 + detune).sin() + 0.18 * (p2 - detune * 1.4).sin();
            let raw_r = 0.52 * (p0 + 0.12).sin()
                + 0.30 * (p1 - detune).sin()
                + 0.18 * (p2 + detune * 1.4).sin();

            // Two-pole warm low-pass opens slightly as urgency mounts.
            let kick_cut = 260.0 + 480.0 * self.cur_kick;
            let ka = (1.0 - (-std::f32::consts::TAU * kick_cut * inv_sr).exp()).clamp(0.008, 0.55);
            self.kick_lp1 += (vec2(raw_l, raw_r) - self.kick_lp1) * ka;
            self.kick_lp2 += (self.kick_lp1 - self.kick_lp2) * ka;
            self.kick_lp1 = vec2(
                flush_denormal(self.kick_lp1.x),
                flush_denormal(self.kick_lp1.y),
            );
            self.kick_lp2 = vec2(
                flush_denormal(self.kick_lp2.x),
                flush_denormal(self.kick_lp2.y),
            );

            let kick_level = 0.068 * self.cur_kick.powf(1.15) * pulse;
            bus += self.kick_lp2 * kick_level;
            kick_duck = 1.0 - 0.24 * self.cur_kick * swell_wave;
        } else {
            self.kick_lp1 *= 0.985;
            self.kick_lp2 *= 0.985;
        }

        // 4. Stereo-decorrelated Parisian night air (outdoors) & cavernous dream drone.
        let mut amb = Vec2::ZERO;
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
                amb += voice.gain * voice.sample(dt, true);
            }
        }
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
                amb += voice.gain * voice.sample(music_dt, true) * kick_duck;
            }
        }
        // Subtle M/S width expansion on ambient beds as dream layers deepen.
        if self.cur_depth > 0.01 && amb.length_squared() > 1e-12 {
            let mid = 0.5 * (amb.x + amb.y);
            let side = 0.5 * (amb.x - amb.y) * (1.0 + 0.30 * self.cur_depth);
            amb = vec2(mid + side, mid - side);
        }
        bus += amb;

        // Exact-zero silence fast path when completely idle (`ScoreMix::default()`).
        if bus.length_squared() <= 1e-14
            && self.lp_state.length_squared() <= 1e-14
            && self.dc_out.length_squared() <= 1e-14
        {
            self.lp_state = Vec2::ZERO;
            self.dc_in = Vec2::ZERO;
            self.dc_out = Vec2::ZERO;
            self.lim_env = 0.0;
            return Vec2::ZERO;
        }

        // 5. Time-dilation & deep-layer analog warmth low-pass filter + warm tape saturation.
        let filtered = if self.warmth > 0.01 {
            // Cutoff smoothly sweeps from ~9.2 kHz (open) down to ~1.7 kHz (warm slowed dream).
            let cutoff = 9200.0 * (1.0 - self.warmth) + 1700.0 * self.warmth;
            let alpha = (1.0 - (-std::f32::consts::TAU * cutoff * inv_sr).exp()).clamp(0.02, 1.0);
            self.lp_state += (bus - self.lp_state) * alpha;
            self.lp_state = vec2(
                flush_denormal(self.lp_state.x),
                flush_denormal(self.lp_state.y),
            );
            self.lp_state
        } else {
            self.lp_state = bus;
            bus
        };

        let sat_drive = (self.warmth * 0.65 + self.cur_depth * 0.35).clamp(0.0, 1.0);
        let warm = if sat_drive > 0.01 {
            vec2(
                tape_saturate(filtered.x, sat_drive),
                tape_saturate(filtered.y, sat_drive),
            )
        } else {
            filtered
        };

        // Gentle 14 Hz stereo DC blocker strips any 2nd-harmonic saturation offset.
        let dc_r = 1.0 - (std::f32::consts::TAU * 14.0 * inv_sr).clamp(0.0005, 0.02);
        let centered = warm - self.dc_in + self.dc_out * dc_r;
        self.dc_in = warm;
        self.dc_out = vec2(flush_denormal(centered.x), flush_denormal(centered.y));

        // 6. Linked-stereo soft-knee bus limiter for transparent, clip-free headroom.
        let det = self.dc_out.abs().max_element();
        let coeff = if det > self.lim_env {
            1.0 - (-dt_f / 0.0025).exp()
        } else {
            1.0 - (-dt_f / 0.110).exp()
        }
        .clamp(0.0002, 1.0);
        self.lim_env = flush_denormal(self.lim_env + (det - self.lim_env) * coeff);

        const KNEE_THRESH: f32 = 0.52;
        const KNEE_HALF: f32 = 0.14;
        const INV_RATIO: f32 = 1.0 / 6.0;
        let env = self.lim_env;
        let lim_gain = if env <= KNEE_THRESH - KNEE_HALF {
            1.0
        } else if env < KNEE_THRESH + KNEE_HALF {
            let x = env - (KNEE_THRESH - KNEE_HALF);
            let target = env - (1.0 - INV_RATIO) * x * x / (4.0 * KNEE_HALF);
            (target / env.max(1e-6)).clamp(0.0, 1.0)
        } else {
            let target = KNEE_THRESH + (env - KNEE_THRESH) * INV_RATIO;
            (target / env.max(1e-6)).clamp(0.0, 1.0)
        };

        let limited = self.dc_out * lim_gain;
        // Safety asymptotic ceiling (tends to 0.84) guarantees strict `<= 1.0` on any transient.
        let peak = limited.abs().max_element();
        let out = if peak > 0.72 {
            let over = peak - 0.72;
            limited * ((0.72 + 0.12 * over / (0.12 + over)) / peak)
        } else {
            limited
        };

        if out.is_finite() {
            out
        } else {
            self.reset_filter();
            Vec2::ZERO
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
    fn tape_inertia_glides_smoothly_and_stereo_width_expands_with_dream_depth() {
        let mut bus = ScoreBus::new(48_000);
        bus.update(ScoreMix {
            chanson: vec2(0.10, 0.10),
            chanson_speed: 0.24,
            dream: vec2(0.16, 0.16),
            dream_speed: 0.62,
            warmth: 0.6,
            dream_depth: 1.0,
            ..Default::default()
        });
        // One sample in: flywheel inertia prevents instant pitch snap.
        let _ = bus.sample(0.5, 0.125, 0.25);
        assert!(
            bus.tape_scale > 0.99 && bus.chanson.speed > 0.99,
            "expected gradual tape inertia glide, got scale={}, chanson_speed={}",
            bus.tape_scale,
            bus.chanson.speed
        );
        // After ~2 seconds, tape transport glides smoothly near target speeds.
        for _ in 0..96_000 {
            let s = bus.sample(0.5, 0.125, 0.25);
            assert!(s.is_finite());
        }
        assert!(
            (bus.tape_scale - 0.25).abs() < 0.03 && (bus.chanson.speed - 0.24).abs() < 0.03,
            "tape inertia did not settle cleanly: scale={}, chanson_speed={}",
            bus.tape_scale,
            bus.chanson.speed
        );

        // Stereo width ratio (side / mid) expands monotonically from Layer 1 -> Layer 2 -> Layer 3.
        let measure_width = |depth: f32| -> f32 {
            let mut b = ScoreBus::new(48_000);
            b.update(ScoreMix {
                chanson: Vec2::splat(0.12),
                chanson_speed: 0.5,
                dream: Vec2::splat(0.16),
                dream_speed: 0.85,
                warmth: 0.25,
                dream_depth: depth,
                ..Default::default()
            });
            let mut mid_e = 0.0_f32;
            let mut side_e = 0.0_f32;
            for i in 0..48_000 {
                let s = b.sample(0.5, 0.5, 1.0);
                if i >= 24_000 {
                    let m = 0.5 * (s.x + s.y);
                    let sd = 0.5 * (s.x - s.y);
                    mid_e += m * m;
                    side_e += sd * sd;
                }
            }
            (side_e / mid_e.max(1e-9)).sqrt()
        };
        let w1 = measure_width(0.35);
        let w2 = measure_width(0.68);
        let w3 = measure_width(1.0);
        assert!(
            w1 > 0.03 && w2 > w1 * 1.4 && w3 > w2 * 1.25,
            "expected stereo width expansion L1 ({w1}) < L2 ({w2}) < L3 ({w3})"
        );
    }

    #[test]
    fn kick_warning_swell_and_soft_knee_limiter_maintain_headroom() {
        // Silent default stays bit-exact zero.
        let mut idle = ScoreBus::new(48_000);
        for _ in 0..4000 {
            assert_eq!(idle.sample(0.5, 0.5, 1.0), Vec2::ZERO);
        }

        // Kick-warning harmonic swell emits audible, smooth stereo energy on approaching deadline.
        let mut g = Game::new(1737324).unwrap();
        g.enable_frame();
        g.start();
        g.camera.p = g.people[0].pos + Vec2::Y * 1.7;
        g.enter_dream().unwrap();
        g.r.deadline = g.r.ticks + 180; // 6 seconds remaining (< 18s)
        let warn_mix = direct(&g, 0.0, false, false);
        assert!(
            warn_mix.kick_warning > 0.55,
            "expected strong kick warning under 18s deadline, got {}",
            warn_mix.kick_warning
        );

        let mut kick_bus = ScoreBus::new(48_000);
        kick_bus.update(ScoreMix {
            kick_warning: 0.85,
            warmth: 0.4,
            dream_depth: 0.68,
            ..Default::default()
        });
        let mut kick_energy = 0.0_f32;
        for _ in 0..48_000 {
            let s = kick_bus.sample(0.5, 0.5, 1.0);
            assert!(s.is_finite() && s.abs().max_element() <= 1.0);
            kick_energy += s.length_squared();
        }
        assert!(
            kick_energy > 0.05,
            "expected audible kick-warning harmonic swell, got energy={kick_energy}"
        );

        // Extreme overlapping score stems stay silky, finite, DC-centered, and strictly <= 1.0.
        let mut hot = ScoreBus::new(48_000);
        hot.update(ScoreMix {
            chanson: Vec2::splat(1.2),
            chanson_speed: 0.48,
            dream: Vec2::splat(1.3),
            dream_speed: 0.72,
            tension: Vec2::splat(1.1),
            outdoors: Vec2::splat(0.7),
            subconscious: Vec2::splat(0.9),
            warmth: 0.72,
            dream_depth: 1.0,
            kick_warning: 1.0,
        });
        let mut peak = 0.0_f32;
        let mut sum = Vec2::ZERO;
        let n = 72_000;
        for _ in 0..n {
            let s = hot.sample(0.5, 0.35, 0.7);
            assert!(s.is_finite(), "non-finite score limiter output");
            let a = s.abs().max_element();
            assert!(a <= 1.0, "score bus exceeded 1.0 headroom: {a}");
            peak = peak.max(a);
            sum += s;
        }
        let dc = (sum / n as f32).abs().max_element();
        assert!(
            peak > 0.45 && peak <= 0.88,
            "soft-knee limiter peak out of target envelope: {peak}"
        );
        assert!(dc < 1e-3, "excessive DC offset on score bus: {dc}");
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
