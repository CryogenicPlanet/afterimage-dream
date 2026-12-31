//! The body between the keys and the lens. It turns what the feet did this
//! tick into momentum, a gait, weight on the knees and breath, and moves the
//! eye with them. Yaw and pitch pass through untouched, so aim is never late,
//! and the simulation keeps its own steady camera for sight and rules.
use super::{Camera, DT, Game, heading, xz};
use crate::wardrobe::wearer::{Hold, Wearer};
use glam::{Vec2, Vec3, Vec3Swizzles, vec2};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

mod shoes;
use shoes::{BACK, Feet, Walk};
pub(crate) use shoes::{BALL, Shoe};

const WALK: f32 = 2.75;
const SPRINT: f32 = 5.6;
/// Upward speed of a standing jump, in metres a second.
const SPRING: f32 = 3.45;
/// A jump asked for this long before landing still happens, and one asked for
/// this long after a ledge still counts as leaving it.
const FORGIVE: f32 = 0.11;
/// The eyes sit this far in front of the neck.
const NECK: f32 = 0.055;

/// Bend down to look across a tabletop or take cover. Move the actual
/// eye so sight checks, tools and the Architect all see the same change.
/// The feet and the space reserved for standing stay put.
#[derive(Clone, Copy, Default)]
pub(crate) struct Stance(f32);

impl Stance {
    pub(crate) fn step(&mut self, crouch: bool) {
        let rate = if crouch { 3.6 } else { -3.1 };
        self.0 = (self.0 + rate * DT).clamp(0., 1.);
    }

    pub(crate) fn eye(self) -> f32 {
        let t = self.0;
        1.63 - 0.58 * t * t * (3. - 2. * t)
    }

    /// Knees fold forward, so the head dips ahead of the feet on the way.
    fn bow(self) -> f32 {
        let t = self.0 * (1. - self.0);
        0.9 * t * t
    }
}

/// A sole meeting the ground.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Tread {
    /// Left is -1, right is 1.
    pub side: f32,
    /// 1 is a walking step. A sprint or a landing presses harder.
    pub weight: f32,
    pub speed: f32,
    pub landing: bool,
}

/// What the ground did under the player during one tick.
pub(crate) struct Footing<'a> {
    /// Height of the soles in the world, and above whatever is below them.
    pub soles: f32,
    pub air: f32,
    /// The eye over the soles.
    pub head: f32,
    /// Downward speed at the start of the tick.
    pub fall: f32,
    /// Distance walked, which differs from the camera's on a wrapped floor.
    pub travel: f32,
    pub gravity: f32,
    /// Height of whatever a shoe would stand on here.
    pub ground: &'a dyn Fn(Vec2) -> f32,
}

