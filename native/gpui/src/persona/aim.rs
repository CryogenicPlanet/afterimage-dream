//! Resolve the player's ray once. A moving building can leave this ray before
//! its turn comes up, or a second object can move directly in front of it.
use crate::{
    data::{Change, Edit, Prop, heading, xz},
    environment::survey,
    game::Game,
    stage::Camera,
};
use anyhow::{Result, ensure};
use dream_scenery::{
    design::Design,
    vista::{Landmark, Target},
};
use glam::{Vec2, Vec3};
use serde_json::{Value, json};
use std::rc::Rc;

#[derive(Clone)]
enum Hit {
    Fixture(String),
    // Only a follow-up belonging to this plan may address the hidden slot.
    HiddenFixture(String, crate::scenery_edit::Alteration),
    Prop(Rc<Prop>, Vec2),
    FixedGift,
    Lot {
        kind: &'static str,
        key: u32,
        base: Vec2,
        seed: u32,
    },
    Landmark {
        design: Rc<Design>,
        index: usize,
        anchor: LandmarkAnchor,
    },
}

// Erasing or splitting a copy renumbers later siblings. Prepared code can
// already contain the 1-based index. Count stacked copies on each side of
// that slot so a neighbour at the same X,Z cannot quietly take its place.
#[derive(Clone, Copy, PartialEq)]
struct LandmarkAnchor {
    at: Vec2,
    before: usize,
    after: usize,
}
fn landmark_anchor(item: &Landmark, index: usize) -> Option<LandmarkAnchor> {
    let i = index.checked_sub(1)?;
    let p = item.placements.get(i)?;
    let stacked = |copies: &[dream_scenery::vista::Placement]| {
        copies.iter().filter(|q| q.x == p.x && q.z == p.z).count()
    };
    Some(LandmarkAnchor {
        at: Vec2::new(p.x, p.z),
        before: stacked(&item.placements[..i]),
        after: stacked(&item.placements[index..]),
    })
}

#[derive(Clone)]
pub(crate) struct Aim {
    pub(crate) camera: Camera,
    pub(crate) projected: bool,
    pub(super) terrain: Option<[f32; 3]>,
    pub(super) blocked: bool,
    hit: Option<Hit>,
}

// Give the model and the edit realm the same decimal address captured
// at submission. A moving body may be somewhere else by the time it replies.
fn prop_address(p:&Prop,at:Vec2)->Value {
    let coord=|v:f32|v.to_string().parse::<serde_json::Number>().unwrap();
    json!({"name":p.name(),"x":coord(at.x),"z":coord(at.y)})
}

impl Aim {
    pub(crate) fn requested(g: &Game, text: &str) -> Option<Self> {
        if text.trim_start().starts_with("js:") {
            return None;
        }
        let lower = text.to_ascii_lowercase();
        let mut relative = false;
        let mut prior = "";
        let mut indefinite = false;
        for word in lower
            .split(|c: char| !c.is_alphanumeric())
            .filter(|s| !s.is_empty())
        {
            // "A wand that turns snow to rain" describes a new object.
            // Only pin the ray if there is an actual pointing clause.
            let relative_clause = word == "that" && indefinite;
            if matches!(word, "a" | "an" | "some" | "something") {
                indefinite = true;
            } else if matches!(
                word,
                "and"
                    | "then"
                    | "that"
                    | "at"
                    | "on"
                    | "to"
                    | "near"
                    | "behind"
                    | "above"
                    | "from"
                    | "of"
                    | "beside"
                    | "under"
                    | "inside"
                    | "like"
                    | "around"
                    | "through"
            ) {
                indefinite = false;
            }
            if matches!(
                word,
                "this"
                    | "these"
                    | "those"
                    | "there"
                    | "pointing"
                    | "aiming"
                    | "looking"
                    | "facing"
                    | "staring"
                    | "crosshair"
                    | "crosshairs"
            ) || (word == "that"
                && !relative_clause
                && !matches!(prior, "so" | "sure" | "ensure" | "such"))
            {
                return Some(Self::read(g));
            }
            relative |= matches!(word, "here" | "ahead")
                || matches!(
                    (prior, word),
                    ("my", "left" | "right" | "feet" | "head" | "side")
                        | (
                            "of" | "behind"
                                | "above"
                                | "below"
                                | "under"
                                | "beside"
                                | "around"
                                | "beneath"
                                | "near",
                            "me"
                        )
                );
            prior = word;
        }
        // “In front of me” needs the old pose. A coincidental object under
        // the crosshair is not a prerequisite for placing something there.
        relative.then(|| Self {
            hit: None,
            ..Self::read(g)
        })
    }

