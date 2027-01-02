use super::*;
use crate::impact;
use dream_scenery::vista::Ground;

impl Run {
    /// A delayed departure is temporary. A stopped motor or a one-way
    /// route at its destination will block a passage until the next edit.
    fn stopped(&self) -> bool {
        self.kick == 0.
            && (self.spec.speed == 0.
                || self.spec.rate == 0.
                || (self.spec.travel == Travel::Once && self.arrived))
    }
}

impl Fleet {
    /// Fit the opening shot from dry ground. Previewing a copy keeps grades,
    /// delayed starts and shuttle reversals on the same clock as the show.
    pub fn vantage(&self, name: &str, view: &Vista, time: f32) -> Result<(Vec2, Ground, Vec3)> {
        use crate::data::{bearing, xz};
        use dream_scenery::vista::Target;
        let Some(r) = self.find(name) else {
            bail!("There is no motion named {name}. Use its exact name.");
        };
        let mut preview = Self {
            runs: vec![r.clone()],
            parked: vec![],
            view: self.view.clone(),
            site: self.site,
        };
        // The body and its moving joints have separate local bounds.
        let mut bounds = vec![];
        for mesh in &r.model.meshes {
            let vertices = mesh.model.parts.iter().flat_map(|p| &p.vertices);
            let half = vertices
                .map(|v| (Vec3::from(v.position) - mesh.center).abs())
                .fold(Vec3::ZERO, Vec3::max);
            bounds.push(half);
        }
        // Frame the full sphere through all future XYZW rotations.
        if let Body::Wire(wire) = &r.spec.body {
            bounds.push(r.model.extent - wire.center().abs());
        }
        let mut corners = vec![];
        let mut sights = vec![];
        let size = r.model.extent * r.scale;
        // Keep the first copy in frame at launch, 0.75s and 1.5s.
        for tick in 0..=90 {
            let t = time + tick as f32 * crate::game::DT;
            if tick > 0 {
                preview.advance(t);
            }
            if tick % 45 != 0 {
                continue;
            }
            let run = &preview.runs[0];
            let mut include = |c: Vec3, f: Frame, half: Vec3| {
                for x in [-1., 1.] {
                    for y in [-1., 1.] {
                        let d = f.to.transform_vector3(half * vec3(x, y, 1.));
                        corners.extend([(tick, c - d), (tick, c + d)]);
                    }
                }
            };
            let q = run.focus();
            if matches!(run.spec.body, Body::Wire(_)) {
                include(q, run.frames[0], bounds[0]);
            } else {
                for ((mesh, f), half) in run.frames().zip(&bounds) {
                    include(f.to.transform_point3(mesh.center), f, *half);
                }
            }
            let end = run.frames[0].to.z_axis.truncate() * bounds[0].z * 0.85;
            sights.extend([q, q - end, q + end].map(|p| (p, t)));
        }
        let last = preview.runs[0].focus();
        let center = (r.focus() + last) * 0.5;
        let shift = last.xz() - r.focus().xz();
        let tangent = r.path.sample(r.distance as f32).forward.xz();
        let dir = shift.normalize_or(tangent.normalize_or(Vec2::Y));
        let range = (size.z + 0.5 * shift.length() + size.x)
            .max(size.y)
            .clamp(2., 42.);
        let nearby: Vec<_> = view
            .parcels
            .iter()
            .filter(|lot| {
                matches!(lot.kind, "tree" | "lamp")
                    && !lot.range.is_empty()
                    && lot.center.xz().distance_squared(center.xz()) < (4. * range).powi(2)
            })
            .collect();
        let streets: Vec<_> = self
            .runs
            .iter()
            .flat_map(|r| r.track.streets.iter().copied())
            .collect();
        let posts = crate::thoroughfare::lamp_sites(view, &streets, time);
        let on_track = |point: Vec2| {
            self.runs.iter().any(|run| {
                if !run.spec.rails && !std::ptr::eq(run, r) {
                    return false;
                }
                let near = run.path.nearest(xz(point, 0.));
                let margin = run.model.extent.x.max(1.3) * run.scale + 0.6;
                run.path.sample(near).p.xz().distance(point) < margin
            })
        };
        let mut spots = vec![];
        for side in [-1., 1.] {
            let across = dir.perp() * side;
            for degrees in [8, 12].into_iter().chain((18..=162).step_by(6)) {
                let (x, z) = (degrees as f32).to_radians().sin_cos();
                let radial = dir * z + across * x;
                for step in [1.05, 1.16, 1.27, 1.38, 1.5, 1.64, 1.82, 2., 2.3, 2.7, 3.3] {
                    let depth = step * range;
                    let point = center.xz() + radial * depth;
                    let Some(g) = view.ground(point, time, false) else {
                        continue;
                    };
                    if g.water || self.blocked(point, g.floor) || on_track(point) {
                        continue;
                    }
                    let eye = xz(point, g.floor + 1.63);
                    // The near end is larger in perspective. Bisect the
                    // outermost sight angles instead of aiming at the pivot.
                    let mut left = 0.0f32;
                    let mut right = 0.0f32;
                    for &(_, p) in &corners {
                        let d = p.xz() - point;
                        let slope = (-radial).perp_dot(d) / (-radial).dot(d).max(0.001);
                        left = left.min(slope);
                        right = right.max(slope);
                    }
                    let (s, c) = ((left.atan() + right.atan()) * 0.5).sin_cos();
                    let forward = -radial * c - radial.perp() * s;
                    let pitch = (center.y - eye.y).atan2(depth).clamp(-0.77, 0.77);
                    let matrix = crate::stage::Camera {
                        p: point,
                        eye: eye.y,
                        pitch,
                        yaw: bearing(-forward),
                        roll: 0.,
                    }
                    .matrix(16, 10);
                    // Leave ten percent at each edge on a 16:10 display.
                    let mut fill = 0.0f32;
                    let mut middle = Vec2::new(f32::INFINITY, f32::NEG_INFINITY);
                    for &(tick, p) in &corners {
                        let q = matrix * p.extend(1.);
                        let xy = Vec2::new(q.x, q.y) / q.w.max(0.001);
                        fill = fill.max(xy.abs().max_element());
                        if tick == 45 {
                            middle.x = middle.x.min(xy.x);
                            middle.y = middle.y.max(xy.x);
                        }
                    }
                    let mut cost = (fill - 0.80).abs()
                        + if g.bridge.is_some() { 0.35 } else { 0. }
                        + (fill - 0.85).max(0.) * 20.
                        - (middle.y - middle.x) * 0.55
                        + (z - 0.5).abs() * 0.62
                        + pitch.abs() * 0.35;
                    let width = ((right.atan() - left.atan()) * 0.5).tan();
                    // A thin post, or the hanging edge of a tree, can mask a
                    // silhouette between the rays. Penalize its angular width.
                    for lot in &nearby {
                        let a = lot.center.xz() - point;
                        if a.dot(across) > lot.half.x
                            || (lot.center.xz() - center.xz()).dot(across) < size.x * 0.8
                            || a.length_squared() > (depth + range).powi(2)
                        {
                            continue;
                        }
                        let d = forward.dot(a);
                        let radius = lot.half.x * if lot.kind == "tree" { 0.66 } else { 1. };
                        if d < -radius
                            || (lot.center.y - eye.y - d * pitch.tan()).abs()
                                > lot.half.y + size.y * 0.5
                        {
                            continue;
                        }
                        let overlap =
                            (width * d + radius - forward.perp_dot(a).abs()).clamp(0., 2. * radius);
                        cost += 2. * overlap / d.max(0.5);
                    }
                    for lamp in &posts {
                        let a = lamp.xz() - point;
                        let d = forward.dot(a);
                        if a.length_squared() < 0.36 {
                            cost += 4.;
                        }
                        if d > 0.
                            && d < depth
                            && forward.perp_dot(a).abs() < 0.73 * width * d + 0.09
                        {
                            cost += 0.5;
                        }
                    }
                    let focus = xz(point + forward * depth, center.y);
                    spots.push((cost, eye, g, focus));
                }
            }
        }
        // Spend exact terrain, foundation and animated parcel rays only on
        // the shortlist. A ray through a tree crown hits a conservative box.
        spots.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let mut best = None;
        let mut low = f32::INFINITY;
        for (mut cost, eye, g, focus) in spots.into_iter().take(32) {
            if cost >= low {
                break;
            }
            for &(target, t) in &sights {
                let ray = target - eye;
                let depth = ray.length();
                let unit = ray / depth;
                if view.surface_hit(eye, unit, depth).is_some()
                    || view.foundation_hit(eye, unit).is_some_and(|d| d < depth)
                {
                    cost += 0.7;
                } else if let Some(hit) = view.target(eye, unit, t, depth) {
                    cost += match hit {
                        Target::Lot(p) if p.kind == "tree" => 0.042,
                        Target::Lot(p) if p.kind == "bridge" => 0.08,
                        _ => 0.35,
                    };
                }
                if cost >= low {
                    break;
                }
            }
            if cost < low {
                low = cost;
                best = Some((eye.xz(), g, focus));
            }
        }
        best.ok_or_else(|| {
            anyhow::anyhow!(
                "No open viewpoint outside by {name}. Leave out watch() to see this from inside."
            )
        })
    }
    pub fn blocked(&self, p: Vec2, y: f32) -> bool {
        let feet = crate::data::xz(p, y);
        self.runs.iter().any(|r| r.blocks(feet, None))
    }
}

