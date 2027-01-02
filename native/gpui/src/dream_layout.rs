//! A nave and two independently partitioned wings. Wing coordinates run from
//! the nave outwards so either side can receive any of the three endings.
use crate::navigation::StairLink;
use crate::{geometry::hash, memory::Hall};
use glam::{Vec2, Vec3, vec2};

pub const BOUNDS: [f32; 4] = [-12.3, -13., 12.3, 13.];
pub const ENTRY: [f32; 3] = [0., 11.85, 0.];
pub const EDGE: f32 = 12.56;
pub const BACK: f32 = -13.26;
pub const PANEL_WIDTH: f32 = 3.08;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaultConcealment {
    FalseWall,
    BackStudy,
    AlcoveNiche,
}

pub struct LeadSpot {
    pub id: &'static str,
    pub at: Vec2,
    pub floor: f32,
    pub label: &'static str,
    pub note: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finish {
    Plaster,
    Timber,
    Stone,
    Shelves,
    Drapes,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Partition {
    pub at: Vec2,
    pub length: f32,
    pub side: bool,
    pub finish: Finish,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Door {
    pub at: Vec2,
    pub width: f32,
    pub side: bool,
}

enum Passage {
    Arch(f32, f32),
    Panel(f32),
    Closed,
}
use Passage::{Arch, Closed, Panel};

pub struct DreamLayout {
    /// Top centre and size of each walkable slab.
    pub decks: Vec<(Vec3, Vec3)>,
    pub stairs: Vec<StairLink>,
    pub vault_floor: f32,
    pub walls: Vec<Partition>,
    pub doors: Vec<Door>,
    pub stops: Vec<[f32; 2]>,
    /// Four resident stops followed by the two ends of the guard patrol.
    pub stop_floors: [f32; 6],
    pub vault_pos: Vec2,
    pub vault_approach: Vec2,
    pub concealment: VaultConcealment,
    pub wall_panel_pos: Option<Vec2>,
    pub leads: Vec<LeadSpot>,
    pub foyer: f32,
    pub wings: [f32; 2],
}

// Set borrows immutable 'static room data, including the interaction strings.
// Bound the number of interned plans per host, folding in all 32 seed bits.
pub const VARIANTS: usize = 1024;
pub fn variant(seed: u32) -> usize {
    (seed.wrapping_mul(0x9e3779b9) >> (32 - VARIANTS.ilog2())) as usize
}

impl DreamLayout {
    pub fn generate(seed: u32, hall: Hall, owner: usize) -> Self {
        let key = variant(seed) + VARIANTS * (owner + 8 * hall as usize);
        let sample = |i: usize| hash(key * 32 + i);
        let side = if sample(0) < 0.5 { -1. } else { 1. };
        let concealment = match (sample(1) * 3.) as usize {
            0 => VaultConcealment::BackStudy,
            1 => VaultConcealment::AlcoveNiche,
            _ => VaultConcealment::FalseWall,
        };
        let wings = [-6.5 - sample(2) * 0.65, 6.5 + sample(3) * 0.65];
        let foyer = 7.15 + sample(4) * 0.95;
        let wing = if side < 0. { "left" } else { "right" };
        let tell = match concealment {
            VaultConcealment::FalseWall => {
                "There’s a line of light under the last panel. The brass gives way if you press it."
            }
            VaultConcealment::BackStudy => {
                "The last shelf is worn at one end. Someone keeps slipping behind the books."
            }
            VaultConcealment::AlcoveNiche => {
                "A draught lifts the velvet in the far gallery. The embroidery continues around the corner."
            }
        };
        let mut plan = Self {
            decks: vec![],
            stairs: vec![],
            vault_floor: 0.,
            walls: vec![],
            doors: vec![],
            // Four guests, then the two ends of the watchers' beat.
            stop_floors: [0.; 6],
            stops: vec![[0.55, 0.3], [-2.1, 5.4], [2.25, 4.95], [-1.45, 9.3]],
            vault_pos: Vec2::ZERO,
            vault_approach: Vec2::ZERO,
            concealment,
            wall_panel_pos: None,
            leads: vec![
                LeadSpot {
                    floor: 0.,
                    id: "draft",
                    at: vec2(-3.75, foyer + 1.23),
                    label: "Read the torn plan",
                    note: format!(
                        "A wing has been rubbed out. From the entrance, the pencil marks turn {wing}."
                    ),
                },
                LeadSpot {
                    floor: 0.,
                    id: "tag",
                    at: vec2(3.75, foyer + 1.23),
                    label: "Turn over the brass tag",
                    note: format!(
                        "The reverse carries a rubbing of the {wing} arch. A trail of scratches leads to the last room."
                    ),
                },
            ],
            foyer,
            wings,
        };
        // The procession always has a clear axis to the host's landmark.
        plan.divide(
            false,
            foyer,
            wings,
            Arch(0., 4.5 + sample(5)),
            Finish::Plaster,
        );
        for (i, inner) in wings.into_iter().enumerate() {
            let s = inner.signum();
            let start = inner.abs();
            let middle = (start + EDGE) * 0.5;
            let r = |j| sample(6 + i * 10 + j);
            let finish = match (r(0) * 3.) as usize {
                0 => Finish::Stone,
                1 => Finish::Timber,
                _ => Finish::Plaster,
            };
            // Some galleries loop back to the foyer, others only open off
            // the nave. No junction can see the rear recess from the entry.
            let exit = r(1);
            let front = if exit > 0.32 {
                Arch(10.2 + r(2) * 0.7, 2.25)
            } else {
                Closed
            };
            // Centre the side passage between each hall's fixed piers,
            // chess pieces or trees, with room for Detour's half-metre grid.
            let lane = match hall {
                Hall::Chapel => 4.28 + r(3) * 0.47,
                Hall::MotorCourt => 3.1 + r(3) * 0.48,
                Hall::Board => 2.76 + r(3) * 0.48,
                Hall::Orchard => 2.06 + r(3) * 0.6,
                _ => 3.1 + r(3) * 1.35,
            };
            let salon = if exit < 0.72 {
                Arch(lane, 2.65)
            } else {
                Closed
            };
            plan.divide(true, inner, [BACK, foyer], salon, finish);
            plan.divide(true, inner, [foyer, -BACK], front, finish);
            let span = if s < 0. {
                [-EDGE, inner]
            } else {
                [inner, EDGE]
            };
            let bend = -1.6 + 1.8 * r(4);
            let dogleg = if r(5) < 0.5 { 1. } else { -1. };
            plan.divide(
                false,
                bend,
                span,
                Arch(s * (middle + dogleg), 2.14),
                Finish::Timber,
            );
            let end = -6.75 - r(6) * 1.55;
            plan.stops.push([s * middle, bend - 2.35]);
            // A reading room in the opposite wing keeps the wrong turn
            // habitable. Neither the entry nor the first arch gives it away.
            if s != side {
                plan.divide(
                    false,
                    end,
                    span,
                    Arch(s * (middle - dogleg), 2.4),
                    Finish::Plaster,
                );
                plan.divide(false, BACK + 0.42, span, Closed, Finish::Shelves);
                continue;
            }
            plan.leads.push(LeadSpot {
                floor: 0.,
                id: "ledger",
                at: vec2(s * (middle - dogleg * 1.65), bend + 1.2),
                label: "Inspect the caretaker’s ledger",
                note: tell.into(),
            });
            let offset = if r(7) < 0.5 { -1. } else { 1. };
            let vault = match concealment {
                VaultConcealment::FalseWall => {
                    let x = s * (middle + (r(8) - 0.5) * 1.45);
                    plan.divide(false, end, span, Panel(x), Finish::Stone);
                    vec2(x, end - 3.45)
                }
                VaultConcealment::BackStudy => {
                    let x = middle + offset * 1.3;
                    plan.divide(false, end, span, Arch(s * x, 2.05), Finish::Shelves);
                    vec2(s * (middle - offset * (0.7 + r(8))), -11.85 + 0.65 * r(9))
                }
                VaultConcealment::AlcoveNiche => {
                    let x = s * (middle + offset * 1.25);
                    plan.divide(false, end, span, Arch(x, 2.15), Finish::Drapes);
                    // Return the screen into the room to make an L-shaped walk.
                    plan.divide(
                        true,
                        x - s * offset * 1.075,
                        [end - 1.48, end],
                        Closed,
                        Finish::Timber,
                    );
                    vec2(
                        s * (middle - offset * (1.15 + 0.45 * r(8))),
                        -12.1 + 0.4 * r(9),
                    )
                }
            };
            plan.vault_pos = vault;
            plan.vault_approach = plan
                .wall_panel_pos
                .map_or(vault + Vec2::Y * 1.48, |p| p + Vec2::Y * 1.4);
        }
        plan
    }

    fn divide(
        &mut self,
        side: bool,
        at: f32,
        [low, high]: [f32; 2],
        opening: Passage,
        finish: Finish,
    ) {
        let point = |u| if side { vec2(at, u) } else { vec2(u, at) };
        let mut wall = |a, b| {
            if b - a > 0.01 {
                self.walls.push(Partition {
                    at: point((a + b) * 0.5),
                    length: b - a,
                    side,
                    finish,
                });
            }
        };
        let (center, width) = match opening {
            Closed => return wall(low, high),
            Arch(center, width) => {
                self.doors.push(Door {
                    at: point(center),
                    width,
                    side,
                });
                (center, width)
            }
            Panel(center) => {
                self.wall_panel_pos = Some(point(center));
                (center, PANEL_WIDTH)
            }
        };
        wall(low, center - width * 0.5);
        wall(center + width * 0.5, high);
    }
}
