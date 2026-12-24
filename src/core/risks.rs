//! Risks a tight rewrite drops or turns into a certainty ("may be lost",
//! "may be interrupted"), and a walking distance tied to the wrong place.

use crate::core::drift::{sentences, stem};
use crate::core::facts::FUNCTION_WORDS;
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::HashSet;

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("risks pattern")
}

/// Participles of one harm, and the words that say it in plainer English. "It
/// may go" says "lost"; "if it goes south" does not.
const HARMS: &[(&str, &str)] = &[
    (
        "lost",
        r"los(?:e|es|t|ing|s)\b|gone\b|go(?:es)?\s*(?:[.,;!?)]|$)|wip(?:e|ing)|vanish|disappear|delet|eras",
    ),
    (
        "deleted|erased|wiped|removed|discarded|cleared",
        r"delet|eras|wip(?:e|ing)|remov|gone\b|clear|los(?:e|t)\b|thr(?:ow|ew)|tak(?:e|en)\b|tow|haul|bin(?:ned)?\b|toss",
    ),
    (
        "interrupted|disrupted|disconnected|dropped",
        r"interrupt|disrupt|cut|stop|drop|die|fail|br(?:ea|o)k|kill|disconnect|kick|crash|halt|end early",
    ),
    (
        "towed|clamped|impounded",
        r"tow|clamp|impound|tak(?:e|en)\b|haul|remov",
    ),
    (
        "cancelled|canceled|postponed",
        r"cancel|call(?:ed)?\b|off\b|scrap|postpon|drop|push|mov(?:e|ed)\b|not (?:go|run|happen)",
    ),
    (
        "delayed",
        r"delay|late|slow|long|h[eo]ld|behind|wait|push|slip",
    ),
    (
        "damaged|spoiled|ruined",
        r"damag|spoil|br(?:ea|o)k|ruin|wreck|harm|hurt|go off",
    ),
];

static RISK: Lazy<Regex> = Lazy::new(|| {
    let all: Vec<&str> = HARMS.iter().map(|(p, _)| *p).collect();
    re(&format!(
        r"(?i)\b(may|might|could) (?:also |then |still )?(?:be|get) (?:\w+ly )?({})\b",
        all.join("|")
    ))
});
static BREAK: Lazy<Regex> = Lazy::new(|| {
    re(
        r"[.!?;,:]\s+(?:(?:or|and|but|so|as|because|since)\s)?|\n|\s(?:or|and|but|so|as|because|since|though|although|if|when)\s",
    )
});

fn plainer(participle: &str) -> &'static str {
    let p = participle.to_lowercase();
    HARMS
        .iter()
        .find(|(words, _)| words.split('|').any(|w| w == p))
        .map_or("", |(_, said)| *said)
}

fn keys(text: &str) -> HashSet<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 2 || w.chars().any(|c| c.is_ascii_digit()))
        .filter(|w| !FUNCTION_WORDS.contains(w))
        .map(stem)
        .collect()
}

/// "They may be interrupted" must not come back as "they'll cut out".
fn keep_unsure(original: &str, text: &str) -> String {
    const SURE: &str =
        r"(['\x{2019}]ll|\bwill)( (?:also |just |then |all |probably )?(?:be |get )?)";
    let mut out = text.to_string();
    for c in RISK.captures_iter(original) {
        let said = plainer(&c[2]);
        let sure = re(&format!(r"(?i){SURE}(?:{said})"));
        if sure.is_match(original) {
            continue;
        }
        let Some(hit) = sure.captures(&out) else {
            continue;
        };
        let m = hit.get(1).expect("modal");
        // "We'll stop the job" is a plan of the writer.
        static WRITER: Lazy<Regex> = Lazy::new(|| re(r"(?i)\b(?:i|we)\s*$"));
        if WRITER.is_match(&out[..m.start()]) || hit[2].contains("probably") {
            continue;
        }
        let gap = if m.as_str().starts_with(['\'', '\u{2019}']) {
            " "
        } else {
            ""
        };
        let new = format!("{gap}{}", c[1].to_lowercase());
        out.replace_range(m.range(), &new);
    }
    out
}

struct Risk<'a> {
    /// The sentence it stands in.
    sentence: &'a str,
    clause: &'a str,
    said: &'static str,
    /// The clause reads as a sentence of its own.
    alone: bool,
}