    pub(super) fn read(g: &Game) -> Self {
        let camera = g.viewpoint();
        Self::trace(g, camera, 151., |eye, unit, limit| {
            let (step, t) = Self::segment(g, camera, eye, unit, limit);
            t.map(|_| step)
        })
        .unwrap_or_else(|| Self {
            camera,
            projected: g.excursion.is_some(),
            terrain: None,
            blocked: false,
            hit: None,
        })
    }

    /// Use the same bent world and occluders for pointing, editing and
    /// first-person interactions. Limits are measured along the optical ray.
    pub(crate) fn trace<T>(
        g: &Game,
        camera: Camera,
        limit: f32,
        ray: impl FnMut(Vec3, Vec3, f32) -> Option<T>,
    ) -> Option<T> {
        let eye = xz(camera.p, camera.eye);
        let unit = xz(
            -heading(camera.yaw) * camera.pitch.cos(),
            camera.pitch.sin(),
        );
        let bend = g.bend();
        let detached = g.excursion.as_ref().is_some_and(|e| e.detached());
        let (world, forward) = if detached || bend.bend[2] == 0. {
            (eye, unit)
        } else {
            (bend.point(eye), bend.direction(eye, unit))
        };
        Self::trace_world(g, world, forward, limit, ray)
    }

    /// In folded space the lens and the held object start at different
    /// points. March both rays against the same inverse map.
    pub(crate) fn trace_world<T>(
        g: &Game,
        world: Vec3,
        forward: Vec3,
        limit: f32,
        mut ray: impl FnMut(Vec3, Vec3, f32) -> Option<T>,
    ) -> Option<T> {
        let bend = g.bend();
        if bend.bend[2] == 0. {
            return ray(world, forward, limit);
        }
        // A straight line of sight is now curved in map space. Invert
        // the ray in short chords and let the usual occlusion ordering
        // choose objects. A ray through the void can find the street again.
        // Combine collinear chords away from the actual turn.
        let mut first: Option<Vec3> = None;
        let mut last: Option<Vec3> = None;
        let mut cast = |a: Vec3, b: Vec3| {
            let length = a.distance(b);
            if !(0.00001..200.).contains(&length) {
                return None;
            }
            ray(a, (b - a) / length, length)
        };
        let steps = (limit * 4.).ceil() as usize;
        for i in 0..=steps + 1 {
            let current = if i > steps {
                None
            } else {
                bend.unmap(world + forward * (i as f32 * 0.25).min(limit))
                    .filter(|p| p.is_finite() && p.abs().max_element() <= 384.)
            };
            if let (Some(a), Some(b)) = (first, last) {
                let continuing = current.is_some_and(|c| {
                    let delta: Vec3 = c - b;
                    if delta.length_squared() > 1.5 {
                        return false;
                    }
                    let unit = (b - a).normalize_or_zero();
                    delta.dot(unit) > 0. && delta.cross(unit).length_squared() < 1e-8
                });
                if !continuing {
                    if let Some(found) = cast(a, b) {
                        return Some(found);
                    }
                    first = if current.is_some_and(|c| c.distance(b) < 20.) {
                        Some(b)
                    } else {
                        current
                    };
                }
            } else {
                first = current;
            }
            last = current;
        }
        None
    }
    pub(crate) fn segment(
        g: &Game,
        camera: Camera,
        eye: Vec3,
        unit: Vec3,
        limit: f32,
    ) -> (Self, Option<f32>) {
        let far = eye + unit * limit;
        let room = g
            .nav
            .solids
            .iter()
            .enumerate()
            .filter_map(|(idx, s)| s.hit_fraction(eye, far).map(|t| (idx, t * limit)))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let landscape = &g.mood.environment.landscape;
        let view = survey(g.hotel.seed, g.hotel.footprint_site(), landscape).ok();
        let deck = view
            .as_ref()
            .and_then(|m| m.foundation_hit(eye, unit))
            .unwrap_or(limit)
            .min(limit);
        let set = room.map_or(deck, |(_, t)| t.min(deck));
        let body = g
            .world
            .loose_hit(eye, far)
            .filter(|(t, _)| *t * limit < set);
        let set = body.map_or(set, |(t, _)| t * limit);
        let ground = view.as_ref().and_then(|m| m.surface_hit(eye, unit, set));
        let scenery = view
            .as_ref()
            .and_then(|m| m.target_at(eye, unit, g.time(), ground.unwrap_or(set)));
        let distance = scenery
            .as_ref()
            .map(|(_, t)| *t)
            .or(ground)
            .or((set < limit).then_some(set));
        let scenery = scenery.map(|(target, _)| target);
        let blocked = scenery.is_none() && ground.is_none() && set < limit;
        let terrain = ground
            .filter(|_| scenery.is_none())
            .map(|t| (eye + unit * t).to_array().map(|v| (v * 10.).round() * 0.1));
        let hit = match (scenery, body) {
            (Some(Target::Lot(p)), _) => Some(Hit::Lot {
                kind: p.kind,
                key: p.key,
                base: p.base,
                seed: landscape.seed.unwrap_or(g.hotel.seed),
            }),
            (Some(Target::Structure { name, placement }), _) => landscape
                .landmarks
                .iter()
                .find(|l| l.design.name == name)
                .and_then(|l| {
                    Some(Hit::Landmark {
                        design: Rc::new(l.design.clone()),
                        index: placement,
                        anchor: landmark_anchor(l, placement)?,
                    })
                }),
            (None, Some((_, prop))) if blocked => {
                Some(prop.map_or(Hit::FixedGift, |p| {
                    let at=g.world.location(p).map_or_else(||p.at(), |v| Vec2::new(v.x,v.z));
                    Hit::Prop(Rc::new(p.clone()),at)
                }))
            }
            (None, _) if blocked => room.filter(|&(_, t)| t <= deck).and_then(|(idx, _)| {
                if let Some(f) = g
                    .hotel
                    .fixtures
                    .all
                    .iter()
                    .find(|s| s.solids.contains(&idx))
                {
                    return Some(Hit::Fixture(f.id.clone()));
                }
                let prop = if idx < g.hotel.solids.len() {
                    let i = g
                        .hotel
                        .prop_solids
                        .iter()
                        .position(|range| range.contains(&idx))?;
                    g.mood.props.get(i)?
                } else {
                    // Dynamics::routes appends the upright stands in this order.
                    &g.world
                        .stands
                        .iter()
                        .filter(|s| s.upright)
                        .nth(idx - g.hotel.solids.len())?
                        .prop
                };
                Some(Hit::Prop(Rc::new(prop.clone()),prop.at()))
            }),
            (None, _) => None,
        };
        (
            Self {
                camera,
                projected: g.excursion.is_some(),
                terrain,
                blocked,
                hit,
            },
            distance,
        )
    }
    pub(crate) fn support(&self, g: &Game) -> Option<crate::hotel::SurfaceOwner> {
        use crate::hotel::SurfaceOwner;
        match self.hit.as_ref()? {
            Hit::Fixture(id) => g
                .hotel
                .fixtures
                .all
                .iter()
                .position(|f| &f.id == id)
                .map(SurfaceOwner::Fixture),
            Hit::Prop(p, _) => g
                .mood
                .props
                .iter()
                .position(|q| std::sync::Arc::ptr_eq(&q.instance, &p.instance))
                .map(SurfaceOwner::Prop),
            _ => None,
        }
    }

