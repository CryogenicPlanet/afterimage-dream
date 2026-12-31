//! What stands on the hills beyond the walking boundary: trees along the
//! skyline, farmhouses, a lit road up the slope and a cable car. Everything
//! shrinks with its distance from the hotel, like the forest vista.wgsl draws
//! between them, so that a few hundred metres of hillside read as miles.
//! Placed once per upload on the same triangles the renderer draws.
use super::*;
use std::f32::consts::TAU;

/// Distance at which a tree or a house still has its true size.
const TRUE_SIZE: f32 = 140.;
const REACH: std::ops::Range<f32> = 118.0..560.;

/// A cabin crosses by `travel` and back. The renderer moves it.
#[derive(Clone, Copy, Debug)]
pub struct Cabin {
    pub base: Vec3,
    pub travel: Vec3,
    pub size: f32,
}
#[derive(Default)]
pub struct Outskirts {
    pub spruces: Vec<(Mat4, f32)>,
    pub houses: Vec<(Mat4, f32)>,
    /// Position and size of each road lamp.
    pub lamps: Vec<(Vec3, f32)>,
    /// The road in short legs from the bottom to the top.
    pub road: Vec<(Vec3, Vec3)>,
    pub cabins: Vec<Cabin>,
    pub pylons: Vec<Mat4>,
    pub cable: Vec<Mat4>,
    /// Wingspan and position, with the centre and rate of the circle it flies.
    pub birds: Vec<(Mat4, [f32; 4])>,
}

struct Ground<'a> {
    axis: Vec<f32>,
    land: &'a [Vertex],
}
impl<'a> Ground<'a> {
    fn new(land: &'a [Vertex]) -> Self {
        let side = land.len().isqrt();
        Self {
            axis: land[..side].iter().map(|v| v.position[0]).collect(),
            land,
        }
    }
    /// On the emitted triangles, like `sample_height` in the inner grid.
    fn at(&self, p: Vec2) -> f32 {
        let n = self.axis.len();
        let slot = |x: f32| {
            let i = self.axis.partition_point(|&a| a <= x).clamp(1, n - 1) - 1;
            let t = (x - self.axis[i]) / (self.axis[i + 1] - self.axis[i]);
            (i, t.clamp(0., 1.))
        };
        let ((i, x), (j, z)) = (slot(p.x), slot(p.y));
        let y = |di: usize, dj: usize| self.land[(j + dj) * n + i + di].position[1];
        y(0, 0) * (1. - x.max(z))
            + y(1, 1) * x.min(z)
            + if x > z {
                y(1, 0) * (x - z)
            } else {
                y(0, 1) * (z - x)
            }
    }
    fn grade(&self, p: Vec2) -> Vec2 {
        const E: f32 = 3.;
        vec2(
            self.at(p + Vec2::X * E) - self.at(p - Vec2::X * E),
            self.at(p + Vec2::Y * E) - self.at(p - Vec2::Y * E),
        ) / (2. * E)
    }
}

// The hash and value noise of material.wgsl, for the rule shared with woods()
// in vista.wgsl. Both sides soften the edge, so rounding never shows.
fn grain(p: Vec2) -> f32 {
    let mut k = (vec3(p.x, p.y, p.x) * vec3(0.1031, 0.1099, 0.1371)).fract_gl();
    k += Vec3::splat(k.dot(vec3(k.y, k.z, k.x) + 33.33));
    let v = (k.x + k.y) * k.z;
    v - v.floor()
}
fn fibres(p: Vec2) -> f32 {
    let i = p.floor();
    let f = p - i;
    let t = f * f * (3. - 2. * f);
    blend(
        blend(grain(i), grain(i + Vec2::X), t.x),
        blend(grain(i + Vec2::Y), grain(i + 1.), t.x),
        t.y,
    )
}
/// Share of the ground under trees. Stands thin out towards the tree line.
fn woods(p: Vec2, height: f32, forest: f32) -> f32 {
    let n = 0.55 * fibres(p * 0.0113 + 12.)
        + 0.30 * fibres(p * 0.034 + 5.)
        + 0.15 * fibres(p * 0.11 + 71.);
    let line = height + 40. * (fibres(p * 0.021 + 33.) - 0.5);
    let edge = 0.66 - 0.34 * forest;
    if forest > 0. {
        fade(edge - 0.018, edge + 0.018, n) * fade(1.5, 3.5, height) * (1. - fade(34., 88., line))
    } else {
        0.
    }
}

