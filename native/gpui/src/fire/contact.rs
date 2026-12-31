//! Fire bound to scene surfaces. A contact is sampled once in local space.
//! A rebuilt room must still have a face at that point on the same object.
use super::Fire;
#[path = "setting.rs"]
mod setting;
#[path = "singe.rs"]
mod singe;
use crate::{
    contact::{Hit, Sight, Surface},
    data::xz,
    dynamics::BodyAnchor,
    game::Game,
    geometry::{Batch, Shape},
    hotel::{SurfaceHit, SurfaceOwner},
    stage::Camera,
    transit::sight::FleetAnchor,
    wardrobe::CAST,
};
use dream_scenery::vista::ExteriorAnchor;
use glam::{Mat3, Vec3, Vec3Swizzles};
use std::sync::Arc;

const LIMIT: usize = 40;
const EXCHANGE: f32 = 0.1;

#[derive(Clone, Debug)]
enum Support {
    Building,
    Fixture(String),
    Prop(Arc<()>),
}

impl Support {
    fn capture(g: &Game, owner: SurfaceOwner) -> Option<(Self, bool)> {
        Some(match owner {
            SurfaceOwner::Room => (Self::Building, false),
            SurfaceOwner::Prop(i) => {
                let p = g.mood.props.get(i)?;
                (Self::Prop(p.instance.clone()), combustible(&p.asset))
            }
            SurfaceOwner::Fixture(i) => {
                let f = g.hotel.fixtures.all.get(i)?;
                (Self::Fixture(f.id.clone()), combustible(f.kind))
            }
        })
    }

    fn owner(&self, g: &Game) -> Option<SurfaceOwner> {
        Some(match self {
            Self::Building => SurfaceOwner::Room,
            Self::Fixture(id) => SurfaceOwner::Fixture(
                g.hotel
                    .fixtures
                    .all
                    .iter()
                    .position(|f| f.id == *id && !f.hidden())?,
            ),
            Self::Prop(id) => SurfaceOwner::Prop(
                g.mood
                    .props
                    .iter()
                    .position(|p| Arc::ptr_eq(&p.instance, id))?,
            ),
        })
    }
}

#[derive(Clone, Debug)]
enum Attachment {
    Room {
        support: Support,
        pose: SurfaceHit,
        revision: u64,
    },
    Setting(setting::Setting),
    Loose(BodyAnchor, Option<Arc<()>>),
    Vehicle(FleetAnchor),
    Exterior(ExteriorAnchor),
}

impl Attachment {
    fn room(g: &Game, pose: SurfaceHit) -> Option<(Self, bool)> {
        if matches!(pose.draw.0, Shape::Setting(..) | Shape::Recipe("table", ..))
            && let Some((piece, feeds)) = setting::Setting::capture(g, pose)
        {
            return Some((Self::Setting(piece), feeds));
        }
        let (support, feeds) = Support::capture(g, pose.owner)?;
        Some((
            Self::Room {
                support,
                pose,
                revision: g.hotel.revision,
            },
            feeds,
        ))
    }

    fn locate(&mut self, g: &Game) -> Option<(Vec3, Vec3)> {
        match self {
            Self::Loose(b, id) => g.world.surface_on(b, id.as_ref()),
            Self::Vehicle(f) => g.fleet.surface_at(f),
            Self::Exterior(e) => g.exterior_at(e),
            Self::Setting(piece) => piece.locate(g),
            Self::Room {
                support,
                pose,
                revision,
            } => {
                // Equal recipes can replace a prop without a geometry rebuild.
                let owner = support.owner(g)?;
                if *revision != g.hotel.revision || owner != pose.owner {
                    let frame = g.hotel.surface_frame(owner)?;
                    let at = frame.transform_point3(pose.local);
                    let n = (Mat3::from_mat4(frame).inverse().transpose() * pose.local_normal)
                        .try_normalize()?;
                    // A breach can delete only the struck triangle. Reject the
                    // empty hole even when the receiver itself survived.
                    let eye = at + n * 0.012;
                    let h = if matches!(pose.draw.0, Shape::Craft(_, true)) {
                        g.hotel
                            .glass_where(eye, -n, 0.026, |slot| SurfaceOwner::Prop(slot) == owner)
                    } else {
                        g.hotel
                            .surface_where(eye, -n, 0.026, |candidate, _| candidate == owner)
                    }?;
                    if h.point.distance_squared(at) > 0.000081 {
                        return None;
                    }
                    *pose = h;
                    *revision = g.hotel.revision;
                }
                Some((pose.point, pose.normal))
            }
        }
    }
}

