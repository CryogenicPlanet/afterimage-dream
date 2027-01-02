//! Pick a contract without starting its clock. The cover camera looks
//! through the same scene and cast that control passes to on entry.
use super::*;
use crate::{
    hud::{
        self, CREAM, DIM, GOLD, MUTED, SANS, caption, link, mark, page, row, shadowed, small, title,
    },
    journey::SCRIPT,
    mastery::Sedative,
};
use gpui::{Div, linear_color_stop as stop, linear_gradient as fade, rgba};

const SANDBOX_INTRO: &str = "No timer, no pursuit, no story progression. Shape the ballroom, fold the city, try the anamorphic lens, or dive freely into any guest’s dream.";

fn selected(g: &Game) -> usize {
    if g.sandbox {
        MISSIONS.len() + 1
    } else if g.frame.is_some() {
        MISSIONS.len()
    } else {
        g.dream.index
    }
}
impl Host {
    fn choose(&mut self, slot: usize) {
        let Some(g) = &self.game else { return };
        if g.started || slot == selected(g) {
            return;
        }
        self.config.frame = slot == MISSIONS.len();
        self.config.sandbox = slot == MISSIONS.len() + 1;
        let seed = if self.config.frame || self.config.sandbox {
            g.dream.seed
        } else {
            let n = MISSIONS.len() as u32;
            let base = g.dream.seed / n;
            base.saturating_mul(n)
                .checked_add(slot as u32)
                .unwrap_or(slot as u32)
        };
        self.restart(seed);
    }
    pub(super) fn select_key(&mut self, key: &str) -> bool {
        let Some(g) = &self.game else { return false };
        if g.started || g.mode != Mode::Play {
            return false;
        }
        if key == "c" {
            self.game.as_mut().unwrap().cycle_sedative();
            return true;
        }
        let count = MISSIONS.len() + 2;
        let slot = match key {
            "left" => (selected(g) + count - 1) % count,
            "right" => (selected(g) + 1) % count,
            "f" if g.frame.is_none() => MISSIONS.len(),
            "s" if !g.sandbox => MISSIONS.len() + 1,
            digit if digit.len() == 1 => match digit.parse::<usize>() {
                Ok(i) if (1..=count).contains(&i) => i - 1,
                _ => return false,
            },
            _ => return false,
        };
        self.choose(slot);
        true
    }
    pub(super) fn invitation(&self, w: f32, h: f32, cx: &mut Context<Self>) -> Option<Div> {
        let game = self.game.as_ref()?;
        if game.started || game.mode != Mode::Play {
            return None;
        }
        // Keep the scene as the backdrop. Underlying controls must not
        // compete with the dialog or accept clicks through it.
        if self.graphics_menu.open {
            return Some(div().absolute().inset_0());
        }
        if let Some(row) = self.choosing_provider {
            return Some(self.provider_menu(row, [w, h], cx));
        }
        let slot = selected(game);
        let scale = (w / 1240.).min(h / 802.).clamp(0.69, 1.28);
        let margin = hud::margin(w, h);
        let intro = if game.sandbox {
            SANDBOX_INTRO
        } else {
            MISSIONS
                .get(slot)
                .map_or(SCRIPT.introduction.as_str(), |m| m.intro.as_str())
        };
        let layered = !game.sandbox && (game.can_dive() || game.frame.is_some());
        let ready = game.ready_to_start();
        let dosage = game.dives.loadout;
        let unlocked = dosage.unlocked();
        let mut sedatives = div()
            .flex()
            .items_center()
            .gap(px(12. * scale))
            .mt(px(18. * scale))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .child(small("Sedative"))
                    .when(unlocked != Sedative::Light, |d| d.child(caption("C"))),
            );
        for dose in [Sedative::Light, Sedative::Sustained, Sedative::Deep] {
            if dose > unlocked {
                continue;
            }
            let active = dose == dosage.selected();
            let selectable = unlocked != Sedative::Light;
            sedatives = sedatives.child(
                div()
                    .id(("sedative", dose.layers()))
                    .when(selectable, |d| d.cursor_pointer())
                    .border_b(px(1.5))
                    .border_color(if active && selectable {
                        rgba(0xdec08ae0)
                    } else {
                        rgba(0x00000000)
                    })
                    .px(px(3. * scale))
                    .pb(px(3.))
                    .when(selectable, |d| d.hover(|h| h.text_color(rgb(0xffffff))))
                    .child(small(dose.name()).text_color(rgb(if active { CREAM } else { DIM })))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, _, _, cx| {
                            cx.stop_propagation();
                            if let Some(g) = s.game.as_mut()
                                && !g.started
                            {
                                g.dives.loadout.equip(dose);
                                cx.notify();
                            }
                        }),
                    ),
            );
        }
        let mut preparation = div().flex().flex_col().gap(px(5.)).child(sedatives);
        if game.can_dive() {
            let depth = game.dives.limit();
            preparation = preparation.child(small(format!(
                "Holds {depth} guest {} of {} seconds",
                if depth == 1 { "layer" } else { "layers" },
                game.dives.seconds()
            )));
        }
        if game.inception().is_some() {
            preparation = preparation.child(caption(if game.dives.limit() >= 2 {
                "Dive through Leon into Julian’s chapel for 40% starting conviction."
            } else {
                "Julian’s vault alone is enough. Reach 80% conviction before waking."
            }));
        } else if let Some(progress) = self.career.progress() {
            let meta = (13.5 * scale).clamp(13., 15.5);
            preparation = preparation
                .child(
                    small(hud::credit(&format!("Next   ·   {progress}")))
                        .text_size(px(meta))
                        .line_height(px(meta * 1.4)),
                )
                .child(
                    small("Bring a keepsake back and solve the case to earn credit.")
                        .text_size(px(meta))
                        .line_height(px(meta * 1.4))
                        .text_color(rgb(DIM)),
                );
        }
        let story_title = game.title().to_owned();
        let invitation = div()
            .absolute()
            .left(px(margin))
            .bottom(px(132. * scale))
            .w(px(w * 0.53))
            .child(
                shadowed(
                    |c| title(&story_title, (66. * scale).min(w * 0.054)).text_color(rgb(c)),
                    CREAM,
                )
                .mb(px(10. * scale)),
            )
            .child(
                shadowed(
                    |c| {
                        title(intro, (23. * scale).max(17.))
                            .line_height(px((23. * scale).max(17.) * 1.32))
                            .text_color(rgb(c))
                    },
                    0xf0e6d5,
                )
                .max_w(px((490. * scale).max(360.))),
            )
            .when(layered, |i| i.child(preparation))
            .child(div().mt(px(22. * scale)).child(if ready {
                let enter = if game.sandbox {
                    "Enter sandbox"
                } else {
                    "Enter dream"
                };
                row("↵", "enter", enter, 27. * scale.max(0.85), true)
                    .child(mark())
                    .into_any_element()
            } else if unlocked == Sedative::Light {
                title("Earn Sustained sedation to enter", 20.)
                    .text_color(rgb(DIM))
                    .into_any_element()
            } else {
                row("C", "c", "Take a stronger sedative to enter", 20., true).into_any_element()
            }));
        let mut stories = div()
            .absolute()
            .bottom(px(42. * scale))
            .left(px(margin))
            .right(px(margin))
            .flex()
            .gap(px(12. * scale));
        for (i, name) in MISSIONS
            .iter()
            .map(|m| m.title.as_str())
            .chain([SCRIPT.title.as_str(), "Sandbox"])
            .enumerate()
        {
            let active = i == slot;
            let kind = match MISSIONS.get(i) {
                Some(m) if m.inception.is_some() => "Inception",
                Some(_) => "Extraction",
                None if i > MISSIONS.len() => "Free play",
                None if unlocked == Sedative::Light => "Locked",
                None => "Inception",
            };
            let tab = div()
                .id(("story", i))
                .flex_1()
                .when(i > MISSIONS.len(), |t| t.max_w(px(104. * scale)))
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2. * scale))
                .pt(px(9. * scale))
                .pb(px(8. * scale))
                .border_t(px(if active { 1.5 } else { 1. }))
                .border_color(if active {
                    rgba(0xdec08aff)
                } else {
                    rgba(0xf6eedc24)
                })
                .cursor_pointer()
                .hover(|t| t.border_color(rgb(CREAM)))
                .child(
                    caption(format!("{}   ·   {kind}", i + 1))
                        .text_size(px((13. * scale).max(11.)))
                        .line_height(px(16. * scale))
                        .text_color(rgb(if active { GOLD } else { DIM })),
                )
                .child(shadowed(
                    |c| title(name, (19. * scale).max(13.)).text_color(rgb(c)),
                    if active { CREAM } else { MUTED },
                ))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, _, w, cx| {
                        cx.stop_propagation();
                        if active {
                            s.click_start(w, cx)
                        } else {
                            s.choose(i);
                            cx.notify()
                        }
                    }),
                );
            stories = stories.child(tab);
        }
        Some(
            div()
                .absolute()
                .inset_0()
                .font_family(SANS)
                .bg(fade(
                    90.,
                    stop(rgba(0x0a0807dc), 0.),
                    stop(rgba(0x0a080700), 0.62),
                ))
                .child(div().absolute().inset_0().bg(fade(
                    180.,
                    stop(rgba(0x0a080700), 0.56),
                    stop(rgba(0x0a0807ec), 1.),
                )))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(px(92. * scale))
                        .bg(fade(
                            180.,
                            stop(rgba(0x0a080768), 0.),
                            stop(rgba(0x0a080700), 1.),
                        )),
                )
                .child(invitation)
                .child(stories)
                .child(
                    div()
                        .absolute()
                        .left(px(margin))
                        .right(px(margin))
                        .top(px(34. * scale))
                        .flex()
                        .items_center()
                        .gap(px(15. * scale))
                        .child(div().flex_1().flex().child(self.provider_button()))
                        .child(shadowed(
                            |c| title(crate::GAME_TITLE, (32. * scale).max(22.)).text_color(rgb(c)),
                            CREAM,
                        ))
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .justify_end()
                                .child(self.title_graphics_button()),
                        ),
                ),
        )
    }
}

