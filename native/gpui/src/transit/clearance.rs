//! Resolve an independent room proposal once, before history captures it.
//! Keep the route rigid. Playback never searches again or moves the viewer.
use super::*;
use crate::{
    data::{Change, heading, xz},
    navigation::Solid,
    persona::Aim,
    stage::Camera,
};
use glam::vec2;

impl Spec {
    pub(crate) fn occupies_mount(&self, slot: usize) -> bool {
        self.mount == Some(slot)
            && self.solid
            && (!matches!(&self.body, Body::Built(parts) if parts.is_empty())
                || self.joints.iter().any(|j| j.solid == Some(true)))
    }

    /// The second evaluation may use the resolved location of the new
    /// prop, but cannot replace its fitted wings with different geometry.
    pub(crate) fn mounts_follow(slot: usize, delta: Vec3, first: &[Self], second: &[Self]) -> bool {
        let mut actual = second.iter().filter(|s| s.occupies_mount(slot));
        for old in first.iter().filter(|s| s.occupies_mount(slot)) {
            let Some(new) = actual.next() else {
                return false;
            };
            let mut expected = old.clone();
            expected.shift_mount(slot, delta);
            let (Route::Points(a), Route::Points(b)) = (&mut expected.route, &new.route) else {
                return false;
            };
            if a.len() != b.len() {
                return false;
            }
            for (p, q) in a.iter_mut().zip(b) {
                if Vec3::from(*p).distance(Vec3::from(*q)) > 0.0001 {
                    return false;
                }
                *p = *q;
            }
            if expected != *new {
                return false;
            }
        }
        actual.next().is_none()
    }
}

impl Game {
    /// Other solid mounts cannot disappear for the survey and return
    /// inside a proposed building on the resolved pass.
    pub(crate) fn same_reservations(&self, first: &[Spec], second: &[Spec], own: &[usize]) -> bool {
        let reserved = |s: &&Spec| self.reserve_other(s, own);
        first
            .iter()
            .filter(reserved)
            .eq(second.iter().filter(reserved))
    }

    fn reserve_other(&self, s: &Spec, own: &[usize]) -> bool {
        s.pinned
            && s.solid
            && match s.mount {
                Some(slot) => !own.contains(&slot),
                // A new standalone mechanism may still be using the new
                // design's unresolved position until replay.
                None => self.fleet.find(&s.name).is_some(),
            }
    }

    /// A previous turn can have left a parked arm clear of its eventual
    /// sweep. Reserve the whole sweep unless this edit removed that arm.
    pub(crate) fn other_mounts(&self, specs: &[Spec], own: &[usize]) -> Result<Vec<Solid>> {
        ensure!(specs.len() <= 8, "Keep at most eight motions per layer.");
        let mut blocks = Vec::new();
        for s in specs.iter().filter(|s| self.reserve_other(s, own)) {
            self.reserve_stationary(s, &mut blocks)?;
        }
        Ok(blocks)
    }

    /// A rigid decorative mount is free to overhang. A solid leaf, carriage
    /// or platform needs its stroke clear even on the far side of the post.
    /// Sweep only the solid meshes, keeping the space between posts usable.
    pub(crate) fn reserve_mounts(
        &self,
        specs: &[Spec],
        slot: usize,
        blocks: &mut Vec<Solid>,
    ) -> Result<()> {
        ensure!(specs.len() <= 8, "Keep at most eight motions per layer.");
        for s in specs.iter().filter(|s| s.occupies_mount(slot)) {
            self.reserve_stationary(s, blocks)?;
        }
        Ok(())
    }

