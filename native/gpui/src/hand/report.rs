//! One event owns the impulse, the escaping gas and the strike. The weapon
//! moves with the wrist; gas already out of the barrel stays in the world.
mod impulse;
use super::HELD;
use crate::{
    data::xz,
    game::DT,
    geometry::{Batch, Paint, Shape, hash, transform},
    stage::Camera,
};
use glam::{EulerRot, Quat, Vec3, vec3};
pub(crate) use impulse::{Exhaust, Pulse};
use std::f32::consts::{FRAC_PI_2, TAU};

pub(super) const GRIP: Vec3 = vec3(0.132, -0.139, -0.382);
pub(super) const ROLL: f32 = -0.075;
const LIFETIME: f32 = 1.44;
const VENT: f32 = 176.;
const VAPOUR: f32 = 177.;
const FILAMENT: f32 = 178.;

pub(super) fn ease(from: f32, to: f32, t: f32) -> f32 {
    let x = ((t - from) / (to - from)).clamp(0., 1.);
    x * x * (3. - 2. * x)
}

pub(super) struct Stroke {
    pub lift: f32,
    pub thrust: f32,
}
impl Stroke {
    pub fn new(t: f32) -> Self {
        // Initial compression into the palm, then rotation about the wrist.
        // The forearm follows while the sights travel a little past level.
        let thrust = ease(0., 0.041, t) * (1. - ease(0.058, 0.235, t));
        let lift = ease(0.008, 0.069, t) * (1. - ease(0.095, 0.292, t))
            - 0.115 * ease(0.21, 0.283, t) * (1. - ease(0.287, 0.409, t))
            + 0.021 * ease(0.336, 0.417, t) * (1. - ease(0.418, 0.494, t));
        Self { lift, thrust }
    }
}
fn frame(camera: Camera) -> Quat {
    Quat::from_euler(EulerRot::YXZ, camera.yaw, camera.pitch, camera.roll)
}

#[derive(Default)]
pub(crate) struct Reports(Vec<Shot>);

struct Shot {
    pulse: Pulse,
    t: f32,
    // A fast dream may advance six ticks before the first frame. Preserve
    // one ignition sample, then converge on the physical clock by recovery.
    first: std::cell::OnceCell<f32>,
    muzzle: Vec3,
    port: Vec3,
    flight: Vec3,
    at: Vec3,
    incoming: Vec3,
    cloth: Option<bool>,
    seed: usize,
}

impl Reports {
    pub fn tick(&mut self) {
        self.0.retain_mut(|shot| {
            shot.t += DT;
            shot.t < LIFETIME
        });
    }
    // The mixer needs the physical clock. Reading visible_age here would
    // consume the renderer's first ignition sample and distort the cadence.
    pub(crate) fn releases(&self) -> impl DoubleEndedIterator<Item = (u32, f32, Pulse)> {
        self.0.iter().map(|s| ((s.seed / 313) as u32, s.t, s.pulse))
    }
    pub fn age(&self) -> f32 {
        self.0.last().map_or(LIFETIME, Shot::visible_age)
    }
    pub fn light(&self) -> f32 {
        self.illuminate(0)
    }
    pub fn present(&self, camera: Camera) -> Camera {
        self.reaction(camera)
    }
    pub(crate) fn release(
        &mut self,
        pulse: Pulse,
        outlet: glam::Mat4,
        contact: Option<&crate::contact::Sight>,
        count: u32,
    ) {
        use crate::contact::Hit;
        let muzzle = outlet.w_axis.truncate();
        let axis = -outlet.z_axis.truncate();
        let incoming = contact.map_or(axis, |s| s.direction);
        let at = contact.map_or(muzzle + axis * 5., |s| s.at);
        // Touching cover must never produce a plume pointing at the eye.
        let flight = (at - muzzle)
            .try_normalize()
            .filter(|v| v.dot(axis) > 0.1)
            .unwrap_or(axis);
        let cloth = contact.and_then(|s| match s.contact {
            Hit::Guest(_) => Some(true),
            Hit::Air => None,
            _ => Some(false),
        });
        self.0.push(Shot {
            pulse,
            t: 0.,
            first: Default::default(),
            muzzle,
            port: muzzle - axis * 0.137,
            flight,
            at,
            incoming,
            cloth,
            seed: count as usize * 313,
        });
    }
    pub fn draw(&self, b: &mut Batch, camera: Camera) {
        for shot in &self.0 {
            shot.draw(b, camera);
        }
    }
}

