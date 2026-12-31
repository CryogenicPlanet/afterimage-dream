//! A second ballroom hangs above the active reception. A stair turns through
//! half an ellipse. Its tread tangent is also the walker's local horizon.
use crate::{
    game::Person,
    geometry::{BRONZE, GOLD, Paint, Shape, TIMBER, at, hash},
    hotel::Hotel,
    navigation::{Routes, Solid},
    stage::{Camera, Lamp, LightPoint, Visitor},
    wardrobe::{CAST, Motion, footing},
};
use glam::{EulerRot, Mat4, Quat, Vec2, Vec3, vec2, vec3};
use std::f32::consts::{FRAC_PI_2, PI};

pub const HEIGHT: f32 = 11.8;
const Y: f32 = HEIGHT * 0.5;
const X: f32 = 4.42;
const R: f32 = (X + Y) * 0.5;
const RUN: f32 = PI * R;
const WIDTH: f32 = 1.09;
const LANE: f32 = WIDTH - 0.38;
pub const MOUTH: Vec2 = vec2(-4.98, -4.88);
const DARK: Paint = Paint::new(0x211119, 0.24, 0.34, 0., 2.);
const WINE: Paint = Paint::new(0x8f0f20, 0.47, 0.14, 0.07, 3.);
const LIGHT: Paint = Paint::new(0xffce97, 0.2, 0.1, 4.1, 4.);
const BERRY: Paint = Paint::new(0xf34432, 0.35, 0.04, 1.45, 4.);

pub fn inside(p: Vec2) -> bool {
    p.x.abs() < 9.7 && (p.y - 0.5).abs() < 8.2
}
pub fn optics(camera: Camera) -> f32 {
    let extent = (10.2 - camera.p.x.abs())
        .min(8.9 - (camera.p.y - 0.5).abs())
        .min(HEIGHT + 1. - camera.eye);
    (extent * 0.7).clamp(0., 1.)
}

pub(crate) fn reflect() -> Mat4 {
    Mat4::from_translation(Vec3::Y * HEIGHT) * Mat4::from_scale(vec3(1., -1., 1.))
}

// Leave the foot of the stair clear on the upper floor. The piano
// party on the lower floor remains where it was.
const SLOTS: [usize; 18] = [
    8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 23, 24, 25, 26, 27, 28,
];
fn subjects(cast: &[Person; CAST]) -> impl Iterator<Item = &Person> {
    SLOTS.iter().map(|&i| &cast[i])
}
pub fn visible(index: usize, visitor: &Visitor) -> bool {
    index >= SLOTS.len() || visitor.frame != reflect() || inside(visitor.motion.pos)
}
// The party behind the rail is visible across the garden arch.
// Keep them in the same slots for the lifetime of the suspended floor.
pub fn visitors(cast: &[Motion; CAST], time: f32) -> Vec<Visitor> {
    let mirror = reflect();
    let mut guests = Vec::with_capacity(SLOTS.len() + 4);
    guests.extend(SLOTS.iter().map(|&i| {
        let mut motion = cast[i];
        motion.floor = motion.floor.max(footing(motion.pos));
        Visitor {
            frame: mirror,
            motion,
        }
    }));
    for side in [-1., 1.] {
        let a = time * 0.52 + side * FRAC_PI_2;
        let (s, c) = a.sin_cos();
        guests.push(Visitor {
            frame: mirror,
            motion: Motion {
                pos: vec2(s * 1.45, -11.73 + c * 1.45),
                yaw: c.atan2(-s),
                gait: 1.,
                travel: time * 0.52 * 1.45,
                ..Default::default()
            },
        });
        guests.push(Visitor {
            frame: mirror,
            motion: Motion {
                pos: vec2(side * 0.68, -8.9),
                yaw: -side * 1.1,
                social: (0.27 + side * 0.46 * (time * 1.4).cos()).max(0.),
                ..Default::default()
            },
        });
    }
    guests
}

