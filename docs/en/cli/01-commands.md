**English** · [简体中文](../../zh-cn/cli/01-commands.md)

# CLI — Command reference

[← Domain overview](OVERVIEW.md) · [Documentation index](../README.md)

## `translate`

```bash
not-a-bot translate "Hello world" -t zh
not-a-bot translate -t zh --json '{"text":"Hello","sourceLang":"en"}'
echo "Hello" | not-a-bot translate -t ja
```

| Flag | Default | Meaning |
| --- | --- | --- |
| `TEXT` | stdin | Text to translate |
| `-t, --to` | required | Target language code |
| `-s, --from` | `auto` | Source language or `auto` |
| `-p, --provider` | `auto` | Pin one provider, or walk the chain |
| `--fallback` | empty | Comma-separated providers tried first; with `--provider`, tried after it |
| `--preserve` | empty | Regex for spans to keep verbatim; repeatable |
| `--timeout-ms` | config | Per-request budget in milliseconds |
| `--request-id` | generated | Correlation id, echoed and used for cooldowns |
| `--json` | — | Full request object; replaces the flags above |

Semantics worth knowing:

- `--provider deepl --fallback google,edge` tries DeepL, then Google, then Edge. A pinned provider that cannot serve the request (no auto-detection, unsupported pair) hands over to the fallback list instead of failing.
- `--fallback google,edge` without `--provider` puts those two at the front of the chain, in the order written, before the configured chain.
- `--preserve` runs before the chain. A restore failure counts as a failed attempt and moves to the next provider.
- `--from auto` requires the provider to support detection. Providers with `autoDetect: false` are skipped; pinning one returns `AUTO_DETECT_UNSUPPORTED`.

## `rewrite`

```bash
not-a-bot rewrite "In today's fast-paced landscape, …" --from en --format json
not-a-bot rewrite --from en --pivot ja < draft.md
not-a-bot rewrite "…" --from en --preset standard --preserve @code
not-a-bot rewrite "…" --from en --chain "opencode-cli:zh,edge:en,opencode-cli:fix"
```

