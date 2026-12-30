//! One pressure event shared by direct creation, timed edits and impacts.
//! The opening has already been cut and committed by breach::prepare_fractures.
use super::*;
use crate::life::Effect;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Wave {
    x: f32,
    y: f32,
    z: f32,
    normal: Option<Point>,
    radius: f32,
    force: f32,
    #[serde(skip)]
    pub fractured: bool,
}
impl Wave {
    pub fn point(&self) -> Vec3 {
        vec3(self.x, self.y, self.z)
    }
    pub fn cut_radius(&self) -> f32 {
        (0.58 * self.radius * self.force.sqrt()).clamp(0.08, 8.)
    }
    pub fn valid(&self) -> bool {
        self.point().is_finite()
            && self.point().abs().max_element() <= 256.
            && self
                .normal
                .is_none_or(|n| n.p().is_finite() && n.p().length_squared() <= 1.01)
            && (0.25..=12.).contains(&self.radius)
            && (0.05..=3.).contains(&self.force)
    }
}

pub(crate) struct Burst {
    pub id: u64,
    pub at: Vec3,
    pub normal: Vec3,
    pub radius: f32,
    pub age: f32,
    pub fractured: bool,
    pub furniture: bool,
    /// First shattered glass in this pulse. Spatialise once at the receiver.
    pub glass: Option<Vec3>,
    pub pressure: f32,
}

impl Game {
    /// Test pressure along the open span only. The initiating face and the
    /// receiver are allowed to be endpoints, but a closed door shields people.
    fn pressure_path(&self, a: Vec3, b: Vec3) -> bool {
        self.pressure_to(a, b, None)
    }
    pub(crate) fn pressure_to(
        &self,
        a: Vec3,
        b: Vec3,
        receiver: Option<(crate::geometry::Shape, usize)>,
    ) -> bool {
        let len = a.distance(b);
        if len < 0.045 {
            return true;
        }
        let u = (b - a) / len;
        let from = a + u * 0.018;
        let to = b - u * 0.018;
        self.nav.direct(from, to)
            && self
                .hotel
                .surface_except(from, u, len - 0.036, receiver)
                .is_none()
            && self.fleet.surface_hit(from, u, len - 0.036).is_none()
    }

    pub(crate) fn detonate(&mut self, w: Wave, facts: &mut Changes) {
        let center = w.point();
        let n = w.normal.map_or(Vec3::ZERO, Point::p).normalize_or_zero();
        let source = center + n * 0.036;
        let pressure = |p: Vec3| w.force * (1. - source.distance(p) / w.radius).clamp(0., 1.);
        let moved = self
            .world
            .push_loose(source, w.radius, 136. * w.force, |at| {
                self.pressure_path(source, at)
            });
        let tips: Vec<_> = self
            .world
            .stands
            .iter()
            .filter(|s| s.upright)
            .filter_map(|s| {
                let p = xz(s.prop.at(), 0.95);
                (pressure(p) > 0.09 && self.pressure_path(source, p)).then_some(s.prop.at())
            })
            .collect();
        let mut tipped = false;
        for p in tips {
            tipped |= self.world.tip(
                p,
                Some((p - center.xz()).normalize_or(glam::Vec2::X)),
                self.mood.gravity,
            );
        }
        if tipped {
            self.replan();
        }
        let chairs = self.scatter_chairs(source, pressure);
        let service = self.scatter_service(source, w.radius, w.force);
        let burst = Burst {
            id: self.world.flight.serial.wrapping_add(1),
            at: center,
            normal: n.normalize_or(Vec3::Y),
            radius: w.radius,
            age: 0.,
            fractured: w.fractured,
            furniture: chairs || tipped || service.clatter,
            glass: service.glass,
            pressure: w.force,
        };
        self.startle_at(center, true);
        facts.at(
            center.xz(),
            w.radius,
            if w.fractured {
                "The blast tears through the wall."
            } else if burst.glass.is_some() {
                "Glass shatters on the table."
            } else if moved > 0 || tipped || chairs || service.changed {
                "The blast scatters nearby objects."
            } else {
                "A blast shakes the room."
            }
            .into(),
        );
        facts.lasting(Impact::Impossible);

        for i in 0..self.people.len() {
            if !self.alive(i) {
                continue;
            }
            let at = self.people[i].cloth();
            let power = pressure(at);
            if power <= 0.21 || !self.pressure_path(source, at) {
                continue;
            }
            if self.affect(i, Effect::Kill, facts).is_ok() {
                let push = (at - source).normalize_or(n.normalize_or(Vec3::Z));
                self.strike_person(i, push, at, 0.45 + power * 1.5);
            }
        }
        let f = &mut self.world.flight;
        f.serial = burst.id;
        if f.bursts.len() >= 6 {
            f.bursts.remove(0);
        }
        f.bursts.push(burst);
    }
}
