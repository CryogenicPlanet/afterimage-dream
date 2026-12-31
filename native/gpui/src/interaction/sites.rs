//! Local placement uses the same transformed pieces as navigation. A hollow
//! frame can stand over a walkway even if its bounding box covers a guest.
use super::*;
use anyhow::Context;
use glam::{Vec3, Vec3Swizzles};
#[cfg(test)]
mod loose_tests;
mod support;
pub(crate) use support::{Plot, Support, carry_supported, check_supports};
use support::{Site, SupportingScene};

type SiteSurvey = (Vec<Site>, Vec<(usize, dream_scenery::design::CraftMetrics)>);

/// A layout is surveyed as a single footprint, with separate static
/// supports, movement clearances and post-placement object identities.
#[derive(Default)]
struct Layout {
    parts: Vec<Solid>,
    swept: Vec<Solid>,
    occupied: Vec<Solid>,
    // Each item has its own pivot and its own legal height even though
    // the shared footprint rests on a single plane.
    pivots: Vec<(Vec3, f32)>,
    bottom: Option<f32>,
    entry: Option<Access>,
}

impl Layout {
    fn fits_height(&self, y: f32) -> bool {
        self.pivots
            .iter()
            .all(|(d, max)| (0.0..=*max).contains(&(y + d.y)))
    }

    fn fits_room(&self, at: Vec2, [left, back, right, front]: [f32; 4]) -> bool {
        self.pivots.iter().all(|(d, _)| {
            let p = at + d.xz();
            p.x.abs() < 24.
                && p.y.abs() < 17.
                && (left..=right).contains(&p.x)
                && (back..=front).contains(&p.y)
        })
    }

    fn add(
        &mut self,
        game: &Game,
        motion: &[crate::transit::Spec],
        plot: &Plot,
        p: &Prop,
    ) -> Result<dream_scenery::design::CraftMetrics> {
        let design = p.design.as_ref().context("Give buildHere a new design.")?;
        ensure!(!design.suspended, "Use craft to hang a suspended design.");
        p.finish
            .validate_prop(&p.asset)
            .map_err(anyhow::Error::msg)?;
        ensure!(
            p.loose.is_none() || plot.entry.is_none(),
            "Cannot use walkIn() on a loose physics prop."
        );
        ensure!(
            plot.on.is_none() || (plot.entry.is_none() && p.finish.lift.is_none()),
            "Use walkIn for a floor structure. A tabletop object gets its height from the support."
        );
        let root = p.finish.matrix(Vec3::ZERO);
        let (boxes, metrics) = design
            .survey_with_metrics(root)
            .map_err(anyhow::Error::msg)?;
        let mut blocks: Vec<_> = crate::hotel::Hotel::design_solids(boxes).collect();
        ensure!(
            !blocks.is_empty(),
            "Give buildHere solid supports, or use craft with a fixed position."
        );
        let fixed = blocks.len();
        let mut delta = Vec3::ZERO;
        if let Some((_, at)) = plot.layout {
            let at = Vec2::from_array(at);
            ensure!(at.length() <= 5.001, "Keep each offset within 5 m.");
            // Every foot lands on the same face, even for designs with
            // different pivots. Record the exact lift for replay and carry.
            let low = bounds(&blocks).0.y;
            let y = if plot.on.is_some() {
                *self.bottom.get_or_insert(low) - low
            } else {
                0.
            };
            delta = xz(at, y);
        }
        game.reserve_mounts(motion, plot.slot, &mut blocks)?;
        if let Some(point) = plot.entry {
            ensure!(self.entry.is_none(), "Give each group one entrance.");
            let lane = Access::new(root, point, &blocks, fixed)?.at(delta.xz());
            ensure!(
                !self.occupied.iter().any(|&b| lane.blocked(b)),
                "Keep the group's entrance clear."
            );
            self.entry = Some(lane);
        } else if let Some(lane) = self.entry {
            ensure!(
                !blocks.iter().any(|&b| lane.at(-delta.xz()).blocked(b)),
                "Keep the group's entrance clear."
            );
        }
        for b in &mut blocks {
            b.center += delta;
        }
        let start = self.occupied.len();
        if p.loose.is_some() {
            let (lo, hi) = bounds(&blocks);
            self.occupied
                .push(reserve_loose_solid(Solid::new((lo + hi) * 0.5, hi - lo)));
        } else {
            self.occupied.extend_from_slice(&blocks);
        }
        for a in &self.occupied[start..] {
            ensure!(
                !self.occupied[..start].iter().any(|b| (a.center - b.center)
                    .abs()
                    .cmplt((a.size + b.size) * 0.5 - Vec3::splat(0.0001))
                    .all()),
                "Separate the items in buildGroup. {} overlaps another item.",
                p.name()
            );
        }
        self.parts.extend_from_slice(&blocks[..fixed]);
        self.swept.extend_from_slice(&blocks[fixed..]);
        let max_lift = if p.loose.is_some() {
            crate::dynamics::loose::MAX_LIFT
        } else {
            12.
        };
        self.pivots.push((delta, max_lift));
        Ok(metrics)
    }
}

