# TODO

## Try the detector and rewriting sites one of our networks blocks

These sites could not be opened from the main development machine, so nobody has tested them. They need a machine on another network. Everything else is being tested on the main machine.

**Goal:** find free sites that help lower AI-detector scores. "Free" means usable after a free sign-up, with no payment.

**Rewriting sites (try first).** Does the output pass a detector?

- [ ] QuillBot, Undetectable, StealthWriter, WriteHuman, Walter Writes, Phrasly, HIX, Smodin
- [ ] BypassGPT, Netus, AIHumanize (`aihumanize.io`), Humanize AI Pro (`humanizeai.pro`), SemiHuman, Wordtune
- [ ] Paraphraser.io, NoteGPT, Monica, JustDone, Decopy, LanguageTool, Editpad, Humbot, Grubby, `humanize.io`

**Detector sites.** What do they say about the same texts, and is there a free API or request we can call from a script?

- [ ] Copyleaks, ZeroGPT, Sapling (free API key), Winston (free API key), Originality
- [ ] Grammarly, Writer, isgen, ContentDetector.ai
- [ ] Hive (`hivemoderation.com`) and Fast-DetectGPT (`fastdetect.net`): the connection failed, cause not confirmed
- [ ] Detector demos on Hugging Face Spaces (`*.hf.space`)

### How to test

1. Use `benches/external-sites/texts.json`. Keys are `src/*` (AI draft), `skill/*` (our skill's rewrite), `human/*` (public commit messages from before 2021, and two public Enron emails) and `from-human/*` (Sonnet with our skill, writing from notes on the matching `human/*` text).
2. Detector site: run `human/homebrew2`, `human/homebrew5`, `src/h07`, `skill/h07`, `src/h11`, `skill/h11`, then all three `from-human/*`. Drop the site if it calls the human texts AI.
3. Rewriting site: feed it `skill/h07`, `skill/h11` and `skill/h04`, plus `from-human/mail20` (GPTZero: 95% mixed) and `from-human/mail5` (36% AI), then check the output on GPTZero and Pangram.
4. Record for each site: scores, free quota, login needed or not, CAPTCHA or not, and the request behind the button if a script can call it.

### Baseline to beat (2026-12-22)

GPTZero called all 32 machine texts 100% AI: 8 AI drafts and 8 each from the skill, `--preset light`, and the skill followed by a local rewrite model. It called all 4 human texts 100% human. Pangram gave the skill and `light` "AI" on the one text tried for each. Low local detector scores did not carry over: one text scored 0.01 on desklib and 100% AI on both sites. Judge a site by GPTZero and Pangram, not by local scores.

These are all AI-drafted scenarios. Text that starts from a person's own message behaves differently: see `benches/external-sites/README.md`.

### Rules

- Reject a rewrite with a serious error: a wrong number, name, date or amount; a reversed meaning; a dropped deadline, condition or required action; an invented claim or promise. Small losses and changes of tone are fine.
- Send only the fictional or public texts above.
- Do not automate CAPTCHAs.
- Add a site to `nab` only if it beats the baseline on all 3 texts and then on new ones.