#[derive(Clone, Copy, Default)]
pub struct Flight {
    above: bool,
}
impl Flight {
    pub fn supported(self, p: Vec2, nav: &Routes) -> bool {
        !self.above || nav.player(Self::upper(p), HEIGHT - 1.80)
    }
    fn upper(p: Vec2) -> Vec2 {
        MOUTH + vec2(-p.y - RUN, -p.x)
    }
    pub fn advance(&mut self, p: Vec2, delta: Vec2, nav: &Routes, cast: &[Person; CAST]) -> Vec2 {
        let mut q = p + delta;
        if !self.above {
            let t = (-p.y - 0.5 * delta.y) / R;
            q.y = p.y + delta.y * R / (X * t.cos()).hypot(Y * t.sin());
            q.x = q.x.clamp(-LANE, LANE);
            if -q.y < RUN {
                return q;
            }
        } else if -p.y >= RUN && -q.y < RUN && q.x.abs() <= LANE {
            self.above = false;
            return q;
        }
        let pos = Self::upper(q);
        if !inside(pos)
            || !nav.player(pos, HEIGHT - 1.80)
            || subjects(cast)
                .filter(|g| inside(g.pos))
                .any(|g| pos.distance(g.pos) < 0.64f32.min(Self::upper(p).distance(g.pos)))
        {
            return p;
        }
        self.above = true;
        q
    }
    fn frame(self, p: Vec2, h: f32) -> Mat4 {
        let (foot, forward) = if self.above {
            let q = Self::upper(p);
            (vec3(q.x, HEIGHT, q.y), Vec3::X)
        } else {
            let (s, c) = (-p.y / R).sin_cos();
            (
                vec3(MOUTH.x - X * s, Y * (1. - c), MOUTH.y - p.x),
                vec3(-X * c, Y * s, 0.).normalize(),
            )
        };
        let right = Vec3::NEG_Z;
        let up = right.cross(forward);
        Mat4::from_cols(
            right.extend(0.),
            up.extend(0.),
            (-forward).extend(0.),
            (foot + h * up).extend(1.),
        )
    }
    pub fn camera(self, local: Camera) -> Camera {
        let m = self.frame(local.p, local.eye);
        let rot = Quat::from_mat4(&m)
            * Quat::from_euler(EulerRot::YXZ, local.yaw, local.pitch, local.roll);
        let (yaw, pitch, roll) = rot.as_dquat().normalize().to_euler(EulerRot::YXZ);
        let p = m.w_axis;
        Camera {
            p: vec2(p.x, p.z),
            eye: p.y,
            yaw: yaw as f32,
            pitch: pitch as f32,
            roll: roll as f32,
        }
    }
}

fn glow(h: &mut Hotel, p: Vec3, power: f32) {
    let tone = vec3(1., 0.305, 0.113);
    h.lamps.push(Lamp {
        at: p,
        intensity: power * tone,
        radius: 3.75,
        core: 0.58,
        axis: Vec3::ZERO,
        flame: false,
    });
    h.bulbs.push(LightPoint::new(p, tone * power * 0.63, 0.76));
    h.bulbs.push(LightPoint::new(p, tone * power * 1.40, 0.14));
}

fn light(h: &mut Hotel, p: Vec3) {
    h.room.disc(p, 0.133, 0.25, LIGHT);
    for dy in [-0.13, 0.13] {
        h.room.disc(p + Vec3::Y * dy, 0.154, 0.036, GOLD);
    }
    h.room
        .oval(p + Vec3::Y * 0.188, vec3(0.079, 0.087, 0.079), GOLD);
    glow(h, p, 0.84);
}

