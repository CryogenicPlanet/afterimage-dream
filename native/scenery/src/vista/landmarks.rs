//! Larger-than-life assemblies use the same bounded shapes as a small
//! prop. Each design is meshed once and can be placed many times.
use super::{settlement::Lot, *};
use crate::design::Design;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Landmark {
    pub design: Design,
    pub placements: Vec<Placement>,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    pub x: f32,
    pub z: f32,
    pub scale: f32,
    #[serde(default)]
    pub yaw: f32,
    #[serde(default)]
    pub lift: f32,
    #[serde(default)]
    pub spin: f32,
    #[serde(default)]
    pub bob: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<u32>,
}

/// Static world matrix plus optional rotation (radians/sec) and vertical
/// travel (m). Rotation is in local Y. Bob moves up from the anchor.
pub struct Anchor {
    pub transform: Mat4,
    pub spin: f32,
    pub bob: f32,
    pub color: Option<u32>,
    pub(super) plinth: Option<usize>,
}
pub struct Assembly {
    pub name: String,
    pub(super) half: Vec3,
    pub(super) center: Vec3,
    pub model: Asset,
    pub(super) facets: std::sync::OnceLock<district::Facets>,
    pub anchors: Vec<Anchor>,
}

pub(super) fn prepare(spec: &Landscape, site: Option<Site>) -> Result<Vec<Assembly>, &'static str> {
    let items = &spec.landmarks;
    if items.is_empty() {
        return Ok(Vec::new());
    }
    if items.len() > 6 || items.iter().map(|l| l.placements.len()).sum::<usize>() > 80 {
        return Err("Use at most 6 landmark designs and 80 placements in one landscape");
    }
    if serde_json::to_vec(items)
        .map_err(|_| "Malformed landmark")?
        .len()
        > 32768
    {
        return Err("Landmarks exceed 32 KiB. Reuse designs with echoLandmark.");
    }
    let mut budget = 0;
    let mut built = Vec::with_capacity(items.len());
    for (id, item) in items.iter().enumerate() {
        if item.placements.is_empty()
            || items[..id]
                .iter()
                .any(|m| m.design.name == item.design.name)
        {
            return Err("Each landmark needs a unique name and at least one placement");
        }
        let model = item.design.landmark()?;
        budget += model.triangles() * item.placements.len();
        if budget > 270000 {
            return Err("Landmarks are too complex. Reduce the number of copies or parts.");
        }
        let mut anchors = Vec::with_capacity(item.placements.len());
        let mut radius = 0f32;
        let mut top = 0f32;
        for v in model.parts.iter().flat_map(|p| &p.vertices) {
            let [x, y, z] = v.position;
            radius = radius.max(x.hypot(z));
            top = top.max(y);
        }
        for point in &item.placements {
            if point.color.is_some_and(|c| c > 0xffffff) {
                return Err("Use an RGB landmark color or null to restore the original finishes.");
            }
            if !(0.1..=24.).contains(&point.scale)
                || !(-720. ..=720.).contains(&point.yaw)
                || !(0. ..=60.).contains(&point.lift)
                || !(-180. ..=180.).contains(&point.spin)
                || !(0. ..=12.).contains(&point.bob)
            {
                return Err("Use scale 0.1–24, yaw ±720°, lift 0–60m, spin ±180°/s and bob 0–12m");
            }
            let p = vec2(point.x, point.z);
            let r = radius * point.scale;
            if !p.is_finite()
                || p.length() > 102.
                || p.length() + r > 120.
                || r > 39.
                || point.lift + point.bob + top * point.scale > 91.
            {
                return Err(
                    "Place landmark centres within 102m, radius at most 39m and height at most 91m. Try a smaller scale.",
                );
            }
            if site.is_some_and(|s| s.distance(p) < r + 0.5) {
                return Err(
                    "Landmark reaches the playable floor or tracks. Move it further outside, or use craft for a local prop.",
                );
            }
            anchors.push(Anchor {
                transform: Mat4::from_scale_rotation_translation(
                    Vec3::splat(point.scale),
                    Quat::from_rotation_y(point.yaw.to_radians()),
                    vec3(p.x, point.lift, p.y),
                ),
                spin: point.spin.to_radians(),
                bob: point.bob,
                color: point.color,
                plinth: None,
            });
        }
        built.push(Assembly {
            name: item.design.name.clone(),
            model,
            facets: Default::default(),
            anchors,
            center: Vec3::Y * top * 0.5,
            half: vec3(radius, top * 0.5, radius),
        });
    }
    Ok(built)
}

pub(super) fn seat(
    groups: &mut [Assembly],
    f: &Field,
    g: &mut Grid,
    out: &mut Vec<Instance>,
) -> Vec<Lot> {
    let mut lots = Vec::new();
    for group in groups {
        for a in &mut group.anchors {
            let p = vec2(a.transform.w_axis.x, a.transform.w_axis.z);
            // A grounded structure needs a real plinth on sloping land.
            // Suspended pieces can hover above the water or existing buildings.
            let mut half = Vec2::ZERO;
            let mut foot = Vec2::ZERO;
            for v in group.model.parts.iter().flat_map(|m| &m.vertices) {
                let u = a.transform.transform_vector3(Vec3::from_array(v.position));
                let xz = vec2(u.x, u.z).abs();
                let span = if a.spin != 0. {
                    Vec2::splat(xz.length())
                } else {
                    xz
                };
                half = half.max(span);
                if u.y < 0.11 {
                    foot = foot.max(span);
                }
            }
            let lift = a.transform.w_axis.y;
            let mut y = g.sample(p).max(f.sea);
            if lift < 18. {
                lots.push(Lot {
                    center: p,
                    half: half + Vec2::splat(0.51),
                });
            }
            if lift == 0. && a.bob == 0. && foot.max_element() > 0. {
                let size = foot + Vec2::splat(0.15);
                let (lo, hi) = g.span(p, size);
                y = y.max(hi) + 0.08;
                let bottom = lo - 0.18;
                a.plinth = Some(out.len());
                place(
                    out,
                    Piece::Stone,
                    vec3(p.x, (bottom + y) * 0.5, p.y),
                    vec3(2. * size.x, y - bottom, 2. * size.y),
                    0.,
                    0x716878,
                    0.,
                );
                g.light(p, foot.length() + 1.3, -1.);
            }
            a.transform.w_axis.y += y;
        }
    }
    lots
}
