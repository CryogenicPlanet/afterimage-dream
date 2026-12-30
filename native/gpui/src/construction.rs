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
        let recent = &mut self.construction.recent;
        recent.truncate(2);
        recent.push_front(ResultLine {
            stage,
            text: text.to_owned(),
            at: self.step_no,
            sites,
            until: self.step_no + lifetime,
        });
    }

    pub fn results(&self) -> impl Iterator<Item = Work<'_>> {
        self.construction
            .recent
            .iter()
            .filter(|r| self.step_no < r.until)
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
                row.opacity = ((r.until - self.step_no) as f32 / 24.).min(1.);
                row
            })
    }
}