/// A posed exposure for each invitation. Only the throwaway View changes.
/// The seed, secret, path state, triggers and timers are all still untouched.
pub(super) fn frame(g: &Game, v: &mut crate::stage::View<'_>, aspect: f32) {
    use crate::data::{Cover, Gesture};
    use glam::{vec2, vec3};
    let shot = if g.frame.is_some() {
        Cover::Pair
    } else {
        g.dream.mission().cover
    };
    let mark = vec2(0., 3.3);
    v.camera.p = vec2(0., 5.17);
    v.camera.yaw = (aspect.min(2.3) * 0.20).atan();
    v.camera.pitch = -0.18;
    v.zoom = 1.13;
    v.lens_focus = 1.78;
    v.time = 0.86;
    v.show.clock = 1.03;
    let set = |m: &mut crate::wardrobe::Motion, yaw: f32, gesture, look| {
        m.pos = mark;
        m.gesture = gesture;
        m.yaw = yaw;
        m.look_at = look;
        m.attention = 1.;
        m.seated = 0.;
    };
    // Keep the aisle behind the title clear of foreground bystanders.
    for i in 1..v.present.len() {
        if v.cast[i].pos.distance(mark) < 3.1 {
            v.present[i] = false;
        }
    }
    match shot {
        Cover::Bouquet => {
            set(&mut v.cast[0], -0.54, Gesture::Idle, vec3(-1.08, 1.14, 4.6));
        }
        Cover::Camera => {
            v.present[2] = true;
            v.cast[0].pos = vec2(0.34, -0.16);
            set(
                &mut v.cast[2],
                -0.18,
                Gesture::Camera,
                vec3(-0.18, 1.6, 4.95),
            );
            v.camera.p.y -= 0.25;
            v.camera.pitch = -0.14;
            v.lens_focus = 1.394;
        }
        Cover::Microphone => {
            v.present[1] = true;
            v.cast[0].pos = vec2(-0.19, -0.24);
            set(&mut v.cast[1], -0.22, Gesture::Toast, vec3(-1.6, 1.61, 5.4));
            v.foreground.asset(
                "microphone",
                1,
                crate::geometry::at(vec3(-0.22, 0., 3.63), -0.58),
            );
            v.camera.pitch = -0.125;
            v.lens_focus = 1.635;
        }
        Cover::Pair | Cover::Vows => {
            let other = if matches!(shot, Cover::Vows) { 1 } else { 2 };
            v.present[other] = true;
            set(
                &mut v.cast[other],
                0.92,
                Gesture::Idle,
                vec3(0.48, 1.65, 3.36),
            );
            set(
                &mut v.cast[0],
                -1.05,
                Gesture::Idle,
                vec3(-0.48, 1.64, 3.32),
            );
            v.cast[0].pos.x = 0.47;
            v.cast[other].pos.x = -0.47;
            v.camera.p.y += 0.39;
            v.camera.yaw = (aspect.min(2.3) * 0.165).atan();
            v.lens_focus = 2.16;
        }
    }
}

