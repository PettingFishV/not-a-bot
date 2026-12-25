# CLI reference for the not-a-bot skill

`nab` is the short name of `not-a-bot`; both behave the same. Every answer is JSON with a `text` field and a typed error unless `--format text` is given. Confirm the binary once with `nab --version` (missing: `npm install -g not-a-bot-cli`, or `cargo install --git https://github.com/PettingFishV/not-a-bot`).

## Operations

| The user wants | Run |
| --- | --- |
| A draft audited against its source, offline | `nab lint draft.txt --source source.txt --format text` |
| Plain English by fixed rules, offline | `nab plain draft-text --format text`, or the draft on stdin |
| Text in another language | `nab translate "<text>" -t <lang> --preserve @code --format json` |
| The same language, rewritten by a round trip | `nab rewrite "<text>" --from <lang> --preset standard --preserve @code --format json` |
| The same, lighter and cheaper | `nab rewrite "<text>" --from <lang> --preset light --format json` |
| Many strings | `nab batch --file jobs.ndjson --format json` (`--kind rewrite` or `--kind lint` for many rewrites or lints, `--parallel N`, optional `id` per line) |
| What can serve a language pair | `nab providers --format json` |
| Whether anything is broken | `nab health --format json` |

Translate into language L: `translate -t L`. Translate and humanise: `translate -t L` first, then humanise the result by the method in `SKILL.md` or with `rewrite --from L`. `rewrite` returns text in the language it started from.

## `nab lint`

`nab lint <DRAFT|-> [--source FILE] [--format text|json] [--strict]`. `-` reads the draft from stdin. Output is JSON (`tells`, `missingFromDraft`, `newInDraft`) by default; `--format text` prints one hit per line. No network and no model.

- Without `--source`: lists word, phrase, structure, spelling and punctuation tells with their line numbers.
- With `--source`: also lists fact tokens (code spans, URLs, paths, ticket IDs, mentions, versions, numbers, names) and direct quotes whose wording changed (`quote:`). `missing-from-draft` are tokens the draft lost; `new-in-draft` are tokens it gained. Confirm each by meaning: a number written as a word shows as missing.
- `--strict` exits non-zero when `dirty` is true: any dropped fact, any tell that is not weak, or a cluster of weak ones (two or more, at least one per 150 words), for scripts and CI.
- `weak: true` (text format: `(weak alone)`) marks a pattern people also write. One of them is no reason to edit.
- Chinese text has its own rules, and each character counts as a word.
- Hits are prompts to look, not errors. Spelling hits matter only when the register is `uk` or `nz` (US spellings) or `us`.

## `nab plain`

`nab plain [TEXT] [--rules LIST] [--preserve REGEX]` swaps long words for short ones, number words for digits and dates to month first, and cuts stock openers and em dashes. No network and no model. Quotes, code, URLs, names, headings and legal terms stay as written. `--rules` takes names, `default` or `all`; `rewrite` runs the defaults by itself (`--plain none` turns them off).

## `nab rewrite`

A round trip through another language that rewrites the sentences on the way. The result also returns `chain`, `hops`, `missingFacts` and `warnings`.

| Goal | Preset | Cost |
| --- | --- | --- |
| Humanise AI-sounding prose (default) | `--preset standard` | Two round trips (LLM out, free LLM back, twice), then a meaning-repair hop; 5 LLM calls on the user's Claude or OpenCode subscription |
| Lighter, cheaper rewrite | `--preset light` | One round trip, then the repair hop; 3 LLM calls, about 0.6x the cost of `standard` |
| Lowest detector score, on request only | `--preset strong --scorer benches/detector/scorer-e5raid.sh` | `standard` run 5 times, keeping the lowest-scoring run that passes a meaning check and keeps the facts; about 5x the cost of `standard`; without `--scorer` a built-in ranking picks (English only) |

Every preset needs an LLM `rewrite_llm` (default `opencode-cli`, alternative `claude-cli`), else `INVALID_INPUT`; `claude-cli` and `opencode-cli` run the local CLI, need no API key and never join the automatic chain. Every preset ends with a fix hop: an LLM that sees the original and returns small span edits restoring lost or changed meaning (names, numbers, dates, amounts, IDs, code, negations, qualifiers, actor, cause, dropped or invented claims) and never restores deliberately cut feeling, pledge or pleasantry sentences. Mean desklib P(AI) on 30 AI-style workplace texts, by preset: `light` about 0.54, `standard` 0.48-0.54, `strong` 0.37-0.41. `strong` works best with two model families under `models` in `[provider.opencode-cli]`: on 6 unseen texts its held-out desklib mean was 0.43, against 0.53 with one model and 0.90 for the sources. The wording is rougher, so use it only when the user asks for the lowest score, and read the result against the source. Machine translation keeps sentence structure, so machine-only chains (`--depth`, `--pivot`) stay near the source score. The output does not pass GPTZero (every scanned rewrite of an AI draft scored 100% AI); say so when the user asks for that.

