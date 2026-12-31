//! Clip a triangulated panel in its own XY plane. The resulting contour
//! drives both reveals, every trim cut and the physics scan lines.
use super::*;
use dream_scenery::{Asset, Part, Vertex};

#[derive(Default)]
pub(in crate::hotel) struct Section {
    pub(super) face: Asset,
    pub(super) rim: Asset,
    pub(super) core: Asset,
    edges: Vec<[Vec2; 2]>,
    backing: Vec<[Vec2; 2]>,
}

fn part(color: u32) -> Part {
    Part {
        material: "stone".into(),
        color: rgb(color),
        roughness: 0.86,
        metal: 0.,
        emission: 0.,
        vertices: vec![],
        indices: vec![],
    }
}

fn triangle(part: &mut Part, a: Vec3, b: Vec3, c: Vec3) {
    facet(part, [a, b, c], [Vec2::ZERO; 3]);
}

fn facet(part: &mut Part, [a, b, c]: [Vec3; 3], uv: [Vec2; 3]) {
    let Some(normal) = (b - a).cross(c - a).try_normalize() else {
        return;
    };
    for (p, uv) in [a, b, c].into_iter().zip(uv) {
        part.indices.push(part.vertices.len() as u32);
        part.vertices.push(Vertex {
            position: p.into(),
            normal: normal.into(),
            uv: uv.into(),
        });
    }
}

#[derive(Clone, Copy)]
struct Sample {
    p: Vec2,
    d: f32,
    damage: f32,
}

// Keep adjacent splits through the same stretcher related. The joints
// in alternating courses are staggered by half a block.
fn course(p: Vec2) -> f32 {
    let row = (p.y / 0.19).floor() as i32;
    let col = (p.x / 0.39 + (row & 1) as f32 * 0.5).floor() as i32;
    hash(((row * 997 + col) as u32) as usize)
}

impl Sample {
    fn new(p: Vec2, hits: &[Cut], legacy: &[Cut]) -> Self {
        let salt = p.x.to_bits().rotate_left(7) ^ p.y.to_bits();
        let grain = hash(salt as usize) - 0.5;
        let joint = course(p) - 0.5;
        let mut d = f32::MAX;
        let mut damage = 0.;
        for c in hits {
            let delta = p - vec2(c.x, c.y);
            let angle = delta.y.atan2(delta.x);
            // Coarse radial fractures and finer aggregate. Each point keeps
            // its own grain across rebuilds and subsequent nearby hits.
            let phase = c.x * 2.14 + c.y * 1.53;
            let ripple = (5. * angle + phase).sin() * 0.051 + (11. * angle + phase).cos() * 0.043;
            let mut gap = delta.length()
                - c.radius
                - c.radius.min(1.7) * (ripple + joint * 0.102 + grain * 0.043);
            // When the blast nearly spans a standing body the last narrow
            // sill crumbles to the slab, instead of leaving a trip wire.
            if c.radius >= 1. && c.y - c.radius < 0.09 && delta.x.abs() < 0.48 && p.y < c.y {
                gap = gap.min(delta.x.abs() - 0.48);
            }
            if gap < d {
                d = gap;
                damage = (c.radius * 0.86).min(1.);
            }
        }
        for c in legacy {
            let gap = p.distance(vec2(c.x, c.y)) - c.radius;
            if gap < d {
                d = gap;
                damage = 0.;
            }
        }
        Self {
            p,
            damage,
            d: if d.abs() < 1e-5 { 1e-5 } else { d },
        }
    }
    fn edge(self, b: Self) -> Self {
        // Always interpolate from the same endpoint, even on the back face.
        let (inside, outside) = if self.d > 0. { (self, b) } else { (b, self) };
        // Keep a shared x or y boundary bit-exact. Weighted lerp can
        // round it away from the panel edge and leave an open contour.
        let t = inside.d / (inside.d - outside.d);
        let q = inside.p + (outside.p - inside.p) * t;
        Self {
            p: q,
            d: 0.,
            damage: inside.damage,
        }
    }

