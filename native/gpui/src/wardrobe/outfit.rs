//! Street clothes for the unnamed guests: an overcoat, a scarf, a hat and an
//! umbrella, cut at load from measurements of the body that wears them. A ball
//! rolled over the suit or dress gives the cloth a shape that lies on shoulders
//! and hips and spans the hollows between them, as a heavy coat does.
use super::{Part, SkinVertex, hand_frame, on_head, smooth};
use crate::geometry::hash;
use glam::{Quat, Vec2, Vec3, Vec3Swizzles, vec2, vec3};
use std::{
    f32::consts::{PI, TAU},
    ops::Range,
};

/// What can be put on or left off, in the order of `Outfit::pieces`.
#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(usize)]
pub enum Piece {
    Coat,
    Scarf,
    Hat,
    Umbrella,
}
pub const PIECES: usize = 4;

/// What something is made of. `worn_street` in people.wgsl reads the number.
#[derive(Clone, Copy, PartialEq)]
#[repr(i8)]
enum Stuff {
    Wool,
    Lining,
    Horn,
    Felt,
    Ribbon,
    Silk,
    Steel,
    Wood,
    Knit,
}

/// Where clothes cover the body, in metres over the floor of the rest pose.
#[derive(Clone, Copy, Default)]
pub struct Hides {
    /// From here up the coat covers everything
    pub hem: f32,
    /// but for a V in front from here
    pub open: f32,
    /// to here,
    pub neck: f32,
    /// and the hands, by how far they are from the middle.
    pub wrist: f32,
    /// No hair shows over this under the hat.
    pub hair: f32,
}

pub struct Outfit {
    pub vertices: Vec<SkinVertex>,
    pub indices: Vec<u16>,
    pub pieces: [Range<u32>; PIECES],
    /// The same with fewer triangles.
    pub far: Vec<u16>,
    pub far_pieces: [Range<u32>; PIECES],
    pub hides: Hides,
}

/// Columns around the coat and rows from its hem to its neck.
const AROUND: usize = 88;
const DOWN: usize = 76;
/// The shell is measured on a grid that reaches over the shoulders.
const RINGS: usize = 96;
/// Metres up the shell that turn a ray by one radian over the shoulders.
const OVER: f32 = 0.2;
const TOP: f32 = 0.25;

#[derive(Clone, Copy)]
enum Crown {
    /// Pinched, with a dent along the top and a snapped brim.
    Fedora,
    /// A bell that sits low over the ears.
    Cloche,
    /// Flat cloth that hangs over on one side.
    Beret,
    /// The same with a peak, worn straight.
    Cap,
}

/// How one body's coat is cut.
struct Pattern {
    /// Metres of cloth above the knee.
    hem: f32,
    flare: f32,
    double: bool,
    belt: bool,
    /// How far below the armpits it opens, and the widest part of the lapel.
    open: f32,
    lapel: f32,
    /// How close it comes to the neck, in metres up the shell.
    high: f32,
    crown: Crown,
}

fn pattern(id: usize) -> Pattern {
    let base = Pattern {
        hem: 0.02,
        flare: 0.10,
        double: false,
        belt: false,
        open: 0.05,
        lapel: 0.074,
        high: if id.is_multiple_of(2) { 0.240 } else { 0.236 },
        crown: [Crown::Cloche, Crown::Fedora, Crown::Beret, Crown::Cap][id % 4],
    };
    match id {
        8 => Pattern {
            belt: true,
            flare: 0.22,
            open: 0.01,
            ..base
        },
        9 => Pattern {
            double: true,
            lapel: 0.090,
            open: 0.10,
            hem: -0.05,
            ..base
        },
        10 => Pattern {
            flare: 0.30,
            lapel: 0.095,
            open: 0.03,
            ..base
        },
        11 => Pattern {
            double: true,
            belt: true,
            open: 0.03,
            flare: 0.16,
            ..base
        },
        12 => Pattern {
            double: true,
            flare: 0.24,
            lapel: 0.082,
            open: 0.05,
            ..base
        },
        13 => Pattern {
            hem: 0.05,
            lapel: 0.062,
            open: 0.00,
            ..base
        },
        14 => Pattern {
            belt: true,
            double: true,
            flare: 0.17,
            open: 0.02,
            hem: -0.03,
            ..base
        },
        _ => Pattern {
            hem: 0.09,
            open: 0.08,
            ..base
        },
    }
}

/// Part of a body, with how its skin follows the bones.
type Grain = (Vec3, [u8; 4], [f32; 4]);

fn share(v: &Grain, bones: impl Fn(u8) -> bool) -> f32 {
    let own = v.1.iter().zip(v.2).filter(|&(&j, _)| bones(j));
    own.map(|(_, w)| w).sum()
}

/// How far out along a ray a ball last touches a cloud of points.
fn hull(points: &[Vec3], from: Vec3, way: Vec3, ball: f32) -> f32 {
    points.iter().fold(0., |far: f32, &p| {
        let d = p - from;
        let t = d.dot(way);
        let off = d.length_squared() - t * t;
        if t > -ball && off < ball * ball {
            far.max(t + (ball * ball - off).sqrt())
        } else {
            far
        }
    })
}

/// The coat without its details: how far the cloth is from a middle line, by
/// the bearing from the front and by metres up. Above the armpits the rays
/// tilt until they come over the shoulders.
struct Shell {
    lo: f32,
    level: f32,
    middle: Vec<f32>,
    reach: Vec<f32>,
}