// Only the escaping gas stays attached. The luminous cloud travels onward
// from the original muzzle position while the barrel recoils out of it.
fn vent(b: &mut Batch, pose: glam::Mat4, t: f32, seed: usize, tint: [f32; 3], arc: bool) {
    let fire = 1. - ease(0.027, 0.052, t);
    if fire > 0. {
        let tip = Vec3::ZERO;
        let h = |i| hash(seed * 57 + i);
        let radius = 0.039 + 0.109 * fire;
        for i in 0..3 {
            let a = i as f32 * TAU / 6. + h(12);
            let q = Quat::from_rotation_z(a) * Quat::from_rotation_y(FRAC_PI_2);
            let len = (0.083 + fire * 0.295) * (0.78 + 0.45 * h(i + 15));
            let position = tip - Vec3::Z * len * 0.467;
            b.moving(
                Shape::Plane,
                pose * transform(position, vec3(len, 1., radius * 1.38), q),
                Paint(
                    [tint[0], tint[1], tint[2], fire * 0.85],
                    [t, h(i + 16), if arc { 4. } else { 2. }, VENT],
                ),
                HELD,
            );
        }
        let q = Quat::from_rotation_z(h(0) * TAU) * Quat::from_rotation_x(FRAC_PI_2);
        b.moving(
            Shape::Plane,
            pose * transform(
                tip - Vec3::Z * (0.03 + 0.024 * fire),
                vec3(1.92 * radius, 1., 1.92 * radius),
                q,
            ),
            Paint(
                [tint[0], tint[1], tint[2], fire * 0.928],
                [t, h(29), if arc { 3. } else { 1. }, VENT],
            ),
            HELD,
        );
    }
}

pub(super) fn cylinder(b: &mut Batch, pose: glam::Mat4, t: f32) {
    let burn = 1. - ease(0.029, 0.051, t);
    if burn <= 0. {
        return;
    }
    for side in [-1., 1.] {
        let p = vec3(0.040 * side, 0.068, -0.083);
        let q = Quat::from_rotation_z(side * 0.28) * Quat::from_rotation_x(FRAC_PI_2);
        b.moving(
            Shape::Plane,
            pose * transform(p, vec3(0.113, 1., 0.034), q),
            Paint([1.5, 0.91, 0.36, 0.74 * burn], [t, side, 0., VENT]),
            HELD,
        );
    }
}

fn vapour(b: &mut Batch, view: Quat, p: Vec3, size: f32, rgba: [f32; 4], t: f32, seed: f32) {
    if rgba[3] < 0.003 {
        return;
    }
    b.put(
        Shape::Plane,
        transform(
            p,
            vec3(size, 1., size * 1.13),
            view * Quat::from_rotation_z(seed * TAU + t * 0.83) * Quat::from_rotation_x(FRAC_PI_2),
        ),
        Paint(rgba, [t, seed, 0., VAPOUR]),
    );
}

// Orient an attenuated streak between physical endpoints. Its apparent length
// goes to zero when looking straight down it.
fn streak(b: &mut Batch, eye: Vec3, from: Vec3, to: Vec3, width: f32, rgba: [f32; 4]) {
    let dx = to - from;
    let len = dx.length();
    if len < 0.0001 || rgba[3] < 0.003 {
        return;
    }
    let x = dx / len;
    let Some(z) = x.cross(eye - from).try_normalize() else {
        return;
    };
    let rot = Quat::from_mat3(&glam::Mat3::from_cols(x, z.cross(x), z));
    b.put(
        Shape::Plane,
        transform((from + to) * 0.5, vec3(len, 1., width), rot),
        Paint(rgba, [0., 0., 0., FILAMENT]),
    );
}

impl Shot {
    fn visible_age(&self) -> f32 {
        let first = *self.first.get_or_init(|| self.t);
        let lag = if first < 0.27 {
            (first - 0.025).max(0.)
        } else {
            0.
        };
        self.t - lag * (1. - ease(first, first + 0.17, self.t))
    }

