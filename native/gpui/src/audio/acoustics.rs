//! 4-ray early-reflection room acoustics and zero-allocation stereo FDN reverb.
//!
//! Casts four ear-relative horizontal rays (left, right, front, back) against
//! architectural solids and room bounds on the simulation thread, producing
//! physically grounded early-reflection tap delays (8–45 ms), room decay,
//! absorption damping, and dream-layer cavernous resonance that shifts smoothly
//! with `time_scale`.
use super::{Game, heading, xz};
use dream_layers::Depth;
use glam::{Vec2, Vec3, vec2, vec3};

/// Speed of sound in air (m/s).
const SPEED_OF_SOUND: f32 = 343.0;
/// Maximum acoustic ray cast distance (m).
const MAX_RAY: f32 = 26.0;
/// Minimum wall height (m) considered an architectural acoustic reflector.
const MIN_REFLECTOR_TOP: f32 = 1.35;
/// Early reflection delay bounds (ms).
const MIN_TAP_MS: f32 = 8.0;
const MAX_TAP_MS: f32 = 45.0;

/// Base mutually-prime FDN line delays in seconds (before dream cavity stretch).
const FDN_SECONDS: [f32; 4] = [0.0297, 0.0371, 0.0433, 0.0539];
/// Maximum dream stretch multiplier for FDN read offsets.
const MAX_STRETCH: f32 = 1.36;

/// Room acoustic snapshot sent from `Listener::hear()` to `Mixer::update()`.
///
/// `Default` is completely dry (`wet == 0.0`) so isolated unit tests that
/// construct `Mix { ..Default::default() }` stay bit-exact and bypass reverb.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct RoomAcoustics {
    /// Early reflection tap delays in milliseconds: `[left, right, front, back]`.
    pub tap_ms: [f32; 4],
    /// Early reflection tap gains: `[left, right, front, back]`.
    pub tap_gain: [f32; 4],
    /// Overall wet reverb bus level (`0.0` = bypassed).
    pub wet: f32,
    /// FDN feedback decay factor (`0.0..=0.86`).
    pub decay: f32,
    /// High-frequency wall/air absorption (`0.0` = bright marble, `1.0` = warm damped wood/dream).
    pub damping: f32,
    /// Surreal cavernous dream factor (`0.0` in waking hotel, `0.35..=1.0` in dream layers).
    pub dream_depth: f32,
    /// Sky/exterior openness (`0.0` = enclosed interior, `1.0` = open outdoor air).
    pub openness: f32,
    /// Mean horizontal wall distance across the 4 rays (m).
    pub mean_distance: f32,
}

/// Ray-AABB slab intersection against the inner perimeter of a rectangular room.
fn bounds_distance(p: Vec2, dir: Vec2, bounds: [f32; 4]) -> f32 {
    let [x0, z0, x1, z1] = bounds;
    let mut best = MAX_RAY;
    if dir.x.abs() > 1e-5 {
        let edge = if dir.x > 0.0 { x1 } else { x0 };
        let t = (edge - p.x) / dir.x;
        if t > 0.05 {
            best = best.min(t);
        }
    }
    if dir.y.abs() > 1e-5 {
        let edge = if dir.y > 0.0 { z1 } else { z0 };
        let t = (edge - p.y) / dir.y;
        if t > 0.05 {
            best = best.min(t);
        }
    }
    best
}

/// Cast one horizontal acoustic ray against `g.nav.solids` and (when indoors) room bounds.
fn cast_ray(
    g: &Game,
    origin: Vec3,
    dir2: Vec2,
    bounds: Option<[f32; 4]>,
    outdoors: bool,
) -> (f32, bool) {
    let end = origin + vec3(dir2.x, 0.0, dir2.y) * MAX_RAY;
    let mut min_frac = 1.0_f32;
    let mut hit = false;
    for s in &g.nav.solids {
        // Skip low floor covers, tables, and chairs; reflect off walls, columns,
        // partitions, doors, and facades that reach ear height.
        if s.top() < MIN_REFLECTOR_TOP || s.bottom() > origin.y + 0.45 {
            continue;
        }
        if s.crosses(origin, origin) {
            continue;
        }
        if let Some(f) = s.hit_fraction(origin, end)
            && f > 0.01
            && f < min_frac
        {
            min_frac = f;
            hit = true;
        }
    }
    let mut dist = min_frac * MAX_RAY;
    if !outdoors && let Some(b) = bounds {
        let wall_d = bounds_distance(vec2(origin.x, origin.z), dir2, b);
        if wall_d < dist {
            dist = wall_d;
            hit = true;
        }
    }
    (dist.clamp(0.4, MAX_RAY), hit)
}

