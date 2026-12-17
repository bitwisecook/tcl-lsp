#!/usr/bin/env python3
"""Shared harness for the chunk-01 (#973 / PR #3056) validation.

Binaries are passed explicitly (never discovered).  Positions: CLI is 1-based
(line1/col1), LSP is 0-based (line0/col0); this module converts LSP lines to
1-based `line1` when comparing against fixture sites and says so in the names.
"""
from __future__ import annotations

import json
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
SK = Path("/home/user/tcl-lsp/.claude/skills")
sys.path.insert(0, str(SK / "tcl-probe"))
sys.path.insert(0, str(SK / "lsp-client"))
import tcl_probe as tp  # noqa: E402

SCR = Path("/tmp/claude-0/s/252694261972/scratchpad")
BINS = {
    "fixed": (Path("/home/user/rc/target/debug/tcl"), Path("/home/user/rc/target/debug/tcl-lsp-server")),
    "base": (SCR / "target-eb43/debug/tcl", SCR / "target-eb43/debug/tcl-lsp-server"),
    # merge of PR #3056 only (no later #3081 realm change); built for attribution
    "eb43": (SCR / "target-eb43/debug/tcl", SCR / "target-eb43/debug/tcl-lsp-server"),
}
PIN = Path.home() / ".local/bin"
TCLSH = {"tcl8.4": PIN / "tclsh8.4", "tcl8.5": PIN / "tclsh8.5", "tcl8.6": PIN / "tclsh8.6",
         "tcl9.0": PIN / "tclsh9.0", "tcl9.1": PIN / "tclsh9.1"}


def run_cli(tcl_bin: Path, files: list[Path], dialect: str, root: Path | None = None) -> list[dict]:
    """`tcl diag --json`; returns [{file,line1,col1,severity,code,message}]."""
    p = subprocess.run([str(tcl_bin), "diag", "--json", "--dialect", dialect, *map(str, files)],
                       capture_output=True, text=True, timeout=120)
    if p.returncode not in (0, 1):
        raise RuntimeError(f"tcl diag rc={p.returncode}: {p.stderr[:500]}")
    out = []
    for f in json.loads(p.stdout or "[]"):
        for d in f["diagnostics"]:
            out.append({"file": (Path(f["file"]).resolve().relative_to(root.resolve()).as_posix() if root else Path(f["file"]).name), "line1": d["line"], "col1": d["column"],
                        "severity": d["severity"], "code": d["code"], "message": d["message"]})
    return out


def workspace(files: dict[str, str], dialect: str, root: Path) -> list[Path]:
    root.mkdir(parents=True, exist_ok=True)
    (root / ".tcl-lsp.ini").write_text(f"[project]\ndialect = {dialect}\n")
    paths = []
    for name, text in files.items():
        p = root / name
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text)
        paths.append(p)
    return paths


def run_lsp(server_bin: Path, root: Path, files: list[Path], navs: list[dict]) -> dict:
    """Settled diagnostics for every file, then definition/references/hover per nav.

    nav = {id, file, line0, col0}.  Returns {diags: {file: [...]}, nav: {id: {...}}}.
    """
    res = {"diags": {}, "nav": {}}
    with tp.LspSession(root, server_bin) as s:
        uris = {f.relative_to(root).as_posix(): s.open(f) for f in files}
        for name, uri in uris.items():
            params = s.diagnostics_for(uri, timeout=60, settle=True)
            res["diags"][name] = [
                {"file": name, "line1": d["range"]["start"]["line"] + 1,
                 "col1": d["range"]["start"]["character"] + 1,
                 "line0": d["range"]["start"]["line"], "col0": d["range"]["start"]["character"],
                 "severity": d.get("severity"), "code": d.get("code"), "message": d.get("message", "")}
                for d in params.get("diagnostics", [])
            ]
        for nav in navs:
            uri = uris[nav["file"]]
            pos = {"line0": nav["line0"], "col0": nav["col0"]}
            ent = {}
            d = tp.op_definition(s, uri, pos)
            ent["definition"] = sorted({(l["file"], l["line0"] + 1) for l in d["locations"]})
            r = tp.op_references(s, uri, pos)
            ent["references"] = sorted({(l["file"], l["line0"] + 1) for l in r["locations"]})
            ent["references_status"] = r["status"]
            h = tp.op_hover(s, uri, pos)
            ent["hover"] = h["contents"] if h["status"] == "OK" else None
            res["nav"][nav["id"]] = ent
    return res


def tclsh_truth(tclsh: Path, files: list[Path]) -> dict:
    """Run the files in order under the truth runner; returns marks/unknown/errors."""
    p = subprocess.run([str(tclsh), str(HERE / "truth.tcl"), *map(str, files)],
                       capture_output=True, text=True, timeout=60)
    marks, unk, errs = [], [], []
    for line in p.stdout.splitlines():
        if line.startswith("@@marks "):
            marks = [int(x) for x in line[8:].split()]
        elif line.startswith("@@unk "):
            unk.append(json.loads(line[6:]))
        elif line.startswith("@@err "):
            errs.append(line[6:])
    return {"rc": p.returncode, "marks": marks, "unk": unk, "errs": errs, "stderr": p.stderr[:300]}


def norm(name: str) -> str:
    return name[2:] if name.startswith("::") else name
