//! Resolution-independent GPUI overlay. The game never bakes text into the
//! camera texture so retina text stays sharp when the scene budget changes.
mod architect;

#[derive(Clone, Debug, PartialEq, gpui::Action)]
#[action(no_json)]
pub struct CancelEdit(pub crate::construction::Ticket);

/// A menu button was clicked. The host handles it as the key printed on the
/// button, so mouse and keyboard can never do different things.
#[derive(Clone, Debug, PartialEq, gpui::Action)]
#[action(no_json)]
pub struct Press(pub &'static str);
use crate::journey::SCRIPT;
use crate::{
    data::{JOBS, NAMES},
    game::{Channel, Game, Mode},
    vigilance::{CHALLENGE, HUNT, WATCH},
};
use dream_layers::Depth;
use gpui::{
    App, BoxShadow, Div, FontWeight, MouseButton, MouseDownEvent, Stateful, Window, div,
    linear_color_stop as stop, linear_gradient as fade, prelude::*, px, relative, rgb, rgba,
};

pub(crate) const CREAM: u32 = 0xf6eedc;
pub(crate) const GOLD: u32 = 0xdec08a;
pub(crate) const MUTED: u32 = 0xc9c0b5;
/// Choices that are not the current one.
pub(crate) const DIM: u32 = 0x9f958a;
pub(crate) const WARN: u32 = 0xde8d7c;
pub(crate) const SHADOW: u32 = 0x0a0807;
#[cfg(target_os = "macos")]
pub(crate) const SERIF: &str = "Baskerville";
#[cfg(target_os = "windows")]
pub(crate) const SERIF: &str = "Georgia";
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub(crate) const SERIF: &str = "DejaVu Serif";
#[cfg(target_os = "macos")]
pub(crate) const SANS: &str = "Avenir Next";
#[cfg(target_os = "windows")]
pub(crate) const SANS: &str = "Segoe UI";
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub(crate) const SANS: &str = "DejaVu Sans";

pub(crate) fn small(text: impl Into<String>) -> Div {
    div()
        .font_family(SANS)
        .text_color(rgb(MUTED))
        .text_size(px(14.5))
        .line_height(px(20.))
        .child(text.into())
}
pub(crate) fn caption(text: impl Into<String>) -> Div {
    small(text)
        .text_color(rgb(GOLD))
        .font_weight(FontWeight::MEDIUM)
}
/// Story type. The colour is inherited, so a row can light up on hover.
pub(crate) fn serif(text: impl Into<String>, size: f32) -> Div {
    div()
        .font_family(SERIF)
        .text_size(px(size))
        .line_height(px(size * 1.24))
        .child(text.into())
}
pub(crate) fn title(text: impl Into<String>, size: f32) -> Div {
    serif(text, size).text_color(rgb(CREAM))
}
/// Soft glyph drop-shadow with no box behind the words, keeping captions and
/// sparse HUD markings legible over bright gowns, fire or snow.
pub(crate) fn shadowed(render: impl Fn(u32) -> Div, ink: u32) -> Div {
    div()
        .relative()
        .min_w_0()
        .child(
            render(SHADOW)
                .absolute()
                .left_0()
                .right_0()
                .top(px(1.5))
                .opacity(0.90),
        )
        .child(render(ink))
}
/// Wide, edgeless atmospheric shadow behind live-scene text so bright
/// highlights never break legibility without drawing a box or pill.
pub(crate) fn glow() -> Div {
    div().shadow(vec![BoxShadow {
        color: rgba(0x0a080744).into(),
        offset: gpui::point(px(0.), px(2.)),
        blur_radius: px(34.),
        spread_radius: px(-4.),
        inset: false,
    }])
}
/// Training progress as a sentence rather than a row of dots.
pub(crate) fn credit(line: &str) -> String {
    line.replacen("Next   ·   ", "Next, ", 1)
        .replacen("   ·   ", ": ", 1)
        .replace("   ·   ", ", ")
}
/// The title screen's left margin, shared by every menu.
pub(crate) fn margin(w: f32, h: f32) -> f32 {
    64. * (w / 1240.).min(h / 802.).clamp(0.69, 1.28)
}
/// Every menu is one column on the title's margin. The scene darkens
/// towards the words and stays visible beside them.
pub(crate) fn page([w, h]: [f32; 2], measure: f32, content: Div) -> Div {
    let left = margin(w, h);
    let measure = measure.min(w - left * 2.);
    // Hold the shade under the whole column so bright subjects never wash out text.
    let reach = (left + measure) / w;
    let far = if reach > 0.65 { 0x0a0807d4 } else { 0x0a08076c };
    div()
        .absolute()
        .inset_0()
        .font_family(SANS)
        .text_color(rgb(CREAM))
        .bg(fade(
            90.,
            stop(rgba(0x0a0807f2), (reach * 0.68).min(0.85)),
            stop(rgba(far), 1.),
        ))
        .pl(px(left))
        .pt(px((h * 0.15).clamp(44., 170.)))
        .flex()
        .items_start()
        .child(
            content
                .w(px(measure))
                .flex()
                .flex_col()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
        )
}
/// The gold rule that hangs in the margin beside the current row.
pub(crate) fn mark() -> Div {
    div()
        .absolute()
        .left(px(-30.))
        .top(relative(0.5))
        .w(px(18.))
        .h(px(1.5))
        .bg(rgb(GOLD))
}
fn press(key: &'static str) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) {
    move |_, window, cx| {
        cx.stop_propagation();
        if let Some(focus) = window.focused(cx) {
            focus.dispatch_action(&Press(key), window, cx);
        }
    }
}
/// One choice in a menu, set in the story's own type.
pub(crate) fn row(
    cap: &'static str,
    key: &'static str,
    label: &str,
    size: f32,
    chosen: bool,
) -> Stateful<Div> {
    div()
        .id(key)
        .relative()
        .flex()
        .items_center()
        .gap(px(14.))
        .py(px(size * 0.17))
        .cursor_pointer()
        .text_color(rgb(if chosen { CREAM } else { DIM }))
        .hover(|d| d.text_color(rgb(0xffffff)))
        .child(serif(label, size))
        .child(caption(cap))
        .on_mouse_down(MouseButton::Left, press(key))
}
/// A shortcut with its action, small enough for the end of a line.
pub(crate) fn link(
    cap: &'static str,
    key: &'static str,
    label: impl Into<String>,
) -> Stateful<Div> {
    div()
        .id(key)
        .font_family(SANS)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(7.))
        .cursor_pointer()
        .text_color(rgb(MUTED))
        .hover(|d| d.text_color(rgb(0xffffff)))
        .child(caption(cap))
        .child(
            div()
                .text_size(px(14.5))
                .line_height(px(20.))
                .child(label.into()),
        )
        .on_mouse_down(MouseButton::Left, press(key))
}
/// Lay out a "Key   Action     Key   Action" line. Keys read in gold, and
/// a line too long for the window wraps between actions.
pub(crate) fn hints(text: &str) -> Div {
    let mut row = div()
        .font_family(SANS)
        .flex()
        .flex_wrap()
        .items_center()
        .justify_center()
        .gap_x(px(22.))
        .gap_y(px(2.));
    // The game's own hints also join actions with a spaced dot.
    let text = text.replace("   ·   ", "     ");
    for item in text.split("     ").map(str::trim).filter(|s| !s.is_empty()) {
        row = row.child(match item.split_once("   ") {
            Some((key, label)) if KEYS.contains(&key) => {
                let label = label.trim().to_owned();
                div()
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .child(shadowed(|c| caption(key).text_color(rgb(c)), GOLD))
                    .child(shadowed(|c| small(&label).text_color(rgb(c)), CREAM))
            }
            _ => shadowed(|c| small(item).text_color(rgb(c)), CREAM),
        });
    }
    row
}
const KEYS: [&str; 20] = [
    "WASD",
    "Shift",
    "Space",
    "Click",
    "Click or V",
    "Tab",
    "Enter",
    "Esc",
    "C",
    "E",
    "F",
    "G",
    "M",
    "N",
    "Q",
    "R",
    "V",
    "X",
    "Z",
    "Z / Y",
];
fn centered() -> Div {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
}
/// Writing happens at the foot of the frame, over a shadow that rises from it.
fn dock(content: Div) -> Div {
    div()
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .font_family(SANS)
        .pt(px(84.))
        .pb(px(34.))
        .flex()
        .justify_center()
        .bg(fade(
            180.,
            stop(rgba(0x0a080700), 0.),
            stop(rgba(0x0a0807f2), 0.44),
        ))
        .child(content)
}
fn notes(g: &Game, selection: Option<usize>, view: [f32; 2]) -> Div {
    let height = view[1];
    let book = &g.dialogue;
    if let Some(e) = book.page.checked_sub(1).and_then(|i| book.history.get(i)) {
        return page(
            view,
            600.,
            div()
                .gap(px(14.))
                .child(title(e.who.name(), 34.))
                .child(if e.question.is_empty() {
                    small("Reported back")
                } else {
                    small(format!("You said: {}", e.question))
                })
                .child(
                    div()
                        .id(("said", book.page))
                        .max_h(px((height - 290.).max(88.)))
                        .overflow_y_scroll()
                        .child(title(format!("“{}”", e.said), 25.).line_height(px(34.))),
                )
                .child(
                    footer()
                        .child(link(
                            "←",
                            "left",
                            if book.page == 1 { "Notes" } else { "Later" },
                        ))
                        .when(book.page < book.history.len(), |f| {
                            f.child(link("→", "right", "Earlier"))
                        })
                        .child(link("N", "n", "Resume"))
                        .child(small(format!(
                            "{} of {}, at {:02}:{:02}",
                            book.page,
                            book.history.len(),
                            e.time / 60,
                            e.time % 60
                        ))),
                ),
        );
    }
    let mut rows = div().flex().flex_col().gap(px(8.));
    // Keep the answer controls reachable with a long list of keepsakes.
    let evidence = |rows: Div| {
        div()
            .id(("evidence", g.scene_id() as usize))
            .min_h_0()
            .max_h(px((height - 330.).clamp(88., 470.)))
            .overflow_y_scroll()
            .child(rows)
    };
    let close = |label: &'static str| {
        footer()
            .child(link("N", "n", label))
            .when(!book.history.is_empty(), |f| {
                f.child(link(
                    "→",
                    "right",
                    format!("Conversations ({})", book.history.len()),
                ))
            })
    };
    if let Some(i) = g.subject() {
        let mind = &g.mind.cast[i];
        rows = rows.child(small(if mind.leverage.is_empty() {
            format!(
                "{} · Bring up a place you searched or a witness you heard. Watch where they go.",
                NAMES[i]
            )
        } else {
            format!(
                "{} · {} · Leverage used · {}",
                NAMES[i],
                mind.stage.stance(),
                mind.leverage.join(", ").replace('_', " ")
            )
        }));
        let fresh = g.unused_leverage(i);
        if !fresh.is_empty() && mind.stage != crate::mind::RevealStage::Cracked {
            rows = rows.child(
                small(format!(
                    "Leverage gathered · {}",
                    fresh.join(", ").replace('_', " ")
                ))
                .text_color(rgb(CREAM)),
            );
        }
        if g.set.memory.is_some() && mind.seed.is_none() {
            rows = rows.child(small("Tab · “Plant seed: I should stay.” Echo the thought and stir the room. Only deep ideas take root."));
        }
        for (name, mind) in NAMES.iter().zip(&g.mind.cast) {
            if let Some(seed) = &mind.seed {
                let state = if mind.is_adopted() {
                    "their own idea"
                } else if seed.layer_depth < 2 {
                    "too shallow"
                } else if seed.conviction >= 50 {
                    "taking root"
                } else {
                    "a passing thought"
                };
                rows = rows.child(small(format!(
                    "{name} · Planted in layer {} at {:02}:{:02} · {state} · “{}”",
                    seed.layer_depth,
                    seed.planted_at as u32 / 60,
                    seed.planted_at as u32 % 60,
                    seed.thesis
                )));
            }
        }
    }
    if let Some(world) = g.set.memory {
        for note in g.notes.iter().rev() {
            rows = rows.child(small(note).text_color(rgb(CREAM)));
        }
        let more = if g.dives.depth() < g.dives.limit() {
            "Face another guest and press F to go deeper."
        } else {
            g.dives.at_limit()
        };
        return page(
            view,
            600.,
            div()
                .gap(px(12.))
                .child(caption(g.dives.path_label().replace("  /  ", ", ")))
                .child(title(&world.room.title, 34.))
                .child(small(&world.hint))
                .child(title(&g.dream.mission().question, 20.).mt(px(8.)))
                .child(evidence(rows))
                .child(small(format!(
                    "{more} In play, R wakes you to {}.",
                    g.dives.parent()
                )))
                .child(close("Resume")),
        );
    }
    if let Some(c) = g.contract() {
        let hint = match g.set.depth {
            Depth::Memory => unreachable!("personal visits have no portrait contract"),
            Depth::Hotel if c.idea().is_some() => {
                "Stay close to Mira. Give her time to find Ada and choose a portrait."
            }
            Depth::Hotel => "Walk up to Mira and press F. You can wake one layer at a time with R.",
            Depth::Platform if c.idea().is_some() => "Press R to return to the wedding.",
            Depth::Platform if c.memory().is_some() => {
                "Try the timer on the tripod, the silver mirror, or the bell by the benches. Put both of them in a picture before the train leaves."
            }
            Depth::Platform => {
                "Find Ada beside the camera and press F. The Architect can delay the train."
            }
            Depth::Archive if c.memory().is_some() => "Press R to bring the memory back to Mira.",
            Depth::Archive => {
                "Ask Ada about the photographs, follow her to the cabinet, compare the prints or develop the glass plate."
            }
        };
        for note in g
            .notes
            .iter()
            .filter(|n| **n != SCRIPT.memory && **n != SCRIPT.idea)
            .take(4)
        {
            rows = rows.child(small(note));
        }
        if c.memory().is_some() {
            rows = rows.child(small(&SCRIPT.memory).text_color(rgb(CREAM)));
        }
        if c.idea().is_some() {
            rows = rows.child(small(&SCRIPT.idea).text_color(rgb(CREAM)));
        }
        let chapter = match g.set.depth {
            Depth::Memory => unreachable!("personal visits have no portrait contract"),
            Depth::Hotel => "The wedding",
            Depth::Platform => "The wedding, Mira’s platform",
            Depth::Archive => "The wedding, Mira’s platform, Ada’s archive",
        };
        return page(
            view,
            600.,
            div()
                .gap(px(14.))
                .child(caption(chapter))
                .child(title(g.goal(), 34.))
                .child(small(hint).text_color(rgb(CREAM)))
                .child(rows)
                .child(close("Resume")),
        );
    }
    for (id, a) in g.people[..NAMES.len()].iter().enumerate() {
        if let Some(job) = a.errand {
            rows = rows.child(small(format!("{}: {}", NAMES[id], job.description())));
        }
    }
    if g.notes.is_empty() {
        rows = rows.child(small(&g.dream.mission().lead));
    }
    for note in g.notes.iter().rev() {
        rows = rows.child(small(note).text_color(rgb(CREAM)));
    }
    let mut names = div().flex().gap(px(20.)).mt(px(10.));
    let clue_matches = |i: usize| -> usize {
        let name = NAMES[i];
        let initial = &name[..1];
        let last = &name[name.len() - 2..];
        g.notes
            .iter()
            .filter(|note| {
                // Skip the dreamer's own prefix ("Mira  /  ...") when counting suspect matches.
                let body = note.split_once("  /  ").map_or(note.as_str(), |(_, b)| b);
                body.contains(name)
                    || body.contains(&format!("“{initial}”"))
                    || body.contains(&format!("tagged {initial}."))
                    || body.contains(&format!("initial {initial}"))
                    || body.contains(&format!("“{last}”"))
                    || body.contains(&format!("ending in {last}"))
            })
            .count()
    };
    let best_match = (2..6).map(clue_matches).max().unwrap_or(0);
    for i in 2..6 {
        let chosen = selection == Some(i);
        let hits = clue_matches(i);
        let leading = best_match > 0 && hits == best_match;
        names = names.child(
            div()
                .id(("suspect", i))
                .flex_1()
                .pt(px(10.))
                .border_t(px(1.5))
                .border_color(rgba(if chosen {
                    0xdec08aff
                } else if leading {
                    0xdec08a80
                } else {
                    0xf6eedc34
                }))
                .text_color(rgb(if chosen { CREAM } else { DIM }))
                .hover(|d| d.text_color(rgb(0xffffff)).border_color(rgb(CREAM)))
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, press(["1", "2", "3", "4"][i - 2]))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(9.))
                        .child(serif(NAMES[i], 23.))
                        .child(caption((i - 1).to_string())),
                )
                .child(
                    small(if hits > 0 {
                        format!(
                            "{}  ·  {} {}",
                            JOBS[i],
                            hits,
                            if hits == 1 { "clue" } else { "clues" }
                        )
                    } else {
                        JOBS[i].to_owned()
                    })
                    .text_color(rgb(if leading { GOLD } else { MUTED })),
                ),
        );
    }
    let wait = g.guess_at - g.time();
    // Always in the same place, so the way out never moves.
    let answer = if wait > 0. {
        div().child(small(format!(
            "You can answer again in {:.0} s.",
            wait.ceil()
        )))
    } else if let Some(i) = selection {
        div()
            .flex()
            .child(link("↵", "enter", format!("Answer {}", NAMES[i])))
    } else {
        div().child(small("Choose a guest to answer."))
    };
    page(
        view,
        620.,
        div()
            .gap(px(12.))
            .child(title(&g.dream.mission().question, 34.))
            .when(g.can_dive(), |p| {
                p.child(small(format!(
                    "{} sedation holds {} {} of {} seconds.",
                    g.dives.loadout.selected().name(),
                    g.dives.limit(),
                    if g.dives.limit() == 1 {
                        "layer"
                    } else {
                        "layers"
                    },
                    g.dives.seconds()
                )))
            })
            .child(evidence(rows))
            .child(names)
            .child(answer)
            .child(
                close("Return to the wedding")
                    .child(small(format!("Seed {}", g.dream.seed)).ml_auto()),
            ),
    )
}
fn footer() -> Div {
    div().flex().items_center().gap(px(26.)).mt(px(10.))
}
fn print(album: &crate::present::Album, slot: usize, width: f32, caption_text: &str) -> Div {
    let Some(photo) = album[slot].as_ref() else {
        return div();
    };
    div()
        .p(px(8.))
        .bg(rgb(0xf2ead9))
        .shadow(vec![BoxShadow {
            color: rgba(0x0a080788).into(),
            offset: gpui::point(px(0.), px(6.)),
            blur_radius: px(22.),
            spread_radius: px(0.),
            inset: false,
        }])
        .flex()
        .flex_col()
        .items_center()
        .gap(px(7.))
        .child(gpui::img(photo.clone()).w(px(width)).h(px(width / 1.23)))
        .child(title(caption_text, 16.).text_color(rgb(0x28211e)))
}
pub enum Composer {
    Text(Div, Div),
    Book(Div),
}

