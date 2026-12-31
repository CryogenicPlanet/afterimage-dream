use crate::model::*;
pub(crate) fn carpet(m: &mut Model, f: Form, seed: u32, runner: bool) {
    let kind = if runner { "runner" } else { "rug" };
    let base = surface(
        kind,
        [0x862f33, 0x265168, 0x8c393a, 0x55344e][seed as usize % 4],
        88,
        0,
    );
    let thread = surface("silk", 0xf1c98a, 71, 0);
    let binding = surface("silk", 0x78293a, 82, 1);
    let w = f.width * 0.5;
    let d = f.depth * 0.5;
    let h = f.height;
    let point = |s: f32, t: f32| {
        let x = 2. * s - 1.;
        let z = 1. - 2. * t;
        let edge = z.abs().max(x.abs()).powi(8);
        let weave = 0.001 * (12. * x + z * 2.).sin() + edge * 0.001 * (40. * x - 31. * z).sin();
        v(
            x * (w - 0.036 * z.abs().powi(85)),
            h + weave,
            z * (d - 0.029 * x.abs().powi(85)),
        )
    };
    m.grid(base, 44, if runner { 180 } else { 68 }, false, point);
    for end in [0., 1.] {
        for along in [false, true] {
            let side = |t: f32| if along { point(end, t) } else { point(t, end) };
            let n = if runner && along { 160 } else { 60 };
            m.grid(binding, n, 1, false, |u, t| side(u) - V::Y * h * t);
            m.tube(thread, 5, n, |t| (side(t), 0.0032));
        }
        if runner || m.distant {
            continue;
        }
        let sign = 1. - 2. * end;
        let mut rng = Random::new(seed.wrapping_add(end as u32));
        let count = 156;
        for i in 0..count {
            let a = point((i as f32 + 0.5) / count as f32, end);
            let delta = v(rng.span(-0.014, 0.014), 0., rng.span(0.065, 0.089) * sign);
            let b = V::new(a.x + delta.x, 0.005, a.z + delta.z);
            m.arc(
                thread,
                [a, a.lerp(b, 0.42) + V::Y * 0.007, b - delta * 0.18, b],
                0.0047,
                0.003,
                4,
            );
            m.rod(thread, a + V::X * 0.004, a.lerp(b, 0.43), 0.0032, 0.002, 4);
        }
    }
}
