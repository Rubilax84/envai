"""Makes the model `envai recall` reorders hits with: multilingual-e5-small on Core ML.

    convert.py <out-dir>

Downloads the pinned revision, refuses any file whose sha256 differs, traces the model with mean
pooling and L2 normalisation, converts it to a fixed-shape (1 x 128 tokens) FP16 ML program for the
CPU and the Neural Engine with INT8 weights, checks it against PyTorch on both compute units, and
zips the package with its tokenizer and licence. Nothing it downloads or makes is committed.
`envai recall --tune` ships this file and calls `build` on the weights it fine-tuned.
"""
import hashlib, shutil, sys, zipfile
from pathlib import Path

import coremltools as ct
import coremltools.optimize.coreml as cto
import numpy as np
import torch
from huggingface_hub import hf_hub_download
from transformers import AutoModel, AutoTokenizer

REPO = "intfloat/multilingual-e5-small"
REVISION = "614241f622f53c4eeff9890bdc4f31cfecc418b3"
SHA256 = {
    "model.safetensors": "1a55775f53449dac10a2bcbc312469fac40b96d53198c407081a831f81c98477",
    "tokenizer.json": "0b44a9d7b51c3c62626640cda0e2c2f70fdacdc25bbbd68038369d14ebdf4c39",
    "config.json": "69137736cab8b8903a07fe8afaafdda25aac55415a12a55d1bffa9f581abf959",
}
ID = "multilingual-e5-small-614241f-int8"
SEQ = 128
# Summed over 128 tokens these overflow FP16 on the CPU (NaN), so they stay FP32.
FP32_OPS = {"reduce_sum", "real_div", "l2_norm", "reduce_l2_norm", "sqrt", "maximum"}
MIN_COSINE = 0.999
CHECK = [
    "query: how to turn on the language server for TypeScript",
    "passage: Порог автосжатия контекста задаётся в настройках профиля, строка 300k игнорируется.",
    "passage: cargo clippy --all-targets -- -D warnings",
]
LICENSE = f"""The model in this package is {REPO} (revision {REVISION}),
https://huggingface.co/{REPO}, published under the MIT licence, converted to Core ML
by envai's scripts/recall-model/convert.py.

MIT License

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
associated documentation files (the "Software"), to deal in the Software without restriction,
including without limitation the rights to use, copy, modify, merge, publish, distribute,
sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or
substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT
NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES
OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN
CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
"""


def fetch():
    paths = {}
    for name, want in SHA256.items():
        path = Path(hf_hub_download(REPO, name, revision=REVISION))
        got = hashlib.sha256(path.read_bytes()).hexdigest()
        if got != want:
            raise SystemExit(f"refusing {name}: sha256 {got}, pinned {want}")
        paths[name] = path
    return paths["model.safetensors"].parent


class MeanEmbed(torch.nn.Module):
    """input_ids + attention_mask -> the L2-normalised mean of the token vectors, the model's own pooling."""

    def __init__(self, model):
        super().__init__()
        self.model = model

    def forward(self, input_ids, attention_mask):
        hidden = self.model(input_ids=input_ids, attention_mask=attention_mask).last_hidden_state
        weight = attention_mask.unsqueeze(-1).to(hidden.dtype)
        return torch.nn.functional.normalize((hidden * weight).sum(1) / weight.sum(1).clamp(min=1), dim=-1)


def main(out: Path):
    folder = fetch()
    staging = out / ID
    build(folder, folder, staging)
    archive = out / f"envai-recall-{ID}.zip"
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as zf:
        for path in sorted(staging.rglob("*")):
            if path.is_file():
                zf.write(path, path.relative_to(out))
    print(archive, hashlib.sha256(archive.read_bytes()).hexdigest())


def build(weights: Path, tokenizer: Path, staging: Path):
    """The checked package in `staging` from `weights` (config.json, model.safetensors) and the
    tokenizer.json in `tokenizer`."""
    tok = AutoTokenizer.from_pretrained(tokenizer)
    # The default (sdpa) attention: "eager" builds its mask from float32.min, NaN in FP16 on the CPU.
    embed = MeanEmbed(AutoModel.from_pretrained(weights).eval()).eval()
    example = tok(["hello"], padding="max_length", max_length=SEQ, return_tensors="pt")
    with torch.no_grad():
        traced = torch.jit.trace(embed, (example["input_ids"], example["attention_mask"]), strict=False)
    model = ct.convert(
        traced,
        inputs=[ct.TensorType(name="input_ids", shape=(1, SEQ), dtype=np.int32),
                ct.TensorType(name="attention_mask", shape=(1, SEQ), dtype=np.int32)],
        outputs=[ct.TensorType(name="embedding")],
        compute_precision=ct.transform.FP16ComputePrecision(op_selector=lambda op: op.op_type not in FP32_OPS),
        compute_units=ct.ComputeUnit.CPU_AND_NE,
        minimum_deployment_target=ct.target.macOS15,
    )
    config = cto.OptimizationConfig(global_config=cto.OpLinearQuantizerConfig(mode="linear_symmetric", dtype="int8", granularity="per_channel"))
    model = cto.linear_quantize_weights(model, config)
    shutil.rmtree(staging, ignore_errors=True)
    staging.mkdir(parents=True)
    model.save(str(staging / "model.mlpackage"))
    shutil.copy(tokenizer / "tokenizer.json", staging / "tokenizer.json")
    (staging / "LICENSE").write_text(LICENSE)
    check(staging / "model.mlpackage", tok, embed)


def check(package, tok, embed):
    enc = tok(CHECK, padding="max_length", truncation=True, max_length=SEQ, return_tensors="pt")
    with torch.no_grad():
        want = embed(enc["input_ids"], enc["attention_mask"]).numpy()
    for units in (ct.ComputeUnit.CPU_AND_NE, ct.ComputeUnit.CPU_ONLY):
        model = ct.models.MLModel(str(package), compute_units=units)
        for i in range(len(CHECK)):
            got = model.predict({"input_ids": enc["input_ids"][i:i + 1].numpy().astype(np.int32),
                                 "attention_mask": enc["attention_mask"][i:i + 1].numpy().astype(np.int32)})["embedding"][0]
            cos = float(got @ want[i] / np.linalg.norm(got))
            if not cos >= MIN_COSINE:
                raise SystemExit(f"{units.name}: cosine {cos} to PyTorch on text {i}")
    print("Core ML matches PyTorch on CPU+NE and CPU")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
