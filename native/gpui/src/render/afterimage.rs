//! Colour and depth from one earlier view, shared by local edits and dream crossings.
use super::Negative;
use crate::construction::Optics;

#[derive(Default)]
pub(super) struct History {
    last: Option<Negative>,
    frozen: Option<Negative>,
}

pub(super) struct Trail {
    pub past: Option<Negative>,
    pub refresh: bool,
    pub direction: f32,
}

impl History {
    /// The saved depth is meaningful only with its original camera. At a
    /// deliberate crossing, rebase the old rays on the new camera once.
    pub fn advance(
        &mut self,
        current: Negative,
        flux: &mut Optics,
        live: bool,
        from: Option<u32>,
        remaining: f32,
        returning: bool,
    ) -> Trail {
        let prev = self.last.take().filter(|p| p.seed == current.seed);
        self.last = live.then_some(current);
        let local = prev.filter(|p| {
            p.layer == current.layer && (0.0..=1.0).contains(&(current.clock - p.clock))
        });
        let outgoing = |p: Negative| {
            p.layer != current.layer && Some(p.layer) == from && p.seed == current.seed
        };
        let arriving = prev.is_some_and(outgoing);
        let carrying =
            local.is_some_and(|p| p.serial == current.serial) && self.frozen.is_some_and(outgoing);
        let crossing = live
            && remaining > 0.
            && (arriving || carrying)
            && flux.crossing(remaining, returning, current.layer);

        let mut refresh = false;
        let mut direction = 0.;
        if !live || flux.state[0] <= 0.03 {
            self.frozen = None;
        } else if crossing {
            direction = if returning { -1. } else { 1. };
            if arriving {
                self.frozen = prev.map(|p| Negative {
                    layer: p.layer,
                    ..current
                });
                refresh = true;
            }
        } else if let Some(p) = local {
            // The arriving room may still be under construction when the
            // crossing fades. Replace the foreign image even on the same edit.
            if p.serial != current.serial
                || self.frozen.is_none_or(|past| past.layer != current.layer)
            {
                self.frozen = Some(p);
                refresh = true;
            }
        } else {
            self.frozen = None;
        }
        Trail {
            past: self.frozen,
            refresh,
            direction,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{Mat4, Vec3};

    fn view(layer: u32) -> Negative {
        Negative {
            inverse: Mat4::IDENTITY,
            eye: Vec3::splat(layer as f32),
            layer,
            seed: 123,
            clock: 0.,
            serial: 4,
        }
    }

    fn advance(h: &mut History, p: Negative, remaining: f32, local_power: f32) -> Trail {
        let mut flux = Optics::default();
        flux.state[0] = local_power;
        h.advance(p, &mut flux, true, Some(0), remaining, false)
    }

    #[test]
    fn one_imprint_per_crossing_and_one_to_resume_the_arrival_edit() {
        for remaining in [0., 0.2] {
            let mut h = History::default();
            let next = view(3);
            advance(&mut h, view(0), 0., 0.);
            let open = advance(&mut h, next, 1., 0.51);
            assert!(open.refresh);
            assert_eq!(open.direction, 1.);
            assert_eq!(open.past.unwrap().layer, 0);
            assert_eq!(open.past.unwrap().eye, next.eye);
            let moved = Negative {
                eye: Vec3::X,
                clock: 0.16,
                ..next
            };
            let hold = advance(&mut h, moved, 0.8, 0.51);
            assert!(!hold.refresh);
            assert_eq!(hold.past.unwrap().eye, next.eye);
            let local = advance(&mut h, moved, remaining, 0.51);
            assert!(local.refresh);
            assert_eq!(local.direction, 0.);
            assert_eq!(local.past.unwrap().layer, 3);
            assert_eq!(local.past.unwrap().eye, moved.eye);
            assert!(!advance(&mut h, moved, 0., 0.51).refresh);
        }
    }

    #[test]
    fn a_new_edit_or_portrait_ends_the_crossing() {
        let mut h = History::default();
        let (a, b) = (view(0), view(1));
        advance(&mut h, a, 0., 0.);
        advance(&mut h, b, 1., 0.);
        let edit = advance(&mut h, Negative { serial: 5, ..b }, 0.9, 0.35);
        assert!(edit.refresh);
        assert_eq!(edit.past.unwrap().layer, 1);
        assert_eq!(edit.direction, 0.);
        let wake = h.advance(a, &mut Optics::default(), true, Some(1), 1., true);
        assert_eq!(wake.direction, -1.);
        let mut still = Optics::default();
        let exposure = h.advance(a, &mut still, false, Some(1), 0.9, true);
        assert!(exposure.past.is_none());
        assert_eq!(still.state, [0.; 4]);
        assert!(h.last.is_none());
    }

    #[test]
    fn a_seed_change_an_unrelated_room_and_missing_history_cannot_cross() {
        for prior in [
            None,
            Some(view(2)),
            Some(Negative {
                seed: 321,
                ..view(0)
            }),
        ] {
            let mut h = History {
                last: prior,
                ..Default::default()
            };
            let t = advance(&mut h, view(1), 0.92, 0.51);
            assert!(t.past.is_none());
            assert!(!t.refresh);
            assert_eq!(t.direction, 0.);
        }
    }
}
