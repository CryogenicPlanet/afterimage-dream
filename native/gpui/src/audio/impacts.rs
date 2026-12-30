//! Material-driven diegetic impact transients for custom loose Jolt bodies.
//! All clips are procedurally baked once into immutable PCM on the game thread;
//! the output thread only mixes plain Voice values without locks or allocations.
use super::{CLATTER, Clip, Game, Mix, shot::band, spatial, tools::noise};
use crate::{
    dynamics::loose::AcousticMaterial,
    geometry::hash,
    native::CONTACT_KIND_LOOSE,
};
use glam::Vec2;
use std::{f32::consts::TAU, sync::LazyLock};

const PAIR_SLOTS: usize = 32;
const BODY_SLOTS: usize = 24;
const MAX_EMIT_PER_TICK: usize = 4;
const PAIR_COOLDOWN: f32 = 0.095;
const PERSISTED_PAIR_COOLDOWN: f32 = 0.145;
const BODY_COOLDOWN: f32 = 0.045;
const SERVICE_CLATTER_COOLDOWN: f32 = 0.14;
const SERVICE_SHATTER_COOLDOWN: f32 = 0.10;
const MIN_AUDIBLE_GAIN: f32 = 0.008;

// Delay transient onset past Voice::sample's 62-sample (~2.58 ms) fade-in.
const ONSET: f32 = 0.0028;

fn mode(s: f32, hz: f32, decay: f32) -> f32 {
    (TAU * hz * s).sin() * (-decay * s).exp()
}

fn bake_glass(seed: u32, pitch: f32) -> Vec<u8> {
    let mut tick = band(2700., 9400.);
    noise(seed, 0.34, |t, hi, lo| {
        let s = t - ONSET;
        if s <= 0. {
            return 0.;
        }
        let attack = tick(hi + 0.35 * lo) * 2.2 * (-s * 340.).exp();
        let f0 = 2860. * pitch;
        let ring = 0.56 * mode(s, f0, 12.5)
            + 0.44 * mode(s, f0 * 1.012, 13.8)
            + 0.38 * mode(s, f0 * 1.577, 17.5)
            + 0.25 * mode(s, f0 * 2.216, 24.0)
            + 0.14 * mode(s, f0 * 2.842, 34.0);
        attack + ring
    })
}

fn bake_wood(seed: u32, pitch: f32) -> Vec<u8> {
    let mut knock = band(160., 2100.);
    let mut crack = band(900., 3600.);
    noise(seed, 0.16, |t, hi, lo| {
        let s = t - ONSET;
        if s <= 0. {
            return 0.;
        }
        let f0 = 390. * pitch;
        let body = 0.92 * mode(s, f0, 48.)
            + 0.64 * mode(s, f0 * 1.82, 64.)
            + 0.36 * mode(s, f0 * 3.03, 86.)
            + 0.18 * mode(s, f0 * 4.84, 118.);
        let transient = knock(hi + lo) * 2.6 * (-s * 165.).exp()
            + crack(hi) * 0.9 * (-s * 280.).exp();
        body + transient
    })
}

fn bake_ceramic(seed: u32, pitch: f32) -> Vec<u8> {
    let mut snap = band(980., 6800.);
    noise(seed, 0.21, |t, hi, lo| {
        let s = t - ONSET;
        if s <= 0. {
            return 0.;
        }
        let f0 = 1460. * pitch;
        let attack = snap(hi + 0.55 * lo) * 2.4 * (-s * 265.).exp();
        let ring = 0.62 * mode(s, f0, 29.)
            + 0.48 * mode(s, f0 * 1.651, 36.)
            + 0.32 * mode(s, f0 * 2.522, 48.)
            + 0.19 * mode(s, f0 * 3.645, 64.);
        attack + ring
    })
}

fn bake_metal(seed: u32, pitch: f32) -> Vec<u8> {
    let mut clank = band(650., 8600.);
    noise(seed, 0.38, |t, hi, lo| {
        let s = t - ONSET;
        if s <= 0. {
            return 0.;
        }
        let f0 = 1140. * pitch;
        let attack = clank(hi + 0.65 * lo) * 2.1 * (-s * 225.).exp();
        let ring = 0.46 * mode(s, f0, 10.5)
            + 0.44 * mode(s, f0 * 1.601, 12.0)
            + 0.38 * mode(s, f0 * 2.553, 14.5)
            + 0.30 * mode(s, f0 * 3.921, 18.5)
            + 0.22 * mode(s, f0 * 5.535, 23.0)
            + 0.14 * mode(s, f0 * 7.002, 29.0);
        attack + ring
    })
}

fn bake_shatter(seed: u32) -> Vec<u8> {
    let mut snap = band(3200., 10400.);
    let mut tinkles = band(4200., 11200.);
    noise(seed, 0.46, |t, hi, lo| {
        let s = t - ONSET;
        if s <= 0. {
            return 0.;
        }
        let crack = snap(hi + 0.3 * lo) * 2.8 * (-s * 240.).exp();
        let ring = 0.46 * mode(s, 3620., 18.)
            + 0.38 * mode(s, 4910., 22.)
            + 0.32 * mode(s, 6340., 27.)
            + 0.24 * mode(s, 7890., 34.);
        let burst1 = (-((s - 0.045) / 0.018).powi(2)).exp();
        let burst2 = (-((s - 0.115) / 0.028).powi(2)).exp();
        let burst3 = (-((s - 0.205) / 0.042).powi(2)).exp();
        let shards = tinkles(hi) * (1.5 * (-s * 12.).exp() + 1.2 * burst1 + 0.9 * burst2 + 0.6 * burst3)
            + if s >= 0.042 { 0.30 * mode(s - 0.042, 5420., 32.) } else { 0. }
            + if s >= 0.108 { 0.24 * mode(s - 0.108, 6780., 36.) } else { 0. }
            + if s >= 0.190 { 0.18 * mode(s - 0.190, 4860., 28.) } else { 0. };
        crack + ring + shards * 0.65
    })
}

static SHATTER: LazyLock<Vec<u8>> = LazyLock::new(|| bake_shatter(0x54a7_7e71));

static GLASS: [LazyLock<Vec<u8>>; 2] = [
    LazyLock::new(|| bake_glass(0x61a5_1001, 1.0)),
    LazyLock::new(|| bake_glass(0x61a5_2002, 1.09)),
];
static WOOD: [LazyLock<Vec<u8>>; 2] = [
    LazyLock::new(|| bake_wood(0x00d0_1001, 1.0)),
    LazyLock::new(|| bake_wood(0x00d0_2002, 1.10)),
];
static CERAMIC: [LazyLock<Vec<u8>>; 2] = [
    LazyLock::new(|| bake_ceramic(0xce7a_1001, 1.0)),
    LazyLock::new(|| bake_ceramic(0xce7a_2002, 1.10)),
];
static METAL: [LazyLock<Vec<u8>>; 2] = [
    LazyLock::new(|| bake_metal(0x3e7a_1001, 1.0)),
    LazyLock::new(|| bake_metal(0x3e7a_2002, 1.12)),
];

pub(super) fn clip_for(material: AcousticMaterial, variant: usize) -> Clip {
    let idx = variant & 1;
    match material {
        AcousticMaterial::Glass => &GLASS[idx],
        AcousticMaterial::Wood => &WOOD[idx],
        AcousticMaterial::Ceramic => &CERAMIC[idx],
        AcousticMaterial::Metal => &METAL[idx],
    }
}

fn material_tuning(material: AcousticMaterial) -> (f32, f32) {
    match material {
        AcousticMaterial::Glass => (0.26, 6.5),
        AcousticMaterial::Wood => (0.27, 5.5),
        AcousticMaterial::Ceramic => (0.25, 6.0),
        AcousticMaterial::Metal => (0.28, 7.0),
    }
}

#[derive(Clone, Copy, Default)]
struct PairStamp {
    handle_a: i32,
    handle_b: i32,
    kind_b: u8,
    used: bool,
    time: f32,
    speed: f32,
}

#[derive(Clone, Copy, Default)]
struct BodyStamp {
    handle: i32,
    used: bool,
    time: f32,
    speed: f32,
}

