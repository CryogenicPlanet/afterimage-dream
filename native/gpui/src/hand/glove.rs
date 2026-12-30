//! A right-handed riding glove. The knuckles close against the front
//! of the grip, with the thumb crossing the fingertips on the inside.
use super::form::*;
use glam::{Vec3, vec3};
use std::f32::consts::TAU;

const KID: Finish = Finish("leather", 0x704938, 0.42, 0.04, 0.18);
const PALM: Finish = Finish("leather", 0x482e2e, 0.49, 0.03, 0.17);
const PIPING: Finish = Finish("leather", 0xb78659, 0.4, 0.05, 0.23);
const CUFF: Finish = Finish("linen", 0xe9dbc5, 0.63, 0.02, 0.13);
const SUIT: Finish = Finish("velvet", 0x263148, 0.59, 0.02, 0.24);

pub(super) fn fit(m: &mut Form, trigger: bool) {
    close(m, trigger, 0.);
}

pub(super) fn grasp(radius: f32) -> Model {
    let mut m = Form::default();
    close(&mut m, false, (radius * 1000. - 18.).max(-2.));
    m.finish()
}

fn close(m: &mut Form, trigger: bool, extra: f32) {
    // Unroll the same glove around a wider fore-end. Keep the knuckles'
    // arc length, the stitch paths and the location of the wrist.
    let wrap = |p: Vec3, finger: bool| {
        if extra == 0. || p.z >= 55. {
            return p;
        }
        let angle = p.x.atan2(p.z);
        let arc = if finger { angle.rem_euclid(TAU) } else { angle };
        let (s, c) = (arc * 27. / (27. + extra)).sin_cos();
        let r = p.x.hypot(p.z) + extra;
        p.lerp(vec3(r * s, p.y, r * c - extra), ((55. - p.z) / 30.).min(1.))
    };
    // Palm and heel. The wrist rotates gradually into the cut of the sleeve.
    let stations = [
        (-19., 22., 4., 3., 18.),
        (-13., 22., 2., 10., 33.),
        (-4., 22., 1., 14., 41.),
        (10., 17., 0., 19., 44.),
        (23., 10., -1., 26., 43.),
        (34., 7., -3., 31., 41.),
        (44., 9., -7., 31., 37.),
        (57., 11., -12., 28., 35.),
        (62., 12., -14., 27., 34.),
        (65., 13., -15., 29., 35.),
        (68., 14., -16., 28., 34.),
        (76., 17., -18., 27., 33.),
        (79., 19., -20., 25., 28.),
        (85., 20., -21., 12., 18.),
    ];
    m.rings(KID, 28, stations.len(), |i, a| {
        let (z, x, y, w, h) = stations[i];
        let fold = (a * 3. + z * 0.32_f32).sin() * (1. - ((z - 60.) / 24.).abs()).max(0.);
        wrap(
            vec3(
                x + (w + fold) * a.cos(),
                y + (h + fold) * a.sin() + 2. * a.cos(),
                z,
            ),
            false,
        )
    });
    for i in 0..4 {
        let y = 28. - i as f32 * 19.8;
        let z = if trigger { 5. - y * 0.20 } else { 0. };
        let r = [10.3, 10.9, 10.2, 9.2][i];
        let mut curve = [
            (vec3(23., y - 1., z + 16.), r),
            (vec3(26., y, z + 4.), r * 1.07),
            (vec3(27., y, z - 8.), r),
            (vec3(23., y, z - 19.), r * 1.04),
            (vec3(16., y, z - 26.), r * 1.03),
            (vec3(5., y, z - 29.), r * 0.96),
            (vec3(-5., y - 0.4, z - 29.), r),
            (vec3(-15., y - 1., z - 25.), r * 0.93),
            (vec3(-21., y - 2., z - 18.), r * 0.84),
            (vec3(-23., y - 3., z - 9.), r * 0.77),
            (vec3(-22., y - 3., z - 4.), 0.1),
        ];
        if trigger && i == 0 {
            for (j, (p, _)) in curve.iter_mut().enumerate() {
                let t = j as f32 / 10.;
                p.z -= t * 21.;
                p.y -= 6. * t;
                p.x += t * 12.;
            }
        }
        let curve = curve.map(|(p, r)| (wrap(p, true), r));
        m.tube(KID, 12, curve.len(), |k| curve[k]);
        let seam = curve.map(|(p, r)| p + Vec3::Y * r * 0.96);
        m.line(PALM, 0.64, &seam[1..10]);
    }
    let thumb = [
        (vec3(0., -5., 55.), 11.),
        (vec3(-6., 0., 46.), 16.),
        (vec3(-11., 8., 37.), 17.8),
        (vec3(-17., 15., 26.), 15.3),
        (vec3(-21., 18., 16.), 13.9),
        (vec3(-24., 18., 9.), 11.8),
        (vec3(-25., 18., 3.), 12.4),
        (vec3(-26., 17., -4.), 11.7),
        (vec3(-26., 14., -12.), 11.),
        (vec3(-25., 12., -19.), 10.),
        (vec3(-23., 11., -23.), 7.7),
        (vec3(-21., 10., -26.), 4.6),
        (vec3(-20., 10., -27.), 0.12),
    ];
    let thumb = thumb.map(|(p, r)| (wrap(p, false), r));
    m.tube(KID, 18, thumb.len(), |i| thumb[i]);
    // Piped gusset at the thumb, with waxed saddle stitches on its edge.
    let edge = |i: usize| {
        let (p, r) = thumb[i];
        let along = (thumb[i + 1].0 - thumb[i - 1].0).normalize();
        let side = vec3(-1., 0.18, 0.28);
        p + (side - along * along.dot(side)).normalize() * r
    };
    let welt: [Vec3; 11] = std::array::from_fn(|i| edge(i + 1));
    m.line(PALM, 0.98, &welt);
    for a in welt.windows(2) {
        m.line(
            PIPING,
            0.51,
            &[
                a[0].lerp(a[1], 0.15) - Vec3::X * 0.86,
                a[0].lerp(a[1], 0.82) - Vec3::X * 0.86,
            ],
        );
    }
}

