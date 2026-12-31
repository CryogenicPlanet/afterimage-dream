//! A prop can sit on a surface owned by another object. The collision boxes
//! narrow the search. Only the actual face under each foot can support it.
use super::*;
use crate::hotel::SurfaceOwner;
use glam::Mat4;
use serde::Deserialize;
use std::sync::Arc;

#[derive(Deserialize, PartialEq)]
pub(crate) struct Plot {
    pub slot: usize,
    pub(super) entry: Option<[f32; 3]>,
    pub(super) on: Option<Target>,
    /// First plot in this group and horizontal offset in world axes.
    pub(super) layout: Option<(usize, [f32; 2])>,
}

#[derive(Deserialize, PartialEq)]
#[serde(untagged)]
pub(super) enum Target {
    Name(String),
    Slot(usize),
}

// During a survey, Prop is a slot in the proposed scene, not the old one.
// Resolve its stable identity only after replay has inherited old instances.
#[derive(Clone, Copy)]
pub(crate) struct Site {
    pub at: Vec3,
    parent: Option<(SurfaceOwner, f32)>,
}
impl Site {
    pub(super) fn offset(mut self, delta: Vec3) -> Self {
        self.at += delta;
        if let Some((_, bottom)) = &mut self.parent {
            *bottom -= delta.y;
        }
        self
    }
    pub(super) fn floor(at: Vec2) -> Self {
        Self {
            at: xz(at, 0.),
            parent: None,
        }
    }
}

