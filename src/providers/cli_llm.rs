//! LLM translation through a local agent CLI: Claude Code (`claude -p`) on the
//! user's subscription, or `opencode run` on their OpenCode quota.
//!
//! Slow and quota-spending, so these never join the `auto` chain; see
//! [`crate::providers::DEFAULT_EXCLUDED`]. They run only when named.

use crate::core::config::ProviderSettings;
use crate::core::creds::Credential;
use crate::core::error::{Error, Result};
use crate::core::types::{ProviderInfo, TranslateRequest, TranslateResponse};
use crate::providers::{Provider, ProviderKind};
use async_trait::async_trait;
use once_cell::sync::Lazy;
use regex::Regex;
use std::path::{Path, PathBuf};
use std::time::Instant;

pub const CLAUDE_CLI: &str = "claude-cli";
pub const OPENCODE_CLI: &str = "opencode-cli";

/// Default per-call budget: an agent CLI boots, loads a model and streams.
pub const DEFAULT_TIMEOUT_MS: u64 = 180_000;

/// Metadata keys read by [`build_prompt`].
pub const STYLE_KEY: &str = "not-a-bot.style";
pub const HISTORY_KEY: &str = "not-a-bot.history";
/// Source text of the whole round trip, and its language, for drift repair.
pub const ORIGINAL_KEY: &str = "not-a-bot.original";
pub const ORIGINAL_LANG_KEY: &str = "not-a-bot.original_lang";
/// JSON array of fact tokens of the original that the text to repair lacks (fix hops).
pub const MISSING_KEY: &str = "not-a-bot.missing";
/// JSON array of original words the text to repair no longer has (fix hops): swapped-term candidates.
pub const TERMS_KEY: &str = "not-a-bot.terms";
/// Metadata: original sentences that left little trace in the rewrite.
pub const THIN_KEY: &str = "not-a-bot.thin";
/// First word of the original when the text to repair no longer opens with it (fix hops).
pub const OPENING_KEY: &str = "not-a-bot.opening";
/// JSON object `{passages, reasons}` (fix hops): ORIGINAL passages the drift
/// guard would put back, and why, so the repair can fix the rewrite instead.
pub const DRIFT_KEY: &str = "not-a-bot.drift";
/// JSON array of spans the output must carry verbatim (`--preserve` matches,
/// sent unmasked because LLMs mangle opaque placeholders).
pub const PRESERVE_KEY: &str = "not-a-bot.preserve";

/// Metadata: number of the best-of run, which picks one of the configured `models`.
pub const RUN_KEY: &str = "not-a-bot.run";

/// Prompt clause listing [`PRESERVE_KEY`] spans; `None` when there are none.
pub fn preserve_clause(req: &TranslateRequest) -> Option<String> {
    let spans: Vec<&str> = req
        .metadata
        .get(PRESERVE_KEY)?
        .as_array()?
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    if spans.is_empty() {
        return None;
    }
    Some(format!(
        "These spans must appear in your output exactly as written, character for character; a quotation among them stays untranslated and inside quotation marks:\n{}",
        spans.join("\n")
    ))
}

/// Detected register of the original, as `{"register": "casual", "markers": [..]}`
/// (see [`crate::core::register`]).
pub const REGISTER_KEY: &str = "not-a-bot.register";
/// Set on the hop that returns to the source language.
pub const BACK_KEY: &str = "not-a-bot.back";

/// Register class and marker list from [`REGISTER_KEY`]; `neutral` and no
/// markers when absent.
fn register_of(req: &TranslateRequest) -> (&str, Vec<&str>) {
    let Some(v) = req.metadata.get(REGISTER_KEY) else {
        return ("neutral", Vec::new());
    };
    let class = v
        .get("register")
        .and_then(|r| r.as_str())
        .unwrap_or("neutral");
    let markers = v
        .get("markers")
        .and_then(|m| m.as_array())
        .map(|a| a.iter().filter_map(|m| m.as_str()).collect())
        .unwrap_or_default();
    (class, markers)
}

/// Brief for the rewrite hops: keep the source's register and voice.
pub fn register_clause(req: &TranslateRequest) -> String {
    let (class, markers) = register_of(req);
    let seen = markers.join("; ");
    match class {
        "casual" => format!(
            "Register, which outranks the shape rules above (they apply to machine-flavoured phrasing, not to the source's own voice): the source is casual, spoken or dictated text. Markers seen: {seen}. Keep every one of them. Keep its own short greeting, thanks, apology or acknowledgement ('hey', 'thanks for flagging this early', 'sorry', 'ack'). Do not capitalise a sentence start the source leaves lowercase, add a full stop the source leaves off, expand contractions, merge fragments, smooth the text into tidy prose, or turn a question or request into an imperative ('can you go through' stays a question). Keep fillers, hedges, self-corrections, false starts, trailing-off pauses and laughter ('hey', 'oh actually no', 'like ... I mean', 'honestly', 'haha') where they are, rendered naturally in {}. Casing and punctuation habits carry over only where the script has them. Add no marker the source lacks.",
            language_label(&req.target_lang)
        ),
        "formal" => format!(
            "Register: the source is formal ({seen}). Keep it formal and precise: complete sentences, its terminology, its salutation and sign-off. Add no contractions, slang, fillers or chatty asides."
        ),
        _ => "Register: match the source's register and voice, whatever it is; a technical text stays technical, a formal one formal, a casual one casual. Remove only machine-flavoured phrasing and never tidy, polish, formalise or casualise the rest.".to_string(),
    }
}

/// Whole prompt of the hop that answers the drift guard ([`DRIFT_KEY`]): the
/// original sentences whose point the rewrite lost, each to be worked back in
/// as a full sentence. `None` when the guard has nothing to put back.
fn drift_prompt(req: &TranslateRequest, original: &str) -> Option<String> {
    let d = req.metadata.get(DRIFT_KEY)?;
    let list = |k: &str| -> Vec<String> {
        d.get(k)
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default()
    };
    let (passages, reasons) = (list("passages"), list("reasons"));
    if passages.is_empty() {
        return None;
    }
    let quoted: Vec<String> = passages.iter().map(|p| format!("- <<<{p}>>>")).collect();
    Some(format!(
        "REWRITE is a short, plain version of ORIGINAL. A check found that REWRITE lost or changed a point of these ORIGINAL sentences:\n{}\nWhat the check saw: {}.\n\n\
         Work the point back in. Answer with ONLY a JSON array, one or two edits, never empty:\n\
         [{{\"from\": \"<one whole sentence of REWRITE, copied exactly>\", \"to\": \"<that sentence written again with the point in it>\", \"why\": \"<few words>\"}}]\n\
         - Pick the REWRITE sentence that should make the point. When none does, take the one it belongs next to and add one short sentence in \"to\".\n\
         - \"to\" is whole, correct sentences in the voice of REWRITE: everyday words, as short as it gets. Never paste the ORIGINAL sentence.\n\
         - Keep the point exact: numbers, dates, names, a \"not\", a limit, a duty, a question, who does it, and how sure it is (\"may\", \"can\", \"planned\").\n\
         - Leave every other sentence alone and add nothing new.\n\
         Example. ORIGINAL sentence: \"I regret to say that I will not be able to attend the review on 6 June.\" REWRITE: \"The slides are in the folder. Ask Noor if you need more.\" Answer: [{{\"from\": \"The slides are in the folder.\", \"to\": \"I can't make the review on 6 June. The slides are in the folder.\", \"why\": \"absence was lost\"}}]\n\n\
         ORIGINAL:\n<<<\n{original}\n>>>\nREWRITE:\n<<<\n{}\n>>>\n",
        quoted.join("\n"),
        reasons.join("; "),
        req.text
    ))
}