#[derive(Clone, Copy)]
pub(super) struct Impacts {
    serial: u64,
    service_serial: u64,
    service_clatter_at: f32,
    service_shatter_at: f32,
    ready: bool,
    pairs: [PairStamp; PAIR_SLOTS],
    pair_next: usize,
    bodies: [BodyStamp; BODY_SLOTS],
    body_next: usize,
}

impl Default for Impacts {
    fn default() -> Self {
        Self {
            serial: 0,
            service_serial: 0,
            service_clatter_at: -1.,
            service_shatter_at: -1.,
            ready: false,
            pairs: [PairStamp::default(); PAIR_SLOTS],
            pair_next: 0,
            bodies: [BodyStamp::default(); BODY_SLOTS],
            body_next: 0,
        }
    }
}

#[derive(Clone, Copy)]
struct Picked {
    clip: Clip,
    gain: Vec2,
    speed: f64,
    strength: f32,
    handle_a: i32,
    handle_b: i32,
    kind_b: u8,
    time: f32,
    normal_speed: f32,
}

impl Impacts {
    pub(super) fn reset(&mut self) {
        self.ready = false;
    }

    fn clear_stamps(&mut self, serial: u64, service_serial: u64) {
        self.serial = serial;
        self.service_serial = service_serial;
        self.service_clatter_at = -1.;
        self.service_shatter_at = -1.;
        self.ready = true;
        self.pairs = [PairStamp::default(); PAIR_SLOTS];
        self.pair_next = 0;
        self.bodies = [BodyStamp::default(); BODY_SLOTS];
        self.body_next = 0;
    }

    fn pair_blocked(&self, a: i32, b: i32, kind_b: u8, time: f32, speed: f32, cooldown: f32) -> bool {
        self.pairs.iter().any(|p| {
            p.used
                && p.handle_a == a
                && p.handle_b == b
                && p.kind_b == kind_b
                && time >= p.time
                && time - p.time < cooldown
                && speed <= p.speed * 1.85
        })
    }

    fn stamp_pair(&mut self, a: i32, b: i32, kind_b: u8, time: f32, speed: f32) {
        if let Some(slot) = self
            .pairs
            .iter_mut()
            .find(|p| p.used && p.handle_a == a && p.handle_b == b && p.kind_b == kind_b)
        {
            slot.time = time;
            slot.speed = speed;
            return;
        }
        self.pairs[self.pair_next] = PairStamp {
            handle_a: a,
            handle_b: b,
            kind_b,
            used: true,
            time,
            speed,
        };
        self.pair_next = (self.pair_next + 1) % PAIR_SLOTS;
    }

    fn body_blocked(&self, handle: i32, time: f32, speed: f32) -> bool {
        self.bodies.iter().any(|b| {
            b.used
                && b.handle == handle
                && time >= b.time
                && time - b.time < BODY_COOLDOWN
                && speed <= b.speed * 1.35
        })
    }

    fn stamp_body(&mut self, handle: i32, time: f32, speed: f32) {
        if let Some(slot) = self
            .bodies
            .iter_mut()
            .find(|b| b.used && b.handle == handle)
        {
            slot.time = time;
            slot.speed = speed;
            return;
        }
        self.bodies[self.body_next] = BodyStamp {
            handle,
            used: true,
            time,
            speed,
        };
        self.body_next = (self.body_next + 1) % BODY_SLOTS;
    }

    pub(super) fn hear(&mut self, g: &Game, mix: &mut Mix, entering: bool) {
        let current = g.world.impact_serial();
        let service_current = g.world.service_contact_serial();
        if entering || !self.ready {
            self.clear_stamps(current, service_current);
            return;
        }
        self.hear_loose(g, mix, current);
        self.hear_service(g, mix, service_current);
    }

    fn hear_loose(&mut self, g: &Game, mix: &mut Mix, current: u64) {
        if current == self.serial {
            return;
        }
        if current.wrapping_sub(self.serial) > u64::MAX / 2 {
            self.clear_stamps(current, g.world.service_contact_serial());
            return;
        }
        let cursor = self.serial;
        self.serial = current;

        let mut picked: [Option<Picked>; MAX_EMIT_PER_TICK] = [None; MAX_EMIT_PER_TICK];
        let mut count = 0_usize;

        for impact in g.world.impacts_since(cursor) {
            if !impact.pos.is_finite()
                || !impact.normal_speed.is_finite()
                || !impact.impulse.is_finite()
                || !impact.effective_mass.is_finite()
                || impact.effective_mass <= 0.
            {
                continue;
            }
            let pair_cd = if impact.persisted {
                PERSISTED_PAIR_COOLDOWN
            } else {
                PAIR_COOLDOWN
            };
            if self.pair_blocked(
                impact.handle_a,
                impact.handle_b,
                impact.kind_b,
                impact.time,
                impact.normal_speed,
                pair_cd,
            ) {
                continue;
            }
            if self.body_blocked(impact.handle_a, impact.time, impact.normal_speed) {
                continue;
            }
            if impact.kind_b == CONTACT_KIND_LOOSE
                && self.body_blocked(impact.handle_b, impact.time, impact.normal_speed)
            {
                continue;
            }

            let min_speed = if impact.persisted { 0.65 } else { 0.28 };
            let vel_norm = ((impact.normal_speed - min_speed) / (5.5 - min_speed)).clamp(0., 1.);
            let vel_curve = vel_norm.powf(0.68);
            let mass_gain = (impact.effective_mass / 0.5).powf(0.22).clamp(0.65, 1.45);
            let expected_impulse = (impact.effective_mass * impact.normal_speed).max(0.01);
            let impulse_ratio = (impact.impulse / expected_impulse).clamp(0.35, 1.25);
            let (base_level, reach) = material_tuning(impact.material);
            let damp_gain = if impact.damped { 0.72 } else { 1.0 };
            let level = (base_level
                * (0.22 + 0.78 * vel_curve)
                * mass_gain
                * impulse_ratio.sqrt()
                * damp_gain)
                .clamp(0.025, 0.44);
            let gain = spatial(g, impact.pos, level, reach);
            let strength = gain.length_squared();
            if gain.max_element() < MIN_AUDIBLE_GAIN || !strength.is_finite() {
                continue;
            }

            let mass_pitch = (0.45 / impact.effective_mass.clamp(0.05, 18.0))
                .powf(0.14)
                .clamp(0.68, 1.32);
            let vel_pitch = 0.96 + 0.08 * vel_norm;
            let damp_pitch = if impact.damped { 0.88 } else { 1.0 };
            let jitter = 0.96 + 0.08 * hash(impact.serial as usize);
            let speed = (mass_pitch * vel_pitch * damp_pitch * jitter).clamp(0.58, 1.48) as f64;
            let clip = clip_for(impact.material, impact.serial as usize);
            let cand = Picked {
                clip,
                gain,
                speed,
                strength,
                handle_a: impact.handle_a,
                handle_b: impact.handle_b,
                kind_b: impact.kind_b,
                time: impact.time,
                normal_speed: impact.normal_speed,
            };

            let conflicts = |p: &Picked| {
                let same_pair = p.handle_a == cand.handle_a
                    && p.handle_b == cand.handle_b
                    && p.kind_b == cand.kind_b;
                if same_pair && (cand.time - p.time).abs() < pair_cd {
                    return true;
                }
                let shared_body = p.handle_a == cand.handle_a
                    || (p.kind_b == CONTACT_KIND_LOOSE && p.handle_b == cand.handle_a)
                    || (cand.kind_b == CONTACT_KIND_LOOSE
                        && (p.handle_a == cand.handle_b
                            || (p.kind_b == CONTACT_KIND_LOOSE && p.handle_b == cand.handle_b)));
                shared_body && (cand.time - p.time).abs() < BODY_COOLDOWN
            };
            let mut blocked_in_batch = false;
            let mut has_conflict = false;
            for entry in picked[..count].iter().flatten() {
                if conflicts(entry) {
                    has_conflict = true;
                    if entry.strength >= cand.strength {
                        blocked_in_batch = true;
                        break;
                    }
                }
            }
            if blocked_in_batch {
                continue;
            }
            if has_conflict {
                let mut write = 0;
                for read in 0..count {
                    if let Some(entry) = picked[read]
                        && !conflicts(&entry)
                    {
                        picked[write] = Some(entry);
                        write += 1;
                    }
                }
                for slot in &mut picked[write..count] {
                    *slot = None;
                }
                count = write;
                picked[count] = Some(cand);
                count += 1;
            } else if count < MAX_EMIT_PER_TICK {
                picked[count] = Some(cand);
                count += 1;
            } else if let Some(slot) = picked[..count]
                .iter_mut()
                .min_by(|a, b| a.unwrap().strength.total_cmp(&b.unwrap().strength))
                && cand.strength > slot.unwrap().strength
            {
                *slot = Some(cand);
            }
        }

        for entry in picked[..count].iter().flatten() {
            self.stamp_pair(
                entry.handle_a,
                entry.handle_b,
                entry.kind_b,
                entry.time,
                entry.normal_speed,
            );
            self.stamp_body(entry.handle_a, entry.time, entry.normal_speed);
            if entry.kind_b == CONTACT_KIND_LOOSE {
                self.stamp_body(entry.handle_b, entry.time, entry.normal_speed);
            }
            mix.emit(entry.clip, entry.gain, entry.speed);
        }
    }

