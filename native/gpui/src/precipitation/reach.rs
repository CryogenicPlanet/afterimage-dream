//! Shortest travel on the local receiving plane around pillars and partitions.
//! The grid is rebuilt on a new contact or a structural edit, never per pixel.
use crate::hotel::Hotel;
use glam::{Vec2, Vec3Swizzles};
use std::{cmp::Reverse, collections::BinaryHeap};
const N: usize = 64;
const MID: i32 = 32;
const PITCH: f32 = 0.4375;
const UNREACHABLE: u16 = u16::MAX;
pub(crate) type Packed = [[u32; 4]; 256];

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
    use glam::{Vec3, vec3};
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
}
