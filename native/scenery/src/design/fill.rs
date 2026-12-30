//! Loose contents of a turned vessel. The surface is the cut of a plane
//! through the interior, so it meets the wall exactly at any attitude and
//! the volume never changes. Narrow necks can meter flow between chambers.
//! Grains add a cone on that plane: a pile under the stream that feeds them,
//! a pit over the neck that drains them, never steeper than their repose.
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
/// A trickle of grains with its splash, rings from the rim of a cone to its
/// tip, and directions probed when fitting one inside the wall.
const TRICKLE_TRIANGLES: usize = 264;
const RINGS: [f32; 6] = [0.8, 0.6, 0.4, 0.23, 0.1, 0.];
const FAR_RINGS: [f32; 3] = [0.5, 0.17, 0.];
const PROBES: usize = 12;
/// Share of the radius rounded off at the tip. A cone of unit slope is then
/// PEAK high and holds BULK of a cylinder of that height.
const BLUNT: f32 = 0.08;
const PEAK: f32 = 0.9232;
const BULK: f32 = 0.358;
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

/// All that a mesh of the contents depends on, in the vessel's frame.
#[derive(Clone, Debug)]
pub(super) struct Lie {
    /// Surface normal in each chamber and the direction opposite to the pull.
    ups: [V; MAX_CHAMBERS],
    grav: V,
    volumes: Vec<f32>,
    /// Slope of the cone in each chamber. Positive piles up, negative sinks.
    heaps: [f32; MAX_CHAMBERS],
    pour: Option<(usize, usize)>,
}

/// A cone standing on the level cut of a chamber, or on its bare floor.
#[derive(Clone, Copy, Debug)]
struct Crown {
    level: f32,
    foot: V,
    rise: f32,
    /// Radius of a pile too small to reach the wall.
    pile: Option<f32>,
}

/// Where the contents of one moving copy are now.
#[derive(Clone, Debug)]
pub struct Flow {
    volumes: Vec<f32>,
    heaps: [f32; MAX_CHAMBERS],
    /// World normal of each surface. A liquid has one, which also swings.
    leans: [V; MAX_CHAMBERS],
    sway: V,
    at: V,
    turn: Quat,
    speed: V,
    /// Chambers (from, to) with material crossing their shared neck.
    pour: Option<(usize, usize)>,
    /// Cached orientation where pouring stalled, avoiding 60 Hz level searches
    /// while contents remain caught in a shoulder on a still vessel.
    stalled: Option<([V; MAX_CHAMBERS], bool)>,
    shown: Lie,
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
            // Loose matter reads as grains, never as the cloth or timber
            // whose colour it borrows. Metal, glass and lit beads stay.
            paint: if *repose > 0. { paint.ground() } else { paint },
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

