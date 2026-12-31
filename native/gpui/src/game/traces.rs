//! What people and blasts leave behind them: prints, soot and moving air. The
//! shader decides what each kind of ground does with a print. This remembers
//! where and when each one fell, and how wet the shoe still was.
use super::{Game, Shoe, bump::Jolt, heading, xz};
use crate::{
    dynamics::characters::ACTOR_HEIGHTS,
    geometry::Batch,
    precipitation::reach::Shelter,
    wardrobe::{CAST, model_id, wearer::Wearer},
};
use glam::{Vec2, Vec3, Vec4, ivec2};
use std::{
    collections::{BTreeMap, VecDeque},
    f32::consts::PI,
};

const PRINTS: usize = 128;
/// Prints are filed under the squares they touch, so that a pixel only ever
/// looks at four. The squares repeat every eight metres.
const SQUARE: f32 = 0.5;
const SQUARES: i32 = 16;
const SCARS: usize = 6;
const GUSTS: usize = 8;
/// A blast puts out open flames this many times as far as its soot flies.
const SNUFFED: f32 = 3.;
/// The halo of a candle flame, in metres. Lamps have a wider one.
pub(crate) const WICK: std::ops::Range<f32> = 0.05..0.4;
/// Each dry step leaves this share of the water on the sole.
const KEPT: f32 = 0.85;
/// A soaked print dries out in this many seconds.
const DRIES: f32 = 34.;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Sheet {
    /// Four prints to a square, the newest in the low byte. Zero is none.
    squares: [[u32; 4]; 64],
    /// The ball of the foot, with the weight on it. A left foot is negative.
    /// Then the way the toes point, the water left and the age in seconds.
    prints: [[Vec4; 2]; PRINTS],
    /// The player's soles, for whatever grows around the legs.
    legs: Vec4,
    /// Where blasts were, with the reach of their soot. See `SNUFFED`.
    scorches: [Vec4; SCARS],
    /// Air that a passing body or a blast has set moving, and how far around.
    /// Then its velocity, and in w how fast it spreads.
    gusts: [[Vec4; 2]; GUSTS],
    /// The table that was knocked last, how wide it is, and the slope of the
    /// wine on it.
    pub(super) slosh: [Vec4; 2],
}

pub(crate) const NONE: Sheet = Sheet {
    squares: [[0; 4]; 64],
    prints: [[Vec4::ZERO; 2]; PRINTS],
    legs: Vec4::ZERO,
    scorches: [Vec4::ZERO; SCARS],
    gusts: [[Vec4::ZERO; 2]; GUSTS],
    slosh: [Vec4::ZERO; 2],
};

#[derive(Clone, Copy)]
struct Print {
    at: Vec3,
    toes: Vec2,
    weight: f32,
    wet: f32,
    born: f32,
}

#[derive(Clone)]
struct Scorch {
    /// The middle of the blast, and how far its soot flies.
    at: Vec4,
    born: f32,
    /// Whatever it blew out.
    wicks: Vec<Vec3>,
}

#[derive(Clone, Default)]
pub(crate) struct Traces {
    prints: VecDeque<Print>,
    /// How wet the player's shoes are.
    soles: f32,
    /// The guests whose shoes are wet, how wet, and how far their walk was.
    guests: BTreeMap<usize, (f32, f32)>,
    scorches: VecDeque<Scorch>,
    pub(super) jolt: Option<Jolt>,
    /// When the player can next run into something.
    pub(super) braced: f32,
}

/// Water left on a sole after one more step.
fn dried(wet: f32) -> f32 {
    if wet * KEPT < 0.05 { 0. } else { wet * KEPT }
}

impl Traces {
    fn press(&mut self, shoe: Shoe, weight: f32, wet: f32, now: f32) {
        if self.prints.len() == PRINTS {
            self.prints.pop_front();
        }
        self.prints.push_back(Print {
            at: shoe.at,
            toes: -heading(shoe.yaw),
            weight,
            wet,
            born: now,
        });
    }

    /// A blast put out whatever burned here on a wick.
    pub(crate) fn snuffed(&self, p: Vec3) -> bool {
        self.scorches
            .iter()
            .any(|s| p.distance(s.at.truncate()) < SNUFFED * s.at.w)
    }

