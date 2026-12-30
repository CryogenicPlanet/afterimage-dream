//! Per-camera visibility for venue, foreground and costume geometry.
//! Only omit complete, consecutive index or instance ranges. Equal-depth
//! detail and translucent surfaces keep their original submission order.
use super::{Frame, Geometry, Instances, Mesh, Shape, gpu};
use crate::{
    geometry::Instance,
    wardrobe::{PALETTE, SkinVertex},
};
use dream_scenery::vista::Bend;
use glam::{Mat4, Vec2, Vec3, Vec4, Vec4Swizzles};
use std::{collections::BTreeMap, ops::Range};

#[derive(Clone, Copy)]
pub(super) struct Bounds {
    center: Vec3,
    extent: Vec3,
}

impl Bounds {
    fn new(lo: Vec3, hi: Vec3) -> Self {
        Self {
            center: (lo + hi) * 0.5,
            extent: (hi - lo) * 0.5,
        }
    }

    fn transformed(self, m: Mat4) -> Self {
        let e = self.extent;
        Self {
            center: m.transform_point3(self.center),
            // Support the shears, reflections and non-uniform scales used by
            // the galleries. Leave a small guard for GPU arithmetic.
            extent: m.x_axis.truncate().abs() * e.x
                + m.y_axis.truncate().abs() * e.y
                + m.z_axis.truncate().abs() * e.z
                + 0.012,
        }
    }

    fn enclosing(boxes: impl Iterator<Item = Self>) -> Self {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        for b in boxes {
            lo = lo.min(b.center - b.extent);
            hi = hi.max(b.center + b.extent);
        }
        Self::new(lo, hi)
    }

    fn intersects(self, planes: &[Vec4]) -> bool {
        !planes
            .iter()
            .any(|p| p.dot(self.center.extend(1.)) + p.truncate().abs().dot(self.extent) < -0.0001)
    }
}

pub(super) struct Frustum {
    planes: [Vec4; 7],
    bend: Bend,
}
impl Frustum {
    pub fn new(view: &Frame, window: Option<[u32; 4]>) -> Self {
        let [x, y, z, w] = view.vp.transpose().to_cols_array_2d().map(Vec4::from_array);
        // Leave two texels around a portal or a bilinear mirror lookup.
        let [l, r, t, b] = window.map_or([-1., 1., 1., -1.], |[a, b, c, d]| {
            let dx = 2. / view.screen[0];
            let dy = 2. / view.screen[1];
            [
                (a as f32 - 2.) * dx - 1.,
                ((a + c) as f32 + 2.) * dx - 1.,
                1. - (b as f32 - 2.) * dy,
                1. - ((b + d) as f32 + 2.) * dy,
            ]
        });
        Self {
            planes: [
                x - w * l,
                w * r - x,
                y - w * b,
                w * t - y,
                z,
                w - z,
                view.clip,
            ],
            bend: Bend {
                bend: view.bend,
                hinge: view.hinge,
            },
        }
    }

    fn sees(&self, mut b: Bounds) -> bool {
        if self.bend.bend[2] != 0. {
            (b.center, b.extent) = self.bend.bounds(b.center, b.extent);
        }
        b.intersects(&self.planes)
    }

    // The source has already followed its instance and the scenery fold.
    pub fn sees_light(&self, light: Vec4) -> bool {
        Bounds {
            center: light.truncate(),
            extent: Vec3::splat(light.w),
        }
        .intersects(&self.planes)
    }

    // person() uses the posed palette directly, without the scenery fold.
    pub fn sees_skin(&self, posed: Option<Bounds>) -> bool {
        posed.is_none_or(|b| b.intersects(&self.planes[..6]))
    }
}

#[derive(Default)]
pub(super) struct Pieces {
    local: Vec<Bounds>,
    silver: bool,
}
impl Pieces {
    fn stride(n: u32) -> u32 {
        // A long train may span several bays. Leave small props intact.
        if n >= 3 * 12_000 { 3 * 768 } else { n }
    }

