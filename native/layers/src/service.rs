use super::Departure;

/// Resolve a clear train order locally. The provider can still call the
/// same operation along with other edits. Never turn an unrelated delay
/// (the wedding, portrait, or dance) into a change to the railway clock.
impl Departure {
    pub fn request(text: &str) -> Option<Self> {
        let text = text.to_lowercase().replace('’', "'");
        let words: Vec<_> = text
            .split(|c: char| !c.is_alphanumeric() && !matches!(c, '.' | '\''))
            .filter_map(|s| {
                let token = s.trim_end_matches('.');
                (!token.is_empty()).then_some(token)
            })
            .collect();
        let has = |v: &[&str]| words.iter().any(|w| v.contains(w));
        if !has(&["train", "trains", "express", "railway", "service"])
            || text.ends_with('?')
            || matches!(
                words.first().copied(),
                Some(
                    "is" | "are"
                        | "has"
                        | "did"
                        | "will"
                        | "does"
                        | "was"
                        | "how"
                        | "what"
                        | "which"
                        | "would"
                        | "should"
                )
            )
            || has(&[
                "lie", "pretend", "fake", "rumor", "rumour", "falsely", "if", "why", "when",
                "whether",
            ])
            || [
                "just tell",
                "don't release",
                "do not release",
                "don't resume",
                "do not resume",
                "don't restart",
                "do not restart",
                "isn't delayed",
                "is not delayed",
                "don't hold",
                "do not hold",
                "don't cancel",
                "do not cancel",
                "without changing",
                "on the sign only",
                "don't change",
                "do not change",
                "don't delay",
                "do not delay",
                "don't stop",
                "do not stop",
                "should i",
            ]
            .iter()
            .any(|v| text.contains(v))
        {
            return None;
        }
        // A train mentioned as a deadline is not the object of a command.
        // Bind imperatives to their direct object, and leave other clauses
        // to the Architect instead of starting a departure by accident.
        let rail = |word: &str| {
            matches!(
                word,
                "train" | "trains" | "express" | "railway" | "service" | "departure"
            )
        };
        let directs_train = |verbs: &[&str]| {
            words.iter().enumerate().any(|(i, w)| {
                verbs.contains(w)
                    && words[i + 1..]
                        .iter()
                        .find(|v| {
                            !matches!(
                                **v,
                                "a" | "the"
                                    | "our"
                                    | "my"
                                    | "all"
                                    | "next"
                                    | "last"
                                    | "night"
                                    | "late"
                                    | "final"
                                    | "this"
                                    | "station"
                                    | "delayed"
                                    | "outbound"
                                    | "of"
                            )
                        })
                        .is_some_and(|v| rail(v))
            })
        };
        if has(&[
            "shutter", "camera", "mirror", "picture", "photo", "portrait", "dance", "toast",
            "ceremony", "lights", "timers", "timer", "room", "car", "cars", "bags", "luggage",
            "bell", "clock", "signal",
        ]) {
            return None;
        }
        let release = directs_train(&["resume", "restart", "release"])
            || text.contains("no longer delayed")
            || text.contains("back on time");
        // Negation can govern another person as well as the player
        // ("don't let the porter release the train"). Resolve polarity
        // before selecting a timer. An ambiguous deadline needs the model.
        let prohibited = has(&[
            "don't",
            "dont",
            "not",
            "never",
            "mustn't",
            "mustnt",
            "shouldn't",
            "shouldnt",
            "can't",
            "cannot",
            "won't",
            "nobody",
        ]) || text.contains("no one");
        if prohibited && release {
            return (!words
                .iter()
                .any(|w| unit(w).is_some() || split_amount(w).is_some())
                && !has(&["unless", "until", "before", "after", "except"]))
            .then_some(Self::Hold);
        }
        if prohibited && directs_train(&["hold", "cancel", "stop", "freeze", "postpone", "delay"]) {
            return None;
        }
        let held = directs_train(&["hold", "cancel", "stop", "freeze", "postpone", "delay"])
            || has(&[
                "delayed",
                "postponed",
                "late",
                "wait",
                "waiting",
                "cancelled",
                "canceled",
                "stopped",
            ])
            || [
                "don't let",
                "do not let",
                "mustn't leave",
                "won't leave",
                "doesn't leave",
                "no trains",
                "cannot leave",
                "can't leave",
                "stays here",
            ]
            .iter()
            .any(|s| text.contains(s));
        if !held && !release {
            return None;
        }
        let timed = if release { Self::DepartIn } else { Self::Delay };
        if has(&["indefinitely", "forever", "permanently"]) || text.contains("further notice") {
            return (!release).then_some(Self::Hold);
        }
        if text
            .split_once('-')
            .is_some_and(|(_, w)| w.starts_with(|c: char| c.is_ascii_digit()))
            || has(&[
                "minus",
                "negative",
                "or",
                "between",
                "quarter",
                "hundredth",
                "thousand",
            ])
        {
            return None;
        }
        if let Some(n) = duration(&words) {
            return (n > 0 && n <= 3600).then_some(timed(n));
        }
        // An unresolved quantity is never a request for the 15 s default.
        if words.iter().any(|w| {
            w.starts_with(|c: char| c.is_numeric())
                || unit(w).is_some()
                || number(w).is_some()
                || matches!(*w, "half" | "hundred" | "in" | "for" | "after" | "by")
        }) {
            return None;
        }
        Some(if release {
            Self::DepartIn(15)
        } else {
            Self::Hold
        })
    }

