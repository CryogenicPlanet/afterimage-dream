//! A small crowd traverses the same intrinsic paths as the player. The
//! ballroom and its witnesses keep their own positions and clocks.
use crate::{game::DT, stage::Visitor, strata::Strata, wardrobe::Motion};
use glam::{Vec2, Vec3, vec2};
use std::f32::consts::PI;

const CONTACT: f32 = 0.63;

#[derive(Clone, Copy)]
struct Guest {
    p: Vec2,
    pace: f32,
    steps: f32,
    gait: f32,
    facing: f32,
    attention: f32,
    partner: f32,
}

impl Guest {
    fn start(h: Strata, i: usize) -> Self {
        let balcony = h.width * 0.5;
        let side = if i.is_multiple_of(2) { 1. } else { -1. };
        let deck = i % 3;
        let (offset, lane, pace, yaw, partner) = match i / 3 {
            0 => (0.27, balcony - 0.92, 0., PI + 0.27, 1.),
            1 => (0.37, balcony - 1.09, 0., -0.21, -1.),
            2 => (0.85, 0.88, -1.07, PI, 0.),
            3 => (0.19, -balcony + 0.94, 0.96, 0., 0.),
            4 => (0.78, balcony - 1.03, 0., -0.92, 0.4),
            _ => (0.58, -balcony + 0.94, 0.96, 0., 0.),
        };
        let offset = offset + 0.027 * deck as f32;
        let mut p = h.landing(deck, offset, lane);
        if pace != 0. {
            p.y -= side * deck as f32 * 0.52;
        }
        Self {
            p,
            pace,
            steps: i as f32 * 0.17,
            gait: if pace == 0. { 0. } else { 1. },
            facing: yaw,
            attention: 0.,
            partner,
        }
    }
}

#[derive(Clone, Default)]
pub struct Promenade {
    guests: Vec<Guest>,
    centers: Vec<Vec3>,
}

fn center(h: Strata, p: Vec2) -> Vec3 {
    h.frame(p, 0.93).w_axis.truncate()
}

impl Promenade {
    // Re-seating a crowd must not put a body around the player.
    pub fn seat(&mut self, h: Strata, old: Option<Strata>, player: Vec2) {
        let eye = center(h, player);
        let mut next = Vec::with_capacity(h.guests as usize);
        self.centers.clear();
        for i in 0..h.guests as usize {
            let mut g = Guest::start(h, i);
            if let (Some(prior), Some(actor)) = (old, self.guests.get(i)) {
                let lane = g.p.x;
                g = *actor;
                g.p.x = lane;
                g.p.y *= h.lap() / prior.lap();
            }
            let mut at = center(h, g.p);
            for _ in 0..24 {
                if at.distance(eye) >= CONTACT
                    && self.centers.iter().all(|p| p.distance(at) >= CONTACT)
                {
                    break;
                }
                g.p = h.advance(g.p, vec2(0., 0.48));
                at = center(h, g.p);
            }
            next.push(g);
            self.centers.push(at);
        }
        self.guests = next;
    }

    pub fn permits(&self, h: Strata, p: Vec2, feet: f32) -> bool {
        if feet > 1.9 || self.guests.is_empty() {
            return true;
        }
        let c = center(h, p);
        self.centers
            .iter()
            .all(|other| c.distance_squared(*other) >= CONTACT * CONTACT)
    }

    pub fn tick(&mut self, h: Strata, p: Vec2) {
        let player = center(h, p);
        for i in 0..self.guests.len() {
            let g = &mut self.guests[i];
            let c = self.centers[i];
            let distance = c.distance(player);
            let interest = (3.3 - distance).clamp(0., 1.);
            g.attention += (interest - g.attention) * (7.5 * DT);
            if g.pace == 0. {
                continue;
            }
            let q = h.advance(g.p, vec2(0., DT * g.pace));
            let next = center(h, q);
            // Don't form a pile behind a guest who has stopped for the player.
            // Distances in the raised frame also handle the cyclic seam.
            let mut pace: f32 = 1.;
            if distance < 1.4 && next.distance_squared(player) < c.distance_squared(player) {
                pace = ((distance - CONTACT - 0.05) * 3.).clamp(0., 1.);
            }
            for (j, other) in self.centers.iter().enumerate() {
                if i != j
                    && next.distance_squared(*other) < 1.8
                    && next.distance_squared(*other) < c.distance_squared(*other)
                {
                    pace = pace.min(((c.distance(*other) - 0.85) * 3.).max(0.));
                }
            }
            g.gait += (pace - g.gait) * (14. * DT);
            g.p = g.p.lerp(q, pace);
            self.centers[i] = center(h, g.p);
            g.steps += DT * g.pace.abs() * pace;
        }
    }

    pub fn visitors(&self, h: Strata, player: Vec2, eye: f32, t: f32) -> Vec<Visitor> {
        let target = h.frame(player, eye).w_axis.truncate();
        self.guests
            .iter()
            .enumerate()
            .map(|(i, g)| {
                let frame = h.frame(g.p, 0.);
                let idle = (1. - g.gait).clamp(0., 1.);
                let phrase = (t * 1.78 + (i % 3) as f32 * 4.1).sin() * g.partner;
                let motion = Motion {
                    travel: g.steps,
                    gait: g.gait,
                    yaw: g.facing,
                    social: idle * (1. - g.attention) * (0.15 + 0.68 * (phrase * 2.).clamp(0., 1.)),
                    attention: g.attention * 0.88,
                    look_at: frame.inverse().transform_point3(target),
                    ..Default::default()
                };
                Visitor { frame, motion }
            })
            .collect()
    }
}
