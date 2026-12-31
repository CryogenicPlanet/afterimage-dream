//! Focused physical-swing interactions for individual banquet chairs and
//! individual tabletop place settings (wineglasses, plates, silverware,
//! napkins, votive candles, blooms).
//!
//! Uses the same curved-space and portal-traversed optical path as
//! `aimed_contact`, stopping at the first material occluder so swings cannot
//! pass through walls, furniture, table cloths, or portal planes.
use super::swing;
use crate::{
    contact::{Hit, Surface},
    data::xz,
    game::Game,
    geometry::{Shape, hash, transform, translucent},
    hotel::{SurfaceOwner, service::ServiceStrikeKick},
    persona::Aim,
};
use dream_scenery::TablePart as Part;
use glam::{Mat4, Vec2, Vec3, Vec3Swizzles};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, OnceLock},
};

const CHAIR_STRIKE_SCALE: f32 = 1.5;
const GLASS_SHATTER_POWER: f32 = 1.15;
const TABLE_BOUNDS_PAD: f32 = 0.02;

pub(super) struct StrikeOutcome {
    pub at: Vec3,
    pub message: &'static str,
}

#[derive(Clone, Copy)]
pub(super) enum StrikeTarget {
    Chair {
        draw: (Shape, usize),
        at: Vec3,
        ray_dir: Vec3,
    },
    Setting {
        table_idx: usize,
        index: usize,
        upper: bool,
        at: Vec3,
        ray_dir: Vec3,
        translucent: bool,
        apparent: Vec3,
    },
    Blocked,
}

impl StrikeTarget {
    pub(super) fn is_translucent(self) -> bool {
        matches!(
            self,
            Self::Setting {
                translucent: true,
                ..
            }
        )
    }
}

fn part_triangles(part: Part, alpha: bool) -> Vec<[Vec3; 3]> {
    let asset = part.asset();
    let mut tris = Vec::new();
    for p in asset.parts.iter().filter(|p| translucent(p) == alpha) {
        for tri in p.indices.as_chunks::<3>().0 {
            tris.push([
                Vec3::from(p.vertices[tri[0] as usize].position),
                Vec3::from(p.vertices[tri[1] as usize].position),
                Vec3::from(p.vertices[tri[2] as usize].position),
            ]);
        }
    }
    tris
}

fn glass_triangles() -> &'static [[Vec3; 3]] {
    static TRIS: OnceLock<Vec<[Vec3; 3]>> = OnceLock::new();
    TRIS.get_or_init(|| part_triangles(Part::Glass(false), true))
}

fn candle_glass_triangles() -> &'static [[Vec3; 3]] {
    static TRIS: OnceLock<Vec<[Vec3; 3]>> = OnceLock::new();
    TRIS.get_or_init(|| part_triangles(Part::Candle(0, false), true))
}

fn opaque_triangles(part: Part) -> Arc<[[Vec3; 3]]> {
    type Triangles = Arc<[[Vec3; 3]]>;
    static CACHE: OnceLock<Mutex<BTreeMap<Part, Triangles>>> = OnceLock::new();
    let mut cache = CACHE.get_or_init(Default::default).lock().unwrap();
    cache
        .entry(part)
        .or_insert_with(|| Arc::from(part_triangles(part, false)))
        .clone()
}

fn ray_aabb_hit(origin: Vec3, dir: Vec3, lo: Vec3, hi: Vec3, t_min: f32, t_max: f32) -> bool {
    let (mut lo_t, mut hi_t) = (t_min, t_max);
    for axis in 0..3 {
        if dir[axis].abs() < 1e-8 {
            if origin[axis] < lo[axis] || origin[axis] > hi[axis] {
                return false;
            }
        } else {
            let inv = 1. / dir[axis];
            let mut t0 = (lo[axis] - origin[axis]) * inv;
            let mut t1 = (hi[axis] - origin[axis]) * inv;
            if t0 > t1 {
                std::mem::swap(&mut t0, &mut t1);
            }
            lo_t = lo_t.max(t0);
            hi_t = hi_t.min(t1);
            if lo_t > hi_t {
                return false;
            }
        }
    }
    lo_t <= hi_t
}

