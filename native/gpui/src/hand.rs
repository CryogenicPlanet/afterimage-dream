//! First-person tools. All solid meshes are built once in grip space.
//! Only their poses and the short-lived light and mist change each frame.
mod action;
pub(crate) use action::{Action, draw_brass};
mod brace;
mod extinguisher;
mod fittings;
mod form;
pub(crate) use fittings::{fit as finish_design, socket};
mod glove;
mod hammer;
mod lantern;
mod pistol;
pub(crate) mod report;

use crate::{
    equipment::Tool,
    geometry::{Batch, Paint, Shape, hash, transform},
};
pub(crate) use brace::{Brace, Handle};
use form::Model;
use glam::{EulerRot, Mat4, Quat, Vec3, vec3};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

// Shared with HELD in hotel.wgsl. Hands belong only to the player's lens.
pub(crate) const HELD: [f32; 4] = [0., 0., 0., -7.];

pub fn custom(b: &mut Batch, pose: Mat4) {
    SLEEVE.with(|m| m.draw(b, pose));
    SOCKET.with(|m| m.draw(b, pose));
}

thread_local! {
    static SOCKET:Model={
        use form::*;
        let mut m=Form::default();
        glove::fit(&mut m,false);
        m.turn(WOOD,Vec3::ZERO,Vec3::Y,&[(-74.,0.01),(-72.,19.),(-63.,21.),(-38.,18.),(47.,17.),(60.,19.),(63.,0.01)]);
        for (y,r,w) in [(-69.,21.,5.),(-58.,19.,2.),(49.,18.,3.),(57.,20.,6.),(80.,26.,8.)] {
            m.collar(BRASS,Vec3::Y*y,Vec3::Y,r,w);
        }
        m.turn(STEEL,Vec3::ZERO,Vec3::Y,&[(56.,0.01),(56.,19.),(64.,21.),(80.,25.),(80.,0.01)]);
        m.finish()
    };
    static SLEEVE:Model=glove::sleeve(370.);
    static PISTOL:Model=pistol::build();
    static CYLINDER:Model=pistol::cylinder();
    static SPUR:Model=pistol::hammer();
    static LANTERN:Model=lantern::build(false);
    static LIT:Model=lantern::build(true);
    static FLAME:Model=lantern::flame();
    static TANK:Model=extinguisher::build();
    static LEVER:Model=extinguisher::lever();
    static HAMMER:Model=hammer::build();
}

struct Grip {
    pose: Mat4,
    wrist: Quat,
    active: bool,
    age: f32,
}
impl Grip {
    fn outlet(&self, tool: Tool) -> Mat4 {
        let tip = match tool {
            Tool::Pistol => pistol::MUZZLE,
            Tool::Lantern => lantern::WICK,
            _ => Vec3::ZERO,
        };
        self.pose * Mat4::from_translation(tip * 0.001)
    }
}

pub(crate) fn pistol_outlet(
    lens: Mat4,
    clock: f32,
    stride: f32,
    movement: f32,
    held: &crate::equipment::Equipment,
) -> Mat4 {
    grip(lens, Tool::Pistol, clock, stride, movement, held).outlet(Tool::Pistol)
}

fn grip(
    lens: Mat4,
    tool: Tool,
    clock: f32,
    stride: f32,
    movement: f32,
    held: &crate::equipment::Equipment,
) -> Grip {
    let recoil = held.recoil;
    let active = match tool {
        Tool::Extinguisher => recoil > 0.,
        _ => held.active,
    };
    let age = if held.report.emission(0).is_some() {
        held.report.age()
    } else {
        1.
    };
    let (mut hand, mut yaw, mut pitch, mut roll) = match tool {
        Tool::Pistol => (report::GRIP, 0., 0., report::ROLL),
        Tool::Lantern => (vec3(0.174, -0.115, -0.415), 0.32, 0., -0.055),
        Tool::Extinguisher => (vec3(0.167, -0.117, -0.410), 0., 0., -0.026),
        Tool::Hammer => (vec3(0.149, -0.142, -0.427), 0.082, -0.042, -0.051),
    };
    let step = movement * stride.sin();
    let lift = movement * (2. * stride).sin();
    hand.x += step * 0.009;
    hand.y += 0.0028 * (clock * 1.65).sin() + lift * 0.006;
    roll -= 0.022 * step;
    pitch += 0.006 * lift;
    // Converge on a point on the optical axis at normal interaction range.
    // Compensate for the offset from the grip to the bore as the hand rolls.
    let aim = |tip: Vec3| {
        let origin = hand + Quat::from_rotation_z(roll) * Vec3::Y * (0.001 * tip.y);
        let d = origin + Vec3::Z * 1.65;
        (d.x.atan2(d.z), (-d.y).atan2(d.x.hypot(d.z)))
    };
    let t = 1. - recoil.clamp(0., 1.);
    let mut wrist = Quat::IDENTITY;
    match tool {
        Tool::Pistol => {
            (yaw, pitch) = aim(pistol::MUZZLE);
            let action = report::Stroke::new(age);
            pitch += action.lift * 0.485;
            yaw -= action.lift * 0.058;
            hand += vec3(0.009, 0.016, 0.048) * action.thrust;
            hand.y += 0.008 * action.lift;
            roll -= 0.16 * action.lift;
            wrist = Quat::from_rotation_x(-0.35 * action.lift);
        }
        Tool::Hammer => {
            let strike = (PI * t.powf(0.68)).sin().max(0.).powi(3);
            pitch += 0.17 * (TAU * t).sin() - 0.83 * strike;
            yaw += 0.14 * strike;
            roll += 0.47 * strike;
            hand += vec3(0.002, 0.066, -0.094) * strike;
            wrist = Quat::from_rotation_x(0.96 * strike);
        }
        Tool::Lantern => {
            roll += step * 0.044;
            pitch += 0.019 * (clock * 2.4).sin();
        }
        Tool::Extinguisher => {
            (yaw, pitch) = aim(extinguisher::NOZZLE);
            pitch += 0.013;
            if active {
                pitch += 0.006 * (clock * 24.).sin();
                hand.z += 0.009;
            }
        }
    }
    let pose = lens
        * Mat4::from_rotation_translation(Quat::from_euler(EulerRot::YXZ, yaw, pitch, roll), hand);
    Grip {
        pose,
        wrist,
        active,
        age,
    }
}

