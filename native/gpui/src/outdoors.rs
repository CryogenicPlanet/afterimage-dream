//! Project the player's point of view into the generated world. The body
//! stays in the room with the guests, its stored return spot still subject
//! to collision and pursuit. No independent clock, seed or set of fixtures.
use crate::{
    data::{Edit, Mood, bearing, heading},
    environment::survey,
    game::{Body, DT, Footing, Game, Input, Stance, slide},
    stage::Camera,
};
use anyhow::{Result, ensure};
use dream_scenery::vista::{Ground, Site, Vista, WALK_LIMIT};
use glam::{Vec2, Vec3Swizzles, vec2};
use std::rc::Rc;

mod hinge;
mod wake;
pub(crate) use wake::SIDE as WAKE_SIDE;

/// Close enough to the player's pace to time a crossing.
const WALK_SPEED: f32 = 2.75;
const STEP_UP: f32 = 0.24;

#[derive(Clone, Copy)]
enum Floor {
    Land,
    Mezzanine(crate::mezzanine::Flight),
    Stair(crate::paradox::Staircase),
    Ribbon(crate::mobius::Mobius),
    Strata(crate::strata::Strata),
    Lift(crate::hyperhotel::Ride),
    Aqueduct(crate::waterloop::WaterLoop),
}

fn deck(floor: f32) -> Ground {
    Ground {
        floor,
        ceiling: floor + 6.,
        water: false,
        bridge: None,
    }
}

#[derive(Clone)]
pub struct Excursion {
    pub camera: Camera,
    pub feet: f32,
    stance: Stance,
    floor: Floor,
    party: crate::promenade::Promenade,
    pub climb: f32,
    pub(crate) surface: Rc<Vista>,
    over_water: bool,
    ground: Ground,
    velocity: Vec2,
    lift: f32,
    pub(crate) body: Body,
    // World-space x,z, simulation time and strength of the last six contacts.
    wake: wake::Wake,

    last_time: f32,
}

fn nearby(p: Vec2, max: f32) -> impl Iterator<Item = Vec2> {
    // Search in local rings. Exact placement wins over a scenic alternative.
    (0..=(max * 2.).ceil() as u32).flat_map(move |ring| {
        let n = (ring * 5).clamp(1, 44);
        (0..n).map(move |a| {
            p + heading(std::f32::consts::TAU * a as f32 / n as f32) * (0.5 * ring as f32)
        })
    })
}

