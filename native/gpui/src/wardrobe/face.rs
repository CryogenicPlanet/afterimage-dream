//! What a face shows. Fear, anger, joy and attention have a pose each. The game
//! says how much of each a guest feels, and a quarter of a second blends them.
use super::{Motion, PALETTE, Rig};
use glam::{Mat4, Vec3, vec3};

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Face {
    pub fear: f32,
    pub anger: f32,
    pub joy: f32,
    pub heed: f32,
}

impl Face {
    pub(crate) fn ease(&mut self, goal: Face, dt: f32) {
        let k = 1. - (-dt / 0.09).exp();
        self.fear += (goal.fear - self.fear) * k;
        self.anger += (goal.anger - self.anger) * k;
        self.joy += (goal.joy - self.joy) * k;
        self.heed += (goal.heed - self.heed) * k;
    }

    /// Share of a face that is free to go on resting, smiling and talking.
    pub(crate) fn calm(&self) -> f32 {
        (1. - self.fear.max(self.anger)).max(0.)
    }

    /// How far the upper lids come down on top of where they rest. Fright
    /// pulls them clear of the iris.
    pub(super) fn lid(&self) -> f32 {
        0.15 * self.anger + 0.05 * self.joy - 0.13 * self.fear - 0.025 * self.heed * self.calm()
    }
}

impl Motion {
    /// Hand the brows to `expression` in people.wgsl, which bends the skin and
    /// the hairs together. A spare row of the brow's own matrix carries them,
    /// so nothing may multiply the palette after this.
    pub(crate) fn send_face(&self, palette: &mut [Mat4; PALETTE]) {
        let f = &self.face;
        let awake = (1. - self.collapse).max(0.);
        let brow = &mut palette[35];
        brow.x_axis.w = f.anger * awake;
        brow.y_axis.w = (f.fear + 0.22 * f.heed * f.calm()) * awake;
    }
}

impl Rig<'_> {
    /// Corners of the mouth and the jaw. `effort` bares the teeth.
    pub(super) fn show_face(&mut self, m: &Motion, smile: f32, vowel: f32) {
        let f = &m.face;
        let effort = (1.6 * m.swing.abs()).min(1.).max(m.shove) * f.anger;
        let sour = (0.75 * f.fear).max(f.anger) * (1. - effort);
        for (cheek, side) in [(36, 1.), (37, -1.)] {
            self.offset[cheek] = vec3(side * 0.0061, 0.0165, -0.005) * smile
                + vec3(
                    side * (0.0045 * f.fear - 0.0010 * f.anger),
                    -0.0060,
                    -0.0015,
                ) * sour
                + vec3(side * 0.0050, 0.0080, -0.003) * effort;
        }
        let open = vowel.max(0.52 * f.fear).max(0.42 * effort);
        self.offset[38] = vec3(0., -0.012, -0.007) * open + Vec3::Y * 0.0012 * sour * (1. - open);
    }
}