fn ribbon(h: &mut Hotel) {
    const COUNT: usize = 54;
    let at = |s: f32, x: f32, y: f32| Flight::default().frame(vec2(x, -s * RUN / COUNT as f32), y);
    let place = |s: f32, x: f32, y: f32| at(s, x, y).w_axis.truncate();
    for j in 0..COUNT {
        let s = j as f32;
        let a = place(s, 0., 0.);
        let b = place(s + 1., 0., 0.);
        let len = a.distance(b);
        let m = at(s + 0.5, 0., 0.);
        let mut block = |x, y, w, d, l, paint| {
            h.room.put(
                Shape::Block,
                m * Mat4::from_translation(vec3(x, y, 0.)) * Mat4::from_scale(vec3(w, d, l)),
                paint,
            );
        };
        block(0., -0.167, WIDTH * 2., 0.3, len + 0.048, DARK);
        block(0., -0.014, WIDTH * 1.86, 0.046, len + 0.007, WINE);
        for side in [-1., 1.] {
            block(
                (WIDTH - 0.14) * side,
                0.014,
                0.037,
                0.016,
                len + 0.005,
                GOLD,
            );
            block(WIDTH * side, -0.086, 0.115, 0.26, len + 0.053, BRONZE);
        }
        let nose = 0.055 * (PI * s / COUNT as f32).sin();
        let riser = at(s, 0., 0.012);
        h.room.put(
            Shape::Block,
            riser * Mat4::from_scale(vec3(WIDTH * 1.83, nose * 2. + 0.028, 0.035)),
            TIMBER,
        );
        let step = at(s + 0.5, 0., 0.012) * Mat4::from_rotation_x(-(nose * 2. / len).atan());
        h.room.put(
            Shape::Block,
            step * Mat4::from_scale(vec3(WIDTH * 1.78, 0.032, len.hypot(nose * 2.) + 0.006)),
            WINE,
        );
        let tread = at(s, 0., 0.025 + nose);
        h.room.put(
            Shape::Block,
            tread * Mat4::from_scale(vec3(WIDTH * 1.80, 0.025, 0.028)),
            GOLD,
        );
        // The stair redirects bodies on both floors, while the middle of
        // the flight leaves a passage beneath it.
        let center = (a + b) * 0.5 - m.y_axis.truncate() * 0.153;
        let extent =
            (a - b).abs() + vec3(0.29 * m.y_axis.x.abs(), 0.29 * m.y_axis.y.abs(), WIDTH * 2.);
        h.solids.push(Solid::new(center, extent));
        for side in [-1., 1.] {
            let x = side * WIDTH;
            for (y, r, paint) in [
                (0.06, 0.035, GOLD),
                (0.76, 0.019, GOLD),
                (0.86, 0.052, TIMBER),
                (0.914, 0.014, GOLD),
            ] {
                h.room.rod(place(s, x, y), place(s + 1., x, y), r, paint);
            }
            h.room
                .rod(place(s, x, -0.01), place(s, x, 0.82), 0.019, BRONZE);
            for y in [0.14, 0.67] {
                h.room.oval(place(s, x, y), Vec3::splat(0.05), GOLD);
            }
            if j % 6 == 0 || j == COUNT - 1 {
                let f = at(if j == COUNT - 1 { s + 1. } else { s }, x, 0.);
                let p = |h| f.transform_point3(Vec3::Y * h);
                h.room.rod(p(-0.12), p(0.96), 0.075, DARK);
                for d in [0.07, 0.17, 0.82, 0.97] {
                    h.room.rod(p(d), p(d + 0.047), 0.097, GOLD);
                }
                h.room.rod(p(1.), p(1.20), 0.083, LIGHT);
                h.room.rod(p(1.20), p(1.23), 0.11, GOLD);
                h.room.oval(p(1.28), Vec3::splat(0.061), GOLD);
                glow(h, p(1.10), 1.07);
            }
        }
    }
}