/// Asks the repair hop about original sentences that left little trace ([`THIN_KEY`]).
fn thin_hint(req: &TranslateRequest) -> String {
    let thin: Vec<String> = req
        .metadata
        .get(THIN_KEY)
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str())
                .map(|s| format!("<<<{s}>>>"))
                .collect()
        })
        .unwrap_or_default();
    if thin.is_empty() {
        return String::new();
    }
    format!(
        "- A word check found little trace of these ORIGINAL sentences in the REWRITE: {}. For each, ask what was done, by whom and to what. When the REWRITE says it in any words, leave it; when an action, cause or result is gone, put it back in as few plain words as you can, never the ORIGINAL sentence.\n",
        thin.join(" ")
    )
}

/// Hints of the repair brief from the term check and the opening check.
fn fix_hints(req: &TranslateRequest) -> String {
    let mut out = String::new();
    let terms: Vec<&str> = req
        .metadata
        .get(TERMS_KEY)
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
        .unwrap_or_default();
    if !terms.is_empty() {
        out.push_str(&format!(
            "- A term check found these words of the ORIGINAL absent from the REWRITE: {}. Where the REWRITE swapped one for a synonym or changed its form (a technical or domain term, a verb, a noun), put the ORIGINAL's word back with a \"kind\": \"term\" edit; skip any that is an ordinary word the REWRITE rephrased with the same meaning.\n",
            terms.join(", ")
        ));
    }
    if let Some(word) = req.metadata.get(OPENING_KEY).and_then(|v| v.as_str()) {
        out.push_str(&format!(
            "- The ORIGINAL opens with \"{word}\" and the REWRITE does not. If that changed the sentence form (a leading verb, a request, a question), restore the opening with a \"kind\": \"term\" edit.\n"
        ));
    }
    out
}

/// Register pass of the repair brief: restore voice markers the rewrite lost.
fn fix_register_clause(req: &TranslateRequest) -> String {
    let (class, markers) = register_of(req);
    let seen = markers.join("; ");
    let drift = match class {
        "casual" => format!("The ORIGINAL is casual, spoken or dictated text (markers: {seen}). The REWRITE may have tidied it: a capitalised sentence start the ORIGINAL keeps lowercase, a full stop the ORIGINAL leaves off, a dropped filler, hedge, self-correction, false start or laugh ('hey', 'oh actually no', 'like ... I mean', 'haha'), expanded contractions, a question or request turned into an imperative."),
        "formal" => format!("The ORIGINAL is formal (markers: {seen}). The REWRITE may have turned chatty: contractions, slang, fillers, fragments, a lost salutation or sign-off."),
        _ => "The REWRITE may have changed the ORIGINAL's register: casual text made polished, formal text made chatty, technical text made loose.".to_string(),
    };
    format!(
        "- Register pass, which is the one exception to \"meaning, not style\": {drift} Where it did, add an edit with \"kind\": \"register\" that puts the voice marker back, taking its wording from the ORIGINAL and leaving the REWRITE's other words alone. A register edit never changes a fact and never brings back a cut feeling or pleasantry sentence. Leave a REWRITE whose voice already matches untouched.\n"
    )
}

/// Repair-brief rule for claims that go missing or change with courtesy text.
const CLAIM_RULE: &str = "- A thank-you that says who did what is a claim: restore the name and what they did ('Aroha Ngata\'s planning kept it on track'), without the thanks. An aim ('we are committed to', 'we want to') that became a promise ('we will', 'we promise') goes back to an aim. Take out a contact route, place to visit or option the ORIGINAL does not offer, and turn advice to the reader back into the statement it was. Take out a judgement or degree the ORIGINAL does not give ('warm' is not 'really hot'; a measured result is not also 'it actually works'). A number keeps its unit, what it counts and where the count starts: '8 hours from issue' is not '8 hours', 'from 9 to 4 minutes' is not '9 to 4', '3 pm' is not '3'.\n";

/// Brief of the meaning check (style `judge`): the text is a rewrite of
/// [`ORIGINAL_KEY`], the answer the JSON [`crate::core::judge::parse`] reads.
/// `None` for any other request.
pub fn judge_prompt(req: &TranslateRequest) -> Option<String> {
    if req.metadata.get(STYLE_KEY).and_then(|v| v.as_str()) != Some("judge") {
        return None;
    }
    let original = req.metadata.get(ORIGINAL_KEY)?.as_str()?;
    Some(format!(
        "Below are an ORIGINAL text and a REWRITE of it. The rewrite deliberately changed wording, structure and order, and cut greetings, thanks and sentences that only express feelings or pledges; none of that is an error.\n\
         Find the places where a reader of the REWRITE would believe something that the ORIGINAL contradicts or does not say, or would miss a rule or fact. Go through every rule, condition and claim of the ORIGINAL, then every claim of the REWRITE, and check who does what to whom.\n\
         Report only these kinds:\n\
         - \"contradiction\": the REWRITE states the opposite or something incompatible: a swapped actor or object (\"Dana approves the request\" became \"staff must approve Dana\"), a requirement that became a promise or a fact (\"needs written consent\" became \"will be consented to\"), a flipped negation, a changed number, limit, date or order.\n\
         - \"dropped\": a condition, exception, limit, deadline or claim of the ORIGINAL is nowhere in the REWRITE.\n\
         - \"invented\": the REWRITE adds a fact, role, reason, offer or commitment that the ORIGINAL does not state or imply.\n\
         Set \"serious\" to true when a reader acting on the REWRITE would do the wrong thing, miss a duty, limit or condition, or believe a false fact; false for a nuance.\n\
         A synonym, a looser or tighter phrasing with the same practical effect, a change of tone, and anything implied by the ORIGINAL are not errors.\n\
         Answer with ONLY a JSON array, no prose and no code fence:\n\
         [{{\"kind\": \"contradiction|dropped|invented\", \"original\": \"<exact words of ORIGINAL, empty when invented>\", \"rewrite\": \"<exact words of REWRITE, empty when dropped>\", \"why\": \"<few words>\", \"serious\": true|false}}]\n\
         Answer [] when there is no such error.\n\
         ORIGINAL:\n\
         <<<\n\
         {original}\n\
         >>>\n\
         REWRITE:\n\
         <<<\n{}\n\
         >>>\n",
        req.text
    ))
}

/// Replaces Claude Code's own system prompt.
const SYSTEM_PROMPT: &str = "You write and edit text. Output only the text asked for.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cli {
    Claude,
    OpenCode,
}

pub struct CliLlm {
    cli: Cli,
    bin: Option<String>,
    /// Never empty; best-of runs take them in turn, a failed call the next one.
    models: Vec<String>,
    /// OpenCode only: agent the calls run as.
    agent: Option<String>,
}

/// `models`, else `model`, else `default`.
fn models(cfg: &ProviderSettings, default: &str) -> Vec<String> {
    let listed: Vec<String> = cfg
        .models
        .iter()
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty())
        .collect();
    if listed.is_empty() {
        vec![cfg.model.clone().unwrap_or_else(|| default.into())]
    } else {
        listed
    }
}

/// Whether the next of the `models` is worth a call: not when the CLI itself
/// cannot start, nor when the time for this call is used up.
fn another_model_may_work(err: &Error) -> bool {
    !matches!(
        err,
        Error::ProviderNotConfigured { .. } | Error::Timeout { .. }
    )
}

impl CliLlm {
    pub fn claude(cfg: &ProviderSettings) -> Self {
        Self {
            cli: Cli::Claude,
            bin: cfg.bin.clone(),
            models: models(cfg, "haiku"),
            agent: None,
        }
    }

    pub fn opencode(cfg: &ProviderSettings) -> Self {
        Self {
            cli: Cli::OpenCode,
            bin: cfg.bin.clone(),
            models: models(cfg, "opencode-go/deepseek-v4.1-flash"),
            agent: cfg.agent.clone(),
        }
    }

    /// Models in the order a call tries them. One best-of run starts every hop
    /// on the same model.
    fn order(&self, req: &TranslateRequest) -> Vec<&str> {
        let run = req.metadata.get(RUN_KEY).and_then(|v| v.as_u64());
        let first = run.unwrap_or(0) as usize % self.models.len();
        let (head, tail) = self.models.split_at(first);
        tail.iter().chain(head).map(String::as_str).collect()
    }