#[derive(Debug, Clone)]
enum Parent {
    Fixture(String),
    Prop(Arc<()>),
}
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Support {
    owner: Parent,
    // Vertical offset of the lowest load-bearing face from the prop pivot.
    bottom: f32,
    // Last verified contact in the host's local space. A parked item can
    // return after a rigid turn, but not blindly after the table shrank.
    parked_fit: Option<Mat4>,
}
impl PartialEq for Parent {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Fixture(a), Self::Fixture(b)) => a == b,
            (Self::Prop(a), Self::Prop(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

pub(super) struct SupportingScene<'a> {
    pub game: &'a Game,
    pub camera: Camera,
    pub aim: Option<&'a Aim>,
    pub world: &'a Mood,
    pub origins: &'a [(Option<usize>, bool)],
    pub reserved: &'a [Solid],
    pub earlier: &'a [usize],
    pub sites: &'a [Site],
    pub lanes: &'a [Access],
}

pub(super) fn old_prop_slot(
    old_props: &[Prop],
    world_props: &[Prop],
    origins: &[(Option<usize>, bool)],
    slot: usize,
) -> Option<usize> {
    let p = world_props.get(slot)?;
    let i = origins.get(slot)?.0?;
    // Only the first reference to an old JS prop inherits its identity.
    // The tail of origins belongs to removed objects, never live slots.
    let old = old_props.get(i)?;
    (p.asset == old.asset && !origins[..slot].iter().any(|x| x.0 == Some(i))).then_some(i)
}

impl SupportingScene<'_> {
    fn old_slot(&self, slot: usize) -> Option<usize> {
        old_prop_slot(&self.game.mood.props, &self.world.props, self.origins, slot)
    }

    fn choices(&self, target: &Target) -> Result<Vec<SurfaceOwner>> {
        use SurfaceOwner::*;
        let g = self.game;
        let mut v = Vec::new();
        match target {
            Target::Slot(i) => v.push(Prop(*i)),
            Target::Name(s) if s.eq_ignore_ascii_case("aim") => {
                match self.aim.and_then(|a| a.support(g)) {
                    Some(Fixture(i)) => v.push(Fixture(i)),
                    Some(Prop(j)) => {
                        if let Some(i) =
                            (0..self.world.props.len()).find(|&i| self.old_slot(i) == Some(j))
                        {
                            v.push(Prop(i));
                        }
                    }
                    _ => {}
                }
            }
            Target::Name(s) => {
                for (i, f) in g.hotel.fixtures.all.iter().enumerate() {
                    if s.eq_ignore_ascii_case(&f.id)
                        || s.eq_ignore_ascii_case(f.kind)
                        || (s == "*"
                            && matches!(
                                f.kind,
                                "table"
                                    | "bench"
                                    | "buffet"
                                    | "cabinet"
                                    | "counter"
                                    | "shelf"
                                    | "desk"
                            ))
                    {
                        v.push(Fixture(i));
                    }
                }
                for (i, p) in self.world.props.iter().enumerate() {
                    if s.eq_ignore_ascii_case(p.name())
                        || s.eq_ignore_ascii_case(&p.asset)
                        || (s == "*"
                            && matches!(p.asset.as_str(), "table" | "custom" | "bench" | "desk"))
                    {
                        v.push(Prop(i));
                    }
                }
            }
        }
        ensure!(
            !v.is_empty(),
            "No matching support in this room. Use an existing fixture id or a prop, or build a plinth first."
        );
        let pos = |o: &SurfaceOwner| match *o {
            Fixture(i) => Some(g.hotel.fixtures.all[i].pos.xz()),
            Prop(i) => self
                .earlier
                .iter()
                .position(|&s| s == i)
                .map(|n| self.sites[n].at.xz())
                .or_else(|| self.world.props.get(i).map(|p| p.at())),
            Room => None,
        };
        let forward = -heading(self.camera.yaw);
        let score = |o: &SurfaceOwner| {
            pos(o).map_or(f32::INFINITY, |p| {
                let d = p - self.camera.p;
                d.length() - 3. * d.normalize_or_zero().dot(forward)
            })
        };
        v.sort_by(|a, b| score(a).total_cmp(&score(b)));
        Ok(v)
    }

    pub(super) fn place(&self, target: &Target, layout: &Layout, fixed: usize) -> Result<Site> {
        let parts = &layout.parts;
        let current = &self.game.hotel;
        let low = parts[..fixed]
            .iter()
            .map(Solid::bottom)
            .fold(f32::INFINITY, f32::min);
        let feet: Vec<_> = parts[..fixed]
            .iter()
            .copied()
            .filter(|b| b.bottom() < low + 0.004)
            .collect();
        let (min, max) = bounds(&feet);
        let half = (max - min).xz() * 0.5;
        let offset = (max + min).xz() * 0.5;
        let (bottom, high) = bounds(parts);
        let limits = current.bounds.unwrap_or([-23.75, -16.7, 23.75, 16.7]);
        let [left, back, right, front] = limits;
        // Bound the work on malformed or very crowded surfaces. Each foot
        // casts five rays. A large design spends its budget in fewer trials.
        let mut planes_left = 24;
        let mut samples_left = 8192usize;
        'surfaces: for parent in self.choices(target)?.into_iter().take(12) {
            use SurfaceOwner::*;
            let tmp;
            let (room, owner, faces) = match parent {
                Fixture(i) => {
                    let f = &current.fixtures.all[i];
                    // The seat physics step moves individual chair meshes
                    // between edits. Only stationary faces are stable anchors.
                    if f.hidden() || f.patch.fall.is_some() || f.kind == "chair" {
                        continue;
                    }
                    (current, parent, &current.solids[f.solids.clone()])
                }
                Prop(i) => {
                    if self.world.props.get(i).is_some_and(|p| p.loose.is_some()) {
                        if matches!(target, Target::Slot(_)) {
                            bail!("Cannot rest another prop on a loose physics prop.");
                        }
                        continue;
                    }
                    if let Some(n) = self.earlier.iter().position(|&s| s == i) {
                        // The earlier design was validated by survey() and has a real site.
                        if self.sites[n].parent.is_some() {
                            continue;
                        }
                        let mut p = self.world.props[i].clone();
                        p.x = self.sites[n].at.x;
                        p.z = self.sites[n].at.z;
                        tmp = current.single_prop(&p);
                        (&tmp, Prop(0), tmp.solids.as_slice())
                    } else if let Some(j) = self.old_slot(i) {
                        let p = &self.game.mood.props[j];
                        if p.support.is_some()
                            || p.loose.is_some()
                            || p.finish.fall.is_some()
                            || p.asset == "chair"
                        {
                            continue;
                        }
                        (
                            current,
                            Prop(j),
                            &current.solids[current.prop_solids[j].clone()],
                        )
                    } else {
                        continue;
                    }
                }
                Room => continue,
            };
            let mut planes: Vec<_> = faces
                .iter()
                .filter(|b| b.top() > 0.07 && (b.size.xz() * 0.5).cmpge(half).all())
                .collect();
            planes.sort_by(|a, b| b.top().total_cmp(&a.top()));
            planes.dedup_by(|a, b| a.center == b.center && a.size == b.size);
            for b in planes.into_iter().take(10) {
                if planes_left == 0 || samples_left < feet.len() {
                    break 'surfaces;
                }
                planes_left -= 1;
                let top = b.top();
                let y = top + 0.001 - low;
                if !layout.fits_height(y) {
                    continue;
                }
                let span = b.size.xz() * 0.5 - half;
                let center = b.center.xz() - offset;
                let mut shifted = parts.to_vec();
                for s in &mut shifted {
                    s.center.y += y;
                }
                let cover = Cover::above(room, owner, *b, (high.y - low).max(0.05));
                let eye = xz(self.camera.p, self.camera.eye);
                let mut positions = Vec::new();
                // One sample on an exact fit, otherwise no duplicate mm cells.
                let steps = (span * 1000.)
                    .floor()
                    .as_ivec2()
                    .min(glam::IVec2::splat(13));
                let inv = 1. / steps.max(glam::IVec2::ONE).as_vec2();
                for i in -steps.x..=steps.x {
                    for j in -steps.y..=steps.y {
                        let rel = vec2(i as f32, j as f32) * inv;
                        let p = ((center + rel * span) * 1000.).round() / 1000.;
                        let q = p + offset;
                        let goal = xz(q, top + ((high.y - low) * 0.6).clamp(0.07, 0.55));
                        if !layout.fits_room(p, limits)
                            || bottom.x + p.x < left
                            || high.x + p.x > right
                            || bottom.z + p.y < back
                            || high.z + p.y > front
                            || high.y + y > self.game.headroom(q) + 1.65
                            || !cover.clear(&shifted, p)
                            || !self.game.nav.line(eye, goal)
                            || self.reserved.iter().any(|s| s.crosses(eye, goal))
                            || self
                                .lanes
                                .iter()
                                .any(|e| shifted.iter().any(|s| e.at(-p).blocked(*s)))
                        {
                            continue;
                        }
                        let rank = 0.55 * rel.length_squared() + q.distance(self.camera.p);
                        positions.push((rank, p));
                    }
                }
                positions.sort_by(|a, b| a.0.total_cmp(&b.0));
                let usable = positions.into_iter().map(|(_, p)| p);
                let mut trials = 0;
                if let Some(p) = self
                    .game
                    .fit_where(&shifted, true, usable, self.reserved, |p| {
                        if trials >= 128 || samples_left < feet.len() {
                            return false;
                        }
                        trials += 1;
                        samples_left -= feet.len();
                        supports(room, owner, &feet, p, top)
                    })
                {
                    return Ok(Site {
                        at: xz(p, y),
                        parent: Some((parent, low)),
                    });
                }
            }
        }
        bail!(
            "No clear, level patch for a {:.2} × {:.2} m base. Keep the requested support, narrow the feet, or use another visible surface.",
            half.x * 2.,
            half.y * 2.
        )
    }
}