const R: f32 = 0.23;
const H: f32 = 1.77;

/// The room's personal space already allows for wider clothing. Subtract
/// the player's radius to get the clearance against a solid surface.
pub(super) fn stride(id: usize) -> f32 {
    crate::game::clearance(id) - R
}

impl Run {
    /// For an edit, ignore only the individual solids already at this pose.
    /// A retime can keep a contact, and an unchanged spec can move on a refit.
    fn blocks(&self, feet: Vec3, previous: Option<&Run>) -> bool {
        self.frames().any(|(mesh, frame)| {
            let pose = frame.to;
            if !mesh.solid
                || feet.distance(pose.transform_point3(mesh.center))
                    > mesh.radius * pose.x_axis.length() + 1.9
            {
                return false;
            }
            let hits = |boxes: &[_]| impact::sweep(pose, pose, boxes, feet, feet, R, H).is_some();
            let Some(old) = previous else {
                return hits(&mesh.model.boxes);
            };
            mesh.model.boxes.iter().any(|b| {
                hits(std::slice::from_ref(b))
                    && !old
                        .frames()
                        .any(|(m, f)| m.solid && f.to == pose && m.model.boxes.contains(b))
            })
        })
    }
}

struct Dodge {
    point: Vec2,
    choices: [Vec2; 5],
    count: usize,
    wait_if_blocked: bool,
}

