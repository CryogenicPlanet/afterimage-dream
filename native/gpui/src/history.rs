//! Each visit keeps its own history of accepted scenery edits. Capture only
//! fields the rule changed. Never replay JavaScript, gestures or timed actions.
use crate::{
    construction::Stage,
    data::{Change, Cut, Mood, Prop},
    environment::Environment,
    game::Game,
    scenery_edit::Edits,
};
use anyhow::{Result, ensure};

const LIMIT: usize = 12;

// Value equality alone cannot tell a replacement from the object it replaced.
fn same_props(a: &[Prop], b: &[Prop]) -> bool {
    a == b && Prop::same_contacts(a, b)
}

#[derive(Default)]
pub(crate) struct History {
    undo: Vec<Step>,
    redo: Vec<Step>,
    last_was_action: bool,
    serial: u64,
}

#[derive(Clone)]
struct Step {
    fields: Vec<Field>,
    paid: i32,
    mixed: bool,
    attached: crate::queue::Attached,
    poses: Vec<crate::transit::ActuatorPose>,
}

#[derive(Clone)]
enum Field {
    Environment(Box<Environment>),
    Fixtures(Edits),
    Props(Vec<Prop>, Vec<Prop>),
    Cuts(Vec<Cut>),
    Breaches(Vec<crate::hotel::breach::Breach>),
    Balcony(bool),
    Dark(bool),
    Snow(f32),
    Gravity(f32),
    TimeScale(f64),
}

impl Step {
    fn capture(old: &Mood, fleet: &crate::transit::Fleet, c: &Change) -> Self {
        let next = &c.w;
        let mut fields = Vec::new();
        let poses = if old.environment.motion != next.environment.motion {
            fleet.capture_actuators(&old.environment.motion, &next.environment.motion)
        } else {
            Vec::new()
        };
        if old.environment != next.environment {
            fields.push(Field::Environment(Box::new(old.environment.clone())));
        }
        // Motion can change seats and table settings after staging. The
        // commit discards unchanged fields and never replays the force.
        let moves_objects = c.edits.iter().any(|e| e.force_point().is_some());
        if old.fixes != next.fixes || moves_objects {
            fields.push(Field::Fixtures(old.fixes.clone()));
        }
        if !same_props(&old.props, &next.props)
            || !same_props(&old.removed, &next.removed)
            || moves_objects
        {
            fields.push(Field::Props(old.props.clone(), old.removed.clone()));
        }
        if old.cuts != next.cuts {
            fields.push(Field::Cuts(old.cuts.clone()));
        }
        if old.breaches != next.breaches {
            fields.push(Field::Breaches(old.breaches.clone()));
        }
        if old.balcony != next.balcony {
            fields.push(Field::Balcony(old.balcony));
        }
        if old.dark != next.dark {
            fields.push(Field::Dark(old.dark));
        }
        if old.snow != next.snow {
            fields.push(Field::Snow(old.snow));
        }
        if old.gravity != next.gravity {
            fields.push(Field::Gravity(old.gravity));
        }
        if old.time_scale != next.time_scale {
            fields.push(Field::TimeScale(old.time_scale));
        }
        let mixed = old.news != next.news
            || c.edits
                .iter()
                .any(|e| !matches!(e, crate::data::Edit::Fracture { .. }))
            || !c.moves.is_empty()
            || c.direction.is_some()
            || c.train.is_some()
            || c.picture.is_some()
            || c.lamp.is_some();
        Self {
            fields,
            mixed,
            paid: 0,
            attached: Default::default(),
            poses,
        }
    }

    // Invert exactly the fields in this step against the live scene. The
    // resulting step goes on the opposite stack only if the commit succeeds.
    fn swap(&mut self, w: &mut Mood) {
        use std::mem::swap;
        for field in &mut self.fields {
            match field {
                Field::Environment(v) => swap(&mut w.environment, v.as_mut()),
                Field::Fixtures(v) => swap(&mut w.fixes, v),
                Field::Props(props, removed) => {
                    swap(&mut w.props, props);
                    swap(&mut w.removed, removed);
                }
                Field::Cuts(v) => swap(&mut w.cuts, v),
                Field::Breaches(v) => swap(&mut w.breaches, v),
                Field::Balcony(v) => swap(&mut w.balcony, v),
                Field::Dark(v) => swap(&mut w.dark, v),
                Field::Snow(v) => swap(&mut w.snow, v),
                Field::Gravity(v) => swap(&mut w.gravity, v),
                Field::TimeScale(v) => swap(&mut w.time_scale, v),
            }
        }
    }
}

impl History {
    pub(crate) fn mark(&self) -> u64 {
        self.serial
    }
    pub(crate) fn bind(&mut self, mark: u64, ids: std::ops::RangeInclusive<u32>) {
        if self.serial != mark
            && let Some(step) = self.undo.last_mut()
        {
            step.attached.live.extend(ids);
        }
    }
    pub(crate) fn clear_queued_puzzles(&mut self) {
        for step in self.undo.iter_mut().chain(&mut self.redo) {
            step.attached = Default::default();
        }
    }
    pub fn escaped(&mut self) {
        for step in &mut self.undo {
            step.paid = 0;
        }
    }

