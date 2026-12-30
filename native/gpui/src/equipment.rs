//! Layer-local first-person objects. The Architect can also write a new
//! device from mesh primitives and a bounded game rule evaluated on use.
use crate::{
    data::{heading, xz},
    game::{DT, Game, Mode},
    geometry::{Batch, mesh_id},
    life::Effect,
    perception::Changes,
    persona::Aim,
    vigilance::Impact,
};
use anyhow::{Result, ensure};
use dream_scenery::{Asset, Detail, design::Design};
use glam::{Mat4, Vec3, Vec3Swizzles, vec3};
use serde::{Deserialize, Serialize};
use std::rc::Rc;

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
    pub on_use: String,
    #[serde(skip)]
    pub prepared: Option<Device>,
}

impl Blueprint {
    pub(crate) fn build(&self) -> Result<Device> {
        ensure!(
            self.on_use.len() <= 2400
                && !self.on_use.trim().is_empty()
                && !self.on_use.contains('\0'),
            "Give the tool a short rule to run on use."
        );
        ensure!(
            serde_json::to_vec(&self.design)?.len() <= 24576,
            "Handheld design exceeds 24 KiB."
        );
        // Parse the callback in an isolated, resource-limited realm. Its
        // body runs only on a real click with a new target and world.
        crate::native::evaluate(format!("((hit)=>{{\n{}\n}});'ok'", self.on_use))?;
        let mesh = self
            .design
            .local_mesh(Detail::Near)
            .map_err(anyhow::Error::msg)?;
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
        // Seat the lowest part on the brass socket. An asymmetric head
        // should not pull the handle sideways out of the fingers.
        let mut a = high;
        let mut b = low;
        for v in mesh.parts.iter().flat_map(|p| &p.vertices) {
            let p = Vec3::from_array(v.position);
            if p.y <= low.y + 0.011 * span {
                a = a.min(p);
                b = b.max(p);
            }
        }
        let foot = (0.5 * (a + b)).with_y(low.y);
        let radius = (b - a).xz().length() * 0.139 / span;
        let lift = if radius < 0.027 { 0.036 } else { 0.084 };
        let fit = Mat4::from_translation(Vec3::Y * lift)
            * Mat4::from_scale(Vec3::splat(0.279 / span))
            * Mat4::from_translation(-foot);
        Ok(Device {
            id: mesh_id(),
            name: self.design.name.clone(),
            mesh: Rc::new(mesh),
            fit,
            rule: self.on_use.clone(),
            uses: 0,
        })
    }
}

#[derive(Debug)]
pub struct Device {
    id: u64,
    name: String,
    mesh: Rc<Asset>,
    fit: Mat4,
    rule: String,
    uses: u32,
}

#[derive(Default)]
pub struct Equipment {
    pub tool: Option<Tool>,
    device: Option<Device>,
    pub active: bool,
    pub recoil: f32,
    pub activations: u32,
    pub struck: bool,
    pub stowed: bool,
}

impl Equipment {
    pub fn tick(&mut self) {
        self.recoil = (self.recoil - DT / 0.26).max(0.);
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
            device: Some(device),
            ..Default::default()
        };
        reply
    }
    pub fn toggle(&mut self) {
        if self.name().is_some() {
            self.stowed = !self.stowed;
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
            None => "Use",
        };
        Some(format!(
            "{label}      Click   {action}      X   Put away      Tab   Architect"
        ))
    }
}

#[derive(Clone, Copy)]
enum Hit {
    Guest(usize),
    Stand,
    Surface,
    Air,
}
struct Sight {
    contact: Hit,
    at: Vec3,
    target: Option<Aim>,
}

