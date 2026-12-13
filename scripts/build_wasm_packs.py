import gzip
import json
import os
import subprocess
import tempfile
from pathlib import Path

def main():
    grammar = json.loads(Path("grammar.json").read_text(encoding="utf-8"))
    vocab = json.loads(Path("vocab.json").read_text(encoding="utf-8"))
    themes = json.loads(Path("themes.json").read_text(encoding="utf-8"))

    core_vocab = {k: v[:16] for k, v in vocab.items()}
    base_themes = [k for k in sorted(themes) if "_" not in k]
    extra_themes = [k for k in sorted(themes) if "_" in k][:max(0, 120 - len(base_themes))]
    core_themes = {k: themes[k] for k in (base_themes + extra_themes)}

    pkg_dir = Path("pkg")
    pkg_dir.mkdir(parents=True, exist_ok=True)

    with tempfile.TemporaryDirectory() as td:
        tdp = Path(td)
        zst_files = sorted(
            Path("target").rglob("embedded_data.bin.zst"),
            key=lambda p: p.stat().st_mtime,
            reverse=True,
        )
        assert zst_files, "Could not locate embedded_data.bin.zst in target/"
        full_bin = subprocess.check_output(["zstd", "-d", "-c", str(zst_files[0])])
        (pkg_dir / "dataset.bin.gz").write_bytes(gzip.compress(full_bin, compresslevel=9))

        env = dict(**os.environ)
        env["CARGO_TARGET_DIR"] = str(tdp / "tgt")
        orig_g = Path("grammar.json").read_bytes()
        orig_v = Path("vocab.json").read_bytes()
        orig_t = Path("themes.json").read_bytes()
        try:
            Path("grammar.json").write_text(json.dumps(grammar, separators=(",", ":")), encoding="utf-8")
            Path("vocab.json").write_text(json.dumps(core_vocab, separators=(",", ":")), encoding="utf-8")
            Path("themes.json").write_text(json.dumps(core_themes, separators=(",", ":")), encoding="utf-8")
            subprocess.run(["cargo", "check", "--lib", "--target-dir", str(tdp / "tgt")], check=True, env=env)
            core_zst = next((tdp / "tgt").rglob("embedded_data.bin.zst"))
            core_bin = subprocess.check_output(["zstd", "-d", "-c", str(core_zst)])
            (pkg_dir / "core.bin.gz").write_bytes(gzip.compress(core_bin, compresslevel=9))
        finally:
            Path("grammar.json").write_bytes(orig_g)
            Path("vocab.json").write_bytes(orig_v)
            Path("themes.json").write_bytes(orig_t)

    c_kb = (pkg_dir / "core.bin.gz").stat().st_size / 1024
    f_kb = (pkg_dir / "dataset.bin.gz").stat().st_size / 1024
    print(f"Built pkg/core.bin.gz ({c_kb:.1f} KB, {len(core_themes)} themes) and pkg/dataset.bin.gz ({f_kb:.1f} KB, {len(themes)} themes).")

if __name__ == "__main__":
    main()
