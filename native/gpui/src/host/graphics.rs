//! Compact graphics menu, discovery controls and optional frame-time overlay.
//! Matches the dark wine/ivory/gold UI, supports keyboard and mouse without
//! leaking input into play or text composition, and preserves pointer/focus.
use super::*;
use crate::{
    graphics::{Graphics, Preset, Quality, RENDER_SCALE_STOPS},
    hud::{CREAM, GOLD, MUTED, caption, small, title},
};
use gpui::{Div, FontWeight, rgba};

const ROW_COUNT: usize = 6;
const ROW_PRESET: usize = 0;
const ROW_SCALE: usize = 1;
const ROW_REFLECTIONS: usize = 2;
const ROW_SHADOWS: usize = 3;
const ROW_FRAME_TIME: usize = 4;
const ROW_RESET: usize = 5;

#[derive(Default)]
pub(super) struct Menu {
    pub open: bool,
    pub row: usize,
    return_to_pause: bool,
    pub notice: Option<String>,
}

impl Menu {
    pub(super) fn with_notice(notice: Option<String>) -> Self {
        Self {
            notice,
            ..Self::default()
        }
    }
}

impl Host {
    fn can_open_graphics(&self) -> bool {
        let Some(g) = &self.game else { return false };
        g.r.outcome == 0 && matches!(g.mode, Mode::Play | Mode::Paused)
    }

