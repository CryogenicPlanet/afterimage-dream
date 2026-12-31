//! Bake the report, vaulted returns and soft contacts once. The output
//! thread only plays immutable PCM at the current dream rate.
use super::{Game, Listener, Mix, RATE, Voice, from, spatial, tools::noise};
use crate::{geometry::hash, hand::report::Pulse};
use glam::{Vec2, Vec3, vec2};
use std::{
    f32::consts::TAU,
    sync::{LazyLock, OnceLock},
};

// Two low-pass stages soften the edge. Lose the DC and subsonic drift
// without ringing at a fixed frequency when the pressure dies away.
pub(super) fn band(bottom: f32, top: f32) -> impl FnMut(f32) -> f32 {
    let pole = |hz: f32| 1. - (-TAU * hz / RATE as f32).exp();
    let (lo, hi) = (pole(bottom), pole(top));
    let (mut a, mut b, mut base) = (0., 0., 0.);
    move |x| {
        a += hi * (x - a);
        b += hi * (a - b);
        base += lo * (b - base);
        b - base
    }
}

fn swell(t: f32, center: f32, width: f32) -> f32 {
    (-((t - center) / width).powi(2)).exp()
}

// Keep the revolver's report. Braced weapons cycle through independent
// pressure, lock and extraction transients, each with its own reflections.
static REPORTS: [OnceLock<[Vec<u8>; 3]>; 9] = [const { OnceLock::new() }; 9];

fn bake(index: usize) -> [Vec<u8>; 3] {
    let variation = |i: usize| {
        if index == 0 {
            0.
        } else {
            hash(index * 11 + i) - 0.5
        }
    };
    let mut pressure = band(33., 157. + 79. * variation(1));
    let cycle = 0.058 + 0.019 * variation(2);
    let rim = TAU * (3580. + 1020. * variation(3));
    let crack = 0.0038 + 0.0018 * variation(4);
    let weight = 1. + 0.23 * variation(5);
    let seed = 0x0435_c720 + index as u32 * 0x31793;
    let dry = noise(seed, 0.41, |t, hi, lo| {
        let lock = |s: f32| {
            (hi + 0.72 * (s * 12741.).sin() + 0.42 * (s * 22683.).sin()) * (-s * 315.).exp()
        };
        let mut v = lock(t);
        if t >= cycle {
            let s = t - cycle;
            v += 0.31 * lock(s);
            // Brass catching the ejector, not a predicted floor collision.
            if index != 0 {
                v += 0.18 * ((rim * s).sin() + 0.57 * (1.69 * rim * s).sin()) * (-s * 68.).exp();
            }
        }
        let s = t - crack;
        if s > 0. {
            let front = TAU * (69. * s + 1.16 * (1. - (-144. * s).exp()));
            v += 2.35 * hi * (-s * 139.).exp()
                + 3.12 * lo * (-s * 37.).exp()
                + 1.36 * front.sin() * (-s * 39.).exp()
                + 14. * pressure(hi + lo) * (-s / (0.074 * weight)).exp();
        }
        v
    });
    let [left, right] = returns(&dry);
    [dry, left, right]
}

static BOOM_ROOM: LazyLock<[Vec<u8>; 2]> = LazyLock::new(|| returns(&BOOM));

pub(super) fn returns(source: &[u8]) -> [Vec<u8>; 2] {
    let pcm = source.as_chunks::<2>().0;
    // Stone gallery, ceiling and far wall. Each path passes only once.
    // The dense field behind them loses high frequencies first. Use
    // independent noise per ear so a mono downmix has no periodic nulls.
    [(0x7712, [457, 889, 1573]), (0x3a89, [621, 1101, 1787])].map(|(seed, taps)| {
        let mut bounce = band(180., 2960.);
        let mut vault = band(78., 550.);
        let mut air = band(460., 3150.);
        noise(seed, 1.4, |t, hi, lo| {
            let n = (t * RATE as f32).round() as usize;
            let tap = |delay| {
                n.checked_sub(delay)
                    .and_then(|i| pcm.get(i))
                    .map_or(0., |&v| i16::from_le_bytes(v) as f32 / 32768.)
            };
            let [a, b, c] = taps.map(tap);
            let early = bounce(0.79 * a - 0.58 * b + 0.43 * c);
            let s = (t - 0.032).max(0.);
            let late =
                3.8 * vault(lo) * (-s / 0.245).exp() + 0.91 * air(hi + lo) * (-s / 0.156).exp();
            early + late * (s / 0.036).min(1.)
        })
    })
}