    fn reserve_stationary(&self, s: &Spec, blocks: &mut Vec<Solid>) -> Result<()> {
        // Unrelated trajectories can still contain unresolved anchors
        // during the survey. Validate them only on the resolved pass.
        validate(std::slice::from_ref(s)).map_err(anyhow::Error::msg)?;
        let Route::Points(points) = &s.route else {
            bail!("Use a fixed anchor for {}.", s.name)
        };
        ensure!(
            s.pinned && s.speed == 0. && points.len() == 2,
            "Use a stationary mount for {}.",
            s.name
        );
        let model = if let Some(r) = self.fleet.find(&s.name).filter(|r| r.spec == *s) {
            r.model.clone()
        } else {
            Rc::new(Assembly::build(s, self.hotel.seed, Detail::Near)?)
        };
        let at = Vec3::from(points[0]) + Vec3::Y * s.lift;
        let outer = Mat4::from_scale_rotation_translation(
            Vec3::splat(s.scale),
            Quat::from_rotation_y(s.yaw.to_radians()),
            at,
        );
        let bob = Vec3::Y * s.bob.abs();
        for mesh in model.meshes.iter().filter(|m| m.solid) {
            if mesh.joint.is_none() && s.spin == 0. {
                blocks.extend(mesh.model.boxes.iter().map(|&[x, y, z, w, h, d]| {
                    let mut b = Hotel::placed_box(outer, vec3(x, y, z), vec3(w, h, d));
                    b.size += 2. * bob;
                    b
                }));
            } else {
                let (lo, hi) = model.swept_meshes(s, std::slice::from_ref(mesh));
                blocks.push(Solid::new(
                    at + (lo + hi) * (s.scale * 0.5),
                    (hi - lo) * s.scale + 2. * bob,
                ));
            }
        }
        Ok(())
    }
}

impl Spec {
    pub(super) fn floor_route(&self, hotel: &Hotel) -> Option<&[[f32; 3]]> {
        if self.lift != 0. {
            return None;
        }
        self.room_points(hotel)
    }

    fn room_points(&self, hotel: &Hotel) -> Option<&[[f32; 3]]> {
        let Route::Points(points) = &self.route else {
            return None;
        };
        if !self.ground
            || !self.solid
            || self.rails
            || self.mount.is_some()
            || self.bob != 0.
            || self.count != 1
            || self.start.is_some()
            || !points
                .iter()
                .all(|&[x, y, z]| y == 0. && inside(hotel, Vec2::new(x, z)))
        {
            return None;
        }
        Some(points)
    }
}

fn inside(hotel: &Hotel, p: Vec2) -> bool {
    if let Some([x, z, r, b]) = hotel.bounds {
        return p.x > x && p.x < r && p.y > z && p.y < b;
    }
    let site = hotel.footprint_site();
    (p - site.center).abs().cmplt(site.half).all()
}

impl Assembly {
    fn rolling_support(j: &Joint) -> bool {
        j.roll.is_some() && j.slide == [0.; 3] && j.parent.is_none()
    }

    // A rigid body or non-sliding rolling wheel supports the assembly on the
    // floor. Without either, a single rigid spinning or swinging joint can
    // still sit on the floor. Never pull a hanging assembly down, cancel a
    // deliberate slide, or rock a fixed chassis along with its appendages.
    fn is_support(&self, m: &Mesh, s: &Spec) -> bool {
        match m.joint {
            None => true,
            Some(i) => {
                let j = &s.joints[i];
                Self::rolling_support(j)
                    || (self.meshes.len() == 1
                        && j.solid != Some(false)
                        // A socket with no other mesh or mount is its own
                        // support. There is no parent to supply a bearing.
                        && (!j.mounted || (j.local && s.mount.is_none()))
                        && j.flex == 0.
                        && j.slide == [0.; 3]
                        && j.pulse == 0.
                        && j.stowed.is_none()
                        && (j.spin != 0. || j.swing != 0.))
            }
        }
    }

    fn base_bottom(&self, s: &Spec) -> Option<f32> {
        let mut low = f32::INFINITY;
        let mut has_solid = false;
        for m in &self.meshes {
            if !self.is_support(m, s) {
                continue;
            }
            let y = match m.joint {
                Some(i) if s.joints[i].roll.is_some() => {
                    self.swept_meshes(s, std::slice::from_ref(m)).0.y
                }
                _ => m.center.y - m.half.y,
            };
            low = low.min(y);
            has_solid |= m.joint.is_none_or(|i| s.joints[i].solid != Some(false));
        }
        (low.is_finite() && has_solid).then_some(low)
    }

    pub(super) fn has_base(&self, s: &Spec) -> bool {
        self.base_bottom(s)
            .is_some_and(|y| y.abs() * s.scale <= 0.12)
    }

    // Only a single non-rolling support joint varies with playback time t.
    // Rigid bases depend only on base; rolling wheels depend only on base and rolled.
    fn timed_support(&self, s: &Spec) -> bool {
        self.meshes.len() == 1
            && self.meshes[0].joint.is_some_and(|i| {
                s.joints[i].roll.is_none()
                    && self.is_support(&self.meshes[0], s)
                    && (s.pose.is_none() || s.joints[i].spin != 0.)
            })
    }

