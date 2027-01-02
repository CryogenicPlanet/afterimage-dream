//! A door has two usable faces. Ordinary Detour legs cannot cross either.
//! Crossing one edge takes the actor from an approach to a signed landing.
use super::Routes;
use glam::Vec2;
use std::cell::OnceCell;

const REACH: f32 = 0.34;
const TOLL: f32 = 0.10;

pub(super) struct Gate {
    center: Vec2,
    normal: Vec2,
    through: Vec2,
    out: Vec2,
    // Only legs between fixed faces survive a replan. Rebuilding the room
    // or updating the fire map also replaces this cache.
    legs: Vec<OnceCell<Option<Vec<Vec2>>>>,
}

fn length(mut at: Vec2, leg: &[Vec2]) -> f32 {
    leg.iter()
        .rev()
        .map(|&p| {
            let d = at.distance(p);
            at = p;
            d
        })
        .sum()
}

impl Routes {
    pub(super) fn index_gates(&mut self) {
        for link in &self.links {
            for side in [-1., 1.] {
                let center = link.entry.p;
                let normal = link.entry.normal() * side;
                let near = center + normal * REACH;
                let through = center - normal * REACH;
                let out = link.exit.p + link.exit.normal() * (side * REACH);
                if self.clear(near)
                    && self.ground_segment(near, through)
                    && self.clear(link.exit.p)
                    && self.ground_segment(link.exit.p, out)
                {
                    self.gates.push(Gate {
                        center,
                        normal,
                        through,
                        out,
                        legs: vec![],
                    });
                }
            }
        }
        let n = self.gates.len();
        for g in &mut self.gates {
            g.legs.resize_with(n, OnceCell::new);
        }
    }

    // Both coordinates are copied directly from the same gate. A through
    // point alone can also be a perfectly ordinary walk destination.
    pub(crate) fn planned_portal(&self, route: &[Vec2]) -> Option<Vec2> {
        let [.., out, through] = route else {
            return None;
        };
        self.gates
            .iter()
            .find(|g| g.through == *through && g.out == *out)
            .map(|g| g.center)
    }

    // Dijkstra over at most 16 signed landings plus the start. Distances
    // count real walking (never the gap between rooms). Every crossing has
    // positive cost, so a cycle cannot improve a settled landing.
    pub(super) fn shortest(&self, from: Vec2, goal: Vec2) -> Option<Vec<Vec2>> {
        let start = self.gates.len();
        let mut states = vec![(f32::INFINITY, false, Vec::new()); start + 1];
        states[start].0 = 0.;
        let mut best = f32::INFINITY;
        let mut result = None;
        while let Some(i) = (0..=start)
            .filter(|&i| !states[i].1 && states[i].0 < best)
            .min_by(|&a, &b| states[a].0.total_cmp(&states[b].0))
        {
            states[i].1 = true;
            let cost = states[i].0;
            let at = self.gates.get(i).map_or(from, |g| g.out);
            if cost + at.distance(goal) < best
                && let Some(mut leg) = self.walk(at, goal)
            {
                let total = cost + length(at, &leg);
                if total < best {
                    best = total;
                    leg.extend_from_slice(&states[i].2);
                    result = Some(leg);
                }
            }
            for (j, g) in self.gates.iter().enumerate() {
                let limit = best.min(states[j].0);
                if states[j].1 || cost + at.distance(g.center) + REACH + TOLL >= limit {
                    continue;
                }
                // A hunter can replan during the final stride. Avoid sending
                // them backwards to the approach mark before every crossing.
                let offset = at - g.center;
                let near = if i == start
                    && (0.00001..REACH).contains(&offset.dot(g.normal))
                    && offset.perp_dot(g.normal).abs() < 0.04
                {
                    at
                } else {
                    g.center + g.normal * REACH
                };
                let first;
                let leg = if i == start {
                    first = self.walk(at, near);
                    &first
                } else {
                    self.gates[i].legs[j].get_or_init(|| self.walk(at, near))
                };
                let Some(leg) = leg else { continue };
                let total = cost + length(at, leg) + near.distance(g.through) + TOLL;
                if total < limit {
                    let mut route = vec![g.out, g.through];
                    route.extend_from_slice(leg);
                    route.extend_from_slice(&states[i].2);
                    states[j] = (total, false, route);
                }
            }
        }
        result
    }
}

#[cfg(test)]
mod tests;
