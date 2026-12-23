# GPTZero results by source of the text (2026-12-22)

`texts.json` holds AI-drafted scenarios plus a few human commit messages. Everything we tried on the AI-drafted scenarios scored 100% AI on GPTZero. Text that started from a person's message mostly passed, even when a model wrote the final wording.

Scores are GPTZero's AI / mixed / human percentages, one run per text.

| Source | Final wording | Result |
|---|---|---|
| AI-drafted scenario | skill, `light`, skill + humanizer-12b (8 each) | all 100 / 0 / 0 |
| AI-drafted scenario | Claude, rewritten from notes (3), with human emails as samples (3) | all 100 / 0 / 0 |
| AI-drafted scenario | Mistral-7B base model, continued from notes (3) | all 100 / 0 / 0 |
| Human email | Sonnet, spelling and grammar only (2) | both 0 / 0 / 100 |
| Human email | Sonnet with the skill (2) | both 0 / 0 / 100 |
| Notes on a human text | Mistral-7B base model (3) | all 0 / 0 / 100 |
| Notes on a human text | Sonnet with the skill (5) | 0 / 0 / 100 (2), 36 / 0 / 64, 54 / 0 / 46, 5 / 95 / 0 |
| Notes on a human text | Sonnet, plain prompt (2) | both 0 / 0 / 100 |

## What this suggests

- Start from the person's own draft or notes. Editing an AI draft did not lower the score in any test.
- The current test set only covers AI-drafted scenarios, so it cannot show how the tool does on a person's own text. New tests need both kinds.
- The skill did not beat a plain prompt on the two texts where both ran: it tied on one and scored worse on the other (54% against 0% AI).

## Limits

- Small samples, one detector, one run each. Pangram has only been run on `mail20` (mixed) and `mail5` (human).
- Three of the human sources are old public emails and commits that GPTZero may have trained on. The other two are forum comments from November and December 2026.
- The notes were written in deliberately different words, which left some odd phrasing. That may have helped the score.

# Pangram on emails written from human notes, by skill rule group (2026-12-23)

Real public emails (AESLC, 81 to 85 words) were turned into notes, and Sonnet wrote each email back from the notes. The skill arms use `SKILL.md` alone; each `no_*` arm drops one group of its sections. Every scan came back marked "short text, less accurate". Texts and scores are in `pangram-rule-groups.json`. "Mixed" means only the label was read.

| Arm | `aeslc-14` | `aeslc-30` | `aeslc-49` | `aeslc-66` | `aeslc-97` |
|---|---|---|---|---|---|
| human original | human | human | human | - | - |
| plain prompt | human | human | 48% AI | mixed | - |
| full skill | human | human | 89% AI, 38% AI (two samples) | 48% AI | human |
| no opening section | - | - | 50% AI | - | - |
| no Invariants | - | - | 48% AI | - | - |
| no Process | - | - | 36% AI | - | - |
| no Register, no Leave alone | - | - | human | mixed | - |
| no "How to write it" | - | - | human | human | - |

- The skill and the plain prompt land in the same place: both pass on `aeslc-14` and `aeslc-30`, both are flagged on `aeslc-49` and `aeslc-66`.
- "How to write it" is the only group whose removal passed on both flagged texts. That is a lead, not a result: two samples of the same skill prompt on `aeslc-49` differ by 51 points.
- Dropping it also cost quality: the `aeslc-49` email says Shona is the recruit, which the notes do not state, and the `aeslc-66` subject line is in bold.
- No rule was changed. The next test is full skill against no "How to write it" on new texts, two samples each.
- The GPTZero gap from 2026-12-22 (54% against 0% AI) was not retested: the monthly quota was used up.

# Free rewriting and detector sites (2026-12-22 and 2026-12-23)

No free site passes on all three AI drafts (`h07`, `h11`, `h04`). WriteHuman `h04` passed Originality (8) and ZeroGPT (0) and scored 100 / 0 / 0 on GPTZero; it has no Pangram score. The two short emails, which started from a person's text, are easier: some sites moved them to human.

