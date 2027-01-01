//! GPUI drives events and frame pacing. The game is independent of GPUI and
//! model I/O, so snapshots, replay tests and live play share one simulation.
mod book;
#[cfg(feature = "ui-checks")]
mod cadence;
mod compose;
mod graphics;
mod invitation;
use crate::{
    bridge::Company,
    data::{MISSIONS, Resources},
    game::{Channel, Game, Input, Mode},
    graphics::{FrameGovernor, FrameMeter, Graphics, PrefsStore},
    hud,
    journal::{Journal, runs_dir},
    present::{Display, DrawOutcome, Pointer, SceneStamp},
};
use anyhow::{Context as _, Result};
use gpui::{
    App, Bounds, Context, FocusHandle, KeyDownEvent, KeyUpEvent, Keystroke, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, TitlebarOptions, Window, WindowBounds,
    WindowOptions, div, prelude::*, px, rgb, size,
};
use std::{cell::RefCell, collections::BTreeSet, path::PathBuf, rc::Rc, time::Instant};

const LEFT_MOUSE: &str = "mouse-left";

pub struct Launch {
    pub frame: bool,
    pub sandbox: bool,
    pub res: Resources,
    pub seed: u32,
    pub offline: bool,
    pub models: crate::bridge::Models,
    pub portable: bool,
    pub smoke: Option<PathBuf>,
    pub size: [u32; 2],
    pub prefs: PrefsStore,
}

