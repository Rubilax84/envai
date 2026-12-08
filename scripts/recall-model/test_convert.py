"""The zip path of convert.py without the model: the heavy packages are stand-ins, fetch and build
make a small fake package, and the archive must hold what envai's installer takes (one
<ID>/ folder with model.mlpackage/ and tokenizer.json, see src/core/recall/model.rs), with the
sha256 printed beside it.

    python3 -I -m unittest discover -s scripts/recall-model -p 'test_*.py'
"""

import contextlib, hashlib, importlib, io, sys, tempfile, types, unittest, zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent


def load_convert():
    torch = types.ModuleType("torch")
    torch.nn = types.SimpleNamespace(Module=object)
    stand_ins = {
        "coremltools": types.ModuleType("coremltools"),
        "coremltools.optimize": types.ModuleType("coremltools.optimize"),
        "coremltools.optimize.coreml": types.ModuleType("coremltools.optimize.coreml"),
        "numpy": types.ModuleType("numpy"),
        "torch": torch,
        "huggingface_hub": types.SimpleNamespace(hf_hub_download=None),
        "transformers": types.SimpleNamespace(AutoModel=None, AutoTokenizer=None),
    }
    sys.modules.update(stand_ins)
    sys.path.insert(0, str(HERE))
    try:
        sys.modules.pop("convert", None)
        return importlib.import_module("convert")
    finally:
        sys.path.remove(str(HERE))


def fake_build(weights, tokenizer, staging):
    staging.mkdir(parents=True)
    (staging / "model.mlpackage" / "Data").mkdir(parents=True)
    (staging / "model.mlpackage" / "Manifest.json").write_text("{}")
    (staging / "model.mlpackage" / "Data" / "weights.bin").write_bytes(b"\0" * 64)
    (staging / "tokenizer.json").write_text("{}")
    (staging / "LICENSE").write_text("MIT")


class ZipPath(unittest.TestCase):
    def test_the_archive_holds_one_model_folder_and_its_sha256_is_printed(self):
        convert = load_convert()
        convert.fetch = lambda: Path("/nonexistent/weights")
        convert.build = fake_build
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp)
            printed = io.StringIO()
            with contextlib.redirect_stdout(printed):
                convert.main(out)
            archive = out / f"envai-recall-{convert.ID}.zip"
            path, digest = printed.getvalue().split()
            self.assertEqual(Path(path), archive)
            self.assertEqual(digest, hashlib.sha256(archive.read_bytes()).hexdigest())
            names = zipfile.ZipFile(archive).namelist()
            self.assertTrue(names)
            self.assertTrue(all(name.startswith(f"{convert.ID}/") for name in names), names)
            for kept in ("model.mlpackage/Manifest.json", "model.mlpackage/Data/weights.bin",
                         "tokenizer.json", "LICENSE"):
                self.assertIn(f"{convert.ID}/{kept}", names)
            self.assertNotIn(archive.name, " ".join(names), "the archive never holds itself")


if __name__ == "__main__":
    unittest.main()
