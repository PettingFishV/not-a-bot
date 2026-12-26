//! Small details a tight rewrite loses: the day beside a time, what an amount
//! is for, a "may", a one-off weekday. Safe cases are repaired in place; the
//! rest are reported to the drift guard.

use crate::core::drift::{sentences, stem};
use once_cell::sync::Lazy;
use regex::{Captures, Regex};
use std::collections::HashSet;

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("details pattern")
}

const MONTH: &str = r"(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)[a-z]*";

static TIME: Lazy<Regex> = Lazy::new(|| {
    re(
        r"(?i)\b(\d{1,2})(?:[:.](\d{2}))? ?(am|pm|a\.m\.|p\.m\.)|\b(\d{1,2}):(\d{2})\b|\b(noon|midday|midnight)\b",
    )
});
static DAY: Lazy<Regex> = Lazy::new(|| {
    re(
        r"(?i)\b(?:(?:on|of) )?(?:the |your |our |its |their |that )?(?:very )?(?:(first|opening|last|final|closing|same|next|following|previous) day|day (before|after))\b",
    )
});
static RANGE: Lazy<Regex> = Lazy::new(|| {
    re(&format!(
        r"\b(?:({MONTH}) )?(\d{{1,2}})(?:st|nd|rd|th)?(?: ({MONTH}))? ?(?:to|and|until|till|through|-|\x{{2013}}) ?(?:({MONTH}) )?(\d{{1,2}})(?:st|nd|rd|th)?(?: ({MONTH}))?\b"
    ))
});
static AMOUNT: Lazy<Regex> =
    Lazy::new(|| re(r"[$\x{20ac}\x{a3}](?:\d[\d,.]*\d|\d)|\b(?:\d[\d.]*\d|\d)(?: ?%| percent\b)"));

/// A clock time in minutes, noon and midnight as 12:00 and 0:00.
fn minutes(c: &Captures) -> Option<u32> {
    if let Some(word) = c.get(6) {
        let night = word.as_str().eq_ignore_ascii_case("midnight");
        return Some(if night { 0 } else { 720 });
    }
    let n = |i: usize| c.get(i).and_then(|m| m.as_str().parse::<u32>().ok());
    if let Some(h) = n(4) {
        return Some(h * 60 + n(5)?);
    }
    let pm = c.get(3)?.as_str().to_lowercase().starts_with('p');
    Some(n(1)? % 12 * 60 + n(2).unwrap_or(0) + if pm { 720 } else { 0 })
}

fn times(text: &str) -> Vec<(std::ops::Range<usize>, u32)> {
    TIME.captures_iter(text)
        .filter_map(|c| Some((c.get(0)?.range(), minutes(&c)?)))
        .collect()
}

/// The first and last day number of the first date range in the text.
fn range_days(text: &str) -> Option<(u32, u32)> {
    RANGE
        .captures_iter(text)
        .find(|c| [1, 3, 4, 6].iter().any(|i| c.get(*i).is_some()))
        .and_then(|c| Some((c[2].parse().ok()?, c[5].parse().ok()?)))
}

struct Anchor {
    /// "first", "last", "same", "before" or "after".
    kind: &'static str,
    /// The words to put back: "on the first day", "the day before".
    phrase: String,
    /// The time it goes with.
    at: Option<u32>,
}

fn kind_of(c: &Captures) -> &'static str {
    let word = c.get(1).or(c.get(2)).map_or("", |m| m.as_str());
    match word.to_lowercase().as_str() {
        "first" | "opening" => "first",
        "last" | "final" | "closing" => "last",
        "same" => "same",
        "before" | "previous" => "before",
        _ => "after",
    }
}

/// Days named by their place ("the first day") beside a time or a date range.
/// `whole` is the text the range may stand in.
fn anchors(original: &str, whole: &str) -> Vec<Anchor> {
    let ranged = range_days(whole).is_some();
    let mut out = Vec::new();
    for s in sentences(original) {
        let clock = times(s);
        for c in DAY.captures_iter(s) {
            let m = c.get(0).expect("match").range();
            let near = clock
                .iter()
                .map(|(r, t)| {
                    let gap = if r.end <= m.start {
                        m.start - r.end
                    } else {
                        r.start.saturating_sub(m.end)
                    };
                    (gap, *t)
                })
                .filter(|(gap, _)| *gap <= 40)
                .min();
            if near.is_none() && !ranged {
                continue;
            }
            let kind = kind_of(&c);
            let words = c[0].to_lowercase();
            let bare = words
                .trim_start_matches("on ")
                .trim_start_matches("of ")
                .to_string();
            let phrase = match (kind, bare.starts_with("the ")) {
                ("before" | "after", _) => bare,
                (_, true) => format!("on {bare}"),
                _ => format!("on the {} day", c.get(1).map_or("first", |m| m.as_str())),
            };
            out.push(Anchor {
                kind,
                phrase,
                at: near.map(|(_, t)| t),
            });
        }
    }
    out
}

