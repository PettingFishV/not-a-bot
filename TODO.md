# TODO

## Try the detector and rewriting sites one of our networks blocks

All sites below were tried from a second network on 2026-12-22 and 2026-12-23, using free sign-ups. Results are in `benches/external-sites/README.md`. **No site qualifies for `nab`.**

**Goal:** find free sites that help lower AI-detector scores. "Free" means usable after a free sign-up, with no payment.

**Rewriting sites (try first).** Does the output pass a detector?


- [x] Undetectable, Netus, NoteGPT, SemiHuman, `humanize.io`: AI drafts still score as AI
- [x] Humanize AI Pro, AIHumanize, Walter Writes, Decopy, JustDone, HIX, Phrasly, Monica, StealthWriter: rejected for serious errors
- [x] WriteHuman: best wording, but Originality calls `h07` and `h11` AI and GPTZero calls `h11` and `h04` 100% AI; the 3 free requests are used up
- [x] Five open rewriting models, 20 rewrites: all 100% AI on GPTZero
- [x] QuillBot: free output stops at 125 words, so only `mail20` fits; it passed GPTZero
- [x] Quota too small for one test text: Wordtune, LanguageTool, BypassGPT
- [x] Behind payment or a CAPTCHA: Smodin, Grubby, Paraphraser.io, Humbot
- Editpad is gone (redirects to iLoveNote)

**Detector sites.** What do they say about the same texts, and is there a free API or request we can call from a script?

- [x] ZeroGPT, Sapling, isgen: passed the 2 human texts, browser only
- [x] Hugging Face RADAR: scriptable, but calls AI drafts human
- [x] Copyleaks, Originality, Winston, Grammarly: told the 2 human texts from the AI ones, though Winston gave `homebrew5` only 63% human; free quotas are small
- [ ] Fast-DetectGPT (`fastdetect.net`): TCP connect to 443 still fails on 2026-12-23; retry if it comes back
- [x] Winston: has a REST API with 2,000 free credits and no card (`dev.gowinston.ai`); not called yet
- Gone or no text tool: Writer, ContentDetector.ai, Hive (demo is image, video and audio only)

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
