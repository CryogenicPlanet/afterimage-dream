use crate::{
    data::xz,
    geometry::*,
    wardrobe::{CAST, Held, Motion, Performance, Pose},
};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec2, Vec3, vec2, vec3};

#[derive(Clone, Copy)]
pub struct Camera {
    pub p: Vec2,
    pub eye: f32,
    pub pitch: f32,
    pub yaw: f32,
    pub roll: f32,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            p: vec2(0., 7.5),
            eye: 1.63,
            pitch: -0.06,
            yaw: 0.,
            roll: 0.,
        }
    }
}
impl Camera {
    pub(crate) fn lens(self) -> Mat4 {
        let facing = Quat::from_rotation_y(self.yaw)
            * Quat::from_rotation_x(self.pitch)
            * Quat::from_rotation_z(self.roll);
        Mat4::from_rotation_translation(facing, xz(self.p, self.eye))
    }

    /// A 59° vertical lens with a small margin at the edge of the frame.
    /// Use the optical axis of the actual camera, including jumps and roll.
    pub fn frames(self, point: Vec3) -> bool {
        let clip = self.matrix(1, 1) * point.extend(1.);
        clip.w > 0.05 && clip.y.abs() < clip.w * 0.96 && clip.x.abs() < clip.w
    }
    pub fn matrix(self, w: u32, h: u32) -> Mat4 {
        let projection =
            Mat4::perspective_rh(59_f32.to_radians(), w as f32 / h as f32, 0.05, 1440.);
        projection * self.lens().inverse()
    }
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub struct LightPoint {
    pub pos: [f32; 4],
    pub rgba: [f32; 4],
}
impl LightPoint {
    pub fn new(p: Vec3, c: Vec3, diameter: f32) -> Self {
        Self {
            pos: p.extend(1.).to_array(),
            rgba: c.extend(diameter).to_array(),
        }
    }
}

#[derive(Clone)]
pub struct Lamp {
    pub at: Vec3,
    pub intensity: Vec3,
    pub axis: Vec3,
    pub radius: f32,
    pub core: f32,
    /// A flame stays lit when the power is cut.
    pub flame: bool,
}
use std::borrow::Cow;
// Background performances may be rooted on surfaces with their own gravity.
// Their palettes use the same authored wardrobe as the people in the room.
pub const VISITORS: usize = 24;
#[derive(Clone, Copy)]
pub struct Visitor {
    pub frame: Mat4,
    pub motion: Motion,
}
pub struct View<'a> {
    pub flux: crate::construction::Optics,
    pub bend: dream_scenery::vista::Bend,
    pub climbing: bool,
    pub reflection_y: f32,
    pub venue: Cow<'a, crate::hotel::Hotel>,
    pub environment: Cow<'a, crate::environment::Environment>,
    pub present: [bool; CAST],
    pub depth: dream_layers::Depth,
    pub scene_id: u32,
    pub room_style: Option<dream_layers::SceneStyle>,
    pub lamp: bool,
    pub transition: f32,
    pub transition_from: Option<u32>,
    pub returning: bool,
    pub camera: Camera,
    pub zoom: f32,
    /// Actual optical magnification, independent of camera and print framing.
    pub lens_power: f32,
    pub preferred_mirror: Option<Vec2>,
    pub lens_focus: f32,
    pub time: f32,
    pub revision: u64,
    pub foreground: Batch,
    /// Apparent optical endpoint and whether the beam found a surface.
    pub beam_target: Option<(Vec3, bool)>,
    pub(crate) shafts: [Option<(Vec3, Vec3, crate::equipment::Beam)>; 2],
    pub hand: Option<(&'a crate::equipment::Equipment, f32, f32)>,
    pub cast: [Motion; CAST],
    pub visitors: Vec<Visitor>,
    /// The body behind the camera.
    pub wearer: Option<crate::wardrobe::wearer::Wearer>,
    pub show: Performance,
    pub dark: bool,
    pub snow: f32,
    pub frost: [crate::precipitation::reach::Front; 2],
    pub traces: Option<Box<crate::game::traces::Sheet>>,
    pub rain: f32,
    pub storm: crate::precipitation::storm::StormFrame,
    pub disturbance: Option<Cow<'a, [[f32; 4]]>>,
    #[cfg(test)]
    pub wakes: [[f32; 4]; 6],
    pub gravity: f32,
    pub basin: Option<Cow<'a, [[u8; 4]]>>,
    pub flow: f32,
    /// Water at large, with the share of a tick since its last beat.
    pub liquid: Option<(Cow<'a, crate::liquid::Liquid>, f32)>,
    pub fire: Option<Vec3>,
    pub radiance: (glam::Vec4, Vec3),
    pub flash: f32,
    pub tension: f32,
    pub points: Vec<LightPoint>,
}

impl View<'_> {
    /// Lightweight clone for multi-frame darkroom aperture accumulation:
    /// borrows heavy venue/environment data while cloning only transient lists.
    pub fn borrow(&self) -> View<'_> {
        View {
            venue: Cow::Borrowed(self.venue.as_ref()),
            environment: Cow::Borrowed(self.environment.as_ref()),
            disturbance: self.disturbance.as_deref().map(Cow::Borrowed),
            traces: self.traces.clone(),
            basin: self.basin.as_deref().map(Cow::Borrowed),
            liquid: self.liquid.as_ref().map(|(l, f)| (Cow::Borrowed(l.as_ref()), *f)),
            foreground: self.foreground.clone(),
            visitors: self.visitors.clone(),
            points: self.points.clone(),
            ..*self
        }
    }

