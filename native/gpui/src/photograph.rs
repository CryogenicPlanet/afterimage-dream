//! The shutter records the simulated people at the actual exposure. The
//! next draw develops one extra offscreen frame through the in-world lens.
//! No desktop, overlays or player camera are ever captured.
use crate::{data::bearing, game::Game, render::Renderer, stage::Camera, stage::View};
use anyhow::Result;
use dream_layers::{Depth, Framing};
use glam::Vec2;
use image::RgbaImage;

/// Damage is private until somebody actually tries to expose a frame.
/// Each layer owns its roll, independent of any decorative camera meshes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Film {
    #[default]
    Ready,
    Jammed,
    Stalled,
}

impl Game {
    pub fn film_site(&self) -> Option<Vec2> {
        if let Some(shoot) = &self.set.shoot {
            return Some(shoot.marks.camera.into());
        }
        match self.set.depth {
            Depth::Hotel => Some(self.people[crate::data::role("photographer")].pos),
            Depth::Platform => self.location("camera"),
            Depth::Archive | Depth::Memory => None,
        }
    }

    pub fn check_film_edit(&self, edits: &[crate::data::Edit]) -> Result<()> {
        if edits
            .iter()
            .any(|e| matches!(e, crate::data::Edit::Film { .. }))
        {
            anyhow::ensure!(
                self.film_site().is_some(),
                "There’s no working camera in this room."
            );
        }
        Ok(())
    }

    /// Called only after everyone has reached their marks and the shutter is due.
    pub fn expose_film(
        &mut self,
        lens: Vec2,
        operator: Option<usize>,
        earlier_frame: bool,
    ) -> bool {
        if self.set.film == Film::Ready {
            return true;
        }
        self.set.film = Film::Stalled;
        self.director.flash_until = -1.;
        let line = if earlier_frame {
            "The film jammed. Only the earlier shots made it."
        } else {
            "The film jammed. No photograph was taken."
        };
        self.record("Shutter", line);
        self.signal_from(lens, line);
        if let Some(id) = operator {
            self.people[id].speaking = self.time() + 2.5;
            self.say(
                format!("{}    Wait. The film won’t wind.", crate::data::NAMES[id]),
                4.,
            );
        } else {
            self.say("The film jammed. Reload the camera to try again.", 5.);
        }
        false
    }
}

pub struct Exposure {
    pub depth: Depth,
    pub marks: Framing,
    pub image: View<'static>,
}
impl Exposure {
    pub fn take(g: &Game, marks: Framing) -> Self {
        Self {
            depth: g.set.depth,
            marks,
            image: g.exposure_view().freeze(),
        }
    }
    pub fn develop(self, r: &mut Renderer) -> Result<RgbaImage> {
        let f = self.marks;
        let a = Vec2::from(f.subject);
        let b = Vec2::from(f.mirror.unwrap_or(f.keeper));
        let lens = Vec2::from(f.camera);
        let toward = ((a - lens).normalize() + (b - lens).normalize()).normalize();
        let picture = Camera {
            // The actor's eye is above the shutter release. The photographic
            // centre sits just outside its brass housing, on the optical axis.
            p: lens + toward * 0.31,
            eye: 1.54,
            pitch: if f.mirror.is_some() { -0.088 } else { -0.097 },
            yaw: bearing(-toward),
            roll: 0.,
        };
        let mut v = self.image;
        v.camera = picture;
        v.preferred_mirror = f.mirror.map(Vec2::from_array);
        v.transition = 0.;
        v.flash = 0.21;
        v.tension = 0.;
        let [w, h] = r.size();
        let ratio = w as f32 / h as f32;
        let aspect = 1.23;
        // The world is rendered at the optical magnification of the plate.
        // Crop only the overhang of the screen, so an ultrawide monitor
        // records the same composition as the portable window.
        let factor = if f.mirror.is_some() { 1.86 } else { 2.18 };
        v.zoom = factor * (ratio / aspect).min(1.);
        // Focus on the sitters, never the masonry behind them. For the
        // mirror method, include the silvered surface in the plane of focus.
        v.lens_focus = (a - picture.p).dot(toward).max((b - picture.p).dot(toward));
        let image = if r.is_ultra() && v.lens_focus > 0.3 {
            // Multi-frame golden-angle physical thin-lens aperture accumulation
            // (inspired by Terminus darkroom.ts): jitter eye across a 32 mm
            // entrance pupil while locking the focus plane pixel-for-pixel,
            // accumulating in linear light for genuine optical bokeh.
            const SUBFRAMES: usize = 9;
            const APERTURE_M: f32 = 0.032;
            const GOLDEN: f32 = 2.399_963_2;
            let facing = glam::Quat::from_rotation_y(picture.yaw)
                * glam::Quat::from_rotation_x(picture.pitch);
            let right = facing * glam::Vec3::X;
            let up = facing * glam::Vec3::Y;
            let forward = facing * -glam::Vec3::Z;
            let origin = glam::vec3(picture.p.x, picture.eye, picture.p.y);
            let target = origin + forward * v.lens_focus;
            let mut accum = vec![[0.0f32; 3]; (w * h) as usize];
            for k in 0..SUBFRAMES {
                let mut sub = v.borrow();
                if k > 0 {
                    let radius = (((k as f32) + 0.5) / (SUBFRAMES as f32)).sqrt() * APERTURE_M;
                    let theta = (k as f32) * GOLDEN;
                    let pos = origin + right * (radius * theta.cos()) + up * (radius * theta.sin());
                    let dir = (target - pos).normalize();
                    sub.camera = Camera {
                        p: Vec2::new(pos.x, pos.z),
                        eye: pos.y,
                        yaw: (-dir.x).atan2(-dir.z),
                        pitch: dir.y.clamp(-0.999, 0.999).asin(),
                        roll: 0.,
                    };
                }
                let frame = r.readback_aperture(sub)?;
                for (acc, px) in accum.iter_mut().zip(frame.pixels()) {
                    acc[0] += (f32::from(px[0]) / 255.).powf(2.2);
                    acc[1] += (f32::from(px[1]) / 255.).powf(2.2);
                    acc[2] += (f32::from(px[2]) / 255.).powf(2.2);
                }
            }
            let inv = 1.0 / (SUBFRAMES as f32);
            let mut bytes = Vec::with_capacity((w * h * 4) as usize);
            for acc in accum {
                let to_u8 = |c: f32| ((c * inv).clamp(0., 1.).powf(1. / 2.2) * 255.).round() as u8;
                bytes.extend_from_slice(&[to_u8(acc[0]), to_u8(acc[1]), to_u8(acc[2]), 255]);
            }
            RgbaImage::from_raw(w, h, bytes)
                .ok_or_else(|| anyhow::anyhow!("Invalid accumulated darkroom image"))?
        } else {
            r.readback(v, false)?
        };
        let cw = w.min((h as f32 * aspect).round() as u32);
        let ch = h.min((w as f32 / aspect).round() as u32);
        Ok(image::imageops::crop_imm(&image, (w - cw) / 2, (h - ch) / 2, cw, ch).to_image())
    }
}