fn belt(h: &mut Hotel) {
    for (p, a, width, span) in [
        (vec3(0., Y, 9.), PI, 20., 1.22),
        (vec3(0., Y, -8.02), 0., 20., 2.76),
        (vec3(10., Y, 0.5), -FRAC_PI_2, 17., 1.22),
        (vec3(-10., Y, 0.5), FRAC_PI_2, 17., 1.22),
    ] {
        let base = at(p, a);
        for (y, w, depth, paint) in [
            (0., span, 0.28, DARK),
            (0.02, 0.36, 0.52, TIMBER),
            (0.21, 0.052, 0.57, GOLD),
            (-0.21, 0.052, 0.57, GOLD),
            (0.0, 0.045, 0.59, BRONZE),
        ] {
            h.room.put(
                Shape::Block,
                base * Mat4::from_translation(Vec3::Y * y)
                    * Mat4::from_scale(vec3(width, w, depth)),
                paint,
            );
        }
        for i in -4..=4 {
            let x = i as f32 * width / 9.;
            if p.x < 0. && (x - MOUTH.y).abs() < 1.6 {
                continue;
            }
            h.room.oval(
                base.transform_point3(vec3(x, 0., 0.267)),
                Vec3::splat(0.093),
                BERRY,
            );
        }
    }
    // Beyond the gallery rail, run the upper wing over the garden.
    h.room
        .block(vec3(0., HEIGHT + 0.07, -12.3), vec3(7.6, 0.14, 8.6), WINE);
    h.room
        .block(vec3(0., HEIGHT - 4.36, -12.3), vec3(7.6, 0.26, 8.6), DARK);
    h.room
        .block(vec3(0., HEIGHT - 2.16, -16.54), vec3(7.6, 4.4, 0.18), DARK);
    for x in [-1., 1.] {
        h.room.block(
            vec3(x * 3.73, HEIGHT - 2.16, -12.3),
            vec3(0.17, 4.42, 8.6),
            DARK,
        );
        for k in 0..5 {
            let z = -8.24 - k as f32 * 2.;
            let b = vec3(x * 2.32, HEIGHT - 2.04, z);
            h.room.disc(b, 0.16, 4.14, TIMBER);
            for y in [-1.9, 1.85] {
                h.room.disc(b + Vec3::Y * y, 0.22, 0.23, GOLD);
            }
            h.room.rod(b, b - Vec3::X * x * 0.27, 0.046, GOLD);
            light(h, b - Vec3::X * x * 0.27);
        }
    }
    // Both windows overlook a drop. Their inside edges mark the same
    // limit as the walker's 30 cm clearance in inside().
    for (z, half, count) in [(-7.97, 2.53, 11), (8.97, 3.06, 14)] {
        for j in -count..=count {
            let p = vec3(j as f32 * (half - 0.08) / count as f32, HEIGHT, z);
            h.room.rod(p, p - Vec3::Y * 0.85, 0.018, BRONZE);
        }
        for y in [0.12, 0.74, 0.84] {
            h.room
                .block(vec3(0., HEIGHT - y, z), vec3(half * 2., 0.048, 0.064), GOLD);
        }
        for side in [-1., 1.] {
            let p = vec3(side * (half - 0.08), HEIGHT, z);
            h.room.rod(p, p - Vec3::Y * 0.88, 0.055, TIMBER);
            h.room.oval(p - Vec3::Y * 0.91, Vec3::splat(0.075), GOLD);
        }
    }
    for side in [-1., 1.] {
        h.room.block(
            vec3(side * 10., HEIGHT - 1.8, 0.),
            vec3(0.22, 3.6, 4.46),
            DARK,
        );
        for z in [-5.2, -2.2, 0.5, 3.2, 6.2] {
            let p = vec3(side * 9.37, 0., z);
            if side < 0. && z < -3. {
                continue;
            }
            let b = p + Vec3::Y * 4.4;
            h.room.rod(b, b + Vec3::Y * 3., 0.022, GOLD);
            light(h, b);
            light(h, b + Vec3::Y * 3.);
        }
    }
}

