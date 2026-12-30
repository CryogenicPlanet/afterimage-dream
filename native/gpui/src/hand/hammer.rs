use super::{form::*, glove};
use glam::{Quat, Vec3, vec3};

pub(super) fn build() -> Model {
    let mut m = Form::default();
    glove::fit(&mut m, false);
    // A swollen heel and long, oval walnut neck under the ferrule.
    let profile = [
        (-104., 0.01),
        (-104., 17.),
        (-100., 21.),
        (-95., 22.),
        (-78., 20.),
        (-58., 18.),
        (38., 18.),
        (62., 16.),
        (112., 13.),
        (148., 14.),
        (174., 16.),
        (222., 15.),
        (231., 14.),
        (231., 0.01),
    ];
    m.rings(WOOD, 28, profile.len(), |i, a| {
        let (y, r) = profile[i];
        vec3(a.sin() * r, y, a.cos() * r * 1.11)
    });
    for (y, r, h, f) in [
        (-96., 24.5, 7., BRASS),
        (50., 20.4, 8., BRASS),
        (57., 19.5, 1.5, GOLD),
        (156., 17., 2., GOLD),
        (170., 19., 19., DARK),
        (178., 21., 5., BRASS),
    ] {
        m.collar(f, Vec3::Y * y, Vec3::Y, r, h);
    }
    for side in [-1., 1.] {
        let path = [
            (63., 16.),
            (88., 14.4),
            (112., 13.),
            (148., 14.),
            (155., 14.6),
        ];
        m.line(
            BRASS,
            0.79,
            &path.map(|(y, r)| vec3(side * r * 0.48, y, r * 0.98)),
        );
    }
    let center = vec3(0., 203., 0.);
    let q = Quat::from_rotation_y(0.54);
    let d = q * Vec3::Z;
    let across = q * Vec3::X;
    m.fillet(STEEL, center, vec3(44., 49., 73.), 7., q);
    m.turn(
        STEEL,
        center,
        d,
        &[
            (-83., 0.),
            (-83., 22.),
            (-81., 25.),
            (-74., 25.),
            (-67., 24.),
            (-64., 22.),
            (-60., 17.),
            (-55., 15.5),
            (-49., 15.5),
            (-42., 18.),
            (-34., 22.),
            (-31., 22.),
        ],
    );
    m.collar(EDGE, center - 81. * d, d, 24., 4.);
    m.collar(BRASS, center - 63. * d, d, 21., 3.);
    // A split, curved claw with a narrow V at the nail seat.
    for side in [-1., 1.] {
        let sections = [
            (28., 14., 11., 9.9, 10.),
            (36., 14., 10., 10.4, 10.),
            (46., 11., 8., 10.8, 9.3),
            (60., 6., 6., 11.5, 8.6),
            (75., -4., 4., 12., 7.9),
            (86., -16., 2.6, 12.8, 7.2),
            (92., -27., 1., 13.6, 6.8),
            (92., -28., 0.2, 13.6, 6.),
        ];
        m.rings(STEEL, 16, sections.len(), |i, a| {
            let (z, y, h, x, w) = sections[i];
            let s = |v: f32| v.signum() * v.abs().powf(0.38);
            center
                + q * vec3(
                    side * x + w * s(a.cos()),
                    y + h * s(a.sin()),
                    z + h * s(a.sin()) * i as f32 * 0.21,
                )
        });
        let p = center + across * side * 22.;
        m.collar(BRASS, p, across, 14., 2.7);
        m.collar(DARK, p, across, 11., 3.4);
        m.collar(GOLD, p, across, 5., 4.);
        m.collar(JADE, p, across, 3.3, 4.7);
        let edge =
            sections.map(|(z, y, h, x, w)| center + q * vec3((x + w * 0.8) * side, y + h * 0.6, z));
        m.line(EDGE, 0.85, &edge[..7]);
    }
    m.collar(BRASS, center + Vec3::Y * 26., Vec3::Y, 17., 4.);
    m.collar(DARK, center + Vec3::Y * 30., Vec3::Y, 14., 5.);
    m.finish()
}
