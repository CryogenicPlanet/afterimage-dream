//! The fifth lift. A finite five-sheet cover of a square hotel floor.
//! Cross an east-west hall to change x. On a north-south crossing, also
//! add the signed x coordinate to the sheet. All arithmetic is mod five.
//! The sheet change around a closed walk is its oriented area, ∮ x dy.
//! Every room and the four real rooms you can see from it occupy one chart.
mod iron;
mod ride;
pub use ride::Ride;

use crate::{
    geometry::{Batch, Paint, Shape, at},
    stage::{Camera, LightPoint},
};
use glam::{Mat4, Vec2, Vec3, vec2, vec3};
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    f32::consts::{FRAC_PI_2, PI},
    sync::LazyLock,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct HyperHotel {
    pub seed: u32,
    pub brass: u32,
}
impl Default for HyperHotel {
    fn default() -> Self {
        Self {
            seed: 0,
            brass: 0xe1ac67,
        }
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Visit {
    x: u8,
    y: u8,
    sheet: u8,
}
const HOME: Visit = Visit {
    x: 0,
    y: 0,
    sheet: 0,
};
const GOAL: Visit = Visit { sheet: 1, ..HOME };
const E: usize = 0;
const N: usize = 1;
const W: usize = 2;
const S: usize = 3;
const DIRS: [Vec2; 4] = [Vec2::X, Vec2::NEG_Y, Vec2::NEG_X, Vec2::Y];
// One repeat of the carpet and lighting layout in palais.wgsl.
const PITCH: f32 = 275941. / 16384.;
const HALF: f32 = PITCH / 2.;
const GALLERY: f32 = 4.8;
const HALL: f32 = 1.25;
const LIFT: f32 = 1.52;
// Behind the grille, the jamb overlaps the centre block. A complete
// opaque wall still spans the width of the hall at the back of the cab.
const JAMB: f32 = 0.84;
const BACK: f32 = 0.88;
const PIER: f32 = 1.38;
const BODY: f32 = 0.32;
pub const CEILING: f32 = 3.1;

impl HyperHotel {
    pub fn validate(self) -> Result<(), &'static str> {
        if self.brass > 0xffffff {
            return Err("Use a six-digit RGB tint for brass.");
        }
        Ok(())
    }
    pub fn spawn(self) -> (Visit, Vec2, f32) {
        (HOME, vec2(-0.71, 6.15), -0.223)
    }
}

impl Visit {
    pub fn in_lobby(self, p: Vec2) -> Option<u16> {
        (p.abs().max_element() <= GALLERY - BODY).then(|| self.room())
    }

    pub fn room(self) -> u16 {
        111 + self.sheet as u16 * 100 + self.x as u16 * 10 + self.y as u16
    }
    fn can_call(self) -> bool {
        matches!(self.room(), 211 | 511)
    }
    pub fn at_goal(self) -> bool {
        self == GOAL
    }
    fn adjacent(mut self, d: usize) -> Self {
        match d {
            E => self.x = (self.x + 1) % 5,
            W => self.x = (self.x + 4) % 5,
            N | S => {
                let sign = if d == N { 1 } else { 4 };
                self.y = (self.y + sign) % 5;
                self.sheet = (self.sheet + sign * self.x) % 5;
            }
            _ => unreachable!(),
        }
        self
    }

    // Each axis has at most two legal intervals, split by the lift.
    // An axis move remains on its starting side of that obstacle.
    pub fn advance(&mut self, mut p: Vec2, delta: Vec2) -> Vec2 {
        if !delta.is_finite() || delta.length_squared() > 64. * 64. {
            return p;
        }
        let n = (delta.length() / 0.06).ceil().max(1.) as usize;
        let step = delta / n as f32;
        for _ in 0..n {
            for axis in 0..2 {
                if step[axis] == 0. {
                    continue;
                }
                let other = p[1 - axis].abs();
                let bound = if other <= HALL - BODY {
                    f32::INFINITY
                } else if other <= GALLERY - BODY {
                    GALLERY - BODY
                } else {
                    HALL - BODY
                };
                let mut t = (p[axis] + step[axis]).clamp(-bound, bound);
                if other < LIFT + BODY {
                    let side = p[axis].signum();
                    t = side * (side * t).max(LIFT + BODY);
                }
                if t.abs() > HALF {
                    let d = match (axis, t > 0.) {
                        (0, true) => E,
                        (0, false) => W,
                        (_, true) => S,
                        (_, false) => N,
                    };
                    *self = self.adjacent(d);
                    t -= t.signum() * PITCH;
                }
                p[axis] = t;
            }
        }
        p
    }
    /// Shortest displacement for the stride, after crossing a chart edge.
    pub fn travel(old: Vec2, new: Vec2) -> f32 {
        let d = new - old;
        (d - (d / PITCH).round() * PITCH).length()
    }

    // The chart sits out of reach of the occupied district. Always use
    // the same centre for camera, lighting and carpet, even at the wrap.
    fn origin(self) -> Vec3 {
        let centered = |n: u8| if n > 2 { n as f32 - 5. } else { n as f32 };
        vec3(
            76. + centered(self.x) * PITCH,
            216.,
            76. - centered(self.y) * PITCH,
        )
    }
    pub fn world_camera(self, mut local: Camera) -> Camera {
        let c = self.origin();
        local.p += vec2(c.x, c.z);
        local.eye += c.y;
        local
    }

