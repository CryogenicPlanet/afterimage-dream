//! A directed impulse transfers momentum along the incoming ray (or a
//! supplied axis). Cover and distance are evaluated at each receiver.
use super::*;
use crate::geometry::Shape;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Impulse {
    at: Point,
    normal: Option<Point>,
    direction: Point,
    force: f32,
    radius: f32,
}

impl Impulse {
    pub(super) fn point(&self) -> Vec3 {
        self.at.p()
    }

    pub(crate) fn check(&self) -> Result<()> {
        let d = self.direction.p();
        ensure!(
            self.point().is_finite()
                && self.point().abs().max_element() <= 256.
                && self.normal.is_none_or(|n| n.p().length_squared() <= 1.01)
                && (0.001..=1.01).contains(&d.length())
                && (0.05..=3.).contains(&self.force.abs())
                && (0.1..=6.).contains(&self.radius),
            "Use impulse(hit, ±strength, radius, direction) with strength .05–3, radius .1–6 m and a nonzero unit direction."
        );
        Ok(())
    }
}

impl Edit {
    pub(crate) fn force_point(&self) -> Option<Vec3> {
        match self {
            Edit::Impulse { push } => Some(push.point()),
            Edit::Blast { wave } => Some(wave.point()),
            _ => None,
        }
    }
}

/// Shared seat and place-setting response. A radial wave can tip seats
/// and break glass. A directed push skids them along a single world axis.
#[derive(Clone, Copy)]
pub(crate) struct Push {
    pub source: Vec3,
    // Keep clearance for the visibility ray out of the distance budget.
    pub ray_start: Vec3,
    pub radius: f32,
    pub force: f32,
    pub axis: Option<Vec3>,
}

impl Push {
    pub(crate) fn radial(source: Vec3, radius: f32, force: f32) -> Self {
        Self {
            source,
            ray_start: source,
            radius,
            force,
            axis: None,
        }
    }

    pub(crate) fn strength(self, p: Vec3) -> f32 {
        self.force * (1. - self.source.distance(p) / self.radius).max(0.)
    }

    pub(crate) fn reaches(self, g: &Game, p: Vec3, receiver: Option<(Shape, usize)>) -> bool {
        self.exposed(g, p, receiver, None)
    }

    fn exposed(
        self,
        g: &Game,
        p: Vec3,
        receiver: Option<(Shape, usize)>,
        stand: Option<&crate::dynamics::Stand>,
    ) -> bool {
        if !g.pressure_to(self.ray_start, p, receiver) {
            return false;
        }
        // The target may itself be a loose body. Leave its face out of
        // the open segment, but another case between us still blocks it.
        let ray = p - self.ray_start;
        if self.axis.is_none() || ray.length() < 0.045 {
            return true;
        }
        let to = p - ray.normalize() * 0.018;
        // As in raycast, the tail of the navigation list consists of
        // barriers without a render mesh. Keep those solid too.
        let fixed = g.hotel.solids.len() + g.world.stands.iter().filter(|s| s.upright).count();
        g.world.clear_impulse(self.ray_start, to, stand)
            && !g
                .nav
                .solids
                .iter()
                .skip(fixed)
                .any(|s| s.crosses(self.ray_start, to))
    }
}

impl Game {
    pub(crate) fn apply_impulse(&mut self, push: Impulse, facts: &mut Changes) -> bool {
        let axis = push.direction.p().normalize() * push.force.signum();
        let normal = push.normal.map_or(Vec3::ZERO, Point::p).normalize_or_zero();
        let field = Push {
            source: push.point(),
            ray_start: push.point() + normal * 0.036,
            radius: push.radius,
            force: push.force.abs(),
            axis: Some(axis),
        };
        let mover = self.world.flight.contact == Some(field.source)
            && self.fleet.nudge(field.source, normal, axis * field.force);
        // Jolt uses impulses in N·s. At the default density the .18 m³
        // gift starts at about 2.7 m/s from a full-strength central push.
        let loose = self
            .world
            .push_loose(field, 490., |at| field.reaches(self, at, None));
        let (dressing, tips) = self
            .world
            .push_stands(field, |at, s| field.exposed(self, at, None, Some(s)));
        let mut tipped = false;
        for at in tips {
            tipped |= self
                .world
                .tip(at, Some(axis.xz().normalize_or_zero()), self.mood.gravity);
        }
        if tipped {
            self.replan();
        }
        let seats = self.scatter_chairs(field);
        let table = self.push_service(field).changed;
        let mut guests = false;
        for i in 0..self.people.len() {
            let p = &self.people[i];
            if !self.alive(i) || p.frozen() || p.burning() || p.collapse > 0. {
                continue;
            }
            let feet = p.sight_point(0.);
            let spine = feet + Vec3::Y * (field.source.y - feet.y).clamp(0.26, 1.65);
            let at = spine + (field.source - spine).clamp_length_max(0.2);
            let strength = field.strength(at);
            if strength > 0.12 && field.reaches(self, at, None) {
                guests |= self.catch_balance(i, field.source, axis * strength);
            }
        }
        let lasting = mover || loose > 0 || dressing || tipped || guests;
        if !lasting && seats.is_none() && !table {
            return false;
        }
        let result = if table {
            "The table settings scatter."
        } else if let Some(moved) = seats {
            moved
        } else if tipped {
            "The candelabra topples."
        } else if mover {
            "The moving object changes pace."
        } else if loose > 0 || dressing {
            "Loose objects shift."
        } else {
            "A guest flinches."
        };
        facts.at(push.point().xz(), 0.25, result.into());
        if lasting {
            facts.lasting(Impact::Odd);
        } else {
            facts.impact(Impact::Odd);
        }
        true
    }
}
