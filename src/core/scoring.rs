//! Best-of selection among rewrite candidates and the preset ladder behind
//! `targetScore`. Meaning outranks facts, and facts outrank detector scores.

use crate::core::config::Settings;
use crate::core::engine::RewriteOutcome;
use crate::core::error::{Error, Result};
use crate::core::types::{Candidate, DetectorScore, RewriteRequest, RewriteResponse};
use async_trait::async_trait;
use futures::StreamExt;
use std::cmp::Ordering;
use std::future::Future;
use std::path::Path;
use std::time::Instant;

pub const MAX_BEST_OF: u8 = 10;
pub const MAX_REFINE: u8 = 5;
/// Runs `strong` makes when the request sets no `bestOf`.
pub const STRONG_BEST_OF: u8 = 5;

#[async_trait]
pub trait Scorer: Send + Sync {
    /// Program name for the response; never its arguments.
    fn name(&self) -> &str;
    /// AI-likeness in [0,1], higher = more AI-like. `Err` is a short reason.
    async fn score(&self, text: &str) -> std::result::Result<f64, String>;
    /// Scores of `texts`, in order. One at a time unless the scorer can do
    /// better: a local detector may hold gigabytes of model per process.
    async fn score_all(&self, texts: &[&str]) -> Vec<std::result::Result<f64, String>> {
        let mut out = Vec::with_capacity(texts.len());
        for text in texts {
            out.push(self.score(text).await);
        }
        out
    }
}

/// Compares a finished run with the source text.
#[async_trait(?Send)]
pub trait MeaningCheck {
    /// Reasons to reject the run, empty when it keeps the meaning. `None` when
    /// there is nothing to ask, `Err` with a short reason when asking failed.
    async fn check(
        &self,
        original: &RewriteRequest,
        run: &RewriteResponse,
    ) -> Option<std::result::Result<Vec<String>, String>>;
}

/// Names a JSON Lines file (`{"text": ...}` per line) with every text of a
/// batch. A scorer that knows it answers [`BATCH_HEADER`]` <count>` and one
/// score per line, all from one model load. One that does not ignores the
/// variable and scores the first text, which is still on stdin.
pub const BATCH_ENV: &str = "NOT_A_BOT_SCORER_BATCH";
pub const BATCH_HEADER: &str = "not-a-bot-batch";

/// Batch file in the temp dir, readable by this user only, removed on drop.
struct BatchFile(std::path::PathBuf);

impl BatchFile {
    fn write(texts: &[&str]) -> std::io::Result<Self> {
        use std::io::Write;
        let path = std::env::temp_dir().join(format!("nab-scorer-{}.jsonl", uuid::Uuid::new_v4()));
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&path)?;
        let guard = Self(path);
        for text in texts {
            writeln!(file, "{}", serde_json::json!({ "text": text }))?;
        }
        Ok(guard)
    }
}

impl Drop for BatchFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Scores after the batch header; `None` when the scorer did not answer as a
/// batch of `count`.
pub fn parse_batch(stdout: &str, count: usize) -> Option<Vec<f64>> {
    let lines: Vec<&str> = stdout
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let header = format!("{BATCH_HEADER} {count}");
    let at = lines.iter().rposition(|l| *l == header)?;
    let scores: Vec<f64> = lines[at + 1..]
        .iter()
        .map(|l| parse_score(l).ok())
        .collect::<Option<_>>()?;
    (scores.len() == count).then_some(scores)
}

/// An external command: candidate on stdin, score on the last stdout line.
#[derive(Debug, Clone)]
pub struct CommandScorer {
    program: String,
    args: Vec<String>,
    name: String,
    timeout_ms: u64,
}

impl CommandScorer {
    pub fn parse(command: &str, timeout_ms: u64) -> Result<Self> {
        let mut words =
            split_command(command).map_err(|e| Error::InvalidInput(format!("scorer: {e}")))?;
        if words.is_empty() {
            return Err(Error::InvalidInput("scorer: empty command".into()));
        }
        let program = words.remove(0);
        let name = Path::new(&program)
            .file_name()
            .map_or_else(|| program.clone(), |n| n.to_string_lossy().into_owned());
        Ok(Self {
            program,
            args: words,
            name,
            timeout_ms,
        })
    }
}

impl CommandScorer {
    /// Stdout of one scorer process with `text` on stdin.
    async fn call(&self, text: &str, batch: Option<&Path>) -> std::result::Result<String, String> {
        use crate::process::{command, resolve_on_path, run_with_input, RunError};
        let bin = resolve_on_path(&self.program)
            .ok_or_else(|| format!("cannot find {}", self.program))?;
        let mut cmd = command(&bin);
        cmd.args(&self.args).env_remove(BATCH_ENV);
        if let Some(path) = batch {
            cmd.env(BATCH_ENV, path);
        }
        let out = run_with_input(cmd, text.to_string(), self.timeout_ms)
            .await
            .map_err(|e| match e {
                RunError::Spawn(e) => format!("cannot start: {e}"),
                RunError::Wait(e) => format!("waiting: {e}"),
                RunError::Timeout => format!("timed out after {} ms", self.timeout_ms),
            })?;
        // Stderr is not echoed: it may quote the candidate.
        if !out.status.success() {
            return Err(format!("exited with {}", out.status));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }
}

#[async_trait]
impl Scorer for CommandScorer {
    fn name(&self) -> &str {
        &self.name
    }

    async fn score(&self, text: &str) -> std::result::Result<f64, String> {
        parse_score(&self.call(text, None).await?)
    }