impl Game {
    // Resolve the same bent ray as the player sees, in each segment
    // comparing physical scenery with the guest volumes before acting.
    fn sightline(&self, limit: f32) -> Sight {
        let camera = self.player_camera();
        let mut end = xz(camera.p, camera.eye);
        Aim::trace(self, camera, limit, |eye, unit, length| {
            end = eye + unit * length;
            let (aim, d) = Aim::segment(self, camera, eye, unit, length);
            let mut dist = d.unwrap_or(length);
            let mut contact = if d.is_some() {
                if aim.prop().is_some_and(|p| {
                    self.world
                        .stands
                        .iter()
                        .any(|s| s.upright && s.prop.at() == p.at())
                }) {
                    Hit::Stand
                } else {
                    Hit::Surface
                }
            } else {
                Hit::Air
            };
            // A framed layer has no outdoor terrain at its deck.
            if unit.y < -0.001 && self.excursion.is_none() && eye.y >= 0. && -eye.y / unit.y < dist
            {
                dist = -eye.y / unit.y;
                contact = Hit::Surface;
            }
            if self.excursion.is_none() {
                for (i, p) in self.people.iter().enumerate() {
                    if !self.set.present[i] {
                        continue;
                    }
                    let base = xz(p.pos, p.floor - 0.44 * p.seated);
                    let flat = ((p.collapse - 0.09) / 0.61).clamp(0., 1.);
                    let flat = flat * flat * (3. - 2. * flat);
                    let back = xz(-heading(p.yaw), 0.);
                    // Match the skinned fall: hips skid back 46cm, the
                    // head settles behind them, the feet stay near the mark.
                    for (height, radius, along) in [
                        (0.26, 0.22, -0.27),
                        (0.6, 0.23, 0.09),
                        (0.94, 0.24, 0.46),
                        (1.23, 0.25, 0.78),
                        (1.43, 0.22, 0.99),
                        (1.65, 0.152, 1.18),
                    ] {
                        let center =
                            base + (Vec3::Y * height).lerp(Vec3::Y * 0.15 + back * along, flat);
                        let rel = center - eye;
                        let gap = radius * radius - rel.cross(unit).length_squared();
                        if gap > 0. {
                            let t = rel.dot(unit) - gap.sqrt();
                            if t >= 0. && t < dist {
                                dist = t;
                                contact = Hit::Guest(i);
                            }
                        }
                    }
                }
            }
            let at = eye + dist * unit;
            if !self.fleet.clear_ray(eye, at, None) || !self.nav.direct(eye, at) {
                return Some(Sight {
                    contact: Hit::Air,
                    at: eye,
                    target: None,
                });
            }
            if matches!(contact, Hit::Air) {
                return None;
            }
            let target = if d == Some(dist) { Some(aim) } else { None };
            Some(Sight {
                contact,
                at,
                target,
            })
        })
        .unwrap_or(Sight {
            contact: Hit::Air,
            at: end,
            target: None,
        })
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
        let mut facts = Changes::default();
        let range = match tool {
            Some(Tool::Hammer) => 2.3,
            Some(Tool::Extinguisher) => 6.,
            _ => 45.,
        };
        let Sight {
            contact,
            at,
            target,
        } = self.sightline(range);
        self.equipment.activations = self.equipment.activations.wrapping_add(1);
        self.equipment.struck = !matches!(contact, Hit::Air);
        self.equipment.recoil = 1.;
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
                    changed = self.affect(i, Effect::Douse, &mut facts).is_ok();
                }
                if matches!(contact, Hit::Surface | Hit::Stand)
                    && self.world.fire.soak(at.xz(), 1.35)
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
            Some(Tool::Pistol | Tool::Hammer) => {
                let shot = tool == Some(Tool::Pistol);
                if shot {
                    facts.at(self.viewpoint().p, 0.2, "A shot rings out.".into());
                    facts.lasting(Impact::Odd);
                }
                match contact {
                    Hit::Guest(i) => {
                        let _ = self.affect(i, Effect::Kill, &mut facts);
                    }
                    Hit::Stand
                        if self.world.tip(
                            at.xz(),
                            Some(-heading(self.camera.yaw)),
                            self.mood.gravity,
                        ) =>
                    {
                        self.replan();
                        facts.at(at.xz(), 0.2, "The candelabra topples.".into());
                    }
                    Hit::Surface if !shot && target.as_ref().and_then(Aim::prop).is_some() => {
                        let p = target.as_ref().and_then(Aim::prop).unwrap();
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
                        facts.private("Swing closer to furniture, a candelabra or a guest.".into())
                    }
                    _ => {}
                }
            }
            None => {
                let who = match contact {
                    Hit::Guest(i) => Some(crate::life::actor_name(i)),
                    _ => None,
                };
                let Some(device) = &mut self.equipment.device else {
                    return;
                };
                let name = device.name.clone();
                let mut hit = serde_json::json!({"x":at.x,"y":at.y,"z":at.z,"who":who,"uses":device.uses,
                    "contact":!matches!(contact,Hit::Air)});
                if let Some(aim) = target {
                    aim.describe(&mut hit);
                }
                let code = format!("const hit={hit};\n{}", device.rule);
                // Count an actual trigger pull even if its mode has no
                // effect here. The callback may itself replace the device.
                device.uses = device.uses.saturating_add(1);
                match self.rule(&code, 1) {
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
        let line = self.observe(facts, true, true).0;
        self.record("In hand", &line);
        self.say(line, 2.);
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
            let active = match tool {
                Tool::Extinguisher => self.recoil > 0.,
                _ => self.active,
            };
            crate::hand::draw(b, lens, tool, time, stride, pace, self.recoil, active);
            let power = match tool {
                Tool::Lantern if active => {
                    6.5 + 0.16 * (time * 9.8).sin() + 0.08 * (time * 17.7).sin()
                }
                Tool::Pistol => 18. * ((self.recoil - 0.71) / 0.29).clamp(0., 1.).powi(2),
                _ => 0.,
            };
            if power > 0. {
                light = lens
                    .transform_point3(vec3(0.116, -0.09, -0.50))
                    .extend(power);
            }
        }
        if let Some(device) = &self.device {
            let phase = time * 1.7;
            let offset = vec3(
                0.206 + 0.009 * pace * stride.sin(),
                -0.168 + 0.004 * phase.sin() + 0.007 * pace * (stride * 2.).sin(),
                -0.449 + 0.028 * self.recoil,
            );
            let pose = lens
                * Mat4::from_translation(offset)
                * Mat4::from_rotation_y(0.21 + 0.06 * phase.sin())
                * Mat4::from_rotation_z(0.095 + 0.19 * (self.recoil * std::f32::consts::PI).sin());
            crate::hand::custom(b, pose);
            b.mover_with(
                device.id,
                device.mesh.clone(),
                std::iter::once(pose * device.fit),
                crate::hand::HELD,
            );
        }
        light
    }
}