pub(super) fn sound(g: &Game, count: u32, pulse: Pulse) -> [Voice; 3] {
    let index = if pulse.owner == 0 {
        0
    } else {
        1 + count as usize % 8
    };
    let [dry, left, right] = REPORTS[index].get_or_init(|| bake(index));
    let (speed, level) = if index == 0 {
        ([1.016, 1., 0.978, 1.029, 0.992][count as usize % 5], 1.)
    } else {
        let pitch = hash(count as usize) - 0.5;
        let weight = pulse.impulse.sqrt();
        (
            (1.13 + 0.087 * pitch - 0.18 * (weight - 1.)) as f64,
            (0.58 + 0.26 * weight) * (0.94 + 0.12 * hash(count.wrapping_add(73) as usize)),
        )
    };
    let wet = if g.excursion.is_some() { 0.051 } else { 0.31 } * level;
    [
        Voice::new(dry, vec2(0.52, 0.59) * level, speed),
        Voice::new(left, vec2(wet, 0.), speed),
        Voice::new(right, vec2(0., wet), speed),
    ]
}

// The grain of moving fabric changes as seams and folds catch.
fn fabric(top: f32) -> impl FnMut(f32) -> f32 {
    let mut weave = band(230., top);
    let mut drag = band(15., 58.);
    move |x| weave(x) * (0.31 + (24. * drag(x).abs()).min(1.44))
}

static BOOM: LazyLock<Vec<u8>> = LazyLock::new(|| {
    let mut wave = band(25., 115.);
    let mut rubble = band(90., 880.);
    noise(0xe8aa, 1.14, |t, hi, lo| {
        // An abrupt leading edge and a falling pressure wave precede the rubble.
        let front = (TAU * (52. * t + 2.6 * (1. - (-69. * t).exp()))).sin();
        let shock = (1.6 * front + 2.8 * lo) * (-t * 27.).exp() + 1.92 * hi * (-t * 71.).exp();
        let roll = 17. * wave(lo) * (-t / 0.18).exp() + 3.8 * rubble(lo) * (-t / 0.098).exp();
        shock + (t / 0.018).min(1.) * roll
    })
});
static DEBRIS: LazyLock<Vec<u8>> = LazyLock::new(|| {
    let mut chip = band(380., 3450.);
    let mut stone = band(115., 690.);
    // Irregular little impacts inside the rolling wash of masonry.
    let (mut grit, mut chunks) = (0., 0.);
    noise(0x59cf, 1.2, |t, hi, lo| {
        let x = hi + lo;
        grit = if x > 0.9975 { 1. } else { grit * 0.976 };
        chunks = if x < -0.9989 { 1. } else { chunks * 0.995 };
        let shower = (1. - (-26. * (t - 0.071).max(0.)).exp()) * (-t / 0.48).exp();
        shower
            * (0.38 + swell(t, 0.244, 0.114) + 0.76 * swell(t, 0.697, 0.16))
            * (chip(x) * (0.24 + 3.1 * grit) + stone(lo) * (0.47 + 6.5 * chunks))
    })
});

pub(crate) fn burst(mix: &mut Mix, g: &Game, origin: Vec3, radius: f32, fractured: bool) {
    if !origin.is_finite() || !radius.is_finite() || radius <= 0. {
        return;
    }
    let scale = (radius / 12.).min(1.).sqrt();
    let gain = spatial(g, origin, 0.60 + 0.20 * scale, 5. + 14. * scale);
    let speed = 1.16 - 0.46 * scale as f64;
    mix.emit(&BOOM, gain, speed);
    let wet = gain * if g.excursion.is_some() { 0.12 } else { 0.64 };
    mix.emit(&BOOM_ROOM[0], vec2(wet.x, 0.), speed);
    mix.emit(&BOOM_ROOM[1], vec2(0., wet.y), speed);
    if fractured {
        mix.emit(&DEBRIS, gain * 0.51, 0.45 + 0.56 * speed);
    }
}

static CLOTH: LazyLock<Vec<u8>> = LazyLock::new(|| {
    let mut folds = fabric(2150.);
    noise(0x6da2, 0.42, |t, hi, lo| {
        folds(hi + lo)
            * (2.1 * swell(t, 0.028, 0.008)
                + 0.68 * swell(t, 0.118, 0.047)
                + 0.34 * swell(t, 0.253, 0.064))
    })
});