fn risks(original: &str) -> Vec<Risk<'_>> {
    static VAGUE: Lazy<Regex> = Lazy::new(|| {
        re(
            r"(?i)^(?:they|it|you|we|i|he|she|this|that|these|those|which|who|there|otherwise|else|may|might|could|be|get)\b",
        )
    });
    static ON_TERMS: Lazy<Regex> =
        Lazy::new(|| re(r"(?i)\b(?:if|unless|when|otherwise|without|until|before|after|during)\b"));
    let mut out = Vec::new();
    for s in sentences(original) {
        for c in RISK.captures_iter(s) {
            let m = c.get(0).expect("match");
            let start = BREAK
                .find_iter(s)
                .take_while(|b| b.end() <= m.start())
                .last()
                .map_or(0, |b| b.end());
            let end = BREAK
                .find_at(s, m.end())
                .map_or(s.trim_end().len(), |b| b.start())
                .max(m.end());
            let clause = s[start..end].trim().trim_end_matches(['.', '!', '?']);
            let closes = s[start + clause.len()..]
                .trim_start()
                .chars()
                .next()
                .is_none_or(|c| ".!?;".contains(c));
            out.push(Risk {
                sentence: s,
                clause,
                said: plainer(&c[2]),
                alone: closes
                    && !VAGUE.is_match(clause)
                    && !ON_TERMS.is_match(s)
                    && clause.split_whitespace().count() <= 9,
            });
        }
    }
    out
}

fn told(r: &Risk, text: &str) -> bool {
    re(&format!(r"(?i)\b(?:{})", r.said)).is_match(text)
}

/// "Save your stuff" does not say that unsaved work may be lost: a short risk
/// the rewrite never names goes back as its own sentence.
pub fn keep_risks(original: &str, text: &str) -> String {
    let mut out = right_place(original, &keep_unsure(original, text));
    for r in risks(original) {
        if !r.alone || told(&r, &out) {
            continue;
        }
        let own = keys(r.sentence);
        let near = sentences(&out)
            .into_iter()
            .map(|t| (keys(t).intersection(&own).count(), t))
            .rev()
            .max_by_key(|(n, _)| *n)
            .filter(|(n, _)| *n > 0);
        let Some(at) = near.and_then(|(_, t)| Some(out.find(t)? + t.trim_end().len())) else {
            continue;
        };
        let mut c = r.clause.chars();
        let first = c
            .next()
            .map_or(String::new(), |f| f.to_uppercase().collect());
        let stop = if out[..at].ends_with(['.', '!', '?']) {
            ""
        } else {
            "."
        };
        out.insert_str(at, &format!("{stop} {first}{}.", c.as_str()));
    }
    out
}

/// Whether `original` says that `place` is itself some way off ("the school,
/// which is a five-minute walk away").
fn is_away(original: &str, place: &str) -> bool {
    static AWAY: Lazy<Regex> = Lazy::new(|| {
        re(
            r"(?i)\b(?:min(?:ute)?s?|hours?|miles?|km|kilomet(?:re|er)s?|met(?:re|er)s?|blocks?)[- ]?(?:walk|drive|ride|stroll|bus ride)? away(?: from)?",
        )
    });
    let place = place.to_lowercase();
    sentences(original).iter().any(|s| {
        AWAY.find(s).is_some_and(|m| {
            !m.as_str().to_lowercase().ends_with("from")
                && s[..m.start()].to_lowercase().contains(&place)
        })
    })
}

/// "Work runs 3 to 5 June, a 5-minute walk from the school" as "Work runs 3 to
/// 5 June. The school is a 5-minute walk away".
fn right_place(original: &str, text: &str) -> String {
    static TAIL: Lazy<Regex> = Lazy::new(|| {
        re(
            r"(?i)(?:,\s+|\s*[\u{2013}\u{2014}]\s*)((?:about |around |roughly )?an? [\w-]+(?: minute)?[- ](?:walk|drive|ride|stroll)) from (the|our|your) ([a-z]+)([^,.!?;\n]*)",
        )
    });
    TAIL.replace_all(text, |c: &regex::Captures| {
        if !is_away(original, &c[3]) {
            return c[0].to_string();
        }
        let (head, rest) = c[2].split_at(1);
        format!(
            ". {}{rest} {}{} is {} away",
            head.to_uppercase(),
            &c[3],
            c[4].trim_end(),
            &c[1]
        )
    })
    .into_owned()
}