    fn posed_support(&self, s: &Spec) -> bool {
        s.pose.is_some()
            && self.meshes.len() == 1
            && self.meshes[0].joint.is_some_and(|i| {
                s.joints[i].roll.is_none()
                    && self.is_support(&self.meshes[0], s)
                    && s.joints[i].swing != 0.
            })
    }

    // Only shallow surfaces are walkable at floor level. The remaining
    // fixtures are clearance constraints, never supports to climb onto.
    // Keep seating active across delayed lifts on pinned floor placements so
    // raising or lowering them never snaps or cancels the slide.
    pub(super) fn floor_patches(&self, s: &Spec, hotel: &Hotel) -> Option<Rc<[Solid]>> {
        if s.fit != Some(true)
            || (!s.pinned && s.lift != 0.)
            || s.room_points(hotel).is_none()
            || !self.has_base(s)
        {
            return None;
        }
        Some(
            hotel
                .solids
                .iter()
                .copied()
                .filter(|p| !p.above_floor(0.) && p.center.y + p.size.y * 0.5 > 0.)
                .collect(),
        )
    }
}

#[derive(Clone, Copy)]
pub(super) struct FloorSeating {
    base: Mat4,
    rolled: f64,
    t: f32,
    pose: Option<f32>,
    offset: f32,
}

impl Run {
    pub(super) fn floor_offset(&mut self, root: Mat4, t: f32) -> f32 {
        let Some(patches) = self.floor.as_deref() else {
            return 0.;
        };
        let pose = self.actual_pose();
        // Evaluate floor seating at the unlifted floor pose so delayed lift
        // slides rise smoothly from the seated surface instead of cancelling.
        let mut base = root;
        base.w_axis.y -= self.actual_lift();
        let key_t = if self.model.timed_support(&self.spec) {
            t
        } else {
            0.
        };
        let key_pose = if self.model.posed_support(&self.spec) {
            pose
        } else {
            None
        };
        if let Some(hit) = self.seating
            && hit.base == base
            && hit.rolled == self.rolled
            && hit.t == key_t
            && hit.pose == key_pose
        {
            return hit.offset;
        }
        let mut rise = f32::NEG_INFINITY;
        for m in &self.model.meshes {
            if !self.model.is_support(m, &self.spec) {
                continue;
            }
            let pose = m.joint.map_or(base, |i| {
                base * self.spec.joints[i].matrix(t, self.rolled, pose)
            });
            let body = Hotel::placed_box(pose, m.center, m.half * 2.);
            let mut flat = 0_f32;
            let mut cap = 0_f32;
            let mut edge = false;
            for s in patches {
                let top = s.center.y + s.size.y * 0.5;
                let gap = (s.center - body.center).abs().xz() - s.size.xz() * 0.5;
                if (gap + body.size.xz() * 0.5).max_element() <= 0. {
                    flat = flat.max(top);
                    cap = cap.max(top);
                } else if (gap - body.size.xz() * 0.5).max_element() <= 0. {
                    edge = true;
                    cap = cap.max(top);
                }
            }
            if !edge && m.joint.is_none() {
                rise = rise.max(flat - (base.w_axis.y + (m.center.y - m.half.y) * self.scale));
                continue;
            }
            if cap - (body.center.y - body.size.y * 0.5) <= rise {
                continue;
            }
            // The corners of a rotated box are often empty. Seat the lowest
            // actual vertex at this phase, including wheels crossing a rug edge.
            // Evaluate world Y first so vertices above the current floor bound
            // skip X/Z transforms and patch checks.
            let (xy, yy, zy, wy) = (pose.x_axis.y, pose.y_axis.y, pose.z_axis.y, pose.w_axis.y);
            for v in m.model.parts.iter().flat_map(|p| &p.vertices) {
                let p = v.position;
                let qy = ((xy * p[0] + yy * p[1]) + zy * p[2]) + wy;
                if cap - qy <= rise {
                    continue;
                }
                let mut height = flat;
                if edge {
                    let q = pose.transform_point3(p.into());
                    for s in patches {
                        if (q - s.center).abs().xz().cmple(s.size.xz() * 0.5).all() {
                            height = height.max(s.center.y + s.size.y * 0.5);
                        }
                    }
                }
                rise = rise.max(height - qy);
            }
        }
        let offset = if rise.is_finite() { rise } else { 0. };
        self.seating = Some(FloorSeating {
            base,
            rolled: self.rolled,
            t: key_t,
            pose: key_pose,
            offset,
        });
        offset
    }
}

