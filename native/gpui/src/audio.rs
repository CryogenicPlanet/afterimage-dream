//! Diegetic audio follows simulation events and positions. All device I/O
//! lives away from GPUI. Tests and offscreen game modes never open a device.
use crate::{
    data::{Gesture, heading, xz},
    game::{Game, Mode},
    wardrobe::CAST,
};
use anyhow::{Context, Result, bail};
use cpal::{
    FromSample, SampleFormat, SizedSample,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use dream_layers::{Depth, Method};
use glam::{Vec2, Vec3, Vec3Swizzles, vec2};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, SyncSender},
};

type Clip = &'static [u8];
mod acoustics;
mod body;
mod cadence;
mod cues;
mod custom;
mod impacts;
mod pressure;
mod score;
mod shot;
mod surface;
mod tools;
mod wav;
mod world;
pub(crate) use wav::record;
const RATE: f64 = 24000.;
const RELEASE: usize = 650;
const STEPS: [Clip; 4] = [
    include_bytes!("../audio/step1.pcm"),
    include_bytes!("../audio/step2.pcm"),
    include_bytes!("../audio/step3.pcm"),
    include_bytes!("../audio/step4.pcm"),
];
const SHUTTER: Clip = include_bytes!("../audio/shutter.pcm");
// Wordless audience intake, original Sound recording trimmed to 1.82 s.
const STARTLE: Clip = include_bytes!("../audio/startle.pcm");
const INTAKE: Clip = include_bytes!("../audio/catch.pcm");
const FRIGHT: Clip = include_bytes!("../audio/fright.pcm");
const FLEE: Clip = include_bytes!("../audio/flee.pcm");
const CLATTER: Clip = include_bytes!("../audio/clatter.pcm");
const SCUFF: Clip = include_bytes!("../audio/scatter.pcm");
const ROOM: Clip = include_bytes!("../audio/lounge.pcm");
const BELL: Clip = include_bytes!("../audio/bell.pcm");
const RAIL: Clip = include_bytes!("../audio/rail.pcm");
const PIANO: Clip = include_bytes!("../audio/piano.pcm");
const WATER: Clip = include_bytes!("../audio/water.pcm");

