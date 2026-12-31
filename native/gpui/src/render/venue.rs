//! Per-camera visibility for venue, foreground and costume geometry.
//! Only omit complete, consecutive index or instance ranges. Equal-depth
//! detail and translucent surfaces keep their original submission order.
use super::{DrawTier, Frame, Geometry, Instances, LightPoint, Mesh, Shape, gpu};
use crate::{
    geometry::Instance,
    wardrobe::{BONES, PALETTE, SkinVertex},
};
use dream_scenery::vista::Bend;
use glam::{Mat4, Vec2, Vec3, Vec4, Vec4Swizzles};
use std::{collections::BTreeMap, ops::Range};

#[derive(Clone, Copy)]
pub(super) struct Bounds {
    pub(super) center: Vec3,
    pub(super) extent: Vec3,
}

impl Bounds {
    pub(super) fn new(lo: Vec3, hi: Vec3) -> Self {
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

    fn pad(self, margin: Vec3) -> Self {
        Self {
            center: self.center,
            extent: self.extent + margin,
        }
    }

    fn clamp_min_y(self, y: f32) -> Self {
        let lo = self.center - self.extent;
        if lo.y >= y {
            return self;
        }
        let mut hi = self.center + self.extent;
        hi.y = hi.y.max(y);
        Self::new(lo, hi)
    }

    fn intersects(self, planes: &[Vec4]) -> bool {
        !planes
            .iter()
            .any(|p| p.dot(self.center.extend(1.)) + p.truncate().abs().dot(self.extent) < -0.0001)
    }

    fn contained(self, planes: &[Vec4]) -> bool {
        planes
            .iter()
            .all(|p| p.dot(self.center.extend(1.)) - p.truncate().abs().dot(self.extent) >= 0.0001)
    }
}

pub(super) struct Frustum {
    pub(super) planes: [Vec4; 7],
    pub(super) bend: Bend,
    w_plane: Vec4,
    focal_pixels: f32,
    ndc_step: Vec2,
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
            w_plane: w,
            focal_pixels: view.screen[1] * view.screen[2] * 0.5,
            ndc_step: Vec2::new(1. / view.screen[0].max(1.), 1. / view.screen[1].max(1.)),
        }
    }

    /// Which stand-in replaces detail of this radius (w) at this place.
    /// For mid-size props (radius <= 4.5 m), measure from the nearest point of
    /// the bounds so close props never drop detail while you stand beside them.
    fn stand_in(&self, at: Vec4, whole: Option<Bounds>) -> usize {
        let depth = match whole.filter(|b| b.extent.max_element() <= 4.5) {
            Some(mut b) => {
                if self.bend.bend[2] != 0. {
                    (b.center, b.extent) = self.bend.bounds(b.center, b.extent);
                }
                (self.w_plane.dot(b.center.extend(1.))
                    - self.w_plane.truncate().abs().dot(b.extent))
                .max(0.01)
            }
            None => self.w_plane.dot(at.truncate().extend(1.)).max(0.01),
        };
        let pixels = self.focal_pixels * at.w / depth;
        usize::from(pixels < 42.) + usize::from(pixels < 15.)
    }

    /// Positive beyond the depth at which a face-on feature spans one pixel.
    pub(super) fn detail_plane(&self, metres: f32) -> Vec4 {
        self.w_plane - Vec4::W * (metres * self.focal_pixels)
    }

    // Match from_light(p) in hotel.wgsl for the fixed overhead shadow atlas.
    pub fn key_shadow() -> Self {
        let x = Vec4::new(1. / 26., 0.41 / 26., 0., 0.);
        let y = Vec4::new(0., -0.28 / 19., 1. / 19., 0.);
        let z = Vec4::new(0., -0.1, 0., 0.93);
        let w = Vec4::W;
        Self {
            planes: [x + w, w - x, y + w, w - y, z, w - z, Vec4::W],
            bend: Bend::default(),
            w_plane: w,
            focal_pixels: f32::MAX,
            ndc_step: Vec2::ZERO,
        }
    }

    pub(super) fn sees(&self, mut b: Bounds) -> bool {
        if self.bend.bend[2] != 0. {
            (b.center, b.extent) = self.bend.bounds(b.center, b.extent);
        }
        b.intersects(&self.planes)
    }

    /// True when every point of `b` lies strictly on the kept side of `clip`,
    /// so the fragment shader never needs to evaluate `clipped(p)` / `discard`.
    pub(super) fn strictly_inside_clip(&self, mut b: Bounds) -> bool {
        if self.planes[6] == Vec4::W {
            return true;
        }
        if self.bend.bend[2] != 0. {
            (b.center, b.extent) = self.bend.bounds(b.center, b.extent);
        }
        let p = self.planes[6];
        p.dot(b.center.extend(1.)) - p.truncate().abs().dot(b.extent) >= 0.004
    }

    // The source has already followed its instance and the scenery fold.
    pub fn sees_light(&self, light: Vec4) -> bool {
        Bounds {
            center: light.truncate(),
            extent: Vec3::splat(light.w),
        }
        .intersects(&self.planes)
    }

    pub fn sees_beam(&self, bounds: Bounds) -> bool {
        bounds.intersects(&self.planes)
    }

    // person() uses the posed palette directly, without the scenery fold.
    // clothDepth and clothPixel discard all fragments with dot(f.clip, p) < .002.
    pub fn sees_skin(&self, posed: Option<Bounds>) -> bool {
        posed.is_none_or(|b| b.intersects(&self.planes))
    }

    pub fn contains_skin(&self, posed: Option<Bounds>) -> bool {
        posed.is_some_and(|b| b.contained(&self.planes))
    }

    // Match coatGrain() displacement, billboard expansion, clip plane and
    // clip.w cutoffs (discard < .23; additive energy vanishes by >= 18).
    pub fn sees_grain(&self, posed: Option<Bounds>, view: &Frame) -> bool {
        let Some(b) = posed else { return true };
        let memory = 0.27 * view.focus[3].max(view.scene[3]).max(0.);
        let mut world_pad = 0.03 + 0.035 * memory;
        if view.flux[0] > 0. {
            world_pad = world_pad.max(0.48 * view.flux[0].sqrt() + 0.08);
        }
        let b = b.pad(Vec3::splat(world_pad));
        if self.planes[6].dot(b.center.extend(1.)) + self.planes[6].truncate().abs().dot(b.extent)
            < 0.002
        {
            return false;
        }
        let w_c = self.w_plane.dot(b.center.extend(1.));
        let w_r = self.w_plane.truncate().abs().dot(b.extent);
        if w_c + w_r < 0.22 || w_c - w_r >= 18.05 {
            return false;
        }
        let pixel_pitch = (view.screen[1] / 840.).clamp(0.34, 2.5);
        let fine_max = (5.2 * pixel_pitch).max(1.55);
        let mut pad_x = fine_max * (14. + 14. * memory);
        let mut pad_y = fine_max * 9.;
        if view.flux[0] > 0. {
            pad_x = pad_x.max(158.);
            pad_y = pad_y.max(158.);
        }
        let mx = (pad_x + 2.) * self.ndc_step.x;
        let my = (pad_y + 2.) * self.ndc_step.y;
        let padded = [
            self.planes[0] + self.w_plane * mx,
            self.planes[1] + self.w_plane * mx,
            self.planes[2] + self.w_plane * my,
            self.planes[3] + self.w_plane * my,
            self.planes[4],
            self.planes[5],
        ];
        b.intersects(&padded)
    }

    // Match sprites() drift, scenery fold, clip plane, smoothstep(.18,.85,w)
    // and clamped billboard radius for static prism fields.
    pub fn sees_light_bucket(&self, mut b: Bounds, radius: f32) -> bool {
        if self.bend.bend[2] != 0. {
            (b.center, b.extent) = self.bend.bounds(b.center, b.extent);
        }
        if self.planes[6].dot(b.center.extend(1.)) + self.planes[6].truncate().abs().dot(b.extent)
            < 0.002
        {
            return false;
        }
        let w_c = self.w_plane.dot(b.center.extend(1.));
        let w_r = self.w_plane.truncate().abs().dot(b.extent);
        if w_c + w_r < 0.17 {
            return false;
        }
        let b = b.pad(Vec3::splat(radius));
        let mx = 2. * self.ndc_step.x;
        let my = 2. * self.ndc_step.y;
        let padded = [
            self.planes[0] + self.w_plane * mx,
            self.planes[1] + self.w_plane * mx,
            self.planes[2] + self.w_plane * my,
            self.planes[3] + self.w_plane * my,
            self.planes[4],
            self.planes[5],
        ];
        b.intersects(&padded)
    }
}

