//! Direct speech: find quotations, keep them verbatim through a rewrite.
//!
//! Rewording inside quotation marks misquotes a person. A quotation counts as
//! direct speech when it is long enough to be someone's sentence
//! ([`MIN_WORDS`] words, [`MIN_CJK`] CJK characters), or when it is shorter,
//! ends in sentence punctuation and a speech verb stands next to it. Scare
//! quotes, UI labels and short quoted terms stay free to change.

use crate::core::facts::FUNCTION_WORDS;
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::HashSet;
use std::ops::Range;

const MIN_WORDS: usize = 5;
const MIN_CJK: usize = 10;
/// Bytes around a short quotation searched for a speech verb.
const ATTRIBUTION_WINDOW: usize = 40;
/// Content-word similarity above which a changed quotation is taken for the
/// original one when their number differs.
const MIN_MATCH: f64 = 0.2;

static SPEECH: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"(?i)\b(?:sa(?:id|ys?)|told|tells|wrote|writes|replied|asked|asks|added|adds|explain(?:s|ed)|according to)\b|\u{8bf4}|\u{8868}\u{793a}|\u{79f0}|\u{95ee}\u{9053}|\u{56de}\u{7b54}|\u{5199}\u{9053}",
    )
    .expect("speech verbs")
});
/// The line a mail client puts above the mail it quotes.
static ATTRIBUTION: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^(?:on\b.*\bwrote|.*\u{5199}\u{9053})\s*[:\u{ff1a}]$").expect("attribution")
});
static CODE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?s)```.*?```|`[^`\n]+`").expect("code"));

/// Byte ranges of the text between quotation marks, any length, in order.
pub(crate) fn quoted(text: &str) -> Vec<Range<usize>> {
    let code: Vec<Range<usize>> = CODE.find_iter(text).map(|m| m.range()).collect();
    let mut out = Vec::new();
    // Closing mark and content start of the open quotation.
    let mut open: Option<(char, usize)> = None;
    let mut prev: Option<char> = None;
    for (i, c) in text.char_indices() {
        let next = text[i + c.len_utf8()..].chars().next();
        let before = prev;
        prev = Some(c);
        if code.iter().any(|r| r.contains(&i)) {
            continue;
        }
        if let Some((close, start)) = open {
            // A mark left open must not pair with one in the next paragraph.
            if c == '\n' && next == Some('\n') {
                open = None;
            } else if c == close && (c != '"' || before.is_some_and(|p| !p.is_whitespace())) {
                out.push(start..i);
                open = None;
            }
            continue;
        }
        let close = match c {
            '\u{201c}' => '\u{201d}',
            '\u{300c}' => '\u{300d}',
            '\u{300e}' => '\u{300f}',
            // A straight mark after a letter or digit is an inch sign or a stray close.
            '"' if before.is_none_or(|p| !p.is_alphanumeric() || is_cjk(p))
                && next.is_some_and(|n| !n.is_whitespace()) =>
            {
                '"'
            }
            _ => continue,
        };
        open = Some((close, i + c.len_utf8()));
    }
    out
}

fn is_cjk(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}')
}

fn is_speech(text: &str, range: &Range<usize>) -> bool {
    let inner = &text[range.clone()];
    let cjk = inner.chars().filter(|c| is_cjk(*c)).count();
    let words = inner
        .split_whitespace()
        .filter(|w| w.chars().any(|c| c.is_alphabetic() && !is_cjk(c)))
        .count();
    if words >= MIN_WORDS || cjk >= MIN_CJK {
        return true;
    }
    let sentence = inner.trim_end().ends_with([
        '.', ',', '!', '?', '\u{3002}', '\u{ff0c}', '\u{ff01}', '\u{ff1f}',
    ]);
    if !sentence || (words < 2 && cjk < 2) {
        return false;
    }
    let mut from = range.start.saturating_sub(ATTRIBUTION_WINDOW);
    while !text.is_char_boundary(from) {
        from += 1;
    }
    let mut to = (range.end + ATTRIBUTION_WINDOW).min(text.len());
    while !text.is_char_boundary(to) {
        to -= 1;
    }
    SPEECH.is_match(&text[from..range.start]) || SPEECH.is_match(&text[range.end..to])
}

fn speech(text: &str) -> Vec<Range<usize>> {
    quoted(text)
        .into_iter()
        .filter(|r| is_speech(text, r))
        .collect()
}

/// Direct quotations of `text` without their marks, in order.
pub fn direct_quotes(text: &str) -> Vec<String> {
    speech(text)
        .into_iter()
        .map(|r| text[r].to_string())
        .collect()
}

/// Same words and punctuation; typographic quote style, line wraps and the
/// comma or full stop before the closing mark do not count.
fn normal(quote: &str) -> String {
    let plain = quote
        .replace(['\u{2018}', '\u{2019}'], "'")
        .replace(['\u{201c}', '\u{201d}'], "\"");
    let joined = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    joined
        .trim_end_matches(['.', ',', '\u{3002}', '\u{ff0c}'])
        .to_string()
}

/// Whether `text` still quotes `quote`: its words inside quotation marks, or
/// in one quotation together with others.
fn still_quoted(quote: &str, text: &str) -> bool {
    let want = normal(quote);
    quoted(text)
        .into_iter()
        .any(|r| normal(&text[r]).contains(&want))
}

/// Direct quotations of `source` that `text` no longer has verbatim.
pub fn altered(source: &str, text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for q in direct_quotes(source) {
        if !still_quoted(&q, text) && !out.contains(&q) {
            out.push(q);
        }
    }
    out
}

/// Content words; Han and kana count one character at a time.
fn terms(text: &str) -> HashSet<String> {
    let mut out: HashSet<String> = text
        .split(|c: char| !c.is_alphanumeric() || is_cjk(c))
        .filter(|w| w.chars().count() > 1)
        .map(str::to_lowercase)
        .filter(|w| !FUNCTION_WORDS.contains(&w.as_str()))
        .collect();
    out.extend(text.chars().filter(|c| is_cjk(*c)).map(String::from));
    out
}

fn similarity(a: &str, b: &str) -> f64 {
    let (a, b) = (terms(a), terms(b));
    let union = a.union(&b).count();
    if union == 0 {
        return 0.0;
    }
    a.intersection(&b).count() as f64 / union as f64
}

/// Put the original wording back into quotations of `text` that changed.
/// Returns the text and the quotations no counterpart was found for.
///
/// Quotations pair up in order when both sides have the same number of them,
/// otherwise by shared content words.
pub fn restore(source: &str, text: &str) -> (String, Vec<String>) {
    let lost = altered(source, text);
    if lost.is_empty() {
        return (text.to_string(), Vec::new());
    }
    let originals = direct_quotes(source);
    // Rewrite quotations that are not themselves in the source (a kept quote,
    // term or scare quote is no candidate).
    let free: Vec<Range<usize>> = quoted(text)
        .into_iter()
        .filter(|r| {
            let inner = normal(&text[r.clone()]);
            !inner.is_empty()
                && !quoted(source)
                    .iter()
                    .any(|s| normal(&source[s.clone()]) == inner)
        })
        .collect();
    let mut pairs: Vec<(Range<usize>, String)> = Vec::new();
    let mut unmatched = Vec::new();
    let in_order = free.len() == lost.len() && speech(text).len() == originals.len();
    let mut used = vec![false; free.len()];
    for (n, quote) in lost.into_iter().enumerate() {
        let best = if in_order {
            Some(n)
        } else {
            (0..free.len())
                .filter(|&i| !used[i])
                .map(|i| (i, similarity(&quote, &text[free[i].clone()])))
                .filter(|(_, s)| *s >= MIN_MATCH)
                .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
                .map(|(i, _)| i)
        };
        match best {
            Some(i) => {
                used[i] = true;
                pairs.push((free[i].clone(), quote));
            }
            None => unmatched.push(quote),
        }
    }
    pairs.sort_by_key(|(r, _)| r.start);
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for (range, quote) in pairs {
        out.push_str(&text[last..range.start]);
        out.push_str(&with_ending_of(&quote, &text[range.clone()]));
        last = range.end;
    }
    out.push_str(&text[last..]);
    (out, unmatched)
}

/// `quote` with the comma or full stop its place in the rewrite needs: an
/// attribution that moved behind the quotation turns "." into ",".
fn with_ending_of(quote: &str, replaced: &str) -> String {
    let soft = ['.', ','];
    match (quote.chars().last(), replaced.trim_end().chars().last()) {
        (Some(a), Some(b)) if soft.contains(&a) && soft.contains(&b) => {
            format!("{}{b}", &quote[..quote.len() - 1])
        }
        _ => quote.to_string(),
    }
}

/// Runs of lines quoted with `>`, with the "On ... wrote:" line above one, as
/// byte ranges in order. Lines inside code are no quotation.
fn quote_blocks(text: &str) -> Vec<Range<usize>> {
    let code: Vec<Range<usize>> = CODE.find_iter(text).map(|m| m.range()).collect();
    let mut out: Vec<Range<usize>> = Vec::new();
    // Start and content of the last line with text on it.
    let mut above: Option<(usize, &str)> = None;
    let mut open = false;
    let mut at = 0;
    for raw in text.split_inclusive('\n') {
        let line = raw.trim();
        let quoted = line.starts_with('>') && !code.iter().any(|r| r.contains(&at));
        let end = at + raw.trim_end().len();
        if quoted {
            match out.last_mut() {
                Some(last) if open => last.end = end,
                _ => {
                    let start = above
                        .filter(|(_, l)| ATTRIBUTION.is_match(l))
                        .map_or(at, |(start, _)| start);
                    out.push(start..end);
                }
            }
        }
        open = quoted;
        if !line.is_empty() {
            above = Some((at, line));
        }
        at += raw.len();
    }
    out
}

/// A text that ends in a quoted block, split before it: the older mail below
/// a reply is somebody else's text and stays out of the rewrite.
pub(crate) fn split_tail(text: &str) -> Option<(&str, &str)> {
    let last = quote_blocks(text).pop()?;
    let head = text[..last.start].trim_end();
    (text[last.end..].trim().is_empty() && !head.is_empty())
        .then(|| (head, &text[head.len()..]))
}

/// Put the quoted blocks of `source` back as they were. A block the rewrite
/// lost goes back above the paragraph it stood above.
pub(crate) fn restore_blocks(source: &str, text: &str) -> String {
    let want = quote_blocks(source);
    if want.is_empty() {
        return text.to_string();
    }
    let have = quote_blocks(text);
    if have.len() == want.len() {
        let mut out = String::with_capacity(text.len());
        let mut last = 0;
        for (h, w) in have.into_iter().zip(want) {
            out.push_str(&text[last..h.start]);
            out.push_str(&source[w]);
            last = h.end;
        }
        out.push_str(&text[last..]);
        return out;
    }
    // Take what is left of them out, then insert each at its old place.
    let mut rest = String::new();
    let mut last = 0;
    for h in have {
        rest.push_str(&text[last..h.start]);
        last = h.end;
    }
    rest.push_str(&text[last..]);
    let mut paragraphs: Vec<String> = paragraphs(&rest).map(String::from).collect();
    for (n, w) in want.into_iter().enumerate() {
        let place = (paragraphs_before(source, w.start) + n).min(paragraphs.len());
        paragraphs.insert(place, source[w].to_string());
    }
    paragraphs.join("\n\n")
}

fn paragraphs(text: &str) -> impl Iterator<Item = &str> {
    text.split("\n\n")
        .map(|p| p.trim_matches('\n'))
        .filter(|p| !p.trim().is_empty())
}

/// Paragraphs above `at` that are no quoted block.
fn paragraphs_before(source: &str, at: usize) -> usize {
    paragraphs(&source[..at])
        .filter(|p| quote_blocks(p).is_empty())
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_older_mail_below_a_reply_is_split_off() {
        let old = "On Mon, 9 Sep 2024, 08:30, Ivan <i@example.com> wrote:\n> Hi Bea,\n>\n> Page 3 shows an old date.\n";
        let mail = format!("Hi Ivan,\n\nIt is fixed now.\n\nBea\n\n{old}");
        let (head, tail) = split_tail(&mail).expect("tail");
        assert_eq!(head, "Hi Ivan,\n\nIt is fixed now.\n\nBea");
        assert_eq!(tail, format!("\n\n{old}"));
        // A reply below the quotation, a quotation alone, code: nothing to split.
        assert!(split_tail("> Is it done?\n\nYes, since Monday.").is_none());
        assert!(split_tail("> Is it done?").is_none());
        assert!(split_tail("Run this:\n```\n> x\n```").is_none());
    }

    #[test]
    fn quoted_lines_come_back_as_they_were() {
        let src = "Dear Ms H,\n\n> Keep that gate locked at night.\n\nIt stood open twice.";
        let kept = "Ms H:\n\n> Lock that gate every night\n\nIt was open twice";
        assert_eq!(
            restore_blocks(src, kept),
            "Ms H:\n\n> Keep that gate locked at night.\n\nIt was open twice"
        );
        let lost = "Ms H:\n\nIt was open twice";
        assert_eq!(
            restore_blocks(src, lost),
            "Ms H:\n\n> Keep that gate locked at night.\n\nIt was open twice"
        );
        assert_eq!(restore_blocks("No quote here.", lost), lost);
    }

    #[test]
    fn long_quotes_are_speech_and_short_terms_are_not() {
        let t = "The \"smart\" plan has a \"Save draft\" button. \"We built it to make farming simple,\" says Ana.";
        assert_eq!(direct_quotes(t), ["We built it to make farming simple,"]);
        // American punctuation inside a scare quote is no sentence.
        assert!(direct_quotes("Their \"smart home,\" as sold, failed.").is_empty());
        // Short, but attributed.
        assert_eq!(direct_quotes("\"No comment,\" said Ana."), ["No comment,"]);
    }

    #[test]
    fn curly_and_chinese_marks_are_read() {
        assert_eq!(
            direct_quotes("Ana: \u{201c}It\u{2019}s the best tool we have.\u{201d}"),
            ["It\u{2019}s the best tool we have."]
        );
        let zh = "\u{5f20}\u{4f1f}\u{8bf4}\u{ff1a}\u{201c}\u{6211}\u{4eec}\u{7528}\u{4e86}\u{4e09}\u{5929}\u{624d}\u{67e5}\u{5230}\u{539f}\u{56e0}\u{3002}\u{201d}\u{8fd9}\u{4e2a}\u{201c}\u{5e73}\u{53f0}\u{201d}\u{5f88}\u{6162}";
        assert_eq!(direct_quotes(zh).len(), 1, "{:?}", direct_quotes(zh));
    }

    #[test]
    fn inches_code_and_open_marks_do_not_pair_up() {
        assert!(direct_quotes("A 5\" pipe and a 6\" pipe run under the old road.").is_empty());
        assert!(direct_quotes("Run `echo \"one two three four five six\"` now.").is_empty());
        assert!(
            direct_quotes("He wrote \"half a line\n\nand another \" para here is long").is_empty()
        );
    }

    #[test]
    fn a_reworded_quote_is_put_back_in_place() {
        let src = "\"We built CropSense to make farming simple for everyone,\" says Aroha. \"Our goal is to help growers reach their potential.\"";
        let out = "\"We made CropSense so farming is easy,\" says Aroha. \"We want growers to get everything out of it.\"";
        let (fixed, lost) = restore(src, out);
        assert_eq!(fixed, src);
        assert!(lost.is_empty());
        assert!(altered(src, &fixed).is_empty());
    }

    #[test]
    fn pairing_by_words_when_the_counts_differ() {
        let src = "\"The lock timed out during the migration,\" says Tom. \"Nobody on the team noticed until Monday morning.\"";
        let out = "Tom says \"nobody on the team spotted it until Monday.\"";
        let (fixed, lost) = restore(src, out);
        assert_eq!(
            fixed,
            "Tom says \"Nobody on the team noticed until Monday morning.\""
        );
        assert_eq!(lost, ["The lock timed out during the migration,"]);
    }

    #[test]
    fn scare_quotes_are_left_alone_and_untouched_quotes_stay() {
        let src = "\"We ship it on Friday if tests pass,\" says Tom. The \"big\" release waits.";
        let kept = "Tom says \"We ship it on Friday if tests pass.\" The \"large\" release waits.";
        assert_eq!(restore(src, kept), (kept.to_string(), vec![]));
    }

    #[test]
    fn a_quote_turned_into_reported_speech_is_reported() {
        let src = "\"We ship it on Friday if tests pass,\" says Tom.";
        let (text, lost) = restore(src, "Tom says it ships on Friday if tests pass.");
        assert_eq!(text, "Tom says it ships on Friday if tests pass.");
        assert_eq!(lost.len(), 1);
    }
}
