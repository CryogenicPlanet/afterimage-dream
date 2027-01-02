//! One set of metre-space boxes supplies physics, body clearance, sight rays
//! and a half-metre Detour occupancy mesh. The final approach stays sub-cell.
mod shortcuts;
mod stairs;
use crate::{
    native::MeshNav,
    portal::{Link, Pair},
};
use anyhow::{Result, ensure};
use glam::{Vec2, Vec3, Vec3Swizzles, vec2, vec3};
pub use stairs::StairLink;

#[derive(Debug, Clone, Copy)]
pub struct Solid {
    pub center: Vec3,
    pub size: Vec3,
    pub step: bool,
    pub walkable: bool,
    // A live rigid body reserves placement space but can be pushed aside on foot.
    pub movable: bool,
    pub radius: f32,
}
/// Foot stance radius used to sample low step-over floor details underfoot.
pub(crate) const FOOT_RADIUS: f32 = 0.16;

pub const STEP_UP: f32 = 0.36;
pub const STEP_DOWN: f32 = 0.38;
pub const BODY_HEIGHT: f32 = 1.77;

impl Solid {
    /// Shallow floor covers (carpets, woven runners, portal sills) that
    /// walkers, furniture and floor-seated motion can all rest on directly.
    pub const FLOOR_COVER: f32 = 0.022;
    /// Low floor-level details (tracks, sills, flat runners up to 14 cm)
    /// that walkers can step onto and cross without climbing stacked stairs.
    pub const STEP_OVER: f32 = 0.142;

    pub fn new(center: Vec3, size: Vec3) -> Self {
        Self {
            center,
            size,
            step: false,
            walkable: false,
            movable: false,
            radius: 0.,
        }
    }
    pub fn base(x: f32, z: f32, width: f32, height: f32, depth: f32) -> Self {
        Self::new(vec3(x, height * 0.5, z), vec3(width, height, depth))
    }
    pub fn with_radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }
    /// Mark a low floor-level detail as step-overable by walkers when its top
    /// stays within `STEP_OVER`. Taller solids remain regular obstacles.
    pub fn as_step(mut self) -> Self {
        self.step = self.top() <= Self::STEP_OVER;
        self
    }
    /// Architectural support, independent of the ground-only sill allowance.
    pub fn as_deck(mut self) -> Self {
        self.walkable = true;
        self
    }
    pub fn top(&self) -> f32 {
        self.center.y + self.size.y * 0.5
    }
    pub fn bottom(&self) -> f32 {
        self.center.y - self.size.y * 0.5
    }
    // Carpets and shallow thresholds can be stood on.
    pub fn above_floor(&self, y: f32) -> bool {
        self.top() > y + Self::FLOOR_COVER
    }
    // Low floor details up to 14 cm remain solid for physics and overlap
    // checks, but walkers step onto and over them instead of stopping.
    pub fn step_over(&self) -> bool {
        self.step && self.top() <= Self::STEP_OVER
    }
    pub fn blocks_walk(&self, y: f32) -> bool {
        self.above_floor(y) && !self.step_over() && !(self.walkable && self.top() <= y + STEP_UP)
    }
    pub fn hits(&self, p: Vec2, y: f32, r: f32) -> bool {
        self.bottom() < y + BODY_HEIGHT && self.blocks_walk(y) && self.overlaps(p, r)
    }
    fn overlaps(&self, p: Vec2, r: f32) -> bool {
        let d = (self.center.xz() - p).abs() - self.size.xz() * 0.5;
        d.max(Vec2::ZERO).length_squared() < r * r
    }
    pub(crate) fn step_top(&self, p: Vec2, r: f32) -> Option<f32> {
        if !self.above_floor(0.) || !self.step_over() {
            return None;
        }
        self.overlaps(p, r).then(|| self.top())
    }
    pub(crate) fn blocks_player(&self, p: Vec2, feet: f32) -> bool {
        self.hits(p, feet, 0.22)
    }
    pub fn crosses(&self, a: Vec3, b: Vec3) -> bool {
        self.hit_fraction(a, b).is_some()
    }
    pub fn hit_fraction(&self, a: Vec3, b: Vec3) -> Option<f32> {
        self.hit_interval(a, b).map(|(entry, _)| entry)
    }
    /// Entry and exit along the finite segment, in fractions of its length.
    pub(crate) fn hit_interval(&self, a: Vec3, b: Vec3) -> Option<(f32, f32)> {
        let delta = b - a;
        let mut lo = 0_f32;
        let mut hi = 1_f32;
        let offset = a - self.center;
        let half = self.size * 0.5;
        for axis in 0..3 {
            if delta[axis].abs() < 0.00001 {
                if offset[axis].abs() > half[axis] {
                    return None;
                }
            } else {
                let x = (-half[axis] - offset[axis]) / delta[axis];
                let y = (half[axis] - offset[axis]) / delta[axis];
                lo = lo.max(x.min(y));
                hi = hi.min(x.max(y));
                if lo > hi {
                    return None;
                }
            }
        }
        Some((lo, hi))
    }
    pub(crate) fn same_bits(self, other: Self) -> bool {
        self.center.to_array().map(f32::to_bits) == other.center.to_array().map(f32::to_bits)
            && self.size.to_array().map(f32::to_bits) == other.size.to_array().map(f32::to_bits)
            && self.step == other.step
            && self.walkable == other.walkable
            && self.movable == other.movable
            && self.radius.to_bits() == other.radius.to_bits()
    }
}
const DEFAULT_BOUNDS: [f32; 4] = [-23.75, -16.7, 23.75, 16.7];

fn same_pair(a: Pair, b: Pair) -> bool {
    a.a.map(f32::to_bits) == b.a.map(f32::to_bits)
        && a.b.map(f32::to_bits) == b.b.map(f32::to_bits)
        && a.width.to_bits() == b.width.to_bits()
        && a.height.to_bits() == b.height.to_bits()
}

