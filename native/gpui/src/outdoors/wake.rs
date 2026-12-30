//! A moving, eight-metre shallow-water grid. In calm water footsteps
//! should be enough to see the waves travel down a bank, split, meet and
//! reflect. Retain the field in map coordinates even as the camera rolls.
use super::{DT, Vista};
use crate::{geometry::hash, stage::LightPoint};
use glam::{IVec2, Vec2, Vec3, ivec2, vec2, vec3};

pub(crate) const SIDE: usize = 96;
const SIZE: i32 = SIDE as i32;
const DX: f32 = 0.085;
const CELLS: usize = SIDE * SIDE;
const MASK: f32 = 1. / DX;
const H: f32 = 0.42;

#[derive(Default, Clone)]
pub(super) struct Wake {
    corner: IVec2,
    bed: Vec<Vec3>,  // depth and current
    wave: Vec<Vec3>, // displacement, vertical speed, foam
    next: Vec<Vec3>,
    samples: Vec<[f32; 4]>,
    remaining: f32,
    clock: f32,
    pub(super) hits: [[f32; 4]; 6],
}

impl Wake {
    pub fn get(&self) -> Option<&[[f32; 4]]> {
        (self.remaining > 0.).then_some(&self.samples)
    }
    /// A change of terrain or waterline invalidates the boundary conditions.
    pub fn invalidate(&mut self) {
        self.bed.clear();
    }
    fn window(&mut self, map: &Vista, p: Vec2) {
        let corner = (p * MASK).round().as_ivec2() - IVec2::splat(SIZE / 2);
        let offset = corner - self.corner;
        let fresh = self.bed.is_empty();
        if !fresh && offset.abs().max_element() < 9 {
            return;
        }
        if self.wave.is_empty() {
            self.wave.resize(CELLS, Vec3::ZERO);
            self.next.resize(CELLS, Vec3::ZERO);
            self.samples.resize(CELLS + 1, [0.; 4]);
        }
        self.bed.resize(CELLS, Vec3::ZERO);
        // Retain the surviving rectangle. Clear samples that have
        // become dry even when an island appears in the middle of a wake.
        let mut bottom = vec![Vec3::ZERO; CELLS];
        for (i, cell) in bottom.iter_mut().enumerate() {
            let q = ivec2((i % SIDE) as i32, (i / SIDE) as i32);
            let old = q + offset;
            let keep = old.min_element() >= 0 && old.max_element() < SIZE;
            let j = if keep {
                (old.y * SIZE + old.x) as usize
            } else {
                0
            };
            *cell = if keep && !fresh {
                self.bed[j]
            } else {
                let pos = (corner + q).as_vec2() * DX;
                let d = map.current().sample(pos);
                let water = if d.w < 0.72 {
                    map.terrain(pos)
                        .and_then(|(y, s)| s.map(|level| level - y))
                        .unwrap_or(0.)
                } else {
                    d.w
                };
                vec3(water.clamp(0., H), d.x, d.y)
            };
            self.next[i] =
                if keep && q.min_element() > 0 && q.max_element() < SIZE - 1 && cell.x > 0.012 {
                    self.wave[j]
                } else {
                    Vec3::ZERO
                };
        }
        std::mem::swap(&mut self.next, &mut self.wave);
        self.next.fill(Vec3::ZERO);
        self.corner = corner;
        self.bed = bottom;
    }

    // A dip surrounded by a rim displaces water without an ever rising
    // mean level. The pressure from a moving body has a leading bow wave.
    fn disturb(&mut self, p: Vec2, force: f32, travel: Vec2) {
        let centre = p * MASK - self.corner.as_vec2();
        let q = centre.floor().as_ivec2();
        for z in (q.y - 6).max(1)..=(q.y + 6).min(SIZE - 2) {
            for x in (q.x - 6).max(1)..=(q.x + 6).min(SIZE - 2) {
                let i = (z * SIZE + x) as usize;
                if self.bed[i].x < 0.012 {
                    continue;
                }
                let d = (vec2(x as f32, z as f32) - centre) * DX;
                let r = d.length_squared() / (0.025 + 0.013 * force);
                let w = (-r).exp();
                self.wave[i].y += w * ((r - 1.) * force * 1.65 + d.dot(travel) * 0.39);
                self.wave[i].y = self.wave[i].y.clamp(-3., 3.);
                self.wave[i].z =
                    (self.wave[i].z + w * (force * 0.86 + 0.012 * travel.length())).min(1.);
            }
        }
    }

    pub fn impact(&mut self, map: &Vista, p: Vec2, strength: f32) {
        self.window(map, p);
        self.hits.rotate_right(1);
        self.hits[0] = [p.x, p.y, self.clock, strength];
        self.disturb(p, strength, Vec2::ZERO);
        self.remaining = 3.4;
        self.write();
    }
    pub fn advance(&mut self, map: &Vista, position: Vec2, travel: Vec2, gravity: f32) {
        if gravity <= 0. || (self.remaining <= 0. && travel.length_squared() < 0.01) {
            return;
        }
        self.window(map, position);
        if travel.length_squared() >= 0.01 {
            self.disturb(position, 0., travel);
            self.remaining = self.remaining.max(1.6);
        }
        let elapsed = DT * gravity.sqrt();
        self.clock += elapsed;
        // Substep before exceeding the two-dimensional Courant limit.
        let steps = (elapsed * (9.81 * H).sqrt() / (0.57 * DX)).ceil().max(1.) as u32;
        for _ in 0..steps {
            self.integrate(elapsed / (steps as f32));
        }
        self.remaining -= elapsed;
        if self.remaining > 0. {
            self.write();
        } else {
            self.wave.fill(Vec3::ZERO);
        }
    }

