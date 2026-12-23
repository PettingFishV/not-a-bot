//! Small fixed repairs around a rewrite: how sure a claim is, a qualifier a
//! document needs, a doubled limit, and whether an edit leaves a broken sentence.

use crate::core::drift::{sentences, stem};
use crate::core::facts::FUNCTION_WORDS;
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::HashSet;

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("claims pattern")
}

static MAY: Lazy<Regex> = Lazy::new(|| {
    re(
        r"\b(may|might) (?:(?:also|still|even|then|not|well) )?(?:(?:have been|be|have|get) )?([a-z]{3,})",
    )
});
static CAN_BE: Lazy<Regex> = Lazy::new(|| re(r"\b(?:can|could) (?:also |still )?be ([a-z]{3,})"));
static OURS: Lazy<Regex> = Lazy::new(|| re(r"(?i)\b(?:i|we)(?:['\u{2019}]ll| will)\b"));
static PLANNED: Lazy<Regex> = Lazy::new(|| {
    re(
        r"(?i)\b(?:planned|expected|intended|proposed|tentative|tentatively|should|(?:plan|plans|planning|expects?|intends?|hopes?|hoping|aims?|aiming) to)\b",
    )
});
static FIRM: Lazy<Regex> = Lazy::new(|| {
    re(
        r"(?i)['\u{2019}]ll\b(?: definitely)?|\bwill\b(?: definitely)?|\bwon['\u{2019}]t\b|\b(?:is|are) going to\b|\bgonna\b",
    )
});
static SOFT: Lazy<Regex> = Lazy::new(|| {
    re(
        r"(?i)\b(?:may|might|could|can|should|maybe|perhaps|possibly|probably|likely|risk|chance|plan|plans|planned|planning|aim|aiming|hope|hoping|hopefully|expect|expected|expecting|tentative|tentatively|due|supposed|meant|think|target|targeting|if all goes well)\b",
    )
});
static CLAUSE: Lazy<Regex> =
    Lazy::new(|| re(r"[.!?;,:]\s+|\n|\s(?:or|and|but|so|because|though|although|if|when)\s"));

/// Byte ranges of the clauses of `text`.
fn clauses(text: &str) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    let mut at = 0;
    for m in CLAUSE.find_iter(text) {
        out.push(at..m.start());
        at = m.end();
    }
    out.push(at..text.len());
    out
}

/// The plain form of an irregular participle, else its stem.
fn plain_verb(word: &str) -> String {
    match word {
        "sold" => "sell",
        "given" => "give",
        "sent" => "send",
        "taken" => "take",
        "made" => "make",
        "paid" => "pay",
        "bought" => "buy",
        "kept" => "keep",
        "built" => "build",
        "held" => "hold",
        "lent" => "lend",
        _ => return stem(word),
    }
    .to_string()
}

/// Content stems and digit tokens ("3.2.2", "#410"), contractions cut off.
fn keys(text: &str) -> HashSet<String> {
    text.to_lowercase()
        .split_whitespace()
        .map(|w| w.split(['\'', '\u{2019}']).next().unwrap_or(""))
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|w| w.len() > 2 || w.chars().any(|c| c.is_ascii_digit()))
        .filter(|w| !FUNCTION_WORDS.contains(w) && !FIRM.is_match(w) && !PLANNED.is_match(w))
        .map(|w| {
            if w.chars().any(|c| c.is_ascii_digit()) {
                w.to_string()
            } else {
                stem(w)
            }
        })
        .collect()
}

