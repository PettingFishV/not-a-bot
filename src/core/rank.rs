//! Ranks the runs of one text when no detector is at hand.
//!
//! A linear model over six counts, fitted to the mean of four local detectors
//! on repeated rewrites of 58 short English texts. It only tells runs of the
//! same text apart: the number is a rank, not a probability.

use crate::core::scoring::Scorer;
use async_trait::async_trait;
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::HashSet;

pub const NAME: &str = "built-in";

/// Stretches the small differences between runs over the 0-1 range.
const SCALE: f64 = 4.0;

static WORD: Lazy<Regex> = Lazy::new(|| Regex::new(r"[a-z0-9'\u{2019}]+").unwrap());
static STOP: Lazy<Regex> = Lazy::new(|| Regex::new(r"[.!?](?:\s|$)").unwrap());

const BE: &[&str] = &["is", "are", "was", "were", "be", "been"];
const PREPOSITIONS: &[&str] = &["of", "in", "on", "at", "for", "with", "by", "from", "to"];
const PEOPLE: &[&str] = &["i", "we", "you", "my", "our", "your", "me", "us"];

pub struct BuiltIn {
    /// Every run of four words in the source.
    source: HashSet<String>,
}

impl BuiltIn {
    pub fn new(source: &str) -> Self {
        Self {
            source: fours(&words(source)).into_iter().collect(),
        }
    }

    pub fn rank(&self, text: &str) -> f64 {
        let words = words(text);
        if words.is_empty() {
            return 1.0;
        }
        let per_hundred = |n: usize| 100.0 * n as f64 / words.len() as f64;
        // "I'm" and "we'll" name a person too.
        let share = |set: &[&str]| {
            per_hundred(
                words
                    .iter()
                    .filter(|w| set.contains(&w.split(['\'', '\u{2019}']).next().unwrap_or("")))
                    .count(),
            )
        };
        let runs = fours(&words);
        let copied = runs.iter().filter(|r| self.source.contains(*r)).count() as f64
            / runs.len().max(1) as f64;
        let sum = 0.1193 * copied
            + 0.0122 * STOP.find_iter(text).count() as f64
            + 0.0125 * per_hundred(text.matches('(').count())
            + 0.0073 * share(PEOPLE)
            - 0.0092 * share(BE)
            - 0.0026 * share(PREPOSITIONS);
        (0.3 + SCALE * sum).clamp(0.0, 1.0)
    }
}

#[async_trait]
impl Scorer for BuiltIn {
    fn name(&self) -> &str {
        NAME
    }
    async fn score(&self, text: &str) -> Result<f64, String> {
        Ok(self.rank(text))
    }
}

fn words(text: &str) -> Vec<String> {
    let text = text.to_lowercase();
    WORD.find_iter(&text)
        .map(|m| m.as_str().to_string())
        .collect()
}

fn fours(words: &[String]) -> Vec<String> {
    words.windows(4).map(|w| w.join(" ")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reworded_run_ranks_below_a_copy() {
        let source = "The lift will be out of service on Monday. Please use the stairs.";
        let ranker = BuiltIn::new(source);
        let copy = ranker.rank(source);
        let reworded = ranker.rank("Lift's out Monday, so take the stairs");
        assert!(reworded < copy, "{reworded} {copy}");
        for text in ["", "x", "((((", source] {
            assert!((0.0..=1.0).contains(&ranker.rank(text)), "{text}");
        }
    }
}
