//! What happens to the furniture that a body runs into.
use super::{Game, xz};
use crate::{flight::Push, perception::Changes, sound::SoundCue, sound::SoundKind};
use dream_scenery::TablePart;
use glam::{Vec2, Vec3, Vec3Swizzles, Vec4};
use std::f32::consts::TAU;

/// Metres a second at which a hip shifts a chair, and topples a glass.
const SHOVE: f32 = 1.4;
const TOPPLE: f32 = 4.2;
/// See the table in the scenery recipes.
const TABLE: f32 = 1.2;
/// Wine in a round glass swings to and fro this many times a second.
const SLOSH: f32 = 3.2;

/// A knock that a laid table still shows.
#[derive(Clone, Copy)]
pub(super) struct Jolt {
    /// The middle of the table top.
    top: Vec3,
    /// Metres a second, in the direction of the push.
    push: Vec2,
    born: f32,
}

impl Jolt {
    /// Where, how far around, and the slope of the wine there.
    pub(super) fn slosh(&self, now: f32, gravity: f32) -> [Vec4; 2] {
        let t = now - self.born;
        let swing = (TAU * SLOSH * gravity.max(0.).sqrt() * t).sin();
        let push = self.push.clamp_length_max(2.2);
        let slope = -push * (0.16 * swing * (-1.5 * t).exp());
        [self.top.extend(TABLE), slope.extend(0.).extend(0.)]
    }

    /// The table shakes under its candles. To a flame that is moving air.
    pub(super) fn gust(&self, now: f32) -> [Vec4; 2] {
        let t = now - self.born;
        let air = self.push * (0.5 * (TAU * 2.2 * t).cos() * (-2.4 * t).exp());
        [
            (self.top + Vec3::Y * 0.3).extend(1.5),
            xz(air, 0.).extend(0.),
        ]
    }

    pub(super) fn still(&self, now: f32) -> bool {
        now - self.born > 3.
    }
}

impl Game {
    /// `lost` is the part of this tick's walk that something stopped.
    pub(super) fn bump(&mut self, lost: Vec2) {
        let dir = lost.normalize_or_zero();
        // Someone who only leans on a table has no speed left to lose.
        let speed = self.body.velocity().dot(dir);
        let now = self.time();
        if speed < SHOVE || now < self.traces.braced {
            return;
        }
        // The front of the body, just short of whatever is in the way.
        let hip = xz(self.camera.p + dir * 0.2, self.feet + 0.5);
        let push = Push {
            source: hip,
            ray_start: hip,
            radius: 0.3,
            force: 0.28 * speed,
            axis: Some(xz(dir, 0.)),
        };
        let chair = self.scatter_chairs(push, true).is_some();
        if chair {
            self.knock(SoundKind::Scuff, hip.with_y(self.feet + 0.1), speed);
        }
        let table = self
            .hotel
            .service
            .tables
            .iter()
            .enumerate()
            .find_map(|(i, t)| {
                let to = t.frame.w_axis.truncate() - xz(self.camera.p, self.feet);
                let gap = to.xz().length() - TABLE * t.frame.x_axis.truncate().length();
                let ahead = to.xz().normalize_or_zero().dot(dir) > 0.6;
                // A chair in between passes half of the knock on.
                let share = if gap < 0.4 { 1. } else { 0.5 };
                (to.y.abs() < 0.4 && gap < 1.1 && ahead).then_some((i, share))
            });
        if let Some((i, share)) = table {
            self.jolt_table(i, hip, dir * share * speed);
        }
        if chair || table.is_some() {
            self.velocity -= dir * (0.6 * speed);
            self.traces.braced = now + 0.4;
        }
    }

    fn jolt_table(&mut self, table: usize, hip: Vec3, push: Vec2) {
        let t = &self.hotel.service.tables[table];
        let top = t.frame.transform_point3(Vec3::Y * 0.78);
        let nearest = (t.items().iter().enumerate())
            .filter(|(_, item)| matches!(item.part, TablePart::Glass(_)))
            .map(|(i, item)| (i, t.frame.transform_point3(item.at).distance(hip)))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        self.traces.jolt = Some(Jolt {
            top,
            push,
            born: self.time(),
        });
        self.knock(SoundKind::Glass, top, push.length());
        if push.length() > TOPPLE
            && let Some((glass, _)) = nearest
        {
            self.strike_setting(table, glass, false, xz(push.normalize(), 0.), 0.3);
        }
    }

