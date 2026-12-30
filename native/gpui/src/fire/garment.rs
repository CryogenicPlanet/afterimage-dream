//! Fitted clothing burns from the same bind-space points that carry the ash.
use crate::{
    geometry::{Batch, Paint, Shape, hash},
    stage::LightPoint,
    wardrobe::{Motion, Pose, SkinVertex},
};
use glam::{Mat4, Vec3, vec3};

// Targets relative to the lower spine, then the length of the burn.
const SITES: [(f32, f32, f32, f32); 8] = [
    (-0.115, 0.150, 0.171, 0.386),
    (-0.090, 0.032, 0.165, 0.263),
    (0.106, -0.041, 0.155, 0.485),
    (0.179, 0.048, 0.055, 0.354),
    (-0.170, -0.073, -0.018, 0.41),
    (0.109, 0.086, -0.12, 0.42),
    (0.098, -0.061, -0.105, 0.313),
    (-0.078, 0.057, -0.12, 0.439),
];

pub(crate) struct Seams([SkinVertex; SITES.len()]);

impl Seams {
    pub(crate) fn fit(cloud: &[SkinVertex], spine: Vec3) -> Option<Self> {
        // The wardrobe surface samples retain the four strongest joint weights.
        // Exclude skin and hair using the material tag from diffraction::cloud.
        let mut sites = [*cloud.first()?; SITES.len()];
        for (site, (x, y, z, _)) in sites.iter_mut().zip(SITES) {
            let target = spine + vec3(x, y, z);
            let d = |v: &SkinVertex| Vec3::from(v.pos).distance_squared(target);
            *site = *cloud
                .iter()
                .filter(|v| v.uv[1] == 1.)
                .min_by(|a, b| d(a).total_cmp(&d(b)))?;
        }
        Some(Self(sites))
    }

    pub(crate) fn marks(&self) -> [[f32; 4]; SITES.len()] {
        std::array::from_fn(|i| {
            Vec3::from(self.0[i].pos)
                .extend(SITES[i].3 * 0.23)
                .to_array()
        })
    }
}

pub(crate) fn jacket(
    b: &mut Batch,
    points: &mut Vec<LightPoint>,
    time: f32,
    id: usize,
    pose: &Pose,
    motion: Motion,
    seams: &Seams,
) {
    let fade = (motion.burn_for * 1.6).clamp(0., 1.);
    let run = -pose.chest.z_axis.truncate().with_y(0.) * motion.gait * (1. - motion.collapse);
    let wind = run * 0.185 + vec3(0.014, 0., 0.009);
    for (i, v) in seams.0.iter().enumerate() {
        let mut skin = Mat4::ZERO;
        for (joint, weight) in v.joints.into_iter().zip(v.weights) {
            skin += pose.bones[joint as usize] * weight;
        }
        let normal = skin.transform_vector3(v.normal.into()).normalize_or_zero();
        let root = skin.transform_point3(v.pos.into());
        // Cut off airflow under a fallen back instead of lifting it above the body.
        let air = ((root.y - motion.floor - 0.015) * 14.).clamp(0., 1.);
        let heat = fade * air;
        if heat < 0.02 {
            continue;
        }
        let phase = hash(id * 31 + i);
        let scale = heat.sqrt();
        let height = SITES[i].3 * scale;
        let width = (0.098 + 0.34 * SITES[i].3) * scale;
        // Sheltered fronts turn the hot air out over the sloping lapel.
        // At the back the current can carry it away freely.
        let deflect = (-normal.y * 0.62 - normal.dot(wind)).max(0.);
        let lean = normal.with_y(0.) * (0.22 + deflect) + wind;
        let rise = (Vec3::Y + lean) * height;
        let base = root + normal * 0.010 - Vec3::Y * 0.013 * scale;
        // The vertex shader faces each sheet toward the current view. Its
        // origin and rise, like the palette, are already in room space.
        let mut frame = Mat4::from_translation(base);
        frame.y_axis = rise.extend(0.);
        b.moving(
            Shape::Plane,
            frame,
            Paint::new(0xffffff, width, heat, phase, 49.).alpha(0.99),
            [time, 0., 0., -1.],
        );

        // Each spark widens its spiral as it leaves the cloth. Project the
        // tangent with the same trail shader used by rain and shooting stars.
        for j in 0..7 {
            let seed = (id * SITES.len() + i) * 37 + j * 5;
            let rate = 1.42 + hash(seed) * 1.54;
            let age = time * rate + hash(seed + 1);
            let life = age.rem_euclid(1.);
            let burst = seed + age.floor().rem_euclid(256.) as usize * 10_007;
            let angle = hash(burst + 2) * std::f32::consts::TAU + life * 2.3;
            let radius = width * (0.08 + 0.31 * life);
            let spiral = vec3(angle.sin(), 0., angle.cos());
            let tangent = vec3(spiral.z, 0., -spiral.x);
            let climb = rise * (0.73 + hash(burst + 3) * 1.06);
            let tip =
                base + rise * 0.10 + climb * life + spiral * radius + run * life * life * 0.12;
            let velocity =
                (climb + spiral * width * 0.31 + tangent * radius * 2.3 + run * life * 0.24) * rate;
            let size = hash(burst + 4);
            let spark =
                vec3(4., 0.46 + size * 0.89, 0.009) * heat * (4. * life * (1. - life)).powi(2);
            let mut point = LightPoint::new(tip, spark, 0.0035 + 0.0026 * size);
            point.pos[3] = crate::precipitation::trail(2., velocity * 2.5);
            points.push(point);
        }
    }
}
