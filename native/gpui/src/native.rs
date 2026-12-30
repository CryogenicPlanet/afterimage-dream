//! Native ABI boundary. Only the game thread touches the Jolt singleton and
//! each Detour object. Rendering receives immutable values, never native handles.
use anyhow::{Context, Result, ensure};
use glam::{Mat4, Quat, Vec2, Vec3};
use serde::Serialize;
use std::{
    ffi::{CString, c_char, c_void},
    ptr::NonNull,
    rc::Rc,
    sync::{Mutex, MutexGuard},
};

#[repr(C)]
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Reception {
    pub ticks: i32,
    pub deadline: i32,
    pub tension: i32,
    pub partner: i32,
    pub outcome: i32,
}
const _: () = assert!(size_of::<Reception>() == 20 && align_of::<Reception>() == 4);

unsafe extern "C" {
    fn reception_start(partner: i32, deadline: i32) -> Reception;
    fn reception_step(r: *const Reception, event: i32) -> Reception;
    fn blood_last_trap_code() -> i32;
    fn dream_eval(code: *const c_char, len: usize, out: *mut u8, cap: usize) -> i32;
    fn vows_nav_create(open: *const u8, width: i32, height: i32) -> *mut c_void;
    fn vows_nav_free(world: *mut c_void);
    fn vows_nav_path(
        world: *mut c_void,
        start: i32,
        end: i32,
        path: *mut i32,
        capacity: i32,
    ) -> i32;
    fn vows_reset();
    fn vows_layer(depth: i32) -> i32;
    fn vows_shutdown();
    fn vows_box(x: f32, y: f32, z: f32, hx: f32, hy: f32, hz: f32, dynamic: i32) -> i32;
    fn vows_topple(x: f32, z: f32, dx: f32, dz: f32) -> i32;
    fn vows_detach(parent: i32, x: f32, y: f32, z: f32, radius: f32, half_height: f32) -> i32;
    fn vows_impulse(handle: i32, ix: f32, iy: f32, iz: f32, px: f32, py: f32, pz: f32) -> i32;
    fn vows_remove(handle: i32);
    fn vows_gravity(scale: f32);
    fn vows_step(dt: f32, player_x: f32, player_z: f32, feet: f32);
    fn vows_pose(handle: i32, out: *mut f32) -> i32;
    fn vows_wind(x: f32, z: f32, t: f32) -> f32;
}

impl Reception {
    pub fn new(answer: usize, seconds: i32) -> Self {
        let s = unsafe { reception_start(answer as i32, seconds * 30) };
        assert_eq!(s.deadline, seconds * 30, "Blood failed to initialize");
        s
    }
    pub fn step(&mut self, event: i32) {
        // The generated ABI takes a const pointer, even though Blood's source
        // takes the struct by value. A trap yields an all-zero sentinel.
        let next = unsafe { reception_step(self, event) };
        assert!(next.deadline > 0, "Blood trap {}", unsafe {
            blood_last_trap_code()
        });
        *self = next;
    }
    pub fn seconds(self) -> f32 {
        self.ticks as f32 / 30.0
    }
}

pub fn evaluate(code: String) -> Result<Vec<u8>> {
    let source = CString::new(code)?;
    // Keep room for a new high-precision design *before* Rust narrows its
    // coordinates to f32. A legal committed scene must remain editable.
    let mut out = vec![0_u8; 1024 * 1024];
    let n = unsafe {
        dream_eval(
            source.as_ptr(),
            source.as_bytes().len(),
            out.as_mut_ptr(),
            out.len(),
        )
    };
    if n < -1 {
        let len = ((-1 - n) as usize).min(out.len());
        let reason = String::from_utf8_lossy(&out[..len]);
        let clean = reason.split_whitespace().collect::<Vec<_>>().join(" ");
        anyhow::bail!("{}", clean.strip_prefix("Error: ").unwrap_or(&clean));
    }
    ensure!(
        n > 0 && (n as usize) < out.len(),
        "The rule failed or exceeded its time or memory limit"
    );
    out.truncate(n as usize);
    Ok(out)
}

pub struct MeshNav(NonNull<c_void>);
impl MeshNav {
    pub fn new(mask: &[u8], w: usize, h: usize) -> Result<Self> {
        ensure!(w * h == mask.len() && w * h <= 16384);
        let ptr = unsafe { vows_nav_create(mask.as_ptr(), w as i32, h as i32) };
        Ok(Self(
            NonNull::new(ptr).context("No navigable tiles in this hotel")?,
        ))
    }
    pub fn path(&self, a: usize, b: usize) -> Option<Vec<usize>> {
        // The C++ query takes mutable scratch space. MeshNav is neither Send
        // nor Sync, and no callbacks can re-enter it during this invocation.
        let mut ids = [0_i32; 512];
        let n = unsafe {
            vows_nav_path(
                self.0.as_ptr(),
                a as i32,
                b as i32,
                ids.as_mut_ptr(),
                ids.len() as i32,
            )
        };
        (n >= 0).then(|| ids[..n as usize].iter().map(|i| *i as usize).collect())
    }
}
impl Drop for MeshNav {
    fn drop(&mut self) {
        unsafe { vows_nav_free(self.0.as_ptr()) }
    }
}

