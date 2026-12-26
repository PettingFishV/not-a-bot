//! Small English slips a rewrite brings in, found by comparing it with its
//! source: stray backslashes, a capital after a semicolon or comma, and a "he" or "she" guessed
//! from a name.

use crate::core::facts::FUNCTION_WORDS;
use crate::core::quotes::quoted;
use once_cell::sync::Lazy;
use regex::{Captures, Regex};

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("tidy pattern")
}

/// Every fix, on English `text` rewritten from `original`.
pub fn tidy(original: &str, text: &str) -> String {
    let text = close_commas(original, &unescape(original, text));
    ungender(original, &lower_joined(original, &text))
}

/// "the \$45 kettle" to "the $45 kettle": Markdown escapes the source lacks.
fn unescape(original: &str, text: &str) -> String {
    if original.contains('\\') {
        return text.to_string();
    }
    static ESCAPED: Lazy<Regex> = Lazy::new(|| re(r"\\([$*_#~&%\[\]])"));
    ESCAPED.replace_all(text, "$1").into_owned()
}

/// "June 15 , 2,000 titles" to "June 15, 2,000 titles", unless the source
/// itself writes a space before a comma.
fn close_commas(original: &str, text: &str) -> String {
    if original.contains(" ,") {
        return text.to_string();
    }
    static SPACED: Lazy<Regex> = Lazy::new(|| re(r"(\S) +, "));
    SPACED.replace_all(text, "$1, ").into_owned()
}

