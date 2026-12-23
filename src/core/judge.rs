//! Meaning check of a rewrite candidate: an LLM judge lists where it departs
//! from the source, and this module keeps the findings that count.

use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct Finding {
    kind: String,
    #[serde(default)]
    original: String,
    #[serde(default)]
    rewrite: String,
    #[serde(default)]
    why: String,
    /// Absent counts as serious.
    #[serde(default = "yes")]
    serious: bool,
}

fn yes() -> bool {
    true
}

/// Serious errors in the judge's answer, one line each; empty when the rewrite
/// passes. A finding must quote words that are really there. `Err` is why the
/// answer is unusable.
pub fn parse(raw: &str, original: &str, rewrite: &str) -> Result<Vec<String>, String> {
    let start = raw
        .find(['[', '{'])
        .ok_or("no JSON in the judge's answer")?;
    let json = &raw[start..];
    // Some models drop the brackets around a single finding.
    let findings: Vec<Finding> = if json.starts_with('{') {
        first_json(json).map(|f| vec![f])
    } else {
        first_json(json)
    }
    .map_err(|e| format!("bad JSON in the judge's answer: {e}"))?;
    let (original, rewrite) = (letters(original), letters(rewrite));
    Ok(findings
        .into_iter()
        .filter(|f| f.serious)
        .filter_map(|f| {
            let in_original = quotes(&original, &f.original);
            let in_rewrite = quotes(&rewrite, &f.rewrite);
            // Judges also report as missing or added what both texts say.
            let kept = quotes(&rewrite, &f.original);
            let had = quotes(&original, &f.rewrite);
            let (what, grounded) = match f.kind.trim().to_lowercase().as_str() {
                "dropped" => (format!("dropped: {:?}", f.original), in_original && !kept),
                "invented" => (format!("invented: {:?}", f.rewrite), in_rewrite && !had),
                "contradiction" => (
                    format!("contradiction: {:?} became {:?}", f.original, f.rewrite),
                    in_original && in_rewrite && !(kept && had),
                ),
                _ => return None,
            };
            let why = f.why.trim();
            grounded.then(|| match why {
                "" => what,
                _ => format!("{what} ({why})"),
            })
        })
        .collect())
}

/// The JSON value `text` starts with, whatever follows it.
fn first_json<'a, T: Deserialize<'a>>(text: &'a str) -> serde_json::Result<T> {
    T::deserialize(&mut serde_json::Deserializer::from_str(text))
}

/// Whether every part of `quote` (split at ellipses) is in `text`, which has
/// been through [`letters`]. An empty quote is in nothing.
fn quotes(text: &str, quote: &str) -> bool {
    let quote = quote.replace('\u{2026}', "...");
    let mut parts = quote
        .split("...")
        .map(letters)
        .filter(|p| !p.is_empty())
        .peekable();
    parts.peek().is_some() && parts.all(|p| text.contains(&p))
}

/// Lowercase letters and digits only: judges tidy markup, spacing and quotes.
fn letters(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGINAL: &str = "**Late claims** require written approval from your department head. Peregrine Okonjo-Hale approves the request before booking. Led by instructor Thaddeus Vellacourt.";

    fn check(rewrite: &str, answer: serde_json::Value) -> Vec<String> {
        parse(&answer.to_string(), ORIGINAL, rewrite).unwrap()
    }

    #[test]
    fn real_misses_become_reasons() {
        let swapped = check(
            "Staff must authorise Peregrine Okonjo-Hale before booking.",
            serde_json::json!([{
                "kind": "contradiction",
                "original": "Peregrine Okonjo-Hale approves the request",
                "rewrite": "Staff must authorise Peregrine Okonjo-Hale",
                "why": "approver swapped",
                "serious": true
            }]),
        );
        assert_eq!(
            swapped,
            ["contradiction: \"Peregrine Okonjo-Hale approves the request\" became \"Staff must authorise Peregrine Okonjo-Hale\" (approver swapped)"]
        );
        let promised = check(
            "Late claims will be approved in writing by the department head.",
            serde_json::json!([{
                "kind": "contradiction",
                "original": "Late claims require written approval",
                "rewrite": "Late claims will be approved in writing",
                "serious": true
            }]),
        );
        assert_eq!(promised.len(), 1);
        let founder = check(
            "Welcome to our new founder, Thaddeus Vellacourt.",
            serde_json::json!([{
                "kind": "invented", "original": "", "rewrite": "our new founder", "why": "not a founder"
            }]),
        );
        assert_eq!(founder, ["invented: \"our new founder\" (not a founder)"]);
    }

    #[test]
    fn nuances_and_unfounded_findings_do_not_reject() {
        let faithful = "Your department head has to approve a late claim in writing.";
        for finding in [
            serde_json::json!({"kind": "contradiction", "original": "require", "rewrite": "has to", "serious": false}),
            serde_json::json!({"kind": "invented", "rewrite": "a new founder", "serious": true}),
            serde_json::json!({"kind": "dropped", "original": "within 30 days", "serious": true}),
            serde_json::json!({"kind": "contradiction", "original": "require", "rewrite": "", "serious": true}),
            // Both texts say it.
            serde_json::json!({"kind": "invented", "rewrite": "department head", "serious": true}),
            serde_json::json!({"kind": "dropped", "original": "your department head", "serious": true}),
            serde_json::json!({"kind": "contradiction", "original": "approval", "rewrite": "department head", "serious": true}),
            serde_json::json!({"kind": "contradiction", "original": "department head", "rewrite": "department head", "serious": true}),
            serde_json::json!({"kind": "tone", "original": "require", "rewrite": "has to", "serious": true}),
        ] {
            assert!(
                check(faithful, serde_json::json!([finding])).is_empty(),
                "{finding}"
            );
        }
    }

    #[test]
    fn quotes_tolerate_markup_and_ellipses() {
        let dropped = check(
            "Claims are due.",
            serde_json::json!([{"kind": "dropped", "original": "Late claims require ... department head", "serious": true}]),
        );
        assert_eq!(dropped.len(), 1);
    }

    #[test]
    fn answers_are_read_leniently_or_refused() {
        assert_eq!(parse("```json\n[]\n```", "a", "b"), Ok(Vec::new()));
        let lone = r#"{"kind": "invented", "rewrite": "b"} Done."#;
        assert_eq!(parse(lone, "a", "b").unwrap().len(), 1);
        assert!(parse("Looks fine to me.", "a", "b").is_err());
        assert!(parse("] [", "a", "b").is_err());
        assert!(parse("[not json]", "a", "b").is_err());
    }
}
