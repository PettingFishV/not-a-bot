//! Structural minimality for `fix` hops: the model proposes span edits and
//! this module decides which to apply, so a repair cannot quietly turn into
//! copying the original back.

use crate::core::claims::breaks_sentence;
use crate::core::drift::{drift_count, is_ai_word};
use crate::core::facts::FUNCTION_WORDS;
use crate::core::types::{EditKind, HopEdit};
use serde::Deserialize;
use std::collections::HashSet;

/// Largest total rise in content-word overlap with the original that the
/// non-fact edits of one fix hop may cause together.
pub const MAX_STYLE_OVERLAP_RISE: f64 = 0.10;

/// Words that pinpoint edits may bring back from the original, as a share of
/// the rewrite's word count.
pub const MAX_PINPOINT_SHARE: f64 = 0.30;

/// Words an edit may bring in while it takes out a made-up number.
const MAX_CORRECTION_WORDS: usize = 6;

#[derive(Debug, Deserialize)]
struct RawEdit {
    from: String,
    to: String,
    #[serde(default)]
    why: String,
    /// `register` marks a voice repair, `term` a changed term, form or condition put
    /// back; anything else is a meaning repair.
    #[serde(default)]
    kind: String,
}

/// The edit objects in `raw` that parse on their own, the first one per `from`.
fn readable_edits(raw: &str) -> Vec<RawEdit> {
    let mut found: Vec<RawEdit> = Vec::new();
    let mut next = 0;
    for (at, _) in raw.match_indices('{') {
        if at < next {
            continue;
        }
        let mut stream = serde_json::Deserializer::from_str(&raw[at..]).into_iter::<RawEdit>();
        if let Some(Ok(edit)) = stream.next() {
            next = at + stream.byte_offset();
            if found.iter().all(|f| f.from != edit.from) {
                found.push(edit);
            }
        }
    }
    found
}

/// Edits from model output: tolerates a code fence or prose around the
/// outermost `[...]`, and takes the edits that parse when the array as a whole
/// does not. `Err` carries the reason the output is unusable.
pub fn parse_edits(raw: &str) -> Result<Vec<HopEdit>, String> {
    let whole: Result<Vec<RawEdit>, String> = match (raw.find('['), raw.rfind(']')) {
        (Some(start), Some(end)) if start < end => {
            serde_json::from_str(&raw[start..=end]).map_err(|e| format!("bad edit JSON: {e}"))
        }
        _ => Err("no JSON array in output".into()),
    };
    let edits = whole.or_else(|e| match readable_edits(raw) {
        found if found.is_empty() => Err(e),
        found => Ok(found),
    })?;
    Ok(edits
        .into_iter()
        .map(|e| HopEdit {
            from: e.from,
            to: e.to,
            why: e.why,
            kind: match e.kind.to_lowercase().as_str() {
                "register" => EditKind::Register,
                "term" => EditKind::Term,
                _ => EditKind::Meaning,
            },
            applied: false,
            reason: None,
        })
        .collect())
}

