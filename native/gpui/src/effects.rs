//! The static point field is uploaded once. Afterimages sample the same weighted
//! skin vertices as the GPU and keep their old positions in world space.
use crate::{
    data::Gesture,
    geometry::hash,
    stage::{LightPoint, View},
    wardrobe::{Pose, SkinVertex},
};
use glam::{Vec3, vec3};
use std::{
    collections::VecDeque,
    f32::consts::{PI, TAU},
};
const PRISM: [Vec3; 7] = [
    vec3(1., 0.018, 0.095),
    vec3(1., 0.15, 0.018),
    vec3(1., 0.57, 0.055),
    vec3(0.05, 0.93, 0.41),
    vec3(0.016, 0.56, 1.),
    vec3(0.42, 0.034, 1.),
    vec3(1., 0.014, 0.52),
];
fn tint(x: f32) -> Vec3 {
    let f = x.rem_euclid(7.);
    let i = f as usize;
    PRISM[i].lerp(PRISM[(i + 1) % 7], f.fract())
}
/// Dust jumps off each changed surface, slows in the air and thins out
/// within a second. It stays in the world, so turning away leaves it behind.
pub fn construction(
    points: &mut Vec<LightPoint>,
    edits: &crate::construction::Construction,
    now: u32,
) {
    for (start, site, extent) in edits.sites() {
        let age = now.saturating_sub(start) as f32 / 66.;
        if age >= 1. {
            continue;
        }
        let reach = extent.clamp(0.24, 1.5);
        for i in 0..260 {
            let [f, u, r, h] = [681, 211, 97, 53].map(|seed| hash(i * 7 + seed));
            let t = (age - f * 0.15).max(0.) / 0.85;
            if t >= 1. {
                continue;
            }
            let slowed = 1. - (1. - t).powi(3);
            let r = reach * (0.55 + 0.45 * r) + slowed * (0.10 + 0.33 * f);
            let y = 0.03 + reach * h * 0.8 + 0.3 * slowed * (f - 0.25);
            let (x, z) = (u * TAU + 0.35 * slowed).sin_cos();
            points.push(LightPoint::new(
                crate::data::xz(site, y.max(0.01)) + vec3(r * x, 0., r * z),
                vec3(1., 0.86, 0.69) * ((1. - t).powi(2) * (0.05 + 0.5 * f.powi(4))),
                0.003 + 0.006 * f,
            ));
        }
    }
}