impl Shell {
    fn ray(&self, turn: f32, up: f32) -> (Vec3, Vec3) {
        let row = (up.clamp(self.lo, 0.) - self.lo) / (TOP - self.lo) * (RINGS - 1) as f32;
        let (k, x) = (row as usize, row.fract());
        let z = self.middle[k] + (self.middle[(k + 1).min(RINGS - 1)] - self.middle[k]) * x;
        let tilt = (up / OVER).max(0.);
        let out = vec3(turn.sin(), 0., turn.cos());
        (
            vec3(0., self.level + up.min(0.), z),
            out * tilt.cos() + Vec3::Y * tilt.sin(),
        )
    }
    fn far(&self, turn: f32, up: f32) -> f32 {
        let c = (turn / TAU).rem_euclid(1.) * AROUND as f32;
        let r = ((up - self.lo) / (TOP - self.lo)).clamp(0., 1.) * (RINGS - 1) as f32;
        let (c0, r0) = (c as usize, (r as usize).min(RINGS - 2));
        let at = |c: usize, r: usize| self.reach[r * AROUND + c % AROUND];
        let (x, y) = (c - c0 as f32, r - r0 as f32);
        let low = at(c0, r0) + (at(c0 + 1, r0) - at(c0, r0)) * x;
        let high = at(c0, r0 + 1) + (at(c0 + 1, r0 + 1) - at(c0, r0 + 1)) * x;
        low + (high - low) * y
    }
    fn at(&self, turn: f32, up: f32) -> Vec3 {
        let (from, way) = self.ray(turn, up);
        from + way * self.far(turn, up)
    }
    fn face(&self, turn: f32, up: f32) -> (Vec3, Vec3) {
        let e = 0.012;
        let across = self.at(turn + 5. * e, up) - self.at(turn - 5. * e, up);
        let along = self.at(turn, (up + e).min(TOP)) - self.at(turn, (up - e).max(self.lo));
        (self.at(turn, up), across.cross(along).normalize_or(Vec3::Z))
    }
    /// The bearing of something `x` metres to the left of the buttons.
    fn front(&self, x: f32, up: f32) -> f32 {
        (x / self.far(0., up)).clamp(-1., 1.).asin()
    }
    /// The nearest place on the cloth, as a bearing and metres up.
    fn find(&self, p: Vec3) -> (f32, f32) {
        let up = p.y - self.level;
        let (from, _) = self.ray(0., up);
        let d = p - from;
        let turn = d.x.atan2(d.z);
        if up <= 0. {
            (turn, up.max(self.lo))
        } else {
            (turn, (up.atan2(d.xz().length()) * OVER).min(TOP))
        }
    }
}

struct Tailor {
    joints: Vec<Vec3>,
    grains: Vec<Grain>,
    shell: Shell,
    /// The hips and the hem, in metres over the floor.
    skirt: [f32; 2],
    out: Outfit,
}

impl Tailor {
    /// Bones and weights for cloth at `p`, from the body beneath it. Below the
    /// hips a coat hangs between the thighs and is pushed by both.
    fn fit(&self, p: Vec3, among: impl Fn(&Grain) -> bool) -> ([u8; 4], [f32; 4]) {
        let mut near = f32::MAX;
        let mut held = [0_f32; super::PALETTE];
        for pass in 0..2 {
            for g in self.grains.iter().filter(|g| among(g)) {
                let d = g.0.distance_squared(p);
                if pass == 0 {
                    near = near.min(d);
                } else if d < near + 0.004 {
                    let w = (-(d - near) / 0.0009).exp();
                    for (&j, x) in g.1.iter().zip(g.2) {
                        held[j as usize] += w * x;
                    }
                }
            }
        }
        let sum: f32 = held.iter().sum();
        held.iter_mut().for_each(|w| *w /= sum.max(1e-9));
        let [hips, hem] = self.skirt;
        let down = smooth(0.06, 0.62, (hips - p.y) / (hips - hem));
        if down > 0. && p.x.abs() < 0.34 {
            let front = p.z / p.xz().length().max(0.05);
            let follow = down * (0.60 + 0.32 * front * front);
            let left = smooth(-0.07, 0.07, p.x);
            held.iter_mut()
                .for_each(|w| *w *= 1. - smooth(0., 0.25, down));
            let rest = smooth(0., 0.25, down);
            held[1] += rest * (1. - follow);
            held[27] += rest * follow * left;
            held[30] += rest * follow * (1. - left);
        }
        let mut order: Vec<_> = (0..super::PALETTE).collect();
        order.sort_unstable_by(|&a, &b| held[b].total_cmp(&held[a]));
        let joints = [0, 1, 2, 3].map(|k| order[k]);
        let sum: f32 = joints.iter().map(|&j| held[j]).sum();
        (joints.map(|j| j as u8), joints.map(|j| held[j] / sum))
    }

    fn push(
        &mut self,
        grid: &[Vec<Vec3>],
        stuff: Stuff,
        shade: impl Fn(usize, usize) -> f32,
        hold: impl Fn(&Self, Vec3) -> ([u8; 4], [f32; 4]),
    ) {
        let (rows, cols) = (grid.len(), grid[0].len());
        let base = self.out.vertices.len();
        let round = grid[0][0].distance(grid[0][cols - 1]) < 1e-4;
        let mut run = vec![0.; cols];
        for r in 0..rows {
            let mut along = 0.;
            for c in 0..cols {
                let p = grid[r][c];
                let (c0, c1) = if round {
                    ((c + cols - 2) % (cols - 1), (c + 1) % (cols - 1))
                } else {
                    (c.saturating_sub(1), (c + 1).min(cols - 1))
                };
                let across = grid[r][c1] - grid[r][c0];
                let up = grid[(r + 1).min(rows - 1)][c] - grid[r.saturating_sub(1)][c];
                if r > 0 {
                    run[c] += p.distance(grid[r - 1][c]);
                }
                if c > 0 {
                    along += p.distance(grid[r][c - 1]);
                }
                let (joints, weights) = hold(self, p);
                let dark = (shade(r, c).clamp(0., 1.) * 127.) as i8;
                self.out.vertices.push(SkinVertex {
                    pos: p.into(),
                    normal: across.cross(up).normalize_or(Vec3::Y).into(),
                    uv: [along, run[c]],
                    weights,
                    joints,
                    open: [dark, 0, 0, stuff as i8],
                });
            }
        }
        for r in 0..rows - 1 {
            for c in 0..cols - 1 {
                let a = (base + r * cols + c) as u16;
                let (b, n) = (a + 1, cols as u16);
                self.out.indices.extend([a, b, a + n, a + n, b, b + n]);
            }
        }
    }

    fn cloth(p: &Grain) -> bool {
        share(p, |j| (6..=14).contains(&j) || (16..=24).contains(&j)) < 0.75
            && share(p, |j| j >= 25 && j != 27 && j != 30) < 0.5
    }

    /// A band that lies on the coat: a belt, a welt, a strap or an edge.
    fn band(&mut self, line: &[Vec3], half: impl Fn(f32) -> f32, lift: f32, stuff: Stuff) {
        const RISE: [[f32; 2]; 7] = [
            [-1., -0.2],
            [-1., 0.7],
            [-0.9, 1.],
            [0., 1.06],
            [0.9, 1.],
            [1., 0.7],
            [1., -0.2],
        ];
        let n = line.len();
        let grid: Vec<Vec<Vec3>> = RISE
            .iter()
            .map(|[x, h]| {
                (0..n)
                    .map(|k| {
                        let (turn, up) = self.shell.find(line[k]);
                        let (p, normal) = self.shell.face(turn, up);
                        let way = line[(k + 1).min(n - 1)] - line[k.saturating_sub(1)];
                        let side = normal.cross(way).normalize_or(Vec3::Y);
                        let q = p + side * (half(k as f32 / (n - 1) as f32) * x);
                        let (turn, up) = self.shell.find(q);
                        let (p, normal) = self.shell.face(turn, up);
                        p + normal * (lift * h)
                    })
                    .collect()
            })
            .collect();
        let dark = |r: usize, _| if r == 0 || r == 6 { 0.5 } else { 0. };
        self.push(&grid, stuff, dark, |t, p| t.fit(p, Self::cloth));
    }