// Wood, paper and fabric can transfer fire over the receiver. A bare
// noncombustible face can still hold a finite flame requested by the player.
fn combustible(material: &str) -> bool {
    matches!(
        material,
        "seat"
            | "chair"
            | "couch"
            | "door"
            | "bar"
            | "table"
            | "bench"
            | "piano"
            | "tree"
            | "gift"
            | "curtain"
            | "screen"
            | "flowers"
            | "wood"
            | "paper"
            | "hedge"
            | "book"
            | "case"
            | "runner"
    )
}

// Freeze the receiver before any callback can change the scene. Heat,
// fuel and spread start only when the rule actually requests ignition.
#[derive(Clone)]
pub(crate) struct Ignition {
    support: Attachment,
    at: Vec3,
    normal: Vec3,
    feeds: bool,
}

impl Ignition {
    pub(crate) fn capture(g: &Game, hit: &Sight) -> Option<Self> {
        let (support, feeds) = match &hit.contact {
            Hit::Body(b) => {
                let prop = g.world.body_prop(b);
                (
                    Attachment::Loose(*b, prop.map(|p| p.instance.clone())),
                    prop.is_some_and(|p| combustible(&p.asset)),
                )
            }
            Hit::Surface(Surface::Vehicle(f)) => (Attachment::Vehicle(*f), false),
            Hit::Surface(Surface::Outside(a)) => {
                let natural = a.parcel().is_some_and(|(kind, _)| combustible(kind));
                (Attachment::Exterior(a.clone()), natural)
            }
            Hit::Surface(Surface::Room(pose)) => Attachment::room(g, *pose)?,
            Hit::Guest(_) | Hit::Air | Hit::Surface(Surface::Barrier) => return None,
        };
        Some(Self {
            support,
            at: hit.at,
            normal: hit.normal,
            feeds,
        })
    }

    fn current(mut self, g: &Game) -> Option<Self> {
        (self.at, self.normal) = self.support.locate(g)?;
        Some(self)
    }
}

pub(super) struct Mark {
    support: Attachment,
    pub(super) at: Vec3,
    normal: Vec3,
    age: f32,
    duration: f32,
    wet: f32,
    stain: f32,
    radius: f32,
    seed: u32,
    feeds: bool,
    // Bounded local spread. Daughter fires carry only the remaining fuel.
    hops: u8,
}

impl Mark {
    fn new(g: &Game, hit: Ignition, hops: u8) -> Self {
        let Ignition { support, feeds, .. } = hit;
        let seed = g.step_no
            ^ hit.at.x.to_bits().rotate_right(17)
            ^ hit.at.z.to_bits().rotate_right(9)
            ^ hit.at.y.to_bits().rotate_left(5);
        let size = crate::geometry::hash(seed as usize);
        Self {
            support,
            at: hit.at,
            normal: hit.normal,
            age: 0.,
            seed,
            feeds,
            hops,
            duration: if feeds {
                9.5 + size * 3.
            } else {
                5.9 + size * 1.9
            },
            wet: 0.,
            stain: 0.,
            radius: if feeds {
                0.23 + 0.08 * size
            } else {
                0.19 + 0.09 * size
            },
        }
    }
    pub(super) fn lit(&self) -> bool {
        self.age < self.duration && self.wet <= 0.
    }
    pub(super) fn douse(&mut self) {
        self.wet = 12.;
        self.age = self.age.max(self.duration);
    }
    fn step(&mut self, g: &Game, dt: f32) -> bool {
        let Some((at, n)) = self.support.locate(g) else {
            return false;
        };
        self.at = at;
        self.normal = n;
        if self.lit() {
            self.stain = (self.stain + dt * 0.57).min(1.);
        }
        self.age += dt;
        self.wet = (self.wet - dt).max(0.);
        self.lit() || self.stain > 0. || self.wet > 0.
    }
}

pub(super) struct Touch {
    elapsed: f32,
    heat: [f32; CAST],
    resist: [f32; CAST],
}
impl Default for Touch {
    fn default() -> Self {
        Self {
            elapsed: 0.,
            heat: [0.; CAST],
            resist: [0.; CAST],
        }
    }
}

