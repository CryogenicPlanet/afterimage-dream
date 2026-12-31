//! The surface displayed by the renderer is the plane we actually cross.
//! Keep the source and destination parts of a step separate. In particular,
//! don't sweep for moving obstacles along a line connecting two distant rooms.
use super::*;
use crate::{
    game::{Game, clearance},
    navigation::Routes,
};
use anyhow::{Result, ensure};

impl Door {
    pub fn posts(self) -> [Solid; 2] {
        let n = self.normal();
        // Conservative footprints only for the two narrow uprights. An AABB
        // around a rotated lintel would make most of the opening impassable.
        let size = n.perp().abs() * JAMB + n.abs() * DEPTH;
        [-1., 1.].map(|side| {
            let p = self.p + n.perp() * (side * 0.5 * (self.width + JAMB));
            Solid::base(p.x, p.y, size.x, self.height + LINTEL, size.y)
        })
    }
}

impl Door {
    pub(crate) fn approaches(self) -> impl Iterator<Item = Vec2> {
        let n = self.normal();
        let reach = (self.width * 0.5 - 0.43).min(0.5);
        [-0.35, 0., 0.35].into_iter().flat_map(move |forward| {
            [-reach, 0., reach]
                .into_iter()
                .map(move |side| self.p + n * forward + n.perp() * side)
        })
    }
}

pub(crate) fn approaches(pairs: &[Pair], nav: &Routes) -> Result<()> {
    for (i, pair) in pairs.iter().enumerate() {
        for d in pair.doors() {
            ensure!(
                d.approaches().all(|p| nav.player(p, 0.)),
                "Door pair {} opens into something near ({:.1}, {:.1}). Leave standing space on both faces.",
                i + 1,
                d.p.x,
                d.p.y
            );
        }
    }
    Ok(())
}

pub fn nearest(
    pairs: &[Pair],
    a: Vec3,
    b: Vec3,
    radius: f32,
    height: f32,
) -> Option<(Link, Contact)> {
    pairs
        .iter()
        .flat_map(Pair::links)
        .filter_map(|link| link.hit(a, b, radius, height).map(|c| (link, c)))
        .min_by(|(_, x), (_, y)| x.t.total_cmp(&y.t))
}

impl Game {
    pub(crate) fn doorway_clear(&self, p: Vec2, feet: f32) -> bool {
        self.mood
            .environment
            .portals
            .iter()
            .flat_map(Pair::doors)
            .all(|d| !d.blocks(p, feet))
    }

    fn clear_landing(&self, at: Vec3, actor: Option<usize>) -> bool {
        let p = at.xz();
        let free = if let Some(i) = actor {
            self.nav.clear(p) && self.camera.p.distance(p) >= clearance(i)
        } else {
            self.nav.player(p, 0.)
        };
        free && self.nav.player(p, at.y)
            && at.y <= self.headroom(p)
            && self.doorway_clear(p, at.y)
            && !self.fleet.blocked(p, at.y)
            && self.people.iter().enumerate().all(|(i, a)| {
                Some(i) == actor
                    || !self.alive(i)
                    || a.pos.distance(p)
                        >= actor
                            .map_or(clearance(i), |j| if j == 0 || i == 0 { 0.87 } else { 0.62 })
            })
    }

    /// Check the threshold and the remainder of the stride before committing
    /// any movement. Keep a jump's vertical speed until there is actual support.
    pub(crate) fn portal_landing(
        &self,
        out: Vec3,
        end: Vec3,
        actor: Option<usize>,
        mut lift: f32,
    ) -> Option<(f32, f32)> {
        if !self.nav.line(out + Vec3::Y, end + Vec3::Y) {
            return None;
        }
        let mut feet = end.y;
        let steps = crate::game::walk_steps(end.xz() - out.xz());
        for i in 0..=steps {
            let p = out.xz().lerp(end.xz(), i as f32 / steps as f32);
            let step = self.nav.step_floor(p, crate::navigation::FOOT_RADIUS);
            if feet < step {
                feet = step;
                if lift < 0. {
                    lift = 0.;
                }
            }
            if let Some(h) = self.fleet.landing_floor(xz(p, feet)) {
                if lift <= 0. {
                    feet = h.max(step);
                    lift = 0.;
                } else if h > feet + 0.00001 {
                    // Wait for a rising jump to clear the lip of the step.
                    return None;
                }
            }
            if !self.clear_landing(xz(p, feet), actor) {
                return None;
            }
        }
        Some((feet, lift))
    }

    /// Return the old point and deck displacement in the destination frame.
    /// Animation measures a local stride, even on a shortcut across the hotel.
    pub(crate) fn pass_guest(
        &mut self,
        i: usize,
        before: Vec2,
        carry: Vec2,
        goal: Option<Vec2>,
        facing: &mut f32,
    ) -> (Vec2, Vec2) {
        let pairs = &self.mood.environment.portals;
        let a = &self.people[i];
        if pairs.is_empty() || a.pos == before {
            return (before, carry);
        }
        let Some((link, c)) = nearest(
            pairs,
            xz(before, a.floor),
            xz(a.pos, a.floor),
            0.31,
            PLAYER_HEIGHT,
        ) else {
            return (before, carry);
        };
        let Some((floor, fall)) = self.portal_landing(c.out, c.end, Some(i), a.fall) else {
            self.people[i].pos = before;
            return (before, Vec2::ZERO);
        };
        let a = &mut self.people[i];
        a.pos = c.end.xz();
        a.floor = floor;
        a.fall = fall;
        a.yaw += link.yaw;
        *facing += link.yaw;
        a.pivot = Default::default();
        a.look_at = link.map.transform_point3(a.look_at);
        a.intent.crossed(link);
        if self.nav.planned_portal(&a.route) == Some(link.entry.p) {
            // Consume the through point only on a successful crossing. The
            // next point is on the exit side, followed by the original goal.
            a.route.pop();
        } else {
            // A shove or a sidestep may send us through a different door.
            a.route = goal
                .and_then(|q| self.nav.route(a.pos, q))
                .unwrap_or_default();
        }
        (link.point(before), link.vector(carry))
    }
}