/// Whether `text` still names the day, in these words, plainer ones or as a date.
fn names_day(a: &Anchor, text: &str, whole: &str) -> bool {
    let words = match a.kind {
        "first" => r"(?i)\b(?:first|opening) (?:day|morning)\b|\bday (?:one|1)\b",
        "last" => r"(?i)\b(?:last|final|closing) (?:day|morning|evening|night)\b",
        "same" => r"(?i)\bsame[- ]day\b|\bthat (?:very )?day\b|\bon the day\b",
        "before" => {
            r"(?i)\b(?:day|night|evening) before\b|\bprevious (?:day|night|evening)\b|\bday (?:earlier|ahead)\b|\bbefore the day\b"
        }
        _ => {
            r"(?i)\bday (?:after|later)\b|\b(?:next|following) (?:day|morning)\b|\bmorning after\b|\bovernight\b"
        }
    };
    if re(words).is_match(text) {
        return true;
    }
    let Some((from, to)) = range_days(whole) else {
        return false;
    };
    let day = match a.kind {
        "first" => from,
        "last" => to,
        "before" => from.saturating_sub(1),
        "after" => to + 1,
        _ => return false,
    };
    // The range itself does not say which of its days is meant.
    let rest = RANGE.replace_all(text, " ");
    re(&format!(
        r"(?i)\b(?:{MONTH} {day}|(?:the )?{day}(?:st|nd|rd|th)|{day} {MONTH})\b"
    ))
    .is_match(&rest)
}

/// Puts a lost day back beside its time.
fn keep_days(original: &str, text: &str) -> String {
    static THAT: Lazy<Regex> =
        Lazy::new(|| re(r"(?i)^,? (?:on )?(?:that|the|this) (?:same )?day\b"));
    static OPEN: Lazy<Regex> =
        Lazy::new(|| re(r"(?i)^(?:$|[.!?;,)\n]| (?:or|and|so|but|to|if|when|because|sharp)\b)"));
    let mut out = text.to_string();
    let source = times(original);
    for a in anchors(original, original) {
        let Some(at) = a.at else { continue };
        if names_day(&a, &out, original) || source.iter().filter(|(_, t)| *t == at).count() != 1 {
            continue;
        }
        let here: Vec<_> = times(&out).into_iter().filter(|(_, t)| *t == at).collect();
        let [(r, _)] = here.as_slice() else { continue };
        let tail = &out[r.end..];
        let vague = THAT.find(tail).map(|m| m.end());
        if a.kind != "same" && vague.is_some() || OPEN.is_match(tail) {
            let end = r.end + vague.unwrap_or(0);
            out.replace_range(r.end..end, &format!(" {}", a.phrase));
        }
    }
    out
}

/// What an amount can be for: the word, the words that say the same, and the
/// verbs it can stand after ("drop a 30% deposit").
const LABELS: &[(&str, &str, &str, &str)] = &[
    (
        "deposit",
        r"deposits?",
        r"deposit|down payment|\bdown\b|up ?front|in advance",
        "pay|send|drop|leave|give|transfer|need|put down",
    ),
    (
        "discount",
        r"discounts?|discounted",
        r"discount|\boff\b|\bless\b|cheaper|knock|\bsav(?:e|es|ing)|\bcut|reduc|lower",
        "get|gets|give|offer|take",
    ),
    (
        "refund",
        r"refund(?:s|ed)?",
        r"refund|\bback\b|return|reimburs|repa(?:y|id)",
        "get|gets|give|send|receive",
    ),
    (
        "fine",
        r"fined|fines?",
        r"\bfine|penalt|ticket|charge|\bpay|\bowe|\bcosts?\b|hit with|sting",
        "",
    ),
    (
        "penalty",
        r"penalt(?:y|ies)",
        r"\bfine|penalt|charge|\bpay|\bowe|\bcosts?\b|hit with|\blose\b|extra",
        "",
    ),
    (
        "fee",
        r"fees?",
        r"\bfees?\b|charge|\bpa(?:y|id)\b|\bowe|\bcosts?\b|\bbill|hit with|extra|penalt|\bfree\b|\ba (?:year|month|week|night)\b",
        "",
    ),
];

struct Label {
    name: &'static str,
    said: Regex,
    verbs: &'static str,
    amount: String,
    /// "cleaning" in "a cleaning fee of $40".
    sort: Option<String>,
}

fn canonical(amount: &str) -> String {
    amount.replace(" percent", "%").replace(' ', "")
}