/// Apply edits in two passes, each in text order (position in `text`); the
/// result lists edits in text order. An edit is skipped, with `reason`, when
/// its `from` is empty, unchanged, not exactly once in the current text,
/// longer than max(40 chars, 25% of the text), or when `to` exceeds 3x `from`
/// + 80 chars.
///
/// 1. Fact edits (applying one shrinks [`drift_count`] against `original`: lost
///    facts, flipped negations, changed hedges and the like)
///    always apply and spend no budget. So does a short edit that takes out a
///    number `original` does not have.
/// 2. The rest share one budget: content-word overlap with `original` may
///    rise at most [`MAX_STYLE_OVERLAP_RISE`] above the text after pass 1, so
///    many small edits cannot together copy the original back.
///    Pinpoint `term` edits (see [`pinpoint_words`]) are exempt up to
///    [`MAX_PINPOINT_SHARE`] of the text's words.
/// 3. Register edits (`kind: register`, restoring voice markers) get the same
///    budget again, counted from the text after pass 2, and are skipped when
///    they would lose a fact.
pub fn apply_edits(text: &str, original: &str, edits: Vec<HopEdit>) -> (String, Vec<HopEdit>) {
    let max_from = 40.max(text.chars().count() / 4);
    let mut ordered: Vec<(usize, HopEdit)> = edits
        .into_iter()
        .map(|e| whole_word(text, e))
        .map(|e| (text.find(&e.from).unwrap_or(usize::MAX), e))
        .collect();
    ordered.sort_by_key(|(pos, _)| *pos);
    let mut edits: Vec<HopEdit> = ordered.into_iter().map(|(_, e)| e).collect();

    for edit in &mut edits {
        let from_len = edit.from.chars().count();
        edit.applied = false;
        if !matches!(edit.kind, EditKind::Register | EditKind::Term) {
            edit.kind = EditKind::Meaning;
        }
        edit.reason = if edit.from.is_empty() {
            Some("empty from".to_string())
        } else if edit.from == edit.to {
            Some("no change".into())
        } else if from_len > max_from {
            Some(format!("from longer than {max_from} chars"))
        } else if edit.to.chars().count() > 3 * from_len + 80 {
            Some("to too long for from".into())
        } else if adds_note(edit, original) {
            Some("bracketed note".into())
        } else {
            None
        };
    }
    // The single replacement of `from`, or why there is none.
    let replace = |current: &str, edit: &HopEdit| match current.matches(edit.from.as_str()).count()
    {
        0 => Err("from not found"),
        1 if breaks_sentence(current, &edit.from, &edit.to) => Err("breaks the sentence"),
        1 => Ok(replace_once(current, edit, &[original, text])),
        _ => Err("from not unique"),
    };

    let mut current = text.to_string();
    let mut missing = drift_count(original, &current);
    for edit in edits
        .iter_mut()
        .filter(|e| e.reason.is_none() && e.kind != EditKind::Register)
    {
        if let Ok(candidate) = replace(&current, edit) {
            let left = drift_count(original, &candidate);
            let restores = left < missing && added_words(edit).len() <= 2 + 2 * (missing - left);
            let corrects = left <= missing
                && added_words(edit).len() <= MAX_CORRECTION_WORDS
                && (drops_new_number(edit, original) || names_role(edit, &current, original));
            if (restores || corrects) && !adds_ai_wording(edit) {
                missing = left;
                current = candidate;
                edit.kind = EditKind::Fact;
                edit.applied = true;
            }
        }
    }

    let mut baseline = overlap(&current, original);
    let max_pinpoint = (MAX_PINPOINT_SHARE * current.split_whitespace().count() as f64) as usize;
    let mut pinpointed = 0;
    for edit in edits
        .iter_mut()
        .filter(|e| e.reason.is_none() && !e.applied && e.kind != EditKind::Register)
    {
        if adds_ai_wording(edit) {
            edit.reason = Some("adds AI wording".into());
            continue;
        }
        match replace(&current, edit) {
            Err(reason) => edit.reason = Some(reason.into()),
            Ok(candidate) => {
                let pin = (edit.kind == EditKind::Term)
                    .then(|| pinpoint_words(edit, original))
                    .flatten();
                if pin.is_some_and(|n| pinpointed + n <= max_pinpoint) {
                    pinpointed += pin.unwrap_or(0);
                    current = candidate;
                    baseline = overlap(&current, original);
                    edit.applied = true;
                } else if overlap(&candidate, original) - baseline > MAX_STYLE_OVERLAP_RISE {
                    edit.reason = Some("copies the original back".into());
                } else {
                    current = candidate;
                    edit.applied = true;
                }
            }
        }
    }

    // Register edits bring voice markers back, so they must not starve the
    // meaning edits above: own budget, and never at the cost of a fact.
    let baseline = overlap(&current, original);
    let mut missing = drift_count(original, &current);
    for edit in edits
        .iter_mut()
        .filter(|e| e.reason.is_none() && e.kind == EditKind::Register)
    {
        match replace(&current, edit) {
            Err(reason) => edit.reason = Some(reason.into()),
            Ok(candidate) => {
                let left = drift_count(original, &candidate);
                if left > missing {
                    edit.reason = Some("drops a fact".into());
                } else if adds_ai_wording(edit) {
                    edit.reason = Some("adds AI wording".into());
                } else if overlap(&candidate, original) - baseline > MAX_STYLE_OVERLAP_RISE {
                    edit.reason = Some("copies the original back".into());
                } else {
                    missing = left;
                    current = candidate;
                    edit.applied = true;
                }
            }
        }
    }
    (current, edits)
}

/// A short `from` such as "4" also sits inside "14". When it stands alone in
/// one place only, take the characters around it into the edit, so that place
/// is the match.
fn whole_word(text: &str, mut edit: HopEdit) -> HopEdit {
    let word = |c: char| c.is_alphanumeric();
    if !(edit.from.starts_with(word) && edit.from.ends_with(word) && edit.to.starts_with(word))
        || text.matches(edit.from.as_str()).count() < 2
    {
        return edit;
    }
    // "4" is not alone in "4.5" either.
    let joined = |c: Option<char>, beyond: Option<char>| {
        c.is_some_and(|c| {
            word(c) || (".,:-'".contains(c) && beyond.is_some_and(|b| b.is_alphanumeric()))
        })
    };
    let mut alone = text.match_indices(edit.from.as_str()).filter(|(at, from)| {
        let mut before = text[..*at].chars().rev();
        let mut after = text[at + from.len()..].chars();
        !joined(before.next(), before.next()) && !joined(after.next(), after.next())
    });
    let (Some((at, from)), None) = (alone.next(), alone.next()) else {
        return edit;
    };
    let before = text[..at].chars().next_back().map(String::from);
    let after = text[at + from.len()..].chars().next().map(String::from);
    let (before, after) = (before.unwrap_or_default(), after.unwrap_or_default());
    for (before, after) in [(before.as_str(), ""), (before.as_str(), after.as_str())] {
        let wide = format!("{before}{from}{after}");
        if text.matches(wide.as_str()).count() == 1 {
            edit.to = format!("{before}{}{after}", edit.to);
            edit.from = wide;
            break;
        }
    }
    edit
}