    /// While Terra plans an edit a ball can roll past its twin. Bind the
    /// original address to its owner without moving the owner's spawn point.
    pub(super) fn body_address(&self, g: &Game, snapshot: &crate::data::Mood) -> Option<Value> {
        let Hit::Prop(p, at) = self.hit.as_ref()? else { return None };
        g.world.location(p)?;
        let slot = snapshot.props.iter().position(|q| q.same_rigid_body(p))?;
        let mut address=prop_address(p,*at);
        address["slot"]=slot.into();
        address["asset"]=json!(p.asset);
        Some(address)
    }

    pub(crate) fn has_target(&self) -> bool {
        self.hit.is_some()
    }

    pub(crate) fn describe(&self, brief: &mut Value) {
        match &self.hit {
            Some(Hit::FixedGift) => brief["aimedDecoration"] = json!("fixed gift, not editable"),
            Some(Hit::Fixture(id) | Hit::HiddenFixture(id, _)) => brief["aimedFixture"] = json!(id),
            Some(Hit::Prop(p, at)) => brief["aimedProp"] = prop_address(p,*at),
            Some(Hit::Lot { kind, key, .. }) => {
                brief["aimedOutside"] = json!(format!("{kind}.{key}"))
            }
            Some(Hit::Landmark { design, index, .. }) => {
                brief["aimedLandmark"] = json!({"name":design.name,"index":index})
            }
            None => {}
        }
    }

