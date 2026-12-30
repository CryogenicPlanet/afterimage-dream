//! World-space flight silhouettes and the cooling wake. All solids use the
//! shared meshes. The exhaust, mist and ribbons share the hand FX plane batch.
use crate::{
    data::xz,
    geometry::{Batch, Paint, Shape, hash, rgb, transform},
    stage::Camera,
};
use glam::{EulerRot, Mat3, Mat4, Quat, Vec3, vec3};
use std::f32::consts::{FRAC_PI_2, TAU};

// Shared with hand/report.rs and roomPixel in hotel.wgsl.
const VENT: f32 = 176.;
const VAPOUR: f32 = 177.;
const FILAMENT: f32 = 178.;
const SAMPLES: usize = 24;
const COOLING: f32 = 0.6;
const BRASS: Paint = Paint::new(0xffc16b, 0.23, 0.82, 0.36, 0.);
const INK: Paint = Paint::new(0x1e263d, 0.29, 0.67, 0.19, 0.);
const IVORY: Paint = Paint::new(0xffefd9, 0.28, 0.31, 0.21, 0.);

struct Lens {
    eye: Vec3,
    facing: Quat,
}

impl Lens {
    fn depth(&self, p: Vec3) -> f32 {
        (p - self.eye).dot(self.facing * Vec3::NEG_Z)
    }

    fn disc(&self, b: &mut Batch, p: Vec3, diameter: f32, angle: f32, mut paint: Paint) {
        let depth = self.depth(p);
        paint.0[3] *= ((depth - 0.1) / (1.84 * diameter)).clamp(0., 1.);
        if paint.0[3] < 0.003 {
            return;
        }
        let q = self.facing * Quat::from_rotation_z(angle) * Quat::from_rotation_x(FRAC_PI_2);
        b.put(
            Shape::Plane,
            transform(p, vec3(diameter, 1., diameter), q),
            paint,
        );
    }

    // The plane spans the actual segment. It rolls toward the eye but can
    // never turn an end-on path into a long screen-space streak.
    fn strip(&self, b: &mut Batch, a: Vec3, z: Vec3, width: f32, mut paint: Paint) {
        let clear = self.depth(a).min(self.depth(z)) - 0.08 - 0.5 * width;
        paint.0[3] *= (clear / (0.06 + 2. * width)).clamp(0., 1.);
        if paint.0[3] < 0.003 {
            return;
        }
        let dx = z - a;
        let Some(across) = dx.cross(self.eye - a).try_normalize() else {
            return;
        };
        let mat = Mat4::from_cols(
            dx.extend(0.),
            across.cross(dx).normalize().extend(0.),
            (across * width).extend(0.),
            ((a + z) * 0.5).extend(1.),
        );
        b.put(Shape::Plane, mat, paint);
    }
}

fn light(c: Vec3, alpha: f32) -> Paint {
    Paint(c.extend(alpha.min(0.98)).to_array(), [0., 0., 0., FILAMENT])
}

// The long axis is local +Y. Shear each vane back along the casing.
// The leading edge and the tip cap are visible even looking into the bell.
fn vanes(b: &mut Batch, m: Mat4, enamel: Paint, trim: bool) {
    for i in 0..4 {
        let fan = m * Mat4::from_rotation_y(i as f32 * FRAC_PI_2);
        let mut panel = |x: f32, y: f32, slope: f32, w: f32, h: f32, z: f32, finish: Paint| {
            let blade = Mat4::from_cols(
                vec3(w, slope, 0.).extend(0.),
                vec3(0., h, 0.).extend(0.),
                vec3(0., 0., z).extend(0.),
                vec3(x, y, 0.).extend(1.),
            );
            b.put(Shape::Block, fan * blade, finish);
        };
        panel(1.11, -1.52, -0.88, 1.10, 1.34, 0.15, enamel);
        panel(1.12, -0.87, -0.92, 1.13, 0.12, 0.19, BRASS);
        panel(1.61, -1.93, -0.08, 0.15, 1.43, 0.19, INK);
        if trim {
            panel(1.62, -1.87, -0.06, 0.14, 0.74, 0.204, BRASS);
            panel(1.13, -1.95, -0.89, 1.04, 0.115, 0.17, IVORY);
            panel(0.83, 0.05, 0., 0.095, 1.22, 0.16, INK);
            panel(0.88, 0.12, 0., 0.035, 0.79, 0.066, BRASS);
        }
    }
}

