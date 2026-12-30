use super::*;
use crate::environment::{Environment, survey};

pub(super) struct Ground<'a> {
    view: &'a Vista,
    site: Site,
    time: f32,
}
impl Ground<'_> {
    pub(super) fn height(&self, p: Vec2) -> f32 {
        if (p - self.site.center).abs().cmple(self.site.half).all() {
            return 0.;
        }
        if let Some(g) = self.view.ground(p, self.time, true) {
            return g.floor;
        }
        self.view
            .terrain(p)
            .map_or(-self.site.drop, |(y, w)| y.max(w.unwrap_or(y)))
    }
}

impl Run {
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
        old: Option<&Run>,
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
        if let Some(r) = old {
            if spec.delay == r.spec.delay {
                age = r.age;
            }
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
                    arrived = same && r.arrived && spec.speed.signum() == r.spec.speed.signum();
                }
            }
        }
        let distance = if spec.travel == Travel::Loop {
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
        let mut r = Self {
            spec: spec.clone(),
            scale,
            lift,
            revision: hotel.revision,
            model,
            path,
            distance: distance as f64,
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
    fn advance(&mut self, dt: f32, floor: &Ground<'_>) {
        let s = &self.spec;
        let old = self.age;
        self.age += dt as f64;
        let delta = (self.age.max(0.) - old.max(0.)) * s.speed as f64 * self.direction;
        // A shuttle stop or a lap is an edge. The queue latches it in
        // run_queue. A later order must wait for the next stop.
        if s.travel != Travel::Once {
            self.arrived = false;
        }
        if delta != 0. {
            let end = self.path.length() as f64;
            let start = (self.spacing * (s.count - 1) as f32) as f64;
            let d = self.distance + delta;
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
        p.y += self.lift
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
    fn pose(&mut self, floor: &Ground<'_>) {
        let t = self.age.max(0.) as f32;
        let mut k = 0;
        self.trucks.clear();
        for i in 0..self.spec.count {
            let d = self.distance as f32 - i as f32 * self.spacing;
            let mut root = self.root(d, floor, t);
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
                        .map_or(root, |j| root * self.spec.joints[j].matrix(t)),
                );
            }
        }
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
        validate(&world.motion).map_err(anyhow::Error::msg)?;
        if world.motion.is_empty() {
            return Ok(Self::default());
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
            let run = match old {
                Some(r)
                    if r.model.supports(detail)
                        && r.spec == *spec
                        && (!in_aisle(spec) || !refit)
                        && same_view =>
                {
                    r.clone()
                }
                _ => Run::build(
                    spec,
                    hotel,
                    &Ground {
                        view: &view,
                        site,
                        time,
                    },
                    old,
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
            view: Some(view),
            site: Some(site),
        })
    }
    pub fn advance(&mut self, time: f32) {
        let (Some(view), Some(site)) = (&self.view, self.site) else {
            return;
        };
        let floor = Ground { view, site, time };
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
                if let Some((j, phase)) = r.flex(mesh) {
                    out.mover_with(
                        mesh.id,
                        mesh.model.clone(),
                        frames,
                        [phase, j.pivot[1], j.flex, -3.],
                    );
                } else {
                    out.mover(mesh.id, mesh.model.clone(), frames);
                }
            }
        }
    }
    pub(super) fn find(&self, name: &str) -> Option<&Run> {
        self.runs
            .iter()
            .find(|r| r.spec.name.eq_ignore_ascii_case(name))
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
            serde_json::json!({"name":s.name,"kind":kind,"route":path,"position":r.focus().to_array(),"joints":s.joints.len(),"count":s.count,"speed":s.speed,"travel":s.travel,"distance":r.distance,"length":r.path.length(),"arrived":r.arrived,"scale":r.scale,"lift":r.lift})
        }).collect())
    }
    pub fn observations(&self, changes: &mut crate::perception::Changes, old: &[Spec]) {
        for run in &self.runs {
            let s = &run.spec;
            if old.contains(s) {
                continue;
            }
            let adding = !old.iter().any(|r| r.name == s.name);
            let verb = if matches!(&s.body,Body::Wire(w) if w.spinning()) {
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
        let env = &next.environment;
        let prev = &self.mood.environment;
        let refit = stage.is_some()
            && env
                .motion
                .iter()
                .any(|s| matches!(s.route, Route::Guide(Guide::Aisle)));
        if !refit
            && env.motion == prev.motion
            && (env.motion.is_empty() || env.landscape == prev.landscape)
        {
            return Ok(None);
        }
        Fleet::build(stage.unwrap_or(&self.hotel), env, self.time(), &self.fleet).map(Some)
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
