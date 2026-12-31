//! Native ABI boundary. Each simulation owns isolated Jolt and Detour handles
//! on its owning thread. Rendering receives immutable values, never native handles.
use anyhow::{Context, Result, ensure};
use glam::{Mat4, Quat, Vec2, Vec3};
use serde::Serialize;
use std::{
    cell::OnceCell,
    ffi::{CString, c_char, c_void},
    ptr::NonNull,
    rc::Rc,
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

#[repr(C)]
struct VowsWorld {
    _private: [u8; 0],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CharacterProxy {
    pub id: i32,
    pub kind: u8,
    pub teleport: u8,
    pub pad: u16,
    pub pos: [f32; 3],
    pub rot: [f32; 4],
    pub part0: [f32; 4],
    pub part1: [f32; 4],
    pub part2: [f32; 4],
}
const _: () = assert!(size_of::<CharacterProxy>() == 84 && align_of::<CharacterProxy>() == 4);

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PhysicsContact {
    pub handle_a: i32,
    pub handle_b: i32,
    pub kind_b: u8,
    pub persisted: u8,
    pub pad: u16,
    pub pos: [f32; 3],
    pub normal_speed: f32,
    pub impulse: f32,
}
const _: () = assert!(size_of::<PhysicsContact>() == 32 && align_of::<PhysicsContact>() == 4);
pub(crate) const CONTACT_KIND_LOOSE: u8 = 1;
pub(crate) const CONTACT_KIND_ACTOR: u8 = 3;
pub(crate) type MotionLoaderFn =
    unsafe extern "C" fn(*const c_void, u32, i32, *mut usize) -> *const c_char;

unsafe extern "C" {
    fn reception_start(partner: i32, deadline: i32) -> Reception;
    fn reception_step(r: *const Reception, event: i32) -> Reception;
    fn blood_last_trap_code() -> i32;
    fn vows_compile_library(code: *const c_char, len: usize, out: *mut u8, cap: usize) -> usize;
    fn dream_eval(
        code: *const c_char,
        len: usize,
        out: *mut u8,
        cap: usize,
        library: *const u8,
        library_len: usize,
        snapshot: *const c_char,
        snapshot_len: usize,
        loader: Option<MotionLoaderFn>,
        loader_ctx: *const c_void,
        mode: i32,
    ) -> i32;
    fn vows_nav_create(open: *const u8, width: i32, height: i32) -> *mut c_void;
    fn vows_nav_free(world: *mut c_void);
    fn vows_nav_path(
        world: *mut c_void,
        start: i32,
        end: i32,
        path: *mut i32,
        capacity: i32,
    ) -> i32;
    fn vows_world_create() -> *mut VowsWorld;
    fn vows_world_destroy(world: *mut VowsWorld);
    fn vows_world_box(
        world: *mut VowsWorld,
        x: f32,
        y: f32,
        z: f32,
        hx: f32,
        hy: f32,
        hz: f32,
        dynamic: i32,
    ) -> i32;
    fn vows_world_cylinder(
        world: *mut VowsWorld,
        x: f32,
        y: f32,
        z: f32,
        half_height: f32,
        radius: f32,
    ) -> i32;
    fn vows_hull_metrics(
        points_xyz: *const f32,
        count: i32,
        max_convex_radius: f32,
        out_volume: *mut f32,
        out_thickness: *mut f32,
    ) -> i32;
    fn vows_world_hull(
        world: *mut VowsWorld,
        points_xyz: *const f32,
        count: i32,
        max_convex_radius: f32,
        pose7: *const f32,
        vel6: *const f32,
        mass: f32,
        auto_density: f32,
        min_mass: f32,
        max_mass: f32,
        friction: f32,
        restitution: f32,
        linear_damping: f32,
        angular_damping: f32,
        out_mass: *mut f32,
    ) -> i32;
    fn vows_world_sphere(
        world: *mut VowsWorld,
        radius: f32,
        pose7: *const f32,
        vel6: *const f32,
        mass: f32,
        friction: f32,
        restitution: f32,
        linear_damping: f32,
        angular_damping: f32,
    ) -> i32;
    fn vows_world_topple(world: *mut VowsWorld, x: f32, z: f32, dx: f32, dz: f32) -> i32;
    fn vows_world_detach(
        world: *mut VowsWorld,
        parent: i32,
        x: f32,
        y: f32,
        z: f32,
        radius: f32,
        half_height: f32,
    ) -> i32;
    fn vows_world_impulse(
        world: *mut VowsWorld,
        handle: i32,
        ix: f32,
        iy: f32,
        iz: f32,
        px: f32,
        py: f32,
        pz: f32,
    ) -> i32;
    fn vows_world_remove(world: *mut VowsWorld, handle: i32);
    fn vows_world_gravity(world: *mut VowsWorld, scale: f32);
    fn vows_world_sync_characters(
        world: *mut VowsWorld,
        dt: f32,
        proxies: *const CharacterProxy,
        count: i32,
    );
    #[cfg(test)]
    fn vows_world_character_count(world: *mut VowsWorld) -> i32;
    #[cfg(test)]
    fn vows_world_active_character_count(world: *mut VowsWorld) -> i32;
    #[cfg(test)]
    fn vows_world_step(world: *mut VowsWorld, dt: f32, player_x: f32, player_z: f32, feet: f32);
    fn vows_world_step_ex(
        world: *mut VowsWorld,
        dt: f32,
        player_x: f32,
        player_z: f32,
        feet: f32,
        player_height: f32,
        player_teleport: i32,
    );
    fn vows_world_pose(world: *mut VowsWorld, handle: i32, out: *mut f32) -> i32;
    fn vows_world_nudge(world: *mut VowsWorld, handle: i32, delta6: *const f32) -> i32;
    fn vows_world_velocity(world: *mut VowsWorld, handle: i32, out6: *mut f32) -> i32;
    fn vows_world_teleport(
        world: *mut VowsWorld,
        handle: i32,
        pose7: *const f32,
        vel6: *const f32,
    ) -> i32;
    fn vows_world_take_contacts(
        world: *mut VowsWorld,
        out: *mut PhysicsContact,
        capacity: i32,
    ) -> i32;
    fn vows_world_clear_contacts(world: *mut VowsWorld);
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

// Share only the bytecode of helpers baked into this executable. Never
// deserialize a model response or persist a QuickJS heap between actions.
fn library() -> Result<&'static [u8]> {
    static KIT: std::sync::OnceLock<Box<[u8]>> = std::sync::OnceLock::new();
    if let Some(bytes) = KIT.get() {
        return Ok(bytes);
    }
    let source = CString::new(
        [
            include_str!("../../wedding/world.js"),
            dream_scenery::CRAFT_JS,
            include_str!("controls.js"),
            include_str!("sound/controls.js"),
            include_str!("transit/controls.js"),
        ]
        .join("\n"),
    )?;
    let mut out = vec![0; 256 * 1024];
    loop {
        // The compiler returns the required byte count even if the buffer
        // was too small. A transient failure leaves the next call free to retry.
        let n = unsafe {
            vows_compile_library(
                source.as_ptr(),
                source.as_bytes().len(),
                out.as_mut_ptr(),
                out.len(),
            )
        };
        ensure!(n > 0, "Could not compile the built-in world library");
        if n <= out.len() {
            out.truncate(n);
            return Ok(KIT.get_or_init(|| out.into_boxed_slice()));
        }
        out.resize(n, 0);
    }
}

pub fn evaluate(code: String) -> Result<Vec<u8>> {
    run_js(None, &code, None, std::ptr::null(), 0)
}

pub(crate) fn evaluate_scene(
    snapshot: String,
    code: &str,
    loader: Option<MotionLoaderFn>,
    loader_ctx: *const c_void,
) -> Result<Vec<u8>> {
    run_js(Some(CString::new(snapshot)?), code, loader, loader_ctx, 1)
}

pub(crate) fn evaluate_rehearse(
    snapshot: String,
    code: &str,
    loader: Option<MotionLoaderFn>,
    loader_ctx: *const c_void,
) -> Result<Vec<u8>> {
    run_js(Some(CString::new(snapshot)?), code, loader, loader_ctx, 2)
}

fn run_js(
    snapshot: Option<CString>,
    code: &str,
    loader: Option<MotionLoaderFn>,
    loader_ctx: *const c_void,
    mode: i32,
) -> Result<Vec<u8>> {
    let source = CString::new(code)?;
    let (kit, len, init, size) = if let Some(context) = &snapshot {
        let lib = library()?;
        (
            lib.as_ptr(),
            lib.len(),
            context.as_ptr(),
            context.as_bytes().len(),
        )
    } else {
        (std::ptr::null(), 0, std::ptr::null(), 0)
    };
    // Keep room for a new high-precision design *before* Rust narrows its
    // coordinates to f32. A legal committed scene must remain editable.
    let mut out = vec![0_u8; 1024 * 1024];
    let n = unsafe {
        dream_eval(
            source.as_ptr(),
            source.as_bytes().len(),
            out.as_mut_ptr(),
            out.len(),
            kit,
            len,
            init,
            size,
            loader,
            loader_ctx,
            mode,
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

const MAX_LAYERS: usize = 3;

struct Layer(NonNull<VowsWorld>);
impl Layer {
    fn new() -> Self {
        // SAFETY: vows_world_create retains the shared Jolt runtime and returns
        // an owned, isolated simulation handle.
        let ptr = unsafe { vows_world_create() };
        Self(NonNull::new(ptr).expect("Failed to initialize Jolt world"))
    }
    fn cuboid(&self, p: Vec3, h: Vec3, dynamic: bool) -> i32 {
        // SAFETY: self.0 is live, Physics is !Send/!Sync, and no callbacks re-enter.
        unsafe {
            vows_world_box(
                self.0.as_ptr(),
                p.x,
                p.y,
                p.z,
                h.x,
                h.y,
                h.z,
                dynamic as i32,
            )
        }
    }
    fn cylinder(&self, p: Vec3, half_height: f32, radius: f32) -> i32 {
        // SAFETY: self.0 is live, Physics is !Send/!Sync, and no callbacks re-enter.
        unsafe { vows_world_cylinder(self.0.as_ptr(), p.x, p.y, p.z, half_height, radius) }
    }
    #[allow(clippy::too_many_arguments)]
    fn hull(
        &self,
        points: &[f32],
        count: i32,
        max_convex_radius: f32,
        pose7: &[f32; 7],
        vel6: &[f32; 6],
        mass: f32,
        auto_density: f32,
        min_mass: f32,
        max_mass: f32,
        friction: f32,
        restitution: f32,
        linear_damping: f32,
        angular_damping: f32,
    ) -> (i32, f32) {
        let mut out_mass = mass;
        // SAFETY: self.0 is live, Physics is !Send/!Sync, and slices/pointers are valid for the call.
        let id = unsafe {
            vows_world_hull(
                self.0.as_ptr(),
                points.as_ptr(),
                count,
                max_convex_radius,
                pose7.as_ptr(),
                vel6.as_ptr(),
                mass,
                auto_density,
                min_mass,
                max_mass,
                friction,
                restitution,
                linear_damping,
                angular_damping,
                &mut out_mass,
            )
        };
        (id, out_mass)
    }
    #[allow(clippy::too_many_arguments)]
    fn sphere(
        &self,
        radius: f32,
        pose7: &[f32; 7],
        vel6: &[f32; 6],
        mass: f32,
        friction: f32,
        restitution: f32,
        linear_damping: f32,
        angular_damping: f32,
    ) -> i32 {
        // SAFETY: self.0 is live, Physics is !Send/!Sync, and slices are valid for the call.
        unsafe {
            vows_world_sphere(
                self.0.as_ptr(),
                radius,
                pose7.as_ptr(),
                vel6.as_ptr(),
                mass,
                friction,
                restitution,
                linear_damping,
                angular_damping,
            )
        }
    }
    fn tip(&self, p: Vec2, dir: Vec2) -> i32 {
        unsafe { vows_world_topple(self.0.as_ptr(), p.x, p.y, dir.x, dir.y) }
    }
    fn detach(&self, id: i32, p: Vec3, radius: f32, half_height: f32) -> i32 {
        unsafe { vows_world_detach(self.0.as_ptr(), id, p.x, p.y, p.z, radius, half_height) }
    }
    fn impulse(&self, id: i32, impulse: Vec3, at: Vec3) -> bool {
        unsafe {
            vows_world_impulse(
                self.0.as_ptr(),
                id,
                impulse.x,
                impulse.y,
                impulse.z,
                at.x,
                at.y,
                at.z,
            ) != 0
        }
    }
    fn remove(&self, id: i32) {
        unsafe { vows_world_remove(self.0.as_ptr(), id) }
    }
    fn gravity(&self, g: f32) {
        unsafe { vows_world_gravity(self.0.as_ptr(), g) }
    }
    fn sync_characters(&self, dt: f32, proxies: &[CharacterProxy]) {
        unsafe {
            vows_world_sync_characters(
                self.0.as_ptr(),
                dt,
                proxies.as_ptr(),
                proxies.len() as i32,
            )
        }
    }
    #[cfg(test)]
    fn character_count(&self) -> usize {
        unsafe { vows_world_character_count(self.0.as_ptr()).max(0) as usize }
    }
    #[cfg(test)]
    fn active_character_count(&self) -> usize {
        unsafe { vows_world_active_character_count(self.0.as_ptr()).max(0) as usize }
    }
    #[cfg(test)]
    fn step(&self, dt: f32, p: Vec2, feet: f32) {
        unsafe { vows_world_step(self.0.as_ptr(), dt, p.x, p.y, feet) }
    }
    fn step_ex(&self, dt: f32, p: Vec2, feet: f32, player_height: f32, player_teleport: bool) {
        unsafe {
            vows_world_step_ex(
                self.0.as_ptr(),
                dt,
                p.x,
                p.y,
                feet,
                player_height,
                player_teleport as i32,
            )
        }
    }
    fn pose(&self, id: i32, out: &mut [f32; 7]) -> bool {
        unsafe { vows_world_pose(self.0.as_ptr(), id, out.as_mut_ptr()) == 1 }
    }
    fn velocity(&self, id: i32, out: &mut [f32; 6]) -> bool {
        unsafe { vows_world_velocity(self.0.as_ptr(), id, out.as_mut_ptr()) == 1 }
    }
    fn teleport(&self, id: i32, pose7: &[f32; 7], vel6: &[f32; 6]) -> bool {
        unsafe { vows_world_teleport(self.0.as_ptr(), id, pose7.as_ptr(), vel6.as_ptr()) == 1 }
    }
    fn take_contacts(&self, out: &mut [PhysicsContact]) -> usize {
        unsafe {
            vows_world_take_contacts(self.0.as_ptr(), out.as_mut_ptr(), out.len() as i32).max(0)
                as usize
        }
    }
    fn clear_contacts(&self) {
        unsafe { vows_world_clear_contacts(self.0.as_ptr()) }
    }
}
impl Drop for Layer {
    fn drop(&mut self) {
        // SAFETY: Layer uniquely owns this VowsWorld handle; no raw pointer escapes.
        unsafe { vows_world_destroy(self.0.as_ptr()) }
    }
}

struct Worlds {
    layers: [OnceCell<Layer>; MAX_LAYERS],
}
impl Worlds {
    fn new() -> Self {
        let layers = [const { OnceCell::new() }; MAX_LAYERS];
        layers[0].get_or_init(Layer::new);
        Self { layers }
    }
    fn layer(&self, depth: i32) -> &Layer {
        let idx = usize::try_from(depth)
            .ok()
            .filter(|&d| d < MAX_LAYERS)
            .expect("Invalid dream layer");
        self.layers[idx].get_or_init(Layer::new)
    }
}

pub struct Physics {
    worlds: Rc<Worlds>,
    depth: i32,
}
impl Physics {
    pub fn new() -> Self {
        Self {
            worlds: Rc::new(Worlds::new()),
            depth: 0,
        }
    }
    pub fn layer(&self, depth: i32) -> Self {
        Self {
            worlds: self.worlds.clone(),
            depth,
        }
    }
    fn active(&self) -> &Layer {
        self.worlds.layer(self.depth)
    }
    pub fn cuboid(&self, p: Vec3, size: Vec3, dynamic: bool) -> i32 {
        let h = size * 0.5;
        let id = self.active().cuboid(p, h, dynamic);
        assert!(id >= 0, "Invalid Jolt body or collider budget exceeded");
        id
    }
    pub fn cylinder(&self, p: Vec3, half_height: f32, radius: f32) -> i32 {
        let id = self.active().cylinder(p, half_height, radius);
        assert!(id >= 0, "Invalid Jolt body or collider budget exceeded");
        id
    }
    #[allow(clippy::too_many_arguments)]
    pub fn hull(
        &self,
        points: &[Vec3],
        max_convex_radius: f32,
        pos: Vec3,
        rot: Quat,
        vel: Vec3,
        spin: Vec3,
        mass: Option<f32>,
        auto_density: f32,
        min_mass: f32,
        max_mass: f32,
        friction: f32,
        restitution: f32,
        linear_damping: f32,
        angular_damping: f32,
    ) -> Option<(i32, f32)> {
        let count = i32::try_from(points.len()).ok()?;
        let flat: Vec<f32> = points.iter().flat_map(|p| p.to_array()).collect();
        let q = rot.normalize();
        let pose7 = [pos.x, pos.y, pos.z, q.x, q.y, q.z, q.w];
        let vel6 = [vel.x, vel.y, vel.z, spin.x, spin.y, spin.z];
        let (id, resolved_mass) = self.active().hull(
            &flat,
            count,
            max_convex_radius,
            &pose7,
            &vel6,
            mass.unwrap_or(0.),
            auto_density,
            min_mass,
            max_mass,
            friction,
            restitution,
            linear_damping,
            angular_damping,
        );
        (id >= 0 && resolved_mass.is_finite() && resolved_mass > 0.).then_some((id, resolved_mass))
    }
    #[allow(clippy::too_many_arguments)]
    pub fn sphere(
        &self,
        radius: f32,
        pos: Vec3,
        rot: Quat,
        vel: Vec3,
        spin: Vec3,
        mass: f32,
        friction: f32,
        restitution: f32,
        linear_damping: f32,
        angular_damping: f32,
    ) -> Option<i32> {
        let q = rot.normalize();
        let pose7 = [pos.x, pos.y, pos.z, q.x, q.y, q.z, q.w];
        let vel6 = [vel.x, vel.y, vel.z, spin.x, spin.y, spin.z];
        let id = self.active().sphere(
            radius,
            &pose7,
            &vel6,
            mass,
            friction,
            restitution,
            linear_damping,
            angular_damping,
        );
        (id >= 0).then_some(id)
    }
    pub fn tip(&self, p: Vec2, dir: Vec2) -> i32 {
        self.active().tip(p, dir)
    }
    pub fn detach(&self, id: i32, p: Vec3, radius: f32, half_height: f32) -> i32 {
        self.active().detach(id, p, radius, half_height)
    }
    pub fn impulse(&self, id: i32, impulse: Vec3, at: Vec3) -> bool {
        self.active().impulse(id, impulse, at)
    }
    pub fn remove(&self, id: i32) {
        self.active().remove(id)
    }
    pub fn gravity(&self, g: f32) {
        self.active().gravity(g)
    }
    pub(crate) fn sync_characters(&self, dt: f32, proxies: &[CharacterProxy]) {
        self.active().sync_characters(dt, proxies)
    }
    #[cfg(test)]
    pub(crate) fn character_count(&self) -> usize {
        self.active().character_count()
    }
    #[cfg(test)]
    pub(crate) fn active_character_count(&self) -> usize {
        self.active().active_character_count()
    }
    #[cfg(test)]
    pub fn step(&self, dt: f32, p: Vec2, feet: f32) {
        self.active().step(dt, p, feet)
    }
    pub(crate) fn step_ex(
        &self,
        dt: f32,
        p: Vec2,
        feet: f32,
        player_height: f32,
        player_teleport: bool,
    ) {
        self.active()
            .step_ex(dt, p, feet, player_height, player_teleport)
    }
    pub fn pose(&self, id: i32) -> Mat4 {
        let mut p = [0.; 7];
        assert!(self.active().pose(id, &mut p), "stale Jolt handle");
        Mat4::from_rotation_translation(
            Quat::from_xyzw(p[3], p[4], p[5], p[6]),
            Vec3::from_slice(&p[..3]),
        )
    }
    pub(crate) fn nudge(&self, id: i32, linear: Vec3, angular: Vec3) -> bool {
        let delta = [linear.x, linear.y, linear.z, angular.x, angular.y, angular.z];
        unsafe { vows_world_nudge(self.active().0.as_ptr(), id, delta.as_ptr()) == 1 }
    }
    pub fn velocity(&self, id: i32) -> (Vec3, Vec3) {
        let mut v = [0.; 6];
        assert!(self.active().velocity(id, &mut v), "stale Jolt handle");
        (Vec3::from_slice(&v[..3]), Vec3::from_slice(&v[3..6]))
    }
    pub fn teleport(&self, id: i32, pos: Vec3, rot: Quat, vel: Vec3, spin: Vec3) -> bool {
        if !rot.is_finite() || rot.length_squared() <= 1e-6 {
            return false;
        }
        let q = rot.normalize();
        let pose7 = [pos.x, pos.y, pos.z, q.x, q.y, q.z, q.w];
        let vel6 = [vel.x, vel.y, vel.z, spin.x, spin.y, spin.z];
        self.active().teleport(id, &pose7, &vel6)
    }
    pub(crate) fn take_contacts(&self, out: &mut [PhysicsContact]) -> usize {
        self.active().take_contacts(out)
    }
    pub(crate) fn clear_contacts(&self) {
        self.active().clear_contacts()
    }
}
#[cfg(test)]
pub fn hull_volume(points: &[Vec3], max_convex_radius: f32) -> Option<f32> {
    hull_metrics(points, max_convex_radius).map(|(v, _)| v)
}

pub fn hull_metrics(points: &[Vec3], max_convex_radius: f32) -> Option<(f32, f32)> {
    let count = i32::try_from(points.len()).ok()?;
    let flat: Vec<f32> = points.iter().flat_map(|p| p.to_array()).collect();
    let mut vol = 0_f32;
    let mut thickness = 0_f32;
    let ok = unsafe {
        vows_hull_metrics(
            flat.as_ptr(),
            count,
            max_convex_radius,
            &mut vol,
            &mut thickness,
        )
    };
    (ok == 1 && vol.is_finite() && vol > 0. && thickness.is_finite() && thickness > 0.)
        .then_some((vol, thickness))
}

pub fn wind(p: Vec2, t: f32) -> f32 {
    unsafe { vows_wind(p.x, p.y, t) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Barrier};

    unsafe extern "C" {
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
    }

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
    fn two_physics_roots_and_interleaved_layers_stay_isolated() {
        let a = Physics::new();
        let b = Physics::new();
        let a1 = a.layer(1);
        let a2 = a.layer(2);
        let b1 = b.layer(1);

        a.gravity(1.0);
        a1.gravity(0.0);
        a2.gravity(2.0);
        b.gravity(0.25);
        b1.gravity(0.0);

        let origin = Vec3::new(0., 4.0, -2.);
        let ba = a.cuboid(origin, Vec3::splat(0.2), true);
        let ba1 = a1.cuboid(origin, Vec3::splat(0.2), true);
        let ba2 = a2.cuboid(origin, Vec3::splat(0.2), true);
        let bb = b.cuboid(origin, Vec3::splat(0.2), true);
        let bb1 = b1.cuboid(origin, Vec3::splat(0.2), true);

        // Handles never alias across distinct roots or sibling layers.
        let push = Vec3::X * 15.;
        assert!(!b.impulse(ba, push, origin));
        assert!(!a.impulse(bb, push, origin));
        assert!(!a1.impulse(ba, push, origin));
        assert!(!b1.impulse(ba1, push, origin));
        // Removing a foreign handle is a safe no-op.
        b.remove(ba);
        assert_eq!(a.pose(ba).w_axis.y, 4.0);

        // Interleave stepping across both roots and all nested layers.
        for _ in 0..18 {
            a.step(1. / 60., Vec2::ZERO, 0.);
            b1.step(1. / 60., Vec2::ZERO, 0.);
            a2.step(1. / 60., Vec2::ZERO, 0.);
            b.step(1. / 60., Vec2::ZERO, 0.);
            a1.step(1. / 60., Vec2::ZERO, 0.);
        }

        let ya = a.pose(ba).w_axis.y;
        let ya1 = a1.pose(ba1).w_axis.y;
        let ya2 = a2.pose(ba2).w_axis.y;
        let yb = b.pose(bb).w_axis.y;
        let yb1 = b1.pose(bb1).w_axis.y;

        assert_eq!(ya1, 4.0);
        assert_eq!(yb1, 4.0);
        assert!(ya2 < ya && ya < yb && yb < 4.0, "{ya2} < {ya} < {yb} < 4.0");

        // Stepping only b must leave a's layers frozen.
        for _ in 0..10 {
            b.step(1. / 60., Vec2::ZERO, 0.);
        }
        assert_eq!(a.pose(ba).w_axis.y, ya);
        assert_eq!(a2.pose(ba2).w_axis.y, ya2);
        assert!(b.pose(bb).w_axis.y < yb);

        // Drop all handles to root a; root b and its layers remain intact.
        drop(a1);
        drop(a2);
        drop(a);

        let yb_before = b.pose(bb).w_axis.y;
        assert!(b.impulse(bb, push, Vec3::new(0., yb_before, -2.)));
        for _ in 0..8 {
            b.step(1. / 60., Vec2::ZERO, 0.);
        }
        let pose_b = b.pose(bb);
        assert!(pose_b.w_axis.x > 0.05 && pose_b.w_axis.y < yb_before);

        // Dropping a layer handle keeps that layer alive inside its root bundle.
        drop(b1);
        let b1_again = b.layer(1);
        assert_eq!(b1_again.pose(bb1).w_axis.y, 4.0);
        // A new layer on b can still be lazily initialized after a was dropped.
        let b2 = b.layer(2);
        let bb2 = b2.cuboid(origin, Vec3::splat(0.2), true);
        assert!(!b.impulse(bb2, push, origin));
        for _ in 0..10 {
            b2.step(1. / 60., Vec2::ZERO, 0.);
        }
        assert!(b2.pose(bb2).w_axis.y < 4.0);
    }

    #[test]
    #[should_panic(expected = "Invalid dream layer")]
    fn invalid_layer_depth_panics() {
        let sim = Physics::new();
        sim.layer(3).gravity(1.0);
    }

    #[test]
    #[should_panic(expected = "Invalid dream layer")]
    fn negative_layer_depth_panics() {
        let sim = Physics::new();
        sim.layer(-1).gravity(1.0);
    }

    #[test]
    #[should_panic(expected = "stale Jolt handle")]
    fn foreign_world_handle_pose_panics_as_stale() {
        let a = Physics::new();
        let b = Physics::new();
        let id_a = a.cuboid(Vec3::new(0., 2., 0.), Vec3::splat(0.2), true);
        let _id_b = b.cuboid(Vec3::new(0., 2., 0.), Vec3::splat(0.2), true);
        let _ = b.pose(id_a);
    }

    #[test]
    fn two_games_on_same_thread_stay_isolated_and_survive_dropping_one() {
        use crate::game::Game;
        use dream_layers::Depth;

        let mut g1 = Game::new(613998).unwrap();
        let mut g2 = Game::new(1737324).unwrap();
        g1.enable_frame();
        g2.enable_frame();
        g1.start();
        g2.start();

        // Descend g1 into Platform while g2 stays in Hotel.
        let host1 = g1.people[0].pos;
        g1.camera.p = host1 + Vec2::new(0., 1.96);
        g1.camera.yaw = 0.;
        g1.camera.pitch = -0.36;
        g1.enter_dream().unwrap();
        assert_eq!(g1.set.depth, Depth::Platform);
        assert_eq!(g2.set.depth, Depth::Hotel);

        // Tip a stand in g2 and interleave stepping both games.
        let stand_pos = g2.world.stands[0].prop.at();
        assert!(g2.world.tip(stand_pos, Some(Vec2::X), 1.0));
        for _ in 0..30 {
            g1.tick();
            g2.tick();
        }
        let g2_stand_y = g2.world.stands[0].pose.y_axis.y;
        assert!(g2_stand_y < 0.99, "g2 stand should topple: {g2_stand_y}");

        // Drop g1 (tearing down both its Hotel and Platform Jolt layers);
        // g2 must keep simulating and descend/wake cleanly.
        drop(g1);

        for _ in 0..30 {
            g2.tick();
        }
        assert!(g2.world.stands[0].pose.y_axis.y < g2_stand_y);

        let host2 = g2.people[0].pos;
        g2.camera.p = host2 + Vec2::new(0., 1.96);
        g2.camera.yaw = 0.;
        g2.camera.pitch = -0.36;
        g2.enter_dream().unwrap();
        assert_eq!(g2.set.depth, Depth::Platform);
        for _ in 0..15 {
            g2.tick();
        }
        g2.wake().unwrap();
        assert_eq!(g2.set.depth, Depth::Hotel);
        for _ in 0..15 {
            g2.tick();
        }
    }

    #[test]
    fn concurrent_physics_roots_and_games_across_threads() {
        use crate::game::Game;

        // 1) Multi-threaded Physics roots + nested layers + runtime retain/release churn.
        let n_threads = 4;
        let barrier = Arc::new(Barrier::new(n_threads));
        let mut handles = Vec::with_capacity(n_threads);
        for t in 0..n_threads {
            let barrier = barrier.clone();
            handles.push(std::thread::spawn(move || {
                barrier.wait();
                for round in 0..3 {
                    let sim = Physics::new();
                    let sub = sim.layer(1);
                    let g = 0.5 + 0.5 * (t as f32);
                    sim.gravity(g);
                    sub.gravity(0.0);

                    let start = Vec3::new(0., 3.5, -2.);
                    let id = sim.cuboid(start, Vec3::splat(0.25), true);
                    let sub_id = sub.cuboid(start, Vec3::splat(0.25), true);
                    let toppled = sim.tip(Vec2::new(1.5, -1.5), Vec2::X);
                    assert!(toppled >= 0);

                    for _ in 0..24 {
                        sim.step(1. / 60., Vec2::ZERO, 0.);
                        sub.step(1. / 60., Vec2::ZERO, 0.);
                    }
                    let y = sim.pose(id).w_axis.y;
                    let sub_y = sub.pose(sub_id).w_axis.y;
                    let topple_pose = sim.pose(toppled);
                    let child = sim.detach(
                        toppled,
                        topple_pose.w_axis.truncate() + Vec3::Y * 0.5,
                        0.03,
                        0.15,
                    );
                    assert!(child >= 0);
                    sim.step(1. / 60., Vec2::ZERO, 0.);
                    assert!(sim.pose(child).w_axis.is_finite());
                    assert!(
                        y < 3.45 && sub_y == 3.5,
                        "t={t} r={round}: y={y} sub={sub_y}"
                    );
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }

        // 2) Two full Game instances stepping concurrently on separate threads.
        let game_barrier = Arc::new(Barrier::new(2));
        let mut game_handles = Vec::with_capacity(2);
        for seed in [613998_u32, 1737324_u32] {
            let barrier = game_barrier.clone();
            game_handles.push(std::thread::spawn(move || {
                barrier.wait();
                let mut g = Game::new(seed).unwrap();
                g.enable_frame();
                g.start();
                for _ in 0..20 {
                    g.tick();
                }
                let host = g.people[0].pos;
                g.camera.p = host + Vec2::new(0., 1.96);
                g.camera.yaw = 0.;
                g.camera.pitch = -0.36;
                g.enter_dream().unwrap();
                for _ in 0..10 {
                    g.tick();
                }
                g.wake().unwrap();
                for _ in 0..10 {
                    g.tick();
                }
                g.time()
            }));
        }
        for h in game_handles {
            assert!(h.join().unwrap() > 0.3);
        }
    }

    #[test]
    fn legacy_c_abi_preserves_swift_semantics_and_coexists_with_handles() {
        struct Shutdown;
        impl Drop for Shutdown {
            fn drop(&mut self) {
                unsafe { vows_shutdown() }
            }
        }
        let _cleanup = Shutdown;
        unsafe {
            let mut pose = [0.0_f32; 7];
            vows_reset();
            // Repeated reset without shutdown invalidates prior legacy handles.
            let b_pre_reset = vows_box(0., 2., -2., 0.1, 0.1, 0.1, 1);
            assert!(b_pre_reset >= 0);
            vows_reset();
            assert_eq!(vows_pose(b_pre_reset, pose.as_mut_ptr()), 0);
            let b0 = vows_box(0., 3., -2., 0.1, 0.1, 0.1, 1);
            assert!(b0 >= 0);
            assert_ne!(b0, b_pre_reset);

            // Break off a moving candle through the old ABI.
            let holder = vows_topple(5., 2., 1., 0.);
            assert!(holder >= 0);
            let wax = vows_detach(holder, 5., 1.1, 2., 0.04, 0.1);
            assert!(wax >= 0 && wax != holder);
            vows_remove(holder);
            assert_eq!(vows_pose(wax, pose.as_mut_ptr()), 1);
            vows_remove(wax);
            assert_eq!(vows_detach(holder, 5., 1.1, 2., 0.04, 0.1), -1);

            // Coexist with an isolated handle world while legacy is active.
            let isolated = Physics::new();
            let iso_id = isolated.cuboid(Vec3::new(0., 3., -2.), Vec3::splat(0.2), true);
            assert!(!isolated.impulse(b0, Vec3::X * 10., Vec3::new(0., 3., -2.)));
            assert_eq!(vows_impulse(iso_id, 10., 0., 0., 0., 3., -2.), 0);

            assert_eq!(vows_layer(1), 1);
            assert_eq!(vows_pose(b0, pose.as_mut_ptr()), 0);
            vows_gravity(0.);
            let b1 = vows_box(0., 5., -2., 0.1, 0.1, 0.1, 1);
            assert!(b1 >= 0);
            for _ in 0..10 {
                vows_step(1. / 60., 0., 0., 0.);
            }
            assert_eq!(vows_pose(b1, pose.as_mut_ptr()), 1);
            assert_eq!(pose[1], 5.);

            assert_eq!(vows_layer(0), 1);
            for _ in 0..10 {
                vows_step(1. / 60., 0., 0., 0.);
            }
            assert_eq!(vows_pose(b0, pose.as_mut_ptr()), 1);
            assert!(pose[1] < 2.95);
            assert_eq!(vows_layer(3), 0);

            vows_remove(b0);
            assert_eq!(vows_pose(b0, pose.as_mut_ptr()), 0);

            // Shutting down legacy must not tear down Jolt while `isolated` is live.
            vows_shutdown();
            assert_eq!(vows_layer(0), 0);
            assert_eq!(vows_box(0., 1., 0., 0.1, 0.1, 0.1, 1), -1);

            for _ in 0..10 {
                isolated.step(1. / 60., Vec2::ZERO, 0.);
            }
            assert!(isolated.pose(iso_id).w_axis.y < 2.95);

            // check.sh also runs this test in isolation so the last runtime
            // lease is released here even on parallel builders.
            drop(isolated);
            vows_reset();
            let fresh = vows_box(0., 2., 0., 0.1, 0.1, 0.1, 1);
            assert!(fresh >= 0);
            assert_eq!(vows_pose(fresh, pose.as_mut_ptr()), 1);
        }
    }

    #[test]
    fn null_handles_never_route_to_an_active_world() {
        let w = std::ptr::null_mut();
        unsafe {
            let mut pose = [0.; 7];
            assert_eq!(vows_world_box(w, 1., 2., 3., 1., 1., 1., 1), -1);
            assert_eq!(vows_world_cylinder(w, 1., 2., 3., 0.5, 1.), -1);
            let p7 = [0., 1., 0., 0., 0., 0., 1.];
            let v6 = [0.; 6];
            let pts = [0., 0., 0., 0.2, 0., 0., 0., 0.2, 0., 0., 0., 0.2];
            let mut out_mass = 0.;
            assert_eq!(
                vows_world_hull(
                    w,
                    pts.as_ptr(),
                    4,
                    0.01,
                    p7.as_ptr(),
                    v6.as_ptr(),
                    1.,
                    900.,
                    0.12,
                    18.,
                    0.5,
                    0.2,
                    0.05,
                    0.08,
                    &mut out_mass
                ),
                -1
            );
            assert_eq!(
                vows_world_sphere(w, 0.1, p7.as_ptr(), v6.as_ptr(), 1., 0.5, 0.2, 0.05, 0.08),
                -1
            );
            assert_eq!(vows_world_topple(w, 1., 2., 3., 4.), -1);
            assert_eq!(vows_world_detach(w, 0, 1., 2., 3., 0.1, 0.1), -1);
            assert_eq!(vows_world_impulse(w, 0, 1., 2., 3., 4., 5., 6.), 0);
            assert_eq!(vows_world_pose(w, 0, pose.as_mut_ptr()), 0);
            vows_world_remove(w, 0);
            vows_world_gravity(w, 0.);
            vows_world_step(w, 1. / 60., 0., 0., 0.);
            vows_world_destroy(w);
        }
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
        let err = evaluate("while(true){}".into()).unwrap_err().to_string();
        assert!(err.contains("interrupted"), "{err}");
        assert!(evaluate("std.open('file')".into()).is_err());
        assert!(
            evaluate("Atomics.wait(new Int32Array(new SharedArrayBuffer(4)),0,0,5000)".into())
                .is_err()
        );
    }

    #[test]
    fn quickjs_budget_ignores_wall_preemption_and_stops_runaway_cpu() {
        unsafe extern "C" fn stall_loader(
            _: *const c_void,
            _: u32,
            _: i32,
            out_len: *mut usize,
        ) -> *const c_char {
            // Simulate 150 ms of OS preemption with negligible thread CPU work.
            std::thread::sleep(std::time::Duration::from_millis(150));
            static PAYLOAD: &[u8] = b"1\0";
            unsafe {
                *out_len = 1;
            }
            PAYLOAD.as_ptr().cast::<c_char>()
        }
        let lib_src =
            CString::new("const load=__vowsLoadMotion; globalThis.pause=()=>load(0,0);").unwrap();
        let mut lib = vec![0_u8; 4096];
        let lib_len = unsafe {
            vows_compile_library(
                lib_src.as_ptr(),
                lib_src.as_bytes().len(),
                lib.as_mut_ptr(),
                lib.len(),
            )
        };
        assert!(lib_len > 0 && lib_len <= lib.len());
        let snap = CString::new(";").unwrap();
        // Loop past JS_INTERRUPT_COUNTER_INIT (10_000) after the pause so the
        // interrupt handler runs once wall time exceeds the old 100 ms limit.
        let script =
            CString::new("pause(); let s=0; for(let i=0;i<25000;i++) s+=i; 'ok'").unwrap();
        let mut out = vec![0_u8; 64];
        let n = unsafe {
            dream_eval(
                script.as_ptr(),
                script.as_bytes().len(),
                out.as_mut_ptr(),
                out.len(),
                lib.as_ptr(),
                lib_len,
                snap.as_ptr(),
                snap.as_bytes().len(),
                Some(stall_loader),
                std::ptr::null(),
                0,
            )
        };
        assert_eq!(n, 2, "fast rule interrupted after wall-clock stall");
        assert_eq!(&out[..2], b"ok");
    }
}
