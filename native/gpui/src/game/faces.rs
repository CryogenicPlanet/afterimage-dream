//! Which feelings show. Everything here is already known: who hunts the player,
//! who blocks the way, who took fright and who has a dragon overhead.
use super::{DT, Game};
use crate::{
    data::Gesture,
    geometry::hash,
    wardrobe::{face::Face, smooth},
};

impl Game {
    pub(super) fn step_faces(&mut self) {
        let now = self.time();
        let props = self.mood.props.iter().filter(|p| p.asset == "dragon");
        let dragons: Vec<_> = props.map(|p| p.at()).collect();
        for i in 0..crate::wardrobe::CAST {
            if self.people[i].frozen() || self.people[i].fallen {
                continue;
            }
            let hunting = self.active_hunter(i);
            let p = &mut self.people[i];
            // Nobody shows quite as much as the next person.
            let own = 0.8 + 0.2 * hash(i * 37 + 5);
            let anger = if hunting {
                1.
            } else {
                0.85 * p.warning.max(p.shove)
            };
            let shaken = p
                .reaction
                .is_some_and(|r| r.guard == 0. && now >= r.start && (r.loud || r.witnessed));
            let below = dragons.iter().map(|d| d.distance(p.pos));
            let below = 0.85 * below.map(|d| smooth(13., 7., d)).fold(0., f32::max);
            let fear = if p.burning() || shaken {
                1.
            } else if self.mood.fire || p.notice.startled(now).is_some() {
                0.9
            } else {
                below.max(if p.alarm { 0.35 } else { 0. })
            };
            let show: f32 = match p.gesture {
                Gesture::Pose => 1.,
                Gesture::Duet | Gesture::Cheers | Gesture::Applause => 0.72,
                _ => 0.,
            };
            let goal = Face {
                fear: own * fear * (1. - anger),
                anger,
                joy: show.max(0.8 * p.laugh),
                heed: p.attention,
            };
            p.face.ease(goal, DT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_face_follows_what_happens_to_a_guest_within_a_third_of_a_second() {
        let mut g = Game::new(1737324).unwrap();
        let settle = |g: &mut Game| (0..18).for_each(|_| g.step_faces());
        g.people[3].warning = 1.;
        settle(&mut g);
        assert!(g.people[3].face.anger > 0.8 && g.people[3].face.fear < 0.05);
        g.people[3].warning = 0.;
        let at = g.people[5].pos;
        g.rule(&format!("create('dragon',{},{})", at.x, at.y), 0)
            .unwrap();
        settle(&mut g);
        assert!(g.people[5].face.fear > 0.6 && g.people[3].face.anger < 0.06);
        g.mood.props.clear();
        g.people[5].alarm = false;
        g.people[5].reaction = None;
        g.people[5].notice.shock = None;
        settle(&mut g);
        assert!(g.people[5].face.calm() > 0.9);
    }
}