/// Amounts of the original with the word saying what they are.
fn labels(original: &str) -> Vec<Label> {
    static CLAUSE: Lazy<Regex> = Lazy::new(|| re(r"[.!?;,:]\s+|\n"));
    let mut out = Vec::new();
    for clause in CLAUSE.split(original) {
        let sums: Vec<_> = AMOUNT.find_iter(clause).collect();
        let [sum] = sums.as_slice() else { continue };
        let amount = canonical(sum.as_str());
        let twice = AMOUNT
            .find_iter(original)
            .filter(|m| canonical(m.as_str()) == amount)
            .count()
            > 1;
        if twice {
            continue;
        }
        let near = LABELS
            .iter()
            .filter_map(|(name, word, said, verbs)| {
                let m = re(&format!(r"(?i)\b(?:{word})\b")).find(clause)?;
                let between = if m.end() <= sum.start() {
                    &clause[m.end()..sum.start()]
                } else {
                    clause.get(sum.end()..m.start())?
                };
                let gap = between.split_whitespace().count();
                // "It is fine to bring $20" names no fine.
                let sure = *name != "fine"
                    || m.as_str().to_lowercase() != "fine"
                    || gap == 0
                    || between.trim_start().starts_with("of");
                (gap <= 5 && sure).then_some((gap, *name, *said, *verbs, m.start()))
            })
            .min_by_key(|x| x.0);
        let Some((_, name, said, verbs, at)) = near else {
            continue;
        };
        let sort = clause[..at]
            .split_whitespace()
            .next_back()
            .filter(|w| w.len() > 4 && w.chars().all(char::is_alphabetic) && w.ends_with("ing"))
            .map(str::to_lowercase);
        out.push(Label {
            name,
            said: re(&format!("(?i){said}")),
            verbs,
            amount,
            sort,
        });
    }
    out
}

/// The sentence of `text` with this amount, when it no longer says what it is.
fn unnamed<'a>(l: &Label, text: &'a str) -> Option<&'a str> {
    let with: Vec<&str> = sentences(text)
        .into_iter()
        .filter(|s| {
            AMOUNT
                .find_iter(s)
                .any(|m| canonical(m.as_str()) == l.amount)
        })
        .collect();
    let first = with.first()?;
    (!with.iter().any(|s| says(l, s))).then_some(first)
}

fn says(l: &Label, sentence: &str) -> bool {
    static LOOSE: Lazy<Regex> = Lazy::new(|| {
        re(r"(?i)(?:\bfor|(?:it|that|there)['\x{2019}]s|\bis)\s+(?:an? )?(?:extra )?$")
    });
    // "It's $40" says enough for a fee.
    l.said.is_match(sentence)
        || l.name == "fee"
            && AMOUNT.find_iter(sentence).any(|m| {
                canonical(m.as_str()) == l.amount && LOOSE.is_match(&sentence[..m.start()])
            })
}

/// "Drop 30% within 7 days" for a deposit is "drop a 30% deposit within 7 days".
fn keep_labels(original: &str, text: &str) -> String {
    static AFTER: Lazy<Regex> = Lazy::new(|| {
        re(r"(?i)^(?:$|[.!?;,)\n]| (?:within|by|in|before|now|to|on|and|or|if|when|today|first)\b)")
    });
    let mut out = text.to_string();
    for l in labels(original) {
        let Some(s) = unnamed(&l, &out) else { continue };
        let Some(start) = out.find(s) else { continue };
        let Some(m) = AMOUNT
            .find_iter(s)
            .find(|m| canonical(m.as_str()) == l.amount)
        else {
            continue;
        };
        let (from, to) = (start + m.start(), start + m.end());
        let tail = &out[to..];
        // "A $40 clean" for a cleaning fee.
        if let Some(sort) = &l.sort {
            let next = tail.trim_start().split(|c: char| !c.is_alphabetic()).next();
            let next = next.unwrap_or("").to_string();
            if next.len() > 3 && stem(&next.to_lowercase()) == stem(sort) {
                let at = to + (tail.len() - tail.trim_start().len());
                let new = format!("{sort} {}", l.name);
                out.replace_range(at..at + next.len(), &new);
                continue;
            }
        }
        if l.verbs.is_empty() || !AFTER.is_match(tail) {
            continue;
        }
        if re(&format!(r"(?i)\b(?:{}) $", l.verbs)).is_match(&out[..from]) {
            let sum = out[from..to].to_string();
            let digits = sum.trim_start_matches(|c: char| !c.is_ascii_digit());
            let whole = digits
                .split(|c: char| !c.is_ascii_digit())
                .next()
                .unwrap_or("");
            let an = digits.starts_with('8') || matches!(whole, "11" | "18");
            let article = if an { "an" } else { "a" };
            out.replace_range(from..to, &format!("{article} {sum} {}", l.name));
        }
    }
    out
}

