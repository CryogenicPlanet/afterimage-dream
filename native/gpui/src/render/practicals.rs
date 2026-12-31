//! A made light is part of the mesh. Measure its luminous surface once,
//! then carry those samples with the draw, including each copy and joint.
use super::{Batch, Frame, Shape, Use, gpu, pipeline, storage, venue};
use crate::{geometry::Instance, stage::View};
use bytemuck::{Pod, Zeroable};
use dream_scenery::vista::Bend;
use glam::{Mat4, Quat, Vec2, Vec3, Vec3Swizzles, Vec4, vec2, vec3};

#[repr(C)]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
pub(super) struct Light {
    pub center: Vec4,
    pub power: Vec4,
}

/// The tool in hand, then up to two lights standing in the world.
pub(super) const SPOTS: usize = 3;
/// Radius of a standing light's glass in metres. Matches spot_lens() in frame.wgsl.
const LENS: f32 = 0.045;
/// Dust per standing light. Matches MOTES in practicals.wgsl.
pub(super) const MOTES: u32 = 1400;

/// One directional shadow. The fourth component of the origin is its
/// throw in metres, axis.w the cone slope, colour.w the sightline distance.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct Spot {
    pub origin: Vec4,
    pub axis: Vec4,
    pub colour: Vec4,
    vp: Mat4,
}
impl Spot {
    pub fn from_hand(v: &View, pose: Mat4) -> Option<Self> {
        let (target, landed) = v.beam_target?;
        let (hand, stride, pace) = v.hand?;
        let d = hand.device.as_ref()?;
        let beam = d.beam?;
        if v.lens_focus > 0. {
            return None;
        }
        let origin = d
            .emitter(pose * d.grip(hand, v.time, stride, pace))
            .w_axis
            .truncate();
        let delta = if v.climbing {
            target
        } else {
            v.bend.point(target)
        } - origin;
        let axis = delta.try_normalize()?;
        let up = if axis.y.abs() > 0.98 {
            Vec3::Z
        } else {
            Vec3::Y
        };
        let slope = beam.angle.to_radians().tan();
        // Overscan past the feathered edge, with a little space for PCF.
        let projection = Mat4::perspective_rh(2. * (slope * 1.84).atan(), 1., 0.026, beam.range);
        let tint = Vec4::from_array(crate::geometry::rgb(beam.color))
            .truncate()
            .powf(2.2);
        let pulse = hand.recoil.powi(4);
        // Negative distances carry mist only, without a reflected pool.
        let reach = delta.length().min(beam.range) * if landed { 1. } else { -1. };
        Some(Self {
            origin: origin.extend(beam.range),
            axis: axis.extend(slope),
            colour: (tint * beam.power * (1. + 0.62 * pulse)).extend(reach),
            vp: projection * Mat4::look_to_rh(origin, axis, up),
        })
    }

    /// A light on a stand or in the rigging. The target gives its direction
    /// only: the beam runs on until its own shadow map finds a surface.
    fn standing(from: Vec3, to: Vec3, beam: crate::equipment::Beam, bend: Bend) -> Option<Self> {
        let origin = bend.point(from);
        let delta = bend.point(to) - origin;
        let axis = delta.try_normalize()?;
        let slope = beam.angle.to_radians().tan();
        // The cone leaves a disc of glass, so its apex sits behind the lamp.
        // Start past the housing, which must never shade its own light.
        let setback = LENS / slope;
        let projection = Mat4::perspective_rh(
            2. * (slope * 1.84).atan(),
            1.,
            setback + 0.09,
            setback + beam.range,
        );
        // Carry one frame along the shortest arc. A fixed up vector would
        // spin the shadow texels as the aim crosses overhead. Some direction
        // must lack a stable frame. This one slants up into the rafters.
        let rest = vec3(0.31, -0.83, 0.46).normalize();
        let up = Quat::from_rotation_arc(rest, axis) * rest.any_orthonormal_vector();
        let tint = Vec4::from_array(crate::geometry::rgb(beam.color))
            .truncate()
            .powf(2.2);
        Some(Self {
            origin: origin.extend(beam.range),
            axis: axis.extend(slope),
            colour: (tint * beam.power).extend(delta.length().min(beam.range)),
            vp: projection * Mat4::look_to_rh(origin - axis * setback, axis, up),
        })
    }