/// Four ragged skirts of branches. At this distance a tree is a few pixels
/// wide, but its outline stands against the sky.
pub fn spruce() -> Asset {
    const SIDES: u32 = 6;
    let mut part = surface("boughs");
    for (low, high, wide) in [
        (0.03, 0.46, 1.),
        (0.25, 0.66, 0.78),
        (0.45, 0.84, 0.54),
        (0.66, 1., 0.32),
    ] {
        for i in 0..SIDES {
            let id = part.vertices.len() as u32;
            let ray = |k: u32| {
                let a = (k as f32 + low * 3.) * TAU / SIDES as f32;
                // Every other branch is shorter and hangs less.
                let short = (k % 2) as f32;
                vec3(a.sin(), 0., a.cos()) * wide * (1. - 0.36 * short)
                    + Vec3::Y * (low + 0.07 * short)
            };
            let (a, b) = (ray(i), ray(i + 1));
            for (p, n) in [(a, a), (b, b), (Vec3::Y * high, a + b)] {
                let out = Vec3::new(n.x, 0., n.z).normalize();
                part.vertices.push(Vertex {
                    position: p.into(),
                    normal: (out + Vec3::Y * 0.55).normalize().into(),
                    // Light falls on the tips, and the next skirt shades the rest.
                    uv: [(p.x != 0. || p.z != 0.) as u8 as f32, p.y],
                });
            }
            part.indices.extend([id, id + 1, id + 2]);
        }
    }
    Asset {
        parts: vec![part],
        ..Default::default()
    }
}

fn quad(part: &mut Part, corners: [Vec3; 4], normal: Vec3) {
    let id = part.vertices.len() as u32;
    for (p, uv) in corners
        .into_iter()
        .zip([[0., 0.], [1., 0.], [1., 1.], [0., 1.]])
    {
        part.vertices.push(Vertex {
            position: p.into(),
            normal: normal.into(),
            uv,
        });
    }
    part.indices
        .extend([id, id + 1, id + 2, id, id + 2, id + 3]);
}
/// Four walls and a ceiling around `center`.
fn walls(part: &mut Part, center: Vec3, half: Vec3) {
    for (n, u) in [
        (Vec3::Z, Vec3::X),
        (Vec3::X, -Vec3::Z),
        (-Vec3::Z, -Vec3::X),
        (-Vec3::X, Vec3::Z),
    ] {
        let c = center + n * half;
        let (u, y) = (u * half, Vec3::Y * half.y);
        quad(part, [c - u - y, c + u - y, c + u + y, c - u + y], n);
    }
}
fn finish(color: u32, roughness: f32) -> Part {
    let channel = |shift: u32| ((color >> shift) & 255) as f32 / 255.;
    Part {
        color: [channel(16), channel(8), channel(0), 1.],
        roughness,
        ..surface("")
    }
}
/// A farmhouse about nine metres wide, and the panes that are lit in it.
pub fn farmhouse() -> [Asset; 2] {
    let mut plaster = finish(0x70766c, 0.9);
    let mut timber = finish(0x3e3329, 0.9);
    let mut slate = finish(0x4a4a52, 0.75);
    let mut panes = surface("");
    walls(&mut plaster, vec3(0., -0.4, 0.), vec3(4.4, 3., 5.4));
    walls(&mut timber, vec3(0., 3.7, 0.), vec3(4.6, 1.1, 5.6));
    // Gables, then a low roof with deep eaves.
    for z in [-1_f32, 1.] {
        let id = timber.vertices.len() as u32;
        for p in [
            vec3(-4.6, 4.8, 5.6 * z),
            vec3(4.6, 4.8, 5.6 * z),
            vec3(0., 7.1, 5.6 * z),
        ] {
            timber.vertices.push(Vertex {
                position: p.into(),
                normal: [0., 0., z],
                uv: [0.; 2],
            });
        }
        timber.indices.extend(if z > 0. {
            [id, id + 1, id + 2]
        } else {
            [id + 1, id, id + 2]
        });
    }
    for x in [-1_f32, 1.] {
        let eave = vec3(5.7 * x, 4.4, 0.);
        let ridge = vec3(0., 7.35, 0.);
        let z = Vec3::Z * 6.8 * x;
        let normal = vec3(0.46 * x, 0.89, 0.);
        quad(
            &mut slate,
            [eave + z, eave - z, ridge - z, ridge + z],
            normal,
        );
    }
    walls(&mut plaster, vec3(1.6, 7.2, -2.2), vec3(0.45, 1.1, 0.45));
    let mut pane = |p: Vec3, half: Vec2| {
        for z in [-1_f32, 1.] {
            let c = p * vec3(z, 1., z);
            let u = Vec3::X * half.x * z;
            let y = Vec3::Y * half.y;
            quad(
                &mut panes,
                [c - u - y, c + u - y, c + u + y, c - u + y],
                Vec3::Z * z,
            );
        }
    };
    pane(vec3(-2.6, 1., 5.44), vec2(0.62, 0.7));
    pane(vec3(0.2, 0.7, 5.44), vec2(0.5, 1.));
    pane(vec3(2.7, 1., 5.44), vec2(0.62, 0.7));
    pane(vec3(-1.5, 3.9, 5.66), vec2(0.5, 0.6));
    let asset = |parts| Asset {
        parts,
        ..Default::default()
    };
    [asset(vec![plaster, timber, slate]), asset(vec![panes])]
}

