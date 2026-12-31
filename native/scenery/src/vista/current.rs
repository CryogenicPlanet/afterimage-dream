//! Steady flow on the actual wet terrain, in the coordinates used by
//! traversal and editing. A small potential solve is enough for the river
//! to split around islands. A disconnected pool has no through-current.
use super::*;
use glam::{Vec4, Vec4Swizzles};
pub const CURRENT_SIDE: usize = 256; // one-metre cells
const W: usize = CURRENT_SIDE;
const HALF_SPAN: f32 = W as f32 * 0.5 - 0.5;
const COUNT: usize = W * W;

#[derive(Default)]
pub struct Current {
    // Metres per second in X,Z, turbulence, signed water depth in metres.
    cells: Vec<[f32; 4]>,
}

impl Current {
    pub fn cells(&self) -> &[[f32; 4]] {
        &self.cells
    }
    pub fn sample(&self, p: Vec2) -> Vec4 {
        if self.cells.is_empty() || !p.is_finite() {
            return Vec4::ZERO;
        }
        let q = (p + HALF_SPAN).clamp(Vec2::ZERO, Vec2::splat((W - 1) as f32));
        let x = (q.x as usize).min(W - 2);
        let z = (q.y as usize).min(W - 2);
        let offset = q - vec2(x as f32, z as f32);
        let row = |i: usize| {
            Vec4::from_array(self.cells[i]).lerp(Vec4::from_array(self.cells[i + 1]), offset.x)
        };
        row(z * W + x).lerp(row((z + 1) * W + x), offset.y)
    }

    fn build(map: &Vista) -> Self {
        let Some(water) = map.water.parts.first().and_then(|m| m.vertices.first()) else {
            return Self::default();
        };
        let level = water.position[1];
        let mut cells = vec![[0.; 4]; COUNT];
        let land = &map.land.parts[0].vertices;
        for (i, cell) in cells.iter_mut().enumerate() {
            let p = vec2((i % W) as f32, (i / W) as f32) - HALF_SPAN;
            cell[3] = level - sample_height(land, p);
        }
        // Only immersed static objects displace the long-term current.
        // Keep the measured bottom for refraction under a raised span.
        let mut wet: Vec<f32> = cells.iter().map(|c| c[3].clamp(0., 4.)).collect();
        for i in &map.instances {
            if !matches!(
                i.piece,
                Piece::Stone
                    | Piece::Cedar { .. }
                    | Piece::Rock(_)
                    | Piece::Wall { .. }
                    | Piece::Glass { .. }
            ) || i.motion[2] != 0.
                || i.motion[3] != 0.
            {
                continue;
            }
            let m = i.transform;
            let p = m.w_axis;
            let half = (m.x_axis.abs() + m.y_axis.abs() + m.z_axis.abs()) * 0.5;
            if p.y - half.y > level || p.y + half.y < level {
                continue;
            }
            let span = |p: f32, h: f32| {
                let clip = |x: f32| ((x + HALF_SPAN).ceil() as usize).min(W);
                clip(p - h)..clip(p + h)
            };
            let inverse = m.inverse();
            for z in span(p.z, half.z) {
                for x in span(p.x, half.x) {
                    let position = vec3(x as f32 - HALF_SPAN, level, z as f32 - HALF_SPAN);
                    if inverse.transform_point3(position).abs().max_element() <= 0.5 {
                        wet[z * W + x] = 0.;
                    }
                }
            }
        }
        solve(&mut cells, &wet, map.flow_rate);
        Self { cells }
    }
}

impl Vista {
    pub fn current(&self) -> &Current {
        self.stream.get_or_init(|| Current::build(self))
    }

    /// Where the glass of each street lantern hangs, and its colour.
    pub fn lanterns(&self) -> &[(Vec3, u32)] {
        self.lanterns.get_or_init(|| {
            let glass = self.instances.iter().filter(|i| i.piece == Piece::Lantern);
            glass
                .map(|i| (i.transform.w_axis.truncate(), i.color))
                .collect()
        })
    }

    pub fn velocity(&self, p: Vec2) -> Vec2 {
        if !self
            .terrain(p)
            .is_some_and(|(bed, y)| y.is_some_and(|v| v > bed))
        {
            return Vec2::ZERO;
        }
        self.current().sample(p).xy()
    }

    /// Same long-wave phases as the surface vertex pass. The capillaries
    /// are much too small to move a person or a hull appreciably.
    pub fn swell(&self, p: Vec2, clock: f32) -> f32 {
        let Some((bed, Some(y))) = self.terrain(p) else {
            return 0.;
        };
        let a = p.dot(vec2(1.27, 0.63)) - clock * 3.73;
        let b = p.dot(vec2(0.71, -1.53)) - clock * 4.07;
        (0.015 * a.sin() + 0.010 * b.sin()) * fade(0.02, 0.51, y - bed) * self.wave_scale
    }
}

