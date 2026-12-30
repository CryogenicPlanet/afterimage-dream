//! Carry small loose rigid bodies across linked portal doorways while preserving
//! orientation, linear velocity, and angular velocity. Reject blocked exits back
//! onto the entry side so bodies never overlap-loop or exit into solid obstacles.
use super::Loose;
use crate::{
    data::xz,
    game::{DT, Game},
    navigation::Solid,
    portal::{Door, Link, Pair},
};
use glam::{Mat4, Quat, Vec2, Vec3, Vec3Swizzles, vec3};

const SEAM: f32 = 1e-5;
const EXIT_CLEARANCE: f32 = 0.006;
const JAMB: f32 = 0.20;
const LINTEL: f32 = 0.36;
const FIT_SLOP: f32 = 0.012;
const FLOOR_SLOP: f32 = 0.025;
const OVERLAP_EPS: f32 = 0.005;

fn door_local_x(door: Door, p: Vec2) -> f32 {
    Vec2::from_angle(door.yaw).rotate(p - door.p).x
}

fn body_local_bounds(b: &Loose) -> (Vec3, Vec3, Option<f32>) {
    match &b.custom {
        Some(c) => (c.bounds_min, c.bounds_max, c.sphere_radius),
        None => (-b.size * 0.5, b.size * 0.5, None),
    }
}

fn body_center(b: &Loose, pose: Mat4) -> Vec3 {
    let (lo, hi, sphere) = body_local_bounds(b);
    if sphere.is_some() {
        pose.w_axis.truncate()
    } else {
        pose.transform_point3((lo + hi) * 0.5)
    }
}

fn body_half_extent(b: &Loose, pose: Mat4, unit_axis: Vec3) -> f32 {
    let (lo, hi, sphere) = body_local_bounds(b);
    if let Some(r) = sphere {
        return r;
    }
    let half = (hi - lo) * 0.5;
    pose.x_axis.truncate().dot(unit_axis).abs() * half.x
        + pose.y_axis.truncate().dot(unit_axis).abs() * half.y
        + pose.z_axis.truncate().dot(unit_axis).abs() * half.z
}

fn body_world_aabb(b: &Loose, pose: Mat4) -> (Vec3, Vec3) {
    let (lo, hi, sphere) = body_local_bounds(b);
    if let Some(r) = sphere {
        let c = pose.w_axis.truncate();
        return (c - Vec3::splat(r), c + Vec3::splat(r));
    }
    let center = (lo + hi) * 0.5;
    let half = (hi - lo) * 0.5;
    let world_c = pose.transform_point3(center);
    let world_h = pose.x_axis.truncate().abs() * half.x
        + pose.y_axis.truncate().abs() * half.y
        + pose.z_axis.truncate().abs() * half.z;
    (world_c - world_h, world_c + world_h)
}

fn aabb_overlaps(a_lo: Vec3, a_hi: Vec3, b_lo: Vec3, b_hi: Vec3) -> bool {
    a_lo.cmplt(b_hi).all() && a_hi.cmpgt(b_lo).all()
}

struct Crossing {
    link: Link,
    t: f32,
    at: Vec3,
    prev_side: f32,
    local_x: f32,
    half_w: f32,
    half_h: f32,
    half_d: f32,
}

fn find_crossing(
    pairs: &[Pair],
    body: &Loose,
    prev_pose: Mat4,
    curr_pose: Mat4,
    vel: Vec3,
) -> Option<Crossing> {
    let prev_c = body_center(body, prev_pose);
    let curr_c = body_center(body, curr_pose);
    let mut best: Option<Crossing> = None;
    for link in pairs.iter().flat_map(Pair::links) {
        let a = link.entry.distance(prev_c.xz());
        let b = link.entry.distance(curr_c.xz());
        if a.abs() <= SEAM || a * b > 0. {
            continue;
        }
        // If the body stopped right on the plane, cross only when still moving into it.
        if b.abs() <= SEAM && vel.xz().dot(link.entry.normal()) * a.signum() >= -0.02 {
            continue;
        }
        let denom = a - b;
        let t = if denom.abs() <= 1e-7 {
            1.
        } else {
            (a / denom).clamp(0., 1.)
        };
        let at = prev_c.lerp(curr_c, t);
        let entry_right = link.entry.matrix().x_axis.truncate();
        let entry_normal = xz(link.entry.normal(), 0.);
        let half_w = body_half_extent(body, curr_pose, entry_right);
        let half_h = body_half_extent(body, curr_pose, Vec3::Y);
        let half_d = body_half_extent(body, curr_pose, entry_normal);
        let local_x = door_local_x(link.entry, at.xz());
        if local_x.abs() - half_w > link.entry.width * 0.5 + JAMB
            || at.y - half_h > link.entry.height + LINTEL
            || at.y + half_h < -0.05
        {
            continue;
        }
        if best.as_ref().is_none_or(|old| t < old.t) {
            best = Some(Crossing {
                link,
                t,
                at,
                prev_side: a.signum(),
                local_x,
                half_w,
                half_h,
                half_d,
            });
        }
    }
    best
}