    fn hear_service(&mut self, g: &Game, mix: &mut Mix, current: u64) {
        if current == self.service_serial {
            return;
        }
        if current.wrapping_sub(self.service_serial) > u64::MAX / 2 {
            self.service_serial = current;
            self.service_clatter_at = -1.;
            self.service_shatter_at = -1.;
            return;
        }
        let cursor = self.service_serial;
        self.service_serial = current;

        let has_clatter = mix.effects.iter().any(|v| v.clip == CLATTER);
        let mut best_shatter: Option<(Vec2, f32, f64, f32)> = None;
        let mut best_clatter: Option<(Vec2, f32, f64, f32)> = None;

        for c in g.world.service_contacts_since(cursor) {
            if !c.pos.is_finite() {
                continue;
            }
            if c.shatter {
                if c.time >= self.service_shatter_at
                    && c.time - self.service_shatter_at < SERVICE_SHATTER_COOLDOWN
                {
                    continue;
                }
                let gain = spatial(g, c.pos, 0.44, 8.5);
                let strength = gain.length_squared();
                if gain.max_element() < MIN_AUDIBLE_GAIN || !strength.is_finite() {
                    continue;
                }
                if best_shatter.is_none_or(|(_, s, _, _)| strength > s) {
                    let speed = (0.95 + 0.12 * hash(c.serial as usize)) as f64;
                    best_shatter = Some((gain, strength, speed, c.time));
                }
            } else if !has_clatter {
                if c.time >= self.service_clatter_at
                    && c.time - self.service_clatter_at < SERVICE_CLATTER_COOLDOWN
                {
                    continue;
                }
                let gain = spatial(g, c.pos, 0.34, 7.5);
                let strength = gain.length_squared();
                if gain.max_element() < MIN_AUDIBLE_GAIN || !strength.is_finite() {
                    continue;
                }
                if best_clatter.is_none_or(|(_, s, _, _)| strength > s) {
                    let speed = (0.96 + 0.12 * hash(c.serial as usize)) as f64;
                    best_clatter = Some((gain, strength, speed, c.time));
                }
            }
        }

        if let Some((gain, _, speed, time)) = best_shatter {
            self.service_shatter_at = time;
            mix.emit(&SHATTER, gain, speed);
        }
        if let Some((gain, _, speed, time)) = best_clatter {
            self.service_clatter_at = time;
            mix.emit(CLATTER, gain, speed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Audio, Clip, Game, Listener, Mixer, Output, Voice};
    use super::*;
    use crate::{data::bearing, game::Mode};
    use glam::{Vec2, Vec3, Vec3Swizzles, vec2, vec3};
    use std::sync::{Arc, atomic::AtomicBool, mpsc};

    fn room() -> Game {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        g.automatic = false;
        g.set.present.fill(false);
        g.nav.solids.clear();
        g.camera.p = vec2(15.0, 4.2);
        g.camera.yaw = 0.;
        g.camera.pitch = -0.1;
        g.cut_camera();
        g
    }

    fn is_material(clip: Clip, mat: AcousticMaterial) -> bool {
        clip == clip_for(mat, 0) || clip == clip_for(mat, 1)
    }

    fn is_any_impact(clip: Clip) -> bool {
        [
            AcousticMaterial::Glass,
            AcousticMaterial::Wood,
            AcousticMaterial::Ceramic,
            AcousticMaterial::Metal,
        ]
        .into_iter()
        .any(|m| is_material(clip, m))
    }

    fn impact_voices(ear: &mut Listener, g: &Game) -> Vec<Voice> {
        ear.hear(g)
            .effects
            .into_iter()
            .filter(|v| !v.clip.is_empty() && is_any_impact(v.clip))
            .collect()
    }

    fn pcm_stats(clip: Clip) -> (f32, f32, f32) {
        let samples: Vec<f32> = clip
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&b| i16::from_le_bytes(b) as f32 / 32768.)
            .collect();
        let peak = samples.iter().fold(0_f32, |a, &x| a.max(x.abs()));
        let mut crossings = 0_usize;
        for w in samples.windows(2) {
            if (w[0] >= 0.) != (w[1] >= 0.) {
                crossings += 1;
            }
        }
        let zcr = crossings as f32 / samples.len().max(1) as f32;
        let tail_start = samples.len() / 2;
        let tail_rms = (samples[tail_start..].iter().map(|x| x * x).sum::<f32>()
            / (samples.len() - tail_start).max(1) as f32)
            .sqrt();
        (peak, zcr, tail_rms)
    }

    #[test]
    fn distinct_materials_produce_distinct_taps_independent_of_prop_names() {
        let (gp, gz, gt) = pcm_stats(clip_for(AcousticMaterial::Glass, 0));
        let (wp, wz, wt) = pcm_stats(clip_for(AcousticMaterial::Wood, 0));
        let (cp, cz, _ct) = pcm_stats(clip_for(AcousticMaterial::Ceramic, 0));
        let (mp, mz, mt) = pcm_stats(clip_for(AcousticMaterial::Metal, 0));
        for (label, peak) in [("glass", gp), ("wood", wp), ("ceramic", cp), ("metal", mp)] {
            assert!(peak > 0.25 && peak <= 1.0, "{label} peak={peak}");
        }
        // Spectral density & ring separation: glass > ceramic > wood; metal & glass ring longer than wood.
        assert!(gz > cz && cz > wz, "zcr glass={gz} ceramic={cz} wood={wz}");
        assert!(mz > wz && gt > wt && mt > wt, "zcr/tail glass=({gz},{gt}) metal=({mz},{mt}) wood=({wz},{wt})");

        // Deliberately use misleading prop names: selection must follow Design Material, never names.
        for (misleading_name, mat_name, expected) in [
            ("TimberBlock", "glass", AcousticMaterial::Glass),
            ("CrystalVase", "wood", AcousticMaterial::Wood),
            ("SteelBar", "porcelain", AcousticMaterial::Ceramic),
            ("PorcelainCup", "brass", AcousticMaterial::Metal),
        ] {
            let mut g = room();
            let mut ear = Listener::default();
            ear.hear(&g);
            g.rule(
                &format!(
                    "const p=craft('{misleading_name}',15,2,[box('{mat_name}',[0,0.08,0],[0.16,0.16,0.16],0.008)]);
                     styleProp('{misleading_name}',15,2,{{lift:0.85}});
                     loose(p,{{mass:0.45}});"
                ),
                0,
            )
            .unwrap();
            let mut heard = Vec::new();
            for _ in 0..45 {
                g.tick();
                heard.extend(impact_voices(&mut ear, &g));
            }
            assert!(
                !heard.is_empty(),
                "expected landing impact for {mat_name} ({misleading_name})"
            );
            assert!(
                heard.iter().all(|v| is_material(v.clip, expected)),
                "expected {:?} for material '{mat_name}' named '{misleading_name}'",
                expected
            );
        }
    }

    #[test]
    fn velocity_mass_position_and_occlusion_shape_impact_sound() {
        let drop = |x: f32, lift: f32, mass: f32, wall: bool| -> Voice {
            let mut g = room();
            if wall {
                g.nav
                    .solids
                    .push(crate::navigation::Solid::base(15., 3.1, 4.0, 3.0, 0.14));
            }
            let mut ear = Listener::default();
            ear.hear(&g);
            g.rule(
                &format!(
                    "const p=craft('Block',{},2,[box('metal',[0,0.08,0],[0.16,0.16,0.16],0.008)]);
                     styleProp('Block',{},2,{{lift:{}}});
                     loose(p,{{mass:{}}});",
                    x, x, lift, mass
                ),
                0,
            )
            .unwrap();
            if wall {
                g.nav
                    .solids
                    .push(crate::navigation::Solid::base(15., 3.1, 4.0, 3.0, 0.14));
            }
            for _ in 0..60 {
                g.tick();
                if let Some(v) = impact_voices(&mut ear, &g).into_iter().next() {
                    return v;
                }
            }
            panic!("expected drop impact at x={x} lift={lift} mass={mass}");
        };

        let low = drop(15., 0.18, 0.5, false);
        let high = drop(15., 1.45, 0.5, false);
        assert!(
            high.gain.length() > low.gain.length() * 1.25,
            "higher impact velocity should be louder: high={:?} low={:?}",
            high.gain,
            low.gain
        );

        let light = drop(15., 0.9, 0.12, false);
        let heavy = drop(15., 0.9, 8.0, false);
        assert!(
            light.speed > heavy.speed * 1.2,
            "lighter body should pitch higher: light={} heavy={}",
            light.speed,
            heavy.speed
        );
        assert!(
            heavy.gain.length() > light.gain.length() * 1.15,
            "heavier body should land fuller: heavy={:?} light={:?}",
            heavy.gain,
            light.gain
        );

        let left = drop(13.2, 0.9, 0.5, false);
        let right = drop(16.8, 0.9, 0.5, false);
        assert!(
            left.gain.x > left.gain.y && right.gain.y > right.gain.x,
            "stereo pan should track contact side: left={:?} right={:?}",
            left.gain,
            right.gain
        );

        let clear = drop(15., 0.9, 0.5, false);
        let blocked = drop(15., 0.9, 0.5, true);
        assert!(
            blocked.gain.length() < clear.gain.length() * 0.35,
            "wall should occlude impact: blocked={:?} clear={:?}",
            blocked.gain,
            clear.gain
        );
    }

    #[test]
    fn falling_domino_chain_clicks_in_sequence_and_goes_quiet_when_settled() {
        let mut g = room();
        g.camera.p = vec2(15.25, 3.6);
        g.camera.yaw = 0.;
        g.cut_camera();

        // Four upright wooden dominoes spaced 0.085 m apart along +X (within the 4-craft layer limit).
        let mut script = String::new();
        for i in 0..4 {
            let x = 15.0 + i as f32 * 0.085;
            script.push_str(&format!(
                "loose(craft('Dom{i}',{x:.3},2,[box('wood',[0,0.10,0],[0.024,0.20,0.09],0.004)]),{{mass:0.14,friction:0.55,restitution:0.12}});"
            ));
        }
        g.rule(&script, 0).unwrap();

        let mut ear = Listener::default();
        ear.hear(&g);

        // Quiet idle while standing undisturbed.
        let mut idle_hits = 0;
        for _ in 0..35 {
            g.tick();
            idle_hits += impact_voices(&mut ear, &g).len();
        }
        assert_eq!(idle_hits, 0, "standing dominoes must stay quiet while idle");

        // Tip the first domino toward +X to start the chain reaction.
        g.rule("impulse({x:14.98,y:0.18,z:2.0},0.45,0.28,[1,0,0])", 0)
            .unwrap();

        let mut mixer = Mixer::new(48000);
        mixer.master = 1.;
        let mut pcm = [0_f32; 1600];
        let mut peak = 0_f32;
        let mut event_ticks = Vec::new();
        let mut total_voices = 0;
        for tick in 0..140 {
            g.tick();
            let mix = ear.hear(&g);
            let hits: Vec<_> = mix
                .effects
                .into_iter()
                .filter(|v| !v.clip.is_empty() && is_any_impact(v.clip))
                .collect();
            for v in &hits {
                assert!(is_material(v.clip, AcousticMaterial::Wood));
            }
            if !hits.is_empty() {
                event_ticks.push(tick);
                total_voices += hits.len();
            }
            mixer.update(mix);
            mixer.render(&mut pcm, 2, true);
            for &s in &pcm {
                assert!(s.is_finite());
                peak = peak.max(s.abs());
            }
        }

        // Verify the chain physically toppled and produced distinct sequential clicks.
        let last = g
            .world
            .bodies
            .iter()
            .find(|b| b.prop.name() == "Dom3")
            .unwrap();
        assert!(
            last.pose.y_axis.y < 0.75,
            "domino chain should topple Dom3: up={}",
            last.pose.y_axis.y
        );
        assert!(
            total_voices >= 3 && event_ticks.len() >= 3,
            "expected sequential domino clicks across ticks, got {total_voices} voices on ticks {event_ticks:?}"
        );
        assert!(
            *event_ticks.last().unwrap() - event_ticks[0] >= 10,
            "domino clicks should unfold over time: {event_ticks:?}"
        );
        assert!((0.04..0.94).contains(&peak), "unexpected mixer peak {peak}");

        // Let the fallen pile finish settling, then confirm complete quiet idle.
        for _ in 0..60 {
            g.tick();
            let _ = ear.hear(&g);
        }
        let serial_before_idle = g.world.impact_serial();
        let mut settled_voices = 0;
        for _ in 0..60 {
            g.tick();
            settled_voices += impact_voices(&mut ear, &g).len();
        }
        assert_eq!(settled_voices, 0, "settled domino pile must stay quiet");
        assert_eq!(
            g.world.impact_serial(),
            serial_before_idle,
            "settled domino pile must emit zero new physics impacts"
        );
    }

    #[test]
    fn pucks_on_table_clink_by_material_without_sliding_chatter_or_stack_repeats() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        g.automatic = false;
        g.set.present.fill(false);

        // Stand beside table.1 at (-6.55, -4.85) facing its tabletop.
        let table = vec2(-6.55, -4.85);
        g.camera.p = table + vec2(0., 2.2);
        let d = vec3(table.x, 0.82, table.y) - vec3(g.camera.p.x, g.camera.eye, g.camera.p.y);
        g.camera.yaw = bearing(-d.xz());
        g.camera.pitch = (d.y / d.length()).asin();
        g.cut_camera();

        // Build a glass puck on table.1 and verify calm idle on the tabletop.
        g.rule(
            "const target=buildHere('TargetPuck',[drum('glass',[[0,0],[0.06,0],[0.06,0.032],[0,0.032]])],{on:'table.1'});
             loose(target,{mass:0.25,friction:0.22,restitution:0.45});",
            0,
        )
        .unwrap();

        let target_prop = g
            .mood
            .props
            .iter()
            .find(|p| p.name() == "TargetPuck")
            .unwrap()
            .clone();
        let ty = target_prop.finish.lift.expect("tabletop lift");
        let tx = target_prop.x;
        let tz = target_prop.z;

        let mut ear = Listener::default();
        ear.hear(&g);

        // Resting tabletop puck must stay quiet with zero spurious taps.
        let mut idle_hits = 0;
        for _ in 0..45 {
            g.tick();
            idle_hits += impact_voices(&mut ear, &g).len();
        }
        assert_eq!(idle_hits, 0, "resting tabletop puck must stay silent");

        // Launch a ceramic puck across the tabletop into the glass puck.
        let sx = tx - 0.34;
        g.rule(
            &format!(
                "const striker=craft('StrikerPuck',{sx:.3},{tz:.3},[drum('porcelain',[[0,0],[0.06,0],[0.06,0.032],[0,0.032]])]);
                 styleProp('StrikerPuck',{sx:.3},{tz:.3},{{lift:{ty:.4}}});
                 loose(striker,{{mass:0.35,friction:0.08,restitution:0.45,velocity:[2.1,0,0]}});"
            ),
            0,
        )
        .unwrap();

        // First few ticks while sliding across the table before reaching TargetPuck must stay silent.
        let mut pre_hit_voices = 0;
        let mut glass_clinks = 0;
        let mut total_hits = 0;
        for tick in 0..70 {
            g.tick();
            let voices = impact_voices(&mut ear, &g);
            if tick < 4 {
                pre_hit_voices += voices.len();
            }
            for v in voices {
                total_hits += 1;
                if is_material(v.clip, AcousticMaterial::Glass) {
                    glass_clinks += 1;
                }
            }
        }
        assert_eq!(pre_hit_voices, 0, "smooth sliding across table must not chatter");
        assert!(
            glass_clinks >= 1,
            "ceramic puck hitting glass puck should ring with glass material (total_hits={total_hits})"
        );

        // Confirm pucks settle back to quiet idle.
        for _ in 0..90 {
            g.tick();
            let _ = ear.hear(&g);
        }
        let serial_after = g.world.impact_serial();
        for _ in 0..45 {
            g.tick();
            assert!(impact_voices(&mut ear, &g).is_empty());
        }
        assert_eq!(g.world.impact_serial(), serial_after);

        // Separate 4-block vertical stack on clear floor: resting stack must not buzz or repeat.
        let mut stack = room();
        stack
            .rule(
                "const s0=craft('S0',15,2,[box('wood',[0,0.07,0],[0.22,0.14,0.22],0.006)]); loose(s0,{mass:0.9});
                 const s1=craft('S1',15,2,[box('wood',[0,0.07,0],[0.20,0.14,0.20],0.006)]); s1.finish={lift:0.14}; loose(s1,{mass:0.8});
                 const s2=craft('S2',15,2,[box('wood',[0,0.07,0],[0.18,0.14,0.18],0.006)]); s2.finish={lift:0.28}; loose(s2,{mass:0.7});
                 const s3=craft('S3',15,2,[box('wood',[0,0.07,0],[0.16,0.14,0.16],0.006)]); s3.finish={lift:0.42}; loose(s3,{mass:0.6});",
                0,
            )
            .unwrap();
        let mut stack_ear = Listener::default();
        stack_ear.hear(&stack);
        let mut stack_voices = 0;
        for _ in 0..90 {
            stack.tick();
            stack_voices += impact_voices(&mut stack_ear, &stack).len();
        }
        assert_eq!(stack_voices, 0, "resting 4-block stack must not buzz or repeat taps");

        // Dropping a top block onto a resting 3-block stack plays a clean landing without endless chatter.
        let mut drop_stack = room();
        drop_stack
            .rule(
                "const s0=craft('D0',15,2,[box('wood',[0,0.07,0],[0.22,0.14,0.22],0.006)]); loose(s0,{mass:0.9});
                 const s1=craft('D1',15,2,[box('wood',[0,0.07,0],[0.20,0.14,0.20],0.006)]); s1.finish={lift:0.14}; loose(s1,{mass:0.8});
                 const s2=craft('D2',15,2,[box('wood',[0,0.07,0],[0.18,0.14,0.18],0.006)]); s2.finish={lift:0.28}; loose(s2,{mass:0.7});
                 const top=craft('Top',15,2,[box('wood',[0,0.07,0],[0.16,0.14,0.16],0.006)]); top.finish={lift:0.85}; loose(top,{mass:0.6});",
                0,
            )
            .unwrap();
        let mut drop_ear = Listener::default();
        drop_ear.hear(&drop_stack);
        let mut drop_hits = 0;
        for _ in 0..75 {
            drop_stack.tick();
            drop_hits += impact_voices(&mut drop_ear, &drop_stack).len();
        }
        assert!(
            (1..=6).contains(&drop_hits),
            "dropping one block onto a stack should land cleanly without chatter, got {drop_hits}"
        );
        for _ in 0..45 {
            drop_stack.tick();
            assert!(impact_voices(&mut drop_ear, &drop_stack).is_empty());
        }
    }