Sites were tried first without an account, then with a free Google sign-up. Nothing was paid, no card was added and no CAPTCHA was solved. One run per text. Rewrites are in `blocked-sites-outputs.json`, keyed `site/text`.

## Scores that are valid

GPTZero ran signed in, one new document per text, with human control `human/homebrew2` at 0 / 0 / 100 and `from-human/mail20` at 4 / 96 / 0 (5 / 95 / 0 the day before). GPTZero scores from the 2026-12-22 run without an account are void: the site stops scanning after a few texts and keeps showing the old result. Copyleaks and ZeroGPT are AI percent. Originality is "Likely AI" percent. A dash means not run or no result.

| Rewrite | GPTZero AI / mixed / human | Pangram | Originality | Copyleaks | ZeroGPT |
|---|---|---|---|---|---|
| before: `skill/h07` | 100 / 0 / 0 | - | 95 | 100 | 100 |
| before: `skill/h11` | 100 / 0 / 0 | - | 92 | 100 | 100 |
| before: `skill/h04` | 100 / 0 / 0 | - | 92 | 100 | 100 |
| before: `from-human/mail20` | 4 / 96 / 0 | mixed | - | 100 | 87.4 |
| before: `from-human/mail5` | 36 / 0 / 64 | human | 6 | 100 | 0 |
| Netus `h07` | - | AI | - | 100 | 100 |
| Netus `h11` | - | AI | - | 100 | 100 |
| Netus `h04` | 100 / 0 / 0 | AI | 88 | 0 | 0 |
| Netus `mail20` | 0 / 0 / 100 | human | 2 | 0 | 0 |
| Netus `mail5` | 0 / 0 / 100 | human | 8 | 0 | 0 |
| WriteHuman `h07` | - | - | 91 | - | 0 |
| WriteHuman `h11` | 100 / 0 / 0 | - | 86 | - | 100 |
| WriteHuman `h04` | 100 / 0 / 0 | - | 8 | - | 0 |
| QuillBot `mail20` | 0 / 0 / 100 | - | - | - | 0 |
| Undetectable `h07` | 100 / 0 / 0 | AI | 96 | - | 100 |
| Undetectable `mail20` | - | mixed | - | 0 | 77.2 |
| Undetectable `mail5` | - | mixed | - | - | 100 |

ZeroGPT only: NoteGPT, Undetectable, JustDone and StealthWriter scored 100 on all of `h07`, `h11` and `h04`; SemiHuman and Humanize.io scored 100 on `h07`, the only text run. On the emails, NoteGPT and StealthWriter scored 0 on both, and JustDone scored 100 on `mail5`.

ZeroGPT and Copyleaks each passed rewrites that GPTZero and Pangram called AI (Netus `h04`), so a pass there proves little.

## Rewriting sites

