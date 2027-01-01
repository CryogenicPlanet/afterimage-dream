//! Grow every hairstyle from the scalp at load. Each lock is a tapered ribbon
//! that leaves the skin, follows a direction combed around the skull, rests on
//! the hair and shoulders beneath it and then hangs. The ribbon carries its own
//! strand direction, so highlights bend with the lay of the hair.
use super::{Part, SkinVertex, on_head, smooth};
use crate::geometry::hash;
use anyhow::{Result, ensure};
use glam::{Quat, Vec3, vec3};
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

mod sheet;
mod styles;
pub use sheet::{LOCKS, sheet};
use styles::{Style, style};

const HEAD: u8 = 26;
const NECK: u8 = 25;
const CHEST: u8 = 4;
/// The largest side of a cell in the lookup of nearby skin.
const CELL: f32 = 0.018;

/// Columns of the strand sheet.
#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(u8)]
enum Lock {
    Dense,
    Body,
    Loose,
    Ends,
    Wisp,
    Single,
    Coil,
    Frizz,
}

struct Rng(usize);
impl Rng {
    fn next(&mut self) -> f32 {
        self.0 += 1;
        hash(self.0)
    }
    fn span(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next()
    }
}

/// The skin and clothing that hair can rest on, and a frame for the skull.
struct Head {
    centre: Vec3,
    chin: f32,
    points: Vec<(Vec3, Vec3)>,
    cells: HashMap<[i32; 3], Vec<u32>>,
    /// Scalp triangles with their running area.
    scalp: Vec<(f32, [(Vec3, Vec3); 3])>,
}

fn cell(p: Vec3) -> [i32; 3] {
    (p / CELL).floor().to_array().map(|x| x as i32)
}

/// Degrees around from the face and up from the level of the ears.
fn bearing(d: Vec3) -> (f32, f32) {
    let d = d.normalize_or(Vec3::Y);
    (
        d.x.abs().atan2(d.z).to_degrees(),
        d.y.clamp(-1., 1.).asin().to_degrees(),
    )
}

/// Height of the hairline in degrees: across the forehead, in at the temple,
/// down the sideburn, over the ear and down to the nape.
fn hairline(az: f32, s: &Style) -> f32 {
    let (recede, sideburn) = (s.recede, s.sideburn);
    let mut line = [
        (0., 25. + 0.35 * recede),
        (16., 26. + 0.6 * recede),
        (34., 26. + recede),
        (48., 22. + 0.8 * recede),
        (58., 13. + 0.3 * recede),
        (66., 5.),
        (71., sideburn),
        (79., sideburn),
        (83., -4.),
        (97., -2.),
        (108., -7.),
        (114., -19.),
        (126., -35.),
        (150., -41.),
        (180., -39.),
    ];
    if s.gather.is_some() {
        // Nothing falls over the temples of hair that is drawn back, so it has
        // to grow there itself, and in front of the ears.
        line[..9].copy_from_slice(&[
            (0., 24.),
            (30., 23.),
            (43., 16.),
            (53., 7.),
            (60., -1.),
            (66., -9.),
            (72., -15.),
            (80., -15.),
            (84., -4.),
        ]);
    }
    let at = line
        .partition_point(|&(a, _)| a < az)
        .clamp(1, line.len() - 1);
    let ((a, x), (b, y)) = (line[at - 1], line[at]);
    x + (y - x) * smooth(a, b, az)
}