    /// Loud enough to make the people beside it look, and no more.
    fn knock(&mut self, kind: SoundKind, at: Vec3, speed: f32) {
        let cue = SoundCue {
            kind,
            at: Some(at.to_array()),
            slot: None,
            range: (1.6 * speed).clamp(3., 7.),
            volume: (0.13 * speed).clamp(0.2, 0.7),
            pitch: 1.,
        };
        self.emit_sound(cue, &mut Changes::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::bearing;

    /// Runs at a dinner table, and gives the most that its wine leaned.
    fn run_at(chairs: bool, sprint: bool, ticks: usize) -> (f32, Game) {
        let mut g = Game::new(613998).unwrap();
        g.start();
        g.set.present.fill(false);
        let table = crate::hotel::TABLES[3];
        if !chairs {
            g.rule("alter('chair',{hidden:true})", 0).unwrap();
        }
        let out = Vec2::NEG_X;
        g.camera.p = table + out * 3.4;
        g.camera.yaw = bearing(out);
        g.input.forward = 1.;
        g.input.sprint = sprint;
        let mut most = 0_f32;
        for _ in 0..ticks {
            g.tick();
            if let Some(sheet) = g.traces(0., None) {
                most = most.max(sheet.slosh[1].truncate().length());
            }
        }
        (most, g)
    }

    #[test]
    fn a_table_that_is_run_into_rings_once_and_its_wine_settles() {
        let (through_a_chair, _) = run_at(true, false, 90);
        let (most, mut g) = run_at(false, false, 90);
        assert!(0.02 < through_a_chair && through_a_chair < most);
        assert!((0.05..0.35).contains(&most), "wine leaned {most}");
        let first = g.traces.jolt.unwrap().born;
        let heard = g.sounds_since(0).filter(|s| s.kind == SoundKind::Glass);
        assert_eq!(heard.count(), 1);
        // Leaning on it is not another knock.
        for tick in 0..240 {
            g.input.forward = if tick < 120 { 1. } else { 0. };
            g.tick();
        }
        let jolt = g.traces.jolt.unwrap();
        assert_eq!(jolt.born, first);
        assert!(jolt.slosh(g.time(), 1.)[1].length() < 0.01);
    }

    #[test]
    fn wine_swings_slower_when_things_weigh_less_and_not_at_all_when_nothing_does() {
        let jolt = Jolt {
            top: Vec3::ZERO,
            push: Vec2::X,
            born: 0.,
        };
        let crossings = |g: f32| {
            let lean = |i: usize| jolt.slosh(i as f32 / 60., g)[1].x;
            (1..60).filter(|&i| lean(i) * lean(i + 1) < 0.).count()
        };
        assert!(crossings(1.) > crossings(0.2) && crossings(0.2) > 0);
        assert_eq!(crossings(0.), 0);
    }

    #[test]
    fn only_a_sprint_topples_a_glass() {
        for (sprint, spilt) in [(false, false), (true, true)] {
            let (_, g) = run_at(false, sprint, 60);
            let spill = g.mood.fixes.values().any(|f| f.spill.is_some());
            assert_eq!(spill, spilt, "sprint {sprint}");
        }
    }

    #[test]
    fn a_chair_slides_away_from_the_legs_that_hit_it_and_an_undo_leaves_it() {
        let table = crate::hotel::TABLES[3];
        let mut g = Game::new(613998).unwrap();
        g.start();
        g.set.present.fill(false);
        g.rule("alter('chair.19',{x:0,z:0})", 0).unwrap();
        let seat = |g: &Game| {
            g.hotel.solids[g.hotel.chair_solids("chair.19")[0]]
                .center
                .xz()
        };
        let before = seat(&g);
        assert!(before.distance(table) > 3., "{before}");
        g.camera.p = before + Vec2::Y * 1.4;
        g.camera.yaw = 0.;
        g.input.forward = 1.;
        for _ in 0..45 {
            g.tick();
        }
        let slid = before.y - seat(&g).y;
        assert!((0.12..1.2).contains(&slid), "slid {slid} m");
        g.rule("w.snow=.5", 0).unwrap();
        g.quick_effect("undo").unwrap().unwrap();
        g.tick();
        assert!((before.y - seat(&g).y - slid).abs() < 0.05);
    }
}
