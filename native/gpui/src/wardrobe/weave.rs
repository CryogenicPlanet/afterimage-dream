//! Match the impact on the collision envelope to the fitted cloth once,
//! in the interrupted pose. Only material coordinates survive the fall.
use super::{StrikeMesh, Vec3, Vec4};

pub(super) struct Hit {
    pub(super) panel: usize,
    pub(super) depth: f32,
    pub(super) facing: Vec3,
    pub(super) frame: [Vec4; 3],
}

impl StrikeMesh {
    pub(super) fn attach(&self, world: &[Vec3], at: Vec3, ray: Vec3) -> [Vec4; 3] {
        let Some(hit) = self.surface(world, at, ray) else {
            return [Vec4::ZERO; 3];
        };
        // A deep graze can run down a curved jacket to the side seam.
        // Allow 5 cm of ordinary fitting slack, then project the excess
        // back onto the tangent plane. The lateral shift is at most 5.5 cm.
        let cos = hit.facing.dot(ray);
        let depth = (hit.depth - 0.05).clamp(0., 0.11);
        if depth > 0. && cos.abs() < 0.8 {
            let shift = hit.facing.reject_from_normalized(ray) * (cos * depth);
            // Cast again so hands still block the mark. Accept only a nearer,
            // more directly facing patch of the same local piece of fabric.
            if let Some(near) = self.surface(world, at + shift, ray)
                && near.panel == hit.panel
                && near.facing.dot(ray) * cos > cos * cos
                && near.depth * near.depth + shift.length_squared() < hit.depth * hit.depth
                && near.frame[0].distance(hit.frame[0]) < 0.10
            {
                // Keep both ends of the snag. The yarn pulls up the curved
                // panel, but the entry must stay on the original ray. Store
                // this chord in the bind frame, with its length in metres.
                let chord = (near.frame[0] - hit.frame[0]).truncate();
                let normal = near.frame[1].truncate().cross(near.frame[2].truncate());
                if let Some(along) = chord.try_normalize()
                    && let Some(across) = normal.cross(along).try_normalize()
                {
                    return [
                        near.frame[0],
                        along.extend(hit.frame[1].w),
                        across.extend(chord.length()),
                    ];
                }
            }
        }
        hit.frame
    }
}

#[cfg(test)]
#[path = "weave_test.rs"]
mod tests;

#[test]
fn a_pulled_fold_keeps_the_ray_entry_in_material_space() {
    use glam::vec3;
    // A fold flattened into the bind plane, then bent towards the ray.
    let world = [
        vec3(-0.03, -0.05, 0.22),
        vec3(0.02, -0.05, 0.12),
        vec3(0.02, 0.05, 0.12),
        vec3(0.08, -0.05, 0.12),
    ];
    let mesh = StrikeMesh {
        points: world
            .map(|p| (p.with_z(0.), [0; 4], [1., 0., 0., 0.]))
            .into(),
        indices: Box::new([0, 1, 2, 1, 3, 2]),
        cloth: std::iter::once(0..6).collect(),
    };
    let [panel, along, across] = mesh.attach(&world, Vec3::ZERO, Vec3::Z);
    assert!(panel.x > 0.02 && across.w > 0.02);
    let entry = panel.truncate() - along.truncate() * across.w;
    assert!(entry.length() < 1e-5, "{entry:?}");
}
