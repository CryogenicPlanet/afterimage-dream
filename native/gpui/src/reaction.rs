//! Reflexes interrupt a pose. A witness with room to move can then take
//! a real backward step. A sound never reveals a hidden victim's identity.
use crate::{
    data::{heading, xz},
    game::{DT, Game},
    geometry::hash,
    wardrobe::{CAST, smooth},
};
use glam::{Vec3, Vec3Swizzles};

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Reaction {
    pub(crate) at: Vec3,
    pub(crate) who: Option<usize>,
    // Last heard origin. A falling guest and a report can be metres apart.
    report: Vec3,
    /// The reflex has its own clock so a volley cannot postpone movement.
    jolt: f32,
    pub(crate) witnessed: bool,
    pub(crate) partner: bool,
    stepped: bool,
    decided: bool,
    route_epoch: u32,
    pub(crate) fleeing: bool,
    pub(crate) loud: bool,
    pub(crate) start: f32,
    hold: f32,
    level: f32,
    pub(crate) recoil: f32,
    pub(crate) brace: f32,
    /// Blend the free arm back into the walk as the guest turns to run.
    pub(crate) run: f32,
    /// Blend the hands from the initial reflex into a fighting guard.
    pub(crate) guard: f32,
    pub(crate) ears: bool,
    pub(crate) cover: f32,
    pub(crate) look: f32,
    pub(crate) turn: f32,
    pub(crate) pitch: f32,
    /// How far the danger itself reaches, in metres. Zero for a mere noise.
    threat: f32,
    dragon: bool,
    /// When the knees go. A partner reaches the body first.
    pub(crate) kneel: f32,
    /// Well clear of it: who is next to them and where to take their arm, and
    /// how far this guest has got in doing that and pointing the danger out.
    pub(crate) friend: Option<(usize, Vec3)>,
    pub(crate) point: f32,
}

fn approach(x: &mut f32, goal: f32, rise: f32, fall: f32) {
    *x += (goal - *x).clamp(-DT / fall, DT / rise);
}

const PURSUIT_FLINCH: f32 = 0.36;
/// Seconds before someone who saw a blast or a death can turn on the player.
const SHAKEN: f32 = 4.;

impl Reaction {
    pub(crate) fn thaw(&mut self, frozen_at: f32, now: f32) {
        let elapsed = (now - frozen_at).max(0.);
        self.start += elapsed;
        self.jolt += elapsed;
        self.kneel += elapsed;
        self.hold = (now - self.start).max(0.);
        self.stepped = true;
        self.decided = true;
        self.fleeing = false;
        self.who = None;
        if !self.partner {
            self.loud = false;
            self.witnessed = false;
        }
    }

    /// How far a surviving partner's legs have given way, and how far both
    /// knees have got to the floor. The skin and the collision body share it.
    pub(crate) fn kneeling(&self, now: f32) -> (f32, f32) {
        if !(self.partner && self.witnessed) {
            return (0., 0.);
        }
        let t = (now - self.kneel).max(0.);
        let lower = smooth(0.38, 1.03, t) * smooth(0.18, 0.88, self.cover);
        (lower, lower * smooth(0.55, 1.35, t))
    }

    fn flinch(&mut self, now: f32) -> bool {
        let pulse = (0.0..0.15).contains(&(now - self.jolt));
        approach(
            &mut self.recoil,
            if pulse { self.level } else { 0. },
            0.12,
            0.36,
        );
        pulse
    }

    fn defend(&mut self, now: f32, i: usize, ready: bool) {
        let weight = (now * 4.6 + i as f32 * 2.2).sin();
        let guard = if ready { 1. } else { 0. };
        // Blend the hand targets once. Lower both hands together on departure.
        self.guard = (self.guard + DT / 0.24).min(1.);
        self.run = (self.run - DT / 0.38).max(0.);
        approach(&mut self.look, guard, 0.26, 0.38);
        approach(&mut self.cover, guard * (0.91 + 0.05 * weight), 0.32, 0.4);
        approach(&mut self.brace, guard * (0.36 - 0.07 * weight), 0.38, 0.45);
        self.turn *= 1. - DT * 11.;
        self.pitch *= 1. - DT * 10.;
        self.flinch(now);
        if now >= self.jolt && self.guard == 1. && self.recoil == 0. {
            self.loud = false;
            self.witnessed = false;
        }
    }

    fn perform(&mut self, now: f32, i: usize, seed: u32, eye: Vec3, yaw: f32, pursuing: bool) {
        let age = now - self.start;
        let hold = if pursuing { PURSUIT_FLINCH } else { self.hold };
        let key = seed as usize + i * 173;
        let active = age < hold;
        let danger = !pursuing && !self.partner && (self.loud || self.witnessed);
        let pulse = self.flinch(now);
        let breath = (age * 3.75 + i as f32 * 7.).sin();
        // Check the room after ducking. Look up over an arm, then fold
        // back in. Different latencies keep the whole room off one beat.
        let phase = (age - 0.87 - 0.53 * hash(key + 71)).max(0.);
        let glance = (phase * (2.3 + hash(key + 4)) + 0.31 * (1.8 * phase).sin()).sin();
        let peek = glance * glance.abs();
        let side = if hash(key + 365) > 0.5 { 1. } else { -1. };
        approach(
            &mut self.run,
            if self.fleeing { 1. } else { 0. },
            0.38,
            0.38,
        );
        let brace = if active && pursuing {
            0.32 * self.level
        } else if active && danger {
            let depth = 0.50 + 0.47 * hash(key + 4);
            (depth - 0.22 * peek + 0.075 * breath).min(1.) * self.level.powi(2) * (1. - self.point)
        } else {
            0.
        };
        approach(&mut self.brace, brace, 0.38, 0.61);
        let guard = if (age <= 0.024 && self.cover < 0.12) || !active {
            0.
        } else if age < 0.88 || pulse {
            self.level
        } else if self.partner {
            0.939 + 0.048 * breath
        } else if danger {
            let shield = self.level * (0.936 + 0.05 * breath - 0.080 * peek).min(1.);
            // It takes both arms to run.
            shield + (0.12 - shield) * self.run
        } else {
            (0.70 + 0.12 * breath) * self.level
        };
        approach(
            &mut self.cover,
            guard * (1. - self.point),
            0.33,
            match (pursuing, self.partner) {
                (true, _) => 0.27,
                // It takes a while to get up from the floor.
                (_, true) => 1.6,
                _ => 0.69,
            },
        );
        // Keep the reaction layer live through the turn into a run.
        // Runners look down their path and steal a glance over a shoulder.
        approach(
            &mut self.look,
            if age < hold + 0.26 || self.partner && self.cover > 0.05 {
                1.
            } else {
                0.
            },
            0.25,
            0.56,
        );
        let front = heading(yaw);
        let mut dir = self.at - eye;
        if danger && self.loud && self.witnessed {
            dir = dir.lerp(self.report - eye, peek.max(0.));
        }
        let mut turn = dir.xz().perp_dot(front).atan2(dir.xz().dot(front));
        let mut pitch = (-dir.y).atan2(dir.xz().length());
        if danger {
            let scan = if self.witnessed { 0.28 } else { 0.79 };
            turn += side * scan * peek;
            pitch += 0.07 * breath - 0.13 * peek;
            turn += (0.75 * side * peek.max(0.) - turn) * self.run;
            pitch += (0.03 - pitch) * self.run;
        }
        // A target crossing behind a turning runner can change sign
        // in one tick. Keep the head within a physical turn rate.
        let delta = (turn.clamp(-1.18, 1.18) - self.turn) * (DT * 11.);
        self.turn += delta.clamp(-6. * DT, 6. * DT);
        self.pitch += (pitch.clamp(-0.44, 0.68) - self.pitch) * (DT * 10.);
    }
}

