//! Deductions belong to the notebook. Neither the solution nor private
//! conversations are inputs to the strip.
use super::*;
use crate::mind::RevealStage;

const SUSPECTS: [usize; 4] = [2, 3, 4, 5];

fn remaining(g: &Game) -> [bool; 4] {
    let ledger = g.clue_ledger();
    let mut viable = [true; 4];
    let direct = ledger.has_direct_reveal
        && (g.discovered("memory/3")
            || g.discovered("confidence")
            || g.discovered("observed")
            || (g.dream.index == 1 && g.discovered("suites"))
            || (g.dream.index == 2 && g.discovered("garage")));
    // The ledger's pair flags are a union. Intersect the pairs actually
    // written down, even when two keepsakes came from different hosts.
    for note in &g.notes {
        // A witness can repeat a guess back to the player. That is leverage,
        // never a way to test an initial against the private solution.
        if note.starts_with("Witness · ") {
            continue;
        }
        let body = note.split_once("  /  ").map_or(note.as_str(), |(_, s)| s);
        let named = SUSPECTS.map(|i| {
            body.split(|c: char| !c.is_alphanumeric())
                .any(|w| w == NAMES[i])
        });
        let n = named.iter().filter(|&&v| v).count();
        let pair = ledger.has_pair
            && n == 2
            && body.contains(" and ")
            && SUSPECTS
                .into_iter()
                .all(|i| !named[i - 2] || ledger.suspect_in_pair(i));
        if pair || (direct && n == 1) {
            for (keep, found) in viable.iter_mut().zip(named) {
                *keep &= found;
            }
        }
        if ledger.has_partial {
            let quoted =
                |s: &str| body.contains(&format!("“{s}”")) || body.contains(&format!("\"{s}\""));
            let letters = SUSPECTS.map(|i| {
                let name = NAMES[i];
                let initial = &name[..1];
                quoted(initial)
                    || quoted(&name[name.len() - 2..])
                    || body.contains(&format!("tagged {initial}."))
            });
            if letters.contains(&true) {
                for (keep, found) in viable.iter_mut().zip(letters) {
                    *keep &= found;
                }
            }
        }
    }
    // Conflicting accounts should invite a reread, never cross out the lot.
    if viable.contains(&true) {
        viable
    } else {
        [true; 4]
    }
}

fn strip(g: &Game, selection: Option<usize>) -> Div {
    let viable = remaining(g);
    let can_answer = g.set.memory.is_none();
    let mut strip = div()
        .debug_selector(|| "suspects".into())
        .flex()
        .flex_none()
        .gap(px(18.));
    for i in SUSPECTS {
        let chosen = selection == Some(i);
        let out = !viable[i - 2];
        let ink = if chosen {
            GOLD
        } else if out {
            DIM
        } else {
            CREAM
        };
        strip = strip.child(
            div()
                .id(("suspect", i))
                .flex_1()
                .pt(px(7.))
                .border_t(px(1.5))
                .border_color(rgba(if chosen {
                    0xdec08aff
                } else if out {
                    0xf6eedc30
                } else {
                    0xdec08a88
                }))
                .text_color(rgb(ink))
                .when(can_answer, |d| {
                    d.cursor_pointer()
                        .hover(|d| d.text_color(rgb(0xffffff)).border_color(rgb(CREAM)))
                        .on_mouse_down(MouseButton::Left, press(["1", "2", "3", "4"][i - 2]))
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(9.))
                        .child(serif(NAMES[i], 24.).when(out, |d| d.line_through()))
                        .when(can_answer, |d| {
                            d.child(caption((i - 1).to_string()).text_color(rgb(if out {
                                DIM
                            } else {
                                GOLD
                            })))
                        }),
                )
                .child(small(JOBS[i]).text_color(rgb(if out { DIM } else { MUTED }))),
        );
    }
    strip
}