/// Apply the edits of the hop that answers the drift guard: whole rewritten
/// sentences. One is taken when it leaves no more disagreements with
/// `original` than before and does not paste the original sentence.
pub fn apply_sentences(
    text: &str,
    original: &str,
    mut edits: Vec<HopEdit>,
) -> (String, Vec<HopEdit>) {
    let mut current = text.to_string();
    for edit in &mut edits {
        let pasted = edit.to.split_whitespace().count() >= 8 && original.contains(edit.to.trim());
        let reason = match current.matches(edit.from.as_str()).count() {
            _ if edit.from.trim().is_empty() => Some("empty from"),
            _ if edit.to.trim().is_empty() => Some("empty to"),
            _ if edit.from == edit.to => Some("no change"),
            0 => Some("from not found"),
            1 if pasted => Some("copies the original back"),
            1 if adds_ai_wording(edit) => Some("adds AI wording"),
            1 if breaks_sentence(&current, &edit.from, &edit.to) => Some("breaks the sentence"),
            1 => {
                let candidate = replace_once(&current, edit, &[original, text]);
                if drift_count(original, &candidate) > drift_count(original, &current) {
                    Some("moves away from the original")
                } else {
                    current = candidate;
                    None
                }
            }
            _ => Some("from not unique"),
        };
        edit.applied = reason.is_none();
        edit.reason = reason.map(String::from);
    }
    (current, edits)
}

/// Replace the single `from` with `to`. When that turns a sentence end into a
/// non-terminal ending, lowercase the next word's capital unless it is a
/// proper noun, acronym or "I" (judged against `sources`).
fn replace_once(current: &str, edit: &HopEdit, sources: &[&str]) -> String {
    // "May 14" to "May 14," in front of a full stop would leave ",.".
    let next = current
        .find(edit.from.as_str())
        .and_then(|at| current[at + edit.from.len()..].chars().next());
    let doubled = |c: char| ",;:.".contains(c) && next.is_some_and(|n| ",;:.!?".contains(n));
    let to = match edit.to.chars().last() {
        Some(c) if doubled(c) && !edit.to.ends_with("..") => &edit.to[..edit.to.len() - 1],
        _ => edit.to.as_str(),
    };
    // "and check" to ". Verify" takes the space and comma in front with it.
    let gap = match current.find(edit.from.as_str()) {
        Some(at) if to.starts_with([',', ';', ':', '.', '!', '?']) => {
            let before = &current[..at];
            &before[before.trim_end_matches([' ', ',']).len()..]
        }
        // A cut in front of a space or a stop takes the space before it along.
        Some(at)
            if to.is_empty()
                && current[..at].ends_with(' ')
                && next.is_none_or(|n| " \n,;:.!?".contains(n)) =>
        {
            " "
        }
        _ => "",
    };
    let edit = &HopEdit {
        from: format!("{gap}{}", edit.from),
        to: to.to_string(),
        ..edit.clone()
    };
    let out = current.replacen(edit.from.as_str(), &edit.to, 1);
    let terminal =
        |s: &str, set: &str| s.trim_end().chars().last().is_some_and(|c| set.contains(c));
    if !terminal(&edit.from, ".!?") || terminal(&edit.to, ".!?…\"')") {
        return out;
    }
    let Some(at) = current.find(edit.from.as_str()) else {
        return out;
    };
    let tail_at = at + edit.to.len();
    let tail = &out[tail_at..];
    let skipped = tail.len() - tail.trim_start().len();
    let word_at = tail_at + skipped;
    let word: String = out[word_at..]
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '\'')
        .collect();
    let mut chars = word.chars();
    let (Some(first), true) = (chars.next(), skipped > 0) else {
        return out;
    };
    let caps = word.chars().filter(|c| c.is_uppercase()).count();
    let keep = !first.is_uppercase()
        || word == "I"
        || word.starts_with("I'")
        || caps >= 2
        || sources.iter().any(|s| capitalised_mid_sentence(s, &word));
    if keep {
        return out;
    }
    let lower: String = first.to_lowercase().collect();
    format!(
        "{}{}{}",
        &out[..word_at],
        lower,
        &out[word_at + first.len_utf8()..]
    )
}

/// True when `word` appears capitalised somewhere other than a sentence start.
fn capitalised_mid_sentence(text: &str, word: &str) -> bool {
    let mut prev: Option<&str> = None;
    for tok in text.split_whitespace() {
        let bare = tok.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'');
        if bare == word && prev.is_some_and(|p| !p.ends_with(['.', '!', '?'])) {
            return true;
        }
        prev = Some(tok);
    }
    false
}