/// "May incur a fee of $8" must not come back as a sure "it's $8".
fn keep_unsure_amounts(original: &str, text: &str) -> String {
    static MAY: Lazy<Regex> = Lazy::new(|| re(r"\b(may|might) "));
    static UNSURE: Lazy<Regex> = Lazy::new(|| {
        re(r"(?i)\b(?:may|might|could|can|maybe|perhaps|possibly|probably|likely|risk|up to)\b")
    });
    static SURE: Lazy<Regex> = Lazy::new(|| {
        re(
            r"(?i)\b(?:(it|that)(?:['\x{2019}](?:s|ll be)| is| costs| will be| will cost)|(you|they|we)(?:['\x{2019}]ll| will)? (pay|owe))( an?| another| an extra)? $",
        )
    });
    let mut out = text.to_string();
    for s in sentences(original) {
        let Some(may) = MAY.captures(s) else { continue };
        let at = may.get(0).map_or(0, |m| m.end());
        for m in AMOUNT.find_iter(s).filter(|m| m.start() >= at) {
            let amount = canonical(m.as_str());
            let same = |t: &str| {
                AMOUNT
                    .find_iter(t)
                    .filter(|x| canonical(x.as_str()) == amount)
                    .count()
            };
            if same(original) != 1 || same(&out) != 1 {
                continue;
            }
            let Some(here) = AMOUNT
                .find_iter(&out)
                .find(|x| canonical(x.as_str()) == amount)
                .map(|x| x.start())
            else {
                continue;
            };
            let from = out[..here]
                .rfind(['.', '!', '?', '\n', ';'])
                .map_or(0, |i| i + 1);
            if UNSURE.is_match(&out[from..here]) {
                continue;
            }
            let Some(c) = SURE.captures(&out[..here]) else {
                continue;
            };
            let who = c.get(1).or(c.get(2)).map_or("it", |m| m.as_str());
            let verb = c.get(3).map_or("cost", |m| m.as_str());
            let article = c.get(4).map_or("", |m| m.as_str());
            let new = format!("{who} {} {verb}{article} ", &may[1]);
            let range = c.get(0).expect("match").range();
            out.replace_range(range, &new);
        }
    }
    out
}

/// "Tuesday morning" must not come back as "Tuesday mornings", nor "Tuesday" as
/// "every Tuesday".
fn keep_one_off(original: &str, text: &str) -> String {
    static WEEKLY: Lazy<Regex> =
        Lazy::new(|| re(r"(?i)\b(?:every|each|weekly|recurring|regular|always|usually)\b"));
    let mut out = text.to_string();
    for day in [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ] {
        if !original.contains(day)
            || re(&format!(
                r"\b{day}s\b|\b{day} (?:mornings|afternoons|evenings|nights)\b"
            ))
            .is_match(original)
            || sentences(original)
                .iter()
                .any(|s| s.contains(day) && WEEKLY.is_match(s))
        {
            continue;
        }
        let many = re(&format!(
            r"\b(?:([Ee]very|[Ee]ach) )?{day}(s\b|(?: (morning|afternoon|evening|night)(s)?\b)?)( are\b| were\b)?"
        ));
        out = many
            .replace_all(&out, |c: &Captures| {
                let plural = c.get(2).is_some_and(|m| m.as_str() == "s") || c.get(4).is_some();
                if !plural && c.get(1).is_none() {
                    return c[0].to_string();
                }
                let part = c
                    .get(3)
                    .map_or(String::new(), |m| format!(" {}", m.as_str()));
                let verb = match c.get(5).map(|m| m.as_str()) {
                    Some(" are") => " is",
                    Some(_) => " was",
                    None => "",
                };
                format!("{day}{part}{verb}")
            })
            .into_owned();
    }
    out
}

