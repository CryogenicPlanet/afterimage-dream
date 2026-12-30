//! One set of metre-space boxes supplies physics, body clearance, sight rays
//! and a half-metre Detour occupancy mesh. The final approach stays sub-cell.
mod shortcuts;
use crate::{
    native::MeshNav,
    portal::{Link, Pair},
};
use anyhow::{Result, ensure};
use glam::{Vec2, Vec3, Vec3Swizzles, vec2, vec3};

#[derive(Debug, Clone, Copy)]
pub struct Solid {
    pub center: Vec3,
    pub size: Vec3,
}
impl Solid {
    pub fn new(center: Vec3, size: Vec3) -> Self {
        Self { center, size }
    }
    pub fn base(x: f32, z: f32, width: f32, height: f32, depth: f32) -> Self {
        Self {
            center: vec3(x, height * 0.5, z),
            size: vec3(width, height, depth),
        }
    }
    // Carpets and shallow thresholds can be stood on.
    pub fn above_floor(&self, y: f32) -> bool {
        self.center.y + self.size.y * 0.5 > y + 0.022
    }
    pub fn hits(&self, p: Vec2, y: f32, r: f32) -> bool {
        if self.center.y - self.size.y * 0.5 >= y + 1.77 || !self.above_floor(y) {
            return false;
        }
        let d = (self.center.xz() - p).abs() - self.size.xz() * 0.5;
        d.max(Vec2::ZERO).length_squared() < r * r
    }
    pub(crate) fn blocks_player(&self, p: Vec2, feet: f32) -> bool {
        self.hits(p, feet, 0.22)
    }
    pub fn crosses(&self, a: Vec3, b: Vec3) -> bool {
        self.hit_fraction(a, b).is_some()
    }
    pub fn hit_fraction(&self, a: Vec3, b: Vec3) -> Option<f32> {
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
        Some(lo)
    }
}
const W: usize = 97;
const H: usize = 69;
fn index(p: Vec2) -> usize {
    let x = (p.x * 2.).round() as i32 + 48;
    let z = (p.y * 2.).round() as i32 + 34;
    z.clamp(0, 68) as usize * W + x.clamp(0, 96) as usize
}
pub fn point(i: usize) -> Vec2 {
    vec2((i % W) as f32 * 0.5 - 24., (i / W) as f32 * 0.5 - 17.)
}