impl Game {
    /// A sharp noise can carry behind an onlooker or through a nearby wall.
    /// A silent fall or ignition needs an unobstructed sight line.
    pub(crate) fn startle_at(&mut self, at: Vec3, loud: bool) {
        self.startle_witnesses(at, loud, None, 0., 18.);
    }
    /// A blast is dangerous well beyond the people it knocks down.
    pub(crate) fn startle_blast(&mut self, at: Vec3, radius: f32) {
        self.startle_witnesses(at, true, None, (1.4 * radius).clamp(3., 7.), 18.);
    }

    // A physical nudge can come from behind. Flinch on contact and take a
    // short recovery step only if the current task and floor allow it.
    pub(crate) fn catch_balance(&mut self, i: usize, source: Vec3, push: Vec3) -> bool {
        let p = &self.people[i];
        if !self.alive(i)
            || p.frozen()
            || p.reaction
                .is_some_and(|r| r.loud || r.witnessed || r.guard > 0.)
        {
            return false;
        }
        let now = self.time();
        let from = p.pos;
        let stride = (push.xz() * 0.44).clamp_length_max(0.85);
        if stride.length() > 0.13
            && !self.occupied(i)
            && let Some(goal) = self.landing_where(i, from + stride, 0.12, |q| {
                (q - from).dot(stride) > 0.
                    && self.nav.straight(from, q)
                    && !self.fleet.blocked(q, p.floor)
            })
        {
            self.people[i].direct(vec![goal], "Regaining balance", now + 0.85);
        }
        let p = &mut self.people[i];
        p.reaction = Some(Reaction {
            at: source,
            start: now,
            jolt: now,
            level: push.length().min(1.),
            hold: 0.56,
            route_epoch: p.epoch,
            ..Default::default()
        });
        true
    }

    pub(crate) fn startle_guest(&mut self, who: usize) {
        self.people[who].reaction = None;
        self.startle_witnesses(self.people[who].cloth(), false, Some(who), 0., 18.);
    }
    /// Somebody takes a knock. Whoever sees it from close enough jumps too.
    pub(crate) fn startle_beside(&mut self, who: usize, reach: f32) {
        self.startle_witnesses(self.people[who].cloth(), false, Some(who), 0., reach);
    }

    fn reaction_line(&self, eye: Vec3, at: Vec3) -> bool {
        self.nav.line(eye, at)
            && self.world.clear_ray(eye, at)
            && self.fleet.clear_ray(eye, at, None)
    }

    /// Something frightening that stays: a dragon does not pass like a noise.
    pub(crate) fn dread(&mut self, i: usize, at: Vec3, threat: f32) {
        let now = self.time();
        let key = self.dream.seed as usize + i * 173;
        let p = &mut self.people[i];
        let r = p.motion.reaction.unwrap_or_default();
        if r.guard > 0. || r.partner || r.threat > 0. && now < r.start + r.hold {
            return;
        }
        let start = now + 0.07 + 0.2 * hash(key + 9);
        p.motion.reaction = Some(Reaction {
            at,
            report: at,
            who: None,
            witnessed: false,
            friend: None,
            start,
            jolt: start,
            kneel: start,
            loud: true,
            stepped: false,
            decided: false,
            fleeing: false,
            threat,
            dragon: true,
            level: (1.15 - 0.2 * p.pos.distance(at.xz()) / threat).clamp(0.45, 1.),
            hold: 3.4 + 2.2 * hash(key + 83),
            route_epoch: p.epoch,
            ..r
        });
        // The head comes round at once. The feet take a moment longer.
        let r = p.motion.reaction.unwrap();
        p.notice.shock = Some((at.xz(), r.start + r.hold));
    }

