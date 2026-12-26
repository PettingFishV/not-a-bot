//! Who a sentence is about, in texts that compare labelled things ("Response A",
//! "Option B"), and points a rewrite may have lost.

use crate::core::drift::{content_stems, is_filler, sentences};
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::BTreeSet;

/// "Response A" and "Response B": the shared head word and the letters.
struct Labels {
    head: String,
    ids: BTreeSet<char>,
}

/// The labelled things `original` compares; `None` with fewer than two.
fn labels(original: &str) -> Option<Labels> {
    static LABEL: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"\b([A-Z][a-z]{2,}) ([A-H])\b").expect("label"));
    let mut found: Vec<Labels> = Vec::new();
    for c in LABEL.captures_iter(original) {
        let id = c[2].chars().next()?;
        match found.iter_mut().find(|l| l.head == c[1]) {
            Some(l) => {
                l.ids.insert(id);
            }
            None => found.push(Labels {
                head: c[1].to_string(),
                ids: BTreeSet::from([id]),
            }),
        }
    }
    found.into_iter().find(|l| l.ids.len() > 1)
}

/// Verbs that open a sentence with its subject left out: "Didn't mention the restart."
const BARE: &[&str] = &[
    "didn't",
    "doesn't",
    "did",
    "does",
    "don't",
    "hasn't",
    "has",
    "had",
    "hadn't",
    "isn't",
    "is",
    "wasn't",
    "was",
    "won't",
    "can't",
    "couldn't",
    "never",
    "misses",
    "missed",
    "skips",
    "skipped",
    "forgets",
    "forgot",
    "leaves",
    "left",
    "fails",
    "failed",
    "adds",
    "added",
    "keeps",
    "kept",
    "gets",
    "got",
    "gives",
    "gave",
    "finds",
    "found",
    "blames",
    "blamed",
    "tells",
    "told",
    "says",
    "said",
    "changes",
    "changed",
    "touches",
    "touched",
    "breaks",
    "broke",
    "flips",
    "flipped",
    "drops",
    "dropped",
    "mentions",
    "mentioned",
    "needs",
    "needed",
    "makes",
    "made",
    "uses",
    "used",
    "covers",
    "covered",
    "repeats",
    "repeated",
    "ignores",
    "ignored",
    "invents",
    "invented",
    "suggests",
    "suggested",
    "costs",
    "takes",
    "took",
    "omits",
    "omitted",
    "lacks",
    "lacked",
    "recommends",
    "recommended",
    "lasts",
    "lasted",
    "runs",
    "ran",
    "spots",
    "spotted",
];

/// Words that may stand before a left-out subject: "Still didn't mention it."
const BEFORE: &[&str] = &[
    "still", "also", "just", "only", "but", "and", "though", "yet", "plus",
];

impl Labels {
    /// The label at the start of `s`, at most `within` words in; the bare
    /// letter counts when a verb or "'s" follows it.
    fn leading(&self, s: &str, within: usize) -> Option<char> {
        let words: Vec<&str> = s.split_whitespace().collect();
        words.iter().enumerate().take(within).find_map(|(k, w)| {
            let w = w.trim_start_matches(|c: char| !c.is_alphanumeric());
            let id = w.chars().next().filter(|c| self.ids.contains(c))?;
            let rest = &w[1..];
            let owns = rest.starts_with("'s") || rest.starts_with('\u{2019}');
            if !owns && rest.starts_with(char::is_alphanumeric) {
                return None;
            }
            let headed =
                k > 0 && words[k - 1].trim_matches(|c: char| !c.is_alphabetic()) == self.head;
            let verb = words.get(k + 1).is_some_and(|n| {
                BARE.contains(&n.to_lowercase().replace('\u{2019}', "'").as_str())
            });
            (headed || owns || verb).then_some(id)
        })
    }