/// Sample the physical acoustic environment around `g.viewpoint()`.
pub(super) fn sense(g: &Game) -> RoomAcoustics {
    let eye = g.viewpoint();
    let origin = xz(eye.p, eye.eye);
    let fwd = heading(eye.yaw).normalize_or_zero();
    let fwd = if fwd.length_squared() < 0.5 {
        vec2(0.0, 1.0)
    } else {
        fwd
    };
    // Match `audio::source`: right ear is `(-heading(yaw)).perp()`.
    let right = (-fwd).perp();
    let dirs = [-right, right, fwd, -fwd];

    let in_uncovered = g.hotel.uncovered.is_some_and(|[x0, z0, x1, z1]| {
        eye.p.x >= x0 && eye.p.x <= x1 && eye.p.y >= z0 && eye.p.y <= z1
    });
    let dream_layer = if g.set.memory.is_some() {
        g.dives.depth().max(1)
    } else {
        g.set.depth as usize
    };
    let in_hotel_main = dream_layer == 0 && g.excursion.is_none();
    let outdoors = g.excursion.is_some() || (in_hotel_main && in_uncovered);

    let bounds = if outdoors {
        None
    } else {
        Some(g.hotel.bounds.unwrap_or([-24.0, -17.0, 24.0, 17.0]))
    };

    let mut dists = [MAX_RAY; 4];
    let mut hits = [false; 4];
    for i in 0..4 {
        let (d, h) = cast_ray(g, origin, dirs[i], bounds, outdoors);
        dists[i] = d;
        hits[i] = h;
    }

    let mean_distance = (dists[0] + dists[1] + dists[2] + dists[3]) * 0.25;
    let hit_ratio = hits.iter().filter(|&&h| h).count() as f32 * 0.25;

    // Classify architectural space profile.
    let (base_wet, base_decay, base_damping, openness, dream_depth): (f32, f32, f32, f32, f32) =
        if dream_layer > 0 {
            // Deep personal dreams (Platform, Archive, Memory): surreal cavernous resonance
            // that elongates and darkens smoothly as `time_scale` dilates.
            let depth_norm = (dream_layer as f32 / 3.0).clamp(0.35, 1.0);
            let slow = (1.0 - g.mood.time_scale.clamp(0.08, 1.5) as f32).clamp(-0.25, 0.92);
            let is_open_memory = g
                .set
                .memory
                .is_some_and(|w| matches!(w.hall, crate::memory::Hall::Orchard))
                || g.excursion.is_some();
            if is_open_memory {
                let wet = (0.24 + 0.12 * depth_norm + 0.08 * slow.max(0.0)).clamp(0.18, 0.44);
                let decay = (0.48 + 0.16 * depth_norm + 0.12 * slow).clamp(0.36, 0.78);
                let damping = (0.42 + 0.26 * slow.max(0.0)).clamp(0.25, 0.80);
                (wet, decay, damping, 0.65, depth_norm)
            } else {
                let space_factor = (mean_distance / 12.0).clamp(0.4, 1.25);
                let extra_vault = match g.set.depth {
                    Depth::Memory => 0.10,
                    Depth::Archive => 0.06,
                    Depth::Platform => 0.04,
                    Depth::Hotel => 0.0,
                };
                let wet = (0.36 + 0.12 * depth_norm + extra_vault * 0.4 + 0.08 * slow.max(0.0))
                    .clamp(0.28, 0.54);
                let decay = (0.64 + 0.10 * depth_norm + 0.08 * space_factor + 0.11 * slow)
                    .clamp(0.50, 0.85);
                let damping = (0.36 + 0.14 * depth_norm + 0.30 * slow.max(0.0)).clamp(0.24, 0.84);
                (wet, decay, damping, 0.12, depth_norm)
            }
        } else if g.excursion.is_some() {
            // Open outdoor riverfront / landscape: minimal wall slapback, subtle far-wall echo.
            let nearby_reflect = hit_ratio * (1.0 - (mean_distance / MAX_RAY).clamp(0.0, 1.0));
            let wet = 0.075 + 0.055 * nearby_reflect;
            let decay = 0.15 + 0.09 * nearby_reflect;
            let damping = 0.58;
            (wet, decay, damping, 0.96, 0.0)
        } else if in_uncovered {
            // Open garden terrace: open sky above, hotel facade behind.
            let facade_bounce = hit_ratio * 0.5;
            let wet = 0.11 + 0.06 * facade_bounce;
            let decay = 0.21 + 0.08 * facade_bounce;
            let damping = 0.50;
            (wet, decay, damping, 0.85, 0.0)
        } else if eye.p.x.abs() < 10.0 && eye.p.y > -8.05 && eye.p.y < 9.0 {
            // Grand marble ballroom: 7.8m vaulted ceiling, marble floor, columns, tall clerestory.
            let space = (mean_distance / 9.5).clamp(0.65, 1.25);
            let velvet_floor = g.mood.environment.mezzanine;
            let wet = (0.34 * space).clamp(0.26, 0.44);
            let decay = (0.58 + 0.08 * (space - 0.8)).clamp(0.50, 0.69);
            let damping = if velvet_floor { 0.44 } else { 0.28 };
            (wet, decay, damping, 0.10, 0.0)
        } else if eye.p.y >= 9.0 {
            // Enclosed concrete/stone garage bay: brisk bright slapback, moderate decay.
            let space = (mean_distance / 8.0).clamp(0.5, 1.15);
            let wet = (0.27 * space).clamp(0.20, 0.34);
            let decay = (0.45 + 0.07 * (space - 0.7)).clamp(0.38, 0.56);
            let damping = 0.26;
            (wet, decay, damping, 0.08, 0.0)
        } else {
            // Narrow suites corridor or kitchen wing: 5.3m timber ceiling, tight woody early reflections,
            // drier decay than the ballroom.
            let tightness = (mean_distance / 6.5).clamp(0.45, 1.05);
            let wet = (0.20 + 0.07 * tightness).clamp(0.16, 0.28);
            let decay = (0.30 + 0.11 * tightness).clamp(0.26, 0.43);
            let damping = 0.58;
            (wet, decay, damping, 0.05, 0.0)
        };

    // Convert 4 ray distances into physically grounded early-reflection tap delays (8..=45 ms)
    // and distance-attenuated tap gains.
    let mut tap_ms = [MIN_TAP_MS; 4];
    let mut tap_gain = [0.0_f32; 4];
    let reflectivity = (1.0 - 0.55 * openness).clamp(0.22, 1.0);
    for i in 0..4 {
        let round_trip_ms = (2.0 * dists[i] / SPEED_OF_SOUND) * 1000.0;
        tap_ms[i] = if !hits[i] && outdoors {
            // Subtle distant exterior bounce (far hillside / facade across water).
            (38.0 + i as f32 * 2.1).clamp(MIN_TAP_MS, MAX_TAP_MS)
        } else {
            round_trip_ms.clamp(MIN_TAP_MS, MAX_TAP_MS)
        };
        let dist_atten = 1.0 / (1.0 + dists[i] * 0.11);
        tap_gain[i] = if !hits[i] && outdoors {
            0.05
        } else {
            (dist_atten * reflectivity * if hits[i] { 0.85 } else { 0.35 }).clamp(0.04, 0.82)
        };
    }

    RoomAcoustics {
        tap_ms,
        tap_gain,
        wet: base_wet,
        decay: base_decay,
        damping: base_damping,
        dream_depth,
        openness,
        mean_distance,
    }
}

