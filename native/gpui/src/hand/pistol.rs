//! The hotel detective's sidearm. A scalloped cylinder, blued
//! barrel and a repeating sunrise motif cut into the frame and backstrap.
use super::{form::*, glove};
use glam::{Quat, Vec3, vec3};
use std::f32::consts::{PI, TAU};

pub(super) const MUZZLE: Vec3 = vec3(0., 68., -222.);

pub(super) fn build() -> Model {
    let mut m = Form::default();
    glove::fit(&mut m, true);

    let sections = [
        (-61., 16., 13., 19.),
        (-59., 16., 17., 23.),
        (-51., 15., 18., 24.),
        (-24., 10., 18., 22.),
        (-4., 5., 17., 20.),
        (16., 1., 16., 19.),
        (28., 1., 17., 19.),
        (37., 4., 17., 21.),
        (45., 3., 15., 20.),
        (52., 1., 13., 17.),
        (54., 0., 9., 12.),
    ];
    m.rings(WOOD, 28, sections.len(), |i, a| {
        let (y, z, w, d) = sections[i];
        vec3(a.sin() * w, y, z + a.cos() * d)
    });
    m.collar(BRASS, vec3(0., -61., 16.), Vec3::Y, 17., 4.);
    // The rear frame sweeps into the saddle below the hammer.
    let frame = [
        (-91., 10., 55., 18.),
        (-85., 13., 55., 20.),
        (-77., 13., 55., 21.),
        (-31., 13., 54., 22.),
        (-24., 17., 54., 23.),
        (-13., 17., 55., 22.),
        (3., 15., 53., 22.),
        (14., 14., 49., 20.),
        (21., 12., 43., 16.),
        (24., 9., 39., 10.),
        (24., 0.1, 39., 0.1),
    ];
    m.rings(STEEL, 24, frame.len(), |i, a| {
        let (z, w, y, h) = frame[i];
        let rise = |x: f32| x.signum() * x.abs().powf(0.51);
        vec3(rise(a.cos()) * w, y + rise(a.sin()) * h, z)
    });
    // A raised vent rib and underlug leave the front half visibly slimmer.
    let barrel = vec3(0., 68., 0.);
    m.turn(
        STEEL,
        barrel,
        Vec3::Z,
        &[
            (-222., 0.),
            (-222., 10.2),
            (-220., 12.2),
            (-215., 12.2),
            (-212., 11.4),
            (-113., 12.),
            (-104., 12.5),
            (-97., 13.5),
            (-86., 13.5),
            (-83., 11.),
        ],
    );
    m.fillet(
        STEEL,
        vec3(0., 78., -149.),
        vec3(10., 8., 135.),
        1.4,
        Quat::IDENTITY,
    );
    m.fillet(
        DARK,
        vec3(0., 54., -146.),
        vec3(14., 13., 122.),
        3.8,
        Quat::IDENTITY,
    );
    m.fillet(
        STEEL,
        vec3(0., 79., -51.),
        vec3(22., 9., 83.),
        2.,
        Quat::IDENTITY,
    );
    m.fillet(
        DARK,
        vec3(0., 84., -110.),
        vec3(3.8, 1., 191.),
        0.4,
        Quat::IDENTITY,
    );
    for z in [-216., -209., -98.] {
        m.collar(
            if z == -209. { BRASS } else { GOLD },
            barrel + Vec3::Z * z,
            Vec3::Z,
            12.45,
            if z == -216. { 3.2 } else { 1.45 },
        );
    }
    for side in [-1., 1.] {
        m.line(
            GOLD,
            0.65,
            &[
                vec3(side * 4., 82., -215.),
                vec3(side * 4., 82., -93.),
                vec3(side * 8., 83.5, -84.),
                vec3(side * 8., 83.5, -16.),
            ],
        );
        m.line(
            BRASS,
            0.83,
            &[vec3(side * 11.7, 70., -210.), vec3(side * 12., 70., -104.)],
        );
        m.fillet(
            DARK,
            vec3(side * 6., 86., -18.),
            vec3(7., 8., 10.),
            1.3,
            Quat::IDENTITY,
        );
        m.collar(IVORY, vec3(side * 5.5, 87., -12.9), Vec3::Z, 1.45, 0.6);
    }
    m.fillet(
        STEEL,
        vec3(0., 87., -205.),
        vec3(4., 10., 17.),
        1.5,
        Quat::from_rotation_x(0.17),
    );
    m.collar(JADE, vec3(0., 89., -196.), Vec3::Z, 1.8, 2.3);

    let drum = vec3(0., 55., 0.);
    m.turn(
        STEEL,
        drum,
        Vec3::Z,
        &[
            (-29., 25.),
            (-26., 25.),
            (-23., 23.),
            (-18., 19.),
            (-14., 13.),
        ],
    );
    for side in [-1., 1.] {
        let axis = Vec3::X * side;
        m.fillet(
            STEEL,
            vec3(side * 13., 49., 6.),
            vec3(6., 19., 24.),
            2.8,
            Quat::from_rotation_x(-0.22),
        );
        let p = vec3(side * 17., 53., -9.);
        m.collar(DARK, p, axis, 10.4, 2.2);
        m.collar(BRASS, p + axis * 1.3, axis, 8.4, 2.);
        m.collar(STEEL, p + axis * 2.25, axis, 6.5, 1.);
        m.collar(GOLD, p + axis * 2.95, axis, 2., 1.);
        m.collar(JADE, p + axis * 3.6, axis, 1.5, 0.65);
        for i in 0..8 {
            let a = i as f32 * TAU / 8.;
            let d = vec3(0., a.cos(), a.sin());
            m.line(
                GOLD,
                0.48,
                &[p + axis * 2.9 + d * 2.5, p + axis * 2.9 + d * 5.5],
            );
        }
        // Curled gold damascene at the swell of the stock.
        m.tube(GOLD, 5, 25, |i| {
            let t = i as f32 / 24.;
            let a = t * TAU * 1.28;
            let r = 8.4 - 7. * t;
            (vec3(side * 16.2, 49. + r * a.cos(), 7. + r * a.sin()), 0.59)
        });
    }
    m.line(
        BRASS,
        2.9,
        &[
            vec3(0., 36., -65.),
            vec3(0., 24., -63.),
            vec3(0., 17., -58.),
            vec3(0., 13., -49.),
            vec3(0., 13., -34.),
            vec3(0., 16., -24.),
            vec3(0., 24., -14.),
        ],
    );
    m.line(
        GOLD,
        2.7,
        &[
            vec3(0., 37., -36.),
            vec3(0., 30., -35.),
            vec3(0., 22., -39.),
            vec3(0., 19., -44.),
        ],
    );

    let crest = vec3(0., 46., 24.);
    m.collar(BRASS, crest, Vec3::Z, 7.5, 2.);
    m.collar(DARK, crest + Vec3::Z, Vec3::Z, 6.2, 1.);
    m.tube(GOLD, 5, 9, |i| {
        let a = i as f32 * PI / 4.;
        let r = if i % 2 == 0 { 5. } else { 1.7 };
        (crest + vec3(a.cos() * r, a.sin() * r, 1.9), 0.47)
    });
    m.finish()
}

