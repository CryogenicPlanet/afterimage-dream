//! Physical contact uses the nearest visible face, separate from the more
//! forgiving silhouettes used to select a whole fixture in conversation.
//! Rays and swept motion share these tests in intrinsic world coordinates.
use crate::{
    data::{Prop, heading, xz},
    dynamics::BodyAnchor,
    game::Game,
    hotel::{SurfaceHit, SurfaceOwner},
    persona::Aim,
    transit::sight::FleetAnchor,
};
use dream_scenery::vista::ExteriorAnchor;
use glam::{Mat4, Vec3};
use serde_json::{Value, json};

#[derive(Clone, Debug)]
pub(crate) enum Surface {
    Room(SurfaceHit),
    Vehicle(FleetAnchor),
    Outside(ExteriorAnchor),
    Barrier,
}
#[derive(Clone, Debug)]
pub(crate) enum Hit {
    Guest(usize),
    Body(BodyAnchor),
    Surface(Surface),
    Air,
}
#[derive(Clone, Debug)]
pub(crate) struct Sight {
    pub direction: Vec3,
    pub contact: Hit,
    pub at: Vec3,
    pub normal: Vec3,
}

impl Sight {
    // The walkable floor can end before the layer's physical surfaces.
    pub(crate) fn surface_point(&self) -> Option<Vec3> {
        matches!(
            self.contact,
            Hit::Body(_)
                | Hit::Surface(Surface::Room(_) | Surface::Vehicle(_) | Surface::Outside(_))
        )
        .then_some(self.at)
    }

    pub(crate) fn prop<'a>(&self, g: &'a Game) -> Option<&'a Prop> {
        match &self.contact {
            Hit::Body(b) => {
                // A live control can change state without replacing its Jolt body.
                let body = g.world.body_prop(b)?;
                g.mood
                    .props
                    .iter()
                    .find(|p| std::sync::Arc::ptr_eq(&p.instance, &body.instance))
            }
            Hit::Surface(Surface::Vehicle(a)) => g.mood.props.get(g.fleet.parent_slot(a)?),
            Hit::Surface(Surface::Room(SurfaceHit {
                owner: SurfaceOwner::Prop(i),
                ..
            })) => g.mood.props.get(*i),
            _ => None,
        }
    }
    pub(crate) fn brief(&self, g: &Game, uses: u32) -> Value {
        let v = |p: Vec3| json!({"x":p.x, "y":p.y, "z":p.z});
        let mut hit = v(self.at);
        hit["direction"] = v(self.direction);
        hit["normal"] = v(self.normal);
        hit["who"] = Value::Null;
        hit["uses"] = json!(uses);
        hit["contact"] = json!(!matches!(self.contact, Hit::Air));
        if let Some(p) = self.prop(g) {
            let coord = |v: f32| v.to_string().parse::<serde_json::Number>().unwrap();
            let (x, z) = g.world.location(p).map_or((p.x, p.z), |at| (at.x, at.z));
            hit["aimedProp"] = json!({"name":p.name(),"x":coord(x),"z":coord(z)});
        }
        hit["kind"] = Value::from(match &self.contact {
            Hit::Guest(i) => {
                hit["who"] = json!(crate::life::actor_name(*i));
                "guest"
            }
            Hit::Body(_) => "body",
            Hit::Surface(Surface::Room(h)) => {
                if let SurfaceOwner::Fixture(i) = h.owner
                    && let Some(f) = g.hotel.fixtures.all.get(i)
                {
                    hit["aimedFixture"] = json!(f.id);
                }
                "room"
            }
            Hit::Surface(Surface::Vehicle(_)) => "motion",
            Hit::Surface(Surface::Outside(a)) => {
                if let Some((kind, key)) = a.parcel() {
                    hit["aimedOutside"] = json!(format!("{kind}.{key}"));
                } else if let Some((name, index)) = a.landmark() {
                    hit["aimedLandmark"] = json!({"name":name,"index":index});
                }
                if a.water() { "water" } else { "outside" }
            }
            Hit::Surface(Surface::Barrier) => "barrier",
            Hit::Air => "air",
        });
        hit
    }
}

/// An optical path can run through more than one doorway. Keep the rigid
/// transform back to the original chart, so convergence never aims at a
/// remote physical coordinate through the intervening walls.
#[derive(Default)]
struct Course {
    map: Mat4,
    doors: usize,
    end: Vec3,
    direction: Vec3,
}