/// Risks `text` never names, and a distance measured from another place.
pub fn lost_risks(original: &str, text: &str) -> Vec<String> {
    let mut out: Vec<String> = risks(original)
        .iter()
        .filter(|r| !told(r, text))
        .map(|r| format!("risk: {:?} is lost", r.clause))
        .collect();
    static FROM: Lazy<Regex> = Lazy::new(|| {
        re(
            r"(?i)\b(?:min(?:ute)?s?|hours?|miles?|km|kilomet(?:re|er)s?|met(?:re|er)s?|blocks?)[- ]?(?:walk|drive|ride|stroll|bus ride|on foot)? (?:away )?from (?:the |our |your )?([a-z]+)",
        )
    });
    for c in FROM.captures_iter(text) {
        if is_away(original, &c[1]) {
            out.push(format!("distance: {:?} is itself that far away", &c[1]));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_risk_the_rewrite_never_names_goes_back() {
        let o = "The lab closes for 2 hours on Monday, and any open samples may be spoiled. Lena has the keys.";
        assert_eq!(
            keep_risks(o, "Lab's shut 2 hours Monday, so put your samples away. Lena has the keys."),
            "Lab's shut 2 hours Monday, so put your samples away. Any open samples may be spoiled. Lena has the keys."
        );
        for t in [
            "Lab's shut 2 hours Monday, open samples might go off. Lena has the keys.",
            "Lab's shut 2 hours Monday and you could ruin open samples. Lena has the keys.",
        ] {
            assert_eq!(keep_risks(o, t), t);
            assert!(lost_risks(o, t).is_empty(), "{t}");
        }
    }

    #[test]
    fn an_idiom_with_go_does_not_name_a_loss() {
        let o = "The form closes at noon, and unsent answers may be lost. If it fails, call Omar.";
        assert_eq!(
            keep_risks(o, "Form closes at noon, so send your answers. If it goes south, call Omar."),
            "Form closes at noon, so send your answers. Unsent answers may be lost. If it goes south, call Omar."
        );
        let t = "Form closes at noon and unsent answers may go. If it goes south, call Omar.";
        assert_eq!(keep_risks(o, t), t);
    }

    #[test]
    fn a_risk_that_needs_its_condition_is_reported() {
        let o = "Bikes must be out of the hall by 6pm, otherwise they may be removed.";
        let t = "Get your bike out of the hall by 6pm.";
        assert_eq!(keep_risks(o, t), t);
        assert_eq!(lost_risks(o, t).len(), 1);
        assert!(lost_risks(o, "Get your bike out by 6pm or we may take it.").is_empty());
    }

    #[test]
    fn a_possible_break_stays_possible() {
        let o = "Please avoid long calls after 5pm, as they may be interrupted.";
        for (t, want) in [
            (
                "Skip long calls after 5pm or they'll drop out.",
                "Skip long calls after 5pm or they may drop out.",
            ),
            (
                "No long calls after 5pm; they will get cut off.",
                "No long calls after 5pm; they may get cut off.",
            ),
            (
                "Skip long calls after 5pm. We'll stop the line then.",
                "Skip long calls after 5pm. We'll stop the line then.",
            ),
        ] {
            assert_eq!(keep_risks(o, t), want);
        }
    }

    #[test]
    fn a_distance_stays_with_its_place() {
        let o = "The clinic has moved for May. You can use the branch on Hill Street, which is about a ten-minute walk away.";
        let bad = "The clinic moved for May, a 10-minute walk from the branch on Hill Street.";
        assert_eq!(lost_risks(o, bad).len(), 1);
        for bad in [bad.to_string(), bad.replace(", a", "\u{2014}a")] {
            assert_eq!(
                keep_risks(o, &bad),
                "The clinic moved for May. The branch on Hill Street is a 10-minute walk away."
            );
        }
        for t in [
            "Clinic's moved for May. Use the Hill Street branch, 10 minutes on foot.",
            "Clinic's moved for May. The Hill Street branch is a 10-minute walk from here.",
        ] {
            assert!(lost_risks(o, t).is_empty(), "{t}");
            assert_eq!(keep_risks(o, t), t);
        }
    }
}
