//! Rotation-only subset of animate's joint options, in design coordinates.
//! Keep the grip, supporting hand and outlet on one fixed mesh.
use super::*;
use anyhow::Context;
use glam::Quat;

mod bearing;

const LIMIT: usize = 16;

// 'first' partitions one flat Design. A joint can only refer to a previously
// assembled parent, with zero denoting the grip.
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Joint {
    first: usize,
    parent: usize,
    #[serde(default)]
    pivot: Vec3,
    #[serde(default = "up")]
    axis: Vec3,
    #[serde(default)]
    spin: f32,
    #[serde(default)]
    swing: f32,
    #[serde(default = "unit")]
    frequency: f32,
    #[serde(default)]
    phase: f32,
}

fn up() -> Vec3 {
    Vec3::Y
}
fn unit() -> f32 {
    1.
}

impl Joint {
    fn matrix(&self, time: f32) -> Mat4 {
        let wave = (std::f32::consts::TAU * self.frequency * time + self.phase.to_radians()).sin();
        let angle = (self.spin * time + self.swing * wave).to_radians();
        let rotation = Quat::from_axis_angle(self.axis, angle);
        Mat4::from_rotation_translation(rotation, self.pivot - rotation * self.pivot)
    }
}

#[derive(Debug)]
pub(super) struct Moving {
    joint: Joint,
    id: u64,
    mesh: Rc<Asset>,
}

impl Blueprint {
    // Detail only the final mechanical surfaces. Keep section fitting and
    // validation independent of the decorative triangle allowance.
    pub(super) fn finish_details(&self, body: &mut Asset, groups: &mut [Moving], reserve: usize) {
        let total = body.triangles() + groups.iter().map(|j| j.mesh.triangles()).sum::<usize>();
        let mut budget = 105_000usize
            .saturating_sub(total)
            .min(33_000)
            .saturating_sub(reserve);
        let parts = &self.design.parts;
        let boundary = |i| self.joints.get(i).map_or(parts.len(), |j: &Joint| j.first);
        for (i, group) in groups.iter_mut().enumerate() {
            crate::hand::finish_design(
                Rc::make_mut(&mut group.mesh),
                &parts[boundary(i)..boundary(i + 1)],
                &mut budget,
            );
        }
        if let Some(frame) = bearing::fit(self, body, groups, budget) {
            *body = frame;
        } else {
            crate::hand::finish_design(body, &parts[..boundary(0)], &mut budget);
        }
    }

    pub(super) fn fixed_mesh(&self) -> Result<Asset> {
        let Some(first) = self.joints.first() else {
            // Both grips work in local coordinates. A centred handle may
            // extend below the origin and has no scenery floor to sit on.
            return self.design.articulated().map_err(anyhow::Error::msg);
        };
        let parts = &self.design.parts;
        ensure!(
            parts.len() <= 48 && parts.iter().map(|p| p.repeat as usize).sum::<usize>() <= 192,
            "Use up to 48 parts or 192 copies across the whole tool."
        );
        self.group(0, first.first)
    }

    fn group(&self, start: usize, end: usize) -> Result<Asset> {
        let parts = self
            .design
            .parts
            .get(start..end)
            .filter(|p| !p.is_empty())
            .context("Leave a fixed handle and at least one part on each handheld joint.")?;
        Design {
            name: self.design.name.clone(),
            parts: parts.to_vec(),
            suspended: true,
            keep_origin: true,
        }
        .articulated()
        .map_err(anyhow::Error::msg)
    }

    pub(super) fn moving_meshes(
        &self,
        body: &Asset,
        center: Vec3,
        span: f32,
    ) -> Result<(Vec<Moving>, f32)> {
        if self.joints.is_empty() {
            return Ok((Vec::new(), span));
        }
        ensure!(self.joints.len() <= LIMIT, "Use up to 16 handheld joints.");
        let mut triangles = body.triangles();
        let mut groups = Vec::with_capacity(self.joints.len());
        let mut reach = [(center, 0.); LIMIT + 1];
        let mut swept_span = span;
        for (i, mut joint) in self.joints.iter().copied().enumerate() {
            ensure!(
                joint.parent <= i,
                "A handheld joint can only turn with an earlier parent."
            );
            ensure!(
                joint.axis.is_finite()
                    && joint.axis.abs().max_element() <= 1024.
                    && joint.axis.length() >= 1e-4
                    && joint.pivot.is_finite()
                    && joint.pivot.abs().max_element() <= 8.
                    && joint.spin.abs() <= 1440.
                    && joint.swing.abs() <= 360.
                    && (0.0..=8.).contains(&joint.frequency)
                    && joint.phase.abs() <= 3600.
                    && (joint.spin != 0. || (joint.swing != 0. && joint.frequency > 0.)),
                "Use a nonzero axis, pivot ±8, spin ±1440°/s or swing ±360° at 0–8 Hz, phase ±3600°."
            );
            let end = self
                .joints
                .get(i + 1)
                .map_or(self.design.parts.len(), |next| next.first);
            let mesh = self.group(joint.first, end)?;
            triangles += mesh.triangles();
            ensure!(
                triangles <= 105_000,
                "Handheld design exceeds triangle budget."
            );
            // A tiny handle magnifies even a legal 8-unit pivot. Bound the
            // whole chain, including orientations that aren't in the rest pose.
            let (origin, distance) = reach[joint.parent];
            // Sliding along an axis leaves a rotation unchanged. Use its
            // nearest point so a long axle doesn't count as a wide orbit.
            joint.axis = joint.axis.normalize();
            joint.pivot += joint.axis * (origin - joint.pivot).dot(joint.axis);
            let distance = distance + origin.distance(joint.pivot);
            let radius = mesh
                .parts
                .iter()
                .flat_map(|p| &p.vertices)
                .map(|v| joint.pivot.distance(Vec3::from(v.position)))
                .fold(0., f32::max);
            ensure!(
                distance + radius <= 2. * span,
                "Keep moving parts within reach of the fixed handle."
            );
            swept_span = swept_span.max(2. * (distance + radius));
            reach[i + 1] = (joint.pivot, distance);
            groups.push(Moving {
                joint,
                id: mesh_id(),
                mesh: Rc::new(mesh),
            });
        }
        Ok((groups, swept_span))
    }
}

pub(super) fn draw(groups: &[Moving], batch: &mut Batch, root: Mat4, time: f32) {
    if groups.is_empty() {
        return;
    }
    let mut poses = [root; LIMIT + 1];
    for (i, group) in groups.iter().enumerate() {
        let pose = poses[group.joint.parent] * group.joint.matrix(time);
        poses[i + 1] = pose;
        batch.mover_with(
            group.id,
            group.mesh.clone(),
            std::iter::once(pose),
            crate::hand::HELD,
        );
    }
}

#[cfg(test)]
mod tests;