struct Sweep {
    path: Vec<Vec3>,
    half: Vec3,
    low: Vec3,
    high: Vec3,
    focus: Vec3,
    launch: Vec<Solid>,
    stationary: bool,
}

impl Sweep {
    fn new(model: &Assembly, s: &Spec, points: &[[f32; 3]]) -> Result<Self> {
        let mode = if s.travel == Travel::Loop {
            Travel::Loop
        } else {
            Travel::Once
        };
        let path = Path::new(points, mode, s.smooth).map_err(anyhow::Error::msg)?;
        let (lo, hi) = model.swept_bounds(s);
        let mut half = (hi - lo) * 0.5;
        let mut center = (hi + lo) * 0.5;
        if !s.pinned || model.has_base(s) {
            center.y = half.y;
        }
        let mut turn = Quat::IDENTITY;
        if s.face {
            if points.len() == 2 {
                let f = path.sample(0.).forward;
                turn = Quat::from_rotation_y(f.x.atan2(f.z));
                center = turn * center;
                half = (turn * Vec3::X).abs() * half.x
                    + Vec3::Y * half.y
                    + (turn * Vec3::Z).abs() * half.z;
            } else {
                // The body yaws across corners. Keep every heading clear,
                // including changes between adjacent route samples.
                let r = lo.abs().max(hi.abs()).xz().length();
                center = Vec3::Y * center.y;
                half = vec3(r, half.y, r);
            }
        }
        center *= s.scale;
        half *= s.scale;
        let d = if s.speed == 0. {
            0.
        } else {
            path.length() * 0.5
        };
        let focus = path.sample(d).p + center;
        let mut path: Vec<_> = path.positions().map(|p| p + center).collect();
        if s.speed < 0. {
            path.reverse();
        }
        let stationary = s.pinned && s.speed == 0.;
        // A handle or open frame can make an empty corner or mouth much wider
        // than the solid posts. Test the actual components there. On moving
        // routes keep the interior reserved so a hollow hull never sweeps over
        // a guest; stationary frames rely on the escape check instead.
        let mut launch = Vec::new();
        let base = &model.meshes[0];
        if s.spin == 0. && base.joint.is_none() && (!s.face || points.len() == 2) {
            let bottom = if s.pinned && !model.has_base(s) {
                0.
            } else {
                model.base_bottom(s).unwrap_or(base.center.y - base.half.y)
            };
            let at = path[0] - center - Vec3::Y * (bottom * s.scale);
            let root = Mat4::from_scale_rotation_translation(Vec3::splat(s.scale), turn, at);
            let pose = root * Mat4::from_rotation_y(s.yaw.to_radians());
            launch.extend(
                base.model.boxes.iter().map(|&[x, y, z, w, h, d]| {
                    Hotel::placed_box(pose, vec3(x, y, z), vec3(w, h, d))
                }),
            );
            for mesh in &model.meshes[1..] {
                if !mesh.solid {
                    continue;
                }
                let (lo, hi) = model.swept_meshes(s, std::slice::from_ref(mesh));
                launch.push(Hotel::placed_box(root, (hi + lo) * 0.5, hi - lo));
            }
        }
        let mut low = path.iter().copied().fold(path[0], Vec3::min) - half;
        let mut high = path.iter().copied().fold(path[0], Vec3::max) + half;
        if stationary {
            for b in &launch {
                low = low.min(b.center - b.size * 0.5);
                high = high.max(b.center + b.size * 0.5);
            }
        }
        Ok(Self {
            low,
            high,
            path,
            half,
            focus,
            launch,
            stationary,
        })
    }

    fn occupied(&self, hull: Solid, shift: Vec3, pos: Vec2, y: f32, radius: f32) -> bool {
        hull.hits(pos, y, radius)
            && (self.launch.is_empty()
                || self
                    .launch
                    .iter()
                    .any(|s| s.hits(pos - shift.xz(), y, radius))
                || (!self.stationary
                    && (pos - hull.center.xz())
                        .abs()
                        .cmplt(self.half.xz() - 0.15)
                        .all()))
    }

