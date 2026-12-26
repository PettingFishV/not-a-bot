//! Deterministic plain-English pass: digits for number words, month-first
//! dates, short words for long ones, no stock openers or em dashes. English
//! only, no model. Quotes, code, URLs, paths, headings and names stay as they are.

use crate::core::error::{Error, Result};
use crate::core::facts::{sentence_initial, FUNCTION_WORDS, PATH, TICKET, URL};
use crate::core::quotes::quoted;
use crate::core::tidy::{common_word, inside_sentence, named, CALENDAR, LABEL};
use once_cell::sync::Lazy;
use regex::{Captures, Regex};
use std::ops::Range;

/// One group of replacements, named in `--plain` and `rewrite_plain`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// Curly quotes to straight ones; bold marks and separator lines out.
    Marks,
    /// A prose line that repeats an earlier one word for word.
    Repeats,
    /// "It is worth noting that", "In conclusion,".
    Cliches,
    /// Em dash to comma or colon.
    Dashes,
    /// "1 January" to "January 1".
    Dates,
    /// "Run 1, Run 2 and Run 3" to "3 Run".
    Count,
    /// "three" to "3".
    Numbers,
    /// "2,400" to "2400".
    Commas,
    /// "$90's a lot" to "$90 is a lot", "the fridge's unplugged" to "the fridge is unplugged".
    Contractions,
    /// "it's" to "it is", "don't" to "do not".
    Expand,
    /// "9:00 p.m." to "9pm".
    Times,
    /// "Monday" to "Mon".
    Days,
    /// "it opens at 9; call Dana. It's free, and warm" to
    /// "it opens at 9, call Dana, it's free and warm".
    Joins,
    /// "it opens at 9, call Dana" to "it opens at 9; call Dana".
    Splices,
    /// "obtain assistance" to "get help".
    Words,
    /// "and" to "+".
    Plus,
    /// No full stop at the end of a paragraph or list item in a short text.
    Stops,
}

/// Every rule, in the order they run.
pub const ALL: &[Rule] = &[
    Rule::Marks,
    Rule::Repeats,
    Rule::Cliches,
    Rule::Dashes,
    Rule::Dates,
    Rule::Count,
    Rule::Numbers,
    Rule::Commas,
    Rule::Contractions,
    Rule::Expand,
    Rule::Times,
    Rule::Days,
    Rule::Joins,
    Rule::Splices,
    Rule::Words,
    Rule::Plus,
    Rule::Stops,
];

/// Rules used when nothing is configured.
pub const DEFAULT: &[Rule] = &[
    Rule::Cliches,
    Rule::Dashes,
    Rule::Dates,
    Rule::Numbers,
    Rule::Contractions,
    Rule::Expand,
    Rule::Times,
    Rule::Days,
    Rule::Joins,
    Rule::Words,
    Rule::Plus,
    Rule::Stops,
];

impl Rule {
    pub fn name(self) -> &'static str {
        match self {
            Rule::Marks => "marks",
            Rule::Repeats => "repeats",
            Rule::Commas => "commas",
            Rule::Cliches => "cliches",
            Rule::Dashes => "dashes",
            Rule::Dates => "dates",
            Rule::Count => "count",
            Rule::Numbers => "numbers",
            Rule::Contractions => "contractions",
            Rule::Expand => "expand",
            Rule::Times => "times",
            Rule::Days => "days",
            Rule::Joins => "joins",
            Rule::Splices => "splices",
            Rule::Words => "words",
            Rule::Plus => "plus",
            Rule::Stops => "stops",
        }
    }
}

/// Rules from their names; `all`, `default` and `none` are accepted too.
pub fn parse(names: &[String]) -> Result<Vec<Rule>> {
    let mut wanted: Vec<Rule> = Vec::new();
    for name in names.iter().map(|n| n.trim().to_lowercase()) {
        match name.as_str() {
            "" | "none" => {}
            "all" => wanted.extend(ALL),
            "default" => wanted.extend(DEFAULT),
            _ => match ALL.iter().find(|r| r.name() == name) {
                Some(rule) => wanted.push(*rule),
                None => {
                    let known: Vec<&str> = ALL.iter().map(|r| r.name()).collect();
                    return Err(Error::InvalidInput(format!(
                        "unknown plain rule {name:?}; use all, default, none or {}",
                        known.join(", ")
                    )));
                }
            },
        }
    }
    Ok(ALL.iter().copied().filter(|r| wanted.contains(r)).collect())
}

/// Apply `rules` to English `text`; spans matching `preserve` are not touched.
pub fn apply(text: &str, rules: &[Rule], preserve: &[String]) -> Result<String> {
    apply_from(text, text, rules, preserve)
}

/// [`apply`] on a rewrite of `source`, which shows what is a name.
pub fn apply_from(source: &str, text: &str, rules: &[Rule], preserve: &[String]) -> Result<String> {
    let keep = crate::core::preserve::Preserver::new(preserve)?;
    let mut out = text.to_string();
    for rule in ALL.iter().filter(|r| rules.contains(r)) {
        let spans = keep.as_ref().map(|p| p.spans(&out)).unwrap_or_default();
        let fixed = fixed_ranges(&out, &spans);
        out = match rule {
            Rule::Marks => marks(&out, &spans),
            Rule::Repeats => repeats(&out, &spans),
            Rule::Commas => swap(&out, &fixed, &THOUSANDS, |c, m| {
                (!out[..m.start].ends_with(['.', ',', '-', '/'])
                    && !out[m.end..].starts_with(['-', '/']))
                .then(|| c[0].replace(',', ""))
            }),
            Rule::Cliches => cliches(&out, &fixed),
            Rule::Dashes => dashes(&out, &fixed, &spans),
            Rule::Dates => dates(&out, &fixed),
            Rule::Count => count(&out, &fixed),
            Rule::Numbers => numbers(&out, &fixed),
            Rule::Contractions => {
                let nouns = noun_contractions(&out, &fixed);
                contractions(&nouns, &fixed_ranges(&nouns, &spans))
            }
            Rule::Expand => expand(&out, &fixed),
            Rule::Times => times(source, &out, &fixed),
            Rule::Days => days(&out, &fixed),
            Rule::Joins => joins(source, &out, &spans),
            Rule::Splices => splices(&out, &fixed),
            Rule::Words => words(&out, &fixed),
            Rule::Plus => plus(&out, &fixed),
            Rule::Stops => stops(&out, &fixed),
        };
    }
    Ok(out)
}

static CODE: Lazy<Regex> = Lazy::new(|| re(r"(?s)```.*?(?:```|\z)|`[^`\n]+`"));
static OTHER: Lazy<Regex> =
    Lazy::new(|| re(r"[\w.+-]+@[\w-]+\.[\w.-]+|</?[A-Za-z][^>\n]*>|\{\{?[^}\n]*\}\}?|@\w[\w.-]*"));
static SINGLE: Lazy<Regex> =
    Lazy::new(|| re(r"(?:^|[\s(\[])(['\u{2018}][^'\u{2018}\u{2019}\n]{1,80}['\u{2019}])"));

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("plain rule pattern")
}

/// Code, links, ids and preserved spans.
fn code_ranges(text: &str, spans: &[String]) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    for r in [&*CODE, &*URL, &*PATH, &*TICKET, &*OTHER] {
        out.extend(r.find_iter(text).map(|m| m.range()));
    }
    for s in spans.iter().filter(|s| !s.is_empty()) {
        out.extend(text.match_indices(s.as_str()).map(|(i, m)| i..i + m.len()));
    }
    out
}

/// Spans no rule may touch, sorted by start.
fn fixed_ranges(text: &str, spans: &[String]) -> Vec<Range<usize>> {
    let mut out = code_ranges(text, spans);
    out.extend(quoted(text));
    out.extend(
        SINGLE
            .captures_iter(text)
            .filter_map(|c| c.get(1))
            .filter(|m| {
                !text[m.end()..]
                    .chars()
                    .next()
                    .is_some_and(char::is_alphanumeric)
            })
            .map(|m| m.range()),
    );
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        if is_fixed_line(line) {
            out.push(at..at + line.len());
        }
        at += line.len();
    }
    out.sort_by_key(|r| r.start);
    out
}

/// Headings, block quotes and title-case lines ("Terms of Service").
fn is_fixed_line(line: &str) -> bool {
    let t = line.trim();
    if t.starts_with('#') || t.starts_with('>') {
        return true;
    }
    if t.ends_with(['.', '!', '?', ',', ';', ':']) {
        return false;
    }
    let long: Vec<&str> = t
        .split_whitespace()
        .filter(|w| w.chars().count() >= 4 && w.chars().all(|c| c.is_alphabetic() || c == '-'))
        .collect();
    long.len() >= 2 && long.iter().all(|w| w.starts_with(char::is_uppercase))
}

/// Replace matches of `re` outside `fixed`; `f` returns `None` to leave one alone.
fn swap(
    text: &str,
    fixed: &[Range<usize>],
    re: &Regex,
    f: impl Fn(&Captures, Range<usize>) -> Option<String>,
) -> String {
    let mut out = String::with_capacity(text.len());
    let (mut pos, mut last) = (0, 0);
    while let Some(caps) = re.captures_at(text, pos) {
        let m = caps.get(0).expect("whole match").range();
        let step = text[m.start..].chars().next().map_or(1, char::len_utf8);
        let free = !fixed.iter().any(|r| r.start < m.end && m.start < r.end);
        match free.then(|| f(&caps, m.clone())).flatten() {
            Some(new) => {
                out.push_str(&text[last..m.start]);
                out.push_str(&new);
                last = m.end;
                pos = m.end.max(m.start + step);
            }
            None => pos = m.start + step,
        }
        if pos > text.len() {
            break;
        }
    }
    out.push_str(&text[last..]);
    out
}

/// Whitespace-separated token right before byte `at` on the same line.
fn prev_token(text: &str, at: usize) -> &str {
    let line = text[..at].rsplit('\n').next().unwrap_or("");
    line.split_whitespace().next_back().unwrap_or("")
}