    // A live performance now owns the opening, including across a redo.
    pub(crate) fn balcony_opened(&mut self) {
        for stack in [&mut self.undo, &mut self.redo] {
            stack.retain_mut(|step| {
                let n = step.fields.len();
                step.fields.retain(|v| !matches!(v, Field::Balcony(_)));
                step.mixed |= step.fields.len() != n;
                !step.fields.is_empty()
            });
        }
    }
}

pub(crate) fn command(text: &str) -> Option<bool> {
    let (action, object) = text.split_once(' ').unwrap_or((text, ""));
    if !matches!(
        object,
        "" | "that" | "scenery" | "last edit" | "the last edit" | "last change" | "the last change"
    ) {
        return None;
    }
    match action {
        "undo" => Some(false),
        "redo" => Some(true),
        _ => None,
    }
}

pub(crate) struct Replay {
    pub redo: bool,
    pub prefix: &'static str,
    pub mixed: bool,
    pub poses: Vec<crate::transit::ActuatorPose>,
}

impl Game {
    pub fn apply_change(&mut self, mut change: Change, weight: usize) -> Result<(Stage, String)> {
        self.prepare_fractures(&mut change)?;
        let mut step = Step::capture(&self.mood, &self.fleet, &change);
        step.attached.prepare(self, &change.w)?;
        let (stage, line, refundable) = self.apply_recipe(change, weight, None)?;
        step.paid = refundable;
        step.fields.retain(|f| match f {
            Field::Fixtures(before) => before != &self.mood.fixes,
            Field::Props(before, removed) => {
                !same_props(before, &self.mood.props) || !same_props(removed, &self.mood.removed)
            }
            _ => true,
        });
        if matches!(stage, Stage::Applied | Stage::Partial) {
            self.history.last_was_action = step.fields.is_empty() && step.mixed;
            if !step.fields.is_empty() {
                step.attached.exchange(self);
                self.history.serial += 1;
                if self.history.undo.len() == LIMIT {
                    self.history.undo.remove(0);
                }
                self.history.undo.push(step);
                self.history.redo.clear();
            }
            self.schedule(0.);
        }
        Ok((stage, line))
    }

    pub(crate) fn replay_edit(&mut self, redo: bool, explicit: bool) -> Result<String> {
        let verb = if redo { "redo" } else { "undo" };
        ensure!(
            redo || explicit || !self.history.last_was_action,
            "The last action can’t be undone. Say “undo scenery” for the last scenery edit."
        );
        let source = if redo {
            &self.history.redo
        } else {
            &self.history.undo
        };
        let mut step = source
            .last()
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("No scenery edit to {verb} in this dream."))?;
        let mut w = self.mood.clone();
        step.swap(&mut w);
        let change = Change {
            placement: Default::default(),
            w,
            edits: vec![],
            moves: vec![],
            direction: None,
            train: None,
            picture: None,
            lamp: None,
            deferred: None,
        }
        .validated(&self.mood, false)?;
        step.attached.prepare(self, &change.w)?;
        let next_poses = self.fleet.capture_matching(&step.poses);
        let replay = Replay {
            redo,
            prefix: match (redo, step.mixed) {
                (false, false) => "Undid the last scenery edit. ",
                (true, false) => "Redid the scenery edit. ",
                (false, true) => "Undid only the scenery. Other actions were left alone. ",
                (true, true) => "Redid only the scenery. Other actions were left alone. ",
            },
            mixed: step.mixed,
            poses: step.poses.clone(),
        };
        let before = self.r.tension;
        let (_, line, refundable) = self.apply_recipe(change, 0, Some(replay))?;
        step.poses = next_poses;
        step.attached.exchange(self);
        if redo {
            step.paid = refundable;
        } else if step.paid > 0 {
            self.r.step(-100 - step.paid);
            self.end_watch();
            let text = format!("Undo   ·   −{} dream pressure", before - self.r.tension);
            self.record("Subconscious", &text);
            self.alarm = Some((self.ui_time() + 4., text));
            if self.r.tension < crate::vigilance::HUNT && self.hunted() {
                self.stand_down();
                self.say("The crowd stands down.", 2.5);
            } else if self.hunted() {
                self.turn_crowd();
            }
            self.save_frame();
        }
        let h = &mut self.history;
        let (from, to) = if redo {
            (&mut h.redo, &mut h.undo)
        } else {
            (&mut h.undo, &mut h.redo)
        };
        from.pop();
        to.push(step);
        h.last_was_action = false;
        self.record("Scenery", verb);
        self.schedule(0.);
        Ok(line)
    }
}
