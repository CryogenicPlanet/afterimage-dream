//! A landscape is independent of the editable props and the nav mesh. Keep
//! its geometry across interior revisions and only re-upload for a new site,
//! seed or terrain recipe. Reflections use this same set of instances.
use super::*;
use crate::geometry::{Instance, Paint, rgb};
use dream_scenery::vista::{self, Landscape, Piece, Site};

// The fold acts on vertices. A 265 m rail drawn as one box becomes a
// chord through the world. Quantise segment counts so whole blocks and
// their trim still instance together. Vertical subdivisions also follow
// compression of tall buildings on the inside of a tight turn.
fn course(m: Mat4) -> Shape {
    let count = |a: Vec4| {
        let edge = a.truncate();
        let span = edge.with_y(0.).length().max(edge.y.abs() * 0.38);
        match span {
            ..=1.15 => 1,
            ..=3.7 => 4,
            ..=8. => 8,
            ..=14. => 16,
            ..=29. => 32,
            ..=58. => 64,
            ..=115. => 128,
            ..=200. => 256,
            _ => 384,
        }
    };
    let counts = [m.x_axis, m.y_axis, m.z_axis].map(count);
    if counts == [1; 3] {
        Shape::Block
    } else {
        Shape::Course(counts)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct SkyFrame {
    mood: [f32; 4],
    tint: [f32; 4],
    source: [f32; 4],
    lights: [f32; 4],
    horizon: [f32; 4],
    zenith: [f32; 4],
    clouds: [f32; 4],
    water: [f32; 4],
    foothills: [f32; 4],
    channel: [f32; 4],
    flow: [f32; 4],
    bodies: [[[f32; 4]; 2]; vista::MAX_BODIES],
    shadow: Mat4,
}
impl SkyFrame {
    pub(super) fn new(s: &vista::Sky, landscape: &Landscape, horizon: &Horizon) -> Self {
        let bearing = |a: f32, e: f32, size: f32| {
            let (x, z) = a.to_radians().sin_cos();
            let (y, l) = e.to_radians().sin_cos();
            [x * l, y, -z * l, size * 0.0205]
        };
        let source = bearing(s.azimuth, s.elevation, s.moon);
        let mut axis = Vec4::from_array(source).truncate();
        axis.y = axis.y.max(0.13);
        axis = axis.normalize();
        let up = if axis.y > 0.98 {
            glam::Vec3::Z
        } else {
            glam::Vec3::Y
        };
        let mut state = Self {
            shadow: Mat4::orthographic_rh(-92., 92., -92., 92., 1., 384.)
                * Mat4::look_at_rh(axis * 192., glam::Vec3::ZERO, up),
            mood: [s.daylight, s.haze, s.aurora, s.stars],
            tint: rgb(s.tint),
            lights: rgb(landscape.lights),
            water: rgb(landscape.lake),
            foothills: [
                landscape.relief,
                if horizon.sea.is_some() {
                    landscape.river
                } else {
                    0.
                },
                landscape.town,
                landscape.forest,
            ],
            channel: horizon.channel,
            flow: [landscape.current, landscape.waves, landscape.clarity, 0.],
            horizon: s.horizon.map_or([0.; 4], rgb),
            zenith: s.zenith.map_or([0.; 4], rgb),
            clouds: [s.clouds, s.drift / 360., s.range_yaw / 360., 0.],
            source,
            bodies: Default::default(),
        };
        state.tint[3] = s.ridges;
        state.water[3] = horizon.extent;
        state.lights[3] = s.bodies.len() as f32;
        for (out, b) in state.bodies.iter_mut().zip(&s.bodies) {
            out[0] = bearing(b.azimuth, b.elevation, b.size);
            out[1] = rgb(b.color);
            out[1][3] = if b.rings { 1. } else { 0. };
        }
        state
    }
}

#[path = "spillway.rs"]
mod spillway;
pub(super) mod transfer;
mod visibility;
pub(super) mod water;
use visibility::Strip;
pub(super) struct Horizon {
    key: Option<(u32, Site, Landscape)>,
    streets: Vec<crate::thoroughfare::Street>,
    pub(super) lamps: Vec<[f32; 4]>,
    pub sea: Option<f32>,
    pub(super) river: Vec<venue::Bounds>,
    pub(super) spray: spillway::Spillways,
    extent: f32,
    channel: [f32; 4],
    shadow_size: u32,
    sun: Option<(Mat4, vista::Bend)>,
    sun_cache: Option<gpu::TextureView>,
    strips: Vec<Strip>,
    draws: Instances,
    meshes: BTreeMap<Shape, Geometry>,
}
impl Default for Horizon {
    fn default() -> Self {
        Self {
            key: None,
            streets: Vec::new(),
            lamps: Vec::new(),
            sea: None,
            river: Vec::new(),
            spray: Default::default(),
            extent: 0.,
            channel: [0.; 4],
            shadow_size: SHADOW_SIZE,
            sun: None,
            sun_cache: None,
            strips: Vec::new(),
            draws: Default::default(),
            meshes: BTreeMap::new(),
        }
    }
}
impl Horizon {
    pub(super) fn prepare(
        &mut self,
        d: &gpu::Device,
        q: &gpu::Queue,
        table: &gpu::Buffer,
        v: &View<'_>,
    ) {
        let seed = v.venue.seed;
        let recipe = &v.environment.landscape;
        let site = v.venue.footprint_site();
        if self
            .key
            .as_ref()
            .is_some_and(|(s, b, l)| *s == seed && *b == site && l == recipe)
            && self.streets == v.foreground.streets
        {
            return;
        }
        self.sun = None;
        let mut moving = false;
        let vista = match crate::environment::survey(seed, site, recipe) {
            Ok(view) => view,
            Err(reason) => {
                eprintln!("Invalid landscape: {reason}");
                return;
            }
        };
        self.key = Some((seed, site, recipe.clone()));
        water::bake(q, table, &vista);
        self.sea = vista.water.parts.first().map(|m| m.vertices[0].position[1]);
        // Continue the quay at the centre of the mesh's 82–126 m fade.
        self.channel = [
            recipe.river_at(seed, site, -104.).0,
            recipe.river_at(seed, site, 104.).0,
            self.sea.unwrap_or(-site.drop),
            (recipe.seed.unwrap_or(seed) % 1024) as f32,
        ];
        // Carry an open sea through the horizon. A stream that just
        // intersects the far edge should still end in foothills.
        self.extent = self.sea.map_or(0., |level| {
            let (wet, total) = vista.land.parts[0]
                .vertices
                .iter()
                .filter(|v| {
                    let [x, _, z] = v.position;
                    x * x + z * z > 105. * 105.
                })
                .fold((0usize, 0usize), |(wet, total), v| {
                    (wet + usize::from(v.position[1] < level), total + 1)
                });
            ((wet as f32 / total.max(1) as f32 - 0.22) * 1.87).clamp(0., 1.)
        });
        let mut objects = Batch::default();
        self.streets.clone_from(&v.foreground.streets);
        self.spray.prepare(d, &vista, v, &mut objects);
        crate::thoroughfare::curbs(&vista, &self.streets, v.time, &mut objects);
        self.lamps =
            crate::thoroughfare::lamps(&vista, &self.streets, v.time, recipe.lights, &mut objects);
        crate::thoroughfare::galleries(&vista, &self.streets, site.center, v.time, &mut objects);
        let (land, river) = vista.panorama(seed, recipe);
        self.river = reflections::river_bounds(&river, recipe.waves);
        objects.painted(
            land,
            Mat4::IDENTITY,
            Paint::new(
                recipe.ground,
                if recipe.fields.town.is_empty() {
                    recipe.town
                } else {
                    1.
                },
                0.,
                0.,
                35.,
            ),
        );
        objects.painted(
            river,
            Mat4::IDENTITY,
            Paint::new(recipe.lake, 0., 0., 0., 36.),
        );
        let mut trees: [Vec<Instance>; 21] = Default::default();
        for i in &vista.instances {
            if matches!(i.piece, Piece::Reed(_))
                && self
                    .streets
                    .iter()
                    .any(|s| s.covers(glam::vec2(i.transform.w_axis.x, i.transform.w_axis.z), 0.24))
            {
                continue;
            }
            moving |= i.motion[2] != 0. || i.motion[3] != 0.;
            let (shape, x, y, style) = match i.piece {
                Piece::Glass { columns, floors } => {
                    (Shape::Block, columns as f32, floors as f32, 61.)
                }
                Piece::Wall { columns, floors } => {
                    (Shape::Block, columns as f32, floors as f32, 33.)
                }
                Piece::Cedar { .. } => (Shape::Block, i.course[0], i.course[1], 95.),
                Piece::Deck | Piece::Stone => (Shape::Block, i.course[0], i.course[1], 38.),
                Piece::Iron => (Shape::Block, i.course[0], -i.course[1].max(1.), 33.),
                Piece::Post => (Shape::Cylinder, 0., -1., 33.),
                Piece::Lantern => (Shape::Block, 1., 0., 39.),
                Piece::Cornice => (Shape::Block, 0., 0., 33.),
                Piece::Roof => (Shape::Roof, 1., 0., 33.),
                Piece::Spire => (Shape::Cone, 0., -1., 33.),
                Piece::Light => (Shape::Block, 0., 0., 39.),
                Piece::Pine(id) | Piece::Broadleaf(id) | Piece::Reed(id) | Piece::Rock(id) => {
                    let p = i.transform.w_axis;
                    let close = (glam::vec2(p.x, p.z) - site.center)
                        .abs()
                        .cmplt(site.half + glam::Vec2::splat(29.))
                        .all();
                    let (offset, variant) = match i.piece {
                        Piece::Pine(_) => (if close { 0 } else { 3 }, 0.),
                        Piece::Broadleaf(_) => (if close { 6 } else { 9 }, 1.),
                        Piece::Rock(_) => (12, 2.),
                        Piece::Reed(3..) => (15, 4.),
                        Piece::Reed(_) => (15, 3.),
                        _ => unreachable!(),
                    };
                    let sway = close || matches!(i.piece, Piece::Reed(3..));
                    trees[id as usize + offset].push(Instance {
                        transform: i.transform,
                        tint: rgb(i.color),
                        params: [if sway { 1. } else { 0. }, variant, i.seed, 37.],
                        motion: i.motion,
                    });
                    continue;
                }
            };
            let transform = if i.piece == Piece::Post {
                i.transform * Mat4::from_scale(glam::vec3(0.5, 1., 0.5))
            } else {
                i.transform
            };
            objects.moving(
                if shape == Shape::Block {
                    course(transform)
                } else {
                    shape
                },
                transform,
                Paint::new(i.color, x, y, i.seed, style),
                i.motion,
            );
        }
        for (id, group) in trees.into_iter().enumerate() {
            if group.is_empty() {
                continue;
            }
            let v = (id % 3) as u8;
            let shape = match id {
                0..=2 => vista::pine(v),
                3..=5 => vista::far_pine(v),
                6..=11 => vista::broadleaf(v, id >= 9),
                12..=14 => vista::outcrop(v),
                _ => vista::sedge((id - 15) as u8),
            };
            objects.repeated(shape, group);
        }
        for group in &vista.assemblies {
            let mut model = group.model.clone();
            // The distance pass uses tinted reflective glass, so the entire
            // assembly can share a depth-writing instance and shadow pass.
            for part in &mut model.parts {
                if part.color[3] < 0.999 {
                    part.metal = part.metal.max(0.63);
                    part.roughness = 0.14;
                    part.color[3] = 1.;
                }
                part.material.clear();
            }
            let instances = group
                .anchors
                .iter()
                .map(|a| {
                    moving |= a.bob != 0. || a.spin != 0.;
                    Instance {
                        transform: a.transform,
                        // The -2 tint mode retains the brightness of each material.
                        tint: a.color.map_or([1.; 4], rgb),
                        params: [if a.color.is_some() { -2. } else { 0. }, 0., 0., 60.],
                        motion: [a.transform.w_axis.x, a.transform.w_axis.z, a.spin, a.bob],
                    }
                })
                .collect();
            objects.repeated(model, instances);
        }
        self.meshes.clear();
        // The draw order inside one opaque recipe may be chosen once. Static
        // instances stay in front of their moving siblings in the buffer.
        for (shape, set) in &mut objects.opaque {
            if matches!(shape, Shape::Block | Shape::Course(_) | Shape::Roof)
                || set.first().is_some_and(visibility::vegetation)
            {
                set.sort_by_key(|i| (visibility::animated(i), visibility::cell(i)));
            } else if moving {
                set.sort_by_key(visibility::animated);
            }
        }
        self.draws.upload(d, q, &mut self.meshes, &objects);
        self.meshes
            .entry(Shape::Block)
            .or_insert_with(|| Geometry::new(d, Shape::Block, &objects, false));
        self.strips = self
            .draws
            .draws
            .iter()
            .map(|(shape, range)| {
                let group = &objects.opaque[shape];
                let bounds = group
                    .first()
                    .filter(|i| {
                        matches!(shape, Shape::Block | Shape::Course(_) | Shape::Roof)
                            || visibility::vegetation(i)
                    })
                    .and_then(|_| objects.bounds(*shape));
                Strip::new(group, range.clone(), bounds)
            })
            .collect();
        if moving {
            if self
                .sun_cache
                .as_ref()
                .is_none_or(|v| v.texture().width() != self.shadow_size)
            {
                self.sun_cache = Some(
                    target(
                        d,
                        self.shadow_size,
                        self.shadow_size,
                        pipeline::DEPTH,
                        Tex::COPY_SRC,
                    )
                    .create_view(&Default::default()),
                );
            }
        } else {
            self.sun_cache = None;
        }
    }
    pub(super) fn resize_shadow(&mut self, d: &gpu::Device, size: u32) {
        if self.shadow_size == size {
            return;
        }
        self.shadow_size = size;
        self.sun = None;
        if self.sun_cache.is_some() {
            self.sun_cache = Some(
                target(d, size, size, pipeline::DEPTH, Tex::COPY_SRC)
                    .create_view(&Default::default()),
            );
        }
    }
    pub(super) fn sun_changed(&mut self, sky: SkyFrame, bend: vista::Bend) -> bool {
        let image = (sky.shadow, bend);
        self.sun.replace(image) != Some(image)
    }
    pub(super) fn shadow(
        &self,
        cmd: &mut gpu::CommandEncoder,
        out: &gpu::TextureView,
        changed: bool,
        pipeline: &gpu::RenderPipeline,
        bindings: &gpu::BindGroup,
        times: &mut gpu_profile::Passes,
    ) {
        let mut render = |cmd: &mut gpu::CommandEncoder, target: &gpu::TextureView, moving| {
            let mut r = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                timestamp_writes: times.render(if moving {
                    "moving_shadow"
                } else {
                    "valley_shadow"
                }),
                label: Some(if moving {
                    "Moving shadows"
                } else {
                    "Valley shadows"
                }),
                color_attachments: &[],
                depth_stencil_attachment: Some(gpu::RenderPassDepthStencilAttachment {
                    view: target,
                    depth_ops: Some(gpu::Operations {
                        load: if moving {
                            gpu::LoadOp::Load
                        } else {
                            gpu::LoadOp::Clear(1.)
                        },
                        store: gpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            r.set_pipeline(pipeline);
            r.set_bind_group(0, bindings, &[]);
            self.draw_selected(&mut r, None, moving);
        };
        if changed {
            render(cmd, self.sun_cache.as_ref().unwrap_or(out), false);
        }
        if let Some(depth) = &self.sun_cache {
            debug_assert_eq!(depth.texture().size(), out.texture().size());
            cmd.copy_texture_to_texture(
                depth.texture().as_image_copy(),
                out.texture().as_image_copy(),
                out.texture().size(),
            );
            render(cmd, out, true);
        }
    }
    pub(super) fn draw(&self, r: &mut gpu::RenderPass, view: &venue::Frustum) {
        self.draw_selected(r, Some(view), false);
    }
    fn draw_selected(&self, r: &mut gpu::RenderPass, view: Option<&venue::Frustum>, moving: bool) {
        let Some(buffer) = &self.draws.buffer else {
            return;
        };
        r.set_vertex_buffer(1, buffer.slice(..));
        let planes = view.map(|v| &v.planes);
        let bend = view.map_or_else(|| self.sun.map(|(_, b)| b).unwrap_or_default(), |v| v.bend);
        for ((shape, _), strip) in self.draws.draws.iter().zip(&self.strips) {
            let m = if bend.bend[2] == 0. && matches!(shape, Shape::Course(_)) {
                &self.meshes[&Shape::Block]
            } else {
                &self.meshes[shape]
            };
            let mut bound = false;
            strip.visible(planes, bend, moving, |indices| {
                if !bound {
                    r.set_vertex_buffer(0, m.v.slice(..));
                    r.set_index_buffer(m.i.slice(..), gpu::IndexFormat::Uint32);
                    bound = true;
                }
                r.draw_indexed(0..m.n, 0, indices);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{vec2, vec3};

    #[test]
    fn a_folded_rail_follows_the_same_curve_as_the_carriage() {
        let site = Site::new(vec2(0., 0.), vec2(22., 14.), 11.85);
        let m = Mat4::from_scale(vec3(0.112, 0.159, 265.4));
        let Shape::Course([1, 1, n]) = course(m) else {
            panic!("missing rail segments")
        };
        let mesh = Mesh::make(course(m), &Batch::default());
        assert!(mesh.vertices.len() >= n as usize * 8);
        for radius in [8., 18., 50.] {
            let bend = vista::Fold {
                radius,
                ..Default::default()
            }
            .bend(site, 1.);
            let point = |j: f32| bend.point(m.transform_point3(vec3(0., 0., j / n as f32 - 0.5)));
            for j in 0..n {
                let i = j as f32;
                let chord = (point(i) + point(i + 1.)) * 0.5;
                assert!(chord.distance(point(i + 0.5)) < 0.009);
            }
        }
    }
}
