//! The room falls quiet around the listener. Only actual ground travel
//! and physical contacts make the approaching crowd audible.
use super::{Game, INTAKE, Mix, Mode, STEPS, Voice, from, shot::band, spatial, tools::noise, xz};
use crate::geometry::hash;
use glam::Vec2;
use std::{f32::consts::TAU, sync::LazyLock};

fn swell(t: f32, center: f32, width: f32) -> f32 {
    (-((t - center) / width).powi(2)).exp()
}

// A warning drags a sleeve and a shoe. A blow loads the body much
// faster, compressing the jacket before the player shifts their weight.
fn touch(hard: bool) -> Vec<u8> {
    let mut cloth = band(460., if hard { 2410. } else { 1800. });
    let mut grain = band(12., 48.);
    let mut weight = band(38., 176.);
    let mut sole = Voice::new(STEPS[if hard { 2 } else { 3 }], Vec2::ONE, 0.85);
    noise(if hard { 0x912a } else { 0x711c }, 0.54, |t, hi, lo| {
        let x = hi + lo;
        let sleeve = cloth(x) * (0.52 + (grain(x).abs() * 23.).min(1.));
        let body = weight(lo);
        let shoe = if t > 0.064 {
            sole.sample(1., false)
        } else {
            0.
        };
        if hard {
            let d = (t - 0.011) / 0.0027;
            let compression = (1. - d * d) * (-0.5 * d * d).exp();
            1.17 * compression
                + 9.5 * body * (-t * 28.).exp()
                + sleeve * (1.74 * swell(t, 0.017, 0.009) + 0.53 * swell(t, 0.131, 0.058))
                + 0.29 * shoe
        } else {
            body * 2.7 * swell(t, 0.068, 0.054)
                + sleeve
                    * (0.72 * swell(t, 0.038, 0.026)
                        + 0.94 * swell(t, 0.127, 0.051)
                        + 0.41 * swell(t, 0.293, 0.084))
                + 0.43 * shoe
        }
    })
}
static SHOVE: LazyLock<Vec<u8>> = LazyLock::new(|| touch(false));
static STRIKE: LazyLock<Vec<u8>> = LazyLock::new(|| touch(true));

// The rim and the base chatter against the same hard surface within
// milliseconds. Only the simulated contact can start the sound.
static BRASS: LazyLock<Vec<u8>> = LazyLock::new(|| {
    noise(0x4b2d, 0.18, |t, hi, lo| {
        let tap = |s: f32| {
            if s <= 0. {
                return 0.;
            }
            let ring = |hz: f32, loss: f32| (TAU * hz * s).sin() * (-loss * s).exp();
            (hi * 0.68 + lo * 1.38) * (-s * 340.).exp()
                + 0.35 * ring(2760., 56.)
                + 0.23 * ring(3062., 54.)
                + 0.37 * ring(4433., 41.)
                + 0.27 * ring(5920., 78.)
                + 0.18 * ring(7132., 107.)
        };
        tap(t - 0.003) + 0.52 * tap(t - 0.018) + 0.24 * tap(t - 0.043)
    })
});

fn focus(g: &Game) -> f32 {
    if matches!(g.mode, Mode::Chat(_)) {
        0.48
    } else {
        1.
    }
}

