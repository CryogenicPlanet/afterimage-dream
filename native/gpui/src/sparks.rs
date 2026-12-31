//! Effekseer owns sprite lifetimes. Each layer freezes its own manager on
//! descent. A render pass only reads the last completed simulation tick.
use crate::{data::Cut, stage::LightPoint};
use bytemuck::Zeroable;
use glam::{Vec3, vec3};
use std::{ffi::c_void, ptr::NonNull};

const GRAPH: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/Burst.efkefc"));
const LIMIT: usize = 1536;

unsafe extern "C" {
    fn vows_fx_create(data: *const u8, length: i32) -> *mut c_void;
    fn vows_fx_destroy(world: *mut c_void);
    fn vows_fx_emit(world: *mut c_void, x: f32, y: f32, z: f32, fire: i32, side: f32, scale: f32);
    fn vows_fx_advance(
        world: *mut c_void,
        dt: f32,
        gravity: f32,
        out: *mut LightPoint,
        count: i32,
    ) -> i32;
}
const _: () = assert!(size_of::<LightPoint>() == 8 * size_of::<f32>());

struct Pool(NonNull<c_void>);
impl Drop for Pool {
    fn drop(&mut self) {
        // SAFETY: no copies of the owner exist, no callbacks outlive advance.
        unsafe {
            vows_fx_destroy(self.0.as_ptr());
        }
    }
}
#[derive(Default)]
pub struct Sparks {
    pool: Option<Pool>,
    buffer: Vec<LightPoint>,
    count: usize,
    heat_delay: f32,
    next: usize,
}
impl Sparks {
    fn emit(&mut self, p: Vec3, fire: bool, side: f32, scale: f32) {
        if self.pool.is_none() {
            // SAFETY: the only input is the fixed graph compiled into the game.
            self.pool = NonNull::new(unsafe { vows_fx_create(GRAPH.as_ptr(), GRAPH.len() as i32) })
                .map(Pool);
            self.buffer.resize(LIMIT, LightPoint::zeroed());
        }
        if let Some(pool) = &self.pool {
            // SAFETY: this pool belongs exclusively to the active simulation.
            unsafe {
                vows_fx_emit(pool.0.as_ptr(), p.x, p.y, p.z, i32::from(fire), side, scale);
            }
        }
    }
    /// Spawn where wood has just been removed. Leave an existing hole alone
    /// even when the new circle overlaps it. Dust peels off the near face.
    pub fn carve(&mut self, old: &[Cut], cuts: &[Cut], z: f32, observer_z: f32) {
        let side = if observer_z < z { -1. } else { 1. };
        let mut remaining = 8;
        for (i, c) in cuts
            .iter()
            .enumerate()
            .filter(|(_, cut)| !old.contains(cut))
        {
            let n = (c.radius * 6.).ceil().clamp(1., 8.) as usize;
            for j in 0..n {
                let (dy, dx) = (std::f32::consts::TAU * (j as f32 + 0.16) / n as f32).sin_cos();
                let x = c.x + dx * c.radius * 0.89;
                let y = c.y + dy * c.radius * 0.89;
                if x.abs() > 3.
                    || !(0.05..3.).contains(&y)
                    || old
                        .iter()
                        .chain(&cuts[..i])
                        .any(|d| (x - d.x).hypot(y - d.y) < d.radius)
                {
                    continue;
                }
                self.emit(
                    vec3(x, y, z + side * 0.21),
                    false,
                    side,
                    c.radius.clamp(0.25, 0.78),
                );
                remaining -= 1;
                if remaining == 0 {
                    return;
                }
            }
        }
    }
    pub fn step(&mut self, dt: f32, gravity: f32, hot: &[Vec3]) {
        self.heat_delay -= dt;
        if hot.is_empty() {
            self.heat_delay = 0.;
        } else if self.heat_delay <= 0. {
            // Follow live burning cells. Keep the number of effects bounded
            // even if the entire carpet ignites at once.
            self.next = (self.next + 73) % hot.len();
            self.emit(hot[self.next], true, 1., 1.);
            self.heat_delay = 0.29 + 0.21 / hot.len() as f32;
        }
        if let Some(pool) = &self.pool {
            // SAFETY: the vector contains LIMIT initialized pairs of float4s.
            // The C++ collector checks the capacity on every sprite.
            let n = unsafe {
                vows_fx_advance(
                    pool.0.as_ptr(),
                    dt,
                    gravity,
                    self.buffer.as_mut_ptr(),
                    LIMIT as i32,
                )
            };
            self.count = n.clamp(0, LIMIT as i32) as usize;
            // Warm Effekseer fire sparks onto a physical black-body palette so they
            // blend with our rising embers without leaving flat yellow dots.
            if !hot.is_empty() {
                for (i, pt) in self.buffer[..self.count].iter_mut().enumerate() {
                    let h = crate::geometry::hash(i * 31 + 17);
                    let peak = pt.rgba[0].max(pt.rgba[1]).max(pt.rgba[2]);
                    if peak > 0.01 {
                        pt.rgba[0] *= 1.15 + 0.35 * h;
                        pt.rgba[1] *= 0.62 + 0.38 * h;
                        pt.rgba[2] *= 0.25 + 0.20 * h;
                        pt.rgba[3] *= 0.55 + 0.45 * h;
                    }
                }
            }
        }
    }
    pub fn points(&self) -> &[LightPoint] {
        &self.buffer[..self.count]
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn live_emitters_belong_to_one_world_and_obey_gravity() {
        let mut normal = Sparks::default();
        let mut low = Sparks::default();
        let mut idle = Sparks::default();
        let cuts = [Cut {
            x: 0.,
            y: 1.55,
            radius: 0.3,
        }];
        for fx in [&mut normal, &mut low] {
            fx.carve(&[], &cuts, 9., 8.);
        }
        idle.carve(&cuts, &cuts, 9., 8.);
        let mut compared = false;
        for _ in 0..16 {
            normal.step(1. / 60., 1., &[]);
            low.step(1. / 60., 0.2, &[]);
            idle.step(1. / 60., 1., &[]);
            assert!(idle.points().is_empty());
            for (p, q) in normal.points().iter().zip(low.points()) {
                assert!(p.pos[2] < 8.8 && p.pos[1] < q.pos[1]);
                assert!(p.pos.iter().chain(&p.rgba).all(|v| v.is_finite()));
                compared = true;
            }
        }
        assert!(compared);
        let n = low.points().len();
        for _ in 0..90 {
            normal.step(1. / 60., 1., &[])
        }
        assert!(normal.points().is_empty());
        assert_eq!(low.points().len(), n);
        let mut sparks = 0;
        for _ in 0..120 {
            normal.step(1. / 60., 1., &[Vec3::ZERO]);
            sparks += normal.points().len();
        }
        assert!(sparks > 10);
    }
}
