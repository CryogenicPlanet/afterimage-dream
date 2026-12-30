//! One reusable stream mesh, plus the exact river triangles under each
//! outlet. Only a change to the bank survey needs new instance or foam data.
use super::*;
use crate::geometry::{Instance, Paint, hash};
use dream_scenery::{
    Asset, Part, Vertex,
    vista::{Landscape, Site, Vista},
};
use glam::{Vec2, Vec3Swizzles, vec2, vec3};

#[derive(Default)]
pub(in crate::render) struct Spillways {
    mesh: Option<Geometry>,
    active: Option<Outlets>,
}

pub(super) struct Outlets {
    data: gpu::Buffer,
    strip: Strip,
    wash: Geometry,
}

impl Spillways {
    pub(super) fn take_active(&mut self) -> Option<Outlets> {
        self.active.take()
    }

    pub(super) fn set_active(&mut self, active: Option<Outlets>) {
        self.active = active;
    }

    pub(super) fn prepare(
        &mut self,
        d: &gpu::Device,
        vista: &Vista,
        v: &View<'_>,
        opaque: &mut Batch,
    ) {
        let jets = survey(
            vista,
            &v.environment.landscape,
            v.venue.footprint_site(),
            v.venue.seed,
            &v.foreground.streets,
        );
        self.active = None;
        if jets.is_empty() {
            return;
        }
        for jet in &jets {
            scupper(opaque, jet, v.environment.landscape.lights);
        }
        let upload = |asset| {
            let mut domain = Batch::default();
            domain.painted(asset, Mat4::IDENTITY, Paint::plain(0xffffff));
            Geometry::new(d, Shape::Craft(0, false), &domain, false)
        };
        self.mesh.get_or_insert_with(|| upload(stream()));
        let wash = upload(contacts(&vista.water.parts[0], &jets));
        let data = init(d, "Quay spills", Use::VERTEX, cast_slice(&jets));
        // Bound the fan, spray and downstream wake in the outlet frame.
        let bounds = (vec3(0., -1., 0.94), vec3(2.35, 2.23, 2.16));
        let strip = Strip::new(&jets, 0..jets.len() as u32, Some(bounds));
        self.active = Some(Outlets { data, strip, wash });
    }

    pub(in crate::render) fn draw(
        &self,
        r: &mut gpu::RenderPass,
        view: &venue::Frustum,
        pipeline: &gpu::RenderPipeline,
        bindings: &gpu::BindGroup,
    ) {
        let (Some(mesh), Some(Outlets { data, strip, wash })) = (&self.mesh, &self.active) else {
            return;
        };
        let mut bound = false;
        strip.visible(Some(&view.planes), view.bend, false, None, |range, _| {
            if !bound {
                r.set_pipeline(pipeline);
                r.set_bind_group(0, bindings, &[]);
                r.set_vertex_buffer(1, data.slice(..));
                r.set_vertex_buffer(0, wash.v.slice(..));
                r.set_index_buffer(wash.i.slice(..), gpu::IndexFormat::Uint32);
                r.draw_indexed(0..wash.n, 0, 0..1);
                r.set_vertex_buffer(0, mesh.v.slice(..));
                r.set_index_buffer(mesh.i.slice(..), gpu::IndexFormat::Uint32);
                bound = true;
            }
            r.draw_indexed(0..mesh.n, 0, range);
        });
    }
}

