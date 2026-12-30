//! Bounded shapes for a live Architect. This accepts data and never executes
//! code or resolves paths. Prepare and validate the whole recipe before a
//! world can replace an object or publish a successful edit.
use crate::{Asset, Detail, model::*};
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Design {
    pub name: String,
    pub parts: Vec<Piece>,
    #[serde(default)]
    pub suspended: bool,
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
    pub finish: Material,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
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
    Glass,
    Porcelain,
    Velvet,
    Leaf,
    Light,
    Ink,
    Leather,
}
impl Material {
    fn surface(self, rgb: Option<u32>) -> Finish {
        let (name, c, r, m, a, e) = match self {
            Self::Wood => ("walnut", 0x6c402a, 39, 4, 100, 0),
            Self::Stone => ("stone", 0x8b8b8e, 48, 11, 100, 0),
            Self::Metal => ("steel", 0xc2c7d2, 25, 81, 100, 0),
            Self::Gold => ("gilt", 0xd49a4c, 23, 79, 100, 0),
            Self::Glass => ("crystal", 0x8dd3dd, 10, 20, 36, 0),
            Self::Porcelain => ("porcelain", 0xffeddf, 22, 0, 100, 0),
            Self::Velvet => ("velvet", 0x84253d, 68, 0, 100, 0),
            Self::Leaf => ("leaf", 0x365635, 61, 0, 100, 0),
            Self::Light => ("filament", 0xffc281, 30, 0, 100, 18),
            Self::Ink => ("shadow", 0x14121c, 74, 1, 100, 0),
            Self::Leather => ("leather", 0x733821, 48, 3, 100, 0),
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
    },
    Tube {
        path: Vec<[f32; 3]>,
        radius: f32,
        #[serde(default)]
        tip: Option<f32>,
    },
}
const LIMIT: usize = 192;
const BOUNDS: f32 = 7.;
// Each expression is checked before generating indices, even if a later
// expression is the one that makes the whole creation invalid.
fn length(v: f32) -> bool {
    (0.002..=6.).contains(&v)
}
fn xyz(v: &[f32; 3]) -> bool {
    v.iter().all(|x| x.abs() <= BOUNDS)
}

impl Piece {
    fn prepare(&self) -> Result<Finish, &'static str> {
        if !(1..=48).contains(&self.repeat)
            || !(0.0..=5.).contains(&self.orbit)
            || !xyz(&self.at)
            || !self.angles.iter().all(|a| a.abs() <= 360.)
        {
            return Err("Invalid placement, angle or radial repeat");
        }
        let ok = match &self.form {
            Shape::Box { size, bevel } => {
                size.iter().copied().all(length) && (0.0..=1.).contains(bevel)
            }
            Shape::Oval { size } => size.iter().copied().all(length),
            Shape::Ring { radius, tube } => length(*radius) && length(*tube) && tube < radius,
            Shape::Turn { profile } => {
                (2..=26).contains(&profile.len())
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
        };
        if !ok {
            return Err("Malformed geometry");
        }
        let rgb = if let Some(hex) = &self.color {
            let digits = hex.strip_prefix('#').unwrap_or(hex);
            if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err("Expected six hex digits");
            }
            Some(u32::from_str_radix(digits, 16).map_err(|_| "Invalid finish")?)
        } else {
            None
        };
        Ok(self.finish.surface(rgb))
    }
    fn draw(&self, m: &mut Model, paint: Finish) {
        let [x, y, z] = self.angles.map(f32::to_radians);
        let ori = Quat::from_euler(glam::EulerRot::YXZ, y, x, z);
        for j in 0..self.repeat {
            let rad = j as f32 * TAU / self.repeat as f32;
            let q = Quat::from_rotation_y(rad);
            let p = q * (V::from_array(self.at) + V::Z * self.orbit);
            m.apply(p, q * ori, |m| match &self.form {
                Shape::Box { size, bevel } => m.block(paint, V::ZERO, V::from_array(*size), *bevel),
                Shape::Oval { size } => m.oval(paint, V::ZERO, V::from_array(*size) * 0.5, 20),
                Shape::Ring { radius, tube } => m.ring(paint, V::ZERO, *radius, *tube, 40),
                Shape::Turn { profile } => m.turn(paint, V::ZERO, 36, profile),
                Shape::Tube { path, radius, tip } => {
                    let n = path.len() - 1;
                    let last = tip.unwrap_or(*radius);
                    m.tube(paint, 10, n, |t| {
                        (
                            V::from_array(path[(t * n as f32).round() as usize]),
                            mix(*radius, last, t),
                        )
                    });
                }
            });
        }
    }
}