impl Head {
    fn new(v: &[SkinVertex], i: &[u16], parts: &[Part], height: f32, s: &Style) -> Self {
        let mut points = vec![];
        let mut skin = &i[..0];
        let mut rest = i;
        for p in parts {
            let (own, next) = rest.split_at(p.indices);
            rest = next;
            if p.kind == "skin" {
                skin = own;
            }
            if matches!(p.kind.as_str(), "skin" | "suit" | "dress" | "bridal") {
                let mut own: Vec<_> = own.to_vec();
                own.sort_unstable();
                own.dedup();
                for i in own {
                    let v = &v[i as usize];
                    if v.pos[1] > 0.55 * height {
                        points.push((
                            Vec3::from(v.pos),
                            Vec3::from(v.normal).normalize_or(Vec3::Y),
                        ));
                    }
                }
            }
        }
        let head = || {
            skin.iter()
                .map(|&i| &v[i as usize])
                .filter(|v| v.pos[1] > 0.86 * height && on_head(v) > 0.5)
                .map(|v| Vec3::from(v.pos))
        };
        let top = head().map(|p| p.y).fold(0., f32::max);
        let chin = head()
            .filter(|p| p.z > 0.09 && p.x.abs() < 0.01)
            .map(|p| p.y)
            .fold(f32::INFINITY, f32::min);
        let middle = |lo: f32, hi: f32| {
            head().filter(move |p| p.x.abs() < 0.02 && (lo..hi).contains(&(top - p.y)))
        };
        let back = middle(0.03, 0.12).map(|p| p.z).fold(0., f32::min);
        let front = middle(0.055, 0.075).map(|p| p.z).fold(0., f32::max);
        let centre = vec3(0., top - 0.095, 0.5 * (front + back));
        let mut cells: HashMap<_, Vec<u32>> = HashMap::new();
        for (i, (p, _)) in points.iter().enumerate() {
            cells.entry(cell(*p)).or_default().push(i as u32);
        }
        let mut head = Self {
            centre,
            chin,
            points,
            cells,
            scalp: vec![],
        };
        let mut area = 0.;
        for t in skin.as_chunks::<3>().0 {
            let t = t.map(|i| {
                let v = &v[i as usize];
                (
                    Vec3::from(v.pos),
                    Vec3::from(v.normal).normalize_or(Vec3::Y),
                )
            });
            let mid = (t[0].0 + t[1].0 + t[2].0) / 3.;
            let out = (mid - centre).normalize_or(Vec3::Y);
            // The lining of the mouth and the back of an ear face inward.
            if head.density(s, mid) > 0. && t.iter().all(|(_, n)| n.dot(out) > 0.35) {
                area += 0.5 * (t[1].0 - t[0].0).cross(t[2].0 - t[0].0).length();
                head.scalp.push((area, t));
            }
        }
        head
    }

    /// How thickly hair grows out of the skin at a point.
    fn density(&self, s: &Style, p: Vec3) -> f32 {
        let d = p - self.centre;
        if d.length() > 0.135 {
            return 0.;
        }
        let (az, el) = bearing(d);
        // Every hairline wanders a little.
        let stray = 1.4 * (d.x * 310. + 2. * s.seed).sin() + 0.9 * (d.x * 730. + d.y * 280.).sin();
        let over = el - hairline(az, s) - stray;
        smooth(-2.5, 6., over)
    }

    /// Distance to the nearest skin or cloth, its outward side, and whether
    /// anything was within reach.
    fn near(&self, p: Vec3) -> Option<(f32, Vec3)> {
        let at = cell(p);
        let mut near = [(f32::INFINITY, 0u32); 4];
        for x in -1..=1 {
            for y in -1..=1 {
                for z in -1..=1 {
                    let Some(list) = self.cells.get(&[at[0] + x, at[1] + y, at[2] + z]) else {
                        continue;
                    };
                    for &i in list {
                        let d = self.points[i as usize].0.distance_squared(p);
                        if d < near[3].0 {
                            near[3] = (d, i);
                            near.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
                        }
                    }
                }
            }
        }
        if !near[0].0.is_finite() {
            return None;
        }
        let (mut dist, mut side, mut sum) = (0., Vec3::ZERO, 0.);
        for (d, i) in near.into_iter().filter(|n| n.0.is_finite()) {
            let (q, n) = self.points[i as usize];
            let w = 1. / (d + 4e-6);
            dist += (p - q).dot(n) * w;
            side += n * w;
            sum += w;
        }
        Some((dist / sum, side.normalize_or(Vec3::Y)))
    }

    fn root(&self, r: &mut Rng) -> (Vec3, Vec3) {
        let a = r.next() * self.scalp.last().map_or(0., |t| t.0);
        let at = self.scalp.partition_point(|t| t.0 < a);
        let t = &self.scalp[at.min(self.scalp.len() - 1)].1;
        let x = r.next().sqrt();
        let y = r.next();
        let w = [1. - x, x * (1. - y), x * y];
        let p = t[0].0 * w[0] + t[1].0 * w[1] + t[2].0 * w[2];
        let n = t[0].1 * w[0] + t[1].1 * w[1] + t[2].1 * w[2];
        (p, n.normalize_or(Vec3::Y))
    }
}

/// One ribbon along its centre line.
struct Strip {
    line: Vec<Vec3>,
    /// The side the ribbon shows.
    face: Vec<Vec3>,
    half: f32,
    /// How far from the skin it has spread to its full width.
    spread: f32,
    lock: Lock,
    /// Share of the ribbon, from the tip, that swings free of the skull.
    free: f32,
    /// Turn to the camera instead of lying on the head.
    fine: bool,
}

/// Steer along the great circle from one direction on the skull to another.
fn toward(d: Vec3, goal: Vec3) -> Vec3 {
    (goal - d * d.dot(goal)).normalize_or_zero()
}

