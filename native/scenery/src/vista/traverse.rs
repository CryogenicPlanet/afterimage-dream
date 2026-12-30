//! Optional first-person traversal. A distant view pays nothing for this
//! index. Buildings, bridge steps, handrails and trees use the same transforms
//! and motion as the drawn instances, including authored changes.
use super::*;
use district::unspin;

/// Leave a generous band of surrounding scenery even at the last step.
pub const WALK_LIMIT: f32 = 91.;
const CELLS: usize = 46;
const RADIUS: f32 = 0.23;
const HEIGHT: f32 = 1.78;

#[derive(Clone, Copy, Debug)]
pub struct Ground {
    pub floor: f32,
    pub ceiling: f32,
    pub water: bool,
    /// Parcel key of the supporting span. None means ground or water.
    pub bridge: Option<u32>,
}

#[derive(Clone, Copy)]
enum Deck {
    Survey,
    Landing(Option<u32>),
    Below(f32),
}

#[derive(Clone, Copy)]
enum Source {
    Lot(usize),
    Design(usize, usize),
}

pub(super) struct WalkMap {
    bins: Vec<Vec<Source>>,
}
fn bin(n: f32) -> usize {
    (((n + WALK_LIMIT) * 0.25) as usize).min(CELLS - 1)
}
fn horizontal(p: Vec3) -> Vec2 {
    vec2(p.x, p.z)
}
pub(super) fn sway_bound(p: Vec3, half: Vec3, motion: [f32; 4]) -> (Vec2, Vec2) {
    let c = horizontal(p);
    let e = horizontal(half);
    if motion[2] == 0. {
        return (c, e);
    }
    let pivot = vec2(motion[0], motion[1]);
    (pivot, Vec2::splat(((c - pivot).abs() + e).length()))
}
impl WalkMap {
    fn insert(&mut self, source: Source, c: Vec2, e: Vec2) {
        let lo = c - e - RADIUS;
        let hi = c + e + RADIUS;
        if lo.max_element() > WALK_LIMIT || hi.min_element() < -WALK_LIMIT {
            return;
        }
        for z in bin(lo.y)..=bin(hi.y) {
            for x in bin(lo.x)..=bin(hi.x) {
                self.bins[x + z * CELLS].push(source);
            }
        }
    }
    fn new(scene: &Vista) -> Self {
        let mut map = Self {
            bins: vec![vec![]; CELLS * CELLS],
        };
        for (id, lot) in scene.parcels.iter().enumerate() {
            if lot.range.is_empty() || lot.kind == "grass" {
                continue;
            }
            let (c, e) = sway_bound(
                lot.center,
                lot.half,
                scene.instances[lot.range.start].motion,
            );
            map.insert(Source::Lot(id), c, e);
        }
        for (id, group) in scene.assemblies.iter().enumerate() {
            for (j, a) in group.anchors.iter().enumerate() {
                let p = horizontal(a.transform.w_axis.truncate());
                map.insert(
                    Source::Design(id, j),
                    p,
                    Vec2::splat(group.half.x * a.transform.x_axis.length() + 0.2),
                );
            }
        }
        map
    }
}

// Height is linear on each face. Its extrema on the overlap with a disk
// occur at enclosed vertices, edge/circle crossings, or along the slope
// at the rim of the disk. The edge cases also cover vertical faces.
fn footprint(p: Vec2, r: f32, [a, b, c]: [Vec3; 3], normal: Vec3) -> Option<(f32, f32)> {
    let (mut low, mut high) = (f32::INFINITY, f32::NEG_INFINITY);
    let mut include = |y: f32| {
        low = low.min(y);
        high = high.max(y);
    };
    for (u, v) in [(a, b), (b, c), (c, a)] {
        let q = p - horizontal(u);
        if q.length_squared() <= r * r {
            include(u.y);
        }
        let d = horizontal(v - u);
        let len2 = d.length_squared();
        if len2 == 0. {
            continue;
        }
        let t = q.dot(d) / len2;
        let span = r * r - (q - d * t).length_squared();
        if span >= 0. {
            let dt = (span / len2).sqrt();
            for k in [t - dt, t + dt] {
                if (0. ..=1.).contains(&k) {
                    include(blend(u.y, v.y, k));
                }
            }
        }
    }
    if normal.y != 0. {
        let offset = horizontal(normal).normalize_or_zero() * r;
        let y = a.y.min(b.y).min(c.y) - 0.1;
        for q in [p - offset, p + offset] {
            if let Some(t) = district::triangle(vec3(q.x, y, q.y), Vec3::Y, a, b, c) {
                include(y + t);
            }
        }
    }
    (low <= high).then_some((low, high))
}