fn is_loose_prop(p: &Prop) -> bool {
    p.loose.is_some() || matches!(p.asset.as_str(), "gift" | "case")
}

fn reserve_loose_solid(s: Solid) -> Solid {
    let min = s.center - s.size * 0.5;
    let mut max = s.center + s.size * 0.5;
    if min.y <= Solid::FLOOR_COVER && max.y <= Solid::FLOOR_COVER {
        max.y = Solid::FLOOR_COVER + 0.005;
    }
    // A newly planned body must reserve spawn space, but can be
    // pushed out of a walkway just like an already simulated one.
    Solid {
        movable: true,
        ..Solid::new((min + max) * 0.5, max - min)
    }
}

fn bounds(blocks: &[Solid]) -> (Vec3, Vec3) {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    for b in blocks {
        lo = lo.min(b.center - b.size * 0.5);
        hi = hi.max(b.center + b.size * 0.5);
    }
    (lo, hi)
}

// A requested passage is measured through the actual posts, not through
// a solid box around the entire arch. Keep this separate from solids so
// there is no invisible wall, blocked sight line or occupied player space.
#[derive(Clone, Copy)]
struct Access {
    landing: Vec2,
    outside: Vec2,
    top: f32,
}

impl Access {
    fn new(
        frame: glam::Mat4,
        [x, z, top]: [f32; 3],
        frame_blocks: &[Solid],
        fixed_count: usize,
    ) -> Result<Self> {
        ensure!(
            x.abs() <= 5. && z.abs() <= 5. && (0.0..=7.).contains(&top),
            "Use local x,z within ±5 m and foot level 0–7 m for walkIn."
        );
        let landing = frame.transform_point3(vec3(x, 0., z)).xz();
        let top = frame.transform_point3(vec3(x, top, z)).y;
        let front = frame.transform_vector3(Vec3::Z).xz().normalize_or_zero();
        let (lo, hi) = bounds(frame_blocks);
        let center = (lo + hi).xz() * 0.5;
        let half = (hi - lo).xz() * 0.5;
        ensure!(
            front != Vec2::ZERO && (landing - center).abs().cmple(half + 0.3).all(),
            "Put the walkIn landing inside the frame of the design."
        );
        let edge = (center - landing).dot(front) + half.dot(front.abs());
        let access = Self {
            landing,
            outside: landing + front * (edge + 0.55),
            top,
        };
        for b in &frame_blocks[..fixed_count] {
            if access.blocked(*b) {
                if b.top() <= 0.5 {
                    bail!(
                        "The entrance crosses a fixed {:.2} m sill. Lower all fixed base layers to a combined height of at most .14 m. The moving platform can start up to .20 m high.",
                        b.top()
                    );
                }
                if b.bottom() > 1. {
                    bail!(
                        "The walkIn landing or entrance has a beam at {:.2} m. Keep 2.1 m clear above the highest foot level ({:.2} m).",
                        b.bottom(),
                        top
                    );
                }
                bail!(
                    "The walkIn entrance is blocked. Leave a clear .85 m gap from +Z to local [{x:.2},{z:.2}] and move fixed posts to the sides."
                );
            }
        }
        Ok(access)
    }

    fn at(self, d: Vec2) -> Self {
        Self {
            landing: self.landing + d,
            outside: self.outside + d,
            ..self
        }
    }

