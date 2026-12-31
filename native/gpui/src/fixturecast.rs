//! The opaque room draws, in the same (unbent) space as an aim segment.
use super::Hotel;
use crate::{
    geometry::{Batch, Mesh, Shape, translucent},
    navigation::Solid,
};
use glam::{Mat3, Mat4, Vec3};
use std::{
    cell::{OnceCell, RefCell},
    collections::{BTreeMap, BTreeSet},
    ops::Range,
    rc::Rc,
};

/// Indices belong to one hotel. Resolve the fixture id or prop again on rebuild.
/// Room covers opaque architecture drawn outside an editable group.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum SurfaceOwner {
    Fixture(usize),
    Prop(usize),
    Room,
}

/// Point and normal are in room space. Local coordinates use the edited
/// fixture pivot or the prop's floor pivot (identity for Room).
#[derive(Clone, Copy, Debug)]
pub(crate) struct SurfaceHit {
    pub owner: SurfaceOwner,
    pub point: Vec3,
    pub normal: Vec3,
    pub local: Vec3,
    pub local_normal: Vec3,
    pub distance: f32,
    // Only valid in the current hotel. Resolve a moving part before a rebuild.
    pub draw: (Shape, usize),
}

#[derive(Default, Clone)]
pub(super) struct Surfaces {
    // Draws outside an editable group (e.g. the ballroom columns) are Room.
    spans: BTreeMap<Shape, Vec<(Range<usize>, SurfaceOwner)>>,
    frames: BTreeMap<SurfaceOwner, Mat4>,
    // Only interactive props opt in to touch on a clear surface. Sight,
    // pictures and opaque room picking must still see through that glass.
    glass: BTreeMap<usize, Rc<Model>>,
    // All catalog placements in a hotel use the same room gravity.
    recipes: BTreeMap<(&'static str, u32), Solid>,
    // The render scene can be cloned into a photograph. Share its lazy index
    // only with that snapshot. A rebuilt hotel has new Craft slots and poses.
    index: RefCell<Option<Rc<Index>>>,
    index_rev: RefCell<u64>,
    moved: RefCell<BTreeSet<(Shape, usize)>>,
}

impl Surfaces {
    // Capture the bounds while the recipe is resident, even in rooms with
    // more different objects than fit in the render cache.
    pub(super) fn catalog(&mut self, kind: &'static str, seed: u32, asset: &dream_scenery::Asset) {
        self.recipes
            .entry((kind, seed))
            .or_insert_with(|| asset_bounds(asset));
    }
}

impl Hotel {
    pub(super) fn register_glass(&mut self, slot: usize, shape: Shape) {
        let Shape::Craft(key, _) = shape else { return };
        let shape = Shape::Craft(key, true);
        if self.room.alpha.contains_key(&shape) {
            self.surfaces.glass.insert(
                slot,
                Rc::new(Model {
                    shape,
                    local: Solid::new(Vec3::ZERO, Vec3::ZERO),
                    primitive: None,
                    boxes: OnceCell::new(),
                }),
            );
        }
    }
    pub(crate) fn record_surfaces(
        &mut self,
        owner: SurfaceOwner,
        frame: Mat4,
        starts: &BTreeMap<Shape, usize>,
    ) {
        self.surfaces.index.take();
        self.surfaces.moved.borrow_mut().clear();
        if let SurfaceOwner::Prop(i) = owner
            && self.surfaces.glass.contains_key(&i)
        {
            self.surfaces.frames.insert(owner, frame);
        }
        for (&key, draws) in &self.room.opaque {
            let start = starts.get(&key).copied().unwrap_or(0);
            if start < draws.len() {
                self.surfaces
                    .spans
                    .entry(key)
                    .or_default()
                    .push((start..draws.len(), owner));
                self.surfaces.frames.insert(owner, frame);
            }
        }
    }

