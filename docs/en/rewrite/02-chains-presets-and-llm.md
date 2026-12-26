**English** · [简体中文](../../zh-cn/rewrite/02-chains-presets-and-llm.md)

# Round trip — Chains, presets and LLM hops

[← Domain overview](OVERVIEW.md) · [Documentation index](../README.md)

A round trip is a list of hops. Machine translation changes the words and keeps
the sentence structure; an LLM hop can rebuild the sentences. A chain mixes the
two, and presets are chains that were measured and named.

## How a chain works

A hop is `[engine:]lang`. A chain is a comma-separated list of hops, in any
order of engines and languages:

```bash
not-a-bot rewrite "<text>" --from en --chain "opencode-cli:zh,google:ja,edge:en"
```

- No engine in a hop: the automatic provider chain serves it (up to `race_width` providers race).
- A named engine: that engine is preferred for the hop (see [preferred engines](#preferred-engines-and-fallback)).
- The result must end in the source language. When the last hop is not the source, a final hop back to it is appended.
- `<llm>:fix` is a repair hop. It stays in the current language (see [the repair hop](#the-repair-hop)).

Shortcuts that expand to a chain:

| Flag | Expands to |
| --- | --- |
| `--depth 1` | one machine-translation hop out through zh, then back |
| `--depth 2` | zh, ja, back |
| `--depth 3` | zh, ja, fi, back |
| `--pivot ja` | one hop out through ja, then back |
| `--preset <name>` | a named chain from the table below |

Chinese sources use en instead of zh: depth 3 runs en, ja, fi, then back to Chinese.

Precedence, first match wins: `--chain`, `--preset`, `--depth`, `--pivot`, then
`rewrite_preset` from the config (default `standard`).

## Presets

| Preset | Hops (English source) | Chain shown in output | Typical latency |
| --- | --- | --- | --- |
| `light` | One round trip: LLM to zh, LLM back to en rewriting freely, then the final repair hop (`<llm>:fix`); 3 LLM calls | `["zh","en","fix"]` | tens of seconds |
| `standard` | Two round trips: LLM to zh, LLM back to en, LLM to zh, LLM back to en, then the final repair hop; 5 LLM calls, about 1.7x the cost of `light` | `["zh","en","zh","en","fix"]` | longer than `light` |
| `strong` | The `standard` chain run best-of-5 under a scorer, keeping the lowest-scoring run that passes the [meaning check](#meaning-check); 25 LLM calls plus 1 or 2 checks, about 8.5x the cost of `light` | `["zh","en","zh","en","fix"]` (selected run) | minutes |

Every LLM hop "translates and rewrites like a person". No return hop is given
the original; only the repair hops see it. A return hop may reorder sentences
within a paragraph (before 0.4.0 it kept the argument order). No preset uses
machine translation.

For a Chinese source the outward language is en. `light` is the cheapest
preset. `standard` is the default.

`strong` works best with a scorer (`--scorer` or config `rewrite_scorer`).
Without one a built-in ranking picks for English text, and any other language
fails with `INVALID_INPUT` before running anything. When the request sets no `bestOf`, `strong`
uses 5; an explicit `--best-of` overrides it. Selection works as in
[best of N](#detector-score-best-of-n-and-target-score): no serious meaning error
first, then no missing facts, then the lowest score. The repo ships a scorer for it:

```bash
not-a-bot rewrite --from en --preset strong --scorer benches/detector/scorer-e5raid.sh < draft.md
```

`benches/detector/scorer-e5raid.sh` and `scorer-e5raid.cmd` read the text on
stdin and score it with the e5-small RAID detector
`MayZhou/e5-small-lora-ai-generated-detector`, through
`benches/detector/holdout.py --model e5raid --stdin`, in the same venv as the
desklib `scorer.sh`. `scorer-mean.sh` and `scorer-mean.cmd` average several
detectors, by default e5raid, SuperAnnotate, fakespot and desklib;
`NAB_DETECTORS="e5raid,fakespot"` picks others. A run picked by one detector
looks best to that detector and not always to the rest, so the average is the
better choice when you have the memory for it. For the lowest scores give it [two models](#several-models).

Every preset ends with an LLM minimal meaning-repair hop (`<llm>:fix`). It sees
the original and returns small JSON span edits that restore meaning lost or
changed by earlier hops: missing or altered names, numbers, dates, amounts, IDs
and code spans; flipped negations; changed qualifiers or certainty; changed
actor, cause or order; dropped or invented claims. It checks the original
paragraph by paragraph for dropped claims. It also receives the fact
check's list of missing tokens. Fact edits always apply; other edits share one
copy-back budget. It never restores a deliberately cut feeling, pledge or
pleasantry sentence and never moves wording or structure back toward the
original. A fix between hops works too, for example
`--chain "google:zh,opencode-cli:fix,opencode-cli:en,opencode-cli:fix"`.

All three presets need an LLM engine (`rewrite_llm`, default `opencode-cli`,
alternative `claude-cli`): any other `rewrite_llm` fails with `INVALID_INPUT`.
The humanize hops delete sentences that only express feelings, pledges or
pleasantries.

Upgrading from before 0.4.0: the old `light` (Google machine translation out, a
fix hop, one LLM rewrite back, a final fix hop) is removed and has no alias. The
new `light` is the old `standard` chain, and the new `standard` is the two-round-trip
chain.

The goal is lower scores on weaker detectors, with the facts right and the text
natural. On 6 unseen texts `strong` with two models took the held-out desklib
mean from 0.90 to 0.43 ([numbers](#several-models)), with no guarantee for any
text or detector. The output does not pass GPTZero: all 8 `light` rewrites of AI
drafts scanned there scored 100% AI
([benches/external-sites](../../../benches/external-sites/README.md)).
`--depth 1-3` and `--chain` build other chains by hand; machine-translation-only
depth paths have no repair hop unless a chain adds `<llm>:fix`. Any other preset
name fails with `INVALID_INPUT`, listing `light, standard, strong`.

Measured with the real binary before 0.4.0 (30 English texts x 2 samples,
desklib detector, source texts 0.999; `benches/prompt-lab`): the chain LLM out,
free LLM back, fix (`standard` before 0.4.0, `light` now) scored a mean `p_ai` of
0.364 with 0.5 texts (of 30) losing a fact token and 98% of texts free of major
meaning errors; Google out, fix, LLM back, fix (`light` before 0.4.0, removed)
0.489, 0, 97%. Machine translation changes words but keeps sentence structure,
so machine-only chains stay near the source score even with repairs; the score
drop comes from the LLM rewrite hop. In that run no chain that cost more than the
LLM-out, LLM-back, fix chain scored lower; the 0.4.0 table below tests that
again.

Measured for 0.4.0, mean P(AI) from `desklib/ai-text-detector-v1.01` (lower is
more human). corpus30 is the 30 `benches/prompt-lab` texts, hb40 is 40
AI-written workplace texts, aeslc30 is 30 human-written Enron emails. Ranges are
across repeat runs. `strong` used the e5raid scorer as its selector, so desklib
is a held-out detector for it.

| Preset | corpus30 | hb40 | aeslc30 | Relative cost |
| --- | --- | --- | --- | --- |
| `light` | ~0.54 | ~0.88 | ~0.24 | 1x |
| `standard` | 0.48-0.54 | 0.86-0.89 | 0.18-0.24 | ~1.7x |
| `strong` | 0.37-0.41 | 0.80-0.86 | 0.15-0.17 | ~8.5x |

`standard` and `light` overlap within the run-to-run range on every set.
`strong` is lower on all three, with the largest gap on corpus30 and a small one
on hb40.

Set the default in `config.toml`:

```toml
rewrite_preset = "standard"  # light, standard, strong; default: standard
rewrite_llm = "claude-cli"   # default: opencode-cli
rewrite_scorer = "benches/detector/scorer-mean.sh"  # picks the best run for strong
```

Environment: `NOT_A_BOT_REWRITE_PRESET`, `NOT_A_BOT_REWRITE_LLM`.

### Short and plain

The last hop back into the source language is told to cut hard and use plain,
everyday words: greetings, run-ups, closers, repeats and anything the reader can
work out go; every number, name, date, amount, deadline, condition, limit,
negation and required action stays. The repair hop knows the text was cut on
purpose and restores only what the reader could not work out. Runs whose scores
are within 0.01 of each other count as a tie, and the shorter one wins. English
results then go through the [`plain` rules](../cli/01-commands.md#plain).

## LLM providers and quota

Two providers run a local agent CLI. They need no API key and use the
subscription you already pay for:

| Provider | Runs | Quota | Default model |
| --- | --- | --- | --- |
| `claude-cli` | `claude -p` | your Claude subscription | haiku |
| `opencode-cli` | `opencode run` | your OpenCode quota | `opencode-go/deepseek-v4.1-flash` |

```toml
[provider.claude-cli]
model = "haiku"
bin = "claude"

[provider.opencode-cli]
model = "opencode-go/deepseek-v4.1-flash"
bin = "opencode"
```

They are slower than a web endpoint (seconds per hop) and each hop spends a
little quota. `auto` never picks them: they run only when named, in a chain hop,
a preset or `--provider`.

### Several models

`models` replaces `model` with a list. The runs of `--best-of` and `strong` take
turns: run 1 uses the first model for all its hops, run 2 the second, and so on.
Everything else uses the first. A call that fails, for example on a rate limit or an
empty quota, goes to the next model of the list, and the result says so:
`opencode-cli: <model> failed (RATE_LIMITED), served by <other>`.

```toml
[provider.opencode-cli]
models = ["opencode-go/deepseek-v4.1-flash", "<provider/another-model>"]
```

The model matters more than the mix. If one of your models scores clearly lower,
put it first and list a second one, so a rewrite can go on when the first is rate
limited.
Any model your OpenCode or Claude Code setup can reach works. Pick one with a steady
quota: a rewrite takes five to six calls, so a free tier with a tight limit stops
halfway or falls back to the second model.

`opencode run` sends its coding prompt and every tool with each call. A text edit needs
neither, and some free models refuse a request that carries tools. Add an agent without
tools to `opencode.json` and name it with `agent = "plain-text"` under
`[provider.opencode-cli]`. In our setup the input of one call fell from about 22,000 to
6,600 tokens.

```json
{
  "agent": {
    "plain-text": {
      "mode": "primary",
      "prompt": "You write and edit text. Output only the text asked for.",
      "permission": { "*": "deny" }
    }
  }
}
```

Mean P(AI), measured locally. The `standard` rows average five runs. In the best
of 5 rows three detectors pick the run and the fourth scores it:

| 30 unseen short texts | e5raid | SuperAnnotate | fakespot | desklib |
| --- | --- | --- | --- | --- |
| Source | 0.799 | 0.499 | 0.344 | 0.718 |
| `standard`, DeepSeek V4.1 Flash | 0.642 | 0.127 | 0.073 | 0.324 |
| Best of 5, DeepSeek | 0.631 | 0.111 | 0.078 | 0.278 |

A better model has to be found by testing: of nine others tried on up to 12 texts
each, the small and older ones scored worse than DeepSeek. Read the result against
the source with any model.

An older test on 6 texts, with models of similar strength from different families,
did gain from the mix. It compared 3 runs
of DeepSeek V4 Flash and 2 of gpt-oss-120b against 5 of DeepSeek, e5raid
selecting, mean P(AI) of 6 texts:

| Detector | Unseen texts, one model | two models | Tuning texts, one model | two models |
| --- | --- | --- | --- | --- |
| desklib (held out) | 0.529 | 0.429 | 0.521 | 0.517 |
| SuperAnnotate (held out) | 0.411 | 0.305 | 0.521 | 0.372 |
| fakespot (held out) | 0.033 | 0.103 | 0.080 | 0.020 |
| e5raid (selects) | 0.826 | 0.737 | 0.881 | 0.843 |

gpt-oss-120b drafts score lower and break the meaning more often: the check
flagged 16 of its 48 runs and 2 of DeepSeek's 57. Its wording is also rougher.
More runs help a little more: 4 of each (`--best-of 8`, 40 calls) gave desklib
0.374 and SuperAnnotate 0.269 on the unseen texts.

## What an LLM hop receives

- The hop instruction: translate, and rewrite the way a person would.
- The original text, for every `fix` hop only. The return hops of the presets are not given the original, rewrite freely and may reorder sentences within a paragraph; the final fix hop checks the original paragraph by paragraph for dropped claims.
- For a later LLM hop, the previous LLM hop as history.
- The protected spans, as-is. An LLM hop gets no placeholders; the prompt lists the spans to keep, and not-a-bot checks the output afterwards. A dropped span adds a `preserve: <provider> dropped <span>` warning. Machine-translation hops still mask spans.

Direct quotes are protected without a flag. A quotation of five or more words
(ten or more Chinese characters), or a shorter one that ends in sentence
punctuation next to a speech verb ("No comment," said Ana), travels as a
protected span, and its original wording is put back if a hop changed it. When
the rewrite no longer quotes it at all, `warnings` has `quote check: no longer
quoted verbatim: "..."`. Scare quotes and short quoted terms may change.

The mail below a reply ("On ... wrote:" and lines that start with `>`) is not
rewritten: no model sees it, and it comes back as it was. Quoted `>` lines
elsewhere in the text are put back as they were. A list, or lines that each start
with a label ("Sat: open till noon"), keeps one line per item; the model is told
so only when the text has such lines.

A thank-you that says who did what ("thank you to Aroha Ngata, whose planning
kept every stage on track") counts as a claim: the thanks may go, the person and
the deed stay. "We are committed to X" may not come back as "we promise X".

Name patterns instead of writing regexes: `--preserve @code` (inline and fenced
code) and `--preserve @url`. On Windows the npm `.cmd` shim runs through
cmd.exe, which strips `^` from a regex such as `` `[^`]*` `` when Python or Node
spawns not-a-bot without a shell. The named patterns avoid that.

## The repair hop

`<llm>:fix` (for example `opencode-cli:fix`, or the last hop of every preset)
leaves the text in its current language and asks the LLM for a JSON list of
small edits instead of a new text. It repairs meaning against the original: names,
places, products, numbers, dates, amounts, currencies, IDs, versions, paths, code
spans, negations, qualifiers and certainty, actor, cause and order, and dropped
or invented claims. It receives the fact check's list of missing
tokens, and it never restores a sentence the humanize hops cut for expressing
only feelings, pledges or pleasantries; a fact from a cut sentence goes into the
nearest kept sentence.

```json
[{"from": "Aloha's team", "to": "Aroha's team", "why": "name respelled"}]
```

not-a-bot applies an edit only when it is exact and small:

- `from` must appear exactly once in the current text, must not be empty, and may be at most 40 characters or 25% of the text, whichever is larger.
- `to` may be at most three times the length of `from` plus 80 characters.
- Edits that restore a missing fact (a name, number or other token the guard lists) always apply and spend no budget.
- All other edits (`kind: meaning`) share one budget: content-word overlap with the original may rise by at most 0.10 over the text after the fact edits. Many small edits together cannot copy the original back.

Each hop reports what happened to every edit:

```json
"edits": [
  {"from": "Aloha's team", "to": "Aroha's team", "why": "name respelled", "kind": "fact", "applied": true},
  {"from": "…", "to": "…", "why": "…", "kind": "meaning", "applied": false, "reason": "copies the original back"}
]
```

Skip reasons include `from not found`, `from not unique`, `no change`,
`to too long for from` and `copies the original back`.

On the benchmark corpus the repair hop cut the fact loss of the same chain without it and kept most of the rewrite.

## Fact guard

Every round trip, whatever the chain, compares the result with the source and
lists in `missingFacts` the tokens that are absent:

- code spans, URLs, paths, ticket IDs, @mentions and numbers: always. Numbers compare by digits, so `18,900` matches `18900` and `4:50pm` matches `4:50 PM`. A code such as `SAVE15` does not vouch for a separate "15%".
- capitalised names, when both texts are in Latin script: as whole words, so `Tomi` does not vouch for `Tom`. Mid-sentence names are case-sensitive. A sentence-initial name is checked case-insensitively unless it is a common sentence-starting word or also appears in lowercase in the source, so a name that doubles as such a word can slip through.

A non-empty list also adds a `fact check: missing <list>` warning. The guard
reports; it does not fix. Read it, then re-run with a repair hop or restore the
token by hand.

## Preferred engines and fallback

A named machine-translation engine in a chain is preferred, not pinned. On a
retryable error (`RATE_LIMITED`, `TIMEOUT`, `NETWORK_ERROR`,
`QUOTA_EXHAUSTED`) the hop falls back to another engine from the automatic chain,
avoiding the engines of the neighbouring hops, and adds a warning:

```
hop 2: edge failed (RATE_LIMITED), served by google
```

LLM hops never fall back: a different model would change the result, so a
failure there is returned as the error.

## Detector score, best of N and target score

LLM hops vary between runs, so a second run can read differently. A scorer lets
not-a-bot pick between runs by a detector's score, under a hard rule: a run that
keeps the meaning and every fact always beats one that does not, whatever the scores. Use it to benchmark and tune presets; a local detector loads a model on every call, which is too slow and heavy for live requests.

```bash
not-a-bot rewrite "<text>" --from en --preset standard --best-of 3 --scorer "python score.py" --format json
not-a-bot rewrite "<text>" --from en --preset strong --scorer benches/detector/scorer-e5raid.sh --format json
not-a-bot rewrite "<text>" --from en --target-score 0.4 --scorer "python score.py" --format json
```

- `--scorer "<command>"` (config `rewrite_scorer`): not-a-bot writes each result to the command's stdin and reads a score from 0 to 1 (higher = more AI-like) from the last non-empty line of stdout. The command is split into words (quotes group, backslashes stay literal) and run without a shell; programs on `PATH` resolve the same way as the CLI providers, `.cmd` shims included. Each call has the `--timeout-ms` budget, but never less than 120 s, since local detectors load a model per call.
- For several runs the command also gets `NOT_A_BOT_SCORER_BATCH`, the path of a JSON Lines file (`{"text": ...}` per line) that is deleted afterwards. A scorer that reads it prints `not-a-bot-batch <count>` and one score per line, all from one model load; the bundled scorers do. A scorer that ignores it scores the first text from stdin and is called again for each of the others.
- The runs of `--best-of` go `rewrite_parallel` at a time (config, default 5; each holds one CLI process). Selection is by run number, so finishing order does not matter.
- A scorer that fails, times out or prints something other than a number in [0, 1] adds a `scorer: run <n> (<preset>) unscored: <reason>` warning, and that run is unscored. When no run gets a score, the result is the same as without a scorer.
- `--best-of N` (1-10, default 1; default 5 for the `strong` preset) runs the planned chain N times. Selection: runs that pass the [meaning check](#meaning-check) first, then no missing facts (else the fewest), then the lowest score, with unscored runs after scored ones. The runs take the [models](#several-models) in turn, so there is more to choose from.
- Without a scorer a built-in ranking picks between the runs of an English text, and `scorer` is `"built-in"`. It counts wording copied from the source, full stops, brackets and a few word groups. Its number only ranks runs of the same text; it is no probability. For other languages several runs need a scorer, else `INVALID_INPUT`.
- `--target-score X` (0-1, needs a scorer) tries the requested chain first, with `--best-of`, then each preset of `rewrite_ladder` (default `["light", "standard"]`) not yet tried. It stops at the first rung where the best run so far scores at or below X; otherwise it returns the best run overall with a `target score not met` warning.

The response adds `score` (the selected run's score, `null` without a usable
scorer), `scorer` (program name, no arguments) and, when more than one run
happened, `candidates`: one `{presetOrChain, score, missingFacts, rejected}` per
run, `missingFacts` as a count and `rejected` as below. Only the selected run's text and hops are returned.

```toml
rewrite_scorer = "python score.py"
rewrite_ladder = ["light", "standard"]
```

A score is a measurement from one detector on one text. Report it with the
detector's name; another detector can disagree, and a low score is no claim that
the text is undetectable.

### Meaning check

When `--best-of` or `--target-score` has runs to choose from, the LLM of the run's
last LLM hop compares the best one with the source and lists contradictions,
dropped conditions and invented claims. A serious finding rejects the run and the
next best is checked, until one passes. Findings must quote words that are in the
texts; the rest are ignored. Each check is one LLM call, 1.4 per text on average
with two models.

- `rejected` on a candidate: the reasons, `[]` when it passed, `null` when it was not checked.
- `meaning check: run <n> (<preset>) not checked: <reason>`: the check failed; a run that passed is preferred to this one.
- `meaning check: every run was rejected; returning run <n>, the safest: <reasons>`: read the text before you use it.
- A chain without an LLM hop has no check.

The check is an LLM's reading and can miss an error or reject a sound run. Read the result against the source when it matters.

## When to use which

| Situation | Choose |
| --- | --- |
| Humanise AI-sounding prose | `--preset standard` (default) |
| Cheapest rewrite, 3 LLM calls | `--preset light` |
| Lowest detector score, and you can run a scorer | `--preset strong --scorer benches/detector/scorer-e5raid.sh` (best of 5; list two `models`) |
| Machine translation only, no LLM | `--depth 1-3`; the score stays near the source and fact loss rises with depth |
| Text with code or URLs | add `--preserve @code --preserve @url` to any preset |
| Legal text, contracts, numbers someone will check | do not round-trip |

Read `missingFacts` and `warnings` after every run, and report them.

## Navigation

- ← [Round trip overview](OVERVIEW.md)
- → [Choosing the pivot and depth](01-pivot-choice.md)
- ↑ [Documentation index](../README.md)
