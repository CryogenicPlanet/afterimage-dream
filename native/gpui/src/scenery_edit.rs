//! Layer-local overrides on generated scenery. A level builder registers an
//! assembly around its normal drawing code. Use the same root transform for
//! meshes, colliders, lamps, fire surfaces, and inspection points.
use crate::{
    geometry::{Instance, Shape, rgb},
    hotel::{Hotel, SurfaceOwner},
};
use glam::{Mat4, Quat, Vec3, Vec3Swizzles, Vec4, vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type Edits = BTreeMap<String, Alteration>;

#[derive(Debug, PartialEq, Eq, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Texture {
    Plain,
    Stone,
    Plaster,
    Wood,
    Velvet,
}

#[derive(Debug, PartialEq, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Alteration {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) fall: Option<crate::hotel::chairs::Fall>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) spill: Option<Box<crate::hotel::service::Spill>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub z: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lift: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub yaw: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub glow: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roughness: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metal: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub texture: Option<Texture>,
}
impl Alteration {
    pub fn empty(&self) -> bool {
        self == &Self::default()
    }
    fn anchored(&self) -> bool {
        self.x.is_none()
            && self.z.is_none()
            && self.yaw.is_none()
            && self.scale.is_none()
            && self.lift.is_none()
    }
    fn layer(self, over: Self) -> Self {
        Self {
            fall: over.fall.or(self.fall),
            spill: over.spill.or(self.spill),
            hidden: over.hidden.or(self.hidden),
            x: over.x.or(self.x),
            z: over.z.or(self.z),
            scale: over.scale.or(self.scale),
            yaw: over.yaw.or(self.yaw),
            lift: over.lift.or(self.lift),
            color: over.color.or(self.color),
            glow: over.glow.or(self.glow),
            roughness: over.roughness.or(self.roughness),
            metal: over.metal.or(self.metal),
            texture: over.texture.or(self.texture),
        }
    }
    pub fn validate(&self) -> Result<(), &'static str> {
        for (v, lo, hi) in [
            (self.x, -24., 24.),
            (self.z, -17., 17.),
            (self.scale, 0.1, 8.),
            (self.lift, 0., 12.),
            (self.yaw, -720., 720.),
            (self.roughness, 0., 1.),
            (self.metal, 0., 1.),
            (self.glow, 0., 8.),
        ] {
            if v.is_some_and(|v| !(lo..=hi).contains(&v)) {
                return Err(
                    "Use positions on the floor, scale 0.1–8, lift 0–12, yaw ±720, roughness/metal 0–1 and glow 0–8.",
                );
            }
        }
        if self.color.is_some_and(|v| v > 0xffffff) {
            return Err("Use an RGB colour.");
        }
        Ok(())
    }
    pub fn validate_prop(&self, asset: &str) -> Result<(), &'static str> {
        if self.empty() {
            return Ok(());
        }
        self.validate()?;
        if self.fall.is_some() && asset != "chair" {
            return Err("Only a chair can have a seat pose.");
        }
        if self.texture.is_some() {
            return Err(
                "Use texture on floor, wall or facade. Props accept color and material settings.",
            );
        }
        if self.x.is_some() || self.z.is_some() || self.hidden.is_some() {
            return Err("Move a prop with moveProp and remove with removeProp.");
        }
        if matches!(asset, "case" | "gift" | "candelabra" | "dragon") {
            return Err(
                "Move this active body with moveProp or use craft for a transformed replica.",
            );
        }
        if matches!(asset, "piano" | "fountain") && !self.anchored() {
            return Err(
                "Use moveProp to reposition this working object. Its operating dimensions are fixed.",
            );
        }
        Ok(())
    }
    // Compare effective appearance, not optional defaults or overrides
    // masked by a group. Hidden fixtures have no visible finish.
    fn surface(&self) -> Self {
        Self {
            color: self.color,
            glow: self.glow,
            roughness: self.roughness,
            metal: self.metal,
            texture: self.texture,
            ..Default::default()
        }
    }
    pub(crate) fn same_prop_style(&self, other: &Self) -> bool {
        self.fall == other.fall
            && self.spill == other.spill
            && self.surface() == other.surface()
            && self
                .matrix(Vec3::ZERO)
                .abs_diff_eq(other.matrix(Vec3::ZERO), 1e-5)
    }
    pub(crate) fn matrix(&self, base: Vec3) -> Mat4 {
        let target = vec3(
            self.x.unwrap_or(base.x),
            base.y + self.lift.unwrap_or(0.),
            self.z.unwrap_or(base.z),
        );
        Mat4::from_scale_rotation_translation(
            Vec3::splat(self.scale.unwrap_or(1.)),
            Quat::from_rotation_y(self.yaw.unwrap_or(0.).to_radians()),
            target,
        ) * Mat4::from_translation(-base)
    }
    fn apply(&self, i: &mut Instance, matrix: Mat4) {
        let shadow = i.params[0] >= 0. && i.params[3] == 6.;
        if shadow && self.lift.unwrap_or(0.) > 0. {
            let mut ground = matrix;
            ground.w_axis.y -= self.lift.unwrap();
            i.transform = ground * i.transform;
        } else {
            i.transform = matrix * i.transform;
        }
        if shadow {
            return;
        }
        self.apply_surface(i);
    }

    pub(crate) fn apply_surface(&self, i: &mut Instance) {
        let color = self.color.map(rgb);
        if i.params[0] < 0. {
            if color.is_none()
                && self.glow.is_none()
                && self.metal.is_none()
                && self.roughness.is_none()
            {
                return;
            }
            // Recipe parts keep their own shader and normals. The sentinel
            // lets the vertex shader recolour their base while retaining detail.
            if let Some(tint) = color {
                i.tint = tint;
            }
            i.params = [
                if color.is_some() { -2. } else { -3. },
                self.roughness.unwrap_or(-1.),
                self.metal.unwrap_or(-1.),
                self.glow.unwrap_or(-1.),
            ];
        } else if matches!(i.params[3] as u32, 0..=5 | 13..=19) {
            if let Some(tint) = color {
                let light = i.tint[0] * 0.2126 + i.tint[1] * 0.7152 + i.tint[2] * 0.0722;
                for (d, t) in i.tint.iter_mut().zip(tint).take(3) {
                    *d = t * (0.78 + light * 0.38);
                }
            }
            i.params[0] = self.roughness.unwrap_or(i.params[0]);
            i.params[1] = self.metal.unwrap_or(i.params[1]);
            i.params[2] = self.glow.unwrap_or(i.params[2]);
            if let Some(tex) = self.texture {
                i.params[3] = match tex {
                    Texture::Plain => 0.,
                    Texture::Stone => 1.,
                    Texture::Plaster => 2.,
                    Texture::Wood => 5.,
                    Texture::Velvet => 3.,
                };
            }
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Movable,
    Removable,
    Finish,
}
#[derive(Clone)]
pub struct Fixture {
    pub id: String,
    pub kind: &'static str,
    pub access: Access,
    pub pos: Vec3,
    pub patch: Alteration,
    pub transform: Mat4,
    pub solids: std::ops::Range<usize>,
}
impl Fixture {
    pub(crate) fn changed_frame(&self, edits: &Edits) -> Option<Mat4> {
        let over = edits
            .get(self.kind)
            .cloned()
            .unwrap_or_default()
            .layer(edits.get(&self.id).cloned().unwrap_or_default());
        if over.hidden.unwrap_or_default() || over.fall.is_some() {
            return None;
        }
        let base = self.transform.inverse().transform_point3(self.pos);
        Some(over.matrix(base) * Mat4::from_translation(base))
    }
    pub fn hidden(&self) -> bool {
        self.patch.hidden.unwrap_or(false)
    }
}
#[derive(Default, Clone)]
pub struct Registry {
    edits: Edits,
    pub all: Vec<Fixture>,
    problem: Option<String>,
}
impl Registry {
    pub fn new(edits: &Edits) -> Self {
        Self {
            edits: edits.clone(),
            ..Default::default()
        }
    }
    pub fn get(&self, id: &str) -> Option<&Fixture> {
        self.all.iter().find(|s| s.id == id)
    }
    pub(crate) fn set_spill(&mut self, i: usize, spill: crate::hotel::service::Spill) {
        let id = self.all[i].id.clone();
        self.all[i].patch.spill = Some(Box::new(spill.clone()));
        self.edits.entry(id).or_default().spill = Some(Box::new(spill));
    }
    pub(crate) fn set_fall(&mut self, i: usize, fall: crate::hotel::chairs::Fall) {
        let id = self.all[i].id.clone();
        self.all[i].patch.fall = Some(fall);
        self.edits.entry(id).or_default().fall = Some(fall);
    }
    pub fn validate(&self) -> anyhow::Result<()> {
        if let Some(issue) = &self.problem {
            anyhow::bail!("{issue}");
        }
        for id in self.edits.keys() {
            anyhow::ensure!(
                self.all.iter().any(|s| s.kind == id || s.id == *id),
                "Unknown fixture '{id}'. Use a group or id from fixtures in this layer."
            );
        }
        Ok(())
    }
}

struct Start {
    opaque: BTreeMap<Shape, usize>,
    alpha: BTreeMap<Shape, usize>,
    lamps: usize,
    bulbs: usize,
    fabrics: usize,
    traces: usize,
}
impl Start {
    fn mark(h: &Hotel, edited: bool) -> Self {
        let count =
            |m: &BTreeMap<Shape, Vec<Instance>>| m.iter().map(|(k, v)| (*k, v.len())).collect();
        Self {
            opaque: count(&h.room.opaque),
            alpha: if edited {
                count(&h.room.alpha)
            } else {
                BTreeMap::new()
            },
            lamps: h.lamps.len(),
            bulbs: h.bulbs.len(),
            fabrics: h.fabrics.len(),
            traces: h.traces.len(),
        }
    }
    fn finish(self, h: &mut Hotel, patch: &Alteration, m: Mat4) {
        for (map, offsets) in [
            (&mut h.room.opaque, self.opaque),
            (&mut h.room.alpha, self.alpha),
        ] {
            for (key, batch) in map.iter_mut() {
                for i in &mut batch[*offsets.get(key).unwrap_or(&0)..] {
                    patch.apply(i, m);
                }
            }
        }
        let size = |s: Vec3| {
            m.x_axis.truncate().abs() * s.x
                + m.y_axis.truncate().abs() * s.y
                + m.z_axis.truncate().abs() * s.z
        };
        let scale = patch.scale.unwrap_or(1.);
        let tint = patch
            .color
            .map_or(Vec3::ONE, |v| Vec4::from_array(rgb(v)).truncate());
        for l in &mut h.lamps[self.lamps..] {
            l.at = m.transform_point3(l.at);
            l.axis = m.transform_vector3(l.axis).normalize_or_zero();
            l.radius *= scale;
            l.core *= scale;
            l.intensity *= tint * scale * scale;
        }
        for l in &mut h.bulbs[self.bulbs..] {
            l.pos = m
                .transform_point3(Vec4::from_array(l.pos).truncate())
                .extend(1.)
                .to_array();
            l.rgba = (Vec4::from_array(l.rgba) * tint.extend(scale)).to_array();
        }
        for t in &mut h.traces[self.traces..] {
            t.point = m.transform_point3(t.point);
        }
        for (p, w, d) in &mut h.fabrics[self.fabrics..] {
            *p = m.transform_point3(*p);
            let v = size(vec3(*w, 0., *d));
            *w = v.x;
            *d = v.z;
        }
    }
}
impl Hotel {
    pub(super) fn fixture(
        &mut self,
        kind: &'static str,
        base: Vec3,
        access: Access,
        draw: impl FnOnce(&mut Hotel),
    ) {
        let count = self.fixtures.all.iter().filter(|s| s.kind == kind).count() + 1;
        let id = format!("{kind}.{count}");
        let all = self.fixtures.edits.get(kind).cloned().unwrap_or_default();
        let positioned_group = all.x.is_some() || all.z.is_some();
        let patch = all.layer(self.fixtures.edits.get(&id).cloned().unwrap_or_default());
        let m = patch.matrix(base);
        let pos = m.transform_point3(base);
        if !patch.empty() {
            let [x, z, xx, zz] = self.bounds.unwrap_or([-24., -17., 24., 17.]);
            let issue = if patch.texture.is_some()
                && !matches!(kind, "wall" | "facade" | "floor" | "ceiling")
            {
                Some(format!(
                    "Use color instead of texture on {id}. Textures apply to floors, walls, facades and ceilings."
                ))
            } else if access != Access::Movable && !patch.anchored() {
                Some(format!(
                    "{id} is anchored. Change its finish{}.",
                    if access == Access::Removable {
                        " or hide it"
                    } else {
                        ""
                    }
                ))
            } else if access == Access::Finish && patch.hidden == Some(true) {
                Some(format!(
                    "The working {id} must remain in place. Change its finish instead."
                ))
            } else if positioned_group {
                Some(format!(
                    "Give a specific id such as {id} to position one item."
                ))
            } else if (patch.x.is_some() || patch.z.is_some())
                && !(x < pos.x && pos.x < xx && z < pos.z && pos.z < zz)
            {
                Some(format!("Place {id} within this room."))
            } else {
                None
            };
            if let Some(issue) = issue {
                self.fixtures.problem = Some(issue);
            }
        }
        let first = self.solids.len();
        if patch.hidden != Some(true) {
            self.transformed(
                base,
                &patch,
                SurfaceOwner::Fixture(self.fixtures.all.len()),
                draw,
            );
        }
        self.fixtures.all.push(Fixture {
            id,
            kind,
            access,
            pos,
            patch,
            transform: m,
            solids: first..self.solids.len(),
        });
    }
    pub(super) fn transformed(
        &mut self,
        base: Vec3,
        patch: &Alteration,
        owner: SurfaceOwner,
        draw: impl FnOnce(&mut Hotel),
    ) {
        let start = Start::mark(self, !patch.empty());
        let parent = self.collision_root;
        let m = patch.matrix(base);
        self.collision_root = parent * m;
        draw(self);
        self.collision_root = parent;
        self.set_table(owner, patch, m, &start.opaque, start.lamps);
        self.record_surfaces(owner, m * Mat4::from_translation(base), &start.opaque);
        if !patch.empty() {
            start.finish(self, patch, m);
        }
    }
}

impl Registry {
    pub fn brief(&self) -> serde_json::Value {
        let mut info = BTreeMap::<_, Vec<[f32; 2]>>::new();
        for item in &self.all {
            let mode = match item.access {
                Access::Movable => "movable",
                Access::Removable => "removable",
                Access::Finish => "finish only",
            };
            info.entry(format!("{} ({mode})", item.kind))
                .or_default()
                .push(((item.pos.xz() * 10.).round() * 0.1).to_array());
        }
        serde_json::json!(info)
    }
    pub fn report_changes(
        &self,
        next: &Self,
        facts: &mut crate::perception::Changes,
    ) -> anyhow::Result<()> {
        let mut affected = BTreeMap::<_, Vec<_>>::new();
        for current in &next.all {
            let Some(old) = self.get(&current.id) else {
                continue;
            };
            if old.hidden() == current.hidden()
                && (old.hidden()
                    || old.patch.surface() == current.patch.surface()
                        && old.patch.fall == current.patch.fall
                        && old.patch.spill == current.patch.spill
                        && old.transform.abs_diff_eq(current.transform, 1e-5))
            {
                continue;
            }
            let change = if current.hidden() && !old.hidden() {
                ("disappears", "disappear")
            } else if !current.hidden() && old.hidden() {
                ("returns", "return")
            } else if current.patch.empty() {
                ("is restored", "are restored")
            } else if old.pos != current.pos {
                ("moves", "move")
            } else {
                ("changes", "change")
            };
            affected
                .entry((current.kind, change))
                .or_default()
                .push((old.pos.xz(), current.pos.xz()));
        }
        anyhow::ensure!(
            !affected.is_empty(),
            "No fixture changed. Check group and individual overrides."
        );
        for ((kind, verbs), items) in affected {
            let line = if items.len() == 1 {
                format!("The {kind} {}.", verbs.0)
            } else {
                format!("{} {kind}s {}.", items.len(), verbs.1)
            };
            let mut places = Vec::new();
            for (a, b) in items {
                places.push(b);
                if a != b {
                    places.push(a);
                }
            }
            let count = places.len();
            facts.group(places, line);
            use crate::vigilance::Impact;
            facts.impact(if count >= 8 && verbs.0 != "changes" {
                Impact::Impossible
            } else if verbs.0 == "changes" {
                Impact::Ordinary
            } else {
                Impact::Odd
            });
        }
        Ok(())
    }
}
