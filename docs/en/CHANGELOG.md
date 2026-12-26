# Changelog

Documentation history. Application changes are recorded here as well while the project is pre-1.0.

## 0.7.10 — 2026-12-27

A fault-fix release. It does not lower the scores: plain prose stays the same within noise, and lists score a little worse because they now stay lists.

### Changed

- On 30 new short texts, two `standard` runs each with DeepSeek V4.1 Flash, this version scores 0.582, 0.168, 0.023, 0.292 on e5raid, SuperAnnotate, fakespot and desklib (0.7.9: 0.567, 0.160, 0.020, 0.268; source: 0.830, 0.524, 0.322, 0.602). Lower is better. This is a check for harm, not a blind test: the texts had been read to find some of the faults below.
- Keeping a list a list costs score. On the 10 formatted texts of that set desklib went up by 0.067 ± 0.023 and the mean of the four detectors by 0.033 ± 0.014 against 0.7.9. On the 20 prose texts the mean moved by 0.002 ± 0.002, and prompts for plain prose are unchanged.

### Fixed

- The mail quoted below a reply ("On ... wrote:" and the `>` lines) no longer goes to a model and comes back as it was. `>` lines elsewhere are put back as they were.
- A list, or lines that each start with a label, keeps one line per item. 0.7.9 folded about half of them into a paragraph.
- The break after a clock time stays (as a full stop or a comma) when the source starts a new sentence with a weekday there, so the hours of one day no longer run into the next.
- A number word or an adverb that opens a sentence ("Forty", "Afterward") is no longer taken for a name, so it does not come back with a capital in the middle of a sentence.

## 0.7.9 — 2026-12-27

A fault-fix release. The scores are the same as in 0.7.8, within noise.

### Changed

- `plus` ("and" to "+") stays on by default. On 30 new short texts, leaving it out made e5raid 0.022 ± 0.009 and desklib 0.033 ± 0.009 higher (worse). It reads a little worse on rasbt, a detector used only for reporting. `--rules` or `rewrite_plain` picks a set without it.
- On the same texts, two `standard` runs each with DeepSeek V4.1 Flash, this version scores 0.506, 0.110, 0.050, 0.180 on e5raid, SuperAnnotate, fakespot and desklib (0.7.8 on the same model answers: 0.508, 0.111, 0.050, 0.179; source: 0.807, 0.515, 0.219, 0.572). Lower is better. This is a check for harm, not a new blind test: the texts had already been read to find the faults fixed below.
- `cookie` goes to 0.18.3, which fixes a medium security advisory.
- The lock file takes the patch and minor updates of the dependencies.
- The release waits until npm serves all five platform packages before it publishes the main one.

### Fixed

- After an order not to do something ("Do not run"), a request that follows is no longer tied to it with "+" or "and", and ", and" no longer becomes ", +".
- A title the source always gives ("Ms.", "Dr") comes back when the rewrite drops it.
- A comma between a subject and its verb goes when the source has none.
- A sentence about "something to look forward to" is no longer taken for a pleasantry, so the drift guard does not put the original sentence back next to its reworded copy.
- A changed role in front of a name ("manager" for "plumber") counts as a fact, so its repair always applies.
- When the rewrite runs the whole message into the "Subject:" line, the subject of the source comes back, with the message below it.
- "Any air that's left" becomes "that is left", not "that has left".
- A space before a closing quote goes, and a cut in the `fix` hop no longer leaves two spaces.

## 0.7.8 — 2026-12-27

### Added

- Three new `plain` rules, on by default: `expand` writes short forms out ("it's" to "it is"), `times` shortens clock times ("9:00 p.m." to "9pm") and `days` shortens weekdays ("Monday" to "Mon").
- Thirty new unseen short texts, two `standard` runs each with DeepSeek V4.1 Flash, scored 0.517, 0.108, 0.044, 0.170 on e5raid, SuperAnnotate, fakespot and desklib (0.7.7 on the same model answers: 0.607, 0.100, 0.059, 0.221; source: 0.808, 0.473, 0.175, 0.553). Lower is better. SuperAnnotate did not move beyond noise. The gain comes from the `plain` rules, not from the model.

### Changed

- `plus` ("and" to "+") is on by default and changes one "and" in each clause.
- `joins` goes further: a sentence that opens with "if", "when", "on" or "before" goes on after "and", and other plain sentence starts go on after a comma. A sentence whose first word may be a name stays apart.
- These rules trade polish for lower scores. `--plain` or `rewrite_plain` with a list of rule names picks fewer of them.

### Fixed

- In a text that compares "Response A" and "Response B", "It checks the lifts, while Response A ..." no longer has its "It" replaced by the wrong side.
- An aside between two dashes in front of "and" goes into brackets. With commas, the verb after it seemed to belong to the aside.
- More words lose a leftover sentence capital in mid-sentence ("then Choose", "by hand, Refit the wheel").
- "Library'll" becomes "Library will".

## 0.7.7 — 2026-12-26

### Added

- A new `plain` rule, `joins`, runs sentences together the way people type them: a semicolon becomes a comma, ". It" and other pronoun starts go on after a comma, and the comma before "and", "but", "so" or "or" goes. Conditions, lists that need their semicolons, abbreviations, quotes and code stay as they are, and so do commas that say how far an "or" or an "if" reaches. It is on by default.
- Thirty new unseen short texts, two `standard` runs each with DeepSeek V4.1 Flash, scored 0.559, 0.135, 0.033, 0.235 on e5raid, SuperAnnotate, fakespot and desklib (0.7.6 on the same model answers: 0.616, 0.178, 0.063, 0.263; source: 0.785, 0.425, 0.212, 0.514). Lower is better. The gain comes from the changed `plain` rules, not from the model.

### Changed

- The `splices` rule, which put semicolons in, is off by default. `--rules splices` or `rewrite_plain` turns it back on.

### Fixed

