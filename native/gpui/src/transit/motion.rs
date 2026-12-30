use super::*;
use crate::environment::{Environment, survey};

pub(super) struct Ground<'a> {
    view: &'a Vista,
    site: Site,
    time: f32,
    dynamic: std::cell::Cell<bool>,
}
impl<'a> Ground<'a> {
    fn new(view: &'a Vista, site: Site, time: f32) -> Self {
        Self {
            view,
            site,
            time,
            dynamic: std::cell::Cell::new(false),
        }
    }
    pub(super) fn height(&self, p: Vec2) -> f32 {
        if (p - self.site.center).abs().cmple(self.site.half).all() {
            return 0.;
        }
        self.dynamic.set(true);
        if let Some(g) = self.view.ground(p, self.time, true) {
            return g.floor;
        }
        self.view
            .terrain(p)
            .map_or(-self.site.drop, |(y, w)| y.max(w.unwrap_or(y)))
    }
}

fn lift_at(target: f32, slide: Option<Lift>) -> f32 {
    let Some(slide) = slide else {
        return target;
    };
    let t = (slide.elapsed / slide.seconds).clamp(0., 1.);
    slide.from + (target - slide.from) * t * t * (3. - 2. * t)
}

#[derive(Clone, Copy)]
pub(super) struct PoseCache {
    distance: f64,
    rolled: f64,
    lift: f32,
    t: f32,
    ground_time: f32,
    ground_dynamic: bool,
    settled: bool,
}

/// Sources for a rebuild. An undo snapshot can override either a running
/// object or a parked one without resetting unrelated motion.
struct PreviousPose<'a> {
    old: Option<&'a Run>,
    parked: Option<&'a ParkedPose>,
    restore: Option<&'a ActuatorPose>,
}

impl Run {
    fn actuator_pose(&self) -> ActuatorPose {
        ActuatorPose {
            name: self.spec.name.clone(),
            pinned: self.spec.pinned,
            lift: self.lift,
            slide: self.slide,
            distance: self.distance,
            kick: self.kick,
            rolled: self.rolled,
            arrived: self.arrived,
        }
    }

    fn model(
        spec: &Spec,
        hotel: &Hotel,
        old: Option<&Run>,
        detail: Detail,
    ) -> Result<Rc<Assembly>> {
        let extent_same = old.filter(|r| {
            r.model.supports(detail)
                && r.spec.body == spec.body
                && r.spec.seed == spec.seed
                && r.spec.joints == spec.joints
                && r.spec.solid == spec.solid
        });
        if let Some(r) = extent_same {
            Ok(r.model.clone())
        } else {
            Assembly::build(spec, hotel.seed, detail).map(Rc::new)
        }
    }

