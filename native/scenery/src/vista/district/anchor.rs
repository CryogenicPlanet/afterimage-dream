//! A contact belongs to a local face, never to a frame's instance buffer.
//! Rebuild its pose from the current survey so district edits, spinning and
//! terrain sculpting use exactly the same coordinates as a fresh ray.
use super::*;
use glam::Vec3Swizzles;

#[derive(Clone, Debug, PartialEq)]
pub struct ExteriorAnchor {
    site: Option<Site>,
    seed: u32,
    surface: Surface,
}

impl ExteriorAnchor {
    pub fn water(&self) -> bool {
        matches!(&self.surface, Surface::Ground(face) if face.water)
    }
    pub fn parcel(&self) -> Option<(&'static str, u32)> {
        match &self.surface {
            Surface::Parcel { kind, key, .. } => Some((*kind, *key)),
            _ => None,
        }
    }
    pub fn landmark(&self) -> Option<(&str, usize)> {
        match &self.surface {
            Surface::Landmark { name, copy, .. } => Some((name, copy + 1)),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Surface {
    Ground(GroundFace),
    Fixed {
        slot: usize,
        root: Vec2,
        piece: Piece,
        patch: Patch,
    },
    Parcel {
        kind: &'static str,
        key: u32,
        base: Vec2,
        slot: usize,
        piece: Piece,
        patch: Patch,
    },
    Landmark {
        name: Box<str>,
        copy: usize,
        count: usize,
        root: Option<Vec2>,
        plinth: bool,
        patch: Patch,
    },
}

impl Assembly {
    fn unique_copy_at(&self, root: Vec2) -> Option<&Anchor> {
        let mut copies = self
            .anchors
            .iter()
            .filter(|a| a.transform.w_axis.truncate().xz() == root);
        let first = copies.next()?;
        copies.next().is_none().then_some(first)
    }
}

impl Patch {
    fn place(
        self,
        mesh: Option<&Facets>,
        transform: Mat4,
        motion: [f32; 4],
        time: f32,
    ) -> Option<(Vec3, Vec3)> {
        let (point, normal) = match self {
            Self::Block(p, n) => (p, n),
            Self::Face {
                index,
                count,
                uv,
                reverse,
            } => {
                let mesh = mesh?;
                if mesh.faces.len() != count {
                    return None;
                }
                let [a, b, c] = *mesh.faces.get(index)?;
                let (e, f) = (b - a, c - a);
                let n = e.cross(f);
                (interpolate([a, b, c], uv), if reverse { -n } else { n })
            }
        };
        let point = transform.transform_point3(point);
        // Stretching a pitched or sheared piece changes its face normal.
        let normal = transform
            .inverse()
            .transpose()
            .transform_vector3(normal)
            .try_normalize()?;
        if motion[2] == 0. && motion[3] == 0. {
            return Some((point, normal));
        }
        let (pivot, spin, lift) = motion_at(time, motion);
        Some((pivot + spin * (point - pivot) + lift, spin * normal))
    }
}

impl Vista {
    /// Nearest rendered contact along a unit-length direction in intrinsic
    /// metres. The caller clips against the host's own solid geometry.
    pub fn exterior_hit(
        &self,
        eye: Vec3,
        unit: Vec3,
        time: f32,
        water_clock: f32,
        limit: f32,
    ) -> Option<(f32, Vec3, ExteriorAnchor)> {
        if !eye.is_finite()
            || !unit.is_normalized()
            || !time.is_finite()
            || !water_clock.is_finite()
            || !limit.is_finite()
            || limit <= 0.
        {
            return None;
        }
        let ground = self.ground_contact(eye, unit, limit, Some(water_clock));
        let cutoff = ground.map_or(limit, |(t, _)| t);
        let fixed = &self.pick_bounds().fixed;
        let stone = self.fixed_contact(eye, unit, cutoff, fixed.len());
        let cutoff = stone.map_or(cutoff, |(t, _, _)| t);
        let (t, surface) =
            if let Some((t, object, patch)) = self.object_hit(eye, unit, time, cutoff) {
                let on = match object {
                    Object::Parcel(lot, slot) => Surface::Parcel {
                        kind: lot.kind,
                        key: lot.key,
                        base: lot.base,
                        slot,
                        piece: self.instances[lot.range.start + slot].piece,
                        patch,
                    },
                    Object::Landmark {
                        group,
                        copy,
                        plinth,
                    } => {
                        let root = group.anchors[copy].transform.w_axis.truncate().xz();
                        Surface::Landmark {
                            name: group.name.as_str().into(),
                            copy,
                            count: group.anchors.len(),
                            root: group.unique_copy_at(root).map(|_| root),
                            plinth,
                            patch,
                        }
                    }
                };
                (t, on)
            } else if let Some((t, slot, patch)) = stone {
                let part = self.instances[fixed[slot]];
                (
                    t,
                    Surface::Fixed {
                        slot,
                        root: part.transform.w_axis.truncate().xz(),
                        piece: part.piece,
                        patch,
                    },
                )
            } else {
                let (t, face) = ground?;
                (t, Surface::Ground(face))
            };
        let anchor = ExteriorAnchor {
            site: self.site,
            seed: self.seed,
            surface,
        };
        let (_, normal) = self.exterior_at(&anchor, time, water_clock)?;
        Some((t, normal, anchor))
    }

    /// Resolve a surviving attachment after an edit, without tracing a ray.
    pub fn exterior_at(
        &self,
        anchor: &ExteriorAnchor,
        time: f32,
        water_clock: f32,
    ) -> Option<(Vec3, Vec3)> {
        if self.site != anchor.site
            || self.seed != anchor.seed
            || !time.is_finite()
            || !water_clock.is_finite()
        {
            return None;
        }
        let (part, patch) = match &anchor.surface {
            Surface::Ground(face) => {
                let vertices = &self.land.parts.first()?.vertices;
                let land = face.indices.map(|i| Vec3::from(vertices[i].position));
                let tri = if face.water {
                    let water = self.water_face(land, self.level()?, Some(water_clock))?;
                    if interpolate(water, face.uv).y <= interpolate(land, face.uv).y {
                        return None;
                    }
                    water
                } else {
                    land
                };
                let [a, b, c] = tri;
                let n = (b - a).cross(c - a).try_normalize()?;
                return Some((interpolate(tri, face.uv), if n.y < 0. { -n } else { n }));
            }
            Surface::Parcel {
                kind,
                key,
                base,
                slot,
                piece,
                patch,
            } => {
                let lot = self
                    .parcels
                    .iter()
                    .find(|lot| lot.kind == *kind && lot.key == *key && lot.base == *base)?;
                let part = self.instances[lot.range.clone()].get(*slot)?;
                if part.piece != *piece {
                    return None;
                }
                (part, patch)
            }
            Surface::Fixed {
                slot,
                root,
                piece,
                patch,
            } => {
                let part = &self.instances[*self.pick_bounds().fixed.get(*slot)?];
                if part.piece != *piece || part.transform.w_axis.truncate().xz() != *root {
                    return None;
                }
                (part, patch)
            }
            Surface::Landmark {
                name,
                copy,
                count,
                root,
                plinth,
                patch,
            } => {
                let group = self.assemblies.iter().find(|g| g.name == name.as_ref())?;
                // Moving a placement preserves its slot. Inserting or erasing
                // copies can renumber it, so require a unique original root.
                let a = if group.anchors.len() == *count {
                    group.anchors.get(*copy)?
                } else {
                    group.unique_copy_at((*root)?)?
                };
                if !plinth {
                    return patch.place(Some(group.faces()), a.transform, a.motion(), time);
                }
                (&self.instances[a.plinth?], patch)
            }
        };
        patch.place(part.faces(self.site), part.transform, part.motion, time)
    }
}