#[inline]
fn flush_denormal(x: f32) -> f32 {
    if x.abs() < 1e-18 { 0.0 } else { x }
}

/// Read from a circular buffer at a fractional sample delay using linear interpolation.
#[inline]
fn read_frac(buf: &[f32], write_pos: usize, delay_samples: f32) -> f32 {
    let len = buf.len();
    let max_d = (len - 2) as f32;
    let d = delay_samples.clamp(1.0, max_d);
    let d_int = d as usize;
    let frac = d - d_int as f32;
    let i0 = (write_pos + len - d_int) % len;
    let i1 = if i0 == 0 { len - 1 } else { i0 - 1 };
    buf[i0] + (buf[i1] - buf[i0]) * frac
}

/// Zero-allocation stereo 4-tap early-reflection + 4-line Hadamard FDN reverb.
pub(super) struct AcousticsBus {
    sample_rate: f32,
    er_l: Box<[f32]>,
    er_r: Box<[f32]>,
    er_pos: usize,
    er_lp: Vec2,
    fdn: [Box<[f32]>; 4],
    fdn_base: [f32; 4],
    fdn_pos: [usize; 4],
    fdn_lp: [f32; 4],
    dc_in: Vec2,
    dc_out: Vec2,
    target: RoomAcoustics,
    cur_tap_ms: [f32; 4],
    cur_tap_gain: [f32; 4],
    cur_wet: f32,
    cur_decay: f32,
    cur_damping: f32,
    cur_stretch: f32,
}

