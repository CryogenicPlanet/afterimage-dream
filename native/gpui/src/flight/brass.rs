//! Debris is part of the active layer. Spent cases travel independently
//! of the tool and its recoil, even when it has already been put away.
use super::{DT, Game};
use crate::{
    contact::Hit,
    geometry::{Batch, hash},
};
use glam::{Mat4, Quat, Vec3, Vec3Swizzles, vec3};

pub(super) struct Case {
    at: Vec3,
    v: Vec3,
    facing: Quat,
    spin: Vec3,
    age: f32,
    bounces: u8,
    rest: bool,
}

#[derive(Default)]
pub(crate) struct Brass {
    loose: Vec<Case>,
    pub(crate) contacts: u64,
    point: glam::Vec2,
}

impl Game {
    pub(crate) fn brass_contact(&self) -> Option<(u64, glam::Vec2)> {
        let b = &self.world.flight.brass;
        (b.contacts > 0).then_some((b.contacts, b.point))
    }
}

impl Brass {
    pub(crate) fn eject(&mut self, port: Mat4, impulse: f32, count: u32, period: f32, carry: Vec3) {
        // A little upward lift, then the case clears the right of the
        // receiver with the player's momentum. Delay until the bolt opens.
        let rand = |i: usize| hash(count as usize * 179 + i);
        let v = vec3(
            1.31 + rand(1) * 0.60,
            1.48 + rand(2) * 0.93,
            0.33 + rand(3) * 0.58,
        ) * impulse.sqrt();
        if self.loose.len() == 56 {
            self.loose.remove(0);
        }
        self.loose.push(Case {
            at: port.w_axis.truncate(),
            v: carry + port.transform_vector3(v),
            facing: Quat::from_mat4(&port),
            spin: vec3(
                15. + 35. * rand(4),
                45. + 16. * rand(5),
                -10. - 20. * rand(6),
            ),
            age: -0.23 * period.min(0.14),
            bounces: 0,
            rest: false,
        });
    }
    pub(super) fn draw(&self, b: &mut Batch) {
        if self.loose.is_empty() {
            return;
        }
        crate::hand::draw_brass(
            b,
            self.loose
                .iter()
                .filter(|a| a.age > 0.)
                .map(|a| Mat4::from_rotation_translation(a.facing, a.at)),
        );
    }
    pub(super) fn advance(&mut self, g: &Game) {
        for a in &mut self.loose {
            a.age += DT;
            if a.age <= 0. || a.rest {
                continue;
            }
            let dt = a.age.min(DT);
            let accel = Vec3::NEG_Y * (9.81 * g.mood.gravity);
            let end = a.at + (a.v + accel * (0.5 * dt)) * dt;
            a.v += accel * dt;
            a.facing = (Quat::from_scaled_axis(a.spin * dt) * a.facing).normalize();
            let (rotation, position, contact) = g.travel_fragment(a.at, end);
            a.at = position;
            a.facing = rotation * a.facing;
            a.v = rotation * a.v;
            a.spin = rotation * a.spin;
            if let Some(h) = contact {
                if matches!(h.contact, Hit::Air) {
                    a.age = 6.;
                    continue;
                }
                let n = h.normal.normalize_or(Vec3::Y);
                // Only the first hard collision rings. Subsequent contacts
                // lose tangential speed and the case tips onto its side.
                let normal = a.v.dot(n);
                if a.bounces == 0 && normal.abs() > 1.2 {
                    self.contacts = self.contacts.wrapping_add(1);
                    self.point = h.at.xz();
                }
                a.bounces += 1;
                a.at = h.at + n * 0.006;
                a.v = (a.v - n * normal) * 0.64 - n * (normal * 0.34);
                a.spin *= 0.52;
                if n.y > 0.56 && (a.bounces >= 4 || a.v.length_squared() < 0.16) {
                    let axis = a.facing * Vec3::Z;
                    let tangent = (axis - n * axis.dot(n))
                        .try_normalize()
                        .unwrap_or_else(|| n.any_orthonormal_vector());
                    a.facing = Quat::from_rotation_arc(axis, tangent) * a.facing;
                    a.rest = true;
                }
            }
        }
        self.loose.retain(|a| a.age < 5.5 && a.at.y > -32.);
    }
}

#[cfg(test)]
mod test {
    use super::*;
    #[test]
    fn only_a_cycling_receiver_drops_brass_and_it_keeps_falling_when_stowed() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        g.rule(r#"wield('Tin reed',[box("metal",[0,0,0],[.07,.09,.6])],firearm({rate:8}),{length:.7})"#,0).unwrap();
        g.press_trigger();
        g.release_trigger();
        assert_eq!(g.world.flight.brass.loose.len(), 1);
        g.rule("equip('pistol')", 0).unwrap();
        for _ in 0..135 {
            g.step_flight();
        }
        let a = &g.world.flight.brass.loose[0];
        assert!(a.bounces >= 1 && a.at.y >= 0., "case at {:?}", a.at);
        assert_eq!(g.world.flight.brass.contacts, 1);
        g.use_equipment();
        assert_eq!(g.world.flight.brass.loose.len(), 1);
        for _ in 0..216 {
            g.step_flight();
        }
        assert!(g.world.flight.brass.loose.is_empty());
    }
}