    #[test]
    fn no_audio_on_pause_restore_or_layer_switch() {
        let mut g = room();
        let (tx, rx) = mpsc::sync_channel(16);
        let mut audio = Audio {
            output: Some(Output {
                live: Arc::new(AtomicBool::new(false)),
                tx,
                _hold: mpsc::channel().0,
            }),
            muted: false,
            listener: Listener::default(),
        };
        audio.tick(&g);
        let _ = rx.try_recv();

        // Pause, drop a loose prop while paused, confirm nothing is queued and resume stays silent.
        g.mode(Mode::Paused);
        audio.tick(&g);
        g.rule(
            "const p=craft('PausedDrop',15,2,[box('glass',[0,0.08,0],[0.16,0.16,0.16],0.008)]);
             styleProp('PausedDrop',15,2,{lift:0.9});
             loose(p,{mass:0.4});",
            0,
        )
        .unwrap();
        for _ in 0..45 {
            g.tick();
            audio.tick(&g);
        }
        assert!(rx.try_recv().is_err(), "no audio messages while paused");

        g.mode(Mode::Play);
        audio.tick(&g);
        let resumed = rx.try_recv().unwrap();
        assert!(
            !resumed
                .effects
                .iter()
                .any(|v| !v.clip.is_empty() && is_any_impact(v.clip)),
            "resuming from pause must not replay impacts that happened while paused"
        );

        // New drop AFTER resuming Play must sound normally.
        g.rule(
            "const q=craft('AfterResume',15,2,[box('glass',[0,0.08,0],[0.16,0.16,0.16],0.008)]);
             q.finish={lift:0.9};
             loose(q,{mass:0.4});",
            0,
        )
        .unwrap();
        let mut post_resume_hits = 0;
        for _ in 0..45 {
            g.tick();
            audio.tick(&g);
            while let Ok(m) = rx.try_recv() {
                post_resume_hits += m
                    .effects
                    .iter()
                    .filter(|v| !v.clip.is_empty() && is_any_impact(v.clip))
                    .count();
            }
        }
        assert!(post_resume_hits >= 1, "impacts after unpausing should play");

        // Undo/redo restore of a resting prop must not produce phantom impact audio.
        let mut undo_g = room();
        let mut undo_ear = Listener::default();
        undo_ear.hear(&undo_g);
        undo_g
            .rule(
                "loose(craft('RestCube',15,2,[box('wood',[0,0.08,0],[0.16,0.16,0.16],0.008)]),{mass:0.5});",
                0,
            )
            .unwrap();
        for _ in 0..15 {
            undo_g.tick();
            assert!(impact_voices(&mut undo_ear, &undo_g).is_empty());
        }
        undo_g.replay_edit(false, true).unwrap();
        undo_g.replay_edit(true, true).unwrap();
        for _ in 0..20 {
            undo_g.tick();
            assert!(
                impact_voices(&mut undo_ear, &undo_g).is_empty(),
                "undo/redo restore of resting prop must stay silent"
            );
        }

        // Fresh Listener (simulating restore / reset) must never replay historical impacts.
        assert!(
            impact_voices(&mut Listener::default(), &g).is_empty(),
            "restored listener must prime silently"
        );

        // Layer switch must drop stale impacts and stay silent on entry/return.
        let mut layered = Game::new(1737324).unwrap();
        layered.enable_frame();
        layered.start();
        layered.automatic = false;
        let mut ear = Listener::default();
        ear.hear(&layered);
        layered
            .rule(
                "const p=craft('LayerDrop',15,2,[box('metal',[0,0.08,0],[0.16,0.16,0.16],0.008)]);
                 styleProp('LayerDrop',15,2,{lift:0.9});
                 loose(p,{mass:0.5});",
                0,
            )
            .unwrap();
        for _ in 0..45 {
            layered.tick();
        }
        // Switch layer BEFORE draining ear: entering must prime without playing old impacts.
        layered.camera.p = layered.people[0].pos + Vec2::Y * 1.7;
        layered.camera.yaw = 0.;
        layered.enter_dream().unwrap();
        assert!(impact_voices(&mut ear, &layered).is_empty());
        layered.wake().unwrap();
        assert!(impact_voices(&mut ear, &layered).is_empty());
    }

