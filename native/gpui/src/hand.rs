//! First-person tools. All solid meshes are built once in grip space.
//! Only their poses and the short-lived light and mist change each frame.
mod extinguisher;
mod form;
mod glove;
mod hammer;
mod lantern;
mod pistol;

use crate::{
    equipment::Tool,
    geometry::{Batch, Paint, Shape, hash, transform},
};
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
    static SLEEVE:Model=glove::sleeve();
    static PISTOL:Model=pistol::build();
    static LANTERN:Model=lantern::build(false);
    static LIT:Model=lantern::build(true);
    static FLAME:Model=lantern::flame();
    static TANK:Model=extinguisher::build();
    static LEVER:Model=extinguisher::lever();
    static HAMMER:Model=hammer::build();
}

#[allow(clippy::too_many_arguments)]
pub fn draw(
    batch: &mut Batch,
    lens: Mat4,
    tool: Tool,
    clock: f32,
    stride: f32,
    movement: f32,
    recoil: f32,
    active: bool,
) {
    let (mut hand, mut yaw, mut pitch, mut roll) = match tool {
        Tool::Pistol => (vec3(0.132, -0.139, -0.382), 0., 0., -0.075),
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
            let kick = (t * PI).sin().max(0.) * (-4.9 * t).exp() * 4.5;
            pitch += 0.305 * kick + 0.028 * (TAU * t).sin().min(0.);
            hand += vec3(0.009, 0.013, 0.039) * kick;
            roll -= 0.085 * kick;
            wrist = Quat::from_rotation_x(-0.19 * kick);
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
    // Counter-rotate around the actual cuff. The hammer can follow through
    // without kicking the forearm above the wrist and into the field of view.
    let sleeve = pose * Mat4::from_rotation_translation(wrist, glove::WRIST - wrist * glove::WRIST);
    SLEEVE.with(|g| g.draw(batch, sleeve));
    match tool {
        Tool::Pistol => {
            PISTOL.with(|g| g.draw(batch, pose));
            if t < 0.42 {
                flash(batch, pose, t);
            }
        }
        Tool::Hammer => HAMMER.with(|g| g.draw(batch, pose)),
        Tool::Lantern => {
            let lamp = if active { &LIT } else { &LANTERN };
            lamp.with(|g| g.draw(batch, pose));
            if active {
                let breath = 1. + 0.07 * (clock * 13.).sin() + 0.035 * (clock * 21.).sin();
                let flame = pose * Mat4::from_translation(lantern::WICK * 0.001);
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

fn flash(batch: &mut Batch, pose: Mat4, t: f32) {
    let tip = pose * Mat4::from_translation(pistol::MUZZLE * 0.001);
    if t < 0.21 {
        let s = 0.84 * (1. - t / 0.21).sqrt();
        let origin = vec3(0., 0., -0.035 * s);
        haze(
            batch,
            tip,
            origin,
            0.28 * s,
            0.26 * s,
            0.,
            [2.2, 1.05, 0.25, 0.70],
        );
        for i in 0..9 {
            let a = i as f32 * TAU / 9. + t * 0.77;
            let len = s * (0.028 + 0.063 * hash(25 + i));
            let p = origin + vec3(a.cos(), a.sin(), -0.76) * len * 0.66;
            haze(batch, tip, p, len * 2.2, 0.016 * s, a, [4., 1.9, 0.5, 0.83]);
        }
        haze(
            batch,
            tip,
            origin,
            0.125 * s,
            0.13 * s,
            0.,
            [4.7, 3.7, 2.2, 0.99],
        );
    }
    for i in 0..7 {
        let v = vec3(
            0.13 * (hash(i) - 0.5),
            0.12 * hash(i + 32),
            -0.35 * hash(i + 74),
        );
        let w = 0.046 + t * 0.15;
        haze(
            batch,
            tip,
            v * t,
            w,
            w * 1.26,
            0.,
            [0.76, 0.79, 0.85, (0.42 - t) * 0.21],
        );
    }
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