impl Excursion {
    /// Match follow_exterior on a simultaneous landscape edit. Eye height
    /// includes stride and water motion, so use the actual support instead.
    pub(crate) fn motion_feet(&self, view: &Rc<Vista>, time: f32) -> Option<glam::Vec3> {
        if self.detached() {
            return None;
        }
        let mut trip = self.clone();
        if !Rc::ptr_eq(&trip.surface, view) && !trip.settle(time, Some(view.clone())) {
            return None;
        }
        Some(crate::data::xz(
            trip.camera.p,
            trip.ground.floor + trip.feet,
        ))
    }
    pub(crate) fn can_restore(&self, view: Rc<Vista>, time: f32) -> bool {
        let mut test = self.clone();
        test.settle(time, Some(view)) && test.camera.p.distance_squared(self.camera.p) < 1e-6
    }
    pub fn circuits(&self) -> i32 {
        let laps = match self.floor {
            Floor::Stair(s) => (self.climb + self.climb.signum() * 0.001) / s.lap_rise(),
            Floor::Ribbon(m) => -self.camera.p.y / m.lap(),
            Floor::Strata(s) => -self.camera.p.y / s.lap(),
            _ => 0.,
        };
        (laps + 0.00001 * laps.signum()).trunc() as i32
    }
    pub fn detached(&self) -> bool {
        !matches!(self.floor, Floor::Land)
    }
    pub fn on_stair(&self) -> bool {
        matches!(self.floor, Floor::Stair(_))
    }
    pub fn lift(&self) -> Option<crate::hyperhotel::Ride> {
        if let Floor::Lift(v) = self.floor {
            Some(v)
        } else {
            None
        }
    }
    pub fn press_lift(&mut self) -> Option<&'static str> {
        if let Floor::Lift(v) = &mut self.floor {
            v.press(self.camera, self.feet)
        } else {
            None
        }
    }
    pub fn lift_hint(&self) -> Option<String> {
        Some(self.lift()?.hint(self.camera))
    }
    pub fn lobby(&self) -> Option<u16> {
        self.lift()?.in_lobby(self.camera.p)
    }
    pub fn visitors(&self, s: crate::strata::Strata, time: f32) -> Vec<crate::stage::Visitor> {
        self.party.visitors(s, self.camera.p, self.camera.eye, time)
    }
    pub fn on_mezzanine(&self) -> bool {
        matches!(self.floor, Floor::Mezzanine(_))
    }
    pub fn on_strata(&self) -> bool {
        matches!(self.floor, Floor::Strata(_))
    }
    pub fn on_ribbon(&self) -> bool {
        matches!(self.floor, Floor::Ribbon(_))
    }
    pub fn by_waterwheel(&self) -> bool {
        matches!(self.floor,Floor::Aqueduct(w) if self.camera.p.distance(w.lever().xz())<1.85*w.scale && self.feet<0.55)
    }
    pub fn aqueduct(&self) -> bool {
        matches!(self.floor, Floor::Aqueduct(_))
    }
    fn stair_floor(s: crate::paradox::Staircase, p: Vec2) -> Ground {
        let floor = s.floor(p);
        Ground {
            floor,
            ceiling: floor + 23.,
            water: false,
            bridge: None,
        }
    }
    fn arrive(
        map: Rc<Vista>,
        time: f32,
        camera: Camera,
        ground: Ground,
        over_water: bool,
        floor: Floor,
    ) -> Self {
        let mut trip = Self {
            camera,
            feet: 0.,
            stance: Stance::default(),
            surface: map,
            over_water,
            ground,
            velocity: Vec2::ZERO,
            lift: 0.,
            body: Body::default(),
            wake: Default::default(),

            last_time: time,
            floor,
            party: Default::default(),
            climb: 0.,
        };
        if let Floor::Strata(s) = floor {
            trip.party.seat(s, None, camera.p);
        }
        trip.contact(1.);
        trip
    }
    pub fn jump(&mut self, fleet: &crate::transit::Fleet) {
        let footing = (self.feet == 0.
            || fleet.supported(self.camera.p, self.ground.floor + self.feet))
            && self.lift == 0.;
        self.body.jump(footing, &mut self.lift);
    }
    pub fn stop(&mut self) {
        self.velocity = Vec2::ZERO;
    }
    pub fn wet(&self) -> bool {
        self.ground.water && !self.over_water
    }

    #[cfg(test)]
    pub(crate) fn wakes(&self) -> [[f32; 4]; 6] {
        self.wake.hits
    }
    pub(crate) fn spray(&self, daylight: f32, points: &mut Vec<crate::stage::LightPoint>, dt: f32) {
        self.wake.spray(&self.surface, daylight, points, dt);
    }
    fn contact(&mut self, force: f32) {
        if !self.ground.water {
            return;
        }
        let p = self.camera.p;
        self.wake.impact(&self.surface, p, force);
    }
    pub(crate) fn disturbance(&self) -> Option<&[[f32; 4]]> {
        self.wake.get()
    }
    /// How this floor shows a camera kept in its own flat coordinates.
    pub(crate) fn world(&self, camera: Camera, bend: dream_scenery::vista::Bend) -> Camera {
        match self.floor {
            Floor::Mezzanine(flight) => flight.camera(camera),
            Floor::Lift(v) => v.world_camera(camera),
            Floor::Ribbon(m) => m.above(bend).world_camera(camera),
            Floor::Strata(s) => s.above(bend).world_camera(camera),
            _ => camera,
        }
    }
    // Roughly localise the water bed. Use the actual water mask, so raising
    // an island underneath someone also removes the sound of deep water.
    pub(crate) fn shore(&self) -> f32 {
        if self.detached() {
            return 0.;
        }
        let p = self.camera.p;
        let water = |q| {
            self.surface
                .terrain(q)
                .and_then(|(y, sea)| sea.filter(|level| *level > y + 0.015))
        };
        if let Some(y) = water(p) {
            return (1. - (self.camera.eye - y).max(0.) / 11.).max(0.);
        }
        for (r, gain) in [(1.8, 0.58), (4., 0.31), (7., 0.11)] {
            for i in 0..8 {
                if water(p + heading(i as f32 * std::f32::consts::FRAC_PI_4) * r)
                    .is_some_and(|y| (y - self.camera.eye).abs() < 8.)
                {
                    return gain;
                }
            }
        }
        0.
    }

    fn place(
        map: Rc<Vista>,
        site: Site,
        eye: Camera,
        time: f32,
        to: &str,
        at: Option<Vec2>,
        over_water: bool,
    ) -> Result<Self> {
        let direction = -heading(eye.yaw);
        let score = |p: Vec2| {
            let ray = p - eye.p;
            ray.length() - ray.dot(direction) * 0.33
        };
        let mut target = to.to_ascii_lowercase();
        let street = matches!(target.as_str(), "street" | "town" | "city");
        target = match target.as_str() {
            "street" | "town" | "city" => "building".into(),
            "woods" | "forest" => "tree".into(),
            "river" | "lake" | "sea" | "ocean" => "water".into(),
            _ => target,
        };
        // Keep the focus paired with each candidate. A second copy can be
        // on a different island from a blocked or out-of-range first copy.
        let mut aims = vec![];
        let exact = at.is_some();
        if let Some(point) = at {
            ensure!(
                point.is_finite() && point.length() <= WALK_LIMIT,
                "Choose x,z within {WALK_LIMIT}m of the origin"
            );
            aims.push((point, None, None, 4.));
        } else {
            let center = |lot: &dream_scenery::vista::Parcel| vec2(lot.center.x, lot.center.z);
            let mut lots: Vec<_> = map
                .parcels
                .iter()
                .filter(|p| {
                    !p.range.is_empty()
                        && (p.kind == target
                            || (target.starts_with(p.kind) && target == p.id())
                            || (target == "outside" || street) && p.kind == "bridge")
                })
                .collect();
            lots.sort_by(|a, b| score(center(a)).total_cmp(&score(center(b))));
            if street && lots.iter().any(|p| p.kind == "building") {
                // Walk along the waterfront, leaving room on both sides
                // for the shop steps, planted trees and benches.
                for lot in lots.iter().filter(|p| p.kind == "bridge") {
                    let Some(span) = map.span(lot.key, time) else {
                        continue;
                    };
                    for side in [-1., 1.] {
                        let bank = span.center + span.axis * side * (span.length * 0.5 + 1.16);
                        for sign in [-1., 1.] {
                            let row = span.axis.perp() * sign;
                            let p = bank + row * 1.27;
                            if (0..=18).all(|i| {
                                map.ground(p + row * i as f32 * 0.47, time, false)
                                    .is_some_and(|g| !g.water)
                            }) {
                                aims.push((
                                    p,
                                    Some(p + row * 14. + span.axis * side * 1.57),
                                    None,
                                    0.,
                                ));
                            }
                        }
                    }
                }
            }
            for lot in lots.into_iter().take(24) {
                if lot.kind == "bridge" {
                    if street {
                        continue;
                    }
                    let Some(span) = map.span(lot.key, time) else {
                        continue;
                    };
                    let axis = span.axis
                        * if span.axis.dot(span.center - eye.p) < 0. {
                            -1.
                        } else {
                            1.
                        };
                    for t in [(0.5 * span.length - 1.).max(0.), span.length * 0.25, 0.] {
                        aims.push((
                            span.center - axis * t,
                            Some(span.center + axis * span.length * 0.5),
                            Some(lot.key),
                            1.,
                        ));
                    }
                } else {
                    let c = center(lot);
                    let from = (eye.p - c).normalize_or_zero();
                    let r = from.abs().dot(vec2(lot.half.x, lot.half.z));
                    aims.push((c + from * (r + 2.2), Some(c), None, 4.));
                }
            }
            if matches!(target.as_str(), "outside" | "water" | "shore" | "land") {
                // Fall back to open space even if every bridge is blocked.
                for i in 0..80 {
                    for k in 0..36 {
                        let sign = if k % 2 == 0 { 1. } else { -1. };
                        let dir = heading(eye.yaw + std::f32::consts::PI * sign * k as f32 / 36.);
                        let p = site.center - dir * (i as f32 + site.half.min_element() + 2.);
                        if p.length() <= WALK_LIMIT {
                            aims.push((p, Some(p - dir * 8.), None, 0.));
                        }
                    }
                }
            } else if let Some(m) = map
                .assemblies
                .iter()
                .find(|m| m.name.eq_ignore_ascii_case(to))
            {
                let radius = m
                    .model
                    .parts
                    .iter()
                    .flat_map(|part| &part.vertices)
                    .map(|v| v.position[0].hypot(v.position[2]))
                    .fold(0f32, f32::max);
                for a in &m.anchors {
                    let c = vec2(a.transform.w_axis.x, a.transform.w_axis.z);
                    let extent = radius * a.transform.x_axis.length();
                    let yaw = bearing(eye.p - c);
                    for distance in [extent + 4., extent + 1.3] {
                        for k in 0..12 {
                            let axis = heading(yaw + k as f32 * std::f32::consts::TAU / 12.);
                            aims.push((c + axis * distance, Some(c), None, 1.5));
                        }
                    }
                }
            }
        }
        let mut fallback = None;
        let mut landing = None;
        'outer: for (point, focus, span, search) in aims {
            for p in nearby(point, search) {
                let Some(g) = map.support(p, time, over_water, span) else {
                    continue;
                };
                if span.is_some() && g.bridge != span || target == "water" && !g.water {
                    continue;
                }
                if !exact && target != "water" && g.water {
                    if target != "land" && target != "shore" {
                        fallback.get_or_insert((p, g, focus));
                    }
                    continue;
                }
                landing = Some((p, g, focus));
                break 'outer;
            }
        }
        let (p,ground,towards)=landing.or(fallback).ok_or_else(||anyhow::anyhow!(
            "No safe landing by {to}. Try roam('outside'), an existing exterior id, or x,z in the open outside the set."))?;
        let yaw = towards
            .filter(|q| p.distance_squared(*q) > 0.15)
            .map_or(eye.yaw, |q| bearing(p - q));
        let camera = Camera {
            p,
            eye: ground.floor + 1.63,
            yaw,
            pitch: if exact { eye.pitch } else { -0.074 },
            roll: 0.,
        };
        Ok(Self::arrive(
            map,
            time,
            camera,
            ground,
            over_water,
            Floor::Land,
        ))
    }

    // Run both at the moment a rule commits and before moving each frame.
    // A new palette must not cancel an in-flight jump. Removing a floor lets
    // the walker fall, whereas lifting or turning a bridge carries a rider.
    fn settle(&mut self, time: f32, replacement: Option<Rc<Vista>>) -> bool {
        if self.detached() {
            if let Some(v) = replacement {
                self.wake.invalidate();
                self.surface = v;
            }
            self.last_time = time;
            return true;
        }
        let surface = replacement.as_ref().unwrap_or(&self.surface);
        let mut at = self.camera.p;
        let mut yaw = self.camera.yaw;
        let key = self.ground.bridge;
        // Only an attached rider follows a surviving span. Once airborne,
        // or if it disappears, look for a landing below the actual soles.
        let mut riding = None;
        if let Some(id) = key
            && self.feet == 0.
            && let Some(a) = self.surface.span(id, self.last_time)
            && let Some(b) = surface.span(id, time)
        {
            riding = Some(id);
            if a.center != b.center
                || a.axis != b.axis
                || a.length != b.length
                || a.width != b.width
            {
                at = b.world(a.local(at));
                yaw += b.axis.angle_to(a.axis);
            }
        }
        let search = if replacement.is_some() { 6. } else { 2.5 };
        self.last_time = time;
        let reach = self.ground.floor + self.feet + STEP_UP;
        let Some((p, g)) = nearby(at, search).find_map(|p| {
            let g = if riding.is_some() {
                surface.support(p, time, self.over_water, riding)
            } else {
                surface.support_below(p, time, self.over_water, reach)
            }?;
            Some((p, g))
        }) else {
            return false;
        };
        if self.feet > 0.
            || (key.is_none() || key != g.bridge) && self.ground.floor > g.floor + 0.21
        {
            self.feet = (self.feet + (self.ground.floor - g.floor)).max(0.);
        }
        self.feet = self.feet.min((g.ceiling - g.floor - 1.78).max(0.));
        self.camera.p = p;
        self.camera.eye = g.floor + self.stance.eye() + self.feet;
        self.camera.yaw = yaw;
        self.ground = g;
        if let Some(next) = replacement {
            self.wake.invalidate();
            self.surface = next;
        }
        true
    }

    fn step(
        &mut self,
        input: Input,
        time: f32,
        gravity: f32,
        water_clock: f32,
        nav: &crate::navigation::Routes,
        cast: &[crate::game::Person; crate::wardrobe::CAST],
    ) -> bool {
        let start = self.camera;
        let fall = -self.lift;
        if !self.settle(time, None) {
            return false;
        }
        if let Floor::Strata(s) = self.floor {
            self.party.tick(s, self.camera.p);
        }
        if let Floor::Lift(v) = &mut self.floor {
            v.tick(self.camera.p);
        }
        let landing = self.feet > 0.;
        let was_wet = self.ground.water;
        self.stance.step(input.crouch && !self.wet());
        let c = &mut self.camera;
        let old = c.p;
        let f = heading(c.yaw);
        let water = if self.ground.water && !self.over_water {
            0.6
        } else {
            1.
        };
        self.body.push(
            &mut self.velocity,
            vec2(f.y, -f.x) * input.right - f * input.forward,
            self.stance,
            input.sprint,
            !landing,
            water,
        );
        self.body.land(!landing, &mut self.lift);
        // A wader braces while standing. As the bed drops away let the
        // same local current that drives the surface carry a swimmer.
        let drift = if self.ground.water && !self.over_water && !landing {
            let cell = self.surface.current().sample(c.p);
            let immersion = ((cell.w - 0.38) / 0.89).clamp(0., 1.);
            self.surface.velocity(c.p) * immersion * 0.46 * gravity.sqrt()
        } else {
            Vec2::ZERO
        };
        let delta = (self.velocity + drift) * DT;
        let count = (delta.length() / 0.043).ceil().max(1.) as usize;
        let step = delta / count as f32;
        let mut base = self.ground;
        for _ in 0..count {
            slide(step, |part, probe| {
                let mut p = c.p + part;
                // These keep their own walls and slide along them already.
                if probe
                    && matches!(
                        self.floor,
                        Floor::Mezzanine(_) | Floor::Lift(_) | Floor::Strata(_) | Floor::Ribbon(_)
                    )
                {
                    return true;
                }
                // On a loop, measure the climb on the unwrapped flights. The
                // surrounding skyline uses a bounded vertical coordinate.
                let (next, rise) = if let Floor::Stair(s) = self.floor {
                    if !s.contains(p) {
                        return false;
                    }
                    (Self::stair_floor(s, p), s.delta_rise(c.p, p))
                } else if let Floor::Mezzanine(flight) = &mut self.floor {
                    p = flight.advance(c.p, p - c.p, nav, cast);
                    (base, 0.)
                } else if let Floor::Lift(v) = &mut self.floor {
                    p = v.advance(c.p, p - c.p);
                    (
                        Ground {
                            ceiling: v.ceiling(p),
                            ..base
                        },
                        0.,
                    )
                } else if let Floor::Strata(s) = self.floor {
                    p = s.advance(c.p, p - c.p);
                    if !self.party.permits(s, p, self.feet) {
                        return false;
                    }
                    (base, 0.)
                } else if let Floor::Ribbon(m) = self.floor {
                    p = m.advance(c.p, p - c.p);
                    (base, 0.)
                } else if let Floor::Aqueduct(w) = self.floor {
                    let Some(y) = w.ground(p) else {
                        return false;
                    };
                    (deck(y), y - base.floor)
                } else {
                    let Some(next) = self.surface.support_below(
                        p,
                        time,
                        self.over_water,
                        base.floor + self.feet + STEP_UP,
                    ) else {
                        return false;
                    };
                    (next, next.floor - base.floor)
                };
                if p == c.p
                    || rise > STEP_UP + self.feet
                    || base.floor + self.feet + 1.78 > next.ceiling
                {
                    return false;
                }
                if probe {
                    return true;
                }
                if self.feet > 0. || rise < -0.17 {
                    self.feet = (self.feet - rise).max(0.);
                }
                if matches!(self.floor, Floor::Stair(_)) {
                    self.climb += rise;
                }
                base = next;
                c.p = p;
                true
            });
        }
        self.ground = base;
        let dv = 9.81 * gravity * DT;
        self.feet += (self.lift - 0.5 * dv) * DT;
        self.lift -= dv;
        let headroom = (base.ceiling - base.floor - 1.78).clamp(0., 21.);
        if self.feet > headroom {
            self.feet = headroom;
            self.lift = if gravity == 0. {
                -self.lift.abs()
            } else {
                self.lift.min(0.)
            };
        }
        if self.feet <= 0. {
            self.feet = 0.;
            self.lift = 0.;
        }
        let travel = if matches!(self.floor, Floor::Lift(_)) {
            crate::hyperhotel::Visit::travel(old, c.p)
        } else {
            old.distance(c.p)
        };
        let wave = if base.water && !self.over_water {
            self.surface.swell(c.p, water_clock)
        } else {
            0.
        };
        // On the first step into water even a fully crouched player
        // takes a swimming posture. Never dip the lens through the water.
        let head = if base.water && !self.over_water {
            self.stance.eye().max(1.40)
        } else {
            self.stance.eye()
        };
        let soles = base.floor + self.feet + wave;
        c.eye = soles + head;
        self.body.step(
            start,
            *c,
            self.stance,
            Footing {
                soles,
                head,
                air: self.feet,
                fall,
                // Neither a bridge nor a current moves the legs.
                travel: travel.min(self.velocity.length() * DT),
                gravity,
                ground: &|p| {
                    let reach = soles + STEP_UP;
                    let over = self.over_water;
                    let base = self.surface.support_below(p, time, over, reach);
                    base.map_or(soles, |g| g.floor.max(soles - 0.4))
                },
            },
        );
        let relative = if base.water && self.feet == 0. && !self.over_water {
            (c.p - old) / DT - self.surface.velocity(c.p) * gravity.sqrt()
        } else {
            Vec2::ZERO
        };
        self.wake.advance(&self.surface, c.p, relative, gravity);
        if base.water && self.feet == 0. && (landing || !was_wet || self.body.tread.is_some()) {
            self.contact(if landing {
                1.6
            } else if self.over_water {
                0.68
            } else {
                1.
            });
        }
        true
    }
}

