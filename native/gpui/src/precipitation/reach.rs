//! Shortest travel on the local receiving plane around pillars and partitions,
//! plus roof and opening shelter so weather stays outside unless the dream
//! opens the building. Both grids rebuild only on a structural edit, never per pixel.
use crate::{geometry::Shape, hotel::Hotel};
use dream_scenery::vista::Site;
use glam::{Vec2, Vec3, Vec3Swizzles, vec2, vec3};
use std::{cmp::Reverse, collections::BinaryHeap};
const N: usize = 64;
const MID: i32 = 32;
const PITCH: f32 = 0.4375;
const UNREACHABLE: u16 = u16::MAX;
pub(crate) type Packed = [[u32; 4]; 256];

/// Roof, canopy and outdoor splash-surface map derived from the live `Hotel`.
/// Rebuilt only when `hotel.revision` changes.
#[derive(Clone, Debug)]
pub(crate) struct Shelter {
    pub rev: u64,
    pub site: Site,
    pub uncovered: Option<[f32; 4]>,
    pub ballroom_open: bool,
    /// Unfurled terrace pavilion silk canopy `[x0, z0, x1, z1, roof_y]`.
    pub canopy: Option<[f32; 5]>,
    /// Overhead solid roof slabs (`[min_x, min_y, min_z, max_x, max_y, max_z]`).
    roofs: Vec<[f32; 6]>,
    /// Exposed outdoor splash surfaces (railing bars, planters, tables).
    pub ledges: Vec<[f32; 5]>, // [min_x, min_z, max_x, max_z, top_y]
    /// Exposed outdoor circular fountain centers in XZ.
    pub fountains: Vec<Vec2>,
}

impl Default for Shelter {
    fn default() -> Self {
        Self {
            rev: 0,
            site: Site::new(Vec2::ZERO, vec2(24., 17.), 11.85),
            uncovered: None,
            ballroom_open: false,
            canopy: None,
            roofs: Vec::new(),
            ledges: Vec::new(),
            fountains: Vec::new(),
        }
    }
}

impl Shelter {
    pub fn new(h: &Hotel) -> Self {
        let site = h.footprint_site();
        let uncovered = h.uncovered;
        let ballroom_open = uncovered.is_some()
            && h.fixtures
                .all
                .iter()
                .any(|f| f.id.starts_with("ceiling") && f.hidden());
        // Detect the unfurled silk terrace pavilion (`w.balcony = true`) from
        // its red deck rug block at (8, 0.014, -12) without adding fields to Hotel.
        let canopy = (uncovered.is_some()
            && h.room.opaque.get(&Shape::Block).is_some_and(|blocks| {
                blocks.iter().any(|i| {
                    let p = i.transform.w_axis;
                    (p.x - 8.0).abs() < 0.05
                        && (p.z + 12.0).abs() < 0.05
                        && p.y > 0.005
                        && p.y < 0.04
                })
            }))
        .then_some([5.0, -14.76, 11.0, -9.24, 4.35]);

        let mut roofs = Vec::new();
        let mut ledges = Vec::new();
        let mut fountains = Vec::new();
        for s in &h.solids {
            let half = s.size * 0.5;
            let lo = s.center - half;
            let hi = s.center + half;
            // Overhead solid slabs (crafted roofs, overhangs, awnings) shelter below.
            if hi.y > 2.2 && s.size.y < 1.35 && s.size.x * s.size.z > 0.55 {
                roofs.push([lo.x, lo.y, lo.z, hi.x, hi.y, hi.z]);
            }
            // Outdoor ledges (railings, planters, tables, benches) catch splash crowns.
            // Skip square fountain bounding boxes here; fountains are sampled circularly.
            let near_fountain = h
                .fountains
                .iter()
                .any(|&f| f.distance_squared(s.center.xz()) < 1.6 * 1.6);
            if let Some([x0, z0, x1, z1]) = uncovered {
                let in_open = hi.x > x0 - 0.6 && lo.x < x1 + 0.6 && hi.z > z0 - 0.4 && lo.z < z1;
                if in_open && !near_fountain && hi.y > 0.25 && hi.y < 2.2 {
                    ledges.push([lo.x, lo.z, hi.x, hi.z, hi.y]);
                }
            }
        }
        // Register the terrace planters, railings and circular fountains explicitly so
        // rain splashes dance on every handrail, urn rim, water basin and lip.
        if let Some([x0, z0, x1, z1]) = uncovered {
            // North, west and east wrought-iron railing top bars (y = 1.09).
            ledges.push([-23.94, -17.0, 23.94, -16.86, 1.09]);
            ledges.push([-24.0, -16.94, -23.86, -8.05, 1.09]);
            ledges.push([23.86, -16.94, 24.0, -8.05, 1.09]);
            for x in [-21., -15., -9., -4., 4., 9., 15., 21.] {
                if x > x0 && x < x1 {
                    ledges.push([x - 0.55, -16.45, x + 0.55, -15.35, 0.72]);
                }
            }
            for &f in &h.fountains {
                if f.x > x0 && f.x < x1 && f.y > z0 && f.y < z1 {
                    fountains.push(f);
                }
            }
        }

        Self {
            rev: h.revision,
            site,
            uncovered,
            ballroom_open,
            canopy,
            roofs,
            ledges,
            fountains,
        }
    }