    /// Visit the material geometry once per owned draw. A recipe's source
    /// includes its transparent parts, which are deliberately absent from
    /// opaque targeting rays but can still displace a tabletop object.
    pub(crate) fn visit_support(&self, owner: SurfaceOwner, mut f: impl FnMut([Vec3; 3])) {
        for (&shape, spans) in &self.surfaces.spans {
            for (range, key) in spans {
                if *key != owner {
                    continue;
                }
                let Some(draws) = self
                    .room
                    .opaque
                    .get(&shape)
                    .and_then(|draws| draws.get(range.clone()))
                else {
                    continue;
                };
                let Some(mesh) = self.room.source(shape) else {
                    // A backrest or rail may consist of procedural primitives
                    // with no authored asset and no separate walk collider.
                    let primitive = Mesh::make(shape, &self.room);
                    for draw in draws {
                        if !draw.transform.is_finite() || draw.transform.determinant() == 0. {
                            continue;
                        }
                        for tri in primitive.indices.as_chunks::<3>().0 {
                            f(tri.map(|i| {
                                draw.transform.transform_point3(Vec3::from(
                                    primitive.vertices[i as usize].position,
                                ))
                            }));
                        }
                    }
                    continue;
                };
                for draw in draws {
                    if !draw.transform.is_finite() || draw.transform.determinant() == 0. {
                        continue;
                    }
                    for part in &mesh.parts {
                        let vertex = |i: u32| {
                            draw.transform
                                .transform_point3(Vec3::from(part.vertices[i as usize].position))
                        };
                        for tri in part.indices.as_chunks::<3>().0 {
                            f([vertex(tri[0]), vertex(tri[1]), vertex(tri[2])]);
                        }
                    }
                }
            }
        }
    }

    pub(super) fn move_surface(&mut self, owner: SurfaceOwner, frame: Mat4) {
        self.surfaces.frames.insert(owner, frame);
    }

    pub(super) fn refit_draw(&mut self, shape: Shape, slot: usize) {
        if self.surfaces.index.borrow().is_some() {
            self.surfaces.moved.borrow_mut().insert((shape, slot));
        }
    }

    pub(super) fn advance_surface_revision(&mut self, old: u64, new: u64) {
        let mut rev = self.surfaces.index_rev.borrow_mut();
        if *rev == old {
            *rev = new;
        }
    }

    /// Owner-local metres to room space, including the current edit.
    pub(crate) fn surface_frame(&self, owner: SurfaceOwner) -> Option<Mat4> {
        match owner {
            SurfaceOwner::Room => Some(Mat4::IDENTITY),
            _ => self.surfaces.frames.get(&owner).copied(),
        }
    }

    /// Closest two-sided opaque surface. The normal points back toward
    /// the incoming ray, even for reflected instances and back faces.
    pub(crate) fn surface_hit(&self, eye: Vec3, unit: Vec3, limit: f32) -> Option<SurfaceHit> {
        self.surface_except(eye, unit, limit, None)
    }

    // A pressure sample may be inside its receiver. Ignore just that draw,
    // even for a reflected seat in the otherwise anonymous upper room.
    pub(crate) fn surface_except(
        &self,
        eye: Vec3,
        unit: Vec3,
        limit: f32,
        receiver: Option<(Shape, usize)>,
    ) -> Option<SurfaceHit> {
        self.surface_where(eye, unit, limit, |_, draw| receiver != Some(draw))
    }

    pub(crate) fn surface_where(
        &self,
        eye: Vec3,
        unit: Vec3,
        limit: f32,
        accepts: impl Fn(SurfaceOwner, (Shape, usize)) -> bool,
    ) -> Option<SurfaceHit> {
        if !eye.is_finite() || !limit.is_finite() || limit <= 0. {
            return None;
        }
        let unit = unit.try_normalize()?;
        let mut cache = self.surfaces.index.borrow_mut();
        let mut index_rev = self.surfaces.index_rev.borrow_mut();
        let mut moved = self.surfaces.moved.borrow_mut();
        if cache.is_some() && *index_rev != self.revision {
            cache.take();
            moved.clear();
        } else if !moved.is_empty() {
            let ok = cache
                .as_mut()
                .and_then(Rc::get_mut)
                .is_some_and(|idx| idx.refit(&self.room, &moved));
            moved.clear();
            if !ok {
                cache.take();
            }
        }
        let index = cache.get_or_insert_with(|| {
            *index_rev = self.revision;
            Rc::new(Index::new(self))
        });
        let (distance, draw, normal) = index.hit(&self.room, eye, unit, limit, accepts)?;
        let part = (index.models[draw.model].shape, draw.slot);
        self.local_hit(eye, unit, distance, draw.owner, normal, part)
    }

