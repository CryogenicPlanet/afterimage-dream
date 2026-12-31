//! Shared atmospheric state for storms: gradual wetting and drying, gusting
//! wind waves, two-stroke lightning with speed-of-sound thunder delay, and
//! snow footprints that persist and gradually refill.
use crate::{
    environment::{Downpour, Shower},
    geometry::hash,
    precipitation::reach::Shelter,
};
use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3, vec2, vec3};

pub(crate) const MAX_PRINTS: usize = 24;
const SPEED_OF_SOUND: f32 = 343.0;

/// Packed GPU weather uniforms appended at the tail of `Frame`.
/// Every field defaults to zero when dry so shaders early-out at zero cost.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable, PartialEq)]
pub struct StormFrame {
    /// [wetness (0..1), rain_rate (0..2), gust_x (m/s), gust_z (m/s)]
    pub state: [f32; 4],
    /// [bolt_dir_x, bolt_dir_y, bolt_dir_z, bolt_flash (0..2.5)]
    pub bolt: [f32; 4],
    /// [puddle_fill (0..1), roof_flags, storm_dark (0..1), snow_rate (0..2)]
    pub sky: [f32; 4],
    /// Contiguous active snow footprints: [x, z, yaw_rad, depth (0..1, 0 ends list)]
    pub prints: [[f32; 4]; MAX_PRINTS],
}

#[derive(Clone, Copy, Debug, Default)]
struct Track {
    last: Vec2,
    valid: bool,
    side: f32,
}

#[derive(Clone, Copy, Debug, Default)]
struct Lightning {
    storm_time: f32,
    strike_id: u32,
    next_strike: f32,
    active_age: f32,
    active: bool,
    bolt_dir: Vec3,
    distance_m: f32,
    /// Countdown until delayed thunder reaches the hotel, and its strength.
    thunder_wait: f32,
    thunder_strength: f32,
    thunder_age: f32,
    thunder_live: bool,
}

impl Lightning {
    fn strike_direction(id: u32) -> (Vec3, f32) {
        let u = hash(id as usize * 37 + 11);
        let v = hash(id as usize * 53 + 29);
        let d = hash(id as usize * 71 + 43);
        // Place discharges across the valley sky (-Z) inside the main thunderhead
        // band so terrace, street and ballroom views catch internal cloud illumination.
        let azimuth = (u - 0.5) * 1.12;
        let elevation = 0.14 + v * 0.20;
        let (sx, cz) = azimuth.sin_cos();
        let (sy, cl) = elevation.sin_cos();
        let dir = vec3(sx * cl, sy, -cz * cl).normalize();
        let distance_m = 620.0 + d * 1580.0;
        (dir, distance_m)
    }

    /// Two uneven strokes separated by a brief dark trough: a quick leader
    /// stroke followed ~0.16s later by a brighter, longer-decaying restrike.
    fn envelope(age: f32) -> (f32, f32) {
        if !(0.0..=0.62).contains(&age) {
            return (0.0, 0.0);
        }
        let s1 = if age < 0.014 {
            (age / 0.014) * 0.78
        } else {
            0.78 * (-(age - 0.014) * 28.0).exp()
        };
        let a2 = age - 0.165;
        let s2 = if a2 <= 0.0 {
            0.0
        } else if a2 < 0.018 {
            (a2 / 0.018) * 1.38
        } else {
            1.38 * (-(a2 - 0.018) * 8.6).exp()
        };
        // Slight cloud-lobe shift between first stroke and restrike.
        let shift = if a2 > 0.0 { 1.0 } else { 0.0 };
        ((s1 + s2).min(1.65), shift)
    }

