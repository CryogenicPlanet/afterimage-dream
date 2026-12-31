//! The carpet and tablecloths own real heat, fuel and moisture. A detached
//! wick transfers heat only where it actually contacts fabric. The fixed-step
//! stencil never reads values newly written on the same tick.
use crate::{
    data::{FireSite, xz},
    geometry::{Batch, Paint, Shape, at, hash},
    hotel::TABLES,
    native::wind,
    stage::{Camera, LightPoint},
};
use glam::{Mat4, Vec2, Vec3, Vec3Swizzles, vec2, vec3};
use std::{collections::BTreeMap, f32::consts::TAU, sync::Arc};

mod contact;
pub(crate) use contact::Ignition;

const PITCH: f32 = 0.125;
const DT: f32 = 0.05;
const GAS: f32 = 185.;

#[derive(Clone, Copy)]
struct Cell {
    heat: f32,
    fuel: f32,
    wet: f32,
}
impl Cell {
    fn power(self) -> f32 {
        if self.fuel > 0. && self.heat >= 1. && self.wet <= 0. {
            (0.27 + (self.heat - 1.) * 1.8).min(1.) * (self.fuel * 4.).min(1.)
        } else {
            0.
        }
    }
    fn ember_glow(self) -> f32 {
        if self.wet > 0. {
            0.
        } else if self.fuel > 0. {
            ((self.heat - 0.35) / 0.85).clamp(0., 1.)
        } else {
            // Spent carpet glows like cooling coals before settling into ash.
            (self.heat * 0.72).clamp(0., 0.85)
        }
    }
}
struct Fabric {
    prop: Option<Arc<()>>,
    center: Vec3,
    low: Vec2,
    w: usize,
    h: usize,
    valid: Vec<bool>,
    cells: Vec<Cell>,
    next: Vec<Cell>,
    active: bool,
    touched: bool,
}
impl Fabric {
    fn new(center: Vec3, w: usize, h: usize, circle: bool) -> Self {
        let low = center.xz() - vec2(w as f32, h as f32) * PITCH * 0.5;
        let cells = vec![
            Cell {
                heat: 0.,
                fuel: 1.,
                wet: 0.,
            };
            w * h
        ];
        let valid = (0..w * h)
            .map(|i| {
                !circle
                    || vec2(
                        (i % w) as f32 + 0.5 - w as f32 * 0.5,
                        (i / w) as f32 + 0.5 - h as f32 * 0.5,
                    )
                    .length()
                        < w as f32 * 0.5
            })
            .collect();
        Self {
            prop: None,
            center,
            low,
            w,
            h,
            valid,
            next: cells.clone(),
            cells,
            active: false,
            touched: false,
        }
    }
    fn belongs_to(&self, prop: Option<&Arc<()>>) -> bool {
        match (self.prop.as_ref(), prop) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }
    fn pos(&self, i: usize) -> Vec3 {
        xz(
            self.low + (vec2((i % self.w) as f32, (i / self.w) as f32) + Vec2::splat(0.5)) * PITCH,
            self.center.y,
        )
    }
    fn sample_corner(&self, col: isize, row: isize) -> (f32, f32, f32) {
        if col < 0 || row < 0 || col >= self.w as isize || row >= self.h as isize {
            return (0., 0., 0.);
        }
        let i = row as usize * self.w + col as usize;
        if !self.valid[i] {
            return (0., 0., 0.);
        }
        let c = self.cells[i];
        ((1. - c.fuel).clamp(0., 1.), c.ember_glow(), c.wet)
    }
    fn index(&self, p: Vec2) -> Option<usize> {
        let v = (p - self.low) / PITCH;
        if v.x < 0. || v.y < 0. || v.x >= self.w as f32 || v.y >= self.h as f32 {
            return None;
        }
        let i = v.y as usize * self.w + v.x as usize;
        self.valid[i].then_some(i)
    }
    fn heat(&mut self, i: usize, amount: f32) -> bool {
        let c = &mut self.cells[i];
        if c.wet > 0. || c.fuel <= 0. {
            return false;
        }
        c.heat = (c.heat + amount).min(1.5);
        self.active = true;
        self.touched = true;
        true
    }
    fn advance(&mut self, t: f32) {
        if !self.active {
            return;
        }
        self.active = false;
        let wind = wind(self.center.xz(), t) * 0.32;
        let w = self.w;
        let h = self.h;
        let cells = self.cells.as_slice();
        let valid = self.valid.as_slice();
        let next = self.next.as_mut_slice();
        for row in 0..h {
            let base = row * w;
            let y_lo: isize = if row == 0 { 0 } else { -1 };
            let y_hi: isize = if row + 1 == h { 0 } else { 1 };
            for col in 0..w {
                let i = base + col;
                if !valid[i] {
                    continue;
                }
                let mut c = cells[i];
                if c.wet > 0. {
                    c.wet = (c.wet - 0.001).max(0.);
                } else if c.power() > 0. {
                    c.fuel = (c.fuel - DT / (3.9 + 3.7 * hash(i))).max(0.);
                    c.heat = (c.heat + 0.095).min(1.5);
                } else if c.fuel > 0. {
                    let mut transfer = 0.;
                    let x_lo: isize = if col == 0 { 0 } else { -1 };
                    let x_hi: isize = if col + 1 == w { 0 } else { 1 };
                    for x in x_lo..=x_hi {
                        let col_n = (col as isize + x) as usize;
                        for y in y_lo..=y_hi {
                            if x == 0 && y == 0 {
                                continue;
                            }
                            let j = ((row as isize + y) as usize) * w + col_n;
                            let n = cells[j];
                            if n.heat >= 1. && n.fuel > 0. && n.wet <= 0. {
                                let bias = if x * y != 0 {
                                    0.32
                                } else {
                                    1. - x as f32 * wind
                                };
                                transfer += n.power() * bias;
                            }
                        }
                    }
                    if c.heat > 0. || transfer > 0. {
                        c.heat =
                            (c.heat * 0.98 - 0.004 + transfer * (0.04 + 0.055 * hash(i))).max(0.);
                    }
                } else if c.heat > 0. {
                    // Let charred embers cool down naturally rather than snapping black.
                    c.heat = (c.heat - DT * 0.34).max(0.);
                }
                next[i] = c;
                self.active |= c.heat > 0. || c.wet > 0.;
            }
        }
        std::mem::swap(&mut self.cells, &mut self.next);
    }
}

