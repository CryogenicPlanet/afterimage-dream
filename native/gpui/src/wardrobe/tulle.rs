//! The bride's veil. Two tiers of tulle hang from the comb in her hair and
//! fall against her head, her back, her skirt and whoever holds her. Nothing
//! in the dream depends on them, so they follow the clock of the picture.
use super::{BONES, PALETTE, SkinVertex, satin, smooth};
use crate::{data::xz, stage::View};
use dream_layers::Depth;
use glam::{Mat4, Vec2, Vec3, Vec3Swizzles, Vec4, Vec4Swizzles, vec3};
use std::ops::Range;

const COLS: usize = 12;
const ROWS: usize = 16;
const TIER: usize = COLS * ROWS;
pub(crate) const POINTS: usize = 2 * TIER;
/// The lower tier reaches the calf and the upper one the elbow.
const LENGTH: [f32; 2] = [1.30, 0.66];
/// Width of the cloth, all of it gathered into the comb.
const CLOTH: f32 = 1.55;
const TICK: f32 = 1. / 60.;

/// How finely the renderer draws each tier.
const ACROSS: usize = 120;
const DOWN: usize = 40;

pub(crate) struct Tulle {
    comb: [Vec3; COLS],
    scene: Option<u32>,
    time: f32,
    head: Mat4,
    now: [Vec3; POINTS],
    last: [Vec3; POINTS],
}

/// Everything around the veil at one moment.
struct Around<'a> {
    scene: u32,
    time: f32,
    gravity: f32,
    head: Mat4,
    skirt: Mat4,
    /// Unit spheres laid over the limbs near her.
    limbs: &'a [Mat4],
    air: &'a dyn Fn(Vec3) -> Vec3,
}

/// How the air moves near the bride: a draught, the wake of whoever walks
/// past, the garden, wings and blasts.
fn air(v: &View) -> impl Fn(Vec3) -> Vec3 {
    let bride = v.cast[0].pos;
    let walkers: Vec<_> = v.cast[1..]
        .iter()
        .zip(&v.present[1..])
        .filter(|(m, here)| **here && m.gait > 0.1 && m.pos.distance(bride) < 3.)
        .map(|(m, _)| (m.pos, 1.3 * m.gait * Vec2::from_angle(-m.yaw).perp()))
        .chain(v.wearer.map(|w| (w.eye.xz(), 1.3 * w.velocity)))
        .collect();
    let wings: Vec<_> = v.venue.dragons.iter().map(|d| xz(d.p, 2.4)).collect();
    let (blast, time, rain) = (v.radiance.0, v.time, v.rain);
    let garden = v.depth == Depth::Hotel;
    move |p| {
        let sway = 0.6 * time + 1.7 * p.x + 0.8 * p.y;
        let mut wind = vec3(sway.sin(), 0., (1.31 * sway + p.z).cos()) * 0.07;
        if garden && p.z < -8.4 {
            let gust = 0.5 + 0.5 * (0.7 * time + 0.9 * p.x).sin() * (0.23 * time).cos();
            wind += vec3(0.8, 0.1, 0.35) * (0.4 + 1.6 * gust) * (1. + 1.5 * rain);
        }
        for (at, speed) in &walkers {
            let near = (-at.distance_squared(p.xz()) / 0.35).exp();
            wind += xz(*speed, 0.) * near;
        }
        for at in &wings {
            let away = p - at;
            let beat = 0.6 + 0.4 * (4.2 * time).sin();
            wind += away.normalize_or_zero() * 9. * beat / (1. + away.length_squared() / 6.);
        }
        let away = p - blast.xyz();
        wind + away.normalize_or_zero() * blast.w / (0.4 + away.length_squared())
    }
}

/// Where across the cloth a column hangs, from -1 to 1.
fn across(col: usize) -> f32 {
    2. * col as f32 / (COLS - 1) as f32 - 1.
}
/// Length of cloth above a point. Rows are closer over the crown.
fn fall(tier: usize, row: usize, col: usize) -> f32 {
    let step = row as f32 / (ROWS - 1) as f32;
    LENGTH[tier] * step.powf(1.35) * (1. - 0.24 * across(col).powi(4))
}
/// How wide the cloth would stand from its gathers if it weighed nothing.
fn spread(length: f32) -> f32 {
    0.10 + 1.0 * (1. - (-length / 0.55).exp())
}