/// A cabin that hangs from its origin, and its band of lit windows.
pub fn gondola() -> [Asset; 2] {
    let mut shell = finish(0x7c2b2b, 0.5);
    let mut panes = surface("");
    walls(&mut shell, vec3(0., -2.75, 0.), vec3(1., 0.55, 1.6));
    walls(&mut shell, vec3(0., -1.1, 0.), vec3(1.02, 0.12, 1.62));
    walls(&mut shell, vec3(0., -0.5, 0.), vec3(0.06, 0.5, 0.06));
    walls(&mut panes, vec3(0., -1.7, 0.), vec3(0.97, 0.5, 1.57));
    [shell, panes].map(|part| Asset {
        parts: vec![part],
        ..Default::default()
    })
}
/// A gliding chough, wing tips raised, one unit across.
pub fn bird() -> Asset {
    let mut part = finish(0x0c0b10, 0.9);
    for x in [-1_f32, 1.] {
        for [a, b, c] in [
            [
                vec3(0., 0., 0.16),
                vec3(0., 0., -0.12),
                vec3(0.24 * x, 0.045, 0.05),
            ],
            [
                vec3(0., 0., -0.12),
                vec3(0.24 * x, 0.045, -0.05),
                vec3(0.24 * x, 0.045, 0.05),
            ],
            [
                vec3(0.24 * x, 0.045, 0.05),
                vec3(0.24 * x, 0.045, -0.05),
                vec3(0.5 * x, 0.02, 0.10),
            ],
            [
                vec3(0., 0., 0.10),
                vec3(0.05 * x, 0., 0.27),
                vec3(0., 0., 0.27),
            ],
        ] {
            let id = part.vertices.len() as u32;
            for p in [a, b, c] {
                part.vertices.push(Vertex {
                    position: p.into(),
                    normal: [0., 1., 0.],
                    uv: [0.; 2],
                });
            }
            part.indices.extend([id, id + 1, id + 2]);
        }
    }
    Asset {
        parts: vec![part],
        ..Default::default()
    }
}

fn size_at(p: Vec2) -> f32 {
    (TRUE_SIZE / p.length()).min(1.)
}