// Intersect a vertical column with the actual oriented box. Expand in the
// horizontal directions only so a step never lifts the soles by the radius.
fn column(origin: Vec3, transform: Mat4, base: Vec3, half: Vec3) -> Option<(f32, f32)> {
    intersect(origin, transform, base, half, RADIUS)
}
fn intersect(
    origin: Vec3,
    transform: Mat4,
    base: Vec3,
    half: Vec3,
    radius: f32,
) -> Option<(f32, f32)> {
    let inv = transform.inverse();
    let p = inv.transform_point3(origin) - base;
    let q = inv.y_axis.truncate();
    let r = Vec3::from_array(std::array::from_fn(|i| {
        radius * inv.x_axis[i].hypot(inv.z_axis[i])
    })) + half;
    let (mut low, mut high) = (-128f32, 192f32);
    for i in 0..3 {
        if q[i].abs() < 1e-6 {
            if p[i].abs() > r[i] {
                return None;
            }
        } else {
            let a = (-r[i] - p[i]) / q[i];
            let b = (r[i] - p[i]) / q[i];
            low = low.max(a.min(b));
            high = high.min(a.max(b));
            if low > high {
                return None;
            }
        }
    }
    Some((low, high))
}

/// Horizontal frame of a bridge at a particular point in time. Keep the
/// deck coordinate of a walker when the bridge is spun or repositioned.
#[derive(Clone, Copy)]
pub struct Span {
    pub center: Vec2,
    pub axis: Vec2,
    pub length: f32,
    pub width: f32,
}
impl Span {
    pub fn local(self, p: Vec2) -> Vec2 {
        let v = p - self.center;
        vec2(
            v.dot(self.axis.perp()) / self.width,
            v.dot(self.axis) / self.length,
        )
    }
    pub fn world(self, p: Vec2) -> Vec2 {
        self.center + self.axis.perp() * p.x * self.width + self.axis * p.y * self.length
    }
}
impl Vista {
    pub fn span(&self, key: u32, time: f32) -> Option<Span> {
        let lot = self
            .parcels
            .iter()
            .find(|p| p.kind == "bridge" && p.key == key)?;
        let mut sections = self.instances[lot.range.clone()]
            .iter()
            .filter(|p| p.piece.is_deck());
        let a = sections.next()?;
        let b = sections.next_back()?;
        let [x, z, spin, _] = a.motion;
        let r = Quat::from_rotation_y(spin * time);
        let pivot = vec3(x, 0., z);
        let end = |i: &Instance, s: f32| {
            let p = i.transform.transform_point3(vec3(0., 0.5, s));
            horizontal(pivot + r * (p - pivot))
        };
        let start = end(a, -0.5);
        let finish = end(b, 0.5);
        let axis = (finish - start).try_normalize()?;
        Some(Span {
            center: (start + finish) * 0.5,
            axis,
            length: start.distance(finish),
            width: a.transform.x_axis.length(),
        })
    }

