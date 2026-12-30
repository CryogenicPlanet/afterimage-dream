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
use glam::{Vec2, vec2};
use std::{
    f32::consts::PI,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
};

type Clip = &'static [u8];
mod tools;
const RATE: f64 = 24000.;
const STEPS: [Clip; 4] = [
    include_bytes!("../audio/step1.pcm"),
    include_bytes!("../audio/step2.pcm"),
    include_bytes!("../audio/step3.pcm"),
    include_bytes!("../audio/step4.pcm"),
];
const SHUTTER: Clip = include_bytes!("../audio/shutter.pcm");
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
            sample * (i as f32 / 62.).min(1.) * ((n - i) as f32 / 650.).min(1.)
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Mix {
    piano: Vec2,
    water: Vec2,
    flow: f64,
    time_scale: f64,
    effects: [Voice; 6],
}
impl Mix {
    fn emit(&mut self, clip: Clip, gain: Vec2, speed: f64) {
        if let Some(v) = self.effects.iter_mut().find(|v| v.clip.is_empty()) {
            *v = Voice::new(clip, gain, speed);
        }
    }
}

/// One ear never drops out completely, even at a hard pan. Suppress
/// sound through partitions and doors, using the same boxes as sight.
fn from(g: &Game, p: Vec2, level: f32, reach: f32) -> Vec2 {
    let eye = g.viewpoint();
    let diff = p - eye.p;
    let pan = diff.normalize_or_zero().dot((-heading(eye.yaw)).perp()) * 0.8;
    let a = xz(eye.p, eye.eye);
    let b = xz(p, 1.32);
    let occluded = g
        .nav
        .solids
        .iter()
        .any(|s| s.crosses(a, b) && !s.crosses(b, b));
    let distance2 = if g.excursion.is_some() {
        a.distance_squared(b)
    } else {
        diff.length_squared()
    };
    let gain = level * if occluded { 0.24 } else { 1. } / (1. + distance2 / (reach * reach));
    vec2((1. - pan).sqrt(), (1. + pan).sqrt()) * gain
}

struct Listener {
    last: Option<Depth>,
    activations: u32,
    flash_until: f32,
    film_stuck: bool,
    porter: bool,
    departed: bool,
    step: i32,
    airborne: bool,
    projecting: bool,
    shoe: [i32; CAST],
}
impl Default for Listener {
    fn default() -> Self {
        Self {
            last: None,
            activations: 0,
            flash_until: -1.,
            film_stuck: false,
            porter: false,
            departed: false,
            step: 0,
            airborne: false,
            projecting: false,
            shoe: [0; CAST],
        }
    }
}
impl Listener {
    fn hear(&mut self, g: &Game) -> Mix {
        let depth = g.set.depth;
        let entering = self.last != Some(depth);
        let mut mix = Mix {
            flow: g.mood.gravity.sqrt() as f64,
            time_scale: g.mood.time_scale,
            ..Default::default()
        };
        if entering && let Some(prev) = self.last {
            mix.emit(
                BELL,
                Vec2::splat(0.13),
                if depth as i32 > prev as i32 {
                    -0.73
                } else {
                    0.68
                },
            );
        }
        // A click persists across frames, but the sound starts once.
        // Entering a suspended room must not replay its previous action.
        if !entering && self.activations != g.equipment.activations {
            tools::sound(&mut mix, &g.equipment);
        }
        self.activations = g.equipment.activations;
        self.last = Some(depth);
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
        let trip = g.excursion.as_ref();
        let (step, feet) = trip.map_or(((g.stride / PI + 0.65) as i32, g.feet), |e| {
            (e.foot(), e.feet)
        });
        if !entering
            && self.projecting == trip.is_some()
            && feet == 0.
            && (step != self.step || self.airborne)
        {
            let (level, speed) = if self.airborne {
                (0.25, 0.78)
            } else if g.input.sprint {
                (0.175, 1.08)
            } else {
                (0.117, 0.96)
            };
            if trip.is_some_and(|e| e.wet()) {
                // A short, tapered splash sampled at a different offset per foot.
                let start = (step as usize % 4) * 11288;
                mix.emit(
                    &WATER[start..start + 12960],
                    Vec2::splat(level * 1.83),
                    speed * 1.24,
                );
            } else {
                mix.emit(STEPS[step as usize % 4], Vec2::splat(level), speed);
            }
        }
        self.step = step;
        self.airborne = feet > 0.;
        self.projecting = trip.is_some();
        let mut nearest = 4.6;
        let mut heard = None;
        let dancing = g.director.live() && g.director.current.as_ref().is_some_and(|r| r.duet());
        for (i, a) in g.people.iter().enumerate() {
            if !g.alive(i) {
                continue;
            }
            let foot = (a.travel * 1.34).floor() as i32;
            let distance = a.pos.distance(g.viewpoint().p);
            if !entering && foot != self.shoe[i] && a.gait > 0.4 && distance < nearest {
                nearest = distance;
                heard = Some((
                    a.pos,
                    (foot.wrapping_add(i as i32)).rem_euclid(4) as usize,
                    a.hunter.is_some(),
                ));
            }
            self.shoe[i] = foot;
            if a.gesture == Gesture::Piano && a.seated > 0.37 && a.intent.station(&g.mood).is_some()
            {
                mix.piano = from(g, a.pos, 0.45, 8.);
            }
        }
        if let Some((p, i, hunt)) = heard {
            mix.emit(
                STEPS[i],
                from(g, p, if hunt { 0.14 } else { 0.047 }, 2.4),
                0.86 + 0.046 * i as f64,
            );
        }
        if dancing {
            mix.piano = from(g, g.director.current.as_ref().unwrap().center, 0.42, 10.);
        }
        if g.mood.fire || g.hunted() {
            mix.piano = Vec2::ZERO;
        }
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
    playing: [Voice; 16],
    next: usize,
    water: Voice,
    piano: Voice,
    target: [Vec2; 2],
    master: f32,
    dt: f64,
    time_scale: f64,
}
impl Mixer {
    fn new(rate: u32) -> Self {
        Self {
            playing: [Voice::default(); 16],
            next: 0,
            water: Voice::new(WATER, Vec2::ZERO, 1.),
            piano: Voice::new(PIANO, Vec2::ZERO, 1.),
            target: [Vec2::ZERO; 2],
            master: 0.,
            dt: RATE / rate as f64,
            time_scale: 1.,
        }
    }
    fn update(&mut self, m: Mix) {
        self.target = [m.water, m.piano];
        self.time_scale = m.time_scale;
        self.water.speed = m.flow;
        for voice in m.effects.into_iter().filter(|v| !v.clip.is_empty()) {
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
        if !on && self.master == 0. {
            out.fill(T::from_sample(0.));
            return;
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
                for v in &mut self.playing {
                    if !v.clip.is_empty() {
                        sum += v.gain * v.sample(dt, false);
                    }
                }
                sum *= self.master;
            }
            let value = sum.clamp(Vec2::splat(-0.94), Vec2::splat(0.94));
            if channels == 1 {
                frame[0] = T::from_sample((value.x + value.y) * 0.5);
            } else {
                frame[0] = T::from_sample(value.x);
                frame[1] = T::from_sample(value.y);
                frame[2..].fill(T::from_sample(0.));
            }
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
    pub fn silence(&self) {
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
            self.silence();
            return;
        }
        let mix = self.listener.hear(g);
        if self.muted {
            return;
        }
        let out = self.output.get_or_insert_with(Output::open);
        let _ = out.tx.try_send(mix);
        out.live.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