/// Cuts a remark that no reason was given: the rewrite made it from an empty
/// "due to unforeseen circumstances".
fn no_empty_reason(original: &str, text: &str) -> String {
    const WHO: &str = r"(?:they|he|she|we|i|it|nobody|no one)";
    const NOT: &str = r"(?:didn|don|doesn|haven|hasn|won|can|couldn|wouldn|weren|aren|wasn|isn)['\x{2019}]t|(?:did|do|does|have|has|will|could|would|were|are|was|is) not|cannot|never";
    const SAY: &str = r"(?:say|said|saying|give|gave|given|explain|explained|share|shared|state|stated|specify|specified|disclose|disclosed|mention|mentioned|told|tell us|go into)";
    static REMARK: Lazy<Regex> = Lazy::new(|| {
        re(&format!(
            r"(?i)(?:for (?:some |a |any )?reasons? (?:that |which )?(?:(?:{WHO} )?(?:{NOT})(?: been)? {SAY}|{WHO} (?:kept|keeps?) (?:quiet|to \w+))|for (?:unstated|unspecified|unexplained|undisclosed|unnamed|unknown|unclear) reasons|without (?:saying|explaining|giving) (?:why|a reason|any reason)|{WHO} (?:{NOT}) (?:say|explain|tell \w+) why|(?:with )?no reason (?:was |is |has been )?given)"
        ))
    });
    static WITHHELD: Lazy<Regex> = Lazy::new(|| {
        re(r"(?i)\bwhy\b|no reason|not (?:say|give|disclose|share|explain)|unknown|unclear")
    });
    if WITHHELD.is_match(original) {
        return text.to_string();
    }
    let mut out = text.to_string();
    while let Some(m) = REMARK.find(&out) {
        let mark = |c: char| matches!(c, ',' | ';' | '(' | ')' | '-' | '\u{2013}' | '\u{2014}');
        let before = out[..m.start()].trim_end();
        let head = before.trim_end_matches(mark).trim_end();
        let after = out[m.end()..].trim_start();
        let tail = after.trim_start_matches(mark).trim_start();
        let (left, right) = (head.len() < before.len(), tail.len() < after.len());
        let whole = head.is_empty() || head.ends_with(['.', '!', '?', '\n', ':']);
        let new = if whole {
            // The remark was a sentence, or opened one.
            let rest = after.trim_start_matches(['.', '!', '?']).trim_start();
            let rest = rest.trim_start_matches(mark).trim_start();
            let mut c = rest.chars();
            let rest = c.next().map_or(String::new(), |f| {
                f.to_uppercase().collect::<String>() + c.as_str()
            });
            let gap = if head.is_empty() || rest.is_empty() {
                ""
            } else {
                " "
            };
            format!("{head}{gap}{rest}")
        } else if tail.is_empty() || tail.starts_with(['.', '!', '?']) {
            format!("{head}{tail}")
        } else if left && right {
            format!("{head} {tail}")
        } else if left || right {
            format!("{head}, {tail}")
        } else {
            format!("{head} {tail}")
        };
        if new.len() >= out.len() {
            break;
        }
        out = new;
    }
    out
}

/// "Do not eat for 8 hours beforehand" must not come back as "don't eat for 8
/// hours": a bare span that opens or closes on the event says which side.
fn keep_side(original: &str, text: &str) -> String {
    const N: &str = r"(\d+|two|three|four|five|six|seven|eight|nine|ten|twelve)[ -](minute|hour|day|week|month)s?";
    static SIDED: Lazy<Regex> = Lazy::new(|| {
        re(&format!(
            r"(?i)\bfor (?:at least |up to |about )?{N} (before|prior|after)(?:hand|wards?)?\b"
        ))
    });
    static SPAN: Lazy<Regex> = Lazy::new(|| {
        re(&format!(
            r"(?i)\bfor (?:at least |up to |about )?{N}(?P<end>[.,;!?)\n]|\s+(?:and|or|but)\b|$)"
        ))
    });
    static SAID: Lazy<Regex> = Lazy::new(|| {
        re(
            r"(?i)\b(?:before|beforehand|prior|ahead|advance|earlier|after|afterwards?|later|then|leading up|run-up|from)\b",
        )
    });
    let number = |w: &str| {
        const WORDS: [&str; 12] = [
            "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
            "eleven", "twelve",
        ];
        let w = w.to_lowercase();
        WORDS
            .iter()
            .position(|x| *x == w)
            .map_or(w, |i| (i + 1).to_string())
    };
    let same = |a: &Captures, b: &Captures| {
        number(&a[1]) == number(&b[1]) && a[2].eq_ignore_ascii_case(&b[2])
    };
    let mut out = text.to_string();
    for c in SIDED.captures_iter(original) {
        // The same span without a side elsewhere: which one is meant is open.
        if SPAN.captures_iter(original).any(|s| same(&c, &s)) {
            continue;
        }
        let at = {
            let mut spans = SPAN.captures_iter(&out).filter(|s| same(&c, s));
            let (Some(s), None) = (spans.next(), spans.next()) else {
                continue;
            };
            let m = s.get(0).expect("match");
            let around = crate::core::drift::sentences(&out)
                .into_iter()
                .find(|t| t.contains(m.as_str().trim_end()))
                .unwrap_or(&out);
            if SAID.is_match(around) {
                continue;
            }
            s.name("end").expect("end").start()
        };
        let side = if c[3].eq_ignore_ascii_case("after") {
            " after"
        } else {
            " before"
        };
        out.insert_str(at, side);
    }
    out
}