/// Lay a ribbon's face along its path and roll it a little.
fn faces(head: &Head, line: &[Vec3], roll: f32) -> Vec<Vec3> {
    let last = line.len() - 1;
    (0..=last)
        .map(|k| {
            let t = (line[(k + 1).min(last)] - line[k.saturating_sub(1)]).normalize_or(Vec3::NEG_Y);
            // Neighbours that share a smooth normal share one highlight.
            let hull = ((line[k] - head.centre) * vec3(1., 0.25, 1.)).normalize_or(Vec3::Z);
            let out = head.near(line[k]).map_or(hull, |(_, n)| {
                let round = (line[k] - head.centre).normalize_or(n);
                (n * 0.4 + round * 0.6).normalize_or(n)
            });
            let n = out.reject_from_normalized(t);
            Quat::from_axis_angle(t, roll) * n.try_normalize().unwrap_or(t.any_orthonormal_vector())
        })
        .collect()
}

impl Head {
    /// Follow one lock from its root.
    fn grow(&self, s: &Style, r: &mut Rng) -> Option<Strip> {
        let (root, n) = self.root(r);
        let d0 = (root - self.centre).normalize_or(Vec3::Y);
        let dens = self.density(s, root);
        if r.next() > dens * s.thinning(d0) {
            return None;
        }
        let (az, el) = bearing(d0);
        // Nothing lies over the skin where the flow begins, so plant it closer.
        let over = el - hairline(az, s);
        // Short hair covers little more than its own root.
        let place = s.place(az, el);
        let fill = 0.55 - 0.33 * smooth(0.04, 0.12, place.length);
        if r.next() > fill + (1. - fill) * s.source(d0, over) {
            return None;
        }
        let len = place.length * r.span(0.80, 1.10);
        let count = ((len / place.step).ceil() as usize).clamp(2, 24);
        let step = len / count as f32;
        let long = count > 6;
        // Neighbours share a wave, a lift and a phase. Strays differ.
        let clump = |k: f32| {
            (d0.x * 11. * k + s.seed).sin()
                + (d0.y * 13. * k + 1.7 * s.seed).sin()
                + (d0.z * 12. * k + 2.9 * s.seed).sin()
        };
        let stray = r.next();
        let layer = r.span(0.35, 1.) * (1. + 0.10 * clump(1.6));
        let phase = 1.5 * clump(0.8) + 1.6 * stray;
        let side = if d0.x.abs() < 0.03 {
            (stray - 0.5).signum()
        } else {
            d0.x.signum()
        };
        let mut p = root - n * 0.001;
        let mut dir = (n * place.rise + s.comb(d0, az, el, r)).normalize_or(n);
        let mut line = vec![p];
        let mut free = 0;
        let mut travel = 0.;
        while travel < 0.98 * len {
            // It bends most where it leaves the skin.
            let step = step
                * if long {
                    0.5 + 0.5 * smooth(0.5, 3., travel / step)
                } else {
                    1.
                };
            travel += step;
            let u = travel / len;
            let d = (p - self.centre).normalize_or(Vec3::Y);
            let (az, el) = bearing(d);
            // Pins hold it all the way down to the nape.
            let held = if s.gather.is_some() {
                1.
            } else {
                smooth(-52., -20., el)
            };
            let lay = s.comb(d, az, el, r) * held + Vec3::NEG_Y * (1. - held + s.weight * u);
            dir = (dir * place.stiff + lay * (1. - place.stiff)).normalize_or(dir);
            p += dir * step;
            let limit = self.centre.y + s.brow + 0.006 * (stray - 0.5);
            if s.brow > 0. && az < 56. {
                // A fringe is cut over the eyes.
                if p.y < limit {
                    let last = line[line.len() - 1];
                    line.push(last.lerp(p, ((last.y - limit) / (last.y - p.y)).clamp(0., 1.)));
                    break;
                }
            } else {
                p = self.clear_face(s, p, side);
            }
            // Hair rooted further back up the flow lies over what it passes.
            let cover = 0.0018 + place.loft * layer * (1. - (-travel / 0.016).exp());
            if let Some((gap, out)) = self.near(p) {
                if gap < cover {
                    p += out * (cover - gap);
                } else if d.y > 0. || s.gather.is_some() {
                    p -= out * (gap - cover).min(0.6 * step) * place.cling;
                }
                if gap > cover + 0.004 && d.y < 0.05 {
                    free += 1;
                }
            } else {
                free += 1;
            }
            line.push(p);
            if s.cut
                .is_some_and(|c| p.y < self.chin + c + 0.012 * (stray - 0.5))
            {
                break;
            }
            if let Some(goal) = s.gather
                && (p - self.centre).normalize_or(Vec3::Y).dot(goal) > 0.965
            {
                // Tuck the end under the knot.
                let end = self.centre + goal * (p - self.centre).length();
                line.push(p.lerp(end, 0.8) - goal * 0.002);
                break;
            }
        }
        // One hair alone across a forehead looks like a scratch.
        if line.len() < 3 || (s.brow == 0. && line.iter().any(|&p| self.on_face(s, p))) {
            return None;
        }
        self.wave(&mut line, s.wave.0 * r.span(0.7, 1.2), s.wave.1, phase);
        let (lock, wide) = s.ribbon(place.width, stray);
        // Hair is finer and thinner where the skin begins, so the line of
        // the roots never shows. Drawn back, it hides nothing.
        let edge = dens < 0.95;
        let fine = if s.gather.is_some() {
            0.22 + 0.78 * dens * dens
        } else {
            0.40 + 0.60 * dens
        };
        let roll = r.span(-0.07, 0.07);
        Some(Strip {
            face: faces(self, &line, roll),
            free: free as f32 / line.len() as f32,
            half: 0.5 * wide * r.span(0.75, 1.2) * fine,
            spread: if s.gather.is_some() { 0.05 } else { 0.018 },
            lock: match lock {
                Lock::Coil => lock,
                _ if edge && stray < 0.6 * (1.4 - dens) => Lock::Wisp,
                _ if edge => Lock::Loose,
                _ => lock,
            },
            fine: false,
            line,
        })
    }