impl Fleet {
    pub fn active(&self) -> bool {
        !self.runs.is_empty()
    }

    fn near(&self, p: Vec3, range: f32) -> impl Iterator<Item = (&Run, &Mesh, Frame)> {
        self.runs
            .iter()
            .flat_map(|run| run.frames().map(move |(mesh, frame)| (run, mesh, frame)))
            .filter(move |(_, m, f)| {
                if !m.solid {
                    return false;
                }
                let a = f.from.transform_point3(m.center);
                let b = f.to.transform_point3(m.center);
                let extent = m.radius * f.to.x_axis.length().max(f.from.x_axis.length())
                    + a.distance(b)
                    + range;
                b.distance_squared(p) <= extent * extent
            })
    }
    fn barriers(&self, p: Vec2, radius: f32) -> Vec<impact::Footprint> {
        let feet = crate::data::xz(p, 0.);
        self.near(feet, 4.)
            // Do not mistake a passing cart for a permanent wall.
            .filter(|(r, _, _)| r.spec.pinned || r.stopped())
            .flat_map(|(_, m, f)| {
                m.model
                    .boxes
                    .iter()
                    .filter_map(move |b| impact::Footprint::near(f.to, b, feet, radius, H))
            })
            .collect()
    }
    fn floors(&self, feet: Vec3) -> impl Iterator<Item = f32> {
        self.near(feet, 0.4)
            .filter_map(move |(_, m, f)| impact::support(f.to, &m.model.boxes, feet, R))
    }
    pub fn supported(&self, p: Vec2, y: f32) -> bool {
        self.floors(vec3(p.x, y, p.y))
            .any(|h| (h - y).abs() < 0.008)
    }
    /// Resolve support at the final pose without applying the vehicle's
    /// displacement again to someone arriving from another doorway.
    pub(crate) fn landing_floor(&self, feet: Vec3) -> Option<f32> {
        self.floors(feet)
            .filter(|&h| h >= feet.y - 0.007)
            .max_by(f32::total_cmp)
    }
    /// Resolve a whole tick. A standing capsule inherits the *point*
    /// velocity of the supporting plate, including movement around a pivot.
    pub fn ride(&self, from: Vec3, target: Vec3, velocity: &mut Vec2, lift: &mut f32) -> Vec3 {
        if !self.active() {
            return target;
        }
        let mut end = target;
        if *lift <= 0. {
            for (_, m, f) in self.near(from, 0.5) {
                if let Some(h) = impact::support(f.from, &m.model.boxes, from, R)
                    && (h - from.y).abs() < 0.008
                {
                    end +=
                        f.to.transform_point3(f.from.inverse().transform_point3(from)) - from;
                    break;
                }
            }
        }
        let mut step = None::<f32>;
        for (_, m, f) in self.near(from, 2.1 + end.distance(from)) {
            if let Some(hit) = impact::sweep(f.from, f.to, &m.model.boxes, from, end, R, H) {
                end = hit.outside;
                let normal = hit.normal.xz().normalize_or_zero();
                let into = normal.dot(*velocity);
                if into < 0. && hit.time <= 1. {
                    *velocity -= normal * into;
                }
                if hit.normal.y * *lift < 0. && hit.normal.y.abs() > 0.45 {
                    *lift = 0.;
                }
            }
            if *lift <= 0.
                && let Some(h) = impact::support(f.to, &m.model.boxes, end, R)
                && h >= end.y - 0.007
            {
                step = Some(step.map_or(h, |a| a.max(h)));
            }
        }
        if let Some(h) = step {
            end.y = h;
            *lift = 0.;
        }
        end
    }