#[derive(Clone, Copy)]
pub(super) struct FloorFilter {
    pub(super) reflection_y: f32,
    pub(super) min_px: f32,
}

fn mid_axis(e: Vec3) -> f32 {
    let mut a = [e.x, e.y, e.z];
    if a[0] > a[1] {
        a.swap(0, 1);
    }
    if a[1] > a[2] {
        a.swap(1, 2);
    }
    if a[0] > a[1] {
        a.swap(0, 1);
    }
    a[1]
}

fn emissive_style(params: [f32; 4]) -> bool {
    params[2] > 0.
        || (params[0] >= 0.
            && matches!(params[3].round_ties_even() as u32, 4 | 10 | 40..=59 | 118 | 119))
}

#[derive(Default)]
pub(super) struct Pieces {
    local: Vec<Bounds>,
    silver: bool,
    other_receiver: bool,
    emissive: bool,
}
impl Pieces {
    pub(super) fn is_rigid(&self) -> bool {
        !self.local.is_empty()
    }

    pub(super) fn max_extent(&self) -> f32 {
        if self.local.is_empty() {
            return f32::INFINITY;
        }
        let whole = Bounds::enclosing(self.local.iter().copied());
        whole.extent.max_element()
    }

    fn stride(n: u32) -> u32 {
        // A long train may span several bays. Leave small props intact.
        if n >= 3 * 12_000 { 3 * 768 } else { n }
    }