pub struct Fire {
    marks: Vec<contact::Mark>,
    // Scoped to one physical click or projectile callback.
    pub(crate) ignition: Option<Ignition>,
    touch: contact::Touch,
    fabric: Vec<Fabric>,
    acc: f32,
    pub hot: Vec<Vec3>,
    scar: Vec<(Vec3, f32, bool)>,
    pub origin: Option<Vec3>,
    plumes: Vec<(Vec3, f32, f32)>,
    // Accumulated smoke and thermal column driven by live carpet combustion.
    smoke_mass: f32,
    smoke_center: Vec3,
    smoke_spread: f32,
    smoke_power: f32,
    clock: f32,
}
impl Fire {
    pub fn new() -> Self {
        let mut fabric = vec![Fabric::new(vec3(0., 0.026, 0.5), 38, 136, false)];
        fabric.extend(TABLES.map(|p| Fabric::new(xz(p, 0.791), 19, 19, true)));
        Self {
            fabric,
            marks: vec![],
            ignition: None,
            touch: Default::default(),
            acc: 0.,
            hot: vec![],
            plumes: vec![],
            scar: vec![],
            origin: None,
            smoke_mass: 0.,
            smoke_center: Vec3::ZERO,
            smoke_spread: 0.6,
            smoke_power: 0.,
            clock: 0.,
        }
    }
    pub fn burning(&self) -> bool {
        !self.hot.is_empty()
    }
    pub fn surfaces(&mut self, hotel: &crate::hotel::Hotel) {
        // Carry heat and moisture on unchanged cloth across a rebuild.
        let mut old = std::mem::take(&mut self.fabric);
        let mut keep = |pos: Vec3, w: usize, h: usize, circle, prop: Option<&Arc<()>>| {
            if let Some(i) = old.iter().position(|f| {
                f.w == w && f.h == h && f.belongs_to(prop) && (prop.is_some() || f.center == pos)
            }) {
                let mut f = old.swap_remove(i);
                f.low += pos.xz() - f.center.xz();
                f.center = pos;
                self.fabric.push(f);
            } else {
                let mut f = Fabric::new(pos, w, h, circle);
                f.prop = prop.cloned();
                self.fabric.push(f);
            }
        };
        if hotel.bounds.is_none() {
            if hotel.fixtures.get("runner.1").is_some_and(|f| !f.hidden()) {
                keep(vec3(0., 0.026, 0.5), 38, 136, false, None);
            }
            for table in hotel
                .fixtures
                .all
                .iter()
                .filter(|f| f.kind == "table" && !f.hidden())
            {
                let scale = table.patch.scale.unwrap_or(1.);
                let side = (19. * scale).ceil() as usize;
                keep(table.pos + Vec3::Y * 0.791 * scale, side, side, true, None);
            }
        }
        for (i, &(p, w, d)) in hotel.fabrics.iter().enumerate() {
            keep(
                p,
                (w / PITCH).ceil() as usize,
                (d / PITCH).ceil() as usize,
                p.y > 0.5,
                hotel.fabric_props.get(&i),
            );
        }
        self.refresh();
    }
    pub fn site(&self) -> Option<FireSite> {
        self.origin.map(|p| FireSite {
            x: p.x,
            y: p.y,
            z: p.z,
        })
    }
    pub fn damaged(&self) -> f32 {
        self.scar.iter().filter(|(_, v, _)| *v > 0.).count() as f32 * PITCH * PITCH
    }
    pub fn contact(&mut self, p: Vec3, dt: f32) {
        for surface in &mut self.fabric {
            if (surface.center.y - p.y).abs() < 0.063
                && let Some(i) = surface.index(p.xz())
            {
                surface.heat(i, dt * 2.8);
            }
        }
    }
    fn ignite_cloth(&mut self, p: Vec3) -> Option<bool> {
        self.ignite_cloth_where(p, |_| true)
    }
    fn ignite_cloth_where(&mut self, p: Vec3, accepts: impl Fn(&Fabric) -> bool) -> Option<bool> {
        for s in &mut self.fabric {
            if accepts(s)
                && (s.center.y - p.y).abs() < 0.165
                && let Some(i) = s.index(p.xz())
            {
                if !s.heat(i, 1.5) {
                    return Some(false);
                }
                self.refresh();
                return Some(true);
            }
        }
        None
    }
    pub fn soak(&mut self, p: Vec2, radius: f32) -> bool {
        self.dampen(p, radius, |_| true)
    }
    fn dampen(&mut self, p: Vec2, radius: f32, reaches: impl Fn(Vec3) -> bool) -> bool {
        let mut touched = false;
        for m in &mut self.marks {
            if p.distance(m.at.xz()) < radius && reaches(m.at) {
                m.douse();
                touched = true;
            }
        }
        for s in &mut self.fabric {
            for i in 0..s.cells.len() {
                if s.valid[i] && p.distance(s.pos(i).xz()) < radius && reaches(s.pos(i)) {
                    s.cells[i].heat = 0.;
                    s.cells[i].wet = 1.;
                    s.active = true;
                    s.touched = true;
                    touched = true;
                }
            }
        }
        self.refresh();
        touched
    }
    pub fn extinguish(&mut self) {
        for s in &mut self.fabric {
            if !s.touched {
                continue;
            }
            for c in &mut s.cells {
                c.heat = 0.;
            }
            s.active = true;
        }
        self.marks.clear();
        self.touch = Default::default();
        self.refresh();
    }
    fn refresh(&mut self) {
        self.hot.clear();
        self.scar.clear();
        self.plumes.clear();
        let mut plumes = BTreeMap::new();
        for s in &self.fabric {
            if !s.touched {
                continue;
            }
            for (i, c) in s.cells.iter().enumerate() {
                if c.power() > 0. {
                    let p = s.pos(i);
                    self.hot.push(p);
                    // Integrate a 5x5 neighbourhood (~0.625 m spacing). World-continuous
                    // advection fuses adjacent volumes without heavy flame overdraw.
                    let key = (p / (PITCH * 5.)).round().as_ivec3().to_array();
                    let entry = plumes.entry(key).or_insert((Vec3::ZERO, 0_f32));
                    entry.0 += p * c.power();
                    entry.1 += c.power();
                }
                if c.fuel < 1. || c.wet > 0. {
                    self.scar.push((s.pos(i), 1. - c.fuel, c.wet > 0.));
                }
            }
        }
        for ([x, y, z], (center, heat)) in plumes {
            let phase = hash(
                (x as u32)
                    .wrapping_mul(16381)
                    .wrapping_add((y as u32) << 9)
                    .wrapping_add(z as u32) as usize,
            );
            self.plumes.push((center / heat, heat, phase));
        }
        self.hot
            .extend(self.marks.iter().filter(|m| m.lit()).map(|m| m.at));
        if self.origin.is_none_or(|old| !self.hot.contains(&old)) {
            self.origin = self.hot.get(self.hot.len() / 2).copied();
        }
    }
    pub fn step(&mut self, dt: f32, t: f32) {
        self.clock = t;
        self.acc += dt;
        while self.acc >= DT {
            self.acc -= DT;
            if self.fabric.iter().any(|s| s.active) {
                for s in &mut self.fabric {
                    s.advance(t);
                }
                self.refresh();
            }
            // Accumulate room smoke and its smoothed thermal origin while carpet burns.
            let total_heat: f32 = self.plumes.iter().map(|(_, h, _)| *h).sum();
            if total_heat > 0.05 {
                let mut sum = Vec3::ZERO;
                let mut w_sum = 0_f32;
                for &(p, h, _) in &self.plumes {
                    sum += p * h;
                    w_sum += h;
                }
                let center = sum / w_sum.max(0.001);
                let spread = self
                    .plumes
                    .iter()
                    .map(|&(p, _, _)| p.xz().distance(center.xz()))
                    .fold(0.55_f32, f32::max);
                if self.smoke_mass < 0.01 {
                    self.smoke_center = center;
                    self.smoke_spread = spread;
                } else {
                    self.smoke_center = self.smoke_center.lerp(center, 0.08);
                    self.smoke_spread += (spread - self.smoke_spread) * 0.08;
                }
                let feed = (total_heat * 0.045).clamp(0.05, 0.24);
                self.smoke_mass = (self.smoke_mass + DT * feed).min(1.0);
                self.smoke_power += ((total_heat * 0.12).min(2.4) - self.smoke_power) * 0.14;
            } else {
                self.smoke_mass = (self.smoke_mass - DT * 0.038).max(0.);
                self.smoke_power *= 0.90;
            }
        }
    }
    pub fn draw(&self, b: &mut Batch, points: &mut Vec<LightPoint>, time: f32) {
        // Emit seamless dual-grid carpet scorch as Block top-faces FIRST so it
        // always blends underneath the volumetric flames in the same Block batch.
        for s in &self.fabric {
            if !s.touched {
                continue;
            }
            let w = s.w as isize;
            let h = s.h as isize;
            for row in -1..h {
                for col in -1..w {
                    // Match Shape::Block top-face UV: u=0..1 -> col..col+1, v=0..1 -> row+1..row.
                    let (b00, h00, w00) = s.sample_corner(col, row + 1);
                    let (b10, h10, w10) = s.sample_corner(col + 1, row + 1);
                    let (b01, h01, w01) = s.sample_corner(col, row);
                    let (b11, h11, w11) = s.sample_corner(col + 1, row);
                    let any_burn = b00.max(b10).max(b01).max(b11);
                    let any_heat = h00.max(h10).max(h01).max(h11);
                    let any_wet = w00.max(w10).max(w01).max(w11);
                    if any_burn <= 0.001 && any_heat <= 0.001 && any_wet <= 0.005 {
                        continue;
                    }
                    let tile_xz = s.low + vec2((col + 1) as f32, (row + 1) as f32) * PITCH;
                    let center = xz(tile_xz, s.center.y + 0.002);
                    // Encode wet corners as negative motion when unburned so soaked
                    // carpet also blends seamlessly across adjacent tiles.
                    let motion = if any_burn <= 0.001 && any_heat <= 0.001 {
                        [-w00, -w10, -w01, -w11]
                    } else {
                        [h00, h10, h01, h11]
                    };
                    b.moving(
                        Shape::Block,
                        at(center, 0.) * Mat4::from_scale(vec3(PITCH, 0.0005, PITCH)),
                        Paint([b00, b10, b01, 0.99], [b11, any_wet, 0., 32.]),
                        motion,
                    );
                }
            }
        }
        // Keep ember count bounded cleanly even when the whole carpet burns.
        let embers_per_plume = if self.plumes.len() > 28 {
            3
        } else if self.plumes.len() > 12 {
            4
        } else {
            6
        };
        for &(p, heat, phase) in &self.plumes {
            plume(b, points, time, p, heat, phase, embers_per_plume);
        }
    }