// Re-find the actual intersection of the dry triangles with the pool after
// a terrain brush or water-level change. A missing bank closes this outlet.
fn survey(
    vista: &Vista,
    recipe: &Landscape,
    site: Site,
    seed: u32,
    streets: &[crate::thoroughfare::Street],
) -> Vec<Instance> {
    let mut jets = Vec::new();
    if recipe.river < 2.5 || (recipe.fields.town.is_empty() && recipe.town < 0.25) {
        return jets;
    }
    let Some(v) = vista.water.parts.first().and_then(|m| m.vertices.first()) else {
        return jets;
    };
    let sea = v.position[1];
    let height = |p| vista.terrain(p).map_or(f32::NAN, |(y, _)| y - sea);
    for side in [-1., 1.] {
        let edge = |x| {
            let (z, r) = recipe.river_at(seed, site, x);
            let near = vec2(x, z + r * side);
            let mut wet = near - Vec2::Y * side * 1.55;
            let mut dry = near + Vec2::Y * side * 1.65;
            if !(height(wet) < -0.42 && height(dry) > 0.63) {
                return None;
            }
            for _ in 0..9 {
                let mid = (wet + dry) * 0.5;
                if height(mid) < 0. {
                    wet = mid;
                } else {
                    dry = mid;
                }
            }
            Some((dry + wet) * 0.5)
        };
        // Prefer each drain bay in the 12 m rhythm. A tree or a rock
        // can reserve it, so try its immediate unplanted neighbours too.
        // Keep the service bank sparse and leave the bridge landings open.
        for slot in -7i32..=6 {
            let key = recipe.seed.unwrap_or(seed)
                ^ ((slot + 9) as u32 * 173)
                ^ if side > 0. { 1917 } else { 0 };
            let random = |id: u32| hash((key ^ id) as usize);
            if side > 0. && random(25) > 0.26 {
                continue;
            }
            let candidate = |x: f32| {
                let left = edge(x - 0.61)?;
                let p = edge(x)?;
                let right = edge(x + 0.61)?;
                if recipe.fields.town_at(p, recipe.town) < 0.25
                    || ((p - site.center).abs() - site.half).max_element() < 2.
                    || site
                        .corridor
                        .is_some_and(|[x, w, _]| (p.x - x).abs() < w + 2.)
                    || (p - (left + right) * 0.5).length() > 0.1
                    || streets.iter().any(|s| s.covers(p, 1.2))
                {
                    return None;
                }
                let along = (right - left).normalize();
                let out = -side * along.perp();
                let source = p - out * 0.11;
                let width = 0.39 + random(82) * 0.25;
                let speed = 0.77 + random(35) * 0.42;
                let crest = height(p - out * 1.10) + 0.046;
                if !(0.77..2.8).contains(&crest) {
                    return None;
                }
                let flight = (2. * crest / 9.81).sqrt();
                let run = source + out * (flight * speed);
                if [-0.5, 0., 0.5].into_iter().any(|k| {
                    let dx = along * k * (width + 0.13);
                    !(height(run + dx) < -0.21
                        && (0. ..crest - 0.14).contains(&height(source + dx))
                        && (height(p - out * 1.1 + dx) - crest).abs() < 0.18)
                }) {
                    return None;
                }
                // A crown may overhang a perfectly clear bay. Test the actual
                // trunks, planters and landmark triangles along the chute.
                if [-0.4, 0., 0.4].into_iter().any(|k| {
                    let dx = along * k * width;
                    [source + dx, run + dx].into_iter().any(|q| {
                        q.length() < vista::WALK_LIMIT && vista.ground(q, 0., true).is_none()
                    })
                }) {
                    return None;
                }
                let walked = source.length() < vista::WALK_LIMIT - 1.5;
                if vista.parcels.iter().any(|lot| {
                    if lot.range.is_empty() {
                        return false;
                    }
                    let mut c = lot.center.xz();
                    let mut e = lot.half.xz();
                    let [a, b, spin, _] = vista.instances[lot.range.start].motion;
                    if spin == 0. && lot.kind == "grass" {
                        let root = vista.instances[lot.range.start]
                            .transform
                            .w_axis
                            .truncate()
                            .xz();
                        return root.distance_squared(source) < (width * 0.5 + 0.38).powi(2);
                    }
                    if spin != 0. {
                        let pivot = vec2(a, b);
                        e = Vec2::splat(((c - pivot).abs() + e).length());
                        c = pivot;
                    }
                    if spin == 0. && lot.kind != "bridge" && walked {
                        return false;
                    }
                    let reach = if lot.kind == "bridge" { 2.1 } else { 0.76 };
                    ((source - c).abs() - e).max_element() < reach
                        || ((run - c).abs() - e).max_element() < reach
                }) {
                    return None;
                }
                let basis = |p: Vec2| vec3(p.x, 0., p.y).extend(0.);
                let lip = vec3(source.x, sea + crest, source.y).extend(1.);
                // The unlit instance carries speed in the outlet frame and the
                // depth at impact. Sample the same cached flow as a hull.
                let current = vista.velocity(run);
                let depth = -height(run);
                Some(Instance {
                    transform: Mat4::from_cols(basis(along), Vec4::Y, basis(out), lip),
                    tint: [current.dot(along), current.dot(out), depth, 1.],
                    params: [width, flight, speed, random(75)],
                    motion: [0.; 4],
                })
            };
            let x = slot as f32 * 12. + 10.5 - side * 3.;
            if let Some(jet) = [x, x - 1., x + 1.].into_iter().find_map(candidate) {
                jets.push(jet);
            }
        }
    }
    jets
}