    pub fn lit(&self) -> bool {
        self.origin.w > 0.
    }

    /// Whether a person at this point could stand in the light, on screen or off.
    pub fn reaches(&self, body: Vec3) -> bool {
        let delta = body - self.origin.truncate();
        let z = delta.dot(self.axis.truncate());
        let across = (delta - z * self.axis.truncate()).length();
        self.lit()
            && z > -1.2
            && z < self.origin.w + 1.2
            && across < 1.2 + 1.8 * (LENS + z.max(0.) * self.axis.w)
    }

    fn bounds(&self) -> venue::Bounds {
        let from = self.origin.truncate();
        let axis = self.axis.truncate();
        let to = from + axis * self.origin.w;
        let disc = (Vec3::ONE - axis * axis).max(Vec3::ZERO).map(f32::sqrt);
        let near = disc * (1.8 * LENS);
        let far = disc * (1.8 * (LENS + self.origin.w * self.axis.w));
        venue::Bounds::new((from - near).min(to - far), (from + near).max(to + far))
    }
}

/// Standing lights whose beam can reach a pixel of some view. The others
/// cost neither a shadow map nor a wider fragment shader.
pub(super) fn standing(v: &View, visible: impl Fn(venue::Bounds) -> bool) -> [Spot; SPOTS - 1] {
    let mut list = [Spot::zeroed(); SPOTS - 1];
    let lights = v
        .shafts
        .iter()
        .flatten()
        .filter_map(|&(from, to, beam)| Spot::standing(from, to, beam, v.bend))
        .filter(|s| visible(s.bounds()));
    for (slot, spot) in list.iter_mut().zip(lights) {
        *slot = spot;
    }
    list
}

