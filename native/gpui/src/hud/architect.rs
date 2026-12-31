//! A small, silent progress display while walking. Reopen Tab for the list.
//! The folding facets are indeterminate. Only a real timer counts down.
use super::*;
use crate::construction::{Stage, Ticket, Work};
use gpui::{PathBuilder, canvas, point};

fn ink(stage: Stage) -> u32 {
    match stage {
        Stage::Shaping => GOLD,
        Stage::Retrying | Stage::Partial => 0xdfb274,
        Stage::Pending | Stage::Waiting => MUTED,
        Stage::Applied => CREAM,
        Stage::Failed => WARN,
        _ => DIM,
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
            let base = ink(stage) << 8;
            // Slow, quiet breath while shaping; still in every other state.
            let breath = if busy {
                0.5 + 0.5 * (time * 0.85).sin()
            } else {
                0.7
            };
            let outer_a = (150. + 85. * breath) as u32;
            let inner_a = (75. + 95. * (1. - breath)) as u32;
            let r = 8.5;
            let h = 11.5;
            stroke(
                &[(0., -h), (r, 0.), (0., h), (-r, 0.), (0., -h)],
                base | outer_a,
                1.1,
            );
            if busy {
                let ir = 4.6 + 0.8 * breath;
                let ih = 6.2 + 1.1 * breath;
                stroke(
                    &[(0., -ih), (ir, 0.), (0., ih), (-ir, 0.), (0., -ih)],
                    (CREAM << 8) | inner_a,
                    0.9,
                );
            }
            match stage {
                Stage::Applied => stroke(&[(-3.6, 0.2), (-0.7, 3.), (3.8, -2.8)], base | 240, 1.5),
                Stage::Failed | Stage::Cancelled => {
                    stroke(&[(-2.8, -2.8), (2.8, 2.8)], base | 235, 1.4);
                    stroke(&[(2.8, -2.8), (-2.8, 2.8)], base | 235, 1.4);
                }
                _ => {
                    stroke(
                        &[(0., -1.5), (1.15, 0.), (0., 1.5), (-1.15, 0.), (0., -1.5)],
                        base | outer_a,
                        1.2,
                    );
                }
            }
        },
    )
    .size(px(28.))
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

pub(super) fn progress(g: &Game, rows: &[Work<'_>], [width, height]: [f32; 2]) -> Option<Div> {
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
    let compact = height < 600.;
    let status = if compact && more > 0 {
        format!("{}  +{more}", label(first, g.ui_tick()))
    } else {
        label(first, g.ui_tick())
    };
    let fade = if next.is_some() { 1. } else { first.opacity };
    let size = (width * 0.34).clamp(266., 348.);
    let first_action = crate::dialogue::brief(first.action, 120);
    let mut content = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(px(2.))
        .child(div().flex().items_center().gap(px(10.)).child(shadowed(
            |c| caption(&status).text_color(rgb(c)).truncate(),
            ink(first.stage),
        )))
        .child(shadowed(
            |c| {
                small(&first_action)
                    .text_color(rgb(c))
                    .map(|d| match first.stage {
                        _ if compact => d.truncate(),
                        Stage::Partial => d.line_clamp(3),
                        _ => d.line_clamp(2),
                    })
            },
            CREAM,
        ));
    if !first.hint.is_empty() && first.stage != Stage::Waiting {
        content = content.child(shadowed(
            |c| small(first.hint.clone()).text_color(rgb(c)).truncate(),
            MUTED,
        ));
    }
    // A short window shows one order and counts the rest.
    if let Some(other) = next.filter(|_| !compact) {
        let hidden = more - usize::from(queued(other));
        let extra = if hidden > 0 {
            format!("+{hidden}")
        } else {
            String::new()
        };
        let other_label = secondary_label(other, g.ui_tick());
        let other_action = crate::dialogue::brief(other.action, 60);
        content = content.child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .mt(px(2.))
                .opacity(other.opacity)
                .child(
                    shadowed(
                        |c| caption(&other_label).text_color(rgb(c)).truncate(),
                        ink(other.stage),
                    )
                    .max_w(px(size * 0.42)),
                )
                .child(
                    shadowed(
                        |c| small(&other_action).text_color(rgb(c)).truncate(),
                        MUTED,
                    )
                    .flex_1(),
                )
                .when(!extra.is_empty(), |d| {
                    d.child(shadowed(|c| caption(&extra).text_color(rgb(c)), GOLD))
                }),
        );
    }
    Some(
        glow()
            .opacity(fade)
            .w(px(size))
            .flex()
            .gap(px(10.))
            .items_center()
            .child(mark(first.stage, g.ui_time()))
            .child(content),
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
                            .hover(|s| s.opacity(0.72))
                            .cursor_pointer()
                            .child(small("Cancel").text_color(rgb(WARN)))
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