    // A moving box intersects a fixture iff its centreline intersects the
    // fixture expanded by the half extents. Check whole chords, not frames.
    // A stationary porous assembly tests its actual components so open arches
    // and frames do not falsely collide through their empty mouths.
    fn intersects(&self, solid: Solid, offset: Vec3) -> bool {
        let center = solid.center - offset;
        let half = solid.size * 0.5;
        if (center + half).cmplt(self.low).any() || (center - half).cmpgt(self.high).any() {
            return false;
        }
        if self.stationary && !self.launch.is_empty() {
            return self
                .launch
                .iter()
                .any(|b| (b.center - center).abs().cmplt(b.size * 0.5 + half).all());
        }
        let target = Solid::new(center, solid.size + 2. * self.half);
        self.path.windows(2).any(|ab| target.crosses(ab[0], ab[1]))
    }

    fn framing(&self, lens: Mat4, shift: Vec3) -> f32 {
        let p = self.focus + shift;
        let mut excess = 0f32;
        for sign in [
            Vec3::ONE,
            vec3(-1., 1., 1.),
            vec3(1., -1., 1.),
            vec3(-1., -1., 1.),
        ] {
            for corner in [p + self.half * sign, p - self.half * sign] {
                let c = lens * corner.extend(1.);
                let edge = c.x.abs().max(c.y.abs()) / c.w.max(0.05);
                excess = excess.max(edge - 0.97);
            }
        }
        excess
    }
}

