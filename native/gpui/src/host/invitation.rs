//! Pick a contract without starting its clock. The cover camera looks
//! through the same scene and cast that control passes to on entry.
use super::*;
use crate::{
    hud::{self, CREAM, DIM, GOLD, MUTED, caption, link, mark, page, row, small, title},
    journey::SCRIPT,
    mastery::Sedative,
};
use gpui::{Div, linear_color_stop as stop, linear_gradient as fade, rgba};

fn selected(g: &Game) -> usize {
    if g.frame.is_some() {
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
        let seed = if self.config.frame {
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
        let count = MISSIONS.len() + 1;
        let slot = match key {
            "left" => (selected(g) + count - 1) % count,
            "right" => (selected(g) + 1) % count,
            "f" if g.frame.is_none() => count - 1,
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
        let intro = MISSIONS
            .get(slot)
            .map_or(SCRIPT.introduction.as_str(), |m| m.intro.as_str());
        let layered = game.can_dive() || game.frame.is_some();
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
            sedatives = sedatives.child(
                div()
                    .id(("sedative", dose.layers()))
                    .cursor_pointer()
                    .border_b_1()
                    .border_color(if active {
                        rgba(0xffd695dd)
                    } else {
                        rgba(0x00000000)
                    })
                    .px(px(5. * scale))
                    .py(px(2.))
                    .hover(|d| d.bg(rgba(0xffd6951e)))
                    .child(small(dose.name()).text_color(rgb(if active {
                        0xffe3b3
                    } else {
                        0xd3bfc6
                    })))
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
        let mut preparation = div().flex().flex_col().gap(px(4.)).child(sedatives);
        if game.can_dive() {
            let depth = game.dives.limit();
            preparation = preparation.child(small(format!(
                "Holds {depth} guest {} of {} seconds",
                if depth == 1 { "layer" } else { "layers" },
                game.dives.seconds()
            )));
        }
        if let Some(progress) = self.career.progress() {
            preparation = preparation
                .child(
                    small(hud::credit(&format!("Next   ·   {progress}")))
                        .text_size(px((13. * scale).clamp(11., 15.))),
                )
                .child(
                    small("Bring a keepsake back and solve the case to earn credit.")
                        .text_size(px((13. * scale).clamp(11., 15.)))
                        .text_color(rgb(0xc7b8c0)),
                );
        }
        let invitation = div()
            .absolute()
            .left(px(margin))
            .bottom(px(132. * scale))
            .w(px(w * 0.53))
            .child(title(game.title(), (67. * scale).min(w * 0.054)).mb(px(8. * scale)))
            .child(
                title(intro, (23. * scale).max(17.))
                    .max_w(px((480. * scale).max(360.)))
                    .text_color(rgb(0xeee1d6)),
            )
            .when(layered, |i| i.child(preparation))
            .child(div().mt(px(20. * scale)).child(if ready {
                row("↵", "enter", "Enter dream", 27. * scale.max(0.85), true)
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
            .gap(px(15. * scale));
        for (i, name) in MISSIONS
            .iter()
            .map(|m| m.title.as_str())
            .chain([SCRIPT.title.as_str()])
            .enumerate()
        {
            let active = i == slot;
            let locked = i == MISSIONS.len() && unlocked == Sedative::Light;
            let tab = div()
                .id(("story", i))
                .flex_1()
                .min_w_0()
                .flex()
                .gap(px(12. * scale))
                .items_center()
                .pt(px(15. * scale))
                .pb(px(8. * scale))
                .border_t(px(2.))
                .border_color(if active {
                    rgba(0xf7c988ff)
                } else {
                    rgba(0x00000000)
                })
                .cursor_pointer()
                .hover(|t| t.border_color(rgb(CREAM)))
                .child(
                    title(name, (21. * scale).max(16.)).text_color(rgb(if active {
                        0xffefd3
                    } else {
                        0xe1cfd3
                    })),
                )
                .when(locked, |t| t.child(small("Locked").text_color(rgb(DIM))))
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
                .bg(fade(
                    90.,
                    stop(rgba(0x090510e0), 0.),
                    stop(rgba(0x170f1600), 0.68),
                ))
                .child(div().absolute().inset_0().bg(fade(
                    180.,
                    stop(rgba(0x0f071300), 0.53),
                    stop(rgba(0x0b0713f7), 1.),
                )))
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
                        .child(title(crate::GAME_TITLE, (34. * scale).max(23.)))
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
        Cover::Pair => {
            v.present[2] = true;
            set(&mut v.cast[2], 0.92, Gesture::Idle, vec3(0.48, 1.65, 3.36));
            set(
                &mut v.cast[0],
                -1.05,
                Gesture::Idle,
                vec3(-0.48, 1.64, 3.32),
            );
            v.cast[0].pos.x = 0.47;
            v.cast[2].pos.x = -0.47;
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
                .child(small(name).text_color(rgb(CREAM)))
                .into_any_element()
        } else {
            small(format!("Agents  {name}")).into_any_element()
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
                    .items_center()
                    .gap(px(12.))
                    .py(px(6.))
                    .cursor_pointer()
                    .text_color(rgb(if chosen == i { CREAM } else { DIM }))
                    .hover(|s| s.text_color(rgb(0xffffff)))
                    .when(chosen == i, |d| d.child(mark()))
                    .child(hud::serif(name, 23.))
                    .child(caption(CHOICE_KEYS[i]))
                    .child(small(detail).text_color(rgb(MUTED)).ml_auto())
                    .child(
                        small(if current == Some(i) { "In use" } else { "" })
                            .text_color(rgb(GOLD))
                            .w(px(46.))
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