    async fn score_all(&self, texts: &[&str]) -> Vec<std::result::Result<f64, String>> {
        let mut out = Vec::with_capacity(texts.len());
        if texts.len() > 1 {
            // Without a batch file every text just gets its own call.
            if let Ok(file) = BatchFile::write(texts) {
                let answer = self.call(texts[0], Some(&file.0)).await;
                if let Some(scores) = answer
                    .as_ref()
                    .ok()
                    .and_then(|s| parse_batch(s, texts.len()))
                {
                    return scores.into_iter().map(Ok).collect();
                }
                // Not batch-aware: that call scored the first text.
                out.push(answer.and_then(|s| parse_score(&s)));
            }
        }
        for text in &texts[out.len()..] {
            out.push(self.score(text).await);
        }
        out
    }
}

/// Split a command line into words without a shell: whitespace separates,
/// `'...'` and `"..."` group, backslashes stay literal (Windows paths).
pub fn split_command(line: &str) -> std::result::Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut quote: Option<char> = None;
    for c in line.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => word.push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                in_word = true;
            }
            None if c.is_whitespace() => {
                if in_word {
                    words.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            None => {
                word.push(c);
                in_word = true;
            }
        }
    }
    if quote.is_some() {
        return Err("unbalanced quote".into());
    }
    if in_word {
        words.push(word);
    }
    Ok(words)
}

/// The last non-empty line as a score in [0,1].
pub fn parse_score(stdout: &str) -> std::result::Result<f64, String> {
    let line = stdout
        .lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .ok_or("no output")?;
    let score: f64 = line
        .parse()
        .map_err(|_| format!("last line is not a number: {:.40}", line))?;
    if !(0.0..=1.0).contains(&score) {
        return Err(format!("score {score} outside [0,1]"));
    }
    Ok(score)
}

/// Index of the best candidate: fewest meaning errors (unchecked counts as
/// none), then fewest missing facts, then the detectors' vote, then the lowest
/// score; ties keep the earliest run.
pub fn select(candidates: &[Candidate]) -> Option<usize> {
    let votes = votes(candidates);
    (0..candidates.len()).min_by(|&a, &b| {
        let (x, y) = (&candidates[a], &candidates[b]);
        errors(x)
            .cmp(&errors(y))
            .then(x.missing_facts.cmp(&y.missing_facts))
            .then(votes[a].cmp(&votes[b]))
            .then(by_score(x.score, y.score))
    })
}

fn errors(c: &Candidate) -> usize {
    c.rejected.as_ref().map_or(0, Vec::len)
}