    /// Contents at rest. Grains that came through a neck lie in the pile it
    /// left. A jar was filled from its mouth and shaken down a little.
    pub(super) fn settled(&self, up: V) -> Lie {
        let volumes = self.rest(up);
        let share = if volumes.len() > 1 { 1. } else { 0.3 };
        Lie {
            ups: [up; MAX_CHAMBERS],
            grav: up,
            heaps: [self.repose.tan() * share; MAX_CHAMBERS],
            volumes,
            pour: None,
        }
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
        let shown = self.settled(up);
        Flow {
            volumes: shown.volumes.clone(),
            heaps: shown.heaps,
            shown,
            leans: [V::Y; MAX_CHAMBERS],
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
        let ups = flow.leans.map(|lean| turn.inverse() * lean);
        let grav = turn.inverse() * V::Y;
        if !turned(&ups, &flow.shown.ups)
            && grav.distance(flow.shown.grav) < TURN
            && flow.shown.pour.is_none()
        {
            return false;
        }
        flow.show(ups, grav);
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
        let mut ups = flow.leans;
        let mut grav = turn.inverse() * pull.try_normalize().unwrap_or(V::Y);
        for k in 1..=steps {
            let step_turn = if k == steps {
                turn
            } else {
                old_turn.slerp(turn, k as f32 / steps as f32)
            };
            let carried = step_turn * prev_turn.inverse();
            prev_turn = step_turn;
            let target = pull.try_normalize().unwrap_or(flow.leans[0]);
            if self.repose > 0. {
                // Grains ride with the wall until their slope is too steep.
                for lean in &mut flow.leans {
                    *lean = carried * *lean;
                    let angle = lean.angle_between(target);
                    if angle > self.repose {
                        let axis = lean.cross(target).try_normalize();
                        let axis = axis.unwrap_or_else(|| target.any_orthonormal_vector());
                        let slide =
                            (angle - self.repose) * (1. - (-15. * gravity.sqrt() * sub).exp());
                        *lean = Quat::from_axis_angle(axis, slide) * *lean;
                    }
                    *lean = lean.normalize();
                }
            } else {
                // The wall drags some liquid along. It swings back past level
                // like a pendulum about as long as the vessel is wide.
                let mut lean = Quat::IDENTITY.slerp(carried, 0.35) * flow.leans[0];
                let rate = (pull.length() / (self.widest() * scale)).sqrt().min(16.);
                flow.sway +=
                    ((target - lean) * (rate * rate) - flow.sway * (0.34 * rate + 0.4)) * sub;
                lean += flow.sway * sub;
                if lean.distance(target) + flow.sway.length() * 0.05 < 4e-4 {
                    (lean, flow.sway) = (target, V::ZERO);
                }
                flow.leans = [lean.normalize(); MAX_CHAMBERS];
            }
            let local = step_turn.inverse();
            ups = flow.leans.map(|lean| local * lean);
            grav = local * target;
            self.pour(flow, &ups, grav, target, gravity, sub);
            if self.repose > 0. {
                // The slope left over by a leaning surface is all a cone can
                // use. Whatever is steeper slides off at once.
                for (k, lean) in flow.heaps.iter_mut().zip(&flow.leans) {
                    let spare = (self.repose - lean.angle_between(target)).max(0.).tan();
                    *k = k.clamp(-spare, spare);
                }
                ups = flow.leans.map(|lean| local * lean);
            }
        }
        let total = flow.volumes.iter().sum::<f32>();
        let shown = &flow.shown;
        let differs = |a: &[f32], b: &[f32], by| a.iter().zip(b).any(|(a, b)| (a - b).abs() > by);
        let moved = differs(&shown.volumes, &flow.volumes, total * SHARE)
            || differs(&shown.heaps, &flow.heaps, 0.01);
        let stream_turned = flow.pour.is_some() && grav.distance(shown.grav) >= TURN;
        if !turned(&ups, &shown.ups) && !moved && shown.pour == flow.pour && !stream_turned {
            return false;
        }
        flow.show(ups, grav);
        true
    }

    /// Pass contents down through the necks along local gravity `grav`,
    /// using surface normals `ups` to test whether the pile reaches the neck.
    /// `rise` is the same pull in the world.
    fn pour(
        &self,
        flow: &mut Flow,
        ups: &[V; MAX_CHAMBERS],
        grav: V,
        rise: V,
        gravity: f32,
        dt: f32,
    ) {
        flow.pour = None;
        let mut share = 0.;
        if self.chambers.len() < 2 || grav.y.abs() < 0.05 || gravity <= 0. {
            return;
        }
        let down_pos = grav.y > 0.;
        if let Some((last, last_down)) = &flow.stalled
            && *last_down == down_pos
            && ups
                .iter()
                .zip(last)
                .all(|(a, b)| a.distance_squared(*b) < 1e-10)
        {
            return;
        }
        let total = flow.volumes.iter().sum::<f32>();
        for i in 0..self.chambers.len() - 1 {
            let (from, to) = if down_pos { (i + 1, i) } else { (i, i + 1) };
            let plane = lean(ups[from]);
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
                if self.repose > 0. {
                    self.heap(flow, from, -moved, rise);
                    self.heap(flow, to, moved, rise);
                }
                share += moved / total;
                flow.pour = Some((from, to));
            }
        }
        flow.stalled = (share == 0.).then_some((*ups, down_pos));
    }