// Look down through the volume the object would occupy, not through the
// whole ceiling. Plates, centrepieces and overhanging shelves can spoil
// an otherwise good candidate. A round tabletop is not its square collider.
fn supports(room: &Hotel, owner: SurfaceOwner, feet: &[Solid], p: Vec2, top: f32) -> bool {
    feet.iter().all(|b| {
        let h = b.size.xz() * 0.483;
        let c = p + b.center.xz();
        let height = b.size.y.clamp(0.015, 0.06);
        [Vec2::ZERO, h, -h, vec2(h.x, -h.y), vec2(-h.x, h.y)]
            .into_iter()
            .all(|d| {
                room.surface_where(
                    xz(c + d, top + height + 0.003),
                    Vec3::NEG_Y,
                    height + 0.02,
                    |candidate, _| candidate == owner,
                )
                .is_some_and(|hit| hit.normal.y > 0.995 && (hit.point.y - top).abs() < 0.005)
            })
    })
}

fn prop_frame(p: &Prop) -> Mat4 {
    Mat4::from_translation(xz(p.at(), 0.)) * p.finish.matrix(Vec3::ZERO)
}

impl Support {
    pub(crate) fn name<'a>(&'a self, world: &'a Mood) -> Option<&'a str> {
        match &self.owner {
            Parent::Fixture(id) => Some(id),
            Parent::Prop(key) => world
                .props
                .iter()
                .find(|p| Arc::ptr_eq(&p.instance, key))
                .map(Prop::name),
        }
    }
    fn frames(&self, g: &Game, base: &Mood, world: &Mood) -> Option<(Mat4, Option<Mat4>)> {
        match &self.owner {
            Parent::Fixture(id) => {
                let f = g.hotel.fixtures.get(id)?;
                Some((f.changed_frame(&base.fixes)?, f.changed_frame(&world.fixes)))
            }
            Parent::Prop(key) => {
                let same = |p: &&Prop| Arc::ptr_eq(key, &p.instance);
                let old = base.props.iter().find(same)?;
                let next = world.props.iter().find(same).filter(|p| {
                    p.design == old.design
                        && p.loose.is_none()
                        && p.finish.fall.is_none()
                        && p.support.is_none()
                });
                Some((prop_frame(old), next.map(prop_frame)))
            }
        }
    }
}

