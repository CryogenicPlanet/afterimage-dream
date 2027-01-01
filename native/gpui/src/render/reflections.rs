//! Restrict raster work to the stage's actual reflection lookups. Linked
//! views and other reflections bind the blank images, even inside a fold.
use super::{
    Frame, Shape,
    venue::{Bounds, Frustum},
};
use crate::geometry::{Instance, Vertex};
use crate::wardrobe::{
    SkinVertex,
    outfit::{Outfit, PIECES},
};
use glam::{Vec2, Vec3, Vec3Swizzles, Vec4, Vec4Swizzles, vec2, vec3};
use std::{collections::HashMap, ops::Range};

struct Slab {
    lo: Vec2,
    hi: Vec2,
    solid: bool,
}

#[derive(Default)]
pub(super) struct Receivers {
    floors: Vec<Slab>,
    unknown: bool,
}

impl Receivers {
    pub fn clear(&mut self) {
        self.floors.clear();
        self.unknown = false;
    }

    pub fn add(&mut self, key: Shape, rows: &[Instance], opaque: bool, other_receiver: bool) {
        self.unknown |= other_receiver;
        for i in rows {
            // Keep the aqueduct (waterloop_floor), nonstandard materials,
            // and any independently animated receivers on the full path.
            let style = i.params[3].round_ties_even();
            let style_id = style as i32;
            if matches!(style_id, 36 | 311)
                || (i.motion[3] == -2. && !matches!(style_id, 32 | 49 | 185..=193))
            {
                self.unknown = true;
            }
            if i.params[0] < 0. || style != 1. {
                continue;
            }
            let m = i.transform;
            let c = m.w_axis.truncate();
            let h = vec3(m.x_axis.x, m.y_axis.y, m.z_axis.z) * 0.5;
            if key != Shape::Block
                || i.motion != [0.; 4]
                || !h.cmpgt(Vec3::ZERO).all()
                || m.x_axis != Vec4::X * m.x_axis.x
                || m.y_axis != Vec4::Y * m.y_axis.y
                || m.z_axis != Vec4::Z * m.z_axis.z
                || !m.is_finite()
            {
                self.unknown = true;
                continue;
            }
            // Only upward faces within 16 mm of y=0 sample marble_floor.
            if (c.y + h.y).abs() < 0.016 {
                let lo = c.xz() - h.xz();
                let hi = c.xz() + h.xz();
                if c.y + h.y != 0. {
                    self.unknown = true;
                    continue;
                }
                let solid = opaque;
                // Neighbouring opaque blocks may share a complete edge. Join
                // only matching endpoints, never approximate gaps or T-joints.
                if solid
                    && let Some(previous) = self.floors.iter_mut().find(|f| {
                        f.solid
                            && f.lo.y == lo.y
                            && f.hi.y == hi.y
                            && (f.hi.x == lo.x || f.lo.x == hi.x)
                    })
                {
                    previous.lo.x = previous.lo.x.min(lo.x);
                    previous.hi.x = previous.hi.x.max(hi.x);
                } else {
                    self.floors.push(Slab { lo, hi, solid });
                }
            }
        }
    }
}

// Upper bound on one component of the lookup in marble_floor, in NDC.
// Each slope is at most .057/2 + .036/2 + .006/2 + .0026/2 + .027
// (UNORM, rain <= 1). Reflecting in that normal then in world Y rotates
// the ray by <= 2 atan(sqrt(2) * .0778), a chord < .22. Projecting to
// one camera axis and forward can only shorten that chord. The original
// projected ray's length is >= 1/sqrt(1 + 1/other_scale^2). Bound its
// angular change before the perspective divide, including off-axis rays.
fn reach(edge: f32, scale: f32, other_scale: f32) -> f32 {
    let turn = (0.23 * 1_f32.hypot(other_scale.recip())).asin();
    let angle = (edge / scale).atan() + turn;
    if angle >= std::f32::consts::FRAC_PI_2 {
        return 1.;
    }
    edge * 0.51 + scale * angle.tan() * 0.49
}