    fn build(
        spec: &Spec,
        hotel: &Hotel,
        floor: &Ground<'_>,
        PreviousPose {
            old,
            parked,
            restore,
        }: PreviousPose<'_>,
        detail: Detail,
        aisle: Option<(Rc<Assembly>, super::aisle::Aisle)>,
    ) -> Result<Self> {
        let (model, fit) = match aisle {
            Some((model, fit)) => (model, Some(fit)),
            None => (Self::model(spec, hotel, old, detail)?, None),
        };
        let (mut scale, mut lift) = (spec.scale, spec.lift);
        let mut size = model.extent * 2. * scale;
        let points = match &spec.route {
            Route::Guide(Guide::Street) => {
                crate::avenues::street(floor.view, size.x, size.z, floor.time)
                    .map_err(anyhow::Error::msg)?
            }
            Route::Guide(Guide::Bridge) => {
                crate::avenues::bridge(floor.view, size.x, size.z, floor.time)
                    .map_err(anyhow::Error::msg)?
            }
            Route::Guide(Guide::Aisle) => {
                let (lo, hi) = model.swept_bounds(spec);
                let fit = fit.expect("all aisle guides planned together");
                let rail = if spec.rails {
                    crate::guideway::BED * scale
                } else {
                    0.
                };
                scale *= fit.scale;
                lift = fit.lift - rail * fit.scale;
                size = lo.abs().max(hi.abs()) * (2. * scale);
                fit.points()
            }
            Route::Points(points) => points.clone(),
        };
        // Shuttle reverses the entire consist without turning each carriage
        // through 180 degrees at the end of the guide.
        let mode = if spec.travel == Travel::Loop {
            Travel::Loop
        } else {
            Travel::Once
        };
        let path = Path::new(&points, mode, spec.smooth).map_err(anyhow::Error::msg)?;
        let spacing = spec.spacing.unwrap_or(size.z + 0.2 * scale);
        let tail = spacing * (spec.count - 1) as f32;
        let min = if spec.travel == Travel::Loop {
            0.
        } else {
            tail
        };
        let max = path.length();
        ensure!(
            max - min >= 0.005
                && (spec.travel != Travel::Loop
                    || spec.count == 1
                    || max >= tail + spacing - 0.001),
            "A {}m path is too short for {} copies of {}. Reduce count, spacing or scale.",
            max.round(),
            spec.count,
            spec.name
        );
        let mut distance = spec
            .start
            .unwrap_or(if spec.speed < 0. { max } else { min });
        let mut age = -(spec.delay as f64);
        let mut direction = 1.;
        let mut arrived = false;
        let mut kick = 0.;
        let mut rolled = 0.;
        if let Some(r) = old {
            if spec.delay == r.spec.delay {
                age = r.age;
            }
            rolled = r.rolled;
            if spec.start == r.spec.start {
                let same =
                    spec.route == r.spec.route && (path.length() - r.path.length()).abs() < 1e-4;
                distance = if same {
                    r.distance as f32
                } else {
                    path.nearest(r.path.sample(r.distance as f32).p)
                };
                if spec.travel == r.spec.travel {
                    direction = r.direction;
                    if same && spec.delay == r.spec.delay && Rc::ptr_eq(&r.model, &model) {
                        kick = r.kick;
                    }
                    arrived = same
                        && r.arrived
                        && spec.speed.signum() == r.spec.speed.signum()
                        && (!spec.pinned || lift == r.lift);
                }
            }
        } else if let Some(p) = parked {
            if spec.delay == p.delay {
                age = p.age;
            }
            rolled = p.rolled;
            arrived = p.arrived && (!spec.pinned || lift == p.lift);
        }
        if let Some(pose) = restore {
            if !spec.pinned && !pose.pinned && spec.travel == Travel::Once {
                distance = pose.distance as f32;
                kick = pose.kick;
                rolled = pose.rolled;
                arrived = pose.arrived;
            } else if spec.pinned && pose.pinned {
                arrived = pose.arrived && lift == pose.lift;
            }
        }
        let distance = if spec.pinned {
            0.
        } else if spec.travel == Travel::Loop {
            path.head(distance).rem_euclid(max)
        } else {
            path.head(distance).max(min)
        };
        let mut track = Batch::default();
        if matches!(spec.route, Route::Guide(Guide::Street)) {
            let rails = if spec.rails && spec.ground && lift == 0. {
                scale
            } else {
                0.
            };
            track
                .streets
                .push(crate::thoroughfare::Street::new(&path, size, rails));
        }
        if spec.rails {
            // The route ends at the pivot of the end car. On a straight
            // street the rails continue past both axles at each stop.
            let extended;
            let rails = if matches!(spec.route, Route::Guide(Guide::Street)) {
                let margin = size.z * 0.5;
                extended = Path::new(
                    &[
                        path.sample(-margin).p.to_array(),
                        path.sample(path.length() + margin).p.to_array(),
                    ],
                    Travel::Once,
                    false,
                )
                .map_err(anyhow::Error::msg)?;
                &extended
            } else {
                &path
            };
            crate::guideway::draw(
                rails,
                scale,
                |p| lift + if spec.ground { floor.height(p) } else { 0. },
                &mut track,
            );
        }
        let slide = if !spec.pinned {
            None
        } else if let Some(pose) = restore.filter(|p| p.pinned) {
            if lift == pose.lift {
                pose.slide
            } else {
                (spec.seconds > 0.).then(|| Lift {
                    from: lift_at(pose.lift, pose.slide),
                    elapsed: 0.,
                    seconds: spec.seconds,
                })
            }
        } else if let Some(r) = old.filter(|r| r.spec.pinned) {
            if lift == r.lift {
                r.slide
            } else {
                (spec.seconds > 0.).then(|| Lift {
                    from: r.actual_lift(),
                    elapsed: 0.,
                    seconds: spec.seconds,
                })
            }
        } else if let Some(p) = parked {
            if lift == p.lift {
                p.slide
            } else {
                (spec.seconds > 0.).then(|| Lift {
                    from: lift_at(p.lift, p.slide),
                    elapsed: 0.,
                    seconds: spec.seconds,
                })
            }
        } else {
            None
        };
        let mut r = Self {
            spec: spec.clone(),
            floor: model.floor_patches(spec, hotel),
            seating: None,
            pose_cache: None,
            scale,
            lift,
            // Reversals start at the actual pose. Rebuilding an unrelated
            // object must neither restart the slide nor snap it to its end.
            slide,
            revision: hotel.revision,
            model,
            path,
            distance: distance as f64,
            kick,
            rolled,
            spacing,
            direction,
            age,
            arrived,
            frames: vec![],
            trucks: vec![],
            track: Rc::new(track),
        };
        r.pose(floor);
        Ok(r)
    }
    pub(super) fn actual_lift(&self) -> f32 {
        lift_at(self.lift, self.slide)
    }
    fn advance(&mut self, dt: f32, floor: &Ground<'_>) {
        let s = &self.spec;
        let old = self.age;
        self.age += dt as f64 * s.rate as f64;
        let elapsed = self.age.max(0.) - old.max(0.);
        if s.pinned {
            self.arrived = false;
        }
        if let Some(slide) = &mut self.slide {
            slide.elapsed += elapsed as f32;
            if slide.elapsed >= slide.seconds {
                self.slide = None;
                self.arrived = true;
            }
        }
        let cruise = s.speed as f64 * self.direction;
        let mut delta = elapsed * cruise;
        if self.kick != 0. {
            // Integrate drag on the same clock as the guide. Moving the
            // root here keeps contact, joints and arrival cues in sync.
            let next = self.kick * (-3.6 * elapsed).exp();
            delta += (self.kick - next) / 3.6;
            self.kick = if next.abs() < 0.001 { 0. } else { next };
        }
        // A shuttle stop or a lap is an edge. The queue latches it in
        // run_queue. A later order must wait for the next stop.
        if !s.pinned && s.travel != Travel::Once {
            self.arrived = false;
        }
        if delta != 0. {
            let end = self.path.length() as f64;
            let start = (self.spacing * (s.count - 1) as f32) as f64;
            let before = self.distance;
            let d = before + delta;
            match s.travel {
                Travel::Loop => {
                    // At the wrap itself a negative departure starts a new
                    // lap at the high end, rather than immediately arriving.
                    let d = if delta < 0. && self.distance == 0. {
                        d + end
                    } else {
                        d
                    };
                    self.arrived = (delta > 0. && d >= end) || (delta < 0. && d <= 0.);
                    self.distance = d.rem_euclid(end);
                }
                // A pull can return a delivery to its departure stop.
                // Absorb the kick there without completing or reversing it.
                _ if delta * cruise < 0. && (d <= start || d >= end) => {
                    self.distance = d.clamp(start, end);
                    self.arrived = false;
                    self.kick = 0.;
                }
                Travel::Once => {
                    self.arrived = (delta > 0. && d >= end) || (delta < 0. && d <= start);
                    self.distance = d.clamp(start, end);
                }
                Travel::Shuttle => {
                    let length = end - start;
                    let offset = (d - start).rem_euclid(length * 2.);
                    self.distance = start + offset.min(length * 2. - offset);
                    if offset > length
                        || (offset == length && delta > 0.)
                        || (offset == 0. && delta < 0.)
                    {
                        self.direction = -self.direction;
                    }
                    self.arrived = d <= start || d >= end;
                }
            }
            // Only a loop consumes the entire step across a wrap. Elsewhere
            // measure the net travel after clamping or reflecting at a stop.
            let moved = if s.travel == Travel::Loop {
                delta
            } else {
                self.distance - before
            };
            self.rolled += moved / f64::from(self.scale);
        }
        if self.arrived && s.travel != Travel::Loop {
            self.kick = 0.;
        }
        self.pose(floor);
    }
    fn root(&self, d: f32, floor: &Ground<'_>, t: f32) -> Mat4 {
        let s = &self.spec;
        let here = self.path.sample(d);
        let mut p = here.p;
        let mut forward = here.forward;
        // A rail-supported car fits the actual wheels below. Retain the
        // guide's bed height and any authored lift in the unseated pose.
        if s.ground && !self.seated_on_rails() {
            let half = (self.model.extent.z * self.scale * 0.70).clamp(0.25, 6.3);
            let a = self.path.sample(d - half).p;
            let b = self.path.sample(d + half).p;
            let (ya, yb) = (floor.height(a.xz()), floor.height(b.xz()));
            // Use bogie contact heights on grades, with a centre support
            // to prevent the hull sinking into the crest of a bridge.
            p.y += if matches!(s.route, Route::Guide(Guide::Street | Guide::Bridge)) || s.rails {
                floor.height(p.xz()).max((ya + yb) * 0.5)
            } else {
                floor.height(p.xz())
            };
            forward = (b - a + Vec3::Y * (yb - ya))
                .try_normalize()
                .unwrap_or(forward);
        }
        p.y += self.actual_lift()
            + s.bob * (t * s.frequency * std::f32::consts::TAU).sin()
            + if s.rails && !self.track.streets.first().is_some_and(|s| s.embedded()) {
                crate::guideway::BED * self.scale
            } else {
                0.
            };
        let align = if s.face {
            let yaw = forward.x.atan2(forward.z);
            Quat::from_rotation_y(yaw) * Quat::from_rotation_x(-forward.y.clamp(-1., 1.).asin())
        } else {
            Quat::IDENTITY
        };
        let spin = Quat::from_rotation_y((s.yaw + s.spin * t).to_radians());
        Mat4::from_scale_rotation_translation(Vec3::splat(self.scale), align * spin, p)
    }
    fn has_time_pose(&self) -> bool {
        let s = &self.spec;
        s.spin != 0.
            || s.bob != 0.
            || s.joints
                .iter()
                .any(|j| j.spin != 0. || j.swing != 0. || j.slide != [0.; 3] || j.pulse != 0.)
    }
    fn pose(&mut self, floor: &Ground<'_>) {
        let t = self.age.max(0.) as f32;
        let lift = self.actual_lift();
        let key_t = if self.has_time_pose() { t } else { 0. };
        if let Some(cache) = &mut self.pose_cache
            && !self.frames.is_empty()
            && cache.distance == self.distance
            && cache.rolled == self.rolled
            && cache.lift == lift
            && cache.t == key_t
            && (!cache.ground_dynamic || cache.ground_time == floor.time)
        {
            if !cache.settled {
                for frame in &mut self.frames {
                    frame.from = frame.to;
                }
                cache.settled = true;
            }
            return;
        }
        floor.dynamic.set(false);
        let initial = self.frames.is_empty();
        let mut k = 0;
        self.trucks.clear();
        for i in 0..self.spec.count {
            let d = self.distance as f32 - i as f32 * self.spacing;
            let mut root = self.root(d, floor, t);
            if self.floor.is_some() {
                root.w_axis.y += self.floor_offset(root, t);
            }
            if self.model.gear.is_some() {
                let suspension = self.running_gear(d, &mut root, floor);
                self.trucks.extend(suspension);
            }
            // A light projection has one root per copy and no colliders.
            let mut next = |to| {
                if let Some(p) = self.frames.get_mut(k) {
                    *p = Frame { from: p.to, to };
                } else {
                    self.frames.push(Frame { from: to, to });
                }
                k += 1;
            };
            if matches!(self.spec.body, Body::Wire(_)) {
                next(root);
            }
            for mesh in &self.model.meshes {
                next(
                    mesh.joint
                        .map_or(root, |j| root * self.spec.joints[j].matrix(t, self.rolled)),
                );
            }
        }
        let ground_dynamic = floor.dynamic.get();
        self.pose_cache = Some(PoseCache {
            distance: self.distance,
            rolled: self.rolled,
            lift,
            t: key_t,
            ground_time: if ground_dynamic { floor.time } else { 0. },
            ground_dynamic,
            settled: initial || self.frames.iter().all(|f| f.from == f.to),
        });
    }
    // Draws and surface sampling must agree on phase during a delayed start.
    pub(super) fn flex(&self, m: &Mesh) -> Option<(&Joint, f32)> {
        let j = &self.spec.joints[m.joint?];
        if j.flex == 0. {
            return None;
        }
        let phase =
            std::f32::consts::TAU * j.frequency * self.age.max(0.) as f32 + j.phase.to_radians();
        Some((j, phase))
    }
    pub(super) fn frames(&self) -> impl Iterator<Item = (&Mesh, Frame)> {
        self.model
            .meshes
            .iter()
            .cycle()
            .zip(self.frames.iter().copied())
    }

