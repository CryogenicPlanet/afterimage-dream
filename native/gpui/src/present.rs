//! GPUI owns the window, events and HUD. On macOS its native-view primitive
//! composites a wgpu surface under the UI with no GPU → CPU round trip.
use crate::{data::Resources, render::Renderer, stage::View};
use anyhow::Result;
use gpui::{
    AnyElement, App, IntoElement, MouseMoveEvent, NativeView, ObjectFit, RenderImage, Styled,
    StyledImage, Window, img,
};
use std::sync::Arc;

struct Embedded {
    // The surface must be dropped before the retain held by NativeView.
    surface: wgpu::Surface<'static>,
    view: NativeView,
}
pub type Album = [Option<Arc<RenderImage>>; 2];

pub struct Display {
    pub album: Album,
    pub clear_album: bool,
    renderer: Renderer,
    embedded: Option<Embedded>,
    image: Option<Arc<RenderImage>>,
    pub frames: u64,
    pub presented: u64,
}
impl Display {
    pub fn new(
        resources: &Resources,
        portable: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Self> {
        let instance = wgpu::Instance::default();
        #[cfg(target_os = "macos")]
        let embedded = if portable {
            None
        } else {
            match mac::embed(&instance, window, cx) {
                Ok(view) => Some(view),
                Err(e) => {
                    eprintln!("Native surface unavailable ({e:#}), using image presentation");
                    None
                }
            }
        };
        #[cfg(not(target_os = "macos"))]
        let embedded = {
            let _ = (cx, portable);
            None::<Embedded>
        };
        let surface = embedded.as_ref().map(|n| &n.surface);
        let [w, h] = dimensions(window, embedded.is_some());
        let mut renderer = Renderer::new(resources, &instance, surface, w, h)?;
        renderer.resize(w, h, surface)?;
        eprintln!(
            "GPUI presentation via {}",
            if surface.is_some() {
                "native surface"
            } else {
                "portable image"
            }
        );
        Ok(Self {
            renderer,
            embedded,
            image: None,
            album: Default::default(),
            clear_album: false,
            frames: 0,
            presented: 0,
        })
    }
    pub fn develop(&mut self, g: &mut crate::game::Game, window: &mut Window) -> Result<()> {
        if std::mem::take(&mut self.clear_album) {
            for image in std::mem::take(&mut self.album).into_iter().flatten() {
                let _ = window.drop_image(image);
            }
        }
        let Some(shot) = g.set.exposure.take() else {
            return Ok(());
        };
        let depth = shot.depth;
        let mut rgba = shot.develop(&mut self.renderer)?;
        if let Some(j) = &mut g.journal {
            match j.photograph(depth, &rgba) {
                Ok(name) => g.record("Album", &name),
                Err(e) => {
                    g.record("Saving the portrait", "Portrait could not be written.");
                    g.saving_failed(e);
                }
            }
        }
        for pixel in rgba.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        let film = Arc::new(RenderImage::new(vec![image::Frame::new(rgba)]));
        if let Some(old) = self.album[depth as usize].replace(film) {
            let _ = window.drop_image(old);
        }
        Ok(())
    }
    pub fn draw(&mut self, view: View<'_>, window: &mut Window) -> Result<AnyElement> {
        let [w, h] = dimensions(window, self.embedded.is_some());
        if [w, h] != self.renderer.size() {
            self.renderer
                .resize(w, h, self.embedded.as_ref().map(|n| &n.surface))?;
        }
        self.frames += 1;
        if let Some(native) = &self.embedded {
            if self.renderer.present(view, &native.surface)? {
                self.presented += 1;
            }
            return Ok(native.view.clone().into_any_element());
        }
        let frame = image::Frame::new(self.renderer.readback(view, true)?);
        let data = Arc::new(RenderImage::new(vec![frame]));
        if let Some(old) = self.image.replace(data.clone()) {
            let _ = window.drop_image(old);
        }
        self.presented += 1;
        Ok(img(data)
            .size_full()
            .object_fit(ObjectFit::Fill)
            .into_any_element())
    }
    #[cfg(feature = "ui-checks")]
    pub fn native(&self) -> bool {
        self.embedded.is_some()
    }
}
fn dimensions(window: &mut Window, native: bool) -> [u32; 2] {
    let size = window.viewport_size();
    let w = f32::from(size.width).max(16.);
    let h = f32::from(size.height).max(16.);
    // Leave enough bandwidth to composite the full-resolution GPUI overlay.
    let pixel_budget = if native { 3_200_000. } else { 1_300_000. };
    let factor = window.scale_factor().min((pixel_budget / (w * h)).sqrt());
    [
        (w * factor).round().max(2.) as u32,
        (h * factor).round().max(2.) as u32,
    ]
}

#[derive(Default)]
pub struct Pointer {
    pub captured: bool,
    skip: bool,
    relative: bool,
    last: Option<(f32, f32)>,
}
impl Pointer {
    pub fn grab(&mut self) {
        if self.captured {
            return;
        }
        #[cfg(target_os = "macos")]
        {
            self.relative = mac::lock();
        }
        self.captured = true;
        self.skip = true;
        self.last = None;
    }
    pub fn release(&mut self) {
        if self.relative {
            #[cfg(target_os = "macos")]
            mac::unlock();
        }
        self.relative = false;
        self.captured = false;
        self.skip = false;
        self.last = None;
    }
    pub fn delta(&mut self, e: &MouseMoveEvent) -> Option<(f32, f32)> {
        if !self.captured {
            return None;
        }
        let p = (f32::from(e.position.x), f32::from(e.position.y));
        let old = self.last.replace(p);
        if std::mem::take(&mut self.skip) {
            return None;
        }
        #[cfg(target_os = "macos")]
        if self.relative {
            return mac::delta();
        }
        old.map(|a| (p.0 - a.0, p.1 - a.1))
    }
}
impl Drop for Pointer {
    fn drop(&mut self) {
        if self.relative {
            #[cfg(target_os = "macos")]
            mac::unlock();
        }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::Embedded;
    use anyhow::Result;
    use gpui::{App, NativeView, Window, rgb};
    use objc2::{class, msg_send, rc::Retained, runtime::AnyObject};
    use raw_window_handle::{
        AppKitDisplayHandle, AppKitWindowHandle, RawDisplayHandle, RawWindowHandle,
    };
    use std::ptr::NonNull;

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGAssociateMouseAndMouseCursorPosition(connected: i32) -> i32;
    }
    pub(super) fn embed(
        instance: &wgpu::Instance,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Embedded> {
        // All three calls run on the same GPUI main thread. The GPUI view
        // retains the fresh NSView until the last clone has been dropped.
        unsafe {
            let layer: Retained<AnyObject> = msg_send![class!(NSView), new];
            let ptr = NonNull::from(&*layer).cast();
            let view = NativeView::new(ptr, window, cx)?;
            view.set_background(rgb(0x0a0916), cx);
            let surface = instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: Some(RawDisplayHandle::AppKit(AppKitDisplayHandle::new())),
                raw_window_handle: RawWindowHandle::AppKit(AppKitWindowHandle::new(ptr)),
            })?;
            Ok(Embedded { surface, view })
        }
    }
    pub(super) fn lock() -> bool {
        unsafe {
            if CGAssociateMouseAndMouseCursorPosition(0) != 0 {
                return false;
            }
            let _: () = msg_send![class!(NSCursor), hide];
            true
        }
    }
    pub(super) fn unlock() {
        unsafe {
            CGAssociateMouseAndMouseCursorPosition(1);
            let _: () = msg_send![class!(NSCursor), unhide];
        }
    }
    pub(super) fn delta() -> Option<(f32, f32)> {
        // Consult exactly the event currently being dispatched. Reading
        // absolute coordinates after disassociating the pointer returns zero.
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let event: *mut AnyObject = msg_send![app, currentEvent];
            if event.is_null() {
                return None;
            }
            let x: f64 = msg_send![event, deltaX];
            let y: f64 = msg_send![event, deltaY];
            Some((x as f32, y as f32))
        }
    }
}
