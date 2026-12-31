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

    /// Shape one footstep sample according to its floor material.
    #[inline]
    pub(super) fn process(&mut self, x: f32, sample_rate: f32) -> f32 {
        if self.surface == Surface::None {
            return x;
        }
        let sr = sample_rate.max(8_000.0);
        let t = self.elapsed;
        self.elapsed += 1.0 / sr;

        match self.surface {
            Surface::None => x,
            Surface::Carpet => {
                // Warm, damped low-mid thud: dual-stage low-pass (~460 Hz) strips crisp
                // heel transients while preserving plush sub-body weight.
                let a = (1.0 - (-TAU * 460.0 / sr).exp()).clamp(0.015, 0.92);
                self.lp1 += (x - self.lp1) * a;
                self.lp2 += (self.lp1 - self.lp2) * a;
                // Gentle 165 Hz plush body emphasis.
                let f = (TAU * 165.0 / sr).min(0.45);
                let high = self.lp2 - self.res_low - 0.85 * self.res_band;
                self.res_band += f * high;
                self.res_low += f * self.res_band;
                (self.lp2 * 0.82 + self.res_band * 0.22).clamp(-1.4, 1.4)
            }
            Surface::Marble => {
                // Crisp high-mid heel click on polished stone: high-pass presence above 1.2 kHz
                // plus a short damped leather-on-marble modal click transient at onset.
                let hp_r = (-TAU * 1150.0 / sr).exp();
                let hp = hp_r * (self.hp_out + x - self.hp_prev);
                self.hp_prev = x;
                self.hp_out = hp;

                let f = (TAU * 2600.0 / sr).min(0.75);
                let high = x - self.res_low - 0.50 * self.res_band;
                self.res_band += f * high;
                self.res_low += f * self.res_band;

                // Subtle hard-heel contact transient (peaks at ~4 ms, fades cleanly by ~28 ms).
                let click = if (0.002..0.032).contains(&t) {
                    let s = t - 0.002;
                    let n = next_noise(&mut self.rng);
                    let a_hi = (1.0 - (-TAU * 2400.0 / sr).exp()).clamp(0.05, 0.95);
                    self.tex_lp += (n - self.tex_lp) * a_hi;
                    let tap_air = n - self.tex_lp;
                    let modes = 0.55 * (TAU * 2180.0 * s).sin() * (-s * 175.0).exp()
                        + 0.40 * (TAU * 3560.0 * s).sin() * (-s * 240.0).exp();
                    let env = (s * 650.0).min(1.0) * (-s * 145.0).exp();
                    (modes * 0.55 + tap_air * 0.45) * env * 0.36
                } else {
                    0.0
                };

                (x * 0.68 + hp * 0.72 + self.res_band * 0.35 + click).clamp(-1.4, 1.4)
            }
            Surface::Wood => {
                // Warm hollow wooden plank resonance (~380 Hz + soft 1.6 kHz tap), brighter
                // than plush carpet but much warmer than polished marble.
                let a = (1.0 - (-TAU * 2200.0 / sr).exp()).clamp(0.04, 0.96);
                self.lp1 += (x - self.lp1) * a;

                let f = (TAU * 380.0 / sr).min(0.45);
                let high = self.lp1 - self.res_low - 0.42 * self.res_band;
                self.res_band += f * high;
                self.res_low += f * self.res_band;

                let knock = if (0.002..0.028).contains(&t) {
                    let s = t - 0.002;
                    let env = (s * 500.0).min(1.0) * (-s * 135.0).exp();
                    (0.55 * (TAU * 820.0 * s).sin() + 0.35 * (TAU * 1640.0 * s).sin()) * env * 0.14
                } else {
                    0.0
                };

                (self.lp1 * 0.74 + self.res_band * 0.48 + knock).clamp(-1.4, 1.4)
            }
            Surface::Stone => {
                // Dry outdoor stone/cobble: crisp mid-high presence + brief micro-grit attack.
                let hp_r = (-TAU * 950.0 / sr).exp();
                let hp = hp_r * (self.hp_out + x - self.hp_prev);
                self.hp_prev = x;
                self.hp_out = hp;

                let grit = if t < 0.045 {
                    let n = next_noise(&mut self.rng);
                    let a_hi = (1.0 - (-TAU * 4200.0 / sr).exp()).clamp(0.05, 0.95);
                    self.tex_lp += (n - self.tex_lp) * a_hi;
                    let grain = n - self.tex_lp;
                    let env = (t * 280.0).min(1.0) * (-t * 95.0).exp();
                    grain * env * 0.16
                } else {
                    0.0
                };
                (x * 0.82 + hp * 0.34 + grit).clamp(-1.4, 1.4)
            }
            Surface::Snow => {
                // Muffled low-end footstep body + unmistakable high-frequency crisp granular
                // snow crunch (heel compression + toe roll over 0..115 ms).
                let a = (1.0 - (-TAU * 520.0 / sr).exp()).clamp(0.02, 0.92);
                self.lp1 += (x - self.lp1) * a;
                self.lp2 += (self.lp1 - self.lp2) * a;

                let crunch = if t < 0.13 {
                    let n = next_noise(&mut self.rng);
                    // High-pass above 2.6 kHz and shape crisp granular impulses.
                    let a_lo = (1.0 - (-TAU * 2600.0 / sr).exp()).clamp(0.05, 0.95);
                    let a_hi = (1.0 - (-TAU * 7800.0 / sr).exp()).clamp(0.10, 0.98);
                    self.tex_lp += (n - self.tex_lp) * a_hi;
                    self.tex_hp += (self.tex_lp - self.tex_hp) * a_lo;
                    let band = self.tex_lp - self.tex_hp;
                    // Double crunch burst: heel bite (~14ms) + ball/toe squeeze (~52ms).
                    let heel = (-((t - 0.015) / 0.014).powi(2)).exp();
                    let toe = 0.78 * (-((t - 0.054) / 0.024).powi(2)).exp();
                    // Spiky micro-fracture modulation so it sounds crispy, not like white hiss.
                    let crystal = 0.45 + 0.55 * (n.abs() * 2.2).min(1.0);
                    band * (heel + toe) * crystal * 0.92
                } else {
                    0.0
                };
                (self.lp2 * 0.62 + crunch).clamp(-1.4, 1.4)
            }
            Surface::Wet => {
                // Dampened step + bright wet splash sheen / droplet spray over 0..150 ms.
                let a = (1.0 - (-TAU * 1350.0 / sr).exp()).clamp(0.03, 0.95);
                self.lp1 += (x - self.lp1) * a;

                let splash = if t < 0.16 {
                    let n = next_noise(&mut self.rng);
                    let a_lo = (1.0 - (-TAU * 1700.0 / sr).exp()).clamp(0.04, 0.95);
                    let a_hi = (1.0 - (-TAU * 6800.0 / sr).exp()).clamp(0.08, 0.98);
                    self.tex_lp += (n - self.tex_lp) * a_hi;
                    self.tex_hp += (self.tex_lp - self.tex_hp) * a_lo;
                    let spray = self.tex_lp - self.tex_hp;
                    let env = (t * 140.0).min(1.0) * (-t * 21.0).exp();
                    let shimmer = 0.65 + 0.35 * (TAU * 37.0 * t).sin().abs();
                    spray * env * shimmer * 0.74
                } else {
                    0.0
                };
                (self.lp1 * 0.80 + splash).clamp(-1.4, 1.4)
            }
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
}