    // Warm pointers go to 211, blue pointers go home. A path back is
    // always visible, even if the player left the four-turn route.
    fn toward(self, goal: Visit) -> Option<usize> {
        static ROUTES: LazyLock<[[u8; 125]; 2]> =
            LazyLock::new(|| [distance_field(HOME), distance_field(GOAL)]);
        let values = &ROUTES[usize::from(goal == GOAL)];
        let order = if goal == GOAL {
            [E, N, W, S]
        } else {
            [N, E, S, W]
        };
        order
            .into_iter()
            .find(|&d| values[self.adjacent(d).index()] < values[self.index()])
    }
    fn index(self) -> usize {
        (self.x + 5 * self.y + 25 * self.sheet) as usize
    }
}

fn distance_field(start: Visit) -> [u8; 125] {
    let mut dist = [u8::MAX; 125];
    dist[start.index()] = 0;
    let mut queue = std::collections::VecDeque::from([start]);
    while let Some(h) = queue.pop_front() {
        for d in 0..4 {
            let to = h.adjacent(d);
            if dist[to.index()] == u8::MAX {
                dist[to.index()] = dist[h.index()] + 1;
                queue.push_back(to);
            }
        }
    }
    dist
}

const ROOF: f32 = 5.6;
const INK: Paint = Paint::new(0x23161a, 0.31, 0.21, 0.021, 91.);
const WOOD: Paint = Paint::new(0x7b4535, 0.3, 0.12, 0.044, 91.);
const OAK: Paint = Paint::new(0x542824, 0.27, 0.16, 0.026, 91.);
const BRONZE: Paint = Paint::new(0x935924, 0.24, 0.84, 0.028, 91.);
const PEARL: Paint = Paint::new(0xf5c791, 0.51, 0.09, 0.17, 91.);
const IVORY: Paint = Paint::new(0xffedb2, 0.46, 0.12, 0.41, 91.);
const OPAL: Paint = Paint::new(0xffd8a4, 0.31, 0.06, 0.97, 92.);
const CRYSTAL: Paint = Paint::new(0xeae5db, 0.14, 0.14, 0.08, 92.);
const GOLD: Paint = Paint::new(0xffab2c, 0.25, 0.28, 0.76, 91.);
const CYAN: Paint = Paint::new(0x49e6f3, 0.22, 0.26, 0.75, 91.);
const RUG: Paint = Paint::new(0x98122b, 0.87, 0.03, 0., 89.);

struct Chart {
    recipe: HyperHotel,
    visit: Visit,
    active: Option<usize>,
    pieces: Batch,
    gates: Vec<Mat4>,
    vaults: Vec<Mat4>,
    lamps: Vec<LightPoint>,
    brass: Paint,
}
thread_local! {
 static CHART:RefCell<Option<Chart>>=const{RefCell::new(None)};
}

impl HyperHotel {
    /// A ray that crosses a corridor midpoint cannot reach a second one.
    /// Any opposite ray meets the lift (PIER > HALL). For a right turn,
    /// the outside walls obscure it (HALF - GALLERY > 2 * HALL).
    /// With full-height solids this holds at every legal eye height.
    pub fn draw(&self, ride: impl Into<Ride>, b: &mut Batch, points: &mut Vec<LightPoint>) {
        let ride = ride.into();
        let v = ride.visit;
        CHART.with_borrow_mut(|cache| {
            if cache
                .as_ref()
                .is_none_or(|a| a.recipe != *self || a.visit != v || a.active != ride.active())
            {
                let mut a = Chart::new(*self, v, ride.active());
                a.gallery(v, v.origin(), None);
                for (d, u) in DIRS.iter().enumerate() {
                    a.gallery(
                        v.adjacent(d),
                        v.origin() + vec3(u.x, 0., u.y) * PITCH,
                        Some((d + 2) % 4),
                    );
                }
                // Recipe instances (including transparent chandelier drops)
                // share the unbent frame of the rest of the chart.
                for part in a
                    .pieces
                    .opaque
                    .values_mut()
                    .chain(a.pieces.alpha.values_mut())
                    .flatten()
                {
                    part.motion[3] = -1.;
                }
                *cache = Some(a);
            }
            let a = cache.as_ref().unwrap();
            for (to, from) in [
                (&mut b.opaque, &a.pieces.opaque),
                (&mut b.alpha, &a.pieces.alpha),
            ] {
                for (&shape, parts) in from {
                    to.entry(shape).or_default().extend_from_slice(parts);
                }
            }
            let active = ride.moving(*self, b, points);
            iron::place(b, &a.gates, &a.vaults, a.recipe.brass, active);
            points.extend_from_slice(&a.lamps);
        });
    }
}

impl Chart {
    fn new(recipe: HyperHotel, visit: Visit, active: Option<usize>) -> Self {
        Self {
            recipe,
            visit,
            active,
            pieces: Batch::default(),
            gates: Vec::new(),
            vaults: Vec::new(),
            lamps: Vec::new(),
            brass: Paint::new(recipe.brass, 0.21, 0.91, 0.05, 91.),
        }
    }
    fn block(&mut self, m: Mat4, p: Vec3, size: Vec3, paint: Paint) {
        self.part(m, Shape::Block, p, size, paint)
    }
    fn part(&mut self, m: Mat4, shape: Shape, p: Vec3, size: Vec3, paint: Paint) {
        self.pieces.put(
            shape,
            m * Mat4::from_translation(p) * Mat4::from_scale(size),
            paint,
        );
    }
    fn light(&mut self, m: Mat4, p: Vec3, shade: Vec3, diameter: f32) {
        let mut point = LightPoint::new(m.transform_point3(p), shade, diameter);
        point.pos[3] = 0.5;
        self.lamps.push(point)
    }
    fn disc(&mut self, m: Mat4, p: Vec3, r: f32, h: f32, mat: Paint) {
        self.part(m, Shape::Cylinder, p, vec3(r, h, r), mat);
    }
    fn gem(&mut self, m: Mat4, p: Vec3, w: f32, h: f32, mat: Paint) {
        self.part(m, Shape::Gem, p, vec3(w, h, w), mat);
    }
    fn roundel(&mut self, m: Mat4, p: Vec3, r: f32, h: f32, mat: Paint) {
        self.disc(
            m * Mat4::from_translation(p) * Mat4::from_rotation_x(FRAC_PI_2),
            Vec3::ZERO,
            r,
            h,
            mat,
        );
    }
    // Cut brass strips in the local XY plane.
    fn line(&mut self, m: Mat4, a: Vec2, b: Vec2, w: f32, finish: Paint) {
        let v = b - a;
        let basis = m
            * Mat4::from_translation(((a + b) * 0.5).extend(0.))
            * Mat4::from_rotation_z(v.y.atan2(v.x));
        self.block(
            basis,
            Vec3::ZERO,
            vec3(v.length() + 0.32 * w, w, 0.012),
            finish,
        );
    }
    // Raised enamel figures. The cover only uses 1–5.
    fn figure(&mut self, m: Mat4, n: u8, scale: f32, paint: Paint) {
        const GLYPH: [&[(f32, f32)]; 5] = [
            &[(-2., 3.5), (0., 5.), (0., -5.), (-2., -5.), (2., -5.)],
            &[
                (-3., 2.5),
                (-2.5, 4.),
                (-1., 5.),
                (1., 5.),
                (2.5, 4.),
                (3., 2.),
                (2.5, 1.),
                (-3., -5.),
                (3., -5.),
            ],
            &[
                (-3., 5.),
                (3., 5.),
                (-1., 0.5),
                (1., 0.5),
                (2.5, -0.5),
                (3., -2.),
                (2.5, -4.),
                (1., -5.),
                (-1., -5.),
                (-3., -4.),
            ],
            &[(1., -5.), (1., 5.), (-3., -1.5), (3., -1.5)],
            &[
                (3., 5.),
                (-2.5, 5.),
                (-2.5, 0.3),
                (-1., 1.),
                (1., 1.),
                (2.5, 0.),
                (3., -1.5),
                (2.5, -4.),
                (1., -5.),
                (-1., -5.),
                (-3., -4.),
            ],
        ];
        let pt = |(x, y): (f32, f32)| vec2(x, y) * scale;
        for seg in GLYPH[n as usize].windows(2) {
            self.line(m, pt(seg[0]), pt(seg[1]), 1.06 * scale, paint);
        }
    }
    fn gallery(&mut self, v: Visit, c: Vec3, entrance: Option<usize>) {
        let jewel = Paint::new(
            [0x168372, 0x9b2633, 0x31579c, 0x8c467e, 0xb67427][v.sheet as usize],
            0.16,
            0.44,
            0.085,
            92.,
        );
        let silk = Paint::new(
            [0x9a4a3a, 0x7c7352, 0x863735, 0x6f555d, 0x9c7057]
                [((self.recipe.seed % 5) as u8 + v.x + 2 * v.y) as usize % 5],
            0.76,
            0.06,
            0.04,
            90.,
        );
        let center = Mat4::from_translation(c);
        self.block(
            center,
            vec3(0., -0.08, 0.),
            vec3(GALLERY * 2., 0.16, GALLERY * 2.),
            RUG,
        );
        self.block(
            center,
            vec3(0., ROOF + 0.08, 0.),
            vec3(GALLERY * 2., 0.16, GALLERY * 2.),
            PEARL,
        );
        // At most one central face opens. The back and side walls of
        // its car still seal the three other bays against through views.
        let active = if entrance.is_none() {
            self.active
        } else {
            None
        };
        if let Some(d) = active {
            self.carriage(at(c, (1 + d) as f32 * FRAC_PI_2));
        } else {
            self.block(
                center,
                Vec3::Y * ROOF * 0.5,
                vec3(2. * BACK, ROOF, 2. * BACK),
                OAK,
            );
        }
        for d in 0..4 {
            let m = at(c, (1 + d) as f32 * FRAC_PI_2);
            let axis = (PIER + JAMB) * 0.5;
            self.block(
                m,
                vec3(axis, ROOF * 0.5, axis),
                vec3(PIER - JAMB, ROOF, PIER - JAMB),
                OAK,
            );
            self.block(
                m,
                vec3(GALLERY + 0.085, ROOF * 0.5, GALLERY + 0.085),
                vec3(0.18, ROOF, 0.18),
                OAK,
            );
            self.disc(
                m,
                vec3(GALLERY - 0.018, ROOF * 0.5, GALLERY - 0.018),
                0.097,
                ROOF,
                WOOD,
            );
            self.lift(
                m * Mat4::from_translation(Vec3::Z * LIFT),
                v,
                jewel,
                entrance.is_none_or(|e| e == d),
                active == Some(d),
            );
            self.entry(m, v, d, silk);
            if entrance.is_none_or(|e| (e + 2) % 4 != d) {
                self.hall(m, silk);
            }
            if entrance.is_none() || entrance == Some(d) || entrance == Some((d + 1) % 4) {
                self.chandelier(m * Mat4::from_translation(vec3(3.11, 3.140_5, 3.11)));
            }
        }
    }
    fn plaque(&mut self, m: Mat4, v: Visit, k: f32) {
        let m = m * Mat4::from_scale(Vec3::splat(k));
        for (r, z, p) in [
            (0.148, 0.0, BRONZE),
            (0.14, 0.009, self.brass),
            (0.124, 0.019, INK),
        ] {
            self.block(m, vec3(0., 0., z), vec3(0.36, 2. * r, 0.013), p);
            for side in [-1., 1.] {
                self.roundel(m, vec3(side * 0.18, 0., z - 0.0006), r, 0.013, p);
            }
        }
        for side in [-1., 1.] {
            self.gem(m, vec3(side * 0.243, 0., 0.026), 0.011, 0.011, self.brass);
        }
        for (i, n) in [v.sheet, v.x, v.y].into_iter().enumerate() {
            self.figure(
                m * Mat4::from_translation(vec3((i as f32 - 1.) * 0.124, 0., 0.031)),
                n,
                0.0146,
                if v.at_goal() { GOLD } else { IVORY },
            );
        }
    }
    fn lift(&mut self, m: Mat4, v: Visit, jewel: Paint, detail: bool, active: bool) {
        // Rails, stepped cornice and recesses sit inside the lift footprint.
        for s in [-1., 1.] {
            self.block(
                m,
                vec3(s * 1.16, 1.31, -0.123),
                vec3(0.64, 2.62, 0.054),
                OAK,
            );
        }
        for (y, w, h, z, p) in [
            (3.08, 2.91, 1.01, -0.14, INK),
            (4.57, 2.97, 2.03, -0.13, WOOD),
            (5.23, 3.02, 0.155, -0.051, BRONZE),
            (5.45, 3.04, 0.21, -0.034, INK),
            (3.79, 3.04, 0.19, -0.054, INK),
            (3.68, 3.02, 0.04, -0.036, self.brass),
            (3.89, 3., 0.045, -0.023, BRONZE),
            (0.1, 3.04, 0.20, -0.039, INK),
            (0.21, 3.02, 0.026, -0.026, self.brass),
        ] {
            if active && y < 0.3 {
                for side in [-1., 1.] {
                    self.block(
                        m,
                        vec3(side * (w + 2. * JAMB) * 0.25, y, z),
                        vec3(w * 0.5 - JAMB, h, 0.04),
                        p,
                    );
                }
            } else {
                self.block(m, vec3(0., y, z), vec3(w, h, 0.04), p);
            }
        }
        if !detail {
            return;
        }
        if !active {
            self.gates.push(m);
            self.screen(m);
            self.grille(m, 0.);
            self.plaque(m * Mat4::from_translation(vec3(0., 1.53, -0.042)), v, 1.);
        }
        self.canopy(m, active);
        let brass = self.brass;
        for s in [-1., 1.] {
            // Turned posts and collars either side of the fastened gate.
            let x = s * 1.379;
            for (y, r, h, p) in [
                (0.295, 0.127, 0.19, WOOD),
                (0.41, 0.13, 0.04, brass),
                (0.462, 0.107, 0.056, BRONZE),
                (1.703, 0.095, 2.44, INK),
                (2.946, 0.109, 0.046, brass),
                (3.03, 0.123, 0.124, BRONZE),
                (3.11, 0.127, 0.033, brass),
                (3.38, 0.113, 0.502, WOOD),
                (3.621, 0.13, 0.052, BRONZE),
            ] {
                self.disc(m, vec3(x, y, -0.133), r, h, p);
            }
            for i in -2..=2 {
                let a = i as f32 * 0.56;
                self.disc(
                    m,
                    vec3(x + a.sin() * 0.093, 1.704, -0.133 + a.cos() * 0.093),
                    0.009,
                    2.434,
                    BRONZE,
                );
            }
            self.block(
                m,
                vec3(s * 0.88, 1.394, -0.072),
                vec3(0.095, 2.35, 0.069),
                BRONZE,
            );
            self.block(
                m,
                vec3(s * 0.859, 1.394, -0.035),
                vec3(0.027, 2.35, 0.029),
                brass,
            );
            for (x, y, angle, w, h) in [
                (1.118, 2.669, -0.12, 0.041, 0.124),
                (1.026, 1.575, 0.17, 0.044, 0.131),
                (0.632, 2.994, 0.64, 0.027, 0.085),
            ] {
                let leaf = m
                    * Mat4::from_translation(vec3(s * x, y, -0.058))
                    * Mat4::from_rotation_z(angle * s);
                self.part(
                    leaf,
                    Shape::Gem,
                    Vec3::ZERO,
                    vec3(w * 1.26, h * 1.09, 0.028),
                    brass,
                );
                self.part(leaf, Shape::Gem, Vec3::Z * 0.014, vec3(w, h, 0.024), jewel);
            }
            for i in 0..3 {
                self.block(
                    m,
                    vec3(s * (0.4 + i as f32 * 0.31), 4.54, -0.081),
                    vec3(0.27, 1.02, 0.055),
                    OAK,
                );
            }
        }
        // Two brass call buttons set into a patinated escutcheon.
        let bell = m * Mat4::from_translation(vec3(1.133, 1.29, -0.049));
        self.block(bell, Vec3::ZERO, vec3(0.164, 0.27, 0.027), BRONZE);
        for s in [-1., 1.] {
            self.roundel(bell, vec3(0., 0.135 * s, 0.), 0.082, 0.023, BRONZE);
            self.roundel(bell, vec3(0., 0.078 * s, 0.016), 0.057, 0.017, INK);
            let button = if s < 0. && v.can_call() {
                if active { GOLD } else { CYAN }
            } else {
                brass
            };
            self.roundel(bell, vec3(0., 0.078 * s, 0.03), 0.036, 0.015, button);
        }
        // Index the five sheets on the transom. The needle and the
        // matching jewel above its bezel always refer to the actual floor.
        let dial = m * Mat4::from_translation(vec3(0., 2.829, -0.079));
        self.roundel(dial, -Vec3::Z * 0.027, 0.299, 0.056, BRONZE);
        self.roundel(dial, Vec3::ZERO, 0.273, 0.044, brass);
        self.roundel(dial, Vec3::Z * 0.017, 0.242, 0.031, INK);
        self.roundel(dial, Vec3::Z * 0.032, 0.207, 0.021, PEARL);
        self.roundel(dial, vec3(0., -0.107, 0.043), 0.035, 0.023, BRONZE);
        self.gem(dial, vec3(0., -0.107, 0.052), 0.024, 0.025, jewel);
        let direction = |i: f32| Vec2::from_angle(FRAC_PI_2 + (2. - i) * 0.625);
        for i in 0..5 {
            let n = direction(i as f32);
            self.figure(
                dial * Mat4::from_translation((n * 0.158).extend(0.047)),
                i,
                0.0059,
                INK,
            );
            self.gem(
                dial,
                (n * 0.232).extend(0.042),
                0.017,
                0.017,
                if i == v.sheet { jewel } else { brass },
            );
        }
        for i in 0..=20 {
            let n = direction(i as f32 * 0.2);
            self.line(
                dial * Mat4::from_translation(Vec3::Z * 0.047),
                n * 0.103,
                n * 0.119,
                0.005,
                BRONZE,
            );
        }
        let t = direction(v.sheet as f32);
        self.line(
            dial * Mat4::from_translation(Vec3::Z * 0.055),
            -t * 0.061,
            t * 0.123,
            0.018,
            OAK,
        );
        self.roundel(dial, Vec3::Z * 0.063, 0.036, 0.015, BRONZE);
        self.part(
            m,
            Shape::Gem,
            vec3(0., 3.294, -0.063),
            vec3(0.094, 0.175, 0.029),
            brass,
        );
        self.part(
            m,
            Shape::Gem,
            vec3(0., 3.294, -0.049),
            vec3(0.076, 0.155, 0.026),
            jewel,
        );
    }
    fn screen(&mut self, m: Mat4) {
        let brass = self.brass;
        let glass = Paint::new(0xf7b77c, 0.54, 0.08, 0.39, 90.);
        let garnet = Paint::new(0x923033, 0.62, 0.04, 0.084, 90.);
        self.block(m, vec3(0., 0.152, -0.348), vec3(1.68, 0.028, 0.596), WOOD);

        for i in -1..=1 {
            let x = i as f32 * 0.524;
            self.block(m, vec3(x, 1.65, -0.604), vec3(0.492, 1.526, 0.051), BRONZE);
            self.block(m, vec3(x, 1.65, -0.573), vec3(0.424, 1.429, 0.021), glass);
            self.block(m, vec3(x, 0.51, -0.611), vec3(0.484, 0.57, 0.04), garnet);
            for h in [0.989, 2.304] {
                self.block(m, vec3(x, h, -0.551), vec3(0.427, 0.013, 0.019), BRONZE);
            }
        }
        self.block(m, vec3(0., 0.862, -0.55), vec3(1.68, 0.066, 0.17), brass);
    }
    fn canopy(&mut self, m: Mat4, active: bool) {
        let brass = self.brass;
        let glass = Paint::new(0xf7b77c, 0.54, 0.08, 0.39, 90.);
        self.block(m, vec3(0., 2.566, -0.348), vec3(1.68, 0.064, 0.596), OAK);
        for side in [-1., 1.] {
            if !active {
                self.block(
                    m,
                    vec3(side * 0.819, 1.65, -0.392),
                    vec3(0.036, 1.48, 0.41),
                    glass,
                );
                self.block(
                    m,
                    vec3(side * 0.751, 0.865, -0.38),
                    vec3(0.096, 0.053, 0.53),
                    brass,
                );
            }
            self.disc(m, vec3(side * 0.502, 2.472, -0.422), 0.117, 0.145, BRONZE);
            self.gem(m, vec3(side * 0.502, 2.368, -0.422), 0.096, 0.112, OPAL);
        }
        self.light(m, vec3(0., 2.08, -0.225), vec3(0.235, 0.093, 0.042), 1.56);
        for (y, h, p) in [
            (2.212, 0.039, BRONZE),
            (2.51, 0.061, brass),
            (2.581, 0.067, BRONZE),
        ] {
            self.block(m, vec3(0., y, -0.068), vec3(1.81, h, 0.061), p);
        }
    }
    fn entry(&mut self, m: Mat4, v: Visit, d: usize, silk: Paint) {
        let inward = m * Mat4::from_translation(Vec3::Z * GALLERY) * Mat4::from_rotation_y(PI);
        let brass = self.brass;
        self.block(
            inward,
            vec3(0., (4.5 + ROOF) * 0.5, -0.182),
            vec3(HALL * 2., ROOF - 4.5, 0.2),
            silk,
        );
        for side in [-1., 1.] {
            let bay = inward * Mat4::from_translation(Vec3::X * (HALL + GALLERY) * 0.5 * side);
            let w = GALLERY - HALL;
            self.block(bay, vec3(0., ROOF * 0.5, -0.19), vec3(w, ROOF, 0.2), silk);
            self.block(bay, vec3(0., 0.535, -0.088), vec3(w, 1.07, 0.055), OAK);
            for i in -1..=1 {
                let x = i as f32 * 0.983;
                self.block(
                    bay,
                    vec3(x, 0.537, -0.062),
                    vec3(0.955, 0.746, 0.036),
                    BRONZE,
                );
                self.block(bay, vec3(x, 0.537, -0.046), vec3(0.927, 0.719, 0.022), WOOD);
                self.block(bay, vec3(x, 0.537, -0.031), vec3(0.822, 0.591, 0.019), OAK);
            }
            for (y, h, z, p) in [
                (0.088, 0.176, -0.041, INK),
                (0.173, 0.022, -0.022, BRONZE),
                (1.002, 0.12, -0.047, WOOD),
                (1.091, 0.038, -0.024, brass),
                (1.144, 0.071, -0.036, OAK),
                (4.49, 0.024, -0.05, brass),
                (4.55, 0.081, -0.054, WOOD),
                (4.67, 0.041, -0.037, BRONZE),
                (5.15, 0.064, -0.032, BRONZE),
                (5.246, 0.123, 0.017, OAK),
                (5.349, 0.054, 0.075, brass),
                (5.489, 0.225, 0.133, PEARL),
            ] {
                self.block(bay, vec3(0., y, z), vec3(w, h, 0.04), p);
            }
            let field = bay * Mat4::from_translation(vec3(0., 2.813, -0.076));
            for s in [-1., 1.] {
                self.block(
                    field,
                    vec3(s * 1.295, 0., 0.),
                    vec3(0.066, 2.758, 0.043),
                    BRONZE,
                );
                self.block(
                    field,
                    vec3(0., s * 1.351, 0.),
                    vec3(2.607, 0.057, 0.038),
                    BRONZE,
                );
                self.block(
                    field,
                    vec3(s * 1.20, 0., 0.),
                    vec3(0.016, 2.507, 0.028),
                    brass,
                );
                self.block(
                    field,
                    vec3(0., s * 1.251, 0.),
                    vec3(2.405, 0.017, 0.022),
                    brass,
                );
            }
            self.sconce(bay);
            self.block(
                inward,
                vec3((HALL + 0.05) * side, 3.84, -0.029),
                vec3(0.126, 1.48, 0.158),
                OAK,
            );
            let post = inward * Mat4::from_translation(vec3((HALL + 0.174) * side, 0., -0.026));
            for (y, h, r, p) in [
                (0.159, 2. * 0.159, 0.173, INK),
                (0.349, 0.068, 0.163, brass),
                (0.42, 0.082, 0.155, WOOD),
                (1.702, 2.52, 0.124, WOOD),
                (2.961, 0.122, 0.142, BRONZE),
                (3.062, 0.09, 0.17, brass),
                (3.176, 0.153, 0.17, OAK),
            ] {
                self.disc(post, Vec3::Y * y, r, h, p);
            }
        }
        for (y, w, h, z, p) in [
            (4.523, 3.18, 0.122, 0.018, OAK),
            (4.573, 3.241, 0.049, 0.044, brass),
            (4.674, 3.254, 0.093, 0.058, WOOD),
            (5.22, 2.5, 0.25, 0.031, OAK),
            (5.466, 2.5, 0.267, 0.163, PEARL),
        ] {
            self.block(inward, vec3(0., y, z), vec3(w, h, 0.047), p);
        }
        self.plaque(
            inward * Mat4::from_translation(vec3(0., 4.157, 0.062)),
            v.adjacent(d),
            1.34,
        );
        for dest in [GOAL, HOME] {
            if v.toward(dest) == Some(d) {
                self.guide(m, dest, v.toward(GOAL) == v.toward(HOME));
            }
        }
    }
    fn sconce(&mut self, m: Mat4) {
        let m = m * Mat4::from_translation(vec3(0., 2.097, -0.068));
        self.roundel(m, Vec3::ZERO, 0.151, 0.066, BRONZE);
        self.roundel(m, Vec3::Z * 0.037, 0.121, 0.023, INK);
        self.roundel(m, Vec3::Z * 0.057, 0.096, 0.056, self.brass);
        let stem = m * Mat4::from_translation(Vec3::Z * 0.132);
        self.gem(stem, Vec3::ZERO, 0.072, 0.087, BRONZE);
        self.disc(stem, -Vec3::Y * 0.094, 0.024, 0.168, self.brass);
        self.gem(stem, -Vec3::Y * 0.233, 0.034, 0.095, CRYSTAL);
        for side in [-1., 1.] {
            let branch = stem * Mat4::from_scale(vec3(side, 1., 1.));
            let pt = |t: f32| vec2(0.245 * t, 0.049 * t - 0.097 * (PI * t).sin());
            for i in 0..8 {
                self.line(
                    branch,
                    pt(i as f32 / 8.),
                    pt((i + 1) as f32 / 8.),
                    0.026,
                    self.brass,
                );
            }
            let base = stem * Mat4::from_translation(vec3(side * 0.245, 0.045, 0.));
            for (y, r, h, p) in [
                (0.005, 0.055, 0.038, BRONZE),
                (0.033, 0.029, 0.065, self.brass),
                (0.073, 0.073, 0.022, BRONZE),
                (0.091, 0.104, 0.018, self.brass),
                (0.109, 0.084, 0.024, BRONZE),
                (0.345, 0.058, 0.021, BRONZE),
            ] {
                self.disc(base, Vec3::Y * y, r, h, p);
            }
            self.part(
                base,
                Shape::Sphere,
                Vec3::Y * 0.217,
                vec3(0.103, 0.143, 0.103),
                OPAL,
            );
            self.gem(base, Vec3::Y * 0.354, 0.021, 0.03, self.brass);
            self.light(base, Vec3::Y * 0.207, vec3(0.79, 0.34, 0.143), 0.976);
            for j in -1..=1 {
                let x = j as f32 * 0.077;
                let y = if j == 0 { -0.075 } else { -0.006 };
                let depth = if j == 0 { 0.064 } else { 0.034 };
                self.disc(
                    base,
                    vec3(x, (0.088 + y) * 0.5, depth),
                    0.006,
                    0.088 - y,
                    BRONZE,
                );
                self.gem(base, vec3(x, y, depth), 0.017, 0.019, self.brass);
                self.gem(base, vec3(x, y - 0.061, depth), 0.022, 0.067, CRYSTAL);
            }
        }
    }
    fn hall(&mut self, m: Mat4, silk: Paint) {
        let len = HALF - GALLERY;
        let mid = 0.5 * (GALLERY + HALF);
        self.block(m, vec3(0., -0.08, mid), vec3(HALL * 2., 0.16, len), RUG);
        self.vaults
            .push(m * Mat4::from_translation(Vec3::Z * GALLERY));
        for side in [-1., 1.] {
            self.block(
                m,
                vec3(side * (HALL + 0.088), CEILING * 0.5, mid),
                vec3(0.176, CEILING, len),
                silk,
            );
            self.block(
                m,
                vec3(side * (HALL + 0.035), 0.535, mid),
                vec3(0.092, 1.07, len),
                OAK,
            );
            for (y, w, h, p) in [
                (0.075, 0.048, 0.15, INK),
                (0.17, 0.041, 0.04, BRONZE),
                (1.036, 0.049, 0.118, WOOD),
                (1.113, 0.052, 0.036, self.brass),
                (2.929, 0.056, 0.055, BRONZE),
                (3.034, 0.118, 0.13, WOOD),
            ] {
                self.block(m, vec3(side * (HALL + 0.014), y, mid), vec3(w, h, len), p);
            }
            for z in [GALLERY + 0.118, mid, HALF - 0.057] {
                self.block(
                    m,
                    vec3(side * (HALL + 0.016), 1.516, z),
                    vec3(0.066, 2.962, 0.098),
                    WOOD,
                );
                self.block(
                    m,
                    vec3(side * (HALL - 0.016), 2.025, z),
                    vec3(0.023, 1.724, 0.024),
                    BRONZE,
                );
            }
        }
        let cap = m * Mat4::from_translation(vec3(0., CEILING + iron::RISE, mid));
        self.disc(cap, -Vec3::Y * 0.026, 0.35, 0.052, WOOD);
        self.disc(cap, -Vec3::Y * 0.071, 0.288, 0.042, self.brass);
        self.part(
            cap,
            Shape::Sphere,
            -Vec3::Y * 0.087,
            vec3(0.249, 0.11, 0.249),
            OPAL,
        );
        self.gem(cap, -Vec3::Y * 0.196, 0.039, 0.049, BRONZE);
        self.light(cap, -Vec3::Y * 0.18, vec3(0.51, 0.23, 0.103), 1.374);
    }
    fn chandelier(&mut self, m: Mat4) {
        // Mount the common crystal asset by the top of its chain.
        let device = m * Mat4::from_scale(vec3(0.82, 1.08, 0.82));
        if let Some(asset) = self.pieces.asset("chandelier", 2, device) {
            for piece in asset.parts.iter().filter(|p| p.material == "prism") {
                for (i, v) in piece.vertices.iter().step_by(77).enumerate().take(192) {
                    let f = crate::geometry::hash(i + 7);
                    let color = vec3(0.62, 0.43, 0.289) * (0.47 + f * f * 1.57);
                    self.light(device, v.position.into(), color, 0.01 + 0.013 * f);
                    if i % 19 == 0 {
                        self.light(device, v.position.into(), color, -0.203);
                    }
                }
            }
        }
        self.light(m, vec3(0., 0.77, 0.), vec3(0.44, 0.201, 0.09), 2.514);
        self.disc(m, Vec3::Y * 2.392, 0.648, 0.121, WOOD);
        self.disc(m, Vec3::Y * 2.314, 0.503, 0.041, self.brass);
    }
    // A compass point on the carpet hands off to the matching enamel
    // finials. Two routes sharing a threshold each keep their own side.
    fn guide(&mut self, m: Mat4, dest: Visit, both: bool) {
        let (s, paint) = if dest == GOAL {
            (-1., GOLD)
        } else {
            (1., CYAN)
        };
        let x = if both { 0.408 * s } else { 0. };
        let floor = m * Mat4::from_translation(vec3(x, 0.006, 3.485));
        self.disc(floor, Vec3::ZERO, 0.376, 0.009, BRONZE);
        self.disc(floor, Vec3::Y * 0.002, 0.358, 0.009, OAK);
        let needle =
            floor * Mat4::from_translation(Vec3::Y * 0.011) * Mat4::from_rotation_x(FRAC_PI_2);
        self.pointer(needle, paint);
        for side in [-1., 1.] {
            if both && side != s {
                continue;
            }
            let jamb =
                m * Mat4::from_translation(vec3(side * (HALL + 0.17), 1.629, GALLERY - 0.131));
            for (y, r, h, p) in [
                (-0.242, 0.133, 0.026, BRONZE),
                (0.242, 0.133, 0.026, BRONZE),
                (-0.286, 0.137, 0.021, self.brass),
                (0.286, 0.137, 0.021, self.brass),
            ] {
                self.disc(jamb, vec3(0., y, 0.105), r, h, p);
            }
            let oval = jamb * Mat4::from_scale(vec3(1., 1.36, 1.));
            self.roundel(oval, Vec3::ZERO, 0.124, 0.041, BRONZE);
            self.roundel(oval, -Vec3::Z * 0.019, 0.11, 0.029, self.brass);
            self.roundel(oval, -Vec3::Z * 0.034, 0.102, 0.017, INK);
            self.pointer(
                oval * Mat4::from_translation(-Vec3::Z * 0.047)
                    * Mat4::from_scale(Vec3::splat(0.317)),
                paint,
            );
        }
    }
    fn pointer(&mut self, m: Mat4, paint: Paint) {
        for side in [-1., 1.] {
            let tip = vec2(0., 0.291);
            let barb = vec2(0.204 * side, 0.002);
            self.line(m, tip, barb, 0.054, paint);
            self.line(m, barb, vec2(0., 0.088), 0.032, paint);
            self.line(
                m,
                vec2(0., -0.117),
                vec2(0.113 * side, -0.246),
                0.032,
                paint,
            );
        }
        self.line(m, vec2(0., 0.241), vec2(0., -0.277), 0.039, paint);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn walking_a_square_returns_to_a_different_lobby() {
        let (mut here, _, _) = HyperHotel::default().spawn();
        for i in 1..=5 {
            for d in [E, N, W, S] {
                here = here.adjacent(d);
            }
            assert_eq!(here.room(), 111 + 100 * (i % 5));
            assert_eq!(here.at_goal(), i == 1);
        }
        assert_eq!(here, HOME);
    }
    #[test]
    fn cover_has_125_rooms_and_every_exit_is_reversible() {
        let mut seen = [false; 125];
        let mut stack = vec![HOME];
        while let Some(here) = stack.pop() {
            if std::mem::replace(&mut seen[here.index()], true) {
                continue;
            }
            for d in 0..4 {
                let there = here.adjacent(d);
                assert_eq!(there.adjacent((d + 2) % 4), here);
                stack.push(there);
            }
            assert_ne!(here.adjacent(E).adjacent(N), here.adjacent(N).adjacent(E));
        }
        assert!(seen.iter().all(|x| *x));
    }
    #[test]
    fn all_markers_reach_their_destination() {
        for x in 0..5 {
            for y in 0..5 {
                for sheet in 0..5 {
                    for dest in [HOME, GOAL] {
                        let mut p = Visit { x, y, sheet };
                        for _ in 0..10 {
                            if let Some(d) = p.toward(dest) {
                                p = p.adjacent(d);
                            } else {
                                break;
                            }
                        }
                        assert_eq!(p, dest);
                        assert_eq!(p.toward(dest), None);
                    }
                }
            }
        }
    }
    #[test]
    fn every_doorway_carries_motion_in_both_directions() {
        for x in 0..5 {
            for y in 0..5 {
                for sheet in 0..5 {
                    let start = Visit { x, y, sheet };
                    for (d, axis) in DIRS.into_iter().enumerate() {
                        for side in [-0.86, 0., 0.86] {
                            let mut h = start;
                            let p = axis * (HALF - 0.02) + axis.perp() * side;
                            let step = axis * 0.041 + axis.perp() * 0.01;
                            let q = h.advance(p, step);
                            assert_eq!(h, start.adjacent(d));
                            assert!((Visit::travel(p, q) - step.length()).abs() < 2e-6);
                            assert!(p.distance(h.advance(q, -step)) < 2e-6);
                            assert_eq!(h, start);
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn solid_corners_and_lift_stop_a_fast_walker() {
        for dir in DIRS {
            let mut h = HOME;
            let p = h.advance(dir * 3., -dir * 5.);
            assert!((p.dot(dir) - LIFT - BODY).abs() < 1e-5);
            let q = h.advance(dir * 3. + dir.perp() * 2., dir * 7.);
            assert!((q.dot(dir) - GALLERY + BODY).abs() < 1e-5);
            let p = h.advance(dir * (HALF - 0.1), dir.perp() * 20.);
            assert!((p.dot(dir.perp()) - HALL + BODY).abs() < 1e-5);
            assert_eq!(h, HOME);
        }
    }
    #[test]
    fn no_eye_ray_can_reach_a_second_crossing() {
        // Opposing crossings have to pass behind the gate. At the
        // jamb plane the core and the corner piers form one opaque wall.
        // Adjacent crossings connect by x+z >= HALF-HALL in the NE
        // quadrant. On x=GALLERY such a ray is already outside the corridor.
        let mut min_side = f32::MAX;
        for i in -25..=25 {
            for j in -25..=25 {
                let (a, b) = (i as f32 * HALL / 25., j as f32 * HALL / 25.);
                let z = HALF + (b - HALF) * (GALLERY - a) / (HALF - a);
                min_side = min_side.min(z);
                let cross = a + (b - a) * (HALF - JAMB) / (2. * HALF);
                assert!(cross.abs() <= BACK || (JAMB..=PIER).contains(&cross.abs()));
            }
        }
        assert!(min_side > HALL);
    }
    #[test]
    fn compass_inlays_and_lit_finials_agree_with_all_routes() {
        use glam::Vec3Swizzles;
        for x in 0..5 {
            for y in 0..5 {
                for sheet in 0..5 {
                    let v = Visit { x, y, sheet };
                    let mut batch = Batch::default();
                    HyperHotel::default().draw(v, &mut batch, &mut vec![]);
                    for (goal, tint) in [(HOME, CYAN), (GOAL, GOLD)] {
                        let mut inlay = false;
                        let mut finial = false;
                        for block in &batch.opaque[&Shape::Block] {
                            let p = block.transform.w_axis.truncate() - v.origin();
                            if block.tint != tint.0
                                || p.y > 2.
                                || p.xz().length() < 2.
                                || p.xz().length() > HALF
                            {
                                continue;
                            }
                            let d = v.toward(goal).expect("arrival has no onward marker");
                            assert!(p.xz().dot(DIRS[d]) > 3.);
                            if p.y < 0.04 {
                                inlay = true;
                            } else {
                                finial = true;
                            }
                        }
                        assert_eq!((inlay, finial), (v != goal, v != goal));
                    }
                }
            }
        }
    }
    #[test]
    fn unbent_chart_keeps_the_chandelier_glass_attached() {
        let mut batch = Batch::default();
        HyperHotel::default().draw(HOME, &mut batch, &mut vec![]);
        assert!(
            batch
                .alpha
                .keys()
                .any(|k| matches!(k, Shape::Recipe("chandelier", _, _, true)))
        );
        for draws in batch.opaque.values().chain(batch.alpha.values()) {
            assert!(draws.iter().all(|i| i.motion[3] == -1.));
        }
    }
    #[test]
    fn the_playable_camera_stays_clear_of_the_rendered_trim() {
        use glam::Vec3Swizzles;
        let mut batch = Batch::default();
        HyperHotel::default().draw(HOME, &mut batch, &mut vec![]);
        for (&shape, draws) in batch.opaque.iter().chain(&batch.alpha) {
            let mesh = crate::geometry::Mesh::make(shape, &batch);
            for part in draws {
                if (part.transform.w_axis.truncate() - HOME.origin())
                    .xz()
                    .abs()
                    .max_element()
                    > HALF
                {
                    continue;
                }
                for v in &mesh.vertices {
                    let p = part.transform.transform_point3(v.position.into()) - HOME.origin();
                    if !(1.5..CEILING - 0.035).contains(&p.y) {
                        continue;
                    }
                    let side = p.xz().abs().min_element();
                    let along = p.xz().abs().max_element();
                    // Eye margin includes the near plane at oblique angles.
                    let reach = BODY - 0.105;
                    let path =
                        along > LIFT + reach && (along < GALLERY - reach || side < HALL - reach);
                    assert!(!path, "{shape:?} at {p:?} crosses the camera path");
                }
            }
        }
    }
}
