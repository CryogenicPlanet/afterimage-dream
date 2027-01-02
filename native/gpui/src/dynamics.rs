//! Jolt owns all falling objects. Rebuilding an opening or deleting a prop
//! cannot reset the position or velocity of an unrelated loose body.
mod carry;
#[cfg(test)]
mod carry_tests;
pub(crate) mod characters;
mod doorway;
pub(crate) mod facets;
pub(crate) mod loose;
#[cfg(test)]
mod loose_tests;
mod surface;
#[cfg(test)]
mod surface_pick;

use crate::{
    data::{Prop, xz},
    fire::Fire,
    geometry::*,
    hotel::{Hotel, gift, luggage},
    native::{CONTACT_KIND_ACTOR, CONTACT_KIND_LOOSE, Physics, PhysicsContact},
    navigation::{Routes, Solid},
    stage::LightPoint,
};
use anyhow::Result;
use glam::{Mat4, Vec2, Vec3, Vec3Swizzles, vec2, vec3};

const TAPER_RADIUS: f32 = 0.031;
const IMPACT_CAP: usize = 32;
const SERVICE_CONTACT_CAP: usize = 8;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ServiceContact {
    pub(crate) serial: u64,
    pub(crate) time: f32,
    // Hand tools make contact without a Jolt body. An invalidated record is
    // instead removed from the ring so we can still advance the cursor.
    body_id: Option<i32>,
    pub(crate) pos: Vec3,
    pub(crate) shatter: bool,
}

#[derive(Default)]
struct ServiceContactLog {
    ring: [Option<ServiceContact>; SERVICE_CONTACT_CAP],
    write: usize,
    len: usize,
    serial: u64,
}

impl ServiceContactLog {
    fn push(&mut self, time: f32, body_id: Option<i32>, pos: Vec3, shatter: bool) {
        if !pos.is_finite() {
            return;
        }
        self.serial = self.serial.wrapping_add(1);
        self.ring[self.write] = Some(ServiceContact {
            serial: self.serial,
            time,
            body_id,
            pos,
            shatter,
        });
        self.write = (self.write + 1) % SERVICE_CONTACT_CAP;
        self.len = (self.len + 1).min(SERVICE_CONTACT_CAP);
    }

    fn clear(&mut self) {
        self.len = 0;
    }

    fn invalidate_body(&mut self, body_id: i32) {
        let start = (self.write + SERVICE_CONTACT_CAP - self.len) % SERVICE_CONTACT_CAP;
        for i in 0..self.len {
            let slot = &mut self.ring[(start + i) % SERVICE_CONTACT_CAP];
            if slot.is_some_and(|c| c.body_id == Some(body_id)) {
                *slot = None;
            }
        }
    }

    fn since(&self, cursor: u64) -> impl Iterator<Item = ServiceContact> + '_ {
        let unread = self.serial.wrapping_sub(cursor);
        let count = if unread == 0 || unread > u64::MAX / 2 || self.len == 0 {
            0
        } else {
            unread.min(self.len as u64) as usize
        };
        let start = (self.write + SERVICE_CONTACT_CAP - count) % SERVICE_CONTACT_CAP;
        (0..count).filter_map(move |i| self.ring[(start + i) % SERVICE_CONTACT_CAP])
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LooseImpact {
    pub(crate) serial: u64,
    pub(crate) time: f32,
    pub(crate) handle_a: i32,
    pub(crate) handle_b: i32,
    pub(crate) kind_b: u8,
    pub(crate) persisted: bool,
    pub(crate) material: loose::AcousticMaterial,
    pub(crate) damped: bool,
    pub(crate) pos: Vec3,
    pub(crate) normal_speed: f32,
    pub(crate) impulse: f32,
    pub(crate) effective_mass: f32,
}

struct ImpactLog {
    ring: [LooseImpact; IMPACT_CAP],
    write: usize,
    len: usize,
    serial: u64,
}

impl Default for ImpactLog {
    fn default() -> Self {
        Self {
            ring: [LooseImpact::default(); IMPACT_CAP],
            write: 0,
            len: 0,
            serial: 0,
        }
    }
}

impl ImpactLog {
    fn push(&mut self, mut impact: LooseImpact) {
        self.serial = self.serial.wrapping_add(1);
        impact.serial = self.serial;
        self.ring[self.write] = impact;
        self.write = (self.write + 1) % IMPACT_CAP;
        self.len = (self.len + 1).min(IMPACT_CAP);
    }