    pub(crate) fn startle_witnesses(
        &mut self,
        at: Vec3,
        loud: bool,
        who: Option<usize>,
        threat: f32,
        reach: f32,
    ) {
        let now = self.time();
        let range = if loud {
            18.
        } else if self.mood.dark {
            4.5
        } else {
            11.5
        };
        let range = reach.min(range);
        for i in 0..CAST {
            let p = &self.people[i];
            if !self.alive(i) || p.frozen() || p.burning() || p.collapse > 0. {
                continue;
            }
            let eye = p.sight_point(1.56);
            let ray = at - eye;
            let d = ray.length();

            let peripheral = if d < 2.5 { -0.62 } else { -0.15 };
            if d >= range
                || (!loud && heading(p.yaw).dot(ray.xz().normalize_or_zero()) < peripheral)
            {
                continue;
            }
            let clear = self.reaction_line(eye, at);
            if !clear && (!loud || d > 6.5) {
                continue;
            }
            let key = self.dream.seed as usize + i * 173;
            let delay = if loud { 0.043 } else { 0.086 }
                + 0.008 * d
                + hash(key + self.step_no as usize) * (0.146 + 0.011 * d);
            let strength = (1.19 - 0.76 * d / range).min(1.) * if clear { 1. } else { 0.64 };
            let fatal = who.is_some_and(|j| self.people[j].fallen);
            let p = &mut self.people[i];
            if fatal || threat > 0. {
                p.shaken = now + SHAKEN;
            }
            let r = p.motion.reaction.get_or_insert_default();
            if p.hunter.is_none() && r.guard > 0. {
                // A new alarm may interrupt the release after pursuit.
                r.guard = 0.;
                r.loud = false;
                r.witnessed = false;
            }
            // A muzzle report and the sight of its victim share an onset.
            let pending = r.start >= now && r.level > 0.;
            let end = r.start + r.hold;
            let continuing = now < end && (r.loud || r.witnessed) && !pending;
            let fresh = !pending && !continuing;
            let partner = fatal && matches!((i, who), (0, Some(1)) | (1, Some(0)));
            if fresh {
                r.start = now + if r.look > 0. { 0.03 } else { delay };
                r.stepped = false;
                r.decided = false;
                r.fleeing = false;
                r.loud = false;
                r.threat = threat;
                r.dragon = false;
                r.friend = None;
                r.point = 0.;
                r.level = strength;
                r.route_epoch = p.epoch;
            } else if pending {
                r.start = r.start.min(now + delay);
            } else if fatal && (!r.witnessed || (partner && !r.partner)) {
                // Seeing a fall after hearing a sound is a new onset for
                // the gasp and the partner's buckle, even mid-escape.
                r.start = now + 0.03;
            }
            if !fresh && !r.witnessed && !r.partner && threat > r.threat {
                r.threat = threat;
                if continuing && !r.fleeing {
                    r.decided = false;
                }
            }
            if fresh || (partner && !r.partner) {
                r.kneel = r.start;
            }
            // Allow the eyes to reopen even under a rapid series of shots.
            if !continuing {
                r.jolt = r.start;
            } else if loud && now - r.jolt > 0.37 {
                r.jolt = now;
            }
            if loud {
                r.loud = true;
                r.report = at;
            }
            // Choose the gesture before the hands rise. A later sound must
            // not move a palm from the mouth to the opposite side of the head.
            if r.cover < 0.12 {
                r.ears = r.loud && hash(i + 68) < 0.52;
            }
            // Hearing another report cannot erase a known victim. Give
            // a surviving partner's attention to their spouse first.
            if fresh || !r.witnessed || (fatal && !r.partner) {
                r.at = at;
                r.who = who;
                r.witnessed = fatal;
                r.partner = partner;
            }
            r.level = r.level.max(strength);
            let duration = if r.partner {
                13. + 3.5 * hash(key + 83)
            } else if r.witnessed {
                5.6 + 4.1 * hash(key + 83)
            } else if r.loud {
                3.6 + 2.4 * hash(key + 83)
            } else {
                0.48 + 0.78 * hash(key + 83) + 0.42 * r.level
            };
            r.hold = if continuing {
                end.max(now + duration) - r.start
            } else {
                duration
            };
            if continuing
                && r.stepped
                && p.epoch == r.route_epoch
                && let Some((_, until)) = &mut p.notice.shock
                && (*until - end).abs() < 0.001
            {
                *until = r.start + r.hold;
                if (p.next - end).abs() < 0.001 {
                    p.next = *until;
                }
            }
        }
    }

    pub(crate) fn occupied(&self, i: usize) -> bool {
        let p = &self.people[i];
        self.mood.fire
            || self.at_chat(i)
            || self.set.working(i)
            || self.director.owns(i)
            || p.hunter.is_some()
            || self.unrest.intercepted(i)
            || p.follow.is_some()
            || p.errand.is_some()
            || self.time() < p.directed
            || p.seated > 0.
    }

    // A few people stay under cover. Others turn and run after hesitating.
    // Reserve space like any other guest and never send someone right through
    // the person they just saw fall or the source of the shot.
    fn scatter(&mut self, i: usize, r: &mut Reaction) {
        let key = self.dream.seed as usize + i * 173;
        // Inside its reach nobody stays to look.
        let panic = r.threat > 0.;
        if self.occupied(i)
            || self.people[i].epoch != r.route_epoch
            || !panic
                && hash(key + 201)
                    > if r.witnessed {
                        0.72
                    } else {
                        0.28 + 0.5 * r.level
                    }
        {
            return;
        }
        let pos = self.people[i].pos;
        let at = r.at.xz();
        let report = r.report.xz();
        let mut away = (pos - at).normalize_or(-heading(self.people[i].yaw));
        if r.loud {
            away = (away + (pos - report).normalize_or_zero() * 0.56).normalize_or_zero();
        }
        let length = 3.8 + hash(key + 103) * 2.1 + 0.6 * r.threat;
        let side = if hash(key + 365) > 0.5 { 1. } else { -1. };
        for bias in [0.39 * side, -0.78 * side, 1.2 * side] {
            let to = pos + (away + away.perp() * bias).normalize_or_zero() * length;
            let Some(end) = self.landing_where(i, to, 2.65, |q| {
                q.distance(at) > pos.distance(at) + 1.35
                    && (!r.loud || q.distance(report) > pos.distance(report))
            }) else {
                continue;
            };
            let Some(route) = self.nav.approach(pos, end) else {
                continue;
            };
            let mut last = pos;
            let mut distance = 0.;
            let safe = route.iter().rev().all(|&next| {
                let leg = next - last;
                let clear = |danger: glam::Vec2| {
                    let t =
                        ((danger - last).dot(leg) / leg.length_squared().max(1e-6)).clamp(0., 1.);
                    (last + t * leg).distance(danger) >= 0.86_f32.min(pos.distance(danger)) - 0.01
                };
                let ok = clear(at) && (!r.loud || clear(report));
                distance += leg.length();
                last = next;
                ok
            });
            if safe && distance < length * 1.76 {
                let p = &mut self.people[i];
                p.direct(route, "Running for cover", r.start + r.hold);
                r.fleeing = true;
                r.route_epoch = p.epoch;
                return;
            }
        }
    }