fn ray_cylinder_hit(
    origin: Vec3,
    dir: Vec3,
    radius: f32,
    y_min: f32,
    y_max: f32,
    t_min: f32,
    t_max: f32,
) -> bool {
    if t_max < t_min {
        return false;
    }
    let (ty0, ty1) = if dir.y.abs() < 1e-8 {
        if origin.y < y_min || origin.y > y_max {
            return false;
        }
        (t_min, t_max)
    } else {
        let inv = 1. / dir.y;
        let mut t0 = (y_min - origin.y) * inv;
        let mut t1 = (y_max - origin.y) * inv;
        if t0 > t1 {
            std::mem::swap(&mut t0, &mut t1);
        }
        let t0 = t0.max(t_min);
        let t1 = t1.min(t_max);
        if t0 > t1 {
            return false;
        }
        (t0, t1)
    };
    let a = origin.xz();
    let v = dir.xz();
    let vv = v.length_squared();
    let t_c = if vv > 1e-10 {
        (-a.dot(v) / vv).clamp(ty0, ty1)
    } else {
        ty0
    };
    (a + v * t_c).length_squared() <= radius * radius
}

fn ray_triangle(
    origin: Vec3,
    dir: Vec3,
    [a, b, c]: [Vec3; 3],
    t_min: f32,
    t_max: f32,
) -> Option<f32> {
    let e1 = b - a;
    let e2 = c - a;
    let h = dir.cross(e2);
    let det = e1.dot(h);
    if det.abs() < 1e-10 {
        return None;
    }
    let inv = 1. / det;
    let s = origin - a;
    let u = s.dot(h) * inv;
    if !(-1e-6..=1.000001).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = dir.dot(q) * inv;
    if v < -1e-6 || u + v > 1.000001 {
        return None;
    }
    let t = e2.dot(q) * inv;
    (t >= t_min && t <= t_max).then_some(t)
}

fn ray_triangles(
    tris: &[[Vec3; 3]],
    local_o: Vec3,
    local_d: Vec3,
    t_min: f32,
    mut t_max: f32,
) -> Option<f32> {
    let mut best = None;
    for &tri in tris {
        if let Some(t) = ray_triangle(local_o, local_d, tri, t_min, t_max) {
            t_max = t;
            best = Some(t);
        }
    }
    best
}

fn ray_translucent_item(
    seg_origin: Vec3,
    seg_dir: Vec3,
    limit: f32,
    part: Part,
    world_pose: Mat4,
) -> Option<f32> {
    if !world_pose.is_finite() || world_pose.determinant().abs() < 1e-10 {
        return None;
    }
    let (r, y_min, y_max, tris) = match part {
        Part::Glass(_) => (0.044, -0.002, 0.186, glass_triangles()),
        Part::Candle(..) => (0.058, 0.010, 0.230, candle_glass_triangles()),
        _ => return None,
    };
    let inv = world_pose.inverse();
    let local_o = inv.transform_point3(seg_origin);
    let local_d = inv.transform_vector3(seg_dir);
    if !ray_cylinder_hit(local_o, local_d, r, y_min, y_max, 0., limit) {
        return None;
    }
    ray_triangles(tris, local_o, local_d, 0., limit)
}

fn setting_response_params(part: Part) -> (f32, f32, f32, f32) {
    // (horizontal mobility, upward lift factor, collision sweep extent, local anchor height)
    match part {
        Part::Plate => (1.55, 0.72, 0.18, 0.02),
        Part::Silver(_) => (2.10, 0.92, 0.13, 0.01),
        Part::Linen(_) => (2.35, 1.15, 0.13, 0.017),
        Part::Glass(_) => (2.25, 0.98, 0.15, 0.10),
        Part::Candle(..) => (1.40, 0.68, 0.18, 0.11),
        Part::Bloom(_) => (2.60, 1.28, 0.13, 0.035),
        _ => (1.60, 0.80, 0.15, 0.048),
    }
}

fn setting_message(part: Part, broken: bool) -> &'static str {
    match part {
        Part::Glass(_) if broken => "The glass shatters.",
        Part::Glass(_) => "The glass tips over.",
        Part::Plate => "The plate slides.",
        Part::Silver(_) => "The silverware clatters.",
        Part::Linen(_) => "The napkin flies off.",
        Part::Candle(..) => "The candle topples.",
        Part::Bloom(_) => "The flower scatters.",
        _ => "The setting skids aside.",
    }
}