    fn step(&mut self, intensity: f32, dt: f32) {
        if self.thunder_wait > 0.0 {
            self.thunder_wait -= dt;
            if self.thunder_wait <= 0.0 {
                self.thunder_wait = 0.0;
                self.thunder_live = true;
                self.thunder_age = 0.0;
            }
        } else if self.thunder_live {
            self.thunder_age += dt;
            if self.thunder_age > 4.5 {
                self.thunder_live = false;
                self.thunder_strength = 0.0;
            }
        }

        if intensity <= 0.001 {
            if self.active {
                self.active_age += dt;
                if self.active_age > 0.65 {
                    self.active = false;
                }
            }
            self.storm_time = 0.0;
            self.next_strike = 0.0;
            return;
        }

        if self.next_strike <= 0.0 {
            // Schedule the first flash early enough to appear in dramatic storm
            // takes while leaving the opening seconds legible.
            self.next_strike = if intensity >= 1.2 { 1.65 } else { 2.15 };
        }
        self.storm_time += dt;
        if self.active {
            self.active_age += dt;
            if self.active_age > 0.65 {
                self.active = false;
            }
        }
        if self.storm_time >= self.next_strike {
            self.strike_id = self.strike_id.wrapping_add(1);
            let (dir, dist) = Self::strike_direction(self.strike_id);
            self.bolt_dir = dir;
            self.distance_m = dist;
            self.active = true;
            self.active_age = 0.0;
            self.thunder_wait = dist / SPEED_OF_SOUND;
            self.thunder_strength = (950.0 / dist).clamp(0.28, 1.0) * intensity.min(1.5);
            let cadence = (6.8 / intensity.clamp(0.5, 2.2)).clamp(2.8, 9.0);
            let jitter = 0.65 + 0.75 * hash(self.strike_id as usize * 89 + 7);
            self.next_strike = self.storm_time + cadence * jitter;
        }
    }

    fn sample(&self, dt: f32) -> [f32; 4] {
        if !self.active {
            return [0.0; 4];
        }
        let (flash, shift) = Self::envelope(self.active_age + dt);
        if flash <= 0.002 {
            return [0.0; 4];
        }
        let mut dir = self.bolt_dir;
        if shift > 0.5 {
            dir = (dir + vec3(0.06, 0.03, 0.0)).normalize();
        }
        [dir.x, dir.y, dir.z, flash]
    }
}

/// Deterministic gust vector shared by precipitation, trees, veil, string
/// lights, awnings, and river ripples.
pub(crate) fn gust_vector(shower: &Shower, time: f32) -> Vec2 {
    if shower.density <= 0.0 || shower.speed == 0.0 {
        return Vec2::ZERO;
    }
    let mut base = Vec2::from_array(shower.wind);
    if base.length_squared() < 0.25 {
        base = match shower.kind {
            Downpour::Rain => vec2(1.45, -0.85) * shower.density.min(1.5),
            Downpour::Snow => vec2(0.85, -0.45) * shower.density.min(1.5),
            Downpour::Petals | Downpour::Ash => vec2(0.7, -0.35),
            Downpour::Embers => vec2(0.45, -0.25),
            Downpour::Stars => Vec2::ZERO,
        };
    }
    if base.length_squared() < 1e-5 {
        return Vec2::ZERO;
    }
    let t = time * shower.speed.abs().clamp(0.15, 2.5);
    let envelope = 1.0
        + 0.36 * (t * 0.51).sin() * (t * 0.29 + 1.3).sin()
        + 0.22 * (t * 1.17 + 0.7).sin()
        + 0.11 * (t * 2.29 - 0.4).cos();
    let veer = 0.22 * (t * 0.37 + 0.4).sin() + 0.09 * (t * 0.93).cos();
    let (s, c) = veer.sin_cos();
    let turned = vec2(base.x * c - base.y * s, base.x * s + base.y * c);
    turned * envelope.clamp(0.38, 1.72)
}

/// Continuous storminess (0..1) from rain density, wind speed, clouds, or
/// explicit lightning request. Calm rain has low storminess; heavy gusts,
/// dense clouds or explicit lightning drive thunderheads and strikes.
pub(crate) fn storm_intensity(shower: &Shower, clouds: f32) -> f32 {
    if shower.kind != Downpour::Rain || shower.density <= 0.0 || shower.speed == 0.0 {
        return 0.0;
    }
    let wind = Vec2::from_array(shower.wind).length();
    let heavy = ((shower.density - 1.05) * 1.4).clamp(0.0, 1.0);
    let squall = ((wind - 4.2) / 5.0).clamp(0.0, 1.0);
    let overcast = ((clouds - 0.74) / 0.24).clamp(0.0, 1.0);
    let natural = (heavy * 0.65 + squall * 0.55 + overcast * 0.45).clamp(0.0, 1.2);
    shower
        .lightning
        .max(if heavy > 0.05 || squall > 0.15 || overcast > 0.35 {
            natural
        } else {
            0.0
        })
}