/// Some services mask a phone number or an address in the answer
/// (`[REDACTED_PHONE]`): puts back the one the original holds. With several to
/// choose from the mask stays, and the fact check reports the loss.
pub fn unmask(original: &str, text: &str) -> String {
    static MASK: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"\[[A-Z0-9_ -]*(PHONE|E-?MAIL)[A-Z0-9_ -]*\]").unwrap());
    static PHONE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\+?\(?\b\d[\d ().-]{5,}\d\b").unwrap());
    static MAIL: Lazy<Regex> = Lazy::new(|| Regex::new(r"[\w.+-]+@[\w-]+(?:\.[\w-]+)+").unwrap());
    static DATE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\d{4}-\d\d-\d\d$").unwrap());
    if MASK.is_match(original) {
        return text.to_string();
    }
    let only = |kind: &Regex| {
        let mut all: Vec<&str> = kind
            .find_iter(original)
            .map(|m| m.as_str())
            .filter(|m| !DATE.is_match(m))
            .collect();
        all.sort_unstable();
        all.dedup();
        (all.len() == 1).then(|| all[0].to_string())
    };
    MASK.replace_all(text, |c: &regex::Captures| {
        only(if &c[1] == "PHONE" { &PHONE } else { &MAIL }).unwrap_or_else(|| c[0].to_string())
    })
    .into_owned()
}

