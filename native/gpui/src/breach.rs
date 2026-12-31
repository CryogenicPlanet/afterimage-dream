//! Interior walls register their actual placement while they draw. Damage
//! lives in panel space so a moving, rotated or restored prop keeps its hole.
use super::*;
use crate::{
    data::{Change, Edit},
    game::Game,
};
use anyhow::{Result, ensure};
use glam::Vec3Swizzles;
use serde::{Deserialize, Serialize};

#[path = "breach/section.rs"]
mod section;
pub(super) use section::Section;

const LIMIT: usize = 24;
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Breach {
    pub(crate) panel: Vec2,
    cut: Cut,
}

pub(crate) fn check_script(old: &Mood, w: &Mood) -> Result<()> {
    ensure!(
        w.breaches == old.breaches,
        "Use fracture(point, radius) to open a wall."
    );
    let mut previous: Vec<_> = old
        .props
        .iter()
        .chain(&old.removed)
        .filter(|p| !p.breaches.is_empty())
        .collect();
    for p in w
        .props
        .iter()
        .chain(&w.removed)
        .filter(|p| !p.breaches.is_empty())
    {
        let i = previous
            .iter()
            .position(|q| q.asset == p.asset && q.house == p.house && q.breaches == p.breaches)
            .ok_or_else(|| anyhow::anyhow!("Use fracture(point, radius) to break a wall."))?;
        previous.swap_remove(i);
    }
    Ok(())
}

pub(crate) fn validate(w: &Mood) -> Result<()> {
    // An origin can sit outside the wall as long as the disc reaches
    // the rectangle. Fixed panels are at most 9.2 m wide and 5.3 m tall.
    let valid = |c: &Cut, width: f32, height: f32, max: f32| {
        let p = vec2(c.x, c.y);
        let nearest = p.clamp(vec2(-width * 0.5, 0.), vec2(width * 0.5, height));
        (0.01..=max).contains(&c.radius) && p.distance_squared(nearest) < c.radius * c.radius
    };
    let mut n = w.breaches.len();
    ensure!(
        w.breaches.iter().all(|b| {
            b.panel.abs().cmple(vec2(24., 17.)).all() && valid(&b.cut, 9.2, 5.3, 8.001)
        }),
        "Invalid panel damage."
    );
    for p in w.props.iter().chain(&w.removed) {
        n += p.breaches.len();
        ensure!(
            p.breaches.is_empty()
                || (p.asset == "wall" && p.breaches.iter().all(|c| valid(c, 3.08, 3.05, 80.))),
            "Invalid wall prop damage."
        );
    }
    ensure!(n <= LIMIT, "Too many openings in this layer.");
    Ok(())
}

#[derive(Clone, Copy)]
pub(super) enum Mount<'a> {
    Front,
    Side,
    Screen,
    Garage(&'a [Cut]),
    Prop(&'a Prop),
}
impl Mount<'_> {
    pub(super) fn side(self) -> bool {
        matches!(self, Self::Side | Self::Screen)
    }
}

#[derive(Clone, Copy)]
enum Owner {
    Panel(Vec2),
    Prop(usize),
}
#[derive(Clone)]
struct Wall {
    owner: Owner,
    frame: Mat4,
    size: Vec3,
}

#[derive(Default, Clone)]
pub(crate) struct Walls {
    fixed: Vec<Breach>,
    panels: Vec<Wall>,
}
impl Walls {
    pub(super) fn new(fixed: &[Breach]) -> Self {
        Self {
            fixed: fixed.to_vec(),
            ..Default::default()
        }
    }

    pub(crate) fn is_intact(&self) -> bool {
        self.fixed.is_empty()
    }
}

impl Wall {
    // The blast origin can be on either face or in open space beside the
    // panel. A grazing sphere cuts a smaller circle than a direct impact.
    fn project(&self, at: Vec3, radius: f32) -> Option<Cut> {
        let p = self.frame.inverse().transform_point3(at);
        if !p.is_finite() {
            return None;
        }
        let depth = (p.z.abs() - self.size.z * 0.5).max(0.);
        let r2 = (radius / self.frame.x_axis.truncate().length()).powi(2) - depth * depth;
        let half = self.size.x * 0.5;
        let nearest = p.truncate().clamp(vec2(-half, 0.), vec2(half, self.size.y));
        if r2 < nearest.distance_squared(p.truncate()) + 0.0001 {
            return None;
        }
        Some(Cut {
            x: p.x,
            y: p.y,
            radius: r2.sqrt().min(80.),
        })
    }
}