    fn name(&self) -> &'static str {
        match self.cli {
            Cli::Claude => CLAUDE_CLI,
            Cli::OpenCode => OPENCODE_CLI,
        }
    }

    fn program(&self) -> &'static str {
        match self.cli {
            Cli::Claude => "claude",
            Cli::OpenCode => "opencode",
        }
    }

    fn resolve(&self) -> Option<PathBuf> {
        let wanted = self.bin.as_deref().unwrap_or(self.program());
        crate::process::resolve_on_path(wanted)
    }

    fn command(&self, bin: &Path, model: &str) -> tokio::process::Command {
        let mut cmd = crate::process::command(bin);
        match self.cli {
            Cli::Claude => {
                cmd.args([
                    "-p",
                    "--setting-sources",
                    "",
                    "--model",
                    model,
                    "--tools",
                    "",
                    // The agent prompt, MCP tools and a saved session cost tokens
                    // and time a text edit has no use for.
                    "--strict-mcp-config",
                    "--no-session-persistence",
                    "--system-prompt",
                    SYSTEM_PROMPT,
                ])
                .env("CLAUDE_CODE_DISABLE_CLAUDE_MDS", "1")
                .env("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1")
                .env_remove("CLAUDECODE");
            }
            // The message comes from stdin: Windows caps a .cmd command line near 8 KB.
            Cli::OpenCode => {
                cmd.args(["run", "--archived", "-m", model, "--format", "json"]);
                if let Some(agent) = &self.agent {
                    cmd.args(["--agent", agent]);
                }
            }
        }
        cmd.current_dir(std::env::temp_dir());
        cmd
    }

    async fn run(
        &self,
        bin: &Path,
        model: &str,
        prompt: String,
        timeout_ms: u64,
    ) -> Result<String> {
        use crate::process::{run_with_input, RunError};
        let asked = prompt.clone();
        let output = match run_with_input(self.command(bin, model), prompt, timeout_ms).await {
            Ok(out) => out,
            Err(RunError::Spawn(e)) => {
                tracing::warn!("{}: cannot start {}: {e}", self.name(), bin.display());
                return Err(Error::ProviderNotConfigured {
                    name: self.name().into(),
                });
            }
            Err(RunError::Wait(e)) => {
                return Err(Error::BadResponse {
                    provider: self.name().into(),
                    reason: format!("waiting for {}: {e}", bin.display()),
                })
            }
            Err(RunError::Timeout) => return Err(Error::Timeout { timeout_ms }),
        };

        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        let text = match self.cli {
            Cli::Claude => {
                // `claude -p` prints its reason on stdout.
                if !output.status.success() {
                    return Err(classify_failure(
                        self.name(),
                        output.status.code(),
                        &format!("{stdout}\n{stderr}"),
                    ));
                }
                stdout.trim().to_string()
            }
            Cli::OpenCode => match parse_opencode_events(&stdout) {
                Ok(text) if output.status.success() || !text.is_empty() => text,
                Ok(_) => {
                    return Err(classify_failure(
                        self.name(),
                        output.status.code(),
                        &format!("{stderr}\n{stdout}"),
                    ))
                }
                Err(message) => {
                    return Err(classify_failure(
                        self.name(),
                        output.status.code(),
                        &message,
                    ))
                }
            },
        };
        let text = strip_restart(&strip_meta_line(&text), &asked);
        if text.is_empty() {
            return Err(Error::BadResponse {
                provider: self.name().into(),
                reason: format!("empty output{}", excerpt_suffix(&stderr)),
            });
        }
        Ok(text)
    }
}

#[async_trait]
impl Provider for CliLlm {
    fn info(&self) -> ProviderInfo {
        let (display, priority, free_tier) = match self.cli {
            Cli::Claude => ("Claude Code CLI", 60, "uses your Claude subscription"),
            Cli::OpenCode => ("OpenCode CLI", 61, "uses your OpenCode quota"),
        };
        ProviderInfo {
            name: self.name().into(),
            display_name: display.into(),
            kind: ProviderKind::Llm,
            priority,
            needs_key: false,
            max_chars: 20_000,
            auto_detect: true,
            languages: vec!["*".into()],
            free_tier: Some(free_tier.into()),
            configured: self.resolve().is_some(),
        }
    }

    fn default_timeout_ms(&self) -> Option<u64> {
        Some(DEFAULT_TIMEOUT_MS)
    }

    async fn translate_once(
        &self,
        req: &TranslateRequest,
        _cred: &Credential,
    ) -> Result<TranslateResponse> {
        let bin = self.resolve().ok_or_else(|| Error::ProviderNotConfigured {
            name: self.name().into(),
        })?;
        let prompt = build_prompt(req)?;
        let timeout_ms = req.timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS);
        let started = Instant::now();
        let mut failed: Vec<(&str, Error)> = Vec::new();
        let mut done = None;
        for model in self.order(req) {
            match self.run(&bin, model, prompt.clone(), timeout_ms).await {
                Ok(text) => {
                    done = Some((model, text));
                    break;
                }
                Err(err) => {
                    let next = another_model_may_work(&err);
                    failed.push((model, err));
                    if !next {
                        break;
                    }
                }
            }
        }
        let Some((model, text)) = done else {
            // The first model's error: it is the one the user asked for.
            return Err(failed.swap_remove(0).1);
        };
        let warnings = failed
            .iter()
            .map(|(name, err)| {
                format!(
                    "{}: {name} failed ({}), served by {model}",
                    self.name(),
                    err.code()
                )
            })
            .collect();
        Ok(TranslateResponse {
            text,
            detected_source: req.source_lang.clone(),
            target_lang: req.target_lang.clone(),
            provider: self.name().into(),
            engine: model.to_string(),
            latency_ms: started.elapsed().as_millis() as u64,
            request_id: String::new(),
            chars: Some(req.text.chars().count()),
            warnings,
        })
    }

    /// Never spends quota: a resolvable binary is the whole check.
    async fn probe(&self, _cred: &Credential) -> Result<()> {
        self.resolve()
            .map(|_| ())
            .ok_or_else(|| Error::ProviderNotConfigured {
                name: self.name().into(),
            })
    }
}

/// Cut first: short beats complete-looking.
const CUT: &str = "Cut hard: a reader should get it in half the words. Drop greetings, run-ups, closers, repeats, stock lines and anything the reader can already see or work out from the rest. Say each thing once, in the fewest words that still sound natural. The shorter the text, the shorter the result: a 2-line note stays 1 or 2 lines.";

/// Fewer, fuller sentences, for the hop back.
const JOIN: &str = "Aim for half as many sentences as the text has: put a point into another sentence as a few words, or leave it out when the rest makes it plain.";

/// What a cut may never lose, for the hop back.
const KEEP: &str = "keep every number, name, date, amount, deadline, condition, limit, caveat, negation, term and required action, and every claim or reason the reader could not work out from the rest";

/// The same limits for the fix hop, so it does not undo the cut.
const KEEP_FIX: &str = "every number, name, date, amount, deadline, condition, limit, required action, and every claim or reason the reader could not work out from the rest, must still be in the REWRITE; restore a dropped one in as few words as you can. The REWRITE was cut short on purpose: a missing repeat, run-up, closer or point that is plain from the rest is correct, so leave it out.";

/// A list the cut would otherwise fold into one sentence.
const LINES: &str = "The text has a list, or lines that each start with a label. It stays one: every item on its own line, in the same order, with its own marker or label. Shorten inside the lines; do not join lines into a sentence.";

/// A line with a list marker, or with a short label and a colon in front.
static ITEM: Lazy<Regex> = Lazy::new(|| {
    Regex::new(concat!(
        r"^\s*(?:[-*\u{2022}] |[0-9]+[.)\u{3001}] ?)\S",
        r"|^[^\s#|>][^:\u{ff1a}]{0,24}[:\u{ff1a}]\s*\S",
    ))
    .expect("item line")
});