    /// Whether a point hangs over the forehead or the eyes.
    fn on_face(&self, s: &Style, p: Vec3) -> bool {
        let (az, el) = bearing(p - self.centre);
        az < 58. && el < hairline(az, s) - 3. && el > -50.
    }

    /// Long hair parts around a face instead of falling over it.
    fn clear_face(&self, s: &Style, p: Vec3, side: f32) -> Vec3 {
        let d = p - self.centre;
        let (az, el) = bearing(d);
        let keep = if s.gather.is_some() { 44. } else { 60. } * smooth(23., 8., el);
        if az >= keep {
            return p;
        }
        let turn = (keep - az).min(13.).to_radians();
        let side = if az < 12. { side } else { d.x.signum() };
        self.centre + Quat::from_rotation_y(side * turn) * d
    }

    /// Bend a path sideways and out from the head in a loose helix.
    fn wave(&self, line: &mut [Vec3], amp: f32, length: f32, phase: f32) {
        if amp <= 0. {
            return;
        }
        let rest = line.to_vec();
        let mut travel = 0.;
        for k in 1..rest.len() {
            travel += rest[k].distance(rest[k - 1]);
            let t = (rest[(k + 1).min(rest.len() - 1)] - rest[k - 1]).normalize_or(Vec3::NEG_Y);
            let out = self
                .near(rest[k])
                .map_or((rest[k] - self.centre).normalize_or(Vec3::Z), |n| n.1)
                .reject_from_normalized(t)
                .normalize_or(t.any_orthonormal_vector());
            let a = phase + TAU * travel / length;
            let grown = amp * smooth(0., 0.6 * length, travel);
            line[k] += grown * (t.cross(out) * a.sin() + 0.3 * out * a.cos());
        }
    }

    /// One springy tuft of coiled hair, standing out from the scalp.
    fn tuft(&self, s: &Style, r: &mut Rng) -> Option<Strip> {
        let (root, n) = self.root(r);
        if r.next() > self.density(s, root) {
            return None;
        }
        let d = (root - self.centre).normalize_or(Vec3::Y);
        let (az, el) = bearing(d);
        let place = s.place(az, el);
        let wild = vec3(r.span(-1., 1.), r.span(-1., 1.), r.span(-1., 1.)) * 0.38;
        let along = (n * 0.35 + d * 0.65 + s.comb(d, az, el, r) * 0.25 + wild).normalize_or(n);
        // Tufts begin at every depth, so no gap shows through to the skin.
        // Cropped hair turns tighter.
        let full = smooth(0.016, 0.038, place.length);
        let start = place.length * 0.45 * full * r.next();
        let len = (place.length - start) * r.span(0.75, 1.08);
        // The curls are on the sheet. The card only stands up and leans over.
        let steps = if full > 0.5 { 4 } else { 2 };
        let lean = vec3(r.span(-1., 1.), r.span(-1.4, 0.4), r.span(-1., 1.)) * 0.35;
        let line: Vec<_> = (0..=steps)
            .map(|k| {
                let u = k as f32 / steps as f32;
                root + n * (start - 0.001) + (along + lean * u) * (len * u)
            })
            .collect();
        let roll = r.next() * PI;
        Some(Strip {
            face: faces(self, &line, roll),
            line,
            half: 0.0032 + 0.0030 * full,
            spread: 0.004,
            lock: if r.next() < 0.55 {
                Lock::Coil
            } else {
                Lock::Frizz
            },
            free: 0.,
            fine: false,
        })
    }

