//! A little latitude for E on a handmade switch. Never adjust a weapon ray.
//! Rank by angular gap to the live silhouette, then confirm the front-most
//! contact along the proposed ray using the same portal path as a shot.
use crate::{
    contact::{Hit, Sight},
    game::Game,
    hotel::Hotel,
    navigation::Solid,
};
use glam::{Mat4, Vec3};

pub(super) const REACH: f32 = 2.65;
const MAX_SPAN: f32 = 0.55;
const MAX_GAP: f32 = 0.11;
const MIN_COS: f32 = 0.9988; // 2.8 degrees

#[derive(Clone, Copy)]
struct Candidate {
    rank: (f32, f32),
    slot: usize,
    center: Vec3,
    edge: Vec3,
}

fn candidate(eye: Vec3, view: Vec3, slot: usize, body: Solid) -> Option<Candidate> {
    if body.size.max_element() > MAX_SPAN {
        return None;
    }
    let half = body.size * 0.5;
    let nearest = |p: Vec3| {
        let t = (p - eye).dot(view).clamp(0., REACH);
        (eye + view * t).clamp(body.center - half, body.center + half)
    };
    // Project twice to account for foreshortening along the depth axis.
    let edge = nearest(nearest(body.center)) - eye;
    let range = edge.length();
    if !(0.05..=REACH).contains(&range) || edge.cross(view).length() > MAX_GAP {
        return None;
    }
    let cosine = edge.dot(view) / range;
    (cosine >= MIN_COS).then_some(Candidate {
        rank: (1. - cosine, range),
        slot,
        center: body.center - eye,
        edge,
    })
}

impl Game {
    pub(super) fn nearby_control(&self, center: &Sight, chart: Mat4) -> Option<Sight> {
        if matches!(center.contact, Hit::Guest(_))
            || self.optical_power() > 1.
            || self.bend().bend[2] != 0.
            || self.focus().is_some_and(|i| self.can_talk(i))
        {
            return None;
        }
        let lens = self.player_camera().lens();
        let eye = lens.w_axis.truncate();
        let view = -lens.z_axis.truncate();
        let back = chart.inverse();

        // Keep only one candidate per prop, so a complicated mechanism
        // cannot crowd out another one. Bound the number of extra traces.
        let mut best = [None::<Candidate>; 3];
        for (slot, prop) in self.mood.props.iter().enumerate() {
            if prop.design.is_none() || !prop.mechanism.as_ref().is_some_and(|m| m.on_use.is_some())
            {
                continue;
            }
            let loose;
            let bounds = if prop.loose.is_some() {
                loose = self
                    .world
                    .bodies
                    .iter()
                    .find(|b| !b.persistent && b.prop.same_rigid_body(prop))
                    .map(|b| b.body_bounds());
                loose.as_slice()
            } else {
                self.hotel
                    .prop_solids
                    .get(slot)
                    .and_then(|r| self.hotel.solids.get(r.clone()))
                    .unwrap_or_default()
            };
            // A tiny moving key may sit on a large cabinet. Only the
            // cabinet itself is excluded by its overall footprint.
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = Vec3::splat(f32::NEG_INFINITY);
            for b in bounds {
                lo = lo.min(b.center - b.size * 0.5);
                hi = hi.max(b.center + b.size * 0.5);
            }
            let base = if (hi - lo).max_element() <= MAX_SPAN {
                bounds
            } else {
                &[]
            };
            let mut pick = None;
            for b in base.iter().copied().chain(self.fleet.mounted_bounds(slot)) {
                for body in [
                    Some(b),
                    (chart != Mat4::IDENTITY).then(|| Hotel::placed_box(back, b.center, b.size)),
                ]
                .into_iter()
                .flatten()
                {
                    if let Some(hit) = candidate(eye, view, slot, body)
                        && pick.is_none_or(|prev: Candidate| hit.rank < prev.rank)
                    {
                        pick = Some(hit);
                    }
                }
            }
            for place in &mut best {
                let Some(c) = pick else { break };
                if place.is_none_or(|prev| c.rank < prev.rank) {
                    pick = place.replace(c);
                }
            }
        }
        // The bounding box centre of a ring or handle can be empty.
        // Try just inside the closest rim as well. A real hit must still
        // be first on that ray, including at grazing angles across a table.
        best.into_iter().flatten().find_map(|c| {
            [c.edge.lerp(c.center, 0.09), c.center]
                .into_iter()
                .find_map(|target| {
                    let end = eye + target.try_normalize()? * REACH;
                    let (_, _, cast) = self.travel_fragment(eye, end);
                    let sight = cast?;
                    std::ptr::eq(sight.prop(self)?, &self.mood.props[c.slot]).then_some(sight)
                })
        })
    }
}