pub(crate) const CALENDAR: &[&str] = &[
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// Everyday words that open a sentence or list item and are never a name.
const EVERYDAY: &[&str] = &[
    "add",
    "agree",
    "all",
    "answer",
    "any",
    "ask",
    "avoid",
    "bags",
    "based",
    "bake",
    "bikes",
    "book",
    "books",
    "both",
    "boxes",
    "brief",
    "bring",
    "buses",
    "call",
    "cars",
    "check",
    "choose",
    "classes",
    "clean",
    "close",
    "coaches",
    "come",
    "confirm",
    "constant",
    "contact",
    "cook",
    "cut",
    "despite",
    "doors",
    "download",
    "drivers",
    "drop",
    "early",
    "email",
    "enter",
    "every",
    "everyone",
    "extra",
    "fees",
    "files",
    "fill",
    "find",
    "follow",
    "free",
    "get",
    "give",
    "guests",
    "hold",
    "install",
    "items",
    "join",
    "keep",
    "keys",
    "late",
    "leave",
    "let",
    "lost",
    "make",
    "meet",
    "members",
    "message",
    "most",
    "move",
    "new",
    "newer",
    "nothing",
    "older",
    "open",
    "orders",
    "other",
    "overdue",
    "page",
    "parents",
    "parts",
    "pay",
    "pick",
    "place",
    "plan",
    "please",
    "policies",
    "press",
    "put",
    "questions",
    "read",
    "refunds",
    "remove",
    "repairs",
    "replace",
    "reply",
    "residents",
    "response",
    "rest",
    "restart",
    "return",
    "returns",
    "rooms",
    "save",
    "scan",
    "select",
    "send",
    "service",
    "set",
    "share",
    "short",
    "show",
    "sign",
    "some",
    "staff",
    "start",
    "stop",
    "students",
    "take",
    "tell",
    "tickets",
    "tools",
    "try",
    "turn",
    "type",
    "unused",
    "update",
    "use",
    "vehicles",
    "visit",
    "visitors",
    "volunteers",
    "wait",
    "wash",
    "wear",
    "write",
];

/// "waitlist; Cancellations go" to "waitlist; cancellations go". A word the
/// source writes with a capital mid-sentence stays.
fn lower_joined(original: &str, text: &str) -> String {
    static JOINED: Lazy<Regex> = Lazy::new(|| {
        re(
            r#"([;,] (?:(?:and|or|but|so|then) )?|[;,][\u{201d}"] (?:and|or|but|so|then) | ?\u{2014} ?|[a-z] (?:and|or|but|so|then) )([A-Z])([a-z]+)\b"#,
        )
    });
    let fixed = quoted(text);
    JOINED
        .replace_all(text, |c: &Captures| {
            let at = c.get(2).expect("capital").start();
            let word = format!("{}{}", &c[2], &c[3]);
            let lower = word.to_lowercase();
            // "Slack and Teams": with no mark before it, a new word may be a name.
            let marked = c[1].starts_with([';', ',']);
            let rest = &text[c.get(0).expect("match").end()..];
            let common = common_word(original, &word, rest)
                || marked && !has_word(original, &word)
                || ["tions", "ments", "ings"]
                    .iter()
                    .any(|s| lower.ends_with(s));
            // "Mara Chen, Support Lead" ends a line in capitals: a sign-off.
            let sign_off = c[1].starts_with(',')
                && rest
                    .lines()
                    .next()
                    .unwrap_or("")
                    .split_whitespace()
                    .all(|w| w.starts_with(char::is_uppercase));
            if common
                && !sign_off
                && !LABEL.is_match(rest)
                && !titled(original, &word, rest)
                && !CALENDAR.contains(&word.as_str())
                && !inside_sentence(original, &word)
                && !fixed.iter().any(|r| r.contains(&at))
            {
                format!("{}{lower}", &c[1])
            } else {
                c[0].to_string()
            }
        })
        .into_owned()
}

/// "Response B": the letter that follows a label.
pub(crate) static LABEL: Lazy<Regex> = Lazy::new(|| re(r"^ [A-HJ-Z]\b"));

/// Whether `source` uses capitalised `word` the way only a name is used: "the
/// plumber, Marcus, is", "Marcus will". No order to the reader looks like that.
pub(crate) fn named(source: &str, word: &str) -> bool {
    static AFTER: Lazy<Regex> =
        Lazy::new(|| re(r"^(?:,|['\u{2019}]s\b| (?:will|is|was|has|had|can|would|should|said)\b)"));
    source.match_indices(word).any(|(i, _)| {
        let (before, after) = (&source[..i], &source[i + word.len()..]);
        !before.ends_with(char::is_alphanumeric)
            && !after.starts_with(char::is_alphanumeric)
            && (before.ends_with(", ") || AFTER.is_match(after))
    })
}

/// Whether capitalised `word`, with `rest` after it, is no name: an everyday
/// word, one `source` also writes in lower case, or a verb with its object
/// ("Refit the wheel") that opens a sentence there.
pub(crate) fn common_word(source: &str, word: &str, rest: &str) -> bool {
    static OBJECT: Lazy<Regex> = Lazy::new(|| {
        re(r"^ (?:the|an?|your|it|them|this|these|those|any|all|every|each|to \d+)\b")
    });
    let lower = word.to_lowercase();
    FUNCTION_WORDS.contains(&lower.as_str())
        || EVERYDAY.contains(&lower.as_str())
        || !titled(source, word, rest)
            && (has_word(source, &lower)
                || OBJECT.is_match(rest) && !inside_sentence(source, word) && !named(source, word))
}

/// "Liam Ross, Operations Manager" in the source: a job title keeps its capitals.
fn titled(source: &str, word: &str, rest: &str) -> bool {
    let next = rest.split_whitespace().next().unwrap_or("");
    let next = next.trim_end_matches(|c: char| !c.is_alphanumeric());
    rest.starts_with(' ')
        && next.starts_with(char::is_uppercase)
        && source.contains(&format!(", {word} {next}"))
}

fn has_word(text: &str, word: &str) -> bool {
    text.split(|c: char| !c.is_alphanumeric())
        .any(|w| w == word)
}

/// Whether `text` has `word` right after another word, where only a name keeps
/// its capital.
pub(crate) fn inside_sentence(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(i, _)| {
        text[..i].ends_with(' ')
            && !text[i + word.len()..].starts_with(char::is_alphanumeric)
            && text[..i]
                .trim_end()
                .ends_with(|c: char| c.is_alphanumeric())
    })
}

