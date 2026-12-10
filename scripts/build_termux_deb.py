#!/usr/bin/env python3
"""Build a Termux-compatible .deb package using Termux's $PREFIX layout."""
import argparse
import io
import os
from pathlib import Path
import re
import tarfile
import time

TERMUX_PREFIX = "data/data/com.termux/files/usr"

ARCH_MAP = {
    "aarch64-linux-android": "aarch64",
    "armv7-linux-androideabi": "arm",
    "x86_64-linux-android": "x86_64",
    "aarch64": "aarch64",
    "arm": "arm",
    "armv7l": "arm",
    "x86_64": "x86_64",
}

def detect_version() -> str:
    cargo = Path("Cargo.toml")
    if cargo.exists():
        m = re.search(r'^version\s*=\s*"([^"]+)"', cargo.read_text(encoding="utf-8"), re.M)
        if m:
            return m.group(1)
    return "0.1.0"

def make_ar_entry(name: str, data: bytes, mtime: int) -> bytes:
    header = (
        f"{name:<16}"
        f"{mtime:<12}"
        f"{0:<6}"
        f"{0:<6}"
        f"{0o100644:<8o}"
        f"{len(data):<10}"
        "`\n"
    ).encode("ascii")
    pad = b"\n" if len(data) % 2 == 1 else b""
    return header + data + pad

def add_bytes_to_tar(tar: tarfile.TarFile, arcname: str, data: bytes, mode: int, mtime: int) -> None:
    info = tarfile.TarInfo(name=arcname)
    info.size = len(data)
    info.mode = mode
    info.uid = 0
    info.gid = 0
    info.uname = "root"
    info.gname = "root"
    info.mtime = mtime
    tar.addfile(info, io.BytesIO(data))

def build_termux_deb(
    binary_path: Path,
    arch: str,
    version: str,
    out_path: Path,
    manpage_path: Path | None,
    completions_dir: Path | None,
) -> None:
    termux_arch = ARCH_MAP.get(arch, arch)
    mtime = int(time.time())

    # 1. Build control.tar.gz
    control_text = (
        f"Package: promptgen\n"
        f"Version: {version}\n"
        f"Architecture: {termux_arch}\n"
        f"Maintainer: PromptGen Contributors\n"
        f"Section: utils\n"
        f"Priority: optional\n"
        f"Installed-Size: {max(1, binary_path.stat().st_size // 1024)}\n"
        f"Description: Creative image prompt builder and responsive terminal playground\n"
        f" Builds richly structured natural-language image prompts from recursive\n"
        f" grammars, 20,750+ tagged vocabulary phrases, and 7,335+ curated themes.\n"
    ).encode("utf-8")

    control_buf = io.BytesIO()
    with tarfile.open(fileobj=control_buf, mode="w:gz") as ctar:
        add_bytes_to_tar(ctar, "./control", control_text, 0o644, mtime)
    control_gz = control_buf.getvalue()

    # 2. Build data.tar.gz with Termux's /data/data/com.termux/files/usr hierarchy
    data_buf = io.BytesIO()
    with tarfile.open(fileobj=data_buf, mode="w:gz") as dtar:
        add_bytes_to_tar(
            dtar,
            f"./{TERMUX_PREFIX}/bin/promptgen",
            binary_path.read_bytes(),
            0o755,
            mtime,
        )
        if manpage_path and manpage_path.exists():
            add_bytes_to_tar(
                dtar,
                f"./{TERMUX_PREFIX}/share/man/man1/promptgen.1",
                manpage_path.read_bytes(),
                0o644,
                mtime,
            )
        if completions_dir and completions_dir.exists():
            comp_targets = [
                ("promptgen.bash", f"./{TERMUX_PREFIX}/share/bash-completion/completions/promptgen"),
                ("_promptgen", f"./{TERMUX_PREFIX}/share/zsh/site-functions/_promptgen"),
                ("promptgen.fish", f"./{TERMUX_PREFIX}/share/fish/vendor_completions.d/promptgen.fish"),
            ]
            for src_name, dest_arc in comp_targets:
                src_file = completions_dir / src_name
                if src_file.exists():
                    add_bytes_to_tar(dtar, dest_arc, src_file.read_bytes(), 0o644, mtime)
    data_gz = data_buf.getvalue()

    # 3. Assemble standard Debian ar archive
    deb_bytes = (
        b"!<arch>\n"
        + make_ar_entry("debian-binary", b"2.0\n", mtime)
        + make_ar_entry("control.tar.gz", control_gz, mtime)
        + make_ar_entry("data.tar.gz", data_gz, mtime)
    )

    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_bytes(deb_bytes)
    print(f"Built Termux package: {out_path} ({len(deb_bytes):,} bytes, arch={termux_arch})")

if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="Build a Termux .deb package.")
    parser.add_argument("--binary", type=Path, default=Path("target/release/promptgen"))
    parser.add_argument("--arch", default=os.uname().machine)
    parser.add_argument("--version", default=None)
    parser.add_argument("--manpage", type=Path, default=Path("dist/man/promptgen.1"))
    parser.add_argument("--completions", type=Path, default=Path("dist/completions"))
    parser.add_argument("--output", type=Path, default=None)
    args = parser.parse_args()

    ver = args.version or detect_version()
    t_arch = ARCH_MAP.get(args.arch, args.arch)
    out = args.output or Path(f"dist/promptgen_{ver}_termux_{t_arch}.deb")
    build_termux_deb(args.binary, t_arch, ver, out, args.manpage, args.completions)