impl Walls {
    /// Project damage in the requested layout. Do not mutate live geometry
    /// until the rest of the rule and routes have also passed preflight.
    fn project(&self, next: &mut Mood, position: Vec3, radius: f32) -> Result<bool> {
        ensure!(
            position.is_finite() && (0.08..=8.).contains(&radius),
            "Use a finite impact point and a breach radius of 0.08–8 m."
        );
        let mut touched = false;
        for wall in &self.panels {
            let Some(cut) = wall.project(position, radius) else {
                continue;
            };
            let covers = |old: &Cut, cut: &Cut| {
                let gap = vec2(old.x, old.y).distance(vec2(cut.x, cut.y));
                (gap < 0.0001 && cut.radius <= old.radius)
                    || gap + cut.radius * 1.17 <= old.radius * 0.83
            };
            match wall.owner {
                Owner::Panel(panel) => {
                    if next
                        .breaches
                        .iter()
                        .any(|b| b.panel == panel && covers(&b.cut, &cut))
                    {
                        continue;
                    }
                    next.breaches
                        .retain(|b| b.panel != panel || !covers(&cut, &b.cut));
                    next.breaches.push(Breach { panel, cut });
                }
                Owner::Prop(i) => {
                    let holes = &mut next.props[i].breaches;
                    if holes.iter().any(|old| covers(old, &cut)) {
                        continue;
                    }
                    holes.retain(|old| !covers(&cut, old));
                    holes.push(cut);
                }
            }
            touched = true;
        }
        Ok(touched)
    }
}

impl Game {
    pub(crate) fn prepare_fractures(&self, c: &mut Change) -> Result<()> {
        if !c
            .edits
            .iter()
            .any(|e| matches!(e, Edit::Fracture { .. } | Edit::Blast { .. }))
        {
            return Ok(());
        }
        let rebuilt = self.restage(&c.w).then(|| self.staged_hotel(&c.w));
        let base = rebuilt.as_ref().unwrap_or(&self.hotel);
        let mut requested = false;
        // A model may ask explicitly for a wider cut along with the wave.
        // Associate by centre, regardless of the order of those operations.
        let waves: Vec<_> = c
            .edits
            .iter()
            .filter_map(|e| match e {
                Edit::Blast { wave } => Some(wave.point()),
                _ => None,
            })
            .collect();
        let mut widened = Vec::new();
        let mut changed = false;
        for edit in &mut c.edits {
            match edit {
                Edit::Fracture { x, y, z, radius } => {
                    let at = vec3(*x, *y, *z);
                    if waves.iter().any(|p| p.distance_squared(at) < 0.0004) {
                        let mut trial = c.w.clone();
                        if base.walls.project(&mut trial, at, *radius)?
                            && validate(&trial).is_ok()
                            && base.has_new_opening(&self.staged_hotel(&trial))
                        {
                            widened.push(at);
                            c.w = trial;
                        }
                    } else {
                        requested = true;
                        changed |= base.walls.project(&mut c.w, at, *radius)?;
                    }
                }
                Edit::Blast { wave } => {
                    // Free air, already open panels and the structural edit
                    // budget must never suppress the physical pressure wave.
                    let mut trial = c.w.clone();
                    if base
                        .walls
                        .project(&mut trial, wave.point(), wave.cut_radius())?
                        && validate(&trial).is_ok()
                        && base.has_new_opening(&self.staged_hotel(&trial))
                    {
                        wave.fractured = true;
                        c.w = trial;
                    }
                }
                _ => {}
            }
        }
        for edit in &mut c.edits {
            if let Edit::Blast { wave } = edit {
                wave.fractured |= widened
                    .iter()
                    .any(|p| p.distance_squared(wave.point()) < 0.0004);
            }
        }
        validate(&c.w)?;
        ensure!(
            !requested || (changed && base.has_new_opening(&self.staged_hotel(&c.w))),
            "No intact wall in reach. Aim at a partition or a wall you built."
        );
        Ok(())
    }
}

impl Hotel {
    fn has_new_opening(&self, hotel: &Hotel) -> bool {
        self.solids.len() != hotel.solids.len()
            || self
                .solids
                .iter()
                .zip(&hotel.solids)
                .any(|(a, b)| a.center != b.center || a.size != b.size)
    }
}

impl Hotel {
    /// Draw only the damaged path. Keep the original instanced panels and
    /// garage cutout generator untouched until their first impact.
    pub(super) fn fracture(
        &mut self,
        base: Vec3,
        size: Vec3,
        paint: Paint,
        mount: Mount<'_>,
    ) -> Option<Section> {
        let frame = at(base, if mount.side() { -FRAC_PI_2 } else { 0. });
        let (owner, holes) = match mount {
            Mount::Prop(p) => (Owner::Prop(self.prop_solids.len()), p.breaches.clone()),
            _ => (
                Owner::Panel(base.xz()),
                self.walls
                    .fixed
                    .iter()
                    .filter(|b| b.panel == base.xz())
                    .map(|b| b.cut.clone())
                    .collect(),
            ),
        };
        self.walls.panels.push(Wall {
            owner,
            frame: self.collision_root * frame,
            size,
        });
        if holes.is_empty() {
            return None;
        }
        let free = matches!(mount, Mount::Screen | Mount::Prop(_));
        let legacy = if let Mount::Garage(cuts) = mount {
            cuts
        } else {
            &[]
        };
        let mut section = Section::new(size, &holes, legacy, free);
        for &[x, y, z, w, h, d] in &section.face.boxes {
            self.collider(frame, vec3(x, y, z), vec3(w, h, d));
        }
        self.room
            .painted(std::mem::take(&mut section.face), frame, paint);
        self.room.painted(
            std::mem::take(&mut section.core),
            frame,
            crate::plume::masonry(paint, size.z * 0.5),
        );
        self.room
            .authored(std::rc::Rc::new(std::mem::take(&mut section.rim)), frame);
        Some(section)
    }
}

#[cfg(test)]
#[path = "breach/tests.rs"]
mod tests;