    /// The display borrows the set every tick. An exposure has to survive
    /// queued changes that can replace the whole set on that same tick.
    pub fn freeze(self) -> View<'static> {
        View {
            flux: Default::default(),
            transition: 0.,
            transition_from: None,
            hand: None,
            lens_power: 1.,
            beam_target: None,
            venue: Cow::Owned(self.venue.into_owned()),
            environment: Cow::Owned(self.environment.into_owned()),
            disturbance: self.disturbance.map(|m| Cow::Owned(m.into_owned())),
            basin: self.basin.map(|m| Cow::Owned(m.into_owned())),
            liquid: self.liquid.map(|(l, f)| (Cow::Owned(l.into_owned()), f)),
            ..self
        }
    }
    pub fn accessorize(&mut self, id: usize, pose: &Pose, seams: &crate::fire::Seams) {
        let outfit = &mut self.foreground;
        let m = self.cast[id];
        let actor_time = m.clock(self.time);
        if m.burning() {
            crate::fire::jacket(outfit, &mut self.points, actor_time, id, pose, m, seams);
        }
        // Anchor the decal to the fallen body's actual long axis. Lower
        // it so it cannot paint over the hands at contact.
        let down = (m.collapse / 0.68).clamp(0., 1.);
        let y = 0.039f32.max(m.floor + 0.006);
        let ground = crate::wardrobe::footing(m.pos).max(m.floor) + 0.003;
        let center = xz(m.pos, y + (ground - y) * down);
        let shadow = if let Some(body) = m.strike_centers() {
            // Let the distant penumbra follow the body only as weight
            // transfers from the shoes. Contact darkening hugs each limb.
            let axis = body[4] - body[0];
            let yaw = axis.x.atan2(axis.z);
            let near = |p: Vec3| (1. - (p.y - ground - 0.14) / 0.36).clamp(0., 1.);
            for (p, w, d) in [
                (body[1], 0.65, 0.76),
                (body[2], 0.56, 0.54),
                (body[4], 0.76, 0.81),
                (body[5], 0.32, 0.42),
                (pose.palms[0], 0.19, 0.29),
                (pose.palms[1], 0.19, 0.29),
            ] {
                let alpha = near(p) * 0.67;
                if alpha > 0.01 {
                    outfit.put(
                        Shape::Plane,
                        at(p.with_y(ground), yaw) * Mat4::from_scale(vec3(w, 1., d)),
                        SHADOW.alpha(alpha),
                    );
                }
            }
            at(
                center.lerp(body[2].with_y(center.y), near(body[2]).sqrt()),
                yaw,
            )
        } else {
            at(center, m.yaw) * Mat4::from_translation(vec3(0., 0., -0.1 - 0.31 * down))
        };
        outfit.put(
            Shape::Plane,
            shadow
                * transform(
                    Vec3::ZERO,
                    vec3(1.44, 1., 1.88 + 0.94 * down),
                    Quat::IDENTITY,
                ),
            SHADOW,
        );
        if id == 0 {
            bridal_jewellery(outfit, pose);
        }
        if id == 1 || id == 5 {
            let pin = pose.bones[4] * at(vec3(0.102, 1.387, 0.145), 0.);
            outfit.boutonniere(pin, id);
        }
        let Some((kind, base)) = pose.held else {
            return;
        };
        let block = |outfit: &mut Batch, p: Vec3, d: Vec3, m: Paint| {
            outfit.put(
                Shape::Block,
                base * Mat4::from_translation(p) * Mat4::from_scale(d),
                m,
            )
        };
        let disc = |outfit: &mut Batch, p: Vec3, r: f32, h: f32, m: Paint| {
            outfit.put(
                Shape::Cylinder,
                base * Mat4::from_translation(p) * Mat4::from_scale(vec3(r, h, r)),
                m,
            )
        };
        let black = Paint::new(0x151321, 0.33, 0.21, 0., 0.);
        match kind {
            Held::Bouquet => {
                let green = Paint::plain(0x3f6548);
                disc(outfit, Vec3::ZERO, 0.028, 0.266, green);
                for j in 0..12 {
                    let p = radial(j as f32 * 2.4) * 0.086;
                    outfit.rod(
                        base.transform_point3(vec3(0., 0.01, 0.)),
                        base.transform_point3(p + Vec3::Y * 0.15),
                        0.004,
                        green,
                    );
                }
                disc(outfit, Vec3::Y * 0.025, 0.032, 0.12, IVORY);
                for y in [-0.039, 0.087] {
                    disc(outfit, Vec3::Y * y, 0.033, 0.009, GOLD);
                }
                outfit.flowers(
                    base * Mat4::from_translation(Vec3::Y * 0.126),
                    0.137,
                    49,
                    21,
                );
                // The ties stay on the stem as the wrist turns, but the
                // two satin tails hang under their knots.
                let down = base.inverse().transform_vector3(Vec3::NEG_Y).normalize();
                let hang = Quat::from_rotation_arc(Vec3::NEG_Y, down);
                let size = vec3(0.022, 0.237, 0.009);
                for side in [-1., 1.] {
                    let knot = vec3(side * 0.034, -0.0195, -0.009);
                    let mid = knot + down * (0.5 * size.y);
                    outfit.put(Shape::Block, base * transform(mid, size, hang), IVORY);
                }
            }
            Held::Camera => {
                outfit.asset(
                    "rangefinder",
                    9,
                    base * Mat4::from_translation(-Vec3::Y * 0.047),
                );
                // Narrow leather strap suspended from the shoulders and
                // falling to the actual lugs on this frame's camera.
                let leather = Paint::new(0x492725, 0.64, 0.14, 0., 0.);
                for side in [-1., 1.] {
                    let neck = pose.bones[4].transform_point3(vec3(side * 0.083, 1.414, 0.019));
                    let lug = base.transform_point3(vec3(side * 0.079, 0.017, 0.));
                    let guide = pose.bones[4].transform_point3(vec3(side * 0.127, 1.353, 0.179));
                    let mut last = neck;
                    for k in 1..=12 {
                        let t = k as f32 / 12.;
                        let arc = neck.lerp(guide, t).lerp(guide.lerp(lug, t), t);
                        let p = arc + vec3(0., 0., 0.048 * (std::f32::consts::PI * t).sin());
                        outfit.rod(last, p, 0.004, leather);
                        last = p;
                    }
                }
            }
            Held::Flute => {
                outfit.put(
                    Shape::Flute(false),
                    base,
                    Paint::new(0xc0d0ee, 0.071, 0.71, 0.02, 12.).alpha(0.41),
                );
                outfit.put(
                    Shape::Flute(true),
                    base,
                    Paint::new(0xe89433, 0.16, 0.24, 0.042, 12.).alpha(0.76),
                );
                for y in [0.17, -0.061] {
                    disc(
                        outfit,
                        Vec3::Y * y,
                        if y > 0. { 0.024 } else { 0.031 },
                        0.0007,
                        IVORY.alpha(0.48),
                    );
                }
                for j in 0..11 {
                    let off = radial(j as f32 * 1.6) * 0.016;
                    let h = 0.084 + 0.049 * (0.114 * actor_time + hash(j)).fract();
                    outfit.oval(
                        base.transform_point3(off + Vec3::Y * h),
                        Vec3::splat(0.00089),
                        IVORY,
                    );
                }
            }
            Held::Key => {
                block(outfit, Vec3::ZERO, vec3(0.132, 0.013, 0.014), GOLD);
                for x in [-0.059, -0.038] {
                    block(outfit, vec3(x, -0.009, 0.), vec3(0.012, 0.03, 0.012), GOLD);
                }
                for i in 0..16 {
                    let a = std::f32::consts::TAU * i as f32 / 16.;
                    let q = vec3(0.066 + 0.025 * a.cos(), 0.025 * a.sin(), 0.);
                    outfit.put(
                        Shape::Block,
                        base * transform(q, vec3(0.009, 0.012, 0.011), Quat::from_rotation_z(a)),
                        GOLD,
                    );
                }
            }
            Held::Recorder => {
                block(outfit, Vec3::ZERO, vec3(0.141, 0.084, 0.04), black);
                block(
                    outfit,
                    vec3(0.045, 0.019, 0.023),
                    vec3(0.015, 0.009, 0.004),
                    FIRE,
                );
            }
            Held::Print | Held::Tickets => {
                block(outfit, Vec3::ZERO, vec3(0.16, 0.103, 0.008), IVORY);
                block(
                    outfit,
                    vec3(0., 0.007, 0.005),
                    vec3(0.139, 0.075, 0.004),
                    if kind == Held::Print { GLASS } else { RUG },
                );
            }
            Held::Tray => {
                let silver = Paint::new(0xdedfe4, 0.14, 0.94, 0.02, 0.);
                let rim = Paint::new(0xd2aa68, 0.18, 0.88, 0.02, 0.);
                disc(outfit, Vec3::ZERO, 0.23, 0.010, silver);
                disc(outfit, Vec3::Y * 0.009, 0.214, 0.005, rim);
                for k in 0..4 {
                    let a = k as f32 * std::f32::consts::FRAC_PI_2 + 0.35;
                    let off = radial(a) * 0.095 + Vec3::Y * 0.072;
                    let flute_mat = base * Mat4::from_translation(off);
                    outfit.put(
                        Shape::Flute(false),
                        flute_mat,
                        Paint::new(0xc0d0ee, 0.071, 0.71, 0.02, 12.).alpha(0.41),
                    );
                    outfit.put(
                        Shape::Flute(true),
                        flute_mat,
                        Paint::new(0xe89433, 0.16, 0.24, 0.042, 12.).alpha(0.76),
                    );
                }
            }
        }
    }
}