    /// Packed shader flags: bit 0 = ballroom ceiling opened by dream,
    /// bit 1 = terrace pavilion canopy unfurled.
    pub fn gpu_flags(&self) -> f32 {
        let mut bits = 0u32;
        if self.ballroom_open {
            bits |= 1;
        }
        if self.canopy.is_some() {
            bits |= 2;
        }
        bits as f32
    }

    /// True if horizontal point `xz` on the ground receives open sky.
    pub fn floor_exposed(&self, xz: Vec2) -> bool {
        self.exposed(vec3(xz.x, 0.05, xz.y), Vec3::NEG_Y)
    }

    fn hits_box(p: Vec3, up: Vec3, b: [f32; 6]) -> bool {
        if p.y >= b[4] {
            return false;
        }
        let t_min_y = (b[1] - p.y) / up.y;
        let t_max_y = (b[4] - p.y) / up.y;
        let t0 = t_min_y.max(0.0);
        let t1 = t_max_y;
        if t1 <= t0 {
            return false;
        }
        let mid = p + up * (0.5 * (t0 + t1));
        mid.x >= b[0] && mid.x <= b[3] && mid.z >= b[2] && mid.z <= b[5]
    }

    /// Trace backwards along the falling path to test whether a particle at `p`
    /// came from open sky without passing through any intact roof or canopy.
    pub fn exposed(&self, p: Vec3, velocity: Vec3) -> bool {
        // Upward ray back toward the sky; clamp slow/rising particles to +Y.
        let up = if velocity.y < -0.25 {
            (-velocity).normalize()
        } else {
            Vec3::Y
        };
        let inv_y = 1.0 / up.y.max(0.18);

        // Check unfurled pavilion canopy on the terrace.
        if let Some([cx0, cz0, cx1, cz1, cy]) = self.canopy
            && p.y < cy
        {
            let hit = p + up * ((cy - p.y) * inv_y);
            if hit.x >= cx0 && hit.x <= cx1 && hit.z >= cz0 && hit.z <= cz1 {
                return false;
            }
        }

        // Check any solid overhead roof slabs (crafted roofs, bridges, overhangs).
        for &b in &self.roofs {
            if Self::hits_box(p, up, b) {
                return false;
            }
        }

        let lo = self.site.center - self.site.half;
        let hi = self.site.center + self.site.half;
        let inside_site = |q: Vec2| q.x > lo.x && q.x < hi.x && q.y > lo.y && q.y < hi.y;

        // Enclosed dream layers (Station platform, Conservatory greenhouse,
        // guest interiors) have no uncovered deck: inside the building stays dry.
        let Some([x0, z0, x1, z1]) = self.uncovered else {
            return !inside_site(p.xz());
        };

        let on_deck = |q: Vec2| q.x > x0 && q.x < x1 && q.y > z0 && q.y < z1;
        if !inside_site(p.xz()) {
            // Outside the hotel footprint: ensure wind didn't pull through roof eaves.
            if p.y < 5.3 {
                let roof_hit = p + up * ((5.3 - p.y) * inv_y);
                if inside_site(roof_hit.xz()) && !on_deck(roof_hit.xz()) {
                    return false;
                }
            }
            return true;
        }

        if on_deck(p.xz()) {
            // On the open terrace: block drops whose incoming slant passed
            // through the ballroom/wing facade wall above z = -8.05.
            if up.z > 0.01 && p.y < 7.6 {
                let t_wall = (z1 - p.z) / up.z;
                if t_wall > 0.0 {
                    let y_wall = p.y + up.y * t_wall;
                    let x_wall = p.x + up.x * t_wall;
                    let in_arch = x_wall.abs() < 3.45 && y_wall < 4.1;
                    if y_wall < 7.6 && !in_arch && !self.ballroom_open {
                        return false;
                    }
                }
            }
            return true;
        }

        // Inside the hotel building footprint (z >= -8.05).
        // 1. If the dream removed the ballroom ceiling, the ballroom itself is open.
        if self.ballroom_open && p.x.abs() < 9.85 && p.z >= z1 && p.z < 8.85 {
            let ceil_hit = if p.y < 7.82 {
                p + up * ((7.82 - p.y) * inv_y)
            } else {
                p
            };
            if ceil_hit.x.abs() < 9.85 && ceil_hit.z >= z1 && ceil_hit.z < 8.85 {
                return true;
            }
        }

        // 2. Wind-driven rain can slant a short distance inside the open garden
        //    archway (|x| < 3.4, y < 4.1, z = -8.05), never through the roof.
        if up.z < -0.05 && p.z > z1 && p.z < z1 + 2.4 && p.y < 4.1 {
            let t_arch = (z1 - p.z) / up.z;
            if t_arch > 0.0 {
                let at = p + up * t_arch;
                if at.x.abs() < 3.35 && at.y > 0.0 && at.y < 4.05 {
                    return true;
                }
            }
        }

        false
    }

