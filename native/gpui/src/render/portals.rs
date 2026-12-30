//! Project the same opening into both cameras. The two most prominent
//! doors get full-resolution views. One further view continues the strongest
//! sight line, through its own scissor. Every pass uses the same pose palette.
use super::*;
use crate::portal::{Link, Pair};
use glam::{DVec2, DVec4, Vec2, Vec3Swizzles};

pub(super) const STAGE: usize = 3;
const NEAR: [usize; 2] = [4, 5];
pub(super) const DEEP: usize = 6;
pub(super) const VIEWS: usize = DEEP + 1;

#[derive(Clone, Copy)]
struct Bounds {
    lo: Vec2,
    hi: Vec2,
}
impl Bounds {
    const SCREEN: Self = Self {
        lo: Vec2::NEG_ONE,
        hi: Vec2::ONE,
    };

    fn aperture(self, f: &Frame, corners: [Vec3; 4]) -> Option<(Self, f32)> {
        self.project(f, corners)
            .filter(|&(_, pixels)| pixels >= 0.5)
    }

    // Clip before dividing by w, including oblique approaches where the
    // eye is between the two jambs. Retain the last few cm to the threshold.
    fn project(self, f: &Frame, corners: [Vec3; 4]) -> Option<(Self, f32)> {
        // Use doubles for this small CPU polygon. At a millimetre from a
        // tilted opening, cancellation in world coordinates can cost pixels.
        let [x, y, z, w] =
            f.vp.as_dmat4()
                .transpose()
                .to_cols_array_2d()
                .map(DVec4::from_array);
        let mut points = corners.map(|p| p.extend(1.).as_dvec4()).to_vec();
        let mut next = Vec::with_capacity(12);
        for plane in [
            f.clip.as_dvec4() - DVec4::W * 0.002,
            // The GPU clips at w = 0. Keep a positive divisor well below
            // the 4 µm crossing tolerance, including for diagonal rays.
            w - DVec4::W * 1e-7,
            w - z,
            x - w * self.lo.x as f64,
            w * self.hi.x as f64 - x,
            y - w * self.lo.y as f64,
            w * self.hi.y as f64 - y,
        ] {
            let mut a = *points.last()?;
            let mut da = a.dot(plane);
            next.clear();
            for &b in &points {
                let db = b.dot(plane);
                if (da >= 0.) != (db >= 0.) {
                    next.push(a.lerp(b, da / (da - db)));
                }
                if db >= 0. {
                    next.push(b);
                }
                (a, da) = (b, db);
            }
            std::mem::swap(&mut points, &mut next);
        }
        let project = |p: DVec4| (DVec2::new(x.dot(p), y.dot(p)) / w.dot(p)).as_vec2();
        let mut prev = project(*points.last()?);
        let mut bounds = Self { lo: prev, hi: prev };
        let mut area = 0.;
        for p in points {
            let q = project(p);
            bounds.lo = bounds.lo.min(q);
            bounds.hi = bounds.hi.max(q);
            area += prev.perp_dot(q);
            prev = q;
        }
        let pixels = area.abs() * 0.125 * f.screen[0] * f.screen[1];
        Some((bounds, pixels))
    }
    fn scissor(self, f: &Frame) -> [u32; 4] {
        let size = Vec2::new(f.screen[0], f.screen[1]);
        let pixel = |p| (Vec2::new(0.5, -0.5) * p + Vec2::splat(0.5)) * size;
        let a = pixel(self.lo);
        let b = pixel(self.hi);
        let lo = (a.min(b).floor() - 2.)
            .clamp(Vec2::ZERO, size - 1.)
            .as_uvec2();
        let hi = (a.max(b).ceil() + 2.)
            .clamp(lo.as_vec2() + 1., size)
            .as_uvec2();
        [lo.x, lo.y, hi.x - lo.x, hi.y - lo.y]
    }
}

// A reflection receiver can cover a sample even if its projected area
// is less than half a pixel. Keep the outer two pixels on all four sides.
pub(super) fn receiver(f: &Frame, corners: [Vec3; 4]) -> Option<(Vec2, Vec2)> {
    let edge = Vec2::ONE + 4. / Vec2::new(f.screen[0], f.screen[1]);
    let (b, _) = Bounds {
        lo: -edge,
        hi: edge,
    }
    .project(f, corners)?;
    let clamp = |p: Vec2| p.clamp(Vec2::NEG_ONE, Vec2::ONE);
    Some((clamp(b.lo), clamp(b.hi)))
}

