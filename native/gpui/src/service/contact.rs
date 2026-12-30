//! Swept contact between moving loose Jolt bodies and tabletop place settings.
//! Splits or updates only the affected table in place, preserves natural spills
//! across unrelated history edits, and respects portal legs and inverted floors.
use super::*;

const MIN_CONTACT_SPEED: f32 = 0.15;
const MAX_SWEEP_STEP: f32 = 1.0;

/// One physical sub-tick sweep segment for a loose body. Portal crossings emit
/// separate entry and exit legs with exact Jolt velocities rather than sweeping
/// a chord across walls between linked doors.
pub(crate) struct SweepLeg {
    pub body_idx: usize,
    pub prev_pose: Mat4,
    pub curr_pose: Mat4,
    pub velocity: Option<(Vec3, Vec3)>,
    pub impulse_map: Option<(Mat4, Quat)>,
}

#[derive(Clone, Copy)]
enum SettingVolume {
    Cylinder { r: f32, y_min: f32, y_max: f32 },
    Box { lo: Vec3, hi: Vec3 },
}

impl SettingVolume {
    fn local_aabb(self) -> [Vec3; 2] {
        match self {
            Self::Cylinder { r, y_min, y_max } => [vec3(-r, y_min, -r), vec3(r, y_max, r)],
            Self::Box { lo, hi } => [lo, hi],
        }
    }

    fn sphere(self) -> (Vec3, f32) {
        let [lo, hi] = self.local_aabb();
        ((lo + hi) * 0.5, ((hi - lo) * 0.5).length())
    }
}

pub(super) fn volume_bounds(part: Part, local_pose: Mat4) -> [Vec3; 2] {
    let [lo, hi] = setting_props(part).0.local_aabb();
    let (center, half) = ((lo + hi) * 0.5, (hi - lo) * 0.5);
    let c = local_pose.transform_point3(center);
    let e = local_pose.x_axis.truncate().abs() * half.x
        + local_pose.y_axis.truncate().abs() * half.y
        + local_pose.z_axis.truncate().abs() * half.z;
    [c - e, c + e]
}

pub(super) fn intact_table_bounds(items: &[TableItem]) -> [Vec3; 2] {
    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for &item in items {
        let [a, b] = volume_bounds(item.part, transform(item.at, Vec3::splat(item.scale), item.rotation));
        lo = lo.min(a);
        hi = hi.max(b);
    }
    [lo, hi]
}

struct ContactHit {
    table_idx: usize,
    frame: Mat4,
    inv_frame: Mat4,
    item_pose: Mat4,
    scale: f32,
    seed: u32,
    index: usize,
    item: TableItem,
    start: Option<(Vec3, Quat)>,
    previous_wine: Option<Vec2>,
    anchor_local: Vec3,
    anchor_world: Vec3,
    local_normal: Vec3,
    t_hit: f32,
    mass: f32,
    restitution: f32,
}

#[derive(Default)]
struct ContactBatch {
    used: Option<usize>,
    new_fixtures: usize,
    pending: BTreeMap<usize, Vec<Kick>>,
    impulses: Vec<(i32, Vec3, Vec3)>,
    response: Response,
}

struct KickedPlate {
    table_idx: usize,
    plate_idx: usize,
    frame: Mat4,
    scale: f32,
    anchor_world: Vec3,
    dir: Vec2,
    speed: f32,
    lift: f32,
    spin: f32,
}