    pub fn new(mesh: &Mesh) -> Self {
        let mut silver = false;
        let mut other_receiver = false;
        let mut emissive = false;
        let mut sway = Vec3::ZERO;
        let mut rigid = true;
        for v in &mesh.vertices {
            emissive |= v.params[2] > 0.
                || matches!(v.params[3].round_ties_even() as u32, 4 | 10 | 40..=59 | 118 | 119);
            match v.params[3] as u32 {
                // scenery_motion() wind in local metres. Its Y term scales
                // with V, which need not be normalized on an authored mesh.
                112..=114 => sway = sway.max(Vec3::new(0.06, 0.015 * v.uv[1].abs(), 0.02)),
                115..=118 | 120 => rigid = false,
                123 => silver = true,
                1 | 36 | 311 => other_receiver = true,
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
        Self {
            local,
            silver,
            other_receiver,
            emissive,
        }
    }
}

/// Coarser versions of a whole mesh, stored after it in the index buffer.
#[derive(Clone, Default)]
pub(super) struct StandIns {
    pub feature: f32,
    pub levels: Vec<Range<u32>>,
}

#[derive(Clone)]
struct Span {
    indices: Range<u32>,
    rows: Range<u32>,
    bounds: Option<Bounds>,
    mid_extent: f32,
    emissive: bool,
    coarse: Option<Coarse>,
}

/// Where to judge the size of the detail (w is its radius), the extent of the
/// complete row and the index ranges that may replace it.
#[derive(Clone)]
struct Coarse {
    at: Vec4,
    whole: Option<Bounds>,
    levels: std::sync::Arc<[Range<u32>]>,
}
impl Span {
    /// The visible index range and effective bounds for this view, if any.
    /// Every stand-in covers all the pieces of a long mesh, so only the first
    /// piece draws it.
    fn seen_bounds(&self, view: &Frustum) -> Option<(Range<u32>, Option<Bounds>)> {
        let level = self
            .coarse
            .as_ref()
            .map_or(0, |c| view.stand_in(c.at, c.whole).min(c.levels.len()));
        let (indices, bounds) = match &self.coarse {
            Some(c) if level > 0 => {
                if self.indices.start > 0 {
                    return None;
                }
                (&c.levels[level - 1], c.whole)
            }
            _ => (&self.indices, self.bounds),
        };
        bounds
            .is_none_or(|b| view.sees(b))
            .then(|| (indices.clone(), bounds))
    }
}

#[derive(Default)]
pub(super) struct Groups {
    spans: Vec<Span>,
    draws: Vec<Range<usize>>,
    silver: Vec<Option<Bounds>>,
    pub(super) receivers: super::reflections::Receivers,
}

impl Groups {
    pub fn clear(&mut self) {
        self.spans.clear();
        self.draws.clear();
        self.silver.clear();
        self.receivers.clear();
    }

    pub fn add(
        &mut self,
        key: Shape,
        mesh: &Geometry,
        rows: &[Instance],
        start: u32,
        opaque: bool,
    ) {
        let n = mesh.n;
        let pieces = &mesh.pieces;
        self.receivers.add(key, rows, opaque, pieces.other_receiver);
        let first = self.spans.len();
        let stride = Pieces::stride(n);
        // Keep tiny neighboring trims together. Never reorder even duplicates.
        // Rows with stand-ins pick their own, and equal picks merge again.
        let alone = !mesh.stand_ins.levels.is_empty();
        let group = if alone {
            1
        } else {
            (3 * 960 / n).clamp(1, 8) as usize
        };
        let levels: Option<std::sync::Arc<[_]>> =
            alone.then(|| mesh.stand_ins.levels.clone().into());
        let mut base = start;
        let key_emissive = matches!(
            key,
            Shape::Recipe("chandelier" | "sconce" | "candelabra", ..)
        );
        for chunk in rows.chunks(group) {
            let end = base + chunk.len() as u32;
            let emissive =
                pieces.emissive || key_emissive || chunk.iter().any(|i| emissive_style(i.params));
            let coarse = |whole| {
                let m = chunk[0].transform;
                let size = mesh.stand_ins.feature * m.x_axis.truncate().length();
                levels.clone().map(|levels| Coarse {
                    at: m.w_axis.truncate().extend(size),
                    whole,
                    levels,
                })
            };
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
                    mid_extent: f32::INFINITY,
                    emissive,
                    coarse: coarse(None),
                });
            } else {
                let placed = |piece: &Bounds| {
                    Bounds::enclosing(chunk.iter().map(|i| piece.transformed(i.transform)))
                };
                let coarse = coarse(Some(Bounds::enclosing(pieces.local.iter().map(placed))));
                for (j, piece) in pieces.local.iter().enumerate() {
                    let a = j as u32 * stride;
                    let mut mid_extent = 0_f32;
                    let e = piece.extent;
                    let bounds = Bounds::enclosing(chunk.iter().map(|i| {
                        let m = i.transform;
                        let raw = m.x_axis.truncate().abs() * e.x
                            + m.y_axis.truncate().abs() * e.y
                            + m.z_axis.truncate().abs() * e.z;
                        mid_extent = mid_extent.max(mid_axis(raw));
                        piece.transformed(m)
                    }));
                    self.spans.push(Span {
                        indices: a..(a + stride).min(n),
                        rows: base..end,
                        bounds: Some(bounds),
                        mid_extent,
                        emissive,
                        coarse: coarse.clone(),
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

    fn span_culled(span: &Span, view: &Frustum, floor: Option<FloorFilter>, opaque: bool) -> bool {
        let Some(b) = span.bounds else {
            return false;
        };
        if !view.sees(b) {
            return true;
        }
        let Some(f) = floor else {
            return false;
        };
        if opaque && b.center.y + b.extent.y <= f.reflection_y + 0.025 {
            return true;
        }
        if !span.emissive && f.min_px > 0. {
            let min_w = (view.w_plane.dot(b.center.extend(1.))
                - view.w_plane.truncate().abs().dot(b.extent))
            .max(0.1);
            if 2. * span.mid_extent * view.focal_pixels < f.min_px * min_w {
                return true;
            }
        }
        false
    }

    fn visible_instances_lod(
        &self,
        index: usize,
        view: &Frustum,
        floor: FloorFilter,
        mut submit: impl FnMut(Range<u32>, bool),
    ) {
        let slice = &self.spans[self.draws[index].clone()];
        let no_clip = view.planes[6] == Vec4::W;
        let mut run: Option<(Range<u32>, bool)> = None;
        let mut k = 0;
        while k < slice.len() {
            let rows = slice[k].rows.clone();
            let mut any_visible = false;
            let mut all_solid = true;
            while k < slice.len() && slice[k].rows == rows {
                let span = &slice[k];
                if !Self::span_culled(span, view, Some(floor), true) {
                    any_visible = true;
                    if !no_clip && !span.bounds.is_some_and(|b| view.strictly_inside_clip(b)) {
                        all_solid = false;
                    }
                }
                k += 1;
            }
            if !any_visible {
                continue;
            }
            if let Some((r, s)) = &mut run {
                if *s == all_solid && r.end == rows.start {
                    r.end = rows.end;
                    continue;
                }
                submit(r.clone(), *s);
            }
            run = Some((rows, all_solid));
        }
        if let Some((r, s)) = run {
            submit(r, s);
        }
    }

    fn span_visible(
        span: &Span,
        view: &Frustum,
        floor: Option<FloorFilter>,
        opaque: bool,
    ) -> Option<(Range<u32>, Option<Bounds>)> {
        let (indices, bounds) = span.seen_bounds(view)?;
        if let (Some(f), Some(b)) = (floor, bounds) {
            if opaque && b.center.y + b.extent.y <= f.reflection_y + 0.025 {
                return None;
            }
            if !span.emissive && f.min_px > 0. {
                let min_w = (view.w_plane.dot(b.center.extend(1.))
                    - view.w_plane.truncate().abs().dot(b.extent))
                .max(0.1);
                if 2. * span.mid_extent * view.focal_pixels < f.min_px * min_w {
                    return None;
                }
            }
        }
        Some((indices, bounds))
    }

    fn visible_with_clip(
        &self,
        index: usize,
        view: &Frustum,
        floor: Option<FloorFilter>,
        mut submit: impl FnMut(Range<u32>, Range<u32>, bool),
    ) {
        let mut run: Option<(Range<u32>, Range<u32>, bool)> = None;
        let no_clip = view.planes[6] == Vec4::W;
        for span in &self.spans[self.draws[index].clone()] {
            let Some((indices, bounds)) = Self::span_visible(span, view, floor, true) else {
                continue;
            };
            let solid = no_clip || bounds.is_some_and(|b| view.strictly_inside_clip(b));
            if let Some((i, rows, s)) = &mut run {
                if *s == solid && *i == indices && rows.end == span.rows.start {
                    rows.end = span.rows.end;
                    continue;
                }
                if *s == solid && *rows == span.rows && i.end == indices.start {
                    i.end = indices.end;
                    continue;
                }
                submit(i.clone(), rows.clone(), *s);
            }
            run = Some((indices, span.rows.clone(), solid));
        }
        if let Some((i, rows, s)) = run {
            submit(i, rows, s);
        }
    }

    fn visible_filtered(
        &self,
        index: usize,
        view: &Frustum,
        floor: Option<FloorFilter>,
        opaque: bool,
        mut submit: impl FnMut(Range<u32>, Range<u32>),
    ) {
        let mut run: Option<(Range<u32>, Range<u32>)> = None;
        for span in &self.spans[self.draws[index].clone()] {
            let Some((indices, _)) = Self::span_visible(span, view, floor, opaque) else {
                continue;
            };
            if let Some((i, rows)) = &mut run {
                if *i == indices && rows.end == span.rows.start {
                    rows.end = span.rows.end;
                    continue;
                }
                if *rows == span.rows && i.end == indices.start {
                    i.end = indices.end;
                    continue;
                }
                submit(i.clone(), rows.clone());
            }
            run = Some((indices, span.rows.clone()));
        }
        if let Some((i, rows)) = run {
            submit(i, rows)
        }
    }

    pub(super) fn visible(
        &self,
        index: usize,
        view: &Frustum,
        submit: impl FnMut(Range<u32>, Range<u32>),
    ) {
        self.visible_filtered(index, view, None, true, submit);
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
                    m.bind(r);
                    bound = true;
                }
                r.draw_indexed(indices, 0, rows);
            });
        }
    }

    pub(super) fn depth_prepass(
        &self,
        r: &mut gpu::RenderPass,
        meshes: &BTreeMap<Shape, Geometry>,
        view: &Frustum,
        floor: Option<FloorFilter>,
        solid_pipe: &gpu::RenderPipeline,
        clipped_pipe: &gpu::RenderPipeline,
    ) {
        if !self.any_covered {
            return;
        }
        let Some(buffer) = &self.buffer else { return };
        let groups = self.groups.as_ref().unwrap();
        r.set_vertex_buffer(1, buffer.slice(..));
        let mut active: Option<bool> = None;
        // Seed depth with structural walls and floors first so Early-Z/Hi-Z
        // rejects occluded rooms and distant props during the depth prepass.
        for blocks_first in [true, false] {
            for index in 0..self.alpha_start {
                if !self.draw_covered[index] {
                    continue;
                }
                if (self.draws[index].0 == Shape::Block) != blocks_first {
                    continue;
                }
                let m = &meshes[&self.draws[index].0];
                let mut bound = false;
                if let (Some(f), Some((lod_buf, lod_fmt, lod_n))) = (floor, &m.lod) {
                    groups.visible_instances_lod(index, view, f, |rows, solid| {
                        if active != Some(solid) {
                            r.set_pipeline(if solid { solid_pipe } else { clipped_pipe });
                            active = Some(solid);
                        }
                        if !bound {
                            r.set_vertex_buffer(0, m.v.slice(..));
                            r.set_index_buffer(lod_buf.slice(..), *lod_fmt);
                            bound = true;
                        }
                        r.draw_indexed(0..*lod_n, 0, rows);
                    });
                } else {
                    groups.visible_with_clip(index, view, floor, |indices, rows, solid| {
                        if active != Some(solid) {
                            r.set_pipeline(if solid { solid_pipe } else { clipped_pipe });
                            active = Some(solid);
                        }
                        if !bound {
                            m.bind(r);
                            bound = true;
                        }
                        r.draw_indexed(indices, 0, rows);
                    });
                }
            }
        }
    }

    pub(super) fn colour_opaque(
        &self,
        r: &mut gpu::RenderPass,
        meshes: &BTreeMap<Shape, Geometry>,
        view: &Frustum,
        floor: Option<FloorFilter>,
        solid_pipes: [&gpu::RenderPipeline; 4],
        clipped_pipes: [&gpu::RenderPipeline; 4],
    ) {
        let Some(buffer) = &self.buffer else { return };
        if self.alpha_start == 0 {
            return;
        }
        let groups = self.groups.as_ref().unwrap();
        r.set_vertex_buffer(1, buffer.slice(..));
        let mut active: Option<(DrawTier, bool)> = None;
        for index in 0..self.alpha_start {
            let tier = self.draw_tier[index];
            let m = &meshes[&self.draws[index].0];
            let mut bound = false;
            if let (Some(f), Some((lod_buf, lod_fmt, lod_n))) = (floor, &m.lod) {
                groups.visible_instances_lod(index, view, f, |rows, solid| {
                    let key = (tier, solid);
                    if active != Some(key) {
                        let pipes = if solid { solid_pipes } else { clipped_pipes };
                        r.set_pipeline(pipes[tier as usize]);
                        active = Some(key);
                    }
                    if !bound {
                        r.set_vertex_buffer(0, m.v.slice(..));
                        r.set_index_buffer(lod_buf.slice(..), *lod_fmt);
                        bound = true;
                    }
                    r.draw_indexed(0..*lod_n, 0, rows);
                });
            } else {
                groups.visible_with_clip(index, view, floor, |indices, rows, solid| {
                    let key = (tier, solid);
                    if active != Some(key) {
                        let pipes = if solid { solid_pipes } else { clipped_pipes };
                        r.set_pipeline(pipes[tier as usize]);
                        active = Some(key);
                    }
                    if !bound {
                        m.bind(r);
                        bound = true;
                    }
                    r.draw_indexed(indices, 0, rows);
                });
            }
        }
    }

    pub(super) fn colour_alpha(
        &self,
        r: &mut gpu::RenderPass,
        meshes: &BTreeMap<Shape, Geometry>,
        view: &Frustum,
        floor: Option<FloorFilter>,
        pipes: [&gpu::RenderPipeline; 3],
    ) {
        let Some(buffer) = &self.buffer else { return };
        if self.alpha_start >= self.draws.len() {
            return;
        }
        let groups = self.groups.as_ref().unwrap();
        r.set_vertex_buffer(1, buffer.slice(..));
        let mut active = None;
        for index in self.alpha_start..self.draws.len() {
            let shape = self.draws[index].0;
            if floor.is_some()
                && matches!(
                    shape,
                    Shape::Flute(_)
                        | Shape::Recipe("table" | "sconce" | "chandelier", .., true)
                )
            {
                continue;
            }
            // Keep close fountain water reflections (e.g. on the terrace), skip
            // distant occluded fountain water streams in the ballroom reflection.
            let span_floor = if floor.is_some()
                && matches!(shape, Shape::Recipe("fountain", .., true))
            {
                let close = groups.spans[groups.draws[index].clone()].iter().any(|s| {
                    s.bounds.is_none_or(|b| {
                        view.w_plane.dot(b.center.extend(1.))
                            - view.w_plane.truncate().abs().dot(b.extent)
                            < 10.
                    })
                });
                if !close {
                    continue;
                }
                floor
            } else {
                floor
            };
            let tier = self.alpha_tier[index - self.alpha_start];
            let mut bound = false;
            groups.visible_filtered(index, view, span_floor, false, |indices, rows| {
                if active != Some(tier) {
                    r.set_pipeline(pipes[tier as usize]);
                    active = Some(tier);
                }
                if !bound {
                    let m = &meshes[&shape];
                    m.bind(r);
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
pub(super) fn mirror(
    view: &Frame,
    target: [u32; 2],
    room: &Instances,
    foreground: &Instances,
) -> Option<[u32; 4]> {
    let full = Some([0, 0, target[0], target[1]]);
    if view.bend[2] != 0. {
        return full;
    }
    let size = Vec2::new(target[0] as f32, target[1] as f32);
    let mut lo = Vec2::INFINITY;
    let mut hi = Vec2::NEG_INFINITY;
    for batch in [room, foreground] {
        let Some(groups) = batch.groups.as_ref() else {
            return full;
        };
        for &bounds in &groups.silver {
            let Some(b) = bounds else {
                return full;
            };
            for i in 0..8 {
                let sign = [1, 2, 4].map(|bit| if i & bit != 0 { 1. } else { -1. });
                let clip = view.vp * (b.center + b.extent * Vec3::from_array(sign)).extend(1.);
                if clip.w < 0.05 || !clip.is_finite() {
                    return full;
                }
                let uv = (clip.xy() / clip.w * Vec2::new(0.5, -0.5) + 0.5) * size;
                lo = lo.min(uv);
                hi = hi.max(uv);
            }
        }
    }
    if !lo.max(Vec2::ZERO).cmplt(hi.min(size)).all() {
        return None;
    }
    // Scissoring must also leave the neighbours of the outermost bilinear sample.
    let min = (lo.floor() - 2.).max(Vec2::ZERO).as_uvec2();
    let max = (hi.ceil() + 2.).min(size).as_uvec2();
    Some([min.x, min.y, max.x - min.x, max.y - min.y])
}

// The normalized skinned position lies in the convex hull of the positions
// transformed by every joint with nonzero weight.
pub(super) struct Joints(Vec<(usize, Bounds)>);
impl Joints {
    pub fn new(vertices: &[SkinVertex]) -> Self {
        Self::from_iter(vertices.iter().copied())
    }

    pub fn for_part(vertices: &[SkinVertex], indices: &[u16]) -> Self {
        Self::from_iter(indices.iter().map(|&i| vertices[i as usize]))
    }

    fn from_iter(vertices: impl Iterator<Item = SkinVertex>) -> Self {
        let mut lo = [Vec3::splat(f32::INFINITY); PALETTE];
        let mut hi = [Vec3::splat(f32::NEG_INFINITY); PALETTE];
        for v in vertices {
            let p = Vec3::from_array(v.pos);
            let mut sum = 0_f32;
            for (&weight, &joint) in v.weights.iter().zip(&v.joints) {
                if weight < 0. || (joint as usize) >= PALETTE {
                    return Self(Vec::new());
                }
                sum += weight;
                if weight > 0. {
                    let j = joint as usize;
                    lo[j] = lo[j].min(p);
                    hi[j] = hi[j].max(p);
                }
            }
            if (sum - 1.).abs() > 0.001 {
                return Self(Vec::new());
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

    // Account for caught_satin() rest-space displacement on joint 39 and the
    // bridal train floor clamp in person().
    pub fn posed_bride(&self, bones: &[Mat4; PALETTE], caught_satin: bool) -> Option<Bounds> {
        let mut b = self.posed(bones)?;
        if caught_satin {
            let m = bones[BONES];
            let shift = m.x_axis.truncate().abs() * 0.042
                + m.y_axis.truncate().abs() * 0.035
                + m.z_axis.truncate().abs() * 0.015;
            b = b.pad(shift);
        }
        Some(b.clamp_min_y(0.022))
    }
}

struct LightBucket {
    range: Range<u32>,
    bounds: Bounds,
    radius: f32,
}

pub(super) struct LightField {
    layers: [Vec<LightBucket>; 3],
}

impl LightField {
    // Partition additive static prism points into spatial cells once at startup,
    // separating rare large halos so small glints keep tight bounds.
    pub fn build(points: &mut [LightPoint], spans: [Range<u32>; 3]) -> Self {
        let key = |p: &LightPoint| {
            let large = p.rgba[3].abs() > 0.15;
            let cell = if large { 8.0 } else { 4.0 };
            (
                large,
                (p.pos[2] / cell).floor() as i32,
                (p.pos[0] / cell).floor() as i32,
                (p.pos[1] / cell).floor() as i32,
            )
        };
        let layers = spans.map(|span| {
            let base = span.start as usize;
            let slice = &mut points[base..span.end as usize];
            slice.sort_by_key(key);
            let mut buckets = Vec::new();
            let mut i = 0;
            while i < slice.len() {
                let k = key(&slice[i]);
                let start = i;
                let mut lo = Vec3::splat(f32::INFINITY);
                let mut hi = -lo;
                let mut drift = false;
                let mut max_diam = 0_f32;
                while i < slice.len() && key(&slice[i]) == k {
                    let pt = slice[i];
                    let p = Vec3::from_slice(&pt.pos[..3]);
                    lo = lo.min(p);
                    hi = hi.max(p);
                    drift |= pt.rgba[3] < 0.;
                    max_diam = max_diam.max(pt.rgba[3].abs());
                    i += 1;
                }
                let pad = if drift {
                    Vec3::new(0.086, 0.086, 0.)
                } else {
                    Vec3::ZERO
                };
                buckets.push(LightBucket {
                    range: (base + start) as u32..(base + i) as u32,
                    bounds: Bounds::new(lo - pad, hi + pad),
                    radius: max_diam * 0.5 + 0.01,
                });
            }
            buckets
        });
        Self { layers }
    }

    pub fn visible(&self, layer: usize, view: &Frustum, mut submit: impl FnMut(Range<u32>)) {
        let mut run: Option<Range<u32>> = None;
        for bucket in &self.layers[layer] {
            if !view.sees_light_bucket(bucket.bounds, bucket.radius) {
                continue;
            }
            if let Some(r) = &mut run {
                if r.end == bucket.range.start {
                    r.end = bucket.range.end;
                    continue;
                }
                submit(r.clone());
            }
            run = Some(bucket.range.clone());
        }
        if let Some(r) = run {
            submit(r);
        }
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
                mid_extent: 1.,
                emissive: false,
                coarse: None,
            });
        }
        groups.draws.push(0..5);
        let mut runs = Vec::new();
        groups.visible(0, &Frustum::new(&camera(), None), |i, r| runs.push((i, r)));
        assert_eq!(runs, [(0..6, 0..1), (9..15, 0..1)]);
    }

    #[test]
    fn far_rows_draw_one_whole_stand_in_instead_of_their_pieces() {
        let mut groups = Groups::default();
        for z in [-1., -30.] {
            let at = vec3(0., 0., z);
            let coarse = Coarse {
                at: at.extend(0.1),
                whole: Some(point(at)),
                levels: vec![6..9, 9..10].into(),
            };
            for indices in [0..3, 3..6] {
                groups.spans.push(Span {
                    indices,
                    rows: 0..1,
                    bounds: Some(point(at)),
                    mid_extent: 1.,
                    emissive: false,
                    coarse: Some(coarse.clone()),
                });
            }
        }
        groups.draws.push(0..4);
        let mut frame = camera();
        frame.screen[2] = 1.77;
        let mut runs = Vec::new();
        groups.visible(0, &Frustum::new(&frame, None), |i, r| runs.push((i, r)));
        assert_eq!(runs, [(0..6, 0..1), (9..10, 0..1)]);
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
        let [x, _, width, _] = mirror(&frame, [800, 500], &a, &b).unwrap();
        assert!(x < 200 && x + width > 600);
        let [qx, _, qwidth, _] = mirror(&frame, [400, 250], &a, &b).unwrap();
        assert!(qx < 100 && qx + qwidth > 300);
        b.groups
            .as_mut()
            .unwrap()
            .silver
            .push(Some(point(Vec3::ZERO)));
        assert_eq!(mirror(&frame, [800, 500], &a, &b), Some([0, 0, 800, 500]));
        for x in [-4., 4.] {
            a.groups.as_mut().unwrap().silver = vec![Some(point(vec3(x, 0., -2.)))];
            b.groups.as_mut().unwrap().silver.clear();
            assert_eq!(mirror(&frame, [800, 500], &a, &b), None);
        }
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

    #[test]
    fn skin_and_grain_culling_respect_clip_near_flux_and_distance() {
        let mut frame = camera();
        let frustum = Frustum::new(&frame, None);
        // Behind camera is rejected; straddling the camera plane is kept.
        assert!(!frustum.sees_grain(Some(point(vec3(0., 0., 2.))), &frame));
        let straddle = Bounds::new(vec3(-0.3, -0.3, -0.6), vec3(0.3, 0.3, 0.6));
        assert!(frustum.sees_skin(Some(straddle)));
        assert!(frustum.sees_grain(Some(straddle), &frame));
        // Additive grain energy vanishes at clip.w >= 18, survives just before.
        assert!(frustum.sees_grain(Some(point(vec3(0., 0., -17.5))), &frame));
        assert!(!frustum.sees_grain(Some(point(vec3(0., 0., -19.0))), &frame));
        // Flux strands can reach ~0.55 m + 158 px past a clipped silhouette.
        let cut = Frustum::new(&frame, Some([800, 0, 800, 1000]));
        let off_edge = point(vec3(-0.42, 0., -3.));
        assert!(!cut.sees_skin(Some(off_edge)));
        frame.flux[0] = 1.;
        assert!(cut.sees_grain(Some(off_edge), &frame));
        // Reflection / portal clip plane rejects behind-plane actors and grains.
        frame.flux[0] = 0.;
        frame.clip = Vec4::X;
        let mirror = Frustum::new(&frame, None);
        assert!(!mirror.sees_skin(Some(point(vec3(-0.5, 0., -3.)))));
        assert!(!mirror.sees_grain(Some(point(vec3(-0.5, 0., -3.))), &frame));
        assert!(mirror.sees_skin(Some(Bounds::new(vec3(-0.2, 0., -3.2), vec3(0.2, 1., -2.8)))));
        // Overhead key shadow matches from_light(p) extents.
        let key = Frustum::key_shadow();
        assert!(key.sees_skin(Some(point(vec3(0., 1., 0.)))));
        assert!(!key.sees_skin(Some(point(vec3(30., 1., 0.)))));
        assert!(!key.sees_skin(Some(point(vec3(0., 1., 24.)))));
    }

    #[test]
    fn wardrobe_posed_and_grain_bounds_enclose_real_vertices_and_poses() {
        let dir = crate::data::Resources::locate().unwrap().wardrobe;
        let wardrobe = crate::wardrobe::Wardrobe::load(&dir).unwrap();
        let motions = [
            crate::wardrobe::Motion::default(),
            crate::wardrobe::Motion {
                collapse: 0.9,
                yaw: 1.1,
                pos: glam::vec2(2.3, -1.7),
                ..Default::default()
            },
            crate::wardrobe::Motion {
                seated: 1.0,
                gait: 0.4,
                pos: glam::vec2(-3.1, 2.4),
                ..Default::default()
            },
            crate::wardrobe::Motion {
                gesture: crate::data::Gesture::Duet,
                pos: glam::vec2(0.4, -0.5),
                yaw: -0.7,
                ..Default::default()
            },
        ];
        for (actor_idx, actor) in wardrobe.actors().iter().enumerate() {
            let (mut v, mut i) = actor.mesh(&dir).unwrap();
            let mut parts = actor.parts.clone();
            crate::wardrobe::satin::fit(&mut v, &mut i, &mut parts).unwrap();
            let cloud = super::super::diffraction::cloud(&v, &i, &parts);
            let joints = Joints::new(&v);
            let grain_joints = Joints::new(&cloud);
            let mut off = 0usize;
            let part_joints: Vec<_> = parts
                .iter()
                .map(|p| {
                    let end = off + p.indices;
                    let j = Joints::for_part(&v, &i[off..end]);
                    let range = off..end;
                    off = end;
                    (range, j)
                })
                .collect();
            for m in &motions {
                let pose = wardrobe.sample(actor_idx, m, 2.5, Default::default());
                let body = if actor_idx == 0 {
                    joints.posed_bride(&pose.bones, true).unwrap()
                } else {
                    joints.posed(&pose.bones).unwrap()
                };
                let gbody = grain_joints.posed(&pose.bones).unwrap();
                let lo = body.center - body.extent;
                let hi = body.center + body.extent;
                for sv in v.iter().step_by(37) {
                    let mut p = Vec3::ZERO;
                    for (&w, &j) in sv.weights.iter().zip(&sv.joints) {
                        if w > 0. {
                            p += pose.bones[j as usize].transform_point3(sv.pos.into()) * w;
                        }
                    }
                    assert!(
                        p.cmpge(lo - 1e-4).all() && p.cmple(hi + 1e-4).all(),
                        "actor {actor_idx} vertex {p:?} outside [{lo:?}, {hi:?}]"
                    );
                }
                let glo = gbody.center - gbody.extent;
                let ghi = gbody.center + gbody.extent;
                for sv in cloud.iter().step_by(19) {
                    let mut p = Vec3::ZERO;
                    for (&w, &j) in sv.weights.iter().zip(&sv.joints) {
                        if w > 0. {
                            p += pose.bones[j as usize].transform_point3(sv.pos.into()) * w;
                        }
                    }
                    assert!(
                        p.cmpge(glo - 1e-4).all() && p.cmple(ghi + 1e-4).all(),
                        "actor {actor_idx} grain {p:?} outside [{glo:?}, {ghi:?}]"
                    );
                }
                for (range, pj) in &part_joints {
                    let pb = if actor_idx == 0 {
                        pj.posed_bride(&pose.bones, true).unwrap()
                    } else {
                        pj.posed(&pose.bones).unwrap()
                    };
                    let plo = pb.center - pb.extent;
                    let phi = pb.center + pb.extent;
                    for &idx in i[range.clone()].iter().step_by(41) {
                        let sv = v[idx as usize];
                        let mut p = Vec3::ZERO;
                        for (&w, &j) in sv.weights.iter().zip(&sv.joints) {
                            if w > 0. {
                                p += pose.bones[j as usize].transform_point3(sv.pos.into()) * w;
                            }
                        }
                        assert!(p.cmpge(plo - 1e-4).all() && p.cmple(phi + 1e-4).all());
                    }
                }
            }
        }
    }

    #[test]
    fn light_field_buckets_preserve_all_points_and_keep_halos_and_folds() {
        let mut pts = vec![
            LightPoint::new(vec3(0., 1., -5.), Vec3::ONE, 0.03),
            LightPoint::new(vec3(0., 1., 6.), Vec3::ONE, 0.03),
            LightPoint::new(vec3(-2.6, 1., -3.), Vec3::ONE, 2.2),
            LightPoint::new(vec3(0., 1., -70.), Vec3::ONE, -0.02),
        ];
        let lf = LightField::build(&mut pts, [0..4, 4..4, 4..4]);
        let mut frame = camera();
        let frustum = Frustum::new(&frame, None);
        let mut seen = Vec::new();
        lf.visible(0, &frustum, |r| seen.extend(r));
        assert!(
            seen.iter()
                .any(|&i| (pts[i as usize].pos[2] + 5.).abs() < 0.01)
        );
        assert!(
            seen.iter()
                .any(|&i| (pts[i as usize].rgba[3] - 2.2).abs() < 0.01)
        );
        assert!(!seen.iter().any(|&i| pts[i as usize].pos[2] > 5.));
        // Fold pulls the distant drifting point into view.
        let fold = Fold::default().bend(Site::new(Vec2::ZERO, Vec2::ONE, 1.), 1.);
        let q = fold.point(vec3(0., 1., -70.));
        frame.vp *= Mat4::look_at_rh(q + Vec3::X, q, Vec3::Y);
        frame.bend = fold.bend;
        frame.hinge = fold.hinge;
        let bent = Frustum::new(&frame, None);
        let mut bent_seen = Vec::new();
        lf.visible(0, &bent, |r| bent_seen.extend(r));
        assert!(
            bent_seen
                .iter()
                .any(|&i| (pts[i as usize].pos[2] + 70.).abs() < 0.01)
        );
    }
}