| Flag | Default | Meaning |
| --- | --- | --- |
| `TEXT` | stdin | Text to round-trip |
| `-s, --from` | `auto` | Source language |
| `--pivot` | `auto` | Bridge language |
| `--chain` | — | Hops `[engine:]lang`, comma-separated; a final hop back to the source is appended when missing; `<llm>:fix` repairs meaning against the original with small span edits |
| `--preset` | config `rewrite_preset` (`standard`) | `light` (LLM out, free LLM back, fix; 3 LLM calls), `standard` (two such round trips, then fix; 5 calls), `strong` (the `standard` chain best-of-5 by a scorer with a meaning check, about 27 calls; without a scorer a built-in ranking picks, English only); every preset ends with a fix hop and needs an LLM `rewrite_llm`, else `INVALID_INPUT` |
| `--scorer` | config `rewrite_scorer` | Detector command: text on stdin, score 0-1 (higher = more AI-like) on the last stdout line. The repo ships `benches/detector/scorer-mean.sh` (four detectors) and `scorer-e5raid.sh` (`.cmd` on Windows) |
| `--best-of` | 1 (5 for `strong`) | Run the chain N times (1-10) and keep the lowest-scoring run that passes the meaning check and keeps the facts; without a scorer a built-in ranking picks, English only |
| `--plain` | config `rewrite_plain` (`default`) | [Plain-English rules](#plain) for an English result: names, `default`, `all` or `none` |
| `--depth` | — | 1-3 machine-translation hops through zh, ja, fi (Chinese sources: en, ja, fi) |
| `-p, --provider` | `auto` | Pin one provider for both hops |
| `--fallback` | empty | Providers tried after the pinned one |
| `--preserve` | empty | Regex spans kept verbatim, or the named patterns `@code` and `@url`; repeatable |
| `--timeout-ms` | config | Per-hop budget |
| `--request-id` | generated | Correlation id |
| `--json` | — | Full `RewriteRequest`; replaces the other flags |

Hop selection, first match wins: `--chain`, `--preset`, `--depth`, `--pivot`,
then `rewrite_preset` from the config (default `standard`). `claude-cli` and `opencode-cli` run only when a hop, a preset or
`--provider` names them. The response carries `chain`, `hops`, `missingFacts`
and `warnings`; read `missingFacts` after every run. Chains, presets and the
repair hop: [rewrite/02-chains-presets-and-llm.md](../rewrite/02-chains-presets-and-llm.md).

The result is always in the source language. `pivot: auto` uses Chinese for
non-Chinese input and English for Chinese input; `--pivot ja` is the documented
alternative for technical English. See
[rewrite/01-pivot-choice.md](../rewrite/01-pivot-choice.md).

A pivot equal to the source language is replaced with the other half of the
pair, so `--from en --pivot en` becomes `en -> zh -> en` instead of a no-op.

## `plain`

```bash
nab plain "We utilized three servers on 1 May." --format text   # We used 3 servers on May 1.
nab plain --rules default,marks < draft.md
```

Fixed plain-English replacements: no network, no model. The same rules run on every English `rewrite` result, after the facts and quotes are checked; `rewrite --plain` or config `rewrite_plain` picks them. Text that is not English comes back unchanged.

| Rule | Default | Does |
| --- | --- | --- |
| `cliches` | on | Cuts "It is worth noting that", "In conclusion," and similar |
| `dashes` | on | Em dash to comma, colon, or brackets around an aside before "and" |
| `dates` | on | "1 January" to "January 1" |
| `numbers` | on | "three" to "3" |
| `contractions` | on | "$90's a lot" to "$90 is a lot", "3.2'll" to "3.2 will", "the fridge's unplugged" to "the fridge is unplugged" |
| `joins` | on | Runs clauses together: "it opens at 9; call Dana. It's free, and warm" to "it opens at 9, call Dana, it's free and warm". A sentence that opens with "if", "when", "on" or "before" goes on after "and". A clause after a condition ("if", "until"), a sentence whose first word may be a name, and a list with semicolons stay |
| `expand` | on | "it's" to "it is", "don't" to "do not", "we'll" to "we will" |
| `times` | on | "9:00 p.m." to "9pm" |
| `days` | on | "Monday" to "Mon" |
| `splices` | off | Two sentences glued by a comma get a semicolon: "it opens at 9, call Dana" to "it opens at 9; call Dana" |
| `words` | on | "obtain assistance" to "get help" |
| `stops` | on | Texts of up to 150 words: no full stop at the end of a paragraph or list item |
| `marks` | off | Curly quotes to straight ones; bold marks and separator lines out |
| `repeats` | off | Drops a line that repeats an earlier one word for word |
| `count` | off | "Run 1, Run 2 and Run 3" to "3 Run" |
| `commas` | off | "2,400" to "2400" |
| `plus` | on | "and" to "+", once in each clause; helps on e5raid and desklib, a little worse on rasbt |

`--rules` and `--plain` take rule names, `default`, `all` or `none`. Direct quotes, code, URLs, paths, IDs, names, headings, legal terms and `--preserve` spans are never changed. Output: `{"text": "...", "changed": true, "rules": ["cliches", ...]}`.

## `lint`

```bash
not-a-bot lint draft.md
not-a-bot lint draft.md --source original.md --format json
cat draft.md | not-a-bot lint - --source original.md --strict
```

Offline check for AI tells and dropped facts: no network, no model, no config or credentials. Hits are prompts to look, so the exit code is `0` unless `--strict` is set.

| Flag | Default | Meaning |
| --- | --- | --- |
| `DRAFT` | required | Draft file, or `-` for stdin |
| `--source FILE` | — | Original text; adds the fact diff |
| `--strict` | off | Exit `1` when `dirty` is true: any `missingFromDraft` entry, any tell that is not weak, or a cluster of weak tells (CI, pre-commit) |

Tells carry a `kind`: `vocab` (word with its plain replacement), a phrase family (`deep saying`, `run-up`, `arguing with no one`, `dramatic closer`, `about the document`, `chatbot residue`, `meta wrapper`, `knowledge-limit`), `staged-contrast`, `us-spelling`, `bold-label-bullet`, `horizontal-rule`, `repeated-openings` (line 0), `punctuation` (em dash, spaced en dash, spaced `--`, curly double quotes) , `fragment-question`, `significance clause`, `metaphor`, `defensive caveat`, for Chinese also `landscape opener`, `filler`, `closer`, `scaffold`, `nominalised verb`, `four-character run`, and, with `--source`, `introduced-script`.

A tell with `"weak": true` (`(weak alone)` in text format) is a pattern people write too, such as "load-bearing", "should not be confused with" or 不是…而是. It is always shown; `--strict` fails on weak tells only when there are two or more and at least one per 150 words. In Chinese text each character counts as a word, and the long dash and curly quotes are standard punctuation (weak and unflagged).

False positives on text written by people: on the human answers of [HC3](https://huggingface.co/datasets/Hello-SimpleAI/HC3) the rules for fragment questions, split contrasts, significance clauses, metaphors and caveats hit 0 of 750 English texts. All English rules together hit 29%, mostly US spelling (20%) and dashes (7%), and 45% of the ChatGPT answers. In Chinese, 12% of 945 human answers have a hit and 3% fail `--strict`, against 24% and 8% of 1050 ChatGPT answers; four-character runs are more common in the human ones (3.6% against 0.5%), which is why they are weak. These are web answers from 2023, so rates on other genres will differ.

The fact diff compares code spans, URLs, paths, ticket IDs, `@mentions`, numbers and names: `missingFromDraft` holds `kind:value` tokens in the source but not the draft, `newInDraft` the reverse (names are not reported as new). A direct quotation whose wording changed appears as `quote:<original>` in `missingFromDraft` and `quote:<new>` in `newInDraft`. A number written as a word (`3` to `three`) counts as missing.

`--format json` (the global default) prints `LintResponse`:

```json
{"tells":[{"kind":"vocab","line":1,"match":"delve","hint":"look at / dig into"}],"missingFromDraft":["number:5"],"newInDraft":[],"dirty":true}
```

`--format text` prints the lines of the humanizer `lint.py`: `N: kind: detail` per tell, then `missing-from-draft:` and `new-in-draft:` lines, a `-- source ...` summary (word recall, length ratio) and a `-- N words, ... N hits` footer. A missing draft or source file returns `INVALID_INPUT` (exit `1`).

## `batch`

```bash
not-a-bot batch --file jobs.ndjson --parallel 4
cat jobs.ndjson | not-a-bot batch --parallel 8
cat texts.ndjson | not-a-bot batch --kind rewrite --from en --preset standard --preserve @code --parallel 6
cat drafts.ndjson | not-a-bot batch --kind lint
```

`--kind` picks the request type per line: `translate` (default, one `TranslateRequest`), `rewrite` (one `RewriteRequest`) or `lint` (`{"text": "...", "source": "..."}`, `source` optional; offline, and each item is linted on its own so no tell spans two items). A line may carry an `id` of any JSON type; it is echoed back. `--to`, `--from`, `--preset`, `--pivot`, `--chain`, `--depth`, `--provider`, `--fallback`, `--preserve` and `--timeout-ms` set defaults for `translate` and `rewrite` lines; fields on a line replace them. `--parallel` bounds concurrent requests (`lint` is offline and ignores it).

Output is one object per line, sorted back into input order even though execution is concurrent. `index` is the 0-based input line number (blank lines count):

```json
{"index":0,"id":"a","ok":true,"result":{…}}
{"index":1,"id":"b","ok":false,"error":{"code":"RATE_LIMITED",…}}
```

A line that is not valid JSON, is not an object or has an unknown field yields an `INVALID_INPUT` error object for that line; the batch continues and exits `0`. Input with no lines exits `1`.

## `providers`

```bash
not-a-bot providers --format json
not-a-bot providers --format text
```

JSON form is `{providers: ProviderInfo[]}`. Text form is `name<TAB>status`, useful in a shell.

## `languages`

```bash
not-a-bot languages                       # every canonical code
not-a-bot languages --provider google     # that provider's advertised set
```

`*` in a provider's advertised set means it accepts any canonical code. An unknown name returns `PROVIDER_NOT_FOUND`; an implemented but unconfigured one returns `PROVIDER_NOT_CONFIGURED`.

## `keys`

```bash
not-a-bot keys                    # cooldown and failure state for configured providers
not-a-bot keys deepl              # one provider
not-a-bot keys --reset            # clear cooldown state for configured providers
```

## `health`

```bash
not-a-bot health --format json
```

Probes each registered provider with its real endpoint. Returns `{healthy, providers: HealthRecord[]}` and exits non-zero when a configured provider is unhealthy.

## `schema`, `manifest`, `init`, `completions`

```bash
not-a-bot schema      > schema.json
not-a-bot manifest    > manifest.json
not-a-bot init --path ~/.config/not-a-bot/config.toml
not-a-bot completions bash
```

`schema` emits draft 2020-12 definitions for `TranslateRequest`, `TranslateResponse`, `ErrorResponse`, `ProviderInfo`, `HealthRecord`, `AttemptRecord`, `RewriteRequest`, `RewriteResponse` and `LintResponse`.

`manifest` emits `{interface: "cli", commands: [{name, command, description, inputSchema?}], skill, install}`, so an agent can discover the operations without parsing `--help`.

## Navigation

- ← [CLI overview](OVERVIEW.md)
- → [Config files](02-config-files.md)
