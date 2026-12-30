//! Which ends of a sweep stand free in the finished assembly and can round.
//! Rounding removes the rim of a cut end, so an end stays cut when a
//! neighbour is seated on that rim, wraps it or has no other hold on it.
use super::*;
use glam::{Affine3A, Mat3, Vec2, Vec3Swizzles};
use std::collections::HashSet;

/// Triangles one end and a whole design may examine. Past either, ends stay
/// cut, which is always a valid joint.
const END_WORK: usize = 8_000;
pub(super) const DESIGN_WORK: usize = 1_000_000;
const RUN: usize = 32;

type Bounds = (V, V);

fn bounds(points: impl Iterator<Item = V>) -> Bounds {
    points.fold((V::INFINITY, V::NEG_INFINITY), |(lo, hi), p| {
        (lo.min(p), hi.max(p))
    })
}

fn apart(a: Bounds, b: Bounds) -> bool {
    a.0.cmpgt(b.1).any() || b.0.cmpgt(a.1).any()
}

/// One part's triangles. Meshes are emitted as grids, so consecutive
/// triangles are neighbours and a box around each run is index enough.
struct Surface {
    tris: Vec<[V; 3]>,
    runs: Vec<Bounds>,
}

impl Surface {
    fn new(piece: &Piece, solid: &Asset) -> Self {
        let mut tris = Vec::with_capacity(solid.triangles() + 40);
        for part in &solid.parts {
            let at = |i: u32| V::from(part.vertices[i as usize].position);
            tris.extend(part.indices.as_chunks::<3>().0.iter().map(|t| t.map(at)));
        }
        // Rods have no caps in their mesh, but still seat whatever they carry.
        if let Shape::Tube { path, .. } = &piece.form {
            let skin = &solid.parts[0].vertices;
            let pitch = skin.len() / path.len();
            for rim in [&skin[..pitch], &skin[skin.len() - pitch..]] {
                let at = |i: usize| V::from(rim[i].position);
                tris.extend((2..pitch).map(|i| [at(0), at(i - 1), at(i)]));
            }
        }
        let runs = tris.chunks(RUN);
        let runs = runs.map(|r| bounds(r.iter().flatten().copied())).collect();
        Self { tris, runs }
    }
}

/// What rounding an end would do to one neighbour.
#[derive(PartialEq)]
enum Joint {
    /// They don't meet there.
    Clear,
    /// Holds on to the dome or the body behind it.
    Kept,
    /// A small part on the side of the rim, safe only if held elsewhere.
    Beside,
    /// Seated on the cut, wrapped round it or enclosing it.
    Broken,
}

/// An end in its own frame. X and Z reach 1 where a neighbour is within the
/// join tolerance of the rim. Y is 0 at the cut and -1 where rounding starts.
struct Tip {
    frame: Affine3A,
    /// Converts X and Z to fractions of the real section.
    skin: V,
    /// Below this the rounding is too slight to break a joint.
    low: f32,
    high: f32,
    narrow: f32,
}

impl Tip {
    fn new(end: &Ring, back: &Ring, depth: f32) -> Self {
        let (x, z) = (end.x.normalize(), end.z.normalize());
        // Cover a flared, twisted or leaning end with the wider of its rings.
        let wide = |d: V| back.x.dot(d).hypot(back.z.dot(d));
        let (rx, rz) = (end.x.length().max(wide(x)), end.z.length().max(wide(z)));
        let out = z.cross(x);
        // Mirror one end, so an outline turns the same way at both.
        let side = (end.at - back.at).dot(out).signum();
        let (out, x) = (out * side, x * side);
        let mut axis = end.at - back.at;
        if axis.dot(out) < depth * 0.5 {
            axis = out * depth;
        }
        let narrow = rx.min(rz);
        let kept = 1. - (0.003 / narrow).min(0.5);
        let grown = V::new(rx + JOIN_TOLERANCE, 1., rz + JOIN_TOLERANCE);
        Self {
            frame: Affine3A::from_mat3_translation(
                Mat3::from_cols(x * grown.x, axis, z * grown.z),
                end.at,
            ),
            skin: grown / V::new(rx, 1., rz),
            low: (1. - kept * kept).sqrt() - 1.,
            high: JOIN_TOLERANCE / axis.dot(out),
            narrow,
        }
    }

    /// Bounds of the end and one more depth of the body behind it.
    fn bounds(&self, frame: &Affine3A) -> Bounds {
        let [x, y, z] = [frame.x_axis, frame.y_axis, frame.z_axis].map(V::from);
        let round = (x * x + z * z).powf(0.5);
        let ends = [-2., self.high].map(|t| V::from(frame.translation) + y * t);
        let (lo, hi) = bounds(ends.into_iter());
        (lo - round, hi + round)
    }