fn capsule(b: &mut Batch, m: Mat4, tint: u32, detail: bool) {
    let enamel = Paint::new(tint, 0.245, 0.48, 0.14, 0.);
    let fuel = Paint::new(tint, 0.19, 0.18, 1.95, 0.);
    let mut band = |at: f32, radius: f32, height: f32, paint: Paint| {
        b.put(
            Shape::Cylinder,
            m * transform(Vec3::Y * at, vec3(radius, height, radius), Quat::IDENTITY),
            paint,
        );
    };
    band(-0.43, 0.84, 3.28, enamel);
    band(-1.89, 0.89, 0.46, INK);
    band(-1.67, 0.925, 0.10, BRASS);
    band(-2.23, 0.695, 0.37, INK);
    band(-2.42, 0.775, 0.15, BRASS);
    band(-2.50, 0.655, 0.045, INK);
    band(-2.525, 0.526, 0.032, fuel);
    band(0.98, 0.88, 0.43, IVORY);
    band(0.75, 0.905, 0.088, BRASS);
    band(1.22, 0.88, 0.10, INK);
    if detail {
        band(0.55, 0.87, 0.048, BRASS);
        band(-1.41, 0.857, 0.088, fuel);
        band(-0.75, 0.86, 0.054, BRASS);
        band(-2.12, 0.87, 0.082, BRASS);
        band(-2.29, 0.73, 0.064, IVORY);
        band(-2.55, 0.355, 0.03, Paint::new(0xffbf69, 0.15, 0., 2.1, 0.));
    }
    let round = if detail { Shape::Sphere } else { Shape::Gem };
    b.put(
        round,
        m * transform(Vec3::Y * 1.15, vec3(0.84, 1.67, 0.84), Quat::IDENTITY),
        enamel,
    );
    b.put(
        Shape::Gem,
        m * transform(Vec3::Y * 2.72, vec3(0.308, 0.195, 0.308), Quat::IDENTITY),
        BRASS,
    );
    vanes(b, m, enamel, detail);
}