    // The painted skin peels farther than the stone. Cut back into the
    // material on either face, never out across the through-opening.
    fn face(self, half: f32, sign: f32) -> Vec3 {
        let stone = course(self.p);
        let seed = self.p.x.to_bits().rotate_left(15) ^ self.p.y.to_bits();
        let grain = hash(seed as usize + usize::from(sign < 0.));
        let width = self.damage * (0.09 + 0.24 * stone);
        let loss = if width > 0. && self.d < width {
            let t = 1. - self.d / width;
            (0.06 + 0.22 * t + 0.19 * grain) * self.damage
        } else {
            0.
        };
        self.p.extend(half * sign * (1. - loss))
    }
}

// Keep only components with a structural attachment. A free-standing screen
// can rest on its foot, but cannot hang from the empty space over its head.
fn support(grid: &mut [Sample], nx: usize, free: bool) {
    let mut held = vec![false; grid.len()];
    let mut queue = vec![];
    for (i, v) in grid.iter().enumerate() {
        let end = i % nx == 0 || i % nx == nx - 1 || i + nx >= grid.len();
        if (i < nx || (!free && end)) && v.d > 0. {
            held[i] = true;
            queue.push(i);
        }
    }
    while let Some(i) = queue.pop() {
        let x = i % nx;
        // Use the same diagonal as the two triangles in each cell.
        for (valid, j) in [
            (x > 0, i.wrapping_sub(1)),
            (x + 1 < nx, i + 1),
            (i >= nx, i.wrapping_sub(nx)),
            (i + nx < grid.len(), i + nx),
            (x > 0 && i >= nx, i.wrapping_sub(nx + 1)),
            (x + 1 < nx && i + nx < grid.len(), i + nx + 1),
        ] {
            if valid && !held[j] && grid[j].d > 0. {
                queue.push(j);
                held[j] = true;
            }
        }
    }
    for (v, attached) in grid.iter_mut().zip(held) {
        if !attached {
            v.d = -v.d.abs();
        }
    }
}

// Broken plates and granules settle against the base on both sides. Keep
// everything below the same 22 mm step that navigation allows for a rug.
// Free-standing props can be moved or lifted, so carry no floor debris.
fn rubble(chips: &mut [Part], cut: &Cut, size: Vec3) {
    let seed = (cut.x.to_bits() ^ cut.y.to_bits().rotate_left(6)) as usize;
    let span = cut.radius.min(size.x);
    let heel = (span * span - cut.y * cut.y).max(0.).sqrt();
    let count = (span * 121.).min(340.) as usize;
    let scale = (span * 1.35).min(1.);
    for i in 0..count {
        let h = |j: usize| hash(seed + i * 31 + j);
        let side = if i % 2 == 0 { 1. } else { -1. };
        let scatter = h(7).powi(2);
        let scattered = i % 4 < 2;
        let x = cut.x
            + if scattered {
                (2. * h(1) - 1.) * span * 1.08
            } else {
                heel * if h(2) > 0.5 { 1. } else { -1. } + (h(1) - 0.5) * span * 0.48
            };
        let radius = (0.012 + 0.165 * h(3).powi(2)) * (1. - 0.61 * scatter) * scale;
        if x.abs() + radius > size.x * 0.5 {
            continue;
        }
        let z = size.z * 0.5 + 0.046 + scatter * span * (0.32 + 0.43 * h(4));
        let p = vec3(x, 0., z * side);
        let height = (radius * 0.43).min(0.016 + 0.005 * h(6));
        let twist = h(5) * TAU;
        let axis = radial(twist);
        let across = radial(twist + FRAC_PI_2) * 0.62;
        let ring = |j: usize| {
            let a = (j % 5) as f32 * TAU / 5.;
            let offset = axis * a.sin() + across * a.cos();
            let edge = offset * radius * (0.54 + 0.46 * h(8 + j % 5));
            [
                p + edge,
                p + edge * 0.74 + Vec3::Y * height * (0.61 + 0.36 * h(14 + j % 5)),
            ]
        };
        let color = (h(20) * 5.99) as usize;
        let apex = p + Vec3::Y * height;
        for j in 0..5 {
            let [a, b] = ring(j);
            let [d, c] = ring(j + 1);
            triangle(&mut chips[color], apex, c, b);
            triangle(&mut chips[5], a, b, c);
            triangle(&mut chips[4], a, c, d);
        }
    }
}

