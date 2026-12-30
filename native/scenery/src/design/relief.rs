//! Through-cut plates. All loops keep solid material on the left. The same
//! boundary drives caps, bevels, exposed edges and occupied intervals.
use super::{BOUNDS, Finish, Model, SEGMENTS, V, length};
use glam::DVec2 as P;

type Edge = (usize, usize);
// At the limits the two caps use at most 222 × 12 triangles, and
// both bevels plus the walls use 192 × 28. Total ≤8,040 per copy.
const MAX_POINTS: usize = 192;
const MAX_HOLES: usize = 16;
// Reject features closer than 50 microns before quantising to render vertices.
const GAP: f64 = 0.00005;

pub(super) struct Relief {
    rims: Vec<Rim>,
    points: Vec<P>,
    cap: Vec<P>,
    faces: Vec<[usize; 3]>,
    half: f32,
    bevel: f32,
    edges: Vec<Edge>,
    sweeps: Vec<(P, Vec<Rect>)>,
}

struct Rim {
    indices: Vec<usize>,
    wrap: bool,
}

fn inside(p: P, edges: &[Edge], points: &[P]) -> bool {
    let mut odd = false;
    for &(i, j) in edges {
        let (a, b) = (points[i], points[j]);
        if (a.y > p.y) != (b.y > p.y) && (b - a).perp_dot(p - a) * (b.y - a.y) > 0. {
            odd = !odd;
        }
    }
    odd
}

fn intersects(a: P, b: P, c: P, d: P) -> bool {
    if a.max(b).cmplt(c.min(d)).any() || c.max(d).cmplt(a.min(b)).any() {
        return false;
    }
    let spans = |u: P, v: P, x: P, y: P| (v - u).perp_dot(x - u) * (v - u).perp_dot(y - u) <= 0.;
    spans(a, b, c, d) && spans(c, d, a, b)
}

fn near(p: P, a: P, b: P, gap: f64) -> bool {
    let d = b - a;
    let s = ((p - a).dot(d) / d.length_squared()).clamp(0., 1.);
    (p - a - s * d).length_squared() < gap * gap
}

impl Relief {
    pub(super) fn new(
        outline: &[[f32; 2]],
        holes: &[Vec<[f32; 2]>],
        thickness: f32,
        bevel: f32,
    ) -> Result<Self, &'static str> {
        if !length(thickness) || !(0.0..=1.).contains(&bevel) {
            return Err("Use extrusion thickness .002–6 and bevel 0–1 metres");
        }
        if holes.len() > MAX_HOLES
            || outline.len() + holes.iter().map(Vec::len).sum::<usize>() > MAX_POINTS
        {
            return Err("Use at most 16 holes and 192 XY points per extrusion");
        }