// Conductance is symmetric on either side of a shared face. Zero flux
// across solid boundaries. The two open ends fix the potential difference.
fn solve(cells: &mut [[f32; 4]], wet: &[f32], rate: f32) {
    if rate == 0. {
        return;
    }
    let adjacent = |i: usize| {
        [
            if i.is_multiple_of(W) { i } else { i - 1 },
            if i % W == W - 1 { i } else { i + 1 },
            if i < W { i } else { i - W },
            if i >= COUNT - W { i } else { i + W },
        ]
    };
    let mut flags = vec![0u8; COUNT];
    let mut stack = Vec::new();
    for (edge, side) in [(0, 1), (W - 1, 2)] {
        for i in (edge..COUNT).step_by(W) {
            if wet[i] > 0.035 {
                flags[i] |= side;
                stack.push(i);
            }
        }
        while let Some(i) = stack.pop() {
            for j in adjacent(i) {
                if flags[j] & side != 0 || wet[j] <= 0.035 {
                    continue;
                }
                flags[j] |= side;
                stack.push(j);
            }
        }
    }
    let mut potential = vec![0.; COUNT];
    let mut inner = Vec::new();
    for i in 0..COUNT {
        if flags[i] != 3 {
            continue;
        }
        let x = i % W;
        potential[i] = x as f32;
        if x == 0 || x == W - 1 {
            continue;
        }
        let conductance = adjacent(i).map(|j| {
            if j != i && flags[j] == 3 {
                2. * wet[i] * wet[j] / (wet[i] + wet[j])
            } else {
                0.
            }
        });
        let weights = Vec4::from_array(conductance);
        inner.push((i, weights / weights.element_sum().max(1e-6)));
    }
    for _ in 0..80 {
        let mut error = 0f32;
        for &(i, weight) in &inner {
            let p = Vec4::from_array(adjacent(i).map(|j| potential[j]));
            let delta = p.dot(weight) - potential[i];
            error = error.max(delta.abs());
            potential[i] += 1.76 * delta;
        }
        if error < 0.00035 {
            break;
        }
    }
    for &(i, weight) in &inner {
        let p = Vec4::from_array(adjacent(i).map(|j| potential[j]));
        let v = (p - potential[i]) * weight * 2.;
        let speed =
            vec2(v.y - v.x, v.w - v.z).clamp_length_max(2.1) * rate * fade(0.035, 0.78, wet[i]);
        cells[i][0] = speed.x;
        cells[i][1] = speed.y;
        let edge = (weight.x - weight.y).abs() + (weight.z - weight.w).abs();
        cells[i][2] = (speed.length() * (edge * 1.7 + 0.18)).min(1.);
    }
    for i in (0..COUNT).step_by(W) {
        for (x, j) in [(i, i + 1), (i + W - 1, i + W - 2)] {
            if flags[x] == 3 && flags[j] == 3 {
                let [a, b, c, _] = cells[j];
                cells[x] = [a, b, c, cells[x][3]];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(obstacle: bool, rate: f32) -> Current {
        let mut cells = vec![[0.; 4]; COUNT];
        let mut depth = vec![0.; COUNT];
        for (i, h) in depth.iter_mut().enumerate() {
            let x = (i % W) as f32 - HALF_SPAN;
            let z = (i / W) as f32 - HALF_SPAN;
            let b = if obstacle {
                (x * x + z * z).sqrt() - 4.
            } else {
                15.
            };
            *h = (12. - z.abs()).min(b).clamp(0., 2.);
            if x.abs() < 2. && (z - 36.).abs() < 2. {
                *h = 1.;
            }
            cells[i][3] = *h;
        }
        solve(&mut cells, &depth, rate);
        Current { cells }
    }

    #[test]
    fn flow_splits_around_island_and_avoids_isolated_pools() {
        let field = channel(true, 0.8);
        let speed = |x, z| field.sample(vec2(x, z)).xy();
        assert_eq!(speed(0., 36.), Vec2::ZERO);
        assert_eq!(speed(0., 0.), Vec2::ZERO);
        assert!(speed(-4., 4.).y > 0.1);
        assert!(speed(-4., -4.).y < -0.1);
        assert!(speed(0., 7.).x > 0.8);
        assert!(field.cells().iter().flatten().all(|v| v.is_finite()));
    }

    #[test]
    fn measured_velocity_respects_sign_and_rate() {
        let a = channel(false, -1.5);
        let v = a.sample(vec2(0.7, -0.1));
        assert!((v.x + 1.5).abs() < 0.001 && v.y.abs() < 0.001, "{v:?}");
        let dry = channel(false, 0.);
        assert_eq!(dry.sample(Vec2::ZERO), glam::vec4(0., 0., 0., 2.));
    }

    #[test]
    fn terrain_edits_rebuild_the_actual_flow_and_wave_clock() {
        let site = Site::new(Vec2::ZERO, vec2(24., 17.), 11.85);
        let mut spec = Landscape {
            town: 0.,
            forest: 0.,
            rocks: 0.,
            ..Default::default()
        };
        let p = vec2(4., spec.river_at(613998, site, 4.).0);
        let normal = generate(613998, site, &spec).unwrap();
        assert!(normal.velocity(p).x > 0.15);
        assert!(normal.swell(p, 1.) != normal.swell(p, 2.));
        spec.brushes.push(Brush {
            x: p.x,
            z: p.y,
            radius: 6.,
            rise: 6.,
        });
        let island = generate(613998, site, &spec).unwrap();
        assert_eq!(island.velocity(p), Vec2::ZERO);
        assert_eq!(island.swell(p, 2.), 0.);
        spec.brushes.clear();
        spec.current = -1.;
        spec.waves = 0.;
        let reversed = generate(613998, site, &spec).unwrap();
        assert!(reversed.velocity(p).x < -0.4);
        assert_eq!(reversed.swell(p, 1.), 0.);
    }
}
