//! Optional railway under a route. The path stores lift above the terrain.
use crate::geometry::{Batch, Paint, Shape, hash};
use glam::{Mat4, Vec2, Vec3, Vec3Swizzles, vec3};

pub(crate) use dream_scenery::line::HALF_GAUGE;
pub(crate) const BED: f32 = 0.09;
const HEAD: f32 = BED + dream_scenery::line::TREAD;
const WEB: Paint = Paint::new(0x705149, 0.55, 0.61, 0., 0.);
const GIRDER: Paint = Paint::new(0x393942, 0.46, 0.67, 0., 0.);
const BOLT: Paint = Paint::new(0xb49c82, 0.32, 0.80, 0., 0.);

struct Section {
    rails: [Vec3; 2],
    lift: f32,
}
impl Section {
    fn center(&self) -> Vec3 {
        (self.rails[0] + self.rails[1]) * 0.5
    }
    fn across(&self) -> Vec3 {
        (self.rails[1] - self.rails[0]) / (2. * HALF_GAUGE)
    }
}

// On ordinary grades, shear along the track to preserve the vertical height.
// Roll the support plane under a vertical climb, pivoting about the rail head.
fn frame(p: Vec3, x: Vec3, z: Vec3, scale: f32) -> Mat4 {
    let steep = ((z.normalize().y.abs() - 0.8) * 5.).clamp(0., 1.);
    let up = Vec3::Y
        .lerp(z.cross(x).normalize_or(Vec3::Y), steep)
        .normalize_or(Vec3::Y);
    let base = p + (Vec3::Y - up) * (HEAD * scale);
    Mat4::from_cols(
        x.extend(0.),
        (up * scale).extend(0.),
        z.extend(0.),
        base.extend(1.),
    )
}

fn block(batch: &mut Batch, frame: Mat4, p: Vec3, size: Vec3, paint: Paint) {
    batch.put(
        Shape::Block,
        frame * Mat4::from_translation(p) * Mat4::from_scale(size),
        paint,
    );
}

fn rails(batch: &mut Batch, sections: &[Section], scale: f32, chrome: Paint, embedded: bool) {
    let last = sections.len() - 1;
    let a = &sections[0];
    let b = &sections[last];
    // Reuse one long span until either rail deviates from the chord by 6 mm.
    if (1..last).any(|i| {
        let t = i as f32 / last as f32;
        (0..2).any(|k| {
            a.rails[k]
                .lerp(b.rails[k], t)
                .distance_squared(sections[i].rails[k])
                > (0.006 * scale).powi(2)
        })
    }) {
        rails(batch, &sections[..=last / 2], scale, chrome, embedded);
        rails(batch, &sections[last / 2..], scale, chrome, embedded);
        return;
    }
    for k in 0..2 {
        let delta = b.rails[k] - a.rails[k];
        let Some(direction) = delta.try_normalize() else {
            continue;
        };
        let fallback = a.across().with_y(0.).normalize_or(Vec3::X);
        let mut right = Vec3::Y.cross(delta).normalize_or(fallback) * scale;
        right.y = (a.across().y + b.across().y) * 0.5;
        let center = (a.rails[k] + b.rails[k]) * 0.5;
        let frame = frame(center, right, delta + direction * (0.012 * scale), scale);
        // Paved streets bury the sleeper bed. Leave a dark steel flangeway
        // between the running surface and the lower, inboard guard rail.
        if embedded {
            let inside = if k == 0 { 1. } else { -1. };
            block(
                batch,
                frame,
                vec3(inside * 0.032, -0.048, 0.),
                vec3(0.214, 0.103, 1.),
                GIRDER,
            );
            block(
                batch,
                frame,
                Vec3::Y * (HEAD - BED - 0.015),
                vec3(0.088, 0.03, 1.),
                chrome,
            );
            block(
                batch,
                frame,
                vec3(inside * 0.117, 0.006, 0.),
                vec3(0.036, 0.022, 1.),
                chrome,
            );
            continue;
        }
        block(batch, frame, Vec3::Y * 0.066, vec3(0.115, 0.050, 1.), WEB);
        block(
            batch,
            frame,
            Vec3::Y * (HEAD - 0.012),
            vec3(0.082, 0.024, 1.),
            chrome,
        );
        if a.lift.max(b.lift) > 0.06 * scale {
            block(
                batch,
                frame,
                Vec3::NEG_Y * 0.21,
                vec3(0.26, 0.31, 1.),
                GIRDER,
            );
        }
    }
}