        let mut points = vec![];
        let mut edge = vec![];
        let mut ranges = vec![];
        for (index, ring) in std::iter::once(outline)
            .chain(holes.iter().map(Vec::as_slice))
            .enumerate()
        {
            let start = points.len();
            for &[x, y] in ring {
                if !(x.abs() <= BOUNDS && y.abs() <= BOUNDS) {
                    return Err("Use finite local XY coordinates within ±7 metres");
                }
                points.push(P::new(x as f64, y as f64));
            }
            let end = points.len();
            if end - start > 3 && points[start].distance(points[end - 1]) <= 1e-6 {
                points.pop();
            }
            let end = points.len();
            if end - start < 3 {
                return Err("Each outline and hole needs at least three XY points");
            }
            edge.extend((start..end).map(|i| (i, if i + 1 == end { start } else { i + 1 })));
            let area = edge[start..end]
                .iter()
                .map(|&(i, j)| points[i].perp_dot(points[j]))
                .sum::<f64>();
            if area.abs() < GAP * GAP {
                return Err("Extrusion loop has no area");
            }
            let outer = index == 0;
            if (area > 0.) != outer {
                points[start..end].reverse();
            }
            ranges.push(start..end);
        }
        for &(i, j) in &edge {
            let (a, b) = (points[i], points[j]);
            if a.distance(b) < GAP {
                return Err("Separate adjacent extrusion points");
            }
            for &(k, l) in &edge {
                if k != i && k != j && near(points[k], a, b, GAP) {
                    return Err("Separate extrusion edges and avoid doubling back");
                }
                if k > i && j != k && l != i && intersects(a, b, points[k], points[l]) {
                    return Err("Extrusion outlines and holes cannot cross");
                }
            }
        }
        for hole in &ranges[1..] {
            for ring in &ranges {
                if ring != hole
                    && inside(points[hole.start], &edge[ring.clone()], &points) != (ring.start == 0)
                {
                    return Err("Place disjoint holes strictly inside the outline without nesting");
                }
            }
        }
        let (mut cap, bevel) = inset(&points, &edge, bevel.min(thickness * 0.45) as f64);
        let faces = triangulate(&mut cap, &edge, holes.len())
            .ok_or("Separate narrow or overlapping extrusion features")?;
        // Share normals along sampled curves. Split the strip at sharp
        // corners so a rectangular cut still has four distinct walls.
        let mut rims = Vec::new();
        for range in ranges {
            let n = range.len();
            let index = |i: usize| range.start + i % n;
            let tangent = |i| (points[index(i + 1)] - points[index(i)]).normalize();
            let sharp = |i| tangent(i + n - 1).dot(tangent(i)) < 35_f64.to_radians().cos();
            let first = (0..n).find(|&i| sharp(i));
            let mut start = first.unwrap_or(0);
            let end = start + n;
            for i in start + 1..=end {
                if i == end || sharp(i) {
                    rims.push(Rim {
                        indices: (start..=i).map(index).collect(),
                        wrap: first.is_none(),
                    });
                    start = i;
                }
            }
        }
        Ok(Self {
            rims,
            points,
            cap,
            faces,
            half: thickness * 0.5,
            bevel: bevel as f32,
            edges: edge,
            sweeps: Vec::new(),
        })
    }

    pub(super) fn draw(&self, model: &mut Model, paint: Finish) {
        // The model batcher emits rectangular grids. Split each triangle
        // into three quads around its centroid and share exact edge midpoints
        // with both neighbours, including the strips around the cutouts.
        for &[a, b, c] in &self.faces {
            let p = [a, b, c].map(|i| self.cap[i]);
            let center = (p[0] + p[1] + p[2]) / 3.;
            for i in 0..3 {
                let mid = |j: usize| (p[i] + p[j % 3]) * 0.5;
                for (z, forward) in [(self.half, true), (-self.half, false)] {
                    let mut corners = [p[i], mid(i + 1), mid(i + 2), center];
                    if !forward {
                        corners.swap(1, 2);
                    }
                    model.mapped(paint, 1, 1, false, |u, v| {
                        let xy = corners[u as usize + 2 * v as usize].as_vec2();
                        (xy.extend(z), xy.to_array())
                    });
                }
            }
        }
        let n = if self.bevel > 0. { 3 } else { 0 };
        let rows = 2 * n + 1;
        // The far mesh needs the same rim samples as its two caps.
        let distant = std::mem::take(&mut model.distant);
        for rim in &self.rims {
            let cols = (rim.indices.len() - 1) * 2;
            model.mapped(paint, cols, rows, rim.wrap, |u, v| {
                let x = (u * cols as f32).round() as usize;
                let sample = |p: &[P]| {
                    let a = p[rim.indices[x / 2]];
                    if x % 2 == 0 {
                        a
                    } else {
                        (a + p[rim.indices[x / 2 + 1]]) * 0.5
                    }
                };
                let outer = sample(&self.points);
                let cap = sample(&self.cap);
                let row = (v * rows as f32).round() as usize;
                let side = if row > n { 1. } else { -1. };
                let k = row.min(rows - row);
                let (xy, z) = if k == 0 {
                    (cap, self.half)
                } else if k == n {
                    (outer, self.half - self.bevel)
                } else {
                    let angle = std::f64::consts::FRAC_PI_2 * k as f64 / n as f64;
                    (
                        cap.lerp(outer, angle.sin()),
                        self.half - self.bevel * (1. - angle.cos() as f32),
                    )
                };
                (xy.as_vec2().extend(z * side), [u, v])
            });
        }
        model.distant = distant;
    }

    pub(super) fn boxes(&mut self, project: impl Fn(V) -> V, mut emit: impl FnMut(V, V)) {
        // Sweep along world height, or world Z for a plate laid flat.
        // Projecting an already boxed diagonal can fill the whole opening.
        let origin = project(V::ZERO);
        let (u, v) = (project(V::X) - origin, project(V::Y) - origin);
        let height = P::new(v.y as f64, u.y as f64);
        let depth = P::new(v.z as f64, u.z as f64);
        let axis = if height.length_squared() < 0.5 * depth.length_squared() {
            depth
        } else {
            height
        };
        let axis = axis.try_normalize().unwrap_or(P::X);
        // Radial copies can share a sweep if the axes agree up to a
        // quarter turn. Project its boxes anew in each copy's own frame.
        let index = self
            .sweeps
            .iter()
            .position(|&(v, _)| v.perp_dot(axis).abs() < 1e-5 || v.dot(axis).abs() < 1e-5)
            .unwrap_or_else(|| {
                let planar = self
                    .points
                    .iter()
                    .map(|&p| axis.rotate(p))
                    .collect::<Vec<_>>();
                self.sweeps.push((axis, coverage(&planar, &self.edges)));
                self.sweeps.len() - 1
            });
        let (axis, ref cells) = self.sweeps[index];
        for &Rect(a, b) in cells {
            let mut min = V::splat(f32::INFINITY);
            let mut max = -min;
            for point in [a, P::new(a.x, b.y), b, P::new(b.x, a.y)] {
                let p = P::new(point.dot(axis), axis.perp_dot(point));
                for z in [-self.half, self.half] {
                    let p = project(p.as_vec2().extend(z));
                    min = min.min(p);
                    max = max.max(p);
                }
            }
            emit(min, max);
        }
    }
}