/// Placement is resolved once. Moving or turning the support then carries
/// the same instance and all of its pinned parts. Directly moving the
/// object overrides the attachment. Cosmetic edits alone never detach it.
pub(crate) fn carry_supported(
    g: &Game,
    base: &Mood,
    world: &mut Mood,
    slots: &[usize],
    sites: Vec<Site>,
) -> Result<()> {
    // Include stored props. undoRemoval should put them back on their
    // support, even when it moved while the prop was out of sight.
    for i in 0..world.props.len() + world.removed.len() {
        let active = i < world.props.len();
        let p = if active {
            &world.props[i]
        } else {
            &world.removed[i - world.props.len()]
        };
        let Some(binding) = &p.support else {
            if p.loose.is_none()
                && let Some(lift) = p.finish.lift
                && base.props.iter().chain(&base.removed).any(|o| {
                    Arc::ptr_eq(&p.instance, &o.instance)
                        && o.loose.is_some()
                        && o.finish.lift == p.finish.lift
                })
            {
                let p = if active {
                    &mut world.props[i]
                } else {
                    &mut world.removed[i - world.props.len()]
                };
                p.finish.lift = None;
                if active && lift.abs() > 0.0001 {
                    let shift = Mat4::from_translation(Vec3::NEG_Y * lift);
                    for m in &mut world.environment.motion {
                        m.carry_mount(Some(i), shift, 0.);
                    }
                }
            }
            continue;
        };
        let Some(old) = base
            .props
            .iter()
            .chain(&base.removed)
            .find(|o| Arc::ptr_eq(&p.instance, &o.instance))
        else {
            bail!("Keep the original supported object.")
        };
        let frames = binding.frames(g, base, world);
        let bottom = binding.bottom;
        let loose_host = if active
            && p.loose.is_none()
            && old.finish.lift == p.finish.lift
            && old.at() == p.at()
        {
            match &binding.owner {
                Parent::Prop(key) => world
                    .props
                    .iter()
                    .find(|q| Arc::ptr_eq(&q.instance, key) && q.loose.is_some())
                    .map(|q| q.name().to_owned()),
                Parent::Fixture(_) => None,
            }
        } else {
            None
        };
        if let Some(host_name) = loose_host {
            bail!(
                "Move supported objects off {} before making it loose.",
                host_name
            );
        }
        let p = if active {
            &mut world.props[i]
        } else {
            &mut world.removed[i - world.props.len()]
        };
        if p.loose.is_some() {
            // Once loose, Jolt owns contact with any supporting surface.
            p.support = None;
            continue;
        }
        if !active
            && base
                .props
                .iter()
                .any(|o| Arc::ptr_eq(&p.instance, &o.instance))
        {
            p.support.as_mut().unwrap().parked_fit =
                frames.map(|(a, _)| a.inverse() * prop_frame(old));
        }
        if old.finish.lift != p.finish.lift {
            // An explicit new height wins. The script already moved the drives.
            p.support = None;
            continue;
        }
        let from = xz(p.at(), p.finish.lift.unwrap_or_default());
        let (to, turn) = if old.at() == p.at()
            && let Some((a, Some(b))) = frames
        {
            let ratio = p.finish.scale.unwrap_or(1.) / old.finish.scale.unwrap_or(1.);
            if a.abs_diff_eq(b, 0.00001) && ratio == 1. {
                continue;
            }
            let m = b * a.inverse();
            // Transform the contact, not the origin. The object's size
            // stays independent of its table, as does the 1 mm clearance.
            let contact = m.transform_point3(from + Vec3::Y * (bottom - 0.001));
            let next = bottom * ratio;
            p.support.as_mut().unwrap().bottom = next;
            (
                contact - Vec3::Y * (next - 0.001),
                m.z_axis.x.atan2(m.z_axis.z),
            )
        } else {
            // A missing support or an explicit horizontal move returns the
            // item to the floor. Pinned motion has already followed x and z.
            p.support = None;
            (xz(p.at(), 0.), 0.)
        };
        ensure!(
            to.is_finite() && to.y >= -0.0001,
            "Keep the object above the floor."
        );
        p.x = to.x;
        p.z = to.z;
        p.finish.lift = (to.y > 0.0001).then_some(to.y);
        if turn.abs() > 0.00001 {
            p.finish.yaw = Some((p.finish.yaw.unwrap_or_default() + turn.to_degrees()) % 360.);
        }
        let transform = Mat4::from_translation(to)
            * Mat4::from_rotation_y(turn)
            * Mat4::from_translation(-from);
        let mounts = if active {
            &mut world.environment.motion
        } else {
            &mut p.parked
        };
        for m in mounts {
            m.carry_mount(active.then_some(i), transform, turn.to_degrees());
        }
    }
    for (index, (&slot, site)) in slots.iter().zip(sites).enumerate() {
        let Some((owner, bottom)) = site.parent else {
            continue;
        };
        let new_support = matches!(owner,SurfaceOwner::Prop(i) if slots[..index].contains(&i));
        let owner = match owner {
            SurfaceOwner::Fixture(i) => Parent::Fixture(g.hotel.fixtures.all[i].id.clone()),
            SurfaceOwner::Prop(i) => {
                let p = world
                    .props
                    .get(i)
                    .context("Keep the supporting object in the room.")?;
                ensure!(
                    p.support.is_none() && p.loose.is_none() && i != slot,
                    "Use one stable support below the device."
                );
                Parent::Prop(p.instance.clone())
            }
            SurfaceOwner::Room => unreachable!(),
        };
        let binding = Support {
            owner,
            bottom,
            parked_fit: None,
        };
        if !new_support {
            ensure!(
                binding
                    .frames(g, base, world)
                    .is_some_and(|(a, b)| b.is_some_and(|b| a.abs_diff_eq(b, 0.00001))),
                "Keep the support in place during this build. It can move once the object is on top."
            );
        }
        // Initial tabletop height is already recorded in finish.lift;
        // once loose, Jolt simulates gravity and tabletop contact from here.
        if world.props[slot].loose.is_none() {
            world.props[slot].support = Some(binding);
        }
    }
    Ok(())
}

