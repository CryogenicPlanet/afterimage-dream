//! The Architect has a separate, layer-local channel. In-flight work is read
//! from the bridge and the queue. Only completed results have a lifetime here.
use crate::game::Game;
use glam::Vec2;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stage {
    Shaping,
    Retrying,
    Pending,
    Waiting,
    Applied,
    Partial,
    Failed,
    Cancelled,
    Unchanged,
    Reply,
}

impl Stage {
    pub fn title(self) -> &'static str {
        match self {
            Stage::Shaping => "Shaping",
            Stage::Retrying => "Trying again",
            Stage::Pending => "Queued",
            Stage::Waiting => "Ready",
            Stage::Applied => "Applied",
            Stage::Partial => "Partly applied",
            Stage::Failed => "Couldn’t apply",
            Stage::Cancelled => "Cancelled",
            Stage::Unchanged => "No change",
            Stage::Reply => "Reply",
        }
    }
}

/// Resolve a click against the exact work the player saw, even if a model
/// packet advanced the line between drawing the row and receiving the click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ticket {
    Order(u32),
    Live(std::time::Instant),
    Pending(std::time::Instant),
}

pub struct Work<'a> {
    pub stage: Stage,
    pub action: &'a str,
    pub hint: String,
    pub ticket: Option<Ticket>,
    pub since: u32,
    pub opacity: f32,
}
impl<'a> Work<'a> {
    pub fn new(stage: Stage, action: &'a str) -> Self {
        Self {
            stage,
            action,
            hint: String::new(),
            ticket: None,
            since: 0,
            opacity: 1.,
        }
    }
}
struct ResultLine {
    stage: Stage,
    text: String,
    at: u32,
    until: u32,
    sites: Vec<(Vec2, f32)>,
}

#[derive(Default)]
pub struct Construction {
    pub flux: Flux,
    recent: VecDeque<ResultLine>,
}
impl Construction {
    pub fn sites(&self) -> impl Iterator<Item = (u32, Vec2, f32)> + '_ {
        self.recent
            .iter()
            .flat_map(|r| r.sites.iter().map(|&(p, extent)| (r.at, p, extent)))
            .take(8)
    }
}

/// The light starts to move as soon as the Architect starts work. A
/// delayed order has no optical consequence until it actually runs.
/// This envelope runs on the player's clock even during stopped time.
#[derive(Default)]
pub struct Flux {
    expecting: bool,
    since: u32,
    origin: f32,
    change: Option<(u32, f32, [f32; 4])>,
    serial: u32,
}
#[derive(Default, Clone, Copy)]
pub struct Optics {
    pub state: [f32; 4],
    pub anchor: [f32; 4],
    pub serial: u32,
}

impl Optics {
    // A dive opens around a face. A wake is shorter and clears the middle
    // early so a run of quick returns still reads. No work tickets, events,
    // or changes to the suspended world's own construction envelope.
    pub fn crossing(&mut self, remaining: f32, returning: bool, scene: u32) -> bool {
        let age = 1. - remaining.clamp(0., 1.);
        let (peak, release) = if returning {
            (0.72, 0.72)
        } else {
            (0.94, 0.84)
        };
        let breath = (0.67 + 0.33 * ramp(age / 0.13)) * (1. - ramp((age - 0.16) / release));
        if peak * breath > self.state[0] {
            self.state[0] = peak * breath;
            self.state[1] = age * 0.85;
            self.state[3] = (scene as f32 * 0.618034 + if returning { 0.5 } else { 0. }).fract();
            self.anchor = [0.; 4];
            true
        } else {
            false
        }
    }
}

fn ramp(x: f32) -> f32 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Flux {
    fn working(&self, now: u32) -> f32 {
        let dt = now.saturating_sub(self.since) as f32;
        if self.expecting {
            self.origin + (0.24 - self.origin) * ramp(dt / 31.)
        } else {
            self.origin * (1. - ramp(dt / 22.))
        }
    }
    pub fn pending(&mut self, on: bool, now: u32) {
        if self.expecting != on {
            self.origin = self.working(now);
            self.expecting = on;
            self.since = now;
        }
    }
    pub fn commit(&mut self, now: u32, sites: &[(Vec2, f32)]) {
        let anchor = match sites {
            [(p, r)] => [p.x, 1., p.y, r.max(0.35)],
            _ => [0.; 4],
        };
        let from = self.optics(now, false).state[0];
        self.change = Some((now, from, anchor));
        self.serial = self.serial.wrapping_add(1);
    }
    // Protect the just-solved subject, even if the camera turns away.
    // Negative radius selects a reveal rather than a wake at an edit site.
    pub fn reveal(&mut self, now: u32, target: [f32; 3]) {
        if let Some((start, _, at)) = self.change.as_mut()
            && *start == now
        {
            *at = [target[0], target[1], target[2], -1.];
        }
    }
    pub fn optics(&self, now: u32, typing: bool) -> Optics {
        let mut intensity = self.working(now).max(if typing { 0.12 } else { 0. });
        let mut age = -1.;
        let mut anchor = [0.; 4];
        if let Some((then, from, at)) = self.change
            && let Some(elapsed) = now.checked_sub(then)
            && elapsed < if at[3] < 0. { 68 } else { 111 }
        {
            age = elapsed as f32 / 60.;
            anchor = at;
            let crest = from.max(0.32);
            let (attack, release) = if at[3] < 0. {
                (0.155, 0.94)
            } else {
                (0.24, 1.58)
            };
            let rising = crest + (1. - crest) * ramp(age / attack);
            intensity = intensity.max(rising * (1. - ramp((age - attack - 0.03) / release)));
        }
        Optics {
            state: [
                intensity,
                age,
                now as f32 / 60.,
                (self.serial.wrapping_mul(2_654_435_769) >> 8) as f32 / 16777216.,
            ],
            anchor,
            serial: self.serial,
        }
    }
}

impl Game {
    pub fn notice(&mut self, stage: Stage, text: &str) {
        self.notice_at(stage, text, vec![]);
    }

    pub fn notice_at(&mut self, stage: Stage, text: &str, sites: Vec<(Vec2, f32)>) {
        let lifetime = match stage {
            Stage::Failed | Stage::Partial | Stage::Reply => 420,
            Stage::Applied => 240,
            _ => 165,
        };
        let now = self.ui_tick();
        let recent = &mut self.construction.recent;
        recent.truncate(2);
        recent.push_front(ResultLine {
            stage,
            text: text.to_owned(),
            at: now,
            sites,
            until: now + lifetime,
        });
    }

    pub fn results(&self) -> impl Iterator<Item = Work<'_>> {
        self.construction
            .recent
            .iter()
            .filter(|r| self.ui_tick() < r.until)
            .map(|r| {
                let mut row = Work::new(r.stage, &r.text);
                row.since = r.at;
                // A physical edit can land behind the player. Give a bearing
                // only for one known site and let it disappear as they turn.
                if let [(point, extent)] = r.sites.as_slice() {
                    let ray = *point - self.camera.p;
                    let d = ray.length();
                    let facing = -crate::data::heading(self.camera.yaw);
                    let forward = facing.dot(ray);
                    if d > extent + 0.9 && forward < 0.72 * d {
                        let side = if forward < -0.74 * d {
                            "behind you"
                        } else if facing.perp_dot(ray) > 0. {
                            "to your right"
                        } else {
                            "to your left"
                        };
                        row.hint = format!("{d:.0} m {side}");
                    }
                }
                row.opacity = ((r.until - self.ui_tick()) as f32 / 24.).min(1.);
                row
            })
    }
}
