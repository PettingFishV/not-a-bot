//! Semantic-drift guard for rewrites. Token facts miss most real drift: a
//! flipped negation, a hedge that appears, a request turned into a command, a
//! clause invented. This module compares a rewrite with the original on
//! logic words, mood and length, and falls back to the original sentence (or
//! paragraph) where they disagree. It also keeps the original's ASCII
//! punctuation habits and spots a model answering "nothing to translate".

use crate::core::facts::{contains_word, missing_facts, FUNCTION_WORDS};
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::BTreeMap;

/// Words whose count must match between original and rewrite, per group.
/// Synonyms share a group so a rewrite may swap them ("every" for "each").
const GROUPS: &[(&str, &[&str])] = &[
    (
        "negation",
        &[
            "not", "no", "never", "none", "neither", "nor", "without", "nothing", "nobody",
        ],
    ),
    (
        "limit",
        &[
            "unless", "except", "only", "until", "before", "after", "within", "exactly", "least",
        ],
    ),
    ("all", &["all", "every", "each", "both", "always"]),
    ("any", &["any", "either", "anyone", "anything"]),
    (
        "approximation",
        &[
            "some",
            "several",
            "few",
            "many",
            "most",
            "roughly",
            "around",
            "approximately",
            "nearly",
            "almost",
        ],
    ),
    (
        "obligation",
        &["must", "shall", "required", "need", "needs", "mandatory"],
    ),
    (
        "hedge",
        &[
            "may",
            "might",
            "maybe",
            "perhaps",
            "possibly",
            "probably",
            "likely",
            "could",
            "seems",
            "apparently",
            "presumably",
            "guess",
            "i_think",
        ],
    ),
    ("future", &["will", "gonna"]),
    ("condition", &["if", "when", "provided", "otherwise"]),
];

/// Longest rewrite, as a multiple of the original word count (plus slack),
/// before it counts as invented content; and the shortest, as a fraction.
const MAX_GROWTH: f64 = 1.6;
const MIN_KEEP: f64 = 0.45;
/// Shortest rewrite when every sentence of the original left something in it.
const MIN_TERSE: f64 = 0.3;

/// Whether `text` can be checked as English: plain ASCII letters and, past a few
/// words, a normal share of English function words.
pub fn is_english(text: &str) -> bool {
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphabetic() && c != '\'')
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    let ascii = text
        .chars()
        .filter(|c| c.is_alphabetic())
        .all(|c| c.is_ascii());
    let function = words
        .iter()
        .filter(|w| FUNCTION_WORDS.contains(&w.as_str()))
        .count();
    // Short, telegraphic strings have few function words; accept them.
    ascii && words.len() >= 2 && (words.len() < 8 || function * 10 >= words.len())
}

/// Rewords phrases that hold a duty or negation word but state neither:
/// "no need to", "no experience is required", "required less setup",
/// "everything she needs", "not particularly".
fn without_false_duties(lower: &str) -> String {
    static NO_NEED: Lazy<Regex> = Lazy::new(|| Regex::new(r"\b(no|not) needs?\b").unwrap());
    static NONE_REQUIRED: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"\b(no (?:\w+ ){1,3}(?:is|are) )required\b").unwrap());
    static TOOK: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"\brequired ((?:significantly |much |far |a lot )?(?:less|fewer|more))\b")
            .unwrap()
    });
    static WANTED: Lazy<Regex> = Lazy::new(|| {
        Regex::new(
            r"\b((?:everything|anything|what|whatever|(?:any|all|the) \w+) (?:i|you|we|they|he|she)) needs?\b( to\b)?",
        )
        .unwrap()
    });
    static MILD: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"\bnot (particularly|especially)\b").unwrap());
    // "Those in need" and a "best-before date" state no duty and no limit.
    static NOUN: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"\b(?:(in|of) need|best[- ]before)\b").unwrap());
    let s = NO_NEED.replace_all(lower, "$1 call");
    let s = NOUN.replace_all(&s, "$1 noun");
    let s = NONE_REQUIRED.replace_all(&s, "${1}asked");
    let s = TOOK.replace_all(&s, "took $1");
    let s = WANTED.replace_all(&s, |c: &regex::Captures| match c.get(2) {
        Some(_) => c[0].to_string(),
        None => format!("{} want", &c[1]),
    });
    MILD.replace_all(&s, "hardly $1").into_owned()
}

/// "Past 8pm" as "after 8pm"; "half past 8" and "ten past 8" tell the time.
fn past_a_time(words: &[String], k: usize) -> bool {
    let clock = |w: &String| {
        w.starts_with(|c: char| c.is_ascii_digit())
            || matches!(
                w.as_str(),
                "the" | "half" | "quarter" | "five" | "ten" | "twenty" | "minutes"
            )
    };
    words.get(k + 1).is_some_and(|w| {
        w.starts_with(|c: char| c.is_ascii_digit()) || w == "noon" || w == "midnight"
    }) && !k
        .checked_sub(1)
        .and_then(|p| words.get(p))
        .is_some_and(clock)
}

/// Lowercase word tokens with contractions expanded (`don't` -> `do not`,
/// `I'll` -> `i will`) and the `i think` hedge as one token.
fn tokens(text: &str) -> Vec<String> {
    let mut s = text.to_lowercase().replace('’', "'");
    for (from, to) in [
        ("can't", "can not"),
        ("cannot", "can not"),
        ("won't", "will not"),
        ("n't", " not"),
        ("'ll", " will"),
        ("'d", " would"),
        ("'ve", " have"),
        ("'re", " are"),
        ("'m", " am"),
        // Two negatives that credit someone; nothing is denied.
        ("not have been possible without", "have been possible with"),
        ("not be possible without", "be possible with"),
    ] {
        s = s.replace(from, to);
    }
    let s = without_false_duties(&s);
    let words: Vec<String> = s
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(String::from)
        .collect();
    let mut out = Vec::with_capacity(words.len());
    for (k, w) in words.iter().enumerate() {
        if w == "till" && k > 0 && !matches!(words[k - 1].as_str(), "the" | "a" | "our" | "each") {
            out.push("until".to_string());
        } else if w == "past" && past_a_time(&words, k) {
            out.push("after".to_string());
        } else if w == "gotta"
            || (w == "to" && k > 0 && matches!(words[k - 1].as_str(), "have" | "has" | "got"))
        {
            // "You have to sign" is as firm as "you need to sign".
            out.push("must".to_string());
        } else if w == "think" && k > 0 && words[k - 1] == "i" {
            out.push("i_think".to_string());
        } else if w == "needs"
            && k > 0
            && matches!(
                words[k - 1].as_str(),
                "their" | "your" | "our" | "its" | "his" | "her" | "my" | "the"
            )
        {
            // "understand their needs" is a noun, not a duty.
            out.push("needs_noun".to_string());
        } else if matches!(w.as_str(), "need" | "needs")
            && words.get(k + 1).is_some_and(|n| {
                matches!(
                    n.as_str(),
                    "help" | "support" | "assistance" | "anything" | "more"
                )
            })
        {
            // "if you need help" offers, it does not oblige.
            out.push("need_help".to_string());
        } else {
            out.push(w.clone());
        }
    }
    out
}

/// "Within these boxes" names a place; "within the next 3 days" sets a limit.
fn inside_a_thing(after: &[String]) -> bool {
    const POINTERS: &[&str] = &[
        "the", "this", "that", "these", "those", "our", "your", "their", "its", "my",
    ];
    const BOUNDS: &[&str] = &[
        "day", "hour", "week", "month", "minute", "year", "budget", "limit", "range", "scope",
        "deadline", "window", "time",
    ];
    after
        .first()
        .is_some_and(|w| POINTERS.contains(&w.as_str()))
        && !after.iter().take(4).any(|w| {
            w.starts_with(|c: char| c.is_ascii_digit())
                || BOUNDS.contains(&w.strip_suffix('s').unwrap_or(w))
        })
}

/// "Any repair work required" names the work; "a form is required" and
/// "booking required" set a duty.
fn describes_a_noun(before: &[String]) -> bool {
    let near = &before[before.len().saturating_sub(4)..];
    let Some(at) = near
        .iter()
        .rposition(|w| matches!(w.as_str(), "any" | "the" | "all" | "whatever"))
    else {
        return false;
    };
    let noun = &near[at + 1..];
    !noun.is_empty()
        && !noun.iter().any(|w| {
            matches!(
                w.as_str(),
                "is" | "are" | "was" | "were" | "be" | "been" | "being" | "not" | "and" | "who"
            )
        })
}

fn group_counts(text: &str) -> BTreeMap<&'static str, usize> {
    let mut counts = BTreeMap::new();
    let all = tokens(text);
    for (i, t) in all.iter().enumerate() {
        if (t == "within" && inside_a_thing(&all[i + 1..]))
            || (t == "required" && describes_a_noun(&all[..i]))
        {
            continue;
        }
        for (name, words) in GROUPS {
            if words.contains(&t.as_str()) {
                *counts.entry(*name).or_insert(0) += 1;
            }
        }
    }
    counts
}

/// First-person promises: "we will X", "we are going to X", "we promise",
/// "guaranteed". "We promise we will X" counts twice, being stronger than either.
fn firm_commitments(text: &str) -> usize {
    let t = tokens(text);
    let own = |w: &String| matches!(w.as_str(), "i" | "we");
    t.windows(2)
        .filter(|w| own(&w[0]) && w[1] == "will")
        .count()
        + t.windows(4)
            .filter(|w| own(&w[0]) && w[2] == "going" && w[3] == "to")
            .count()
        + t.iter()
            .filter(|w| {
                matches!(
                    w.as_str(),
                    "promise" | "promises" | "guarantee" | "guarantees" | "guaranteed"
                )
            })
            .count()
}

/// Statements of intent: a standard aimed at, with no result promised.
fn intentions(text: &str) -> usize {
    tokens(text).iter().filter(|w| *w == "committed").count()
}

/// Logic-word disagreements between `original` and `text`, English only.
pub fn logic_issues(original: &str, text: &str) -> Vec<String> {
    if !is_english(original) || !is_english(text) {
        return Vec::new();
    }
    let (a, b) = (group_counts(original), group_counts(text));
    let mut out = Vec::new();
    for (name, _) in GROUPS {
        let (x, y) = (
            a.get(name).copied().unwrap_or(0),
            b.get(name).copied().unwrap_or(0),
        );
        if x != y {
            out.push(format!("{name}: {x} in the original, {y} in the rewrite"));
        }
    }
    let (firm, aims) = (firm_commitments(original), intentions(original));
    let (mut firm_now, aims_now) = (firm_commitments(text), intentions(text));
    // "Not something we would use" may become "we won't use it".
    let said = tokens(original);
    if ["not", "would"].iter().all(|w| said.iter().any(|t| t == w)) {
        firm_now -= tokens(text)
            .windows(3)
            .filter(|w| matches!(w[0].as_str(), "i" | "we") && w[1] == "will" && w[2] == "not")
            .count();
    }
    // "It will be discussed on Monday" may become "we'll talk on Monday".
    let nobody = said
        .windows(3)
        .filter(|w| w[1] == "will" && w[2] == "be" && !matches!(w[0].as_str(), "i" | "we"))
        .count();
    let now_nobody = tokens(text)
        .windows(3)
        .filter(|w| w[1] == "will" && w[2] == "be" && !matches!(w[0].as_str(), "i" | "we"))
        .count();
    firm_now = firm_now.saturating_sub(nobody.saturating_sub(now_nobody));
    if firm_now > firm && aims > aims_now {
        out.push("an intention of the original became a promise".into());
    } else if firm_now + aims_now > firm + aims {
        out.push("a first-person commitment the original does not make".into());
    }
    out
}

fn word_count(text: &str) -> usize {
    text.split_whitespace().count()
}

/// Everything that differs in meaning-carrying surface between the two texts:
/// token facts, logic words, question marks and length.
pub fn issues(original: &str, text: &str) -> Vec<String> {
    let mut out: Vec<String> = missing_facts(original, text)
        .into_iter()
        .map(|f| format!("fact {f} is missing"))
        .collect();
    out.extend(logic_issues(original, text));
    let (x, y) = (original.matches('?').count(), text.matches('?').count());
    if x != y {
        out.push(format!(
            "question marks: {x} in the original, {y} in the rewrite"
        ));
    }
    let (n, m) = (word_count(original) as f64, word_count(text) as f64);
    if m > n * MAX_GROWTH + 3.0 {
        out.push("much longer than the original (invented content)".into());
    } else if n >= 6.0 && m < n * MIN_KEEP {
        out.push("much shorter than the original (dropped content)".into());
    }
    out
}

/// Facts of `original` that `text` lacks, less the words that only open a
/// sentence there ("Alternative parking ..."): those are not names.
pub fn lost_facts(original: &str, text: &str) -> Vec<String> {
    missing_facts(&content(original), text)
        .into_iter()
        .filter(|f| {
            // "Backups are taken" as "we'll do a backup".
            let one = |w: &str| w.to_lowercase().trim_end_matches('s').to_string();
            let said = || {
                text.split(|c: char| !c.is_alphanumeric())
                    .any(|w| one(w) == one(f))
            };
            !(only_at_starts(f, original)
                && (common_ending(f)
                    || said()
                    || plural_noun(f, original)
                    || PEOPLE.contains(&f.to_lowercase().as_str())))
        })
        .collect()
}

/// Plain nouns for people. "Kids under 12" for "Children under 12" loses no name.
const PEOPLE: &[&str] = &[
    "adults",
    "attendees",
    "children",
    "customers",
    "employees",
    "everyone",
    "guests",
    "members",
    "parents",
    "participants",
    "passengers",
    "people",
    "residents",
    "staff",
    "students",
    "tenants",
    "users",
    "visitors",
    "volunteers",
    "workers",
];

/// "Meals above the limit are ...": a plural with a preposition or a plural verb
/// after it is a thing, no name.
fn plural_noun(word: &str, original: &str) -> bool {
    const AFTER: &[&str] = &[
        "above", "after", "are", "before", "below", "between", "for", "from", "have", "in", "of",
        "over", "that", "under", "were", "which", "who", "with", "without",
    ];
    word.ends_with('s')
        && original.match_indices(word).any(|(at, w)| {
            let next: String = original[at + w.len()..]
                .trim_start()
                .chars()
                .take_while(|c| c.is_alphabetic())
                .collect();
            AFTER.contains(&next.as_str())
        })
}

/// "Alternative", "Renewal", "Residents": endings of everyday words.
fn common_ending(word: &str) -> bool {
    word.len() >= 7
        && [
            "tion", "ment", "ments", "ness", "ive", "al", "ing", "ed", "ly", "ents", "ers", "ance",
            "ence", "ity", "able", "ous", "ary", "ful", "ure",
        ]
        .iter()
        .any(|e| word.ends_with(e))
}

/// Number of logic and fact disagreements, used by the repair to decide
/// whether an edit moves the text back toward the original's meaning.
pub fn drift_count(original: &str, text: &str) -> usize {
    let original = content(original);
    let tc = strip_filler(text);
    let tc = if tc.trim().is_empty() {
        text.to_string()
    } else {
        tc
    };
    lost_facts(&original, text).len() + logic_issues(&original, &tc).len()
}

/// Most terms listed for the repair hop.
const MAX_LOST_TERMS: usize = 10;

fn stems(text: &str) -> std::collections::HashSet<String> {
    text.split(|c: char| !c.is_alphabetic() && c != '\'' && c != '-')
        .filter(|w| !w.is_empty())
        .map(|w| stem(&w.to_lowercase()))
        .collect()
}

pub(crate) fn stem(word: &str) -> String {
    for suffix in ["ing", "ed", "es", "s", "ly"] {
        if let Some(s) = word.strip_suffix(suffix) {
            if s.chars().count() >= 4 {
                return s.to_string();
            }
        }
    }
    word.to_string()
}

/// Words of `original` (six letters or more, not function words) that `text`
/// no longer has in any inflection: candidates for a swapped domain term.
/// The repair hop decides which are real swaps.
pub fn lost_terms(original: &str, text: &str) -> Vec<String> {
    let kept = stems(text);
    let mut out: Vec<String> = Vec::new();
    for w in original.split(|c: char| !c.is_alphabetic() && c != '\'' && c != '-') {
        let lower = w.to_lowercase();
        if lower.chars().count() < 6
            || FUNCTION_WORDS.contains(&lower.as_str())
            || is_ai_word(&lower)
            || kept.contains(&stem(&lower))
            || out.contains(&lower)
        {
            continue;
        }
        out.push(lower);
        if out.len() == MAX_LOST_TERMS {
            break;
        }
    }
    out
}

/// First word of `original` when `text` neither starts with it nor has it in
/// its first three words: the opening verb or form may have changed.
pub fn lost_opening(original: &str, text: &str) -> Option<String> {
    let first = |t: &str| -> Vec<String> {
        t.split(|c: char| !c.is_alphabetic() && c != '\'')
            .filter(|w| !w.is_empty())
            .take(3)
            .map(|w| stem(&w.to_lowercase()))
            .collect()
    };
    let word = original
        .split(|c: char| !c.is_alphabetic() && c != '\'')
        .find(|w| !w.is_empty())?;
    (word.chars().count() >= 3 && !first(text).contains(&stem(&word.to_lowercase())))
        .then(|| word.to_string())
}

/// Spans of `text` split after `.`, `!`, `?` or a newline, trailing
/// whitespace kept, so the spans concatenate back to `text`.
/// Courtesy and filler markers. A sentence of the original with one of these
/// and no number, code, link or handle is one the rewrite may cut, names in it
/// included, so fact checks ignore it.
const FILLER_MARKERS: &[&str] = &[
    "hesitate",
    "reach out",
    "reaching out",
    "happy to help",
    "glad to help",
    "appreciate",
    "patience",
    "thank you",
    "thanks",
    "hope this",
    "hope you",
    "look forward",
    "looking forward",
    "feel free",
    "excited",
    "thrilled",
    "proud",
    "committed",
    "valued",
    "inconvenience",
    "any questions",
    "any further questions",
    "let me know",
    "warm regards",
    "best regards",
    "delighted",
    "pleased to",
    "we value",
    "trusted partner",
    "partnership",
    "welcoming you",
    "completely understand",
    "understand how",
    "we understand",
    "a meaningful difference",
    "a real difference",
    "smooth and productive",
    "support is essential",
    "together, we can",
    "welcome aboard",
];

