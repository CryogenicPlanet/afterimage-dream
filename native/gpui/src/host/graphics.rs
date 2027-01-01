//! Compact graphics menu, discovery controls and optional frame-time overlay.
//! Matches the dark wine/ivory/gold UI, supports keyboard and mouse without
//! leaking input into play or text composition, and preserves pointer/focus.
use super::*;
use crate::{
    graphics::{Graphics, Preset, Quality, RENDER_SCALE_STOPS},
    hud::{self, CREAM, DIM, GOLD, MUTED, SANS, caption, link, serif, shadowed, small, title},
};
use gpui::{Div, FontWeight, rgba};

const ROW_COUNT: usize = 9;
const ROW_PRESET: usize = 0;
const ROW_SCALE: usize = 1;
const ROW_REFLECTIONS: usize = 2;
const ROW_SHADOWS: usize = 3;
const ROW_FRAME_TIME: usize = 4;
const ROW_MOTION: usize = 5;
const ROW_FINISH: usize = 6;
const ROW_LENS: usize = 7;
const ROW_RESET: usize = 8;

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
        self.choosing_provider = None;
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

    /// The lens in use. The Architect can fit one to a dream, whatever the setting says.
    fn anamorphic(&self) -> bool {
        let chosen = self.graphics.anamorphic;
        self.game
            .as_ref()
            .map_or(chosen, |g| g.mood.environment.lens.glass(chosen) > 0.)
    }

    /// The player has the last word on the lens, also over the Architect.
    fn fit_lens(&mut self, anamorphic: bool, window: &mut Window, cx: &mut Context<Self>) {
        let fitted = (self.game.as_mut())
            .and_then(|g| g.mood.environment.lens.anamorphic.take())
            .is_some();
        self.update_graphics(window, cx, |g| g.anamorphic = anamorphic);
        // The setting may be the same as before, and a paused scene only draws on a change.
        if let Some(display) = self.display.as_mut().filter(|_| fitted) {
            display.set_graphics(self.graphics);
        }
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
                    ROW_MOTION => self.update_graphics(window, cx, |g| {
                        g.steady_camera = delta > 0;
                    }),
                    ROW_FINISH => self.update_graphics(window, cx, |g| {
                        g.raw_picture = delta > 0;
                    }),
                    ROW_LENS => self.fit_lens(delta > 0, window, cx),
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
                ROW_MOTION => self.update_graphics(window, cx, |g| {
                    g.steady_camera = !g.steady_camera;
                }),
                ROW_FINISH => self.update_graphics(window, cx, |g| {
                    g.raw_picture = !g.raw_picture;
                }),
                ROW_LENS => self.fit_lens(!self.anamorphic(), window, cx),
                ROW_RESET => self.update_graphics(window, cx, |g| {
                    *g = Graphics::default();
                }),
                _ => {}
            },
            _ => {}
        }
        true
    }

    pub(super) fn title_graphics_button(&self) -> gpui::Stateful<Div> {
        let profile = self.graphics.profile_label();
        link("G", "g", "Graphics").child(shadowed(|c| small(profile).text_color(rgb(c)), CREAM))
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
        format!("{w}×{h} {backend}")
    }

    pub(super) fn frame_time_overlay(&self) -> Option<Div> {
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
            let state = if sample.active { "" } else { "     paused" };
            format!(
                "{:.0} fps     {:.1} ms     p95 {:.1}{state}",
                sample.fps, sample.avg_ms, sample.p95_ms
            )
        } else if sample.draw_ms > 0. {
            format!("Draw {:.1} ms, starting", sample.draw_ms)
        } else {
            "Measuring frame time…".into()
        };
        let detail = format!(
            "{}, {}%, {target}",
            self.graphics.profile_label(),
            self.graphics.render_scale_percent
        );
        Some(
            // A fixed width keeps the panel still as the digits change.
            hud::glow()
                .w(px(272.))
                .text_right()
                .child(shadowed(
                    |c| {
                        div()
                            .font_family(SANS)
                            .text_color(rgb(c))
                            .font_weight(FontWeight::MEDIUM)
                            .text_size(px(13.))
                            .line_height(px(17.))
                            .child(primary.clone())
                    },
                    CREAM,
                ))
                .child(shadowed(
                    |c| {
                        div()
                            .font_family(SANS)
                            .text_color(rgb(c))
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .child(detail.clone())
                    },
                    MUTED,
                )),
        )
    }

    pub(super) fn graphics_modal(
        &self,
        width: f32,
        height: f32,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if !self.graphics_menu.open {
            return None;
        }
        let g = self.graphics;
        let chosen = self.graphics_menu.row;
        let s = (width / 1280.).min(height / 800.).clamp(0.92, 1.18);
        let line = |at: usize, name: &'static str| {
            div()
                .relative()
                .flex()
                .items_center()
                .h(px(46. * s))
                .when(chosen == at, |d| d.child(hud::mark()))
                .child(
                    serif(name, 21. * s)
                        .w(px(196. * s))
                        .flex_none()
                        .text_color(rgb(if chosen == at { CREAM } else { DIM })),
                )
        };
        // Every row shares four columns, so the levels line up.
        let option = |id: (&'static str, usize), label: &'static str, active: bool| {
            div()
                .id(id)
                .font_family(SANS)
                .flex_1()
                .flex()
                .py(px(8.))
                .cursor_pointer()
                .text_size(px(14.5 * s))
                .line_height(px(19. * s))
                .text_color(rgb(if active { GOLD } else { DIM }))
                .hover(|d| d.text_color(rgb(0xffffff)))
                .child(
                    div()
                        .pb(px(3.))
                        .border_b(px(1.5))
                        .border_color(rgba(if active { 0xdec08aff } else { 0 }))
                        .child(label),
                )
        };

        let mut presets = line(ROW_PRESET, "Profile");
        for (i, preset) in Preset::ALL.into_iter().enumerate() {
            presets = presets.child(
                option(
                    ("gfx-preset", i),
                    preset.label(),
                    g.preset() == Some(preset),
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

        let mut scale = line(ROW_SCALE, "Render scale");
        for (i, &stop) in RENDER_SCALE_STOPS.iter().enumerate() {
            let current = stop == g.render_scale_percent;
            let filled = stop <= g.render_scale_percent;
            // The whole height is a target. Only the hairline is drawn.
            scale = scale.child(
                div()
                    .id(("gfx-scale-stop", i))
                    .flex_1()
                    .h(px(36. * s))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .child(div().flex_1().h(px(1.5)).bg(rgba(if filled {
                        0xdec08aff
                    } else {
                        0xf6eedc30
                    })))
                    .when(current, |d| {
                        d.child(div().w(px(2.)).h(px(16. * s)).bg(rgb(CREAM)))
                    })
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
        let scale = scale.child(
            div()
                .font_family(SANS)
                .w(px(58. * s))
                .text_right()
                .text_size(px(14.5 * s))
                .text_color(rgb(GOLD))
                .child(format!("{}%", g.render_scale_percent)),
        );

        let mut reflections = line(ROW_REFLECTIONS, "Reflections");
        let mut shadows = line(ROW_SHADOWS, "Shadows");
        for (i, level) in Quality::ALL.into_iter().enumerate() {
            reflections = reflections.child(
                option(("gfx-refl", i), level.label(), g.reflections == level).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, _, w, cx| {
                        cx.stop_propagation();
                        s.graphics_menu.row = ROW_REFLECTIONS;
                        s.update_graphics(w, cx, |gfx| gfx.reflections = level);
                    }),
                ),
            );
            shadows = shadows.child(
                option(("gfx-shad", i), level.label(), g.shadows == level).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, _, w, cx| {
                        cx.stop_propagation();
                        s.graphics_menu.row = ROW_SHADOWS;
                        s.update_graphics(w, cx, |gfx| gfx.shadows = level);
                    }),
                ),
            );
        }

        let mut meter = line(ROW_FRAME_TIME, "Frame rate");
        for (i, (label, on)) in [("Hidden", false), ("Shown", true)].into_iter().enumerate() {
            meter = meter.child(
                option(("gfx-ft", i), label, g.show_frame_time == on).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, _, w, cx| {
                        cx.stop_propagation();
                        s.graphics_menu.row = ROW_FRAME_TIME;
                        s.update_graphics(w, cx, |gfx| gfx.show_frame_time = on);
                    }),
                ),
            );
        }
        let mut motion = line(ROW_MOTION, "Camera motion");
        for (i, (label, on)) in [("Full", false), ("Reduced", true)].into_iter().enumerate() {
            motion = motion.child(
                option(("gfx-motion", i), label, g.steady_camera == on).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, _, w, cx| {
                        cx.stop_propagation();
                        s.graphics_menu.row = ROW_MOTION;
                        s.update_graphics(w, cx, |gfx| gfx.steady_camera = on);
                    }),
                ),
            );
        }
        let mut finish = line(ROW_FINISH, "Finish");
        for (i, (label, raw)) in [("Dream", false), ("Raw", true)].into_iter().enumerate() {
            finish = finish.child(
                option(("gfx-finish", i), label, g.raw_picture == raw).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, _, w, cx| {
                        cx.stop_propagation();
                        s.graphics_menu.row = ROW_FINISH;
                        s.update_graphics(w, cx, |gfx| gfx.raw_picture = raw);
                    }),
                ),
            );
        }
        let fitted = self.anamorphic();
        let mut lens = line(ROW_LENS, "Lens");
        for (i, (label, on)) in [("Spherical", false), ("Anamorphic", true)]
            .into_iter()
            .enumerate()
        {
            lens = lens.child(option(("gfx-lens", i), label, fitted == on).on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, _, w, cx| {
                    cx.stop_propagation();
                    s.graphics_menu.row = ROW_LENS;
                    s.fit_lens(on, w, cx);
                }),
            ));
        }
        // Two empty columns keep both choices under the first two levels.
        let meter = meter.child(div().flex_1()).child(div().flex_1());
        let motion = motion.child(div().flex_1()).child(div().flex_1());
        let finish = finish.child(div().flex_1()).child(div().flex_1());
        let lens = lens.child(div().flex_1()).child(div().flex_1());

        let reset = div()
            .id("gfx-reset")
            .cursor_pointer()
            .hover(|s| s.opacity(0.8))
            .child(line(ROW_RESET, "Reset to High"))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, w, cx| {
                    cx.stop_propagation();
                    s.graphics_menu.row = ROW_RESET;
                    s.update_graphics(w, cx, |gfx| *gfx = Graphics::default());
                }),
            );

        // One line explains whichever row is current.
        let explain = match chosen {
            ROW_PRESET => match g.preset() {
                Some(Preset::Performance) => "The fastest frames. Keys 1–4 pick a profile.",
                Some(Preset::Balanced) => "Speed and detail together. Keys 1–4 pick a profile.",
                Some(Preset::High) => "Full detail. Keys 1–4 pick a profile.",
                Some(Preset::Ultra) => {
                    "The sharpest picture, for fast Macs. Keys 1–4 pick a profile."
                }
                None => "Your own mix. Keys 1–4 pick a profile.",
            },
            ROW_SCALE => "The size of the 3D view. Text stays sharp.",
            ROW_REFLECTIONS => "Polished floors, mirrors and water.",
            ROW_SHADOWS => "Shadows from people and scenery.",
            ROW_FRAME_TIME => "Frame rate and render size in the corner during play.",
            ROW_MOTION => "Reduced keeps the view level when you walk, land and breathe.",
            ROW_FINISH => "Night colours, bloom and colour fringes over the plain picture.",
            ROW_LENS => "Anamorphic is cinema glass: a sharp middle, soft sides and oval lights.",
            _ => "Puts every setting back to High.",
        };
        let content = div()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .mb(px(12.))
                    .child(title("Graphics", 34.))
                    .child(link("Esc", "escape", "Close")),
            )
            .child(presets)
            .child(scale)
            .child(reflections)
            .child(shadows)
            .child(meter)
            .child(motion)
            .child(finish)
            .child(lens)
            .child(reset)
            .child(
                div()
                    .flex()
                    .justify_between()
                    .mt(px(14.))
                    .child(small(explain))
                    .child(small(self.graphics_target()).text_color(rgb(DIM))),
            )
            .when_some(self.graphics_menu.notice.clone(), |c, notice| {
                c.child(caption(notice).mt(px(8.)))
            });
        Some(hud::page([width, height], 660. * s, content).on_mouse_down(
            MouseButton::Left,
            cx.listener(|s, _, w, cx| {
                cx.stop_propagation();
                s.close_graphics(w, cx);
            }),
        ))
    }
}