// Wedge-shaped fractures propagate away from an exposed chip. Stop the
// hairline at the next break, even where two holes almost meet.
fn cracks(chips: &mut [Part], edges: &[[Vec2; 2]], half: f32, lo: Vec2, hi: Vec2) {
    let mut left = 64;
    for &[a, b] in edges {
        let seed = (a.x.to_bits() ^ a.y.to_bits().rotate_left(5)) as usize;
        if hash(seed) > 0.25 || left == 0 || (0..2).any(|i| a[i] == lo[i] || a[i] == hi[i]) {
            continue;
        }
        let Some(dir) = (a - b).perp().try_normalize() else {
            continue;
        };
        let mut p = (a + b) * 0.5;
        let length = 0.14 + 0.59 * hash(seed + 17);
        let steps = 3 + (hash(seed + 15) * 4.) as usize;
        let normal = dir.perp();
        for i in 0..steps {
            let q =
                p + (dir + normal * (hash(seed + 21 + i) - 0.5) * 1.27) * (length / steps as f32);
            if ![q, (q + p) * 0.5].iter().all(|v| {
                Section::spans(edges, 0, v.y)
                    .into_iter()
                    .any(|[l, r]| l < v.x && v.x < r)
            }) {
                break;
            }
            let width = 0.019 * (1. - i as f32 / steps as f32);
            for sign in [-1., 1.] {
                let edge = |q: Vec2, h: f32| q.extend(sign * (half + h));
                let start = edge(p - normal * width * sign, 0.0006);
                let lip = edge(p + normal * width * sign, 0.0006);
                let mid = edge(p, 0.004);
                let end = edge(q, 0.001);
                triangle(&mut chips[6], start, end, mid);
                triangle(&mut chips[3], mid, end, lip);
            }
            p = q;
        }
        left -= 1;
    }
}