/// The scaffolding the dream hangs its rooms on. A `pos.w` of 1.25, or below
/// -1.5 in `spectrum`, keeps it out of sight until reality gives way.
pub fn field() -> Vec<LightPoint> {
    let mut points = Vec::with_capacity(195_000);
    let mut state = 7301_u64;
    let mut rng = || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        (state >> 40) as f32 / 16777216.
    };
    let mut dot = |x, y, z, c: Vec3, d: f32| {
        let mut p = LightPoint::new(vec3(x, y, z), c, d);
        p.pos[3] = 1.25;
        points.push(p);
    };
    for j in 0..=38 {
        let z = 8.4 - j as f32 * 0.432;
        let major = j % 9 == 0 || j == 38;
        for i in 0..=540 {
            let a = i as f32 * PI / 540.;
            let x = 9.85 * a.cos();
            let y = 3.08 + 3.8 * a.sin();
            let c = tint(j as f32 * 0.082 + a * 1.7);
            dot(
                x,
                y,
                z,
                c * if major { 1.12 } else { 0.16 } * (rng() + 0.15),
                if major { 0.041 } else { 0.024 },
            );
            if major {
                dot(x, y - 0.11, z, c * 0.32, 0.027);
            }
        }
    }
    for side in [-1., 1.] {
        for j in 0..=8 {
            let z = 8.2 - j as f32 * 2.;
            let x = side * 9.62;
            let c = tint(j as f32 * 0.71 + if side < 0. { 2.9 } else { 0.4 });
            for row in 0..115 {
                for col in 0..12 {
                    let a = col as f32 * PI / 6.;
                    dot(
                        x + a.cos() * 0.15,
                        row as f32 * 0.034,
                        z + a.sin() * 0.15,
                        c * (0.08 + 0.57 * rng()),
                        0.025,
                    );
                }
            }
            for i in 0..=155 {
                let a = i as f32 * PI / 155.;
                dot(x, 3.9 + a.sin() * 1.35, z + a.cos(), c * 0.87, 0.038);
            }
            for y in [0.22, 3.8] {
                dot(x, y, z, c * 1.78, 0.105);
                dot(x, y, z, c * 0.13, 2.2);
            }
            for _ in 0..840 {
                let u = rng();
                dot(
                    x - side * u * 3.2,
                    rng() * 5.6,
                    z + (rng() - 0.5) * (0.28 + u * 1.3),
                    c * (rng() * 0.26),
                    -0.021,
                );
            }
        }
        for i in 0..450 {
            let z = 8.9 - i as f32 * 0.038;
            let c = tint(z * 0.22 + side * 1.4);
            for k in 0..4 {
                dot(
                    side * (2.04 + k as f32 * 0.041 + (rng() - 0.5) * 0.034),
                    0.047,
                    z + (rng() - 0.5) * 0.034,
                    c * (0.23 + rng() * 0.82),
                    0.014 + 0.012 * rng(),
                );
            }
        }
    }
    for j in 0..5 {
        let z = j as f32 * 3.9 - 7.6;
        for k in -12..=12 {
            let x = k as f32 * 0.78;
            let y = 4.98 + 0.018 * x * x;
            let c = tint(x * 0.42 + z * 0.16 + 0.3);
            dot(x, y, z, c * 0.21, 1.95);
            for _ in 0..60 {
                dot(
                    x + (rng() - 0.5) * 0.55,
                    rng() * y,
                    z + (rng() - 0.5) * 0.55,
                    c * rng() * 0.34,
                    -0.016,
                );
            }
            for _ in 0..130 {
                dot(
                    x + (rng() - 0.5) * 0.42,
                    0.044,
                    z + (rng() - 0.5) * 4.6,
                    c * rng() * 0.22,
                    0.024,
                );
            }
        }
    }
    for _ in 0..27000 {
        let x = rng() * 40. - 20.;
        let y = rng() * 8.;
        let z = rng() * 32. - 16.;
        dot(x, y, z, tint(x * 0.3 + z * 0.21) * (rng() * 0.33), -0.013);
    }
    for j in 0..4 {
        let z = -6.2 + j as f32 * 3.8;
        for row in 0..25 {
            let f = row as f32 / 24.;
            for k in 0..=450 {
                let x = k as f32 * 0.042 - 9.45;
                let y = 5.14 + 0.014 * x * x + 0.57 * f;
                // Patches disperse in a soft edge instead of a regular grid.
                let density = (0.34 + 0.55 * (x * 0.84 + f * 4. + z).cos()).clamp(0.05, 0.95);
                if rng() > density {
                    continue;
                }
                let x = x + (rng() - 0.5) * 0.046;
                let y = y + (rng() - 0.5) * 0.031;
                let hue = tint(5.9 * f + 0.3 * (x * 0.65).sin() + j as f32 * 0.4);
                let c = hue * (0.14 + rng().powi(3) * 1.6);
                dot(x, y, z + f * 0.51, c, 0.022);
                if k % 12 == 0 && row % 6 == 0 {
                    dot(x, y, z + f * 0.51, hue * 0.046, 0.83);
                }
                if (j == 3 || j == 1) && x.abs() > 2.36 {
                    dot(
                        x,
                        0.047,
                        z + f * 1.76 + 0.21 * (x * 0.7).cos(),
                        c * 0.48,
                        0.023,
                    );
                }
            }
        }
    }
    points
}

