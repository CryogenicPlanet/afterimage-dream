//! Resolution-independent GPUI overlay. The game never bakes text into the
//! camera texture so retina text stays sharp when the scene budget changes.
mod architect;

#[derive(Clone, Debug, PartialEq, gpui::Action)]
#[action(no_json)]
pub struct CancelEdit(pub crate::construction::Ticket);
use crate::journey::SCRIPT;
use crate::{
    data::{JOBS, NAMES},
    game::{Channel, Game, Mode},
};
use dream_layers::Depth;
use gpui::{Div, FontWeight, div, prelude::*, px, rgb, rgba};

pub(crate) const CREAM: u32 = 0xfff5df;
pub(crate) const GOLD: u32 = 0xf7c988;
pub(crate) const MUTED: u32 = 0xd4c5ca;
const PANEL: u32 = 0x100c1cdd;
#[cfg(target_os = "macos")]
const SERIF: &str = "Baskerville";
#[cfg(not(target_os = "macos"))]
const SERIF: &str = "DejaVu Serif";

pub(crate) fn small(text: impl Into<String>) -> Div {
    div()
        .text_color(rgb(MUTED))
        .text_size(px(13.))
        .line_height(px(18.))
        .child(text.into())
}
pub(crate) fn caption(text: impl Into<String>) -> Div {
    div()
        .text_color(rgb(GOLD))
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(12.))
        .line_height(px(17.))
        .child(text.into())
}
pub(crate) fn title(text: impl Into<String>, size: f32) -> Div {
    div()
        .font_family(SERIF)
        .text_color(rgb(CREAM))
        .text_size(px(size))
        .line_height(px(size * 1.21))
        .child(text.into())
}
fn panel() -> Div {
    div()
        .rounded(px(5.))
        .bg(rgba(PANEL))
        .border_1()
        .border_color(rgba(0xf6c28c42))
        .px(px(16.))
        .py(px(10.))
}
fn centered() -> Div {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
}
fn bottom(y: f32) -> Div {
    div()
        .absolute()
        .bottom(px(y))
        .left_0()
        .right_0()
        .flex()
        .justify_center()
}
fn notes(g: &Game, selection: Option<usize>, width: f32, height: f32) -> Div {
    let book = &g.dialogue;
    if let Some(e) = book.page.checked_sub(1).and_then(|i| book.history.get(i)) {
        let older = if book.page < book.history.len() {
            "        →   Earlier"
        } else {
            ""
        };
        return centered().bg(rgba(0x050414b0)).child(
            panel()
                .w(px(568_f32.min(width - 40.)))
                .p(px(26.))
                .bg(rgb(0x181322))
                .flex()
                .flex_col()
                .gap(px(14.))
                .child(caption(format!(
                    "CONVERSATIONS     /     {} OF {}      ·      {:02}:{:02}",
                    book.page,
                    book.history.len(),
                    e.time / 60,
                    e.time % 60
                )))
                .child(if e.question.is_empty() {
                    small("Reported back")
                } else {
                    small(format!("You      {}", e.question))
                })
                .child(title(e.who.name(), 23.))
                .child(title(format!("“{}”", e.said), 22.).mb(px(10.)))
                .child(caption(format!(
                    "←   {}{older}         N   Resume",
                    if book.page == 1 { "Notes" } else { "Later" }
                ))),
        );
    }
    let ledger = |view: Div| {
        if book.history.is_empty() {
            view
        } else {
            view.child(caption(format!("→    Conversations   ({})", book.history.len())).mt(px(4.)))
        }
    };
    let mut rows = div().flex().flex_col().gap(px(7.));
    // Keep the answer controls reachable with a long list of keepsakes.
    let evidence = |rows: Div| {
        div()
            .id(("evidence", g.scene_id() as usize))
            .min_h_0()
            .max_h(px((height - 322.).clamp(88., 470.)))
            .overflow_y_scroll()
            .child(ledger(rows))
    };
    if let Some(world) = g.set.memory {
        for note in g.notes.iter().rev() {
            rows = rows.child(small(format!("•    {note}")).text_color(rgb(CREAM)));
        }
        let more = if g.dives.depth() < g.dives.limit() {
            "Face another guest and press F to go deeper."
        } else {
            g.dives.at_limit()
        };
        return centered().bg(rgba(0x050414a8)).child(
            panel()
                .w(px(576_f32.min(width - 40.)))
                .p(px(23.))
                .bg(rgb(0x181322))
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(caption(format!(
                    "{}     ·     CLOCKS PAUSED",
                    g.dives.path_label()
                )))
                .child(title(&world.room.title, 28.))
                .child(small(&world.hint))
                .child(caption(&g.dream.mission().question))
                .child(evidence(rows))
                .child(small(more))
                .child(caption(format!(
                    "N    Resume       ·       R    Wake to {} during play",
                    g.dives.parent()
                ))),
        );
    }
    if let Some(c) = g.contract() {
        let hint = match g.set.depth {
            Depth::Memory => unreachable!("personal visits have no portrait contract"),
            Depth::Hotel if c.idea().is_some() => {
                "Stay close to Mira. Give her time to find Ada and choose a portrait."
            }
            Depth::Hotel => "Walk up to Mira and press F. You can wake one layer at a time with R.",
            Depth::Platform if c.idea().is_some() => "R   Return to the wedding",
            Depth::Platform if c.memory().is_some() => {
                "Try the timer on the tripod, the silver mirror, or the bell by the benches. Put both of them in a picture before the train leaves."
            }
            Depth::Platform => {
                "Find Ada beside the camera and press F. The Architect can delay the train."
            }
            Depth::Archive if c.memory().is_some() => "R   Bring the memory back to Mira",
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
            Depth::Hotel => "THE WEDDING",
            Depth::Platform => "WEDDING     /     MIRA’S PLATFORM",
            Depth::Archive => "WEDDING     /     MIRA’S PLATFORM     /     ADA’S ARCHIVE",
        };
        return centered().bg(rgba(0x050414aa)).child(
            panel()
                .w(px(568_f32.min(width - 40.)))
                .p(px(25.))
                .bg(rgb(0x181322))
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(caption(chapter))
                .child(title(g.goal(), 27.))
                .child(small(hint).text_color(rgb(CREAM)))
                .child(ledger(rows))
                .child(caption("N    Resume        ·        Clocks paused")),
        );
    }
    for (id, a) in g.people[..NAMES.len()].iter().enumerate() {
        if let Some(job) = a.errand {
            rows = rows.child(small(format!(
                "{}    ·    {}",
                NAMES[id],
                job.description()
            )));
        }
    }
    if g.notes.is_empty() {
        rows = rows.child(small(&g.dream.mission().lead));
    }
    for note in g.notes.iter().rev() {
        rows = rows.child(small(format!("•    {note}")).text_color(rgb(CREAM)));
    }
    let mut names = div().flex().gap(px(6.)).w_full();
    for i in 2..6 {
        let chosen = selection == Some(i);
        names = names.child(
            div()
                .flex_1()
                .px(px(10.))
                .py(px(9.))
                .rounded(px(3.))
                .border_1()
                .border_color(rgba(if chosen { 0xf1be7dff } else { 0xf2b67138 }))
                .bg(rgba(if chosen { 0x6d412eff } else { 0x281e2fff }))
                .child(caption(format!("{}    {}", i - 1, NAMES[i])))
                .child(small(JOBS[i])),
        );
    }
    let wait = g.guess_at - g.time();
    let hint = if wait > 0. {
        format!(
            "Choose again in {:.0} s.  Press N to return to the wedding.",
            wait.ceil()
        )
    } else if selection.is_some() {
        "Enter   Confirm answer               N   Return to the wedding".into()
    } else {
        "1 – 4   Select a guest               N   Return to the wedding".into()
    };
    centered().bg(rgba(0x050414a8)).child(
        panel()
            .w(px(588_f32.min(width - 40.)))
            .p(px(23.))
            .bg(rgb(0x181322))
            .flex()
            .flex_col()
            .gap(px(15.))
            .child(caption(format!(
                "FIELD NOTES     /     CLOCK PAUSED     ·     SEED {}",
                g.dream.seed
            )))
            .child(title(&g.dream.mission().question, 26.))
            .when(g.can_dive(), |p| {
                p.child(small(format!(
                    "F   Enter a dream   ·   {} sedation   ·   {} {}   /   {}s each",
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
            .child(small(hint)),
    )
}
fn print(album: &crate::present::Album, slot: usize, width: f32, caption_text: &str) -> Div {
    let Some(photo) = album[slot].as_ref() else {
        return div();
    };
    div()
        .p(px(7.))
        .bg(rgb(0xf2e7d1))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(6.))
        .child(gpui::img(photo.clone()).w(px(width)).h(px(width / 1.23)))
        .child(title(caption_text, 16.).text_color(rgb(0x3c2830)))
}
pub enum Composer {
    Text(Div, Div),
    Book(Div),
}

pub fn overlay(
    g: &Game,
    [width, height]: [f32; 2],
    captured: bool,
    editor: Option<Composer>,
    pause_graphics: Option<Div>,
    album: &crate::present::Album,
    company: &crate::bridge::Company,
) -> Div {
    let mut hud = div().absolute().inset_0().text_color(rgb(CREAM));
    if g.save_issue {
        hud = hud.child(
            div().absolute().left(px(18.)).bottom(px(42.)).child(
                panel()
                    .child(caption("Run history incomplete"))
                    .child(small("Check disk space and permissions.")),
            ),
        );
    }
    if g.r.outcome == 1 && g.frame.is_some() && album.iter().all(Option::is_some) {
        let w = (width * 0.39).min((height - 205.) * 1.23).min(525.);
        return hud.child(
            centered().bg(rgba(0x090614ca)).child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(16.))
                    .child(caption("IN THE FRAME"))
                    .child(
                        div()
                            .flex()
                            .gap(px(15.))
                            .child(print(album, 1, w, "The last train"))
                            .child(print(album, 0, w, "After the vows")),
                    )
                    .child(title(g.ending(), if width < 940. { 23. } else { 29. }))
                    .when_some(g.dives.reward.as_ref(), |p, line| p.child(caption(line)))
                    .child(small("Enter   Next extraction        F   In the Frame")),
            ),
        );
    }
    if g.r.outcome != 0 {
        return hud.child(
            centered().bg(rgba(0x090614a4)).child(
                panel()
                    .text_center()
                    .p(px(28.))
                    .child(caption(g.title()))
                    .child(title(g.ending(), 34.).my(px(12.)))
                    .when_some(g.dives.reward.as_ref(), |p, line| p.child(caption(line)))
                    .child(small("Enter   Next extraction        F   In the Frame")),
            ),
        );
    }
    if let Mode::Notes(selection) = g.mode {
        return hud.child(notes(g, selection, width, height));
    }
    if g.mode == Mode::Paused {
        let Some(button) = pause_graphics else {
            return hud;
        };
        return hud.child(
            centered().bg(rgba(0x090614a8)).child(
                panel()
                    .text_center()
                    .p(px(28.))
                    .child(caption("PAUSED"))
                    .child(title(g.title(), 34.).my(px(12.)))
                    .child(small("WASD   Walk       Shift   Sprint       C   Duck       Space   Jump"))
                    .child(
                        small("E   Talk      Tab   Architect      N   Notes      M   Mute      Z / Y   Undo / Redo")
                            .mb(px(14.)),
                    )
                    .child(div().flex().justify_center().mb(px(16.)).child(button))
                    .child(caption("Click to resume      ·      R   New extraction"))
                    .child(small("F   Start In the Frame   ·   Three layers").mt(px(10.)))
                    .child(small(company.label()).mt(px(16.))),
            ),
        );
    }
    let secs = (g.r.deadline - g.r.ticks + 29).max(0) / 30;
    let danger = g.hunted();
    let state = if danger {
        format!("Hits  {}/3", g.hits)
    } else if let Some(world) = g.set.memory {
        format!(
            "{}   ·   Layer {}/{}",
            world.room.host,
            g.dives.depth(),
            g.dives.limit()
        )
    } else if g.set.depth == Depth::Archive {
        format!("Ada  {}%", g.people[2].anxiety)
    } else {
        format!("Mira  {}%", g.people[0].anxiety)
    };
    let alert = if danger || g.mood.fire || g.r.tension >= crate::vigilance::WATCH {
        0xff927d
    } else {
        GOLD
    };
    let time = if g.frame.is_some() {
        g.station_label().unwrap_or_else(|| match g.set.depth {
            Depth::Hotel => "I".into(),
            _ => "III".into(),
        })
    } else {
        format!("{:02}:{:02}", secs / 60, secs % 60)
    };
    let summary = panel()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(14.))
                .child(title(time, 24.))
                .when(g.mood.time_scale != 1., |row| {
                    row.child(caption(format!("{:.2}×", g.mood.time_scale)))
                })
                .child(caption(g.status().to_uppercase()).text_color(rgb(alert))),
        )
        .child(small(format!(
            "Dream  {}%      ·      {state}",
            g.r.tension
        )))
        .when_some(
            g.alarm.as_ref().filter(|(until, _)| *until > g.ui_time()),
            |panel, (_, reason)| panel.child(small(reason).text_color(rgb(GOLD))),
        )
        .when_some(g.pressure_hint(), |panel, hint| {
            panel.child(small(hint).text_color(rgb(alert)))
        });
    let objective = panel()
        .child(title(g.goal(), 20.))
        .child(small(if g.set.memory.is_some() {
            if g.dives.depth() < g.dives.limit() {
                "F   Dive deeper     R   Wake     N   Notes"
            } else {
                "R   Wake     N   Notes"
            }
        } else if g.can_dive() {
            "F   Enter a dream      N   Notes & answer"
        } else if g.frame.is_none() {
            "N     Notes & answer"
        } else if g.set.depth == Depth::Hotel {
            "N     Notes"
        } else {
            "N     Notes       R     Wake"
        }));
    hud = hud.child(
        div()
            .absolute()
            .top(px(20.))
            .left(px(24.))
            .right(px(24.))
            .flex()
            .justify_between()
            .items_start()
            .child(summary)
            .child(objective),
    );
    let work = company.construction(g);
    if g.mode != Mode::Chat(Channel::Architect)
        && let Some(progress) = architect::progress(g, &work, width)
    {
        hud = hud.child(progress);
    }
    if let Mode::Chat(who) = g.mode {
        let previous = g.dialogue.context(who);
        let editing = who == Channel::Architect;
        let active = editing && work.iter().any(|r| r.ticket.is_some());
        let receipt = previous.starts_with("Queued ")
            || previous.starts_with("Preparing ")
            || previous.starts_with('#');
        let (editor, help) = match editor {
            Some(Composer::Book(card)) => return hud.child(bottom(26.).child(card)),
            Some(Composer::Text(editor, help)) => (editor, help),
            None => return hud,
        };
        return hud.child(
            bottom(40.).child(
                panel()
                    .w(px((width - 64.).min(680.)))
                    .bg(rgb(0x181322))
                    .child(caption(if who == Channel::Architect {
                        "PRIVATE   /   ARCHITECT".into()
                    } else {
                        format!("TALK TO {}", who.name().to_uppercase())
                    }))
                    .when(active, |p| p.child(architect::orders(g, &work, height)))
                    .when(!previous.is_empty() && !(editing && receipt), |p| {
                        p.child(
                            small(previous)
                                .line_clamp(if active { 2 } else { 4 })
                                .mt(px(8.)),
                        )
                    })
                    .child(editor)
                    .child(help),
            ),
        );
    }
    if g.set.depth == Depth::Platform
        && album[1].is_some()
        && g.contract().is_some_and(|c| c.idea().is_some())
    {
        hud = hud.child(div().absolute().top(px(103.)).right(px(24.)).child(print(
            album,
            1,
            (width * 0.17).min(224.),
            "The last train",
        )));
    }
    if captured {
        hud = hud.child(centered().child(div().size(px(4.)).bg(rgba(0xfff4dfcf)).rounded_full()));
    }
    if g.optical_power() > 1. {
        let action = g.mechanism_label().map_or_else(
            || "E    Lower lens".to_string(),
            |label| format!("E    {label}     Esc    Lower lens"),
        );
        hud = hud.child(
            bottom(165.).child(panel().child(caption(format!("{}     {action}", g.lens_label())))),
        );
    } else if g.excursion.is_none()
        && let Some(label) = g
            .mechanism_label()
            .or_else(|| g.fixture().map(|(_, label)| label))
    {
        hud = hud.child(bottom(165.).child(panel().child(caption(format!("E     {label}")))));
    } else if let Some(i) = g.focus() {
        let hint = g.focus_hint(i);
        hud = hud.child(
            bottom(165.).child(
                div()
                    .rounded(px(4.))
                    .bg(rgba(0x100c1cbb))
                    .px(px(13.))
                    .py(px(6.))
                    .child(caption(format!("{}    /    {}{hint}", NAMES[i], g.role(i)))),
            ),
        );
    }
    if g.ui_time() < g.until && !g.speech.is_empty() {
        let mut dialogue = panel().max_w(px((width - 70.).min(720.))).text_center();
        for (i, line) in g.speech.lines().enumerate() {
            dialogue = if i == 0 {
                dialogue.child(title(line, 20.))
            } else {
                dialogue.child(small(line).mt(px(3.)))
            };
        }
        hud = hud.child(bottom(62.).child(dialogue));
    }
    let stair_hint;
    let equipment_hint = g.grip_hint().or_else(|| g.equipment.hint());
    let hint: &str = if let Some(message) = equipment_hint.as_deref() {
        message
    } else if let Some(e) = &g.excursion
        && e.on_stair()
    {
        stair_hint = format!(
            "Endless stair   ·   {:+.1} m      E   Return      Tab   Architect",
            e.climb
        );
        &stair_hint
    } else if let Some(hint) = g.excursion.as_ref().and_then(|e| e.lift_hint()) {
        stair_hint = hint + "      E   Return      Tab   Architect";
        &stair_hint
    } else if g.excursion.as_ref().is_some_and(|e| e.on_mezzanine()) {
        "Mirrored ballroom      E   Return      Tab   Architect"
    } else if g.excursion.as_ref().is_some_and(|e| e.on_strata()) {
        "Three galleries       E   Return       Tab   Architect"
    } else if let Some(e) = &g.excursion
        && e.on_ribbon()
    {
        stair_hint = format!(
            "Möbius walk   ·   {} turns      E   Return      Tab   Architect",
            e.circuits().abs()
        );
        &stair_hint
    } else if let Some(e) = &g.excursion
        && e.by_waterwheel()
    {
        "Q   Reverse water       E   Return       Tab   Architect"
    } else if let Some(cue) = g.alignment_camera().and_then(|c| g.queue.sight_hint(c)) {
        stair_hint = if g.excursion.is_some() {
            format!("{cue}     E   Return")
        } else {
            cue
        };
        &stair_hint
    } else if g.excursion.is_some() {
        "E   Return       Tab   Architect"
    } else if captured && g.ui_time() > 11. {
        return hud;
    } else if captured && width < 520. {
        "Shift   Sprint     Space   Jump     Tab   Architect"
    } else if captured {
        "WASD   Walk     Shift   Sprint     Space   Jump     Tab   Architect     G   Graphics     Esc   Pause"
    } else if width >= 820. {
        "WASD   Walk     Shift   Sprint     Space   Jump     Click   Look     E   Talk     Tab   Architect     N   Notes     G   Graphics     M   Mute"
    } else {
        "Click   Look     E   Talk     Tab   Architect     N   Notes     G   Graphics"
    };
    hud.child(
        bottom(18.).child(
            div()
                .px(px(15.))
                .py(px(6.))
                .rounded(px(4.))
                .bg(rgba(0x100c1cce))
                .child(small(hint)),
        ),
    )
}
