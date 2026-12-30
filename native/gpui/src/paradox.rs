//! Four flights on an unwrapped staircase. Travel is measured in flights;
//! each visible part is drawn on the turn of the spiral closest to the eye.
//! Only the far side ever changes turn, behind the solid central shaft.
use crate::{
    geometry::{Batch, Paint, Shape, at, hash, transform},
    stage::LightPoint,
};
use glam::{Mat4, Quat, Vec2, Vec3, vec2, vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::{FRAC_PI_2, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Staircase {
    pub center: [f32; 2],
    pub base_y: f32,
    /// Metres between landing centres, including the two half landings.
    pub side: f32,
    pub width: f32,
    pub steps: u32,
    pub rise: f32,
    pub stone: u32,
    pub brass: u32,
    /// In degrees, like scenery placement. The camera uses radians.
    pub yaw: f32,
}

impl Default for Staircase {
    fn default() -> Self {
        Self {
            center: [0., -48.],
            base_y: 64.,
            side: 10.,
            width: 2.4,
            steps: 18,
            rise: 0.16,
            stone: 0xe5d9c7,
            brass: 0xe3ae63,
            yaw: 0.,
        }
    }
}

const RADIUS: f32 = 0.23;
const INSET: f32 = 0.08;
const POST: f32 = 0.08;
const BORDER: f32 = 0.177;
const PILE: f32 = 0.009;
const RUNNER: u32 = 0xc51821;

fn nearest(d: f32) -> f32 {
    d - 4. * (d * 0.25).round()
}

impl Staircase {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !self.center.iter().all(|x| x.abs() <= 112.)
            || !(-48. ..=112.).contains(&self.base_y)
            || !(-720. ..=720.).contains(&self.yaw)
        {
            return Err("Use x,z within ±112 m, base_y between -48 and 112 m, yaw within ±720°.");
        }
        if !(8. ..=20.).contains(&self.side)
            || !(1.6..=3.2).contains(&self.width)
            || !(8..=64).contains(&self.steps)
            || !(0.08..=0.22).contains(&self.rise)
            || self.side - self.width < self.steps as f32 * 0.24
        {
            return Err(
                "Use side 8–20 m, width 1.6–3.2 m, 8–64 steps per flight, rise 0.08–0.22 m, and at least 0.24 m per tread.",
            );
        }
        if self.stone > 0xffffff || self.brass > 0xffffff {
            return Err("Use six-digit RGB tints for stone and brass.");
        }
        Ok(())
    }

    fn inner(&self) -> f32 {
        (self.side - self.width) * 0.5
    }

    fn local(&self, p: Vec2) -> Vec2 {
        Vec2::from_angle(self.yaw.to_radians()).rotate(p - Vec2::from_array(self.center))
    }

    pub fn spawn(&self) -> (Vec2, f32) {
        let yaw = self.yaw.to_radians();
        let corner = vec2(-0.5, 0.5) * self.side;
        (
            Vec2::from_array(self.center) + Vec2::from_angle(-yaw).rotate(corner),
            yaw,
        )
    }

    pub fn contains(&self, p: Vec2) -> bool {
        let q = self.local(p).abs();
        let clearance = RADIUS + POST;
        // Distance to the inner square, including its rounded offset at
        // each newel. An axis-by-axis inset would close off diagonal paths.
        let away = (q - Vec2::splat(self.inner() + INSET)).max(Vec2::ZERO);
        q.max_element() <= (self.side + self.width) * 0.5 - INSET - clearance
            && away.length_squared() >= clearance * clearance
    }

    fn height(&self) -> f32 {
        self.steps as f32 * self.rise
    }

    pub fn lap_rise(&self) -> f32 {
        4. * self.height()
    }

    // Project onto the run, clamped across the entire square landing.
    // Ascending goes north, east, south, west. Both choices on a diagonal
    // agree, including the wrap from the fourth flight back to the first.
    fn phase(&self, p: Vec2) -> f32 {
        let q = self.local(p);
        let (leg, run) = if q.x.abs() > q.y.abs() {
            if q.x < 0. { (0., -q.y) } else { (2., q.y) }
        } else if q.y < 0. {
            (1., q.x)
        } else {
            (3., -q.x)
        };
        leg + (0.5 + run / (self.side - self.width)).clamp(0., 1.)
    }

    /// Physical climb for a local movement. Tread centres are exact and
    /// the eye follows their slope continuously through the risers.
    pub fn delta_rise(&self, from: Vec2, to: Vec2) -> f32 {
        nearest(self.phase(to) - self.phase(from)) * self.height()
    }

    /// Display datum. Ease out one flight's height over each run so the
    /// scenery returns exactly, without a teleport at the last landing.
    pub fn floor(&self, p: Vec2) -> f32 {
        let t = self.phase(p).fract();
        self.base_y + (t - t * t * (3. - 2. * t)) * self.height()
    }

    fn wall_height(&self) -> f32 {
        // Keep the opposite turn screened even in the air above a landing.
        (2.5 * self.height() + 4.).max(26.)
    }

    fn shaft(&self) -> f32 {
        // Screen the opposite turn, including trim and recessed galleries.
        // Tested at both edges of the run and where the two bounds meet.
        self.inner().max(self.width) * 0.5 + 0.28
    }
}

const ONYX: Paint = Paint::new(0x190d14, 0.43, 0.15, 0.001, 5.);
const IRON: Paint = Paint::new(0x361f1c, 0.29, 0.63, 0.02, 0.);
const OPAL: Paint = Paint::new(0xffe7cb, 0.22, 0.05, 2.65, 4.);
const JEWELS: [u32; 4] = [0xb52d44, 0x10a99b, 0xd58a36, 0x646bc7];

fn block(b: &mut Batch, m: Mat4, p: Vec3, size: Vec3, paint: Paint) {
    b.put(Shape::Block, m * transform(p, size, Quat::IDENTITY), paint);
}

// Only the height of a complete landing or flight changes as the eye
// advances. Keep the fitted woodwork, lamps and carpet in the same chart.
#[derive(Default)]
struct Section {
    pieces: Batch,
    lights: Vec<LightPoint>,
}

impl Section {
    fn show(&self, dy: f32, b: &mut Batch, points: &mut Vec<LightPoint>) {
        for (dest, source) in [
            (&mut b.opaque, &self.pieces.opaque),
            (&mut b.alpha, &self.pieces.alpha),
        ] {
            for (&shape, pieces) in source {
                let instances = dest.entry(shape).or_default();
                let first = instances.len();
                instances.extend_from_slice(pieces);
                for piece in &mut instances[first..] {
                    piece.transform.w_axis.y += dy;
                    // Keep the cut glass attached when the city outside folds.
                    piece.motion[3] = -1.;
                }
            }
        }
        let room = 65_536usize.saturating_sub(points.len());
        points.extend(self.lights.iter().take(room).copied().map(|mut lamp| {
            lamp.pos[1] += dy;
            lamp
        }));
    }
}

struct Gallery {
    recipe: Staircase,
    shell: Section,
    stairs: [Section; 8],
}

thread_local! {
    static LAST: std::cell::RefCell<Option<Gallery>> = const {std::cell::RefCell::new(None)};
}

impl Staircase {
    fn marble(&self) -> Paint {
        let mut stone = Paint::new(self.stone, 0.27, 0.31, 0.018, 1.);
        for channel in &mut stone.0[..3] {
            *channel *= 0.31;
        }
        stone
    }

    fn gilt(&self) -> Paint {
        Paint::new(self.brass, 0.24, 0.81, 0.043, 0.)
    }

    pub fn draw(&self, observer: Vec2, b: &mut Batch, points: &mut Vec<LightPoint>) {
        LAST.with_borrow_mut(|slot| {
            if slot.as_ref().is_none_or(|g| g.recipe != *self) {
                *slot = Some(self.build());
            }
            let gallery = slot.as_ref().unwrap();
            gallery.shell.show(0., b, points);
            let eye = self.phase(observer);
            let offset = self.floor(observer) - self.base_y;
            for (index, section) in gallery.stairs.iter().enumerate() {
                // The landing and flight choose their turns independently.
                // Their origins agree wherever the joint can be seen.
                let y = offset + self.height() * nearest(index as f32 * 0.5 - eye);
                section.show(y, b, points);
            }
        });
    }

    fn build(&self) -> Gallery {
        let d = self.side * 0.5;
        let h = self.height();
        let center = vec3(self.center[0], self.base_y, self.center[1]);
        let base = at(center, self.yaw.to_radians());
        let shaft = self.shaft();
        let tall = self.wall_height();
        let outer = d + self.width * 0.5;
        let mut shell = Section::default();
        block(
            &mut shell.pieces,
            base,
            Vec3::ZERO,
            vec3(2. * shaft, 2. * tall, 2. * shaft),
            ONYX,
        );
        let stairs = std::array::from_fn(|index| {
            let i = index / 2;
            let side = base * Mat4::from_rotation_y(-FRAC_PI_2 * i as f32);
            let gem = Paint::new(JEWELS[i], 0.2, 0.28, 0.37, 0.);
            let mut section = Section::default();
            let b = &mut section.pieces;
            let points = &mut section.lights;
            if index % 2 == 0 {
                let landing = side * Mat4::from_translation(vec3(-d, 0., d));
                self.landing(b, points, landing, gem);
                for turn in [0., FRAC_PI_2] {
                    let m = landing
                        * Mat4::from_rotation_y(turn)
                        * at(-Vec3::X * self.width * 0.5, FRAC_PI_2);
                    self.gallery(b, points, m, self.width, 0., tall);
                }
            } else {
                let wall = side * at(-Vec3::X * outer, FRAC_PI_2);
                block(
                    &mut shell.pieces,
                    wall,
                    -Vec3::Z * 1.3,
                    vec3(2. * outer + 2.6, 2. * tall, 0.2),
                    ONYX,
                );
                self.gallery(b, points, wall, 2. * self.inner(), h, tall);
                self.flight(b, side * Mat4::from_translation(vec3(-d, -h * 0.5, 0.)));
                let face = side * at(-Vec3::X * shaft, -FRAC_PI_2);
                self.piers(&mut shell.pieces, face, tall);
                self.dial(b, face * Mat4::from_translation(Vec3::Y * 1.74), gem, i);
            }
            section
        });
        Gallery {
            recipe: *self,
            shell,
            stairs,
        }
    }

    fn flight(&self, b: &mut Batch, m: Mat4) {
        let span = self.inner() * 2.;
        let depth = span / self.steps as f32;
        let h = self.height();
        let w = self.width;
        // Shear the stringers along the run so that the trim terminates
        // precisely at the square landings, even at the maximum grade.
        let mut slope = Mat4::from_translation(Vec3::Y * (h * 0.5));
        slope.z_axis.y = -h / span;
        for s in [-1., 1.] {
            let x = s * (w * 0.5 - 0.057);
            block(
                b,
                m * slope,
                vec3(x, -0.297, 0.),
                vec3(0.129, 0.302, span),
                IRON,
            );
            block(
                b,
                m * slope,
                vec3(x, -0.36, 0.),
                vec3(0.144, 0.026, span),
                self.gilt(),
            );
            let z = s * (self.shaft() - 0.23);
            let y = h * (0.5 - z / span) - 0.464;
            let reach = self.inner() - self.shaft() + 0.08;
            let root = vec3(w * 0.5 - 0.08, y, z);
            block(
                b,
                m,
                root + Vec3::X * (reach * 0.5),
                vec3(reach, 0.13, 0.20),
                IRON,
            );
            let strut = m.transform_point3(root + vec3(reach, -reach * 0.61, 0.));
            b.rod(m.transform_point3(root), strut, 0.058, self.gilt());
        }
        // Half a tread at either end puts every riser halfway between the
        // two support samples. No extra step into or out of a landing.
        for i in 0..=self.steps {
            let lo = (i as f32 - 0.5).max(0.) * depth;
            let hi = ((i as f32 + 0.5) * depth).min(span);
            let y = self.rise * i as f32;
            let z = self.inner() - lo;
            let slab = vec3(0., y - 0.18, z - (hi - lo) * 0.5);
            block(b, m, slab, vec3(w, 0.36, hi - lo), self.marble());
            // The exposed riser and tread are one piece of fabric. Its
            // origin includes all folds before this one, in half-widths.
            let half = w * 0.5 - BORDER;
            let rise = if i > 0 { self.rise } else { 0. };
            let start = lo + y - rise;
            let rug = Paint::new(RUNNER, rise / half, (hi - lo) / half, start / half, 76.);
            let thick = rise.max(PILE);
            let front = if i > 0 { 0.006 } else { 0. };
            let back = if i < self.steps { 0.006 } else { 0. };
            block(
                b,
                m,
                vec3(0., y + PILE - 0.5 * thick, slab.z + (front + back) * 0.5),
                vec3(half * 2., thick, hi - lo + front - back),
                rug,
            );
            if i > 0 {
                block(
                    b,
                    m,
                    vec3(0., y - self.rise + PILE + 0.006, z + 0.015),
                    vec3(w - 0.21, 0.013, 0.016),
                    self.gilt(),
                );
            }
        }
        for sign in [-1., 1.] {
            let x = sign * (w * 0.5 - INSET);
            let end = self.inner() + if sign > 0. { INSET } else { 0. };
            self.railing(b, m * Mat4::from_translation(vec3(x, 0., end)), end * 2., h);
        }
    }

    fn landing(&self, b: &mut Batch, points: &mut Vec<LightPoint>, m: Mat4, gem: Paint) {
        let w = self.width;
        let a = w * 0.5 - INSET;
        block(b, m, -Vec3::Y * 0.18, vec3(w, 0.36, w), self.marble());
        block(b, m, -Vec3::Y * 0.398, vec3(w, 0.103, w), IRON);
        block(
            b,
            m,
            -Vec3::Y * 0.36,
            vec3(w + 0.024, 0.026, w + 0.024),
            self.gilt(),
        );
        let half = w * 0.5 - BORDER;
        let rug = Paint::new(RUNNER, 0., 0., 0., 76.);
        block(
            b,
            m,
            Vec3::Y * (PILE * 0.5),
            vec3(half * 2., PILE, half * 2.),
            rug,
        );
        for turn in [0., -FRAC_PI_2] {
            let m = m * Mat4::from_rotation_y(turn);
            let rug = Paint::new(RUNNER, 0., BORDER / half, 0., 76.);
            block(
                b,
                m,
                vec3(0., PILE * 0.5, -half - BORDER * 0.5),
                vec3(half * 2., PILE, BORDER),
                rug,
            );
        }
        let corner = m * Mat4::from_translation(vec3(-a, 0., a));
        for turn in [0., -FRAC_PI_2] {
            self.railing(b, corner * Mat4::from_rotation_y(turn), w - INSET, 0.);
        }
        self.pendant(b, points, m);
        self.lantern(b, points, corner.w_axis.truncate(), 2.04, gem);
        self.lantern(b, points, m.transform_point3(vec3(a, 0., -a)), 1.46, gem);

        // Four different gemstones identify the landings. The garnet is
        // the starting mark and returns unchanged after every ascent.
        let m = m * Mat4::from_translation(Vec3::Y * PILE);
        let p = m.w_axis.truncate();
        let r = w * 0.212;
        for (height, scale, paint) in [
            (0., 1., self.gilt()),
            (0.002, 0.94, ONYX),
            (0.006, 0.43, self.gilt()),
            (0.008, 0.38, gem),
        ] {
            b.disc(p + Vec3::Y * height, r * scale, 0.004, paint);
        }
        for j in 0..16 {
            let ray = m * Mat4::from_rotation_y(TAU * j as f32 / 16.);
            let len = if j % 4 == 0 {
                0.45
            } else if j % 2 == 0 {
                0.32
            } else {
                0.16
            };
            block(
                b,
                ray,
                vec3(0., 0.005, r * (0.87 - len * 0.5)),
                vec3(0.025, 0.003, len * r),
                self.gilt(),
            );
        }
    }

    /// Local -Z is uphill. The horizontal runs use the same brackets as
    /// the raked ones, with their shared ends buried in the corner posts.
    fn railing(&self, b: &mut Batch, m: Mat4, span: f32, rise: f32) {
        let at = |t: f32, y: f32| m.transform_point3(vec3(0., y + rise * t, -span * t));
        for (y, r, paint) in [
            (0.22, 0.021, IRON),
            (0.82, 0.015, self.gilt()),
            (0.91, 0.045, IRON),
            (0.955, 0.03, self.gilt()),
        ] {
            b.rod(at(0., y), at(1., y), r, paint);
        }
        let bays = (span / 0.78).ceil() as u32;
        for j in 0..=bays {
            let t = j as f32 / bays as f32;
            // The landing supplies both end posts for each flight. Seat
            // the other posts on their actual treads, including the longer
            // inside handrail which extends to the lamp at each corner.
            if j > 0 && (j < bays || rise == 0.) {
                let along = (t - 0.5) * span + self.inner();
                let step = (along / (2. * self.inner()) * self.steps as f32).round();
                let foot = if rise == 0. { 0. } else { step * self.rise };
                let head = 0.93 + rise * t;
                let post = vec3(0., foot, -span * t);
                block(
                    b,
                    m,
                    post + Vec3::Y * ((head - foot) * 0.5),
                    vec3(0.033, head - foot, 0.033),
                    IRON,
                );
                block(
                    b,
                    m,
                    post + Vec3::Y * 0.024,
                    vec3(0.072, 0.048, 0.072),
                    self.gilt(),
                );
                b.oval(at(t, 0.52), vec3(0.037, 0.062, 0.037), self.gilt());
                for y in [0.24, 0.81] {
                    block(
                        b,
                        m,
                        vec3(0., rise * t + y, -span * t),
                        vec3(0.057, 0.051, 0.057),
                        self.gilt(),
                    );
                }
            }
            if j == bays {
                break;
            }
            let mid = (j as f32 + 0.5) / bays as f32;
            let next = (j + 1) as f32 / bays as f32;
            for y in [0.22, 0.82] {
                let apex = at(mid, y);
                for end in [at(t, 0.52), at(next, 0.52)] {
                    let v = end - apex;
                    b.put(
                        Shape::Block,
                        transform(
                            (apex + end) * 0.5,
                            vec3(0.018, v.length(), 0.018),
                            Quat::from_rotation_arc(Vec3::Y, v.normalize()),
                        ),
                        self.gilt(),
                    );
                }
            }
        }
    }

    fn lantern(&self, b: &mut Batch, points: &mut Vec<LightPoint>, p: Vec3, h: f32, gem: Paint) {
        let gilt = self.gilt();
        let foot = h - 0.139;
        b.disc(p + Vec3::Y * (foot * 0.5), 0.042, foot, IRON);
        for (y, r, length, paint) in [
            (0.13, POST, 0.26, IRON),
            (0.27, 0.074, 0.044, gilt),
            (0.86, 0.064, 0.21, gem),
            (0.97, 0.072, 0.04, gilt),
            (h - 0.165, 0.052, 0.065, gilt),
        ] {
            b.disc(p + Vec3::Y * y, r, length, paint);
        }
        self.diffuser(b, points, p + Vec3::Y * h, 1., gem);
    }

    // Even the widest lip fits the existing eight-centimetre newel.
    // The wall brackets hold a larger version of the very same light.
    fn diffuser(
        &self,
        b: &mut Batch,
        points: &mut Vec<LightPoint>,
        p: Vec3,
        scale: f32,
        gem: Paint,
    ) {
        let gilt = Paint::new(self.brass, 0.21, 0.81, 0.14, 0.);
        let glass = Paint::new(0xffd895, 0.38, 0., 0.8, 78.);
        for (y, r, length, paint) in [
            (-0.14, 0.057, 0.027, IRON),
            (-0.122, 0.069, 0.013, gilt),
            (-0.106, POST, 0.019, IRON),
            (-0.094, 0.077, 0.008, gilt),
            (0., 0.062, 0.183, glass),
            (0.097, POST, 0.014, gilt),
            (0.112, 0.074, 0.017, IRON),
            (0.126, 0.064, 0.014, gilt),
            (0.137, 0.048, 0.013, IRON),
            (0.147, 0.042, 0.01, gilt),
            (0.171, 0.027, 0.011, gilt),
        ] {
            b.disc(p + Vec3::Y * (y * scale), r * scale, length * scale, paint);
        }
        for i in 0..6 {
            let frame = at(p, TAU * i as f32 / 6.);
            block(
                b,
                frame,
                Vec3::Z * (0.067 * scale),
                vec3(0.004, 0.191, 0.007) * scale,
                gilt,
            );
        }
        for (offset, r, h, paint) in [(0.181, 0.038, 0.052, gilt), (0.158, 0.036, 0.018, gem)] {
            b.put(
                Shape::Sphere,
                transform(
                    p + Vec3::Y * (offset * scale),
                    vec3(r, h, r) * scale,
                    Quat::IDENTITY,
                ),
                paint,
            );
        }
        points.push(LightPoint::new(p, vec3(0.26, 0.105, 0.041), 0.54 * scale));
        points.push(LightPoint::new(p, vec3(0.096, 0.024, 0.008), 1.31 * scale));
    }

    // Each run carries its own stacked theatre boxes, outside the rail.
    // A local bay has +X uphill and +Z facing into the stairwell.
    fn gallery(
        &self,
        b: &mut Batch,
        points: &mut Vec<LightPoint>,
        m: Mat4,
        span: f32,
        rise: f32,
        tall: f32,
    ) {
        let bays = (span / 2.72).round().max(1.) as usize;
        let w = span / bays as f32;
        let gilt = self.gilt();
        for i in 0..bays {
            let t = (i as f32 + 0.5) / bays as f32 - 0.5;
            let bay = m * Mat4::from_translation(vec3(span * t, rise * t, 0.));
            let color = if rise == 0. {
                0xff3721
            } else if i % 2 == 0 {
                0xbb1b24
            } else {
                0x7c2026
            };
            for tier in -2i32..=2 {
                let g = bay * Mat4::from_translation(Vec3::Y * (tier as f32 * 3.84));
                let glow = match tier.abs() {
                    0 => 1.,
                    1 => 0.27,
                    _ => 0.072,
                };
                block(
                    b,
                    g,
                    vec3(0., 1.71, -1.055),
                    vec3(w - 0.04, 3.82, 0.18),
                    Paint::new(color, w, 0., glow, 77.),
                );
                block(b, g, vec3(0., -0.15, -0.61), vec3(w, 0.26, 1.03), IRON);
                block(b, g, vec3(0., -0.028, -0.072), vec3(w, 0.035, 0.083), gilt);
                if tier.abs() == 1 {
                    block(b, g, vec3(0., 0.74, -0.29), vec3(w, 0.049, 0.063), gilt);
                    for j in -3..=3 {
                        block(
                            b,
                            g,
                            vec3(j as f32 * w / 8., 0.36, -0.29),
                            vec3(0.029, 0.72, 0.029),
                            IRON,
                        );
                    }
                }
            }
            for s in [-1., 1.] {
                let x = s * (w * 0.5 - 0.072);
                block(
                    b,
                    bay,
                    vec3(x, 0., -0.244),
                    vec3(0.146, 2. * tall, 0.378),
                    ONYX,
                );
                block(
                    b,
                    bay,
                    vec3(x, 0., -0.05),
                    vec3(0.014, 2. * tall, 0.026),
                    gilt,
                );
                block(
                    b,
                    bay,
                    vec3(x, 0., -0.721),
                    vec3(0.104, 2. * tall, 0.62),
                    Paint::new(0x501721, 0.6, 0.15, 0.14, 5.),
                );
                for h in [0.18, 2.94] {
                    block(b, bay, vec3(x, h, -0.269), vec3(0.213, 0.238, 0.47), IRON);
                    block(
                        b,
                        bay,
                        vec3(x, h + 0.135, -0.269),
                        vec3(0.231, 0.032, 0.515),
                        gilt,
                    );
                }
                for z in [-0.329, -0.158] {
                    block(
                        b,
                        bay,
                        vec3(x - s * 0.069, 0., z),
                        vec3(0.016, 2. * tall, 0.013),
                        self.gilt(),
                    );
                }
            }
            // A small amber jewel on each return catches the side light.
            for s in [-1., 1.] {
                let strip = vec3(s * (w * 0.5 - 0.137), 1.54, -0.135);
                block(b, bay, strip, vec3(0.019, 1.93, 0.046), gilt);
                let star = bay.transform_point3(strip - Vec3::X * (s * 0.023));
                b.oval(
                    star,
                    vec3(0.031, 0.096, 0.038),
                    Paint::new(0xffc181, 0.34, 0.37, 0.92, 4.),
                );
                points.push(LightPoint::new(star, vec3(0.38, 0.146, 0.058), 0.27));
            }
            let plate = bay * Mat4::from_translation(vec3(0., 1.486, -0.942));
            block(b, plate, Vec3::ZERO, vec3(0.154, 0.73, 0.066), gilt);
            block(b, plate, Vec3::Z * 0.038, vec3(0.118, 0.68, 0.021), IRON);
            block(
                b,
                plate,
                vec3(0., -0.2, 0.136),
                vec3(0.064, 0.052, 0.198),
                gilt,
            );
            let bulb = plate.transform_point3(Vec3::Z * 0.204);
            self.diffuser(b, points, bulb, 1.53, IRON);
            points.push(LightPoint::new(bulb, vec3(0.18, 0.019, 0.006), 2.35));
        }
    }

    fn pendant(&self, b: &mut Batch, points: &mut Vec<LightPoint>, m: Mat4) {
        let scale = self.width * 0.26;
        let p = m.transform_point3(Vec3::Y * 3.04);
        let frame = Mat4::from_translation(p) * Mat4::from_scale(Vec3::splat(scale));
        b.asset("chandelier", 2, frame);
        let length = self.wall_height();
        b.disc(
            p + Vec3::Y * (0.5 * length + 1.85 * scale),
            0.012,
            length,
            self.gilt(),
        );
        let glow = p + Vec3::Y * (0.84 * scale);
        points.push(LightPoint::new(glow, vec3(1.4, 1.09, 0.95), 1.52 * scale));
        points.push(LightPoint::new(glow, vec3(0.29, 0.18, 0.105), 6. * scale));
        for i in 0..480 {
            let k = 7 * i;
            let angle = TAU * hash(k);
            let r = 0.09 + 0.88 * hash(k + 1) + hash(k + 6).powi(6) * 0.82;
            let q = vec3(
                angle.cos() * r,
                0.36 + hash(k + 2) * 0.88 + r * 0.09,
                angle.sin() * r,
            );
            let c = Vec3::splat(0.6)
                + (vec3(0., 2.1, 4.2) + Vec3::splat(angle * 3. + q.y * 6.)).map(f32::cos) * 0.52;
            points.push(LightPoint::new(
                frame.transform_point3(q),
                c * (1. + 6. * hash(k + 3).powi(4)),
                scale * (0.008 + 0.024 * hash(k + 4)),
            ));
        }
    }

    fn piers(&self, b: &mut Batch, m: Mat4, tall: f32) {
        // Unbroken vertical ribs mask the moving datum. The dial is
        // anchored to the adjacent flight and shares its entire motion.
        for side in [-1., 1.] {
            let x = side * (self.shaft() - 0.23);
            block(b, m, vec3(x, 0., 0.056), vec3(0.42, 2. * tall, 0.16), IRON);
            for dx in [-0.157, 0., 0.157] {
                block(
                    b,
                    m,
                    vec3(x + dx, 0., 0.146),
                    vec3(0.022, 2. * tall, 0.022),
                    self.gilt(),
                );
            }
            block(
                b,
                m,
                vec3(side * 0.76, 0., 0.013),
                vec3(0.031, 2. * tall, 0.033),
                self.gilt(),
            );
        }
    }

    // One quarter turn further on each dial, keyed to the landing jewel.
    fn dial(&self, b: &mut Batch, dial: Mat4, gem: Paint, index: usize) {
        let w = 2. * (self.shaft() - 0.38);
        block(
            b,
            dial,
            -Vec3::Z * 0.012,
            vec3(w, 15., 0.041),
            Paint::new(0x42161c, w, 15., 0., 79.),
        );
        let face = dial * Mat4::from_rotation_x(FRAC_PI_2);
        let gilt = self.gilt();
        for (z, radius, paint) in [
            (0.012, 0.56, gilt),
            (0.033, 0.535, gem),
            (0.054, 0.472, gilt),
            (0.076, 0.451, OPAL),
            (0.095, 0.435, ONYX),
            (0.119, 0.306, gilt),
            (0.138, 0.294, ONYX),
            (0.168, 0.195, gem),
        ] {
            b.put(
                Shape::Cylinder,
                face * transform(vec3(0., z, 0.), vec3(radius, 0.026, radius), Quat::IDENTITY),
                paint,
            );
        }
        let marker = Paint::new(self.brass, 0.23, 0.68, 0.74, 4.);
        for j in 0..24 {
            let ray = dial * Mat4::from_rotation_z(TAU * j as f32 / 24.);
            let length = match j % 12 {
                0 => 0.91,
                1 | 11 => 0.36,
                _ => 0.16,
            };
            block(
                b,
                ray,
                vec3(0., 0.525 + length * 0.5, 0.032),
                vec3(0.024, length, 0.033),
                gilt,
            );
            let len = if j % 2 == 0 { 0.08 } else { 0.031 };
            block(
                b,
                ray,
                vec3(0., 0.403 - len * 0.5, 0.118),
                vec3(0.018, len, 0.014),
                marker,
            );
        }
        for (angle, len) in [(-FRAC_PI_2 * index as f32 - 0.26, 0.26), (0.78, 0.414)] {
            let ray = dial * Mat4::from_rotation_z(angle);
            block(
                b,
                ray,
                vec3(0., len * 0.39, 0.205),
                vec3(0.021, len, 0.014),
                OPAL,
            );
        }
        b.oval(
            dial.transform_point3(Vec3::Z * 0.21),
            Vec3::splat(0.039),
            gilt,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world(stairs: Staircase, q: Vec2) -> Vec2 {
        Vec2::from_array(stairs.center) + Vec2::from_angle(-stairs.yaw.to_radians()).rotate(q)
    }

    fn cases() -> [Staircase; 4] {
        let standard = Staircase::default();
        [
            standard,
            Staircase {
                side: 9.6,
                width: 3.2,
                steps: 26,
                rise: 0.22,
                yaw: 115.,
                ..standard
            },
            Staircase {
                side: 8.,
                width: 3.2,
                yaw: 37.,
                ..standard
            },
            Staircase {
                side: 20.,
                width: 1.6,
                steps: 64,
                rise: 0.22,
                yaw: -123.,
                ..standard
            },
        ]
    }

    #[test]
    fn laps_in_both_directions_preserve_height_and_heading() {
        for stairs in cases() {
            stairs.validate().unwrap();
            let (start, yaw) = stairs.spawn();
            let mut p = start;
            let uphill = -vec2(yaw.sin(), yaw.cos());
            let points = [uphill, uphill.perp(), -uphill, -uphill.perp()];
            for direction in [1., -1.] {
                let mut sum = 0.;
                for i in 0..4 {
                    let step = if direction > 0. {
                        points[i]
                    } else {
                        -points[3 - i]
                    };
                    let base = p;
                    for j in 1..=512 {
                        let q = base + step * (stairs.side * j as f32 / 512.);
                        assert!(stairs.contains(q));
                        let climb = stairs.delta_rise(p, q);
                        assert!(climb * direction >= -0.00001);
                        assert!(climb.abs() <= p.distance(q) + 0.00001);
                        assert!(
                            (stairs.floor(q) - stairs.floor(p)).abs() <= p.distance(q) + 0.00001
                        );
                        sum += climb;
                        p = q;
                    }
                    assert_eq!(stairs.floor(p), stairs.base_y);
                }
                assert!(p.distance(start) < 0.0001);
                assert!((sum - direction * stairs.lap_rise()).abs() < 0.001);
            }
        }
    }

    #[test]
    fn player_clears_the_rails_and_rounds_the_inside_post() {
        let stairs = Staircase {
            yaw: 63.,
            ..Staircase::default()
        };
        let check = |x, z| stairs.contains(world(stairs, vec2(x, z)));
        let rail = stairs.inner() + INSET;
        let outer = rail + stairs.width - INSET * 2.;
        let clearance = RADIUS + POST;
        assert!(!check(0., 0.));
        assert!(!check(rail + clearance - 0.01, 0.));
        assert!(check(rail + clearance + 0.01, 0.));
        assert!(check(outer - clearance - 0.01, 0.));
        assert!(!check(outer - clearance + 0.01, 0.));
        assert!(!check(rail + 0.20, rail + 0.20));
        assert!(check(rail + 0.23, rail + 0.23));

        let mut previous = None;
        for i in 0..=128 {
            let t = i as f32 / 128.;
            let p = world(stairs, vec2(-rail - 0.46 * (1. - t), -rail - 0.46 * t));
            assert!(stairs.contains(p));
            if let Some(q) = previous {
                assert_eq!(stairs.delta_rise(q, p), 0.);
            }
            previous = Some(p);
        }
    }

    #[test]
    fn dimensions_and_placement_are_bounded_before_drawing() {
        let stairs = Staircase::default();
        assert_eq!(serde_json::from_str::<Staircase>("{}").unwrap(), stairs);
        assert!(serde_json::from_str::<Staircase>(r#"{"sides": 5}"#).is_err());
        for invalid in [
            Staircase { steps: 0, ..stairs },
            Staircase {
                steps: 60,
                ..stairs
            },
            Staircase {
                width: f32::NAN,
                ..stairs
            },
            Staircase {
                yaw: f32::INFINITY,
                ..stairs
            },
            Staircase {
                center: [0., f32::NAN],
                ..stairs
            },
            Staircase {
                brass: 0x1000000,
                ..stairs
            },
        ] {
            assert!(invalid.validate().is_err());
        }
    }

    #[test]
    fn rendered_treads_meet_the_walking_surface() {
        let stairs = Staircase {
            yaw: 41.,
            ..Staircase::default()
        };
        let (start, yaw) = stairs.spawn();
        let mut direction = -vec2(yaw.sin(), yaw.cos());
        let mut landing = start;
        for _ in 0..4 {
            for k in 0..=stairs.steps {
                let t = k as f32 / stairs.steps as f32;
                let p = landing + direction * (stairs.width * 0.5 + 2. * stairs.inner() * t);
                let feet = vec3(p.x, stairs.floor(p), p.y);
                let mut b = Batch::default();
                stairs.draw(p, &mut b, &mut Vec::new());
                assert!(
                    b.opaque[&Shape::Block].iter().any(|piece| {
                        if piece.params[3] != 76. {
                            return false;
                        }
                        let v = piece
                            .transform
                            .inverse()
                            .transform_point3(feet + Vec3::Y * PILE);
                        (v.y - 0.5).abs() < 0.002 && v.x.abs() <= 0.5 && v.z.abs() <= 0.501
                    }),
                    "missing velvet at {feet}"
                );
                assert!(
                    b.opaque[&Shape::Block].iter().any(|piece| {
                        let v = piece.transform.inverse().transform_point3(feet);
                        piece.params == stairs.marble().1
                            && (v.y - 0.5).abs() < 0.0001
                            && v.x.abs() <= 0.5
                            && v.z.abs() <= 0.5001
                    }),
                    "missing tread at {feet}"
                );
            }
            landing += direction * stairs.side;
            direction = direction.perp();
        }
    }

    #[test]
    fn gallery_stays_outside_the_rails_and_carries_the_crystal() {
        for stairs in cases() {
            let mut b = Batch::default();
            let mut lights = vec![];
            stairs.draw(stairs.spawn().0, &mut b, &mut lights);
            let panels = b.opaque[&Shape::Block]
                .iter()
                .filter(|p| p.params[3] == 77.)
                .collect::<Vec<_>>();
            assert!(panels.len() >= 12);
            for p in panels {
                let center = p.transform.w_axis;
                let radial = stairs.local(vec2(center.x, center.z)).abs().max_element();
                assert!(
                    radial >= (stairs.side + stairs.width) * 0.5,
                    "gallery wall intrudes on a landing"
                );
            }
            let crystal = Shape::Recipe("chandelier", 2, 1f32.to_bits(), true);
            assert_eq!(b.alpha.get(&crystal).map(Vec::len), Some(4));
            for (glass, mount) in b.alpha[&crystal]
                .iter()
                .zip(&b.opaque[&Shape::Recipe("chandelier", 2, 1f32.to_bits(), false)])
            {
                assert_eq!(glass.transform, mount.transform);
                assert_eq!(glass.motion[3], -1.);
            }
        }
    }

    #[test]
    fn moving_the_seam_happens_behind_the_shaft() {
        for stairs in cases() {
            let r = stairs.inner();
            for x in [-r - 0.4, -r - stairs.width + 0.4] {
                for z in [r, 0.] {
                    let p = vec2(x, z);
                    let sample = |offset| {
                        let point = world(stairs, p + Vec2::Y * offset);
                        assert!(stairs.contains(point));
                        let mut b = Batch::default();
                        stairs.draw(point, &mut b, &mut Vec::new());
                        b.opaque
                    };
                    let (a, b) = (sample(0.001), sample(-0.001));
                    let mut changed = 0;
                    for (shape, pieces) in a {
                        for (u, v) in pieces.iter().zip(&b[&shape]) {
                            if (u.transform.w_axis.y - v.transform.w_axis.y).abs() < 0.01 {
                                continue;
                            }
                            changed += 1;
                            // Every ray to a corner of this part's bounding box
                            // must intersect the shaft before reaching the part.
                            let half = match shape {
                                Shape::Block => Vec3::splat(0.5),
                                Shape::Cylinder => vec3(1., 0.5, 1.),
                                _ => Vec3::ONE,
                            };
                            for corner in 0..8 {
                                let sign = |mask| if corner & mask == 0 { -1. } else { 1. };
                                let q = v
                                    .transform
                                    .transform_point3(half * vec3(sign(1), sign(2), sign(4)));
                                let ray = stairs.local(vec2(q.x, q.z)) - p;
                                let bound = Vec2::splat(stairs.shaft());
                                let lo = (-bound - p) / ray;
                                let hi = (bound - p) / ray;
                                assert!(
                                    lo.min(hi).max_element().max(0.)
                                        < lo.max(hi).min_element().min(1.),
                                    "visible {shape:?} from {p} to {q}"
                                );
                            }
                        }
                    }
                    assert!(changed > 0);
                }
            }
        }
    }
}
