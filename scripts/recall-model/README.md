# The model `envai recall` reorders hits with

`envai recall` finds entries by their words (BM25). On a Mac, with the model downloaded
(`envai recall --get-model`), it then reorders the best hundred by meaning, so a question in other
words than the session used still finds it. The model is
[multilingual-e5-small](https://huggingface.co/intfloat/multilingual-e5-small) (MIT, 118M
parameters, 384 dimensions) on Core ML, run on the Neural Engine. This script makes the package
from the published weights; nothing it downloads or produces is committed.

```bash
python3.13 -m venv ~/.cache/envai/convert
~/.cache/envai/convert/bin/pip install --require-hashes --only-binary=:all: -r requirements.txt
~/.cache/envai/convert/bin/python -I convert.py ~/.cache/envai/convert/out
```

- `requirements.txt` pins every package the scripts need, dependencies included, with the
  sha256 of its wheel for Python 3.13 on Apple silicon, so pip refuses anything else.
- Only the pinned revision is downloaded, and a file whose sha256 differs is refused.
- One fixed shape, 1 x 128 tokens: enumerated shapes put every operation on the CPU.
- FP16 with INT8 weights (113 MB instead of 224 MB, the same results); the pooling stays FP32,
  where the CPU otherwise overflows to NaN.
- The script checks the package against PyTorch on the Neural Engine and on the CPU, then zips it
  with `tokenizer.json` and the licence and prints the zip's sha256: the number `envai` pins
  beside the download address in `src/core/recall/model.rs`.
- `golden.json` holds the token ids and vectors PyTorch gives for three texts; envai's tests
  compare the Rust tokenizer and the Core ML output against it when a model is present.

## Tuning on your own sessions

`envai recall --tune` ships `tune.py`, `convert.py` and `requirements.txt` inside the binary and
writes them into its own folder at run time. `tune.py` fine-tunes the pinned base weights on the
question and answer pairs envai mined and masked (in-batch negatives, 128 tokens, at most 800
steps of 64 pairs on the GPU), then calls `convert.build` on the result, so a tuned package is
made and checked exactly like the published one. envai itself then scores both models on the
held-out pairs through Core ML and keeps the new one only if it is clearly better.