pub fn draw(
    path: &crate::railpath::Path,
    scale: f32,
    ground: impl Fn(Vec2) -> f32,
    batch: &mut Batch,
) {
    let length = path.length();
    if !length.is_finite() || length <= 0. || !scale.is_finite() || scale <= 0. {
        return;
    }
    // One tie every 69 cm, a rail sample halfway between ties. At most
    // 513 sections, even for very long routes and miniature trains.
    let bays = (length / (0.69 * scale)).round().clamp(1., 256.) as usize;
    let n = 2 * bays;
    let mut sections = Vec::with_capacity(n + 1);
    let mut right = Vec3::X;
    for i in 0..=n {
        let pose = path.sample(length * (i as f32 / n as f32));
        let p = pose.p;
        // At a shuttle terminus the vehicle has already turned around. The
        // last track section still belongs to the outbound leg.
        let forward =
            if i == n && pose.forward.dot(path.sample(length.next_down()).forward) < -0.999 {
                -pose.forward
            } else {
                pose.forward
            };
        right = Vec3::Y.cross(forward).normalize_or(right);
        let side = right * (HALF_GAUGE * scale);
        let rails = [p - side, p + side].map(|q| q + Vec3::Y * ground(q.xz()));
        if !rails.iter().all(|q| q.is_finite()) {
            return;
        }
        sections.push(Section { rails, lift: p.y });
    }
    let embedded = batch.streets.first().is_some_and(|s| s.embedded());
    for start in (0..n).step_by(32) {
        let chrome = Paint::new(
            0xc6c8c8,
            0.18 + 0.07 * hash(start),
            0.94,
            0.,
            if embedded { 83. } else { 0. },
        );
        rails(
            batch,
            &sections[start..=(start + 32).min(n)],
            scale,
            chrome,
            embedded,
        );
    }
    if embedded {
        return;
    }
    let closed = sections[0].center().distance(sections[n].center()) < 0.15 * scale;
    for i in (0..=n).step_by(2) {
        if i == n && closed {
            break;
        }
        let here = &sections[i];
        let p = here.center();
        let x = here.across();
        let flat = x.cross(Vec3::Y).normalize_or(Vec3::Z);
        let prev = if i == 0 && closed {
            n - 1
        } else {
            i.saturating_sub(1)
        };
        let d = sections[(i + 1).min(n)].center() - sections[prev].center();
        let z = (flat * d.xz().length() + Vec3::Y * d.y).normalize_or(flat);
        let frame = frame(p, x, z * scale, scale);
        let wear = hash(i);
        let wood = Paint::new(
            [0x6c4739, 0x745044, 0x634134][(wear * 2.99) as usize],
            0.62 + wear * 0.15,
            0.04,
            0.,
            5.,
        );
        block(
            batch,
            frame,
            Vec3::NEG_Y * 0.01,
            vec3(2.52 + 0.06 * wear, 0.11, 0.226 + 0.022 * hash(i + 1)),
            wood,
        );
        if i % 32 == 0 && i > 0 && i < n {
            for side in [-1., 1.] {
                let plate = vec3(side * (HALF_GAUGE + 0.064), 0.067, 0.);
                block(batch, frame, plate, vec3(0.02, 0.043, 0.41), GIRDER);
                for dz in [-0.126, 0.126] {
                    block(
                        batch,
                        frame,
                        plate + vec3(side * 0.015, 0., dz),
                        vec3(0.016, 0.028, 0.028),
                        BOLT,
                    );
                }
            }
        }
        if here.lift > 0.37 * scale && frame.y_axis.y > 0.7 * scale && (i % 20 == 0 || i == n) {
            block(
                batch,
                frame,
                Vec3::NEG_Y * 0.44,
                vec3(2.18, 0.18, 0.58),
                GIRDER,
            );
            let bottom = ground(p.xz()) - 0.08 * scale;
            let top = p.y - 0.43 * scale;
            if bottom < top {
                batch.block(
                    p.with_y((bottom + top) * 0.5),
                    vec3(0.68 * scale, top - bottom, 0.68 * scale),
                    Paint::stone(0x716768),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::railpath::{Path, Travel};

    #[test]
    fn runs_on_the_treads_over_a_banked_grade() {
        let height = |p: Vec2| 1. + 0.33 * p.x + 0.26 * p.y;
        let mut batch = Batch::default();
        let scale = 1.6;
        let path = Path::new(&[[0., 0.4, 0.], [0., 2.65, 25.]], Travel::Shuttle, true).unwrap();
        draw(&path, scale, height, &mut batch);
        let mut sides = [false; 2];
        for part in &batch.opaque[&Shape::Block] {
            if part.params[1] < 0.9 {
                continue;
            }
            for end in [-0.5, 0.5] {
                let p = part.transform.transform_point3(vec3(0., 0.5, end));
                sides[usize::from(p.x > 0.)] = true;
                assert!((p.x.abs() - 0.753 * scale).abs() < 0.0001);
                assert!(
                    (p.y - height(p.xz()) - 0.4 - 0.09 * p.z - (0.09 + 0.436 - 0.411) * scale)
                        .abs()
                        < 0.0001
                );
            }
        }
        assert!(sides.iter().all(|&present| present));
    }

    #[test]
    fn follows_a_complete_turn_without_duplicate_sleepers_or_floating_piers() {
        let r = 4.;
        let mut batch = Batch::default();
        let points: [_; 32] = std::array::from_fn(|i| {
            let (sin, cos) = (std::f32::consts::TAU * i as f32 / 32.).sin_cos();
            [-r * cos, 2., r * sin]
        });
        let path = Path::new(&points, Travel::Loop, true).unwrap();
        draw(&path, 1., |_| -0.4, &mut batch);
        let mut ties = Vec::new();
        let mut supports = 0;
        for part in &batch.opaque[&Shape::Block] {
            let m = part.transform;
            assert!(m.is_finite() && m.determinant() > 0.);
            if part.params[3] == 5. {
                let p = m.w_axis.truncate();
                assert!(ties.iter().all(|old: &Vec3| old.distance(p) > 0.55));
                ties.push(p);
            } else if part.params[1] >= 0.9 {
                let p = m.transform_point3(Vec3::Y * 0.5);
                assert!(((p.xz().length() - r).abs() - 0.753).abs() < 0.012);
                assert!((p.y - 1.715).abs() < 0.0001);
            } else if m.y_axis.y > 1. {
                assert!(m.transform_point3(Vec3::NEG_Y * 0.5).y <= -0.4);
                supports += 1;
            }
        }
        assert!(ties.len() >= 34 && supports >= 3);
    }

    #[test]
    fn vertical_climb_has_both_rails_and_no_collapsed_transforms() {
        let mut batch = Batch::default();
        let path = Path::new(&[[0.; 3], [0., 10., 0.]], Travel::Once, true).unwrap();
        draw(&path, 1., |_| 0., &mut batch);
        let blocks = &batch.opaque[&Shape::Block];
        assert!(
            blocks
                .iter()
                .all(|b| b.transform.is_finite() && b.transform.determinant() > 0.)
        );
        assert!(blocks.iter().filter(|b| b.params[1] >= 0.9).count() >= 2);
    }

    #[test]
    fn long_curves_stay_bounded_and_straights_share_spans() {
        let line = Path::new(&[[0.; 3], [0., 0., 100.]], Travel::Once, true).unwrap();
        let points: [_; 64] = std::array::from_fn(|i| [25. * (i as f32).sin(), 3., i as f32 * 16.]);
        let long = Path::new(&points, Travel::Once, true).unwrap();
        for (path, limit) in [(line, 340), (long, 3600)] {
            let mut batch = Batch::default();
            draw(&path, 1., |_| 0., &mut batch);
            let n = batch.opaque[&Shape::Block].len();
            assert!((1..=limit).contains(&n), "{n} instances");
            assert!(batch.alpha.is_empty());
        }
    }
}
