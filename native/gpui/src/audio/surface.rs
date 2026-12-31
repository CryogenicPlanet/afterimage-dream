//! Surface-material-aware footstep classification and real-time per-voice DSP shaping.
//!
//! Classifies the floor material under the listener (plush ballroom carpet,
//! polished marble, wooden corridors/stairs, stone terrace/quayside, snow crunch,
//! or wet rain/puddle sheen) and dynamically shapes each footstep voice with a
//! zero-allocation per-material filter + micro-texture contour inside `Mixer::render()`.
use super::Game;
use crate::memory::Hall;
use dream_layers::Depth;
use glam::Vec2;
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Surface {
    /// Non-footstep voice: bit-exact bypass.
    #[default]
    None,
    /// Plush crimson ballroom runner, rugs, or velvet mirror floor.
    Carpet,
    /// Polished ballroom marble and grand stone galleries.
    Marble,
    /// Suites corridor / kitchen timber, stairs, and mezzanine decking.
    Wood,
    /// Dry outdoor stone quay, garden terrace, garage concrete, or train platform.
    Stone,
    /// Exposed outdoor/terrace snow accumulation with crisp granular crunch.
    Snow,
    /// Wading water or rain-slicked outdoor stone with splash sheen.
    Wet,
}

/// Classify the walkable surface material underneath `p` in the current scene.
pub(super) fn classify(g: &Game, p: Vec2) -> Surface {
    let weather = g.mood.weather();
    let trip = g.excursion.as_ref();

    if trip.is_some_and(|e| e.wet()) {
        return Surface::Wet;
    }
    if trip.is_some_and(|e| e.on_stair() || e.on_mezzanine() || e.on_ribbon()) {
        return Surface::Wood;
    }

    let in_uncovered = g
        .hotel
        .uncovered
        .is_some_and(|[x0, z0, x1, z1]| p.x >= x0 && p.x <= x1 && p.y >= z0 && p.y <= z1);
    let in_hotel_main = g.set.depth == Depth::Hotel && g.set.memory.is_none();
    let outdoors = trip.is_some() || (in_hotel_main && in_uncovered);

    if outdoors {
        if weather.rain() > 0.08 {
            return Surface::Wet;
        }
        if weather.snow() > 0.08 {
            return Surface::Snow;
        }
        return Surface::Stone;
    }

    if let Some(world) = g.set.memory {
        return match world.hall {
            Hall::Orchard => {
                if weather.rain() > 0.08 {
                    Surface::Wet
                } else if weather.snow() > 0.08 {
                    Surface::Snow
                } else {
                    Surface::Stone
                }
            }
            Hall::Tracks | Hall::MotorCourt => Surface::Stone,
            Hall::Board => Surface::Wood,
            Hall::Gallery | Hall::Chapel | Hall::Recital | Hall::Meridian => Surface::Marble,
        };
    }

    match g.set.depth {
        Depth::Platform => return Surface::Stone,
        Depth::Archive | Depth::Memory => return Surface::Marble,
        Depth::Hotel => {}
    }

    // Placed rugs override underlying hotel floors.
    if g.mood
        .props
        .iter()
        .any(|prop| prop.asset == "rug" && prop.at().distance_squared(p) < 5.2)
    {
        return Surface::Carpet;
    }

    // Main ballroom: central crimson runner vs. surrounding polished marble.
    if p.x.abs() < 10.0 && p.y > -8.05 && p.y < 9.0 {
        if g.mood.environment.mezzanine {
            return Surface::Carpet;
        }
        if p.x.abs() <= 2.4 && (-8.0..=9.0).contains(&p.y) {
            return Surface::Carpet;
        }
        return Surface::Marble;
    }

    // South garage concrete bay.
    if p.y >= 9.0 {
        return Surface::Stone;
    }

    // East suites corridor and west kitchen wing (wood floors + center rugs).
    if (p.x.abs() - 17.5).abs() <= 2.4 && p.y.abs() <= 3.3 {
        return Surface::Carpet;
    }
    Surface::Wood
}

