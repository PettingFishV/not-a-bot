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

`scorer-e5raid.sh` and `scorer-e5raid.cmd` do the same with `holdout.py --model e5raid`, the e5-small RAID detector (`MayZhou/e5-small-lora-ai-generated-detector`, MIT, about 130 MB, same venv). It is the selector `--preset strong` was tuned with, which leaves desklib as a held-out check on the result. `holdout.py --batch` scores rows with one of its other detectors (`fakespot`, `superannotate`, `radar`, `hc3`) for the same purpose. `superannotate` is `SuperAnnotate/ai-detector` (about 1.4 GB; its SAIPL licence limits use, read it on the model page first).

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
