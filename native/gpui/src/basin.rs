//! Three reflective, annular shallow-water domains. This follows the reference
//! game's finite-difference solver, using the new recipe's tier dimensions.
//! One slope texture is shared by every fountain, as in the original hotel.
use glam::{Vec2, vec2};
use std::{borrow::Cow, f32::consts::TAU, rc::Rc};

pub const N: usize = 64;
const DIM: usize = 3 * N * N;
const MID: f32 = (N - 1) as f32 * 0.5;
const RADIUS: [f32; 3] = [1.064, 0.704, 0.373];
const SPINDLE: [f32; 3] = [0.19, 0.151, 0.095];

#[derive(Clone)]
pub struct Basin {
    current: Vec<f32>,
    prior: Vec<f32>,
    cells: Rc<[[usize; 5]]>,
    strikes: Vec<(usize, f32)>,
    gravity: f32,
    clock: f32,
    slopes: Vec<[u8; 4]>,
}
impl Basin {
    pub fn new() -> Self {
        let mut cells = Vec::with_capacity(DIM);
        for tier in 0..3 {
            let wet = |x: usize, y: usize| {
                let r = (vec2(x as f32, y as f32) - Vec2::splat(MID)).length();
                r < MID - 0.8 && r > MID * SPINDLE[tier] / RADIUS[tier]
            };
            for y in 1..N - 1 {
                for x in 1..N - 1 {
                    if !wet(x, y) {
                        continue;
                    }
                    let i = tier * N * N + y * N + x;
                    let neighbour = |x, y| {
                        if wet(x, y) {
                            tier * N * N + y * N + x
                        } else {
                            i
                        }
                    };
                    cells.push([
                        i,
                        neighbour(x - 1, y),
                        neighbour(x + 1, y),
                        neighbour(x, y - 1),
                        neighbour(x, y + 1),
                    ]);
                }
            }
        }
        Self {
            current: vec![0.; DIM],
            prior: vec![0.; DIM],
            cells: cells.into(),
            strikes: vec![],
            gravity: -1.,
            clock: 0.,
            slopes: vec![[128, 128, 0, 255]; DIM],
        }
    }
    fn impact(&mut self, tier: usize, r: f32, count: usize, rot: f32) {
        if !(SPINDLE[tier] + 0.024..RADIUS[tier] - 0.041).contains(&r) {
            return;
        }
        for j in 0..count {
            let a = TAU * j as f32 / count as f32 + rot;
            let p = Vec2::splat(MID) + vec2(a.sin(), a.cos()) * (MID * r / RADIUS[tier]);
            let i = (tier * N + p.y.round() as usize) * N + p.x.round() as usize;
            self.strikes
                .push((i, j as f32 * 2.39996 + tier as f32 * 0.59));
        }
    }
    fn jets(&mut self, g: f32) {
        self.strikes.clear();
        self.gravity = g;
        // The lip's horizontal speed is independent of gravity. At low g a
        // stream can miss the adjacent tier and land in the bowl below.
        if g < 0.06 {
            return;
        }
        for tier in [1, 2] {
            let (count, drop) = if tier == 1 { (12, 0.683) } else { (7, 0.599) };
            for lower in (0..tier).rev() {
                let fall = if tier == 2 && lower == 0 { 1.282 } else { drop };
                let r = RADIUS[tier] - 0.012 + 0.36 * (2. * fall / (g * 9.81)).sqrt();
                if r < RADIUS[lower] - 0.018 {
                    self.impact(lower, r, count, 0.35 * tier as f32);
                    break;
                }
            }
        }
        if g >= 0.16 {
            self.impact(2, 0.029 + 0.174 / g.sqrt(), 13, 0.);
            self.impact(0, (0.924 - 0.435 / g).abs(), 12, 0.61);
        }
    }
    /// The normal map advances every two simulation ticks. Preview the
    /// next solve on a private copy, so a still at a tick boundary remains
    /// exact and a mid-step gravity edit cannot change the solver's state.
    pub fn sample(&self, gravity: f32, phase: f32) -> Cow<'_, [[u8; 4]]> {
        if phase == 0. || gravity == 0. {
            return Cow::Borrowed(&self.slopes);
        }
        let mut next = self.clone();
        next.tick(gravity);
        for (slope, old) in next.slopes.iter_mut().zip(&self.slopes) {
            for i in 0..2 {
                let start = old[i] as f32;
                slope[i] = (start + phase * (slope[i] as f32 - start)).round() as u8;
            }
        }
        Cow::Owned(next.slopes)
    }
    /// Exactly 30 Hz. Bound the Courant number even at four times gravity.
    pub fn tick(&mut self, g: f32) {
        if self.gravity != g {
            self.jets(g);
        }
        let rate = g.sqrt();
        let steps = ((2. * rate).ceil() as usize).max(1);
        let speed = 2. * rate / steps as f32;
        let coefficient = 0.32 * speed * speed;
        let damping = if g == 0. { 0. } else { 0.971 };
        self.clock += rate / 30.;
        for _ in 0..steps {
            let h = &self.current;
            for &[i, l, r, u, d] in self.cells.iter() {
                let lap = h[l] + h[r] + h[u] + h[d] - 4. * h[i];
                self.prior[i] = h[i] + (h[i] - self.prior[i]) * damping + lap * coefficient;
            }
            std::mem::swap(&mut self.prior, &mut self.current);
            for &(i, phase) in &self.strikes {
                let t = self.clock * 27. + phase;
                self.current[i] = speed * (0.27 * t.sin() + 0.13 * (2.3 * t + phase).sin());
            }
        }
        let h = &self.current;
        let encode = |v: f32| (128. + 260. * v).round() as u8;
        for &[i, l, r, u, d] in self.cells.iter() {
            self.slopes[i] = [encode(h[l] - h[r]), encode(h[u] - h[d]), 0, 255];
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn waves_survive_gravity_changes() {
        let mut water = Basin::new();
        for g in [1., 0.2, 4., 0., 1.] {
            for _ in 0..90 {
                water.tick(g);
            }
            let energy = water.current.iter().map(|x| x * x).sum::<f32>();
            assert!(energy.is_finite() && energy < 10000.);
            if g > 0. {
                assert!(energy > 0. && water.slopes.iter().any(|p| p[0] != 128));
            } else {
                let still = water.slopes.clone();
                water.tick(0.);
                assert_eq!(water.slopes, still);
            }
        }
    }
}