    fn button(&mut self, turn: f32, up: f32, size: f32) {
        let (p, n) = self.shell.face(turn, up);
        let (x, y) = n.any_orthonormal_pair();
        let grid: Vec<Vec<Vec3>> = [
            [1., 0.0005],
            [1., 0.0045],
            [0.80, 0.0058],
            [0.68, 0.0044],
            [0.01, 0.0040],
        ]
        .iter()
        .map(|[r, h]| {
            (0..=14)
                .map(|k| {
                    let a = Vec2::from_angle(TAU * k as f32 / 14.) * (size * r);
                    p + x * a.x + y * a.y + n * *h
                })
                .collect()
        })
        .collect();
        let fixed = self.fit(p, Self::cloth);
        self.push(
            &grid,
            Stuff::Horn,
            |r, _| if r == 0 { 0.9 } else { 0. },
            |_, _| fixed,
        );
    }

    /// Two half circles of cloth around an arm, from inside the shoulder to
    /// the cuff, with the creases that an elbow leaves.
    fn sleeve(&mut self, side: usize, slim: f32) {
        let upper = [6, 16][side];
        let sign = 1. - 2. * side as f32;
        let [s, e, w] = [0, 1, 2].map(|k| self.joints[upper + k]);
        let arm: Vec<Vec3> = self
            .grains
            .iter()
            .filter(|g| g.0.x * sign > 0.)
            .filter(|g| share(g, |j| (upper as u8 - 1..=upper as u8 + 2).contains(&j)) > 0.3)
            .filter(|g| share(g, |j| j > upper as u8 + 2 && j < upper as u8 + 9) < 0.3)
            .map(|g| g.0)
            .collect();
        let start = s + vec3(-sign * 0.034, 0.004, 0.);
        let end = w + (e - w).normalize() * 0.006;
        const RUN: usize = 46;
        const LOOP: usize = 30;
        // Round the elbow off.
        let path = |t: f32| {
            let bend = 0.5;
            let a = start.lerp(e, (t / bend).min(1.));
            let b = e.lerp(end, ((t - bend) / (1. - bend)).max(0.));
            let soft = (-((t - bend) / 0.09).powi(2)).exp() * 0.018;
            (if t < bend { a } else { b }) + ((start + end) * 0.5 - e).normalize() * soft
        };
        let arm_way = (e - s).normalize();
        let seed = hash(upper + self.grains.len());
        let length = start.distance(e) + e.distance(end);
        let mut grid = vec![];
        for r in 0..=RUN {
            let t = r as f32 / RUN as f32;
            let p = path(t);
            let way = (path((t + 0.02).min(1.)) - path((t - 0.02).max(0.))).normalize();
            let square = vec3(sign, -0.18, 0.).normalize();
            let way = square.lerp(way, smooth(0., 0.30, t)).normalize_or(arm_way);
            let ahead = (Vec3::Z - way * way.z).normalize();
            let out = way.cross(ahead) * sign;
            let plain = [0.084, 0.079, 0.073, 0.068, 0.062, 0.060, 0.058];
            let k = t * 6.;
            let (k0, x) = ((k as usize).min(5), k - (k as usize).min(5) as f32);
            let plain = slim * (plain[k0] + (plain[k0 + 1] - plain[k0]) * x);
            grid.push(
                (0..=LOOP)
                    .map(|c| {
                        let a = TAU * (c % LOOP) as f32 / LOOP as f32;
                        let d = ahead * a.cos() + out * a.sin();
                        let snug = hull(&arm, p, d, 0.04) - 0.04 + 0.011;
                        let far = snug.max(plain);
                        // The cloth bunches in the crook and hangs in loose
                        // rings above the cuff.
                        let crook =
                            (-((t - 0.5) / 0.10).powi(2)).exp() * (0.4 + 0.6 * a.cos().max(0.));
                        let cuff = smooth(0.62, 0.92, t) * (1. - smooth(0.965, 1., t));
                        let q = t * length;
                        let wave = (q * 210. + 2.2 * (a + 5. * seed).sin() + 9. * seed).sin();
                        let slack = (q * 128. + 2.9 * (a * 1. + seed * 11.).sin()).sin();
                        let pull = (a * 3. + q * 26. + seed * 7.).sin() * smooth(0.02, 0.2, t);
                        p + d
                            * (far + 0.0042 * crook * wave + 0.0030 * cuff * slack + 0.0016 * pull)
                    })
                    .collect::<Vec<_>>(),
            );
        }
        // The cuff turns in, and shows a dark lining around the wrist.
        let last = grid[RUN].clone();
        let middle = path(1.);
        let back = (e - w).normalize();
        for (shrink, up) in [(0.99, -0.004), (0.94, -0.004), (0.90, 0.006), (0.84, 0.05)] {
            grid.push(
                last.iter()
                    .map(|p| middle + (*p - middle) * shrink + back * up)
                    .collect(),
            );
        }
        let (own, other) = (upper as u8, 22 - upper as u8);
        let hold = move |t: &Self, p: Vec3| {
            t.fit(p, |g| {
                g.0.x * sign > -0.02
                    && share(g, |j| (own - 1..=own + 8).contains(&j)) > 0.05
                    && share(g, |j| (other..=other + 8).contains(&j)) < 0.01
                    && share(g, |j| j > own + 2 && j < own + 9) < 0.5
            })
        };
        let dark = |r: usize, _| {
            if r >= RUN + 3 {
                0.85
            } else {
                0.35 * (1. - smooth(0., 9., r as f32))
            }
        };
        if sign < 0. {
            grid.iter_mut().for_each(|ring| ring.reverse());
        }
        self.push(&grid[..RUN + 3], Stuff::Wool, dark, hold);
        self.push(
            &grid[RUN + 2..],
            Stuff::Lining,
            |r, _| 0.5 + 0.3 * r as f32,
            hold,
        );
    }

    /// The edge of the cloth around the neck: a V in front that closes at the
    /// first button.
    fn neckline(&self, turn: f32, cut: &Pattern) -> f32 {
        let open = cut.open;
        let high = cut.high - 0.012 * (1. - turn.cos()) * 0.5;
        let t = (turn.abs() / 0.72).min(1.);
        -open + (high + open) * t * (1.42 - 0.42 * t)
    }