impl Vista {
    /// `land` is the mesh from `panorama`, built from the same seed and recipe.
    pub fn outskirts(&self, seed: u32, recipe: &Landscape, land: &Asset) -> Outskirts {
        let mut out = Outskirts::default();
        let (Some(site), Some(land)) = (self.site, land.parts.first()) else {
            return out;
        };
        let ground = Ground::new(&land.vertices);
        let sea = Field::new(site, recipe, seed).sea;
        let seed = recipe.seed.unwrap_or(seed);
        let dice = |k: u32| noise(seed.wrapping_mul(0x9e3779b1).wrapping_add(k));
        let eye = site.center.extend(4.);
        let ray = |turn: f32| {
            let (s, c) = (turn * TAU).sin_cos();
            vec2(s, -c)
        };

        // Clear of the roofs, with no hill between it and the terrace.
        let seen = |p: Vec2, lift: f32| {
            let way = p - eye.truncate();
            let slope =
                |p: Vec2, lift: f32| (ground.at(p) + lift - eye.z) / p.distance(eye.truncate());
            let aim = slope(p, lift);
            aim > -0.012
                && (6..30).all(|k| slope(eye.truncate() + way * (k as f32 / 30.), 0.) < aim)
        };

        // Every hill in front of another has its own fringe of trees.
        const BEARINGS: u32 = 1250;
        const STRIDE: f32 = 2.5;
        for i in 0..BEARINGS {
            let r = |k: u32| dice(i * 97 + k);
            let turn = (i as f32 + r(0)) / BEARINGS as f32;
            let way = ray(turn);
            let mut top = f32::MIN;
            let mut run = REACH.start;
            while run < REACH.end {
                let p = eye.truncate() + way * run;
                let slope = (ground.at(p) - eye.z) / run;
                let next = p + way * STRIDE;
                let falls = (ground.at(next) - eye.z) / (run + STRIDE) < slope;
                if slope > top && falls {
                    for k in 0..1 + i % 2 {
                        let q = p
                            + way * (STRIDE - (1.5 + 5. * k as f32) * (0.3 + r(3 + k)))
                            + way.perp() * (r(9 + k) - 0.5) * 1.6;
                        let y = ground.at(q);
                        if r(17 + k) < 0.86 * woods(q, y - sea, recipe.forest) {
                            let tall =
                                1058. / q.length().max(TRUE_SIZE) * (0.44 + 0.92 * r(21 + k));
                            let wide = tall * (0.17 + 0.10 * r(25 + k));
                            out.spruces.push((
                                Mat4::from_scale_rotation_translation(
                                    vec3(wide, tall, wide),
                                    Quat::from_rotation_y(TAU * r(29 + k)),
                                    vec3(q.x, y - 0.12, q.y),
                                ),
                                r(33 + k),
                            ));
                        }
                    }
                }
                top = top.max(slope);
                run += STRIDE;
            }
        }

        // Single trees and small groups stand about the pastures.
        for i in 0..1100 {
            let r = |k: u32| dice(500_000 + i * 61 + k);
            let p = ray(r(0)) * blend(128., 450., r(1));
            let height = ground.at(p) - sea;
            if woods(p, height, recipe.forest) > 0.1
                || !(2. ..76.).contains(&height)
                || recipe.forest * 1.7 < r(2)
                || !seen(p, 3.)
            {
                continue;
            }
            for k in 0..1 + (6. * r(3) * r(4)) as u32 {
                let size = size_at(p);
                let q = p + ray(r(5 + k)) * 5.5 * r(12 + k) * size;
                let tall = size * (3.2 + 4.6 * r(19 + k));
                let wide = tall * (0.20 + 0.16 * r(26 + k));
                out.spruces.push((
                    Mat4::from_scale_rotation_translation(
                        vec3(wide, tall, wide),
                        Quat::from_rotation_y(TAU * r(33 + k)),
                        vec3(q.x, ground.at(q) - 0.12, q.y),
                    ),
                    r(40 + k),
                ));
            }
        }

        // A wild valley keeps a few farms. A town spreads up the slopes.
        let farms = 12 + (110. * recipe.town) as u32;
        let mut house = |p: Vec2, k: u32, lit: bool| {
            let (y, grade) = (ground.at(p), ground.grade(p));
            if y < sea + 1.6 || grade.length() > 0.42 {
                return;
            }
            let size = size_at(p) * (0.86 + 0.34 * dice(k + 5));
            // The gable looks down the slope, a little off true.
            let yaw = f32::atan2(-grade.x, -grade.y) + 0.5 * (dice(k + 6) - 0.5);
            // The floor clears the highest corner and the plinth has to reach
            // the lowest.
            let turn = Quat::from_rotation_y(yaw);
            let corners = [(1., 1.), (-1., 1.), (1., -1.), (-1., -1.)].map(|(x, z)| {
                let c = turn * vec3(4.4 * x, 0., 5.4 * z) * size;
                ground.at(p + vec2(c.x, c.z))
            });
            let floor = corners.into_iter().fold(y, f32::max) + 0.2 * size;
            if corners.into_iter().any(|c| c < floor - 3.3 * size) {
                return;
            }
            out.houses.push((
                Mat4::from_scale_rotation_translation(
                    Vec3::splat(size),
                    turn,
                    vec3(p.x, floor, p.y),
                ),
                if lit { 1. } else { 0. },
            ));
        };
        let mut left = farms;
        for i in 0..farms * 12 {
            let k = 400_000 + i * 53;
            let turn = dice(k);
            let run = blend(190., 470., dice(k + 1).powf(1.2));
            let p = ray(turn) * run;
            let height = ground.at(p) - sea;
            if left == 0 || height > 66. || woods(p, height, recipe.forest) > 0.4 || !seen(p, 2.) {
                continue;
            }
            left -= 1;
            let count = 1 + (dice(k + 2) * dice(k + 3) * 5. * (0.4 + recipe.town)) as u32;
            for j in 0..count {
                let a = dice(k + 11 + j * 3);
                let away = if j == 0 {
                    0.
                } else {
                    13. + 16. * dice(k + 12 + j * 3)
                };
                let q = p + ray(a) * away * size_at(p);
                house(q, k + j * 7, dice(k + 31 + j) < 0.72);
            }
        }

        // One road climbs in hairpins to an inn. Take the most open slope of
        // several, so that its lamps can be seen from the terrace.
        let mut best: (f32, Vec<Vec2>) = (0., Vec::new());
        for i in 0..42 {
            let start = ray(-0.16 + 0.32 * (i as f32 + dice(700_000 + i)) / 42.) * 150.;
            let mut path = vec![start];
            let mut p = start;
            let mut side = if dice(700_100 + i) > 0.5 { 1. } else { -1. };
            let mut since = 0.;
            for step in 0..260 {
                let grade = ground.grade(p);
                let steep = grade.length();
                let height = ground.at(p) - sea;
                if height > 62. || p.length() > 400. || height < 1. {
                    break;
                }
                let up = if steep > 1e-3 {
                    grade / steep
                } else {
                    p.normalize()
                };
                let rise = (0.105 / steep.max(0.105)).min(1.);
                let size = size_at(p);
                since += 1.;
                if since > 24. + 22. * dice(700_200 + i * 300 + step) {
                    side = -side;
                    since = 0.;
                }
                p += (up * rise + up.perp() * side * (1. - rise * rise).sqrt()) * 4.2 * size;
                path.push(p);
            }
            let plain = path.iter().filter(|&&p| seen(p, 2.6)).count() as f32;
            let score = plain * (ground.at(p) - ground.at(start)).max(0.);
            if score > best.0 {
                best = (score, path);
            }
        }
        if best.0 > 600. && recipe.town > 0.05 {
            let path = &best.1;
            for (i, &p) in path.iter().enumerate().step_by(3) {
                let size = size_at(p);
                let q = p + vec2(0.9, 0.4) * size * (i % 2) as f32;
                out.lamps
                    .push((vec3(q.x, ground.at(q) + 2.6 * size, q.y), size));
            }
            // A leg is straight, so it has to clear the bumps along it.
            const LEG: usize = 5;
            let crest = |i: usize| {
                (path[i.saturating_sub(LEG)..path.len().min(i + LEG + 1)].iter())
                    .map(|&p| ground.at(p))
                    .fold(f32::MIN, f32::max)
            };
            let knots: Vec<_> = (0..path.len())
                .step_by(LEG)
                .map(|i| vec3(path[i].x, crest(i) + 1.5 * size_at(path[i]), path[i].y))
                .collect();
            out.road = knots.windows(2).map(|k| (k[0], k[1])).collect();
            for (k, p) in path.iter().rev().step_by(7).take(3).enumerate() {
                house(
                    *p + vec2(0., -7.) * size_at(*p),
                    800_000 + k as u32 * 9,
                    true,
                );
            }
        }
        self.ropeway(&ground, sea, recipe, &dice, &seen, &mut out);

        // A loose flock turning over the roofs, seen against the sky.
        let turn = -0.07 + 0.05 * dice(950_000);
        let hub = eye.truncate() + ray(turn) * 104.;
        for i in 0..11 {
            let r = |k: u32| dice(950_010 + i * 13 + k);
            let a = r(0) * 1.9;
            let run = 15. + 11. * r(1);
            let p = hub + ray(a / TAU) * run;
            out.birds.push((
                Mat4::from_scale_rotation_translation(
                    Vec3::splat(0.85 + 0.25 * r(2)),
                    // Banked into the turn.
                    Quat::from_rotation_y(-a + 0.25 * TAU) * Quat::from_rotation_z(0.42),
                    vec3(p.x, 17. + 9. * r(3), p.y),
                ),
                [hub.x, hub.y, 0.19 + 0.05 * r(4), 2.4 * r(5)],
            ));
        }
        out
    }

