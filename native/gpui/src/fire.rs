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
use std::collections::BTreeMap;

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
    center: Vec3,
    low: Vec2,
    w: usize,
    h: usize,
    valid: Vec<bool>,
    cells: Vec<Cell>,
    next: Vec<Cell>,
    active: bool,
    // Architect fuel on bare stone survives unrelated scene edits but is
    // discarded on an explicit extinguish. Removed textiles take their fuel.
    temporary: bool,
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
            center,
            low,
            w,
            h,
            valid,
            next: cells.clone(),
            cells,
            active: false,
            temporary: false,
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
        true
    }
    fn advance(&mut self, t: f32) {
        if !self.active {
            return;
        }
        self.active = false;
        let wind = wind(self.center.xz(), t) * 0.32;
        let w = self.w;
        for i in 0..self.cells.len() {
            if !self.valid[i] {
                continue;
            }
            let mut c = self.cells[i];
            if c.wet > 0. {
                c.wet = (c.wet - 0.001).max(0.);
            } else if c.power() > 0. {
                c.fuel = (c.fuel - DT / (3.9 + 3.7 * hash(i))).max(0.);
                c.heat = (c.heat + 0.095).min(1.5);
            } else if c.fuel > 0. {
                let mut transfer = 0.;
                for x in -1isize..=1 {
                    if (x < 0 && i % w == 0) || (x > 0 && i % w + 1 == w) {
                        continue;
                    }
                    for y in -1isize..=1 {
                        if x == 0 && y == 0 {
                            continue;
                        }
                        let j = (i as isize + x + y * w as isize) as usize;
                        if let Some(n) = self.cells.get(j) {
                            let bias = if x * y != 0 {
                                0.32
                            } else {
                                1. - x as f32 * wind
                            };
                            transfer += n.power() * bias;
                        }
                    }
                }
                c.heat = (c.heat * 0.98 - 0.004 + transfer * (0.04 + 0.055 * hash(i))).max(0.);
            } else {
                c.heat = 0.;
            }
            self.next[i] = c;
            self.active |= c.heat > 0. || c.wet > 0.;
        }
        std::mem::swap(&mut self.cells, &mut self.next);
    }
}

pub struct Fire {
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
        let mut keep = |pos: Vec3, w: usize, h: usize, circle| {
            if let Some(i) = old
                .iter()
                .position(|f| !f.temporary && f.center == pos && f.w == w && f.h == h)
            {
                self.fabric.push(old.swap_remove(i));
            } else {
                self.fabric.push(Fabric::new(pos, w, h, circle));
            }
        };
        if hotel.bounds.is_none() {
            if hotel.fixtures.get("runner.1").is_some_and(|f| !f.hidden()) {
                keep(vec3(0., 0.026, 0.5), 38, 136, false);
            }
            for table in hotel
                .fixtures
                .all
                .iter()
                .filter(|f| f.kind == "table" && !f.hidden())
            {
                let scale = table.patch.scale.unwrap_or(1.);
                let side = (19. * scale).ceil() as usize;
                keep(table.pos + Vec3::Y * 0.791 * scale, side, side, true);
            }
        }
        for &(p, w, d) in &hotel.fabrics {
            keep(
                p,
                (w / PITCH).ceil() as usize,
                (d / PITCH).ceil() as usize,
                p.y > 0.5,
            );
        }
        self.fabric.extend(old.into_iter().filter(|f| f.temporary));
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
    pub fn ignite(&mut self, p: Vec3) -> bool {
        for s in &mut self.fabric {
            if (s.center.y - p.y).abs() < 0.165
                && let Some(i) = s.index(p.xz())
            {
                if !s.heat(i, 1.5) {
                    return false;
                }
                self.refresh();
                return true;
            }
        }
        // An explicit Architect flame on stone has its own small fuel patch.
        if self.fabric.iter().filter(|f| f.temporary).count() >= 12 {
            return false;
        }
        let mut patch = Fabric::new(p, 5, 5, true);
        patch.temporary = true;
        patch.heat(12, 1.5);
        self.fabric.push(patch);
        self.refresh();
        true
    }
    pub fn soak(&mut self, p: Vec2, radius: f32) -> bool {
        let mut touched = false;
        for s in &mut self.fabric {
            for i in 0..s.cells.len() {
                if s.valid[i] && p.distance(s.pos(i).xz()) < radius {
                    s.cells[i].heat = 0.;
                    s.cells[i].wet = 1.;
                    s.active = true;
                    touched = true;
                }
            }
        }
        self.refresh();
        touched
    }
    pub fn extinguish(&mut self) {
        for s in &mut self.fabric {
            for c in &mut s.cells {
                c.heat = 0.;
            }
            s.active = true;
        }
        self.fabric.retain(|s| !s.temporary);
        self.refresh();
    }
    fn refresh(&mut self) {
        self.hot.clear();
        self.scar.clear();
        self.plumes.clear();
        let mut plumes = BTreeMap::new();
        for s in &self.fabric {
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

pub(crate) fn jacket(
    b: &mut Batch,
    points: &mut Vec<LightPoint>,
    time: f32,
    id: usize,
    spine: glam::Mat4,
    fuel: f32,
    floor: f32,
) {
    let fade = (fuel * 1.6).min(1.);
    // Scattered points along the lapels, lower back and waist of the coat.
    for (k, (side, y, front, heat)) in [
        (-0.132, 0.045, 0.105, 1.8),
        (0.103, -0.045, -0.087, 2.32),
        (0.121, -0.155, 0.095, 1.42),
        (-0.060, -0.19, -0.096, 1.1),
        (0.024, -0.066, 0.137, 0.86),
    ]
    .into_iter()
    .enumerate()
    {
        let phase = crate::geometry::hash(id * 31 + k);
        let mut p = spine.transform_point3(vec3(side, y, front));
        p.y = p.y.max(floor + 0.045);
        plume(b, points, time, p, heat * fade, phase, 0xffb57e);
    }
}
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
        assert!(!fire.ignite(vec3(0., 0.025, 0.)));
    }
}
