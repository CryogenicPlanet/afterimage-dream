//! Pick up the same simulated object that the player is looking at.
//! A damped pull supplies velocity, never transforms. The object can still
//! hit a door, knock over a glass or be knocked out of reach.
use super::Loose;
use crate::{
    contact::Hit,
    data::xz,
    game::{DT, Game, Mode},
    stage::Camera,
};
use glam::{Mat3, Mat4, Quat, Vec3, vec3};

const REACH: f32 = 2.35;
#[derive(Clone, Copy)]
pub(super) struct Grip {
    pub(super) id: i32,
    crossings: u32,
    obstructed: u8,
}

impl Loose {
    fn grip_radius(&self) -> f32 {
        let (_, half, sphere, _) = self.geometry();
        sphere.unwrap_or_else(|| half.length())
    }
}

impl Game {
    fn can_pick(&self) -> bool {
        self.started && self.r.outcome == 0 && self.mode == Mode::Play && self.excursion.is_none()
    }
    /// The middle of the carried thing and half its size, from the eyes and
    /// turned with the look.
    pub(crate) fn carried(&self, eye: Camera) -> Option<(Vec3, Vec3)> {
        let grip = self.world.grip?;
        let body = self.world.bodies.iter().find(|b| b.id == grip.id)?;
        let look = Quat::from_rotation_y(-eye.yaw);
        let (_, half, sphere, _) = body.geometry();
        let axes = Mat3::from_quat(look) * Mat3::from_mat4(body.pose);
        let half = sphere.map_or_else(
            || axes.x_axis.abs() * half.x + axes.y_axis.abs() * half.y + axes.z_axis.abs() * half.z,
            Vec3::splat,
        );
        Some((look * (body.center() - xz(eye.p, eye.eye)), half))
    }
    pub(crate) fn carrying(&self) -> bool {
        self.world.grip.is_some()
    }
    pub(crate) fn trigger_ready(&self) -> bool {
        (self.carrying() && self.can_pick()) || self.equipment.ready()
    }
    pub(crate) fn toggle_item(&mut self) {
        if self.carrying() && self.equipment.name().is_none() {
            self.release_grip();
            return;
        }
        self.release_grip();
        if self.equipment.ready() {
            self.lower_optics();
        }
        self.equipment.toggle();
    }
    pub(crate) fn release_grip(&mut self) {
        self.world.grip = None;
    }
    fn pick_target(&self) -> Option<&Loose> {
        if !self.can_pick() || self.world.bodies.is_empty() {
            return None;
        }
        let lens = self.player_camera().lens();
        let eye = lens.w_axis.truncate();
        let ray = -lens.z_axis.truncate();
        // Avoid a full room raycast for the HUD unless some loose prop
        // projects into reach of the reticle.
        if !self.world.bodies.iter().any(|b| {
            let d = b.center() - eye;
            if d.length_squared() > (REACH + 0.75).powi(2) {
                return false;
            }
            let r = b.grip_radius();
            r <= 0.75
                && (d - ray * d.dot(ray).clamp(0., REACH)).length_squared() <= (r + 0.02).powi(2)
        }) {
            return None;
        }
        let Hit::Body(target) = self.raycast(eye, ray, REACH, true)?.contact else {
            return None;
        };
        self.world
            .bodies
            .iter()
            .find(|b| b.id == target.key && b.grip_radius() <= 0.75)
    }
    pub(crate) fn grip_hint(&self) -> Option<String> {
        if !self.can_pick() {
            return None;
        }
        if self.carrying() {
            return Some("Q   Drop      Click or V   Throw".into());
        }
        let body = self.pick_target()?;
        Some(format!("Q   Pick up {}", body.prop.name()))
    }
    pub(crate) fn toggle_grip(&mut self) -> bool {
        if !self.can_pick() {
            return false;
        }
        if self.world.grip.take().is_some() {
            return true;
        }
        let Some(body) = self.pick_target() else {
            return false;
        };
        self.take_body(body.id);
        true
    }
    /// Where something new appears in the hands. Things are placed by their
    /// base.
    pub(crate) fn grip_site(&self) -> Vec3 {
        let mut at = self.arms_reach(0.12);
        at.y = (at.y - 0.12).max(self.feet + 0.06);
        at
    }
    pub(crate) fn check_grip(&self, next: &crate::data::Mood, slot: usize) -> anyhow::Result<()> {
        let prop = next
            .props
            .get(slot)
            .ok_or_else(|| anyhow::anyhow!("That object is gone."))?;
        let mut removed = None;
        if let Some(grip) = self.world.grip
            && let Some(held) = self.world.bodies.iter().find(|b| b.id == grip.id)
        {
            anyhow::ensure!(
                !held.persistent
                    && !next
                        .props
                        .iter()
                        .any(|p| std::sync::Arc::ptr_eq(&p.instance, &held.prop.instance)),
                "Press Q to drop what you're holding first."
            );
            // The previous object is disappearing in this edit. Walls,
            // people and the rest of the loose bodies behind it still count.
            removed = Some(held.id);
        }
        let at = crate::data::xz(prop.at(), prop.finish.lift.unwrap_or_default());
        anyhow::ensure!(
            self.excursion.is_none()
                && prop.loose.is_some()
                && at.distance(self.grip_site()) < 0.03
                && !self
                    .mood
                    .props
                    .iter()
                    .any(|p| std::sync::Arc::ptr_eq(&prop.instance, &p.instance)),
            "Use holdHere for a new throwable in this room. Q picks up an existing prop."
        );
        let eye = self.player_camera().lens().w_axis.truncate();
        let d = at + Vec3::Y * 0.12 - eye;
        anyhow::ensure!(
            self.raycast_except_body(eye, d.normalize(), d.length(), true, removed)
                .is_none(),
            "Leave clear space in front of you for the object."
        );
        Ok(())
    }
    pub(crate) fn grip_new_body(&mut self, slot: usize) -> bool {
        let Some(p) = self.mood.props.get(slot) else {
            return false;
        };
        let Some(body) = self
            .world
            .bodies
            .iter()
            .find(|b| std::sync::Arc::ptr_eq(&b.prop.instance, &p.instance))
        else {
            return false;
        };
        self.take_body(body.id);
        true
    }
    fn take_body(&mut self, id: i32) {
        self.release_trigger();
        if self.equipment.ready() {
            self.equipment.toggle()
        }
        self.world.grip = Some(Grip {
            id,
            crossings: self.crossings,
            obstructed: 0,
        });
    }
    fn grip_line(&self, lens: Mat4, grip: Grip, center: Vec3) -> bool {
        let eye = lens.w_axis.truncate();
        let d = center - eye;
        // Legal for an open mesh to have no facet on its centre line.
        d.length_squared() < 0.0001
            || self
                .raycast(eye, d.normalize(), d.length(), true)
                .is_none_or(|hit| matches!(hit.contact, Hit::Body(anchor) if anchor.key==grip.id))
    }
    /// Close enough for both hands, and below the line of sight. A look up or
    /// down raises or lowers it and never pushes it into the chest.
    fn arms_reach(&self, radius: f32) -> Vec3 {
        let camera = self.player_camera();
        // One palm holds something small off to its own side.
        let both = ((radius - 0.09) / 0.06).clamp(0., 1.);
        let at = vec3(
            0.17 * (1. - both),
            -0.25 - 0.2 * radius + 0.4 * camera.pitch.sin().max(-0.6),
            -0.40 - 0.72 * radius,
        );
        xz(camera.p, camera.eye) + Quat::from_rotation_y(camera.yaw) * at
    }
    pub(super) fn pull_grip(&mut self) {
        let Some(mut grip) = self.world.grip.take() else {
            return;
        };
        if self.excursion.is_some()
            || self.r.outcome != 0
            || self.crossings != grip.crossings
            || self.equipment.ready()
        {
            return;
        }
        let Some(body) = self.world.bodies.iter().find(|b| b.id == grip.id) else {
            return;
        };
        let lens = self.player_camera().lens();
        let pos = body.center();
        if pos.distance_squared(lens.w_axis.truncate()) > (REACH + 0.85).powi(2) {
            return;
        }
        // Never pull through an actor, a pane or a wall. Brief occlusion
        // holds no force but allows recovery from contact jitter.
        if !self.grip_line(lens, grip, pos) {
            grip.obstructed += 1;
            if grip.obstructed < 8 {
                self.world.grip = Some(grip)
            }
            return;
        }
        grip.obstructed = 0;
        let radius = body.grip_radius();
        let (_, _, _, mass) = body.geometry();
        let (v, spin) = self.world.engine.velocity(grip.id);
        let mut target = self.arms_reach(radius);
        target.y = target.y.max(self.feet + radius + 0.015);
        // Critically damped acceleration integrated implicitly, with an
        // acceleration limit. A heavy case lags behind a sharp camera turn.
        let rate = 27. / (1. + 0.065 * mass.sqrt());
        let spring = (target - pos) * rate * rate;
        let damp = (2. + rate * DT) * rate;
        let correction = ((spring - v * damp) / (1. + rate * DT).powi(2))
            .clamp_length_max(122. / (1. + 0.045 * mass));
        let dv = DT * (correction + Vec3::Y * (9.81 * self.world.gravity));
        let dw = spin * (-15. * DT).exp_m1();
        if self.world.engine.nudge(grip.id, dv, dw) {
            self.world.grip = Some(grip)
        }
    }
    pub(crate) fn throw_carried(&mut self) -> bool {
        if !self.can_pick() {
            return false;
        }
        let Some(grip) = self.world.grip.take() else {
            return false;
        };
        let Some(body) = self.world.bodies.iter().find(|b| b.id == grip.id) else {
            return false;
        };
        let lens = self.player_camera().lens();
        let origin = body.center();
        let eye = lens.w_axis.truncate();
        if self.crossings != grip.crossings
            || self.equipment.ready()
            || eye.distance(origin) > REACH + 0.85
            || !self.grip_line(lens, grip, origin)
        {
            return false;
        }
        let forward = -lens.z_axis.truncate();
        let (_, _, sphere, mass) = body.geometry();
        let size = body.grip_radius();
        let speed = (14. / (1. + 0.24 * mass.sqrt())).max(6.);
        let (v, spin) = self.world.engine.velocity(grip.id);
        // Angle inward from the hand, and high enough to be back on the line
        // of sight four metres out. Preserve part of a running start.
        let dir = (eye + forward * 5. - origin).normalize_or(forward);
        let loft = 2. * 9.81 * self.world.gravity / speed * (1. - dir.y * dir.y);
        let release = dir * speed + Vec3::Y * loft.clamp(-3., 3.) + v.clamp_length_max(3.) * 0.48;
        // Round things get a little topspin so they roll on landing. The rest
        // tumble backwards off the fingers.
        let (roll, most) = if sphere.is_some() {
            (0.28, 36.)
        } else {
            (-0.22, 7.)
        };
        let turn = Vec3::Y.cross(dir) * (speed * roll / size.max(0.07)).clamp(-most, most);
        self.world.thrown = Some((grip.id, self.time()));
        self.world.engine.nudge(
            grip.id,
            (release - v).clamp_length_max(31.),
            (turn - spin).clamp_length_max(72.),
        )
    }
}