    fn blocked(self, b: Solid) -> bool {
        if !b.blocks_walk(0.) {
            return false;
        }
        // Conservative horizontal sweep includes a little steering margin.
        // Keep the entire vertical stroke clear, including halfway through.
        let guard = Solid::new(b.center, b.size + vec3(0.56, 0., 0.56));
        let start = xz(self.landing, b.center.y);
        let end = xz(self.outside, b.center.y);
        (b.bottom() < 2.01 && guard.crosses(start, end))
            || (b.bottom() < self.top + 1.84 && guard.crosses(start, start))
    }

    fn fits(self, game: &Game, reserved: &[Solid]) -> bool {
        self.top <= game.headroom(self.landing)
            && game.nav.player(self.outside, 0.)
            && game.doorway_clear(self.outside, 0.)
            && game.nav.direct(xz(self.landing, 1.), xz(self.outside, 1.))
            && !game
                .nav
                .solids
                .iter()
                .chain(reserved)
                .any(|&b| self.blocked(b))
    }
}

impl Game {
    pub(super) fn fit_positions(
        &self,
        blocks: &[Solid],
        craft: bool,
        offsets: impl IntoIterator<Item = Vec2>,
        reserved: &[Solid],
    ) -> Option<Vec2> {
        self.fit_where(blocks, craft, offsets, reserved, |_| true)
    }