    /// Lapels that fold back from the opening and run into a collar, which
    /// stands at the nape and falls over the shoulders.
    fn collar(&mut self, cut: &Pattern) {
        const ALONG: usize = 132;
        let line: Vec<(Vec3, f32)> = (0..=ALONG)
            .map(|k| {
                // Denser in front, where the line is long.
                let x = 2. * k as f32 / ALONG as f32 - 1.;
                let turn = PI * (1. - x.abs().powf(0.62)) * if x < 0. { 1. } else { -1. };
                (self.shell.at(turn, self.neckline(turn, cut)), turn.abs())
            })
            .collect();
        // Half way up each side a notch parts collar and lapel.
        let notch = 0.56;
        let wide = |turn: f32| {
            let lapel = cut.lapel * (0.16 + 0.84 * smooth(0.02, notch - 0.05, turn));
            let collar = 0.062 + 0.010 * (1. - smooth(notch, 1.1, turn));
            let gap = 1. - 0.62 * (-((turn - notch) / 0.040).powi(2)).exp();
            let own = smooth(notch - 0.02, notch + 0.02, turn);
            (lapel + (collar - lapel) * own) * gap
        };
        // Metres out over the cloth as a share of the width, and height over
        // it: flat on the chest and raised at the neck.
        const FOLD: [[f32; 4]; 10] = [
            [0.00, -0.004, 0.02, -0.006],
            [-0.02, 0.005, -0.10, 0.016],
            [0.02, 0.0105, -0.10, 0.030],
            [0.10, 0.0125, 0.02, 0.0365],
            [0.25, 0.0115, 0.22, 0.033],
            [0.50, 0.0100, 0.50, 0.021],
            [0.78, 0.0086, 0.78, 0.0125],
            [0.97, 0.0076, 0.97, 0.0090],
            [1.00, 0.0054, 1.00, 0.0060],
            [0.97, 0.0010, 0.97, 0.0010],
        ];
        // Past the edge lies its shadow: metres out and up, over the coat.
        const SHADE: [[f32; 2]; 3] = [[-0.004, 0.0032], [0.005, 0.0030], [0.017, 0.0012]];
        let fold = FOLD.iter().map(|&f| (f, 0.));
        let shadow = SHADE.iter().map(|&[x, h]| ([1., h, 1., h], x));
        let grid: Vec<Vec<Vec3>> = fold
            .chain(shadow)
            .map(|(f, past)| {
                (0..=ALONG)
                    .map(|k| {
                        let (from, turn) = line[k];
                        let way = line[(k + 1).min(ALONG)].0 - line[k.saturating_sub(1)].0;
                        let stand = smooth(0.35, 1.0, turn);
                        let [a, h] = [0, 1].map(|i| f[i] + (f[i + 2] - f[i]) * stand);
                        let (x, up) = self.shell.find(from);
                        let (_, normal) = self.shell.face(x, up.min(TOP - 0.02));
                        let mut away = way.cross(normal).normalize_or(Vec3::NEG_Y);
                        // At the button both lapels point straight out.
                        let tip = 1. - smooth(0., 0.16, turn);
                        let outward = if k < ALONG / 2 { Vec3::X } else { Vec3::NEG_X };
                        away = away.lerp(outward, 0.7 * tip).normalize_or(away);
                        let out = a * wide(turn) + past;
                        let mut p = from;
                        let steps = 6;
                        let mut normal = normal;
                        for _ in 0..steps {
                            p += away * (out / steps as f32);
                            let (x, up) = self.shell.find(p);
                            (p, normal) = self.shell.face(x, up);
                            away = (away - normal * away.dot(normal)).normalize_or(away);
                        }
                        let lift = normal.lerp(Vec3::Y, 0.55 * stand * (1. - a).clamp(0., 1.));
                        p + lift.normalize() * h
                    })
                    .collect()
            })
            .collect();
        let (fold, shadow) = grid.split_at(FOLD.len());
        let hold = |t: &Self, p| {
            t.fit(p, |g| {
                Self::cloth(g) && share(g, |j| j == 25 || j == 26) < 0.2
            })
        };
        self.push(
            fold,
            Stuff::Wool,
            |r, _| [0.9, 0.5, 0.1, 0., 0., 0., 0., 0., 0.25, 0.95][r],
            hold,
        );
        self.push(shadow, Stuff::Wool, |r, _| [0.9, 0.55, 0.][r], hold);
    }