pub(crate) struct WeatherState {
    pub wetness: f32,
    pub puddle_fill: f32,
    pub rain_rate: f32,
    pub snow_rate: f32,
    pub storm_dark: f32,
    pub clock: f32,
    lightning: Lightning,
    prints: [[f32; 4]; MAX_PRINTS],
    print_count: usize,
    tracks: [Track; 42],
}

impl Default for WeatherState {
    fn default() -> Self {
        Self {
            wetness: 0.0,
            puddle_fill: 0.0,
            rain_rate: 0.0,
            snow_rate: 0.0,
            storm_dark: 0.0,
            clock: 0.0,
            lightning: Lightning::default(),
            prints: [[0.0; 4]; MAX_PRINTS],
            print_count: 0,
            tracks: [Track::default(); 42],
        }
    }
}

impl WeatherState {
    pub fn step(&mut self, weather: &Shower, clouds: f32, snow_cover: f32, gravity: f32, dt: f32) {
        self.clock += dt;
        let active_rain = if weather.kind == Downpour::Rain {
            weather.density.max(0.0)
        } else {
            0.0
        };
        let active_snow = if weather.kind == Downpour::Snow {
            weather.density.max(0.0)
        } else {
            0.0
        };
        let rate_scale = weather.speed.abs().clamp(0.0, 2.5) * gravity.max(0.0).sqrt();
        let rain_target = active_rain * rate_scale.min(1.8);
        let snow_target = active_snow * rate_scale.min(1.8);

        let rain_rise = if rain_target > self.rain_rate {
            3.2
        } else {
            2.4
        };
        self.rain_rate += (rain_target - self.rain_rate).clamp(-rain_rise * dt, rain_rise * dt);
        let snow_rise = if snow_target > self.snow_rate {
            2.6
        } else {
            2.2
        };
        self.snow_rate += (snow_target - self.snow_rate).clamp(-snow_rise * dt, snow_rise * dt);

        // Wet darkening arrives gradually during rain and dries slowly once
        // the sky clears; puddles swell behind surface dampness and linger longer.
        let frozen = weather.density > 0.0 && weather.speed == 0.0;
        let falling_rain = active_rain > 0.0 && rate_scale > 0.0;
        if falling_rain {
            let target_wet = (0.34 + 0.66 * active_rain.min(1.5) / 1.5).clamp(0.0, 1.0);
            let wet_rate = 0.38 + 0.32 * active_rain.min(1.5);
            self.wetness = (self.wetness
                + (target_wet - self.wetness) * (1.0 - (-wet_rate * dt).exp()))
            .clamp(0.0, 1.0);

            let target_puddle = (0.28 + 0.72 * active_rain.min(1.6) / 1.6).clamp(0.0, 1.0);
            let puddle_rate = 0.22 + 0.22 * active_rain.min(1.6);
            self.puddle_fill = (self.puddle_fill
                + (target_puddle - self.puddle_fill) * (1.0 - (-puddle_rate * dt).exp()))
            .clamp(0.0, 1.0);
        } else if active_rain == 0.0 && !frozen {
            let dry = if active_snow > 0.0 { 0.085 } else { 0.044 };
            self.wetness = (self.wetness - dry * dt).max(0.0);
            self.puddle_fill = (self.puddle_fill - dry * 0.58 * dt).max(0.0);
        }
        // Heavy settled snow covers wet stone until it thaws.
        if snow_cover > 0.7 && !frozen {
            self.puddle_fill *= (1.0 - 0.5 * dt).max(0.0);
        }

        let storm = storm_intensity(weather, clouds);
        let dark_target = if active_rain > 0.0 {
            (0.22 * active_rain.min(1.4) + 0.58 * storm.min(1.2)).clamp(0.0, 0.88)
        } else {
            0.0
        };
        self.storm_dark += (dark_target - self.storm_dark) * (1.0 - (-1.4 * dt).exp());
        if dark_target == 0.0 && self.storm_dark < 1e-4 {
            self.storm_dark = 0.0;
        }

        self.lightning.step(storm, dt);

        // Refill snow footprints gradually while snow falls or melts.
        if self.print_count > 0 {
            let refill = if snow_cover <= 0.04 {
                1.8
            } else if frozen {
                0.0
            } else {
                0.014
                    + active_snow * rate_scale.min(1.8) * 0.038
                    + active_rain * rate_scale.min(1.8) * 0.22
            };
            let mut write = 0;
            for read in 0..self.print_count {
                let mut p = self.prints[read];
                p[3] = (p[3] - refill * dt).min((snow_cover * 1.35).min(1.0));
                if p[3] > 0.02 {
                    self.prints[write] = p;
                    write += 1;
                }
            }
            self.prints[write..self.print_count].fill([0.0; 4]);
            self.print_count = write;
        }
        if snow_cover <= 0.05 {
            for t in &mut self.tracks {
                t.valid = false;
            }
        }
    }