/// Two item lines in a row, blank lines aside.
fn has_item_lines(text: &str) -> bool {
    let items: Vec<bool> = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| ITEM.is_match(l))
        .collect();
    items.windows(2).any(|w| w[0] && w[1])
}

/// The plain-words brief, with English examples only for English.
fn plain_words(target_lang: &str) -> String {
    let target = crate::core::lang::name_of(target_lang).unwrap_or(target_lang);
    let examples = if target_lang == "en" {
        " ('get', 'find out', 'look at', 'a lot', 'set up')"
    } else {
        ""
    };
    format!(
        "Say it in very plain, everyday {target}, with words and grammar a ten-year-old knows{examples}. Only terms the text needs stay as they are. Relaxed and natural, like talk; polish does not matter."
    )
}

/// The hop back into the source language takes the voice brief in place of the shape rules.
fn voice_back(req: &TranslateRequest) -> bool {
    req.metadata.contains_key(BACK_KEY)
}

/// Voice-keeping prompts apply to casual sources only; others get the plain brief.
fn not_casual(req: &TranslateRequest) -> bool {
    register_of(req).0 != "casual"
}

/// The full prompt sent on stdin. Pure, so tests need no process.
pub fn build_prompt(req: &TranslateRequest) -> Result<String> {
    if let Some(judge) = judge_prompt(req) {
        return Ok(judge);
    }
    let source = match req.source_lang.as_str() {
        "auto" => "its original language".to_string(),
        code => language_label(code),
    };
    let target = language_label(&req.target_lang);
    let style = req
        .metadata
        .get(STYLE_KEY)
        .and_then(|v| v.as_str())
        .unwrap_or("translate");
    let original = req.metadata.get(ORIGINAL_KEY).and_then(|v| v.as_str());
    let orig_lang = match req.metadata.get(ORIGINAL_LANG_KEY).and_then(|v| v.as_str()) {
        Some(code) if code != "auto" => language_label(code),
        _ => "its original language".to_string(),
    };

    if style == "fix" {
        let original = original
            .ok_or_else(|| Error::InvalidInput(format!("{STYLE_KEY} fix needs {ORIGINAL_KEY}")))?;
        if let Some(prompt) = drift_prompt(req, original) {
            return Ok(prompt);
        }
        let missing: Vec<&str> = req
            .metadata
            .get(MISSING_KEY)
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
            .unwrap_or_default();
        let missing = if missing.is_empty() {
            String::new()
        } else {
            format!(
                "- A fact check found these tokens of the ORIGINAL absent from the REWRITE: {}. Restore each exactly as written, with the same capitalisation (numbers as digits, not words); a later check puts the ORIGINAL paragraph back wherever one is still missing, so work an ordinary word such as a heading word or sentence opener into the rewritten sentence rather than skip it.\n",
                missing.join(", ")
            )
        };
        let register = if not_casual(req) {
            String::new()
        } else {
            fix_register_clause(req)
        };
        let hints = if not_casual(req) {
            thin_hint(req)
        } else {
            fix_hints(req)
        };
        if not_casual(req) {
            // Plain fix brief for non-casual sources.
            return Ok(format!(
                "Below are an ORIGINAL text and a REWRITE of it in {target}. The rewrite deliberately changed wording and structure and cut sentences that only express feelings, pledges or pleasantries; that is correct, do not undo it. \
                 Find every place where the REWRITE's meaning differs from the ORIGINAL: a missing or altered name, place, product, number, date, amount, currency, ID, version, path or code span; a flipped negation; a lost or added qualifier or certainty; a changed actor, cause or order (who did what to whom, and why); a dropped or invented claim. Check the ORIGINAL paragraph by paragraph: {KEEP_FIX} \
                 List the smallest repairs that restore that meaning, as ONLY a JSON array with no prose and no code fence:\n\
                 [{{\"from\": \"<exact substring of REWRITE>\", \"to\": \"<replacement>\", \"why\": \"<few words>\"}}]\n\
                 Output [] when the meaning already matches.\n\
                 Rules:\n\
                 - Each \"from\" is the shortest span that contains the error, usually one word or number; a clause only when a whole claim is missing, invented or inverted.\n\
                 - Repair meaning, not style: never restore a cut feeling, pledge or pleasantry sentence, never move wording or structure back toward the original, and leave anything already correct in meaning untouched. Fewer edits are better.\n\
                 {CLAIM_RULE}- Names must match the original letter for letter.\n\
                 - When a fact is missing, set \"from\" to the word right before where it belongs and \"to\" to that word plus the fact, written in the REWRITE's style; a fact from a cut sentence goes into the nearest kept sentence.\n\
                 {missing}{hints}{register}\
                 ORIGINAL ({orig_lang}):\n<<<\n{original}\n>>>\nREWRITE ({target}):\n<<<\n{}\n>>>\n",
                req.text
            ));
        }
        return Ok(format!(
            "Below are an ORIGINAL text and a REWRITE of it in {target}. The rewrite deliberately changed wording and structure and cut sentences that only express feelings, pledges or pleasantries; that is correct, do not undo it. \
             Find every place where the REWRITE's meaning differs from the ORIGINAL: a missing or altered name, place, product, number, date, amount, currency, ID, version, path or code span; a flipped negation; a lost or added qualifier or certainty; a changed actor, cause or order (who did what to whom, and why); a dropped or invented claim; a domain term swapped for a synonym ('attempts' for 'retries', 'acquisition point' for 'collection point', 'commit' for 'commitment'); a changed sentence form (a lost leading verb, a request turned into a command or the reverse, a question turned into a statement); a changed condition, quantifier or modality ('not before', 'within one minute', 'any of the three', 'is used as' turned into 'will be used, maybe'); an invented clause, detail or commitment. \
             List the smallest repairs that restore that meaning, as ONLY a JSON array with no prose and no code fence:\n\
             [{{\"from\": \"<exact substring of REWRITE>\", \"to\": \"<replacement>\", \"why\": \"<few words>\"}}]\n\
             Output [] when the meaning already matches.\n\
             Rules:\n\
             - Each \"from\" is the shortest span that contains the error, usually one word or number; a clause only when a whole claim is missing, invented or inverted.\n\
             - Repair meaning, not style: never restore a cut feeling, pledge or pleasantry sentence, never move wording or structure back toward the original beyond the term, form or condition that changed, and leave anything already correct in meaning untouched. Delete an invented clause with an empty \"to\". Fewer edits are better.\n\
             - Add \"kind\": \"term\" to an edit of at most 3 words that puts back a swapped term, a changed sentence form, condition, quantifier or modality, or deletes an invented word or clause; put the ORIGINAL's own words in \"to\".\n\
             {CLAIM_RULE}- Names must match the original letter for letter.\n\
             - When a fact is missing, set \"from\" to the word right before where it belongs and \"to\" to that word plus the fact, written in the REWRITE's style; a fact from a cut sentence goes into the nearest kept sentence.\n\
             {missing}{hints}{register}\
             ORIGINAL ({orig_lang}):\n<<<\n{original}\n>>>\nREWRITE ({target}):\n<<<\n{}\n>>>\n",
            req.text
        ));
    }

    let mut prompt = String::new();
    if let Some(history) = req.metadata.get(HISTORY_KEY) {
        let field = |key: &str| {
            history
                .get(key)
                .and_then(|v| v.as_str())
                .ok_or_else(|| Error::InvalidInput(format!("{HISTORY_KEY}.{key} must be a string")))
        };
        prompt.push_str(&format!(
            "The previous step turned this input:\n<<<\n{}\n>>>\ninto:\n<<<\n{}\n>>>\nKeep its choices; do not undo them.\n\n",
            field("input")?,
            field("output")?
        ));
    }
    if let Some(original) = original {
        prompt.push_str(&format!(
            "The text you receive may have passed through machine translation and drifted from the original. Original (in {orig_lang}):
<<<
{original}
>>>
First compare the text with the original. Wherever meaning was lost, changed or added (names spelled differently, numbers, dates, currencies, negations, qualifiers, who did what to whom, a dropped clause), fix it with the smallest possible change. Do not copy the original's phrasing or structure back in; only repair meaning. Then do the task below on the repaired text.

"
        ));
    }
    let instructions = match style {
        "translate" => format!(
            "Translate the text below from {source} into {target}. Keep the meaning, tone and \
             formatting; keep every name, number, URL, code span, placeholder and markup exactly \
             as written. Output only the {target} translation, with no preamble or notes."
        ),
        "humanize" if voice_back(req) => format!(
            "Translate the text below from {source} into {target} the way one particular person would write it up in their own words, for people they know. Avoid the most predictable word or phrase at each point: where an AI would write 'significant', 'crucial', 'ensure', 'foster', 'enhance', 'seamless', 'landscape', 'navigate' or 'robust', pick the plainer or more idiomatic thing a person actually says.{} Let the rhythm be uneven: a short sentence, then a long one that runs on a bit, a fragment now and then. Prefer concrete verbs and idioms over abstract nouns. Do not make every paragraph the same shape, and do not end paragraphs on a neat summarising line. {CUT} {JOIN} {} Hard rules: {KEEP} (you may reorder sentences within a paragraph); keep who did what, also inside a thank-you; keep who a sentence is about, so a statement about the writer's side never becomes advice to the reader; keep an aim an aim ('we're committed to', 'we want to' is no promise and no 'we will'); offer no contact route, place to visit or option the text does not offer; copy names, IDs, paths, URLs, code spans, placeholders and markup exactly; add no new fact, example or opinion; keep the certainty. Output only the {target} text, with no preamble or notes.",
            if register_of(req).0 == "formal" { "" } else { " Use contractions." },
            plain_words(&req.target_lang)
        ),
        "humanize" if not_casual(req) => format!(
            "Translate the text below from {source} into {target}, and while translating rewrite it the way a capable person writes to one reader, not the way an AI writes. Fix the shape, not just the words: state claims directly instead of 'not just X, it's Y' or 'X, not Y' foils nobody raised; drop filler openers ('In today's...', 'When it comes to', 'It's worth noting'), signpost closers and summary lines, run-ups ('Here's the thing'), deep-sounding sayings ('At its core'), inflated significance and promotional adjectives, and reflexive lists of three. Use plain words and varied sentence length. Delete sentences that only express feelings or pledges (thanks for patience or hard work, excitement, pride, 'we remain committed', 'we look forward') and closing pleasantries. Before deleting one, move any name, place, number, date or amount in it into a sentence you keep. A thank-you that says who did what is a fact: cut the thanks, keep the person and what they did ('Aroha Ngata's planning kept every stage on track'). A plan or aim stays a plan or aim, never a promise. Hard rules: keep every fact, name, number, date, currency, ID, path, URL and code span exactly as written (copy names letter for letter, do not translate or respell them); keep placeholders and markup untouched; add nothing that is not in the text; keep the meaning and certainty. Output only the rewritten {target} text, with no preamble or notes."
        ),
        "humanize" => format!(
            "Translate the text below from {source} into {target}, and while translating rewrite it the way a capable person writes to one reader, not the way an AI writes. Fix the shape, not just the words: state claims directly instead of 'not just X, it's Y' or 'X, not Y' foils nobody raised; drop filler openers ('In today's...', 'When it comes to', 'It's worth noting'), signpost closers and summary lines, run-ups ('Here's the thing'), deep-sounding sayings ('At its core'), inflated significance and promotional adjectives, and reflexive lists of three. Use plain words and varied sentence length. Delete boilerplate sentences that only express feelings or pledges (thanks for patience or hard work, excitement, pride, 'we remain committed', 'we look forward') and closing pleasantries. Before deleting one, move any name, place, number, date or amount in it into a sentence you keep. A thank-you that says who did what is a fact: cut the thanks, keep the person and what they did ('Aroha Ngata's planning kept every stage on track'). A plan or aim stays a plan or aim, never a promise. Hard rules: keep every fact, name, number, date, currency, ID, path, URL and code span exactly as written (copy names letter for letter, do not translate or respell them); keep placeholders and markup untouched; add nothing that is not in the text (no clause, detail, example, reason or commitment of your own); keep the meaning and certainty. Keep every domain term as written and never swap it for a synonym ('attempts' stays 'attempts', 'rollback line' stays 'rollback line', 'page' stays 'page'). Keep conditions, quantifiers, negations, order and modality exactly: 'not before', 'within', 'at least', 'any of', 'will' versus 'may', and add no hedge. Keep the sentence form and mood: a leading verb stays ('Gives the times' is not 'Times are shown'), a request or question stays one, an imperative stays one. Keep the source's punctuation, plain ASCII hyphens and quotes included. Output only the rewritten {target} text, with no preamble or notes."
        ),
        other => {
            return Err(Error::InvalidInput(format!(
                "{STYLE_KEY} must be translate, humanize, fix or judge (with {ORIGINAL_KEY}), got {other}"
            )))
        }
    };
    prompt.push_str(&instructions);
    // Only a casual source's markers need naming.
    if style == "humanize" && !not_casual(req) {
        prompt.push_str("\n\n");
        prompt.push_str(&register_clause(req));
    }
    if let Some(clause) = preserve_clause(req) {
        prompt.push_str("\n\n");
        prompt.push_str(&clause);
    }
    if style == "humanize" && has_item_lines(&req.text) {
        prompt.push_str("\n\n");
        prompt.push_str(LINES);
    }
    prompt.push_str("\n\nText:\n<<<\n");
    prompt.push_str(&req.text);
    prompt.push_str("\n>>>\n");
    Ok(prompt)
}

