//! Try the controls the Architect just made, before accepting the design.
//! A rule string cannot close over a local variable from the construction
//! script. Syntax checks miss that error until the first click.
use super::*;
use crate::data::{Edit, Realm};
use serde::Serialize;
use std::sync::Arc;

#[derive(Serialize)]
struct Action<'a> {
    name: &'a str,
    kind: &'static str,
    code: &'a str,
    slot: Option<usize>,
}

impl Game {
    pub(super) fn rehearse(&self, base: &Mood, change: &Change, aim: Option<&Aim>) -> Result<()> {
        let mut actions = Vec::new();
        for edit in &change.edits {
            match edit {
                Edit::Wield { blueprint } => {
                    if let Some(code) = blueprint.script() {
                        actions.push(Action {
                            name: &blueprint.design.name,
                            kind: if blueprint.swings() { "swing" } else { "click" },
                            code,
                            slot: None,
                        });
                    }
                }
                Edit::Launch { payload } => actions.push(Action {
                    name: "projectile",
                    kind: "impact",
                    code: &payload.on_impact,
                    slot: None,
                }),
                _ => {}
            }
        }
        for (slot, prop) in change.w.props.iter().enumerate() {
            let Some(control) = &prop.mechanism else {
                continue;
            };
            let previous = base
                .props
                .iter()
                .chain(&base.removed)
                .find(|p| Arc::ptr_eq(&prop.instance, &p.instance))
                .and_then(|p| p.mechanism.as_ref());
            for (kind, body, old) in [
                (
                    "use",
                    &control.on_use,
                    previous.and_then(|m| m.on_use.as_ref()),
                ),
                (
                    "shot",
                    &control.on_hit,
                    previous.and_then(|m| m.on_hit.as_ref()),
                ),
            ] {
                if let Some(code) = body
                    && Some(code) != old
                {
                    actions.push(Action {
                        name: prop.name(),
                        kind,
                        code,
                        slot: Some(slot),
                    });
                }
            }
        }
        if !actions.is_empty() {
            // A separate heap discards every effect, including state changes,
            // projectiles, scheduled jobs and even writes to the JS helpers.
            let realm = Realm::new(&change.w, Some(self), aim)?;
            let tests = serde_json::to_string(&actions)?;
            let probe = include_str!("rehearse.js");
            realm.rehearse(&format!(
                "(snapshotWorld,restoreWorld)=>{{({probe})({tests},snapshotWorld,restoreWorld);return 'ok'}}"
            ))?;
        }
        Ok(())
    }
}
