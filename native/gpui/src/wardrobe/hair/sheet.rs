//! The strands inside a lock, drawn once at load. Red is the character of each
//! strand, green its height among its neighbours, blue which side of its own
//! bundle it lies on and alpha its coverage.
use super::{Lock, Rng, smooth};
use rayon::prelude::*;
use std::f32::consts::TAU;

/// Columns across the sheet. A ribbon shows one of them.
pub const LOCKS: usize = 8;
const COLUMN: usize = 128;
const ROWS: usize = 512;

struct Texel {
    tone: f32,
    height: f32,
    turn: f32,
    alpha: f32,
}

fn column(lock: Lock) -> Vec<Texel> {
    // Strands, their width in texels, how far the shortest falls short of the
    // tip, how much they gather and how much they wander.
    let (count, width, short, gather, wander) = match lock {
        Lock::Dense => (150, 2.4, 0.10, 0.10, 2.0),
        Lock::Body => (92, 2.3, 0.26, 0.28, 3.0),
        Lock::Loose => (38, 2.0, 0.45, 0.30, 5.0),
        Lock::Ends => (72, 2.2, 0.42, 0.46, 4.0),
        Lock::Wisp => (15, 2.0, 0.60, 0.15, 6.0),
        Lock::Single => (4, 3.0, 0.30, 0.20, 7.0),
        Lock::Coil => (42, 2.3, 0.25, 0., 2.0),
        Lock::Frizz => (16, 2.0, 0.45, 0., 4.0),
    };
    let coiled = matches!(lock, Lock::Coil | Lock::Frizz);
    let mut r = Rng(lock as usize * 7919 + 13);
    let mut out: Vec<Texel> = (0..COLUMN * ROWS)
        .map(|_| Texel {
            tone: 0.5,
            height: 0.,
            turn: 0.5,
            alpha: 0.,
        })
        .collect();
    const EDGE: f32 = 5.;
    let span = COLUMN as f32 - 2. * EDGE;
    // Strands gather around a few centres.
    let centres = [r.span(0.18, 0.35), r.span(0.42, 0.58), r.span(0.66, 0.84)];
    // Hair clings together in bundles a few millimetres wide. They part soon
    // after the root and cross over one another.
    let bundles: Vec<_> = (0..if coiled { 3 } else { 4 })
        .map(|_| {
            (
                r.next(),
                r.next(),
                r.next() * TAU,
                r.span(0.6, 1.7),
                r.next(),
            )
        })
        .collect();
    for k in 0..count {
        let root = (k as f32 + r.next()) / count as f32;
        let goal = centres
            .iter()
            .copied()
            .min_by(|a, b| (a - root).abs().total_cmp(&(b - root).abs()))
            .unwrap_or(0.5);
        // Strands cling together in threes and tens, which still shows when
        // a single strand is far below a pixel.
        let group = |n: f32, salt: usize| {
            crate::geometry::hash((root * n) as usize * 31 + salt + lock as usize * 977)
        };
        let place = root * bundles.len() as f32;
        let bundle = bundles[place as usize];
        let off = place.fract() - 0.5;
        let height = 0.30 * r.next() + 0.42 * bundle.0 + 0.28 * group(27., 6);
        let tone = 0.42 * r.next() + 0.34 * bundle.1 + 0.24 * group(23., 8);
        let end = 1. - short * (0.45 * r.next().powf(0.8) + 0.55 * bundle.4);
        // Hairs leave the skin one by one, not along a line.
        let start = 0.14 * r.next();
        let (p0, p1, f0, f1) = (
            r.next() * TAU,
            r.next() * TAU,
            r.span(0.7, 1.6),
            r.span(2., 4.),
        );
        // The strands of one curl turn together.
        let (coil, coils) = (11. + 9. * bundle.4, 5.5 + 1.5 * bundle.3);
        for y in 0..ROWS {
            let v = (y as f32 + 0.5) / ROWS as f32;
            if v < start || v > end {
                continue;
            }
            let pull = gather * smooth(0.25, 1., v);
            let apart = smooth(0.06, 0.30, v);
            let pinch = if coiled { 0.75 } else { 0.55 };
            let squeezed = root - off * pinch * apart / bundles.len() as f32;
            let mut x = EDGE + span * (squeezed + (goal - squeezed) * pull);
            x += 7. * apart * (bundle.2 + v * bundle.3 * TAU).sin();
            x += wander * v * ((p0 + v * f0 * TAU).sin() + 0.35 * (p1 + v * f1 * TAU).sin());
            let mut near = 1.;
            if coiled {
                let turn = bundle.2 + 0.10 * p0 + v * coils * TAU;
                x += coil * turn.sin();
                near = 0.68 + 0.32 * turn.cos();
            }
            let taper = smooth(end, end - 0.16, v).sqrt();
            let half = 0.5 * width * (0.35 + 0.65 * taper * smooth(start - 0.02, start + 0.04, v));
            let (lo, hi) = (
                (x - half - 1.).floor() as i32,
                (x + half + 1.).ceil() as i32,
            );
            for c in lo.max(1)..hi.min(COLUMN as i32 - 1) {
                let off = (c as f32 + 0.5 - x).abs();
                let cover = (half + 0.5 - off).clamp(0., 1.) * taper.max(0.25);
                if cover <= 0. {
                    continue;
                }
                let texel = &mut out[y * COLUMN + c as usize];
                let round = 1. - 0.35 * (off / half.max(0.5)).min(1.).powi(2);
                let lift = height * round * near;
                if lift * cover > texel.height * 0.98 || texel.alpha < cover {
                    let own = (cover * 1.6).min(1.);
                    if lift > texel.height {
                        texel.tone += (tone - texel.tone) * own;
                        texel.height += (lift - texel.height) * own;
                        texel.turn += (0.5 + off - texel.turn) * own;
                    }
                }
                texel.alpha += (1. - texel.alpha) * cover;
            }
        }
    }
    out
}