static WORLD: Mutex<()> = Mutex::new(());
struct Worlds {
    _exclusive: MutexGuard<'static, ()>,
}
pub struct Physics {
    worlds: Rc<Worlds>,
    depth: i32,
}
impl Physics {
    pub fn new() -> Self {
        let token = WORLD.lock().unwrap_or_else(|e| e.into_inner());
        unsafe { vows_reset() };
        Self {
            worlds: Rc::new(Worlds { _exclusive: token }),
            depth: 0,
        }
    }
    pub fn layer(&self, depth: i32) -> Self {
        Self {
            worlds: self.worlds.clone(),
            depth,
        }
    }
    fn select(&self) {
        assert_eq!(unsafe { vows_layer(self.depth) }, 1, "Invalid dream layer");
    }
    pub fn cuboid(&self, p: Vec3, size: Vec3, dynamic: bool) -> i32 {
        self.select();
        let h = size * 0.5;
        let id = unsafe { vows_box(p.x, p.y, p.z, h.x, h.y, h.z, dynamic as i32) };
        assert!(id >= 0, "Invalid Jolt body or collider budget exceeded");
        id
    }
    pub fn tip(&self, p: Vec2, dir: Vec2) -> i32 {
        self.select();
        unsafe { vows_topple(p.x, p.y, dir.x, dir.y) }
    }
    pub fn detach(&self, id: i32, p: Vec3, radius: f32, half_height: f32) -> i32 {
        self.select();
        unsafe { vows_detach(id, p.x, p.y, p.z, radius, half_height) }
    }
    pub fn impulse(&self, id: i32, impulse: Vec3, at: Vec3) -> bool {
        self.select();
        unsafe { vows_impulse(id, impulse.x, impulse.y, impulse.z, at.x, at.y, at.z) != 0 }
    }
    pub fn remove(&self, id: i32) {
        self.select();
        unsafe { vows_remove(id) }
    }
    pub fn gravity(&self, g: f32) {
        self.select();
        unsafe { vows_gravity(g) }
    }
    pub fn step(&self, dt: f32, p: Vec2, feet: f32) {
        self.select();
        unsafe { vows_step(dt, p.x, p.y, feet) }
    }
    pub fn pose(&self, id: i32) -> Mat4 {
        self.select();
        let mut p = [0.; 7];
        assert_eq!(
            unsafe { vows_pose(id, p.as_mut_ptr()) },
            1,
            "stale Jolt handle"
        );
        Mat4::from_rotation_translation(
            Quat::from_xyzw(p[3], p[4], p[5], p[6]),
            Vec3::from_slice(&p[..3]),
        )
    }
}
impl Drop for Worlds {
    fn drop(&mut self) {
        unsafe { vows_shutdown() }
    }
}
pub fn wind(p: Vec2, t: f32) -> f32 {
    unsafe { vows_wind(p.x, p.y, t) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn impact_only_wakes_dynamic_bodies_in_the_right_layer() {
        let sim = Physics::new();
        let start = Vec3::new(0., 1.7, -3.);
        let body = sim.cuboid(start, Vec3::splat(0.25), true);
        let d = sim.cuboid(Vec3::ZERO, Vec3::splat(0.5), false);
        let push = Vec3::X * 25.;
        assert!(!sim.impulse(d, push, start));
        assert!(!sim.layer(1).impulse(body, push, start));
        assert!(!sim.impulse(body, Vec3::NAN, start));
        assert!(sim.impulse(body, push, start + Vec3::Y * 0.09));
        for _ in 0..6 {
            sim.step(1. / 60., Vec2::ZERO, 0.);
        }
        let pose = sim.pose(body);
        assert!(pose.w_axis.x > 0.05 && pose.x_axis.y.abs() > 0.07);
        sim.remove(body);
        assert!(!sim.impulse(body, push, start));
    }
    #[test]
    fn blood_owns_all_three_endings() {
        let mut r = Reception::new(4, 2);
        r.step(101);
        assert_eq!(r.tension, 35);
        r.step(75);
        assert_eq!((r.tension, r.outcome), (100, 0));
        let mut hit = r;
        hit.step(-1);
        assert_eq!(hit.outcome, 2);
        r.step(104);
        r.step(-1);
        assert_eq!(r.outcome, 1);
        let mut late = Reception::new(3, 1);
        for _ in 0..30 {
            late.step(0);
        }
        assert_eq!(late.outcome, 3);
    }
    #[test]
    fn quickjs_is_bounded() {
        assert_eq!(evaluate("'ready'".into()).unwrap(), b"ready");
        assert!(evaluate("while(true){}".into()).is_err());
        assert!(evaluate("std.open('file')".into()).is_err());
    }
}