    /// Keep the duration tail together when a longer command has several
    /// independent 'and' clauses. Never discard another requested edit.
    pub fn time_tail(s: &str) -> bool {
        let parts = s
            .split([' ', '-'])
            .filter(|w| !w.is_empty())
            .collect::<Vec<_>>();
        if parts.is_empty() {
            return false;
        }
        if matches!(&parts[..], ["a", "half"] | ["half"])
            || matches!(&parts[..], ["a", "half", u] if unit(u).is_some())
        {
            return true;
        }
        duration(&parts).is_some()
            && parts
                .iter()
                .all(|w| unit(w).is_some() || quantity_word(w) || split_amount(w).is_some())
    }
}

fn unit(s: &str) -> Option<f64> {
    match s {
        "s" | "seconds" | "second" | "sec" | "secs" => Some(1.),
        "m" | "minutes" | "minute" | "min" | "mins" => Some(60.),
        "h" | "hr" | "hour" | "hours" => Some(3600.),
        _ => None,
    }
}
fn number(s: &str) -> Option<u32> {
    const SMALL: [&str; 20] = [
        "zero",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
    ];
    const TENS: [&str; 8] = [
        "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
    ];
    SMALL
        .iter()
        .position(|&word| word == s)
        .map(|i| i as u32)
        .or_else(|| {
            TENS.iter()
                .position(|&word| word == s)
                .map(|i| 10 * (i as u32 + 2))
        })
}
fn quantity_word(s: &str) -> bool {
    number(s).is_some() || matches!(s, "a" | "an" | "half" | "hundred") || s.parse::<f64>().is_ok()
}
fn split_amount(word: &str) -> Option<(f64, f64)> {
    let end = word.find(|c: char| !c.is_ascii_digit() && c != '.')?;
    Some((word[..end].parse().ok()?, unit(&word[end..])?))
}
fn amount(parts: &[&str]) -> Option<f64> {
    let n = |w: &str| number(w).or_else(|| matches!(w, "a" | "an").then_some(1));
    match parts {
        ["half"] | ["half", "a" | "an"] => Some(0.5),
        [one] => n(one).map(f64::from).or_else(|| one.parse().ok()),
        [tens, ones] if n(tens)? >= 20 && n(ones)? < 10 => Some((n(tens)? + n(ones)?) as f64),
        [one, "hundred", tail @ ..] if n(one)? <= 9 => {
            let remainder = tail.strip_prefix(&["and"]).unwrap_or(tail);
            let rest = if remainder.is_empty() {
                0.
            } else {
                amount(remainder)?
            };
            (rest < 100.).then_some(n(one)? as f64 * 100. + rest)
        }
        [head @ .., "and", "a", "half"] => Some(amount(head)? + 0.5),
        _ => None,
    }
}
/// Parse a complete spoken interval, without consuming unrelated words
/// such as a train destination or the action after a timer.
pub fn duration_seconds(text: &str) -> Option<u32> {
    let words: Vec<_> = text.split([' ', '-']).filter(|w| !w.is_empty()).collect();
    if text.starts_with('-')
        || text.contains(" -")
        || words.first() == Some(&"and")
        || words.last().is_none_or(|w| *w == "and")
        || !words.iter().all(|w| {
            *w == "and" || quantity_word(w) || unit(w).is_some() || split_amount(w).is_some()
        })
    {
        return None;
    }
    duration(&words)
}