// A single, non-periodic compression and release, followed by the
// broadband weight of the landing and a few quieter folds of fabric.
fn carpet(seed: u32, width: f32, decay: f32) -> Vec<u8> {
    let mut pile = band(36., 0.57 / width);
    let mut folds = fabric(1060.);
    noise(seed, 11. * decay, |t, _, lo| {
        let x = t / width - 3.;
        let pressure = (1. - x * x) * (-0.5 * x * x).exp();
        let body = pile(lo) * (t / 0.023).min(1.) * (-t / decay).exp();
        let t = t * 0.062 / decay;
        let roll = 1.53 * swell(t, 0.015, 0.009)
            + 0.76 * swell(t, 0.058, 0.027)
            + 0.54 * swell(t, 0.164, 0.061)
            + 0.27 * swell(t, 0.289, 0.043)
            + 0.19 * swell(t, 0.455, 0.095);
        1.31 * pressure + 16. * body + folds(lo) * roll
    })
}
static KNEE: LazyLock<Vec<u8>> = LazyLock::new(|| carpet(0xfad2, 0.0023, 0.037));
static FLOOR: LazyLock<Vec<u8>> = LazyLock::new(|| carpet(0xad87, 0.004, 0.062));

static SHUFFLE: LazyLock<Vec<u8>> = LazyLock::new(|| {
    let mut sole = band(85., 380.);
    let mut sleeve = fabric(1650.);
    noise(0x3c67, 0.51, |t, hi, lo| {
        let brush = 0.58 * swell(t, 0.036, 0.027)
            + 0.43 * swell(t, 0.079, 0.042)
            + 0.33 * swell(t, 0.187, 0.043)
            + 0.24 * swell(t, 0.264, 0.081);
        1.18 * sleeve(hi + lo) * brush
            + sole(lo) * (2.62 * swell(t, 0.078, 0.026) + 1.21 * swell(t, 0.21, 0.046))
    })
});

// Normalized phases of the skinned fall, independent of gravity or time scale.
const KNEE_PHASE: f32 = 0.32;
const BODY_PHASE: f32 = 0.48;

