//! The shutter records the simulated people at the actual exposure. The
//! next draw develops one extra offscreen frame through the in-world lens.
//! No desktop, overlays or player camera are ever captured.
use crate::{
    data::bearing,
    game::Game,
    render::Renderer,
    stage::Camera,
    wardrobe::{CAST, Motion},
};
use anyhow::Result;
use dream_layers::{Depth, Framing};
use glam::Vec2;
use image::RgbaImage;

pub struct Exposure {
    pub depth: Depth,
    marks: Framing,
    cast: [Motion; CAST],
    time: f32,
}
impl Exposure {
    pub fn take(g: &Game, marks: Framing) -> Self {
        Self {
            depth: g.set.depth,
            marks,
            cast: std::array::from_fn(|i| g.people[i].motion),
            time: g.time(),
        }
    }
    pub fn develop(&self, g: &Game, r: &mut Renderer) -> Result<RgbaImage> {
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
        let mut v = g.view();
        v.time = self.time;
        v.camera = picture;
        v.preferred_mirror = f.mirror.map(Vec2::from_array);
        v.cast = self.cast;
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