fn next_token(text: &str, at: usize) -> &str {
    let line = text[at..].split('\n').next().unwrap_or("");
    line.split_whitespace().next().unwrap_or("")
}

fn bare(token: &str) -> String {
    token
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase()
}

fn capital(s: &str) -> bool {
    s.chars()
        .find(|c| c.is_alphanumeric())
        .is_some_and(char::is_uppercase)
}

fn upper_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// A capitalised match away from a sentence start is part of a name.
fn in_name(text: &str, m: &Range<usize>) -> bool {
    let found = &text[m.clone()];
    capital(found) && !sentence_initial(text, m.start)
        || found.chars().filter(|c| c.is_alphabetic()).count() > 1
            && !found.chars().any(char::is_lowercase)
}

// ---- contractions on a number

// A word that shows "'s" is "is": "5's a lot", but not "2026's budget".
static GLUED: Lazy<Regex> = Lazy::new(|| {
    re(
        r"(\d[%\w]*)['\u{2019}](?:(ll|re|ve)\b|s( (?:an?|the|not|too|still|out|now|up|down|live|ready|done|here|fine|enough|more|less)\b))",
    )
});

// "is" after a common noun, where a possessive cannot stand: "the fridge's unplugged".
static NOUN_IS: Lazy<Regex> = Lazy::new(|| {
    re(
        r"\b([a-z]+)['\u{2019}]s( (?:an?|the|not|still|too|now|getting|going|coming|gone|unplugged|ready|been)\b)",
    )
});

/// Words that take "'s" in ordinary writing.
const TAKES_S: &[&str] = &[
    "it",
    "that",
    "this",
    "there",
    "here",
    "what",
    "who",
    "where",
    "when",
    "how",
    "why",
    "he",
    "she",
    "let",
    "one",
    "someone",
    "somebody",
    "everyone",
    "everybody",
    "anyone",
    "anybody",
    "nobody",
    "something",
    "everything",
    "anything",
    "nothing",
];

fn contractions(text: &str, fixed: &[Range<usize>]) -> String {
    swap(text, fixed, &GLUED, |c, m| {
        if text[..m.start].ends_with(|x: char| x.is_ascii_digit()) {
            return None;
        }
        if let Some(rest) = c.get(3) {
            // "the 1990's the most": a decade, not a verb.
            let decade =
                c[1].ends_with('0') && prev_token(text, m.start).eq_ignore_ascii_case("the");
            return (!decade).then(|| format!("{} is{}", &c[1], rest.as_str()));
        }
        let verb = match &c[2] {
            "ll" => "will",
            "re" => "are",
            _ => "have",
        };
        Some(format!("{} {verb}", &c[1]))
    })
}

fn noun_contractions(text: &str, fixed: &[Range<usize>]) -> String {
    swap(text, fixed, &NOUN_IS, |c, _| {
        if TAKES_S.contains(&&c[1]) {
            return None;
        }
        let verb = if &c[2] == " been" { "has" } else { "is" };
        Some(format!("{} {verb}{}", &c[1], &c[2]))
    })
}

// ---- contractions written out

static SHORT_FORM: Lazy<Regex> = Lazy::new(|| {
    re(
        r"\b(?:([A-Za-z]+)n['\u{2019}]t|([A-Za-z]+)['\u{2019}](ll|re|ve|m)|([Ii]t|[Tt]hat|[Tt]here|[Hh]e|[Ss]he)['\u{2019}]s)\b",
    )
});
/// "don't you", "why isn't it": the long form would need another word order.
static ASKED: Lazy<Regex> = Lazy::new(|| re(r"^ (?:I|you|we|they|it|he|she|that|there|this)\b"));
/// After "it's" these make it "it has".
static HAS: Lazy<Regex> = Lazy::new(|| {
    re(
        r"^(?: (?:already|also|just|now|only|never|always|not|since))? (?:got|been|had|left|arrived|become|come|grown|risen|dropped|fallen|happened|started|stopped|begun|expired|failed|worked|run out)\b",
    )
});

/// "any air that's left" is what remains; "that's left the building" went away.
static LEFT_OVER: Lazy<Regex> = Lazy::new(|| {
    re(
        r"^ left(?:[.,;:!?)]|\s*$|\n| (?:and|or|in|on|over|of|to|after|behind|before|from|at|with)\b)",
    )
});

fn expand(text: &str, fixed: &[Range<usize>]) -> String {
    swap(text, fixed, &SHORT_FORM, |c, m| {
        let rest = &text[m.end..];
        if let Some(verb) = c.get(1) {
            let verb = verb.as_str();
            let full = match verb.to_lowercase().as_str() {
                "ca" => format!("{verb}nnot"),
                "wo" => format!("{}ill not", &verb[..1]),
                "do" | "does" | "did" | "is" | "are" | "was" | "were" | "has" | "have" | "had"
                | "could" | "would" | "should" | "must" | "need" => format!("{verb} not"),
                _ => return None,
            };
            return (!ASKED.is_match(rest)).then_some(full);
        }
        if let (Some(word), Some(verb)) = (c.get(2), c.get(3)) {
            let verb = match verb.as_str() {
                "ll" => "will",
                "re" => "are",
                "ve" => "have",
                _ => "am",
            };
            return Some(format!("{} {verb}", word.as_str()));
        }
        let left = c[4].eq_ignore_ascii_case("that") && LEFT_OVER.is_match(rest)
            || rest.starts_with(" left over");
        let verb = if HAS.is_match(rest) && !left {
            "has"
        } else {
            "is"
        };
        Some(format!("{} {verb}", &c[4]))
    })
}

// ---- times and weekdays

static CLOCK: Lazy<Regex> = Lazy::new(|| re(r"\b(\d{1,2})(:[0-5]\d)? ?([ap])(?:m\b|\.m\.|\.m\b)"));
/// What may follow "p.m." inside a sentence with a capital.
static CLOCK_TAIL: Lazy<Regex> = Lazy::new(|| {
    re(
        r"^\s+(?:(?:Mon|Tues|Wednes|Thurs|Fri|Satur|Sun)|January|February|March|April|May|June|July|August|September|October|November|December|[A-Z]{2}|Pacific|Eastern|Central|Mountain)",
    )
});
static NEW_START: Lazy<Regex> = Lazy::new(|| re(r"^\s+[A-Z]"));

/// A sentence that opens with its weekday.
static DAY_START: Lazy<Regex> =
    Lazy::new(|| re(r"^\s+(?:On )?((?:Mon|Tues|Wednes|Thurs|Fri|Satur|Sun)day)"));

/// "till 9 p.m. Mondays it shuts early": the stop ends the sentence when the
/// source starts one with that weekday after the same time.
fn day_opens(source: &str, clock: &Captures, rest: &str) -> bool {
    let time = |c: &Captures| {
        let minutes = c.get(2).map_or(":00", |x| x.as_str());
        format!("{}{minutes}{}", &c[1], &c[3])
    };
    let Some(day) = DAY_START.captures(rest) else {
        return false;
    };
    CLOCK.captures_iter(source).any(|c| {
        let after = &source[c.get(0).unwrap().end()..];
        // A stop of its own, or "On" plus the weekday, starts a sentence.
        let stop = after.starts_with('.') || after.trim_start().starts_with("On ");
        stop && time(&c) == time(clock)
            && DAY_START
                .captures(after.trim_start_matches('.'))
                .is_some_and(|d| d[1] == day[1])
    })
}

fn times(source: &str, text: &str, fixed: &[Range<usize>]) -> String {
    swap(text, fixed, &CLOCK, |c, m| {
        let minutes = c.get(2).map_or("", |x| x.as_str());
        let minutes = if minutes == ":00" { "" } else { minutes };
        let rest = &text[m.end..];
        let ends = c[0].ends_with('.')
            && NEW_START.is_match(rest)
            && (!CLOCK_TAIL.is_match(rest) || day_opens(source, c, rest));
        let stop = if ends { "." } else { "" };
        Some(format!("{}{minutes}{}m{stop}", &c[1], &c[3]))
    })
}

static WEEKDAY: Lazy<Regex> =
    Lazy::new(|| re(r"\b(Mon|Tue|Wed|Thu|Fri|Sat|Sun)(?:day|sday|nesday|rsday|urday)\b"));

fn days(text: &str, fixed: &[Range<usize>]) -> String {
    swap(text, fixed, &WEEKDAY, |c, m| {
        let rest = &text[m.end..];
        // "Black Friday", "Friday's", "Sunday Market" are names or possessives.
        let before = prev_token(text, m.start);
        let lead = text[..m.start].trim_end();
        let named = lead.len() < m.start
            && before.ends_with(char::is_alphanumeric)
            && capital(before)
            && !sentence_initial(text, lead.len() - before.len())
            || ["Black", "Good", "Cyber", "Easter"].contains(&before);
        let next = next_token(text, m.end);
        let titled = rest.starts_with(' ')
            && capital(next)
            && !MONTHS
                .split('|')
                .any(|x| x.eq_ignore_ascii_case(&bare(next)));
        (!named && !titled && !rest.starts_with(['\'', '\u{2019}'])).then(|| c[1].to_string())
    })
}

// ---- 2 sentences glued by a comma

