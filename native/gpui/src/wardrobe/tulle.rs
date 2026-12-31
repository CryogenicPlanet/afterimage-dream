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
/// Metres a second that the net moves past her at most. It weighs next
/// to nothing, so the air stops it almost at once.
const QUICKEST: f32 = 1.5;

/// How finely the renderer draws each tier.
const ACROSS: usize = 120;
const DOWN: usize = 40;

pub(crate) struct Tulle {
    /// Where every point rests against her in the pose she was modelled in.
    /// The first row of each tier is the comb.
    rest: [Vec3; POINTS],
    scene: Option<u32>,
    time: f32,
    body: Body,
    now: [Vec3; POINTS],
    last: [Vec3; POINTS],
}

/// What the veil rests on: her head, her chest and her skirt.
#[derive(Clone, Copy)]
struct Body([Mat4; 3]);
impl Body {
    fn new(bones: &[Mat4; PALETTE]) -> Self {
        Self([bones[26], bones[4], bones[BONES]])
    }
    fn lerp(self, to: Self, t: f32) -> Self {
        Self(std::array::from_fn(|i| {
            self.0[i] + (to.0[i] - self.0[i]) * t
        }))
    }
    /// Carry a point from the pose she was modelled in to where she is.
    fn carry(&self, p: Vec3) -> Vec3 {
        let head = smooth(1.42, 1.55, p.y);
        let skirt = 1. - smooth(0.92, 1.12, p.y);
        let share = [head, (1. - head) * (1. - skirt), skirt];
        let parts = self.0.iter().zip(share);
        parts.map(|(bone, k)| bone.transform_point3(p) * k).sum()
    }
}
/// How much of the cloth at this height falls free of her: all of it below
/// her hips.
fn free(height: f32) -> f32 {
    1. - smooth(0.80, 1.05, height)
}

/// Everything around the veil at one moment.
struct Around<'a> {
    scene: u32,
    time: f32,
    gravity: f32,
    body: Body,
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
/// How wide the cloth stands from its gathers.
fn spread(length: f32) -> f32 {
    0.14 + 0.74 * (1. - (-length / 0.45).exp())
}

/// How far back she reaches at a height, near the middle.
fn back(vertices: &[SkinVertex], x: f32, y: f32) -> f32 {
    let x = x.clamp(-0.10, 0.10);
    vertices
        .iter()
        .map(|v| Vec3::from(v.pos))
        .filter(|p| (p.x - x).abs() < 0.025 && (p.y - y).abs() < 0.02)
        .map(|p| p.z)
        .fold(-0.02, f32::min)
}