pub(super) enum ShadowView<'a> {
    Ground,
    Bulb(usize, &'a venue::Frustum),
    Beam(&'a venue::Frustum),
}

pub(super) struct Design {
    sources: Vec<Emitter>,
    center: Vec3,
    radius: f32,
}

struct Emitter {
    center: Vec3,
    area: f32,
    colour: Vec3,
}

struct Patch {
    center: Vec3,
    area: f32,
    lo: Vec3,
    hi: Vec3,
}

// Equal finishes are batched together. Separate disconnected bulbs (even
// centimetres apart) and sample long strips, up to four points per part.
// Use the triangles' extent for the gap test: a coarse, solid box only
// has a handful of triangle centres, but its surface crosses the midplane.
fn gather(samples: &mut [Patch], colour: Vec3, depth: usize, out: &mut Vec<Emitter>) {
    if samples.is_empty() {
        return;
    }
    if depth < 2 {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        for p in &*samples {
            lo = lo.min(p.lo);
            hi = hi.max(p.hi);
        }
        let span = hi - lo;
        let axis = span.max_position();
        let cut = lo[axis] + 0.5 * span[axis];
        let gap = samples.iter().all(|p| p.hi[axis] < cut || p.lo[axis] > cut);
        let long = span[axis] > 0.55 && span.min_element() < 0.7 * span[axis];
        if gap || long {
            let mut end = 0;
            for i in 0..samples.len() {
                if samples[i].center[axis] < cut {
                    samples.swap(i, end);
                    end += 1;
                }
            }
            if end > 0 && end < samples.len() {
                let (left, right) = samples.split_at_mut(end);
                gather(left, colour, depth + 1, out);
                gather(right, colour, depth + 1, out);
                return;
            }
        }
    }
    let sum = samples
        .iter()
        .map(|p| p.center.extend(1.) * p.area)
        .sum::<Vec4>();
    if sum.w > 1e-7 {
        out.push(Emitter {
            center: sum.truncate() / sum.w,
            area: sum.w,
            colour,
        });
    }
}

impl Design {
    pub fn new(batch: &Batch, key: Shape) -> Self {
        let asset = batch.source(key).unwrap();
        let rows = &batch.opaque[&key];
        let row = rows
            .iter()
            .find(|r| super::live_instance(r))
            .unwrap_or(&rows[0]);
        Self::from_asset(&asset, row)
    }

    pub fn from_asset(asset: &dream_scenery::Asset, row: &Instance) -> Self {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        let mut sources = Vec::new();
        for part in &asset.parts {
            if crate::geometry::translucent(part) {
                continue;
            }
            for v in &part.vertices {
                let p = Vec3::from_array(v.position);
                lo = lo.min(p);
                hi = hi.max(p);
            }
            // Match building()'s per-instance styleProp colour and glow overrides.
            let mut strength = part.emission;
            if row.params[0] <= -2. && row.params[3] >= 0. {
                strength = row.params[3];
            }
            if strength <= 0. {
                continue;
            }
            let mut c = Vec4::from_array(part.color).truncate();
            if row.params[0] == -2. {
                c = Vec4::from_array(row.tint).truncate()
                    * (0.78 + 0.38 * c.dot(vec3(0.2126, 0.7152, 0.0722)));
            }
            let mut faces = Vec::with_capacity(part.indices.len() / 3);
            for &[i, j, k] in part.indices.as_chunks::<3>().0 {
                let [a, b, c] = [i, j, k].map(|i| Vec3::from(part.vertices[i as usize].position));
                let area = (b - a).cross(c - a).length() * 0.5;
                if area > 0. {
                    faces.push(Patch {
                        center: (a + b + c) / 3.,
                        area,
                        lo: a.min(b).min(c),
                        hi: a.max(b).max(c),
                    });
                }
            }
            gather(&mut faces, c.powf(2.2) * strength, 0, &mut sources);
        }
        Self {
            sources,
            center: (lo + hi) * 0.5,
            radius: lo.distance(hi) * 0.5,
        }
    }

    // A conservative envelope bounds just the fragment work. The actual
    // shadows always come from the triangles, including on flexing joints.
    fn footprint(&self, row: &Instance, bend: Bend) -> Option<(Vec2, Vec2)> {
        let radius = (self.radius + row.motion[2].abs()) * row.transform.x_axis.truncate().length();
        let p = row.transform.transform_point3(self.center);
        let (p, r) = bend.bounds(p, Vec3::splat(radius));
        if p.y - r.y > 0.2 || p.y + r.y < -0.06 {
            return None;
        }
        let pad = r.xz() + 0.42;
        Some((p.xz() - pad, p.xz() + pad))
    }
}

impl Emitter {
    fn placed(&self, row: &Instance, bend: Bend) -> Light {
        let [phase, pivot, flex, mode] = row.motion;
        let p = if mode == -3. {
            crate::transit::sight::flex_vertex(self.center, pivot, flex, phase)
        } else {
            self.center
        };
        let position = bend.point(row.transform.transform_point3(p));
        // The game uses uniform scale for props, joint pulses and copies.
        let area = self.area * row.transform.x_axis.truncate().length_squared();
        let core = (area / (4. * std::f32::consts::PI))
            .sqrt()
            .clamp(0.045, 0.57);
        let power = self.colour * (3.6 * area / (1. + 0.53 * area));
        let reach = (1.5 + 2. * power.max_element().sqrt()).min(6.);
        Light {
            center: position.extend(reach),
            power: power.extend(core),
        }
    }
}

pub(super) fn lighting<'a>(
    v: &View,
    eye: Vec3,
    atlas: Atlas,
    design: impl Fn(Shape) -> &'a Design,
    visible: impl Fn(Vec4) -> bool,
) -> ([Light; 4], Vec4) {
    let mut list = [Light::default(); 4];
    let mut rank = [0.; 4];
    let mut lo = Vec2::splat(f32::INFINITY);
    let mut hi = -lo;
    for batch in [&v.venue.room, &v.foreground] {
        for &key in &batch.designs {
            let Some(rows) = batch.opaque.get(&key) else {
                continue;
            };
            let mut live = rows.iter().filter(|row| super::live_instance(row)).peekable();
            if live.peek().is_none() {
                continue;
            }
            let model = design(key);
            for row in live {
                if let Some((a, b)) = model.footprint(row, v.bend) {
                    lo = lo.min(a);
                    hi = hi.max(b);
                }
                for source in &model.sources {
                    let light = source.placed(row, v.bend);
                    let distance = eye.distance_squared(light.center.truncate());
                    // Preserve author order between equal nearby emitters as
                    // the observer walks around an assembly.
                    let score = light.power.truncate().max_element() / distance.max(25.);
                    if score <= rank[3] || !visible(light.center) {
                        continue;
                    }
                    let i = rank.partition_point(|s| *s >= score);
                    rank[i..].rotate_right(1);
                    list[i..].rotate_right(1);
                    rank[i] = score;
                    list[i] = light;
                }
            }
        }
    }
    let window = vec2(6., 4.);
    lo = lo.max(eye.xz() - window);
    hi = hi.min(eye.xz() + window);
    let contact = if hi.cmpgt(lo).all() {
        // Stationary texels even while the camera walks or the arm rotates.
        let grid = atlas.contact_grid();
        let p = ((lo + hi) * 0.5 * grid).round() / grid;
        let e = (hi - lo) * 0.5 + 0.03;
        Vec4::new(p.x, p.y, e.x, e.y)
    } else {
        Vec4::ZERO
    };
    (list, contact)
}