| Site | Free quota seen | Text quality | Verdict |
|---|---|---|---|
| Netus (`netus.ai`) | 3 texts a day without an account; 50 credits on sign-up, 1 per 10 words | broken grammar, stray filler ("You know"), changed a direct quote in `h07`, "by December 23" became "before December 23" in `h11` | fails the AI drafts |
| WriteHuman (`writehuman.ai`) | 3 requests signed in, 250 words each | the best wording of the group; changed a direct quote in `h07`, dropped "root cause unknown" in `h11` | fails all three: `h07` on Originality, `h11` and `h04` on GPTZero |
| QuillBot (`quillbot.com`) | 125 words a request; longer output is scrambled | `mail20` faithful | only `mail20` fits the cap; AI drafts not testable |
| NoteGPT (`notegpt.io`) | 15 a month | the most faithful on all 5; small edits, adds notes about its changes | fails the AI drafts on ZeroGPT |
| StealthWriter (`stealthwriter.ai`) | daily limit (count not shown), 1,000 words | invented "Monday" for November 13, repeated and contradicted a step in `h04`, broken sentences in `h07` | reject |
| Undetectable (`undetectable.ai`) | 5 texts without an account, default model | wordier, mostly faithful; `h11` dropped "manually" from issuing the certificate, `mail5` turned sent faxes into received ones | fails the AI drafts |
| JustDone (`justdone.com`) | 4 texts without an account | `mail5` changed a possible complaint call into "should EES ever receive a complaint" | reject |
| SemiHuman (`semihuman.ai`) | 250 words a year | `h07` faithful | fails `h07` on ZeroGPT; quota too small |
| Humanize.io | 200 words | `h07` changed the quote | fails `h07` on ZeroGPT; quota too small |
| HIX Bypass (`hixbypass.com`) | 1 text, then sign-up | `h07` got the outage time wrong | reject |
| Phrasly (`phrasly.ai`) | 1 text a day | `h07` changed the quote and invented a reason for the wait | reject |
| Monica (`monica.im`) | 250 words a request | `h07` garbled the quote | reject |
| Humanize AI Pro (`humanizeai.pro`) | 5 texts, no login | `h07` cut mid-sentence, `mail5` lost its last lines | reject |
| AIHumanize (`aihumanize.io`) | 5 texts, no login, 200 words each | `h04` lost the 0.5% threshold; `h07` says certificates "expire automatically" | reject |
| Decopy (`decopy.ai`) | 5 texts, no login | `h07` changed 2:14 to "around 2 a.m.", `h04` dropped `<ID>` | reject |
| Walter Writes (`walterwrites.ai`) | 5 texts, no login | invented claims in `h07`; `h11` moved the handover to "tomorrow" | reject |
| Humbot (`humbot.ai`) | 200 words, 100 a request | no output: check-in dialog and reCAPTCHA | not tested |
| Wordtune (`app.wordtune.com`) | 10 a day, one sentence each | not run; `h07` has 14 sentences | quota too small |
| LanguageTool | 3 paraphrasings, one sentence each | not run | quota too small |
| BypassGPT (`bypassgpt.ai`) | 80 words a request | not run | quota too small |
| Smodin, Grubby | preview or blurred output only | not run | paid |
| Paraphraser.io | reCAPTCHA on every run | not run | CAPTCHA |
| Editpad | redirects to iLoveNote | not run | gone |

Requests seen behind the buttons, none called from a script: Netus `POST be.k8s.app.netus.ai/api/v1/public/ai-bypass`; WriteHuman `POST /api/humanize/session`, `/prepare`, `/api/humanize`; JustDone `POST /api/v1/text/rephrase`; Decopy `POST api.decopy.ai/api/decopy/ai-humanizer/create-job`; HIX and Humanize.io `POST /api/trpc/byPass.generate`, then `byPass.retrieval`; Walter Writes `POST /wp-json/walter/v1/humanize`.

## Detector sites

AI score in percent. Winston reports a human score, shown here as 100 minus that number.

| Text | ZeroGPT | Sapling | isgen | Copyleaks | Originality | Winston | Grammarly |
|---|---|---|---|---|---|---|---|
| `human/homebrew2` | 0 | 0.3 | 0 | 0 | 3 | 0 | 0 |
| `human/homebrew5` | 0 | 0.3 | 0 | 0 | 3 | 37 | 0 |
| `src/h07` | 100 | 99.7 | 100 | 100 | 96 | 100 | - |
| `skill/h07` | 100 | 99.4 | 100 | 100 | 95 | 100 | 100 |
| `src/h11` | 100 | 90.9 | 100 | 100 | 87 | 100 | - |
| `skill/h11` | 100 | 96.2 | 100 | 100 | 92 | 100 | - |
| `from-human/homebrew2` | 100 | 85.0 | 100 | - | - | - | - |
| `from-human/mail20` | 87.4 | 63.5 | 100 | 100 | - | - | - |
| `from-human/mail5` | 0 | 14.1 | 0 | 100 | 6 | - | - |