    /// Two cabins on one rope, from the edge of town to a high shoulder.
    fn ropeway(
        &self,
        ground: &Ground,
        sea: f32,
        recipe: &Landscape,
        dice: &impl Fn(u32) -> f32,
        seen: &impl Fn(Vec2, f32) -> bool,
        out: &mut Outskirts,
    ) {
        if recipe.town < 0.1 {
            return;
        }
        let mut best = (0_f32, Vec2::ZERO, Vec2::ZERO);
        for i in 0..60 {
            let turn = (-0.17 + 0.34 * dice(900_000 + i * 3)) * TAU;
            let way = vec2(turn.sin(), -turn.cos());
            let foot = way * 158.;
            let lean = (turn + 0.5 * (dice(900_001 + i * 3) - 0.5)).sin_cos();
            let head = foot + vec2(lean.0, -lean.1) * (130. + 90. * dice(900_002 + i * 3));
            let (a, b) = (ground.at(foot) - sea, ground.at(head) - sea);
            // Nothing between the stations may stand above the rope.
            let clear = (1..12).all(|k| {
                let t = k as f32 / 12.;
                let sag = 4. * t * (1. - t) * 3.;
                ground.at(foot.lerp(head, t)) - sea + 2. < blend(a, b, t) + 6. - sag
            });
            let rise = b - a;
            if a > 1.5
                && clear
                && b < 78.
                && rise > best.0
                && seen(head, 5.)
                && seen(foot.lerp(head, 0.4), 6.)
            {
                best = (rise, foot, head);
            }
        }
        let (rise, foot, head) = best;
        if rise < 14. {
            return;
        }
        let seat = |p: Vec2, lift: f32| vec3(p.x, ground.at(p) + lift * size_at(p), p.y);
        let (a, b) = (seat(foot, 7.), seat(head, 8.));
        let across = (b - a).with_y(0.).normalize().cross(Vec3::Y);
        let yaw = f32::atan2(b.x - a.x, b.z - a.z);
        for side in [-1_f32, 1.] {
            let off = across * side * 1.3 * size_at(foot);
            let (start, end) = if side > 0. { (a, b) } else { (b, a) };
            out.cabins.push(Cabin {
                base: start + off,
                travel: end - start,
                size: size_at(foot.lerp(head, 0.5)),
            });
            let mut rope = Mat4::from_scale_rotation_translation(
                vec3(0.09, 0.09, 1.),
                Quat::from_rotation_y(yaw),
                (a + b) * 0.5 + off,
            );
            rope.z_axis = (b - a).extend(0.);
            out.cable.push(rope);
        }
        for p in [foot, head] {
            let size = size_at(p);
            let y = ground.at(p);
            out.pylons.push(Mat4::from_scale_rotation_translation(
                vec3(3.4, 8., 3.4) * size,
                Quat::from_rotation_y(yaw),
                vec3(p.x, y + 3.6 * size, p.y),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outskirts_stand_on_the_drawn_hills() {
        let recipe = Landscape::default();
        let site = Site::new(vec2(0., 0.), vec2(22., 14.), 11.85);
        for seed in [613998, 1737324, 42, 7] {
            let v = generate(seed, site, &recipe).unwrap();
            let (land, _) = v.panorama(seed, &recipe);
            let ground = Ground::new(&land.parts[0].vertices);
            let o = v.outskirts(seed, &recipe, &land);
            assert!(o.spruces.len() > 400, "{} trees", o.spruces.len());
            assert!(!o.houses.is_empty());
            for (m, _) in &o.spruces {
                let p = m.w_axis.truncate();
                assert!((ground.at(vec2(p.x, p.z)) - p.y).abs() < 0.2);
            }
            for (m, _) in &o.houses {
                // The plinth reaches below the lowest corner of a slope.
                let p = m.w_axis.truncate();
                let c = [[4.4, 5.4], [-4.4, 5.4], [4.4, -5.4], [-4.4, -5.4]]
                    .map(|[x, z]| m.transform_point3(vec3(x, -3.4, z)));
                assert!(ground.at(vec2(p.x, p.z)) < p.y);
                assert!(
                    c.iter().all(|c| ground.at(vec2(c.x, c.z)) > c.y),
                    "a farmhouse floats"
                );
            }
        }
    }
}