/// Logic groups whose count change triggers a fallback. Quantifier and hedge
/// counts ("any questions", "may have caused") ride on cut filler too often.
const GUARD_GROUPS: &[&str] = &["negation", "limit", "obligation"];

/// Ways to say "no longer there" without a negation word.
const GONE: &[&str] = &[
    "gone",
    "out",
    "off",
    "unavailable",
    "stopped",
    "dropped",
    "ended",
    "closed",
    "cancelled",
    "canceled",
    "taken",
    "fell through",
];

/// Orders to throw a thing away.
const TOSS: &[&str] = &[
    "discard", "dispose", "toss", "throw", "bin", "pitch", "chuck", "ditch", "dump",
];

/// "move" and "moved", "empty" and "emptied", "submit" and "submitted".
fn same_verb(a: &str, b: &str) -> bool {
    let root = |w: &str| {
        let w = w.strip_suffix("ed").or(w.strip_suffix("ing")).unwrap_or(w);
        w.trim_end_matches(['e', 'y', 'i']).to_string()
    };
    let (a, b) = (root(a), root(b));
    a == b || (a.len().min(b.len()) >= 4 && (a.starts_with(&b) || b.starts_with(&a)))
}

/// Losses that tighter wording explains: "no longer available" as "gone",
/// "you need to sign" as "Sign ...", "Could you please confirm?" as "Please
/// confirm." Returns how many of the original's (negations, obligations,
/// limits, questions) are kept that way.
fn kept_tighter(original: &str, text: &str) -> [usize; 4] {
    static WITHIN: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?i)\bwithin (?:the next )?([\d-]+)").unwrap());
    static IN: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\b(?:in|under|inside|up to) (?:the next )?([\d-]+)").unwrap()
    });
    // "After a thorough investigation, I found" puts no limit on anything.
    static STUDY: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)(?:^|[.!?:]\s+)after (?:(?:a|an|some|much|further|careful) )?(?:[a-z]+ )?(?:investigation|investigating|analysis|consideration|review|reviewing|research|digging|discussion|(?:testing|trying|comparing) [^.!?,]+), (?:i|we)\b")
            .unwrap()
    });
    static NO_LONGER: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\bno longer\b").unwrap());
    // "must" is stronger than an instruction, so it stays.
    static DUTY: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?i)\b(?:needs?|required) to ([a-z]{3,})").unwrap());
    static ASK: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\b(?:(?:could|can|would|will) you (?:please|kindly)|would you (?:be able to|mind)|would it be possible to) ([a-z]{3,})[^.!?]*\?")
            .unwrap()
    });
    static ORDER: Lazy<Regex> = Lazy::new(|| {
        Regex::new(
            r"(?:^|[.!?:;,(\n\u{2013}\u{2014}]\s*|\b(?:and|but|so|then) )(?:please |just )?([a-z]{3,})",
        )
        .unwrap()
    });
    static MUST: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?i)\bmust (?:all )?(?:be )?([a-z]{3,})").unwrap());
    static MUST_WITH: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\bmust\b[^.!?;]*?\b(?:with|by) an? (adult|parent|guardian)\b").unwrap()
    });
    static WITH: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?i)\b(?:with|by) an? (adult|parent|guardian)\b").unwrap());
    static DEADLINE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\b(?:by|before|until) ").unwrap());
    static REPAIR: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\bneeds? to be (?:reconciled|fixed|corrected|resolved)\b").unwrap()
    });
    static BLOCKED: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?i)\bblock(?:ing|er)\b[^.!?]*\bmust\b").unwrap());
    static OVER: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\b(?:not|never|n['\u{2019}]t)\b[^.!?]*\b(?:more than|over) (\d+)").unwrap()
    });
    static NOT_DO: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?i)\b(?:do not|don['\u{2019}]t) ([a-z]{3,})").unwrap());
    static AT_LEAST: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?i)\bat least (\d[\d,.]*\d|\d)").unwrap());
    static OR_MORE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(
            r"(?i)(\d[\d,.]*\d|\d)(?:\+| or more\b| minimum\b)|\bminimum (?:of )?(\d[\d,.]*\d|\d)",
        )
        .unwrap()
    });
    // "24 hours' notice" asks for at least that much.
    static NOTICE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\b(\d+) ?(?:hours?|hrs?|days?|weeks?|months?)['\u{2019}]?s? (?:notice|heads[- ]up|ahead|in advance|beforehand)\b")
            .unwrap()
    });
    static MUST_BE: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?i)\bmust (?:all )?be ([a-z]{3,}ed)\b").unwrap());
    static UP_TO: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\bup to (\d+)").unwrap());
    static PAY: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\b(?:must|required to|needs? to) pay\b[^.!?]*?([$€£]\d[\d,.]*\d|[$€£]\d)")
            .unwrap()
    });
    static DUE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\b(deposit|fee|payment|charge)\b[^.!?]*\b(?:is|are) required\b").unwrap()
    });
    static AMOUNT: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"[$€£]\d[\d,.]*\d|[$€£]\d|\b\d[\d,.]*%").unwrap());
    static BLOCKED_UNTIL: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?i)\bblock(?:ing|er)\b[^.!?]*\bbefore\b").unwrap());
    static HOLDS_UP: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\b(?:blocker|dealbreaker|(?:stop|block|hold|delay)(?:s|ing)?(?: up)? (?:the|this|a|your|our) [a-z]+)\b")
            .unwrap()
    });
    static IF_NOT: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?i)\bif\b[^.!?]*(?:\bnot\b|n['\u{2019}]t\b)[^.!?;,]*").unwrap());
    static I_NEED: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)(?:^\s*|\b(?:i|we|still|just|also) )need (?:a|an|the|your|both|all|those|that|these|this|one|two)\b").unwrap()
    });
    static NOT_GIVEN: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)(?:\bnot|n['\u{2019}]t) (?:be )?(?:provided?|included?|supplied|supply|available)\b")
            .unwrap()
    });
    static NO_ACTION: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\bso no (?:(?:further|additional|extra|other|more) )?(?:action|steps?) (?:is|are) (?:needed|required|necessary)\b")
            .unwrap()
    });
    static NOT_UNLESS: Lazy<Regex> = Lazy::new(|| {
        Regex::new(
            r"(?i)[^.!?;]*(?:\b(?:not|cannot|never)\b|n['\u{2019}]t\b)[^.!?;]*\bunless\b[^.!?;]*",
        )
        .unwrap()
    });
    static NEEDS_FIRST: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\b(?:needs?|requires?|must|has to|have to)\b[^.!?;]*\b(?:first|beforehand|up front|upfront|in advance|ahead of time|before)\b")
            .unwrap()
    });
    static OR_ELSE: Lazy<Regex> = Lazy::new(|| {
        // "Move it by 9; anything left there may be towed" names the outcome too.
        Regex::new(r"(?i)\bor (?:else|i|you|your|we|they|it|the|any)\b|\botherwise\b|\b(?:anything|whatever|any [a-z]+|those) (?:that's |that is |you )?(?:still|left|leave)\b")
            .unwrap()
    });
    static OFFLINE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\bwithout (?:an? |any )?(?:internet|network|web|wi-?fi)\b").unwrap()
    });
    static UNDECIDED: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)(?:\bnot|n['\u{2019}]t)(?: yet)? (?:reach(?:ed)? an? (?:decision|agreement)|decided?|agreed?|settled?|finali[sz]ed?)\b")
            .unwrap()
    });
    static LATER: Lazy<Regex> = Lazy::new(|| {
        Regex::new(
            r"(?i)\b(?:talk|discuss|decide|revisit|settle|pick|sort|undecided|open|pending|tbd)\b",
        )
        .unwrap()
    });
    const WHEN: &str = r"(\d{1,2}(?::\d\d)?(?: ?[ap]m)?\b|noon|midnight|(?:mon|tues|wednes|thurs|fri|satur|sun)day)";
    static MUST_BY: Lazy<Regex> =
        Lazy::new(|| Regex::new(&format!(r"(?i)\bmust\b[^.!?;]*?\b(?:by|before) {WHEN}")).unwrap());
    static BY: Lazy<Regex> =
        Lazy::new(|| Regex::new(&format!(r"(?i)\b(?:by|before) {WHEN}")).unwrap());
    static CHOICE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\b(?:may|might|can|could|should|optional|try|hope|ideally|not|if you)\b|n['\u{2019}]t\b")
            .unwrap()
    });
    static NOT_BEFORE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(&format!(
            r"(?i)(?:\b(?:not|cannot|never)\b|n['\u{{2019}}]t\b)[^.!?;]*?\b(?:before|until) {WHEN}"
        ))
        .unwrap()
    });
    static STAYS: Lazy<Regex> = Lazy::new(|| {
        Regex::new(&format!(
            r"(?i)\b(?:stays?|keep|leave|remains?|wait)\b[^.!?;]*?\b(?:till|until) {WHEN}"
        ))
        .unwrap()
    });
    let lower = text.to_lowercase();
    // "Stands must be set up by 9:30" as "stands up by 9:30": a flat deadline.
    let flat: Vec<String> = sentences(&lower)
        .iter()
        .flat_map(|s| s.split(['\u{2014}', ';']))
        .filter(|s| !CHOICE.is_match(s))
        .flat_map(|s| BY.captures_iter(s).map(|c| c[1].to_string()))
        .collect();
    let deadlines = MUST_BY
        .captures_iter(original)
        .filter(|c| flat.contains(&c[1].to_lowercase()))
        .count();
    // "Children must share a kayak with an adult" as "kids paddle with an adult".
    let company: Vec<String> = sentences(&lower)
        .iter()
        .flat_map(|s| s.split(['\u{2014}', ';', ',']))
        .filter(|s| !CHOICE.is_match(s) && !s.contains("must"))
        .flat_map(|s| WITH.captures_iter(s).map(|c| c[1].to_string()))
        .collect();
    let escorted = MUST_WITH
        .captures_iter(original)
        .filter(|c| company.contains(&c[1].to_lowercase()))
        .count();
    // "Not to be taken down before 16:00" as "stay up till 16:00".
    let stays: Vec<String> = STAYS
        .captures_iter(&lower)
        .map(|c| c[1].to_string())
        .collect();
    let held = NOT_BEFORE
        .captures_iter(original)
        .filter(|c| stays.contains(&c[1].to_lowercase()))
        .count();
    // "If it is not renewed, X" as "Renew it or X".
    let or_else = IF_NOT
        .find_iter(original)
        .filter(|m| {
            let own = content_stems(m.as_str());
            sentences(text).iter().any(|s| {
                OR_ELSE.is_match(s) && content_stems(s).intersection(&own).next().is_some()
            })
        })
        .count();
    // "Cannot be sent unless Ana approves" as "needs Ana's okay first".
    let first = NOT_UNLESS
        .find_iter(original)
        .filter(|m| {
            let own = content_stems(m.as_str());
            sentences(text).iter().any(|s| {
                NEEDS_FIRST.is_match(s) && content_stems(s).intersection(&own).count() >= 2
            })
        })
        .count();
    let offline = if lower.contains("offline") {
        OFFLINE.find_iter(original).count()
    } else {
        0
    };
    let undecided = if LATER.is_match(text) {
        UNDECIDED.find_iter(original).count()
    } else {
        0
    };
    // "Required to pay a fee of $35" as "pay $35".
    let paid = PAY
        .captures_iter(original)
        .filter(|c| text.contains(&c[1]))
        .count()
        // "A deposit of 30% is required" as "pay a 30% deposit".
        + if ["pay", "put down", "drop", "send", "leave"]
            .iter()
            .any(|w| contains_word(&lower, w))
        {
            sentences(original)
                .iter()
                .filter(|s| {
                    DUE.captures(s).is_some_and(|c| {
                        lower.contains(&c[1].to_lowercase())
                            && AMOUNT.find(s).is_some_and(|a| text.contains(a.as_str()))
                    })
                })
                .count()
        } else {
            0
        };
    let has = |t: &str, w: &str| tokens(t).iter().filter(|x| *x == w).count();
    let extra = |w: &str| has(text, w).saturating_sub(has(original, w));
    // "Not covered anywhere else" as "out of nowhere".
    let nowhere = extra("nowhere").min(original.to_lowercase().matches("anywhere").count());
    // "Do not use it" as "stop using it".
    let stopped = NOT_DO
        .captures_iter(original)
        .filter(|c| {
            let verb = c[1].to_lowercase();
            lower.contains(&format!("stop {}ing", verb.trim_end_matches('e')))
        })
        .count();
    let most: Vec<String> = UP_TO
        .captures_iter(text)
        .map(|c| c[1].to_string())
        .collect();
    let capped = OVER
        .captures_iter(original)
        .filter(|c| most.contains(&c[1].to_string()))
        .count();
    let orders: Vec<&str> = ORDER
        .captures_iter(&lower)
        .map(|c| c.get(1).unwrap().as_str())
        .collect();
    let ordered = |c: &regex::Captures| orders.contains(&c[1].to_lowercase().as_str());
    // "Bikes must be moved by 9" as "Move your bikes by 9, or we remove them".
    let enforced = MUST
        .captures_iter(original)
        .filter(|c| {
            let verb = c[1].to_lowercase();
            sentences(&lower).iter().any(|s| {
                DEADLINE.is_match(s)
                    && OR_ELSE.is_match(s)
                    && ORDER.captures_iter(s).any(|o| same_verb(&o[1], &verb))
            })
        })
        .count();
    // "Old food must be discarded" as "Toss old food".
    let tossed = if orders.iter().any(|o| TOSS.contains(o)) {
        MUST_BE
            .captures_iter(original)
            .filter(|c| TOSS.iter().any(|t| same_verb(&c[1].to_lowercase(), t)))
            .count()
    } else {
        0
    };
    let gone = GONE.iter().any(|w| contains_word(&lower, w));
    let absent = if gone && !NO_LONGER.is_match(text) {
        NO_LONGER.find_iter(original).count()
    } else {
        0
    };
    // "Let me know if you have questions" answers no ask.
    let told = sentences(&lower).iter().any(|s| {
        (contains_word(s, "let me know") || contains_word(s, "tell me")) && !s.contains("question")
    });
    // "Towels are not provided" as "bring towels".
    let own_gear = if extra("bring") > 0 {
        NOT_GIVEN.find_iter(original).count()
    } else {
        0
    };
    // "..., so no further action is needed" follows from what came before it.
    let no_action = NO_ACTION
        .find_iter(original)
        .count()
        .saturating_sub(NO_ACTION.find_iter(text).count());
    // "Could you send both files by May?" as "I need both files by May".
    let needed = |ask: &str| {
        let own = content_stems(ask);
        sentences(text)
            .iter()
            .any(|s| I_NEED.is_match(s) && content_stems(s).intersection(&own).next().is_some())
    };
    // "At least 8 people" as "8+ people".
    let floors: Vec<String> = OR_MORE
        .captures_iter(text)
        .filter_map(|c| c.get(1).or(c.get(2)))
        .chain(NOTICE.captures_iter(text).filter_map(|c| c.get(1)))
        .map(|m| m.as_str().to_string())
        .collect();
    let floor = AT_LEAST
        .captures_iter(original)
        .filter(|c| floors.contains(&c[1].to_string()))
        .count()
        .min(has(original, "least").saturating_sub(has(text, "least")));
    let soon: Vec<String> = IN.captures_iter(text).map(|c| c[1].to_string()).collect();
    [
        absent
            + nowhere
            + capped
            + stopped
            + or_else
            + offline
            + undecided
            + first
            + own_gear
            + held
            + no_action,
        paid + enforced.max(tossed).max(deadlines).max(escorted)
            + DUTY.captures_iter(original).filter(|c| ordered(c)).count()
            + if ["fix", "make", "correct", "resolve"]
                .iter()
                .any(|w| orders.contains(w))
            {
                REPAIR.find_iter(original).count()
            } else {
                0
            }
            + if HOLDS_UP.is_match(text) {
                BLOCKED.find_iter(original).count()
            } else {
                0
            },
        WITHIN
            .captures_iter(original)
            .filter(|c| soon.contains(&c[1].to_string()))
            .count()
            + STUDY
                .find_iter(original)
                .count()
                .saturating_sub(STUDY.find_iter(text).count())
            + if HOLDS_UP.is_match(text) {
                BLOCKED_UNTIL.find_iter(original).count()
            } else {
                0
            }
            // "Unless you sign" as "if you don't sign".
            + extra("if")
                .min(extra("not"))
                .min(has(original, "unless").saturating_sub(has(text, "unless")))
            // "Only used by half the team" as "barely used by half the team".
            + (extra("just") + extra("barely") + extra("solely"))
                .min(has(original, "only").saturating_sub(has(text, "only")))
            // "Before the window opens" as "first".
            + (extra("first") + extra("beforehand"))
                .min(has(original, "before").saturating_sub(has(text, "before")))
            + first
            + floor,
        ASK.captures_iter(original)
            .filter(|c| told || ordered(c) || needed(&c[0]))
            .count(),
    ]
}

/// The loss in "negation: 2 in the original, 1 in the rewrite", 0 for any
/// other issue.
fn lost_count(issue: &str) -> usize {
    let mut n = issue
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|d| d.parse::<usize>().ok());
    match (n.next(), n.next()) {
        (Some(x), Some(y)) => x.saturating_sub(y),
        _ => 0,
    }
}

pub(crate) fn is_filler(sentence: &str) -> bool {
    // "I would like to summarise the key decisions" before the decisions.
    static RUN_UP: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\b(?:i|we)(?: would|['\u{2019}]d)? (?:like|want|wanted) to (?:quickly |briefly )?(?:summari[sz]e|recap|outline|go over|set out) (?:the |our |some )?(?:key |main |most important )?(?:decisions|points|takeaways|outcomes|next steps|changes|updates|findings)[.:]?\s*$")
            .unwrap()
    });
    // "This ensures a safe space for all": the point of a rule, not a rule.
    static PURPOSE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)^\s*(?:this|that|it) (?:also )?(?:ensures|helps|allows us)\b").unwrap()
    });
    // "It has not committed to a date" says something; "we are committed to" does not.
    static NOT_COMMITTED: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)(?:\b(?:not|never|nobody|no one|without)|n['\u{2019}]t)(?: yet)? (?:been )?committed\b").unwrap()
    });
    // "Please keep in mind a few policy details" before the details.
    static LEAD_IN: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)^\s*(?:please )?(?:also )?(?:keep in mind|bear in mind|note) (?:a few|some) (?:[a-z]+ ){0,2}(?:details|points|things|reminders|guidelines|rules)\b[^.!?]*[.:]?\s*$")
            .unwrap()
    });
    // "It gives you something to look forward to" is a point, not a pleasantry.
    static TREAT: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\b(?:(?:some|any|no)thing|things?|more|lots?|plenty) to look forward to\b")
            .unwrap()
    });
    let l = NOT_COMMITTED.replace_all(sentence, "").to_lowercase();
    let l = TREAT.replace_all(&l, "");
    let purpose = PURPOSE.is_match(sentence) && {
        let c = group_counts(sentence);
        GUARD_GROUPS
            .iter()
            .all(|g| c.get(g).copied().unwrap_or(0) == 0)
    };
    (purpose
        || FILLER_MARKERS.iter().any(|m| l.contains(m))
        || RUN_UP.is_match(sentence)
        || LEAD_IN.is_match(sentence))
        && !sentence.chars().any(|c| matches!(c, '`' | '@' | '/' | '#'))
        && (!sentence.contains(|c: char| c.is_ascii_digit())
            || farewell_with_known_numbers(sentence))
        && !carries_content(sentence)
}

