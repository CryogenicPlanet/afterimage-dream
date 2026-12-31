//! Fit an overskirt to the bodice on the formal rig. Preserve the mannequin's
//! torso, undergarment and actual shoes. A single joint driven by both feet
//! supports the bottom edge so that crossing the legs never splits the fabric.
use super::{BONES, Motion, Part, SkinVertex, smooth};
use anyhow::{Result, ensure};
use glam::{Mat4, Vec2, Vec3, vec3};
use std::collections::BTreeSet;
use std::f32::consts::TAU;

const SEAMS: usize = 168;
const ROWS: usize = 56;
const HEIGHT: f32 = 1.054;

/// The skirt without its folds: half its width, half its depth and how far
/// forward its middle is. `back` is 1 straight behind her.
fn outline(t: f32, back: f32) -> Vec3 {
    let fall = t.powf(1.45);
    let hem = smooth(0.81, 1., t);
    let hip = smooth(0., 0.225, t);
    let flare = 0.163 + 0.052 * hip + 0.177 * fall + 0.063 * hem;
    let spread = 0.112
        + 0.034 * hip
        + 0.193 * fall
        + 0.059 * hem
        + back * back * (0.144 * hem + 0.056 * fall);
    vec3(flare, spread, 0.058 - 0.032 * hip - 0.03 * hem)
}

/// The nearest point on the outside of the folds to one that is `gap` or less
/// from them.
pub(super) fn outside(p: Vec3, gap: f32) -> Option<Vec3> {
    let t = 1. - (p.y - 0.008) / HEIGHT;
    if !(0. ..=1.).contains(&t) {
        return None;
    }
    let away = p.z - outline(t, 0.).z;
    let back = (-away / away.hypot(p.x).max(1e-4)).max(0.);
    let form = outline(t, back) + vec3(1., 1., 0.) * (gap + 0.030 * t);
    let reach = (p.x / form.x).hypot(away / form.y);
    (reach < 1.).then(|| {
        let out = 1. / reach.max(0.05);
        vec3(p.x * out, p.y, form.z + away * out)
    })
}

fn silk(t: f32, angle: f32) -> Vec3 {
    let side = angle.sin();
    let front = angle.cos();
    let back = (-front).max(0.);
    let fall = t.powf(1.45);
    let waist = smooth(0., 0.026, t);
    let form = outline(t, back);
    let gather = 0.0053 * waist + 0.024 * fall;
    let tail = t * t * (0.04 * side - 0.12 * back);
    let a = angle + 0.055 * (3. * angle + t * 1.6).sin() + tail;
    let folds = gather
        * ((13. * a + 0.4 * t).sin()
            + 0.56 * (22. * a - 1.2 * t).sin()
            + 0.35 * (7. * a + 2. * t).cos());
    let sash = 0.0042 * ((t - 0.022) * 133.).cos() * waist * (1. - smooth(0.034, 0.052, t));
    let trim = smooth(0., 0.013, t);
    let drape = folds + sash - 0.027 * (1. - trim);
    let y =
        HEIGHT * (1. - t) + 0.008 + t * t * t * (0.004 * (9. * angle + 0.147).cos() - 0.003 * back);
    vec3(
        (form.x + drape) * side,
        y,
        (form.y + drape) * front + form.z,
    )
}

fn vertex(row: usize, col: usize) -> SkinVertex {
    let step = row as f32 / ROWS as f32;
    // Finer rings at the waistband.
    let t = step * (0.44 + 0.56 * step);
    let u = col as f32 / SEAMS as f32;
    let a = TAU * u;
    let tangent = silk(t, a + 0.003) - silk(t, a - 0.003);
    let rise = silk((t - 0.003).max(0.), a) - silk((t + 0.003).min(1.), a);
    let normal = tangent.cross(rise).normalize();
    let train = smooth(0.075, 0.87, t);
    let top = (1. - smooth(0., 0.21, t)) * (1. - train);
    SkinVertex {
        pos: silk(t, a).into(),
        normal: normal.into(),
        uv: [u, t],
        joints: [BONES as u8, 1, 2, 3],
        weights: [train, 1. - train - 0.84 * top, 0.51 * top, 0.33 * top],
        open: [0; 4],
    }
}