static COMMA: Lazy<Regex> = Lazy::new(|| re(r", "));
/// A pronoun and its verb open a sentence of their own.
static NEW_CLAUSE: Lazy<Regex> = Lazy::new(|| {
    re(
        r"^(?:(?:I|you|we|they|it|he|she|that|there|this)(?:['\u{2019}](?:s|re|ll|ve|m|d)\b| (?:is|are|was|were|will|can|could|must|should|would|has|have|had|does|do|did|may|might|cannot|won't|can't|don't|doesn't|didn't|isn't|aren't|wasn't) )|(?:I|we|they|he|she) [a-z]+ |it [a-z]+s |(?:call|email|contact|ask|message|check|please|pick|choose) |for (?:help|questions|changes),? )",
    )
});
/// Something is said in the words before the comma.
static FINITE: Lazy<Regex> = Lazy::new(|| {
    re(
        r"(?i)\b(?:is|are|was|were|am|will|can|cannot|could|must|should|would|has|have|had|does|do|did|may|might|got|gets|get|went|goes|comes|came|starts|costs|runs|needs|takes|works|opens|closes|ends|beats|wins|stays|keeps|misses|makes|stopped)\b|[a-z]n['\u{2019}]t\b|\b(?:I|you|we|they|it|he|she|that|there)['\u{2019}](?:s|re|ll|ve|m|d)\b",
    )
});
static SUBORDINATE: Lazy<Regex> = Lazy::new(|| {
    re(
        r"(?i)\b(?:if|when|whenever|after|before|once|while|since|as|until|till|because|although|though|unless|whether|where|wherever|that|which|who|whose|what|how|why|given|in case)\b|^(?:to|and|or|but)\b",
    )
});

/// "It is late, she said".
static ASIDE: Lazy<Regex> = Lazy::new(|| {
    re(
        r"^(?:I|we|they|he|she) (?:said|says?|think|thinks|thought|guess|hope|believe|know|knows|suppose|bet|mean)\b",
    )
});

fn splices(text: &str, fixed: &[Range<usize>]) -> String {
    swap(text, fixed, &COMMA, |_, m| {
        let line = text[..m.start].rsplit('\n').next().unwrap_or("");
        // The clause since the last mark; an opener before it may still govern it.
        let sentence = line
            .rsplit(['.', '!', '?', ';', ':', '('])
            .next()
            .unwrap_or("");
        let clause = sentence.rsplit(", ").next().unwrap_or("").trim();
        let next = &text[m.end..];
        let two = NEW_CLAUSE.is_match(next)
            && !ASIDE.is_match(next)
            && clause.split_whitespace().count() >= 3
            && (FINITE.is_match(clause) || next.starts_with("for "))
            && !SUBORDINATE.is_match(clause);
        two.then(|| "; ".to_string())
    })
}

// ---- sentences run together

static SEMI: Lazy<Regex> = Lazy::new(|| re(r"; +"));
/// "2) pull the tray"
static STEP: Lazy<Regex> = Lazy::new(|| re(r"^\(?\d+[.)] "));
/// The word before the stop is no abbreviation ("p.m.", "etc.").
static NEXT_START: Lazy<Regex> =
    Lazy::new(|| re(r"([a-z]{2}|[0-9)%])\. +(I|[A-Z][a-z]+)(['\u{2019},: ])"));
/// After a bare comma these could be read as part of the sentence before, so
/// they join with "and".
const AND_FIRST: &[&str] = &[
    "if", "when", "whenever", "once", "while", "before", "after", "for", "on", "from", "by",
    "within", "at", "as", "in", "during",
];
/// These limit the sentence before.
const OWN_SENTENCE: &[&str] = &[
    "unless",
    "until",
    "till",
    "otherwise",
    "except",
    "only",
    "without",
];
static COMMA_AND: Lazy<Regex> = Lazy::new(|| re(r", (and|but|so|or) "));
static SENTENCE_END: Lazy<Regex> = Lazy::new(|| re(r"[.!?] |\n"));
/// A condition would also cover a clause joined to it.
static CONDITION: Lazy<Regex> = Lazy::new(|| {
    re(r"(?i)\b(?:if|unless|when|whenever|once|until|till|while|in case|provided|as long as)\b")
});

/// An order not to do something also covers what "and" adds to it.
static BAN: Lazy<Regex> =
    Lazy::new(|| re(r"(?i)\b(?:do not|don['\u{2019}]t|never|must not|mustn['\u{2019}]t)\b"));

/// Fewer full stops and semicolons, one clause running into the next.
fn joins(source: &str, text: &str, spans: &[String]) -> String {
    // What the sentence says since its last semicolon.
    let clause = |text: &str, at: usize| {
        let from = SENTENCE_END.find_iter(&text[..at]).last();
        let sentence = &text[from.map_or(0, |m| m.end())..at];
        sentence.rsplit(';').next().unwrap_or("").to_string()
    };
    let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    let out = swap(text, &fixed_ranges(text, spans), &SEMI, |_, m| {
        let before = clause(text, m.start);
        let rest = &text[m.end..];
        let after = &rest[..SENTENCE_END.find(rest).map_or(rest.len(), |e| e.start())];
        let after = after.split(';').next().unwrap_or("");
        // "Ann, lead; Bob, tester" needs its semicolons.
        let listed = [before.as_str(), after]
            .iter()
            .all(|s| s.contains(',') && !FINITE.is_match(s));
        let numbers = digit(text[..m.start].chars().next_back()) && digit(rest.chars().next());
        (!listed
            && !numbers
            && !STEP.is_match(rest)
            && !rest.is_empty()
            && !CONDITION.is_match(&before))
        .then(|| ", ".to_string())
    });
    let out = swap(&out, &fixed_ranges(&out, spans), &NEXT_START, |c, m| {
        let before = clause(&out, m.start);
        // "1. It opens" is a list number.
        let short = before.split_whitespace().count() < 2;
        let word = &c[2];
        let lower = word.to_lowercase();
        let rest = &out[m.end - c[3].len()..];
        let name = word == "I"
            || CALENDAR.contains(&word)
            || !FUNCTION_WORDS.contains(&lower.as_str())
                && (LABEL.is_match(rest)
                    || inside_sentence(source, word)
                    || inside_sentence(&out, word));
        let line = rest.lines().next().unwrap_or("");
        // "Sam", "Mara Chen, Support" close a message.
        let sign_off = name && word != "I" && line.split_whitespace().count() < 4;
        let word = if name {
            word.to_string()
        } else if common_word(source, word, rest)
            || !named(source, word) && common_word(&out, word, rest)
        {
            lower.clone()
        } else {
            // It may be a name.
            return None;
        };
        (!short
            && !sign_off
            && !OWN_SENTENCE.contains(&lower.as_str())
            && !(AND_FIRST.contains(&lower.as_str()) && before.contains(" or "))
            && !out[..m.start + c[1].len()].ends_with("etc")
            && !CONDITION.is_match(&before))
        .then(|| {
            let and = AND_FIRST.contains(&lower.as_str());
            let sep = if and { " and" } else { "," };
            format!("{}{sep} {word}{}", &c[1], &c[3])
        })
    });
    swap(&out, &fixed_ranges(&out, spans), &COMMA_AND, |c, m| {
        let before = clause(&out, m.start);
        let last = before.rsplit(", ").next().unwrap_or("");
        // "do A, or B, and C" and "say if A, and do B" need the comma, as does
        // the second one of "it helps, though, and".
        let mixed = match &c[1] {
            "and" => before.contains(" or ") || BAN.is_match(last),
            "or" => {
                let rest = &out[m.end..];
                let end = SENTENCE_END.find(rest).map_or(rest.len(), |e| e.start());
                before.contains(" and ") || rest[..end].contains(" and ")
            }
            _ => false,
        };
        let aside = matches!(last.trim(), "though" | "however" | "too" | "then");
        (!mixed && !aside && !CONDITION.is_match(last)).then(|| format!(" {} ", &c[1]))
    })
}

// ---- marks, repeated lines, thousands

static CURLY: Lazy<Regex> = Lazy::new(|| re(r"[\u{2018}\u{2019}\u{201C}\u{201D}]"));
static BOLD: Lazy<Regex> = Lazy::new(|| re(r"(^|[^\w*])\*\*([^\s*](?:[^*\n]*[^\s*])?)\*\*"));
static THOUSANDS: Lazy<Regex> = Lazy::new(|| re(r"\b[1-9]\d{0,2}(?:,\d{3})+\b"));

fn marks(text: &str, spans: &[String]) -> String {
    let out = swap(text, &code_ranges(text, spans), &CURLY, |c, _| {
        Some(
            if "\u{2018}\u{2019}".contains(&c[0]) {
                "'"
            } else {
                "\""
            }
            .into(),
        )
    });
    let out = swap(&out, &code_ranges(&out, spans), &BOLD, |c, _| {
        Some(format!("{}{}", &c[1], &c[2]))
    });
    // Front matter opens on the first line; "---" under text is a heading.
    let front = out.starts_with("---\n");
    let mut blank = false;
    drop_lines(&out, spans, |line| {
        let t = line.trim();
        let rule = t.len() >= 3 && ["-", "*", "_"].iter().any(|c| t.replace(c, "").is_empty());
        let gone = rule && blank && !front;
        blank = t.is_empty() || gone;
        gone
    })
}

fn repeats(text: &str, spans: &[String]) -> String {
    let mut seen: Vec<String> = Vec::new();
    drop_lines(text, spans, |line| {
        let t = line.trim().to_string();
        if t.starts_with(['|', '#', '>']) || t.split_whitespace().count() < 6 {
            return false;
        }
        let gone = seen.contains(&t);
        seen.push(t);
        gone
    })
}

/// Drop the lines `gone` picks, with one blank line after each; code stays.
fn drop_lines(text: &str, spans: &[String], mut gone: impl FnMut(&str) -> bool) -> String {
    let fixed = code_ranges(text, spans);
    let mut out = String::with_capacity(text.len());
    let (mut at, mut dropped) = (0, false);
    for line in text.split_inclusive('\n') {
        let range = at..at + line.len();
        at += line.len();
        let free = !fixed
            .iter()
            .any(|r| r.start < range.end && range.start < r.end);
        if free && gone(line) {
            dropped = true;
            continue;
        }
        if std::mem::take(&mut dropped) && line.trim().is_empty() {
            continue;
        }
        out.push_str(line);
    }
    if out.len() < text.len() && !text.ends_with('\n') {
        out.truncate(out.trim_end().len());
    }
    out
}

// ---- numbers

