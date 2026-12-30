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
        let image = r.readback(v, false)?;
        let cw = w.min((h as f32 * aspect).round() as u32);
        let ch = h.min((w as f32 / aspect).round() as u32);
        Ok(image::imageops::crop_imm(&image, (w - cw) / 2, (h - ch) / 2, cw, ch).to_image())
    }
}