#[derive(Default)]
pub struct Echoes {
    prior: VecDeque<Vec<Vec3>>,
    collect: bool,
    last: Option<f32>,
    next: Vec<Vec3>,
}
impl Echoes {
    pub fn clear(&mut self) {
        self.prior.clear();
        self.next.clear();
        self.last = None;
        self.collect = false;
    }
    pub fn begin(&mut self, time: f32) {
        if self
            .last
            .is_some_and(|last| time < last || time > last + 0.50)
        {
            self.prior.clear();
            self.last = None;
        }
        self.collect = self.last.is_none_or(|last| time >= last + 0.046);
        if self.collect {
            self.last = Some(time);
            self.next.clear();
        }
    }
    pub fn actor(&mut self, id: usize, v: &mut View<'_>, pose: &Pose, points: &[SkinVertex]) {
        let a = v.cast[id];
        let distance = a.pos.distance(v.camera.p);
        if distance > 13. {
            return;
        }
        let moving = !a.frozen()
            && a.collapse == 0.
            && a.reaction.is_none()
            && (a.gait > 0.08
                || a.dance > 0.1
                || a.gesture == Gesture::Duet
                || (id == 0 && !a.alarm));
        if self.collect && moving {
            // Only the past poses must be retained in world space. The denser,
            // live surface is skinned in the renderer on the same palette.
            self.next.extend(points.iter().map(|p| {
                let mut q = Vec3::ZERO;
                for (&joint, &weight) in p.joints.iter().zip(&p.weights) {
                    if weight > 0. {
                        q += pose.bones[joint as usize].transform_point3(p.pos.into()) * weight;
                    }
                }
                q
            }));
        }
    }
    pub fn finish(&mut self, v: &mut View<'_>, unreal: f32) {
        if self.collect {
            let mut recycled = if self.prior.len() >= 8 {
                self.prior.pop_back().unwrap_or_default()
            } else {
                Vec::new()
            };
            recycled.clear();
            let frame = std::mem::replace(&mut self.next, recycled);
            self.prior.push_front(frame);
        }
        if unreal <= 0. {
            return;
        }
        let gain = unreal
            * if v.dark {
                0.047
            } else {
                0.34 + 0.44 * v.tension
            };
        let limit = 90000_usize;
        for (i, frame) in self.prior.iter().enumerate() {
            let color = vec3(1., 0.84, 0.66).lerp(vec3(0.42, 0.56, 1.), i as f32 / 7.)
                * (gain * 0.78_f32.powi(i as i32));
            let remaining = limit.saturating_sub(v.points.len());
            v.points.extend(
                frame
                    .iter()
                    .take(remaining)
                    .map(|&q| LightPoint::new(q, color, 0.008)),
            );
        }
    }
}

