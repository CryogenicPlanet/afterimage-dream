//! Party life in the grand ballroom: seated dinner guests at the round tables,
//! turn-taking conversations in pairs and rings with shared laughter, couples
//! with a hand on a partner's back, a waiter circulating with a champagne tray,
//! and small groups that dissolve and re-form deterministically from the seed.
use crate::{
    crowd::same_cut,
    data::{Gesture, Mood, NAMES, bearing, heading, xz},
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
const PULL_MIN: f32 = 0.138;
const PULL_SPAN: f32 = 0.030;

/// Waypoints for the waiter's ballroom circuit (open aisles, tables & mingling zones).
const WAITER_STOPS: [(Vec2, Vec2); 8] = [
    // (stand spot, face toward)
    (vec2(2.65, 2.15), vec2(4.2, 3.2)),       // East open aisle (visible in 01-arrival)
    (vec2(4.15, 4.35), vec2(6.55, 5.6)),      // Table 3 (front-right)
    (vec2(1.15, 4.45), vec2(-2.2, 4.6)),      // Cross south aisle between tables 1 & 3
    (vec2(-4.10, 4.35), vec2(-6.55, 5.6)),    // Table 1 (front-left)
    (vec2(-2.55, 0.85), vec2(-4.8, 0.2)),     // West open aisle (visible in 16-crowd)
    (vec2(-4.15, -3.55), vec2(-6.55, -4.85)), // Table 0 (near piano)
    (vec2(4.10, -3.55), vec2(6.55, -4.85)),   // Table 2 (back-right)
    (vec2(-8.6, 0.0), vec2(-10.5, 0.0)),      // Kitchen pass refresh
];

/// Chair indices (0..8 around each table) preferred for initial seating.
/// Leaves `chair.1`/`chair.2` (Table 0, i=0,1), `chair.19` (Table 2, i=2),
/// the shielding north chair (Table 2, i=4, near the wall breach at (6.4,-7.84)),
/// and the `05-table-macro` camera corner (Table 2, i=7) open.
/// The two far tables come first: the entrance looks at them, and has the near
/// two behind its shoulders.
pub(crate) const INITIAL_SEATS: [(usize, usize); 15] = [
    // Table 0 (-6.55, -4.85): visible in 01-arrival, 16-crowd, 19-piano.
    (0, 3),
    (0, 4),
    (0, 5),
    (0, 7),
    // Table 2 (6.55, -4.85): visible in 01-arrival and 04-table
    // (keep i=1,2,4,7 open for chairs_test, breach passage, and 05-table-macro).
    (2, 0),
    (2, 3),
    (2, 5),
    (2, 6),
    // Table 1 (-6.55, 5.6) and table 3 (6.55, 5.6): beside the entrance.
    (1, 1),
    (1, 3),
    (3, 1),
    (3, 3),
    (1, 5),
    (3, 5),
    (3, 7),
];

/// How many guests are at dinner on arrival. The other chairs stand pulled out
/// for whoever sits down next, and leave the floor enough people to look full.
const DINERS: usize = 10;

/// Conversations on the open floor on arrival, laid out for the first look down
/// the runner from (0, 7.5): between the diners, the groom and the bride rather
/// than behind them. Centre, the way its couple faces, and how many stand there.
/// The last is a spare, for a seed whose scenery takes the place of another.
const OPENING_GROUPS: [(Vec2, f32, usize); 7] = [
    (vec2(-4.5, 1.3), 1.4, 3),    // Left of the runner, in front of the far table
    (vec2(2.95, -2.7), 0.5, 4),   // Right of the runner, beyond the bride
    (vec2(-3.6, -0.4), -0.35, 3), // Left of the runner, behind the groom
    (vec2(4.6, 1.75), -0.8, 2),   // Right foreground
    (vec2(-2.5, -2.5), 3.9, 2),   // With the best man
    (vec2(2.4, -7.3), 0.3, 2),    // In the garden doorway
    (vec2(7.0, -1.3), -0.6, 2),   // By the photographs
];

/// Where a group of two to four stands around its centre. The first two are
/// shoulder to shoulder facing `yaw`, the others stand opposite.
fn circle(size: usize, yaw: f32) -> Vec<Vec2> {
    let ahead = heading(yaw);
    let side = ahead.perp();
    let spots = [(-0.29, -0.62), (0.29, -0.55), (0.1, 0.62), (-0.72, 0.36)];
    let open = [(-0.4, -0.3), (0.4, -0.3)];
    let spots = if size == 2 { &open[..] } else { &spots[..size] };
    spots.iter().map(|&(x, z)| side * x + ahead * z).collect()
}

/// Deterministic initial radial pull and slight twist for the party chairs,
/// applied inside `Hotel::new_with` so staged, cached, and undone hotels match.
pub(crate) fn initial_chair_pull(seed: u32, table: usize, seat_i: usize) -> Option<(f32, f32)> {
    if !INITIAL_SEATS.contains(&(table, seat_i)) || reserved_chair(table, seat_i) {
        return None;
    }
    let h = hash(seed as usize + table * 71 + seat_i * 19);
    let pull = PULL_MIN + PULL_SPAN * h;
    let yaw_delta = (hash(seed as usize + table * 37 + seat_i * 29) - 0.5) * 0.28;
    Some((pull, yaw_delta))
}

/// Chairs never pulled or pre-assigned so test fixtures and macro camera stay clear.
fn reserved_chair(table: usize, seat_i: usize) -> bool {
    (table == 0 && (seat_i == 0 || seat_i == 1))
        || (table == 2 && (seat_i == 2 || seat_i == 4 || seat_i == 7))
}

#[derive(Clone, Debug)]
pub(crate) struct ChairSlot {
    pub(crate) fixture_id: String,
    pub(crate) table: usize,
    pub(crate) seat_i: usize,
    pub(crate) base_pos: Vec2,
    pub(crate) base_yaw: f32,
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
    /// True once the rising blend has latched its starting point and clear landing.
    pub(crate) rise_started: bool,
    /// Stagger delay so an entire room doesn't stand on the exact same tick.
    pub(crate) rise_at: f32,
    /// Exact start position of the current sit-down or stand-up blend (prevents pops).
    pub(crate) origin: Vec2,
    /// Chosen clear standing spot for the active stand-up blend.
    pub(crate) stand_target: Vec2,
    /// `seated` value when the stand-up blend began (handles mid-sit interruptions smoothly).
    pub(crate) rise_start: f32,
    /// Remembered chair world position to detect external teleports (e.g., tests).
    pub(crate) last_pos: Vec2,
    /// Anchor position and deadline to cancel a blocked walking-to-seat stroll.
    pub(crate) walk_anchor: Vec2,
    pub(crate) walk_check_at: f32,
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
    pub(crate) waiter_last_pos: Vec2,
    pub(crate) cues: [SocialCue; CAST],
    displaced_until: [f32; CAST],
    last_group_tick: u32,
}

impl Default for Party {
    fn default() -> Self {
        Self {
            enabled: false,
            chairs: Vec::new(),
            claims: [None; CAST],
            waiter: None,
            waiter_last_pos: Vec2::ZERO,
            cues: [SocialCue::default(); CAST],
            displaced_until: [-1.; CAST],
            last_group_tick: 0,
        }
    }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn stand_spot_candidates(chair_pos: Vec2, table_center: Vec2, side_pref: f32) -> [Vec2; 11] {
    let out = (chair_pos - table_center).normalize_or(Vec2::Y);
    let side = out.perp() * side_pref;
    // Try slightly behind and to the side of the pulled chair first so getting
    // up steps naturally out into the aisle without crossing another chair.
    [
        chair_pos + out * 0.68 + side * 0.36,
        chair_pos + out * 0.68 - side * 0.36,
        chair_pos + out * 0.78,
        chair_pos + out * 0.64 + side * 0.56,
        chair_pos + out * 0.64 - side * 0.56,
        chair_pos + out * 0.88 + side * 0.32,
        chair_pos + out * 0.88 - side * 0.32,
        chair_pos + out * 0.96,
        chair_pos + out * 1.10 + side * 0.40,
        chair_pos + out * 1.10 - side * 0.40,
        chair_pos + out * 1.18,
    ]
}

fn find_stand_spot(nav: &Routes, chair_pos: Vec2, table_center: Vec2, side_pref: f32) -> Option<Vec2> {
    stand_spot_candidates(chair_pos, table_center, side_pref)
        .into_iter()
        .find(|&q| nav.clear(q) && nav.approach(q, Vec2::ZERO).is_some())
}

fn in_mezzanine_stair_zone(p: Vec2) -> bool {
    p.x < -3.1 && p.y < -2.4
}

/// Find a nearby unobstructed floor point in `nav` where a seated or displaced
/// guest can step clear of an Architect edit without landing on the player,
/// inside a portal doorway, or in the red mezzanine staircase mouth.
fn find_edit_escape_spot(
    nav: &Routes,
    h: &Hotel,
    from: Vec2,
    player: Vec2,
    mezzanine: bool,
) -> Option<Vec2> {
    let portal_clear = |q: Vec2| {
        h.portals
            .iter()
            .flat_map(crate::portal::Pair::doors)
            .all(|door| !door.blocks(q, 0.))
    };
    let ok = |q: Vec2| {
        nav.clear_static(q)
            && nav.player(q, 0.)
            && q.distance(player) > 0.72
            && portal_clear(q)
            && (!mezzanine || !in_mezzanine_stair_zone(q))
            && nav.approach(q, Vec2::ZERO).is_some()
    };
    for ring in 1..=14 {
        let r = ring as f32 * 0.34;
        let steps = 12 + ring * 2;
        for k in 0..steps {
            let a = k as f32 * TAU / steps as f32;
            let q = from + heading(a) * r;
            if ok(q) {
                return Some(q);
            }
        }
    }
    None
}

/// Solid range of the seated guest's own round table when `pos` sits strictly
/// outside the table's actual circular rim (avoiding false hits against the
/// corners of the table's square AABB for diagonal banquet chairs).
fn own_table_clearance(h: &Hotel, table: usize, pos: Vec2) -> Option<std::ops::Range<usize>> {
    let f = h.fixtures.get(&format!("table.{}", table + 1))?;
    if f.hidden() || f.solids.is_empty() {
        return None;
    }
    let scale = f.patch.scale.unwrap_or(1.).max(0.1);
    let clear_r = 1.20 * scale + 0.16;
    (pos.distance(vec2(f.pos.x, f.pos.z)) > clear_r).then(|| f.solids.clone())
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

    /// Clear floor origin used when planning navigation routes for a guest who
    /// is currently seated inside their banquet chair solid.
    pub(crate) fn route_origin(&self, id: usize) -> Option<Vec2> {
        let claim = self.claims[id].filter(|c| c.seated)?;
        Some(self.chairs.get(claim.slot)?.stand_pos)
    }

    /// True if a seated guest's position overlaps only their own banquet chair
    /// solid and never a wall, table, portal, or another solid.
    pub(crate) fn seated_clear_in(
        &self,
        id: usize,
        h: &Hotel,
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
        if own.is_empty() {
            return false;
        }
        if h.portals
            .iter()
            .flat_map(crate::portal::Pair::doors)
            .any(|door| door.blocks(pos, 0.))
        {
            return false;
        }
        let table_ok = own_table_clearance(h, slot.table, pos);
        !nav.solids.iter().enumerate().any(|(j, s)| {
            !own.contains(&j)
                && !table_ok.as_ref().is_some_and(|r| r.contains(&j))
                && s.hits(pos, 0., 0.22)
        })
    }

    /// True if guest `id` either remains cleanly seated in `h`/`nav` or is
    /// seated on, rising from, walking to, or recently displaced from a chair,
    /// or still stands in the circle the evening opened with, and can step clear
    /// for an Architect edit without blocking it.
    /// Others who are standing, dancing, or elevated (`floor >= 0.5`) never yield.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn guest_clear_or_yield(
        &self,
        id: usize,
        h: &Hotel,
        nav: &Routes,
        pos: Vec2,
        floor: f32,
        player: Vec2,
        now: f32,
        mezzanine: bool,
        circle: bool,
    ) -> bool {
        if floor >= 0.5 {
            return false;
        }
        if self.seated_clear_in(id, h, nav, pos) {
            return true;
        }
        let on_or_for_chair = self.claims[id]
            .is_some_and(|c| !c.seated || pos.distance(c.last_pos) <= 0.15);
        let displaced = now < self.displaced_until[id];
        if on_or_for_chair || displaced || circle {
            return find_edit_escape_spot(nav, h, pos, player, mezzanine).is_some();
        }
        false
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
            let pulled = initial_chair_pull(seed, table, seat_i).is_some()
                && c.pos.distance(c.base_pos) > 0.05;
            let seat_pos = if pulled { c.pos } else { c.base_pos };
            let seat_yaw = if pulled { c.yaw } else { c.base_yaw };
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
                pulled,
                seat_pos,
                seat_yaw,
                stand_pos,
            });
        }
        if slots.is_empty() {
            return;
        }

        // Choose which unnamed guests sit at the first of the pulled chairs,
        // avoiding duplicate silhouettes at the same table, the waiter, and guest 8.
        // Keep guests already standing in the south entrance foreground standing
        // first so entrance conversations and vigilance witnesses stay intact.
        let mut pool: Vec<usize> = (NAMES.len() + 1..CAST)
            .filter(|&id| id != WAITER_ID && self.alive(id))
            .collect();
        let south_entrance = |id: usize| {
            let p = self.people[id].pos;
            p.y > 4.6 && p.x.abs() < 4.5
        };
        // Deterministic shuffle by seed, preferring non-entrance guests for tables.
        pool.sort_by(|&a, &b| {
            south_entrance(a).cmp(&south_entrance(b)).then_with(|| {
                hash(seed as usize + a * 131 + 17)
                    .total_cmp(&hash(seed as usize + b * 131 + 17))
            })
        });

        let mut table_occupants: [Vec<usize>; 4] = Default::default();
        let mut claims: [Option<SeatClaim>; CAST] = [None; CAST];

        for &(table, seat_i) in &INITIAL_SEATS {
            if claims.iter().flatten().count() == DINERS {
                break;
            }
            let Some(slot_idx) = slots
                .iter()
                .position(|s| s.table == table && s.seat_i == seat_i && s.pulled)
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

            let slot = &slots[slot_idx];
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
                rise_started: false,
                rise_at: 0.,
                origin: slot.stand_pos,
                stand_target: slot.stand_pos,
                rise_start: 1.,
                last_pos: seat_pos,
                walk_anchor: seat_pos,
                walk_check_at: 0.,
            });
            table_occupants[table].push(guest_id);
        }

        // Start stationary standing guests already settled into relaxed weight-on-one-leg
        // stances rather than warming up from symmetric neutral at arrival.
        for p in &mut self.people {
            if p.seated == 0. && p.route.is_empty() && !p.fallen {
                p.ease = 1.;
            }
        }

        // Launch the tuxedo waiter mid-route along the open east ballroom aisle
        // carrying a gleaming silver champagne tray visible right from arrival.
        let mut waiter = None;
        let mut waiter_last_pos = Vec2::ZERO;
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
            waiter_last_pos = start_spot;
            waiter = Some(Waiter {
                id: WAITER_ID,
                stop: 0,
                pause_until: 0.,
                active: true,
            });
        }

        self.arrange_opening(pool);

        self.party = Party {
            enabled: true,
            chairs: slots,
            claims,
            waiter,
            waiter_last_pos,
            cues: [SocialCue::default(); CAST],
            displaced_until: [-1.; CAST],
            last_group_tick: u32::MAX,
        };
        // Populate initial conversation turns immediately so frame 0 has live gaze/speech.
        self.update_party_social();
    }

    /// Fill the floor in front of the entrance with conversations, and send one
    /// guest across the runner to join the best man's.
    fn arrange_opening(&mut self, mut pool: Vec<usize>) {
        let seed = self.dream.seed as usize;
        // Two guests stay by the door: the player walks in past somebody.
        let door = vec2(3.1, 5.3);
        pool.sort_by(|&a, &b| {
            let away = |id: usize| self.people[id].pos.distance_squared(door);
            away(a).total_cmp(&away(b))
        });
        pool.drain(..pool.len().min(2));

        let crossing = pool.pop();
        for (k, &(around, facing, size)) in OPENING_GROUPS.iter().enumerate() {
            let size = size.min(pool.len());
            if size < 2 {
                break;
            }
            let ring = circle(size, facing + 0.5 * (hash(seed + k * 61) - 0.5));
            // Scenery differs from seed to seed. Shift the whole circle until
            // everybody in it has floor to stand on.
            let Some(center) = (0..60)
                .map(|n| around + heading(n as f32 * 2.4) * 0.18 * (n as f32).sqrt())
                .find(|&c| {
                    ring.iter().all(|&o| {
                        let q = c + o;
                        q.x.abs() > 1.95
                            && self.nav.clear(q)
                            && self.nav.straight(c, q)
                            && self.nav.approach(q, Vec2::ZERO).is_some()
                            && self.people.iter().enumerate().all(|(j, p)| {
                                pool.contains(&j)
                                    || Some(j) == crossing
                                    || !self.alive(j)
                                    || p.pos.distance(q) > 0.85
                            })
                    })
                })
            else {
                continue;
            };
            let mut members: Vec<usize> = Vec::with_capacity(size);
            for &offset in &ring {
                let at = center + offset;
                let suits = |id: usize| {
                    let twins = self
                        .people
                        .iter()
                        .enumerate()
                        .filter(|&(j, p)| {
                            !pool.contains(&j) && same_cut(id, j) && p.pos.distance(at) < 4.
                        })
                        .count();
                    let glass =
                        !members.iter().any(|&j| self.holds_flute(j)) && self.holds_flute(id);
                    let couple = members.len() == 1 && id % 2 != members[0] % 2;
                    hash(seed + id * 131 + k * 17)
                        + f32::from(u8::from(glass)) * 1.5
                        + f32::from(u8::from(couple)) * 3.
                        - twins as f32 * 4.
                };
                let pick = (0..pool.len())
                    .max_by(|&a, &b| suits(pool[a]).total_cmp(&suits(pool[b])))
                    .expect("a circle is never larger than the pool");
                let id = pool.remove(pick);
                members.push(id);
                let p = &mut self.people[id];
                p.pos = at;
                p.yaw = bearing(center - at);
                p.intent.gather_round(center);
                // Most of the room stays put while the player takes it in, and
                // somebody is always on the way to somewhere else.
                p.next = if members.len() == 3 {
                    5. + 4. * k as f32
                } else {
                    21. + 18. * hash(seed + id * 53)
                };
            }
        }
        // Anyone left over keeps their place unless a circle has taken it.
        for id in pool {
            if let Some(q) = self.landing(id, self.people[id].pos, 1.6) {
                self.people[id].pos = q;
            }
        }
        if let Some(id) = crossing
            && let Some(from) = self.landing(id, vec2(3.2, -5.2), 1.2)
            && let Some(to) = self.landing(id, vec2(-2.6, -3.9), 0.9)
            && let Some(route) = self.nav.route(from, to)
        {
            let p = &mut self.people[id];
            p.pos = from;
            p.yaw = bearing(to - from);
            p.route = route;
            p.ease = 0.;
            p.activity = "Joining a conversation".into();
            p.next = 24.;
            p.intent.watch_social(vec2(-2.5, -2.5));
        }
    }

    fn holds_flute(&self, id: usize) -> bool {
        crate::wardrobe::seat_carries_flute(id, &self.people[id].motion)
    }

    /// Find an unoccupied clear floor spot for a guest stepping clear of an
    /// Architect edit, keeping clear of the player, other guests, portals, and
    /// the red mezzanine staircase corridor.
    fn find_party_escape_spot(&self, id: usize, from: Vec2, mezzanine: bool) -> Vec2 {
        let portal_clear = |q: Vec2| {
            self.hotel
                .portals
                .iter()
                .flat_map(crate::portal::Pair::doors)
                .all(|door| !door.blocks(q, 0.))
        };
        let open = |q: Vec2, gap: f32| {
            self.nav.clear_static(q)
                && self.nav.player(q, 0.)
                && q.distance(self.camera.p) > 0.72
                && portal_clear(q)
                && (!mezzanine || !in_mezzanine_stair_zone(q))
                && self.people.iter().enumerate().all(|(j, other)| {
                    j == id || !self.alive(j) || other.pos.distance(q) > gap
                })
                && self.nav.approach(q, Vec2::ZERO).is_some()
        };
        for gap in [0.68, 0.45, 0.0] {
            for ring in 1..=14 {
                let r = ring as f32 * 0.34;
                let steps = 12 + ring * 2;
                for k in 0..steps {
                    let a = (k as f32 + (id % 5) as f32 * 0.2) * TAU / steps as f32;
                    let q = from + heading(a) * r;
                    if open(q, gap) {
                        return q;
                    }
                }
            }
        }
        find_edit_escape_spot(&self.nav, &self.hotel, from, self.camera.p, mezzanine)
            .unwrap_or_else(|| self.nav.nearest(from))
    }

    /// Reconcile seated and recently displaced guests immediately after an
    /// Architect edit commits: anyone whose chair or table was altered, moved,
    /// scaled, hidden, exploded, replaced by the mezzanine, or covered by a new
    /// solid stands up or steps cleanly out of the way at once.
    pub(crate) fn reconcile_party_after_edit(&mut self, old: &Mood) {
        if !self.party.enabled || self.set.room().is_some() {
            return;
        }
        let now = self.time();
        let mezzanine = self.mood.environment.mezzanine;
        let mezzanine_opened = mezzanine && !old.environment.mezzanine;
        let chairs_now = self.hotel.banquet_chairs(&self.mood.props);

        for i in 0..CAST {
            if self.people[i].frozen() || self.people[i].floor >= 0.5 {
                continue;
            }
            if !self.alive(i) {
                if let Some(claim) = self.party.claims[i]
                    && claim.seated
                {
                    self.party.claims[i] = None;
                    self.party.displaced_until[i] = f32::INFINITY;
                }
                if now < self.party.displaced_until[i] {
                    let pos = self.people[i].pos;
                    if !self.nav.clear_static(pos) || !self.nav.player(pos, 0.) {
                        let q = self.find_party_escape_spot(i, pos, mezzanine);
                        self.people[i].pos = q;
                    }
                }
                continue;
            }
            if let Some(mut claim) = self.party.claims[i] {
                if claim.seated && self.people[i].pos.distance(claim.last_pos) > 0.15 {
                    // External teleport (e.g. a test moving a guest): drop the
                    // stale chair claim without relocating them.
                    self.party.claims[i] = None;
                    if self.people[i].gesture == Gesture::Sit {
                        self.people[i].seated = 0.;
                        self.people[i].gesture = Gesture::Idle;
                    }
                    continue;
                }
                if claim.seated {
                    let slot = &self.party.chairs[claim.slot];
                    let slot_table = slot.table;
                    let slot_fixture_id = slot.fixture_id.clone();
                    let slot_seat_pos = slot.seat_pos;
                    let slot_seat_yaw = slot.seat_yaw;
                    let table_key = format!("table.{}", slot_table + 1);
                    let old_fix = old.fixes.get(&table_key);
                    let new_fix = self.mood.fixes.get(&table_key);
                    let table_changed = match (old_fix, new_fix) {
                        (None, None) => false,
                        (a, b) => {
                            let physical = |f: Option<&crate::scenery_edit::Alteration>| {
                                f.map(|x| {
                                    (
                                        x.hidden,
                                        x.x.map(f32::to_bits),
                                        x.z.map(f32::to_bits),
                                        x.scale.map(f32::to_bits),
                                        x.spill.is_some(),
                                    )
                                })
                            };
                            physical(a) != physical(b)
                        }
                    };
                    let chair_ok = chairs_now.iter().find(|c| c.id == slot_fixture_id).is_some_and(
                        |c| {
                            let dy = (c.yaw - slot_seat_yaw).sin().atan2((c.yaw - slot_seat_yaw).cos());
                            !c.disturbed && c.pos.distance(slot_seat_pos) <= 0.14 && dy.abs() <= 0.35
                        },
                    );
                    let pos = self.people[i].pos;
                    let own = self.hotel.chair_solids(&slot_fixture_id);
                    let table_ok = own_table_clearance(&self.hotel, slot_table, pos);
                    let hit_by_solid = self.nav.solids.iter().enumerate().any(|(j, s)| {
                        !own.contains(&j)
                            && !table_ok.as_ref().is_some_and(|r| r.contains(&j))
                            && s.hits(pos, 0., 0.22)
                    });
                    let portal_hit = self
                        .hotel
                        .portals
                        .iter()
                        .flat_map(crate::portal::Pair::doors)
                        .any(|d| d.blocks(pos, 0.));
                    let stair_hit = mezzanine && slot_table == 0;
                    if hit_by_solid || portal_hit || stair_hit {
                        // Physically obstructed by new geometry (e.g. scaled table,
                        // wall, prop, or mezzanine stair): step onto clear floor at once.
                        let q = self.find_party_escape_spot(i, pos, mezzanine);
                        let a = &mut self.people[i];
                        a.pos = q;
                        a.seated = 0.;
                        a.gesture = Gesture::Idle;
                        a.route.clear();
                        a.activity = "Stepping clear".into();
                        a.next = now + 1.5;
                        self.party.claims[i] = None;
                        self.party.displaced_until[i] = now + 35.;
                    } else if (!chair_ok || table_changed) && !claim.rising {
                        // Open floor around them while their chair or table vanished,
                        // moved away, or spilled: rise smoothly via a real blend.
                        claim.rising = true;
                        claim.rise_at = now;
                        self.party.claims[i] = Some(claim);
                        self.party.displaced_until[i] = now + 35.;
                    }
                    continue;
                }
                // Walking to a chair: if an edit puts new geometry on them, step clear.
                let pos = self.people[i].pos;
                let stair_blocked = mezzanine_opened && in_mezzanine_stair_zone(pos);
                if !self.nav.clear_static(pos) || !self.nav.player(pos, 0.) || stair_blocked {
                    let q = self.find_party_escape_spot(i, pos, mezzanine);
                    let a = &mut self.people[i];
                    a.pos = q;
                    a.route.clear();
                    self.party.claims[i] = None;
                    self.party.displaced_until[i] = now + 35.;
                }
                continue;
            }

            // Only guests in an opening circle, or previously displaced, yield if
            // an edit or undo puts furniture/geometry onto their current spot.
            let pos = self.people[i].pos;
            if now < self.party.displaced_until[i] || self.people[i].intent.circle(pos).is_some() {
                let stair_blocked = mezzanine_opened && in_mezzanine_stair_zone(pos);
                if !self.nav.clear_static(pos) || !self.nav.player(pos, 0.) || stair_blocked {
                    let q = self.find_party_escape_spot(i, pos, mezzanine);
                    let a = &mut self.people[i];
                    a.pos = q;
                    a.route.clear();
                    self.party.displaced_until[i] = now + 35.;
                }
            }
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
            let slot_pulled = slot.pulled;
            let slot_seat_pos = slot.seat_pos;
            let slot_seat_yaw = slot.seat_yaw;
            let slot_base_pos = slot.base_pos;
            let slot_base_yaw = slot.base_yaw;
            let slot_stand_pos = slot.stand_pos;
            let p = &self.people[i];

            // If someone died or was externally teleported (e.g. a test harness),
            // drop the claim immediately so nothing pulls them back.
            if !self.alive(i) || (claim.seated && p.pos.distance(claim.last_pos) > 0.15) {
                if !self.alive(i) && claim.seated {
                    self.party.displaced_until[i] = f32::INFINITY;
                }
                self.party.claims[i] = None;
                if self.alive(i) && p.gesture == Gesture::Sit {
                    self.people[i].seated = 0.;
                    self.people[i].gesture = Gesture::Idle;
                }
                continue;
            }
            if !claim.seated {
                if !p.route.is_empty() && now >= claim.walk_check_at {
                    if p.pos.distance(claim.walk_anchor) < 0.18 {
                        self.party.claims[i] = None;
                        self.people[i].route.clear();
                        self.people[i].next = now + 1.5;
                        continue;
                    }
                    claim.walk_anchor = p.pos;
                    claim.walk_check_at = now + 0.55;
                }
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
            let chair_taken = self.party.slot_taken(claim.slot, Some(i))
                || self.camera.p.distance(slot_seat_pos) < 0.48
                || self.people.iter().enumerate().any(|(j, other)| {
                    j != i
                        && self.alive(j)
                        && other.pos.distance(slot_seat_pos) < 0.48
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
                    if claim.seated && (startled || chair_gone_or_moved) {
                        self.party.displaced_until[i] = now + 35.;
                    }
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

            // If walking to sit down and the route finished, either start the
            // sit blend (if we reached the chair) or drop the claim cleanly.
            if !claim.seated && p.route.is_empty() {
                if p.pos.distance(slot_stand_pos) >= 0.45
                    || !slot_pulled
                    || chair_gone_or_moved
                    || chair_taken
                {
                    self.party.claims[i] = None;
                } else {
                    let start_pos = p.pos;
                    claim.seated = true;
                    claim.rise_started = false;
                    claim.origin = start_pos;
                    claim.stand_target = self.party.chairs[claim.slot].stand_pos;
                    claim.rise_start = 1.;
                    claim.last_pos = start_pos;
                    self.party.claims[i] = Some(claim);
                    self.people[i].activity = Gesture::Sit.activity().into();
                    self.people[i].next = now
                        + 26.
                        + 32. * hash(self.dream.seed as usize + i * 71 + self.step_no as usize);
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
        // If an external harness repositioned the waiter, release his service role cleanly.
        if w.active && p.pos.distance(self.party.waiter_last_pos) > 0.35 {
            self.people[i].tray = false;
            self.party.waiter = None;
            return;
        }
        self.party.waiter_last_pos = p.pos;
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
            || self.set.working(i)
            || self.unrest.looks(i, now)
            || self.unrest.intercepted(i);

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

        // Keep waiter out of the center runner while the couple dances — route
        // directly to a perimeter stop rather than pausing in the middle of the floor.
        let on_runner = duet_active
            && (WAITER_STOPS[w.stop].0.x.abs() < 2.6 || self.people[i].pos.x.abs() < 2.6);
        if on_runner {
            for _ in 0..WAITER_STOPS.len() {
                if WAITER_STOPS[w.stop].0.x.abs() >= 2.6 {
                    break;
                }
                w.stop = (w.stop + 1) % WAITER_STOPS.len();
            }
            if self.people[i].pos.x.abs() < 2.6 || self.people[i].route.first().is_some_and(|p| p.x.abs() < 2.6) {
                self.people[i].route.clear();
                w.pause_until = now;
            }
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
        if self.fleet.active() {
            let at = self.people[i].pos;
            let near_fleet = self.fleet.blocked(at, 0.)
                || [
                    vec2(0.45, 0.),
                    vec2(-0.45, 0.),
                    vec2(0., 0.45),
                    vec2(0., -0.45),
                ]
                .into_iter()
                .any(|o| self.fleet.blocked(at + o, 0.));
            if near_fleet {
                self.party.claims[i] = None;
                self.people[i].seated = 0.;
                self.people[i].gesture = Gesture::Idle;
                return false;
            }
        }
        let slot_stand_pos = self.party.chairs[claim.slot].stand_pos;
        let slot_seat_pos = self.party.chairs[claim.slot].seat_pos;
        let slot_seat_yaw = self.party.chairs[claim.slot].seat_yaw;
        let slot_table = self.party.chairs[claim.slot].table;
        let slot_seat_i = self.party.chairs[claim.slot].seat_i;
        let urgent = self.mood.fire
            || self.hunted()
            || self.people[i].notice.startled(now).is_some()
            || self.people[i].reaction.is_some()
            || self.people[i].burning()
            || self.people[i].hunter.is_some();

        if claim.rising && now >= claim.rise_at {
            if !claim.rise_started {
                let side_pref = if (slot_table + slot_seat_i) % 2 == 0 {
                    1.
                } else {
                    -1.
                };
                let unoccupied = |q: Vec2| {
                    self.nav.clear(q)
                        && !self.fleet.blocked(q, 0.)
                        && !self.fleet.blocked(slot_seat_pos.lerp(q, 0.5), 0.)
                        && q.distance(self.camera.p) > 0.55
                        && self.people.iter().enumerate().all(|(j, other)| {
                            j == i || !self.alive(j) || other.pos.distance(q) > 0.58
                        })
                };
                let landing = stand_spot_candidates(slot_seat_pos, TABLES[slot_table], side_pref)
                    .into_iter()
                    .find(|&q| unoccupied(q) && self.nav.approach(q, Vec2::ZERO).is_some())
                    .or_else(|| {
                        (self.nav.clear(slot_stand_pos) && !self.fleet.blocked(slot_stand_pos, 0.))
                            .then_some(slot_stand_pos)
                    })
                    .unwrap_or_else(|| self.nav.nearest(slot_seat_pos));
                claim.rise_started = true;
                claim.origin = self.people[i].pos;
                claim.stand_target = landing;
                claim.rise_start = self.people[i].seated.max(0.05);
            }
            let landing = claim.stand_target;
            let rate = if urgent { 2.15 } else { 1.18 };
            let next_seated = (self.people[i].seated - DT * rate).max(0.);
            let move_hi = if claim.rise_start >= 0.85 {
                0.65
            } else {
                claim.rise_start
            };
            let move_t = smooth(0., move_hi, next_seated);
            let next_pos = landing.lerp(claim.origin, move_t);
            if self.fleet.active() && self.fleet.blocked(next_pos, 0.) {
                return true;
            }
            let a = &mut self.people[i];
            let before = a.pos;
            // Stand up by one continuous blend: if fully seated, hips rise
            // over the seat first (`1.0 -> 0.65`), then step out onto `landing`.
            // If interrupted mid-sit, blend smoothly from `claim.origin` with zero pop.
            a.seated = next_seated;
            let dist = before.distance(next_pos);
            a.pos = next_pos;
            a.travel += dist;
            let step_gait = if dist > 0.0005 && a.seated < move_hi {
                0.72
            } else {
                0.
            };
            a.gait += (step_gait - a.gait) * (DT * 12.);
            a.social += (0. - a.social) * (DT * 4.);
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
                if a.route.is_empty() {
                    a.activity = "Mingling".into();
                }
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
        if self.people[i].seated < 1. {
            let next_seated = (self.people[i].seated + DT * 1.08).min(1.);
            let move_t = smooth(0., 0.62, next_seated);
            let next_pos = claim.origin.lerp(slot_seat_pos, move_t);
            if self.fleet.active() && self.fleet.blocked(next_pos, 0.) {
                self.party.claims[i] = None;
                self.people[i].seated = 0.;
                self.people[i].gesture = Gesture::Idle;
                return false;
            }
            let a = &mut self.people[i];
            let before = a.pos;
            a.seated = next_seated;
            let dist = before.distance(next_pos);
            a.pos = next_pos;
            a.travel += dist;
            let step_gait = if dist > 0.0005 && a.seated < 0.60 { 0.68 } else { 0. };
            a.gait += (step_gait - a.gait) * (DT * 12.);
            a.turn(slot_seat_yaw, 5.);
        } else {
            let a = &mut self.people[i];
            a.pos = slot_seat_pos;
            a.yaw = slot_seat_yaw;
            a.gait += (0. - a.gait) * (DT * 10.);
            a.accelerate(0.);
        }
        let a = &mut self.people[i];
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
        a.social += (f32::from(u8::from(speaks)) - a.social) * (DT * 4.);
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
                let slot_pulled = self.party.chairs[slot_idx].pulled;
                let slot_table = self.party.chairs[slot_idx].table;
                let slot_seat_i = self.party.chairs[slot_idx].seat_i;
                let slot_stand_pos = self.party.chairs[slot_idx].stand_pos;
                let slot_fixture_id = self.party.chairs[slot_idx].fixture_id.clone();
                if !slot_pulled
                    || reserved_chair(slot_table, slot_seat_i)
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
                    || self.fleet.blocked(slot_stand_pos, 0.)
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
                        rise_started: false,
                        rise_at: 0.,
                        origin: slot_stand_pos,
                        stand_target: slot_stand_pos,
                        rise_start: 1.,
                        last_pos: self.people[id].pos,
                        walk_anchor: self.people[id].pos,
                        walk_check_at: now + 0.75,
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

    /// The first look down the runner is the wedding's one establishing shot.
    #[test]
    fn the_entrance_looks_out_on_a_full_reception() {
        for seed in [1737324, 42, 7, 613998, 0, 1, 2, 3] {
            let mut g = Game::new(seed).unwrap();
            g.start();
            let eye = g.camera.p;
            for second in 0..=20 {
                // In the frame of an 88 degree lens looking straight down the room.
                let seen: Vec<usize> = (0..CAST)
                    .filter(|&i| {
                        let to = g.people[i].pos - eye;
                        g.alive(i) && to.y < -1. && to.y > -20. && to.x.abs() < -0.96 * to.y
                    })
                    .collect();
                assert!(seen.len() >= 24, "seed {seed}, {second} s: {} in view", seen.len());
                if second == 0 {
                    let diners = seen.iter().filter(|&&i| g.party.is_chair_seated(i)).count();
                    assert!(diners >= 5, "seed {seed}: {diners} diners in view");
                    for side in [-1., 1.] {
                        let standing = seen
                            .iter()
                            .map(|&i| &g.people[i])
                            .filter(|p| p.seated == 0. && p.pos.x * side > 1.9 && p.pos.y > -4.)
                            .count();
                        assert!(standing >= 6, "seed {seed}, side {side}: {standing} standing");
                    }
                    for i in NAMES.len()..CAST {
                        let p = g.people[i].pos;
                        assert!(p.x.abs() > 1.9, "seed {seed}: guest {i} is on the runner");
                        for (j, other) in g.people[..i].iter().enumerate() {
                            let gap = other.pos.distance(p);
                            assert!(gap > 0.55, "seed {seed}: {i} and {j} stand {gap:.2} m apart");
                        }
                    }
                }
                for _ in 0..60 {
                    g.tick();
                }
            }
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
        let slot = &g.party.chairs[g.party.claims[guest].unwrap().slot];
        let out = (seat_pos - TABLES[slot.table]).normalize_or(Vec2::Y);
        // Raycast targeting from the open side hits the seated guest right on
        // their chair at seated torso height without shooting through the backrest.
        let eye = xz(seat_pos + out.perp() * 1.6, 1.05);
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

    #[test]
    fn every_ceremony_in_all_missions_gathers_without_chair_sharing_or_pops() {
        // Check all three missions across the 4 reference seeds plus 10 more seeds:
        // every ceremony must gather in time with all required performers,
        // no two guests may share a chair or overlap while seated, and every
        // sit-down/stand-up transition must remain continuous without popping.
        let seeds = [
            1737324, 1737325, 1737326, 613998, 101, 102, 103, 204, 205, 206, 307, 308, 309, 410,
        ];
        for seed in seeds {
            let mut g = Game::new(seed).unwrap();
            g.start();
            let total_secs = if g.dream.index == 1 { 265 } else { 295 };
            let expected: Vec<String> = g.director.pending.iter().map(|c| c.id.clone()).collect();
            let mut went_live: Vec<String> = Vec::new();
            let mut prev_pos: [Vec2; CAST] = std::array::from_fn(|i| g.people[i].pos);
            let mut prev_seated: [f32; CAST] = std::array::from_fn(|i| g.people[i].seated);
            let mut prev_chair: [bool; CAST] =
                std::array::from_fn(|i| g.party.is_chair_seated(i));

            for _ in 0..(total_secs * 60) {
                g.tick();
                assert_eq!(g.r.outcome, 0, "seed {seed} ended unexpectedly");
                if let Some(r) = g.director.current.as_ref()
                    && r.phase == crate::events::Phase::Live
                    && !went_live.contains(&r.cue.id)
                {
                    // Every required performer must be at their mark when Live begins.
                    for (i, m) in r.marks.iter().enumerate() {
                        if let Some(m) = m.filter(|m| m.required) {
                            let d = g.people[i].pos.distance(m.point);
                            assert!(
                                d < 0.05 || m.action == Gesture::Duet,
                                "seed {seed} cue {} required {} ({}) at d={d:.3}",
                                r.cue.id,
                                i,
                                NAMES[i]
                            );
                        }
                    }
                    went_live.push(r.cue.id.clone());
                }
                // Check sit/stand continuity every tick while a chair transition is active.
                for i in 0..CAST {
                    let cur_chair = g.party.is_chair_seated(i);
                    let cur_pos = g.people[i].pos;
                    let cur_seated = g.people[i].seated;
                    if prev_chair[i] || cur_chair {
                        let jump = prev_pos[i].distance(cur_pos);
                        let seat_step = (cur_seated - prev_seated[i]).abs();
                        assert!(
                            jump < 0.08,
                            "seed {seed} guest {i} popped {jump:.3}m during chair sit/stand (seated {:.2}->{:.2})",
                            prev_seated[i],
                            cur_seated
                        );
                        assert!(
                            seat_step < 0.06,
                            "seed {seed} guest {i} snapped seated {:.2}->{:.2}",
                            prev_seated[i],
                            cur_seated
                        );
                    }
                    prev_pos[i] = cur_pos;
                    prev_seated[i] = cur_seated;
                    prev_chair[i] = cur_chair;
                }
                // Check chair uniqueness and seated non-overlap once per second.
                if g.step_no.is_multiple_of(60) {
                    let mut slots = Vec::new();
                    let mut seated_at = Vec::new();
                    for (i, claim) in g.party.claims.iter().enumerate() {
                        if let Some(c) = *claim {
                            assert!(
                                !slots.contains(&c.slot),
                                "seed {seed} t={:.1}s: two guests share chair slot {}",
                                g.time(),
                                c.slot
                            );
                            slots.push(c.slot);
                            if c.seated && !c.rising {
                                seated_at.push((i, g.people[i].pos));
                            }
                        }
                    }
                    for a in 0..seated_at.len() {
                        for b in (a + 1)..seated_at.len() {
                            let d = seated_at[a].1.distance(seated_at[b].1);
                            assert!(
                                d >= 0.45,
                                "seed {seed}: seated guests {} and {} overlap (d={d:.3}m)",
                                seated_at[a].0,
                                seated_at[b].0
                            );
                        }
                    }
                }
            }
            for cue in &expected {
                assert!(
                    went_live.contains(cue),
                    "seed {seed} (mission {}): ceremony {cue} failed to gather (live={went_live:?})",
                    g.dream.index
                );
            }
        }
    }

    #[test]
    fn waiter_hand_stays_below_serving_tray_surface() {
        let cast = crate::wardrobe::Wardrobe::load(
            &crate::data::Resources::locate().unwrap().wardrobe,
        )
        .unwrap();
        let motion = crate::wardrobe::Motion {
            pos: vec2(2.65, 2.15),
            yaw: 0.4,
            tray: true,
            ..Default::default()
        };
        let actor = &cast.actors()[crate::wardrobe::model_id(WAITER_ID)];
        for step in 0..60 {
            let t = step as f32 * 0.1;
            let pose = cast.sample(WAITER_ID, &motion, t, Default::default());
            let (kind, tray) = pose.held.expect("waiter must hold tray");
            assert_eq!(kind, crate::wardrobe::Held::Tray);
            let tray_y = tray.w_axis.y;
            for j in 8..=14 {
                let jy = pose.bones[j].transform_point3(actor.joints[j]).y;
                assert!(
                    jy < tray_y - 0.015,
                    "waiter left-hand joint {j} ({jy:.4}) pierced tray ({tray_y:.4})"
                );
            }
        }
    }

    #[test]
    fn table_and_chair_architect_edits_succeed_and_undo_cleanly() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        let initial_solids = g.hotel.solids.clone();
        // Moving, scaling, and hiding an occupied banquet table succeeds at once.
        g.rule("alter('table.3',{x:18,z:1.5,scale:1.25})", 0)
            .unwrap();
        for _ in 0..90 {
            g.tick();
        }
        // Undo restores the table cleanly even after guests moved around.
        g.quick_effect("undo").unwrap().unwrap();
        assert_eq!(g.hotel.solids.len(), initial_solids.len());
        // Placing a prop directly on top of a seated guest's chair succeeds and
        // steps that guest cleanly onto clear floor.
        let guest = (0..CAST)
            .find(|&i| g.party.is_chair_seated(i))
            .expect("seated guest");
        let chair_pos = g.people[guest].pos;
        g.rule(
            &format!("create('pillar',{:.2},{:.2})", chair_pos.x, chair_pos.y),
            0,
        )
        .unwrap();
        assert!(!g.party.is_chair_seated(guest));
        assert!(g.nav.clear_static(g.people[guest].pos));
        g.quick_effect("undo").unwrap().unwrap();
    }
}
