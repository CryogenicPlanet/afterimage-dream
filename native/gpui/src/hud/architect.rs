//! A small, silent progress display while walking. Reopen Tab for the list.
//! The folding facets are indeterminate. Only a real timer counts down.
use super::*;
use crate::construction::{Stage, Ticket, Work};
use gpui::{PathBuilder, canvas, point};

fn ink(stage: Stage) -> u32 {
    match stage {
        Stage::Shaping => 0xb9e8ff,
        Stage::Retrying | Stage::Partial => 0xffcf91,
        Stage::Pending | Stage::Waiting => 0xd6c0ff,
        Stage::Applied => 0x97efd6,
        Stage::Failed => 0xffac9d,
        _ => MUTED,
    }
}

fn mark(stage: Stage, time: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let mut stroke = |points: &[(f32, f32)], tint: u32, width: f32| {
                let mut path = PathBuilder::stroke(px(width));
                for (i, &(x, y)) in points.iter().enumerate() {
                    let p = bounds.center() + point(px(x), px(y));
                    if i == 0 {
                        path.move_to(p);
                    } else {
                        path.line_to(p);
                    }
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, rgba(tint));
                }
            };
            let busy = matches!(stage, Stage::Shaping | Stage::Retrying);
            let ink = ink(stage) << 8;
            let pulse = if busy { (time * 3.2).sin() } else { 0. };
            for i in [-1., 0., 1.] {
                let offset = i * (3.7 + pulse * 2.4);
                let radius = 9.5 - offset.abs() * 0.64;
                let h = 13. - i.abs() * 2.;
                let color = if i == 0. {
                    ink | 248
                } else if i < 0. {
                    0xff99cbb0
                } else {
                    0x90ceffba
                };
                stroke(
                    &[
                        (offset, -h),
                        (offset + radius, 0.),
                        (offset, h),
                        (offset - radius, 0.),
                        (offset, -h),
                    ],
                    color,
                    1.05,
                );
            }
            match stage {
                Stage::Applied => stroke(&[(-4., 0.), (-0.8, 3.), (4., -3.)], ink | 255, 1.8),
                Stage::Failed | Stage::Cancelled => {
                    stroke(&[(-3., -3.), (3., 3.)], ink | 255, 1.6);
                    stroke(&[(3., -3.), (-3., 3.)], ink | 255, 1.6);
                }
                _ => {
                    let y = 3.6 * pulse;
                    stroke(
                        &[
                            (0., y - 1.8),
                            (1.35, y),
                            (0., y + 1.8),
                            (-1.35, y),
                            (0., y - 1.8),
                        ],
                        ink | 255,
                        1.45,
                    );
                }
            }
        },
    )
    .size(px(30.))
    .flex_none()
}

fn label(row: &Work<'_>, now: u32) -> String {
    let stage = row.stage.title();
    let elapsed = now.saturating_sub(row.since) / 60;
    if matches!(row.stage, Stage::Shaping | Stage::Retrying) && elapsed > 0 {
        format!("{stage}  ·  {elapsed}s")
    } else if row.stage == Stage::Waiting && !row.hint.is_empty() {
        timing(&row.hint)
    } else {
        stage.into()
    }
}

// The secondary row has no separate hint line. Lead with the cue so a
// timer remains visible even if the queued suffix gets truncated.
fn secondary_label(row: &Work<'_>, now: u32) -> String {
    if row.stage == Stage::Pending && !row.hint.is_empty() {
        format!("{} · queued", timing(&row.hint))
    } else {
        label(row, now)
    }
}

fn timing(hint: &str) -> String {
    let mut chars = hint.chars();
    let first = chars.next().unwrap().to_uppercase();
    format!("{first}{}", chars.as_str())
}

fn queued(row: &Work<'_>) -> bool {
    matches!(row.stage, Stage::Waiting | Stage::Pending)
}