/// "They may be towed" must not come back as "you'll get towed", nor "is
/// planned for 3.2.2" as "3.2.2 will fix it": the firm verb of such a clause
/// turns into "may" or "should".
pub fn keep_certainty(original: &str, text: &str) -> String {
    let source = sentences(original);
    let firm_there = |own: &HashSet<String>, least: usize| {
        clauses(original).into_iter().any(|c| {
            let c = &original[c];
            FIRM.is_match(c) && keys(c).intersection(own).count() >= least
        })
    };
    let text = &keep_tentative(&source, text);
    let mut out = text.to_string();
    for range in clauses(text).into_iter().rev() {
        let clause = &text[range.clone()];
        let Some(verb) = FIRM.find(clause) else {
            continue;
        };
        if SOFT.is_match(clause) {
            continue;
        }
        let own = keys(clause);
        let ours = OURS.is_match(clause);
        let no = verb.as_str().to_lowercase().starts_with("won");
        let modal = source.iter().find_map(|s| {
            let may = MAY
                .captures_iter(s)
                .find(|c| own.contains(&plain_verb(&c[2])))
                .map(|c| c[1].to_string())
                // "It can be sold" is no promise that "we'll sell it".
                .or_else(|| {
                    CAN_BE
                        .captures_iter(s)
                        .find(|c| ours && own.contains(&plain_verb(&c[1])))
                        .map(|_| "can".to_string())
                });
            if may.is_some() && !firm_there(&own, 1) {
                return may;
            }
            (!no && PLANNED.is_match(s)
                && !FIRM.is_match(s)
                && keys(s).intersection(&own).count() >= 2
                && !firm_there(&own, 2))
            .then(|| "should".to_string())
        });
        if let Some(modal) = modal {
            let glued = verb.as_str().starts_with(['\'', '\u{2019}']);
            let new = format!(
                "{}{modal}{}",
                if glued { " " } else { "" },
                if no { " not" } else { "" }
            );
            let at = range.start + verb.start();
            out.replace_range(at..range.start + verb.end(), &new);
        }
    }
    out
}

/// "Tentatively booked for 4 June" must not come back as "it's set for June 4".
fn keep_tentative(source: &[&str], text: &str) -> String {
    static LOOSE: Lazy<Regex> =
        Lazy::new(|| re(r"(?i)\b(?:tentative|tentatively|provisional|provisionally)\b"));
    static SETTLED: Lazy<Regex> = Lazy::new(|| {
        re(
            r"(?i)(?:\b(?:is|are|was|were)|['\u{2019}](?:s|re)) ((?:set|scheduled|booked|down|slated|fixed) (?:for|on|to)\b)",
        )
    });
    let mut out = text.to_string();
    for range in clauses(text).into_iter().rev() {
        let clause = &text[range.clone()];
        let Some(settled) = SETTLED.captures(clause).and_then(|c| c.get(1)) else {
            continue;
        };
        let own = keys(clause);
        if !SOFT.is_match(clause)
            && !LOOSE.is_match(clause)
            && source
                .iter()
                .any(|s| LOOSE.is_match(s) && keys(s).intersection(&own).count() >= 2)
        {
            out.insert_str(range.start + settled.start(), "tentatively ");
        }
    }
    out
}

static NEEDED: Lazy<Regex> = Lazy::new(|| {
    re(
        r"(?i)\b(?:an?|the|your|their|his|her|its|our|my|any|with|of|and|or|for|only|no|new) (valid|signed|original|certified|written|unopened|unused|sealed|stamped|non-refundable|refundable|provisional) ([\w-]+)(?: ([\w-]+))?",
    )
});

/// Puts back "valid" in "a valid photo ID" and its like when the rewrite names
/// the thing but not the condition on it.
pub fn keep_qualifiers(original: &str, text: &str) -> String {
    let mut out = text.to_string();
    for c in NEEDED.captures_iter(original) {
        let quality = c[1].to_lowercase();
        let (one, two) = (c[2].to_string(), c.get(3).map(|m| m.as_str().to_string()));
        if FUNCTION_WORDS.contains(&one.to_lowercase().as_str())
            || re(&format!(r"(?i)\b{}\b", regex::escape(&quality))).is_match(&out)
        {
            continue;
        }
        let both = two.map(|t| format!("{one} {t}"));
        for noun in both.into_iter().chain([one]) {
            let find = re(&format!(r"(?i)\b(an? )?({})\b", regex::escape(&noun)));
            let hits: Vec<_> = find.captures_iter(&out).collect();
            if hits.is_empty() {
                continue;
            }
            // Two of them: no telling which one the condition is on.
            if hits.len() == 1 && find.find_iter(original).count() == 1 {
                let whole = hits[0].get(0).expect("match").range();
                let article = hits[0].get(1).map(|m| {
                    let an = quality.starts_with(['a', 'e', 'i', 'o', 'u']);
                    let a = if an { "an " } else { "a " };
                    if m.as_str().starts_with('A') {
                        a.replacen('a', "A", 1)
                    } else {
                        a.to_string()
                    }
                });
                // A sentence that opens on the noun would need a new capital.
                let opens = article.is_none()
                    && out[..whole.start]
                        .trim_end()
                        .chars()
                        .next_back()
                        .is_none_or(|c| matches!(c, '.' | '!' | '?'));
                if !opens {
                    let new = format!("{}{quality} {}", article.unwrap_or_default(), &hits[0][2]);
                    out.replace_range(whole, &new);
                }
            }
            break;
        }
    }
    out
}