pub fn fit(v: &mut Vec<SkinVertex>, i: &mut Vec<u16>, parts: &mut [Part]) -> Result<()> {
    let mut first = 0;
    let Some(part) = parts.iter_mut().find(|p| {
        if matches!(p.kind.as_str(), "bridal" | "dress") {
            true
        } else {
            first += p.indices;
            false
        }
    }) else {
        return Ok(());
    };
    let last = first + part.indices;
    if part.kind == "dress" {
        // On the fitted skirts, the pelvis carries nearly half of the hem.
        // Give those weights a separate joint so the fabric can follow a
        // deep knee bend. Its ordinary pose is exactly the pelvis matrix.
        // What lies above the hips stays on them.
        for index in i[first..last].iter().copied().collect::<BTreeSet<_>>() {
            let v = &mut v[index as usize];
            let Some(own) = v.joints.iter().position(|j| *j == 1) else {
                continue;
            };
            let least = (0..4)
                .filter(|k| *k != own)
                .min_by(|a, b| v.weights[*a].total_cmp(&v.weights[*b]))
                .unwrap();
            let low = smooth(0.94, 0.78, v.pos[1]);
            if low > 0. && low < 1. && v.weights[least] < 0.06 {
                let hip = v.weights[own] + v.weights[least];
                v.joints[least] = BONES as u8;
                v.weights[least] = hip * low;
                v.weights[own] = hip * (1. - low);
            } else if low >= 0.5 {
                v.joints[own] = BONES as u8;
            }
        }
        return Ok(());
    }
    let mut cloth = Vec::with_capacity(part.indices + ROWS * SEAMS * 6);
    for tri in i[first..last].as_chunks::<3>().0 {
        if tri.iter().any(|&idx| v[idx as usize].pos[1] > 0.967) {
            cloth.extend_from_slice(tri);
        }
    }
    let start = v.len();
    ensure!(
        start + (ROWS + 1) * SEAMS <= u16::MAX as usize,
        "Overskirt exceeds wardrobe vertex limit"
    );
    for row in 0..=ROWS {
        for col in 0..SEAMS {
            v.push(vertex(row, col));
            if row < ROWS {
                let a = (start + row * SEAMS + col) as u16;
                let b = (start + row * SEAMS + (col + 1) % SEAMS) as u16;
                cloth.extend_from_slice(&[
                    a,
                    a + SEAMS as u16,
                    b,
                    b,
                    a + SEAMS as u16,
                    b + SEAMS as u16,
                ]);
            }
        }
    }
    part.indices = cloth.len();
    i.splice(first..last, cloth);
    Ok(())
}

/// Advance on simulation ticks, never on pose reads. The same hem is then
/// available to an observer, a reflection and a paused photograph.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Train {
    center: Vec2,
    yaw: f32,
    stride: f32,
}

impl Motion {
    pub(crate) fn step_train(&mut self, dt: f32) {
        if !self.reaction.is_some_and(|r| r.witnessed && r.look > 0.)
            || self.seated > 0.
            || self.collapse > 0.
        {
            self.train = None;
            return;
        }
        let train = self.train.get_or_insert(Train {
            center: self.pos,
            yaw: self.yaw,
            stride: self.gait,
        });
        let turn = train.yaw - self.yaw;
        train.yaw = self.yaw + turn.sin().atan2(turn.cos()).clamp(-0.65, 0.65) * (-7. * dt).exp();
        train.center =
            self.pos + (train.center - self.pos).clamp_length_max(0.15) * (-9. * dt).exp();
        let rate = if self.gait > train.stride { 16. } else { 5.5 };
        train.stride += (self.gait - train.stride) * (1. - (-rate * dt).exp());
    }
}

/// Clearances inside the folds at the height of a shoe.
const TOE: f32 = 0.34;
const HEEL: f32 = 0.40;