impl Game {
    pub(crate) fn step_dynamics(&mut self) {
        self.pull_grip();
        let player_height = self.player_height();
        let player_teleport = self.world.sync_characters(
            &self.people,
            &self.set.present,
            self.hotel.bounds.is_none(),
            self.crossings,
            DT,
            self.time(),
        );
        let need_before = !self.world.bodies.is_empty()
            && (!self.mood.environment.portals.is_empty() || !self.hotel.service.tables.is_empty());
        let before: Vec<(i32, Mat4)> = if need_before {
            self.world.bodies.iter().map(|b| (b.id, b.pose)).collect()
        } else {
            Vec::new()
        };
        self.world.step_with_player(
            self.camera.p,
            self.feet,
            player_height,
            player_teleport,
            DT,
            self.time(),
        );
        let portal_legs = if !self.mood.environment.portals.is_empty() && !before.is_empty() {
            self.carry_loose_portals(&before)
        } else {
            Vec::new()
        };
        if !self.hotel.service.tables.is_empty() && !before.is_empty() {
            let time = self.time();
            let service = self.contact_service(&before, &portal_legs);
            if let Some(at) = service.glass {
                self.world
                    .push_service_contact(time, service.glass_body, at, true);
            }
            if let Some(at) = service.clatter_at {
                self.world
                    .push_service_contact(time, service.clatter_body, at, false);
            }
        }
    }

