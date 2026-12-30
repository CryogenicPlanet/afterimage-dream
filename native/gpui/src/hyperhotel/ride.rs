//! A one-way return reward for the two orientations of a square.
//! The room graph and its distance fields describe walking only.
use super::*;
use crate::data::heading;

// The narrowest point is between the two folded leaves. The handrails,
// instrument glass and upper curls are outside this swept body volume.
const FOLD: f32 = 0.81;
const PASSAGE: f32 = JAMB * FOLD - 0.04 - BODY;
const REAR: f32 = -0.635 + BODY;
const HEADROOM: f32 = 2.14;
const SCREEN: f32 = 2.61;
const INSIDE: f32 = LIFT - 0.21 - BODY;
const SILL: f32 = LIFT + BODY;
const GATE: u16 = 70;
const SEAL: u16 = 27;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Shut,
    Opening(u16),
    Open,
    Dismissed(u16),
    Boarding(u16),
    Descending(u16),
    Arrived(u16),
}

#[derive(Clone, Copy, Debug)]
pub struct Ride {
    pub(super) visit: Visit,
    side: usize,
    phase: Phase,
}

impl From<Visit> for Ride {
    fn from(visit: Visit) -> Self {
        Self {
            visit,
            side: S,
            phase: Phase::Shut,
        }
    }
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn fold(open: f32) -> f32 {
    ease((open - 0.2) * 1.25)
}

impl Ride {
    pub(super) fn active(self) -> Option<usize> {
        (self.phase != Phase::Shut).then_some(self.side)
    }
    pub fn room(self) -> u16 {
        self.visit.room()
    }
    pub fn world_camera(self, c: Camera) -> Camera {
        self.visit.world_camera(c)
    }
    pub fn in_lobby(self, p: Vec2) -> Option<u16> {
        if p.abs().max_element() < SILL {
            None
        } else {
            self.visit.in_lobby(p)
        }
    }
    pub fn ceiling(self, p: Vec2) -> f32 {
        if p.abs().max_element() < SILL {
            HEADROOM
        } else {
            CEILING
        }
    }
    fn facing(c: Camera) -> Option<usize> {
        DIRS.iter().position(|&n| {
            (SILL - 0.001..=3.18).contains(&c.p.dot(n))
                && c.p.dot(n.perp()).abs() < 1.31
                && heading(c.yaw).dot(n) > 0.53
        })
    }
    fn deep(self, p: Vec2) -> bool {
        p.abs().max_element() < SILL && p.dot(DIRS[self.side]) <= INSIDE - 0.15
    }
    pub fn press(&mut self, c: Camera, feet: f32) -> Option<&'static str> {
        match self.phase {
            Phase::Shut => {
                let Some(side) = Self::facing(c) else {
                    return Some("Face the lift and step up to the brass buttons.");
                };
                if !self.visit.can_call() {
                    return Some("The lift answers at 211 and 511. Walk a square from 111.");
                }
                self.side = side;
                self.phase = Phase::Opening(0);
                None
            }
            Phase::Open if self.visit == HOME && c.p.abs().max_element() >= SILL => {
                Some("The car returns to 111. Walk a square to call it again.")
            }
            Phase::Open if self.visit == HOME => Some("Lobby 111. Walk out through the open gate."),
            Phase::Open if !self.deep(c.p) => Some("Step fully into the car to ride down."),
            Phase::Open if feet > 0. => Some("Stand on the carpet to start the lift."),
            Phase::Open => {
                self.phase = Phase::Boarding(0);
                None
            }
            _ => None,
        }
    }
    pub fn hint(self, c: Camera) -> String {
        let n = self.room();
        let door = Self::facing(c).is_some();
        match self.phase {
            Phase::Opening(_) => "Opening the gate…".into(),
            Phase::Open if self.visit == HOME && c.p.abs().max_element() < SILL => {
                "111    Walk out through the gate".into()
            }
            Phase::Open if self.deep(c.p) => "Q   Ride down to 111".into(),
            Phase::Open if c.p.abs().max_element() < SILL => "Step further into the car".into(),
            Phase::Open if self.visit.can_call() => format!("Lobby {n}   ·   Step inside the lift"),
            Phase::Boarding(_) => "Gate closing   ·   Look through the grille".into(),
            Phase::Descending(_) => "Descending to 111".into(),
            Phase::Arrived(_) => "111   ·   Opening the gate…".into(),
            Phase::Shut if self.visit.can_call() && door => {
                format!("Lobby {n}   ·   Q   Call lift to 111")
            }
            Phase::Shut if self.visit.can_call() => {
                format!("Lobby {n}   ·   Approach the lift or follow blue to 111")
            }
            Phase::Shut if door => {
                format!("Lobby {n}   ·   Lift serves 211 and 511   ·   Gold to 211")
            }
            _ => match self.in_lobby(c.p) {
                Some(n) => format!("Lobby {n}   ·   Gold to 211    Blue to 111"),
                None => "Gold to 211    Blue to 111".into(),
            },
        }
    }
    fn duration(self) -> u16 {
        90 + 45 * self.visit.sheet as u16
    }
    pub fn tick(&mut self, p: Vec2) {
        use Phase::*;
        self.phase = match self.phase {
            Opening(t) if t + 1 >= GATE => Open,
            Opening(t) => Opening(t + 1),
            // Never time out an occupied car, even if the player stops in
            // the opening. Walking away unoccupied dismisses the car.
            Open if p.abs().max_element() > (if self.visit == HOME { 2.5 } else { 3.75 })
                || p.dot(DIRS[self.side]) < REAR - 0.1
                || p.dot(DIRS[self.side].perp()).abs() > 2.5 =>
            {
                Dismissed(GATE)
            }
            Dismissed(t) if t > 1 => Dismissed(t - 1),
            Dismissed(_) => Shut,
            Boarding(t) if t + 1 >= GATE + SEAL => Descending(0),
            Boarding(t) => Boarding(t + 1),
            Descending(t) if t + 1 >= self.duration() => {
                // 111 has the same origin. The shaft shutter is still
                // completely closed. Walking out fires the room cue.
                self.visit = HOME;
                Arrived(0)
            }
            Descending(t) => Descending(t + 1),
            Arrived(t) if t + 1 >= GATE + SEAL => Open,
            Arrived(t) => Arrived(t + 1),
            _ => self.phase,
        }
    }
    // A negative half-width means that the head or shoulders would
    // intersect the moving leaves. The opening can be used as soon as
    // the player fits, even with the mechanism still running.
    fn aperture(self) -> f32 {
        let t = match self.phase {
            Phase::Open => return PASSAGE,
            Phase::Opening(t) if SCREEN * ease(t as f32 / GATE as f32) - 0.034 >= HEADROOM => t,
            Phase::Arrived(t) => t.saturating_sub(SEAL),
            _ => return -1.,
        };
        JAMB * FOLD * fold(t as f32 / GATE as f32) - 0.04 - BODY
    }
    pub fn advance(&mut self, mut p: Vec2, delta: Vec2) -> Vec2 {
        if self.phase == Phase::Shut {
            return self.visit.advance(p, delta);
        }
        if !delta.is_finite() || delta.length_squared() > 64. * 64. {
            return p;
        }
        let n = (delta.length() / 0.06).ceil().max(1.) as usize;
        let step = delta / n as f32;
        let normal = DIRS[self.side];
        for _ in 0..n {
            for axis in 0..2 {
                if step[axis] == 0. {
                    continue;
                }
                let mut q = p;
                q[axis] += step[axis];
                let within = q.abs().max_element() < SILL;
                let z = q.dot(normal);
                let width = self.aperture();
                let inside = p.abs().max_element() < SILL;
                let x = q.dot(normal.perp()).abs();
                if within && z >= REAR && (x <= width || inside && x <= PASSAGE && z <= INSIDE) {
                    p = q;
                } else if !inside {
                    let old = self.visit;
                    p = self.visit.advance(p, q - p);
                    if self.visit != old {
                        self.phase = Phase::Shut;
                    }
                } else if !within && width >= 0. {
                    p = q;
                }
            }
        }
        p
    }
}