/// "they" for a person whose pronoun the source never gives.
fn ungender(original: &str, text: &str) -> String {
    static GENDERED: Lazy<Regex> = Lazy::new(|| re(r"(?i)\b(?:he|she|him|his|her|hers)\b"));
    static SUBJECT: Lazy<Regex> = Lazy::new(|| {
        re(
            r"\b([Hh]e|[Ss]he)(?:(['\u{2019}])(s|ll|d)|((?: (?:also|still|just|then|now|only|never|always))?) ([a-z]+))\b",
        )
    });
    static OTHER: Lazy<Regex> =
        Lazy::new(|| re(r"\b([Hh]im|[Hh]is|[Hh]ers?|[Hh]e|[Ss]he)\b( [a-z]+)?"));
    if GENDERED.is_match(original) || !GENDERED.is_match(text) {
        return text.to_string();
    }
    let they = |word: &str, form: &str| {
        if word.starts_with(char::is_uppercase) {
            form.replacen('t', "T", 1)
        } else {
            form.to_string()
        }
    };
    let text = &shared_verbs(text);
    let out = SUBJECT.replace_all(text, |c: &Captures| {
        let subject = they(&c[1], "they");
        match c.get(3).map(|m| m.as_str()) {
            Some("s") => format!("{subject}{}re", &c[2]),
            Some(rest) => format!("{subject}{}{rest}", &c[2]),
            None => format!("{subject}{} {}", &c[4], plural(&c[5])),
        }
    });
    static HAS_BEEN: Lazy<Regex> = Lazy::new(|| re(r"\b([Tt]hey['\u{2019}])re (been|got)\b"));
    let out = HAS_BEEN.replace_all(&out, "${1}ve $2");
    OTHER
        .replace_all(&out, |c: &Captures| {
            let next = c.get(2).map_or("", |m| m.as_str());
            let form = match c[1].to_lowercase().as_str() {
                "him" => "them",
                // "Use his." stands alone; "his Q3 report" does not.
                "his"
                    if next.is_empty()
                        && !out[c.get(0).expect("match").end()..].starts_with(' ') =>
                {
                    "theirs"
                }
                "his" => "their",
                "hers" => "theirs",
                // "ask her before noon" and "ask her." are objects.
                "her" if next.is_empty() || FUNCTION_WORDS.contains(&next.trim()) => "them",
                "her" => "their",
                _ => "they",
            };
            format!("{}{next}", they(&c[1], form))
        })
        .into_owned()
}

/// "she tests A, rejects B" to "she tests A, reject B", ahead of "they".
fn shared_verbs(text: &str) -> String {
    static RUN: Lazy<Regex> = Lazy::new(|| re(r"\b(?:[Hh]e|[Ss]he) [a-z]+s\b[^.!?;:\n]*"));
    // What follows tells a verb from a plural noun.
    static NEXT: Lazy<Regex> = Lazy::new(|| {
        re(
            r"(, (?:and |but |then )?| and | but )([a-z]+s)( (?:\d|(?:an?|the|it|them|his|her|over|up|out)\b))",
        )
    });
    RUN.replace_all(text, |c: &Captures| {
        NEXT.replace_all(&c[0], |v: &Captures| {
            format!("{}{}{}", &v[1], plural(&v[2]), &v[3])
        })
        .into_owned()
    })
    .into_owned()
}