/// "Thank you, and see you at Gate 4" when another sentence of the document
/// already gives Gate 4.
fn farewell_with_known_numbers(sentence: &str) -> bool {
    let l = sentence.trim_start().to_lowercase();
    let numbers = |t: &str| -> std::collections::HashSet<String> {
        t.split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.contains(|c: char| c.is_ascii_digit()))
            .map(str::to_lowercase)
            .collect()
    };
    ["thank you", "thanks", "we look forward", "looking forward"]
        .iter()
        .any(|m| l.starts_with(m))
        && GUARD_DOC.with(|d| {
            let doc = d.borrow();
            let rest: String = sentences(&doc)
                .into_iter()
                .filter(|s| s.trim() != sentence.trim())
                .collect();
            numbers(sentence).is_subset(&numbers(&rest))
        })
}

/// A courtesy-shaped sentence that routes the reader to a named contact
/// ("reach out to Priya") or asks a real question ("let me know how ...")
/// carries content the rewrite must keep, and so does a credit
/// ([`credits_someone`]). Other names in thanks or cheer do not.
fn carries_content(sentence: &str) -> bool {
    let named = sentence
        .split_whitespace()
        .skip(1)
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
        .any(|w| w.len() > 1 && w.chars().next().is_some_and(char::is_uppercase));
    let l = sentence.to_lowercase();
    let routes = [
        "reach out to",
        "contact ",
        "talk to",
        "speak to",
        "speak with",
        "get in touch",
        "be reached",
        "ask ",
        "email ",
        "call ",
        "ping ",
    ]
    .iter()
    .any(|m| l.contains(m));
    let ask = ["let me know", "let us know", "tell me", "tell us"]
        .iter()
        .any(|m| {
            l.find(m).is_some_and(|i| {
                let rest = &l[i + m.len()..];
                [
                    " how ",
                    " what ",
                    " whether ",
                    " when ",
                    " which ",
                    " who ",
                    " where ",
                ]
                .iter()
                .any(|q| rest.starts_with(q) || rest.starts_with(&q[..q.len() - 1]))
            })
        });
    // "excited to share that X" wraps a real claim in cheer.
    let announces = [
        "to share",
        "to announce",
        "to report",
        "to confirm",
        "to let you know",
        "to inform",
    ]
    .iter()
    .any(|m| l.contains(m));
    (named && routes) || ask || announces || credits_someone(sentence)
}

/// A thank-you that says who did something: thanks addressed "to <Name>"
/// or a named person's contribution ("Aroha Ngata, whose planning kept every
/// stage on track", "Sam's testing"). Who did what is a claim, whatever the
/// feeling around it.
fn credits_someone(sentence: &str) -> bool {
    static CREDIT: Lazy<Regex> = Lazy::new(|| {
        let name = r"\p{Lu}\p{Ll}+(?:[ -]\p{Lu}\p{Ll}+)*";
        Regex::new(&format!(
            r"(?:(?i:thanks|thank you|thank-you|shout-?out|kudos|credit|grateful|props)\b[^.!?]{{0,40}}?\bto (?:our \w+,? |my \w+,? )?{name}|{name},? (?:whose|who)\b|(?:(?i:thanks|thank you|proud|appreciate)\b[^.!?]*?) {name}['\u{{2019}}]s? \p{{Ll}}+)"
        ))
        .expect("credit pattern")
    });
    CREDIT.is_match(sentence)
}

/// The original without its courtesy sentences ([`is_filler`]); the original
/// itself when nothing else is left. Facts are checked against this.
pub fn content(original: &str) -> String {
    let c = strip_filler(original);
    if c.trim().is_empty() {
        original.to_string()
    } else {
        c
    }
}

/// [`content`] of a paragraph, empty when it is a greeting, a sign-off block
/// or courtesy only.
fn content_if_any(paragraph: &str) -> String {
    if paragraph.split("\n\n").all(is_courtesy_paragraph) || !paragraph.contains(['.', '!', '?']) {
        return String::new();
    }
    strip_filler(paragraph)
}

/// The original without its courtesy sentences.
fn strip_filler(original: &str) -> String {
    original
        .split("\n\n")
        .map(|p| {
            sentences(p)
                .into_iter()
                .filter(|s| !is_filler(s))
                .collect::<String>()
        })
        .filter(|p| !p.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Disagreements that make the guard fall back: facts, negation, limits,
/// obligation, first-person commitments, question marks and length, measured
/// against the original minus its fact-free filler.
/// Courtesy sentences are set aside on both sides, so a logic word kept or cut
/// with them ("need support", "must be disappointing") does not count. Growth
/// is measured against the whole original: a rewrite may keep a courtesy
/// sentence's facts without its cheer.
fn guard_issues(original: &str, text: &str) -> Vec<String> {
    // "Let us know by Friday" may become "tell us by Friday", not "Friday call".
    static ANSWER: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\b(?:let (?:us|me) know|get back to (?:us|me)|please (?:confirm|reply|respond))\b[^.!?]*\b(?:by|before)\b").unwrap()
    });
    static ANSWER_KEPT: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\b(?:let (?:us|me|\w+) know|tell|say|get back|confirm|reply|respond|answer|ping|text|write|e?mail|message|shout|holler|sing out|decide|hear|drop (?:us|me)|hit (?:us|me)|(?:call|ring|phone) \w+)\b|\?").unwrap()
    });
    let (n, m) = (word_count(original) as f64, word_count(text) as f64);
    let longer = m > n * MAX_GROWTH + 3.0;
    let mut out = Vec::new();
    let oc = strip_filler(original);
    if !oc.trim().is_empty() {
        let tc = strip_filler(text);
        let tc = if tc.trim().is_empty() {
            text.to_string()
        } else {
            tc
        };
        out.extend(
            missing_facts(&oc, text)
                .into_iter()
                .filter(|f| keeps_fact_missing(f) && !stated_elsewhere(f))
                .map(|f| format!("fact {f} is missing")),
        );
        // The day beside a time, what an amount is for: lost here and everywhere.
        let said = GUARD_TEXT.with(|d| d.borrow().clone());
        out.extend(GUARD_DOC.with(|d| {
            let doc = d.borrow();
            let gone = crate::core::details::lost_details(&oc, &doc, &said);
            crate::core::details::lost_details(&oc, &doc, text)
                .into_iter()
                .filter(|i| said.is_empty() || gone.contains(i))
                .collect::<Vec<_>>()
        }));
        let [absent, duties, limits, asks] = kept_tighter(&oc, text);
        out.extend(logic_issues(&oc, &tc).into_iter().filter(|i| {
            let group = i.split(':').next().unwrap_or("");
            let kept = match group {
                "negation" => absent,
                "obligation" => duties,
                "limit" => limits,
                _ => 0,
            };
            if kept > 0 && lost_count(i) <= kept {
                return false;
            }
            (!GROUPS.iter().any(|(g, _)| *g == group) || GUARD_GROUPS.contains(&group))
                && !only_gained(i)
        }));
        // A lost question can drop an ask; a gained one recasts a claim
        // ("Why does it matter? Because ..."), so only losses fall back.
        let (x, y) = (oc.matches('?').count(), tc.matches('?').count());
        if y + asks < x {
            out.push(format!(
                "question marks: {x} in the original, {y} in the rewrite"
            ));
        }
        let whole = if said.is_empty() { text } else { &said };
        if ANSWER.is_match(&oc) && !ANSWER_KEPT.is_match(whole) {
            out.push("the request for an answer is gone".to_string());
        }
        // A courtesy sentence with a fact in it may shrink to the fact.
        let plain: String = sentences(&oc)
            .into_iter()
            .filter(|s| {
                let l = s.to_lowercase();
                carries_content(s) || !FILLER_MARKERS.iter().any(|m| l.contains(m))
            })
            .collect();
        let (k, l) = (word_count(&plain) as f64, word_count(&tc) as f64);
        let short = l < k * MIN_KEEP
            && (l < k * MIN_TERSE || !sentences(&plain).iter().all(|s| touched(s, text)));
        if !longer && k >= 6.0 && short {
            out.push("much shorter than the original (dropped content)".into());
        }
    }
    if longer {
        out.push("much longer than the original (invented content)".into());
    }
    out
}

/// A negation, limit or obligation the rewrite gains is how idiomatic English
/// restates a claim ("difficult" -> "not easy", "subject to approval" -> "a
/// manager has to approve"); a lost one can drop a condition, so only losses
/// fall back.
fn only_gained(issue: &str) -> bool {
    let Some((group, rest)) = issue.split_once(": ") else {
        return false;
    };
    if !matches!(group, "negation" | "limit" | "obligation") {
        return false;
    }
    let n: Vec<usize> = rest
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|s| s.parse().ok())
        .collect();
    matches!(n.as_slice(), [x, y] if y > x)
}

/// A fact missing from a paragraph still counts unless it is a word-only fact
/// that is an AI-flavoured word. Facts with digits always count: a number moved
/// elsewhere can change meaning.
fn keeps_fact_missing(fact: &str) -> bool {
    (fact.chars().any(|c| c.is_ascii_digit()) || !is_ai_word(&fact.to_lowercase()))
        && !GUARD_DOC.with(|d| only_at_starts(fact, &d.borrow()))
}

/// The rewrite states `fact` in another paragraph or sentence. A rewrite that
/// merges or reorders paragraphs is compared with the wrong neighbour, and
/// putting the original back would say the fact twice.
fn stated_elsewhere(fact: &str) -> bool {
    GUARD_TEXT.with(|d| {
        let whole = d.borrow();
        !whole.is_empty() && missing_facts(fact, &whole).is_empty()
    })
}

/// `original` minus sentences the rewrite makes in another paragraph: putting
/// those back here would say them twice.
fn without_moved(original: &str, text: &str) -> String {
    GUARD_TEXT.with(|d| {
        let doc = d.borrow();
        let elsewhere: Vec<&str> = sentences(&doc)
            .into_iter()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !text.contains(s))
            .collect();
        sentences(original)
            .into_iter()
            .filter(|o| {
                let o = o.trim();
                word_count(o) < 4
                    || (crate::core::repair::overlap(o, text) >= 0.2
                        && !guard_issues(o, text)
                            .iter()
                            .any(|i| !i.starts_with("much longer")))
                    || !elsewhere.iter().any(|s| {
                        crate::core::repair::overlap(o, s) >= 0.5 && guard_issues(o, s).is_empty()
                    })
            })
            .collect()
    })
}

/// `text` minus sentences that restate a sentence of another original paragraph.
fn without_guests(original: &str, text: &str) -> String {
    GUARD_DOC.with(|d| {
        let doc = d.borrow();
        let elsewhere: Vec<&str> = sentences(&doc)
            .into_iter()
            .map(str::trim)
            .filter(|s| word_count(s) >= 4 && !original.contains(s))
            .collect();
        sentences(text)
            .into_iter()
            .filter(|t| {
                !elsewhere
                    .iter()
                    .any(|s| crate::core::repair::overlap(s, t) >= 0.5)
            })
            .collect()
    })
}

thread_local! {
    /// The whole rewrite during [`guard`].
    static GUARD_TEXT: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    /// The whole original during [`guard`], so paragraph and sentence checks see every use of a word.
    static GUARD_DOC: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// A capitalised word that `doc` only ever uses to open a sentence, line,
/// heading or list item ("Use", "Plan"): capitalised by position, not a name.
fn only_at_starts(word: &str, doc: &str) -> bool {
    if doc.is_empty()
        || !word.chars().all(char::is_alphabetic)
        || !word.chars().next().is_some_and(char::is_uppercase)
    {
        return false;
    }
    let mut seen = false;
    for (pos, _) in doc.match_indices(word) {
        let after = doc[pos + word.len()..].chars().next();
        if after.is_some_and(|c| c.is_alphanumeric()) {
            continue;
        }
        let before = &doc[..pos];
        if before
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric())
        {
            continue;
        }
        let lead = before.trim_end_matches(|c: char| {
            matches!(c, ' ' | '\t' | '#' | '*' | '-' | '>' | '"' | '(' | '_')
        });
        if !(lead.is_empty() || lead.ends_with(['\n', '.', '!', '?', ':'])) {
            return false;
        }
        seen = true;
    }
    seen
}

/// A word on the lint list of AI-flavoured vocabulary or a filler marker: the
/// rewrite is meant to drop it, so it is never a lost term to restore.
pub(crate) fn is_ai_word(lower: &str) -> bool {
    super::lint_data::VOCAB.iter().any(|(w, _)| *w == lower)
        || FILLER_MARKERS.contains(&lower)
        || matches!(
            lower,
            "seamless"
                | "seamlessly"
                | "transform"
                | "transformative"
                | "discover"
                | "journey"
                | "empower"
                | "empowers"
                | "unlock"
                | "elevate"
                | "streamline"
                | "streamlined"
                | "effortless"
                | "effortlessly"
                | "experience"
                | "exciting"
                | "incredible"
                | "amazing"
                | "sincerely"
                | "truly"
                | "genuinely"
                | "dedicated"
                | "delighted"
                | "pleased"
                | "thrilled"
                | "excited"
                | "encouraging"
                | "hesitate"
                | "committed"
                | "trusted"
                | "valued"
                | "exceptional"
                | "fantastic"
                | "huge"
                | "shoutout"
                | "smooth"
                | "collaborative"
                | "partnership"
        )
}

pub(crate) fn sentences(text: &str) -> Vec<&str> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut out = Vec::new();
    let mut start = 0;
    let mut k = 0;
    while k < chars.len() {
        let (i, c) = chars[k];
        let ends = c == '\n' || matches!(c, '.' | '!' | '?' | '…');
        if ends {
            let mut j = k + 1;
            while j < chars.len() && matches!(chars[j].1, '.' | '!' | '?' | '"' | '\'' | ')') {
                j += 1;
            }
            let next_is_space = chars.get(j).is_none_or(|&(_, n)| n.is_whitespace());
            if c == '\n'
                || (next_is_space
                    && !after_abbreviation(
                        &text[..i],
                        chars.get(j).map_or("", |&(p, _)| &text[p..]),
                    ))
            {
                while j < chars.len() && chars[j].1.is_whitespace() {
                    j += 1;
                }
                let end = chars.get(j).map_or(text.len(), |&(p, _)| p);
                out.push(&text[start..end]);
                start = end;
                k = j;
                continue;
            }
        }
        k += 1;
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

/// Whether the full stop between `before` and `rest` belongs to an
/// abbreviation inside a sentence: "Supply Co. cut", "Ms. Vega", "9 a.m. on".
fn after_abbreviation(before: &str, rest: &str) -> bool {
    let word = before
        .rsplit(|c: char| c.is_whitespace() || c == '(')
        .next()
        .unwrap_or("");
    let (gap, next) = rest.split_at(rest.len() - rest.trim_start().len());
    if gap.contains('\n') {
        return false;
    }
    let next = next.chars().next();
    match word {
        "Mr" | "Mrs" | "Ms" | "Dr" | "Prof" => next.is_some(),
        "ext" | "Ext" => next.is_some_and(|c| c.is_ascii_digit()),
        "Co" | "Inc" | "Ltd" | "Corp" | "vs" | "approx" | "a.m" | "p.m" | "e.g" | "i.e" | "etc" => {
            next.is_some_and(char::is_lowercase)
        }
        _ => false,
    }
}

fn trailing_space(s: &str) -> &str {
    &s[s.trim_end().len()..]
}

/// `out` minus rewrite sentences that say again what `back`, the original
/// sentences put back, already says, as long as nothing checked is lost.
fn without_echoes(original: &str, out: &str, back: &str) -> String {
    let theirs = sentences(back);
    let mut kept: Vec<&str> = sentences(out);
    let mut i = 0;
    while i < kept.len() {
        let s = kept[i].trim();
        let echo = !back.contains(s) && theirs.iter().any(|b| restates(b, s)) && {
            let mut rest = kept.clone();
            rest.remove(i);
            guard_issues(original, &rest.concat()).is_empty()
        };
        if echo {
            kept.remove(i);
        } else {
            i += 1;
        }
    }
    format!("{}{}", kept.concat().trim_end(), trailing_space(out))
}

/// Likeness from which a rewrite sentence repeats an original one.
const ECHO: f64 = 0.35;

/// Stems and numbers of the content words.
pub(crate) fn content_stems(text: &str) -> std::collections::HashSet<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 2 || w.chars().any(|c| c.is_ascii_digit()))
        .map(str::to_lowercase)
        .filter(|w| !FUNCTION_WORDS.contains(&w.as_str()))
        .map(|w| stem(&w))
        .collect()
}

/// Whether `text` still has at least 2 content words of `s` and a quarter of them.
fn touched(s: &str, text: &str) -> bool {
    let own = content_stems(s);
    let shared = own.intersection(&content_stems(text)).count();
    own.len() < 2 || (shared >= 2 && shared * 4 >= own.len())
}

/// Whether the rewrite sentence `t` already makes the point of `s`, no
/// negation, limit, duty or fact lost.
fn makes_point(s: &str, t: &str) -> bool {
    let own = content_stems(s);
    let shared = own.intersection(&content_stems(t)).count();
    shared >= 2
        && shared * 5 >= own.len() * 2
        && guard_issues(s.trim(), t.trim())
            .iter()
            .all(|i| i.starts_with("much "))
}

