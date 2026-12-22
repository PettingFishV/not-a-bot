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

- Small samples, one detector, one run each. Pangram has not been run on the human-source texts.
- Three of the human sources are old public emails and commits that GPTZero may have trained on. The other two are forum comments from November and December 2026.
- The notes were written in deliberately different words, which left some odd phrasing. That may have helped the score.