    pub(super) fn focus(&self) -> Vec3 {
        if let Body::Wire(w) = &self.spec.body {
            return self.frames[0].to.transform_point3(w.center());
        }
        let (mesh, frame) = self.frames().next().expect("validated nonempty assembly");
        frame.to.transform_point3(mesh.center)
    }
}

impl Fleet {
    pub fn build(hotel: &Hotel, world: &Environment, time: f32, previous: &Self) -> Result<Self> {
        Self::build_with(hotel, world, time, previous, &[], &[], &[], &[])
    }

    #[allow(clippy::too_many_arguments)]
    fn build_with(
        hotel: &Hotel,
        world: &Environment,
        time: f32,
        previous: &Self,
        old_props: &[crate::data::Prop],
        next_props: &[crate::data::Prop],
        next_removed: &[crate::data::Prop],
        overrides: &[ActuatorPose],
    ) -> Result<Self> {
        validate(&world.motion).map_err(anyhow::Error::msg)?;
        let mut parked: Vec<ParkedPose> = previous
            .parked
            .iter()
            .filter(|p| {
                next_removed
                    .iter()
                    .any(|r| std::sync::Arc::ptr_eq(&r.instance, &p.parent))
            })
            .cloned()
            .collect();
        for r in &previous.runs {
            if world
                .motion
                .iter()
                .any(|s| s.name.eq_ignore_ascii_case(&r.spec.name))
            {
                continue;
            }
            if let Some(slot) = r.spec.mount
                && let Some(prop) = old_props.get(slot)
                && next_removed
                    .iter()
                    .any(|p| std::sync::Arc::ptr_eq(&p.instance, &prop.instance))
            {
                parked.retain(|p| {
                    !(std::sync::Arc::ptr_eq(&p.parent, &prop.instance)
                        && p.name.eq_ignore_ascii_case(&r.spec.name))
                });
                parked.push(ParkedPose {
                    parent: prop.instance.clone(),
                    name: r.spec.name.clone(),
                    delay: r.spec.delay,
                    lift: r.lift,
                    slide: r.slide,
                    rolled: r.rolled,
                    arrived: r.arrived,
                    age: r.age,
                });
            }
        }
        if world.motion.is_empty() {
            return Ok(Self {
                parked,
                ..Self::default()
            });
        }
        let site = hotel.footprint_site();
        let view = survey(hotel.seed, site, &world.landscape).map_err(anyhow::Error::msg)?;
        // An unchanged flyer can need a new lane when a neighbour joins,
        // leaves or changes shape. Reuse the models and the playback clocks.
        let detail = train::detail(&world.motion);
        let same_view = previous.view.as_ref().is_some_and(|v| Rc::ptr_eq(v, &view));
        let in_aisle = |s: &Spec| matches!(s.route, Route::Guide(Guide::Aisle));
        let guides = || world.motion.iter().filter(|s| in_aisle(s));
        let previous_guides = previous.runs.iter().filter(|r| in_aisle(&r.spec));
        let refit = !same_view
            || previous_guides
                .clone()
                .any(|r| r.revision != hotel.revision || !r.model.supports(detail))
            || !guides().eq(previous_guides.map(|r| &r.spec));
        let mut models = Vec::new();
        if refit {
            for spec in guides() {
                models.push((
                    spec,
                    Run::model(spec, hotel, previous.find(&spec.name), detail)?,
                ));
            }
        }
        let layout = super::aisle::plan(hotel, &models).map_err(anyhow::Error::msg)?;
        let mut aisles = models.into_iter().map(|(_, m)| m).zip(layout);
        let mut runs = vec![];
        let mut total_triangles = 0;
        let mut total_boxes = 0;
        for spec in &world.motion {
            let old = previous.find(&spec.name);
            let parked_old = if old.is_none() {
                spec.mount
                    .and_then(|slot| next_props.get(slot))
                    .and_then(|prop| previous.find_parked(&prop.instance, &spec.name))
            } else {
                None
            };
            let restore = overrides
                .iter()
                .find(|p| p.name.eq_ignore_ascii_case(&spec.name));
            let run = match old {
                Some(r)
                    if restore.is_none()
                        && r.model.supports(detail)
                        && r.spec == *spec
                        && (!in_aisle(spec) || !refit)
                        && (r.floor.is_none() || r.revision == hotel.revision)
                        && same_view =>
                {
                    r.clone()
                }
                _ => Run::build(
                    spec,
                    hotel,
                    &Ground::new(&view, site, time),
                    PreviousPose {
                        old,
                        parked: parked_old,
                        restore,
                    },
                    detail,
                    if in_aisle(spec) { aisles.next() } else { None },
                )?,
            };
            total_triangles += run.model.tris * spec.count as usize;
            total_boxes += run.model.boxes * spec.count as usize;
            ensure!(
                total_triangles <= 950_000,
                "Moving geometry is over 950k triangles. Remove copies or simplify."
            );
            ensure!(
                total_boxes <= 4096,
                "Moving collision is over 4096 shapes. Use fewer solid parts."
            );
            runs.push(run);
        }
        Ok(Self {
            runs,
            parked,
            view: Some(view),
            site: Some(site),
        })
    }
    pub fn advance(&mut self, time: f32) {
        let (Some(view), Some(site)) = (&self.view, self.site) else {
            return;
        };
        let floor = Ground::new(view, site, time);
        for r in &mut self.runs {
            r.advance(crate::game::DT, &floor);
        }
    }
    pub fn draw(&self, out: &mut Batch) {
        for r in &self.runs {
            if let Some(&street) = r.track.streets.first() {
                out.streets.push(street);
                for (mesh, frame) in r.frames().step_by(r.model.meshes.len().max(1)) {
                    out.traffic.push(crate::thoroughfare::Traffic::new(
                        frame.to,
                        mesh.center,
                        mesh.half,
                        &mesh.model,
                    ));
                }
            }
            for (&key, items) in &r.track.opaque {
                out.opaque.entry(key).or_default().extend_from_slice(items);
            }
            if let Body::Wire(wire) = &r.spec.body {
                wire.draw(r, out);
                continue;
            }
            if let Some(gear) = &r.model.gear {
                gear.draw(&r.trucks, out);
            }
            for (i, mesh) in r.model.meshes.iter().enumerate() {
                let frames = r
                    .frames
                    .iter()
                    .skip(i)
                    .step_by(r.model.meshes.len())
                    .map(|f| f.to);
                let shape = if let Some((j, phase)) = r.flex(mesh) {
                    out.mover_with(
                        mesh.id,
                        mesh.model.clone(),
                        frames,
                        [phase, j.pivot[1], j.flex, -3.],
                    )
                } else {
                    out.mover(mesh.id, mesh.model.clone(), frames)
                };
                if mesh.joint.is_some() || matches!(r.spec.body, Body::Built(_)) {
                    out.mark_design(shape);
                }
            }
        }
    }
    pub(super) fn find(&self, name: &str) -> Option<&Run> {
        self.runs
            .iter()
            .find(|r| r.spec.name.eq_ignore_ascii_case(name))
    }
    fn find_parked(&self, parent: &std::sync::Arc<()>, name: &str) -> Option<&ParkedPose> {
        self.parked.iter().find(|p| {
            std::sync::Arc::ptr_eq(&p.parent, parent) && p.name.eq_ignore_ascii_case(name)
        })
    }
    // Capture only bounded one-shot actuator poses that saturate at an end
    // (one-way path gates started from rest or reversed, and pinned lifts
    // changing target or resuming a paused slide). Leave continuous shuttles,
    // loops and live-clock speed tweaks on their live trajectory across undo.
    pub(crate) fn capture_actuators(&self, old: &[Spec], next: &[Spec]) -> Vec<ActuatorPose> {
        let mut poses = Vec::new();
        for a in old {
            let Some(r) = self.find(&a.name) else {
                continue;
            };
            let b = next.iter().find(|s| s.name.eq_ignore_ascii_case(&a.name));
            let capture = match b {
                Some(b)
                    if !a.pinned
                        && !b.pinned
                        && a.travel == Travel::Once
                        && b.travel == Travel::Once =>
                {
                    let (va, vb) = (a.speed * a.rate, b.speed * b.rate);
                    vb != 0. && (va == 0. || va.signum() != vb.signum())
                }
                Some(b) if a.pinned && b.pinned => {
                    a.lift != b.lift || (a.rate == 0. && b.rate > 0. && r.slide.is_some())
                }
                // eraseMotion and clearProps can discard a mounted drive
                // without parking it on the parent's removal stack.
                None if a.pinned && r.slide.is_some() => true,
                _ => false,
            };
            if capture {
                poses.push(r.actuator_pose());
            }
        }
        poses
    }
    pub(crate) fn capture_matching(&self, poses: &[ActuatorPose]) -> Vec<ActuatorPose> {
        poses
            .iter()
            .map(|p| {
                self.find(&p.name)
                    .map_or_else(|| p.clone(), Run::actuator_pose)
            })
            .collect()
    }
    #[cfg(test)]
    pub(crate) fn has_articulated_design(&self) -> bool {
        self.runs.iter().any(|r| {
            matches!(r.spec.body, Body::Built(_))
                && !r.spec.joints.is_empty()
                && r.model.tris > 200
                && r.spec.speed != 0.
        })
    }
    pub fn summary(&self) -> serde_json::Value {
        serde_json::Value::Array(self.runs.iter().map(|r| {
            let s=&r.spec;
            let kind=match &s.body{Body::Kit(k)=>k.as_str(),Body::Built(_)=>"custom",Body::Wire(_)=>"projection"};
            let path=match &s.route{Route::Guide(Guide::Street)=>"street",Route::Guide(Guide::Bridge)=>"bridge",Route::Guide(Guide::Aisle)=>"aisle",Route::Points(_)=>"points"};
            serde_json::json!({"name":s.name,"kind":kind,"route":path,"position":r.focus().to_array(),"joints":s.joints.len(),"count":s.count,"speed":s.speed,"rate":s.rate,"mount":s.mount,"travel":s.travel,"distance":r.distance,"length":r.path.length(),"arrived":r.arrived,"scale":r.scale,"lift":r.lift})
        }).collect())
    }
    pub fn observations(&self, changes: &mut crate::perception::Changes, old: &[Spec]) {
        for run in &self.runs {
            let s = &run.spec;
            if old.contains(s) {
                continue;
            }
            let prev = old.iter().find(|r| r.name == s.name);
            let adding = prev.is_none();
            let verb = if s.rate == 0. {
                "pauses"
            } else if prev.is_some_and(|p| p.rate == 0.) {
                "resumes"
            } else if prev.is_some_and(|p| p.lift < s.lift) {
                "rises"
            } else if prev.is_some_and(|p| p.lift > s.lift) {
                "descends"
            } else if matches!(&s.body,Body::Wire(w) if w.spinning()) {
                "turns through four dimensions"
            } else if s.speed == 0. && s.spin != 0. {
                "turns in place"
            } else if s.speed == 0. && (!s.joints.is_empty() || s.bob != 0.) {
                "comes to life"
            } else if s.speed == 0. {
                "holds still"
            } else if !adding {
                "changes course"
            } else {
                "is moving"
            };
            let p = run.focus();
            let radius = run.model.extent.max_element() * run.scale;
            let mut line = format!("{} {verb}.", s.name);
            if (s.scale - run.scale).abs() > 0.0001 || (s.lift - run.lift).abs() > 0.01 {
                line.push_str(&format!(
                    " Fitted to the aisle at {:.0}% size, {:.1} m lift.",
                    run.scale / s.scale * 100.,
                    run.lift
                ));
            }
            changes.at(p.xz(), radius.clamp(0.4, 6.), line);
            changes.impact(if !adding {
                Impact::Ordinary
            } else if radius > 6.
                || !s.ground
                || run.lift > 1.
                || s.speed.abs() > 20.
                || s.count >= 4
                || matches!(s.body,Body::Kit(ref k) if k=="train"|| k=="tank")
            {
                Impact::Impossible
            } else {
                Impact::Odd
            });
        }
        for r in old.iter().filter(|r| self.find(&r.name).is_none()) {
            changes.private(format!("{} is gone.", r.name));
        }
    }
}