impl Tulle {
    /// Push the comb into the hair under her bun, wherever this style ends,
    /// and lay the cloth down her back from there.
    pub fn new(vertices: &[SkinVertex]) -> Self {
        let skull = vec3(0., 1.60, 0.);
        let comb: [Vec3; COLS] = std::array::from_fn(|col| {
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
        let mut rest = [Vec3::ZERO; POINTS];
        for i in 0..POINTS {
            let (tier, row, col) = (i / TIER, i % TIER / COLS, i % COLS);
            if row == 0 {
                rest[i] = comb[col] + vec3(0., 0.002, -0.002) * tier as f32;
                continue;
            }
            let (above, length) = (rest[i - COLS], fall(tier, row, col));
            let step = length - fall(tier, row - 1, col);
            let side = 0.5 * spread(length) * across(col) - above.x;
            // Off her hair it comes in to her nape at a slant, and from her
            // shoulder blades it hangs straight.
            let skin = back(vertices, above.x, above.y - step) - 0.010 * (1 + tier) as f32;
            let slant = skin.min(above.z + 0.22 * step) - above.z;
            let down = (step * step - side * side - slant * slant).max(0.2 * step * step);
            rest[i] = above + vec3(side, -down.sqrt(), slant);
        }
        Self {
            rest,
            scene: None,
            time: 0.,
            body: Body([Mat4::IDENTITY; 3]),
            now: rest,
            last: rest,
        }
    }
    /// Fall for as long as the picture's clock has moved on, against the limbs
    /// around her, and return the points to draw.
    pub fn follow(&mut self, v: &View, bones: &[Mat4; PALETTE], limbs: &[Mat4]) -> Vec<Vec4> {
        self.advance(&Around {
            scene: v.scene_id,
            time: v.time,
            gravity: v.gravity,
            body: Body::new(bones),
            limbs,
            air: &air(v),
        });
        self.points(Body::new(bones), v.time)
    }
    fn advance(&mut self, around: &Around) {
        let gap = around.time - self.time;
        let comb = |body: &Body| body.carry(self.rest[COLS / 2]);
        let moved = comb(&self.body).distance(comb(&around.body));
        if self.scene != Some(around.scene) || !(0. ..0.5).contains(&gap) || moved > 0.6 {
            self.hang(around);
            return;
        }
        let ticks = (gap / TICK) as usize;
        let from = self.body;
        for i in 1..=ticks {
            let before = self.body;
            self.body = from.lerp(around.body, i as f32 / ticks as f32);
            self.time += TICK;
            self.tick(around, before);
        }
    }
    /// Let it fall from scratch behind somebody who has just come into view.
    fn hang(&mut self, around: &Around) {
        self.scene = Some(around.scene);
        self.time = around.time;
        self.body = around.body;
        self.now = self.rest.map(|p| self.body.carry(p));
        self.lean(around);
        self.last = self.now;
        for _ in 0..60 {
            self.tick(around, self.body);
            for (last, now) in self.last.iter_mut().zip(&self.now) {
                *last = last.lerp(*now, 0.3);
            }
        }
    }
    fn tick(&mut self, around: &Around, before: Body) {
        // The net is mostly holes, so the air carries it more than its weight.
        let give = 1. - (-6. * TICK).exp();
        let drop = Vec3::NEG_Y * 9.81 * around.gravity * TICK;
        // Lying down, she has nothing for it to hang against.
        let upright = self.body.0[1].y_axis.y.clamp(0., 1.);
        let mut start = [Vec3::ZERO; POINTS];
        for i in 0..POINTS {
            let free = free(self.rest[i].y);
            let home = self.body.carry(self.rest[i]);
            // It goes where her back goes. The hem follows last.
            let gone = (home - before.carry(self.rest[i])) * (1. - 0.5 * free);
            let [p, last] = [self.now[i], self.last[i]].map(|p| p + gone);
            let mut speed = (p - last) / TICK + drop;
            speed += ((around.air)(p) - speed) * give;
            (start[i], self.last[i]) = (p, p);
            let near = (home - p) * (0.10 - 0.09 * free) * upright;
            self.now[i] = p + near + speed.clamp_length_max(QUICKEST) * TICK;
        }
        for round in 0..8 {
            for tier in 0..2 {
                for i in tier * TIER..tier * TIER + COLS {
                    self.now[i] = self.body.carry(self.rest[i]);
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
        for (i, (now, start)) in self.now.iter_mut().zip(start).enumerate() {
            if i % TIER >= COLS {
                *now = start + (*now - start).clamp_length_max(QUICKEST * TICK);
            }
        }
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
            self.tie(at(row - 2, col), i, 0.95 * rest, [0., 0.16], 0.4);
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
        let gown = around.body.0[2];
        let skirt = gown.inverse();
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
                let out = gown.transform_point3(out);
                self.touch(i, out);
            }
        }
    }
    /// Rest on something. Satin and hair hold the net back as it slides.
    fn touch(&mut self, i: usize, at: Vec3) {
        self.now[i] = at;
        self.last[i] = self.last[i].lerp(at, 0.12);
    }
    /// The points to draw, carried on to where she is now.
    fn points(&self, body: Body, time: f32) -> Vec<Vec4> {
        let part = ((time - self.time) / TICK).clamp(0., 1.);
        (0..POINTS)
            .map(|i| {
                let rest = self.rest[i];
                let shift = (body.carry(rest) - self.body.carry(rest)) * (1. - 0.5 * free(rest.y));
                let loose = smooth(0., 0.5, (i % TIER / COLS) as f32 / (ROWS - 1) as f32);
                let ahead = (self.now[i] - self.last[i]) * part * loose;
                (self.now[i] + ahead + shift).extend(0.)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{data::Resources, wardrobe::Wardrobe};

    fn bride() -> Vec<SkinVertex> {
        let folder = Resources::locate().unwrap().wardrobe;
        let cast = Wardrobe::load(&folder).unwrap();
        cast.actors()[0].mesh(&folder).unwrap().0
    }
    /// Turn her head by `angle` in `over` seconds and watch the veil.
    fn turned(veil: &mut Tulle, angle: f32, over: f32, mut each: impl FnMut(&Tulle, Mat4, Mat4)) {
        let mut head = Mat4::IDENTITY;
        for tick in 0..240 {
            let before = head;
            let time = tick as f32 * TICK;
            head = Mat4::from_rotation_y(angle * smooth(1., 1. + over, time));
            veil.advance(&Around {
                scene: 1,
                time: time + 0.001,
                gravity: 1.,
                body: Body([head, Mat4::IDENTITY, Mat4::IDENTITY]),
                limbs: &[],
                air: &|_| Vec3::ZERO,
            });
            if tick > 0 {
                each(veil, before, head);
            }
        }
    }

    #[test]
    fn the_veil_follows_a_glance_without_flying_out() {
        for angle in [-1.1, 1.1, 2.4] {
            let mut last = None::<[Vec3; POINTS]>;
            let (mut fast, mut wide) = (0f32, 0f32);
            turned(&mut Tulle::new(&[]), angle, 0.45, |veil, before, head| {
                let rigid = head * before.inverse();
                if let Some(last) = last {
                    for (now, last) in veil.now.iter().zip(last) {
                        // Hair-close cloth turns with her, the rest stays put.
                        let past = now.distance(rigid.transform_point3(last));
                        fast = fast.max(past.min(now.distance(last)) / TICK);
                    }
                }
                last = Some(veil.now);
                for p in &veil.now[TIER..] {
                    wide = wide.max(p.x.abs());
                }
            });
            assert!(fast < 2.2, "{fast} m/s past her head and her back");
            assert!(wide < 0.52, "the upper tier flies out to {wide}");
        }
    }
    #[test]
    fn the_veil_lies_on_her_back_and_shows_on_both_sides_of_her() {
        let vertices = bride();
        let mut veil = Tulle::new(&vertices);
        turned(&mut veil, 0., 1., |_, _, _| ());
        let (mut off, mut seen) = (0f32, 0);
        for p in &veil.now {
            if (1.05..1.42).contains(&p.y) && p.x.abs() < 0.11 {
                off = off.max(back(&vertices, p.x, p.y) - p.z);
                seen += 1;
            }
        }
        let [left, right] = [-1., 1.].map(|side: f32| {
            let level = veil.now.iter().filter(|p| (1.2..1.4).contains(&p.y));
            level.map(|p| p.x * side).fold(0., f32::max)
        });
        println!("{seen} points, {off} m off her back, {left} and {right} m wide");
        assert!(seen > 20 && off < 0.05, "{off} m off her back");
        assert!(left.min(right) > 0.24, "hidden behind her: {left}, {right}");
    }
}