impl Game {
    fn room_shift(&self, route: &Sweep, camera: Camera, speed: f32) -> Result<Vec3> {
        let half = route.half;
        let first = route.path[0];
        let eye = xz(camera.p, camera.eye);
        let lens = camera.matrix(16, 10);
        let room = &self.hotel;
        let near = route.focus.xz().distance(camera.p) < 5.;
        let from = xz(route.focus.xz(), 1.7);
        let needs_sight = near || !self.nav.clear_segment(from, from);
        let mut obstacles: Vec<_> = self
            .nav
            .solids
            .iter()
            .filter(|s| s.above_floor(0.))
            .copied()
            .collect();
        obstacles.extend(
            self.world
                .bodies
                .iter()
                .map(crate::dynamics::Loose::reservation_solid),
        );
        obstacles.extend(
            self.fleet
                .runs
                .iter()
                .flat_map(Run::frames)
                .filter(|(m, _)| m.solid)
                .map(|(m, f)| Hotel::placed_box(f.to, m.center, m.half * 2.)),
        );
        obstacles.push(Solid::new(
            xz(self.camera.p, self.feet + 0.89),
            vec3(0.54, 1.78, 0.54),
        ));
        // A stationary addition must leave a lane open for a vehicle (or
        // sliding path) that has yet to reach it. Likewise, reserve a
        // stationary joint's whole swing when placing a path. Existing
        // playback is never adjusted.
        let mut lanes = Vec::new();
        for run in &self.fleet.runs {
            let s = &run.spec;
            if !run.model.meshes.iter().any(|m| m.solid) {
                continue;
            }
            if s.pinned {
                // A folding partition or a ceiling hinge need not have a
                // chassis on the floor. Its occupied space still changes.
                self.reserve_stationary(s, &mut obstacles)?;
            } else if route.stationary
                && !(s.travel == Travel::Once && run.arrived && s.speed != 0.)
                && let Some(points) = s.floor_route(room)
                && run.model.has_base(s)
            {
                lanes.push(Sweep::new(&run.model, s, points)?);
            }
        }
        let guests: Vec<_> = self
            .people
            .iter()
            .enumerate()
            .filter(|(i, _)| self.set.present[*i])
            .map(|(i, a)| (a, super::contact::stride(i)))
            .collect();
        // A shallow floor cover can raise the entire load as it passes.
        let rise = self
            .nav
            .solids
            .iter()
            .filter(|s| !s.above_floor(0.))
            .map(|s| s.center.y + s.size.y * 0.5)
            .fold(0., f32::max);
        let margin = vec3(0.08, rise, 0.08);
        let obstacles: Vec<_> = obstacles
            .into_iter()
            .filter(|s| s.center.y - s.size.y * 0.5 < route.high.y + rise)
            .map(|s| Solid::new(s.center, s.size + margin * 2.))
            .collect();
        let can_leave = |origin: Vec2, hull: Solid, shift: Vec3, player: bool| {
            let radius = if player { 0.27 } else { 0.38 };
            if !hull.hits(origin, 0., if player { radius } else { 1.42 }) {
                return true;
            }
            let start_ok = if player {
                self.feet <= self.nav.step_floor(origin, crate::navigation::FOOT_RADIUS) + 1e-4
                    && self.nav.player(origin, 0.)
            } else {
                self.nav.clear(origin)
            };
            if !start_ok || !self.doorway_clear(origin, 0.) {
                return true;
            }
            const STEP: f32 = 0.1;
            let edge = ((hull.size.x.max(hull.size.z) + 2.) / STEP).ceil() as usize;
            let n = 2 * edge + 1;
            let mut seen = vec![false; n * n];
            let mut stack = vec![n * n / 2];
            seen[n * n / 2] = true;
            while let Some(i) = stack.pop() {
                let (x, y) = (i % n, i / n);
                let delta = (vec2(x as f32, y as f32) - Vec2::splat(edge as f32)) * STEP;
                let q = origin + delta;
                let clear = if player {
                    self.nav.player(q, 0.)
                } else {
                    self.nav.clear(q)
                };
                if !clear
                    || !self.doorway_clear(q, 0.)
                    || route.occupied(hull, shift, q, 0., radius)
                {
                    continue;
                }
                if !hull.hits(q, 0., radius) && (player || delta.length_squared() >= 1.) {
                    return true;
                }
                if x > 0 && !seen[i - 1] {
                    seen[i - 1] = true;
                    stack.push(i - 1);
                }
                if x + 1 < n && !seen[i + 1] {
                    seen[i + 1] = true;
                    stack.push(i + 1);
                }
                if y > 0 && !seen[i - n] {
                    seen[i - n] = true;
                    stack.push(i - n);
                }
                if y + 1 < n && !seen[i + n] {
                    seen[i + n] = true;
                    stack.push(i + n);
                }
            }
            false
        };
        let mut best = None;
        let mut cost = f32::INFINITY;
        let rings = if route.stationary { 20 } else { 24 };
        for ring in 0..=rings {
            let radius = ring as f32 * 0.15;
            if radius >= cost {
                break;
            }
            let count = if ring == 0 { 1 } else { 8 + 4 * ring };
            for i in 0..count {
                let d = (heading(i as f32 * std::f32::consts::TAU / count as f32) * radius)
                    .map(|v| if v.abs() < 1e-6 { 0. } else { v });
                let shift = xz(d, 0.);
                if !inside(room, (route.low + shift).xz())
                    || !inside(room, (route.high + shift).xz())
                {
                    continue;
                }
                let p = route.focus + shift;
                let hull = Solid::new(first + shift, half * 2.);
                let to = xz(p.xz(), 1.7);
                if guests
                    .iter()
                    .any(|&(a, radius)| route.occupied(hull, shift, a.pos, a.floor, radius))
                    || obstacles.iter().any(|&s| route.intersects(s, shift))
                    || lanes.iter().any(|lane| {
                        lane.intersects(
                            Solid::new(hull.center, hull.size + margin * 2.),
                            Vec3::ZERO,
                        )
                    })
                    || (needs_sight && !self.nav.line(eye, p + Vec3::Y * rise))
                    // An initial pivot embedded in a wall can come out on the
                    // visible side. Never move through a wall or a portal.
                    || (ring != 0
                        && (!self.nav.direct(from, to)
                            || self.nav.solids.iter().any(|s| {
                                s.hit_fraction(from, to).is_some_and(|f| f > 0.)
                            })))
                {
                    continue;
                }
                let c = lens * p.extend(1.);
                let visible = c.w > 0.05 && c.x.abs() < c.w && c.y.abs() < c.w;
                let mut score = radius;
                if near && (ring != 0 || !visible) {
                    score += if visible {
                        4. * route.framing(lens, shift).min(1.)
                    } else {
                        8.
                    };
                }
                if ring > 0 && speed != 0. {
                    // Where two offsets work, favour the crossing a guest
                    // can watch without needing to dodge. Leave the rest
                    // to the live steering, including later arrivals.
                    score += guests
                        .iter()
                        .filter(|&&(a, radius)| {
                            route.intersects(
                                Solid::new(
                                    xz(a.pos, a.floor + 0.89),
                                    vec3(2. * radius, 1.78, 2. * radius),
                                ),
                                shift,
                            )
                        })
                        .count() as f32
                        * 0.4;
                    // A long crossing can have a visible midpoint and
                    // still vanish on one side. Prefer the smaller worst
                    // crop at the two ends. Never move a clear visible
                    // request just to centre it.
                    if near && visible {
                        let crop = |end: Vec3| {
                            let v = lens * (end + shift).extend(1.);
                            (v.x.abs().max(v.y.abs()) / v.w.max(0.05) - 1.).clamp(0., 1.)
                        };
                        score += 4. * crop(first).max(crop(*route.path.last().unwrap()))
                            + 0.2 * c.x.abs() / c.w;
                    }
                }
                if score >= cost {
                    continue;
                }
                let blocks_player = |at: Vec2| {
                    hull.blocks_player(at, 0.)
                        && (!route.stationary
                            || route.launch.is_empty()
                            || route
                                .launch
                                .iter()
                                .any(|s| s.blocks_player(at - shift.xz(), 0.)))
                };
                if self.nav.seals_player_in(self.camera.p, |at| {
                    self.nav.player(at, 0.) && !blocks_player(at)
                }) || !can_leave(self.camera.p, hull, shift, true)
                    || guests.iter().any(|&(a, _)| {
                        a.floor <= self.nav.step_floor(a.pos, crate::navigation::FOOT_RADIUS) + 1e-4
                            && !can_leave(a.pos, hull, shift, false)
                    })
                {
                    continue;
                }
                best = Some(shift);
                cost = score;
            }
        }
        best.ok_or_else(|| {
            anyhow::anyhow!(
                "No clear floor within {:.1} m. Try a shorter route or a smaller object in open space.",
                rings as f32 * 0.15
            )
        })
    }