// The spill emerges under a cast bronze lip. Bury the skirt in the slope
// and stop the cover before the existing promenade.
fn scupper(batch: &mut Batch, jet: &Instance, light: u32) {
    let [w, flight, _, seed] = jet.params;
    let head = 4.905 * flight * flight;
    let mut block = |p: Vec3, size: Vec3, tint, style| {
        batch.put(
            Shape::Block,
            jet.transform * Mat4::from_scale_rotation_translation(size, glam::Quat::IDENTITY, p),
            Paint::new(tint, 0., if style == 33. { -1. } else { 0. }, seed, style),
        )
    };
    block(
        vec3(0., -0.52 * head - 0.08, -0.44),
        vec3(w + 0.27, head, 0.84),
        0x77665a,
        38.,
    );
    block(
        vec3(0., -0.104, -0.31),
        vec3(w + 0.18, 0.072, 0.62),
        0x745337,
        33.,
    );
    block(vec3(0., 0., -0.32), vec3(w, 0.17, 0.08), 0x100f18, 33.);
    block(
        vec3(0., 0.101, -0.505),
        vec3(w + 0.29, 0.085, 0.647),
        0x9e8973,
        38.,
    );
    block(vec3(0., 0.065, -0.215), vec3(w, 0.022, 0.042), light, 39.);
    block(
        vec3(0., -0.161, -0.32),
        vec3(w + 0.32, 0.052, 0.66),
        0x9a7753,
        33.,
    );
    for end in [-1., 1.] {
        block(
            vec3(end * (w * 0.5 + 0.105), -0.43 * head, -0.31),
            vec3(0.103, 0.57 * head, 0.637),
            0x88796d,
            38.,
        );
        let x = end * (w * 0.5 + 0.062);
        block(
            vec3(x, -0.045, -0.31),
            vec3(0.127, 0.26, 0.65),
            0x634632,
            33.,
        );
        block(
            vec3(x, 0.087, -0.34),
            vec3(0.141, 0.026, 0.704),
            0xb7874b,
            33.,
        );
        block(
            vec3(x, -0.047, 0.023),
            vec3(0.043, 0.18, 0.02),
            0xc29253,
            33.,
        );
    }
}

fn surface() -> Part {
    Part {
        material: String::new(),
        color: [1.; 4],
        roughness: 0.,
        metal: 0.,
        emission: 0.,
        vertices: vec![],
        indices: vec![],
    }
}

// One indexed domain. A vertex stores the layer, its coordinates in that
// layer, and a random triplet shared by every corner of the same droplet.
fn stream() -> Asset {
    let mut part = surface();
    let mut patch = |kind: f32, cols: u32, rows: u32, id: usize| {
        let offset = part.vertices.len() as u32;
        let noise = std::array::from_fn(|n| hash(id * 3 + n + 47));
        for j in 0..=rows {
            for i in 0..=cols {
                let u = i as f32 / cols as f32;
                let v = j as f32 / rows as f32;
                part.vertices.push(Vertex {
                    position: [kind, u, v],
                    normal: noise,
                    uv: [0.; 2],
                });
                if i < cols && j < rows {
                    let a = offset + i + j * (cols + 1);
                    let b = a + cols + 1;
                    part.indices
                        .extend_from_slice(&[a, b, a + 1, b, b + 1, a + 1]);
                }
            }
        }
    };
    patch(1., 28, 16, 0); // closed sheet
    // Rivulets, ballistic spray, detached drops, entrained air and mist.
    for (layer, count, rows, first) in [
        (2., 12, 14, 1),
        (3., 190, 1, 37),
        (4., 114, 1, 230),
        (6., 58, 1, 345),
        (5., 18, 1, 405),
    ] {
        for i in first..first + count {
            patch(layer, 1, rows, i);
        }
    }
    Asset {
        parts: vec![part],
        ..Default::default()
    }
}

