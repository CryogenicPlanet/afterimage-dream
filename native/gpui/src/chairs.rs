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
    owner: SurfaceOwner,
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

#[derive(Clone, Debug)]
pub(crate) struct BanquetChair {
    pub(crate) id: String,
    pub(crate) base_pos: Vec2,
    pub(crate) base_yaw: f32,
    pub(crate) pos: Vec2,
    pub(crate) yaw: f32,
    pub(crate) disturbed: bool,
}

impl Chairs {
    pub(super) fn still(&self) -> bool {
        self.moving.is_empty()
    }
}

impl Hotel {
    fn chair_by_id(&self, id: &str) -> Option<(Chair, usize)> {
        self.chairs.all.iter().copied().find_map(|c| {
            let SurfaceOwner::Fixture(fi) = c.owner else {
                return None;
            };
            (self.fixtures.all.get(fi)?.id == id).then_some((c, fi))
        })
    }

    /// Snapshot of all upright banquet fixture chairs for party seating.
    pub(crate) fn banquet_chairs(&self, props: &[Prop]) -> Vec<BanquetChair> {
        self.chairs
            .all
            .iter()
            .filter_map(|&c| {
                let SurfaceOwner::Fixture(fi) = c.owner else {
                    return None;
                };
                let f = self.fixtures.all.get(fi)?;
                if f.hidden() || f.solids.is_empty() {
                    return None;
                }
                let patch = c.patch(&self.fixtures, props);
                let disturbed = patch.fall.is_some()
                    || patch.x.is_some()
                    || patch.z.is_some()
                    || patch.yaw.is_some()
                    || patch.scale.is_some()
                    || self
                        .chairs
                        .moving
                        .iter()
                        .any(|m| m.owner == c.owner);
                let m = self.room.opaque.get(&c.shape)?.get(c.place.slot)?.transform;
                let base_fwd = c.base.z_axis.truncate().xz();
                let fwd = m.z_axis.truncate().xz();
                Some(BanquetChair {
                    id: f.id.clone(),
                    base_pos: c.base.w_axis.truncate().xz(),
                    base_yaw: base_fwd.x.atan2(base_fwd.y),
                    pos: m.w_axis.truncate().xz(),
                    yaw: fwd.x.atan2(fwd.y),
                    disturbed,
                })
            })
            .collect()
    }

    /// Solid indices owned by a banquet chair (lower and optional mezzanine mirror).
    pub(crate) fn chair_solids(&self, id: &str) -> Vec<usize> {
        let Some((c, _)) = self.chair_by_id(id) else {
            return Vec::new();
        };
        let mut out = Vec::with_capacity(4);
        for (p, _) in c.places() {
            out.push(p.solid);
            out.push(p.solid + 1);
        }
        out
    }