pub struct Host {
    game: Option<Game>,
    display: Option<Display>,
    company: Company,
    allow_providers: bool,
    /// The highlighted row while the agent picker is open.
    choosing_provider: Option<usize>,
    pause_row: usize,
    audio: crate::audio::Audio,
    focus: FocusHandle,
    pointer: Pointer,
    held: BTreeSet<String>,
    draft: compose::Draft,
    book: book::Browser,
    graphics: Graphics,
    prefs: PrefsStore,
    career: crate::mastery::Career,
    graphics_menu: graphics::Menu,
    frame_meter: FrameMeter,
    governor: Option<FrameGovernor>,
    governor_last: Instant,
    restore: bool,
    last: Instant,
    scene_generation: u64,
    paced: bool,
    failure: Option<String>,
    config: Launch,
}
impl Host {
    fn new(config: Launch, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        cx.on_blur(&focus, window, |state, _, cx| {
            state.release();
            state.restore = false;
            cx.notify();
        })
        .detach();
        cx.observe_window_activation(window, |state, window, cx| {
            if !window.is_window_active() {
                state.audio.silence();
                state.release();
                state.restore = false;
                state.frame_meter.note_discontinuity();
            }
            state.last = Instant::now();
            cx.notify();
        })
        .detach();
        let prefs = config.prefs.clone();
        let career = crate::mastery::Career::open(match &prefs {
            PrefsStore::File(path) if config.smoke.is_none() => {
                Some(path.with_file_name("Mastery.json"))
            }
            _ => None,
        });
        let loaded = prefs.load();
        let graphics = loaded.graphics;
        let display = Display::new(&config.res, config.portable, graphics, window, cx);
        let failure = display.as_ref().err().map(|e| format!("{e:#}"));
        let seed = config.seed;
        let company = Company::new(&config.res, config.offline).with_models(config.models);
        let mut host = Self {
            game: None,
            display: display.ok(),
            company,
            allow_providers: !config.offline,
            choosing_provider: None,
            pause_row: 0,
            audio: crate::audio::Audio::new(),
            focus,
            pointer: Pointer::default(),
            held: BTreeSet::new(),
            draft: compose::Draft::default(),
            book: book::Browser::default(),
            graphics,
            prefs,
            career,
            graphics_menu: graphics::Menu::with_notice(loaded.warning),
            frame_meter: FrameMeter::new(),
            governor: std::env::var("VOWS_ADAPTIVE_FPS")
                .ok()
                .and_then(|s| s.trim().parse::<f32>().ok())
                .filter(|fps| fps.is_finite() && *fps >= 15.0)
                .map(|fps| FrameGovernor::new(graphics, 1000.0 / fps.clamp(20.0, 120.0))),
            governor_last: Instant::now(),
            restore: false,
            last: Instant::now(),
            scene_generation: 0,
            paced: config.smoke.is_none(),
            failure,
            config,
        };
        host.restart(seed);
        host
    }
    fn restart(&mut self, seed: u32) {
        self.choosing_provider = None;
        self.audio.reset();
        self.release();
        self.company.stop();
        self.game.take();
        if let Some(d) = &mut self.display {
            d.clear_album = true;
        }
        self.draft.clear();
        self.book.open = false;
        self.graphics_menu.open = false;
        self.frame_meter.note_discontinuity();
        self.restore = false;
        self.last = Instant::now();
        self.scene_generation = self.scene_generation.wrapping_add(1);
        let game = Game::new(seed).or_else(|err| {
            if seed == 42 {
                return Err(err);
            }
            eprintln!("{err}, falling back to seed 42.");
            Game::new(42)
        });
        match game {
            Ok(mut g) => {
                g.dives.loadout = crate::mastery::Loadout::from_career(&self.career);
                if self.config.sandbox {
                    g.select_sandbox();
                } else if self.config.frame {
                    g.select_planting();
                }
                g.automatic = !self.config.offline;
                self.game = Some(g);
            }
            Err(e) => self.failure = Some(format!("The hotel could not be prepared. {e:#}")),
        }
    }
    fn begin(g: &mut Game, config: &Launch) {
        if !g.started {
            let root = config
                .smoke
                .as_ref()
                .map_or_else(runs_dir, |s| s.join("runs"));
            match Journal::create(&root, g, (!config.offline).then_some(config.models)) {
                Ok(j) => {
                    g.journal = Some(j);
                    g.record(
                        "Reception",
                        &format!("Starting {} · seed {}", g.title(), g.dream.seed),
                    );
                    g.save_frame();
                }
                Err(e) => g.saving_failed(e),
            }
        }
        g.start();
    }
    fn release(&mut self) {
        self.pointer.release();
        self.held.clear();
        if let Some(g) = &mut self.game {
            g.release_trigger();
            g.input = Input::default();
        }
    }
    fn capture(&mut self, window: &Window) {
        if self.config.smoke.is_none() && window.is_window_active() {
            self.pointer.grab();
        }
    }
    fn prompt(&mut self, mode: Mode) {
        if matches!(mode, Mode::Paused | Mode::Notes(_)) {
            self.frame_meter.note_discontinuity();
        }
        self.pause_row = 0;
        self.restore = self.pointer.captured;
        self.release();
        self.draft = compose::Draft::for_mode(mode);
        self.book.open = false;
        let g = self.game.as_mut().unwrap();
        g.mode(mode);
        if mode == Mode::Chat(Channel::Architect) && self.config.smoke.is_none() {
            self.company.prewarm_architect(g);
        }
    }
    fn resume(&mut self, window: &Window) {
        self.book.open = false;
        let g = self.game.as_mut().unwrap();
        let was_paused = matches!(g.mode, Mode::Paused | Mode::Notes(_));
        g.mode(Mode::Play);
        if was_paused {
            self.frame_meter.note_discontinuity();
            self.last = Instant::now();
        }
        if self.restore {
            self.capture(window);
        }
        self.restore = false;
    }
    fn click(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.graphics_menu.open {
            self.close_graphics(window, cx);
            return;
        }
        if self.choosing_provider.take().is_some() {
            cx.notify();
            return;
        }
        if self.book.open {
            return;
        }
        if self.writing() {
            self.draft.click(e);
            window.notify_text_input_changed(&self.focus);
            cx.notify();
            return;
        }
        if self.pointer.captured
            && !e.first_mouse
            && let Some(g) = &self.game
            && g.mode == Mode::Play
            && g.started
            && g.r.outcome == 0
            && g.trigger_ready()
        {
            self.trigger_down(LEFT_MOUSE);
            cx.notify();
            return;
        }
        self.click_start(window, cx)
    }
    fn click_start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(g) = &mut self.game
            && matches!(g.mode, Mode::Play | Mode::Paused)
            && g.r.outcome == 0
        {
            if !g.started && !g.ready_to_start() {
                cx.notify();
                return;
            }
            let was_stopped = !g.started || g.mode == Mode::Paused;
            Self::begin(g, &self.config);
            if was_stopped {
                self.last = Instant::now();
            }
            self.restore = false;
            self.capture(window);
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }
    fn motion(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.writing() && self.draft.drag(e) {
            window.notify_text_input_changed(&self.focus);
            cx.notify();
            return;
        }
        if let Some((dx, dy)) = self.pointer.delta(e)
            && let Some(g) = &mut self.game
        {
            g.look(dx, dy);
            let tick_pending = self.paced
                && self.pointer.captured
                && self.display.as_ref().is_some_and(Display::waiting_for_tick);
            if (dx != 0. || dy != 0.) && !tick_pending {
                cx.notify();
            }
        }
    }
    // Both bindings pull one trigger. Releasing either while the other is
    // down must neither interrupt a burst nor produce another press.
    fn trigger_held(&self) -> bool {
        self.held.contains("v") || self.held.contains(LEFT_MOUSE)
    }
    fn trigger_down(&mut self, button: &'static str) {
        let first = !self.trigger_held();
        self.held.insert(button.into());
        if first && let Some(g) = &mut self.game {
            g.press_trigger();
        }
    }
    fn button_up(&mut self, button: &str) {
        if self.held.remove(button)
            && matches!(button, "v" | LEFT_MOUSE)
            && !self.trigger_held()
            && let Some(g) = &mut self.game
        {
            g.release_trigger();
        }
    }
    fn mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.button_up(LEFT_MOUSE);
    }
    fn key_up(&mut self, e: &KeyUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.button_up(&e.keystroke.key.to_lowercase());
    }
    fn key_down(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = e.keystroke.key.to_lowercase();
        let k = key.as_str();
        let command = e.keystroke.modifiers.platform || e.keystroke.modifiers.control;
        if command && matches!(k, "q" | "w") {
            self.release();
            self.company.stop();
            window.remove_window();
            return;
        }
        if self.check_kick(window) {
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if self.graphics_key(e, window, cx) {
            cx.stop_propagation();
            return;
        }
        if !command && !e.is_held && self.provider_key(k) {
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if !command && !e.is_held && self.select_key(k) {
            cx.stop_propagation();
            cx.notify();
            return;
        }
        // Choosing a pause row stands in for the shortcut printed on it.
        let mut k = k;
        if !command
            && self
                .game
                .as_ref()
                .is_some_and(|g| g.mode == Mode::Paused && g.r.outcome == 0)
        {
            let count = hud::PAUSE_KEYS.len();
            let step = match k {
                "up" => count - 1,
                "tab" if e.keystroke.modifiers.shift => count - 1,
                "down" | "tab" => 1,
                _ => 0,
            };
            if step > 0 {
                self.pause_row = (self.pause_row + step) % count;
                cx.stop_propagation();
                cx.notify();
                return;
            }
            if !e.is_held && matches!(k, "enter" | "return" | "space") {
                k = hud::PAUSE_KEYS[self.pause_row];
                cx.stop_propagation();
                if k == "g" {
                    self.open_graphics(window, cx);
                    return;
                }
            }
        }
        let enter = matches!(k, "enter" | "return");
        let Some(g) = &mut self.game else {
            return;
        };
        if k == "f"
            && !e.is_held
            && !command
            && (g.mode == Mode::Paused || g.r.outcome != 0 || (!g.started && !self.config.frame))
        {
            self.config.frame = true;
            let seed = g.dream.seed;
            self.restart(seed);
            cx.notify();
            return;
        }
        if g.r.outcome != 0 || (g.mode == Mode::Paused && k == "r") {
            if (enter || k == "r") && !e.is_held {
                let count = MISSIONS.len() as u32;
                let index = (g.dream.index as u32 + 1) % count;
                let seed = crate::fresh_seed() / count * count;
                self.config.frame = false;
                self.restart(seed + index);
                cx.notify();
            }
            return;
        }
        if let Mode::Chat(who) = g.mode {
            if who == Channel::Architect
                && (self.book.open || (k == "tab" && !command && self.draft.text().is_empty()))
            {
                if !e.is_held && !command {
                    self.browse_key(k, window, cx);
                }
                cx.stop_propagation();
                return;
            }
            match k {
                "escape" => {
                    self.resume(window);
                    cx.notify();
                }
                "enter" | "return" if !e.is_held => {
                    let Some(request) = self.draft.take() else {
                        cx.stop_propagation();
                        return;
                    };
                    self.resume(window);
                    let text = request.trim();
                    if !text.is_empty() {
                        self.company
                            .ask(self.game.as_mut().unwrap(), who, text, false);
                    }
                    cx.notify();
                }
                "enter" | "return" | "tab" => {}
                _ if self.draft.shortcut(e, cx) => {
                    window.notify_text_input_changed(&self.focus);
                    cx.notify();
                }
                _ => return, // the focused platform text handler owns printable keys
            }
            cx.stop_propagation();
            return;
        }
        if e.is_held || command {
            return;
        }
        if k == "m" {
            g.say(
                if self.audio.toggle() {
                    "Sound off"
                } else {
                    "Sound on"
                },
                1.5,
            );
            cx.notify();
            return;
        }
        if let Mode::Notes(choice) = g.mode {
            if matches!(k, "left" | "right") {
                g.dialogue.browse(if k == "left" { -1 } else { 1 });
                cx.notify();
                return;
            }
            if g.dialogue.page > 0 {
                if k == "escape" {
                    g.dialogue.page = 0;
                    cx.notify();
                } else if k == "n" {
                    self.resume(window);
                    cx.notify();
                }
                return;
            }
            if g.frame.is_some() || g.set.memory.is_some() {
                if matches!(k, "n" | "escape") {
                    self.resume(window);
                    cx.notify();
                }
                return;
            }
            let mut changed = false;
            if let Ok(i @ 1..=4) = k.parse::<usize>() {
                g.mode = Mode::Notes(Some(i + 1));
                changed = true;
            }
            if let Some(i) = choice
                && enter
                && g.time() >= g.guess_at
            {
                g.answer(i);
                if g.r.outcome == 1 {
                    g.complete_story(&mut self.career);
                }
                if g.r.outcome == 0 {
                    self.resume(window);
                } else {
                    self.restore = false;
                    self.release();
                    self.company.stop();
                }
                changed = true;
            } else if matches!(k, "n" | "escape") {
                self.resume(window);
                changed = true;
            }
            if changed {
                cx.notify();
            }
            return;
        }
        if k == "escape" {
            if g.mode == Mode::Play && g.lower_optics() {
                cx.notify();
            } else if g.mode == Mode::Paused {
                self.resume(window);
                cx.notify();
            } else if g.started {
                self.prompt(Mode::Paused);
                cx.notify();
            }
            return;
        }
        if g.mode == Mode::Paused {
            return;
        }
        if !g.started {
            if !enter
                && !matches!(
                    k,
                    "w" | "a" | "s" | "d" | "up" | "down" | "space" | "tab" | "e" | "n"
                )
            {
                return;
            }
            self.click_start(window, cx);
            if enter || !self.game.as_ref().is_some_and(|g| g.started) {
                cx.stop_propagation();
                return;
            }
        }
        let Some(g) = &mut self.game else { return };
        cx.stop_propagation();
        let mut changed = true;
        match k {
            "n" => self.prompt(Mode::Notes(None)),
            "tab" => self.prompt(Mode::Chat(Channel::Architect)),
            "l" => book::cycle_lens(g),
            "f" if g.excursion.is_some() && (g.frame.is_some() || g.can_dive()) => {
                g.say("Press E to return before changing layers.", 2.);
            }
            "f" | "r" if g.frame.is_some() || g.can_dive() => {
                let result = if k == "f" { g.enter_dream() } else { g.wake() };
                if let Err(e) = result {
                    g.say(e.to_string(), 3.);
                } else {
                    self.held.clear();
                    g.release_trigger();
                    self.frame_meter.note_discontinuity();
                    self.last = Instant::now();
                }
            }
            "q" => {
                if g.operate() && g.excursion.is_none() {
                    self.held.remove("v");
                    self.held.remove(LEFT_MOUSE);
                    g.release_trigger();
                }
            }
            "e" => {
                if g.use_lens_control() {
                    cx.notify();
                    return;
                }
                if g.return_inside() {
                    self.held.clear();
                    g.release_trigger();
                    cx.notify();
                    return;
                }
                if g.use_fixture() {
                    cx.notify();
                    return;
                }
                match g.talk_target() {
                    Ok(i) => self.prompt(Mode::Chat(Channel::Guest(i))),
                    Err(msg) => g.say(msg, 2.),
                }
            }
            "z" | "y" => {
                if let Err(e) = g.replay_edit(k == "y", true) {
                    g.say(e.to_string(), 2.);
                }
            }
            "x" => {
                self.held.remove("v");
                self.held.remove(LEFT_MOUSE);
                g.release_trigger();
                g.toggle_item();
            }
            "v" if g.trigger_ready() => self.trigger_down("v"),
            "space" => g.jump(),
            "w" | "a" | "s" | "d" | "c" | "up" | "down" | "left" | "right" => {
                self.held.insert(key);
            }
            _ => changed = false,
        }
        if changed {
            cx.notify();
        }
    }
    fn controls(&mut self, sprint: bool) {
        if let Some(g) = &mut self.game
            && g.mode == Mode::Play
        {
            let key = |k: &str| self.held.contains(k) as i32 as f32;
            g.input = Input {
                forward: key("w") + key("up") - key("s") - key("down"),
                right: key("d") - key("a"),
                turn: key("left") - key("right"),
                crouch: self.held.contains("c"),
                sprint,
            };
        }
    }
    // Input actions can break a dream between fixed steps. Resolve the
    // return before dispatching an end screen or interpreting the next key.
    fn check_kick(&mut self, window: &Window) -> bool {
        let Some(g) = self.game.as_mut() else {
            return false;
        };
        if g.set.memory.is_none() || g.r.outcome == 0 {
            return false;
        }
        g.kick_if_needed();
        self.finish_kick(window);
        true
    }
    fn finish_kick(&mut self, window: &Window) {
        self.held.clear();
        self.draft.clear();
        self.frame_meter.note_discontinuity();
        self.last = Instant::now();
        self.resume(window);
    }
    fn update(&mut self, window: &Window) {
        if self.check_kick(window) {
            return;
        }
        let now = Instant::now();
        let delta = now.duration_since(self.last).as_secs_f64().min(0.08);
        self.last = now;
        self.controls(window.modifiers().shift);
        let Some(g) = &mut self.game else {
            return;
        };
        if self.config.smoke.is_some() || !window.is_window_active() || g.r.outcome != 0 {
            self.audio.silence();
            return;
        }
        g.steady = self.graphics.steady_camera;
        let outdoors = g.excursion.is_some();
        let epoch = g.dives.epoch;
        if !matches!(g.mode, Mode::Paused | Mode::Notes(_)) {
            self.company.poll(g);
        }
        g.advance(delta);
        g.kick_if_needed();
        if outdoors != g.excursion.is_some() || epoch != g.dives.epoch {
            self.held.clear();
            g.release_trigger();
            g.input = Input::default();
        }
        self.audio.tick(g);
        if g.r.outcome == 1 {
            g.complete_story(&mut self.career);
        }
        if epoch != g.dives.epoch {
            self.finish_kick(window);
        } else if g.r.outcome != 0 {
            self.release();
            self.company.stop();
        } else if matches!(g.mode, Mode::Chat(Channel::Guest(i)) if !g.alive(i) || g.people[i].frozen())
        {
            self.resume(window);
        }
    }
}
impl Render for Host {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.update(window);
        let width = f32::from(window.viewport_size().width);
        let height = f32::from(window.viewport_size().height);
        let editor = self.composer(width, height, cx);
        let invitation = self.invitation(width, height, cx);
        let meter = self.frame_time_overlay();
        let pause = (!self.graphics_menu.open).then(|| hud::Pause {
            row: self.pause_row,
            graphics: format!(
                "{}, {}%",
                self.graphics.profile_label(),
                self.graphics.render_scale_percent
            ),
        });
        let mut root = div()
            .relative()
            .size_full()
            .overflow_hidden()
            .track_focus(&self.focus)
            .on_action(cx.listener(|s, action: &hud::CancelEdit, _, cx| {
                if let Some(g) = &mut s.game
                    && g.mode == Mode::Chat(Channel::Architect)
                {
                    s.company.cancel(g, action.0);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|s, action: &hud::Press, window, cx| {
                let keystroke = Keystroke::parse(action.0).expect("menu shortcut");
                let event = KeyDownEvent {
                    keystroke,
                    is_held: false,
                    prefer_character_input: false,
                };
                s.key_down(&event, window, cx);
            }))
            .on_key_down(cx.listener(Self::key_down))
            .on_key_up(cx.listener(Self::key_up))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_up));
        let mut scene = None;
        if self.failure.is_none()
            && let (Some(g), Some(display)) = (&mut self.game, &mut self.display)
        {
            if let Err(e) = display.develop(g, window) {
                g.record("Printing failed", &e.to_string());
            }
            let live = g.started
                && g.r.outcome == 0
                && !matches!(g.mode, Mode::Paused | Mode::Notes(_))
                && !self.graphics_menu.open;
            let paced = self.paced;
            let show_invitation = invitation.is_some();
            let cam = g.player_camera();
            let stamp = SceneStamp {
                generation: self.scene_generation,
                step_no: g.step_no,
                ui_time: g.ui_time().to_bits(),
                started: g.started,
                invitation: show_invitation,
                outcome: g.r.outcome,
                depth: g.scene_id() as u8,
                revision: g.hotel.revision,
                layout: g.hotel.layout,
                camera: [
                    cam.p.x.to_bits(),
                    cam.p.y.to_bits(),
                    cam.eye.to_bits(),
                    cam.pitch.to_bits(),
                    cam.yaw.to_bits(),
                    cam.roll.to_bits(),
                ],
                size: display.target_size(window),
            };
            let draw_start = Instant::now();
            match display.draw(window, paced, live, stamp, || {
                let mut view = g.view();
                if show_invitation {
                    invitation::frame(g, &mut view, width / height.max(1.));
                } else {
                    view.camera = cam;
                }
                view
            }) {
                Ok((room, outcome)) => {
                    // The hidden cadence replay drives its own simulated display link.
                    let running =
                        live && (window.is_window_active() || self.config.smoke.is_some());
                    if paced && display.schedule_tick(outcome, running) {
                        cx.on_next_frame(window, |host, _, cx| {
                            if let Some(display) = &mut host.display {
                                display.begin_tick();
                            }
                            cx.notify();
                        });
                    }
                    if outcome == DrawOutcome::Presented {
                        let draw_end = Instant::now();
                        let draw_ms = draw_end.duration_since(draw_start).as_secs_f32() * 1000.;
                        self.frame_meter.record(draw_end, draw_ms, running);
                        let gov_dt = draw_end
                            .saturating_duration_since(self.governor_last)
                            .as_secs_f32();
                        self.governor_last = draw_end;
                        if let Some(gov) = &mut self.governor
                            && let Some(adapted) = gov.update(self.frame_meter.snapshot(), gov_dt)
                        {
                            display.set_graphics(adapted);
                            self.frame_meter.reset_cadence();
                        }
                    }
                    let base = invitation.unwrap_or_else(|| {
                        hud::overlay(
                            g,
                            [width, height],
                            hud::Chrome {
                                captured: self.pointer.captured,
                                editor,
                                pause,
                                meter,
                            },
                            &display.album,
                            &self.company,
                        )
                    });
                    scene = Some((room, base));
                }
                Err(e) => self.failure = Some(format!("Rendering failed. {e:#}")),
            }
        }
        if let Some((room, base)) = scene {
            let modal = self.graphics_modal(width, height, cx);
            root = root.child(room).child(
                div()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::click))
                    .on_mouse_move(cx.listener(Self::motion))
                    .child(base)
                    .when_some(modal, |layer, m| layer.child(m)),
            );
        } else if let Some(error) = &self.failure {
            root = root
                .bg(rgb(hud::SHADOW))
                .font_family(hud::SANS)
                .text_color(rgb(hud::CREAM))
                .pl(px(hud::margin(width, height)))
                .pt(px((height * 0.18).clamp(48., 180.)))
                .flex()
                .flex_col()
                .gap(px(14.))
                .child(hud::title(crate::GAME_TITLE, 34.))
                .child(
                    hud::small(error.clone())
                        .text_color(rgb(hud::WARN))
                        .max_w(px(580.)),
                );
        } else {
            root = root
                .bg(rgb(hud::SHADOW))
                .flex()
                .items_center()
                .justify_center()
                .child(hud::title(crate::GAME_TITLE, 30.).opacity(0.86));
        }
        root
    }
}

