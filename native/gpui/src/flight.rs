//! Layer-local projectiles. A model describes mass in motion and what to
//! do at its next contact. A launcher, a seed pod and a paint wand share
//! the same clocks, visibility, portal, and surface queries.
use crate::{
    contact::{Hit, Sight},
    data::{Change, Edit, xz},
    game::{DT, Game},
    geometry::Batch,
    perception::Changes,
    stage::Camera,
    vigilance::Impact,
};
use anyhow::{Result, ensure};
use glam::{EulerRot, Quat, Vec3, Vec3Swizzles, vec3};
use serde::Deserialize;
use std::{collections::VecDeque, sync::Arc};

mod blast;
mod brass;
mod impulse;
#[cfg(test)]
mod impulse_tests;
mod streak;
pub(crate) use blast::{Burst, Wave};
pub(crate) use impulse::{Impulse, Push};
pub(crate) use streak::crystallize;

const LIMIT: usize = 12;
// Physical contacts are sampled immediately. Dispatch unusually dense
// ricochets in deterministic order without evaluating dozens of JS rules
// in a single physics step. One ordinary volley resolves in the same step.
const IMPACTS_PER_STEP: usize = 4;
type Impacts = VecDeque<(Option<String>, Collision)>;
const TRACE: usize = 24;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Point {
    x: f32,
    y: f32,
    z: f32,
}
impl Point {
    fn p(self) -> Vec3 {
        vec3(self.x, self.y, self.z)
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Trigger {
    pub device: u64,
    pub uses: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Payload {
    speed: f32,
    gravity: f32,
    life: f32,
    bounces: u8,
    radius: f32,
    color: u32,
    trail: String,
    from: Option<Point>,
    to: Option<Point>,
    pub(crate) on_impact: String,
    #[serde(skip)]
    pub(crate) trigger: Option<Trigger>,
}
impl Payload {
    fn uses(&self) -> u32 {
        self.trigger.map_or(0, |t| t.uses)
    }

    pub(crate) fn check(&self) -> Result<()> {
        ensure!(
            (0.25..=120.).contains(&self.speed)
                && (-4.0..=4.).contains(&self.gravity)
                && (0.05..=12.).contains(&self.life)
                && self.bounces <= 6
                && (0.012..=0.22).contains(&self.radius)
                && self.color <= 0xffffff
                && matches!(self.trail.as_str(), "jet" | "orb" | "dart" | "none"),
            "Use speed .25–120, gravity -4–4, life .05–12s, radius .012–.22, up to six bounces, RGB color and jet/orb/dart/none trail."
        );
        ensure!(
            self.from
                .into_iter()
                .chain(self.to)
                .all(|p| p.p().is_finite() && p.p().abs().max_element() <= 200.),
            "Choose a launch point in this dream."
        );
        ensure!(
            self.on_impact.len() <= 4096
                && !self.on_impact.trim().is_empty()
                && !self.on_impact.contains('\0'),
            "Use a non-empty impact rule of at most 4096 bytes."
        );
        crate::native::evaluate(format!("((hit)=>{{\n{}\n}});'ok'", self.on_impact))?;
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub(crate) enum LaunchSound {
    Jet,
    Orb,
    Air,
}

// Surface indices belong to the scene in which the collision occurred.
// Resolve them before any callback (or a frame between firing and stepping)
// can rebuild that scene. Only the effect itself reads the live world.
struct Collision {
    hit: Sight,
    point: serde_json::Value,
    prop: Option<(Arc<()>, String)>,
    response: Option<Arc<()>>,
    ignition: Option<crate::fire::Ignition>,
}

impl Collision {
    fn capture(g: &Game, hit: Sight, uses: u32, age: f32) -> Self {
        let mut point = hit.brief(g, uses);
        point["seconds"] = age.into();
        let receiver = hit.prop(g);
        let prop = receiver.map(|p| (p.instance.clone(), p.asset.clone()));
        let response = receiver
            .and_then(|p| p.mechanism.as_ref()?.impact_binding())
            .cloned();
        let ignition = crate::fire::Ignition::capture(g, &hit);
        Self {
            hit,
            point,
            prop,
            response,
            ignition,
        }
    }
}

struct Moving {
    spec: Payload,
    sound: Option<(u64, LaunchSound)>,
    seed: u32,
    age: f32,
    tail_age: f32,
    path: Vec<Vec3>,
    velocity: Vec3,
    // Keep an occluded muzzle on the near side. Even a thin door between
    // the camera and the end of a held barrel can absorb the first shot.
    blocked: Option<Collision>,
}

#[derive(Default)]
pub(crate) struct Flight {
    moving: Vec<Moving>,
    pending: Impacts,
    pub(crate) brass: brass::Brass,
    launches: u64,
    pub bursts: Vec<Burst>,
    pub serial: u64,
    pub physical: bool,
    // Only the exact native hit may affect a surface beyond walkable bounds.
    pub(crate) contact: Option<Vec3>,
}

impl Flight {
    // Release can fall between clicks. The sound stays with the projectile
    // even if the player switches tools before the next audio frame.
    pub(crate) fn launches_since(&self, cursor: &mut u64) -> impl Iterator<Item = LaunchSound> {
        let last = std::mem::replace(cursor, self.launches);
        self.moving.iter().filter_map(move |p| {
            let (id, sound) = p.sound?;
            (id > last).then_some(sound)
        })
    }

    /// A nearby pressure front reaches the camera after impact. A bounded
    /// sum handles simultaneous arrivals without writing into input angles.
    pub(crate) fn aftershock(&self, mut camera: Camera) -> Camera {
        let eye = xz(camera.p, camera.eye);
        let mut kick = Vec3::ZERO;
        for blast in &self.bursts {
            let distance = eye.distance(blast.at);
            let t = blast.age - distance / 119.;
            if !(0.0..0.33).contains(&t) {
                continue;
            }
            let r = blast.radius;
            let power = (blast.pressure * r * r / (r * r + distance * distance))
                .sqrt()
                .min(1.2);
            // One push and a softer return. Start from rest on all axes,
            // including off-centre impacts, even at low presentation rates.
            let front = power * (1. - (-46. * t).exp()) * (-8.2 * t).exp() * (1. - t / 0.33);
            let right = camera.lens().x_axis.truncate();
            let side = right.dot((eye - blast.at).normalize_or_zero());
            let yaw = 0.011 * (blast.id as f32 * 2.39996).sin() + 0.034 * side;
            kick += front
                * vec3(
                    0.096 * (t * 32.).sin(),
                    yaw * (t * 26.).sin(),
                    (0.019 - 0.021 * side) * (t * 32.).sin(),
                );
        }
        camera.pitch += kick.x.clamp(-0.08, 0.08);
        camera.yaw += kick.y.clamp(-0.036, 0.036);
        camera.roll += kick.z.clamp(-0.031, 0.031);
        camera
    }
    #[cfg(test)]
    pub(crate) fn radiance(&self, eye: Vec3) -> (glam::Vec4, Vec3) {
        self.radiance_at(eye, 0.)
    }

    // One mobile light, chosen independently in each layer. A burst briefly
    // outshines the projectile, then leaves the room to the lamps again.
    pub(crate) fn radiance_at(&self, eye: Vec3, dt: f32) -> (glam::Vec4, Vec3) {
        let mut best = (glam::Vec4::ZERO, Vec3::ZERO);
        let mut brightness = 0.;
        let mut add = |at: Vec3, power: f32, color: Vec3| {
            let strength = power / (1. + eye.distance_squared(at));
            if strength > brightness {
                brightness = strength;
                best = (at.extend(power), color);
            }
        };
        for p in &self.moving {
            let Some(&at) = p.path.last() else { continue };
            let color = glam::Vec4::from_array(crate::geometry::rgb(p.spec.color)).truncate();
            let t = p.cooling(dt);
            let size = (p.spec.radius / 0.06).clamp(0.4, 1.7);
            match p.spec.trail.as_str() {
                "jet" => add(at, 3.65 * size * (-22. * t).exp(), vec3(1., 0.36, 0.085)),
                "orb" => add(at, 4.8 * size * (-11. * t).exp(), color * color),
                _ => {}
            }
        }
        for b in &self.bursts {
            let t = b.age + dt;
            if t > 0.62 {
                continue;
            }
            let strength =
                b.radius.min(5.).powi(2) * (3.6 * (-18. * t).exp() + 1.77 * (-6.6 * t).exp());
            add(
                b.at + b.normal * 0.38,
                strength,
                vec3(1., 0.31 + 0.3 * (-18. * t).exp(), 0.07),
            );
        }
        best
    }

    pub(crate) fn draw(&self, b: &mut Batch, camera: Camera, dt: f32) {
        self.brass.draw(b);
        for p in &self.moving {
            streak::draw(
                b,
                camera,
                &p.path,
                p.velocity,
                p.spec.radius,
                p.spec.color,
                &p.spec.trail,
                p.cooling(dt),
                p.seed,
            );
        }
        for d in &self.bursts {
            crate::plume::draw(
                b,
                camera,
                d.at,
                d.normal,
                d.radius,
                d.age + dt,
                d.fractured,
                d.id as u32,
            );
        }
    }
}

impl Game {
    // Keep the native point scoped to this one rule, even on rejection.
    pub(crate) fn contact_rule(
        &mut self,
        at: Option<Vec3>,
        run: impl FnOnce(&mut Self) -> Result<String>,
    ) -> Result<String> {
        self.world.flight.physical = true;
        self.world.flight.contact = at;
        let result = run(self);
        self.world.flight.contact = None;
        self.world.fire.ignition = None;
        self.world.flight.physical = false;
        result
    }

    pub(crate) fn check_flight(
        &self,
        edits: &[Edit],
        landing: Option<&crate::outdoors::Excursion>,
        setup: Option<&Change>,
    ) -> Result<()> {
        if !edits
            .iter()
            .any(|e| matches!(e, Edit::Launch { .. }) || e.force_point().is_some())
        {
            return Ok(());
        }
        let detaching = landing.is_some_and(|trip| trip.detached());
        // A queued body is preflighted from the view its setup would leave.
        // At release we instead use the active view and recheck the body.
        let start;
        let mut view = if let Some(c) = setup
            && c.edits.iter().any(|e| matches!(e, Edit::Roam { .. }))
        {
            let fleet = self.prepare_fleet(&c.w, None)?;
            start =
                self.prepare_excursion(&c.edits, &c.w, fleet.as_ref().unwrap_or(&self.fleet))?;
            start.as_ref()
        } else {
            self.excursion.as_ref()
        };
        // A return in this rule only takes effect when its edit executes.
        let mut n = 0;
        for e in edits {
            let at = match e {
                Edit::Roam { .. } => {
                    view = landing;
                    continue;
                }
                Edit::Launch { payload } => {
                    n += 1;
                    payload.from.map_or_else(
                        || view.map_or(self.camera.p, |trip| trip.camera.p),
                        |p| p.p().xz(),
                    )
                }
                _ => {
                    let Some(p) = e.force_point() else { continue };
                    if !detaching && setup.is_none() && self.world.flight.contact == Some(p) {
                        continue;
                    }
                    p.xz()
                }
            };
            ensure!(
                !detaching && view.is_none_or(|trip| !trip.detached()),
                "Return to a solid surface to launch here."
            );
            if let Some(room) = self.set.room() {
                ensure!(room.contains(at.into()), "Keep the effect in this room.");
            }
        }
        ensure!(
            n == 0
                || (n <= IMPACTS_PER_STEP
                    && self.world.flight.pending.is_empty()
                    && self
                        .world
                        .flight
                        .moving
                        .iter()
                        .filter(|p| p.tail_age == 0.)
                        .count()
                        + n
                        <= LIMIT),
            "Wait for the last volley to clear."
        );
        Ok(())
    }

    pub(crate) fn launch(&mut self, spec: Payload, facts: &mut Changes) {
        let cam = self.player_camera();
        let eye = xz(cam.p, cam.eye);
        let rot = Quat::from_euler(EulerRot::YXZ, cam.yaw, cam.pitch, cam.roll);
        // A primed shot survives stowing or replacement as a world launch.
        // Only its own drawn device can supply a live muzzle and recoil.
        let barrel = spec.trigger.and_then(|t| {
            if spec.from.is_some() || self.equipment.device.as_ref()?.id != t.device {
                return None;
            }
            Some((t.device, self.outlet(cam)?))
        });
        let nozzle = barrel.map_or_else(
            || eye + rot * vec3(0.126, -0.108, -0.39),
            |(_, outlet)| outlet.w_axis.truncate(),
        );
        let pos = spec.from.map_or(nozzle, Point::p);
        let aim = spec.to.map_or_else(
            || {
                // Converge at the current sight, do not track it in flight.
                let target = self
                    .aimed_contact((spec.speed * spec.life).clamp(3., 90.))
                    .1;
                if (target - pos).dot(rot * Vec3::NEG_Z) > 0.05 {
                    target
                } else {
                    eye - rot * Vec3::Z * 8.
                }
            },
            Point::p,
        );
        let (origin, aim, blocked) = if spec.from.is_some() {
            (pos, aim, None)
        } else {
            self.muzzle_path(eye, pos, aim)
        };
        let velocity = (aim - origin).normalize_or(rot * Vec3::NEG_Z) * spec.speed;
        let seed = self.step_no ^ (self.world.flight.moving.len() as u32 * 73);
        let mut path = Vec::with_capacity(TRACE);
        path.push(origin);
        let hot = spec.trail == "jet";
        let sound = barrel.map(|(device, outlet)| {
            use crate::hand::report::Pulse;
            let pulse = Pulse::projectile(device, &spec.trail, spec.speed, spec.radius, spec.color);
            self.equipment
                .report
                .release(pulse, outlet, None, self.equipment.activations);
            self.equipment.action_sound = false;
            let sound = match spec.trail.as_str() {
                "jet" => LaunchSound::Jet,
                "orb" => LaunchSound::Orb,
                _ => LaunchSound::Air,
            };
            self.world.flight.launches += 1;
            (self.world.flight.launches, sound)
        });
        let blocked = blocked.map(|hit| Collision::capture(self, hit, spec.uses(), 0.));
        self.world.flight.moving.push(Moving {
            spec,
            sound,
            seed,
            age: 0.,
            tail_age: 0.,
            path,
            velocity,
            blocked,
        });
        facts.at(origin.xz(), 0.2, "Launched.".into());
        if hot {
            self.startle_at(origin, true);
            facts.lasting(Impact::Odd);
        }
    }

    fn land(&mut self, code: &str, collision: &Collision) -> Result<String> {
        let Collision {
            hit,
            point,
            prop,
            ignition,
            ..
        } = collision;
        self.world.fire.ignition = ignition.clone();
        let binding = prop
            .as_ref()
            .map(|(id, asset)| {
                let slot = self
                    .mood
                    .props
                    .iter()
                    .position(|p| Arc::ptr_eq(&p.instance, id));
                serde_json::json!({ "slot": slot, "asset": asset })
            })
            .unwrap_or_default();
        let action = format!(
            "const hit={point}, uses=hit.uses;\nbindImpactProp(hit,{binding});\n(()=>{{\n{code}\n}})()"
        );
        self.resolve_contact(&action, hit)
    }

    pub(crate) fn resolve_contact(&mut self, action: &str, hit: &Sight) -> Result<String> {
        let (change, frost) = Change::at_contact(self, action, !matches!(hit.contact, Hit::Air))?;
        ensure!(
            change.deferred.is_none()
                && !change
                    .edits
                    .iter()
                    .any(|e| matches!(e, Edit::Launch { .. })),
            "A contact can't start a second flight or queue another rule."
        );
        let line = if change.changes(&self.mood) {
            self.apply_change(change, 1)?.1
        } else {
            "Frost spreads from the impact.".into()
        };
        if frost {
            self.world.snow.refresh(
                &self.hotel,
                Some(crate::precipitation::Frost {
                    origin: hit.at,
                    normal: hit.normal.normalize_or(Vec3::Y),
                    age: 0.,
                    seed: self.step_no,
                }),
            );
        }
        Ok(line)
    }

    pub(crate) fn step_flight(&mut self) {
        let mut brass = std::mem::take(&mut self.world.flight.brass);
        brass.advance(self);
        self.world.flight.brass = brass;
        let f = &mut self.world.flight;
        for b in &mut f.bursts {
            b.age += DT;
        }
        f.bursts.retain(|b| b.age < 2.25);
        if f.moving.is_empty() && f.pending.is_empty() {
            return;
        }
        let mut moving = std::mem::take(&mut f.moving);
        // Resolve a tick against one consistent pre-impact scene. A hole
        // opened by a simultaneous impact is traversable next tick.
        let mut pending = std::mem::take(&mut f.pending);
        for p in &mut moving {
            if p.tail_age > 0. {
                p.tail_age += DT;
                continue;
            }
            let contact = p.blocked.take().or_else(|| {
                p.advance(self, &mut pending)
                    .map(|hit| Collision::capture(self, hit, p.spec.uses(), p.age))
            });
            if let Some(contact) = contact {
                p.tail_age = 0.0001;
                pending.push_back((Some(std::mem::take(&mut p.spec.on_impact)), contact));
            }
        }
        // Budget lingering visuals independently of anything still in flight.
        let mut discard = moving
            .iter()
            .filter(|p| p.tail_age > 0. && p.tail_age < 0.6)
            .count()
            .saturating_sub(LIMIT);
        moving.retain(|p| {
            if p.tail_age == 0. {
                return true;
            }
            if p.tail_age >= 0.6 {
                return false;
            }
            if discard > 0 {
                discard -= 1;
                return false;
            }
            true
        });
        self.world.flight.moving = moving;
        self.world.flight.pending = pending;
        for _ in 0..IMPACTS_PER_STEP {
            let Some((rule, collision)) = self.world.flight.pending.pop_front() else {
                break;
            };
            let hit = &collision.hit;
            // An airburst belongs to this layer only inside its bounds.
            let at = hit.surface_point().or_else(|| {
                self.set
                    .room()
                    .is_none_or(|room| room.contains(hit.at.xz().into()))
                    .then_some(hit.at)
            });
            let mut line = match rule {
                Some(rule) => self
                    .contact_rule(at, |game| game.land(&rule, &collision))
                    .unwrap_or_else(|e| format!("Contact · {e}")),
                None => String::new(), // A rebound still strikes a switch.
            };
            // An earlier callback can move the receiver or change its state.
            // A newly installed handler must wait for its own first contact.
            if let (Some((id, asset)), Some(binding)) = (collision.prop, collision.response)
                && self.mood.props.iter().any(|p| {
                    Arc::ptr_eq(&id, &p.instance)
                        && p.asset == asset
                        && p.mechanism
                            .as_ref()
                            .and_then(|m| m.impact_binding())
                            .is_some_and(|live| Arc::ptr_eq(live, &binding))
                })
                && let Some(text) = self.activate_prop_at(
                    &id,
                    hit,
                    collision.point,
                    crate::mechanism::Action::Projectile,
                    collision.ignition,
                )
            {
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(&text);
            }
            if line.is_empty() {
                continue;
            }
            self.record("Impact", &line);
            self.say(line, 2.);
        }
    }
}

impl Moving {
    // Zero denotes a live projectile, not a one-frame-old wake.
    fn cooling(&self, dt: f32) -> f32 {
        if self.tail_age > 0. {
            self.tail_age + dt
        } else {
            0.
        }
    }
    fn trace(&mut self, p: Vec3) {
        if self.path.len() == TRACE {
            self.path.remove(0);
        }
        self.path.push(p);
    }
    fn advance(&mut self, g: &Game, pending: &mut Impacts) -> Option<Sight> {
        let dt = DT.min(self.spec.life - self.age);
        self.age += dt;
        let mut a = *self.path.last()?;
        let accel = Vec3::NEG_Y * (9.81 * g.mood.gravity * self.spec.gravity);
        let mut b = a + (self.velocity + accel * (0.5 * dt)) * dt;
        self.velocity += accel * dt;
        // Allow the full bounce budget plus five portal transits in a tick.
        // A portal cycle stalls at its last exit, never a premature airburst.
        for _ in 0..5 + self.spec.bounces {
            let portal = crate::portal::nearest(&g.mood.environment.portals, a, b, 0., 0.);
            let chord = portal.map_or(b, |(_, c)| c.at) - a;
            let d = chord.normalize_or_zero();
            let length = chord.length();
            if let Some(hit) = g.raycast(a, d, length, true) {
                self.trace(hit.at);
                if self.spec.bounces == 0
                    || matches!(&hit.contact, Hit::Guest(_) | Hit::Air)
                    || self.age >= self.spec.life
                    || hit.normal == Vec3::ZERO
                {
                    return Some(hit);
                }
                if hit
                    .prop(g)
                    .and_then(|p| p.mechanism.as_ref())
                    .is_some_and(|m| m.reacts_to_impact())
                {
                    pending.push_back((
                        None,
                        Collision::capture(g, hit.clone(), self.spec.uses(), self.age),
                    ));
                }
                self.spec.bounces -= 1;
                self.velocity = self.velocity.reflect(hit.normal) * 0.73;
                let left = (a.distance(b) - a.distance(hit.at)).max(0.);
                a = hit.at + hit.normal * 0.004;
                b = a + self.velocity.normalize_or_zero() * (left * 0.73);
                continue;
            }
            if let Some((link, c)) = portal {
                // Reset the history at a seam so no luminous trail crosses
                // the unrelated space between paired doors.
                self.velocity = link.map.transform_vector3(self.velocity);
                self.path.clear();
                self.trace(c.out);
                a = c.out;
                b = c.end;
                continue;
            }
            self.trace(b);
            break;
        }
        if self.age < self.spec.life {
            return None;
        }
        Some(Sight {
            at: *self.path.last()?,
            normal: Vec3::ZERO,
            contact: Hit::Air,
            direction: self.velocity.normalize_or_zero(),
        })
    }
}