impl Game {
    /// Swept contact between moving loose Jolt bodies and tabletop place settings.
    pub(crate) fn contact_service(&mut self, before: &[(i32, Mat4)], portal_legs: &[SweepLeg]) -> Response {
        if self.hotel.service.tables.is_empty() || before.is_empty() {
            return Response::default();
        }
        let mut batch = ContactBatch::default();

        for (body_idx, body) in self.world.bodies.iter().enumerate() {
            if portal_legs.iter().any(|l| l.body_idx == body_idx) {
                for leg in portal_legs.iter().filter(|l| l.body_idx == body_idx) {
                    self.sweep_leg(body, leg.prev_pose, leg.curr_pose, leg.velocity, leg.impulse_map, &mut batch);
                }
            } else if let Some(&(_, prev_pose)) = before
                .get(body_idx)
                .filter(|&&(id, _)| id == body.id)
                .or_else(|| before.iter().find(|&&(id, _)| id == body.id))
            {
                self.sweep_leg(body, prev_pose, body.pose, None, None, &mut batch);
            }
        }

        for (id, at_world, impulse) in batch.impulses {
            self.world.impulse_loose(id, impulse, at_world);
        }

        for (table_idx, added) in batch.pending {
            if added.is_empty() {
                continue;
            }
            let owner = self.hotel.service.tables[table_idx].owner;
            let seed = self.hotel.service.tables[table_idx].seed;
            let (spill_snapshot, patch_snapshot) = match owner {
                SurfaceOwner::Fixture(i) => {
                    let id = self.hotel.fixtures.all[i].id.clone();
                    let target = self.mood.fixes.entry(id.clone()).or_default();
                    record_kicks(target, seed, &added);
                    let spill_copy = (**target.spill.as_ref().unwrap()).clone();
                    self.hotel.fixtures.set_spill(i, spill_copy.clone());
                    self.history.service_contact(ContactTarget::Fixture(&id), seed, &added);
                    (spill_copy, self.hotel.fixtures.all[i].patch.clone())
                }
                SurfaceOwner::Prop(i) => {
                    let instance = self.mood.props[i].instance.clone();
                    let target = &mut self.mood.props[i].finish;
                    record_kicks(target, seed, &added);
                    let spill_copy = (**target.spill.as_ref().unwrap()).clone();
                    let patch_copy = target.clone();
                    self.history.service_contact(ContactTarget::Prop(&instance), seed, &added);
                    (spill_copy, patch_copy)
                }
                SurfaceOwner::Room => unreachable!(),
            };
            self.hotel.apply_service_kicks(table_idx, &added, &spill_snapshot, &patch_snapshot, self.step_no);
            batch.response.changed = true;
        }

        if let Some(at) = batch.response.glass {
            self.startle_at(at, false);
        }
        batch.response
    }

