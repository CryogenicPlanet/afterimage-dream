//! Subconscious pressure from a committed change, independent of personal distrust.

pub const WATCH: i32 = 35;
pub const CHALLENGE: i32 = 55;
pub const HUNT: i32 = 75;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Impact {
    Ordinary,
    Odd,
    Impossible,
    Catastrophic,
}

/// Return the tension increase. Count distinct witnesses to this consequence
/// and supply one seeded roll in 0..100.
pub fn react(impact: Impact, witnesses: usize, tension: i32, roll: usize) -> i32 {
    if witnesses == 0 {
        return 0;
    }
    // A crowd amplifies the reaction up to seven people. Larger rooms
    // should still leave a chance to avoid pursuit on the first edit.
    let others = (witnesses - 1).min(6) as i32;
    let roll = roll.min(99) as i32;
    let alert = i32::from(tension >= WATCH);
    match impact {
        Impact::Ordinary => 0,
        Impact::Odd => 1 + others / 2 + 3 * roll / 100 + alert,
        Impact::Impossible => 17 + 3 * others + roll / 10 + 2 * alert,
        Impact::Catastrophic => (35 + 6 * others + 15 * roll / 100 + 2 * alert).min(85),
    }
}

#[cfg(test)]
mod tests {
    use super::{Impact::*, *};

    #[test]
    fn private_or_ordinary_changes_are_free() {
        for impact in [Ordinary, Odd, Impossible, Catastrophic] {
            assert_eq!(react(impact, 0, HUNT - 1, 99), 0);
        }
        assert_eq!(react(Ordinary, usize::MAX, HUNT - 1, 99), 0);
    }

    #[test]
    fn reactions_stay_ordered_and_bounded() {
        for roll in 0..100 {
            for tension in [0, WATCH, HUNT, 100] {
                for witnesses in [1, 2, 3, 4, 5, 6, 7, usize::MAX] {
                    let added = |impact| react(impact, witnesses, tension, roll);
                    assert!((1..=7).contains(&added(Odd)));
                    assert!((15..HUNT).contains(&added(Impossible)));
                    assert!(added(Impossible) < added(Catastrophic));
                    assert!(added(Catastrophic) <= 85);
                }
            }
        }
    }

    #[test]
    fn one_impossibility_warns_a_crowd_and_repetition_usually_starts_a_hunt() {
        let mut hunts = 0;
        for first in 0..100 {
            let tension = react(Impossible, 8, 0, first);
            assert!((WATCH..HUNT).contains(&tension));
            for second in 0..100 {
                let total = tension + react(Impossible, 8, tension, second);
                hunts += usize::from(total >= HUNT);
            }
        }
        assert!((7500..10000).contains(&hunts));
    }

    #[test]
    fn only_a_public_catastrophe_can_start_a_hunt_from_calm() {
        for witnesses in 1..=5 {
            assert!((0..100).all(|r| react(Catastrophic, witnesses, 0, r) < HUNT));
        }
        for witnesses in [6, 7, usize::MAX] {
            let hunts = (0..100)
                .filter(|&r| react(Catastrophic, witnesses, 0, r) >= HUNT)
                .count();
            assert!((1..100).contains(&hunts));
        }
    }
}
