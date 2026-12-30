//! An anamorphic picture is complete when its edges actually line up.
//! Addresses refer to joint, rod and sample on that rod, so edits and joint
//! animation affect the observed result without running script in the frame.
use super::{Fleet, Game, Joint, Mat4, Mesh, Quat, Run, Spec, Vec3};
use crate::dynamics::facets::{FacePoint, Facets};
use crate::{data::xz, game::Mode, navigation::Solid, stage::Camera};
use anyhow::{Context, Result, ensure};
use dream_scenery::design::Shape;
use serde::Deserialize;
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

type Pin = [u8; 3];
#[derive(Debug, Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Alignment {
    pub name: String,
    eye: [f32; 3],
    pub(crate) target: [f32; 3],
    joins: Vec<Vec<Pin>>,
}

fn anchor(spec: &Spec, [j, r, k]: Pin) -> Option<Vec3> {
    let joint = spec.joints.get(j as usize)?;
    let side = joint.parts.get(r as usize)?;
    // Rigid single rods only. The GPU bends flexible trails after skinning.
    if joint.flex != 0. || side.repeat != 1 || side.angles != [0.; 3] || side.orbit != 0. {
        return None;
    }
    let Shape::Tube { path, .. } = &side.form else {
        return None;
    };
    Some(Vec3::from(*path.get(k as usize)?) + Vec3::from(side.at) + joint.rest_offset())
}

impl crate::game::Person {
    pub(crate) fn sight_point(&self, height: f32) -> Vec3 {
        xz(self.pos, self.floor + height - 0.44 * self.seated)
    }
}

impl Game {
    /// Motion and the normal outdoor walk share coordinates. A detached
    /// floor has its own chart, even where its local coordinates coincide.
    pub(crate) fn alignment_camera(&self) -> Option<Camera> {
        (self.mode == Mode::Play
            && self.r.outcome == 0
            && self.excursion.as_ref().is_none_or(|e| !e.detached()))
        .then(|| self.viewpoint())
    }
}