const UNITS: &[&str] = &[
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
const TENS: &[&str] = &[
    "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

static NUMBER_WORD: Lazy<Regex> = Lazy::new(|| {
    let unit = UNITS[1..10].join("|");
    let teen = UNITS[10..].join("|");
    let small = format!(
        "(?:(?:{})(?:[- ](?:{unit}))?|{teen}|{unit})",
        TENS.join("|")
    );
    let hundreds = format!("{small}(?: hundred(?: (?:and )?{small})?)?");
    re(&format!(
        r"(?i)\b{hundreds}(?: thousand(?:,? (?:and )?{hundreds})?)?\b"
    ))
});

fn word_value(word: &str) -> Option<u64> {
    if let Some(n) = UNITS.iter().position(|u| *u == word) {
        return Some(n as u64);
    }
    TENS.iter()
        .position(|t| *t == word)
        .map(|n| (n as u64 + 2) * 10)
}

fn value(phrase: &str) -> u64 {
    let (mut total, mut current) = (0, 0);
    for w in phrase.to_lowercase().split([' ', '-', ',']) {
        match w {
            "hundred" => current *= 100,
            "thousand" => {
                total += current * 1000;
                current = 0;
            }
            _ => current += word_value(w).unwrap_or(0),
        }
    }
    total + current
}

/// The number words that open `text`, as a value, and the text after them.
pub(crate) fn leading_number(text: &str) -> Option<(u64, &str)> {
    let m = NUMBER_WORD.find(text).filter(|m| m.start() == 0)?;
    Some((value(m.as_str()), &text[m.end()..]))
}

fn show(n: u64) -> String {
    if n < 10_000 {
        return n.to_string();
    }
    format!("{},{:03}", n / 1000, n % 1000)
}

/// "one" is a pronoun or an article far more often than a count.
const ONE_UNITS: &[&str] = &["minute", "hour", "week", "month", "year", "percent"];
const ONE_BEFORE: &[&str] = &[
    "this", "that", "the", "each", "every", "any", "no", "which", "some", "last", "only",
];
const NUMBER_BEFORE: &[&str] = &["point", "cloud", "square", "high", "big", "catch"];
/// "two-factor", "three quarters": terms and fractions.
const NUMBER_AFTER: &[&str] = &[
    "factor",
    "way",
    "fold",
    "faced",
    "piece",
    "point",
    "half",
    "halves",
    "third",
    "thirds",
    "quarter",
    "quarters",
    "fifth",
    "fifths",
    "sixth",
    "sixths",
    "seventh",
    "sevenths",
    "eighth",
    "eighths",
    "ninth",
    "ninths",
    "tenth",
    "tenths",
    "hundredths",
];

fn numbers(text: &str, fixed: &[Range<usize>]) -> String {
    swap(text, fixed, &NUMBER_WORD, |c, m| {
        let found = &c[0];
        let (prev, next) = (prev_token(text, m.start), next_token(text, m.end));
        let tail = &text[m.end..];
        let (before, after) = (bare(prev), bare(next.split('-').find(|s| !s.is_empty())?));
        let hyphen = tail.starts_with('-');
        if in_name(text, &m)
            || (capital(found) && capital(next))
            || text[..m.start].ends_with(['-', '\u{2013}', '/'])
            || tail.starts_with(['/', '\'', '\u{2019}'])
            || NUMBER_BEFORE.contains(&before.as_str())
            || (hyphen && after == "to")
        {
            return None;
        }
        // Neighbouring numbers would run together: "24 two-hour slots",
        // "twenty twenty-five", "thirty (30) days".
        let joined = !prev.ends_with(['.', ',', ';', ':', '!', '?', ')']);
        let open = hyphen || tail.starts_with(' ');
        if joined
            && (prev.ends_with(|c: char| c.is_ascii_digit())
                || prev
                    .rsplit('-')
                    .next()
                    .is_some_and(|w| word_value(&bare(w)).is_some()))
        {
            return None;
        }
        if open
            && (after.starts_with(|c: char| c.is_ascii_digit())
                || word_value(&after).is_some()
                || NUMBER_AFTER.contains(&after.as_str()))
        {
            return None;
        }
        let n = value(found);
        if n == 1
            && (!open
                || !ONE_UNITS.contains(&after.as_str())
                || ONE_BEFORE.contains(&before.as_str()))
        {
            return None;
        }
        // "one or two" is a few; "nine to five" is a kind of job.
        let mut back = text[..m.start].split_whitespace().rev();
        if (before == "or" && back.nth(1).is_some_and(|w| bare(w) == "one"))
            || (n == 9 && tail.starts_with(" to five"))
            || (n == 5 && text[..m.start].to_lowercase().ends_with("nine to "))
        {
            return None;
        }
        Some(show(n))
    })
}

// ---- dates

const MONTHS: &str = "January|February|March|April|May|June|July|August|September|October|November|December|Jan|Feb|Mar|Apr|Jun|Jul|Aug|Sept|Sep|Oct|Nov|Dec";

static DATE: Lazy<Regex> = Lazy::new(|| {
    re(&format!(
        r"\b(?:([Tt]he )?)(?:(\d{{1,2}})(?:st|nd|rd|th)?( and | to | or |-|\u{{2013}}))?(\d{{1,2}})(st|nd|rd|th)?( of)? ({MONTHS})\b(?:,? (\d{{4}})\b)?"
    ))
});
/// "12 April Road" is an address, "clause 3 May be" a sentence.
const NOT_DATE: &[&str] = &[
    "street", "st", "road", "rd", "avenue", "ave", "lane", "drive", "court", "crescent", "place",
    "terrace",
];
const AFTER_MAY: &[&str] = &["be", "not", "have", "also", "only"];

fn dates(text: &str, fixed: &[Range<usize>]) -> String {
    swap(text, fixed, &DATE, |c, m| {
        let day: u32 = c[4].parse().ok()?;
        let first: Option<u32> = c.get(2).and_then(|d| d.as_str().parse().ok());
        let before = text[..m.start].trim_end_matches(' ');
        let glued = text[..m.start]
            .ends_with(|p: char| p.is_ascii_digit() || "$#./:-\u{2013}\u{20ac}\u{a3}".contains(p));
        let listed = before.ends_with(',')
            && before
                .trim_end_matches(',')
                .ends_with(|p: char| p.is_ascii_digit());
        let after = bare(next_token(text, m.end));
        if !(1..=31).contains(&day)
            || first.is_some_and(|f| f == 0 || f >= day)
            || glued
            || (listed && c.get(8).is_none())
            || before.ends_with(" and") && first.is_none() && bare_day_before(before)
            || (c.get(8).is_none() && NOT_DATE.contains(&after.as_str()))
            || (&c[7] == "May" && AFTER_MAY.contains(&after.as_str()))
        {
            return None;
        }
        // "the 1st of May" loses its article; "the 1 May deadline" keeps it.
        let article = match c.get(1) {
            Some(the) if c.get(5).is_none() && c.get(6).is_none() => the.as_str(),
            _ => "",
        };
        let days = match first {
            Some(f) => format!("{f}{}{day}", &c[3]),
            None => day.to_string(),
        };
        let year = c
            .get(8)
            .map(|y| format!(", {}", y.as_str()))
            .unwrap_or_default();
        Some(format!("{article}{} {days}{year}", &c[7]))
    })
}

/// "5, 6 and" before a date: the whole list shares the month.
fn bare_day_before(before: &str) -> bool {
    before
        .strip_suffix(" and")
        .is_some_and(|b| b.ends_with(|c: char| c.is_ascii_digit()))
}

// ---- words

/// (word, plain word, only before an object, words before that block it, words after that block it)
type Swap = (
    &'static str,
    &'static str,
    bool,
    &'static [&'static str],
    &'static [&'static str],
);

const PASSIVE: &[&str] = &[
    "is", "are", "was", "were", "be", "been", "being", "get", "gets", "got", "well", "a", "an",
    "the",
];
const NOUN: &[&str] = &[
    "a", "an", "the", "this", "that", "his", "her", "our", "your", "their", "of",
];

