//! The water that remembers. Rules only state a wish: lift it, give it her
//! shape, or let it go. This module directs the performance on the dream clock.
//! `render::fluid` solves it, so the same ticks always give the same splash.
use crate::{
    data::{Gesture, bearing, heading, xz},
    game::{DT, Game},
    geometry::Shape,
    vigilance::Impact,
    wardrobe::{CAST, Motion, Performance},
};
use glam::{Mat4, Vec2, Vec3, Vec3Swizzles, Vec4, Vec4Swizzles, vec2, vec3};
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    f32::consts::{PI, TAU},
};

/// Enough to replay a still or a late first frame from the first drop.
const MEMORY: usize = 1500;
/// Everyone near enough to be splashed.
pub const BODIES: usize = 12;
pub const SPRINGS: usize = 6;
pub const SLABS: usize = 32;
/// Seconds until she is whole, until she lets go by herself, until the puddles
/// have soaked away and until the floor is dry.
pub const GATHERED: f32 = 5.4;
const LINGERS: f32 = 46.;
pub const SOAKS: f32 = 7.;
const SOAKED: f32 = SOAKS + 16.;
pub const DRY: f32 = 95.;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "form", rename_all = "camelCase", deny_unknown_fields)]
pub enum Wish {
    Lifted,
    Figure { who: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Loose,
    Figure(usize),
    Lifted,
}

/// One tick of direction. The solver may be a few of them behind.
#[derive(Clone, Copy)]
pub struct Beat {
    pub form: Form,
    /// Seconds in this form.
    pub since: f32,
    pub gravity: f32,
    pub time: f32,
    pub motion: Motion,
    pub show: Performance,
    /// Feet, with the share of the body still standing in w. Zero is nobody.
    pub bodies: [Vec4; BODIES],
    pub hands: [Vec3; 2],
}

#[derive(Clone)]
pub struct Liquid {
    /// Each body of water is new. The solver starts over when this changes.
    pub run: u32,
    /// Completed ticks since the first drop rose.
    pub tick: u32,
    /// Where the figure first stands. The solver works relative to this.
    pub site: Vec3,
    pub springs: Vec<Vec4>,
    pub slabs: Vec<(Vec3, Vec3)>,
    /// The lamp that throws its shadow, from the same spot.
    pub lamp: Vec3,
    pub beats: VecDeque<Beat>,
    form: Form,
    since: f32,
    figure: Motion,
    show: Performance,
    turn: f32,
}

impl Liquid {
    /// The costume that the water copies.
    pub fn model(&self) -> usize {
        match self.form {
            Form::Figure(who) => crate::wardrobe::model_id(who),
            _ => 0,
        }
    }
    /// Drops are still in the air or on the floor.
    pub fn flowing(&self) -> bool {
        self.form != Form::Loose || self.since < SOAKED
    }
    /// The beat that ended on this tick, counting from one.
    pub fn beat(&self, tick: u32) -> Option<&Beat> {
        let behind = self.tick.checked_sub(tick)? as usize;
        self.beats.get(self.beats.len().checked_sub(behind + 1)?)
    }