#[cfg(test)]
thread_local! {
    static MESH_BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn mesh_builds() -> usize {
    MESH_BUILDS.with(std::cell::Cell::get)
}

#[cfg(test)]
pub(crate) fn reset_mesh_builds() {
    MESH_BUILDS.with(|c| c.set(0));
}

#[cfg(test)]
fn note_mesh_build() {
    MESH_BUILDS.with(|c| c.set(c.get() + 1));
}
/// Keep the half-metre lattice anchored to world zero. Rounding the bounds
/// outwards leaves the blocked perimeter required by the island flood.
#[derive(Clone, Copy)]
struct Grid {
    origin: Vec2,
    w: usize,
    h: usize,
}

impl Grid {
    fn new([x, z, right, back]: [f32; 4]) -> Result<Self> {
        let origin = (vec2(x, z) * 2.).floor();
        let span = (vec2(right, back) * 2.).ceil() - origin + Vec2::ONE;
        ensure!(
            span.min_element() >= 3. && span.max_element() <= 256. && span.x * span.y <= 16384.,
            "Room exceeds Detour tile limits"
        );
        Ok(Self {
            origin,
            w: span.x as usize,
            h: span.y as usize,
        })
    }
    fn len(self) -> usize {
        self.w * self.h
    }
    fn index(self, p: Vec2) -> usize {
        let cell = (p * 2.).round() - self.origin;
        (cell.y as usize).min(self.h - 1) * self.w + (cell.x as usize).min(self.w - 1)
    }
    fn point(self, i: usize) -> Vec2 {
        (vec2((i % self.w) as f32, (i / self.w) as f32) + self.origin) * 0.5
    }
}

pub struct Routes {
    grid: Grid,
    pub stairs: Vec<StairLink>,
    bounds: [f32; 4],
    pub solids: Vec<Solid>,
    indexed_solids: usize,
    player_offsets: Vec<u32>,
    player_solids: Vec<u32>,
    clear_offsets: Vec<u32>,
    clear_boxes: Vec<[f32; 4]>,
    danger: Vec<bool>,
    has_danger: bool,
    mask: Vec<u8>,
    island: Vec<usize>,
    // A fire can temporarily cover the last walkable cell. Keep the real
    // collision bins and the empty occupancy mask until the next replan.
    nav: Option<MeshNav>,
    pairs: Vec<Pair>,
    links: Vec<Link>,
    gates: Vec<shortcuts::Gate>,
}
impl Routes {
    fn build_bins(grid: Grid, solids: &[Solid]) -> (Vec<u32>, Vec<u32>, Vec<u32>, Vec<[f32; 4]>) {
        let mut player_counts = vec![0u32; grid.len()];
        let mut clear_counts = vec![0u32; grid.len()];
        let mut ranges = Vec::with_capacity(solids.len());
        for b in solids {
            let reach = b.size.xz() * 0.5 + Vec2::splat(0.62);
            let min = grid.index(b.center.xz() - reach);
            let max = grid.index(b.center.xz() + reach);
            let (x0, z0, x1, z1) = (min % grid.w, min / grid.w, max % grid.w, max / grid.w);
            // Detour paths stay on the ground until an explicit stair link.
            let at_floor = b.bottom() < BODY_HEIGHT && (b.blocks_walk(0.) || b.walkable);
            ranges.push((x0, z0, x1, z1, at_floor));
            for z in z0..=z1 {
                let row = z * grid.w;
                for x in x0..=x1 {
                    player_counts[row + x] += 1;
                    if at_floor {
                        clear_counts[row + x] += 1;
                    }
                }
            }
        }
        let mut player_offsets = Vec::with_capacity(grid.len() + 1);
        let mut p_sum = 0u32;
        player_offsets.push(0);
        for &c in &player_counts {
            p_sum += c;
            player_offsets.push(p_sum);
        }
        let mut clear_offsets = Vec::with_capacity(grid.len() + 1);
        let mut c_sum = 0u32;
        clear_offsets.push(0);
        for &c in &clear_counts {
            c_sum += c;
            clear_offsets.push(c_sum);
        }
        let mut player_solids = vec![0u32; p_sum as usize];
        let mut clear_boxes = vec![[0f32; 4]; c_sum as usize];
        let mut p_cursor = player_offsets[..grid.len()].to_vec();
        let mut c_cursor = clear_offsets[..grid.len()].to_vec();
        for (j, (b, &(x0, z0, x1, z1, at_floor))) in solids.iter().zip(&ranges).enumerate() {
            let box2d = [b.center.x, b.center.z, b.size.x * 0.5, b.size.z * 0.5];
            for z in z0..=z1 {
                let row = z * grid.w;
                for x in x0..=x1 {
                    let cell = row + x;
                    let pi = p_cursor[cell] as usize;
                    player_solids[pi] = j as u32;
                    p_cursor[cell] += 1;
                    if at_floor {
                        let ci = c_cursor[cell] as usize;
                        clear_boxes[ci] = box2d;
                        c_cursor[cell] += 1;
                    }
                }
            }
        }
        (player_offsets, player_solids, clear_offsets, clear_boxes)
    }

    fn cell_walkable(
        grid: Grid,
        bounds: [f32; 4],
        danger: &[bool],
        links: &[Link],
        clear_offsets: &[u32],
        clear_boxes: &[[f32; 4]],
        i: usize,
    ) -> u8 {
        let p = grid.point(i);
        let start = clear_offsets[i] as usize;
        let end = clear_offsets[i + 1] as usize;
        (Self::inside(bounds, p)
            && (danger.is_empty() || !danger[i])
            // Keep snapped starts and Detour edges off both faces.
            // Real steps still use clear() through the opening.
            && !links.iter().any(|link| {
                let d = link.entry;
                d.distance(p).abs() <= 0.251
                    && (p - d.p).perp_dot(d.normal()).abs() <= d.width * 0.5
            })
            && !clear_boxes[start..end].iter().any(|&[cx, cz, hx, hz]| {
                let dx = ((cx - p.x).abs() - hx).max(0.);
                let dz = ((cz - p.y).abs() - hz).max(0.);
                dx * dx + dz * dz < 0.33 * 0.33
            })) as u8
    }

    fn build_islands(grid: Grid, mask: &[u8]) -> Vec<usize> {
        let mut island = vec![usize::MAX; mask.len()];
        let mut flood = Vec::new();
        for origin in 0..mask.len() {
            if mask[origin] == 0 || island[origin] != usize::MAX {
                continue;
            }
            island[origin] = origin;
            flood.push(origin);
            while let Some(k) = flood.pop() {
                // A row of blocked points surrounds every playable room.
                for n in [k - 1, k + 1, k - grid.w, k + grid.w] {
                    if mask[n] > 0 && island[n] == usize::MAX {
                        island[n] = origin;
                        flood.push(n);
                    }
                }
            }
        }
        island
    }

    fn fill_danger(grid: Grid, heat: &[Vec3], danger: &mut [bool]) {
        for site in heat {
            let i = grid.index(site.xz());
            for z in (i / grid.w).saturating_sub(1)..=(i / grid.w + 1).min(grid.h - 1) {
                for x in (i % grid.w).saturating_sub(1)..=(i % grid.w + 1).min(grid.w - 1) {
                    danger[z * grid.w + x] = true;
                }
            }
        }
    }

    pub fn within(solids: Vec<Solid>, heat: &[Vec3], room: Option<[f32; 4]>) -> Result<Self> {
        Self::linked(solids, heat, room, &[])
    }
    fn build_mesh(
        grid: Grid,
        mask: &[u8],
        static_floor: impl FnOnce() -> bool,
    ) -> Result<Option<MeshNav>> {
        if !mask.contains(&1) {
            ensure!(static_floor(), "Venue inaccessible");
            return Ok(None);
        }
        #[cfg(test)]
        note_mesh_build();
        MeshNav::new(mask, grid.w, grid.h).map(Some)
    }

    pub fn linked(
        solids: Vec<Solid>,
        heat: &[Vec3],
        room: Option<[f32; 4]>,
        pairs: &[Pair],
    ) -> Result<Self> {
        let links = pairs.iter().flat_map(Pair::links).collect::<Vec<_>>();
        let bounds = room.unwrap_or(DEFAULT_BOUNDS);
        let grid = Grid::new(bounds)?;
        let (player_offsets, player_solids, clear_offsets, clear_boxes) =
            Self::build_bins(grid, &solids);
        let mut danger = vec![false; grid.len()];
        let has_danger = !heat.is_empty();
        Self::fill_danger(grid, heat, &mut danger);
        let mask: Vec<_> = (0..grid.len())
            .map(|i| {
                Self::cell_walkable(
                    grid,
                    bounds,
                    &danger,
                    &links,
                    &clear_offsets,
                    &clear_boxes,
                    i,
                )
            })
            .collect();
        let nav = Self::build_mesh(grid, &mask, || {
            has_danger
                && (0..grid.len()).any(|i| {
                    Self::cell_walkable(grid, bounds, &[], &links, &clear_offsets, &clear_boxes, i)
                        != 0
                })
        })?;
        // Detour neighbours share an edge. Track each connected component
        // so projection never retries the same disconnected patch.
        let island = Self::build_islands(grid, &mask);
        let indexed_solids = solids.len();
        let mut result = Self {
            grid,
            stairs: vec![],
            bounds,
            solids,
            indexed_solids,
            player_offsets,
            player_solids,
            clear_offsets,
            clear_boxes,
            danger,
            has_danger,
            mask,
            island,
            nav,
            pairs: pairs.to_vec(),
            links,
            gates: vec![],
        };
        result.index_gates();
        Ok(result)
    }

    pub(crate) fn has_danger(&self) -> bool {
        self.has_danger
    }

    pub(crate) fn matches_static(
        &self,
        solids: impl IntoIterator<Item = Solid>,
        room: Option<[f32; 4]>,
        pairs: &[Pair],
    ) -> bool {
        let bounds = room.unwrap_or(DEFAULT_BOUNDS);
        if self.bounds.map(f32::to_bits) != bounds.map(f32::to_bits) {
            return false;
        }
        if self.pairs.len() != pairs.len()
            || !self.pairs.iter().zip(pairs).all(|(&a, &b)| same_pair(a, b))
        {
            return false;
        }
        let mut iter = solids.into_iter();
        for &existing in &self.solids {
            let Some(next) = iter.next() else {
                return false;
            };
            if !existing.same_bits(next) {
                return false;
            }
        }
        iter.next().is_none()
    }

    pub(crate) fn matches_danger(&self, heat: &[Vec3]) -> bool {
        let grid = self.grid;
        if self.has_danger == heat.is_empty() {
            return false;
        }
        if !self.has_danger {
            return true;
        }
        let mut expected = vec![false; grid.len()];
        Self::fill_danger(grid, heat, &mut expected);
        self.danger.as_slice() == expected.as_slice()
    }

    pub(crate) fn matches_inputs(
        &self,
        solids: impl IntoIterator<Item = Solid>,
        heat: &[Vec3],
        room: Option<[f32; 4]>,
        pairs: &[Pair],
    ) -> bool {
        self.matches_danger(heat) && self.matches_static(solids, room, pairs)
    }

    #[cfg(test)]
    pub(crate) fn assert_equivalent(&self, other: &Self) {
        assert_eq!(
            self.bounds.map(f32::to_bits),
            other.bounds.map(f32::to_bits)
        );
        assert_eq!(self.solids.len(), other.solids.len());
        assert!(
            self.solids
                .iter()
                .zip(&other.solids)
                .all(|(&a, &b)| a.same_bits(b)),
            "solids mismatch"
        );
        assert_eq!(self.stairs, other.stairs);
        assert_eq!(self.has_danger, other.has_danger);
        assert_eq!(self.danger, other.danger);
        assert_eq!(self.mask, other.mask);
        assert_eq!(self.island, other.island);
        assert_eq!(self.pairs.len(), other.pairs.len());
        assert!(
            self.pairs
                .iter()
                .zip(&other.pairs)
                .all(|(&a, &b)| same_pair(a, b)),
            "pairs mismatch"
        );
        assert_eq!(self.gates.len(), other.gates.len());
    }

    /// Update moved solids in place, rebuilding the Detour mesh, islands and
    /// portal gates only when a cell in the half-metre occupancy mask flips.
    pub(crate) fn update_solids(&mut self, solids: Vec<Solid>, moved: &[usize]) -> Result<()> {
        let grid = self.grid;
        let (player_offsets, player_solids, clear_offsets, clear_boxes) =
            Self::build_bins(grid, &solids);
        let mut dirty = vec![false; grid.len()];
        for &idx in moved {
            for b in [self.solids[idx], solids[idx]] {
                let reach = b.size.xz() * 0.5 + Vec2::splat(0.62);
                let min = grid.index(b.center.xz() - reach);
                let max = grid.index(b.center.xz() + reach);
                for z in min / grid.w..=max / grid.w {
                    let row = z * grid.w;
                    for x in min % grid.w..=max % grid.w {
                        dirty[row + x] = true;
                    }
                }
            }
        }
        let mut changed = Vec::new();
        for (i, &is_dirty) in dirty.iter().enumerate() {
            if !is_dirty {
                continue;
            }
            let next = Self::cell_walkable(
                grid,
                self.bounds,
                &self.danger,
                &self.links,
                &clear_offsets,
                &clear_boxes,
                i,
            );
            if next != self.mask[i] {
                changed.push((i, next));
            }
        }
        if !changed.is_empty() {
            let mut next_mask = self.mask.clone();
            for &(i, bit) in &changed {
                next_mask[i] = bit;
            }
            let nav = Self::build_mesh(grid, &next_mask, || {
                self.has_danger
                    && (0..grid.len()).any(|i| {
                        Self::cell_walkable(
                            grid,
                            self.bounds,
                            &[],
                            &self.links,
                            &clear_offsets,
                            &clear_boxes,
                            i,
                        ) != 0
                    })
            })?;
            let island = Self::build_islands(grid, &next_mask);
            self.mask = next_mask;
            self.nav = nav;
            self.island = island;
        }
        self.indexed_solids = solids.len();
        self.solids = solids;
        self.player_offsets = player_offsets;
        self.player_solids = player_solids;
        self.clear_offsets = clear_offsets;
        self.clear_boxes = clear_boxes;
        if !changed.is_empty() || !self.links.is_empty() {
            self.gates.clear();
            self.index_gates();
        }
        Ok(())
    }
    fn inside([x, z, x1, z1]: [f32; 4], p: Vec2) -> bool {
        p.x > x && p.x < x1 && p.y > z && p.y < z1
    }
    pub fn player(&self, p: Vec2, feet: f32) -> bool {
        self.body_clear(p, feet, 0.22)
    }
    pub(crate) fn body_clear(&self, p: Vec2, feet: f32, radius: f32) -> bool {
        if !Self::inside(self.bounds, p) {
            return false;
        }
        !self.nearby(p, radius).any(|s| {
            if s.hits(p, feet, radius) {
                return true;
            }
            // A normally climbable tread is a barrier when the walker
            // would have to intersect the ceiling to plant a foot on it.
            s.walkable
                && s.top() > feet + 1e-4
                && s.top() <= feet + STEP_UP
                && s.overlaps(p, radius.min(FOOT_RADIUS))
                && self
                    .ceiling_above(p, feet, radius)
                    .is_some_and(|y| y < s.top() + BODY_HEIGHT)
        })
    }

    fn nearby(&self, p: Vec2, radius: f32) -> impl Iterator<Item = &Solid> {
        let id = self.grid.index(p);
        let indexed = self.solids.len() == self.indexed_solids && radius <= 0.62;
        let ids = if indexed {
            &self.player_solids
                [self.player_offsets[id] as usize..self.player_offsets[id + 1] as usize]
        } else {
            &[][..]
        };
        let fallback = if indexed { &[][..] } else { &self.solids[..] };
        ids.iter()
            .map(|&i| &self.solids[i as usize])
            .chain(fallback)
    }

    pub fn step_floor(&self, p: Vec2, r: f32) -> f32 {
        self.support_floor(p, 0., r)
    }

    /// Highest reachable tread or landing. Sills retain their original cap.
    pub fn support_floor(&self, p: Vec2, feet: f32, r: f32) -> f32 {
        if !Self::inside(self.bounds, p) {
            return 0.;
        }
        let mut floor = 0_f32;
        for s in self.nearby(p, r) {
            if s.walkable {
                let top = s.top();
                if top > floor
                    && top <= feet + STEP_UP
                    && s.overlaps(p, r)
                    && self.body_clear(p, top, r)
                {
                    floor = top;
                }
            } else if let Some(top) = s.step_top(p, r) {
                floor = floor.max(top);
            }
        }
        floor
    }

    pub fn ceiling_above(&self, p: Vec2, feet: f32, r: f32) -> Option<f32> {
        self.nearby(p, r)
            .filter(|s| s.bottom() > feet + 0.5 && s.overlaps(p, r))
            .map(Solid::bottom)
            .min_by(f32::total_cmp)
    }
    /// Follow the same axis steps as Game::walk, including bends too narrow
    /// for the guest grid. Only compare with the old room if the proposed
    /// layout leaves no route two metres out in any direction.
    pub(crate) fn seals_player_in(&self, from: Vec2, proposed: impl Fn(Vec2) -> bool) -> bool {
        Self::loses_exit(from, |q| self.player(q, 0.), proposed)
    }
    pub(crate) fn loses_exit(
        from: Vec2,
        before: impl Fn(Vec2) -> bool,
        proposed: impl Fn(Vec2) -> bool,
    ) -> bool {
        const EDGE: usize = 48;
        const N: usize = EDGE * 2 + 1;
        fn reach(from: Vec2, free: impl Fn(Vec2) -> bool) -> usize {
            let mut seen = [false; N * N];
            let mut stack = vec![N * N / 2];
            seen[N * N / 2] = true;
            let mut far = 0;
            while let Some(i) = stack.pop() {
                let (x, z) = (i % N, i / N);
                let delta = vec2(x as f32, z as f32) - Vec2::splat(EDGE as f32);
                if !free(from + delta / 24.) {
                    continue;
                }
                far = far.max(x.abs_diff(EDGE)).max(z.abs_diff(EDGE));
                if far == EDGE {
                    break;
                }
                for next in [i - 1, i + 1, i - N, i + N] {
                    if !seen[next] {
                        seen[next] = true;
                        stack.push(next);
                    }
                }
            }
            far
        }
        let remaining = reach(from, proposed);
        remaining < EDGE && remaining < reach(from, before)
    }
    pub fn clear(&self, p: Vec2) -> bool {
        self.clear_at(p, true)
    }
    pub(crate) fn clear_static(&self, p: Vec2) -> bool {
        self.clear_at(p, false)
    }
    fn clear_at(&self, p: Vec2, check_danger: bool) -> bool {
        if !Self::inside(self.bounds, p) {
            return false;
        }
        let id = self.grid.index(p);
        if check_danger && self.danger[id] {
            return false;
        }
        let start = self.clear_offsets[id] as usize;
        let end = self.clear_offsets[id + 1] as usize;
        for &[cx, cz, hx, hz] in &self.clear_boxes[start..end] {
            let dx = ((cx - p.x).abs() - hx).max(0.);
            let dz = ((cz - p.y).abs() - hz).max(0.);
            if dx * dx + dz * dz < 0.33 * 0.33 {
                return false;
            }
        }
        true
    }
    pub(crate) fn direct(&self, from: Vec3, to: Vec3) -> bool {
        !self.links.iter().any(|link| link.interrupts(from, to))
    }
    pub(crate) fn clear_segment(&self, from: Vec3, to: Vec3) -> bool {
        let lo = from.min(to) - Vec3::splat(1e-4);
        let hi = from.max(to) + Vec3::splat(1e-4);
        !self.solids.iter().any(|b| {
            let half = b.size * 0.5;
            lo.cmple(b.center + half).all()
                && hi.cmpge(b.center - half).all()
                && b.crosses(from, to)
        })
    }
    pub fn line(&self, from: Vec3, to: Vec3) -> bool {
        self.direct(from, to) && self.clear_segment(from, to)
    }
    pub fn nearest(&self, p: Vec2) -> Vec2 {
        self.nearest_id(p).map_or(p, |i| self.grid.point(i))
    }
    fn nearest_id(&self, p: Vec2) -> Option<usize> {
        self.nav.as_ref()?;
        let start = self.grid.index(p);
        if self.mask[start] == 1 {
            return Some(start);
        }
        (0..self.mask.len())
            .filter(|&i| self.mask[i] == 1)
            .min_by(|&a, &b| {
                p.distance_squared(self.grid.point(a))
                    .total_cmp(&p.distance_squared(self.grid.point(b)))
            })
    }
    pub(crate) fn straight(&self, a: Vec2, b: Vec2) -> bool {
        !self.crosses_portal(a, b) && self.ground_segment(a, b)
    }
    fn crosses_portal(&self, a: Vec2, b: Vec2) -> bool {
        self.links.iter().any(|link| {
            link.hit(crate::data::xz(a, 0.), crate::data::xz(b, 0.), 0., 1.77)
                .is_some()
        })
    }
    fn ground_segment(&self, a: Vec2, b: Vec2) -> bool {
        let n = (a.distance(b) * 14.).ceil().max(1.) as usize;
        (1..=n).all(|i| self.clear(a.lerp(b, i as f32 / n as f32)))
    }
    pub fn route(&self, from: Vec2, destination: Vec2) -> Option<Vec<Vec2>> {
        self.nav.as_ref()?;
        let end = if self.clear(destination) {
            destination
        } else {
            self.nearest(destination)
        };
        if self.gates.is_empty() {
            return self.walk(from, end);
        }
        self.shortest(from, end)
    }
    fn walk(&self, from: Vec2, end: Vec2) -> Option<Vec<Vec2>> {
        if from.distance_squared(end) < 1e-7 {
            return Some(vec![]);
        }
        if self.straight(from, end) {
            return Some(vec![end]);
        }
        let a = self.nearest_id(from)?;
        let b = self.nearest_id(end)?;
        if let Some(path) = self.between(from, end, a, b) {
            return Some(path);
        }
        // A chair or a column can leave a curved gap between the
        // half-metre cells. Refine only the ends Detour couldn't connect.
        let starts = self.connectors(from);
        let ends = self.connectors(end);
        for (i, first) in &starts {
            for (j, last) in &ends {
                if self.island[*i] != self.island[*j] {
                    continue;
                }
                let mut route = vec![end];
                route.extend(last.iter().rev().copied());
                if i != j {
                    let Some(mut link) =
                        self.between(self.grid.point(*i), self.grid.point(*j), *i, *j)
                    else {
                        continue;
                    };
                    route.append(&mut link);
                }
                route.extend(first.iter().rev().copied());
                route.dedup_by(|a, b| a.distance_squared(*b) < 0.0001);
                if route
                    .last()
                    .is_some_and(|q| q.distance_squared(from) < 0.0001)
                {
                    route.pop();
                }
                return Some(route);
            }
        }
        None
    }
    /// Short, swept paths from a continuous position to the nearest
    /// reachable point in each local component, including the one underfoot.
    fn connectors(&self, p: Vec2) -> Vec<(usize, Vec<Vec2>)> {
        const N: usize = 33;
        const START: usize = N * N / 2;
        let mut via = [usize::MAX; N * N];
        let mut queue = std::collections::VecDeque::from([START]);
        via[START] = START;
        let at = |k: usize| {
            p + (vec2((k % N) as f32, (k / N) as f32) - Vec2::splat((N / 2) as f32)) * 0.125
        };
        let mut result: Vec<(usize, Vec<Vec2>)> = Vec::new();
        while let Some(k) = queue.pop_front() {
            let q = at(k);
            let id = self.grid.index(q);
            if self.mask[id] == 1
                && !result
                    .iter()
                    .any(|(j, _)| self.island[*j] == self.island[id])
                && self.straight(q, self.grid.point(id))
            {
                let mut corners = vec![self.grid.point(id)];
                let mut prev = k;
                while prev != START {
                    let next = via[prev];
                    if !self.straight(at(next), *corners.last().unwrap()) {
                        corners.push(at(prev));
                    }
                    prev = next;
                }
                corners.reverse();
                result.push((id, corners));
            }
            if k % N == 0 || k % N == N - 1 || k / N == 0 || k / N == N - 1 {
                continue;
            }
            for n in [
                k - 1,
                k + 1,
                k - N,
                k + N,
                k - N - 1,
                k - N + 1,
                k + N - 1,
                k + N + 1,
            ] {
                if via[n] == usize::MAX && self.straight(q, at(n)) {
                    via[n] = k;
                    queue.push_back(n);
                }
            }
        }
        result
    }
    fn between(&self, from: Vec2, end: Vec2, a: usize, b: usize) -> Option<Vec<Vec2>> {
        if self.island[a] != self.island[b] {
            return None;
        }
        let mut pts = self
            .nav
            .as_ref()?
            .path(a, b)?
            .into_iter()
            .map(|i| self.grid.point(i))
            .collect::<Vec<_>>();
        let mut current = self.grid.point(a);
        if !pts.iter().all(|&p| {
            let ok = self.straight(current, p);
            current = p;
            ok
        }) {
            pts = self.grid_route(a, b)?;
        }
        if !self.straight(from, pts.first().copied().unwrap_or(end))
            && from.distance_squared(self.grid.point(a)) > 0.0001
        {
            if self.crosses_portal(from, self.grid.point(a))
                || (self.clear(from) && !self.ground_segment(from, self.grid.point(a)))
            {
                return None;
            }
            pts.insert(0, self.grid.point(a));
        }
        let last = pts.last().copied().unwrap_or(from);
        if last.distance_squared(end) > 1e-6 {
            if !self.straight(last, end) {
                return None;
            }
            pts.push(end);
        }
        pts.reverse();
        Some(pts)
    }
    pub fn approach(&self, a: Vec2, b: Vec2) -> Option<Vec<Vec2>> {
        if !self.clear(b) {
            return None;
        }
        let path = self.route(a, b)?;
        (path.first().copied().unwrap_or(a).distance(b) < 0.002).then_some(path)
    }
    pub fn around(&self, from: Vec2, to: Vec2, avoid: &[(Vec2, f32)]) -> Option<Vec<Vec2>> {
        if avoid.is_empty() {
            return None;
        }
        let a = self.nearest_id(from)?;
        let b = self.nearest_id(to)?;
        let mut path = self.corridor(a, b, avoid)?;
        if !self.straight(from, path.first().copied().unwrap_or(to)) {
            // The snapped cell may be on the opposite face. Reject this
            // sidestep so the caller can request a portal-aware route.
            if self.crosses_portal(from, self.grid.point(a)) {
                return None;
            }
            path.insert(0, self.grid.point(a));
        }
        if self.straight(path.last().copied().unwrap_or(from), to) {
            path.push(to);
        } else {
            return None;
        }
        path.reverse();
        Some(path)
    }
    fn grid_route(&self, a: usize, b: usize) -> Option<Vec<Vec2>> {
        self.corridor(a, b, &[])
    }
    fn corridor(&self, a: usize, b: usize, avoid: &[(Vec2, f32)]) -> Option<Vec<Vec2>> {
        let free = |p: Vec2, q: Vec2| {
            let d = q - p;
            let len_sq = d.length_squared().max(1e-6);
            avoid.iter().all(|&(center, r)| {
                let t = ((center - p).dot(d) / len_sq).clamp(0., 1.);
                (p + t * d).distance_squared(center) + 1e-7
                    >= (r * r).min(p.distance_squared(center))
            }) && self.straight(p, q)
        };
        self.corridor_on(a, b, &self.mask, free)
    }
    fn corridor_on(
        &self,
        a: usize,
        b: usize,
        mask: &[u8],
        free: impl Fn(Vec2, Vec2) -> bool,
    ) -> Option<Vec<Vec2>> {
        let w = self.grid.w;
        let mut prev = vec![u16::MAX; self.grid.len()];
        let mut queue = Vec::with_capacity(256);
        queue.push(a as u16);
        let mut offset = 0;
        prev[a] = a as u16;
        while offset < queue.len() && prev[b] == u16::MAX {
            let u = queue[offset] as usize;
            offset += 1;
            let pu = self.grid.point(u);
            for v in [
                u + 1,
                u - 1,
                u + w,
                u - w,
                u + w + 1,
                u + w - 1,
                u - w + 1,
                u - w - 1,
            ] {
                if u % w != v % w
                    && u / w != v / w
                    && (mask[u / w * w + v % w] == 0 || mask[v / w * w + u % w] == 0)
                {
                    continue;
                }
                if mask[v] == 0 || prev[v] != u16::MAX || !free(pu, self.grid.point(v)) {
                    continue;
                }
                prev[v] = u as u16;
                queue.push(v as u16);
            }
        }
        if prev[b] == u16::MAX {
            return None;
        }
        let mut out = vec![];
        let mut cursor = b;
        while cursor != a {
            out.push(self.grid.point(cursor));
            cursor = prev[cursor] as usize;
        }
        // Smooth a fallback corridor with the same capsule sweep that validates
        // Detour segments. Going from one cell centre to every adjacent centre
        // makes an otherwise straight diagonal look like a staircase.
        out.reverse();
        let mut result = Vec::new();
        let mut anchor = self.grid.point(a);
        let mut first = 0;
        while first < out.len() {
            let mut last = first;
            while last + 1 < out.len() && free(anchor, out[last + 1]) {
                last += 1;
            }
            anchor = out[last];
            result.push(anchor);
            first = last + 1;
        }
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moved_solids_match_a_fresh_route_map_across_portals_and_fire() {
        // A seat slides past a doorway, grazes a sub-cell path, then tips
        // out of the walkable plane. Query routes before each change so
        // the test also exercises the cache of legs between fixed portals.
        let portals = [Pair {
            a: [-3., 0., 0.],
            b: [3., 0., 90.],
            width: 1.8,
            height: 2.8,
        }];
        let mut boxes = vec![
            Solid::base(0., 0., 0.25, 3., 9.),
            Solid::base(-4., 0., 0.42, 1.1, 0.5),
            Solid::base(3., 1., 0.4, 0.45, 0.42),
        ];
        let room = Some([-7., -6., 7., 6.]);
        let mut map = Routes::linked(boxes.clone(), &[], room, &portals).unwrap();
        let ends = [
            (vec2(-6., -3.), vec2(5., 2.)),
            (vec2(6., 0.), vec2(-4.5, 0.)),
        ];
        let _ = map.route(ends[0].0, ends[0].1);
        let hot = [vec3(-2.9, 0., 0.)];
        for i in 0..21 {
            let x = (i as f32 - 10.) * 0.123;
            boxes[1].center.x = -3. + x;
            boxes[2].center.z = -x;
            boxes[2].center.y = if i >= 16 { 2.3 } else { 0.225 };
            let heat: &[Vec3] = if (6..9).contains(&i) { &hot } else { &[] };
            if !heat.is_empty() || map.has_danger() {
                map = Routes::linked(boxes.clone(), heat, room, &portals).unwrap();
            } else {
                map.update_solids(boxes.clone(), &[1, 2]).unwrap();
            }
            let fresh = Routes::linked(boxes.clone(), heat, room, &portals).unwrap();
            assert_eq!(map.mask, fresh.mask);
            assert_eq!(map.island, fresh.island);
            assert_eq!(map.gates.len(), fresh.gates.len());
            for (from, to) in ends {
                assert_eq!(map.route(from, to), fresh.route(from, to), "step {i}");
            }
            for offset in [-0.45, 0., 0.45] {
                let p = vec2(-3. + x + offset, 0.);
                assert_eq!(map.clear(p), fresh.clear(p));
                assert_eq!(map.player(p, 0.), fresh.player(p, 0.));
            }
        }
    }

    #[test]
    fn a_fire_covering_every_cell_stops_navigation_but_keeps_the_room() {
        let room = Some([-0.70, -0.70, 0.70, 0.70]);
        let map = Routes::within(vec![], &[Vec3::ZERO], room).unwrap();
        assert!(!map.clear(Vec2::ZERO));
        assert!(map.clear_static(Vec2::ZERO));
        assert!(!map.clear_static(Vec2::X));
        assert!(map.route(Vec2::ZERO, Vec2::X).is_none());
        assert!(map.around(Vec2::ZERO, Vec2::X, &[(Vec2::Y, 0.5)]).is_none());
        assert_eq!(map.nearest(Vec2::Y), Vec2::Y);
        let cool = Routes::within(vec![], &[], room).unwrap();
        assert!(cool.route(Vec2::ZERO, Vec2::X * 0.25).is_some());
    }

    #[test]
    fn matches_inputs_tracks_solids_bounds_portals_and_heat_exactly() {
        let portals = [Pair {
            a: [-3., 0., 0.],
            b: [3., 0., 90.],
            width: 1.8,
            height: 2.8,
        }];
        let boxes = vec![
            Solid::base(0., 0., 0.25, 3., 9.),
            Solid::base(-4., 0., 0.42, 0.1, 0.5).as_step(),
        ];
        let room = Some([-7., -6., 7., 6.]);
        let hot = [vec3(-2.9, 0., 0.)];

        let map = Routes::linked(boxes.clone(), &[], room, &portals).unwrap();
        assert!(map.matches_inputs(boxes.iter().copied(), &[], room, &portals));
        assert!(!map.matches_inputs(boxes.iter().copied(), &hot, room, &portals));
        assert!(!map.matches_inputs(boxes.iter().copied(), &[], None, &portals));
        assert!(!map.matches_inputs(boxes.iter().copied(), &[], room, &[]));

        let mut flipped = portals;
        flipped[0].a[2] = 180.;
        assert!(!map.matches_inputs(boxes.iter().copied(), &[], room, &flipped));

        let mut shifted = boxes.clone();
        shifted[0].center.x += 0.01;
        assert!(!map.matches_inputs(shifted.iter().copied(), &[], room, &portals));

        let mut step_changed = boxes.clone();
        step_changed[1].step = false;
        assert!(!map.matches_inputs(step_changed.iter().copied(), &[], room, &portals));

        let mut radius_changed = boxes.clone();
        radius_changed[0].radius = 0.25;
        assert!(!map.matches_inputs(radius_changed.iter().copied(), &[], room, &portals));

        let mut movable_changed = boxes.clone();
        movable_changed[0].movable = true;
        assert!(!map.matches_inputs(movable_changed.iter().copied(), &[], room, &portals));

        assert!(!map.matches_inputs(boxes[..1].iter().copied(), &[], room, &portals));

        let burning = Routes::linked(boxes.clone(), &hot, room, &portals).unwrap();
        assert!(burning.matches_danger(&hot));
        assert!(!burning.matches_danger(&[]));
        assert!(burning.matches_inputs(boxes.iter().copied(), &hot, room, &portals));
        assert!(!burning.matches_inputs(boxes.iter().copied(), &[], room, &portals));
        let moved_hot = [vec3(2.9, 0., 0.)];
        assert!(!burning.matches_danger(&moved_hot));
        assert!(!burning.matches_inputs(boxes.iter().copied(), &moved_hot, room, &portals));
        let expanded_hot = [hot[0], vec3(2.9, 0., 0.)];
        assert!(!burning.matches_danger(&expanded_hot));
        assert!(!burning.clear(vec2(-2.9, 0.)));
        assert!(burning.clear_static(vec2(-2.9, 0.)));
        assert!(!burning.clear_static(vec2(0., 0.)));
    }

    #[test]
    fn direct_solids_mutation_keeps_body_clear_and_step_floor_sound() {
        let mut map = Routes::within(
            vec![
                Solid::base(0., 0., 1., 3., 1.),
                Solid::base(2., 0., 1., 0.12, 1.).as_step(),
            ],
            &[],
            Some([-6., -6., 6., 6.]),
        )
        .unwrap();
        assert!(!map.body_clear(Vec2::ZERO, 0., 0.08));
        assert!((map.step_floor(vec2(2., 0.), 0.1) - 0.12).abs() < 1e-5);

        map.solids.clear();
        assert!(map.body_clear(Vec2::ZERO, 0., 0.08));
        assert_eq!(map.step_floor(vec2(2., 0.), 0.1), 0.);

        map.solids.push(Solid::base(0., 2., 1., 3., 1.));
        assert!(map.body_clear(Vec2::ZERO, 0., 0.08));
        assert!(!map.body_clear(vec2(0., 2.), 0., 0.08));
    }
}

#[cfg(test)]
mod stories {
    use super::*;

    #[test]
    fn support_distinguishes_sills_decks_and_blocked_treads() {
        let slab = Solid::new(vec3(0., 3.7, 0.), vec3(6., 0.2, 6.)).as_deck();
        let p = Vec2::ZERO;
        let low = Solid::base(0., 0., 1., 0.23, 1.);
        assert!(low.as_step().hits(p, 0., 0.22));
        assert!(!low.as_deck().hits(p, 0., 0.22));
        assert!(!slab.hits(p, 0., 0.22));
        assert!(slab.hits(p, 3., 0.22));
        let nav = Routes::within(vec![slab, low.as_deck()], &[], None).unwrap();
        assert_eq!(nav.ceiling_above(p, 0., 0.16), Some(slab.bottom()));
        assert_eq!(nav.ceiling_above(p, 3.8, 0.16), None);
        assert_eq!(nav.support_floor(p, 0., 0.16), low.top());
        assert_eq!(nav.support_floor(p, 3.8, 0.16), slab.top());
        assert!(!nav.line(Vec3::Y, Vec3::Y * 5.));
        let lintel = Solid::new(vec3(0., 1.95, 0.), vec3(1., 0.2, 1.));
        let blocked = Routes::within(vec![low.as_deck(), lintel], &[], None).unwrap();
        assert_eq!(blocked.support_floor(p, 0., 0.16), 0.);
        assert!(!blocked.player(p, 0.));
        assert!(blocked.guest_step(p, 0.).is_none());
    }

    #[test]
    fn long_room_has_distinct_far_corners_and_room_to_route_around_a_wall() {
        let bounds = Some([-26., -24., 26., 24.]);
        let wall = Solid::base(0., -2., 0.5, 3., 43.);
        let nav = Routes::within(vec![wall], &[], bounds).unwrap();
        let a = vec2(-25.5, -23.5);
        let b = vec2(25.5, -23.5);
        assert_eq!(nav.nearest(a), a);
        assert_eq!(nav.nearest(b), b);
        let path = nav.approach(a, b).unwrap();
        assert!(path.iter().any(|p| p.y >= 19.5));
        assert_eq!(path[0], b);
        assert!(Routes::within(vec![], &[], Some([-70., -70., 70., 70.])).is_err());
    }

    #[test]
    fn upstairs_detour_stays_on_support_and_cannot_cross_an_open_well() {
        let mut h = crate::hotel::Hotel::default();
        h.deck(0., 3.85, -3., 6., 0.2, 3.);
        h.deck(0., 3.85, 3., 6., 0.2, 3.);
        let a = vec3(0., 3.85, -3.);
        let b = vec3(0., 3.85, 3.);
        let nav = Routes::within(h.solids, &[], None).unwrap();
        assert!(nav.path_3d(a, b).is_none());
        assert!(nav.path_3d(a, Vec3::ZERO).is_none());
        assert!(nav.straight(a.xz(), b.xz()));
    }
}