    fn clear(&mut self) {
        self.len = 0;
    }

    fn invalidate_handle(&mut self, handle: i32) {
        let start = (self.write + IMPACT_CAP - self.len) % IMPACT_CAP;
        for i in 0..self.len {
            let slot = &mut self.ring[(start + i) % IMPACT_CAP];
            if slot.handle_a == handle
                || (slot.kind_b == CONTACT_KIND_LOOSE && slot.handle_b == handle)
            {
                slot.handle_a = -1;
            }
        }
    }

    fn since(&self, cursor: u64) -> impl Iterator<Item = LooseImpact> + '_ {
        let unread = self.serial.wrapping_sub(cursor);
        let count = if unread == 0 || unread > u64::MAX / 2 || self.len == 0 {
            0
        } else {
            unread.min(self.len as u64) as usize
        };
        let start = (self.write + IMPACT_CAP - count) % IMPACT_CAP;
        (0..count).filter_map(move |i| {
            let item = self.ring[(start + i) % IMPACT_CAP];
            (item.handle_a >= 0).then_some(item)
        })
    }
}

/// Local position and side of a loose body, stand or one of its tapers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BodyAnchor {
    key: i32,
    socket: Option<i32>,
    point: Vec3,
    normal: Vec3,
}

#[derive(Clone)]
pub struct Piece {
    socket: i32,
    id: i32,
    pose: Mat4,
    height: f32,
}
pub struct Stand {
    pub prop: Prop,
    pub upright: bool,
    pub pose: Mat4,
    pub pieces: Vec<Piece>,
    // The first handle names the installation even after toppling swaps the Jolt body.
    key: i32,
    handle: i32,
    life: f32,
    /// A blast blew the candles out.
    out: bool,
}
impl Stand {
    pub fn solid(p: Vec2) -> Solid {
        let size = dream_scenery::form("candelabra", 0).unwrap();
        Solid::base(p.x, p.y, size.width, size.solid_height, size.depth)
    }
    fn new(engine: &Physics, p: &Prop) -> Self {
        let shape = Self::solid(p.at());
        let handle = engine.cuboid(shape.center, shape.size, false);
        Self {
            prop: p.clone(),
            upright: true,
            pose: at(xz(p.at(), 0.), 0.),
            pieces: vec![],
            key: handle,
            handle,
            life: 12.,
            out: false,
        }
    }
    fn remove(self, engine: &Physics) {
        engine.remove(self.handle);
        for c in self.pieces {
            engine.remove(c.id);
        }
    }
    /// The tips of its flames, while it stands and burns.
    pub(crate) fn flames(&self) -> impl Iterator<Item = Vec3> + '_ {
        let lit = if self.pieces.is_empty() && !self.out { 5 } else { 0 };
        (0..lit).map(|j| {
            let [x, y, z, _] = dream_scenery::wick(j).unwrap();
            self.pose.transform_point3(vec3(x, y + 0.037, z))
        })
    }
    /// Puts out the flames that `near` accepts, and says where they were.
    pub(crate) fn blow_out(&mut self, near: impl Fn(&Vec3) -> bool) -> Vec<Vec3> {
        let mut wicks: Vec<_> = self.flames().collect();
        if self.life > 0. {
            let tip = |p: &Piece| p.pose.transform_point3(Vec3::Y * p.height * 0.5);
            wicks.extend(self.pieces.iter().map(tip));
        }
        wicks.retain(near);
        if !wicks.is_empty() {
            (self.out, self.life) = (true, 0.);
        }
        wicks
    }
    fn mounted_taper(&self, socket: i32) -> (Mat4, f32) {
        let [x, y, z, h] = dream_scenery::wick(socket).unwrap();
        let center = vec3(x, y - h * 0.5, z);
        (self.pose * Mat4::from_translation(center), h)
    }
    fn taper(&self, socket: i32) -> Option<(Mat4, f32)> {
        if self.pieces.is_empty() {
            return Some(self.mounted_taper(socket));
        }
        let piece = self.pieces.iter().find(|p| p.socket == socket)?;
        Some((piece.pose, piece.height))
    }
    fn step(&mut self, engine: &Physics, fire: &mut Fire, dt: f32) {
        if self.upright {
            return;
        }
        self.pose = engine.pose(self.handle);
        if self.pose.y_axis.y < 0.68 && self.pieces.is_empty() {
            for i in 0..5 {
                let (pose, height) = self.mounted_taper(i);
                let point = pose.w_axis.truncate();
                let id = engine.detach(self.handle, point, TAPER_RADIUS, height * 0.5);
                if id >= 0 {
                    self.pieces.push(Piece {
                        socket: i,
                        id,
                        pose: engine.pose(id),
                        height,
                    });
                }
            }
        }
        self.life = (self.life - dt).max(0.);
        for c in &mut self.pieces {
            c.pose = engine.pose(c.id);
            if self.life > 0. {
                let wick = c.pose.transform_point3(Vec3::Y * c.height * 0.5);
                fire.contact(wick, dt);
            }
        }
    }
    fn draw(&self, b: &mut Batch, points: &mut Vec<LightPoint>) {
        if self.pieces.is_empty() {
            b.asset("candelabra", 1, self.pose);
            for tip in self.flames() {
                points.push(LightPoint::new(tip, vec3(0.34, 0.128, 0.055), 0.257));
            }
        } else {
            b.asset("stand", 1, self.pose);
            for piece in &self.pieces {
                let h = piece.height;
                b.put(
                    Shape::Cylinder,
                    piece.pose * Mat4::from_scale(vec3(TAPER_RADIUS, h, TAPER_RADIUS)),
                    IVORY,
                );
                if self.life > 0. {
                    let q = piece.pose.transform_point3(Vec3::Y * h * 0.5);
                    b.oval(q + Vec3::Y * 0.035, vec3(0.013, 0.037, 0.012), FIRE);
                    points.push(LightPoint::new(q, vec3(0.42, 0.147, 0.052), 0.293));
                }
            }
        }
    }
}
pub struct Loose {
    pub(crate) id: i32,
    pub(crate) prop: Prop,
    pub(crate) size: Vec3,
    pub pose: Mat4,
    pub(crate) persistent: bool,
    pub(crate) custom: Option<loose::CustomBody>,
}
impl Loose {
    pub(crate) fn geometry(&self) -> (Vec3, Vec3, Option<f32>, f32) {
        match &self.custom {
            Some(c) => {
                let local_c = if c.sphere_radius.is_some() {
                    Vec3::ZERO
                } else {
                    c.local_center()
                };
                (
                    local_c,
                    (c.bounds_max - c.bounds_min) * 0.5,
                    c.sphere_radius,
                    c.mass,
                )
            }
            None => {
                let half = self.size * 0.5;
                let mass = (self.size.x * self.size.y * self.size.z * 600.).clamp(2., 25.);
                (Vec3::ZERO, half, None, mass)
            }
        }
    }
    pub(crate) fn center(&self) -> Vec3 {
        self.pose.transform_point3(
            self.custom
                .as_ref()
                .map_or(Vec3::ZERO, loose::CustomBody::local_center),
        )
    }
    pub(crate) fn body_bounds(&self) -> Solid {
        match &self.custom {
            Some(c) => Hotel::placed_box(
                self.pose,
                (c.bounds_min + c.bounds_max) * 0.5,
                c.bounds_max - c.bounds_min,
            ),
            None => Hotel::placed_box(self.pose, Vec3::ZERO, self.size),
        }
    }
    pub(crate) fn reservation_solid(&self) -> Solid {
        let body = self.body_bounds();
        let min = body.center - body.size * 0.5;
        let mut max = body.center + body.size * 0.5;
        // Keep low floor-level loose bodies above FLOOR_COVER so fit_where
        // never treats them as flat rugs to spawn over.
        if min.y <= Solid::FLOOR_COVER && max.y <= Solid::FLOOR_COVER {
            max.y = Solid::FLOOR_COVER + 0.005;
        }
        Solid {
            movable: true,
            ..Solid::new((min + max) * 0.5, max - min)
        }
    }
    fn hit_fraction(&self, start: Vec3, end: Vec3, sight: bool) -> Option<f32> {
        if let Some(custom) = &self.custom {
            return custom.hit_fraction(self.pose, start, end, sight);
        }
        let local = self.pose.inverse();
        Solid::new(Vec3::ZERO, self.size)
            .hit_fraction(local.transform_point3(start), local.transform_point3(end))
    }
    fn spawn(engine: &Physics, p: &Prop, height: Option<f32>, solids: &[Solid]) -> Option<Self> {
        if p.loose.is_some() {
            let (id, pose, size, custom) = loose::CustomBody::spawn(engine, p, solids)?;
            return Some(Self {
                id,
                prop: p.clone(),
                size,
                pose,
                persistent: false,
                custom: Some(custom),
            });
        }
        let center = xz(p.at(), height.unwrap_or(1.45));
        let size = if p.asset == "gift" {
            vec3(0.62, 0.50, 0.58)
        } else {
            let form = dream_scenery::form("suitcase", p.variant(1) % 6).unwrap();
            vec3(form.width, form.solid_height, form.depth)
        };
        let id = engine.cuboid(center, size, true);
        Some(Self {
            id,
            prop: p.clone(),
            size,
            pose: at(center, 0.),
            persistent: height.is_some(),
            custom: None,
        })
    }
}
pub struct Dynamics {
    engine: Physics,
    fixed: Vec<i32>,
    characters: characters::CharacterProxies,
    grip: Option<carry::Grip>,
    /// The last body to leave the player's hands, and when.
    pub(crate) thrown: Option<(i32, f32)>,
    pub stands: Vec<Stand>,
    pub bodies: Vec<Loose>,
    custom_loose: usize,
    impacts: ImpactLog,
    service_contacts: ServiceContactLog,
    pub fire: Fire,
    pub flight: crate::flight::Flight,
    pub snow: crate::precipitation::Snowpack,
    pub sparks: crate::sparks::Sparks,
    gravity: f32,
}
impl Dynamics {
    pub fn new(hotel: &Hotel) -> Self {
        let engine = Physics::new();
        Self::build(hotel, engine)
    }
    pub fn inner(&self, hotel: &Hotel, depth: dream_layers::Depth) -> Self {
        Self::build(hotel, self.engine.layer(depth as i32))
    }
    fn build(hotel: &Hotel, engine: Physics) -> Self {
        let bodies = [(2.75, 5.45, 0.26), (3.4, 5.58, 0.26), (3.05, 5.55, 0.79)]
            .into_iter()
            .filter(|_| hotel.bounds.is_none())
            .filter_map(|(x, z, h)| Loose::spawn(&engine, &Prop::new("gift", x, z), Some(h), &[]))
            .collect();
        let mut s = Self {
            engine,
            fixed: vec![],
            characters: Default::default(),
            grip: None,
            thrown: None,
            stands: vec![],
            bodies,
            custom_loose: 0,
            impacts: Default::default(),
            service_contacts: Default::default(),
            fire: Fire::new(),
            flight: Default::default(),
            snow: Default::default(),
            sparks: Default::default(),
            gravity: hotel.gravity,
        };
        s.apply(hotel, &[]).expect("validated initial scene");
        s
    }
    fn fixed_body(&self, s: Solid) -> i32 {
        if s.radius > 0. {
            self.engine.cylinder(s.center, s.size.y * 0.5, s.radius)
        } else {
            self.engine.cuboid(s.center, s.size, false)
        }
    }