    /// Predict the next short stretch of traffic for guest steering. Use
    /// the same body volumes as contact, not the larger visibility sphere.
    fn dodge(&self, at: Vec2, floor: f32, step: Vec2, goal: Vec2, stride: f32) -> Option<Dodge> {
        if self.runs.is_empty() {
            return None;
        }
        let p = vec3(at.x, floor, at.y);
        let mut best = None;
        let mut time = f32::INFINITY;
        for (run, m, frame) in self.near(p, 8.) {
            let shift = frame.to.w_axis.truncate() - frame.from.w_axis.truncate();
            let fitted = run.floor.is_some();
            let stationary = run.stopped() || (run.kick == 0. && run.age < 0.);
            let fixed = fitted && stationary;
            // The velocity of a rocking pivot reverses. Extrapolating it as a
            // vehicle makes a passing guest change sides on every half swing.
            // Instead look half a second along the guest's next straight leg.
            let (toward, motion) = if fixed {
                (goal.clamp_length_max(step.length() * 30.), Vec3::ZERO)
            } else {
                // Moving floor loads and the people around them look ahead
                // the same 0.7 seconds so a stride clears the trailing edge.
                let ticks = if fitted { 42. } else { 15. };
                (step * ticks, (shift * 42.).clamp_length_max(7.))
            };
            let margin = if fitted { stride } else { 0.36 };
            let q = p + vec3(toward.x, 0., toward.y);
            let soon = Mat4::from_translation(motion) * frame.to;
            let hit = impact::sweep(frame.to, soon, &m.model.boxes, p, q, margin, 1.74);
            // Another walker can deflect this tick's step off the planned
            // leg. Check that actual step against the guest grid's 33 cm
            // clearance, even if the longer preview was heading away.
            let Some(hit) = hit.or_else(|| {
                if fixed && step != Vec2::ZERO {
                    let next = p + vec3(step.x, 0., step.y);
                    impact::sweep(frame.to, frame.to, &m.model.boxes, p, next, 0.33, H)
                } else {
                    None
                }
            }) else {
                continue;
            };
            // The top of a deck is a support, not approaching traffic.
            if hit.normal.y > 0.5 || hit.time >= time {
                continue;
            }
            let center = frame.to.transform_point3(m.center).xz();
            let diff = at - center;
            let axis = if fixed { goal } else { motion.xz() }
                .try_normalize()
                .or_else(|| toward.try_normalize());
            let side = if let Some(axis) = axis {
                let n = axis.perp();
                if n.dot(diff) >= 0. { n } else { -n }
            } else {
                diff.try_normalize().unwrap_or(Vec2::X)
            };
            time = hit.time;
            // When another guest or a chair blocks the preferred step,
            // try to skirt it before reversing. Repeatedly switching sides
            // can leave a guest trapped directly in front of the load.
            let away = hit.normal.xz().normalize_or(side);
            let directions: &[Vec2] = if fixed {
                &[
                    side,
                    away,
                    (side + away).normalize_or(side),
                    -side,
                    (away - side).normalize_or(away),
                ]
            } else if fitted {
                let along = motion.xz().normalize_or(side.perp());
                &[
                    side,
                    (side + along).normalize_or(side),
                    (side - along).normalize_or(side),
                    away,
                    -side,
                ]
            } else {
                &[side, -side]
            };
            let speed = if fixed { 1.55 } else { 2.95 };
            let mut choices = [Vec2::ZERO; 5];
            for (out, &dir) in choices.iter_mut().zip(directions) {
                *out = dir * (speed * crate::game::DT);
            }
            best = Some(Dodge {
                point: center,
                choices,
                count: directions.len(),
                wait_if_blocked: fixed,
            });
        }
        best
    }
}