The round trip keeps the source's register: casual or dictated text stays lowercase, unpunctuated, hedged and self-correcting; formal text stays formal; technical text stays technical. The source is classed from cheap signals and every LLM hop and the fix hop are told the class. After the last fix hop, casual sources get their casing and full-stop habits back, typographic dashes and quotes the source lacks become ASCII, and a drift guard replaces any sentence (or paragraph) whose negations, limits, quantifiers, hedges, conditions, question marks, length or facts disagree with the original by the original text, with a `drift:` warning. Read those warnings: a kept original sentence is unrewritten, not wrong.

Other options: `--depth 1-3` (machine translation only, no repair hop; a third hop loses more facts than it gains), `--chain "<[engine:]lang,...>"`, `--pivot <lang>` (default: Chinese for non-Chinese text, English for Chinese text; `--pivot ja` keeps more grammar, better for precise technical English). First match wins in the order preset, depth, chain, pivot.

Scoring is for tuning presets, not live requests, because a local detector loads a model on every call. Pass `--scorer "<command>"` (text on stdin, a 0-1 score on the last stdout line, higher = more AI-like), `--best-of 1-10`, `--target-score 0-1` or `--preset strong` only when the user asks for a scored run, and report the score with the detector's name. `benches/detector/` has them; use `scorer-e5raid.sh`. `scorer-tropa.sh` also works (1.6 GB model), but in a 6-text comparison its picks scored higher on desklib (0.72 against 0.55, same facts lost), and it is fine-tuned from desklib, so desklib cannot check it independently.

### Skill pass or round trip

They pull in different directions, so pick by goal and do not chain them.

| 30 workplace texts, Sonnet through `claude-cli`, one run each, blind Sonnet judge | desklib P(AI) | lost fact tokens | texts with a major meaning error | natural (1-5) | sendable unedited | seconds |
|---|---|---|---|---|---|---|
| Skill pass, no round trip | 0.88 | 0 | 0 | 4.27 | 22 | 8 |
| `--preset light` | 0.31 | 6 | 0 | 3.50 | 12 | 26 |
| `--preset standard` | 0.27 | 5 | 0 | 3.27 | 5 | 59 |

The skill pass reads best and keeps the meaning. The round trip buys a lower detector score and pays for it in naturalness and small meaning shifts. A skill pass after `light` took the score back to 0.89. Seconds follow the service's load that day. The skill row was measured earlier, on the same texts and scoring.

### After a round trip

1. Report every `missingFacts` and `warnings` entry (`fact check:`, `meaning check:`, `preserve:`, engine fallback) to the user. If `missingFacts` is not empty, restore the token by hand (a fact the fix hop could not restore is reported, never silently fixed).
2. Re-run `nab lint --source` against the original source and check the structural tells in `patterns.md` again; machine-translation hops can bring staged contrasts back.
3. Never round-trip legal text, contracts, API reference, configuration, error messages, or numbers and names the reader will check line by line. The fact guard lists what went missing; it does not make such text safe, and it checks names only in Latin-script text.

### Wording versus content

The machine-translation chains (`--depth`, `--pivot`) rewrite wording and keep the sentences, so a stock opener, a hedge or a "not just X but Y" scaffold survives them in every language. The LLM presets rebuild the sentences. When the user wants that filler gone, prefer an LLM preset; with a machine-translation preset, delete those clauses yourself first, run the tool on the rest, and say which sentences you removed. Presenting an edited text as a straight translation hides a decision the user did not see.

## Protecting what must not change

Code, identifiers, paths, URLs and version strings go through `--preserve`. Use the named patterns `@code` (inline and fenced code) and `@url`; on Windows a regex such as `` `[^`]*` `` loses its `^` when a program spawns the npm `.cmd` shim without a shell. Add a regex for anything else:

```bash
nab translate "Run \`make test\` before pushing to v2.4.0." -t zh \
  --preserve @code --preserve 'v[0-9]+\.[0-9]+\.[0-9]+' --format json
