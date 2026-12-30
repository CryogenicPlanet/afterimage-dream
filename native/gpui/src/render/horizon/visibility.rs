//! Forests are instanced once and sorted in contiguous tiles. Cull each
//! tile against this pass's reflected frustum, including the clip plane.
//! The shadow atlas instead sees every stationary caster and separately
//! just the moving instances, which may share the exact same mesh.
use super::{Frame, Instance};
use glam::{Vec3, Vec4};
use std::ops::Range;

pub(super) fn vegetation(i: &Instance) -> bool {
    i.params[3] == 37.
}
pub(super) fn animated(i: &Instance) -> bool {
    i.motion[2] != 0. || i.motion[3] != 0.
}
pub(super) fn cell(i: &Instance) -> (i32, i32) {
    let p = i.transform.w_axis;
    ((p.x / 32.).floor() as i32, (p.z / 32.).floor() as i32)
}
pub(super) fn planes(view: &Frame) -> [Vec4; 7] {
    let [x, y, z, w] = view.vp.transpose().to_cols_array_2d().map(Vec4::from_array);
    [w + x, w - x, w + y, w - y, z, w - z, view.clip]
}
struct Tile {
    span: Range<u32>,
    center: Vec3,
    extent: Vec3,
}
impl Tile {
    fn overlaps(&self, planes: &[Vec4; 7], bend: dream_scenery::vista::Bend) -> bool {
        let (center, extent) = bend.bounds(self.center, self.extent);
        planes
            .iter()
            .all(|p| p.dot(center.extend(1.)) + p.truncate().abs().dot(extent) >= 0.)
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
                    if i.motion[2] != 0. {
                        let dx = (c.x - i.motion[0]).abs() + r.x;
                        let dz = (c.z - i.motion[1]).abs() + r.z;
                        let span = dx.hypot(dz);
                        lower.x = i.motion[0] - span;
                        upper.x = i.motion[0] + span;
                        lower.z = i.motion[1] - span;
                        upper.z = i.motion[1] + span;
                    }
                    upper.y += i.motion[3];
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
        mut draw: impl FnMut(Range<u32>),
    ) {
        let Some(planes) = planes else {
            let span = if moving {
                self.pivot..self.whole.end
            } else {
                self.whole.start..self.pivot
            };
            if !span.is_empty() {
                draw(span);
            }
            return;
        };
        if self.tiles.is_empty() {
            draw(self.whole.clone());
            return;
        }
        let mut visible: Option<Range<u32>> = None;
        for tile in &self.tiles {
            if tile.overlaps(planes, bend) {
                if let Some(s) = &mut visible {
                    s.end = tile.span.end;
                } else {
                    visible = Some(tile.span.clone());
                }
            } else if let Some(s) = visible.take() {
                draw(s);
            }
        }
        if let Some(s) = visible {
            draw(s);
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
        strip.visible(None, Default::default(), false, |s| a.push(s));
        strip.visible(None, Default::default(), true, |s| a.push(s));
        strip.visible(Some(&[Vec4::W; 7]), Default::default(), false, |s| {
            a.push(s)
        });
        assert_eq!(a, [12..13, 13..15, 12..15]);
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
        strip.visible(Some(&planes), Default::default(), false, |s| a.push(s));
        assert_eq!(a, vec![4..7]);
    }
}
