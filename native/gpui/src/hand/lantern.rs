//! A brass storm lantern with a swept handle, vented cap and glass chimney.
use super::{form::*, glove};
use glam::{Vec3, vec3};
use std::f32::consts::TAU;

pub(super) const WICK: Vec3 = vec3(0., -19., -153.);
const GREEN: Finish = Finish("enamel", 0x28615f, 0.24, 0.36, 0.14);
pub(super) fn build(lit: bool) -> Model {
    let mut m = Form::default();
    glove::fit(&mut m, false);
    m.collar(WOOD, Vec3::ZERO, Vec3::Y, 18., 108.);
    let c = vec3(0., 0., WICK.z);
    for s in [-1., 1.] {
        m.collar(BRASS, Vec3::Y * s * 52., Vec3::Y, 19., 9.);
        let curve = [
            (0., 51.),
            (-2., 61.),
            (-10., 69.),
            (-23., 74.),
            (-33., 75.),
            (-57., 75.),
            (-97., 75.),
        ];
        m.tube(BRASS, 14, curve.len(), |i| {
            let (z, y) = curve[i];
            (vec3(0., y * s, z), if i < 3 { 10. } else { 7. })
        });
        for z in [-50., -83.] {
            m.collar(GOLD, vec3(0., 75. * s, z), Vec3::Z, 8.3, 3.);
        }
    }
    m.turn(
        GREEN,
        c,
        Vec3::Y,
        &[
            (-102., 0.),
            (-102., 54.),
            (-98., 60.),
            (-92., 60.),
            (-89., 56.),
            (-79., 55.),
            (-68., 60.),
            (-60., 59.),
            (-54., 52.),
            (-49., 37.),
            (-47., 28.),
            (-47., 0.),
        ],
    );
    m.turn(
        BRASS,
        c,
        Vec3::Y,
        &[
            (-49., 0.),
            (-49., 39.),
            (-45., 39.),
            (-40., 34.),
            (-36., 24.),
            (-32., 22.),
            (-28., 21.),
            (-24., 14.),
            (-22., 10.),
            (-21., 0.),
        ],
    );
    m.collar(DARK, WICK, Vec3::Y, 6., 9.);
    for (y, r, h, f) in [
        (-96., 61., 4., GOLD),
        (-87., 56., 3., BRASS),
        (-65., 61., 6., BRASS),
        (-59., 60., 2., GOLD),
        (68., 59., 4., GOLD),
        (79., 62., 3., GOLD),
        (98., 39., 4., BRASS),
        (120., 31., 4., GOLD),
    ] {
        m.collar(f, c + Vec3::Y * y, Vec3::Y, r, h);
    }
    for i in 0..6 {
        let a = i as f32 * TAU / 6.;
        let offset = vec3(a.sin(), 0., a.cos());
        let p = c + offset * 57.;
        m.turn(
            BRASS,
            p,
            Vec3::Y,
            &[
                (-63., 6.),
                (-54., 6.),
                (-52., 4.),
                (-44., 3.3),
                (55., 3.3),
                (62., 5.),
                (69., 5.4),
            ],
        );
        for y in [-51., 58.] {
            m.collar(GOLD, p + Vec3::Y * y, Vec3::Y, 5., 3.);
        }
        for s in [-1., 1.] {
            m.tube(GOLD, 6, 15, |j| {
                let t = j as f32 / 14.;
                let angle = a + s * (0.5 - (t - 0.5).abs()) * TAU / 6.;
                (
                    c + vec3(56. * angle.sin(), -53. + 117. * t, 56. * angle.cos()),
                    0.86,
                )
            });
        }
    }
    m.turn(
        GREEN,
        c,
        Vec3::Y,
        &[
            (67., 0.),
            (67., 59.),
            (72., 62.),
            (78., 62.),
            (81., 59.),
            (84., 51.),
            (92., 42.),
            (99., 36.),
            (101., 32.),
            (103., 26.),
            (119., 26.),
            (124., 27.),
            (124., 0.),
        ],
    );
    for i in 0..15 {
        let a = i as f32 * TAU / 15.;
        let p = c + vec3(a.sin() * 26., 111., a.cos() * 26.);
        m.collar(BRASS, p, Vec3::Y, 2., 17.);
    }
    m.turn(
        BRASS,
        c,
        Vec3::Y,
        &[
            (121., 28.),
            (124., 32.),
            (127., 29.),
            (130., 17.),
            (132., 8.),
            (141., 6.),
            (143., 0.),
        ],
    );
    m.tube(GOLD, 8, 27, |i| {
        let a = i as f32 * TAU / 26.;
        (
            c + vec3(15. * a.cos(), 154. + 15. * a.sin(), 5. * a.cos()),
            2.7,
        )
    });
    m.turn(
        Finish("blown glass", 0xf4c782, 0.13, 0.19, 0.03),
        c,
        Vec3::Y,
        &[
            (-48., 27.),
            (-44., 38.),
            (-37., 44.),
            (-28., 47.),
            (-16., 49.),
            (-7., 48.),
            (15., 43.),
            (37., 37.),
            (57., 34.),
            (68., 35.),
        ],
    );
    m.glaze(0.19);
    if lit {
        m.spill(WICK + Vec3::Y * 30.);
    }
    m.finish()
}
pub(super) fn flame() -> Model {
    let mut m = Form::default();
    for (r, h, f) in [
        (14., 67., Finish("flame", 0xffa234, 0.2, 0., 5.)),
        (7.4, 43., Finish("enamel", 0xffd389, 0.6, 0., 7.)),
    ] {
        let profile = [
            (0.04, 0.1),
            (0.09, 0.71),
            (0.23, 1.),
            (0.38, 0.84),
            (0.56, 0.5),
            (0.82, 0.22),
            (1., 0.01),
        ];
        m.rings(f, 16, profile.len(), |i, a| {
            let (t, width) = profile[i];
            vec3(r * width * a.cos() + t * t * 4., h * t, r * width * a.sin())
        });
    }
    m.finish()
}
