//! Three reflective, annular shallow-water domains. This follows the reference
//! game's finite-difference solver, using the new recipe's tier dimensions.
//! One slope texture is shared by every fountain, as in the original hotel.
use glam::{Vec2, vec2};
use std::{borrow::Cow, cell::RefCell, f32::consts::TAU, rc::Rc};

pub const N: usize = 64;
const DIM: usize = 3 * N * N;
const MID: f32 = (N - 1) as f32 * 0.5;
const RADIUS: [f32; 3] = [1.064, 0.704, 0.373];
const SPINDLE: [f32; 3] = [0.19, 0.151, 0.095];

#[derive(Clone)]
pub struct Basin {
    current: Vec<f32>,
    prior: Vec<f32>,
    /// Contiguous horizontal spans of interior wet cells where all four
    /// cardinal neighbours are wet (l = i - 1, r = i + 1, u = i - N, d = i + N).
    spans: Rc<[(u16, u16)]>,
    /// Boundary wet cells touching a dry rim or spindle, with clamped indices.
    edges: Rc<[[u16; 5]]>,
    strikes: Vec<(usize, f32)>,
    strike_values: Vec<f32>,
    gravity: f32,
    clock: f32,
    slopes: Vec<[u8; 4]>,
    preview: RefCell<Option<(f32, Vec<[u8; 4]>)>>,
}
impl Basin {
    pub fn new() -> Self {
        let mut spans = Vec::new();
        let mut edges = Vec::new();
        for tier in 0..3 {
            let wet = |x: usize, y: usize| {
                let r = (vec2(x as f32, y as f32) - Vec2::splat(MID)).length();
                r < MID - 0.8 && r > MID * SPINDLE[tier] / RADIUS[tier]
            };
            for y in 1..N - 1 {
                let row = tier * N * N + y * N;
                let mut span_start: Option<u16> = None;
                let mut span_len: u16 = 0;
                for x in 1..N - 1 {
                    if !wet(x, y) {
                        if let Some(start) = span_start.take() {
                            spans.push((start, span_len));
                            span_len = 0;
                        }
                        continue;
                    }
                    let i = row + x;
                    let wl = wet(x - 1, y);
                    let wr = wet(x + 1, y);
                    let wu = wet(x, y - 1);
                    let wd = wet(x, y + 1);
                    if wl && wr && wu && wd {
                        if span_start.is_none() {
                            span_start = Some(i as u16);
                            span_len = 1;
                        } else {
                            span_len += 1;
                        }
                    } else {
                        if let Some(start) = span_start.take() {
                            spans.push((start, span_len));
                            span_len = 0;
                        }
                        edges.push([
                            i as u16,
                            if wl { (i - 1) as u16 } else { i as u16 },
                            if wr { (i + 1) as u16 } else { i as u16 },
                            if wu { (i - N) as u16 } else { i as u16 },
                            if wd { (i + N) as u16 } else { i as u16 },
                        ]);
                    }
                }
                if let Some(start) = span_start {
                    spans.push((start, span_len));
                }
            }
        }
        Self {
            current: vec![0.; DIM],
            prior: vec![0.; DIM],
            spans: spans.into(),
            edges: edges.into(),
            strikes: vec![],
            strike_values: vec![],
            gravity: -1.,
            clock: 0.,
            slopes: vec![[128, 128, 0, 255]; DIM],
            preview: RefCell::new(None),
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
        self.strike_values.clear();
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
        self.strike_values.resize(self.strikes.len(), 0.);
    }
    /// The normal map advances every two simulation ticks. Preview the
    /// next solve on a private copy, so a still at a tick boundary remains
    /// exact and a mid-step gravity edit cannot change the solver's state.
    pub fn sample(&self, gravity: f32, phase: f32) -> Cow<'_, [[u8; 4]]> {
        if phase == 0. || gravity == 0. {
            return Cow::Borrowed(&self.slopes);
        }
        let cached = self
            .preview
            .borrow()
            .as_ref()
            .is_some_and(|(g, _)| g.to_bits() == gravity.to_bits());
        if !cached {
            let mut next = self.clone();
            next.preview = RefCell::new(None);
            next.tick(gravity);
            *self.preview.borrow_mut() = Some((gravity, next.slopes));
        }
        let cache = self.preview.borrow();
        let target = &cache.as_ref().unwrap().1;
        let mut out = self.slopes.clone();
        for (slope, next) in out.iter_mut().zip(target) {
            for i in 0..2 {
                let start = slope[i] as f32;
                slope[i] = (start + phase * (next[i] as f32 - start)).round() as u8;
            }
        }
        Cow::Owned(out)
    }
    /// Exactly 30 Hz. Bound the Courant number even at four times gravity.
    pub fn tick(&mut self, g: f32) {
        *self.preview.get_mut() = None;
        if self.gravity != g {
            self.jets(g);
        }
        let rate = g.sqrt();
        let steps = ((2. * rate).ceil() as usize).max(1);
        let speed = 2. * rate / steps as f32;
        let coefficient = 0.32 * speed * speed;
        let damping = if g == 0. { 0. } else { 0.971 };
        self.clock += rate / 30.;
        // `self.clock` and `speed` are invariant across Courant substeps.
        let clock_phase = self.clock * 27.;
        for (dst, &(_, phase)) in self.strike_values.iter_mut().zip(&self.strikes) {
            let t = clock_phase + phase;
            *dst = speed * (0.27 * t.sin() + 0.13 * (2.3 * t + phase).sin());
        }
        for _ in 0..steps {
            let h = self.current.as_slice();
            let p = self.prior.as_mut_slice();
            for &(start, len) in self.spans.iter() {
                let s = start as usize;
                let n = len as usize;
                let hl = &h[s - 1..s - 1 + n];
                let hc = &h[s..s + n];
                let hr = &h[s + 1..s + 1 + n];
                let hu = &h[s - N..s - N + n];
                let hd = &h[s + N..s + N + n];
                let out = &mut p[s..s + n];
                for k in 0..n {
                    let hi = hc[k];
                    let lap = hl[k] + hr[k] + hu[k] + hd[k] - 4. * hi;
                    out[k] = hi + (hi - out[k]) * damping + lap * coefficient;
                }
            }
            for &[i, l, r, u, d] in self.edges.iter() {
                let hi = h[i as usize];
                let lap = h[l as usize] + h[r as usize] + h[u as usize] + h[d as usize] - 4. * hi;
                let pi = &mut p[i as usize];
                *pi = hi + (hi - *pi) * damping + lap * coefficient;
            }
            std::mem::swap(&mut self.prior, &mut self.current);
            for (&(i, _), &val) in self.strikes.iter().zip(&self.strike_values) {
                self.current[i] = val;
            }
        }
        let h = self.current.as_slice();
        let slopes = self.slopes.as_mut_slice();
        let encode = |v: f32| (128. + 260. * v).round() as u8;
        for &(start, len) in self.spans.iter() {
            let s = start as usize;
            let n = len as usize;
            let hl = &h[s - 1..s - 1 + n];
            let hr = &h[s + 1..s + 1 + n];
            let hu = &h[s - N..s - N + n];
            let hd = &h[s + N..s + N + n];
            let out = &mut slopes[s..s + n];
            for k in 0..n {
                out[k] = [encode(hl[k] - hr[k]), encode(hu[k] - hd[k]), 0, 255];
            }
        }
        for &[i, l, r, u, d] in self.edges.iter() {
            slopes[i as usize] = [
                encode(h[l as usize] - h[r as usize]),
                encode(h[u as usize] - h[d as usize]),
                0,
                255,
            ];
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