    fn coat(&mut self, id: usize, cut: &Pattern) {
        let lo = self.shell.lo;
        let seed = id as f32 * 1.9;
        let hips = self.skirt[0] - self.shell.level;
        let mut grid: Vec<Vec<Vec3>> = (0..=DOWN)
            .map(|r| {
                let s = r as f32 / DOWN as f32;
                (0..=AROUND)
                    .map(|c| {
                        let turn = TAU * (c % AROUND) as f32 / AROUND as f32 + PI;
                        let bearing = (turn + PI).rem_euclid(TAU) - PI;
                        let up = lo + (self.neckline(bearing, cut) - lo) * s;
                        let (from, way) = self.shell.ray(turn, up);
                        let depth = ((hips + 0.10 - up) / (hips + 0.10 - lo)).clamp(0., 1.);
                        // Folds start at the hips and deepen down to the hem.
                        let a = bearing + 0.10 * (3. * bearing + seed).sin();
                        let fold = (7. * a + seed).sin() + 0.45 * (11. * a - 2. * seed).sin();
                        let hang = (0.004 + 0.055 * cut.flare) * depth.powf(1.3) * fold;
                        // Above it the cloth is drawn from the arms to the button.
                        let drag = (34. * up + 5. * bearing.abs() + seed).sin()
                            * smooth(0.75, 1.1, bearing.abs())
                            * (1. - smooth(1.3, 2.2, bearing.abs()));
                        let chest = (1. - smooth(0.02, 0.10, up)) * (1. - depth);
                        from + way * (self.shell.far(turn, up) + hang + 0.0022 * drag * chest)
                    })
                    .collect()
            })
            .collect();
        // The hem is folded up inside.
        let (from, _) = self.shell.ray(0., lo);
        let inside = |row: &[Vec3], by: f32, up: f32| -> Vec<Vec3> {
            let inward =
                |p: &Vec3| *p - (*p - from).with_y(0.).normalize_or_zero() * by + Vec3::Y * up;
            row.iter().map(inward).collect()
        };
        let lining: Vec<_> = [12, 8, 5, 2]
            .iter()
            .map(|&r| inside(&grid[r], 0.013, 0.))
            .collect();
        let fold = [(0.011, 0.004), (0.008, -0.003), (0.002, -0.004)]
            .map(|(by, up)| inside(&grid[0], by, up));
        let lining: Vec<_> = lining.into_iter().chain([fold[0].clone()]).collect();
        grid.splice(0..0, fold);
        let neck = grid.len() - 1;
        let shade = move |r: usize, c: usize| {
            // Under the arms, and under the collar.
            let bearing = (TAU * c as f32 / AROUND as f32).rem_euclid(PI) - PI / 2.;
            let arm =
                (-(bearing / 0.35).powi(2)).exp() * smooth(0.52, 0.70, r as f32 / neck as f32);
            (0.55 * arm).max(0.8 * smooth(0.93, 1., r as f32 / neck as f32))
        };
        self.push(&grid, Stuff::Wool, shade, |t, p| t.fit(p, Self::cloth));
        self.push(
            &lining,
            Stuff::Lining,
            |r, _| 0.95 - 0.1 * r as f32,
            |t, p| t.fit(p, Self::cloth),
        );

        // The edge of the front that lies on top, from the lapel to the hem.
        let gents = !id.is_multiple_of(2);
        let over = if cut.double { 0.085 } else { 0.022 } * if gents { -1. } else { 1. };
        let edge: Vec<Vec3> = (0..46)
            .map(|k| {
                let up = -cut.open - 0.012 + (lo + 0.003 + cut.open + 0.012) * k as f32 / 45.;
                let x = over * smooth(0., 0.06, -cut.open - up + 0.02);
                self.shell.at(self.shell.front(x, up), up)
            })
            .collect();
        let rows = if cut.double { 3 } else { 4 };
        let mut buttons = vec![];
        for k in 0..rows {
            let up = -cut.open - 0.030 - 0.105 * k as f32;
            if cut.double {
                buttons.extend([
                    (self.shell.front(0.062, up), up),
                    (self.shell.front(-0.062, up), up),
                ]);
            } else {
                buttons.push((self.shell.front(0., up), up));
            }
        }
        self.band(&edge, |_| 0.0035, 0.0042, Stuff::Wool);
        for (turn, up) in buttons {
            self.button(turn, up, if cut.double { 0.0145 } else { 0.0135 });
        }
        // Welted pockets, slanted to the hand.
        for side in [-1., 1.] {
            let line: Vec<Vec3> = (0..12)
                .map(|k| {
                    let t = k as f32 / 11. - 0.5;
                    self.shell
                        .at(side * (0.86 + 0.17 * t), hips + 0.045 - 0.145 * t)
                })
                .collect();
            self.band(
                &line,
                |t| 0.021 * (1. - (2. * t - 1.).abs().powi(16)),
                0.0055,
                Stuff::Wool,
            );
        }
        if cut.belt {
            let waist = self.joints[2].y + 0.055 - self.shell.level;
            let line: Vec<Vec3> = (0..=72)
                .map(|k| self.shell.at(TAU * k as f32 / 72. + 0.35, waist))
                .collect();
            self.band(&line, |_| 0.024, 0.0075, Stuff::Wool);
            // Tied in front, with one end hanging.
            for (x, drop) in [(0.030_f32, 0.23), (-0.012, 0.17)] {
                let line: Vec<Vec3> = (0..14)
                    .map(|k| {
                        let t = k as f32 / 13.;
                        let up = waist - drop * t;
                        self.shell
                            .at(self.shell.front(x + 0.03 * x.signum() * t, up), up)
                    })
                    .collect();
                self.band(&line, |_| 0.021, 0.0125, Stuff::Wool);
            }
            let knot: Vec<Vec3> = (0..7)
                .map(|k| {
                    self.shell.at(
                        self.shell
                            .front(0.012 * (k as f32 / 3. - 1.) * 2.2 + 0.008, waist),
                        waist,
                    )
                })
                .collect();
            self.band(
                &knot,
                |t| 0.030 * (1. - 0.3 * (2. * t - 1.).powi(4)),
                0.021,
                Stuff::Wool,
            );
        }
        for side in 0..2 {
            self.sleeve(side, if gents { 1. } else { 0.86 });
        }
        self.collar(cut);
    }

    /// Wound once around the neck, with its ends tucked into the coat.
    fn scarf(&mut self, cut: &Pattern) {
        let neck = self.joints[25];
        let skin: Vec<Vec3> = self
            .grains
            .iter()
            .map(|g| g.0)
            .filter(|p| (neck.y - 0.05..neck.y + 0.09).contains(&p.y) && p.x.abs() < 0.10)
            .collect();
        let centre = vec3(0., neck.y + 0.018, neck.z + 0.008);
        let grid: Vec<Vec<Vec3>> = (0..=18)
            .map(|r| {
                let a = PI + TAU * (r % 18) as f32 / 18.;
                (0..=52)
                    .map(|c| {
                        let turn = TAU * (c % 52) as f32 / 52.;
                        let out = vec3(turn.sin(), 0., turn.cos());
                        let front = turn.cos().max(0.);
                        let hug = hull(&skin, centre, out, 0.03) - 0.03;
                        let wind = a + 0.7 * turn.sin();
                        let crease = 1.
                            + 0.16 * (3. * wind + turn).sin()
                            + 0.09 * (7. * wind - 2. * turn).sin();
                        let (thick, tall) = (0.019 + 0.008 * front, 0.040 + 0.006 * front);
                        let tilt = vec3(0., -0.030 * front, 0.014 * front);
                        centre
                            + tilt
                            + out * (hug + 0.012 + thick * (1. + a.cos() * crease))
                            + Vec3::Y * (tall * a.sin() * crease)
                    })
                    .collect()
            })
            .collect();
        self.push(
            &grid,
            Stuff::Knit,
            |_, _| 0.1,
            |t, p| t.fit(p, |g| share(g, |j| j == 26 || j >= 33) < 0.3),
        );
        // What shows in the opening of the coat.
        let fill: Vec<Vec<Vec3>> = (0..=16)
            .map(|r| {
                let s = r as f32 / 16.;
                (0..=20)
                    .map(|c| {
                        let x = c as f32 / 10. - 1.;
                        let turn = 0.95 * x;
                        let high = 0.245;
                        let low = -cut.open - 0.05;
                        let up = low + (high - low) * s;
                        let (p, n) = self.shell.face(turn, up.min(TOP - 0.006));
                        let fold = (9. * x + 3.4 * s + (4. * s).sin()).sin();
                        p + n * (-0.010 + 0.0035 * fold + 0.004 * (1. - x.abs()))
                    })
                    .collect()
            })
            .collect();
        self.push(
            &fill,
            Stuff::Knit,
            |r, _| 0.5 * (1. - r as f32 / 16.),
            |t, p| t.fit(p, Self::cloth),
        );
    }