impl Game {
    pub(crate) fn prepare_fleet(
        &self,
        next: &crate::data::Mood,
        stage: Option<&Hotel>,
    ) -> Result<Option<Fleet>> {
        self.prepare_fleet_with(next, stage, &[])
    }

    pub(crate) fn prepare_fleet_with(
        &self,
        next: &crate::data::Mood,
        stage: Option<&Hotel>,
        overrides: &[ActuatorPose],
    ) -> Result<Option<Fleet>> {
        let env = &next.environment;
        let prev = &self.mood.environment;
        let refit = stage.is_some()
            && env
                .motion
                .iter()
                .any(|s| s.fit == Some(true) || matches!(s.route, Route::Guide(Guide::Aisle)));
        if !refit
            && overrides.is_empty()
            && env.motion == prev.motion
            && (env.motion.is_empty() || env.landscape == prev.landscape)
        {
            let stale_parked = self.fleet.parked.iter().any(|p| {
                !next
                    .removed
                    .iter()
                    .any(|r| std::sync::Arc::ptr_eq(&r.instance, &p.parent))
            });
            if stale_parked {
                let mut pruned = self.fleet.clone();
                pruned.parked.retain(|p| {
                    next.removed
                        .iter()
                        .any(|r| std::sync::Arc::ptr_eq(&r.instance, &p.parent))
                });
                return Ok(Some(pruned));
            }
            return Ok(None);
        }
        Fleet::build_with(
            stage.unwrap_or(&self.hotel),
            env,
            self.time(),
            &self.fleet,
            &self.mood.props,
            &next.props,
            &next.removed,
            overrides,
        )
        .map(Some)
    }
}

