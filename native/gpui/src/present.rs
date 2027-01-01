//! GPUI owns the window, events and HUD. On macOS its native-view primitive
//! composites a wgpu surface under the UI with no GPU → CPU round trip; on
//! Linux and Windows (or `--portable` on macOS) it presents via a portable
//! `wgpu` readback into `gpui::RenderImage`.
#[cfg(target_os = "macos")]
use crate::render::SurfaceFrame;
use crate::{data::Resources, graphics::Graphics, render::Renderer, stage::View};
use anyhow::Result;
#[cfg(target_os = "macos")]
use gpui::NativeView;
use gpui::{
    AnyElement, App, IntoElement, MouseMoveEvent, ObjectFit, RenderImage, Styled, StyledImage,
    Window, img,
};
use std::sync::Arc;

#[cfg(target_os = "macos")]
struct Embedded {
    surface: wgpu::Surface<'static>,
    view: NativeView,
}
pub type Album = [Option<Arc<RenderImage>>; 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SceneStamp {
    pub generation: u64,
    pub step_no: u32,
    pub ui_time: u32,
    pub started: bool,
    pub invitation: bool,
    pub outcome: i32,
    pub depth: u8,
    pub revision: u64,
    pub layout: Option<u64>,
    pub camera: [u32; 6],
    pub size: [u32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DrawPlan {
    Render,
    Reuse,
    Defer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DrawOutcome {
    Presented,
    Reused,
    Deferred,
    Occluded,
}

impl DrawOutcome {
    fn retry(self, running: bool, settling: bool) -> bool {
        self != Self::Occluded && (self == Self::Deferred || running || settling)
    }
}

#[derive(Default)]
pub(crate) struct Pacer {
    last_stamp: Option<SceneStamp>,
    // Native macOS views start 0x0 and hidden until GPUI's first MacWindow::draw
    // applies layout. Requiring two completed presents ensures one lands after
    // the NSView is sized and visible.
    settled_presents: u8,
    // An input-driven GPUI redraw can land after GPU completion but before
    // scanout. Don't ask Metal for another drawable until the display tick.
    waiting_for_tick: bool,
}
impl Pacer {
    pub(crate) const MAX_IN_FLIGHT: u64 = 2;

    pub(crate) fn needs_settle(&self, native: bool) -> bool {
        native && self.settled_presents < 2
    }

    pub(crate) fn plan(
        &self,
        native: bool,
        paced: bool,
        live: bool,
        stamp: SceneStamp,
        in_flight: u64,
        has_backing: bool,
    ) -> DrawPlan {
        let scene_changed =
            self.last_stamp != Some(stamp) || self.needs_settle(native) || !has_backing;
        if !live && !scene_changed {
            return DrawPlan::Reuse;
        }
        if paced && native && has_backing && self.waiting_for_tick {
            return DrawPlan::Defer;
        }
        if paced && native && has_backing && in_flight != 0 {
            // A one-frame fence reduces even 17 ms of work to 30 Hz at
            // 60 Hz. Allow a single successor while this view is animating,
            // never a duplicate draw from input or a resize behind old work.
            let successor = live
                && self.last_stamp.is_some_and(|last| {
                    last != stamp && last.size == stamp.size && last.generation == stamp.generation
                });
            if !successor || in_flight >= Self::MAX_IN_FLIGHT {
                return DrawPlan::Defer;
            }
        }
        DrawPlan::Render
    }

    pub(crate) fn record_present(&mut self, stamp: SceneStamp) {
        self.last_stamp = Some(stamp);
        self.settled_presents = self.settled_presents.saturating_add(1);
    }
}

pub struct Display {
    pub album: Album,
    pub clear_album: bool,
    // Drop order: unconfigure and drop the wgpu surface before both the
    // renderer's device and the NativeView retaining the NSView.
    #[cfg(target_os = "macos")]
    surface: Option<wgpu::Surface<'static>>,
    renderer: Renderer,
    graphics: Graphics,
    applied_quality: (u8, u8),
    #[cfg(target_os = "macos")]
    view: Option<NativeView>,
    image: Option<Arc<RenderImage>>,
    pacer: Pacer,
    pub frames: u64,
    pub presented: u64,
    pub deferred: u64,
    pub reused: u64,
}
impl Display {
    pub fn new(
        resources: &Resources,
        portable: bool,
        graphics: Graphics,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Self> {
        let graphics = graphics.sanitized();
        // Respect WGPU_BACKEND / WGPU_VALIDATION / etc. across Metal (macOS),
        // Vulkan/GL (Linux), and DX12/Vulkan (Windows) while preserving defaults.
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        #[cfg(target_os = "macos")]
        let (surface, view) = if portable {
            (None, None)
        } else {
            match mac::embed(&instance, window, cx) {
                Ok(Embedded { surface, view }) => (Some(surface), Some(view)),
                Err(e) => {
                    eprintln!("Native surface unavailable ({e:#}), using image presentation");
                    (None, None)
                }
            }
        };
        #[cfg(not(target_os = "macos"))]
        let _ = (cx, portable);
        #[cfg(target_os = "macos")]
        let native_surface = surface.as_ref();
        #[cfg(not(target_os = "macos"))]
        let native_surface: Option<&wgpu::Surface<'static>> = None;
        let native = native_surface.is_some();
        let [w, h] = dimensions(window, native, graphics);
        let applied_quality = graphics.quality_args();
        let mut renderer =
            Renderer::with_quality(resources, &instance, native_surface, w, h, applied_quality)?;
        graphics.apply_look(&mut renderer);
        renderer.resize(w, h, native_surface)?;
        eprintln!(
            "GPUI presentation via {}",
            if native {
                "native surface"
            } else {
                "portable image"
            }
        );
        Ok(Self {
            #[cfg(target_os = "macos")]
            surface,
            renderer,
            graphics,
            applied_quality,
            #[cfg(target_os = "macos")]
            view,
            image: None,
            pacer: Pacer::default(),
            album: Default::default(),
            clear_album: false,
            frames: 0,
            presented: 0,
            deferred: 0,
            reused: 0,
        })
    }
    pub fn set_graphics(&mut self, graphics: Graphics) {
        let graphics = graphics.sanitized();
        self.graphics = graphics;
        graphics.apply_look(&mut self.renderer);
        let quality = graphics.quality_args();
        if quality != self.applied_quality {
            graphics.apply_to_renderer(&mut self.renderer);
            self.applied_quality = quality;
        }
        // A paused scene behind the menu has to show the change too.
        self.pacer.last_stamp = None;
    }
    pub fn render_size(&self) -> [u32; 2] {
        self.renderer.size()
    }
    pub fn is_native(&self) -> bool {
        #[cfg(target_os = "macos")]
        {
            self.surface.is_some()
        }
        #[cfg(not(target_os = "macos"))]
        {
            false
        }
    }
    #[cfg(feature = "ui-checks")]
    pub fn applied_quality(&self) -> (u8, u8) {
        self.applied_quality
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
    pub(crate) fn target_size(&self, window: &mut Window) -> [u32; 2] {
        dimensions(window, self.is_native(), self.graphics)
    }
    pub(crate) fn schedule_tick(&mut self, outcome: DrawOutcome, running: bool) -> bool {
        if self.pacer.waiting_for_tick
            || !outcome.retry(running, self.pacer.needs_settle(self.is_native()))
        {
            return false;
        }
        self.pacer.waiting_for_tick = true;
        true
    }
    pub(crate) fn begin_tick(&mut self) {
        self.pacer.waiting_for_tick = false;
    }
    pub(crate) fn waiting_for_tick(&self) -> bool {
        self.pacer.waiting_for_tick
    }
    fn existing_element(&self) -> AnyElement {
        #[cfg(target_os = "macos")]
        if let Some(view) = &self.view {
            return view.clone().into_any_element();
        }
        let data = self
            .image
            .clone()
            .expect("portable backing image exists when reusing or deferring");
        img(data)
            .size_full()
            .object_fit(ObjectFit::Fill)
            .into_any_element()
    }
    pub(crate) fn draw<'a>(
        &mut self,
        window: &mut Window,
        paced: bool,
        live: bool,
        stamp: SceneStamp,
        build_view: impl FnOnce() -> View<'a>,
    ) -> Result<(AnyElement, DrawOutcome)> {
        let native = self.is_native();
        #[cfg(target_os = "macos")]
        let has_backing = if native {
            self.view.is_some()
        } else {
            self.image.is_some()
        };
        #[cfg(not(target_os = "macos"))]
        let has_backing = self.image.is_some();
        let in_flight = if paced && native {
            self.renderer.in_flight()
        } else {
            0
        };
        self.frames += 1;
        match self
            .pacer
            .plan(native, paced, live, stamp, in_flight, has_backing)
        {
            DrawPlan::Reuse => {
                self.reused += 1;
                return Ok((self.existing_element(), DrawOutcome::Reused));
            }
            DrawPlan::Defer => {
                self.deferred += 1;
                return Ok((self.existing_element(), DrawOutcome::Deferred));
            }
            DrawPlan::Render => {}
        }
        let [w, h] = stamp.size;
        if [w, h] != self.renderer.size() {
            #[cfg(target_os = "macos")]
            let surface = self.surface.as_ref();
            #[cfg(not(target_os = "macos"))]
            let surface = None;
            self.renderer.resize(w, h, surface)?;
        }
        let view = build_view();
        #[cfg(target_os = "macos")]
        if let Some(surface) = &self.surface {
            let outcome = match self.renderer.present(view, surface)? {
                SurfaceFrame::Presented => {
                    self.presented += 1;
                    self.pacer.record_present(stamp);
                    DrawOutcome::Presented
                }
                SurfaceFrame::Retry => {
                    self.deferred += 1;
                    DrawOutcome::Deferred
                }
                SurfaceFrame::Occluded => DrawOutcome::Occluded,
            };
            return Ok((self.existing_element(), outcome));
        }
        let frame = image::Frame::new(self.renderer.readback(view, true)?);
        let data = Arc::new(RenderImage::new(vec![frame]));
        if let Some(old) = self.image.replace(data.clone()) {
            let _ = window.drop_image(old);
        }
        self.presented += 1;
        self.pacer.record_present(stamp);
        Ok((
            img(data)
                .size_full()
                .object_fit(ObjectFit::Fill)
                .into_any_element(),
            DrawOutcome::Presented,
        ))
    }
    #[cfg(feature = "ui-checks")]
    pub fn native(&self) -> bool {
        self.is_native()
    }
}
fn dimensions(window: &mut Window, native: bool, graphics: Graphics) -> [u32; 2] {
    let size = window.viewport_size();
    graphics.scaled_dimensions(
        f32::from(size.width),
        f32::from(size.height),
        window.scale_factor(),
        native,
    )
}

#[derive(Default)]
pub struct Pointer {
    pub captured: bool,
    skip: bool,
    #[cfg(target_os = "macos")]
    relative: bool,
    last: Option<(f32, f32)>,
    #[cfg(target_os = "macos")]
    last_event: Option<(usize, u64)>,
    #[cfg(target_os = "windows")]
    win: win::Capture,
}
impl Pointer {
    pub fn grab(&mut self) {
        if self.captured {
            return;
        }
        #[cfg(target_os = "macos")]
        {
            self.relative = mac::lock();
            self.last_event = None;
        }
        #[cfg(target_os = "windows")]
        {
            let _ = self.win.engage();
        }
        self.captured = true;
        self.skip = true;
        self.last = None;
    }
    pub fn release(&mut self) {
        #[cfg(target_os = "macos")]
        {
            if self.relative {
                mac::unlock();
            }
            self.relative = false;
            self.last_event = None;
        }
        #[cfg(target_os = "windows")]
        self.win.release();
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
            return mac::delta(&mut self.last_event);
        }
        #[cfg(target_os = "windows")]
        if self.win.is_active() {
            return self.win.poll_delta();
        }
        old.map(|a| (p.0 - a.0, p.1 - a.1))
    }
}
#[cfg(any(target_os = "macos", target_os = "windows"))]
impl Drop for Pointer {
    fn drop(&mut self) {
        #[cfg(target_os = "macos")]
        if self.relative {
            mac::unlock();
        }
        #[cfg(target_os = "windows")]
        self.win.release();
    }
}

#[cfg(any(target_os = "windows", test))]
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct WinPoint {
    x: i32,
    y: i32,
}

#[cfg(any(target_os = "windows", test))]
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct WinRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[cfg(any(target_os = "windows", test))]
fn win_rect_center(rect: WinRect) -> Option<WinPoint> {
    let w = rect.right.checked_sub(rect.left)?;
    let h = rect.bottom.checked_sub(rect.top)?;
    if w <= 0 || h <= 0 {
        return None;
    }
    Some(WinPoint {
        x: rect.left + w / 2,
        y: rect.top + h / 2,
    })
}

#[cfg(any(target_os = "windows", test))]
fn win_relative_delta(pos: WinPoint, center: WinPoint) -> Option<(f32, f32)> {
    let dx = pos.x.saturating_sub(center.x);
    let dy = pos.y.saturating_sub(center.y);
    if dx == 0 && dy == 0 {
        None
    } else {
        Some((dx as f32, dy as f32))
    }
}

#[cfg(target_os = "windows")]
mod win {
    use super::{WinPoint, WinRect, win_rect_center, win_relative_delta};
    use std::{ffi::c_void, ptr};

    type Hwnd = *mut c_void;
    type Bool = i32;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetForegroundWindow() -> Hwnd;
        fn GetClientRect(hwnd: Hwnd, rect: *mut WinRect) -> Bool;
        fn ClientToScreen(hwnd: Hwnd, point: *mut WinPoint) -> Bool;
        fn ClipCursor(rect: *const WinRect) -> Bool;
        fn ShowCursor(show: Bool) -> i32;
        fn GetCursorPos(point: *mut WinPoint) -> Bool;
        fn SetCursorPos(x: i32, y: i32) -> Bool;
    }

    #[derive(Default)]
    pub(super) struct Capture {
        hwnd: usize,
        rect: WinRect,
        center: WinPoint,
        clipped: bool,
        hidden: bool,
        hide_steps: u32,
    }

    fn client_screen_rect(hwnd: Hwnd) -> Option<(WinRect, WinPoint)> {
        if hwnd.is_null() {
            return None;
        }
        let mut client = WinRect::default();
        if unsafe { GetClientRect(hwnd, &mut client) } == 0 {
            return None;
        }
        let mut tl = WinPoint {
            x: client.left,
            y: client.top,
        };
        let mut br = WinPoint {
            x: client.right,
            y: client.bottom,
        };
        if unsafe { ClientToScreen(hwnd, &mut tl) } == 0
            || unsafe { ClientToScreen(hwnd, &mut br) } == 0
        {
            return None;
        }
        let rect = WinRect {
            left: tl.x,
            top: tl.y,
            right: br.x,
            bottom: br.y,
        };
        let center = win_rect_center(rect)?;
        Some((rect, center))
    }

    impl Capture {
        pub(super) fn is_active(&self) -> bool {
            self.clipped
        }

        pub(super) fn engage(&mut self) -> bool {
            if self.clipped {
                return true;
            }
            let hwnd = unsafe { GetForegroundWindow() };
            let Some((rect, center)) = client_screen_rect(hwnd) else {
                return false;
            };
            if unsafe { ClipCursor(&rect) } == 0 {
                return false;
            }
            self.hwnd = hwnd.expose_provenance();
            self.rect = rect;
            self.center = center;
            self.clipped = true;
            self.hide_cursor();
            unsafe {
                let _ = SetCursorPos(center.x, center.y);
            }
            true
        }

        pub(super) fn release(&mut self) {
            if self.clipped {
                unsafe {
                    let _ = ClipCursor(ptr::null());
                }
                self.clipped = false;
            }
            self.show_cursor();
            self.hwnd = 0;
            self.rect = WinRect::default();
            self.center = WinPoint::default();
        }

        pub(super) fn poll_delta(&mut self) -> Option<(f32, f32)> {
            if !self.clipped || self.hwnd == 0 {
                return None;
            }
            let hwnd: Hwnd = ptr::with_exposed_provenance_mut(self.hwnd);
            // If another window took focus (Alt-Tab, UAC, etc.), release clip
            // immediately instead of warping the cursor across another app.
            if unsafe { GetForegroundWindow() } != hwnd {
                self.release();
                return None;
            }
            let mut pos = WinPoint::default();
            if unsafe { GetCursorPos(&mut pos) } == 0 {
                return None;
            }
            let delta = win_relative_delta(pos, self.center);
            let mut rewarp = delta.is_some();
            // Keep the clip rectangle and warp center synchronized if the window
            // moved or resized while captured.
            if let Some((rect, center)) = client_screen_rect(hwnd)
                && rect != self.rect
                && unsafe { ClipCursor(&rect) } != 0
            {
                self.rect = rect;
                self.center = center;
                rewarp = true;
            }
            if rewarp {
                unsafe {
                    let _ = SetCursorPos(self.center.x, self.center.y);
                }
            }
            delta
        }

        fn hide_cursor(&mut self) {
            if self.hidden {
                return;
            }
            let mut steps = 0u32;
            while steps < 16 {
                steps += 1;
                if unsafe { ShowCursor(0) } < 0 {
                    break;
                }
            }
            self.hidden = true;
            self.hide_steps = steps;
        }

        fn show_cursor(&mut self) {
            if !self.hidden {
                return;
            }
            for _ in 0..self.hide_steps {
                unsafe {
                    let _ = ShowCursor(1);
                }
            }
            self.hidden = false;
            self.hide_steps = 0;
        }
    }
}

#[cfg(any(target_os = "macos", test))]
fn accept_motion_event(
    kind: usize,
    token: (usize, u64),
    last_event: &mut Option<(usize, u64)>,
) -> bool {
    // NSEventType: MouseMoved=5, LeftMouseDragged=6, RightMouseDragged=7, OtherMouseDragged=27.
    if !matches!(kind, 5 | 6 | 7 | 27) || *last_event == Some(token) {
        return false;
    }
    *last_event = Some(token);
    true
}

#[cfg(target_os = "macos")]
mod mac {
    use super::{Embedded, accept_motion_event};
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
    pub(super) fn delta(last_event: &mut Option<(usize, u64)>) -> Option<(f32, f32)> {
        // Consult only a live mouse-motion NSEvent currently being dispatched,
        // and ignore replayed events (e.g., GPUI's synthetic_drag timer).
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let event: *mut AnyObject = msg_send![app, currentEvent];
            if event.is_null() {
                return None;
            }
            let kind: usize = msg_send![event, type];
            let timestamp: f64 = msg_send![event, timestamp];
            if !accept_motion_event(kind, (event as usize, timestamp.to_bits()), last_event) {
                return None;
            }
            let x: f64 = msg_send![event, deltaX];
            let y: f64 = msg_send![event, deltaY];
            Some((x as f32, y as f32))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stamp(step_no: u32, size: [u32; 2]) -> SceneStamp {
        SceneStamp {
            generation: 1,
            step_no,
            ui_time: (step_no as f32 / 60.).to_bits(),
            started: true,
            invitation: false,
            outcome: 0,
            depth: 0,
            revision: 1,
            layout: None,
            camera: [0; 6],
            size,
        }
    }

    #[test]
    fn slow_gpu_overlaps_one_frame_and_never_accepts_a_third() {
        use std::collections::VecDeque;
        for (hz, gpu_ms) in [(60., 17.), (60., 24.5), (120., 24.5)] {
            let mut pacer = Pacer::default();
            let mut done: VecDeque<f64> = VecDeque::new();
            let mut submitted = 0;
            for tick in 0..120 {
                let now = tick as f64 * 1000. / hz;
                while done.front().is_some_and(|finished| *finished <= now) {
                    done.pop_front();
                }
                let s = stamp(tick, [2263, 1414]);
                match pacer.plan(true, true, true, s, done.len() as u64, true) {
                    DrawPlan::Render => {
                        let ready = (now + 2.).max(done.back().copied().unwrap_or(0.));
                        done.push_back(ready + gpu_ms);
                        assert!(done.len() <= 2);
                        submitted += 1;
                        pacer.record_present(s);
                    }
                    DrawPlan::Defer => assert_eq!(done.len(), 2),
                    DrawPlan::Reuse => panic!("Live frame was never submitted"),
                }
            }
            let available = 120. * 1000. / hz / gpu_ms;
            assert!((submitted as f64 - available).abs() < 2.);
        }
    }

    #[test]
    fn display_tick_guards_against_input_after_fast_gpu_completion() {
        let mut pacer = Pacer::default();
        let a = stamp(40, [1024, 768]);
        pacer.record_present(a);
        let mut b = a;
        b.camera[3] = 0.4f32.to_bits();
        pacer.waiting_for_tick = true;
        assert_eq!(pacer.plan(true, true, true, b, 0, true), DrawPlan::Defer);
        pacer.waiting_for_tick = false;
        assert_eq!(pacer.plan(true, true, true, b, 0, true), DrawPlan::Render);
        // Inactive resize and layer recovery still get a chance to finish.
        assert!(DrawOutcome::Deferred.retry(false, false));
        assert!(DrawOutcome::Presented.retry(false, true));
        assert!(!DrawOutcome::Reused.retry(false, false));
        assert!(!DrawOutcome::Occluded.retry(true, true));
    }

    #[test]
    fn fast_gpu_runs_full_60hz_under_native_true() {
        // 13.5 ms GPU + 1.9 ms CPU finishes inside one 16.67 ms refresh.
        let mut pacer = Pacer::default();
        let mut done_ms: Option<f64> = None;
        let mut presents = 0u32;
        for tick in 0..12u32 {
            let now_ms = tick as f64 * (1000. / 60.);
            if done_ms.is_some_and(|done| now_ms >= done) {
                done_ms = None;
            }
            let in_flight = u64::from(done_ms.is_some());
            let s = stamp(tick, [2263, 1414]);
            assert_eq!(
                pacer.plan(true, true, true, s, in_flight, true),
                DrawPlan::Render
            );
            pacer.record_present(s);
            done_ms = Some(now_ms + 1.9 + 13.5);
            presents += 1;
        }
        assert_eq!(presents, 12);
    }

    #[test]
    fn static_screens_settle_then_reuse_and_redraw_on_story_resize_or_end_for_native_true_and_false()
     {
        for native in [true, false] {
            let mut pacer = Pacer::default();
            let mut has_backing = native;
            let mut cover = stamp(0, [1280, 800]);
            cover.started = false;
            cover.invitation = true;

            // First draw always renders.
            assert_eq!(
                pacer.plan(native, true, false, cover, 0, has_backing),
                DrawPlan::Render
            );
            pacer.record_present(cover);
            has_backing = true;

            if native {
                // Native mode requires a second settled present once NSView layout applies,
                // deferring if the first frame is still in flight.
                assert!(pacer.needs_settle(true));
                assert_eq!(
                    pacer.plan(true, true, false, cover, 1, true),
                    DrawPlan::Defer
                );
                assert_eq!(
                    pacer.plan(true, true, false, cover, 0, true),
                    DrawPlan::Render
                );
                pacer.record_present(cover);
                assert!(!pacer.needs_settle(true));
            } else {
                assert!(!pacer.needs_settle(false));
            }

            // Subsequent hover / notes / pause redraws with identical stamp reuse the backing.
            assert_eq!(
                pacer.plan(native, true, false, cover, 0, has_backing),
                DrawPlan::Reuse
            );

            // Story switch bumps generation: must render (or defer while GPU busy on native).
            let mut story2 = cover;
            story2.generation += 1;
            if native {
                assert_eq!(
                    pacer.plan(true, true, false, story2, 1, true),
                    DrawPlan::Defer
                );
            }
            assert_eq!(
                pacer.plan(native, true, false, story2, 0, has_backing),
                DrawPlan::Render
            );
            pacer.record_present(story2);
            assert_eq!(
                pacer.plan(native, true, false, story2, 0, has_backing),
                DrawPlan::Reuse
            );

            // Resize forces a redraw (deferred until idle in native mode to avoid blocking drag).
            let mut resized = story2;
            resized.size = [1600, 1000];
            if native {
                assert_eq!(
                    pacer.plan(true, true, false, resized, 1, true),
                    DrawPlan::Defer
                );
            }
            assert_eq!(
                pacer.plan(native, true, false, resized, 0, has_backing),
                DrawPlan::Render
            );
            pacer.record_present(resized);

            // Ending transition (step/outcome changed, live=false) renders final frame once.
            let mut ended = resized;
            ended.step_no = 1500;
            ended.ui_time = 25.0_f32.to_bits();
            ended.started = true;
            ended.invitation = false;
            ended.outcome = 1;
            assert_eq!(
                pacer.plan(native, true, false, ended, 0, has_backing),
                DrawPlan::Render
            );
            pacer.record_present(ended);
            assert_eq!(
                pacer.plan(native, true, false, ended, 0, has_backing),
                DrawPlan::Reuse
            );
        }
    }

    #[test]
    fn unpaced_smoke_never_defers_on_in_flight_for_native_true_and_false() {
        for native in [true, false] {
            let mut pacer = Pacer::default();
            let s0 = stamp(1, [1280, 800]);
            assert_eq!(
                pacer.plan(native, false, true, s0, 1, native),
                DrawPlan::Render
            );
            pacer.record_present(s0);
            let s1 = stamp(2, [1280, 800]);
            assert_eq!(
                pacer.plan(native, false, true, s1, 1, true),
                DrawPlan::Render
            );
        }
    }

    #[test]
    fn chat_input_mid_frame_defers_duplicate_3d_in_native_mode() {
        let mut pacer = Pacer::default();
        let s0 = stamp(10, [2263, 1414]);
        assert_eq!(pacer.plan(true, true, true, s0, 0, true), DrawPlan::Render);
        pacer.record_present(s0);
        // Keystroke triggers draw_after_input while Frame 10 is still on the GPU.
        assert_eq!(pacer.plan(true, true, true, s0, 1, true), DrawPlan::Defer);
    }

    #[test]
    fn resize_and_restart_wait_for_the_old_drawables_even_in_play() {
        let mut pacer = Pacer::default();
        pacer.record_present(stamp(0, [2263, 1414]));
        let frame = stamp(1, [2263, 1414]);
        let mut restart = frame;
        restart.generation += 1;
        for changed in [stamp(1, [1697, 1061]), restart] {
            assert_eq!(
                pacer.plan(true, true, true, changed, 1, true),
                DrawPlan::Defer
            );
            assert_eq!(
                pacer.plan(true, true, true, changed, 0, true),
                DrawPlan::Render
            );
        }
        assert_eq!(
            pacer.plan(true, true, true, frame, 1, true),
            DrawPlan::Render
        );
        assert_eq!(
            pacer.plan(true, true, true, frame, 2, true),
            DrawPlan::Defer
        );
    }

    #[test]
    fn failed_native_acquire_retries_instead_of_marking_settled() {
        let mut pacer = Pacer::default();
        let mut cover = stamp(0, [1280, 800]);
        cover.started = false;
        cover.invitation = true;
        assert_eq!(
            pacer.plan(true, true, false, cover, 0, true),
            DrawPlan::Render
        );
        // Simulate a failed acquire (Lost/Outdated/Occluded): record_present is NOT called.
        assert!(pacer.needs_settle(true));
        assert_eq!(
            pacer.plan(true, true, false, cover, 0, true),
            DrawPlan::Render
        );
        pacer.record_present(cover);
        assert!(pacer.needs_settle(true));
        pacer.record_present(cover);
        assert!(!pacer.needs_settle(true));
        assert_eq!(
            pacer.plan(true, true, false, cover, 0, true),
            DrawPlan::Reuse
        );
    }

    #[test]
    fn motion_event_filter_rejects_non_mouse_and_replayed_synthetic_drags() {
        let mut last = None;
        // KeyDown (10) and FlagsChanged (12) must never be queried for deltaX/deltaY.
        assert!(!accept_motion_event(
            10,
            (0x1000, 1.0_f64.to_bits()),
            &mut last
        ));
        assert!(!accept_motion_event(
            12,
            (0x1001, 2.0_f64.to_bits()),
            &mut last
        ));
        assert!(last.is_none());
        // Genuine LeftMouseDragged (6) is accepted once; synthetic_drag replay is ignored.
        assert!(accept_motion_event(
            6,
            (0x2000, 3.0_f64.to_bits()),
            &mut last
        ));
        assert!(!accept_motion_event(
            6,
            (0x2000, 3.0_f64.to_bits()),
            &mut last
        ));
        // A new MouseMoved (5) event with a new timestamp is accepted.
        assert!(accept_motion_event(
            5,
            (0x2000, 4.0_f64.to_bits()),
            &mut last
        ));
    }

    #[test]
    fn portable_pointer_computes_deltas_after_skip_and_resets_on_release() {
        let mut pointer = Pointer {
            captured: true,
            skip: true,
            ..Default::default()
        };
        let move_to = |x: f32, y: f32| MouseMoveEvent {
            position: gpui::point(gpui::px(x), gpui::px(y)),
            ..Default::default()
        };
        // First motion after capture seeds position without jumping the camera.
        assert_eq!(pointer.delta(&move_to(100.0, 200.0)), None);
        assert_eq!(pointer.delta(&move_to(112.5, 194.0)), Some((12.5, -6.0)));
        assert_eq!(pointer.delta(&move_to(110.0, 199.0)), Some((-2.5, 5.0)));
        pointer.release();
        assert!(!pointer.captured);
        assert_eq!(pointer.delta(&move_to(120.0, 210.0)), None);
    }

    #[test]
    fn win_capture_math_computes_center_and_ignores_synthetic_rewarp() {
        let rect = WinRect {
            left: 100,
            top: 50,
            right: 2020,
            bottom: 1130,
        };
        let center = win_rect_center(rect).expect("valid client rect");
        assert_eq!(center, WinPoint { x: 1060, y: 590 });
        // Re-warp to center yields None so SetCursorPos never loops.
        assert_eq!(win_relative_delta(center, center), None);
        assert_eq!(
            win_relative_delta(WinPoint { x: 1085, y: 578 }, center),
            Some((25.0, -12.0))
        );
        // Degenerate or minimized rects are rejected.
        assert_eq!(
            win_rect_center(WinRect {
                left: 10,
                top: 10,
                right: 10,
                bottom: 50,
            }),
            None
        );
        assert_eq!(
            win_rect_center(WinRect {
                left: 20,
                top: 10,
                right: 10,
                bottom: 50,
            }),
            None
        );
    }
}