    fn fit_where(
        &self,
        blocks: &[Solid],
        craft: bool,
        offsets: impl IntoIterator<Item = Vec2>,
        reserved: &[Solid],
        mut supported: impl FnMut(Vec2) -> bool,
    ) -> Option<Vec2> {
        let (min, max) = bounds(blocks);
        let near = |at: Vec2, radius: f32| {
            at.cmpge(min.xz() - radius).all() && at.cmple(max.xz() + radius).all()
        };
        let hits_any = |solids: &[Solid], d: Vec2| {
            let offset = xz(d, 0.);
            let (lo, hi) = (min + offset, max + offset);
            solids.iter().any(|s| {
                let half = s.size * 0.5;
                s.above_floor(0.)
                    && lo.cmplt(s.center + half).all()
                    && hi.cmpgt(s.center - half).all()
                    && blocks.iter().any(|b| {
                        (b.center + offset - s.center)
                            .abs()
                            .cmplt((b.size + s.size) * 0.5)
                            .all()
                    })
            })
        };
        let overlaps = |d: Vec2| hits_any(&self.nav.solids, d) || hits_any(reserved, d);
        // For a craft, the walking-height bounds locate people who need
        // a way out. Only actual posts, panels, etc. occupy the floor.
        // Low step-over floor details still check solid overlaps below.
        let mut lo = glam::Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        for b in blocks {
            if b.blocks_walk(0.) && b.bottom() < 1.77 {
                lo = lo.min(b.center - b.size * 0.5);
                hi = hi.max(b.center + b.size * 0.5);
            }
        }
        let hull = lo.is_finite().then(|| Solid::new((lo + hi) * 0.5, hi - lo));
        let foot = crate::navigation::FOOT_RADIUS;
        let step_height = |at: Vec2| {
            if !near(at, foot) {
                return 0.;
            }
            blocks
                .iter()
                .filter_map(|b| b.step_top(at, foot))
                .fold(0_f32, f32::max)
        };
        let touches = |at: Vec2, feet: f32, radius: f32| {
            if !near(at, radius.max(foot)) {
                return false;
            }
            let raised = feet.max(step_height(at));
            hull.is_some_and(|hull| {
                hull.hits(at, 0., radius)
                    && (!craft || blocks.iter().any(|b| b.hits(at, 0., radius)))
            }) || (raised != 0. && blocks.iter().any(|b| b.hits(at, raised, radius)))
        };
        // Prior parts of this same request can supply either the new floor
        // or the low ceiling. Account for both, using the capsule the final
        // commit tests (guests have broader shoulders than the player).
        let body = |pos: Vec2, feet: f32, radius: f32| {
            let base = reserved
                .iter()
                .filter_map(|b| b.step_top(pos, foot))
                .fold(feet, f32::max);
            (pos, base, radius)
        };
        let bodies: Vec<_> = std::iter::once(body(self.camera.p, self.feet, 0.22))
            .chain(
                self.people
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| self.set.present[*i] && !self.party.is_chair_seated(*i))
                    .map(|(_, a)| body(a.pos, a.floor, 0.33)),
            )
            .collect();
        let occupied = |d: Vec2| {
            bodies.iter().any(|&(pos, feet, radius)| {
                let at = pos - d;
                let raised = step_height(at);
                touches(at, feet, radius + 0.05)
                    || (raised > feet
                        && (raised > self.headroom(pos)
                            || !self.doorway_clear(pos, raised)
                            || !self.nav.body_clear(pos, raised, radius)
                            || reserved.iter().any(|b| b.hits(pos, raised, radius))))
            })
        };
        let approaches: Vec<_> = self
            .hotel
            .portals
            .iter()
            .flat_map(crate::portal::Pair::doors)
            .flat_map(crate::portal::Door::approaches)
            .collect();
        let seals_exit = |d: Vec2| {
            if approaches.iter().any(|&q| touches(q - d, 0., 0.22)) {
                return true;
            }
            hull.is_some_and(|hull| {
                self.nav.seals_player_in(self.camera.p, |q| {
                    self.nav.player(q, 0.)
                        && !reserved
                            .iter()
                            .any(|s| !s.movable && s.blocks_player(q, 0.))
                        && (!hull.blocks_player(q - d, 0.)
                            || !blocks.iter().any(|b| b.blocks_player(q - d, 0.)))
                })
            })
        };
        let mut seen = Vec::new();
        let mut stack = Vec::new();
        let mut can_leave = |from: Vec2, d: Vec2, player: bool| {
            let Some(hull) = hull else {
                return true;
            };
            let radius = if player { 0.27 } else { 0.38 };
            if !hull.hits(from - d, 0., if player { radius } else { 1.42 }) {
                return true;
            }
            // Follow bends around the actual pieces and existing scenery.
            // A loose body can already touch its pusher. It blocks placement
            // at its current pose but cannot permanently seal a passage.
            // A metre of clear floor alone can still lie inside a large cage.
            // A start can be 1.42 m outside one face. The far edge is
            // clear of the opposite face by more than a body's radius.
            const STEP: f32 = 0.1;
            let edge = ((hull.size.x.max(hull.size.z) + 2.) / STEP).ceil() as usize;
            let n = 2 * edge + 1;
            seen.clear();
            seen.resize(n * n, false);
            stack.clear();
            stack.push(n * n / 2);
            seen[n * n / 2] = true;
            while let Some(i) = stack.pop() {
                let delta =
                    (vec2((i % n) as f32, (i / n) as f32) - Vec2::splat(edge as f32)) * STEP;
                let q = from + delta;
                let clear = if player {
                    self.nav.player(q, 0.)
                } else {
                    self.nav.clear(q)
                };
                if !clear
                    || !self.doorway_clear(q, 0.)
                    || reserved.iter().any(|s| !s.movable && s.hits(q, 0., radius))
                    || touches(q - d, 0., radius)
                {
                    continue;
                }
                if !hull.hits(q - d, 0., radius) && (player || delta.length_squared() >= 1.) {
                    return true;
                }
                if i < n || i >= n * (n - 1) || i % n == 0 || i % n == n - 1 {
                    continue;
                }
                for next in [i - 1, i + 1, i - n, i + n] {
                    if !seen[next] {
                        seen[next] = true;
                        stack.push(next);
                    }
                }
            }
            false
        };
        if !craft
            && !occupied(Vec2::ZERO)
            && !seals_exit(Vec2::ZERO)
            && !hits_any(reserved, Vec2::ZERO)
            && supported(Vec2::ZERO)
        {
            return Some(Vec2::ZERO);
        }
        offsets.into_iter().find(|&d| {
            !overlaps(d)
                && !occupied(d)
                && supported(d)
                && !seals_exit(d)
                && can_leave(self.camera.p, d, true)
                && self.people.iter().enumerate().all(|(i, a)| {
                    !self.set.present[i]
                        || can_leave(self.party.route_origin(i).unwrap_or(a.pos), d, false)
                })
        })
    }
}