/// Rows of the pause menu in order, by the shortcut each one sends.
pub(crate) const PAUSE_KEYS: [&str; 4] = ["escape", "g", "r", "f"];
pub(crate) struct Pause {
    pub row: usize,
    pub graphics: String,
}
/// What the host contributes around the game's own state.
pub(crate) struct Chrome {
    pub captured: bool,
    pub editor: Option<Composer>,
    pub pause: Option<Pause>,
    pub meter: Option<Div>,
}

const CONTROLS: [(&str, &str); 12] = [
    ("WASD", "Walk"),
    ("Shift", "Sprint"),
    ("Space", "Jump"),
    ("C", "Duck"),
    ("E", "Talk or use"),
    ("Tab", "Architect"),
    ("N", "Notes"),
    ("Q", "Pick up"),
    ("V", "Use item"),
    ("X", "Stow item"),
    ("Z / Y", "Undo, redo"),
    ("M", "Mute"),
];

fn save_warning() -> Div {
    small("Run history is not saving. Check disk space.").text_color(rgb(WARN))
}

fn pause_menu(g: &Game, menu: &Pause, view: [f32; 2], label: String) -> Div {
    let item = |at: usize, cap, text: &str| {
        row(cap, PAUSE_KEYS[at], text, 29., menu.row == at)
            .when(menu.row == at, |d| d.child(mark()))
    };
    let mut controls = div()
        .flex()
        .flex_wrap()
        .gap_y(px(8.))
        .pt(px(20.))
        .mt(px(22.))
        .border_t_1()
        .border_color(rgba(0xf6eedc1f));
    for (key, action) in CONTROLS {
        controls = controls.child(
            div()
                .w(relative(0.333))
                .flex()
                .items_baseline()
                .child(caption(key).w(px(56.)).flex_none())
                .child(small(action)),
        );
    }
    let footer_label = label
        .replace("   ·   ", " · ")
        .replace("    ·    ", " · ")
        .replace("   ", " ");
    page(
        view,
        580.,
        div()
            .child(small(format!("{}, paused", g.title())).mb(px(12.)))
            .child(item(0, "Esc", "Resume"))
            .child(item(1, "G", "Graphics").child(small(&menu.graphics).ml_auto()))
            .child(
                item(2, "R", "New extraction")
                    .child(small("Leaves this dream").text_color(rgb(DIM)).ml_auto()),
            )
            .child(
                item(
                    3,
                    "F",
                    if g.frame.is_some() {
                        "Restart In the Frame"
                    } else {
                        "In the Frame"
                    },
                )
                .child(small("Leaves this dream").text_color(rgb(DIM)).ml_auto()),
            )
            .child(controls)
            .child(small(footer_label).text_color(rgb(DIM)).mt(px(20.)))
            .when(g.save_issue, |p| p.child(save_warning().mt(px(6.)))),
    )
}