const SWAPS: &[Swap] = &[
    ("in order to", "to", false, &[], &[]),
    ("due to the fact that", "because", false, &[], &[]),
    ("in the event that", "if", false, &[], &[]),
    ("at this point in time", "now", false, &[], &[]),
    ("a large number of", "many", false, &[], &[]),
    ("with regard to", "about", false, &[], &[]),
    ("with respect to", "about", false, &[], &[]),
    ("in relation to", "about", false, &[], &[]),
    ("whether or not", "whether", false, &[], &[]),
    ("prior to", "before", false, &[], &[]),
    ("subsequent to", "after", false, &[], &[]),
    ("obtain assistance", "get help", false, &[], &[]),
    ("obtains assistance", "gets help", false, &[], &[]),
    ("obtained assistance", "got help", false, &[], &[]),
    ("obtaining assistance", "getting help", false, &[], &[]),
    ("obtain", "get", true, &[], &[]),
    ("obtains", "gets", true, &[], &[]),
    ("obtained", "got", true, PASSIVE, &[]),
    ("obtaining", "getting", true, NOUN, &[]),
    (
        "assistance",
        "help",
        false,
        &[],
        &["dog", "dogs", "program", "programme"],
    ),
    // Leaving something out on purpose, against a gap someone left.
    ("please omit", "please leave out", true, &[], &[]),
    ("to omit", "to leave out", true, &[], &[]),
    ("must omit", "must leave out", true, &[], &[]),
    ("should omit", "should leave out", true, &[], &[]),
    ("can omit", "can leave out", true, &[], &[]),
    ("may omit", "may leave out", true, &[], &[]),
    ("omits", "misses", true, &[], &[]),
    ("omitted", "missed", true, PASSIVE, &[]),
    ("omitting", "missing", true, NOUN, &[]),
    ("distinguish between", "separate", false, &[], &[]),
    ("distinguishes between", "separates", false, &[], &[]),
    ("distinguishing between", "separating", false, &[], &[]),
    ("distinguish", "separate", true, &[], &[]),
    ("distinguishes", "separates", true, &[], &[]),
    ("distinguishing", "separating", true, NOUN, &[]),
    ("distinguished from", "separated from", false, &[], &[]),
    ("establish that", "show that", false, &[], &[]),
    ("establish whether", "find out whether", false, &[], &[]),
    (
        "establish",
        "set up",
        true,
        &[],
        &["itself", "himself", "herself", "themselves"],
    ),
    (
        "establishes",
        "sets up",
        true,
        &[],
        &["itself", "himself", "herself", "themselves"],
    ),
    (
        "established",
        "set up",
        true,
        PASSIVE,
        &["itself", "himself", "herself", "themselves"],
    ),
    ("establishing", "setting up", true, NOUN, &[]),
    (
        "identify",
        "find",
        true,
        &["uniquely", "label", "badge", "labels", "badges"],
        &[
            "yourself",
            "itself",
            "himself",
            "herself",
            "themselves",
            "you",
        ],
    ),
    (
        "identified",
        "found",
        true,
        PASSIVE,
        &[
            "itself",
            "himself",
            "herself",
            "themselves",
            "him",
            "her",
            "them",
        ],
    ),
    ("identifying", "finding", true, NOUN, &[]),
    ("utilise", "use", true, &[], &[]),
    ("utilises", "uses", true, &[], &[]),
    ("utilised", "used", false, &[], &[]),
    ("utilising", "using", false, &[], &[]),
    ("utilize", "use", true, &[], &[]),
    ("utilizes", "uses", true, &[], &[]),
    ("utilized", "used", false, &[], &[]),
    ("utilizing", "using", false, &[], &[]),
    ("leverage", "use", true, NOUN, &[]),
    ("leverages", "uses", true, &[], &[]),
    ("leveraging", "using", true, NOUN, &[]),
    ("commence", "start", false, &[], &[]),
    ("commences", "starts", false, &[], &[]),
    ("commenced", "started", false, &[], &[]),
    ("commencing", "starting", false, &[], &[]),
    ("purchase", "buy", true, NOUN, &[]),
    ("purchased", "bought", false, &["a", "an", "the"], &[]),
    ("purchasing", "buying", true, NOUN, &[]),
    ("approximately", "about", false, &[], &[]),
    ("numerous", "many", false, &["the", "a"], &[]),
    ("sufficient", "enough", false, &["a", "the", "not"], &[]),
    ("additional", "extra", false, &[], &[]),
    ("demonstrate", "show", true, &[], &[]),
    ("demonstrates", "shows", true, &[], &[]),
    ("demonstrated", "showed", true, PASSIVE, &[]),
    (
        "attempt to",
        "try to",
        false,
        &[
            "a", "an", "the", "this", "that", "his", "her", "our", "your", "their", "any", "no",
            "every", "first", "second", "last",
        ],
        &[],
    ),
    (
        "attempts to",
        "tries to",
        false,
        &[
            "the", "these", "those", "his", "her", "our", "your", "their", "any", "no", "all",
            "many", "some", "of", "repeated",
        ],
        &[],
    ),
    ("attempted to", "tried to", false, &[], &[]),
    ("ensure that", "make sure", false, &[], &[]),
    ("ensures that", "makes sure", false, &[], &[]),
    ("ensured that", "made sure", false, &[], &[]),
    ("ensuring that", "making sure", false, &[], &[]),
    ("regarding", "about", true, &[], &[]),
    ("facilitate", "help with", true, &[], &[]),
    ("facilitates", "helps with", true, &[], &[]),
    ("modify", "change", true, &[], &[]),
    ("modifies", "changes", true, &[], &[]),
    ("modifying", "changing", true, NOUN, &[]),
    (
        "inform",
        "tell",
        true,
        &[],
        &["the", "a", "an", "this", "that", "these", "those", "its"],
    ),
    (
        "informed",
        "told",
        true,
        &[
            "is", "are", "was", "were", "be", "been", "being", "an", "the", "well",
        ],
        &["the", "a", "an", "this", "that", "these", "those", "its"],
    ),
    (
        "individuals",
        "people",
        false,
        &["the", "these", "those", "two", "both"],
        &[],
    ),
    ("primarily", "mainly", false, &[], &[]),
    ("frequently", "often", false, &[], &["asked"]),
    ("a significant", "a big", false, &[], &[]),
];

static SWAP_RES: Lazy<Vec<Regex>> = Lazy::new(|| {
    SWAPS
        .iter()
        .map(|(from, ..)| re(&format!(r"(?i)\b{}\b", from.replace(' ', r"\s+"))))
        .collect()
});

/// Words that open an object: the verb before them is a real verb.
const OBJECT: &[&str] = &[
    "a", "an", "the", "this", "that", "these", "those", "our", "your", "their", "its", "his",
    "her", "my", "any", "all", "each", "every", "some", "no", "new", "more", "clear", "both", "it",
    "them", "him", "us", "you", "me", "which", "who", "what", "where", "why", "how", "whether",
    "other", "another", "many", "several", "most",
];

fn words(text: &str, fixed: &[Range<usize>]) -> String {
    // Ranges move with every edit, so each swap is resolved on the input text.
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    for ((_, to, object, not_before, not_after), re) in SWAPS.iter().zip(SWAP_RES.iter()) {
        for found in re.find_iter(text) {
            let m = found.range();
            let clash = |r: &Range<usize>| r.start < m.end && m.start < r.end;
            if fixed.iter().any(clash) || edits.iter().any(|(r, _)| clash(r)) {
                continue;
            }
            let (prev, next) = (prev_token(text, m.start), next_token(text, m.end));
            let after = bare(next);
            let opens = text[m.end..].starts_with([' ', '\n'])
                && (OBJECT.contains(&after.as_str())
                    || after.starts_with(|c: char| c.is_ascii_digit()));
            // Glued to a hyphen it is part of a compound ("well-established").
            let compound = text[..m.start].ends_with(['-', '/', '_'])
                || text[m.end..].starts_with(['-', '/', '_']);
            // Punctuation cuts the link to the word before.
            let linked = !prev.ends_with([',', '.', ';', ':', '!', '?']);
            if in_name(text, &m)
                || compound
                || (*object && !opens)
                || (linked && not_before.contains(&bare(prev).as_str()))
                || not_after.contains(&after.as_str())
                // "statistically significant" style terms are caught by not_before;
                // a capitalised neighbour makes this one part of a name.
                || (capital(found.as_str()) && capital(next) && !*object)
            {
                continue;
            }
            let new = if capital(found.as_str()) {
                upper_first(to)
            } else {
                to.to_string()
            };
            edits.push((m, new));
        }
    }
    edits.sort_by_key(|(r, _)| r.start);
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for (r, new) in edits {
        out.push_str(&text[last..r.start]);
        agree(&mut out, &new);
        out.push_str(&new);
        last = r.end;
    }
    out.push_str(&text[last..]);
    out
}

/// "a" or "an" at the end of `out`, to suit `next`.
fn agree(out: &mut String, next: &str) {
    let vowel = next.to_lowercase().starts_with(['a', 'e', 'i', 'o'])
        || next.to_lowercase().starts_with("un");
    let word = prev_token(out, out.len()).to_string();
    if !out.ends_with(' ') {
        return;
    }
    let fixed = match (word.as_str(), vowel) {
        ("a", true) => "an",
        ("A", true) => "An",
        ("an", false) => "a",
        ("An", false) => "A",
        _ => return,
    };
    out.truncate(out.len() - word.len() - 1);
    out.push_str(fixed);
    out.push(' ');
}

// ---- cliches

static OPENER: Lazy<Regex> = Lazy::new(|| {
    re(concat!(
        r"(?i)\b(?:",
        r"(?:it['\u{2019}]?s|it is) (?:also )?(?:worth (?:noting|mentioning|pointing out)|important to (?:note|remember|understand)|crucial to (?:note|remember)) that,?",
        r"|(?:importantly|notably|crucially|needless to say|in conclusion|in summary|to summarize|to summarise|in short|in essence|at the end of the day|moving forward|ultimately|that being said|all in all|in the current situation|in today['\u{2019}]s (?:[a-z-]+[ ,]+){0,3}(?:world|landscape|environment|age|era)),",
        r"|it goes without saying that",
        r")\s+(\S)"
    ))
});
static JOINER: Lazy<Regex> = Lazy::new(|| {
    re(
        r"(?i)\b(furthermore|moreover|additionally|in addition|therefore|consequently|as a result|however|nevertheless|nonetheless),\s+(\S+)",
    )
});
static PHRASE: Lazy<Regex> = Lazy::new(|| {
    re(
        r"(?i)\b(delves? into|delved into|delving into|dives? deep into|plays an? (?:crucial|key|vital|pivotal|critical|significant|important) role in)\b",
    )
});

fn cliches(text: &str, fixed: &[Range<usize>]) -> String {
    let out = swap(text, fixed, &OPENER, |c, m| {
        let next = c.get(1)?.as_str();
        sentence_initial(text, m.start).then(|| {
            if capital(&c[0]) {
                upper_first(next)
            } else {
                next.to_string()
            }
        })
    });
    let fixed = fixed_ranges(&out, &[]);
    let joined = swap(&out, &fixed, &JOINER, |c, m| {
        if !sentence_initial(&out, m.start) || !capital(&c[1]) {
            return None;
        }
        let to = match c[1].to_lowercase().as_str() {
            "therefore" | "consequently" | "as a result" => "So",
            "however" | "nevertheless" | "nonetheless" => "But",
            _ => "Also,",
        };
        Some(format!("{to} {}", &c[2]))
    });
    let fixed = fixed_ranges(&joined, &[]);
    swap(&joined, &fixed, &PHRASE, |c, m| {
        if in_name(&joined, &m) {
            return None;
        }
        let low = c[1].to_lowercase();
        let to = if low.starts_with("plays") {
            "matters a lot for"
        } else if low.starts_with("delves") || low.starts_with("dives") {
            "looks at"
        } else if low.starts_with("delved") {
            "looked at"
        } else if low.starts_with("delving") {
            "looking at"
        } else {
            "look at"
        };
        Some(if capital(&c[0]) {
            upper_first(to)
        } else {
            to.into()
        })
    })
}

// ---- dashes