impl Game {
    fn planned_prop_solids(
        &self,
        p: &Prop,
        grounded: bool,
        out: &mut Vec<Solid>,
    ) -> Result<Option<dream_scenery::design::CraftMetrics>> {
        if matches!(p.asset.as_str(), "gift" | "case") && p.loose.is_none() {
            let size = if p.asset == "gift" {
                vec3(0.62, 0.50, 0.58)
            } else {
                let form = dream_scenery::form("suitcase", p.variant(1) % 6).unwrap();
                vec3(form.width, form.solid_height, form.depth)
            };
            out.push(reserve_loose_solid(Solid::base(
                p.x, p.z, size.x, size.y, size.z,
            )));
            return Ok(None);
        }
        if let Some(design) = &p.design {
            p.finish
                .validate_prop(&p.asset)
                .map_err(anyhow::Error::msg)?;
            let mut finish = p.finish.clone();
            if grounded {
                finish.lift = None;
            }
            let root = glam::Mat4::from_translation(xz(p.at(), 0.)) * finish.matrix(Vec3::ZERO);
            let (boxes, metrics) = design
                .survey_with_metrics(root)
                .map_err(anyhow::Error::msg)?;
            let solids: Vec<_> = crate::hotel::Hotel::design_solids(boxes).collect();
            if !solids.is_empty() {
                if p.loose.is_some() {
                    let (lo, hi) = bounds(&solids);
                    out.push(reserve_loose_solid(Solid::new((lo + hi) * 0.5, hi - lo)));
                } else {
                    out.extend(solids);
                }
            }
            return Ok(Some(metrics));
        } else if ASSETS.contains(&p.asset.as_str()) && p.finish.validate_prop(&p.asset).is_ok() {
            if grounded && p.finish.lift.is_some() {
                let mut copy = p.clone();
                copy.finish.lift = None;
                out.extend(self.hotel.footprint(&copy));
            } else {
                out.extend(self.hotel.footprint(p));
            }
        }
        Ok(None)
    }

