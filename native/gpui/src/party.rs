//! Party life in the grand ballroom: seated dinner guests at the round tables,
//! turn-taking conversations in pairs and rings with shared laughter, couples
//! with a hand on a partner's back, a waiter circulating with a champagne tray,
//! and small groups that dissolve and re-form deterministically from the seed.
use crate::{
    crowd::same_cut,
    data::{Gesture, NAMES, bearing, heading, xz},
    game::{DT, Game, clearance},
    geometry::hash,
    hotel::{Hotel, TABLES},
    navigation::Routes,
    wardrobe::{CAST, model_id},
};
use glam::{Vec2, Vec3, vec2};
use std::f32::consts::TAU;

/// Unnamed male guest in a dinner jacket who walks the ballroom service route.
const WAITER_ID: usize = 15;

/// How far occupied banquet chairs are pulled back radially so knees and feet
/// stay clear of the floor-length tablecloth while elbows still rest comfortably.
const PULL_MIN: f32 = 0.155;
const PULL_SPAN: f32 = 0.035;

/// Waypoints for the waiter's ballroom circuit (open aisles, tables & mingling zones).
const WAITER_STOPS: [(Vec2, Vec2); 8] = [
    // (stand spot, face toward)
    (vec2(2.65, 2.15), vec2(4.2, 3.2)),       // East open aisle (visible in 01-arrival)
    (vec2(4.15, 4.35), vec2(6.55, 5.6)),      // Table 3 (front-right)
    (vec2(0.0, 5.2), vec2(-2.6, 5.2)),        // Cross runner
    (vec2(-4.10, 4.35), vec2(-6.55, 5.6)),    // Table 1 (front-left)
    (vec2(-2.55, 0.85), vec2(-4.8, 0.2)),     // West open aisle (visible in 16-crowd)
    (vec2(-4.15, -3.55), vec2(-6.55, -4.85)), // Table 0 (near piano)
    (vec2(4.10, -3.55), vec2(6.55, -4.85)),   // Table 2 (back-right)
    (vec2(-8.6, 0.0), vec2(-10.5, 0.0)),      // Kitchen pass refresh
];

/// Chair indices (0..8 around each table) preferred for initial seating.
/// Leaves `chair.1`/`chair.2` (Table 0, i=0,1), `chair.19` (Table 2, i=2) and
/// the `05-table-macro` camera corner (Table 2, i=7) open.
const INITIAL_SEATS: [(usize, usize); 14] = [
    // Table 0 (-6.55, -4.85): visible in 01-arrival, 16-crowd, 19-piano.
    (0, 3),
    (0, 4),
    (0, 5),
    (0, 7),
    // Table 1 (-6.55, 5.6): front-left ballroom.
    (1, 1),
    (1, 3),
    (1, 5),
    // Table 2 (6.55, -4.85): visible in 01-arrival and across roses in 04-table
    // (keep i=1,2,7 open for chairs_test blasts near chair.19 and 05-table-macro).
    (2, 3),
    (2, 4),
    (2, 5),
    // Table 3 (6.55, 5.6): front-right ballroom.
    (3, 1),
    (3, 3),
    (3, 5),
    (3, 7),
];

/// Chairs never pulled or pre-assigned so test fixtures and macro camera stay clear.
fn reserved_chair(table: usize, seat_i: usize) -> bool {
    (table == 0 && (seat_i == 0 || seat_i == 1))
        || (table == 2 && (seat_i == 2 || seat_i == 7))
}

