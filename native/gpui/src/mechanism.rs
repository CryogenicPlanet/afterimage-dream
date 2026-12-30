//! A control lives on a prop, including its changing state. The contact is
//! sampled by the same rays as a shot. Never re-pick by name or position
//! after a projectile has already changed the scene.
use crate::{
    contact::{Hit, Sight, Surface},
    data::Mood,
    game::Game,
};
use anyhow::{Context, Result, ensure};
mod assist;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Mechanism {
    // Rebinding replaces a switch even if its new script has identical text.
    #[serde(skip)]
    pub(crate) binding: Arc<()>,
    pub label: String,
    #[serde(default)]
    pub state: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) on_use: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) on_hit: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    Use,
    Shot,
    Hammer,
    Projectile,
}
impl Action {
    fn name(self) -> &'static str {
        match self {
            Self::Use => "use",
            Self::Shot => "shot",
            Self::Hammer => "hammer",
            Self::Projectile => "projectile",
        }
    }
}

impl Mechanism {
    pub(crate) fn reacts_to_impact(&self) -> bool {
        self.on_hit.is_some()
    }

    pub(crate) fn impact_binding(&self) -> Option<&Arc<()>> {
        self.on_hit.as_ref().map(|_| &self.binding)
    }

    pub(crate) fn inherit_binding(&mut self, previous: &Self) {
        if self.on_hit == previous.on_hit && self.on_use == previous.on_use {
            self.binding = previous.binding.clone();
        }
    }

    pub(crate) fn brief(&self) -> Value {
        json!({"label":self.label,"state":self.state,"onUse":self.on_use.is_some(),"onHit":self.on_hit.is_some()})
    }
}

/// Validate all new functions in one bounded realm. A state change, move,
/// or undo of a move does not need another compilation of the same script.
pub(crate) fn validate(old: &Mood, next: &Mood) -> Result<()> {
    let mut bytes = 0;
    let mut compile = String::new();
    for p in next.props.iter().chain(&next.removed) {
        let Some(m) = &p.mechanism else { continue };
        ensure!(
            !m.label.trim().is_empty()
                && m.label.chars().count() <= 42
                && !m.label.chars().any(char::is_control),
            "Use a short interaction label on {} (1–42 characters).",
            p.name()
        );
        ensure!(
            m.on_use.is_some() || m.on_hit.is_some(),
            "Give {} an onUse or onHit rule.",
            p.name()
        );
        let previous = old
            .props
            .iter()
            .chain(&old.removed)
            .find(|q| Arc::ptr_eq(&q.instance, &p.instance))
            .and_then(|q| q.mechanism.as_ref());
        for body in [&m.on_use, &m.on_hit].into_iter().flatten() {
            bytes += body.len();
            ensure!(
                bytes <= 24576,
                "Keep all prop controls within 24 KiB in this layer."
            );
            ensure!(
                body.len() <= 2400 && !body.trim().is_empty() && !body.contains('\0'),
                "Use a nonempty interaction of at most 2400 bytes on {}.",
                p.name()
            );
            if previous
                .is_some_and(|q| q.on_use.as_ref() == Some(body) || q.on_hit.as_ref() == Some(body))
            {
                continue;
            }
            // Parse as a function body without evaluating it during placement.
            compile.push_str(&format!(
                "Function('self','hit',{});\n",
                serde_json::to_string(&format!("\"use strict\";\n{body}"))?
            ));
        }
    }
    if !compile.is_empty() {
        crate::native::evaluate(compile + "'ok'").context("Invalid prop interaction")?;
    }
    Ok(())
}