impl Support {
    // A rigid turn preserves the actual footprint, even when the corners
    // of its new axis-aligned bounds would hang off the table. Reuse the
    // proven local contact only, and still check the rest of the room.
    fn same_fit(&self, game: &Game, world: &Mood, i: usize) -> bool {
        let p = &world.props[i];
        let before = &game.mood;
        let Some((j, old)) = before
            .props
            .iter()
            .chain(&before.removed)
            .enumerate()
            .find(|(_, q)| Arc::ptr_eq(&q.instance, &p.instance))
        else {
            return false;
        };
        if old.support.as_ref() != Some(self)
            || old.design != p.design
            || old.breaches != p.breaches
            || old.finish.fall != p.finish.fall
        {
            return false;
        }
        let Some((a, Some(b))) = self.frames(game, before, world) else {
            return false;
        };
        let transform = b * a.inverse();
        if (transform.y_axis.y - 1.).abs() > 0.00001
            || !(transform * prop_frame(old)).abs_diff_eq(prop_frame(p), 0.00002)
        {
            return false;
        }
        if j >= before.props.len()
            && !self
                .parked_fit
                .is_some_and(|f| f.abs_diff_eq(b.inverse() * prop_frame(p), 0.00002))
        {
            return false;
        }
        let mounts = &before.environment.motion;
        let next = &world.environment.motion;
        // Decorative joints never reserve a volume. A resized or newly
        // attached solid drive, however, needs a new clearance test.
        let mut after = next.iter().filter(|s| s.occupies_mount(i));
        for s in mounts.iter().filter(|s| s.occupies_mount(j)) {
            let Some(t) = after.next() else {
                return false;
            };
            if s != t || !a.abs_diff_eq(b, 0.00001) {
                return false;
            }
        }
        after.next().is_none()
    }
}