    fn carry_loose_portals(
        &mut self,
        before: &[(i32, Mat4)],
    ) -> Vec<crate::hotel::service::SweepLeg> {
        let portals = self.mood.environment.portals.clone();
        let mut legs = Vec::new();
        if portals.is_empty() {
            return legs;
        }
        let interp_pose = |a: Mat4, b: Mat4, t: f32| {
            let p = a.w_axis.truncate().lerp(b.w_axis.truncate(), t);
            let r = Quat::from_mat4(&a)
                .normalize()
                .slerp(Quat::from_mat4(&b).normalize(), t);
            (p, r, Mat4::from_rotation_translation(r, p))
        };
        for idx in 0..self.world.bodies.len() {
            let id = self.world.bodies[idx].id;
            let Some(&(_, prev_pose)) = before.iter().find(|&&(k, _)| k == id) else {
                continue;
            };
            let curr_pose = self.world.bodies[idx].pose;
            if curr_pose == prev_pose {
                continue;
            }
            let (vel, spin) = self.world.engine.velocity(id);
            let Some(hit) =
                find_crossing(&portals, &self.world.bodies[idx], prev_pose, curr_pose, vel)
            else {
                continue;
            };
            let entry = hit.link.entry;
            let fits_width = hit.half_w * 2. <= entry.width - 0.01
                && hit.local_x.abs() + hit.half_w <= entry.width * 0.5 + FIT_SLOP;
            let fits_height = hit.half_h * 2. <= entry.height - 0.01
                && hit.at.y - hit.half_h >= -FLOOR_SLOP
                && hit.at.y + hit.half_h <= entry.height + FIT_SLOP;
            let (entry_pos, entry_rot, entry_pose) = interp_pose(prev_pose, curr_pose, hit.t);
            if fits_width && fits_height {
                let rot_delta = Quat::from_rotation_y(hit.link.yaw);
                let curr_pos = curr_pose.w_axis.truncate();
                let curr_rot = Quat::from_mat4(&curr_pose).normalize();
                let mut new_pos = hit.link.map.transform_point3(curr_pos);
                let new_rot = (rot_delta * curr_rot).normalize();
                // A rotation can round a vector at the native speed limit
                // up by a few ULPs. Keep the transfer inside Jolt's limits.
                let new_vel = (rot_delta * vel).clamp_length_max(499.99);
                let new_spin = (rot_delta * spin).clamp_length_max(79.999);

                // Keep the exited center unambiguously past the exit seam so Jolt
                // contact slop or resting jitter cannot bounce it back into a loop.
                let exit_side = hit.prev_side;
                let new_center = body_center(
                    &self.world.bodies[idx],
                    Mat4::from_rotation_translation(new_rot, new_pos),
                );
                let exit_dist = hit.link.exit.distance(new_center.xz()) * exit_side;
                if exit_dist < EXIT_CLEARANCE {
                    new_pos +=
                        xz(hit.link.exit.normal(), 0.) * ((EXIT_CLEARANCE - exit_dist) * exit_side);
                }

                if let Some(adjusted_pos) = self.portal_exit_clear(idx, &hit, new_pos, new_rot)
                    && self
                        .world
                        .engine
                        .teleport(id, adjusted_pos, new_rot, new_vel, new_spin)
                {
                    let exit_end_pose = Mat4::from_rotation_translation(new_rot, adjusted_pos);
                    self.world.bodies[idx].pose = exit_end_pose;
                    if self.world.grip.is_some_and(|grip| grip.id == id) {
                        self.release_grip();
                    }
                    let exit_start_pose = Mat4::from_rotation_translation(
                        (rot_delta * entry_rot).normalize(),
                        hit.link.map.transform_point3(entry_pos),
                    );
                    legs.push(crate::hotel::service::SweepLeg {
                        body_idx: idx,
                        prev_pose,
                        curr_pose: entry_pose,
                        velocity: Some((vel, spin)),
                        impulse_map: Some(crate::hotel::service::ImpulseMap::Portal(
                            hit.link.map,
                            rot_delta,
                        )),
                    });
                    legs.push(crate::hotel::service::SweepLeg {
                        body_idx: idx,
                        prev_pose: exit_start_pose,
                        curr_pose: exit_end_pose,
                        velocity: Some((new_vel, new_spin)),
                        impulse_map: None,
                    });
                    continue;
                }
                let blocked = self.bounce_at_portal_entry(
                    idx,
                    hit.link.entry,
                    hit.prev_side,
                    prev_pose,
                    vel,
                    spin,
                );
                legs.push(crate::hotel::service::SweepLeg {
                    body_idx: idx,
                    prev_pose,
                    curr_pose: entry_pose,
                    velocity: Some((vel, spin)),
                    impulse_map: blocked.map(|(outward, restitution)| {
                        crate::hotel::service::ImpulseMap::Blocked {
                            outward,
                            restitution,
                        }
                    }),
                });
            } else if hit.local_x.abs() < entry.width * 0.5 + 0.02
                && hit.at.y - hit.half_h < entry.height + LINTEL
            {
                // Center crossed inside the aperture/lintel without fitting cleanly:
                // keep the body on the entry side instead of leaking behind the door.
                let blocked = self.bounce_at_portal_entry(
                    idx,
                    hit.link.entry,
                    hit.prev_side,
                    prev_pose,
                    vel,
                    spin,
                );
                legs.push(crate::hotel::service::SweepLeg {
                    body_idx: idx,
                    prev_pose,
                    curr_pose: entry_pose,
                    velocity: Some((vel, spin)),
                    impulse_map: blocked.map(|(outward, restitution)| {
                        crate::hotel::service::ImpulseMap::Blocked {
                            outward,
                            restitution,
                        }
                    }),
                });
            }
        }
        legs
    }

    fn bounce_at_portal_entry(
        &mut self,
        idx: usize,
        entry: Door,
        prev_side: f32,
        prev_pose: Mat4,
        vel: Vec3,
        spin: Vec3,
    ) -> Option<(Vec3, f32)> {
        let b = &mut self.world.bodies[idx];
        let outward = xz(entry.normal(), 0.) * prev_side;
        let vn = vel.dot(outward);
        let restitution = b.prop.loose.as_ref().map_or(0.16, |s| s.restitution);
        let next_vel = if vn < 0. {
            vel - outward * ((1. + restitution) * vn)
        } else {
            vel + outward * 0.05
        };
        let prev_pos = prev_pose.w_axis.truncate();
        let prev_rot = Quat::from_mat4(&prev_pose).normalize();
        if self
            .world
            .engine
            .teleport(b.id, prev_pos, prev_rot, next_vel, spin * 0.85)
        {
            b.pose = prev_pose;
            return Some((outward, restitution));
        }
        None
    }

