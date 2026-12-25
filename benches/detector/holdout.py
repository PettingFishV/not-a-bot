#!/usr/bin/env python3
"""Hold-out AI-text detectors for re-checking text selected with desklib (detect.py).

Text picked by one detector can carry that detector's blind spots, so a selection
result only counts if a detector that took no part in it agrees.

Usage: .venv/bin/python holdout.py --batch rows.jsonl --out scored.jsonl [--model fakespot]
       echo text | .venv/bin/python holdout.py --stdin [--model hc3]   # last stdout line = p_ai
Several names joined by commas ("e5raid,fakespot") give the mean of their scores, one model in memory at a time.
TROPA_MODEL=<dir> loads tropa from a local copy instead of the Hugging Face id.
Rows need a "text" field; every other field is copied through, plus "p_ai" and "detector".
"""
import argparse, json, os, re, sys
from html import unescape
from types import SimpleNamespace

MODELS = {
    # name: (repo, index of the AI label)
    # RoBERTa-base, Fakespot/Mozilla 2025, Apache-2.0.
    "fakespot": ("fakespot-ai/roberta-base-ai-text-detection-v1", 1),
    # RoBERTa-large trained adversarially against a paraphraser (RADAR, NeurIPS 2023); index 0 = AI per its demo.
    "radar": ("TrustSafeAI/RADAR-Vicuna-7B", 0),
    # e5-small LoRA on RAID-train, MIT.
    "e5raid": ("MayZhou/e5-small-lora-ai-generated-detector", 1),
    # RoBERTa-base on HC3 (ChatGPT, 2023). Scores every corpus source as human; kept only as a record.
    "hc3": ("Hello-SimpleAI/chatgpt-detector-roberta", 1),
    # DeBERTa-v3-large fine-tuned from desklib (so desklib is not independent of it), Apache-2.0.
    # Four classes, 0 = human: p_ai = 1 - P(human).
    "tropa": ("wasitaigeneratedcom/tropa-mini-ai-text-detector", 0),
    # RoBERTa-large with one output, SuperAnnotate licence (saipl). Trained with label smoothing: AI text tops out near 0.73.
    "superannotate": ("SuperAnnotate/ai-detector", 0),
}


def clean_text(t):
    """Fakespot's recommended preprocessing (utils.py in the model repo): strip markdown, one line."""
    t = re.sub(r"```.*?```", "", t, flags=re.DOTALL)
    t = re.sub(r"`[^`]*`", "", t)
    t = re.sub(r"!\[.*?\]\(.*?\)", "", t)
    t = re.sub(r"\[([^\]]+)\]\(.*?\)", r"\1", t)
    t = re.sub(r"(\*\*|__)(.*?)\1", r"\2", t)
    t = re.sub(r"(\*|_)(.*?)\1", r"\2", t)
    t = re.sub(r"#+ ", "", t)
    t = re.sub(r"^>.*$", "", t, flags=re.MULTILINE)
    t = re.sub(r"^(\s*[-*+]|\d+\.)\s+", "", t, flags=re.MULTILINE)
    t = re.sub(r"^\s*[-*_]{3,}\s*$", "", t, flags=re.MULTILINE)
    t = re.sub(r"\|.*?\|", "", t)
    t = re.sub(r"<.*?>", "", t)
    t = unescape(t)
    for c in "\n\t\r":
        t = t.replace(c, " ")
    t = t.replace(" ,", ",")
    return re.sub(" +", " ", t).strip()


def load_superannotate(repo):
    """Custom head on the first token; config.json names no model type, so the encoder config is spelled out."""
    import torch.nn as nn
    from huggingface_hub import hf_hub_download
    from safetensors.torch import load_file
    from transformers import RobertaConfig, RobertaModel

    class SuperAnnotateModel(nn.Module):
        def __init__(self):
            super().__init__()
            self.roberta = RobertaModel(RobertaConfig(
                vocab_size=50265, hidden_size=1024, num_hidden_layers=24, num_attention_heads=16,
                intermediate_size=4096, max_position_embeddings=514, type_vocab_size=1,
                layer_norm_eps=1e-5), add_pooling_layer=False)
            self.dense = nn.Linear(1024, 1)

        def forward(self, **enc):
            return SimpleNamespace(logits=self.dense(self.roberta(**enc)[0][:, 0]))

    model = SuperAnnotateModel()
    model.load_state_dict(load_file(hf_hub_download(repo, "model.safetensors")))
    return model