static DASH: Lazy<Regex> =
    Lazy::new(|| re(r"[ \t]*\u{2014}[ \t]*|[ \t]+\u{2013}[ \t]+|[ \t]+--[ \t]+"));

/// "it counts \u{2014} she cannot walk far \u{2014} and checks": with commas the
/// aside would take over the verb after it.
static DASH_PAIR: Lazy<Regex> = Lazy::new(|| {
    re(r"(\w)[ \t]*\u{2014}[ \t]*([^\u{2014}.!?;:()\n]+?)[ \t]*\u{2014}[ \t]*(and|or) ")
});

fn dashes(text: &str, fixed: &[Range<usize>], spans: &[String]) -> String {
    let aside = swap(text, fixed, &DASH_PAIR, |c, _| {
        Some(format!("{} ({}) {} ", &c[1], &c[2], &c[3]))
    });
    let (text, fixed) = (aside.as_str(), &fixed_ranges(&aside, spans));
    swap(text, fixed, &DASH, |_, m| {
        let line = text[..m.start].rsplit('\n').next().unwrap_or("");
        let (before, after) = (line.chars().next_back()?, text[m.end..].chars().next()?);
        // Attribution lines, empty table cells and number ranges.
        if after == '\n'
            || line.trim_start().starts_with('|')
            || line.trim().is_empty()
            || (before.is_ascii_digit() && after.is_ascii_digit())
        {
            return None;
        }
        let item = line.trim_start();
        let label = item
            .strip_prefix("- ")
            .or_else(|| item.strip_prefix("* "))
            .is_some_and(|l| l.split_whitespace().count() <= 4 && !l.contains([',', ':', '.']));
        // "at 2 p.m. \u{2014} bring lamps" still needs a mark.
        let dotted = DOTTED.is_match(line) && !line.ends_with("..");
        Some(
            if !dotted && before.is_ascii_punctuation() && ",;:.!?".contains(before) {
                " "
            } else if label {
                ": "
            } else {
                ", "
            }
            .to_string(),
        )
    })
}

// ---- and -> +

static AND: Lazy<Regex> = Lazy::new(|| re(r",? and "));
const FIXED_PAIRS: &[&str] = &[
    "terms and conditions",
    "null and void",
    "cease and desist",
    "goods and services",
    "health and safety",
    "research and development",
    "profit and loss",
    "rules and regulations",
    "law and order",
    "aid and abet",
    "breaking and entering",
    "assault and battery",
    "will and testament",
    "pros and cons",
    "up and running",
    "back and forth",
    "nuts and bolts",
    "by and large",
    "each and every",
    "trial and error",
    "black and white",
    "supply and demand",
];

fn plus(text: &str, fixed: &[Range<usize>]) -> String {
    swap(text, fixed, &AND, |_, m| {
        // One to a clause: "warmer + livelier and brings out the glow".
        let from = text[..m.start].rfind([',', ';', ':', '.', '(', '\n']);
        let clause = &text[from.unwrap_or(0)..m.start];
        // ", and" is one match; its "and" alone is no second chance.
        if clause.contains(" and ") || clause.contains(" + ") || text[..m.start].ends_with(',') {
            return None;
        }
        // "do not feed ducks, or leave rubbish, and be kind"
        let from = text[..m.start].rfind([';', ':', '.', '!', '?', '(', '\n']);
        let sentence = &text[from.unwrap_or(0)..m.start];
        if BAN.is_match(clause) || BAN.is_match(sentence) && sentence.contains(" or ") {
            return text[m.start..].starts_with(',').then(|| ", ".to_string());
        }
        let (prev, next) = (prev_token(text, m.start), next_token(text, m.end));
        let (a, b) = (bare(prev), bare(next));
        let number = |w: &str, t: &str| {
            t.contains(|c: char| c.is_ascii_digit()) || word_value(w).is_some() || w == "hundred"
        };
        let company = [
            "sons",
            "co",
            "company",
            "partners",
            "associates",
            "daughters",
        ];
        if a.is_empty()
            || b.is_empty()
            || a == b
            || ["so", "neither", "then", "another"].contains(&b.as_str())
            || AND_FIRST.contains(&b.as_str())
            || ["try", "go", "come", "wait", "between"].contains(&a.as_str())
            || number(&a, prev)
            || number(&b, next)
            || (capital(prev) && (capital(next) || company.contains(&b.as_str())))
            || FIXED_PAIRS.contains(&format!("{a} and {b}").as_str())
        {
            return None;
        }
        Some(" + ".into())
    })
}

// ---- count

static SERIES: Lazy<Regex> = Lazy::new(|| {
    re(
        r"\b([A-Za-z][A-Za-z-]*) 1(?:, [A-Za-z][A-Za-z-]* \d+)+,? (?:and|&|\+) [A-Za-z][A-Za-z-]* \d+\b",
    )
});
static ITEM: Lazy<Regex> = Lazy::new(|| re(r"([A-Za-z][A-Za-z-]*) (\d+)"));
/// References a reader looks up by number.
const LOOKUP: &[&str] = &[
    "section",
    "clause",
    "article",
    "appendix",
    "annex",
    "schedule",
    "table",
    "figure",
    "chapter",
    "page",
    "line",
    "paragraph",
    "rule",
    "level",
    "tier",
    "type",
];

/// Only a full run from 1, whose items are named nowhere else.
fn count(text: &str, fixed: &[Range<usize>]) -> String {
    swap(text, fixed, &SERIES, |c, m| {
        let name = &c[1];
        let low = name.to_lowercase();
        let items: Vec<(String, usize)> = ITEM
            .captures_iter(&c[0])
            .filter_map(|i| Some((i[1].to_string(), i[2].parse().ok()?)))
            .collect();
        let run = items
            .iter()
            .enumerate()
            .all(|(k, (n, v))| n == name && *v == k + 1);
        let elsewhere = ITEM.captures_iter(text).any(|i| {
            let r = i.get(0).expect("whole match").range();
            i[1].eq_ignore_ascii_case(name) && (r.start < m.start || r.end > m.end)
        });
        let decimal = text[m.end..].starts_with('.')
            && text[m.end + 1..].starts_with(|c: char| c.is_ascii_digit());
        if !run
            || items.len() < 3
            || elsewhere
            || decimal
            || LOOKUP.contains(&low.as_str())
            || MONTHS.split('|').any(|x| x == name)
        {
            return None;
        }
        let plural = if name.starts_with(char::is_uppercase) {
            name.to_string()
        } else if low.ends_with(['s', 'x']) || low.ends_with("ch") || low.ends_with("sh") {
            format!("{name}es")
        } else {
            format!("{name}s")
        };
        Some(format!("{} {plural}", items.len()))
    })
}

// ---- full stops

/// Longest text, in words, that loses its closing stops; longer ones read as prose.
const CHAT_WORDS: usize = 150;

static ITEM_LINE: Lazy<Regex> = Lazy::new(|| re(r"^\s*(?:[-*+]|\d+[.)])\s"));
/// "5 p.m.", "e.g.", "...": the stop belongs to the word.
static DOTTED: Lazy<Regex> = Lazy::new(|| re(r"(?:\b[A-Za-z]\.[A-Za-z]|\.)\.$"));