impl Game {
    /// Validate the *combined* room after all edits. A placement search can
    /// move an unpinned request, but exact coordinates, switches, undo and
    /// scripted edits must also preserve a path out through nearby solids.
    pub(crate) fn check_exits(&self, next: &Fleet, room: &crate::navigation::Routes) -> Result<()> {
        use crate::{data::xz, navigation::Routes};
        let trapped = |at: Vec2, guest: Option<usize>| {
            let radius = guest.map_or(R, stride);
            let after = next.barriers(at, radius);
            if after.is_empty() {
                return false;
            }
            let before = self.fleet.barriers(at, radius);
            let open = |q: Vec2, nav: &Routes, walls: &[impact::Footprint]| {
                let free = if guest.is_some() {
                    // Compare the two physical envelopes. A fire can spread
                    // between replans and is not part of the proposed wall.
                    nav.clear_static(q)
                } else {
                    nav.player(q, 0.)
                };
                free && !walls.iter().any(|b| b.blocks(xz(q, 0.), radius, H))
            };
            Routes::loses_exit(
                at,
                |q| open(q, &self.nav, &before),
                |q| open(q, room, &after),
            )
        };
        let foot = crate::navigation::FOOT_RADIUS;
        let grounded = |at: Vec2, y: f32| {
            let floor = self.nav.step_floor(at, foot).max(room.step_floor(at, foot));
            y <= floor + 1e-4
        };
        ensure!(
            !grounded(self.camera.p, self.feet) || !trapped(self.camera.p, None),
            "Leave an opening around your body. Try a wider gap or a different position."
        );
        for (i, person) in self.people.iter().enumerate() {
            ensure!(
                !self.set.present[i]
                    || !grounded(person.pos, person.floor)
                    || !trapped(person.pos, Some(i)),
                "Leave a way out for the guest. Try a wider gap or a different position."
            );
        }
        Ok(())
    }

    pub(crate) fn check_fleet(
        &self,
        next: &Fleet,
        edits: &[crate::data::Edit],
        landing: Option<&crate::outdoors::Excursion>,
    ) -> Result<()> {
        use crate::data::{Edit, xz};
        // A roam can replace the walker or return inside. The hotel body stays.
        let trip = if edits.iter().any(|e| matches!(e, Edit::Roam { .. })) {
            landing
        } else {
            self.excursion.as_ref()
        };
        let walker = trip.and_then(|t| t.motion_feet(next.view.as_ref()?, self.time()));
        for run in &next.runs {
            let name = &run.spec.name;
            let previous = self.fleet.find(name);
            let blocks = |feet| run.blocks(feet, previous);
            ensure!(
                !blocks(xz(self.camera.p, self.feet)) && !walker.is_some_and(blocks),
                "Step clear of {name} before placing it there."
            );
            for (i, guest) in self.people.iter().enumerate() {
                ensure!(
                    !self.set.present[i] || !blocks(xz(guest.pos, guest.floor)),
                    "Someone is in the way of {name}. Choose a clear spot."
                );
            }
        }
        Ok(())
    }