// The traveller stays in the car's frame of reference. The shaft and
// landing plates travel upwards past the grille while the dial unwinds.
impl Ride {
    pub(super) fn moving(
        self,
        recipe: HyperHotel,
        b: &mut Batch,
        points: &mut Vec<LightPoint>,
    ) -> Option<(Mat4, Mat4)> {
        use Phase::*;
        let d = self.active()?;
        let car = at(self.visit.origin(), (1 + d) as f32 * FRAC_PI_2);
        let m = car * Mat4::from_translation(Vec3::Z * LIFT);
        let mut a = Chart::new(recipe, self.visit, Some(d));
        // Raise the plaque and portcullis before opening the gate.
        // The frosted panel remains retracted while anyone is aboard.
        let (open, seal, travel) = match self.phase {
            Opening(t) | Dismissed(t) => (t, 0, 0.),
            Open => (GATE, 0, 0.),
            Boarding(t) => (GATE.saturating_sub(t), t.saturating_sub(GATE), 0.),
            Descending(t) => (0, SEAL, ease(t as f32 / self.duration() as f32)),
            Arrived(t) => (t.saturating_sub(SEAL), SEAL.saturating_sub(t), 0.),
            Shut => unreachable!(),
        };
        let open = open as f32 / GATE as f32;
        let lift = if matches!(self.phase, Opening(_) | Dismissed(_)) {
            open
        } else {
            1.
        };
        if lift < 1. {
            let slide = m * Mat4::from_translation(Vec3::Y * SCREEN * ease(lift));
            a.screen(slide);
            a.block(slide, vec3(0., 1.242, -0.653), vec3(1.69, 2.55, 0.035), OAK);
        }
        let shoe = m * Mat4::from_translation(Vec3::NEG_Y * 0.425 * ease(open * 2.4));
        a.block(shoe, vec3(0., 0.1, -0.039), vec3(2. * JAMB, 0.2, 0.04), INK);
        a.block(
            shoe,
            vec3(0., 0.21, -0.026),
            vec3(2. * JAMB, 0.026, 0.04),
            a.brass,
        );
        a.block(
            shoe,
            vec3(0., 0.16, -0.068),
            vec3(1.81, 0.047, 0.061),
            a.brass,
        );
        a.block(
            shoe,
            vec3(0., 0.395, -0.068),
            vec3(1.81, 0.032, 0.061),
            BRONZE,
        );
        a.plaque(
            m * Mat4::from_translation(vec3(0., 1.53 + 0.835 * ease(lift * 3.25), -0.042)),
            self.visit,
            1.,
        );
        a.grille(m, fold(open));
        let floor = self.visit.sheet as f32 * (1. - travel);
        iron::bezel(
            b,
            car * Mat4::from_translation(vec3(0., DIAL_Y, -WALL + 0.043)),
            recipe.brass,
        );
        a.indicator(
            car,
            floor,
            matches!(self.phase, Boarding(_) | Descending(_)),
        );
        if seal > 0 {
            let shut = ease(seal as f32 / SEAL as f32);
            let shaft = m
                * Mat4::from_translation(vec3(0., 2.75 * (1. - shut), 0.085))
                * Mat4::from_rotation_y(PI);
            a.shaft(shaft, floor, self.visit.sheet);
        }
        // Only moving parts are rebuilt each frame. Both meshes and
        // instances are rigid, like the cached room.
        for (to, from) in [
            (&mut b.opaque, a.pieces.opaque),
            (&mut b.alpha, a.pieces.alpha),
        ] {
            for (shape, mut parts) in from {
                for part in &mut parts {
                    part.motion[3] = -1.;
                }
                to.entry(shape).or_default().append(&mut parts);
            }
        }
        points.extend(a.lamps);
        Some((m, shoe))
    }
}