    /// Grains arriving raise a pile and grains leaving sink a pit, once as
    /// much has moved as the cone itself holds. Both bury the slope of the
    /// last turn, and an empty chamber never had one.
    fn heap(&self, flow: &mut Flow, i: usize, moved: f32, rise: V) {
        let steep = self.repose.tan();
        let wide = self.chambers[i]
            .slices
            .iter()
            .map(|s| s.1)
            .fold(0., f32::max);
        let cone = (BULK * steep * PI * wide.powi(3))
            .min(flow.volumes[i])
            .max(1e-12);
        let fresh = |times: f32| 1. - (-times * moved.abs() / cone).exp();
        flow.heaps[i] += (steep.copysign(moved) - flow.heaps[i]) * fresh(2.);
        let new = (moved / flow.volumes[i].max(1e-12)).clamp(0., 1.);
        let bury = fresh(if moved > 0. { 2. } else { 0.8 }).max(new);
        flow.leans[i] = flow.leans[i].lerp(rise, bury).try_normalize().unwrap_or(rise);
    }

    /// The contents in the frame of the vessel's own parts.
    pub fn mesh(&self, flow: &Flow) -> Asset {
        self.mesh_detail(flow, false)
    }

    /// The contents in the frame of the vessel's own parts at near or far detail.
    pub fn mesh_detail(&self, flow: &Flow, distant: bool) -> Asset {
        let mut m = Model::default();
        m.distant = distant;
        m.apply(self.at, self.turn, |m| self.cut(m, &flow.shown));
        m.finish()
    }

    fn holds(&self, c: &Chamber, p: V) -> bool {
        p.y >= c.y[0] && p.y <= c.y[1] && p.x.hypot(p.z) <= self.radius(p.y)
    }