    /// A knot of rolled hair: tubes looped around a centre, wound with ribbons.
    fn knot(&self, s: &Style, r: &mut Rng, out: &mut Vec<Strip>) {
        let Some(knot) = s.knot else { return };
        let goal = s.gather.unwrap_or(Vec3::NEG_Z).normalize();
        let at = self.centre + goal * knot.away + vec3(0., knot.lift, 0.);
        let axis = (goal + vec3(0., 0.25, 0.)).normalize();
        let (x, y) = axis.any_orthonormal_pair();
        for roll in 0..knot.rolls {
            let ring = roll as f32 / knot.rolls as f32;
            let inner = roll % 3 == 0;
            // Each roll is an arc of a ring that starts under the last one.
            let from = TAU * (ring * 2.618 + 0.13 * r.next());
            let sweep = r.span(1.7, 2.7) * if inner { 1.4 } else { 1. };
            let reach = knot.radius * if inner { 0.34 } else { r.span(0.60, 0.72) };
            let tube = knot.radius * if inner { 0.42 } else { r.span(0.36, 0.44) };
            let height = knot.radius * if inner { 0.42 } else { r.span(-0.05, 0.20) };
            let tilt = r.span(-0.25, 0.25);
            const AROUND: usize = 9;
            for k in 0..AROUND {
                let a0 = TAU * (k as f32 + 0.6 * r.next()) / AROUND as f32;
                let steps = 9;
                let twist = r.span(0.7, 1.3);
                let (mut line, mut face) = (vec![], vec![]);
                for q in 0..=steps {
                    let u = q as f32 / steps as f32;
                    let a = from + sweep * u;
                    let radial = x * a.cos() + y * a.sin();
                    let taper = (PI * (0.10 + 0.82 * u)).sin().powf(0.45);
                    let round = a0 + twist * u;
                    let normal = radial * round.cos() + axis * round.sin();
                    let core =
                        at + radial * reach + axis * (height + tilt * knot.radius * (u - 0.5));
                    line.push(core + normal * tube * taper);
                    face.push(normal);
                }
                out.push(Strip {
                    line,
                    face,
                    half: 0.5 * tube * r.span(0.85, 1.25),
                    spread: 0.05,
                    lock: if r.next() < 0.55 {
                        Lock::Dense
                    } else {
                        Lock::Body
                    },
                    free: 0.,
                    fine: false,
                });
            }
        }
    }

    /// Hair drawn through a tie and left to hang from the back of the head.
    fn tail(&self, s: &Style, r: &mut Rng, out: &mut Vec<Strip>) {
        let Some(tail) = s.tail else { return };
        let goal = s.gather.unwrap_or(Vec3::NEG_Z).normalize();
        let tie = self.centre + goal * 0.108;
        for k in 0..tail.locks {
            let a = r.next() * TAU;
            let spread = r.next().sqrt();
            let mut p = tie + (Vec3::X * a.cos() + Vec3::Y * a.sin()) * 0.008 * spread;
            let mut dir =
                (goal * 0.9 + Vec3::Y * r.span(-0.1, 0.5) + Vec3::X * 0.6 * spread * a.cos())
                    .normalize();
            let len = tail.length * r.span(0.72, 1.05);
            let count = 13;
            let step = len / count as f32;
            let mut line = vec![p];
            for _ in 0..count {
                dir = (dir * 0.62 + Vec3::NEG_Y * 0.38).normalize_or(dir);
                p += dir * step;
                let cover = 0.006 + 0.026 * spread * (0.5 + 0.5 * a.sin());
                if let Some((gap, n)) = self.near(p)
                    && gap < cover
                {
                    p += n * (cover - gap);
                }
                line.push(p);
            }
            self.wave(
                &mut line,
                s.wave.0 * 1.3,
                s.wave.1,
                0.7 * (k % 5) as f32 + a,
            );
            let (lock, wide) = s.ribbon(0.013, r.next());
            let roll = r.span(-0.8, 0.8);
            out.push(Strip {
                face: faces(self, &line, roll),
                line,
                half: 0.5 * wide,
                spread: 0.05,
                lock,
                free: 1.,
                fine: false,
            });
        }
    }