/// Lowercase content words in `to` that `from` lacks.
fn added_words(edit: &HopEdit) -> Vec<String> {
    let words = |s: &str| -> Vec<String> {
        s.split(|c: char| !c.is_alphanumeric() && c != '\'')
            .filter(|w| w.chars().count() > 1)
            .map(str::to_lowercase)
            .filter(|w| !FUNCTION_WORDS.contains(&w.as_str()))
            .collect()
    };
    let from = words(&edit.from);
    words(&edit.to)
        .into_iter()
        .filter(|w| !from.contains(w))
        .collect()
}

/// The edit bolts on a wordy "(must move)" instead of rewording. A number in
/// brackets, or brackets the original has, stay.
fn adds_note(edit: &HopEdit, original: &str) -> bool {
    edit.to.split('(').skip(1).any(|rest| {
        let note = format!("({}", rest.split_inclusive(')').next().unwrap_or(rest));
        !note.contains(|c: char| c.is_ascii_digit())
            && !edit.from.contains(&note)
            && !original.contains(&note)
    })
}

/// The edit takes out a number, in digits or words, that `original` lacks: a
/// made-up "2-minute chat". Swapping it for another new number does not count.
fn drops_new_number(edit: &HopEdit, original: &str) -> bool {
    const WORDS: [&str; 11] = [
        "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve",
    ];
    let numbers = |s: &str| -> Vec<String> {
        s.split(|c: char| !c.is_alphanumeric())
            .filter_map(|w| {
                let w = w.to_lowercase();
                if let Some(i) = WORDS.iter().position(|n| *n == w) {
                    return Some((i + 2).to_string());
                }
                let digits: String = w.chars().take_while(char::is_ascii_digit).collect();
                (!digits.is_empty()).then_some(digits)
            })
            .collect()
    };
    let known = numbers(original);
    let new = |s: &str| numbers(s).iter().filter(|n| !known.contains(n)).count();
    new(&edit.to) < new(&edit.from)
}

/// The edit puts the word `original` has in front of a name back in front of
/// it: "manager Nora Whitby" to "plumber Nora Whitby".
fn names_role(edit: &HopEdit, current: &str, original: &str) -> bool {
    let word = |s: &str| s.len() > 3 && s.chars().all(|c| c.is_ascii_lowercase());
    let name_after = |text: &str, role: &str| -> Option<String> {
        let at = text.find(&format!("{role} "))?;
        let next = text[at + role.len() + 1..].split_whitespace().next()?;
        let name = next.trim_matches(|c: char| !c.is_alphanumeric());
        name.starts_with(char::is_uppercase).then(|| name.into())
    };
    word(&edit.from)
        && word(&edit.to)
        && name_after(current, &edit.from)
            .is_some_and(|n| name_after(original, &edit.to) == Some(n))
}

/// True when the edit brings in lint-list or filler vocabulary.
fn adds_ai_wording(edit: &HopEdit) -> bool {
    added_words(edit).iter().any(|w| is_ai_word(w))
}

/// Words an edit brings back, when it is a pinpoint repair: `from` of at most
/// 3 words, `to` of at most 4, and every word `to` adds appears in `original`
/// (a changed term put back). `None` for any other edit.
fn pinpoint_words(edit: &HopEdit, original: &str) -> Option<usize> {
    let norm = |s: &str| -> Vec<String> {
        s.split_whitespace()
            .map(|w| {
                w.trim_matches(|c: char| !c.is_alphanumeric())
                    .to_lowercase()
            })
            .filter(|w| !w.is_empty())
            .collect()
    };
    let (from, to) = (norm(&edit.from), norm(&edit.to));
    if from.len() > 3 || to.len() > 4 {
        return None;
    }
    let known = norm(original);
    let added: Vec<_> = to.iter().filter(|w| !from.contains(w)).collect();
    (!added.is_empty() && added.iter().all(|w| known.contains(w))).then_some(added.len())
}