/// The verb after "they" for the one after "she".
fn plural(verb: &str) -> String {
    match verb {
        "is" => "are".into(),
        "was" => "were".into(),
        "has" => "have".into(),
        "does" => "do".into(),
        "goes" => "go".into(),
        _ => {
            if let Some(stem) = verb.strip_suffix("ies").filter(|s| s.len() > 1) {
                return format!("{stem}y");
            }
            for end in ["ches", "shes", "sses", "xes", "zzes"] {
                if verb.ends_with(end) {
                    return verb[..verb.len() - 2].to_string();
                }
            }
            match verb.strip_suffix('s') {
                Some(stem) if !stem.ends_with(['s', 'u', 'i']) => stem.to_string(),
                _ => verb.to_string(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stray_backslashes_go() {
        assert_eq!(
            tidy("The kettle is $45.", "The \\$45 kettle"),
            "The $45 kettle"
        );
        let path = "Open C:\\$tmp first.";
        assert_eq!(tidy(path, path), path);
    }

    #[test]
    fn a_space_before_a_comma_goes() {
        let spaced = "Starts June 15, 2027 , 2,000 titles";
        assert_eq!(
            tidy("It starts June 15, 2027.", spaced),
            "Starts June 15, 2027, 2,000 titles"
        );
        assert_eq!(tidy("Type a , b here.", "Type a , b"), "Type a , b");
    }

    #[test]
    fn a_joined_word_loses_its_capital() {
        let src = "Classes fill fast. Cancellations close at noon. Ask Priya Rao. Update the list with Rosa.";
        assert_eq!(
            tidy(src, "Join the waitlist; Cancellations close at noon"),
            "Join the waitlist; cancellations close at noon"
        );
        assert_eq!(
            tidy(src, "Rosa, You update the list"),
            "Rosa, you update the list"
        );
        let src =
            "Borrow for 7 days. Overdue items cost $1. Brief pauses help. Teams meet in Slack.";
        for (from, to) in [
            (
                "Borrow for 7 days, and Overdue items cost $1",
                "Borrow for 7 days, and overdue items cost $1",
            ),
            (
                "Borrow for 7 days and Overdue items cost $1",
                "Borrow for 7 days and overdue items cost $1",
            ),
            (
                "Take a walk; Brief pauses help",
                "Take a walk; brief pauses help",
            ),
        ] {
            assert_eq!(tidy(src, from), to);
        }
        let src = "Priya, the plumber, Marcus, is coming. Response A wins. Response B loses. Older pieces last.";
        for (from, to) in [
            (
                "Priya \u{2014} Marcus the plumber is coming",
                "Priya \u{2014} Marcus the plumber is coming",
            ),
            ("A wins, Response B loses", "A wins, Response B loses"),
            (
                "It held and Older pieces last",
                "It held and older pieces last",
            ),
        ] {
            assert_eq!(tidy(src, from), to);
        }
        let src = "- Pump the tire to 80 psi. Refit the wheel. Choose a seat. Items left in it go. Rosa checks.";
        for (from, to) in [
            (
                "Remove the nail, Refit the wheel, then Choose a seat",
                "Remove the nail, refit the wheel, then choose a seat",
            ),
            ("Pump evenly, Pump to 80 psi", "Pump evenly, pump to 80 psi"),
            (
                "Open \"Seats,\" then Choose a seat",
                "Open \"Seats,\" then choose a seat",
            ),
            (
                "Open \"Seats,\" then Rosa checks",
                "Open \"Seats,\" then Rosa checks",
            ),
            (
                "Clear the entrance \u{2014} Items left in it go",
                "Clear the entrance \u{2014} items left in it go",
            ),
            ("Refit it, then Rosa checks", "Refit it, then Rosa checks"),
            (
                "Refit it \u{2014} Rosa checks",
                "Refit it \u{2014} Rosa checks",
            ),
        ] {
            assert_eq!(tidy(src, from), to);
        }
        let src = "Tell the operations team. The update is led by Liam Ross, Operations Manager.";
        for (from, to) in [
            (
                "It is due in May, Operations Manager Liam Ross leads it",
                "It is due in May, Operations Manager Liam Ross leads it",
            ),
            (
                "It is due in May, Operations are told",
                "It is due in May, operations are told",
            ),
        ] {
            assert_eq!(tidy(src, from), to);
        }
        let src =
            "Borrow for 7 days. Overdue items cost $1. Brief pauses help. Teams meet in Slack.";
        assert_eq!(tidy(src, "Use Slack and Teams"), "Use Slack and Teams");
        assert_eq!(
            tidy(
                "Find the valve. Place a bucket under it.",
                "Find the valve, Place a bucket"
            ),
            "Find the valve, place a bucket"
        );
        assert_eq!(
            tidy(
                "The key is logged. Replace that value. Despite that, ask Priya.",
                "The key is logged; Replace it, Despite that"
            ),
            "The key is logged; replace it, despite that"
        );
        let src = "Classes fill fast. Cancellations close at noon. Ask Priya Rao. Update the list with Rosa.";
        for same in [
            "Classes fill; Priya can help",
            "Ask Rao, Rosa and Priya",
            "It opens in spring, March 3; I can go",
            "They said \"fast; Classes fill\" twice",
            "Our desk can help\n\nMara Chen, Support",
            "Our desk can help\n\nMara Chen, Support Lead",
        ] {
            assert_eq!(tidy(src, same), same);
        }
    }

    #[test]
    fn a_guessed_pronoun_becomes_they() {
        let src = "Maya Patel starts Monday. Send questions to Maya Patel.";
        for (from, to) in [
            (
                "She's in on Monday, ask her then",
                "They're in on Monday, ask them then",
            ),
            (
                "Maya starts Monday; she takes her questions then",
                "Maya starts Monday; they take their questions then",
            ),
            (
                "Use his, and send his Q3 report",
                "Use theirs, and send their Q3 report",
            ),
            (
                "He also replies fast, so email him",
                "They also reply fast, so email them",
            ),
            (
                "She tests 3144, rejects 3700, and accepts 4000",
                "They test 3144, reject 3700, and accept 4000",
            ),
            (
                "She starts Monday and takes over the desk",
                "They start Monday and take over the desk",
            ),
            (
                "She'll start Monday and she was told",
                "They'll start Monday and they were told",
            ),
        ] {
            assert_eq!(tidy(src, from), to);
        }
        let known = "Maya starts Monday. She takes questions.";
        assert_eq!(
            tidy(known, "Maya's in Monday; she helps"),
            "Maya's in Monday; she helps"
        );
    }
}
