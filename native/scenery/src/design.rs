//! Bounded shapes for a live Architect. This accepts data and never executes
//! code or resolves paths. Prepare and validate the whole recipe before a
//! world can replace an object or publish a successful edit.
use crate::{Asset, Detail, model::*};
use serde::{Deserialize, Serialize};

pub mod fill;
mod relief;
mod tips;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Design {
    pub name: String,
    pub parts: Vec<Piece>,
    #[serde(default)]
    pub suspended: bool,
    /// A drive or a second object shares this frame. Moving just the
    /// footprint to the origin would pull its bearings off their mounts.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_origin: bool,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Piece {
    /// Centre of the primitive in local metres. Profiles and paths provide
    /// their own local coordinates so at becomes their translation.
    #[serde(default)]
    pub at: [f32; 3],
    #[serde(default)]
    pub angles: [f32; 3],
    #[serde(default = "one")]
    pub repeat: u8,
    #[serde(default)]
    pub orbit: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub array: Option<PolarArray>,
    pub finish: Material,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// A light source and its level. At 0 it shows its ordinary finish.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glow: Option<f32>,
    pub form: Shape,
}
fn one() -> u8 {
    1
}

#[derive(Clone, PartialEq, Debug, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Material {
    Wood,
    Stone,
    Metal,
    Gold,
    Brass,
    Glass,
    Clear,
    Prism,
    Fibre,
    Opal,
    Porcelain,
    Velvet,
    Canvas,
    Denim,
    Leaf,
    Light,
    Ink,
    Leather,
    Sand,
}
impl Material {
    fn surface(self, rgb: Option<u32>) -> Finish {
        let (name, c, r, m, a, e) = match self {
            Self::Wood => ("walnut", 0x6c402a, 39, 4, 100, 0),
            Self::Stone => ("stone", 0x8b8b8e, 48, 11, 100, 0),
            Self::Metal => ("steel", 0xc2c7d2, 25, 81, 100, 0),
            Self::Gold => ("gilt", 0xd49a4c, 23, 79, 100, 0),
            Self::Brass => ("polished brass", 0xe3ac61, 18, 89, 100, 0),
            Self::Glass => ("blown glass", 0x8dd3dd, 9, 6, 43, 0),
            Self::Clear => ("blown glass", 0xc4e1ec, 9, 6, 9, 0),
            Self::Prism => ("diffraction glass", 0xbbcee9, 8, 9, 64, 0),
            Self::Fibre => ("light fibre", 0xffc281, 19, 6, 72, 0),
            Self::Opal => ("fire opal", 0x96defa, 14, 7, 69, 1),
            Self::Porcelain => ("porcelain", 0xffeddf, 22, 0, 100, 0),
            Self::Velvet => ("velvet", 0x84253d, 68, 0, 100, 0),
            Self::Canvas => ("canvas", 0xb49572, 73, 0, 100, 0),
            Self::Denim => ("canvas", 0x355783, 72, 0, 100, 0),
            Self::Leaf => ("leaf", 0x365635, 61, 0, 100, 0),
            Self::Light => ("filament", 0xffc281, 30, 0, 100, 18),
            Self::Ink => ("shadow", 0x14121c, 74, 1, 100, 0),
            Self::Leather => ("leather", 0x733821, 48, 3, 100, 0),
            Self::Sand => ("sand", 0xd9b975, 82, 0, 100, 0),
        };
        surface(name, rgb.unwrap_or(c), r, m).alpha(a).lit(e)
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", tag = "kind", deny_unknown_fields)]
pub enum Shape {
    Box {
        size: [f32; 3],
        #[serde(default)]
        bevel: f32,
    },
    Oval {
        size: [f32; 3],
    },
    Ring {
        radius: f32,
        tube: f32,
    },
    Turn {
        profile: Vec<(f32, f32)>,
        /// Number of lobes, total twist in degrees and scallop height at the first row.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        flutes: Option<(u8, f32, f32)>,
    },
    Tube {
        path: Vec<[f32; 3]>,
        radius: f32,
        #[serde(default)]
        tip: Option<f32>,
    },
    Sweep {
        /// Centre, two perpendicular radii, and roll in degrees about the tangent.
        sections: Vec<[f32; 6]>,
    },
    Sheet {
        rows: Vec<Vec<[f32; 3]>>,
        thickness: f32,
    },
    /// Closed XY loops. Depth extends equally to either side of Z=0.
    Extrude {
        outline: Vec<[f32; 2]>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        holes: Vec<Vec<[f32; 2]>>,
        thickness: f32,
        #[serde(default)]
        bevel: f32,
    },
    /// Loose contents inside a turned vessel, with rising [radius, y] rows of
    /// its interior. Level is a share of the volume, drain the seconds for
    /// all of it to pass a neck, repose the slope in degrees that grains hold.
    Fill {
        profile: Vec<(f32, f32)>,
        level: f32,
        #[serde(default)]
        drain: f32,
        #[serde(default)]
        repose: f32,
    },
}
pub const MAX_PARTS: usize = 48;
pub const MAX_COPIES: usize = LIMIT;
pub const MAX_BYTES: usize = BYTE_LIMIT;
pub const MAX_TRIANGLES: usize = TRIANGLE_LIMIT;

const LIMIT: usize = 192;
const BYTE_LIMIT: usize = 24 * 1024;
const TRIANGLE_LIMIT: usize = 105_000;
const ENCODED_BYTE_SCAN_CAP: usize = 4 * BYTE_LIMIT;

/// Exact measured cost of a validated craft design (near detail, actual emitted
/// triangles across all shape variants, repeats, and end rounding).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CraftMetrics {
    pub bytes: usize,
    pub parts: usize,
    pub copies: usize,
    pub triangles: usize,
}

struct ByteCounter {
    bytes: usize,
    cap: usize,
}
impl std::io::Write for ByteCounter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.bytes = self.bytes.saturating_add(buf.len());
        if self.bytes > self.cap {
            return Err(std::io::Error::other("cap"));
        }
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
const FLOOR_TOLERANCE: f32 = 0.025;
const JOIN_TOLERANCE: f32 = 0.019;
const BOUNDS: f32 = 7.;
// Each expression is checked before generating indices, even if a later
// expression is the one that makes the whole creation invalid.
fn length(v: f32) -> bool {
    (0.002..=6.).contains(&v)
}
fn xyz(v: &[f32; 3]) -> bool {
    v.iter().all(|x| x.abs() <= BOUNDS)
}

fn centre(s: &[f32; 6]) -> V {
    v(s[0], s[1], s[2])
}

fn valid_sweep(rows: &[[f32; 6]]) -> bool {
    (2..=28).contains(&rows.len())
        && rows.iter().enumerate().all(|(i, s)| {
            let tip = (i == 0 || i + 1 == rows.len()) && s[3] == 0. && s[4] == 0.;
            xyz(&centre(s).to_array())
                && (tip || (length(s[3]) && length(s[4])))
                && s[5].abs() <= 1440.
        })
        && rows.iter().any(|s| s[3] > 0.)
        && rows.windows(2).all(|p| {
            centre(&p[1]).distance(centre(&p[0])) >= 0.002 && (p[1][5] - p[0][5]).abs() <= 360.
        })
        && rows.windows(3).all(|p| {
            // An exact reversal has no unique cross section at the bend.
            let mid = centre(&p[1]);
            (mid - centre(&p[0]))
                .normalize()
                .dot((centre(&p[2]) - mid).normalize())
                > -0.999
        })
}

/// One dense section of a sweep. Both radii are vectors in the plane of the cut.
#[derive(Clone, Copy)]
struct Ring {
    at: V,
    x: V,
    z: V,
    /// Position along the authored spine, for its texture.
    t: f32,
    /// A declared section or part of a rounded end.
    keep: bool,
}

impl Ring {
    fn lerp(self, to: Self, t: f32) -> Self {
        Self {
            at: self.at.lerp(to.at, t),
            x: self.x.lerp(to.x, t),
            z: self.z.lerp(to.z, t),
            t: mix(self.t, to.t, t),
            keep: false,
        }
    }