    pub(crate) fn control_glass(
        &self,
        props: &[crate::data::Prop],
        eye: Vec3,
        unit: Vec3,
        limit: f32,
    ) -> Option<SurfaceHit> {
        self.glass_where(eye, unit, limit, |slot| {
            props.get(slot).is_some_and(|p| p.mechanism.is_some())
        })
    }

    pub(crate) fn glass_where(
        &self,
        eye: Vec3,
        unit: Vec3,
        mut limit: f32,
        accepts: impl Fn(usize) -> bool,
    ) -> Option<SurfaceHit> {
        let mut first = None;
        for (&slot, model) in &self.surfaces.glass {
            if !accepts(slot) {
                continue;
            }
            let Some(draw) = self
                .room
                .alpha
                .get(&model.shape)
                .and_then(|draws| draws.first())
            else {
                continue;
            };
            let inv = draw.transform.inverse();
            if let Some((dist, n)) = model.hit(
                &self.room,
                inv.transform_point3(eye),
                inv.transform_vector3(unit),
                limit,
            ) {
                let normal = (Mat3::from_mat4(inv).transpose() * n).normalize();
                first = self.local_hit(
                    eye,
                    unit,
                    dist,
                    SurfaceOwner::Prop(slot),
                    normal,
                    (model.shape, 0),
                );
                limit = dist;
            }
        }
        first
    }

    fn local_hit(
        &self,
        eye: Vec3,
        unit: Vec3,
        distance: f32,
        owner: SurfaceOwner,
        normal: Vec3,
        draw: (Shape, usize),
    ) -> Option<SurfaceHit> {
        let frame = self.surface_frame(owner)?;
        let point = eye + unit * distance;
        Some(SurfaceHit {
            owner,
            draw,
            point,
            normal,
            distance,
            local: frame.inverse().transform_point3(point),
            local_normal: (Mat3::from_mat4(frame).transpose() * normal).normalize(),
        })
    }
}

fn asset_bounds(asset: &dream_scenery::Asset) -> Solid {
    bounds(
        asset
            .parts
            .iter()
            .filter(|p| !translucent(p))
            .flat_map(|p| p.vertices.iter().map(|v| Vec3::from(v.position))),
    )
}

fn bounds(points: impl Iterator<Item = Vec3>) -> Solid {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    for p in points {
        lo = lo.min(p);
        hi = hi.max(p);
    }
    // Include zero-thickness planes and shared edges in the broad phase.
    Solid::new((lo + hi) * 0.5, hi - lo + 0.00004)
}

struct Model {
    shape: Shape,
    local: Solid,
    primitive: Option<Mesh>,
    boxes: OnceCell<Box<[Solid]>>,
}
struct Draw {
    bounds: Solid,
    owner: SurfaceOwner,
    model: usize,
    slot: usize,
}
struct Node {
    bounds: Solid,
    leaf: Range<usize>,
    skip: usize,
}
#[derive(Default)]
struct Index {
    models: Vec<Model>,
    draws: Vec<Draw>,
    nodes: Vec<Node>,
    lookup: OnceCell<BTreeMap<(Shape, usize), usize>>,
}

impl Index {
    fn new(h: &Hotel) -> Self {
        let mut index = Self {
            draws: Vec::with_capacity(h.room.opaque.values().map(Vec::len).sum()),
            ..Self::default()
        };
        for (&shape, draws) in &h.room.opaque {
            if draws.is_empty() || matches!(shape, Shape::Moving(..) | Shape::Dragon(_)) {
                continue;
            }
            let model = index.models.len();
            let (primitive, local) = if let Shape::Recipe(kind, seed, ..) = shape
                && let Some(&b) = h.surfaces.recipes.get(&(kind, seed))
            {
                (None, b)
            } else if let Some(a) = h.room.source(shape) {
                (None, asset_bounds(&a))
            } else {
                let m = Mesh::make(shape, &h.room);
                let b = bounds(m.vertices.iter().map(|v| Vec3::from(v.position)));
                (Some(m), b)
            };
            if !local.center.is_finite() {
                continue;
            }
            let (center, half) = (local.center, local.size * 0.5);
            index.models.push(Model {
                shape,
                local,
                primitive,
                boxes: OnceCell::new(),
            });
            let mut spans = h
                .surfaces
                .spans
                .get(&shape)
                .into_iter()
                .flatten()
                .peekable();
            for (slot, draw) in draws.iter().enumerate() {
                let m = draw.transform;
                // Solid-colour shadow and flame styles are still effects.
                // A negative roughness instead delegates to the asset part.
                if draw.motion != [0.; 4]
                    || draw.tint[3] < 0.999
                    || (draw.params[0] >= 0. && matches!(draw.params[3], 6. | 10.))
                    || !m.is_finite()
                    || m.determinant() == 0.
                {
                    continue;
                }
                while spans.peek().is_some_and(|(r, _)| r.end <= slot) {
                    spans.next();
                }
                let owner = spans
                    .peek()
                    .filter(|(r, _)| r.contains(&slot))
                    .map_or(SurfaceOwner::Room, |(_, owner)| *owner);
                let extent = m.x_axis.truncate().abs() * half.x
                    + m.y_axis.truncate().abs() * half.y
                    + m.z_axis.truncate().abs() * half.z;
                index.draws.push(Draw {
                    bounds: Solid::new(m.transform_point3(center), extent * 2. + 0.00004),
                    owner,
                    model,
                    slot,
                });
            }
        }
        if !index.draws.is_empty() {
            index.split(0..index.draws.len());
        }
        index
    }