    fn sheet(&self, now: f32) -> Box<Sheet> {
        let mut sheet = Box::new(NONE);
        for (to, from) in sheet.scorches.iter_mut().zip(&self.scorches) {
            *to = from.at;
        }
        for (i, p) in self.prints.iter().enumerate() {
            let age = (now - p.born).max(0.);
            let wet = (p.wet - age / DRIES).max(0.);
            sheet.prints[i] = [
                p.at.extend(p.weight),
                Vec4::new(p.toes.x, p.toes.y, wet, age),
            ];
            let ball = Vec2::new(p.at.x, p.at.z);
            let (toe, heel) = (ball + p.toes * 0.12, ball - p.toes * 0.20);
            let square = |p: Vec2| (p / SQUARE).floor().as_ivec2();
            let (a, b) = (square(toe.min(heel) - 0.08), square(toe.max(heel) + 0.08));
            for (x, z) in (a.x..=b.x).flat_map(|x| (a.y..=b.y).map(move |z| (x, z))) {
                let s = ivec2(x, z).rem_euclid(glam::IVec2::splat(SQUARES));
                let s = (s.x + s.y * SQUARES) as usize;
                let ids = &mut sheet.squares[s / 4][s % 4];
                *ids = *ids << 8 | (i as u32 + 1);
            }
        }
        sheet
    }
}

impl Game {
    /// Everything of this that the shaders need, or nothing in an unused room.
    pub(super) fn traces(&self, dt: f32, body: Option<&Wearer>) -> Option<Box<Sheet>> {
        let gusts = self.gusts(dt);
        let t = &self.traces;
        if t.prints.is_empty() && t.scorches.is_empty() && gusts.is_empty() {
            return None;
        }
        let mut sheet = t.sheet(self.time() + dt);
        sheet.legs = body.map_or(Vec4::ZERO, |b| b.eye.with_y(b.soles).extend(1.));
        for (to, from) in sheet.gusts.iter_mut().zip(gusts) {
            *to = from;
        }
        if let Some(j) = t.jolt {
            sheet.slosh = j.slosh(self.time() + dt, self.mood.gravity);
        }
        Some(sheet)
    }

    /// A blast blackens what faces it and blows out the candles around it.
    pub(crate) fn scorch(&mut self, at: Vec3, radius: f32, force: f32) {
        let reach = 0.5 * radius * force.sqrt();
        let near = |p: &Vec3| p.distance(at) < SNUFFED * reach;
        let table = self.hotel.bulbs.iter();
        let table = table.filter(|b| WICK.contains(&b.rgba[3]));
        let mut wicks: Vec<_> = table
            .map(|b| Vec3::from_slice(&b.pos))
            .filter(|p| near(p) && !self.traces.snuffed(*p))
            .collect();
        for stand in &mut self.world.stands {
            wicks.extend(stand.blow_out(near));
        }
        wicks.truncate(40);
        let born = self.time();
        let scorches = &mut self.traces.scorches;
        if scorches.len() == SCARS {
            scorches.pop_front();
        }
        scorches.push_back(Scorch {
            at: at.extend(reach),
            born,
            wicks,
        });
    }

    /// Smoke off the dead wicks, and dust that is slow to settle.
    pub(super) fn draw_aftermath(&self, b: &mut Batch, dt: f32) {
        for s in &self.traces.scorches {
            let age = self.time() + dt - s.born;
            for (i, &wick) in s.wicks.iter().enumerate() {
                crate::plume::wisp(b, wick, age, i);
            }
            crate::plume::settle(b, s.at.truncate(), s.at.w, age);
        }
    }

    /// Air follows a body and arrives a moment after it.
    fn gusts(&self, dt: f32) -> Vec<[Vec4; 2]> {
        let now = self.time() + dt;
        let eye = self.camera.p;
        let wake = |p: Vec2, floor: f32, v: Vec2| {
            let at = xz(p - v * 0.22, floor + 1.);
            [at.extend(1.5), xz(v, 0.).extend(0.)]
        };
        let dragons = self.hotel.dragons.iter().map(|d| d.gust(now));
        let bursts = self.world.flight.bursts.iter().map(|b| {
            let speed = 11. * b.pressure * (-1.9 * (b.age + dt)).exp();
            [b.at.extend(4. * b.radius), Vec4::W * speed]
        });
        let v = self.body.velocity();
        let player = wake(eye, self.feet, v);
        // Not the bride's, which would blow her veil ahead of her.
        let mut near: Vec<_> = (1..self.people.len())
            .filter(|&i| self.alive(i) && self.people[i].motion.speed > 0.9)
            .map(|i| {
                let m = &self.people[i].motion;
                wake(m.pos, m.floor, heading(m.yaw) * m.speed)
            })
            .collect();
        near.sort_by(|a, b| {
            let far = |g: &[Vec4; 2]| g[0].truncate().distance_squared(xz(eye, 1.));
            far(a).total_cmp(&far(b))
        });
        let jolt = self.traces.jolt.filter(|j| !j.still(now));
        bursts
            .chain(jolt.map(|j| j.gust(now)))
            .chain(dragons)
            .chain((v.length() > 0.6).then_some(player))
            .chain(near)
            .take(GUSTS)
            .collect()
    }