    /// Error in the surface as a fraction of its narrow radius if this ring
    /// were replaced by a straight run between its neighbours.
    fn deviation(&self, a: &Self, b: &Self) -> f32 {
        let t = self.at.distance(a.at) / a.at.distance(b.at);
        let c = a.lerp(*b, t);
        let moved = self.at.distance(c.at) + self.x.distance(c.x).max(self.z.distance(c.z));
        moved / self.x.length().min(self.z.length())
    }
}

fn sweep_rings(rows: &[[f32; 6]]) -> Vec<Ring> {
    let last = rows.len() - 1;
    let point = |i| centre(&rows[i]);
    let tangent = |i: usize| {
        let a = (point(i) - point(i.saturating_sub(1))).normalize_or_zero();
        let b = (point((i + 1).min(last)) - point(i)).normalize_or_zero();
        (a + b).normalize()
    };
    // Monotone Hermite interpolation rounds shoulders without bulging
    // beyond the requested radii or pinching through zero at a narrow neck.
    let profile = |i: usize| v(rows[i][3], rows[i][4], rows[i][5]);
    let slope = |i: usize| {
        let rate = |j| (profile(j + 1) - profile(j)) / point(j + 1).distance(point(j));
        let a = rate(i.saturating_sub(1));
        let b = rate(i.min(last - 1));
        let mean = |x: f32, y: f32| if x * y > 0. { 2. * x * y / (x + y) } else { 0. };
        v(mean(a.x, b.x), mean(a.y, b.y), mean(a.z, b.z))
    };
    let mut axis = tangent(0);
    let mut width = if axis.x.abs() > 0.95 { V::Z } else { V::X };
    let mut rings = Vec::new();
    for i in 0..last {
        let (p, q) = (point(i), point(i + 1));
        let span = p.distance(q) / 3.;
        let c = [p, p + tangent(i) * span, q - tangent(i + 1) * span, q];
        let (a, b) = (profile(i), profile(i + 1));
        let r = [a, a + slope(i) * span, b - slope(i + 1) * span, b];
        let steps = ((b.z - a.z).abs() / 15.).ceil() as usize;
        let steps = steps.max(if last == 1 { 1 } else { 5 });
        for j in usize::from(i > 0)..=steps {
            let t = j as f32 / steps as f32;
            let d = (c[1] - p)
                .lerp(c[2] - c[1], t)
                .lerp((c[2] - c[1]).lerp(q - c[2], t), t)
                .normalize();
            // Carry the unrolled frame round bends. Applying roll afterwards
            // keeps twist absolute and independent of the sampling density.
            width = Quat::from_rotation_arc(axis, d) * width;
            width = (width - d * d.dot(width)).normalize();
            axis = d;
            let [rx, rz, roll] = bezier(r, t).to_array();
            let x = Quat::from_axis_angle(d, roll.to_radians()) * width;
            rings.push(Ring {
                at: bezier(c, t),
                x: x * rx,
                z: x.cross(d) * rz,
                t: 0.,
                keep: j == 0 || j == steps,
            });
        }
    }
    let n = (rings.len() - 1) as f32;
    for (i, ring) in rings.iter_mut().enumerate() {
        ring.t = i as f32 / n;
    }
    rings
}

/// Depth of the ellipsoid that finishes this end if nothing is fitted to it.
/// Tips, blades, sheets and wires stay as authored. So do a single straight
/// taper and an end that repeats its section, which are cut stock.
fn end_depth(rows: &[[f32; 6]], end: usize) -> Option<f32> {
    let n = rows.len() - 1;
    let (a, b) = [(0, 1), (n, n - 1)].map(|(i, j)| (&rows[i], &rows[j]))[end];
    let (minor, major) = (a[3].min(a[4]), a[3].max(a[4]));
    if n < 2 || minor < 0.006 || a[3..5] == b[3..5] {
        return None;
    }
    // A broad section gets a shallower crown, up to a hemisphere for a round
    // one. Leave the neighbouring section intact, and any lip close to the end.
    let depth = (minor * minor / major).min(centre(a).distance(centre(b)) * 0.6);
    (depth >= minor * 0.25).then_some(depth)
}

/// Replace the last stretch with an ellipsoid ending on the declared centre.
/// Interpolating the existing rings keeps it inside the original solid.
fn dome(rings: &mut Vec<Ring>, depth: f32, steps: usize) {
    let body = rings.clone();
    let at = |mut left: f32| {
        for p in body.windows(2).rev() {
            let length = p[0].at.distance(p[1].at);
            if left <= length {
                return p[1].lerp(p[0], left / length);
            }
            left -= length;
        }
        body[0]
    };
    let mut run = 0.;
    let end = (1..body.len()).rev().find(|&i| {
        run += body[i].at.distance(body[i - 1].at);
        run > depth * 1.02
    });
    rings.truncate(end.unwrap_or(1));
    rings.extend((0..=steps).map(|k| {
        // Shorten the facets toward the pole so its normal meets the axis,
        // more so when there are few of them.
        let a = HALF_PI * (1. - (1. - k as f32 / steps as f32).powf(1. + 2. / steps as f32));
        let ring = at(depth * (1. - a.sin()));
        let scale = if k == steps { 0. } else { a.cos() };
        Ring {
            x: ring.x * scale,
            z: ring.z * scale,
            keep: true,
            ..ring
        }
    }));
}

/// Round the open ends without spending more triangles than the flat caps.
/// The straightest dense rings along the body pay for it. A shape that needs
/// all of them, such as a tight twist, keeps its cut ends.
fn round_ends(rings: &[Ring], depth: [Option<f32>; 2]) -> Option<Vec<Ring>> {
    let limit = rings.len() + depth.iter().flatten().count();
    if limit == rings.len() {
        return None;
    }
    // Give the deeper end the finer curve if there aren't enough for both.
    let first = depth[0] > depth[1];
    let mut steps = (3..=6)
        .rev()
        .flat_map(|a| (3..=a).rev().map(move |b| [a, b]));
    steps.find_map(|[more, less]| {
        let mut rings = rings.to_vec();
        for (end, d) in depth.into_iter().enumerate() {
            rings.reverse();
            if let Some(d) = d {
                dome(&mut rings, d, if first == (end == 0) { more } else { less });
            }
        }
        while rings.len() > limit {
            let (i, error) = (1..rings.len() - 1)
                .filter(|&i| !rings[i].keep)
                .map(|i| (i, rings[i].deviation(&rings[i - 1], &rings[i + 1])))
                .min_by(|a, b| a.1.total_cmp(&b.1))?;
            if error > 0.06 {
                return None;
            }
            rings.remove(i);
        }
        Some(rings)
    })
}

fn sweep(m: &mut Model, paint: Finish, rows: &[[f32; 6]], sides: usize, open: [bool; 2]) {
    let rings = sweep_rings(rows);
    let depth = [0, 1].map(|end| open[end].then(|| end_depth(rows, end)).flatten());
    let rings = round_ends(&rings, depth).unwrap_or(rings);
    let edge = |r: &Ring, u: f32| {
        let (s, c) = (u.fract() * TAU).sin_cos();
        r.x * s + r.z * c
    };
    let n = rings.len() - 1;
    m.mapped(paint, sides, n, true, |u, t| {
        let r = &rings[(t * n as f32).round() as usize];
        (r.at + edge(r, u), [u, r.t])
    });
    // Separate caps keep the rim crisp. A zero-radius tip already closes.
    for i in [0, n] {
        let r = &rings[i];
        if r.x != V::ZERO {
            m.grid(paint, sides, 1, true, |u, t| {
                r.at + edge(r, u) * if i == 0 { t } else { 1. - t }
            });
        }
    }
}

fn sheet_layers(rows: &[Vec<[f32; 3]>], thickness: f32) -> Option<Vec<[V; 2]>> {
    let (w, h) = (rows.first()?.len(), rows.len());
    if !(2..=25).contains(&w)
        || !(2..=25).contains(&h)
        || !(0.001..=0.15).contains(&thickness)
        || !rows.iter().all(|row| row.len() == w && row.iter().all(xyz))
    {
        return None;
    }
    let p = |x: usize, y: usize| V::from_array(rows[y][x]);
    let mut layers = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let du = p((x + 1).min(w - 1), y) - p(x.saturating_sub(1), y);
            let dv = p(x, (y + 1).min(h - 1)) - p(x, y.saturating_sub(1));
            let offset = du.cross(dv).try_normalize()? * (thickness * 0.5);
            layers.push([p(x, y) - offset, p(x, y) + offset]);
        }
    }
    // Reject collapsed cells and local folds, including a thick offset
    // turning inside out on the concave side of a tight bend.
    for y in 0..h - 1 {
        for x in 0..w - 1 {
            let i = y * w + x;
            for tri in [[i, i + 1, i + w], [i + w, i + 1, i + w + 1]] {
                let [a, b, c] = tri.map(|k| layers[k]);
                for side in 0..2 {
                    let n = (b[side] - a[side]).cross(c[side] - a[side]);
                    if [a, b, c]
                        .iter()
                        .any(|[lo, hi]| n.dot(*hi - *lo) <= thickness * 1e-8)
                    {
                        return None;
                    }
                }
            }
        }
    }
    Some(layers)
}

fn sheet(m: &mut Model, paint: Finish, rows: &[Vec<[f32; 3]>], thickness: f32) {
    let layers = sheet_layers(rows, thickness).expect("validated sheet");
    let (w, h) = (rows[0].len() - 1, rows.len() - 1);
    let p = |u: f32, v: f32, side: f32| {
        let x = (u * w as f32).round() as usize;
        let y = (v * h as f32).round() as usize;
        layers[y * (w + 1) + x][side as usize]
    };
    // Keep the same samples on every seam at either distance. Transposing
    // reverses winding without flipping the diagonal of a warped quad.
    let distant = std::mem::take(&mut m.distant);
    m.grid(paint, w, h, false, |u, v| p(u, v, 1.));
    m.mapped(paint, h, w, false, |v, u| (p(u, v, 0.), [u, v]));
    for edge in [0., 1.] {
        m.grid(paint, w, 1, false, |u, t| p(u, edge, (t - edge).abs()));
        m.grid(paint, h, 1, false, |v, t| p(edge, v, 1. - (t - edge).abs()));
    }
    m.distant = distant;
}

struct Prepared {
    paint: Finish,
    /// Ends of a sweep to round.
    open: [bool; 2],
    relief: Option<relief::Relief>,
}

/// Copy one authored part around a line in the assembly frame. A partial
/// fan includes both end stops. A full circle never duplicates its seam.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolarArray {
    pivot: [f32; 3],
    axis: [f32; 3],
    degrees: f32,
}
impl Piece {
    fn copy_frame(&self, copy: u8) -> (Quat, V) {
        if copy == 0 {
            return (Quat::IDENTITY, V::ZERO);
        }
        if let Some(array) = &self.array {
            let count = self.repeat - u8::from(array.degrees.abs() < 360.);
            let angle = array.degrees.to_radians() * copy as f32 / count as f32;
            let q = Quat::from_axis_angle(V::from(array.axis).normalize(), angle);
            let pivot = V::from(array.pivot);
            (q, pivot - q * pivot)
        } else {
            (
                Quat::from_rotation_y(TAU * copy as f32 / self.repeat as f32),
                V::ZERO,
            )
        }
    }

    // Use source indices and fixed vocabulary only. Recipes can contain private text.
    fn label(&self, index: usize, copy: Option<u8>) -> String {
        let kind = match self.form {
            Shape::Box { .. } => "box",
            Shape::Oval { .. } => "oval",
            Shape::Ring { .. } => "ring (hoop)",
            Shape::Turn { .. } => "turn",
            Shape::Tube { .. } => "tube (rod)",
            Shape::Sweep { .. } => "sweep",
            Shape::Sheet { .. } => "sheet",
            Shape::Extrude { .. } => "extrude",
            Shape::Fill { .. } => "fill",
        };
        match copy {
            Some(j) if self.repeat > 1 => format!("parts[{index}] {kind} copy[{j}]"),
            _ => format!("parts[{index}] {kind}"),
        }
    }