    fn refit(&mut self, room: &Batch, moved: &BTreeSet<(Shape, usize)>) -> bool {
        if self.draws.is_empty() || self.nodes.is_empty() {
            return moved.is_empty();
        }
        let lookup = self.lookup.get_or_init(|| {
            self.draws
                .iter()
                .enumerate()
                .map(|(idx, d)| ((self.models[d.model].shape, d.slot), idx))
                .collect()
        });
        for &(shape, slot) in moved {
            let Some(draw_inst) = room.opaque.get(&shape).and_then(|v| v.get(slot)) else {
                return false;
            };
            let skipped = draw_inst.motion != [0.; 4]
                || draw_inst.tint[3] < 0.999
                || (draw_inst.params[0] >= 0. && matches!(draw_inst.params[3], 6. | 10.));
            if skipped {
                if lookup.contains_key(&(shape, slot)) {
                    return false;
                }
                continue;
            }
            let Some(&draw_idx) = lookup.get(&(shape, slot)) else {
                return false;
            };
            let m = draw_inst.transform;
            if !m.is_finite() || m.determinant() == 0. {
                return false;
            }
            let draw = &mut self.draws[draw_idx];
            let local = self.models[draw.model].local;
            let (center, half) = (local.center, local.size * 0.5);
            let extent = m.x_axis.truncate().abs() * half.x
                + m.y_axis.truncate().abs() * half.y
                + m.z_axis.truncate().abs() * half.z;
            draw.bounds = Solid::new(m.transform_point3(center), extent * 2. + 0.00004);
        }
        for i in (0..self.nodes.len()).rev() {
            let leaf = self.nodes[i].leaf.clone();
            if !leaf.is_empty() {
                let items = &self.draws[leaf];
                self.nodes[i].bounds = bounds(items.iter().flat_map(|item| {
                    let b = item.bounds;
                    [b.center - b.size * 0.5, b.center + b.size * 0.5]
                }));
            } else {
                let left = i + 1;
                let right = self.nodes[left].skip;
                let a = self.nodes[left].bounds;
                let b = self.nodes[right].bounds;
                let a_half = a.size * 0.5;
                let b_half = b.size * 0.5;
                let lo = (a.center - a_half).min(b.center - b_half);
                let hi = (a.center + a_half).max(b.center + b_half);
                self.nodes[i].bounds = Solid::new((lo + hi) * 0.5, hi - lo);
            }
        }
        true
    }