    pub fn new(mesh: &Mesh) -> Self {
        let mut silver = false;
        let mut sway = Vec3::ZERO;
        let mut rigid = true;
        for v in &mesh.vertices {
            match v.params[3] as u32 {
                // scenery_motion() wind in local metres. Its Y term scales
                // with V, which need not be normalized on an authored mesh.
                112..=114 => sway = sway.max(Vec3::new(0.06, 0.015 * v.uv[1].abs(), 0.02)),
                115..=118 | 120 => rigid = false,
                123 => silver = true,
                _ => {}
            }
        }
        let mut local = Vec::new();
        if rigid {
            let stride = Self::stride(mesh.indices.len() as u32);
            for indices in mesh.indices.chunks(stride as usize) {
                let mut lo = Vec3::splat(f32::INFINITY);
                let mut hi = -lo;
                for &i in indices {
                    let p = Vec3::from_array(mesh.vertices[i as usize].position);
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
                local.push(Bounds::new(lo - sway, hi + sway));
            }
        }
        Self { local, silver }
    }
}

#[derive(Clone)]
struct Span {
    indices: Range<u32>,
    rows: Range<u32>,
    bounds: Option<Bounds>,
}

#[derive(Default)]
pub(super) struct Groups {
    spans: Vec<Span>,
    draws: Vec<Range<usize>>,
    silver: Vec<Option<Bounds>>,
}

impl Groups {
    pub fn clear(&mut self) {
        self.spans.clear();
        self.draws.clear();
        self.silver.clear();
    }

    pub fn add(&mut self, mesh: &Geometry, rows: &[Instance], start: u32) {
        let n = mesh.n;
        let pieces = &mesh.pieces;
        let first = self.spans.len();
        let stride = Pieces::stride(n);
        // Keep tiny neighboring trims together. Never reorder even duplicates.
        let group = (3 * 960 / n).clamp(1, 8) as usize;
        let mut base = start;
        for chunk in rows.chunks(group) {
            let end = base + chunk.len() as u32;
            // Leave shader-driven water, articulated motion, spinning pieces,
            // comb-pinned veils, fire and swaying stands unculled.
            if pieces.local.is_empty()
                || chunk.iter().any(|i| {
                    i.motion != [0.; 4]
                        || matches!(
                            i.params[3].round_ties_even() as u32,
                            7 | 10 | 36 | 37 | 100..
                        )
                })
            {
                self.spans.push(Span {
                    indices: 0..n,
                    rows: base..end,
                    bounds: None,
                });
            } else {
                for (j, piece) in pieces.local.iter().enumerate() {
                    let a = j as u32 * stride;
                    let bounds =
                        Bounds::enclosing(chunk.iter().map(|i| piece.transformed(i.transform)));
                    self.spans.push(Span {
                        indices: a..(a + stride).min(n),
                        rows: base..end,
                        bounds: Some(bounds),
                    });
                }
            }
            base = end;
        }
        if pieces.silver || rows.iter().any(|i| i.params[3].round_ties_even() == 123.) {
            self.silver
                .extend(self.spans[first..].iter().map(|s| s.bounds));
        }
        self.draws.push(first..self.spans.len());
    }

    fn visible(
        &self,
        index: usize,
        view: &Frustum,
        mut submit: impl FnMut(Range<u32>, Range<u32>),
    ) {
        let mut run: Option<(Range<u32>, Range<u32>)> = None;
        for span in &self.spans[self.draws[index].clone()] {
            if span.bounds.is_some_and(|b| !view.sees(b)) {
                continue;
            }
            if let Some((i, rows)) = &mut run {
                if *i == span.indices && rows.end == span.rows.start {
                    rows.end = span.rows.end;
                    continue;
                }
                if *rows == span.rows && i.end == span.indices.start {
                    i.end = span.indices.end;
                    continue;
                }
                submit(i.clone(), rows.clone());
            }
            run = Some((span.indices.clone(), span.rows.clone()));
        }
        if let Some((i, rows)) = run {
            submit(i, rows)
        }
    }
}

impl Instances {
    // Discard distant venue spans once per light. Reuse the remaining
    // ordered ranges for all six faces, including the regular frustum test.
    pub(super) fn near_lamp(&self, lamp: Vec4, bend: Bend) -> Self {
        let mut filtered = Self::scene();
        let source = self.groups.as_ref().unwrap();
        let target = filtered.groups.as_mut().unwrap();
        filtered.buffer = self.buffer.clone();
        for (index, draw) in self.draws[..self.alpha_start].iter().enumerate() {
            let start = target.spans.len();
            for span in &source.spans[source.draws[index].clone()] {
                if let Some(mut b) = span.bounds {
                    if bend.bend[2] != 0. {
                        (b.center, b.extent) = bend.bounds(b.center, b.extent);
                    }
                    let closest = ((b.center - lamp.truncate()).abs() - b.extent).max(Vec3::ZERO);
                    if closest.length_squared() > (lamp.w + 0.08).powi(2) {
                        continue;
                    }
                }
                target.spans.push(span.clone());
            }
            if start < target.spans.len() {
                target.draws.push(start..target.spans.len());
                filtered.draws.push(draw.clone());
            }
        }
        filtered.alpha_start = filtered.draws.len();
        filtered
    }