/// One limit where an edit left two: "don't start until no earlier than May 3"
/// is "don't start before May 3", "by no later than" is "by".
pub fn single_limits(text: &str) -> String {
    static EARLIEST: Lazy<Regex> = Lazy::new(|| {
        re(
            r"(?i)\b(until|till|before|after|from) (?:after )?(?:no|not) (?:earlier|sooner|before) than\b",
        )
    });
    static LATEST: Lazy<Regex> =
        Lazy::new(|| re(r"(?i)\b(by|before|until) (?:no|not) later than\b"));
    static MOST: Lazy<Regex> = Lazy::new(|| {
        re(r"(?i)\b(up to|at most|no more than|within) (?:up to|at most|no more than|within)\b")
    });
    static NOT: Lazy<Regex> = Lazy::new(|| re(r"(?i)\b(?:not|never)\b|n['\u{2019}]t\b"));
    let s = EARLIEST.replace_all(text, |c: &regex::Captures| {
        let at = c.get(0).expect("match").start();
        let before = text[..at]
            .rsplit(['.', '!', '?', '\n', ','])
            .next()
            .unwrap_or("");
        let until = matches!(c[1].to_lowercase().as_str(), "until" | "till" | "before");
        if until && NOT.is_match(before) {
            "before"
        } else {
            "no earlier than"
        }
        .to_string()
    });
    let s = LATEST.replace_all(&s, "by");
    MOST.replace_all(&s, "$1").into_owned()
}