    /// Pull the deterministic initial dinner chairs back slightly from their
    /// round tables inside `Hotel::new_with` so `Hotel::stage`, `restage`,
    /// undo/redo, and the craft cache all agree bit-for-bit on chair solids.
    pub(crate) fn apply_party_chair_pulls(&mut self) {
        let seed = self.seed;
        let chairs: Vec<(String, Vec2)> = self
            .chairs
            .all
            .iter()
            .filter_map(|&c| {
                let SurfaceOwner::Fixture(fi) = c.owner else {
                    return None;
                };
                let f = self.fixtures.all.get(fi)?;
                Some((f.id.clone(), c.base.w_axis.truncate().xz()))
            })
            .collect();
        for (id, base_pos) in chairs {
            let Some((table, &tpos)) = self
                .spots
                .tables
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| {
                    a.distance_squared(base_pos)
                        .total_cmp(&b.distance_squared(base_pos))
                })
                .filter(|(_, p)| p.distance(base_pos) < 2.2)
            else {
                continue;
            };
            let rel = base_pos - tpos;
            let angle = rel.x.atan2(rel.y).rem_euclid(TAU);
            let seat_i = ((angle / (TAU / 8.)).round() as usize) % 8;
            if let Some((pull, yaw_delta)) =
                crate::party::initial_chair_pull(&self.spots, seed, table, seat_i)
            {
                let _ = self.set_chair_offset(&id, vec2(0., -pull), yaw_delta);
            }
        }
    }

    /// Pull an unaltered banquet chair out from its table by a local offset
    /// and subtle angle, updating draw, shadow, surface, mirror and solids.
    pub(crate) fn set_chair_offset(
        &mut self,
        id: &str,
        offset_local: Vec2,
        yaw_delta: f32,
    ) -> Option<Vec<usize>> {
        let (c, fi) = self.chair_by_id(id)?;
        let f = self.fixtures.all.get(fi)?;
        if f.hidden()
            || f.solids.is_empty()
            || f.patch.fall.is_some()
            || f.patch.x.is_some()
            || f.patch.z.is_some()
            || f.patch.yaw.is_some()
            || self.chairs.moving.iter().any(|m| m.owner == c.owner)
        {
            return None;
        }
        let pose = c.upright
            * Mat4::from_rotation_translation(
                Quat::from_rotation_y(yaw_delta),
                xz(offset_local, 0.),
            );
        c.set(self, pose);
        let mut moved = Vec::with_capacity(4);
        for (p, _) in c.places() {
            moved.push(p.solid);
            moved.push(p.solid + 1);
        }
        Some(moved)
    }
}