/// Drops a template blank the model signed off with: a line that is only
/// "[Clinic Name]" and is not in the original.
pub fn no_blanks(original: &str, text: &str) -> String {
    static BLANK: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?m)^[ \t]*(\[[A-Z][A-Za-z' ]{2,40}\])[ \t]*\r?$").unwrap());
    let mut hit = false;
    let t = BLANK.replace_all(text, |c: &regex::Captures| {
        if original.contains(&c[1]) {
            return c[0].to_string();
        }
        hit = true;
        String::new()
    });
    if !hit || t.trim().is_empty() {
        return text.to_string();
    }
    static GAP: Lazy<Regex> = Lazy::new(|| Regex::new(r"\n(?:[ \t]*\r?\n){2,}").unwrap());
    GAP.replace_all(t.trim(), "\n\n").into_owned()
}

/// "after 3 pm" cut to "after 3" gets its "pm" back, where the bare hour can
/// only be that clock time.
fn keep_half_day(original: &str, text: &str) -> String {
    static BARE: Lazy<Regex> = Lazy::new(|| {
        re(r"(?i)\b(?:after|before|by|at|until|till|from|around|past) (\d{1,2}(?:[:.]\d{2})?)")
    });
    static NEXT: Lazy<Regex> = Lazy::new(|| {
        re(
            r"(?i)^(?:$|[;!?\n]|[.,](?:\s|$)| (?:or|and|on|today|tomorrow|tonight|(?:mon|tues|wednes|thurs|fri|satur|sun)day)\b)",
        )
    });
    let mut out = text.to_string();
    // Hour as written, its half of the day, and the minute it stands for.
    let clock: Vec<(String, String, u32)> = TIME
        .captures_iter(original)
        .filter_map(|c| {
            let hour = match c.get(2) {
                Some(m) => format!("{}:{}", &c[1], m.as_str()),
                None => c.get(1)?.as_str().to_string(),
            };
            Some((hour, c.get(3)?.as_str().to_string(), minutes(&c)?))
        })
        .collect();
    for (hour, half, at) in &clock {
        let both = clock.iter().any(|(h, _, other)| h == hour && other != at);
        if both || times(&out).iter().any(|(_, t)| t == at) {
            continue;
        }
        let bare: Vec<usize> = BARE
            .captures_iter(&out)
            .filter_map(|c| c.get(1))
            .filter(|m| m.as_str().replace('.', ":") == *hour && NEXT.is_match(&out[m.end()..]))
            .map(|m| m.end())
            .collect();
        if let [end] = bare[..] {
            out.insert_str(end, &format!(" {half}"));
        }
    }
    out
}

/// Every repair that needs no model.
pub fn keep_details(original: &str, text: &str) -> String {
    let t = keep_days(original, text);
    let t = keep_labels(original, &t);
    let t = keep_unsure_amounts(original, &t);
    let t = keep_one_off(original, &t);
    let t = no_empty_reason(original, &t);
    let t = keep_side(original, &t);
    let t = keep_half_day(original, &t);
    let t = crate::core::claims::keep_within(original, &t);
    crate::core::risks::keep_risks(original, &t)
}

/// Details of `original` that `text` lost. `whole` is the full original, where
/// the date range may stand.
pub fn lost_details(original: &str, whole: &str, text: &str) -> Vec<String> {
    let whole = if whole.is_empty() { original } else { whole };
    let mut seen = HashSet::new();
    let days = anchors(original, whole)
        .into_iter()
        .filter(|a| !names_day(a, text, whole))
        .map(|a| format!("which day: {:?} is lost", a.phrase));
    let sums = labels(original)
        .into_iter()
        .filter(|l| unnamed(l, text).is_some())
        .map(|l| format!("amount: {} is no longer called a {}", l.amount, l.name));
    days.chain(sums)
        .chain(crate::core::risks::lost_risks(original, text))
        .filter(|i| seen.insert(i.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clock_time_keeps_its_half_of_the_day() {
        let o = "I'm home tomorrow after 3 pm or Thursday morning.";
        assert_eq!(
            keep_half_day(o, "I'm in tomorrow after 3 or Thursday morning"),
            "I'm in tomorrow after 3 pm or Thursday morning"
        );
        for kept in [
            "In tomorrow after 3pm",
            "In tomorrow from 15:00",
            "Home after 3 days",
            "After 3 or by 3, whichever",
        ] {
            assert_eq!(keep_half_day(o, kept), kept);
        }
        let both = "Open from 9 am, shut by 9 pm.";
        assert_eq!(keep_half_day(both, "Open from 9."), "Open from 9.");
        let half_past = "Call before 5.30 pm.";
        assert_eq!(
            keep_half_day(half_past, "Call before 5:30."),
            "Call before 5:30 pm."
        );
    }

    #[test]
    fn a_template_blank_is_dropped() {
        let o = "The shop moves on 3 May. Bring your key.";
        assert_eq!(
            no_blanks(
                o,
                "Shop moves May 3.\n\n[Shop Name]\n\nBring your key.\n\n[Your Name]"
            ),
            "Shop moves May 3.\n\nBring your key."
        );
        for t in [
            "Shop moves May 3. See [Map].",
            "[Your Name]",
            "- [x] key\n- [ ] map",
        ] {
            assert_eq!(no_blanks(o, t), t);
        }
        let own = "Sign here:\n[Your Name]";
        assert_eq!(no_blanks(own, own), own);
    }

    #[test]
    fn a_masked_contact_is_filled_in() {
        let o = "Moved from 2026-05-22 to 29 May. Call 020 7946 0018 or write to desk@example.com.";
        assert_eq!(
            unmask(o, "Now 29 May. Call [REDACTED_PHONE] or email [EMAIL_1]."),
            "Now 29 May. Call 020 7946 0018 or email desk@example.com."
        );
        // Two numbers to choose from: no guess.
        let two = "Call 020 7946 0018, or 020 7946 0019 after 6pm.";
        let t = "Call [PHONE], or [PHONE] after 6pm.";
        assert_eq!(unmask(two, t), t);
        let own = "Write your number as [PHONE] on form 020 7946 0018.";
        assert_eq!(unmask(own, own), own);
    }

    #[test]
    fn a_span_keeps_its_side_of_the_event() {
        let o = "Your scan is on 3 May. Please do not drink coffee for six hours beforehand.";
        for (t, want) in [
            (
                "Scan's on May 3. No coffee for 6 hours.",
                "Scan's on May 3. No coffee for 6 hours before.",
            ),
            (
                "Scan's on May 3, bring your card, and skip coffee for 6 hours, okay?",
                "Scan's on May 3, bring your card, and skip coffee for 6 hours before, okay?",
            ),
            (
                "Before your May 3 scan, skip coffee for 6 hours.",
                "Before your May 3 scan, skip coffee for 6 hours.",
            ),
            (
                "Scan's on May 3. No coffee 6 hours before.",
                "Scan's on May 3. No coffee 6 hours before.",
            ),
        ] {
            assert_eq!(keep_side(o, t), want);
        }
        assert_eq!(
            keep_side(
                "Do not lift anything for 2 days afterwards.",
                "Lift nothing for 2 days."
            ),
            "Lift nothing for 2 days after."
        );
        let plain = "The pool is shut for 2 days.";
        assert_eq!(keep_side(plain, plain), plain);
    }

    #[test]
    fn a_lost_day_goes_back_beside_its_time() {
        for (o, t, want) in [
            (
                "The hall is being painted from 11 to 14 March. Chairs must be stacked by 8:30 on the first day.",
                "The hall gets painted March 11 to 14. Stack the chairs by 8:30 that day.",
                "The hall gets painted March 11 to 14. Stack the chairs by 8:30 on the first day.",
            ),
            (
                "The fair runs from 2 to 4 May. Stalls must be cleared by 6 pm on the last day.",
                "The fair is May 2 to 4. Clear your stall by 6pm, or we do it.",
                "The fair is May 2 to 4. Clear your stall by 6pm on the last day, or we do it.",
            ),
            (
                "Orders have to reach us by noon the day before the event.",
                "Get your order in by noon.",
                "Get your order in by noon the day before.",
            ),
        ] {
            assert_eq!(keep_details(o, t), want);
        }
    }

    #[test]
    fn a_day_said_another_way_is_kept() {
        let o = "The hall is being painted from 11 to 14 March. Chairs must be stacked by 8:30 on the first day.";
        for t in [
            "The hall gets painted March 11 to 14. Stack the chairs by 8:30 on day one.",
            "The hall gets painted March 11 to 14. Stack the chairs by 8:30 on March 11.",
        ] {
            assert_eq!(keep_details(o, t), t);
            assert!(lost_details(o, o, t).is_empty(), "{t}");
        }
        // The wrong day of the range, or no day at all.
        for t in [
            "The hall gets painted March 11 to 14. Stack the chairs by 8:30 on March 14.",
            "The hall gets painted March 11 to 14. Stack the chairs early.",
        ] {
            assert_eq!(lost_details(o, o, t).len(), 1, "{t}");
        }
        // "The first day" with no time or range near it is loose talk.
        let o = "I still remember the first day we met.";
        assert!(lost_details(o, o, "I still remember how we met.").is_empty());
    }

    #[test]
    fn an_amount_keeps_its_name() {
        for (o, t, want) in [
            (
                "To hold the van, a deposit of 25% is payable by Monday.",
                "To hold the van, pay 25% by Monday.",
                "To hold the van, pay a 25% deposit by Monday.",
            ),
            (
                "Members receive a discount of 8% on all tickets.",
                "Members get 8% on all tickets.",
                "Members get an 8% discount on all tickets.",
            ),
            (
                "There is a one-time washing fee of $15.",
                "There's a one-time $15 wash.",
                "There's a one-time $15 washing fee.",
            ),
        ] {
            assert_eq!(keep_details(o, t), want);
        }
    }

    #[test]
    fn plain_words_for_an_amount_are_enough() {
        for (o, t) in [
            (
                "A deposit of 25% is payable by Monday.",
                "Put 25% down by Monday.",
            ),
            ("You will receive a refund of $60.", "You'll get $60 back."),
            (
                "Members receive a discount of 8%.",
                "It's 8% off for members.",
            ),
            ("A late fee of $12 applies.", "If you're late, it's $12."),
            (
                "Guests must pay a fee of $9 per month.",
                "Staff get in free, guests $9 a month.",
            ),
            (
                "Late returns incur a fine of $12.",
                "Bring it back late and you pay $12.",
            ),
            (
                "It is fine to bring $20 in cash.",
                "You can bring $20 in cash.",
            ),
        ] {
            assert_eq!(keep_details(o, t), t);
            assert!(lost_details(o, o, t).is_empty(), "{t}");
        }
        let o = "You will receive a refund of $60.";
        assert_eq!(lost_details(o, o, "It's about $60.").len(), 1);
    }

    #[test]
    fn a_possible_charge_stays_possible() {
        let o = "Bags left overnight may be charged at $6 per bag.";
        assert_eq!(
            keep_details(o, "Leave a bag overnight and it's $6 each."),
            "Leave a bag overnight and it may cost $6 each."
        );
        assert_eq!(
            keep_details(o, "Leave a bag overnight and you'll pay $6 each."),
            "Leave a bag overnight and you may pay $6 each."
        );
        for t in [
            "Leave a bag overnight and it could be $6 each.",
            "You might be charged if you leave a bag, and it's $6 each.",
        ] {
            assert_eq!(keep_details(o, t), t);
        }
        let o = "Bags left overnight are charged at $6 per bag.";
        let t = "Leave a bag overnight and it's $6 each.";
        assert_eq!(keep_details(o, t), t);
    }

    #[test]
    fn a_single_day_stays_single() {
        let o = "The desk is staffed all week, with the exception of Friday afternoon.";
        assert_eq!(
            keep_details(o, "The desk is staffed all week except Friday afternoons."),
            "The desk is staffed all week except Friday afternoon."
        );
        assert_eq!(
            keep_details(o, "Someone's there all week; Friday afternoons are off."),
            "Someone's there all week; Friday afternoon is off."
        );
        let o = "The desk is closed every Friday.";
        let t = "The desk is closed on Fridays.";
        assert_eq!(keep_details(o, t), t);
    }

    #[test]
    fn an_empty_reason_is_left_out() {
        let o = "The tour on 3 May is cancelled due to circumstances beyond our control. Tickets stay valid.";
        for (t, want) in [
            (
                "The May 3 tour is off, for reasons they didn't give. Tickets stay valid.",
                "The May 3 tour is off. Tickets stay valid.",
            ),
            (
                "The May 3 tour, for unstated reasons, is off. Tickets stay valid.",
                "The May 3 tour is off. Tickets stay valid.",
            ),
            (
                "The May 3 tour is off. They didn't say why. Tickets stay valid.",
                "The May 3 tour is off. Tickets stay valid.",
            ),
            (
                "The May 3 tour is off for unknown reasons, but tickets stay valid.",
                "The May 3 tour is off, but tickets stay valid.",
            ),
        ] {
            assert_eq!(keep_details(o, t), want);
        }
        let o = "Marta left early. She did not say why.";
        let t = "Marta left early, she didn't say why.";
        assert_eq!(keep_details(o, t), t);
    }
}