#[derive(Clone, Copy, Default)]
struct Spring {
    x: f32,
    v: f32,
}
impl Spring {
    fn step(&mut self, rate: f32, damping: f32) {
        self.v -= (rate * rate * self.x + 2. * damping * rate * self.v) * DT;
        self.x += self.v * DT;
        if self.x.abs() < 1e-6 && self.v.abs() < 1e-5 {
            *self = Self::default();
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Frame {
    /// Where the simulation put the eye, less any step the knees still absorb.
    at: Vec3,
    /// What the body adds to it.
    sway: Vec3,
    roll: f32,
    hips: f32,
    shoes: [Shoe; 2],
    soles: f32,
}

#[derive(Clone, Default)]
pub(crate) struct Body {
    source: Option<Vec3>,
    previous: Frame,
    current: Frame,
    velocity: Vec2,
    /// Filtered push of the ground, in m/s².
    lean: Vec2,
    soles: f32,
    drive: f32,
    /// Zero as a heel lands, one as the next one does.
    phase: f32,
    /// Steps a second.
    cadence: f32,
    steps: u32,
    feet: Feet,
    /// Between the first step out of a stand and the one that ends in it.
    underway: bool,
    pub(crate) pace: f32,
    run: f32,
    knees: Spring,
    ledge: Spring,
    hips: Spring,
    turning: bool,
    breath: f32,
    clock: f32,
    pub(crate) effort: f32,
    airborne: f32,
    leapt: bool,
    asked: f32,
    /// The sole that landed this tick.
    pub(crate) tread: Option<Tread>,
    /// What the hands are on, or were a moment ago.
    pub(crate) hold: Option<Hold>,
    /// A display frame can span several ticks. Keep the last few steps.
    trail: [Tread; 4],
}

fn blend(rate: f32) -> f32 {
    1. - (-rate * DT).exp()
}
fn turn(from: f32, to: f32) -> f32 {
    (to - from + PI).rem_euclid(TAU) - PI
}
fn right(yaw: f32) -> Vec2 {
    let f = heading(yaw);
    vec2(f.y, -f.x)
}

impl Body {
    /// Everything the body was doing survives a doorway. Only the path between
    /// the two rooms is not drawn.
    pub(crate) fn cross(&mut self, link: crate::portal::Link) {
        self.velocity = link.vector(self.velocity);
        self.lean = link.vector(self.lean);
        self.hips.x += link.yaw;
        self.current.hips += link.yaw;
        self.current.sway = xz(link.vector(self.current.sway.xz()), self.current.sway.y);
    }

    /// A vehicle moved the feet after the step.
    pub(crate) fn carry(&mut self, camera: Camera) {
        let eye = xz(camera.p, camera.eye);
        let by = eye - self.source.replace(eye).unwrap_or(eye);
        self.current.at += by;
        self.feet.carry(by);
        self.current.shoes = self.feet.shoes;
    }

    /// Weight takes a moment to follow the keys, and longer to reach a sprint.
    /// In the air it can still steer, but letting go does not stop it.
    pub(crate) fn push(
        &mut self,
        velocity: &mut Vec2,
        way: Vec2,
        stance: Stance,
        sprint: bool,
        footing: bool,
        drag: f32,
    ) {
        let sprinting = sprint && stance.0 == 0. && way != Vec2::ZERO;
        self.drive += (f32::from(u8::from(sprinting)) - self.drive) * blend(10.);
        let speed = if stance.0 > 0. {
            1.25
        } else {
            WALK + (SPRINT - WALK) * self.drive
        };
        let target = way.clamp_length_max(1.) * speed * drag;
        let grip = match (footing, way == Vec2::ZERO) {
            (true, _) => 11.,
            (false, false) => 6.,
            (false, true) => 2.5,
        };
        *velocity += (target - *velocity) * blend(grip);
    }

    /// A press while falling is kept until the feet touch down.
    pub(crate) fn jump(&mut self, footing: bool, lift: &mut f32) {
        let late = !self.leapt && self.airborne < FORGIVE && *lift <= 0.;
        if footing || late {
            *lift = SPRING;
            self.leapt = true;
            self.asked = 0.;
        } else {
            self.asked = FORGIVE;
        }
    }
    pub(crate) fn land(&mut self, footing: bool, lift: &mut f32) {
        if footing && self.asked > 0. {
            self.jump(true, lift);
        }
        self.asked = (self.asked - DT).max(0.);
    }

    pub(crate) fn step(&mut self, start: Camera, end: Camera, stance: Stance, ground: Footing) {
        // An edit or a doorway put the eye here. Walk on from where it is.
        let placed = self.source != Some(xz(start.p, start.eye));
        if placed {
            self.current.at = xz(start.p, start.eye);
        }
        if self.source.is_none() {
            self.hips.x = end.yaw;
            self.current.hips = end.yaw;
        }
        // One full sprint tick is 9.3 cm. Never draw a path across a cut.
        let cut = start.p.distance(end.p) > 0.10;
        self.source = Some(xz(end.p, end.eye));
        self.clock += DT;

        let footing = ground.air <= 0.;
        let speed = if footing { ground.travel / DT } else { 0. };
        if !cut {
            // Scraping along an obstacle is uneven. The torso is not.
            let change = ((end.p - start.p) / DT - self.velocity) * blend(24.);
            self.velocity += change;
            let push = if footing {
                (change / DT).clamp_length_max(38.)
            } else {
                Vec2::ZERO
            };
            self.lean += (push - self.lean) * blend(12.);
        }
        self.pace += ((speed / WALK).min(1.) - self.pace) * blend(10.);
        self.run += (((speed - 3.1) / 1.6).clamp(0., 1.) - self.run) * blend(8.);

        // Sprinting costs breath over a few seconds and gives it back slowly.
        let labour = speed > 3.6;
        let (goal, rate) = if labour { (1., 0.3) } else { (0., 0.16) };
        self.effort += (goal - self.effort) * blend(rate);
        self.breath = (self.breath + DT * (0.23 + 0.47 * self.effort)).fract();

        self.follow(end.yaw, speed);
        self.tread = self.stride(speed, footing, stance, &ground);
        if self.tread.is_some_and(|t| t.landing) {
            self.knees.v -= ground.fall.clamp(0., 8.5) * 0.5;
        }
        self.knees.step(13., 0.82);

        // A slope carries the feet at its own angle. Anything steeper is a
        // stair, which the knees take up over the next few ticks.
        let rise = ground.soles - self.soles;
        self.soles = ground.soles;
        if cut || placed {
            self.ledge = Spring::default();
        } else if footing && self.airborne == 0. {
            let slope = 0.8 * ground.travel + 0.6 * DT;
            self.ledge.x -= rise - rise.clamp(-slope, slope);
        }
        self.ledge.step(17., 1.);
        self.airborne = if footing { 0. } else { self.airborne + DT };
        self.leapt &= !footing;

        let walk = Walk {
            hips: end.p + heading(self.hips.x) * BACK,
            yaw: self.hips.x,
            velocity: if ground.travel > 1e-4 || !footing {
                self.velocity
            } else {
                Vec2::ZERO
            },
            run: self.run,
            cadence: self.cadence,
            phase: self.phase,
            support: usize::from(self.side() > 0.),
            soles: ground.soles,
            footing,
            ground: ground.ground,
        };
        if cut || placed {
            self.feet.stand(&walk);
        } else {
            if ground.travel <= 1e-4 && footing {
                // A ride takes the feet along with everything else.
                self.feet.carry(xz(end.p - start.p, 0.));
            }
            self.feet.step(&walk);
        }

        let next = Frame {
            at: xz(end.p, ground.soles + ground.head + self.ledge.x),
            hips: self.hips.x,
            shoes: self.feet.shoes,
            soles: ground.soles + self.ledge.x,
            ..self.sway(end.yaw, stance)
        };
        self.previous = if cut {
            Frame {
                at: next.at,
                shoes: next.shoes,
                soles: next.soles,
                hips: next.hips,
                ..self.current
            }
        } else {
            self.current
        };
        self.current = next;
    }

    /// Hips catch up with the head: at once on the move, and only after a wide
    /// look when standing, with a shuffle of both feet.
    fn follow(&mut self, yaw: f32, speed: f32) {
        let ahead = turn(self.hips.x, yaw);
        if speed > 0.3 {
            self.turning = false;
        } else if ahead.abs() > 0.65 {
            self.turning = true;
        } else if ahead.abs() < 0.06 {
            self.turning = false;
        }
        let (pull, rate) = if speed > 0.3 {
            (ahead, 9.)
        } else if self.turning {
            (ahead, 7.)
        } else {
            (0., 7.)
        };
        self.hips.v += (rate * rate * pull - 2. * rate * self.hips.v) * DT;
        self.hips.x += self.hips.v * DT;
    }

    /// Longer and quicker steps share a change of speed. Low gravity lengthens
    /// them, as the leg swings under its own weight.
    fn stride(
        &mut self,
        speed: f32,
        footing: bool,
        stance: Stance,
        ground: &Footing,
    ) -> Option<Tread> {
        let landing = footing && self.airborne > 0.05;
        let shuffle = self.turning && speed < 0.3;
        if !footing || !(landing || shuffle || speed > 0.05 || self.phase > 0.) {
            return None;
        }
        // The first step out of a stand is short, and so is the last one,
        // which brings the trailing foot up beside the other.
        let mut cadence = 1.35 * speed.sqrt() * ground.gravity.clamp(0.1, 4.).powf(0.25);
        cadence *= 1. + 0.16 * stance.0;
        cadence = cadence.max(if shuffle { 2.6 } else { 1.5 });
        if !self.underway {
            cadence *= 1.5;
        }
        self.cadence = cadence;
        self.phase += cadence * DT;
        if !landing && self.phase < 1. {
            return None;
        }
        self.steps += 1;
        self.underway = speed >= 0.3 || shuffle;
        self.phase = if landing || !self.underway {
            0.
        } else {
            self.phase - 1.
        };
        let side = self.side();
        let weight = if landing {
            (0.9 + 0.25 * ground.fall.max(0.)).min(2.6)
        } else {
            (0.38 + 0.225 * speed).clamp(0.4, 1.6)
        };
        let tread = Tread {
            side,
            weight,
            speed,
            landing,
        };
        self.trail[self.steps as usize % 4] = tread;
        Some(tread)
    }

    /// The foot that carries the weight now.
    fn side(&self) -> f32 {
        if self.steps & 1 == 0 { -1. } else { 1. }
    }

    fn sway(&self, yaw: f32, stance: Stance) -> Frame {
        let run = self.run;
        let across = right(yaw);
        // Walking vaults over a straight leg and is lowest as the heel lands.
        // Running falls into a bent one and floats just before it lands.
        let vault = 0.5 * (PI * self.phase).sin() + 0.25 * (1. - (TAU * self.phase).cos()) - 0.57;
        let bounce = 0.5 * (TAU * (self.phase - 0.87)).cos();
        let up = self.pace * (0.017 * vault * (1. - run) + 0.023 * bounce * run);
        let over = self.pace * self.side() * (PI * self.phase).sin();
        let still = 1. - self.pace;
        let air = (TAU * self.breath).sin() + 0.22 * (2. * TAU * self.breath).sin();
        // Balance is never perfect. Two slow periods never line up.
        let drift = vec2(
            0.0021 * (self.clock * 1.93).sin() + 0.0012 * (self.clock * 0.71).sin(),
            0.0016 * (self.clock * 1.37 + 1.).sin(),
        ) * (still * (1. + 1.4 * self.effort));

        let mut side = over * (0.0085 - 0.0025 * run) * (1. + 0.4 * stance.0);
        side += drift.x;
        let ahead = stance.bow() + drift.y;
        let level = self.lean * 0.0016 + across * side - heading(yaw) * ahead;
        let height =
            up + self.knees.x + air * (0.0013 + 0.0055 * self.effort) * (0.45 + 0.55 * still);
        Frame {
            sway: xz(level, height),
            roll: -self.lean.dot(across) * 0.0012
                - self.velocity.dot(across) * 0.0021
                - over * 0.0016,
            ..Default::default()
        }
    }

    /// `ease` scales everything the body adds. Stairs and crouching stay.
    pub(crate) fn present(&self, mut camera: Camera, fraction: f32, ease: f32) -> Camera {
        // An edit or explicit camera placement between ticks is a cut.
        if self.source != Some(xz(camera.p, camera.eye)) {
            return camera;
        }
        let (a, b) = (&self.previous, &self.current);
        let mix = |a: Vec3, b: Vec3| a + (b - a) * fraction;
        let mut at = mix(a.at, b.at) + mix(a.sway, b.sway) * ease;
        // The eyes swing around the neck as soon as the head turns.
        let hips = a.hips + (b.hips - a.hips) * fraction;
        at -= xz(heading(camera.yaw) - heading(hips), 0.) * (NECK * ease);
        camera.p = at.xz();
        camera.eye = at.y;
        camera.roll += (a.roll + (b.roll - a.roll) * fraction) * ease;
        camera
    }

    /// The body under that eye, for everyone's view of it including its own.
    pub(crate) fn wearer(&self, camera: Camera, eye: Camera, fraction: f32) -> Option<Wearer> {
        if self.source != Some(xz(camera.p, camera.eye)) {
            return None;
        }
        let (a, b) = (&self.previous, &self.current);
        Some(Wearer {
            eye: xz(eye.p, eye.eye),
            soles: a.soles + (b.soles - a.soles) * fraction,
            yaw: a.hips + turn(a.hips, b.hips) * fraction,
            look: [eye.yaw, eye.pitch],
            shoes: [0, 1].map(|k| a.shoes[k].mix(b.shoes[k], fraction)),
            velocity: self.velocity,
            pace: self.pace,
            run: self.run,
            breath: self.breath,
            hold: self.hold,
            armed: false,
        })
    }

    pub(crate) fn velocity(&self) -> Vec2 {
        self.velocity
    }
    pub(crate) fn grounded(&self) -> bool {
        self.airborne == 0.
    }
    pub(crate) fn steps(&self) -> u32 {
        self.steps
    }
    /// Steps taken after the given count.
    pub(crate) fn since(&self, count: u32) -> impl Iterator<Item = Tread> {
        let new = self.steps.saturating_sub(count).min(4);
        (self.steps - new + 1..=self.steps).map(|i| self.trail[i as usize % 4])
    }
    /// The shoes that came down this tick, with the weight on each. The left
    /// one's is negative.
    pub(crate) fn landed(&self) -> impl Iterator<Item = (Shoe, f32)> + '_ {
        self.tread.into_iter().flat_map(|t| {
            [-1., 1.]
                .into_iter()
                .zip(self.current.shoes)
                .filter(move |(side, _)| t.landing || t.side == *side)
                .map(move |(side, shoe)| (shoe, side * t.weight))
        })
    }
    /// One half turn a step, shared by the hands.
    pub(crate) fn swing(&self) -> f32 {
        PI * ((self.steps & 1) as f32 + self.phase)
    }
}

/// Move by a step, up to whatever is in the way and then along it, so a shoulder
/// slides past a table at an even pace instead of catching on its edge. `go`
/// tests an offset and takes it. As a probe it only asks what is solid there.
pub(crate) fn slide(step: Vec2, mut go: impl FnMut(Vec2, bool) -> bool) {
    if go(step, false) {
        return;
    }
    let mut left = step;
    for part in [0.5, 0.25, 0.125, 0.0625] {
        if go(step * part, false) {
            left -= step * part;
        }
    }
    // Away from the middle of all the directions that something blocks. Their
    // ends are found closely, or the body would bounce along a flat edge.
    const RAYS: usize = 16;
    let reach = step.length();
    let mut blocked = |angle: f32| !go(heading(angle) * reach, true);
    let rays: [bool; RAYS] = std::array::from_fn(|i| blocked(TAU * i as f32 / RAYS as f32));
    let mut away = Vec2::ZERO;
    for (i, &here) in rays.iter().enumerate() {
        if here == rays[(i + 1) % RAYS] {
            continue;
        }
        let mut end = TAU * i as f32 / RAYS as f32;
        for halving in 1..=5 {
            let next = end + TAU / (RAYS << halving) as f32;
            if blocked(next) == here {
                end = next;
            }
        }
        away += heading(end - FRAC_PI_2) * if here { -1. } else { 1. };
    }
    let away = away.normalize_or_zero();
    let along = left - away * left.dot(away).min(0.);
    // Straight into a flat wall is a stop, not a slow drift to one side.
    if away != Vec2::ZERO && along.length_squared() > 0.08 * left.length_squared() {
        for clearance in [0., 0.03, 0.12, 0.3] {
            if go(along + away * (reach * clearance), false) {
                return;
            }
        }
    }
    for part in [vec2(left.x, 0.), vec2(0., left.y)] {
        if part != Vec2::ZERO {
            let _ = go(part, false) || go(part * 0.5, false);
        }
    }
}

impl Game {
    pub(crate) fn cut_camera(&mut self) {
        self.optics = Default::default();
        self.body = Body::default();
        if let Some(e) = &mut self.excursion {
            e.body = Body::default();
        }
    }

    /// Nobody has a body on a wall, a ceiling or a loop yet.
    pub(crate) fn wearer(&self, eye: Camera) -> Option<Wearer> {
        let (body, camera) = match &self.excursion {
            Some(e) if e.detached() => {
                return None;
            }
            Some(e) => (&e.body, e.camera),
            None => (&self.body, self.camera),
        };
        let mut w = body.wearer(camera, eye, self.step_fraction as f32)?;
        w.armed = self.equipment.ready();
        if let (Some(hold), Some((at, half))) = (&mut w.hold, self.carried(eye)) {
            (hold.at, hold.half) = (at, half);
        }
        Some(w)
    }

    /// The hands stay on something for a moment after it leaves them.
    pub(super) fn step_hands(&mut self) {
        let carried = self.carried(self.camera);
        let hold = &mut self.body.hold;
        let grip = hold.map_or(0., |h| h.grip);
        if let Some((at, half)) = carried {
            let grip = (grip + DT / 0.18).min(1.);
            *hold = Some(Hold { at, half, grip });
        } else if let Some(h) = hold {
            h.at.z -= 0.8 * DT;
            h.grip -= DT / 0.32;
            if h.grip <= 0. {
                *hold = None;
            }
        }
    }

    pub(crate) fn player_camera(&self) -> Camera {
        let f = self.step_fraction as f32;
        let ease = if self.steady { 0.12 } else { 1. };
        let camera = match &self.excursion {
            Some(e) => e.world(e.body.present(e.camera, f, ease), self.bend()),
            None => self.body.present(self.camera, f, ease),
        };
        let camera = match &self.excursion {
            Some(e) if e.detached() => camera,
            _ => self.unrest.hit_view(camera, self.time() + f * DT),
        };
        let mut camera = self
            .world
            .flight
            .aftershock(self.equipment.report.present(camera));
        if self.excursion.is_none() {
            let sim = xz(self.camera.p, self.camera.eye);
            let want = xz(camera.p, camera.eye);
            let clear = |q: Vec3| {
                self.nav.line(sim, q)
                    && self.nav.body_clear(q.xz(), self.feet, 0.08)
                    && q.y <= self.headroom(q.xz()) + 1.73
            };
            if !clear(want) {
                let (mut lo, mut hi) = (0., 1.);
                for _ in 0..7 {
                    let mid = 0.5 * (lo + hi);
                    if clear(sim.lerp(want, mid)) {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                let safe = sim.lerp(want, lo);
                camera.p = safe.xz();
                camera.eye = safe.y;
            }
        }
        camera
    }
}
