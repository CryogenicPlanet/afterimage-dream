//! Short non-musical transients generated once at the mixer sample rate.
//! The output thread only ever receives immutable PCM and a gain.
use super::{Game, Listener, Mix, RATE, SHUTTER, shot, spatial};
use crate::equipment::Tool;
use glam::vec2;
use std::sync::LazyLock;

mod frost;

fn burst(seconds: f32, shape: impl FnMut(f32, f32, f32) -> f32) -> Vec<u8> {
    noise(0x0435_c720, seconds, shape)
}

pub(super) fn noise(
    mut rng: u32,
    seconds: f32,
    mut shape: impl FnMut(f32, f32, f32) -> f32,
) -> Vec<u8> {
    let mut low = 0.;
    let samples = (seconds * RATE as f32) as usize;
    let mut pcm = Vec::with_capacity(2 * samples);
    for i in 0..samples {
        rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
        let h = (rng as i32) as f32 / i32::MAX as f32;
        low += (h - low) * 0.17;
        let v = shape(i as f32 / RATE as f32, h - low, low);
        pcm.extend_from_slice(&((v.tanh() * 31700.) as i16).to_le_bytes());
    }
    pcm
}

static AIR: LazyLock<Vec<u8>> = LazyLock::new(|| {
    burst(0.23, |t, _, low| {
        let speed = (-((t - 0.083) * 20.).powi(2)).exp();
        low * speed
    })
});
const HAMMER_WINDUP: f32 = 0.107;
static STRIKE: LazyLock<Vec<u8>> = LazyLock::new(|| {
    burst(0.33, |t, high, low| {
        let pulse = (t - HAMMER_WINDUP).max(0.);
        if pulse == 0. {
            return 0.;
        }
        (2. * low + high) * (-pulse * 84.).exp()
            + (pulse * 1381.).sin() * (-pulse * 45.).exp()
            + 0.22 * (pulse * 11873.).sin() * (-pulse * 21.).exp()
    })
});
static SPRAY: LazyLock<Vec<u8>> = LazyLock::new(|| {
    burst(0.33, |t, high, low| {
        let valve = (t * 93.).min(1.) * (1. - ((t - 0.19) * 7.3).clamp(0., 1.));
        (high * 0.52 + low) * valve
    })
});

// The trigger, escaping gas and rolling ignition leave before impact.
// Pointed tools without a motor only get a short rush of air.
static ROCKET: LazyLock<Vec<u8>> = LazyLock::new(|| {
    let mut wash = shot::band(55., 475.);
    let mut jet = shot::band(1640., 7900.);
    burst(0.67, |t, high, low| {
        let wind = wash(high + low);
        let valve = (t * 760.).min(1.) * (-t * 142.).exp();
        let exhaust = (t * 36.).min(1.) * (-t * 7.6).exp();
        let body = (1090. * t / (1. + t * 4.)).sin() * (-t * 19.).exp();
        // Keep a turbulent, bright jet above the short low ignition.
        let plume = (t * 116.).min(1.) * (-t * 3.8 - 17. * t * t).exp();
        let hiss = jet(high + low) * (0.88 + 1.3 * wind.abs());
        (high * 0.98 + low * 1.65) * valve
            + body * 0.92
            + (5.1 * wind + low * 0.8) * exhaust
            + hiss * plume
    })
});

impl Listener {
    pub(super) fn frost_contact(&mut self, g: &Game, mix: &mut Mix, entering: bool) {
        // A front survives a layer change and can be replaced before it melts.
        let contact = g.world.snow.contact;
        let previous = self.frost_seed;
        self.frost_seed = contact.map(|c| c.seed);
        if !entering
            && let Some(c) = contact
            && previous != Some(c.seed)
            && (0.0..0.35).contains(&c.age)
            && c.origin.is_finite()
            && c.normal.is_finite()
        {
            let gain = spatial(g, c.origin + c.normal * 0.024, 0.74, 16.);
            let speed = 0.96 + 0.08 * crate::geometry::hash(c.seed as usize) as f64;
            mix.emit(&frost::ICE, gain, speed);
            // Tiny, brittle details can disappear when impact slows time.
            // Let the splinters fall in pitch more gently than the shell.
            let sparkle = g.mood.time_scale.sqrt().recip().clamp(0.75, 2.);
            mix.emit(&frost::SHARDS, gain * 0.49, speed * sparkle);
        }
    }
}

