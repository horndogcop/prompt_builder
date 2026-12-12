import os
#!/usr/bin/env python3
"""Convert user-facing sections of README.md into a Unix roff man page (promptgen.1)."""
from datetime import date
from pathlib import Path
import re
import sys


def md_inline_to_roff(text: str) -> str:
    text = text.replace("\\", "\\\\").replace("-", "\\-")
    text = re.sub(r"\*\*(.+?)\*\*", r"\\fB\1\\fR", text)
    text = re.sub(r"\*(.+?)\*", r"\\fI\1\\fR", text)
    text = re.sub(r"`([^`]+)`", r"\\fB\1\\fR", text)
    return text.strip()


def detect_version() -> str:
    cargo = Path("Cargo.toml")
    if cargo.exists():
        m = re.search(r'^version\s*=\s*"([^"]+)"', cargo.read_text(encoding="utf-8"), re.M)
        if m:
            return m.group(1)
    return "0.1.0"

def build_manpage(readme_path: Path, out_path: Path, version: str | None = None) -> None:
    version = version or detect_version()
    lines = readme_path.read_text(encoding="utf-8").splitlines()
    today = date.today().isoformat()

    roff = [
        f'.TH PROMPTGEN 1 "{today}" "promptgen {version}" "User Commands"',
        ".SH NAME",
        "promptgen \\- creative image prompt builder and responsive terminal playground",
        ".SH SYNOPSIS",
        ".B promptgen",
        "[\\fIGLOBAL OPTIONS\\fR] [\\fICOMMAND\\fR] [\\fIOPTIONS\\fR]",
        ".SH DESCRIPTION",
        "PromptGen builds richly structured, natural-language image prompts from recursive context-free grammars, 20,750+ tagged vocabulary phrases, and 7,335+ curated themes. It includes both an interactive terminal playground (\\fBtui\\fR) and a multi-core command-line generator (\\fBgenerate\\fR).",
    ]

    in_code = False
    for raw in lines:
        line = raw.rstrip()
        if line.startswith("```"):
            in_code = not in_code
            roff.append(".nf" if in_code else ".fi")
            continue
        if in_code:
            roff.append("  " + line.replace("\\", "\\\\").replace("-", "\\-"))
            continue

        if line.startswith("## "):
            title = re.sub(r"^\d+\.\s*", "", line[3:].strip()).upper()
            roff.append(f".SH {md_inline_to_roff(title)}")
        elif line.startswith("### "):
            roff.append(f".SS {md_inline_to_roff(line[4:].strip())}")
        elif line.startswith("|") and not line.startswith("| :---"):
            cols = [c.strip() for c in line.strip("|").split("|")]
            if len(cols) >= 2 and cols[0] not in ("Option", "Key", "Modifier", "Component / File", "Command"):
                head = md_inline_to_roff(cols[0])
                body = " \\- ".join(md_inline_to_roff(c) for c in cols[1:] if c)
                roff.extend([".TP", f".B {head}", body])
        elif line.startswith("* "):
            item = line[2:].strip()
            if ":" in item:
                lead, rest = item.split(":", 1)
                roff.extend([".TP", f".B {md_inline_to_roff(lead)}", md_inline_to_roff(rest)])
            else:
                roff.extend([".IP \\(bu 2", md_inline_to_roff(item)])
        elif line and not line.startswith("---") and not line.startswith("# "):
            roff.append(md_inline_to_roff(line))

    roff.extend([
        ".SH FILES",
        ".TP",
        ".I ./grammar.json, ./vocab.json, ./themes.json",
        "Optional local configuration overrides automatically detected in the current working directory unless \\fB\\-\\-embedded\\fR is passed.",
        ".SH SEE ALSO",
        "\\fBprompt_builder.py\\fR(1), \\fBtui_playground.py\\fR(1)",
    ])

    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text("\n".join(roff) + "\n", encoding="utf-8")
    print(f"Generated {out_path} ({out_path.stat().st_size} bytes) from {readme_path}.")


if __name__ == "__main__":
    src = Path(sys.argv[1] if len(sys.argv) > 1 else "README.md")
    dst = Path(sys.argv[2] if len(sys.argv) > 2 else "dist/man/promptgen.1")
    ver = sys.argv[3] if len(sys.argv) > 3 else None
    build_manpage(src, dst, ver)