// Move each edge into the material at unit speed. The intersection of its
// two shifted lines gives a corner's velocity. Stop short of the first edge
// collapse or moving corner touching another edge, even across two loops.
fn inset(points: &[P], edge: &[Edge], mut radius: f64) -> (Vec<P>, f64) {
    if radius == 0. {
        return (points.to_vec(), 0.);
    }
    let mut motion = vec![P::ZERO; points.len()];
    for &(i, j) in edge {
        let normal = (points[j] - points[i]).normalize().perp();
        motion[i] += normal;
        motion[j] += normal;
    }
    for m in &mut motion {
        // A near reversal would need an unbounded mitre.
        if m.length_squared() < 1e-12 {
            return (points.to_vec(), 0.);
        }
        *m *= 2. / m.length_squared();
    }
    for &(i, j) in edge {
        let delta = points[j] - points[i];
        let dir = delta.normalize();
        let shrink = dir.dot(motion[i] - motion[j]);
        if shrink > 0. {
            radius = radius.min(0.8 * delta.length() / shrink);
        }
        for k in 0..points.len() {
            if k == i || k == j {
                continue;
            }
            let v = motion[k] - motion[i];
            let p = points[k] - points[i];
            let speed = dir.perp_dot(v);
            if speed == 0. {
                continue;
            }
            let t = -dir.perp_dot(p) / speed;
            if t > 0. && 0.8 * t < radius {
                let x = dir.dot(p + t * v);
                if x >= -GAP && x <= delta.length() - t * shrink + GAP {
                    radius = 0.8 * t;
                }
            }
        }
    }
    if radius < GAP {
        return (points.to_vec(), 0.);
    }
    (
        points
            .iter()
            .zip(motion)
            .map(|(&p, m)| p + radius * m)
            .collect(),
        radius,
    )
}