    /// Each sentence of `original` with whom it is about, and whom the text was
    /// about by then; "it" carries the last one on.
    fn source<'a>(&self, original: &'a str) -> Vec<(Option<char>, Option<char>, &'a str)> {
        let mut about = None;
        sentences(original)
            .into_iter()
            .map(|s| {
                let own = self.leading(s, usize::MAX);
                let carried = open_subject(s.trim_start_matches("However, "))
                    .is_some()
                    .then_some(about)
                    .flatten();
                let who = own.filter(|_| carried.is_none()).or(carried);
                about = who.or(about);
                (who, about, s)
            })
            .collect()
    }

    fn name(&self, id: char, text: &str) -> String {
        if text.contains(&format!("{} ", self.head)) {
            format!("{} {id}", self.head)
        } else {
            id.to_string()
        }
    }
}

/// Where the left-out or "it" subject of `s` stands: the byte range to replace
/// with a name, empty when the sentence opens on its verb.
fn open_subject(s: &str) -> Option<std::ops::Range<usize>> {
    static OPEN: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"^\s*((?:[A-Za-z]+,? )?)([A-Za-z]+(?:['\u{2019}][a-z]+)?)").expect("open")
    });
    let c = OPEN.captures(s)?;
    let first = c[1].trim().trim_end_matches(',').to_lowercase();
    let at = c.get(2)?;
    let word = at.as_str().to_lowercase().replace('\u{2019}', "'");
    let (word, at) = if first.is_empty() || BEFORE.contains(&first.as_str()) {
        (word, at.range())
    } else {
        (first, c.get(1)?.range())
    };
    if word == "it" || word == "it's" {
        Some(at.start..at.start + 2)
    } else if BARE.contains(&word.as_str()) {
        Some(at.start..at.start)
    } else {
        None
    }
}

/// A sentence about Response A must not follow one about Response B without
/// saying so: "Didn't mention the restart" gets its "Response A" back.
pub fn keep_subjects(original: &str, text: &str) -> String {
    let Some(labels) = labels(original) else {
        return text.to_string();
    };
    let source = labels.source(original);
    // "It checks the lifts, while Response A sends": only the first half is "it".
    static TURN: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?:\b(?:while|whereas|but)|;) (?:[A-Z][a-z]+ )?[A-H]\b").expect("turn")
    });
    let mut out = String::new();
    let mut topic = None;
    for s in sentences(text) {
        if let Some(id) = labels.leading(s, 4) {
            topic = Some(id);
            out.push_str(s);
            continue;
        }
        let Some(gap) = open_subject(s) else {
            out.push_str(s);
            continue;
        };
        let half = TURN.find(s).map_or(s, |m| &s[..m.start()]);
        let own = content_stems(half);
        let home = source
            .iter()
            .map(|(who, _, o)| (own.intersection(&content_stems(o)).count(), *who))
            .filter(|(n, _)| *n >= 2)
            .max_by_key(|(n, _)| *n)
            .and_then(|(_, who)| who);
        match home {
            Some(id) if topic.is_some_and(|t| t != id) => {
                let bare = gap.is_empty();
                out.push_str(&s[..gap.start]);
                out.push_str(&labels.name(id, original));
                if bare {
                    out.push(' ');
                    let mut rest = s[gap.end..].chars();
                    out.extend(rest.next().map(|c| c.to_ascii_lowercase()));
                    out.push_str(rest.as_str());
                } else {
                    out.push_str(&s[gap.end..]);
                }
                topic = Some(id);
            }
            _ => out.push_str(s),
        }
    }
    out
}