    /// Fit against the real room at the instant of application. Use the
    /// original view for framing, even if the player turned during a reply.
    pub(crate) fn find_builds(
        &self,
        aim: Option<&Aim>,
        world: &Mood,
        plots: &[Plot],
        origins: &[(Option<usize>, bool)],
        preparing: bool,
    ) -> Result<SiteSurvey> {
        let props = &world.props;
        let slots: Vec<_> = plots.iter().map(|b| b.slot).collect();
        ensure!(
            slots.len() <= crate::data::MAX_CUSTOM_DESIGNS,
            "At most {} custom designs fit in one layer.",
            crate::data::MAX_CUSTOM_DESIGNS
        );
        ensure!(
            preparing || !aim.map_or(self.excursion.is_some(), |a| a.projected),
            "Use an outdoor landmark for the landscape. buildHere places objects inside the room."
        );
        // Validate plot structure and cheap layer budgets before meshing any
        // non-plot custom props or running spatial placement surveys.
        let mut groups = Vec::new();
        {
            let mut idx = 0;
            while idx < plots.len() {
                let plot = &plots[idx];
                let count = if let Some((first, _)) = plot.layout {
                    ensure!(first == idx, "Keep buildGroup items together.");
                    let count = plots[idx..]
                        .iter()
                        .take_while(|p| p.layout.is_some_and(|(id, _)| id == first))
                        .count();
                    ensure!(count >= 2, "Use buildHere for a single item.");
                    ensure!(
                        count <= crate::data::MAX_GROUP_ITEMS,
                        "Use 2 to {} items in one buildGroup layout.",
                        crate::data::MAX_GROUP_ITEMS
                    );
                    count
                } else {
                    1
                };
                groups.push((idx, count));
                ensure!(
                    groups.len() <= crate::data::MAX_INDEPENDENT_PLACEMENTS,
                    "Use up to {} independent placements per rule, or combine related items with buildGroup.",
                    crate::data::MAX_INDEPENDENT_PLACEMENTS
                );
                for (j, part) in plots[idx..idx + count].iter().enumerate() {
                    ensure!(part.on == plot.on, "Give the group one support.");
                    let p = props
                        .get(part.slot)
                        .context("Keep each buildHere object in the room.")?;
                    ensure!(
                        p.asset == "custom"
                            && !p.house
                            && p.breaches.is_empty()
                            && p.finish.spill.is_none()
                            && !slots[..idx + j].contains(&part.slot)
                            && p.at() == Vec2::ZERO,
                        "Keep the original buildHere prop and its anchor, or use craft at fixed coordinates."
                    );
                }
                idx += count;
            }
        }
        crate::data::LayerDesignBudget::precheck_mood(world)?;
        // Seed the plot budget with already-validated metrics of unchanged
        // non-plot custom props (active and removed) so over-budget layers exit
        // before planned_prop_solids, survey_with_metrics, or placement search.
        let mut plot_budget = crate::data::LayerDesignBudget::default();
        let mut budgeted = vec![false; props.len()];
        let mut total_custom = 0usize;
        let old_len = self.mood.props.len();
        for (i, p) in world.props.iter().chain(&world.removed).enumerate() {
            if p.asset != "custom" || p.design.is_none() {
                continue;
            }
            total_custom += 1;
            if i < props.len() && slots.contains(&i) {
                continue;
            }
            let Some(orig_idx) = origins.get(i).and_then(|x| x.0) else {
                continue;
            };
            if origins[..i].iter().any(|x| x.0 == Some(orig_idx)) {
                continue;
            }
            let old = if orig_idx < old_len {
                self.mood.props.get(orig_idx)
            } else {
                self.mood.removed.get(orig_idx - old_len)
            };
            if let Some(old) = old
                && old.asset == p.asset
                && old.design == p.design
                && let Some(m) = old.craft_metrics.get()
            {
                plot_budget.add(m, p.loose.is_some())?;
                if i < props.len() {
                    budgeted[i] = true;
                }
            }
        }
        let unbudgeted = total_custom.saturating_sub(plot_budget.count);
        ensure!(
            plot_budget.units + unbudgeted * crate::data::SMALL_DESIGN_UNITS
                <= crate::data::LAYER_DESIGN_BUDGET_UNITS,
            "Custom designs exceed this layer's complexity budget ({}/{} units already used, including removed items). Simplify or clear an old design first.",
            plot_budget.units,
            crate::data::LAYER_DESIGN_BUDGET_UNITS
        );
        let camera = aim.map_or_else(|| self.viewpoint(), |a| a.camera);
        let mut surveyed_metrics = Vec::with_capacity(plots.len());
        let mut reserved = if preparing {
            vec![]
        } else {
            let mut r = self.other_mounts(&world.environment.motion, &slots)?;
            r.extend(
                self.world
                    .bodies
                    .iter()
                    .filter(|b| b.persistent)
                    .map(crate::dynamics::Loose::reservation_solid),
            );
            let mut survey_non_plot =
                |i: usize, p: &Prop, grounded: bool, r: &mut Vec<Solid>| -> Result<()> {
                    if let Some(metrics) = self.planned_prop_solids(p, grounded, r)?
                        && p.asset == "custom"
                        && !budgeted[i]
                    {
                        plot_budget.add(metrics, p.loose.is_some())?;
                        budgeted[i] = true;
                        surveyed_metrics.push((i, metrics));
                    }
                    Ok(())
                };
            for (i, p) in props.iter().enumerate() {
                if slots.contains(&i) {
                    continue;
                }
                if let Some(j) = support::old_prop_slot(&self.mood.props, props, origins, i) {
                    let old = &self.mood.props[j];
                    if is_loose_prop(p) {
                        if let Some(body) = self.world.bodies.iter().find(|b| {
                            !b.persistent && std::sync::Arc::ptr_eq(&b.prop.instance, &old.instance)
                        }) && old.same_geometry(p)
                        {
                            r.push(body.reservation_solid());
                        } else {
                            survey_non_plot(i, p, false, &mut r)?;
                        }
                    } else if is_loose_prop(old) {
                        survey_non_plot(i, p, old.finish.lift == p.finish.lift, &mut r)?;
                    } else if !old.same_geometry(p) {
                        let grounded = old.support.is_some()
                            && old.at() != p.at()
                            && old.finish.lift == p.finish.lift;
                        survey_non_plot(i, p, grounded, &mut r)?;
                    }
                } else {
                    let grounded = p.loose.is_none()
                        && origins
                            .get(i)
                            .and_then(|x| x.0)
                            .filter(|&j| !origins[..i].iter().any(|x| x.0 == Some(j)))
                            .and_then(|j| j.checked_sub(self.mood.props.len()))
                            .and_then(|k| self.mood.removed.get(k))
                            .is_some_and(|old| {
                                old.asset == p.asset
                                    && old.loose.is_some()
                                    && old.finish.lift == p.finish.lift
                            });
                    survey_non_plot(i, p, grounded, &mut r)?;
                }
            }
            r
        };
        let mut lanes = Vec::new();
        let mut sites = Vec::new();
        for (i, count) in groups {
            let plot = &plots[i];
            let mut layout = Layout::default();
            for part in &plots[i..i + count] {
                let p = &props[part.slot];
                let metrics = layout.add(self, &world.environment.motion, part, p)?;
                plot_budget.add(metrics, p.loose.is_some())?;
                surveyed_metrics.push((part.slot, metrics));
            }
            // Validate geometry at queue time. Choose the real support and
            // reserve the complete footprint only when the cue is released.
            if preparing {
                // A pending shape can be wider than the gap between the
                // player and a wall. Test its size at a neutral origin.
                sites.extend(std::iter::repeat_n(Site::floor(Vec2::ZERO), count));
                continue;
            }
            let fixed = layout.parts.len();
            layout.parts.append(&mut layout.swept);
            let entry = layout.entry;
            let site = if let Some(on) = &plot.on {
                SupportingScene {
                    game: self,
                    camera,
                    aim,
                    world,
                    origins,
                    reserved: &reserved,
                    earlier: &slots[..i],
                    sites: &sites,
                    lanes: &lanes,
                }
                .place(on, &layout, fixed)?
            } else {
                Site::floor(self.visible_site(camera, &layout, &reserved, &lanes)?)
            };
            if let Some(lane) = entry {
                lanes.push(lane.at(site.at.xz()));
            }
            for mut s in layout.occupied {
                s.center += site.at;
                reserved.push(s);
            }
            sites.extend(
                layout
                    .pivots
                    .into_iter()
                    .map(|(delta, _)| site.offset(delta)),
            );
        }
        Ok((sites, surveyed_metrics))
    }

