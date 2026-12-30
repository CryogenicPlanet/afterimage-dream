//! Opt-in rigid-body physics for compact invented solid props.
//! Built directly from the authored mesh vertices with a single bounded Jolt
//! convex hull or fitted sphere, preserving exact placement, rendering,
//! raycasts, impulses, and instance identity across unrelated edits.
use crate::{
    data::Prop,
    dynamics::facets::Facets,
    geometry::{Batch, Shape, mesh_id},
    native::{Physics, hull_metrics},
    navigation::Solid,
    scenery_edit::Alteration,
};
use anyhow::{Context, Result, bail, ensure};
use dream_scenery::{
    Asset, Detail,
    design::{Design, Material},
};
use glam::{Mat4, Quat, Vec2, Vec3, Vec3Swizzles, vec3};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, f32::consts::PI, rc::Rc};

pub const MAX_EXTENT: f32 = 0.80;
const MIN_HULL_AXIS: f32 = 0.012;
const MIN_SPHERE_AXIS: f32 = 0.02;
const MIN_SPHERE_RADIUS: f32 = 0.012;
const MAX_SPHERE_RADIUS: f32 = 0.45;
pub(crate) const MAX_PARTS: usize = 24;
pub(crate) const MAX_TRIANGLES: usize = 8_000;
const MAX_HULL_POINTS: usize = 192;
// The hand can be up to two metres above a seven-metre deck.
pub(crate) const MAX_LIFT: f32 = 9.0;
const MIN_MASS: f32 = 0.05;
const MAX_MASS: f32 = 25.0;
const DEFAULT_MASS_MIN: f32 = 0.12;
const DEFAULT_MASS_MAX: f32 = 18.0;
const MAX_VELOCITY: f32 = 12.0;
const MAX_SPIN: f32 = 60.0;

// Built-in gift boxes use Jolt's default 1000 kg/m³ density (~180 kg), so
// game-wide impulse/blast/weapon forces are calibrated to that scale. Convert
// to real kg·m/s for compact props and cap per-hit Δv to prevent tunnelling.
const GAME_IMPULSE_SCALE: f32 = 1.0 / 24.0;
const MAX_HIT_DELTA_V: f32 = 12.0;

