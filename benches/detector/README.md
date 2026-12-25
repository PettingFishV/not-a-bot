# Detector (dev-time only)

`detect.py` scores texts with the open AI-text classifier `desklib/ai-text-detector-v1.01` (DeBERTa-v3-large, max 768 tokens; CUDA if available, then MPS, else CPU) and reports `p_ai`. It is a noisy relative signal for comparing variants, never a pass/fail gate, and neither the skill nor the CLI calls it at runtime. Scores climb with length and short texts sit near 0, so compare within word buckets and against a human-written control. `calibration.md` has the method and numbers: AUROC 0.88 on English, about chance on Chinese.

## Requirements

Python 3.10+, `torch`, `transformers<5` (version 5 breaks the model's custom class), `sentencepiece`, `protobuf`. The first run downloads about 1.6 GB of weights. The model holds 1-2 GB of RAM; run one scorer at a time. Nothing here is installed by the Rust build or the npm package.

```sh
# from the repo root, once; .venv is git-ignored
python3 -m venv benches/detector/.venv
benches/detector/.venv/bin/pip install torch 'transformers<5' sentencepiece protobuf
```

Windows (CPU only, `uv`):

```sh
uv venv benches/detector/.venv
uv pip install --python benches/detector/.venv/Scripts/python.exe torch --index-url https://download.pytorch.org/whl/cpu
uv pip install --python benches/detector/.venv/Scripts/python.exe "transformers<5" sentencepiece protobuf
```

## Use

```sh
# paths are relative to the repo root; on Windows use .venv\Scripts\python.exe
benches/detector/.venv/bin/python benches/detector/detect.py benches/skill-evals/runs/<ts>   # writes detector.jsonl in that run dir
benches/detector/.venv/bin/python benches/detector/detect.py --files a.txt b.txt            # ad-hoc scoring
python benches/skill-evals/grade.py benches/skill-evals/runs/<ts> --detector-only            # adds the detector table to summary.md
```

## Stdin scorer

`scorer.cmd` (Windows) and `scorer.sh` run the venv python on `detect.py --stdin` with no shell needed. They read UTF-8 from stdin, log to stderr and print `p_ai` (4 decimals) as the last stdout line. Each call reloads the model, so `nab` also names a JSON Lines file (`{"text": ...}` per line) with every candidate of a `--best-of` batch in `NOT_A_BOT_SCORER_BATCH`. A scorer that reads it prints `not-a-bot-batch <count>`, then one score per line in file order, from one model load; the bundled scripts do. A scorer that ignores the variable scores the first text from stdin and is called again for each of the others.

```sh
echo "some text" | benches/detector/scorer.sh
nab rewrite "<text>" --from en --preset standard --scorer benches/detector/scorer.sh --best-of 3 --format json
```

`detect.py --batch in.jsonl [--out out.jsonl]` scores many rows (a `text` field; adds `p_ai`) in one model load.

`scorer-e5raid.sh` and `scorer-e5raid.cmd` do the same with `holdout.py --model e5raid`, the e5-small RAID detector (`MayZhou/e5-small-lora-ai-generated-detector`, MIT, about 130 MB, same venv). `scorer-mean.sh` and `scorer-mean.cmd` average several detectors in one go (`holdout.py --model e5raid,superannotate,fakespot,desklib`, or your own list in `NAB_DETECTORS`); models load one after another. Use it for `--preset strong` when you can: a run picked by one detector flatters that detector. `holdout.py --batch` scores rows with one of its other detectors (`fakespot`, `superannotate`, `radar`, `hc3`) for the same purpose. `superannotate` is `SuperAnnotate/ai-detector` (about 1.4 GB; its SAIPL licence limits use, read it on the model page first).

```sh
nab rewrite --from en --preset strong --scorer benches/detector/scorer-e5raid.sh < draft.md
```

### Two models and a meaning check

Measured 2026-12-23. Texts: `src/*` in `benches/external-sites/texts.json`, 12 AI-written workplace texts. Tuning set h02, h04, h05, h07, h09, h11; unseen set h00, h01, h03, h06, h08, h10, kept out of tuning. One decision used both sets: dropping the second selecting detector. Per text, 4 or 5 `standard` runs by DeepSeek V4 Flash ("ds"; v4 and v4.1 endpoints in rotation) and 4 by gpt-oss-120b ("go"). Every run was scored by four detectors and checked once with the `judge` prompt; the selection rule was then applied to every subset of the given size, and the table has the mean. Cells are e5raid / SuperAnnotate / fakespot / desklib.

| Pool and selection | Tuning | Unseen | Calls per text |
| --- | --- | --- | --- |
| Source texts | .925 / .589 / .272 / .862 | .837 / .603 / .240 / .900 | 0 |
| 1 ds | .899 / .510 / .037 / .609 | .825 / .435 / .055 / .652 | 5 |
| 5 ds, e5raid (`strong` in 0.5.1) | .881 / .521 / .080 / .521 | .826 / .411 / .033 / .529 | 25 |
| 3 ds + 2 go, e5raid, meaning check (**shipped**) | .843 / .372 / .020 / .517 | .737 / .305 / .103 / .429 | 25 + 1.4 |
| 4 ds + 4 go, e5raid, meaning check (`--best-of 8`) | .807 / .264 / .013 / .507 | .714 / .269 / .139 / .374 | 40 + 1.5 |
| 3 ds + 2 go, e5raid and SuperAnnotate, meaning check | .845 / .343 / .020 / .506 | .740 / .285 / .094 / .438 | 25 + 1.4 |
| The same without the meaning check | .830 / .255 / .014 / .430 | .694 / .146 / .093 / .324 | 25 |

- The second model family gives most of the drop. With one family the meaning check changes nothing here: every e5raid pick passed.
- The check costs score: without it, 25-30% of the picks carry an error it calls serious, such as a lost "15%" discount. It flagged 2 of 57 ds runs and 16 of 48 go runs. Some of its calls are strict ("should appear within five days" to "will appear").
- A second selecting detector did nothing steady for desklib (better on one set, worse on the other), so it was dropped.
- Also tried on the tuning texts and dropped: mixing paragraphs of different runs (desklib .330 to .440 on the pooled set), a machine-translation hop through Finnish (.641 on 3 texts), and a further round starting from the best run (flat or worse).
- One reader compared the 6 final unseen outputs (h00_1, h01_4 by ds; h03_go1, h06_go2, h08_go1, h10_go3 by go) with their sources: no serious error, about five small ones, all in the go texts, which also read rougher.

Limits: 6 texts per set, one language, one genre. Per text the unseen desklib mean ran from .09 to .75. The runs came from nab 0.5.0 (same rewrite code as 0.5.1) and the selection was replayed offline. The examples in the `judge` prompt resemble errors seen earlier in this project, so its hit rate may be flattering.

### Plain, short English

#### What 0.7.0 writes

Measured 2026-12-24 on the final 0.7.0 outputs. 30 short AI-written workplace messages (`short-texts.json`), one `light` run per text and model, the same model on both sides, nothing selected by score. s26-s29 were written last, after the rules, so they are the fresh ones.

| Texts | Version | Characters | Under 50 words | Scores |
| --- | --- | --- | --- | --- |
| All 30 | Source | 461 | 0 | .900 / .697 / .889 / .944 |
| | DeepSeek V4.1 Flash, 0.6.0 | 377 | 1 | .855 / .276 / .229 / .578 |
| | DeepSeek V4.1 Flash, 0.7.0 | 320 | 6 | .804 / .167 / .069 / .392 |
| | Gemini helium, 0.6.0 | 386 | 1 | .796 / .225 / .274 / .465 |
| | Gemini helium, 0.7.0 | 238 | 21 | .701 / .017 / .030 / .220 |
| Fresh, s26-s29 | Source | 435 | 0 | .909 / .525 / .670 / .780 |
| | DeepSeek V4.1 Flash, 0.6.0 | 363 | 0 | .865 / .079 / .051 / .290 |
| | DeepSeek V4.1 Flash, 0.7.0 | 313 | 0 | .839 / .020 / .017 / .358 |
| | Gemini helium, 0.6.0 | 354 | 0 | .804 / .018 / .058 / .245 |
| | Gemini helium, 0.7.0 | 225 | 4 | .764 / .008 / .006 / .229 |
| 50+ words in both | DeepSeek V4.1 Flash, 24 texts | 395 to 337 | 0 | .849 / .282 / .227 / .575 to .796 / .142 / .074 / .384 |
| | Gemini helium, 9 texts | 417 to 278 | 0 | .751 / .220 / .171 / .547 to .654 / .019 / .011 / .171 |

- 0.7.0 scores lower than 0.6.0 on 29 / 21 / 30 / 23 of the 30 texts with DeepSeek V4.1 Flash and on 25 / 28 / 28 / 22 with helium.
- desklib is under .5 on 18 of 30 texts with DeepSeek V4.1 Flash and on 27 with helium. On the four fresh texts desklib rose with DeepSeek V4.1 Flash (.290 to .358). Four texts show a direction only.
- 0.7.0 `strong` on s22-s25, picked by e5raid: 219 characters, .609 / .009 / .003 / .126. The sources score .910 / .711 / .893 / .921.

#### `strong` on longer texts

Measured 2026-12-24 on five AI-written drafts of 349-390 words, picked before any score was seen: an office move, an incident report, a tour change, a project update and a volunteer guide. Five `standard` runs per draft, DeepSeek V4.1 Flash and Gemini helium in turn, the lowest e5raid score wins, then the meaning check. e5raid is the selector, so only the other three are held out. 0.7.1 reused the 0.7.0 model answers where the prompts were the same.

| Draft | Source | 0.6.0 | 0.7.0 | 0.7.1 |
| --- | --- | --- | --- | --- |
| Office move | 2256: .958 / .735 / 1.000 / 1.000 | 2033: .939 / .735 / 1.000 / 1.000 | 1195: .485 / .265 / .132 / .043 | 1043: .370 / .019 / .012 / .024 |
| Incident report | 2565: .812 / .720 / .841 / .997 | 2237: .866 / .697 / .908 / .964 | 1593: .174 / .638 / .002 / .004 | 1593: .174 / .638 / .002 / .004 |
| Tour change | 1975: .960 / .735 / 1.000 / 1.000 | 1421: .927 / .161 / .007 / .874 | 1189: .795 / .026 / .018 / .823 | 1046: .789 / .036 / .004 / .512 |
| Project update | 2556: .674 / .647 / .999 / .907 | 2490: .177 / .604 / .771 / .044 | 2020: .391 / .032 / .006 / .008 | 1968: .236 / .043 / .132 / .004 |
| Volunteer guide | 2177: .963 / .738 / 1.000 / 1.000 | 1952: .956 / .735 / .999 / 1.000 | 1324: .875 / .739 / 1.000 / 1.000 | 1232: .212 / .034 / .001 / .227 |
| Mean | 2306: .873 / .715 / .968 / .981 | 2027: .773 / .586 / .737 / .776 | 1464: .544 / .340 / .231 / .375 | 1376: .356 / .154 / .030 / .154 |

Cells are characters, then e5raid / SuperAnnotate / fakespot / desklib.

- Source sentences put back by the drift guard explain most of the high scores. The guard put back 13 passages in the five 0.6.0 texts, 7 in the 0.7.0 texts and none in 0.7.1.
- One reader compared all 15 outputs with their sources. 0.7.0 lost the way to ask about the refund in the tour change, a serious error. 0.7.1 has none. 0.6.0 has none, but repeats itself in two texts and keeps whole source paragraphs in three.
- Five drafts, one run of `strong` each: enough for a direction, too few for a rate.

#### Free models, a first look

Measured 2026-12-24 with `light`, one run per text, on s00, s05, s10 and s15 of `short-texts.json`. The screen is not finished: it was planned as six texts per model and all 30 for the best two or three, and the free services ran out of requests first. Four texts show a direction only.

| Model | Texts | Characters | Seconds per text | e5raid / SuperAnnotate / fakespot / desklib | Serious errors |
| --- | --- | --- | --- | --- | --- |
| Source | 4 | 455 | | .911 / .726 / .977 / .999 | |
| gpt-oss-120b | 4 | 274 | 7 | .797 / .014 / .002 / .110 | 0 |
| Command A (03-2025) | 4 | 290 | 8 | .800 / .162 / .018 / .200 | 1 |
| Kimi K2.5 | 4 | 245 | 12 | .761 / .019 / .041 / .205 | 1 |
| DeepSeek V4.1 Flash | 4 | 338 | not measured | .778 / .240 / .239 / .480 | 0 |
| Gemini helium | 4 | 235 | not measured | .714 / .010 / .008 / .247 | 0 |
| Source | 2 (s00, s05) | 432 | | .924 / .729 / .988 / .998 | |
| Gemini 3.1 Flash-Lite | 2 (s00, s05) | 222 | 8 | .862 / .020 / .005 / .112 | 0 |
| Gemini 3.5 Flash-Lite | 2 (s00, s05) | 230 | 23 | .868 / .042 / .136 / .207 | 0 |

- One reader compared every output with its source. Both serious errors are in s10: Command A signed off with "[Clinic Name]", and Kimi K2.5 came back with the phone number masked. Those two outputs were made just before 0.7.1. 0.7.1 has a rule for each, covered by unit tests; neither model has been run on s10 again. The other 14 free-model outputs in the table come out the same in 0.7.1.
- Five more outputs were read and not scored: s15 from both Gemini Flash-Lite models, and s20 from gpt-oss-120b, Command A and Kimi K2.5. Kimi K2.5 turned "may be suspended" into "you're looking at 30 days without borrowing rights", which makes a possible penalty sound certain. The other four kept every fact.
- Smaller faults: gpt-oss-120b wrote one clumsy sentence in s10 and repeated the deadline in s20, and Kimi K2.5 left out in s00 that the booking is for the team lunch.

#### How the prompt and the guard were chosen

Measured 2026-12-24, on outputs made before the last guard fixes of 0.7.0. "New" below means those outputs. Main measure: 26 short AI-written workplace messages (363-543 characters, `short-texts.json` has every source, output, length and score). One `light` run per text and model, 0.6.0 against this version, the same model on both sides. Nothing was selected by score, so all four detectors are held out here. Cells are e5raid / SuperAnnotate / fakespot / desklib means, lower is better.

Tuning texts s00-s06 chose the prompt. All the others were read while the drift guard was fixed, also s20-s25, which were written for this check, so no text is fully unseen. The fixes are general wording rules and their tests use other sentences.

| 26 short texts | Texts | Characters | Under 50 words | Scores |
| --- | --- | --- | --- | --- |
| Source | 26 | 465 | 0 | .898 / .723 / .922 / .969 |
| DeepSeek V4.1 Flash, 0.6.0 | 26 | 379 | 1 | .853 / .307 / .256 / .622 |
| DeepSeek V4.1 Flash, new | 26 | 321 | 6 | .796 / .170 / .081 / .359 |
| Gemini helium, 0.6.0 | 26 | 391 | 1 | .795 / .257 / .307 / .499 |
| Gemini helium, new | 26 | 237 | 19 | .686 / .016 / .032 / .201 |
| DeepSeek V4 Flash, 0.6.0 | 25 | 387 | 0 | .848 / .513 / .380 / .702 |
| DeepSeek V4 Flash, new | 25 | 336 | 2 | .801 / .226 / .207 / .490 |
| Gemma 4 31B, 0.6.0 | 25 | 369 | 3 | .838 / .365 / .282 / .528 |
| Gemma 4 31B, new | 25 | 243 | 14 | .785 / .101 / .049 / .298 |

The last two lack one text, s22: the model did not answer.

Very short text can score low for its length alone, so here are only the texts where both versions have 50 words or more:

| Model | Texts | Characters | 0.6.0 | New |
| --- | --- | --- | --- | --- |
| DeepSeek V4.1 Flash | 20 | 401 to 342 | .846 / .322 / .263 / .632 | .784 / .141 / .091 / .339 |
| Gemini helium | 7 | 431 to 282 | .741 / .280 / .215 / .562 | .653 / .012 / .008 / .131 |
| DeepSeek V4 Flash | 23 | 393 to 344 | .848 / .500 / .367 / .712 | .801 / .215 / .189 / .482 |
| Gemma 4 31B | 11 | 390 to 278 | .837 / .266 / .312 / .439 | .786 / .019 / .029 / .239 |

The six texts written last (s20-s25), new version only unless noted:

| Model | Characters | Under 50 words | Scores |
| --- | --- | --- | --- |
| Source | 458 | 0 | .899 / .715 / .868 / .943 |
| DeepSeek V4.1 Flash, 0.6.0 | 404 | 0 | .850 / .441 / .284 / .664 |
| DeepSeek V4.1 Flash | 345 | 0 | .808 / .166 / .074 / .376 |
| Gemini helium, 0.6.0 | 427 | 0 | .787 / .333 / .228 / .606 |
| Gemini helium | 264 | 3 | .617 / .010 / .007 / .135 |
| Gemini neon, 0.6.0 | 392 | 0 | .819 / .225 / .083 / .450 |
| Gemini neon | 323 | 0 | .782 / .075 / .024 / .435 |
| Claude Sonnet 5.6, low effort | 302 | 1 | .760 / .107 / .060 / .355 |
| Claude Haiku 5.5, low effort | 348 | 0 | .833 / .424 / .178 / .698 |

- The new version scored lower on 20-26 of the 26 texts for the first two models and on 15-22 of the 25 for the other two, per detector. It is no guarantee for a single text.
- The put-back fixes did not raise the means. On s00-s19, DeepSeek V4 Flash went from .789 / .234 / .264 / .489 before them to .789 / .206 / .228 / .454, and Gemma from .783 / .144 / .104 / .372 to .784 / .119 / .051 / .305.
- For scale, 12 openings of human texts cut to about 300 and 450 characters score .814 / .017 / .066 / .365. e5raid calls short human text machine-written too, so on short text it says little.
- These four detectors score any length. Many public ones refuse short input. "Too short to score" is not a human verdict.

`strong` on the six texts written last: five `standard` runs per text, DeepSeek V4.1 Flash and Gemini helium in turn, the lowest e5raid score wins, then the meaning check. e5raid is the selector here, so only the other three are held out. 0.6.0 ran on the first three texts only.

| `strong` | Texts | Characters | Under 50 words | Scores |
| --- | --- | --- | --- | --- |
| Source, s20-s25 | 6 | 458 | 0 | .899 / .715 / .868 / .943 |
| New, s20-s25 | 6 | 260 | 4 | .531 / .011 / .006 / .158 |
| Source, s20-s22 | 3 | 449 | 0 | .885 / .724 / .865 / .991 |
| 0.6.0, s20-s22 | 3 | 359 | 0 | .715 / .270 / .204 / .657 |
| New, s20-s22 | 3 | 245 | 2 | .417 / .015 / .010 / .111 |

- This is a small sample. Three texts show a direction only. In 0.6.0, one of the five runs failed on s20 and two on s21, so it had fewer to pick from.
- These `strong` outputs were made before the last guard fixes. The final 0.7.0 ones for s22-s25 are scored above. Two faults in them led to a fix: "No Meals" with a capital in s23, and two source sentences pasted back in s24 because the guard did not take "8+" for "at least 8".
- Other slips in them: "Tuesday morning" became "Tuesday mornings" (s22), "should be processed within" became "usually within" (s23), and s25 says "so save and unsaved work may be lost". See the later runs below.

Longer texts, listed apart: h00, h01, h03, h06, h08, h10 of `benches/external-sites/texts.json`, one `standard` run per text and model, measured before the last put-back fixes and not repeated.

| 6 longer texts | Characters | Scores |
| --- | --- | --- |
| Source | 961 | .837 / .603 / .240 / .900 |
| DeepSeek V4 Flash, 0.6.0 | 898 | .812 / .350 / .056 / .765 |
| DeepSeek V4 Flash, new | 779 | .795 / .221 / .092 / .475 |
| Gemma 4 31B, 0.6.0 | 847 | .781 / .379 / .089 / .518 |
| Gemma 4 31B, new | 706 | .704 / .034 / .003 / .221 |

Meaning. One reader compared these outputs with their sources. No number or name was wrong, but the shortest writer drops the most. Gemini helium lost "the first day" (s19), the word "deposit" (s16) and a "may" (s25), and made up "for reasons they didn't say" (s10). 0.7.0 has fixed rules for all four, added after the scores above.

- The final outputs are scored in the first table of this section. Replayed on the same model answers, they changed s10, s16 and s19 for helium and none of s00-s19 for DeepSeek V4.1 Flash. Texts s20-s25 were partly written again by the models.
- Helium wrote s10, s16, s19 and s25 three more times each. All 12 kept the day, the deposit and its amount, and none made up a reason. One of the three s25 runs says "save your stuff" and leaves out that unsaved work may be lost. 0.7.1 puts a lost risk back.
- `strong` wrote s22 to s25 once more. The repeats, "No Meals" and "Tuesday mornings" are gone. The s24 text still ends on one formal source sentence, because the rewrite had lost that point.
- Slips in the 0.7.0 helium texts: "shut for work for maintenance" (s22) and "it'll likely take within 10 working days" (s23). In one repeat each with 0.7.1, helium wrote "shut for work" and "should take up to 10 working days". Read its output against the source before sending it.

Which half does the work (tuning texts, Gemma, one run each):

| Prompt | Characters | Scores |
| --- | --- | --- |
| 0.6.0 | 369 | .872 / .659 / .551 / .763 |
| Only cut | 246 | .844 / .129 / .057 / .326 |
| Only plain words | 310 | .859 / .175 / .099 / .453 |
| Both (**shipped**) | 238 | .822 / .119 / .041 / .379 |
| Both, and a new sentence order | 231 | .823 / .210 / .198 / .455 |
| Both, and lists inline as (a) (b) (c) | 268 | .843 / .207 / .221 / .535 |

Cutting gives most of the drop. The last two did not help and are not in the prompt.

Fixed rules (`nab plain`), mean change on earlier `standard` rewrites that a rule touched, no LLM call:

| Rule | Texts | Change |
| --- | --- | --- |
| `default` (cliches, dashes, dates, numbers, words) | 70 | -.024 / -.064 / -.015 / -.040 |
| `numbers` | 31 | -.003 / -.015 / -.022 / -.035 |
| `commas` | 25 | -.003 / -.027 / +.001 / -.016 |
| `plus` ("and" to "+") | 89 | +.019 / -.060 / -.001 / -.067 |
| `marks` | 73 | -.027 / +.022 / +.036 / +.133 |

`plus` and `marks` stay off: detectors disagree on them. On raw AI drafts `default` moves every score by .021 or less.

### tropa-mini as selector

`scorer-tropa.sh` and `scorer-tropa.cmd` run `holdout.py --model tropa`: `wasitaigeneratedcom/tropa-mini-ai-text-detector` (Apache-2.0, about 1.6 GB, max 768 tokens, about 2.7 GB peak memory on macOS). The score is 1 - P(human) over its four classes. To load a local copy of the model folder, set `TROPA_MODEL` to its path.

```sh
nab rewrite --from en --preset strong --scorer benches/detector/scorer-tropa.sh < draft.md
```

tropa-mini is fine-tuned from desklib (its model card and NOTICE say so), so desklib is not a held-out check on text that tropa selected.

It is not the recommended selector. On 6 AI-written workplace texts, 5 `standard` candidates each (`claude-cli`, Sonnet, one run), each scorer picked from the same candidates with the rule `strong` uses:

| Set | desklib P(AI), mean | texts over 0.5 | lost fact tokens (`missingFacts`) | quotes verbatim | selector's own score, mean |
| --- | --- | --- | --- | --- | --- |
| e5raid picks | 0.55 | 4/6 | 1 | 1/1 | e5raid 0.78 |
| tropa picks | 0.72 | 5/6 | 1 | 1/1 | tropa 0.34 |
| First run of each text (no selection) | 0.73 | 5/6 | 1 | 1/1 | - |

The two picked the same candidate for 2 of the 6 texts, and two texts account for the desklib gap. Six texts is a small sample.

On human-written text tropa rarely raises a false alarm. Share of 40 pre-2021 commit messages scored over 0.5: tropa 0/40, desklib 1/40, fakespot 1/40, e5raid 30/40. AUROC against those messages, `standard` output: tropa 0.96, desklib 0.80, e5raid 0.80; skill-pass output: desklib 0.99, tropa 0.96, e5raid 0.91. The human control is commit messages, a different genre from the workplace texts, so these figures do not show how the detectors treat human workplace writing.

If `detector-human.jsonl` (same format) sits in a run directory, `grade.py` adds a `human-control` row. Keep human-written control texts outside the repo and commit only scores.