impl Course {
    fn travel(&mut self, game: &Game, start: Vec3, end: Vec3) -> Option<Sight> {
        let mut a = self.map.transform_point3(start);
        self.end = self.map.transform_point3(end);
        loop {
            let seam = crate::portal::nearest(&game.mood.environment.portals, a, self.end, 0., 0.);
            let chord = seam.map_or(self.end, |(_, c)| c.at) - a;
            self.direction = chord.normalize_or_zero();
            if let Some(hit) = game.raycast(a, self.direction, chord.length(), true) {
                return Some(hit);
            }
            let (link, crossing) = seam?;
            if self.doors >= crate::portal::MAX_PAIRS {
                // A repeating corridor can cycle. Stop at its next seam
                // without inventing a surface or hitting the room behind it.
                self.end = crossing.at;
                return Some(self.miss());
            }
            self.doors += 1;
            self.map = link.map * self.map;
            a = crossing.out;
            self.end = crossing.end;
        }
    }

    fn miss(&self) -> Sight {
        Sight {
            at: self.end,
            direction: self.direction,
            normal: Vec3::ZERO,
            contact: Hit::Air,
        }
    }
}

impl Game {
    pub(crate) fn sightline(&self, limit: f32) -> Sight {
        self.aimed_chart(limit).0
    }

    /// Physical hit and its apparent position in the shooter's chart.
    pub(crate) fn aimed_contact(&self, limit: f32) -> (Sight, Vec3) {
        let (hit, chart) = self.aimed_chart(limit);
        let apparent = chart.inverse().transform_point3(hit.at);
        (hit, apparent)
    }

    /// Accumulated rigid map from camera space into the world at contact.
    pub(crate) fn aimed_chart(&self, limit: f32) -> (Sight, Mat4) {
        let camera = self.player_camera();
        let mut path = Course {
            end: xz(camera.p, camera.eye),
            ..Course::default()
        };
        let detached = self.excursion.as_ref().is_some_and(|e| e.detached());
        let hit = Aim::trace(self, camera, limit, |a, d, length| {
            if detached {
                path.end = a + d * length;
                path.direction = d;
                return None;
            }
            path.travel(self, a, a + d * length)
        })
        .unwrap_or_else(|| path.miss());
        (hit, path.map)
    }

    /// The end of a held tool can already be through a doorway, or tucked
    /// behind cover. Stop at the first surface swept by the held barrel.
    fn to_tip(&self, eye: Vec3, tip: Vec3) -> (Course, Option<Sight>) {
        let mut path = Course::default();
        let contact = path.travel(self, eye, tip);
        (path, contact)
    }

    pub(crate) fn muzzle_path(
        &self,
        eye: Vec3,
        tip: Vec3,
        aim: Vec3,
    ) -> (Vec3, Vec3, Option<Sight>) {
        let (path, contact) = self.to_tip(eye, tip);
        (
            contact.as_ref().map_or(path.end, |hit| hit.at),
            path.map.transform_point3(aim),
            contact,
        )
    }

    /// A reticle designates a point, not a right to hit the selected
    /// object. Recast from the real muzzle and follow that path to contact.
    pub(crate) fn fire_line(&self, tip: Vec3, range: f32) -> Sight {
        let beam = self
            .equipment
            .device
            .as_ref()
            .is_some_and(|d| d.beam.is_some());
        self.held_line(tip, range, beam).0
    }

    /// The second result is the optical endpoint before crossing any
    /// portals. A blocked hand has no visible cone past the blocker.
    pub(crate) fn held_line(&self, tip: Vec3, range: f32, beam: bool) -> (Sight, Option<Vec3>) {
        let cam = self.player_camera();
        let eye = xz(cam.p, cam.eye);
        let detached = self.excursion.as_ref().is_some_and(|e| e.detached());
        // A beam measures its range from the emitter. The reticle must be
        // able to see past the hand even for a very short cone.
        let sight_range = if beam && !detached {
            range + eye.distance(tip)
        } else {
            range
        };
        let (reticle, target) = self.aimed_contact(sight_range);
        if detached {
            return (reticle, Some(target));
        }
        let forward = -cam.lens().z_axis.truncate();
        let depth = (target - tip).dot(forward);
        let target = if beam && depth < 0.32 {
            // When the reticle crosses a silhouette right beside the lens,
            // ease back to parallel rays instead of whipping through 90°.
            let t = (depth / 0.32).max(0.);
            (tip + forward * 0.32).lerp(target, t * t * (3. - 2. * t))
        } else if depth > 0.01 {
            target
        } else {
            tip + forward * range
        };
        let (hand, blocked) = self.to_tip(eye, tip);
        if let Some(hit) = blocked {
            return (hit, None);
        }
        let origin = hand.end;
        let aim = hand.map.transform_point3(target);
        let bend = self.bend();
        let p = bend.point(origin);
        let delta = bend.point(aim) - p;
        let mut path = Course {
            end: origin,
            ..Course::default()
        };
        let Some(dir) = delta.try_normalize() else {
            return (path.miss(), None);
        };
        // Extending past a grazed contact matters when the two rays pass
        // on opposite sides of a silhouette.
        let remaining = if beam {
            range
        } else {
            (range - eye.distance(tip)).max(delta.length().min(range)) + 0.001
        };
        let hit = Aim::trace_world(self, p, dir, remaining, |a, d, length| {
            path.travel(self, a, a + d * length)
        })
        .unwrap_or_else(|| path.miss());
        let apparent = beam.then(|| (path.map * hand.map).inverse().transform_point3(hit.at));
        (hit, apparent)
    }