    // She stands, looks about her, walks a circle and dances. The circle is
    // short enough to stay inside the space that was found for her.
    fn perform(&mut self, regard: Vec3, partner: Option<(Motion, Performance)>) {
        let t = self.since - GATHERED;
        let m = &mut self.figure;
        let before = m.pos;
        let cycle = t.max(0.) % 24.;
        m.attention += (if t > 0. && cycle < 4. { 1. } else { 0. } - m.attention) * (DT * 3.);
        m.look_at = regard;
        let center = self.site.xz();
        let mut walking = 0.;
        m.gesture = Gesture::Idle;
        if t > 0. && (4.0..11.).contains(&cycle) {
            let u = (cycle - 4.) / 7.;
            let ease = u * u * (3. - 2. * u);
            let start = self.turn;
            let a = ease * TAU;
            let r = 0.62;
            // Leave along her own facing and come back to where she began.
            let hub = center + heading(start + PI * 0.5) * r;
            m.pos = hub - heading(start + PI * 0.5 + a) * r;
            m.yaw = start + a;
            walking = (m.pos.distance(before) / (DT * 0.5)).min(1.);
        } else if t > 0. && cycle >= 11. {
            m.gesture = Gesture::Duet;
            self.show.clock += DT;
            self.show.beat = partner.map_or(self.show.clock * 84. * PI / 30., |p| p.1.beat);
            let beat = self.show.beat;
            m.yaw = self.turn + beat / 16.;
            m.pos = center + heading(m.yaw + PI * 0.5) * 0.10 * (beat * 0.5).sin();
            self.show.center = m.pos + heading(m.yaw) * 0.47;
            self.show.yaw = m.yaw;
        }
        m.travel += m.pos.distance(before);
        m.gait += (walking - m.gait) * (DT * 9.);
    }
}

impl Game {
    /// Where a new wish shows, how people describe it and how strange it is.
    pub(crate) fn water_turned(&self, old: &Option<Wish>) -> (Vec2, String, Impact) {
        let at = self
            .liquid
            .as_ref()
            .map(|l| l.site.xz())
            .or_else(|| self.water_site())
            .unwrap_or(self.camera.p);
        match (&self.mood.water, old) {
            (Some(Wish::Figure { who }), _) => (
                at,
                format!("Water gathers in the air and remembers {who}."),
                Impact::Impossible,
            ),
            (Some(Wish::Lifted), _) => (
                at,
                "Water rises from every glass and hangs in the air.".into(),
                Impact::Impossible,
            ),
            (None, _) => (at, "The water lets go.".into(), Impact::Odd),
        }
    }

    /// Three clear metres in front of the player, or the nearest open floor.
    fn water_site(&self) -> Option<Vec2> {
        let open = |p: Vec2| {
            self.nav.clear(p)
                && (0..8).all(|i| self.nav.player(p + heading(i as f32 * PI / 4.) * 0.62, 0.))
                && self
                    .people
                    .iter()
                    .enumerate()
                    .all(|(i, a)| !self.set.present[i] || a.pos.distance(p) > 0.95)
                && self
                    .nav
                    .line(xz(self.camera.p, self.camera.eye), xz(p, 1.2))
        };
        for range in [2.9, 2.5, 3.4, 3.9, 2.1, 4.6] {
            for turn in [0., 0.22, -0.22, 0.45, -0.45, 0.8, -0.8] {
                let p = self.camera.p - heading(self.camera.yaw + turn) * range;
                if open(p) {
                    return Some(p);
                }
            }
        }
        None
    }

    // The fountain when it is close by, otherwise the wine and water on the
    // tables, and always a little straight out of the floor.
    fn water_springs(&self, site: Vec2) -> Vec<Vec4> {
        let mut springs = vec![Vec4::new(0., 0.02, 0., 0.62)];
        if let Some(f) = self
            .hotel
            .fountains
            .iter()
            .filter(|f| f.distance(site) < 11.)
            .min_by(|a, b| a.distance(site).total_cmp(&b.distance(site)))
        {
            let to = *f - site;
            for _ in 0..3 {
                springs.push(Vec4::new(to.x, 0.62, to.y, 0.72));
            }
            return springs;
        }
        let mut tables: Vec<Vec2> = self
            .hotel
            .room
            .opaque
            .iter()
            .filter(|(key, _)| matches!(key, Shape::Recipe("table", ..)))
            .flat_map(|(_, rows)| rows)
            .filter(|row| row.transform != Mat4::ZERO)
            .map(|row| row.transform.w_axis.xz())
            .filter(|p| p.distance(site) < 11.)
            .collect();
        tables.sort_by(|a, b| a.distance(site).total_cmp(&b.distance(site)));
        for p in tables.into_iter().take(SPRINGS - 1) {
            let to = p - site;
            springs.push(Vec4::new(to.x, 0.80, to.y, 0.42));
        }
        springs
    }

    fn water_lamp(&self, site: Vec3) -> Vec3 {
        self.hotel
            .room
            .opaque
            .iter()
            .chain(&self.hotel.room.alpha)
            .filter(|(key, _)| matches!(key, Shape::Recipe("chandelier", ..)))
            .flat_map(|(_, rows)| rows)
            .map(|row| row.transform.w_axis.truncate() + Vec3::Y * 0.7 - site)
            .filter(|p| p.y > 2.6 && p.xz().length() < 6.)
            .min_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
            .unwrap_or(vec3(0.6, 4.2, -0.9))
    }