fn language_label(code: &str) -> String {
    match crate::core::lang::name_of(code) {
        Some(name) => format!("{name} ({code})"),
        None => code.to_string(),
    }
}

/// Drop a leading "Here is the translation:" style line the model adds anyway.
/// The prompt's `<<<` and `>>>` lines go too when the model copies them.
pub fn strip_meta_line(text: &str) -> String {
    let text = text.trim();
    let text = text.strip_prefix("<<<\n").unwrap_or(text);
    let text = text.strip_suffix("\n>>>").unwrap_or(text).trim();
    let (first, rest) = match text.split_once('\n') {
        Some((first, rest)) => (first.trim(), rest),
        None => return text.to_string(),
    };
    let lower = first.to_lowercase();
    let english = [
        "here is",
        "here's",
        "sure",
        "certainly",
        "translation:",
        "rewritten",
    ];
    let meta = (first.ends_with(':') || first.ends_with('：'))
        && (english.iter().any(|p| lower.starts_with(p))
            || first.starts_with("以下是")
            || first.starts_with("以下は")
            || lower.contains("translation")
            || first.contains("翻译")
            || first.contains("翻訳"));
    if meta {
        rest.trim().to_string()
    } else {
        text.to_string()
    }
}

/// Drop a false start: everything up to a mid-text "Here's the correct output:" line
/// the model writes after second-guessing a draft. Kept when the prompt has that line.
pub fn strip_restart(text: &str, prompt: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let cut = lines.iter().enumerate().skip(1).rev().find(|(_, l)| {
        let t = l.trim();
        let lower = t.to_lowercase();
        let last = lower.rsplit(". ").next().unwrap_or(&lower);
        t.ends_with(':')
            && (last.starts_with("here's the") || last.starts_with("here is the"))
            && ["output", "version", "text", "rewrite", "translation"]
                .iter()
                .any(|w| last.contains(w))
            && !prompt.contains(t)
    });
    match cut {
        Some((i, _)) if lines[i + 1..].iter().any(|l| !l.trim().is_empty()) => {
            lines[i + 1..].join("\n").trim().to_string()
        }
        _ => text.to_string(),
    }
}