    fn sweep_leg(
        &self,
        body: &crate::dynamics::Loose,
        prev_pose: Mat4,
        curr_pose: Mat4,
        explicit_vel: Option<(Vec3, Vec3)>,
        impulse_map: Option<(Mat4, Quat)>,
        batch: &mut ContactBatch,
    ) {
        let (local_c, half, sphere, body_mass) = body.geometry();
        let prev_c = prev_pose.transform_point3(local_c);
        let curr_c = curr_pose.transform_point3(local_c);
        let bound_r = sphere.unwrap_or_else(|| half.length());
        let Some((v_linear, omega)) = leg_velocity(prev_pose, curr_pose, prev_c, curr_c, bound_r, explicit_vel) else {
            return;
        };

        let mut hits = Vec::new();
        for (table_idx, table) in self.hotel.service.tables.iter().enumerate() {
            let patch = match table.owner {
                SurfaceOwner::Fixture(i) => {
                    let f = &self.hotel.fixtures.all[i];
                    if !batch.pending.contains_key(&table_idx)
                        && !self.mood.fixes.contains_key(&f.id)
                        && self.mood.fixes.len() + batch.new_fixtures >= crate::data::FIXTURE_LIMIT
                    {
                        continue;
                    }
                    &f.patch
                }
                SurfaceOwner::Prop(i) => &self.mood.props[i].finish,
                SurfaceOwner::Room => continue,
            };
            let has_spill = patch.spill.is_some() || batch.pending.contains_key(&table_idx);
            let current_used = *batch.used.get_or_insert_with(|| self.service_kicks_used());
            let scale = table.frame.x_axis.truncate().length();
            if (!has_spill && current_used >= LIMIT) || scale <= 1e-5 || !table.bounds[0].is_finite() {
                continue;
            }
            let r_local = bound_r / scale;
            let mirrored = table.rows.first().is_some_and(|r| r.upper.is_some());
            for mirror in [Some(Mat4::IDENTITY), mirrored.then(crate::mezzanine::reflect)]
                .into_iter()
                .flatten()
            {
                let (frame, inv) = (mirror * table.frame, table.inv_frame * mirror);
                let (a, b) = (inv.transform_point3(prev_c), inv.transform_point3(curr_c));
                if (a.max(b) + r_local).cmplt(table.bounds[0]).any()
                    || (a.min(b) - r_local).cmpgt(table.bounds[1]).any()
                {
                    continue;
                }
                for (index, &item) in table.items.iter().enumerate() {
                    if batch.pending.get(&table_idx).is_some_and(|ks| ks.iter().any(|k| k.index as usize == index)) {
                        continue;
                    }
                    let previous = patch
                        .spill
                        .as_ref()
                        .and_then(|s| s.kicks.iter().find(|k| k.index as usize == index));
                    let (item_pos, item_rot, start) = if let Some(old) = previous {
                        if old.broken
                            || self.hotel.service.moving.iter().any(|m| m.owner == table.owner && m.piece == index * STRIDE)
                        {
                            continue;
                        }
                        if let Some(row) = table.rows.get(index)
                            && table.rows.len() > 1
                        {
                            let pose = self.hotel.room.opaque[&row.shape][row.slot].transform;
                            let (_, rot, pos) = (table.inv_frame * pose).to_scale_rotation_translation();
                            (pos, rot, Some((pos, rot)))
                        } else {
                            (item.at, item.rotation, None)
                        }
                    } else if current_used >= LIMIT {
                        continue;
                    } else {
                        (item.at, item.rotation, None)
                    };

                    let live_part = if previous.is_some() && matches!(item.part, Part::Glass(true)) {
                        Part::Glass(false)
                    } else {
                        item.part
                    };
                    let (volume, mass, restitution, anchor_h) = setting_props(live_part);
                    let (vol_c, vol_r) = volume.sphere();
                    let sphere_r = vol_r * item.scale + r_local;
                    if segment_point_dist_sq(a, b, item_pos + item_rot * (vol_c * item.scale)) > sphere_r * sphere_r {
                        continue;
                    }
                    let item_pose = transform(item_pos, Vec3::splat(item.scale), item_rot);
                    let Some((t_hit, local_normal)) =
                        swept_setting_hit(volume, item_pose.inverse() * inv, prev_pose, curr_pose, local_c, half, sphere)
                    else {
                        continue;
                    };
                    let anchor_local = item_pos + item_rot * Vec3::Y * anchor_h;
                    let anchor_world = frame.transform_point3(anchor_local);
                    let v_contact = v_linear + omega.cross(anchor_world - prev_c.lerp(curr_c, t_hit));
                    if v_contact.length() < MIN_CONTACT_SPEED {
                        continue;
                    }
                    hits.push(ContactHit {
                        table_idx, frame, inv_frame: inv, item_pose, scale, seed: table.seed,
                        index, item, start, previous_wine: previous.and_then(|k| k.wine),
                        anchor_local, anchor_world, local_normal, t_hit, mass, restitution,
                    });
                }
            }
        }
        if hits.is_empty() {
            return;
        }
        hits.sort_by(|a, b| a.t_hit.total_cmp(&b.t_hit));

        let mut v_rem = v_linear;
        let v_init_speed = v_linear.length();
        let v_init_dir = v_linear.try_normalize().unwrap_or(Vec3::ZERO);
        let (mut impulse_total, mut weighted_point, mut weight_sum) = (Vec3::ZERO, Vec3::ZERO, 0_f32);
        let mut kicked_plates = Vec::new();
        let current_used = batch.used.get_or_insert_with(|| self.service_kicks_used());

        for hit in hits {
            if batch.pending.get(&hit.table_idx).is_some_and(|ks| ks.iter().any(|k| k.index as usize == hit.index))
                || (hit.start.is_none() && *current_used >= LIMIT)
            {
                continue;
            }
            let is_new_fixture = !batch.pending.contains_key(&hit.table_idx)
                && matches!(
                    self.hotel.service.tables[hit.table_idx].owner,
                    SurfaceOwner::Fixture(fi) if !self.mood.fixes.contains_key(&self.hotel.fixtures.all[fi].id)
                );
            if is_new_fixture && self.mood.fixes.len() + batch.new_fixtures >= crate::data::FIXTURE_LIMIT {
                continue;
            }
            if v_init_speed >= MIN_CONTACT_SPEED && hit.t_hit > 0.05 && v_rem.dot(v_init_dir) <= 0.05 * v_init_speed {
                break;
            }
            let hit_body_c = prev_c.lerp(curr_c, hit.t_hit);
            let v_eff = v_rem + omega.cross(hit.anchor_world - hit_body_c);
            let v_eff_speed = v_eff.length();
            if v_eff_speed < MIN_CONTACT_SPEED {
                continue;
            }

            let table_up = hit.frame.y_axis.truncate().normalize();
            let n_out = (hit.frame * hit.item_pose)
                .transform_vector3(hit.local_normal)
                .try_normalize()
                .unwrap_or_else(|| (-v_eff).try_normalize().unwrap_or(table_up));
            let v_in = (-v_eff).dot(n_out);
            if v_in < if hit.t_hit == 0. { 0.10 } else { 0.04 } {
                continue;
            }
            let mu = (body_mass * hit.mass) / (body_mass + hit.mass);
            let j_n_mag = (1. + hit.restitution) * mu * v_in;
            let v_tan = v_eff + n_out * v_in;
            // Coulomb-bounded tangential friction (never exceeds mu_f * |j_normal|).
            let mut j_body = n_out * j_n_mag + (-v_tan * (0.30 * mu)).clamp_length_max(0.35 * j_n_mag);
            let up_j = j_body.dot(table_up);
            let up_scale = if n_out.dot(table_up) > 0.5 { 0.65 } else { 0.25 };
            j_body += table_up * (up_j.max(0.) * up_scale - up_j);
            j_body = j_body.clamp_length_max(body_mass * (1. + hit.restitution) * v_eff_speed);
            v_rem += j_body / body_mass;
            impulse_total += j_body;
            let w = j_body.length();
            weighted_point += hit.anchor_world * w;
            weight_sum += w;

            let v_table = hit.inv_frame.transform_vector3(v_eff);
            let v_horiz = v_table.xz();
            let sep = (hit.anchor_local.xz() - hit.inv_frame.transform_point3(hit_body_c).xz()).normalize_or_zero();
            let dir = if v_horiz.length_squared() > 0.01 {
                (v_horiz.normalize() * 0.72 + sep * 0.28).normalize_or(v_horiz.normalize())
            } else if sep.length_squared() > 1e-4 {
                sep
            } else {
                Vec2::from_angle(hash(hit.index + 17) * TAU)
            };
            let transfer = ((1. + hit.restitution) * (body_mass / (body_mass + hit.mass))).clamp(0.18, 1.35);
            let speed = (v_horiz.length().max(v_table.y.abs() * 0.65) * transfer).clamp(0.22, 4.2);
            let lift = match hit.item.part {
                Part::Plate => (0.24 + 0.30 * speed).clamp(0.24, 1.35),
                Part::Silver(_) => (0.30 + 0.38 * speed).clamp(0.30, 1.65),
                Part::Linen(_) => (0.42 + 0.48 * speed).clamp(0.42, 1.95),
                Part::Glass(_) => (0.28 + 0.36 * speed).clamp(0.28, 1.65),
                Part::Candle(..) => (0.22 + 0.28 * speed).clamp(0.22, 1.25),
                Part::Bloom(_) => (0.48 + 0.52 * speed).clamp(0.48, 2.10),
                _ => 0.3,
            };
            let velocity = xz(dir * speed, lift);
            let extent = match hit.item.part {
                Part::Plate | Part::Candle(..) => 0.18,
                Part::Glass(_) => 0.15,
                _ => 0.13,
            };
            let mut travel = self.service_travel(hit.anchor_world, hit.frame, dir, hit.scale, extent);
            let broken = matches!(hit.item.part, Part::Glass(_)) && 0.5 * mu * v_in * v_in > 0.45;
            if broken {
                for j in 0..SHARDS {
                    let sv = shard(velocity, j).1.xz().normalize_or(dir);
                    travel = travel.min(self.service_travel(hit.anchor_world, hit.frame, sv, hit.scale, extent));
                }
                batch.response.glass.get_or_insert(hit.anchor_world);
            }
            batch.response.clatter |= matches!(
                hit.item.part,
                Part::Plate | Part::Silver(_) | Part::Glass(_) | Part::Candle(..)
            );
            let spin = (sep.perp_dot(v_horiz.normalize_or_zero()) * 4.5
                + (hash(hit.index * 11 + hit.seed as usize) - 0.5) * 3.2)
                .clamp(-6.5, 6.5);
            if is_new_fixture {
                batch.new_fixtures += 1;
            }
            batch.pending.entry(hit.table_idx).or_default().push(Kick {
                index: hit.index as u8,
                tick: self.step_no,
                velocity,
                gravity: acceleration(self.mood.gravity, hit.scale),
                travel,
                spin,
                broken,
                start: hit.start,
                wine: matches!(hit.item.part, Part::Glass(true))
                    .then(|| hit.previous_wine.unwrap_or(velocity.xz())),
            });
            *current_used += usize::from(hit.start.is_none());

            if hit.item.part == Part::Plate && hit.start.is_none() && hit.index.is_multiple_of(5) {
                kicked_plates.push(KickedPlate {
                    table_idx: hit.table_idx,
                    plate_idx: hit.index,
                    frame: hit.frame,
                    scale: hit.scale,
                    anchor_world: hit.anchor_world,
                    dir,
                    speed,
                    lift,
                    spin,
                });
            }
        }

        // Untouched napkin resting on a kicked plate tumbles instead of hovering.
        for kp in kicked_plates {
            let linen_idx = kp.plate_idx + 4;
            if *current_used >= LIMIT {
                break;
            }
            let Some(kicks) = batch.pending.get_mut(&kp.table_idx) else {
                continue;
            };
            let table = &self.hotel.service.tables[kp.table_idx];
            if !table.items.get(linen_idx).is_some_and(|it| matches!(it.part, Part::Linen(_)))
                || kicks.iter().any(|k| k.index as usize == linen_idx)
            {
                continue;
            }
            let spill = match table.owner {
                SurfaceOwner::Fixture(i) => self.hotel.fixtures.all[i].patch.spill.as_ref(),
                SurfaceOwner::Prop(i) => self.mood.props[i].finish.spill.as_ref(),
                SurfaceOwner::Room => None,
            };
            if spill.is_none_or(|s| !s.kicks.iter().any(|k| k.index as usize == linen_idx)) {
                kicks.push(Kick {
                    index: linen_idx as u8,
                    tick: self.step_no,
                    velocity: xz(kp.dir * (kp.speed * 0.55), (kp.lift * 0.65).max(0.24)),
                    gravity: acceleration(self.mood.gravity, kp.scale),
                    travel: self.service_travel(kp.anchor_world, kp.frame, kp.dir, kp.scale, 0.13),
                    spin: kp.spin * 0.7,
                    broken: false,
                    start: None,
                    wine: None,
                });
                *current_used += 1;
            }
        }

        if weight_sum > 1e-6 && impulse_total.length() > 1e-5 && impulse_total.is_finite() {
            let mut contact_w = weighted_point / weight_sum;
            let mut impulse = impulse_total;
            if let Some((map, rot)) = impulse_map {
                contact_w = map.transform_point3(contact_w);
                impulse = rot * impulse;
            }
            let local_pt = body.pose.inverse().transform_point3(contact_w);
            let clamped = match &body.custom {
                Some(c) => c.closest_local_point(local_pt),
                None => local_pt.clamp(-half, half),
            };
            batch.impulses.push((body.id, body.pose.transform_point3(clamped), impulse));
        }
    }
}