pub struct Routes {
    bounds: [f32; 4],
    pub solids: Vec<Solid>,
    bins: Vec<Vec<usize>>,
    danger: Vec<bool>,
    mask: Vec<u8>,
    island: Vec<usize>,
    nav: MeshNav,
    links: Vec<Link>,
    gates: Vec<shortcuts::Gate>,
}
impl Routes {
    pub fn within(solids: Vec<Solid>, heat: &[Vec3], room: Option<[f32; 4]>) -> Result<Self> {
        Self::linked(solids, heat, room, &[])
    }
    pub fn linked(
        solids: Vec<Solid>,
        heat: &[Vec3],
        room: Option<[f32; 4]>,
        pairs: &[Pair],
    ) -> Result<Self> {
        let links = pairs.iter().flat_map(Pair::links).collect::<Vec<_>>();
        let bounds = room.unwrap_or([-23.75, -16.7, 23.75, 16.7]);
        let mut bins = vec![Vec::new(); W * H];
        for (j, b) in solids.iter().enumerate() {
            let reach = b.size.xz() * 0.5 + Vec2::splat(0.62);
            let min = index(b.center.xz() - reach);
            let max = index(b.center.xz() + reach);
            for z in min / W..=max / W {
                for x in min % W..=max % W {
                    bins[z * W + x].push(j);
                }
            }
        }
        let mut danger = vec![false; W * H];
        for site in heat {
            let i = index(site.xz());
            for z in (i / W).saturating_sub(1)..=(i / W + 1).min(H - 1) {
                for x in (i % W).saturating_sub(1)..=(i % W + 1).min(W - 1) {
                    danger[z * W + x] = true;
                }
            }
        }
        let mask: Vec<_> = (0..W * H)
            .map(|i| {
                let p = point(i);
                (Self::inside(bounds, p)
                    && !danger[i]
                    // Keep snapped starts and Detour edges off both faces.
                    // Real steps still use clear() through the opening.
                    && !links.iter().any(|link| {
                        let d = link.entry;
                        d.distance(p).abs() <= 0.251
                            && (p - d.p).perp_dot(d.normal()).abs() <= d.width * 0.5
                    })
                    && !bins[i].iter().any(|&j| solids[j].hits(p, 0., 0.33))) as u8
            })
            .collect();
        ensure!(mask.contains(&1), "Venue inaccessible");
        let nav = MeshNav::new(&mask, W, H)?;
        // Detour neighbours share an edge. Track each connected component
        // so projection never retries the same disconnected patch.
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
                for n in [k - 1, k + 1, k - W, k + W] {
                    if mask[n] > 0 && island[n] == usize::MAX {
                        island[n] = origin;
                        flood.push(n);
                    }
                }
            }
        }
        let mut result = Self {
            bounds,
            solids,
            bins,
            danger,
            mask,
            island,
            nav,
            links,
            gates: vec![],
        };
        result.index_gates();
        Ok(result)
    }
    fn inside([x, z, x1, z1]: [f32; 4], p: Vec2) -> bool {
        p.x > x && p.x < x1 && p.y > z && p.y < z1
    }
    pub fn player(&self, p: Vec2, feet: f32) -> bool {
        Self::inside(self.bounds, p)
            && !self.bins[index(p)]
                .iter()
                .any(|&i| self.solids[i].blocks_player(p, feet))
    }
    /// Follow the same axis steps as Game::walk, including bends too narrow
    /// for the guest grid. Only compare with the old room if the proposed
    /// layout leaves no route two metres out in any direction.
    pub(crate) fn seals_player_in(&self, from: Vec2, proposed: impl Fn(Vec2) -> bool) -> bool {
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
        remaining < EDGE && remaining < reach(from, |q| self.player(q, 0.))
    }
    pub fn clear(&self, p: Vec2) -> bool {
        let id = index(p);
        Self::inside(self.bounds, p)
            && !self.danger[id]
            && !self.bins[id]
                .iter()
                .any(|&i| self.solids[i].hits(p, 0., 0.33))
    }
    pub(crate) fn direct(&self, from: Vec3, to: Vec3) -> bool {
        !self.links.iter().any(|link| link.interrupts(from, to))
    }
    pub(crate) fn clear_segment(&self, from: Vec3, to: Vec3) -> bool {
        !self.solids.iter().any(|b| b.crosses(from, to))
    }
    pub fn line(&self, from: Vec3, to: Vec3) -> bool {
        self.direct(from, to) && self.clear_segment(from, to)
    }
    pub fn nearest(&self, p: Vec2) -> Vec2 {
        point(self.nearest_id(p))
    }
    fn nearest_id(&self, p: Vec2) -> usize {
        let start = index(p);
        if self.mask[start] == 1 {
            return start;
        }
        (0..self.mask.len())
            .filter(|&i| self.mask[i] == 1)
            .min_by(|&a, &b| {
                p.distance_squared(point(a))
                    .total_cmp(&p.distance_squared(point(b)))
            })
            .unwrap()
    }
    pub(crate) fn straight(&self, a: Vec2, b: Vec2) -> bool {
        !self.crosses_portal(a, b) && self.floor_clear(a, b)
    }
    fn crosses_portal(&self, a: Vec2, b: Vec2) -> bool {
        self.links.iter().any(|link| {
            link.hit(crate::data::xz(a, 0.), crate::data::xz(b, 0.), 0., 1.77)
                .is_some()
        })
    }
    fn floor_clear(&self, a: Vec2, b: Vec2) -> bool {
        let n = (a.distance(b) * 14.).ceil().max(1.) as usize;
        (1..=n).all(|i| self.clear(a.lerp(b, i as f32 / n as f32)))
    }
    pub fn route(&self, from: Vec2, destination: Vec2) -> Option<Vec<Vec2>> {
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
        let a = self.nearest_id(from);
        let b = self.nearest_id(end);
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
                    let Some(mut link) = self.between(point(*i), point(*j), *i, *j) else {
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
            let id = index(q);
            if self.mask[id] == 1
                && !result
                    .iter()
                    .any(|(j, _)| self.island[*j] == self.island[id])
                && self.straight(q, point(id))
            {
                let mut corners = vec![point(id)];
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
            .path(a, b)?
            .into_iter()
            .map(point)
            .collect::<Vec<_>>();
        let mut current = point(a);
        if !pts.iter().all(|&p| {
            let ok = self.straight(current, p);
            current = p;
            ok
        }) {
            pts = self.grid_route(a, b)?;
        }
        if !self.straight(from, pts.first().copied().unwrap_or(end))
            && from.distance_squared(point(a)) > 0.0001
        {
            if self.crosses_portal(from, point(a))
                || (self.clear(from) && !self.floor_clear(from, point(a)))
            {
                return None;
            }
            pts.insert(0, point(a));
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
        let a = self.nearest_id(from);
        let b = self.nearest_id(to);
        let mut path = self.corridor(a, b, avoid)?;
        if !self.straight(from, path.first().copied().unwrap_or(to)) {
            // The snapped cell may be on the opposite face. Reject this
            // sidestep so the caller can request a portal-aware route.
            if self.crosses_portal(from, point(a)) {
                return None;
            }
            path.insert(0, point(a));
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
            self.straight(p, q)
                && avoid.iter().all(|&(center, r)| {
                    let t = ((center - p).dot(d) / d.length_squared().max(1e-6)).clamp(0., 1.);
                    (p + t * d).distance_squared(center) + 1e-7
                        >= (r * r).min(p.distance_squared(center))
                })
        };
        let mut prev = vec![usize::MAX; W * H];
        let mut queue = vec![a];
        let mut offset = 0;
        prev[a] = a;
        while offset < queue.len() && prev[b] == usize::MAX {
            let u = queue[offset];
            offset += 1;
            for v in [
                u + 1,
                u - 1,
                u + W,
                u - W,
                u + W + 1,
                u + W - 1,
                u - W + 1,
                u - W - 1,
            ] {
                if u % W != v % W
                    && u / W != v / W
                    && (self.mask[u / W * W + v % W] == 0 || self.mask[v / W * W + u % W] == 0)
                {
                    continue;
                }
                if self.mask[v] == 0 || prev[v] != usize::MAX || !free(point(u), point(v)) {
                    continue;
                }
                prev[v] = u;
                queue.push(v);
            }
        }
        if prev[b] == usize::MAX {
            return None;
        }
        let mut out = vec![];
        let mut cursor = b;
        while cursor != a {
            out.push(point(cursor));
            cursor = prev[cursor];
        }
        // Smooth a fallback corridor with the same capsule sweep that validates
        // Detour segments. Going from one cell centre to every adjacent centre
        // makes an otherwise straight diagonal look like a staircase.
        out.reverse();
        let mut result = Vec::new();
        let mut anchor = point(a);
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
