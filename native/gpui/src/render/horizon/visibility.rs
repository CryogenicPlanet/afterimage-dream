//! Forests are instanced once and sorted in contiguous tiles. Cull each
//! tile against this pass's reflected frustum, including the clip plane.
//! The shadow atlas instead sees every stationary caster and separately
//! just the moving instances, which may share the exact same mesh.
use super::Instance;
use glam::{Vec3, Vec4};
use std::ops::Range;

pub(super) fn vegetation(i: &Instance) -> bool {
    i.params[3] == 37.
}
pub(super) fn animated(i: &Instance) -> bool {
    i.motion[2] != 0. || i.motion[3] != 0.
}
pub(super) fn cell(i: &Instance) -> (bool, i32, i32) {
    let p = i.transform.w_axis;
    let width = match (vegetation(i), i.params[1]) {
        (true, 3.) => 12.,
        // The fringe of trees along the hills is sparse and far away.
        (true, 5.) => 128.,
        _ => 32.,
    };
    (
        p.y >= -1.,
        (p.x / width).floor() as i32,
        (p.z / width).floor() as i32,
    )
}
struct Tile {
    span: Range<u32>,
    center: Vec3,
    extent: Vec3,
}
impl Tile {
    fn visible_lod(
        &self,
        planes: &[Vec4; 7],
        bend: dream_scenery::vista::Bend,
        detail: Option<Vec4>,
    ) -> Option<bool> {
        let (center, extent) = bend.bounds(self.center, self.extent);
        let c = center.extend(1.);
        if planes
            .iter()
            .any(|p| p.dot(c) + p.truncate().abs().dot(extent) < 0.)
        {
            return None;
        }
        // Keep the complete tile detailed until even the nearest point is far.
        Some(detail.is_some_and(|p| p.dot(c) > p.truncate().abs().dot(extent)))
    }
}
pub(super) struct Strip {
    whole: Range<u32>,
    pivot: u32,
    tiles: Vec<Tile>,
}
impl Strip {
    pub(super) fn new(items: &[Instance], whole: Range<u32>, bounds: Option<(Vec3, Vec3)>) -> Self {
        let pivot = whole.start + items.partition_point(|i| !animated(i)) as u32;
        let mut tiles = vec![];
        if let Some((base, half)) = bounds {
            let mut start = whole.start;
            for block in items.chunk_by(|a, b| cell(a) == cell(b)) {
                let mut lo = Vec3::splat(f32::INFINITY);
                let mut hi = -lo;
                for i in block {
                    let t = i.transform;
                    let c = t.transform_point3(base);
                    let r = t.x_axis.truncate().abs() * half.x
                        + t.y_axis.truncate().abs() * half.y
                        + t.z_axis.truncate().abs() * half.z;
                    let mut lower = c - r;
                    let mut upper = c + r;
                    if i.motion[3] < -4. {
                        // The slot holds a journey, not a centre and a rate.
                        let way = Vec3::from_slice(&i.motion);
                        lower = lower.min(lower + way);
                        upper = upper.max(upper + way);
                    } else if i.motion[2] != 0. {
                        let dx = (c.x - i.motion[0]).abs() + r.x;
                        let dz = (c.z - i.motion[1]).abs() + r.z;
                        let span = dx.hypot(dz);
                        lower.x = i.motion[0] - span;
                        upper.x = i.motion[0] + span;
                        lower.z = i.motion[1] - span;
                        upper.z = i.motion[1] + span;
                    }
                    upper.y += i.motion[3].max(0.);
                    lo = lo.min(lower);
                    hi = hi.max(upper);
                }
                let end = start + block.len() as u32;
                // Include tip movement and a small floating point margin.
                tiles.push(Tile {
                    span: start..end,
                    center: (lo + hi) * 0.5,
                    extent: (hi - lo) * 0.5 + 0.18,
                });
                start = end;
            }
        }
        Self {
            whole,
            pivot,
            tiles,
        }
    }
    pub(super) fn visible(
        &self,
        planes: Option<&[Vec4; 7]>,
        bend: dream_scenery::vista::Bend,
        moving: bool,
        detail: Option<Vec4>,
        mut draw: impl FnMut(Range<u32>, bool),
    ) {
        let Some(planes) = planes else {
            let span = if moving {
                self.pivot..self.whole.end
            } else {
                self.whole.start..self.pivot
            };
            if !span.is_empty() {
                draw(span, false);
            }
            return;
        };
        if self.tiles.is_empty() {
            draw(self.whole.clone(), false);
            return;
        }
        let mut visible: Option<(Range<u32>, bool)> = None;
        for tile in &self.tiles {
            let lod = tile.visible_lod(planes, bend, detail);
            if let Some((span, far)) = &mut visible
                && lod == Some(*far)
            {
                span.end = tile.span.end;
                continue;
            }
            if let Some((span, far)) = visible.take() {
                draw(span, far);
            }
            visible = lod.map(|far| (tile.span.clone(), far));
        }
        if let Some((span, far)) = visible {
            draw(span, far);
        }
    }

