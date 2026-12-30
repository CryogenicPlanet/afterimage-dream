//! Translation for the live first-person view. Simulation, aim and staged
//! exposures keep their original camera, including the original stride clock.
use super::{Camera, DT, Game, xz};
use glam::{Vec3, Vec3Swizzles};
use std::f32::consts::TAU;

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

    pub(crate) fn speed(self, sprint: bool) -> f32 {
        if self.0 > 0. {
            1.25
        } else if sprint {
            5.6
        } else {
            2.75
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct Footsteps {
    source: Option<Vec3>,
    previous: Vec3,
    current: Vec3,
    phase: f32,
    amplitude: f32,
    compression: f32,
    impact: f32,
}

impl Footsteps {
    pub(crate) fn cut(&mut self, camera: Camera, eye: f32) {
        let at = xz(camera.p, eye);
        *self = Self {
            source: Some(xz(camera.p, camera.eye)),
            previous: at,
            current: at,
            ..Default::default()
        };
    }

    pub(crate) fn step(
        &mut self,
        start: Camera,
        end: Camera,
        eye: f32,
        travel: f32,
        feet: f32,
        fall: f32,
    ) {
        if self.source != Some(xz(start.p, start.eye)) {
            self.cut(start, start.eye);
        }
        // One full sprint tick is 9.3 cm. Never draw a path across a cut.
        if start.p.distance(end.p) > 0.10 || (eye - self.current.y).abs() > 0.28 {
            self.cut(end, eye);
            return;
        }
        self.source = Some(xz(end.p, end.eye));
        self.previous = self.current;
        self.current = xz(end.p, eye);
        if feet > 0. {
            self.amplitude = 0.;
            self.impact = 0.;
            self.compression = 0.;
            return;
        }

        // Longer steps at speed. Integrating actual ground distance keeps
        // the phase continuous through acceleration, sliding and stopping.
        let speed = travel / DT;
        let length = 0.64 + 0.21 * speed; // 2.26 Hz walk, 3.08 Hz sprint
        self.phase = (self.phase + TAU * travel / length) % TAU;
        let target = (0.0032 * speed).min(0.012);
        self.amplitude += (target - self.amplitude) * (1. - (-14. * DT).exp());
        if self.amplitude < 1e-6 {
            self.amplitude = 0.;
        }

        // A critically damped impulse, with a single low point after contact.
        if fall > 0.65 {
            self.impact = (fall - 0.65).min(4.) * 0.17;
        }
        let decay = (-17. * DT).exp();
        self.impact *= decay;
        self.compression = self.compression * decay + self.impact * DT;
        if self.compression < 1e-6 {
            self.impact = 0.;
            self.compression = 0.;
        }
        self.current.y += self.amplitude * self.phase.sin() - self.compression;
    }

    fn present(&self, mut camera: Camera, fraction: f32) -> Camera {
        // An edit or explicit camera placement between ticks is a cut.
        if self.source == Some(xz(camera.p, camera.eye)) {
            // Difference form is bit-stable at rest, even at fractional rates.
            let at = self.previous + (self.current - self.previous) * fraction;
            camera.p = at.xz();
            camera.eye = at.y;
        }
        camera
    }
}

impl Game {
    pub(crate) fn cut_camera(&mut self) {
        self.optics = Default::default();
        self.footsteps = Footsteps::default();
        if let Some(e) = &mut self.excursion {
            e.footsteps = Footsteps::default();
        }
    }

    pub(crate) fn player_camera(&self) -> Camera {
        // Resolve the feet before contact lag or an eye-height change will
        // be mistaken for a camera cut throughout the shove.
        let view = self.viewpoint();
        let camera = match &self.excursion {
            Some(e) if e.detached() => view,
            trip => {
                let f = self.step_fraction as f32;
                let track = trip.as_ref().map_or(&self.footsteps, |e| &e.footsteps);
                self.unrest
                    .hit_view(track.present(view, f), self.time() + f * DT)
            }
        };
        self.world
            .flight
            .aftershock(self.equipment.report.present(camera))
    }
}
