//! The scanned heads are hollow behind the lips, and a word opened a black
//! hole. Give each of them two rows of teeth: the upper ones sit in the skull,
//! and the lower ones go with the jaw.
use super::{Part, SkinVertex};
use glam::{Vec2, Vec3, vec2, vec3};

/// Where the lips meet in the middle and where they end, in the skin atlas.
const LIPS: Vec2 = vec2(0.9089, 0.5168);
const CORNER: Vec2 = vec2(0.9094, 0.5329);
const SKULL: u8 = 26;
const JAW: u8 = 38;

pub fn fit(v: &mut Vec<SkinVertex>, i: &mut Vec<u16>, parts: &mut [Part]) -> Vec3 {
    let mut first = 0;
    for p in parts {
        let last = first + p.indices;
        if p.kind != "skin" {
            first = last;
            continue;
        }
        let at = |uv: Vec2| {
            let far = |i: &&u16| Vec2::from(v[**i as usize].uv).distance_squared(uv);
            let near = i[first..last]
                .iter()
                .min_by(|a, b| far(a).total_cmp(&far(b)));
            near.map_or(Vec3::ZERO, |i| v[*i as usize].pos.into())
        };
        let (lips, corner) = (at(LIPS), at(CORNER));
        let wide = 1.08 * (corner.x - lips.x).abs();
        let mut more = vec![];
        for (joint, up, back) in [(SKULL, 1., 0.0055), (JAW, -1., 0.0085)] {
            more.extend(row(v, lips - Vec3::Z * back, wide, up, joint));
        }
        p.indices += more.len();
        i.splice(last..last, more);
        return lips;
    }
    unreachable!("wardrobe missing skin")
}

/// One row, from the last tooth on one side to the last on the other. `up` is
/// the way to its roots. The atlas has no teeth, so they count from -2.
fn row(v: &mut Vec<SkinVertex>, front: Vec3, wide: f32, up: f32, joint: u8) -> Vec<u16> {
    const STEPS: usize = 24;
    let start = v.len();
    for n in 0..=STEPS {
        let s = n as f32 / STEPS as f32;
        let (x, z) = ((s - 0.5) * 2.5).sin_cos();
        let depth = 1.65 * wide;
        let out = vec3(x * depth, 0., z * wide).normalize();
        for (t, high, bulge) in [(0., 0.0100, 0.), (0.55, 0.0045, 0.0007), (1., -0.0006, 0.)] {
            // The edges rise towards the back, like the lips above them.
            let y = up * (high + 0.0012 * x * x);
            v.push(SkinVertex {
                pos: (front + vec3(x * wide, y, (z - 1.) * depth) + out * bulge).into(),
                normal: (out - Vec3::Y * up * (0.35 * (t - 0.4))).normalize().into(),
                uv: [s - 2., t],
                weights: [1., 0., 0., 0.],
                joints: [joint, 0, 0, 0],
                // Lips and cheeks leave them a view to the front, and less of it further in.
                open: [0, 0, 127, (127. * (0.30 + 0.62 * x * x)) as i8],
            });
        }
    }
    (0..STEPS)
        .flat_map(|n| [3 * n, 3 * n + 1])
        .flat_map(|k| {
            let [a, b, c, d] = [k, k + 1, k + 3, k + 4].map(|k| (start + k) as u16);
            if up > 0. {
                [a, b, c, c, b, d]
            } else {
                [a, c, b, c, d, b]
            }
        })
        .collect()
}