    /// Once the body has moved, indoors or out.
    pub(super) fn step_traces(&mut self) {
        let now = self.time();
        let wet = self.underfoot(self.camera.p, self.feet);
        let body = match &self.excursion {
            // A loop or a wall has no ground that a print could lie on.
            Some(e) if e.detached() => return,
            Some(e) if e.wet() => {
                self.traces.soles = 1.;
                return;
            }
            Some(e) => &e.body,
            None => &self.body,
        };
        let traces = &mut self.traces;
        for (shoe, weight) in body.landed() {
            traces.soles = traces.soles.max(wet);
            traces.press(shoe, weight, traces.soles, now);
            traces.soles = dried(traces.soles);
        }
    }

    /// How wet a sole gets here, from 0 to 1.
    fn underfoot(&self, p: Vec2, floor: f32) -> f32 {
        let liquid = self.liquid.as_deref();
        let spill = liquid.map_or(0., |l| l.underfoot(p, floor)).min(1.);
        let snow = &self.world.snow;
        let over = xz(p, floor + 0.05);
        let open = |s: &Shelter| s.exposed(over, Vec3::NEG_Y);
        if !snow.shelter().is_some_and(open) {
            return spill;
        }
        // Snow melts on a warm sole.
        spill.max(0.8 * snow.wetness()).max(0.6 * snow.cover)
    }