fn leg_velocity(
    prev_pose: Mat4,
    curr_pose: Mat4,
    prev_c: Vec3,
    curr_c: Vec3,
    bound_r: f32,
    explicit: Option<(Vec3, Vec3)>,
) -> Option<(Vec3, Vec3)> {
    if let Some((v, w)) = explicit {
        let min_sq = MIN_CONTACT_SPEED * MIN_CONTACT_SPEED;
        return (v.is_finite()
            && w.is_finite()
            && (v.length_squared() >= min_sq || w.length_squared() * bound_r * bound_r >= min_sq))
            .then_some((v, w));
    }
    if curr_pose == prev_pose {
        return None;
    }
    let delta = curr_c - prev_c;
    let disp_sq = delta.length_squared();
    if !disp_sq.is_finite() || disp_sq > MAX_SWEEP_STEP * MAX_SWEEP_STEP {
        return None;
    }
    let min_disp_sq = (MIN_CONTACT_SPEED * DT) * (MIN_CONTACT_SPEED * DT);
    let rot_delta_sq = (curr_pose.x_axis.truncate() - prev_pose.x_axis.truncate())
        .length_squared()
        .max((curr_pose.y_axis.truncate() - prev_pose.y_axis.truncate()).length_squared())
        .max((curr_pose.z_axis.truncate() - prev_pose.z_axis.truncate()).length_squared());
    if disp_sq < min_disp_sq && rot_delta_sq * bound_r * bound_r < min_disp_sq {
        return None;
    }
    let omega = if rot_delta_sq > 1e-8 {
        let mut q = (Quat::from_mat4(&curr_pose).normalize() * Quat::from_mat4(&prev_pose).normalize().inverse()).normalize();
        if q.w < 0. {
            q = -q;
        }
        let (axis, angle) = q.to_axis_angle();
        if angle > 1e-5 && axis.is_finite() { axis * (angle / DT) } else { Vec3::ZERO }
    } else {
        Vec3::ZERO
    };
    Some((delta / DT, omega))
}