    // Camera-aware volumetric rising smoke, ceiling smoke blanket, and heat
    // shimmer above the burning carpet. Called from draw_marks where Camera exists.
    pub(super) fn draw_smoke(&self, b: &mut Batch, camera: Camera) {
        if self.smoke_mass < 0.015 && self.plumes.is_empty() {
            return;
        }
        let eye = xz(camera.p, camera.eye);
        let forward = camera.matrix(1, 1).row(3).truncate();
        let start = b.alpha.get(&Shape::Plane).map_or(0, Vec::len);
        let t = self.clock;
        let fire_base = self.smoke_center;
        let mass = self.smoke_mass;
        let fire_light = self.smoke_power;

        let mut emit_vol = |center: Vec3,
                            radii: Vec3,
                            base: Vec3,
                            seed: f32,
                            power: f32,
                            density: f32,
                            alpha: f32,
                            mode: f32| {
            let max_r = radii.x.max(radii.y).max(radii.z);
            if alpha <= 0.004
                || eye.distance_squared(center) > 48. * 48.
                || forward.dot(center - eye) + max_r < -0.5
            {
                return;
            }
            let mut m = Mat4::from_translation(base);
            m.x_axis = radii.extend(0.);
            b.moving(
                Shape::Plane,
                m,
                Paint([seed, power, density, alpha.min(0.98)], [t, 0., 0., GAS]),
                center.extend(mode).to_array(),
            );
        };

        // 1. Rising turbulent smoke puffs riding the thermal updraft above the fire front.
        // Keep puff count tight (3 well-spaced tiers) to avoid stacking alpha overdraw.
        if mass > 0.02 {
            let puffs = 3usize;
            let span = self.smoke_spread.clamp(0.45, 2.8);
            for i in 0..puffs {
                let u = hash(i * 41 + 7);
                let v = hash(i * 41 + 19);
                let anchor = if !self.plumes.is_empty() {
                    let idx = (i * 5 + (u * self.plumes.len() as f32) as usize) % self.plumes.len();
                    self.plumes[idx].0
                } else {
                    fire_base
                };
                let tier = (i as f32 + 0.25) / puffs as f32;
                let rise_h = 0.75 + tier * (1.7 + 3.2 * mass);
                let drift = vec3(
                    (t * 0.28 + u * TAU).sin() * (0.18 + 0.40 * tier),
                    rise_h,
                    (t * 0.22 + v * TAU).cos() * (0.16 + 0.38 * tier),
                );
                let center = anchor + drift;
                let rx = (0.72 + 0.85 * tier + 0.42 * span * tier) * (0.82 + 0.28 * u);
                let ry = (0.68 + 0.82 * tier) * (0.88 + 0.22 * v);
                let rz = rx * (0.88 + 0.24 * hash(i * 41 + 31));
                let density = (1.85 + 2.45 * mass) * (1.16 - 0.26 * tier);
                let alpha = (0.58 + 0.40 * mass).min(0.95) * (1.0 - 0.12 * tier);
                emit_vol(
                    center,
                    vec3(rx, ry, rz),
                    anchor,
                    u,
                    fire_light,
                    density,
                    alpha,
                    -1.0,
                );
            }
        }

        // 2. Ceiling smoke blanket collecting under the ballroom ceiling (y ≈ 7.65m)
        // and billowing downward around the chandeliers in one single volume pass.
        if mass > 0.12 {
            let cover = ((mass - 0.12) / 0.88).clamp(0., 1.);
            let rad_xz = 2.6 + 6.0 * cover + self.smoke_spread * 0.85;
            let thick = 1.55 + 1.45 * cover;
            let ceiling_c = vec3(fire_base.x * 0.58, 7.62 - thick * 0.78, fire_base.z * 0.58);
            emit_vol(
                ceiling_c,
                vec3(rad_xz, thick, rad_xz * 1.05),
                fire_base,
                0.37,
                fire_light * 0.65,
                1.75 + 2.05 * cover,
                (0.46 + 0.50 * cover).min(0.94),
                -2.0,
            );
        }

        // 3. Compact convective heat shimmer wisps directly above the near flame front.
        if !self.plumes.is_empty() && eye.distance_squared(fire_base) < 9.5 * 9.5 {
            let shimmer_n = self.plumes.len().min(2);
            for i in 0..shimmer_n {
                let idx = i * self.plumes.len() / shimmer_n;
                let (p, h, phase) = self.plumes[idx];
                let r = (0.34 + 0.20 * h.min(8.).sqrt()).min(0.92);
                emit_vol(
                    p + Vec3::Y * (0.68 + 0.36 * phase),
                    vec3(r, 0.64 + 0.22 * phase, r),
                    p,
                    phase,
                    (h * 0.32).clamp(0.4, 1.5),
                    1.0,
                    0.85,
                    -3.0,
                );
            }
        }

        // Sort only this fire's smoke/shimmer volumes back-to-front.
        if let Some(planes) = b.alpha.get_mut(&Shape::Plane) {
            let slice = &mut planes[start..];
            let depth = |m: &crate::geometry::Instance| {
                forward.dot(Vec3::from_array([m.motion[0], m.motion[1], m.motion[2]]))
            };
            slice.sort_unstable_by(|a, b| depth(b).total_cmp(&depth(a)));
        }
    }
}