    /// None if it takes too long to tell.
    fn joint(
        &self,
        solid: &Surface,
        size: V,
        region: Bounds,
        to: Affine3A,
        work: &mut usize,
    ) -> Option<Joint> {
        let mut seen = Contact::new();
        let mut poly = Vec::with_capacity(6);
        for (tris, &run) in solid.tris.chunks(RUN).zip(&solid.runs) {
            if apart(run, region) {
                continue;
            }
            *work = work.checked_sub(tris.len())?;
            for tri in tris {
                if apart(bounds(tri.iter().copied()), region) {
                    continue;
                }
                let tri = tri.map(|p| to.transform_point3(p));
                slab(&tri, -2., self.low, &mut poly);
                seen.body(&poly);
                slab(&tri, self.low, self.high, &mut poly);
                seen.crown(&poly, self.skin);
            }
        }
        // A gem, beak or stem sunk below the dome all round its own outline
        // stays put. So does a bead no larger than the end, set in one side.
        let dip = 1. - (1. - seen.width.min(1.).powi(2)).sqrt();
        let sunk = seen.width <= 0.75 && seen.depth > dip + 0.08;
        let bead = size.max_element() <= self.narrow * 2. && seen.rim > 0.03;
        // Any other hold must be as close as the one that rounding removes.
        let real = 1. / self.skin.max_element();
        let loose = seen.body > seen.rim.max(real) + 0.01;
        Some(if seen.entry.1 && wraps(seen.around[0]) {
            Joint::Broken
        } else if seen.rim > 1. {
            Joint::Clear
        } else if sunk {
            Joint::Kept
        } else if wraps(seen.around[1]) {
            Joint::Broken
        } else if !loose {
            if seen.body <= real {
                Joint::Kept
            } else {
                Joint::Clear
            }
        } else if !bead {
            Joint::Broken
        } else if seen.core < 0.9 {
            Joint::Kept
        } else {
            Joint::Beside
        })
    }
}

/// How one neighbour meets an end. Distances are from the axis.
struct Contact {
    /// Nearest point on the part that rounding would remove.
    rim: f32,
    /// Nearest point on the body behind it.
    body: f32,
    /// Where it last crosses the axis behind the rim, and whether it faces
    /// away from the end, which is then inside it.
    entry: (f32, bool),
    /// Sixteenths of a turn in which it covers the edge of the section, at
    /// the body and at the rim.
    around: [u16; 2],
    /// Its widest reach at the rim, as a fraction of the real section.
    width: f32,
    /// How far inside the cut it goes.
    depth: f32,
    /// Its distance from the centre of the dome, whose surface is at 1.
    core: f32,
}

impl Contact {
    fn new() -> Self {
        Self {
            rim: f32::INFINITY,
            body: f32::INFINITY,
            entry: (f32::NEG_INFINITY, false),
            around: [0; 2],
            width: 0.,
            depth: 0.,
            core: f32::INFINITY,
        }
    }

    fn body(&mut self, poly: &[V]) {
        for p in poly {
            self.depth = self.depth.max(-p.y);
        }
        self.body = self.body.min(nearest(poly));
        self.around[0] |= sectors(poly);
        let turn = encloses(poly, Vec2::ZERO);
        let top = poly.iter().fold(f32::NEG_INFINITY, |y, p| y.max(p.y));
        if turn != 0. && top > self.entry.0 {
            self.entry = (top, turn > 0.);
        }
    }

    fn crown(&mut self, poly: &[V], skin: V) {
        for &p in poly {
            let q = p * skin;
            self.width = self.width.max(q.xz().length());
            self.depth = self.depth.max(-q.y);
            self.core = self.core.min((q + V::Y).length());
        }
        self.rim = self.rim.min(nearest(poly));
        self.around[1] |= sectors(poly);
    }
}

/// Sixteenths of a turn in which an outline covers the edge of the section.
fn sectors(poly: &[V]) -> u16 {
    let mut around = 0;
    let mut reach = (f32::INFINITY, 0f32);
    for (a, b) in edges(poly) {
        let near = on_edge(a, b);
        reach = (reach.0.min(near.length()), reach.1.max(a.length()));
        for p in [a, near] {
            if (0.7..=1.).contains(&p.length()) {
                let turn = p.to_angle() / TAU;
                around |= 1 << ((turn.rem_euclid(1.) * 16.) as u32 % 16);
            }
        }
    }
    // A wide face can cover it with every edge elsewhere. Look between the
    // compass points, where round meshes have their seams.
    let wide = reach.1 > 0.85 && (reach.0 < 0.85 || encloses(poly, Vec2::ZERO) != 0.);
    for i in 0..if wide { 16 } else { 0 } {
        let p = Vec2::from_angle((i as f32 + 0.37) * TAU / 16.) * 0.85;
        if encloses(poly, p) != 0. {
            around |= 1 << i;
        }
    }
    around
}

/// No half turn is free.
fn wraps(around: u16) -> bool {
    let spread = |m: u16, n| m | m.rotate_left(n);
    spread(spread(spread(around, 1), 2), 4) == u16::MAX
}

/// Clip a triangle between two heights. Points stay in order round it.
fn slab(tri: &[V; 3], lo: f32, hi: f32, out: &mut Vec<V>) {
    out.clear();
    for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
        if a.y.max(b.y) < lo || a.y.min(b.y) > hi {
            continue;
        }
        out.extend([(a, b), (b, a)].map(|(p, q)| {
            let y = p.y.clamp(lo, hi);
            if y == p.y {
                p
            } else {
                p.lerp(q, (y - p.y) / (q.y - p.y))
            }
        }));
    }
}

