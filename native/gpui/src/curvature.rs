//! The recipe describes the destination. Keep the actual curvature on the
//! visit's clock. In particular, undo, replacing a fold and returning from
//! a lower layer all resume at exactly the orientation that was on screen.
use dream_scenery::vista::{Bend, Fold, Site};

#[derive(Default, Clone, Copy)]
pub struct Curvature {
    start: f32,
    seconds: f32,
    origin: Option<(Fold, f32)>,
    target: Option<Fold>,
}

fn ease(v: f32) -> f32 {
    let x = v.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

impl Curvature {
    pub fn settled(f: Option<Fold>) -> Self {
        Self {
            target: f.filter(|s| s.angle != 0.),
            ..Self::default()
        }
    }
    fn sample(self, time: f32) -> Option<(Fold, f32)> {
        let t = if self.seconds > 0. {
            ((time - self.start) / self.seconds).clamp(0., 1.)
        } else {
            1.
        };
        if t >= 1. {
            return self.target.map(|f| (f, 1.));
        }
        let Some((a, amount)) = self.origin else {
            return self.target.map(|f| (f, ease(t)));
        };
        let Some(b) = self.target else {
            return Some((a, amount * (1. - ease(t))));
        };
        if (Fold {
            seconds: b.seconds,
            ..a
        }) == b
        {
            return Some((b, amount + (1. - amount) * ease(t)));
        }
        // A change of hinge flattens the previous chart first. This avoids
        // snapping, or sweeping the fold line through the playable set.
        let split = amount / (1. + amount);
        if t < split {
            Some((a, amount * (1. - ease(t / split))))
        } else {
            Some((b, ease((t - split) / (1. - split))))
        }
    }
    pub fn retarget(&mut self, target: Option<Fold>, time: f32) {
        let origin = self.sample(time).filter(|(_, a)| *a > 0.);
        let seconds = target
            .or(self.target)
            .or(origin.map(|p| p.0))
            .map_or(0., |s| s.seconds);
        *self = Self {
            origin,
            start: time,
            seconds,
            ..Self::settled(target)
        };
    }
    pub fn frame(self, site: Site, time: f32) -> Bend {
        self.sample(time)
            .map_or_else(Bend::default, |(f, t)| f.bend(site, t))
    }
}
impl crate::game::Game {
    pub fn folded(&self) -> bool {
        self.curvature.target.is_some()
            && self.time() >= self.curvature.start + self.curvature.seconds
    }
    pub fn bend(&self) -> Bend {
        self.curvature
            .frame(self.hotel.footprint_site(), self.time())
    }
}