fn default_friction() -> f32 {
    0.55
}
fn default_restitution() -> f32 {
    0.16
}
fn default_linear_damping() -> f32 {
    0.05
}
fn default_angular_damping() -> f32 {
    0.08
}
fn is_zero_vec3(v: &[f32; 3]) -> bool {
    *v == [0.; 3]
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LooseCollider {
    #[default]
    Hull,
    Sphere,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct LooseSpec {
    #[serde(default)]
    pub collider: LooseCollider,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mass: Option<f32>,
    #[serde(default = "default_friction")]
    pub friction: f32,
    #[serde(default = "default_restitution")]
    pub restitution: f32,
    #[serde(default = "default_linear_damping")]
    pub linear_damping: f32,
    #[serde(default = "default_angular_damping")]
    pub angular_damping: f32,
    #[serde(default, skip_serializing_if = "is_zero_vec3")]
    pub velocity: [f32; 3],
    #[serde(default, skip_serializing_if = "is_zero_vec3")]
    pub spin: [f32; 3],
}

impl Default for LooseSpec {
    fn default() -> Self {
        Self {
            collider: LooseCollider::Hull,
            mass: None,
            friction: default_friction(),
            restitution: default_restitution(),
            linear_damping: default_linear_damping(),
            angular_damping: default_angular_damping(),
            velocity: [0.; 3],
            spin: [0.; 3],
        }
    }
}

impl LooseSpec {
    pub fn validate(&self) -> Result<()> {
        if let Some(mass) = self.mass {
            ensure!(
                mass.is_finite() && (MIN_MASS..=MAX_MASS).contains(&mass),
                "Loose mass must be between {MIN_MASS} and {MAX_MASS} kg."
            );
        }
        ensure!(
            self.friction.is_finite() && (0.02..=1.5).contains(&self.friction),
            "Loose friction must be between 0.02 and 1.5."
        );
        ensure!(
            self.restitution.is_finite() && (0.0..=0.85).contains(&self.restitution),
            "Loose restitution must be between 0 and 0.85."
        );
        ensure!(
            self.linear_damping.is_finite() && (0.0..=4.0).contains(&self.linear_damping),
            "Loose linearDamping must be between 0 and 4."
        );
        ensure!(
            self.angular_damping.is_finite() && (0.0..=4.0).contains(&self.angular_damping),
            "Loose angularDamping must be between 0 and 4."
        );
        let v = Vec3::from(self.velocity);
        let w = Vec3::from(self.spin);
        ensure!(
            v.is_finite() && v.length() <= MAX_VELOCITY,
            "Loose velocity must be finite with speed at most {MAX_VELOCITY} m/s."
        );
        ensure!(
            w.is_finite() && w.length() <= MAX_SPIN,
            "Loose spin must be finite with angular speed at most {MAX_SPIN} rad/s."
        );
        Ok(())
    }
}

enum PreparedCollider {
    Hull {
        center: Vec3,
        points: Vec<Vec3>,
        max_convex_radius: f32,
        auto_density: f32,
    },
    Sphere {
        center: Vec3,
        radius: f32,
        mass: f32,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum AcousticMaterial {
    Glass,
    #[default]
    Wood,
    Ceramic,
    Metal,
}

impl AcousticMaterial {
    const fn rank(self) -> u8 {
        match self {
            Self::Wood => 0,
            Self::Ceramic => 1,
            Self::Metal => 2,
            Self::Glass => 3,
        }
    }

    pub(crate) const fn combine(self, other: Self) -> Self {
        if self.rank() >= other.rank() {
            self
        } else {
            other
        }
    }
}

fn part_acoustic(m: Material) -> (AcousticMaterial, bool) {
    match m {
        Material::Glass
        | Material::Clear
        | Material::Prism
        | Material::Opal
        | Material::Light
        | Material::Fibre => (AcousticMaterial::Glass, false),
        Material::Metal | Material::Gold | Material::Brass => (AcousticMaterial::Metal, false),
        Material::Porcelain | Material::Stone | Material::Sand => {
            (AcousticMaterial::Ceramic, matches!(m, Material::Sand))
        }
        Material::Wood | Material::Ink => (AcousticMaterial::Wood, false),
        Material::Velvet
        | Material::Canvas
        | Material::Denim
        | Material::Leaf
        | Material::Leather => (AcousticMaterial::Wood, true),
    }
}

fn acoustic_profile(design: &Design, surface: &Alteration) -> (AcousticMaterial, bool) {
    if design.parts.is_empty() {
        return if surface.metal.is_some_and(|m| m >= 0.7) {
            (AcousticMaterial::Metal, false)
        } else {
            (AcousticMaterial::Wood, false)
        };
    }
    let mut counts = [0_usize; 4];
    let mut soft = 0_usize;
    for part in &design.parts {
        let (mat, is_soft) = part_acoustic(part.finish);
        counts[mat.rank() as usize] += 1;
        if is_soft {
            soft += 1;
        }
    }
    let order = [
        AcousticMaterial::Wood,
        AcousticMaterial::Ceramic,
        AcousticMaterial::Metal,
        AcousticMaterial::Glass,
    ];
    let mut chosen = AcousticMaterial::Wood;
    let mut best = 0_usize;
    for mat in order {
        let n = counts[mat.rank() as usize];
        // Break ties toward the more resonant material (Glass > Metal > Ceramic > Wood).
        if n >= best && n > 0 {
            best = n;
            chosen = mat;
        }
    }
    if surface.metal.is_some_and(|m| m >= 0.7) && chosen != AcousticMaterial::Glass {
        return (AcousticMaterial::Metal, false);
    }
    (chosen, soft * 2 >= design.parts.len())
}

struct PreparedLoose {
    mesh: Rc<Asset>,
    scale: f32,
    bounds_min: Vec3,
    bounds_max: Vec3,
    world_xz_min: Vec2,
    world_xz_max: Vec2,
    collider: PreparedCollider,
    surface: Alteration,
    acoustic: AcousticMaterial,
    damped: bool,
    spec: LooseSpec,
}

fn material_density(m: Material) -> f32 {
    match m {
        Material::Metal | Material::Brass | Material::Gold => 3200.,
        Material::Stone
        | Material::Porcelain
        | Material::Glass
        | Material::Clear
        | Material::Prism
        | Material::Opal => 1800.,
        Material::Sand => 1600.,
        Material::Wood => 650.,
        Material::Velvet | Material::Canvas | Material::Denim | Material::Leaf | Material::Leather => {
            400.
        }
        Material::Light | Material::Fibre | Material::Ink => 900.,
    }
}

fn average_density(design: &Design) -> f32 {
    if design.parts.is_empty() {
        900.
    } else {
        design
            .parts
            .iter()
            .map(|p| material_density(p.finish))
            .sum::<f32>()
            / design.parts.len() as f32
    }
}

fn default_mass(design: &Design, volume: f32) -> f32 {
    (volume * average_density(design)).clamp(DEFAULT_MASS_MIN, DEFAULT_MASS_MAX)
}

fn sample_hull_points(points: &[Vec3]) -> Vec<Vec3> {
    let mut seen = HashSet::with_capacity(points.len().min(MAX_HULL_POINTS * 2));
    let mut unique = Vec::with_capacity(points.len().min(512));
    for &p in points {
        let key = (p * 2000.).round().as_ivec3();
        if seen.insert(key) {
            unique.push(p);
        }
    }
    if unique.len() <= MAX_HULL_POINTS {
        return unique;
    }

    // Preserve exact apexes, flat bases, and outer shoulders with cardinal
    // axes, octant corners, and evenly spread Fibonacci sphere directions.
    let mut dirs = Vec::with_capacity(MAX_HULL_POINTS);
    for axis in [
        Vec3::X,
        Vec3::NEG_X,
        Vec3::Y,
        Vec3::NEG_Y,
        Vec3::Z,
        Vec3::NEG_Z,
    ] {
        dirs.push(axis);
    }
    for sx in [-1_f32, 1.] {
        for sy in [-1_f32, 1.] {
            for sz in [-1_f32, 1.] {
                dirs.push(vec3(sx, sy, sz).normalize());
            }
        }
    }
    let fib = MAX_HULL_POINTS - dirs.len();
    let golden = PI * (3. - 5_f32.sqrt());
    for i in 0..fib {
        let y = 1. - 2. * (i as f32 + 0.5) / fib as f32;
        let r = (1. - y * y).max(0.).sqrt();
        let theta = golden * i as f32;
        dirs.push(vec3(theta.cos() * r, y, theta.sin() * r));
    }

    let mut picked = vec![false; unique.len()];
    let mut out = Vec::with_capacity(MAX_HULL_POINTS);
    for d in dirs {
        let mut best_i = 0;
        let mut best_dot = f32::NEG_INFINITY;
        for (i, &p) in unique.iter().enumerate() {
            let proj = p.dot(d);
            if proj > best_dot {
                best_dot = proj;
                best_i = i;
            }
        }
        if !picked[best_i] {
            picked[best_i] = true;
            out.push(unique[best_i]);
        }
    }
    out
}

fn axis_span(points: &[Vec3], axis: Vec3) -> f32 {
    let mut lo = f32::INFINITY;
    let mut hi = f32::NEG_INFINITY;
    for &p in points {
        let d = p.dot(axis);
        lo = lo.min(d);
        hi = hi.max(d);
    }
    (hi - lo).max(0.)
}

/// Minimum span across world axes and principal axes of the point cloud.
/// Every test axis is unit-length so this never under-estimates a thick shape
/// while catching arbitrarily rotated thin sheets, blades, and needles.
fn min_oriented_thickness(points: &[Vec3]) -> f32 {
    let n = points.len() as f32;
    let mean = points.iter().copied().sum::<Vec3>() / n;
    let mut cov = [[0_f64; 3]; 3];
    for &p in points {
        let a = (p - mean).as_dvec3().to_array();
        for i in 0..3 {
            for j in i..3 {
                cov[i][j] += a[i] * a[j];
            }
        }
    }
    cov[1][0] = cov[0][1];
    cov[2][0] = cov[0][2];
    cov[2][1] = cov[1][2];

    let mut vecs = [[1_f64, 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    for _ in 0..12 {
        let (p, q) = [(0, 1), (0, 2), (1, 2)]
            .into_iter()
            .max_by(|&(a, b), &(c, d)| cov[a][b].abs().total_cmp(&cov[c][d].abs()))
            .unwrap();
        let apq = cov[p][q];
        if apq.abs() <= 1e-12 {
            break;
        }
        let tau = (cov[q][q] - cov[p][p]) / (2. * apq);
        let t = if tau >= 0. {
            1. / (tau + (1. + tau * tau).sqrt())
        } else {
            -1. / (-tau + (1. + tau * tau).sqrt())
        };
        let c = 1. / (1. + t * t).sqrt();
        let s = t * c;
        let app = cov[p][p];
        let aqq = cov[q][q];
        cov[p][p] = app - t * apq;
        cov[q][q] = aqq + t * apq;
        cov[p][q] = 0.;
        cov[q][p] = 0.;
        let r = 3 - p - q;
        let arp = cov[r][p];
        let arq = cov[r][q];
        cov[r][p] = c * arp - s * arq;
        cov[p][r] = cov[r][p];
        cov[r][q] = s * arp + c * arq;
        cov[q][r] = cov[r][q];
        for row in &mut vecs {
            let vp = row[p];
            let vq = row[q];
            row[p] = c * vp - s * vq;
            row[q] = s * vp + c * vq;
        }
    }

    let mut min_span = axis_span(points, Vec3::X)
        .min(axis_span(points, Vec3::Y))
        .min(axis_span(points, Vec3::Z));
    for col in 0..3 {
        let axis = vec3(vecs[0][col] as f32, vecs[1][col] as f32, vecs[2][col] as f32);
        if let Some(u) = axis.try_normalize() {
            min_span = min_span.min(axis_span(points, u));
        }
    }
    min_span
}

fn fit_sphere(points: &[Vec3], lo: Vec3, hi: Vec3) -> (Vec3, f32) {
    // Compare AABB-centered bounding sphere (exact for symmetric shapes)
    // against Ritter's bounding sphere (tighter for asymmetric shapes).
    let box_center = (lo + hi) * 0.5;
    let box_r = points
        .iter()
        .map(|&p| p.distance(box_center))
        .fold(0_f32, f32::max);

    let mut extremes = [points[0]; 6];
    for &p in points {
        if p.x < extremes[0].x {
            extremes[0] = p;
        }
        if p.x > extremes[1].x {
            extremes[1] = p;
        }
        if p.y < extremes[2].y {
            extremes[2] = p;
        }
        if p.y > extremes[3].y {
            extremes[3] = p;
        }
        if p.z < extremes[4].z {
            extremes[4] = p;
        }
        if p.z > extremes[5].z {
            extremes[5] = p;
        }
    }
    let pairs = [
        (extremes[0], extremes[1]),
        (extremes[2], extremes[3]),
        (extremes[4], extremes[5]),
    ];
    let (a, b) = pairs
        .into_iter()
        .max_by(|p, q| p.0.distance_squared(p.1).total_cmp(&q.0.distance_squared(q.1)))
        .unwrap();
    let mut center = (a + b) * 0.5;
    let mut radius = a.distance(b) * 0.5;
    for &p in points {
        let delta = p - center;
        let d2 = delta.length_squared();
        if d2 > radius * radius {
            let d = d2.sqrt();
            let next_r = (radius + d) * 0.5;
            center += delta * ((next_r - radius) / d);
            radius = next_r;
        }
    }
    // Guarantee every point lies strictly within or on the sphere surface.
    let ritter_r = points
        .iter()
        .map(|&p| p.distance(center))
        .fold(radius, f32::max);

    if box_r <= ritter_r {
        (box_center, box_r)
    } else {
        (center, ritter_r)
    }
}

fn world_xz_bounds(prop: &Prop, lo: Vec3, hi: Vec3, sphere: Option<(Vec3, f32)>) -> (Vec2, Vec2) {
    let yaw = prop.finish.yaw.unwrap_or(0.).to_radians();
    let m = Mat4::from_rotation_y(yaw);
    let center = (lo + hi) * 0.5;
    let half = (hi - lo) * 0.5;
    let world_c = prop.at() + m.transform_point3(center).xz();
    let world_h = (m.x_axis.truncate().abs() * half.x
        + m.y_axis.truncate().abs() * half.y
        + m.z_axis.truncate().abs() * half.z)
        .xz();
    let mut w_lo = world_c - world_h;
    let mut w_hi = world_c + world_h;
    if let Some((sc, r)) = sphere {
        let wc = prop.at() + m.transform_point3(sc).xz();
        w_lo = w_lo.min(wc - Vec2::splat(r));
        w_hi = w_hi.max(wc + Vec2::splat(r));
    }
    (w_lo, w_hi)
}

fn coating(prop: &Prop, design: &Design) -> (Alteration, Option<Design>) {
    let mut surface = Alteration {
        color: prop.finish.color,
        glow: prop.finish.glow,
        roughness: prop.finish.roughness,
        metal: prop.finish.metal,
        ..Default::default()
    };
    let powered = prop.finish.glow.and_then(|g| design.powered(g));
    if powered.is_some() {
        surface.glow = None;
    }
    (surface, powered)
}

fn prepare(prop: &Prop, validate_hull: bool) -> Result<PreparedLoose> {
    let spec = prop
        .loose
        .as_ref()
        .context("Prop does not have loose physics enabled.")?;
    ensure!(
        prop.asset == "custom",
        "Use loose() only on a custom craft() or buildHere() prop."
    );
    let design = prop
        .design
        .as_ref()
        .context("Use loose() only on a custom craft() or buildHere() prop.")?;
    ensure!(
        !design.suspended,
        "A loose prop must be a grounded solid design (not suspended)."
    );
    ensure!(
        prop.breaches.is_empty(),
        "A loose prop cannot carry wall breaches."
    );
    ensure!(
        prop.parked.is_empty(),
        "A loose prop cannot carry mounted motion."
    );
    ensure!(
        prop.finish.lift.unwrap_or(0.) <= MAX_LIFT,
        "Keep loose prop starting lift within 0–{MAX_LIFT} m."
    );
    ensure!(
        design.parts.len() <= MAX_PARTS,
        "Loose props support at most {MAX_PARTS} parts (got {}).",
        design.parts.len()
    );
    spec.validate()?;

    let (surface, powered) = coating(prop, design);
    let effective = powered.as_ref().unwrap_or(design);
    let mesh = effective
        .local_mesh(Detail::Near)
        .map_err(anyhow::Error::msg)?;
    let triangles = mesh.triangles();
    ensure!(
        triangles <= MAX_TRIANGLES,
        "Loose props support at most {MAX_TRIANGLES} triangles (got {triangles})."
    );

    let scale = prop.finish.scale.unwrap_or(1.);
    let scaled: Vec<Vec3> = mesh
        .parts
        .iter()
        .flat_map(|part| part.vertices.iter())
        .map(|v| Vec3::from(v.position) * scale)
        .collect();
    ensure!(scaled.len() >= 4, "Loose prop mesh has too few vertices.");

    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    for &p in &scaled {
        ensure!(p.is_finite(), "Loose prop mesh contains non-finite vertices.");
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let size = hi - lo;
    ensure!(
        size.x <= MAX_EXTENT + 1e-4 && size.y <= MAX_EXTENT + 1e-4 && size.z <= MAX_EXTENT + 1e-4,
        "Loose props must fit within {MAX_EXTENT:.2} m per axis (got {:.2} × {:.2} × {:.2} m).",
        size.x,
        size.y,
        size.z
    );
    ensure!(
        lo.y + prop.finish.lift.unwrap_or(0.) >= -0.015,
        "Keep loose prop geometry above the floor."
    );

    let (collider, sphere_bound) = match spec.collider {
        LooseCollider::Hull => {
            let center = (lo + hi) * 0.5;
            let points: Vec<Vec3> = sample_hull_points(&scaled)
                .into_iter()
                .map(|p| p - center)
                .collect();
            let mut min_thickness = min_oriented_thickness(&points);
            ensure!(
                min_thickness >= MIN_HULL_AXIS,
                "Loose convex hull requires at least {:.3} m thickness (got {:.3} m).",
                MIN_HULL_AXIS,
                min_thickness
            );
            let mut max_convex_radius = (min_thickness * 0.2).min(0.015);
            if validate_hull {
                let Some((_, plane_thickness)) = hull_metrics(&points, max_convex_radius) else {
                    bail!(
                        "Could not build a solid convex hull for '{}'. Give it nonzero 3D thickness.",
                        prop.name()
                    );
                };
                min_thickness = min_thickness.min(plane_thickness);
                ensure!(
                    min_thickness >= MIN_HULL_AXIS,
                    "Loose convex hull requires at least {:.3} m thickness (got {:.3} m).",
                    MIN_HULL_AXIS,
                    min_thickness
                );
                max_convex_radius = (min_thickness * 0.2).min(0.015);
            }
            (
                PreparedCollider::Hull {
                    center,
                    points,
                    max_convex_radius,
                    auto_density: average_density(design),
                },
                None,
            )
        }
        LooseCollider::Sphere => {
            ensure!(
                size.max_element() >= MIN_SPHERE_AXIS,
                "Loose sphere collider requires a prop at least {MIN_SPHERE_AXIS:.2} m across."
            );
            let (center, radius) = fit_sphere(&scaled, lo, hi);
            ensure!(
                radius.is_finite() && (MIN_SPHERE_RADIUS..=MAX_SPHERE_RADIUS).contains(&radius),
                "Fitted sphere radius ({radius:.3} m) must be between {MIN_SPHERE_RADIUS:.3} and {MAX_SPHERE_RADIUS:.2} m."
            );
            ensure!(
                center.y - radius >= lo.y - 0.015 && radius <= size.min_element() * 0.62,
                "Use collider:'sphere' only for roughly spherical shapes."
            );
            let volume = (4.0 / 3.0) * PI * radius * radius * radius;
            let mass = spec.mass.unwrap_or_else(|| default_mass(design, volume));
            (
                PreparedCollider::Sphere {
                    center,
                    radius,
                    mass,
                },
                Some((center, radius)),
            )
        }
    };

    let (world_xz_min, world_xz_max) = world_xz_bounds(prop, lo, hi, sphere_bound);
    ensure!(
        world_xz_min.x > -24.
            && world_xz_max.x < 24.
            && world_xz_min.y > -17.
            && world_xz_max.y < 17.,
        "Keep loose prop geometry inside the scene."
    );

    let (acoustic, damped) = acoustic_profile(effective, &surface);
    Ok(PreparedLoose {
        mesh: Rc::new(mesh),
        scale,
        bounds_min: lo,
        bounds_max: hi,
        world_xz_min,
        world_xz_max,
        collider,
        surface,
        acoustic,
        damped,
        spec: spec.clone(),
    })
}

/// Validate a custom prop's loose settings and bounded Jolt collider before commit.
pub(crate) fn validate_custom_loose(prop: &Prop) -> Result<()> {
    prepare(prop, true).map(|_| ())
}

/// World-space XZ AABB of a loose custom prop at its authored placement,
/// without rebuilding its Jolt hull.
pub(crate) fn prop_world_xz_bounds(prop: &Prop) -> Result<(Vec2, Vec2)> {
    let prep = prepare(prop, false)?;
    Ok((prep.world_xz_min, prep.world_xz_max))
}

fn floor_cover_height(solids: &[Solid], at: Vec2, rot: Quat, lo: Vec3, hi: Vec3) -> f32 {
    let center = (lo + hi) * 0.5;
    let half = (hi - lo) * 0.5;
    let m = Mat4::from_rotation_y(rot.to_euler(glam::EulerRot::YXZ).0);
    let world_c = at + m.transform_point3(center).xz();
    let world_h = (m.x_axis.truncate().abs() * half.x
        + m.y_axis.truncate().abs() * half.y
        + m.z_axis.truncate().abs() * half.z)
        .xz();
    let mut top = 0_f32;
    for s in solids {
        let s_top = s.top();
        if s_top > top && s_top <= Solid::FLOOR_COVER {
            let s_half = s.size.xz() * 0.5;
            if (world_c - s.center.xz()).abs().cmple(world_h + s_half).all() {
                top = s_top;
            }
        }
    }
    top
}

pub(crate) struct CustomBody {
    pub(crate) mesh_id: u64,
    pub(crate) mesh: Rc<Asset>,
    pub(crate) facets: Facets,
    pub(crate) scale: f32,
    pub(crate) local_offset: Vec3,
    pub(crate) bounds_min: Vec3,
    pub(crate) bounds_max: Vec3,
    pub(crate) sphere_radius: Option<f32>,
    pub(crate) mass: f32,
    pub(crate) acoustic: AcousticMaterial,
    pub(crate) damped: bool,
    pub(crate) surface: Alteration,
}

pub(super) struct Repaint {
    surface: Alteration,
    acoustic: AcousticMaterial,
    damped: bool,
    mesh: Option<Rc<Asset>>,
}

impl CustomBody {
    pub(super) fn repaint(&self, old: &Prop, next: &Prop) -> Result<Repaint> {
        let design = next.design.as_ref().context("Missing loose design")?;
        let (surface, powered) = coating(next, design);
        let (acoustic, damped) = acoustic_profile(powered.as_ref().unwrap_or(design), &surface);
        // A lamp inside a larger model owns its glow. Only its changes
        // need new vertices. Shape, silhouette and local basis are identical.
        let mesh = if old.finish.glow != next.finish.glow
            && (powered.is_some() || (old.finish.glow.is_some() && self.surface.glow.is_none()))
        {
            Some(Rc::new(powered.as_ref().unwrap_or(design)
                .local_mesh(Detail::Near).map_err(anyhow::Error::msg)?))
        } else {
            None
        };
        Ok(Repaint {
            surface,
            acoustic,
            damped,
            mesh,
        })
    }

    pub(super) fn apply_repaint(&mut self, paint: Repaint) {
        self.surface = paint.surface;
        self.acoustic = paint.acoustic;
        self.damped = paint.damped;
        if let Some(mesh) = paint.mesh {
            self.mesh_id = mesh_id();
            // Powered and unpowered finishes may batch different faces
            // together, so no triangle or part indices can be reused.
            self.facets = Facets::solid(&mesh);
            self.mesh = mesh;
        }
    }

    pub(crate) fn spawn(
        engine: &Physics,
        prop: &Prop,
        solids: &[Solid],
    ) -> Option<(i32, Mat4, Vec3, Self)> {
        let prep = prepare(prop, false).ok()?;
        let yaw = prop.finish.yaw.unwrap_or(0.).to_radians();
        let rot = Quat::from_rotation_y(yaw);
        let lift = prop.finish.lift.unwrap_or(0.);
        let spawn_y = if lift <= Solid::FLOOR_COVER {
            lift.max(floor_cover_height(
                solids,
                prop.at(),
                rot,
                prep.bounds_min,
                prep.bounds_max,
            ))
        } else {
            lift
        };
        let origin = vec3(prop.x, spawn_y, prop.z);
        let vel = Vec3::from(prep.spec.velocity);
        let spin = Vec3::from(prep.spec.spin);

        let (id, pos, local_offset, sphere_radius, mass) = match &prep.collider {
            PreparedCollider::Hull {
                center,
                points,
                max_convex_radius,
                auto_density,
            } => {
                let pos = origin + rot * *center;
                let (id, mass) = engine.hull(
                    points,
                    *max_convex_radius,
                    pos,
                    rot,
                    vel,
                    spin,
                    prep.spec.mass,
                    *auto_density,
                    DEFAULT_MASS_MIN,
                    DEFAULT_MASS_MAX,
                    prep.spec.friction,
                    prep.spec.restitution,
                    prep.spec.linear_damping,
                    prep.spec.angular_damping,
                )?;
                (id, pos, *center, None, mass)
            }
            PreparedCollider::Sphere {
                center,
                radius,
                mass,
            } => {
                let mut pos = origin + rot * *center;
                pos.y = pos.y.max(spawn_y + prep.bounds_min.y.max(0.) + *radius);
                let id = engine.sphere(
                    *radius,
                    pos,
                    rot,
                    vel,
                    spin,
                    *mass,
                    prep.spec.friction,
                    prep.spec.restitution,
                    prep.spec.linear_damping,
                    prep.spec.angular_damping,
                )?;
                (id, pos, *center, Some(*radius), *mass)
            }
        };

        let pose = Mat4::from_rotation_translation(rot, pos);
        let size = prep.bounds_max - prep.bounds_min;
        let facets = Facets::solid(&prep.mesh);
        let body = Self {
            mesh_id: mesh_id(),
            mesh: prep.mesh,
            facets,
            scale: prep.scale,
            local_offset,
            bounds_min: prep.bounds_min - local_offset,
            bounds_max: prep.bounds_max - local_offset,
            sphere_radius,
            mass,
            acoustic: prep.acoustic,
            damped: prep.damped,
            surface: prep.surface,
        };
        Some((id, pose, size, body))
    }

    pub(crate) fn render_transform(&self, pose: Mat4) -> Mat4 {
        pose * Mat4::from_translation(-self.local_offset) * Mat4::from_scale(Vec3::splat(self.scale))
    }

    pub(crate) fn local_center(&self) -> Vec3 {
        (self.bounds_min + self.bounds_max) * 0.5
    }

    pub(crate) fn closest_local_point(&self, local: Vec3) -> Vec3 {
        match self.sphere_radius {
            Some(r) => local.clamp_length_max(r),
            None => local.clamp(self.bounds_min, self.bounds_max),
        }
    }

    pub(crate) fn impulse_scale(&self, raw_impulse: Vec3) -> Vec3 {
        (raw_impulse * GAME_IMPULSE_SCALE).clamp_length_max(self.mass * MAX_HIT_DELTA_V)
    }

    pub(crate) fn hit_fraction(&self, pose: Mat4, start: Vec3, end: Vec3, sight: bool) -> Option<f32> {
        let inv = self.render_transform(pose).inverse();
        let a = inv.transform_point3(start);
        let b = inv.transform_point3(end);
        if !self.facets.bounds.crosses(a, b) {
            return None;
        }
        self.facets
            .cast(&self.mesh, [a, b - a], 1., 0., sight, |v| v)
            .map(|(t, _, _)| t)
    }

    pub(crate) fn surface_hit(
        &self,
        pose: Mat4,
        eye: Vec3,
        unit: Vec3,
        limit: f32,
    ) -> Option<(f32, Vec3, Vec3, Vec3)> {
        let m = self.render_transform(pose);
        let inv = m.inverse();
        let p = inv.transform_point3(eye);
        let d = inv.transform_vector3(unit);
        if !self.facets.bounds.crosses(p, p + d * limit) {
            return None;
        }
        let (distance, normal, _) = self.facets.cast(&self.mesh, [p, d], limit, 0., false, |v| v)?;
        let local_normal = if normal.dot(d) > 0. { -normal } else { normal };
        let world_normal = m.transform_vector3(local_normal).try_normalize()?;
        Some((distance, world_normal, p + d * distance, local_normal))
    }

    pub(crate) fn draw(&self, pose: Mat4, b: &mut Batch) {
        let m = self.render_transform(pose);
        let key = b.mover(self.mesh_id, self.mesh.clone(), std::iter::once(m));
        if !self.surface.empty() && let Shape::Moving(id, slot, _) = key {
                for alpha in [false, true] {
                    let map = if alpha { &mut b.alpha } else { &mut b.opaque };
                    if let Some(list) = map.get_mut(&Shape::Moving(id, slot, alpha))
                        && let Some(inst) = list.last_mut()
                    {
                        self.surface.apply_surface(inst);
                    }
                }
        }
        b.mark_design(key);
    }
}