- A sign-off at the end of a line of text ("... by Friday. Thanks, Leo.") gets its name back when the rewrite drops it.
- Stray backslashes such as `\$45` go when the original has none.
- More words lose a leftover sentence capital after a comma or semicolon ("sticks, Despite").

## 0.7.6 — 2026-12-26

### Added

- `agent` under `[provider.opencode-cli]` names the OpenCode agent the calls run as. An agent without tools makes a call much smaller and works with models that refuse tools ([several models](rewrite/02-chains-presets-and-llm.md#several-models)).
- Longer texts were measured too. On eight of them, one `standard` run each, mean P(AI) for e5raid, SuperAnnotate, fakespot and desklib was 0.531, 0.079, 0.006, 0.042 with DeepSeek V4.1 Flash, version 0.7.5 (source: 0.675, 0.451, 0.607, 0.616).
- Thirty new unseen short texts, two `standard` runs each with DeepSeek V4.1 Flash, scored 0.656, 0.150, 0.058, 0.333 on the same four detectors (0.7.5: 0.659, 0.146, 0.061, 0.344; source: 0.814, 0.526, 0.291, 0.715). That is level with 0.7.5: this release fixes facts and does not lower scores.

### Changed

- A call that fails, for example on a rate limit or an empty quota, goes to the next model in `models` in every preset. Before, only a run of a best-of got a second model. The result carries a warning such as `opencode-cli: <model> failed (RATE_LIMITED), served by <other>`.
- The docs no longer suggest a free model first in `models`: tight limits stop a rewrite halfway. The Agnes 3.0 Flash numbers under 0.7.5 come from such a model and are no guide to the default one.
- The release builds both macOS binaries on an Intel runner, so it no longer waits for a free arm64 one.

### Fixed

- "after 3 pm" shortened to "after 3" gets its "pm" back.
- The fix hop can repair a number that also sits inside a longer one ("from 9 to 4" beside "14 lanes"). Before, the repair was skipped as ambiguous.
- The fix hop can swap a phrase with a made-up number ("a two-minute chat") for up to six words of the original. Before, more than two words could be refused as copying the original back.
- One malformed edit in the fix hop's answer no longer throws away the others.
- "ext. 4417" is no longer read as two sentences, which could leave a stray number behind.
- The drift guard no longer repeats two kinds of duty the rewrite already has: "but bring your own shoes" for "you will need to bring", and "paddle with an adult" for "must share a kayak with an adult". It also leaves out a lead-in such as "Please keep in mind a few policy details".
- The fix hop is told to keep a number's unit and starting point ("8 hours from issue") and to take out a judgement the original does not give ("it actually works").

## 0.7.5 — 2026-12-26

### Added

- The docs show how to put a better rewriting model first in `models` ([several models](rewrite/02-chains-presets-and-llm.md#several-models)). On 30 new unseen short texts Agnes 3.0 Flash scored below DeepSeek V4.1 Flash on all four detectors. Mean P(AI) of `standard` over five runs, for e5raid, SuperAnnotate, fakespot and desklib: 0.642, 0.127, 0.073, 0.324 with DeepSeek and 0.515, 0.050, 0.015, 0.196 with Agnes (source: 0.799, 0.499, 0.344, 0.718). Best of 5, picked by three detectors and judged by the fourth: 0.631, 0.111, 0.078, 0.278 and 0.492, 0.036, 0.013, 0.134. The default model has not changed.
- Mixing the two models in one best-of landed between them (0.534, 0.095, 0.027, 0.182), and mixing them inside one chain did not beat the better model alone.

### Changed

- A best-of run that fails, for example on a rate limit, is tried once more on the next model in `models`. When every run fails, nothing is repeated.

### Fixed

- A hop that answers with the model's working notes ("The user wants me to translate ...") is refused and asked again.
- The fix hop can always take out a number the original does not have. Before, its limit on copying the original back could refuse the repair.
- More words lose a leftover sentence capital after a comma, a semicolon or "and" ("the valve, Place a bucket"), more sentences joined by a comma get a semicolon, and a space before a comma goes.
- A lone "his" guessed from a name becomes "theirs", so "use his" no longer turns into "use their".

## 0.7.4 — 2026-12-25

### Added

- `strong` and `--best-of` work on English text without a scorer: a built-in ranking picks the run, and `scorer` is `"built-in"`. It counts wording copied from the source, full stops, brackets and a few word groups. Other languages still need a scorer.
- `benches/detector/scorer-mean.sh` and `scorer-mean.cmd` score with the average of several detectors. The default is e5raid, SuperAnnotate, fakespot and desklib; set `NAB_DETECTORS` for another list. `holdout.py --model` takes a comma-separated list.

### Changed

- Runs of a best-of count as tied within 0.01 of the best score, down from 0.05, so the shorter run wins less often over a better scored one.
- Measured locally on 30 new unseen short texts with one model (DeepSeek), mean P(AI) for e5raid, SuperAnnotate, fakespot and desklib. Source: 0.818, 0.540, 0.276, 0.692. `standard`: 0.672, 0.157, 0.032, 0.367, the same as 0.7.3. Best of 5 by the four-detector average: 0.609, 0.066, 0.015, 0.246, against 0.624, 0.062, 0.015, 0.257 in 0.7.3; that change is close to chance.
- A scorer flatters itself. Picked by three detectors and judged by the fourth, best of 5 scored 0.659, 0.086, 0.036, 0.313: SuperAnnotate and desklib still fall below `standard`, e5raid and fakespot do not move by more than chance.
- The built-in ranking lowered the four-detector average by 0.026 against a random run of five on 60 development texts (cross-validated by text, drafts from three prompts, standard error 0.005). On the 30 unseen texts the drop was 0.015, with a standard error of 0.014, so expect a small gain.

### Fixed

- Two sentences joined by a comma ("plus any fare difference, for help, email ...") get a semicolon from a new `plain` rule, `splices`, on by default. It covers the clear cases; some joined sentences stay.
- A word that kept its sentence capital after a semicolon or comma ("waitlist; Cancellations close") goes to lower case, unless it may be a name.
- "The fridge's unplugged" is written out as "the fridge is unplugged".
- "He" or "she" guessed from a name becomes "they" when the source gives no pronoun.

## 0.7.3 — 2026-12-25

### Changed

- English results of up to 150 words lose the full stop at the end of a paragraph or list item, the way people type short messages. It is a `plain` rule, `stops`, on by default; pick the rules without it to keep the stops.
- The LLM hop back to the source language aims for half as many sentences and puts more into each.
- Measured locally on 30 unseen short texts, three `standard` runs each with one model (DeepSeek), mean P(AI) from 0.7.2 to 0.7.3: e5raid 0.755 to 0.651, SuperAnnotate 0.192 to 0.134, fakespot 0.042 to 0.038, desklib 0.318 to 0.281. Only the e5raid change is clearly larger than chance. On 8 longer texts no score moved by more than chance.

### Fixed

- In a text that compares labelled things ("Response A", "Option B"), a sentence that lost its subject gets it back, so a point about A no longer reads as one about B.
- An original sentence the guard puts back in such a comparison lands beside the sentences about the same side.
- The `fix` hop is shown original sentences that left little trace in the rewrite. A change such as "raises the limit" that is said nowhere goes to one repair, and is reported as `drift: check: "raises the limit" is said nowhere` when it stays missing.
- The drift guard no longer pastes most of the original over a tight rewrite. It takes "stands up by 9:30", "stay up till 16:00" and "bring cords" as the deadline, the closing time and the "not supplied" they state.
- "Contact", "Avoid", "Verify" and other orders that open a sentence no longer count as missing names.
- A repair edit that opens with a full stop or comma no longer leaves a space or a second comma in front of it.

## 0.7.2 — 2026-12-25

### Fixed

- The drift guard puts back only the source sentences whose fact, negation, limit or duty the rewrite really lost. Each one takes the place of its reworded version, so no point is made twice; a whole paragraph returns only when that would cost another fact.
- A model that answers about itself ("I'm just a text model") is refused at every round trip step and asked once more. After a second such answer `rewrite` goes on from the last good draft with a warning, or fails with `UPSTREAM_ERROR` when there is none.
- The names in the greeting and under the sign-off are put back when the rewrite drops them.
- "It has not committed to a release date" is no longer cut as a pledge.
- "Let us know by Friday" no longer shrinks to a bare deadline such as "Friday call".

## 0.7.1 — 2026-12-24

### Fixed

- `rewrite` keeps a stated risk: when "any unsaved work may be lost" goes missing, the sentence goes back in, and a break that "may" happen no longer becomes one that will.
- "Tentatively booked" stays tentative, and "up to 10 working days" and a stated way to reply survive the rewrite.
- A walking distance stays with the place it belongs to.
- The drift guard pastes back fewer source sentences: "within these boxes", "the repair work required" and numbers in a thank-you or closing line that stand elsewhere no longer count as lost limits, duties or facts.
- Prompt markers that a model copies into its answer are removed.
- A phone number or email address that the model's service masked (`[REDACTED_PHONE]`) is filled in from the original when there is only one it can be.
- A template blank the model adds on a line of its own (`[Clinic Name]`) is removed.
- A refusal notice from the model's service is retried once and never returned as the rewrite.
- "Take up to 10 days" keeps its cap when the original says "within 10 days", and "in 10 days" becomes "within 10 days"; "past 8pm", "24 hours' notice" and "toss" count as the limit or duty they state, and more closing pleasantries stay cut.

## 0.7.0 — 2026-12-24

### Added

- `not-a-bot plain`: fixed plain-English rules, offline, no LLM. By default it cuts cliches, replaces em dashes, writes "January 1" and "3", and swaps stiff words for simple ones. `marks`, `repeats`, `count`, `commas` and `plus` are off by default. English `rewrite` results go through the same rules; `--plain` or config `rewrite_plain` picks them.
- `benches/detector/short-texts.json`: 26 short messages with outputs, lengths and scores of four detectors.

### Changed

- `rewrite` writes shorter, plainer English: everyday words, short sentences, no greetings, run-ups, repeats or points the reader can work out. Numbers, names, dates, conditions and required actions stay. On 26 short messages with the same model on both sides, `light` cut desklib from 0.622 to 0.359 (DeepSeek V4.1 Flash) and from 0.499 to 0.201 (Gemini helium) against 0.6.0, and the text got 15% and 39% shorter. No guarantee for any text or detector ([details](../../benches/detector/README.md#plain-short-english)).
- Best-of runs whose scores are within 0.05 of each other count as a tie, and the shortest wins.
- The agent skill opens with the same core style and ends with a side-by-side check of source and result.

### Fixed

- The drift guard takes more short rewordings as the same claim ("must" and "got to", "do not use" and "stop using"), so it puts fewer whole source sentences back, and it no longer adds a sentence the result already says elsewhere. "Co." or "a.m." inside a sentence no longer splits it.
- A lost point gets one repair of whole sentences before a source sentence goes back in. An edit that breaks its sentence, doubles punctuation or bolts on a note in brackets is refused, and a last pass drops a put-back that sits beside its own rewrite.
- "May", "might", "planned" and "tentative" stay unsure, "valid" stays on "photo ID", "up to" is not said twice, "Oct" counts as "October", and "8+" as "at least 8".
- "By 7am on the first day" keeps its day, "a deposit of 30%" keeps the word deposit, "may be lost" does not turn into "or lose", and one "Tuesday morning" does not become every Tuesday. A made-up "for reasons they didn't say" is cut.

## 0.6.0 — 2026-12-24

### Added

- Best-of runs can use several models: `models = ["a", "b"]` under `[provider.opencode-cli]` or `[provider.claude-cli]`, and the runs take turns. On 6 unseen texts, DeepSeek V4 Flash plus gpt-oss-120b took the held-out desklib mean of `strong` from 0.529 to 0.429 and the held-out SuperAnnotate mean from 0.411 to 0.305 for the same number of rewrite calls; fakespot rose from 0.033 to 0.103. On the 6 tuning texts desklib stayed flat. No guarantee for any text or detector ([details](../../benches/detector/README.md#two-models-and-a-meaning-check)).
- Meaning check for best-of runs. Before a run is returned, the chain's LLM compares it with the source; a run with a serious contradiction, omission or invention gives way to the next best. `candidates[].rejected` lists the reasons, and a `meaning check:` warning reports a check that failed or a text where every run was rejected. It costs one LLM call per run checked, 1.4 on average.
- `benches/detector/holdout.py --model superannotate`.

### Changed

- `--best-of` accepts 1-10 (was 1-5). `strong` still runs 5, and `rewrite_parallel` still defaults to 5.
- README and docs lead with lower scores on weaker detectors, with facts right and text natural, and state the limit: output does not pass GPTZero.

### Fixed

- The fact check reports a number that survives only inside a code: `SAVE15` in the output no longer vouches for a lost "15%". A code such as `SAVE15` is no longer reported missing when it is there.

## 0.5.1 — 2026-12-23

### Added

- Scorer scripts `benches/detector/scorer-tropa.sh` and `scorer-tropa.cmd`: a stdin scorer that uses `wasitaigeneratedcom/tropa-mini-ai-text-detector` (Apache-2.0) through `benches/detector/holdout.py --model tropa`, with the batch protocol. `TROPA_MODEL` points it at a local copy. e5raid stays the recommended selector: on 6 texts its picks averaged 0.55 on desklib against 0.72 for tropa's, with the same facts lost. tropa-mini is fine-tuned from desklib.

### Fixed

- `credentials.toml` follows `NOT_A_BOT_HOME` and `XDG_CONFIG_HOME`, as documented. It was always read from `~/.config/not-a-bot`; if you set either variable, move the file or set `NOT_A_BOT_CREDENTIALS`.
- `NOT_A_BOT_AZURE_REGION` is sent to Azure. It was ignored.
- A missing `@keyring` entry is reported by its documented account, `<provider>.<field>`, not by the field name alone.
- `keys --reset` fails when a cooldown file cannot be removed instead of reporting it cleared.
- The `init` template named sections and options that had no effect.

## 0.5.0 — 2026-12-22

### Added

- Direct quotes stay verbatim in `rewrite`. A quotation of five or more words (ten or more Chinese characters), or a shorter one next to a speech verb, is protected in every hop; a reworded one gets its original wording back, and one that is no longer quoted adds a `quote check:` warning. Scare quotes and short quoted terms stay free.
- `lint --source` reports an altered quote as `quote:<original>` in `missingFromDraft` and `quote:<new>` in `newInDraft`.
- `lint` rules for Chinese: openers, contrasts, closers, stock words, 首先…其次…最后 scaffolding, 进行 plus a verb, four-character runs. Ideas from [op7418/Humanizer-zh](https://github.com/op7418/Humanizer-zh) (MIT). Each Chinese character counts as a word, and full-width punctuation ends a sentence.
- `lint` rules for English: fragment questions, contrasts split over two sentences, "not because X, but because Y", "here's the kicker", "the takeaway:", "highlighting the need", "load-bearing", "heavy lifting", "rather than merely", "is not simply" and defensive caveats.
- `lint` output has `weak` on tells people also write and `dirty` on the result.
- Config `rewrite_parallel` (default 5): `--best-of` runs in flight at once.
- `NOT_A_BOT_SCORER_BATCH`: a scorer may answer every candidate of a batch from one model load. The bundled scorers do; other scorers keep working on one text from stdin.
- `scripts/sync-skill.sh` copies the skill into the Claude Code plugin, and CI fails when the copy is stale.

### Changed

- `lint --strict` no longer fails on a lone weak tell. It fails on a tell that is not weak, a dropped fact or altered quote, or two or more weak tells with at least one per 150 words.
- A thank-you that says who did what is a claim: the rewrite may cut the thanks, not the person or the deed. A paragraph cut whole comes back when its facts are nowhere else in the rewrite.
- The drift guard rejects an aim ("we are committed to") that came back as a promise ("we will", "we promise").
- The skill's Hemingway step is advisory: a flagged sentence is reread and split only when it is hard to follow, and no grade is a pass condition. Marketing and social posts are not edited to hit a grade.
- `--best-of` and `strong` run their candidates concurrently. Selection order does not depend on which finishes first.
- `claude-cli` runs with a short system prompt, no MCP servers and no saved session, which cuts the prompt from about 3,076 to 863 tokens per call.

### Fixed

- The drift guard no longer puts source paragraphs back when the rewrite split, merged or reordered them, which repeated content. A put-back that would cost a fact is refused and reported as `drift: check against original ...`.
- `rewrite` failed with `upstream claude-cli returned 502` on a sound rewrite that said "paste them", because the check for a "please paste the text" answer matched part of a word. It now matches whole phrases and accepts any output that carries the input's facts.
- A hop that ends in an unusable answer names the hop, the reason and the start of the answer. The code stays `UPSTREAM_ERROR`. A failed CLI call reports its exit code and its own reason ahead of startup warnings.
- The Claude Code plugin shipped an old skill without the Hemingway step and its scripts.
- `AGENTS.md` described the presets of 0.2.

### Measured

30 workplace texts, Sonnet through `claude-cli`, one run per text, one blind Sonnet judge. The drift guard was tuned on some of these texts.

| | desklib P(AI) | lost fact tokens | texts with a major meaning error | natural (1-5) | sendable unedited | quotes verbatim |
|---|---|---|---|---|---|---|
| `light` 0.4.0 | 0.380 | 5 | 2 | 3.50 | 12 | 1/4 |
| `light` now | 0.305 | 6 | 0 | 3.50 | 12 | 4/4 |
| `standard` 0.4.0 | 0.274 | 11 | 6 | 3.30 | 8 | 0/4 |
| `standard` now | 0.266 | 5 | 0 | 3.27 | 5 | 4/4 |

Meaning and quotes improved; how natural the text reads did not. `strong` on two texts: 168 s and 208 s before, 67 s and 48 s now.
- Held-out check on 11 fresh English texts (one run each, one blind judge), 0.4.0 to 0.5.0: `standard` mean desklib P(AI) 0.61 to 0.48, texts with a major meaning error 3 to 1, quotes kept verbatim 1 of 4 to 4 of 4; `light` 0.63 to 0.42, 2 to 0, 2 of 4 to 4 of 4. Few of these rewrites were judged sendable as they stand (`standard` 0, `light` 2), so edit the result or use the skill for text people will read.

## 0.4.0 — 2026-11-19

### Changed (breaking)

- The old `light` preset (Google machine translation out, a fix hop, one LLM rewrite back, a final fix hop; chain `["zh","fix","en","fix"]`) is removed, with no alias. The name `light` now means the former `standard` chain: LLM out, LLM back rewriting freely, fix (chain `["zh","en","fix"]`, 3 LLM calls). Anyone with `--preset light` or `rewrite_preset = "light"` now gets that chain.
- `standard` (still the default) is now two round trips and a fix hop: LLM out, LLM back, LLM out, LLM back, fix (chain `["zh","en","zh","en","fix"]`, 5 LLM calls, about 1.7x the cost of the new `light`). Anyone on `standard` now gets this chain at that cost.
- No preset uses machine translation any more. All three presets need an LLM `rewrite_llm`, end in the fix hop, and none of their return hops sees the original; only the fix hops do. `nab translate` is unchanged.
- The default `rewrite_ladder` stays `["light", "standard"]`.

### Added

- Preset `strong`: the `standard` chain run best-of-5, keeping the lowest-scoring run (fact loss first, then score). `bestOf` defaults to 5 when the request sets none; an explicit `--best-of` overrides it. It needs a scorer (`--scorer` or config `rewrite_scorer`) and fails with `INVALID_INPUT` before running anything when none is set. About 8.5x the cost of `light`, up to 25 LLM calls.
- Scorer scripts `benches/detector/scorer-e5raid.sh` and `scorer-e5raid.cmd`: a stdin scorer that uses the e5-small RAID detector `MayZhou/e5-small-lora-ai-generated-detector` through `benches/detector/holdout.py --model e5raid --stdin`, in the same venv as the desklib `scorer.sh`. Example: `nab rewrite --from en --preset strong --scorer benches/detector/scorer-e5raid.sh < draft.md`.
- Measurements with desklib `desklib/ai-text-detector-v1.01` (mean P(AI), lower is more human; corpus30 / hb40 / aeslc30): `light` ~0.54 / ~0.88 / ~0.24; `standard` 0.48-0.54 / 0.86-0.89 / 0.18-0.24; `strong` 0.37-0.41 / 0.80-0.86 / 0.15-0.17. `strong` used the e5raid scorer as its selector, so desklib was held out. `strong` is detector-targeted: the gains are mostly against the selecting detector, a second held-out detector moves much less, and meaning errors are somewhat higher.

### Changed

- The return hop may reorder sentences within a paragraph. It used to keep the argument order.
- The fix hop checks the original paragraph by paragraph for dropped claims.

## 0.3.9 — 2026-11-17

### Fixed

- When the drift guard puts back an original paragraph whose lead-in sentence the rewrite had moved into the paragraph before it, the copy in that earlier paragraph is dropped, so the sentence no longer appears twice.

## 0.3.8 — 2026-11-17

### Changed

- The drift guard now treats a rewritten passage as invented content only when it runs past 1.6 times the original word count (plus slack), up from 1.35. Spoken-style expansions in that range used to be put back as the original wording.

## 0.3.7 — 2026-11-17

### Changed

- When a paragraph of the rewrite has a different number of sentences from the original (sentences merged or split), the drift guard aligns sentence groups and puts back only the groups that drifted. It used to put back the whole original paragraph.

### Fixed

- When the Claude Code or OpenCode CLI writes a draft, second-guesses it and restarts after a line such as "Here's the correct output:", only the text after that line is kept. The line is left alone when the prompt itself contains it.

## 0.3.6 — 2026-11-17

### Changed

- Before the drift guard puts an original paragraph back, the fix hop gets one pass at repairing that paragraph in the rewrite, given the list of what would be restored. The guard runs again and the repaired rewrite is kept only when it puts back no more than before. A failed or empty repair leaves the guarded text as it was and adds a "drift repair" warning.

## 0.3.5 — 2026-11-17

### Changed

- The drift guard no longer reads a capitalised word as a name when every use of it in the original sits at the start of a sentence, line, heading or list item ("Your", "Use", "Plan"). Such words missing from a rewrite no longer put the original paragraph back.
- A rewrite that gains an obligation word ("must", "need to") no longer falls back; only one that loses an obligation the original states does.
- A courtesy-shaped sentence that announces something ("We're excited to share that the dashboard is live in staging") counts as content: its facts are checked and the rewrite may not cut it.

## 0.3.4 — 2026-11-17

### Changed

- The fix hop now restores every token the fact check lists, heading words and sentence openers included, instead of skipping ordinary words. The drift guard checks those same tokens and put the whole original paragraph back when one was missing; restoring the word inside the rewritten sentence keeps the rewrite.

## 0.3.3 — 2026-11-17

### Fixed

- The drift guard no longer falls back to the original paragraph when the rewrite gains a question mark; it still falls back when one is lost. A gained question mark usually comes from a reworded line, and restoring the original there put AI phrasing back in the final text.

## 0.3.2 — 2026-11-17

### Fixed

- The drift guard no longer restores an original salutation ("Dear Dana,") right after the rewrite's own greeting ("Hi Dana,"), which left two greetings when it fell back on a merged paragraph.
- A fix-hop edit that turns a sentence end into a comma lowercases the next word ("Yep, it always", not "Yep, It always"); names, acronyms and "I" keep their capital.

## 0.3.1 — 2026-11-17

### Changed

- The `standard` preset keeps the 0.3.0 voice-keeping only for casual sources. Formal and neutral sources get the 0.2.0 rewrite and fix briefs again (no register clause, no term or opening hints, no casing restore); the drift guard still runs on every source. On the public benches (sonnet, desklib detector, lower is more human) the mean AI probability drops from 0.985 to 0.55-0.61 on the 30-text corpus, from 0.998 to 0.90-0.94 on 40 ai-humanizer-benchmark texts and from 0.32 to 0.24-0.26 on 30 Enron emails; a second detector (SuperAnnotate) moves the same way.
- The fix hop rejects a repair that brings in lint-list or filler vocabulary, or that adds more than two words beyond each fact it restores.
- The drift guard no longer falls back when a rewrite only gains a negation or limit ("difficult" -> "not easy"); a lost one still falls back. A courtesy sentence that routes the reader to a named contact or asks a real question is kept as content, not cut as filler.
- The hop that rewrites back into English asks every source for one person's own wording: plainer words than an AI's default, uneven rhythm, no tidy summary lines.

## 0.3.0 — 2026-11-14

### Added

- `batch --kind rewrite` and `batch --kind lint` run many rewrite or lint requests in one process; `--parallel` sets rewrite concurrency. Each input line may carry an `id` that is echoed in its output line, and batch flags (`--from`, `--preset`, `--preserve`, ...) act as per-line defaults. Lint items are checked in isolation, so cross-item tells never span lines.

### Changed

- A malformed batch line yields an `ok: false` error object in its slot instead of being skipped, so output always has one line per input, in input order.

- Rewrites keep the source's register. The source is classed as casual, formal or neither from cheap signals (lowercase sentence starts, missing final full stops, fillers, self-corrections, ellipses, contractions, sentence length); every LLM hop and the fix hop get that class and the markers seen as a prompt directive. A casual source keeps its lowercase starts, missing full stops, fillers, hedges, self-corrections, "haha" and its questions; a formal source gets no contractions or chat. After the last fix hop, casual sources get their casing and full-stop habits back deterministically (proper nouns, acronyms, IDs and `I` keep their case).
- The fix hop compares voice as well as meaning: it may return `kind: "register"` edits that restore lost voice markers (own copy-back budget, never at the cost of a fact) and `kind: "term"` edits of at most 3 words that put back a swapped term, sentence form, condition or modality (exempt from the budget up to 30% of the text's words). Edits that restore a flipped negation, limit, quantifier or hedge count as fact edits.
- The rewrite brief forbids synonym swaps of domain terms, additions of the model's own, changed sentence form or mood, added hedges and typographic punctuation the source lacks, and keeps the source's own short greetings, thanks and acknowledgements.
- A drift guard runs after the last fix hop: logic words (negation, limits, quantifiers, obligation, hedges, future, conditions), question marks, length and facts are compared per sentence, and a sentence or paragraph that disagrees falls back to the original text with a `drift:` warning. En and em dashes, curly quotes and ellipsis characters the source does not use become ASCII.
- An LLM hop that answers "nothing to translate" is retried once, then fails the rewrite.

## 0.2.0 — 2026-11-12

### Breaking

- `strong` is removed and fails with `INVALID_INPUT` as an unknown preset. The presets are `light` and `standard`, and the default `rewrite_ladder` is `["light", "standard"]`.
- `light` is Google machine translation out, a fix hop, one LLM rewrite back and a final fix hop (chain `["zh","fix","en","fix"]`). It needs an LLM `rewrite_llm`, else `INVALID_INPUT`.

### Changed

- Every preset ends with an LLM minimal meaning-repair hop (`<llm>:fix`). The fix prompt covers meaning, not only facts: negations, qualifiers and certainty, actor and cause, order, dropped or invented claims. It still never restores cut feeling, pledge or pleasantry sentences. Fact edits always apply; other edits share one copy-back budget.
- The `standard` return hop rewrites freely without the original (chain `["zh","en","fix"]`).
- Results (`benches/prompt-lab`, 30 English texts x 2 samples, desklib detector, source texts 0.999): `standard` mean P(AI) 0.364, 0.5 texts with a lost fact token, 98% of texts with no major meaning error; `light` 0.489, 0, 97%. No chain that costs more than `standard` scored lower.

## 0.1.1 — 2026-11-11

### Fixed

- npm package renamed to `not-a-bot-cli`: the registry rejected `not-a-bot` as too similar to `notabot`. Install with `npm install -g not-a-bot-cli`; the commands are still `not-a-bot` and `nab`.

## 0.1.0 — 2026-11-11

not-a-bot continues translatex 0.3.0 under a new name. Nothing else changed in behaviour except the default preset.

### Added

- `lint` subcommand (`nab lint DRAFT [--source FILE] [--strict]`): offline check for AI tells (vocabulary, phrases, structure, spelling, punctuation) and, with `--source`, the facts a draft dropped or added. Ports the humanizer `lint.py`; JSON output is the new `LintResponse` schema type.

### Changed

- The binary is `not-a-bot`, with `nab` as a short alias that behaves the same. The crate is `not-a-bot` (library `not_a_bot`) and the npm package is `not-a-bot-cli` (npm rejected `not-a-bot` as too close to `notabot`; platform packages `not-a-bot-<os>-<arch>`); both npm bins run the same launcher.
- The `roundtrip` subcommand is now `rewrite`, and its default preset is `standard` (LLM out and back, then a fact repair); `light` stays available with `--preset light`. The schema types `RoundtripRequest` and `RoundtripResponse` are now `RewriteRequest` and `RewriteResponse`.
- Config keys `roundtrip_preset`, `roundtrip_pivot`, `roundtrip_llm`, `roundtrip_scorer` and `roundtrip_ladder` are now `rewrite_*`.
- Environment variables use the `NOT_A_BOT_` prefix instead of `TRANSLATEX_` (for example `NOT_A_BOT_REWRITE_PRESET`, `NOT_A_BOT_CONFIG`, `NOT_A_BOT_HOME`).
- The config and cache directory is `~/.config/not-a-bot`. Old names, variables and directories are not read.
- Provider metadata keys use the `not-a-bot.` prefix (`not-a-bot.style`, `not-a-bot.history`, `not-a-bot.original`), and the HTTP User-Agent is `not-a-bot/<version>`.
- The `translatex` integration skill is now `not-a-bot`.
- Presets: `standard` (default) is an LLM hop out, an LLM hop back and a fact-only repair hop (`<llm>:fix`); `strong` is an LLM hop out and back with no repair (furthest rewrite, lowest detector score, may drop a fact, always listed in `missingFacts`); `light` is unchanged. `standard` and `strong` reject a non-LLM `rewrite_llm` with `INVALID_INPUT`. Humanize hops delete sentences that only express feelings, pledges or pleasantries.
- The fix hop (`engine:fix`) restores hard facts only (names, places, products, numbers, dates, amounts, currencies, IDs, versions, paths, code spans, negations, qualifiers) against the original, is given the fact check's list of missing tokens, and never restores cut feeling or pledge sentences. Before, it repaired meaning.
- Install from source with `cargo install --git https://github.com/PettingFishV/not-a-bot`; the crate is not published to crates.io.

### Added

- Added: not-a-bot agent skill that merges a writing method (fact invariants, audience profiles, AI-tell patterns, optional synthetic-anchor voice profiles overridable from `~/.config/not-a-bot/profiles/`) with the CLI guide, and the skill-eval and detector benches under `benches/skill-evals` and `benches/detector`.

### Removed

- The Russian README and `docs/ru`.

## translatex history

Entries below predate the rename and describe translatex, including its `roundtrip` command and `TRANSLATEX_*` variables.

## Unreleased

### Changed

- LLM humanize hops delete sentences that only express feelings or pledges (thanks, excitement, pride, "we remain committed") and closing pleasantries, moving any name, place, number, date or amount in them into a kept sentence. On the 30-text English set in `benches/prompt-lab` this lowered the mean desklib score from 0.530 to 0.410 on the default opencode model.

## 0.3.0 — 2026-11-11

### Added

- `roundtrip --scorer "<command>"` (config `roundtrip_scorer`): an external detector gets each result on stdin and prints a score from 0 to 1 (higher = more AI-like) as its last stdout line. Run without a shell, bounded by `--timeout-ms`; a failing scorer adds a warning and leaves the run unscored.
- `roundtrip --best-of 1-5`: runs the chain N times and keeps the run with no missing facts (else the fewest), then the lowest score. Above 1 it needs a scorer.
- `roundtrip --target-score 0-1`: after the requested chain, tries each preset of `roundtrip_ladder` (default `standard,strong`) until the best run scores at or below the target, else returns the best run with a `target score not met` warning.
- Response fields `score`, `scorer` (program name only) and `candidates` (per run: `presetOrChain`, `score`, `missingFacts` count). Request fields `scorer`, `bestOf`, `targetScore`.
- `benches/roundtrip-depth/measure.py --scorer CMD` adds "detector src" and "detector out" columns, and configurations `standard-best3` and `standard-target`.

### Changed (breaking)

- Roundtrip presets are named by strength: `mt` is now `light` (two machine-translation hops, the default), `llm` is now `standard` (LLM out and back), and the preset that ended in a repair hop is now `strong` (LLM hops into zh and ja, machine-translation hops through fi and back, then a repair hop). Old names are rejected with `INVALID_INPUT` listing `light, standard, strong`; no aliases are kept.
- Config `roundtrip_preset` defaults to `light` and `roundtrip_ladder` to `["standard", "strong"]`. Update any config or `TRANSLATEX_ROUNDTRIP_PRESET` that holds an old name.

### Removed

- The three-hop machine-translation preset `mt-deep` and the preset that ran the strong chain without its repair hop. In the benchmark a third machine-translation hop lost more facts than two, and the chain without the repair hop lost 3 to 5 facts against 1. `--depth 1-3` and `--chain` still build such chains by hand.

### Changed

- `benches/roundtrip-depth/measure.py` names configurations after the new presets (`light-d1`, `light`, `standard-claude`, `standard-opencode`, `strong-claude`, `strong-opencode`) and gains `--langs` (default `en`) to filter corpus rows. Rows already in `results.jsonl` under old names stay readable and are not migrated.

## 0.2.0 — 2026-11-11

### Added

- `roundtrip` runs an N-hop chain. `--chain "<[engine:]lang,...>"` takes any order of engines and languages and appends a final hop back to the source when it is missing; `--depth 1-3` runs a machine-translation-only chain through zh, ja and fi (Chinese sources go en, ja, fi); `--preset <name>` selects `mt`, `mt-deep`, `llm`, `lynote` or `lynote-fix`. Precedence: chain, preset, depth, pivot, then config `roundtrip_preset`.
- Two providers that run a local agent CLI and need no API key: `claude-cli` (`claude -p`, your Claude subscription, default model haiku) and `opencode-cli` (`opencode run`, your OpenCode quota, default model `opencode-go/deepseek-v4.1-flash`). Configure `model` and `bin` under `[provider.claude-cli]` and `[provider.opencode-cli]`. They run only when named and are never picked by `auto`.
- Config `roundtrip_preset` (default `mt`), `roundtrip_llm` (default `opencode-cli`; alternative `claude-cli`), and the environment variables `TRANSLATEX_ROUNDTRIP_PRESET` and `TRANSLATEX_ROUNDTRIP_LLM`.
- LLM hops in a round trip receive the original text and repair meaning that earlier machine-translation hops lost, with the smallest change, before rewriting.
- Repair hop `<llm>:fix`: the LLM returns a JSON list of small edits and translatex applies only exact, small ones. Edits that restore a missing fact always apply; other edits share a small budget so the hop cannot copy the original back. Each edit is reported in the hop's `edits` with `kind` (`fact` or `meaning`), `applied` and `reason`.
- Fact guard: every round trip reports `missingFacts` (names, numbers, IDs, code spans and URLs absent from the result; numbers compared by digits, names as whole words) and adds a `fact check:` warning when the list is not empty.
- Response fields `chain`, `hops`, `missingFacts` and `warnings`.
- Named preserve patterns `@code` (inline and fenced code) and `@url`. On Windows the npm `.cmd` shim runs through cmd.exe, which strips `^` from a regex such as `` `[^`]*` `` when Python or Node spawns translatex without a shell; the named patterns avoid that.
- A named machine-translation engine in a chain is preferred, not pinned: on a retryable error the hop falls back to another engine, avoiding the engines of the neighbouring hops, with a warning. LLM hops never fall back.
- `benches/roundtrip-depth/` with a 10-text corpus and `measure.py`, plus the measured results in the round-trip docs (10 texts, one run, 2026-11-11).

### Changed (breaking)

- `roundtrip` responses drop `pivotLang`, `pivotText` and `providers`. Read `chain`, `hops[].text` and `hops[].provider` instead.

### Changed

- The default round trip is `mt` with two machine-translation hops (for example en to zh to ja to en); it was one hop. On the corpus it left 5 of 10 AI tells instead of 7 at the same fact loss.
- LLM hops receive protected spans as-is and the prompt lists them; a dropped span adds a `preserve:` warning. Machine-translation hops still mask.
- Provider count is 28: 14 free web endpoints, 9 official APIs, 5 LLM providers.

### Fixed

- `roundtrip/01-pivot-choice.md` no longer says the measurement script is in the repository history; it points at `benches/roundtrip-depth/measure.py`.
- The skill said a round trip cannot remove "not just X but Y". That holds for the machine-translation presets only; the LLM presets remove it.

## 0.1.2 — 2026-11-04

### Fixed

- The Windows platform package is published as `translatex-windows-x64`. npm's spam filter answers every attempt on `translatex-win32-x64` with a 403 that a retry does not clear; the shim maps `win32` to that name.
- npm publishing is re-runnable. Each package is skipped when its exact version is already on the registry, so a release that fails halfway is finished by a re-run instead of answering 409 for everything it had already shipped.

## 0.1.1 — 2026-11-04

### Changed

- npm distribution ships the binary in per-platform packages (`translatex-windows-x64`, `translatex-linux-arm64`, …) pulled in as optional dependencies. Installing runs no lifecycle script, which npm 12 blocks by default, so `npm install -g translatex` no longer depends on `postinstall` being allowed.
- Declared MSRV is 1.89, the highest `rust-version` in the dependency graph; the previous 1.80 claim never compiled.
- CI covers `cargo fmt --check`, `clippy -D warnings`, tests on Linux/macOS/Windows, an MSRV build, and an npm packaging check. Dependabot tracks the actions, Cargo and npm manifests.

### Fixed

- `cargo clippy --all-targets -- -D warnings` is clean; seven warnings were outstanding in `preserve`, `google`, `modernmt`, `volcengine`, `providers` and the engine tests.
- The repository declared `MIT OR Apache-2.0` but shipped no license text; `LICENSE-MIT` and `LICENSE-APACHE` are now in the tree.

## 0.1.0 — 2026-11-04

### Added

- Full documentation tree for English and Chinese: overview, install, CLI, providers, API, environment, architecture, troubleshooting, round trips, integrations.
- Root README in English, Chinese and Russian, leading with the benefit and the search terms a reader would use; the provider chain is explained further down.
- Two test suites: `tests/contract` (wire shapes and provider catalogue invariants) and `tests/integration` (provider round trips against a mock server). 245 tests in total.
- Parallel provider racing: `race_width` (default 3) keeps that many attempts in flight, the first success wins, failed slots refill from the chain. `--race N` and `race_width = 1` restore strict sequencing.
- `translatex roundtrip` (alias `polish`): translate out through a pivot language and back to strip machine-flavoured phrasing. Default pivot is Chinese for non-Chinese text and English for Chinese text, chosen by measurement; `roundtrip_pivot` (config), `TRANSLATEX_ROUNDTRIP_PIVOT` and `--pivot` override it.
- Failed translations carry the `attempts` array, so a `CHAIN_EXHAUSTED` result names every hop that was tried without a second run.
- npm package (`npm install -g translatex`) that downloads the prebuilt binary, a tagged release workflow for five targets, and per-harness CLI + skill setup for Claude Code, Codex CLI, Gemini CLI, OpenCode, Cursor, Cline, Roo Code, Kilo Code, Continue, JetBrains AI, Zed, Aider, Qwen Code, Crush, Goose, DeepSeek Harness, MiMo Code, AtomCode, OpenClaw, Hermes Agent, Pi, Reasonix, ZCode and QwenPaw.

### Changed

- Corrected every wire example to camelCase (`targetLang`, `retryAfterSecs`, `suggestedAction`).
- Cooldown state path documented as `~/.config/translatex/cache/`, matching the code.
- Error tables now include `PROVIDER_NOT_CONFIGURED` and `AUTO_DETECT_UNSUPPORTED`.
- `volcengine` and `papago` advertise canonical language codes; the endpoint dialect (`zh-Hant`, `zh-CN`) stays inside the adapters.
- `reverso` is excluded from the automatic chain: it fails at the TLS handshake, so every automatic request paid for an attempt that could not succeed. Pinning it or listing it in `--fallback` still works.
- Agent integration is CLI + skill only; the MCP server was removed during the 0.1.0 cycle.

### Fixed

- `chain` from `config.toml` and `TRANSLATEX_CHAIN` is now honoured; previously the engine always used the compiled default.
- `--provider X --fallback A,B` now degrades to the fallback list instead of ignoring it.
- Preserve masking no longer indexes byte offsets as character offsets, which corrupted or panicked on CJK input.
- Keyless providers no longer enter cooldown and silently drop out of the chain.

### Removed

- The unused `iflytek` adapter module. The name remains a `KNOWN_PROVIDERS` alias for `iflyrec`, so existing configuration keeps working.
