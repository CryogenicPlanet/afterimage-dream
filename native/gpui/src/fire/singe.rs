//! A contact mark, rising sheets and entrained cinders share one alpha batch.
use crate::{
    data::xz,
    geometry::{Batch, Paint, Shape, hash},
    stage::Camera,
};
use glam::{Mat4, Vec3, vec3};

pub(super) fn draw(b: &mut Batch, camera: Camera, mark: &super::Mark, heat: f32) {
    let super::Mark {
        at,
        normal,
        radius,
        stain: charred,
        age,
        seed,
        ..
    } = *mark;
    if radius <= 0. || heat.max(charred) <= 0. {
        return;
    }
    let n = normal.try_normalize().unwrap_or(Vec3::Y);
    // Keep the contact frame stable through level and vertical poses.
    // Avoid normalizing roundoff when the two directions coincide.
    let tangent = n.cross(vec3(0.31, 0.83, 0.46));
    let u = if tangent.length_squared() < 1e-6 {
        n.any_orthonormal_vector()
    } else {
        tangent.normalize()
    };
    let v = n.cross(u);
    let radial = |angle: f32| u * angle.cos() + v * angle.sin();
    let sample = |i| hash((seed as usize).wrapping_add(i));
    let phase = sample(0);
    let time = age * (1.27 + 0.42 * phase);
    // Tint carries half-width, local time and phase. All four styles use the
    // same translucent plane. The vertex shader keeps each reflected view in sync.
    let mut sheet = |kind, p: Vec3, rise: Vec3, width, noise, gain| {
        let frame = Mat4::from_cols(u.extend(0.), rise.extend(0.), n.extend(0.), p.extend(1.));
        b.put(
            Shape::Plane,
            frame,
            Paint([width, time, noise, 0.99], [heat, gain, 0., kind]),
        );
    };
    let root = at + n * 0.0026;
    sheet(190., root, v, radius, phase, charred);
    if heat < 0.015 {
        return;
    }

    // Flow turns along an overhang. At a ceiling buoyancy has no tangent
    // component, so the hot boundary layer fans out from the ignition site.
    let size = radius * heat.sqrt();
    let buoyancy = Vec3::Y + n * (0.28 - 0.13 * n.y.abs() - n.y.min(0.));
    let under = n.y.min(0.).powi(4);
    let spread = 0.095 + 0.61 * under;
    let axis = |dir| buoyancy + dir * spread;
    let drift = radial(phase * std::f32::consts::TAU);
    let rise = axis(drift) * size * (1.78 + 1.44 * heat - 0.45 * under);
    // Fade out smaller tongues and sparks by their apparent size.
    let distance = xz(camera.p, camera.eye).distance(at).max(0.01);
    let detail = (size * 21. / distance - 0.34).clamp(0., 1.);
    let smoke = (detail * 4.).min(1.);
    if smoke > 0. {
        sheet(192., root, rise * 1.65, size * 1.47, phase, smoke);
    }
    for i in 0..4 {
        let gain = (detail * 3. - (i / 2) as f32).clamp(0., 1.);
        if gain <= 0. {
            break;
        }
        let dir = radial(phase * 29. + i as f32 * 2.4);
        let s = sample(1 + i);
        let lift = axis(dir) * (1.18 + 1.23 * s) - dir * 0.16;
        let wick = root + dir * size * (0.39 - 0.21 * under);
        sheet(191., wick, lift * size, size * 0.64, s, gain * 0.87);
    }
    sheet(191., root, rise, size * 1.03, phase, 1.);

    // A short segment tangent to each spiral gives a spark its own shutter trail.
    for i in 0..10 {
        let gain = (detail * 10. - i as f32).clamp(0., 1.);
        if gain <= 0. {
            break;
        }
        let k = 47 * i + 9;
        let cycle = time * (0.58 + sample(k) * 0.75) + sample(k + 1);
        let life = cycle.rem_euclid(1.);
        let s = sample(k + 2 + cycle.floor().rem_euclid(256.) as usize * 37);
        let dir = radial(s * 26. + life * 2.4);
        let height = rise * (0.52 + 0.68 * sample(k + 3));
        let r = size * (0.19 + 0.41 * life);
        let pos = root + height * (0.09 + life) + dir * r;
        let velocity = height + n.cross(dir) * r * 2.4 + dir * size * 0.41;
        let burn = 4. * life * (1. - life);
        let trail = velocity * (0.020 + 0.041 * s);
        sheet(193., pos, trail, size * 0.017, s, gain * burn * burn);
    }
}