impl Tulle {
    /// Push the comb into the hair under her bun, wherever this style ends.
    pub fn new(vertices: &[SkinVertex]) -> Self {
        let skull = vec3(0., 1.60, 0.);
        let comb = std::array::from_fn(|col| {
            let out = vec3(0.55 * across(col), 0.30, -0.90).normalize();
            let mut hair: Vec<_> = vertices
                .iter()
                .map(|v| Vec3::from(v.pos) - skull)
                .filter(|p| p.dot(out) > 0.07 && p.reject_from(out).length() < 0.012)
                .map(|p| p.dot(out))
                .collect();
            hair.sort_by(f32::total_cmp);
            // A few strays stand off the rest.
            let reach = hair.get(hair.len() * 9 / 10).copied().unwrap_or(0.10);
            skull + out * (reach + 0.002)
        });
        Self {
            comb,
            scene: None,
            time: 0.,
            head: Mat4::IDENTITY,
            now: [Vec3::ZERO; POINTS],
            last: [Vec3::ZERO; POINTS],
        }
    }
    /// Fall for as long as the picture's clock has moved on, against the limbs
    /// around her, and return the points to draw.
    pub fn follow(&mut self, v: &View, bones: &[Mat4; PALETTE], limbs: &[Mat4]) -> Vec<Vec4> {
        self.advance(&Around {
            scene: v.scene_id,
            time: v.time,
            gravity: v.gravity,
            head: bones[26],
            skirt: bones[BONES],
            limbs,
            air: &air(v),
        });
        self.points(bones[26], v.time)
    }
    fn advance(&mut self, around: &Around) {
        let gap = around.time - self.time;
        let moved = self.head.w_axis.distance(around.head.w_axis);
        if self.scene != Some(around.scene) || !(0. ..0.5).contains(&gap) || moved > 0.6 {
            self.hang(around);
            return;
        }
        let ticks = (gap / TICK) as usize;
        let from = self.head;
        for i in 1..=ticks {
            let t = i as f32 / ticks as f32;
            self.head = from + (around.head - from) * t;
            self.time += TICK;
            self.tick(around);
        }
    }
    /// Let it fall from scratch behind somebody who has just come into view.
    fn hang(&mut self, around: &Around) {
        self.scene = Some(around.scene);
        self.time = around.time;
        self.head = around.head;
        for i in 0..POINTS {
            let (tier, row, col) = (i / TIER, i % TIER / COLS, i % COLS);
            let length = fall(tier, row, col);
            let side = 0.5 * spread(length) * across(col);
            let behind = 0.24 * (1. - (-5. * length).exp()) + 0.03 * tier as f32;
            let out = self.head.transform_vector3(vec3(side, 0., -behind));
            let pin = self.head.transform_point3(self.comb[col]);
            self.now[i] = pin + out.with_y(-length);
            self.last[i] = self.now[i];
        }
        self.lean(around);
        self.last = self.now;
        for _ in 0..60 {
            self.tick(around);
            for (last, now) in self.last.iter_mut().zip(&self.now) {
                *last = last.lerp(*now, 0.3);
            }
        }
    }
    fn tick(&mut self, around: &Around) {
        // The net is mostly holes, so the air carries it more than its weight.
        let give = 1. - (-2.6 * TICK).exp();
        let drop = Vec3::NEG_Y * 9.81 * around.gravity * TICK;
        for i in 0..POINTS {
            let p = self.now[i];
            let mut speed = (p - self.last[i]) / TICK + drop;
            speed += ((around.air)(p) - speed) * give;
            self.last[i] = p;
            self.now[i] = p + speed.clamp_length_max(8.) * TICK;
        }
        for round in 0..8 {
            for tier in 0..2 {
                for col in 0..COLS {
                    let pin = self.comb[col] + vec3(0., 0.002, -0.002) * tier as f32;
                    self.now[tier * TIER + col] = self.head.transform_point3(pin);
                }
                for row in 1..ROWS {
                    for col in 0..COLS {
                        self.hold(tier, row, col);
                    }
                }
            }
            if round % 3 == 1 {
                self.lean(around);
            }
        }
        self.lean(around);
    }
    fn hold(&mut self, tier: usize, row: usize, col: usize) {
        let at = |row: usize, col: usize| tier * TIER + row * COLS + col;
        let i = at(row, col);
        let length = fall(tier, row, col);
        // It never stretches along the drop, and only crumples a little.
        let up = at(row - 1, col);
        let rest = length - fall(tier, row - 1, col);
        self.tie(up, i, rest, [1., 0.12], if row == 1 { 0. } else { 0.28 });
        if row > 1 {
            let rest = length - fall(tier, row - 2, col);
            self.tie(at(row - 2, col), i, 0.94 * rest, [0., 0.10], 0.4);
        }
        // Across, it stands off itself, and spreads up to its full width.
        let gap = spread(length) / (COLS - 1) as f32;
        if col > 0 {
            let left = at(row, col - 1);
            self.tie(left, i, gap, [0.03, 0.8], 0.5);
            self.tie(left, i, CLOTH / (COLS - 1) as f32, [1., 0.], 0.5);
        }
        if col > 3 {
            self.tie(at(row, col - 4), i, 4. * gap, [0., 0.9], 0.5);
        }
    }
    /// Bring two points towards a distance: by `rate[0]` when they are too far
    /// apart and by `rate[1]` when they are too close.
    fn tie(&mut self, a: usize, b: usize, rest: f32, rate: [f32; 2], share: f32) {
        let d = self.now[b] - self.now[a];
        let length = d.length().max(1e-5);
        let off = length - rest;
        let pull = d * (off / length * rate[usize::from(off < 0.)]);
        self.now[a] += pull * share;
        self.now[b] -= pull * (1. - share);
    }
    fn lean(&mut self, around: &Around) {
        let skirt = around.skirt.inverse();
        let limbs: Vec<_> = around.limbs.iter().map(|l| (*l, l.inverse())).collect();
        for i in COLS..POINTS {
            if i % TIER < COLS {
                continue;
            }
            // The upper tier lies on the lower one.
            let skin = 1. + 0.05 * (i / TIER) as f32;
            for (limb, inverse) in &limbs {
                let q = inverse.transform_point3(self.now[i]);
                let r = q.length_squared();
                if r < skin * skin && r > 1e-6 {
                    let out = limb.transform_point3(q * (skin / r.sqrt()));
                    self.touch(i, out);
                }
            }
            let q = skirt.transform_point3(self.now[i]);
            if let Some(out) = satin::outside(q, 0.012 + 0.010 * (i / TIER) as f32) {
                let out = around.skirt.transform_point3(out);
                self.touch(i, out);
            }
        }
    }
    /// Rest on something. Satin and hair hold the net back as it slides.
    fn touch(&mut self, i: usize, at: Vec3) {
        self.now[i] = at;
        self.last[i] = self.last[i].lerp(at, 0.12);
    }
    /// The points to draw, with the comb exactly where her head is now.
    fn points(&self, head: Mat4, time: f32) -> Vec<Vec4> {
        let part = ((time - self.time) / TICK).clamp(0., 1.);
        (0..POINTS)
            .map(|i| {
                let (row, col) = (i % TIER / COLS, i % COLS);
                let pin = self.comb[col];
                let shift = head.transform_point3(pin) - self.head.transform_point3(pin);
                let hold = 1. - smooth(0., 0.5, row as f32 / (ROWS - 1) as f32);
                let ahead = (self.now[i] - self.last[i]) * part * (1. - hold);
                (self.now[i] + ahead + shift * hold).extend(0.)
            })
            .collect()
    }
}

/// Triangles of both tiers, and the span of each. The vertex shader works out
/// where a corner is from its number alone.
pub(crate) fn weft() -> (Vec<u16>, [Range<u32>; 2]) {
    let wide = ACROSS + 1;
    let mut indices = Vec::with_capacity(2 * ACROSS * DOWN * 6);
    for tier in 0..2 {
        for row in 0..DOWN {
            for col in 0..ACROSS {
                let a = tier * wide * (DOWN + 1) + row * wide + col;
                let corners = [a, a + wide, a + 1, a + 1, a + wide, a + wide + 1];
                indices.extend(corners.map(|i| i as u16));
            }
        }
    }
    let tier = (indices.len() / 2) as u32;
    (indices, [0..tier, tier..2 * tier])
}
