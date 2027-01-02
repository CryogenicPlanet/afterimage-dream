//! A guest carries their private convictions across thresholds. The world
//! supplies verified events. Model text never sets a score or names the answer.
use crate::data::NAMES;
use std::collections::BTreeSet;

#[derive(Default)]
pub struct Mind {
    pub cast: [MentalDefense; NAMES.len()],
    // Evidence travels with the player, unlike a room's opened fixtures.
    pub discovered: BTreeSet<String>,
    pub testimony: Vec<String>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum RevealStage {
    #[default]
    Guarded,
    Rattled,
    Slip,
    Cracked,
}

impl RevealStage {
    pub fn stance(self) -> &'static str {
        match self {
            Self::Guarded => "Guarded",
            Self::Rattled => "Rattled · glancing away",
            Self::Slip => "Cornered",
            Self::Cracked => "Broken",
        }
    }
}

pub struct SeedIdea {
    pub thesis: String,
    pub layer_depth: u8,
    pub conviction: u8,
    pub planted_at: f32,
    // A cracked personal vault substitutes for a second threshold. Free-form
    // suggestions outside this contract still need the original two dives.
    in_vault: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    Echo(i32),
    Shock(i32),
    Promise,
    Resonance,
}

pub struct MentalDefense {
    pub guard: u8,
    pub composure: u8,
    pub leverage: Vec<String>,
    pub stage: RevealStage,
    pub seed: Option<SeedIdea>,
    triggers: Vec<Trigger>,
    caught: bool,
}

impl Default for MentalDefense {
    fn default() -> Self {
        Self {
            guard: 80,
            composure: 85,
            leverage: Vec::new(),
            stage: RevealStage::Guarded,
            seed: None,
            triggers: Vec::new(),
            caught: false,
        }
    }
}

impl MentalDefense {
    fn pressure(&mut self, resistance: u8, nerves: u8) {
        if self.stage == RevealStage::Cracked {
            return;
        }
        self.guard = self.guard.saturating_sub(resistance);
        self.composure = self.composure.saturating_sub(nerves);
        self.stage = if self.guard <= 15 && self.leverage.len() >= 2 && self.composure <= 35 {
            RevealStage::Cracked
        } else if self.guard <= 45 {
            RevealStage::Slip
        } else if self.composure <= 60 {
            RevealStage::Rattled
        } else {
            RevealStage::Guarded
        };
    }

    /// One fresh contradiction per exchange. Once cornered, a third fact,
    /// a witnessed tell, or a well-timed shock can finish the extraction.
    pub fn confront(&mut self, tag: &str) {
        if self.stage == RevealStage::Cracked || self.leverage.iter().any(|v| v == tag) {
            return;
        }
        self.leverage.push(tag.into());
        if tag == "memory_3" {
            self.guard = 0;
            self.composure = 0;
            self.stage = RevealStage::Cracked;
        } else {
            self.pressure(
                if self.stage == RevealStage::Slip {
                    30
                } else {
                    20
                },
                25,
            );
        }
    }

    pub fn shock(&mut self, blatant: bool) {
        let cornered = !blatant && self.stage == RevealStage::Slip && self.leverage.len() >= 2;
        self.pressure(if cornered { 25 } else { 0 }, 30);
    }

    pub fn catch_tell(&mut self) {
        if !self.caught && !self.leverage.is_empty() {
            self.caught = true;
            self.pressure(if self.leverage.len() >= 2 { 25 } else { 15 }, 15);
        }
    }

    pub fn plant_seed(&mut self, thesis: String, depth: u8, now: f32) {
        self.triggers.clear();
        self.seed = Some(SeedIdea {
            thesis,
            layer_depth: depth,
            conviction: 20,
            planted_at: now,
            in_vault: false,
        });
    }

    /// A return by a longer route can strengthen a thought once. It never
    /// erases the work already done or resets either reinforcement.
    pub fn plant_in_vault(&mut self, thesis: &str, depth: u8, now: f32) {
        if let Some(seed) = &mut self.seed {
            if seed.layer_depth < 2 && depth >= 2 {
                seed.conviction = (seed.conviction + 5).min(100);
            }
            seed.layer_depth = seed.layer_depth.max(depth);
        } else {
            self.plant_seed(thesis.into(), depth, now);
            let seed = self.seed.as_mut().unwrap();
            seed.in_vault = true;
            seed.conviction = if depth >= 2 { 40 } else { 35 };
        }
    }

    pub fn has_trigger(&self, trigger: Trigger) -> bool {
        self.triggers.contains(&trigger)
    }

    pub fn reinforce_seed(&mut self, delta: u8, trigger: Trigger) {
        if let Some(seed) = &mut self.seed
            && !self.triggers.contains(&trigger)
        {
            self.triggers.push(trigger);
            seed.conviction = seed.conviction.saturating_add(delta).min(100);
        }
    }

    pub fn is_adopted(&self) -> bool {
        self.seed
            .as_ref()
            .is_some_and(|s| s.conviction >= 80 && (s.in_vault || s.layer_depth >= 2))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extraction_requires_distinct_leverage_and_pressure() {
        let mut m = MentalDefense::default();
        assert_eq!(m.stage, RevealStage::Guarded);
        m.confront("garage");
        assert_eq!(
            (m.stage, m.guard, m.composure),
            (RevealStage::Rattled, 60, 60)
        );
        m.confront("garage");
        assert_eq!((m.guard, m.composure, m.leverage.len()), (60, 60, 1));
        m.confront("garden");
        assert_eq!(m.stage, RevealStage::Slip);
        m.shock(true);
        assert_eq!(m.guard, 40);
        m.shock(false);
        assert_eq!((m.stage, m.guard), (RevealStage::Cracked, 15));
    }

    #[test]
    fn shocks_without_proof_and_repeated_tells_never_break_guard() {
        let mut m = MentalDefense::default();
        for _ in 0..10 {
            m.shock(false);
            m.catch_tell();
        }
        assert_eq!(
            (m.guard, m.composure, m.stage),
            (80, 0, RevealStage::Rattled)
        );
        m.confront("kitchen");
        m.catch_tell();
        m.catch_tell();
        m.shock(false);
        assert_eq!((m.guard, m.stage), (45, RevealStage::Slip));
        m.confront("witness");
        assert_eq!(m.stage, RevealStage::Cracked);
        let mut deep = MentalDefense::default();
        deep.confront("memory_3");
        assert_eq!(deep.stage, RevealStage::Cracked);
        deep.shock(true);
        assert_eq!(deep.stage, RevealStage::Cracked);
    }

    #[test]
    fn conviction_needs_depth_and_distinct_triggers() {
        let mut m = MentalDefense::default();
        for depth in [1, 2] {
            m.plant_seed("I want to stay".into(), depth, 5.);
            for _ in 0..5 {
                m.reinforce_seed(30, Trigger::Echo(1));
            }
            assert!(!m.is_adopted());
            m.reinforce_seed(30, Trigger::Shock(1));
            assert_eq!(m.is_adopted(), depth == 2);
            m.reinforce_seed(255, Trigger::Echo(0));
            assert_eq!(m.seed.as_ref().unwrap().conviction, 100);
        }
    }
}