pub(super) fn cylinder() -> Model {
    let mut m = Form::default();
    // Six actual recesses, becoming shallower as they approach the rear band.
    let drum = vec3(0., 55., 0.);
    let profile = [
        (-82., 23., 0.),
        (-80., 25., 0.),
        (-77., 25., 0.12),
        (-74., 25., 0.9),
        (-69., 25., 1.),
        (-48., 25., 1.),
        (-43., 25., 0.8),
        (-39., 25., 0.12),
        (-38., 25., 0.),
        (-32., 25., 0.),
        (-30., 24., 0.),
        (-30., 0.01, 0.),
    ];
    m.rings(STEEL, 72, profile.len(), |i, a| {
        let (z, r, cut) = profile[i];
        let radius = r - cut * 3.8 * (0.5 + 0.5 * (6. * a).cos()).powi(3);
        drum + vec3(a.cos() * radius, a.sin() * radius, z)
    });
    for (z, h, f) in [
        (-83., 3., DARK),
        (-79., 1.6, GOLD),
        (-37., 1.1, GOLD),
        (-34., 2.8, BRASS),
        (-30., 1.8, DARK),
    ] {
        m.collar(f, drum + Vec3::Z * z, Vec3::Z, 25.25, h);
    }
    for i in 0..6 {
        let a = (i as f32 + 0.5) * TAU / 6.;
        let u = vec3(a.cos(), a.sin(), 0.);
        let v = Vec3::Z.cross(u);
        let ridge = [
            (-74., 0.),
            (-69., 2.),
            (-48., 2.),
            (-42., 0.),
            (-48., -2.),
            (-69., -2.),
            (-74., 0.),
        ];
        m.line(
            BRASS,
            0.54,
            &ridge.map(|(z, x)| drum + u * 24.94 + v * x + Vec3::Z * z),
        );
    }
    m.finish()
}

pub(super) fn hammer() -> Model {
    let mut m = Form::default();
    // Unbroken arc on the exposed hammer, with transverse thumb serrations.
    m.fillet(
        DARK,
        vec3(0., 63., 12.),
        vec3(13., 19., 15.),
        3.2,
        Quat::from_rotation_x(-0.43),
    );
    m.fillet(
        BRASS,
        vec3(0., 70., 17.),
        vec3(10., 17., 12.),
        2.8,
        Quat::from_rotation_x(0.54),
    );
    m.fillet(
        STEEL,
        vec3(0., 76., 25.),
        vec3(12., 6., 19.),
        2.,
        Quat::from_rotation_x(-0.34),
    );
    for i in 0..6 {
        m.line(
            EDGE,
            0.64,
            &[-5., 5.].map(|x| vec3(x, 76.6 + i as f32 * 0.88, 17. + i as f32 * 2.5)),
        );
    }
    m.finish()
}