/// Subtle per-material playback pitch contour multiplier for footstep voices.
pub(super) fn speed_scale(surface: Surface) -> f64 {
    match surface {
        Surface::None => 1.0,
        Surface::Marble => 1.09,
        Surface::Carpet => 0.87,
        Surface::Wood => 0.95,
        Surface::Stone => 1.03,
        Surface::Snow => 0.90,
        Surface::Wet => 1.04,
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

/// Zero-allocation per-voice DSP filter and procedural micro-texture layer.
#[derive(Clone, Copy, Default)]
pub(super) struct SurfaceFilter {
    surface: Surface,
    lp1: f32,
    lp2: f32,
    hp_prev: f32,
    hp_out: f32,
    res_low: f32,
    res_band: f32,
    tex_lp: f32,
    tex_hp: f32,
    elapsed: f32,
    rng: u32,
}

impl SurfaceFilter {
    pub(super) fn new(surface: Surface, seed: u32) -> Self {
        Self {
            surface,
            rng: seed.wrapping_mul(0x9e37_79b9) ^ 0x51a7_3c11,
            ..Default::default()
        }
    }

    /// Shape one footstep sample according to its floor material with subtle
    /// heel-to-toe micro-texture contours.
    #[inline]
    pub(super) fn process(&mut self, x: f32, sample_rate: f32) -> f32 {
        if self.surface == Surface::None {
            return x;
        }
        let sr = sample_rate.max(8_000.0);
        let t = self.elapsed;
        self.elapsed += 1.0 / sr;

        let shaped = match self.surface {
            Surface::None => x,
            Surface::Carpet => {
                // Soft damped velvet/wool low-end thud: dual-stage low-pass (~440 Hz) strips
                // crisp heel transients while preserving plush sub-body weight, plus a delicate
                // muted pile-brush contour as the toe rolls off.
                let a = (1.0 - (-TAU * 440.0 / sr).exp()).clamp(0.015, 0.92);
                self.lp1 = flush_denormal(self.lp1 + (x - self.lp1) * a);
                self.lp2 = flush_denormal(self.lp2 + (self.lp1 - self.lp2) * a);
                // Gentle 152 Hz plush velvet body emphasis.
                let f = (TAU * 152.0 / sr).min(0.45);
                let high = self.lp2 - self.res_low - 0.82 * self.res_band;
                self.res_band = flush_denormal(self.res_band + f * high);
                self.res_low = flush_denormal(self.res_low + f * self.res_band);

                // Ultra-subtle muffled fiber brush during heel-to-toe transfer (~28..88 ms).
                let brush = if (0.028..0.092).contains(&t) {
                    let u = (t - 0.028) / 0.064;
                    let n = next_noise(&mut self.rng);
                    let a_hi = (1.0 - (-TAU * 1180.0 / sr).exp()).clamp(0.03, 0.95);
                    let a_lo = (1.0 - (-TAU * 520.0 / sr).exp()).clamp(0.02, 0.92);
                    self.tex_lp = flush_denormal(self.tex_lp + (n - self.tex_lp) * a_hi);
                    self.tex_hp = flush_denormal(self.tex_hp + (self.tex_lp - self.tex_hp) * a_lo);
                    let env = (u * std::f32::consts::PI).sin().powi(2);
                    (self.tex_lp - self.tex_hp) * env * 0.055
                } else {
                    0.0
                };

                self.lp2 * 0.82 + self.res_band * 0.24 + brush
            }
            Surface::Marble => {
                // Crisp leather-on-marble attack: high-pass presence above 1.15 kHz,
                // modal stone ring (~2.6 kHz), crisp heel-strike click, and a lighter
                // secondary toe-off micro-tap (~42..64 ms).
                let hp_r = (-TAU * 1150.0 / sr).exp();
                let hp = flush_denormal(hp_r * (self.hp_out + x - self.hp_prev));
                self.hp_prev = x;
                self.hp_out = hp;

                let f = (TAU * 2600.0 / sr).min(0.75);
                let high = x - self.res_low - 0.48 * self.res_band;
                self.res_band = flush_denormal(self.res_band + f * high);
                self.res_low = flush_denormal(self.res_low + f * self.res_band);

                // Primary hard-heel contact transient (peaks ~3.5 ms, fades cleanly by ~28 ms).
                let heel_click = if (0.0015..0.030).contains(&t) {
                    let s = t - 0.0015;
                    let n = next_noise(&mut self.rng);
                    let a_hi = (1.0 - (-TAU * 2550.0 / sr).exp()).clamp(0.05, 0.95);
                    self.tex_lp = flush_denormal(self.tex_lp + (n - self.tex_lp) * a_hi);
                    let tap_air = n - self.tex_lp;
                    let modes = 0.56 * (TAU * 2180.0 * s).sin() * (-s * 175.0).exp()
                        + 0.42 * (TAU * 3620.0 * s).sin() * (-s * 245.0).exp();
                    let env = (s * 720.0).min(1.0) * (-s * 150.0).exp();
                    (modes * 0.58 + tap_air * 0.42) * env * 0.36
                } else {
                    0.0
                };

                // Secondary softer sole/toe contact settle (~40..62 ms).
                let toe_tap = if (0.040..0.064).contains(&t) {
                    let s = t - 0.040;
                    let env = (s * 540.0).min(1.0) * (-s * 185.0).exp();
                    (0.55 * (TAU * 2880.0 * s).sin() + 0.35 * (TAU * 4280.0 * s).sin()) * env * 0.11
                } else {
                    0.0
                };

                x * 0.66 + hp * 0.74 + self.res_band * 0.36 + heel_click + toe_tap
            }
            Surface::Wood => {
                // Warm hollow wooden plank resonance (~365 Hz + 810/1620 Hz heel knock)
                // and a subtle secondary board settle (~44..72 ms), brighter than plush
                // carpet yet distinctly warmer than polished marble.
                let a = (1.0 - (-TAU * 2150.0 / sr).exp()).clamp(0.04, 0.96);
                self.lp1 = flush_denormal(self.lp1 + (x - self.lp1) * a);

                let f = (TAU * 365.0 / sr).min(0.45);
                let high = self.lp1 - self.res_low - 0.42 * self.res_band;
                self.res_band = flush_denormal(self.res_band + f * high);
                self.res_low = flush_denormal(self.res_low + f * self.res_band);

                let knock = if (0.002..0.028).contains(&t) {
                    let s = t - 0.002;
                    let env = (s * 520.0).min(1.0) * (-s * 140.0).exp();
                    (0.58 * (TAU * 810.0 * s).sin() + 0.34 * (TAU * 1620.0 * s).sin()) * env * 0.14
                } else {
                    0.0
                };

                let board_settle = if (0.044..0.074).contains(&t) {
                    let s = t - 0.044;
                    let u = s / 0.030;
                    let env = (u * std::f32::consts::PI).sin().powi(2);
                    (0.62 * (TAU * 520.0 * s).sin() + 0.28 * (TAU * 1140.0 * s).sin()) * env * 0.065
                } else {
                    0.0
                };

                self.lp1 * 0.74 + self.res_band * 0.48 + knock + board_settle
            }
            Surface::Stone => {
                // Dry outdoor stone/cobble: crisp mid-high heel strike + brief micro-grit
                // attack and subtle sole-grain toe release (~42..72 ms).
                let hp_r = (-TAU * 980.0 / sr).exp();
                let hp = flush_denormal(hp_r * (self.hp_out + x - self.hp_prev));
                self.hp_prev = x;
                self.hp_out = hp;

                let grit = if t < 0.076 {
                    let n = next_noise(&mut self.rng);
                    let a_hi = (1.0 - (-TAU * 4100.0 / sr).exp()).clamp(0.05, 0.95);
                    self.tex_lp = flush_denormal(self.tex_lp + (n - self.tex_lp) * a_hi);
                    let grain = n - self.tex_lp;
                    let heel_env = (t * 320.0).min(1.0) * (-t * 105.0).exp();
                    let toe_env = if (0.040..0.074).contains(&t) {
                        let u = (t - 0.040) / 0.034;
                        0.48 * (u * std::f32::consts::PI).sin().powi(2)
                    } else {
                        0.0
                    };
                    let bite = 0.65 + 0.35 * (n.abs() * 1.8).min(1.0);
                    grain * (heel_env + toe_env) * bite * 0.17
                } else {
                    0.0
                };
                x * 0.80 + hp * 0.36 + grit
            }
            Surface::Snow => {
                // Muffled low-end footstep body + unmistakable crisp granular snow
                // double-crunch (distinct heel compression bite + ball/toe squeeze roll).
                let a = (1.0 - (-TAU * 500.0 / sr).exp()).clamp(0.02, 0.92);
                self.lp1 = flush_denormal(self.lp1 + (x - self.lp1) * a);
                self.lp2 = flush_denormal(self.lp2 + (self.lp1 - self.lp2) * a);

                let crunch = if t < 0.135 {
                    let n = next_noise(&mut self.rng);
                    // High-pass above 2.5 kHz and shape crisp granular crystal impulses.
                    let a_lo = (1.0 - (-TAU * 2550.0 / sr).exp()).clamp(0.05, 0.95);
                    let a_hi = (1.0 - (-TAU * 8000.0 / sr).exp()).clamp(0.10, 0.98);
                    self.tex_lp = flush_denormal(self.tex_lp + (n - self.tex_lp) * a_hi);
                    self.tex_hp = flush_denormal(self.tex_hp + (self.tex_lp - self.tex_hp) * a_lo);
                    let band = self.tex_lp - self.tex_hp;
                    // Distinct double crunch: crisp heel bite (~14 ms) + toe-roll squeeze (~54 ms).
                    let heel = (-((t - 0.014) / 0.012).powi(2)).exp();
                    let toe = 0.84 * (-((t - 0.054) / 0.021).powi(2)).exp();
                    // Spiky micro-fracture modulation + subtle cold-crystal squeak partial.
                    let crystal = 0.38 + 0.62 * (n.abs() * 2.4).min(1.0);
                    let squeak = 0.08 * (TAU * 3780.0 * t).sin() * (0.4 + 0.6 * n.abs());
                    (band * crystal + squeak) * (heel + toe) * 0.94
                } else {
                    0.0
                };
                self.lp2 * 0.60 + crunch
            }
            Surface::Wet => {
                // Dampened step + two-stage wet shimmer: initial puddle heel slap followed
                // by sparkling high-frequency droplet spray & shimmering ripple tail.
                let a = (1.0 - (-TAU * 1300.0 / sr).exp()).clamp(0.03, 0.95);
                self.lp1 = flush_denormal(self.lp1 + (x - self.lp1) * a);

                let splash = if t < 0.165 {
                    let n = next_noise(&mut self.rng);
                    let a_lo = (1.0 - (-TAU * 1850.0 / sr).exp()).clamp(0.04, 0.95);
                    let a_hi = (1.0 - (-TAU * 7200.0 / sr).exp()).clamp(0.08, 0.98);
                    self.tex_lp = flush_denormal(self.tex_lp + (n - self.tex_lp) * a_hi);
                    self.tex_hp = flush_denormal(self.tex_hp + (self.tex_lp - self.tex_hp) * a_lo);
                    let spray = self.tex_lp - self.tex_hp;
                    // Quick puddle slap at heel + shimmering droplet release tail.
                    let slap = (t * 240.0).min(1.0) * (-t * 78.0).exp();
                    let tail = if t > 0.018 {
                        let s = t - 0.018;
                        (s * 90.0).min(1.0) * (-s * 19.0).exp()
                    } else {
                        0.0
                    };
                    let shimmer = 0.58
                        + 0.24 * (TAU * 37.0 * t).sin().abs()
                        + 0.18 * (TAU * 83.0 * t).cos().abs();
                    let droplets = 0.72 + 0.28 * (n.abs() * 2.0).min(1.0);
                    spray * (0.55 * slap + 0.72 * tail) * shimmer * droplets * 0.78
                } else {
                    0.0
                };
                self.lp1 * 0.78 + splash
            }
        };

        if shaped.is_finite() {
            shaped.clamp(-1.4, 1.4)
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{STEPS, Voice};
    use super::*;
    use crate::environment::{Downpour, Shower};
    use glam::vec2;

    /// Render a single footstep clip through a given `SurfaceFilter` and return
    /// `(low_energy, high_energy, high_to_low_ratio, total_energy)`.
    fn spectral_profile(surface: Surface) -> (f32, f32, f32, f32) {
        let sr = 48_000.0_f32;
        let mut voice = Voice::new(STEPS[0], Vec2::ONE, speed_scale(surface));
        let mut filter = SurfaceFilter::new(surface, 17);
        let dt = super::super::RATE / sr as f64;
        // Split at ~1.5 kHz with a simple one-pole crossover to measure low vs high energy.
        let alpha = 1.0 - (-TAU * 1500.0 / sr).exp();
        let mut lp = 0.0_f32;
        let mut low_e = 0.0_f32;
        let mut high_e = 0.0_f32;
        let mut peak = 0.0_f32;
        for _ in 0..9600 {
            let raw = voice.sample(dt, false);
            let y = filter.process(raw, sr);
            assert!(y.is_finite(), "non-finite footstep sample for {surface:?}");
            peak = peak.max(y.abs());
            lp += (y - lp) * alpha;
            let hi = y - lp;
            low_e += lp * lp;
            high_e += hi * hi;
        }
        assert!(
            peak > 0.01 && peak <= 1.45,
            "unsafe peak {peak} for {surface:?}"
        );
        (low_e, high_e, high_e / low_e.max(1e-6), low_e + high_e)
    }

    #[test]
    fn classifies_hotel_carpet_marble_wood_stone_snow_and_wet() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        g.mood.environment.shower = Some(Shower {
            kind: Downpour::Snow,
            density: 0.0,
            ..Default::default()
        });

        // Ballroom crimson runner -> Carpet; side ballroom floor -> Marble.
        assert_eq!(classify(&g, vec2(0.0, 0.5)), Surface::Carpet);
        assert_eq!(classify(&g, vec2(5.5, 0.5)), Surface::Marble);
        // Suites corridor outside rug -> Wood; corridor rug -> Carpet.
        assert_eq!(classify(&g, vec2(12.5, 4.0)), Surface::Wood);
        assert_eq!(classify(&g, vec2(17.5, 0.0)), Surface::Carpet);
        // Dry garden terrace -> Stone; garage -> Stone.
        assert_eq!(classify(&g, vec2(0.0, -13.0)), Surface::Stone);
        assert_eq!(classify(&g, vec2(0.0, 13.0)), Surface::Stone);

        // Snow on uncovered garden terrace -> Snow; indoor ballroom stays Marble!
        g.mood.environment.shower = Some(Shower {
            kind: Downpour::Snow,
            density: 0.9,
            ..Default::default()
        });
        assert_eq!(classify(&g, vec2(0.0, -13.0)), Surface::Snow);
        assert_eq!(classify(&g, vec2(5.5, 0.5)), Surface::Marble);

        // Rain on uncovered garden terrace -> Wet; indoor ballroom stays Carpet/Marble!
        g.mood.environment.shower = Some(Shower {
            kind: Downpour::Rain,
            density: 0.9,
            ..Default::default()
        });
        assert_eq!(classify(&g, vec2(0.0, -13.0)), Surface::Wet);
        assert_eq!(classify(&g, vec2(0.0, 0.5)), Surface::Carpet);
    }

    #[test]
    fn carpet_marble_snow_and_wet_produce_distinct_footstep_spectra() {
        let (_, _, carpet_ratio, carpet_tot) = spectral_profile(Surface::Carpet);
        let (_, _, marble_ratio, _) = spectral_profile(Surface::Marble);
        let (_, _, wood_ratio, _) = spectral_profile(Surface::Wood);
        let (_, snow_hi, snow_ratio, _) = spectral_profile(Surface::Snow);
        let (_, wet_hi, wet_ratio, _) = spectral_profile(Surface::Wet);

        assert!(
            marble_ratio > carpet_ratio * 2.5,
            "marble ({marble_ratio}) should be significantly brighter than carpet ({carpet_ratio})"
        );
        assert!(
            marble_ratio > wood_ratio && wood_ratio > carpet_ratio,
            "expected brightness ordering marble ({marble_ratio}) > wood ({wood_ratio}) > carpet ({carpet_ratio})"
        );
        assert!(
            snow_ratio > carpet_ratio * 2.0 && snow_hi > 0.05,
            "snow crunch should add crisp high-frequency energy: ratio={snow_ratio}, hi={snow_hi}"
        );
        assert!(
            wet_ratio > carpet_ratio * 1.5 && wet_hi > 0.03,
            "wet splash should add bright splash sheen: ratio={wet_ratio}, hi={wet_hi}"
        );
        assert!(carpet_tot > 0.1, "carpet footstep should remain audible");
    }

    #[test]
    fn none_is_bit_exact_bypass_and_snow_exhibits_double_crunch_with_seed_variation() {
        let mut bypass = SurfaceFilter::default();
        for x in [-0.75_f32, 0.0, 0.3125, 0.99] {
            assert_eq!(bypass.process(x, 48_000.0), x);
        }

        // Verify snow produces distinct heel-bite and toe-squeeze double-crunch bursts
        // and consecutive step seeds vary micro-granular texture cleanly.
        let sr = 48_000.0_f32;
        let mut snow_a = SurfaceFilter::new(Surface::Snow, 1);
        let mut snow_b = SurfaceFilter::new(Surface::Snow, 2);
        let mut heel_e = 0.0_f32;
        let mut toe_e = 0.0_f32;
        let mut diff_e = 0.0_f32;
        for i in 0..7200 {
            let a = snow_a.process(0.0, sr);
            let b = snow_b.process(0.0, sr);
            assert!(a.is_finite() && b.is_finite());
            let ms = i as f32 * 1000.0 / sr;
            if (5.0..28.0).contains(&ms) {
                heel_e += a * a;
            } else if (40.0..74.0).contains(&ms) {
                toe_e += a * a;
            }
            diff_e += (a - b) * (a - b);
        }
        assert!(
            heel_e > 0.05 && toe_e > 0.05,
            "expected snow double-crunch in heel ({heel_e}) and toe ({toe_e}) windows"
        );
        assert!(
            diff_e > 0.05,
            "expected distinct granular texture across consecutive step seeds"
        );
    }
}
