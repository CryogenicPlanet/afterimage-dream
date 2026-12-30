//! Jolt owns all falling objects. Rebuilding an opening or deleting a prop
//! cannot reset the position or velocity of an unrelated loose body.
use crate::{
    data::{Prop, xz},
    fire::Fire,
    geometry::*,
    hotel::{Hotel, gift, luggage},
    native::Physics,
    navigation::{Routes, Solid},
    stage::LightPoint,
};
use anyhow::Result;
use glam::{Mat4, Vec2, Vec3, Vec3Swizzles, vec2, vec3};

#[derive(Clone)]
pub struct Piece {
    id: i32,
    pose: Mat4,
    height: f32,
}
pub struct Stand {
    pub prop: Prop,
    pub upright: bool,
    pub pose: Mat4,
    pub pieces: Vec<Piece>,
    handle: i32,
    life: f32,
}
impl Stand {
    pub fn solid(p: Vec2) -> Solid {
        let size = dream_scenery::form("candelabra", 0).unwrap();
        Solid::base(p.x, p.y, size.width, size.solid_height, size.depth)
    }
    fn new(engine: &Physics, p: &Prop) -> Self {
        let shape = Self::solid(p.at());
        Self {
            prop: p.clone(),
            upright: true,
            pose: at(xz(p.at(), 0.), 0.),
            pieces: vec![],
            handle: engine.cuboid(shape.center, shape.size, false),
            life: 12.,
        }
    }
    fn remove(self, engine: &Physics) {
        engine.remove(self.handle);
        for c in self.pieces {
            engine.remove(c.id);
        }
    }
    fn step(&mut self, engine: &Physics, fire: &mut Fire, dt: f32) {
        if self.upright {
            return;
        }
        self.pose = engine.pose(self.handle);
        if self.pose.y_axis.y < 0.68 && self.pieces.is_empty() {
            for i in 0..5 {
                let [x, y, z, height] = dream_scenery::wick(i).unwrap();
                let point = self.pose.transform_point3(vec3(x, y - height * 0.5, z));
                let id = engine.detach(self.handle, point, 0.031, height * 0.5);
                if id >= 0 {
                    self.pieces.push(Piece {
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
            for j in 0..5 {
                let [x, y, z, _] = dream_scenery::wick(j).unwrap();
                let tip = self.pose.transform_point3(vec3(x, y + 0.037, z));
                points.push(LightPoint::new(tip, vec3(0.34, 0.128, 0.055), 0.257));
            }
        } else {
            b.asset("stand", 1, self.pose);
            for piece in &self.pieces {
                let h = piece.height;
                b.put(
                    Shape::Cylinder,
                    piece.pose * Mat4::from_scale(vec3(0.031, h, 0.031)),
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
    id: i32,
    prop: Prop,
    size: Vec3,
    pub pose: Mat4,
    persistent: bool,
}
impl Loose {
    fn hit_fraction(&self, start: Vec3, end: Vec3) -> Option<f32> {
        let local = self.pose.inverse();
        Solid::new(Vec3::ZERO, self.size)
            .hit_fraction(local.transform_point3(start), local.transform_point3(end))
    }
    fn spawn(engine: &Physics, p: &Prop, height: Option<f32>) -> Self {
        let center = xz(p.at(), height.unwrap_or(1.45));
        let size = if p.asset == "gift" {
            vec3(0.62, 0.50, 0.58)
        } else {
            let form = dream_scenery::form("suitcase", p.variant(1) % 6).unwrap();
            vec3(form.width, form.solid_height, form.depth)
        };
        let id = engine.cuboid(center, size, true);
        Self {
            id,
            prop: p.clone(),
            size,
            pose: at(center, 0.),
            persistent: height.is_some(),
        }
    }
}
pub struct Dynamics {
    engine: Physics,
    fixed: Vec<i32>,
    pub stands: Vec<Stand>,
    pub bodies: Vec<Loose>,
    pub fire: Fire,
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
            .map(|(x, z, h)| Loose::spawn(&engine, &Prop::new("gift", x, z), Some(h)))
            .collect();
        let mut s = Self {
            engine,
            fixed: vec![],
            stands: vec![],
            bodies,
            fire: Fire::new(),
            sparks: Default::default(),
            gravity: hotel.gravity,
        };
        s.apply(hotel);
        s
    }
    pub fn apply(&mut self, h: &Hotel) {
        self.fire.surfaces(h);
        let engine = &self.engine;
        for id in self.fixed.drain(..) {
            engine.remove(id);
        }
        for s in &h.solids {
            self.fixed.push(engine.cuboid(s.center, s.size, false));
        }
        self.engine.gravity(h.gravity);
        self.gravity = h.gravity;
        let mut old = std::mem::take(&mut self.stands);
        for p in &h.stands {
            let actor = if let Some(i) = old.iter().position(|s| s.prop == *p) {
                old.swap_remove(i)
            } else {
                Stand::new(engine, p)
            };
            self.stands.push(actor);
        }
        for stand in old {
            stand.remove(engine);
        }
        let mut pending = h.loose.clone();
        self.bodies.retain(|b| {
            if b.persistent {
                return true;
            }
            if let Some(i) = pending.iter().position(|p| p == &b.prop) {
                pending.swap_remove(i);
                true
            } else {
                engine.remove(b.id);
                false
            }
        });
        self.bodies
            .extend(pending.iter().map(|p| Loose::spawn(engine, p, None)));
    }
    /// Moving bodies are absent from the static navigation mesh. Test
    /// their actual oriented Jolt boxes in body space on the shutter tick.
    pub fn clear_ray(&self, start: Vec3, end: Vec3) -> bool {
        self.bodies
            .iter()
            .all(|body| body.hit_fraction(start, end).is_none())
    }
    /// Pick the live pose but return the recipe coordinates the prop tools
    /// use. The permanent gift pile blocks the ray without being editable.
    pub(crate) fn loose_hit(&self, start: Vec3, end: Vec3) -> Option<(f32, Option<&Prop>)> {
        self.bodies
            .iter()
            .filter_map(|body| {
                let t = body.hit_fraction(start, end)?;
                Some((t, (!body.persistent).then_some(&body.prop)))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }
    pub fn routes(&self, h: &Hotel) -> Result<Routes> {
        let mut solids = h.solids.clone();
        solids.extend(
            self.stands
                .iter()
                .filter(|s| s.upright)
                .map(|s| Stand::solid(s.prop.at())),
        );
        Routes::linked(solids, &self.fire.hot, h.bounds, &h.portals)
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
        changed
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
    pub fn step(&mut self, p: Vec2, feet: f32, dt: f32, time: f32) {
        self.engine.step(dt, p, feet);
        for b in &mut self.bodies {
            b.pose = self.engine.pose(b.id);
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
        world.apply(&open);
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
}