impl Alignment {
    pub fn validate(&self, motion: &[Spec]) -> Result<()> {
        let spec = motion
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(&self.name))
            .context("Build the named motion before arming an alignment.")?;
        ensure!(spec.count == 1, "Align a single copy of a design.");
        ensure!(
            self.eye
                .iter()
                .chain(&self.target)
                .all(|v| v.is_finite() && v.abs() <= 256.)
                && Vec3::from(self.eye).distance(Vec3::from(self.target)) >= 0.2,
            "Use two different viewing and target positions in metres."
        );
        ensure!(
            !self.joins.is_empty() && self.joins.iter().map(Vec::len).sum::<usize>() <= 64,
            "Supply at least one seam and at most 64 reference points."
        );
        for seam in &self.joins {
            ensure!(
                seam.len() >= 2 && seam.iter().any(|p| p[0] != seam[0][0]),
                "Each seam needs rod points on at least two different joints."
            );
            for &pin in seam {
                ensure!(
                    anchor(spec, pin).is_some(),
                    "Missing rigid rod at [joint, part, point] {pin:?}. Indices start at zero."
                );
            }
        }
        Ok(())
    }
    // Pass Game::alignment_camera for both the room and the outdoor walk.
    // Guide movement in the player's own axes even when the mark is below frame.
    // Never infer success from this cue. Only the live seams can do that.
    pub(crate) fn near(&self, camera: Camera, holding: bool) -> Option<(f32, &'static str)> {
        let eye = xz(camera.p, camera.eye);
        let dx = Vec3::from(self.eye) - eye;
        let distance = dx.length();
        if distance > 0.56 {
            return None;
        }
        let local = Quat::from_rotation_y(-camera.yaw);
        let hint = if holding {
            "Hold the join"
        } else if dx.y.abs() > 0.075 {
            "Match the height of the viewpoint"
        } else if distance > 0.068 {
            let step = local * dx;
            if step.x.abs() > step.z.abs() {
                if step.x > 0. {
                    "A step right"
                } else {
                    "A step left"
                }
            } else if step.z > 0. {
                "A step back"
            } else {
                "A step forward"
            }
        } else {
            let ray = (local * (Vec3::from(self.target) - eye)).normalize_or_zero();
            let yaw = ray.x.atan2(-ray.z);
            let tilt = ray.y.clamp(-1., 1.).asin() - camera.pitch;
            if yaw.abs().max(tilt.abs()) < 0.082 {
                "Keep the edges in sight"
            } else if yaw.abs() > tilt.abs() {
                if yaw > 0. { "Turn right" } else { "Turn left" }
            } else if tilt > 0. {
                "Look up"
            } else {
                "Look down"
            }
        };
        Some((distance, hint))
    }

    pub fn observed(&self, game: &Game) -> bool {
        let Some(c) = game.alignment_camera() else {
            return false;
        };
        let eye = xz(c.p, c.eye);
        let delta = eye - Vec3::from(self.eye);
        let look = Quat::from_rotation_y(c.yaw) * Quat::from_rotation_x(c.pitch) * Vec3::NEG_Z;
        if delta.length() > 0.26
            || delta.y.abs() > 0.065
            || look.dot((Vec3::from(self.target) - eye).normalize_or_zero())
                < 7_f32.to_radians().cos()
        {
            return false;
        }
        let Some(run) = game.fleet.find(&self.name) else {
            return false;
        };
        if run.spec.count != 1 || run.age < 0. {
            return false;
        }
        let mut sums = [Vec3::ZERO; 16];
        let mut counts = [0_u8; 16];
        let mut parallax = false;
        for seam in &self.joins {
            let mut first = None;
            for &pin in seam {
                let i = pin[0] as usize;
                let Some(local) = anchor(&run.spec, pin) else {
                    return false;
                };
                let Some((_, frame)) = run.frames().find(|(m, _)| m.joint == Some(i)) else {
                    return false;
                };
                let p = frame.to.transform_point3(local);
                if !c.frames(p) || !self.visible(game, eye, p) {
                    return false;
                }
                let dir = (p - eye).normalize_or_zero();
                if let Some((q, ray)) = first {
                    if dir.distance(ray) > 0.021 {
                        return false;
                    }
                    parallax |= p.distance(q) > 0.10;
                } else {
                    first = Some((p, dir))
                }
                sums[i] += p;
                counts[i] += 1;
            }
        }
        // A flat picture has no parallax. Keep the interior of each moving
        // facet visible too, even when a screen misses all of its pins.
        parallax
            && sums
                .into_iter()
                .zip(counts)
                .all(|(sum, n)| n == 0 || self.visible(game, eye, sum / n as f32))
    }

    fn visible(&self, game: &Game, eye: Vec3, p: Vec3) -> bool {
        game.nav.line(eye, p)
            && game.world.clear_ray(eye, p)
            && game.excursion.as_ref().is_none_or(|e| {
                let range = eye.distance(p);
                let ray = (p - eye) / range;
                e.surface.surface_hit(eye, ray, range).is_none()
                    && e.surface
                        .foundation_hit(eye, ray)
                        .is_none_or(|d| d >= range)
                    && e.surface.target(eye, ray, game.time(), range).is_none()
            })
            && game.fleet.clear_ray(eye, p, Some(&self.name))
            && !game.people.iter().enumerate().any(|(i, a)| {
                let h = 1.73 - 0.44 * a.seated;
                game.set.present[i]
                    && Solid::new(xz(a.pos, a.floor + h * 0.5), Vec3::new(0.37, h, 0.37))
                        .crosses(eye, p)
            })
    }
}