fn setting_props(part: Part) -> (SettingVolume, f32, f32, f32) {
    use Part::*;
    use SettingVolume::{Box, Cylinder};
    match part {
        Plate => (Cylinder { r: 0.172, y_min: 0.001, y_max: 0.033 }, 0.45, 0.22, 0.02),
        Silver(_) => (Box { lo: vec3(-0.015, 0., -0.105), hi: vec3(0.015, 0.015, 0.105) }, 0.05, 0.18, 0.01),
        Linen(_) => (Box { lo: vec3(-0.046, 0., -0.110), hi: vec3(0.046, 0.064, 0.110) }, 0.03, 0.05, 0.017),
        Glass(full) => (Cylinder { r: 0.041, y_min: 0., y_max: 0.183 }, if full { 0.16 } else { 0.10 }, 0.20, 0.10),
        Candle(..) => (Cylinder { r: 0.064, y_min: 0., y_max: 0.226 }, 0.30, 0.20, 0.11),
        Bloom(_) => (Cylinder { r: 0.95, y_min: 0., y_max: 1.15 }, 0.015, 0.05, 0.035),
        _ => (Cylinder { r: 0.035, y_min: 0., y_max: 0.098 }, 0.05, 0.10, 0.048),
    }
}

fn segment_point_dist_sq(a: Vec3, b: Vec3, p: Vec3) -> f32 {
    let d = b - a;
    let dd = d.length_squared();
    let t = if dd > 1e-10 { ((p - a).dot(d) / dd).clamp(0., 1.) } else { 0. };
    (a + d * t - p).length_squared()
}