// Complete a planar graph in the material without slits or duplicate
// bridge vertices. At n <= 192 there are at most 18,336 candidates.
fn triangulate(p: &mut Vec<P>, perimeter: &[Edge], holes: usize) -> Option<Vec<[usize; 3]>> {
    let n = p.len();
    // Use a fast fan if the centre can see every directed edge.
    if holes == 0 {
        let centre = p.iter().sum::<P>() / n as f64;
        if perimeter
            .iter()
            .all(|&(i, j)| (p[j] - p[i]).normalize().perp_dot(centre - p[i]) > GAP)
        {
            p.push(centre);
            return Some(perimeter.iter().map(|&(i, j)| [i, j, n]).collect());
        }
    }
    // Prefer short chords that meet the boundary at a good angle.
    // Merely taking the shortest can cut a shallow ear off a fine curve,
    // stranding samples too close to collinear to form a reliable face.
    let mut tangents = vec![[P::ZERO; 2]; n];
    for &(i, j) in perimeter {
        let t = (p[j] - p[i]).normalize();
        tangents[i][0] = t;
        tangents[j][1] = t;
    }
    let mut edges = perimeter.to_vec();
    let mut chords = vec![];
    for i in 0..n {
        for j in i + 1..n {
            if perimeter[i].1 != j && perimeter[j].1 != i {
                let d = p[j] - p[i];
                let transverse = tangents[i]
                    .iter()
                    .chain(&tangents[j])
                    .map(|t| t.perp_dot(d).abs())
                    .fold(f64::INFINITY, f64::min);
                // Length / sine of the narrowest angle at either end.
                chords.push((i, j, d.length_squared() / transverse.max(1e-12)));
            }
        }
    }
    chords.sort_unstable_by(|a, b| a.2.total_cmp(&b.2));
    let target = 2 * n + 3 * holes - 3;
    for (i, j, _) in chords {
        if edges.len() == target {
            break;
        }
        let (a, b) = (p[i], p[j]);
        if edges
            .iter()
            .any(|&(k, l)| k != i && k != j && l != i && l != j && intersects(a, b, p[k], p[l]))
            || !inside((a + b) * 0.5, perimeter, p)
            || p.iter()
                .enumerate()
                .any(|(k, &c)| k != i && k != j && near(c, a, b, GAP * 0.25))
        {
            continue;
        }
        edges.push((i, j));
    }
    if edges.len() != target {
        return None;
    }
    // Adjacent rays bound a triangle unless the first ray goes backwards
    // along a boundary. Emit each face once, at its lowest numbered vertex.
    let mut fan = vec![vec![]; n];
    for &(i, j) in &edges {
        fan[i].push(j);
        fan[j].push(i);
    }
    let mut faces = vec![];
    for (i, rays) in fan.iter_mut().enumerate() {
        let angle = |j: usize| (p[j] - p[i]).to_angle();
        rays.sort_unstable_by(|&a, &b| angle(a).total_cmp(&angle(b)));
        for r in 0..rays.len() {
            let j = rays[r];
            let k = rays[(r + 1) % rays.len()];
            if j > i && k > i && perimeter[j].1 != i {
                if (p[j] - p[i]).perp_dot(p[k] - p[i]) <= 0. {
                    return None;
                }
                faces.push([i, j, k]);
            }
        }
    }
    (faces.len() == n + 2 * holes - 2).then_some(faces)
}

#[derive(Clone, Copy)]
struct Rect(P, P);

impl Rect {
    fn union(self, other: Self) -> Self {
        Self(self.0.min(other.0), self.1.max(other.1))
    }
    fn area(self) -> f64 {
        let d = self.1 - self.0;
        d.x * d.y
    }
    fn add(self, cells: &mut Vec<Rect>) {
        if let Some(prev) = cells
            .iter_mut()
            .rev()
            .find(|r| r.0.x == self.0.x && r.1.x == self.1.x && r.1.y == self.0.y)
        {
            prev.1.y = self.1.y;
            return;
        }
        cells.push(self);
        if cells.len() <= SEGMENTS {
            return;
        }
        let mut best = (f64::INFINITY, 0, 0);
        for i in 0..cells.len() {
            for j in i + 1..cells.len() {
                let (a, b) = (cells[i], cells[j]);
                let cost = a.union(b).area() - a.area() - b.area();
                if cost < best.0 {
                    best = (cost, i, j);
                }
            }
        }
        let (_, i, j) = best;
        cells[i] = cells[i].union(cells.swap_remove(j));
    }
}

// No edge changes order between consecutive vertex heights. Enclose each
// filled trapezoid separately. If there are more than 32, merge the pair
// adding the least empty area. The bounds stay conservative at either LOD.
fn coverage(points: &[P], edge: &[Edge]) -> Vec<Rect> {
    let mut levels = points.iter().map(|p| p.y).collect::<Vec<_>>();
    levels.sort_unstable_by(f64::total_cmp);
    levels.dedup();
    let mut cells: Vec<Rect> = vec![];
    let mut hits = Vec::new();
    for &[a, b] in levels.array_windows() {
        hits.clear();
        let mid = (a + b) * 0.5;
        for &(i, j) in edge {
            let (p, q) = (points[i], points[j]);
            if (p.y > mid) != (q.y > mid) {
                let x = |y| p.x + (q.x - p.x) * ((y - p.y) / (q.y - p.y));
                hits.push((x(mid), x(a), x(b)));
            }
        }
        hits.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        for &[(_, l0, l1), (_, r0, r1)] in hits.as_chunks::<2>().0 {
            // A single box around a slant fills a diamond-shaped hole.
            // Split even when there are no intervening vertices.
            let steps = if (l0 - l1).abs().max((r0 - r1).abs()) > GAP {
                4
            } else {
                1
            };
            let row = |i| {
                let t = i as f64 / steps as f64;
                let y = a + (b - a) * t;
                Rect(P::new(l0 + (l1 - l0) * t, y), P::new(r0 + (r1 - r0) * t, y))
            };
            for i in 0..steps {
                row(i).union(row(i + 1)).add(&mut cells);
            }
        }
    }
    cells
}