impl Game {
    pub fn viewpoint(&self) -> Camera {
        self.excursion
            .as_ref()
            .map_or(self.camera, |e| e.world(e.camera, self.bend()))
    }
    /// The same Q press in the window and in offscreen movement checks.
    pub fn operate(&mut self) -> bool {
        let Some(excursion) = &mut self.excursion else {
            return self.toggle_grip();
        };
        if excursion.by_waterwheel() {
            return match self.rule("reverseWater()", 0) {
                Ok(_) => true,
                Err(error) => {
                    self.say(error.to_string(), 2.);
                    false
                }
            };
        }
        if excursion.lift().is_none() {
            return false;
        }
        if let Some(message) = excursion.press_lift() {
            self.say(message, 2.8);
            return false;
        }
        true
    }

    pub fn return_inside(&mut self) -> bool {
        if self.excursion.take().is_none() {
            return false;
        }
        self.input = Input::default();
        self.cut_camera();
        self.record("View", "Back inside.");
        true
    }
    // Resolve before committing any of a compound edit, against the scene
    // that the whole rule would create, not the previous landscape.
    pub(crate) fn prepare_excursion(
        &self,
        changes: &[Edit],
        next: &Mood,
        fleet: &crate::transit::Fleet,
    ) -> Result<Option<Excursion>> {
        let mut action = None;
        for edit in changes {
            if let Edit::Roam {
                target,
                x,
                z,
                water,
            } = edit
            {
                ensure!(action.is_none(), "Choose one destination per change");
                action = Some((target, x.zip(*z).map(|(x, z)| vec2(x, z)), *water));
            }
        }
        let Some((target, at, water)) = action else {
            return Ok(None);
        };
        if target == "inside" {
            return Ok(None);
        }
        let site = self.hotel.footprint_site();
        let map = survey(self.hotel.seed, site, &next.environment.landscape)
            .map_err(anyhow::Error::msg)?;
        if target == "hinge" {
            return Excursion::hinge(map, site, self.hotel.seed, self.time(), next, fleet)
                .map(Some);
        }
        if target == "mezzanine" {
            ensure!(
                self.set.depth == dream_layers::Depth::Hotel && next.environment.mezzanine,
                "Open the wedding ballroom with mezzanine(true) first."
            );
            return Ok(Some(Excursion::arrive(
                map,
                self.time(),
                Camera {
                    p: Vec2::ZERO,
                    pitch: 0.,
                    ..Default::default()
                },
                Ground {
                    ceiling: 2.90,
                    ..deck(0.)
                },
                false,
                Floor::Mezzanine(Default::default()),
            )));
        }
        if let Some(name) = target.strip_prefix("watch/") {
            let (p, g, focus) = fleet.vantage(name, &map, self.time())?;
            let camera = Camera {
                p,
                eye: g.floor + 1.63,
                yaw: bearing(p - vec2(focus.x, focus.z)),
                pitch: (focus.y - g.floor - 1.63)
                    .atan2(p.distance(vec2(focus.x, focus.z)))
                    .clamp(-0.77, 0.77),
                roll: 0.,
            };
            return Ok(Some(Excursion::arrive(
                map,
                self.time(),
                camera,
                g,
                false,
                Floor::Land,
            )));
        }
        if matches!(target.as_str(), "mobius" | "strata" | "cascade" | "lift") {
            let (p, yaw, ground, floor, pitch) =
                if target == "mobius" {
                    let m = next
                        .environment
                        .mobius
                        .ok_or_else(|| anyhow::anyhow!("Build a promenade with mobius() first."))?;
                    let (p, yaw) = m.spawn();
                    (p, yaw, deck(0.), Floor::Ribbon(m), -0.145)
                } else if target == "lift" {
                    let h = next.environment.lift.ok_or_else(|| {
                        anyhow::anyhow!("Build the hotel with fifthLift() first.")
                    })?;
                    let (v, p, yaw) = h.spawn();
                    let ground = Ground {
                        ceiling: crate::hyperhotel::CEILING,
                        ..deck(0.)
                    };
                    (p, yaw, ground, Floor::Lift(v.into()), 0.044)
                } else if target == "strata" {
                    let s = next.environment.strata.ok_or_else(|| {
                        anyhow::anyhow!("Build the galleries with strata() first.")
                    })?;
                    let (p, yaw) = s.spawn();
                    let ground = Ground {
                        ceiling: 3.5,
                        ..deck(0.)
                    };
                    (p, yaw, ground, Floor::Strata(s), 0.38)
                } else {
                    let w = next.environment.cascade.ok_or_else(|| {
                        anyhow::anyhow!("Build an aqueduct with waterLoop() first.")
                    })?;
                    let (p, yaw) = w.spawn();
                    let g = w
                        .ground(p)
                        .ok_or_else(|| anyhow::anyhow!("The aqueduct is missing its landing."))?;
                    (p, yaw, deck(g), Floor::Aqueduct(w), -0.29)
                };
            let camera = Camera {
                p,
                yaw,
                pitch,
                eye: ground.floor + 1.63,
                roll: 0.,
            };
            return Ok(Some(Excursion::arrive(
                map,
                self.time(),
                camera,
                ground,
                false,
                floor,
            )));
        }
        if target == "stairs" {
            let s = next
                .environment
                .stairs
                .ok_or_else(|| anyhow::anyhow!("Build a loop with stairs() first."))?;
            let (p, yaw) = s.spawn();
            let g = Excursion::stair_floor(s, p);
            let camera = Camera {
                p,
                eye: g.floor + 1.63,
                yaw,
                // Rest the initial sight line just below the next landing,
                // including on the steepest custom flights.
                pitch: (s.lap_rise() * 0.25 - 1.86).atan2(s.side).max(-0.05),
                roll: 0.,
            };
            return Ok(Some(Excursion::arrive(
                map,
                self.time(),
                camera,
                g,
                false,
                Floor::Stair(s),
            )));
        }
        Excursion::place(map, site, self.viewpoint(), self.time(), target, at, water).map(Some)
    }
    pub(crate) fn follow_exterior(&mut self) {
        if self.excursion.is_none() {
            return;
        }
        let time = self.time();
        let site = self.hotel.footprint_site();
        let Ok(view) = survey(self.hotel.seed, site, &self.mood.environment.landscape) else {
            self.return_inside();
            return;
        };
        let x = self.excursion.as_mut().unwrap();
        if let Floor::Mezzanine(flight) = x.floor
            && (!self.mood.environment.mezzanine || !flight.supported(x.camera.p, &self.nav))
        {
            self.return_inside();
            return;
        }
        if x.lift().is_some() && self.mood.environment.lift.is_none() {
            self.return_inside();
            return;
        }
        if let Floor::Strata(old) = x.floor
            && Some(old) != self.mood.environment.strata
        {
            let Some(new) = self.mood.environment.strata else {
                self.return_inside();
                return;
            };
            x.camera.p.y *= new.lap() / old.lap();
            x.camera.p = new.advance(x.camera.p, Vec2::ZERO);
            x.party.seat(new, Some(old), x.camera.p);
            x.floor = Floor::Strata(new);
        }
        if let Floor::Ribbon(old) = x.floor
            && Some(old) != self.mood.environment.mobius
        {
            let Some(new) = self.mood.environment.mobius else {
                self.return_inside();
                return;
            };
            x.camera.p.y *= new.lap() / old.lap();
            x.camera.p = new.advance(x.camera.p, Vec2::ZERO);
            x.floor = Floor::Ribbon(new);
        }
        if let Floor::Aqueduct(old) = x.floor
            && Some(old) != self.mood.environment.cascade
        {
            let Some(new) = self.mood.environment.cascade else {
                self.return_inside();
                return;
            };
            if new.ground(x.camera.p).is_none() {
                (x.camera.p, x.camera.yaw) = new.spawn();
            }
            let Some(y) = new.ground(x.camera.p) else {
                self.return_inside();
                return;
            };
            x.floor = Floor::Aqueduct(new);
            x.ground = deck(y);
            x.camera.eye = y + x.stance.eye() + x.feet;
        }
        if let Floor::Stair(old) = x.floor
            && Some(old) != self.mood.environment.stairs
        {
            let Some(new) = self.mood.environment.stairs else {
                self.return_inside();
                return;
            };
            let (p, yaw) = new.spawn();
            if !new.contains(x.camera.p) {
                x.camera.p = p;
                x.camera.yaw = yaw;
            }
            x.climb *= new.lap_rise() / old.lap_rise();
            x.floor = Floor::Stair(new);
            x.ground = Excursion::stair_floor(new, x.camera.p);
            x.camera.eye = x.ground.floor + x.stance.eye() + x.feet;
        }
        if !Rc::ptr_eq(&view, &x.surface) && !x.settle(time, Some(view)) {
            self.return_inside();
            self.say("The ground closes up. You’re back inside.", 3.);
        }
    }
    pub(crate) fn move_excursion(&mut self) -> bool {
        let time = self.time();
        let Some(p) = &mut self.excursion else {
            return false;
        };
        let at = crate::data::xz(p.camera.p, p.ground.floor + p.feet);
        let before = p.circuits();
        if !p.step(
            self.input,
            time,
            self.mood.gravity,
            self.weather_clock,
            &self.nav,
            &self.people,
        ) {
            self.return_inside();
            self.say("The path closes. You’re back inside.", 3.);
        } else if p.on_mezzanine() && p.camera.p.y > 0. {
            self.return_inside();
        } else if !p.detached() && self.fleet.active() {
            let goal = crate::data::xz(p.camera.p, p.ground.floor + p.feet);
            let next = self.fleet.ride(at, goal, &mut p.velocity, &mut p.lift);
            if goal != next
                && let Some(g) =
                    p.surface
                        .support_below(next.xz(), time, p.over_water, next.y + STEP_UP)
                && g.ceiling >= next.y + 1.77
            {
                p.camera.p = next.xz();
                p.camera.eye += next.y.max(g.floor) - goal.y;
                p.feet = (next.y - g.floor).max(0.);
                p.ground = g;
                p.body.carry(p.camera);
            }
        } else if p.circuits() != before && p.circuits().abs() > before.abs() {
            let direction = if p.climb > 0. { "up" } else { "down" };
            let message = if p.on_strata() {
                "Through three galleries and back on the first floor.".into()
            } else if p.on_ribbon() {
                if p.circuits() % 2 == 0 {
                    "Two sides of the same walk. The clock is upright again.".to_string()
                } else {
                    "Back at the clock, on the other side of the path.".into()
                }
            } else {
                format!("The same landing. {:.1} m {direction}.", p.climb.abs())
            };
            self.record("View", &message);
            self.say(&message, 2.);
        }
        true
    }
}