// Match render/hotel.wgsl::flexVertex before applying the rigid pose.
pub(crate) fn flex_vertex(v: Vec3, pivot: f32, flex: f32, phase: f32) -> Vec3 {
    let h = (v.y - pivot).abs();
    let span = 0.08 + 1.5 * flex;
    let gain = flex * h * h / (h * h + span * span);
    let x = phase + (0.64 * v.z - 1.21 * h) / span;
    let z = phase + 1.24 - (0.51 * v.x + 0.91 * h) / span;
    v + Vec3::new(0.8 * x.sin(), 0., 0.6 * z.sin()) * gain
}

/// A mesh ID follows the model across route and speed edits. Rebuilding
/// the mesh disarms it. The frame identifies the copy and joint. Keep
/// barycentric weights so a bending triangle carries the mark with it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FleetAnchor {
    mesh: u64,
    frame: usize,
    point: FacePoint,
}

impl Run {
    // Train wheelsets have independent poses. Number the two frame arrays
    // separately so adding a coach cannot move an existing axle's address.
    fn surfaces(&self, gear: bool) -> impl Iterator<Item = (usize, (&Mesh, Mat4))> {
        let body = self.frames().map(|(m, f)| (m, f.to)).enumerate();
        let trucks = self
            .model
            .gear
            .iter()
            .filter(move |_| gear)
            .flat_map(|g| g.frames(&self.trucks))
            .enumerate();
        body.chain(trucks)
    }
}

// Shared by every copy and tick, including repeated shots on the same
// train. Cache only small local bounds, never a model or an animated pose.
fn facets(mesh: &Mesh) -> Rc<Facets> {
    thread_local! {
        static CACHE: RefCell<BTreeMap<u64,Rc<Facets>>> = const { RefCell::new(BTreeMap::new()) };
    }
    CACHE.with_borrow_mut(|map| {
        if let Some(bounds) = map.get(&mesh.id) {
            return bounds.clone();
        }
        if map.len() >= 32 {
            map.pop_first();
        }
        let bounds = Rc::new(Facets::new(&mesh.model));
        map.insert(mesh.id, bounds.clone());
        bounds
    })
}

fn bend(flex: Option<(&Joint, f32)>) -> impl Fn(Vec3) -> Vec3 + Copy {
    move |v| flex.map_or(v, |(j, phase)| flex_vertex(v, j.pivot[1], j.flex, phase))
}

#[derive(Clone, Copy)]
enum Query<'a> {
    Sight(Option<&'a str>),
    Surface,
    Acoustic {
        mount: Option<usize>,
        min_top_y: f32,
    },
}

impl Fleet {
    /// Ignore only the design whose own seams are being aligned. Collision
    /// settings do not determine which surfaces a camera can see through.
    pub(crate) fn clear_ray(&self, eye: Vec3, p: Vec3, except: Option<&str>) -> bool {
        self.cast(eye, p - eye, 1., Query::Sight(except)).is_none()
    }

    /// Acoustic ray through solid physical moving barriers (including glass),
    /// ignoring non-solid ornaments, low barriers below `min_top_y` or
    /// `Solid::FLOOR_COVER`, and runs mounted on the emitting prop.
    pub(crate) fn clear_acoustic_ray(
        &self,
        eye: Vec3,
        p: Vec3,
        mount: Option<usize>,
        min_top_y: f32,
    ) -> bool {
        self.cast(eye, p - eye, 1., Query::Acoustic { mount, min_top_y })
            .is_none()
    }

    /// Nearest surface in metres. Transparent panes still have a physical
    /// surface even though a sightline passes through them.
    pub(crate) fn surface_hit(
        &self,
        eye: Vec3,
        unit: Vec3,
        limit: f32,
    ) -> Option<(f32, Vec3, FleetAnchor)> {
        if !eye.is_finite() || !limit.is_finite() || limit <= 0. {
            return None;
        }
        self.cast(eye, unit.try_normalize()?, limit, Query::Surface)
    }