    // Preorder traversal: on a miss jump past both children in one step.
    fn split(&mut self, range: Range<usize>) {
        let items = &mut self.draws[range.clone()];
        let bounds = bounds(items.iter().flat_map(|item| {
            let b = item.bounds;
            [b.center - b.size * 0.5, b.center + b.size * 0.5]
        }));
        let i = self.nodes.len();
        self.nodes.push(Node {
            bounds,
            leaf: 0..0,
            skip: 0,
        });
        if items.len() <= 8 {
            self.nodes[i].leaf = range;
        } else {
            let axis = bounds.size.max_position();
            let n = items.len() / 2;
            items.select_nth_unstable_by(n, |a, b| {
                a.bounds.center[axis].total_cmp(&b.bounds.center[axis])
            });
            let mid = range.start + n;
            self.split(range.start..mid);
            self.split(mid..range.end);
        }
        self.nodes[i].skip = self.nodes.len();
    }

    fn hit(
        &self,
        room: &Batch,
        eye: Vec3,
        unit: Vec3,
        mut limit: f32,
        accepts: impl Fn(SurfaceOwner, (Shape, usize)) -> bool,
    ) -> Option<(f32, &Draw, Vec3)> {
        let mut hit = None;
        let mut end = eye + unit * limit;
        let mut i = 0;
        while let Some(node) = self.nodes.get(i) {
            if !node.bounds.crosses(eye, end) {
                i = node.skip;
                continue;
            }
            i += 1;
            for draw in &self.draws[node.leaf.clone()] {
                if !draw.bounds.crosses(eye, end) {
                    continue;
                }
                let model = &self.models[draw.model];
                if !accepts(draw.owner, (model.shape, draw.slot)) {
                    continue;
                }
                let inv = room.opaque[&model.shape][draw.slot].transform.inverse();
                // Preserve room t under a non-uniform scale. Only the incoming
                // room ray is unit length. Normals use the inverse transpose.
                let origin = inv.transform_point3(eye);
                let dir = inv.transform_vector3(unit);
                if let Some((t, n)) = model.hit(room, origin, dir, limit) {
                    let normal = (Mat3::from_mat4(inv).transpose() * n).normalize();
                    limit = t;
                    end = eye + unit * limit;
                    hit = Some((t, draw, normal));
                }
            }
        }
        hit
    }
}

// Lathe, sweep and panel triangles have spatially coherent index runs.
// Build the fine bounds only for shapes actually reached by a ray.
const CHUNK: usize = 3 * 24;
impl Model {
    // Keep large assets in their existing bounded cache or in the batch.
    // Only primitives need a second, small copy of the render mesh.
    fn visit(&self, room: &Batch, mut f: impl FnMut(&[u32], &dyn Fn(u32) -> Vec3)) {
        if let Some(m) = &self.primitive {
            f(&m.indices, &|i| Vec3::from(m.vertices[i as usize].position));
        } else {
            let a = room.source(self.shape).expect("room mesh");
            let glass = matches!(self.shape, Shape::Craft(_, true));
            for p in a.parts.iter().filter(|p| translucent(p) == glass) {
                f(&p.indices, &|i| Vec3::from(p.vertices[i as usize].position));
            }
        }
    }

