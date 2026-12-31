//! The hands were scanned with the fingers stretched out in a fan, and all
//! four of them share three joints. Nobody holds a hand like that. Give the
//! hand its resting shape in the mesh: the fingers together, and each one
//! curled a little more than the one before it.
use super::{SkinVertex, smooth};
use glam::{Quat, Vec2, Vec3, vec2};

/// Where the first and middle knuckle and the nail of each finger lie in the
/// skin atlas, as `FINGERS` in people.wgsl has them.
const KNUCKLES: [[Vec2; 3]; 4] = [
    [
        vec2(0.0781, 0.9377),
        vec2(0.0710, 0.9607),
        vec2(0.0613, 0.9821),
    ],
    [
        vec2(0.0942, 0.9375),
        vec2(0.1069, 0.9619),
        vec2(0.1168, 0.9849),
    ],
    [
        vec2(0.1101, 0.9277),
        vec2(0.1290, 0.9406),
        vec2(0.1489, 0.9546),
    ],
    [
        vec2(0.1187, 0.9119),
        vec2(0.1376, 0.9167),
        vec2(0.1538, 0.9188),
    ],
];
/// Extra curl at the two knuckles in radians, from the index to the little finger.
const CURL: [[f32; 2]; 4] = [[-0.06, 0.02], [0.02, 0.10], [0.11, 0.19], [0.20, 0.30]];

pub(super) fn relax(v: &mut [SkinVertex], skin: &[u16]) {
    for (wrist, half) in [(8, 1.), (18, -1.)] {
        let weight = |v: &SkinVertex| -> f32 {
            (v.joints.iter().zip(v.weights))
                .filter(|(j, _)| (wrist + 1..wrist + 4).contains(&(**j as usize)))
                .map(|(_, w)| w)
                .sum()
        };
        let mut hand: Vec<u16> = skin.to_vec();
        hand.sort_unstable();
        hand.dedup();
        hand.retain(|&i| weight(&v[i as usize]) > 0.);
        // The marks are on the back of the hand. The joints lie under them.
        let mark = |uv: Vec2| {
            let far = |i: &&u16| {
                let q = Vec2::from(v[**i as usize].uv);
                vec2(half * (q.x - 0.5625), q.y).distance_squared(uv)
            };
            let i = hand.iter().min_by(|a, b| far(a).total_cmp(&far(b)))?;
            let v = &v[*i as usize];
            Some((Vec3::from(v.pos), Vec3::from(v.normal)))
        };
        let Some(marks) = KNUCKLES
            .iter()
            .map(|f| Some([mark(f[0])?, mark(f[1])?, mark(f[2])?]))
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        let back = marks.iter().map(|m| m[0].1).sum::<Vec3>().normalize();
        let bones = [0, 1, 2, 3].map(|f| {
            let m = marks[f];
            [
                m[0].0 - back * 0.011,
                m[1].0 - m[1].1 * 0.008,
                m[2].0 - m[2].1 * 0.006,
            ]
        });
        let level = |v: Vec3| v.reject_from_normalized(back).normalize();
        let middle = level(bones[1][2] - bones[1][0]);
        for i in hand {
            let v = &mut v[i as usize];
            let p = Vec3::from(v.pos);
            let off = |f: usize| {
                let [a, b, c] = bones[f];
                let near = |a: Vec3, b: Vec3| {
                    let t = ((p - a).dot(b - a) / a.distance_squared(b)).clamp(0., 1.3);
                    p.distance(a.lerp(b, t))
                };
                near(a, b).min(near(b, c))
            };
            let f = (0..4).min_by(|a, b| off(*a).total_cmp(&off(*b))).unwrap();
            let [knuckle, second, tip] = bones[f];
            let own = level(tip - knuckle);
            // Webbing between two fingers follows both of them half way.
            let held = weight(v)
                * smooth(
                    -0.016,
                    0.014,
                    (p - knuckle).dot((second - knuckle).normalize()),
                );
            let spread = own.cross(middle).dot(back).atan2(own.dot(middle));
            let across = back.cross(own);
            let bend = |angle: f32| Quat::from_axis_angle(across, angle);
            let turn = Quat::from_axis_angle(back, 0.82 * spread * held) * bend(CURL[f][0] * held);
            let past = smooth(-0.007, 0.007, (p - second).dot((tip - second).normalize()));
            let curl = bend(CURL[f][1] * past * weight(v));
            let bent = second + curl * (p - second);
            v.pos = (knuckle + turn * (bent - knuckle)).into();
            v.normal = (turn * curl * Vec3::from(v.normal)).into();
        }
    }
}