fn segment_aabb_hit(p0: Vec3, p1: Vec3, lo: Vec3, hi: Vec3) -> Option<(f32, Vec3)> {
    let d = p1 - p0;
    let (mut t_min, mut t_max) = (0_f32, 1_f32);
    let mut hit_axis = None;
    for axis in 0..3 {
        if d[axis].abs() < 1e-8 {
            if p0[axis] < lo[axis] || p0[axis] > hi[axis] {
                return None;
            }
        } else {
            let inv = 1. / d[axis];
            let (mut t0, mut t1, mut sign) = ((lo[axis] - p0[axis]) * inv, (hi[axis] - p0[axis]) * inv, -1_f32);
            if t0 > t1 {
                std::mem::swap(&mut t0, &mut t1);
                sign = 1.;
            }
            if t0 > t_min {
                t_min = t0;
                hit_axis = Some((axis, sign));
            }
            t_max = t_max.min(t1);
            if t_min > t_max {
                return None;
            }
        }
    }
    let normal = if let Some((axis, sign)) = hit_axis {
        let mut n = Vec3::ZERO;
        n[axis] = sign;
        n
    } else {
        // Already overlapping at t=0: pick the shallowest face normal.
        [
            (hi.y - p0.y, Vec3::Y), (p0.y - lo.y, -Vec3::Y),
            (hi.x - p0.x, Vec3::X), (p0.x - lo.x, -Vec3::X),
            (hi.z - p0.z, Vec3::Z), (p0.z - lo.z, -Vec3::Z),
        ]
        .into_iter()
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(Vec3::Y, |(_, n)| n)
    };
    Some((t_min, normal))
}

