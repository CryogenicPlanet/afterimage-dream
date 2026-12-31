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
    Spots(Vec<crate::spotlight::Cue>),
    Snow(f32),
    Gravity(f32),
    TimeScale(f64),
    Water(Option<crate::liquid::Wish>),
    Stasis(Vec<(usize, bool)>),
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
        if old.spots != next.spots {
            fields.push(Field::Spots(old.spots.clone()));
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
        if old.water != next.water {
            fields.push(Field::Water(old.water.clone()));
        }
        let mixed = old.news != next.news
            || c.edits.iter().any(|e| {
                !matches!(
                    e,
                    crate::data::Edit::Fracture { .. } | crate::data::Edit::Stasis { .. }
                )
            })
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
                Field::Spots(cues) => swap(&mut w.spots, cues),
                Field::Snow(v) => swap(&mut w.snow, v),
                Field::Gravity(v) => swap(&mut w.gravity, v),
                Field::TimeScale(v) => swap(&mut w.time_scale, v),
                Field::Water(v) => swap(&mut w.water, v),
                Field::Stasis(_) => {}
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

    fn propagate_live_contact(
        &mut self,
        target: crate::hotel::service::ContactTarget<'_>,
        matches_prior: impl Fn(&crate::scenery_edit::Alteration) -> bool,
        mut apply: impl FnMut(&mut crate::scenery_edit::Alteration),
    ) {
        let default_patch = crate::scenery_edit::Alteration::default();
        for stack in [&mut self.undo, &mut self.redo] {
            'stack: for step in stack.iter_mut().rev() {
                for field in &mut step.fields {
                    match (field, target) {
                        (
                            Field::Fixtures(fixes),
                            crate::hotel::service::ContactTarget::Fixture(id),
                        ) => {
                            let kind = id.split('.').next().unwrap_or(id);
                            let hidden = fixes
                                .get(id)
                                .and_then(|a| a.hidden)
                                .or_else(|| fixes.get(kind).and_then(|a| a.hidden))
                                .unwrap_or(false);
                            if hidden
                                || !matches_prior(fixes.get(id).unwrap_or(&default_patch))
                                || (!fixes.contains_key(id)
                                    && fixes.len() >= crate::data::FIXTURE_LIMIT)
                            {
                                break 'stack;
                            }
                            apply(fixes.entry(id.to_owned()).or_default());
                        }
                        (
                            Field::Props(props, _),
                            crate::hotel::service::ContactTarget::Prop(instance),
                        ) => {
                            let Some(prop) = props
                                .iter_mut()
                                .find(|p| std::sync::Arc::ptr_eq(&p.instance, instance))
                            else {
                                break 'stack;
                            };
                            if !matches_prior(&prop.finish) {
                                break 'stack;
                            }
                            apply(&mut prop.finish);
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    // Live physics contact on a table outlives earlier unrelated edits across undo/redo,
    // stopping at any step that altered this table's spill or visibility.
    pub(crate) fn service_contact(
        &mut self,
        target: crate::hotel::service::ContactTarget<'_>,
        previous: Option<&crate::hotel::service::Spill>,
        seed: u32,
        added: &[crate::hotel::service::Kick],
    ) {
        self.propagate_live_contact(
            target,
            |patch| match (patch.spill.as_deref(), previous) {
                (None, None) => true,
                (Some(a), Some(b)) => a.same_kicks(b),
                _ => false,
            },
            |patch| crate::hotel::service::record_kicks(patch, seed, added),
        );
    }

    // Live physical chair contact outlives earlier unrelated edits across undo/redo,
    // stopping at any step that altered this chair's fall or visibility.
    pub(crate) fn chair_contact(
        &mut self,
        target: crate::hotel::service::ContactTarget<'_>,
        previous: Option<crate::hotel::chairs::Fall>,
        fall: crate::hotel::chairs::Fall,
    ) {
        self.propagate_live_contact(
            target,
            |patch| patch.fall == previous,
            |patch| patch.fall = Some(fall),
        );
    }

    // Death supersedes prior stasis toggles for that guest across undo/redo.
    pub(crate) fn stasis_cleared(&mut self, guest: usize) {
        let top_pruned = self.undo.last().is_some_and(|step| {
            step.fields.len() == 1
                && matches!(
                    &step.fields[0],
                    Field::Stasis(entries) if entries.iter().all(|&(id, _)| id == guest)
                )
        });
        for stack in [&mut self.undo, &mut self.redo] {
            stack.retain_mut(|step| {
                let mut changed = false;
                step.fields.retain_mut(|field| {
                    let Field::Stasis(entries) = field else {
                        return true;
                    };
                    let before = entries.len();
                    entries.retain(|&(id, _)| id != guest);
                    if entries.len() != before {
                        changed = true;
                    }
                    !entries.is_empty()
                });
                if changed {
                    step.mixed = true;
                    step.paid = 0;
                }
                !step.fields.is_empty()
            });
        }
        if top_pruned {
            self.last_was_action = true;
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
        let before_stasis: [bool; crate::wardrobe::CAST] =
            std::array::from_fn(|i| self.people[i].frozen());
        let had_stasis = change
            .edits
            .iter()
            .any(|e| matches!(e, crate::data::Edit::Stasis { .. }));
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
        let changed_stasis: Vec<(usize, bool)> = before_stasis
            .into_iter()
            .enumerate()
            .filter(|&(i, was)| was != self.people[i].frozen())
            .collect();
        if !changed_stasis.is_empty() {
            step.fields.push(Field::Stasis(changed_stasis));
        } else if had_stasis {
            step.mixed = true;
        }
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
        let mut edits = Vec::new();
        for field in &step.fields {
            if let Field::Stasis(entries) = field {
                for &(i, want_frozen) in entries {
                    if self.alive(i) && self.people[i].frozen() != want_frozen {
                        edits.push(crate::data::Edit::Stasis {
                            who: crate::life::actor_name(i),
                            mode: if want_frozen {
                                crate::life::StasisMode::Freeze
                            } else {
                                crate::life::StasisMode::Thaw
                            },
                        });
                    }
                }
            }
        }
        let only_stasis = step.fields.iter().all(|f| matches!(f, Field::Stasis(_)));
        let has_stasis = step.fields.iter().any(|f| matches!(f, Field::Stasis(_)));
        let change = Change {
            placement: Default::default(),
            w,
            edits,
            moves: vec![],
            direction: None,
            train: None,
            picture: None,
            lamp: None,
            deferred: None,
        }
        .validated_replay(&self.mood)?;
        step.attached.prepare(self, &change.w)?;
        let next_poses = self.fleet.capture_matching(&step.poses);
        let replay = Replay {
            redo,
            prefix: match (redo, step.mixed, only_stasis, has_stasis) {
                (false, false, true, _) => "Undid the last stasis change. ",
                (true, false, true, _) => "Redid the stasis change. ",
                (false, false, false, false) => "Undid the last scenery edit. ",
                (true, false, false, false) => "Redid the scenery edit. ",
                (false, false, false, true) => "Undid the last change. ",
                (true, false, false, true) => "Redid the change. ",
                (false, true, true, _) => {
                    "Undid only the stasis change. Other actions were left alone. "
                }
                (true, true, true, _) => {
                    "Redid only the stasis change. Other actions were left alone. "
                }
                (false, true, false, false) => {
                    "Undid only the scenery. Other actions were left alone. "
                }
                (true, true, false, false) => {
                    "Redid only the scenery. Other actions were left alone. "
                }
                (false, true, false, true) => {
                    "Undid only the scenery and stasis changes. Other actions were left alone. "
                }
                (true, true, false, true) => {
                    "Redid only the scenery and stasis changes. Other actions were left alone. "
                }
            },
            mixed: step.mixed,
            poses: step.poses.clone(),
        };
        let before_stasis: [bool; crate::wardrobe::CAST] =
            std::array::from_fn(|i| self.people[i].frozen());
        let before = self.r.tension;
        let (_, line, refundable) = self.apply_recipe(change, 0, Some(replay))?;
        let inverted_stasis: Vec<(usize, bool)> = before_stasis
            .into_iter()
            .enumerate()
            .filter(|&(i, was)| was != self.people[i].frozen())
            .collect();
        step.fields.retain(|f| !matches!(f, Field::Stasis(_)));
        if !inverted_stasis.is_empty() {
            step.fields.push(Field::Stasis(inverted_stasis));
        }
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