/// None means that no receiver can sample the floor texture.
pub(super) fn floor(view: &Frame, size: Vec2, batches: [&Receivers; 2]) -> Option<[u32; 4]> {
    let full = Some([0, 0, size.x as u32, size.y as u32]);
    let aspect = view.screen[0] / view.screen[1];
    let scale = view.screen[2] * vec2(1. / aspect, 1.);
    // Keep the shader's max(.16, w) inactive even after the .23 chord.
    // With folds, an eye crossing or aqueduct motion, draw all texels.
    if view.bend[2] != 0.
        || view.fabric[2] != 0.
        || view.eye_time.y.abs() < 0.2
        || batches.iter().any(|r| r.unknown)
        || (1. + scale.recip().length_squared()).sqrt().recip() < 0.41
    {
        return full;
    }
    let mut lo = Vec2::INFINITY;
    let mut hi = Vec2::NEG_INFINITY;
    for slab in batches.into_iter().flat_map(|r| &r.floors) {
        let a = slab.lo - 0.02;
        let b = slab.hi + 0.02;
        let corners = [
            vec3(a.x, 0., a.y),
            vec3(b.x, 0., a.y),
            vec3(b.x, 0., b.y),
            vec3(a.x, 0., b.y),
        ];
        if let Some((min, max)) = super::portals::receiver(view, corners) {
            lo = lo.min(min);
            hi = hi.max(max);
        }
    }
    if !lo.cmple(hi).all() {
        return None;
    }
    // Ballroom radius <= .023 UV (0.094 NDC); wet dream flagstones stretch up
    // to .088 * .96 * 1.38 = .117 UV (0.24 NDC). Add two filter texels.
    let dream = view.scene[0] == 1. || view.scene[0] == 2.;
    let pad = if dream { 0.24 } else { 0.094 };
    let edge = |x, y| {
        vec2(reach(x, scale.x, scale.y), reach(y, scale.y, scale.x)) + pad * vec2(1. / aspect, 1.)
    };
    let min = ((0.5 - 0.5 * edge(-lo.x, hi.y)) * size).floor() - 2.;
    let max = ((0.5 + 0.5 * edge(hi.x, -lo.y)) * size).ceil() + 2.;
    let a = min.max(Vec2::ZERO).as_uvec2();
    let b = max.min(size).as_uvec2();
    Some([a.x, a.y, b.x - a.x, b.y - a.y])
}

// The extended panorama can contain water beyond the navigation grid.
// Track every emitted triangle and include riverSwell's full displacement.
pub(super) fn river_bounds(asset: &dream_scenery::Asset, waves: f32) -> Vec<Bounds> {
    let pad = Vec3::Y * (0.025 * waves.abs()) + 0.02;
    let mut boxes = Vec::new();
    for part in &asset.parts {
        let point = |id: u32| Vec3::from(part.vertices[id as usize].position);
        let cell = |tri: &[u32; 3]| (point(tri[0]).xz() / 6.).floor();
        for chunk in part
            .indices
            .as_chunks::<3>()
            .0
            .chunk_by(|a, b| cell(a) == cell(b))
        {
            let mut lo = Vec3::INFINITY;
            let mut hi = Vec3::NEG_INFINITY;
            for &i in chunk.iter().flatten() {
                let p = point(i);
                lo = lo.min(p);
                hi = hi.max(p);
            }
            boxes.push(Bounds::new(lo - pad, hi + pad));
        }
    }
    boxes
}