    fn draw(&self, b: &mut Batch, camera: Camera) {
        let eye = xz(camera.p, camera.eye);
        let view = frame(camera);
        let Self {
            t,
            muzzle,
            at,
            flight,
            seed,
            ..
        } = *self;
        let h = |i| hash(seed + i);
        let rise = Vec3::Y;
        let right = flight.cross(rise).try_normalize().unwrap_or(Vec3::X);
        let up = right.cross(flight);
        let flash = self.visible_age();
        let arc = matches!(self.pulse.exhaust, Exhaust::Arc(_));
        let gas = matches!(self.pulse.exhaust, Exhaust::Jet | Exhaust::Powder);
        if !gas {
            if arc && t < 0.17 {
                let color = self.pulse.colour();
                for i in 0..28 {
                    let a = h(i + 115) * TAU;
                    let r = (0.018 + 0.25 * t) * (0.33 + h(i));
                    let p = muzzle
                        + flight * t * (0.23 + h(i + 34) * 2.)
                        + (right * a.cos() + up * a.sin()) * r
                        + rise * (0.16 * t * t);
                    let decay =
                        (1. - ease(0.012, 0.09 + h(i + 77) * 0.08, t)) * (1. - h(i + 22) * 0.68);
                    streak(
                        b,
                        eye,
                        p,
                        p + flight * (0.011 + 0.033 * h(i + 51)),
                        0.003 + 0.005 * h(i + 90),
                        [color[0] * 3., color[1] * 3., color[2] * 3., decay],
                    );
                }
            }
            return;
        }
        let flame = 0.55 * (1. - ease(0.021, 0.064, flash));
        if flame > 0. && (at - muzzle).dot(flight) > 0.02 {
            let offset = (0.073 + flash * 1.9).min((at - muzzle).length() * 0.75);
            let center = muzzle + flight * offset + up * (flash * 0.29);
            // A fading core left at the pressure front. The short jets stay on the barrel.
            let core = view
                * Quat::from_rotation_z(h(17) * TAU + flash * 2.4)
                * Quat::from_rotation_x(FRAC_PI_2);
            let scale = (0.096 + 0.147 * flame) * self.pulse.size();
            b.put(
                Shape::Plane,
                transform(center, vec3(scale, 1., scale), core),
                Paint([1., 0.65, 0.36, 0.82 * flame], [flash, h(11), 1., VENT]),
            );
        }
        // The old gas expands, slows and curls up even after the player turns
        // or puts the weapon away. New smoke lifts through the open cylinder.
        for i in 0..11 {
            let u = i as f32 / 10.;
            let age = t - 0.012 * (10 - i) as f32;
            if age < 0. {
                continue;
            }
            let a = h(i + 30) * TAU;
            let curl = right * (a + age * 3.1).sin() + up * (a + age * 2.1).cos();
            let drift = (1. - (-5.7 * age).exp()) * (0.033 + 0.51 * u * u);
            let p = muzzle
                + flight * drift
                + rise * (0.056 + 0.22 * h(i)) * age
                + curl * (0.051 + u * 0.056) * age
                - right * age * age * 0.10;
            let alpha = (if self.pulse.owner != 0 && self.pulse.exhaust == Exhaust::Powder {
                0.45
            } else {
                1.
            }) * (0.23 - 0.08 * u)
                * (1. - ease(0.13 + 0.22 * u, 1.21 + u * 0.21, age));
            let heat = 1. - ease(0.021, 0.108, t);
            vapour(
                b,
                view,
                p,
                0.07 + 0.11 * u + age * 0.185,
                [
                    0.41 + 1.2 * heat,
                    0.49 + 0.21 * heat,
                    0.62 - 0.48 * heat,
                    alpha,
                ],
                age,
                h(84 + i),
            );
        }
        for i in 0..if self.pulse.owner == 0 { 3 } else { 0 } {
            let p = self.port
                + right * (i as f32 - 1.) * 0.097 * (1. - (-6. * t).exp())
                + rise * t * (0.145 + h(i) * 0.11)
                - right * t * t * 0.088;
            vapour(
                b,
                view,
                p,
                0.052 + 0.121 * t,
                [0.48, 0.56, 0.67, 0.16 * (1. - ease(0.06, 0.82, t))],
                t,
                h(i + 63),
            );
        }
        // A brief trace back to the contact point and flecks of unburnt
        // powder keep travelling along the original axis as the wrist rises.
        if t < 0.068 {
            if self.cloth.is_some()
                && (at - muzzle).dot(flight) > 0.4
                && (at - muzzle).normalize().dot(self.incoming) > 0.99
            {
                let trace = 1. - ease(0.015, 0.047, t);
                let head = muzzle.lerp(at, (0.35 + 14. * t).min(0.99));
                let tail = head - flight * (muzzle.distance(at) * 0.31).min(1.65);
                streak(b, eye, tail, head, 0.007, [3.2, 1.54, 0.48, 0.49 * trace]);
            }
            for i in 0..5 {
                let angle = h(i + 71) * TAU;
                let tangent = right * angle.cos() + up * angle.sin();
                let velocity =
                    flight * (1.6 + 4.2 * h(i + 65)) + tangent * (0.14 + 0.32 * h(i + 145));
                let drag = (1. - (-10. * t).exp()) * 0.1;
                let p = muzzle + velocity * drag - rise * t * t * 2.7;
                let tail = velocity * (0.024 * (-12. * t).exp()) - rise * t * 0.044;
                let fade = 1. - ease(0.012, 0.031 + 0.037 * h(i + 225), t);
                streak(
                    b,
                    eye,
                    p - tail,
                    p,
                    0.0018 + 0.0038 * h(i + 33),
                    [1.82, 0.62, 0.15, 0.47 * fade],
                );
            }
        }
        if let Some(cloth) = self.cloth
            && t < 0.57
            && at.distance(eye) > 0.18
        {
            self.impact(b, camera, cloth);
        }
    }