    /// Heights of the rendered terrain triangles and water plane, in metres.
    pub fn terrain(&self, p: Vec2) -> Option<(f32, Option<f32>)> {
        if !p.is_finite() || p.abs().max_element() > RANGE {
            return None;
        }
        let land = self.land.parts.first()?;
        let y = sample_height(&land.vertices, p);
        let sea = self
            .water
            .parts
            .first()
            .and_then(|m| m.vertices.first())
            .map(|v| v.position[1]);
        Some((y, sea))
    }
    /// Survey the route across ordinary bridges, including their crowns.
    pub fn ground(&self, p: Vec2, time: f32, walk_water: bool) -> Option<Ground> {
        self.landing(p, time, walk_water, Deck::Survey)
    }
    /// Board or ride a specific span. Otherwise land on the river or quay
    /// where there is standing room beneath the deck.
    pub fn support(
        &self,
        p: Vec2,
        time: f32,
        walk_water: bool,
        prefer: Option<u32>,
    ) -> Option<Ground> {
        self.landing(p, time, walk_water, Deck::Landing(prefer))
    }
    /// A walker can only step onto a deck within reach of their soles.
    /// Higher spans still contribute their full collision and headroom.
    pub fn support_below(
        &self,
        p: Vec2,
        time: f32,
        walk_water: bool,
        max_deck: f32,
    ) -> Option<Ground> {
        self.landing(p, time, walk_water, Deck::Below(max_deck))
    }
    fn landing(&self, p: Vec2, time: f32, walk_water: bool, deck: Deck) -> Option<Ground> {
        if p.length_squared() > WALK_LIMIT * WALK_LIMIT
            || self.site?.distance(p) < RADIUS + 0.2
            || !time.is_finite()
        {
            return None;
        }
        let (y, sea) = self.terrain(p)?;
        let depth = sea.unwrap_or(y) - y;
        // Keep the exact plane for walking on water. Subtracting the bed
        // and adding it back can move us a float above the rendered plane.
        let mut floor = y.max(sea.unwrap_or(y) - if walk_water { 0. } else { 1.04 });
        let mut bridge = None;
        let mut ceiling = f32::INFINITY;
        let map = self.traversal.get_or_init(|| WalkMap::new(self));
        let origin = vec3(p.x, 0., p.y);
        let items = &map.bins[bin(p.x) + CELLS * bin(p.y)];
        // Resolve the floor before testing the whole 46 cm footprint.
        for &item in items {
            let Source::Lot(id) = item else {
                continue;
            };
            let lot = &self.parcels[id];
            if lot.kind != "bridge" {
                continue;
            }
            let group = &self.instances[lot.range.clone()];
            let (probe, _) = unspin(origin, Vec3::Y, time, group[0].motion);
            for i in group {
                if i.piece.is_deck()
                    && let Some((low, top)) =
                        intersect(probe, i.transform, Vec3::ZERO, Vec3::splat(0.5), 0.0002)
                    && top > floor
                    && match deck {
                        Deck::Survey => low < floor + HEIGHT || top < sea.unwrap_or(y) + 4.8,
                        Deck::Landing(prefer) => prefer == Some(lot.key) || low < floor + HEIGHT,
                        Deck::Below(limit) => top <= limit,
                    }
                {
                    floor = top;
                    bridge = Some(lot.key);
                }
            }
        }
        for &item in items {
            match item {
                Source::Lot(id) => {
                    let lot = &self.parcels[id];
                    let group = &self.instances[lot.range.clone()];
                    let (probe, _) = unspin(origin, Vec3::Y, time, group[0].motion);
                    if ((horizontal(probe - lot.center).abs() - horizontal(lot.half)).max_element())
                        > RADIUS
                    {
                        continue;
                    }
                    for i in group {
                        let (base, half) = match i.piece {
                            Piece::Pine(_) | Piece::Broadleaf(_) => {
                                (Vec3::Y * 0.32, vec3(0.121, 0.32, 0.121))
                            }
                            Piece::Reed(_) => continue,
                            _ => i.piece.size(),
                        };
                        if let Some((low, high)) = column(probe, i.transform, base, half)
                            && high > floor + 0.19
                        {
                            ceiling = ceiling.min(low);
                            if ceiling < floor + HEIGHT {
                                return None;
                            }
                        }
                    }
                }
                Source::Design(i, j) => {
                    let model = &self.assemblies[i];
                    let a = &model.anchors[j];
                    let center = a.transform.w_axis;
                    let (probe, _) =
                        unspin(origin, Vec3::Y, time, [center.x, center.z, a.spin, a.bob]);
                    if let Some(id) = a.plinth
                        && let Some((low, high)) = column(
                            origin,
                            self.instances[id].transform,
                            Vec3::ZERO,
                            Vec3::splat(0.5),
                        )
                        && high > floor + 0.19
                    {
                        ceiling = ceiling.min(low);
                    }
                    if let Some((_, high)) = column(probe, a.transform, model.center, model.half)
                        && high > floor + 0.19
                    {
                        // Local triangle bounds leave hollow structures open,
                        // including hoops and the gaps under suspended pieces.
                        let pos = a.transform.inverse().transform_point3(probe);
                        let scale = a.transform.x_axis.length();
                        let radius = RADIUS / scale;
                        // A volume grown around the walker may have no side
                        // face inside the footprint. Count oriented crossings
                        // on either side of the ankles. A roof above or a
                        // floor below cancels in pairs. Bias the ray off seams.
                        let ankle = pos + vec3(0.000027, (floor + 0.19) / scale, 0.000041);
                        let mut crossings = [0i32; 2];
                        for part in &model.model.parts {
                            let point =
                                |k: u32| Vec3::from_array(part.vertices[k as usize].position);
                            for &[i, j, k] in part.indices.as_chunks::<3>().0 {
                                let (a, b, c) = (point(i), point(j), point(k));
                                let min = a.min(b).min(c);
                                let max = a.max(b).max(c);
                                if pos.x + radius < min.x
                                    || pos.x - radius > max.x
                                    || pos.z + radius < min.z
                                    || pos.z - radius > max.z
                                {
                                    continue;
                                }
                                let normal = (b - a).cross(c - a);
                                if normal.y.abs() > 1e-9 {
                                    let ray = vec3(ankle.x, min.y - 0.1, ankle.z);
                                    if let Some(h) = district::triangle(ray, Vec3::Y, a, b, c) {
                                        crossings[usize::from(ray.y + h > ankle.y)] +=
                                            normal.y.signum() as i32;
                                    }
                                }
                                if (max.y - pos.y) * scale > floor + 0.19
                                    && (min.y - pos.y) * scale < ceiling
                                    && let Some((low, high)) =
                                        footprint(horizontal(pos), radius, [a, b, c], normal)
                                    && (high - pos.y) * scale > floor + 0.19
                                {
                                    ceiling = ceiling.min((low - pos.y) * scale);
                                }
                            }
                        }
                        if crossings[0].signum() * crossings[1].signum() < 0 {
                            return None;
                        }
                    }
                    if ceiling < floor + HEIGHT {
                        return None;
                    }
                }
            }
        }
        Some(Ground {
            floor,
            ceiling,
            water: depth > 0. && bridge.is_none(),
            bridge,
        })
    }
}