fn ending(g: &Game, [width, height]: [f32; 2], album: &crate::present::Album) -> Div {
    let printed = g.r.outcome == 1 && g.frame.is_some() && album.iter().all(Option::is_some);
    let w = (width * 0.39).min((height - 260.) * 1.23).min(525.);
    let heading = g.ending().replace("  /  ", ": ");
    let heading_size = if printed {
        28_f32.min(width * 0.03)
    } else {
        48.
    };
    centered()
        .font_family(SANS)
        .flex_col()
        .gap(px(16.))
        .bg(rgba(0x0a0807cc))
        .text_center()
        .when(printed, |end| {
            end.child(
                div()
                    .flex()
                    .gap(px(18.))
                    .child(print(album, 1, w, "The last train"))
                    .child(print(album, 0, w, "After the vows")),
            )
        })
        .when(!printed, |end| {
            end.child(shadowed(|c| small(g.title()).text_color(rgb(c)), MUTED))
        })
        .child(
            shadowed(|c| title(&heading, heading_size).text_color(rgb(c)), CREAM)
                .max_w(px((width - 80.).min(760.))),
        )
        .when_some(g.dives.reward.as_ref(), |p, line| {
            let line = credit(line);
            p.child(shadowed(|c| caption(&line).text_color(rgb(c)), GOLD))
        })
        .child(
            div()
                .flex()
                .gap(px(42.))
                .mt(px(10.))
                .child(row("↵", "enter", "Next extraction", 23., true))
                .child(row("F", "f", "In the Frame", 23., false)),
        )
        .when(g.save_issue, |p| p.child(save_warning()))
}

