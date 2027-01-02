//! A nave and two independently partitioned wings. Wing coordinates run from
//! the nave outwards so either side can receive any of the three endings.
use crate::navigation::StairLink;
use crate::{geometry::hash, memory::Hall};
use glam::{Vec2, Vec3, vec2, vec3};

pub const BOUNDS: [f32; 4] = [-12.3, -19.3, 12.3, 19.3];
pub const ENTRY: [f32; 3] = [0., 17.95, 0.];
pub const EDGE: f32 = 12.56;
pub const BACK: f32 = -19.6;
pub const GALLERY: f32 = 3.85;
pub const LOFT: f32 = 2. * GALLERY;
pub const SLAB: f32 = 0.26;
pub const WELL: f32 = 5.35;
pub const BRIDGE: f32 = 13.4;
pub const LOFT_EDGE: f32 = -10.4;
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
    pub floor: f32,
    pub at: Vec2,
    pub length: f32,
    pub side: bool,
    pub finish: Finish,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Door {
    pub floor: f32,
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
    pub rails: Vec<[Vec3; 2]>,
    pub loft: bool,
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
    pub fn floors(&self) -> impl Iterator<Item = f32> + use<> {
        [0., GALLERY, LOFT]
            .into_iter()
            .take(2 + usize::from(self.loft))
    }

    pub fn generate(seed: u32, hall: Hall, owner: usize) -> Self {
        let key = variant(seed) + VARIANTS * (owner + 8 * hall as usize);
        let sample = |i: usize| hash(key * 32 + i);
        let side = if sample(0) < 0.5 { -1. } else { 1. };
        let concealment = match (sample(1) * 3.) as usize {
            0 => VaultConcealment::BackStudy,
            1 => VaultConcealment::AlcoveNiche,
            _ => VaultConcealment::FalseWall,
        };
        let wings = [-7.65 - sample(2) * 0.38, 7.65 + sample(3) * 0.38];
        let foyer = 14.55 + sample(4) * 0.48;
        let loft = matches!(
            hall,
            Hall::Chapel | Hall::Recital | Hall::Board | Hall::Meridian
        ) || sample(5) < 0.5;
        let vault_floor = if loft {
            match (sample(30) * 3.) as usize {
                0 => LOFT,
                1 => GALLERY,
                _ => 0.,
            }
        } else if sample(30) < 0.5 {
            GALLERY
        } else {
            0.
        };
        let wing = if side < 0. { "west" } else { "east" };
        let level = if vault_floor == LOFT {
            "third-floor choir loft"
        } else if vault_floor == GALLERY {
            "second-floor gallery"
        } else {
            "ground-floor arcade"
        };
        let trace = if vault_floor == LOFT {
            "Wax spots climb two flights, then vanish under a bench in the choir loft."
        } else if vault_floor == GALLERY {
            "A trail of wax climbs the first stair and follows the gallery rail."
        } else {
            "A muddy heelprint turns beneath the stairs and follows the ground-floor arcade."
        };
        let tell = match concealment {
            VaultConcealment::FalseWall => {
                "The mirror hangs crooked. Press the strip of brass where light leaks under the walnut."
            }
            VaultConcealment::BackStudy => {
                "The last shelf is worn at one end. Someone keeps slipping behind the books."
            }
            VaultConcealment::AlcoveNiche => {
                "A draught lifts the velvet. The embroidery continues around the corner."
            }
        };
        let mut plan = Self {
            decks: vec![],
            stairs: vec![],
            rails: vec![],
            loft,
            vault_floor,
            walls: vec![],
            doors: vec![],
            stop_floors: [0., 0., 0., GALLERY, 0., GALLERY],
            stops: vec![
                [0.55, 0.3],
                [-1.85, 4.8],
                [1.85, 4.8],
                [-2., 16.],
                [-10., -5.],
                [6.55, -6.],
            ],
            vault_pos: Vec2::ZERO,
            vault_approach: Vec2::ZERO,
            concealment,
            wall_panel_pos: None,
            leads: vec![
                LeadSpot {
                    floor: 0.,
                    id: "draft",
                    at: vec2(-3.75, foyer + 1.45),
                    label: "Read the torn plan",
                    note: format!("The {wing} wing is rubbed out. {trace}"),
                },
                LeadSpot {
                    floor: GALLERY,
                    id: "tag",
                    at: vec2(3.8, 17.3),
                    label: "Turn over the brass tag",
                    note: format!(
                        "The caretaker’s tag reads “{level}, {wing} side”. The teeth are polished smooth."
                    ),
                },
                LeadSpot {
                    floor: vault_floor,
                    id: "ledger",
                    at: if vault_floor == LOFT {
                        vec2(-side * 6., -13.)
                    } else {
                        vec2(side * 10.9, -8.7)
                    },
                    label: "Inspect the caretaker’s ledger",
                    note: format!("Last inspection, {wing} wing, {level}. {tell}"),
                },
            ],
            foyer,
            wings,
        };
        plan.galleries(sample(7) < 0.5, if sample(6) < 0.5 { -1. } else { 1. });
        plan.divide(
            0.,
            false,
            foyer,
            wings,
            Arch(0., 5. + sample(8)),
            Finish::Plaster,
        );

        for (i, inner) in wings.into_iter().enumerate() {
            let s = inner.signum();
            let middle = (inner.abs() + EDGE) * 0.5;
            let span = if s < 0. {
                [-EDGE, inner]
            } else {
                [inner, EDGE]
            };
            for (storey, floor) in plan.floors().enumerate() {
                // Each floor gets a separate block of 8 halls × 8 owners.
                let r = |j| sample(10 + i * 9 + j + storey * 32 * VARIANTS * 64);
                let finish = match (r(0) * 3.) as usize {
                    0 => Finish::Stone,
                    1 => Finish::Timber,
                    _ => Finish::Plaster,
                };
                let end = -14.35 - 0.38 * r(1);
                // The ground return is well forward of the oblique sightline
                // from the entry to either rear study. Upper doors open by
                // the bridges, with the slabs themselves screening the vault.
                let (passage, start) = if floor == LOFT {
                    (-12.38, LOFT_EDGE)
                } else if floor == GALLERY {
                    (-11.5 + r(2) * 0.5, -6.5)
                } else {
                    (-5.5 + r(2) * 0.5, -3.5)
                };
                plan.divide(
                    floor,
                    true,
                    inner,
                    [BACK, start],
                    Arch(passage, 2.45),
                    finish,
                );
                if floor != LOFT {
                    // Each wing has a rear entrance and at least one return.
                    // Stagger the cross walls so there is no straight sightline.
                    let exit = r(3);
                    let salon = if exit < 0.76 {
                        Arch(1.65 + r(4) * 1.8, 2.65)
                    } else {
                        Closed
                    };
                    let front = if exit > 0.25 {
                        Arch(16.95, 2.35)
                    } else {
                        Closed
                    };
                    plan.divide(floor, true, inner, [start, foyer], salon, finish);
                    plan.divide(floor, true, inner, [foyer, -BACK], front, finish);
                    let dogleg = if r(5) < 0.5 { 0.68 } else { -0.68 };
                    for (z, offset, material) in [
                        (8.3 + r(6), dogleg, Finish::Timber),
                        (
                            -1.3 - r(7),
                            -dogleg,
                            if storey == 1 {
                                Finish::Shelves
                            } else {
                                Finish::Plaster
                            },
                        ),
                    ] {
                        plan.divide(
                            floor,
                            false,
                            z,
                            span,
                            Arch(s * (middle + offset), 2.38),
                            material,
                        );
                    }
                }
                if s != side || floor != vault_floor {
                    plan.divide(
                        floor,
                        false,
                        end,
                        span,
                        Arch(s * middle, 2.4),
                        Finish::Drapes,
                    );
                    plan.divide(floor, false, BACK, span, Closed, Finish::Timber);
                    continue;
                }
                let offset = if r(8) < 0.5 { -1. } else { 1. };
                let vault = match concealment {
                    VaultConcealment::FalseWall => {
                        let x = s * (middle + (sample(28) - 0.5) * 1.1);
                        plan.divide(floor, false, end, span, Panel(x), Finish::Stone);
                        vec2(x, end - 3.45)
                    }
                    VaultConcealment::BackStudy | VaultConcealment::AlcoveNiche => {
                        let x = s * (middle + offset * 0.96);
                        let alcove = concealment == VaultConcealment::AlcoveNiche;
                        plan.divide(
                            floor,
                            false,
                            end,
                            span,
                            Arch(x, 2.24),
                            if alcove {
                                Finish::Drapes
                            } else {
                                Finish::Shelves
                            },
                        );
                        if alcove {
                            plan.divide(
                                floor,
                                true,
                                x - s * offset * 1.12,
                                [end - 1.12, end],
                                Closed,
                                Finish::Timber,
                            );
                        }
                        vec2(
                            s * (middle - offset * (0.82 + 0.26 * sample(28))),
                            BACK + 1.33 + 0.49 * sample(29),
                        )
                    }
                };
                plan.vault_pos = vault;
                plan.vault_approach = plan
                    .wall_panel_pos
                    .map_or(vault + Vec2::Y * 1.48, |p| p + Vec2::Y * 1.4);
            }
        }
        plan
    }

    fn slab(&mut self, y: f32, x0: f32, x1: f32, z0: f32, z1: f32) {
        self.decks.push((
            vec3((x0 + x1) * 0.5, y, (z0 + z1) * 0.5),
            vec3((x1 - x0).abs(), SLAB, z1 - z0),
        ));
    }

    fn flight(&mut self, bottom: Vec3, top: Vec3, width: f32) {
        self.stairs.push(StairLink { bottom, top, width });
    }

    // Cut the rails at each stair mouth and landing, never across them.
    fn galleries(&mut self, twins: bool, stair_side: f32) {
        let y = GALLERY;
        let half = y * 0.5;
        self.slab(y, -WELL, WELL, BACK, -BRIDGE);
        self.slab(y, -WELL, WELL, BRIDGE, -BACK);
        for z in [-BRIDGE, BRIDGE] {
            self.rails.push([vec3(-WELL, y, z), vec3(WELL, y, z)]);
        }
        if !twins {
            self.flight(vec3(0., 0., 12.4), vec3(0., half, 9.1), 3.2);
            self.slab(half, -1.6, 1.6, 6.7, 9.1);
            self.rails
                .push([vec3(-1.6, half, 6.7), vec3(1.6, half, 6.7)]);
        }
        for s in [-1., 1.] {
            let x = s * WELL;
            self.slab(y, x, s * EDGE, BACK, -BACK);
            let mut edge = -BRIDGE;
            if self.loft && s == stair_side {
                self.slab(y, s * 2.75, x, -4., -1.65);
                self.flight(vec3(s * 4.05, y, -4.), vec3(s * 4.05, LOFT, LOFT_EDGE), 2.6);
                self.rails.extend([
                    [vec3(x, y, edge), vec3(x, y, -4.)],
                    [vec3(s * 2.75, y, -4.), vec3(s * 2.75, y, -1.65)],
                    [vec3(s * 2.75, y, -1.65), vec3(x, y, -1.65)],
                ]);
                edge = -1.65;
            }
            let (a, b) = if twins {
                self.flight(vec3(s * 4.05, 0., 12.1), vec3(s * 4.05, y, 5.7), 2.6);
                self.slab(y, s * 2.75, x, 3.55, 5.7);
                self.rails.extend([
                    [vec3(x, y, 3.55), vec3(s * 2.75, y, 3.55)],
                    [vec3(s * 2.75, y, 3.55), vec3(s * 2.75, y, 5.7)],
                ]);
                (3.55, 5.7)
            } else {
                self.flight(vec3(s * 1.6, half, 7.9), vec3(x, y, 7.9), 2.4);
                (6.7, 9.1)
            };
            self.rails.extend([
                [vec3(x, y, edge), vec3(x, y, a)],
                [vec3(x, y, b), vec3(x, y, BRIDGE)],
            ]);
        }
        if self.loft {
            self.slab(LOFT, -EDGE, EDGE, BACK, LOFT_EDGE);
            for (a, b) in [(-EDGE, 2.75), (WELL, EDGE)] {
                self.rails.push([
                    vec3(stair_side * a, LOFT, LOFT_EDGE),
                    vec3(stair_side * b, LOFT, LOFT_EDGE),
                ]);
            }
        }
    }

    fn divide(
        &mut self,
        floor: f32,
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
                    floor,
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
                    floor,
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