    fn portal_exit_clear(
        &self,
        idx: usize,
        hit: &Crossing,
        mut new_pos: Vec3,
        new_rot: Quat,
    ) -> Option<Vec3> {
        let b = &self.world.bodies[idx];
        let (mut min, mut max) =
            body_world_aabb(b, Mat4::from_rotation_translation(new_rot, new_pos));
        let [left, back, right, front] = self.hotel.bounds.unwrap_or([-23.75, -16.7, 23.75, 16.7]);
        if min.x < left || max.x > right || min.z < back || max.z > front {
            return None;
        }
        // Match loose spawn behavior onto shallow floor covers (rugs/runners) at the exit.
        let mut cover_top = 0_f32;
        for s in &self.nav.solids {
            let top = s.top();
            if top > cover_top && top <= Solid::FLOOR_COVER {
                let s_lo = s.center.xz() - s.size.xz() * 0.5;
                let s_hi = s.center.xz() + s.size.xz() * 0.5;
                if min.xz().cmplt(s_hi).all() && max.xz().cmpgt(s_lo).all() {
                    cover_top = top;
                }
            }
        }
        let mut lift = 0_f32;
        if min.y < cover_top {
            let delta = cover_top - min.y;
            if delta > Solid::FLOOR_COVER + FLOOR_SLOP {
                return None;
            }
            lift = delta;
            new_pos.y += lift;
            min.y += lift;
            max.y += lift;
        }
        if min.y < -FLOOR_SLOP || max.y > hit.link.exit.height + FIT_SLOP {
            return None;
        }

        let eps = ((max - min) * 0.25).min(Vec3::splat(OVERLAP_EPS));
        let test_lo = min + eps;
        let test_hi = max - eps;

        for s in &self.nav.solids {
            if s.top() <= Solid::FLOOR_COVER && s.top() <= min.y + OVERLAP_EPS {
                continue;
            }
            let half = s.size * 0.5;
            if aabb_overlaps(test_lo, test_hi, s.center - half, s.center + half) {
                return None;
            }
        }

        // Sweep from the exit plane through the destination footprint so fast
        // steps or thin walls cannot tunnel through an obstructed exit.
        let exit_out = xz(hit.link.exit.normal(), 0.) * hit.prev_side;
        let out_center = hit.link.map.transform_point3(hit.at) + Vec3::Y * lift;
        let dest_center = body_center(b, Mat4::from_rotation_translation(new_rot, new_pos));
        let seg_a = out_center + exit_out * 0.002;
        let probe_end = dest_center + exit_out * (hit.half_d - OVERLAP_EPS).max(0.);
        let delta = probe_end - seg_a;
        let len = delta.length();
        if len > 0.003 {
            if !self.nav.clear_segment(seg_a, probe_end) {
                return None;
            }
            let dir = delta / len;
            // Clear the visual 22 mm portal sill on low floor-hugging props.
            let ray_y = seg_a.y.max(Solid::FLOOR_COVER + 0.01);
            let ray_a = vec3(seg_a.x, ray_y, seg_a.z);
            if self.hotel.surface_except(ray_a, dir, len, None).is_some()
                || self.fleet.surface_hit(seg_a, dir, len).is_some()
            {
                return None;
            }
        }
        if max.y > min.y + 0.01
            && self
                .fleet
                .surface_hit(
                    vec3(dest_center.x, max.y, dest_center.z),
                    Vec3::NEG_Y,
                    max.y - min.y,
                )
                .is_some()
        {
            return None;
        }

        for (j, other) in self.world.bodies.iter().enumerate() {
            if j == idx {
                continue;
            }
            let s = other.reservation_solid();
            let half = s.size * 0.5;
            if aabb_overlaps(test_lo, test_hi, s.center - half, s.center + half) {
                return None;
            }
        }

        let p_lo = vec3(self.camera.p.x - 0.27, self.feet, self.camera.p.y - 0.27);
        let p_hi = vec3(
            self.camera.p.x + 0.27,
            self.feet + self.player_height(),
            self.camera.p.y + 0.27,
        );
        if aabb_overlaps(test_lo, test_hi, p_lo, p_hi) {
            return None;
        }

        let has_runner = self.hotel.bounds.is_none();
        let now = self.time();
        for (i, person) in self.people.iter().enumerate() {
            if !self.set.present[i] {
                continue;
            }
            let (c_lo, c_hi) = super::characters::world_aabb(i, person, has_runner, now);
            if aabb_overlaps(test_lo, test_hi, c_lo, c_hi) {
                return None;
            }
        }

        Some(new_pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;
    use glam::vec2;

    const BALL_PARTS: &str = "[oval('brass',[0,0.12,0],[0.24,0.24,0.24])]";
    const BLOCK_PARTS: &str = "[box('wood',[0,0.10,0],[0.20,0.20,0.34],0.008)]";

    fn room() -> Game {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        g.automatic = false;
        g.set.present.fill(false);
        g.camera.p = vec2(-8., 8.);
        g.cut_camera();
        g
    }

    fn tick(g: &mut Game, frames: usize) {
        for _ in 0..frames {
            g.tick();
        }
    }

    fn find_body<'a>(g: &'a Game, name: &str) -> &'a Loose {
        g.world
            .bodies
            .iter()
            .find(|b| b.prop.name() == name)
            .unwrap_or_else(|| panic!("missing loose body '{name}'"))
    }