impl AcousticsBus {
    pub(super) fn new(sample_rate: u32) -> Self {
        let sr = sample_rate.max(8_000) as f32;
        let er_len = ((sr * 0.064).ceil() as usize).max(128);
        let fdn_base = FDN_SECONDS.map(|s| (s * sr).max(32.0));
        let fdn = fdn_base.map(|base| {
            let len = ((base * MAX_STRETCH).ceil() as usize + 16).max(64);
            vec![0.0_f32; len].into_boxed_slice()
        });
        Self {
            sample_rate: sr,
            er_l: vec![0.0_f32; er_len].into_boxed_slice(),
            er_r: vec![0.0_f32; er_len].into_boxed_slice(),
            er_pos: 0,
            er_lp: Vec2::ZERO,
            fdn,
            fdn_base,
            fdn_pos: [0; 4],
            fdn_lp: [0.0; 4],
            dc_in: Vec2::ZERO,
            dc_out: Vec2::ZERO,
            target: RoomAcoustics::default(),
            cur_tap_ms: [16.0, 18.0, 22.0, 26.0],
            cur_tap_gain: [0.0; 4],
            cur_wet: 0.0,
            cur_decay: 0.0,
            cur_damping: 0.4,
            cur_stretch: 1.0,
        }
    }

    pub(super) fn update(&mut self, acoustics: RoomAcoustics) {
        self.target = acoustics;
    }

    /// Immediately clear all delay lines and filter state (pause / resume / layer cut).
    pub(super) fn reset(&mut self) {
        self.er_l.fill(0.0);
        self.er_r.fill(0.0);
        self.er_pos = 0;
        self.er_lp = Vec2::ZERO;
        for line in &mut self.fdn {
            line.fill(0.0);
        }
        self.fdn_pos = [0; 4];
        self.fdn_lp = [0.0; 4];
        self.dc_in = Vec2::ZERO;
        self.dc_out = Vec2::ZERO;
        self.cur_wet = 0.0;
    }

