//! Summarize only after filtering for the observer. The positions, surprise
//! cost and witness counts of a set all belong to individual objects.
use crate::interaction::count;

pub(super) enum Line {
    Text(String),
    Arrival { name: String, on: Option<String> },
}

fn numbered(name: &str) -> Option<(&str, u16)> {
    let (base, suffix) = name.rsplit_once(' ')?;
    if base.is_empty()
        || (suffix.len() > 1 && suffix.starts_with('0'))
        || !suffix.bytes().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    Some((base, suffix.parse().ok()?))
}

pub(super) fn report(lines: &[&Line]) -> String {
    let mut out = String::new();
    let mut rest = lines;
    while let Some((head, tail)) = rest.split_first() {
        rest = tail;
        if !out.is_empty() {
            out.push(' ');
        }
        let (name, on) = match head {
            Line::Text(line) => {
                out.push_str(line);
                continue;
            }
            Line::Arrival { name, on } => (name, on),
        };
        // Preserve the exact identities of numbered runs. Never fill in
        // missing numbers just because two visible names share a prefix.
        let mut n = 1;
        let mut last = None;
        while let Some((
            Line::Arrival {
                name: next,
                on: site,
            },
            tail,
        )) = rest.split_first()
        {
            if site != on {
                break;
            }
            if next == name && last.is_none() {
                n += 1;
            } else if n == 1
                && let Some((base, start)) = numbered(name)
                && let Some((prefix, number)) = numbered(next)
                && base == prefix
                && last.unwrap_or(start).checked_add(1) == Some(number)
            {
                last = Some(number);
            } else {
                break;
            }
            rest = tail;
        }
        if let Some(end) = last {
            out.push_str(&format!("{name}–{end} appear"));
        } else if n > 1 {
            out.push_str(&format!("{n} × {name} appear"));
        } else {
            out.push_str(&format!("A {name} appears"));
        }
        if let Some(target) = on {
            let surface = target
                .rsplit_once('.')
                .filter(|(_, id)| count(id).is_some())
                .map_or(target.as_str(), |(kind, _)| kind);
            out.push_str(" on the ");
            out.push_str(surface);
        }
        out.push('.');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arrival(name: &str, on: Option<&str>) -> Line {
        Line::Arrival {
            name: name.to_owned(),
            on: on.map(str::to_owned),
        }
    }

    #[test]
    fn sets_leave_room_for_controls() {
        let ball = arrival("ball", None);
        let pin = arrival("pin", None);
        let hint = Line::Text("Q drops it.".into());
        let mut lines = vec![&ball];
        lines.extend([&pin; 10]);
        lines.push(&hint);
        assert_eq!(
            report(&lines),
            "A ball appears. 10 × pin appear. Q drops it."
        );
    }

    #[test]
    fn zero_is_a_valid_start_but_leading_zeroes_are_names() {
        let tiles = ["Fin 0", "Fin 1", "Fin 02"].map(|n| arrival(n, None));
        assert_eq!(
            report(&tiles.iter().collect::<Vec<_>>()),
            "Fin 0–1 appear. A Fin 02 appears."
        );
    }

    #[test]
    fn the_guest_only_knows_the_tiles_they_saw() {
        let tiles = (1..=5)
            .map(|i| arrival(&format!("Tile {i}"), Some("table.3")))
            .collect::<Vec<_>>();
        let other = arrival("Tile 6", Some("table.4"));
        assert_eq!(
            report(&tiles.iter().collect::<Vec<_>>()),
            "Tile 1–5 appear on the table."
        );
        assert_eq!(
            report(&[&tiles[0], &tiles[3], &tiles[4], &other]),
            "A Tile 1 appears on the table. Tile 4–5 appear on the table. A Tile 6 appears on the table."
        );
    }
}