const LINING: Paint = Paint::new(0x8a2430, 0.65, 0.05, 0.07, 90.);
const AGATE: Paint = Paint::new(0x0e463e, 0.22, 0.32, 0.10, 91.);
const DIAL_Y: f32 = 1.68;
const WALL: f32 = 0.814;
impl Chart {
    // The crossing ribbons retain their length. Pins slide in the brass
    // uprights as each leaf folds back into the jamb.
    pub(super) fn grille(&mut self, m: Mat4, amount: f32) {
        let pitch = JAMB * 0.25;
        let step = pitch * (1. - FOLD * amount);
        let rise = (0.462 * 0.462 + pitch * pitch - step * step).sqrt();
        for side in [-1., 1.] {
            for j in 0..=4 {
                let x = side * (JAMB - j as f32 * step);
                if j == 4 && side > 0. && amount == 0. {
                    continue;
                }
                self.block(
                    m,
                    vec3(x, 1.362, -0.092),
                    vec3(if j == 4 { 0.047 } else { 0.021 }, 2.4, 0.034),
                    BRONZE,
                );
                if j == 4 {
                    continue;
                }
                let mid = x - 0.5 * side * step;
                for row in 0..4 {
                    let y = 0.609 + row as f32 * 0.462;
                    for k in [-1., 1.] {
                        let direction = vec2(k * step, rise) * 0.5;
                        let c = vec2(mid, y);
                        self.line(
                            m * Mat4::from_translation(Vec3::Z * (-0.134 + k * 0.009)),
                            c - direction,
                            c + direction,
                            0.023,
                            if k < 0. { BRONZE } else { self.brass },
                        );
                    }
                    let pin = mid - 0.5 * step;
                    self.roundel(m, vec3(pin, y - rise * 0.5, -0.118), 0.01, 0.074, BRONZE);
                    self.roundel(m, vec3(mid, y, -0.129), 0.019, 0.049, BRONZE);
                    self.gem(m, vec3(mid, y, -0.103), 0.011, 0.011, self.brass);
                    self.gem(
                        m,
                        vec3(pin, y - rise * 0.5, -0.068),
                        0.017,
                        0.017,
                        self.brass,
                    );
                }
            }
        }
    }