impl Listener {
    pub(super) fn contacts(&mut self, g: &Game, mix: &mut Mix, entering: bool, activated: bool) {
        let shot = activated && g.equipment.fires_round() && g.equipment.struck;
        let mut knee = Vec2::ZERO;
        let mut floor = Vec2::ZERO;
        let mut shuffle = Vec2::ZERO;
        let mut speed = 1.;
        // Never stack identical samples when a crowd moves on the same tick.
        let louder = |best: &mut Vec2, gain: Vec2| {
            if gain.length_squared() > best.length_squared() {
                *best = gain;
            }
        };
        for (i, a) in g.people.iter().enumerate() {
            let (down, phase) = self.falls[i];
            self.falls[i] = (a.fallen, a.collapse);
            let loud = a.reaction.filter(|r| r.loud);
            let cover = loud.map_or(0., |r| r.cover);
            let (previous, raised) = self.guarding[i];
            // Arm on a rise, keep it armed on a held pose, and release
            // exactly once even when several audio ticks share a pose.
            let lowering = cover < previous;
            let lift = cover > previous && loud.is_some_and(|r| r.recoil > 0.1);
            self.guarding[i] = (cover, !entering && !lowering && (raised || lift));
            if entering || !g.set.present[i] {
                continue;
            }
            if !a.fallen {
                // Hands lower and weight shifts as the guest recovers. A
                // quiet glance, an interrupted pose or an empty room is silent.
                if raised
                    && lowering
                    && cover > 0.
                    && a.seated < 0.5
                    && a.pos.distance_squared(g.viewpoint().p) < 36.
                {
                    let gain = from(
                        g,
                        a.pos,
                        if a.hunter.is_some() { 0.069 } else { 0.159 },
                        3.5,
                    );
                    if gain.length_squared() > shuffle.length_squared() {
                        shuffle = gain;
                        speed = 0.88 + (i % 5) as f64 * 0.058;
                    }
                }
                continue;
            }
            if shot && !down {
                mix.emit(&CLOTH, spatial(g, a.cloth(), 0.28, 5.), 1.);
            }
            if phase >= a.collapse {
                continue;
            }
            // Match each cue to the solved landing, including sideways
            // falls where the hip reaches the floor before the knees.
            let (kneel, land) =
                a.strike
                    .as_ref()
                    .filter(|s| s.active())
                    .map_or((KNEE_PHASE, BODY_PHASE), |s| {
                        let [knee, hip, chest] = s.contact_phases();
                        if knee < hip {
                            (knee, hip)
                        } else {
                            (hip, chest)
                        }
                    });
            if phase < kneel && a.collapse >= kneel {
                let p = a.strike_centers().map_or_else(|| a.cloth(), |c| c[1]);
                louder(&mut knee, spatial(g, p, 0.21, 5.));
            }
            if phase < land && a.collapse >= land {
                louder(&mut floor, spatial(g, a.cloth(), 0.41, 5.6));
            }
        }
        if knee != Vec2::ZERO {
            mix.emit(&KNEE, knee, 1.);
        }
        if floor != Vec2::ZERO {
            mix.emit(&FLOOR, floor, 1.);
        }
        if shuffle != Vec2::ZERO {
            mix.emit(&SHUFFLE, shuffle, speed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Game, Listener, Mix, Mixer, Vec2};
    use glam::vec2;

    fn aisle() -> Game {
        let mut g = Game::new(613998).unwrap();
        g.start();
        g.automatic = false;
        g.camera.p = vec2(0., 2.);
        g.camera.pitch = -0.12;
        for a in &mut g.people {
            a.pos = vec2(7., -2.2);
        }
        g.people[1].pos = Vec2::ZERO;
        g.rule("equip('pistol')", 0).unwrap();
        g
    }
    fn voices(m: Mix) -> usize {
        m.effects.iter().filter(|v| !v.clip.is_empty()).count() + 3 * m.rounds.len()
    }

    #[test]
    fn the_report_is_separate_from_the_guest_and_floor_contacts() {
        let mut g = aisle();
        let mut ear = Listener::default();
        ear.hear(&g);
        g.camera.pitch = 1.;
        g.use_equipment();
        assert!(g.alive(1));
        assert_eq!(voices(ear.hear(&g)), 3);
        assert_eq!(voices(ear.hear(&g)), 0);
        for _ in 0..18 {
            g.equipment.tick();
        }
        g.camera.pitch = -0.12;
        g.use_equipment();
        assert!(g.people[1].fallen);
        assert_eq!(voices(ear.hear(&g)), 4);
        g.equipment.toggle();
        assert_eq!(voices(ear.hear(&g)), 0);

        let [knee, hip, chest] = g.people[1].strike.unwrap().contact_phases();
        let (first, last) = if knee < hip {
            (knee, hip)
        } else {
            (hip, chest)
        };
        g.people[1].collapse = first - 0.001;
        assert_eq!(voices(ear.hear(&g)), 0);
        g.people[1].collapse = first + 0.001;
        let knee = ear.hear(&g);
        assert_eq!(voices(knee), 1);
        g.people[1].collapse = last - 0.001;
        assert_eq!(voices(ear.hear(&g)), 0);
        g.camera.p.x = 1.;
        g.people[1].collapse = last + 0.001;
        let floor = ear.hear(&g);
        assert_eq!(voices(floor), 1);
        assert!(floor.effects[0].gain.length() > knee.effects[0].gain.length());
        assert!(floor.effects[0].gain.x > floor.effects[0].gain.y);
        assert_eq!(voices(ear.hear(&g)), 0);
        assert_eq!(voices(Listener::default().hear(&g)), 0);
        g.people[1].fallen = false;
        g.people[1].collapse = 0.15;
        assert_eq!(voices(ear.hear(&g)), 0);
    }

    #[test]
    fn a_held_guard_shifts_once_and_breathing_does_not_retrigger_it() {
        let mut g = aisle();
        let mut ear = Listener::default();
        ear.hear(&g);
        g.people[1].seated = 0.;
        g.startle_at(glam::vec3(0., 1.5, 1.), true);
        let mut pose = |cover, recoil| {
            let r = g.people[1].reaction.as_mut().unwrap();
            r.cover = cover;
            r.recoil = recoil;
            let m = ear.hear(&g);
            m.effects
                .iter()
                .filter(|v| v.clip == super::SHUFFLE.as_slice())
                .count()
        };
        assert_eq!(pose(0.32, 0.7), 0);
        assert_eq!(pose(0.91, 0.), 0);
        assert_eq!(pose(0.91, 0.), 0);
        assert_eq!(pose(0.89, 0.), 1);
        assert_eq!(pose(0.89, 0.), 0);
        assert_eq!(pose(0.86, 0.), 0);
        assert_eq!(pose(0.91, 0.), 0);
        assert_eq!(pose(0.89, 0.), 0);
    }

    #[test]
    fn a_fracture_adds_debris_at_the_attenuated_source() {
        let mut g = aisle();
        g.nav.solids.clear();
        let boom = |g: &Game, p, radius, broken| {
            let mut m = Mix::default();
            super::burst(&mut m, g, p, radius, broken);
            m
        };
        let p = glam::vec3(1., 1., 0.);
        let intact = boom(&g, p, 3., false);
        let broken = boom(&g, p, 3., true);
        assert_eq!((voices(intact), voices(broken)), (3, 4));
        assert_eq!(broken.effects[3].clip, super::DEBRIS.as_slice());
        let direct = intact.effects[0];
        assert!(direct.gain.y > direct.gain.x);
        assert!(boom(&g, p, 9., false).effects[0].speed < direct.speed);
        let far = boom(&g, p * 18., 3., false);
        assert!(far.effects[0].gain.length() < direct.gain.length() * 0.5);
        g.nav
            .solids
            .push(crate::navigation::Solid::base(0.5, 1., 4., 3., 0.12));
        let blocked = boom(&g, p, 3., true);
        for i in 0..4 {
            assert!((blocked.effects[i].gain - broken.effects[i].gain * 0.24).length() < 1e-5);
        }
        assert_eq!(voices(boom(&g, p, 0., true)), 0);
    }

    #[test]
    fn a_new_layer_fades_the_old_room_before_the_bell_finishes() {
        let mut g = Game::new(1737324).unwrap();
        g.enable_frame();
        g.start();
        g.camera.p = g.people[0].pos + Vec2::Y * 1.7;
        g.camera.yaw = 0.;
        let mut ear = Listener::default();
        let mut mixer = Mixer::new(24000);
        ear.hear(&g);
        g.rule("equip('pistol')", 0).unwrap();
        g.camera.pitch = 1.;
        g.use_equipment();
        g.camera.pitch = 0.;
        mixer.update(ear.hear(&g));
        let mut audio = [0_f32; 2400];
        mixer.render(&mut audio, 2, true);
        assert_eq!(mixer.gunfire.len(), 1);
        g.enter_dream().unwrap();
        mixer.update(ear.hear(&g));
        mixer.render(&mut audio, 2, true);
        assert_eq!(mixer.gunfire.len(), 0);
        assert!(mixer.playing.iter().any(|v| v.clip == super::super::BELL));
    }

    #[test]
    fn overlapping_hits_have_a_stereo_decay_and_headroom_at_recoil_cadence() {
        let mut g = aisle();
        let mut ear = Listener::default();
        ear.hear(&g);
        g.use_equipment();
        let hit = ear.hear(&g);
        let mut mixer = Mixer::new(48000);
        let mut block = [0_f32; 1600];
        let (mut peak, mut side, mut tail) = (0_f32, 0., 0.);
        let start = std::time::Instant::now();
        for tick in 0..180 {
            // Start with one isolated report. Then line up repeated close
            // hits with the floor impulses of earlier guests.
            let mut mix = Mix {
                time_scale: 1.,
                ..Default::default()
            };
            if tick == 6 || (tick >= 82 && (tick - 82) % 16 == 0) {
                mix = hit;
            }
            if tick >= 107 && (tick - 107) % 16 == 0 {
                mix.emit(&super::KNEE, Vec2::splat(0.21), 1.);
            }
            if tick >= 120 && (tick - 120) % 16 == 0 {
                mix.emit(&super::FLOOR, Vec2::splat(0.41), 1.);
            }
            mixer.update(mix);
            mixer.render(&mut block, 2, true);
            for &[l, r] in block.as_chunks::<2>().0 {
                peak = peak.max(l.abs()).max(r.abs());
                if (60..72).contains(&tick) {
                    side += (l - r).powi(2);
                    tail += l * l + r * r;
                }
            }
        }
        eprintln!(
            "3 s of stereo at 48 kHz in {:?}, peak {peak}",
            start.elapsed()
        );
        assert!((0.5..0.93).contains(&peak), "peak {peak}");
        assert!(
            tail > 0.005 && side > tail * 0.2,
            "tail {tail}, side {side}"
        );
    }
}