// The comb, ear drops and necklace are fitted to Mira’s bind pose. Keeping
// three attachment points means she can turn her head independently of her chest.
fn bridal_jewellery(outfit: &mut Batch, pose: &Pose) {
    let pearl = Paint::new(0xfde2ca, 0.21, 0.22, 0.105, 9.);
    let silver = Paint::new(0xc09666, 0.17, 0.88, 0.025, 0.);
    let stone = Paint::new(0xc9edf1, 0.12, 0.43, 0.17, 9.);
    let head = pose.bones[26];
    let drop = |outfit: &mut Batch, m: Mat4, size: Vec3, finish| {
        outfit.put(Shape::Gem, m * Mat4::from_scale(size), finish);
    };
    let arc = |a: f32| {
        head * at(
            vec3(
                0.089 * a.sin(),
                1.647 + 0.017 * a.cos(),
                0.04 + 0.103 * a.cos(),
            ),
            a,
        )
    };
    let mut last = arc(-1.49);
    for j in -24i32..=24 {
        let a = j as f32 * 0.061;
        let m = arc(a);
        let center = m.w_axis.truncate();
        outfit.rod(last.w_axis.truncate(), center, 0.0016, silver);
        if j % 4 == 0 {
            let span = if j == 0 {
                0.024
            } else {
                0.012 + 0.007 * a.cos()
            };
            let tip = m * at(vec3(0., span, -0.004), 0.);
            outfit.rod(center, tip.w_axis.truncate(), 0.001, silver);
            drop(
                outfit,
                tip,
                vec3(0.0032, 0.0053, 0.0032),
                if j == 0 { stone } else { pearl },
            );
            for s in [-1., 1.] {
                let sprig = m * Mat4::from_rotation_translation(
                    Quat::from_rotation_z(-0.75 * s),
                    vec3(s * 0.005, span * 0.52, -0.001),
                );
                drop(outfit, sprig, vec3(0.0027, 0.0063, 0.0019), stone);
            }
        }
        drop(
            outfit,
            m,
            Vec3::splat(0.0031),
            if j % 2 == 0 { pearl } else { silver },
        );
        last = m;
    }
    for side in [-1., 1.] {
        let ear = head * at(vec3(side * 0.081, 1.548, 0.057), side * 0.88);
        let p = ear.w_axis.truncate();
        drop(outfit, ear, Vec3::splat(0.0048), pearl);
        let tip = p - Vec3::Y * 0.028;
        outfit.rod(p, tip, 0.0012, silver);
        drop(outfit, at(tip, 0.), vec3(0.0055, 0.0098, 0.0055), stone);
        let mut previous = None;
        for j in 0..=25 {
            let a = (j as f32 / 25.) * 1.759;
            let p = vec3(
                side * 0.077 * a.sin(),
                1.422 - 0.025 * a.cos(),
                0.006 + 0.088 * a.cos(),
            );
            let mat = pose.bones[4] * at(p, a);
            let center = mat.w_axis.truncate();
            if let Some(pt) = previous {
                outfit.rod(pt, center, 0.0013, silver);
            }
            if side > 0. || j > 0 {
                drop(outfit, mat, Vec3::splat(0.00317), pearl);
            }
            previous = Some(center);
        }
    }
    drop(
        outfit,
        pose.bones[4] * at(vec3(0., 1.386, 0.099), 0.),
        vec3(0.0071, 0.0122, 0.005),
        stone,
    );
}