fn leverage<'a>(g: &Game, tags: impl IntoIterator<Item = &'a str>) -> String {
    tags.into_iter()
        .map(|tag| match tag {
            "kitchen" => "Kitchen ledger",
            "garage" => "Sealed garage wall",
            "suites" if g.dream.index == 1 => "Strongbox receipt",
            "suites" => "Suite 302 note",
            "garden" => "Garden find",
            "toast" => "Toast microphone",
            "witness" => "Witness tip",
            "opportunity" => "Eyewitness account",
            "tell" => "Caught tell",
            "memory_1" => "Paired names",
            "memory_2" => "Letter fragment",
            "memory_3" => "Deep memory",
            _ => tag,
        })
        .collect::<Vec<_>>()
        .join("  ·  ")
}

fn dossier(g: &Game) -> Div {
    let mut rows = div().flex().flex_col().gap(px(6.));
    if let Some(i) = g.subject() {
        let name = NAMES[i];
        let mind = &g.mind.cast[i];
        let (stage, advice) = match mind.stage {
            RevealStage::Guarded => (
                "Guarded",
                format!(
                    "Confront {name} with evidence or ask the Architect to shake the room. Watch where they go."
                ),
            ),
            RevealStage::Rattled => (
                "Rattled",
                format!("Follow {name}. Watch what they check, then bring up a fresh clue."),
            ),
            RevealStage::Slip => (
                "Slip",
                format!("Press {name} on another detail while their guard is down."),
            ),
            RevealStage::Cracked => (
                "Cracked",
                format!("Read {name}’s confidence in the field notes."),
            ),
        };
        let unused = leverage(g, g.unused_leverage(i));
        rows = rows
            .child(caption(format!("{name}   /   {stage}")))
            .when(!unused.is_empty(), |d| {
                d.child(small(format!("Leverage    {unused}")).text_color(rgb(CREAM)))
            })
            .when(!mind.leverage.is_empty(), |d| {
                d.child(small(format!(
                    "Used    {}",
                    leverage(g, mind.leverage.iter().map(String::as_str))
                )))
            })
            .child(small(advice));
        if g.set.memory.is_some() && mind.seed.is_none() {
            rows = rows.child(small(
                "Tab   Plant a seed, then echo the thought. Only deep ideas take root.",
            ));
        }
        for (host_idx, (host, thought)) in NAMES.iter().zip(&g.mind.cast).enumerate() {
            if let Some(seed) = &thought.seed {
                let state = if thought.is_adopted() {
                    "their own idea"
                } else if seed.conviction >= 50 {
                    "taking root"
                } else if seed.layer_depth < 2
                    && !g.inception().is_some_and(|idea| idea.host() == host_idx)
                {
                    "too shallow"
                } else {
                    "a passing thought"
                };
                rows = rows.child(small(format!(
                    "{host}’s seed  ·  {}% conviction  ·  {state}  ·  Layer {} at {:02}:{:02}  ·  “{}”",
                    seed.conviction,
                    seed.layer_depth,
                    seed.planted_at as u32 / 60,
                    seed.planted_at as u32 % 60,
                    seed.thesis
                )));
            }
        }
    }
    if g.can_dive() {
        let visits = NAMES
            .iter()
            .enumerate()
            .filter_map(|(i, name)| Some(format!("{name} — {}", g.vault_status(i)?)))
            .collect::<Vec<_>>();
        rows = rows
            .child(caption("Dream vaults").mt(px(8.)))
            .child(small(if visits.is_empty() {
                "Face a guest and press F to enter their dream.".into()
            } else {
                visits.join("    ·    ")
            }));
        if let Some(world) = g.set.memory {
            rows = rows.child(small(&world.hint));
        } else {
            let depth = g.dives.limit();
            rows = rows.child(small(format!(
                "{} sedation  ·  {depth} {}  ·  {} seconds each",
                g.dives.loadout.selected().name(),
                if depth == 1 { "layer" } else { "layers" },
                g.dives.seconds()
            )));
        }
    }
    rows = rows.child(caption("Field notes").mt(px(8.)));
    for (id, a) in g.people[..NAMES.len()].iter().enumerate() {
        if let Some(job) = a.errand {
            rows = rows.child(small(format!("{}  ·  {}", NAMES[id], job.description())));
        }
    }
    if g.notes.is_empty() {
        rows = rows.child(small(if g.set.memory.is_some() {
            "Look for the brass dial."
        } else {
            &g.dream.mission().lead
        }));
    }
    for note in g.notes.iter().rev() {
        rows = rows.child(small(note).text_color(rgb(CREAM)));
    }
    rows
}