    fn geometry_hint(&self) -> String {
        match &self.form {
            Shape::Extrude { outline, holes, .. } => format!(
                "{} outline points and {} holes. Make each loop simple, planar and disjoint.",
                outline.len(),
                holes.len()
            ),
            Shape::Box { size, bevel } => format!(
                "Size {size:?} m, bevel {bevel} m. Use full sizes 0.002–6 m and bevel 0–1 m."
            ),
            Shape::Fill { profile, .. } => format!(
                "{} interior rows. Use 2–26 [radius,y] rows with rising Y, positive radii between the ends, level .02–.98, drain 0–600 s, repose 0–60°.",
                profile.len()
            ),
            Shape::Oval { size } => format!("Size {size:?} m. Use full sizes 0.002–6 m."),
            Shape::Ring { radius, tube } => format!(
                "Radius {radius} m, tube {tube} m. Both must be 0.002–6 m with tube smaller than radius."
            ),
            Shape::Turn { profile, .. } => format!(
                "{} profile rows. Use 2–26, no adjacent duplicates, radius 0–5 m (at least one positive), |Y| ≤7 m. Flutes 2–32, twist ±360°, scallop ±0.5 m.",
                profile.len()
            ),
            Shape::Tube { path, radius, tip } => format!(
                "{} path points, radii {radius} and {} m. Use 2–28 points within ±7 m, no adjacent duplicates, radii 0.002–6 m.",
                path.len(),
                tip.unwrap_or(*radius)
            ),
            Shape::Sweep { sections } => format!(
                "{} sections. Use 2–28 centres within ±7 m, ≥0.002 m apart, no reversals. Radii 0.002–6 m or both zero at a tip only. Roll ±1440°, ≤360° per span.",
                sections.len()
            ),
            Shape::Sheet { rows, thickness } => format!(
                "{} rows, {} columns in first row, thickness {thickness} m. Use a rectangular 2–25 by 2–25 grid within ±7 m, no folds or collapsed cells, thickness 0.001–0.15 m.",
                rows.len(),
                rows.first().map_or(0, Vec::len)
            ),
        }
    }

    fn prepare(
        &self,
        index: usize,
        mut report: Option<&mut CraftReport>,
    ) -> Result<Prepared, &'static str> {
        if self.array.as_ref().is_some_and(|a| {
            !xyz(&a.pivot)
                || !xyz(&a.axis)
                || V::from(a.axis).length_squared() < 1e-8
                || !(0.01..=360.).contains(&a.degrees.abs())
                || self.orbit != 0.
        }) {
            if let Some(r) = report {
                r.hint = format!(
                    "{}. Use a pivot within ±7 m, a unit axis and no radial orbit.",
                    self.label(index, None)
                );
            }
            return Err(
                "Use around(count,pivot,axis,parts,degrees) with a nonzero axis and an arc ±.01–360 degrees.",
            );
        }
        if !(1..=48).contains(&self.repeat)
            || !(0.0..=5.).contains(&self.orbit)
            || !xyz(&self.at)
            || !self.angles.iter().all(|a| a.abs() <= 360.)
        {
            if let Some(r) = report {
                r.hint = format!(
                    "{}. Repeat {} (1–48), orbit {} m (0–5 m), coordinates ±7 m, angles ±360°.",
                    self.label(index, None),
                    self.repeat,
                    self.orbit
                );
            }
            return Err("Invalid placement, angle or radial repeat");
        }
        let mut relief = None;
        let ok = match &self.form {
            Shape::Box { size, bevel } => {
                size.iter().copied().all(length) && (0.0..=1.).contains(bevel)
            }
            Shape::Oval { size } => size.iter().copied().all(length),
            Shape::Ring { radius, tube } => length(*radius) && length(*tube) && tube < radius,
            Shape::Turn { profile, flutes } => {
                (2..=26).contains(&profile.len())
                    && flutes.is_none_or(|(n, a, h)| {
                        (2..=32).contains(&n) && a.abs() <= 360. && h.abs() <= 0.5
                    })
                    && profile
                        .iter()
                        .all(|(r, y)| (0.0..=5.).contains(r) && y.abs() <= BOUNDS)
                    && profile.windows(2).all(|pair| pair[0] != pair[1])
                    && profile.iter().any(|(r, _)| *r > 0.)
            }
            Shape::Tube { path, radius, tip } => {
                (2..=28).contains(&path.len())
                    && length(*radius)
                    && tip.is_none_or(length)
                    && path.iter().all(xyz)
                    && path.windows(2).all(|p| p[0] != p[1])
            }
            Shape::Sweep { sections } => valid_sweep(sections),
            Shape::Fill {
                profile,
                level,
                drain,
                repose,
            } => fill::valid(profile, *level, *drain, *repose),
            Shape::Sheet { rows, thickness } => sheet_layers(rows, *thickness).is_some(),
            Shape::Extrude {
                outline,
                holes,
                thickness,
                bevel,
            } => {
                let shape = relief::Relief::new(outline, holes, *thickness, *bevel);
                if shape.is_err()
                    && let Some(r) = report.as_deref_mut()
                {
                    r.hint = format!("{}. {}", self.label(index, None), self.geometry_hint());
                }
                relief = Some(shape?);
                true
            }
        };
        if !ok {
            if let Some(r) = report {
                r.hint = format!("{}. {}", self.label(index, None), self.geometry_hint());
            }
            return Err("Malformed geometry");
        }
        let rgb = if let Some(hex) = &self.color {
            let digits = hex.strip_prefix('#').unwrap_or(hex);
            if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
                if let Some(r) = report {
                    r.hint = self.label(index, None);
                }
                return Err("Expected six hex digits");
            }
            Some(u32::from_str_radix(digits, 16).map_err(|_| "Invalid finish")?)
        } else {
            None
        };
        if self.glow.is_some_and(|g| !(0.0..=8.).contains(&g)) {
            if let Some(r) = report {
                r.hint = self.label(index, None);
            }
            return Err("Use a glow of 0–8");
        }
        let mut paint = self.finish.surface(rgb);
        if matches!(self.form, Shape::Fill { .. }) {
            // Glass blends over its contents, so draw them with the solids.
            paint = paint.alpha(100);
        }
        Ok(Prepared {
            paint: self.glow.map_or(paint, |g| paint.powered(g)),
            open: [false; 2],
            relief,
        })
    }
    fn pose(&self) -> (V, Quat) {
        let [x, y, z] = self.angles.map(f32::to_radians);
        (
            V::from_array(self.at) + V::Z * self.orbit,
            Quat::from_euler(glam::EulerRot::YXZ, y, x, z),
        )
    }
    fn draw(&self, m: &mut Model, prepared: &Prepared, large: bool) {
        let paint = prepared.paint;
        let (at, ori) = self.pose();
        for j in 0..self.repeat {
            let (q, offset) = self.copy_frame(j);
            let p = offset + q * at;
            m.apply(p, q * ori, |m| match &self.form {
                Shape::Box { size, bevel } => m.block(paint, V::ZERO, V::from_array(*size), *bevel),
                Shape::Oval { size } => m.oval(
                    paint,
                    V::ZERO,
                    V::from_array(*size) * 0.5,
                    if large && size.iter().any(|&v| v > 0.32) {
                        44
                    } else {
                        20
                    },
                ),
                Shape::Ring { radius, tube } => {
                    m.ring(paint, V::ZERO, *radius, *tube, if large { 96 } else { 40 })
                }
                Shape::Turn { profile, flutes } => {
                    if let Some((count, twist, scallop)) = *flutes {
                        // An even number of samples per flute retains both its
                        // crest and its metal seam when alternate columns drop.
                        let n = count as usize;
                        let sides = n * if n < 8 { 16 } else { 8 };
                        let rows = profile.len() - 1;
                        m.mapped(paint, sides, rows, true, |u, t| {
                            let (r, y) = profile[(t * rows as f32).round() as usize];
                            let a = u.fract() * TAU + t * twist.to_radians();
                            let lobe = if r == 0. {
                                0.
                            } else {
                                (u * n as f32 * PI).sin().powi(2)
                            };
                            let radius = r * (1. + lobe * (0.51 / n as f32).min(0.13));
                            let rise = scallop * (1. - t).powi(5) * lobe;
                            (radial(a) * radius + V::Y * (y + rise), [u * n as f32, t])
                        });
                    } else {
                        m.turn(paint, V::ZERO, if large { 64 } else { 36 }, profile);
                    }
                }
                Shape::Tube { path, radius, tip } => {
                    let n = path.len() - 1;
                    let last = tip.unwrap_or(*radius);
                    m.tube(paint, if large { 18 } else { 10 }, n, |t| {
                        (
                            V::from_array(path[(t * n as f32).round() as usize]),
                            mix(*radius, last, t),
                        )
                    });
                }
                Shape::Sweep { sections } => {
                    // Slender luminous strands need fewer facets, especially
                    // in an articulated fringe with dozens of fine sweeps.
                    let sides = if self.finish == Material::Fibre {
                        12
                    } else if large {
                        40
                    } else {
                        24
                    };
                    sweep(m, paint, sections, sides, prepared.open);
                }
                Shape::Sheet { rows, thickness } => sheet(m, paint, rows, *thickness),
                Shape::Fill { .. } => {
                    let fill = fill::Fill::new(&self.form, paint, V::ZERO, Quat::IDENTITY);
                    let up = (q * ori).inverse() * V::Y;
                    if let Some(fill) = fill {
                        fill.cut(m, &fill.settled(up));
                    }
                }
                Shape::Extrude { .. } => prepared
                    .relief
                    .as_ref()
                    .expect("validated extrusion")
                    .draw(m, paint),
            });
        }
    }
}

const SEGMENTS: usize = 32;

// The two sides of a sheet have opposite winding. Group adjacent *cells*
// (not rows or vertices) to keep the open space inside vaults and sails.
// Split the denser axis more finely, even for a 2 x 25 ribbon.
fn sheet_boxes(
    single: &Asset,
    cols: usize,
    rows: usize,
    project: impl Fn(V) -> V,
    mut emit: impl FnMut(V, V),
) {
    let vertices = &single.parts[0].vertices;
    let (w, h) = (cols - 1, rows - 1);
    let (mut nx, mut ny) = (w, h);
    while nx * ny > SEGMENTS {
        if nx > ny {
            nx -= 1;
        } else {
            ny -= 1;
        }
    }
    for y in 0..ny {
        for x in 0..nx {
            let mut lo = V::splat(f32::INFINITY);
            let mut hi = -lo;
            for j in (y * h / ny)..=((y + 1) * h / ny) {
                for i in (x * w / nx)..=((x + 1) * w / nx) {
                    for index in [j * cols + i, cols * rows + i * rows + j] {
                        let p = project(V::from(vertices[index].position));
                        lo = lo.min(p);
                        hi = hi.max(p);
                    }
                }
            }
            emit(lo, hi);
        }
    }
}