fn stops(text: &str, fixed: &[Range<usize>]) -> String {
    if text.split_whitespace().count() > CHAT_WORDS {
        return text.to_string();
    }
    let free = |at: usize| !fixed.iter().any(|r| r.start <= at && at < r.end);
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (k, line) in lines.iter().enumerate() {
        let start = at;
        at += line.len();
        let body = line.trim_end();
        let next = lines.get(k + 1).map_or("", |n| n.trim());
        let ends = next.is_empty() || ITEM_LINE.is_match(line);
        // A line that starts fixed is code, a heading or a quote throughout.
        if ends
            && body.ends_with('.')
            && !DOTTED.is_match(body)
            && free(start)
            && free(start + body.len() - 1)
        {
            out.push_str(&body[..body.len() - 1]);
            out.push_str(&line[body.len()..]);
        } else {
            out.push_str(line);
        }
    }
    out
}
/// Share of English function words, for text whose language was not named.
pub fn looks_english(text: &str) -> bool {
    let words: Vec<String> = text.split_whitespace().map(bare).collect();
    let hits = words
        .iter()
        .filter(|w| FUNCTION_WORDS.contains(&w.as_str()))
        .count();
    hits >= 2 && hits * 5 >= words.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(rule: Rule, text: &str) -> String {
        apply(text, &[rule], &[]).unwrap()
    }
    fn same(rule: Rule, cases: &[&str]) {
        for c in cases {
            assert_eq!(run(rule, c), *c, "{}", rule.name());
        }
    }
    fn turns(rule: Rule, cases: &[(&str, &str)]) {
        for (from, to) in cases {
            assert_eq!(run(rule, from), *to, "{}", rule.name());
        }
    }

    #[test]
    fn glued_sentences_get_a_semicolon() {
        for (from, to) in [
            (
                "After that, changes cost a $45 late fee plus any fare difference, for help, email help@acme.test",
                "After that, changes cost a $45 late fee plus any fare difference; for help, email help@acme.test",
            ),
            (
                "Get back to me in early October, we start planning Q1 then",
                "Get back to me in early October; we start planning Q1 then",
            ),
            (
                "27 rows got skipped for missing codes, I'll look at those today",
                "27 rows got skipped for missing codes; I'll look at those today",
            ),
            (
                "Response B is the better letter, it sticks to the job",
                "Response B is the better letter; it sticks to the job",
            ),
            (
                "Response A clearly beats Response B, it traces the 4 errors",
                "Response A clearly beats Response B; it traces the 4 errors",
            ),
            ("Don't use the taps then, call Dana with questions", "Don't use the taps then; call Dana with questions"),
        ] {
            assert_eq!(apply(from, &[Rule::Splices], &[]).unwrap(), to);
        }
        for same in [
            "If you can cover 8 to 4 for me, I'm free Sunday",
            "Maya, I snapped a pole on the tent",
            "While I led the squad, we met every morning",
            "When it's in, or it's late, call Dana",
            "Until then, call Dana",
            "It's late, I think",
            "At 540 words, it runs a bit long",
            "Most weeks in the spring, it opens early",
            "We need the tent, the pole and the pegs",
            "\"It is late, we should go,\" Dana said",
        ] {
            assert_eq!(apply(same, &[Rule::Splices], &[]).unwrap(), same);
        }
    }

    #[test]
    fn sentences_run_together() {
        turns(
            Rule::Joins,
            &[
                (
                    "Row C closes at 7:30; call Marta with questions.",
                    "Row C closes at 7:30, call Marta with questions.",
                ),
                (
                    "The workshop moved to March 26. It's in the Cedar Room, and lunch is free.",
                    "The workshop moved to March 26, it's in the Cedar Room and lunch is free.",
                ),
                (
                    "The lid jams a lot. I sent it back, but the refund is late.",
                    "The lid jams a lot, I sent it back but the refund is late.",
                ),
            ],
        );
        same(
            Rule::Joins,
            &[
                "If it rains, stay inside; bring a coat",
                "Call Dana if the lift stops; use the stairs",
                "If you're late, call Dana. It opens at 9.",
                "On the team: Ann Lee, lead; Bob Rao, tester; Cy Poe, writer",
                "Rooms 12; 14 and 16",
                "1) Unplug it; 2) pull the tray",
                "1. It opens at 9",
                "Doors shut at 9 p.m. They open at 8.",
                "Bring pens, paper, etc. They run out.",
                "He said \"it is late; we should go home now\" twice",
                "Run `a; b` first",
                "Pay by Friday. Tom can help.",
                "Mask the key, or log its ID, and rotate it now",
                "Tell us if it leaks, and bring a towel",
                "Never run here, and keep left",
                "It can backfire, though, and kids tire of it",
            ],
        );
    }

    #[test]
    fn any_plain_start_joins_and_a_name_keeps_its_capital() {
        let source = "Refit the wheel. Tickets are free. Ask Tom Reed. Zorin sends it.";
        for (from, to) in [
            (
                "Doors open at 9. Tickets are free. Refit the wheel.",
                "Doors open at 9, tickets are free, refit the wheel.",
            ),
            (
                "Doors open at 9. Tom Reed has the tickets now.",
                "Doors open at 9, Tom Reed has the tickets now.",
            ),
            (
                "Send the form. If it fails, call Dana.",
                "Send the form and if it fails, call Dana.",
            ),
            (
                "The van broke down. On Monday we close.",
                "The van broke down and on Monday we close.",
            ),
            (
                "The scan was slow. Response B found the index.",
                "The scan was slow, Response B found the index.",
            ),
        ] {
            let got = apply_from(source, from, &[Rule::Joins], &[]).unwrap();
            assert_eq!(got, to);
        }
        for same in [
            "Doors open at 9. Zorin sends it.",
            "Send the form. Unless it fails, stay home.",
            "Send the form or call. If it fails, ask Dana.",
            "If it fails, call Dana. If it works, stay.",
            "See you at the door. Tom Reed",
        ] {
            let got = apply_from(source, same, &[Rule::Joins], &[]).unwrap();
            assert_eq!(got, same);
        }
    }

    #[test]
    fn a_dash_after_a_dotted_time_turns_into_a_comma() {
        turns(
            Rule::Dashes,
            &[(
                "It runs to 2 p.m. \u{2014} bring lamps",
                "It runs to 2 p.m., bring lamps",
            )],
        );
    }

    #[test]
    fn short_forms_are_written_out() {
        turns(
            Rule::Expand,
            &[
                (
                    "It's late and we can't go, they won't wait",
                    "It is late and we cannot go, they will not wait",
                ),
                (
                    "That\u{2019}s fine, I'm in, you'll see they're here, we've time",
                    "That is fine, I am in, you will see they are here, we have time",
                ),
                (
                    "Let out any air that's left, then rest. Use what that's left over",
                    "Let out any air that is left, then rest. Use what that is left over",
                ),
                (
                    "The van that's left the yard, it's left early",
                    "The van that has left the yard, it has left early",
                ),
                (
                    "It's been slow and he's already left",
                    "It has been slow and he has already left",
                ),
                (
                    "Volunteers'll help, don't bring food",
                    "Volunteers will help, do not bring food",
                ),
            ],
        );
        same(
            Rule::Expand,
            &[
                "Why don't you call",
                "It is open, isn't it",
                "Ana's plan and the team's list",
                "Let's go, I'd wait",
                "She said \"it's late and we can't stay\" twice",
            ],
        );
    }

    #[test]
    fn times_and_weekdays_are_short() {
        turns(
            Rule::Times,
            &[
                (
                    "Open 9:00 a.m. to 5:30 p.m. daily",
                    "Open 9am to 5:30pm daily",
                ),
                (
                    "Doors shut at 9 p.m. Call Dana",
                    "Doors shut at 9pm. Call Dana",
                ),
                (
                    "At 3 p.m. Friday, 4 PM and 6:00 pm",
                    "At 3pm Friday, 4 PM and 6pm",
                ),
                ("Come by 5 p.m.", "Come by 5pm"),
            ],
        );
        same(Rule::Times, &["Room 9 amps up", "At 18:00 we close"]);
        // The source says whether a weekday after the time opens a sentence.
        let text = "Open till 9:15 p.m. Mondays it shuts at 4 p.m.";
        for (source, want) in [
            (
                "It is open until 9:15 p.m. On Mondays, it shuts at 4 p.m.",
                "Open till 9:15pm. Mondays it shuts at 4pm",
            ),
            (
                "It is open until 9:15pm. Mondays are short.",
                "Open till 9:15pm. Mondays it shuts at 4pm",
            ),
            (
                "It is open until 9:15 p.m. Mondays.",
                "Open till 9:15pm Mondays it shuts at 4pm",
            ),
        ] {
            let got = apply_from(source, text, &[Rule::Times], &[]).unwrap();
            assert_eq!(got, want);
        }
        turns(
            Rule::Days,
            &[(
                "We open Monday-Friday, or Saturday January 3, at Noor Market, Wednesday",
                "We open Mon-Fri, or Sat January 3, at Noor Market, Wed",
            )],
        );
        same(
            Rule::Days,
            &[
                "The Black Friday sale",
                "The Sunday Market opens",
                "Friday's shift and Mondays",
            ],
        );
    }

    #[test]
    fn nouns_drop_their_contraction() {
        let run = |t: &str| apply(t, &[Rule::Contractions], &[]).unwrap();
        assert_eq!(
            run("Check the fridge's unplugged"),
            "Check the fridge is unplugged"
        );
        assert_eq!(run("The chute's still open"), "The chute is still open");
        assert_eq!(run("The sync's been blocked"), "The sync has been blocked");
        for same in [
            "It's not here",
            "The team's plan",
            "Everyone's going",
            "Ana's the lead",
        ] {
            assert_eq!(run(same), same);
        }
    }

    #[test]
    fn a_contraction_on_a_number_is_written_out() {
        turns(
            Rule::Contractions,
            &[
                ("$1,290's a lot for that.", "$1,290 is a lot for that."),
                ("Release 7.4'll have it.", "Release 7.4 will have it."),
                ("The first 40've left.", "The first 40 have left."),
            ],
        );
        same(
            Rule::Contractions,
            &[
                "2031's budget is set.",
                "Music of the 1990's the band loved.",
                "She said \"7.4'll have it all for us\" today.",
                "It'll ship and Ana's the lead.",
                "Run `v2's a` now.",
            ],
        );
    }

    #[test]
    fn number_words_become_digits() {
        turns(
            Rule::Numbers,
            &[
                (
                    "We need three chairs and twelve cups.",
                    "We need 3 chairs and 12 cups.",
                ),
                ("Three people came.", "3 people came."),
                ("It took twenty-five minutes.", "It took 25 minutes."),
                (
                    "About three hundred and fifty users left.",
                    "About 350 users left.",
                ),
                ("It cost two thousand dollars.", "It cost 2000 dollars."),
                (
                    "Sold forty thousand units, two million views.",
                    "Sold 40,000 units, 2 million views.",
                ),
                (
                    "a three-day trip with two or three stops",
                    "a 3-day trip with 2 or 3 stops",
                ),
                (
                    "Give it one week, or one hour.",
                    "Give it 1 week, or 1 hour.",
                ),
            ],
        );
    }

    #[test]
    fn number_words_that_are_not_counts_stay() {
        same(
            Rule::Numbers,
            &[
                "No one knew. One of them left.",
                "This one is fine, and one day we will see.",
                "Pick one or two of them.",
                "Turn on two-factor login.",
                "Two thirds voted, and three quarters stayed.",
                "within thirty (30) days",
                "the plan for twenty twenty-five",
                "We booked 24 two-hour slots.",
                "The Seven Sisters are cliffs.",
                "Three Mobile is a carrier.",
                "three point five percent",
                "a nine to five job, a nine-to-five job",
                "She said \"give me three days\" and left.",
                "Set `three = two` first.",
                "# The three rules",
            ],
        );
    }

    #[test]
    fn dates_go_month_first() {
        turns(
            Rule::Dates,
            &[
                ("Due 1 January.", "Due January 1."),
                ("On 14 March 2025 we met.", "On March 14, 2025 we met."),
                ("On the 3rd of June it rained.", "On June 3 it rained."),
                ("the 1 May deadline", "the May 1 deadline"),
                ("Open 2-5 April only.", "Open April 2-5 only."),
                ("from 2 to 5 April", "from April 2 to 5"),
                ("between 1 July and 5 July", "between July 1 and July 5"),
                ("by 9 Dec, please", "by Dec 9, please"),
            ],
        );
    }

    #[test]
    fn text_that_only_looks_like_a_date_stays() {
        same(
            Rule::Dates,
            &[
                "January 1 is a holiday.",
                "Send it to 12 April Road.",
                "He said \"see you on 1 January\".",
                "Closed 5, 6 and 7 March.",
                "Version 2.5 March build",
                "Read https://example.com/1 May first.",
                "Item 45 March",
                "Clause 3 May not apply.",
            ],
        );
    }

    #[test]
    fn long_words_become_short_ones() {
        turns(
            Rule::Words,
            &[
                ("Call us to obtain assistance.", "Call us to get help."),
                ("The report omits the fee.", "The report misses the fee."),
                ("Please omit the header.", "Please leave out the header."),
                (
                    "We distinguish between staff and guests.",
                    "We separate staff and guests.",
                ),
                ("They established a process.", "They set up a process."),
                (
                    "We need to identify the cause.",
                    "We need to find the cause.",
                ),
                (
                    "She identified three gaps, he identified the fourth.",
                    "She identified three gaps, he found the fourth.",
                ),
                ("In order to win, utilize the map.", "To win, use the map."),
                ("It is an additional cost.", "It is an extra cost."),
                ("Approximately 40 people came.", "About 40 people came."),
                (
                    "Ensure that it is off prior to lunch.",
                    "Make sure it is off before lunch.",
                ),
                ("They attempted to call.", "They tried to call."),
            ],
        );
    }

    #[test]
    fn fixed_uses_of_long_words_stay() {
        same(
            Rule::Words,
            &[
                "The firm was established in 1990.",
                "An established practice, a well-established rule.",
                "a distinguished guest",
                "He identified as a runner. Please identify yourself.",
                "The badge has identifying information.",
                "The first attempt to call failed.",
                "They have leverage over the price.",
                "the purchase price",
                "We need informed consent.",
                "See the frequently asked questions.",
                "The clause says \"in order to obtain assistance\".",
                "Run `utilize the_map` now.",
                "the Purchase The Future fund",
                "Terms to Obtain Assistance",
            ],
        );
    }

    #[test]
    fn stock_phrases_go() {
        turns(
            Rule::Cliches,
            &[
                ("It is worth noting that fees rise.", "Fees rise."),
                (
                    "It passed. Importantly, nobody quit.",
                    "It passed. Nobody quit.",
                ),
                ("In short, it works.", "It works."),
                ("In today's fast-paced world, people rush.", "People rush."),
                (
                    "However, it broke. Therefore, we stopped.",
                    "But it broke. So we stopped.",
                ),
                ("Moreover, it rained.", "Also, it rained."),
                ("We delve into the data.", "We look at the data."),
                (
                    "Sleep plays a crucial role in health.",
                    "Sleep matters a lot for health.",
                ),
            ],
        );
        same(
            Rule::Cliches,
            &[
                "He put it in short, plain words.",
                "The fix, however, broke it.",
                "She said, \"In short, it works.\"",
                "It ultimately failed.",
            ],
        );
    }

    #[test]
    fn em_dashes_go() {
        turns(
            Rule::Dashes,
            &[
                (
                    "The test \u{2014} our first \u{2014} failed.",
                    "The test, our first, failed.",
                ),
                ("It broke\u{2014}again.", "It broke, again."),
                (
                    "It starts with the limit\u{2014}she cannot walk far\u{2014}and checks the lifts",
                    "It starts with the limit (she cannot walk far) and checks the lifts",
                ),
                ("- Backup \u{2014} runs at night", "- Backup: runs at night"),
            ],
        );
        same(
            Rule::Dashes,
            &[
                "pages 3\u{2013}5 and 3\u{2014}5",
                "| a | \u{2014} |",
                "\u{2014} Dana",
                "He said \"wait \u{2014} no\".",
                "run `a -- b`",
                "a well-known fix",
            ],
        );
    }

    #[test]
    fn the_stop_that_ends_a_paragraph_or_an_item_goes() {
        turns(
            Rule::Stops,
            &[
                (
                    "Gate 7.4 is shut. Call Dr. Reid first.\n\nThanks for waiting.\n",
                    "Gate 7.4 is shut. Call Dr. Reid first\n\nThanks for waiting\n",
                ),
                (
                    "Steps:\n- Stop it. Then wait.\n- Start it.",
                    "Steps:\n- Stop it. Then wait\n- Start it",
                ),
                (
                    "The gate is shut.\nUse the west door.",
                    "The gate is shut.\nUse the west door",
                ),
            ],
        );
        same(
            Rule::Stops,
            &[
                "Back at 5 p.m.",
                "Well...",
                "Can you come?",
                "She said \"It is shut. Go home.\"",
                "> Quoted. Line.",
                "| a. | b. |",
                "```\nOne. Two.\n```",
            ],
        );
        let long = "The gate is shut today. ".repeat(31);
        assert_eq!(run(Rule::Stops, long.trim()), long.trim());
    }
    #[test]
    fn and_becomes_plus_between_ordinary_words() {
        turns(
            Rule::Plus,
            &[
                ("bread and milk", "bread + milk"),
                ("bread, eggs, and milk", "bread, eggs + milk"),
                (
                    "It is warm and light and lasts, bright and cheap",
                    "It is warm + light and lasts, bright + cheap",
                ),
                (
                    "Sign it and if it fails, call",
                    "Sign it and if it fails, call",
                ),
                (
                    "Use the year, month + day, and add a test",
                    "Use the year, month + day, and add a test",
                ),
                (
                    "Do not feed ducks, fly kites, or leave rubbish, and be kind",
                    "Do not feed ducks, fly kites, or leave rubbish, be kind",
                ),
                (
                    "Don't run, and keep left. Bring tea and cake",
                    "Don't run, keep left. Bring tea + cake",
                ),
                ("Do not open it and leave", "Do not open it and leave"),
            ],
        );
        same(
            Rule::Plus,
            &[
                "Marks and Spencer",
                "Baker and sons",
                "Accept the terms and conditions.",
                "between 3 and 5",
                "again and again",
                "apples, pears and so on",
                "He said \"bread and milk\".",
                "And we left.",
                "Research and Development",
            ],
        );
    }

    #[test]
    fn a_full_numbered_run_becomes_a_count() {
        turns(
            Rule::Count,
            &[
                (
                    "Falcon 1, Falcon 2 and Falcon 3 failed.",
                    "3 Falcon failed.",
                ),
                (
                    "We ran test 1, test 2, test 3 and test 4.",
                    "We ran 4 tests.",
                ),
            ],
        );
        same(
            Rule::Count,
            &[
                "Falcon 1, Falcon 2 and Falcon 4 failed.",
                "Falcon 2, Falcon 3 and Falcon 4 failed.",
                "Falcon 1, Falcon 2 and Falcon 3 ran. Falcon 2 failed.",
                "Section 1, Section 2 and Section 3 apply.",
                "Falcon 1, Heron 2 and Falcon 3 failed.",
                "Falcon 1 and Falcon 2 failed.",
                "May 1, May 2 and May 3",
            ],
        );
    }

    #[test]
    fn marks_go() {
        turns(
            Rule::Marks,
            &[
                (
                    "It\u{2019}s \u{201C}fine\u{201D} now.",
                    "It's \"fine\" now.",
                ),
                ("**Note:** the **gate** is shut.", "Note: the gate is shut."),
                ("One.\n\n---\n\nTwo.", "One.\n\nTwo."),
            ],
        );
        same(
            Rule::Marks,
            &[
                "---\ntitle: x\n---\n\nText.",
                "A heading\n---\ntext",
                "```\nx\n\n---\n**y**\n```",
                "2**3**4",
                "call `f(**kw)` or **kw and **more",
                "| a | b |\n|---|---|",
                "say `\u{201C}hi\u{201D}`",
            ],
        );
    }

    #[test]
    fn a_repeated_line_goes() {
        turns(
            Rule::Repeats,
            &[(
                "The gate on the east side is shut.\n\nUse the west door.\n\nThe gate on the east side is shut.",
                "The gate on the east side is shut.\n\nUse the west door.",
            )],
        );
        same(
            Rule::Repeats,
            &[
                "Yes.\nNo.\nYes.",
                "The gate on the east side is shut.\nThe gate on the west side is shut.",
                "| a b c d e f |\n| a b c d e f |",
                "```\nset a b c d e f\nset a b c d e f\n```",
            ],
        );
    }

    #[test]
    fn thousands_lose_their_commas() {
        turns(
            Rule::Commas,
            &[
                ("Sold 48,200 seats.", "Sold 48200 seats."),
                ("It cost $1,250.50 in all.", "It cost $1250.50 in all."),
                ("1,204,500 views", "1204500 views"),
            ],
        );
        same(
            Rule::Commas,
            &[
                "rooms 1,2 and 3",
                "He said \"about 48,200 seats\".",
                "`1,250`",
                "code 0,125",
                "in May 2025, 300 people came",
                "12,34,567",
            ],
        );
    }

    #[test]
    fn preserve_patterns_are_kept() {
        let keep = ["three wise".to_string()];
        assert_eq!(
            apply("the three wise men and three kids", &[Rule::Numbers], &keep).unwrap(),
            "the three wise men and 3 kids"
        );
    }

    #[test]
    fn numbers_and_names_survive_every_rule() {
        let text = "On 14 March 2025 Dana Reid paid $1,250 for three seats, and Lee Park, who \
            identified the 2 gaps, went to Marks and Spencer at 09:30 \u{2014} see INC-204.";
        let out = apply(text, ALL, &[]).unwrap();
        assert_eq!(
            crate::core::facts::missing_facts(text, &out),
            Vec::<String>::new(),
            "{out}"
        );
    }

    #[test]
    fn rule_names_parse() {
        let names = |s: &str| s.split(',').map(String::from).collect::<Vec<_>>();
        assert_eq!(
            parse(&names("words,dates")).unwrap(),
            [Rule::Dates, Rule::Words]
        );
        assert_eq!(parse(&names("all")).unwrap(), ALL);
        assert!(parse(&names("none")).unwrap().is_empty());
        assert!(parse(&names("wrods")).is_err());
    }

    #[test]
    fn english_is_told_from_other_languages() {
        assert!(looks_english("The cat sat on the mat and it was fine."));
        assert!(!looks_english("Le chat est sur la table avec une pomme."));
    }
}