    fn visible_site(
        &self,
        camera: Camera,
        layout: &Layout,
        reserved: &[Solid],
        lanes: &[Access],
    ) -> Result<Vec2> {
        let blocks = &layout.parts;
        let entry = layout.entry;
        let room = self.hotel.bounds.unwrap_or([-23.75, -16.7, 23.75, 16.7]);
        let [left, back, right, front] = room;
        let (lo, hi) = bounds(blocks);
        let size = hi - lo;
        let center = (lo + hi) * 0.5;
        let eye = xz(camera.p, camera.eye);
        let forward = -heading(camera.yaw);
        let lateral = forward.perp();
        let depth = size.xz().dot(forward.abs()) * 0.5;
        let width = size.xz().dot(lateral.abs());
        // Small props need to clear the bottom of the view. Set the near
        // edge of a large structure within a few steps of the viewer.
        let preferred = (0.74 * width)
            .max((camera.eye - center.y).abs() * 1.75)
            .clamp(1.65, 4.);
        let mut candidates = Vec::with_capacity(21 * 33);
        for j in 0..21 {
            let gap = 0.60 + 0.30 * j as f32;
            for k in -16..=16 {
                let side = 0.30 * k as f32;
                if side.abs() > (gap + depth) * 0.85 {
                    continue;
                }
                let point = camera.p + forward * (gap + depth) + lateral * side;
                // Give JS stable, millimetre-precise coordinates for mounts.
                let d = ((point - center.xz()) * 1000.).round() / 1000.;
                if !layout.fits_room(d, room)
                    || lo.x + d.x < left
                    || hi.x + d.x > right
                    || lo.z + d.y < back
                    || hi.z + d.y > front
                {
                    continue;
                }
                let score = (gap - preferred).powi(2) + 2.25 * side * side;
                candidates.push((score, d));
            }
        }
        candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
        let offsets = candidates.into_iter().map(|(_, d)| d).filter(|&d| {
            // A mat may be thinner than the existing runner. Aim just
            // above the covers so they cannot hide the mat's midpoint.
            let target = xz(center.xz() + d, center.y.max(Solid::FLOOR_COVER + 0.01));
            self.nav.line(eye, target)
                && !reserved.iter().any(|s| s.crosses(eye, target))
                && entry.is_none_or(|e| e.at(d).fits(self, reserved))
                && !lanes.iter().any(|e| {
                    let lane = e.at(-d);
                    blocks.iter().any(|&s| lane.blocked(s))
                })
        });
        self.fit_positions(blocks, true, offsets, reserved).with_context(||
            format!("No clear spot in view for {:.1} × {:.1} × {:.1} m (width, height, depth). Shrink the design or pick open ground.",size.x,size.y,size.z))
    }
}