use crate::bridge::{Model, Models};
const CHOICES: [(&str, &str, Option<Models>); 5] = [
    ("Terra", "Architect and guests", Some(Models::DEFAULT)),
    (
        "Luna",
        "Architect and guests",
        Some(Models::all(Model::Luna)),
    ),
    (
        "Luna + Terra",
        "Luna builds, Terra plays the guests",
        Some(Models::MIXED),
    ),
    (
        "Sonnet",
        "Architect and guests",
        Some(Models::all(Model::Sonnet)),
    ),
    ("Offline", "Local rules and dialogue", None),
];
const CHOICE_KEYS: [&str; CHOICES.len()] = ["1", "2", "3", "4", "5"];
impl Host {
    fn provider(&mut self, selection: Option<Models>) {
        self.choosing_provider = None;
        if !self.allow_providers || self.game.as_ref().is_none_or(|g| g.started) {
            return;
        }
        self.config.offline = selection.is_none();
        if let Some(pair) = selection {
            self.config.models = pair;
        }
        self.company =
            Company::new(&self.config.res, self.config.offline).with_models(self.config.models);
        if let Some(g) = &mut self.game {
            g.automatic = !self.config.offline
        }
    }
    pub(super) fn provider_key(&mut self, k: &str) -> bool {
        if !self.allow_providers
            || self
                .game
                .as_ref()
                .is_none_or(|g| g.started || g.mode != Mode::Play)
        {
            return false;
        }
        let Some(row) = self.choosing_provider else {
            if k == "p" {
                self.choosing_provider = Some(self.provider_choice().unwrap_or(0));
            }
            return k == "p";
        };
        let count = CHOICES.len();
        match k {
            "p" | "escape" => self.choosing_provider = None,
            "up" => self.choosing_provider = Some((row + count - 1) % count),
            "down" | "tab" => self.choosing_provider = Some((row + 1) % count),
            "enter" | "return" | "space" => self.provider(CHOICES[row].2),
            _ => {
                if let Some(i) = CHOICE_KEYS.iter().position(|key| *key == k) {
                    self.provider(CHOICES[i].2)
                }
            }
        }
        true
    }
    /// None for a pair assembled on the command line.
    fn provider_choice(&self) -> Option<usize> {
        let current = (!self.config.offline).then_some(self.config.models);
        CHOICES.iter().position(|c| c.2 == current)
    }
    fn provider_button(&self) -> Div {
        let name = self.provider_choice().map_or("Custom", |i| CHOICES[i].0);
        div().child(if self.allow_providers {
            link("P", "p", "Agents")
                .child(shadowed(|c| small(name).text_color(rgb(c)), CREAM))
                .into_any_element()
        } else {
            shadowed(
                |c| small(format!("Agents  {name}")).text_color(rgb(c)),
                MUTED,
            )
            .into_any_element()
        })
    }
    fn provider_menu(&self, chosen: usize, view: [f32; 2], cx: &mut Context<Self>) -> Div {
        let current = self.provider_choice();
        let mut menu = div().child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .mb(px(12.))
                .child(title("Agents", 34.))
                .child(link("Esc", "escape", "Close")),
        );
        for (i, (name, detail, pair)) in CHOICES.into_iter().enumerate() {
            menu = menu.child(
                div()
                    .id(("actor-model", i))
                    .relative()
                    .flex()
                    .items_baseline()
                    .gap(px(14.))
                    .py(px(8.))
                    .cursor_pointer()
                    .text_color(rgb(if chosen == i { CREAM } else { DIM }))
                    .hover(|s| s.text_color(rgb(0xffffff)))
                    .when(chosen == i, |d| d.child(mark()))
                    .child(
                        div()
                            .w(px(176.))
                            .flex_none()
                            .flex()
                            .items_baseline()
                            .gap(px(10.))
                            .child(hud::serif(name, 23.))
                            .child(caption(CHOICE_KEYS[i])),
                    )
                    .child(small(detail).text_color(rgb(MUTED)).flex_1())
                    .child(
                        small(if current == Some(i) { "In use" } else { "" })
                            .text_color(rgb(GOLD))
                            .w(px(56.))
                            .text_right(),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, _, _, cx| {
                            cx.stop_propagation();
                            s.provider(pair);
                            cx.notify()
                        }),
                    ),
            );
        }
        page(
            view,
            560.,
            menu.child(small("Live agents use your signed-in Codex or Claude CLI.").mt(px(16.))),
        )
    }
}
