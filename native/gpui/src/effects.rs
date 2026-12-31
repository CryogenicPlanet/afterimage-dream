//! Afterimages sample the same weighted skin vertices as the GPU and keep
//! their old positions in world space.
use crate::{
    data::Gesture,
    geometry::hash,
    stage::{LightPoint, View},
    wardrobe::{Pose, SkinVertex},
};
use glam::{Vec3, vec3};
use std::{collections::VecDeque, f32::consts::TAU};
/// Dust jumps off each changed surface, slows in the air and thins out
/// within a second. It stays in the world, so turning away leaves it behind.
pub fn construction(
    points: &mut Vec<LightPoint>,
    edits: &crate::construction::Construction,
    now: u32,
) {
    for (start, site, extent) in edits.sites() {
        let age = now.saturating_sub(start) as f32 / 66.;
        if age >= 1. {
            continue;
        }
        let reach = extent.clamp(0.24, 1.5);
        for i in 0..260 {
            let [f, u, r, h] = [681, 211, 97, 53].map(|seed| hash(i * 7 + seed));
            let t = (age - f * 0.15).max(0.) / 0.85;
            if t >= 1. {
                continue;
            }
            let slowed = 1. - (1. - t).powi(3);
            let r = reach * (0.55 + 0.45 * r) + slowed * (0.10 + 0.33 * f);
            let y = 0.03 + reach * h * 0.8 + 0.3 * slowed * (f - 0.25);
            let (x, z) = (u * TAU + 0.35 * slowed).sin_cos();
            points.push(LightPoint::new(
                crate::data::xz(site, y.max(0.01)) + vec3(r * x, 0., r * z),
                vec3(1., 0.86, 0.69) * ((1. - t).powi(2) * (0.05 + 0.5 * f.powi(4))),
                0.003 + 0.006 * f,
            ));
        }
    }
}

#[derive(Default)]
pub struct Echoes {
    prior: VecDeque<Vec<Vec3>>,
    collect: bool,
    last: Option<f32>,
    next: Vec<Vec3>,
}
impl Echoes {
    pub fn clear(&mut self) {
        self.prior.clear();
        self.next.clear();
        self.last = None;
        self.collect = false;
    }
    pub fn begin(&mut self, time: f32) {
        if self
            .last
            .is_some_and(|last| time < last || time > last + 0.50)
        {
            self.prior.clear();
            self.last = None;
        }
        self.collect = self.last.is_none_or(|last| time >= last + 0.046);
        if self.collect {
            self.last = Some(time);
            self.next.clear();
        }
    }
    pub fn actor(&mut self, id: usize, v: &mut View<'_>, pose: &Pose, points: &[SkinVertex]) {
        let a = v.cast[id];
        let distance = a.pos.distance(v.camera.p);
        if distance > 13. {
            return;
        }
        let moving = !a.frozen()
            && a.collapse == 0.
            && a.reaction.is_none()
            && (a.gait > 0.08
                || a.dance > 0.1
                || a.gesture == Gesture::Duet
                || (id == 0 && !a.alarm));
        if self.collect && moving {
            // Only the past poses must be retained in world space. The denser,
            // live surface is skinned in the renderer on the same palette.
            self.next.extend(points.iter().map(|p| {
                let mut q = Vec3::ZERO;
                for (&joint, &weight) in p.joints.iter().zip(&p.weights) {
                    if weight > 0. {
                        q += pose.bones[joint as usize].transform_point3(p.pos.into()) * weight;
                    }
                }
                q
            }));
        }
    }
    pub fn finish(&mut self, v: &mut View<'_>, unreal: f32) {
        if self.collect {
            let mut recycled = if self.prior.len() >= 8 {
                self.prior.pop_back().unwrap_or_default()
            } else {
                Vec::new()
            };
            recycled.clear();
            let frame = std::mem::replace(&mut self.next, recycled);
            self.prior.push_front(frame);
        }
        if unreal <= 0. {
            return;
        }
        let gain = unreal
            * if v.dark {
                0.047
            } else {
                0.34 + 0.44 * v.tension
            };
        let limit = 90000_usize;
        for (i, frame) in self.prior.iter().enumerate() {
            let color = vec3(1., 0.84, 0.66).lerp(vec3(0.42, 0.56, 1.), i as f32 / 7.)
                * (gain * 0.78_f32.powi(i as i32));
            let remaining = limit.saturating_sub(v.points.len());
            v.points.extend(
                frame
                    .iter()
                    .take(remaining)
                    .map(|&q| LightPoint::new(q, color, 0.008)),
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn echoes_clear_drops_history_and_recycles_buffers() {
        let mut g = crate::game::Game::new(613998).unwrap();
        g.start();
        let mut e = Echoes::default();
        for step in 0..12 {
            e.begin(step as f32 * 0.05);
            assert!(e.collect);
            e.next.push(Vec3::X * step as f32);
            let mut v = g.view();
            e.finish(&mut v, 0.5);
            assert!(!v.points.is_empty());
        }
        assert_eq!(e.prior.len(), 8);
        e.clear();
        assert!(e.prior.is_empty());
        assert!(e.next.is_empty());
        assert!(e.last.is_none());
    }
}