    pub(super) fn colour(
        &self,
        r: &mut gpu::RenderPass,
        meshes: &BTreeMap<Shape, Geometry>,
        alpha: bool,
        view: &Frustum,
    ) {
        let Some(buffer) = &self.buffer else { return };
        let groups = self.groups.as_ref().unwrap();
        let calls = if alpha {
            self.alpha_start..self.draws.len()
        } else {
            0..self.alpha_start
        };
        r.set_vertex_buffer(1, buffer.slice(..));
        for index in calls {
            let mut bound = false;
            groups.visible(index, view, |indices, rows| {
                if !bound {
                    let m = &meshes[&self.draws[index].0];
                    r.set_vertex_buffer(0, m.v.slice(..));
                    r.set_index_buffer(m.i.slice(..), gpu::IndexFormat::Uint32);
                    bound = true;
                }
                r.draw_indexed(indices, 0, rows);
            });
        }
    }
}

// roomPixel() samples silver at the main screen UV on material 123. Include
// every possible receiver, even a second coplanar mirror during a portrait.
// A fold, moving receiver or eye-plane crossing falls back to the full view.
pub(super) fn mirror(view: &Frame, room: &Instances, foreground: &Instances) -> Option<[u32; 4]> {
    if view.bend[2] != 0. {
        return None;
    }
    let size = (Vec2::new(view.screen[0], view.screen[1]) * 0.5).floor();
    let mut lo = size;
    let mut hi = Vec2::ZERO;
    for batch in [room, foreground] {
        for &bounds in &batch.groups.as_ref()?.silver {
            let b = bounds?;
            for i in 0..8 {
                let sign = [1, 2, 4].map(|bit| if i & bit != 0 { 1. } else { -1. });
                let clip = view.vp * (b.center + b.extent * Vec3::from_array(sign)).extend(1.);
                if clip.w < 0.05 || !clip.is_finite() {
                    return None;
                }
                let uv = (clip.xy() / clip.w * Vec2::new(0.5, -0.5) + 0.5) * size;
                lo = lo.min(uv);
                hi = hi.max(uv);
            }
        }
    }
    if !lo.cmplt(hi).all() {
        return None;
    }
    let min = lo.floor().max(Vec2::ZERO).as_uvec2();
    let max = hi.ceil().min(size).as_uvec2();
    Some([min.x, min.y, max.x - min.x, max.y - min.y])
}

// The normalized skinned position lies in the convex hull of the positions
// transformed by every joint with nonzero weight. Keep the bridal train with
// its floor clamp and caught_satin displacement on the original draw path.
pub(super) struct Joints(Vec<(usize, Bounds)>);
impl Joints {
    pub fn new(vertices: &[SkinVertex]) -> Self {
        let mut lo = [Vec3::splat(f32::INFINITY); PALETTE];
        let mut hi = [Vec3::splat(f32::NEG_INFINITY); PALETTE];
        for v in vertices {
            let p = Vec3::from_array(v.pos);
            for (&weight, &joint) in v.weights.iter().zip(&v.joints) {
                if weight < 0. {
                    return Self(Vec::new());
                }
                if weight > 0. {
                    let j = joint as usize;
                    lo[j] = lo[j].min(p);
                    hi[j] = hi[j].max(p);
                }
            }
        }
        Self(
            (0..PALETTE)
                .filter(|&j| lo[j].is_finite())
                .map(|j| (j, Bounds::new(lo[j], hi[j])))
                .collect(),
        )
    }
    pub fn posed(&self, bones: &[Mat4; PALETTE]) -> Option<Bounds> {
        (!self.0.is_empty())
            .then(|| Bounds::enclosing(self.0.iter().map(|&(j, b)| b.transformed(bones[j]))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytemuck::Zeroable;
    use dream_scenery::vista::{Fold, Site};
    use glam::vec3;

    fn camera() -> Frame {
        Frame {
            vp: Mat4::perspective_rh(59_f32.to_radians(), 1.6, 0.05, 160.),
            screen: [1600., 1000., 0., 0.],
            clip: Vec4::W,
            ..Frame::zeroed()
        }
    }

    fn point(center: Vec3) -> Bounds {
        Bounds {
            center,
            extent: Vec3::splat(0.01),
        }
    }

    #[test]
    fn cut_keeps_the_correct_quadrant_and_crossing_geometry() {
        let mut frame = camera();
        let cut = Frustum::new(&frame, Some([800, 0, 800, 500]));
        assert!(cut.sees(point(vec3(1., 1., -3.))));
        assert!(cut.sees(point(vec3(-0.005, -0.005, -3.))));
        assert!(!cut.sees(point(vec3(-1., 1., -3.))));
        assert!(!cut.sees(point(vec3(1., -1., -3.))));
        assert!(!cut.sees(point(vec3(1., 1., 3.))));
        frame.clip = Vec4::X;
        let mirror = Frustum::new(&frame, None);
        assert!(!mirror.sees(point(vec3(-1., 0., -3.))));
        let mut shear = Mat4::from_translation(vec3(-2., 0., -3.));
        shear.x_axis = -Vec4::X;
        shear.y_axis = Vec4::Y + 3. * Vec4::X;
        assert!(mirror.sees(Bounds::new(-Vec3::ONE, Vec3::ONE).transformed(shear)));
    }

    #[test]
    fn fold_returns_a_distant_mesh_to_the_frame() {
        let mut frame = camera();
        let fold = Fold::default().bend(Site::new(Vec2::ZERO, Vec2::ONE, 1.), 1.);
        let p = vec3(0., 1., -70.);
        let q = fold.point(p);
        frame.vp *= Mat4::look_at_rh(q + Vec3::X, q, Vec3::Y);
        assert!(!Frustum::new(&frame, None).sees(point(p)));
        frame.bend = fold.bend;
        frame.hinge = fold.hinge;
        assert!(Frustum::new(&frame, None).sees(point(p)));
    }

    #[test]
    fn ordered_runs_keep_motion_and_do_not_bridge_rejected_indices() {
        let mut groups = Groups::default();
        let on = Some(point(-Vec3::Z));
        let off = Some(point(Vec3::Z));
        for (i, bounds) in [on, None, off, on, on].into_iter().enumerate() {
            let start = 3 * i as u32;
            groups.spans.push(Span {
                indices: start..start + 3,
                rows: 0..1,
                bounds,
            });
        }
        groups.draws.push(0..5);
        let mut runs = Vec::new();
        groups.visible(0, &Frustum::new(&camera(), None), |i, r| runs.push((i, r)));
        assert_eq!(runs, [(0..6, 0..1), (9..15, 0..1)]);
    }

    #[test]
    fn include_other_receivers_and_fall_back_at_the_eye() {
        let frame = camera();
        let mut a = Instances::scene();
        let mut b = Instances::scene();
        a.groups
            .as_mut()
            .unwrap()
            .silver
            .push(Some(point(vec3(-1., 0., -2.))));
        b.groups
            .as_mut()
            .unwrap()
            .silver
            .push(Some(point(vec3(1., 0., -2.))));
        let [x, _, width, _] = mirror(&frame, &a, &b).unwrap();
        assert!(x < 200 && x + width > 600);
        b.groups
            .as_mut()
            .unwrap()
            .silver
            .push(Some(point(Vec3::ZERO)));
        assert!(mirror(&frame, &a, &b).is_none());
    }

    #[test]
    fn joint_envelope_contains_interpolated_costume() {
        let mut v = SkinVertex {
            weights: [0.5, 0.5, 0., 0.],
            joints: [0, 1, 0, 0],
            ..SkinVertex::zeroed()
        };
        let mut bones = [Mat4::IDENTITY; PALETTE];
        bones[0] = Mat4::from_translation(vec3(-6., 0., -3.));
        bones[1] = Mat4::from_translation(vec3(6., 0., -3.));
        let frustum = Frustum::new(&camera(), None);
        let joints = Joints::new(&[v]);
        assert!(frustum.sees_skin(joints.posed(&bones)));
        bones[0] = bones[1];
        assert!(!frustum.sees_skin(joints.posed(&bones)));
        v.weights = [-0.1, 1.1, 0., 0.];
        assert!(frustum.sees_skin(Joints::new(&[v]).posed(&bones)));
    }
}