/// An original sentence the drift guard put back may say "this suggestion" and
/// land among the points about the other side. It moves behind a sentence about
/// its own side.
pub fn keep_sides(original: &str, text: &str) -> String {
    let Some(labels) = labels(original) else {
        return text.to_string();
    };
    let source = labels.source(original);
    let from = |s: &str| source.iter().position(|(_, _, o)| o.trim() == s.trim());
    let mut parts: Vec<String> = sentences(text).into_iter().map(String::from).collect();
    // Whom each sentence of the result reads as being about.
    let read = |parts: &[String]| -> Vec<Option<char>> {
        let mut topic = None;
        parts
            .iter()
            .map(|s| {
                topic = labels.leading(s, 4).or(topic);
                topic
            })
            .collect()
    };
    for (at, (_, side, s)) in source.iter().enumerate() {
        let Some(side) = side.filter(|_| labels.leading(s, usize::MAX).is_none()) else {
            continue;
        };
        let Some(k) = parts.iter().position(|p| from(p) == Some(at)) else {
            continue;
        };
        let topics = read(&parts);
        if topics[k] == Some(side) {
            continue;
        }
        // Behind the sentence closest to what stood before it.
        let before = content_stems(at.checked_sub(1).map_or("", |i| source[i].2));
        let mut home = None;
        for (j, p) in parts.iter().enumerate() {
            if j != k && topics[j] == Some(side) {
                let n = before.intersection(&content_stems(p)).count();
                if home.is_none_or(|(best, _)| n > best) {
                    home = Some((n, j));
                }
            }
        }
        let Some((_, mut j)) = home else { continue };
        let moved = parts.remove(k);
        let body = moved.trim_end().to_string();
        let gap = &moved[body.len()..];
        // The break it leaves goes to the sentence in front of it.
        if k > 0 && (gap.contains('\n') || gap.is_empty()) {
            let end = parts[k - 1].trim_end().len();
            parts[k - 1].replace_range(end.., gap);
        }
        if j > k {
            j -= 1;
        }
        let end = parts[j].trim_end().len();
        let gap = parts[j].split_off(end);
        parts[j].push(' ');
        parts.insert(j + 1, body + &gap);
    }
    parts.concat()
}

/// Most sentences named to the repair hop.
const MAX_THIN: usize = 6;

/// Sentences of `original` with a clause that left little trace in `text`, thinnest first:
/// the repair hop checks whether their point is still made.
pub fn thin_points(original: &str, text: &str) -> Vec<String> {
    let kept = content_stems(text);
    let mut thin: Vec<(f64, &str)> = sentences(original)
        .into_iter()
        .filter(|s| !is_filler(s))
        .filter_map(|s| {
            // "Raises the limit for X only, leaving Y alone": either half can go missing.
            let share = std::iter::once(s)
                .chain(s.split(", "))
                .map(content_stems)
                .filter(|own| own.len() >= 5)
                .map(|own| own.intersection(&kept).count() as f64 / own.len() as f64)
                .fold(1.0, f64::min);
            (share < 0.5).then_some((share, s.trim()))
        })
        .collect();
    thin.sort_by(|a, b| a.0.total_cmp(&b.0));
    thin.into_iter()
        .take(MAX_THIN)
        .map(|(_, s)| s.to_string())
        .collect()
}