    /// Record outdoor footsteps into settled snow for the player (slot 0) and
    /// walking guests (slots 1..).
    pub fn record_step(
        &mut self,
        slot: usize,
        pos: Vec2,
        yaw: f32,
        snow_cover: f32,
        shelter: &Shelter,
    ) {
        if snow_cover <= 0.08 || slot >= self.tracks.len() || !shelter.floor_exposed(pos) {
            if slot < self.tracks.len() {
                self.tracks[slot].valid = false;
            }
            return;
        }
        let track = &mut self.tracks[slot];
        if !track.valid {
            track.last = pos;
            track.valid = true;
            if track.side == 0.0 {
                track.side = 1.0;
            }
            return;
        }
        let delta = pos - track.last;
        let d2 = delta.length_squared();
        if d2 > 2.5 * 2.5 {
            track.last = pos;
            return;
        }
        if d2 < 0.40 * 0.40 {
            return;
        }
        let heading = delta.normalize();
        let right = vec2(-heading.y, heading.x);
        let side = track.side;
        track.side = -side;
        track.last = pos;
        let foot = pos + right * (side * 0.11);
        let angle = if delta.length_squared() > 1e-4 {
            heading.x.atan2(heading.y)
        } else {
            yaw
        };
        let entry = [foot.x, foot.y, angle, (snow_cover * 1.25).clamp(0.25, 1.0)];
        if self.print_count < MAX_PRINTS {
            self.prints[self.print_count] = entry;
            self.print_count += 1;
        } else {
            self.prints.copy_within(1..MAX_PRINTS, 0);
            self.prints[MAX_PRINTS - 1] = entry;
        }
    }

    /// Clear tracking for a slot that is airborne, dead, or absent.
    pub fn reset_track(&mut self, slot: usize) {
        if slot < self.tracks.len() {
            self.tracks[slot].valid = false;
        }
    }

    /// Ready audio hook: returns `(elapsed_seconds, intensity)` once a
    /// lightning bolt's speed-of-sound thunder reaches the hotel.
    #[cfg(test)]
    pub fn thunder_cue(&self) -> Option<(f32, f32)> {
        self.lightning
            .thunder_live
            .then_some((self.lightning.thunder_age, self.lightning.thunder_strength))
    }

    /// Distance in metres to the latest lightning strike and its thunder delay.
    #[cfg(test)]
    pub fn last_strike_delay(&self) -> Option<(f32, f32)> {
        (self.lightning.strike_id > 0).then_some((
            self.lightning.distance_m,
            self.lightning.distance_m / SPEED_OF_SOUND,
        ))
    }