    pub(super) fn visible_in(
        &self,
        view: &super::venue::Frustum,
        moving: bool,
        detail: Option<Vec4>,
        mut draw: impl FnMut(Range<u32>, bool),
    ) {
        if self.tiles.is_empty() {
            draw(self.whole.clone(), false);
            return;
        }
        let _ = moving;
        let mut visible: Option<(Range<u32>, bool)> = None;
        for tile in &self.tiles {
            let b = super::venue::Bounds {
                center: tile.center,
                extent: tile.extent,
            };
            let lod = if view.sees_horizon(b) {
                tile.visible_lod(&view.planes, view.bend, detail)
            } else {
                None
            };
            if let Some((span, far)) = &mut visible
                && lod == Some(*far)
            {
                span.end = tile.span.end;
                continue;
            }
            if let Some((span, far)) = visible.take() {
                draw(span, far);
            }
            visible = lod.map(|far| (tile.span.clone(), far));
        }
        if let Some((span, far)) = visible {
            draw(span, far);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Mat4;
    fn item(x: f32, style: f32, spin: f32) -> Instance {
        Instance {
            transform: Mat4::from_translation(Vec3::X * x),
            tint: [1.; 4],
            params: [0., 0., 0., style],
            motion: [x, 0., spin, 0.],
        }
    }
    #[test]
    fn shared_mesh_has_disjoint_depth_passes_but_one_colour_pass() {
        let strip = Strip::new(
            &[item(0., 60., 0.), item(0., 60., -2.), item(0., 60., 1.)],
            12..15,
            None,
        );
        let mut a = vec![];
        strip.visible(None, Default::default(), false, None, |s, _| a.push(s));
        strip.visible(None, Default::default(), true, None, |s, _| a.push(s));
        strip.visible(
            Some(&[Vec4::W; 7]),
            Default::default(),
            false,
            None,
            |s, _| a.push(s),
        );
        assert_eq!(a, [12..13, 13..15, 12..15]);
    }
    #[test]
    fn detail_ranges_merge_only_across_complete_visible_tiles() {
        let strip = Strip::new(
            &[-72., -38., -32.1, -2., 3., 42., 101.].map(|x| item(x, 37., 0.)),
            4..11,
            Some((Vec3::ZERO, Vec3::splat(1.))),
        );
        let mut planes = [Vec4::W; 7];
        planes[6] = -Vec4::X + 70. * Vec4::W;
        let mut draws = vec![];
        strip.visible(
            Some(&planes),
            Default::default(),
            false,
            Some(-Vec4::X - Vec4::W * 28.),
            |s, far| draws.push((s, far)),
        );
        assert_eq!(draws, [(4..7, true), (7..10, false)]);
        // The whole second tile straddles the new plane, so even its far
        // member must go through the close path.
        draws.clear();
        strip.visible(
            Some(&planes),
            Default::default(),
            false,
            Some(-Vec4::X - Vec4::W * 35.),
            |s, far| draws.push((s, far)),
        );
        assert_eq!(draws, [(4..5, true), (5..10, false)]);
    }
    #[test]
    fn trees_crossing_a_reflection_plane_are_kept() {
        let strip = Strip::new(
            &[-72., -33., -1., 2., 67.].map(|x| item(x, 37., 0.)),
            2..7,
            Some((Vec3::ZERO, Vec3::splat(1.))),
        );
        let mut planes = [Vec4::W; 7];
        planes[6] = Vec4::X;
        let mut a = vec![];
        strip.visible(Some(&planes), Default::default(), false, None, |s, _| {
            a.push(s)
        });
        assert_eq!(a, vec![4..7]);
    }
}
