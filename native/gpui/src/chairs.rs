//! A banquet chair rolls about a real edge, then keeps its altered pose.
//! Draws, aim anchors, navigation and the two fixed Jolt boxes move together.
use super::*;
use crate::{
    game::{DT, Game},
    navigation::Routes,
};
use glam::Vec3Swizzles;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Fall {
    // In the chair's own (+Z forward) frame. The edit survives a new yaw.
    offset: Vec2,
    skid: Vec2,
    edge: Option<Vec2>,
    down: bool,
    start: u32,
    duration: f32,
}

impl Fall {
    fn phase(self, tick: u32) -> f32 {
        (tick.saturating_sub(self.start) as f32 * DT / self.duration).min(1.)
    }

    fn pose(self, seat: Solid, t: f32) -> Mat4 {
        let travel = xz(self.offset + self.skid * t * (2. - t), 0.);
        let Some(edge) = self.edge else {
            return Mat4::from_translation(travel);
        };
        let dir = xz(edge, 0.);
        let foot = dir * (0.5 * seat.size.dot(dir.abs()));
        let angle = if self.down { 1. } else { t * (0.69 + 0.31 * t) };
        let turn = Quat::from_axis_angle(Vec3::Y.cross(dir), FRAC_PI_2 * angle);
        Mat4::from_rotation_translation(turn, foot - turn * foot + travel)
    }
}

// Slots and fixture indices are local to this hotel revision. Never save them
// across a scene edit. Only Fall is part of the fixture override and history.
#[derive(Clone, Copy)]
struct Place {
    slot: usize,
    shadow: usize,
    solid: usize,
}
#[derive(Clone, Copy)]
struct Chair {
    owner: usize,
    shape: Shape,
    place: Place,
    upper: Option<Place>,
    base: Mat4,
    upright: Mat4,
    parts: [Solid; 2],
}

#[derive(Clone, Default)]
pub(crate) struct Chairs {
    all: Vec<Chair>,
    moving: Vec<Chair>,
}

impl Chairs {
    pub(super) fn still(&self) -> bool {
        self.moving.is_empty()
    }
}

impl Chair {
    fn places(self) -> impl Iterator<Item = (Place, Mat4)> {
        std::iter::once((self.place, Mat4::IDENTITY))
            .chain(self.upper.map(|p| (p, crate::mezzanine::reflect())))
    }
    fn boxes(self, pose: Mat4) -> [Solid; 2] {
        self.parts
            .map(|b| Hotel::placed_box(pose, b.center, b.size))
    }

    fn set(self, h: &mut Hotel, pose: Mat4) {
        let f = &mut h.fixtures.all[self.owner];
        f.pos = pose.w_axis.truncate();
        f.transform = pose * self.base.inverse();
        let frame = f.transform * Mat4::from_translation(self.base.w_axis.truncate());
        h.move_surface(SurfaceOwner::Fixture(self.owner), frame);
        // Keep the soft contact on the floor, broadening under the back.
        let up = pose.y_axis.truncate();
        let center = pose.w_axis.truncate().xz() + up.xz() * 0.5;
        let size = vec2(0.94, 0.92) * up.length() + up.xz().abs() * 0.56;
        let shadow = transform(xz(center, 0.011), vec3(size.x, 1., size.y), Quat::IDENTITY);
        for (p, m) in self.places() {
            h.room.opaque.get_mut(&self.shape).unwrap()[p.slot].transform = m * pose;
            h.room.alpha.get_mut(&Shape::Plane).unwrap()[p.shadow].transform = m * shadow;
            h.solids[p.solid..p.solid + 2].copy_from_slice(&self.boxes(m * pose));
        }
    }
}

impl Hotel {
    pub(super) fn banquet_chair(&mut self, p: Vec3, seed: u32, yaw: f32, absent: bool) {
        let base = at(p, yaw);
        let owner = self.fixtures.all.len();
        self.fixture("chair", p, Access::Movable, |h| {
            if !absent {
                h.asset("chair", seed, base);
                h.room.shade(p + Vec3::Y * 0.011, 0.94, 0.92);
            }
        });
        let f = &self.fixtures.all[owner];
        if f.solids.is_empty() {
            return;
        }
        let shape = Shape::Recipe("chair", seed, 1_f32.to_bits(), false);
        let part = self.room.source(shape).unwrap();
        let chair = Chair {
            owner,
            shape,
            place: Place {
                slot: self.room.opaque[&shape].len() - 1,
                shadow: self.room.alpha[&Shape::Plane].len() - 1,
                solid: f.solids.start,
            },
            upper: None,
            base,
            upright: f.transform * base,
            parts: std::array::from_fn(|i| {
                let [x, y, z, w, h, d] = part.boxes[i];
                Solid::new(vec3(x, y, z), vec3(w, h, d))
            }),
        };
        self.chairs.all.push(chair);
        if let Some(fall) = f.patch.fall {
            chair.set(self, chair.upright * fall.pose(chair.parts[0], 1.));
        }
    }