/// Assistant text from `opencode run --format json` (one JSON event per line).
/// `Err` carries the message of an `error` event.
pub fn parse_opencode_events(stdout: &str) -> std::result::Result<String, String> {
    let mut text = String::new();
    for line in stdout.lines() {
        let Ok(event) = serde_json::from_str::<serde_json::Value>(line.trim()) else {
            continue;
        };
        match event.get("type").and_then(|t| t.as_str()) {
            Some("text") => {
                if let Some(part) = event.pointer("/part/text").and_then(|t| t.as_str()) {
                    text.push_str(part);
                }
            }
            Some("error") => {
                let message = event
                    .pointer("/error/message")
                    .or_else(|| event.pointer("/error/data/message"))
                    .and_then(|m| m.as_str())
                    .map(str::to_string)
                    .unwrap_or_else(|| event["error"].to_string());
                return Err(message);
            }
            _ => {}
        }
    }
    Ok(text.trim().to_string())
}

fn classify_failure(provider: &str, exit: Option<i32>, output: &str) -> Error {
    let lower = output.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    if has(&[
        "quota",
        "usage limit",
        "credit balance",
        "out of credits",
        "limit reached",
    ]) {
        Error::QuotaExhausted {
            provider: provider.into(),
            retry_after_secs: None,
        }
    } else if has(&[
        "rate limit",
        "rate-limit",
        "too many requests",
        "429",
        "overloaded",
    ]) {
        Error::RateLimited {
            provider: provider.into(),
            retry_after_secs: None,
        }
    } else {
        Error::BadResponse {
            provider: provider.into(),
            reason: format!(
                "exit {}{}",
                exit.map_or("by signal".into(), |c| c.to_string()),
                excerpt_suffix(output)
            ),
        }
    }
}

