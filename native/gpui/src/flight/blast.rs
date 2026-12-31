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
    /// Offset a pressure origin slightly off its contact face without ever
    /// stepping across a portal plane into unrelated space behind the door.
    pub(crate) fn pressure_origin(&self, at: Vec3, normal: Vec3) -> Vec3 {
        if normal == Vec3::ZERO {
            return at;
        }
        let shifted = at + normal * 0.036;
        if let Some((_, c)) =
            crate::portal::nearest(&self.mood.environment.portals, at, shifted, 0., 0.)
        {
            return at + (shifted - at) * (c.t * 0.5);
        }
        if !self.nav.direct(at, shifted) {
            return at;
        }
        shifted
    }

    pub(crate) fn portal_links_in_range(
        &self,
        source: Vec3,
        radius: f32,
    ) -> Vec<crate::portal::Link> {
        self.mood
            .environment
            .portals
            .iter()
            .flat_map(crate::portal::Pair::links)
            .filter(|link| {
                let d = link.entry.distance(source.xz()).abs();
                d > 1e-5 && d < radius
            })
            .collect()
    }

    pub(crate) fn push_loose_connected(&self, field: Push, peak: f32) -> usize {
        let hit = std::cell::RefCell::new(Vec::new());
        let mut count = self.world.push_loose(field, peak, |at, id| {
            let ok = field.exposed(self, at, None, None, Some(id));
            if ok {
                hit.borrow_mut().push(id);
            }
            ok
        });
        for link in self.portal_links_in_range(field.source, field.radius) {
            let mapped = field.mapped(link);
            count += self.world.push_loose(mapped, peak, |at, id| {
                if hit.borrow().contains(&id) {
                    return false;
                }
                let ok = field.exposed_through_portal(self, link, mapped, at, id);
                if ok {
                    hit.borrow_mut().push(id);
                }
                ok
            });
        }
        count
    }

    /// Test pressure along the open span only. The initiating face and the
    /// receiver are allowed to be endpoints, but a closed door or portal plane
    /// shields anything physically behind it.
    fn pressure_path(&self, a: Vec3, b: Vec3) -> bool {
        self.pressure_to(a, b, None, false)
    }
    /// A `directed` push stops at a table. A pressure wave goes over and under
    /// it, and through the flowers.
    pub(crate) fn pressure_to(
        &self,
        a: Vec3,
        b: Vec3,
        receiver: Option<(crate::geometry::Shape, usize)>,
        directed: bool,
    ) -> bool {
        if !self.nav.direct(a, b)
            || crate::portal::nearest(&self.mood.environment.portals, a, b, 0., 0.).is_some()
        {
            return false;
        }
        let len = a.distance(b);
        if len < 0.045 {
            return true;
        }
        let u = (b - a) / len;
        let from = a + u * 0.018;
        self.hotel
            .surface_where(from, u, len - 0.036, |_, draw| {
                let table = matches!(draw.0, crate::geometry::Shape::Recipe("table", ..));
                receiver != Some(draw) && (directed || !table)
            })
            .is_none()
            && self.fleet.surface_hit(from, u, len - 0.036).is_none()
    }

    pub(crate) fn detonate(&mut self, w: Wave, facts: &mut Changes) {
        let center = w.point();
        let n = w.normal.map_or(Vec3::ZERO, Point::p).normalize_or_zero();
        let source = self.pressure_origin(center, n);
        let field = Push::radial(source, w.radius, w.force);
        let moved = self.push_loose_connected(field, 136.);
        let tips: Vec<_> = self
            .world
            .stands
            .iter()
            .filter(|s| s.upright)
            .filter_map(|s| {
                let p = xz(s.prop.at(), 0.95);
                (field.strength(p) > 0.09 && self.pressure_path(source, p)).then_some(s.prop.at())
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
        let chairs = self.scatter_chairs(field, false).is_some();
        let service = self.scatter_service(source, w.radius, w.force);
        self.maybe_breach_safe(&[center.xz()], false, facts);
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
        self.startle_blast(center, w.radius);
        self.scorch(center, w.radius, w.force);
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
            let power = field.strength(at);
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