// All rays to a water patch must pass through the interior of one real
// depth-writing slab.
fn covered(view: &Frame, b: Bounds, batches: [&Receivers; 2]) -> bool {
    let eye = view.eye_time.truncate();
    let d = b.center - eye;
    let f = view.vp.row(3).truncate();
    let z = f.dot(d);
    let dz = f.abs().dot(b.extent);
    // Include two pixels per axis at the furthest depth before projecting
    // through the slab. The same guard grows at grazing angles.
    let padded = b.extent + 6. * (z + dz).max(0.) / (view.screen[1] * view.screen[2]);
    if eye.y < 0.2 || b.center.y + padded.y > -0.1 {
        return false;
    }
    let near = eye.y / (-d.y + padded.y);
    let far = eye.y / (-d.y - padded.y);
    // Keep the occluder past near clipping, with a strict depth margin.
    // The perspective depth difference is >= .05 * (1/t - 1) / z.
    if near * (z - dz) < 0.1 || 0.05 * (1. / far - 1.) < 0.00005 * (z + dz) {
        return false;
    }
    let center = eye.xz() + d.xz() * (0.5 * (near + far));
    let extent = padded.xz() * far + d.xz().abs() * (0.5 * (far - near));
    batches.into_iter().flat_map(|r| &r.floors).any(|s| {
        s.solid
            && (center - extent - 0.125).cmpgt(s.lo).all()
            && (center + extent + 0.125).cmplt(s.hi).all()
    })
}

/// Project visible uncovered river patches into the waterline pass, keeping
/// generous wave-slope margins and falling back to the full target when close.
pub(super) fn water(
    view: &Frame,
    size: Vec2,
    batches: [&Receivers; 2],
    river: &[Bounds],
) -> Option<[u32; 4]> {
    let full = Some([0, 0, size.x as u32, size.y as u32]);
    if view.bend[2] != 0. || batches.iter().any(|r| r.unknown) {
        return full;
    }
    let f = Frustum::new(
        view,
        Some([0, 0, view.screen[0] as u32, view.screen[1] as u32]),
    );
    let mut lo = Vec2::INFINITY;
    let mut hi = Vec2::NEG_INFINITY;
    let mut any = false;
    for &b in river {
        if !f.sees(b) || covered(view, b, batches) {
            continue;
        }
        any = true;
        for i in 0..8 {
            let sign = [1, 2, 4].map(|bit| if i & bit != 0 { 1. } else { -1. });
            let clip = view.vp * (b.center + b.extent * Vec3::from_array(sign)).extend(1.);
            if clip.w < 12. || !clip.is_finite() {
                return full;
            }
            let uv = clip.xy() / clip.w * vec2(0.5, -0.5) + 0.5;
            lo = lo.min(uv);
            hi = hi.max(uv);
        }
    }
    if !any {
        return None;
    }
    let pad = vec2(0.16, 0.26);
    let a = (((lo - pad) * size).floor() - 2.)
        .max(Vec2::ZERO)
        .as_uvec2();
    let b = (((hi + pad) * size).ceil() + 2.).min(size).as_uvec2();
    if a.x >= b.x || a.y >= b.y {
        return None;
    }
    Some([a.x, a.y, b.x - a.x, b.y - a.y])
}

#[derive(Hash, PartialEq, Eq)]
struct MeshCellKey {
    pos: [i32; 3],
    style_emit: u32,
    tint: [u8; 3],
    normal_oct: u8,
}