    /// Strands that stand clear of the rest and fine hairs along the edge.
    fn strays(&self, s: &Style, r: &mut Rng, out: &mut Vec<Strip>) {
        let mut left = s.strays;
        for _ in 0..s.strays * 12 {
            if left == 0 {
                break;
            }
            let (root, n) = self.root(r);
            let d = (root - self.centre).normalize_or(Vec3::Y);
            let (az, el) = bearing(d);
            let dens = self.density(s, root);
            // Loose ends on a bare neck read as scratches. At the temples they
            // carry the edge of drawn hair out over the skin.
            let drawn = s.gather.is_some();
            let temple = drawn && az < 82.;
            if dens < if temple { 0.10 } else { 0.40 }
                || (drawn && !temple && (el < -8. || d.z < -0.3 && el < 15.))
            {
                continue;
            }
            // So do fine hairs along the edge of coiled hair.
            let edge = dens < 0.75;
            if edge && s.coiled {
                continue;
            }
            if r.next() < if edge { 0. } else { 0.55 } {
                continue;
            }
            left -= 1;
            let place = s.place(az, el);
            let len = if edge {
                r.span(0.012, 0.034).min(place.length)
            } else {
                (place.length * r.span(0.5, 1.)).min(0.17)
            };
            let steps = if edge { 4 } else { 9 };
            let step = len / steps as f32;
            let rise = if edge { 0.35 } else { r.span(0.05, 0.25) };
            let mut dir = (n * rise + s.comb(d, az, el, r)).normalize_or(n);
            let mut p = root;
            let mut line = vec![p];
            let lift = if edge {
                0.002
            } else {
                place.loft * r.span(1.05, 1.25) + 0.002
            };
            let hang = if s.gather.is_some() {
                0.
            } else {
                0.7 * s.weight
            };
            let bend = vec3(r.span(-1., 1.), r.span(-0.7, 0.4), r.span(-1., 1.)) * 0.11;
            for k in 1..=steps {
                let d = (p - self.centre).normalize_or(Vec3::Y);
                let (az, el) = bearing(d);
                let down = Vec3::NEG_Y * (hang * k as f32 / steps as f32);
                dir = (dir * 0.62 + s.comb(d, az, el, r) * 0.38 + bend + down).normalize_or(dir);
                p += dir * step;
                let cover = lift * smooth(0., 0.5, k as f32 / steps as f32);
                if let Some((gap, out)) = self.near(p) {
                    p += out * (cover - gap).clamp(-0.3 * step, 0.03);
                }
                if !edge {
                    p = self.clear_face(s, p, d.x.signum());
                }
                line.push(p);
            }
            if !edge && line.iter().any(|&p| self.on_face(s, p)) {
                continue;
            }
            out.push(Strip {
                face: faces(self, &line, 0.),
                line,
                half: if edge { 0.0032 } else { r.span(0.0010, 0.0026) },
                spread: 0.05,
                lock: if s.coiled {
                    Lock::Frizz
                } else if edge {
                    Lock::Wisp
                } else {
                    Lock::Single
                },
                free: if edge { 0. } else { 0.4 },
                fine: true,
            });
        }
    }
}

/// Replace the fitted cap with grown locks, stain the scalp beneath them
/// and return the length of the independently drawable face prefix.
pub fn grow(
    v: &mut Vec<SkinVertex>,
    i: &mut Vec<u16>,
    parts: &mut [Part],
    id: usize,
    height: f32,
) -> Result<usize> {
    let s = style(id);
    let head = Head::new(v, i, parts, height, &s);
    ensure!(!head.scalp.is_empty(), "No scalp on wardrobe {id}");
    let mut r = Rng(id * 100_003 + 7);
    let mut strips = vec![];
    let halo = s.coiled && s.gather.is_none();
    for _ in 0..s.locks * 12 {
        if strips.len() == s.locks {
            break;
        }
        strips.extend(if halo {
            head.tuft(&s, &mut r)
        } else {
            head.grow(&s, &mut r)
        });
    }
    head.knot(&s, &mut r, &mut strips);
    head.tail(&s, &mut r, &mut strips);
    let solid = strips.len();
    head.strays(&s, &mut r, &mut strips);
    // Any run of the list has to be an even sample of the head.
    for k in (1..solid).rev() {
        strips.swap(k, (r.next() * k as f32) as usize);
    }
    let depth = Depth::of(&strips);
    let (part, rest) = parts.split_last_mut().expect("wardrobe parts");
    ensure!(part.kind == "hair", "No hair on wardrobe {id}");
    let first = i.len() - part.indices;
    i.truncate(first);
    let face = drop_unused(v, i, rest);
    let skin = v.len();
    for strip in &strips {
        let base = v.len();
        ensure!(
            base + 2 * strip.line.len() <= u16::MAX as usize,
            "Hair exceeds the wardrobe vertex limit"
        );
        let base = base as u16;
        emit(&head, strip, &depth, v);
        for ring in 0..strip.line.len() as u16 - 1 {
            let a = base + 2 * ring;
            i.extend_from_slice(&[a, a + 1, a + 2, a + 2, a + 1, a + 3]);
        }
    }
    part.indices = i.len() - first;
    part.albedo = "strands".into();
    part.normal = None;
    for v in &mut v[..skin] {
        if on_head(v) > 0. && v.uv[0] > 0.6 {
            // Skin has no other use for the length of its open direction.
            let d = Vec3::from(v.pos);
            let n = Vec3::from(v.normal).dot((d - head.centre).normalize_or(Vec3::Y));
            let grown = head.density(&s, d) * smooth(0.1, 0.5, n) * s.stain;
            for c in &mut v.open[..3] {
                *c = (*c as f32 * (1. - 0.5 * grown)).round() as i8;
            }
        }
    }
    Ok(face)
}