/// `: ` and the start of the CLI's output. Its startup warnings come last, so
/// they cannot crowd the reason out.
fn excerpt_suffix(output: &str) -> String {
    let (warnings, reason): (Vec<&str>, Vec<&str>) = output
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .partition(|l| l.starts_with("Warning:"));
    let ordered = [reason, warnings].concat().join("\n");
    let trimmed = ordered.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let excerpt: String = trimmed.chars().take(300).collect();
    format!(": {excerpt}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn req(style: Option<&str>, history: Option<serde_json::Value>) -> TranslateRequest {
        let mut metadata = BTreeMap::new();
        if let Some(style) = style {
            metadata.insert(STYLE_KEY.to_string(), serde_json::json!(style));
        }
        if let Some(history) = history {
            metadata.insert(HISTORY_KEY.to_string(), history);
        }
        TranslateRequest {
            text: "Aroha owes NZD 18,900.".into(),
            source_lang: "en".into(),
            target_lang: "zh".into(),
            provider: None,
            fallback_chain: Vec::new(),
            preserve: Vec::new(),
            timeout_ms: None,
            idempotency_key: None,
            metadata,
        }
    }

    #[test]
    fn translate_style_is_the_default() {
        let p = build_prompt(&req(None, None)).unwrap();
        assert!(p.starts_with("Translate the text below from English (en) into Chinese"));
        assert!(p.contains("Output only the"));
        assert!(!p.contains("capable person"));
        assert!(p.ends_with("<<<\nAroha owes NZD 18,900.\n>>>\n"));
    }

    #[test]
    fn humanize_style_uses_the_rewrite_brief() {
        let p = build_prompt(&req(Some("humanize"), None)).unwrap();
        assert!(p.contains("the way a capable person writes to one reader"));
        assert!(p.contains("copy names letter for letter"));
        assert!(p.contains("only express feelings or pledges"));
        assert!(p.contains("move any name, place, number, date or amount"));
        assert!(!p.contains("{source}") && !p.contains("{target}"));
        assert!(!p.contains("previous step"));
    }

    #[test]
    fn preserve_spans_are_listed_before_the_text() {
        let mut r = req(Some("humanize"), None);
        r.text = "Run `make test` now.".into();
        r.metadata.insert(
            PRESERVE_KEY.into(),
            serde_json::json!(["`make test`", "https://x.io"]),
        );
        let p = build_prompt(&r).unwrap();
        assert!(p.contains(
            "These spans must appear in your output exactly as written, character for character; a quotation among them stays untranslated and inside quotation marks:\n`make test`\nhttps://x.io\n\nText:\n<<<\nRun `make test` now.\n>>>\n"
        ));
        assert!(!build_prompt(&req(Some("humanize"), None))
            .unwrap()
            .contains("These spans"));
    }

    #[test]
    fn history_is_prepended() {
        let history = serde_json::json!({"input": "in-text", "output": "out-text"});
        let p = build_prompt(&req(Some("humanize"), Some(history))).unwrap();
        assert!(p.starts_with(
            "The previous step turned this input:\n<<<\nin-text\n>>>\ninto:\n<<<\nout-text\n>>>\nKeep its choices; do not undo them."
        ));
        assert!(p.contains("capable person"));
    }

    #[test]
    fn bad_style_or_history_is_invalid_input() {
        assert_eq!(
            build_prompt(&req(Some("judge"), None)).unwrap_err().code(),
            "INVALID_INPUT",
            "nothing to compare with"
        );
        let r = with(req(Some("judge"), None), ORIGINAL_KEY, "Dana approves it.");
        let p = build_prompt(&r).unwrap();
        assert!(p.contains("ORIGINAL:\n<<<\nDana approves it.\n>>>\nREWRITE:\n<<<\n"));
        assert!(p.contains("[{\"kind\": \"contradiction|dropped|invented\""));
        assert_eq!(
            build_prompt(&req(Some("poem"), None)).unwrap_err().code(),
            "INVALID_INPUT"
        );
        let history = serde_json::json!({"input": 1});
        assert_eq!(
            build_prompt(&req(None, Some(history))).unwrap_err().code(),
            "INVALID_INPUT"
        );
    }

    #[test]
    fn best_of_runs_take_the_models_in_turn() {
        let cfg = |toml: &str| toml::from_str::<ProviderSettings>(toml).unwrap();
        let run = |llm: &CliLlm, n: Option<u64>| {
            let mut r = req(None, None);
            if let Some(n) = n {
                r.metadata.insert(RUN_KEY.into(), n.into());
            }
            llm.order(&r)[0].to_string()
        };
        let two = CliLlm::opencode(&cfg(r#"model = "x"
models = ["a", " ", "b"]"#));
        assert_eq!(run(&two, None), "a", "outside best-of");
        let turns: Vec<_> = (0..4).map(|n| run(&two, Some(n))).collect();
        assert_eq!(turns, ["a", "b", "a", "b"]);
        let mut second = req(None, None);
        second.metadata.insert(RUN_KEY.into(), 1.into());
        assert_eq!(two.order(&second), ["b", "a"], "a failed call wraps around");
        // One model, or blanks only: every run uses `model`, else the default.
        let one = CliLlm::opencode(&cfg(r#"model = "x"
models = [""]"#));
        assert_eq!(run(&one, Some(3)), "x");
        assert_eq!(run(&CliLlm::claude(&cfg("")), Some(1)), "haiku");
    }

    #[test]
    fn opencode_runs_as_the_configured_agent() {
        let args = |settings: &str| -> Vec<String> {
            CliLlm::opencode(&toml::from_str(settings).unwrap())
                .command(Path::new("opencode"), "m")
                .as_std()
                .get_args()
                .map(|a| a.to_string_lossy().into_owned())
                .collect()
        };
        assert!(!args("").iter().any(|a| a == "--agent"));
        assert!(args(r#"agent = "plain-text""#).ends_with(&["--agent".into(), "plain-text".into()]));
    }

    /// A stand-in for `opencode`: models named `bad*` are rate limited.
    #[cfg(unix)]
    fn stub(dir: &Path, models: &str) -> CliLlm {
        use std::os::unix::fs::PermissionsExt;
        let bin = dir.join("opencode-stub");
        let script = r#"#!/bin/sh
cat > /dev/null
case "$4" in
bad*) echo '{"type":"error","error":{"message":"429 Too Many Requests"}}'; exit 1 ;;
*) echo '{"type":"text","part":{"type":"text","text":"done"}}' ;;
esac
"#;
        std::fs::write(&bin, script).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        CliLlm::opencode(
            &toml::from_str(&format!(
                "bin = {:?}\nmodels = {models}",
                bin.display().to_string()
            ))
            .unwrap(),
        )
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_failed_model_hands_the_call_to_the_next_one() {
        let dir = tempfile::tempdir().unwrap();
        let cred = Credential {
            provider: OPENCODE_CLI.into(),
            label: "default".into(),
            fields: Default::default(),
        };
        let r = req(Some("humanize"), None);
        let out = stub(dir.path(), r#"["bad-1", "good"]"#)
            .translate_once(&r, &cred)
            .await
            .unwrap();
        assert_eq!((out.text.as_str(), out.engine.as_str()), ("done", "good"));
        assert_eq!(
            out.warnings,
            ["opencode-cli: bad-1 failed (RATE_LIMITED), served by good"]
        );
        let out = stub(dir.path(), r#"["good", "bad-1"]"#)
            .translate_once(&r, &cred)
            .await
            .unwrap();
        assert!(out.warnings.is_empty());
        let err = stub(dir.path(), r#"["bad-1", "bad-2"]"#)
            .translate_once(&r, &cred)
            .await
            .unwrap_err();
        assert_eq!(err.code(), "RATE_LIMITED");
    }

    #[test]
    fn only_a_model_failure_moves_to_the_next_model() {
        let limited = classify_failure("c", Some(1), "429 Too Many Requests");
        assert!(another_model_may_work(&limited));
        assert!(!another_model_may_work(&Error::Timeout { timeout_ms: 1 }));
        assert!(!another_model_may_work(&Error::ProviderNotConfigured {
            name: "c".into()
        }));
    }

    #[test]
    fn claude_runs_without_the_agent_prompt_mcp_or_a_saved_session() {
        let cmd =
            CliLlm::claude(&ProviderSettings::default()).command(Path::new("claude"), "haiku");
        let args: Vec<_> = cmd
            .as_std()
            .get_args()
            .map(|a| a.to_string_lossy())
            .collect();
        let at = args.iter().position(|a| a == "--system-prompt").unwrap();
        assert_eq!(args[at + 1], SYSTEM_PROMPT);
        for flag in ["--strict-mcp-config", "--no-session-persistence"] {
            assert!(args.iter().any(|a| a == flag), "{flag}");
        }
    }

    fn with(mut r: TranslateRequest, key: &str, value: &str) -> TranslateRequest {
        r.metadata.insert(key.to_string(), serde_json::json!(value));
        r
    }

    #[test]
    fn original_is_added_before_the_instructions() {
        let r = with(req(Some("humanize"), None), ORIGINAL_KEY, "Ask Aroha.");
        let r = with(r, ORIGINAL_LANG_KEY, "en");
        let p = build_prompt(&r).unwrap();
        let orig = p
            .find(
                "drifted from the original. Original (in English (en)):
<<<
Ask Aroha.
>>>",
            )
            .expect("original block");
        assert!(orig < p.find("capable person").unwrap());
        assert!(p.contains("Then do the task below on the repaired text."));
        assert!(!build_prompt(&req(Some("humanize"), None))
            .unwrap()
            .contains("drifted"));
    }

    #[test]
    fn fix_style_lists_missing_facts_only_when_given() {
        let r = with(req(Some("fix"), None), ORIGINAL_KEY, "Pay $24.95 by 2 May.");
        assert!(!build_prompt(&r).unwrap().contains("A fact check found"));
        let mut r = r;
        r.metadata
            .insert(MISSING_KEY.into(), serde_json::json!(["$24.95", "2"]));
        let p = build_prompt(&r).unwrap();
        assert!(p.contains("absent from the REWRITE: $24.95, 2. Restore each exactly as written"));
    }

    #[test]
    fn fix_style_compares_rewrite_with_original() {
        let r = with(req(Some("fix"), None), ORIGINAL_KEY, "Ask Aroha.");
        let mut r = with(r, ORIGINAL_LANG_KEY, "en");
        r.source_lang = "auto".into();
        r.target_lang = "en".into();
        let p = build_prompt(&r).unwrap();
        assert!(p.starts_with("Below are an ORIGINAL text and a REWRITE of it in English (en)."));
        assert!(p.contains("as ONLY a JSON array") && p.contains("Output [] when"));
        assert!(p.contains("who did what to whom"));
        assert!(p.contains("Repair meaning, not style: never restore a cut feeling"));
        assert!(p.contains(r#"[{"from": "<exact substring of REWRITE>""#));
        assert!(p.contains(
            "ORIGINAL (English (en)):
<<<
Ask Aroha.
>>>
REWRITE (English (en)):
<<<
Aroha owes NZD 18,900.
>>>"
        ));
        assert_eq!(
            build_prompt(&req(Some("fix"), None)).unwrap_err().code(),
            "INVALID_INPUT",
            "fix without the original"
        );
    }

    fn with_register(r: TranslateRequest, class: &str, markers: &[&str]) -> TranslateRequest {
        let mut r = r;
        r.metadata.insert(
            REGISTER_KEY.into(),
            serde_json::json!({"register": class, "markers": markers}),
        );
        r
    }

    #[test]
    fn the_hop_back_cuts_and_uses_plain_words() {
        let mut r = req(Some("humanize"), None);
        r.source_lang = "zh".into();
        r.target_lang = "en".into();
        assert!(!build_prompt(&r).unwrap().contains(CUT));
        r.metadata.insert(BACK_KEY.into(), true.into());
        let p = build_prompt(&r).unwrap();
        assert!(
            p.contains(CUT) && p.contains(JOIN) && p.contains(KEEP),
            "{p}"
        );
        assert!(p.contains("everyday English, with words"), "{p}");
        assert!(p.contains("'find out'"), "{p}");
        r.target_lang = "ja".into();
        let p = build_prompt(&r).unwrap();
        assert!(p.contains("everyday Japanese, with words"), "{p}");
        assert!(!p.contains("'find out'"), "{p}");
    }

    #[test]
    fn the_fix_hop_leaves_the_cut_alone() {
        let r = with(req(Some("fix"), None), ORIGINAL_KEY, "Pay by May 3.");
        let p = build_prompt(&r).unwrap();
        assert!(p.contains(KEEP_FIX), "{p}");
        assert!(p.contains("amount, deadline, condition"), "{p}");
    }

    #[test]
    fn humanize_carries_the_casual_register_directive_after_the_brief() {
        let r = with_register(
            req(Some("humanize"), None),
            "casual",
            &["lowercase sentence starts", "no final full stops"],
        );
        let p = build_prompt(&r).unwrap();
        let brief = p.find("capable person").unwrap();
        let reg = p
            .find("the source is casual, spoken or dictated text")
            .unwrap();
        assert!(brief < reg && reg < p.find("\n\nText:\n<<<").unwrap());
        assert!(p.contains("Markers seen: lowercase sentence starts; no final full stops."));
        assert!(p.contains("'can you go through' stays a question"));
        assert!(p.contains("Do not capitalise a sentence start the source leaves lowercase"));
    }

    #[test]
    fn humanize_register_directive_follows_the_class() {
        let formal = build_prompt(&with_register(
            req(Some("humanize"), None),
            "formal",
            &["capitalised complete sentences"],
        ))
        .unwrap();
        // Only a casual source gets a register clause; others get the plain brief.
        assert!(!formal.contains("Register"));
        assert!(formal.contains("Delete sentences that only express feelings or pledges"));
        let none = build_prompt(&req(Some("humanize"), None)).unwrap();
        assert!(!none.contains("Register"));
        // Plain translation keeps its own brief.
        assert!(!build_prompt(&req(None, None)).unwrap().contains("Register"));
    }

    #[test]
    fn fix_prompt_asks_for_register_edits_against_the_original() {
        let r = with_register(
            with(req(Some("fix"), None), ORIGINAL_KEY, "hey, ask Aroha"),
            "casual",
            &["lowercase sentence starts"],
        );
        let p = build_prompt(&r).unwrap();
        assert!(p.contains("Register pass, which is the one exception to \"meaning, not style\""));
        assert!(p.contains(
            "The ORIGINAL is casual, spoken or dictated text (markers: lowercase sentence starts)"
        ));
        assert!(p.contains("\"kind\": \"register\""));
        assert!(p.find("Register pass").unwrap() < p.find("ORIGINAL (").unwrap());
        // A non-casual source gets the plain meaning check, no register pass.
        let p = build_prompt(&with(req(Some("fix"), None), ORIGINAL_KEY, "Ask Aroha.")).unwrap();
        assert!(!p.contains("Register pass") && !p.contains("register"));
        assert!(p.contains("Repair meaning, not style"));
    }

    #[test]
    fn fix_prompt_lists_drift_put_backs_in_every_register() {
        let base = with(req(Some("fix"), None), ORIGINAL_KEY, "Do not restart it.");
        for reg in ["casual", "formal"] {
            let mut r = with_register(base.clone(), reg, &[]);
            assert!(!build_prompt(&r)
                .unwrap()
                .contains("A check found that REWRITE lost"));
            r.metadata.insert(
                DRIFT_KEY.into(),
                serde_json::json!({"passages": ["Do not restart it."], "reasons": ["kept original paragraph (negation: 1 in the original, 0 in the rewrite)"]}),
            );
            let p = build_prompt(&r).unwrap();
            assert!(p.contains("<<<Do not restart it.>>>"), "{reg}: {p}");
            assert!(
                p.contains("What the check saw: kept original paragraph (negation"),
                "{reg}"
            );
        }
    }

    #[test]
    fn fix_prompt_lists_term_and_opening_hints_only_when_given() {
        let r = with_register(
            with(
                req(Some("fix"), None),
                ORIGINAL_KEY,
                "gives the times after 6 attempts",
            ),
            "casual",
            &["lowercase sentence starts"],
        );
        let p = build_prompt(&r).unwrap();
        assert!(!p.contains("A term check found") && !p.contains("opens with"));
        let mut r = r;
        r.metadata
            .insert(TERMS_KEY.into(), serde_json::json!(["attempts", "times"]));
        r.metadata
            .insert(OPENING_KEY.into(), serde_json::json!("Gives"));
        // Hints are casual-only; a formal source with the same hints gets none.
        let formal = with_register(r.clone(), "formal", &[]);
        assert!(!build_prompt(&formal)
            .unwrap()
            .contains("absent from the REWRITE: attempts"));
        let p = build_prompt(&r).unwrap();
        assert!(
            p.contains("absent from the REWRITE: attempts, times. Where the REWRITE swapped one")
        );
        assert!(p.contains("The ORIGINAL opens with \"Gives\" and the REWRITE does not"));
        assert!(p.contains("Add \"kind\": \"term\" to an edit of at most 3 words"));
    }

    #[test]
    fn humanize_brief_forbids_synonym_swaps_and_inventions() {
        let casual = with_register(req(Some("humanize"), None), "casual", &[]);
        let p = build_prompt(&casual).unwrap();
        assert!(p.contains("never swap it for a synonym"));
        assert!(p.contains("no clause, detail, example, reason or commitment of your own"));
        assert!(p.contains("a leading verb stays"));
        // Greetings and thanks are kept only for casual sources (register clause).
        let p = build_prompt(&req(Some("humanize"), None)).unwrap();
        assert!(!p.contains("own short greeting"));
        assert!(p.contains("copy names letter for letter"));
    }

    #[test]
    fn only_a_text_with_item_lines_is_told_to_keep_them() {
        let prompt = |text: &str, style| {
            let mut r = req(style, None);
            r.text = text.into();
            build_prompt(&r).unwrap()
        };
        for text in [
            "To do:\n\n- Ring Aroha\n- Book the van",
            "1. Stop the pump\n2. Close the valve",
            "Sat: open till noon\nSun: closed",
            "Q: Is parking free?\nA: Yes, all day.",
            "\u{5468}\u{4e00}\u{ff1a}3 \u{4ef6}\n\u{5468}\u{4e8c}\u{ff1a}5 \u{4ef6}",
        ] {
            assert!(prompt(text, Some("humanize")).contains(LINES), "{text}");
            assert!(!prompt(text, None).contains(LINES), "{text}");
        }
        for text in [
            "Hi Aroha,\n\nThe van is booked. Ring me before 5 pm.",
            "Note: the van is late.\n\nPlease wait inside.",
            "| Day | Van |\n| --- | --- |\n| Mon | 2 |",
        ] {
            assert!(!prompt(text, Some("humanize")).contains(LINES), "{text}");
        }
    }

    #[test]
    fn auto_source_is_described() {
        let mut r = req(None, None);
        r.source_lang = "auto".into();
        assert!(build_prompt(&r)
            .unwrap()
            .contains("from its original language"));
    }

    #[test]
    fn meta_line_is_stripped() {
        assert_eq!(strip_meta_line("Here is the translation:\n你好"), "你好");
        assert_eq!(strip_meta_line("以下是翻译：\n你好"), "你好");
        assert_eq!(strip_meta_line("你好"), "你好");
        assert_eq!(strip_meta_line("<<<\nBring a coat.\n>>>"), "Bring a coat.");
        assert_eq!(
            strip_meta_line("Steps:\n1. one"),
            "Steps:\n1. one",
            "only meta openers go"
        );
    }

    #[test]
    fn false_start_before_corrected_output_is_dropped() {
        let out = "Draft with an invented VPN claim.\n\nWait, I shouldn't add anything. Here's the correct output:\n\nReal text.";
        assert_eq!(strip_restart(out, "src"), "Real text.");
        let doc = "Run it.\nHere is the output:\nok";
        assert_eq!(strip_restart(doc, "Run it.\nHere is the output:\nok"), doc);
        assert_eq!(strip_restart("a\nb", "p"), "a\nb");
    }

    #[test]
    fn opencode_events_yield_text_or_error() {
        let ok = r#"{"type":"step_start","part":{"type":"step-start"}}
{"type":"text","part":{"type":"text","text":"你好"}}
{"type":"step_finish","part":{"type":"step-finish","reason":"stop"}}"#;
        assert_eq!(parse_opencode_events(ok).unwrap(), "你好");
        let err = r#"{"type":"error","error":{"type":"provider.no-route","message":"Model unavailable: x"}}"#;
        assert_eq!(
            parse_opencode_events(err).unwrap_err(),
            "Model unavailable: x"
        );
    }

    #[test]
    fn failures_are_classified() {
        assert_eq!(
            classify_failure("c", Some(1), "Usage limit reached").code(),
            "QUOTA_EXHAUSTED"
        );
        assert_eq!(
            classify_failure("c", Some(1), "429 Too Many Requests").code(),
            "RATE_LIMITED"
        );
        let noise = format!("Warning: {}\nboom", "x".repeat(400));
        let other = classify_failure("c", Some(3), &noise);
        assert_eq!(other.code(), "BAD_RESPONSE");
        assert!(other.to_string().contains("exit 3: boom"), "{other}");
    }

    #[test]
    fn info_is_keyless_llm() {
        let p = CliLlm::claude(&Default::default());
        let info = p.info();
        assert_eq!(info.name, CLAUDE_CLI);
        assert_eq!(info.kind, ProviderKind::Llm);
        assert!(!info.needs_key);
        assert_eq!(
            CliLlm::opencode(&Default::default()).info().name,
            OPENCODE_CLI
        );
    }
}
