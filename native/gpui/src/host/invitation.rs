//! Pick a contract without starting its clock. The cover camera looks
//! through the same scene and cast that control passes to on entry.
use super::*;
use crate::{
    hud::{caption, small, title},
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
        let slot = selected(game);
        let scale = (w / 1240.).min(h / 802.).clamp(0.69, 1.28);
        let margin = 64. * scale;
        let trim = rgba(0xf8d39866);
        let layer = if let Some(m) = MISSIONS.get(slot) {
            (
                if game.can_dive() {
                    "LAYERED EXTRACTION"
                } else {
                    "EXTRACTION"
                },
                m.intro.as_str(),
            )
        } else {
            (
                "PLANTING     /     HOTEL + TWO DREAMS",
                SCRIPT.introduction.as_str(),
            )
        };
        let layered = game.can_dive() || game.frame.is_some();
        let ready = game.ready_to_start();
        let dosage = game.dives.loadout;
        let unlocked = dosage.unlocked();
        let mut sedatives = div()
            .flex()
            .items_center()
            .gap(px(9. * scale))
            .mt(px(18. * scale))
            .child(
                caption(if unlocked == Sedative::Light {
                    "SEDATIVE"
                } else {
                    "C    SEDATIVE"
                })
                .text_size(px((12. * scale).max(10.))),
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
        if let Some(progress) = self.career.progress() {
            preparation = preparation
                .child(
                    small(format!("Next   ·   {progress}"))
                        .text_size(px((13. * scale).clamp(11., 15.))),
                )
                .child(
                    small("Bring a keepsake back and solve the case to earn credit.")
                        .text_size(px((13. * scale).clamp(11., 15.)))
                        .text_color(rgb(0xc7b8c0)),
                );
        }
        let stamp = div()
            .flex()
            .items_center()
            .gap(px(14.))
            .child(div().w(px(32. * scale)).h(px(1.)).bg(rgb(0xe5ba7f)))
            .child(caption(layer.0).text_size(px(13. * scale.max(0.9))))
            .when(game.can_dive(), |stamp| {
                let depth = game.dives.limit();
                stamp.child(small(format!(
                    "{} {}   ·   {}s each",
                    depth,
                    if depth == 1 {
                        "guest layer"
                    } else {
                        "guest layers"
                    },
                    game.dives.seconds()
                )))
            });
        let invitation = div()
            .absolute()
            .left(px(margin))
            .bottom(px(if layered { 136. * scale } else { 204. * scale }))
            .w(px(w * 0.53))
            .child(stamp)
            .child(
                title(game.title(), (67. * scale).min(w * 0.054))
                    .mt(px(15. * scale))
                    .mb(px(8. * scale)),
            )
            .child(
                title(layer.1, (23. * scale).max(17.))
                    .max_w(px(440. * scale))
                    .text_color(rgb(0xeee1d6)),
            )
            .when(layered, |i| i.child(preparation))
            .when(!ready, |i| {
                i.child(
                    caption(if unlocked == Sedative::Light {
                        "Locked   ·   Requires Sustained sedation"
                    } else {
                        "C   Equip Sustained or Deep to enter"
                    })
                    .mt(px(16. * scale))
                    .text_color(rgb(0xffd398)),
                )
            })
            .when(ready, |i| {
                i.child(
                    div()
                        .flex()
                        .items_center()
                        .mt(px(if layered { 16. * scale } else { 27. * scale }))
                        .gap(px(11.))
                        .child(
                            div()
                                .border_1()
                                .rounded(px(4.))
                                .border_color(trim)
                                .px(px(9.))
                                .py(px(3.))
                                .child(caption("↵")),
                        )
                        .child(title("Enter dream", (22. * scale).max(18.)))
                        .when(game.can_dive() && w > 950., |row| {
                            row.child(
                                small("F   Enter a guest’s dream in play")
                                    .text_color(rgb(0xeac899))
                                    .ml(px(10.)),
                            )
                        }),
                )
            });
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
            let id = if i == MISSIONS.len() {
                if unlocked == Sedative::Light && w > 960. {
                    "LOCKED".into()
                } else {
                    "F".into()
                }
            } else {
                format!("{:02}", i + 1)
            };
            let tab = div()
                .id(("story", i))
                .flex_1()
                .min_w_0()
                .flex()
                .gap(px(12. * scale))
                .items_center()
                .pt(px(15. * scale))
                .pb(px(8. * scale))
                .border_t(px(if active { 2. } else { 1. }))
                .border_color(if active {
                    rgba(0xfaca91ff)
                } else {
                    rgba(0xc8acca65)
                })
                .cursor_pointer()
                .hover(|t| t.border_color(rgb(0xffe8b9)).bg(rgba(0xe9ba9521)))
                .child(caption(id).text_color(rgb(if active { 0xffcd8a } else { 0xba9ba0 })))
                .child(
                    title(name, (21. * scale).max(16.)).text_color(rgb(if active {
                        0xffefd3
                    } else {
                        0xe1cfd3
                    })),
                )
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
        let agents = self.provider_choices(cx);
        let graphics_button = self.title_graphics_button(cx);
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
                .when(!self.choosing_provider, |p| p.child(invitation))
                .child(stories)
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(34. * scale))
                        .flex()
                        .justify_center()
                        .items_center()
                        .gap(px(15. * scale))
                        .child(div().w(px(26. * scale)).h(px(1.)).bg(trim))
                        .child(title(crate::GAME_TITLE, (34. * scale).max(23.)))
                        .child(div().w(px(26. * scale)).h(px(1.)).bg(trim)),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(margin))
                        .top(px(42. * scale))
                        .child(agents),
                )
                .child(
                    div()
                        .absolute()
                        .right(px(margin))
                        .top(px(42. * scale))
                        .child(graphics_button),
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
const CHOICES: [(&str, Option<Models>); 5] = [
    ("Terra   ·   Architect and guests", Some(Models::DEFAULT)),
    ("Luna", Some(Models::all(Model::Luna))),
    (
        "Luna builds   ·   Terra plays the guests",
        Some(Models::MIXED),
    ),
    ("Sonnet", Some(Models::all(Model::Sonnet))),
    ("Offline   ·   Local rules and dialogue", None),
];
impl Host {
    fn provider(&mut self, selection: Option<Models>) {
        self.choosing_provider = false;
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
        if k == "p" {
            self.choosing_provider = !self.choosing_provider;
            return true;
        }
        if !self.choosing_provider {
            return false;
        }
        if k == "escape" {
            self.choosing_provider = false;
        } else if let Ok(i @ 1..=5) = k.parse::<usize>() {
            self.provider(CHOICES[i - 1].1)
        }
        true
    }
    fn provider_choices(&self, cx: &mut Context<Self>) -> Div {
        if !self.allow_providers {
            return small(self.company.label()).text_color(rgba(0xffedddbc));
        }
        if !self.choosing_provider {
            return div().child(
                div()
                    .id("provider")
                    .cursor_pointer()
                    .hover(|t| t.bg(rgba(0x37273cce)))
                    .rounded(px(4.))
                    .px(px(9.))
                    .py(px(5.))
                    .bg(rgba(0x120e1ba0))
                    .child(
                        small(format!("{}     ▾", self.company.label())).text_color(rgb(0xefdfd9)),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|s, _, _, cx| {
                            s.graphics_menu.open = false;
                            s.choosing_provider = true;
                            cx.stop_propagation();
                            cx.notify()
                        }),
                    ),
            );
        }
        let mut menu = div()
            .bg(rgba(0x15101efc))
            .rounded(px(6.))
            .p(px(16.))
            .border_1()
            .border_color(rgba(0xf4d79c48))
            .child(caption("AGENTS                                    ESC      CLOSE").mb(px(7.)));
        for (i, (label, pair)) in CHOICES.into_iter().enumerate() {
            let picked = pair == (!self.config.offline).then_some(self.config.models);
            menu = menu.child(
                div()
                    .id(("actor-model", i))
                    .flex()
                    .items_center()
                    .gap(px(11.))
                    .px(px(9.))
                    .py(px(8.))
                    .cursor_pointer()
                    .when(picked, |r| r.bg(rgba(0x79503a8a)))
                    .hover(|s| s.bg(rgba(0x80695090)))
                    .child(caption((i + 1).to_string()))
                    .child(small(label).text_color(rgb(0xfff2db)))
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
        menu.child(small("Live turns use your signed-in Codex or Claude CLI.").mt(px(9.)))
    }
}