    /// Fit the cone of chamber `i` so that rim, slope and volume agree.
    /// `None` when there is no room for one and the plane says it all.
    fn crown(&self, i: usize, lie: &Lie) -> Option<Crown> {
        let (up, plane) = (lie.ups[i], lean(lie.ups[i]));
        let (c, volume, slope) = (&self.chambers[i], lie.volumes[i], lie.heaps[i]);
        if slope.abs() < 0.01 {
            return None;
        }
        let flat = c.level(plane, volume);
        let heading = up.x.atan2(up.z);
        let (e, t) = (radial(heading), radial(heading + HALF_PI));
        let n = (e * plane[0] + V::Y * plane[1]).normalize();
        // The stream enters by the high neck and leaves by the low one.
        let last = self.chambers.len() - 1;
        let top = (slope > 0.) == (lie.grav.y > 0.);
        let mouth = V::Y * c.y[top as usize];
        let fall = if last > 0 && n.dot(lie.grav) > 0.2 {
            lie.grav
        } else {
            V::Y
        };
        let run = n.dot(fall);
        if run.abs() < 0.2 {
            return None;
        }
        let axes = [n.cross(t), t];
        let ray = |k: usize| {
            let (s, c) = (TAU * k as f32 / PROBES as f32).sin_cos();
            axes[0] * c + axes[1] * s
        };
        let wide = c.slices.iter().map(|s| s.1).fold(0., f32::max);
        // Cone over the cut at one height: where, how high and how much.
        let fit = |level: f32, slope: f32| {
            let mut foot = mouth + fall * ((level - n.dot(mouth)) / run);
            if !self.holds(c, foot) {
                // A slanted stream meets the wall first and slides back.
                if plane[1].abs() < 1e-3 {
                    return (foot, 0., 0.);
                }
                let axis = V::Y * (level / plane[1]);
                if !self.holds(c, axis) {
                    return (foot, 0., 0.);
                }
                let (mut lo, mut hi) = (0., 1.);
                for _ in 0..8 {
                    let mid = (lo + hi) * 0.5;
                    if self.holds(c, axis.lerp(foot, mid)) {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                foot = axis.lerp(foot, lo * 0.7);
                if !self.holds(c, foot) {
                    return (foot, 0., 0.);
                }
            }
            let reach: [f32; PROBES] = std::array::from_fn(|k| {
                let (mut lo, mut hi) = (0., wide * 3.);
                for _ in 0..11 {
                    let mid = (lo + hi) * 0.5;
                    if self.holds(c, foot + ray(k) * mid) {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                lo
            });
            let area = reach.iter().map(|r| r * r).sum::<f32>() * PI / PROBES as f32;
            let near = reach.iter().copied().fold(f32::INFINITY, f32::min);
            let fits = |rise: f32| {
                reach.iter().enumerate().all(|(k, r)| {
                    RINGS.into_iter().chain([0.9]).all(|f| {
                        let p = foot + ray(k) * (r * f) + n * (rise * cone(f));
                        self.holds(c, V::new(p.x * 1.005, p.y, p.z * 1.005))
                    })
                })
            };
            let mut rise = slope * near * PEAK;
            if !fits(rise) {
                let (mut lo, mut hi) = (0., 1.);
                for _ in 0..7 {
                    let mid = (lo + hi) * 0.5;
                    if fits(rise * mid) {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                rise *= lo;
            }
            (foot, rise, rise * area * BULK)
        };
        // Too little to cover a level floor stands on it as a small pile.
        let floor = c.y[(lie.grav.y < 0.) as usize];
        let round = self.radius(floor);
        let full = slope * PEAK * BULK * PI * round.powi(3);
        if slope > 0. && plane[1] * lie.grav.y > 0.97 && fall.y.abs() > 0.2 && volume < full {
            let r = round * (volume / full).cbrt();
            let mut foot = mouth + fall * ((floor - mouth.y) / fall.y);
            foot = (foot - V::Y * floor).clamp_length_max(((round - r) * (1. - 1e-5)).max(0.))
                + V::Y * floor;
            let side = lie.grav.y.signum();
            let rise = slope * r * PEAK;
            let foot_r = foot.x.hypot(foot.z);
            let tip_y = floor + side * rise;
            let rings_fit = RINGS.into_iter().chain(FAR_RINGS).all(|f| {
                let y = floor + side * rise * cone(f);
                self.holds(c, V::new(foot_r + r * f, y, 0.))
            });
            let knots_fit = self
                .profile
                .iter()
                .filter(|&&(_, ky)| (ky - floor) * side > 0. && (tip_y - ky) * side > 0.)
                .all(|&(kr, ky)| {
                    let h = (ky - floor) * side / rise;
                    let q = (1. + BLUNT * BLUNT).sqrt() - h * PEAK;
                    let f = (q * q - BLUNT * BLUNT).max(0.).sqrt();
                    foot_r + r * f <= kr
                });
            if rings_fit && knots_fit {
                return Some(Crown {
                    level: floor * plane[1],
                    foot,
                    rise,
                    pile: Some(r),
                });
            }
        }
        let solve = |slope: f32| {
            let reach = slope.abs() * wide;
            let (mut lo, mut hi) = if slope > 0. {
                (flat - reach, flat)
            } else {
                (flat, flat + reach)
            };
            for _ in 0..13 {
                let mid = (lo + hi) * 0.5;
                if c.below(plane, mid) + fit(mid, slope).2 < volume {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let level = (lo + hi) * 0.5;
            let (foot, rise, extra) = fit(level, slope);
            let held = c.below(plane, level) + extra;
            ((held / volume - 1.).abs() < 0.015).then_some(Crown {
                level,
                foot,
                rise,
                pile: None,
            })
        };
        let mut crown = solve(slope);
        if crown.is_none() {
            // A brimming chamber has no headroom for the whole cone.
            let (mut lo, mut hi) = (0., 1.);
            for _ in 0..5 {
                let mid = (lo + hi) * 0.5;
                if let Some(fits) = solve(slope * mid) {
                    (crown, lo) = (Some(fits), mid);
                } else {
                    hi = mid;
                }
            }
        }
        // A surface in two pieces has no single middle to raise.
        let crown = crown.filter(|k| k.rise.abs() > wide * 0.004)?;
        let wet = |&(y, r): &(f32, f32)| (crown.level - plane[1] * y).abs() < plane[0] * r;
        let pieces = c
            .slices
            .windows(2)
            .filter(|p| !wet(&p[0]) && wet(&p[1]))
            .count()
            + wet(&c.slices[0]) as usize;
        (pieces <= 1).then_some(crown)
    }

    /// Cut each chamber by its own level plane, raise or sink the cone that
    /// grains hold, and trace any falling stream along local gravity.
    pub(super) fn cut(&self, m: &mut Model, lie: &Lie) {
        let Lie {
            ups,
            grav,
            volumes,
            pour,
            ..
        } = lie;
        let wet_chambers = self
            .chambers
            .iter()
            .zip(volumes)
            .filter(|(c, v)| **v > c.capacity * 1e-3)
            .count()
            .max(1);
        let grains = self.repose > 0.;
        let stream = if grains {
            TRICKLE_TRIANGLES
        } else {
            STREAM_TRIANGLES
        };
        let chamber_budget = (MAX_TRIANGLES - stream) / wet_chambers;
        let mut levels = vec![f32::NAN; volumes.len()];
        for (i, (c, &v)) in self.chambers.iter().zip(volumes).enumerate() {
            if v > c.capacity * 1e-3 {
                let (up, plane) = (ups[i], lean(ups[i]));
                let heading = up.x.atan2(up.z);
                let crown = grains.then(|| self.crown(i, lie)).flatten();
                match crown {
                    Some(k @ Crown { pile: Some(r), .. }) => {
                        levels[i] = k.level + k.rise;
                        self.pile(m, k, r, grav.y.signum());
                    }
                    Some(k) if self.solid(m, c, plane, k.level, heading, chamber_budget, Some(k)) => {
                        levels[i] = k.level + k.rise;
                    }
                    _ => {
                        let level = c.level(plane, v);
                        levels[i] = level;
                        self.solid(m, c, plane, level, heading, chamber_budget, None);
                    }
                }
            }
        }
        if let Some((from, to)) = *pour {
            let neck = V::Y * self.chambers[from.min(to)].y[1];
            let c = &self.chambers[to];
            let level = levels[to];
            let (up, plane) = (ups[to], lean(ups[to]));
            let surface_n = radial(up.x.atan2(up.z)) * plane[0] + V::Y * plane[1];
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
            if fall > 1e-4 && grains {
                let sown = volumes[to] / volumes.iter().sum::<f32>().max(1e-12);
                self.trickle(m, c, neck, dir, fall, r, sown);
            } else if fall > 1e-4 {
                m.rod(self.paint, neck - dir * fall, neck, ra, r, 8);
            }
        }
    }

    /// Grains speed up as they fall, so the thread draws out thin and frays.
    /// A few bounce where it lands. `sown` moves them on from cut to cut.
    #[allow(clippy::too_many_arguments)]
    fn trickle(&self, m: &mut Model, c: &Chamber, neck: V, up: V, fall: f32, r: f32, sown: f32) {
        let mut mesh = Cut::default();
        let side = up.any_orthonormal_vector();
        let front = side.cross(up);
        let (turns, sides) = if m.distant { (5, 5) } else { (12, 7) };
        let noise =
            |i: usize| (i as f32 * 12.9898 + (sown * 400.).floor() * 4.137).sin() * 43758.547;
        let noise = |i: usize| noise(i) - noise(i).floor();
        let thin = |z: f32| r * (1. + z / r).powf(-0.25);
        for j in 0..=turns {
            let z = fall * (j as f32 / turns as f32).powf(1.4);
            let fray = 0.3 * z / fall;
            for i in 0..=sides {
                let (s, c) = (TAU * i as f32 / sides as f32).sin_cos();
                let out = side * c + front * s;
                let wide = thin(z) * (1. + fray * (noise(j * 16 + i % sides) - 0.5));
                // This chart marks grains in flight and counts metres fallen.
                let at = [64. + i as f32 / sides as f32, z];
                mesh.vertex(neck - up * z + out * wide, out, at);
            }
        }
        for j in 0..turns as u32 {
            let row = sides as u32 + 1;
            mesh.strip(j * row, (j + 1) * row, sides as u32);
        }
        if !m.distant {
            let size = thin(fall) * 0.42;
            for i in 0..12 {
                let life = (noise(i + 300) + sown * 90.).fract();
                let (s, cs) = (TAU * noise(i + 340)).sin_cos();
                let away = r * (0.4 + 2.4 * noise(i + 380)) * life;
                let hop = r * (0.4 + 2.2 * noise(i + 420)) * 4. * life * (1. - life);
                let p = neck - up * (fall - hop - size) + (side * cs + front * s) * away;
                if p.y >= c.y[0] + size
                    && p.y <= c.y[1] - size
                    && p.x.hypot(p.z) + size < self.radius(p.y)
                    && p.x.hypot(p.z) < self.radius(p.y - size).min(self.radius(p.y + size))
                {
                    mesh.grain(p, size);
                }
            }
        }
        m.append(self.paint, &mesh.vertices, &mesh.indices);
    }

    /// A pile that has not reached the wall yet, on a floor facing `side`.
    fn pile(&self, m: &mut Model, crown: Crown, r: f32, side: f32) {
        let mut mesh = Cut::default();
        let n = V::Y * side;
        let sides = if m.distant { SIDES / 2 } else { SIDES };
        let steps = if m.distant { &FAR_RINGS[..] } else { &RINGS[..] };
        let rim: Vec<V> = (0..sides)
            .map(|i| crown.foot + radial(side * TAU * i as f32 / sides as f32) * r)
            .collect();
        mesh.fan(&rim, crown.foot, -n);
        mesh.cone(&rim, crown.foot, n, crown.rise, steps);
        m.append(self.paint, &mesh.vertices, &mesh.indices);
    }

    #[allow(clippy::too_many_arguments)]
    fn solid(
        &self,
        m: &mut Model,
        c: &Chamber,
        [s, b]: [f32; 2],
        h: f32,
        heading: f32,
        budget: usize,
        crown: Option<Crown>,
    ) -> bool {
        let base_sides = if m.distant { SIDES / 2 } else { SIDES };
        // Each row puts two points on the rim, and every ring repeats them.
        let rings = match crown {
            Some(_) if m.distant => 4 * FAR_RINGS.len(),
            Some(_) => 4 * RINGS.len(),
            None => 2,
        };
        let max_rows = (budget
            .saturating_sub(4 * rings)
            .saturating_sub(4 * base_sides)
            / (2 * base_sides + rings)
            + 1)
        .max(2);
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
        let rim_max = 2 * rows.len() + 6;
        let wall_min = 2 * 8 * (rows.len() + 1);
        let cone_steps: Option<&[f32]> = if crown.is_some() {
            if !m.distant && wall_min + (2 * RINGS.len() - 1) * rim_max <= budget {
                Some(&RINGS[..])
            } else if wall_min + (2 * FAR_RINGS.len() - 1) * rim_max <= budget {
                Some(&FAR_RINGS[..])
            } else {
                return false;
            }
        } else {
            None
        };
        let surf_tris = match cone_steps {
            Some(steps) => (2 * steps.len() - 1) * rim_max,
            None => 2 * rows.len().saturating_sub(1),
        };
        let sides = if rows.len() >= 2 {
            let fit = budget.saturating_sub(surf_tris) / (2 * (rows.len() + 1));
            fit.clamp(4, base_sides)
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
        if let (Some(crown), Some(steps)) = (crown, cone_steps) {
            // One loop around the wet rows, up the left side and back down.
            let mut loops = [vec![], vec![]];
            for (&y, &(_, a)) in rows.iter().zip(&wall) {
                if a.sin() < 1e-4 && !is_cut(y) {
                    continue;
                }
                let r = self.radius(y);
                for (rim, side) in loops.iter_mut().zip([-1., 1.]) {
                    rim.push(e * (r * a.cos()) + t * (side * r * a.sin()) + V::Y * y);
                }
            }
            let [mut rim, right] = loops;
            // A cut through a flat end leaves a long straight edge there.
            let bridge = |a: V, b: V| (1..4).map(move |i| a.lerp(b, i as f32 / 4.));
            let (Some(&a), Some(&b)) = (rim.last(), right.last()) else {
                m.append(self.paint, &mesh.vertices, &mesh.indices);
                return true;
            };
            let (start, end) = (rim[0], right[0]);
            rim.extend(bridge(a, b));
            rim.extend(right.into_iter().rev());
            rim.extend(bridge(end, start));
            rim.dedup_by(|a, b| a.distance_squared(*b) < 1e-13);
            mesh.cone(&rim, crown.foot, normal, crown.rise, steps);
            m.append(self.paint, &mesh.vertices, &mesh.indices);
            return true;
        }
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
        true
    }
}

/// How far a local normal leans across the axis, and along it. A perfectly
/// upright surface keeps a hair of slope so every row still has a chord.
fn lean(up: V) -> [f32; 2] {
    [up.x.hypot(up.z).max(1e-3), up.y]
}

fn turned(a: &[V; MAX_CHAMBERS], b: &[V; MAX_CHAMBERS]) -> bool {
    a.iter().zip(b).any(|(a, b)| a.distance(*b) >= TURN)
}

/// Height of a cone with a blunt tip, from 1 in the middle to 0 at the rim.
fn cone(f: f32) -> f32 {
    ((1. + BLUNT * BLUNT).sqrt() - (f * f + BLUNT * BLUNT).sqrt()) / PEAK
}

impl Flow {
    fn show(&mut self, ups: [V; MAX_CHAMBERS], grav: V) {
        self.shown = Lie {
            ups,
            grav,
            volumes: self.volumes.clone(),
            heaps: self.heaps,
            pour: self.pour,
        };
    }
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
    /// Flat cover over a closed loop, seen from `n`.
    fn fan(&mut self, rim: &[V], foot: V, n: V) {
        let first = self.vertices.len() as u32;
        self.vertex(foot, n, [0.5; 2]);
        for &p in rim {
            self.vertex(p, n, [0.5; 2]);
        }
        let count = rim.len() as u32;
        for i in 0..count {
            let (a, b) = (first + 1 + i, first + 1 + (i + 1) % count);
            let up = (rim[i as usize] - foot).cross(rim[((i + 1) % count) as usize] - foot);
            self.indices.extend(if up.dot(n) > 0. {
                [first, a, b]
            } else {
                [first, b, a]
            });
        }
    }
    /// Raise a cone over a flat loop. The rim itself never moves, so it stays
    /// closed against whatever wall it was cut from.
    fn cone(&mut self, rim: &[V], foot: V, n: V, rise: f32, steps: &[f32]) {
        let turn: V = (0..rim.len())
            .map(|i| (rim[i] - foot).cross(rim[(i + 1) % rim.len()] - foot))
            .sum();
        let ring: Vec<V> = if turn.dot(n) < 0. {
            rim.iter().rev().copied().collect()
        } else {
            rim.to_vec()
        };
        let (first, count) = (self.vertices.len() as u32, ring.len() as u32);
        // A pit shades itself, and a pile stands a little clear of the glass.
        let wide = rim
            .iter()
            .map(|p| p.distance(foot))
            .fold(f32::INFINITY, f32::min);
        let deep = (-rise / wide.max(1e-6)).clamp(-0.2, 0.8);
        let open = |f: f32| {
            if deep > 0. {
                1. - deep * cone(f)
            } else {
                1. + deep * (1. - cone(f))
            }
        };
        for &f in std::iter::once(&1.).chain(steps) {
            for (i, &p) in ring.iter().enumerate() {
                self.vertex(
                    foot + (p - foot) * f + n * (rise * cone(f)),
                    V::ZERO,
                    [32., open(f)],
                );
                if f == 0. && i == 0 {
                    break;
                }
            }
        }
        let start = self.indices.len();
        for j in 0..steps.len() as u32 {
            let (outer, inner) = (first + j * count, first + (j + 1) * count);
            for i in 0..count {
                let next = (i + 1) % count;
                if steps[j as usize] == 0. {
                    self.indices.extend([outer + i, outer + next, inner]);
                } else {
                    self.indices.extend([outer + i, outer + next, inner + i]);
                    self.indices.extend([inner + i, outer + next, inner + next]);
                }
            }
        }
        // Weight by area, so slivers along a flat end do not crease it.
        for k in (start..self.indices.len()).step_by(3) {
            let at = [0, 1, 2].map(|o| self.indices[k + o] as usize);
            let [a, b, c] = at.map(|i| V::from(self.vertices[i].position));
            let face = (b - a).cross(c - a);
            for i in at {
                self.vertices[i].normal = (V::from(self.vertices[i].normal) + face).into();
            }
        }
        for v in &mut self.vertices[first as usize..] {
            v.normal = V::from(v.normal).try_normalize().unwrap_or(n).into();
        }
    }
    fn grain(&mut self, p: V, r: f32) {
        let first = self.vertices.len() as u32;
        for d in [V::X, V::Z, -V::X, -V::Z, V::Y, -V::Y] {
            self.vertex(p + d * r, d, [0.5; 2]);
        }
        for i in 0..4 {
            let (a, b) = (first + i, first + (i + 1) % 4);
            self.indices.extend([b, a, first + 4, a, b, first + 5]);
        }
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