/// The hair of the scan, and the legs under a long skirt, take up vertices
/// that no triangle needs any more.
/// Keep skin (including teeth), eyes, brows and lashes in a single prefix.
/// A different face then needs no copies of the clothes or hair ribbons and
/// all LODs still address the same indices.
fn drop_unused(v: &mut Vec<SkinVertex>, i: &mut [u16], parts: &[Part]) -> usize {
    let mut place = vec![None; v.len()];
    let mut kept = vec![];
    let mut face = 0;
    for first in [true, false] {
        let mut rest = &mut *i;
        for p in parts {
            let (own, next) = rest.split_at_mut(p.indices);
            rest = next;
            if matches!(p.kind.as_str(), "skin" | "eye" | "brow" | "lash") != first {
                continue;
            }
            for k in own {
                *k = *place[*k as usize].get_or_insert_with(|| {
                    kept.push(v[*k as usize]);
                    (kept.len() - 1) as u16
                });
            }
        }
        if first {
            face = kept.len();
        }
    }
    *v = kept;
    face
}

/// How much hair fills each part of the space around the head.
struct Depth(HashMap<[i32; 3], f32>);
impl Depth {
    const SIZE: f32 = 0.006;
    fn at(p: Vec3) -> [i32; 3] {
        (p / Self::SIZE).floor().to_array().map(|x| x as i32)
    }
    fn of(strips: &[Strip]) -> Self {
        let mut fill: HashMap<_, f32> = HashMap::new();
        for s in strips.iter().filter(|s| !s.fine) {
            for w in s.line.windows(2) {
                let len = w[0].distance(w[1]);
                let steps = (len / (0.5 * Self::SIZE)).ceil().max(1.);
                for k in 0..steps as usize {
                    let p = w[0].lerp(w[1], (k as f32 + 0.5) / steps);
                    *fill.entry(Self::at(p)).or_default() += len / steps * s.half * 2.;
                }
            }
        }
        for area in fill.values_mut() {
            *area /= Self::SIZE * Self::SIZE;
        }
        Self(fill)
    }
    /// Light left after crossing the hair above a point.
    fn open(&self, p: Vec3, out: Vec3) -> f32 {
        let mut mass = 0.;
        for dir in [out, (out + Vec3::Y * 0.8).normalize_or(out)] {
            for k in 1..=5 {
                let q = p + dir * (Self::SIZE * (0.6 + k as f32));
                mass += self.0.get(&Self::at(q)).copied().unwrap_or(0.);
            }
        }
        (-0.30 * mass).exp()
    }
}

/// Where a point along a lock falls on the sheet. Hairs leave the skin over
/// a centimetre and thin out over the last ten, however long the lock.
fn row(travel: f32, len: f32) -> f32 {
    let root = (0.2 * len).min(0.012);
    let tip = (0.55 * len).min(0.10);
    if travel < root {
        0.14 * travel / root
    } else if travel > len - tip {
        1. - 0.5 * (len - travel) / tip
    } else {
        0.14 + 0.36 * (travel - root) / (len - tip - root)
    }
}