/// Every level of the sheet, finest first, with the size of the finest.
pub fn sheet() -> ([u32; 2], u32, Vec<u8>) {
    const KINDS: [Lock; LOCKS] = [
        Lock::Dense,
        Lock::Body,
        Lock::Loose,
        Lock::Ends,
        Lock::Wisp,
        Lock::Single,
        Lock::Coil,
        Lock::Frizz,
    ];
    let columns: Vec<_> = KINDS.into_par_iter().map(column).collect();
    let (mut w, mut h) = (COLUMN * LOCKS, ROWS);
    // Carry colour multiplied by coverage, so bare gaps never tint a strand.
    let mut level: Vec<[f32; 4]> = (0..w * h)
        .map(|i| {
            let t = &columns[(i % w) / COLUMN][(i / w) * COLUMN + (i % w) % COLUMN];
            [t.tone, t.height, t.turn, 1.].map(|c| c * t.alpha)
        })
        .collect();
    let size = [w as u32, h as u32];
    let mut bytes = vec![];
    let mut levels = 0;
    loop {
        for &[tone, height, turn, alpha] in &level {
            let a = alpha.max(1e-4);
            bytes.extend([tone / a, height / a, turn / a, alpha].map(|c| (c * 255. + 0.5) as u8));
        }
        levels += 1;
        // Stop while a texel still belongs to a single column.
        if w == LOCKS * 4 {
            return (size, levels, bytes);
        }
        let (nw, nh) = (w / 2, (h / 2).max(1));
        level = (0..nw * nh)
            .map(|i| {
                let (x, y) = (2 * (i % nw), 2 * (i / nw));
                let mut sum = [0.; 4];
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let t = level[(y + dy).min(h - 1) * w + x + dx];
                    (0..4).for_each(|c| sum[c] += 0.25 * t[c]);
                }
                sum
            })
            .collect();
        (w, h) = (nw, nh);
    }
}