impl Fire {
    fn add(&mut self, m: Mark) -> bool {
        if let Some(near) = self
            .marks
            .iter_mut()
            .find(|p| p.at.distance_squared(m.at) < 0.0169 && p.normal.dot(m.normal) > 0.45)
        {
            if near.wet > 0. || near.lit() || m.hops > 0 {
                return false;
            }
            *near = m;
        } else {
            if self.marks.len() >= LIMIT {
                let Some(i) = self.marks.iter().position(|p| !p.lit() && p.wet <= 0.) else {
                    return false;
                };
                self.marks.remove(i);
            }
            self.marks.push(m);
        }
        true
    }
    pub(crate) fn draw_marks(&self, b: &mut Batch, camera: Camera) {
        for m in &self.marks {
            let heat = if m.lit() {
                ((m.duration - m.age) * 1.05).clamp(0., 1.) * (0.32 + 2.1 * m.age).min(1.)
            } else {
                0.
            };
            singe::draw(b, camera, m, heat);
        }
        self.draw_smoke(b, camera);
    }
    pub(crate) fn cool_guest(&mut self, i: usize) {
        self.touch.heat[i] = 0.;
        self.touch.resist[i] = 3.;
    }
}

impl Game {
    // Use the normal from the actual tool or projectile first. Legacy scripts
    // give only coordinates, so find the nearest surface along the three axes.
    fn receiver(&self, p: Vec3, normal: Option<[f32; 3]>) -> Option<Sight> {
        let cast = |n: Vec3, r: f32| {
            self.raycast(p + r * n, -n, 2. * r, false)
                .filter(|h| !matches!(h.contact, Hit::Air | Hit::Surface(Surface::Barrier)))
        };
        if let Some(n) = normal.and_then(|q| Vec3::from_array(q).try_normalize()) {
            return cast(n, 0.018);
        }
        [Vec3::Y, Vec3::X, -Vec3::X, Vec3::Z, -Vec3::Z, -Vec3::Y]
            .into_iter()
            .filter_map(|d| cast(d, 0.185))
            .min_by(|a, b| {
                a.at.distance_squared(p)
                    .total_cmp(&b.at.distance_squared(p))
            })
    }
    pub(crate) fn light_surface(&mut self, p: Vec3, normal: Option<[f32; 3]>) -> bool {
        if normal.is_none()
            && let Some(lit) = self.world.fire.ignite_cloth(p)
        {
            return lit;
        }
        // A callback names the face it actually struck. It may have moved
        // or vanished by the time this edit runs. Never retarget a stale hit.
        let target = match self.world.fire.ignition.as_ref() {
            Some(hit) if hit.at == p && normal == Some(hit.normal.to_array()) => {
                hit.clone().current(self)
            }
            _ => self
                .receiver(p, normal)
                .and_then(|hit| Ignition::capture(self, &hit)),
        };
        let Some(target) = target else {
            return false;
        };
        if let Attachment::Room { support, .. } = &target.support
            && target.normal.y > 0.86
        {
            let prop = match support {
                Support::Prop(id) => Some(id),
                _ => None,
            };
            if let Some(lit) = self
                .world
                .fire
                .ignite_cloth_where(target.at, |f| f.belongs_to(prop))
            {
                return lit;
            }
        }
        let m = Mark::new(self, target, 0);
        if self.world.fire.add(m) {
            self.world.fire.refresh();
            return true;
        }
        false
    }
    pub(crate) fn spray_surface(&mut self, p: Vec3, n: Vec3, radius: f32) -> bool {
        let origin = p + n * 0.036;
        let h = &self.hotel;
        let fleet = &self.fleet;
        let nav = &self.nav;
        self.world.fire.dampen(p.xz(), radius, |to| {
            let delta = to - origin;
            let d = delta.length();
            d <= 0.052
                || (d < radius
                    && nav.direct(origin, to)
                    && h.surface_hit(origin, delta / d, d - 0.021).is_none()
                    && fleet.surface_hit(origin, delta / d, d - 0.021).is_none())
        })
    }
    pub(crate) fn track_fire(&mut self, dt: f32) {
        if !self.world.fire.marks.is_empty() {
            let mut marks = std::mem::take(&mut self.world.fire.marks);
            let mut dirty = false;
            marks.retain_mut(|m| {
                let was = m.lit();
                let old = m.at;
                let keep = m.step(self, dt);
                dirty |= !keep || was != m.lit() || (was && m.at != old);
                keep
            });
            self.world.fire.marks = marks;
            if dirty {
                self.world.fire.refresh();
            }
        }
        self.world.fire.touch.elapsed += dt;
        if self.world.fire.touch.elapsed < EXCHANGE - 1e-5 {
            return;
        }
        self.world.fire.touch.elapsed -= EXCHANGE;
        self.exchange_heat();
    }
}