/// The placement search checks translated geometry in the original room.
/// A later resize, rotation or restore can invalidate that footprint. Test
/// the actual new feet before publishing the new room, including any piles
/// of service pieces on the support. Never leave the old room half edited.
pub(crate) fn check_supports(game: &Game, h: &Hotel, world: &Mood) -> Result<()> {
    use SurfaceOwner::*;
    for (i, p) in world.props.iter().enumerate() {
        let Some(binding) = &p.support else { continue };
        let (owner, range) = match &binding.owner {
            Parent::Fixture(id) => {
                let (n, f) = h
                    .fixtures
                    .all
                    .iter()
                    .enumerate()
                    .find(|(_, f)| &f.id == id)
                    .context("The supporting surface is gone.")?;
                (Fixture(n), f.solids.clone())
            }
            Parent::Prop(key) => {
                let n = world
                    .props
                    .iter()
                    .position(|q| Arc::ptr_eq(&q.instance, key))
                    .context("The supporting object is gone.")?;
                (Prop(n), h.prop_solids[n].clone())
            }
        };
        let fitted = binding.same_fit(game, world, i);
        let slots = h.prop_solids[i].clone();
        let solids = &h.solids[slots.clone()];
        let top = p.finish.lift.unwrap_or(0.) + binding.bottom - 0.001;
        let feet: Vec<_> = solids
            .iter()
            .copied()
            .filter(|s| s.bottom() < top + 0.005)
            .collect();
        let mut blocks = solids.to_vec();
        game.reserve_mounts(&world.environment.motion, i, &mut blocks)?;
        let (_, hi) = bounds(&blocks);
        let (a, b) = bounds(&feet);
        let patch = h.solids[range.clone()].iter().find(|s| {
            let half = s.size * 0.5;
            (s.top() - top).abs() < 0.004
                && a.xz().cmpge((s.center - half).xz() - 0.002).all()
                && b.xz().cmple((s.center + half).xz() + 0.002).all()
        });
        let [left, back, right, front] = h.bounds.unwrap_or([-23.75, -16.7, 23.75, 16.7]);
        let clear = blocks.iter().all(|s| {
            let a = s.center - s.size * 0.5;
            let b = s.center + s.size * 0.5;
            a.x >= left
                && b.x <= right
                && a.z >= back
                && b.z <= front
                && !h.solids.iter().enumerate().any(|(k, other)| {
                    !slots.contains(&k)
                        && !(fitted && range.contains(&k))
                        && (s.center - other.center)
                            .abs()
                            .cmplt((s.size + other.size) * 0.5 - 0.0001)
                            .all()
                })
        });
        ensure!(
            clear
                && !feet.is_empty()
                && (fitted
                    || (patch.is_some_and(|&face| Cover::above(
                        h,
                        owner,
                        face,
                        (hi.y - top).max(0.05)
                    )
                    .clear(&blocks, Vec2::ZERO))
                        && supports(h, owner, &feet, Vec2::ZERO, top))),
            "Leave a clear, level patch under {}. Move the object off its support first if necessary.",
            p.name()
        );
    }
    Ok(())
}