pub(super) fn board(g: &Game, selection: Option<usize>, view: [f32; 2], close: Div) -> Div {
    let wait = g.guess_at - g.time();
    let (heading, answer) = if let Some(world) = g.set.memory {
        let deeper = if g.dives.depth() < g.dives.limit() {
            "F   Dive deeper"
        } else {
            g.dives.at_limit()
        };
        (
            format!("{}   /   {}", g.dives.path_label(), world.room.title),
            small(format!(
                "R   Wake to {}     ·     {deeper}",
                g.dives.parent()
            )),
        )
    } else if let Some(idea) = g.inception() {
        let host = idea.host();
        let thought = &g.mind.cast[host];
        let prompt = if thought.is_adopted() {
            format!(
                "{}’s conviction is set — speak to {} in the reception.",
                idea.target, idea.target
            )
        } else if let Some(seed) = &thought.seed {
            format!(
                "{}’s seed is at {}% — dive back in and reinforce it to 80% before waking.",
                idea.target, seed.conviction
            )
        } else {
            format!(
                "Enter {}’s dream (F), crack the hidden vault, and plant the seed.",
                idea.target
            )
        };
        ("Inception dossier".into(), small(prompt))
    } else {
        let answer = if wait > 0. {
            small(format!("You can answer again in {:.0} s.", wait.ceil()))
        } else if let Some(i) = selection {
            div()
                .flex()
                .child(link("↵", "enter", format!("Answer {}", NAMES[i])))
        } else {
            small("Choose a guest to answer.")
        };
        ("Case board".into(), answer)
    };
    let top_strip = if let Some(idea) = g.inception() {
        let host = idea.host();
        let thought = &g.mind.cast[host];
        let (status, pct) = match &thought.seed {
            None => ("Unplanted", 0u8),
            Some(s) if thought.is_adopted() => ("Adopted as own decision", s.conviction),
            Some(s) if s.conviction >= 50 => ("Taking root", s.conviction),
            Some(s) => ("Fragile seed", s.conviction),
        };
        div()
            .flex_none()
            .pt(px(8.))
            .border_t(px(1.5))
            .border_color(rgba(0xdec08a88))
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(caption(format!(
                "Target  ·  {}   /   {status} ({pct}%)",
                idea.target
            )))
            .child(serif(format!("“{}”", idea.thesis), 20.).text_color(rgb(CREAM)))
    } else {
        strip(g, selection)
    };
    let h = view[1];
    page(
        view,
        668.,
        div()
            .max_h(px(h - (h * 0.15).clamp(44., 170.) - 24.))
            .gap(px(12.))
            .child(
                div()
                    .flex_none()
                    .child(caption(heading))
                    .child(title(&g.dream.mission().question, 32.)),
            )
            .child(top_strip)
            .child(
                div()
                    .id(("evidence", g.scene_id() as usize))
                    .debug_selector(|| "dossier".into())
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(dossier(g)),
            )
            .child(answer.flex_none().debug_selector(|| "answer".into()))
            .child(
                close
                    .flex_none()
                    .debug_selector(|| "resume".into())
                    .when(g.set.memory.is_none(), |d| {
                        d.child(small(format!("Seed {}", g.dream.seed)).ml_auto())
                    }),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_recorded_pairs_and_letters_can_eliminate_a_suspect() {
        let mut g = Game::new(1737324).unwrap();
        for i in SUSPECTS {
            g.dream.answer = i;
            g.notes = vec![format!("{}  /  The host offers no proof.", NAMES[i])];
            assert_eq!(remaining(&g), [true; 4]);
            g.notes
                .push("Witness · Inez  /  Could the garage tag say “A”?".into());
            assert_eq!(remaining(&g), [true; 4]);
            g.notes.push("Tess  /  The tags read Ada and Nico.".into());
            assert_eq!(remaining(&g), [true, true, false, false]);
            g.notes.push("Omar  /  Two names, Nico and Leon.".into());
            assert_eq!(remaining(&g), [false, true, false, false]);

            g.notes = vec!["Witness · Inez  /  Ada might know.".into()];
            assert_eq!(remaining(&g), [true; 4]);
            g.notes
                .push(g.dream.fill("Nico  /  The recovered portrait names {who}."));
            assert_eq!(remaining(&g), [true; 4]);
            g.opened.insert("memory/3".into());
            assert_eq!(remaining(&g), SUSPECTS.map(|id| id == i));
            g.opened.clear();
            g.notes.clear();
            g.opened.insert("memory/2".into());
            assert_eq!(remaining(&g), [true; 4], "a key alone contains no letters");
            g.opened.clear();
            for pattern in [
                "The initial “{initial}”.",
                "The name ends in “{last}”.",
                "A bag tagged {initial}.",
            ] {
                g.notes = vec![g.dream.fill(pattern)];
                assert!(g.clue_ledger().has_partial);
                assert_eq!(remaining(&g), SUSPECTS.map(|id| id == i));
            }
        }
    }

    #[test]
    fn genuine_leverage_moves_to_used_and_travels_with_the_visitor() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        assert!(g.inspect("kitchen"));
        let i = g.subject().unwrap();
        assert_eq!(leverage(&g, g.unused_leverage(i)), "Kitchen ledger");
        g.mind.cast[i].confront("kitchen");
        assert!(g.unused_leverage(i).is_empty());
        crate::proof::face_guest(&mut g, 7).unwrap();
        g.enter_dream().unwrap();
        assert_eq!(leverage(&g, g.unused_leverage(7)), "Kitchen ledger");
        assert_eq!(g.vault_status(7), Some("Entered"));
        assert_eq!(g.vault_status(6), None);
        g.wake().unwrap();
        assert_eq!(g.vault_status(7), Some("Entered"));
    }

    #[test]
    fn kick_is_pinned_to_a_taken_keepsake_until_return() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        crate::proof::face_guest(&mut g, 7).unwrap();
        g.enter_dream().unwrap();
        let world = g.set.memory.unwrap();
        let panel = world.panel().unwrap();
        let floor = g.safe_floor();
        g.camera.p = panel + glam::Vec2::Y * 3.1;
        g.camera.yaw = 0.;
        g.camera.pitch = -0.25;
        assert!(!g.seam_in_view());
        g.feet = floor;
        g.camera.eye = floor + 1.63;
        assert!(g.seam_in_view());
        g.camera.yaw = std::f32::consts::PI;
        assert!(!g.seam_in_view());
        g.camera.yaw = 0.;
        g.camera.p = g.vault_approach().unwrap();
        assert!(g.use_fixture());
        assert!(!g.seam_in_view());
        assert_eq!(g.vault_status(7), Some("Open"));
        assert!(vault_hint(&g).contains("Take memory"));
        g.camera.p = world.mark() + glam::Vec2::Y * 1.45;
        assert!(g.use_fixture());
        g.say("Other dialogue", 0.);
        assert!(vault_hint(&g).contains("Memory taken     R   Trigger the Kick"));
        g.wake().unwrap();
        assert_eq!(g.vault_status(7), Some("Extracted"));
        assert!(!vault_hint(&g).contains("Kick"));
        let before = remaining(&g);
        assert_eq!(before.iter().filter(|v| **v).count(), 2);
        assert!(before[g.dream.answer - 2]);
        assert!(g.inspect("garage"));
        assert_eq!(remaining(&g), SUSPECTS.map(|i| i == g.dream.answer));
    }
}