impl Train {
    pub(super) fn drape(
        self,
        body: Mat4,
        floor: f32,
        feet: [Mat4; 2],
        knees: [Vec3; 2],
        m: &Motion,
    ) -> Mat4 {
        let mut base = body * Mat4::from_rotation_y(0.5 * (self.yaw - m.yaw));
        base.w_axis.y = floor;
        let inv = base.inverse();
        let lag = inv.transform_vector3(crate::data::xz(self.center - m.pos, 0.));
        // Fit both ends of the stride, then let the floor edge slide within
        // the remaining slack.
        let (mut front, back) = shoe_reach(inv, feet);
        // On the floor it is the knees that hold the front out.
        for knee in knees.map(|p| inv.transform_point3(p)) {
            front = front.max(knee.z + 0.14 - knee.y);
        }
        let depth = (1. + 0.40 * self.stride).max((front + back) / (TOE + HEEL));
        // Running legs carry the edge along with them. If it trailed behind it
        // would have to leap to clear the next stride.
        let shift = ((0.1 + 0.35 * lag.z) * self.stride.powi(2))
            .max(front - TOE * depth)
            .min(HEEL * depth - back);
        let mut hem = Mat4::from_scale(vec3(1. + 0.14 * self.stride, 1., depth));
        hem.w_axis = vec3(0.5 * lag.x, 0., shift).extend(1.);
        // A high heel needs extra clearance around the calf, not a
        // longer train. Shear the upper rings while the edge stays down.
        hem.y_axis.z = -0.36 * shift - 0.85 * (back - 0.35).max(0.);
        base * hem
    }
}

fn shoe_reach(inv: Mat4, feet: [Mat4; 2]) -> (f32, f32) {
    let toes = feet
        .into_iter()
        .zip([1., -1.])
        .map(|(foot, side)| (inv * foot).transform_point3(vec3(0.177 * side, 0.041, 0.221)));
    let reach = toes
        .map(|p| {
            let lateral = (p.x.abs() - 0.105).max(0.);
            p.z + 0.59 * lateral + 0.76 * p.y.max(0.)
        })
        .fold(0., f32::max);
    let heel = feet
        .into_iter()
        .zip([1., -1.])
        .map(|(foot, side)| {
            let p = (inv * foot).transform_point3(vec3(0.178 * side, 0.053, -0.012));
            -p.z + 0.49 * (p.x.abs() - 0.095).max(0.) + p.y.max(0.)
        })
        .fold(0., f32::max);
    (reach, heel)
}

/// Dance close to somebody. The gown keeps outside the shins of the other and
/// still covers her own shoes.
pub(super) fn yielding(body: Mat4, support: f32, feet: [Mat4; 2], shins: [Vec3; 2]) -> Mat4 {
    const SHIN: f32 = 0.085;
    const FOLDS: f32 = 0.045;
    let mut base = body;
    base.w_axis.y = support;
    let inverse = base.inverse();
    let (front, back) = shoe_reach(inverse, feet);
    let depth = ((front + back) / (TOE + HEEL)).max(1.);
    let away = shins.map(|p| {
        let p = inverse.transform_point3(p).with_y(0.);
        let out = p.normalize_or_zero();
        let form = outline(1., (-out.z).max(0.)) + FOLDS;
        let edge = 1. / (out.x / form.x).hypot(out.z / (form.y * depth)).max(0.1);
        out * -(edge + SHIN - p.length()).max(0.)
    });
    // Two legs on one side push as far as the nearer one.
    let push = away[0].min(away[1]).min(Vec3::ZERO) + away[0].max(away[1]).max(Vec3::ZERO);
    let aside = 0.5 * push.x.clamp(-0.16, 0.16);
    let shift = push.z.min(HEEL * depth - back).max(front - TOE * depth);
    let mut hem = Mat4::from_scale(vec3(1. + 0.15 * (depth - 1.), 1., depth));
    hem.w_axis = vec3(aside, 0., shift).extend(1.);
    // The waist stays where it is.
    (hem.y_axis.x, hem.y_axis.z) = (-aside, -shift);
    base * hem
}