    pub(super) fn carriage(&mut self, car: Mat4) {
        let brass = self.brass;
        self.block(
            car,
            vec3(0., 4.05, 0.),
            vec3(2. * BACK, 3.1, 2. * BACK),
            OAK,
        );
        self.block(car, vec3(0., 2.519, 0.31), vec3(1.72, 0.056, 2.3), WOOD);
        self.block(car, vec3(0., 0.004, 0.34), vec3(1.72, 0.008, 2.345), OAK);
        self.block(car, vec3(0., 0.011, 0.28), vec3(1.44, 0.009, 1.94), BRONZE);
        self.block(car, vec3(0., 0.017, 0.28), vec3(1.415, 0.006, 1.91), LINING);
        for i in 0..3 {
            self.block(
                car,
                vec3(0., 0.011, 1.32 + i as f32 * 0.065),
                vec3(1.68, 0.01, 0.025),
                brass,
            );
        }
        self.disc(car, vec3(0., 2.46, 0.23), 0.473, 0.085, BRONZE);
        self.disc(car, vec3(0., 2.413, 0.23), 0.406, 0.044, brass);
        self.disc(car, vec3(0., 2.385, 0.23), 0.37, 0.051, OPAL);
        self.light(car, vec3(0., 2.23, 0.24), vec3(0.34, 0.16, 0.073), 2.15);
        for i in -1..=1 {
            let w = car * Mat4::from_rotation_y(i as f32 * FRAC_PI_2);
            let (len, offset) = if i == 0 {
                (1.685, 0.)
            } else {
                (2.24, i as f32 * -0.28)
            };
            let wall = w * Mat4::from_translation(vec3(offset, 0., -WALL));
            self.block(wall, vec3(0., 1.26, -0.03), vec3(len, 2.54, 0.06), OAK);
            for (h, width, depth, paint) in [
                (0.09, 0.16, 0.04, INK),
                (0.175, 0.018, 0.049, brass),
                (0.768, 0.093, 0.044, WOOD),
                (0.826, 0.021, 0.053, brass),
                (0.89, 0.061, 0.109, BRONZE),
                (0.91, 0.021, 0.115, brass),
                (2.222, 0.062, 0.043, WOOD),
                (2.263, 0.022, 0.048, brass),
                (2.428, 0.075, 0.07, BRONZE),
            ] {
                self.block(
                    wall,
                    vec3(0., h, depth * 0.5),
                    vec3(len, width, depth),
                    paint,
                );
            }
            let bays = if i == 0 { 3 } else { 4 };
            let step = len / bays as f32;
            for j in 0..bays {
                let x = (j as f32 + 0.5) * step - 0.5 * len;
                for (y, h, paint) in [
                    (0.453, 0.464, LINING),
                    (1.55, 1.16, if i == 0 { WOOD } else { LINING }),
                ] {
                    self.block(
                        wall,
                        vec3(x, y, 0.008),
                        vec3(step - 0.049, h, 0.019),
                        BRONZE,
                    );
                    self.block(
                        wall,
                        vec3(x, y, 0.019),
                        vec3(step - 0.082, h - 0.032, 0.012),
                        paint,
                    );
                }
                for y in [1.041, 2.058] {
                    if i != 0 || j != 1 {
                        self.roundel(wall, vec3(x, y, 0.028), 0.029, 0.012, BRONZE);
                        self.gem(wall, vec3(x, y, 0.036), 0.014, 0.026, brass);
                    }
                }
            }
        }
        let wall = car * Mat4::from_translation(Vec3::NEG_Z * WALL);
        for s in [-1., 1.] {
            let lamp = wall * Mat4::from_translation(vec3(s * 0.59, 1.552, 0.053));
            self.roundel(lamp, Vec3::ZERO, 0.092, 0.044, BRONZE);
            self.disc(
                lamp,
                vec3(0., 0., 0.07),
                0.058,
                0.397,
                Paint::new(0xffdd9f, 0.4, 0.08, 0.54, 92.),
            );
            for i in -2..=2 {
                let angle = i as f32 * 0.765;
                self.disc(
                    lamp,
                    vec3(0.059 * angle.sin(), 0., 0.07 + 0.059 * angle.cos()),
                    0.004,
                    0.4,
                    brass,
                );
            }
            for sign in [-1., 1.] {
                for (h, r, w, paint) in [
                    (0.203, 0.077, 0.017, brass),
                    (0.222, 0.067, 0.029, BRONZE),
                    (0.246, 0.055, 0.019, brass),
                ] {
                    self.disc(lamp, vec3(0., h * sign, 0.07), r, w, paint);
                }
                self.gem(lamp, vec3(0., 0.28 * sign, 0.07), 0.033, 0.045, brass);
            }
        }
        let drum = wall * Mat4::from_translation(vec3(0., DIAL_Y, 0.043));
        for (z, r, paint) in [
            (0., 0.394, BRONZE),
            (0.021, 0.365, brass),
            (0.035, 0.341, INK),
            (0.045, 0.306, AGATE),
        ] {
            self.roundel(drum, Vec3::Z * z, r, 0.021, paint);
        }
        for i in 0..=24 {
            let n = needle(i as f32 / 6.);
            let k = if i % 6 == 0 { 0.043 } else { 0.018 };
            self.line(
                drum * Mat4::from_translation(Vec3::Z * 0.061),
                n * (0.312 - k),
                n * 0.312,
                0.007,
                brass,
            );
        }
        // Read the two signed circuits from their pin. East first
        // reaches 211, west first reaches 511.
        for (sheet, sign) in [(1, 1.), (4, -1.)] {
            let etch = drum * Mat4::from_translation(vec3(-0.095 * sign, -0.128, 0.063));
            let pin = vec2(-sign, -1.) * 0.055;
            let mut prev = pin;
            for axis in [Vec2::X * sign, Vec2::Y, Vec2::NEG_X * sign, Vec2::NEG_Y] {
                let to = prev + axis * 0.11;
                self.line(etch, prev, to, 0.004, brass);
                for s in [-1., 1.] {
                    let tip = prev + axis * 0.068;
                    self.line(
                        etch,
                        tip - axis * 0.021 + axis.perp() * 0.012 * s,
                        tip,
                        0.005,
                        brass,
                    );
                }
                prev = to;
            }
            self.gem(etch, pin.extend(0.005), 0.01, 0.01, GOLD);
            self.figure(etch, sheet, 0.0056, IVORY);
        }
        self.roundel(wall, vec3(0., 1.125, 0.048), 0.166, 0.023, BRONZE);
        self.roundel(wall, vec3(0., 1.125, 0.061), 0.15, 0.018, brass);
        self.roundel(wall, vec3(0., 1.125, 0.076), 0.136, 0.018, AGATE);
        self.plaque(
            wall * Mat4::from_translation(vec3(0., 1.114, 0.089)),
            HOME,
            0.52,
        );
    }
    fn indicator(&mut self, car: Mat4, floor: f32, underway: bool) {
        let m = car * Mat4::from_translation(vec3(0., DIAL_Y, -WALL + 0.112));
        for i in 0..5 {
            let current = (floor - i as f32).abs() <= 0.50;
            let n = needle(i as f32);
            self.figure(
                m * Mat4::from_translation((n * 0.222).extend(0.)),
                i,
                0.0078,
                if current { GOLD } else { IVORY },
            );
            self.gem(
                m,
                (n * 0.324).extend(0.),
                0.013,
                0.013,
                if current { GOLD } else { self.brass },
            );
        }
        let n = needle(floor);
        self.line(
            m * Mat4::from_translation(Vec3::Z * 0.011),
            -n * 0.046,
            n * 0.168,
            0.011,
            self.brass,
        );
        self.roundel(m, Vec3::Z * 0.021, 0.032, 0.024, BRONZE);
        self.gem(m, Vec3::Z * 0.041, 0.024, 0.027, GOLD);
        self.gem(
            m,
            vec3(0., -0.464, -0.022),
            0.017,
            0.02,
            if underway { GOLD } else { CYAN },
        );
    }