    /// A blast changes only fixed geometry. Replacing every static body
    /// between successive shots exhausts Jolt's deferred broadphase nodes
    /// before its next step. Preserve matching handles, including duplicates.
    fn recut(&mut self, old: &[Solid], new: &[Solid]) {
        let key = |s: &Solid| {
            (
                s.center.to_array().map(f32::to_bits),
                s.size.to_array().map(f32::to_bits),
                s.radius.to_bits(),
            )
        };
        debug_assert_eq!(old.len(), self.fixed.len());
        let mut existing = std::collections::BTreeMap::<_, Vec<i32>>::new();
        for (s, id) in old.iter().zip(self.fixed.drain(..)) {
            existing.entry(key(s)).or_default().push(id);
        }
        let keep = new
            .iter()
            .map(|s| existing.get_mut(&key(s)).and_then(Vec::pop))
            .collect::<Vec<_>>();
        for id in existing.into_values().flatten() {
            self.engine.remove(id);
        }
        for (s, id) in new.iter().zip(keep) {
            self.fixed.push(id.unwrap_or_else(|| self.fixed_body(*s)));
        }
    }

    pub(crate) fn move_fixed(&mut self, index: usize, s: Solid) {
        self.engine.remove(self.fixed[index]);
        self.fixed[index] = self.fixed_body(s);
    }