// Stray drops of dispersed light stay in the high window's shaft and
// widen into colored patches on both carpets.
fn glass(h: &mut Hotel) {
    // A second glimmer picks out the edges of the stair in profile.
    for i in 0..1820 {
        let x = if i % 2 == 0 {
            WIDTH - 0.04
        } else {
            -WIDTH + 0.04
        };
        let u = hash(i + 812);
        let c = vec3(0., -2.094, 2.094).map(|a| (0.5 + 0.5 * (a + u * 25.).cos()).powi(2));
        let y = 0.016 + hash(i + 667) * 0.06;
        let p = Flight::default()
            .frame(vec2(x - 0.07 * hash(i + 101) * x.signum(), -RUN * u), y)
            .w_axis
            .truncate();
        h.bulbs
            .push(LightPoint::new(p, c * (0.16 + hash(i) * 1.58), 0.023));
    }
    let phase = vec3(0., -2.094, 2.094);
    let matrix = reflect();
    for i in 0..19500 {
        let u = hash(i * 13);
        let n = hash(i * 13 + 1) + hash(i * 13 + 2) - 1.;
        let r = hash(i * 13 + 3);
        let k = hash(i * 13 + 4);
        let (p, color, strength, size) = if i < 8200 {
            let z = 16. * u - 7.6;
            let x = (if i % 2 == 0 { 0. } else { 5.71 }) - z * 0.62 + n * 1.44;
            let t = x + 0.62 * z;
            let p = vec3(x, 0.041 + 0.065 * r.powi(6), z);
            (p, t * 2.06, 0.2 + 2.3 * k.powi(6), 0.015 + 0.024 * k)
        } else {
            let p = vec3(
                8.95 - u * 5.3 - r * 1.95,
                1.07 + u * 4.51 + n * 1.83,
                -0.82 + r * 1.44 + n * 0.72,
            );
            (
                p,
                n * 3.01 + u * 4.3 + 0.33 * r,
                0.074 + 0.67 * k.powi(6),
                0.014 + 0.023 * k,
            )
        };
        let c = (phase + Vec3::splat(color)).map(|a| 0.5 + 0.5 * a.cos());
        let pos = if i % 3 == 0 {
            matrix.transform_point3(p)
        } else {
            p
        };
        h.bulbs.push(LightPoint::new(pos, c * c * strength, size));
    }
}
pub fn build(h: &mut Hotel) {
    h.mirror_chairs();
    h.mirror_service();
    let matrix = reflect();
    for map in [&mut h.room.opaque, &mut h.room.alpha] {
        for list in map.values_mut() {
            let size = list.len();
            list.extend_from_within(..);
            for item in &mut list[size..] {
                item.transform = matrix * item.transform;
            }
        }
    }
    h.solids.extend_from_within(..);
    let half = h.solids.len() / 2;
    for s in &mut h.solids[half..] {
        s.center.y = HEIGHT - s.center.y;
    }
    h.bulbs.extend_from_within(..);
    let half = h.bulbs.len() / 2;
    for b in &mut h.bulbs[half..] {
        b.pos[1] = HEIGHT - b.pos[1];
    }
    for x in [-1., 1.] {
        for z in [-5.4, -2.1, 1.8, 5.4] {
            h.lamps.push(Lamp {
                at: vec3(x * 1.52, 1.68, z),
                intensity: vec3(1.79, 0.32, 0.13),
                axis: -Vec3::Y,
                radius: 3.51,
                core: 1.1,
                flame: false,
            });
        }
    }
    belt(h);
    ribbon(h);
    glass(h);
    for z in [-5.8, 1.5, 7.4] {
        for side in [-1., 1.] {
            let p = vec3(side * 3.35, 1.85, z);
            h.lamps.push(Lamp {
                at: p,
                intensity: vec3(3.09, 0.075, 0.041),
                axis: -Vec3::Y,
                radius: 5.,
                core: 1.19,
                flame: false,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;

    fn open(seed: u32) -> Game {
        let mut g = Game::new(seed).unwrap();
        g.start();
        assert!(g.rule("roam('mezzanine')", 0).is_err());
        g.rule("mezzanine(true)", 0).unwrap();
        g
    }

    #[test]
    fn crossing_the_vertical_preserves_the_horizon_and_reverses_jump() {
        let mut g = open(1737324);
        let body = g.camera.p;
        g.rule("roam('mezzanine')", 0).unwrap();
        g.input.forward = 1.;
        g.input.sprint = true;
        let orient = |c: Camera| Quat::from_euler(EulerRot::YXZ, c.yaw, c.pitch, c.roll);
        for _ in 0..205 {
            let before = orient(g.viewpoint());
            g.tick();
            assert!(before.dot(orient(g.viewpoint())).abs() > 0.999);
        }
        g.input.forward = 0.;
        for _ in 0..28 {
            g.tick();
        }
        let top = g.viewpoint();
        assert!(top.p.x > MOUTH.x + 1.);
        assert!((orient(top) * Vec3::Y).y < -0.99);
        assert_eq!(g.camera.p, body);
        g.jump();
        for _ in 0..15 {
            g.tick();
        }
        assert!(g.viewpoint().eye < top.eye - 0.45);
        for _ in 0..36 {
            g.tick();
        }
        g.input.forward = -1.;
        for _ in 0..250 {
            g.tick();
            if g.excursion.is_none() {
                break;
            }
        }
        assert!(g.excursion.is_none());
        assert_eq!(g.camera.p, body);
    }

    #[test]
    fn both_edges_of_the_top_step_allow_descent() {
        let g = open(1737324);
        for x in [-LANE, LANE] {
            let mut flight = Flight::default();
            let p = vec2(x, -RUN + 0.015);
            let delta = vec2(0., -0.03);
            let q = flight.advance(p, delta, &g.nav, &g.people);
            assert!(flight.above);
            let back = flight.advance(q, -delta, &g.nav, &g.people);
            assert!(!flight.above && -back.y < RUN);
        }
    }

    #[test]
    fn climbing_from_the_live_floor_can_be_undone_mid_flight() {
        let mut g = open(1737324);
        assert!(!g.view().visitors.is_empty());
        assert!(g.view().visitors.len() <= crate::stage::VISITORS);
        assert_ne!(g.fixture().map(|e| e.0), Some("mezzanine"));
        g.camera.p = vec2(-4.63, -3.10);
        g.camera.yaw = crate::data::bearing(g.camera.p - MOUTH);
        assert!(g.nav.player(g.camera.p, 0.));
        assert!(g.people.iter().all(|a| a.pos.distance(g.camera.p) > 0.68));
        assert_eq!(g.fixture().map(|e| e.0), Some("mezzanine"));
        assert!(g.use_fixture());
        assert!(g.excursion.as_ref().unwrap().on_mezzanine());
        g.input.forward = 1.;
        for _ in 0..112 {
            g.tick();
        }
        assert!(g.viewpoint().eye > 2.);
        g.replay_edit(false, true).unwrap();
        assert!(g.excursion.is_none());
        assert!(g.view().visitors.is_empty());
        assert!(g.nav.player(g.camera.p, 0.));
        g.replay_edit(true, true).unwrap();
        assert!(g.mood.environment.mezzanine && g.excursion.is_none());
    }

    #[test]
    fn the_edited_table_and_collision_exist_on_both_floors() {
        for seed in [7, 13, 14, 613998] {
            let mut g = open(seed);
            let p = crate::hotel::TABLES[3];
            for y in [0., HEIGHT - 1.80] {
                assert!(!g.nav.player(p, y));
            }
            g.rule("alter('table.4',{hidden:true})", 0).unwrap();
            for y in [0., HEIGHT - 1.80] {
                assert!(g.nav.player(p, y));
            }
            g.rule("mezzanine(false)", 0).unwrap();
            assert!(g.nav.player(p, 0.));
        }
    }
}
