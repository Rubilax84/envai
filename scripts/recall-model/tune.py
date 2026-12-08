"""Fine-tunes the model `envai recall` reorders hits with on the user's own sessions.

    tune.py <train.jsonl> <out-dir>

`envai recall --tune` writes this file, convert.py and requirements.txt into its own folder and
runs it there with `python -I`. Each line of <train.jsonl> is {"q": question, "p": the entry that
answered it}, already masked by envai. The pinned base weights are fine-tuned on the GPU with the
in-batch-negatives (MNRL) loss, at the same 128 tokens and "query: " / "passage: " prefixes envai
embeds with, then converted to Core ML by convert.build into <out-dir>/package. Nothing leaves
the computer; envai deletes the pairs and the PyTorch weights when this returns.
"""
import json, random, sys, time
from pathlib import Path

# -I leaves the script's folder off sys.path; it is envai's own 0700 folder, so convert.py is read from it.
sys.path.insert(0, str(Path(__file__).resolve().parent))

import torch  # noqa: E402
from transformers import AutoModel, AutoTokenizer  # noqa: E402

import convert  # noqa: E402

BATCH = 64
MAX_STEPS = 800
LEARNING_RATE = 3e-5
WARMUP_SHARE = 0.05
# Cosine similarities times this are the logits of the in-batch softmax (sentence-transformers' MNRL default).
SCALE = 20.0
SEED = 0
LOG_EVERY = 50
DEVICE = "mps"


def main(train_path: Path, out: Path):
    if not torch.backends.mps.is_available():
        raise SystemExit("no Metal GPU (MPS) for PyTorch on this Mac")
    torch.manual_seed(SEED)
    folder = convert.fetch()
    tok = AutoTokenizer.from_pretrained(folder)
    embed = convert.MeanEmbed(AutoModel.from_pretrained(folder)).to(DEVICE)
    with open(train_path, encoding="utf-8") as lines:
        pairs = [json.loads(line) for line in lines]
    random.Random(SEED).shuffle(pairs)
    steps = min(len(pairs) // BATCH, MAX_STEPS)
    if steps == 0:
        raise SystemExit(f"{len(pairs)} pairs are fewer than one batch of {BATCH}")
    train(embed, tok, pairs, steps)
    weights = out / "weights"
    embed.model.to("cpu").save_pretrained(weights)
    convert.build(weights, folder, out / "package")


def train(embed, tok, pairs, steps):
    optimiser = torch.optim.AdamW(embed.parameters(), lr=LEARNING_RATE)
    warm = max(1, int(steps * WARMUP_SHARE))
    schedule = torch.optim.lr_scheduler.LambdaLR(
        optimiser, lambda s: min(1.0, (s + 1) / warm) * max(0.0, (steps - s) / steps))
    labels = torch.arange(BATCH, device=DEVICE)
    embed.train()
    started = time.time()
    for step in range(steps):
        batch = pairs[step * BATCH:(step + 1) * BATCH]
        queries = encode(embed, tok, ["query: " + pair["q"] for pair in batch])
        passages = encode(embed, tok, ["passage: " + pair["p"] for pair in batch])
        loss = torch.nn.functional.cross_entropy(queries @ passages.T * SCALE, labels)
        loss.backward()
        optimiser.step()
        schedule.step()
        optimiser.zero_grad()
        if step % LOG_EVERY == 0 or step == steps - 1:
            print(f"step {step + 1}/{steps}  loss {loss.item():.3f}  {time.time() - started:.0f}s", flush=True)
    embed.eval()


def encode(embed, tok, texts):
    enc = tok(texts, padding=True, truncation=True, max_length=convert.SEQ, return_tensors="pt")
    return embed(enc["input_ids"].to(DEVICE), enc["attention_mask"].to(DEVICE))


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]))