// A support can carry small things without walk-blocking colliders, e.g.
// cutlery and transparent goblets. Rasterise their occupied footprint once
// per plane. A ray down each corner alone misses items INSIDE a broad base.
struct Cover {
    rows: Vec<[u128; 128]>,
    floor: f32,
    density: f32,
    origin: Vec2,
    inv: Vec2,
}
impl Cover {
    fn above(room: &Hotel, owner: SurfaceOwner, face: Solid, height: f32) -> Self {
        let mut c = Self {
            rows: vec![[0; 128]; 12],
            // A foot covers paper, petals and crumbs.
            floor: face.top() + 0.012,
            density: 12. / height,
            origin: face.center.xz() - face.size.xz() * 0.5,
            inv: 128. / face.size.xz().max(Vec2::splat(0.001)),
        };
        let floor = c.floor;
        let top = floor + height;
        room.visit_support(owner, |[a, b, d]| {
            let lo = a.min(b).min(d);
            let hi = a.max(b).max(d);
            if hi.y <= floor || lo.y > top {
                return;
            }
            if let Some((mask, z)) = c.span(lo.xz(), hi.xz()) {
                for level in c.levels(lo.y, hi.y) {
                    for row in &mut c.rows[level][z.clone()] {
                        *row |= mask;
                    }
                }
            }
        });
        c
    }

    fn span(&self, a: Vec2, b: Vec2) -> Option<(u128, std::ops::RangeInclusive<usize>)> {
        let lo = ((a - self.origin) * self.inv)
            .floor()
            .as_ivec2()
            .max(glam::IVec2::ZERO);
        let hi = ((b - self.origin) * self.inv)
            .floor()
            .as_ivec2()
            .min(glam::IVec2::splat(127));
        if lo.cmpgt(hi).any() {
            return None;
        }
        let mask = (u128::MAX << lo.x) & (u128::MAX >> (127 - hi.x));
        Some((mask, lo.y as usize..=hi.y as usize))
    }

    fn levels(&self, low: f32, high: f32) -> std::ops::RangeInclusive<usize> {
        let layer = |h: f32| (((h - self.floor) * self.density) as usize).min(self.rows.len() - 1);
        layer(low)..=layer(high)
    }

    fn clear(&self, feet: &[Solid], at: Vec2) -> bool {
        feet.iter().all(|b| {
            let p = b.center.xz() + at;
            let half = b.size.xz() * 0.5;
            self.span(p - half, p + half).is_none_or(|(mask, z)| {
                self.levels(b.bottom(), b.top())
                    .all(|l| self.rows[l][z.clone()].iter().all(|r| r & mask == 0))
            })
        })
    }
}