/// Whether `s` says again what `back` says: alike, or at least four content
/// words and half of all of its own are in `back`.
fn restates(back: &str, s: &str) -> bool {
    let words = |t: &str| -> std::collections::HashSet<String> {
        t.split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.len() > 2)
            .map(str::to_lowercase)
            .filter(|w| !FUNCTION_WORDS.contains(&w.as_str()))
            .collect()
    };
    let (theirs, own) = (words(back), words(s));
    let shared = own.intersection(&theirs).count();
    likeness(back, s) >= ECHO || (shared >= 4 && shared * 2 >= own.len())
}

/// The rewrite with one original sentence in place of the rewrite sentence
/// closest to it, when that alone settles every issue, and its number.
fn one_put_back(original: &str, text: &str, os: &[&str], ts: &[&str]) -> Option<(String, usize)> {
    for (i, s) in os.iter().enumerate().filter(|(_, s)| !is_filler(s)) {
        let own = content_stems(s);
        let near = ts
            .iter()
            .enumerate()
            .map(|(k, t)| (own.intersection(&content_stems(t)).count(), k))
            .filter(|(n, _)| *n >= 2)
            .max_by_key(|(n, k)| (*n, std::cmp::Reverse(*k)));
        let Some((_, k)) = near else { continue };
        let mut parts: Vec<String> = ts.iter().map(|t| t.to_string()).collect();
        parts[k] = format!("{}{}", s.trim(), trailing_space(ts[k]));
        let out = parts.concat();
        let had = missing_facts(original, text);
        if guard_issues(original, &out).is_empty()
            && missing_facts(original, &out)
                .iter()
                .all(|f| had.contains(f))
        {
            return Some((out, i + 1));
        }
    }
    None
}

/// A paragraph of the rewrite checked against its original: the rewrite when
/// clean; else the original sentences (or aligned sentence groups) that
/// drifted; else the whole original paragraph.
fn guard_paragraph(original: &str, text: &str, warnings: &mut Vec<String>) -> String {
    let own = without_moved(original, text);
    if own.trim().is_empty() {
        return text.to_string();
    }
    let original = own.as_str();
    let found = guard_issues(original, text);
    // Longer only because it took in a sentence from another paragraph: nothing is invented.
    if found.is_empty()
        || (found.iter().all(|i| i.starts_with("much longer"))
            && guard_issues(original, &without_guests(original, text)).is_empty())
    {
        return text.to_string();
    }
    let (os, ts) = (sentences(original), sentences(text));
    if os.len() > 1 && ts.len() > 1 {
        // Align sentence groups and put back only the groups that drifted.
        let (mut out, mut kept) = (String::new(), Vec::new());
        let mut back = String::new();
        let mut at = 1;
        for (o, t) in align_paragraphs(&os, &ts) {
            let (oj, tj) = (o.concat(), t.concat());
            let first = at;
            at += o.len();
            if o.is_empty() {
                out.push_str(&tj);
                continue;
            }
            // Only what the rewrite says nowhere can go back.
            let whole = GUARD_TEXT.with(|d| d.borrow().clone());
            let said: Vec<&str> = sentences(&whole);
            let (told, lost): (Vec<&str>, Vec<&str>) = o
                .iter()
                .copied()
                .partition(|s| is_filler(s) || said.iter().any(|x| makes_point(s, x)));
            let bad = if t.is_empty() {
                if o.iter().all(|s| is_filler(s)) {
                    continue;
                }
                vec!["dropped from the rewrite".to_string()]
            } else {
                // A length or logic change is an alignment artefact unless the
                // whole paragraph shows it too.
                guard_issues(oj.trim(), tj.trim())
                    .into_iter()
                    .filter(|i| {
                        let kind = i.split(':').next().unwrap_or("");
                        if i.starts_with("much ") {
                            found.contains(i)
                        } else {
                            !GUARD_GROUPS.contains(&kind)
                                || found.iter().any(|f| f.starts_with(kind))
                        }
                    })
                    .collect()
            };
            if bad.is_empty() || lost.is_empty() {
                out.push_str(&tj);
                continue;
            }
            // Rewrite sentences that carry the points already made stay.
            for x in t.iter().filter(|x| told.iter().any(|s| makes_point(s, x))) {
                if !lost.iter().any(|s| restates(s, x)) {
                    out.push_str(x);
                }
            }
            let oj = lost.concat();
            kept.push(format!(
                "drift: kept original sentence {first} ({})",
                bad.join("; ")
            ));
            // Cutting a courtesy sentence is allowed; a fallback must not bring it back.
            if o.iter().all(|s| is_filler(s)) {
                continue;
            }
            let oc = content(&oj);
            if !oc.trim().is_empty() {
                back.push_str(&oc);
                back.push(' ');
                if !out.is_empty() && !out.ends_with(char::is_whitespace) {
                    out.push(' ');
                }
                out.push_str(oc.trim_end());
                out.push_str(if t.is_empty() {
                    " "
                } else {
                    trailing_space(&tj)
                });
            }
        }
        let out = format!("{}{}", out.trim_end(), trailing_space(text));
        if guard_issues(original, &out).is_empty() {
            let out = without_echoes(original, &out, &back);
            warnings.extend(kept);
            return out;
        }
        if let Some((out, at)) = one_put_back(original, text, &os, &ts) {
            warnings.push(format!(
                "drift: kept original sentence {at} ({})",
                found.join("; ")
            ));
            return out;
        }
    }
    if os.len() > 1 {
        if let Some((out, at)) = put_back_lost(original, text, &os, &ts, &found) {
            warnings.extend(put_back_notes(&at, &os, &ts, &found));
            return out;
        }
    }
    warnings.push(format!(
        "drift: kept original paragraph ({})",
        found.join("; ")
    ));
    format!("{}{}", content(original).trim_end(), trailing_space(text))
}

/// One warning per sentence [`put_back_lost`] restored, or a single one asking
/// for a check when it found nothing lost.
fn put_back_notes(at: &[usize], os: &[&str], ts: &[&str], found: &[String]) -> Vec<String> {
    if at.is_empty() {
        return vec![format!(
            "drift: check against original paragraph ({})",
            found.join("; ")
        )];
    }
    let home = homes(os, ts);
    at.iter()
        .map(|n| {
            let s = os[n - 1].trim();
            let why = home[n - 1].map_or(Vec::new(), |k| guard_issues(s, ts[k].trim()));
            let why = if why.is_empty() {
                "said nowhere else".to_string()
            } else {
                why.join("; ")
            };
            format!("drift: kept original sentence {n} ({why})")
        })
        .collect()
}

/// Index of the sentence of `ts` that shares the most content words with `s`,
/// at least two.
fn nearest(s: &str, ts: &[&str]) -> Option<usize> {
    let own = content_stems(s);
    ts.iter()
        .enumerate()
        .map(|(k, t)| (own.intersection(&content_stems(t)).count(), k))
        .filter(|(n, _)| *n >= 2)
        .max_by_key(|(n, k)| (*n, std::cmp::Reverse(*k)))
        .map(|(_, k)| k)
}

/// [`content_stems`] with number words as digits: "five working days", "5 workdays".
fn topic(s: &str) -> std::collections::HashSet<String> {
    const NUMBERS: [&str; 11] = [
        "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve",
    ];
    let mut out = content_stems(s);
    let lower = s.to_lowercase();
    for (n, word) in NUMBERS.iter().enumerate() {
        if has_phrase(&lower, word) {
            out.insert((n + 2).to_string());
        }
    }
    out
}

/// [`nearest`] for every sentence of `os`. One without a match takes the best
/// sentence between its neighbours' matches that shares a content word none of
/// the sentences matched to it explains; failing that, when it is the only one
/// left over there, the first rewrite sentence nothing is matched to.
fn homes(os: &[&str], ts: &[&str]) -> Vec<Option<usize>> {
    let sure: Vec<Option<usize>> = os.iter().map(|s| nearest(s, ts)).collect();
    (0..os.len())
        .map(|i| {
            if sure[i].is_some() || is_filler(os[i]) {
                return sure[i];
            }
            let before = sure[..i].iter().rev().flatten().next().copied();
            let after = sure[i + 1..].iter().flatten().next().copied();
            if ts.is_empty() || (before.is_none() && after.is_none()) {
                return None;
            }
            let (lo, hi) = (before.unwrap_or(0), after.unwrap_or(ts.len() - 1));
            let own = topic(os[i]);
            (lo..=hi)
                .map(|k| {
                    let mut shared = &own & &topic(ts[k]);
                    for (o, _) in os.iter().zip(&sure).filter(|(_, h)| **h == Some(k)) {
                        shared = &shared - &topic(o);
                    }
                    (shared.len(), k)
                })
                .filter(|(n, _)| *n > 0)
                .max()
                .map(|(_, k)| k)
                .or_else(|| {
                    before.and(after)?;
                    let from = sure[..i].iter().rposition(Option::is_some)? + 1;
                    let gap = os[from..].iter().zip(&sure[from..]);
                    let alone = gap
                        .take_while(|(_, h)| h.is_none())
                        .filter(|(o, _)| !is_filler(o))
                        .count()
                        == 1;
                    (lo + 1..hi).find(|k| alone && !sure.contains(&Some(*k)))
                })
        })
        .collect()
}

/// No original sentence put back in `out` stands beside the rewrite sentence it
/// belongs to, and none is missing because that rewrite sentence gave way.
fn each_point_once(out: &str, os: &[&str], ts: &[&str]) -> bool {
    let has = |s: &str| out.contains(s.trim());
    let doc = sentences(out);
    os.iter()
        .zip(homes(os, ts))
        .filter(|(s, _)| !is_filler(s))
        .all(|(s, home)| match home {
            Some(k) => match (has(s), has(ts[k])) {
                (true, true) => s.trim() == ts[k].trim(),
                (false, false) => doc.iter().any(|x| makes_point(s, x)),
                _ => true,
            },
            None => true,
        })
}

/// The rewrite lost something `s` says: a fact, or a negation, limit, duty or
/// question that no one to three neighbouring rewrite sentences on its subject
/// still have. A sentence that left no trace counts when `dropped`.
fn really_lost(s: &str, whole: &str, dropped: bool) -> bool {
    // Greetings and sign-offs have their own rule ([`keep_names`]).
    let bare = word_count(s) < 4 && !s.contains(|c: char| c.is_ascii_digit() || ".!?".contains(c));
    if is_filler(s) || is_salutation(s) || bare {
        return false;
    }
    let all = sentences(whole);
    let own = content_stems(s);
    let mut near = false;
    for n in 1..=3 {
        for w in all.windows(n) {
            let w = w.concat();
            if own.intersection(&content_stems(&w)).count() < 2 {
                continue;
            }
            near = true;
            if guard_issues(s.trim(), w.trim())
                .iter()
                .all(|i| i.starts_with("much "))
            {
                return false;
            }
        }
    }
    near || dropped || {
        let c = group_counts(s);
        GUARD_GROUPS.iter().any(|g| c.contains_key(g))
            || missing_facts(s, whole)
                .iter()
                .any(|f| keeps_fact_missing(f))
    }
}

/// The rewrite with only the original sentences it really lost put back, and
/// their numbers. A rewrite sentence that gives way takes with it every
/// original sentence it stood for, so no point is made twice. `None` when that
/// would cost a fact the rewrite had.
fn put_back_lost(
    original: &str,
    text: &str,
    os: &[&str],
    ts: &[&str],
    found: &[String],
) -> Option<(String, Vec<usize>)> {
    let whole = GUARD_TEXT.with(|d| d.borrow().clone());
    let whole = if whole.is_empty() { text } else { &whole };
    let dropped = found.iter().any(|i| i.starts_with("much shorter"));
    let home = homes(os, ts);
    let lost: Vec<usize> = (0..os.len())
        .filter(|&i| {
            really_lost(os[i], whole, dropped)
                && home[i].is_none_or(|k| {
                    let (own, theirs) = (content_stems(os[i]), content_stems(ts[k]));
                    own.is_disjoint(&theirs)
                        || guard_issues(os[i].trim(), ts[k].trim())
                            .iter()
                            .any(|x| !x.starts_with("much "))
                })
        })
        .collect();
    if lost.is_empty() {
        return Some((text.to_string(), Vec::new()));
    }
    let gone: Vec<usize> = lost.iter().filter_map(|&i| home[i]).collect();
    let back: Vec<usize> = (0..os.len())
        .filter(|&i| {
            lost.contains(&i) || (!is_filler(os[i]) && home[i].is_some_and(|k| gone.contains(&k)))
        })
        .collect();
    // A sentence without a counterpart follows the one before it.
    let mut slots: Vec<Vec<usize>> = vec![Vec::new(); ts.len() + 1];
    let mut after = 0;
    for (i, h) in home.iter().enumerate() {
        if let Some(k) = h {
            after = k + 1;
        }
        if back.contains(&i) {
            slots[after].push(i);
        }
    }
    let mut out = String::new();
    let put = |out: &mut String, slot: &[usize], tail: &str| {
        for &i in slot {
            if !out.is_empty() && !out.ends_with(char::is_whitespace) {
                out.push(' ');
            }
            out.push_str(os[i].trim_end());
            out.push(' ');
        }
        if !slot.is_empty() && !tail.is_empty() {
            out.truncate(out.trim_end().len());
            out.push_str(tail);
        }
    };
    put(&mut out, &slots[0], "");
    for (k, t) in ts.iter().enumerate() {
        if !gone.contains(&k) {
            out.push_str(t);
        }
        put(&mut out, &slots[k + 1], trailing_space(t));
    }
    let had = missing_facts(original, whole);
    if missing_facts(
        original,
        &format!("{out}\n\n{}", whole.replace(text.trim(), "")),
    )
    .iter()
    .any(|f| !had.contains(f))
    {
        return None;
    }
    let out = format!("{}{}", out.trim_end(), trailing_space(text));
    Some((out, back.iter().map(|i| i + 1).collect()))
}

/// The original's greeting line back on top, and the name under its sign-off
/// back at the end, when the rewrite no longer says who the text is to or from.
pub fn keep_names(original: &str, text: &str) -> String {
    const NOBODY: &[&str] = &[
        "hi",
        "hello",
        "hey",
        "dear",
        "good",
        "morning",
        "afternoon",
        "evening",
        "greetings",
        "all",
        "team",
        "everyone",
        "everybody",
        "folks",
        "there",
        "sir",
        "madam",
        "colleague",
        "colleagues",
        "friend",
        "friends",
        "neighbour",
        "neighbours",
        "neighbor",
        "neighbors",
        "resident",
        "customer",
        "client",
        "clients",
        "guest",
        "member",
        "hiring",
        "manager",
        "support",
        "valued",
        "mr",
        "mrs",
        "ms",
        "dr",
        "prof",
    ];
    let said = text.to_lowercase();
    let lost = |line: &str| {
        line.split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '-')
            .filter(|w| w.chars().next().is_some_and(char::is_uppercase))
            .filter(|w| {
                let l = w.to_lowercase();
                !NOBODY.contains(&l.as_str()) && !PEOPLE.contains(&l.as_str())
            })
            .any(|w| !has_phrase(&said, &w.to_lowercase()))
    };
    let lines: Vec<&str> = original
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let mut out = text.to_string();
    // "Thanks, Leo." closing the last line.
    static INLINE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(
            r"(?:^|[.!?] )(?:(?:[Mm]any |[Kk]ind |[Bb]est |[Ww]arm )?(?:[Tt]hanks|[Rr]egards|[Ww]ishes)|Thank you|Cheers|Best|Sincerely), ([A-Z][\w'-]*(?: [A-Z][\w'.-]*)?)\.?$",
        )
        .expect("inline sign-off pattern")
    });
    if let Some(name) = lines.last().and_then(|l| INLINE.captures(l)) {
        if lost(&name[1]) {
            let body = out.trim_end();
            let stop = if body.ends_with(['.', '!', '?']) {
                ""
            } else {
                "."
            };
            out = format!("{body}{stop} {}{}", &name[1], trailing_space(&out));
        }
        return out;
    }
    let Some(first) = lines.first().filter(|_| lines.len() > 2) else {
        return out;
    };
    if is_salutation(first) && lost(first) {
        let rest = match text.trim_start().split_once("\n\n") {
            Some((top, rest)) if is_salutation(top) => rest,
            _ => text.trim_start(),
        };
        out = format!("{first}\n\n{rest}");
    }
    let (closing, name) = (lines[lines.len() - 2], lines[lines.len() - 1]);
    let bare_name = word_count(name) <= 3
        && name
            .chars()
            .all(|c| c.is_alphabetic() || " '-.".contains(c));
    if is_salutation(closing) && bare_name && lost(name) {
        out = format!("{}\n\n{name}{}", out.trim_end(), trailing_space(&out));
    }
    out
}

/// Drift guard for a finished rewrite: paragraphs (and sentences) whose
/// meaning-carrying surface disagrees with the original fall back to the
/// original text. Returns the text and one warning per fallback.
pub fn guard(original: &str, text: &str) -> (String, Vec<String>) {
    GUARD_DOC.with(|d| *d.borrow_mut() = original.to_string());
    GUARD_TEXT.with(|d| *d.borrow_mut() = text.to_string());
    let (mut out, mut warnings) = guard_inner(original, text);
    // A put-back that overwrites facts the rewrite had is worse than the drift.
    let facts = content(original);
    let had = missing_facts(&facts, text);
    if missing_facts(&facts, &out).iter().any(|f| !had.contains(f)) {
        for w in &mut warnings {
            *w = w.replacen("drift: kept original", "drift: check against original", 1);
        }
        out = text.to_string();
    }
    // Most of the original coming back means the two could not be lined up, and
    // the result would be the original again. A rewrite under a third of the
    // length did drop things, so it gets them back.
    let points = sentences(original);
    let back = points
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && out.contains(s) && !text.contains(s))
        .count();
    let words = |s: &str| s.split_whitespace().count();
    let whole = words(text) * 3 >= words(original);
    if points.len() >= 6 && back * 2 > points.len() && had.is_empty() && whole {
        for w in &mut warnings {
            *w = w.replacen("drift: kept original", "drift: check against original", 1);
        }
        out = text.to_string();
    }
    // Nor may one overwrite the only way to answer.
    static ROUTE: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?i)\b(?:repl(?:y|ies)|e?mail|call|contact|message)\b").unwrap());
    if out.contains('?')
        && ROUTE.find_iter(&out).count() < ROUTE.find_iter(text).count()
        && ROUTE.find_iter(&out).count() < ROUTE.find_iter(original).count()
    {
        for w in &mut warnings {
            *w = w.replacen("drift: kept original", "drift: check against original", 1);
        }
        out = text.to_string();
    }
    let out = drop_echoed_put_backs(original, text, &out);
    GUARD_DOC.with(|d| d.borrow_mut().clear());
    GUARD_TEXT.with(|d| d.borrow_mut().clear());
    (drop_repeats(original, &out), warnings)
}