    // The mezzanine duplicates each draw batch and the solids once, before
    // the wings are built. Keep each reflected seat paired with its original.
    pub(crate) fn mirror_chairs(&mut self) {
        for c in &mut self.chairs.all {
            c.upper = Some(Place {
                slot: c.place.slot + self.room.opaque[&c.shape].len(),
                shadow: c.place.shadow + self.room.alpha[&Shape::Plane].len(),
                solid: c.place.solid + self.solids.len(),
            });
        }
    }

    pub(crate) fn resume_chairs(&mut self, now: u32) {
        for i in 0..self.chairs.all.len() {
            let c = self.chairs.all[i];
            if let Some(k) = self.fixtures.all[c.owner].patch.fall
                && k.phase(now) < 1.
            {
                c.set(self, c.upright * k.pose(c.parts[0], k.phase(now)));
                self.chairs.moving.push(c);
            }
        }
    }
}

fn overlap(a: Solid, b: Solid) -> bool {
    ((a.center - b.center).abs() + 0.001)
        .cmplt((a.size + b.size) * 0.5)
        .all()
}

impl Game {
    fn chair_occupied(&self, b: Solid) -> bool {
        b.hits(self.camera.p, self.feet, 0.23)
            || self
                .excursion
                .as_ref()
                .is_some_and(|trip| trip.on_mezzanine() && b.hits(self.viewpoint().p, 0., 0.23))
            || self
                .people
                .iter()
                .enumerate()
                .any(|(i, a)| self.set.present[i] && b.hits(a.pos, a.floor, 0.33))
    }

    fn chair_clear(&self, c: Chair, pose: Mat4, solids: &[Solid], reserved: &[Solid]) -> bool {
        let root = self.hotel.fixtures.all[c.owner].pos;
        let [left, back, right, front] = self.hotel.bounds.unwrap_or([-23.75, -16.7, 23.75, 16.7]);
        // A round table's box already meets diagonal seats. They may move
        // out of that contact, never farther in or through to the other side.
        for (place, m) in c.places() {
            let own = place.solid..place.solid + 2;
            for b in c.boxes(m * pose) {
                let p = b.center.xz();
                let half = b.size.xz() * 0.5;
                if p.x - half.x < left
                    || p.y - half.y < back
                    || p.x + half.x > right
                    || p.y + half.y > front
                    || self.chair_occupied(b)
                    || self.fleet.blocked(p, 0.)
                    || reserved.iter().any(|&r| overlap(b, r))
                    || self
                        .hotel
                        .portals
                        .iter()
                        .flat_map(crate::portal::Pair::doors)
                        .any(|d| d.p.distance(p) < d.width * 0.5 + half.length() + 0.39)
                    || solids.iter().enumerate().any(|(j, &s)| {
                        !own.contains(&j)
                            && s.above_floor(0.)
                            && overlap(b, s)
                            && (!self.hotel.solids[own.clone()]
                                .iter()
                                .any(|&old| overlap(old, s))
                                || (root - s.center).xz().dot((b.center - root).xz()) < -0.00001)
                    })
                {
                    return false;
                }
            }
        }
        true
    }

