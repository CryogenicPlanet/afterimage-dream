//! Contact tools share a timed stroke. The handle and both hands follow the
//! fitted head. The impact samples what is under the reticle on that tick,
//! so turning away, stepping back and moving targets all matter.
use super::*;
use glam::Quat;

const CONTACT: f32 = 9. * DT;
pub(super) const PERIOD: f32 = 28. * DT;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Style {
    Sweep,
    Chop,
    Thrust,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Stroke {
    style: Style,
    pub power: f32,
    pub action: Option<String>,
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Stroke {
    pub(super) fn direction(&self, forward: Vec3) -> Vec3 {
        match self.style {
            // When looking down at a ball send it across the ground.
            // Use the ray after portal traversal, in the receiver's frame.
            Style::Sweep => forward.with_y(0.).try_normalize().unwrap_or(forward),
            Style::Chop => (forward - Vec3::Y * 0.55).normalize(),
            Style::Thrust => forward,
        }
    }

    pub(super) fn grip(&self, rest: Mat4, tip: Vec3, distance: f32, elapsed: f32) -> (Mat4, Vec3) {
        if elapsed <= 0. || elapsed >= PERIOD {
            return (rest, Vec3::ZERO);
        }
        // Raise the head, accelerate into contact, carry past and recover.
        // Time here is the layer's clock, including slow motion and pause.
        let load = (elapsed / (CONTACT * 0.48)).min(1.);
        let drive = ((elapsed / CONTACT - 0.48) / 0.52).clamp(0., 1.);
        let through = ((elapsed - CONTACT) / (6. * DT)).clamp(0., 1.);
        let settle = ease((elapsed - CONTACT - 6. * DT) / (PERIOD - CONTACT - 6. * DT));
        let wind = ease(load) * (1. - drive * drive);
        let finish = 1. - (1. - through).powi(3);
        // The grip only extends on the drive. Use the same smooth arc
        // across the first and last frames even if the aim changes.
        let meet = drive * drive;
        let (pre, post, shoulder) = match self.style {
            Style::Sweep => (
                vec3(0.24, -0.65, -0.37),
                vec3(0.12, 0.44, 0.41),
                vec3(0.16, -0.16, 0.),
            ),
            Style::Chop => (
                vec3(0.71, -0.12, -0.28),
                vec3(-0.38, 0.07, 0.15),
                vec3(0.14, -0.08, 0.),
            ),
            Style::Thrust => (
                vec3(-0.10, -0.09, -0.23),
                vec3(0.03, 0.06, 0.12),
                vec3(0.10, -0.10, 0.),
            ),
        };
        let base = rest.w_axis.truncate();
        let pull = base + vec3(0.036, 0.038, 0.115);
        let contact = Vec3::NEG_Z * (distance - 0.028).max(0.22);
        // A nearby surface needs a bent arm and a shaft angled across
        // the body. Never let the grip invert and cross through the eye.
        // With a long handle at point-blank range a fixed grip would
        // pull both shoulders out of their sockets. Slide forward during
        // the drive, keeping the wrist inside a 60 cm lateral envelope.
        let length = (0.6f32).hypot((-contact.z - 0.26).max(0.));
        let short = tip.clamp_length_max(length);
        let slide = (tip - short) * (meet * (1. - settle));
        let tip = short;
        let reach = ((-contact.z - 0.26) / tip.length()).clamp(0.03, 1.);
        let elbow = shoulder.normalize()
            * (tip.length() * (1. - reach * reach).sqrt()).max(shoulder.length());
        let toward = (Vec3::NEG_Z * (tip.length() * reach) - elbow).normalize();
        let align = Quat::from_rotation_arc(tip.normalize(), toward);
        let mut target = contact - align * tip;
        target.z = target.z.min(-0.19);
        let carry = match self.style {
            Style::Thrust => vec3(-0.025, 0., 0.055),
            Style::Sweep => vec3(-0.125, 0.025, 0.038),
            Style::Chop => vec3(-0.028, -0.086, 0.066),
        };
        let arc = pre * wind + post * finish;
        let neutral = Quat::from_mat4(&rest);
        let turn =
            Quat::from_euler(glam::EulerRot::YXZ, arc.y, arc.x, arc.z) * neutral.slerp(align, meet);
        let weight = ease(load) * (1. - settle);
        let rot = neutral.slerp(turn, weight);
        let grip = base.lerp(pull.lerp(target, meet) + carry * finish, weight);
        (
            Mat4::from_rotation_translation(rot, grip - rot * slide),
            slide,
        )
    }
}

impl Device {
    pub(super) fn stroke(&self) -> Option<&Stroke> {
        if let Use::Swing { stroke } = &self.rule {
            Some(stroke)
        } else {
            None
        }
    }

    pub(super) fn reach(&self) -> f32 {
        // Leave room for the support hand. A long item reaches farther
        // by its length ahead of the grip, never by extending a sleeve.
        self.tip.length().min(1.45) + 0.55
    }
}

impl Equipment {
    pub(crate) fn swings(&self) -> bool {
        self.device
            .as_ref()
            .is_some_and(|device| device.stroke().is_some())
    }
}

#[derive(Clone, Copy)]
pub(super) struct Motion {
    pub depth: f32,
    sampled_at: f32,
    pending: bool,
    pub(super) silent_impact: bool,
}

impl Motion {
    pub(super) fn sample(self, time: f32, remaining: f32) -> f32 {
        // The renderer presents a fraction of a 60 Hz dream tick ahead.
        // The actual hit, sound and callback stay on the simulation clock.
        PERIOD - remaining + (time - self.sampled_at).clamp(0., DT)
    }
}

impl Equipment {
    pub(crate) fn swing_sound(&self) -> Option<(u32, bool)> {
        let motion = self.motion?;
        (PERIOD - self.next_use + 1e-5 >= 4. * DT)
            .then_some((self.activations, !motion.pending && self.struck && !motion.silent_impact))
    }
}

impl Game {
    pub(super) fn begin_swing(&mut self) {
        let d = self.equipment.device.as_ref().expect("striking tool");
        let (_, depth) = self.stroke_sight(d);
        self.equipment.motion = Some(Motion {
            depth,
            sampled_at: self.time(),
            pending: true,
            silent_impact: false,
        });
        self.equipment.action_sound = false;
        self.equipment.next_use = PERIOD;
        self.equipment.recoil = 1.;
        self.equipment.struck = false;
    }

    fn stroke_sight(&self, d: &Device) -> (Sight, f32) {
        let (sight, target) = self.aimed_contact(d.reach());
        let eye = self.player_camera().lens().w_axis.truncate();
        let mut depth = target.distance(eye).min(d.reach());
        if d.stroke().is_some_and(|s| s.action.is_none())
            && let Some(apparent) = self.translucent_strike_apparent(d.reach())
        {
            depth = apparent.distance(eye).min(d.reach());
        }
        (sight, depth)
    }

    pub(super) fn advance_swing(&mut self) {
        let Some(mut motion) = self.equipment.motion else {
            return;
        };
        if self.equipment.next_use <= 0. {
            self.equipment.motion = None;
            return;
        }
        motion.sampled_at = self.time();
        if !motion.pending {
            self.equipment.motion = Some(motion);
            return;
        }
        let elapsed = PERIOD - self.equipment.next_use;
        let d = self.equipment.device.as_ref().expect("striking tool");
        let (sight, depth) = self.stroke_sight(d);
        // Soften aim changes across edges during the backswing. Follow the
        // real target all the way into contact, including moving bodies.
        let fraction = (elapsed / CONTACT).powi(4);
        motion.depth += (depth - motion.depth) * (0.28 + 0.72 * fraction).min(1.);
        motion.pending = elapsed + 1e-5 < CONTACT;
        self.equipment.motion = Some(motion);
        if !motion.pending && self.equipment.ready() && self.r.outcome == 0 {
            self.resolve_tool(sight, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_hands_move_up_the_shaft_for_very_close_targets() {
        let rest = Mat4::from_translation(vec3(0.2, -0.13, -0.5));
        for style in [Style::Sweep, Style::Thrust, Style::Chop] {
            let s = Stroke {
                style,
                power: 1.,
                action: None,
            };
            for length in [0.45, 0.9, 1.35] {
                let tip = Vec3::NEG_Z * length;
                for distance in [0.31, 0.48, 0.63, 0.8, length + 0.50] {
                    let (m, slide) = s.grip(rest, tip, distance, CONTACT);
                    let wrist = m.transform_point3(slide);
                    assert!(
                        wrist.truncate().length() <= 0.605 && wrist.z <= -0.18,
                        "{wrist:?}"
                    );
                    let end = m.transform_point3(tip);
                    assert!(
                        end.distance(Vec3::NEG_Z * distance) < 0.065,
                        "{end:?} at {distance}, {length}"
                    );
                    let (_, slide) = s.grip(rest, tip, distance, 4. * DT);
                    assert_eq!(slide, Vec3::ZERO);
                }
            }
        }
    }
}