    /// fallCandle() usually means nearest to the player. For a pointing
    /// request keep the original stand, including when releasing a timer.
    pub(crate) fn bind_candle(&self, change: &mut Change) -> Result<()> {
        let Some(Hit::Prop(p, _)) = &self.hit else {
            return Ok(());
        };
        if p.asset == "candelabra" {
            let count = change
                .edits
                .iter()
                .filter(|e| matches!(e, Edit::Tip { .. }))
                .count();
            for edit in &mut change.edits {
                if let Edit::Tip { x, z } = edit {
                    ensure!(
                        change.w.props.contains(p.as_ref()),
                        "The pointed candle would be removed before it falls."
                    );
                    if x.is_none() || z.is_none() {
                        ensure!(count == 1, "Give positions for multiple candelabra.");
                        *x = Some(p.x);
                        *z = Some(p.z);
                    }
                }
            }
        }
        Ok(())
    }

    /// A plan can deliberately hide its target and restore it later. Save
    /// the result of setup, not permission for a delayed edit to overwrite
    /// another change to that fixture.
    pub(crate) fn after_setup(&self, g: &Game) -> Self {
        let mut next = self.clone();
        if let Some(Hit::Fixture(id)) = &self.hit
            && let Some(f) = g.hotel.fixtures.get(id)
            && f.hidden()
        {
            next.hit = Some(Hit::HiddenFixture(id.clone(), f.patch.clone()));
        }
        next
    }

    /// Recheck identity, never re-cast the ray. A nearest-name prop helper
    /// would otherwise silently select another copy after removal or a move.
    pub(crate) fn validate(&self, g: &Game) -> Result<()> {
        let landscape = &g.mood.environment.landscape;
        let live = match &self.hit {
            None => true,
            Some(Hit::FixedGift) => anyhow::bail!("The original gift pile cannot be edited."),
            Some(Hit::Fixture(id)) => g.hotel.fixtures.get(id).is_some_and(|f| !f.hidden()),
            Some(Hit::HiddenFixture(id, expected)) => g
                .hotel
                .fixtures
                .get(id)
                .is_some_and(|f| f.patch == *expected),
            Some(Hit::Prop(old, _)) if old.asset == "candelabra" => g
                .world
                .stands
                .iter()
                .any(|s| s.upright && s.prop.same_body(old)),
            Some(Hit::Prop(old, _)) if old.loose.is_some() => g.mood.props.iter().any(|p| p.same_rigid_body(old)),
            Some(Hit::Prop(old, _)) => {
                let mut copies = g
                    .mood
                    .props
                    .iter()
                    .filter(|p| p.name() == old.name() && p.at() == old.at());
                let matches = copies.next().is_some_and(|p| {
                    p.asset == old.asset && p.house == old.house && p.design == old.design
                });
                ensure!(
                    copies.next().is_none(),
                    "Two props share that address. Point at a distinct prop."
                );
                matches
            }
            Some(Hit::Lot {
                kind,
                key,
                base,
                seed,
            }) => {
                *seed == landscape.seed.unwrap_or(g.hotel.seed)
                    && survey(g.hotel.seed, g.hotel.footprint_site(), landscape).is_ok_and(|view| {
                        view.parcels.iter().any(|p| {
                            p.kind == *kind
                                && p.key == *key
                                && p.base == *base
                                && !p.range.is_empty()
                        })
                    })
            }
            Some(Hit::Landmark {
                design,
                index,
                anchor,
            }) => landscape
                .landmarks
                .iter()
                .any(|l| l.design == **design && landmark_anchor(l, *index) == Some(*anchor)),
        };
        ensure!(live, "The original target is gone or moved. Point again.");
        Ok(())
    }
}