    #[test]
    fn loose_prop_crosses_rotated_portal_carrying_pose_linear_and_angular_velocity() {
        let mut g = room();
        // Portal A at (0, 2, yaw 0°: normal +Z) linked to Portal B at (15, 2, yaw 90°: normal +X).
        // Link yaw is 90° - 0° - 180° = -90° around Y: (0,0,-1) -> (+1,0,0), (-1,0,0) -> (0,0,-1).
        g.rule("portal([0,2,0],[15,2,90],{width:2,height:2.8})", 0)
            .unwrap();
        g.rule(
            &format!(
                "const p=craft('Spinner',0,2.7,{BLOCK_PARTS}); styleProp('Spinner',0,2.7,{{lift:0.8,yaw:15}}); loose(p,{{velocity:[0,0,-4.5],spin:[-8,12,0],linearDamping:0,angularDamping:0}});"
            ),
            0,
        )
        .unwrap();
        let id = find_body(&g, "Spinner").id;
        let pre_pose = find_body(&g, "Spinner").pose;
        let (pre_vel, pre_spin) = g.world.engine.velocity(id);
        assert!(pre_vel.z < -4.0 && pre_spin.x < -7.5 && pre_spin.y > 11.5);

        let mut crossed = false;
        let mut post_vel = Vec3::ZERO;
        let mut post_spin = Vec3::ZERO;
        let mut post_pose = Mat4::IDENTITY;
        let mut pre_cross_pose = pre_pose;
        let mut pre_cross_vel = pre_vel;
        let mut pre_cross_spin = pre_spin;
        for _ in 0..40 {
            let b = find_body(&g, "Spinner");
            let p = b.pose;
            let (v, w) = g.world.engine.velocity(id);
            g.tick();
            let after = find_body(&g, "Spinner");
            if after.pose.w_axis.x > 10. {
                crossed = true;
                pre_cross_pose = p;
                pre_cross_vel = v;
                pre_cross_spin = w;
                post_pose = after.pose;
                (post_vel, post_spin) = g.world.engine.velocity(id);
                break;
            }
        }
        assert!(crossed, "expected Spinner to cross portal A -> B");
        let link = g.mood.environment.portals[0].links()[0];
        let rot_delta = Quat::from_rotation_y(link.yaw);

        // Velocity rotated by link.yaw (-90°): -Z becomes +X.
        assert!(
            post_vel.x > 4.0 && post_vel.z.abs() < 0.5,
            "post_vel={post_vel:?} pre={pre_cross_vel:?}"
        );
        // Angular velocity rotated by link.yaw (-90°): (-8, 12, 0) -> (0, 12, -8).
        let expected_spin = rot_delta * pre_cross_spin;
        assert!(
            post_spin.distance(expected_spin) < 0.6,
            "post_spin={post_spin:?} expected={expected_spin:?}"
        );
        // Orientation rotated by link.yaw relative to entry orientation.
        let expected_x = rot_delta * pre_cross_pose.x_axis.truncate();
        assert!(
            post_pose.x_axis.truncate().dot(expected_x) > 0.9,
            "post x={:?} expected={expected_x:?} pre={:?}",
            post_pose.x_axis.truncate(),
            pre_cross_pose.x_axis.truncate()
        );

        // Keep stepping: body continues cleanly away from exit B without overlap looping back to A.
        tick(&mut g, 20);
        let settled = find_body(&g, "Spinner").pose.w_axis.truncate();
        assert!(
            settled.x > 15.6,
            "body should continue moving away from exit B without looping: {settled:?}"
        );
    }