    #[test]
    fn burst_impacts_are_hard_capped_and_idle_stays_zero_cost() {
        // Base room with no custom loose props records zero loose impacts even when stepping.
        let mut base = Game::new(1737324).unwrap();
        base.start();
        base.automatic = false;
        for _ in 0..30 {
            base.tick();
        }
        assert_eq!(base.world.impact_serial(), 0);

        // Drop 12 loose blocks simultaneously from identical lift via Dynamics::apply so all 12 hit Jolt on the exact same tick.
        let mut g = room();
        g.rule(
            "const b=craft('BurstTile',13.6,1.6,[box('porcelain',[0,0.08,0],[0.16,0.16,0.16],0.008)]);
             b.finish={lift:1.0};
             loose(b,{mass:0.5});",
            0,
        )
        .unwrap();
        let template = g
            .mood
            .props
            .iter()
            .find(|p| p.name() == "BurstTile")
            .unwrap()
            .clone();
        let mut hotel = g.hotel.clone();
        hotel.loose.clear();
        for i in 0..12 {
            let mut p = template.clone();
            p.instance = Arc::new(());
            p.x = 13.6 + (i % 6) as f32 * 0.42;
            p.z = 1.6 + (i / 6) as f32 * 0.42;
            hotel.loose.push(p);
        }
        g.world.apply(&hotel, &g.hotel.solids).unwrap();
        g.hotel = hotel;

        let mut ear = Listener::default();
        ear.hear(&g);
        let mut max_per_tick = 0;
        let mut total = 0;
        let mut max_raw_delta = 0_u64;
        for _ in 0..60 {
            let before_serial = g.world.impact_serial();
            g.tick();
            max_raw_delta = max_raw_delta.max(g.world.impact_serial() - before_serial);
            let n = impact_voices(&mut ear, &g).len();
            max_per_tick = max_per_tick.max(n);
            total += n;
        }
        assert!(
            max_raw_delta >= 8,
            "expected simultaneous Jolt contacts from 12 falling blocks, got max_raw_delta={max_raw_delta}"
        );
        assert!(total >= 4, "burst drop should emit impacts, got {total}");
        assert_eq!(
            max_per_tick, MAX_EMIT_PER_TICK,
            "per-tick impact voices must hit and stay hard-capped at {MAX_EMIT_PER_TICK}"
        );

        // Once settled, idle ticks must produce zero serial increments and zero voices.
        for _ in 0..45 {
            g.tick();
            let _ = ear.hear(&g);
        }
        let settled_serial = g.world.impact_serial();
        for _ in 0..45 {
            g.tick();
            assert!(impact_voices(&mut ear, &g).is_empty());
        }
        assert_eq!(g.world.impact_serial(), settled_serial);
    }