    pub fn apply(&mut self, h: &Hotel, old: &[Solid]) -> Result<()> {
        // Stage any fallible changes before touching the existing room. A
        // rejected hull must not leave an invisible prop in the recipe or
        // discard another object's pose. No physics step runs in between.
        let mut pending: Vec<_> = h.loose.iter().collect();
        let mut keep = Vec::with_capacity(self.bodies.len());
        for body in &self.bodies {
            let next = if body.persistent {
                None
            } else if let Some(i) = pending.iter().position(|p| p.same_rigid_body(&body.prop)) {
                let p = pending.swap_remove(i);
                let paint = if p.finish != body.prop.finish {
                    body.custom
                        .as_ref()
                        .map(|c| c.repaint(&body.prop, p))
                        .transpose()?
                } else {
                    None
                };
                Some((p, paint))
            } else {
                None
            };
            keep.push(next);
        }
        let mut new_bodies: Vec<Loose> = Vec::with_capacity(pending.len());
        for p in pending {
            let Some(body) = Loose::spawn(&self.engine, p, None, &h.solids) else {
                for b in new_bodies {
                    self.engine.remove(b.id);
                }
                anyhow::bail!("Could not create a physics body for {}.", p.name());
            };
            new_bodies.push(body);
        }
        self.fire.surfaces(h);
        self.recut(old, &h.solids);
        let engine = &self.engine;
        self.engine.gravity(h.gravity);
        self.gravity = h.gravity;
        let mut old = std::mem::take(&mut self.stands);
        for p in &h.stands {
            let actor = if let Some(i) = old.iter().position(|s| s.prop.same_body(p)) {
                old.swap_remove(i)
            } else {
                Stand::new(engine, p)
            };
            self.stands.push(actor);
        }
        for stand in old {
            stand.remove(engine);
        }
        let impacts = &mut self.impacts;
        let service_contacts = &mut self.service_contacts;
        let mut slots = keep.into_iter();
        self.bodies.retain_mut(|body| {
            let next = slots.next().unwrap();
            if body.persistent {
                return true;
            }
            let Some((prop, paint)) = next else {
                if body.custom.is_some() {
                    impacts.invalidate_handle(body.id);
                }
                service_contacts.invalidate_body(body.id);
                engine.remove(body.id);
                return false;
            };
            if let (Some(custom), Some(paint)) = (&mut body.custom, paint) {
                custom.apply_repaint(paint);
            }
            body.prop.finish.clone_from(&prop.finish);
            true
        });
        self.bodies.extend(new_bodies);
        if self
            .grip
            .is_some_and(|grip| !self.bodies.iter().any(|b| b.id == grip.id))
        {
            self.grip = None;
        }
        if self
            .thrown
            .is_some_and(|(id, _)| !self.bodies.iter().any(|b| b.id == id))
        {
            self.thrown = None;
        }
        self.custom_loose = self.bodies.iter().filter(|b| b.custom.is_some()).count();
        self.engine.clear_contacts();
        Ok(())
    }
    /// Moving bodies are absent from the static navigation mesh. Test
    /// their actual oriented Jolt boxes in body space on the shutter tick.
    pub fn clear_ray(&self, start: Vec3, end: Vec3) -> bool {
        self.bodies
            .iter()
            .all(|body| body.hit_fraction(start, end, true).is_none())
    }
    /// Live center of an editable body. The permanent gifts have no recipe.
    pub(crate) fn location(&self, prop: &Prop) -> Option<Vec3> {
        self.bodies
            .iter()
            .find(|b| !b.persistent && b.prop.same_rigid_body(prop))
            .map(Loose::center)
    }
    pub(crate) fn loose_hit(&self, start: Vec3, end: Vec3) -> Option<(f32, Option<&Prop>)> {
        self.bodies
            .iter()
            .filter_map(|body| {
                let t = body.hit_fraction(start, end, false)?;
                Some((t, (!body.persistent).then_some(&body.prop)))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }
    pub(crate) fn stand_at(&self, anchor: &BodyAnchor) -> Option<&Stand> {
        self.stands.iter().find(|s| s.key == anchor.key)
    }
    pub(crate) fn body_prop(&self, anchor: &BodyAnchor) -> Option<&Prop> {
        self.stand_at(anchor).map(|s| &s.prop).or_else(|| {
            self.bodies
                .iter()
                .find(|b| b.id == anchor.key && !b.persistent)
                .map(|b| &b.prop)
        })
    }
    pub(crate) fn strike(&self, anchor: &BodyAnchor, impulse: Vec3) -> bool {
        let Some(body) = self.bodies.iter().find(|b| b.id == anchor.key) else {
            return false;
        };
        let impulse = match &body.custom {
            Some(c) => c.impulse_scale(impulse),
            None => impulse,
        };
        self.surface_at(anchor)
            .is_some_and(|(point, _)| self.engine.impulse(anchor.key, impulse, point))
    }
    pub fn routes(&self, h: &Hotel) -> Result<Routes> {
        let mut solids = h.solids.clone();
        solids.extend(
            self.stands
                .iter()
                .filter(|s| s.upright)
                .map(|s| Stand::solid(s.prop.at())),
        );
        Ok(Routes::linked(solids, &self.fire.hot, h.bounds, &h.portals)?.with_stairs(&h.stairs))
    }
    pub fn tip(&mut self, p: Vec2, direction: Option<Vec2>, gravity: f32) -> bool {
        let Some(s) = self.stands.iter_mut().filter(|s| s.upright).min_by(|a, b| {
            p.distance_squared(a.prop.at())
                .total_cmp(&p.distance_squared(b.prop.at()))
        }) else {
            return false;
        };
        let dir = direction.unwrap_or_else(|| vec2(if s.prop.x < 0. { 1. } else { -1. }, 0.))
            * if gravity > 0. { gravity.sqrt() } else { 1. };
        let id = self.engine.tip(s.prop.at(), dir);
        if id < 0 {
            return false;
        }
        self.engine.remove(s.handle);
        s.handle = id;
        s.upright = false;
        true
    }
    pub fn bump(&mut self, p: Vec2, v: Vec2, dt: f32, g: f32) -> bool {
        if v.length() <= 4. {
            return false;
        }
        let dir = v.normalize();
        let stand = self
            .stands
            .iter()
            .filter(|s| s.upright)
            .map(|s| s.prop.at())
            .find(|q| {
                let d = *q - p;
                let along = d.dot(dir);
                along > 0. && along <= 0.535 + v.length() * dt && (d - dir * along).length() < 0.37
            });
        stand.is_some_and(|q| self.tip(q, Some(dir), g))
    }
    pub fn restore(&mut self, mut can_place: impl FnMut(Vec2) -> bool) -> bool {
        let mut changed = false;
        for s in &mut self.stands {
            if s.upright || !can_place(s.prop.at()) {
                continue;
            }
            let replacement = Stand::new(&self.engine, &s.prop);
            std::mem::replace(s, replacement).remove(&self.engine);
            changed = true;
        }
        if changed {
            self.engine.clear_contacts();
            self.impacts.clear();
            self.service_contacts.clear();
        }
        changed
    }
    pub(crate) fn push_service_contact(
        &mut self,
        time: f32,
        body_id: Option<i32>,
        pos: Vec3,
        shatter: bool,
    ) {
        self.service_contacts.push(time, body_id, pos, shatter);
    }
    pub(crate) fn service_contact_serial(&self) -> u64 {
        self.service_contacts.serial
    }
    pub(crate) fn service_contacts_since(
        &self,
        cursor: u64,
    ) -> impl Iterator<Item = ServiceContact> + '_ {
        self.service_contacts.since(cursor)
    }
    pub(crate) fn impact_serial(&self) -> u64 {
        self.impacts.serial
    }
    pub(crate) fn impacts_since(&self, cursor: u64) -> impl Iterator<Item = LooseImpact> + '_ {
        self.impacts.since(cursor)
    }
    fn collect_impacts(&mut self, time: f32) {
        let mut raw = [PhysicsContact::default(); 24];
        let n = self.engine.take_contacts(&mut raw);
        if n == 0 {
            return;
        }
        for c in &raw[..n] {
            let Some(body) = self.bodies.iter().find(|b| b.id == c.handle_a) else {
                continue;
            };
            let (material, damped, effective_mass) = match (&body.custom, c.kind_b) {
                (Some(a), CONTACT_KIND_LOOSE) => {
                    let Some(b) = self
                        .bodies
                        .iter()
                        .find(|b| b.id == c.handle_b)
                        .and_then(|b| b.custom.as_ref())
                    else {
                        continue;
                    };
                    (
                        a.acoustic.combine(b.acoustic),
                        a.damped && b.damped,
                        (a.mass * b.mass) / (a.mass + b.mass).max(1e-4),
                    )
                }
                (Some(a), kind) => (a.acoustic, a.damped || kind == CONTACT_KIND_ACTOR, a.mass),
                // A wrapped gift is heard only by whoever it lands on.
                (None, CONTACT_KIND_ACTOR) => (Default::default(), true, body.geometry().3),
                (None, _) => continue,
            };
            let pos = Vec3::from(c.pos);
            if !pos.is_finite() || !c.normal_speed.is_finite() || !c.impulse.is_finite() {
                continue;
            }
            self.impacts.push(LooseImpact {
                serial: 0,
                time,
                handle_a: c.handle_a,
                handle_b: c.handle_b,
                kind_b: c.kind_b,
                persisted: c.persisted != 0,
                material,
                damped,
                pos,
                normal_speed: c.normal_speed,
                impulse: c.impulse,
                effective_mass,
            });
        }
    }
    pub fn extinguish(&mut self) -> bool {
        let mut changed = self.fire.burning();
        self.fire.extinguish();
        for s in &mut self.stands {
            if !s.upright && s.life > 0. {
                s.life = 0.;
                changed = true;
            }
        }
        changed
    }
    #[cfg(test)]
    pub(crate) fn body_velocity(&self, id: i32) -> (Vec3, Vec3) {
        self.engine.velocity(id)
    }
    #[cfg(test)]
    pub fn step(&mut self, p: Vec2, feet: f32, dt: f32, time: f32) {
        self.step_with_player(p, feet, 1.78, false, dt, time);
    }
    pub(crate) fn step_with_player(
        &mut self,
        p: Vec2,
        feet: f32,
        player_height: f32,
        player_teleport: bool,
        dt: f32,
        time: f32,
    ) {
        self.engine
            .step_ex(dt, p, feet, player_height, player_teleport);
        for b in &mut self.bodies {
            b.pose = self.engine.pose(b.id);
        }
        if self
            .thrown
            .is_some_and(|(_, at)| time - at >= crate::game::regard::BLAME)
        {
            self.thrown = None;
        }
        if self.custom_loose > 0 || self.thrown.is_some() {
            self.collect_impacts(time);
        }
        for s in &mut self.stands {
            s.step(&self.engine, &mut self.fire, dt);
        }
        self.fire.step(dt, time);
        self.sparks.step(dt, self.gravity, &self.fire.hot);
    }
    pub fn draw(&self, b: &mut Batch, points: &mut Vec<LightPoint>, time: f32) {
        for stand in &self.stands {
            stand.draw(b, points);
        }
        for item in &self.bodies {
            if let Some(custom) = &item.custom {
                custom.draw(item.pose, b);
                continue;
            }
            let gift_box = item.prop.asset == "gift";
            let m = item.pose * Mat4::from_translation(-Vec3::Y * item.size.y * 0.5);
            let id = item.prop.variant(1);
            if gift_box {
                gift(b, m, id);
            } else {
                luggage(b, m, id);
            }
            b.shade(xz(item.pose.w_axis.truncate().xz(), 0.023), 0.95, 0.84);
        }
        self.fire.draw(b, points, time);
        points.extend_from_slice(self.sparks.points());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{Dream, Mood, PLACES};
    #[test]
    fn detour_and_real_falling_wicks() {
        let d = Dream::new(1737324);
        let mut w = Mood::new(&d);
        let h = Hotel::new(&d, &w);
        let mut world = Dynamics::new(&h);
        let nav = world.routes(&h).unwrap();
        let p = vec2(0., 7.5);
        for (label, q) in PLACES {
            assert!(nav.route(p, q).is_some(), "{label}");
        }
        assert!(nav.route(p, vec2(0., 13.)).unwrap().len() > 1);
        assert!(world.tip(p, None, 1.));
        let mut hit = false;
        for f in 0..360 {
            world.step(p, 0., 1. / 60., f as f32 / 60.);
            hit |= world.fire.burning();
        }
        let fallen = world.stands.iter().find(|s| !s.upright).unwrap();
        println!(
            "{} tapers, burning {}, {:.2} square metres",
            fallen.pieces.len(),
            hit,
            world.fire.damaged()
        );
        assert_eq!(fallen.pieces.len(), 5);
        assert!(hit);
        assert!(world.restore(|_| true));
        w.cuts.push(crate::data::Cut {
            x: 0.,
            y: 1.,
            radius: 1.15,
        });
        let open = Hotel::new(&d, &w);
        world.extinguish();
        world.apply(&open, &h.solids).unwrap();
        assert_eq!(
            world
                .routes(&open)
                .unwrap()
                .route(p, vec2(0., 13.))
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn impact_log_handles_ring_overflow_clear_and_handle_invalidation() {
        let mut log = ImpactLog::default();
        let make = |handle_a: i32, handle_b: i32, kind_b: u8| LooseImpact {
            handle_a,
            handle_b,
            kind_b,
            ..Default::default()
        };
        for i in 0..70_i32 {
            log.push(make(i, -1, 0));
        }
        assert_eq!(log.serial, 70);
        // Overflow > 2 * IMPACT_CAP must still return the 32 most recent entries in order.
        let recent: Vec<u64> = log.since(0).map(|x| x.serial).collect();
        let expected: Vec<u64> = (39..=70).collect();
        assert_eq!(recent, expected);
        // Cursor ahead of serial (e.g. world reset) returns empty instead of wrapping.
        assert_eq!(log.since(99).count(), 0);
        // Invalidating a removed custom body drops both handle_a and loose handle_b entries.
        log.push(make(200, 201, CONTACT_KIND_LOOSE));
        log.push(make(202, 200, CONTACT_KIND_LOOSE));
        log.push(make(203, 200, 0));
        log.invalidate_handle(200);
        let kept: Vec<i32> = log.since(70).map(|x| x.handle_a).collect();
        assert_eq!(kept, vec![203]);
        // Clear hides old entries while preserving monotonic serials.
        log.clear();
        assert_eq!(log.since(0).count(), 0);
        log.push(make(300, -1, 0));
        let after_clear: Vec<(u64, i32)> = log.since(0).map(|x| (x.serial, x.handle_a)).collect();
        assert_eq!(after_clear, vec![(74, 300)]);
    }
}