/// Lowest first, scored before unscored.
fn by_score(a: Option<f64>, b: Option<f64>) -> Ordering {
    match (a, b) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

/// Rank sum per candidate, lower is better: each detector ranks the candidates
/// by its own scores, so one that calls everything human has no more say than
/// the others. Equal scores share a rank.
fn votes(candidates: &[Candidate]) -> Vec<usize> {
    let score = |c: &Candidate, detector: usize| c.scores.get(detector).and_then(|s| s.score);
    let detectors = candidates.iter().map(|c| c.scores.len()).max().unwrap_or(0);
    let mut votes = vec![0; candidates.len()];
    for detector in 0..detectors {
        for (vote, c) in votes.iter_mut().zip(candidates) {
            for other in candidates {
                *vote += match by_score(score(other, detector), score(c, detector)) {
                    Ordering::Less => 2,
                    Ordering::Equal => 1,
                    Ordering::Greater => 0,
                };
            }
        }
    }
    votes
}

/// Check candidates best first until one passes and return its index. When
/// none does: the best unchecked one (its check failed), else the one with the
/// fewest errors.
async fn settle(
    req: &RewriteRequest,
    checker: &dyn MeaningCheck,
    runs: &[RewriteOutcome],
    candidates: &mut [Candidate],
    failed: &mut Vec<usize>,
    notes: &mut Vec<String>,
) -> Option<usize> {
    loop {
        let open: Vec<usize> = (0..candidates.len())
            .filter(|i| !failed.contains(i) && errors(&candidates[*i]) == 0)
            .collect();
        let subset: Vec<Candidate> = open.iter().map(|&i| candidates[i].clone()).collect();
        let Some(best) = select(&subset).map(|i| open[i]) else {
            return select(candidates);
        };
        if candidates[best].rejected.is_some() {
            return Some(best);
        }
        match checker.check(req, &runs[best].response).await {
            Some(Ok(reasons)) => candidates[best].rejected = Some(reasons),
            Some(Err(reason)) => {
                notes.push(format!(
                    "meaning check: run {} ({}) not checked: {reason}",
                    best + 1,
                    candidates[best].preset_or_chain
                ));
                failed.push(best);
            }
            None => failed.push(best),
        }
    }
}

/// Name of what a request runs: the comma-joined chain, the preset, or the
/// depth/pivot/configured default, in planning precedence.
pub fn label(req: &RewriteRequest, settings: &Settings) -> String {
    if !req.chain.is_empty() {
        return req.chain.join(",");
    }
    if let Some(preset) = &req.preset {
        return preset.trim().to_lowercase();
    }
    if let Some(depth) = req.depth {
        return format!("depth-{depth}");
    }
    let pivot = req.pivot.trim().to_lowercase();
    if !pivot.is_empty() && pivot != "auto" {
        return format!("pivot-{pivot}");
    }
    settings.rewrite_preset()
}

/// Validate the scoring options, then run the request `bestOf` times per rung
/// and return the selected run. Without a scorer this is a single `run`.
/// With more than one run to choose from, `checker` vets the choice.
///
/// The runs of a rung go `rewrite_parallel` at a time and are kept in start
/// order, so the selection does not depend on which finishes first.
pub async fn search<F, Fut>(
    req: &RewriteRequest,
    settings: &Settings,
    scorers: &[&dyn Scorer],
    checker: &dyn MeaningCheck,
    mut run: F,
) -> Result<RewriteOutcome>
where
    F: FnMut(RewriteRequest) -> Fut,
    Fut: Future<Output = Result<RewriteOutcome>>,
{
    let strong = label(req, settings) == "strong";
    let best_of = req
        .best_of
        .unwrap_or(if strong { STRONG_BEST_OF } else { 1 });
    if !(1..=MAX_BEST_OF).contains(&best_of) {
        return Err(Error::InvalidInput(format!(
            "bestOf must be 1-{MAX_BEST_OF}, got {best_of}"
        )));
    }
    let refine = req.refine.unwrap_or(0);
    if refine > MAX_REFINE {
        return Err(Error::InvalidInput(format!(
            "refine must be 0-{MAX_REFINE}, got {refine}"
        )));
    }
    if let Some(t) = req.target_score {
        if !(0.0..=1.0).contains(&t) {
            return Err(Error::InvalidInput(format!(
                "targetScore must be between 0 and 1, got {t}"
            )));
        }
    }
    if scorers.is_empty() {
        if strong {
            return Err(Error::InvalidInput(
                "preset strong keeps the lowest-scoring of several runs and needs a scorer; pass --scorer or set rewrite_scorer (e.g. benches/detector/scorer-e5raid.sh)".into(),
            ));
        }
        if best_of > 1 {
            return Err(Error::InvalidInput(
                "bestOf above 1 needs a scorer to choose between runs; pass --scorer or set rewrite_scorer".into(),
            ));
        }
        if refine > 0 {
            return Err(Error::InvalidInput(
                "refine needs a scorer to choose between runs; pass --scorer or set rewrite_scorer"
                    .into(),
            ));
        }
        if req.target_score.is_some() {
            return Err(Error::InvalidInput(
                "targetScore needs a scorer; pass --scorer or set rewrite_scorer".into(),
            ));
        }
        return run(req.clone()).await;
    }

    let started = Instant::now();
    let mut base = req.clone();
    // One id across every run, so logs tie them together.
    base.idempotency_key
        .get_or_insert_with(|| uuid::Uuid::new_v4().to_string());
    let mut rungs = vec![(label(&base, settings), base.clone())];
    if req.target_score.is_some() {
        for preset in settings.rewrite_ladder() {
            if rungs.iter().any(|(l, _)| *l == preset) {
                continue;
            }
            let mut rung = base.clone();
            rung.chain.clear();
            rung.depth = None;
            rung.preset = Some(preset.clone());
            rungs.push((preset, rung));
        }
    }

    // Each rung, then its refine runs.
    let mut steps = Vec::new();
    for (name, rung) in rungs {
        steps.push((name.clone(), rung.clone(), false));
        if refine > 0 {
            steps.push((format!("{name}+refine"), rung, true));
        }
    }

    let mut runs: Vec<RewriteOutcome> = Vec::new();
    let mut candidates: Vec<Candidate> = Vec::new();
    let names = scorer_names(scorers);
    let mut notes = Vec::new();
    let mut failed = Vec::new();
    let mut best = None;
    let mut first_err = None;
    for (rung_label, mut rung, refining) in steps {
        if refining {
            // A rejected draft would hand its error on.
            let draft = best.filter(|&b: &usize| {
                errors(&candidates[b]) == 0 && candidates[b].score.is_some()
            });
            let Some(draft) = draft else { continue };
            let text = runs[draft].response.text.clone();
            rung.metadata
                .insert(crate::providers::cli_llm::DRAFT_KEY.into(), text.into());
        }
        let pending: Vec<Fut> = (0..if refining { refine } else { best_of })
            .map(|i| {
                let mut one = rung.clone();
                one.metadata
                    .insert(crate::providers::cli_llm::RUN_KEY.into(), i.into());
                run(one)
            })
            .collect();
        let results: Vec<Result<RewriteOutcome>> = futures::stream::iter(pending)
            .buffered(settings.rewrite_parallel())
            .collect()
            .await;
        let mut done = Vec::new();
        for result in results {
            match result {
                Ok(out) => done.push(out),
                Err(err) => {
                    notes.push(format!("{rung_label}: run failed ({})", err.code()));
                    first_err.get_or_insert(err);
                }
            }
        }
        let texts: Vec<&str> = done.iter().map(|o| o.response.text.as_str()).collect();
        let first = candidates.len();
        for out in &done {
            candidates.push(Candidate {
                preset_or_chain: rung_label.clone(),
                score: None,
                scores: Vec::new(),
                missing_facts: out.response.missing_facts.len(),
                rejected: None,
            });
        }
        // One detector at a time: each may hold gigabytes of model.
        for (scorer, name) in scorers.iter().zip(&names) {
            let by = if scorers.len() > 1 {
                format!(" by {name}")
            } else {
                String::new()
            };
            for (i, result) in scorer.score_all(&texts).await.into_iter().enumerate() {
                let score = result
                    .map_err(|reason| {
                        notes.push(format!(
                            "scorer: run {} ({rung_label}) unscored{by}: {reason}",
                            first + i + 1
                        ));
                    })
                    .ok();
                let candidate = &mut candidates[first + i];
                candidate.score = match (candidate.score, score) {
                    (Some(a), Some(b)) => Some(a.max(b)),
                    (a, b) => a.or(b),
                };
                candidate.scores.push(DetectorScore {
                    scorer: name.clone(),
                    score,
                });
            }
        }
        runs.extend(done);
        best = if best_of > 1 || refine > 0 || req.target_score.is_some() {
            settle(
                req,
                checker,
                &runs,
                &mut candidates,
                &mut failed,
                &mut notes,
            )
            .await
        } else {
            select(&candidates)
        };
        // Without a target there is one rung.
        let Some(target) = req.target_score else {
            continue;
        };
        // The requested chain failing outright is the answer, as without a scorer.
        let Some(best) = best.map(|i| &candidates[i]) else {
            break;
        };
        if candidates.iter().all(|c| c.score.is_none())
            || (errors(best) == 0 && best.score.is_some_and(|s| s <= target))
        {
            break;
        }
    }

    let Some(best) = best else {
        return Err(first_err.unwrap_or_else(|| Error::InvalidInput("no rewrite ran".into())));
    };
    if let Some(target) = req.target_score {
        match candidates[best].score {
            _ if candidates.iter().all(|c| c.score.is_none()) => {
                notes.push("target score ignored: no run could be scored".into())
            }
            Some(s) if s <= target => {}
            Some(s) => notes.push(format!("target score not met: best {s:.3} > {target}")),
            None => notes.push(format!(
                "target score not met: the run keeping the most facts is unscored (target {target})"
            )),
        }
    }

    if errors(&candidates[best]) > 0 {
        notes.push(format!(
            "meaning check: every run was rejected; returning run {}, the safest: {}",
            best + 1,
            candidates[best]
                .rejected
                .as_deref()
                .unwrap_or_default()
                .join("; ")
        ));
    }

    let attempts = runs.iter().flat_map(|r| r.attempts.clone()).collect();
    let mut chosen = runs.swap_remove(best);
    chosen.attempts = attempts;
    let response = &mut chosen.response;
    response.warnings.extend(notes);
    response.score = candidates[best].score;
    response.scorer = Some(names.join(", "));
    response.latency_ms = started.elapsed().as_millis() as u64;
    if candidates.len() > 1 {
        response.candidates = candidates;
    }
    Ok(chosen)
}

/// Program names; a repeated one gets its position (`sh`, `sh#2`).
fn scorer_names(scorers: &[&dyn Scorer]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for (i, scorer) in scorers.iter().enumerate() {
        let name = scorer.name();
        let earlier = scorers[..i].iter().filter(|s| s.name() == name).count();
        names.push(match earlier {
            0 => name.to_string(),
            n => format!("{name}#{}", n + 1),
        });
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::types::RewriteResponse;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    struct FakeScorer(HashMap<String, f64>);

    #[async_trait]
    impl Scorer for FakeScorer {
        fn name(&self) -> &str {
            "fake"
        }
        async fn score(&self, text: &str) -> std::result::Result<f64, String> {
            self.0.get(text).copied().ok_or_else(|| "boom".to_string())
        }
    }

    fn scorer(pairs: &[(&str, f64)]) -> FakeScorer {
        FakeScorer(pairs.iter().map(|(t, s)| (t.to_string(), *s)).collect())
    }

    fn outcome(text: &str, missing: usize) -> RewriteOutcome {
        RewriteOutcome {
            response: RewriteResponse {
                text: text.into(),
                detected_source: "en".into(),
                chain: vec!["en".into()],
                hops: Vec::new(),
                provider: "stub".into(),
                missing_facts: (0..missing).map(|i| format!("fact{i}")).collect(),
                latency_ms: 0,
                request_id: "rt".into(),
                chars: None,
                warnings: vec![format!("hop warning for {text}")],
                score: None,
                scorer: None,
                candidates: Vec::new(),
            },
            attempts: Vec::new(),
        }
    }

    fn req(preset: &str) -> RewriteRequest {
        let mut r: RewriteRequest = serde_json::from_str(r#"{"text":"hi"}"#).unwrap();
        r.preset = Some(preset.into());
        r
    }

    fn cand(missing: usize, score: Option<f64>) -> Candidate {
        scored(missing, &[score])
    }

    fn scored(missing: usize, scores: &[Option<f64>]) -> Candidate {
        Candidate {
            preset_or_chain: "x".into(),
            score: scores.iter().copied().flatten().reduce(f64::max),
            scores: scores
                .iter()
                .map(|s| DetectorScore {
                    scorer: "d".into(),
                    score: *s,
                })
                .collect(),
            missing_facts: missing,
            rejected: None,
        }
    }

    /// Machine-only chains: no LLM to ask.
    struct NoCheck;

    #[async_trait(?Send)]
    impl MeaningCheck for NoCheck {
        async fn check(
            &self,
            _: &RewriteRequest,
            _: &RewriteResponse,
        ) -> Option<std::result::Result<Vec<String>, String>> {
            None
        }
    }

    /// Meaning errors per text; `Err` for a text not listed. Logs what it saw.
    #[derive(Default)]
    struct FakeCheck(HashMap<String, usize>, Mutex<Vec<String>>);

    #[async_trait(?Send)]
    impl MeaningCheck for FakeCheck {
        async fn check(
            &self,
            _: &RewriteRequest,
            run: &RewriteResponse,
        ) -> Option<std::result::Result<Vec<String>, String>> {
            self.1.lock().unwrap().push(run.text.clone());
            Some(match self.0.get(&run.text) {
                Some(n) => Ok((0..*n).map(|i| format!("error {i}")).collect()),
                None => Err("judge down".into()),
            })
        }
    }

    fn checker(pairs: &[(&str, usize)]) -> FakeCheck {
        FakeCheck(
            pairs.iter().map(|(t, n)| (t.to_string(), *n)).collect(),
            Mutex::default(),
        )
    }

    async fn best_of_three(
        scorers: &[&dyn Scorer],
        check: &FakeCheck,
        missing: &'static [(&'static str, usize)],
    ) -> RewriteResponse {
        let mut r = req("light");
        r.best_of = Some(3);
        let run = runner(Calls::default(), missing);
        let out = search(&r, &Settings::default(), scorers, check, run).await;
        out.unwrap().response
    }

    #[tokio::test]
    async fn a_run_that_changed_the_meaning_loses_to_one_that_did_not() {
        let s = scorer(&[("light#1", 0.1), ("light#2", 0.9), ("light#3", 0.5)]);
        // The faithful run has the worst score and even a missing fact.
        let check = checker(&[("light#1", 1), ("light#2", 0), ("light#3", 2)]);
        let out = best_of_three(&[&s], &check, &[("light#2", 1)]).await;
        assert_eq!(out.text, "light#2");
        let rejected: Vec<_> = out.candidates.iter().map(|c| c.rejected.clone()).collect();
        assert_eq!(rejected[0], Some(vec!["error 0".to_string()]));
        assert_eq!(rejected[1], Some(Vec::new()));
        assert!(!out.warnings.iter().any(|w| w.contains("meaning check")));
    }

    #[tokio::test]
    async fn checking_stops_at_the_first_run_that_passes() {
        let s = scorer(&[("light#1", 0.5), ("light#2", 0.1), ("light#3", 0.9)]);
        let check = checker(&[("light#1", 0), ("light#2", 1), ("light#3", 0)]);
        let out = best_of_three(&[&s], &check, &[]).await;
        assert_eq!(out.text, "light#1");
        assert_eq!(*check.1.lock().unwrap(), ["light#2", "light#1"]);
        assert_eq!(out.candidates[2].rejected, None, "never checked");
    }

    #[tokio::test]
    async fn when_every_run_fails_the_safest_comes_back_with_a_warning() {
        let s = scorer(&[("light#1", 0.1), ("light#2", 0.9), ("light#3", 0.5)]);
        let check = checker(&[("light#1", 3), ("light#2", 1), ("light#3", 2)]);
        let out = best_of_three(&[&s], &check, &[]).await;
        assert_eq!(out.text, "light#2");
        assert!(
            out.warnings.iter().any(|w| w
                == "meaning check: every run was rejected; returning run 2, the safest: error 0"),
            "{:?}",
            out.warnings
        );
    }

    #[tokio::test]
    async fn a_failed_check_is_reported_and_ranks_between_pass_and_reject() {
        let s = scorer(&[("light#1", 0.1), ("light#2", 0.9), ("light#3", 0.5)]);
        let out = best_of_three(&[&s], &checker(&[("light#2", 0), ("light#3", 1)]), &[]).await;
        assert_eq!(out.text, "light#2", "checked beats unchecked");
        assert!(out
            .warnings
            .iter()
            .any(|w| w == "meaning check: run 1 (light) not checked: judge down"));
        let out = best_of_three(&[&s], &checker(&[("light#2", 1), ("light#3", 1)]), &[]).await;
        assert_eq!(out.text, "light#1", "unchecked beats rejected");
    }

    #[tokio::test]
    async fn best_of_numbers_its_runs() {
        let mut r = req("light");
        r.best_of = Some(3);
        let seen = Mutex::new(Vec::new());
        let run = |r: RewriteRequest| {
            let n = r.metadata[crate::providers::cli_llm::RUN_KEY].as_u64();
            seen.lock().unwrap().push(n);
            futures::future::ready(Ok(outcome("x", 0)))
        };
        let s = scorer(&[("x", 0.5)]);
        search(&r, &Settings::default(), &[&s], &NoCheck, run)
            .await
            .unwrap();
        assert_eq!(*seen.lock().unwrap(), [Some(0), Some(1), Some(2)]);
    }

    /// Texts of the drafts the runs started from, in run order.
    async fn drafts(check: &FakeCheck, target: Option<f64>) -> (String, Vec<Option<String>>) {
        let mut r = req("light");
        r.best_of = Some(2);
        r.refine = Some(2);
        r.target_score = target;
        let settings = Settings {
            rewrite_ladder: Some(Vec::new()),
            ..Default::default()
        };
        let seen = Mutex::new(Vec::new());
        let run = |r: RewriteRequest| {
            let draft = r.metadata.get(crate::providers::cli_llm::DRAFT_KEY);
            let mut seen = seen.lock().unwrap();
            seen.push(draft.map(|d| d.as_str().unwrap().to_string()));
            futures::future::ready(Ok(outcome(&format!("r{}", seen.len()), 0)))
        };
        let s = scorer(&[("r1", 0.8), ("r2", 0.6), ("r3", 0.7), ("r4", 0.2)]);
        let out = search(&r, &settings, &[&s], check, run).await.unwrap();
        assert_eq!(out.response.candidates.len(), seen.lock().unwrap().len());
        let seen = seen.lock().unwrap().clone();
        (out.response.text, seen)
    }

    #[tokio::test]
    async fn refine_runs_start_from_the_best_run() {
        let from = |t: &str| Some(t.to_string());
        let clean = checker(&[("r1", 0), ("r2", 0), ("r3", 0), ("r4", 0)]);
        let (text, seen) = drafts(&clean, None).await;
        assert_eq!(text, "r4");
        assert_eq!(seen, [None, None, from("r2"), from("r2")]);
        // A refine run that breaks the meaning loses to its draft.
        let broken = checker(&[("r2", 0), ("r3", 0), ("r4", 1)]);
        assert_eq!(drafts(&broken, None).await.0, "r2");
        // A rejected draft is not built on.
        let (_, seen) = drafts(&checker(&[("r1", 1), ("r2", 1)]), None).await;
        assert_eq!(seen, [None, None]);
        // Nor is there more to do once the target is met.
        let (text, seen) = drafts(&clean, Some(0.6)).await;
        assert_eq!((text.as_str(), seen.len()), ("r2", 2));
    }

    #[tokio::test]
    async fn refine_is_validated() {
        let s = scorer(&[]);
        for (refine, scorers) in [(1, vec![]), (MAX_REFINE + 1, vec![&s as &dyn Scorer])] {
            let mut r = req("light");
            r.refine = Some(refine);
            let run = runner(Calls::default(), &[]);
            let err = search(&r, &Settings::default(), &scorers, &NoCheck, run)
                .await
                .unwrap_err();
            assert_eq!(err.code(), "INVALID_INPUT", "{refine}");
        }
    }

    #[tokio::test]
    async fn a_rejected_rung_keeps_climbing() {
        let mut r = req("light");
        r.target_score = Some(0.5);
        let s = scorer(&[("light#1", 0.1), ("standard#1", 0.4)]);
        let check = checker(&[("light#1", 1), ("standard#1", 0)]);
        let run = runner(Calls::default(), &[]);
        let out = search(&r, &Settings::default(), &[&s], &check, run)
            .await
            .unwrap();
        assert_eq!(out.response.text, "standard#1");
    }

    #[test]
    fn one_easy_detector_cannot_decide_alone() {
        let c = |a, b, c| scored(0, &[Some(a), Some(b), Some(c)]);
        // The first detector calls everything human; its hair-thin favourite
        // is what the other two rate worst.
        let runs = [
            c(0.0001, 0.99, 0.98),
            c(0.0002, 0.6, 0.7),
            c(0.0003, 0.7, 0.9),
        ];
        assert_eq!(select(&runs), Some(1));
        // Alone it would have chosen the first.
        assert_eq!(
            select(&runs.clone().map(|c| scored(0, &[c.scores[0].score]))),
            Some(0)
        );
        // A detector that failed on every run changes nothing.
        let runs = [scored(0, &[None, Some(0.8)]), scored(0, &[None, Some(0.3)])];
        assert_eq!(select(&runs), Some(1));
    }

    #[tokio::test]
    async fn several_scorers_are_listed_and_the_highest_score_is_the_headline() {
        let a = scorer(&[("light#1", 0.2), ("light#2", 0.3), ("light#3", 0.9)]);
        let b = scorer(&[("light#1", 0.7), ("light#3", 0.8)]);
        let check = checker(&[("light#1", 0)]);
        let out = best_of_three(&[&a, &b], &check, &[]).await;
        assert_eq!(out.text, "light#1");
        assert_eq!(out.score, Some(0.7));
        assert_eq!(out.scorer.as_deref(), Some("fake, fake#2"));
        let second = &out.candidates[1];
        assert_eq!(second.score, Some(0.3));
        assert_eq!(second.scores[1].scorer, "fake#2");
        assert_eq!(second.scores[1].score, None);
        assert!(out
            .warnings
            .iter()
            .any(|w| w == "scorer: run 2 (light) unscored by fake#2: boom"));
    }

    type Calls = Arc<Mutex<Vec<String>>>;

    /// Runner whose text is `<preset>#<run>`; `missing` maps texts to lost facts.
    fn runner(
        calls: Calls,
        missing: &'static [(&'static str, usize)],
    ) -> impl FnMut(RewriteRequest) -> futures::future::Ready<Result<RewriteOutcome>> {
        move |r: RewriteRequest| {
            let mut calls = calls.lock().unwrap();
            let label = r.preset.clone().unwrap_or_default();
            let n = calls.iter().filter(|c| **c == label).count() + 1;
            calls.push(label.clone());
            let text = format!("{label}#{n}");
            let lost = missing
                .iter()
                .find(|(t, _)| *t == text)
                .map_or(0, |(_, m)| *m);
            futures::future::ready(Ok(outcome(&text, lost)))
        }
    }

    #[test]
    fn facts_beat_score_then_lowest_score_wins() {
        let c = [
            cand(1, Some(0.1)),
            cand(0, Some(0.9)),
            cand(0, Some(0.5)),
            cand(0, None),
        ];
        assert_eq!(select(&c), Some(2));
        // None complete: fewest missing, scored before unscored.
        let c = [cand(2, Some(0.1)), cand(1, None), cand(1, Some(0.8))];
        assert_eq!(select(&c), Some(2));
        // Ties keep the earliest run.
        assert_eq!(select(&[cand(0, None), cand(0, None)]), Some(0));
        assert_eq!(select(&[]), None);
    }

    #[tokio::test]
    async fn best_of_picks_the_lowest_score_and_lists_candidates() {
        let calls = Calls::default();
        let mut r = req("standard");
        r.best_of = Some(3);
        let s = scorer(&[
            ("standard#1", 0.7),
            ("standard#2", 0.2),
            ("standard#3", 0.5),
        ]);
        let out = search(
            &r,
            &Settings::default(),
            &[&s],
            &NoCheck,
            runner(calls.clone(), &[]),
        )
        .await
        .unwrap();
        assert_eq!(calls.lock().unwrap().len(), 3);
        assert_eq!(out.response.text, "standard#2");
        assert_eq!(out.response.score, Some(0.2));
        assert_eq!(out.response.scorer.as_deref(), Some("fake"));
        let scores: Vec<_> = out.response.candidates.iter().map(|c| c.score).collect();
        assert_eq!(scores, vec![Some(0.7), Some(0.2), Some(0.5)]);
        assert!(
            !out.response
                .warnings
                .iter()
                .any(|w| w.contains("standard#1")),
            "warnings of unselected runs are dropped"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn runs_overlap_within_the_limit_and_keep_start_order() {
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
        for (limit, want_ms) in [(5, 50), (2, 90), (1, 150)] {
            let (live, peak, n) = (
                Arc::new(AtomicUsize::new(0)),
                Arc::new(AtomicUsize::new(0)),
                Arc::new(AtomicUsize::new(0)),
            );
            let counters = (live.clone(), peak.clone());
            // Run 1 is the slowest, so finishing order is the reverse of start order.
            let run = move |_: RewriteRequest| {
                let k = n.fetch_add(1, SeqCst) + 1;
                let (live, peak) = counters.clone();
                async move {
                    peak.fetch_max(live.fetch_add(1, SeqCst) + 1, SeqCst);
                    tokio::time::sleep(std::time::Duration::from_millis(60 - 10 * k as u64)).await;
                    live.fetch_sub(1, SeqCst);
                    Ok(outcome(&format!("run#{k}"), 0))
                }
            };
            let mut r = req("standard");
            r.best_of = Some(5);
            let settings = Settings {
                rewrite_parallel: Some(limit),
                ..Default::default()
            };
            // Equal scores: the earliest run wins although it finishes last.
            let s = scorer(&[
                ("run#1", 0.4),
                ("run#2", 0.4),
                ("run#3", 0.4),
                ("run#4", 0.4),
                ("run#5", 0.6),
            ]);
            let started = tokio::time::Instant::now();
            let out = search(&r, &settings, &[&s], &NoCheck, run).await.unwrap();
            assert_eq!(out.response.text, "run#1", "limit {limit}");
            assert_eq!(out.response.candidates[4].score, Some(0.6));
            assert_eq!(peak.load(SeqCst), limit);
            let took = started.elapsed().as_millis();
            assert!(took <= want_ms + 5, "limit {limit}: {took} ms");
        }
    }

    #[test]
    fn batch_answers_need_the_header_and_every_score() {
        let ok = "loading\nnot-a-bot-batch 2\n0.25\n0.5\n";
        assert_eq!(parse_batch(ok, 2), Some(vec![0.25, 0.5]));
        assert_eq!(parse_batch(ok, 3), None);
        assert_eq!(parse_batch("not-a-bot-batch 2\n0.25\n", 2), None);
        assert_eq!(parse_batch("0.25\n", 1), None);
    }

    /// A shell scorer that logs each start; `batch` decides whether it knows
    /// the batch variable. Scores are the text length over 100.
    #[cfg(unix)]
    fn shell_scorer(dir: &Path, batch: bool) -> CommandScorer {
        let script = dir.join("scorer.sh");
        let known = if batch {
            r#"if [ -n "$NOT_A_BOT_SCORER_BATCH" ]; then
  echo "not-a-bot-batch $(wc -l < "$NOT_A_BOT_SCORER_BATCH" | tr -d ' ')"
  while IFS= read -r line; do printf '0.%02d\n' $(( ${#line} - 11 )); done < "$NOT_A_BOT_SCORER_BATCH"
  exit 0
fi
"#
        } else {
            ""
        };
        let body = format!(
            "echo start >> '{}'\n{known}text=$(cat)\nprintf '0.%02d\\n' ${{#text}}\n",
            dir.join("log").display()
        );
        std::fs::write(&script, body).unwrap();
        CommandScorer::parse(&format!("/bin/sh '{}'", script.display()), 10_000).unwrap()
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_batch_aware_scorer_starts_once_and_a_plain_one_per_text() {
        for (batch, starts) in [(true, 1), (false, 3)] {
            let dir = tempfile::tempdir().unwrap();
            let s = shell_scorer(dir.path(), batch);
            let scores: Vec<f64> = s
                .score_all(&["a", "bbb", "cc"])
                .await
                .into_iter()
                .map(|r| r.unwrap())
                .collect();
            assert_eq!(scores, [0.01, 0.03, 0.02], "batch {batch}");
            let log = std::fs::read_to_string(dir.path().join("log")).unwrap();
            assert_eq!(log.lines().count(), starts, "batch {batch}");
        }
    }

    #[tokio::test]
    async fn a_run_keeping_its_facts_beats_a_lower_score() {
        let mut r = req("standard");
        r.best_of = Some(2);
        let s = scorer(&[("standard#1", 0.1), ("standard#2", 0.8)]);
        let out = search(
            &r,
            &Settings::default(),
            &[&s],
            &NoCheck,
            runner(Calls::default(), &[("standard#1", 1)]),
        )
        .await
        .unwrap();
        assert_eq!(out.response.text, "standard#2");
        assert_eq!(out.response.candidates[0].missing_facts, 1);
    }

    #[tokio::test]
    async fn scorer_failure_leaves_the_run_unscored_with_a_warning() {
        let mut r = req("standard");
        r.best_of = Some(2);
        let s = scorer(&[("standard#2", 0.6)]);
        let out = search(
            &r,
            &Settings::default(),
            &[&s],
            &NoCheck,
            runner(Calls::default(), &[]),
        )
        .await
        .unwrap();
        assert_eq!(out.response.text, "standard#2", "scored beats unscored");
        assert_eq!(out.response.candidates[0].score, None);
        assert!(out
            .response
            .warnings
            .iter()
            .any(|w| w.contains("run 1 (standard) unscored: boom")));
    }

    #[tokio::test]
    async fn all_unscored_behaves_as_without_scorer() {
        let calls = Calls::default();
        let mut r = req("light");
        r.best_of = Some(2);
        r.target_score = Some(0.3);
        let out = search(
            &r,
            &Settings::default(),
            &[&scorer(&[])],
            &NoCheck,
            runner(calls.clone(), &[]),
        )
        .await
        .unwrap();
        assert_eq!(out.response.text, "light#1");
        assert_eq!(out.response.score, None);
        assert_eq!(
            *calls.lock().unwrap(),
            vec!["light", "light"],
            "no ladder climb"
        );
        assert!(out
            .response
            .warnings
            .iter()
            .any(|w| w.contains("target score ignored")));
    }

    #[tokio::test]
    async fn ladder_stops_at_the_first_rung_meeting_the_target() {
        let calls = Calls::default();
        let mut r = req("light");
        r.target_score = Some(0.5);
        let s = scorer(&[("light#1", 0.9), ("standard#1", 0.3)]);
        let out = search(
            &r,
            &Settings::default(),
            &[&s],
            &NoCheck,
            runner(calls.clone(), &[]),
        )
        .await
        .unwrap();
        assert_eq!(*calls.lock().unwrap(), vec!["light", "standard"]);
        assert_eq!(out.response.text, "standard#1");
        assert_eq!(out.response.candidates.len(), 2);
        assert!(!out.response.warnings.iter().any(|w| w.contains("target")));
    }

    #[tokio::test]
    async fn ladder_exhausts_and_returns_the_best_overall() {
        let calls = Calls::default();
        let mut r = req("light");
        r.target_score = Some(0.2);
        let s = scorer(&[("light#1", 0.9), ("standard#1", 0.4)]);
        let out = search(
            &r,
            &Settings::default(),
            &[&s],
            &NoCheck,
            runner(calls.clone(), &[]),
        )
        .await
        .unwrap();
        assert_eq!(*calls.lock().unwrap(), vec!["light", "standard"]);
        assert_eq!(out.response.text, "standard#1");
        assert!(out
            .response
            .warnings
            .iter()
            .any(|w| w.starts_with("target score not met")));
    }

    #[tokio::test]
    async fn ladder_skips_the_rung_already_tried() {
        let calls = Calls::default();
        let mut r = req("standard");
        r.target_score = Some(0.1);
        let settings = Settings {
            rewrite_ladder: Some(vec!["STANDARD".into(), "light".into()]),
            ..Default::default()
        };
        let s = scorer(&[("standard#1", 0.5), ("light#1", 0.4)]);
        search(&r, &settings, &[&s], &NoCheck, runner(calls.clone(), &[]))
            .await
            .unwrap();
        assert_eq!(*calls.lock().unwrap(), vec!["standard", "light"]);
    }

    #[tokio::test]
    async fn options_are_validated() {
        let s = scorer(&[]);
        let cases: [(Option<u8>, Option<f64>, bool); 5] = [
            (Some(2), None, false),
            (None, Some(0.3), false),
            (Some(0), None, true),
            (Some(MAX_BEST_OF + 1), None, true),
            (None, Some(1.5), true),
        ];
        for (best_of, target, with_scorer) in cases {
            let mut r = req("light");
            r.best_of = best_of;
            r.target_score = target;
            let sc: &[&dyn Scorer] = if with_scorer { &[&s] } else { &[] };
            let run = runner(Calls::default(), &[]);
            let err = search(&r, &Settings::default(), sc, &NoCheck, run)
                .await
                .unwrap_err();
            assert_eq!(err.code(), "INVALID_INPUT", "{best_of:?} {target:?}");
        }
    }

    #[tokio::test]
    async fn strong_needs_a_scorer() {
        let calls = Calls::default();
        let err = search(
            &req("strong"),
            &Settings::default(),
            &[],
            &NoCheck,
            runner(calls.clone(), &[]),
        )
        .await
        .unwrap_err();
        assert_eq!(err.code(), "INVALID_INPUT");
        assert!(err.to_string().contains("needs a scorer"));
        assert!(calls.lock().unwrap().is_empty());
        // A configured default of strong is held to the same rule.
        let s = Settings {
            rewrite_preset: Some("strong".into()),
            ..Default::default()
        };
        let r: RewriteRequest = serde_json::from_str(r#"{"text":"hi"}"#).unwrap();
        let err = search(&r, &s, &[], &NoCheck, runner(Calls::default(), &[]))
            .await
            .unwrap_err();
        assert_eq!(err.code(), "INVALID_INPUT");
    }

    #[tokio::test]
    async fn strong_defaults_to_best_of_five() {
        let calls = Calls::default();
        let s = scorer(&[
            ("strong#1", 0.6),
            ("strong#2", 0.5),
            ("strong#3", 0.2),
            ("strong#4", 0.7),
            ("strong#5", 0.4),
        ]);
        let out = search(
            &req("strong"),
            &Settings::default(),
            &[&s],
            &NoCheck,
            runner(calls.clone(), &[]),
        )
        .await
        .unwrap();
        assert_eq!(calls.lock().unwrap().len(), 5);
        assert_eq!(out.response.text, "strong#3");
        assert_eq!(out.response.candidates.len(), 5);

        let calls = Calls::default();
        let mut r = req("strong");
        r.best_of = Some(2);
        search(
            &r,
            &Settings::default(),
            &[&s],
            &NoCheck,
            runner(calls.clone(), &[]),
        )
        .await
        .unwrap();
        assert_eq!(calls.lock().unwrap().len(), 2, "an explicit bestOf wins");
    }

    #[tokio::test]
    async fn without_a_scorer_one_run_passes_through() {
        let calls = Calls::default();
        let out = search(
            &req("light"),
            &Settings::default(),
            &[],
            &NoCheck,
            runner(calls.clone(), &[]),
        )
        .await
        .unwrap();
        assert_eq!(calls.lock().unwrap().len(), 1);
        assert_eq!(out.response.score, None);
        assert!(out.response.scorer.is_none());
        assert!(out.response.candidates.is_empty());
    }

    #[test]
    fn labels_follow_planning_precedence() {
        let s = Settings::default();
        let mut r: RewriteRequest = serde_json::from_str(r#"{"text":"hi"}"#).unwrap();
        assert_eq!(label(&r, &s), "standard");
        r.pivot = "ja".into();
        assert_eq!(label(&r, &s), "pivot-ja");
        r.depth = Some(3);
        assert_eq!(label(&r, &s), "depth-3");
        r.preset = Some("STANDARD".into());
        assert_eq!(label(&r, &s), "standard");
        r.chain = vec!["google:fi".into(), "edge:en".into()];
        assert_eq!(label(&r, &s), "google:fi,edge:en");
    }

    #[test]
    fn commands_split_without_a_shell() {
        assert_eq!(
            split_command(r#"python "C:\my tools\score.py" --model 'a b'"#).unwrap(),
            vec!["python", r"C:\my tools\score.py", "--model", "a b"]
        );
        assert_eq!(split_command(r#"x """#).unwrap(), vec!["x", ""]);
        assert!(split_command("x 'open").is_err());
        assert!(split_command("   ").unwrap().is_empty());
        let s = CommandScorer::parse(r"C:\bin\detect.exe --fast", 1000).unwrap();
        assert_eq!(
            s.name(),
            if cfg!(windows) {
                "detect.exe"
            } else {
                r"C:\bin\detect.exe"
            }
        );
        assert!(CommandScorer::parse("  ", 1000).is_err());
    }

    #[test]
    fn score_is_the_last_non_empty_line() {
        assert_eq!(parse_score("loading\n0.42\n\n"), Ok(0.42));
        assert!(parse_score("").is_err());
        assert!(parse_score("0.4\ndone").is_err());
        assert!(parse_score("1.2").is_err());
        assert!(parse_score("NaN").is_err());
    }
}
