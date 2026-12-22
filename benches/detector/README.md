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

`scorer-e5raid.sh` and `scorer-e5raid.cmd` do the same with `holdout.py --model e5raid`, the e5-small RAID detector (`MayZhou/e5-small-lora-ai-generated-detector`, MIT, about 130 MB, same venv). It is the selector `--preset strong` was tuned with, which leaves desklib as a held-out check on the result. `holdout.py --batch` scores rows with one of its other detectors (`fakespot`, `radar`, `hc3`) for the same purpose.

```sh
nab rewrite --from en --preset strong --scorer benches/detector/scorer-e5raid.sh < draft.md
```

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