    fn hit(&self, room: &Batch, origin: Vec3, dir: Vec3, mut limit: f32) -> Option<(f32, Vec3)> {
        let boxes = self.boxes.get_or_init(|| {
            let mut boxes = Vec::new();
            self.visit(room, |indices, vertex| {
                boxes.extend(
                    indices
                        .chunks(CHUNK)
                        .map(|is| bounds(is.iter().copied().map(vertex))),
                );
            });
            boxes.into_boxed_slice()
        });
        // A ray through a hole in a complex recipe may miss every run.
        // Avoid pulling that recipe back into the cache just to miss it.
        if matches!(self.shape, Shape::Recipe(..))
            && !boxes
                .iter()
                .any(|b| b.crosses(origin, origin + dir * limit))
        {
            return None;
        }
        let mut boxes = boxes.iter();
        let mut hit = None;
        self.visit(room, |indices, vertex| {
            for (indices, b) in indices.chunks(CHUNK).zip(&mut boxes) {
                if !b.crosses(origin, origin + dir * limit) {
                    continue;
                }
                for tri in indices.as_chunks::<3>().0 {
                    if let Some((t, n)) = triangle(origin, dir, tri.map(vertex), limit) {
                        limit = t;
                        hit = Some((t, n));
                    }
                }
            }
        });
        hit
    }
}

// Two-sided Möller–Trumbore. Accept the shared edge of both adjoining
// faces so that a shot down a tessellation seam cannot pass between them.
fn triangle(origin: Vec3, dir: Vec3, [a, b, c]: [Vec3; 3], limit: f32) -> Option<(f32, Vec3)> {
    let (e, f) = (b - a, c - a);
    let h = dir.cross(f);
    let det = e.dot(h);
    if det == 0. {
        return None;
    }
    let s = origin - a;
    let u = s.dot(h) / det;
    if !(-1e-6..=1.000001).contains(&u) {
        return None;
    }
    let q = s.cross(e);
    let v = dir.dot(q) / det;
    if v < -1e-6 || u + v > 1.000001 {
        return None;
    }
    let t = f.dot(q) / det;
    if !(0. ..=limit).contains(&t) {
        return None;
    }
    Some((t, e.cross(f).try_normalize()? * det.signum()))
}

#[cfg(test)]
mod tests {
    use crate::{
        data::{Cut, Dream, Mood, Prop},
        geometry::{FIRE, GOLD, SHADOW, Shape, at},
        hotel::{Hotel, SurfaceHit, SurfaceOwner},
        scenery_edit::{Access, Alteration, Registry},
    };
    use glam::{Vec3, vec3};

    #[test]
    fn ceiling_door_wall_and_unregistered_column_use_the_drawn_surfaces() {
        let dream = Dream::new(41);
        let mut mood = Mood::new(&dream);
        let hotel = Hotel::new(&dream, &mood);
        // Between the boss and the frame of the middle coffer.
        let ceiling: SurfaceHit = hotel.surface_hit(vec3(0.9, 6., 1.3), Vec3::Y, 2.).unwrap();
        let SurfaceOwner::Fixture(i) = ceiling.owner else {
            panic!("{ceiling:?}")
        };
        assert_eq!(hotel.fixtures.all[i].id, "ceiling.1");
        assert!((ceiling.distance - 1.67).abs() < 1e-4);
        assert_eq!(ceiling.normal, -Vec3::Y);

        let door = vec3(22., 1.3, -5.75);
        let hit = hotel.surface_hit(door, Vec3::X, 2.).unwrap();
        let SurfaceOwner::Fixture(i) = hit.owner else {
            panic!("{hit:?}")
        };
        assert_eq!(hotel.fixtures.all[i].id, "door.1");
        let column = hotel.surface_hit(vec3(9., 1.5, -4.1), Vec3::X, 1.).unwrap();
        assert_eq!(column.owner, SurfaceOwner::Room);
        assert!(column.distance > 0.625 && column.distance < 0.67);
        assert_eq!(column.point, column.local);

        mood.fixes.insert(
            "door.1".into(),
            Alteration {
                hidden: Some(true),
                ..Default::default()
            },
        );
        let rebuilt = Hotel::new(&dream, &mood);
        assert!(rebuilt.surface_frame(hit.owner).is_none());
        let wall = rebuilt.surface_hit(door, Vec3::X, 2.).unwrap();
        let SurfaceOwner::Fixture(i) = wall.owner else {
            panic!("{wall:?}")
        };
        assert_eq!(rebuilt.fixtures.all[i].kind, "facade");
        assert!(wall.distance > hit.distance);
    }