    fn impact(&self, b: &mut Batch, camera: Camera, cloth: bool) {
        let eye = xz(camera.p, camera.eye);
        let Self {
            incoming, at, t, ..
        } = *self;
        let h = |i| hash(self.seed + 124 + i);
        let view = frame(camera);
        let right = incoming.cross(Vec3::Y).try_normalize().unwrap_or(Vec3::X);
        let up = right.cross(incoming);
        let burst = at - incoming * 0.028;
        let fade = 1. - ease(0.038, 0.152, t);
        let mut dye = if cloth {
            [0.024, 0.009, 0.048, 0.68]
        } else {
            [0.52, 0.43, 0.35, 0.38]
        };
        for j in 0..5 {
            let pos = burst + (right * (h(j) - 0.5) + up * h(j + 6) - incoming * 0.54) * t;
            dye[3] = (0.58 + 0.27 * h(j + 26)) * (1. - ease(0.049, 0.39, t));
            vapour(b, view, pos, 0.149 + 0.86 * t, dye, t, h(j + 11));
        }
        // Loose threads come off the side that was struck. A few catch the
        // dream's light; the rest stay dark against the jacket or pale stone.
        let age = (1. - (-8.4 * t).exp()) / 8.4;
        for j in 0..46 {
            let a = TAU * h(j);
            let velocity = ((right * a.cos() + up * a.sin()) * (0.32 + h(j + 54))
                - incoming * h(j + 78)
                + Vec3::Y * 0.22)
                * (0.67 + h(j + 123) * 2.91);
            let p = burst + velocity * age - Vec3::Y * (3.8 * t * t);
            if p.y < 0. {
                continue;
            }
            let velocity = velocity * (-8.4 * t).exp() - Vec3::Y * (7.6 * t);
            let hue = if cloth {
                match j % 9 {
                    0 => [0.32, 0.27, 0.19],
                    1 | 2 => [0.092, 0.060, 0.056],
                    _ => [0.023, 0.012, 0.018],
                }
            } else {
                [2.84, 1.25, 0.42]
            };
            let shimmer = (1. - ease(0.052, 0.18 + h(j + 231) * 0.35, t)) * 0.96;
            let width = 0.006 + h(j + 184) * 0.017;
            let tail = if cloth {
                // Loose threads tumble and lose momentum quickly. A rigid
                // impact instead leaves a longer, incandescent streak.
                (velocity + up * (7. * t + TAU * h(j + 218)).sin()) * 0.009
            } else {
                velocity.normalize_or_zero() * 0.018 + velocity * 0.016
            };
            streak(
                b,
                eye,
                p - tail,
                p,
                width,
                [hue[0], hue[1], hue[2], shimmer],
            );
        }
        if !cloth && fade > 0. {
            streak(
                b,
                eye,
                burst - right * 0.129,
                burst + right * 0.149,
                0.051,
                [4.5, 2.56, 1.47, fade * 0.86],
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_fast_clock_still_shows_the_pressure_flash_once() {
        let camera = Camera::default();
        let mut flash = Reports::default();
        flash.release(Pulse::PISTOL, camera.lens(), None, 1);
        for _ in 0..8 {
            flash.tick();
        }
        let first = flash.present(camera);
        assert!(flash.age() <= 0.026 && flash.light() > 13.);
        assert_eq!(first.pitch, flash.present(camera).pitch);
        for _ in 0..5 {
            flash.tick();
        }
        assert!(flash.light() < 0.3 && Stroke::new(flash.age()).lift > 0.31);
        for _ in 0..15 {
            flash.tick();
        }
        assert_eq!(flash.present(camera).pitch, camera.pitch);
    }
    #[test]
    fn recoil_leaves_the_ray_before_its_apex_and_fully_settles() {
        let camera = Camera::default();
        let mut flash = Reports::default();
        flash.release(Pulse::PISTOL, camera.lens(), None, 32);
        let start = flash.0[0].muzzle;
        let mut peak = 0f32;
        for step in 1..95 {
            flash.tick();
            let pitch = flash.present(camera).pitch - camera.pitch;
            peak = peak.max(pitch);
            if step == 2 {
                assert!(
                    flash.light() > 13. && (0.12..0.39).contains(&Stroke::new(flash.age()).lift)
                );
            }
            if step == 4 {
                assert!(flash.light() < 3. && Stroke::new(flash.age()).lift > 0.89);
            }
            if step == 8 {
                assert!(flash.light() < 1.);
            }
            if step > 23 {
                assert_eq!(pitch, 0.);
            }
            if step <= 72 {
                assert_eq!(flash.0[0].muzzle, start);
            }
        }
        assert!(peak > 0.044 && peak < 0.055);
        assert!(flash.0.is_empty());
        assert_eq!(Stroke::new(flash.age()).lift, 0.);
    }
}
