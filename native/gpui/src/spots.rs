//! Where the people of a base level talk, dine, serve and hide. A level lists
//! its own places, and whatever it leaves empty doesn't happen there.
use crate::{
    data::{KITCHEN, NAMES, SUITES},
    hotel::TABLES,
    wardrobe::CAST,
};
use glam::{Vec2, vec2};

#[derive(Clone, Copy, Default)]
pub(crate) struct Spots {
    /// Middles of the dinner tables, where they are built.
    pub(crate) tables: &'static [Vec2],
    /// Middles of the conversations, for three guests each.
    pub(crate) groups: &'static [Vec2],
    /// Chairs pulled out from the tables, as table and chair around it. The
    /// first ones are taken on arrival.
    pub(crate) seats: &'static [(usize, usize)],
    /// Chairs that nobody pulls out or sits on.
    pub(crate) reserved: &'static [(usize, usize)],
    /// Conversations on the open floor on arrival: centre, the way its couple
    /// faces, and how many stand there.
    pub(crate) opening: &'static [(Vec2, f32, usize)],
    /// Two guests of the opening stay near this door.
    pub(crate) door: Vec2,
    /// The way of the guest who is walking on arrival, and the middle of the
    /// conversation they are about to join.
    pub(crate) crossing: Option<[Vec2; 3]>,
    /// The waiter's circuit: where to stand, and what to face.
    pub(crate) service: &'static [(Vec2, Vec2)],
    /// Where the waiter is on arrival, on the way to the first stop.
    pub(crate) serving: Vec2,
    /// Corners to hide in from a threat.
    pub(crate) corners: &'static [Vec2],
    /// Ways out, for guests without a name.
    pub(crate) exits: &'static [Vec2],
}

pub(crate) const HOTEL: Spots = Spots {
    tables: &TABLES,
    groups: &[
        vec2(-3.2, 5.95),
        vec2(3.1, 5.3),
        vec2(-6.9, 0.3),
        vec2(6.4, -0.6),
        vec2(-2.75, -5.7),
        vec2(3.13, -4.8),
        vec2(-8.5, -2.15),
        vec2(8.45, 2.58),
        vec2(-3.72, -0.74),
        vec2(3.32, -0.57),
        vec2(3.21, 7.76),
    ],
    // The two far tables come first: the entrance looks at them, and has the
    // near two behind its shoulders.
    seats: &[
        // Table 0 (-6.55, -4.85): visible in 01-arrival, 16-crowd, 19-piano.
        (0, 3),
        (0, 4),
        (0, 5),
        (0, 7),
        // Table 2 (6.55, -4.85): visible in 01-arrival and 04-table.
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
    ],
    // `chair.1` and `chair.2`, `chair.19`, the north chair that shields the
    // breach at (6.4, -7.84), and the corner of the 05-table-macro camera.
    reserved: &[(0, 0), (0, 1), (2, 2), (2, 4), (2, 7)],
    // Laid out for the first look down the runner from (0, 7.5): between the
    // diners, the groom and the bride rather than behind them. The last is a
    // spare, for a seed whose scenery takes the place of another.
    opening: &[
        (vec2(-4.5, 1.3), 1.4, 3),  // Left of the runner, in front of the far table
        (vec2(2.95, -2.7), 0.5, 4), // Right of the runner, beyond the bride
        (vec2(-3.6, -0.4), -0.35, 3), // Left of the runner, behind the groom
        (vec2(4.6, 1.75), -0.8, 2), // Right foreground
        (vec2(-2.5, -2.5), 3.9, 2), // With the best man
        (vec2(2.4, -7.3), 0.3, 2),  // In the garden doorway
        (vec2(7.0, -1.3), -0.6, 2), // By the photographs
    ],
    door: vec2(3.1, 5.3),
    // Across the runner, to the best man's.
    crossing: Some([vec2(3.2, -5.2), vec2(-2.6, -3.9), vec2(-2.5, -2.5)]),
    service: &[
        (vec2(2.65, 2.15), vec2(4.2, 3.2)), // East open aisle (visible in 01-arrival)
        (vec2(4.15, 4.35), vec2(6.55, 5.6)), // Table 3 (front-right)
        (vec2(1.15, 4.45), vec2(-2.2, 4.6)), // Cross south aisle between tables 1 & 3
        (vec2(-4.10, 4.35), vec2(-6.55, 5.6)), // Table 1 (front-left)
        (vec2(-2.55, 0.85), vec2(-4.8, 0.2)), // West open aisle (visible in 16-crowd)
        (vec2(-4.15, -3.55), vec2(-6.55, -4.85)), // Table 0 (near piano)
        (vec2(4.10, -3.55), vec2(6.55, -4.85)), // Table 2 (back-right)
        (vec2(-8.6, 0.0), vec2(-10.5, 0.0)), // Kitchen pass refresh
    ],
    serving: vec2(3.45, -1.35),
    corners: &[
        vec2(-5.2, 6.2),
        vec2(5.2, 6.2),
        vec2(-8.9, 7.6),
        vec2(8.9, 7.6),
        vec2(-8.9, -6.8),
        vec2(8.9, -6.8),
        vec2(-9.1, 2.5),
        vec2(9.1, 2.5),
        vec2(-9.1, -2.5),
        vec2(9.1, -2.5),
    ],
    exits: &[KITCHEN, SUITES, vec2(-6.5, -11.5), vec2(6.5, -11.5)],
};

// Every unnamed guest of the hotel has a conversation to stand in.
const _: () = assert!(CAST - NAMES.len() <= HOTEL.groups.len() * 3);