    #[test]
    fn high_gravity_resting_and_sliding_stay_silent_while_real_impacts_ring() {
        for gravity in [2.0_f32, 4.0_f32] {
            let mut g = room();
            let mut ear = Listener::default();
            ear.hear(&g);
            g.rule(
                &format!(
                    "w.gravity={gravity};
                     loose(craft('Rest{g}',15,2,[box('glass',[0,0.08,0],[0.16,0.16,0.16],0.008)]),{{mass:0.5}});",
                    g = gravity as i32
                ),
                0,
            )
            .unwrap();
            for _ in 0..45 {
                g.tick();
                assert!(
                    impact_voices(&mut ear, &g).is_empty(),
                    "resting body at gravity={gravity} must stay silent"
                );
            }
            assert_eq!(
                g.world.impact_serial(),
                0,
                "resting body at gravity={gravity} must emit zero physics impacts"
            );

            // Undo and redo of the resting body at high gravity must also remain silent.
            g.replay_edit(false, true).unwrap();
            g.replay_edit(true, true).unwrap();
            for _ in 0..25 {
                g.tick();
                assert!(impact_voices(&mut ear, &g).is_empty());
            }
            assert_eq!(g.world.impact_serial(), 0);
        }

        // Pure sliding across the floor at 4x gravity must produce zero physics impacts.
        let mut slide = room();
        let mut slide_ear = Listener::default();
        slide_ear.hear(&slide);
        slide
            .rule(
                "w.gravity=4;
                 const p=craft('FloorSlide',14.2,2,[drum('porcelain',[[0,0],[0.06,0],[0.06,0.032],[0,0.032]])]);
                 loose(p,{mass:0.35,friction:0.04,restitution:0.45,velocity:[2.2,0,0]});",
                0,
            )
            .unwrap();
        for _ in 0..40 {
            slide.tick();
            assert!(impact_voices(&mut slide_ear, &slide).is_empty());
        }
        assert_eq!(
            slide.world.impact_serial(),
            0,
            "smooth sliding at 4g must emit zero physics impacts"
        );

        // Smooth tabletop slide at 4x gravity must stay silent, while puck-to-puck impact still rings.
        let mut g = Game::new(1737324).unwrap();
        g.start();
        g.automatic = false;
        g.set.present.fill(false);
        let table = vec2(-6.55, -4.85);
        g.camera.p = table + vec2(0., 2.2);
        let d = vec3(table.x, 0.82, table.y) - vec3(g.camera.p.x, g.camera.eye, g.camera.p.y);
        g.camera.yaw = bearing(-d.xz());
        g.camera.pitch = (d.y / d.length()).asin();
        g.cut_camera();

        // Probe table.1's exact surface lift via buildHere, then place both pucks centered on table.1.
        g.rule(
            "w.gravity=4;
             const probe=buildHere('HiGProbe',[drum('glass',[[0,0],[0.06,0],[0.06,0.032],[0,0.032]])],{on:'table.1'});",
            0,
        )
        .unwrap();
        let ty = g
            .mood
            .props
            .iter()
            .find(|p| p.name() == "HiGProbe")
            .unwrap()
            .finish
            .lift
            .expect("tabletop lift");
        let tx = table.x + 0.16;
        let tz = table.y;
        g.rule(
            &format!(
                "w.props=w.props.filter(p=>p.design?.name!=='HiGProbe');
                 const target=craft('HiGTarget',{tx:.3},{tz:.3},[drum('glass',[[0,0],[0.06,0],[0.06,0.032],[0,0.032]])]);
                 styleProp('HiGTarget',{tx:.3},{tz:.3},{{lift:{ty:.4}}});
                 loose(target,{{mass:0.25,friction:0.22,restitution:0.45}});"
            ),
            0,
        )
        .unwrap();
        let mut ear = Listener::default();
        ear.hear(&g);
        for _ in 0..30 {
            g.tick();
            assert!(impact_voices(&mut ear, &g).is_empty());
        }
        assert_eq!(g.world.impact_serial(), 0, "resting tabletop puck at 4g");

        let sx = table.x - 0.18;
        g.rule(
            &format!(
                "const striker=craft('HiGStriker',{sx:.3},{tz:.3},[drum('porcelain',[[0,0],[0.06,0],[0.06,0.032],[0,0.032]])]);
                 styleProp('HiGStriker',{sx:.3},{tz:.3},{{lift:{ty:.4}}});
                 loose(striker,{{mass:0.35,friction:0.04,restitution:0.45,velocity:[2.2,0,0]}});"
            ),
            0,
        )
        .unwrap();
        let mut pre_hit = 0;
        let mut glass_hits = 0;
        for tick in 0..60 {
            g.tick();
            let voices = impact_voices(&mut ear, &g);
            if tick < 4 {
                pre_hit += voices.len();
            }
            glass_hits += voices
                .iter()
                .filter(|v| is_material(v.clip, AcousticMaterial::Glass))
                .count();
        }
        assert_eq!(pre_hit, 0, "tabletop sliding at 4g must not chatter");
        assert!(glass_hits >= 1, "real puck collision at 4g must still ring");
    }