    /// Current bounds are a broad phase only. A control still needs an
    /// unobstructed triangle hit on the moving mesh or its parent.
    pub(crate) fn mounted_bounds(&self, slot: usize) -> impl Iterator<Item = Solid> + '_ {
        self.runs
            .iter()
            .filter(move |run| run.spec.mount == Some(slot))
            .flat_map(|run| run.surfaces(true))
            .map(|(_, (mesh, pose))| {
                crate::hotel::Hotel::placed_box(pose, mesh.center, mesh.half * 2.)
            })
    }

    pub(crate) fn parent_slot(&self, hit: &FleetAnchor) -> Option<usize> {
        self.runs.iter().find_map(|r| {
            let slot = r.spec.mount?;
            r.surfaces(true)
                .any(|(i, (m, _))| i == hit.frame && m.id == hit.mesh)
                .then_some(slot)
        })
    }

    /// A guided object accepts only a direct contact, projected onto the
    /// path at the struck copy. Probe the live face, never the current aim.
    pub(crate) fn nudge(&mut self, at: Vec3, normal: Vec3, impulse: Vec3) -> bool {
        let Some((d, _, hit)) = self.surface_hit(at + normal * 0.01, -normal, 0.012) else {
            return false;
        };
        if (d - 0.01).abs() > 0.001 {
            return false;
        }
        let Some(run) = self
            .runs
            .iter_mut()
            .find(|r| r.model.meshes.iter().any(|m| m.id == hit.mesh))
        else {
            return false;
        };
        if run.spec.rails || run.model.gear.is_some() || run.age < 0. || run.path.length() < 0.1 {
            return false;
        }
        let copy = hit.frame / run.model.meshes.len();
        let forward = run
            .path
            .sample(run.distance as f32 - run.spacing * copy as f32)
            .forward;
        let load = (run.model.extent.max_element() * run.scale).max(1.) * run.spec.count as f32;
        let speed = impulse.dot(forward) * 2.2 / load;
        if speed.abs() < 0.04
            || run.spec.travel != super::Travel::Loop
                && (speed < 0. && run.distance as f32 <= run.spacing * (run.spec.count - 1) as f32
                    || speed > 0. && run.distance as f32 >= run.path.length())
        {
            return false;
        }
        run.kick = (run.kick + speed as f64).clamp(-4., 4.);
        true
    }

    /// Sample the same side of the current triangle, even after it turns away.
    pub(crate) fn surface_at(&self, hit: &FleetAnchor) -> Option<(Vec3, Vec3)> {
        let (r, m, f) = self.runs.iter().find_map(|r| {
            let (_, (m, f)) = r
                .surfaces(true)
                .find(|(i, (m, _))| *i == hit.frame && m.id == hit.mesh)?;
            Some((r, m, f))
        })?;
        let (p, n) = hit.point.sample(&m.model, bend(r.flex(m)))?;
        Some((
            f.transform_point3(p),
            f.transform_vector3(n).try_normalize()?,
        ))
    }

    fn cast(
        &self,
        eye: Vec3,
        ray: Vec3,
        mut limit: f32,
        query: Query<'_>,
    ) -> Option<(f32, Vec3, FleetAnchor)> {
        let p = eye + ray * limit;
        let (lo, hi) = (eye.min(p), eye.max(p));
        let sight = matches!(query, Query::Sight(_));
        let any_hit = matches!(query, Query::Sight(_) | Query::Acoustic { .. });
        let mut best = None;
        for r in &self.runs {
            match query {
                Query::Sight(name) if name.is_some_and(|n| r.spec.name.eq_ignore_ascii_case(n)) => {
                    continue;
                }
                Query::Acoustic { mount, .. }
                    if !r.spec.solid || mount.is_some_and(|slot| r.spec.mount == Some(slot)) =>
                {
                    continue;
                }
                _ => {}
            }
            // A delayed run is already drawn at its initial pose.
            for (frame, (m, f)) in r.surfaces(matches!(query, Query::Surface)) {
                if matches!(query, Query::Acoustic { .. }) && !m.solid {
                    continue;
                }
                let flex = r.flex(m);
                let pad = flex.map_or(0., |(j, _)| j.flex);
                // Motion and joint scales are uniform. Reject remote meshes
                // against the segment's bounds before inverting each pose.
                let center = f.transform_point3(m.center);
                if let Query::Acoustic { min_top_y, .. } = query {
                    let half_y = f.x_axis.y.abs() * m.half.x
                        + f.y_axis.y.abs() * m.half.y
                        + f.z_axis.y.abs() * m.half.z;
                    if center.y + half_y <= min_top_y || 2. * half_y <= Solid::FLOOR_COVER {
                        continue;
                    }
                }
                let radius_sq = (m.radius + pad).powi(2) * f.x_axis.length_squared();
                if center.distance_squared(center.clamp(lo, hi)) > radius_sq {
                    continue;
                }
                let inv = f.inverse();
                let start = inv.transform_vector3(eye - f.w_axis.truncate());
                let dir = inv.transform_vector3(ray);
                let bounds = Solid::new(m.center, (m.half + Vec3::splat(pad + 1e-5)) * 2.);
                if !bounds.crosses(start, start + dir * limit) {
                    continue;
                }
                if let Some((distance, normal, point)) =
                    facets(m).cast(&m.model, [start, dir], limit, pad, sight, bend(flex))
                {
                    let hit = FleetAnchor {
                        mesh: m.id,
                        frame,
                        point,
                    };
                    best = Some((distance, f.transform_vector3(normal).normalize(), hit));
                    if any_hit {
                        return best;
                    }
                    limit = distance;
                }
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn puzzle(outside: bool) -> Game {
        let mut game = Game::new(613998).unwrap();
        game.start();
        let setup = if outside {
            "landscape({relief:0,river:0,town:0,forest:0,rocks:0,water:-10});roam(0,-50);"
        } else {
            ""
        };
        let (y, z) = if outside { (-10.67, -53.) } else { (0., 4.5) };
        game.rule(
            &format!(
                r#"{setup}
            animate("Test",[joint(rod("gold",[[0,1.63,0],[.3,1.63,0]],.04)),
                            joint(rod("gold",[[0,1.63,1],[.2,1.63,1]],.04))],
                    [0,{y},{z}],{{ground:false,face:false,solid:false}});
            onAlign("Test",[0,{y}+1.63,{z}+3],[0,{y}+1.63,{z}],
                    [[[0,0,0],[1,0,0]]],"w.gravity*=.5");
        "#
            ),
            0,
        )
        .unwrap();
        game
    }

    fn ticks(g: &mut Game, n: usize) {
        for _ in 0..n {
            g.tick();
        }
    }

    #[test]
    fn outdoor_alignment_uses_the_roaming_eye_and_resets_when_looking_away() {
        let mut g = puzzle(true);
        ticks(&mut g, 10);
        assert!(g.queue.sight_hint(g.camera).is_none());
        assert!(
            g.queue
                .sight_hint(g.alignment_camera().unwrap())
                .unwrap()
                .contains("Hold the join")
        );
        g.excursion.as_mut().unwrap().camera.yaw = 0.5;
        ticks(&mut g, 1);
        g.excursion.as_mut().unwrap().camera.yaw = 0.;
        ticks(&mut g, 14);
        assert!(!g.queue.is_empty());
        g.tick();
        assert!(g.queue.is_empty());
        assert_eq!(g.mood.gravity, 0.5);
    }

    #[test]
    fn a_detached_walk_cannot_solve_the_puzzle_at_the_return_point() {
        let mut g = puzzle(false);
        g.rule("stairs()", 0).unwrap();
        assert!(g.excursion.as_ref().unwrap().detached());
        assert!(g.alignment_camera().is_none());
        ticks(&mut g, 20);
        assert!(!g.queue.is_empty());
        assert!(g.return_inside());
        ticks(&mut g, 15);
        assert_eq!(g.mood.gravity, 0.5);
    }

    #[test]
    fn exterior_scenery_interrupts_the_hold() {
        let mut g = puzzle(true);
        g.rule(
            "landmark('Screen',0,-51,1,[box('stone',[0,1.6,0],[3,3.2,.1])])",
            0,
        )
        .unwrap();
        ticks(&mut g, 20);
        assert!(!g.queue.is_empty());
        g.rule("eraseLandmark('Screen')", 0).unwrap();
        ticks(&mut g, 15);
        assert_eq!(g.mood.gravity, 0.5);
    }

    #[test]
    fn visible_wall_interrupts_the_hold_even_without_collision() {
        let mut g = puzzle(false);
        ticks(&mut g, 10);
        g.rule(
            r#"animate("Wall",box("stone",[0,1.63,0],[3.5,3.2,.12]),[0,6.5],
                   {solid:false,ground:false,face:false})"#,
            0,
        )
        .unwrap();
        ticks(&mut g, 18);
        assert!(!g.queue.is_empty());
        assert_eq!(g.mood.gravity, 1.);
        g.rule("eraseMotion('Wall')", 0).unwrap();
        ticks(&mut g, 14);
        assert!(!g.queue.is_empty());
        g.tick();
        assert_eq!(g.mood.gravity, 0.5);
    }

    #[test]
    fn afterlight_needs_visible_seams_even_when_facet_centers_are_clear() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        g.rule(include_str!("../studies/afterlight.js"), 2).unwrap();
        g.camera.p = glam::vec2(1.34, 4.38);
        g.camera.pitch = 0.;
        // The upper seam looks through another rod of the same jewel.
        let eye = xz(g.camera.p, g.camera.eye);
        let upper = Vec3::new(1.34, 2.66, 0.38);
        assert!(!g.fleet.clear_ray(eye, upper, None));
        assert!(g.fleet.clear_ray(eye, upper, Some("afterlight")));
        ticks(&mut g, 10);
        g.rule(
            r#"animate("Afterlight screen",[1.8875,1.7325,1.3475,1.600].map(
                y=>box("stone",[0,y,0],[1,.04,.02])),[1.34,3.38],
                {solid:false,ground:false,face:false})"#,
            0,
        )
        .unwrap();
        ticks(&mut g, 18);
        assert!(
            !g.queue.is_empty(),
            "Slats cover the pins but miss the centers"
        );
        g.rule("reshapeMotion('Afterlight screen', parts => [parts[2]])", 0)
            .unwrap();
        ticks(&mut g, 15);
        assert!(!g.queue.is_empty(), "One hidden seam still breaks the join");
        g.rule("eraseMotion('Afterlight screen')", 0).unwrap();
        ticks(&mut g, 14);
        assert!(!g.queue.is_empty());
        g.tick();
        assert!(g.queue.is_empty() && g.mood.news.contains("gold"));
    }

    #[test]
    fn a_solid_hoop_blocks_at_the_rim_but_not_through_its_glazed_center() {
        let mut g = puzzle(false);
        g.rule(
            r#"animate("Frame",[hoop("stone",[0,1.63,0],.65,.065,[90,0,0]),
                       box("glass",[0,1.63,0],[1.4,1.4,.05])],
                       [.65,6.5],{solid:true,ground:false,face:false,delay:1})"#,
            0,
        )
        .unwrap();
        ticks(&mut g, 20);
        assert!(!g.queue.is_empty(), "A delayed hoop is already on screen");
        g.rule("retime('Frame',{route:[0,6.5]})", 0).unwrap();
        ticks(&mut g, 15);
        assert_eq!(g.mood.gravity, 0.5);
    }
}

#[cfg(test)]
#[path = "surface_pick.rs"]
mod surface_pick;
