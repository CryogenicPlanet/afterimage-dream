//! Short non-musical transients generated once at the mixer sample rate.
//! The output thread only ever receives immutable PCM and a gain.
use super::{Mix, RATE, SHUTTER};
use crate::equipment::{Equipment, Tool};
use glam::vec2;
use std::sync::LazyLock;

fn burst(seconds: f32, shape: impl Fn(f32, f32, f32) -> f32) -> Vec<u8> {
    let mut rng = 0x0435_c720_u32;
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

static SHOT: LazyLock<Vec<u8>> = LazyLock::new(|| {
    burst(0.64, |t, hi, lo| {
        let crack = hi * 2.18 * (-t * 93.).exp();
        let body = (t * 710. - t * t * 2300.).sin() * (-t * 36.).exp();
        let mut tail = 2.8 * (-t * 12.).exp();
        for delay in [0.043, 0.068, 0.125, 0.166] {
            if t > delay {
                tail += 0.94 * (-(t - delay) * 31.).exp();
            }
        }
        crack + body + lo * tail
    })
});
static AIR: LazyLock<Vec<u8>> = LazyLock::new(|| {
    burst(0.23, |t, _, low| {
        let speed = (-((t - 0.083) * 20.).powi(2)).exp();
        low * speed
    })
});
static STRIKE: LazyLock<Vec<u8>> = LazyLock::new(|| {
    burst(0.33, |t, high, low| {
        let pulse = (t - 0.107).max(0.);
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

pub(super) fn sound(mix: &mut Mix, e: &Equipment) {
    let right = vec2(0.89, 1.);
    match e.tool {
        Some(Tool::Pistol) => mix.emit(&SHOT, right * 0.41, 1.),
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
