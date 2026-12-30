//! Red enamel pressure vessel, gauge, safety ring and flared discharge horn.
use super::{form::*, glove};
use glam::{Quat, Vec3, vec3};
use std::f32::consts::TAU;

pub(super) const NOZZLE: Vec3 = vec3(0., 38., -344.);
const RED: Finish = Finish("enamel", 0xde3630, 0.26, 0.21, 0.26);
const RUBBER: Finish = Finish("tyre", 0x272435, 0.64, 0.04, 0.14);

pub(super) fn build() -> Model {
    let mut m = Form::default();
    glove::fit(&mut m, false);
    let c = vec3(0., 0., -132.);
    m.turn(
        RED,
        c,
        Vec3::Y,
        &[
            (-291., 0.),
            (-291., 54.),
            (-288., 61.),
            (-278., 66.),
            (-270., 67.),
            (-43., 67.),
            (-34., 66.),
            (-25., 63.),
            (-16., 56.),
            (-8., 44.),
            (-4., 30.),
            (-2., 25.),
            (-2., 0.),
        ],
    );
    for (y, r, w, f) in [
        (-277., 69., 18., RUBBER),
        (-151., 67.6, 42., IVORY),
        (-120., 67.7, 3., GOLD),
        (-58., 67.5, 5., IVORY),
        (-50., 67.5, 2., IVORY),
        (-6., 32., 6., BRASS),
        (2., 24., 10., DARK),
        (11., 22., 8., BRASS),
        (31., 20., 38., STEEL),
        (53., 9., 13., BRASS),
    ] {
        m.collar(f, c + Vec3::Y * y, Vec3::Y, r, w);
    }
    let n = vec3(-0.63, 0., 0.78);
    let dial = c + Vec3::Y * 30. + n * 47.;
    let right = Vec3::Y.cross(n);
    m.collar(BRASS, dial - 20. * n, n, 7., 27.);
    m.collar(RUBBER, dial, n, 28., 15.);
    m.collar(EDGE, dial + 6. * n, n, 26., 7.);
    m.collar(IVORY, dial + 9. * n, n, 23.5, 3.);
    for i in 0..23 {
        let a = (i as f32 - 11.) * 0.194;
        let d = right * a.sin() + Vec3::Y * a.cos();
        let f = if i < 7 {
            RED
        } else if i < 15 {
            JADE
        } else {
            BRASS
        };
        let p = dial + 11.1 * n;
        m.line(f, 1.55, &[p + 15. * d, p + 20. * d]);
    }
    let p = dial + 12. * n;
    m.line(
        DARK,
        1.3,
        &[p - 4. * Vec3::Y, p + 16. * Vec3::Y + right * 4.],
    );
    m.collar(DARK, p, n, 3.6, 4.);
    // Carry grip, squeeze lever and the ring hanging from the valve.
    m.collar(RUBBER, Vec3::ZERO, Vec3::Y, 18., 100.);
    m.tube(STEEL, 12, 5, |i| {
        (
            [
                vec3(0., 45., 0.),
                vec3(0., 52., -5.),
                vec3(0., 52., -64.),
                vec3(0., 43., -95.),
                vec3(0., 40., -126.),
            ][i],
            9.,
        )
    });
    m.fillet(
        RED,
        vec3(0., 58., -125.),
        vec3(22., 16., 22.),
        3.,
        Quat::IDENTITY,
    );
    m.collar(BRASS, vec3(0., 52., -123.), Vec3::X, 9., 34.);
    m.line(
        GOLD,
        2.2,
        &[
            vec3(-17., 52., -123.),
            vec3(-30., 52., -123.),
            vec3(-39., 44., -123.),
        ],
    );
    m.tube(GOLD, 8, 21, |j| {
        let a = TAU * j as f32 / 20.;
        (
            vec3(
                -45. + 13. * a.cos(),
                36. + 13. * a.sin(),
                -124. + 6. * a.cos(),
            ),
            1.7,
        )
    });
    let axis = NOZZLE - Vec3::Z * NOZZLE.z;
    m.turn(
        RUBBER,
        axis,
        Vec3::Z,
        &[
            (-344., 0.),
            (-344., 38.),
            (-341., 40.),
            (-333., 40.),
            (-331., 37.),
            (-263., 27.),
            (-248., 23.),
            (-234., 16.),
            (-220., 12.),
            (-207., 12.),
            (-196., 13.),
            (-152., 13.),
        ],
    );
    for (z, r, w, f) in [
        (-337., 40., 3., EDGE),
        (-223., 15., 8., BRASS),
        (-213., 14., 4., STEEL),
        (-161., 17., 17., BRASS),
        (-149., 19., 4., GOLD),
    ] {
        m.collar(f, axis + Vec3::Z * z, Vec3::Z, r, w);
    }
    // The white enamel tab carries a prohibition stripe over a curling flame.
    let label = c + n * 67. - Vec3::Y * 91.;
    m.collar(IVORY, label, n, 22., 3.);
    let axis = Vec3::Y;
    let edge = [
        (-9., -9.),
        (-12., -4.),
        (-11., 2.),
        (-8., 7.),
        (-7., 2.),
        (-4., 6.),
        (-2., 16.),
        (6., 7.),
        (10., 0.),
        (10., -7.),
        (5., -12.),
        (-3., -13.),
        (-9., -9.),
    ];
    m.line(
        RED,
        1.9,
        &edge.map(|(x, y)| label + right * x + axis * y + n * 1.8),
    );
    m.line(
        DARK,
        2.1,
        &[-14., 14.].map(|a| label + (right + axis) * a + 3.7 * n),
    );
    m.finish()
}

pub(super) fn lever() -> Model {
    let mut m = Form::default();
    m.fillet(
        RED,
        vec3(0., 0., 80.),
        vec3(26., 10., 167.),
        4.,
        Quat::IDENTITY,
    );
    m.line(IVORY, 0.85, &[vec3(-13., 0., 17.), vec3(-13., 0., 137.)]);
    m.finish()
}