    #[test]
    fn slow_rolling_sphere_crosses_unambiguously_without_ping_pong_looping() {
        let mut g = room();
        g.rule("portal([0,2,0],[15,2,180],{width:2,height:2.8})", 0)
            .unwrap();
        g.rule(
            &format!(
                "const b=craft('Orb',0,2.45,{BALL_PARTS}); loose(b,{{collider:'sphere',velocity:[0,0,-1.2],spin:[-10,0,0],friction:0.4,linearDamping:0.05}});"
            ),
            0,
        )
        .unwrap();
        let mut switches = 0;
        let mut on_b = false;
        for _ in 0..90 {
            g.tick();
            let x = find_body(&g, "Orb").pose.w_axis.x;
            let now_b = x > 8.;
            if now_b != on_b {
                switches += 1;
                on_b = now_b;
            }
        }
        assert_eq!(
            switches, 1,
            "expected exactly one unambiguous portal crossing"
        );
        let end = find_body(&g, "Orb").pose.w_axis.truncate();
        assert!(end.x > 14. && end.z < 1.8, "end={end:?}");
    }

    #[test]
    fn blocked_portal_exit_prevents_entering_wall_and_bounces_back_on_entry_side() {
        let mut g = room();
        g.rule("portal([0,2,0],[15,2,0],{width:2,height:2.8})", 0)
            .unwrap();
        // Inject a solid static wall right across the +Z exit side of portal B.
        g.nav.solids.push(Solid::base(15., 2.12, 2.2, 2.8, 0.14));
        g.rule(
            &format!(
                "const b=craft('BlockedBall',0,2.6,{BALL_PARTS}); styleProp('BlockedBall',0,2.6,{{lift:0.6}}); loose(b,{{collider:'sphere',velocity:[0,0,-5],restitution:0.4}});"
            ),
            0,
        )
        .unwrap();
        // Re-add the exit wall after g.rule rebuilds nav.
        g.nav.solids.push(Solid::base(15., 2.12, 2.2, 2.8, 0.14));
        for _ in 0..30 {
            g.tick();
            let p = find_body(&g, "BlockedBall").pose.w_axis.truncate();
            // Must never exit into the wall at B (x ~ 15), and must never leak physically behind A (z < 1.95).
            assert!(p.x < 5., "body should not enter blocked exit B: {p:?}");
            assert!(p.z > 1.95, "body should stay on entry +Z side of A: {p:?}");
        }
        let id = find_body(&g, "BlockedBall").id;
        let (v, _) = g.world.engine.velocity(id);
        assert!(
            v.z >= -0.05,
            "body should rebound away from blocked portal: v={v:?}"
        );
    }

    #[test]
    fn lintel_and_exit_prop_block_unsafe_portal_crossings() {
        let mut g = room();
        g.rule("portal([0,2,0],[15,2,0],{width:2,height:2.0})", 0)
            .unwrap();
        // High ball hitting the lintel at y = 2.08 must rebound on the entry side, not teleport.
        g.rule(
            &format!(
                "const hi=craft('HighBall',0,2.4,{BALL_PARTS}); styleProp('HighBall',0,2.4,{{lift:1.96}}); loose(hi,{{collider:'sphere',velocity:[0,0.4,-4],restitution:0.3}});"
            ),
            0,
        )
        .unwrap();
        // Second ball parked directly at exit B blocks an incoming low ball from overlapping it.
        g.rule(
            &format!(
                "const blocker=craft('ExitBlocker',15,2.08,{BALL_PARTS}); loose(blocker,{{collider:'sphere'}}); \
                 const low=craft('LowBall',0,2.4,{BALL_PARTS}); loose(low,{{collider:'sphere',velocity:[0,0,-3.5],restitution:0.3}});"
            ),
            0,
        )
        .unwrap();
        for _ in 0..25 {
            g.tick();
            let hi = find_body(&g, "HighBall").pose.w_axis.truncate();
            let low = find_body(&g, "LowBall").pose.w_axis.truncate();
            assert!(hi.x < 5. && hi.z > 1.95, "HighBall clipped lintel: {hi:?}");
            assert!(
                low.x < 5. && low.z > 1.95,
                "LowBall should not telefrag ExitBlocker: {low:?}"
            );
        }
    }