/// The subconscious in words, with their colour and how strongly red closes
/// in from the edges of the frame.
fn mood(tension: i32, hunted: bool) -> (&'static str, u32, u32) {
    match tension {
        _ if hunted => ("The subconscious is hunting you", WARN, 0x54),
        CHALLENGE.. => ("The subconscious is angry", WARN, 0x36),
        WATCH.. => ("The subconscious is suspicious", 0xe0aa77, 0x1e),
        1.. => ("The subconscious is uneasy", GOLD, 0),
        _ => ("The subconscious is calm", MUTED, 0),
    }
}
/// Hairline indicator shown only once the dream begins pushing back.
fn anger(tension: i32, ink: u32) -> Div {
    let at = |percent: i32| relative(percent.clamp(0, 100) as f32 / 100.);
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(
            div()
                .relative()
                .w(px(148.))
                .h(px(2.))
                .bg(rgba(0xf6eedc38))
                .child(div().h_full().w(at(tension)).bg(rgb(ink)))
                .child(
                    div()
                        .absolute()
                        .left(at(HUNT))
                        .top(px(-3.))
                        .w(px(1.5))
                        .h(px(8.))
                        .bg(rgba(0xf6eedcb8)),
                ),
        )
        .child(shadowed(
            |c| {
                small(format!("{tension}%"))
                    .text_size(px(13.))
                    .text_color(rgb(c))
            },
            ink,
        ))
}