    fn shaft(&mut self, shaft: Mat4, floor: f32, start: u8) {
        let brass = self.brass;
        for sheet in 0..=start {
            let y = (sheet as f32 - floor) * ROOF;
            if y > 2.7 || y + ROOF < 0. {
                continue;
            }
            let wall = shaft * Mat4::from_translation(Vec3::Y * y);
            self.block(
                wall,
                vec3(0., ROOF * 0.5, -0.061),
                vec3(3.04, ROOF + 0.007, 0.122),
                INK,
            );
            self.block(
                wall,
                vec3(0., 1.313, 0.005),
                vec3(1.57, 2.478, 0.017),
                AGATE,
            );
            for side in [-1., 1.] {
                self.block(
                    wall,
                    vec3(side * 0.784, ROOF * 0.5, 0.02),
                    vec3(0.069, ROOF, 0.041),
                    BRONZE,
                );
                self.block(
                    wall,
                    vec3(side * 0.762, ROOF * 0.5, 0.044),
                    vec3(0.019, ROOF, 0.015),
                    brass,
                );
                self.line(
                    wall * Mat4::from_translation(Vec3::Z * 0.027),
                    vec2(side * 0.731, 2.73),
                    vec2(-side * 0.731, 5.51),
                    0.091,
                    BRONZE,
                );
                for h in [0.2, 1.21, 2.37, 2.99, 4.16, 5.24] {
                    self.roundel(wall, vec3(side * 0.626, h, 0.031), 0.036, 0.039, brass);
                }
            }
            for h in [0.1, 0.68, 2.15, 2.56] {
                self.block(wall, vec3(0., h, 0.031), vec3(1.48, 0.029, 0.024), BRONZE);
            }
            self.plaque(
                wall * Mat4::from_translation(vec3(0.121, 1.827, 0.038)),
                Visit { sheet, ..HOME },
                1.95,
            );
            self.block(wall, vec3(0., 2.255, 0.049), vec3(0.48, 0.037, 0.04), OPAL);
            self.light(wall, vec3(0., 2.18, 0.18), vec3(0.4, 0.18, 0.067), 1.64);
        }
    }
}