    fn water_slabs(&self, site: Vec3) -> Vec<(Vec3, Vec3)> {
        let mut near: Vec<_> = self
            .hotel
            .solids
            .iter()
            .filter(|s| s.size.y > 0.05)
            .map(|s| {
                (
                    s.center - s.size * 0.5 - site,
                    s.center + s.size * 0.5 - site,
                )
            })
            .collect();
        let gap = |s: &(Vec3, Vec3)| Vec3::ZERO.clamp(s.0, s.1).length();
        near.sort_by(|a, b| gap(a).total_cmp(&gap(b)));
        near.truncate(SLABS);
        near
    }

    pub(crate) fn step_liquid(&mut self) {
        let wish = match &self.mood.water {
            None => Form::Loose,
            Some(Wish::Lifted) => Form::Lifted,
            Some(Wish::Figure { who }) => Form::Figure(
                crate::data::NAMES
                    .iter()
                    .position(|n| n == who)
                    .unwrap_or(0),
            ),
        };
        if self.liquid.is_none() && wish == Form::Loose {
            return;
        }
        if self.liquid.as_ref().is_none_or(|l| {
            // Once it has soaked away there is nothing left to call back.
            wish != Form::Loose && (!l.flowing() || l.form == Form::Loose && l.since > SOAKS)
        }) {
            let p = self.water_site().unwrap_or(
                self.nav
                    .nearest(self.camera.p - heading(self.camera.yaw) * 2.9),
            );
            let site = xz(p, self.nav.step_floor(p, 0.3));
            let turn = bearing(self.camera.p - p);
            self.water_runs += 1;
            self.liquid = Some(Box::new(Liquid {
                run: self.water_runs,
                tick: 0,
                site,
                springs: self.water_springs(p),
                slabs: self.water_slabs(site),
                lamp: self.water_lamp(site),
                beats: VecDeque::new(),
                form: wish,
                since: 0.,
                figure: Motion {
                    pos: p,
                    floor: site.y,
                    yaw: turn,
                    ..Default::default()
                },
                show: Performance::default(),
                turn,
            }));
        }
        let slabs = self
            .step_no
            .is_multiple_of(20)
            .then(|| self.water_slabs(self.liquid.as_ref().unwrap().site));
        let eye = xz(self.camera.p, self.camera.eye);
        let bride = (self.people[0].gesture == Gesture::Duet)
            .then(|| (self.people[0].motion, self.director.pose()));
        let mut l = self.liquid.take().unwrap();
        if let Some(slabs) = slabs {
            l.slabs = slabs;
        }
        if l.form != wish {
            l.form = wish;
            l.since = 0.;
        }
        l.since += DT;
        l.tick += 1;
        if let Form::Figure(who) = l.form {
            // She turns first to the person who was copied, then to you.
            let original = &self.people[who];
            let regard = if (l.since - GATHERED).rem_euclid(24.) < 1.9 && self.set.present[who] {
                xz(original.pos, original.floor + 1.55)
            } else {
                eye
            };
            l.perform(regard, bride);
        }
        let mut bodies = [Vec4::ZERO; BODIES];
        let mut near: Vec<(f32, Vec4)> = (0..CAST)
            .filter(|&i| self.set.present[i])
            .map(|i| {
                let m = &self.people[i].motion;
                let p = xz(m.pos, m.floor) - l.site;
                (p.length_squared(), p.extend(1. - 0.8 * m.collapse))
            })
            .chain([(-1., (xz(self.camera.p, self.feet) - l.site).extend(1.))])
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (slot, (_, b)) in bodies.iter_mut().zip(near) {
            *slot = b;
        }
        let forward = -heading(self.camera.yaw);
        let right = vec2(-forward.y, forward.x);
        let hands = [-1., 1.].map(|s| {
            xz(
                self.camera.p + forward * 0.46 + right * (0.19 * s),
                self.camera.eye - 0.36,
            ) + vec3(0., 0.4 * self.camera.pitch.sin(), 0.)
                - l.site
        });
        if l.beats.len() == MEMORY {
            l.beats.pop_front();
        }
        l.beats.push_back(Beat {
            form: l.form,
            since: l.since,
            gravity: self.mood.gravity,
            time: self.time(),
            motion: l.figure,
            show: l.show,
            bodies,
            hands,
        });
        let over = l.form == Form::Loose && l.since > DRY;
        if l.since > LINGERS && l.form != Form::Loose {
            self.mood.water = None;
        }
        self.liquid = (!over).then_some(l);
    }
}