fn duration(words: &[&str]) -> Option<u32> {
    let mut total = 0.;
    let mut used = 0;
    for (i, &w) in words.iter().enumerate() {
        if i < used {
            continue;
        }
        if let Some((n, u)) = split_amount(w) {
            if i > used && quantity_word(words[i - 1]) {
                return None;
            }
            total += n * u;
            used = i + 1;
        } else if let Some(u) = unit(w) {
            let mut first = i;
            while first > used
                && (quantity_word(words[first - 1])
                    || (words[first - 1] == "and"
                        && first >= used + 2
                        && quantity_word(words[first - 2])))
            {
                first -= 1;
            }
            // "an hour and a half", "one and a half minutes" and "1m 30s"
            // have different unit boundaries.
            let n = amount(&words[first..i])?;
            let half = words[i + 1..].starts_with(&["and", "a", "half"]);
            total += (n + if half { 0.5 } else { 0. }) * u;
            used = i + 1 + if half { 3 } else { 0 };
        }
    }
    if used == 0 || words[used..].iter().any(|w| quantity_word(w)) {
        return None;
    }
    Some(total.round() as u32)
}

#[cfg(test)]
mod tests {
    use super::Departure::*;
    use super::*;
    #[test]
    fn a_timer_owns_exactly_one_spoken_interval() {
        for (s, t) in [
            ("30s", 30),
            ("twenty-five seconds", 25),
            ("one minute and thirty seconds", 90),
            ("a minute and a half", 90),
            ("1m 15s", 75),
        ] {
            assert_eq!(duration_seconds(s), Some(t), "{s}");
        }
        for s in [
            "",
            "-30 seconds",
            "and 2 seconds",
            "5 seconds and",
            "10 seconds the light",
            "a room",
            "0m -5s",
        ] {
            assert_eq!(duration_seconds(s), None, "{s}");
        }
    }

    #[test]
    fn spells_out_holds_and_delays() {
        for (msg, order) in [
            ("The train is delayed.", Hold),
            ("Announce that the train is late", Hold),
            ("Hold the train for 90s.", Delay(90)),
            ("Delay the train by 1.5 minutes", Delay(90)),
            ("the train won’t leave for three minutes", Delay(180)),
            (
                "delay the last train by one minute and thirty seconds",
                Delay(90),
            ),
            ("The train is running a minute and a half late", Delay(90)),
            ("Delay the train indefinitely.", Hold),
            ("Don’t let anyone release the train.", Hold),
            ("Do not let the porter restart the last train.", Hold),
            ("Nobody should resume train service.", Hold),
            ("resume train service", DepartIn(15)),
            ("release the train in 90 seconds", DepartIn(90)),
            ("Release the train in twenty-five seconds", DepartIn(25)),
            ("restart the train in forty nine seconds", DepartIn(49)),
            ("Release the train in eighteen seconds", DepartIn(18)),
            (
                "release the train in one hundred and twenty-four seconds",
                DepartIn(124),
            ),
            (
                "delay the train by a minute and twenty-two seconds",
                Delay(82),
            ),
            ("hold the train for two and a half minutes", Delay(150)),
            ("delay the train by half a minute", Delay(30)),
            ("delay the train by .5 minutes", Delay(30)),
            ("restart the railway in half an hour", DepartIn(1800)),
            ("resume the last train in 1m 15s", DepartIn(75)),
            (
                "set the gravity to 20% and hold the train for 2 min",
                Delay(120),
            ),
        ] {
            assert_eq!(Departure::request(msg), Some(order), "{msg}");
        }
        for msg in [
            "release the shutter before the train leaves",
            "hold my luggage until the train arrives",
            "freeze the camera by the train",
            "resume the first dance near the train",
            "delay an announcement about the train",
            "why is the train delayed?",
            "don't delay the train",
            "don't release the train",
            "do not resume train service",
            "Is the train delayed?",
            "is the train late",
            "has the train stopped?",
            "hold the wedding",
            "pretend the train is delayed",
            "stop the rain",
            "delay the train for 2 hours",
            "please delay the train 90",
            "release the train in 2 hours",
            "release the train in 90",
            "release the train in a thousand and five seconds",
            "release the train in twenty",
            "release the train in one or two minutes",
            "release the train in -15 seconds",
            "a train-shaped cake",
            "delay the train by 0 seconds",
        ] {
            assert_eq!(Departure::request(msg), None, "{msg}");
        }
    }
}