pub fn launch(config: Launch) -> Result<()> {
    let smoke = config.smoke.is_some();
    let result = Rc::new(RefCell::new(None::<Result<()>>));
    let output = result.clone();
    let app = gpui_platform::application().with_quit_mode(gpui::QuitMode::LastWindowClosed);
    #[cfg(target_os = "macos")]
    let app = if smoke {
        app.with_windowing(gpui::WindowingRequest::Headless)
    } else {
        app
    };
    app.run(move |cx: &mut App| {
        let bounds = Bounds::centered(
            None,
            size(px(config.size[0] as f32), px(config.size[1] as f32)),
            cx,
        );
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(750.), px(500.))),
            focus: !smoke,
            show: !smoke,
            titlebar: Some(TitlebarOptions {
                title: Some(crate::GAME_TITLE.into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let opening = cx.open_window(options, move |window, cx| {
            cx.new(|cx| Host::new(config, window, cx))
        });
        cx.spawn(
            async move |cx| match opening.await.context("Opening GPUI window") {
                Ok(handle) if smoke => {
                    #[cfg(feature = "ui-checks")]
                    let checked = cx.update(|cx| smoke_test(handle, cx));
                    #[cfg(not(feature = "ui-checks"))]
                    let checked: Result<()> =
                        Err(anyhow::anyhow!("Build with --features ui-checks"));
                    // The macOS event loop can terminate the process on quit
                    // before launch() returns its Result. Fail the check here.
                    if let Err(error) = checked {
                        eprintln!("GPUI smoke failed: {error:#}");
                        std::process::exit(1);
                    }
                    *output.borrow_mut() = Some(Ok(()));
                    cx.update(|cx| {
                        let _ = handle.update(cx, |s, w, _| {
                            s.release();
                            s.company.stop();
                            w.remove_window();
                        });
                        cx.quit();
                    });
                }
                Ok(_) => {
                    *output.borrow_mut() = Some(Ok(()));
                    cx.update(|cx| cx.activate(true));
                }
                Err(e) => {
                    *output.borrow_mut() = Some(Err(e));
                    cx.update(|cx| cx.quit());
                }
            },
        )
        .detach();
    });
    result
        .borrow_mut()
        .take()
        .context("GPUI quit before opening a window")?
}

#[cfg(feature = "ui-checks")]
fn smoke_test(handle: gpui::WindowHandle<Host>, cx: &mut App) -> Result<()> {
    use anyhow::ensure;
    use gpui::{AnyWindowHandle, PlatformInput};
    let any: AnyWindowHandle = handle.into();
    let redraw = |cx: &mut App| -> Result<()> {
        any.update(cx, |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        })?;
        if let Some(error) = &handle.read(cx)?.failure {
            anyhow::bail!("{error}");
        }
        Ok(())
    };
    let key = |cx: &mut App, key: &str| -> Result<()> {
        let stroke = Keystroke {
            key: key.into(),
            key_char: (key.len() == 1).then(|| key.into()),
            ..Default::default()
        };
        any.update(cx, |_, w, cx| {
            w.dispatch_keystroke(stroke.clone(), cx);
            w.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke: stroke }), cx);
        })?;
        Ok(())
    };
    let save = |cx: &mut App, name: &str| -> Result<()> {
        let host = handle.read(cx)?;
        if host.display.as_ref().unwrap().native() {
            return Ok(());
        }
        let path = host
            .config
            .smoke
            .as_ref()
            .unwrap()
            .join(format!("{name}.png"));
        let width = host.config.size[0];
        let frame = any.update(cx, |_, w, _| w.render_to_image())??;
        if name == "hud" {
            let scale = frame.width() as f32 / width as f32;
            let lit = (34..64)
                .flat_map(|y| (40..106).map(move |x| (x, y)))
                .filter(|&(x, y)| {
                    let c = frame.get_pixel((x as f32 * scale) as u32, (y as f32 * scale) as u32);
                    c[0] > 185 && c[1] > 165 && c[2] > 160
                })
                .count();
            ensure!(lit > 18, "No clock glyphs in the GPUI HUD");
        }
        frame.save(&path)?;
        println!("GPUI composite {}", path.display());
        Ok(())
    };
    redraw(cx)?;
    redraw(cx)?;
    if let Ok(hz) = std::env::var("VOWS_TEST_HZ") {
        return cadence::measure(
            handle,
            cx,
            hz.parse()?,
            |cx| {
                any.update(cx, |_, window, cx| window.simulate_next_frame(cx))?;
                Ok(())
            },
            redraw,
        );
    }
    save(cx, "invitation")?;
    // Exercise the graphics menu on the title screen without touching user
    // preferences or starting the clock.
    {
        let host = handle.read(cx)?;
        ensure!(
            !host.prefs.is_persistent()
                && host.graphics == Graphics::default()
                && host.display.as_ref().unwrap().applied_quality() == (2, 2),
            "Smoke run must start isolated at default High graphics"
        );
    }
    let full_size = handle.read(cx)?.display.as_ref().unwrap().render_size();
    key(cx, "g")?;
    redraw(cx)?;
    ensure!(
        handle.read(cx)?.graphics_menu.open && !handle.read(cx)?.game.as_ref().unwrap().started,
        "G did not open Graphics on the title screen"
    );
    save(cx, "graphics-title")?;
    key(cx, "1")?;
    redraw(cx)?;
    let perf_size = {
        let host = handle.read(cx)?;
        let display = host.display.as_ref().unwrap();
        let size = display.render_size();
        let full_ratio = full_size[0] as f32 / full_size[1] as f32;
        let perf_ratio = size[0] as f32 / size[1] as f32;
        ensure!(
            host.graphics.render_scale_percent == 60
                && display.applied_quality() == (0, 0)
                && size[0] < full_size[0]
                && size[1] < full_size[1]
                && (full_ratio - perf_ratio).abs() < 0.02,
            "Performance preset did not scale render target cleanly: {size:?} vs {full_size:?}"
        );
        size
    };
    key(cx, "down")?;
    key(cx, "right")?;
    redraw(cx)?;
    ensure!(
        handle.read(cx)?.graphics.render_scale_percent == 65
            && handle.read(cx)?.graphics.profile_label() == "Custom"
            && handle.read(cx)?.display.as_ref().unwrap().render_size()[0] > perf_size[0],
        "Render scale step did not resize framebuffer"
    );
    key(cx, "down")?;
    key(cx, "right")?;
    key(cx, "down")?;
    key(cx, "right")?;
    redraw(cx)?;
    ensure!(
        handle.read(cx)?.display.as_ref().unwrap().applied_quality() == (1, 1),
        "Reflection and shadow levels did not reach renderer"
    );
    key(cx, "down")?;
    key(cx, "space")?;
    redraw(cx)?;
    ensure!(
        handle.read(cx)?.graphics.show_frame_time,
        "Frame-time overlay did not toggle on"
    );
    ensure!(
        handle.read(cx)?.frame_time_overlay().is_none(),
        "Meter obscured the graphics dialog"
    );
    save(cx, "graphics-custom")?;
    // The lens shows at once behind the menu, and the player overrules a dream's own.
    let drawn = handle.read(cx)?.display.as_ref().unwrap().frames;
    for k in ["down", "down", "down", "space"] {
        key(cx, k)?;
    }
    redraw(cx)?;
    ensure!(
        handle.read(cx)?.graphics.anamorphic
            && handle.read(cx)?.display.as_ref().unwrap().frames > drawn,
        "The Lens row did not change the picture"
    );
    save(cx, "graphics-lens")?;
    handle.update(cx, |s, _, _| {
        s.graphics.anamorphic = false;
        s.game.as_mut().unwrap().mood.environment.lens.anamorphic = Some(1.);
    })?;
    redraw(cx)?;
    let drawn = handle.read(cx)?.display.as_ref().unwrap().frames;
    key(cx, "left")?;
    redraw(cx)?;
    let lens = handle
        .read(cx)?
        .game
        .as_ref()
        .unwrap()
        .mood
        .environment
        .lens;
    ensure!(
        lens.anamorphic.is_none()
            && !handle.read(cx)?.graphics.anamorphic
            && handle.read(cx)?.display.as_ref().unwrap().frames > drawn,
        "The player could not take off the lens of a dream"
    );
    key(cx, "2")?;
    redraw(cx)?;
    ensure!(
        handle.read(cx)?.graphics.render_scale_percent == 75
            && handle.read(cx)?.graphics.show_frame_time,
        "Balanced preset should preserve frame-time overlay toggle"
    );
    // Gameplay, contract and provider keys must not leak while Graphics is open.
    for leaked in ["w", "f", "p"] {
        key(cx, leaked)?;
    }
    ensure!(
        handle.read(cx)?.graphics_menu.open
            && handle.read(cx)?.choosing_provider.is_none()
            && handle.read(cx)?.held.is_empty()
            && !handle.read(cx)?.game.as_ref().unwrap().started
            && handle.read(cx)?.game.as_ref().unwrap().frame.is_none(),
        "Keys leaked through the open Graphics menu"
    );
    key(cx, "up")?;
    key(cx, "enter")?;
    redraw(cx)?;
    ensure!(
        handle.read(cx)?.graphics == Graphics::default()
            && handle.read(cx)?.display.as_ref().unwrap().applied_quality() == (2, 2)
            && handle.read(cx)?.display.as_ref().unwrap().render_size() == full_size,
        "Reset did not restore full High graphics and framebuffer size"
    );
    key(cx, "escape")?;
    redraw(cx)?;
    ensure!(
        !handle.read(cx)?.graphics_menu.open && !handle.read(cx)?.game.as_ref().unwrap().started,
        "Escape did not close Graphics back to title"
    );
    key(cx, "f3")?;
    ensure!(
        handle.read(cx)?.graphics_menu.open,
        "F3 did not open Graphics"
    );
    key(cx, "f3")?;
    ensure!(
        !handle.read(cx)?.graphics_menu.open,
        "F3 did not close Graphics"
    );
    let cmd_comma = Keystroke {
        key: ",".into(),
        key_char: Some(",".into()),
        modifiers: gpui::Modifiers {
            platform: true,
            ..Default::default()
        },
    };
    any.update(cx, |_, w, cx| {
        w.dispatch_keystroke(cmd_comma.clone(), cx);
    })?;
    ensure!(
        handle.read(cx)?.graphics_menu.open,
        "Cmd+, did not open Graphics"
    );
    any.update(cx, |_, w, cx| {
        w.dispatch_keystroke(cmd_comma, cx);
    })?;
    ensure!(
        !handle.read(cx)?.graphics_menu.open,
        "Cmd+, did not close Graphics"
    );
    // Exercise the picker before entry, while the scene and all providers
    // are dormant. Keep the entire playable smoke session local.
    handle.update(cx, |s, _, _| s.allow_providers = true)?;
    redraw(cx)?;
    save(cx, "agents-title")?;
    key(cx, "p")?;
    redraw(cx)?;
    save(cx, "agents")?;
    // Contract keys stay behind the picker. Arrows move only its own row.
    key(cx, "f")?;
    key(cx, "w")?;
    ensure!(
        handle.read(cx)?.choosing_provider.is_some()
            && !handle.read(cx)?.game.as_ref().unwrap().started
            && handle.read(cx)?.game.as_ref().unwrap().frame.is_none(),
        "Keys leaked through the open agent picker"
    );
    key(cx, "up")?;
    key(cx, "enter")?;
    ensure!(
        !handle.read(cx)?.config.offline && handle.read(cx)?.company.label().contains("Sonnet"),
        "Provider not selected"
    );
    key(cx, "p")?;
    key(cx, "5")?;
    ensure!(
        handle.read(cx)?.config.offline,
        "Failed to restore offline dialogue"
    );
    handle.update(cx, |s, _, _| s.allow_providers = false)?;
    // The supplied seed can open on any contract.
    key(cx, "1")?;
    key(cx, "right")?;
    redraw(cx)?;
    ensure!(
        handle.read(cx)?.game.as_ref().unwrap().dream.index == 1,
        "Contract selection"
    );
    save(cx, "negative-title")?;
    key(cx, "right")?;
    redraw(cx)?;
    save(cx, "radio-title")?;
    key(cx, "1")?;
    key(cx, "x")?;
    key(cx, "escape")?;
    redraw(cx)?;
    ensure!(
        !handle
            .read(cx)?
            .game
            .as_ref()
            .is_some_and(|g| g.started || g.mode != Mode::Play),
        "An unrelated shortcut started or paused the clock"
    );
    let press = |cx: &mut App, x: f32, y: f32| -> Result<()> {
        any.update(cx, |_, w, cx| {
            w.dispatch_event(
                PlatformInput::MouseDown(MouseDownEvent {
                    button: MouseButton::Left,
                    click_count: 1,
                    first_mouse: false,
                    position: gpui::point(px(x), px(y)),
                    modifiers: Default::default(),
                }),
                cx,
            );
        })?;
        Ok(())
    };
    let [width, height] = handle.read(cx)?.config.size.map(|s| s as f32);
    let scale = (width / 1240.).min(height / 802.).clamp(0.69, 1.28);
    // Click the top-right Graphics discovery pill on the title screen,
    // verify card clicks do not dismiss or start the game, and close on backdrop.
    press(cx, width - 64. * scale - 44., 42. * scale + 12.)?;
    redraw(cx)?;
    ensure!(
        handle.read(cx)?.graphics_menu.open && !handle.read(cx)?.game.as_ref().unwrap().started,
        "Mouse click on title Graphics pill did not open Graphics"
    );
    press(cx, 64. * scale + 10., height * 0.5)?;
    redraw(cx)?;
    ensure!(
        handle.read(cx)?.graphics_menu.open
            && handle.read(cx)?.graphics == Graphics::default()
            && !handle.read(cx)?.game.as_ref().unwrap().started,
        "Clicking inside Graphics card should keep it open without starting"
    );
    press(cx, 20., 20.)?;
    redraw(cx)?;
    ensure!(
        !handle.read(cx)?.graphics_menu.open && !handle.read(cx)?.game.as_ref().unwrap().started,
        "Backdrop click on title Graphics should close without starting"
    );
    // The agent picker has the same backdrop behaviour as Graphics.
    handle.update(cx, |s, _, _| s.allow_providers = true)?;
    key(cx, "p")?;
    redraw(cx)?;
    press(cx, 20., 20.)?;
    redraw(cx)?;
    ensure!(
        handle.read(cx)?.choosing_provider.is_none()
            && !handle.read(cx)?.game.as_ref().unwrap().started,
        "Backdrop click on the agent picker should close without starting"
    );
    handle.update(cx, |s, _, _| s.allow_providers = false)?;
    redraw(cx)?;
    press(cx, width * 0.50, height - 65. * scale)?;
    redraw(cx)?;
    let picked = handle.read(cx)?.game.as_ref().unwrap();
    ensure!(
        !picked.started && picked.dream.index == 2,
        "Mouse chose the wrong story or started it"
    );
    key(cx, "s")?;
    redraw(cx)?;
    ensure!(
        handle
            .read(cx)?
            .game
            .as_ref()
            .is_some_and(|g| !g.started && g.sandbox),
        "S did not select Sandbox"
    );
    key(cx, "3")?;
    redraw(cx)?;
    key(cx, "1")?;
    redraw(cx)?;
    press(cx, 200., 200.)?;
    ensure!(
        handle.read(cx)?.game.as_ref().unwrap().started,
        "Pointer input missed the GPUI overlay"
    );
    redraw(cx)?;
    save(cx, "hud")?;
    // Feed the same GPUI mouse path as the portable host without touching
    // the system cursor, then return to the original camera for the walk.
    handle.update(cx, |s, _, _| s.pointer.captured = true)?;
    let motion = |cx: &mut App, x: f32, y: f32| {
        any.update(cx, |_, w, cx| {
            w.dispatch_event(
                PlatformInput::MouseMove(MouseMoveEvent {
                    position: gpui::point(px(x), px(y)),
                    ..Default::default()
                }),
                cx,
            );
        })
    };
    motion(cx, 250., 235.)?;
    motion(cx, 270., 250.)?;
    ensure!(
        handle.read(cx)?.game.as_ref().unwrap().camera.yaw < -0.05,
        "Mouse look did not reach the camera"
    );
    motion(cx, 250., 235.)?;
    handle.update(cx, |s, _, _| s.release())?;
    key(cx, "space")?;
    handle.update(cx, |s, _, _| s.game.as_mut().unwrap().advance(0.25))?;
    ensure!(
        handle.read(cx)?.game.as_ref().unwrap().feet > 0.1,
        "Jump was ignored"
    );
    let hold_for = |cx: &mut App, letter: &str, seconds| -> Result<()> {
        let k = Keystroke {
            key: letter.into(),
            key_char: Some(letter.into()),
            ..Default::default()
        };
        any.update(cx, |_, w, cx| {
            w.dispatch_event(
                PlatformInput::KeyDown(KeyDownEvent {
                    keystroke: k.clone(),
                    is_held: false,
                    prefer_character_input: false,
                }),
                cx,
            );
        })?;
        handle.update(cx, |s, _, _| {
            s.controls(false);
            s.game.as_mut().unwrap().advance(seconds);
        })?;
        any.update(cx, |_, w, cx| {
            w.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke: k }), cx);
        })?;
        ensure!(
            handle.read(cx)?.held.is_empty(),
            "A movement key remained stuck after key-up"
        );
        Ok(())
    };
    hold_for(cx, "w", 0.6)?;
    hold_for(cx, "c", 0.36)?;
    ensure!(
        handle.read(cx)?.game.as_ref().unwrap().camera.eye < 1.1,
        "Duck was ignored"
    );
    handle.update(cx, |s, _, _| {
        s.controls(false);
        s.game.as_mut().unwrap().advance(0.36);
    })?;
    ensure!(
        handle.read(cx)?.game.as_ref().unwrap().camera.eye > 1.6,
        "Duck remained held"
    );
    ensure!(
        handle.read(cx)?.game.as_ref().unwrap().can_talk(0),
        "Movement did not reach Mira"
    );
    key(cx, "e")?;
    redraw(cx)?;
    ensure!(
        handle.read(cx)?.game.as_ref().unwrap().mode == Mode::Chat(Channel::Guest(0)),
        "E did not open dialogue"
    );
    // A real native text edit is delivered once and remains isolated from WASD.
    for c in ["h", "w", "i", "left", "backspace", "right"] {
        key(cx, c)?;
    }
    ensure!(
        handle.read(cx)?.draft.text() == "hi" && handle.read(cx)?.held.is_empty(),
        "Guest draft did not receive exactly one edit"
    );
    key(cx, "enter")?;
    redraw(cx)?;
    ensure!(
        handle
            .read(cx)?
            .game
            .as_ref()
            .unwrap()
            .speech
            .contains("Mira"),
        "No guest reply"
    );
    save(cx, "talk")?;
    key(cx, "tab")?;
    redraw(cx)?;
    ensure!(
        handle.read(cx)?.game.as_ref().unwrap().mode == Mode::Chat(Channel::Architect),
        "Tab did not open Architect"
    );
    save(cx, "empty-architect")?;
    key(cx, "tab")?;
    redraw(cx)?;
    ensure!(
        handle.read(cx)?.book.open,
        "Second Tab didn't open the dream book"
    );
    save(cx, "dream-book")?;
    key(cx, "right")?;
    redraw(cx)?;
    key(cx, "space")?;
    redraw(cx)?;
    ensure!(
        handle.read(cx)?.draft.text() == "Build a water loop" && !handle.read(cx)?.book.open,
        "Editing a card did not put its words in the prompt"
    );
    key(cx, "escape")?;
    key(cx, "tab")?;
    redraw(cx)?;
    key(cx, "tab")?;
    key(cx, "left")?;
    key(cx, "escape")?;
    redraw(cx)?;
    ensure!(
        handle.read(cx)?.writing(),
        "Backing out of the book lost the Architect prompt"
    );
    for c in "first dance".chars() {
        if c == ' ' {
            key(cx, "space")?;
        } else {
            key(cx, &c.to_string())?;
        }
    }
    redraw(cx)?;
    save(cx, "architect")?;
    key(cx, "enter")?;
    handle.update(cx, |s, _, _| {
        let g = s.game.as_mut().unwrap();
        for _ in 0..540 {
            g.tick();
        }
        g.camera.p = glam::vec2(0., 2.6);
        g.camera.pitch = -0.21;
    })?;
    redraw(cx)?;
    save(cx, "gpui-dance")?;
    ensure!(
        handle.read(cx)?.game.as_ref().unwrap().director.live(),
        "First dance was not performed"
    );
    key(cx, "tab")?;
    redraw(cx)?;
    for c in "after the dance slightly tear the bridal gown of mira".chars() {
        let k = c.to_string();
        key(cx, if c == ' ' { "space" } else { &k })?;
    }
    key(cx, "enter")?;
    redraw(cx)?;
    save(cx, "waiting")?;
    key(cx, "tab")?;
    redraw(cx)?;
    save(cx, "queue")?;
    key(cx, "escape")?;
    handle.update(cx, |s, _, _| -> Result<()> {
        let g = s.game.as_mut().unwrap();
        ensure!(
            g.director.live() && !g.queue.is_empty() && g.people[0].hem_since.is_none(),
            "Architect did not preserve the dance"
        );
        for _ in 0..40 * 60 {
            g.tick();
            if g.queue.is_empty() {
                break;
            }
        }
        g.advance(0.27);
        ensure!(
            g.people[0].hem_since.is_some() && g.queue.is_empty(),
            "The queued change did not fire after the dance"
        );
        Ok(())
    })??;
    redraw(cx)?;
    save(cx, "changed")?;
    handle.update(cx, |s, _, _| s.game.as_mut().unwrap().advance(5.))?;
    let host = handle.read(cx)?;
    ensure!(
        host.company
            .construction(host.game.as_ref().unwrap())
            .is_empty(),
        "Architect stayed on screen after completion"
    );
    key(cx, "n")?;
    key(cx, "1")?;
    redraw(cx)?;
    save(cx, "notes")?;
    ensure!(
        handle.read(cx)?.game.as_ref().unwrap().mode == Mode::Notes(Some(2)),
        "Notes lost selection"
    );
    key(cx, "right")?;
    key(cx, "right")?;
    redraw(cx)?;
    ensure!(
        handle.read(cx)?.game.as_ref().unwrap().dialogue.page == 2,
        "Missing conversation"
    );
    save(cx, "exchange")?;
    key(cx, "left")?;
    key(cx, "left")?;
    key(cx, "escape")?;
    redraw(cx)?;
    key(cx, "escape")?;
    redraw(cx)?;
    ensure!(
        handle.read(cx)?.game.as_ref().unwrap().mode == Mode::Paused,
        "Escape did not pause"
    );
    key(cx, "escape")?;
    key(cx, "l")?;
    redraw(cx)?;
    ensure!(
        handle
            .read(cx)?
            .game
            .as_ref()
            .unwrap()
            .mood
            .environment
            .lens
            .prism
            > 1.,
        "Spectral lens did not engage"
    );
    key(cx, "l")?;
    key(cx, "l")?;
    ensure!(
        handle
            .read(cx)?
            .game
            .as_ref()
            .unwrap()
            .mood
            .environment
            .lens
            == Default::default(),
        "Lens did not return to normal"
    );
    key(cx, "tab")?;
    key(cx, "tab")?;
    key(cx, "right")?;
    redraw(cx)?;
    key(cx, "enter")?;
    redraw(cx)?;
    ensure!(
        handle
            .read(cx)?
            .game
            .as_ref()
            .unwrap()
            .mood
            .environment
            .cascade
            .is_some()
            && !handle.read(cx)?.book.open,
        "Build did not run the selected study"
    );
    key(cx, "e")?;
    key(cx, "z")?;
    ensure!(
        handle
            .read(cx)?
            .game
            .as_ref()
            .unwrap()
            .mood
            .environment
            .cascade
            .is_none(),
        "Selected study did not undo"
    );
    // Inject provider events into the real bridge, without starting a provider.
    let (sent, reply) = handle.update(cx, |s, _, _| {
        let (company, sent, reply) = Company::fixture(&s.config.res);
        s.company = company;
        (sent, reply)
    })?;
    // Exercise typed input through the live pipe. First click when
    // unlocked only captures the pointer. Aim above the cast for this test.
    key(cx, "tab")?;
    for c in "give me a gun".chars() {
        let k = c.to_string();
        key(cx, if c == ' ' { "space" } else { &k })?;
    }
    key(cx, "enter")?;
    ensure!(
        sent.try_recv()?["text"]
            .as_str()
            .is_some_and(|s| s.contains("give me a gun")),
        "Known prompt skipped the provider"
    );
    reply.send(serde_json::json!({"action":"rewrite","code":"equip('pistol')","weight":1}))?;
    reply.send(serde_json::json!({"done":true}))?;
    let old = handle.update(cx, |s, _, _| {
        let g = s.game.as_mut().unwrap();
        s.company.poll(g);
        s.pointer.captured = false;
        g.camera
    })?;
    ensure!(sent.try_recv()?["ok"] == true, "Equip failed");
    redraw(cx)?;
    save(cx, "handheld")?;
    key(cx, "x")?;
    ensure!(
        !handle.read(cx)?.game.as_ref().unwrap().equipment.ready(),
        "X failed to stow"
    );
    key(cx, "x")?;
    press(cx, width * 0.5, height * 0.5)?;
    handle.update(cx, |s, _, _| {
        assert!(!s.trigger_held(), "Recapture pulled the trigger");
        s.pointer.captured = true;
        let g = s.game.as_mut().unwrap();
        assert_eq!(g.equipment.recoil, 0.);
        g.camera.pitch = 1.05;
        g.cut_camera();
    })?;
    // Opening Graphics during armed, captured play must pause, release pointer
    // capture, block firing/restart leakage, and restore Play cleanly on close.
    key(cx, "g")?;
    redraw(cx)?;
    {
        let host = handle.read(cx)?;
        let g = host.game.as_ref().unwrap();
        ensure!(
            host.graphics_menu.open
                && g.mode == Mode::Paused
                && !host.pointer.captured
                && host.restore
                && g.equipment.recoil == 0.,
            "Opening Graphics in play did not pause and save pointer capture"
        );
    }
    key(cx, "v")?;
    key(cx, "r")?;
    ensure!(
        handle.read(cx)?.graphics_menu.open
            && !handle.read(cx)?.trigger_held()
            && handle.read(cx)?.game.as_ref().unwrap().equipment.recoil == 0.,
        "Trigger or restart key leaked while Graphics was open"
    );
    press(cx, 20., 20.)?;
    redraw(cx)?;
    {
        let host = handle.read(cx)?;
        let g = host.game.as_ref().unwrap();
        ensure!(
            !host.graphics_menu.open
                && g.mode == Mode::Play
                && !host.restore
                && !host.trigger_held()
                && g.equipment.recoil == 0.,
            "Closing Graphics via backdrop leaked a shot or failed to resume"
        );
    }
    // Opening Graphics from Pause must return to Pause on Escape.
    key(cx, "escape")?;
    redraw(cx)?;
    save(cx, "pause")?;
    // Click the Graphics row, second in the column.
    press(
        cx,
        hud::margin(width, height) + 20.,
        (height * 0.15).clamp(44., 170.) + 96.,
    )?;
    redraw(cx)?;
    ensure!(
        handle.read(cx)?.graphics_menu.open,
        "Clicking the Graphics row in Pause did not open Graphics"
    );
    key(cx, "escape")?;
    redraw(cx)?;
    // The same row by arrow keys. Movement keys must not reach the walk.
    key(cx, "down")?;
    key(cx, "enter")?;
    ensure!(handle.read(cx)?.held.is_empty(), "Pause menu leaked a key");
    redraw(cx)?;
    ensure!(
        handle.read(cx)?.graphics_menu.open,
        "Enter on the Graphics row did not open Graphics"
    );
    key(cx, "escape")?;
    redraw(cx)?;
    ensure!(
        !handle.read(cx)?.graphics_menu.open
            && handle.read(cx)?.game.as_ref().unwrap().mode == Mode::Paused,
        "Closing Graphics opened from Pause did not return to Pause"
    );
    key(cx, "escape")?;
    redraw(cx)?;
    handle.update(cx, |s, _, _| s.pointer.captured = true)?;
    press(cx, width * 0.5, height * 0.5)?;
    ensure!(
        handle.read(cx)?.game.as_ref().unwrap().equipment.recoil > 0.,
        "Captured click did not fire"
    );
    let v = Keystroke {
        key: "v".into(),
        key_char: Some("v".into()),
        ..Default::default()
    };
    any.update(cx, |_, w, cx| {
        w.dispatch_keystroke(v.clone(), cx);
        w.dispatch_event(
            PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left,
                position: gpui::point(px(-1.), px(-1.)),
                ..Default::default()
            }),
            cx,
        );
    })?;
    let host = handle.read(cx)?;
    ensure!(
        host.held.contains("v") && !host.held.contains(LEFT_MOUSE),
        "Releasing outside the window should leave only V down"
    );
    any.update(cx, |_, w, cx| {
        w.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke: v }), cx);
    })?;
    let host = handle.read(cx)?;
    ensure!(
        !host.trigger_held() && !host.game.as_ref().unwrap().equipment.held,
        "V release left the trigger down"
    );
    handle.update(cx, |s, _, _| {
        let g = s.game.as_mut().unwrap();
        g.camera = old;
        g.cut_camera();
        g.rule("unequip()", 0)
    })??;
    key(cx, "tab")?;
    redraw(cx)?;
    for c in "set the ballroom carpet alight in the middle of the aisle".chars() {
        let k = c.to_string();
        key(cx, if c == ' ' { "space" } else { &k })?;
    }
    key(cx, "enter")?;
    sent.try_recv()?;
    handle.update(cx, |s, _, _| s.game.as_mut().unwrap().advance(2.4))?;
    redraw(cx)?;
    save(cx, "shaping")?;
    // Keep the in-flight request, cancel only the later one by mouse.
    key(cx, "tab")?;
    redraw(cx)?;
    for c in "in 30 seconds make it snow".chars() {
        let k = c.to_string();
        key(cx, if c == ' ' { "space" } else { &k })?;
    }
    key(cx, "enter")?;
    redraw(cx)?;
    handle.update(cx, |s, _, _| s.graphics.show_frame_time = true)?;
    redraw(cx)?;
    save(cx, "multiple")?;
    handle.update(cx, |s, _, _| s.graphics.show_frame_time = false)?;
    key(cx, "tab")?;
    redraw(cx)?;
    save(cx, "orders")?;
    press(
        cx,
        width * 0.5 + (width - 64.).min(680.) * 0.5 - 45.,
        height - 110.,
    )?;
    redraw(cx)?;
    save(cx, "cancelled")?;
    let host = handle.read(cx)?;
    let game = host.game.as_ref().unwrap();
    ensure!(
        game.queue.is_empty()
            && game.mode == Mode::Chat(Channel::Architect)
            && game
                .results()
                .next()
                .is_some_and(|r| r.stage == crate::construction::Stage::Cancelled
                    && r.action == "#2 · make it snow")
            && host.company.construction(game)[0].stage == crate::construction::Stage::Shaping,
        "Cancel did not isolate the scheduled change"
    );
    key(cx, "escape")?;
    for (code, name, ok) in [
        ("w.fire=true", "retrying", false),
        ("ignite(0,0,0)", "ignition", true),
    ] {
        reply.send(serde_json::json!({"action":"rewrite","code":code,"weight":0}))?;
        handle.update(cx, |s, _, _| {
            let g = s.game.as_mut().unwrap();
            s.company.poll(g);
            g.advance(0.24);
        })?;
        ensure!(
            sent.try_recv()?["ok"] == ok,
            "Unexpected Architect response"
        );
        redraw(cx)?;
        save(cx, name)?;
    }
    handle.update(cx, |s, _, _| s.company = Company::new(&s.config.res, true))?;
    key(cx, "n")?;
    let correct = handle.read(cx)?.game.as_ref().unwrap().dream.answer;
    key(cx, &(correct - 1).to_string())?;
    key(cx, "enter")?;
    ensure!(
        handle.read(cx)?.game.as_ref().unwrap().r.outcome == 1,
        "Blood did not accept the answer"
    );
    redraw(cx)?;
    save(cx, "ending")?;
    key(cx, "enter")?;
    redraw(cx)?;
    let restarted = handle.read(cx)?.game.as_ref().unwrap();
    ensure!(
        restarted.r.outcome == 0
            && !restarted.started
            && restarted.director.pending.len() == restarted.dream.program().cues.len(),
        "State leaked after restart"
    );
    use crate::mastery::Sedative;
    use crate::playtest::{face_actor, face_fixture, walk_to};
    use dream_layers::Depth;
    let settle = |cx: &mut App| {
        handle.update(cx, |s, _, _| {
            for _ in 0..66 {
                s.game.as_mut().unwrap().tick();
            }
        })
    };
    // Exercise actual field training through GPUI, in the smoke profile.
    // Aim and place the tester at each interaction. Keys do all travel,
    // evidence collection, waking, loadout changes and answer submission.
    let extract = |cx: &mut App, paths: &[&[usize]]| -> Result<()> {
        key(cx, "enter")?;
        for path in paths {
            for &id in *path {
                handle.update(cx, |s, _, _| face_actor(s.game.as_mut().unwrap(), id))??;
                key(cx, "f")?;
                settle(cx)?;
                ensure!(
                    handle
                        .read(cx)?
                        .game
                        .as_ref()
                        .unwrap()
                        .set
                        .memory
                        .is_some_and(|w| w.owner == id),
                    "Failed to dive into {id}"
                );
            }
            handle.update(cx, |s, _, _| {
                face_fixture(s.game.as_mut().unwrap(), "memory")
            })??;
            key(cx, "e")?;
            ensure!(
                !handle.read(cx)?.game.as_ref().unwrap().remembered(),
                "Sealed subconscious safe must require a dream power first"
            );
            handle.update(cx, |s, _, _| -> Result<()> {
                s.game
                    .as_mut()
                    .unwrap()
                    .quick_effect("crack the safe")
                    .context("Missing safe breach effect")??;
                Ok(())
            })??;
            key(cx, "e")?;
            ensure!(
                handle.read(cx)?.game.as_ref().unwrap().remembered(),
                "Keepsake wasn't examined after cracking safe"
            );
            for _ in *path {
                key(cx, "r")?;
                settle(cx)?;
            }
        }
        key(cx, "n")?;
        let answer = handle.read(cx)?.game.as_ref().unwrap().dream.answer;
        key(cx, &(answer - 1).to_string())?;
        key(cx, "enter")?;
        ensure!(
            handle.read(cx)?.game.as_ref().unwrap().r.outcome == 1,
            "Extraction failed"
        );
        key(cx, "enter")?;
        Ok(())
    };
    handle.update(cx, |s, _, _| s.restart(1737324))?;
    key(cx, "f")?;
    key(cx, "c")?;
    key(cx, "enter")?;
    key(cx, "w")?;
    ensure!(
        !handle.read(cx)?.game.as_ref().unwrap().started,
        "Locked planting contract started"
    );
    redraw(cx)?;
    save(cx, "locked-contract")?;
    key(cx, "2")?;
    redraw(cx)?;
    save(cx, "first-sedative")?;
    extract(cx, &[&[0], &[2]])?;
    ensure!(
        handle.read(cx)?.career.unlocked() == Sedative::Sustained,
        "Two returns and missions should earn Sustained"
    );
    // Even a trained player must deliberately choose a stronger dose.
    handle.update(cx, |s, _, _| s.restart(s.config.seed))?;
    key(cx, "f")?;
    key(cx, "enter")?;
    ensure!(
        !handle.read(cx)?.game.as_ref().unwrap().started,
        "Unlocked sedative auto-equipped"
    );
    key(cx, "c")?;
    redraw(cx)?;
    save(cx, "nested-intro")?;
    ensure!(
        handle.read(cx)?.game.as_ref().unwrap().frame.is_some(),
        "Did not select the nested story"
    );
    key(cx, "w")?;
    handle.update(cx, |s, _, _| face_actor(s.game.as_mut().unwrap(), 0))??;
    key(cx, "f")?;
    settle(cx)?;
    redraw(cx)?;
    ensure!(
        handle.read(cx)?.game.as_ref().unwrap().set.depth == Depth::Platform,
        "Did not enter Mira's dream"
    );
    save(cx, "nested-platform")?;
    handle.update(cx, |s, _, _| face_actor(s.game.as_mut().unwrap(), 2))??;
    key(cx, "f")?;
    settle(cx)?;
    redraw(cx)?;
    save(cx, "nested-archive")?;
    for id in ["caption", "sheet"] {
        handle.update(cx, |s, _, _| face_fixture(s.game.as_mut().unwrap(), id))??;
        redraw(cx)?;
        save(cx, &format!("nested-{id}"))?;
        key(cx, "e")?;
    }
    ensure!(
        handle
            .read(cx)?
            .game
            .as_ref()
            .unwrap()
            .contract()
            .unwrap()
            .memory()
            .is_some(),
        "Failed to find the memory"
    );
    key(cx, "r")?;
    handle.update(cx, |s, _, _| {
        face_fixture(s.game.as_mut().unwrap(), "camera")
    })??;
    redraw(cx)?;
    save(cx, "nested-camera")?;
    key(cx, "e")?;
    handle.update(cx, |s, _, _| {
        walk_to(s.game.as_mut().unwrap(), glam::vec2(-1., 7.))
    })??;
    handle.update(cx, |s, _, _| s.game.as_mut().unwrap().advance(18.))?;
    redraw(cx)?;
    ensure!(
        handle
            .read(cx)?
            .game
            .as_ref()
            .unwrap()
            .contract()
            .unwrap()
            .idea()
            .is_some(),
        "The picture never took"
    );
    key(cx, "r")?;
    handle.update(cx, |s, _, _| s.game.as_mut().unwrap().advance(25.))?;
    redraw(cx)?;
    save(cx, "nested-ending")?;
    // Smoke advances time manually, outside the regular active-window tick.
    handle.update(cx, |s, _, _| {
        s.game.as_mut().unwrap().complete_story(&mut s.career)
    })?;
    ensure!(
        handle
            .read(cx)?
            .display
            .as_ref()
            .unwrap()
            .album
            .iter()
            .all(Option::is_some),
        "Both real exposures must be developed"
    );
    ensure!(
        handle.read(cx)?.game.as_ref().unwrap().r.outcome == 1,
        "The invitation never happened"
    );
    // Drop a real object, recover it by sight, then throw it. A repeated
    // V event from the previous tool must not count as a fresh press.
    handle.update(cx, |s, _, _| -> Result<()> {
        s.config.frame = false;
        s.restart(613998);
        let g = s.game.as_mut().context("Failed to restart for pickup")?;
        g.start();
        g.automatic=false;
        g.set.present.fill(false);
        g.camera.p=Vec2::new(0.,5.6);
        g.camera.yaw=0.;
        g.camera.pitch=0.;
        g.cut_camera();
        g.rule("holdHere('Bean',oval('glass#33cca0',[0,.12,0],[.24,.24,.24]),{mass:.55,collider:'sphere'})",0)?;
        ensure!(g.carrying(),"Architect did not put the new object in hand");
        Ok(())
    })??;
    key(cx, "q")?;
    handle.update(cx, |s, _, _| -> Result<()> {
        let g = s.game.as_mut().unwrap();
        ensure!(!g.carrying(), "Q did not drop the object");
        let at = g
            .world
            .bodies
            .iter()
            .find(|b| b.prop.name() == "Bean")
            .context("Dropped body vanished")?
            .center();
        let d = at - crate::data::xz(g.camera.p, g.camera.eye);
        g.camera.yaw = crate::data::bearing(Vec2::new(-d.x, -d.z));
        g.camera.pitch = (d.y / d.length()).asin();
        g.cut_camera();
        Ok(())
    })??;
    key(cx, "q")?;
    any.update(cx, |_, w, cx| {
        let k = Keystroke {
            key: "v".into(),
            key_char: Some("v".into()),
            ..Default::default()
        };
        w.dispatch_event(
            PlatformInput::KeyDown(KeyDownEvent {
                keystroke: k.clone(),
                is_held: true,
                prefer_character_input: false,
            }),
            cx,
        );
        w.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke: k }), cx);
    })?;
    ensure!(
        handle.read(cx)?.game.as_ref().unwrap().carrying(),
        "Pickup failed or key repeat threw it"
    );
    key(cx, "v")?;
    ensure!(
        !handle.read(cx)?.game.as_ref().unwrap().carrying(),
        "V did not throw the object"
    );
    // Exercise Q through GPUI on both sides of the car gate. Approach the
    // bell by walking one circuit, then check the arrival event on foot.
    use crate::playtest::{lift_circuit, walk_lift};
    use glam::Vec2;
    handle.update(cx, |s, _, _| -> Result<()> {
        s.restart(613998);
        let g = s
            .game
            .as_mut()
            .context("Failed to restart for lift check")?;
        g.start();
        g.rule("fifthLift()", 0)?;
        ensure!(lift_circuit(g, 1.) == 211);
        g.rule("onRoom(111,'timeScale(.75)')", 0)?;
        Ok(())
    })??;
    redraw(cx)?;
    save(cx, "call-lift")?;
    key(cx, "q")?;
    handle.update(cx, |s, _, _| {
        let g = s.game.as_mut().unwrap();
        for _ in 0..78 {
            g.tick();
        }
        walk_lift(g, 211, Vec2::NEG_Y * 0.22);
    })?;
    redraw(cx)?;
    save(cx, "board-lift")?;
    key(cx, "q")?;
    for (n, name) in [(175, "ride-lift"), (340, "lift-arrival")] {
        handle.update(cx, |s, _, _| {
            let g = s.game.as_mut().unwrap();
            for _ in 0..n {
                g.tick();
            }
        })?;
        redraw(cx)?;
        save(cx, name)?;
    }
    handle.update(cx, |s, _, _| -> Result<()> {
        let g = s.game.as_mut().unwrap();
        ensure!(
            g.excursion.as_ref().unwrap().lift().unwrap().room() == 111 && g.mood.time_scale == 1.,
            "The lift didn't reach 111 or triggered the lobby from inside the car"
        );
        walk_lift(g, 111, Vec2::NEG_Y * 3.92);
        ensure!(g.mood.time_scale == 0.75, "Arrival action missing");
        Ok(())
    })??;
    key(cx, "e")?;
    ensure!(
        handle.read(cx)?.game.as_ref().unwrap().excursion.is_none(),
        "E failed to return"
    );
    handle.update(cx, |s, _, _| {
        s.config.frame = false;
        s.restart(1737324);
    })?;
    key(cx, "3")?;
    key(cx, "c")?;
    redraw(cx)?;
    save(cx, "sustained-sedative")?;
    // Distinct second-layer minds. There is no free rank from case wins.
    ensure!(
        handle.read(cx)?.career.unlocked() == Sedative::Sustained,
        "Won cases bypassed deep training"
    );
    extract(cx, &[&[0, 2], &[0, 4], &[1, 3], &[1, 5]])?;
    ensure!(
        handle.read(cx)?.career.unlocked() == Sedative::Deep,
        "Missing field training"
    );
    handle.update(cx, |s, _, _| s.restart(1737324))?;
    key(cx, "2")?;
    ensure!(
        handle.read(cx)?.game.as_ref().unwrap().dives.limit() == 1,
        "A dose leaked across runs"
    );
    key(cx, "c")?;
    key(cx, "c")?;
    redraw(cx)?;
    save(cx, "missions")?;
    key(cx, "enter")?;
    ensure!(
        handle.read(cx)?.game.as_ref().unwrap().dives.limit() == 3,
        "Deep sedation must hold three guest layers"
    );
    for (id, name) in [(0, "mira"), (2, "ada"), (3, "nico")] {
        handle.update(cx, |s, _, _| face_actor(s.game.as_mut().unwrap(), id))??;
        redraw(cx)?;
        save(cx, &format!("approach-{name}"))?;
        key(cx, "f")?;
        settle(cx)?;
        redraw(cx)?;
        let game = handle.read(cx)?.game.as_ref().unwrap();
        ensure!(
            game.set.memory.is_some_and(|w| w.owner == id),
            "F failed to reach {name}"
        );
        save(cx, &format!("personal-{name}"))?;
    }
    handle.update(cx, |s, _, _| {
        face_fixture(s.game.as_mut().unwrap(), "memory")
    })??;
    handle.update(cx, |s, _, _| -> Result<()> {
        s.game
            .as_mut()
            .unwrap()
            .quick_effect("crack the safe")
            .context("Missing safe breach effect")??;
        Ok(())
    })??;
    key(cx, "e")?;
    key(cx, "n")?;
    redraw(cx)?;
    save(cx, "personal-notes")?;
    key(cx, "n")?;
    for n in (0..3).rev() {
        key(cx, "r")?;
        settle(cx)?;
        redraw(cx)?;
        let g = handle.read(cx)?.game.as_ref().unwrap();
        ensure!(
            g.dives.depth() == n && g.notes.iter().any(|s| s.starts_with("Nico")),
            "R did not return with evidence to layer {n}"
        );
    }
    key(cx, "n")?;
    redraw(cx)?;
    save(cx, "returned-notes")?;
    let display = handle.read(cx)?.display.as_ref().unwrap();
    let native = display.native();
    #[cfg(target_os = "macos")]
    ensure!(
        native != handle.read(cx)?.config.portable,
        "Expected requested presentation path"
    );
    println!(
        "GPUI smoke: native={native}, {} draws, {} presentations, click, mouse look, jump, walk, guest, Architect, dance, queue, notes, pause, ending, restart, three-layer mission, round-trip lift and personal extraction passed",
        display.frames, display.presented
    );
    ensure!(display.presented > 0, "No frames were presented");
    Ok(())
}