impl Section {
    pub(super) fn new(size: Vec3, hits: &[Cut], legacy: &[Cut], free: bool) -> Self {
        let mut out = Self::default();
        let mut panel = part(0xffffff);
        let mut core = part(0xffffff);
        let mut chips = [
            0xae856a, 0xd3bfa7, 0x8e5242, 0x867261, 0x55433b, 0x362c2d, 0x100f14,
        ]
        .map(part);
        let half = size.z * 0.5;
        let lo = vec2(-size.x * 0.5, 0.);
        let hi = vec2(size.x * 0.5, size.y);
        // No tessellation needed beyond the damage. Keep grid spacing
        // stable when overlapping craters are cut in the same panel.
        let axis = |axis: usize| {
            let steps = (size[axis] / 0.085).ceil() as usize;
            let mut points = vec![lo[axis], hi[axis]];
            for c in hits.iter().chain(legacy) {
                let center = [c.x, c.y][axis];
                let reach = 1.21 * c.radius + (0.61 * c.radius).clamp(0.20, 0.60);
                for i in 1..steps {
                    let v = lo[axis] + size[axis] * (i as f32 / steps as f32);
                    if (v - center).abs() <= reach {
                        points.push(v);
                    }
                }
                if c.radius < 0.22 {
                    for i in -2..=2 {
                        let v = center + (i as f32) * c.radius * 0.5;
                        if lo[axis] + 1e-5 < v && v < hi[axis] - 1e-5 {
                            points.push(v);
                        }
                    }
                }
            }
            points.sort_unstable_by(f32::total_cmp);
            points.dedup_by(|a, b| (*a - *b).abs() < 1e-5);
            points
        };
        let xs = axis(0);
        let ys = axis(1);
        let nx = xs.len();
        let mut grid = Vec::new();
        let jitter = |ticks: &[f32], i: usize, salt: usize| {
            if i == 0 || i + 1 == ticks.len() {
                return ticks[i];
            }
            let gap = (ticks[i] - ticks[i - 1]).min(ticks[i + 1] - ticks[i]);
            ticks[i] + gap * (hash(salt) - 0.5) * 0.46
        };
        for (y, &v) in ys.iter().enumerate() {
            for (x, &u) in xs.iter().enumerate() {
                let salt = (u.to_bits().rotate_left(9) ^ v.to_bits()) as usize;
                let p = vec2(jitter(&xs, x, salt), jitter(&ys, y, salt + 17));
                grid.push(Sample::new(p, hits, legacy));
            }
        }
        support(&mut grid, nx, free);
        for y in 1..ys.len() {
            for x in 1..nx {
                let i = y * nx + x;
                let [a, b, c, d] = [i - nx - 1, i - nx, i, i - 1].map(|j| grid[j]);
                for corners in [[a, b, c], [a, c, d]] {
                    let mut polygon = [a; 4];
                    let mut count = 0;
                    for j in 0..3 {
                        let a = corners[j];
                        let b = corners[(j + 1) % 3];
                        if a.d > 0. {
                            polygon[count] = a;
                            count += 1;
                        }
                        if (a.d > 0.) != (b.d > 0.) {
                            polygon[count] = a.edge(b);
                            count += 1;
                        }
                    }
                    if count == 0 {
                        continue;
                    }
                    let poly = &polygon[..count];
                    let front = polygon.map(|v| v.face(half, 1.));
                    let back = polygon.map(|v| v.face(half, -1.));
                    let chipped = front[..count].iter().any(|p| p.z < half);
                    // Interpolate distance over the bevel, including where a
                    // fresh fracture runs into an older garage aperture.
                    let exposed = chipped || poly.iter().any(|v| v.d < 0.59 * v.damage);
                    let face = if exposed { &mut core } else { &mut panel };
                    let uv = polygon.map(|v| vec2(v.d, v.damage));
                    for j in 2..count {
                        facet(
                            face,
                            [front[0], front[j - 1], front[j]],
                            [uv[0], uv[j - 1], uv[j]],
                        );
                        facet(
                            face,
                            [back[0], back[j], back[j - 1]],
                            [uv[0], uv[j], uv[j - 1]],
                        );
                    }
                    for j in 0..count {
                        let k = (j + 1) % count;
                        let (u, v) = (poly[j], poly[k]);
                        let broken = u.d == 0. && v.d == 0.;
                        let outer = (0..2)
                            .any(|k| u.p[k] == v.p[k] && (u.p[k] == lo[k] || u.p[k] == hi[k]));
                        if front[j].z == half && front[k].z == half && chipped != (outer || broken)
                        {
                            out.backing.push([u.p, v.p]);
                        }
                        if !broken && !outer {
                            continue;
                        }
                        out.edges.push([u.p, v.p]);
                        let wall = if broken && (u.damage > 0. || v.damage > 0.) {
                            &mut core
                        } else {
                            &mut panel
                        };
                        facet(wall, [front[j], back[j], back[k]], [uv[j], uv[j], uv[k]]);
                        facet(wall, [front[j], back[k], front[k]], [uv[j], uv[k], uv[k]]);
                    }
                }
            }
        }
        cracks(&mut chips, &out.backing, half, lo, hi);
        if !free {
            for c in hits {
                rubble(&mut chips, c, size);
            }
        }
        if !panel.indices.is_empty() {
            out.face.parts.push(panel);
        }
        if !core.indices.is_empty() {
            out.core.parts.push(core);
        }
        out.rim
            .parts
            .extend(chips.into_iter().filter(|p| !p.indices.is_empty()));
        out.colliders(size, hits);
        out
    }