pub(super) const WRIST: Vec3 = vec3(0.014, -0.016, 0.068);

pub(super) fn sleeve(end: f32) -> Model {
    let mut m = Form::default();
    // Glove welt, linen shirt and the folded jacket edge.
    let center = |z: f32| vec3(14. + (z - 68.) * 0.30, -16. - (z - 68.) * 0.29, z);
    let ring = |z: f32, w: f32, h: f32, a: f32| {
        let edge = a.cos() * -6. + a.sin() * 5.;
        center(z) + vec3(w * a.cos(), h * a.sin(), edge)
    };
    let mut band = |finish, rows: &[(f32, f32, f32)]| {
        m.rings(finish, 32, rows.len(), |i, a| {
            let (z, w, h) = rows[i];
            ring(z, w, h, a)
        });
    };
    band(
        PALM,
        &[
            (60., 26., 32.),
            (62., 29., 35.),
            (65., 30., 36.),
            (73., 30., 35.),
            (75., 27., 32.),
        ],
    );
    band(
        PIPING,
        &[(63., 29., 35.), (64., 30.4, 36.4), (65., 29.8, 36.)],
    );
    band(
        CUFF,
        &[
            (71., 27., 32.),
            (71., 33., 39.),
            (73., 34., 40.),
            (91., 35., 42.),
            (99., 35., 42.),
        ],
    );
    band(
        IVORY,
        &[(73., 33., 39.), (74., 34.6, 40.6), (75., 34., 40.)],
    );
    band(
        SUIT,
        &[
            (90., 32., 38.),
            (90., 39., 46.),
            (93., 41., 48.),
            (98., 41., 48.),
            (103., 40., 47.),
            (112., 42., 48.),
            (132., 43., 49.),
            (163., 46., 52.),
            (end, 64., 71.),
        ],
    );
    let stripe = Finish("silk", 0x485270, 0.47, 0.05, 0.18);
    for j in 0..10 {
        let a = 0.62 + j as f32 * TAU / 28.;
        m.line(
            stripe,
            0.38,
            &[
                ring(94., 41., 48., a),
                ring(103., 40., 47., a),
                ring(112., 42., 48., a),
                ring(132., 43., 49., a),
                ring(163., 46., 52., a),
                ring(end, 64., 71., a),
            ],
        );
    }
    let p = ring(82., 35., 41., 2.45);
    let n = vec3(-0.77, 0.64, 0.35).normalize();
    m.collar(GOLD, p, n, 6.4, 2.8);
    m.collar(DARK, p + n * 1.45, n, 5., 1.);
    m.collar(JADE, p + n * 2., n, 3.5, 1.4);
    m.finish()
}