mod garment;
pub(crate) use garment::{Seams, jacket};

fn ember_color(temp: f32) -> Vec3 {
    let t = temp.clamp(0., 1.);
    if t > 0.65 {
        let k = (t - 0.65) / 0.35;
        vec3(7.5 + 6.5 * k, 2.4 + 5.8 * k, 0.28 + 2.4 * k)
    } else if t > 0.28 {
        let k = (t - 0.28) / 0.37;
        vec3(3.2 + 4.3 * k, 0.32 + 2.08 * k, 0.015 + 0.265 * k)
    } else {
        let k = t / 0.28;
        vec3(0.65 + 2.55 * k, 0.02 + 0.30 * k, 0.001 + 0.014 * k)
    }
}

fn plume(
    b: &mut Batch,
    points: &mut Vec<LightPoint>,
    time: f32,
    p: Vec3,
    heat: f32,
    phase: f32,
    embers: usize,
) {
    let area = heat.min(14.).sqrt();
    let v_scale = hash((phase * 4093.) as usize);
    let jx = (hash((phase * 7919.) as usize) - 0.5) * 0.14;
    let jz = (hash((phase * 6271.) as usize) - 0.5) * 0.14;
    let anchor = p + vec3(jx, 0., jz);
    // Tight footprints matched to the 5x5 cell grid merge into a continuous curtain
    // without stacking excessive overdraw layers.
    let width = (0.20 + 0.17 * area) * heat.min(1.).sqrt() * (0.86 + 0.28 * v_scale);
    if width < 0.022 {
        return;
    }
    // Keep flicker harmonics locked to rays.wgsl's fire bulbs (15, 23.7, 41 rad/s)
    // so room light and drawn flames pulse together.
    let f_t = time + phase * 7.3;
    let flicker = 1.0
        + 0.16 * (15.0 * f_t).sin()
        + 0.11 * (23.7 * f_t + 1.3).sin()
        + 0.07 * (41.0 * f_t + 4.0).sin();
    let surge = (0.82 + 0.28 * flicker).clamp(0.76, 1.34);
    // Organic height variation across the front: low licking tongues next to tall leaps.
    let height = width * (0.94 + 0.96 * phase * phase + 0.28 * v_scale) * (0.88 + 0.16 * surge);
    let tint = [
        surge,
        (surge * (0.86 + 0.14 * surge)).clamp(0.68, 1.32),
        (surge * (0.74 + 0.24 * surge)).clamp(0.56, 1.28),
        0.99,
    ];
    b.block(
        anchor + Vec3::Y * (height * 0.5),
        vec3(width, height, width),
        Paint(tint, [width, height, phase, 31.]),
    );
    // Soft warm core glow anchored near the base (restrained so it doesn't add fuzzy orbs).
    points.push(LightPoint::new(
        p + Vec3::Y * height * 0.22,
        vec3(0.14, 0.022, 0.0014) * surge,
        width * 1.45,
    ));
    // Buoyant embers with staggered lifetimes riding turbulent helical updrafts,
    // projected as shutter streaks and cooling along a black-body curve.
    for k in 0..embers {
        let seed = ((phase * 9973.) as usize).wrapping_add(k * 97 + 13);
        let rate = 0.34 + 0.58 * hash(seed);
        let age = time * rate + hash(seed + 1) * 19.3;
        let life = age.rem_euclid(1.);
        let burst = seed.wrapping_add(age.floor().rem_euclid(256.) as usize * 7919);
        let u0 = hash(burst + 2);
        let u1 = hash(burst + 3);
        let u2 = hash(burst + 4);
        let u3 = hash(burst + 5);

        // Embers die at different ages (some flicker out early, others ride high into the smoke).
        let max_life = 0.48 + 0.52 * u2;
        if life >= max_life {
            continue;
        }
        let u_life = life / max_life;
        let climb = height * (0.85 + 2.45 * u1);
        let y = height * 0.14 + climb * u_life.powf(0.84);
        let angle = u0 * TAU + u_life * (3.2 + 4.8 * u3) * if k % 2 == 0 { 1. } else { -1. };
        let radius = width * (0.08 + 0.48 * u_life + 0.22 * u_life * u_life);
        let curl = vec3(angle.cos(), 0., angle.sin());
        let tangent = vec3(-curl.z, 0., curl.x);
        let gust = vec3(
            0.14 * (time * 1.7 + u0 * 6.).sin(),
            0.,
            0.11 * (time * 1.3 + u1 * 6.).cos(),
        ) * u_life;
        let pos = p + curl * radius + gust + Vec3::Y * y;
        let vy = (climb * 0.84 * u_life.max(0.06).powf(-0.16)) * rate / max_life;
        let v_horiz = (curl * (width * (0.48 + 0.44 * u_life))
            + tangent * (radius * (3.2 + 4.8 * u3) * if k % 2 == 0 { 1. } else { -1. }))
            * (rate / max_life);
        let velocity = v_horiz + Vec3::Y * vy;

        let fade = (4. * u_life * (1. - u_life)).clamp(0., 1.);
        let flicker_e = 0.72 + 0.48 * ((time * (14. + 19. * u3) + u0 * 40.).sin() * 0.5 + 0.5);
        let temp = (1.0 - 0.82 * u_life) * (0.58 + 0.42 * u2);
        let color = ember_color(temp) * fade * fade * flicker_e * (0.55 + 0.45 * surge);
        let size = 0.0042 + 0.0068 * u3 * u3;
        let mut pt = LightPoint::new(pos, color, size);
        pt.pos[3] = crate::precipitation::trail(2., velocity * 2.1);
        points.push(pt);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn contact_and_moisture() {
        let mut fire = Fire::new();
        for _ in 0..45 {
            fire.contact(vec3(0., 0.42, 0.), 1. / 60.);
            fire.step(1. / 60., 0.);
        }
        assert!(!fire.burning());
        for _ in 0..54 {
            fire.contact(vec3(0., 0.04, 0.), 1. / 60.);
            fire.step(1. / 60., 0.);
        }
        assert!(fire.burning());
        for j in 0..80 {
            fire.step(0.05, j as f32 * 0.05);
        }
        assert!(fire.hot.len() > 10);
        let before = fire.damaged();
        fire.extinguish();
        assert_eq!(before, fire.damaged());
        assert!(fire.soak(Vec2::ZERO, 1.));
        assert!(fire.ignite_cloth(vec3(0., 0.025, 0.)) == Some(false));
    }
}