    // Analytic flight in the same gravity-scaled seconds as the solver.
    // The launch ring has gaps where the bank or another stone is dry.
    pub fn spray(&self, map: &Vista, daylight: f32, points: &mut Vec<LightPoint>, dt: f32) {
        if self.remaining <= 0. {
            return;
        }
        for [x, z, time, force] in self.hits {
            let age = self.clock + dt - time;
            if force <= 0. || age > 0.73 {
                continue;
            }
            let center = vec2(x, z);
            let Some((land, Some(line))) = map.terrain(center) else {
                continue;
            };
            if land >= line {
                continue;
            }
            let facing = map.velocity(center) * 0.22;
            let seed = time.to_bits() as usize;
            let strength = force.sqrt();
            for i in 0..(271. * force) as usize {
                let k = seed + i * 17;
                let a = std::f32::consts::TAU * hash(k);
                let (s, c) = a.sin_cos();
                let horizontal = vec2(s, c);
                let t = age - hash(k + 1) * 0.085;
                if t <= 0. {
                    continue;
                }
                let speed = (0.38 + 1.95 * hash(k + 2).powi(2)) * strength;
                let h = t * (speed - 4.905 * t);
                if h < 0. {
                    continue;
                }
                let radial = (0.31 + 1.25 * hash(k + 3)) * strength;
                let pos =
                    center + horizontal * (0.11 + 0.12 * hash(k + 4) + t * radial) + facing * t;
                if map.terrain(pos).is_none_or(|(y, _)| y >= line + h) {
                    continue;
                }
                let diameter = (0.0035 + 0.0064 * hash(k + 5).powi(3)) * strength;
                let glint = (0.5 + 0.5 * (age * 51. + a * 3.).sin()).powi(6);
                let radiance = vec3(0.68, 0.84, 1.) * (0.34 + daylight) * (0.83 + 8.7 * glint);
                let mut drop = LightPoint::new(vec3(pos.x, line + h, pos.y), radiance, diameter);
                let v = horizontal * radial + facing;
                drop.pos[3] = crate::precipitation::trail(2., vec3(v.x, speed - 9.81 * t, v.y));
                points.push(drop);
            }
        }
    }
    fn integrate(&mut self, dt: f32) {
        if dt == 0. {
            return;
        }
        let damping = (-1.32 * dt).exp();
        for j in 1..SIDE - 1 {
            for i in 1..SIDE - 1 {
                let k = j * SIDE + i;
                let depth = self.bed[k].x;
                if depth <= 0.012 {
                    self.next[k] = Vec3::ZERO;
                    continue;
                }
                let a = self.wave[k];
                let adj = [k - 1, k + 1, k - SIDE, k + SIDE];
                // Flux vanishes at the solid shore. Using the shallower
                // depth on both sides prevents energy creation at a step.
                let mut lap = 0.;
                for m in adj {
                    if self.bed[m].x > 0.012 {
                        lap += depth.min(self.bed[m].x) * (self.wave[m].x - a.x);
                    }
                }
                let v1 = (a.y + dt * 9.81 * lap / (DX * DX)) * damping;
                let updated = vec3(a.x + v1 * dt, v1, a.z * (1. - dt * 3.1));
                // A sponge around the travelling grid absorbs outgoing waves.
                let margin = i.min(j).min(SIDE - i - 1).min(SIDE - j - 1).min(9);
                let sponge = 1. - (9 - margin) as f32 * dt * 1.42;
                self.next[k] = updated.clamp(vec3(-0.18, -3., 0.), vec3(0.18, 3., 1.)) * sponge;
            }
        }
        // Transport the solved field in a separate step. Updating only the
        // old displacement while integrating pressure excites grid-scale
        // waves against a strong current. Never sample through dry cells.
        for j in 1..SIDE - 1 {
            for i in 1..SIDE - 1 {
                let k = j * SIDE + i;
                let Vec3 {
                    x: depth,
                    y: u,
                    z: v,
                } = self.bed[k];
                let a = self.next[k];
                let mut moved = a;
                if depth > 0.012 {
                    let scale = (dt / DX).min(0.9 / (u.abs() + v.abs()).max(0.01));
                    for (source, speed) in [
                        (if u >= 0. { k - 1 } else { k + 1 }, u),
                        (if v >= 0. { k - SIDE } else { k + SIDE }, v),
                    ] {
                        if self.bed[source].x > 0.012 {
                            moved += (self.next[source] - a) * (scale * speed.abs());
                        }
                    }
                }
                self.wave[k] = moved;
            }
        }
    }
    fn write(&mut self) {
        self.samples[0] = [
            self.corner.x as f32 * DX,
            self.corner.y as f32 * DX,
            MASK,
            1.,
        ];
        for j in 1..SIDE - 1 {
            for i in 1..SIDE - 1 {
                let k = j * SIDE + i;
                let s = self.wave[k];
                let dx = (self.wave[k + 1].x - self.wave[k - 1].x) / (2. * DX);
                let dz = (self.wave[k + SIDE].x - self.wave[k - SIDE].x) / (2. * DX);
                self.samples[k + 1] = if self.bed[k].x <= 0.012 {
                    [0.; 4]
                } else {
                    [dx, dz, s.x, s.z + 0.27 * (s.y.abs() - 0.21).max(0.)]
                };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dream_scenery::vista::{Brush, Landscape, Site, generate};

    fn river(current: f32) -> (Vista, Vec2) {
        let site = Site::new(Vec2::ZERO, vec2(24., 17.), 11.85);
        let spec = Landscape {
            town: 0.,
            forest: 0.,
            rocks: 0.,
            current,
            ..Default::default()
        };
        let p = vec2(4., spec.river_at(613998, site, 4.).0);
        (generate(613998, site, &spec).unwrap(), p)
    }
    #[test]
    fn a_jump_lifts_a_ring_then_dies_away() {
        let (map, p) = river(0.);
        let mut field = Wake::default();
        assert!(field.get().is_none());
        field.impact(&map, p, 1.6);
        for _ in 0..9 {
            field.advance(&map, p, Vec2::ZERO, 1.);
        }
        let mut drops = Vec::new();
        field.spray(&map, 1., &mut drops, 0.);
        assert!(drops.len() > 30);
        for d in drops {
            let (y, line) = map.terrain(vec2(d.pos[0], d.pos[2])).unwrap();
            assert!(d.pos[1] > y && d.pos[1] >= line.unwrap());
        }
        let frozen = field.get().unwrap().to_vec();
        for _ in 0..9 {
            field.advance(&map, p, Vec2::Y, 0.);
        }
        assert_eq!(frozen, field.get().unwrap());
        for _ in 0..24 {
            field.advance(&map, p, Vec2::ZERO, 1.);
        }
        let center = SIDE / 2 * (SIDE + 1);
        assert!(
            field.wave[center + 10..center + 19]
                .iter()
                .any(|v| v.x.abs() > 0.001)
        );
        for _ in 0..176 {
            field.advance(&map, p, Vec2::ZERO, 1.);
        }
        assert!(field.get().is_none());
        assert!(field.wave.iter().all(|v| *v == Vec3::ZERO));
    }

    #[test]
    fn recenter_does_not_move_water_and_resculpt_clips_it() {
        let (map, p) = river(0.);
        let mut field = Wake::default();
        field.impact(&map, p, 1.);
        field.advance(&map, p, Vec2::ZERO, 1.);
        let k = SIDE / 2 * (SIDE + 1);
        let h = field.wave[k];
        assert!(h.x < 0.);
        field.window(&map, p + Vec2::X * 16. * DX);
        assert_eq!(field.wave[k - 16], h);
        let site = Site::new(Vec2::ZERO, vec2(24., 17.), 11.85);
        let island = generate(
            613998,
            site,
            &Landscape {
                brushes: vec![Brush {
                    x: p.x,
                    z: p.y,
                    radius: 6.,
                    rise: 6.,
                }],
                ..Default::default()
            },
        )
        .unwrap();
        field.invalidate();
        field.advance(&island, p, Vec2::ZERO, 1.);
        assert_eq!(field.wave[k], Vec3::ZERO);
        assert_eq!(field.get().unwrap()[k + 1], [0.; 4]);
        let mut points = vec![];
        field.spray(&island, 1., &mut points, 0.);
        assert!(points.is_empty());
    }

    #[test]
    fn no_leak_across_a_dry_row_even_when_the_flow_is_fast() {
        let (map, p) = river(3.);
        let mut field = Wake::default();
        field.impact(&map, p, 1.6);
        for row in field.bed.as_chunks_mut::<SIDE>().0 {
            row[SIDE / 2 + 9] = Vec3::ZERO;
        }
        for _ in 0..93 {
            field.integrate(DT);
            for row in field.wave.as_chunks::<SIDE>().0 {
                assert!(row[SIDE / 2 + 9..].iter().all(|v| *v == Vec3::ZERO));
            }
        }
    }

    #[test]
    fn stress_repeated_impulses_at_variable_gravity() {
        let (map, p) = river(-3.);
        let mut field = Wake::default();
        for i in 0..240 {
            let position = p + vec2((i as f32 * 0.09).sin(), 0.);
            if i % 5 == 0 {
                field.impact(&map, position, 1.6);
            }
            field.advance(&map, position, vec2(3., 0.), [0.2, 1., 3., 9.][i % 4]);
            assert!(
                field
                    .wave
                    .iter()
                    .all(|s| s.is_finite() && s.x.abs() < 0.179 && s.z >= 0. && s.z <= 1.001)
            );
        }
    }
}