pub(super) fn progress(g: &Game, rows: &[Work<'_>], width: f32) -> Option<Div> {
    let first = rows.first()?;
    // A fresh result can share the card with a pending request. Avoid
    // filling both slots with old receipts while the player is still waiting.
    let tail = &rows[1..];
    let waiting = tail.iter().find(|r| queued(r));
    let next = if first.ticket.is_none() {
        waiting.or(tail.first())
    } else {
        tail.first()
    };
    let more = tail.iter().filter(|r| queued(r)).count();
    let fade = if next.is_some() { 1. } else { first.opacity };
    let size = (width * 0.34).clamp(266., 348.);
    let mut content = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(px(2.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(caption("ARCHITECT").flex_none())
                .child(
                    caption(label(first, g.ui_tick()))
                        .text_color(rgb(ink(first.stage)))
                        .truncate(),
                ),
        )
        .child(
            small(crate::dialogue::brief(first.action, 120))
                .text_color(rgb(CREAM))
                .text_size(px(14.))
                .line_height(px(19.))
                .line_clamp(if first.stage == Stage::Partial { 3 } else { 2 }),
        );
    if !first.hint.is_empty() && first.stage != Stage::Waiting {
        content = content.child(small(first.hint.clone()).truncate());
    }
    if let Some(other) = next {
        let hidden = more - usize::from(queued(other));
        let extra = if hidden > 0 {
            format!("+{hidden}")
        } else {
            String::new()
        };
        content = content.child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .mt(px(2.))
                .opacity(other.opacity)
                .child(
                    caption(secondary_label(other, g.ui_tick()))
                        .text_color(rgb(ink(other.stage)))
                        .max_w(px(size * 0.42))
                        .truncate(),
                )
                .child(
                    small(crate::dialogue::brief(other.action, 60))
                        .flex_1()
                        .truncate(),
                )
                .child(caption(extra)),
        );
    }
    Some(
        div()
            .absolute()
            .left(px(24.))
            .top(px(100.))
            .opacity(fade)
            .child(
                panel()
                    .w(px(size))
                    .px(px(13.))
                    .py(px(9.))
                    .flex()
                    .gap(px(10.))
                    .items_center()
                    .bg(rgba(0x100c1cea))
                    .border_color(rgba((ink(first.stage) << 8) | 76))
                    .child(mark(first.stage, g.ui_time()))
                    .child(content),
            ),
    )
}

pub(super) fn orders(g: &Game, rows: &[Work<'_>], height: f32) -> impl IntoElement {
    div()
        .id("architect-orders")
        .max_h(px((height - 325.).clamp(115., 420.)))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(4.))
        .children(rows.iter().filter_map(|r| {
            let ticket = r.ticket?;
            let id = match ticket {
                Ticket::Order(n) => format!("#{n}   "),
                _ => String::new(),
            };
            let mut status = label(r, g.ui_tick());
            if !r.hint.is_empty() && r.stage != Stage::Waiting {
                status.push_str(" · ");
                status.push_str(&r.hint);
            }
            Some(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(12.))
                    .mt(px(4.))
                    .child(
                        caption(format!("{id}{status}"))
                            .text_color(rgb(ink(r.stage)))
                            .max_w(px(275.))
                            .truncate(),
                    )
                    .child(
                        small(crate::dialogue::brief(r.action, 120))
                            .flex_1()
                            .truncate()
                            .text_color(rgb(CREAM)),
                    )
                    .child(
                        div()
                            .px(px(8.))
                            .py(px(2.))
                            .rounded(px(4.))
                            .bg(rgba(0xffffff0c))
                            .hover(|s| s.bg(rgba(0xfecec927)))
                            .cursor_pointer()
                            .child(small("Cancel").text_color(rgb(0xffc5b3)))
                            .on_mouse_down(gpui::MouseButton::Left, move |_, w, cx| {
                                cx.stop_propagation();
                                if let Some(focus) = w.focused(cx) {
                                    focus.dispatch_action(&CancelEdit(ticket), w, cx);
                                }
                            }),
                    ),
            )
        }))
}

#[cfg(test)]
#[test]
fn secondary_label_keeps_timing_while_waiting_for_the_model() {
    let mut g = Game::new(613998).unwrap();
    g.start();
    g.queue_request("in 10 seconds turn the ballroom into midnight", false)
        .unwrap()
        .unwrap();
    for (seconds, expected) in [(0, "In 10s"), (9, "In 1s"), (10, "Timer elapsed")] {
        let now = seconds * 60;
        let row = g.queue.work(now).next().unwrap();
        assert_eq!(row.stage, Stage::Pending);
        let label = secondary_label(&row, now);
        assert!(label.starts_with(expected), "{label}");
    }
    let row = Work::new(Stage::Pending, "make it midnight");
    assert_eq!(secondary_label(&row, 0), "Queued");
}