/// Last pass, once no repair can follow: a put-back that says again what a kept
/// rewrite sentence says goes. The rewrite sentence is cut when that costs
/// nothing, else the put-back, else the paragraph returns to the rewrite and
/// the warning asks for a check.
pub fn settle(
    original: &str,
    text: &str,
    out: &str,
    mut warnings: Vec<String>,
) -> (String, Vec<String>) {
    let facts = content(original);
    let no_worse = |new: &str, old: &str, logic: bool| {
        let (had, drift) = (missing_facts(&facts, old), guard_issues(original, old));
        missing_facts(&facts, new).iter().all(|f| had.contains(f))
            && (!logic
                || guard_issues(original, new)
                    .iter()
                    .all(|i| drift.contains(i)))
    };
    let mut out = out.to_string();
    // Every round removes a put-back or a rewrite sentence.
    for _ in 0..sentences(&out).len() {
        let paras: Vec<Vec<&str>> = out.split("\n\n").map(sentences).collect();
        let mut found = None;
        'pairs: for (i, p) in paras.iter().enumerate() {
            for (k, s) in p.iter().enumerate() {
                let s = s.trim();
                if s.is_empty() || !original.contains(s) || text.contains(s) {
                    continue;
                }
                for (j, q) in paras.iter().enumerate() {
                    for (l, r) in q.iter().enumerate() {
                        let r = r.trim();
                        if original.contains(r) || !text.contains(r) {
                            continue;
                        }
                        let (own, theirs) = (content_stems(s), content_stems(r));
                        let shared = own.intersection(&theirs).count();
                        if shared >= 3 && shared * 5 >= own.len().min(theirs.len()) * 2 {
                            found = Some((i, k, j, l, shared * 2 >= own.len()));
                            break 'pairs;
                        }
                    }
                }
            }
        }
        let Some((i, k, j, l, same)) = found else {
            break;
        };
        let without = |a: usize, b: usize| {
            let mut left = paras.clone();
            left[a].remove(b);
            let left: Vec<String> = left
                .iter()
                .map(|p| p.concat())
                .filter(|p| !p.trim().is_empty())
                .collect();
            format!("{}{}", left.join("\n\n").trim_end(), trailing_space(&out))
        };
        let (cut, bare) = (without(j, l), without(i, k));
        let next = if no_worse(&cut, &out, true) {
            cut
        } else if no_worse(&bare, &out, true) {
            bare
        } else {
            let own: Vec<&str> = text.split("\n\n").collect();
            let undone = if own.len() == paras.len() {
                let mut all: Vec<&str> = out.split("\n\n").collect();
                all[i] = own[i];
                all.join("\n\n")
            } else {
                text.to_string()
            };
            if !same || !no_worse(&undone, &out, false) {
                break;
            }
            for w in &mut warnings {
                *w = w.replacen("drift: kept original", "drift: check against original", 1);
            }
            undone
        };
        out = next;
    }
    place_put_backs(original, text, out, warnings)
}

/// Paragraphs matched wrongly leave a put-back beside the sentence that says it
/// elsewhere, or drop a point with the sentence that gave way: then the lost
/// sentences are placed over the whole text instead.
fn place_put_backs(
    original: &str,
    text: &str,
    out: String,
    warnings: Vec<String>,
) -> (String, Vec<String>) {
    let (os, ts) = (sentences(original), sentences(text));
    if out == text || each_point_once(&out, &os, &ts) {
        return (out, warnings);
    }
    GUARD_DOC.with(|d| *d.borrow_mut() = original.to_string());
    GUARD_TEXT.with(|d| *d.borrow_mut() = text.to_string());
    let found = guard_issues(original, text);
    let better = put_back_lost(original, text, &os, &ts, &found);
    GUARD_DOC.with(|d| d.borrow_mut().clear());
    GUARD_TEXT.with(|d| d.borrow_mut().clear());
    match better {
        Some((better, at)) if each_point_once(&better, &os, &ts) => {
            let notes = put_back_notes(&at, &os, &ts, &found);
            (better, notes)
        }
        _ => (out, warnings),
    }
}

/// Drops a put-back sentence that the rewrite already says in its own words
/// anywhere in the text, when no check gets worse without it: a rewrite that
/// moves content across paragraphs else ends up with both versions.
fn drop_echoed_put_backs(original: &str, text: &str, out: &str) -> String {
    let own: Vec<&str> = sentences(text)
        .into_iter()
        .map(str::trim)
        .filter(|t| !t.is_empty() && !original.contains(t) && out.contains(t))
        .collect();
    let mut paras: Vec<Vec<&str>> = out.split("\n\n").map(sentences).collect();
    let join = |ps: &[Vec<&str>]| -> String {
        ps.iter()
            .map(|p| p.concat())
            .filter(|p| !p.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n\n")
    };
    let mut issues = guard_issues(original, out);
    let mut changed = false;
    for i in 0..paras.len() {
        let mut k = 0;
        while k < paras[i].len() {
            let s = paras[i][k].trim();
            let put_back = !s.is_empty() && original.contains(s) && !text.contains(s);
            let same = |t: &&str| likeness(s, t) >= 0.3 || restates(s, t) || restates(t, s);
            if put_back && own.iter().any(same) {
                let mut rest = paras.clone();
                rest[i].remove(k);
                let left = guard_issues(original, &join(&rest));
                if left.iter().all(|x| issues.contains(x)) {
                    (paras, issues, changed) = (rest, left, true);
                    continue;
                }
            }
            k += 1;
        }
    }
    if !changed {
        return out.to_string();
    }
    format!("{}{}", join(&paras).trim_end(), trailing_space(out))
}

/// Drops a sentence the output repeats more often than the original from a
/// rewrite paragraph, when an original paragraph put back whole also holds it:
/// the put-back restores a lead-in the rewrite had moved into its neighbour.
fn drop_repeats(original: &str, out: &str) -> String {
    let originals: std::collections::HashSet<&str> =
        original.split("\n\n").map(str::trim).collect();
    let mut paras: Vec<String> = out.split("\n\n").map(String::from).collect();
    for i in 0..paras.len() {
        if originals.contains(paras[i].trim()) {
            continue;
        }
        let mut kept = String::new();
        for s in sentences(&paras[i].clone()) {
            let key = s.trim();
            let doc = paras.join("\n\n");
            let repeated = word_count(key) >= 4
                && doc.matches(key).count() > original.matches(key).count()
                && paras
                    .iter()
                    .enumerate()
                    .any(|(j, p)| j != i && originals.contains(p.trim()) && p.contains(key));
            if !repeated {
                kept.push_str(s);
            }
        }
        paras[i] = kept.trim_end().to_string();
    }
    paras.retain(|p| !p.trim().is_empty());
    format!("{}{}", paras.join("\n\n").trim_end(), trailing_space(out))
}

fn guard_inner(original: &str, text: &str) -> (String, Vec<String>) {
    let mut warnings = Vec::new();
    let (op, tp): (Vec<&str>, Vec<&str>) = (
        original.split("\n\n").collect(),
        text.split("\n\n").collect(),
    );
    let out = if op.len() > 1 && tp.len() > 1 {
        // Equal counts are aligned too: one paragraph dropped and another split
        // would shift every pair in between.
        let mut parts = Vec::new();
        let mut greeted = false;
        for (mut o, t) in align_paragraphs(&op, &tp) {
            // The rewrite's own salutation stays; the original's must not return beside it.
            if greeted && o.first().is_some_and(|p| is_salutation(p)) {
                o.remove(0);
            }
            greeted = o.is_empty() && t.len() == 1 && is_salutation(t[0]);
            match (o.is_empty(), t.is_empty()) {
                (_, true) => {
                    // Cut whole: fine for courtesy, not when its facts are nowhere else.
                    let lost = content_if_any(&o.join("\n\n"));
                    let missing: Vec<String> = missing_facts(&lost, text)
                        .into_iter()
                        .filter(|f| keeps_fact_missing(f))
                        .collect();
                    if !missing.is_empty() {
                        warnings.push(format!(
                            "drift: kept original paragraph (cut from the rewrite with {})",
                            missing.join(", ")
                        ));
                        parts.push(lost.trim_end().to_string());
                    }
                }
                (true, false) => parts.push(t.join("\n\n")),
                _ => parts.push(guard_paragraph(
                    &o.join("\n\n"),
                    &t.join("\n\n"),
                    &mut warnings,
                )),
            }
        }
        parts.join("\n\n")
    } else {
        guard_paragraph(original, text, &mut warnings)
    };
    (out, warnings)
}

/// A paragraph the rewrite may drop or add freely: blank, all courtesy
/// sentences, or a short greeting or sign-off line ending in a comma.
fn is_courtesy_paragraph(p: &str) -> bool {
    let t = p.trim();
    t.is_empty()
        || sentences(t)
            .iter()
            .all(|s| s.trim().is_empty() || is_filler(s))
        || is_salutation(t)
}

/// A short greeting or sign-off line ending in a comma.
fn is_salutation(p: &str) -> bool {
    let t = p.trim();
    t.ends_with(',') && t.split_whitespace().count() <= 4 && !t.chars().any(|c| c.is_ascii_digit())
}

/// Monotone alignment of original and rewrite paragraphs when their counts
/// differ: 1:1, k:1 and 1:k (k <= MAX_MERGE) matches scored by content-word overlap; a
/// courtesy paragraph may go unmatched cheaply, any other one at full cost.
/// Returns (original group, rewrite group) pairs in order; one side may be empty.
const MAX_MERGE: usize = 4;

/// Content-word overlap, raised by the share of numbers and names the two have
/// in common: a free rewrite keeps those when it changes every other word.
fn likeness(a: &str, b: &str) -> f64 {
    let anchors = |s: &str| -> std::collections::HashSet<String> {
        s.split_whitespace()
            .enumerate()
            .map(|(k, w)| (k, w.trim_matches(|c: char| !c.is_alphanumeric())))
            .filter(|(k, w)| {
                w.chars().any(|c| c.is_ascii_digit())
                    || (*k > 0 && w.len() > 2 && w.starts_with(char::is_uppercase))
            })
            .map(|(_, w)| w.to_lowercase())
            .collect()
    };
    let words = crate::core::repair::overlap(a, b);
    let (x, y) = (anchors(a), anchors(b));
    let all = x.union(&y).count();
    if all == 0 {
        return words;
    }
    words.max((words + x.intersection(&y).count() as f64 / all as f64) / 2.0)
}

fn align_paragraphs<'a>(op: &[&'a str], tp: &[&'a str]) -> Vec<(Vec<&'a str>, Vec<&'a str>)> {
    use likeness as overlap;
    let (n, m) = (op.len(), tp.len());
    let skip = |p: &str| if is_courtesy_paragraph(p) { 0.3 } else { 1.0 };
    let mut cost = vec![vec![f64::INFINITY; m + 1]; n + 1];
    let mut back = vec![vec![(0usize, 0usize); m + 1]; n + 1];
    cost[0][0] = 0.0;
    for i in 0..=n {
        for j in 0..=m {
            let here = cost[i][j];
            if here.is_infinite() {
                continue;
            }
            let mut relax = |di: usize, dj: usize, c: f64| {
                if i + di <= n && j + dj <= m && here + c < cost[i + di][j + dj] {
                    cost[i + di][j + dj] = here + c;
                    back[i + di][j + dj] = (di, dj);
                }
            };
            if i < n {
                relax(1, 0, skip(op[i]));
            }
            if j < m {
                relax(0, 1, skip(tp[j]));
            }
            if i < n && j < m {
                relax(1, 1, 1.0 - overlap(op[i], tp[j]));
            }
            // k:1 and 1:k merges, so a split or joined paragraph is checked whole.
            for k in 2..=MAX_MERGE {
                let extra = 0.1 * k as f64 + 1.0;
                if i + k <= n && j < m {
                    relax(k, 1, extra - overlap(&op[i..i + k].join("\n\n"), tp[j]));
                }
                if i < n && j + k <= m {
                    relax(1, k, extra - overlap(op[i], &tp[j..j + k].join("\n\n")));
                }
            }
        }
    }
    let (mut i, mut j) = (n, m);
    let mut out = Vec::new();
    while i > 0 || j > 0 {
        let (di, dj) = back[i][j];
        out.push((op[i - di..i].to_vec(), tp[j - dj..j].to_vec()));
        i -= di;
        j -= dj;
    }
    out.reverse();
    out
}

/// Replace typographic punctuation the original does not use: a source typed
/// with a keyboard keeps hyphens, straight quotes and three dots.
pub fn ascii_habits(original: &str, text: &str) -> String {
    let mut out = text.to_string();
    for (ch, plain) in [
        ("–", "-"),
        ("—", " - "),
        ("“", "\""),
        ("”", "\""),
        ("‘", "'"),
        ("’", "'"),
        ("…", "..."),
    ] {
        if !original.contains(ch) && out.contains(ch) {
            out = out.replace(ch, plain);
        }
    }
    out.replace("  - ", " - ").replace(" -  ", " - ")
}

/// Phrases of a model answering that it received no text.
const NO_TEXT: &[&str] = &[
    "nothing came through",
    "nothing to translate",
    "no text to",
    "text is empty",
    "is empty, so",
    "paste the text",
    "paste the content",
    "paste the passage",
    "paste the source",
    "please provide the text",
    "please share the text",
    "there's no text",
    "there is no text",
    "no content to",
    // The service refused, and its notice came back as the answer.
    "request was blocked",
    "prompt was blocked",
    "rephrasing your prompt",
    "rephrase your prompt",
    // The model talked about itself instead of the text.
    "just a text model",
    "just a language model",
    "as a language model",
    "as an ai language model",
    "\u{6211}\u{53ea}\u{662f}\u{4e00}\u{4e2a}\u{8bed}\u{8a00}\u{6a21}\u{578b}",
];

/// The phrase that marks `output` as a "nothing to translate" answer rather
/// than the hop's text. The phrase alone proves little: a document may say it
/// too, in `original` or, when `input` is in the pivot language, in words no
/// comparison can match. An output that carries most of the input's facts had
/// the text, so it is never such an answer.
pub fn no_text_answer(original: &str, input: &str, output: &str) -> Option<&'static str> {
    let (r, i, o) = (
        original.to_lowercase(),
        input.to_lowercase(),
        output.to_lowercase(),
    );
    let facts = missing_facts(input, "").len();
    let kept = facts - missing_facts(input, output).len().min(facts);
    let phrase = NO_TEXT
        .iter()
        .find(|p| has_phrase(&o, p) && !has_phrase(&i, p) && !has_phrase(&r, p))?;
    (facts == 0 || kept * 2 < facts).then_some(*phrase)
}

/// Phrases of a model thinking aloud about the task.
const NOTES: &[&str] = &[
    "the user wants me to",
    "the user is asking me to",
    "the user asked me to",
    "i need to translate",
    "let me translate",
    "let me rewrite",
    "let me draft",
    "facts to keep",
    "facts i'm holding",
    "rules to follow",
    "first pass:",
    "tightening for rhythm",
];

/// The phrase that marks `output` as the model's working notes, with the text
/// somewhere inside, rather than the text alone. Such an answer carries every
/// fact, so only the source having the phrase clears it.
pub fn working_notes(original: &str, input: &str, output: &str) -> Option<&'static str> {
    let flat = |t: &str| t.to_lowercase().replace('\u{2019}', "'");
    let (r, i, o) = (flat(original), flat(input), flat(output));
    NOTES
        .iter()
        .find(|p| has_phrase(&o, p) && !has_phrase(&i, p) && !has_phrase(&r, p))
        .copied()
}