    #[test]
    fn edited_fixture_moves_the_attachment_in_its_own_frame() {
        let build = |patch| {
            let mut h = Hotel {
                fixtures: Registry::new(&[("seat.1".to_string(), patch)].into()),
                ..Hotel::default()
            };
            let base = vec3(4., 0., 1.);
            h.fixture("seat", base, Access::Movable, |h| {
                h.room.block(base + Vec3::Y, vec3(2., 2., 0.2), GOLD)
            });
            h
        };
        let old = build(Alteration::default());
        let hit = old.surface_hit(vec3(4.5, 1., 3.), -Vec3::Z, 2.).unwrap();
        assert!(hit.local.abs_diff_eq(vec3(0.5, 1., 0.1), 1e-5));
        let next = build(Alteration {
            x: Some(6.),
            lift: Some(1.),
            scale: Some(2.),
            yaw: Some(90.),
            ..Default::default()
        });
        let frame = next.surface_frame(hit.owner).unwrap();
        let contact = next.surface_hit(vec3(9., 3., 0.), -Vec3::X, 3.).unwrap();
        assert!(contact.point.abs_diff_eq(vec3(6.2, 3., 0.), 1e-5));
        assert!(
            contact
                .point
                .abs_diff_eq(frame.transform_point3(hit.local), 1e-5)
        );
        assert!(contact.normal.abs_diff_eq(Vec3::X, 1e-5));
        assert!(contact.local_normal.abs_diff_eq(hit.local_normal, 1e-5));
    }

    #[test]
    fn arch_opening_and_cut_partition_do_not_stop_the_ray() {
        let mut h = Hotel::default();
        h.prop(&Prop::new("arch", 0., 2.));
        h.partition(&[Cut {
            x: 0.,
            y: 1.5,
            radius: 0.6,
        }]);
        assert!(h.surface_hit(vec3(0., 1.5, 0.), Vec3::Z, 11.).is_none());
        let rim = h.surface_hit(vec3(1.37, 1.5, 0.), Vec3::Z, 11.).unwrap();
        assert_eq!(rim.owner, SurfaceOwner::Prop(0));
        assert!((rim.distance - 1.84).abs() < 1e-5);
        let wall = h.surface_hit(vec3(1., 1.5, 0.), Vec3::Z, 11.).unwrap();
        assert!((wall.distance - 8.8).abs() < 1e-4);
        let arch = h.surface_hit(vec3(0., 3.11, 0.), Vec3::Z, 3.).unwrap();
        assert_eq!(arch.owner, SurfaceOwner::Prop(0));
    }

    #[test]
    fn designer_glass_and_empty_space_stay_open_after_a_move_and_rebuild() {
        let mut p = Prop::new("custom", 0., 3.);
        p.design = Some(dream_scenery::design::Design::parse(r#"{"name":"ring","parts":[
            {"finish":"glass","at":[0,1,0],"form":{"kind":"box","size":[1.6,2,0.08]}},
            {"finish":"wood","at":[0,1,0],"angles":[90,0,0],"form":{"kind":"ring","radius":0.9,"tube":0.1}}
        ]}"#).unwrap());
        let build = |prop: &Prop| {
            let mut h = Hotel::default();
            h.prop(&Prop::new("case", 0., 1.));
            h.prop(prop);
            h
        };
        let old = build(&p);
        assert!(old.surface_hit(Vec3::Y, Vec3::Z, 6.).is_none());
        let hit = old.surface_hit(vec3(0.9, 1., 0.), Vec3::Z, 6.).unwrap();
        assert_eq!(hit.owner, SurfaceOwner::Prop(1));
        assert!((hit.distance - 2.9).abs() < 0.01);
        p.x = 6.;
        p.finish.yaw = Some(90.);
        p.finish.scale = Some(1.5);
        p.finish.lift = Some(0.5);
        let next = build(&p);
        assert!(next.surface_hit(vec3(0.9, 1., 0.), Vec3::Z, 6.).is_none());
        let frame = next.surface_frame(hit.owner).unwrap();
        let point = frame.transform_point3(hit.local);
        let moved = next.surface_hit(point - 2. * Vec3::X, Vec3::X, 3.).unwrap();
        assert!(moved.point.abs_diff_eq(point, 1e-4));
        assert!(moved.normal.dot(Vec3::X) < -0.85);
        assert!(next.surface_frame(SurfaceOwner::Prop(0)).is_none());
    }