    /// Up close people run, further off they back away with an arm up, and
    /// well clear they point it out and take hold of whoever is beside them.
    fn face_threat(&mut self, i: usize, r: &mut Reaction) {
        let from = self.people[i].pos;
        let at = r.at.xz();
        let distance = from.distance(at);
        if distance < r.threat {
            self.scatter(i, r);
            return;
        }
        if self.occupied(i) || self.people[i].epoch != r.route_epoch {
            return;
        }
        let key = self.dream.seed as usize + i * 173;
        let until = r.start + r.hold;
        let away = (from - at).normalize_or(-heading(self.people[i].yaw));
        if distance < 2. * r.threat {
            let stride = 1.2 + 1.3 * hash(key + 21);
            let Some(goal) = self.landing_where(i, from + away * stride, 0.8, |q| {
                q.distance(at) > distance + 0.5 && self.nav.straight(from, q)
            }) else {
                return;
            };
            self.people[i].direct(vec![goal], "Backing away", until);
        } else {
            let friend = (0..CAST)
                .filter(|&j| {
                    i != j && self.alive(j) && !self.people[j].frozen() && !self.occupied(j)
                })
                .map(|j| (j, self.people[j].pos))
                .filter(|&(_, p)| p.distance(from) < 2.8 && self.nav.straight(from, p))
                .min_by(|a, b| a.1.distance(from).total_cmp(&b.1.distance(from)));
            let Some((j, beside)) = friend else {
                return;
            };
            // Close the gap from whichever side they are standing.
            let gap = crate::crowd::separation(i, j) + 0.03;
            let q = beside + (from - beside).normalize_or(away.perp()) * gap;
            let free = self.nav.clear(q)
                && self.nav.straight(from, q)
                && (0..CAST).all(|k| {
                    k == i
                        || !self.alive(k)
                        || self.people[k].pos.distance(q) > crate::crowd::separation(i, k)
                });
            if from.distance(q) > 0.1 && free {
                self.people[i].direct(vec![q], "Holding on to a friend", until);
            }
            r.friend = Some((j, xz(beside, self.people[j].floor + 1.22)));
            r.hold = r.hold.max(self.time() - r.start + 3.6);
        }
        r.route_epoch = self.people[i].epoch;
    }

    /// Nobody stands and watches their own husband or wife fall. They go down
    /// beside them, and only then do the knees give way.
    fn join_fallen(&mut self, i: usize, r: &mut Reaction) -> bool {
        let from = self.people[i].pos;
        let body = r.at.xz();
        let Some(who) = r.who.filter(|_| from.distance(body) < 9. && !self.occupied(i)) else {
            return false;
        };
        // Kneel at their side, never over the face or the feet.
        let across = heading(self.people[who].yaw).perp();
        let beside = body + across * (from - body).dot(across).signum() * 0.96;
        let Some(goal) = self.landing_where(i, beside, 0.3, |q| {
            (q - body).dot(across).abs() > 0.8 && q.distance(body) < 1.3
        }) else {
            return false;
        };
        let distance = from.distance(goal);
        let Some(route) = self.nav.approach(from, goal) else {
            return false;
        };
        let now = self.time();
        r.hold = now - r.start + distance / 2.2 + 13.;
        r.fleeing = true;
        self.people[i].direct(route, "Running to the fallen guest", r.start + r.hold);
        self.people[i].notice.shock = Some((body, r.start + r.hold));
        r.route_epoch = self.people[i].epoch;
        true
    }

    fn recoil_step(&mut self, i: usize, r: Reaction) {
        if self.occupied(i) {
            return;
        }
        let at = r.at.xz();
        let pos = self.people[i].pos;
        let distance = pos.distance(at);
        let away = (pos - at).normalize_or(-heading(self.people[i].yaw));
        let key = self.dream.seed as usize + i * 173;
        let stride = if r.partner {
            // A half-step before the knees buckle keeps the train grounded.
            0.36
        } else {
            0.59 + 0.66 * hash(key + 21)
        };
        let target = if distance < 8.4 && (r.witnessed || hash(key + 131) < 0.74) {
            let offset = away * stride + away.perp() * (hash(key + 56) - 0.5) * 0.54;
            self.landing_where(i, pos + offset, stride * 0.77, |q| {
                q.distance(at) > distance + 0.21
                    && q.distance(pos) < stride + 0.32
                    && self.nav.straight(pos, q)
            })
        } else {
            None
        };
        let until = r.start + r.hold;
        let p = &mut self.people[i];
        p.notice.shock = Some((at, until));
        if r.witnessed || target.is_some() || p.route.is_empty() {
            let activity = if r.witnessed {
                "Watching the fallen guest"
            } else if target.is_none() {
                "Listening for danger"
            } else {
                "Backing away from the noise"
            };
            p.direct(target.into_iter().collect(), activity, until);
        }
    }