fn swept_setting_hit(
    volume: SettingVolume,
    to_item: Mat4,
    prev_pose: Mat4,
    curr_pose: Mat4,
    local_c: Vec3,
    half: Vec3,
    sphere: Option<f32>,
) -> Option<(f32, Vec3)> {
    let (m0, m1) = (to_item * prev_pose, to_item * curr_pose);
    let (p0, p1) = (m0.transform_point3(local_c), m1.transform_point3(local_c));
    let item_scale = to_item.x_axis.truncate().length();
    let h = match sphere {
        Some(r) => Vec3::splat(r * item_scale),
        None => {
            let ext = |m: Mat4| {
                m.x_axis.truncate().abs() * half.x
                    + m.y_axis.truncate().abs() * half.y
                    + m.z_axis.truncate().abs() * half.z
            };
            ext(m0).max(ext(m1))
        }
    };
    match volume {
        SettingVolume::Box { lo, hi } => segment_aabb_hit(p0, p1, lo - h, hi + h),
        SettingVolume::Cylinder { r, y_min, y_max } => {
            let d = p1 - p0;
            let (y_lo, y_hi) = (y_min - h.y, y_max + h.y);
            let (t_y0, t_y1, y_entered) = if d.y.abs() < 1e-8 {
                if p0.y < y_lo || p0.y > y_hi {
                    return None;
                }
                (0_f32, 1_f32, false)
            } else {
                let inv = 1. / d.y;
                let (mut t0, mut t1) = ((y_lo - p0.y) * inv, (y_hi - p0.y) * inv);
                if t0 > t1 {
                    std::mem::swap(&mut t0, &mut t1);
                }
                let (entered, t0, t1) = (t0 > 0., t0.max(0.), t1.min(1.));
                if t0 > t1 {
                    return None;
                }
                (t0, t1, entered)
            };
            let (a, d_xz) = (p0.xz(), d.xz());
            let dd = d_xz.length_squared();
            let t_closest = if dd > 1e-10 { (-a.dot(d_xz) / dd).clamp(t_y0, t_y1) } else { t_y0 };
            let q = a + d_xz * t_closest;
            let dir_n = q.try_normalize().or_else(|| d_xz.try_normalize()).unwrap_or(Vec2::X);
            let r_body = match sphere {
                Some(sr) => sr * item_scale,
                None => {
                    let support = |m: Mat4| {
                        m.x_axis.truncate().xz().dot(dir_n).abs() * half.x
                            + m.y_axis.truncate().xz().dot(dir_n).abs() * half.y
                            + m.z_axis.truncate().xz().dot(dir_n).abs() * half.z
                    };
                    support(m0).max(support(m1))
                }
            };
            let reach = r + r_body;
            if q.length_squared() > reach * reach {
                return None;
            }
            if (a + d_xz * t_y0).length_squared() <= reach * reach || dd <= 1e-10 {
                let normal = if y_entered {
                    if d.y < 0. { Vec3::Y } else { -Vec3::Y }
                } else {
                    let (pen_top, pen_bot, pen_rad) = (y_hi - p0.y, p0.y - y_lo, reach - a.length());
                    if pen_top <= pen_rad && pen_top <= pen_bot {
                        Vec3::Y
                    } else if pen_bot < pen_rad {
                        -Vec3::Y
                    } else {
                        a.try_normalize().map_or(Vec3::Y, |v| xz(v, 0.))
                    }
                };
                return Some((t_y0, normal));
            }
            let b_coef = a.dot(d_xz);
            let disc = (b_coef * b_coef - dd * (a.length_squared() - reach * reach)).max(0.);
            let t_hit = ((-b_coef - disc.sqrt()) / dd).clamp(t_y0, t_y1);
            let normal = (a + d_xz * t_hit).try_normalize().map_or(Vec3::Y, |v| xz(v, 0.));
            Some((t_hit, normal))
        }
    }
}