/// Sentences of `original` that say a thing went up or down ("raises the
/// limit") when `text` has no word for that at all, each with the lost words.
pub fn lost_changes(original: &str, text: &str) -> Vec<(String, String)> {
    static CHANGES: Lazy<[(Regex, Regex); 2]> = Lazy::new(|| {
        [
            (
                r"(?i)\b(?:raise[sd]|increase[sd]|extend(?:s|ed)|lengthen(?:s|ed)) (?:the|its|our|their|this|that) [\w-]+",
                r"(?i)\b(?:rais|increas|exten|lengthen|bump|lift|longer|higher|up (?:the|to|from|by)\b|doubl|grow|grew|from \S+ to\b)",
            ),
            (
                r"(?i)\b(?:lower(?:s|ed)|reduce[sd]|decrease[sd]|shorten(?:s|ed)) (?:the|its|our|their|this|that) [\w-]+",
                r"(?i)\b(?:lower|reduc|decreas|shorte|cut|drop|trim|fewer|down (?:the|to|from|by)\b|halv|smaller|from \S+ to\b)",
            ),
        ]
        .map(|(said, kept)| (Regex::new(said).expect("said"), Regex::new(kept).expect("kept")))
    });
    let mut out = Vec::new();
    for s in sentences(original) {
        for (said, kept) in CHANGES.iter() {
            if let Some(m) = said.find(s).filter(|_| !kept.is_match(text)) {
                out.push((s.trim().to_string(), m.as_str().to_string()));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str = "Response A is the better one because it finds the cause: the page cache is never cleared. It then adds a rule that clears the cache on every deploy.\n\nResponse B blames the network and asks for a faster line. The page would still be stale.\n\nResponse A is not perfect. It does not mention that the old cache must be deleted by hand first.";

    #[test]
    fn a_sentence_that_lost_its_subject_gets_it_back() {
        let text = "Response A wins, it found that the page cache is never cleared.\n\nResponse B blames the network.\n\nDidn't mention deleting the old cache by hand first, so go with Response A.";
        assert_eq!(
            keep_subjects(SOURCE, text),
            text.replace("Didn't", "Response A didn't")
        );
        let it = text.replace("Didn't mention", "It doesn't mention");
        assert_eq!(
            keep_subjects(SOURCE, &it),
            it.replace("It doesn't", "Response A doesn't")
        );
    }

    #[test]
    fn it_is_not_the_side_named_in_the_other_half() {
        let source = "Response B is stronger. B checks that the lifts at the station work. Response A sends the user up a flight of 46 steps, which strands everything scheduled afterward.";
        let text = "Response B is the better plan. It first checks the lifts work, while Response A sends the user up a flight of 46 steps and strands everything scheduled afterward.";
        assert_eq!(keep_subjects(source, text), text);
    }

    #[test]
    fn a_clear_subject_is_left_alone() {
        for text in [
            // Still about B.
            "Response B blames the network. Asks for a faster line, and the page stays stale.",
            // Named already.
            "Response B blames the network. Response A didn't mention deleting the old cache by hand.",
            // Not about either.
            "Response B blames the network. Pages stay stale.",
        ] {
            assert_eq!(keep_subjects(SOURCE, text), text);
        }
        // Nothing is compared.
        let one = "Response A finds it. It does not mention the old cache.";
        assert_eq!(
            keep_subjects(one, "Didn't mention the old cache."),
            "Didn't mention the old cache."
        );
    }

    #[test]
    fn a_put_back_lands_on_its_own_side() {
        let original = "Response A finds the cause: the page cache is never cleared. It adds a rule that clears it.\n\nResponse B blames the network and asks for a faster line. While this idea is well explained, it does not touch the cause.\n\nOverall, Response A is better.";
        let stray = "While this idea is well explained, it does not touch the cause.";
        let bad = format!("Response A finds the cause, the page cache. {stray}\n\nResponse B blames the network, wants a faster line.\n\nPick Response A.");
        let good = format!("Response A finds the cause, the page cache.\n\nResponse B blames the network, wants a faster line. {stray}\n\nPick Response A.");
        assert_eq!(keep_sides(original, &bad), good);
        assert_eq!(keep_sides(original, &good), good);
        assert_eq!(keep_sides(original, original), original);
        // At the very end, and before any side is named.
        let last = format!("Response B blames the network. Response A finds the cause. {stray}");
        assert_eq!(
            keep_sides(original, &last),
            format!("Response B blames the network. {stray} Response A finds the cause.")
        );
        let first = format!("{stray} Response B blames the network.");
        assert_eq!(
            keep_sides(original, &first),
            format!("Response B blames the network. {stray}")
        );
        // Nobody to stand behind: it stays.
        let alone = format!("Response A finds the cause. {stray}");
        assert_eq!(keep_sides(original, &alone), alone);
    }

    #[test]
    fn a_change_with_no_word_left_for_it_is_named() {
        let original = "Option A finds the slow query. It then raises the limit for the report page only, leaving the other pages alone.";
        let lost = lost_changes(original, "Option A finds the slow query and leaves the other pages alone, which may trip people up.");
        assert_eq!(lost.len(), 1);
        assert_eq!(lost[0].1, "raises the limit");
        for kept in [
            "Option A finds the slow query and bumps the limit on the report page.",
            "Option A finds the slow query. Higher limit, report page only.",
        ] {
            assert!(lost_changes(original, kept).is_empty(), "{kept}");
        }
    }

    #[test]
    fn a_point_with_little_trace_is_named() {
        let text = "Response A wins, it found that the page cache is never cleared. Response B blames the network, wants a faster line, page still stale. Response A didn't mention deleting the old cache by hand first.";
        assert_eq!(
            thin_points(SOURCE, text),
            ["It then adds a rule that clears the cache on every deploy."]
        );
        assert!(thin_points(SOURCE, SOURCE).is_empty());
    }
}