struct Pane {
    id: usize,
    area: f32,
    bounds: Bounds,
    view: Option<usize>,
}

#[derive(Default)]
struct Plan {
    panes: [Vec<Pane>; VIEWS - STAGE],
    cuts: [Option<[u32; 4]>; VIEWS - STAGE - 1],
}
impl Plan {
    fn select(&mut self, links: &[Link], views: &mut [Frame; VIEWS]) {
        self.cuts.fill(None);
        for panes in &mut self.panes {
            panes.clear();
        }
        if links.is_empty() {
            return;
        }
        self.scan(links, STAGE, &views[STAGE], Bounds::SCREEN, None);
        for (i, slot) in NEAR.into_iter().enumerate() {
            if i < self.panes[0].len() {
                self.resolve(links, views, STAGE, i, slot);
            }
        }
        let nested = NEAR
            .into_iter()
            .filter_map(|parent| {
                let area = self.panes[parent - STAGE].first()?.area;
                (area >= 512.).then_some((parent, area))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((parent, _)) = nested {
            self.resolve(links, views, parent, 0, DEEP);
        }
    }
    fn scan(
        &mut self,
        links: &[Link],
        slot: usize,
        view: &Frame,
        bounds: Bounds,
        skip: Option<usize>,
    ) {
        let panes = &mut self.panes[slot - STAGE];
        for (id, link) in links.iter().enumerate() {
            if Some(id) == skip {
                continue;
            }
            let corners = link.entry.corners();
            let Some((bounds, area)) = bounds.aperture(view, corners) else {
                continue;
            };
            // An entire second doorway can hide behind the nearer one. The
            // four corner rays suffice because both apertures are convex.
            let hidden = links.iter().enumerate().any(|(other, gate)| {
                id != other
                    && skip != Some(other)
                    && corners.iter().all(|&q| {
                        gate.hit(view.eye_time.truncate(), q, 0., 0.)
                            .is_some_and(|hit| {
                                hit.t < 1. && view.clip.dot(hit.at.extend(1.)) >= 0.002
                            })
                    })
            });
            if !hidden {
                panes.push(Pane {
                    id,
                    bounds,
                    area,
                    view: None,
                });
            }
        }
        // Prefer the optical axis for openings of comparable size.
        let score = |p: &Pane| p.area / (1. + 0.125 * (p.bounds.lo + p.bounds.hi).length_squared());
        panes.sort_by(|a, b| score(b).total_cmp(&score(a)));
    }
    fn resolve(
        &mut self,
        links: &[Link],
        views: &mut [Frame; VIEWS],
        parent: usize,
        index: usize,
        slot: usize,
    ) {
        let p = &mut self.panes[parent - STAGE][index];
        p.view = Some(slot);
        let (id, bounds) = (p.id, p.bounds);
        let link = links[id];
        let mut child = views[parent];
        // Doors are on the flat deck. The parent already includes the lens,
        // camera roll and inverse tangent frame of the current district fold.
        let eye = child.eye_time.truncate();
        child.clip = link.clip(eye.xz());
        child.vp *= link.map.inverse();
        child.inv = link.map * child.inv;
        child.eye_time = link.map.transform_point3(eye).extend(child.eye_time.w);
        child.scene[2] = 4.;
        self.cuts[slot - STAGE - 1] = Some(bounds.scissor(&child));
        views[slot] = child;
        // Pair::links places the reciprocal doorway immediately next to us.
        self.scan(links, slot, &child, bounds, Some(id ^ 1));
    }
}

struct Image {
    color: gpu::TextureView,
    glass: gpu::BindGroup,
}

#[derive(Default)]
pub(super) struct Portals {
    plan: Plan,
    images: [Option<Image>; VIEWS - STAGE - 1],
    idle: [u8; VIEWS - STAGE - 1],
    sampler: Option<gpu::Sampler>,
    vertices: Option<gpu::Buffer>,
}
impl Portals {
    pub(super) fn prepare(
        &mut self,
        d: &gpu::Device,
        q: &gpu::Queue,
        p: &Pipelines,
        pairs: &[Pair],
        views: &mut [Frame; VIEWS],
    ) {
        let links: Vec<_> = pairs.iter().flat_map(|pair| pair.links()).collect();
        self.plan.select(&links, views);
        if links.is_empty() {
            self.images.fill_with(|| None);
            self.idle = [0; VIEWS - STAGE - 1];
            return;
        }
        if self.plan.panes[0].is_empty() {
            for i in 0..self.images.len() {
                if self.images[i].is_some() {
                    self.idle[i] = self.idle[i].saturating_add(1);
                    if self.idle[i] >= 30 {
                        self.images[i] = None;
                        self.idle[i] = 0;
                    }
                }
            }
            return;
        }
        let vertices: Vec<[f32; 7]> = links
            .iter()
            .flat_map(|link| {
                let [a, b, c, d] = link.entry.corners();
                let span = b - a;
                // Only an isolated concentric pair recurs by pure translation.
                let offset = link.exit.p - link.entry.p;
                let aligned = links.len() == 2
                    && link.yaw.abs() < 0.0001
                    && offset.perp_dot(link.entry.normal()).abs() < 0.001;
                let interval = if aligned { offset.length() } else { 0. };
                [a, b, c, a, c, d]
                    .map(|v| [v.x, v.y, v.z, span.x, span.z, link.entry.height, interval])
            })
            .collect();
        let bytes = cast_slice(&vertices);
        if self
            .vertices
            .as_ref()
            .is_none_or(|v| v.size() < bytes.len() as u64)
        {
            self.vertices = Some(storage(
                d,
                "Doorway apertures",
                Use::VERTEX,
                bytes.len() as u64,
            ));
        }
        q.write_buffer(self.vertices.as_ref().unwrap(), 0, bytes);
        let sampler = self.sampler.get_or_insert_with(|| {
            d.create_sampler(&gpu::SamplerDescriptor {
                mag_filter: gpu::FilterMode::Linear,
                min_filter: gpu::FilterMode::Linear,
                ..Default::default()
            })
        });
        for (i, cut) in self.plan.cuts.iter().enumerate() {
            if cut.is_some() {
                self.idle[i] = 0;
                if self.images[i].is_none() {
                    let s = views[STAGE + i + 1].screen;
                    let color = target(
                        d,
                        s[0] as u32,
                        s[1] as u32,
                        pipeline::HDR,
                        Tex::TEXTURE_BINDING,
                    )
                    .create_view(&Default::default());
                    // The stage already uses all sixteen fragment textures.
                    // Switch the planar group only for the aperture triangles.
                    let glass = pipeline::group_from(
                        d,
                        &p.glass,
                        &[TV(&color), TV(&color), S(sampler), TV(&color)],
                        3,
                    );
                    self.images[i] = Some(Image { color, glass });
                }
            } else if self.images[i].is_some() {
                self.idle[i] = self.idle[i].saturating_add(1);
                if self.idle[i] >= 30 {
                    self.images[i] = None;
                    self.idle[i] = 0;
                }
            }
        }
    }
    pub(super) fn cut(&self, slot: usize) -> Option<[u32; 4]> {
        self.plan.cuts[slot - STAGE - 1]
    }
    // A scissor suppresses fragment work only. Avoid submitting a whole
    // skinned mesh and surface grains if even its padded bounds miss.
    pub(super) fn sees(&self, slot: usize, frame: &Frame, center: Vec3) -> bool {
        let p = center.extend(1.);
        let c = frame.vp * p;
        if frame.clip.dot(p) < -1.8 || c.w < -1.8 {
            return false;
        }
        let [x, y, w, h] = self.cut(slot).unwrap();
        let size = Vec2::new(frame.screen[0], frame.screen[1]);
        let lo = Vec2::new(x as f32, y as f32) / size * 2. - 1.;
        let hi = Vec2::new((x + w) as f32, (y + h) as f32) / size * 2. - 1.;
        let xy = Vec2::new(c.x, -c.y);
        xy.cmpge(lo * c.w - 2.7).all() && xy.cmple(hi * c.w + 2.7).all()
    }
    pub(super) fn color(&self, slot: usize) -> &gpu::TextureView {
        &self.images[slot - STAGE - 1].as_ref().unwrap().color
    }
    pub(super) fn draw(
        &self,
        pass: &mut gpu::RenderPass,
        slot: usize,
        p: &Pipelines,
        blank: &gpu::BindGroup,
    ) {
        let panes = &self.plan.panes[slot - STAGE];
        if panes.is_empty() {
            return;
        }
        pass.set_pipeline(&p.threshold);
        pass.set_vertex_buffer(0, self.vertices.as_ref().unwrap().slice(..));
        for pane in panes {
            let glass = pane.view.map_or(blank, |id| {
                &self.images[id - STAGE - 1].as_ref().unwrap().glass
            });
            pass.set_bind_group(1, glass, &[]);
            let start = pane.id as u32 * 6;
            pass.draw(start..start + 6, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cameras(z: f32) -> [Frame; VIEWS] {
        let camera = crate::stage::Camera {
            p: glam::vec2(0., z),
            pitch: 0.,
            ..Default::default()
        };
        let mut f = Frame::zeroed();
        f.vp = camera.matrix(960, 540);
        f.inv = f.vp.inverse();
        f.screen = [960., 540., 1., 0.];
        f.eye_time = xz(camera.p, camera.eye).extend(2.);
        f.clip = Vec4::W;
        [f; VIEWS]
    }
    fn pair(z: f32) -> Pair {
        Pair {
            a: [0., 2., 0.],
            b: [0., z, 180.],
            width: 2.,
            height: 2.8,
        }
    }

    #[test]
    fn aperture_survives_the_near_plane_and_hides_a_collinear_door() {
        let links = pair(-9.5).links();
        let mut plan = Plan::default();
        for z in [6., 2.01] {
            let mut views = cameras(z);
            plan.select(&links, &mut views);
            assert_eq!(plan.panes[0].len(), 1);
            assert_eq!(plan.panes[0][0].id, 0);
            assert!(plan.cuts[0].is_some());
            assert!(plan.cuts[1].is_none() && plan.cuts[2].is_none());
            if z < 2.05 {
                assert_eq!(plan.cuts[0], Some([0, 0, 960, 540]));
            }
        }
        plan.select(&links, &mut cameras(-10.));
        assert!(plan.cuts.iter().all(Option::is_none));
    }

    #[test]
    fn scissor_covers_the_aperture_until_the_crossing() {
        let links = pair(7.8).links();
        for yaw in [0., -std::f32::consts::FRAC_PI_4] {
            let camera = crate::stage::Camera {
                p: glam::vec2(0.4, 2.000007),
                pitch: 0.,
                yaw,
                ..Default::default()
            };
            let mut f = cameras(camera.p.y)[STAGE];
            f.vp = camera.matrix(960, 540);
            f.inv = f.vp.inverse();
            f.eye_time = xz(camera.p, camera.eye).extend(2.);
            let mut plan = Plan::default();
            plan.select(&links, &mut [f; VIEWS]);
            let [x, y, w, h] = plan.cuts[0].expect("opening just before crossing");
            assert_eq!([x, y, h], [0, 0, 540]);
            assert!(w >= 950);
        }
    }

    #[test]
    fn nested_pass_uses_the_composed_camera_and_never_samples_itself() {
        let links = pair(7.8).links();
        let mut views = cameras(6.);
        let mut plan = Plan::default();
        plan.select(&links, &mut views);
        assert_eq!(plan.panes[1][0].view, Some(DEEP));
        assert!(plan.panes[DEEP - STAGE].iter().all(|p| p.view.is_none()));
        assert_eq!(views[DEEP].screen[..2], views[STAGE].screen[..2]);
        for p in links[0].entry.corners() {
            let before = views[STAGE].vp * p.extend(1.);
            let after = views[DEEP].vp * links[0].map * links[0].map * p.extend(1.);
            assert!(before.abs_diff_eq(after, 1e-5));
        }
        plan.select(&[], &mut views);
        assert!(plan.cuts.iter().all(Option::is_none));
    }
}