    #[test]
    fn blast_and_impulse_do_not_leak_behind_portal_but_reach_connected_exit() {
        let mut g = room();
        // Portal A at (0, 2, yaw 0°), Portal B at (15, 2, yaw 0°).
        // Front of A is z > 2, physically behind A is z < 2.
        // Connected space across A -> B is z > 2 near x = 15.
        g.rule("portal([0,2,0],[15,2,0],{width:2,height:2.8})", 0)
            .unwrap();
        g.rule(
            &format!(
                "const behind=craft('BehindA',0,1.6,{BALL_PARTS}); loose(behind,{{collider:'sphere',mass:1}}); \
                 const closeBehind=craft('CloseBehindA',0.35,1.87,{BALL_PARTS}); loose(closeBehind,{{collider:'sphere',mass:1}}); \
                 const connected=craft('AtExitB',15,2.5,{BALL_PARTS}); loose(connected,{{collider:'sphere',mass:1}});"
            ),
            0,
        )
        .unwrap();
        tick(&mut g, 20);
        let behind_before = find_body(&g, "BehindA").pose.w_axis.truncate();
        let close_before = find_body(&g, "CloseBehindA").pose.w_axis.truncate();
        let conn_before = find_body(&g, "AtExitB").pose.w_axis.truncate();

        // Blast right in front of portal A (only 3 cm from the portal plane!) with radius 3 m.
        g.rule("blast({x:0,y:0.25,z:2.03},3,1.8)", 0).unwrap();
        tick(&mut g, 20);

        let behind_after = find_body(&g, "BehindA").pose.w_axis.truncate();
        let close_after = find_body(&g, "CloseBehindA").pose.w_axis.truncate();
        let conn_after = find_body(&g, "AtExitB").pose.w_axis.truncate();

        assert!(
            behind_after.distance(behind_before) < 0.01,
            "blast leaked physically behind portal A: {behind_before:?} -> {behind_after:?}"
        );
        assert!(
            close_after.distance(close_before) < 0.01,
            "close blast leaked behind portal A: {close_before:?} -> {close_after:?}"
        );
        assert!(
            conn_after.z > conn_before.z + 0.15,
            "blast should push connected prop out of exit B: {conn_before:?} -> {conn_after:?}"
        );

        // Now test directed impulse right in front of A pointing into A ([0, 0, -1]).
        // Across A -> B (both yaw 0°, link yaw = -180°), [0, 0, -1] maps to [0, 0, +1] at B.
        tick(&mut g, 30);
        let behind_i0 = find_body(&g, "BehindA").pose.w_axis.truncate();
        let conn_i0 = find_body(&g, "AtExitB").pose.w_axis.truncate();
        g.rule("impulse({x:0,y:0.25,z:2.02},2.0,4.5,[0,0,-1])", 0)
            .unwrap();
        tick(&mut g, 15);
        let behind_i1 = find_body(&g, "BehindA").pose.w_axis.truncate();
        let conn_i1 = find_body(&g, "AtExitB").pose.w_axis.truncate();
        assert!(
            behind_i1.distance(behind_i0) < 0.01,
            "directed impulse leaked behind portal A: {behind_i0:?} -> {behind_i1:?}"
        );
        assert!(
            conn_i1.z > conn_i0.z + 0.1,
            "directed impulse should carry through A -> B: {conn_i0:?} -> {conn_i1:?}"
        );

        // A wall shielding exit B (outside approach clearance) blocks the portal-routed blast.
        g.rule("create('wall',15,3.0)", 0).unwrap();
        g.rule(
            &format!(
                "const shielded=craft('ShieldedAtB',15,3.6,{BALL_PARTS}); loose(shielded,{{collider:'sphere',mass:1}});"
            ),
            0,
        )
        .unwrap();
        tick(&mut g, 15);
        let shielded_before = find_body(&g, "ShieldedAtB").pose.w_axis.truncate();
        g.rule("blast({x:0,y:0.25,z:2.05},4,2.0)", 0).unwrap();
        tick(&mut g, 15);
        let shielded_after = find_body(&g, "ShieldedAtB").pose.w_axis.truncate();
        assert!(
            shielded_after.distance(shielded_before) < 0.01,
            "blast routed through portal should still be blocked by exit-side cover: {shielded_before:?} -> {shielded_after:?}"
        );
    }
}
