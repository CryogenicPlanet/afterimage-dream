//! A trigger describes a release of energy, independent of the name and mesh.
//! The same pulse drives attached flame, room light, hand and camera recovery.
//! Ejected gas keeps its original world-space position after switching tools.
use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Exhaust {
    Powder,
    Jet,
    Arc(u32),
    Air,
}

#[derive(Clone, Copy)]
pub(crate) struct Pulse {
    pub owner: u64,
    pub exhaust: Exhaust,
    pub impulse: f32,
}
impl Pulse {
    pub const PISTOL: Self = Self {
        owner: 0,
        exhaust: Exhaust::Powder,
        impulse: 1.,
    };
    pub fn projectile(owner: u64, trail: &str, speed: f32, radius: f32, rgb: u32) -> Self {
        // A larger, faster payload gives more kick. The exhaust carries
        // momentum of its own. No dependence on size of decorative meshes.
        let load = (speed / 20. * (radius / 0.055).powi(2))
            .sqrt()
            .clamp(0.25, 1.6);
        let (exhaust, impulse) = match trail {
            "jet" => (Exhaust::Jet, 0.88 + 0.58 * load),
            "orb" => (Exhaust::Arc(rgb), 0.14 + 0.24 * load),
            _ => (Exhaust::Air, 0.08 + 0.19 * load),
        };
        Self {
            owner,
            exhaust,
            impulse,
        }
    }
    pub(super) fn size(self) -> f32 {
        (match self.exhaust {
            Exhaust::Jet => 1.64,
            Exhaust::Powder => {
                if self.owner == 0 {
                    1.
                } else {
                    1.31
                }
            }
            Exhaust::Arc(_) => 1.27,
            Exhaust::Air => 0.,
        }) * self.impulse.sqrt()
    }
    pub(super) fn colour(self) -> [f32; 3] {
        match self.exhaust {
            Exhaust::Arc(c) => [16, 8, 0].map(|n| 0.26 + 0.92 * ((c >> n) & 255) as f32 / 255.),
            _ => [1., 0.73, 0.61],
        }
    }
    fn clock(self, t: f32) -> f32 {
        match self.exhaust {
            Exhaust::Jet => t * 0.72,
            Exhaust::Arc(_) => t * 0.53,
            _ => t,
        }
    }
}

// Impulse response of the braced stock. Axial compression is critically
// damped. Rotation has a small overshoot. Sum every still-live impulse, so
// firing again before recovery continues from the exact current pose.
fn spring(t: f32) -> (f32, f32) {
    let u = t * 23.;
    let ram = u * (1. - u).exp();
    let lift = 2.12 * (-10.8 * t).exp() * (13.5 * t).sin();
    (ram, lift)
}

impl Reports {
    pub(crate) fn kick(&self, id: u64) -> glam::Mat4 {
        let mut push = 0.;
        let mut lift = 0.;
        let mut side = 0.;
        for shot in &self.0 {
            if shot.pulse.owner != id || shot.t >= 0.64 {
                continue;
            }
            let drive = shot.pulse.impulse * (1. - ease(0.47, 0.64, shot.t));
            let (ram, rise) = spring(shot.t);
            push += drive * ram;
            lift += drive * rise;
            side += drive * rise * (hash(shot.seed + 98) - 0.68);
        }
        let rotation = Quat::from_euler(
            EulerRot::YXZ,
            0.049 * side.clamp(-1.2, 1.2),
            0.151 * lift.clamp(-0.5, 1.82),
            -0.067 * lift.clamp(-0.5, 1.75),
        );
        glam::Mat4::from_rotation_translation(
            rotation,
            vec3(0.004 * push, 0.012 * lift, 0.067 * push.min(1.84)),
        )
    }
    pub(super) fn reaction(&self, mut camera: Camera) -> Camera {
        // Simulation time, never presentation frame count. This also
        // moves the ray for later shots. Raw aim input is left untouched.
        let mut rot = Vec3::ZERO;
        for shot in &self.0 {
            let t = shot.t;
            if t >= 0.61 {
                continue;
            }
            let rise = ease(0.009, 0.057, t) * (1. - ease(0.066, 0.266, t));
            let rebound = ease(0.166, 0.239, t) * (1. - ease(0.247, 0.361, t));
            let lateral = if shot.pulse.owner == 0 {
                -0.0056
            } else {
                0.019 * (hash(shot.seed + 98) - 0.63)
            };
            // The shoulder takes longer than the wrist to unload.
            // A rapid second discharge adds to the first, then relaxes.
            let load = if shot.pulse.owner != 0 && shot.pulse.exhaust == Exhaust::Powder {
                ease(0.017, 0.126, t) * (1. - ease(0.138, 0.61, t))
            } else {
                0.
            };
            rot += vec3(
                0.050 * rise - 0.006 * rebound + 0.016 * load,
                lateral * (rise + 0.34 * load),
                0.012 * (rise - rebound * 0.51),
            ) * shot.pulse.impulse;
        }
        camera.pitch += rot.x.clamp(-0.038, 0.173);
        camera.yaw += rot.y.clamp(-0.052, 0.052);
        camera.roll += rot.z.clamp(-0.031, 0.044);
        camera
    }
    pub(crate) fn emission(&self, id: u64) -> Option<Pulse> {
        self.0
            .last()
            .filter(|shot| shot.pulse.owner == id && shot.t < 0.65)
            .map(|s| s.pulse)
    }
    pub(crate) fn spectrum(&self, id: u64) -> Vec3 {
        match self.emission(id) {
            Some(pulse) if matches!(pulse.exhaust, Exhaust::Arc(_)) => {
                Vec3::from_array(pulse.colour())
            }
            _ => vec3(1., 0.57, 0.226),
        }
    }
    pub(crate) fn illuminate(&self, id: u64) -> f32 {
        let Some(pulse) = self.emission(id) else {
            return 0.;
        };
        let t = pulse.clock(self.age());
        pulse.size() * (12. * (1. - ease(0.032, 0.064, t)) + 2.4 * (1. - ease(0.032, 0.105, t)))
    }
    pub(crate) fn vent(&self, b: &mut Batch, pose: glam::Mat4, owner: u64) {
        let Some(pulse) = self.emission(owner) else {
            return;
        };
        if pulse.size() == 0. {
            return;
        }
        let scale = glam::Mat4::from_scale(Vec3::splat(pulse.size()));
        let source = pose * scale;
        let age = pulse.clock(self.age());
        let seed = self.0.last().unwrap().seed / 313;
        vent(
            b,
            source,
            age,
            seed,
            pulse.colour(),
            matches!(pulse.exhaust, Exhaust::Arc(_)),
        );
    }
}