#[cfg(test)]
#[test]
fn independent_aisle_shuttles_keep_room_to_pass() {
    let bell = include_str!("../studies/medusa.js");
    let shell = include_str!("../studies/nautilus.js");
    for [first, second] in [[bell, shell], [shell, bell]] {
        let mut g = Game::new(613998).unwrap();
        g.start();
        g.rule(first, 0).unwrap();
        for _ in 0..30 {
            g.tick();
        }
        let solo = g.fleet.runs[0].clone();
        g.rule(second, 0).unwrap();
        assert_eq!(g.fleet.runs[0].age, solo.age);
        let span = |r: &Run| {
            let mut lo = f32::INFINITY;
            let mut hi = -lo;
            for (mesh, frame) in r.frames() {
                let x = frame.to.transform_point3(mesh.center).x;
                let half = frame.to.row(0).truncate().abs().dot(mesh.half);
                lo = lo.min(x - half);
                hi = hi.max(x + half);
            }
            (lo, hi)
        };
        for i in 0..2400 {
            let (l, r) = span(&g.fleet.runs[0]);
            let (a, b) = span(&g.fleet.runs[1]);
            assert!(r + 0.15 < a || b + 0.15 < l, "overlap at tick {i}");
            g.fleet.advance(i as f32 * crate::game::DT);
        }
        g.rule("eraseMotion(w.environment.motion[1].name)", 0)
            .unwrap();
        let remaining = &g.fleet.runs[0];
        assert_eq!(remaining.path.sample(0.).p, solo.path.sample(0.).p);
        assert_eq!(remaining.scale, solo.scale);
    }
}