    // Crossings on a half-open interval count a shared vertex exactly once.
    fn spans(edges: &[[Vec2; 2]], along: usize, at: f32) -> Vec<[f32; 2]> {
        let k = 1 - along;
        let mut ends = vec![];
        for &[a, b] in edges {
            if (a[k] <= at) != (b[k] <= at) {
                ends.push(a[along] + (b[along] - a[along]) * ((at - a[k]) / (b[k] - a[k])));
            }
        }
        ends.sort_unstable_by(f32::total_cmp);
        debug_assert_eq!(ends.len() % 2, 0);
        ends.as_chunks::<2>().0.to_vec()
    }
    fn colliders(&mut self, size: Vec3, hits: &[Cut]) {
        let n = (size.y / 0.045).ceil() as usize;
        let step = size.y / n as f32;
        let mut rows = (0..=n).map(|i| i as f32 * step).collect::<Vec<_>>();
        // A small world-space hit can be narrower than a scanline on
        // a scaled prop. Refine just those rows, preserving the budget.
        for c in hits.iter().filter(|c| c.radius < step * 1.5) {
            for i in -2..=2 {
                let y = c.y + i as f32 * c.radius * 0.5;
                if 0.001 < y && y < size.y - 0.001 {
                    rows.push(y);
                }
            }
        }
        rows.sort_unstable_by(f32::total_cmp);
        rows.dedup_by(|a, b| (*a - *b).abs() < 0.001);
        let mut prior = Vec::<usize>::new();
        for &[lo, hi] in rows.array_windows() {
            let step = hi - lo;
            let y = (lo + hi) * 0.5;
            let mut current = vec![];
            for [a, b] in Self::spans(&self.edges, 0, y) {
                let (x, w) = (0.5 * (a + b), b - a);
                if w < 0.001 {
                    continue;
                }
                let boxes = &mut self.face.boxes;
                if let Some(&j) = prior.iter().find(|&&j| {
                    (boxes[j][0] - x).abs() < 0.0001 && (boxes[j][3] - w).abs() < 0.0001
                }) {
                    boxes[j][1] += step * 0.5;
                    boxes[j][4] += step;
                    current.push(j);
                } else {
                    current.push(boxes.len());
                    boxes.push([x, y, 0., w, step, size.z]);
                }
            }
            prior = current;
        }
    }
    /// Project every break crossing the full width of a rail onto its
    /// centreline. Split instead of stretching the rail across the opening.
    pub(in crate::hotel) fn trim(&self, p: Vec3, size: Vec3, mut piece: impl FnMut(Vec3, Vec3)) {
        let axis = usize::from(size.y > size.x);
        let cross = 1 - axis;
        let mut runs = Self::spans(&self.backing, axis, p[cross]);
        let half = size * 0.5;
        let low = p[cross] - half[cross];
        let high = p[cross] + half[cross];
        for &[a, b] in &self.backing {
            if a[cross].min(b[cross]) >= high || a[cross].max(b[cross]) <= low {
                continue;
            }
            let range = (a[cross] - b[cross]).abs();
            let (a, b) = if a[cross] < b[cross] { (a, b) } else { (b, a) };
            let project =
                |u: f32| a[axis] + (b[axis] - a[axis]) * ((u - a[cross]) / range).clamp(0., 1.);
            let (u, v) = if range > 0.00001 {
                (project(low), project(high))
            } else {
                (a[axis], b[axis])
            };
            let (left, right) = (u.min(v) - 0.003, u.max(v) + 0.003);
            let mut extra = vec![];
            for span in &mut runs {
                let [a, b] = *span;
                if left >= b || right <= a {
                    continue;
                }
                if right < b {
                    extra.push([right, b]);
                }
                span[1] = left;
            }
            runs.extend(extra);
        }
        for [a, b] in runs {
            let lo = a.max(p[axis] - half[axis]);
            let hi = b.min(p[axis] + half[axis]);
            if hi - lo < 0.027 {
                continue;
            }
            let mut q = p;
            let mut s = size;
            q[axis] = (lo + hi) * 0.5;
            s[axis] = hi - lo;
            piece(q, s);
        }
    }
    /// Whether the wall behind a tall thing is whole, so that it can hang there.
    pub(in crate::hotel) fn supports(&self, at: Vec2, size: Vec2) -> bool {
        let mut held = false;
        self.trim(at.extend(0.), size.extend(0.), |_, piece| {
            held |= piece.y > size.y - 0.001
        });
        held
    }
}