pub fn draw(
    batch: &mut Batch,
    lens: Mat4,
    tool: Tool,
    clock: f32,
    stride: f32,
    movement: f32,
    held: &crate::equipment::Equipment,
) -> Mat4 {
    let held_pose = grip(lens, tool, clock, stride, movement, held);
    let outlet = held_pose.outlet(tool);
    let Grip {
        pose,
        wrist,
        active,
        age,
    } = held_pose;
    // Counter-rotate around the actual cuff. The hammer can follow through
    // without kicking the forearm above the wrist and into the field of view.
    let sleeve = pose * Mat4::from_rotation_translation(wrist, glove::WRIST - wrist * glove::WRIST);
    SLEEVE.with(|g| g.draw(batch, sleeve));
    match tool {
        Tool::Pistol => {
            PISTOL.with(|g| g.draw(batch, pose));
            // The cylinder advances with the return of the hammer. One
            // sixth-turn lands on the same fluting as the original pose.
            let cycle = report::ease(0.045, 0.204, age);
            let pivot = |p: Vec3, q: Quat| pose * Mat4::from_rotation_translation(q, p - q * p);
            CYLINDER.with(|g| {
                g.draw(
                    batch,
                    pivot(
                        vec3(0., 0.055, 0.),
                        Quat::from_rotation_z((cycle - 1.) * TAU / 6.),
                    ),
                )
            });
            SPUR.with(|g| {
                g.draw(
                    batch,
                    pivot(
                        vec3(0., 0.054, 0.009),
                        Quat::from_rotation_x(-0.64 * (1. - cycle)),
                    ),
                )
            });
            held.report.vent(batch, outlet, 0);
            report::cylinder(batch, pose, age);
        }
        Tool::Hammer => HAMMER.with(|g| g.draw(batch, pose)),
        Tool::Lantern => {
            let lamp = if active { &LIT } else { &LANTERN };
            lamp.with(|g| g.draw(batch, pose));
            if active {
                let breath = 1. + 0.07 * (clock * 13.).sin() + 0.035 * (clock * 21.).sin();
                let flame = outlet;
                FLAME.with(|g| g.draw(batch, flame * Mat4::from_scale(vec3(1., breath, 1.))));
                haze(
                    batch,
                    flame,
                    vec3(0., 0.024, 0.025),
                    0.145,
                    0.18,
                    0.,
                    [1.7, 0.92, 0.38, 0.43],
                );
            }
        }
        Tool::Extinguisher => {
            TANK.with(|g| g.draw(batch, pose));
            let lever = pose
                * Mat4::from_rotation_translation(
                    Quat::from_rotation_x(if active { -0.027 } else { -0.17 }),
                    vec3(0., 0.059, -0.125),
                );
            LEVER.with(|g| g.draw(batch, lever));
            if active {
                spray(batch, pose, clock);
            }
        }
    }
    outlet
}

// The hotel's ash material supplies soft edges. HDR tints feed its normal
// bloom pass, including the glint on the front sight as the muzzle rises.
fn haze(batch: &mut Batch, pose: Mat4, p: Vec3, w: f32, h: f32, angle: f32, rgba: [f32; 4]) {
    let q = Quat::from_rotation_z(angle) * Quat::from_rotation_x(FRAC_PI_2);
    batch.moving(
        Shape::Plane,
        pose * transform(p, vec3(w, 1., h), q),
        Paint(rgba, [0.6, 0., 0., 32.]),
        HELD,
    );
}

fn spray(batch: &mut Batch, pose: Mat4, clock: f32) {
    let tip = pose * Mat4::from_translation(extinguisher::NOZZLE * 0.001);
    for i in 0..137 {
        let t = (clock * (2.2 + hash(i) * 0.47) + hash(i + 147)).fract();
        let a = hash(i + 27) * TAU;
        let r = (0.018 + 0.18 * t) * hash(i + 333);
        let p = vec3(r * a.cos(), r * a.sin() - 0.067 * t * t, -1.56 * t);
        let (w, h, alpha) = if i < 65 {
            let d = 0.058 + 0.29 * t;
            (d * 1.25, d, 0.23)
        } else {
            (0.024 + t * 0.05, 0.005 + t * 0.012, 0.82)
        };
        haze(
            batch,
            tip,
            p,
            w,
            h,
            -0.43 - a.sin() * 0.41,
            [0.91, 0.97, 1.11, alpha * (1. - t)],
        );
    }
}