pub(super) fn launch(mix: &mut Mix, g: &Game, sound: crate::flight::LaunchSound) {
    use crate::flight::LaunchSound;
    let right = vec2(0.89, 1.);
    match sound {
        LaunchSound::Jet => mix.emit(&ROCKET, right * 0.59, 1.),
        LaunchSound::Orb => {
            mix.emit(&frost::ORB, right * 0.46, 1.);
            let wet = if g.excursion.is_some() { 0.034 } else { 0.18 };
            mix.emit(&frost::ECHO[0], vec2(wet, 0.), 1.);
            mix.emit(&frost::ECHO[1], vec2(0., wet), 1.);
        }
        LaunchSound::Air => mix.emit(&AIR, right * 0.39, 1.2),
    }
}

/// Loose seeds strike the shell twice, first on the outward stroke and
/// then more softly as the hand stops. Each impact excites a short rustle.
pub(super) fn rattle() -> &'static [u8] {
    static RATTLE: LazyLock<Vec<u8>> = LazyLock::new(|| {
        let mut shell = shot::band(850., 3700.);
        let mut teeth = shot::band(4400., 9800.);
        let mut grains = 0.;
        burst(0.28, move |t, high, low| {
            let pulse = |at: f32| (-((t - at) * 39.).powi(2)).exp();
            let density = pulse(0.067) + 0.68 * pulse(0.18);
            let n = high + low;
            grains *= 0.968;
            if n > 1. - 0.09 * density {
                grains += 0.85;
            }
            let impact = grains * n;
            shell(impact) * 1.8 + teeth(impact) * 1.4
        })
    });
    &RATTLE
}

pub(super) fn air() -> &'static [u8] {
    &AIR
}

pub(super) fn spray() -> &'static [u8] {
    &SPRAY
}

pub(super) fn impact() -> &'static [u8] {
    // The authored hammer clip includes the pause before impact.
    // A timed stroke has already spent those ticks winding up.
    &STRIKE[2 * (HAMMER_WINDUP * RATE as f32) as usize..]
}

impl Listener {
    pub(super) fn hear_swing(&mut self, g: &Game, mix: &mut Mix, entering: bool) {
        let now = g.equipment.swing_sound();
        if let Some((id, struck)) = now
            && !entering
            && now != self.swing
        {
            let right = vec2(0.89, 1.);
            if self.swing.is_none_or(|(prev, _)| prev != id) && !struck {
                mix.emit(&AIR, right * 0.39, 1.);
            }
            if struck {
                mix.emit(impact(), right * 0.35, 1.);
            }
        }
        self.swing = now;
    }
}