/// Jaccard similarity of lowercase content words (function words dropped).
pub fn overlap(a: &str, b: &str) -> f64 {
    let words = |s: &str| -> HashSet<String> {
        s.split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.chars().count() > 1)
            .map(str::to_lowercase)
            .filter(|w| !FUNCTION_WORDS.contains(&w.as_str()))
            .collect()
    };
    let (a, b) = (words(a), words(b));
    let union = a.union(&b).count();
    if union == 0 {
        return 0.0;
    }
    a.intersection(&b).count() as f64 / union as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::facts::missing_facts;

    const ORIGINAL: &str = "This update is not just a bug fix, it's a fundamental shift. \
        Aroha needs approval from Tom by Friday for NZD 18,900, before the board meets. \
        The team ships after approval.";
    const REWRITE: &str = "This release reshapes how the product works at a basic level. \
        Aloha needs Tom's sign-off by Friday for NZD 18,000. \
        The team will ship once that lands.";

    #[test]
    fn edits_adding_ai_wording_or_bloat_are_rejected() {
        let original = "We are delighted to confirm Aroha pays NZD 18,900.";
        let rewrite = "Aroha pays.";
        let (text, edits) = apply_edits(
            rewrite,
            original,
            vec![edit(
                "Aroha pays.",
                "We are delighted to confirm Aroha pays NZD 18,900.",
            )],
        );
        assert_eq!(text, rewrite);
        assert_eq!(edits[0].reason.as_deref(), Some("adds AI wording"));
        let (text, _) = apply_edits(rewrite, original, vec![edit("pays.", "pays NZD 18,900.")]);
        assert_eq!(text, "Aroha pays NZD 18,900.");
    }

    fn edit(from: &str, to: &str) -> HopEdit {
        HopEdit {
            from: from.into(),
            to: to.into(),
            why: "test".into(),
            kind: EditKind::Meaning,
            applied: false,
            reason: None,
        }
    }

    #[test]
    fn exact_single_matches_apply_left_to_right() {
        let (text, edits) = apply_edits(
            REWRITE,
            ORIGINAL,
            vec![edit("18,000", "18,900"), edit("Aloha", "Aroha")],
        );
        assert!(text.contains("Aroha needs Tom's sign-off by Friday for NZD 18,900."));
        assert!(text.starts_with("This release reshapes"));
        assert_eq!(edits[0].from, "Aloha", "ordered by position");
        assert!(edits.iter().all(|e| e.applied && e.reason.is_none()));
    }

    #[test]
    fn an_edit_that_opens_with_a_mark_leaves_no_space_before_it() {
        let edit = edit("and check", ". Verify");
        assert_eq!(
            replace_once("Log in and check the settings.", &edit, &[]),
            "Log in. Verify the settings."
        );
        assert_eq!(
            replace_once("Log in, and check the settings.", &edit, &[]),
            "Log in. Verify the settings."
        );
    }

    #[test]
    fn a_number_inside_a_longer_one_does_not_block_its_edit() {
        let original = "The 14-lane rollout cut average waits from 9 to 4 minutes on 3 June.";
        let rewrite = "They put in 14 lanes on June 3, and the wait went from 9 to 4.";
        let (text, edits) = apply_edits(rewrite, original, vec![edit("4", "4 minutes")]);
        assert_eq!(
            text,
            "They put in 14 lanes on June 3, and the wait went from 9 to 4 minutes."
        );
        assert!(edits[0].applied);
        // Two places where it stands alone stay ambiguous.
        let twice = "Lane 4 opens at 4, not 14.";
        let (text, edits) = apply_edits(twice, original, vec![edit("4", "4 minutes")]);
        assert_eq!(text, twice);
        assert_eq!(edits[0].reason.as_deref(), Some("from not unique"));
    }

    #[test]
    fn duplicate_or_missing_matches_are_skipped() {
        let (text, edits) =
            apply_edits(REWRITE, ORIGINAL, vec![edit("s", "z"), edit("Bob", "Tom")]);
        assert_eq!(text, REWRITE);
        assert_eq!(edits[0].reason.as_deref(), Some("from not unique"));
        assert_eq!(edits[1].reason.as_deref(), Some("from not found"));
    }

    #[test]
    fn oversize_edits_are_rejected() {
        let sentence = "This release reshapes how the product works at a basic level.";
        let (text, edits) = apply_edits(REWRITE, ORIGINAL, vec![edit(sentence, "x")]);
        assert_eq!(text, REWRITE);
        assert!(edits[0]
            .reason
            .as_deref()
            .unwrap()
            .starts_with("from longer than"));

        let long = "y".repeat(200);
        let (_, edits) = apply_edits(REWRITE, ORIGINAL, vec![edit("basic", &long)]);
        assert_eq!(edits[0].reason.as_deref(), Some("to too long for from"));
    }

    #[test]
    fn the_word_before_a_name_is_a_fact() {
        let original = "If the pump stops, phone plumber Nora Whitby.";
        let rewrite = "Pump stopped? Ring manager Nora Whitby.";
        let (text, edits) = apply_edits(rewrite, original, vec![edit("manager", "plumber")]);
        assert_eq!(text, "Pump stopped? Ring plumber Nora Whitby.");
        assert_eq!(edits[0].kind, EditKind::Fact);
    }

    #[test]
    fn a_cut_leaves_one_space() {
        let original = "The bucket holds two scoops and 5kg of dry sand.";
        let rewrite = "The bucket takes two scoops of wet sand and 5kg dry.";
        let (text, _) = apply_edits(rewrite, original, vec![edit("of wet sand", "")]);
        assert_eq!(text, "The bucket takes two scoops and 5kg dry.");
    }

    #[test]
    fn copy_back_is_rejected() {
        let original = "Aroha pays. The fundamental shift happened.";
        let rewrite = "Aroha pays. The big change.";
        let (text, edits) = apply_edits(
            rewrite,
            original,
            vec![edit("big change", "fundamental shift happened")],
        );
        assert_eq!(text, rewrite);
        assert_eq!(edits[0].reason.as_deref(), Some("copies the original back"));
    }

    // Each style edit below lifts overlap by about 0.04: two fit the 0.10
    // budget, a third does not. Under a per-edit rule all of them would pass.
    const WORDS: &str = "we ship alpha bravo charlie delta echo foxtrot golf hotel india juliet kilo lima for Aroha.";
    const COLOURS: &str =
        "we ship red orange yellow green blue indigo violet black white grey brown pink for Aloha.";

    fn case_fix(text: &str, from: &str, to: &str) -> String {
        let edit = HopEdit {
            from: from.into(),
            to: to.into(),
            kind: EditKind::Meaning,
            why: String::new(),
            applied: false,
            reason: None,
        };
        let (out, edits) = apply_edits(text, text, vec![edit]);
        assert!(edits[0].applied, "{:?}", edits[0].reason);
        out
    }

    #[test]
    fn wordy_notes_in_brackets_are_not_bolted_on() {
        let original = "Every guest is required to sign in by 9 (front desk). Call 555 0100.";
        let refused = |from: &str, to: &str| {
            let text = "Sign in by 9. Give us a call.";
            let (_, edits) = apply_edits(text, original, vec![edit(from, to)]);
            edits[0].reason.as_deref() == Some("bracketed note")
        };
        assert!(refused("by 9", "by 9 (required)"));
        assert!(!refused("by 9", "by 9 (front desk)"));
        assert!(!refused("a call", "a call (555 0100)"));
    }

    #[test]
    fn a_replacement_never_doubles_the_punctuation_after_it() {
        let text = "Bring the ladder back on 6 March. Olga needs it for the roof, and soon.";
        for (from, to, want) in [
            ("6 March", "6 March,", "on 6 March. Olga"),
            ("the roof", "the barn roof.", "the barn roof, and soon."),
            ("and soon", "and soon;", "roof, and soon."),
        ] {
            let out = case_fix(text, from, to);
            assert!(out.contains(want), "{out}");
        }
    }

    #[test]
    fn lowercases_next_word_when_sentence_end_becomes_comma() {
        let text =
            "No worries, asking was the right call. It always runs off the site's business hours.";
        assert_eq!(
            case_fix(
                text,
                "No worries, asking was the right call.",
                "No worries, thanks for checking. Yep,"
            ),
            "No worries, thanks for checking. Yep, it always runs off the site's business hours."
        );
    }

    #[test]
    fn keeps_proper_noun_and_acronym_after_comma_join() {
        assert_eq!(
            case_fix(
                "It was fine. Dana left early, ask Dana.",
                "It was fine.",
                "It was fine,"
            ),
            "It was fine, Dana left early, ask Dana."
        );
        assert_eq!(
            case_fix(
                "It was fine. API calls failed.",
                "It was fine.",
                "It was fine,"
            ),
            "It was fine, API calls failed."
        );
    }

    fn applied(edits: &[HopEdit]) -> Vec<(&str, bool, EditKind)> {
        edits
            .iter()
            .map(|e| (e.from.as_str(), e.applied, e.kind))
            .collect()
    }

    #[test]
    fn whole_sentence_edits_must_help_and_read_well() {
        let o = "I have decided not to renew the van lease when it ends on 30 April. \
                 The old racks can be sold or donated.";
        let t = "The van's too dear now. We'll sell or donate the old racks.";
        let (out, edits) = apply_sentences(
            t,
            o,
            vec![
                edit(
                    "The van's too dear now.",
                    "I'm not renewing the van lease after 30 April. It's too dear now.",
                ),
                edit("We'll sell", "The old racks can be sold"),
                edit("Nothing here", "Something"),
            ],
        );
        assert_eq!(
            out,
            "I'm not renewing the van lease after 30 April. It's too dear now. We'll sell or donate the old racks."
        );
        assert_eq!(edits[1].reason.as_deref(), Some("breaks the sentence"));
        assert_eq!(edits[2].reason.as_deref(), Some("from not found"));
        let (out, edits) = apply_sentences(
            t,
            o,
            vec![edit(
                "The van's too dear now.",
                "I have decided not to renew the van lease when it ends on 30 April.",
            )],
        );
        assert_eq!((out.as_str(), edits[0].applied), (t, false));
    }

    #[test]
    fn style_edits_share_one_cumulative_budget() {
        let (text, edits) = apply_edits(
            COLOURS,
            WORDS,
            vec![
                edit("red", "alpha"),
                edit("orange", "bravo"),
                edit("yellow", "charlie"),
                edit("green", "delta"),
            ],
        );
        use EditKind::Meaning as M;
        assert_eq!(
            applied(&edits),
            vec![
                ("red", true, M),
                ("orange", true, M),
                ("yellow", false, M),
                ("green", false, M)
            ]
        );
        assert_eq!(edits[2].reason.as_deref(), Some("copies the original back"));
        assert!(text.contains("alpha bravo yellow green"));
    }

    #[test]
    fn fact_edit_applies_after_style_edits_used_the_budget() {
        let (text, edits) = apply_edits(
            COLOURS,
            WORDS,
            vec![
                edit("red", "alpha"),
                edit("orange", "bravo"),
                edit("yellow", "charlie"),
                edit("Aloha", "Aroha"),
            ],
        );
        use EditKind::{Fact as F, Meaning as M};
        assert_eq!(
            applied(&edits),
            vec![
                ("red", true, M),
                ("orange", true, M),
                ("yellow", false, M),
                ("Aloha", true, F)
            ]
        );
        assert!(text.ends_with("for Aroha."));
        assert!(missing_facts(WORDS, &text).is_empty());
    }

    #[test]
    fn an_edit_that_drops_a_made_up_number_spends_no_budget() {
        let original = format!("{WORDS} The spontaneous talks over 3 days were nice.");
        let rewrite = format!("{COLOURS} The 2-minute talks over three days were nice.");
        let (text, edits) = apply_edits(
            &rewrite,
            &original,
            vec![
                edit("red", "alpha"),
                edit("orange", "bravo"),
                edit("yellow", "charlie"),
                edit("green", "delta"),
                edit("2-minute", "spontaneous"),
            ],
        );
        assert_eq!((edits[4].applied, edits[4].kind), (true, EditKind::Fact));
        assert!(text.contains("The spontaneous talks over three days"));
        let phrase = edit("A two-minute chat", "The occasional spontaneous exchange");
        let (text, _) = apply_edits(
            "A two-minute chat was nice.",
            "The occasional spontaneous exchange was a nice perk.",
            vec![phrase],
        );
        assert_eq!(text, "The occasional spontaneous exchange was nice.");
        let known = edit("three", "several");
        assert!(!drops_new_number(&known, &original));
        assert!(!drops_new_number(&edit("2-minute", "5-minute"), &original));
    }

    #[test]
    fn fact_edit_goes_first_whatever_the_json_order() {
        let original = "Aroha signs off alpha bravo charlie delta echo foxtrot golf hotel india juliet kilo lima.";
        let rewrite = "Aloha signs off red orange yellow green blue indigo violet black white grey brown pink.";
        let (text, edits) = apply_edits(
            rewrite,
            original,
            vec![
                edit("yellow", "charlie"),
                edit("orange", "bravo"),
                edit("red", "alpha"),
                edit("Aloha", "Aroha"),
            ],
        );
        let order: Vec<_> = edits.iter().map(|e| e.from.as_str()).collect();
        assert_eq!(order, vec!["Aloha", "red", "orange", "yellow"]);
        assert_eq!(edits[0].kind, EditKind::Fact);
        assert!(edits[0].applied);
        assert!(edits[1].applied && edits[2].applied && !edits[3].applied);
        assert!(text.starts_with("Aroha signs off alpha bravo yellow"));
    }

    #[test]
    fn clause_insertion_is_accepted() {
        let (text, edits) = apply_edits(
            REWRITE,
            ORIGINAL,
            vec![edit("18,000", "18,000, before the board meets")],
        );
        assert!(edits[0].applied, "{:?}", edits[0].reason);
        assert!(text.contains("NZD 18,000, before the board meets."));
    }

    fn register_edit(from: &str, to: &str) -> HopEdit {
        HopEdit {
            kind: EditKind::Register,
            ..edit(from, to)
        }
    }

    #[test]
    fn register_kind_is_parsed_and_defaults_to_meaning() {
        let raw = r#"[{"from": "Hey", "to": "hey", "kind": "register"},
            {"from": "Aloha", "to": "Aroha", "kind": "meaning"}, {"from": "a", "to": "b"}]"#;
        let kinds: Vec<_> = parse_edits(raw).unwrap().iter().map(|e| e.kind).collect();
        assert_eq!(
            kinds,
            vec![EditKind::Register, EditKind::Meaning, EditKind::Meaning]
        );
    }

    #[test]
    fn register_edits_have_their_own_budget_and_keep_their_kind() {
        let original = "hey, we ship alpha bravo charlie delta echo foxtrot golf hotel india juliet kilo lima for Aroha";
        let rewrite = "Hey, we ship red orange yellow green blue indigo violet black white grey brown pink for Aroha.";
        let (text, edits) = apply_edits(
            rewrite,
            original,
            vec![
                edit("red", "alpha"),
                edit("orange", "bravo"),
                edit("yellow", "charlie"),
                register_edit("Hey,", "hey,"),
                register_edit("Aroha.", "Aroha"),
            ],
        );
        // The third style edit is over budget, the register edits are not.
        let got: Vec<_> = edits
            .iter()
            .map(|e| (e.from.as_str(), e.applied, e.kind))
            .collect();
        use EditKind::{Meaning as M, Register as R};
        assert_eq!(
            got,
            vec![
                ("Hey,", true, R),
                ("red", true, M),
                ("orange", true, M),
                ("yellow", false, M),
                ("Aroha.", true, R)
            ]
        );
        assert!(text.starts_with("hey, we ship alpha bravo yellow"));
        assert!(text.ends_with("for Aroha"));
    }

    #[test]
    fn register_edit_that_drops_a_fact_is_skipped() {
        let original = "hey, pay NZD 18,900 to Aroha";
        let rewrite = "Hey, pay NZD 18,900 to Aroha.";
        let (text, edits) = apply_edits(
            rewrite,
            original,
            vec![
                register_edit("NZD 18,900", "money"),
                register_edit("Hey", "hey"),
            ],
        );
        assert_eq!(text, "hey, pay NZD 18,900 to Aroha.");
        assert_eq!(edits[0].reason.as_deref(), None);
        assert_eq!(edits[1].reason.as_deref(), Some("drops a fact"));
    }

    fn term_edit(from: &str, to: &str) -> HopEdit {
        HopEdit {
            kind: EditKind::Term,
            ..edit(from, to)
        }
    }

    #[test]
    fn small_term_edits_skip_the_budget_but_untagged_ones_do_not() {
        let original = "we ship alpha bravo charlie delta echo foxtrot golf hotel india juliet kilo lima after 6 attempts";
        let rewrite = "we ship red orange yellow green blue indigo violet black white grey brown pink after 6 retries";
        let (text, edits) = apply_edits(
            rewrite,
            original,
            vec![
                edit("red", "alpha"),
                edit("orange", "bravo"),
                edit("yellow", "charlie"),
                term_edit("retries", "attempts"),
            ],
        );
        let got: Vec<_> = edits.iter().map(|e| (e.from.as_str(), e.applied)).collect();
        assert_eq!(
            got,
            vec![
                ("red", true),
                ("orange", true),
                ("yellow", false),
                ("retries", true)
            ]
        );
        assert!(text.ends_with("6 attempts"));
        assert_eq!(edits[3].kind, EditKind::Term);
        // The same edit untagged shares the exhausted budget.
        let (_, edits) = apply_edits(
            rewrite,
            original,
            vec![
                edit("red", "alpha"),
                edit("orange", "bravo"),
                edit("yellow", "charlie"),
                edit("retries", "attempts"),
            ],
        );
        assert!(!edits[2].applied && !edits[3].applied);
    }

    #[test]
    fn term_edits_that_bring_in_words_not_in_the_original_use_the_budget() {
        let original = "we ship alpha bravo charlie delta echo foxtrot golf hotel india juliet kilo lima after 6 attempts";
        assert_eq!(
            pinpoint_words(&term_edit("retries", "tries"), original),
            None
        );
        assert_eq!(
            pinpoint_words(&term_edit("retries", "attempts"), original),
            Some(1)
        );
        assert_eq!(
            pinpoint_words(&term_edit("a b c d", "attempts"), original),
            None,
            "from of four words"
        );
    }

    #[test]
    fn restoring_a_flipped_negation_is_a_free_fact_style_edit() {
        let original = "Do not push the change before the window opens on Wednesday";
        let rewrite = "Push the change once the window opens on Wednesday";
        let (text, edits) = apply_edits(
            rewrite,
            original,
            vec![edit(
                "Push the change once",
                "Do not push the change before",
            )],
        );
        assert!(edits[0].applied, "{:?}", edits[0].reason);
        assert_eq!(edits[0].kind, EditKind::Fact);
        assert!(text.starts_with("Do not push the change before the window"));
    }

    #[test]
    fn one_broken_edit_does_not_cost_the_others() {
        let from = |raw: &str| -> Vec<String> {
            parse_edits(raw)
                .unwrap()
                .into_iter()
                .map(|e| e.from)
                .collect()
        };
        let broken = r#"[{"from": "9 to 4", "to": "9 to 4 minutes"}, {"from": "a", "to" "b"}, {"from": "c", "to": "d"}]"#;
        assert_eq!(from(broken), ["9 to 4", "c"]);
        let twice = "[{\"from\": \"a\", \"to\": \"b\"}]\n[{\"from\": \"a\", \"to\": \"b\"}, {\"from\": \"c\", \"to\": \"d\"}]";
        assert_eq!(from(twice), ["a", "c"]);
    }

    #[test]
    fn parsing_is_lenient_but_never_falls_back_to_text() {
        let fenced = "```json\n[{\"from\": \"Aloha\", \"to\": \"Aroha\", \"why\": \"name\"}]\n```";
        let edits = parse_edits(fenced).unwrap();
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].to, "Aroha");
        assert!(parse_edits("[]").unwrap().is_empty());
        assert!(parse_edits("Here is the fixed text.").is_err());
        assert!(parse_edits("[not json]").is_err());
    }
}