impl Game {
    // Clothing heats over time. First gather all the sources, then apply
    // effects, so the order of the cast can't create an instant chain.
    fn exchange_heat(&mut self) {
        let mut touch = std::mem::take(&mut self.world.fire.touch);
        let mut caught = Vec::new();
        let sources: Vec<_> = self
            .people
            .iter()
            .enumerate()
            .filter(|(i, p)| self.set.present[*i] && p.burning() && !p.frozen())
            .map(|(_, p)| p.cloth())
            .collect();
        let hot_bounds = self.world.fire.hot.first().map(|&first| {
            let (lo, hi) = self
                .world
                .fire
                .hot
                .iter()
                .fold((first, first), |(lo, hi), &q| (lo.min(q), hi.max(q)));
            let pad = Vec3::splat(0.33 + 1e-4);
            (lo - pad, hi + pad)
        });
        let clear = |a: Vec3, b: Vec3| {
            let d = b - a;
            let len = d.length();
            len <= 0.065
                || self
                    .raycast(a + d * (0.028 / len), d / len, len - 0.056, false)
                    .is_none()
        };
        for (i, p) in self.people.iter().enumerate() {
            if p.frozen() {
                continue;
            }
            touch.resist[i] = (touch.resist[i] - EXCHANGE).max(0.);
            if p.burning() || !self.set.present[i] || touch.resist[i] > 0. {
                touch.heat[i] = 0.;
                continue;
            }
            let cloth = p.cloth();
            let feet = if p.collapse > 0.6 {
                cloth
            } else {
                xz(p.pos, p.floor + 0.15)
            };
            let near = |q: Vec3| {
                let close = if q.distance_squared(cloth) < q.distance_squared(feet) {
                    cloth
                } else {
                    feet
                };
                q.distance_squared(close) < 0.33 * 0.33 && clear(q, close)
            };
            let in_hot_box = hot_bounds.is_some_and(|(lo, hi)| {
                (cloth.cmpge(lo).all() && cloth.cmple(hi).all())
                    || (feet.cmpge(lo).all() && feet.cmple(hi).all())
            });
            let hot = (in_hot_box && self.world.fire.hot.iter().copied().any(near))
                || sources
                    .iter()
                    .copied()
                    .any(|a| a.distance_squared(cloth) < 0.49 * 0.49 && clear(a, cloth));
            touch.heat[i] = (touch.heat[i] + if hot { EXCHANGE } else { -EXCHANGE * 0.6 }).max(0.);
            if touch.heat[i] >= 0.68 {
                caught.push(i);
                touch.heat[i] = 0.;
            }
        }
        self.world.fire.touch = touch;
        for i in caught {
            let mut facts = crate::perception::Changes::default();
            if self
                .affect(i, crate::life::Effect::Ignite, &mut facts)
                .is_ok()
            {
                let line = self.observe(facts, true, true).0;
                self.record("Fire", &line);
            }
        }
        let mut spread = Vec::new();
        for m in &self.world.fire.marks {
            if !m.lit() {
                continue;
            }
            // A discrete attempt at each side around the burning site. A
            // separated or removed face cannot carry fire over an opening.
            if m.feeds && m.hops < 3 && m.age > 0.55 {
                let phase = (m.age - 0.55) / 0.78;
                if phase < 3. && phase.fract() * 0.78 < EXCHANGE {
                    let side = m.normal.any_orthonormal_vector();
                    let dir = glam::Quat::from_axis_angle(
                        m.normal,
                        phase.floor() * 2.1
                            + crate::geometry::hash(m.seed as usize) * std::f32::consts::TAU,
                    ) * side;
                    let anchor = m.at + m.normal * 0.09;
                    let to = anchor + dir * m.radius * 0.95;
                    if self.raycast(anchor, dir, m.radius * 0.96, false).is_none()
                        && let Some(hit) = self.raycast(to, -m.normal, 0.16, false)
                        && let Some(next) = Ignition::capture(self, &hit)
                        && next.feeds
                        && next.at.distance_squared(m.at) < 0.34 * 0.34
                    {
                        spread.push(Mark::new(self, next, m.hops + 1));
                    }
                }
            }
        }
        let fire = &mut self.world.fire;
        let mut changed = false;
        for mark in spread {
            changed |= fire.add(mark);
        }
        if changed {
            fire.refresh();
        }
        // A hot object resting against fabric can feed the existing textile
        // solver. Detached sparks high above it cannot ignite the table below.
        for m in &fire.marks {
            if m.lit() {
                for s in &mut fire.fabric {
                    if (s.center.y - m.at.y).abs() < 0.082
                        && let Some(i) = s.index(m.at.xz())
                    {
                        s.heat(i, EXCHANGE * 2.);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "anchors_test.rs"]
mod tests;