#[test]
fn a_cut_at_the_panel_end_keeps_both_contours_closed() {
    let size = vec3(6.94, 5.3, 0.32);
    let hit = Cut {
        x: -2.6545062,
        y: 0.2377043,
        radius: 0.95170176,
    };
    let section = Section::new(size, &[hit], &[], false);
    for contour in [section.edges, section.backing] {
        let mut odd = std::collections::BTreeSet::new();
        for v in contour.into_iter().flatten() {
            let key = (v.x.to_bits(), v.y.to_bits());
            if !odd.insert(key) {
                odd.remove(&key);
            }
        }
        assert!(odd.is_empty(), "open panel contour at {odd:?}");
    }
}

#[test]
fn the_smallest_hit_remains_visible_on_a_wall_at_eight_times_scale() {
    let cut = Cut {
        x: 0.23,
        y: 0.1794,
        radius: 0.01,
    };
    let section = Section::new(
        vec3(3.08, 3.05, 0.32),
        std::slice::from_ref(&cut),
        &[],
        true,
    );
    let blocked = |y: f32| {
        section.face.boxes.iter().any(|&[x, center, _, w, h, _]| {
            (x - cut.x).abs() <= w * 0.5 && (center - y).abs() <= h * 0.5
        })
    };
    assert!(!blocked(cut.y));
    assert!(blocked(cut.y + 0.025));
}

#[test]
fn spall_has_a_recessed_core_and_no_blocking_rubble() {
    let size = vec3(6.14, 4.55, 0.32);
    let hit = Cut {
        x: -0.53,
        y: 1.2,
        radius: 2.46,
    };
    let section = Section::new(size, &[hit], &[], false);
    // There must be solid material joining the two faces, through the
    // full depth of the surviving core, not just two parallel sheets.
    let mut reveals = 0;
    let mut bevels = 0;
    for triangle in section
        .core
        .parts
        .iter()
        .flat_map(|p| p.vertices.as_chunks::<3>().0)
    {
        let z = |i: usize| triangle[i].position[2];
        let lo = z(0).min(z(1)).min(z(2));
        let hi = z(0).max(z(1)).max(z(2));
        if lo < -0.08 && hi > 0.08 {
            reveals += 1;
            assert!(triangle.iter().all(|v| v.uv[0] == 0.));
        } else if hi - lo > 0.015 {
            bevels += 1;
        }
    }
    assert!(reveals > 100 && bevels > 100, "{reveals}, {bevels}");
    let mut rubble = [0; 2];
    for v in section.rim.parts.iter().flat_map(|p| &p.vertices) {
        let [x, y, z] = v.position;
        assert!(Vec3::from(v.position).is_finite());
        if z.abs() > 0.17 {
            assert!((0.0..=0.022).contains(&y));
            if y > 0.0 && (x + 0.53).abs() < 1.65 {
                rubble[usize::from(z > 0.)] += 1;
            }
        }
    }
    assert!(rubble.iter().all(|&n| n > 100), "{rubble:?}");
}

#[test]
fn the_reveal_closes_both_faces_even_where_an_older_cut_intersects_it() {
    let cut = |x, y, radius| Cut { x, y, radius };
    for holes in [
        vec![cut(-0.53, 1.2, 2.46)],
        vec![cut(-2.74, 1.32, 1.1), cut(-1.21, 0.85, 0.75)],
    ] {
        let section = Section::new(
            vec3(6.14, 4.55, 0.32),
            &holes,
            &[cut(-1.0, 1.48, 0.42)],
            false,
        );
        // Apart from the separate loose chips, each triangle edge needs an
        // exact mate with the opposite winding, even across material splits.
        let mut pairs = std::collections::HashMap::new();
        for part in section.face.parts.iter().chain(&section.core.parts) {
            for tri in part.vertices.as_chunks::<3>().0 {
                for i in 0..3 {
                    let a = tri[i].position.map(f32::to_bits);
                    let b = tri[(i + 1) % 3].position.map(f32::to_bits);
                    pairs.entry((a.min(b), a.max(b))).or_insert([0; 2])[usize::from(a < b)] += 1;
                }
            }
        }
        assert!(!pairs.is_empty());
        assert!(pairs.values().all(|v| *v == [1, 1]));
    }
}
