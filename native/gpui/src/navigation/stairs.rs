//! Detour owns the ground floor. A flight connects two precisely supported
//! endpoints. The small graph of endpoints is searched only for elevated trips.
use super::{FOOT_RADIUS, Routes, STEP_DOWN, Solid};
use glam::{Vec2, Vec3, Vec3Swizzles};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StairLink {
    /// Leading edge of the first riser and far edge of the last tread.
    pub bottom: Vec3,
    pub top: Vec3,
    pub width: f32,
}

impl StairLink {
    fn foot(self) -> Vec3 {
        // Approach squarely, outside the ground mesh's shoulder clearance.
        let d = (self.top - self.bottom).xz().normalize_or_zero();
        self.bottom - Vec3::new(d.x, 0., d.y) * 0.36
    }
    fn contains(self, at: Vec3) -> bool {
        let run = (self.top - self.bottom).xz();
        let f = ((at - self.bottom).xz().dot(run) / run.length_squared()).clamp(0., 1.);
        let delta = self.bottom.lerp(self.top, f) - at;
        delta.xz().length() <= self.width * 0.5 && delta.y.abs() < 0.55
    }
}

impl Routes {
    pub fn with_stairs(mut self, stairs: &[StairLink]) -> Self {
        self.stairs = stairs.to_vec();
        self
    }

    /// Vehicle roofs and airborne guests still steer along the room below
    /// them. Only architecture changes which floor owns the route.
    pub(crate) fn route_position(&self, p: Vec2, feet: f32) -> Vec3 {
        let floor = if feet <= Solid::STEP_OVER {
            0.
        } else {
            self.support_floor(p, feet, FOOT_RADIUS)
        };
        crate::data::xz(p, floor)
    }

    /// A step that a walking guest can take without falling. The sole is
    /// narrower than the shoulders, so it can descend before clearing a riser.
    pub(crate) fn guest_step(&self, p: Vec2, feet: f32) -> Option<f32> {
        let next = self.support_floor(p, feet, FOOT_RADIUS);
        (next >= feet - STEP_DOWN
            && !self.danger[self.grid.index(p)]
            && self.body_clear(p, next, 0.33))
        .then_some(next)
    }

    pub fn floor_clear(&self, p: Vec2, floor: f32) -> bool {
        if floor <= Solid::STEP_OVER {
            self.clear(p)
        } else {
            self.guest_step(p, floor)
                .is_some_and(|y| (y - floor).abs() < 0.01)
        }
    }

    /// Sweep the same physical support used at runtime, including headroom.
    pub(crate) fn walk_level(&self, a: Vec2, b: Vec2, floor: f32) -> bool {
        if floor <= Solid::STEP_OVER {
            return self.straight(a, b);
        }
        let n = (a.distance(b) * 14.).ceil().max(1.) as usize;
        (1..=n).all(|i| self.floor_clear(a.lerp(b, i as f32 / n as f32), floor))
    }

    fn flight_clear(&self, a: Vec3, b: Vec3) -> bool {
        let n = (a.xz().distance(b.xz()) * 14.).ceil().max(1.) as usize;
        let mut floor = a.y;
        for i in 1..=n {
            let p = a.xz().lerp(b.xz(), i as f32 / n as f32);
            let Some(next) = self.guest_step(p, floor) else {
                return false;
            };
            floor = next;
        }
        (floor - b.y).abs() < 0.01 || floor.max(b.y) <= Solid::STEP_OVER
    }

    fn level_path(&self, a: Vec3, b: Vec3) -> Option<Vec<Vec2>> {
        let floor = b.y;
        let (from, to) = (a.xz(), b.xz());
        if floor <= Solid::STEP_OVER {
            return self.approach(from, to);
        }
        if !self.floor_clear(to, floor) {
            return None;
        }
        let free = |p, q| self.walk_level(p, q, floor);
        if free(from, to) {
            return Some(vec![to]);
        }
        // Only materialize a deck mask when a wall or an open well interrupts
        // a direct upstairs leg. Use the same swept corridor as the ground.
        let mask: Vec<_> = (0..self.grid.len())
            .map(|i| self.floor_clear(self.grid.point(i), floor) as u8)
            .collect();
        let nearest = |p: Vec2| {
            (0..mask.len())
                .filter(|&i| mask[i] != 0 && p.distance_squared(self.grid.point(i)) < 1.)
                .filter(|&i| free(p, self.grid.point(i)))
                .min_by(|&i, &j| {
                    p.distance_squared(self.grid.point(i))
                        .total_cmp(&p.distance_squared(self.grid.point(j)))
                })
        };
        let (start, end) = (nearest(from)?, nearest(to)?);
        let mut path = self.corridor_on(start, end, &mask, free)?;
        path.insert(0, self.grid.point(start));
        path.push(to);
        path.reverse();
        Some(path)
    }

    fn same_flight(&self, nodes: &[Vec3], i: usize, j: usize) -> bool {
        // Nodes 0 and 1 are arbitrary positions. Each subsequent pair
        // belongs to one stair, ordered foot then head.
        match (i, j) {
            (0, 1) => self
                .stairs
                .iter()
                .any(|s| s.contains(nodes[0]) && s.contains(nodes[1])),
            (0, _) => self.stairs[j / 2 - 1].contains(nodes[0]),
            (_, 1) => self.stairs[i / 2 - 1].contains(nodes[1]),
            _ => i / 2 == j / 2,
        }
    }

    /// Reverse waypoint stack, like route(). Each change of storey walks a
    /// whole flight. A replan halfway up can continue to either landing.
    pub fn path_3d(&self, from: Vec3, to: Vec3) -> Option<Vec<Vec2>> {
        if from.y <= Solid::STEP_OVER && to.y <= Solid::STEP_OVER {
            return self.route(from.xz(), to.xz());
        }
        let mut nodes = vec![from, to];
        for stair in &self.stairs {
            nodes.extend([stair.foot(), stair.top]);
        }
        let mut cost = vec![f32::INFINITY; nodes.len()];
        let mut paths = vec![vec![]; nodes.len()];
        let mut done = vec![false; nodes.len()];
        cost[0] = 0.;
        while let Some(i) = (0..nodes.len())
            .filter(|&i| !done[i] && cost[i].is_finite())
            .min_by(|&i, &j| cost[i].total_cmp(&cost[j]))
        {
            if i == 1 {
                return Some(std::mem::take(&mut paths[i]));
            }
            done[i] = true;
            let a = nodes[i];
            for (j, &b) in nodes.iter().enumerate().skip(1) {
                if done[j] || cost[i] >= cost[j] {
                    continue;
                }
                let same = (a.y - b.y).abs() < 0.01 || a.y.max(b.y) <= Solid::STEP_OVER;
                let mut leg = if same {
                    let Some(path) = self.level_path(a, b) else {
                        continue;
                    };
                    path
                } else if self.same_flight(&nodes, i, j) && self.flight_clear(a, b) {
                    vec![b.xz()]
                } else {
                    continue;
                };
                let mut at = a.xz();
                let mut distance = cost[i];
                for &p in leg.iter().rev() {
                    distance += at.distance(p);
                    at = p;
                }
                if distance < cost[j] {
                    cost[j] = distance;
                    leg.extend_from_slice(&paths[i]);
                    leg.dedup();
                    paths[j] = leg;
                }
            }
        }
        None
    }
}