/// `phrase` in `text` as whole words: "paste the text" is not in "paste the texture".
fn has_phrase(text: &str, phrase: &str) -> bool {
    text.match_indices(phrase).any(|(at, _)| {
        let edge = |c: Option<char>| !c.is_some_and(char::is_alphanumeric);
        edge(text[..at].chars().next_back()) && edge(text[at + phrase.len()..].chars().next())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn courtesy_sentences_are_set_aside_on_both_sides() {
        // "need" moves from a courtesy sentence in the original to the rewrite.
        let o = "We plan to finish testing by 21 November. Please reach out if you have questions or need support!";
        let t = "We plan to finish testing by 21 November. If you have questions or need support, contact us.";
        assert!(guard_issues(o, t).is_empty(), "{:?}", guard_issues(o, t));
        // Epistemic "must" inside sympathy is not an obligation.
        let o = "Your trip on 14 November was cancelled. We completely understand how disappointing this must be.";
        assert!(guard_issues(o, "Your trip on 14 November was cancelled.").is_empty());
        // Keeping a courtesy sentence's facts without its cheer is not invented content.
        let o = "We're thrilled to announce a milestone at Acme, a Hamilton-based company. On 3 November we launched v2 to 14 clinics.";
        let t = "Acme is a Hamilton-based company. On 3 November we launched v2 to 14 clinics.";
        assert!(guard_issues(o, t).is_empty(), "{:?}", guard_issues(o, t));
        // An all-courtesy paragraph may shrink to one line.
        let o = "If you have any questions, our support team is always happy to help. We look forward to a successful partnership!";
        assert!(guard_issues(o, "Questions go to our support team.").is_empty());
        // A real obligation outside courtesy still counts.
        let o = "You must restart the gateway. Thanks for your patience.";
        assert!(!guard_issues(o, "Restart the gateway.").is_empty());
    }

    #[test]
    fn courtesy_sentences_with_a_name_or_an_ask_are_content() {
        assert!(!carries_content("Thanks so much for your patience, Sarah."));
        assert!(carries_content(
            "If you are still stuck, reach out to Priya Nair."
        ));
        assert!(carries_content(
            "Please let me know how you want to handle the copy."
        ));
        assert!(carries_content(
            "If you have any questions, your account manager, Daniel Cooper, can be reached through the portal."
        ));
        assert!(!carries_content("Let me know if you have any questions."));
        assert!(carries_content(
            "We're excited to share that the new billing dashboard is now live in staging."
        ));
        assert!(!carries_content("We're excited about this one."));
    }

    #[test]
    fn a_credit_inside_thanks_is_content() {
        for s in [
            "A huge thank you to Aroha Ngata, whose meticulous planning kept every stage on track.",
            "Thanks to Priya Raman for running the pilot.",
            "We truly appreciate Daniel's work on the switch.",
        ] {
            assert!(credits_someone(s), "{s}");
        }
        for s in [
            "Thanks so much for your patience, Sarah.",
            "Thank you for choosing Harbourline Supply as your trusted partner.",
            "We look forward to welcoming you to Queenstown soon!",
            "Thanks to everyone who came.",
        ] {
            assert!(!credits_someone(s), "{s}");
        }
    }

    #[test]
    fn a_paragraph_cut_with_a_credit_comes_back() {
        let o = "We closed CR-48213 on 29 October.\n\nThis would not have been possible without the team. Thank you to Aroha Ngata, whose planning kept every stage on track.\n\nWe look forward to the next phase.";
        let t = "We closed CR-48213 on 29 October.\n\nTalk to people early.";
        let (out, w) = guard(o, t);
        assert!(out.contains("Aroha Ngata, whose planning"), "{out}");
        assert!(!w.is_empty());
        // Courtesy alone may still go.
        let o = "We closed CR-48213 on 29 October.\n\nThe pump is fixed.\n\nWe look forward to welcoming you to Queenstown.";
        let t = "We closed CR-48213 on 29 October.\n\nThe pump is fixed.";
        assert_eq!(guard(o, t), (t.to_string(), vec![]));
    }

    #[test]
    fn equal_counts_with_a_shift_do_not_paste_content_twice() {
        // One sentence split and one cut: positions line up, content does not.
        let o = "On 29 October we closed CR-48213 and paid INV-70452, 12% under budget. The pump was tested. Ana Reid signed it off.";
        let t = "On 29 October we closed CR-48213. We paid INV-70452, 12% under budget. The pump was tested and Ana Reid signed it off.";
        let (out, w) = guard(o, t);
        assert_eq!(out, t, "{w:?}");
        // The same shift between paragraphs.
        let o = "Hi Sam,\n\nThe portal is ready. We hit 98% on 25 orders.\n\nAsk Daniel Cooper about access before 5 pm.\n\nThe old site closes on 3 May.";
        let t = "Hi Sam,\n\nThe portal is ready.\n\nWe hit 98% on 25 orders.\n\nAsk Daniel Cooper about access before 5 pm. The old site closes on 3 May.";
        let (out, w) = guard(o, t);
        assert_eq!(out, t, "{w:?}");
    }

    /// Each pair is a sound rewrite that the guard used to answer by putting
    /// source paragraphs back beside or over it.
    #[test]
    fn a_reshaped_rewrite_is_left_alone() {
        for (original, text) in [
            // A greeting-less opener split from one paragraph into two.
            (
                "We're thrilled to announce a major milestone at Waikato Harvest Analytics, a Hamilton-based agritech company helping New Zealand farmers make smarter, data-driven decisions. As of 11 November 2026, our soil monitoring platform is now live on 120 farms across the Waikato region, and we're just getting started.\n\nReaching this point has taught us a great deal about the power of collaboration, listening to customers, and iterating quickly. Every insight from our farming partners has shaped a better product.\n\nTo keep the momentum going, we're growing our team of 18 with 4 new roles in engineering, customer success, and field support, all based at our Hamilton office.\n\nIf you're passionate about sustainable agriculture and technology, we'd love to hear from you. Learn more at www.waikatoharvest.example or email careers@waikatoharvest.example today.",
                "Waikato Harvest Analytics is an agritech company based in Hamilton, helping New Zealand farmers use data to make smarter calls. As of 11 November 2026, our soil monitoring platform's running on 120 farms in the Waikato region. And that's just the start.\n\nWe've learned a fair bit along the way about how to work together, how to listen to what customers are telling us, how to turn improvements around quickly. Every piece of feedback from our partner farms has made the product better.\n\nThere's 18 of us on the team now, and we're adding 4 new roles across engineering, customer success and field support. All at the Hamilton office.\n\nIf sustainable farming and tech are your thing, you can head to www.waikatoharvest.example to find out more, or send an email to careers@waikatoharvest.example.",
            ),
            (
                "Hello,\n\nThank you for reaching out to us regarding ticket #TKT-58231. We truly appreciate your patience, and we are delighted to let you know that your refund has been approved and processed.",
                "Hello,\n\nThe refund on ticket #TKT-58231 has been approved, and it's all processed.",
            ),
            (
                "Over 14 weeks, we worked closely with the client to understand their needs and adapt to changing priorities. This outcome would not have been possible without the partners.",
                "For 14 weeks we stuck close to the client, working out what they were after and moving when priorities moved. The partners made this possible.",
            ),
        ] {
            let (out, warnings) = guard(original, text);
            assert_eq!(out, text, "{warnings:?}");
            assert!(warnings.is_empty(), "{warnings:?}");
        }
    }

    #[test]
    fn a_put_back_never_costs_a_fact() {
        let original = "The project, valued at NZD 186,500, brought our engineers together. The client must approve each stage.\n\nInvoices go out monthly.";
        let text = "Our engineers got it done together, and at each stage of the NZD 186,500 project the client had a say.\n\nInvoices go out monthly.";
        let (out, warnings) = guard(original, text);
        assert!(out.contains("186,500"), "{out}");
        assert!(!warnings.is_empty());
    }

    #[test]
    fn a_sentence_moved_to_another_paragraph_is_not_put_back() {
        let o = "We closed CR-48213 on 29 October.\n\nThis would not have been possible without the dedication of our team. The pump passed on 2 May.";
        let t = "We closed CR-48213 on 29 October. This would not have been possible without our team's dedication.\n\nThe pump passed on 2 May.";
        let (out, w) = guard(o, t);
        assert_eq!(out, t, "{w:?}");
    }

    #[test]
    fn an_intention_must_not_become_a_promise() {
        let o = "We hit 98% on 25 orders, and we are committed to maintaining this standard.";
        for t in [
            "We hit 98% on 25 orders. We promise we'll keep it at that level.",
            "We hit 98% on 25 orders, and we're going to keep it there.",
        ] {
            assert!(
                guard_issues(o, t).iter().any(|i| i.contains("promise")),
                "{t}"
            );
        }
        let same = "We hit 98% on 25 orders and are committed to staying there.";
        assert!(guard_issues(o, same).is_empty());
        assert!(guard_issues("We will ship on Monday.", "We'll ship on Monday.").is_empty());
    }

    #[test]
    fn a_claim_wrapped_in_cheer_is_not_cut() {
        let o = "Quick update on 2.8.0. We're excited to share that the new billing dashboard is now live in staging. We closed 14 of 17 tickets.";
        let t = "Quick update on 2.8.0. We closed 14 of 17 tickets.";
        let (out, w) = guard(o, t);
        assert!(!w.is_empty(), "{out}");
        assert!(out.contains("billing dashboard"), "{out}");
    }

    #[test]
    fn a_split_single_paragraph_is_checked_whole() {
        let o = "You are invited on Monday, October 8, at the Four Seasons.\nCocktails are at 6:45 p.m.\nPlease RSVP to Kelly at extension 36485 by Thursday.";
        let t = "You're invited on Monday, October 8, at the Four Seasons.\n\nCocktails start at 6:45 p.m.\n\nRSVP to Kelly by Thursday.";
        let (out, w) = guard(o, t);
        assert!(!w.is_empty());
        // One fallback for the whole text, never the original pasted beside rewrite paragraphs.
        for fact in ["Four Seasons", "6:45", "Thursday"] {
            assert_eq!(out.matches(fact).count(), 1, "{fact}: {out}");
        }
        assert!(out.contains("36485"));
        // Multi-paragraph splits align 1:3 instead of leaving rewrite paragraphs unmatched.
        let o2 = format!("Intro line about the 2.8.0 release.\n\n{o}");
        let t2 = format!("Intro line about the 2.8.0 release.\n\n{t}");
        let (out2, _) = guard(&o2, &t2);
        for fact in ["Four Seasons", "6:45", "Thursday"] {
            assert_eq!(out2.matches(fact).count(), 1, "{fact}: {out2}");
        }
    }

    #[test]
    fn fallbacks_leave_courtesy_sentences_out() {
        // Paragraph fallback: the flagged rewrite reverts, its thanks does not come back.
        let o = "Thank you all for the great collaboration this sprint. You must restart the gateway before 5 pm.";
        let mut w = Vec::new();
        let out = guard_paragraph(o, "Restart the gateway when you can.", &mut w);
        assert_eq!(out, "You must restart the gateway before 5 pm.");
        assert!(!w.is_empty());
    }

    #[test]
    fn dropped_courtesy_paragraphs_do_not_revert_the_rest() {
        let original = "Hi Sarah,\n\nThank you for reaching out, we appreciate your patience.\n\n\
            The refund for INV-20481 was approved on 11 November. It will not be reversed.\n\n\
            If you have any further questions, please do not hesitate to reply.\n\nWarm regards,\n\nJames";
        let rewrite = "Hi Sarah,\n\nWe approved the refund for INV-20481 on 11 November. \
            It won't be reversed.\n\nJames";
        let (text, warnings) = guard(original, rewrite);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(text, rewrite);
    }

    #[test]
    fn names_inside_courtesy_sentences_are_not_facts() {
        let original =
            "The order ships Monday. We value you as part of the Waikato farming community.";
        assert_eq!(drift_count(original, "The order ships Monday."), 0);
        assert_eq!(drift_count(original, "The order ships soon."), 1);
    }

    #[test]
    fn a_merged_paragraph_puts_back_only_the_sentence_that_drifted() {
        let o = "The museum opens at 9 am. Entry costs NZD 40 for adults. Tours leave before noon.";
        let t = "The museum opens at 9 am and adult entry costs NZD 40. Tours leave around lunch.";
        let mut w = Vec::new();
        let out = guard_paragraph(o, t, &mut w);
        assert_eq!(
            out,
            "The museum opens at 9 am and adult entry costs NZD 40. Tours leave before noon."
        );
        assert!(w.iter().all(|x| x.contains("sentence")), "{w:?}");
    }

    #[test]
    fn misaligned_paragraph_with_lost_fact_still_falls_back() {
        let original = "Intro line here.\n\nPay NZD 18,900 by Friday.\n\nThanks for your patience.";
        let rewrite = "Pay soon please.\n\nIntro.";
        let (text, warnings) = guard(original, rewrite);
        assert!(!warnings.is_empty());
        assert!(text.contains("18,900"), "{text}");
    }

    #[test]
    fn flipped_condition_and_added_hedge_are_drift() {
        let o = "The value is used as the fallback, not before it.";
        assert!(logic_issues(o, "The value is used as the fallback, not before it.").is_empty());
        let dropped = logic_issues(o, "The value is used as the fallback.");
        assert!(
            dropped.iter().any(|i| i.starts_with("negation")),
            "{dropped:?}"
        );
        assert!(
            dropped.iter().any(|i| i.starts_with("limit")),
            "{dropped:?}"
        );
        let hedged = logic_issues(
            o,
            "The value will be used as the fallback, maybe, not before it.",
        );
        assert!(hedged.iter().any(|i| i.starts_with("hedge")), "{hedged:?}");
        assert!(hedged.iter().any(|i| i.starts_with("future")), "{hedged:?}");
    }

    #[test]
    fn synonyms_in_one_group_and_contractions_are_not_drift() {
        assert!(logic_issues(
            "Each pod must pass. It doesn't retry.",
            "Every pod needs to pass, and it does not retry."
        )
        .is_empty());
        assert!(logic_issues("We can't ship it.", "We cannot ship it.").is_empty());
        assert!(logic_issues("I think it works.", "I think it works fine.").is_empty());
        assert!(logic_issues("it works.", "It works, I think.")
            .iter()
            .any(|i| i.starts_with("hedge")));
    }

    #[test]
    fn non_english_text_skips_the_logic_check() {
        assert!(logic_issues("不要在周五上线。", "Do not ship on Friday.").is_empty());
        assert!(!is_english("不要在周五上线"));
        assert!(is_english("The review is on Thursday and we are ready."));
    }

    #[test]
    fn mood_length_and_facts_are_checked() {
        let o = "can you go through INC-2291 for me";
        assert!(issues(o, "Go through INC-2291 for me.").is_empty());
        assert!(issues("can you go through it?", "Go through it.")
            .iter()
            .any(|i| i.starts_with("question marks")));
        assert!(issues(o, "Go through INC-2292.")
            .iter()
            .any(|i| i.contains("fact")));
        let long = "Check it. ".repeat(12);
        assert!(issues("Check it.", &long)
            .iter()
            .any(|i| i.contains("invented")));
        assert!(issues("one two three four five six seven eight", "one two")
            .iter()
            .any(|i| i.contains("shorter")));
    }

    #[test]
    fn guard_keeps_clean_sentences_and_restores_drifted_ones() {
        let original = "The window is exactly 25 minutes. Do not push before 14:00. Sam signs off.";
        let rewrite =
            "The window lasts about 25 minutes. Push after 14:00 if it suits. Sam signs off.";
        let (text, warnings) = guard(original, rewrite);
        assert_eq!(text, original);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings[0].starts_with("drift: kept original sentence 1"));
        assert!(warnings[1].starts_with("drift: kept original sentence 2"));
    }

    #[test]
    fn guard_falls_back_to_the_paragraph_when_sentences_do_not_line_up() {
        let original = "Do not ship before the freeze lifts. Sam checks.";
        let rewrite = "Ship once the freeze lifts, and Sam checks.";
        let (text, warnings) = guard(original, rewrite);
        assert_eq!(text, original);
        // "once" for "not before" is no loss of sense, but the count cannot tell.
        assert!(warnings[0].starts_with("drift: kept original sentence 1"));
    }

    #[test]
    fn guard_works_per_paragraph_and_passes_clean_text() {
        let original = "Pay NZD 18,900 by Friday.\n\nSam never signs late.";
        let rewrite = "Pay NZD 18,900 by Friday.\n\nSam signs late.";
        let (text, warnings) = guard(original, rewrite);
        assert_eq!(text, "Pay NZD 18,900 by Friday.\n\nSam never signs late.");
        assert_eq!(warnings.len(), 1);
        let (same, none) = guard(original, original);
        assert_eq!(same, original);
        assert!(none.is_empty());
    }

    #[test]
    fn ascii_habits_follow_the_original() {
        assert_eq!(
            ascii_habits("14:00-16:00 NZ, don't", "14:00–16:00 NZ, don’t…"),
            "14:00-16:00 NZ, don't..."
        );
        assert_eq!(ascii_habits("a - b", "a — b"), "a - b");
        // Typographic marks in the original stay.
        assert_eq!(
            ascii_habits("it’s 14:00–16:00", "it’s 14:00–16:00"),
            "it’s 14:00–16:00"
        );
    }

    #[test]
    fn no_text_answers_are_spotted_only_when_the_input_lacks_them() {
        let out = "Nothing came through to translate. The space between <<< and >>> is empty.";
        let steps = "Steps 5 and 6 run after the freeze.";
        assert!(no_text_answer(steps, steps, out).is_some());
        let said = "Nothing came through to translate, he said.";
        assert!(no_text_answer(said, said, out).is_none());
        assert!(no_text_answer(steps, steps, "Steps 5 and 6 run later.").is_none());
        assert!(no_text_answer("Hi all.", "大家好。", "Please paste the text here.").is_some());
        let refused = "This request was blocked by the filters. Please try rephrasing your prompt.";
        assert!(no_text_answer(steps, steps, refused).is_some());
        // Seen mid-chain: accepted, it left nothing to rewrite and the guard restored the source.
        let zh = "\u{7eed}\u{8d39}\u{4e3a} $4,200\u{ff0c}\u{65b0}\u{5e73}\u{53f0} $3,100\u{3002}";
        let source = "The renewal costs $4,200, while the new platform is $3,100.";
        for refused in [
            "I'm just a text model, so I don't have that info or can't do it.",
            "\u{6211}\u{53ea}\u{662f}\u{4e00}\u{4e2a}\u{8bed}\u{8a00}\u{6a21}\u{578b}\u{ff0c}\u{6ca1}\u{6cd5}\u{5e2e}\u{5230}\u{4f60}\u{3002}",
        ] {
            assert!(no_text_answer(source, zh, refused).is_some(), "{refused}");
        }
        let said = "The request was blocked by the proxy at 09:00.";
        assert!(no_text_answer(said, "09:00 请求被代理拦截。", said).is_none());
    }

    #[test]
    fn working_notes_are_spotted_unless_the_source_says_the_same() {
        let source = "Maya Patel leads Aurora from 18 March.";
        for notes in [
            "The user wants me to translate an announcement.\n\nFacts to keep:\n- Maya Patel",
            "Facts I\u{2019}m holding: Maya Patel, Aurora, 18 March.",
            "First pass: \"Maya Patel runs Aurora from 18 March.\"",
        ] {
            assert!(working_notes(source, source, notes).is_some(), "{notes}");
        }
        assert!(working_notes(source, source, "Maya Patel runs Aurora from 18 March").is_none());
        let said = "The user wants me to call back by 18 March.";
        assert!(working_notes(said, "", "The user wants me to call by 18 March").is_none());
    }

    #[test]
    fn a_rewrite_that_mentions_pasting_or_empty_text_is_not_a_no_text_answer() {
        // The hop back to English: the input is Chinese, so it never holds the phrase.
        let original =
            "You must not commit keys to source control or paste them into support tickets.";
        assert!(no_text_answer(
            original,
            "禁止将密钥提交到源代码管理系统，也不要粘贴到支持工单里。",
            "Don't commit keys to source control, and don't paste them into support tickets either.",
        )
        .is_none());
        // The very phrase, in text that carries the input's facts.
        assert!(no_text_answer(
            "Copy the draft into the box on page 3. INV-20481 needs it by 14 May.",
            "把草稿文字粘贴到第 3 页的框里。INV-20481 在 5 月 14 日前需要它。",
            "Paste the text into the box on page 3. INV-20481 needs it by 14 May.",
        )
        .is_none());
        // Said by the original in the same words.
        assert!(no_text_answer(
            "Show a hint when the text is empty.",
            "文本为空时显示提示。",
            "If the text is empty, show a hint.",
        )
        .is_none());
    }

    #[test]
    fn lost_terms_list_swapped_words_but_not_inflections() {
        let o = "Stop after 6 attempts and cite the absence of a rollback line.";
        let t = "Stop after 6 retries and cite the lack of a rollback plan.";
        assert_eq!(lost_terms(o, t), vec!["attempts", "absence"]);
        assert!(lost_terms("Attempts are counted.", "An attempt is counted.").is_empty());
        assert!(lost_terms(o, o).is_empty());
    }

    #[test]
    fn lost_opening_flags_a_changed_leading_word_only() {
        assert_eq!(
            lost_opening(
                "Gives the incident times in UTC.",
                "Event times are shown in UTC."
            ),
            Some("Gives".to_string())
        );
        assert_eq!(
            lost_opening("Gives the times.", "It gives the times."),
            None
        );
        assert_eq!(lost_opening("Go through it.", "Go through it now."), None);
    }

    #[test]
    fn sentence_spans_concatenate_back() {
        let t = "Hey, it is 4.19.0 now. Really?  Yes!\nnext line";
        let s = sentences(t);
        assert_eq!(s.concat(), t);
        assert_eq!(s.len(), 4, "{s:?}");
    }

    #[test]
    fn guard_keeps_a_gained_question_but_not_a_lost_one() {
        let o = "Repair cafes matter because they keep phones out of landfill.";
        let t = "Why do repair cafes matter? They keep phones out of landfill.";
        assert!(guard_issues(o, t).is_empty(), "{:?}", guard_issues(o, t));
        assert!(guard_issues(t, o)
            .iter()
            .any(|i| i.starts_with("question marks")));
    }

    #[test]
    fn guard_accepts_shorter_ways_to_say_the_same() {
        for (o, t) in [
            (
                "The Pine Room is no longer available, so I booked the cafe.",
                "The Pine Room is gone, so I booked the cafe.",
            ),
            (
                "Could you please confirm by Friday whether this works?",
                "Confirm by Friday if this works.",
            ),
            (
                "Could you please confirm by Friday whether this works?",
                "Let me know by Friday if this works.",
            ),
            (
                "The Pine Room is no longer available, so I booked the cafe.",
                "The Pine Room fell through, so I booked the cafe.",
            ),
            (
                "You need to sign the form by Monday.",
                "Sign the form by Monday.",
            ),
            (
                "You need to sign the form by Monday.",
                "You gotta sign the form by Monday.",
            ),
            (
                "The parts should arrive within 3-5 business days.",
                "The parts should arrive in 3-5 business days.",
            ),
            (
                "After a thorough investigation, I found the cause.",
                "I found the cause.",
            ),
            (
                "After testing both ovens over the past 2 weeks, I think the small one wins. It required much less cleaning.",
                "We tested both ovens for 2 weeks and the small one wins. It was easier to clean.",
            ),
            (
                "The big one looks nicer, but this is not something our team would use daily.",
                "The big one looks nicer, but we won't use it daily.",
            ),
            (
                "There is no need to return the lamp; however, please unplug it.",
                "Don't send the lamp back, but unplug it.",
            ),
            (
                "Ravi will cover the desk, and he has access to everything he needs.",
                "Ravi has the access to cover the desk.",
            ),
            (
                "No prior experience is required, but helpers must be over 18 and need to sign the form.",
                "No experience needed, but you've got to be over 18 and sign the form.",
            ),
            (
                "Would it be possible to skip the ladder if we only paint the hall?",
                "Can we skip the ladder if we just paint the hall?",
            ),
            (
                "The plan has a price idea that is not covered anywhere else.",
                "The plan has a price idea that comes out of nowhere.",
            ),
            (
                "These two totals need to be reconciled.",
                "The two totals differ, so make them match.",
            ),
            (
                "There is one blocking issue that must be solved before merging: the loop never ends.",
                "One blocker before merging: the loop never ends.",
            ),
            (
                "I have not tested it with more than 50 users.",
                "I only tested it with up to 50 users.",
            ),
            (
                "Please do not use the lamp, as the base is cracked.",
                "Stop using the lamp, the base is cracked.",
            ),
            (
                "If you cannot attend, tell the desk at least 48 hours in advance.",
                "Can't come? Give the desk 48 hours' notice.",
            ),
            (
                "Paint older than a year must be discarded, as it dries badly.",
                "Toss paint older than a year, it dries badly.",
            ),
        ] {
            assert!(guard_issues(o, t).is_empty(), "{:?}", guard_issues(o, t));
        }
    }

    #[test]
    fn a_deadline_or_a_closing_time_said_flat_is_kept() {
        let original = "All tables must be laid out by 8:15 on the first day. Please note that tables may not be packed up before 17:00 on the last day. Chairs are included, but table cloths are not supplied.";
        let rewrite = "Tables laid out by 8:15 the first day\u{2014}and tables stay out till 17:00 on the last day. Chairs are in, bring table cloths.";
        assert_eq!(guard(original, rewrite).0, rewrite);
        for bad in [
            rewrite.replace("laid out by 8:15", "can be laid out by 8:15"),
            rewrite.replace("till 17:00", "till late"),
            rewrite.replace("bring table cloths", "table cloths too"),
        ] {
            assert_ne!(guard(original, &bad).0, bad);
        }
    }

    #[test]
    fn guard_accepts_the_same_rule_in_other_words() {
        for (o, t) in [
            (
                "Visitors are required to pay a parking charge of $12.",
                "Visitors pay $12 for parking.",
            ),
            (
                "To hold the van, a fee of 15% is required within 3 days.",
                "Pay the 15% fee within 3 days to hold the van.",
            ),
            (
                "Your seat will be released if the booking is not confirmed by noon.",
                "Confirm the booking by noon or you'll lose your seat.",
            ),
            (
                "You can read saved articles without an internet connection.",
                "You can read saved articles offline.",
            ),
            (
                "One blocking problem must be solved before the release: the login page times out.",
                "One dealbreaker: the login page times out.",
            ),
            (
                "We did not reach an agreement on the office move, so it will be discussed again on Thursday.",
                "Office move: we'll talk again Thursday.",
            ),
        ] {
            assert!(guard_issues(o, t).is_empty(), "{t}: {:?}", guard_issues(o, t));
        }
        for (o, t) in [
            (
                "Visitors are required to pay a parking charge of $12.",
                "There is parking for visitors.",
            ),
            (
                "Your seat will be released if the booking is not confirmed by noon.",
                "Your booking is there at noon, or so we hear.",
            ),
            (
                "The app does not work without an internet connection.",
                "The app works with an internet connection.",
            ),
            (
                "Do not deploy before the backup ends.",
                "Deploy with the backup.",
            ),
        ] {
            assert!(!guard_issues(o, t).is_empty(), "{t}");
        }
    }

    #[test]
    fn a_point_made_in_another_sentence_is_not_put_back() {
        let o = "Version 2.8 lets you open your saved maps on the plane. \
                 It also fixes the crash on older tablets. \
                 Please note that saved maps cannot be shared at present. \
                 You need to log in again after the update.";
        let t = "Version 2.8 lets you open saved maps on the plane, but you can't share saved maps yet. \
                 The crash on older tablets is fixed. Log in again after the update.";
        let (out, warnings) = guard(o, t);
        assert_eq!(out, t, "{warnings:?}");
        // Said without its "not": the source sentence is needed.
        let lost = t.replace("but you can't share", "and you can share");
        let (out, _) = guard(o, &lost);
        assert!(out.contains("cannot be shared"), "{out}");
    }

    #[test]
    fn a_run_up_and_position_capitals_are_not_facts() {
        assert!(is_filler(
            "After our call, I would like to recap the main points."
        ));
        assert!(!is_filler(
            "I would like to recap the budget of the Oslo site."
        ));
        let o = "Additional parking is free. Ask Petra.";
        assert!(lost_facts(o, "Free parking. Ask Petra.").is_empty());
        assert_eq!(lost_facts(o, "Free parking."), ["Petra"]);
    }

    #[test]
    fn an_abbreviation_does_not_end_a_sentence() {
        for (text, n) in [
            ("Vega Supply Co. cut returns by 9%. Setup is simple.", 2),
            ("Ask Ms. Vega. She knows.", 2),
            ("It ran at 9 a.m. on Friday.", 1),
            // A real end after the same words.
            ("We work with Vega Supply Co. They cut returns.", 2),
            ("Doors open at 9 a.m.\nbring a badge", 2),
            ("Stop now. then wait.", 2),
        ] {
            assert_eq!(sentences(text).len(), n, "{text}");
            assert_eq!(sentences(text).concat(), text);
        }
    }

    #[test]
    fn a_put_back_after_the_last_sentence_keeps_its_space() {
        let (out, _) = guard(
            "Your fee of $18.50 was refunded, and the code is on its way. It must reach your bank within 5 days.",
            "We refunded your $18.50 fee and the code is on its way. Bye for now.",
        );
        assert!(!out.contains(".It") && !out.contains(".Your"), "{out}");
        assert!(out.contains("5 days"), "{out}");
    }

    #[test]
    fn a_put_back_does_not_repeat_a_later_rewrite_paragraph() {
        let o = "Meet Fernlock, the booking tool that keeps your calendar honest. It must be set up once.\n\n\
                 The results speak for themselves. Vega Supply Co. cut no-shows by 31% and phone time from 9 hours to 4.\n\n\
                 Try it free for 30 days.";
        let t = "Fernlock keeps your calendar straight.\n\n\
                 Vega Supply Co. cut no-shows by 31% and phone time went from 9 hours to 4.\n\n\
                 Free for 30 days.";
        let (out, _) = guard(o, t);
        assert_eq!(out.matches("31%").count(), 1, "{out}");
        assert!(out.contains("must be set up once"), "{out}");
    }

    #[test]
    fn a_put_back_stays_when_the_rewrite_sentence_lost_its_limit() {
        let o = "Send the blue form to Mia by Friday. Do not send the red form to Mia by Friday.";
        let t = "Hello there.\n\nSend the blue form and the red form to Mia by Friday.";
        let (out, _) = guard(o, t);
        assert!(out.contains("Do not send the red form"), "{out}");
    }

    #[test]
    fn the_last_pass_leaves_no_put_back_beside_its_twin() {
        let settled = |o: &str, t: &str, g: &str| {
            settle(o, t, g, vec!["drift: kept original sentence 2 (x)".into()])
        };
        // The rewrite sentence adds nothing, so the exact one stays.
        let o =
            "The hall is booked. Only trained stewards may open the side gate during the concert.";
        let g = "Hall's booked. Stewards open the side gate during the concert. Only trained stewards may open the side gate during the concert.";
        let t = "Hall's booked. Stewards open the side gate during the concert.";
        let (out, _) = settled(o, t, g);
        assert_eq!(out.matches("side gate").count(), 1, "{out}");
        assert!(out.contains("Only trained"), "{out}");

        // Both hold a fact or a rule: back to the rewrite, with a warning to check.
        let o = "The kiln test is on 4 June. Please avoid loading any glazed pots into the kiln prior to that date.";
        let t = "Kiln test is 4 June; no glazed pots loaded in the kiln.";
        let g = "Kiln test is 4 June; no glazed pots loaded in the kiln. Please avoid loading any glazed pots into the kiln prior to that date.";
        let (out, w) = settled(o, t, g);
        assert_eq!(out.matches("glazed pots").count(), 1, "{out}");
        assert!(out.contains("4 June"), "{out}");
        assert_eq!(w.len(), 1);

        // Another point stays.
        let g = "Kiln test is 4 June. Lunch is not included.";
        let o = "The kiln test is on 4 June. Lunch is not included.";
        assert_eq!(settled(o, "Kiln test is 4 June.", g).0, g);
    }

    #[test]
    fn till_and_holding_up_the_work_keep_the_limit() {
        for (o, t) in [
            (
                "The paint is still wet. Please do not lean on the rail before noon.",
                "The paint's still wet. Don't lean on the rail till noon.",
            ),
            (
                "The plan reads well. There is one blocking problem that must be fixed before printing: the map has no scale.",
                "The plan reads well. One problem holds up the printing: the map has no scale.",
            ),
        ] {
            let (out, w) = guard(o, t);
            assert_eq!(out, t, "{w:?}");
        }
        let o = "Children under 9 ride free. Ingrid checks the tickets.";
        assert_eq!(
            lost_facts(o, "Kids under 9 ride free. Someone checks tickets."),
            ["Ingrid"]
        );
    }

    #[test]
    fn an_extension_number_stays_in_its_sentence() {
        let text = "Past that, ask the front desk or ext. 4417. It opens at 8.";
        assert_eq!(sentences(text).len(), 2);
    }

    #[test]
    fn a_duty_said_in_plain_words_does_not_come_back() {
        let original = "Your paddle tour now starts at 8:30am on 9 June. Wetsuits will be provided for everyone, but you will need to bring your own water shoes. Please also keep in mind a few important policy details for the new date. Children under 14 must share a double kayak with an adult.";
        let text = "Your paddle tour now starts at 8:30am on 9 June. Wetsuits are provided for everyone but bring your own water shoes. Children under 14 paddle a double kayak with an adult.";
        let (out, w) = guard(original, text);
        assert_eq!(out, text, "{w:?}");
        let loose = text.replace(
            "paddle a double kayak with",
            "can share a double kayak with",
        );
        assert_ne!(guard(original, &loose).0, loose);
    }

    #[test]
    fn an_order_with_a_deadline_and_a_consequence_is_a_duty() {
        let original = "All lockers must be emptied by 6pm on Friday, otherwise their contents may be thrown away.";
        let firm = "Empty your locker by 6pm on Friday, or your things may get thrown away.";
        assert_eq!(guard(original, firm).0, firm);
        let loose = "Empty your locker on Friday if you like.";
        assert_ne!(guard(original, loose).0, loose);
    }

    #[test]
    fn a_plural_noun_that_opens_a_sentence_is_no_name() {
        let original = "Desks under the window are taken. James signs the form.";
        assert_eq!(
            lost_facts(original, "The tables by the window are taken; he signs it."),
            vec!["James"]
        );
    }

    #[test]
    fn an_ask_after_a_dash_is_still_asked() {
        let original =
            "Your parking claim is missing two forms. Could you please send both forms by Monday?";
        let text = "Your parking claim is missing two forms\u{2014}send both by Monday.";
        assert_eq!(guard(original, text).0, text);
    }

    #[test]
    fn a_plain_noun_that_opens_a_sentence_is_no_lost_name() {
        let o = "Invoices are sent on Friday. Ingrid checks them.";
        let lost = lost_facts(o, "We send the invoice on Friday. She checks it.");
        assert_eq!(lost, ["Ingrid"]);
    }

    #[test]
    fn a_minimum_that_became_an_exact_number_is_put_back() {
        let o = "The bus is booked. The driver requires at least 12 passengers for the early trip.";
        let (x, _) = guard(
            o,
            "The bus is booked. The driver needs 12 passengers for the early trip.",
        );
        assert!(x.contains("at least 12"), "{x}");
    }

    #[test]
    fn an_approval_or_a_bare_limit_in_plain_words_is_kept() {
        for (o, t) in [
            (
                "The parcel is ready. Orders above \u{a3}90 cannot be sent unless Tevita signs them off in advance.",
                "The parcel's ready. Orders over \u{a3}90 need Tevita to sign them off first.",
            ),
            (
                "The van costs more now. We are only filling a third of it.",
                "The van costs more now. We're barely filling a third of it.",
            ),
            (
                "Two forms are missing. Could you please send the signed copies by Friday?",
                "Two forms are missing. We need the signed copies by Friday.",
            ),
            (
                "The hut sleeps six people. Sleeping bags are not supplied.",
                "The hut sleeps six people. Bring your own sleeping bag.",
            ),
            (
                "The bus is booked. The driver requires at least 12 passengers for the early trip.",
                "The bus is booked. The driver needs 12+ passengers for the early trip.",
            ),
            (
                "The bus is booked. Order at least 40 sandwiches for the way back.",
                "The bus is booked. Order 40 or more sandwiches for the way back.",
            ),
            (
                "The hall closes at nine. All visitors are required to sign out at the desk.",
                "The hall closes at nine, so sign out at the desk before you go.",
            ),
            (
                "The hall closes at nine. Turn off the heater before you leave.",
                "The hall closes at nine. Turn off the heater first.",
            ),
            (
                "Your new card is in the post. The old one stops by itself, so no further steps are needed.",
                "Your new card is in the post. The old one stops by itself.",
            ),
        ] {
            let (out, w) = guard(o, t);
            assert_eq!(out, t, "{w:?}");
        }
        // A condition that is gone still counts.
        let o = "The parcel is ready. Orders above \u{a3}90 cannot be sent unless Tevita signs them off in advance.";
        let (out, w) = guard(
            o,
            "The parcel's ready. Tevita signs off orders over \u{a3}90.",
        );
        assert!(!w.is_empty(), "{out}");
        assert!(out.contains("unless Tevita"), "{out}");
        assert!(out.contains("The parcel's ready."), "{out}");
    }

    #[test]
    fn a_put_back_does_not_say_the_same_thing_twice() {
        let o = "Overall this is a strong draft. The second part says sales fell by 12%, but the chart on page 4 shows 9%, so these figures must be fixed. The ending brings in a new price idea that is not covered anywhere else.";
        let t = "Strong draft. A few things to fix. Part 2 says sales fell 12%, but the chart on page 4 shows 9%. The ending brings in a price idea not covered anywhere else.";
        let (out, warnings) = guard(o, t);
        assert!(!warnings.is_empty());
        assert!(out.contains("must be fixed"), "{out}");
        assert_eq!(out.matches("12%").count(), 1, "{out}");
        assert_eq!(out.matches("price idea").count(), 1, "{out}");

        let o = "The changes look solid. There is one blocking issue that must be solved before merging: the retry loop has no upper limit, so a failing request would run forever.";
        let t = "Looks good. One problem though: the retry loop has no cap, so if a request keeps failing, it'll just run forever.";
        let (out, _) = guard(o, t);
        assert!(out.contains("before merging"), "{out}");
        assert_eq!(out.matches("forever").count(), 1, "{out}");
    }

    #[test]
    fn guard_still_catches_a_lost_no_duty_or_question() {
        for (o, t, group) in [
            (
                "Reply within 60 seconds of the alert.",
                "Reply in roughly 60 seconds of the alert.",
                "limit",
            ),
            (
                "Send it after a review by Dana, not sooner.",
                "Send it with Dana, not sooner.",
                "limit",
            ),
            (
                "Ship after 3 days of quiet logs.",
                "Ship with 3 days of quiet logs.",
                "limit",
            ),
            (
                "The Pine Room is no longer available and we do not refund.",
                "The Pine Room is gone and we refund.",
                "negation",
            ),
            (
                "Do not use the kettle at home.",
                "Use the kettle at home.",
                "negation",
            ),
            (
                "A permit is required for the ladder.",
                "The ladder has a permit.",
                "obligation",
            ),
            (
                "All helpers you pick need to sign the form.",
                "All helpers you pick signed the form.",
                "obligation",
            ),
            (
                "Only managers can open the safe.",
                "Managers can open the safe.",
                "limit",
            ),
            (
                "I have not tested it with more than 50 users.",
                "I tested it with more than 50 users.",
                "negation",
            ),
            (
                "The totals need to be fixed.",
                "The totals look odd.",
                "obligation",
            ),
            (
                "Helpers need to sign the form by Monday.",
                "Helpers signed the form by Monday.",
                "obligation",
            ),
            (
                "Could you please confirm by Friday whether this works?",
                "This works by Friday.",
                "question marks",
            ),
            (
                "Could you please confirm by Friday whether this works?",
                "Friday works. Let me know if you have any questions.",
                "question marks",
            ),
            (
                "Does the fee cover lunch on Friday?",
                "The fee covers lunch on Friday.",
                "question marks",
            ),
        ] {
            let found = guard_issues(o, t);
            assert!(found.iter().any(|i| i.starts_with(group)), "{t}: {found:?}");
        }
    }

    #[test]
    fn guard_keeps_a_gained_obligation_but_not_a_lost_one() {
        let o = "Approval is subject to a manager's sign-off and the team's workload.";
        let t = "A manager has to sign off, and the team's workload still sets a limit, so approval needs both.";
        assert!(!guard_issues(o, t)
            .iter()
            .any(|i| i.starts_with("obligation")));
        assert!(guard_issues(t, o)
            .iter()
            .any(|i| i.starts_with("obligation")));
    }

    #[test]
    fn restored_original_does_not_sit_beside_the_rewrite_greeting() {
        let original = "Dear Dana,\n\nThank you so much for reaching out, and I sincerely apologize for any inconvenience this may have caused! I completely understand how frustrating this must be. Rest assured that we are committed to delivering a seamless experience.\n\nOur team has identified that the issue is not a data loss \u{2014} rather, it is a display filter problem. Your invoices from 15 October are safe. The Finance tab was defaulting to \"Today\" after our update on 16 October. To resolve this, simply change the date filter to \"Last 7 days\".\n\nWe have also logged this as ACME-1301 and a fix is expected in the next release (v12.7). Please don't hesitate to reach out if you require further assistance!\n\nWarm regards,\nAcme Clinic Cloud Support";
        let rewrite = "Hi Dana,\n\nSorry for the hassle. Nothing's been lost. It's a display filter problem, and your invoices from 15 October are all still there. After our update on 16 October, the date filter on the \"Finance\" tab started defaulting to \"Today\". Switch it to \"Last 7 days\" and you'll see them.\n\nWe've logged it as ACME-1301, and it should be fixed in the next version (v12.7).\n\nAcme Clinic Cloud Support";
        let (out, _) = guard(original, rewrite);
        let salutations = out
            .split("\n\n")
            .filter(|p| p.trim_end().ends_with(',') && p.contains("Dana"))
            .count();
        assert_eq!(salutations, 1, "{out}");
    }

    #[test]
    fn a_word_capitalised_only_by_position_is_not_a_name() {
        let doc = "## Plan\n\nPlan the week on Sunday. Use the Sonata app.\n\n- Use a timer.";
        assert!(only_at_starts("Plan", doc));
        assert!(only_at_starts("Use", doc));
        assert!(!only_at_starts("Sonata", doc));
        assert!(!only_at_starts("Sunday", doc));
        let o = "Plan meals on Sunday so the week runs on autopilot.";
        let (out, w) = guard(o, "Sort out meals on Sunday and the week runs itself.");
        assert!(w.is_empty(), "{w:?} {out}");
        let (_, w) = guard("Book the Sonata room.", "Book the big room.");
        assert!(!w.is_empty());
    }

    #[test]
    fn put_back_lead_in_is_not_repeated_in_the_rewrite_paragraph() {
        let original =
            "Intro line here.\n\nTo move forward, we would need:\n- **A:** one\n- **B:** two";
        let out = "Intro line here. To move forward, we would need:\n\nTo move forward, we would need:\n- **A:** one\n- **B:** two";
        assert_eq!(
            drop_repeats(original, out),
            "Intro line here.\n\nTo move forward, we would need:\n- **A:** one\n- **B:** two"
        );
        // A repeat the original also has stays.
        let original = "Check the log again now.\n\nCheck the log again now.";
        assert_eq!(drop_repeats(original, original), original);
    }

    #[test]
    fn a_farewell_does_not_replace_the_way_to_answer() {
        let o = "Meet the guide at Gate 4 at 9am.\n\nWe look forward to sharing a great day with you. If you have any questions about the gear or the refund, simply reply directly to this message and our team will assist you. Thank you for choosing us for your day out, and we wish you safe travels until we see you at Gate 4.";
        let t = "Meet the guide at Gate 4 at 9am.\n\nQuestions about the gear or the refund? Reply straight to this email; the team will help.";
        assert_eq!(guard(o, t).0, t);
    }

    #[test]
    fn need_and_best_before_as_nouns_are_no_claims() {
        for t in [
            "We cook for people in need.",
            "The best-before date is on the lid.",
        ] {
            let c = group_counts(t);
            assert!(
                !c.contains_key("obligation") && !c.contains_key("limit"),
                "{t}"
            );
        }
        assert!(is_filler("This ensures a tidy room for everyone."));
        assert!(!is_filler("This ensures the tap is off before you go."));
    }

    #[test]
    fn past_a_time_is_after_it() {
        for (t, n) in [
            ("Skip big prints past 6pm.", 1),
            ("Nobody gets in past midnight.", 1),
            ("The bus goes at half past 6.", 0),
            ("The bus goes at 10 past 6.", 0),
            ("We looked at past orders.", 0),
            ("We ran it over the past 2 weeks.", 0),
        ] {
            assert_eq!(group_counts(t).get("limit").copied().unwrap_or(0), n, "{t}");
        }
    }

    #[test]
    fn an_order_with_its_outcome_is_as_firm_as_must() {
        let o = "All bins must be moved by 8am on Monday, otherwise they may be taken away.";
        let t = "Move your bins before 8am on Monday, anything left behind might get taken away.";
        assert_eq!(guard(o, t).0, t);
    }

    #[test]
    fn within_a_thing_is_no_limit() {
        for (t, n) in [
            ("Pack it within these provided boxes.", 0),
            ("It stays within the team.", 0),
            ("Reply within the next 3 days.", 1),
            ("Keep it within the budget.", 1),
            ("Reply within an hour.", 1),
        ] {
            assert_eq!(group_counts(t).get("limit").copied().unwrap_or(0), n, "{t}");
        }
    }

    #[test]
    fn required_beside_its_noun_is_no_duty() {
        for (t, n) in [
            ("The money covers any repair work required.", 0),
            ("It leaves room for the short outage required to sync.", 0),
            ("The form is required.", 1),
            ("All guests are required to sign.", 1),
            ("Booking required.", 1),
        ] {
            let got = group_counts(t).get("obligation").copied().unwrap_or(0);
            assert_eq!(got, n, "{t}");
        }
    }

    #[test]
    fn guard_keeps_the_rewrite_when_every_point_is_there() {
        let original = "Option A is the stronger of the two options, primarily because it correctly identifies the root cause of the fault. The customer reported that the pump stops on runs longer than 40 minutes, and Option A accurately traces this to the heat cut-out, which is set to 60 degrees. It then provides a targeted fix that raises the limit for the main pump only, leaving all other pumps unchanged. It also includes a check that reproduces the fault before the fix is applied.\n\nOption B, by contrast, attributes the fault to a worn seal and recommends buying a larger pump. While this suggestion is clearly explained and well laid out, it does not address the actual cause, and the pump would continue to stop after the change. Furthermore, it modifies 3 parts that are unrelated to the request, which introduces unnecessary risk.\n\nOption A is not without its shortcomings. It does not mention that the controller must be restarted before the new limit takes effect, which could leave the customer confused. However, this is a minor omission compared to an incorrect diagnosis. Overall, Option A is significantly more helpful and should be preferred.";
        let rewrite = "Option A wins, it caught the 60-degree heat cut-out on runs over 40 minutes, left other pumps alone, and added a check that fails before the fix.\n\nOption B's layout's neat, sure, still blames the seal, says get a bigger pump, the pump keeps stopping, and it touched 3 unrelated parts for nothing.\n\nDidn't mention restarting the controller for the limit to take, which could trip people up, way less bad than missing the fault, go Option A.";
        let (text, warnings) = guard(original, rewrite);
        let first = rewrite.split("\n\n").next().unwrap();
        assert!(text.starts_with(first), "{text}");
        for point in ["40 minutes", "seal", "3 ", "restart"] {
            assert_eq!(text.matches(point).count(), 1, "{point}: {text}");
        }
        assert!(
            !warnings
                .iter()
                .any(|w| w.contains("kept original paragraph")),
            "{warnings:?}"
        );
    }

    #[test]
    fn guard_does_not_put_most_of_the_original_back_over_a_tight_rewrite() {
        let original = "Reply A is the stronger of the two replies because it finds the real cause of the fault. It must be said that the pump does not stop because of a worn seal. Reply A does not change the other pumps. It should be noted that reply A also adds a check that fails before the fix. Reply B does not address the cause. Reply B must not be used as it stands. Reply A never mentions that the controller has to be restarted.";
        let rewrite = "Go with A, it found the real fault. The seal's fine. It left other pumps alone and added a check that breaks first. B missed the cause, skip it. A forgot to say restart the controller.";
        let (text, warnings) = guard(original, rewrite);
        assert_eq!(text, rewrite);
        assert!(
            warnings.iter().any(|w| w.starts_with("drift: check")),
            "{warnings:?}"
        );
        // A rewrite that really dropped most of it gets it back.
        let original = "Do not use the goods lift. Never prop the fire door open. You must sign in at the desk. Do not feed the cats. You must lock the shed. Never leave the heater on. Thanks to everyone for helping.";
        let (text, _) = guard(original, "Thanks to everyone for helping out.");
        for point in [
            "goods lift",
            "fire door",
            "sign in",
            "cats",
            "shed",
            "heater",
        ] {
            assert!(text.contains(point), "{point}: {text}");
        }
    }
    #[test]
    fn guard_puts_back_only_the_sentence_that_was_lost() {
        let original = "The lift will be out of service on Monday 4 May while the motor is replaced. Contractors expect the work to take around six hours. Please do not use the goods lift for passengers. The stairs at both ends of the building will stay open all day.";
        let rewrite = "Lift's off Monday 4 May for a new motor, about six hours of work, and the stairs at both ends of the building stay open.";
        let (text, _) = guard(original, rewrite);
        assert!(text.contains("Please do not use the goods lift"), "{text}");
        assert!(text.contains("Lift's off Monday 4 May"), "{text}");
        assert_eq!(text.matches("4 May").count(), 1, "{text}");
        assert_eq!(text.matches("both ends").count(), 1, "{text}");
    }

    /// What a rewrite goes through when the repair hop changes nothing.
    fn guard_and_settle(original: &str, rewrite: &str) -> (String, Vec<String>) {
        let (out, warnings) = guard(original, rewrite);
        settle(original, rewrite, &out, warnings)
    }

    #[test]
    fn a_put_back_neither_repeats_nor_drops_a_neighbouring_point() {
        let original = "During the trial, the crew found that repeat orders could not be copied automatically. Each one would need to be typed in again by hand, which we estimate would take approximately 45 hours. In addition, the new system does not currently support shift swaps, which are essential for the way we handle late evenings. The supplier has indicated that this feature is planned, but it has not committed to a release date.";
        let rewrite = "Trial won't copy repeat orders, about 45 hours of typing by hand. No swaps either, needed for late evenings; supplier says it's planned, no date.";
        let (text, _) = guard_and_settle(original, rewrite);
        assert_eq!(text.matches("repeat orders").count(), 1, "{text}");
        assert_eq!(text.matches("45 hours").count(), 1, "{text}");
        assert_eq!(text.matches("late evenings").count(), 1, "{text}");
        assert_eq!(text.matches("planned").count(), 1, "{text}");
        let original = "Staff feedback on the phone version was overwhelmingly positive. For this reason, I suggest that we revisit the decision before the next renewal, provided that shift swaps have been released by then. Until that condition is met, switching would create more work than it saves.";
        let rewrite = "Staff love the phone version. We can check again before renewal if swaps ship; till then, switching takes more work than it saves.";
        let (text, _) = guard_and_settle(original, rewrite);
        assert_eq!(text.matches("renewal").count(), 1, "{text}");
        assert_eq!(text.matches("work than it saves").count(), 1, "{text}");
    }

    #[test]
    fn a_put_back_replaces_its_reworded_twin() {
        let original = "The book fair takes place from 12 to 15 November. All tables must be fully set up by 9:30 on the first day, as the doors open shortly afterwards. Please note that tables may not be packed away before 16:00 on the last day. Electricity is included, but extension leads are not supplied. If you have any questions regarding access, please contact Hana on 555 0163.";
        let rewrite = "Book fair Nov 12-15. Tables up by 9:30 day one, doors soon after, and pack them away after 16:00 last day. Power's on; bring cords. Access questions? Call Hana, 555 0163.";
        let (text, _) = guard_and_settle(original, rewrite);
        assert_eq!(text.matches("9:30").count(), 1, "{text}");
        assert_eq!(text.matches("16:00").count(), 1, "{text}");
        let cords = text.matches("cords").count() + text.matches("leads").count();
        assert_eq!(cords, 1, "{text}");
        assert!(text.contains("555 0163"), "{text}");
    }

    #[test]
    fn a_put_back_at_the_end_does_not_repeat_the_last_sentence() {
        let original = "The total cost is estimated at $190, and a deposit of 20% is payable before we order the parts. Should you decide to cancel after the parts have been ordered, a cancellation fee of $35 will apply. The work is expected to take five working days, although delivery delays may occur. Please let us know by Friday whether you would like to proceed.";
        let rewrite = "It's about $190, 20% down before we order parts. Cancel after that and it's $35. 5 workdays, maybe more if shipping crawls; tell us by Friday.";
        let (text, warnings) = guard_and_settle(original, rewrite);
        for (a, b) in [("five working", "5 workdays"), ("tell us", "let us know")] {
            let n = text.matches(a).count() + text.matches(b).count();
            assert_eq!(n, 1, "{a}: {text} {warnings:?}");
        }
        assert_eq!(text.matches("Friday").count(), 1, "{text}");
        assert!(text.contains("$35"), "{text}");
        // A deadline without its request is no answer to "let us know by".
        let vague = rewrite.replace("tell us by Friday", "Friday call");
        let (text, _) = guard_and_settle(original, &vague);
        assert!(text.contains("Please let us know by Friday"), "{text}");
        assert_eq!(text.matches("Friday").count(), 1, "{text}");
    }

    #[test]
    fn a_request_for_an_answer_needs_more_than_its_deadline() {
        let original = "Parts take five days. Please let us know by Friday whether to go on.";
        let gone = |t: &str| {
            guard_issues(original, t)
                .iter()
                .any(|i| i.contains("request for an answer"))
        };
        assert!(gone("Parts take five days; Friday call."));
        assert!(!gone(
            "Parts take five days; tell us by Friday if it's a go."
        ));
        assert!(!gone("Parts take five days; go on? Yes or no by Friday."));
        assert!(!gone("Parts take five days; call Hana by Friday to go on."));
    }

    #[test]
    fn a_plan_without_a_date_is_not_a_pledge() {
        assert!(!is_filler(
            "The supplier says this is planned, but it has not committed to a release date."
        ));
        assert!(is_filler("We are committed to excellent service."));
        let original = "The new system does not currently support shift swaps, which are essential for the way we run evenings. The supplier has indicated that this feature is planned, but it has not committed to a release date.";
        let kept = "No shift swaps either, which we need for evenings; the supplier says it's planned, no date.";
        assert!(guard(original, kept).0.contains("planned, no date"));
        let lost = "No shift swaps either, which we need for evenings.";
        let (text, _) = guard(original, lost);
        assert!(text.contains("not committed to a release date"), "{text}");
    }

    #[test]
    fn something_to_look_forward_to_is_no_courtesy() {
        let o = "Small gardens suit busy people because they offer a quiet corner without filling every weekend. A few pots by the door can brighten a grey morning, draw in bees and leave you a harvest to await. Better still, you finish before weeding turns into drudgery or the tools become a burden.";
        let t = "Small plots suit busy people because they give you a quiet corner without filling every weekend, and a few pots by the door can cheer up a grey morning, bring in bees and give you something to look forward to. You get done before weeding gets dull or the tools weigh you down.";
        let (out, warnings) = guard(o, t);
        assert_eq!(out, t, "{warnings:?}");
        // A limit that is gone does come back.
        let (out, _) = guard(o, &t.replace("before weeding gets dull or", "when"));
        assert!(out.contains("before weeding turns"), "{out}");
    }

    #[test]
    fn names_in_the_greeting_and_sign_off_come_back_once() {
        let original = "Hi Priya,\n\nThe chairs are delayed until 12 June.\n\nKind regards,\nTomas";
        assert_eq!(
            keep_names(original, "Chairs are late, now 12 June."),
            "Hi Priya,\n\nChairs are late, now 12 June.\n\nTomas"
        );
        let whole = "Hi Priya,\n\nChairs are late, now 12 June.\n\nTomas";
        assert_eq!(keep_names(original, whole), whole);
        let inline = "Hey Maya, could I borrow your tent? I'll bring it back clean. Thanks, Leo.";
        assert_eq!(
            keep_names(
                inline,
                "Hey Maya, can I borrow your tent? You get it back clean"
            ),
            "Hey Maya, can I borrow your tent? You get it back clean. Leo"
        );
        let signed = "Maya, it's Leo, can I borrow your tent?";
        assert_eq!(keep_names(inline, signed), signed);
        assert_eq!(
            keep_names("It works. Thanks, team.", "It works"),
            "It works"
        );
        let nobody = "Hi team,\n\nThe chairs are delayed.\n\nKind regards,\nThe Office Team";
        let short = "Chairs are late.\n\nThe Office Team";
        assert_eq!(keep_names(nobody, short), short);
    }
}