// Measure one dense copy at its final local rotation. A single box around
// a curved rail or arch would block the path through it.
fn sweep_boxes(
    piece: &Piece,
    prepared: &mut Prepared,
    single: &Asset,
    project: impl Fn(V) -> V,
    mut emit: impl FnMut(V, V),
) -> bool {
    if let Some(plate) = &mut prepared.relief {
        let (at, ori) = piece.pose();
        plate.boxes(|p| project(at + ori * p), emit);
        return true;
    }
    let radial = match &piece.form {
        Shape::Sheet { rows, .. } => {
            sheet_boxes(single, rows[0].len(), rows.len(), project, emit);
            return true;
        }
        Shape::Sweep { .. } | Shape::Tube { .. } => false,
        Shape::Ring { .. } => true,
        Shape::Turn { profile, .. } if profile.iter().all(|&(r, _)| r > 0.) => true,
        _ => return false,
    };
    // Model::grid emits a row at each t. The first grid holds the body.
    // Subsequent sweep caps lie inside the corresponding end sections.
    let verts = &single.parts[0].vertices;
    let pitch = verts.iter().take_while(|v| v.uv[1] == 0.).count();
    let rows = 1 + verts
        .chunks_exact(pitch)
        .skip(1)
        .take_while(|r| r[0].uv[1] > 0.)
        .count();
    let empty = (V::splat(f32::INFINITY), V::splat(f32::NEG_INFINITY));
    let mut sections = vec![empty; if radial { pitch } else { rows }];
    for (i, vertex) in verts[..rows * pitch].iter().enumerate() {
        let p = project(V::from(vertex.position));
        let (lo, hi) = &mut sections[if radial { i % pitch } else { i / pitch }];
        *lo = lo.min(p);
        *hi = hi.max(p);
    }
    // Group by arc length. A tightly twisted tip can have hundreds
    // of rows even when the rest of the sweep has only a few.
    let mut boxes = [empty; SEGMENTS];
    let distance = |pair: &[(V, V)]| {
        let ((a, b), (c, d)) = (pair[0], pair[1]);
        ((c - a) + (d - b)).length() * 0.5
    };
    let total = sections.windows(2).map(distance).sum::<f32>().max(0.001);
    let mut travelled = 0.;
    for (i, pair) in sections.windows(2).enumerate() {
        let ((a, b), (c, d)) = (pair[0], pair[1]);
        if radial {
            // Far detail skips alternate longitude columns. Keep
            // both dense chords and the coarse chord in one box.
            let (lo, hi) = &mut boxes[(i / 2 * 2) * SEGMENTS / (sections.len() - 1)];
            *lo = lo.min(a).min(c);
            *hi = hi.max(b).max(d);
            continue;
        }
        // Split sparse diagonal spans. Interpolating bounds conservatively
        // covers every triangle between the two consecutive rings.
        let length = distance(pair);
        let span = (c - a).abs().max((d - b).abs());
        let diagonal = span.element_sum() - span.max_element();
        let steps = ((diagonal / 0.35).ceil() as usize).clamp(1, SEGMENTS);
        for j in 0..steps {
            let at = travelled + length * (j as f32 / steps as f32);
            let index = (at / total * SEGMENTS as f32) as usize;
            let (lo, hi) = &mut boxes[index.min(SEGMENTS - 1)];
            for t in [j, j + 1] {
                let u = t as f32 / steps as f32;
                *lo = lo.min(a.lerp(c, u));
                *hi = hi.max(b.lerp(d, u));
            }
        }
        travelled += length;
    }
    for (lo, hi) in boxes {
        if lo.x <= hi.x {
            emit(lo, hi);
        }
    }
    true
}

// Only craft validation needs to map segmented collision bounds back to source copies.
#[derive(Default)]
struct CraftReport {
    hint: String,
    // Exclusive end of this copy's bounds, source part and radial copy index.
    copies: Vec<(usize, usize, u8)>,
}

impl CraftReport {
    fn owner(&self, bound: usize) -> (usize, usize, u8) {
        self.copies[self.copies.partition_point(|&(end, ..)| end <= bound)]
    }

    fn support_hint(
        &self,
        design: &Design,
        bounds: &[(V, V)],
        attached: &[bool],
        first: usize,
    ) -> String {
        let (end, part, copy) = self.owner(first);
        // Search all detached segments of this copy against only floor-connected
        // segments. A neighbouring orphan cannot support it.
        let mut gap_squared = f32::INFINITY;
        let mut delta = V::ZERO;
        let mut support = 0;
        for i in first..end {
            if attached[i] {
                continue;
            }
            let (lo, hi) = bounds[i];
            for (j, &(min, max)) in bounds.iter().enumerate() {
                if !attached[j] {
                    continue;
                }
                let shift = (min - hi).max(V::ZERO) - (lo - max).max(V::ZERO);
                let distance = shift.length_squared();
                if distance < gap_squared {
                    gap_squared = distance;
                    delta = shift;
                    support = j;
                }
            }
        }
        let (_, other, radial) = self.owner(support);
        let sleeve = [part, other].into_iter().find(|&i| {
            matches!(&design.parts[i].form, Shape::Turn {profile,..} if profile.iter().all(|&(r,_)| r>0.))
        });
        let hint = sleeve.map_or_else(String::new, |i|
            format!(" parts[{i}] is a hollow turn. Use drum with the same arguments for solid ends that support the center."));
        format!(
            "{} to nearest supported {}.{hint} Bounds gap {:.4} m, local XYZ toward contact [{:.4}, {:.4}, {:.4}] m. Join within {JOIN_TOLERANCE} m per axis.",
            design.parts[part].label(part, Some(copy)),
            design.parts[other].label(other, Some(radial)),
            gap_squared.sqrt(),
            delta.x,
            delta.y,
            delta.z
        )
    }
}

impl Design {
    /// Total repeated copies declared across all parts (before meshing).
    pub fn copy_count(&self) -> usize {
        self.parts
            .iter()
            .fold(0usize, |acc, p| acc.saturating_add(p.repeat as usize))
    }