    pub(crate) fn place_motion(
        &self,
        change: &mut Change,
        request: &str,
        aim: Option<&Aim>,
    ) -> Result<Option<String>> {
        if self.excursion.is_some()
            || aim.is_some_and(|a| a.projected || a.has_target())
            || pinned(request)
            || !change.edits.is_empty()
            || !change.moves.is_empty()
            || change.direction.is_some()
            || self.restage(&change.w)
        {
            return Ok(None);
        }
        let Some((s, existing)) = change.w.environment.motion.split_last_mut() else {
            return Ok(None);
        };
        if existing != self.mood.environment.motion || s.fit == Some(false) {
            return Ok(None);
        }
        let Some(points) = s.floor_route(&self.hotel) else {
            return Ok(None);
        };
        let model = Assembly::build(s, self.hotel.seed, Detail::Near)?;
        // A screen made entirely of folding leaves has no rigid foot to
        // follow the floor. Keep its authored height and fit its whole stroke.
        let partition = s.pinned
            && s.joints.iter().any(|j| j.parent.is_some())
            && model.meshes.iter().any(|m| m.solid);
        if !partition && !model.has_base(s) {
            return Ok(None);
        }
        let sweep = Sweep::new(&model, s, points)?;
        let camera = aim.map_or(self.camera, |a| a.camera);
        let delta = self.room_shift(&sweep, camera, s.speed)?;
        if model.meshes.iter().all(|m| !m.solid) {
            for m in &model.meshes {
                if let Some(i) = m.joint
                    && model.is_support(m, s)
                    && s.joints[i].solid.is_none()
                {
                    s.joints[i].solid = Some(true);
                }
            }
        }
        s.fit = Some(true);
        let Route::Points(path) = &mut s.route else {
            unreachable!()
        };
        for p in path.iter_mut() {
            p[0] += delta.x;
            p[2] += delta.z;
        }
        let (mut a, mut b) = (path[0], *path.last().unwrap());
        if s.speed < 0. && s.travel != Travel::Loop {
            std::mem::swap(&mut a, &mut b);
        }
        let start = format!("x={:.2}, z={:.2}", a[0], a[2]);
        let mut line = if s.pinned {
            format!("Placed on the floor at {start}")
        } else if s.travel == Travel::Loop {
            format!("Floor loop starts at {start}")
        } else {
            format!("Floor route from {start} to x={:.2}, z={:.2}", b[0], b[2])
        };
        if delta != Vec3::ZERO {
            line.push_str(&format!(" (shifted {:.2} m)", delta.length()));
        }
        line.push('.');
        Ok(Some(line))
    }
}

#[cfg(test)]
mod tests;