/// Trace the actual vaulted ribs. A different light spectrum breaks over the
/// station and the darkroom, so each can be identified without reading a HUD.
pub fn spectrum(archive: bool) -> Vec<LightPoint> {
    let mut out = Vec::with_capacity(135_000);
    let (kind, bays, rise) = if archive {
        ("greenhouse", 5, 3.64)
    } else {
        ("concourse", 7, 4.7)
    };
    let roof = dream_scenery::form(kind, 0).expect("vault dimensions");
    let spring = roof.height - rise;
    let radius = roof.width * 0.5 - 0.41;
    let mut seed = if archive { 10001 } else { 70431 };
    let mut rand = || {
        seed += 1;
        hash(seed)
    };
    let mut add = |p: Vec3, c: Vec3, d: f32, phase: f32| {
        let mut dot = LightPoint::new(p, c, d);
        dot.pos[3] = -2. - phase;
        out.push(dot);
    };
    let band = |u: f32| {
        let color = tint(u);
        if archive {
            color * vec3(0.92, 0.37, 0.56) + vec3(0.12, 0.018, 0.014)
        } else {
            color
        }
    };
    for bay in 0..bays {
        let z0 = (bay as f32 - bays as f32 * 0.5) * roof.depth;
        let hue = if archive {
            bay as f32 * 0.83
        } else {
            bay as f32 * 1.16 + 0.73
        };
        for i in 0..6500 {
            let shift = rand();
            let a = (i as f32 * 0.618034 + 0.17 * rand()).fract() * PI;
            let u = shift.powi(3);
            let z = z0 + 0.14 + u * 3.47;
            let offset = rand() * (0.36 + u * 0.79);
            let p = vec3(
                (radius - 0.17 - offset) * a.cos(),
                spring + (rise - 0.21 - offset) * a.sin(),
                z,
            );
            let c = band(hue + 1.31 * a + 0.78 * u);
            let energy = rand().powi(2) * (0.11 + 0.79 * shift);
            add(p, c * energy, 0.024 + 0.018 * rand(), shift);
            if i % 49 == 0 {
                add(p, c * 0.031 * (1. - u), 0.82 + 0.5 * rand(), shift);
            }
        }
        for side in [-1., 1.] {
            let edge = if !archive && side > 0. {
                2.16
            } else {
                (radius - 0.09) * side
            };
            let base = band(hue + side * 1.2);
            for i in 0..2556 {
                let h = rand();
                let k = rand();
                let x = edge - side * rand().powi(4) * if archive { 1.22 } else { 1.67 };
                let z = z0 + 0.08 + 3.9 * k;
                let d = 0.012 + 0.021 * rand();
                let c = base.lerp(band(hue + side * 1.2 + h * 3.47 + 0.18 * k), 0.96);
                let p = if i % 3 == 0 {
                    vec3(x, 0.037 + rand().powi(5) * 0.095, z)
                } else {
                    let q = if !archive && side > 0. {
                        2.19
                    } else {
                        (radius - 0.21) * side
                    };
                    let dx = q - 0.159 * side * rand() - side * 0.044 * (k * 19.).cos();
                    let dy = if !archive && side > 0. {
                        2.48 + 0.83 * h
                    } else {
                        spring - h * spring * 0.91
                    };
                    vec3(dx, dy, z0 + 0.19 + k.powi(3) * 3.69)
                };
                add(p, c * (0.11 + rand().powi(3) * 1.17), d, h);
                if i % 61 == 0 {
                    add(p, c * 0.048, 0.32 + 0.47 * rand(), h);
                }
            }
            // Light through the top of a glass bay fans onto the wet floor.
            for i in 0..3566 {
                let a = rand();
                let b = rand();
                let x = if archive {
                    side * (radius - a * 3.91)
                } else {
                    1.96 - a * 8.74
                };
                let z = z0 + b * (0.46 + 0.75 * a) + a * 0.73 + 0.24 * (x * 1.4).cos();
                let color = band(hue + 4.83 * b - 0.17 * x);
                let t = if archive { 0.48 } else { 0.85 };
                let accent = t * (0.1 + 0.88 * (1.31 * x + hue).sin().abs().powi(3));
                let dust = vec3(x, 0.02 + rand().powi(4) * 0.05, z);
                add(
                    dust,
                    color * rand().powi(2) * accent,
                    0.018 + 0.022 * rand(),
                    b,
                );
                if i % 57 == 0 {
                    add(dust, color * accent * 0.088, 0.386, b);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn echoes_clear_drops_history_and_recycles_buffers() {
        let mut g = crate::game::Game::new(613998).unwrap();
        g.start();
        let mut e = Echoes::default();
        for step in 0..12 {
            e.begin(step as f32 * 0.05);
            assert!(e.collect);
            e.next.push(Vec3::X * step as f32);
            let mut v = g.view();
            e.finish(&mut v, 0.5);
            assert!(!v.points.is_empty());
        }
        assert_eq!(e.prior.len(), 8);
        e.clear();
        assert!(e.prior.is_empty());
        assert!(e.next.is_empty());
        assert!(e.last.is_none());
    }
}