    #[test]
    fn ring_overflow_and_burst_eviction_preserve_recent_audio_and_cooldowns() {
        let mut g = room();
        g.rule(
            "const b=craft('OvTile',13.6,1.6,[box('porcelain',[0,0.08,0],[0.16,0.16,0.16],0.008)]);
             b.finish={lift:1.0};
             loose(b,{mass:0.5,restitution:0.6});",
            0,
        )
        .unwrap();
        let template = g
            .mood
            .props
            .iter()
            .find(|p| p.name() == "OvTile")
            .unwrap()
            .clone();
        let spawn_wave = |g: &mut Game| {
            let mut hotel = g.hotel.clone();
            hotel.loose.clear();
            for i in 0..12 {
                let mut p = template.clone();
                p.instance = Arc::new(());
                p.x = 13.6 + (i % 6) as f32 * 0.42;
                p.z = 1.6 + (i / 6) as f32 * 0.42;
                hotel.loose.push(p);
            }
            g.world.apply(&hotel, &g.hotel.solids).unwrap();
            g.hotel = hotel;
        };

        // First verify a single simultaneous 12-block burst only stamps the winning MAX_EMIT_PER_TICK bodies.
        spawn_wave(&mut g);
        let mut ear = Listener::default();
        ear.hear(&g);
        let mut burst_checked = false;
        for _ in 0..60 {
            let before = g.world.impact_serial();
            g.tick();
            if g.world.impact_serial() - before >= 8 {
                let voices = impact_voices(&mut ear, &g);
                assert_eq!(voices.len(), MAX_EMIT_PER_TICK);
                let stamped_bodies = ear.impacts.bodies.iter().filter(|b| b.used).count();
                assert_eq!(
                    stamped_bodies, MAX_EMIT_PER_TICK,
                    "evicted burst impacts must not poison body cooldowns"
                );
                burst_checked = true;
                break;
            }
            let _ = ear.hear(&g);
        }
        assert!(burst_checked, "expected simultaneous >= 8 impact burst");

        // Now accumulate >= 64 impacts without draining ear, proving ring overflow never drops to empty.
        let cursor = g.world.impact_serial();
        let mut waves = 0;
        while g.world.impact_serial() - cursor < 64 && waves < 10 {
            spawn_wave(&mut g);
            for _ in 0..45 {
                g.tick();
            }
            waves += 1;
        }
        assert!(
            g.world.impact_serial() - cursor >= 64,
            "expected >= 64 accumulated impacts, got {}",
            g.world.impact_serial() - cursor
        );
        // Ensure cursor is synced to pre-overflow value, then drain once.
        ear.impacts.serial = cursor;
        ear.impacts.pairs = [PairStamp::default(); PAIR_SLOTS];
        ear.impacts.bodies = [BodyStamp::default(); BODY_SLOTS];
        let voices = impact_voices(&mut ear, &g);
        assert_eq!(
            voices.len(),
            MAX_EMIT_PER_TICK,
            "overflowed ring must still deliver recent impacts up to MAX_EMIT_PER_TICK"
        );
    }

    #[test]
    fn undo_removal_and_world_reset_never_replay_stale_impacts() {
        // 1) Drop glass prop -> tick onto landing frame -> undo BEFORE audio.tick() -> must stay silent.
        let mut g = room();
        let (tx, rx) = mpsc::sync_channel(16);
        let mut audio = Audio {
            output: Some(Output {
                live: Arc::new(AtomicBool::new(false)),
                tx,
                _hold: mpsc::channel().0,
            }),
            muted: false,
            listener: Listener::default(),
        };
        audio.tick(&g);
        let _ = rx.try_recv();

        g.rule(
            "const p=craft('UndoGlass',15,2,[box('glass',[0,0.08,0],[0.16,0.16,0.16],0.008)]);
             styleProp('UndoGlass',15,2,{lift:0.85});
             loose(p,{mass:0.45});",
            0,
        )
        .unwrap();
        let mut landed = false;
        for _ in 0..50 {
            let before = g.world.impact_serial();
            g.tick();
            if g.world.impact_serial() > before {
                landed = true;
                break;
            }
            audio.tick(&g);
            let _ = rx.try_recv();
        }
        assert!(landed, "expected UndoGlass to land");
        g.replay_edit(false, true).unwrap();
        audio.tick(&g);
        let mix = rx.try_recv().unwrap();
        assert!(
            !mix.effects
                .iter()
                .any(|v| !v.clip.is_empty() && is_any_impact(v.clip)),
            "undoing a landed prop before audio.tick must not replay its impact"
        );

        // 2) Removing one landed prop before audio.tick silences it while preserving an unrelated survivor.
        let mut g2 = room();
        let mut ear = Listener::default();
        ear.hear(&g2);
        g2.rule(
            "const a=craft('DropGlass',14.5,2,[box('glass',[0,0.08,0],[0.16,0.16,0.16],0.008)]);
             styleProp('DropGlass',14.5,2,{lift:0.85});
             loose(a,{mass:0.45});
             const b=craft('KeepMetal',15.5,2,[box('brass',[0,0.08,0],[0.16,0.16,0.16],0.008)]);
             styleProp('KeepMetal',15.5,2,{lift:0.85});
             loose(b,{mass:0.45});",
            0,
        )
        .unwrap();
        let mut both_landed = false;
        for _ in 0..50 {
            let before = g2.world.impact_serial();
            g2.tick();
            if g2.world.impact_serial() - before >= 2 {
                both_landed = true;
                break;
            }
            let _ = ear.hear(&g2);
        }
        assert!(both_landed, "expected both props to land on the same tick");
        g2.rule("removeProp('DropGlass',14.5,2)", 0).unwrap();
        let voices = impact_voices(&mut ear, &g2);
        assert!(
            !voices.iter().any(|v| is_material(v.clip, AcousticMaterial::Glass)),
            "removed glass prop must not sound after removeProp"
        );
        assert!(
            voices.iter().any(|v| is_material(v.clip, AcousticMaterial::Metal)),
            "surviving metal prop on the same tick must still sound"
        );

        // 3) Reusing a Listener across a fresh Game (serial < listener.serial) resyncs cleanly.
        assert!(ear.impacts.serial > 0);
        let mut fresh = room();
        assert!(impact_voices(&mut ear, &fresh).is_empty());
        assert_eq!(ear.impacts.serial, 0);
        fresh
            .rule(
                "const p=craft('FreshDrop',15,2,[box('wood',[0,0.08,0],[0.16,0.16,0.16],0.008)]);
                 styleProp('FreshDrop',15,2,{lift:0.85});
                 loose(p,{mass:0.45});",
                0,
            )
            .unwrap();
        let mut heard = 0;
        for _ in 0..50 {
            fresh.tick();
            heard += impact_voices(&mut ear, &fresh).len();
        }
        assert!(heard >= 1, "subsequent drop after world reset must play normally");
    }

