//! A second Tab in an empty Architect prompt opens an illustrated request.
//! The player can submit the words, change them, or go straight back to typing.
use super::*;
use crate::studies::{self, Study};
use gpui::{RenderImage, img};
use std::{collections::HashMap, sync::Arc};

#[derive(Default)]
pub(super) struct Browser {
    pub open: bool,
    page: usize,
    images: HashMap<&'static str, Arc<RenderImage>>,
}

impl Browser {
    fn photo(&mut self, s: &'static Study) -> Arc<RenderImage> {
        self.images
            .entry(s.title)
            .or_insert_with(|| {
                let mut rgba = image::load_from_memory(s.picture)
                    .expect("bundled study")
                    .to_rgba8();
                for p in rgba.as_chunks_mut::<4>().0 {
                    p.swap(0, 2)
                }
                Arc::new(RenderImage::new(vec![image::Frame::new(rgba)]))
            })
            .clone()
    }
}

pub(super) fn cycle_lens(g: &mut Game) {
    // Detect the actual presets. Several authored rooms have prism > 1.
    let lens = g.mood.environment.lens;
    let (rule, label) = if lens.prism == 0. && lens.stars == 0. && lens.grain == 0. {
        ("lens('dream')", "Dream")
    } else if lens.prism == 2. && lens.stars == 1.75 {
        ("lens('clear')", "Clear")
    } else {
        ("lens('spectral')", "Spectral")
    };
    match g.rule(rule, 0) {
        Ok(_) => g.say(format!("{label} lens"), 1.6),
        Err(e) => g.say(e.to_string(), 2.),
    }
}

impl Host {
    pub(super) fn browse_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(g) = &self.game else { return };
        if g.mode != Mode::Chat(Channel::Architect)
            || g.r.outcome != 0
            || !self.draft.text().is_empty()
        {
            return;
        }
        let count = studies::available(g).count();
        if count == 0 {
            return;
        }
        let current = self.book.page % count;
        match key {
            "tab" => self.book.open = !self.book.open,
            "escape" => self.book.open = false,
            "left" | "up" => self.book.page = (current + count - 1) % count,
            "right" | "down" => self.book.page = (current + 1) % count,
            "enter" | "return" | "space" if self.book.open => {
                let Some(s) = studies::available(g).nth(current) else {
                    return;
                };
                self.book.open = false;
                if key == "space" {
                    self.draft.insert(None, s.request, false, None);
                } else {
                    self.resume(window);
                    self.company
                        .open_study(self.game.as_mut().unwrap(), s.request);
                }
            }
            _ => return,
        }
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    pub(super) fn composer(
        &mut self,
        width: f32,
        height: f32,
        cx: &Context<Self>,
    ) -> Option<hud::Composer> {
        let g = self.game.as_ref()?;
        if !matches!(g.mode, Mode::Chat(_)) || g.r.outcome != 0 {
            return None;
        }
        if !self.book.open {
            let editor = self.editor(cx)?;
            if let Some(message) = self.draft.rejected {
                return Some(hud::Composer::Text(editor, hud::caption(message)));
            }
            let help = div()
                .flex()
                .justify_between()
                .items_center()
                .child(hud::hints("Enter   Send     Esc   Close"))
                .when_some(self.draft.script_size(), |d, size| {
                    d.child(hud::small(size))
                })
                .when(
                    g.mode == Mode::Chat(Channel::Architect) && self.draft.text().is_empty(),
                    |d| d.child(hud::link("Tab", "tab", "Browse dreams")),
                );
            return Some(hud::Composer::Text(editor, help));
        }
        let count = studies::available(g).count();
        self.book.page %= count.max(1);
        let s = studies::available(g).nth(self.book.page)?;
        let compact = width < 620. || height < 430.;
        let panel = (width - 44.).clamp(260., 735.);
        let photo = (panel * 0.411).min((height * 0.36) * 16. / 9.);
        let title_size = if compact { 21. } else { 27. };
        let body = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .w(px(if compact { panel } else { panel - 26. - photo }))
            .min_w_0()
            .child(hud::title(s.title, title_size))
            .child(
                hud::serif(format!("“{}”", s.request), 18.)
                    .italic()
                    .text_color(rgb(0xf0e4cf)),
            )
            .child(hud::small(s.hint).w_full());
        let turn = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(hud::link("←", "left", "Prev"))
            .child(hud::small(format!("{} of {count}", self.book.page + 1)))
            .child(hud::link("→", "right", "Next"));
        let top = div()
            .flex()
            .items_center()
            .justify_between()
            .child(hud::caption(format!(
                "Dream book, {}",
                s.label(g).to_lowercase()
            )))
            .child(turn);
        let story = div()
            .flex()
            .items_center()
            .gap(px(26.))
            .when(!compact, |d| {
                d.child(
                    img(self.book.photo(s))
                        .flex_none()
                        .w(px(photo))
                        .h(px(photo * 9. / 16.))
                        .rounded(px(2.))
                        .border_1()
                        .border_color(gpui::rgba(0xf6eedc24)),
                )
            })
            .child(body);
        let toolbar = div()
            .flex()
            .justify_between()
            .items_center()
            .child(hud::link("Esc", "escape", "Back"))
            .child(
                div()
                    .flex()
                    .gap(px(22.))
                    .child(hud::link("Space", "space", "Edit words"))
                    .child(hud::link("↵", "enter", "Build")),
            );
        let sheet = div()
            .w(px(panel))
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .gap(px(13.))
            .child(top)
            .child(story)
            .child(toolbar);
        Some(hud::Composer::Book(sheet))
    }
}

#[cfg(test)]
mod tests {
    use super::cycle_lens;
    use crate::{environment::ArtStyle, game::Game, proof::face_guest};
    #[test]
    fn optical_presets_cycle_without_repainting_a_personal_dream() {
        let mut g = Game::new(1737325).unwrap();
        g.start();
        for id in 0..crate::data::NAMES.len() {
            face_guest(&mut g, id).unwrap();
            g.enter_dream().unwrap();
            let original = g.mood.environment.lens;
            let style = if original.style == ArtStyle::Noir {
                "ink"
            } else {
                "noir"
            };
            g.rule(&format!("lens({{style:'{style}'}})"), 0).unwrap();
            let custom = g.mood.environment.lens;
            assert_ne!(custom.style, original.style);
            for prism in [2., 0., original.prism] {
                cycle_lens(&mut g);
                assert_eq!(g.mood.environment.lens.prism, prism);
                assert_eq!(g.mood.environment.lens.style, custom.style);
            }
            assert_eq!(g.mood.environment.lens, custom);
            g.rule("lens('reset')", 0).unwrap();
            assert_eq!(g.mood.environment.lens, original);
            g.wake().unwrap();
        }
    }
}