// Use the river's own diagonals, wet depths and wave phases. A flat decal
// can sink into a tight fold even if all its corners sample the right swell.
fn contacts(water: &Part, jets: &[Instance]) -> Asset {
    let mut result = Asset::default();
    for jet in jets {
        let [width, flight, speed, seed] = jet.params;
        let m = jet.transform;
        let hit = m.transform_point3(vec3(0., -4.905 * flight * flight, speed * flight));
        let mut patch = surface();
        patch.color = [jet.tint[0], jet.tint[1], width, 1.];
        // A 1.11 m wash around the width of the impact fits inside this box.
        let reach = 1.11 + 0.34 * width;
        let water_point = |i: u32| &water.vertices[i as usize];
        let lo = hit.xz() - Vec2::splat(reach);
        let hi = hit.xz() + Vec2::splat(reach);
        for &[i, j, k] in water.indices.as_chunks::<3>().0 {
            let (a, b, c) = (water_point(i), water_point(j), water_point(k));
            // Reject in X first. Most of this channel is nowhere near the lip.
            let disjoint = |dim: usize, l: f32, r: f32| {
                let (x, y, z) = (a.position[dim], b.position[dim], c.position[dim]);
                (x < l && y < l && z < l) || (x > r && y > r && z > r)
            };
            if disjoint(0, lo.x, hi.x) || disjoint(2, lo.y, hi.y) {
                continue;
            }
            for v in [a, b, c] {
                let delta = Vec3::from_array(v.position) - hit;
                let [x, y, z] = v.position;
                patch.indices.push(patch.vertices.len() as u32);
                patch.vertices.push(Vertex {
                    position: [0., x, z],
                    normal: [v.uv[0], y, seed],
                    uv: [
                        delta.dot(m.x_axis.truncate()),
                        delta.dot(m.z_axis.truncate()),
                    ],
                });
            }
        }
        result.parts.push(patch);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use dream_scenery::vista::{Brush, SIDE, generate};
    fn urban() -> (Site, Landscape) {
        (
            Site::new(Vec2::ZERO, vec2(24., 17.), 11.85),
            Landscape {
                town: 1.,
                modern: 0.66,
                height: 1.,
                relief: 0.22,
                river: 10.,
                forest: 0.82,
                canopy: 0.95,
                ..Default::default()
            },
        )
    }
    #[test]
    fn water_lands_in_the_channel_and_carries_its_current() {
        let (site, mut spec) = urban();
        for (seed, width, flow) in [(613998, 10., 0.64), (0, 5., -1.4), (u32::MAX, 14., 0.)] {
            spec.river = width;
            spec.current = flow;
            let v = generate(seed, site, &spec).unwrap();
            let jets = survey(&v, &spec, site, seed, &[]);
            assert!(!jets.is_empty(), "empty map for seed {seed}");
            for jet in jets {
                let [_, flight, speed, _] = jet.params;
                let m = jet.transform;
                assert!(m.is_finite() && (m.determinant().abs() - 1.).abs() < 1e-5);
                let lip = m.transform_point3(Vec3::ZERO);
                let hit = m.transform_point3(vec3(0., -4.905 * flight * flight, speed * flight));
                let (bottom, level) = v.terrain(hit.xz()).unwrap();
                assert!((hit.y - level.unwrap()).abs() < 1e-4 && hit.y - bottom > 0.21);
                assert!(v.terrain(lip.xz()).unwrap().0 > hit.y);
                let observed = (m.x_axis * jet.tint[0] + m.z_axis * jet.tint[1])
                    .truncate()
                    .xz();
                assert!(
                    observed.distance(v.velocity(hit.xz())) < 1e-4,
                    "wrong current for seed {seed}"
                );
            }
        }
    }
    #[test]
    fn foam_uses_the_same_triangles_and_signed_depth_as_the_river() {
        let (site, spec) = urban();
        let v = generate(613998, site, &spec).unwrap();
        let jets = survey(&v, &spec, site, 613998, &[]);
        let water = &v.water.parts[0];
        let mesh = contacts(water, &jets);
        assert!(!jets.is_empty());
        assert_eq!(mesh.parts.len(), jets.len());
        for (jet, patch) in jets.iter().zip(mesh.parts) {
            let [_, flight, speed, _] = jet.params;
            let m = jet.transform;
            let hit = m.transform_point3(vec3(0., -4.905 * flight * flight, speed * flight));
            assert!(!patch.indices.is_empty());
            let mut covered = false;
            for tri in patch.indices.as_chunks::<3>().0 {
                let p = tri.map(|i| {
                    let vtx = patch.vertices[i as usize];
                    let [_, x, z] = vtx.position;
                    let q = vec2(x, z);
                    let (bed, level) = v.terrain(q).unwrap();
                    assert!((level.unwrap() - bed - vtx.normal[0]).abs() < 1e-4);
                    let [dx, dz] = vtx.uv;
                    let offset = m.transform_vector3(vec3(dx, 0., dz));
                    assert!((hit.xz() + offset.xz()).distance(q) < 1e-4);
                    Vec2::from_array(vtx.uv)
                });
                let sides = [
                    p[0].perp_dot(p[1]),
                    p[1].perp_dot(p[2]),
                    p[2].perp_dot(p[0]),
                ];
                covered |= sides.into_iter().all(|x| x >= 0.) || sides.into_iter().all(|x| x <= 0.);
            }
            assert!(covered, "the impact centre has no foam triangle");
        }
    }
    #[test]
    fn a_brush_moves_or_removes_only_the_affected_lip() {
        let (site, mut spec) = urban();
        spec.forest = 0.;
        let outlets =
            |s: &Landscape| survey(&generate(613998, site, s).unwrap(), s, site, 613998, &[]);
        let lips = |s: &Landscape| {
            outlets(s)
                .into_iter()
                .map(|j| j.transform.w_axis.truncate())
                .collect::<Vec<_>>()
        };
        let original = lips(&spec);
        let focus = vec2(-22.5, -45.5);
        let near = |p: &&Vec3| p.xz().distance(focus) < 2.;
        let before = original.iter().find(near).unwrap();
        spec.brushes.push(Brush {
            x: focus.x,
            z: focus.y,
            radius: 5.,
            rise: 0.42,
        });
        let raised = lips(&spec);
        let after = raised.iter().find(near).unwrap();
        assert!(
            after.y > before.y + 0.15 && after.z > before.z + 0.15,
            "before {before:?} after {after:?}"
        );
        spec.brushes[0].rise = -3.;
        let flooded = lips(&spec);
        assert!(flooded.iter().all(|p| p.xz().distance(focus) > 3.));
        for p in original.iter().filter(|p| p.xz().distance(focus) > 10.) {
            assert!(flooded.contains(p));
        }
        spec.brushes.clear();
        assert_eq!(lips(&spec), original);
    }
    #[test]
    fn the_local_town_mask_and_corridor_reserve_the_bank() {
        let (mut site, mut spec) = urban();
        let v = generate(613998, site, &spec).unwrap();
        let jets = survey(&v, &spec, site, 613998, &[]);
        let x = jets[0].transform.w_axis.x;
        site.corridor = Some([x, 1.3, -10.]);
        let remaining = survey(&v, &spec, site, 613998, &[]);
        assert!(
            !remaining.is_empty()
                && remaining
                    .iter()
                    .all(|j| (j.transform.w_axis.x - x).abs() > 3.)
        );
        spec.fields.town = vec![0; SIDE * SIDE];
        assert!(survey(&v, &spec, site, 613998, &[]).is_empty());
        spec.fields.town.clear();
        spec.river = 0.;
        assert!(survey(&v, &spec, site, 613998, &[]).is_empty());
    }
}