    pub(crate) fn avoid_motion(&mut self, id: usize, at: Vec2) -> (bool, Vec2) {
        use crate::game::DT;
        let foot = crate::navigation::FOOT_RADIUS;
        let floor = self.people[id].floor;
        let prev_ground = self.nav.support_floor(at, floor, foot);
        let to = self.people[id].pos;
        let ground = self.nav.support_floor(to, floor, foot);
        let grounded_floor = floor <= prev_ground + 1e-4 && self.people[id].fall == 0.;
        if !self.fleet.active() {
            if grounded_floor && floor - ground <= crate::navigation::STEP_DOWN {
                let y = ground.clamp(
                    0.,
                    self.headroom_at(to, ground, crate::navigation::BODY_HEIGHT)
                        .max(0.),
                );
                let guest = &mut self.people[id];
                guest.floor = y;
                guest.fall = 0.;
                return (false, Vec2::ZERO);
            }
            if floor <= ground {
                let guest = &mut self.people[id];
                guest.floor = ground;
                guest.fall = 0.;
                return (false, Vec2::ZERO);
            }
        }
        let mut target = to;
        let mut reacting = false;
        let clear = |world: &Game, p: Vec2, gap: f32| {
            world
                .nav
                .floor_clear(p, world.nav.route_position(at, floor).y)
                && ((world.feet - floor).abs() >= crate::navigation::BODY_HEIGHT
                    || world.camera.p.distance(p)
                        >= crate::game::clearance(id).min(world.camera.p.distance(at)))
                && world.people.iter().enumerate().all(|(j, a)| {
                    j == id
                        || !world.set.present[j]
                        || (a.floor - floor).abs() >= crate::navigation::BODY_HEIGHT
                        || p.distance(a.pos) >= gap.min(at.distance(a.pos))
                })
        };
        let goal = self.people[id].route.last().copied().unwrap_or(to) - at;
        if self.alive(id)
            && let Some(pass) = self.fleet.dodge(at, floor, to - at, goal, stride(id))
        {
            if pass.wait_if_blocked {
                target = at;
            }
            // Prefer comfortable guest spacing, but allow brushing past a close
            // partner rather than freezing inside an approaching vehicle.
            'dodge: for gap in [0.53_f32, 0.30] {
                for &step in &pass.choices[..pass.count] {
                    let q = at + step;
                    if clear(self, q, gap) && !self.fleet.blocked(q, floor) {
                        target = q;
                        reacting = true;
                        break 'dodge;
                    }
                }
            }
            let a = &mut self.people[id];
            a.notice.glance = Some(pass.point);
            a.notice.glance_until = self.step_no as f32 * crate::game::DT + 0.65;
            if reacting {
                a.turn(crate::data::bearing(target - at), 11.);
                a.seated = 0.;
            }
        }
        let before = vec3(at.x, floor, at.y);
        let mut lift = self.people[id].fall;
        let dv = self.mood.gravity * DT * 9.81;
        let target_ground = self.nav.support_floor(target, floor, foot);
        let goal = if grounded_floor && floor - target_ground <= crate::navigation::STEP_DOWN {
            target_ground
        } else {
            (floor + (lift - dv * 0.5) * DT).max(target_ground)
        };
        lift -= dv;
        let result = self.fleet.ride(
            before,
            vec3(target.x, goal, target.y),
            &mut Vec2::default(),
            &mut lift,
        );
        let pushed = result.xz();
        let mut carry = Vec2::ZERO;
        if (pushed - target).length_squared() > 1e-10 {
            if clear(self, pushed, 0.30)
                && self.nav.player(pushed, result.y)
                && self.doorway_clear(pushed, result.y)
                && self.nav.clear_segment(before + Vec3::Y, result + Vec3::Y)
            {
                if self.fleet.supported(pushed, result.y) {
                    carry = pushed - target;
                } else {
                    reacting = true;
                }
                target = pushed;
            } else {
                target = at;
            }
        }
        // Stop at a low lintel instead of compressing a rider into the roof.
        if !self.doorway_clear(target, result.y) {
            target = at;
            carry = Vec2::ZERO;
        }
        let final_ground = self.nav.support_floor(target, result.y, foot);
        let y = result.y.max(final_ground).clamp(
            0.,
            self.headroom_at(target, result.y, crate::navigation::BODY_HEIGHT)
                .max(0.),
        );
        let guest = &mut self.people[id];
        guest.floor = y;
        guest.fall = if y <= final_ground + 1e-4 || y != result.y {
            0.
        } else {
            lift
        };
        guest.pos = target;
        (reacting, carry)
    }
}

#[cfg(test)]
mod footing;
