//! Layer-local first-person objects. The Architect can also write a new
//! device from mesh primitives and a bounded game rule evaluated on use.
use crate::{
    contact::{Hit, Sight},
    data::xz,
    game::{DT, Game, Mode},
    geometry::{Batch, mesh_id},
    hand::report::{Exhaust, Pulse},
    life::Effect,
    perception::Changes,
    vigilance::Impact,
};
use anyhow::{Context, Result, ensure};
use dream_scenery::{Asset, design::Design};
use glam::{Mat4, Vec3, Vec3Swizzles, vec3};
use serde::{Deserialize, Serialize};
use std::rc::Rc;

mod motion;
mod strike;
mod swing;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    #[serde(alias = "gun", alias = "handgun", alias = "revolver")]
    Pistol,
    #[serde(alias = "light", alias = "flashlight")]
    Lantern,
    #[serde(alias = "fire extinguisher")]
    Extinguisher,
    Hammer,
}

impl Tool {
    fn name(self) -> &'static str {
        match self {
            Self::Pistol => "Pistol",
            Self::Lantern => "Lantern",
            Self::Extinguisher => "Extinguisher",
            Self::Hammer => "Hammer",
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Blueprint {
    pub design: Design,
    on_use: Use,
    pub hold: Option<Hold>,
    beam: Option<Beam>,
    read_from: Option<[f32; 3]>,
    #[serde(default)]
    joints: Vec<motion::Joint>,
    #[serde(skip)]
    pub prepared: Option<Device>,
}

/// Optics belong to the same tip as a projected action. The switch can
/// fire any valid rule, or fire rounds while the sight remains illuminated.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Beam {
    pub color: u32,
    pub angle: f32,
    pub range: f32,
    pub power: f32,
}

impl Beam {
    pub(crate) fn check(&self) -> Result<()> {
        ensure!(
            self.color > 0
                && self.color <= 0xffffff
                && (1.0..=24.).contains(&self.angle)
                && (1.0..=45.).contains(&self.range)
                && (0.05..=4.).contains(&self.power),
            "Use a visible RGB beam color, angle 1–24°, range 1–45 m, power .05–4."
        );
        Ok(())
    }
}

/// In the original model frame (+Y up, -Z forward). Only length is in fitted metres.
#[derive(Debug, Deserialize)]
// An untagged struct variant accepts a map only. A plain struct would
// silently accept positional arrays such as [null, null, null].
#[serde(
    untagged,
    deny_unknown_fields,
    expecting = "a hold object with optional grip [x,y,z], muzzle [x,y,z] and length in metres"
)]
pub enum Hold {
    Braced {
        grip: Option<[f32; 3]>,
        muzzle: Option<[f32; 3]>,
        length: Option<f32>,
        detail: Option<bool>,
    },
}