impl Game {
    pub(super) fn execute_strike_target(
        &mut self,
        stroke: &swing::Stroke,
        target: StrikeTarget,
    ) -> Option<StrikeOutcome> {
        match target {
            StrikeTarget::Chair { draw, at, ray_dir } => {
                let dir = stroke.direction(ray_dir);
                let message =
                    self.strike_chair(draw, at, dir, stroke.power * CHAIR_STRIKE_SCALE)?;
                Some(StrikeOutcome { at, message })
            }
            StrikeTarget::Setting {
                table_idx,
                index,
                upper,
                at,
                ray_dir,
                ..
            } => {
                let dir = stroke.direction(ray_dir);
                let message = self.strike_setting(table_idx, index, upper, dir, stroke.power)?;
                Some(StrikeOutcome { at, message })
            }
            StrikeTarget::Blocked => None,
        }
    }

    pub(super) fn translucent_strike_apparent(&self, reach: f32) -> Option<Vec3> {
        match self.trace_strike_target(reach, true)? {
            StrikeTarget::Setting {
                translucent: true,
                apparent,
                ..
            } => Some(apparent),
            _ => None,
        }
    }

    pub(super) fn trace_strike_target(
        &self,
        reach: f32,
        translucent_only: bool,
    ) -> Option<StrikeTarget> {
        if self.excursion.as_ref().is_some_and(|e| e.detached())
            || !reach.is_finite()
            || reach <= 0.
        {
            return None;
        }
        let camera = self.player_camera();
        let mut map = Mat4::IDENTITY;
        let mut doors = 0usize;
        Aim::trace(self, camera, reach, |start, dir, length| {
            let mut a = map.transform_point3(start);
            let mut b = map.transform_point3(start + dir * length);
            loop {
                let seam = crate::portal::nearest(&self.mood.environment.portals, a, b, 0., 0.);
                let chord = seam.map_or(b, |(_, c)| c.at) - a;
                let seg_len = chord.length();
                let seg_dir = chord.normalize_or_zero();
                if seg_len > 1e-6 && seg_dir != Vec3::ZERO {
                    let opaque = self.raycast(a, seg_dir, seg_len, true);
                    let link_blocked = opaque
                        .as_ref()
                        .is_some_and(|hit| matches!(hit.contact, Hit::Air));
                    let limit = match &opaque {
                        Some(hit) if !link_blocked => a.distance(hit.at),
                        _ => seg_len,
                    };
                    let glass_limit = match &opaque {
                        Some(_) if !link_blocked => (limit - 1e-4).max(0.),
                        _ => seg_len,
                    };
                    let inv_map = map.inverse();
                    if glass_limit > 0.
                        && let Some(hit) =
                            self.nearest_translucent_setting(a, seg_dir, glass_limit, inv_map)
                    {
                        return Some(hit);
                    }
                    if let Some(hit) = opaque {
                        if link_blocked || translucent_only {
                            return Some(StrikeTarget::Blocked);
                        }
                        return Some(self.classify_opaque_strike(&hit, a, seg_dir, limit, inv_map));
                    }
                }
                let (link, crossing) = seam?;
                if doors >= crate::portal::MAX_PAIRS {
                    return Some(StrikeTarget::Blocked);
                }
                doors += 1;
                map = link.map * map;
                a = crossing.out;
                b = crossing.end;
            }
        })
    }

    fn nearest_translucent_setting(
        &self,
        seg_origin: Vec3,
        seg_dir: Vec3,
        mut best_t: f32,
        inv_map: Mat4,
    ) -> Option<StrikeTarget> {
        let mut best = None;
        let pad = Vec3::splat(TABLE_BOUNDS_PAD);
        for (table_idx, table) in self.hotel.service.tables.iter().enumerate() {
            if matches!(table.owner(), SurfaceOwner::Room) {
                continue;
            }
            let [lo, hi] = table.bounds();
            if !lo.is_finite() {
                continue;
            }
            let (lo, hi) = (lo - pad, hi + pad);
            let mirrored = table.mirrored();
            for upper in [false, true] {
                if upper && !mirrored {
                    continue;
                }
                let inv = if upper {
                    table.inv_frame() * crate::mezzanine::reflect()
                } else {
                    table.inv_frame()
                };
                if !inv.is_finite() {
                    continue;
                }
                let local_o = inv.transform_point3(seg_origin);
                let local_d = inv.transform_vector3(seg_dir);
                if !ray_aabb_hit(local_o, local_d, lo, hi, 0., best_t) {
                    continue;
                }
                for (index, &item) in table.items().iter().enumerate() {
                    if !matches!(item.part, Part::Glass(_) | Part::Candle(..)) {
                        continue;
                    }
                    let Some(state) = self.service_setting_state(table_idx, index, upper, item)
                    else {
                        continue;
                    };
                    let Some(t) = ray_translucent_item(
                        seg_origin,
                        seg_dir,
                        best_t,
                        state.part,
                        state.world_pose,
                    ) else {
                        continue;
                    };
                    let at = seg_origin + seg_dir * t;
                    if !self.nav.direct(seg_origin, at) {
                        continue;
                    }
                    best_t = t;
                    best = Some(StrikeTarget::Setting {
                        table_idx,
                        index,
                        upper,
                        at,
                        ray_dir: seg_dir,
                        translucent: true,
                        apparent: inv_map.transform_point3(at),
                    });
                }
            }
        }
        best
    }