    pub fn frame(&self, weather: &Shower, dt: f32, roof_flags: f32) -> StormFrame {
        let gust = gust_vector(weather, self.clock + dt);
        StormFrame {
            state: [self.wetness, self.rain_rate, gust.x, gust.y],
            bolt: self.lightning.sample(dt),
            sky: [
                self.puddle_fill,
                roof_flags,
                self.storm_dark,
                self.snow_rate,
            ],
            prints: self.prints,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wetness_rises_in_rain_and_dries_gradually() {
        let mut s = WeatherState::default();
        let rain = Shower {
            kind: Downpour::Rain,
            density: 1.0,
            ..Default::default()
        };
        let dry = Shower {
            kind: Downpour::Snow,
            density: 0.0,
            ..Default::default()
        };
        for _ in 0..60 {
            s.step(&rain, 0.5, 0.0, 1.0, 1.0 / 30.0);
        }
        assert!(s.wetness > 0.55 && s.wetness < 0.99, "wet={}", s.wetness);
        assert!(s.puddle_fill > 0.25 && s.puddle_fill < s.wetness);
        let peak_wet = s.wetness;
        let peak_puddle = s.puddle_fill;
        for _ in 0..90 {
            s.step(&dry, 0.4, 0.0, 1.0, 1.0 / 30.0);
        }
        assert!(s.wetness < peak_wet && s.wetness > 0.1);
        assert!(s.puddle_fill < peak_puddle && s.puddle_fill > 0.1);
    }

    #[test]
    fn storm_produces_two_uneven_flashes_and_delayed_thunder() {
        let mut s = WeatherState::default();
        let storm = Shower {
            kind: Downpour::Rain,
            density: 1.6,
            wind: [7.0, -4.0],
            lightning: 1.0,
            ..Default::default()
        };
        let mut peaks = Vec::new();
        let mut prev = 0.0;
        let mut rising = false;
        let mut thunder_seen = false;
        for _ in 0..360 {
            s.step(&storm, 0.95, 0.0, 1.0, 1.0 / 30.0);
            let f = s.frame(&storm, 0.0, 0.0).bolt[3];
            if f > prev + 0.02 {
                rising = true;
            } else if rising && f < prev - 0.02 {
                peaks.push(prev);
                rising = false;
            }
            prev = f;
            if s.thunder_cue().is_some() {
                thunder_seen = true;
            }
        }
        assert!(peaks.len() >= 2, "expected two flashes, got {peaks:?}");
        assert!(
            (peaks[0] - peaks[1]).abs() > 0.15,
            "flashes should be uneven: {peaks:?}"
        );
        let (dist, delay) = s.last_strike_delay().expect("strike recorded");
        assert!(dist >= 600.0 && delay >= 1.7);
        assert!(thunder_seen, "delayed thunder hook should trigger");
    }

    #[test]
    fn dry_weather_emits_zero_storm_frame() {
        let s = WeatherState::default();
        let dry = Shower {
            density: 0.0,
            ..Default::default()
        };
        assert_eq!(s.frame(&dry, 0.0, 0.0), StormFrame::default());
        assert_eq!(gust_vector(&dry, 3.5), Vec2::ZERO);
    }

    #[test]
    fn outdoor_snow_footprints_persist_and_gradually_refill() {
        let mut h = crate::hotel::Hotel::default();
        h.uncovered = Some([-23.5, -16.8, 23.5, -8.05]);
        let shelter = Shelter::new(&h);
        let mut s = WeatherState::default();
        let snow = Shower {
            kind: Downpour::Snow,
            density: 1.0,
            ..Default::default()
        };
        // Indoors produces no footprints; walking outdoors on the terrace does.
        s.record_step(0, vec2(0.0, 0.0), 0.0, 0.6, &shelter);
        s.record_step(0, vec2(0.0, 1.0), 0.0, 0.6, &shelter);
        assert_eq!(s.prints[0][3], 0.0);

        s.record_step(0, vec2(0.0, -12.0), 0.0, 0.6, &shelter);
        s.record_step(0, vec2(0.0, -12.8), 0.0, 0.6, &shelter);
        let initial_depth = s.prints[0][3];
        assert!(
            initial_depth > 0.5,
            "expected print depth, got {initial_depth}"
        );

        for _ in 0..90 {
            s.step(&snow, 0.4, 0.6, 1.0, 1.0 / 30.0);
        }
        assert!(s.prints[0][3] < initial_depth && s.prints[0][3] > 0.1);
    }
}