/// A native action bypasses JavaScript only after the Architect has
/// explicitly selected it. A device's name has no bearing on its behavior.
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Use {
    Script(String),
    Firearm { round: Round },
    Swing { stroke: swing::Stroke },
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Round {
    rate: f32,
    impulse: f32,
    eject: Option<bool>,
}
/// Seat a one-handed emitter on its actual crown, even on a hollow
/// hoop or an offset stem. Prefer a centre point on a flat cap, then the
/// nearest top edge or tip. Never average across holes in the mesh.
fn crown(mesh: &Asset, turn: Mat4, low: Vec3, high: Vec3, hanging: bool) -> Vec3 {
    let goal = ((low + high) * 0.5).with_y(if hanging { low.y } else { high.y });
    let mut best = low;
    let mut cost = f32::INFINITY;
    let tol = 1.0e-5_f32 * (high - low).max_element();
    for part in &mesh.parts {
        let vertex =
            |i: u32| turn.transform_point3(Vec3::from_array(part.vertices[i as usize].position));
        for tri in part.indices.as_chunks::<3>().0 {
            let [a, b, c] = [vertex(tri[0]), vertex(tri[1]), vertex(tri[2])];
            let top = |p: Vec3| (p.y - goal.y).abs() <= tol;
            if top(a) && top(b) && top(c) {
                let left = |p: Vec3, q: Vec3| (q - p).xz().perp_dot((goal - p).xz());
                let d = vec3(left(a, b), left(b, c), left(c, a));
                if (d.min_element() >= 0. || d.max_element() <= 0.) && d.abs().max_element() > 0. {
                    return goal;
                }
            }
            for (p, q) in [(a, b), (b, c), (c, a)] {
                if !top(p) {
                    continue;
                }
                let edge = q - p;
                let v = if top(q) && edge.length_squared() > 0. {
                    p + edge * ((goal - p).dot(edge) / edge.length_squared()).clamp(0., 1.)
                } else {
                    p
                };
                let d = v.distance_squared(goal);
                if d < cost {
                    cost = d;
                    best = v;
                }
            }
        }
    }
    best
}

impl Blueprint {
    pub(crate) fn swings(&self) -> bool {
        matches!(self.on_use, Use::Swing { .. })
    }

    pub(crate) fn script(&self) -> Option<&str> {
        match &self.on_use {
            Use::Script(body) => Some(body),
            Use::Firearm { .. } => None,
            Use::Swing { stroke } => stroke.action.as_deref(),
        }
    }

    pub(crate) fn build(&self) -> Result<Device> {
        if let Some(beam) = self.beam {
            beam.check()?;
        }
        if let Some(action) = self.script() {
            ensure!(
                action.len() <= 2400 && !action.trim().is_empty() && !action.contains('\0'),
                "Give the tool a short rule to run on use."
            );
            // Syntax only. A real trigger pull gets a fresh target and world.
            crate::native::evaluate(format!("((hit)=>{{\n{}\n}});'ok'", action))?;
        }
        match &self.on_use {
            Use::Script(_) => {}
            Use::Swing { stroke } => {
                ensure!(
                    self.hold.is_some() && (0.05..=2.).contains(&stroke.power),
                    "Use swing('sweep', power) with power .05–2 and the handle along -Z."
                );
            }
            Use::Firearm { round } => {
                ensure!(
                    self.hold.is_some(),
                    "Specify grip and muzzle on the tool's -Z axis."
                );
                ensure!(
                    (round.rate == 0. || (1.0..=15.).contains(&round.rate))
                        && (0.15..=2.).contains(&round.impulse),
                    "Use firearm({{rate,impulse}}) with shots per dream second 1–15 (0 for single) and impulse .15–2."
                );
            }
        }
        let mut bytes = serde_json::to_vec(&self.design)?.len();
        if !self.joints.is_empty() {
            bytes += serde_json::to_vec(&self.joints)?.len();
        }
        ensure!(bytes <= 24576, "Handheld design exceeds 24 KiB.");
        // A grip can sit below the design origin. Preserve the same coordinates
        // for its mesh and anchors instead of clipping against a scenery floor.
        let mut mesh = self.fixed_mesh()?;
        let mut low = Vec3::splat(f32::INFINITY);
        let mut high = Vec3::splat(f32::NEG_INFINITY);
        for v in mesh.parts.iter().flat_map(|p| &p.vertices) {
            let p = Vec3::from_array(v.position);
            low = low.min(p);
            high = high.max(p);
        }
        let span = (high - low).max_element();
        ensure!(
            span.is_finite() && span > 0.001,
            "The tool needs a visible surface."
        );
        let (mut joints, swept_span) = self.moving_meshes(&mesh, (low + high) * 0.5, span)?;
        // A length alone can describe a staff. Preserve explicitly anchored,
        // ballistic and contact tools on the two-handed aiming path.
        let upright = match self.hold {
            None => Some(0.279),
            Some(Hold::Braced {
                grip: None,
                muzzle: None,
                length: Some(l),
                ..
            }) if (0.3..=1.45).contains(&l)
                && (high.y - low.y) >= span * 0.98
                && (high - low).xz().max_element() < 0.58 * span =>
            {
                Some(l)
            }
            _ => None,
        };
        let (fit, mount, tip) = if let Some(length) = upright
            && matches!(self.on_use, Use::Script(_))
            && self.beam.is_none()
            && self.read_from.is_none()
            && joints.is_empty()
            && !self.design.suspended
            && let Some((fit, hand)) =
                crate::hand::Handle::fit(&mesh, low, high, length / swept_span)
        {
            let tip = fit.transform_point3(crown(&mesh, Mat4::IDENTITY, low, high, hand.hanging));
            (fit, Mount::Gripped(hand), tip)
        } else if let Some(hold) = &self.hold {
            let (fit, brace) = crate::hand::Brace::fit(hold, &mesh, low, high)?;
            let tip = fit.transform_point3(brace.muzzle);
            (fit, Mount::Braced(brace), tip)
        } else {
            // Seat the lowest part on the brass socket. An asymmetric head
            // should not pull the handle sideways out of the fingers.
            // Map the same reading plane as gearPlane() back to the
            // player's lens. Find the seat AFTER turning the work, so a
            // horizontal face is lifted clear of the fingers as well.
            let mut turn = Mat4::IDENTITY;
            if let Some(normal) = self.read_from {
                let n = Vec3::from(normal)
                    .try_normalize()
                    .context("Give readFrom a nonzero surface normal.")?;
                turn = Mat4::from_rotation_x(-0.08)
                    * Mat4::from_rotation_y(-0.59)
                    * Mat4::from_rotation_x(n.y.atan2(n.xz().length()))
                    * Mat4::from_rotation_y(-n.x.atan2(n.z));
                low = Vec3::splat(f32::INFINITY);
                high = Vec3::splat(f32::NEG_INFINITY);
                for v in mesh.parts.iter().flat_map(|p| &p.vertices) {
                    let p = turn.transform_point3(Vec3::from(v.position));
                    low = low.min(p);
                    high = high.max(p);
                }
            }
            let bottom = low.y;
            let mut a = Vec3::splat(f32::INFINITY);
            let mut b = Vec3::splat(f32::NEG_INFINITY);
            for v in mesh.parts.iter().flat_map(|p| &p.vertices) {
                let p = turn.transform_point3(Vec3::from(v.position));
                if p.y <= bottom + 0.011 * span {
                    a = a.min(p);
                    b = b.max(p);
                }
            }
            let foot = (0.5 * (a + b)).with_y(bottom);
            // Fit the moving head's entire orbit without changing the seat.
            let radius = (b - a).xz().length() * 0.139 / swept_span;
            let lift = if radius < 0.027 { 0.036 } else { 0.084 };
            let fit = Mat4::from_translation(Vec3::Y * lift)
                * Mat4::from_scale(Vec3::splat(
                    if self.read_from.is_some() {
                        0.211
                    } else {
                        0.279
                    } / swept_span,
                ))
                * Mat4::from_translation(-foot);
            // The emitter sits on the upper rim as held, even on a
            // horizontal dial that has been raised to face the reader.
            let tip = fit.transform_point3(crown(&mesh, turn, low, high, false));
            (fit * turn, Mount::Socket, tip)
        };
        let braced = matches!(mount, Mount::Braced(_));
        let detailed = braced
            && matches!(
                &self.hold,
                Some(Hold::Braced {
                    detail: None | Some(true),
                    ..
                })
            );
        // Fit the fixed support after the hands and muzzle. Leave animated
        // clearances and working actions to their own fitters.
        let support = if !self.design.suspended
            && joints.is_empty()
            && matches!(self.on_use, Use::Script(_))
            && (!braced || detailed)
        {
            crate::hand::socket::fit(
                &self.design.parts,
                fit.inverse().transform_point3(Vec3::ZERO),
                span,
                detailed,
            )?
        } else {
            Asset::default()
        };
        ensure!(
            mesh.triangles() + support.triangles() <= 105_000,
            "Leave room in the triangle budget for the handle joint."
        );
        let mut action = None;
        if detailed {
            if let Use::Firearm { round } = self.on_use
                && round.eject.unwrap_or(round.rate > 0.)
            {
                action = crate::hand::Action::fit(&mesh, fit, tip);
            }
            self.finish_details(&mut mesh, &mut joints, support.triangles());
        }
        mesh.parts.extend(support.parts);
        mesh.boxes.extend(support.boxes);
        Ok(Device {
            action,
            tip,
            id: mesh_id(),
            joints,
            name: self.design.name.clone(),
            mesh: Rc::new(mesh),
            fit,
            mount,
            rule: self.on_use.clone(),
            beam: self.beam,
            uses: 0,
        })
    }
}

#[derive(Debug)]
enum Mount {
    Socket,
    Gripped(crate::hand::Handle),
    Braced(crate::hand::Brace),
}

#[derive(Debug)]
pub struct Device {
    pub(crate) id: u64,
    name: String,
    mesh: Rc<Asset>,
    joints: Vec<motion::Moving>,
    fit: Mat4,
    tip: Vec3,
    action: Option<crate::hand::Action>,
    mount: Mount,
    rule: Use,
    pub(crate) beam: Option<Beam>,
    pub(crate) uses: u32,
}

impl Device {
    // Rendering, collision, muzzle effects and point lighting all use this
    // frame. Never infer placement or motion from the name of the object.
    pub(crate) fn grip(&self, held: &Equipment, time: f32, stride: f32, pace: f32) -> Mat4 {
        self.grip_and_slide(held, time, stride, pace).0
    }

    // The item stays rigid. Sliding both hands up a shaft changes how
    // much projects beyond them, not the length of the item.
    fn grip_and_slide(&self, held: &Equipment, time: f32, stride: f32, pace: f32) -> (Mat4, Vec3) {
        let firing = held.report.emission(self.id).is_some();
        let recoil = if firing { 0. } else { held.recoil };
        let base = match &self.mount {
            Mount::Braced(brace) => {
                if let Some(stroke) = self.stroke() {
                    let rest = brace.pose(time, stride, pace, 0.);
                    return held.motion.map_or((rest, Vec3::ZERO), |motion| {
                        let elapsed = motion.sample(time, held.next_use);
                        stroke.grip(rest, self.tip, motion.depth, elapsed)
                    });
                }
                brace.pose(time, stride, pace, recoil)
            }
            Mount::Gripped(handle) => handle.pose(time, stride, pace, recoil),
            Mount::Socket => {
                let phase = time * 1.7;
                let offset = vec3(
                    0.206 + 0.009 * pace * stride.sin(),
                    -0.168 + 0.004 * phase.sin() + 0.007 * pace * (stride * 2.).sin(),
                    -0.449 + 0.028 * (std::f32::consts::PI * recoil).sin(),
                );
                Mat4::from_translation(offset)
                    * Mat4::from_rotation_y(0.21 + 0.06 * phase.sin())
                    * Mat4::from_rotation_z(0.095 + 0.19 * (recoil * std::f32::consts::PI).sin())
            }
        };
        (base * held.report.kick(self.id), Vec3::ZERO)
    }
    pub(crate) fn emitter(&self, pose: Mat4) -> Mat4 {
        pose * Mat4::from_translation(self.tip)
    }
}

#[derive(Default)]
pub struct Equipment {
    pub tool: Option<Tool>,
    pub(crate) device: Option<Device>,
    pub active: bool,
    pub recoil: f32,
    // In simulation seconds. Keep the fractional remainder between shots.
    pub(crate) held: bool,
    next_use: f32,
    motion: Option<swing::Motion>,
    pub(crate) report: crate::hand::report::Reports,
    pub activations: u32,
    pub struck: bool,
    // A replacement never inherits a click. Projectiles supply their own sound.
    pub(crate) action_sound: bool,
    pub stowed: bool,
}

impl Equipment {
    pub fn tick(&mut self) {
        if self.next_use > 0. {
            self.next_use -= DT;
            if self.next_use.abs() < 1e-6 {
                self.next_use = 0.
            }
        }
        self.recoil = (self.next_use / self.period()).clamp(0., 1.);
        self.report.tick();
    }
    fn round(&self) -> Option<Round> {
        match &self.device.as_ref()?.rule {
            Use::Firearm { round } => Some(*round),
            _ => None,
        }
    }
    pub(crate) fn fires_round(&self) -> bool {
        self.tool == Some(Tool::Pistol) || self.round().is_some()
    }
    pub(crate) fn automatic(&self) -> bool {
        self.round().is_some_and(|r| r.rate > 0.)
    }
    fn period(&self) -> f32 {
        if self.swings() {
            return swing::PERIOD;
        }
        self.round()
            .filter(|r| r.rate > 0.)
            .map_or(0.26, |r| 1. / r.rate)
    }
    pub fn name(&self) -> Option<&str> {
        self.device
            .as_ref()
            .map(|d| d.name.as_str())
            .or_else(|| self.tool.map(Tool::name))
    }
    pub fn equip(&mut self, tool: Option<Tool>) -> Option<String> {
        if self.device.is_none() && self.tool == tool && !self.stowed {
            return None;
        }
        *self = Self {
            activations: self.activations,
            report: std::mem::take(&mut self.report),
            tool,
            active: tool == Some(Tool::Lantern),
            ..Default::default()
        };
        Some(tool.map_or_else(
            || "Your hands are empty.".into(),
            |tool| format!("{} in hand. Click to use · X to put away.", tool.name()),
        ))
    }
    pub(crate) fn wield(&mut self, device: Device) -> String {
        let reply = format!("{} in hand. Click to use · X to put away.", device.name);
        *self = Self {
            activations: self.activations,
            report: std::mem::take(&mut self.report),
            active: device.beam.is_some(),
            device: Some(device),
            ..Default::default()
        };
        reply
    }
    pub fn toggle(&mut self) {
        if self.name().is_some() {
            self.held = false;
            self.stowed = !self.stowed;
            if self.swings() {
                // Cancel the action and its pose, but finish the recovery.
                self.motion = None;
            }
        }
    }
    pub fn ready(&self) -> bool {
        self.name().is_some() && !self.stowed
    }
    pub fn hint(&self) -> Option<String> {
        let label = self.name()?;
        if self.stowed {
            return Some(format!("X   Draw {label}"));
        }
        let action = match self.tool {
            Some(Tool::Pistol) => "Fire",
            Some(Tool::Lantern) => {
                if self.active {
                    "Dim"
                } else {
                    "Light"
                }
            }
            Some(Tool::Extinguisher) => "Spray",
            Some(Tool::Hammer) => "Swing",
            None if self.automatic() => "Hold to fire",
            None if self.fires_round() => "Fire",
            None if self.swings() => "Swing",
            None => "Use",
        };
        Some(format!(
            "{label}      Click   {action}      X   Put away      Tab   Architect"
        ))
    }
}

impl Game {
    pub(crate) fn outlet(&self, cam: crate::stage::Camera) -> Option<Mat4> {
        let held = &self.equipment;
        if !held.ready() {
            return None;
        }
        let lens = cam.lens();
        if held.tool == Some(Tool::Pistol) {
            return Some(crate::hand::pistol_outlet(
                lens,
                self.time(),
                self.body.swing(),
                self.body.pace,
                held,
            ));
        }
        let device = held.device.as_ref()?;
        let grip = device.grip(held, self.time(), self.body.swing(), self.body.pace);
        Some(device.emitter(lens * grip))
    }
    /// Measure the intended point using the actual sightline. Stop light
    /// at a wall between our eye and the tool, even with the tip through it.
    pub(crate) fn beam_target(&self) -> Option<(Vec3, bool)> {
        if !self.started || self.r.outcome != 0 || !self.equipment.ready() {
            return None;
        }
        let beam = self.equipment.device.as_ref()?.beam?;
        let tip = self.outlet(self.player_camera())?.w_axis.truncate();
        let (hit, target) = self.held_line(tip, beam.range, true);
        Some((target?, !matches!(hit.contact, Hit::Air)))
    }

    pub fn press_trigger(&mut self) {
        if self.carrying() {
            self.throw_carried();
            return;
        }
        if self.equipment.held
            || !self.equipment.ready()
            || !self.started
            || self.mode != Mode::Play
            || self.r.outcome != 0
        {
            return;
        }
        self.equipment.held = true;
        self.use_equipment();
    }
    pub fn release_trigger(&mut self) {
        self.equipment.held = false;
    }
    pub(crate) fn cycle_equipment(&mut self) {
        let repeat =
            self.equipment.held && self.equipment.automatic() && self.equipment.next_use > 0.;
        self.equipment.tick();
        self.advance_swing();
        if repeat && self.equipment.next_use <= 0. {
            let remainder = self.equipment.next_use;
            self.use_equipment();
            if self.equipment.held {
                self.equipment.next_use += remainder;
            }
        }
    }
    pub fn use_equipment(&mut self) {
        if !self.equipment.ready()
            || self.mode != Mode::Play
            || !self.started
            || self.r.outcome != 0
            || self.equipment.recoil > 0.
        {
            return;
        }
        let tool = self.equipment.tool;
        self.equipment.activations = self.equipment.activations.wrapping_add(1);
        if self.equipment.swings() {
            self.begin_swing();
            return;
        }
        self.equipment.action_sound = true;
        let range = match tool {
            Some(Tool::Hammer) => 2.3,
            Some(Tool::Extinguisher) => 6.,
            _ => 45.,
        };
        let cam = self.player_camera();
        let trigger = if tool == Some(Tool::Pistol) {
            Some(Pulse::PISTOL)
        } else {
            self.equipment.device.as_ref().and_then(|d| {
                self.equipment.round().map(|r| Pulse {
                    owner: d.id,
                    exhaust: Exhaust::Powder,
                    impulse: r.impulse,
                })
            })
        }
        .zip(self.outlet(cam));
        let sight = if let Some((_, outlet)) = trigger {
            self.fire_line(outlet.w_axis.truncate(), range)
        } else if let Some(beam) = self.equipment.device.as_ref().and_then(|d| d.beam)
            && let Some(outlet) = self.outlet(cam)
        {
            self.fire_line(outlet.w_axis.truncate(), beam.range)
        } else {
            self.sightline(range)
        };
        self.equipment.next_use = self.equipment.period();
        self.equipment.recoil = 1.;
        self.resolve_tool(sight, trigger);
    }
    fn resolve_tool(&mut self, sight: Sight, trigger: Option<(Pulse, Mat4)>) {
        let tool = self.equipment.tool;
        let mut facts = Changes::default();
        let Sight {
            mut direction,
            at,
            ref contact,
            ..
        } = sight;
        self.equipment.struck = !matches!(contact, Hit::Air);
        let mut stroke = None;
        if let Some(device) = &mut self.equipment.device {
            let uses = device.uses;
            device.uses = uses.saturating_add(1);
            let script = match &device.rule {
                Use::Script(body) => Some(body),
                Use::Swing { stroke: s } => {
                    stroke = Some((s.power, s.direction(direction)));
                    s.action.as_ref()
                }
                Use::Firearm { .. } => None,
            };
            if let Some(body) = script {
                // The callback may itself replace the device.
                let trigger = crate::flight::Trigger {
                    device: device.id,
                    uses,
                };
                let (name, body) = (device.name.clone(), body.clone());
                let mut hit = sight.brief(self, uses);
                if let Some((_, d)) = stroke {
                    hit["swing"] = serde_json::json!({"x":d.x,"y":d.y,"z":d.z});
                }
                // Keep the zero-based click count in the enclosing scope.
                // A tool can still declare a private local named uses.
                let binding = sight
                    .prop(self)
                    .and_then(|p| {
                        let slot = self.mood.props.iter().position(|q| std::ptr::eq(p, q))?;
                        Some(serde_json::json!({"slot":slot,"asset":p.asset}))
                    })
                    .unwrap_or_default();
                let code = format!(
                    "const hit={hit}, uses=hit.uses;\nbindImpactProp(hit,{binding});\n(()=>{{\n{body}\n}})()"
                );
                self.world.fire.ignition = crate::fire::Ignition::capture(self, &sight);
                let before_sound = self.sound_serial();
                let result = self.contact_rule(sight.surface_point(), |game| {
                    game.execute_with_trigger(&code, 1, None, None, Some(trigger))
                        .map(|(line, _)| line)
                });
                if self.sound_serial() != before_sound {
                    self.equipment.action_sound = false;
                    if let Some(motion) = &mut self.equipment.motion {
                        motion.silent_impact = true;
                    }
                }
                match result {
                    Ok(line) => {
                        self.say(line, 2.);
                    }
                    Err(e) => {
                        self.say(format!("{name} · {e}"), 3.);
                    }
                }
                return;
            }
        }
        let mut impact = None;
        match tool {
            Some(Tool::Lantern) => {
                self.equipment.active = !self.equipment.active;
                facts.private(
                    if self.equipment.active {
                        "Lantern lit."
                    } else {
                        "Lantern dimmed."
                    }
                    .into(),
                );
            }
            Some(Tool::Extinguisher) => {
                let mut changed = false;
                if let Hit::Guest(i) = contact {
                    changed = self.affect(*i, Effect::Douse, &mut facts).is_ok();
                }
                if matches!(contact, Hit::Surface(_) | Hit::Body(_))
                    && self.spray_surface(at, sight.normal, 1.35)
                {
                    changed = true;
                    facts.at(at.xz(), 1.35, "Foam covers the surface.".into());
                }
                if !changed {
                    facts.private("Aim at burning clothes or the base of the fire.".into());
                }
                if self.mood.fire != self.flame_origin().is_some() {
                    self.fire_response();
                }
                self.mood.fire_site = self.flame_site();
            }
            Some(Tool::Pistol | Tool::Hammer) | None => {
                let shot = trigger.is_some();
                if let Some(prop) = sight.prop(self)
                    && prop
                        .mechanism
                        .as_ref()
                        .is_some_and(|m| m.reacts_to_impact())
                {
                    impact = Some((
                        prop.instance.clone(),
                        sight.brief(self, 0),
                        if shot {
                            crate::mechanism::Action::Shot
                        } else {
                            crate::mechanism::Action::Hammer
                        },
                    ));
                }
                let impulse = trigger.map_or(1., |(p, _)| p.impulse);
                if let Some((pulse, nozzle)) = trigger {
                    if let Some(d) = &self.equipment.device
                        && let Some(action) = &d.action
                        && self.excursion.as_ref().is_none_or(|e| !e.detached())
                    {
                        let cam = self.player_camera();
                        let ejection = nozzle * Mat4::from_translation(action.port() - d.tip);
                        let (turn, start, cover) =
                            self.travel_fragment(xz(cam.p, cam.eye), ejection.w_axis.truncate());
                        if cover.is_none() {
                            let pose = Mat4::from_rotation_translation(
                                turn * glam::Quat::from_mat4(&ejection),
                                start,
                            );
                            self.world.flight.brass.eject(
                                pose,
                                impulse,
                                self.equipment.activations,
                                self.equipment.period(),
                                turn * self.carry_velocity(),
                            );
                        }
                    }
                    self.equipment.report.release(
                        pulse,
                        nozzle,
                        Some(&sight),
                        self.equipment.activations,
                    );
                    facts.at(self.viewpoint().p, 0.2, "A shot rings out.".into());
                    facts.lasting(Impact::Odd);
                    if self.excursion.as_ref().is_none_or(|e| !e.detached()) {
                        let origin = self.viewpoint();
                        self.startle_at(xz(origin.p, origin.eye), true);
                    }
                }
                if let Some((_, axis)) = stroke {
                    direction = axis;
                }
                let swing_spec = stroke.and_then(|_| {
                    self.equipment
                        .device
                        .as_ref()
                        .and_then(|d| Some((d.stroke()?.clone(), d.reach())))
                });
                let swing_target = swing_spec
                    .as_ref()
                    .and_then(|(_, reach)| self.trace_strike_target(*reach, false));
                if let Some((ref s, _)) = swing_spec
                    && let Some(target) = swing_target.filter(|t| t.is_translucent())
                    && let Some(hit) = self.execute_strike_target(s, target)
                {
                    impact = None;
                    self.equipment.struck = true;
                    facts.at(hit.at.xz(), 0.2, hit.message.into());
                } else {
                    match contact {
                        Hit::Guest(i) if let Some((power, _)) = stroke => {
                            if self.catch_balance(*i, at, direction * power) {
                                facts.at(at.xz(), 0.2, "They stumble back.".into());
                            }
                        }
                        Hit::Guest(i) => {
                            if self.affect(*i, Effect::Kill, &mut facts).is_ok() {
                                self.strike_person(
                                    *i,
                                    direction,
                                    at,
                                    if shot { impulse } else { 1.25 },
                                );
                            }
                        }
                        Hit::Body(body)
                            if self.world.stand_at(body).is_some_and(|s| s.upright)
                                && self.world.tip(
                                    self.world.stand_at(body).unwrap().prop.at(),
                                    Some(direction.xz().normalize_or_zero()),
                                    self.mood.gravity,
                                ) =>
                        {
                            self.replan();
                            facts.at(at.xz(), 0.2, "The candelabra topples.".into());
                        }
                        Hit::Body(body)
                            if self.world.strike(
                                body,
                                direction
                                    * if shot {
                                        96. * impulse
                                    } else if let Some((power, _)) = stroke {
                                        52. * power
                                    } else {
                                        187.
                                    },
                            ) =>
                        {
                            facts.at(at.xz(), 0.2, "The impact knocks it aside.".into());
                        }
                        _ if !shot && impact.is_some() => {
                            facts.at(at.xz(), 0.2, "The control clicks.".into());
                        }
                        _ if stroke.is_some() => {
                            let swing_hit = swing_spec
                                .as_ref()
                                .zip(swing_target)
                                .and_then(|((s, _), target)| self.execute_strike_target(s, target));
                            if let Some(hit) = swing_hit {
                                self.equipment.struck = true;
                                facts.at(hit.at.xz(), 0.2, hit.message.into());
                            } else {
                                facts.private(if self.equipment.struck {
                                    "The blow glances off.".into()
                                } else {
                                    "Out of reach. Move closer or crouch.".into()
                                });
                            }
                        }
                        _ if !shot && sight.prop(self).is_some() => {
                            let p = sight.prop(self).unwrap();
                            let source = format!(
                                "removeProp({},{},{})",
                                serde_json::json!(p.name()),
                                p.x,
                                p.z
                            );
                            let line = self.rule(&source, 2).unwrap_or_else(|e| e.to_string());
                            self.say(line, 2.);
                            return;
                        }
                        _ if !shot => {
                            facts.private(
                                "Swing closer to furniture, a candelabra or a guest.".into(),
                            )
                        }
                        _ => {}
                    }
                }
            }
        }
        let line = self.observe(facts, true, true).0;
        self.record("In hand", &line);
        let response =
            impact.and_then(|(id, point, action)| self.activate_prop(&id, &sight, point, action));
        self.say(response.unwrap_or(line), 2.);
        self.save_frame();
    }
}

impl Equipment {
    pub(crate) fn draw(
        &self,
        b: &mut Batch,
        lens: Mat4,
        time: f32,
        stride: f32,
        pace: f32,
    ) -> glam::Vec4 {
        let mut light = glam::Vec4::ZERO;
        if let Some(tool) = self.tool {
            let nozzle = crate::hand::draw(b, lens, tool, time, stride, pace, self);
            let power = match tool {
                Tool::Lantern if self.active => {
                    6.5 + 0.16 * (time * 9.8).sin() + 0.08 * (time * 17.7).sin()
                }
                Tool::Pistol => self.report.light(),
                _ => 0.,
            };
            if power > 0. {
                light = nozzle.w_axis.truncate().extend(power);
            }
        }
        if let Some(device) = &self.device {
            let (grip, slide) = device.grip_and_slide(self, time, stride, pace);
            let pose = lens * grip;
            let nozzle = device.emitter(pose);
            self.report.vent(b, nozzle, device.id);
            let power = self.report.illuminate(device.id);
            if power > 0. {
                light = nozzle.w_axis.truncate().extend(power);
            }
            match &device.mount {
                Mount::Braced(brace) => brace.draw(b, lens, grip * Mat4::from_translation(slide)),
                Mount::Gripped(handle) => handle.draw(b, lens, grip),
                Mount::Socket => crate::hand::custom(b, pose),
            }
            let root = pose * device.fit;
            b.mover_with(
                device.id,
                device.mesh.clone(),
                std::iter::once(root),
                crate::hand::HELD,
            );
            motion::draw(&device.joints, b, root, time);
            if let Some(action) = &device.action {
                let age = if self.report.emission(device.id).is_some() {
                    self.report.age()
                } else {
                    1.
                };
                action.draw(b, pose, age, self.period());
            }
        }
        light
    }
}

#[cfg(test)]
mod tests;