    pub(crate) fn scatter_chairs(&mut self, source: Vec3, pressure: impl Fn(Vec3) -> f32) -> bool {
        let mut reserved = Vec::new();
        for i in 0..self.hotel.chairs.all.len() {
            let c = self.hotel.chairs.all[i];
            let f = &self.hotel.fixtures.all[c.owner];
            let old = f.patch.fall;
            if self
                .hotel
                .chairs
                .moving
                .iter()
                .any(|active| active.owner == c.owner)
                || c.upright.w_axis.y > 0.001
                || (self.mood.fixes.len() >= crate::data::FIXTURE_LIMIT
                    && !self.mood.fixes.contains_key(&f.id))
            {
                continue;
            }
            let solids = &self.hotel.solids[f.solids.clone()];
            if solids.iter().any(|&b| self.chair_occupied(b)) {
                continue;
            }
            let power = c
                .places()
                .flat_map(|(p, _)| {
                    self.hotel.solids[p.solid..p.solid + 2]
                        .iter()
                        .map(move |s| (s.center, p.slot))
                })
                .filter_map(|(at, slot)| {
                    let force = pressure(at);
                    (force > 0.1 && self.pressure_to(source, at, Some((c.shape, slot))))
                        .then_some(force)
                })
                .fold(0., f32::max);
            if power == 0. {
                continue;
            }
            let local = c.upright.inverse().transform_vector3(f.pos - source).xz();
            let dir = local.normalize_or(Vec2::NEG_Y);
            let speed = (power / f.patch.scale.unwrap_or(1.)).min(2.);
            let edge = old.and_then(|k| k.edge);
            let slide = Fall {
                offset: old.map_or(Vec2::ZERO, |k| k.offset + k.skid),
                skid: dir * (0.06 + 0.28 * speed),
                edge,
                down: edge.is_some(),
                start: self.step_no,
                duration: (0.49 - 0.14 * speed) / self.mood.gravity.max(0.25).sqrt(),
            };
            let primary = if dir.x.abs() > dir.y.abs() {
                Vec2::X * dir.x.signum()
            } else {
                Vec2::Y * dir.y.signum()
            };
            let tip = Fall {
                edge: Some(primary),
                skid: primary * (0.08 + 0.31 * speed),
                ..slide
            };
            let can_tip = !slide.down && speed > 0.22 && self.mood.gravity > 0.;
            let options = [
                can_tip.then_some(tip),
                can_tip.then_some(Fall {
                    skid: Vec2::ZERO,
                    ..tip
                }),
                Some(slide),
                // A glancing hit on a backrest can shove the chair sideways
                // along the table even when the table stops forward travel.
                (!slide.down && dir.y > 0.4 && dir.x.abs() > 0.02).then_some(Fall {
                    skid: Vec2::X * dir.x.signum() * (0.06 + 0.21 * speed * dir.x.abs().sqrt()),
                    ..slide
                }),
            ];
            let Some(chosen) = options.into_iter().flatten().find(|&k| {
                (1..=8).all(|i| {
                    let pose = c.upright * k.pose(c.parts[0], i as f32 / 8.);
                    self.chair_clear(c, pose, &self.nav.solids, &reserved)
                })
            }) else {
                continue;
            };
            reserved.extend(c.boxes(c.upright * chosen.pose(c.parts[0], 1.)));
            self.set_fall(c, chosen);
            self.hotel.chairs.moving.push(c);
        }
        !reserved.is_empty()
    }

    fn set_fall(&mut self, c: Chair, fall: Fall) {
        let f = &mut self.hotel.fixtures.all[c.owner];
        self.mood.fixes.entry(f.id.clone()).or_default().fall = Some(fall);
        f.patch.fall = Some(fall);
    }

    pub(crate) fn step_chairs(&mut self) {
        if self.hotel.chairs.moving.is_empty() {
            return;
        }
        let now = self.step_no;
        let mut solids = self.nav.solids.clone();
        let mut next = Vec::new();
        for i in 0..self.hotel.chairs.moving.len() {
            let c = self.hotel.chairs.moving[i];
            let f = &self.hotel.fixtures.all[c.owner];
            let mut fall = f.patch.fall.unwrap();
            if now == fall.start {
                continue;
            }
            let pose = c.upright * fall.pose(c.parts[0], fall.phase(now));
            // A guest, another seat, or a fresh edit may enter the sweep
            // after impact. Resume from this angle when the way clears.
            if !self.chair_clear(c, pose, &solids, &[]) {
                fall.start += 1;
                self.set_fall(c, fall);
                continue;
            }
            for (p, m) in c.places() {
                solids[p.solid..p.solid + 2].copy_from_slice(&c.boxes(m * pose));
            }
            next.push((c, pose));
        }
        if next.is_empty() {
            return;
        }
        let h = &mut self.hotel;
        let Ok(nav) = Routes::linked(solids, &self.world.fire.hot, h.bounds, &h.portals) else {
            return;
        };
        for (c, pose) in next {
            c.set(h, pose);
            for (p, _) in c.places() {
                for (offset, &solid) in h.solids[p.solid..p.solid + 2].iter().enumerate() {
                    self.world.move_fixed(p.solid + offset, solid);
                }
            }
        }
        h.chairs
            .moving
            .retain(|c| h.fixtures.all[c.owner].patch.fall.unwrap().phase(now) < 1.);
        h.instances_changed();
        if h.chairs.moving.is_empty() {
            self.install_routes(nav);
        } else {
            self.nav = nav;
        }
    }
}