    fn classify_opaque_strike(
        &self,
        hit: &crate::contact::Sight,
        seg_origin: Vec3,
        seg_dir: Vec3,
        dist: f32,
        inv_map: Mat4,
    ) -> StrikeTarget {
        let Hit::Surface(Surface::Room(room_hit)) = hit.contact else {
            return StrikeTarget::Blocked;
        };
        match room_hit.draw.0 {
            Shape::Recipe("chair", ..) => StrikeTarget::Chair {
                draw: room_hit.draw,
                at: room_hit.point,
                ray_dir: seg_dir,
            },
            Shape::Setting(part, false)
                if !matches!(part, Part::Base(_) | Part::Shard | Part::Wine | Part::Stem) =>
            {
                let Some((owner, socket, upper)) = self.hotel.service.socket(room_hit.draw) else {
                    return StrikeTarget::Blocked;
                };
                let Some(index) = socket.index() else {
                    return StrikeTarget::Blocked;
                };
                let Some(table_idx) = self.service_table_index(owner) else {
                    return StrikeTarget::Blocked;
                };
                StrikeTarget::Setting {
                    table_idx,
                    index,
                    upper,
                    at: room_hit.point,
                    ray_dir: seg_dir,
                    translucent: false,
                    apparent: inv_map.transform_point3(room_hit.point),
                }
            }
            Shape::Recipe("table", ..) => {
                let Some((owner, _, upper)) = self.hotel.service.socket(room_hit.draw) else {
                    return StrikeTarget::Blocked;
                };
                let Some(table_idx) = self.service_table_index(owner) else {
                    return StrikeTarget::Blocked;
                };
                let Some(draw_frame) = self
                    .hotel
                    .room
                    .opaque
                    .get(&room_hit.draw.0)
                    .and_then(|rows| rows.get(room_hit.draw.1))
                    .map(|inst| inst.transform)
                else {
                    return StrikeTarget::Blocked;
                };
                let Some(index) = self.identify_intact_setting(
                    table_idx,
                    draw_frame,
                    room_hit.point,
                    seg_origin,
                    seg_dir,
                    dist,
                ) else {
                    return StrikeTarget::Blocked;
                };
                StrikeTarget::Setting {
                    table_idx,
                    index,
                    upper,
                    at: room_hit.point,
                    ray_dir: seg_dir,
                    translucent: false,
                    apparent: inv_map.transform_point3(room_hit.point),
                }
            }
            _ => StrikeTarget::Blocked,
        }
    }

    fn identify_intact_setting(
        &self,
        table_idx: usize,
        draw_frame: Mat4,
        hit_point: Vec3,
        seg_origin: Vec3,
        seg_dir: Vec3,
        dist: f32,
    ) -> Option<usize> {
        let table = self.hotel.service.tables.get(table_idx)?;
        if !draw_frame.is_finite() || draw_frame.determinant().abs() < 1e-10 {
            return None;
        }
        let [lo, hi] = table.bounds();
        if !lo.is_finite() {
            return None;
        }
        let point_table = draw_frame.inverse().transform_point3(hit_point);
        let pad = Vec3::splat(TABLE_BOUNDS_PAD);
        if point_table.cmplt(lo - pad).any() || point_table.cmpgt(hi + pad).any() {
            return None;
        }
        let t_min = (dist - 0.0015).max(0.);
        let t_max = dist + 0.0015;
        let mut best: Option<(usize, f32)> = None;
        for (index, &item) in table.items().iter().enumerate() {
            if point_table.distance_squared(item.at) > 0.26 * 0.26 {
                continue;
            }
            let item_world =
                draw_frame * transform(item.at, Vec3::splat(item.scale), item.rotation);
            let inv = item_world.inverse();
            let local_o = inv.transform_point3(seg_origin);
            let local_d = inv.transform_vector3(seg_dir);
            let tris = opaque_triangles(item.part);
            if let Some(t) = ray_triangles(&tris, local_o, local_d, t_min, t_max) {
                let err = (t - dist).abs();
                if best.is_none_or(|(_, e)| err < e) {
                    best = Some((index, err));
                }
            }
        }
        best.map(|(i, _)| i)
    }