    pub(super) fn open_graphics(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.graphics_menu.open || !self.can_open_graphics() {
            return;
        }
        self.choosing_provider = false;
        self.book.open = false;
        self.graphics_menu.open = true;
        self.graphics_menu.row = ROW_PRESET;
        let started = self.game.as_ref().is_some_and(|g| g.started);
        let already_paused = self.game.as_ref().is_some_and(|g| g.mode == Mode::Paused);
        self.graphics_menu.return_to_pause = started && already_paused;
        if started && !already_paused {
            self.restore = self.pointer.captured;
            self.release();
            if let Some(g) = &mut self.game {
                g.mode(Mode::Paused);
            }
        } else {
            self.release();
        }
        self.frame_meter.note_discontinuity();
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub(super) fn close_graphics(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.graphics_menu.open {
            return;
        }
        self.graphics_menu.open = false;
        let return_to_pause = std::mem::take(&mut self.graphics_menu.return_to_pause);
        let started = self.game.as_ref().is_some_and(|g| g.started);
        if started && !return_to_pause {
            self.resume(window);
        }
        self.frame_meter.note_discontinuity();
        self.last = Instant::now();
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn update_graphics(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        mutate: impl FnOnce(&mut Graphics),
    ) {
        let prev = self.graphics;
        let mut next = self.graphics;
        mutate(&mut next);
        next = next.sanitized();
        if next == prev {
            window.focus(&self.focus, cx);
            cx.notify();
            return;
        }
        let render_changed = next.render_scale_percent != prev.render_scale_percent
            || next.reflections != prev.reflections
            || next.shadows != prev.shadows;
        self.graphics = next;
        if let Some(display) = &mut self.display {
            display.set_graphics(next);
        }
        if render_changed {
            if let Some(gov) = &mut self.governor {
                gov.set_ceiling(next);
            }
            self.frame_meter.reset_cadence();
        }
        self.graphics_menu.notice = match self.prefs.save(next) {
            Ok(()) => None,
            Err(err) => {
                eprintln!("Could not save graphics preferences: {err:#}");
                Some("Applied for this session · preferences file could not be written".into())
            }
        };
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub(super) fn graphics_key(
        &mut self,
        e: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = e.keystroke.key.to_lowercase();
        let k = key.as_str();
        let command = e.keystroke.modifiers.platform || e.keystroke.modifiers.control;
        let shift = e.keystroke.modifiers.shift;
        let toggle = (!command && matches!(k, "g" | "f3")) || (command && k == ",");

        if !self.graphics_menu.open {
            if toggle && !e.is_held && self.can_open_graphics() {
                self.open_graphics(window, cx);
                return true;
            }
            return false;
        }

        if (k == "escape" || toggle) && !e.is_held {
            self.close_graphics(window, cx);
            return true;
        }
        if command {
            return true;
        }

        match k {
            "up" => {
                self.graphics_menu.row = (self.graphics_menu.row + ROW_COUNT - 1) % ROW_COUNT;
                cx.notify();
            }
            "down" => {
                self.graphics_menu.row = (self.graphics_menu.row + 1) % ROW_COUNT;
                cx.notify();
            }
            "tab" if !e.is_held => {
                self.graphics_menu.row = if shift {
                    (self.graphics_menu.row + ROW_COUNT - 1) % ROW_COUNT
                } else {
                    (self.graphics_menu.row + 1) % ROW_COUNT
                };
                cx.notify();
            }
            "1" if !e.is_held => {
                self.graphics_menu.row = ROW_PRESET;
                self.update_graphics(window, cx, |g| g.apply_preset(Preset::Performance));
            }
            "2" if !e.is_held => {
                self.graphics_menu.row = ROW_PRESET;
                self.update_graphics(window, cx, |g| g.apply_preset(Preset::Balanced));
            }
            "3" if !e.is_held => {
                self.graphics_menu.row = ROW_PRESET;
                self.update_graphics(window, cx, |g| g.apply_preset(Preset::High));
            }
            "4" if !e.is_held => {
                self.graphics_menu.row = ROW_PRESET;
                self.update_graphics(window, cx, |g| g.apply_preset(Preset::Ultra));
            }
            "left" | "right" | "-" | "+" | "=" => {
                let row = self.graphics_menu.row;
                if e.is_held && row != ROW_SCALE {
                    return true;
                }
                let delta: isize = if matches!(k, "left" | "-") { -1 } else { 1 };
                match row {
                    ROW_PRESET => self.update_graphics(window, cx, |g| {
                        let target = match g.preset() {
                            Some(p) => p.step(delta),
                            None if delta < 0 => Preset::Balanced,
                            None => Preset::High,
                        };
                        g.apply_preset(target);
                    }),
                    ROW_SCALE => self.update_graphics(window, cx, |g| {
                        g.step_render_scale(delta as i16);
                    }),
                    ROW_REFLECTIONS => self.update_graphics(window, cx, |g| {
                        g.reflections = g.reflections.step(delta);
                    }),
                    ROW_SHADOWS => self.update_graphics(window, cx, |g| {
                        g.shadows = g.shadows.step(delta);
                    }),
                    ROW_FRAME_TIME => self.update_graphics(window, cx, |g| {
                        g.show_frame_time = delta > 0;
                    }),
                    _ => {}
                }
            }
            "enter" | "return" | "space" if !e.is_held => match self.graphics_menu.row {
                ROW_PRESET => self.update_graphics(window, cx, |g| {
                    let target = g.preset().map_or(Preset::High, Preset::next_wrap);
                    g.apply_preset(target);
                }),
                ROW_SCALE => self.update_graphics(window, cx, |g| {
                    if g.render_scale_percent >= crate::graphics::MAX_RENDER_SCALE_PERCENT {
                        g.set_render_scale_percent(crate::graphics::MIN_RENDER_SCALE_PERCENT);
                    } else {
                        g.step_render_scale(1);
                    }
                }),
                ROW_REFLECTIONS => self.update_graphics(window, cx, |g| {
                    g.reflections = g.reflections.next_wrap();
                }),
                ROW_SHADOWS => self.update_graphics(window, cx, |g| {
                    g.shadows = g.shadows.next_wrap();
                }),
                ROW_FRAME_TIME => self.update_graphics(window, cx, |g| {
                    g.show_frame_time = !g.show_frame_time;
                }),
                ROW_RESET => self.update_graphics(window, cx, |g| {
                    *g = Graphics::default();
                }),
                _ => {}
            },
            _ => {}
        }
        true
    }

    pub(super) fn title_graphics_button(&self, cx: &mut Context<Self>) -> Div {
        let profile = self.graphics.profile_label();
        let active = self.graphics_menu.open;
        div().child(
            div()
                .id("title-graphics")
                .cursor_pointer()
                .rounded(px(4.))
                .border_1()
                .border_color(rgba(if active { 0xf6c28caa } else { 0xf6c28c40 }))
                .bg(rgba(if active { 0x452d36e8 } else { 0x120e1ba8 }))
                .hover(|s| s.bg(rgba(0x37273cce)).border_color(rgba(0xf6c28c88)))
                .px(px(11.))
                .py(px(5.))
                .flex()
                .items_center()
                .gap(px(9.))
                .child(caption("G"))
                .child(small("Graphics").text_color(rgb(0xefdfd9)))
                .child(small(format!("·   {profile}")).text_color(rgb(GOLD)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|s, _, w, cx| {
                        cx.stop_propagation();
                        if s.graphics_menu.open {
                            s.close_graphics(w, cx);
                        } else {
                            s.open_graphics(w, cx);
                        }
                    }),
                ),
        )
    }

    pub(super) fn pause_graphics_button(&self, cx: &mut Context<Self>) -> Div {
        let profile = self.graphics.profile_label();
        let scale = self.graphics.render_scale_percent;
        div().child(
            div()
                .id("pause-graphics")
                .cursor_pointer()
                .rounded(px(4.))
                .border_1()
                .border_color(rgba(0xf6c28c5c))
                .bg(rgba(0x281e2fee))
                .hover(|s| s.bg(rgba(0x523438f0)).border_color(rgba(0xf6c28cb0)))
                .px(px(15.))
                .py(px(7.))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(10.))
                .child(caption("G"))
                .child(small("Graphics").text_color(rgb(CREAM)))
                .child(small(format!("·   {profile}   ·   {scale}%")).text_color(rgb(GOLD)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|s, _, w, cx| {
                        cx.stop_propagation();
                        s.open_graphics(w, cx);
                    }),
                ),
        )
    }

    fn graphics_target(&self) -> String {
        let Some(display) = &self.display else {
            return String::new();
        };
        let [w, h] = display.render_size();
        let backend = if display.is_native() {
            "Metal"
        } else {
            "Portable"
        };
        format!("{w}×{h}   ·   {backend}")
    }

    pub(super) fn frame_time_overlay(&self, width: f32) -> Option<Div> {
        if !self.graphics.show_frame_time
            || self.graphics_menu.open
            || !self
                .game
                .as_ref()
                .is_some_and(|g| g.started && g.mode == Mode::Play && g.r.outcome == 0)
        {
            return None;
        }
        let sample = self.frame_meter.snapshot();
        let target = self.graphics_target();
        let primary = if sample.samples > 0 {
            let state = if sample.active { "" } else { "   ·   PAUSED" };
            format!(
                "{:.1} ms   ·   {:.0} fps   ·   p95 {:.1}{state}",
                sample.avg_ms, sample.fps, sample.p95_ms
            )
        } else if sample.draw_ms > 0. {
            format!("Draw {:.1} ms   ·   starting", sample.draw_ms)
        } else {
            "Measuring frame time…".into()
        };
        let detail = format!(
            "{}   ·   {}%   ·   {target}",
            self.graphics.profile_label(),
            self.graphics.render_scale_percent
        );
        Some(
            div()
                .absolute()
                .top(px(if width < 1100. { 102. } else { 20. }))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .rounded(px(5.))
                        .bg(rgba(0x100c1cd6))
                        .border_1()
                        .border_color(rgba(0xf6c28c42))
                        .px(px(12.))
                        .py(px(6.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(1.))
                        .child(
                            div()
                                .text_color(rgb(CREAM))
                                .font_weight(FontWeight::MEDIUM)
                                .text_size(px(12.))
                                .line_height(px(16.))
                                .child(primary),
                        )
                        .child(
                            div()
                                .text_color(rgb(MUTED))
                                .text_size(px(11.))
                                .line_height(px(14.))
                                .child(detail),
                        ),
                ),
        )
    }

    pub(super) fn graphics_modal(&self, width: f32, cx: &mut Context<Self>) -> Option<Div> {
        if !self.graphics_menu.open {
            return None;
        }
        let g = self.graphics;
        let selected_row = self.graphics_menu.row;
        let panel_w = (width - 44.).clamp(360., 616.);
        let target = self.graphics_target();

        let row_box = |idx: usize,
                       name: &'static str,
                       hint: &'static str,
                       hint_accent: bool,
                       control: Div|
         -> Div {
            let focused = selected_row == idx;
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .rounded(px(4.))
                .px(px(11.))
                .py(px(8.))
                .border_l_2()
                .border_color(if focused {
                    rgba(0xf7c988ff)
                } else {
                    rgba(0x00000000)
                })
                .bg(if focused {
                    rgba(0x2c1f37cc)
                } else {
                    rgba(0x1e162866)
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(1.))
                        .child(
                            div()
                                .text_color(rgb(if focused { CREAM } else { 0xf0e4dc }))
                                .font_weight(FontWeight::MEDIUM)
                                .text_size(px(13.5))
                                .line_height(px(17.))
                                .child(name),
                        )
                        .child(
                            div()
                                .text_color(rgb(if hint_accent { GOLD } else { MUTED }))
                                .text_size(px(11.5))
                                .line_height(px(15.))
                                .child(hint),
                        ),
                )
                .child(control)
        };

        let pill =
            |id: (&'static str, usize), label: String, active: bool| -> gpui::Stateful<Div> {
                div()
                    .id(id)
                    .cursor_pointer()
                    .rounded(px(3.))
                    .border_1()
                    .border_color(rgba(if active { 0xf1be7dff } else { 0xf2b67134 }))
                    .bg(rgba(if active { 0x6d412eff } else { 0x241b2de0 }))
                    .hover(|s| {
                        s.bg(rgba(if active { 0x7e4d37ff } else { 0x3b2b44ee }))
                            .border_color(rgba(0xf6c28caa))
                    })
                    .px(px(10.))
                    .py(px(4.))
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(rgb(if active { CREAM } else { MUTED }))
                    .child(label)
            };

        // Row 0: Presets
        let active_preset = g.preset();
        let mut presets = div().flex().items_center().gap(px(6.));
        for (i, preset) in Preset::ALL.into_iter().enumerate() {
            let active = active_preset == Some(preset);
            presets = presets.child(
                pill(
                    ("gfx-preset", i),
                    format!("{}  {}", i + 1, preset.label()),
                    active,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, _, w, cx| {
                        cx.stop_propagation();
                        s.graphics_menu.row = ROW_PRESET;
                        s.update_graphics(w, cx, |gfx| gfx.apply_preset(preset));
                    }),
                ),
            );
        }
        let preset_hint = match active_preset {
            Some(Preset::Performance) => "Faster frames",
            Some(Preset::Balanced) => "Speed and detail",
            Some(Preset::High) => "Full detail",
            Some(Preset::Ultra) => "Cinema optics & full Retina",
            None => "Custom settings",
        };

        // Row 1: 3D Render Scale
        let mut bar = div().flex().items_center().gap(px(3.));
        for (i, &stop) in RENDER_SCALE_STOPS.iter().enumerate() {
            let filled = stop <= g.render_scale_percent;
            let current = stop == g.render_scale_percent;
            bar = bar.child(
                div()
                    .id(("gfx-scale-stop", i))
                    .cursor_pointer()
                    .w(px(8.))
                    .h(px(if current { 18. } else { 13. }))
                    .rounded(px(2.))
                    .bg(if current {
                        rgba(0xfff1d0ff)
                    } else if filled {
                        rgba(0xf2be7acc)
                    } else {
                        rgba(0xf2b67128)
                    })
                    .hover(|s| s.bg(rgba(0xffe6b3ff)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, _, w, cx| {
                            cx.stop_propagation();
                            s.graphics_menu.row = ROW_SCALE;
                            s.update_graphics(w, cx, |gfx| gfx.set_render_scale_percent(stop));
                        }),
                    ),
            );
        }
        let scale_ctrl = div()
            .flex()
            .items_center()
            .gap(px(7.))
            .child(
                pill(("gfx-scale-btn", 0), "−".into(), false)
                    .px(px(8.))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|s, _, w, cx| {
                            cx.stop_propagation();
                            s.graphics_menu.row = ROW_SCALE;
                            s.update_graphics(w, cx, |gfx| gfx.step_render_scale(-1));
                        }),
                    ),
            )
            .child(bar)
            .child(
                pill(("gfx-scale-btn", 1), "+".into(), false)
                    .px(px(8.))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|s, _, w, cx| {
                            cx.stop_propagation();
                            s.graphics_menu.row = ROW_SCALE;
                            s.update_graphics(w, cx, |gfx| gfx.step_render_scale(1));
                        }),
                    ),
            )
            .child(
                div()
                    .w(px(40.))
                    .text_right()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(CREAM))
                    .child(format!("{}%", g.render_scale_percent)),
            );

        // Row 2: Reflections
        let mut reflections = div().flex().items_center().gap(px(6.));
        for (i, level) in Quality::ALL.into_iter().enumerate() {
            reflections = reflections.child(
                pill(
                    ("gfx-refl", i),
                    level.label().into(),
                    g.reflections == level,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, _, w, cx| {
                        cx.stop_propagation();
                        s.graphics_menu.row = ROW_REFLECTIONS;
                        s.update_graphics(w, cx, |gfx| gfx.reflections = level);
                    }),
                ),
            );
        }

        // Row 3: Shadows
        let mut shadows = div().flex().items_center().gap(px(6.));
        for (i, level) in Quality::ALL.into_iter().enumerate() {
            shadows = shadows.child(
                pill(("gfx-shad", i), level.label().into(), g.shadows == level).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, _, w, cx| {
                        cx.stop_propagation();
                        s.graphics_menu.row = ROW_SHADOWS;
                        s.update_graphics(w, cx, |gfx| gfx.shadows = level);
                    }),
                ),
            );
        }

        // Row 4: Frame-Time Overlay
        let frame_time = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                pill(("gfx-ft", 0), "Off".into(), !g.show_frame_time).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|s, _, w, cx| {
                        cx.stop_propagation();
                        s.graphics_menu.row = ROW_FRAME_TIME;
                        s.update_graphics(w, cx, |gfx| gfx.show_frame_time = false);
                    }),
                ),
            )
            .child(
                pill(("gfx-ft", 1), "On".into(), g.show_frame_time).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|s, _, w, cx| {
                        cx.stop_propagation();
                        s.graphics_menu.row = ROW_FRAME_TIME;
                        s.update_graphics(w, cx, |gfx| gfx.show_frame_time = true);
                    }),
                ),
            );

        // Footer: Reset & shortcuts
        let reset_focused = selected_row == ROW_RESET;
        let is_default = g.is_default();
        let reset_button = div()
            .id("gfx-reset")
            .cursor_pointer()
            .rounded(px(4.))
            .border_1()
            .border_color(rgba(if reset_focused {
                0xf7c988ff
            } else if is_default {
                0xf2b67124
            } else {
                0xf2b67158
            }))
            .bg(rgba(if reset_focused {
                0x6d412eff
            } else if is_default {
                0x1d162688
            } else {
                0x2b1f33ee
            }))
            .hover(|s| s.bg(rgba(0x523438ee)).border_color(rgba(0xf6c28caa)))
            .px(px(11.))
            .py(px(5.))
            .text_size(px(12.))
            .text_color(rgb(if reset_focused || !is_default {
                CREAM
            } else {
                MUTED
            }))
            .child("Reset to High")
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, w, cx| {
                    cx.stop_propagation();
                    s.graphics_menu.row = ROW_RESET;
                    s.update_graphics(w, cx, |gfx| *gfx = Graphics::default());
                }),
            );

        let close_button = div()
            .id("gfx-close")
            .cursor_pointer()
            .rounded(px(4.))
            .px(px(8.))
            .py(px(4.))
            .hover(|s| s.bg(rgba(0x3a2a42cc)))
            .child(caption("ESC   CLOSE"))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, w, cx| {
                    cx.stop_propagation();
                    s.close_graphics(w, cx);
                }),
            );

        let header = div()
            .flex()
            .items_start()
            .justify_between()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(div().w(px(20.)).h(px(1.)).bg(rgb(0xe5ba7f)))
                            .child(caption("AFTER THE VOWS")),
                    )
                    .child(title("Graphics", 23.)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap(px(4.))
                    .child(close_button)
                    .child(
                        div()
                            .text_color(rgb(MUTED))
                            .text_size(px(11.5))
                            .line_height(px(15.))
                            .child(target),
                    ),
            );

        let footer_hint = if width < 820. {
            "↑↓  ←→  1–4  Esc"
        } else {
            "↑↓  Move     ←→  Adjust     1–4  Preset"
        };

        let mut card = div()
            .w(px(panel_w))
            .rounded(px(6.))
            .bg(rgba(0x17101ef4))
            .border_1()
            .border_color(rgba(0xf6c28c62))
            .px(px(22.))
            .py(px(18.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.stop_propagation()),
            )
            .child(header)
            .child(row_box(
                ROW_PRESET,
                "Profile",
                preset_hint,
                active_preset.is_none(),
                presets,
            ))
            .child(row_box(
                ROW_SCALE,
                "Render scale",
                "Text stays sharp",
                false,
                scale_ctrl,
            ))
            .child(row_box(
                ROW_REFLECTIONS,
                "Reflections",
                "Floors, mirrors and water",
                false,
                reflections,
            ))
            .child(row_box(
                ROW_SHADOWS,
                "Shadows",
                "People and scenery",
                false,
                shadows,
            ))
            .child(row_box(
                ROW_FRAME_TIME,
                "Performance overlay",
                "Frame rate and render size",
                false,
                frame_time,
            ));

        if let Some(notice) = &self.graphics_menu.notice {
            card = card.child(small(notice.clone()).text_color(rgb(GOLD)));
        }

        card = card.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .mt(px(4.))
                .pt(px(10.))
                .border_t_1()
                .border_color(rgba(0xf6c28c32))
                .child(reset_button)
                .child(
                    div()
                        .text_color(rgb(MUTED))
                        .text_size(px(11.5))
                        .line_height(px(15.))
                        .child(footer_hint),
                ),
        );

        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x07051292))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|s, _, w, cx| {
                        cx.stop_propagation();
                        s.close_graphics(w, cx);
                    }),
                )
                .child(card),
        )
    }
}