// The nearest guest does not mask a pursuer. Keep the loudest actual
// footfall on each side, accounting for obstructions before comparing.
pub(super) fn step(g: &Game, shoes: &mut [Voice; 2], i: usize, clip: usize, level: f32) {
    let a = &g.people[i];
    let gain = spatial(
        g,
        xz(a.pos, a.floor + 0.06),
        (0.105 + 0.061 * level) * a.gait * focus(g),
        3.45,
    );
    let shoe = &mut shoes[usize::from(gain.x < gain.y)];
    if gain.length_squared() > shoe.gain.length_squared() {
        // Trim the different amounts of lead-in on the existing shoe takes.
        let offset = [0, 4080, 3360, 2160][clip];
        let speed = 0.89 + 0.13 * hash(i) as f64 + 0.021 * clip as f64;
        *shoe = Voice::new(&STEPS[clip][offset..offset + 16800], gain, speed);
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Pressure {
    contact: Option<u64>,
    brass: Option<u64>,
    winded: bool,
    ready: bool,
}

impl Pressure {
    pub(super) fn hear(
        &mut self,
        g: &Game,
        mix: &mut Mix,
        entering: bool,
        (level, contact): (f32, Option<(u64, Vec2, bool)>),
        brass: Option<(u64, Vec2)>,
    ) {
        // Keep the existing fire and witness silences. The local pressure
        // is already smoothed, so the unshocked room can return with it.
        mix.room *= 10_f32.powf(-0.96 * level);
        if entering || !self.ready {
            self.contact = contact.map(|c| c.0);
            self.brass = brass.map(|c| c.0);
            self.winded = false;
            self.ready = true;
            return;
        }
        if let Some((id, p, hard)) = contact
            && self.contact.replace(id) != Some(id)
            && p.is_finite()
        {
            let (clip, gain) = if hard {
                (&*STRIKE, 0.255)
            } else {
                (&*SHOVE, 0.176)
            };
            mix.emit(
                clip,
                from(g, p, gain * focus(g), 3.5),
                0.95 + 0.1 * hash(id as usize) as f64,
            );
        }
        if let Some((id, p)) = brass
            && self.brass.replace(id) != Some(id)
            && p.is_finite()
        {
            mix.emit(
                &BRASS,
                from(g, p, 0.083 * focus(g), 2.95),
                0.94 + 0.12 * hash(id as usize) as f64,
            );
        }
        // Cross the entire band before another breath can be heard.
        self.winded |= level >= 0.7;
        if self.winded && level < 0.3 {
            self.winded = false;
            // Just the first breath of the room recording, close and centered.
            mix.emit(&INTAKE[..33600], Vec2::splat(0.19 * focus(g)), 0.9);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Listener, Mixer};
    use super::*;

    fn room() -> Game {
        let mut g = Game::new(613998).unwrap();
        g.start();
        g.camera.p = Vec2::ZERO;
        g.camera.yaw = 0.;
        g.nav.solids.clear();
        g
    }

    #[test]
    fn contact_and_case_have_independent_serials_and_prime_on_entry() {
        let g = room();
        let mut ear = Pressure::default();
        let mut listen = |entering, contact, brass| {
            let mut mix = Mix::default();
            ear.hear(&g, &mut mix, entering, (0.5, contact), brass);
            mix.effects
                .into_iter()
                .filter(|v| !v.clip.is_empty())
                .collect::<Vec<_>>()
        };
        let shove = Some((0, Vec2::NEG_X, false));
        let casing = Some((0, Vec2::X));
        assert!(listen(true, None, None).is_empty());
        let both = listen(false, shove, casing);
        assert_eq!(both.len(), 2);
        assert_eq!(both[0].clip, SHOVE.as_slice());
        assert!(both[0].gain.x > both[0].gain.y);
        assert_eq!(both[1].clip, BRASS.as_slice());
        assert!(both[1].gain.y > both[1].gain.x);
        assert!(listen(false, shove, casing).is_empty());
        assert!(listen(false, None, None).is_empty());
        assert!(listen(false, shove, casing).is_empty());
        let hit = Some((1, Vec2::X, true));
        let strike = listen(false, hit, casing);
        assert_eq!(strike.len(), 1);
        assert_eq!(strike[0].clip, STRIKE.as_slice());
        assert!(strike[0].gain.y > both[0].gain.x);
        assert!(listen(true, shove, casing).is_empty());
        assert!(listen(false, shove, casing).is_empty());
        assert_eq!(listen(false, hit, Some((1, Vec2::X))).len(), 2);
    }

    #[test]
    fn the_room_hushes_gradually_and_one_breath_follows_a_chase() {
        let g = room();
        let mut ear = Pressure::default();
        let mut hear = |level| {
            let mut mix = Mix {
                room: Vec2::ONE,
                ..Default::default()
            };
            ear.hear(&g, &mut mix, false, (level, None), None);
            (mix.room.x, !mix.effects[0].clip.is_empty())
        };
        assert_eq!(hear(0.), (1., false));
        let watch = hear(0.22).0;
        let warn = hear(0.5).0;
        let chase = hear(0.8).0;
        let mob = hear(1.).0;
        assert!(1. > watch && watch > warn && warn > chase && chase > mob && mob > 0.);
        assert!(!hear(0.47).1);
        assert!(hear(0.24).1);
        assert!(!hear(0.43).1);
        assert_eq!(hear(0.), (1., false));
    }

    #[test]
    fn hunters_follow_travel_and_walls_even_beside_a_closer_guest() {
        let mut g = room();
        let mut ear = Listener::default();
        g.people[0].hunter = Some(Default::default());
        g.people[0].pos = Vec2::NEG_X * 6.;
        g.people[1].pos = Vec2::X;
        for a in &mut g.people[..2] {
            a.gait = 1.;
            a.floor = 0.;
            a.travel = 0.;
        }
        ear.hear(&g);
        let mut step = |g: &Game| {
            ear.hear(g)
                .effects
                .into_iter()
                .find(|v| v.gain.x > v.gain.y)
        };
        g.people[0].travel = 1.;
        g.people[1].travel = 1.;
        let far = step(&g).unwrap();
        assert!(step(&g).is_none());
        g.people[0].pos = Vec2::NEG_X * 1.4;
        g.people[0].travel = 2.;
        let near = step(&g).unwrap();
        assert!(near.gain.x > 2. * far.gain.x);
        g.nav
            .solids
            .push(crate::navigation::Solid::base(-0.7, 0., 0.1, 3., 3.));
        g.people[0].travel = 3.;
        assert!(step(&g).unwrap().gain.x < near.gain.x * 0.3);
        g.people[0].gait = 0.;
        g.people[0].travel = 4.;
        assert!(step(&g).is_none());
    }

    #[test]
    fn layer_and_pause_leave_no_delayed_contact_even_in_slow_time() {
        let mut mix = Mix {
            time_scale: 1.,
            ..Default::default()
        };
        mix.emit(&SHOVE, Vec2::splat(0.18), 1.);
        for layer in [false, true] {
            let mut mixer = Mixer::new(48000);
            mixer.update(mix);
            let mut block = [0_f32; 4800];
            mixer.render(&mut block, 2, true);
            assert!(block.iter().any(|v| v.abs() > 0.005));
            mixer.update(Mix {
                new_layer: layer,
                time_scale: 0.05,
                ..Default::default()
            });
            mixer.render(&mut block, 2, layer);
            mixer.render(&mut block, 2, true);
            assert!(block.iter().all(|&v| v == 0.), "layer={layer}");
        }
    }
}