    /// Guests carry water away on their shoes too, and tread in the snow.
    pub(super) fn step_guest_prints(&mut self) {
        let now = self.time();
        for i in 0..CAST {
            let p = &self.people[i];
            let ground = self.underfoot(p.pos, p.floor);
            let known = self.traces.guests.get(&i).copied();
            if !self.alive(i) || p.fallen || known.is_none() && ground < 0.05 {
                self.traces.guests.remove(&i);
                continue;
            }
            // The cycle of the walk clip, and when each foot is flat in it.
            let (clip, bind, flat) = if i % 2 == 0 {
                (1.4545, 1.70, [0.32, 0.80])
            } else {
                (1.2127, 1.83, [0.76, 0.27])
            };
            let size = ACTOR_HEIGHTS[model_id(i)] / bind;
            let cycle = p.travel / (clip * size) + i as f32 * 0.618034;
            let (wet, before) = known.unwrap_or((0., cycle));
            let mut wet = wet.max(ground);
            let (at, yaw, floor) = (p.pos, p.yaw, p.floor);
            let ahead = heading(yaw);
            for (at_phase, side) in flat.into_iter().zip([-1., 1.]) {
                if (cycle - at_phase).floor() == (before - at_phase).floor() {
                    continue;
                }
                let foot = at + (ahead * 0.33 + Vec2::new(-ahead.y, ahead.x) * side * 0.08) * size;
                let shoe = Shoe {
                    at: xz(foot, floor),
                    yaw: yaw + PI,
                    pitch: 0.,
                };
                self.traces.press(shoe, side, wet, now);
                wet = dried(wet);
            }
            if wet > 0. {
                self.traces.guests.insert(i, (wet, cycle));
            } else {
                self.traces.guests.remove(&i);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3Swizzles;

    #[test]
    fn wet_shoes_print_every_step_until_they_have_dried() {
        for outside in [false, true] {
            let mut g = Game::new(613998).unwrap();
            g.start();
            g.set.present.fill(false);
            if outside {
                let flat = "landscape({relief:0,river:0,town:0,forest:0,rocks:0,water:-10})";
                g.rule(&format!("{flat};roam(0,-50)"), 0).unwrap();
            }
            assert!(g.traces(0., None).is_none());
            g.traces.soles = 1.;
            g.input.forward = 1.;
            let mut path = vec![];
            for _ in 0..180 {
                g.tick();
                path.push(g.viewpoint().p);
            }
            let prints = &g.traces.prints;
            assert!((5..12).contains(&prints.len()), "{} prints", prints.len());
            assert!(prints[0].wet > 0.9 && prints.back().unwrap().wet < 0.5);
            let sides = prints.iter().map(|p| p.weight.signum());
            assert!(sides.clone().zip(sides.skip(1)).all(|(a, b)| a != b));
            for (a, b) in prints.iter().zip(prints.iter().skip(1)) {
                let pace = a.at.xz().distance(b.at.xz());
                assert!((0.35..1.3).contains(&pace), "a step of {pace} m");
                let off = path.iter().map(|p| p.distance(a.at.xz()));
                assert!(off.fold(f32::MAX, f32::min) < 0.35, "beside the way walked");
            }

            // Every print is on file where a pixel under the shoe looks for it.
            let sheet = g.traces.sheet(g.time());
            for (i, p) in prints.iter().enumerate() {
                let heel = p.at.xz() - p.toes * 0.17;
                for q in [p.at.xz(), heel] {
                    let s = (q * 2.).floor().as_ivec2() & 15;
                    let ids = sheet.squares[(s.x / 4 + s.y * 4) as usize][(s.x % 4) as usize];
                    assert!(ids.to_le_bytes().contains(&(i as u8 + 1)));
                }
                assert!(sheet.prints[i][1].z <= p.wet);
            }
            let later = g.traces.sheet(g.time() + DRIES);
            assert!(later.prints.iter().all(|p| p[1].z == 0.));

            // Standing still leaves nothing new.
            g.input.forward = 0.;
            (0..60).for_each(|_| g.tick());
            let count = g.traces.prints.len();
            (0..60).for_each(|_| g.tick());
            assert_eq!(g.traces.prints.len(), count);
        }
    }

    #[test]
    fn only_feet_on_the_ground_leave_prints_in_the_snow() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        g.automatic = false;
        g.set.present.fill(false);
        g.set.present[8] = true;
        g.party.claims.fill(None);
        g.people[8].seated = 0.;
        g.people[8].pos = Vec2::ZERO;
        g.people[8].route.clear();
        g.people[8].next = 1e6;
        g.rule("w.snow=1", 0).unwrap();
        g.advance(12.);
        assert!(g.world.snow.cover > 0.15, "{}", g.world.snow.cover);
        g.rule("w.gravity=0", 0).unwrap();
        let at = |x: f32| Vec2::new(-4. + x, -10.5);
        let walk = |g: &mut Game| {
            g.people[8].travel += 0.03;
            g.people[8].pos += Vec2::X * 0.03;
            g.tick();
            g.traces.prints.len()
        };
        // Neither someone who floats over it nor someone who is dead.
        g.feet = 2.;
        g.camera.eye = 3.63;
        g.people[8].pos = at(1.);
        g.people[8].fallen = true;
        for step in 0..60 {
            g.camera.p = at(0.05 * step as f32);
            assert_eq!(walk(&mut g), 0);
        }
        g.people[8].fallen = false;
        let guest = (0..90).map(|_| walk(&mut g)).last().unwrap();
        assert!((2..6).contains(&guest), "{guest} prints");
        // The player walks on the ground, and then is somewhere else at once.
        g.set.present[8] = false;
        g.rule("w.gravity=1", 0).unwrap();
        g.feet = 0.;
        g.camera.eye = 1.63;
        g.camera.p = at(0.);
        g.camera.yaw = PI;
        g.cut_camera();
        g.input.forward = 1.;
        (0..40).for_each(|_| g.tick());
        let own = g.traces.prints.len();
        assert!(own > guest);
        g.camera.p = at(7.);
        g.tick();
        assert!(g.traces.prints.len() <= own + 1);
    }

    #[test]
    fn a_blast_blows_out_the_candles_around_it_and_not_the_far_ones() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        let flames = |g: &Game| -> Vec<Vec3> {
            let stands = g.world.stands.iter().flat_map(|s| s.flames());
            let bulbs = g.view().points.into_iter();
            let bulbs = bulbs.filter(|b| WICK.contains(&b.rgba[3]));
            stands
                .chain(bulbs.map(|b| Vec3::from_slice(&b.pos)))
                .collect()
        };
        let before = flames(&g);
        let at = g.world.stands[0].flames().next().unwrap();
        let rule = format!("blast({{x:{},y:{},z:{}}},1.6,.5)", at.x + 0.9, at.y, at.z);
        g.rule(&rule, 0).unwrap();
        let after = flames(&g);
        let out = &g.traces.scorches[0];
        assert!(!out.wicks.is_empty());
        let reach = SNUFFED * out.at.w;
        let far = |p: &&Vec3| p.distance(out.at.truncate()) >= reach;
        assert!(before.iter().filter(|p| !far(p)).count() >= 5);
        assert_eq!(after.iter().filter(|p| !far(p)).count(), 0);
        assert!(after.iter().any(|p| far(&p)));
    }

    #[test]
    fn a_guest_with_wet_shoes_leaves_a_print_for_every_step() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        for (who, clip) in [(8, 1.4545 / 1.70), (9, 1.2127 / 1.83)] {
            g.traces = Traces::default();
            let stride = clip * ACTOR_HEIGHTS[model_id(who)];
            let from = g.people[who].travel;
            g.traces
                .guests
                .insert(who, (1., from / stride + who as f32 * 0.618034));
            for step in 1..=300 {
                g.people[who].travel = from + 2. * stride * step as f32 / 300.;
                g.people[who].pos.x += 2. * stride / 300.;
                g.people[who].yaw = PI / 2.;
                g.step_guest_prints();
            }
            let prints = &g.traces.prints;
            assert_eq!(prints.len(), 4, "two strides have four steps");
            for (a, b) in prints.iter().zip(prints.iter().skip(1)) {
                assert!(a.weight * b.weight < 0. && b.wet < a.wet);
                assert!((b.at.x - a.at.x - stride / 2.).abs() < 0.1);
            }
        }
    }
}