    /// Process one stereo foley frame and return the wet early-reflection + FDN tail.
    /// Completely zero-allocation and bounded-input bounded-output stable.
    pub(super) fn process(&mut self, input: Vec2, fade: f32, time_scale: f64) -> Vec2 {
        let smooth = (fade * 0.0012).clamp(0.0001, 0.25);
        self.cur_wet += (self.target.wet - self.cur_wet) * smooth;
        if self.target.wet <= 1e-5 && self.cur_wet <= 1e-5 {
            self.cur_wet = 0.0;
            return Vec2::ZERO;
        }
        self.cur_decay += (self.target.decay - self.cur_decay) * smooth;
        self.cur_damping += (self.target.damping - self.cur_damping) * smooth;
        for i in 0..4 {
            self.cur_tap_ms[i] += (self.target.tap_ms[i] - self.cur_tap_ms[i]) * smooth;
            self.cur_tap_gain[i] += (self.target.tap_gain[i] - self.cur_tap_gain[i]) * smooth;
        }

        // In deep dreams, slow `time_scale` stretches the virtual cavity smoothly.
        let slow = (1.0 - time_scale.clamp(0.12, 1.5) as f32).clamp(-0.2, 0.88);
        let target_stretch = (1.0 + self.target.dream_depth * 0.34 * slow).clamp(0.92, MAX_STRETCH);
        self.cur_stretch += (target_stretch - self.cur_stretch) * (smooth * 0.5);

        // 1. Write dry foley into stereo early-reflection ring buffer.
        let er_len = self.er_l.len();
        self.er_l[self.er_pos] = flush_denormal(input.x);
        self.er_r[self.er_pos] = flush_denormal(input.y);

        // 2. Read 4 directional early-reflection taps (left, right, front, back).
        let ms_to_samples = self.sample_rate * 0.001;
        let t_l = read_frac(&self.er_l, self.er_pos, self.cur_tap_ms[0] * ms_to_samples)
            * self.cur_tap_gain[0];
        let t_r = read_frac(&self.er_r, self.er_pos, self.cur_tap_ms[1] * ms_to_samples)
            * self.cur_tap_gain[1];
        let t_f_l = read_frac(&self.er_l, self.er_pos, self.cur_tap_ms[2] * ms_to_samples);
        let t_f_r = read_frac(&self.er_r, self.er_pos, self.cur_tap_ms[2] * ms_to_samples);
        let t_f = 0.5 * (t_f_l + t_f_r) * self.cur_tap_gain[2];
        let t_b_l = read_frac(&self.er_l, self.er_pos, self.cur_tap_ms[3] * ms_to_samples);
        let t_b_r = read_frac(&self.er_r, self.er_pos, self.cur_tap_ms[3] * ms_to_samples);
        let t_b = 0.5 * (t_b_l + t_b_r) * self.cur_tap_gain[3];

        self.er_pos = (self.er_pos + 1) % er_len;

        // Stereo spatialization of the 4 wall reflections.
        let er_raw = vec2(
            0.82 * t_l + 0.22 * t_r + 0.54 * t_f + 0.46 * t_b,
            0.22 * t_l + 0.82 * t_r + 0.54 * t_f - 0.40 * t_b,
        ) * 0.52;

        // Wall absorption low-pass filter on early reflections.
        let er_cut = 7600.0 * (1.0 - self.cur_damping) + 1850.0 * self.cur_damping;
        let er_alpha =
            (1.0 - (-std::f32::consts::TAU * er_cut / self.sample_rate).exp()).clamp(0.05, 0.98);
        self.er_lp += (er_raw - self.er_lp) * er_alpha;
        let er = vec2(flush_denormal(self.er_lp.x), flush_denormal(self.er_lp.y));

        // 3. 4-line orthogonal Hadamard Feedback Delay Network for late diffuse tail.
        let mut y = [0.0_f32; 4];
        for i in 0..4 {
            let delay = self.fdn_base[i] * self.cur_stretch;
            y[i] = read_frac(&self.fdn[i], self.fdn_pos[i], delay);
        }

        let h = [
            0.5 * (y[0] + y[1] + y[2] + y[3]),
            0.5 * (y[0] - y[1] + y[2] - y[3]),
            0.5 * (y[0] + y[1] - y[2] - y[3]),
            0.5 * (y[0] - y[1] - y[2] + y[3]),
        ];

        // One-pole HF damping inside each FDN feedback branch (bright marble vs. warm wood/dream).
        let fdn_cut = 6200.0 * (1.0 - self.cur_damping) + 1150.0 * self.cur_damping;
        let fdn_alpha =
            (1.0 - (-std::f32::consts::TAU * fdn_cut / self.sample_rate).exp()).clamp(0.04, 0.95);
        let feedback = self.cur_decay.clamp(0.0, 0.86);

        let inject = [
            0.48 * input.x + 0.34 * er.x,
            0.48 * input.y + 0.34 * er.y,
            0.34 * (input.x - input.y) + 0.28 * er.x,
            0.34 * (input.x + input.y) + 0.28 * er.y,
        ];

        for i in 0..4 {
            self.fdn_lp[i] += (h[i] - self.fdn_lp[i]) * fdn_alpha;
            let next = flush_denormal(inject[i] + self.fdn_lp[i] * feedback);
            let pos = self.fdn_pos[i];
            self.fdn[i][pos] = next;
            self.fdn_pos[i] = (pos + 1) % self.fdn[i].len();
        }

        let late = vec2(
            0.52 * y[0] - 0.38 * y[2] + 0.30 * y[1] + 0.24 * y[3],
            0.52 * y[1] - 0.38 * y[3] + 0.30 * y[0] - 0.24 * y[2],
        ) * 0.42;

        // Combine early reflections + diffuse late tail and remove subsonic DC drift.
        let combined = (er * 0.65 + late * 0.72) * self.cur_wet;
        let dc_r = 1.0 - (110.0 / self.sample_rate).clamp(0.0005, 0.02);
        let out = combined - self.dc_in + self.dc_out * dc_r;
        self.dc_in = combined;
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
    use super::super::{Listener, Mix, Mixer, STEPS};
    use super::*;

    fn impulse_rt_energy(acoustics: RoomAcoustics) -> (f32, f32, f32) {
        let hz = 48_000;
        let mut bus = AcousticsBus::new(hz);
        bus.update(acoustics);
        // Settle smoothed parameters quickly.
        for _ in 0..8000 {
            let _ = bus.process(Vec2::ZERO, 0.5, 1.0);
        }
        let mut early_energy = 0.0_f32;
        let mut late_energy = 0.0_f32;
        let mut peak = 0.0_f32;
        for i in 0..24_000 {
            let dry = if i < 24 {
                Vec2::splat(0.65 * (1.0 - i as f32 / 24.0))
            } else {
                Vec2::ZERO
            };
            let wet = bus.process(dry, 0.5, 1.0);
            assert!(wet.is_finite(), "non-finite reverb sample at {i}");
            peak = peak.max(wet.abs().max_element());
            let e = wet.length_squared();
            if (320..2400).contains(&i) {
                early_energy += e;
            } else if i >= 4800 {
                late_energy += e;
            }
        }
        (early_energy, late_energy, peak)
    }

    #[test]
    fn ballroom_corridor_and_outdoors_have_distinct_acoustic_profiles() {
        let mut g = Game::new(1737324).unwrap();
        g.start();

        // 1. Grand marble ballroom center.
        g.camera.p = vec2(0.0, 0.5);
        g.camera.yaw = 0.0;
        let ballroom = sense(&g);

        // 2. Narrow suites corridor (east wing).
        g.camera.p = vec2(17.0, 0.0);
        let corridor = sense(&g);

        // 3. Open garden terrace (uncovered outdoor deck).
        g.camera.p = vec2(0.0, -13.0);
        let terrace = sense(&g);

        // 4. Open outdoor excursion (riverfront/landscape).
        g.rule(
            "landscape({water:0,forest:0.4,town:0.2,rocks:0});roam(0,-45)",
            0,
        )
        .unwrap();
        let outdoors = sense(&g);

        // Verify tap delays stay within physical 8..=45 ms bounds everywhere.
        for profile in [ballroom, corridor, terrace, outdoors] {
            for ms in profile.tap_ms {
                assert!(
                    (MIN_TAP_MS..=MAX_TAP_MS).contains(&ms),
                    "tap delay out of range: {ms} ms"
                );
            }
        }

        // Ballroom has richer tail, lower damping (brighter marble), and more decay than corridor & outdoors.
        assert!(
            ballroom.decay > corridor.decay + 0.08,
            "ballroom decay {} should exceed corridor {}",
            ballroom.decay,
            corridor.decay
        );
        assert!(
            ballroom.damping < corridor.damping - 0.1,
            "marble ballroom damping {} should be brighter than wood corridor {}",
            ballroom.damping,
            corridor.damping
        );
        assert!(
            corridor.decay > outdoors.decay + 0.08,
            "corridor decay {} should exceed open outdoors {}",
            corridor.decay,
            outdoors.decay
        );
        assert!(
            ballroom.wet > outdoors.wet * 2.0,
            "ballroom wet {} should be much wetter than outdoors {}",
            ballroom.wet,
            outdoors.wet
        );
        assert!(terrace.openness > 0.7 && outdoors.openness > 0.9 && ballroom.openness < 0.2);
        assert!(
            outdoors.mean_distance > corridor.mean_distance,
            "outdoors mean distance {} should exceed corridor {}",
            outdoors.mean_distance,
            corridor.mean_distance
        );

        // Verify actual rendered impulse responses diverge measurably.
        let (b_early, b_late, b_peak) = impulse_rt_energy(ballroom);
        let (c_early, c_late, c_peak) = impulse_rt_energy(corridor);
        let (o_early, o_late, o_peak) = impulse_rt_energy(outdoors);
        assert!(
            b_late > c_late * 2.0 && c_late > o_late * 2.0,
            "expected distinct late reverb tails: ballroom={b_late}, corridor={c_late}, outdoors={o_late}"
        );
        assert!(
            b_early > o_early * 3.0 && c_early > o_early * 2.0,
            "expected distinct early reflections: ballroom={b_early}, corridor={c_early}, outdoors={o_early}"
        );
        assert!(b_peak < 1.0 && c_peak < 1.0 && o_peak < 1.0);
    }

    #[test]
    fn deep_dream_resonance_shifts_with_time_scale() {
        let mut g = Game::new(1737324).unwrap();
        g.enable_frame();
        g.start();
        g.camera.p = g.people[0].pos + Vec2::Y * 1.7;
        g.enter_dream().unwrap();

        g.mood.time_scale = 1.0;
        let normal_dream = sense(&g);
        g.mood.time_scale = 0.25;
        let slow_dream = sense(&g);

        assert!(normal_dream.dream_depth > 0.3);
        assert!(
            slow_dream.decay > normal_dream.decay,
            "slow dream decay {} should elongate vs normal {}",
            slow_dream.decay,
            normal_dream.decay
        );
        assert!(
            slow_dream.damping > normal_dream.damping,
            "slow dream damping {} should warm vs normal {}",
            slow_dream.damping,
            normal_dream.damping
        );
    }

    #[test]
    fn fdn_reverb_never_clips_or_nans_under_dense_foley() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        let mut ear = Listener::default();
        let mut mixer = Mixer::new(48_000);
        mixer.master = 1.0;
        let mut buf = [0.0_f32; 1600];
        let mut peak = 0.0_f32;
        for step in 0..40 {
            let mut mix = ear.hear(&g);
            mix.emit(STEPS[step % 4], Vec2::splat(0.55), 1.0);
            mixer.update(mix);
            mixer.render(&mut buf, 2, true);
            for &x in &buf {
                assert!(x.is_finite(), "non-finite audio output");
                peak = peak.max(x.abs());
            }
        }
        assert!(peak > 0.05 && peak <= 1.0, "unexpected peak {peak}");

        // Mix::default() keeps reverb bypassed cleanly.
        let mut dry_mixer = Mixer::new(48_000);
        dry_mixer.master = 1.0;
        dry_mixer.update(Mix::default());
        dry_mixer.render(&mut buf, 2, true);
        assert!(buf.iter().all(|&x| x == 0.0));
    }
}