#[derive(Clone, Debug)]
pub(crate) struct ChairSlot {
    pub(crate) fixture_id: String,
    pub(crate) table: usize,
    pub(crate) seat_i: usize,
    pub(crate) base_pos: Vec2,
    pub(crate) base_yaw: f32,
    pub(crate) pull: f32,
    pub(crate) yaw_delta: f32,
    pub(crate) pulled: bool,
    pub(crate) seat_pos: Vec2,
    pub(crate) seat_yaw: f32,
    pub(crate) stand_pos: Vec2,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct SeatClaim {
    pub(crate) slot: usize,
    /// True once the guest has reached `stand_pos` and is sitting/seated.
    pub(crate) seated: bool,
    /// True once a trigger asked them to stand up via a smooth blend.
    pub(crate) rising: bool,
    /// Stagger delay so an entire room doesn't stand on the exact same tick.
    pub(crate) rise_at: f32,
    /// Remembered chair world position to detect external teleports (e.g., tests).
    pub(crate) last_pos: Vec2,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Waiter {
    pub(crate) id: usize,
    pub(crate) stop: usize,
    pub(crate) pause_until: f32,
    pub(crate) active: bool,
}

#[derive(Clone, Debug)]
struct SocialGroup {
    members: Vec<usize>,
    center: Vec2,
    seed: usize,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SocialCue {
    pub(crate) look: Option<Vec3>,
    pub(crate) speaks: bool,
    pub(crate) laughs: f32,
    pub(crate) partner_back: Option<(Vec3, i8)>,
}

#[derive(Clone)]
pub(crate) struct Party {
    pub(crate) enabled: bool,
    pub(crate) chairs: Vec<ChairSlot>,
    pub(crate) claims: [Option<SeatClaim>; CAST],
    pub(crate) waiter: Option<Waiter>,
    pub(crate) cues: [SocialCue; CAST],
    last_group_tick: u32,
}

impl Default for Party {
    fn default() -> Self {
        Self {
            enabled: false,
            chairs: Vec::new(),
            claims: [None; CAST],
            waiter: None,
            cues: [SocialCue::default(); CAST],
            last_group_tick: 0,
        }
    }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn find_stand_spot(nav: &Routes, chair_pos: Vec2, table_center: Vec2, side_pref: f32) -> Option<Vec2> {
    let out = (chair_pos - table_center).normalize_or(Vec2::Y);
    let side = out.perp() * side_pref;
    // Try slightly behind and to the side of the pulled chair first so getting
    // up steps naturally out into the aisle without crossing another chair.
    let offsets = [
        out * 0.68 + side * 0.36,
        out * 0.68 - side * 0.36,
        out * 0.78,
        out * 0.64 + side * 0.56,
        out * 0.64 - side * 0.56,
        out * 0.88 + side * 0.32,
        out * 0.88 - side * 0.32,
        out * 0.96,
        out * 1.10 + side * 0.40,
        out * 1.10 - side * 0.40,
        out * 1.18,
    ];
    for off in offsets {
        let q = chair_pos + off;
        if nav.clear(q) && nav.approach(q, Vec2::ZERO).is_some() {
            return Some(q);
        }
    }
    None
}

impl Party {
    pub(crate) fn is_waiter(&self, id: usize) -> bool {
        self.waiter.is_some_and(|w| w.active && w.id == id)
    }

    pub(crate) fn is_seated_or_claiming(&self, id: usize) -> bool {
        self.claims[id].is_some()
    }

    pub(crate) fn is_chair_seated(&self, id: usize) -> bool {
        self.claims[id].is_some_and(|c| c.seated)
    }

    /// True if a seated guest's position overlaps only their own banquet chair
    /// in the candidate hotel, never another solid or a newly placed obstacle.
    pub(crate) fn seated_clear_in(
        &self,
        id: usize,
        h: &Hotel,
        old_nav: &Routes,
        nav: &Routes,
        pos: Vec2,
    ) -> bool {
        let Some(claim) = self.claims[id].filter(|c| c.seated) else {
            return false;
        };
        let Some(slot) = self.chairs.get(claim.slot) else {
            return false;
        };
        if pos.distance(slot.seat_pos) > 0.75 {
            return false;
        }
        let own = h.chair_solids(&slot.fixture_id);
        // When the mezzanine staircase replaces Table 0, its seated guests stand
        // up onto clear floor rather than vetoing the architectural edit.
        if own.is_empty()
            && slot.table == 0
            && h.fixtures
                .get("table.1")
                .is_some_and(|f| f.solids.is_empty())
        {
            return true;
        }
        if h.portals
            .iter()
            .flat_map(crate::portal::Pair::doors)
            .any(|door| door.blocks(pos, 0.))
        {
            return false;
        }
        !nav.solids.iter().enumerate().any(|(j, s)| {
            !own.contains(&j)
                && s.hits(pos, 0., 0.22)
                && !old_nav
                    .solids
                    .iter()
                    .any(|old| old.center == s.center && old.size == s.size)
        })
    }

    fn slot_taken(&self, slot: usize, except: Option<usize>) -> bool {
        self.claims
            .iter()
            .enumerate()
            .any(|(i, c)| Some(i) != except && c.is_some_and(|c| c.slot == slot))
    }
}

impl Game {
    /// Discover ballroom banquet chairs, seat ~1/3 of the cast at the four
    /// round tables, arrange standing couples, and launch the waiter's route.
    pub(crate) fn init_party(&mut self) {
        if self.set.room().is_some() {
            return;
        }
        let seed = self.dream.seed;
        let raw = self.hotel.banquet_chairs(&self.mood.props);
        if raw.is_empty() {
            return;
        }
        let mut slots = Vec::with_capacity(raw.len());
        for c in raw {
            // Match each fixture chair to its nearest round table.
            let Some((table, &tpos)) = TABLES
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| {
                    a.distance_squared(c.base_pos)
                        .total_cmp(&b.distance_squared(c.base_pos))
                })
                .filter(|(_, p)| p.distance(c.base_pos) < 2.2)
            else {
                continue;
            };
            let rel = c.base_pos - tpos;
            let angle = rel.x.atan2(rel.y).rem_euclid(TAU);
            let seat_i = ((angle / (TAU / 8.)).round() as usize) % 8;
            let h = hash(seed as usize + table * 71 + seat_i * 19);
            let pull = PULL_MIN + PULL_SPAN * h;
            let yaw_delta = (hash(seed as usize + table * 37 + seat_i * 29) - 0.5) * 0.28;
            let out = -heading(c.base_yaw);
            let seat_pos = c.base_pos + out * pull;
            let seat_yaw = c.base_yaw + yaw_delta;
            let side_pref = if (table + seat_i) % 2 == 0 { 1. } else { -1. };
            let Some(stand_pos) = find_stand_spot(&self.nav, seat_pos, tpos, side_pref) else {
                continue;
            };
            slots.push(ChairSlot {
                fixture_id: c.id,
                table,
                seat_i,
                base_pos: c.base_pos,
                base_yaw: c.base_yaw,
                pull,
                yaw_delta,
                pulled: false,
                seat_pos,
                seat_yaw,
                stand_pos,
            });
        }
        if slots.is_empty() {
            return;
        }

        // Choose which unnamed guests sit at the 13 initial chairs, avoiding
        // duplicate silhouettes at the same table, the waiter, and guest 8.
        let mut pool: Vec<usize> = (NAMES.len() + 1..CAST)
            .filter(|&id| id != WAITER_ID && self.alive(id))
            .collect();
        // Deterministic shuffle by seed.
        pool.sort_by(|&a, &b| {
            hash(seed as usize + a * 131 + 17)
                .total_cmp(&hash(seed as usize + b * 131 + 17))
        });

        let mut table_occupants: [Vec<usize>; 4] = Default::default();
        let mut claims: [Option<SeatClaim>; CAST] = [None; CAST];
        let mut moved_solids = Vec::new();

        for &(table, seat_i) in &INITIAL_SEATS {
            let Some(slot_idx) = slots
                .iter()
                .position(|s| s.table == table && s.seat_i == seat_i)
            else {
                continue;
            };
            if reserved_chair(table, seat_i) {
                continue;
            }
            // Pick a guest whose cut/face does not repeat at this table.
            let pick = pool
                .iter()
                .position(|&id| {
                    !table_occupants[table]
                        .iter()
                        .any(|&other| same_cut(id, other))
                })
                .or_else(|| (!pool.is_empty()).then_some(0));
            let Some(pos_in_pool) = pick else { break };
            let guest_id = pool.remove(pos_in_pool);

            // Pull the occupied chair back smoothly in the hotel so legs clear the tablecloth.
            let slot = &mut slots[slot_idx];
            if let Some(moved) = self.hotel.set_chair_offset(
                &slot.fixture_id,
                vec2(0., -slot.pull),
                slot.yaw_delta,
            ) {
                slot.pulled = true;
                moved_solids.extend_from_slice(&moved);
            } else {
                // Fallback if chair could not move: sit at its current base pose.
                slot.seat_pos = slot.base_pos;
                slot.seat_yaw = slot.base_yaw;
            }
            // Re-verify stand spot against the chair's final pose.
            if let Some(sp) = find_stand_spot(
                &self.nav,
                slot.seat_pos,
                TABLES[table],
                if (table + seat_i) % 2 == 0 { 1. } else { -1. },
            ) {
                slot.stand_pos = sp;
            }

            let seat_pos = slot.seat_pos;
            let seat_yaw = slot.seat_yaw;
            let p = &mut self.people[guest_id];
            p.pos = seat_pos;
            p.yaw = seat_yaw;
            p.seated = 1.;
            p.gesture = Gesture::Sit;
            p.ease = 0.;
            p.activity = Gesture::Sit.activity().into();
            p.next = 28. + 42. * hash(seed as usize + guest_id * 43);

            claims[guest_id] = Some(SeatClaim {
                slot: slot_idx,
                seated: true,
                rising: false,
                rise_at: 0.,
                last_pos: seat_pos,
            });
            table_occupants[table].push(guest_id);
        }

        // Sync moved chair solids into both Jolt and Detour while preserving
        // candelabra stands and dynamic solids already in `self.nav.solids`,
        // then recompute stand_pos against the updated nav mesh.
        if !moved_solids.is_empty() {
            let mut nav_solids = self.nav.solids.clone();
            for &idx in &moved_solids {
                if idx < nav_solids.len() {
                    nav_solids[idx] = self.hotel.solids[idx];
                }
                self.world.move_fixed(idx, self.hotel.solids[idx]);
            }
            let _ = self.nav.update_solids(nav_solids, &moved_solids);
            for slot in &mut slots {
                let side_pref = if (slot.table + slot.seat_i) % 2 == 0 {
                    1.
                } else {
                    -1.
                };
                let anchor = if slot.pulled {
                    slot.seat_pos
                } else {
                    slot.base_pos
                };
                if let Some(sp) =
                    find_stand_spot(&self.nav, anchor, TABLES[slot.table], side_pref)
                {
                    slot.stand_pos = sp;
                } else if !self.nav.clear(slot.stand_pos) {
                    slot.stand_pos = self.nav.nearest(anchor);
                }
            }
            // Ensure no standing guest spawned by `table_party` before chairs
            // were pulled now overlaps a pulled chair's solid.
            for i in 0..CAST {
                if claims[i].is_some() || !self.alive(i) {
                    continue;
                }
                let at = self.people[i].pos;
                if !self.nav.clear(at) {
                    if let Some(clear) = self.landing(i, at, 1.8) {
                        self.people[i].pos = clear;
                    } else {
                        self.people[i].pos = self.nav.nearest(at);
                    }
                }
            }
        }

        // Place 3 natural standing couples close together in clear ballroom spots
        // so warm postures (hand on partner's back) read immediately on arrival.
        let couple_anchors: [(Vec2, f32); 3] = [
            (vec2(-3.10, 4.30), 0.72),  // Left foreground in 01-arrival
            (vec2(4.65, 2.30), -0.95),  // Right mid-ground in 01-arrival
            (vec2(-3.85, -1.95), 0.95), // Center-left in 16-crowd
        ];
        for (k, &(anchor, base_yaw)) in couple_anchors.iter().enumerate() {
            let mut pair = Vec::new();
            while let Some(pos_in_pool) = pool.iter().position(|&id| {
                pair.is_empty()
                    || (id % 2 != pair[0] % 2 && !same_cut(id, pair[0]))
            }) {
                pair.push(pool.remove(pos_in_pool));
                if pair.len() == 2 {
                    break;
                }
            }
            if pair.len() < 2 {
                break;
            }
            let (a, b) = (pair[0], pair[1]);
            let right = heading(base_yaw).perp();
            let p_a = anchor - right * 0.285;
            let p_b = anchor + right * 0.285;
            let clear_of_others = |p: Vec2| {
                self.nav.clear(p)
                    && self.people.iter().enumerate().all(|(j, other)| {
                        j == a || j == b || !self.alive(j) || other.pos.distance(p) > 0.92
                    })
            };
            if clear_of_others(p_a) && clear_of_others(p_b) {
                self.people[a].pos = p_a;
                self.people[a].yaw = base_yaw + 0.14;
                self.people[a].next = 18. + 14. * hash(seed as usize + k * 53);
                self.people[b].pos = p_b;
                self.people[b].yaw = base_yaw - 0.14;
                self.people[b].next = 18. + 14. * hash(seed as usize + k * 53 + 7);
            }
        }

        // Start stationary standing guests already settled into relaxed weight-on-one-leg
        // stances rather than warming up from symmetric neutral at arrival.
        for i in 0..CAST {
            let p = &mut self.people[i];
            if p.seated == 0. && p.route.is_empty() && !p.fallen {
                p.ease = 1.;
            }
        }

        // Launch the tuxedo waiter mid-route along the open east ballroom aisle
        // carrying a gleaming silver champagne tray visible right from arrival.
        let mut waiter = None;
        if WAITER_ID < CAST && self.alive(WAITER_ID) && claims[WAITER_ID].is_none() {
            let start_spot = self
                .landing(WAITER_ID, vec2(3.45, -1.35), 1.0)
                .unwrap_or(self.people[WAITER_ID].pos);
            let route = self
                .landing(WAITER_ID, WAITER_STOPS[0].0, 0.9)
                .and_then(|goal| self.nav.route(start_spot, goal))
                .unwrap_or_default();
            let p = &mut self.people[WAITER_ID];
            p.pos = start_spot;
            p.yaw = bearing(WAITER_STOPS[0].0 - start_spot);
            p.tray = true;
            p.ease = 0.;
            p.activity = "Serving champagne".into();
            p.next = 9999.;
            p.route = route;
            waiter = Some(Waiter {
                id: WAITER_ID,
                stop: 0,
                pause_until: 0.,
                active: true,
            });
        }

        self.party = Party {
            enabled: true,
            chairs: slots,
            claims,
            waiter,
            cues: [SocialCue::default(); CAST],
            last_group_tick: u32::MAX,
        };
        // Populate initial conversation turns immediately so frame 0 has live gaze/speech.
        self.update_party_social();
    }

    /// Re-apply pulled-back poses for currently occupied chairs whenever the
    /// hotel rebuilds (e.g., on mezzanine toggle or unrelated edits).
    pub(crate) fn reapply_party_chairs(&self, hotel: &mut Hotel) {
        if !self.party.enabled {
            return;
        }
        for slot in &self.party.chairs {
            if !slot.pulled {
                continue;
            }
            let _ = hotel.set_chair_offset(
                &slot.fixture_id,
                vec2(0., -slot.pull),
                slot.yaw_delta,
            );
        }
    }

    /// Advance seated chair triggers, waiter circuit, group dissolve/re-form,
    /// conversation turns, shared laughs, and couple embraces.
    pub(crate) fn step_party(&mut self) {
        if !self.party.enabled || self.set.room().is_some() {
            return;
        }
        let now = self.time();
        let duet_active = self
            .director
            .current
            .as_ref()
            .is_some_and(crate::events::Run::duet);
        let room_alarm = self.mood.fire || self.hunted();

        // 1. Validate chair integrity & stand-up triggers for every seated guest.
        let chairs_now = self.hotel.banquet_chairs(&self.mood.props);
        for i in 0..CAST {
            let Some(mut claim) = self.party.claims[i] else {
                continue;
            };
            let slot = &self.party.chairs[claim.slot];
            let slot_fixture_id = slot.fixture_id.clone();
            let slot_table = slot.table;
            let slot_seat_i = slot.seat_i;
            let slot_pull = slot.pull;
            let slot_yaw_delta = slot.yaw_delta;
            let slot_pulled = slot.pulled;
            let slot_seat_pos = slot.seat_pos;
            let slot_seat_yaw = slot.seat_yaw;
            let slot_base_pos = slot.base_pos;
            let slot_base_yaw = slot.base_yaw;
            let slot_stand_pos = slot.stand_pos;
            let p = &self.people[i];

            // If someone died or was externally teleported (e.g. a test harness),
            // drop the claim immediately so nothing pulls them back.
            if !self.alive(i) || (claim.seated && p.pos.distance(claim.last_pos) > 0.75) {
                self.party.claims[i] = None;
                if self.alive(i) && p.gesture == Gesture::Sit {
                    self.people[i].seated = 0.;
                    self.people[i].gesture = Gesture::Idle;
                }
                continue;
            }
            if !claim.seated {
                claim.last_pos = p.pos;
                self.party.claims[i] = Some(claim);
            }
            if p.frozen() {
                continue;
            }

            let expected_pos = if slot_pulled {
                slot_seat_pos
            } else {
                slot_base_pos
            };
            let expected_yaw = if slot_pulled {
                slot_seat_yaw
            } else {
                slot_base_yaw
            };
            let chair_state = chairs_now.iter().find(|c| c.id == slot_fixture_id);
            let chair_gone_or_moved = chair_state.is_none_or(|c| {
                let dy = (c.yaw - expected_yaw).sin().atan2((c.yaw - expected_yaw).cos());
                c.disturbed || c.pos.distance(expected_pos) > 0.14 || dy.abs() > 0.35
            });
            let chair_taken = self.camera.p.distance(slot_seat_pos) < 0.42
                || self.people.iter().enumerate().any(|(j, other)| {
                    j != i
                        && self.alive(j)
                        && other.pos.distance(slot_seat_pos) < 0.42
                });
            let startled = room_alarm
                || p.notice.startled(now).is_some()
                || p.reaction.is_some()
                || p.burning()
                || p.alarm
                || p.hunter.is_some();
            let called = self.director.owns(i)
                || self.at_chat(i)
                || self.set.working(i)
                || p.follow.is_some()
                || p.directed > now
                || !p.route.is_empty() && claim.seated;

            if !claim.rising {
                if startled || chair_gone_or_moved || chair_taken || called {
                    claim.rising = true;
                    claim.rise_at = now;
                } else if duet_active {
                    claim.rising = true;
                    claim.rise_at = now + 1.35 * hash(self.dream.seed as usize + i * 23);
                } else if claim.seated && now >= p.next {
                    // Natural circulation: stand up after a long dinner chat to mingle.
                    claim.rising = true;
                    claim.rise_at = now;
                }
                self.party.claims[i] = Some(claim);
            }

            // If they were still walking toward the chair and got interrupted, cancel cleanly.
            if !claim.seated && claim.rising {
                self.party.claims[i] = None;
                continue;
            }

            // If walking to sit down and arrived at `stand_pos`, start the sit blend!
            if !claim.seated
                && p.route.is_empty()
                && p.pos.distance(slot_stand_pos) < 0.45
            {
                // Make sure the chair is still free before sitting down.
                if chair_gone_or_moved || chair_taken {
                    self.party.claims[i] = None;
                } else {
                    if !slot_pulled
                        && !reserved_chair(slot_table, slot_seat_i)
                        && let Some(moved) = self.hotel.set_chair_offset(
                            &slot_fixture_id,
                            vec2(0., -slot_pull),
                            slot_yaw_delta,
                        )
                    {
                        self.party.chairs[claim.slot].pulled = true;
                        let mut nav_solids = self.nav.solids.clone();
                        for &idx in &moved {
                            if idx < nav_solids.len() {
                                nav_solids[idx] = self.hotel.solids[idx];
                            }
                            self.world.move_fixed(idx, self.hotel.solids[idx]);
                        }
                        let _ = self.nav.update_solids(nav_solids, &moved);
                        let side_pref = if (slot_table + slot_seat_i) % 2 == 0 {
                            1.
                        } else {
                            -1.
                        };
                        if let Some(sp) = find_stand_spot(
                            &self.nav,
                            slot_seat_pos,
                            TABLES[slot_table],
                            side_pref,
                        ) {
                            self.party.chairs[claim.slot].stand_pos = sp;
                        }
                    }
                    claim.seated = true;
                    claim.last_pos = p.pos;
                    self.party.claims[i] = Some(claim);
                    self.people[i].activity = Gesture::Sit.activity().into();
                    self.people[i].next = now + 26. + 32. * hash(self.dream.seed as usize + i * 71 + self.step_no as usize);
                }
            }
        }

        // 2. Step the waiter's service route.
        self.step_waiter(now, room_alarm, duet_active);

        // 3. Recompute conversation rings, turn-taking, laughs, and standing couples.
        if self.step_no.is_multiple_of(15) || self.party.last_group_tick == u32::MAX {
            self.update_party_social();
        }
    }

    fn step_waiter(&mut self, now: f32, room_alarm: bool, duet_active: bool) {
        let Some(mut w) = self.party.waiter else {
            return;
        };
        let i = w.id;
        let p = &self.people[i];
        let interrupted = !self.alive(i)
            || p.frozen()
            || room_alarm
            || p.notice.startled(now).is_some()
            || p.reaction.is_some()
            || p.burning()
            || p.hunter.is_some()
            || p.directed > now
            || p.follow.is_some()
            || self.director.owns(i)
            || self.set.working(i);

        if interrupted {
            if w.active {
                w.active = false;
                self.people[i].tray = false;
                self.party.waiter = Some(w);
            }
            return;
        }
        if !w.active {
            // Resume waiter service once the ballroom calms down.
            if p.route.is_empty() && !duet_active {
                w.active = true;
                self.people[i].tray = true;
                self.people[i].activity = "Serving champagne".into();
                w.pause_until = now + 1.5;
            }
            self.party.waiter = Some(w);
            return;
        }

        // Keep waiter out of the center runner while the couple dances.
        if duet_active && WAITER_STOPS[w.stop].0.x.abs() < 2.6 {
            w.stop = (w.stop + 1) % WAITER_STOPS.len();
            self.people[i].route.clear();
        }

        if !self.people[i].route.is_empty() {
            w.pause_until = now + 3.4 + 2.2 * hash(self.dream.seed as usize + w.stop * 41 + self.step_no as usize / 60);
            self.party.waiter = Some(w);
            return;
        }

        // Paused at stop: turn gently toward the table or nearby guests, then move on.
        let face = WAITER_STOPS[w.stop].1;
        let at = self.people[i].pos;
        self.people[i].turn(bearing(face - at), 4.);
        self.party.cues[i].look = Some(xz(face, 1.32));
        if now >= w.pause_until {
            w.stop = (w.stop + 1) % WAITER_STOPS.len();
            if duet_active && WAITER_STOPS[w.stop].0.x.abs() < 2.6 {
                w.stop = (w.stop + 1) % WAITER_STOPS.len();
            }
            let next_spot = WAITER_STOPS[w.stop].0;
            if let Some(goal) = self.landing(i, next_spot, 1.1)
                && let Some(path) = self.nav.route(self.people[i].pos, goal)
            {
                let a = &mut self.people[i];
                a.route = path;
                a.activity = "Serving champagne".into();
                a.next = now + 30.;
            } else {
                w.pause_until = now + 2.;
            }
        }
        self.party.waiter = Some(w);
    }

    /// Handle a banquet-chair sit/stand transition inside `move_people`.
    /// Returns `true` if this guest's motion was fully handled for this tick.
    pub(crate) fn step_chair_motion(&mut self, i: usize, now: f32, regard: Option<Vec3>) -> bool {
        let Some(mut claim) = self.party.claims[i] else {
            return false;
        };
        if !claim.seated {
            return false;
        }
        let slot_stand_pos = self.party.chairs[claim.slot].stand_pos;
        let slot_seat_pos = self.party.chairs[claim.slot].seat_pos;
        let slot_seat_yaw = self.party.chairs[claim.slot].seat_yaw;
        let slot_table = self.party.chairs[claim.slot].table;
        let urgent = self.mood.fire
            || self.hunted()
            || self.people[i].notice.startled(now).is_some()
            || self.people[i].reaction.is_some()
            || self.people[i].burning()
            || self.people[i].hunter.is_some();

        let a = &mut self.people[i];
        let before = a.pos;

        if claim.rising && now >= claim.rise_at {
            let landing = if self.nav.clear(slot_stand_pos) {
                slot_stand_pos
            } else {
                self.nav.nearest(slot_seat_pos)
            };
            // Stand up by a smooth real blend: hips rise first, then step out onto `landing`.
            let rate = if urgent { 2.15 } else { 1.18 };
            a.seated = (a.seated - DT * rate).max(0.);
            let move_t = smooth(0., 0.65, a.seated);
            let next_pos = landing.lerp(slot_seat_pos, move_t);
            let dist = before.distance(next_pos);
            a.pos = next_pos;
            a.travel += dist;
            let step_gait = if dist > 0.0005 && a.seated < 0.64 { 0.72 } else { 0. };
            a.gait += (step_gait - a.gait) * (DT * 12.);
            a.social += (0. - a.social) * (DT * 8.);
            a.laugh += (0. - a.laugh) * (DT * 10.);
            a.partner_blend = 0.;
            a.alarm = urgent;
            if a.seated < 0.55 {
                let out_yaw = bearing(landing - slot_seat_pos);
                a.turn(out_yaw, 5.5);
            }
            if a.seated <= 0. {
                a.seated = 0.;
                a.pos = landing;
                a.gesture = Gesture::Idle;
                a.activity = "Mingling".into();
                self.party.claims[i] = None;
                // If standing up from natural circulation (not an event/emergency),
                // let the next round pick a standing group cleanly.
                if a.route.is_empty() && !urgent && !self.director.owns(i) {
                    a.next = now + 0.25;
                }
            } else {
                a.gesture = Gesture::Sit;
                claim.last_pos = a.pos;
                self.party.claims[i] = Some(claim);
            }
            return true;
        }

        // Sitting down or remaining comfortably seated at the banquet table.
        if a.seated < 1. {
            a.seated = (a.seated + DT * 1.08).min(1.);
            let move_t = smooth(0., 0.58, a.seated);
            let next_pos = slot_stand_pos.lerp(slot_seat_pos, move_t);
            let dist = before.distance(next_pos);
            a.pos = next_pos;
            a.travel += dist;
            let step_gait = if dist > 0.0005 && a.seated < 0.56 { 0.68 } else { 0. };
            a.gait += (step_gait - a.gait) * (DT * 12.);
            a.turn(slot_seat_yaw, 5.);
        } else {
            a.pos = slot_seat_pos;
            a.yaw = slot_seat_yaw;
            a.gait += (0. - a.gait) * (DT * 10.);
            a.accelerate(0.);
        }
        a.gesture = Gesture::Sit;
        a.alarm = false;
        a.applause = 0.;
        a.dance = 0.;
        a.partner_blend = 0.;

        // Gaze, conversation turns and laughter while seated.
        let cue = self.party.cues[i];
        let target = regard
            .or(cue.look)
            .or_else(|| Some(xz(TABLES[slot_table], 1.18)));
        if let Some(look) = target {
            a.look_at = look;
        }
        a.attention += (1. - a.attention) * (DT * 5.5);
        let speaks = cue.speaks && a.seated > 0.92;
        a.social += (f32::from(u8::from(speaks)) - a.social) * (DT * 6.5);
        a.laugh += (cue.laughs * a.seated - a.laugh) * (DT * 7.5);

        claim.last_pos = a.pos;
        self.party.claims[i] = Some(claim);
        true
    }

    /// Form conversation rings (both around each round table and among nearby
    /// standing guests), assign turn-taking speakers and shared laugh beats,
    /// and match standing pairs for a warm hand-on-partner's-back pose.
    fn update_party_social(&mut self) {
        self.party.last_group_tick = self.step_no;
        let now = self.time();
        let seed = self.dream.seed as usize;
        let mut cues = [SocialCue::default(); CAST];
        let mut groups: Vec<SocialGroup> = Vec::new();
        let mut assigned = [false; CAST];

        // A. Seated table groups (plus any standing guest lingering right by that table).
        for (table_idx, &tpos) in TABLES.iter().enumerate() {
            let mut members = Vec::new();
            for i in 0..CAST {
                if !self.alive(i) || self.people[i].frozen() || self.party.is_waiter(i) {
                    continue;
                }
                let at_table = self.party.claims[i]
                    .is_some_and(|c| c.seated && !c.rising && self.party.chairs[c.slot].table == table_idx);
                if at_table {
                    members.push(i);
                    assigned[i] = true;
                }
            }
            if !members.is_empty() {
                groups.push(SocialGroup {
                    members,
                    center: tpos,
                    seed: seed.wrapping_add(table_idx * 997 + 13),
                });
            }
        }

        // B. Standing conversation pairs and small rings (2..=4 guests within 2.5 m).
        for i in 0..CAST {
            if assigned[i]
                || !self.alive(i)
                || self.people[i].frozen()
                || self.party.is_waiter(i)
                || !self.people[i].route.is_empty()
                || self.people[i].seated > 0.
                || self.director.owns(i)
                || self.at_chat(i)
                || self.set.working(i)
                || self.people[i].hunter.is_some()
                || self.people[i].alarm
            {
                continue;
            }
            let mut members = vec![i];
            let mut sum = self.people[i].pos;
            assigned[i] = true;
            for j in (i + 1)..CAST {
                if members.len() >= 4 {
                    break;
                }
                if assigned[j]
                    || !self.alive(j)
                    || self.people[j].frozen()
                    || self.party.is_waiter(j)
                    || !self.people[j].route.is_empty()
                    || self.people[j].seated > 0.
                    || self.director.owns(j)
                    || self.at_chat(j)
                    || self.set.working(j)
                    || self.people[j].hunter.is_some()
                    || self.people[j].alarm
                {
                    continue;
                }
                let center = sum / members.len() as f32;
                let p = self.people[j].pos;
                if p.distance(center) < 2.35 && self.nav.straight(self.people[i].pos, p) {
                    members.push(j);
                    sum += p;
                    assigned[j] = true;
                }
            }
            if members.len() >= 2 {
                let center = sum / members.len() as f32;
                let gseed = seed.wrapping_add(
                    (center.x * 10.).round().abs() as usize * 131
                        + (center.y * 10.).round().abs() as usize * 53,
                );
                groups.push(SocialGroup {
                    members,
                    center,
                    seed: gseed,
                });
            }
        }

        // C. Assign exactly ONE active speaker per group + staggered shared laugh beats.
        for g in &groups {
            if g.members.len() < 2 {
                let only = g.members[0];
                cues[only].look = Some(xz(g.center, 1.15));
                continue;
            }
            let turn_len = 4.6 + 2.2 * hash(g.seed + 5);
            let clock = now / turn_len + 7. * hash(g.seed + 11);
            let turn = clock as usize;
            let into = clock.fract() * turn_len;
            let speaker_idx = turn % g.members.len();
            let speaker = g.members[speaker_idx];
            let speaker_face = self.people[speaker].sight_point(1.56);

            // About half of turns end with a shared laugh ripple across the group.
            let funny = hash(g.seed + turn * 37 + 19) > 0.42;
            let laugh_start = turn_len - 2.05;
            let speaking_now = into < turn_len - 0.65;

            for &member in &g.members {
                if member == speaker {
                    // Speaker glances across listeners over the course of their turn.
                    let listeners = g.members.len() - 1;
                    let target_slot = ((into / 2.2) as usize) % listeners;
                    let listener = g.members[if target_slot >= speaker_idx {
                        target_slot + 1
                    } else {
                        target_slot
                    }];
                    cues[member].look = Some(self.people[listener].sight_point(1.56));
                    cues[member].speaks = speaking_now;
                    if funny && into > laugh_start + 0.35 {
                        cues[member].laughs = 0.68
                            * smooth(laugh_start + 0.35, laugh_start + 0.75, into)
                            * smooth(turn_len, turn_len - 0.45, into);
                    }
                } else {
                    cues[member].look = Some(speaker_face);
                    cues[member].speaks = false;
                    if funny {
                        let lag = 0.14 + 0.24 * hash(member * 29 + turn * 7);
                        let onset = laugh_start + lag;
                        let peak = 0.62 + 0.38 * hash(member * 43 + turn * 13);
                        cues[member].laughs = peak
                            * smooth(onset, onset + 0.36, into)
                            * smooth(turn_len, turn_len - 0.42, into);
                    }
                }
            }
        }

        // D. Standing couples (both mingling pairs and dance spectators side by side):
        //    one partner places a warm hand on the other's mid-back.
        let mut paired = [false; CAST];
        for i in NAMES.len()..CAST {
            if paired[i]
                || !self.alive(i)
                || self.people[i].frozen()
                || self.party.is_waiter(i)
                || self.people[i].seated > 0.
                || !self.people[i].route.is_empty()
                || self.people[i].gait > 0.08
                || self.people[i].alarm
                || self.people[i].gesture == Gesture::Applause
                || self.people[i].gesture == Gesture::Cheers
                || self.people[i].gesture == Gesture::Toast
                || self.people[i].gesture == Gesture::Pose
            {
                continue;
            }
            let a = &self.people[i];
            let a_fwd = heading(a.yaw);
            let a_left = vec2(-a_fwd.y, a_fwd.x);
            let best = (NAMES.len()..CAST)
                .filter(|&j| {
                    if j == i
                        || paired[j]
                        || !self.alive(j)
                        || self.people[j].frozen()
                        || self.party.is_waiter(j)
                        || self.people[j].seated > 0.
                        || !self.people[j].route.is_empty()
                        || self.people[j].gait > 0.08
                        || self.people[j].alarm
                    {
                        return false;
                    }
                    let b = &self.people[j];
                    let d = a.pos.distance(b.pos);
                    if !(0.44..=0.88).contains(&d) {
                        return false;
                    }
                    // Facing roughly the same direction (or gently angled inward).
                    let b_fwd = heading(b.yaw);
                    if a_fwd.dot(b_fwd) < 0.42 {
                        return false;
                    }
                    // Partner stands mostly to the left or right, not behind or directly ahead.
                    let rel = (b.pos - a.pos) / d;
                    rel.dot(a_left).abs() > 0.62
                })
                .min_by(|&x, &y| {
                    a.pos
                        .distance_squared(self.people[x].pos)
                        .total_cmp(&a.pos.distance_squared(self.people[y].pos))
                });
            let Some(j) = best else { continue };
            // Deterministic choice of who reaches so couples stay gentle and asymmetric.
            let (giver, receiver) = if i % 2 == 1 && j % 2 == 0 {
                (i, j)
            } else if j % 2 == 1 && i % 2 == 0 {
                (j, i)
            } else if hash(seed + i * 19 + j * 31) > 0.32 {
                (i, j)
            } else {
                continue;
            };
            let g = &self.people[giver];
            let r = &self.people[receiver];
            let g_fwd = heading(g.yaw);
            let g_left = vec2(-g_fwd.y, g_fwd.x);
            let side = if (r.pos - g.pos).dot(g_left) > 0. {
                1i8
            } else {
                -1i8
            };
            // Don't overwrite the left hand if the giver is holding a champagne flute.
            if side > 0 && crate::wardrobe::seat_carries_flute(giver, &g.motion) {
                continue;
            }
            let r_fwd = heading(r.yaw);
            let back_y = r.floor + if model_id(receiver) % 2 == 0 { 1.12 } else { 1.21 };
            let back = xz(r.pos - r_fwd * 0.132, back_y);
            cues[giver].partner_back = Some((back, side));
            paired[giver] = true;
            paired[receiver] = true;
        }

        // Preserve waiter look cue if paused.
        if let Some(w) = self.party.waiter.filter(|w| w.active) {
            cues[w.id].look = self.party.cues[w.id].look;
        }
        self.party.cues = cues;
    }

    /// Apply smooth party cues (social turn, laughter, partner back touch) to a
    /// standing guest at the end of `move_people`.
    pub(crate) fn apply_standing_party(
        &mut self,
        i: usize,
        walking: bool,
        watching: bool,
        danger: bool,
        paired_duet: bool,
    ) {
        if !self.party.enabled {
            return;
        }
        let cue = self.party.cues[i];
        let a = &mut self.people[i];
        let calm = !walking && !watching && !danger && !paired_duet && !self.mood.fire && a.seated == 0.;
        let laugh_goal = if calm && matches!(a.gesture, Gesture::Idle | Gesture::Watch) {
            cue.laughs
        } else {
            0.
        };
        a.laugh += (laugh_goal - a.laugh) * (DT * 7.5);
        if let Some((back, side)) = cue.partner_back.filter(|_| calm) {
            a.partner_back = back;
            a.partner_side = side;
            a.partner_blend += (1. - a.partner_blend) * (DT * 5.5);
        } else {
            a.partner_blend += (0. - a.partner_blend) * (DT * 9.);
            if a.partner_blend < 0.005 {
                a.partner_blend = 0.;
            }
        }
    }

    /// Called by `crowd::round` for unnamed guests so groups naturally dissolve
    /// and re-form: either walk to join another standing ring or take an empty
    /// banquet chair and sit down.
    pub(crate) fn party_next_destination(&mut self, id: usize) -> bool {
        if !self.party.enabled
            || id < NAMES.len()
            || self.party.is_waiter(id)
            || self.party.is_seated_or_claiming(id)
            || self.set.room().is_some()
            || self.director.current.as_ref().is_some_and(crate::events::Run::duet)
            || self.mood.fire
        {
            return false;
        }
        let now = self.time();
        let roll = self.rng(100);

        // 1. About 35% of the time, if fewer than 14 guests are seated, take a free banquet chair!
        let seated_count = self.party.claims.iter().flatten().count();
        if roll < 38 && seated_count < 14 {
            let chairs_now = self.hotel.banquet_chairs(&self.mood.props);
            let start = self.rng(self.party.chairs.len().max(1));
            for offset in 0..self.party.chairs.len() {
                let slot_idx = (start + offset) % self.party.chairs.len();
                let slot_table = self.party.chairs[slot_idx].table;
                let slot_seat_i = self.party.chairs[slot_idx].seat_i;
                let slot_stand_pos = self.party.chairs[slot_idx].stand_pos;
                let slot_fixture_id = self.party.chairs[slot_idx].fixture_id.clone();
                if reserved_chair(slot_table, slot_seat_i)
                    || self.party.slot_taken(slot_idx, None)
                {
                    continue;
                }
                let ok_chair = chairs_now
                    .iter()
                    .find(|c| c.id == slot_fixture_id)
                    .is_some_and(|c| !c.disturbed);
                if !ok_chair
                    || !self.nav.clear(slot_stand_pos)
                    || slot_stand_pos.distance(self.camera.p) < clearance(id) + 0.35
                {
                    continue;
                }
                // Avoid identical face at the same table.
                let twin = self.party.claims.iter().enumerate().any(|(j, c)| {
                    c.is_some_and(|c| {
                        self.party.chairs[c.slot].table == slot_table && same_cut(id, j)
                    })
                });
                if twin {
                    continue;
                }
                let dur = 16. + self.people[id].pos.distance(slot_stand_pos) / 1.4;
                if self.go(id, slot_stand_pos, "Taking a seat", dur) {
                    self.party.claims[id] = Some(SeatClaim {
                        slot: slot_idx,
                        seated: false,
                        rising: false,
                        rise_at: 0.,
                        last_pos: self.people[id].pos,
                    });
                    return true;
                }
            }
        }

        // 2. Otherwise, dissolve out of the current group and walk to join another
        //    standing guest or small ring in the ballroom!
        if roll < 82 {
            let my_pos = self.people[id].pos;
            let start = self.rng(CAST - NAMES.len());
            for k in 0..(CAST - NAMES.len()) {
                let other = NAMES.len() + (start + k) % (CAST - NAMES.len());
                if other == id
                    || !self.alive(other)
                    || self.party.is_waiter(other)
                    || self.people[other].seated > 0.
                    || !self.people[other].route.is_empty()
                    || same_cut(id, other)
                {
                    continue;
                }
                let target_pos = self.people[other].pos;
                if target_pos.x.abs() > 9.2
                    || !(-7.2..=8.2).contains(&target_pos.y)
                    || my_pos.distance(target_pos) < 2.6
                {
                    continue;
                }
                // Pick a clear spot ~1.15 m in front/beside the other guest so they form a ring.
                let front = target_pos + heading(self.people[other].yaw) * 1.18;
                if let Some(spot) = self.landing_where(id, front, 1.35, |q| {
                    let d = q.distance(target_pos);
                    (0.88..=1.75).contains(&d)
                        && q.x.abs() > 1.85
                        && q.x.abs() < 9.2
                        && self.nav.straight(q, target_pos)
                }) {
                    let dur = 16. + self.rng(16) as f32 + my_pos.distance(spot) / 1.45;
                    if self.go(id, spot, "Joining a conversation", dur) {
                        self.people[id].intent.watch_social(target_pos);
                        self.people[id].next = now + dur;
                        return true;
                    }
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3Swizzles;

    #[test]
    fn ballroom_starts_with_a_third_of_guests_seated_and_a_waiter_walking() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        let seated: Vec<usize> = (0..CAST)
            .filter(|&i| g.people[i].seated > 0.9 && g.people[i].gesture == Gesture::Sit)
            .collect();
        assert!(
            (10..=16).contains(&seated.len()),
            "expected ~1/3 seated at round tables, got {}",
            seated.len()
        );
        // Chair 19 (used by chairs_test) stays open at spawn.
        let chair19 = g.hotel.fixtures.get("chair.19").unwrap().pos.xz();
        assert!(
            seated
                .iter()
                .all(|&i| g.people[i].pos.distance(chair19) > 0.5),
            "chair.19 must remain unoccupied at spawn"
        );
        // Waiter starts carrying a tray on an active route.
        let w = g.party.waiter.expect("waiter active");
        assert!(w.active && g.people[w.id].tray);
        assert!(!g.people[w.id].route.is_empty());

        // Determinism: a second game with the same seed matches bit-for-bit after 120 ticks.
        let mut g2 = Game::new(1737324).unwrap();
        g2.start();
        for _ in 0..120 {
            g.tick();
            g2.tick();
        }
        for i in 0..CAST {
            assert_eq!(g.people[i].pos, g2.people[i].pos);
            assert_eq!(g.people[i].seated, g2.people[i].seated);
            assert_eq!(g.people[i].yaw, g2.people[i].yaw);
            assert_eq!(g.people[i].social, g2.people[i].social);
            assert_eq!(g.people[i].laugh, g2.people[i].laugh);
        }
    }

    #[test]
    fn seated_guests_stand_up_by_a_real_blend_when_dance_starts_or_startled() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        let seated: Vec<usize> = (0..CAST)
            .filter(|&i| g.people[i].seated > 0.9 && g.people[i].gesture == Gesture::Sit)
            .collect();
        assert!(!seated.is_empty());
        g.rule("stage('dance')", 0).unwrap();
        let mut saw_mid_blend = false;
        for _ in 0..240 {
            g.tick();
            if seated
                .iter()
                .any(|&i| (0.15..0.85).contains(&g.people[i].seated))
            {
                saw_mid_blend = true;
            }
        }
        assert!(saw_mid_blend, "seated guests must stand via a real blend");
        for &i in &seated {
            assert_eq!(
                g.people[i].seated, 0.,
                "guest {i} did not finish standing for the dance"
            );
            assert!(
                g.nav.clear(g.people[i].pos),
                "stood-up guest {i} ended up off clear floor: {:?}",
                g.people[i].pos
            );
        }
    }

    #[test]
    fn seated_guest_targeting_collision_and_chair_removal_agree() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        let guest = (0..CAST)
            .find(|&i| g.people[i].seated > 0.9 && g.people[i].gesture == Gesture::Sit)
            .unwrap();
        let seat_pos = g.people[guest].pos;
        // Raycast targeting hits the seated guest right on their chair at seated torso height.
        let eye = xz(seat_pos + Vec2::Y * 1.6, 1.05);
        let target = xz(seat_pos, 0.90);
        let dir = (target - eye).normalize();
        let hit = g.raycast(eye, dir, 3.0, true);
        assert!(
            matches!(hit.map(|s| s.contact), Some(crate::contact::Hit::Guest(id)) if id == guest),
            "raycast targeting must hit seated guest {guest} at {seat_pos:?}"
        );
        // Taking / hiding their chair makes them stand up smoothly via a real blend.
        let chair_idx = g.party.claims[guest].unwrap().slot;
        let chair_id = g.party.chairs[chair_idx].fixture_id.clone();
        g.rule(&format!("alter('{chair_id}',{{hidden:true}})"), 0)
            .unwrap();
        let mut saw_mid = false;
        for _ in 0..120 {
            g.tick();
            if (0.15..0.85).contains(&g.people[guest].seated) {
                saw_mid = true;
            }
        }
        assert!(saw_mid, "removing chair must trigger real stand-up blend");
        assert_eq!(g.people[guest].seated, 0.);
        assert!(g.nav.clear(g.people[guest].pos));
    }
}