#[derive(Hash, PartialEq, Eq)]
struct SkinCellKey {
    joint: u8,
    pos: [i32; 3],
    uv: [u8; 2],
    normal_oct: u8,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SkinKind {
    Cloth,
    Skin,
    Eye,
    Brow,
    Lash,
    Hair,
}

fn normal_octant(n: [f32; 3]) -> u8 {
    u8::from(n[0] >= 0.) | (u8::from(n[1] >= 0.) << 1) | (u8::from(n[2] >= 0.) << 2)
}

struct CellBucket<I> {
    sum: Vec3,
    count: u32,
    members: Vec<I>,
}

fn simplify_mesh_impl(
    vertices: &[Vertex],
    indices: &[u32],
    min_indices: usize,
    steps: &[f32],
    min_area_ratio: f32,
    max_out_ratio: f32,
    keep_normal_oct: bool,
) -> Option<Vec<u32>> {
    if indices.len() < min_indices {
        return None;
    }
    let tris = indices.as_chunks::<3>().0;
    let mut in_area = 0_f32;
    for &[a, b, c] in tris {
        let p0 = Vec3::from_array(vertices[a as usize].position);
        let p1 = Vec3::from_array(vertices[b as usize].position);
        let p2 = Vec3::from_array(vertices[c as usize].position);
        in_area += (p1 - p0).cross(p2 - p0).length();
    }
    if in_area <= 1e-6 {
        return None;
    }
    let mut used = vec![false; vertices.len()];
    for &idx in indices {
        used[idx as usize] = true;
    }
    for &step in steps {
        let inv = 1. / step;
        let mut cells: HashMap<MeshCellKey, CellBucket<u32>> =
            HashMap::with_capacity(vertices.len() / 4);
        for (vi, v) in vertices.iter().enumerate() {
            if !used[vi] {
                continue;
            }
            let p = Vec3::from_array(v.position);
            let style = v.params[3].round_ties_even() as u32;
            let emit = u32::from(v.params[2] > 0.);
            let key = MeshCellKey {
                pos: [
                    (p.x * inv).floor() as i32,
                    (p.y * inv).floor() as i32,
                    (p.z * inv).floor() as i32,
                ],
                style_emit: (style << 1) | emit,
                tint: [
                    (v.tint[0].clamp(0., 1.) * 5.).round() as u8,
                    (v.tint[1].clamp(0., 1.) * 5.).round() as u8,
                    (v.tint[2].clamp(0., 1.) * 5.).round() as u8,
                ],
                normal_oct: if keep_normal_oct {
                    normal_octant(v.normal)
                } else {
                    0
                },
            };
            let entry = cells.entry(key).or_insert(CellBucket {
                sum: Vec3::ZERO,
                count: 0,
                members: Vec::new(),
            });
            entry.sum += p;
            entry.count += 1;
            entry.members.push(vi as u32);
        }
        let mut remap = vec![0u32; vertices.len()];
        for CellBucket {
            sum,
            count,
            members,
        } in cells.into_values()
        {
            let center = sum / count as f32;
            let rep = members
                .iter()
                .copied()
                .min_by(|&a, &b| {
                    let da =
                        Vec3::from_array(vertices[a as usize].position).distance_squared(center);
                    let db =
                        Vec3::from_array(vertices[b as usize].position).distance_squared(center);
                    da.total_cmp(&db)
                })
                .unwrap();
            for m in members {
                remap[m as usize] = rep;
            }
        }
        let mut out = Vec::with_capacity(indices.len() / 3);
        let mut out_area = 0_f32;
        for &[a, b, c] in tris {
            let ra = remap[a as usize];
            let rb = remap[b as usize];
            let rc = remap[c as usize];
            if ra == rb || rb == rc || rc == ra {
                continue;
            }
            let p0 = Vec3::from_array(vertices[ra as usize].position);
            let p1 = Vec3::from_array(vertices[rb as usize].position);
            let p2 = Vec3::from_array(vertices[rc as usize].position);
            out_area += (p1 - p0).cross(p2 - p0).length();
            out.extend_from_slice(&[ra, rb, rc]);
        }
        if out_area >= min_area_ratio * in_area
            && (out.len() as f32) <= (indices.len() as f32) * max_out_ratio
        {
            return Some(out);
        }
    }
    None
}

/// Watertight vertex-clustering LOD index buffer for blurred floor reflections.
/// Preserves topology (no cracks/holes) and references existing vertices.
pub(super) fn simplify_mesh(vertices: &[Vertex], indices: &[u32], cell_m: f32) -> Option<Vec<u32>> {
    simplify_mesh_impl(
        vertices,
        indices,
        9_000,
        &[cell_m, cell_m * 0.5],
        0.70,
        0.60,
        false,
    )
}

/// Build up to two normal-preserving watertight distance stand-in index lists
/// (6 mm and 17 mm cells) for heavy rigid scene props without authored coarse
/// meshes, returning `(feature_radius, levels)` so transitions occur below
/// ~0.5 px vertex error.
pub(super) fn simplify_mesh_stand_ins(
    vertices: &[Vertex],
    indices: &[u32],
) -> (f32, Vec<Vec<u32>>) {
    let mut levels = Vec::new();
    if let Some(l1) = simplify_mesh_impl(vertices, indices, 4_500, &[0.006], 0.80, 0.78, true) {
        let l2 = simplify_mesh_impl(vertices, indices, 4_500, &[0.017], 0.72, 0.55, true)
            .filter(|ids| ids.len() * 100 <= l1.len() * 75);
        levels.push(l1);
        if let Some(l2) = l2 {
            levels.push(l2);
        }
        return (35. * 0.006, levels);
    }
    // Blended triangles in one tile shade one after another, so tulle fallen in a
    // heap holds up the whole frame until its folds are about two pixels wide.
    let tulle = vertices.iter().all(|v| v.params[3] == 151.);
    let cell = if tulle { 0.03 } else { 0.017 };
    if let Some(l2) = simplify_mesh_impl(vertices, indices, 4_500, &[cell], 0.75, 0.65, !tulle) {
        levels.push(l2);
        // Scale feature to 35x the 17 mm cell so the single level activates at
        // ~17.7 m (~0.6 px half-cell error at 42 px) rather than 6.25 m.
        return (35. * 0.017, levels);
    }
    (0., levels)
}

fn cluster_skin_part(
    vertices: &[SkinVertex],
    slice: &[u16],
    step: f32,
    uv_bins: f32,
    seen: &mut [bool],
    remap: &mut [u16],
    out: &mut Vec<u16>,
) {
    let inv = 1. / step;
    let tris = slice.as_chunks::<3>().0;
    seen.fill(false);
    let mut cells: HashMap<SkinCellKey, CellBucket<u16>> = HashMap::with_capacity(slice.len() / 6);
    for &idx in slice {
        let vi = idx as usize;
        if seen[vi] {
            continue;
        }
        seen[vi] = true;
        let v = &vertices[vi];
        let p = Vec3::from_array(v.pos);
        let mut dom = 0usize;
        for k in 1..4 {
            if v.weights[k] > v.weights[dom] {
                dom = k;
            }
        }
        let key = SkinCellKey {
            joint: v.joints[dom],
            pos: [
                (p.x * inv).floor() as i32,
                (p.y * inv).floor() as i32,
                (p.z * inv).floor() as i32,
            ],
            uv: [
                (v.uv[0].clamp(0., 1.) * uv_bins).floor() as u8,
                (v.uv[1].clamp(0., 1.) * uv_bins).floor() as u8,
            ],
            normal_oct: normal_octant(v.normal),
        };
        let entry = cells.entry(key).or_insert(CellBucket {
            sum: Vec3::ZERO,
            count: 0,
            members: Vec::new(),
        });
        entry.sum += p;
        entry.count += 1;
        entry.members.push(idx);
    }
    for CellBucket {
        sum,
        count,
        members,
    } in cells.into_values()
    {
        let center = sum / count as f32;
        let rep = members
            .iter()
            .copied()
            .min_by(|&a, &b| {
                let da = Vec3::from_array(vertices[a as usize].pos).distance_squared(center);
                let db = Vec3::from_array(vertices[b as usize].pos).distance_squared(center);
                da.total_cmp(&db)
            })
            .unwrap();
        for m in members {
            remap[m as usize] = rep;
        }
    }
    for &[a, b, c] in tris {
        let ra = remap[a as usize];
        let rb = remap[b as usize];
        let rc = remap[c as usize];
        if ra != rb && rb != rc && rc != ra {
            out.extend_from_slice(&[ra, rb, rc]);
        }
    }
}

pub(super) struct SkinLodSpec {
    pub(super) skin_step: f32,
    pub(super) cloth_step: f32,
    pub(super) uv_bins: f32,
    pub(super) hair_keep: f32,
    pub(super) keep_eyes: bool,
    pub(super) keep_brows: bool,
}

/// Build a watertight LOD index buffer for one actor, preserving normal
/// octants, dominant joints, UV islands, and optional facial details.
pub(super) fn simplify_skin(
    vertices: &[SkinVertex],
    indices: &[u16],
    parts: &[(Range<u32>, SkinKind)],
    spec: SkinLodSpec,
) -> (Vec<u16>, Vec<Range<u32>>) {
    let mut out = Vec::with_capacity(indices.len() / 3);
    let mut ranges = Vec::with_capacity(parts.len());
    let mut seen = vec![false; vertices.len()];
    let mut remap = vec![0u16; vertices.len()];
    for &(ref range, kind) in parts {
        let start = out.len() as u32;
        let slice = &indices[range.start as usize..range.end as usize];
        match kind {
            SkinKind::Lash => {}
            SkinKind::Eye if spec.keep_eyes => out.extend_from_slice(slice),
            SkinKind::Brow if spec.keep_brows => out.extend_from_slice(slice),
            SkinKind::Eye | SkinKind::Brow => {}
            SkinKind::Hair => {
                // Procedural hair locks encode strand tangents and widths per vertex
                // in unordered ribbons; keep a thinned prefix instead of clustering.
                let keep = ((slice.len() / 3) as f32 * spec.hair_keep) as usize * 3;
                out.extend_from_slice(&slice[..keep]);
            }
            SkinKind::Skin => {
                cluster_skin_part(
                    vertices,
                    slice,
                    spec.skin_step,
                    spec.uv_bins,
                    &mut seen,
                    &mut remap,
                    &mut out,
                );
            }
            SkinKind::Cloth => {
                cluster_skin_part(
                    vertices,
                    slice,
                    spec.cloth_step,
                    spec.uv_bins,
                    &mut seen,
                    &mut remap,
                    &mut out,
                );
            }
        }
        ranges.push(start..out.len() as u32);
    }
    (out, ranges)
}

/// Streetwear for more than a few steps away.
pub(super) fn simplify_outfit(o: &Outfit) -> (Vec<u16>, [Range<u32>; PIECES]) {
    let pieces = o.pieces.clone().map(|p| (p, SkinKind::Cloth));
    let spec = SkinLodSpec {
        skin_step: 0.,
        cloth_step: 0.018,
        uv_bins: 1.,
        hair_keep: 0.,
        keep_eyes: false,
        keep_brows: false,
    };
    let (indices, pieces) = simplify_skin(&o.vertices, &o.indices, &pieces, spec);
    (indices, pieces.try_into().unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::Camera;
    use bytemuck::Zeroable;
    use glam::{Mat4, Vec4Swizzles};

    fn view(pitch: f32, roll: f32) -> Frame {
        let c = Camera {
            pitch,
            roll,
            ..Default::default()
        };
        Frame {
            vp: c.matrix(2263, 1414),
            eye_time: Vec4::new(c.p.x, c.eye, c.p.y, 0.),
            screen: [2263., 1414., 1. / 29.5_f32.to_radians().tan(), 0.],
            clip: Vec4::W,
            ..Frame::zeroed()
        }
    }

    fn slab(x: f32) -> Instance {
        Instance {
            transform: Mat4::from_translation(vec3(x, -0.05, 0.))
                * Mat4::from_scale(vec3(10., 0.1, 20.)),
            params: [0.28, 0.19, 0., 1.],
            ..Instance::zeroed()
        }
    }

    #[test]
    fn only_a_solid_unbroken_deck_can_hide_a_river() {
        let mut room = Receivers::default();
        let other = Receivers::default();
        let mut v = view(-0.06, 0.);
        let size = vec2(565., 353.);
        let river = [Bounds::new(vec3(-1., -12., -44.), vec3(1., -11., -40.))];
        assert!(water(&v, size, [&room, &other], &river).is_some());
        for (x, opaque, visible) in [(5., true, false), (5.001, true, true), (5., false, true)] {
            room.clear();
            room.add(Shape::Block, &[slab(-5.), slab(x)], opaque, false);
            assert_eq!(water(&v, size, [&room, &other], &river).is_some(), visible);
        }
        // Platform coping slabs sit 18 mm above y=0 (> 16 mm marble_floor cutoff)
        // and must not set `unknown` or disable floor scissor / river occlusion.
        let mut coping = slab(0.);
        coping.transform = glam::Mat4::from_translation(vec3(1.88, 0.010, 0.))
            * glam::Mat4::from_scale(vec3(0.472, 0.016, 0.478));
        room.clear();
        room.add(Shape::Block, &[slab(-5.), slab(5.), coping], true, false);
        assert!(!room.unknown);
        assert!(water(&v, size, [&room, &other], &river).is_none());

        room.clear();
        room.add(Shape::Block, &[slab(0.)], true, false);
        v.bend[2] = 0.01;
        assert_eq!(
            water(&v, size, [&room, &other], &river),
            Some([0, 0, 565, 353])
        );
        assert_eq!(
            floor(&v, vec2(1131., 707.), [&room, &other]),
            Some([0, 0, 1131, 707])
        );
    }

    #[test]
    fn sky_misses_the_floor_but_moving_and_near_receivers_keep_all_texels() {
        let mut room = Receivers::default();
        let other = Receivers::default();
        let v = view(1.3, 0.);
        room.add(Shape::Block, &[slab(0.)], true, false);
        assert_eq!(floor(&v, vec2(1131., 707.), [&room, &other]), None);
        let mut moving = slab(0.);
        moving.motion[3] = -2.;
        room.add(Shape::Block, &[moving], false, false);
        assert_eq!(
            floor(&v, vec2(1131., 707.), [&room, &other]),
            Some([0, 0, 1131, 707])
        );
        room.clear();
        let mut crossing = v;
        crossing.eye_time.y = 0.02;
        assert_eq!(
            floor(&crossing, vec2(1131., 707.), [&room, &other]),
            Some([0, 0, 1131, 707])
        );
    }

    #[test]
    fn ceiling_smoke_keeps_tight_floor_and_skips_waterline() {
        let mut room = Receivers::default();
        let mut foreground = Receivers::default();
        let v = view(1.3, 0.);
        room.add(Shape::Block, &[slab(0.)], true, false);
        let mut smoke = slab(0.);
        smoke.params = [4., 0., 0., 185.];
        smoke.motion = [0., 7.28, 0., -2.];
        foreground.add(Shape::Plane, &[smoke], false, false);
        assert_eq!(floor(&v, vec2(1131., 707.), [&room, &foreground]), None);
        let river = [Bounds {
            center: vec3(0., -10., -40.),
            extent: vec3(20., 1., 10.),
        }];
        assert!(water(&v, vec2(565., 353.), [&room, &foreground], &river).is_none());
    }

    #[test]
    fn rolled_floor_keeps_perturbed_rays_and_roughness_taps() {
        let mut room = Receivers::default();
        room.add(Shape::Block, &[slab(0.)], true, false);
        let other = Receivers::default();
        for size in [vec2(1131., 707.), vec2(754., 471.), vec2(565., 353.)] {
            let uv = |q: Vec4| 0.5 + vec2(0.5, -0.5) * q.xy() / q.w;
            let mut partial = 0;
            for roll in [0., 0.41, 1.57, 2.64, 3.12] {
                let v = view(0.15, roll);
                let [x, y, w, h] = floor(&v, size, [&room, &other]).unwrap();
                assert!(x + w <= size.x as u32 && y + h <= size.y as u32);
                partial += usize::from(w < size.x as u32 || h < size.y as u32);
                let mut samples = 0;
                for i in -5..=5 {
                    for j in -10..=9 {
                        let p = vec3(i as f32, 0., j as f32);
                        let clip = v.vp * p.extend(1.);
                        if clip.w < 0.05 || clip.xy().abs().max_element() > clip.w {
                            continue;
                        }
                        for slope in [-0.0778, 0.0778] {
                            let n = vec3(slope, 1., 0.0778).normalize();
                            let ray = (p - v.eye_time.truncate())
                                .normalize()
                                .reflect(n)
                                .reflect(Vec3::Y);
                            let center = uv(clip).lerp(uv(v.vp * ray.extend(0.)), 0.49);
                            samples += 1;
                            for sign in [-1., 1.] {
                                let q = (center + sign * 0.0467 * vec2(1414. / 2263., 1.)) * size;
                                let pixel = q.clamp(Vec2::ZERO, size - 1.).as_uvec2();
                                assert!(
                                    (x..x + w).contains(&pixel.x) && (y..y + h).contains(&pixel.y)
                                );
                            }
                        }
                    }
                }
                assert!(samples > 0);
            }
            assert!(partial >= 3);
        }
    }
}