fn split_speaker(line: &str) -> Option<(&str, &str)> {
    let (head, rest) = line
        .split_once("    ")
        .or_else(|| line.split_once("   …").map(|(who, _)| (who, "…")))?;
    (NAMES.contains(&head) || head == "Architect").then_some((head, rest.trim()))
}

fn guest_prompt(g: &Game, i: usize) -> Div {
    let name = NAMES[i];
    let role = g.role(i);
    let hint = g.focus_hint(i).trim();
    let mut row = div()
        .flex()
        .flex_wrap()
        .items_baseline()
        .justify_center()
        .gap_x(px(18.))
        .gap_y(px(2.))
        .child(
            div()
                .flex()
                .items_baseline()
                .gap(px(8.))
                .child(shadowed(|c| serif(name, 18.).text_color(rgb(c)), CREAM))
                .child(shadowed(|c| small(role).text_color(rgb(c)), MUTED)),
        );
    if !hint.is_empty() {
        row = row.child(hints(hint));
    }
    row
}

pub(crate) fn overlay(
    g: &Game,
    [width, height]: [f32; 2],
    chrome: Chrome,
    album: &crate::present::Album,
    company: &crate::bridge::Company,
) -> Div {
    let mut hud = div()
        .absolute()
        .inset_0()
        .font_family(SANS)
        .text_color(rgb(CREAM));
    if g.r.outcome != 0 {
        return hud.child(ending(g, [width, height], album));
    }
    if let Mode::Notes(selection) = g.mode {
        return hud.child(notes(g, selection, [width, height]));
    }
    if g.mode == Mode::Paused {
        return match chrome.pause {
            Some(menu) => hud.child(pause_menu(g, &menu, [width, height], company.label())),
            None => hud,
        };
    }
    let secs = (g.r.deadline - g.r.ticks + 29).max(0) / 30;
    let danger = g.hunted();
    let tense = g.r.tension > 0 || danger;
    let (feeling, ink, red) = mood(g.r.tension, danger);
    // A reading appears once it has something to say.
    let anxiety = |i: usize| {
        (g.people[i].anxiety > 0).then(|| format!("{} {}%", NAMES[i], g.people[i].anxiety))
    };
    let state = if danger {
        Some(format!("Hits {}/3", g.hits))
    } else if let Some(world) = g.set.memory {
        Some(format!(
            "{}, layer {} of {}",
            world.room.host,
            g.dives.depth(),
            g.dives.limit()
        ))
    } else {
        anxiety(if g.set.depth == Depth::Archive { 2 } else { 0 })
    };
    let status_ink = if danger || g.mood.fire || g.r.tension >= WATCH {
        WARN
    } else if tense {
        GOLD
    } else {
        MUTED
    };
    let low_memory_time = !g.sandbox && g.set.memory.is_some() && g.frame.is_none() && secs <= 15;
    let time_ink = if low_memory_time && secs <= 5 {
        WARN
    } else if low_memory_time {
        GOLD
    } else {
        CREAM
    };
    let time = if g.sandbox {
        "Sandbox".into()
    } else if g.frame.is_some() {
        g.station_label().unwrap_or_else(|| match g.set.depth {
            Depth::Hotel => "I".into(),
            _ => "III".into(),
        })
    } else {
        format!("{:02}:{:02}", secs / 60, secs % 60)
    };
    let status_text = g.status().to_owned();
    let summary = glow()
        .debug_selector(|| "summary".into())
        .flex()
        .flex_col()
        .gap(px(1.))
        .child(
            div()
                .flex()
                .items_baseline()
                .gap(px(12.))
                .child(shadowed(|c| title(&time, 26.).text_color(rgb(c)), time_ink))
                .when(g.mood.time_scale != 1., |row| {
                    let rate = format!("{:.2}×", g.mood.time_scale);
                    row.child(shadowed(|c| caption(&rate).text_color(rgb(c)), GOLD))
                })
                .child(shadowed(
                    |c| small(&status_text).text_color(rgb(c)),
                    status_ink,
                )),
        )
        .when(tense, |s| {
            s.child(shadowed(|c| serif(feeling, 17.).text_color(rgb(c)), ink))
                .child(anger(g.r.tension, ink))
        })
        .when_some(state, |s, state| {
            s.child(shadowed(
                |c| small(&state).text_color(rgb(c)),
                if danger { ink } else { CREAM },
            ))
        })
        .when_some(
            g.alarm.as_ref().filter(|(until, _)| *until > g.ui_time()),
            |s, (_, reason)| {
                let text = reason.replace("   ·   ", ", ");
                s.child(shadowed(|c| caption(&text).text_color(rgb(c)), GOLD))
            },
        )
        .when_some(g.pressure_hint(), |s, hint| {
            s.child(hints(hint).justify_start())
        })
        .when(g.save_issue, |s| s.child(save_warning()));
    let objective_hint = if g.set.memory.is_some() {
        Some(if g.has_sealed_safe() {
            "Tab   Crack safe     R   Wake     N   Notes"
        } else if g.dives.depth() < g.dives.limit() {
            "F   Dive deeper     R   Wake     N   Notes"
        } else {
            "R   Wake     N   Notes"
        })
    } else if g.sandbox {
        Some("Tab   Architect     G   Graphics & Lens     F   Enter a dream")
    } else if g.can_dive() {
        Some(if g.notes.len() >= 2 {
            "F   Enter a dream     N   Extract / Notes"
        } else {
            "F   Enter a dream     N   Notes"
        })
    } else if g.frame.is_some() && g.set.depth != Depth::Hotel {
        Some("R   Wake     N   Notes")
    } else if g.ui_time() < 12. && g.dialogue.history.is_empty() && g.notes.is_empty() {
        Some("N   Notes")
    } else {
        None
    };
    let goal = g.goal().to_owned();
    let objective = glow()
        .debug_selector(|| "objective".into())
        .flex()
        .flex_col()
        .items_end()
        .gap(px(3.))
        .text_right()
        .child(
            shadowed(|c| title(&goal, 19.).text_color(rgb(c)), CREAM)
                .max_w(px((width * 0.38).min(380.))),
        )
        .when_some(objective_hint, |o, text| {
            o.child(hints(text).justify_end().opacity(0.88))
        });
    let work = company.construction(g);
    let chatting = matches!(g.mode, Mode::Chat(_));
    // Everything in the upper corners stacks in one of two columns. A tall
    // status panel pushes its neighbours down instead of covering them.
    let column = || {
        div()
            .max_w(px(width * 0.5 - 32.))
            .flex()
            .flex_col()
            .gap(px(16.))
    };
    let left = column().items_start().child(summary).when_some(
        (g.mode != Mode::Chat(Channel::Architect))
            .then(|| architect::progress(g, &work, [width, height]))
            .flatten(),
        |c, progress| c.child(progress.debug_selector(|| "progress".into())),
    );
    let right = column()
        .items_end()
        .child(objective)
        .when_some(chrome.meter, |c, meter| {
            c.child(meter.debug_selector(|| "meter".into()))
        })
        .when(
            !chatting
                && g.set.depth == Depth::Platform
                && album[1].is_some()
                && g.contract().is_some_and(|c| c.idea().is_some()),
            |c| c.child(print(album, 1, (width * 0.17).min(224.), "The last train")),
        );
    let prompt = if g.optical_power() > 1. {
        let action = g.mechanism_label().map_or_else(
            || "E   Lower lens".to_string(),
            |label| format!("E   {label}     Esc   Lower lens"),
        );
        Some(hints(&format!("{}     {action}", g.lens_label())))
    } else if g.excursion.is_none()
        && let Some(label) = g
            .mechanism_label()
            .or_else(|| g.fixture().map(|(_, label)| label))
    {
        Some(hints(&format!("E   {label}")))
    } else {
        g.focus().map(|i| guest_prompt(g, i))
    };
    let caption_size = if height < 620. {
        18.
    } else if height >= 960. {
        26.
    } else {
        24.
    };
    let caption_leading = caption_size * if height < 620. { 1.22 } else { 1.30 };
    let dialogue = (g.ui_time() < g.until && !g.speech.is_empty()).then(|| {
        let mut box_div = div()
            .max_w(px((width - 88.).min(660.)))
            .flex()
            .flex_col()
            .items_center()
            .text_center();
        for (i, line) in g.speech.lines().enumerate() {
            if i == 0 {
                if let Some((speaker, spoken)) = split_speaker(line) {
                    box_div = box_div
                        .child(shadowed(
                            |c| caption(speaker).text_size(px(13.5)).text_color(rgb(c)),
                            GOLD,
                        ))
                        .child(
                            shadowed(
                                |c| {
                                    title(spoken, caption_size)
                                        .line_height(px(caption_leading))
                                        .text_color(rgb(c))
                                },
                                CREAM,
                            )
                            .mt(px(2.)),
                        );
                } else {
                    box_div = box_div.child(shadowed(
                        |c| {
                            title(line, caption_size)
                                .line_height(px(caption_leading))
                                .text_color(rgb(c))
                        },
                        CREAM,
                    ));
                }
            } else if line
                .split_once("   ")
                .is_some_and(|(key, _)| KEYS.contains(&key.trim()))
            {
                box_div = box_div.child(hints(line).mt(px(6.)));
            } else {
                box_div =
                    box_div.child(shadowed(|c| small(line).text_color(rgb(c)), MUTED).mt(px(4.)));
            }
        }
        box_div
    });
    let controls = controls_hint(g, chrome.captured);
    // Keep the frame clear. Only feather the bottom when words sit over it.
    let edge = |angle, h: f32, depth: u32| {
        div().absolute().left_0().right_0().h(px(h)).bg(fade(
            angle,
            stop(rgba(0x0a080700 | depth), 0.),
            stop(rgba(0x0a080700), 1.),
        ))
    };
    hud = hud.child(edge(180., 88., 0x4c).top_0());
    if !chatting && (dialogue.is_some() || prompt.is_some() || controls.is_some()) {
        let depth = if dialogue.is_some() { 0x74 } else { 0x46 };
        hud = hud.child(edge(0., 148., depth).bottom_0());
    }
    if red > 0 {
        let side = |angle| {
            div().absolute().bg(fade(
                angle,
                stop(rgba(0x6e101500 | red), 0.),
                stop(rgba(0x6e101500), 1.),
            ))
        };
        hud = hud
            .child(side(180.).top_0().left_0().right_0().h(relative(0.16)))
            .child(side(0.).bottom_0().left_0().right_0().h(relative(0.16)))
            .child(side(90.).left_0().top_0().bottom_0().w(relative(0.11)))
            .child(side(270.).right_0().top_0().bottom_0().w(relative(0.11)));
    }
    hud = hud.child(
        div()
            .absolute()
            .top(px(22.))
            .left(px(28.))
            .right(px(28.))
            .flex()
            .justify_between()
            .items_start()
            .child(left)
            .child(right),
    );
    if let Mode::Chat(who) = g.mode {
        let previous = g.dialogue.context(who);
        let editing = who == Channel::Architect;
        let active = editing && work.iter().any(|r| r.ticket.is_some());
        let receipt = previous.starts_with("Queued ")
            || previous.starts_with("Preparing ")
            || previous.starts_with('#');
        let (editor, help) = match chrome.editor {
            Some(Composer::Book(study)) => return hud.child(dock(study)),
            Some(Composer::Text(editor, help)) => (editor, help),
            None => return hud,
        };
        return hud.child(dock(
            div()
                .debug_selector(|| "composer".into())
                .w(px((width - 64.).min(680.)))
                .child(caption(
                    if let Channel::Guest(i) = who
                        && g.defends(i)
                    {
                        format!(
                            "Talk to {}  ·  {}",
                            who.name(),
                            g.mind.cast[i].stage.stance()
                        )
                    } else if editing {
                        "Tell the Architect".into()
                    } else {
                        format!("Talk to {}", who.name())
                    },
                ))
                .when(active, |p| p.child(architect::orders(g, &work, height)))
                .when(!previous.is_empty() && !(editing && receipt), |p| {
                    p.child(
                        if editing {
                            small(previous)
                        } else {
                            serif(format!("“{previous}”"), 16.).text_color(rgb(MUTED))
                        }
                        .line_clamp(if active { 2 } else { 4 })
                        .mt(px(6.)),
                    )
                })
                .child(editor.border_b_1().border_color(rgba(0xdec08a66)))
                .child(help),
        ));
    }
    if chrome.captured {
        hud = hud.child(
            centered().child(
                div()
                    .size(px(3.))
                    .bg(rgba(0xf6eedc8c))
                    .rounded_full()
                    .shadow(vec![BoxShadow {
                        color: rgba(0x0a0807b0).into(),
                        offset: Default::default(),
                        blur_radius: px(3.),
                        spread_radius: px(0.5),
                        inset: false,
                    }]),
            ),
        );
    }
    // Prompt, speech and controls share a column. The reserved heights keep
    // the prompt still when a short line comes and goes beneath it.
    hud.child(
        div()
            .absolute()
            .bottom(px(20.))
            .left(px(28.))
            .right(px(28.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(12.))
            .when_some(prompt, |c, row| {
                c.child(glow().debug_selector(|| "prompt".into()).child(row))
            })
            .child(
                div()
                    .min_h(px(52.))
                    .flex()
                    .flex_col()
                    .justify_end()
                    .when_some(dialogue, |c, d| {
                        c.child(d.debug_selector(|| "dialogue".into()))
                    }),
            )
            .child(div().min_h(px(20.)).when_some(controls, |c, text| {
                c.child(
                    glow()
                        .debug_selector(|| "controls".into())
                        .child(hints(&text).opacity(0.88)),
                )
            })),
    )
}

fn controls_hint(g: &Game, captured: bool) -> Option<String> {
    const LEAVE: &str = "E   Return     Tab   Architect";
    if let Some(hint) = g.grip_hint().or_else(|| g.equipment.hint()) {
        return Some(hint);
    }
    let Some(e) = &g.excursion else {
        let settled = g.ui_time() > 8. || !g.notes.is_empty() || !g.dialogue.history.is_empty();
        return g
            .alignment_camera()
            .and_then(|c| g.queue.sight_hint(c))
            .or(match (captured, settled) {
            (true, true) => None,
            (false, true) => Some("Click   Look     Esc   Pause".into()),
            (true, false) => Some(
                "WASD   Walk     Shift   Sprint     E   Talk     Tab   Architect     Esc   Pause"
                    .into(),
            ),
            (false, false) => Some(
                "Click   Look     WASD   Walk     E   Talk     Tab   Architect     Esc   Pause"
                    .into(),
            ),
        });
    };
    Some(if e.on_stair() {
        format!("Endless stair   ·   {:+.1} m     {LEAVE}", e.climb)
    } else if let Some(hint) = e.lift_hint() {
        format!("{hint}     {LEAVE}")
    } else if e.on_mezzanine() {
        format!("Mirrored ballroom     {LEAVE}")
    } else if e.on_strata() {
        format!("Three galleries     {LEAVE}")
    } else if e.on_ribbon() {
        format!("Möbius walk   ·   {} turns     {LEAVE}", e.circuits().abs())
    } else if e.by_waterwheel() {
        format!("Q   Reverse water     {LEAVE}")
    } else if let Some(cue) = g.alignment_camera().and_then(|c| g.queue.sight_hint(c)) {
        format!("{cue}     E   Return")
    } else {
        LEAVE.into()
    })
}

// GPUI records element bounds only in debug builds.
#[cfg(all(test, feature = "ui-checks", debug_assertions))]
mod tests {
    use super::*;
    use crate::bridge::Company;
    use gpui::{Context, Render, TestAppContext, VisualTestContext, size};

    struct Probe {
        game: Game,
        company: Company,
    }
    impl Render for Probe {
        fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let view = window.viewport_size();
            overlay(
                &self.game,
                [view.width.into(), view.height.into()],
                Chrome {
                    captured: false,
                    editor: None,
                    pause: None,
                    meter: Some(div().w(px(258.)).h(px(32.))),
                },
                &[None, None],
                &self.company,
            )
        }
    }

    // Fill every slot at once: a status panel with an alarm and a warning,
    // two Architect orders, the frame meter, a guest prompt and long speech.
    #[gpui::test]
    fn a_crowded_hud_never_overlaps_itself(cx: &mut TestAppContext) {
        let mut game = Game::new(613998).unwrap();
        game.start();
        crate::playtest::face_actor(&mut game, 0).unwrap();
        for request in [
            "in 10 seconds make it snow",
            "in 40 seconds make it midnight",
        ] {
            game.queue_request(request, false).unwrap().unwrap();
        }
        // Angry enough to be hunted, which fills the most lines.
        game.raise_alarm(85, 8, "Test");
        assert!(game.hunted());
        game.alarm = Some((f32::MAX, "+40   ·   37 guests saw it".into()));
        game.save_issue = true;
        game.speech = "Mira keeps looking at the door. ".repeat(9) + "\nAsk again later.";
        game.until = f32::MAX;
        let company = Company::new(&crate::data::Resources::locate().unwrap(), true);
        let (_, cx) = cx.add_window_view(|_, _| Probe { game, company });
        let cx: &mut VisualTestContext = cx;
        for (w, h) in [
            (750., 500.),
            (900., 620.),
            (1024., 640.),
            (1280., 800.),
            (2560., 1080.),
        ] {
            cx.simulate_resize(size(px(w), px(h)));
            cx.run_until_parked();
            let slots = [
                "summary",
                "progress",
                "objective",
                "meter",
                "prompt",
                "dialogue",
                "controls",
            ]
            .map(|name| (name, cx.debug_bounds(name).expect(name)));
            for (i, (name, a)) in slots.iter().enumerate() {
                assert!(
                    a.left() >= px(0.)
                        && a.top() >= px(0.)
                        && a.right() <= px(w)
                        && a.bottom() <= px(h),
                    "{name} leaves a {w}×{h} window: {a:?}"
                );
                for (other, b) in &slots[i + 1..] {
                    assert!(
                        !a.intersects(b),
                        "{name} covers {other} at {w}×{h}: {a:?} {b:?}"
                    );
                }
            }
        }
    }
}