    pub(crate) fn step_reactions(&mut self) {
        let now = self.time();
        for i in 0..CAST {
            let p = &self.people[i];
            if p.frozen() {
                continue;
            }
            let pursuing = p.hunter.is_some();
            let swinging = p.swing.abs() > 0.001;
            let guard_step = pursuing
                && p.pos.distance_squared(self.camera.p) < 1.01_f32.powi(2)
                && p.route
                    .first()
                    .is_some_and(|dest| dest.distance_squared(self.camera.p) < 0.90_f32.powi(2))
                && self.sight_of_player(i);
            let ready = pursuing
                && (swinging || ((p.route.is_empty() || guard_step) && p.attention > 0.1 && p.alarm));
            if p.reaction.is_none() && !ready {
                continue;
            }
            if !self.alive(i) || p.burning() || p.collapse > 0. {
                self.people[i].reaction = None;
                continue;
            }
            let mut r = p.reaction.unwrap_or(Reaction {
                guard: 1.,
                ..Default::default()
            });
            let age = now - r.start;
            // A later instruction owns the route and the facing. Release
            // only the shock this reaction put there.
            let redirected = self.people[i].epoch != r.route_epoch;
            if redirected
                && r.stepped
                && let Some((_, end)) = self.people[i].notice.shock
                && (end - (r.start + r.hold)).abs() < 0.001
            {
                self.people[i].notice.shock = None;
            }
            if r.fleeing && (redirected || self.occupied(i) || self.people[i].route.is_empty()) {
                r.fleeing = false;
            }
            if r.dragon
                && !self
                    .mood
                    .props
                    .iter()
                    .any(|p| p.asset == "dragon" && p.at().distance_squared(r.at.xz()) < 1.)
            {
                let end = r.start + r.hold;
                r.dragon = false;
                r.threat = 0.;
                r.loud = false;
                r.fleeing = false;
                r.friend = None;
                let p = &mut self.people[i];
                if let Some((_, until)) = p.notice.shock
                    && (until - end).abs() < 0.001
                {
                    p.notice.shock = None;
                }
                if p.epoch == r.route_epoch
                    && matches!(
                        p.activity.as_str(),
                        "Running for cover" | "Backing away" | "Holding on to a friend"
                    )
                {
                    p.route.clear();
                }
                if age < 0. {
                    p.reaction = None;
                    continue;
                }
                r.hold = r.hold.min(age - 0.26);
            }
            // Pick up the flinch before the hands drop. Only the striking
            // arm leaves guard. The hit and route still belong to pursue().
            if r.guard > 0. || ready && (swinging || age >= PURSUIT_FLINCH) {
                r.defend(now, i, ready);
                self.people[i].reaction = (ready || r.look > 0.).then_some(r);
                continue;
            }
            if age < 0. {
                continue;
            }
            let eye = self.people[i].sight_point(1.56);
            // Follow a coat down to the floor, or until it disappears.
            if let Some(who) = r.who {
                if r.witnessed && !self.people[who].fallen {
                    r.witnessed = false;
                    r.partner = false;
                    let end = r.start + r.hold;
                    r.hold = r.hold.min(age + 0.36);
                    let listener = &mut self.people[i];
                    if let Some((_, until)) = listener.notice.shock
                        && (until - end).abs() < 0.001
                    {
                        listener.notice.shock = None;
                        if (listener.next - end).abs() < 0.001 {
                            listener.next = r.start + r.hold;
                        }
                    }
                }
                let at = self.people[who].cloth();
                if at.distance_squared(r.at) > 0.01 {
                    if self.reaction_line(eye, at) {
                        r.at = at;
                    } else {
                        r.who = None;
                    }
                }
            }
            if r.partner && r.fleeing {
                // Not until they get there.
                r.kneel = now;
            }
            let mut show = false;
            if let Some((j, arm)) = &mut r.friend {
                let (me, them) = (&self.people[i], &self.people[*j]);
                let apart = me.pos - them.pos;
                if !self.alive(*j) {
                    r.friend = None;
                } else if apart.length() < 0.95 {
                    show = r.decided && !r.fleeing && age < r.hold.min(4.6);
                    *arm = xz(them.pos + apart.normalize_or_zero() * 0.2, them.floor + 1.2);
                }
            }
            approach(&mut r.point, if show { 1. } else { 0. }, 0.45, 0.7);
            r.perform(now, i, self.dream.seed, eye, self.people[i].yaw, pursuing);
            if !r.stepped && age > 0.21 + 0.28 * hash(i + 474) {
                r.stepped = true;
                let shocked = !pursuing && !redirected && (r.loud || r.witnessed);
                if shocked && !(r.partner && self.join_fallen(i, &mut r)) {
                    self.recoil_step(i, r);
                    r.route_epoch = self.people[i].epoch;
                }
            }
            if !r.decided && age > 0.71 + 0.59 * hash(i + 194) {
                r.decided = true;
                r.friend = None;
                if age < r.hold && !r.partner && !pursuing && (r.loud || r.witnessed) {
                    if r.threat > 0. {
                        self.face_threat(i, &mut r);
                    } else {
                        self.scatter(i, &mut r);
                    }
                }
            }
            if !pursuing
                && let Some((p, end)) = &mut self.people[i].notice.shock
                && (*end - (r.start + r.hold)).abs() < 0.001
            {
                *p = r.at.xz();
            }
            self.people[i].reaction = (r.look > 0. || r.cover > 0.).then_some(r);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        data::{Resources, bearing},
        life::Effect,
        navigation::Solid,
        perception::Changes,
        wardrobe::{Held, Wardrobe},
    };
    use glam::{Vec2, vec2, vec3};

    fn scene() -> Game {
        let mut g = Game::new(613998).unwrap();
        g.start();
        g
    }

    #[test]
    fn signal_needs_eyes_or_ears_and_falls_off_with_range() {
        let mut g = scene();
        let at = vec3(0., 1.45, 0.);
        for (i, z) in [
            (0, 2.),
            (3, 3.),
            (9, 5.),
            (10, 8.),
            (11, 24.),
            (12, 3.),
            (13, 3.),
        ] {
            g.people[i].pos = vec2(0., z);
            g.people[i].yaw = std::f32::consts::PI;
        }
        g.people[3].yaw = 0.;
        g.people[12].fallen = true;
        g.set.present[13] = false;
        g.startle_at(at, false);
        assert!(g.people[0].reaction.is_some() && g.people[9].reaction.is_some());
        assert!(g.people[3].reaction.is_none() && g.people[11].reaction.is_none());
        for p in &mut g.people {
            p.reaction = None;
        }
        g.nav.solids.push(Solid::base(0., 1., 2., 3., 0.25));
        g.startle_at(at, false);
        assert!(g.people[0].reaction.is_none());
        g.startle_at(at, true);
        assert!(g.people[0].reaction.is_some() && g.people[3].reaction.is_some());
        assert!(g.people[10].reaction.is_none());
        let muffled = g.people[0].reaction.unwrap();
        assert!(muffled.who.is_none() && !muffled.witnessed);
        g.nav.solids.pop();
        g.startle_at(at, true);
        let near = g.people[0].reaction.unwrap();
        let far = g.people[10].reaction.unwrap();
        assert!(near.level > far.level && near.level > muffled.level);
        assert!(
            [11, 12, 13]
                .into_iter()
                .all(|i| g.people[i].reaction.is_none())
        );
    }

    #[test]
    fn burning_or_falling_interrupts_the_witness_without_redirecting_others() {
        let mut g = scene();
        g.people[0].pos = vec2(0., 2.);
        g.people[0].yaw = std::f32::consts::PI;
        g.people[1].pos = Vec2::ZERO;
        g.people[0].direct(vec![vec2(1., 2.)], "Waiting", 8.);
        let mut facts = Changes::default();
        for effect in [Effect::Ignite, Effect::Kill] {
            g.people[0].reaction = None;
            g.affect(1, effect, &mut facts).unwrap();
            assert!(g.people[0].reaction.is_some() && g.people[1].reaction.is_none());
            assert_eq!(g.people[0].route, [vec2(1., 2.)]);
        }
        g.affect(0, Effect::Kill, &mut facts).unwrap();
        g.tick();
        assert!(g.people[0].reaction.is_none() && g.people[0].collapse > 0.);
    }

    #[test]
    fn repeated_blast_keeps_hands_up_and_yields_to_pursuit() {
        let mut g = scene();
        let at = vec3(0., 1.4, 3.);
        g.startle_at(at, true);
        g.advance(0.54);
        let raised = g.people[0].reaction.unwrap().cover;
        assert!(raised > 0.85);
        g.startle_at(at, true);
        g.tick();
        assert!(g.people[0].reaction.unwrap().cover >= raised);
        g.people[0].hunter = Some(Default::default());
        g.people[0].swing = -0.2;
        g.step_reactions();
        assert!(g.people[0].reaction.is_some_and(|r| r.guard > 0.));
        assert_eq!(g.people[0].swing, -0.2);
    }

    #[test]
    fn a_turn_during_the_reach_does_not_flip_the_wrist() {
        let wardrobe = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
        let mut last = None::<glam::Quat>;
        for tick in 0..30 {
            let t = tick as f32 * DT;
            let motion = crate::wardrobe::Motion {
                gait: 1.,
                travel: 1.65 * t,
                alarm: true,
                reaction: Some(Reaction {
                    look: (t / 0.25).min(1.),
                    recoil: (t / 0.12).min((0.51 - t) / 0.36).min(1.),
                    cover: (t / 0.33).min(1.),
                    loud: true,
                    turn: 1.15 * (t * 3.1 + 8.).sin(),
                    pitch: 0.3 + 0.35 * (t * 2. + 8.).cos(),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let pose = wardrobe.sample(6, &motion, 1. + t, Default::default());
            let wrist = glam::Quat::from_mat4(&pose.bones[18]);
            if let Some(prev) = last {
                assert!(prev.angle_between(wrist) < 0.75);
            }
            last = Some(wrist);
        }
    }

    #[test]
    fn new_directions_win_during_hesitation_and_escape() {
        let mut g = shooting();
        let instruction = vec![vec2(0.2, 4.)];
        g.people[5].direct(instruction, "On my way", 14.);
        let issued = g.people[5].epoch;
        g.advance(1.65);
        assert_eq!(g.people[5].epoch, issued);
        assert_eq!(g.people[5].activity, "On my way");
        let runner = g
            .people
            .iter_mut()
            .find(|p| p.reaction.is_some_and(|r| r.fleeing))
            .unwrap();
        assert!(runner.notice.shock.is_some());
        runner.direct(vec![], "Reporting back", 14.);
        let epoch = runner.epoch;
        g.tick();
        let p = g
            .people
            .iter()
            .find(|p| p.activity == "Reporting back")
            .unwrap();
        assert_eq!(p.epoch, epoch);
        assert!(p.notice.shock.is_none() && !p.reaction.is_some_and(|r| r.fleeing));
    }

    fn shooting() -> Game {
        let mut g = scene();
        // These animation measurements track specific rigs frame by frame.
        // Block the witnesses and the three sparring partners at the same
        // tables regardless of how the live reception distributes outfits.
        let mut occupied: Vec<_> = g.people[..crate::data::NAMES.len()]
            .iter()
            .map(|p| p.pos)
            .collect();
        for i in crate::data::NAMES.len()..CAST {
            let (p, yaw) = crate::crowd::table_party(&g.nav, &occupied, 613998, i);
            g.people[i].pos = p;
            g.people[i].yaw = yaw;
            occupied.push(p);
        }
        let mut g = open_fire(g);
        // Three who came running from outside, rather than out of shock.
        g.stand_down();
        for p in &mut g.people[8..=10] {
            p.shaken = 0.;
        }
        g.turn_crowd();
        g
    }

    fn open_fire(mut g: Game) -> Game {
        g.rule("equip('pistol')", 0).unwrap();
        g.advance(0.3);
        g.camera.p = vec2(-3.35, 5.5);
        g.camera.yaw = bearing(g.camera.p - vec2(-1.6, 2.4));
        g.camera.pitch = -0.098;
        g.advance(23. / 30.);
        g.use_equipment();
        g
    }

    #[test]
    fn live_reception_recruits_nearby_pursuers_and_their_strikes_land() {
        // No fixed blocking here. The closest three people and the one who
        // actually reaches the player depend on traffic through the aisle.
        let mut g = open_fire(scene());
        let mut raised = false;
        let mut contact = false;
        for _ in 0..240 {
            let prev = g.hits;
            g.tick();
            raised |= g
                .people
                .iter()
                .any(|p| p.hunter.is_some() && p.reaction.is_some_and(|r| r.guard > 0.8));
            if g.hits > prev {
                contact = true;
                assert!(g.people.iter().any(|p| p.hunter.is_some()
                    && p.swing > 0.99
                    && p.pos.distance(g.camera.p) < 1.1));
            }
        }
        assert!(raised && contact);
    }

    #[test]
    fn a_salvo_does_not_restart_the_escape_or_erase_a_witness() {
        let mut g = shooting();
        let origin = crate::data::xz(g.camera.p, g.camera.eye);
        let start: [_; CAST] = std::array::from_fn(|i| g.people[i].pos);
        let onset = g.people[0].reaction.unwrap().start;
        for _ in 0..20 {
            g.advance(0.11);
            let running: [_; CAST] = std::array::from_fn(|i| {
                let p = &g.people[i];
                (p.reaction.is_some_and(|r| r.fleeing), p.epoch)
            });
            g.startle_at(origin, true);
            for (p, (fleeing, epoch)) in g.people.iter().zip(running) {
                if fleeing {
                    assert!(p.reaction.is_some_and(|r| r.fleeing));
                    assert_eq!(p.epoch, epoch);
                }
            }
        }
        let partner = g.people[0].reaction.unwrap();
        assert!(partner.partner && partner.witnessed && partner.start == onset);
        assert!(partner.cover > 0.8);
        let escaped = g
            .people
            .iter()
            .zip(start)
            .filter(|(p, old)| p.reaction.is_some_and(|r| r.fleeing) && p.pos.distance(*old) > 1.5)
            .count();
        assert!(escaped >= 3, "{escaped} guests broke away");
    }

    #[test]
    fn witnesses_keep_moving_under_cover_and_pursuers_still_strike() {
        let mut g = shooting();
        let wardrobe = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
        let mut scan = 0_f32;
        let mut first = None;
        let mut strike = false;
        let mut runs = 0;
        for frame in 23..84 {
            g.advance(1. / 30.);
            let hunter = &g.people[10];
            for fighter in g
                .people
                .iter()
                .filter(|p| p.hunter.is_some() && p.swing.abs() > 0.001)
            {
                assert!(fighter.reaction.is_some_and(|r| r.guard > 0.));
                strike = true;
            }
            if frame < 60 {
                continue;
            }
            for i in [33, 34, 4, 20, 10] {
                let m = &g.people[i].motion;
                let pose = wardrobe.sample(i, m, g.time(), Default::default());
                let joints = &wardrobe.actors()[crate::wardrobe::model_id(i)].joints;
                let head = pose.bones[26].transform_point3(joints[26]);
                let reach = pose.palms[0]
                    .distance(head)
                    .min(pose.palms[1].distance(head));
                if i == 10 {
                    if frame >= 80 {
                        assert!(hunter.hunter.is_some() && reach < 0.58, "recovery {reach}");
                    }
                } else if matches!(i, 4 | 20) {
                    if m.reaction.is_some_and(|r| r.fleeing) {
                        runs += 1;
                        // Both elbows are bent and pump between hip and chin.
                        let hands = pose.palms.map(|p| head.y - p.y);
                        assert!(
                            hands.iter().all(|&down| (0.02..0.8).contains(&down)),
                            "runner {i} frame {frame}: {hands:?}"
                        );
                    }
                } else {
                    let off = wardrobe.sample(
                        i,
                        &crate::wardrobe::Motion {
                            reaction: None,
                            ..*m
                        },
                        g.time(),
                        Default::default(),
                    );
                    let dip = off.bones[26].transform_point3(joints[26]).y - head.y;
                    assert!(
                        reach < 0.30 && dip > 0.085,
                        "guest {i} frame {frame}: reach {reach}, dip {dip}"
                    );
                    for foot in [29, 32] {
                        assert!(pose.bones[foot].abs_diff_eq(off.bones[foot], 0.0003));
                    }
                    if i == 33 {
                        let facing = pose.bones[26].transform_vector3(Vec3::Z);
                        scan = scan.max(facing.angle_between(*first.get_or_insert(facing)));
                    }
                }
            }
        }
        assert!(
            strike && g.hits > 0 && runs >= 10 && scan > 0.19,
            "runs {runs}, scan {scan}"
        );
    }

    #[test]
    fn close_pursuers_stay_braced_through_windup_contact_and_recovery() {
        let mut g = shooting();
        let wardrobe = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
        // All three close in. Just one commits at a time and the others
        // keep their fists up through the first attack and recovery.
        let mut contacts = Vec::new();
        let mut previous = [None; 3];
        for tick in 1..=210 {
            let prev = g.hits;
            g.tick();
            let mut extended = 0;
            if tick < 42 {
                continue;
            }
            for (i, last) in (8..=10).zip(&mut previous) {
                let m = &g.people[i].motion;
                let pose = wardrobe.sample(i, m, g.time(), Default::default());
                let off = wardrobe.sample(
                    i,
                    &crate::wardrobe::Motion {
                        reaction: None,
                        swing: 0.,
                        ..*m
                    },
                    g.time(),
                    Default::default(),
                );
                let joints = &wardrobe.actors()[crate::wardrobe::model_id(i)].joints;
                let head = pose.bones[26].transform_point3(joints[26]);
                let dip = off.bones[26].transform_point3(joints[26]).y - head.y;
                let guard = pose.palms[usize::from(m.offhand)].distance(head);
                assert!(
                    dip > 0.07 && guard < 0.46,
                    "guest {i}, tick {tick}: dip {dip}, guard {guard}"
                );
                for j in [29, 32] {
                    assert!(pose.bones[j].abs_diff_eq(off.bones[j], 0.0003));
                }
                if m.swing > 0.99 {
                    extended += 1;
                    if prev != g.hits {
                        contacts.push((tick, i));
                    }
                    let reach = (pose.palms[usize::from(!m.offhand)] - head)
                        .xz()
                        .dot(heading(m.yaw));
                    assert!(reach > 0.43, "guest {i}, tick {tick}: reach {reach}");
                }
                if let Some(prior) = last.replace(pose.palms) {
                    for (a, b) in pose.palms.into_iter().zip(prior) {
                        assert!(
                            a.distance(b) < 0.11,
                            "guest {i}, tick {tick}: hand jump {}",
                            a.distance(b)
                        );
                    }
                }
            }
            assert!(extended <= 1, "no synchronized punches");
            if prev != g.hits {
                assert_eq!(extended, 1, "hit without contact");
            }
        }
        assert_eq!(g.hits, 2);
        assert_eq!(contacts.len(), 2);
        assert_eq!(contacts[0].0, 81);
        assert!(
            (102..=119).contains(&(contacts[1].0 - contacts[0].0)),
            "{contacts:?}"
        );
        assert_ne!(contacts[0].1, contacts[1].1);
        g.stand_down();
        g.blood(-2);
        g.advance(0.5);
        assert!(
            g.people[8..=10]
                .iter()
                .all(|p| p.reaction.is_none() && p.swing == 0.)
        );
    }

    #[test]
    fn taking_guard_releases_the_old_escape_then_yields_to_a_new_alarm() {
        let mut g = shooting();
        g.advance(1.65);
        let i = (8..CAST)
            .find(|&i| g.people[i].reaction.is_some_and(|r| r.fleeing))
            .unwrap();
        let runner = &mut g.people[i];
        assert!(runner.notice.shock.is_some());
        runner.hunter = Some(Default::default());
        runner.direct(vec![], "Pursuing the dreamer", f32::INFINITY);
        runner.swing = -0.1;
        g.step_reactions();
        let p = &g.people[i];
        assert!(p.notice.shock.is_none() && !p.reaction.unwrap().fleeing);
        g.stand_down();
        g.blood(-2);
        g.step_reactions();
        assert!(g.people[i].reaction.is_some_and(|r| r.cover > 0.));
        g.startle_at(g.people[i].sight_point(1.4), true);
        g.advance(0.55);
        let r = g.people[i].reaction.unwrap();
        assert!(r.guard == 0. && r.loud && r.cover > 0.8);
    }

    #[test]
    fn gunshot_reaches_the_cast_and_mira_keeps_the_bouquet() {
        let mut g = shooting();
        let places: [_; CAST] = std::array::from_fn(|i| g.people[i].pos);
        g.advance(0.1);
        assert!(!g.alive(1) && g.hunted());
        let mut starts: Vec<_> = g
            .people
            .iter()
            .filter_map(|p| p.reaction.map(|r| (r.start / DT).round() as i32))
            .collect();
        assert!(starts.len() > 20);
        starts.sort();
        starts.dedup();
        assert!(starts.len() >= 4);
        g.advance(0.35);
        let wardrobe = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
        let m = g.people[0].motion;
        let pose = wardrobe.sample(0, &m, g.time(), Default::default());
        let off = wardrobe.sample(
            0,
            &crate::wardrobe::Motion {
                reaction: None,
                ..m
            },
            g.time(),
            Default::default(),
        );
        let (item, grip) = pose.held.unwrap();
        assert_eq!(item, Held::Bouquet);
        assert!(
            pose.palms[0].distance(grip.transform_point3(vec3(-0.045, -0.047, -0.003))) < 0.003
        );
        assert!(pose.palms[1].y - off.palms[1].y > 0.20);
        for j in [29, 32] {
            assert!(pose.bones[j].abs_diff_eq(off.bones[j], 0.0001));
        }
        assert!(g.people[1].reaction.is_none());
        g.advance(0.55);
        let reaction = g.people[0].reaction.unwrap();
        assert!(reaction.pitch > 0.43 && reaction.at.y < 0.3);
        g.advance(2.25);
        let r = g.people[0].reaction.expect("partner keeps watching");
        assert!(r.partner && r.cover > 0.8 && r.look > 0.9);
        let moved = g
            .people
            .iter()
            .zip(places)
            .filter(|(p, q)| {
                p.reaction.is_some() && p.hunter.is_none() && p.pos.distance(*q) > 0.23
            })
            .count();
        assert!(moved >= 3, "{moved} witnesses moved");
        let fled = g
            .people
            .iter()
            .zip(places)
            .filter(|(p, q)| p.hunter.is_none() && p.reaction.is_some() && p.pos.distance(*q) > 1.5)
            .count();
        assert!(fled >= 3, "{fled} witnesses got clear");
        assert!(g.people.iter().filter(|p| p.reaction.is_some()).count() > 8);
    }

    /// One guest with room behind them and the danger in front.
    fn alone(distance: f32) -> Game {
        let mut g = scene();
        g.set.present.fill(false);
        g.set.present[6] = true;
        g.people[6].pos = vec2(0., distance - 5.);
        g.people[6].yaw = std::f32::consts::PI;
        g.people[6].direct(vec![], "Greeting guests", 60.);
        g
    }

    #[test]
    fn fear_falls_off_with_distance() {
        let at = vec3(0., 1.4, -5.);
        // Blast radius 3.4 m is dangerous to 4.8 m, frightening to 9.5 m.
        let run = |distance| {
            let mut g = alone(distance);
            g.startle_blast(at, 3.4);
            let (mut fled, mut back) = (false, false);
            for _ in 0..150 {
                g.tick();
                fled |= g.people[6].reaction.is_some_and(|r| r.fleeing);
                back |= g.people[6].activity == "Backing away";
            }
            (fled, back, g.people[6].pos.distance(at.xz()) - distance)
        };
        let (fled, _, moved) = run(3.2);
        assert!(fled && moved > 2.5, "close: {moved}");
        let (fled, back, moved) = run(7.);
        assert!(!fled && back && (0.8..3.8).contains(&moved), "mid: {moved}");
        let (fled, back, moved) = run(11.);
        assert!(!fled && !back && moved < 1.6, "far: {moved}");
    }

    #[test]
    fn at_a_distance_they_point_it_out_to_whoever_is_beside_them() {
        let wardrobe = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
        let at = vec3(0., 1.4, -5.);
        let mut g = alone(11.);
        g.set.present[7] = true;
        g.people[7].pos = vec2(1.6, 6.2);
        g.people[7].yaw = std::f32::consts::PI;
        g.people[7].direct(vec![], "Greeting guests", 60.);
        g.startle_blast(at, 3.4);
        let mut shown = 0;
        for _ in 0..240 {
            g.tick();
            let p = &g.people[6];
            let Some(r) = p.reaction.filter(|r| r.point > 0.98) else {
                continue;
            };
            shown += 1;
            let (_, arm) = r.friend.unwrap();
            assert!(p.pos.distance(g.people[7].pos) < 0.95);
            let pose = wardrobe.sample(6, &p.motion, g.time(), Default::default());
            let near = pose.palms[0].distance(arm).min(pose.palms[1].distance(arm));
            assert!(near < 0.2, "{near} m from the arm");
            let chest = xz(p.pos, p.floor + 1.4);
            let out = pose
                .palms
                .iter()
                .map(|&q| (q - chest).dot((at - chest).normalize()))
                .fold(0., f32::max);
            assert!(out > 0.45, "pointing hand only {out} m out");
        }
        assert!(shown > 40, "pointed for {shown} ticks");
    }

    #[test]
    fn a_death_leaves_nobody_ready_to_hunt_for_four_seconds() {
        let mut g = open_fire(scene());
        assert!(g.people[1].fallen);
        let died = g.time();
        let saw: Vec<_> = (0..CAST).filter(|&i| g.people[i].shaken > died).collect();
        assert!(saw.len() > 5);
        while g.time() < died + SHAKEN - 0.1 {
            g.tick();
            assert!(saw.iter().all(|&i| g.people[i].hunter.is_none()));
        }
        // With everyone in shock the pursuit still starts, only later.
        let soon = g.time() + 0.2;
        for p in &mut g.people {
            p.shaken = soon;
        }
        g.stand_down();
        g.turn_crowd();
        assert!(g.people.iter().all(|p| p.hunter.is_none()));
        g.advance(0.3);
        assert!(g.people.iter().any(|p| p.hunter.is_some()));
    }

    #[test]
    fn the_bride_goes_to_the_groom_and_kneels() {
        let wardrobe = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
        let mut g = open_fire(scene());
        let hips = |g: &Game| {
            let pose = wardrobe.sample(0, &g.people[0].motion, g.time(), Default::default());
            pose.bones[1]
                .transform_point3(wardrobe.actors()[0].joints[1])
                .y
        };
        let standing = hips(&g);
        g.advance(5.);
        let body = g.people[1].cloth().xz();
        let reach = g.people[0].pos.distance(body);
        assert!(reach < 1.3, "{reach} m from the groom");
        let down = standing - hips(&g);
        assert!(down > 0.2, "down {down} m");
    }

    #[test]
    fn nobody_stands_under_a_dragon() {
        let mut g = scene();
        g.rule("create('dragon',0,1.5)", 0).unwrap();
        let site = vec2(0., 1.5);
        g.advance(12.);
        let mut stood = 0;
        for _ in 0..300 {
            g.tick();
            stood += g
                .people
                .iter()
                .enumerate()
                .filter(|&(i, p)| {
                    g.alive(i) && !g.occupied(i) && p.route.is_empty() && p.pos.distance(site) < 3.
                })
                .count();
        }
        assert!(stood < 60, "{stood} guest ticks spent standing under it");
    }
}