/// Whether swapping `from` for `to` in `before` leaves a sentence that does not
/// hold together: a phrase or word said twice where they join ("the rest can
/// be sold or donate the rest"), or a verb form its partner does not share.
pub fn breaks_sentence(before: &str, from: &str, to: &str) -> bool {
    let Some(at) = before.find(from) else {
        return false;
    };
    let head = before[..at]
        .rsplit(['.', '!', '?', '\n'])
        .next()
        .unwrap_or("");
    let rest = &before[at + from.len()..];
    let tail = rest.split(['.', '!', '?', '\n']).next().unwrap_or("");
    let words = |s: &str| -> Vec<String> {
        s.split_whitespace()
            .map(|w| {
                w.trim_matches(|c: char| !c.is_alphanumeric())
                    .to_lowercase()
            })
            .filter(|w| !w.is_empty())
            .collect()
    };
    let twins = |mid: &str| -> usize {
        let w = words(&format!("{head}{mid}{tail}"));
        let doubled = w
            .windows(2)
            .filter(|p| p[0] == p[1] && !matches!(p[0].as_str(), "that" | "had"))
            .count();
        let pairs: Vec<&[String]> = w.windows(2).collect();
        let content = |p: &[String]| {
            p.iter()
                .any(|x| x.len() > 2 && !FUNCTION_WORDS.contains(&x.as_str()))
        };
        doubled
            + pairs
                .iter()
                .enumerate()
                .filter(|(i, p)| content(p) && pairs.iter().skip(i + 2).take(8).any(|q| q == *p))
                .count()
    };
    if !to.is_empty() && twins(to) > twins(from) {
        return true;
    }
    // "can be sold" joined to a bare "or donate".
    let (f, t, next) = (words(from), words(to), words(tail));
    let be = |w: &[String]| {
        w.iter()
            .rev()
            .skip(1)
            .take(2)
            .any(|x| matches!(x.as_str(), "be" | "been" | "is" | "are" | "was" | "were"))
    };
    let participle = t.last().is_some_and(|w| {
        w.ends_with("ed")
            || matches!(
                w.as_str(),
                "sold" | "sent" | "given" | "made" | "paid" | "done" | "taken" | "kept" | "held"
            )
    });
    let joined = tail.starts_with(" or ") || tail.starts_with(" and ");
    joined
        && participle
        && be(&t)
        && !be(&f)
        && next
            .get(1)
            .is_some_and(|w| !w.ends_with("ed") && !w.ends_with("ing"))
        && f.last() != t.last()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_possible_or_planned_thing_stays_one() {
        for (o, t, want) in [
            (
                "Bikes left in the hall may be removed at the owner's cost.",
                "Leave a bike in the hall and it'll be removed at your cost.",
                "Leave a bike in the hall and it may be removed at your cost.",
            ),
            (
                "Late entries might not be accepted.",
                "Late entries won't be accepted.",
                "Late entries might not be accepted.",
            ),
            (
                "Dark mode is planned for release 7.4.",
                "Release 7.4 will have dark mode.",
                "Release 7.4 should have dark mode.",
            ),
            (
                "The old bikes can be lent out or recycled.",
                "We'll lend out or recycle the old bikes.",
                "We can lend out or recycle the old bikes.",
            ),
            (
                "The parcel is expected to reach Oslo on Monday.",
                "The parcel'll reach Oslo Monday.",
                "The parcel should reach Oslo Monday.",
            ),
            (
                "The choir rehearsal is tentatively booked for 4 June.",
                "Choir rehearsal's set for June 4.",
                "Choir rehearsal's tentatively set for June 4.",
            ),
        ] {
            assert_eq!(keep_certainty(o, t), want);
        }
    }

    #[test]
    fn a_sure_or_hedged_claim_is_left_alone() {
        for (o, t) in [
            (
                "The lift will be closed on Monday.",
                "The lift'll be closed Monday.",
            ),
            ("Your order may be delayed.", "Your order could be delayed."),
            (
                "The dinner is booked for 4 June. The menu is tentative.",
                "Dinner's set for June 4. The menu may change.",
            ),
            ("You may bring a guest.", "Bring a guest if you like."),
            (
                "Refunds can be sent by post.",
                "Your bank'll send a letter.",
            ),
            // Another sentence, about something else.
            (
                "The fix is planned for May. We will call you tomorrow.",
                "Fix is planned for May. We'll call you tomorrow.",
            ),
            (
                "It may rain. The match will start at 3 pm.",
                "It may rain. The match will start at 3 pm.",
            ),
        ] {
            assert_eq!(keep_certainty(o, t), t);
        }
    }

    #[test]
    fn a_condition_on_a_document_comes_back() {
        for (o, t, want) in [
            (
                "Please bring a valid bus pass and a form.",
                "Bring a bus pass and a form.",
                "Bring a valid bus pass and a form.",
            ),
            (
                "Send us the original receipt.",
                "Just send a receipt.",
                "Just send an original receipt.",
            ),
            (
                "Attach a signed contract.",
                "Attach the contract.",
                "Attach the signed contract.",
            ),
        ] {
            assert_eq!(keep_qualifiers(o, t), want);
        }
        for (o, t) in [
            // Kept already, not named at all, or not clear which one.
            ("Bring a valid pass.", "Your pass must be valid."),
            ("Bring a valid pass.", "Come to the desk."),
            ("Bring a valid pass or a day pass.", "Bring a pass."),
            ("It is written by Tom and signed off.", "Tom wrote it."),
        ] {
            assert_eq!(keep_qualifiers(o, t), t);
        }
    }

    #[test]
    fn two_limits_in_a_row_become_one() {
        for (t, want) in [
            (
                "Please don't call until no earlier than June 9.",
                "Please don't call before June 9.",
            ),
            ("Send it by no later than Friday.", "Send it by Friday."),
            (
                "Start after no earlier than 9 am.",
                "Start no earlier than 9 am.",
            ),
            ("Takes up to no more than 5 days.", "Takes up to 5 days."),
            (
                "Start no earlier than June 9.",
                "Start no earlier than June 9.",
            ),
            ("Wait until June 9.", "Wait until June 9."),
        ] {
            assert_eq!(single_limits(t), want);
        }
    }

    #[test]
    fn an_edit_that_breaks_the_sentence_is_seen() {
        let t = "Ana keeps the bikes; we'll rent or lend the other boats in the shed.";
        assert!(breaks_sentence(
            t,
            "we'll rent",
            "the other boats can be rented"
        ));
        assert!(breaks_sentence(t, "we'll rent", "they can be rented"));
        assert!(breaks_sentence("Call the desk today.", "Call", "Call the"));
        assert!(!breaks_sentence(
            t,
            "we'll rent or lend the other boats",
            "the other boats can be rented or lent"
        ));
        assert!(!breaks_sentence(t, "bikes", "3 bikes"));
        assert!(!breaks_sentence("It is safe and quick.", "safe", "tested"));
    }
}