Two human texts is a small control, and both are public commit messages a detector may have trained on. Originality returned nothing for `mail20` (88 words) and `homebrew2` (105 words).

| Site | Free quota seen | Script access | Verdict |
|---|---|---|---|
| ZeroGPT | no limit met | `api.zerogpt.com/api/detect/detectText` answers 403 "Please make a purchase" | usable in a browser |
| Copyleaks | about 15 scans without an account, then "scan limit reached" | the page passes a Turnstile check, not tried | usable in a browser |
| Originality | 50 credits on sign-up, 1 per 100 words | not tried | usable in a browser, once |
| Winston (`gowinston.ai`) | 2,000 credits for 14 days, 1 per word, 500 characters minimum | REST API at `dev.gowinston.ai`: its sign-in page offers 2,000 free credits, no card; no key was made | usable in a browser; weak on `homebrew5` |
| Grammarly | 3 scans a day signed in | none | too few scans |
| Sapling | 10 checks a day, 5,000 characters | `POST /api/v1/aidetect`; the page says API access is paid | usable in a browser |
| isgen | no limit met | not recorded | usable in a browser |
| GPTZero | 10,000 words a month signed in, 1 credit per word | not tried | main judge |
| Pangram | 20 credits a day without an account, 1 per 100 words | not tried | main judge |
| RADAR (`trustsafeai-radar-ai-text-detector.hf.space`) | no limit met | `POST /call/predict` with `{"data":[text]}`, then `GET /call/predict/<event_id>` | drop: calls AI drafts human |
| Writer, ContentDetector.ai, Hive | no text tool left | none | gone |
| Fast-DetectGPT (`fastdetect.net`) | TCP connect to port 443 fails | not tried | unreachable |

RADAR scored 30 and 1 on the two human texts, but only 3, 5, 38 and 17 on the four AI-drafted ones.

## Outcome

Nothing was added to `nab`. No site beat the baseline on all three AI drafts, and the sites that moved the emails to human either damage the text (Netus) or cap it at 125 words (QuillBot, one text). This matches the first section: the source of the text matters more than the rewriting tool.

# Rewrites of AI drafts on GPTZero (2026-12-23)

Every rewrite of an AI draft scanned here scored 100 / 0 / 0 (AI / mixed / human), whichever model or site wrote it. Signed in, one scan per text. The human controls `human/mail5` and `human/homebrew3` scored 0 / 0 / 100.

| Rewriter | Texts scanned | GPTZero |
|---|---|---|
| HIP, 8 or 10 rounds with a fact gate | `h07` (2), `h11`, `h04`, `h05`, `h09` | 6 of 6 at 100 / 0 / 0 |
| `jialinyyzz/humanizer` (12B) | `h07`, `h04`, `h05`, `h11`, `h09` | 5 of 5 at 100 / 0 / 0 |
| `wiltodelta/ai-text-humanizer` (12B) | `h07`, `h05` | 2 of 2 at 100 / 0 / 0 |
| `abacusai/Smaug-Humanizer` (12B) | `h07`, `h11`, `h04`, `h05`, `h02` | 5 of 5 at 100 / 0 / 0 |
| `abacusai/Smaug-Humanizer-Dial` (9B) | `h07`, `h09` | 2 of 2 at 100 / 0 / 0 |
| Commercial free tiers: WriteHuman, Undetectable, StealthWriter, Walter Writes | `h04` and `h11`; `h07`; `h07`; `h04` | 5 of 5 at 100 / 0 / 0 |

- The open models rewrote `src/*`; the sites rewrote `skill/*`.
- Low scores elsewhere did not carry over: two of the HIP texts scored 0.04 and 0.02 on desklib.
- One of the 6 HIP texts, an `h07`, had a scrambled meaning, and still scored 100% AI.
- The four newer models (all but HIP) have no Pangram score: the daily credits were used up.
- One scan per text on a small set. Other texts and later versions of GPTZero are untested.