fn edges(poly: &[V]) -> impl Iterator<Item = (Vec2, Vec2)> {
    let next = poly.iter().cycle().skip(1);
    poly.iter().zip(next).map(|(a, b)| (a.xz(), b.xz()))
}

fn on_edge(a: Vec2, b: Vec2) -> Vec2 {
    let d = b - a;
    a + d * (-a.dot(d) / d.length_squared().max(1e-12)).clamp(0., 1.)
}

/// Which way a convex outline turns round a point inside it, or 0.
fn encloses(poly: &[V], p: Vec2) -> f32 {
    let (mut left, mut right, mut area) = (true, true, 0.);
    for (a, b) in edges(poly) {
        let side = (a - p).perp_dot(b - p);
        left &= side >= 0.;
        right &= side <= 0.;
        if !left && !right {
            return 0.;
        }
        area += side;
    }
    // A wall seen edge on has no inside.
    if area.abs() > 1e-6 { area.signum() } else { 0. }
}

/// Distance from the axis to a convex outline, infinite if it is empty.
fn nearest(poly: &[V]) -> f32 {
    if encloses(poly, Vec2::ZERO) != 0. {
        return 0.;
    }
    let edges = edges(poly).map(|(a, b)| on_edge(a, b).length());
    edges.fold(f32::INFINITY, f32::min)
}

/// The section this far from an end along the spine.
fn section(rings: &[Ring], end: usize, mut left: f32) -> Ring {
    let n = rings.len() - 1;
    let ring = |i: usize| rings[if end == 0 { i } else { n - i }];
    for i in 0..n {
        let (a, b) = (ring(i), ring(i + 1));
        let length = a.at.distance(b.at);
        if left <= length {
            return a.lerp(b, left / length);
        }
        left -= length;
    }
    ring(n)
}

/// Rounding must not lift a foot off the floor.
fn stands(end: &Ring, back: &Ring, pose: &Affine3A) -> bool {
    let low = |r: &Ring| {
        let [x, z] = [r.x, r.z].map(|v| pose.transform_vector3(v).y);
        pose.transform_point3(r.at).y - x.hypot(z)
    };
    let (end, back) = (low(end), low(back));
    end <= FLOOR_TOLERANCE && (back > FLOOR_TOLERANCE || back > end.max(0.) + 0.002)
}

/// Ends of every sweep that no neighbour needs cut, in any of its copies.
pub(super) fn open_ends(
    parts: &[Piece],
    solids: &[(Asset, V, V)],
    floor: bool,
    work: &mut usize,
) -> Vec<[bool; 2]> {
    let pose = |piece: &Piece, copy| {
        let (q, shift) = piece.copy_frame(copy);
        Affine3A::from_rotation_translation(q, shift)
    };
    let mut surfaces: Vec<Option<Surface>> = parts.iter().map(|_| None).collect();
    let mut kept = HashSet::new();
    let mut beside = Vec::new();
    let mut open = vec![[false; 2]; parts.len()];
    for (index, piece) in parts.iter().enumerate() {
        let Shape::Sweep { sections } = &piece.form else {
            continue;
        };
        let depths = [0, 1].map(|end| end_depth(sections, end));
        if depths == [None; 2] {
            continue;
        }
        let rings = sweep_rings(sections);
        let (at, ori) = piece.pose();
        let local = Affine3A::from_rotation_translation(ori, at);
        for end in 0..2 {
            let Some(depth) = depths[end] else { continue };
            let [cut, back] = [0., depth].map(|d| section(&rings, end, d));
            let tip = Tip::new(&cut, &back, depth);
            open[index][end] = (0..piece.repeat).all(|copy| {
                let placed = pose(piece, copy) * local;
                if floor && stands(&cut, &back, &placed) {
                    return false;
                }
                let frame = placed * tip.frame;
                let budget = END_WORK.min(*work);
                let mut left = budget;
                let clear = parts.iter().enumerate().all(|(j, other)| {
                    let (solid, lo, hi) = &solids[j];
                    (0..other.repeat).all(|k| {
                        let frame = pose(other, k).inverse() * frame;
                        let region = tip.bounds(&frame);
                        if (j, k) == (index, copy) || apart(region, (*lo, *hi)) {
                            return true;
                        }
                        let solid = surfaces[j].get_or_insert_with(|| Surface::new(other, solid));
                        match tip.joint(solid, *hi - *lo, region, frame.inverse(), &mut left) {
                            Some(Joint::Clear) => {}
                            Some(Joint::Kept) => _ = kept.insert((j, k)),
                            Some(Joint::Beside) => beside.push((index, end, (j, k))),
                            Some(Joint::Broken) | None => return false,
                        }
                        true
                    })
                });
                *work -= budget - left;
                clear
            });
        }
    }
    for (index, end, other) in beside {
        open[index][end] &= kept.contains(&other);
    }
    open
}