impl Game {
    fn reachable_control(&self) -> Option<Sight> {
        if self.excursion.is_some()
            || !self
                .mood
                .props
                .iter()
                .any(|p| p.mechanism.as_ref().is_some_and(|m| m.on_use.is_some()))
        {
            return None;
        }
        let (s, chart) = self.aimed_chart(assist::REACH);
        let responds = |s: &Sight| {
            s.prop(self)
                .and_then(|p| p.mechanism.as_ref())
                .is_some_and(|m| m.on_use.is_some())
        };
        if responds(&s) {
            return Some(s);
        }
        if matches!(s.contact, Hit::Guest(i) if self.can_talk(i)) {
            return None;
        }
        if let Some(hit) = self.nearby_control(&s, chart) {
            return self.fixture().is_none().then_some(hit);
        }
        // A moving deck can have its switch at the rider's feet.
        if !self.fleet.supported(self.camera.p, self.feet) || self.fixture().is_some() {
            return None;
        }
        let feet = crate::data::xz(self.camera.p, self.feet);
        let up = glam::Vec3::Y;
        // The rest position may be flush with the frame it is mounted in.
        // Query the supporting deck, even when their two faces coincide.
        let origin = feet + 0.06 * up;
        let (distance, normal, anchor) = self.fleet.surface_hit(origin, -up, 0.09)?;
        let deck = Sight {
            contact: Hit::Surface(Surface::Vehicle(anchor)),
            direction: -up,
            at: origin - up * distance,
            normal,
        };
        (normal.y > 0.7 && (deck.at.y - feet.y).abs() < 0.025 && responds(&deck)).then_some(deck)
    }
    pub(crate) fn mechanism_label(&self) -> Option<&str> {
        let p = self.reachable_control()?.prop(self)?;
        Some(&p.mechanism.as_ref()?.label)
    }
    pub(crate) fn use_mechanism(&mut self) -> bool {
        let Some(sight) = self.reachable_control() else {
            return false;
        };
        let id = sight.prop(self).unwrap().instance.clone();
        if let Some(text) = self.activate_prop(&id, &sight, sight.brief(self, 0), Action::Use) {
            self.say(text, 2.5);
            return true;
        }
        false
    }

    /// A missed or removed target does nothing. A failed handler can never
    /// undo the physical shot that caused it.
    pub(crate) fn activate_prop(
        &mut self,
        id: &Arc<()>,
        sight: &Sight,
        hit: Value,
        action: Action,
    ) -> Option<String> {
        let ignition = crate::fire::Ignition::capture(self, sight);
        self.activate_prop_at(id, sight, hit, action, ignition)
    }

    pub(crate) fn activate_prop_at(
        &mut self,
        id: &Arc<()>,
        sight: &Sight,
        mut hit: Value,
        action: Action,
        ignition: Option<crate::fire::Ignition>,
    ) -> Option<String> {
        let (slot, prop) = self
            .mood
            .props
            .iter()
            .enumerate()
            .find(|(_, p)| Arc::ptr_eq(id, &p.instance))?;
        let m = prop.mechanism.as_ref()?;
        let body = if action == Action::Use {
            m.on_use.as_ref()?
        } else {
            m.on_hit.as_ref()?
        };
        let label = m.label.clone();
        let binding = json!({"slot":slot,"asset":prop.asset});
        hit["action"] = action.name().into();
        let code = format!(
            "const hit={hit};\nbindImpactProp(hit,{binding});\n(function(self,hit){{\"use strict\";\n{body}\n}})(controlAt({slot}),hit);"
        );
        self.world.fire.ignition = ignition;
        let result = self.contact_rule(sight.surface_point(), |g| {
            if action == Action::Use {
                g.rule(&code, 1)
            } else {
                g.resolve_contact(&code, sight)
            }
        });
        // A visible change can take precedence over the private receipt.
        // Show the *new* score/status of this exact instance after the commit.
        let text = match result {
            Ok(line) => self
                .mood
                .props
                .iter()
                .find(|p| Arc::ptr_eq(&p.instance, id))
                .and_then(|p| p.mechanism.as_ref())
                .filter(|m| m.label != label)
                .map_or(line, |m| m.label.clone()),
            Err(e) => format!("{label} · {e}"),
        };
        self.record(
            "Interaction",
            &format!("{label} · {} · {text}", action.name()),
        );
        Some(text)
    }
}