def load_tropa(path):
    """The model's custom head (mean pooling, linear layer), which no Auto class loads."""
    import torch.nn as nn
    from transformers import AutoConfig, AutoModel, PreTrainedModel

    class TropaModel(PreTrainedModel):
        config_class = AutoConfig

        def __init__(self, config):
            super().__init__(config)
            self.model = AutoModel.from_config(config)
            self.classifier = nn.Linear(config.hidden_size, config.detector_num_labels)
            self.init_weights()

        def forward(self, input_ids, attention_mask=None, **kwargs):
            hidden = self.model(input_ids, attention_mask=attention_mask)[0]
            mask = attention_mask.unsqueeze(-1).float()
            return SimpleNamespace(logits=self.classifier((hidden * mask).sum(1) / mask.sum(1)))

    return TropaModel.from_pretrained(path)


def scorer(name):
    import torch
    if not hasattr(torch.jit, "script"):  # gone in newer torch; transformers<5 decorates DeBERTa with it
        torch.jit.script = lambda f, *a, **k: f
    from transformers import AutoTokenizer, AutoModelForSequenceClassification
    dev = torch.device("cuda" if torch.cuda.is_available() else "mps" if torch.backends.mps.is_available() else "cpu")
    repo, label = MODELS[name]
    if name == "tropa":
        repo = os.environ.get("TROPA_MODEL") or repo
        load, max_len = load_tropa, 768
    elif name == "superannotate":
        load, max_len = load_superannotate, 512
    else:
        load, max_len = AutoModelForSequenceClassification.from_pretrained, 512
    tok = AutoTokenizer.from_pretrained(repo)
    model = load(repo).to(dev).eval()

    def score(text):
        enc = tok(clean_text(text) if name == "fakespot" else text, truncation=True, max_length=max_len,
                  return_tensors="pt").to(dev)
        with torch.no_grad():
            logits = model(**enc).logits
            p = (torch.sigmoid(logits) if name == "superannotate" else torch.softmax(logits, dim=-1))[0, label].item()
        return round(1 - p if name == "tropa" else p, 4)
    return score


def mean_scores(names, texts):
    """Mean P(AI) of each text over the named detectors, loaded one after the other."""
    import gc
    rows = []
    for name in names:
        if name == "desklib":
            import detect
            rows.append(detect.score([t.strip() for t in texts]))
            detect._cache.clear()
        else:
            score = scorer(name)
            rows.append([score(t) for t in texts])
            del score
        gc.collect()
    return [round(sum(ps) / len(ps), 4) for ps in zip(*rows)]


def model_names(value):
    names = [n.strip() for n in value.split(",") if n.strip()]
    known = sorted([*MODELS, "desklib"])
    bad = [n for n in names if n not in known]
    if bad or not names:
        raise argparse.ArgumentTypeError(f"unknown model {', '.join(bad) or value!r}; use {', '.join(known)}")
    return names


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--model", type=model_names, default="fakespot", metavar="NAME[,NAME...]")
    g = ap.add_mutually_exclusive_group(required=True)
    g.add_argument("--batch")
    g.add_argument("--stdin", action="store_true")
    ap.add_argument("--out")
    a = ap.parse_args()
    if a.stdin:
        # nab names a file with every candidate; answer them all from this one model load.
        batch = os.environ.get("NOT_A_BOT_SCORER_BATCH")
        if batch:
            with open(batch, encoding="utf-8") as f:
                ps = mean_scores(a.model, [json.loads(l)["text"] for l in f if l.strip()])
            print(f"not-a-bot-batch {len(ps)}")
            print(*ps, sep="\n")
            return
        print(mean_scores(a.model, [sys.stdin.buffer.read().decode("utf-8-sig")])[0])
        return
    if not a.out:
        sys.exit("--batch needs --out")
    rows = [json.loads(l) for l in open(a.batch, encoding="utf-8") if l.strip()]
    label = ",".join(MODELS[n][0] if n in MODELS else n for n in a.model)
    with open(a.out, "w", encoding="utf-8") as f:
        for r, p in zip(rows, mean_scores(a.model, [r["text"] for r in rows])):
            f.write(json.dumps({**r, "p_ai": p, "detector": label}, ensure_ascii=False) + "\n")
    print(f"scored {len(rows)} rows with {label}", file=sys.stderr)


if __name__ == "__main__":
    main()