impl Chair {
    fn patch<'a>(
        self,
        fixtures: &'a Registry,
        props: &'a [Prop],
    ) -> &'a crate::scenery_edit::Alteration {
        match self.owner {
            SurfaceOwner::Fixture(i) => &fixtures.all[i].patch,
            SurfaceOwner::Prop(i) => &props[i].finish,
            SurfaceOwner::Room => unreachable!(),
        }
    }
    fn root(self, h: &Hotel) -> Vec3 {
        h.room.opaque[&self.shape][self.place.slot]
            .transform
            .w_axis
            .truncate()
    }
    fn places(self) -> impl Iterator<Item = (Place, Mat4)> {
        std::iter::once((self.place, Mat4::IDENTITY))
            .chain(self.upper.map(|p| (p, crate::mezzanine::reflect())))
    }
    fn boxes(self, pose: Mat4) -> [Solid; 2] {
        self.parts
            .map(|b| Hotel::placed_box(pose, b.center, b.size))
    }

    fn set(self, h: &mut Hotel, pose: Mat4) {
        let edit = pose * self.base.inverse();
        if let SurfaceOwner::Fixture(i) = self.owner {
            let f = &mut h.fixtures.all[i];
            f.pos = pose.w_axis.truncate();
            f.transform = edit;
        }
        h.move_surface(
            self.owner,
            edit * Mat4::from_translation(self.base.w_axis.truncate()),
        );
        // Keep the soft contact on the floor, broadening under the back.
        let up = pose.y_axis.truncate();
        let center = pose.w_axis.truncate().xz() + up.xz() * 0.5;
        let size = vec2(0.94, 0.92) * up.length() + up.xz().abs() * 0.56;
        let shadow = transform(xz(center, 0.011), vec3(size.x, 1., size.y), Quat::IDENTITY);
        for (p, m) in self.places() {
            h.room.opaque.get_mut(&self.shape).unwrap()[p.slot].transform = m * pose;
            h.room.alpha.get_mut(&Shape::Plane).unwrap()[p.shadow].transform = m * shadow;
            h.solids[p.solid..p.solid + 2].copy_from_slice(&self.boxes(m * pose));
            h.refit_draw(self.shape, p.slot);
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
        self.bind_chair(
            SurfaceOwner::Fixture(owner),
            seed,
            base,
            f.solids.start,
            f.patch.fall,
        );
    }

    pub(super) fn bind_chair(
        &mut self,
        owner: SurfaceOwner,
        seed: u32,
        base: Mat4,
        solid: usize,
        fall: Option<Fall>,
    ) {
        let shape = Shape::Recipe("chair", seed, 1_f32.to_bits(), false);
        let part = self.room.source(shape).unwrap();
        let chair = Chair {
            owner,
            shape,
            place: Place {
                slot: self.room.opaque[&shape].len() - 1,
                shadow: self.room.alpha[&Shape::Plane].len() - 1,
                solid,
            },
            upper: None,
            base,
            upright: self.room.opaque[&shape].last().unwrap().transform,
            parts: std::array::from_fn(|i| {
                let [x, y, z, w, h, d] = part.boxes[i];
                Solid::new(vec3(x, y, z), vec3(w, h, d))
            }),
        };
        self.chairs.all.push(chair);
        if let Some(fall) = fall {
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

    pub(crate) fn resume_chairs(&mut self, now: u32, props: &[Prop]) {
        for i in 0..self.chairs.all.len() {
            let c = self.chairs.all[i];
            if let Some(k) = c.patch(&self.fixtures, props).fall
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

/// As close as a wall lets the player come. See Routes::player.
const BODY: f32 = 0.22;

impl Game {
    fn chair_occupied(&self, b: Solid) -> bool {
        b.hits(self.camera.p, self.feet, BODY)
            || self
                .excursion
                .as_ref()
                .is_some_and(|trip| trip.on_mezzanine() && b.hits(self.viewpoint().p, 0., BODY))
            || self
                .people
                .iter()
                .enumerate()
                .any(|(i, a)| self.set.present[i] && b.hits(a.pos, a.floor, 0.33))
    }

    fn chair_clear(&self, c: Chair, pose: Mat4, solids: &[Solid], reserved: &[Solid]) -> bool {
        let root = c.root(&self.hotel);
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

    fn chair_movable(&self, c: Chair) -> bool {
        !self
            .hotel
            .chairs
            .moving
            .iter()
            .any(|active| active.owner == c.owner)
            && c.upright.w_axis.y <= 0.001
            && !matches!(c.owner, SurfaceOwner::Fixture(j)
                if self.mood.fixes.len() >= crate::data::FIXTURE_LIMIT
                    && !self.mood.fixes.contains_key(&self.hotel.fixtures.all[j].id))
            && !self.hotel.solids[c.place.solid..c.place.solid + 2]
                .iter()
                .any(|&b| self.chair_occupied(b))
    }

    fn nudge_chair(
        &mut self,
        c: Chair,
        push: crate::flight::Push,
        power: f32,
        reserved: &mut Vec<Solid>,
        live: bool,
    ) -> Option<bool> {
        let patch = c.patch(&self.hotel.fixtures, &self.mood.props);
        let old = patch.fall;
        let axis = push
            .axis
            .unwrap_or_else(|| c.root(&self.hotel) - push.source);
        let local = c.upright.inverse().transform_vector3(axis).xz();
        let dir = local.normalize_or(Vec2::NEG_Y);
        let lateral = push.axis.map_or(1., |v| v.xz().length());
        // A blast throws a chair further than any shove.
        let most = if push.axis.is_none() { 3.4 } else { 2. };
        let speed = (power * lateral / patch.scale.unwrap_or(1.)).min(most);
        if push.axis.is_some() && speed < 0.1 {
            return None;
        }
        let edge = old.and_then(|k| k.edge);
        let slide = Fall {
            offset: old.map_or(Vec2::ZERO, |k| k.offset + k.skid),
            skid: dir * (0.06 + 0.28 * speed),
            edge,
            down: edge.is_some(),
            start: self.step_no,
            duration: (0.49 - 0.14 * speed).max(0.21 + 0.05 * speed)
                / self.mood.gravity.max(0.25).sqrt(),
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
        // For a directed push, test the moment about the leading
        // feet. A low kick slides the seat. A high, horizontal push
        // can tip it, and a downward push on the rear resists tipping.
        let torque = push.axis.map(|_| {
            let inv = c.upright.inverse();
            let axis = inv.transform_vector3(axis);
            let axis = axis.normalize_or_zero();
            let edge = xz(primary, 0.);
            let pivot = xz(slide.offset, 0.) + edge * (0.5 * c.parts[0].size.dot(edge.abs()));
            let hit = inv.transform_point3(push.source);
            let arm = hit - pivot;
            let moment = arm.y * axis.dot(edge) - arm.dot(edge) * axis.y;
            // A broad gust cannot put its lever arm above the backrest.
            let height = c.parts[1].center.y + c.parts[1].size.y * 0.5;
            power * moment.min(height) / patch.scale.unwrap_or(1.)
        });
        let can_tip = !slide.down
            && speed > 0.22
            && self.mood.gravity > 0.
            && torque.is_none_or(|v| v > 1.52 * self.mood.gravity.sqrt());
        let options = [
            can_tip.then_some(tip),
            can_tip.then_some(Fall {
                skid: tip.skid * 0.45,
                ..tip
            }),
            can_tip.then_some(Fall {
                skid: Vec2::ZERO,
                ..tip
            }),
            Some(slide),
            push.axis.is_some().then_some(Fall {
                skid: slide.skid * 0.5,
                ..slide
            }),
            // A glancing blast can deflect sideways along the table.
            (push.axis.is_none() && !slide.down && dir.y > 0.4 && dir.x.abs() > 0.02).then_some(
                Fall {
                    skid: Vec2::X * dir.x.signum() * (0.06 + 0.21 * speed * dir.x.abs().sqrt()),
                    ..slide
                },
            ),
        ];
        let chosen = options.into_iter().flatten().find(|&k| {
            (1..=8).all(|i| {
                let pose = c.upright * k.pose(c.parts[0], i as f32 / 8.);
                self.chair_clear(c, pose, &self.nav.solids, reserved)
            })
        })?;
        reserved.extend(c.boxes(c.upright * chosen.pose(c.parts[0], 1.)));
        let tipped = !slide.down && chosen.edge.is_some();
        self.set_fall(c, chosen);
        if live {
            self.record_chair_contact(c, old, chosen);
        }
        self.hotel.chairs.moving.push(c);
        Some(tipped)
    }

    pub(crate) fn strike_chair(
        &mut self,
        draw: (Shape, usize),
        at: Vec3,
        axis: Vec3,
        power: f32,
    ) -> Option<&'static str> {
        let (c, upper) = self.hotel.chairs.all.iter().copied().find_map(|c| {
            if c.shape != draw.0 {
                return None;
            }
            if c.place.slot == draw.1 {
                Some((c, false))
            } else if c.upper.is_some_and(|u| u.slot == draw.1) {
                Some((c, true))
            } else {
                None
            }
        })?;
        if !self.chair_movable(c) {
            return None;
        }
        let (source, dir) = if upper {
            let m = crate::mezzanine::reflect();
            (m.transform_point3(at), m.transform_vector3(axis))
        } else {
            (at, axis)
        };
        let push = crate::flight::Push {
            source,
            ray_start: source,
            radius: 1.,
            force: power,
            axis: Some(dir),
        };
        let mut reserved = Vec::new();
        let tipped = self.nudge_chair(c, push, power, &mut reserved, true)?;
        Some(if tipped {
            "The chair tips over."
        } else {
            "The chair slides."
        })
    }

    /// `live` is a push from a body, which an undo of some edit must not undo.
    pub(crate) fn scatter_chairs(
        &mut self,
        push: crate::flight::Push,
        live: bool,
    ) -> Option<&'static str> {
        let mut tipped = false;
        let mut reserved = Vec::new();
        for i in 0..self.hotel.chairs.all.len() {
            let c = self.hotel.chairs.all[i];
            if !self.chair_movable(c) {
                continue;
            }
            let power = c
                .places()
                .flat_map(|(p, _)| {
                    self.hotel.solids[p.solid..p.solid + 2]
                        .iter()
                        .map(move |s| {
                            let at = if push.axis.is_some() {
                                let half = s.size * 0.5;
                                push.source.clamp(s.center - half, s.center + half)
                            } else {
                                s.center
                            };
                            (at, p.slot)
                        })
                })
                .filter_map(|(at, slot)| {
                    let force = push.strength(at);
                    (force > 0.1 && push.reaches(self, at, Some((c.shape, slot)))).then_some(force)
                })
                .fold(0., f32::max);
            if power == 0. {
                continue;
            }
            if let Some(did_tip) = self.nudge_chair(c, push, power, &mut reserved, live) {
                tipped |= did_tip;
            }
        }
        (!reserved.is_empty()).then_some(if tipped {
            "The chair tips over."
        } else {
            "The chair slides."
        })
    }

    fn set_fall(&mut self, c: Chair, fall: Fall) {
        match c.owner {
            SurfaceOwner::Fixture(i) => {
                let id = self.hotel.fixtures.all[i].id.clone();
                self.mood.fixes.entry(id).or_default().fall = Some(fall);
                self.hotel.fixtures.set_fall(i, fall);
            }
            SurfaceOwner::Prop(i) => self.mood.props[i].finish.fall = Some(fall),
            SurfaceOwner::Room => unreachable!(),
        }
    }

    fn record_chair_contact(&mut self, c: Chair, previous: Option<Fall>, fall: Fall) {
        match c.owner {
            SurfaceOwner::Fixture(i) => {
                let id = self.hotel.fixtures.all[i].id.clone();
                self.history.chair_contact(
                    crate::hotel::service::ContactTarget::Fixture(&id),
                    previous,
                    fall,
                );
            }
            SurfaceOwner::Prop(i) => {
                let instance = self.mood.props[i].instance.clone();
                self.history.chair_contact(
                    crate::hotel::service::ContactTarget::Prop(&instance),
                    previous,
                    fall,
                );
            }
            SurfaceOwner::Room => unreachable!(),
        }
    }

    pub(crate) fn step_chairs(&mut self) {
        if self.hotel.chairs.moving.is_empty() {
            return;
        }
        let now = self.step_no;
        let mut solids = self.nav.solids.clone();
        let mut next = Vec::new();
        let mut moved = Vec::new();
        for i in 0..self.hotel.chairs.moving.len() {
            let c = self.hotel.chairs.moving[i];
            let mut fall = c
                .patch(&self.hotel.fixtures, &self.mood.props)
                .fall
                .unwrap();
            if now == fall.start {
                continue;
            }
            let pose = c.upright * fall.pose(c.parts[0], fall.phase(now));
            // A guest, another seat, or a fresh edit may enter the sweep
            // after impact. Resume from this angle when the way clears.
            if !self.chair_clear(c, pose, &solids, &[]) {
                let previous = fall;
                fall.start += 1;
                self.set_fall(c, fall);
                self.record_chair_contact(c, Some(previous), fall);
                continue;
            }
            for (p, m) in c.places() {
                solids[p.solid..p.solid + 2].copy_from_slice(&c.boxes(m * pose));
                moved.push(p.solid);
                moved.push(p.solid + 1);
            }
            next.push((c, pose));
        }
        if next.is_empty() {
            return;
        }
        let h = &mut self.hotel;
        if self.world.fire.hot.is_empty() && !self.nav.has_danger() {
            if self.nav.update_solids(solids, &moved).is_err() {
                return;
            }
        } else {
            let Ok(nav) = Routes::linked(solids, &self.world.fire.hot, h.bounds, &h.portals) else {
                return;
            };
            self.nav = nav.with_stairs(&h.stairs);
        }
        for (c, pose) in next {
            c.set(h, pose);
            for (p, _) in c.places() {
                for (offset, &solid) in h.solids[p.solid..p.solid + 2].iter().enumerate() {
                    self.world.move_fixed(p.solid + offset, solid);
                }
            }
        }
        h.chairs.moving.retain(|c| {
            c.patch(&h.fixtures, &self.mood.props)
                .fall
                .unwrap()
                .phase(now)
                < 1.
        });
        h.instances_changed();
        if h.chairs.moving.is_empty() {
            for a in &mut self.people {
                if let Some(goal) = a.route.first().copied() {
                    a.route = self.nav.route(a.pos, goal).unwrap_or_default();
                }
            }
            self.next_heat_route = self.time() + 0.72;
        }
    }
}