    pub(crate) fn strike_setting(
        &mut self,
        table_idx: usize,
        index: usize,
        upper: bool,
        strike_dir: Vec3,
        power: f32,
    ) -> Option<&'static str> {
        let table = self.hotel.service.tables.get(table_idx)?;
        let (seed, frame) = (table.seed, table.frame);
        let item = *table.items().get(index)?;
        let state = self.service_setting_state(table_idx, index, upper, item)?;
        let scale = frame.x_axis.truncate().length();
        if scale <= 1e-5 {
            return None;
        }
        let effective_frame = if upper {
            crate::mezzanine::reflect() * frame
        } else {
            frame
        };
        let local_dir = effective_frame
            .inverse()
            .transform_vector3(strike_dir)
            .normalize_or_zero();
        let horiz = local_dir.xz();
        let lateral = horiz.length().max(0.25);
        let dir = if horiz.length_squared() > 1e-4 {
            horiz.normalize()
        } else {
            let anchor = state.start.map_or(item.at, |(p, _)| p);
            anchor.xz().normalize_or(Vec2::Y)
        };
        let strength = (power / scale).clamp(0.05, 3.0);
        let (slide_factor, lift_factor, extent, anchor_height) = setting_response_params(item.part);
        let horiz_speed = (0.45 + slide_factor * strength * lateral).clamp(0.35, 4.2);
        let up_factor = (1. + 0.5 * local_dir.y).clamp(0.45, 1.35);
        let lift = ((0.28 + lift_factor * strength.sqrt() * 0.72) * up_factor).clamp(0.24, 2.0);
        let velocity = xz(dir * horiz_speed, lift);
        let broken = matches!(item.part, Part::Glass(_)) && power >= GLASS_SHATTER_POWER;
        let spin = (hash(index * 11 + seed as usize) - 0.5) * 4.2;
        let wine = matches!(item.part, Part::Glass(true))
            .then(|| state.previous_wine.unwrap_or(velocity.xz()));

        let mut kicks = vec![ServiceStrikeKick {
            index,
            velocity,
            spin,
            broken,
            start: state.start,
            wine,
            extent,
            anchor_height,
        }];

        // If an untouched napkin rests directly on top of an untouched plate
        // knocked out from underneath, let it tumble gently instead of hovering.
        if item.part == Part::Plate && state.start.is_none() && index.is_multiple_of(5) {
            let linen_idx = index + 4;
            if let Some(&linen) = self.hotel.service.tables[table_idx].items().get(linen_idx)
                && matches!(linen.part, Part::Linen(_))
                && self
                    .service_setting_state(table_idx, linen_idx, upper, linen)
                    .is_some_and(|s| s.start.is_none())
            {
                kicks.push(ServiceStrikeKick {
                    index: linen_idx,
                    velocity: xz(dir * (horiz_speed * 0.55), (lift * 0.65).max(0.24)),
                    spin: spin * 0.7,
                    broken: false,
                    start: None,
                    wine: None,
                    extent: 0.13,
                    anchor_height: 0.017,
                });
            }
        }

        if !self.commit_service_strike(table_idx, upper, &kicks) {
            return None;
        }
        // The stroke and a rolling ball should break the same glass with
        // the same spatial sound. A hand tool has no loose-body handle.
        if !matches!(item.part, Part::Linen(_)) {
            let at = state.start.map_or(item.at, |(p, _)| p);
            self.world.push_service_contact(
                self.time(),
                None,
                effective_frame.transform_point3(at),
                broken,
            );
        }
        Some(setting_message(item.part, broken))
    }
}

#[cfg(test)]
#[path = "strike_tests.rs"]
mod tests;