impl Design {
    pub fn parse(source: &str) -> Result<Self, &'static str> {
        if source.len() > 24576 {
            return Err("Design exceeds 24 KiB");
        }
        let design: Self = serde_json::from_str(source).map_err(|_| "Invalid design JSON")?;
        design.prepare()?;
        Ok(design)
    }
    fn prepare(&self) -> Result<Vec<Finish>, &'static str> {
        if self.name.trim().is_empty()
            || self.name.len() > 48
            || self.name.chars().any(char::is_control)
            || !(1..=48).contains(&self.parts.len())
        {
            return Err("Expected a name and 1–48 parts");
        }
        if self.parts.iter().map(|p| p.repeat as usize).sum::<usize>() > LIMIT {
            return Err("Too many instances");
        }
        self.parts.iter().map(Piece::prepare).collect()
    }
    pub fn generate(&self, detail: Detail) -> Result<Asset, &'static str> {
        let finishes = self.prepare()?;
        let mut m = Model::default();
        m.distant = detail == Detail::Far;
        // Use the canonical dense pass to measure the same occupied space at
        // either detail level. Separate components leave walkable gaps open.
        let mut budget = 0;
        let mut bounds = Vec::new();
        for (piece, paint) in self.parts.iter().zip(finishes) {
            let mut part = Model::default();
            let mut single = piece.clone();
            single.repeat = 1;
            single.draw(&mut part, paint);
            let single_asset = part.finish();
            budget += single_asset.triangles() * piece.repeat as usize;
            if budget > 105_000 {
                return Err("Design exceeds triangle budget");
            }
            for copy in 0..piece.repeat {
                let q = Quat::from_rotation_y(TAU * copy as f32 / piece.repeat as f32);
                let mut min = V::splat(f32::INFINITY);
                let mut max = -min;
                for vertex in single_asset.parts.iter().flat_map(|p| &p.vertices) {
                    let pos = q * V::from_array(vertex.position);
                    min = min.min(pos);
                    max = max.max(pos);
                }
                // A splayed foot terminating at y=0 has a sloping end
                // plane. Trim the part meeting the floor as a joiner would.
                let foot =
                    matches!(piece.form, Shape::Tube { .. }) && !self.suspended && max.y > 0.05;
                if min.y < if foot { -0.085 } else { -0.02 } {
                    return Err(
                        "A part is below the floor. Set each foot at y=0. Box and oval positions refer to their centres.",
                    );
                }
                if max.y > BOUNDS || min.x.min(min.z) < -5. || max.x.max(max.z) > 5. {
                    return Err(
                        "Part outside a 10 × 7 × 10 m volume. Use local coordinates centred on the base.",
                    );
                }
                min.y = min.y.max(0.);
                if max.y > 0.055 {
                    m.solid((min + max) * 0.5, (max - min).max(V::splat(0.008)));
                }
                bounds.push((min, max));
            }
            piece.draw(&mut m, paint);
        }
        let mut result = m.finish();
        for vertex in result.parts.iter_mut().flat_map(|p| &mut p.vertices) {
            vertex.position[1] = vertex.position[1].max(0.);
        }
        if result.triangles() < 8 {
            return Err("Empty shape");
        }
        if !self.suspended {
            // Broad-phase support graph for authored assemblies. This catches
            // detached pieces without requiring watertight solid geometry.
            let mut attached: Vec<_> = bounds.iter().map(|(lo, _)| lo.y <= 0.025).collect();
            let mut reached: Vec<usize> = (0..bounds.len()).filter(|&i| attached[i]).collect();
            if reached.is_empty() {
                return Err("Place the base at local [0,0,0] on the floor");
            }
            let mut base_min = V::splat(f32::INFINITY);
            let mut base_max = -base_min;
            for &i in &reached {
                base_min = base_min.min(bounds[i].0);
                base_max = base_max.max(bounds[i].1);
            }
            let tol = V::splat(0.019);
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
                return Err(
                    "A floating part is detached. Join the pieces using shared coordinates.",
                );
            }
            // An agent may have added the placement to the part offsets too.
            // Keep the global anchor directly under the object's actual feet.
            let pivot = (base_min + base_max) * v(0.5, 0., 0.5);
            if pivot.x.abs().max(pivot.z.abs()) > 0.05 {
                for vert in result.parts.iter_mut().flat_map(|p| &mut p.vertices) {
                    vert.position = (V::from_array(vert.position) - pivot).into();
                }
                for b in &mut result.boxes {
                    b[0] -= pivot.x;
                    b[2] -= pivot.z;
                }
            }
        }
        Ok(result)
    }
}