    /// Small pieces use the same portal and occlusion tests as a shot.
    /// Apply the map to velocity and orientation as well as position.
    pub(crate) fn travel_fragment(
        &self,
        start: Vec3,
        end: Vec3,
    ) -> (glam::Quat, Vec3, Option<Sight>) {
        let mut path = Course::default();
        let contact = path.travel(self, start, end);
        (glam::Quat::from_mat4(&path.map), path.end, contact)
    }

    pub(crate) fn raycast(
        &self,
        eye: Vec3,
        unit: Vec3,
        length: f32,
        people: bool,
    ) -> Option<Sight> {
        self.raycast_except_body(eye, unit, length, people, None)
    }

    pub(crate) fn raycast_except_body(
        &self,
        eye: Vec3,
        unit: Vec3,
        length: f32,
        people: bool,
        removed: Option<i32>,
    ) -> Option<Sight> {
        if !length.is_finite() || length <= 0. || !eye.is_finite() || !unit.is_normalized() {
            return None;
        }
        let mut dist = length;
        let mut contact = Hit::Air;
        let mut normal = -unit;
        if let Some(h) = self.hotel.surface_hit(eye, unit, dist) {
            dist = h.distance;
            normal = h.normal;
            contact = Hit::Surface(Surface::Room(h));
        }
        if let Some(h) = self.hotel.control_glass(&self.mood.props, eye, unit, dist) {
            dist = h.distance;
            normal = h.normal;
            contact = Hit::Surface(Surface::Room(h));
        }
        if let Some((d, n, a)) = self.world.surface_hit_except(eye, unit, dist, removed) {
            dist = d;
            normal = n;
            contact = Hit::Body(a);
        }
        if let Some((d, n, a)) = self.fleet.surface_hit(eye, unit, dist) {
            dist = d;
            normal = n;
            contact = Hit::Surface(Surface::Vehicle(a));
        }
        if self.hotel.bounds.is_none()
            && let Some((d, n, a)) = self.exterior_hit(eye, unit, dist)
        {
            dist = d;
            normal = n;
            contact = Hit::Surface(Surface::Outside(a));
        }
        // The movement mesh deliberately encloses some empty space around
        // rotated walls and furniture. Only extra, invisible boundaries
        // without a model should stop a contact before the visible face.
        let fixed =
            self.hotel.solids.len() + self.world.stands.iter().filter(|s| s.upright).count();
        for s in self.nav.solids.iter().skip(fixed) {
            if let Some(t) = s.hit_fraction(eye, eye + unit * dist) {
                dist *= t;
                normal = -unit;
                contact = Hit::Surface(Surface::Barrier);
            }
        }
        if people {
            for (i, p) in self.people.iter().enumerate() {
                if !self.set.present[i] {
                    continue;
                }
                let base = xz(p.pos, p.floor - 0.44 * p.seated);
                let flat = ((p.collapse - 0.09) / 0.61).clamp(0., 1.);
                let flat = flat * flat * (3. - 2. * flat);
                let back = xz(-heading(p.yaw), 0.);
                let struck = p.strike_centers();
                for (part, (height, radius, along)) in [
                    (0.26, 0.22, -0.27),
                    (0.6, 0.23, 0.09),
                    (0.94, 0.24, 0.46),
                    (1.23, 0.25, 0.78),
                    (1.43, 0.22, 0.99),
                    (1.65, 0.152, 1.18),
                ]
                .into_iter()
                .enumerate()
                {
                    let center = struck.map_or_else(
                        || base + (Vec3::Y * height).lerp(Vec3::Y * 0.15 + back * along, flat),
                        |j| j[part],
                    );
                    let rel = center - eye;
                    let gap = radius * radius - rel.cross(unit).length_squared();
                    if gap > 0. {
                        let t = rel.dot(unit) - gap.sqrt();
                        if t >= 0. && t < dist {
                            dist = t;
                            normal = (eye + unit * t - center).normalize_or(-unit);
                            contact = Hit::Guest(i);
                        }
                    }
                }
            }
        }

        let at = eye + unit * dist;
        if !self.nav.direct(eye, at) {
            // This link leads into another coordinate chart.
            return Some(Sight {
                at: eye,
                contact: Hit::Air,
                direction: unit,
                normal: -unit,
            });
        }
        if matches!(contact, Hit::Air) {
            return None;
        }
        Some(Sight {
            at,
            contact,
            direction: unit,
            normal,
        })
    }
}