fn emit(head: &Head, s: &Strip, depth: &Depth, out: &mut Vec<SkinVertex>) {
    let last = s.line.len() - 1;
    let column = s.lock as u8 as f32;
    // Whole numbers name the lock, the fraction runs across its strands.
    let base = column + LOCKS as f32 * (1. + (hash(out.len() + 31) * 60.).floor());
    let open: Vec<_> = (s.line.iter().zip(&s.face))
        .map(|(&p, &n)| {
            let outward = (p - head.centre).normalize_or(Vec3::Y);
            depth.open(p, (n + outward).normalize_or(outward))
        })
        .collect();
    let len: f32 = s.line.windows(2).map(|w| w[0].distance(w[1])).sum();
    // Short locks point every way. Light finds the round of the head they
    // stand on, or each would catch a lamp of its own.
    let short = match s.lock {
        Lock::Coil | Lock::Frizz => 0.,
        _ => 0.9 * smooth(0.12, 0.05, len),
    };
    let mut travel = 0.;
    for k in 0..=last {
        let u = k as f32 / last as f32;
        if k > 0 {
            travel += s.line[k].distance(s.line[k - 1]);
        }
        let p = s.line[k];
        let along =
            (s.line[(k + 1).min(last)] - s.line[k.saturating_sub(1)]).normalize_or(Vec3::NEG_Y);
        let n = s.face[k];
        let side = along.cross(n).normalize_or(along.any_orthonormal_vector());
        let round = (p - head.centre).normalize_or(n);
        let shade = n.lerp(round, short).normalize_or(n);
        // A lock is gathered at its root and again where its tips meet.
        let grown = smooth(0., (0.22 * len).min(s.spread), travel);
        let half = s.half * (0.30 + 0.70 * grown) * (1. - 0.62 * smooth(0.45, 1., u));
        // Shade turns gradually along a lock.
        let near = &open[k.saturating_sub(2)..(k + 3).min(last + 1)];
        let open = near.iter().sum::<f32>() / near.len() as f32;
        // Shoulders and back carry what rests on them.
        let low = smooth(head.chin + 0.02, head.chin - 0.13, p.y) * smooth(0.2, 0.9, s.free);
        let neck = low * (1. - low);
        let weights = [1. - low, neck, low - neck, 0.];
        for (sign, edge) in [(-1., 0.02), (1., 0.98)] {
            out.push(SkinVertex {
                pos: (p + side * if s.fine { 0. } else { sign * half }).into(),
                // Its length is half the width of the ribbon.
                normal: (shade * half).into(),
                uv: [base + edge, row(travel, len)],
                weights,
                joints: [HEAD, NECK, CHEST, 0],
                open: [
                    (along.x * 127.) as i8,
                    (along.y * 127.) as i8,
                    (along.z * 127.) as i8,
                    // The sign turns a fine strand to the camera.
                    ((open * 126. + 1.) * if s.fine { -1. } else { 1. }) as i8,
                ],
            });
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::{data::Resources, wardrobe::Wardrobe};

    #[test]
    fn every_haircut_covers_the_scalp_and_leaves_the_face_open() {
        let dir = Resources::locate().unwrap().wardrobe;
        for (id, a) in Wardrobe::load(&dir).unwrap().actors().iter().enumerate() {
            let (mut v, mut i) = a.mesh(&dir).unwrap();
            let mut parts = a.parts.clone();
            let bare = v.len();
            let head = Head::new(&v, &i, &parts, a.height, &style(id));
            grow(&mut v, &mut i, &mut parts, id, a.height).unwrap();
            assert_eq!(i.len(), parts.iter().map(|p| p.indices).sum::<usize>());
            let hair = &v[bare..];
            for v in hair {
                assert!((v.weights.iter().sum::<f32>() - 1.).abs() < 1e-5);
                assert!(v.normal.iter().chain(&v.pos).all(|x| x.is_finite()));
            }
            // Solid locks stay clear of the eyes, nose and mouth.
            let masked = |v: &&SkinVertex| {
                let (az, el) = bearing(Vec3::from(v.pos) - head.centre);
                v.open[3] > 0 && az < 25. && (-50. ..-4.).contains(&el)
            };
            assert_eq!(hair.iter().filter(masked).count(), 0, "hair over face {id}");
            // Hair that is drawn back grows from the temples and before the ears.
            let s = style(id);
            for (az, el) in [(56_f32, 8_f32), (64., 4.), (76., -8.)] {
                let (az, el) = (az.to_radians(), el.to_radians());
                for side in [-1., 1.] {
                    let d = vec3(side * az.sin() * el.cos(), el.sin(), az.cos() * el.cos());
                    let grown = head.density(&s, head.centre + 0.1 * d);
                    assert!(s.gather.is_none() || grown > 0.4, "bare temple on {id}");
                }
            }
            // Look out from the middle of the skull in every direction.
            let mut seen = [[false; 12]; 24];
            for v in hair {
                let d = (Vec3::from(v.pos) - head.centre).normalize();
                let turn = (d.x.atan2(d.z) / TAU + 0.5) * 24.;
                let up = (0.5 * d.y + 0.5) * 12.;
                seen[(turn as usize).min(23)][(up as usize).min(11)] = true;
            }
            for (k, column) in seen.iter().enumerate() {
                assert!(column[9] && column[10], "bald patch at {k} on {id}");
            }
        }
    }
}