    #[test]
    fn service_contact_emits_spatial_clatter_and_shatter_once_without_layer_replay_or_blast_double() {
        // Shatter PCM has crisp transient peak and brighter ZCR than wood.
        let (sp, sz, _) = pcm_stats(&SHATTER);
        let (_, wz, _) = pcm_stats(clip_for(AcousticMaterial::Wood, 0));
        assert!(sp > 0.25 && sp <= 1.0 && sz > wz, "shatter peak={sp} zcr={sz} wood_zcr={wz}");

        let service_voices = |ear: &mut Listener, g: &Game| -> (Vec<Voice>, Vec<Voice>) {
            let mix = ear.hear(g);
            let clatters = mix
                .effects
                .into_iter()
                .filter(|v| v.clip == CLATTER)
                .collect();
            let shatters = mix
                .effects
                .into_iter()
                .filter(|v| v.clip == SHATTER.as_slice())
                .collect();
            (clatters, shatters)
        };

        // 1. Mid-air loose sphere shattering a wineglass (no Jolt impact at all): emits spatial SHATTER once.
        let hit_glass = |table_x: f32, wall: bool| -> (Game, Listener, Voice) {
            let mut g = room();
            g.camera.p = vec2(15.0, 4.2);
            g.camera.yaw = 0.;
            g.cut_camera();
            g.rule(
                &format!("w.gravity=0;create('table',{table_x:.2},1.5)"),
                0,
            )
            .unwrap();
            let t = g.hotel.service.tables.last().unwrap();
            let form = dream_scenery::form("table", t.seed).unwrap();
            let tc = t.frame.transform_point3(Vec3::Y * form.height);
            let glass = dream_scenery::table_items(t.seed)
                .into_iter()
                .find(|it| matches!(it.part, dream_scenery::TablePart::Glass(true)))
                .unwrap();
            let gw = t.frame.transform_point3(glass.at);
            let radial = (gw - tc).xz().normalize();
            let tan = vec2(-radial.y, radial.x);
            let start = gw.xz() - tan * 0.085;
            let vel = tan * 10.5;
            g.rule(
                &format!(
                    "const s=craft('GlassSlug',{:.4},{:.4},[oval('brass',[0,0.032,0],[0.064,0.064,0.064])]);
                     styleProp('GlassSlug',{:.4},{:.4},{{lift:{:.4}}});
                     loose(s,{{collider:'sphere',mass:0.55,linearDamping:0,velocity:[{:.4},0,{:.4}]}});",
                    start.x, start.y, start.x, start.y, form.height + 0.085, vel.x, vel.y
                ),
                0,
            )
            .unwrap();
            g.nav.solids.clear();
            if wall {
                g.nav
                    .solids
                    .push(crate::navigation::Solid::base(table_x, 3.0, 6.0, 3.0, 0.14));
            }
            let mut ear = Listener::default();
            ear.hear(&g);
            let jolt_before = g.world.impact_serial();
            g.tick();
            assert_eq!(
                g.world.impact_serial(),
                jolt_before,
                "mid-air glass strike has no Jolt contact"
            );
            let (clatters, shatters) = service_voices(&mut ear, &g);
            assert_eq!(
                shatters.len(),
                1,
                "shattered wineglass must emit one spatial shatter voice"
            );
            assert!(
                clatters.is_empty(),
                "lone shattered glass must not double-emit generic clatter"
            );
            // Calling hear() again without stepping must emit nothing (edge-triggered).
            let (c2, s2) = service_voices(&mut ear, &g);
            assert!(c2.is_empty() && s2.is_empty(), "repeat hear must stay silent");
            // Fresh listener must prime silently without replaying.
            let (c3, s3) = service_voices(&mut Listener::default(), &g);
            assert!(c3.is_empty() && s3.is_empty(), "fresh listener must not replay");
            (g, ear, shatters[0])
        };

        let (_, _, left_shatter) = hit_glass(13.2, false);
        let (_, _, right_shatter) = hit_glass(16.8, false);
        let (_, _, clear_shatter) = hit_glass(15.0, false);
        let (_, _, blocked_shatter) = hit_glass(15.0, true);
        assert!(
            left_shatter.gain.x > left_shatter.gain.y && right_shatter.gain.y > right_shatter.gain.x,
            "shatter stereo pan must follow table side: left={:?} right={:?}",
            left_shatter.gain,
            right_shatter.gain
        );
        assert!(
            blocked_shatter.gain.length() < clear_shatter.gain.length() * 0.35,
            "wall must occlude shatter: blocked={:?} clear={:?}",
            blocked_shatter.gain,
            clear_shatter.gain
        );

        // 2. Non-shattering dish hit (gentle glass tap) emits spatial CLATTER once, no SHATTER.
        let mut g_dish = room();
        g_dish.rule("w.gravity=0;create('table',13.4,1.5)", 0).unwrap();
        let td = g_dish.hotel.service.tables.last().unwrap();
        let form = dream_scenery::form("table", td.seed).unwrap();
        let tc = td.frame.transform_point3(Vec3::Y * form.height);
        let glass = dream_scenery::table_items(td.seed)
            .into_iter()
            .find(|it| matches!(it.part, dream_scenery::TablePart::Glass(true)))
            .unwrap();
        let gw = td.frame.transform_point3(glass.at);
        let radial = (gw - tc).xz().normalize();
        let tan = vec2(-radial.y, radial.x);
        let start = gw.xz() - tan * 0.075;
        let vel = tan * 1.8;
        g_dish
            .rule(
                &format!(
                    "const s=craft('SoftTap',{:.4},{:.4},[oval('brass',[0,0.032,0],[0.064,0.064,0.064])]);
                     styleProp('SoftTap',{:.4},{:.4},{{lift:{:.4}}});
                     loose(s,{{collider:'sphere',mass:0.12,linearDamping:0,velocity:[{:.4},0,{:.4}]}});",
                    start.x, start.y, start.x, start.y, form.height + 0.085, vel.x, vel.y
                ),
                0,
            )
            .unwrap();
        g_dish.nav.solids.clear();
        let mut ear_dish = Listener::default();
        ear_dish.hear(&g_dish);
        let mut dish_clatters = Vec::new();
        let mut dish_shatters = Vec::new();
        for _ in 0..4 {
            g_dish.tick();
            let (c, s) = service_voices(&mut ear_dish, &g_dish);
            dish_clatters.extend(c);
            dish_shatters.extend(s);
        }
        assert_eq!(dish_clatters.len(), 1, "gentle glass knock must emit one spatial clatter");
        assert!(dish_shatters.is_empty(), "gentle glass knock must not shatter");
        assert!(dish_clatters[0].gain.x > dish_clatters[0].gain.y);

        // 3. Undo before audio.tick() silences pending service contact.
        let mut g_undo = room();
        g_undo.rule("w.gravity=0;create('table',15.0,1.5)", 0).unwrap();
        let tu = g_undo.hotel.service.tables.last().unwrap();
        let tc = tu.frame.transform_point3(Vec3::Y * form.height);
        let glass = dream_scenery::table_items(tu.seed)
            .into_iter()
            .find(|it| matches!(it.part, dream_scenery::TablePart::Glass(true)))
            .unwrap();
        let gw = tu.frame.transform_point3(glass.at);
        let radial = (gw - tc).xz().normalize();
        let tan = vec2(-radial.y, radial.x);
        let start = gw.xz() - tan * 0.085;
        let vel = tan * 10.5;
        g_undo
            .rule(
                &format!(
                    "const s=craft('UndoSlug',{:.4},{:.4},[oval('brass',[0,0.032,0],[0.064,0.064,0.064])]);
                     styleProp('UndoSlug',{:.4},{:.4},{{lift:{:.4}}});
                     loose(s,{{collider:'sphere',mass:0.55,linearDamping:0,velocity:[{:.4},0,{:.4}]}});",
                    start.x, start.y, start.x, start.y, form.height + 0.085, vel.x, vel.y
                ),
                0,
            )
            .unwrap();
        let mut ear_undo = Listener::default();
        ear_undo.hear(&g_undo);
        g_undo.tick();
        assert!(g_undo.world.service_contact_serial() > 0);
        g_undo.replay_edit(false, true).unwrap();
        let (cu, su) = service_voices(&mut ear_undo, &g_undo);
        assert!(cu.is_empty() && su.is_empty(), "undo before hear must silence pending service contact");

        // 4. Layer switch with un-drained service contact must not replay on enter or wake.
        let mut layered = Game::new(1737324).unwrap();
        layered.enable_frame();
        layered.start();
        layered.automatic = false;
        layered.rule("w.gravity=0;create('table',15.0,1.5)", 0).unwrap();
        let tl = layered.hotel.service.tables.last().unwrap();
        let tc = tl.frame.transform_point3(Vec3::Y * form.height);
        let glass = dream_scenery::table_items(tl.seed)
            .into_iter()
            .find(|it| matches!(it.part, dream_scenery::TablePart::Glass(true)))
            .unwrap();
        let gw = tl.frame.transform_point3(glass.at);
        let radial = (gw - tc).xz().normalize();
        let tan = vec2(-radial.y, radial.x);
        let start = gw.xz() - tan * 0.085;
        let vel = tan * 10.5;
        layered
            .rule(
                &format!(
                    "const s=craft('LayerSlug',{:.4},{:.4},[oval('brass',[0,0.032,0],[0.064,0.064,0.064])]);
                     styleProp('LayerSlug',{:.4},{:.4},{{lift:{:.4}}});
                     loose(s,{{collider:'sphere',mass:0.55,linearDamping:0,velocity:[{:.4},0,{:.4}]}});",
                    start.x, start.y, start.x, start.y, form.height + 0.085, vel.x, vel.y
                ),
                0,
            )
            .unwrap();
        let mut ear_layer = Listener::default();
        ear_layer.hear(&layered);
        layered.tick();
        assert!(layered.world.service_contact_serial() > 0);
        layered.camera.p = layered.people[0].pos + Vec2::Y * 1.7;
        layered.camera.yaw = 0.;
        layered.enter_dream().unwrap();
        let (ce, se) = service_voices(&mut ear_layer, &layered);
        assert!(ce.is_empty() && se.is_empty(), "entering layer must not replay service contact");
        layered.wake().unwrap();
        let (cw, sw) = service_voices(&mut ear_layer, &layered);
        assert!(cw.is_empty() && sw.is_empty(), "waking back must not replay stale service contact");

        // 5. Blast scattering a table emits only blast.furniture CLATTER once (no service double-emit).
        let mut g_blast = room();
        g_blast.rule("create('table',15.0,1.5)", 0).unwrap();
        let mut ear_blast = Listener::default();
        ear_blast.hear(&g_blast);
        g_blast.rule("blast({x:15,y:1.2,z:1.5},2.5,2.0)", 0).unwrap();
        assert_eq!(
            g_blast.world.service_contact_serial(),
            0,
            "blast must not push into loose service_contacts"
        );
        let (cb, sb) = service_voices(&mut ear_blast, &g_blast);
        assert_eq!(cb.len(), 1, "blast should emit exactly one clatter");
        assert!(sb.is_empty(), "blast must not trigger loose service shatter");
    }
}