#[derive(Clone, Copy, Default)]
struct Voice {
    clip: Clip,
    gain: Vec2,
    cursor: f64,
    speed: f64,
    layer_tail: f32,
    surface: surface::SurfaceFilter,
}
impl Voice {
    fn new(clip: Clip, gain: Vec2, speed: f64) -> Self {
        Self {
            clip,
            gain,
            cursor: if speed < 0. {
                (clip.len() / 2 - 1) as f64
            } else {
                0.
            },
            speed,
            layer_tail: 0.,
            surface: surface::SurfaceFilter::default(),
        }
    }
    fn with_surface(clip: Clip, gain: Vec2, speed: f64, mat: surface::Surface, seed: u32) -> Self {
        Self {
            surface: surface::SurfaceFilter::new(mat, seed),
            ..Self::new(clip, gain, speed * surface::speed_scale(mat))
        }
    }
    fn release(&mut self) {
        if self.speed > 0. {
            let end = 2 * (self.cursor as usize + RELEASE);
            self.clip = &self.clip[..self.clip.len().min(end)];
        }
    }
    fn sample(&mut self, dt: f64, looping: bool) -> f32 {
        let n = self.clip.len() / 2;
        if n == 0 {
            return 0.;
        }
        if self.cursor >= n as f64 || self.cursor < 0. {
            if looping {
                self.cursor = self.cursor.rem_euclid(n as f64);
            } else {
                *self = Self::default();
                return 0.;
            }
        }
        let read =
            |i: usize| i16::from_le_bytes([self.clip[2 * i], self.clip[2 * i + 1]]) as f32 / 32768.;
        let i = self.cursor as usize;
        let t = (self.cursor - i as f64) as f32;
        self.cursor += self.speed * dt;
        let sample = read(i) * (1. - t) + read((i + 1) % n) * t;
        if looping {
            sample
        } else {
            // Truncated foley needs a short attack and decay to avoid clicks.
            sample * (i as f32 / 62.).min(1.) * ((n - i) as f32 / RELEASE as f32).min(1.)
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Mix {
    piano: Vec2,
    water: Vec2,
    room: Vec2,
    score: score::ScoreMix,
    acoustics: acoustics::RoomAcoustics,
    body: body::BodyMix,
    world: world::WorldMix,
    flow: f64,
    time_scale: f64,
    effects: [Voice; 15],
    rounds: cadence::Batch,
    new_layer: bool,
    resumed: bool,
}
impl Mix {
    fn emit(&mut self, clip: Clip, gain: Vec2, speed: f64) {
        if let Some(v) = self.effects.iter_mut().find(|v| v.clip.is_empty()) {
            *v = Voice::new(clip, gain, speed);
        }
    }
    fn emit_surface(
        &mut self,
        clip: Clip,
        gain: Vec2,
        speed: f64,
        mat: surface::Surface,
        seed: u32,
    ) {
        if let Some(v) = self.effects.iter_mut().find(|v| v.clip.is_empty()) {
            *v = Voice::with_surface(clip, gain, speed, mat, seed);
        }
    }
}

/// One ear never drops out completely, even at a hard pan. Suppress
/// sound through partitions and doors, using the same boxes as sight.
fn from(g: &Game, p: Vec2, level: f32, reach: f32) -> Vec2 {
    source(g, p, None, level, reach)
}

fn spatial(g: &Game, b: Vec3, level: f32, reach: f32) -> Vec2 {
    source(g, b.xz(), Some(b.y), level, reach)
}

fn spatial_sound(g: &Game, event: &crate::sound::SoundEvent, level: f32) -> Vec2 {
    let eye = g.viewpoint();
    let a = xz(eye.p, eye.eye);
    let b = event.at;
    let transmission = g.sound_transmission(a, b, event.emitter.as_ref(), event.detached);
    if transmission <= 0. {
        return Vec2::ZERO;
    }
    let diff = b.xz() - eye.p;
    let pan = diff.normalize_or_zero().dot((-heading(eye.yaw)).perp()) * 0.8;
    let distance2 = a.distance_squared(b);
    let gain = level * transmission / (1. + distance2 / (event.range * event.range));
    vec2((1. - pan).sqrt(), (1. + pan).sqrt()) * gain
}

fn source(g: &Game, p: Vec2, height: Option<f32>, level: f32, reach: f32) -> Vec2 {
    let eye = g.viewpoint();
    let diff = p - eye.p;
    let b = xz(p, height.unwrap_or(1.32));
    let pan = diff.normalize_or_zero().dot((-heading(eye.yaw)).perp()) * 0.8;
    let a = xz(eye.p, eye.eye);
    let occluded = g
        .nav
        .solids
        .iter()
        .any(|s| s.crosses(a, b) && !s.crosses(b, b));
    let distance2 = if height.is_some() || g.excursion.is_some() {
        a.distance_squared(b)
    } else {
        diff.length_squared()
    };
    let gain = level * if occluded { 0.24 } else { 1. } / (1. + distance2 / (reach * reach));
    vec2((1. - pan).sqrt(), (1. + pan).sqrt()) * gain
}

struct Listener {
    last: Option<(usize, i32, u64)>,
    activations: u32,
    swing: Option<(u32, bool)>,
    launch: u64,
    explosion: u64,
    frost_seed: Option<u32>,
    flash_until: f32,
    film_stuck: bool,
    porter: bool,
    departed: bool,
    safe_opened: bool,
    step: u32,
    projecting: bool,
    breath_after: f32,
    intake_after: f32,
    rustle: Option<(f32, Vec2)>,
    shoe: [i32; CAST],
    pressure: pressure::Pressure,
    impacts: impacts::Impacts,
    cues: cues::Cues,
    body: body::BodyTracker,
    world: world::WorldTracker,
    falls: [(bool, f32); CAST],
    guarding: [(f32, bool); CAST],
}
impl Default for Listener {
    fn default() -> Self {
        Self {
            last: None,
            activations: 0,
            swing: None,
            launch: 0,
            explosion: 0,
            frost_seed: None,
            flash_until: -1.,
            film_stuck: false,
            porter: false,
            departed: false,
            safe_opened: false,
            step: 0,
            projecting: false,
            breath_after: 0.,
            intake_after: 0.,
            rustle: None,
            shoe: [0; CAST],
            pressure: Default::default(),
            impacts: Default::default(),
            cues: Default::default(),
            body: Default::default(),
            world: Default::default(),
            falls: [(false, 0.); CAST],
            guarding: [(0., false); CAST],
        }
    }
}
impl Listener {
    // Play one distributed reaction per wave, only when several people
    // actually saw the fall. A sound behind a wall is not enough.
    fn crowd_breath(&mut self, g: &Game, mix: &mut Mix, entering: bool) {
        let now = g.time();
        if entering {
            self.breath_after = now;
            self.intake_after = now;
            self.rustle = None;
            return;
        }
        if self.rustle.is_some_and(|(t, _)| now >= t) {
            let (_, at) = self.rustle.take().unwrap();
            mix.emit(SCUFF, from(g, at, 0.31, 8.), 0.94);
        }
        // Someone close to the victim can react without a surrounding crowd.
        if now >= self.intake_after
            && let Some(p) = g.people.iter().find(|p| {
                !p.frozen()
                    && p.reaction.is_some_and(|r| {
                        r.partner
                            && r.start >= self.intake_after
                            && (0.0..0.33).contains(&(now - r.start))
                    })
            })
        {
            mix.emit(INTAKE, spatial(g, p.sight_point(1.49), 0.54, 5.8), 1.);
            self.intake_after = now + 3.6;
        }
        if now < self.breath_after {
            return;
        }
        let mut n = 0;
        let mut level = Vec2::ZERO;
        let mut nearest = None;
        let mut wings = [Vec2::ZERO; 2];
        for p in &g.people {
            if !p.frozen()
                && p.reaction.is_some_and(|r| {
                    r.witnessed
                        && r.start >= self.breath_after
                        && (0.0..0.55).contains(&(now - r.start))
                })
            {
                let at = from(g, p.pos, 0.30, 6.);
                level += at;
                let wing = &mut wings[usize::from(at.x < at.y)];
                if wing.length_squared() < at.length_squared() {
                    *wing = at;
                }
                if nearest.is_none_or(|(d, _)| at.length_squared() > d) {
                    nearest = Some((at.length_squared(), p.pos));
                }
                n += 1;
            }
        }
        if n >= 3 {
            mix.emit(
                STARTLE,
                level * (0.47 / n as f32),
                0.92 + 0.1 * crate::geometry::hash(g.step_no as usize) as f64,
            );
            // One wave, localized to real witnesses on either side. The
            // first gasp is close and abrupt. Feet and voices fan out later.
            let [mut near, mut far] = wings;
            if far.length_squared() > near.length_squared() {
                std::mem::swap(&mut near, &mut far);
            }
            // A single sharp cry, then panicking footsteps from across the
            // room. Doubling and detuning a crowd reads like celebration.
            if near.max_element() > 0.012 {
                mix.emit(FRIGHT, near * 0.65, 0.925);
            }
            if far.max_element() > 0.012 {
                mix.emit(FLEE, far * 0.87, 1.06);
            }
            self.rustle = nearest.map(|(_, at)| (now + 0.34, at));
            self.breath_after = now + 2.6;
        }
    }

    fn hear(&mut self, g: &Game) -> Mix {
        let depth = g.set.depth;
        let level = if g.set.memory.is_some() {
            g.dives.depth()
        } else {
            depth as usize
        };
        let scene = (level, g.scene_id(), g.dives.epoch);
        let entering = self.last != Some(scene);
        let mut mix = Mix {
            acoustics: acoustics::sense(g),
            flow: g.mood.gravity.sqrt() as f64,
            time_scale: g.mood.time_scale,
            new_layer: entering && self.last.is_some(),
            ..Default::default()
        };
        if entering && let Some((prev, _, _)) = self.last {
            mix.emit(
                BELL,
                Vec2::splat(0.13),
                if level > prev { -0.73 } else { 0.68 },
            );
            if level > prev {
                mix.emit(score::DREAM_DROP, Vec2::splat(0.28), 1.);
            } else if level < prev {
                mix.emit(score::DREAM_WAKE, Vec2::splat(0.26), 1.);
            }
        }
        // A click persists across frames, but the sound starts once.
        // Entering a suspended room must not replay its previous action.
        let delta = g.equipment.activations.wrapping_sub(self.activations);
        let advanced = !entering && (1..=i32::MAX as u32).contains(&delta);
        if advanced {
            mix.rounds.collect(g, delta);
        }
        let activated = advanced && g.equipment.action_sound;
        if activated && !g.equipment.fires_round() {
            tools::sound(&mut mix, g);
        }
        for sound in g.world.flight.launches_since(&mut self.launch) {
            if !entering {
                tools::launch(&mut mix, g, sound);
            }
        }
        self.hear_swing(g, &mut mix, entering);
        self.frost_contact(g, &mut mix, entering);
        self.contacts(g, &mut mix, entering, activated);
        self.crowd_breath(g, &mut mix, entering);
        for blast in &g.world.flight.bursts {
            if blast.id > self.explosion && !entering {
                shot::burst(&mut mix, g, blast.at, blast.radius, blast.fractured);
                if blast.furniture {
                    mix.emit(CLATTER, spatial(g, blast.at, 0.58, 9.), 0.93);
                }
            }
        }
        self.explosion = g.world.flight.serial;
        self.activations = g.equipment.activations;
        self.last = Some(scene);
        let ring = g
            .set
            .shoot
            .as_ref()
            .is_some_and(|s| s.method == Method::StandIn);
        if !entering && !self.porter && ring {
            mix.emit(
                BELL,
                from(g, g.location("bell").unwrap_or(g.camera.p), 0.27, 8.),
                1.,
            );
        }
        self.porter = ring;
        if !entering
            && g.director.flash_until > g.time()
            && g.director.flash_until > self.flash_until
        {
            let p = if depth == Depth::Platform {
                g.location("camera").unwrap_or(g.camera.p)
            } else {
                g.people[crate::journey::slot(&crate::journey::SCRIPT.keeper)].pos
            };
            mix.emit(SHUTTER, from(g, p, 0.48, 12.), 1.);
        }
        self.flash_until = g.director.flash_until;
        let stuck = g.set.film == crate::photograph::Film::Stalled;
        if !entering
            && stuck
            && !self.film_stuck
            && let Some(p) = g.film_site()
        {
            // Just the short mechanical catch, without the full shutter or wind.
            mix.emit(
                &SHUTTER[..SHUTTER.len().min(1440)],
                from(g, p, 0.32, 8.),
                0.67,
            );
        }
        self.film_stuck = stuck;
        if !self.departed && g.set.departure > 0. {
            mix.emit(RAIL, vec2(0.24, 0.34), 1.);
        }
        self.departed = g.set.departure > 0.;
        if !entering && !self.safe_opened && g.safe_opened {
            let pos = g.safe_position().unwrap_or(g.camera.p);
            mix.emit(score::SAFE_BREACH, from(g, pos, 0.56, 15.), 1.);
        }
        self.safe_opened = g.safe_opened;
        let trip = g.excursion.as_ref();
        let body = trip.map_or(&g.body, |e| &e.body);
        if entering || self.projecting != trip.is_some() {
            self.step = body.steps();
        }
        for (step, tread) in (self.step..).zip(body.since(self.step)) {
            let (level, speed) = if tread.landing {
                (0.25, 0.78)
            } else {
                (0.117 * tread.weight, 0.9 + 0.032 * tread.speed as f64)
            };
            // Each foot lands on its own side of the head.
            let level = vec2(1. - 0.1 * tread.side, 1. + 0.1 * tread.side) * level;
            if trip.is_some_and(|e| e.wet()) {
                // A short, tapered splash sampled at a different offset per foot.
                let start = (step as usize % 4) * 11288;
                mix.emit(&WATER[start..start + 12960], level * 1.83, speed * 1.24);
            } else {
                let mat = surface::classify(g, g.viewpoint().p);
                mix.emit_surface(STEPS[step as usize % 4], level, speed, mat, step);
            }
        }
        self.step = body.steps();
        self.projecting = trip.is_some();
        let pressure = g.pressure_sound();
        mix.body = self.body.sense(g, body, entering, pressure.0);
        let mut hunters = [Voice::default(); 2];
        let mut nearest = 4.6;
        let mut heard = None;
        let dancing = g.director.live() && g.director.current.as_ref().is_some_and(|r| r.duet());
        for (i, a) in g.people.iter().enumerate() {
            if !g.alive(i) || a.frozen() {
                continue;
            }
            let foot = (a.travel * 1.34).floor() as i32;
            if !entering && foot != self.shoe[i] && a.gait > 0.4 {
                let distance = a.pos.distance(g.viewpoint().p);
                let clip = (foot.wrapping_add(i as i32)).rem_euclid(4) as usize;
                if a.hunter.is_some() {
                    if distance < 10. {
                        pressure::step(g, &mut hunters, i, clip, pressure.0);
                    }
                } else if distance < nearest {
                    nearest = distance;
                    heard = Some((a.pos, clip));
                }
            }
            self.shoe[i] = foot;
            if a.gesture == Gesture::Piano && a.seated > 0.37 && a.intent.station(&g.mood).is_some()
            {
                mix.piano = from(g, a.pos, 0.45, 8.);
            }
        }
        if let Some((p, i)) = heard {
            let mat = surface::classify(g, p);
            mix.emit_surface(
                STEPS[i],
                from(g, p, 0.047, 2.4),
                0.86 + 0.046 * i as f64,
                mat,
                i as u32 ^ g.step_no,
            );
        }
        if dancing {
            mix.piano = from(g, g.director.current.as_ref().unwrap().center, 0.42, 10.);
        }
        // An ensemble is audible only in a populated reception. Keep the
        // hush after an incident for as long as witnesses are reacting.
        let shocked = g.people.iter().enumerate().any(|(i, p)| {
            g.alive(i) && !p.frozen() && p.reaction.is_some_and(|r| r.witnessed || r.loud)
        });
        if g.mood.fire || g.hunted() || shocked {
            mix.piano = Vec2::ZERO;
        }
        if g.set.room().is_none() && !g.mood.fire && !shocked {
            let (count, center) = g
                .people
                .iter()
                .enumerate()
                .filter(|(i, a)| {
                    g.alive(*i) && !a.frozen() && a.pos.distance_squared(g.viewpoint().p) < 144.
                })
                .fold((0_u32, Vec2::ZERO), |(n, p), (_, a)| (n + 1, p + a.pos));
            if count >= 3 {
                let gain =
                    if dancing { 0.033 } else { 0.081 } * ((count - 2) as f32 * 0.12).min(1.);
                mix.room = from(g, center / count as f32, gain, 10.);
            }
        }
        self.pressure
            .hear(g, &mut mix, entering, pressure, g.brass_contact());
        mix.score = score::direct(g, pressure.0, shocked, mix.piano.length_squared() > 1e-4);
        for v in hunters {
            if !v.clip.is_empty() {
                mix.emit(v.clip, v.gain, v.speed);
            }
        }
        self.impacts.hear(g, &mut mix, entering);
        self.cues.hear(g, &mut mix, entering);
        mix.world = self.world.sense(g, &mix.acoustics, entering, shocked);
        if mix.flow > 0. {
            let placed = g
                .mood
                .props
                .iter()
                .filter(|p| matches!(p.asset.as_str(), "fountain" | "waterfall"))
                .map(|p| p.at());
            let built = g
                .set
                .room()
                .into_iter()
                .flat_map(|r| &r.props)
                .filter(|p| matches!(p.kind.as_str(), "waterfall" | "fountain"))
                .map(|p| vec2(p.at[0], p.at[2]));
            if let Some(e) = trip {
                mix.water = Vec2::splat(e.shore() * 0.14 * mix.flow.min(1.) as f32);
            } else if let Some(wet) = placed.chain(built).min_by(|a, b| {
                a.distance_squared(g.camera.p)
                    .total_cmp(&b.distance_squared(g.camera.p))
            }) {
                mix.water = from(g, wet, 0.183, 3.87) * mix.flow.min(1.) as f32;
            }
        }
        mix
    }
}

struct Mixer {
    playing: [Voice; 24],
    gunfire: cadence::Gunfire,
    next: usize,
    water: Voice,
    piano: Voice,
    target: [Vec2; 3],
    lounge: [Voice; 2],
    score: score::ScoreBus,
    acoustics: acoustics::AcousticsBus,
    body: body::BodyBus,
    world: world::WorldBus,
    sample_rate: f32,
    master: f32,
    dt: f64,
    time_scale: f64,
}
impl Mixer {
    fn new(rate: u32) -> Self {
        Self {
            playing: [Voice::default(); 24],
            gunfire: Default::default(),
            next: 0,
            water: Voice::new(WATER, Vec2::ZERO, 1.),
            piano: Voice::new(PIANO, Vec2::ZERO, 1.),
            target: [Vec2::ZERO; 3],
            lounge: [
                Voice::new(ROOM, Vec2::ZERO, 1.),
                Voice {
                    cursor: RATE * 5.75,
                    ..Voice::new(ROOM, Vec2::ZERO, 1.)
                },
            ],
            score: score::ScoreBus::new(rate),
            acoustics: acoustics::AcousticsBus::new(rate),
            body: body::BodyBus::new(rate),
            world: world::WorldBus::new(rate),
            sample_rate: rate.max(8_000) as f32,
            master: 0.,
            dt: RATE / rate as f64,
            time_scale: 1.,
        }
    }
    fn clear_effects(&mut self) {
        self.playing.fill(Voice::default());
        self.gunfire = Default::default();
        self.score.reset_filter();
        self.acoustics.reset();
        self.body.reset();
        self.world.reset();
    }
    fn update(&mut self, m: Mix) {
        // Pause and resume can both happen before the callback next runs.
        if m.resumed {
            self.clear_effects();
        }
        self.target = [m.water, m.piano, m.room];
        self.score.update(m.score);
        self.acoustics.update(m.acoustics);
        self.body.update(m.body);
        self.world.update(m.world);
        self.time_scale = m.time_scale;
        self.water.speed = m.flow;
        if m.new_layer {
            // Drop queued attacks. Fade the old room on the device clock,
            // even when the new room runs at 5% speed.
            for v in &mut self.playing {
                if v.cursor == 0. {
                    *v = Voice::default();
                } else {
                    v.layer_tail = RELEASE as f32;
                }
            }
            self.gunfire.release();
            self.acoustics.reset();
            self.world.on_layer_change();
        }
        self.gunfire.push(m.rounds);
        for voice in m.effects.into_iter().filter(|v| !v.clip.is_empty()) {
            // Short, frequent steps and cases should reuse finished slots
            // before cutting across a longer reaction.
            if !self.playing[self.next].clip.is_empty()
                && let Some(i) = self.playing.iter().position(|v| v.clip.is_empty())
            {
                self.next = i;
            }
            self.playing[self.next] = voice;
            self.next = (self.next + 1) % self.playing.len();
        }
    }
    fn render<T: SizedSample + FromSample<f32>>(
        &mut self,
        out: &mut [T],
        channels: usize,
        on: bool,
    ) {
        // Rate changes affect voices already in flight. Mute and pan still
        // respond at the device rate, including in the slowest dream.
        let fade = self.dt as f32;
        let dt = self.dt * self.time_scale;
        if !on {
            self.gunfire.release();
            if self.master == 0. {
                self.clear_effects();
                out.fill(T::from_sample(0.));
                return;
            }
        }
        for frame in out.chunks_exact_mut(channels) {
            self.master =
                (self.master + if on { fade * 0.003 } else { -fade * 0.004 }).clamp(0., 1.);
            let mut sum = Vec2::ZERO;
            if self.master > 0. {
                self.water.gain += (self.target[0] - self.water.gain) * fade * 0.00065;
                self.piano.gain += (self.target[1] - self.piano.gain) * fade * 0.000105;
                if self.water.gain.length_squared() > 1e-8 {
                    sum += self.water.gain * self.water.sample(dt, true);
                }
                if self.piano.gain.length_squared() > 1e-8 {
                    sum += self.piano.gain * self.piano.sample(dt, true);
                }
                for (voice, pan) in self.lounge.iter_mut().zip([vec2(1., 0.23), vec2(0.23, 1.)]) {
                    let rate = if self.target[2] == Vec2::ZERO {
                        0.0018
                    } else {
                        0.00028
                    };
                    voice.gain += (self.target[2] * pan - voice.gain) * fade * rate;
                    if voice.gain.length_squared() > 1e-9 {
                        sum += voice.gain * voice.sample(dt, true);
                    }
                }
                sum += self.score.sample(fade, dt, self.time_scale);
                let mut foley = Vec2::ZERO;
                for v in &mut self.playing {
                    if !v.clip.is_empty() {
                        let mut gain = v.gain;
                        if v.layer_tail > 0. {
                            v.layer_tail -= fade;
                            if v.layer_tail <= 0. {
                                *v = Voice::default();
                                continue;
                            }
                            gain *= v.layer_tail / RELEASE as f32;
                        }
                        let raw = v.sample(dt, false);
                        let shaped = v.surface.process(raw, self.sample_rate);
                        foley += gain * shaped;
                    }
                }
                let shots = self.gunfire.sample(dt);
                let (world_dry, world_wet) = self.world.sample(fade, self.time_scale);
                let reverb = self.acoustics.process(
                    foley + shots * 0.22 + world_wet,
                    fade,
                    self.time_scale,
                );
                let embodied = self.body.sample(fade, self.time_scale);
                sum += foley + shots + reverb + embodied + world_dry;
                sum *= self.master;
            }
            // Overlapping reports and landings can exceed the old hard clip.
            // A linked soft knee keeps their stereo image and tends to 0.94.
            let peak = sum.abs().max_element();
            let value = if peak > 0.76 {
                let over = peak - 0.76;
                sum * ((0.76 + 0.18 * over / (0.18 + over)) / peak)
            } else {
                sum
            };
            if channels == 1 {
                frame[0] = T::from_sample((value.x + value.y) * 0.5);
            } else {
                frame[0] = T::from_sample(value.x);
                frame[1] = T::from_sample(value.y);
                frame[2..].fill(T::from_sample(0.));
            }
        }
        if !on && self.master == 0. {
            self.clear_effects();
        }
    }
}

struct Output {
    live: Arc<AtomicBool>,
    tx: SyncSender<Mix>,
    _hold: mpsc::Sender<()>,
}
fn play(
    device: &cpal::Device,
    config: cpal::SupportedStreamConfig,
    rx: Receiver<Mix>,
    live: Arc<AtomicBool>,
) -> Result<cpal::Stream> {
    fn start<T: SizedSample + FromSample<f32>>(
        device: &cpal::Device,
        config: cpal::StreamConfig,
        rx: Receiver<Mix>,
        live: Arc<AtomicBool>,
    ) -> Result<cpal::Stream> {
        let channels = config.channels as usize;
        let mut mixer = Mixer::new(config.sample_rate);
        let stream = device.build_output_stream(
            config,
            move |data: &mut [T], _| {
                for message in rx.try_iter().take(16) {
                    mixer.update(message);
                }
                mixer.render(data, channels, live.load(Ordering::Relaxed));
            },
            |e| eprintln!("Game audio stopped. {e}"),
            None,
        )?;
        stream.play()?;
        Ok(stream)
    }
    match config.sample_format() {
        SampleFormat::F32 => start::<f32>(device, config.into(), rx, live),
        SampleFormat::F64 => start::<f64>(device, config.into(), rx, live),
        SampleFormat::I16 => start::<i16>(device, config.into(), rx, live),
        SampleFormat::I32 => start::<i32>(device, config.into(), rx, live),
        SampleFormat::U16 => start::<u16>(device, config.into(), rx, live),
        fmt => bail!("Unsupported speaker format {fmt:?}"),
    }
}
impl Output {
    fn open() -> Self {
        let live = Arc::new(AtomicBool::new(false));
        let on = live.clone();
        let (tx, rx) = mpsc::sync_channel(16);
        let (_hold, done) = mpsc::channel();
        std::thread::spawn(move || {
            let open = || -> Result<_> {
                let d = cpal::default_host()
                    .default_output_device()
                    .context("No speaker available")?;
                play(&d, d.default_output_config()?, rx, on)
            };
            match open() {
                Ok(stream) => {
                    let _ = done.recv();
                    drop(stream);
                }
                Err(e) => eprintln!("Audio unavailable. {e}"),
            }
        });
        Self { live, tx, _hold }
    }
}

pub struct Audio {
    output: Option<Output>,
    listener: Listener,
    muted: bool,
}
impl Audio {
    pub fn new() -> Self {
        Self {
            output: None,
            listener: Listener::default(),
            muted: std::env::var_os("VOWS_MUTE").is_some(),
        }
    }
    pub fn reset(&mut self) {
        self.output = None;
        self.listener = Listener::default();
    }
    pub fn silence(&mut self) {
        self.listener.pressure = Default::default();
        self.listener.impacts.reset();
        self.listener.cues.reset();
        self.listener.body.reset();
        self.listener.world.reset();
        if let Some(out) = &self.output {
            out.live.store(false, Ordering::Relaxed);
        }
    }
    pub fn toggle(&mut self) -> bool {
        self.muted = !self.muted;
        if self.muted {
            self.silence();
        }
        self.muted
    }
    pub fn tick(&mut self, g: &Game) {
        if !g.started || g.r.outcome != 0 || matches!(g.mode, Mode::Notes(_) | Mode::Paused) {
            self.listener.activations = g.equipment.activations;
            self.listener.swing = g.equipment.swing_sound();
            self.silence();
            return;
        }
        let previous = (
            self.listener.last,
            self.listener.activations,
            self.listener.swing,
            self.listener.launch,
            self.listener.safe_opened,
            self.listener.pressure,
            self.listener.impacts,
            self.listener.cues,
            self.listener.body,
            self.listener.world,
        );
        let mut mix = self.listener.hear(g);
        if self.muted {
            return;
        }
        let out = self.output.get_or_insert_with(Output::open);
        mix.resumed = !out.live.load(Ordering::Relaxed);
        if out.tx.try_send(mix).is_err() {
            // Retry from simulation history, never block the game thread.
            (
                self.listener.last,
                self.listener.activations,
                self.listener.swing,
                self.listener.launch,
                self.listener.safe_opened,
                self.listener.pressure,
                self.listener.impacts,
                self.listener.cues,
                self.listener.body,
                self.listener.world,
            ) = previous;
            return;
        }
        out.live.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_gasps_once_only_after_seeing_someone_fall() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        let mut ear = Listener::default();
        let mut gasp = |g: &Game| ear.hear(g).effects.iter().any(|v| v.clip == STARTLE);
        assert!(!gasp(&g));
        g.startle_at(xz(g.camera.p, 1.3), true);
        g.advance(0.24);
        assert!(!gasp(&g));
        g.rule("kill('Julian')", 0).unwrap();
        assert!(!gasp(&g));
        g.advance(0.34);
        assert!(gasp(&g));
        assert!(!gasp(&g));
        assert!(
            !Listener::default()
                .hear(&g)
                .effects
                .iter()
                .any(|v| v.clip == STARTLE)
        );
    }

    #[test]
    fn scene_audio_tracks_movement_and_focus_without_an_output_device() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        let mut listener = Listener::default();
        let mut mixer = Mixer::new(48000);
        let mut buffer = [0_f32; 1600];
        let mut peak = 0_f32;
        let mut steps = 0;
        let mut music = 0;
        let mut recording = Vec::<u8>::new();
        for j in 0..600 {
            g.input.forward = if j < 65 { 1. } else { 0. };
            if j == 142 {
                g.jump();
            }
            g.tick();
            let mix = listener.hear(&g);
            if mix.piano.x > 0. {
                music += 1;
            }
            for v in mix.effects {
                if v.gain.x >= 0.11 && STEPS.contains(&v.clip) {
                    steps += 1;
                }
            }
            mixer.update(mix);
            mixer.render(&mut buffer, 2, true);
            for &x in &buffer {
                peak = peak.max(x.abs());
                recording.extend_from_slice(&((x * 32767.) as i16).to_le_bytes());
            }
        }
        assert!((2..=6).contains(&steps), "{steps} footfalls");
        assert!(music > 90, "pianist not heard");
        assert!((0.05..0.9).contains(&peak), "unsafe or silent mix {peak}");
        if let Some(path) = std::env::var_os("VOWS_MIX_CHECK") {
            std::fs::write(path, recording).unwrap();
        }
        for _ in 0..2 {
            mixer.render(&mut buffer, 2, false);
        }
        assert!(buffer.iter().all(|&n| n == 0.));
        let frozen = mixer.piano.cursor;
        let mut mono = [1_i16; 800];
        mixer.render(&mut mono, 1, false);
        assert_eq!(mixer.piano.cursor, frozen);
        assert!(mono.iter().all(|&n| n == 0));
        mixer.render(&mut mono, 1, true);
        assert!(mono.iter().any(|&n| n != 0));

        let p = g.camera.p;
        g.camera.yaw = 0.;
        assert!(from(&g, p + Vec2::X, 1., 3.).y > from(&g, p - Vec2::X, 1., 3.).y);
        g.director.flash_until = g.time() + 0.2;
        assert!(listener.hear(&g).effects.iter().any(|v| v.clip == SHUTTER));
        assert!(!listener.hear(&g).effects.iter().any(|v| v.clip == SHUTTER));
    }

    #[test]
    fn wading_moves_the_listener_and_footsteps() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        let mut ear = Listener::default();
        ear.hear(&g);
        let body = g.camera.p;
        g.rule(
            "landscape({water:36,forest:0,town:0,rocks:0});roam(0,-55)",
            0,
        )
        .unwrap();
        assert!(g.excursion.as_ref().unwrap().wet());
        assert!(from(&g, body, 1., 5.).length() < 0.03);
        let m = ear.hear(&g);
        assert!(m.water.x > 0.1);
        g.input.forward = 1.;
        let mut splashes = 0;
        for _ in 0..72 {
            g.tick();
            splashes += ear
                .hear(&g)
                .effects
                .iter()
                .filter(|v| v.clip.len() == 12960)
                .count();
        }
        assert!((2..=4).contains(&splashes), "{splashes} splashes");
        g.return_inside();
        assert!(from(&g, body, 1., 5.).length() > 1.);
    }

    #[test]
    fn dream_rate_updates_playing_voices_while_fades_use_real_time() {
        let mut g = Game::new(1737324).unwrap();
        let mut ear = Listener::default();
        let mut mixer = Mixer::new(24000);
        let mut buffer = [0_f32; 240];
        g.rule("timeScale(.25);w.gravity=.25", 0).unwrap();
        let mut mix = ear.hear(&g);
        mix.water = Vec2::ONE;
        mix.emit(SHUTTER, Vec2::ONE, 1.);
        mixer.update(mix);
        mixer.render(&mut buffer, 1, true);
        assert_eq!(mixer.playing[0].cursor, 60.);
        assert_eq!(mixer.water.cursor, 30.);
        assert!((mixer.master - 0.72).abs() < 1e-4);
        g.rule("timeScale(2)", 0).unwrap();
        mixer.update(ear.hear(&g));
        mixer.render(&mut buffer, 1, true);
        assert_eq!(mixer.playing[0].cursor, 540.);
        assert_eq!(mixer.water.cursor, 270.);
    }

    #[test]
    fn audio_follows_gravity_and_depth() {
        let mut g = Game::new(1737324).unwrap();
        g.enable_frame();
        g.start();
        let mut listener = Listener::default();
        g.camera.p = g.hotel.fountains[0] + Vec2::X * 2.;
        let original = listener.hear(&g);
        assert!(original.water.x > 0.);
        g.mood.gravity = 0.;
        assert_eq!(listener.hear(&g).water, Vec2::ZERO);
        g.camera.p = g.people[0].pos + Vec2::Y * 1.7;
        g.camera.yaw = 0.;
        g.enter_dream().unwrap();
        let entry = listener.hear(&g);
        assert!(entry.effects.iter().any(|v| v.clip == BELL && v.speed < 0.));
        assert_eq!(entry.water, Vec2::ZERO);
        g.set.departure = 0.02;
        assert!(listener.hear(&g).effects.iter().any(|v| v.clip == RAIL));
        assert!(!listener.hear(&g).effects.iter().any(|v| v.clip == RAIL));
    }

    #[test]
    fn frozen_startled_guest_does_not_duck_piano_or_room() {
        let mut g = Game::new(1737324).unwrap();
        g.automatic = false;
        g.start();
        g.camera.p = Vec2::ZERO;
        // Gather several calm guests within earshot and startle Julian alone.
        for (i, person) in g.people.iter_mut().take(5).enumerate() {
            person.pos = vec2(i as f32 * 0.9 - 1.8, -1.5);
            person.reaction = None;
        }
        g.people[1].pos = vec2(0., -1.5);
        g.startle_at(glam::vec3(0., 1.4, -1.0), true);
        assert!(g.people[1].reaction.is_some_and(|r| r.loud));
        for (i, person) in g.people.iter_mut().enumerate() {
            if i != 1 {
                person.reaction = None;
            }
        }
        let mut ear = Listener::default();
        let _ = ear.hear(&g);
        let ducked = ear.hear(&g);
        assert_eq!(
            ducked.room,
            Vec2::ZERO,
            "live startled guest should duck room"
        );
        assert_eq!(
            ducked.piano,
            Vec2::ZERO,
            "live startled guest should duck piano"
        );

        // Freezing the only startled guest restores ambient room audio.
        g.rule("stasis('Julian', true)", 1).unwrap();
        assert!(g.people[1].frozen() && g.people[1].reaction.is_some_and(|r| r.loud));
        let restored = ear.hear(&g);
        assert_ne!(
            restored.room,
            Vec2::ZERO,
            "frozen startled guest must not permanently duck room audio"
        );
    }

    #[test]
    fn spatial_acoustics_surface_foley_and_embodied_audio_stay_finite_and_bounded() {
        let mut g = Game::new(1737324).unwrap();
        g.enable_frame();
        g.start();
        let mut ear = Listener::default();
        let mut mixer = Mixer::new(48_000);
        mixer.master = 1.0;
        let mut buf = [0.0_f32; 1600];
        let mut peak = 0.0_f32;

        // Walk & sprint across ballroom carpet/marble, suites corridor, and garden terrace.
        for (phase, pos, sprint, tension) in [
            (0, vec2(0.0, 0.5), true, 0),
            (1, vec2(5.5, 0.5), true, crate::vigilance::HUNT),
            (2, vec2(17.0, 0.0), false, crate::vigilance::WATCH),
            (3, vec2(0.0, -13.0), true, 0),
        ] {
            g.camera.p = pos;
            g.input.forward = 1.0;
            g.input.sprint = sprint;
            g.r.tension = tension;
            for tick in 0..45 {
                g.tick();
                let mut mix = ear.hear(&g);
                if tick == 10 {
                    mix.emit(score::SAFE_BREACH, Vec2::splat(0.42), 1.0);
                }
                if phase == 1 && tick == 20 {
                    mix.emit(CLATTER, vec2(0.35, 0.45), 1.0);
                }
                mixer.update(mix);
                mixer.render(&mut buf, 2, true);
                for &s in &buf {
                    assert!(s.is_finite(), "non-finite sample in phase {phase}");
                    assert!(s.abs() <= 1.0, "clipped sample {s} in phase {phase}");
                    peak = peak.max(s.abs());
                }
            }
        }
        assert!(peak > 0.08 && peak <= 0.96, "unexpected peak {peak}");

        // Transition into a slow-motion dream layer and verify clean finite headroom.
        let mut dream = Game::new(1737324).unwrap();
        dream.enable_frame();
        dream.start();
        dream.camera.p = dream.people[0].pos + Vec2::Y * 1.7;
        dream.enter_dream().unwrap();
        dream.mood.time_scale = 0.35;
        for _ in 0..30 {
            dream.tick();
            mixer.update(ear.hear(&dream));
            mixer.render(&mut buf, 2, true);
            for &s in &buf {
                assert!(s.is_finite() && s.abs() <= 1.0);
            }
        }

        // Mute / pause drains completely to exact zero.
        for _ in 0..4 {
            mixer.render(&mut buf, 2, false);
        }
        assert!(buf.iter().all(|&s| s == 0.0));
    }
}