    /// Measure serialized JSON length without heap allocation, stopping once
    /// `cap` is exceeded. Returns `Ok(None)` when the design exceeds `cap`.
    pub fn encoded_bytes(&self, cap: usize) -> Result<Option<usize>, &'static str> {
        let mut counter = ByteCounter { bytes: 0, cap };
        match serde_json::to_writer(&mut counter, self) {
            Ok(()) => Ok(Some(counter.bytes)),
            Err(_) if counter.bytes > cap => Ok(None),
            Err(_) => Err("Invalid design JSON"),
        }
    }

    /// Validate a deserialized craft edit in a single near-mesh pass. Keep repair
    /// hints out of ordinary mesh generation, placement and rendering.
    pub fn validate_craft(&self) -> Result<(), String> {
        self.validate_craft_metrics().map(|_| ())
    }

    /// Validate a deserialized craft edit and return its exact measured metrics
    /// (bytes, parts, repeated copies, and actual emitted triangles).
    pub fn validate_craft_metrics(&self) -> Result<CraftMetrics, String> {
        self.check_craft(None)
    }

    /// Survey an untrusted recipe. Derive collision from the same pass that
    /// checks support and geometry, before deciding whether to place it.
    pub fn survey(&self, root: glam::Mat4) -> Result<Vec<[f32; 6]>, String> {
        self.survey_with_metrics(root).map(|(boxes, _)| boxes)
    }

    /// Survey an untrusted recipe and return both projected collision boxes and
    /// exact craft metrics from the same single near-mesh pass.
    pub fn survey_with_metrics(
        &self,
        root: glam::Mat4,
    ) -> Result<(Vec<[f32; 6]>, CraftMetrics), String> {
        if !root.is_finite() {
            return Err("Invalid transform".into());
        }
        let mut boxes = Vec::new();
        let metrics = self.check_craft(Some((root, &mut boxes)))?;
        Ok((boxes, metrics))
    }

    fn check_craft(
        &self,
        instance: Option<(glam::Mat4, &mut Vec<[f32; 6]>)>,
    ) -> Result<CraftMetrics, String> {
        let bytes = match self.encoded_bytes(ENCODED_BYTE_SCAN_CAP)? {
            Some(bytes) if bytes <= BYTE_LIMIT => bytes,
            Some(bytes) => {
                return Err(format!(
                    "Design exceeds 24 KiB. {bytes} bytes (limit {BYTE_LIMIT}), {} parts (limit {MAX_PARTS}). Reduce samples or parts.",
                    self.parts.len()
                ));
            }
            None => {
                return Err(format!(
                    "Design exceeds 24 KiB. >{ENCODED_BYTE_SCAN_CAP} bytes (limit {BYTE_LIMIT}), {} parts (limit {MAX_PARTS}). Reduce samples or parts.",
                    self.parts.len()
                ));
            }
        };
        let mut report = CraftReport::default();
        let asset = self
            .build(
                Detail::Near,
                false,
                false,
                true,
                instance,
                Some(&mut report),
            )
            .map_err(|reason| {
                if report.hint.is_empty() {
                    reason.into()
                } else {
                    format!("{}. {}", reason.trim_end_matches('.'), report.hint)
                }
            })?;
        Ok(CraftMetrics {
            bytes,
            parts: self.parts.len(),
            copies: self.copy_count(),
            triangles: asset.triangles(),
        })
    }

    /// The same design with its light sources at this level, or None if it
    /// has none and any glow belongs to the whole object.
    pub fn powered(&self, glow: f32) -> Option<Self> {
        let mut design = self.clone();
        let mut found = false;
        for p in &mut design.parts {
            if p.glow.is_some() || p.finish == Material::Light {
                p.glow = Some(glow);
                found = true;
            }
        }
        found.then_some(design)
    }

    pub fn parse(source: &str) -> Result<Self, &'static str> {
        if source.len() > BYTE_LIMIT {
            return Err("Design exceeds 24 KiB");
        }
        let design: Self = serde_json::from_str(source).map_err(|_| "Invalid design JSON")?;
        design.prepare(None)?;
        Ok(design)
    }
    fn prepare(&self, mut report: Option<&mut CraftReport>) -> Result<Vec<Prepared>, &'static str> {
        if self.name.trim().is_empty()
            || self.name.len() > 48
            || self.name.chars().any(char::is_control)
            || !(1..=48).contains(&self.parts.len())
        {
            if let Some(r) = report {
                r.hint = format!(
                    "Got {} parts after flattening. Use a nonblank name of at most 48 bytes without control characters.",
                    self.parts.len()
                );
            }
            return Err("Expected a name and 1–48 parts");
        }
        let count = self.parts.iter().map(|p| p.repeat as usize).sum::<usize>();
        if count > LIMIT {
            if let Some(r) = report {
                r.hint = format!("Got {count} copies after repeats. Reduce to at most {LIMIT}.");
            }
            return Err("Too many instances");
        }
        self.parts
            .iter()
            .enumerate()
            .map(|(i, piece)| piece.prepare(i, report.as_deref_mut()))
            .collect()
    }
    pub fn generate(&self, detail: Detail) -> Result<Asset, &'static str> {
        let mut mesh = self.local_mesh(detail)?;
        mesh.boxes
            .retain(|[_, y, _, _, h, _]| *y + *h * 0.5 > 0.055);
        Ok(mesh)
    }
    /// All colliders, including thin trims at the local floor. Consumers
    /// applying a second transform must test floor clearance in world space.
    pub fn local_mesh(&self, detail: Detail) -> Result<Asset, &'static str> {
        self.build(detail, false, false, true, None, None)
    }
    // A skyline design can use its natural pivot. Its bottom is aligned
    // after meshing, leaving small indoor props' floor checks untouched.
    pub(super) fn landmark(&self) -> Result<Asset, &'static str> {
        self.build(Detail::Near, true, false, false, None, None)
    }
    /// Parts share one pivot with their parent assembly. Preserve negative
    /// coordinates for wheels, swinging joints and hanging appendages.
    pub fn articulated(&self) -> Result<Asset, &'static str> {
        self.build(Detail::Near, true, true, true, None, None)
    }
    /// Return a local render mesh and tight world-space bounds per component or sweep segment.
    /// Project occupied spans or vertices directly. Applying the placement
    /// to a previously rotated AABB can close a completely open passage.
    pub fn instance(
        &self,
        detail: Detail,
        root: glam::Mat4,
    ) -> Result<(Asset, Vec<[f32; 6]>), &'static str> {
        if !root.is_finite() {
            return Err("Invalid transform");
        }
        let mut boxes = vec![];
        let mesh = self.build(detail, false, false, true, Some((root, &mut boxes)), None)?;
        Ok((mesh, boxes))
    }
    fn build(
        &self,
        detail: Detail,
        large: bool,
        articulated: bool,
        round: bool,
        mut instance: Option<(glam::Mat4, &mut Vec<[f32; 6]>)>,
        mut report: Option<&mut CraftReport>,
    ) -> Result<Asset, &'static str> {
        let mut prepared = self.prepare(report.as_deref_mut())?;
        let mut m = Model::default();
        m.distant = detail == Detail::Far;
        // Use the canonical dense pass to measure the same occupied space at
        // either detail level. Separate components leave walkable gaps open.
        let mut budget = 0;
        let mut bounds = Vec::new();
        let mut solids = Vec::with_capacity(self.parts.len());
        let mut tilted_fills: Vec<Option<Vec<Asset>>> = vec![None; self.parts.len()];
        for (index, (piece, part_data)) in self.parts.iter().zip(&mut prepared).enumerate() {
            let tilted_fill = matches!(piece.form, Shape::Fill { .. })
                && piece.repeat > 1
                && (1..piece.repeat).any(|copy| (piece.copy_frame(copy).0 * V::Y).y < 1. - 1e-5);
            let (single_asset, cost) = if tilted_fill {
                let (at, ori) = piece.pose();
                let mut copies = Vec::with_capacity(piece.repeat as usize);
                let mut total = 0;
                for copy in 0..piece.repeat {
                    let mut part = Model::default();
                    let (q, offset) = piece.copy_frame(copy);
                    let p = offset + q * at;
                    part.apply(p, q * ori, |m| {
                        if let Some(fill) =
                            fill::Fill::new(&piece.form, part_data.paint, V::ZERO, Quat::IDENTITY)
                        {
                            let up = (q * ori).inverse() * V::Y;
                            fill.cut(m, &fill.settled(up));
                        }
                    });
                    let asset = part.finish();
                    total += asset.triangles();
                    copies.push(asset);
                }
                let first = copies[0].clone();
                tilted_fills[index] = Some(copies);
                (first, total)
            } else {
                let mut part = Model::default();
                let mut single = piece.clone();
                single.repeat = 1;
                single.draw(&mut part, part_data, large);
                let asset = part.finish();
                let cost = asset.triangles() * piece.repeat as usize;
                (asset, cost)
            };
            budget += cost;
            if budget > TRIANGLE_LIMIT {
                if let Some(r) = report {
                    r.hint = format!(
                        "{budget} triangles through {} (adds {cost}, repeat {}). Limit {TRIANGLE_LIMIT}. Reduce repeats or samples.",
                        piece.label(index, None),
                        piece.repeat
                    );
                }
                return Err("Design exceeds triangle budget");
            }
            let points = single_asset.parts.iter().flat_map(|p| &p.vertices);
            let (lo, hi) = points.fold((V::INFINITY, V::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(v.position.into()), hi.max(v.position.into()))
            });
            solids.push((single_asset, lo, hi));
        }
        // Settle the ends on the whole assembly before measuring anything, so
        // support and collision follow the tips that are drawn.
        if round {
            let mut work = tips::DESIGN_WORK;
            let open = tips::open_ends(&self.parts, &solids, !articulated, &mut work);
            for (i, open) in open.into_iter().enumerate() {
                if open != [false; 2] {
                    let mut part = Model::default();
                    let mut single = self.parts[i].clone();
                    single.repeat = 1;
                    prepared[i].open = open;
                    single.draw(&mut part, &prepared[i], large);
                    solids[i].0 = part.finish();
                }
            }
        }
        for (index, (piece, part_data)) in self.parts.iter().zip(&mut prepared).enumerate() {
            let extrusion = part_data.relief.is_some();
            for copy in 0..piece.repeat {
                let (single_asset, q, offset) = if let Some(copies) = &tilted_fills[index] {
                    (&copies[copy as usize], Quat::IDENTITY, V::ZERO)
                } else {
                    let (q, offset) = piece.copy_frame(copy);
                    (&solids[index].0, q, offset)
                };
                let mut min = V::splat(f32::INFINITY);
                let mut max = -min;
                let (mut low, mut high) = (min, max);
                for vertex in single_asset.parts.iter().flat_map(|p| &p.vertices) {
                    let pos = offset + q * V::from_array(vertex.position);
                    min = min.min(pos);
                    max = max.max(pos);
                    if let Some((root, _)) = &instance {
                        let point = root.transform_point3(V::new(pos.x, pos.y.max(0.), pos.z));
                        low = low.min(point);
                        high = high.max(point);
                    }
                }
                // A splayed foot terminating at y=0 has a sloping end
                // plane. Trim the part meeting the floor as a joiner would.
                let foot =
                    matches!(piece.form, Shape::Tube { .. }) && !self.suspended && max.y > 0.05;
                // Clipping a closed extrusion to the floor would collapse its bevel or rim.
                let floor = if extrusion {
                    -1e-6
                } else if foot {
                    -0.085
                } else {
                    -0.02
                };
                if !large && min.y < floor {
                    if let Some(r) = report {
                        r.hint = format!(
                            "{} local min Y {:.4} m. Raise by {:.4} m for floor contact.",
                            piece.label(index, Some(copy)),
                            min.y,
                            -min.y
                        );
                    }
                    return Err(
                        "A part is below the floor. Set each foot at y=0. Box and oval positions refer to their centres.",
                    );
                }
                if max.y > BOUNDS || min.x.min(min.z) < -5. || max.x.max(max.z) > 5. {
                    if let Some(r) = report {
                        r.hint = format!(
                            "{} local XYZ bounds {:.4?} to {:.4?} m.",
                            piece.label(index, Some(copy)),
                            min.to_array(),
                            max.to_array()
                        );
                    }
                    return Err(
                        "Part outside a 10 × 7 × 10 m volume. Use local coordinates centred on the base.",
                    );
                }
                if articulated && min.y < -BOUNDS {
                    return Err(
                        "A joint extends below -7 local metres. Scale the assembly instead.",
                    );
                }
                if large && !articulated {
                    continue;
                }
                let local = |p: V| {
                    let mut p = offset + q * p;
                    // Extrusions already clear the floor. Preserve the linear
                    // frame for their collision sweep, including below the pivot.
                    if !articulated && !extrusion {
                        p.y = p.y.max(0.);
                    }
                    p
                };
                let mut add_local = |lo: V, hi: V| {
                    m.solid((lo + hi) * 0.5, (hi - lo).max(V::splat(0.008)));
                    if !articulated && !self.suspended {
                        bounds.push((lo, hi));
                    }
                };
                if !sweep_boxes(piece, part_data, single_asset, local, &mut add_local) {
                    if !articulated {
                        min.y = min.y.max(0.);
                        max.y = max.y.max(0.);
                    }
                    add_local(min, max);
                }
                if let Some(r) = &mut report
                    && !self.suspended
                {
                    r.copies.push((bounds.len(), index, copy));
                }
                if let Some((root, boxes)) = &mut instance {
                    // Project vertices first. Rotating a local box again can
                    // fill in the open side of an arch or a bent rail.
                    let mut add_world = |lo: V, hi: V| {
                        let c = (lo + hi) * 0.5;
                        let b = (hi - lo).max(V::splat(0.008));
                        boxes.push([c.x, c.y, c.z, b.x, b.y, b.z]);
                    };
                    if !sweep_boxes(
                        piece,
                        part_data,
                        single_asset,
                        |p| root.transform_point3(local(p)),
                        &mut add_world,
                    ) {
                        add_world(low, high);
                    }
                }
            }
            piece.draw(&mut m, part_data, large);
        }
        let mut result = m.finish();
        if articulated {
            return if result.triangles() >= 8 {
                Ok(result)
            } else {
                Err("Empty shape")
            };
        }
        let floor = if large {
            result
                .parts
                .iter()
                .flat_map(|p| &p.vertices)
                .map(|v| v.position[1])
                .fold(f32::INFINITY, f32::min)
        } else {
            0.
        };
        for vertex in result.parts.iter_mut().flat_map(|p| &mut p.vertices) {
            vertex.position[1] = (vertex.position[1] - floor).max(0.);
            if large && vertex.position[1] > BOUNDS {
                return Err(
                    "Landmark height exceeds 7 local metres. Use a larger placement scale.",
                );
            }
        }
        if result.triangles() < 8 {
            return Err("Empty shape");
        }
        if !self.suspended && !large {
            // Broad-phase support graph for authored assemblies. This catches
            // detached pieces without requiring watertight solid geometry.
            let mut attached: Vec<_> = bounds
                .iter()
                .map(|(lo, _)| lo.y <= FLOOR_TOLERANCE)
                .collect();
            let mut reached: Vec<usize> = (0..bounds.len()).filter(|&i| attached[i]).collect();
            if reached.is_empty() {
                if let Some(r) = report
                    && let Some((i, (lo, _))) = bounds
                        .iter()
                        .enumerate()
                        .min_by(|(_, a), (_, b)| a.0.y.total_cmp(&b.0.y))
                {
                    let (_, part, copy) = r.owner(i);
                    r.hint = format!(
                        "Lowest {} local min Y {:.4} m. Lower the assembly by {:.4} m to Y=0 (floor tolerance {FLOOR_TOLERANCE} m).",
                        self.parts[part].label(part, Some(copy)),
                        lo.y,
                        lo.y
                    );
                }
                return Err("Place the base at local [0,0,0] on the floor");
            }
            let mut base_min = V::splat(f32::INFINITY);
            let mut base_max = -base_min;
            for &i in &reached {
                base_min = base_min.min(bounds[i].0);
                base_max = base_max.max(bounds[i].1);
            }
            let tol = V::splat(JOIN_TOLERANCE);
            while let Some(i) = reached.pop() {
                let (lo, hi) = bounds[i];
                for (j, &(min, max)) in bounds.iter().enumerate() {
                    if !attached[j] && (lo - tol).cmple(max).all() && (hi + tol).cmpge(min).all() {
                        reached.push(j);
                        attached[j] = true;
                    }
                }
            }
            if attached.contains(&false) {
                // The joint allowance is looser than contact. Never reject a
                // design that holds together with its ends cut.
                if prepared.iter().any(|p| p.open != [false; 2]) {
                    if let Some((_, boxes)) = &mut instance {
                        boxes.clear();
                    }
                    if let Some(r) = &mut report {
                        **r = CraftReport::default();
                    }
                    return self.build(detail, large, articulated, false, instance, report);
                }
                if let Some(r) = report
                    && let Some(first) = attached.iter().position(|&ok| !ok)
                {
                    r.hint = r.support_hint(self, &bounds, &attached, first);
                }
                return Err(
                    "A floating part is detached. Join the pieces using shared coordinates.",
                );
            }
            // An agent may have added the placement to the part offsets too.
            // Keep the global anchor directly under the object's actual feet.
            let pivot = (base_min + base_max) * v(0.5, 0., 0.5);
            if !self.keep_origin && pivot.x.abs().max(pivot.z.abs()) > 0.05 {
                for vert in result.parts.iter_mut().flat_map(|p| &mut p.vertices) {
                    vert.position = (V::from_array(vert.position) - pivot).into();
                }
                for b in &mut result.boxes {
                    b[0] -= pivot.x;
                    b[2] -= pivot.z;
                }
                if let Some((root, boxes)) = instance {
                    let shift = root.transform_vector3(pivot);
                    for b in boxes {
                        b[0] -= shift.x;
                        b[1] -= shift.y;
                        b[2] -= shift.z;
                    }
                }
            }
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn swept_collision_follows_the_arch_and_keeps_the_pivot() {
        let arch = parse(&[
            [-3., -1., 0., 0.12, 0.1, 0.],
            [0., 3.5, 0., 0.2, 0.1, 40.],
            [3., -1., 0., 0.12, 0.1, 0.],
        ])
        .unwrap();
        let piece = &arch.parts[0];
        let mut dense = Model::default();
        let mut prepared = piece.prepare(0, None).unwrap();
        piece.draw(&mut dense, &prepared, false);
        let single = dense.finish();
        let q = Quat::from_rotation_y(0.57);
        let mut model = Model::default();
        assert!(sweep_boxes(
            piece,
            &mut prepared,
            &single,
            |p| q * p,
            |lo, hi| model.solid((lo + hi) * 0.5, (hi - lo).max(V::splat(0.008)))
        ));
        let boxes = model.finish().boxes;
        assert!((2..=32).contains(&boxes.len()));
        let hits = |p: V, half: V| {
            boxes.iter().any(|&[x, y, z, w, h, d]| {
                (p - v(x, y, z)).abs().cmple(v(w, h, d) * 0.5 + half).all()
            })
        };
        assert!(!hits(v(0., 0.9, 0.), v(0.32, 0.9, 0.32)));
        assert!(hits(q * v(-3., -1., 0.), V::ZERO));
        for vertex in &single.parts[0].vertices {
            assert!(hits(q * V::from(vertex.position), V::splat(1e-5)));
        }
    }

    use super::*;
    use serde_json::json;

    fn parse(rows: &[[f32; 6]]) -> Result<Design, &'static str> {
        Design::parse(
            &json!({"name":"test","parts":[
                {"finish":"metal","form":{"kind":"sweep","sections":rows}}
            ]})
            .to_string(),
        )
    }

    pub(super) fn check_mesh(mesh: &Asset, root: glam::Mat4, boxes: &[[f32; 6]]) {
        for a in mesh.parts.iter().flat_map(|part| &part.vertices) {
            let p = root.transform_point3(V::from(a.position));
            assert!(
                boxes.iter().any(|&[x, y, z, w, h, d]| (p - v(x, y, z))
                    .abs()
                    .cmple(v(w, h, d) * 0.5 + V::splat(1e-5))
                    .all()),
                "vertex outside bounds at {p:?}"
            );
            assert!(V::from(a.normal).is_normalized());
        }
    }

    #[test]
    fn projection_moves_with_the_recentered_feet() {
        let bracket = Design::parse(
            r#"{"name":"Bracket","parts":[
            {"finish":"wood","at":[1,0.42,-3],"form":{"kind":"box","size":[0.1,0.84,0.1]}}
        ]}"#,
        )
        .unwrap();
        let root = glam::Mat4::from_scale_rotation_translation(
            v(0.7, 1.4, 1.7),
            Quat::from_rotation_y(0.84) * Quat::from_rotation_x(0.57),
            v(12., 2., -5.),
        );
        for detail in [Detail::Near, Detail::Far] {
            let (asset, boxes) = bracket.instance(detail, root).unwrap();
            check_mesh(&asset, root, &boxes);
            check_mesh(&asset, glam::Mat4::IDENTITY, &asset.boxes);
        }
    }
    #[test]
    fn static_vault_stays_open_and_does_not_support_an_orphan() {
        let mut gate = parse(&[
            [-1.8, 0., 0., 0.12, 0.11, 0.],
            [-1.8, 2.5, 0., 0.12, 0.11, 0.],
            [0., 3.5, 0., 0.14, 0.14, 0.],
            [1.8, 2.5, 0., 0.12, 0.11, 0.],
            [1.8, 0., 0., 0.12, 0.11, 0.],
        ])
        .unwrap();
        let root =
            glam::Mat4::from_rotation_translation(Quat::from_rotation_y(0.76), v(-4., 0., 1.5));
        for detail in [Detail::Near, Detail::Far] {
            let (mesh, boxes) = gate.instance(detail, root).unwrap();
            check_mesh(&mesh, root, &boxes);
            check_mesh(&mesh, glam::Mat4::IDENTITY, &mesh.boxes);
            for (walk, sections) in [(V::ZERO, &mesh.boxes), (root.w_axis.truncate(), &boxes)] {
                assert!(sections.iter().all(|&[x, y, z, w, h, d]| y - h / 2. > 1.85
                    || (walk.x - x).abs() > w / 2. + 0.32
                    || (walk.z - z).abs() > d / 2. + 0.32));
            }
        }
        gate.parts.push(
            serde_json::from_value(json!({
                "finish":"gold","at":[0,1.2,0],"form":{"kind":"oval","size":[0.15,0.15,0.15]}
            }))
            .unwrap(),
        );
        assert!(matches!(gate.local_mesh(Detail::Near),Err(e) if e.contains("detached")));
        let err = gate.validate_craft().unwrap_err();
        assert!(
            err.contains("parts[1] oval") && err.contains("parts[0] sweep"),
            "{err}"
        );
    }

    #[test]
    fn vaulted_sheets_have_walkable_openings_along_either_axis() {
        let strips = [(-2., 0.), (-2., 3.), (2., 3.), (2., 0.)]
            .map(|(x, y)| vec![[x, y, -0.25], [x, y, 0.25]]);
        let transpose = [0, 1].map(|i| strips.iter().map(|row| row[i]).collect());
        for rows in [&strips[..], &transpose[..]] {
            let mut vault = parse_sheet(rows, 0.01).unwrap();
            vault.suspended = false;
            let root = glam::Mat4::from_rotation_y(-0.87);
            let (asset, boxes) = vault.instance(Detail::Near, root).unwrap();
            check_mesh(&asset, root, &boxes);
            assert!(boxes.iter().all(|&[x, y, z, w, h, d]| y - h * 0.5 > 1.85
                || x.abs() - w * 0.5 > 0.33
                || z.abs() - d * 0.5 > 0.33));
            vault.parts.push(
                serde_json::from_value(json!({
                    "finish":"gold","at":[0,1.25,0],"form":{"kind":"box","size":[0.12,0.18,0.13]}
                }))
                .unwrap(),
            );
            assert!(matches!(vault.generate(Detail::Near), Err(e) if e.contains("detached")));
        }
    }

    #[test]
    fn a_landmark_seats_on_the_mesh_instead_of_the_local_origin() {
        let mut design = Design::parse(
            r#"{"name":"Roof","parts":[
            {"finish":"stone","at":[0,2,0],"form":{"kind":"box","size":[1,1,1]}}
        ]}"#,
        )
        .unwrap();
        for height in [2., -3.] {
            design.parts[0].at[1] = height;
            let asset = design.landmark().unwrap();
            let ys = asset
                .parts
                .iter()
                .flat_map(|p| &p.vertices)
                .map(|v| v.position[1]);
            assert_eq!(ys.clone().fold(f32::INFINITY, f32::min), 0.);
            assert_eq!(ys.fold(f32::NEG_INFINITY, f32::max), 1.);
        }
    }

    fn parse_sheet(rows: &[Vec<[f32; 3]>], thickness: f32) -> Result<Design, &'static str> {
        Design::parse(
            &json!({"name":"sail","suspended":true,"parts":[
                {"finish":"velvet","form":{"kind":"sheet","rows":rows,"thickness":thickness}}
            ]})
            .to_string(),
        )
    }

    fn sheet_row(y: f32) -> Vec<[f32; 3]> {
        (0..25)
            .map(|i| {
                let x = i as f32 / 8.;
                [x, y, 0.04 * (4. * x + y).sin()]
            })
            .collect()
    }

    #[test]
    fn curved_sheet_has_closed_edges_and_outward_normals_at_both_distances() {
        let rows = [1., 1.25, 1.5, 1.75].map(sheet_row);
        let design = parse_sheet(&rows, 0.006).unwrap();
        let root = glam::Mat4::from_rotation_y(0.7);
        for detail in [Detail::Near, Detail::Far] {
            let (mesh, boxes) = design.instance(detail, root).unwrap();
            assert_eq!(mesh.triangles(), 4 * (24 * 3 + 24 + 3));
            check_mesh(&mesh, root, &boxes);
            let part = &mesh.parts[0];
            let mut edges = std::collections::HashSet::new();
            for tri in part.indices.as_chunks::<3>().0 {
                let vertices = [0, 1, 2].map(|i| part.vertices[tri[i] as usize]);
                let [a, b, c] = vertices.map(|v| V::from(v.position));
                let face = (b - a).cross(c - a);
                assert!(vertices.iter().all(|v| face.dot(V::from(v.normal)) > 0.));
                let pos = vertices.map(|v| v.position.map(f32::to_bits));
                for i in 0..3 {
                    let (a, b) = (pos[i], pos[(i + 1) % 3]);
                    if !edges.remove(&(b, a)) {
                        assert!(edges.insert((a, b)));
                    }
                }
            }
            assert!(edges.is_empty());
        }
    }

    #[test]
    fn sheet_rejects_bad_cells_and_excessive_detail() {
        let mut reversed = sheet_row(1.);
        reversed.reverse();
        for rows in [
            vec![],
            vec![sheet_row(0.)],
            vec![sheet_row(0.), vec![]],
            vec![sheet_row(0.), sheet_row(0.)],
            vec![sheet_row(0.), reversed],
            vec![sheet_row(0.), sheet_row(8.)],
        ] {
            assert!(parse_sheet(&rows, 0.006).is_err());
        }
        let bend = [1., 2.].map(|y| vec![[-0.01, y, 0.], [0., y, 0.01], [0.01, y, 0.]]);
        assert!(parse_sheet(&bend, 0.006).is_ok());
        assert!(parse_sheet(&bend, 0.1).is_err());
        let rows: Vec<_> = (0..26).map(|j| sheet_row(j as f32 / 8.)).collect();
        assert!(parse_sheet(&rows, 0.006).is_err());
        assert!(parse_sheet(&rows[..2], 0.).is_err());
        let mut design = parse_sheet(&rows[..25], 0.006).unwrap();
        design.parts[0].repeat = 48;
        let err = design.validate_craft().unwrap_err();
        assert!(
            err.contains("119808 triangles through parts[0] sheet") && err.contains("105000"),
            "{err}"
        );
        assert_eq!(
            design.generate(Detail::Far).unwrap_err(),
            "Design exceeds triangle budget"
        );
    }

    #[test]
    fn rolled_sweep_has_closed_ends_and_stable_bounds() {
        let design = parse(&[
            [0., 0., 0., 0.2, 0.04, 0.],
            [0., 0.6, 0., 0.3, 0.1, 45.],
            [0., 1., 0., 0.25, 0.02, 90.],
        ])
        .unwrap();
        let near = design.local_mesh(Detail::Near).unwrap();
        let far = design.local_mesh(Detail::Far).unwrap();
        assert_eq!(near.boxes, far.boxes);
        assert!(near.triangles() > far.triangles());
        for mesh in [&near, &far] {
            let vertices = &mesh.parts[0].vertices;
            let at = |p: V, n: V| {
                vertices.iter().any(|a| {
                    V::from(a.position).distance(p) < 1e-5 && V::from(a.normal).dot(n) > 0.999
                })
            };
            assert!(at(V::X * 0.2, -V::Y));
            assert!(at(V::Y + V::Z * 0.25, V::Y));
            check_mesh(mesh, glam::Mat4::IDENTITY, &near.boxes);
        }
    }

    #[test]
    fn polar_copies_use_the_same_offset_axis_for_mesh_fit_and_collision() {
        let mut design = parse(&[
            [0., 1.25, 0.35, 0.07, 0.03, 0.],
            [0., 1.35, 0.36, 0.065, 0.04, 0.],
            [0., 1.65, 0.39, 0.04, 0.04, 0.],
        ])
        .unwrap();
        design.suspended = true;
        design.parts[0].repeat = 4;
        design.parts[0].array = Some(PolarArray {
            pivot: [0., 1., 0.35],
            axis: [0., 0., 2.],
            degrees: 360.,
        });
        let root = glam::Mat4::from_rotation_y(0.37);
        let (mesh, boxes) = design.instance(Detail::Near, root).unwrap();
        check_mesh(&mesh, root, &boxes);
        let expected = [
            v(0., 1.35, 0.36),
            v(-0.35, 1., 0.36),
            v(0., 0.65, 0.36),
            v(0.35, 1., 0.36),
        ];
        for p in expected {
            let p = root.transform_point3(p);
            assert!(
                boxes.iter().any(|&[x, y, z, w, h, d]| (p - v(x, y, z))
                    .abs()
                    .cmple(v(w, h, d) * 0.5)
                    .all())
            );
        }
        let part = &mut design.parts[0];
        part.array.as_mut().unwrap().degrees = -90.;
        let (q, offset) = part.copy_frame(3);
        assert!((offset + q * expected[0]).distance(expected[3]) < 0.0001);
        part.array.as_mut().unwrap().axis = [0.; 3];
        assert!(design.generate(Detail::Near).is_err());
    }

    #[test]
    fn sweep_transports_the_width_through_a_bend_to_a_point() {
        let mut design = parse(&[
            [0., 1., 0., 0.12, 0.003, 0.],
            [0.8, 1., 0., 0.2, 0.003, 0.],
            [0.8, 2., 0., 0., 0., 0.],
        ])
        .unwrap();
        design.suspended = true;
        let root = glam::Mat4::from_rotation_y(0.6);
        let (mesh, boxes) = design.instance(Detail::Near, root).unwrap();
        let vertices = &mesh.parts[0].vertices;
        assert!(vertices.iter().any(|a| a.position == [0.8, 2., 0.]));
        assert!(vertices.iter().any(|a| (a.position[2] - 0.2).abs() < 1e-5));
        check_mesh(&mesh, root, &boxes);
    }

    // An end is cut if its rim still stands in the plane of the last section.
    pub(super) fn cut_ends(
        sections: &[[f32; 6]],
        others: serde_json::Value,
        suspended: bool,
    ) -> [bool; 2] {
        let mut parts = vec![json!({
            "finish":"porcelain","form":{"kind":"sweep","sections":sections}
        })];
        parts.extend(others.as_array().unwrap().iter().cloned());
        let design: Design =
            serde_json::from_value(json!({"name":"ends","suspended":suspended,"parts":parts}))
                .unwrap();
        let [near, far] = [Detail::Near, Detail::Far].map(|d| {
            let mesh = design.local_mesh(d).unwrap();
            let skin = mesh.parts.iter().find(|p| p.material == "porcelain");
            [0, sections.len() - 1].map(|i| {
                let end = centre(&sections[i]);
                skin.unwrap().vertices.iter().any(|a| {
                    let offset = V::from(a.position) - end;
                    (offset.length() - sections[i][3]).abs() < 1e-4
                        && offset.dot(V::from(a.normal)).abs() < 1e-3
                })
            })
        });
        assert_eq!(near, far);
        near
    }

    pub(super) const LIMB: [[f32; 6]; 3] = [
        [0., 1., 0., 0.05, 0.05, 0.],
        [0., 1.3, 0., 0.07, 0.07, 0.],
        [0., 1.6, 0., 0.06, 0.06, 0.],
    ];

    #[test]
    fn open_sweep_ends_close_on_the_declared_centre_with_smooth_normals() {
        let mut design = parse(&[
            [0., 1., 0., 0.03, 0.03, 0.],
            [0.02, 1.3, 0., 0.08, 0.05, 0.],
            [0.02, 1.7, 0., 0.1, 0.07, 0.],
        ])
        .unwrap();
        design.suspended = true;
        let mut flat = Model::default();
        let piece = &design.parts[0];
        piece.draw(&mut flat, &piece.prepare(0, None).unwrap(), false);
        let flat = flat.finish().triangles();
        let root = glam::Mat4::from_rotation_y(0.4);
        let survey = design.survey(root).unwrap();
        for detail in [Detail::Near, Detail::Far] {
            let (mesh, boxes) = design.instance(detail, root).unwrap();
            assert_eq!(boxes, survey);
            assert!(mesh.triangles() <= flat);
            check_mesh(&mesh, root, &boxes);
            let part = &mesh.parts[0];
            let ys = part.vertices.iter().map(|a| a.position[1]);
            assert_eq!(ys.clone().fold(f32::INFINITY, f32::min), 1.);
            assert_eq!(ys.fold(0., f32::max), 1.7);
            for (end, axis) in [([0., 1., 0.], -V::Y), ([0.02, 1.7, 0.], V::Y)] {
                let mut pole = part
                    .vertices
                    .iter()
                    .filter(|a| a.position == end)
                    .peekable();
                assert!(pole.peek().is_some());
                assert!(pole.all(|a| V::from(a.normal).dot(axis) > 0.97));
            }
            let mut edges = std::collections::HashSet::new();
            for tri in part.indices.as_chunks::<3>().0 {
                let vertices = tri.map(|i| part.vertices[i as usize]);
                let [a, b, c] = vertices.map(|v| V::from(v.position));
                let Some(face) = (b - a).cross(c - a).try_normalize() else {
                    continue;
                };
                // A crease between a wall and a flat cap reaches 90 degrees.
                assert!(vertices.iter().all(|v| face.dot(V::from(v.normal)) > 0.86));
                let pos = vertices.map(|v| v.position.map(f32::to_bits));
                for i in 0..3 {
                    let (a, b) = (pos[i], pos[(i + 1) % 3]);
                    if !edges.remove(&(b, a)) {
                        assert!(edges.insert((a, b)));
                    }
                }
            }
            assert!(edges.is_empty());
        }
    }

    #[test]
    fn cut_stock_tips_and_blades_keep_their_authored_ends() {
        let ends = |rows: &[[f32; 6]]| cut_ends(rows, json!([]), true);
        assert_eq!(ends(&LIMB), [false; 2]);
        assert_eq!(ends(&[LIMB[0], LIMB[2]]), [true; 2]);
        let mut rows = LIMB;
        rows[1][3..5].copy_from_slice(&LIMB[2][3..5]);
        assert_eq!(ends(&rows), [false, true]);
        rows = LIMB;
        rows[2][4] = 0.01;
        assert_eq!(ends(&rows), [false, true]);
        rows[2][3..5].fill(0.002);
        assert_eq!(ends(&rows), [false, true]);
        rows[2][3..5].fill(0.);
        let mut design = parse(&rows).unwrap();
        design.suspended = true;
        let mesh = design.local_mesh(Detail::Near).unwrap();
        assert!(
            mesh.parts[0]
                .vertices
                .iter()
                .any(|a| a.position == [0., 1.6, 0.])
        );
    }

    #[test]
    fn fitted_sweep_ends_keep_the_section_their_joint_needs() {
        let ends = |others| cut_ends(&LIMB, others, true);
        let block = |x: f32, y: f32| json!([{"finish":"wood","at":[x,y,0],"form":{"kind":"box","size":[0.3,0.2,0.3]}}]);
        // Resting on a plate, sunk into one, and clear above it.
        assert_eq!(ends(block(0., 0.9)), [true, false]);
        assert_eq!(ends(block(0., 0.95)), [true, false]);
        assert_eq!(ends(block(0., 0.86)), [false; 2]);
        // Joined only along one side of the rim.
        assert_eq!(ends(block(0.17, 0.91)), [true, false]);
        // A trim ring, a continuing section and a bare rod.
        assert_eq!(
            ends(json!([{"finish":"gold","at":[0,1.6,0],
                "form":{"kind":"ring","radius":0.06,"tube":0.005}}])),
            [false, true]
        );
        assert_eq!(
            ends(json!([{"finish":"opal","form":{"kind":"sweep","sections":[
                LIMB[2],[0.,1.8,0.,0.05,0.05,0.],[0.,2.,0.,0.,0.,0.]]}}])),
            [false, true]
        );
        assert_eq!(
            ends(json!([{"finish":"brass","form":{"kind":"tube",
                "path":[[0,0.5,0],[0,1,0]],"radius":0.02}}])),
            [true, false]
        );
        // A small gem at the tip, or a twin overlapping alongside, is no seat.
        assert_eq!(
            ends(json!([
                {"finish":"opal","at":[0,1.6,0.01],"form":{"kind":"oval","size":[0.05,0.07,0.02]}},
                {"finish":"metal","at":[0.07,0,0],"form":{"kind":"sweep","sections":LIMB}}
            ])),
            [false; 2]
        );
        // The floor trims a foot, but not a limb lying along it.
        let foot = LIMB.map(|[x, y, z, a, b, roll]| [x, y - 1., z, a, b, roll]);
        assert_eq!(cut_ends(&foot, json!([]), false), [true, false]);
        let lying = LIMB.map(|[x, y, z, a, b, roll]| [y - 1.3, 0.07 + x, z, a, b, roll]);
        assert_eq!(cut_ends(&lying, json!([]), false), [false; 2]);
    }

    #[test]
    fn rounding_a_design_at_the_triangle_limit_costs_nothing() {
        let rows: Vec<_> = (0..28)
            .map(|i| {
                let t = i as f32 / 27.;
                [
                    0.3 * (3. * t).sin(),
                    1. + 2. * t,
                    0.,
                    0.03 + 0.03 * t,
                    0.04,
                    0.,
                ]
            })
            .collect();
        let mut design = parse(&rows).unwrap();
        design.suspended = true;
        design.parts[0].repeat = 15;
        design.parts[0].orbit = 2.;
        let flat = 15 * (27 * 5 + 2) * 24 * 2;
        assert!(flat <= TRIANGLE_LIMIT && flat + flat / 15 > TRIANGLE_LIMIT);
        let mesh = design.local_mesh(Detail::Near).unwrap();
        assert!(mesh.triangles() <= flat);
        for copy in 0..15 {
            let q = Quat::from_rotation_y(copy as f32 * TAU / 15.);
            let tip = q * (centre(&rows[27]) + V::Z * 2.);
            let near = mesh.parts[0].vertices.iter().filter(|a| {
                let gap = V::from(a.position).distance(tip);
                gap < 0.02
            });
            // One pole and the ring beside it, rather than a full flat rim.
            assert!(near.count() > 25);
        }
        assert!(design.validate_craft().is_ok());
    }

    #[test]
    fn sweep_rejects_bad_sections_and_preserves_design_limits() {
        let a = [0., 0., 0., 0.1, 0.1, 0.];
        let b = [0., 1., 0., 0.1, 0.1, 0.];
        assert!(parse(&[a]).is_err());
        assert!(parse(&[a, a]).is_err());
        assert!(parse(&[a, b, a]).is_err());
        assert!(parse(&[[0.; 6], [0., 1., 0., 0., 0., 0.]]).is_err());
        for (i, bad) in [
            (0, f32::INFINITY),
            (3, 0.),
            (4, -0.2),
            (5, 361.),
            (5, f32::NAN),
        ] {
            let mut c = b;
            c[i] = bad;
            assert!(!valid_sweep(&[a, c]));
        }
        let rows: Vec<_> = (0..29)
            .map(|i| [0., i as f32 * 0.1, 0., 0.1, 0.1, 0.])
            .collect();
        assert!(parse(&rows).is_err());
        let mut design = parse(&rows[..28]).unwrap();
        design.parts[0].repeat = 48;
        assert_eq!(
            design.generate(Detail::Far).unwrap_err(),
            "Design exceeds triangle budget"
        );
        design.parts[0].repeat = 1;
        design.parts[0].at[0] = 4.99;
        assert!(design.generate(Detail::Near).is_err());
    }

    #[test]
    fn craft_metrics_matches_actual_triangles_across_variants_and_caps_byte_scan() {
        let cases = [
            // Sharp and beveled boxes
            json!({"name":"sharp-box","parts":[
                {"finish":"wood","at":[0,0.2,0],"form":{"kind":"box","size":[0.2,0.4,0.2],"bevel":0.0}}
            ]}),
            json!({"name":"beveled-box","parts":[
                {"finish":"porcelain","at":[0,0.045,0],"form":{"kind":"box","size":[0.014,0.09,0.045],"bevel":0.002}}
            ]}),
            // Oval, ring, tube
            json!({"name":"ornament","parts":[
                {"finish":"brass","at":[0,0.1,0],"form":{"kind":"oval","size":[0.2,0.2,0.2]}},
                {"finish":"gold","at":[0,0.2,0],"form":{"kind":"ring","radius":0.09,"tube":0.015}},
                {"finish":"metal","form":{"kind":"tube","path":[[0,0.2,0],[0,0.5,0]],"radius":0.02,"tip":0.01}}
            ]}),
            // Fluted turn (high actual triangles from a single part)
            json!({"name":"fluted-urn","parts":[
                {"finish":"opal","form":{"kind":"turn","profile":[[0.0,0.0],[0.2,0.02],[0.24,0.3],[0.16,0.55],[0.2,0.7],[0.0,0.72]],"flutes":[16,120.0,0.04]}}
            ]}),
            // Rounded sweep + fibre sweep
            json!({"name":"sweeps","parts":[
                {"finish":"metal","form":{"kind":"sweep","sections":[[0,0,0,0.04,0.04,0],[0,0.4,0,0.05,0.03,30],[0.1,0.8,0,0.03,0.03,60]]}},
                {"finish":"fibre","form":{"kind":"sweep","sections":[[0,0.4,0,0.01,0.01,0],[0.12,0.6,0,0.01,0.01,0]]}}
            ]}),
            // Sheet
            json!({"name":"canopy","parts":[
                {"finish":"canvas","form":{"kind":"sheet","rows":[[[-0.2,0,0],[0.2,0,0]],[[-0.2,0.3,0.05],[0.2,0.3,0.05]]],"thickness":0.01}}
            ]}),
            // Extrude with hole and bevel
            json!({"name":"frame","parts":[
                {"finish":"leather","form":{"kind":"extrude","outline":[[-0.3,0],[0.3,0],[0.3,0.5],[-0.3,0.5]],"holes":[[[-0.1,0.1],[0.1,0.1],[0.1,0.4],[-0.1,0.4]]],"thickness":0.06,"bevel":0.01}}
            ]}),
            // Turned vessel with tilted repeated Fill
            json!({"name":"filled-cup","parts":[
                {"finish":"glass","form":{"kind":"turn","profile":[[0.0,0.0],[0.12,0.0],[0.14,0.28],[0.12,0.30],[0.0,0.02]]}},
                {"finish":"sand","repeat":2,"angles":[10,0,0],"form":{"kind":"fill","profile":[[0.0,0.02],[0.10,0.04],[0.12,0.26]],"level":0.6,"drain":0.0,"repose":25.0}}
            ]}),
            // Lit design for powered() check
            json!({"name":"lamp","parts":[
                {"finish":"light","at":[0,0.2,0],"glow":2.0,"form":{"kind":"oval","size":[0.2,0.4,0.2]}}
            ]}),
        ];
        let root = glam::Mat4::from_rotation_y(0.7);
        for case in cases {
            let design: Design = serde_json::from_value(case).unwrap();
            let m = design.validate_craft_metrics().unwrap();
            let (_, sm) = design.survey_with_metrics(root).unwrap();
            assert_eq!(m, sm, "survey and validate metrics must match for {}", design.name);
            let near = design.local_mesh(Detail::Near).unwrap();
            let far = design.local_mesh(Detail::Far).unwrap();
            assert_eq!(m.triangles, near.triangles(), "{}", design.name);
            assert!(far.triangles() <= m.triangles, "{}", design.name);
            assert_eq!(m.bytes, serde_json::to_vec(&design).unwrap().len());
            assert_eq!(m.parts, design.parts.len());
            assert_eq!(m.copies, design.copy_count());
            if let Some(lit) = design.powered(4.0) {
                assert_eq!(lit.local_mesh(Detail::Near).unwrap().triangles(), m.triangles);
            }
        }
        // Oversized design stops counting cleanly at scan cap without allocating.
        let mut huge = serde_json::from_value::<Design>(json!({"name":"huge","parts":[
            {"finish":"wood","at":[0,0.2,0],"form":{"kind":"box","size":[0.2,0.4,0.2]}}
        ]}))
        .unwrap();
        huge.parts = std::iter::repeat_n(huge.parts[0].clone(), 2000).collect();
        assert_eq!(huge.encoded_bytes(ENCODED_BYTE_SCAN_CAP).unwrap(), None);
        let err = huge.validate_craft_metrics().unwrap_err();
        assert!(err.contains("bytes (limit 24576)"), "{err}");
    }
}

#[cfg(test)]
mod relief_tests;
#[cfg(test)]
mod tips_tests;