    /// Top height of any exposed terrace ledge directly under `xz` (for splash
    /// placement and stopping drops at tables/railings/planters).
    pub fn support_height(&self, xz: Vec2) -> f32 {
        let mut h = 0.0_f32;
        for &[x0, z0, x1, z1, top] in &self.ledges {
            if xz.x >= x0 && xz.x <= x1 && xz.y >= z0 && xz.y <= z1 {
                h = h.max(top);
            }
        }
        for &f in &self.fountains {
            let r2 = xz.distance_squared(f);
            if r2 < 0.70 * 0.70 {
                h = h.max(1.05);
            } else if r2 < 1.30 * 1.30 {
                h = h.max(0.32);
            }
        }
        h
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Front {
    pub point: glam::Vec4,
    pub normal: glam::Vec4,
    pub detour: Packed,
}

pub(super) struct Reach {
    pub rev: u64,
    pub packed: Packed,
}
impl Reach {
    pub fn new(h: &Hotel, frost: super::Frost) -> Self {
        let center = frost.origin.xz();
        let mut blocked = [false; N * N];
        for s in &h.solids {
            let half = s.size * 0.5;
            if s.center.y + half.y < 0.17 || s.center.y - half.y > 0.24 {
                continue;
            }
            // A pedestal struck from above is itself the source. Leave
            // neighbouring walls intact while letting ice run down its sides.
            if frost.normal.y > 0.65
                && (frost.origin.y - (s.center.y + half.y)).abs() < 0.10
                && (center - s.center.xz())
                    .abs()
                    .cmple(half.xz() + Vec2::splat(0.01))
                    .all()
                && frost.origin.y > 0.12
            {
                continue;
            }
            let grid = |x: Vec2| {
                ((x - center) / PITCH + Vec2::splat(MID as f32))
                    .round()
                    .as_ivec2()
            };
            let lo = grid(s.center.xz() - half.xz());
            let hi = grid(s.center.xz() + half.xz());
            // A fountain's collision boxes enclose open water. Cold
            // travels across the basin and jets as well as the ground.
            if s.size.y < 1.4
                && h.fountains
                    .iter()
                    .any(|p| p.distance_squared(s.center.xz()) < 1e-4)
            {
                continue;
            }
            for y in lo.y.max(0)..=hi.y.min(N as i32 - 1) {
                for x in lo.x.max(0)..=hi.x.min(N as i32 - 1) {
                    blocked[y as usize * N + x as usize] = true;
                }
            }
        }
        // A wall impact begins on the face toward the projectile. Search
        // outward there, without opening up the wall's occupied cells.
        let mut dist = [UNREACHABLE; N * N];
        let mut heap = BinaryHeap::new();
        let face = frost.normal.xz().normalize_or_zero();
        for step in 0..=3 {
            let q = (face * step as f32).round().as_ivec2();
            let start = (MID + q.y) as usize * N + (MID + q.x) as usize;
            if !blocked[start] {
                let base = step * 100;
                dist[start] = base;
                heap.push(Reverse((base, start)));
                break;
            }
        }
        while let Some(Reverse((cost, i))) = heap.pop() {
            if cost != dist[i] || cost > 3340 {
                continue;
            }
            let x = (i % N) as i32;
            let y = (i / N) as i32;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    if !(0..N as i32).contains(&(x + dx)) || !(0..N as i32).contains(&(y + dy)) {
                        continue;
                    }
                    let j = (y + dy) as usize * N + (x + dx) as usize;
                    if blocked[j] {
                        continue;
                    }
                    let diagonal = dx != 0 && dy != 0;
                    if diagonal
                        && (blocked[(y + dy) as usize * N + x as usize]
                            || blocked[y as usize * N + (x + dx) as usize])
                    {
                        continue;
                    }
                    let d = cost + if diagonal { 141 } else { 100 };
                    if d < dist[j] {
                        dist[j] = d;
                        heap.push(Reverse((d, j)));
                    }
                }
            }
        }
        let mut packed = [[0u32; 4]; 256];
        for (i, d) in dist.into_iter().enumerate() {
            // Store only the detour, retaining smooth Euclidean distance out
            // in the open. 255 marks unvisited or obstructed space.
            let v = Vec2::new((i % N) as f32, (i / N) as f32) - Vec2::splat(MID as f32);
            let diag = v.abs().min_element();
            let ideal = v.abs().max_element() + diag * 0.41;
            let delta = if d == UNREACHABLE {
                255
            } else {
                ((d as f32 / 100. - ideal) * PITCH * 16.)
                    .round()
                    .clamp(0., 254.) as u32
            };
            packed[i / 16][(i / 4) % 4] |= delta << ((i % 4) * 8);
        }
        Self {
            rev: h.revision,
            packed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navigation::Solid;
    #[test]
    fn ice_cannot_pass_a_sealed_wall_but_can_round_a_corner() {
        let mut h = Hotel::default();
        let f = super::super::Frost {
            origin: Vec3::ZERO,
            normal: Vec3::Y,
            age: 0.,
            seed: 1,
        };
        let beyond = |h: &Hotel| {
            let r = Reach::new(h, f);
            r.packed[(32 * N + 36) / 16][1] & 255
        };
        assert_eq!(beyond(&h), 0);
        h.solids.push(Solid::base(1., 0., 0.05, 2., 60.));
        assert_eq!(beyond(&h), 255);
        h.solids[0].size = vec3(0.05, 2., 2.);
        assert!((12..255).contains(&beyond(&h)));
    }

    #[test]
    fn shelter_keeps_roofed_rooms_dry_and_opens_when_ceiling_is_hidden() {
        let mut h = Hotel::default();
        h.uncovered = Some([-23.5, -16.8, 23.5, -8.05]);
        let sealed = Shelter::new(&h);
        // Terrace is exposed; ballroom, kitchen and garage stay dry under roofs.
        assert!(sealed.exposed(vec3(0., 1.5, -12.), vec3(0., -8., 0.)));
        assert!(!sealed.exposed(vec3(0., 1.5, 0.), vec3(0., -8., 0.)));
        assert!(!sealed.exposed(vec3(-16., 1.5, 0.), vec3(0., -8., 0.)));
        assert!(!sealed.exposed(vec3(0., 1.5, 13.), vec3(0., -8., 0.)));

        // Hiding the ballroom ceiling opens the ballroom while keeping wings dry.
        let mut open = sealed.clone();
        open.ballroom_open = true;
        assert!(open.exposed(vec3(0., 1.5, 0.), vec3(0., -8., 0.)));
        assert!(!open.exposed(vec3(-16., 1.5, 0.), vec3(0., -8., 0.)));

        // Unfurled terrace pavilion canopy shelters the deck directly beneath it.
        let mut covered = sealed.clone();
        covered.canopy = Some([5.0, -14.76, 11.0, -9.24, 4.35]);
        assert!(!covered.exposed(vec3(8., 1.5, -12.), vec3(0., -8., 0.)));
        assert!(covered.exposed(vec3(8., 5.5, -12.), vec3(0., -8., 0.)));
        assert!(covered.exposed(vec3(0., 1.5, -12.), vec3(0., -8., 0.)));

        // Enclosed layers (conservatory/platform) have no uncovered deck.
        let mut glasshouse = Hotel::default();
        glasshouse.uncovered = None;
        let g = Shelter::new(&glasshouse);
        assert!(!g.exposed(vec3(0., 1.5, 0.), vec3(0., -8., 0.)));
        assert!(g.exposed(vec3(35., 1.5, 0.), vec3(0., -8., 0.)));
    }
}