    fn hat(&mut self, cut: &Pattern, head: &[Vec3], height: f32) {
        let gents = matches!(cut.crown, Crown::Fedora);
        let soft = matches!(cut.crown, Crown::Beret | Crown::Cap);
        let line = height
            - match cut.crown {
                Crown::Fedora => 0.080,
                Crown::Cloche => 0.084,
                Crown::Beret => 0.062,
                Crown::Cap => 0.070,
            };
        self.out.hides.hair = line - 0.004;
        let above: Vec<Vec3> = head.iter().copied().filter(|p| p.y > line).collect();
        let (near, far) = above
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.z), b.max(p.z)));
        let centre = vec3(0., line, (near + far) * 0.5);
        let crest = above.iter().fold(0_f32, |h, p| h.max(p.y)) - line;
        let tall = (crest + 0.008).max(if gents { 0.112 } else { 0. });
        const LOOP: usize = 56;
        let flat: Vec<Vec3> = above.iter().map(|p| p.with_y(line)).collect();
        let girth: Vec<f32> = (0..LOOP)
            .map(|c| {
                let a = TAU * c as f32 / LOOP as f32;
                hull(&flat, centre, vec3(a.sin(), 0., a.cos()), 0.06) - 0.06 + 0.011
            })
            .collect();
        let girth: Vec<f32> = (0..LOOP)
            .map(|c| {
                (0..7)
                    .map(|k| girth[(c + LOOP + k - 3) % LOOP])
                    .sum::<f32>()
                    / 7.
            })
            .collect();
        // Tipped back a little, and to one side.
        let (side, back) = match cut.crown {
            Crown::Fedora => (0.045, -0.075),
            Crown::Cloche => (-0.05, -0.10),
            Crown::Beret => (-0.13, -0.10),
            Crown::Cap => (0.03, -0.06),
        };
        let tip = Quat::from_rotation_z(side) * Quat::from_rotation_x(back);
        let ring = |far: &dyn Fn(f32, f32) -> Vec2| -> Vec<Vec3> {
            (0..=LOOP)
                .map(|c| {
                    let a = TAU * (c % LOOP) as f32 / LOOP as f32;
                    let q = far(a, girth[c % LOOP]);
                    centre + tip * vec3(q.x * a.sin(), q.y, q.x * a.cos())
                })
                .collect()
        };
        let crown = |a: f32, r: f32, t: f32| -> Vec2 {
            // Up the side, over a rounded edge and in to the middle.
            let (side, over) = ((t / 0.62).min(1.), ((t - 0.62) / 0.38).clamp(0., 1.));
            if soft {
                let bulge = if matches!(cut.crown, Crown::Beret) {
                    0.036 + 0.020 * a.sin()
                } else {
                    0.033 + 0.013 * a.cos()
                };
                let (side, over) = (
                    (t / 0.42).min(1.),
                    ((t - 0.42) / 0.58).clamp(0., 1.) * PI * 0.5,
                );
                let pleat = 0.0022 * (8. * a).cos() * side * over.cos();
                let wide = r + bulge * (side * PI * 0.5).sin();
                vec2(
                    (wide * over.cos().powf(0.68) + pleat).max(0.001),
                    tall * (0.26 * side + 0.74 * over.sin()),
                )
            } else if gents {
                let edge = 1. - (1. - over).powf(2.2);
                let x = r * (1. - 0.085 * side * side) * (1. - 0.999 * over.powf(1.25));
                let wide = (x * a.sin()).abs();
                let dent = 0.030 * (1. - smooth(0.008, 0.050, wide)) * smooth(0.15, 0.75, over);
                let slope = 0.012 * a.cos() * side;
                let pinch = 0.011
                    * (-((a.abs().min(TAU - a) - 0.55) / 0.26).powi(2)).exp()
                    * smooth(0.35, 1., side);
                vec2(
                    x - pinch * (1. - over),
                    tall * (0.86 * side + 0.14 * edge) + slope - dent,
                )
            } else {
                let b = t * PI * 0.5;
                vec2(r * b.cos().powf(0.62).max(0.001), tall * b.sin().powf(0.92))
            }
        };
        let mut grid: Vec<Vec<Vec3>> = vec![];
        let brim = |a: f32| {
            let front = a.cos();
            if soft {
                let peak = if matches!(cut.crown, Crown::Cap) {
                    smooth(0.42, 0.86, front)
                } else {
                    0.
                };
                (0.001 + 0.060 * peak, -0.024 * peak)
            } else if gents {
                let wide = 0.058 + 0.004 * front;
                // Snapped down in front, curled up at the sides and back.
                (
                    wide,
                    -0.013 * front.max(0.)
                        + 0.013 * (1. - front.max(0.)) * (0.5 + 0.5 * a.sin().abs()),
                )
            } else {
                (0.030 + 0.010 * front.max(0.), -0.026 - 0.006 * front)
            }
        };
        let edge = |x: f32, h: f32| {
            move |a: f32, r: f32| {
                let (wide, drop) = brim(a);
                vec2(r + wide * x, drop * x.max(0.).powf(1.7) + h)
            }
        };
        for (x, h) in [
            (-0.10, 0.006),
            (0., -0.002),
            (0.5, -0.0015),
            (0.97, -0.0012),
            (1., 0.001),
            (0.97, 0.003),
            (0.66, 0.0028),
            (0.33, 0.0028),
            (0.06, 0.003),
        ] {
            grid.push(ring(&edge(x, h)));
        }
        for k in 0..=22 {
            let t = k as f32 / 22.;
            grid.push(ring(&|a, r| crown(a, r, t) + Vec2::Y * (0.004 * (1. - t))));
        }
        let bone = |_: &Self, _: Vec3| ([26, 0, 0, 0], [1., 0., 0., 0.]);
        let dark = |r: usize, _| {
            [1., 0.95, 0.75, 0.5, 0.1, 0., 0., 0.05, 0.3]
                .get(r)
                .copied()
                .unwrap_or(0.)
        };
        self.push(
            &grid,
            if soft { Stuff::Wool } else { Stuff::Felt },
            dark,
            bone,
        );
        if soft {
            return;
        }
        // The inside, for whoever looks up under the brim.
        let high = if gents { 0.27 } else { 0.20 };
        let band: Vec<Vec<Vec3>> = [
            [0., 0.0005],
            [0.004, 0.003],
            [0.35, 0.0034],
            [0.95, 0.003],
            [1., 0.0005],
        ]
        .iter()
        .map(|&[t, lift]| ring(&|a, r| crown(a, r, t * high) + vec2(lift, 0.004)))
        .collect();
        self.push(
            &band,
            Stuff::Ribbon,
            |r, _| if r == 0 { 0.7 } else { 0. },
            bone,
        );
        // A flat bow on the left.
        let bow: Vec<Vec<Vec3>> = (0..=8)
            .map(|r| {
                let y = r as f32 / 8.;
                (0..=12)
                    .map(|c| {
                        let x = c as f32 / 6. - 1.;
                        let a = PI / 2. + 0.25 * x;
                        let k = a / TAU * LOOP as f32;
                        let g = girth[k as usize % LOOP];
                        let tight = 1. - 0.45 * (-(x / 0.22).powi(2)).exp();
                        let q = crown(a, g, high * (0.5 + (y - 0.5) * 0.92 * tight));
                        let puff = 0.0045
                            + 0.0035 * (1. - (x.abs() - 0.55).abs() * 1.8).max(0.) * (PI * y).sin();
                        centre
                            + tip
                                * (vec3(a.sin(), 0., a.cos()) * (q.x + puff)
                                    + Vec3::Y * (q.y + 0.004))
                    })
                    .collect()
            })
            .collect();
        self.push(
            &bow,
            Stuff::Ribbon,
            |_, c| if c == 6 { 0.6 } else { 0. },
            bone,
        );
    }

    /// Open, and made around the closed right hand that carries it. Its shaft
    /// runs along the thumb.
    fn umbrella(&mut self) {
        let wrist = self.joints[18];
        let palm = self.joints[19] - wrist;
        let frame = hand_frame(palm, self.joints[22] - wrist);
        let (up, side) = (frame.y_axis, frame.x_axis);
        let grip = wrist + palm * 0.80 - side * 0.022;
        let (x, z) = (side, frame.z_axis);
        let tube = |t: &mut Self, line: &[(Vec3, f32)], stuff: Stuff| {
            let n = line.len();
            let grid: Vec<Vec<Vec3>> = (0..n)
                .map(|k| {
                    let way =
                        (line[(k + 1).min(n - 1)].0 - line[k.saturating_sub(1)].0).normalize_or(up);
                    let a = way.cross(x + z * 0.3).normalize();
                    let b = way.cross(a);
                    (0..=8)
                        .map(|c| {
                            let q = Vec2::from_angle(TAU * c as f32 / 8.) * line[k].1;
                            line[k].0 + a * q.x + b * q.y
                        })
                        .collect()
                })
                .collect();
            t.push(
                &grid,
                stuff,
                |_, _| 0.,
                |_, _| ([18, 0, 0, 0], [1., 0., 0., 0.]),
            );
        };
        const APEX: f32 = 0.93;
        let hook: Vec<_> = (0..=14)
            .map(|k| {
                let t = k as f32 / 14.;
                let p = if t < 0.45 {
                    up * (0.075 - 0.155 * (t / 0.45))
                } else {
                    let a = PI * 1.05 * (t - 0.45) / 0.55;
                    up * (-0.080 - 0.032 * a.sin()) + z * (0.032 * (1. - a.cos()))
                };
                (grip + p, 0.0105 - 0.002 * smooth(0.9, 1., t))
            })
            .collect();
        tube(self, &hook, Stuff::Wood);
        let shaft = [0.07, 0.3, 0.6, 0.90].map(|h| (grip + up * h, 0.0052));
        tube(self, &shaft, Stuff::Steel);
        let spike = [0.90, 0.95, 1.00].map(|h| (grip + up * h, 0.0075 * (1.03 - h) / 0.13 + 0.001));
        tube(self, &spike, Stuff::Wood);
        const RIBS: usize = 8;
        const GORE: usize = 6;
        let dome = |a: f32, r: f32, sink: f32| {
            let gore = TAU / RIBS as f32;
            let off = (a / gore - (a / gore).round()).abs() * 2.;
            // Silk is straight between two ribs and sags toward its edge.
            let straight = (gore * 0.5).cos() / (gore * 0.5 * off).cos();
            let hollow =
                1. - (1. - straight) * (1. - off).min(1.) - 0.045 * r * (1. - off * off).max(0.);
            let far = 0.505 * r * (1. - 0.075 * (1. - (1. - off).powi(2)) * r);
            let drop = 0.175 * r.powf(1.9) + 0.012 * r * (1. - (1. - off).powi(2)) * hollow;
            grip + up * (APEX - drop - sink) + (x * a.sin() + z * a.cos()) * far
        };
        for (sink, stuff, flip) in [(0., Stuff::Silk, false), (0.0025, Stuff::Silk, true)] {
            let grid: Vec<Vec<Vec3>> = (0..=12)
                .map(|r| {
                    let mut ring: Vec<Vec3> = (0..=RIBS * GORE)
                        .map(|c| {
                            let a = TAU * (c % (RIBS * GORE)) as f32 / (RIBS * GORE) as f32;
                            dome(a, (r as f32 / 12.).max(0.004), sink)
                        })
                        .collect();
                    if !flip {
                        ring.reverse();
                    }
                    ring
                })
                .collect();
            let shade = if flip { 0.55 } else { 0. };
            self.push(
                &grid,
                stuff,
                |_, _| shade,
                |_, _| ([18, 0, 0, 0], [1., 0., 0., 0.]),
            );
        }
        for rib in 0..RIBS {
            let a = TAU * rib as f32 / RIBS as f32;
            let line: Vec<_> = (0..=8)
                .map(|k| (dome(a, 0.02 + 1.0 * k as f32 / 8., 0.005), 0.0022))
                .collect();
            tube(self, &line, Stuff::Steel);
            let runner = grip + up * 0.60;
            tube(
                self,
                &[(runner, 0.0020), (dome(a, 0.48, 0.008), 0.0020)],
                Stuff::Steel,
            );
        }
    }
}