```

Do not pre-split text unless it exceeds the provider limit shown by `nab providers`. Add `--verbose` only when debugging a failure. Typing a translation yourself loses provider fallback and the audit trail; deleting filler the user asked you to remove is editing, and allowed.

## Errors

Every failure carries `code`, `retryable`, `retryAfterSecs`, `suggestedAction`. Retry only when `retryable` is `true`.

| Code | Do |
| --- | --- |
| `RATE_LIMITED` | Wait `retryAfterSecs`, retry once |
| `QUOTA_EXHAUSTED` | Switch key or wait; tell the user |
| `NETWORK_ERROR`, `TIMEOUT` | Retry with backoff, or raise `--timeout-ms` |
| `CHAIN_EXHAUSTED` | Run `nab health --format json`, report which providers failed |
| `PROVIDER_NOT_CONFIGURED` | Name the missing credential; do not retry |
| `PROVIDER_NOT_FOUND` | Fix the provider name; check `nab providers` |
| `LANGUAGE_PAIR_NOT_SUPPORTED` | Change provider or target; do not retry |
| `AUTO_DETECT_UNSUPPORTED` | Pass `--from <code>` |
| `INVALID_INPUT` | Fix the request; do not retry |

## Rationalizations to reject

| Thought | Reality |
| --- | --- |
| "I'll paraphrase to remove the AI tone" | Deleting filler before translating is editing; inventing the translation is not. |
| "Rewrite will remove the AI opener" | Machine-translation presets keep the sentences. Use `--preset standard`, or delete the opener and say so. |
| "`missingFacts` is empty, so the text is safe" | It is a heuristic. For numbers and names the reader will check, do not round-trip. |
| "The text now passes AI detectors" | A score is one detector's measurement of one text. Report it per detector, say the text reads more like a person wrote it, and stop there. Rewrites of AI drafts scored 100% AI on GPTZero. |
| "Lint is clean, so the facts are fine" | Lint sees tokens, not meaning. Audit each fact by hand first. |

Full CLI, provider and error documentation: https://github.com/PettingFishV/not-a-bot

## Readability (Hemingway Editor)

Advisory: a flag asks for a second look, and no grade is a pass condition. On 30 workplace texts (one Sonnet rewrite each, one blind Sonnet judge, one run, 6 texts per genre), forcing grade <= 8 took naturalness from 4.27 to 3.97 of 5 and texts sendable unedited from 22 to 15; fixing only the very hard sentences gave 3.93 and 16. The desklib score did not improve (0.878, then 0.889 and 0.891). Marketing blurbs and LinkedIn posts took the loss (9 of 12 sendable, then 2 and 3); docs, email and Slack updates barely moved. The AI writing issues were not part of that measurement.

`scripts/hemingway.mjs` (Node 18+) gives the hemingwayapp.com reading from the site's own code: grade, words, sentences, paragraphs, hard and very hard sentences, weakeners with subtype (adverb, passive, qualifier, intensifier, weak-verb, filler, hidden-action, negative), words with simpler alternatives, and writing issues with Hemingway's reason, category and suggested rewrite.

| Run | What it does |
| --- | --- |
| `node scripts/hemingway.mjs draft.txt --format text` | Default `--path hybrid`: client-side results from Hemingway's JS bundle run in Node, writing issues from its API through an Orca browser tab |
| `... --path direct` | Client-side results only; offline once the bundle is cached; no Orca needed |
| `... --path browser` | Scrapes the editor page in an Orca tab, then the writing issues; for calibration or when the direct path breaks |
| `... --max-grade 8 --strict` | Adds `pass` (grade <= 8 and no very hard sentence); `--strict` exits 1 when it fails |
| `... --keep-tab`, then `--close-tab` | Reuse one browser tab across fix-and-re-run loops; close it at the end |
| `... --raw` | Skip the markup clean-up. By default Markdown and Slack markup (code fences, link targets, images, emphasis, bullets, headings, `<@U...>` mentions, which become "Sam", `:emoji:`) is stripped first; flag offsets refer to the cleaned text |
| `scripts/hemingway-check.sh` | Direct path against the confirmed results in `tests/fixtures/readability/*.expected.json`; a failure after a Hemingway deploy means their analysis changed |
| `scripts/hemingway-compare.mjs a.json b.json` | Same counts and same flagged spans? Exit 0 when they match |

`paths` in the result names what ran (`client`: `direct` or `browser`; `writingIssues`: `browser-api` or null). The hybrid path falls back to the browser scrape when the bundle no longer loads (`fallbackReason` says why). The bundle is cached in `~/.cache/not-a-bot/hemingway` and re-checked every 12 hours (`--refresh` forces it). Offline, a stale cache is still used and `bundleWarning` says so. `NAB_HEMINGWAY_BUNDLE_SITE` points the bundle download elsewhere, for testing the fallback.

Writing issues come from an AI model on Hemingway's server: they take about 10-20 s for a short draft and about 70 s for 60 paragraphs (one request per paragraph, 8 at a time). The same text gives a different set on each run, so treat each one as a review prompt and expect the count to move. Each request needs a Cloudflare Turnstile token that only a browser can get, so they need Orca's built-in browser.

Exit codes: `0` ok, `1` `--strict` failed, `2` usage error, `3` no client-side result, `4` client results but the writing-issue check failed (`writingIssuesError`).
