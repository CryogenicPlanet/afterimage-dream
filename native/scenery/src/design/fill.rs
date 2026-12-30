//! Loose contents of a turned vessel. The surface is the cut of a plane
//! through the interior, so it meets the wall exactly at any attitude and
//! the volume never changes. Narrow necks can meter flow between chambers.
use super::{Finish, Model, Piece, Shape};
use crate::{Asset, Vertex, model::*};
use glam::Mat4;

const SIDES: usize = 36;
const SLICES: usize = 40;
/// Cap internal chambers and total triangles so real cuts stay inside the
/// animated vessel budget even on dense or wavy 26-row profiles.
const MAX_CHAMBERS: usize = 4;
pub const MAX_TRIANGLES: usize = 5_000;
const STREAM_TRIANGLES: usize = 16;
/// Radians a plane may turn, or share of the volume that may move, before
/// the mesh is cut again. About a third of a millimetre on a hand-sized vessel.
const TURN: f32 = 0.002;
const SHARE: f32 = 0.003;

#[derive(Clone)]
struct Chamber {
    y: [f32; 2],
    /// Centre height and radius of equal slices.
    slices: Vec<(f32, f32)>,
    capacity: f32,
}
impl Chamber {
    fn step(&self) -> f32 {
        (self.y[1] - self.y[0]) / SLICES as f32
    }
    /// Volume below n·p = h for a plane leaning s across and b along the axis.
    fn below(&self, [s, b]: [f32; 2], h: f32) -> f32 {
        let step = self.step();
        let sum = self.slices.iter().map(|&(y, r)| {
            // Spread a nearly level surface over its slice. Otherwise a
            // whole slice would fill at once and the level would jump.
            let c = (h - b * y) / s.max(b.abs() * step * 0.5 / r);
            if c <= -r {
                0.
            } else if c >= r {
                PI * r * r
            } else {
                r * r * (PI - (c / r).acos()) + c * (r * r - c * c).sqrt()
            }
        });
        sum.sum::<f32>() * step
    }
    fn level(&self, plane @ [s, b]: [f32; 2], volume: f32) -> f32 {
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        for &(y, r) in &self.slices {
            let reach = s * r + b.abs() * self.step();
            lo = lo.min(b * y - reach);
            hi = hi.max(b * y + reach);
        }
        for _ in 0..22 {
            let mid = (lo + hi) * 0.5;
            if self.below(plane, mid) < volume {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        (lo + hi) * 0.5
    }
}

/// One body of contents in the frame of the parts it was authored with.
#[derive(Clone)]
pub struct Fill {
    profile: Vec<(f32, f32)>,
    chambers: Vec<Chamber>,
    paint: Finish,
    at: V,
    turn: Quat,
    level: f32,
    drain: f32,
    /// Slope in radians that holds still. Zero is a liquid.
    repose: f32,
}

/// Where the contents of one moving copy are now.
#[derive(Clone, Debug)]
pub struct Flow {
    volumes: Vec<f32>,
    /// World normal of the surface and its rate of change.
    lean: V,
    sway: V,
    at: V,
    turn: Quat,
    speed: V,
    /// Chambers (from, to) with material crossing their shared neck.
    pour: Option<(usize, usize)>,
    /// Cached orientation where pouring stalled, avoiding 60 Hz level searches
    /// while contents remain caught in a shoulder on a still vessel.
    stalled: Option<(V, bool)>,
    cut: (V, V, Vec<f32>, Option<(usize, usize)>),
}

pub(super) fn valid(profile: &[(f32, f32)], level: f32, drain: f32, repose: f32) -> bool {
    (2..=26).contains(&profile.len())
        && profile
            .iter()
            .all(|(r, y)| (0.0..=5.).contains(r) && y.abs() <= super::BOUNDS)
        && profile.windows(2).all(|p| p[1].1 - p[0].1 >= 1e-4)
        && profile.iter().any(|p| p.0 >= 0.002)
        && profile[1..profile.len() - 1].iter().all(|p| p.0 >= 5e-4)
        && (0.02..=0.98).contains(&level)
        && (0.0..=600.).contains(&drain)
        && (0.0..=60.).contains(&repose)
}

impl Fill {
    /// Take the contents out of a list of parts. What is left is rigid.
    pub fn split(parts: &[Piece]) -> Result<(Vec<Piece>, Vec<Self>), &'static str> {
        let mut rigid = Vec::with_capacity(parts.len());
        let mut fills = Vec::new();
        for (i, piece) in parts.iter().enumerate() {
            if !matches!(piece.form, Shape::Fill { .. }) {
                rigid.push(piece.clone());
                continue;
            }
            let paint = piece.prepare(i, None)?.paint;
            let (at, turn) = piece.pose();
            for copy in 0..piece.repeat {
                let (q, offset) = piece.copy_frame(copy);
                fills.extend(Self::new(&piece.form, paint, offset + q * at, q * turn));
            }
        }
        if !fills.is_empty() && rigid.is_empty() {
            return Err("Put the contents in the same joint or body as their vessel.");
        }
        Ok((rigid, fills))
    }

    pub(super) fn new(form: &Shape, paint: Finish, at: V, turn: Quat) -> Option<Self> {
        let Shape::Fill {
            profile,
            level,
            drain,
            repose,
        } = form
        else {
            return None;
        };
        let last = profile.len() - 1;
        let mut ends = vec![profile[0].1];
        if *drain > 0. {
            let widest = |rows: &[(f32, f32)]| rows.iter().map(|p| p.0).fold(0., f32::max);
            let mut start = 0;
            let mut necks = Vec::new();
            for i in 1..last {
                let r = profile[i].0;
                let side = widest(&profile[start..i]).min(widest(&profile[i + 1..]));
                if r <= profile[i - 1].0 && r < profile[i + 1].0 && r < side * 0.5 {
                    necks.push((profile[i].1, r / side));
                    start = i;
                }
            }
            if necks.len() >= MAX_CHAMBERS {
                necks.sort_by(|a, b| a.1.total_cmp(&b.1));
                necks.truncate(MAX_CHAMBERS - 1);
                necks.sort_by(|a, b| a.0.total_cmp(&b.0));
            }
            ends.extend(necks.into_iter().map(|(y, _)| y));
        }
        ends.push(profile[last].1);
        let mut fill = Self {
            profile: profile.clone(),
            chambers: vec![],
            paint,
            at,
            turn,
            level: *level,
            drain: *drain,
            repose: repose.to_radians(),
        };
        for y in ends.windows(2) {
            let y = [y[0], y[1]];
            let step = (y[1] - y[0]) / SLICES as f32;
            let slices = (0..SLICES)
                .map(|i| y[0] + (i as f32 + 0.5) * step)
                .map(|y| (y, fill.radius(y).max(1e-5)))
                .collect::<Vec<_>>();
            fill.chambers.push(Chamber {
                y,
                capacity: slices.iter().map(|(_, r)| PI * r * r * step).sum(),
                slices,
            });
        }
        Some(fill)
    }

    pub fn shift(&mut self, by: V) {
        self.at += by;
    }

    /// Exact AABB of the turned vessel interior in its parent frame.
    pub fn bounds(&self) -> (V, V) {
        let ex = self.turn * V::X;
        let ez = self.turn * V::Z;
        let unit = V::new(ex.x.hypot(ez.x), ex.y.hypot(ez.y), ex.z.hypot(ez.z));
        let mut lo = V::splat(f32::INFINITY);
        let mut hi = -lo;
        for &(r, y) in &self.profile {
            let c = self.at + self.turn * (V::Y * y);
            let span = unit * r;
            lo = lo.min(c - span);
            hi = hi.max(c + span);
        }
        (lo, hi)
    }

    /// Hash the geometry and flow settings so saved flows only restore onto
    /// matching vessels across rebuilds, parking and undo.
    pub fn hash_state(&self, h: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        let f = |v: f32| if v == 0. { 0.0_f32 } else { v }.to_bits();
        self.profile.len().hash(h);
        for &(r, y) in &self.profile {
            f(r).hash(h);
            f(y).hash(h);
        }
        for v in self.at.to_array() {
            f(v).hash(h);
        }
        for v in self.turn.to_array() {
            f(v).hash(h);
        }
        f(self.level).hash(h);
        f(self.drain).hash(h);
        f(self.repose).hash(h);
    }

    pub fn matches_flow(&self, flow: &Flow) -> bool {
        flow.volumes.len() == self.chambers.len()
    }

    fn radius(&self, y: f32) -> f32 {
        let i = self.profile.partition_point(|p| p.1 < y);
        let i = i.clamp(1, self.profile.len() - 1);
        let ((r0, y0), (r1, y1)) = (self.profile[i - 1], self.profile[i]);
        mix(r0, r1, ((y - y0) / (y1 - y0)).clamp(0., 1.))
    }

    fn widest(&self) -> f32 {
        self.profile.iter().map(|p| p.0).fold(0., f32::max)
    }

    /// Everything has already run to the lowest chambers and lies still.
    pub(super) fn rest(&self, up: V) -> Vec<f32> {
        let mut left = self.level * self.chambers.iter().map(|c| c.capacity).sum::<f32>();
        let mut volumes = vec![0.; self.chambers.len()];
        let count = volumes.len();
        for i in 0..count {
            let i = if up.y < 0. { count - 1 - i } else { i };
            volumes[i] = left.min(self.chambers[i].capacity * 0.995);
            left -= volumes[i];
        }
        volumes
    }

    fn place(&self, root: Mat4) -> (V, Quat, f32) {
        let (scale, q, _) = root.to_scale_rotation_translation();
        let mid = (self.profile[0].1 + self.profile[self.profile.len() - 1].1) * 0.5;
        let at = root.transform_point3(self.at + self.turn * (V::Y * mid));
        (at, q * self.turn, scale.max_element())
    }

    /// The vessel appears with its contents settled.
    pub fn start(&self, root: Mat4) -> Flow {
        let (at, turn, _) = self.place(root);
        let up = turn.inverse() * V::Y;
        let volumes = self.rest(up);
        Flow {
            cut: (up, up, volumes.clone(), None),
            volumes,
            lean: V::Y,
            sway: V::ZERO,
            at,
            turn,
            speed: V::ZERO,
            pour: None,
            stalled: None,
        }
    }

    /// Snap a carried vessel to a discontinuous placement (teleport, yaw edit,
    /// or instant retime) without injecting a shove or carry impulse.
    /// Returns true if the mesh needs to be cut again.
    pub fn resync(&self, flow: &mut Flow, root: Mat4) -> bool {
        let (at, turn, _) = self.place(root);
        let moved_pos = at.distance(flow.at) > 1e-4;
        let moved_rot = flow.turn.angle_between(turn) > 1e-4;
        if !moved_pos && !moved_rot {
            return false;
        }
        flow.at = at;
        flow.turn = turn;
        flow.speed = V::ZERO;
        if !moved_rot {
            return false;
        }
        flow.sway = V::ZERO;
        flow.pour = None;
        flow.stalled = None;
        let up = turn.inverse() * flow.lean;
        let grav = turn.inverse() * V::Y;
        let (shown_up, shown_grav, _, shown_pour) = &flow.cut;
        if up.distance(*shown_up) < TURN
            && grav.distance(*shown_grav) < TURN
            && shown_pour.is_none()
        {
            return false;
        }
        flow.cut = (up, grav, flow.volumes.clone(), None);
        true
    }

    /// Follow the vessel for one tick. True if its mesh has to be cut again.
    pub fn step(&self, flow: &mut Flow, root: Mat4, gravity: f32, dt: f32) -> bool {
        if !dt.is_finite() || dt <= 0. {
            return false;
        }
        let (at, turn, scale) = self.place(root);
        let old_turn = flow.turn;
        let travel = at - flow.at;
        // A new placement is not a shove (30 m/s threshold matches 0.5 m at 60 Hz).
        let teleport = 0.5 * (dt * 60.).max(1.);
        let speed = if travel.length() > teleport {
            V::ZERO
        } else {
            travel / dt
        };
        let shove = ((speed - flow.speed) / dt).clamp_length_max(14.);
        (flow.at, flow.turn, flow.speed) = (at, turn, speed);
        let pull = V::Y * (9.81 * gravity) + shove;
        let steps = (dt * 30.).ceil().clamp(1., 32.) as usize;
        let sub = dt / steps as f32;
        let mut prev_turn = old_turn;
        let mut up = turn.inverse() * flow.lean;
        let mut grav = turn.inverse() * pull.try_normalize().unwrap_or(V::Y);
        for k in 1..=steps {
            let step_turn = if k == steps {
                turn
            } else {
                old_turn.slerp(turn, k as f32 / steps as f32)
            };
            let carried = step_turn * prev_turn.inverse();
            prev_turn = step_turn;
            let target = pull.try_normalize().unwrap_or(flow.lean);
            if self.repose > 0. {
                // Grains ride with the wall until their slope is too steep.
                flow.lean = carried * flow.lean;
                let angle = flow.lean.angle_between(target);
                if angle > self.repose {
                    let axis = flow.lean.cross(target).try_normalize();
                    let axis = axis.unwrap_or_else(|| target.any_orthonormal_vector());
                    let slide =
                        (angle - self.repose) * (1. - (-15. * gravity.sqrt() * sub).exp());
                    flow.lean = Quat::from_axis_angle(axis, slide) * flow.lean;
                }
            } else {
                // The wall drags some liquid along. It swings back past level
                // like a pendulum about as long as the vessel is wide.
                flow.lean = Quat::IDENTITY.slerp(carried, 0.35) * flow.lean;
                let rate = (pull.length() / (self.widest() * scale)).sqrt().min(16.);
                flow.sway += ((target - flow.lean) * (rate * rate)
                    - flow.sway * (0.34 * rate + 0.4))
                    * sub;
                flow.lean += flow.sway * sub;
                if flow.lean.distance(target) + flow.sway.length() * 0.05 < 4e-4 {
                    (flow.lean, flow.sway) = (target, V::ZERO);
                }
            }
            flow.lean = flow.lean.normalize();
            up = step_turn.inverse() * flow.lean;
            grav = step_turn.inverse() * target;
            let poured = self.pour(flow, up, grav, gravity, sub);
            if self.repose > 0. && poured > 0. {
                // A stream through the centre buries the old slope evenly.
                flow.lean = flow
                    .lean
                    .lerp(target, 1. - (-4. * poured).exp())
                    .normalize();
                up = step_turn.inverse() * flow.lean;
            }
        }
        let total = flow.volumes.iter().sum::<f32>();
        let (shown_up, shown_grav, volumes, pour) = &flow.cut;
        let moved = volumes
            .iter()
            .zip(&flow.volumes)
            .any(|(a, b)| (a - b).abs() > total * SHARE);
        let stream_turned = flow.pour.is_some() && grav.distance(*shown_grav) >= TURN;
        if up.distance(*shown_up) < TURN && !moved && *pour == flow.pour && !stream_turned {
            return false;
        }
        flow.cut = (up, grav, flow.volumes.clone(), flow.pour);
        true
    }

    /// Pass contents down through the necks along local gravity `grav`,
    /// using surface normal `up` to test whether the pile reaches the neck.
    fn pour(&self, flow: &mut Flow, up: V, grav: V, gravity: f32, dt: f32) -> f32 {
        flow.pour = None;
        let mut share = 0.;
        if self.chambers.len() < 2 || grav.y.abs() < 0.05 || gravity <= 0. {
            return share;
        }
        let down_pos = grav.y > 0.;
        if let Some((last_up, last_down)) = flow.stalled
            && last_down == down_pos
            && up.distance_squared(last_up) < 1e-10
        {
            return 0.;
        }
        let total = flow.volumes.iter().sum::<f32>();
        let plane = lean(up);
        for i in 0..self.chambers.len() - 1 {
            let (from, to) = if down_pos { (i + 1, i) } else { (i, i + 1) };
            let room = self.chambers[to].capacity * 0.995 - flow.volumes[to];
            let held = flow.volumes[from];
            // Contents caught in a shoulder stay there until the vessel turns.
            if room < total * 1e-4
                || held < total * 1e-4
                || self.chambers[from].level(plane, held) < plane[1] * self.chambers[i].y[1]
            {
                continue;
            }
            let rate = total / self.drain * gravity.sqrt() * grav.y.abs();
            let moved = (rate * dt).min(held).min(room);
            flow.volumes[from] -= moved;
            flow.volumes[to] += moved;
            if moved > 0. {
                share += moved / total;
                flow.pour = Some((from, to));
            }
        }
        flow.stalled = (share == 0.).then_some((up, down_pos));
        share
    }

    /// The contents in the frame of the vessel's own parts.
    pub fn mesh(&self, flow: &Flow) -> Asset {
        self.mesh_detail(flow, false)
    }

    /// The contents in the frame of the vessel's own parts at near or far detail.
    pub fn mesh_detail(&self, flow: &Flow, distant: bool) -> Asset {
        let mut m = Model::default();
        m.distant = distant;
        m.apply(self.at, self.turn, |m| {
            self.cut(m, flow.cut.0, flow.cut.1, &flow.cut.2, flow.cut.3)
        });
        m.finish()
    }

    /// Cut each chamber by its own level plane with surface normal `up`,
    /// tracing any falling stream along local gravity `-grav`.
    pub(super) fn cut(
        &self,
        m: &mut Model,
        up: V,
        grav: V,
        volumes: &[f32],
        pour: Option<(usize, usize)>,
    ) {
        let plane = lean(up);
        let heading = up.x.atan2(up.z);
        let wet_chambers = self
            .chambers
            .iter()
            .zip(volumes)
            .filter(|(c, v)| **v > c.capacity * 1e-3)
            .count()
            .max(1);
        let chamber_budget = (MAX_TRIANGLES - STREAM_TRIANGLES) / wet_chambers;
        let mut levels = vec![f32::NAN; volumes.len()];
        for (i, (c, &v)) in self.chambers.iter().zip(volumes).enumerate() {
            if v > c.capacity * 1e-3 {
                levels[i] = c.level(plane, v);
                self.solid(m, c, plane, levels[i], heading, chamber_budget);
            }
        }
        if let Some((from, to)) = pour {
            let neck = V::Y * self.chambers[from.min(to)].y[1];
            let c = &self.chambers[to];
            let level = levels[to];
            let surface_n = radial(heading) * plane[0] + V::Y * plane[1];
            let dir = grav.try_normalize().unwrap_or(V::Y);
            let y_min = self.profile[0].1;
            let y_max = self.profile[self.profile.len() - 1].1;
            let far = y_max - y_min;
            let r = self.radius(neck.y) * 0.42;
            let ra = r * 0.7;
            let sin_tilt = dir.x.hypot(dir.z);
            let y_pad = (ra * sin_tilt).min((c.y[1] - c.y[0]) * 0.45);
            let inside_chamber = |p: V| {
                let y_ok = if to > from {
                    p.y > c.y[0] && p.y - y_pad >= y_min && p.y <= c.y[1] - y_pad
                } else {
                    p.y < c.y[1] && p.y + y_pad <= y_max && p.y >= c.y[0] + y_pad
                };
                if !y_ok {
                    return false;
                }
                let radial_reach = p.x.hypot(p.z) + ra;
                let wall = self
                    .radius(p.y)
                    .min(self.radius((p.y - y_pad).max(y_min)))
                    .min(self.radius((p.y + y_pad).min(y_max)))
                    .max(1e-3);
                radial_reach <= wall
            };
            let above_surface = |p: V| !(surface_n.dot(p) < level);
            let step = far / 96.;
            let mut lo = 0_f32;
            let mut hi = 0_f32;
            let mut hit_surface = false;
            while lo < far {
                let next = (lo + step).min(far);
                let p = neck - dir * next;
                if !inside_chamber(p) {
                    hi = next;
                    break;
                }
                if !above_surface(p) {
                    hi = next;
                    hit_surface = true;
                    break;
                }
                lo = next;
            }
            if hi > lo {
                for _ in 0..8 {
                    let mid = (lo + hi) * 0.5;
                    let p = neck - dir * mid;
                    let ok = if hit_surface {
                        inside_chamber(p) && above_surface(p)
                    } else {
                        inside_chamber(p)
                    };
                    if ok {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
            }
            let fall = if hit_surface && inside_chamber(neck - dir * hi) {
                hi
            } else {
                lo
            };
            if fall > 1e-4 {
                m.rod(self.paint, neck - dir * fall, neck, ra, r, 8);
            }
        }
    }

    fn solid(
        &self,
        m: &mut Model,
        c: &Chamber,
        [s, b]: [f32; 2],
        h: f32,
        heading: f32,
        budget: usize,
    ) {
        let base_sides = if m.distant { SIDES / 2 } else { SIDES };
        let max_rows = (budget.saturating_sub(4 * base_sides) / (2 * base_sides + 2) + 1).max(2);
        // Rows where the surface leaves one wall and reaches the other.
        let edge = |side: f32| move |(r, y): (f32, f32)| b * y + side * s * r - h;
        let knots = std::iter::once((self.radius(c.y[0]), c.y[0]))
            .chain(
                self.profile
                    .iter()
                    .copied()
                    .filter(|p| p.1 > c.y[0] && p.1 < c.y[1]),
            )
            .chain([(self.radius(c.y[1]), c.y[1])])
            .collect::<Vec<_>>();
        let mut cuts = Vec::new();
        for pair in knots.windows(2) {
            for side in [-1., 1.] {
                let (a, z) = (edge(side)(pair[0]), edge(side)(pair[1]));
                if a == 0. {
                    cuts.push(pair[0].1);
                }
                if z == 0. {
                    cuts.push(pair[1].1);
                }
                if a * z < 0. {
                    cuts.push(mix(pair[0].1, pair[1].1, a / (a - z)));
                }
            }
        }
        cuts.sort_by(f32::total_cmp);
        cuts.dedup();
        // Half the dry arc, measured from the higher side.
        let dry = |y: f32| {
            let r = self.radius(y);
            (((h - b * y) / (s * r.max(1e-6))).clamp(-1., 1.)).acos()
        };
        let empty = |y: f32| dry(y) > PI - 2e-3;
        let mut rows = knots.iter().map(|p| p.1).collect::<Vec<_>>();
        rows.extend(&cuts);
        rows.sort_by(f32::total_cmp);
        rows.dedup();
        let wet_base = rows.iter().filter(|&&y| !empty(y)).count() + cuts.len();
        let extra_budget = max_rows.saturating_sub(wet_base);
        // Even steps around the rim of the surface, whatever its slope.
        let ends = [c.y[0], c.y[1]];
        let marks = [&ends[..1], &cuts, &ends[1..]].concat();
        let wet_intervals: Vec<(f32, f32)> = marks
            .windows(2)
            .filter_map(|pair| {
                let mid = (pair[0] + pair[1]) * 0.5;
                ((h - b * mid).abs() < s * self.radius(mid)).then_some((pair[0], pair[1]))
            })
            .collect();
        let rim_each = if wet_intervals.is_empty() {
            0
        } else {
            let uniform_reserve = if extra_budget > 12 { 9 } else { 0 };
            let rim_budget = extra_budget.saturating_sub(uniform_reserve);
            (rim_budget / wet_intervals.len()).min(15)
        };
        let uniform_steps = extra_budget
            .saturating_sub(rim_each * wet_intervals.len())
            .min(9);
        if uniform_steps > 0 {
            let n = uniform_steps + 1;
            rows.extend((1..n).map(|i| mix(c.y[0], c.y[1], i as f32 / n as f32)));
        }
        if rim_each > 0 {
            let n = rim_each + 1;
            for (a, z) in wet_intervals {
                rows.extend((1..n).map(|i| {
                    let t = 0.5 - 0.5 * (PI * i as f32 / n as f32).cos();
                    mix(a, z, t)
                }));
            }
        }
        rows.sort_by(f32::total_cmp);
        rows.dedup();
        // Keep wet rows, exact cuts, and any dry waist knot sandwiched between
        // two wet rows so a plane touching or nearly touching a dry waist never
        // bridges across it without retaining unrelated dry rows past the rim.
        let is_cut = |y: f32| cuts.iter().any(|&cut| (cut - y).abs() <= 1e-7);
        let keep: Vec<bool> = (0..rows.len())
            .map(|i| {
                let y = rows[i];
                !empty(y)
                    || is_cut(y)
                    || (i > 0 && i + 1 < rows.len() && !empty(rows[i - 1]) && !empty(rows[i + 1]))
            })
            .collect();
        let mut kept = 0;
        rows.retain(|_| {
            let k = keep[kept];
            kept += 1;
            k
        });
        let sides = if rows.len() >= 2 {
            let fit = budget.saturating_sub(2 * (rows.len() - 1)) / (2 * (rows.len() + 1));
            fit.clamp(8, base_sides)
        } else {
            base_sides
        };
        let span = c.y[1] - c.y[0];
        let mut mesh = Cut::default();
        let mut wall = Vec::with_capacity(rows.len());
        for &y in &rows {
            let (r, a) = (self.radius(y), dry(y));
            let e = span * 0.015;
            let slope = (self.radius(y + e) - self.radius(y - e)) / (2. * e);
            let first = mesh.vertices.len() as u32;
            for i in 0..=sides {
                let t = mix(a, TAU - a, i as f32 / sides as f32);
                let out = radial(heading + t);
                mesh.vertex(
                    out * r + V::Y * y,
                    (out - V::Y * slope).normalize(),
                    [t / TAU, (y - c.y[0]) / span],
                );
            }
            wall.push((first, a));
        }
        for (i, p) in wall.windows(2).enumerate() {
            if p[0].1.min(p[1].1) < PI - 2e-3 && !empty((rows[i] + rows[i + 1]) * 0.5) {
                mesh.strip(p[0].0, p[1].0, sides as u32);
            }
        }
        // Flat ends, including the mouth of a neck.
        for (y, facing) in [(c.y[0], -V::Y), (c.y[1], V::Y)] {
            let (r, a) = (self.radius(y), dry(y));
            if r < 1e-4 || empty(y) {
                continue;
            }
            let mut ring = [0; 2];
            for (k, arc) in [facing.y > 0., facing.y < 0.].into_iter().enumerate() {
                ring[k] = mesh.vertices.len() as u32;
                for i in 0..=sides {
                    let u = i as f32 / sides as f32;
                    let t = mix(a, TAU - a, u);
                    let p = if arc {
                        radial(heading + t) * r
                    } else {
                        radial(heading) * (r * a.cos())
                            + radial(heading + HALF_PI) * (r * a.sin() * (1. - 2. * u))
                    };
                    mesh.vertex(p + V::Y * y, facing, [u, 0.]);
                }
            }
            mesh.strip(ring[0], ring[1], sides as u32);
        }
        // The open surface is the chord of every row it crosses.
        let (e, t) = (radial(heading), radial(heading + HALF_PI));
        let normal = (e * s + V::Y * b).normalize();
        let mut last: Option<(u32, f32, f32)> = None;
        for (&y, &(_, a)) in rows.iter().zip(&wall) {
            let r = self.radius(y);
            let first = mesh.vertices.len() as u32;
            for side in [-1., 1.] {
                let p = e * (r * a.cos()) + t * (side * r * a.sin()) + V::Y * y;
                mesh.vertex(p, normal, [0.5 + p.dot(t) * 1.7, p.dot(e) * 1.7]);
            }
            if let Some((below, width, prev_y)) = last
                && f32::max(width, a.sin()) > 1e-4
                && !empty((prev_y + y) * 0.5)
            {
                mesh.strip(below, first, 1);
            }
            last = Some((first, a.sin(), y));
        }
        m.append(self.paint, &mesh.vertices, &mesh.indices);
    }
}

/// How far a local normal leans across the axis, and along it. A perfectly
/// upright surface keeps a hair of slope so every row still has a chord.
fn lean(up: V) -> [f32; 2] {
    [up.x.hypot(up.z).max(1e-3), up.y]
}

#[derive(Default)]
struct Cut {
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
}
impl Cut {
    fn vertex(&mut self, p: V, n: V, uv: [f32; 2]) {
        self.vertices.push(Vertex {
            position: p.into(),
            normal: n.into(),
            uv,
        });
    }
    fn strip(&mut self, a: u32, b: u32, n: u32) {
        for i in 0..n {
            let (a, b) = (a + i, b + i);
            self.indices.extend([a, a + 1, b, b, a + 1, b + 1]);
        }
    }
}

#[cfg(test)]
#[path = "fill_tests.rs"]
mod tests;