    #[test]
    fn geometry_revisions_replace_old_bounds_without_changing_the_snapshot() {
        let mut hotel = Hotel::default();
        hotel.room.block(vec3(0., 1., 3.), Vec3::ONE, GOLD);
        let cast = |h: &Hotel, x| h.surface_hit(vec3(x, 1., 0.), Vec3::Z, 5.);
        assert!(cast(&hotel, 0.).is_some());
        let old = hotel.clone();
        hotel.room.opaque.get_mut(&Shape::Block).unwrap()[0]
            .transform
            .w_axis
            .x = 4.;
        hotel.revision += 1;
        assert!(cast(&hotel, 4.).is_some());
        assert!(cast(&hotel, 0.).is_none());
        assert!(cast(&old, 0.).is_some());
        assert!(cast(&old, 4.).is_none());
    }

    #[test]
    fn moving_draws_leave_no_phantom_hits_in_the_old_bounds() {
        let mut hotel = Hotel::default();
        // More than one leaf. Move the first block through the other
        // half of the tree with two simulation steps between casts.
        for i in 0..32 {
            hotel
                .room
                .block(vec3(i as f32 * 1.5, 1., 3.), Vec3::ONE, GOLD);
        }
        let hit = |h: &Hotel, x| h.surface_hit(vec3(x, 1., 0.), Vec3::Z, 5.).is_some();
        assert!(hit(&hotel, 0.));
        for x in [48., 49.5] {
            hotel.room.opaque.get_mut(&Shape::Block).unwrap()[0]
                .transform
                .w_axis
                .x = x;
            hotel.refit_draw(Shape::Block, 0);
            hotel.instances_changed();
        }
        assert!(!hit(&hotel, 0.));
        assert!(!hit(&hotel, 48.));
        assert!(hit(&hotel, 49.5));
        let frozen = hotel.clone();
        hotel.room.opaque.get_mut(&Shape::Block).unwrap()[0]
            .transform
            .w_axis
            .x = -3.;
        hotel.refit_draw(Shape::Block, 0);
        hotel.instances_changed();
        assert!(!hit(&hotel, 49.5));
        assert!(hit(&hotel, -3.));
        assert!(hit(&frozen, 49.5));
        assert!(!hit(&frozen, -3.));
    }

    #[test]
    fn a_cached_room_snapshot_keeps_its_open_portal_after_a_new_prop() {
        let mut hotel = Hotel::default();
        crate::portal::Pair {
            a: [0., 2., 0.],
            b: [5., 1., 90.],
            width: 2.,
            height: 2.8,
        }
        .draw(&mut hotel.room);
        let cast = |h: &Hotel| h.surface_hit(Vec3::Y, Vec3::Z, 7.);
        assert!(cast(&hotel).is_none());
        for x in [-1.1, 1.1] {
            let hit = hotel.surface_hit(vec3(x, 1., 0.), Vec3::Z, 3.).unwrap();
            assert_eq!(hit.owner, SurfaceOwner::Room);
            assert!(hit.distance > 1.84 && hit.distance < 1.94);
        }
        let snapshot = hotel.clone();
        hotel.prop(&Prop::new("wall", 0., 4.));
        let wall = cast(&hotel).unwrap();
        assert_eq!(wall.owner, SurfaceOwner::Prop(0));
        assert!((wall.distance - 3.84).abs() < 1e-5);
        assert!(cast(&snapshot).is_none());
    }

    #[test]
    fn ignores_effects_and_moving_draws_and_clips_to_the_segment() {
        let mut h = Hotel::default();
        h.room.shade(Vec3::Y * 1.9, 3., 3.);
        h.room
            .put(Shape::Plane, at(Vec3::Y * 1.8, 0.), SHADOW.alpha(1.));
        h.room.put(Shape::Plane, at(Vec3::Y * 1.7, 0.), FIRE);
        h.room
            .moving(Shape::Plane, at(Vec3::Y * 1.6, 0.), GOLD, [0., 0., 1., 0.]);
        h.room.put(Shape::Plane, at(Vec3::Y, 0.), GOLD);
        let eye = Vec3::Y * 2.;
        assert!(h.surface_hit(eye, -Vec3::Y, 0.99).is_none());
        let hit = h.surface_hit(eye, -Vec3::Y, 1.01).unwrap();
        assert_eq!(hit.distance, 1.);
        assert_eq!(hit.normal, Vec3::Y);
        let reverse = h.surface_hit(Vec3::ZERO, Vec3::Y, 2.).unwrap();
        assert_eq!(reverse.normal, -Vec3::Y);
    }
}
