//! A narrowing breath, then the shell fractures into a spreading front.
//! The slivers share one precomputed voice, even during a long slow-motion hit.
use super::{RATE, noise, shot};
use crate::geometry::hash;
use std::{f32::consts::TAU, sync::LazyLock};

pub(super) static ORB: LazyLock<Vec<u8>> = LazyLock::new(|| {
    let (mut rush, mut throat) = (0., 0.);
    let mut mist = shot::band(1350., 6300.);
    let mut flecks = crystals(31, 0.61);
    noise(0x0b7a_1291, 0.61, |t, high, low| {
        let draw = (-((t - 0.038) / 0.026).powi(2)).exp();
        rush += (low - rush) * (0.075 + 0.47 * draw);
        throat += (rush - throat) * 0.042;
        let s = (t - 0.036).max(0.);
        let pressure = (TAU * (79. * s + 2.85 * (1. - (-94. * s).exp()))).sin();
        // Tiny flecks in moving air foreshadow the shell breaking.
        let air = mist(high + low) * (0.62 + 1.6 * throat.abs());
        let glint = flecks.next().unwrap() * (t * 14.).min(1.);
        draw * (2.65 * (rush - throat) + 0.11 * high)
            + (s * 610.).min(1.)
                * (0.89 * pressure * (-s * 34.).exp()
                    + (2.8 * rush + 0.46 * low) * (-s * 11.).exp()
                    + air * (-s * 7.4).exp()
                    + glint * 0.34)
    })
});

pub(super) static ECHO: LazyLock<[Vec<u8>; 2]> = LazyLock::new(|| shot::returns(&ORB));

// A few early clusters then widely spaced skittering chips.
fn crystals(count: usize, duration: f32) -> impl Iterator<Item = f32> {
    let mut shards = vec![0.; (duration * RATE as f32) as usize];
    for i in 0..count {
        let r = |k: usize| hash((i + count) * 5 + k);
        let start = 0.005 + (duration - 0.18) * r(0).powi(2);
        let freq = 3300. + 4600. * r(1);
        let decay = 0.0013 + 0.014 * r(2).powi(2);
        let amp = (0.16 + 0.43 * r(3).powi(2)) * (-1.29 * start).exp();
        let overtone = 1.19 + 0.24 * r(4);
        let offset = (start * RATE as f32) as usize;
        for (n, v) in shards[offset..]
            .iter_mut()
            .take((6. * decay * RATE as f32) as usize)
            .enumerate()
        {
            let t = n as f32 / RATE as f32;
            let phase = TAU * freq * t * (1. - 0.009 * t / decay);
            *v += amp * (-t / decay).exp() * (phase.sin() + 0.54 * (phase * overtone).sin());
        }
    }
    shards.into_iter()
}

pub(super) static SHARDS: LazyLock<Vec<u8>> = LazyLock::new(|| {
    const TAIL: f32 = 1.64;
    let mut chips = crystals(162, TAIL);
    let mut split = 0.;
    noise(0x71ce_88a1, TAIL, |t, high, low| {
        split = if high + low > 0.994 {
            1.
        } else {
            split * 0.973
        };
        chips.next().unwrap() + 0.86 * split * high * (-t * 1.87).exp()
    })
});

pub(super) static ICE: LazyLock<Vec<u8>> = LazyLock::new(|| {
    let mut drift = 0.;
    let mut breath = shot::band(410., 5900.);
    noise(0x1ce7_8811, 1.44, |t, high, low| {
        let stress = TAU * (238. * t + 5.7 * (1. - (-131. * t).exp()));
        let snap =
            (high * 1.28 + 2.7 * low) * (-t * 81.).exp() + 1.65 * stress.sin() * (-t * 49.).exp();
        drift += (low - drift) * 0.043;
        let front = (1. - (-t * 19.).exp())
            * (-t * 2.63).exp()
            * (1. + 0.94 * (-((t - 0.58) / 0.211).powi(2)).exp());
        let whisper = (0.28 + 0.68 * drift.abs()) * (breath(high) + (low - drift));
        snap + front * whisper
    })
});