/// Close the gown round both shoes, with its edge on the floor. Heavy satin
/// opens no further than the step needs.
pub fn hem(body: Mat4, support: f32, feet: [Mat4; 2]) -> Mat4 {
    const SLACK: f32 = 0.02;
    const FULLEST: f32 = 1.65;
    let mut base = body;
    base.w_axis.y = support;
    let (front, back) = shoe_reach(base.inverse(), feet);
    let depth = ((front + back + 2. * SLACK) / (TOE + HEEL)).clamp(1., FULLEST);
    let shift = 0f32
        .max(front + SLACK - TOE * depth)
        .min(HEEL * depth - back - SLACK);
    let mut hem = Mat4::from_scale(vec3(1. + 0.15 * (depth - 1.), 1., depth));
    hem.w_axis.z = shift;
    // Room for a raised heel around the calf, as when she walks.
    hem.y_axis.z = -0.36 * shift - 0.85 * (back - 0.35).max(0.);
    base * hem
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::wardrobe::{Gesture, Motion, Performance, Wardrobe};
    use glam::{Vec2, Vec3Swizzles};
    #[test]
    fn hem_encloses_steps() {
        let dir = crate::data::Resources::locate().unwrap().wardrobe;
        let cast = Wardrobe::load(&dir).unwrap();
        let actor = &cast.actors()[0];
        let (mut v, mut i) = actor.mesh(&dir).unwrap();
        let mut parts = actor.parts.clone();
        let first = v.len();
        fit(&mut v, &mut i, &mut parts).unwrap();
        assert!(
            v[first..]
                .iter()
                .all(|p| p.normal.into_iter().all(f32::is_finite)
                    && (p.weights.iter().sum::<f32>() - 1.).abs() < 1e-5)
        );
        assert_eq!(i.len(), parts.iter().map(|p| p.indices).sum::<usize>());
        let mut head = 0;
        let shoes = parts
            .iter()
            .find_map(|p| {
                let offset = head;
                head += p.indices;
                (p.kind == "shoe").then_some(&i[offset..head])
            })
            .unwrap();
        // Test the real shoe outline against the draped fabric, including
        // the narrow point where each individual fold turns inward.
        let mut fullest = 0f32;
        for f in 0..300 {
            let time = f as f32 / 60.;
            let angle = time * 1.2;
            let duet = f >= 120;
            let motion = Motion {
                pos: Vec2::new(0., 2.),
                yaw: angle,
                gesture: if duet {
                    Gesture::Duet
                } else {
                    Default::default()
                },
                gait: if duet { 0. } else { 1. },
                travel: time * 1.5,
                ..Default::default()
            };
            let pose = cast.sample(
                0,
                &motion,
                time,
                Performance {
                    clock: time,
                    yaw: angle,
                    beat: time * 9.,
                    ..Default::default()
                },
            );
            fullest = fullest.max(pose.bones[BONES].z_axis.length());
            let at = |p: &SkinVertex| -> Vec3 {
                p.joints
                    .iter()
                    .zip(p.weights)
                    .map(|(&j, w)| pose.bones[j as usize].transform_point3(p.pos.into()) * w)
                    .sum()
            };
            let mut rings: [Option<Vec<Vec2>>; ROWS + 1] = std::array::from_fn(|_| None);
            for &idx in shoes.iter().step_by(113) {
                let point = at(&v[idx as usize]);
                let p = point.xz();
                let highest = point.y;
                let mut row = ROWS;
                while row > 0 && at(&v[first + SEAMS * row]).y < highest {
                    row -= 1;
                }
                let points = rings[row].get_or_insert_with(|| {
                    v[first + SEAMS * row..first + SEAMS * (row + 1)]
                        .iter()
                        .map(|p| at(p).xz())
                        .collect()
                });
                let mut inside = false;
                for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
                    if (a.y > p.y) != (b.y > p.y)
                        && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x
                    {
                        inside = !inside;
                    }
                }
                assert!(
                    inside,
                    "shoe outside at frame {f} in row {row} at {p:?}, high step {highest}"
                );
            }
        }
        println!("Let out to {fullest} of its depth at most");
        assert!(fullest < 1.7, "it swings out like a bell: {fullest}");
    }
}