fn needle(i: f32) -> Vec2 {
    Vec2::from_angle(FRAC_PI_2 + (2. - i) * 0.625)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        data::bearing,
        game::Game,
        playtest::{lift_circuit as circuit, walk_lift as walk},
    };

    fn camera(d: usize, z: f32, x: f32) -> Camera {
        Camera {
            p: DIRS[d] * z + DIRS[d].perp() * x,
            yaw: bearing(DIRS[d]),
            ..Camera::default()
        }
    }
    #[test]
    fn only_the_two_circuit_destinations_answer_the_bell() {
        for sheet in 0..5 {
            for x in 0..5 {
                for y in 0..5 {
                    let v = Visit { x, y, sheet };
                    for d in 0..4 {
                        let mut r = Ride::from(v);
                        let mut c = camera(d, 2.58, 0.);
                        c.yaw += PI;
                        assert!(r.press(c, 0.).is_some());
                        assert_eq!(r.phase, Phase::Shut);
                        assert!(r.press(camera(d, 3.9, 0.), 0.).is_some());
                        r.press(camera(d, 2.35, -1.12), 0.);
                        assert_eq!(r.active(), matches!(v.room(), 211 | 511).then_some(d));
                    }
                }
            }
        }
    }
    #[test]
    fn doors_never_close_on_crossings_and_the_other_three_stay_solid() {
        for (d, dir) in DIRS.into_iter().enumerate() {
            let c = camera(d, 2.1, 0.);
            let mut r = Ride::from(GOAL);
            assert!(r.press(c, 0.).is_none());
            for _ in 0..120 {
                r.tick(c.p)
            }
            assert_eq!(r.phase, Phase::Open);
            for n in DIRS {
                let q = r.advance(n * 2.1, -n * 6.);
                if n == dir {
                    assert!(q.dot(n) < 0. && q.dot(n) > -0.4)
                } else {
                    assert!((q.dot(n) - LIFT - BODY).abs() < 0.001)
                }
            }
            let n = dir;
            let threshold = r.advance(c.p, -n * 0.69);
            assert_eq!(r.in_lobby(threshold), None);
            assert!(r.press(Camera { p: threshold, ..c }, 0.).is_some());
            for _ in 0..600 {
                r.tick(threshold)
            }
            assert_eq!(r.phase, Phase::Open);
            assert!(r.advance(threshold, n).dot(n) > 2.);
            let near = r.advance(threshold, -n * 1.3);
            assert!(near.length() < 0.2);
            let side = r.advance(near, n.perp() * 8.);
            assert!(side.dot(n.perp()) > 0.26 && side.dot(n.perp()) < 0.4);
            assert!(r.press(Camera { p: near, ..c }, 0.).is_none());
            for _ in 0..225 {
                r.tick(near);
                assert!(r.advance(near, n * 6.).dot(n) < LIFT - 0.3);
                assert_eq!(r.in_lobby(near), None);
            }
            for _ in 0..200 {
                r.tick(near)
            }
            assert_eq!(r.phase, Phase::Open);
            assert_eq!(r.visit, HOME);
            let out = r.advance(near, n * 2.3);
            assert!(out.dot(n) > 2.);
            assert_eq!(r.in_lobby(out), Some(111));
            for _ in 0..180 {
                r.tick(n * 4.)
            }
            assert_eq!(r.phase, Phase::Shut);
        }
    }
    #[test]
    fn walk_both_circuits_ride_and_fire_111_only_after_stepping_out() {
        for dir in [-1., 1.] {
            let mut g = Game::new(613998).unwrap();
            g.start();
            g.rule("fifthLift()", 0).unwrap();
            let home = g.camera.p;
            let here = circuit(&mut g, dir);
            g.rule(
                "onRoom(111,'timeScale(.75)');onRoom(311,'timeScale(.25)')",
                0,
            )
            .unwrap();
            let e = g.excursion.as_mut().unwrap();
            assert_eq!(e.lobby(), Some(here));
            assert!(e.lift_hint().unwrap().contains("Q"));
            assert!(g.operate());
            for _ in 0..GATE {
                g.tick();
            }
            walk(&mut g, here, Vec2::NEG_Y * 0.22);
            g.jump();
            let mut peak = 0.0_f32;
            for _ in 0..60 {
                g.tick();
                let e = g.excursion.as_mut().unwrap();
                peak = peak.max(e.feet);
                assert!(e.feet + 1.78 <= HEADROOM + 0.0001);
                if e.feet > 0. {
                    assert!(e.press_lift().is_some())
                }
            }
            assert!(peak > 0.3);
            let e = g.excursion.as_mut().unwrap();
            assert_eq!(e.lobby(), None);
            assert!(e.lift_hint().unwrap().contains("Ride"));
            assert!(g.operate());
            let here = g.viewpoint().p;
            for t in 0..500 {
                if t == 133 {
                    g.rule("fifthLift({brass:0xe4bc78},false)", 0).unwrap();
                }
                g.tick();
                assert!(g.viewpoint().p.distance(here) < 0.001);
                assert_eq!(g.excursion.as_ref().unwrap().lobby(), None);
                assert_eq!(g.mood.time_scale, 1.);
            }
            let e = g.excursion.as_mut().unwrap();
            assert_eq!(e.lift().unwrap().room(), 111);
            assert!(e.press_lift().is_some());
            walk(&mut g, 111, Vec2::NEG_Y * 3.92);
            assert_eq!(g.excursion.as_ref().unwrap().lobby(), Some(111));
            assert_eq!(g.mood.time_scale, 0.75);
            assert!(g.return_inside());
            assert!(g.excursion.is_none());
            assert_eq!(g.camera.p, home);
        }
    }
    #[test]
    fn moving_gates_and_car_trim_stay_clear_of_the_passenger() {
        use glam::Vec3Swizzles;
        for phase in [
            Phase::Opening(54),
            Phase::Open,
            Phase::Boarding(24),
            Phase::Descending(68),
            Phase::Arrived(14),
            Phase::Arrived(86),
        ] {
            let r = Ride {
                visit: if matches!(phase, Phase::Arrived(_)) {
                    HOME
                } else {
                    GOAL
                },
                side: S,
                phase,
            };
            let aperture = r.aperture();
            let x = if aperture < 0. { PASSAGE } else { aperture };
            let front = if aperture < 0. { INSIDE } else { SILL };
            let mut batch = Batch::default();
            HyperHotel::default().draw(r, &mut batch, &mut vec![]);
            for (&shape, draws) in batch.opaque.iter().chain(&batch.alpha) {
                let mesh = crate::geometry::Mesh::make(shape, &batch);
                for part in draws {
                    assert_eq!(part.motion[3], -1.);
                    let center = part.transform.w_axis.truncate() - r.visit.origin();
                    if center.xz().abs().max_element() > 3. {
                        continue;
                    }
                    for vertex in &mesh.vertices {
                        let p = part.transform.transform_point3(vertex.position.into())
                            - r.visit.origin();
                        if !(0.026..HEADROOM).contains(&p.y) {
                            continue;
                        }
                        let closest = vec2(p.x.clamp(-x, x), p.z.clamp(REAR, front));
                        assert!(
                            p.xz().distance(closest) >= BODY - 0.0001,
                            "{phase:?} {shape:?} at {p:?} is too close to {closest:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn abandoning_an_empty_car_cannot_open_a_second_chart() {
        for (d, dir) in DIRS.into_iter().enumerate() {
            let c = camera(d, 2.8, 0.);
            let mut r = Ride::from(GOAL);
            r.press(c, 0.);
            let mut p = c.p;
            for _ in 0..90 {
                r.tick(p);
                p = r.advance(p, dir * 0.087);
            }
            assert_eq!(r.room(), GOAL.adjacent(d).room());
            assert_eq!(r.phase, Phase::Shut);
            let q = r.advance(p, dir * 7.);
            assert!((q.dot(dir) + SILL).abs() < 0.001);
        }
    }
}