pub(super) fn sound(mix: &mut Mix, g: &Game) {
    let e = &g.equipment;
    let right = vec2(0.89, 1.);
    match e.tool {
        Some(Tool::Extinguisher) => mix.emit(&SPRAY, right * 0.29, 1.),
        Some(Tool::Hammer) => {
            mix.emit(&AIR, right * 0.38, 1.);
            if e.struck {
                mix.emit(&STRIKE, right * 0.34, 1.);
            }
        }
        _ => mix.emit(
            &SHUTTER[..SHUTTER.len().min(1610)],
            right * 0.17,
            if e.active { 1.23 } else { 0.87 },
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Game, Listener};

    #[test]
    fn ice_sounds_at_each_new_contact_and_stays_quiet_on_entry() {
        use crate::precipitation::Frost;
        use glam::{Vec2, Vec3, vec3};

        let mut g = Game::new(613998).unwrap();
        g.start();
        g.camera.p = Vec2::ZERO;
        g.camera.yaw = 0.;
        g.nav.solids.clear();
        let mut ear = Listener::default();
        let ice = |m: super::Mix| {
            m.effects
                .into_iter()
                .find(|v| v.clip == super::frost::ICE.as_slice())
        };
        assert!(ice(ear.hear(&g)).is_none());
        let mut hit = Frost {
            origin: vec3(2., 1., -3.),
            normal: Vec3::Y,
            age: 0.05,
            seed: 0,
        };
        g.world.snow.contact = Some(hit);
        let right = ice(ear.hear(&g)).unwrap();
        assert!(right.gain.y > right.gain.x);
        assert!(ice(ear.hear(&g)).is_none());

        // Entering a room with a live front primes the seed even at a young age.
        let mut returning = Listener::default();
        assert!(ice(returning.hear(&g)).is_none());
        assert!(ice(returning.hear(&g)).is_none());
        hit.seed = 1;
        hit.origin.x = -2.;
        g.world.snow.contact = Some(hit);
        let left = ice(returning.hear(&g)).unwrap();
        assert!(left.gain.x > left.gain.y);
        hit.seed = 2;
        hit.age = 1.;
        g.world.snow.contact = Some(hit);
        assert!(ice(returning.hear(&g)).is_none());
    }

    fn primed_launcher() -> (Game, Listener) {
        let mut g = Game::new(613998).unwrap();
        g.start();
        g.rule(
            r#"wield("Fuse",[rod("gold",[[0,0,0],[0,.18,0]],.014)],
                "inSeconds(1,`launch({trail:'jet'},'blast(hit)')`)")"#,
            0,
        )
        .unwrap();
        let mut ear = Listener::default();
        ear.hear(&g);
        g.use_equipment();
        (g, ear)
    }

    #[test]
    fn queued_launcher_sounds_at_release_once_without_another_click() {
        let (mut g, mut ear) = primed_launcher();
        let rocket = |m: super::Mix| {
            m.effects
                .iter()
                .filter(|v| v.clip == super::ROCKET.as_slice())
                .count()
        };
        assert_eq!(rocket(ear.hear(&g)), 0);
        for _ in 0..60 {
            g.tick();
        }
        assert_eq!(rocket(ear.hear(&g)), 1);
        assert_eq!(rocket(ear.hear(&g)), 0);
        assert_eq!(rocket(Listener::default().hear(&g)), 0);
        assert_eq!(g.equipment.activations, 1);
    }

    #[test]
    fn queued_launcher_and_replacement_sound_only_when_each_fires() {
        let clips = |m: super::Mix| {
            [super::ROCKET.as_slice(), super::SPRAY.as_slice()]
                .map(|clip| m.effects.iter().any(|v| v.clip == clip))
        };
        let (mut g, mut ear) = primed_launcher();
        g.rule("equip('extinguisher')", 0).unwrap();
        assert_eq!(clips(ear.hear(&g)), [false, false]);
        for _ in 0..60 {
            g.tick();
        }
        assert_eq!(clips(ear.hear(&g)), [false, false]);
        drop(g);

        // The rocket left just before the player switched and sprayed.
        let (mut g, mut ear) = primed_launcher();
        ear.hear(&g);
        for _ in 0..60 {
            g.tick();
        }
        g.rule("equip('extinguisher')", 0).unwrap();
        g.use_equipment();
        assert_eq!(clips(ear.hear(&g)), [true, true]);
        assert_eq!(clips(ear.hear(&g)), [false, false]);
    }

    #[test]
    fn strokes_have_a_drive_and_a_separate_once_only_impact() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        g.camera.p = glam::vec2(0., 4.);
        g.camera.pitch = 0.;
        g.camera.yaw = 0.;
        g.nav.solids.clear();
        g.nav
            .solids
            .push(crate::navigation::Solid::base(0., 3., 4., 3., 0.1));
        g.rule("wield('Club',[spindle([0,0,.2],[0,0,-.65],[['wood',0,1,.025]])],swing('chop',.7),{length:.91,grip:[0,0,.14],muzzle:[0,0,-.65]})",0).unwrap();
        let mut listener = Listener::default();
        let sample = |m: super::Mix| {
            (
                m.effects.iter().any(|v| v.clip == super::AIR.as_slice()),
                m.effects.iter().any(|v| v.clip == super::impact()),
            )
        };
        assert_eq!(sample(listener.hear(&g)), (false, false));
        g.use_equipment();
        for tick in 0..29 {
            assert_eq!(sample(listener.hear(&g)), (tick == 4, tick == 9), "{tick}");
            assert_eq!(sample(listener.hear(&g)), (false, false));
            assert_eq!(sample(Listener::default().hear(&g)), (false, false));
            g.cycle_equipment();
        }
        g.nav.solids.clear();
        g.camera.pitch = 1.18;
        g.cut_camera();
        assert!(matches!(g.sightline(1.5).contact, crate::contact::Hit::Air));
        g.use_equipment();
        for tick in 0..29 {
            assert_eq!(sample(listener.hear(&g)), (tick == 4, false), "{tick}");
            g.cycle_equipment();
        }
    }

    #[test]
    fn an_action_sounds_once_and_stowing_does_not_repeat_it() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        let mut listener = Listener::default();
        let plays = |m: super::Mix| m.effects.iter().any(|v| v.clip == super::SPRAY.as_slice());
        g.rule("equip('extinguisher')", 0).unwrap();
        assert!(!plays(listener.hear(&g)));
        g.use_equipment();
        assert!(plays(listener.hear(&g)));
        g.equipment.toggle();
        assert!(!plays(listener.hear(&g)));
    }
}
