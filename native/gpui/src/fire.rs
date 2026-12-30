//! The carpet and tablecloths own real heat, fuel and moisture. A detached
//! wick transfers heat only where it actually contacts fabric. The fixed-step
//! stencil never reads values newly written on the same tick.
use crate::{
    data::{FireSite, xz},
    geometry::{Batch, Paint, hash},
    hotel::TABLES,
    native::wind,
    stage::LightPoint,
};
use glam::{Vec2, Vec3, Vec3Swizzles, vec2, vec3};
use std::{collections::BTreeMap, sync::Arc};

mod contact;
pub(crate) use contact::Ignition;

const PITCH: f32 = 0.125;
const DT: f32 = 0.05;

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
                wet: 0.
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
                } else {
                    c.heat = 0.;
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
                    // Integrate a 3x3 neighbourhood. Keep identity tied to the
                    // world cell as the centre of heat moves through it.
                    let key = (p / (PITCH * 3.)).round().as_ivec3().to_array();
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
        self.acc += dt;
        while self.acc >= DT {
            self.acc -= DT;
            if self.fabric.iter().any(|s| s.active) {
                for s in &mut self.fabric {
                    s.advance(t);
                }
                self.refresh();
            }
        }
    }
    pub fn draw(&self, b: &mut Batch, points: &mut Vec<LightPoint>, time: f32) {
        for &(p, burn, wet) in &self.scar {
            let stain = if wet {
                Paint::new(0x272131, 0.19, 0.17, 0., 32.).alpha(0.54)
            } else {
                Paint::new(0x0f0712, 0.95, 0., 0., 32.).alpha(0.18 + 0.77 * burn)
            };
            b.put(
                crate::geometry::Shape::Plane,
                crate::geometry::at(p + Vec3::Y * 0.002, 0.)
                    * glam::Mat4::from_scale(vec3(PITCH * 1.94, 1., PITCH * 1.94)),
                stain,
            );
        }
        for &(p, heat, phase) in &self.plumes {
            plume(b, points, time, p, heat, phase, 0xfffffe);
        }
    }
}

mod garment;
pub(crate) use garment::{Seams, jacket};

fn plume(
    b: &mut Batch,
    points: &mut Vec<LightPoint>,
    time: f32,
    p: Vec3,
    heat: f32,
    phase: f32,
    tint: u32,
) {
    let area = heat.min(9.).sqrt();
    let width = (0.10 + 0.17 * area) * heat.min(1.).sqrt();
    let height = width * (1.21 + 0.75 * phase + 0.105 * (phase * 42. + time * 13.).sin());
    if width < 0.018 {
        return;
    }
    b.block(
        p + Vec3::Y * (height * 0.5),
        vec3(width, height, width),
        Paint::new(tint, width, height, phase, 31.).alpha(0.99),
    );
    points.push(LightPoint::new(
        p + Vec3::Y * height * 0.28,
        vec3(0.18, 0.027, 0.0018),
        width * 1.76,
    ));
    for k in 0..4 {
        let angle = phase * 67.1 + k as f32 * 39.18;
        let life = (time * (0.73 + phase * 0.4) + angle).fract();
        let drift = vec3((angle + life * 3.).cos(), 0., (angle + life * 4.1).sin());
        let tip =
            p + drift * width * (0.135 + life * 0.28) + Vec3::Y * height * (0.36 + 0.96 * life);
        points.push(LightPoint::new(
            tip,
            vec3(2.88, 0.72, 0.09) * (1. - life),
            0.012 + phase * 0.012,
        ));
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