fn dart(b: &mut Batch, m: Mat4, tint: u32) {
    let ink = Paint::new(tint, 0.22, 0.45, 0.63, 0.);
    b.put(
        Shape::Cylinder,
        m * Mat4::from_scale(vec3(0.23, 4.4, 0.23)),
        INK,
    );
    b.put(
        Shape::Cone,
        m * transform(Vec3::Y * 2.27, vec3(0.49, 1.9, 0.49), Quat::IDENTITY),
        BRASS,
    );
    b.put(
        Shape::Cylinder,
        m * transform(Vec3::Y * 1.16, vec3(0.32, 0.38, 0.32), Quat::IDENTITY),
        ink,
    );
    vanes(b, m * Mat4::from_scale(vec3(0.48, 1., 0.48)), ink, false);
    b.put(
        Shape::Gem,
        m * transform(Vec3::NEG_Y * 2.27, vec3(0.34, 0.32, 0.34), Quat::IDENTITY),
        Paint::new(tint, 0.16, 0.23, 3., 0.),
    );
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw(
    b: &mut Batch,
    camera: Camera,
    trail: &[Vec3],
    velocity: Vec3,
    radius: f32,
    tint: u32,
    kind: &str,
    tail_age: f32,
    seed: u32,
) {
    let Some(&p) = trail.last() else { return };
    if tail_age >= COOLING {
        return;
    }
    let live = tail_age <= 0.;
    let lens = Lens {
        eye: xz(camera.p, camera.eye),
        facing: Quat::from_euler(EulerRot::YXZ, camera.yaw, camera.pitch, camera.roll),
    };
    // A large payload can start closer to the eye than its own length.
    // Bound the solid's angular extent until it clears the near plane.
    let radius = radius.clamp(0.012, 0.22);
    let r = radius.min(((lens.depth(p) - 0.1) * 0.115).max(0.));
    let dir = velocity
        .try_normalize()
        .or_else(|| trail.iter().rev().find_map(|q| (p - *q).try_normalize()))
        .unwrap_or(Vec3::NEG_Z);
    let side = dir.cross(Vec3::Y).try_normalize().unwrap_or(Vec3::X);
    let up = side.cross(dir);
    let view = lens.eye - p;
    let phase = hash(seed as usize);
    // Roll follows distance along the heading. No frame counter or mutable
    // clock, so a paused exposure and a witness see the same orientation.
    let spin = phase * TAU + 0.62 * p.dot(Vec3::Y.cross(side)) + p.y * 0.51;
    let c = Vec3::from_slice(&rgb(tint)).powf(2.2);
    let hot = c.lerp(vec3(1., 0.71, 0.29), 0.52);
    let air = (1. - tail_age / COOLING).clamp(0., 1.);
    let heat = air * air;
    let jet = kind == "jet";
    let orb = kind == "orb";
    if live && r > 0.0001 {
        let rot = Quat::from_mat3(&Mat3::from_cols(side, dir, up)) * Quat::from_rotation_y(spin);
        let m = transform(p, Vec3::splat(r), rot);
        match kind {
            "jet" => capsule(b, m, tint, view.length() < 58. * r),
            "dart" => dart(b, m, tint),
            "orb" => {
                b.put(
                    Shape::Sphere,
                    m * Mat4::from_scale(Vec3::splat(0.77)),
                    Paint::new(tint, 0.17, 0.28, 0.81, 0.),
                );
                b.put(
                    Shape::Gem,
                    m * Mat4::from_scale(Vec3::splat(1.09)),
                    Paint::new(tint, 0.17, 0.55, 0.74, 122.).alpha(0.67),
                );
                lens.disc(b, p, 5.9 * r, spin, light(c * 2.1 + 0.08, 0.18));
            }
            _ => {
                b.put(Shape::Sphere, m, Paint::plain(tint));
                return;
            }
        }
    }
    if !(jet || orb || kind == "dart") {
        return;
    }

    // Walk backwards, clipping the newest piece to the outlet instead of
    // sending the wake through the shell. Age is tied to the 60 Hz samples.
    let mut distance = 0.;
    // Once the shell is gone even a short, two-sample path reaches contact.
    let clear = if !live {
        0.
    } else if orb {
        r * 0.78
    } else {
        r * 2.55
    };
    for (k, pair) in trail.windows(2).rev().take(SAMPLES - 1).enumerate() {
        let [old, new] = [pair[0], pair[1]];
        let step = old.distance(new);
        if step < 0.00001 {
            continue;
        }
        let lag = (k as f32 + 0.5) / (SAMPLES - 1) as f32;
        let age = (k as f32 + 0.5) / 60. + tail_age;
        let start = distance;
        distance += step;
        if distance <= clear {
            continue;
        }
        let a = new.lerp(old, ((clear - start) / step).max(0.));
        let dx = old - a;
        if dx.length_squared() < 1e-10 {
            continue;
        }
        let mid = (a + old) * 0.5;
        // Fade the parent sample before adding offsets. Otherwise a spark
        // can escape the near plane even after the entire path has crossed it.
        let visibility = ((lens.depth(mid) - 0.18) / (0.15 + 4. * radius)).clamp(0., 1.);
        if visibility <= 0. {
            continue;
        }
        let across = dx
            .normalize_or_zero()
            .cross((lens.eye - mid).normalize_or_zero())
            .length();
        let fade = (1. - lag) * air * visibility;
        // Guard against subpixel dropout on fine or distant strands.
        let width = radius.max(0.0036 * mid.distance(lens.eye));
        // A sample retains its eddy when the history window advances.
        let key = old.x.to_bits().rotate_left(7)
            ^ old.y.to_bits().rotate_left(15)
            ^ old.z.to_bits()
            ^ seed;
        let q = hash(key as usize);
        let turn = q * TAU + age * 1.8;
        let (sin, cos) = turn.sin_cos();
        let radial = side * cos + up * sin;
        if jet {
            // Steam stays at its sample and swells as it lifts. Restrict
            // opacity down the bore so stacked puffs never veil the head.
            let mist =
                mid + radial * radius * (0.23 + age * 2.2) + Vec3::Y * age * (0.13 + q * 0.28);
            let plume = (radius * (3.1 + age * 7.7) + step * 0.89) * (0.81 + 0.39 * q);
            let opacity = fade
                * (0.078 + 0.54 * across)
                * (0.34 + 0.66 * (age * 7.).min(1.))
                * (step / (radius * 1.65)).min(1.);
            lens.disc(
                b,
                mist,
                plume,
                turn,
                Paint(
                    (vec3(0.41, 0.45, 0.54) + 0.23 * c)
                        .extend(opacity)
                        .to_array(),
                    [age, q, 0., VAPOUR],
                ),
            );
            if q > 0.21 {
                let spark = mid + radial * radius * (0.34 + age * (2.2 + q * 4.));
                lens.strip(
                    b,
                    spark - dx * 0.38,
                    spark + dx * 0.38,
                    width * (0.11 + q * 0.09),
                    light(hot * 3.4, fade * fade * 0.78),
                );
            }
        }
        let bloom = fade * (0.36 + 0.64 * heat) * (0.12 + across * 0.88);
        if orb {
            let dust = mid + radial * radius * (1. + q * 2.6 + age * 1.8);
            lens.disc(
                b,
                dust,
                width * (0.12 + q * 0.245),
                turn,
                light(c * 2.2 + 1.37, fade * 0.93),
            );
            for (j, prism) in [
                vec3(1., 0.07, 0.23),
                vec3(0.04, 0.66, 1.),
                vec3(1., 0.54, 0.10),
            ]
            .into_iter()
            .enumerate()
            {
                let offset = |x: f32| {
                    let (sin, cos) = (phase * TAU + j as f32 * TAU / 3. + x * 8.7).sin_cos();
                    (side * cos + up * sin) * (radius * (0.51 + x.sqrt() * 1.84))
                };
                let x = a + offset(k as f32 / SAMPLES as f32);
                let y = old + offset((k + 1) as f32 / SAMPLES as f32);
                let d = (y - x) * 0.32;
                lens.strip(
                    b,
                    x - d,
                    y + d,
                    width * (0.19 + 0.29 * fade),
                    light(prism.lerp(c, 0.13) * 2.15, bloom * 0.69),
                );
            }
        }
        let trail_color = if jet {
            hot.lerp(c, lag) * 1.91
        } else {
            c * 2.1 + 0.20
        };
        let band = if jet {
            0.49
        } else if orb {
            0.51
        } else {
            0.4
        };
        lens.strip(
            b,
            a - dx * 0.32,
            old + dx * 0.32,
            width * band * (0.41 + fade),
            light(
                trail_color,
                bloom * if jet { 0.71 * (1. - lag) } else { 0.74 },
            ),
        );
    }
    if live && r > 0.0001 && jet {
        let end_on = dir.dot(view.normalize_or_zero()).abs();
        let nozzle = p - dir * (2.56 * r);
        let length =
            r * (6.4 + 0.6 * (spin * 4.9).sin()) + (velocity.length().min(32.) * 0.009).min(8. * r);
        let wave = (spin * 0.123).abs();
        let flame = Paint(
            [1., 0.61, 0.36, 0.73 * (1. - end_on.powi(4))],
            [wave, phase, 2., VENT],
        );
        lens.strip(b, nozzle, nozzle - dir * length, 3.16 * r, flame);
        lens.strip(
            b,
            nozzle + dir * 0.19 * r,
            nozzle - dir * length * 0.82,
            r * 0.62,
            light(c * 1.9 + vec3(1.93, 1.06, 0.38), 0.63),
        );
        lens.disc(
            b,
            nozzle - dir * 0.36 * r,
            1.69 * r,
            spin,
            Paint([1., 0.72, 0.47, 0.47], [wave, phase, 1., VENT]),
        );
        lens.disc(b, nozzle, 3.9 * r, spin, light(hot * 1.85, 0.12));
    }
}

// Cold condenses at the physical contact. A rapid fan breaks up into
// individual ice crystals, then loses momentum and joins the weather.
pub(crate) fn crystallize(
    b: &mut Batch,
    points: &mut Vec<crate::stage::LightPoint>,
    camera: Camera,
    frost: crate::precipitation::Frost,
) {
    let t = frost.age;
    if t >= 1.35 {
        return;
    }
    let lens = Lens {
        eye: xz(camera.p, camera.eye),
        facing: Quat::from_euler(EulerRot::YXZ, camera.yaw, camera.pitch, camera.roll),
    };
    let n = frost.normal;
    let at = frost.origin + n * 0.024;
    let u = n.any_orthonormal_vector();
    let v = n.cross(u);
    let phase = hash(frost.seed as usize) * TAU;
    let rim = vec3(0.21, 0.63, 1.);
    let core = vec3(0.95, 1.29, 1.45);
    let flash = (-t * 18.).exp();
    let fade = 1. - (t / 1.33).clamp(0., 1.);
    let pressure = 1. - (-t * 9.2).exp();
    lens.disc(
        b,
        at + n * 0.15,
        0.61 + 1.26 * pressure,
        phase,
        light(rim * 3., 0.13 * fade * fade + flash * 0.44),
    );
    let horizontal = lens.facing * Vec3::X * (0.28 + 2.2 * pressure);
    lens.strip(
        b,
        at - horizontal,
        at + horizontal,
        0.068 * fade,
        light(core * 2., flash),
    );
    for i in 0..236 {
        let r = |j: usize| hash((frost.seed as usize).wrapping_add(i * 23 + j));
        let life = 0.28 + r(5) * 1.05;
        let age = t + 0.019 - 0.072 * r(1) * r(2);
        if age < 0. || age >= life {
            continue;
        }
        let k = age / life;
        let angle = phase + TAU * ((i % 12) as f32 / 12. + (r(3) - 0.5) * 0.112);
        let radial = u * angle.cos() + v * angle.sin();
        let spread = 0.48 + 2.24 * r(4);
        let lift = (0.22 + 2.45 * r(6).powi(2)) * life;
        let rate = 4.68 + 3.2 * r(0);
        let x = spread * (1. - (-age * rate).exp());
        let h = 4. * k * (1. - k) * lift;
        let p = at + n * h + radial * x + radial.cross(n) * (0.22 * k * (r(0) - 0.45));
        let strength = (1. - k.powi(2)) * (0.57 + 0.43 * (6. * k + r(6) * 8.).sin().powi(4));
        let color = rim.lerp(
            if i % 8 == 0 {
                vec3(1., 0.32, 0.61)
            } else {
                core
            },
            r(7),
        );
        let diameter = (0.012 + 0.034 * r(8)) * strength.sqrt();
        let mut grain =
            crate::stage::LightPoint::new(p, color * (0.62 + 1.32 * strength), diameter);
        grain.pos[3] = 1.;
        points.push(grain);
        if i % 4 == 0 {
            let velocity = (radial * (spread * rate * (-age * rate).exp())
                + n * (4. * (1. - 2. * k) * lift / life))
                .normalize_or(n);
            let axis = Quat::from_rotation_arc(Vec3::Y, velocity);
            b.put(
                Shape::Gem,
                transform(p, vec3(0.61, 2.1, 0.61) * diameter, axis),
                Paint::new(0xbbefff, 0.13, 0.44, 0.59, 122.).alpha(0.71 * strength),
            );
            lens.strip(
                b,
                p,
                p - velocity * (0.071 + 0.27 * r(0)) * (1. - k).powi(3),
                diameter * 0.54,
                light(color * 1.64, strength * 0.75),
            );
        }
    }
}