/// Measure a dressed body and cut everything for it.
pub fn cut(
    v: &[SkinVertex],
    i: &[u16],
    parts: &[Part],
    joints: &[Vec3],
    id: usize,
    height: f32,
) -> Outfit {
    let cut = pattern(id);
    let mut body = vec![];
    let mut head = vec![];
    let mut first = 0;
    for p in parts {
        let mut own = i[first..first + p.indices].to_vec();
        first += p.indices;
        own.sort_unstable();
        own.dedup();
        for v in own.iter().map(|&k| &v[k as usize]) {
            if p.kind == "skin" && on_head(v) > 0.9 {
                head.push(Vec3::from(v.pos));
            }
            if matches!(p.kind.as_str(), "skin" | "suit" | "dress") && on_head(v) < 0.95 {
                body.push((Vec3::from(v.pos), v.joints, v.weights));
            }
        }
    }
    // A few thousand points describe a body as well as all of them.
    let step = (body.len() / 5200).max(1);
    let grains: Vec<Grain> = body.into_iter().step_by(step).collect();
    let level = joints[6].y - 0.125;
    let hem = joints[28].y + cut.hem;
    let lo = hem - level;
    let trunk: Vec<Vec3> = grains
        .iter()
        .filter(|g| Tailor::cloth(g) && g.0.y > hem - 0.05)
        .filter(|g| share(g, |j| (6..=14).contains(&j) || (16..=24).contains(&j)) < 0.45)
        .filter(|g| g.0.y < joints[25].y + 0.012)
        .map(|g| g.0)
        .collect();
    let row = |r: usize| lo + (TOP - lo) * r as f32 / (RINGS - 1) as f32;
    let mut middle: Vec<f32> = (0..RINGS)
        .map(|r| {
            let y = level + row(r).min(0.);
            let (a, b) = trunk
                .iter()
                .filter(|p| (p.y - y).abs() < 0.09)
                .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.z), b.max(p.z)));
            (a + b) * 0.5
        })
        .collect();
    // It jumps where a jacket ends, and the cloth would show a step there.
    for _ in 0..80 {
        let old = middle.clone();
        for r in 0..RINGS {
            middle[r] =
                (old[r.saturating_sub(1)] + 2. * old[r] + old[(r + 1).min(RINGS - 1)]) * 0.25;
        }
    }
    let mut shell = Shell {
        lo,
        level,
        middle,
        reach: vec![0.; RINGS * AROUND],
    };
    for r in 0..RINGS {
        for c in 0..AROUND {
            let (from, way) = shell.ray(TAU * c as f32 / AROUND as f32, row(r));
            shell.reach[r * AROUND + c] = hull(&trunk, from, way, 0.075) - 0.075 + 0.021;
        }
    }
    // Below the hips the cloth falls from its widest place, and flares.
    let hips = joints[27].y;
    for r in (0..RINGS - 1).rev() {
        let y = level + row(r);
        if y < hips + 0.05 {
            let drop = (row(r + 1) - row(r)) * cut.flare * smooth(hips + 0.05, hips - 0.12, y);
            for c in 0..AROUND {
                let above = shell.reach[(r + 1) * AROUND + c] + drop;
                let own = &mut shell.reach[r * AROUND + c];
                *own = own.max(above);
            }
        }
    }
    if cut.belt {
        let waist = joints[2].y + 0.055;
        for r in 0..RINGS {
            let tight = 1. - 0.10 * (-((level + row(r) - waist) / 0.045).powi(2)).exp();
            for c in 0..AROUND {
                shell.reach[r * AROUND + c] *= tight;
            }
        }
    }
    for _ in 0..3 {
        let old = shell.reach.clone();
        for r in 0..RINGS {
            for c in 0..AROUND {
                let at = |r: usize, c: usize| old[r * AROUND + c % AROUND];
                let (up, down) = ((r + 1).min(RINGS - 1), r.saturating_sub(1));
                shell.reach[r * AROUND + c] = 0.4 * at(r, c)
                    + 0.15 * (at(r, c + 1) + at(r, c + AROUND - 1) + at(up, c) + at(down, c));
            }
        }
    }
    let mut t = Tailor {
        joints: joints.to_vec(),
        grains,
        shell,
        skirt: [hips, hem],
        out: Outfit {
            vertices: vec![],
            indices: vec![],
            pieces: Default::default(),
            far: vec![],
            far_pieces: Default::default(),
            hides: Hides {
                hem,
                open: level - cut.open,
                neck: joints[25].y,
                wrist: joints[8].x.abs(),
                hair: 0.,
            },
        },
    };
    let mut from = 0;
    for piece in [Piece::Coat, Piece::Scarf, Piece::Hat, Piece::Umbrella] {
        match piece {
            Piece::Coat => t.coat(id, &cut),
            Piece::Scarf => t.scarf(&cut),
            Piece::Hat => t.hat(&cut, &head, height),
            Piece::Umbrella => t.umbrella(),
        }
        let to = t.out.indices.len() as u32;
        t.out.pieces[piece as usize] = from..to;
        from = to;
    }
    t.out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{data::Resources, wardrobe::Wardrobe};

    #[test]
    fn every_unnamed_guest_has_street_clothes_that_fit() {
        let dir = Resources::locate().unwrap().wardrobe;
        let rack = Wardrobe::load(&dir).unwrap();
        for (id, a) in rack.actors().iter().enumerate().skip(8) {
            let (v, i) = a.mesh(&dir).unwrap();
            let o = cut(&v, &i, &a.parts, &a.joints, id, a.height);
            let h = o.hides;
            assert!(h.hem < h.open && h.open < h.neck && h.neck < h.hair && h.hair < a.height);
            let mut from = 0;
            for piece in &o.pieces {
                assert!(piece.start == from && piece.end > from);
                from = piece.end;
            }
            assert_eq!(from as usize, o.indices.len());
            assert!(o.indices.iter().all(|&k| usize::from(k) < o.vertices.len()));
            for v in &o.vertices {
                assert!(v.pos.iter().chain(&v.normal).all(|x| x.is_finite()));
                assert!((v.weights.iter().sum::<f32>() - 1.).abs() < 1e-3);
                assert!(
                    v.joints
                        .iter()
                        .all(|&j| usize::from(j) < super::super::PALETTE)
                );
            }
            // The cloth of the coat faces away from whoever wears it, and its
            // triangles wind the same way.
            let (mut out, mut all) = (0, 0);
            for t in o.indices[..(6 * AROUND * (DOWN + 3))].chunks(3) {
                let [p, q, r] = [0, 1, 2].map(|k| &o.vertices[usize::from(t[k])]);
                let face = (Vec3::from(q.pos) - Vec3::from(p.pos))
                    .cross(Vec3::from(r.pos) - Vec3::from(p.pos));
                let away = vec3(p.pos[0], 0., p.pos[2] - a.joints[1].z);
                all += 1;
                out += usize::from(face.dot(away) > 0. && Vec3::from(p.normal).dot(away) > 0.);
            }
            assert!(
                out * 100 > all * 92,
                "body {id}: {out} of {all} face outward"
            );
        }
    }
}