// Reserve a strip below the 3072 × 2304 key for two six-face shadows
// and a 768 × 256 contact map. All regions scale uniformly by 2, 1, 1/2
// or 1/4 so normalized atlas UVs remain exact across shadow presets.
// The lighting pass already uses all 16 sampled texture slots on WebGPU.
// Mirrors read the same world-space atlas.
pub(super) const KEY_W: u32 = 3072;
pub(super) const KEY_H: u32 = 2304;
pub(super) const STRIP: u32 = 256;
const FACE: u32 = 192;
const FACES: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Atlas {
    num: u32,
    den: u32,
}
impl Atlas {
    pub const fn new(shadows: u8) -> Self {
        match shadows {
            0 => Self { num: 1, den: 4 },
            1 => Self { num: 1, den: 2 },
            2 => Self { num: 1, den: 1 },
            _ => Self { num: 2, den: 1 },
        }
    }
    const fn scale(self, value: u32) -> u32 {
        value * self.num / self.den
    }
    pub const fn width(self) -> u32 {
        self.scale(KEY_W)
    }
    pub const fn height(self) -> u32 {
        self.scale(KEY_H + STRIP)
    }
    pub const fn key_width(self) -> u32 {
        self.scale(KEY_W)
    }
    pub const fn key_height(self) -> u32 {
        self.scale(KEY_H)
    }
    pub const fn strip(self) -> u32 {
        self.scale(STRIP)
    }
    /// Left edge and face size of one lamp's six shadows. Each spot takes a
    /// square off the right of the strip. Matches lamp_faces() in practicals.wgsl.
    const fn lamp(self, index: u32, spots: usize) -> (u32, u32) {
        let (pitch, face) = match (spots, index) {
            (0, _) | (1, 0) => (FACE, FACE),
            (1, _) => (FACE, FACE * 3 / 4),
            _ => (FACE * 2 / 3, FACE * 2 / 3),
        };
        (self.scale(index * 6 * pitch), self.scale(face))
    }
    pub const fn contact_x(self) -> u32 {
        self.scale(FACES as u32 * FACE)
    }
    pub const fn contact_w(self) -> u32 {
        self.scale(KEY_W - FACES as u32 * FACE)
    }
    pub const fn valley(self) -> u32 {
        self.scale(super::SHADOW_SIZE)
    }
    pub fn contact_grid(self) -> Vec2 {
        vec2(64., 32.) * (self.num as f32 / self.den as f32)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Projection {
    vp: Mat4,
    mode: [u32; 4],
}

pub(super) struct Cameras {
    faces: [(gpu::Buffer, gpu::BindGroup); FACES + 2 + SPOTS],
}

fn projection(light: Light, face: usize) -> Mat4 {
    // Light -> receiver, dominant axis forward. Same cyclic swizzle for
    // positive and negative faces because the shadow pass is two-sided.
    let axes = [Vec3::X, Vec3::Y, Vec3::Z];
    let axis = face / 2;
    let forward = axes[axis] * if face.is_multiple_of(2) { 1. } else { -1. };
    let near = light.power.w * 0.76;
    let far = light.center.w;
    let depth = far / (far - near);
    let camera = Mat4::from_cols(
        (axes[(axis + 1) % 3] * 0.90).extend(0.),
        (axes[(axis + 2) % 3] * 0.90).extend(0.),
        (forward * depth).extend(-near * depth),
        forward.extend(0.),
    )
    .transpose();
    camera * Mat4::from_translation(-light.center.truncate())
}

impl Cameras {
    pub fn new(d: &gpu::Device, layout: &gpu::BindGroupLayout) -> Self {
        let faces = std::array::from_fn(|_| {
            let matrix = storage(
                d,
                "Shadow camera",
                Use::UNIFORM,
                size_of::<Projection>() as u64,
            );
            let bindings = pipeline::group_from(d, layout, &[matrix.as_entire_binding()], 7);
            (matrix, bindings)
        });
        Self { faces }
    }

    pub fn key(&self, r: &mut gpu::RenderPass, atlas: Atlas) {
        // The first binding stays zero-initialized for the fixed key.
        r.set_bind_group(1, &self.faces[0].1, &[]);
        r.set_viewport(
            0.,
            0.,
            atlas.key_width() as f32,
            atlas.key_height() as f32,
            0.,
            1.,
        );
    }

    pub fn draw(
        &self,
        q: &gpu::Queue,
        r: &mut gpu::RenderPass,
        view: &Frame,
        atlas: Atlas,
        mut draw: impl FnMut(&mut gpu::RenderPass, ShadowView<'_>),
    ) {
        let spots = view.spots.iter().filter(|s| s.lit()).count();
        if view.contact.z == 0. && view.practicals[0].center.w == 0. && spots == 0 {
            return;
        }
        let bind = |r: &mut gpu::RenderPass, slot: usize, vp: Mat4, mode: u32| {
            let (buffer, group) = &self.faces[slot];
            q.write_buffer(
                buffer,
                0,
                bytemuck::bytes_of(&Projection {
                    vp,
                    mode: [mode, 0, 0, 0],
                }),
            );
            r.set_bind_group(1, group, &[]);
        };
        let strip_y = atlas.key_height() as f32;
        if view.contact.z > 0. {
            // View the first 34 cm from below. Feet register at their own
            // height even when a tabletop blocks the overhead projection.
            let [x, z, _, _] = view.contact.to_array();
            let (w, h) = (12., 8.);
            let vp = Mat4::from_cols(
                Vec4::X * (2. / w),
                Vec4::Z * 2.5,
                Vec4::Y * (-2. / h),
                Vec4::new(-2. * x / w, 2. * z / h, 0.15, 1.),
            );
            bind(r, 1, vp, 1);
            r.set_viewport(
                atlas.contact_x() as f32,
                strip_y,
                atlas.contact_w() as f32,
                atlas.strip() as f32,
                0.,
                1.,
            );
            draw(r, ShadowView::Ground);
        }
        let mut camera = *view;
        // Leave the key and contact map untouched. The lamps' faces give up
        // only as much of the strip as the spots in this frame need.
        for (tile, (i, spot)) in (1..).zip(view.spots.iter().enumerate().filter(|(_, s)| s.lit())) {
            camera.vp = spot.vp;
            // A standing light may sit inside its own luminous mesh.
            bind(r, FACES + 2 + i, camera.vp, if i == 0 { 3 } else { 2 });
            let size = atlas.strip();
            r.set_viewport(
                (atlas.contact_x() - tile * size) as f32,
                strip_y,
                size as f32,
                size as f32,
                0.,
                1.,
            );
            draw(r, ShadowView::Beam(&venue::Frustum::new(&camera, None)));
        }
        for i in 0..FACES {
            let light = view.practicals[i / 6];
            if light.center.w == 0. {
                break;
            }
            camera.vp = projection(light, i % 6);
            bind(r, i + 2, camera.vp, 2);
            let (left, face) = atlas.lamp(i as u32 / 6, spots);
            let x = left + (i % 6) as u32 * face;
            r.set_viewport(x as f32, strip_y, face as f32, face as f32, 0., 1.);
            draw(
                r,
                ShadowView::Bulb(i / 6, &venue::Frustum::new(&camera, None)),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;

    fn scene(rule: &str) -> Game {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        g.rule(rule, 0).unwrap();
        g
    }

    fn probe(v: &View, visible: bool) -> ([Light; 4], Vec4) {
        let mut designs = std::collections::BTreeMap::new();
        for batch in [&v.venue.room, &v.foreground] {
            for &key in &batch.designs {
                designs.insert(key, Design::new(batch, key));
            }
        }
        lighting(
            v,
            Vec3::ZERO,
            Atlas::new(2),
            |key| &designs[&key],
            |_| visible,
        )
    }

    fn sample(v: &View) -> Vec<Light> {
        probe(v, true)
            .0
            .into_iter()
            .filter(|l| l.center.w > 0.)
            .collect()
    }

    #[test]
    fn two_bulbs_share_a_finish_but_follow_their_own_mesh() {
        let mut g=scene("craft('Rail',0,-3,[oval('light#66CCFF',[.15,.7,0],[.12,.12,.12]),oval('light#66CCFF',[-.15,.7,0],[.12,.12,.12])],true);
            styleProp('Rail',0,-3,{yaw:90,lift:.3,scale:1.2})");
        let saved = g.view().freeze();
        let lamps = sample(&saved);
        assert_eq!(lamps.len(), 2);
        for z in [-3.18, -2.82] {
            assert!(
                lamps
                    .iter()
                    .any(|l| l.center.truncate().distance(vec3(0., 1.14, z)) < 0.003),
                "{:?}",
                lamps.iter().map(|l| l.center).collect::<Vec<_>>()
            );
        }
        assert!(lamps[0].power.z > lamps[0].power.x);
        g.rule("styleProp('Rail',0,-3,{glow:0})", 0).unwrap();
        assert!(sample(&g.view()).is_empty());
        assert_eq!(sample(&saved).len(), 2);
        g.rule("removeProp('Rail',0,-3)", 0).unwrap();
        assert!(g.view().venue.room.designs.is_empty());
    }

    #[test]
    fn hidden_designs_skip_lookup_and_emit_no_lights_or_contact() {
        let g = scene(
            "craft('HiddenLamp',0,-3,[box('wood',[0,.1,0],[.45,.2,.45])]);
            styleProp('HiddenLamp',0,-3,{color:0xFF2400,glow:2})",
        );
        let mut v = g.view().freeze();
        let room = v.venue.to_mut();
        for &key in &room.room.designs {
            for row in room.room.opaque.get_mut(&key).unwrap() {
                row.transform = Mat4::ZERO;
            }
        }
        // Instances::upload skips keys with no live instances, so lighting()
        // must not look them up in the uploaded mesh table or emit phantom light.
        let (lights, contact) = lighting(
            &v,
            Vec3::ZERO,
            Atlas::new(2),
            |key| panic!("looked up hidden design {key:?}"),
            |_| true,
        );
        assert!(lights.iter().all(|l| l.center == Vec4::ZERO));
        assert_eq!(contact, Vec4::ZERO);
    }

    #[test]
    fn source_tracks_the_joint_and_retires_with_it() {
        let mut g = scene(
            "animate('Turn',[
            box('wood',[0,.1,0],[.4,.2,.4]),
            joint(oval('light#FF6633',[.8,.82,0],[.24,.24,.24]),{axis:[0,1,0],spin:90})
        ],[0,-3],{solid:false})",
        );
        for expected in [vec3(0.8, 0.82, -3.), vec3(0., 0.82, -3.8)] {
            let lamps = sample(&g.view());
            assert_eq!(lamps.len(), 1);
            assert!(
                lamps[0].center.truncate().distance(expected) < 0.003,
                "{:?}",
                lamps[0].center
            );
            for _ in 0..60 {
                g.tick();
            }
        }
        g.rule("eraseMotion('Turn')", 0).unwrap();
        assert!(sample(&g.view()).is_empty());
    }

    #[test]
    fn a_lifted_light_retains_its_colour_but_loses_foot_contact() {
        let mut g = scene(
            "craft('Disc',0,-3,[box('wood',[0,.1,0],[.45,.2,.45])]);
            styleProp('Disc',0,-3,{color:0xFF2400,glow:2})",
        );
        let (lamps, contact) = probe(&g.view(), true);
        assert!(lamps[0].power.x > lamps[0].power.y && contact.z > 0.);
        assert_eq!(probe(&g.view(), false).0[0].center, Vec4::ZERO);
        g.rule("styleProp('Disc',0,-3,{lift:1})", 0).unwrap();
        let (raised, contact) = probe(&g.view(), true);
        assert_eq!(contact, Vec4::ZERO);
        assert_eq!(raised[0].power, lamps[0].power);
        assert!((raised[0].center.y - lamps[0].center.y - 1.).abs() < 0.002);
    }

    #[test]
    fn glass_and_kit_bulbs_do_not_activate_a_design_pass() {
        let g = scene(
            "craft('Lens',0,-3,[oval('glass',[0,.4,0],[.8,.8,.8])],true);
                    create('lantern',-5,8)",
        );
        let (lamps, contacts) = probe(&g.view(), true);
        assert_eq!(lamps[0].center, Vec4::ZERO);
        assert_eq!(contacts, Vec4::ZERO);
    }

    #[test]
    fn all_six_faces_agree_with_the_fragment_depth() {
        let lamp = Light {
            center: vec3(-3., 1.6, 1.7).extend(5.),
            power: Vec4::splat(0.12),
        };
        let axes = [Vec3::X, Vec3::Y, Vec3::Z];
        for face in 0_usize..6 {
            let k = face / 2;
            let direction = axes[k] * if face.is_multiple_of(2) { 1. } else { -1. };
            let v = direction * 2. + axes[(k + 1) % 3] * 1.5 - axes[(k + 2) % 3] * 0.5;
            let pos = projection(lamp, face).project_point3(lamp.center.truncate() + v);
            let near = 0.76 * lamp.power.w;
            assert!(
                pos.abs_diff_eq(
                    vec3(0.675, -0.225, (1. - near / 2.) * 5. / (5. - near)),
                    1e-5
                ),
                "{face} {pos:?}"
            );
        }
    }

    fn beam(angle: f32, range: f32) -> crate::equipment::Beam {
        crate::equipment::Beam {
            color: 0xffd0a0,
            angle,
            range,
            power: 2.,
        }
    }

    #[test]
    fn a_standing_beam_registers_its_target_and_edge_at_any_tilt() {
        let from = vec3(1., 3., -2.);
        for angle in [1_f32, 12., 24.] {
            // Through both poles, and level.
            let v = std::f32::consts::FRAC_PI_2;
            for tilt in [
                -v - 0.0001,
                -v,
                -v + 0.0001,
                -1.2,
                0.,
                0.7,
                v - 0.0001,
                v,
                v + 0.0001,
            ] {
                let aim = vec3(tilt.cos() * 0.6, tilt.sin(), tilt.cos() * 0.8);
                let s = Spot::standing(from, from + aim * 4., beam(angle, 9.), Bend::default())
                    .unwrap();
                let hit = s.vp.project_point3(from + aim * 4.);
                assert!(hit.truncate().length() < 1e-3 && (0.0..1.).contains(&hit.z));
                let side = aim.any_orthonormal_vector();
                let edge = from + aim * 4. + side * (LENS + 4. * s.axis.w);
                let edge = s.vp.project_point3(edge).truncate().length();
                assert!((edge - 1. / 1.84).abs() < 2e-3, "{angle} {tilt} {edge}");
                // The housing is never in front of its own light.
                assert!(s.vp.project_point3(from + aim * 0.05).z < 0.);
                assert!(s.vp.project_point3(from + aim * 0.12).z > 0.);
            }
        }
        assert!(Spot::standing(from, from, beam(9., 9.), Bend::default()).is_none());
    }

    #[test]
    fn shadow_texels_do_not_spin_as_the_aim_crosses_a_pole() {
        let across = |x: f32, y: f32| {
            let s = Spot::standing(Vec3::ZERO, vec3(x, y, 0.), beam(12., 9.), Bend::default());
            s.unwrap().vp.row(0).truncate().normalize()
        };
        for y in [-4., 4.] {
            assert!(across(-0.02, y).dot(across(0.02, y)) > 0.999);
        }
    }

    #[test]
    fn unseen_beams_are_dropped_and_the_rest_stay_packed() {
        let g = Game::new(1737324).unwrap();
        let mut v = g.view();
        v.shafts = [
            Some((vec3(-9., 4., 0.), vec3(-9., 0., 0.), beam(9., 6.))),
            Some((vec3(3., 4., 0.), vec3(3., 0., 0.), beam(9., 6.))),
        ];
        let all = standing(&v, |_| true);
        assert!(all.iter().all(Spot::lit));
        let near = standing(&v, |b| b.center.x > 0.);
        assert!(near[0].lit() && !near[1].lit());
        assert_eq!(near[0].origin.x, 3.);
        assert!(near[0].reaches(vec3(3.4, 1., 0.)) && !near[0].reaches(vec3(6., 1., 0.)));
        assert!(!near[1].reaches(Vec3::ZERO));
        v.shafts = [None; 2];
        assert!(!standing(&v, |_| true).iter().any(Spot::lit));
    }

    #[test]
    fn scaled_shadow_atlas_preserves_exact_subregion_ratios() {
        for (tier, w, h, valley) in [
            (3, 6144, 5120, 4096),
            (2, 3072, 2560, 2048),
            (1, 1536, 1280, 1024),
            (0, 768, 640, 512),
        ] {
            let a = Atlas::new(tier);
            assert_eq!((a.width(), a.height(), a.valley()), (w, h, valley));
            assert_ne!(a.width(), a.height());
            assert_eq!(a.key_width(), a.width());
            assert_eq!(a.key_height() + a.strip(), a.height());
            assert_eq!(a.key_height() * 10, a.height() * 9);
            // Lamps and spots always fill the strip without overlapping.
            for spots in 0..=SPOTS {
                let (first, wide) = a.lamp(0, spots);
                let (second, narrow) = a.lamp(1, spots);
                assert_eq!(first, 0);
                assert!(wide * 6 <= second && wide.max(narrow) <= a.strip());
                assert!(second + narrow * 6 + spots as u32 * a.strip() <= a.contact_x());
            }
            assert_eq!(a.contact_x() + a.contact_w(), a.width());
        }
    }
}
