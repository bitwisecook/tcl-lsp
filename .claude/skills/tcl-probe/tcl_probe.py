#!/usr/bin/env python3
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
#
# This program is free software: you can redistribute it and/or modify
# it under the terms of the GNU Affero General Public License as published by
# the Free Software Foundation, either version 3 of the License, or
# (at your option) any later version.
#
# This program is distributed in the hope that it will be useful,
# but WITHOUT ANY WARRANTY; without even the implied warranty of
# MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
# GNU Affero General Public License for more details.
#
# You should have received a copy of the GNU Affero General Public License
# along with this program.  If not, see <https://www.gnu.org/licenses/>.
#
# SPDX-License-Identifier: AGPL-3.0-or-later

"""Deterministic probe of `tcl diag` and the LSP server.

Reads only machine output — `tcl diag --json` and the raw JSON-RPC results the
`lsp-client` module returns — never human text, and normalises every position
into fields whose names carry their base (`line1`/`col1` 1-based as the CLI
prints them, `line0`/`col0` 0-based as LSP sends them). Every run names the
binary it used and that binary's mtime, and fails loudly (exit 2) rather than
reading a missing binary, a crash, or unparseable output as "no results".

Usage:
    python3 tcl_probe.py diag FILE... [--dialect D]... [--code C]...
        [--severity S]... [--show-suppressed] [--oracle] [--source CODE]...
    python3 tcl_probe.py lsp OP FILE [LINE0 COL0 | --at NEEDLE [--nth N]]
    python3 tcl_probe.py cases CASEFILE.toml [--only NAME]

Exit codes: 0 success / every check passed, 1 a case check failed,
2 the probe itself could not produce a trustworthy result.
"""

from __future__ import annotations

import argparse
import bisect
import contextlib
import datetime as _dt
import fnmatch
import json
import os
import re
import shlex
import subprocess
import sys
import tempfile
import time
import urllib.parse
import urllib.request
from collections.abc import Iterable, Sequence
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, NoReturn, Self

import tomllib

REPO_ROOT = Path(__file__).resolve().parents[3]
LSP_CLIENT_DIR = REPO_ROOT / ".claude" / "skills" / "lsp-client"
#: Inputs compiled into the binaries; a file here newer than the binary means
#: the binary does not reflect the working tree.
SOURCE_ROOTS = ("rust", "specs", "Cargo.toml", "Cargo.lock")
# `tests`, `benches` and `examples` hold no binary inputs (golden snapshots
# rewritten by xtask would otherwise mark a fresh build stale).
SKIP_DIRS = {
    "target",
    "node_modules",
    "__pycache__",
    ".git",
    "tests",
    "benches",
    "examples",
}
TCLSH_DIR = Path(
    os.environ.get("TCL_PROBE_TCLSH_DIR")
    or os.environ.get("TCL_LSP_TCL_BIN_DIR")
    or Path.home() / ".local" / "bin"
)
#: Dialects a stock tclsh can act as an oracle for. `auto` (no --dialect)
#: falls back to tcl8.6, the CLI's own default.
ORACLE_VERSIONS = {
    "tcl8.4": "8.4",
    "tcl8.5": "8.5",
    "tcl8.6": "8.6",
    "tcl9.0": "9.0",
    "tcl9.1": "9.1",
    "auto": "8.6",
}
SEVERITIES = ("error", "warning", "info", "hint")
LSP_SEVERITY = {1: "error", 2: "warning", 3: "info", 4: "hint"}
SYMBOL_KINDS = {
    1: "File",
    2: "Module",
    3: "Namespace",
    4: "Package",
    5: "Class",
    6: "Method",
    7: "Property",
    8: "Field",
    9: "Constructor",
    10: "Enum",
    11: "Interface",
    12: "Function",
    13: "Variable",
    14: "Constant",
    15: "String",
    16: "Number",
    17: "Boolean",
    18: "Array",
    19: "Object",
    20: "Key",
    21: "Null",
    22: "EnumMember",
    23: "Struct",
    24: "Event",
    25: "Operator",
    26: "TypeParameter",
}
COMPLETION_KINDS = {
    1: "Text",
    2: "Method",
    3: "Function",
    4: "Constructor",
    5: "Field",
    6: "Variable",
    7: "Class",
    8: "Interface",
    9: "Module",
    10: "Property",
    11: "Unit",
    12: "Value",
    13: "Enum",
    14: "Keyword",
    15: "Snippet",
    16: "Color",
    17: "File",
    18: "Reference",
    19: "Folder",
    20: "EnumMember",
    21: "Constant",
    22: "Struct",
    23: "Event",
    24: "Operator",
    25: "TypeParameter",
}
LENS_COUNT_RE = re.compile(r"^\s*(\d+)\s+reference")
ORACLE_LINE_RE = re.compile(r'\(file "[^"]*" line (\d+)\)')
DIAG_TIMEOUT_S = 600.0
ORACLE_TIMEOUT_S = 10.0
POSITIONS_NOTE = (
    "positions: line1:col1 are 1-based (CLI), line0:col0 are 0-based (LSP); "
    "columns count UTF-16 code units"
)
LSP_OPS = (
    "references",
    "definition",
    "rename",
    "completion",
    "hover",
    "code-lens",
    "symbols",
    "diagnostics",
)
POSITIONAL_OPS = {"references", "definition", "rename", "completion", "hover"}


class ProbeError(Exception):
    """The probe could not produce a trustworthy result (exit 2)."""


# Binaries and freshness


def _iso(mtime: float) -> str:
    return (
        _dt.datetime.fromtimestamp(mtime, tz=_dt.timezone.utc)
        .replace(microsecond=0)
        .isoformat()
        .replace("+00:00", "Z")
    )


def newest_source(root: Path = REPO_ROOT) -> tuple[str, float] | None:
    """The most recently modified file among the binaries' source inputs."""
    best: tuple[str, float] | None = None
    for name in SOURCE_ROOTS:
        top = root / name
        if top.is_file():
            candidates: Iterable[Path] = [top]
        elif top.is_dir():
            candidates = _walk_files(top)
        else:
            continue
        for path in candidates:
            try:
                mtime = path.stat().st_mtime
            except OSError:
                continue
            if best is None or mtime > best[1]:
                best = (str(path.relative_to(root)), mtime)
    return best


def _walk_files(top: Path) -> Iterable[Path]:
    for dirpath, dirnames, filenames in os.walk(top):
        dirnames[:] = [
            d for d in dirnames if d not in SKIP_DIRS and not d.startswith(".")
        ]
        for name in filenames:
            yield Path(dirpath) / name


def binary_info(path: Path, source: tuple[str, float] | None) -> dict:
    """Path, mtime, and whether a source input is newer than the binary."""
    mtime = path.stat().st_mtime
    info: dict[str, Any] = {"path": str(path), "mtime": _iso(mtime), "stale": False}
    if source is not None:
        info["newest_source"] = source[0]
        info["newest_source_mtime"] = _iso(source[1])
        info["stale"] = source[1] > mtime
    return info


def describe_binary(label: str, info: dict) -> str:
    line = f"{label:<8} {info['path']}  mtime {info['mtime']}"
    if "newest_source" in info:
        state = "STALE" if info["stale"] else "fresh"
        line += (
            f"  {state} (newest source {info['newest_source']} "
            f"{info['newest_source_mtime']})"
        )
    return line


def _find_binary(name: str, override: str | None, env: str, hint: str) -> Path:
    explicit = override or os.environ.get(env)
    if explicit:
        path = Path(explicit).resolve()
        if not path.is_file():
            raise ProbeError(f"{name} binary not found at {path}")
        return path
    candidates = [
        REPO_ROOT / "target" / profile / name
        for profile in ("debug", "release")
        if (REPO_ROOT / "target" / profile / name).is_file()
    ]
    if not candidates:
        raise ProbeError(
            f"no {name} binary under {REPO_ROOT / 'target'}/{{debug,release}}/ — "
            f"build it with `{hint}` or pass --{'tcl' if name == 'tcl' else 'server'}-bin"
        )
    # The newest of the two profiles: the one most likely built from the
    # working tree. Its mtime is printed, so the choice is never hidden.
    return max(candidates, key=lambda p: p.stat().st_mtime)


def find_tcl_bin(override: str | None = None) -> Path:
    return _find_binary(
        "tcl", override, "TCL_PROBE_TCL_BIN", "cd rust && cargo build -p tcl-cli"
    )


def find_server_bin(override: str | None = None) -> Path:
    return _find_binary(
        "tcl-lsp-server",
        override,
        "TCL_LSP_SERVER_BIN",
        "cd rust && cargo build -p tcl-lsp-server",
    )


def check_fresh(infos: Sequence[dict], require_fresh: bool) -> list[str]:
    """Warnings for stale binaries; a ProbeError when freshness is required."""
    warnings = [
        f"WARNING: {i['path']} (mtime {i['mtime']}) is older than "
        f"{i['newest_source']} ({i['newest_source_mtime']}) — rebuild before "
        "trusting its answers"
        for i in infos
        if i.get("stale")
    ]
    if warnings and require_fresh:
        raise ProbeError("\n".join(warnings))
    return warnings


# `tcl diag --json`


def build_diag_command(
    tcl_bin: Path,
    files: Sequence[str],
    dialect: str | None,
    *,
    sources: Sequence[str] = (),
    show_suppressed: bool = False,
    enable: Sequence[str] = (),
    disable: Sequence[str] = (),
) -> list[str]:
    cmd = [str(tcl_bin), "diag", "--json"]
    if dialect and dialect != "auto":
        cmd += ["--dialect", dialect]
    if show_suppressed:
        cmd.append("--show-suppressed")
    for code in enable:
        cmd += ["--enable", code]
    for code in disable:
        cmd += ["--disable", code]
    for src in sources:
        cmd += ["--source", src]
    cmd += list(files)
    return cmd


def parse_diag_json(text: str, command: str = "tcl diag --json") -> list[dict]:
    """Parse and schema-check `tcl diag --json` output; never guess."""
    try:
        payload = json.loads(text)
    except json.JSONDecodeError as exc:
        snippet = text.strip()[:200] or "(empty stdout)"
        raise ProbeError(
            f"`{command}` did not print valid JSON ({exc}); stdout began: {snippet!r}"
        ) from exc
    if not isinstance(payload, list):
        raise ProbeError(
            f"`{command}` JSON is a {type(payload).__name__}, expected a list"
        )
    for i, entry in enumerate(payload):
        where = f"`{command}` JSON [{i}]"
        if not isinstance(entry, dict) or not isinstance(entry.get("file"), str):
            raise ProbeError(f"{where} has no string 'file'")
        diags = entry.get("diagnostics")
        if not isinstance(diags, list):
            raise ProbeError(f"{where} has no 'diagnostics' list")
        for j, d in enumerate(diags):
            _check_diag_item(d, f"{where}.diagnostics[{j}]")
        supp = entry.get("suppressed")
        if supp is not None:
            if not isinstance(supp, list):
                raise ProbeError(f"{where}.suppressed is not a list")
            for j, s in enumerate(supp):
                if not isinstance(s, dict) or not isinstance(s.get("reason"), str):
                    raise ProbeError(f"{where}.suppressed[{j}] has no string 'reason'")
                sev = s.get("severity")
                if sev is not None and sev not in SEVERITIES:
                    raise ProbeError(
                        f"{where}.suppressed[{j}] has unknown severity {sev!r}"
                    )
    return payload


def _check_diag_item(d: Any, where: str) -> None:
    if not isinstance(d, dict):
        raise ProbeError(f"{where} is not an object")
    for key, typ in (
        ("line", int),
        ("column", int),
        ("severity", str),
        ("code", str),
        ("message", str),
    ):
        if not isinstance(d.get(key), typ):
            raise ProbeError(f"{where} has no {typ.__name__} {key!r}: {d!r}")
    if d["severity"] not in SEVERITIES:
        # An unknown tier is a format change, not something to skip.
        raise ProbeError(f"{where} has unknown severity {d['severity']!r}")
    if d["line"] < 1 or d["column"] < 1:
        raise ProbeError(f"{where} is not 1-based: line {d['line']} col {d['column']}")


def display_path(path: str, base: Path | None) -> str:
    """*path* relative to *base* (posix) when inside it; labels pass through."""
    if path.startswith("<") or base is None:
        return path
    try:
        return Path(path).resolve().relative_to(base.resolve()).as_posix()
    except ValueError:
        return path


def make_row(
    file: str,
    dialect: str,
    line1: int | None,
    col1: int | None,
    severity: str | None,
    code: str | None,
    message: str | None,
    *,
    suppressed: bool = False,
    reason: str | None = None,
    producer: str | None = None,
    codes: list[str] | None = None,
) -> dict:
    return {
        "file": file,
        "dialect": dialect,
        "line1": line1,
        "col1": col1,
        "line0": None if line1 is None else line1 - 1,
        "col0": None if col1 is None else col1 - 1,
        "severity": severity,
        "code": code,
        "message": message,
        "suppressed": suppressed,
        "reason": reason,
        "producer": producer,
        "codes": codes,
    }


def normalise_diag(
    payload: list[dict], dialect: str | None, base: Path | None = None
) -> list[dict]:
    """Flatten a parsed `tcl diag --json` payload into sorted rows."""
    dialect = dialect or "auto"
    rows: list[dict] = []
    for entry in payload:
        file = display_path(entry["file"], base)
        for d in entry["diagnostics"]:
            rows.append(
                make_row(
                    file,
                    dialect,
                    d["line"],
                    d["column"],
                    d["severity"],
                    d["code"],
                    d["message"],
                )
            )
        for s in entry.get("suppressed") or []:
            rows.append(
                make_row(
                    file,
                    dialect,
                    s.get("line"),
                    s.get("column"),
                    s.get("severity"),
                    s.get("code"),
                    s.get("message"),
                    suppressed=True,
                    reason=s["reason"],
                    producer=s.get("producer"),
                    codes=s.get("codes"),
                )
            )
    return sorted(rows, key=row_sort_key)


def row_sort_key(row: dict) -> tuple:
    return (
        row["file"],
        row["dialect"],
        row["suppressed"],
        -1 if row["line1"] is None else row["line1"],
        -1 if row["col1"] is None else row["col1"],
        row["code"] or "",
        row["message"] or "",
        row["reason"] or "",
    )


def row_codes(row: dict) -> set[str]:
    codes = {row["code"]} if row["code"] else set()
    return codes | set(row.get("codes") or [])


def filter_rows(
    rows: Iterable[dict], codes: Sequence[str] = (), severities: Sequence[str] = ()
) -> list[dict]:
    """Keep rows matching any *codes* and any *severities* (case-insensitive).

    A row with no severity (a positionless suppressed gap) never matches a
    severity filter.
    """
    want_codes = {c.upper() for c in codes}
    want_sev = {s.lower() for s in severities}
    out = []
    for row in rows:
        if want_codes and not (want_codes & {c.upper() for c in row_codes(row)}):
            continue
        if want_sev and (row["severity"] or "") not in want_sev:
            continue
        out.append(row)
    return out


@dataclass
class DiagRun:
    dialect: str
    command: list[str]
    exit_code: int
    payload: list[dict]
    rows: list[dict]

    def as_json(self) -> dict:
        return {
            "dialect": self.dialect,
            "command": shlex.join(self.command),
            "exit_code": self.exit_code,
            "files": [e["file"] for e in self.payload],
        }


def run_tcl_diag(
    tcl_bin: Path,
    files: Sequence[str],
    dialect: str | None,
    *,
    sources: Sequence[str] = (),
    show_suppressed: bool = False,
    enable: Sequence[str] = (),
    disable: Sequence[str] = (),
    base: Path | None = None,
    timeout: float = DIAG_TIMEOUT_S,
) -> DiagRun:
    """Run `tcl diag --json` once and verify the result is complete.

    Exit 0 means no error/warning and 1 means at least one; anything else,
    a JSON payload that disagrees with the exit code, or an input missing
    from the payload is a ProbeError, never an empty result.
    """
    cmd = build_diag_command(
        tcl_bin,
        files,
        dialect,
        sources=sources,
        show_suppressed=show_suppressed,
        enable=enable,
        disable=disable,
    )
    shown = shlex.join(cmd)
    try:
        proc = subprocess.run(
            cmd,
            capture_output=True,
            text=True,
            timeout=timeout,
            stdin=subprocess.DEVNULL,
            check=False,
        )
    except FileNotFoundError as exc:
        raise ProbeError(f"cannot run `{shown}`: {exc}") from exc
    except subprocess.TimeoutExpired as exc:
        raise ProbeError(f"`{shown}` timed out after {timeout}s") from exc
    if proc.returncode not in (0, 1):
        how = (
            f"was killed by signal {-proc.returncode}"
            if proc.returncode < 0
            else f"exited {proc.returncode}"
        )
        raise ProbeError(f"`{shown}` {how}: {proc.stderr.strip() or '(no stderr)'}")
    payload = parse_diag_json(proc.stdout, shown)
    problems = any(
        d["severity"] in ("error", "warning") for e in payload for d in e["diagnostics"]
    )
    if problems != (proc.returncode == 1):
        raise ProbeError(
            f"`{shown}` exited {proc.returncode} but its JSON "
            f"{'has' if problems else 'has no'} error/warning diagnostics — "
            "output is inconsistent, refusing to read it"
        )
    reported = {
        str(Path(e["file"]).resolve()) for e in payload if not e["file"].startswith("<")
    }
    for f in files:
        if Path(f).is_file() and str(Path(f).resolve()) not in reported:
            raise ProbeError(f"`{shown}` printed no entry for input {f}")
    inline = sum(1 for e in payload if e["file"].startswith("<inline:"))
    if inline != len(sources):
        raise ProbeError(
            f"`{shown}` printed {inline} inline entries for {len(sources)} --source"
        )
    return DiagRun(
        dialect or "auto",
        cmd,
        proc.returncode,
        payload,
        normalise_diag(payload, dialect, base),
    )


# The tclsh oracle


def oracle_binary(dialect: str) -> tuple[Path | None, str]:
    version = ORACLE_VERSIONS.get(dialect)
    if version is None:
        return None, f"no tclsh oracle for dialect {dialect}"
    path = TCLSH_DIR / f"tclsh{version}"
    if not path.is_file():
        return None, f"{path} not found"
    return path, ""


def run_oracle(
    path: Path,
    dialect: str,
    label: str | None = None,
    timeout: float = ORACLE_TIMEOUT_S,
) -> dict:
    """Run *path* under the tclsh for *dialect*: `ok`, `error`, `timeout`, `n/a`.

    `first_line` is the error message's first line; `error_line1` is the
    1-based line of the *top-level* command that raised, from the
    `(file "…" line N)` frame. Execution stops at the first error.
    """
    tclsh, note = oracle_binary(dialect)
    result: dict[str, Any] = {
        "file": label or str(path),
        "dialect": dialect,
        "tclsh": str(tclsh) if tclsh else None,
        "status": "n/a",
        "exit_code": None,
        "first_line": note or None,
        "error_line1": None,
        "stdout": "",
        "stderr": "",
    }
    if tclsh is None:
        return result
    try:
        proc = subprocess.run(
            [str(tclsh), path.name],
            cwd=path.parent,
            capture_output=True,
            text=True,
            errors="replace",
            timeout=timeout,
            stdin=subprocess.DEVNULL,
            check=False,
        )
    except subprocess.TimeoutExpired:
        result.update(status="timeout", first_line=f"no exit within {timeout}s")
        return result
    result.update(exit_code=proc.returncode, stdout=proc.stdout, stderr=proc.stderr)
    if proc.returncode == 0:
        result.update(status="ok", first_line=None)
        return result
    lines = [ln for ln in proc.stderr.splitlines() if ln.strip()]
    result["status"] = "error"
    result["first_line"] = lines[0] if lines else f"exit {proc.returncode}"
    frames = ORACLE_LINE_RE.findall(proc.stderr)
    if frames:
        result["error_line1"] = int(frames[-1])
    return result


def oracle_verdict(oracle: dict, rows: Sequence[dict]) -> str:
    """Set the tclsh outcome beside the diagnostics for the same file."""
    active = [r for r in rows if not r["suppressed"]]
    errors = [r for r in active if r["severity"] == "error"]
    status = oracle["status"]
    if status == "error":
        if not active:
            return "RUNTIME_ERROR_NO_DIAG"
        line = oracle["error_line1"]
        if line is not None and any(r["line1"] == line for r in active):
            return f"AGREE (diagnostic on line {line})"
        return "BOTH (no diagnostic on the failing line)"
    if status == "ok":
        if errors:
            return "DIAG_ERROR_RUNS_OK"
        return "AGREE_CLEAN" if not active else "RUNS_OK (non-error diagnostics)"
    return status.upper()


# Text tables


def render_table(headers: Sequence[str], rows: Sequence[Sequence[Any]]) -> str:
    """Left-aligned columns; the last column is never padded."""
    cells = [[("-" if c is None else str(c)) for c in row] for row in rows]
    widths = [len(h) for h in headers]
    for row in cells:
        for i, c in enumerate(row[:-1]):
            widths[i] = max(widths[i], len(c))
    out = []
    for row in [list(headers), *cells]:
        parts = [c.ljust(widths[i]) for i, c in enumerate(row[:-1])]
        out.append("  ".join([*parts, row[-1]]).rstrip())
    return "\n".join(out)


def _pos1(row: dict) -> str:
    if row["line1"] is None:
        return "-"
    return f"{row['line1']}:{row['col1']}"


def _pos0(row: dict) -> str:
    if row["line0"] is None:
        return "-"
    return f"{row['line0']}:{row['col0']}"


def diag_table(rows: Sequence[dict]) -> str:
    body = []
    for r in rows:
        message = r["message"] or ""
        code = r["code"] or (f"{r['producer']}({len(r['codes'] or [])})")
        if r["suppressed"]:
            message = f"[suppressed: {r['reason']}] {message}".rstrip()
        body.append(
            [
                r["file"],
                r["dialect"],
                _pos1(r),
                _pos0(r),
                r["severity"],
                code,
                message,
            ]
        )
    return render_table(
        ["FILE", "DIALECT", "LINE1:COL1", "LINE0:COL0", "SEVERITY", "CODE", "MESSAGE"],
        body,
    )


# Positions: needles and encodings


def line_starts(text: str) -> list[int]:
    """Code-point offsets where each line begins (\\n, \\r\\n and \\r end lines)."""
    starts = [0]
    for m in re.finditer(r"\r\n|\r|\n", text):
        starts.append(m.end())
    return starts


def lines_of(text: str) -> list[str]:
    return re.split(r"\r\n|\r|\n", text)


def units(s: str, encoding: str) -> int:
    """Length of *s* in the LSP position encoding's code units."""
    if encoding == "utf-8":
        return len(s.encode("utf-8"))
    if encoding == "utf-32":
        return len(s)
    return len(s.encode("utf-16-le")) // 2


def unit_to_cp(line: str, unit: int, encoding: str) -> int:
    """Code-point index in *line* of the position *unit* code units in."""
    count = 0
    for i, ch in enumerate(line):
        if count >= unit:
            return i
        count += units(ch, encoding)
    return len(line)


def locate(
    text: str,
    needle: str,
    nth: int = 1,
    offset: int = 0,
    encoding: str = "utf-16",
) -> dict:
    """0-based LSP position of the *nth* (1-based) occurrence of *needle*.

    *offset* moves the position that many code points into the needle, so a
    needle can carry context (`"my m"`, offset 3) and still land on the
    symbol. The column is in *encoding* units — UTF-16 unless the server
    negotiated otherwise.
    """
    if not needle:
        raise ProbeError("empty needle")
    if nth < 1:
        raise ProbeError(f"--nth is 1-based, got {nth}")
    if not 0 <= offset <= len(needle):
        raise ProbeError(f"offset {offset} is outside needle {needle!r}")
    hits = []
    start = text.find(needle)
    while start != -1:
        hits.append(start)
        start = text.find(needle, start + 1)
    if len(hits) < nth:
        raise ProbeError(
            f"needle {needle!r} occurs {len(hits)} time(s); occurrence {nth} requested"
        )
    index = hits[nth - 1] + offset
    starts = line_starts(text)
    line0 = bisect.bisect_right(starts, index) - 1
    col_cp = index - starts[line0]
    line_text = lines_of(text)[line0]
    return {
        "line0": line0,
        "col0": units(line_text[:col_cp], encoding),
        "needle": needle,
        "nth": nth,
        "offset": offset,
        "occurrences": len(hits),
    }


def range_text(text: str, rng: dict, encoding: str = "utf-16") -> str:
    """The source under an LSP range (0-based, *encoding* columns)."""
    lines = lines_of(text)
    s, e = rng["start"], rng["end"]
    if s["line"] >= len(lines):
        return ""
    if s["line"] == e["line"]:
        line = lines[s["line"]]
        a = unit_to_cp(line, s["character"], encoding)
        b = unit_to_cp(line, e["character"], encoding)
        return line[a:b]
    first = lines[s["line"]]
    parts = [first[unit_to_cp(first, s["character"], encoding) :]]
    parts.extend(lines[s["line"] + 1 : min(e["line"], len(lines))])
    if e["line"] < len(lines):
        last = lines[e["line"]]
        parts.append(last[: unit_to_cp(last, e["character"], encoding)])
    return "\n".join(parts)


def word_at(text: str, line0: int, col0: int, encoding: str = "utf-16") -> str:
    """The identifier-ish word around a position (for reporting only)."""
    lines = lines_of(text)
    if line0 >= len(lines):
        return ""
    line = lines[line0]
    cp = unit_to_cp(line, col0, encoding)
    word = re.compile(r"[\w:]")
    a = cp
    while a > 0 and word.match(line[a - 1]):
        a -= 1
    b = cp
    while b < len(line) and word.match(line[b]):
        b += 1
    return line[a:b] or line[cp : cp + 1]


def uri_to_path(uri: str) -> str:
    parsed = urllib.parse.urlparse(uri)
    if parsed.scheme != "file":
        return uri
    return urllib.request.url2pathname(parsed.path)


# LSP session


def _load_lsp_client() -> Any:
    if str(LSP_CLIENT_DIR) not in sys.path:
        sys.path.insert(0, str(LSP_CLIENT_DIR))
    # The sibling lsp-client skill is the transport; import it lazily so
    # `diag` and `cases` without LSP checks never need it.
    import lsp_client

    return lsp_client


class LspSession:
    """One server process, the raw JSON results, and loud failure on a crash."""

    def __init__(
        self,
        server_dir: Path,
        server_bin: Path,
        scan_timeout: float | None = None,
    ) -> None:
        self.server_dir = server_dir.resolve()
        self.server_bin = server_bin
        self.scan_timeout = scan_timeout
        self.texts: dict[str, str] = {}
        self.encoding = "utf-16"
        self.client: Any = None
        self.init_result: dict = {}

    def __enter__(self) -> Self:
        mod = _load_lsp_client()
        self.client = mod.LspClient(str(self.server_dir), [str(self.server_bin)])
        try:
            self.client.start()
            self.init_result = mod.initialize(self.client) or {}
            caps = self.init_result.get("capabilities", {})
            self.encoding = caps.get("positionEncoding") or "utf-16"
            timeout = self.scan_timeout or mod.default_scan_timeout(
                str(self.server_bin)
            )
            self.client.wait_for_workspace_scan(timeout)
        except (OSError, TimeoutError, RuntimeError) as exc:
            self._fail(f"server start-up failed: {exc}")
        return self

    def __exit__(self, *exc: object) -> None:
        if self.client is not None:
            with contextlib.suppress(
                OSError, RuntimeError, TimeoutError, subprocess.TimeoutExpired
            ):
                self.client.send_request("shutdown", None, timeout=2)
                self.client.send_notification("exit")
                self.client.process.wait(timeout=2)
            if self.client.process and self.client.process.poll() is None:
                with contextlib.suppress(Exception):
                    self.client.shutdown()

    def _fail(self, message: str) -> NoReturn:
        tail = "\n".join(self.client.get_stderr_lines()[-15:]) if self.client else ""
        code = (
            self.client.process.poll() if self.client and self.client.process else None
        )
        if code is not None:
            message += f" (server exited with code {code})"
        if tail:
            message += f"\nserver stderr (last lines):\n{tail}"
        raise ProbeError(message)

    def _alive(self, during: str) -> None:
        proc = self.client.process
        if proc is None or proc.poll() is not None:
            self._fail(f"server died during {during}")

    def open(self, path: Path, language_id: str = "tcl") -> str:
        uri = path.resolve().as_uri()
        text = path.read_bytes().decode("utf-8")
        self.client.send_notification(
            "textDocument/didOpen",
            {
                "textDocument": {
                    "uri": uri,
                    "languageId": language_id,
                    "version": 1,
                    "text": text,
                }
            },
        )
        self.texts[uri] = text
        self._alive(f"didOpen {path}")
        return uri

    def request(self, method: str, params: dict) -> Any:
        self._alive(method)
        try:
            result = self.client.send_request(method, params)
        except TimeoutError as exc:
            self._fail(str(exc))
        self._alive(method)
        return result

    def text_for(self, uri: str) -> str:
        if uri not in self.texts:
            path = uri_to_path(uri)
            try:
                self.texts[uri] = Path(path).read_text(encoding="utf-8")
            except OSError:
                self.texts[uri] = ""
        return self.texts[uri]

    def rel(self, uri: str) -> str:
        path = uri_to_path(uri)
        try:
            return Path(path).resolve().relative_to(self.server_dir).as_posix()
        except ValueError:
            return path

    def location(self, uri: str, rng: dict) -> dict:
        return {
            "file": self.rel(uri),
            "line0": rng["start"]["line"],
            "col0": rng["start"]["character"],
            "end_line0": rng["end"]["line"],
            "end_col0": rng["end"]["character"],
            "text": range_text(self.text_for(uri), rng, self.encoding),
        }

    def diagnostics_for(
        self, uri: str, timeout: float = 15.0, *, settle: bool = False
    ) -> dict:
        if settle:
            return self._settled_diagnostics(uri, timeout)
        params = self.client.wait_for_diagnostics(uri, timeout=timeout, first=True)
        self._alive("publishDiagnostics")
        if params is None:
            raise ProbeError(
                f"no textDocument/publishDiagnostics for {self.rel(uri)} within "
                f"{timeout}s — that is not the same as no diagnostics"
            )
        return params

    def _settled_diagnostics(self, uri: str, timeout: float) -> dict:
        # Startup has already waited for the scan. Wait for delivery from
        # every didOpen before measuring quiet time across the workspace.
        pending = set(self.texts) | {uri}
        latest = None
        deadline = time.monotonic() + timeout
        quiet_since = time.monotonic()
        seen = 0
        while time.monotonic() < deadline:
            self._alive("settled publishDiagnostics")
            for message in self.client.get_log_messages():
                failed = message.removeprefix("[timing] deep diagnostics failed (uri=")
                if failed != message and failed.removesuffix(")") in self.texts:
                    self._fail(
                        f"the diagnostics worker panicked on {self.rel(failed[:-1])}: "
                        "it is not known to be clean"
                    )
                if message.startswith(
                    (
                        "[timing] deep diagnostics ",
                        "[timing] diagnostics master-off ",
                        "[timing] diagnostics excluded ",
                    )
                ):
                    _, _, subject = message.partition("(uri=")
                    pending.discard(subject.partition(", diags=")[0])
            published = self.client.diagnostic_publications()
            if len(published) != seen:
                for params in published[seen:]:
                    if params.get("uri") == uri:
                        latest = params
                seen = len(published)
                quiet_since = time.monotonic()
            if (
                latest is not None
                and not pending
                and time.monotonic() - quiet_since >= 0.75
                and self._workspace_diagnostics_idle(deadline - time.monotonic())
            ):
                # A peer may have published while we were requesting the
                # worker state. Read the wire result again after the barrier.
                return self.client.diagnostic_publications(uri)[-1]
            time.sleep(0.05)
        self._fail(f"diagnostics for {self.rel(uri)} did not settle within {timeout}s")

    def _workspace_diagnostics_idle(self, timeout: float) -> bool:
        try:
            idle = self.client.send_request(
                "workspace/executeCommand",
                {"command": "tcl-lsp.workspaceDiagnosticsIdle"},
                timeout=max(0.01, timeout),
            )
        except TimeoutError as exc:
            self._fail(str(exc))
        if not isinstance(idle, bool):
            self._fail("server does not report workspace diagnostics state; rebuild it")
        return idle


def loc_sort_key(loc: dict) -> tuple:
    return (loc["file"], loc["line0"], loc["col0"], loc["end_line0"], loc["end_col0"])


def _locations(session: LspSession, result: Any) -> list[dict]:
    if result is None:
        return []
    if isinstance(result, dict):
        result = [result]
    locs = []
    for item in result:
        if "targetUri" in item:  # LocationLink
            rng = item.get("targetSelectionRange") or item["targetRange"]
            locs.append(session.location(item["targetUri"], rng))
        else:
            locs.append(session.location(item["uri"], item["range"]))
    return sorted(locs, key=loc_sort_key)


def _tdpos(uri: str, pos: dict) -> dict:
    return {
        "textDocument": {"uri": uri},
        "position": {"line": pos["line0"], "character": pos["col0"]},
    }


def _overlaps(a: dict, b: dict) -> bool:
    if a["file"] != b["file"]:
        return False
    a0, a1 = (a["line0"], a["col0"]), (a["end_line0"], a["end_col0"])
    b0, b1 = (b["line0"], b["col0"]), (b["end_line0"], b["end_col0"])
    return a0 <= b1 and b0 <= a1


def op_references(session: LspSession, uri: str, pos: dict) -> dict:
    """References with the declaration, and the `NOT_ON_SYMBOL?` empty case.

    The server answers *nothing at all* — not even the declaration — when the
    cursor is not on a symbol, so an empty list is reported as
    `NOT_ON_SYMBOL?`, never as "zero references".
    """
    raw = session.request(
        "textDocument/references",
        {**_tdpos(uri, pos), "context": {"includeDeclaration": True}},
    )
    locs = _locations(session, raw)
    decls = _locations(
        session, session.request("textDocument/definition", _tdpos(uri, pos))
    )
    included = any(_overlaps(d, loc) for d in decls for loc in locs) if decls else None
    if not locs:
        status = "NOT_ON_SYMBOL?"
    elif decls and not included:
        status = "DECLARATION_MISSING"
    else:
        status = "OK"
    return {
        "status": status,
        "raw_was_null": raw is None,
        "count": len(locs),
        "declaration": decls,
        "declaration_included": included,
        "locations": locs,
    }


def op_definition(session: LspSession, uri: str, pos: dict) -> dict:
    locs = _locations(
        session, session.request("textDocument/definition", _tdpos(uri, pos))
    )
    return {"count": len(locs), "locations": locs}


def op_rename(session: LspSession, uri: str, pos: dict, new_name: str) -> dict:
    # prepareRename answers a Range, {range, placeholder}, or null.
    prepare: Any
    try:
        raw: Any = session.request("textDocument/prepareRename", _tdpos(uri, pos))
    except RuntimeError as exc:
        prepare = {"error": str(exc)}
    else:
        prepare = raw
        if isinstance(raw, dict) and "start" in raw:
            prepare = session.location(uri, raw)
        elif isinstance(raw, dict) and isinstance(raw.get("range"), dict):
            prepare = session.location(uri, raw["range"])
    try:
        edit = session.request(
            "textDocument/rename", {**_tdpos(uri, pos), "newName": new_name}
        )
    except RuntimeError as exc:
        return {"prepare": prepare, "error": str(exc), "count": 0, "locations": []}
    edits: list[dict] = []
    for doc_uri, changes in ((edit or {}).get("changes") or {}).items():
        for c in changes:
            edits.append(
                {**session.location(doc_uri, c["range"]), "new_text": c["newText"]}
            )
    for dc in (edit or {}).get("documentChanges") or []:
        for c in dc.get("edits", []):
            edits.append(
                {
                    **session.location(dc["textDocument"]["uri"], c["range"]),
                    "new_text": c["newText"],
                }
            )
    edits.sort(key=loc_sort_key)
    return {
        "prepare": prepare,
        "status": "OK" if edits else "NO_EDITS",
        "count": len(edits),
        "locations": edits,
    }


def apply_document_edit(text: str, uri: str, encoding: str, edit: dict) -> str:
    """Apply one document's LSP edits in memory, rejecting unsupported edits."""
    if "documentChanges" in edit:
        changes = edit["documentChanges"]
        if len(changes) != 1 or changes[0].get("textDocument", {}).get("uri") != uri:
            raise ProbeError("the action does not exclusively edit the opened document")
        edits = changes[0]["edits"]
    else:
        changes = edit.get("changes", {})
        if set(changes) != {uri}:
            raise ProbeError("the action does not exclusively edit the opened document")
        edits = changes[uri]

    lines = lines_of(text)
    starts = line_starts(text)

    def offset(pos: dict) -> int:
        line, column = pos["line"], pos["character"]
        if not 0 <= line < len(lines) or column < 0:
            raise ProbeError(f"edit position outside the document (0-based): {pos}")
        index = unit_to_cp(lines[line], column, encoding)
        if units(lines[line][:index], encoding) != column:
            raise ProbeError(
                f"edit position outside a character boundary (0-based): {pos}"
            )
        return starts[line] + index

    spans = [
        (offset(e["range"]["start"]), offset(e["range"]["end"]), e["newText"])
        for e in edits
    ]
    # Reverse application order preserves the offsets and the original order
    # of insertions at the same position.
    spans.sort(key=lambda span: (span[0], span[1]))
    previous_start = len(text)
    for start, end, new_text in reversed(spans):
        if start > end or end > previous_start:
            raise ProbeError("the action contains overlapping or reversed edits")
        text = text[:start] + new_text + text[end:]
        previous_start = start
    return text


def op_code_action(
    session: LspSession, uri: str, selection: dict, apply_title: str | None = None
) -> dict:
    """Request code actions and optionally preview the edit matching a title prefix."""
    diagnostics = session.diagnostics_for(uri).get("diagnostics", [])
    actions = (
        session.request(
            "textDocument/codeAction",
            {
                "textDocument": {"uri": uri},
                "range": selection,
                "context": {"diagnostics": diagnostics},
            },
        )
        or []
    )
    if not isinstance(actions, list):
        raise ProbeError("textDocument/codeAction did not return an array or null")
    result = {"count": len(actions), "actions": actions, "range0": selection}
    if apply_title is None:
        return result
    matching = [action for action in actions if action["title"].startswith(apply_title)]
    if not matching:
        return {**result, "status": "NOT_OFFERED", "transformed_source": None}
    if len(matching) != 1:
        raise ProbeError(
            f"ambiguous action prefix {apply_title!r}: {[a['title'] for a in matching]}"
        )
    action = matching[0]
    if "disabled" not in action and "edit" not in action and "data" in action:
        action = session.request("codeAction/resolve", action)
    result["selected_action"] = action
    if "disabled" in action:
        return {**result, "status": "DISABLED", "transformed_source": None}
    if "edit" not in action:
        raise ProbeError(f"action {action['title']!r} did not return a workspace edit")
    transformed = apply_document_edit(
        session.text_for(uri), uri, session.encoding, action["edit"]
    )
    return {**result, "status": "APPLIED", "transformed_source": transformed}


def op_completion(session: LspSession, uri: str, pos: dict) -> dict:
    result = session.request("textDocument/completion", _tdpos(uri, pos))
    incomplete = False
    items = result or []
    if isinstance(result, dict):
        incomplete = bool(result.get("isIncomplete"))
        items = result.get("items") or []
    norm = sorted(
        (
            {
                "label": i.get("label"),
                "kind": COMPLETION_KINDS.get(i.get("kind"), i.get("kind")),
                "detail": i.get("detail"),
                "insert_text": i.get("insertText"),
            }
            for i in items
        ),
        key=lambda i: (str(i["label"]), str(i["detail"])),
    )
    return {"count": len(norm), "is_incomplete": incomplete, "items": norm}


def _hover_text(contents: Any) -> str:
    if contents is None:
        return ""
    if isinstance(contents, str):
        return contents
    if isinstance(contents, list):
        return "\n".join(_hover_text(c) for c in contents)
    return str(contents.get("value", ""))


def op_hover(session: LspSession, uri: str, pos: dict) -> dict:
    result = session.request("textDocument/hover", _tdpos(uri, pos))
    if result is None:
        return {"status": "NO_HOVER", "contents": None, "range": None}
    rng = result.get("range")
    return {
        "status": "OK",
        "contents": _hover_text(result.get("contents")),
        "range": session.location(uri, rng) if rng else None,
    }


def parse_lens_count(title: str | None) -> int | None:
    if not title:
        return None
    m = LENS_COUNT_RE.match(title)
    return int(m.group(1)) if m else None


def op_code_lens(session: LspSession, uri: str, cross_check: bool = True) -> dict:
    """Every lens, resolved as an editor would, with its count cross-checked.

    `refs_excl_decl` is Find References (includeDeclaration=false) at the
    lens anchor; `agree` is false when it and the lens count differ — itself
    a bug signal.
    """
    lenses = (
        session.request("textDocument/codeLens", {"textDocument": {"uri": uri}}) or []
    )
    out = []
    for lens in lenses:
        pre = (lens.get("command") or {}).get("title")
        resolved = (
            lens if lens.get("command") else session.request("codeLens/resolve", lens)
        )
        command = (resolved or {}).get("command") or {}
        title = command.get("title")
        args = command.get("arguments") or []
        arg_locs = args[2] if len(args) >= 3 and isinstance(args[2], list) else None
        row = {
            **session.location(uri, lens["range"]),
            "unresolved_title": pre,
            "resolved_title": title,
            "count": parse_lens_count(title),
            "command": command.get("command"),
            "argument_locations": None if arg_locs is None else len(arg_locs),
            "refs_excl_decl": None,
            "agree": None,
        }
        if cross_check and row["count"] is not None:
            start = lens["range"]["start"]
            refs = session.request(
                "textDocument/references",
                {
                    "textDocument": {"uri": uri},
                    "position": start,
                    "context": {"includeDeclaration": False},
                },
            )
            row["refs_excl_decl"] = len(refs or [])
            row["agree"] = row["refs_excl_decl"] == row["count"]
        out.append(row)
    out.sort(key=loc_sort_key)
    disagree = [r for r in out if r["agree"] is False]
    return {
        "status": "LENS_REFS_DISAGREE" if disagree else "OK",
        "count": len(out),
        "lenses": out,
    }


def op_symbols(session: LspSession, uri: str) -> dict:
    result = (
        session.request("textDocument/documentSymbol", {"textDocument": {"uri": uri}})
        or []
    )
    flat: list[dict] = []

    def walk(items: list[dict], prefix: str) -> None:
        for s in items:
            path = f"{prefix}/{s['name']}" if prefix else s["name"]
            if "location" in s:  # SymbolInformation
                loc = session.location(s["location"]["uri"], s["location"]["range"])
            else:
                loc = session.location(uri, s.get("selectionRange") or s["range"])
            flat.append(
                {
                    "path": path,
                    "kind": SYMBOL_KINDS.get(s.get("kind"), s.get("kind")),
                    "detail": s.get("detail"),
                    **loc,
                }
            )
            walk(s.get("children") or [], path)

    walk(result, "")
    flat.sort(key=lambda r: (*loc_sort_key(r), r["path"]))
    return {"count": len(flat), "symbols": flat}


def op_diagnostics(session: LspSession, uri: str, *, settle: bool = False) -> dict:
    params = session.diagnostics_for(uri, settle=settle)
    rows = []
    for d in params.get("diagnostics", []):
        loc = session.location(uri, d["range"])
        rows.append(
            {
                **loc,
                "line1": loc["line0"] + 1,
                "col1": loc["col0"] + 1,
                "severity": LSP_SEVERITY.get(d.get("severity", 1), d.get("severity")),
                "code": d.get("code"),
                "message": d.get("message"),
            }
        )
    rows.sort(key=lambda r: (*loc_sort_key(r), str(r["code"])))
    return {
        "count": len(rows),
        "version": params.get("version"),
        "publish": "settled" if settle else "first",
        "diagnostics": rows,
    }


def run_lsp_op(
    session: LspSession,
    op: str,
    uri: str,
    pos: dict | None,
    new_name: str | None = None,
    *,
    settle: bool = False,
) -> dict:
    if op == "code-lens":
        return op_code_lens(session, uri)
    if op == "symbols":
        return op_symbols(session, uri)
    if op == "diagnostics":
        return op_diagnostics(session, uri, settle=settle)
    if op not in POSITIONAL_OPS:
        raise ProbeError(f"unknown op {op!r}")
    if pos is None:
        raise ProbeError(f"{op} needs a position: LINE0 COL0 or --at NEEDLE")
    if op == "references":
        return op_references(session, uri, pos)
    if op == "definition":
        return op_definition(session, uri, pos)
    if op == "rename":
        if not new_name:
            raise ProbeError("rename needs --new-name")
        return op_rename(session, uri, pos, new_name)
    if op == "completion":
        return op_completion(session, uri, pos)
    return op_hover(session, uri, pos)


def _loc_cells(loc: dict) -> list[Any]:
    return [
        loc["file"],
        f"{loc['line0']}:{loc['col0']}",
        f"{loc['end_line0']}:{loc['end_col0']}",
    ]


def render_lsp(op: str, result: dict) -> str:
    out: list[str] = []
    if "status" in result:
        out.append(f"status   {result['status']}")
    if op == "code-action":
        for action in result["actions"]:
            reason = action.get("disabled", {}).get("reason")
            disabled = f" (disabled: {reason})" if reason else ""
            out.append(f"{action.get('kind', 'command')}  {action['title']}{disabled}")
        if result.get("transformed_source") is not None:
            out.extend(("", result["transformed_source"]))
        if not result["actions"]:
            out.append("0 code actions")
    elif op == "references":
        if result["status"] == "NOT_ON_SYMBOL?":
            out.append(
                "         empty — not even the declaration: the cursor is probably "
                "not on a symbol (this is NOT 'zero references')"
            )
        out.append(f"declaration included: {result['declaration_included']}")
    if op == "rename":
        out.append(f"prepareRename: {json.dumps(result['prepare'])}")
        if "error" in result:
            out.append(f"error: {result['error']}")
    if op in ("references", "definition", "rename"):
        decl = result.get("declaration") or []
        headers = ["FILE", "START0", "END0", "DECL", "TEXT"]
        rows = []
        for loc in result["locations"]:
            mark = "decl" if any(_overlaps(d, loc) for d in decl) else ""
            text = loc["text"]
            if op == "rename":
                text = f"{text!r} -> {loc['new_text']!r}"
            rows.append(
                [*_loc_cells(loc), mark, repr(text) if op != "rename" else text]
            )
        out.append(f"{result['count']} location(s)")
        if rows:
            out.append(render_table(headers, rows))
    elif op == "completion":
        out.append(f"{result['count']} item(s), isIncomplete={result['is_incomplete']}")
        rows = [[i["label"], i["kind"], i["detail"]] for i in result["items"]]
        if rows:
            out.append(render_table(["LABEL", "KIND", "DETAIL"], rows))
    elif op == "hover":
        if result["range"]:
            r = result["range"]
            out.append(
                f"range0   {r['line0']}:{r['col0']}-{r['end_line0']}:{r['end_col0']} {r['text']!r}"
            )
        out.append(result["contents"] or "(no hover)")
    elif op == "code-lens":
        rows = [
            [
                *_loc_cells(lens),
                repr(lens["text"]),
                repr(lens["unresolved_title"]),
                repr(lens["resolved_title"]),
                lens["count"],
                lens["refs_excl_decl"],
                {True: "yes", False: "NO", None: "-"}[lens["agree"]],
            ]
            for lens in result["lenses"]
        ]
        out.append(
            f"{result['count']} lens(es); titles only count after codeLens/resolve"
        )
        if rows:
            out.append(
                render_table(
                    [
                        "FILE",
                        "START0",
                        "END0",
                        "TEXT",
                        "UNRESOLVED",
                        "RESOLVED",
                        "COUNT",
                        "REFS(excl decl)",
                        "AGREE",
                    ],
                    rows,
                )
            )
    elif op == "symbols":
        rows = [[*_loc_cells(s), s["kind"], s["path"]] for s in result["symbols"]]
        out.append(f"{result['count']} symbol(s)")
        if rows:
            out.append(render_table(["FILE", "START0", "END0", "KIND", "PATH"], rows))
    elif op == "diagnostics":
        out.append(
            f"{result['count']} diagnostic(s) ({result['publish']} publishDiagnostics)"
        )
        rows = [
            [
                d["file"],
                f"{d['line1']}:{d['col1']}",
                f"{d['line0']}:{d['col0']}",
                d["severity"],
                d["code"],
                d["message"],
            ]
            for d in result["diagnostics"]
        ]
        if rows:
            out.append(
                render_table(
                    ["FILE", "LINE1:COL1", "LINE0:COL0", "SEVERITY", "CODE", "MESSAGE"],
                    rows,
                )
            )
    return "\n".join(out)


# Declarative cases


CODE_SPEC_RE = re.compile(r"^([A-Za-z]+\d+)(?:@(\d+)(?::(\d+))?)?$")
NEEDLE_SUFFIX_RE = re.compile(r"#(\d+)(?:\+(\d+))?$")
CASE_KEYS = {
    "diag_main_only",
    "name",
    "description",
    "files",
    "main",
    "dialects",
    "oracle",
    "diag",
    "lsp",
}
DIAG_KEYS = {"file", "dialects", "codes", "none", "absent", "only", "suppressed"}
LSP_KEYS = {
    "op",
    "at",
    "expect",
    "expect_declaration",
    "expect_status",
    "expect_title",
    "expect_count",
    "expect_diagnostics",
    "settle",
    "expect_agree",
    "expect_contains",
    "expect_labels",
    "new_name",
}


@dataclass(frozen=True)
class CodeSpec:
    code: str
    line1: int | None = None
    col1: int | None = None

    def matches(self, row: dict) -> bool:
        if self.code.upper() not in {c.upper() for c in row_codes(row)}:
            return False
        if self.line1 is not None and row["line1"] != self.line1:
            return False
        return self.col1 is None or row["col1"] == self.col1

    def __str__(self) -> str:
        s = self.code
        if self.line1 is not None:
            s += f"@{self.line1}"
            if self.col1 is not None:
                s += f":{self.col1}"
        return s


def parse_code_spec(text: str) -> CodeSpec:
    """`W308`, `W308@4` or `W308@4:4` (1-based line:col, as the CLI prints)."""
    m = CODE_SPEC_RE.match(text.strip())
    if not m:
        raise ProbeError(
            f"bad code spec {text!r}; want CODE, CODE@LINE or CODE@LINE:COL"
        )
    return CodeSpec(
        m.group(1).upper(),
        int(m.group(2)) if m.group(2) else None,
        int(m.group(3)) if m.group(3) else None,
    )


@dataclass(frozen=True)
class NeedleRef:
    file: str
    needle: str
    nth: int = 1
    offset: int = 0

    def __str__(self) -> str:
        s = f"{self.file}:{self.needle}#{self.nth}"
        return s + (f"+{self.offset}" if self.offset else "")


def parse_needle_ref(spec: Any, files: Sequence[str], default_file: str) -> NeedleRef:
    """`"a.tcl:needle#2+3"` or `{file, needle, nth, offset}`.

    The `file:` prefix counts only when it names one of the case's files, so
    a needle such as `::Foo::m` is never split. `#N` is the 1-based
    occurrence and `+K` the code-point offset into the needle.
    """
    if isinstance(spec, dict):
        unknown = set(spec) - {"file", "needle", "nth", "offset"}
        if unknown or "needle" not in spec:
            raise ProbeError(f"bad needle table {spec!r}")
        file = spec.get("file", default_file)
        if file not in files:
            raise ProbeError(f"needle file {file!r} is not one of {list(files)}")
        return NeedleRef(
            file, spec["needle"], int(spec.get("nth", 1)), int(spec.get("offset", 0))
        )
    if not isinstance(spec, str):
        raise ProbeError(f"bad needle {spec!r}")
    file = default_file
    head, sep, rest = spec.partition(":")
    if sep and head in files:
        file, spec = head, rest
    nth, offset = 1, 0
    m = NEEDLE_SUFFIX_RE.search(spec)
    if m:
        nth = int(m.group(1))
        offset = int(m.group(2) or 0)
        spec = spec[: m.start()]
    return NeedleRef(file, spec, nth, offset)


@dataclass
class DiagExpect:
    file: str | None = None
    dialects: list[str] | None = None
    codes: list[CodeSpec] = field(default_factory=list)
    none: bool = False
    absent: list[str] = field(default_factory=list)
    only: bool = False
    suppressed: list[CodeSpec] = field(default_factory=list)


@dataclass
class LspCheck:
    op: str
    at: NeedleRef | None
    spec: dict


@dataclass
class Case:
    name: str
    files: dict[str, str]
    main: str
    dialects: list[str]
    oracle: str | dict | None
    diag: list[DiagExpect]
    lsp: list[LspCheck]
    description: str = ""
    diag_main_only: bool = False


def _as_list(value: Any, what: str) -> list:
    if value is None:
        return []
    if isinstance(value, list):
        return value
    if isinstance(value, dict):
        return [value]
    raise ProbeError(f"{what} must be a table or array of tables")


def parse_cases(data: dict) -> list[Case]:
    raw_cases = data.get("case")
    if not isinstance(raw_cases, list) or not raw_cases:
        raise ProbeError("case file has no [[case]] entries")
    cases = []
    seen: set[str] = set()
    for i, rc in enumerate(raw_cases):
        unknown = set(rc) - CASE_KEYS
        name = rc.get("name") or f"case{i + 1}"
        if unknown:
            raise ProbeError(f"case {name!r}: unknown keys {sorted(unknown)}")
        if name in seen:
            raise ProbeError(f"duplicate case name {name!r}")
        seen.add(name)
        files = rc.get("files")
        if not isinstance(files, dict) or not files:
            raise ProbeError(
                f"case {name!r}: needs a [case.files] table of name = text"
            )
        for fname, text in files.items():
            if not isinstance(text, str) or "/" in fname or fname.startswith("."):
                raise ProbeError(f"case {name!r}: bad file entry {fname!r}")
        names = list(files)
        main = rc.get("main", names[0])
        if main not in files:
            raise ProbeError(f"case {name!r}: main {main!r} is not a case file")
        dialects = rc.get("dialects", ["tcl8.6"])
        if not isinstance(dialects, list) or not dialects:
            raise ProbeError(f"case {name!r}: dialects must be a non-empty list")
        oracle = rc.get("oracle")
        if oracle is not None and not isinstance(oracle, (str, dict)):
            raise ProbeError(f"case {name!r}: oracle must be a string or table")
        diag = []
        for d in _as_list(rc.get("diag"), f"case {name!r} diag"):
            unknown = set(d) - DIAG_KEYS
            if unknown:
                raise ProbeError(f"case {name!r} diag: unknown keys {sorted(unknown)}")
            if d.get("file") is not None and d["file"] not in files:
                raise ProbeError(f"case {name!r} diag: file {d['file']!r} unknown")
            diag.append(
                DiagExpect(
                    file=d.get("file"),
                    dialects=d.get("dialects"),
                    codes=[parse_code_spec(c) for c in d.get("codes", [])],
                    none=bool(d.get("none", False)),
                    absent=[c.upper() for c in d.get("absent", [])],
                    only=bool(d.get("only", False)),
                    suppressed=[parse_code_spec(c) for c in d.get("suppressed", [])],
                )
            )
        lsp = []
        for spec in _as_list(rc.get("lsp"), f"case {name!r} lsp"):
            unknown = set(spec) - LSP_KEYS
            if unknown:
                raise ProbeError(f"case {name!r} lsp: unknown keys {sorted(unknown)}")
            op = spec.get("op")
            if op not in LSP_OPS:
                raise ProbeError(f"case {name!r} lsp: op must be one of {LSP_OPS}")
            at = spec.get("at")
            needle = parse_needle_ref(at, names, main) if at is not None else None
            if op in POSITIONAL_OPS and needle is None:
                raise ProbeError(f"case {name!r} lsp {op}: needs at = {{needle = ...}}")
            lsp.append(LspCheck(op, needle, spec))
        cases.append(
            Case(
                name,
                dict(files),
                main,
                list(dialects),
                oracle,
                diag,
                lsp,
                rc.get("description", ""),
                bool(rc.get("diag_main_only", False)),
            )
        )
    return cases


def load_cases(path: Path) -> list[Case]:
    try:
        with path.open("rb") as fh:
            data = tomllib.load(fh)
    except (OSError, tomllib.TOMLDecodeError) as exc:
        raise ProbeError(f"cannot read case file {path}: {exc}") from exc
    return parse_cases(data)


@dataclass
class CheckResult:
    case: str
    check: str
    passed: bool
    detail: list[str] = field(default_factory=list)
    dialect: str | None = None

    def as_json(self) -> dict:
        return {
            "case": self.case,
            "dialect": self.dialect,
            "check": self.check,
            "passed": self.passed,
            "detail": self.detail,
        }

    def render(self) -> str:
        where = f" [{self.dialect}]" if self.dialect else ""
        head = f"{'PASS' if self.passed else 'FAIL'}  {self.case}{where}  {self.check}"
        return "\n".join([head, *(f"      {d}" for d in self.detail)])


def _brief(row: dict) -> str:
    pos = f"@{row['line1']}:{row['col1']}" if row["line1"] is not None else ""
    code = row["code"] or row["producer"]
    text = f"{row['file']}:{code}{pos} {row['severity']} {row['message']!r}"
    if row["suppressed"]:
        text += f" [suppressed: {row['reason']}]"
    return text


def evaluate_diag(
    case: str, dialect: str, expect: DiagExpect, rows: Sequence[dict]
) -> list[CheckResult]:
    """Compare one dialect's normalised rows with a diag expectation."""
    scoped = [r for r in rows if expect.file is None or r["file"] == expect.file]
    active = [r for r in scoped if not r["suppressed"]]
    hidden = [r for r in scoped if r["suppressed"]]
    scope = f" in {expect.file}" if expect.file else ""
    results: list[CheckResult] = []
    actual = [f"actual: {_brief(r)}" for r in active] or ["actual: (no diagnostics)"]

    if expect.codes:
        pool = list(active)
        missing = []
        for spec in expect.codes:
            hit = next((r for r in pool if spec.matches(r)), None)
            if hit is None:
                missing.append(spec)
            else:
                pool.remove(hit)
        detail = []
        for spec in missing:
            detail.append(f"missing {spec}")
            same = [r for r in active if spec.code in row_codes(r)]
            detail += [f"  same code elsewhere: {_brief(r)}" for r in same]
            why = [r for r in hidden if CodeSpec(spec.code).matches(r)]
            detail += [f"  suppressed: {_brief(r)}" for r in why]
        if missing:
            detail += actual
        label = ", ".join(str(c) for c in expect.codes)
        results.append(
            CheckResult(
                case, f"diag codes{scope} [{label}]", not missing, detail, dialect
            )
        )
    if expect.none:
        results.append(
            CheckResult(
                case,
                f"diag none{scope}",
                not active,
                [] if not active else actual,
                dialect,
            )
        )
    if expect.absent:
        bad = [r for r in active if row_codes(r) & set(expect.absent)]
        results.append(
            CheckResult(
                case,
                f"diag absent{scope} [{', '.join(expect.absent)}]",
                not bad,
                [f"unexpected: {_brief(r)}" for r in bad],
                dialect,
            )
        )
    if expect.only:
        allowed = {c.code for c in expect.codes}
        extra = [r for r in active if not row_codes(r) <= allowed]
        results.append(
            CheckResult(
                case,
                f"diag only{scope} [{', '.join(sorted(allowed))}]",
                not extra,
                [f"unexpected: {_brief(r)}" for r in extra],
                dialect,
            )
        )
    if expect.suppressed:
        missing_s = [
            s for s in expect.suppressed if not any(s.matches(r) for r in hidden)
        ]
        detail = [f"not suppressed: {s}" for s in missing_s]
        if missing_s:
            detail += [f"suppressed rows: {_brief(r)}" for r in hidden] or [
                "(none suppressed)"
            ]
        results.append(
            CheckResult(
                case,
                f"diag suppressed{scope} [{', '.join(str(s) for s in expect.suppressed)}]",
                not missing_s,
                detail,
                dialect,
            )
        )
    return results


def evaluate_oracle(case: str, expectation: str, oracle: dict) -> CheckResult:
    """`ok`, `error`, or an error substring, against one tclsh run."""
    status = oracle["status"]
    transcript = [f"tclsh: {oracle['tclsh']} -> {status} (exit {oracle['exit_code']})"]
    transcript += [f"stderr: {ln}" for ln in oracle["stderr"].splitlines()[:6]]
    if status == "n/a":
        return CheckResult(
            case,
            f"oracle {expectation!r}",
            False,
            [f"no oracle: {oracle['first_line']}"],
            oracle["dialect"],
        )
    if expectation == "ok":
        passed = status == "ok"
    elif expectation == "error":
        passed = status == "error"
    else:
        passed = status == "error" and expectation in oracle["stderr"]
    return CheckResult(
        case,
        f"oracle {expectation!r}",
        passed,
        [] if passed else transcript,
        oracle["dialect"],
    )


def _needle_pos(case: Case, ref: NeedleRef, encoding: str) -> dict:
    pos = locate(case.files[ref.file], ref.needle, ref.nth, ref.offset, encoding)
    return {**pos, "file": ref.file}


def evaluate_lsp(
    case: Case, check: LspCheck, session: LspSession, uris: dict[str, str]
) -> list[CheckResult]:
    spec = check.spec
    names = list(case.files)
    label = f"lsp {check.op}" + (f" at {check.at}" if check.at else "")
    try:
        pos = _needle_pos(case, check.at, session.encoding) if check.at else None
        uri = uris[check.at.file] if check.at else uris[case.main]
        result = run_lsp_op(
            session,
            check.op,
            uri,
            pos,
            spec.get("new_name"),
            settle=spec.get("settle", False),
        )
    except ProbeError as exc:
        return [CheckResult(case.name, label, False, [f"error: {exc}"])]
    out: list[CheckResult] = []
    where = f" ({pos['line0']}:{pos['col0']} 0-based)" if pos else ""

    if "expect" in spec and check.op in ("references", "definition", "rename"):
        expected: dict[tuple, str] = {}
        try:
            for item in spec["expect"]:
                ref = parse_needle_ref(
                    item, names, check.at.file if check.at else case.main
                )
                p = _needle_pos(case, ref, session.encoding)
                expected[(ref.file, p["line0"], p["col0"])] = str(ref)
        except ProbeError as exc:
            return [CheckResult(case.name, label, False, [f"bad expectation: {exc}"])]
        actual = {
            (loc["file"], loc["line0"], loc["col0"]): loc for loc in result["locations"]
        }
        missing = sorted(set(expected) - set(actual))
        extra = sorted(set(actual) - set(expected))
        detail = [
            f"missing {expected[k]} = {k[0]}:{k[1]}:{k[2]} (0-based)" for k in missing
        ]
        detail += [
            f"unexpected {k[0]}:{k[1]}:{k[2]} (0-based) {actual[k]['text']!r}"
            for k in extra
        ]
        if detail and result.get("status"):
            detail.append(f"status: {result['status']}")
        out.append(CheckResult(case.name, f"{label}{where} expect", not detail, detail))
    if "expect_declaration" in spec and check.op == "references":
        want = bool(spec["expect_declaration"])
        got = result["declaration_included"]
        out.append(
            CheckResult(
                case.name,
                f"{label} declaration_included == {want}",
                got == want,
                [] if got == want else [f"actual: {got} (status {result['status']})"],
            )
        )
    if "expect_status" in spec:
        got = result.get("status")
        out.append(
            CheckResult(
                case.name,
                f"{label} status == {spec['expect_status']}",
                got == spec["expect_status"],
                [] if got == spec["expect_status"] else [f"actual: {got}"],
            )
        )
    if check.op == "code-lens" and any(
        k in spec for k in ("expect_title", "expect_count", "expect_agree")
    ):
        lens = _lens_at(result["lenses"], pos, check.at.file if check.at else case.main)
        if lens is None:
            rows = [
                f"lens {lens_['line0']}:{lens_['col0']} {lens_['text']!r} {lens_['resolved_title']!r}"
                for lens_ in result["lenses"]
            ]
            out.append(
                CheckResult(
                    case.name,
                    f"{label}{where}",
                    False,
                    ["no lens at that position", *rows],
                )
            )
        else:
            for key, field_ in (
                ("expect_title", "resolved_title"),
                ("expect_count", "count"),
                ("expect_agree", "agree"),
            ):
                if key in spec:
                    ok = lens[field_] == spec[key]
                    actual = (
                        f"actual: {field_}={lens[field_]!r} "
                        f"(unresolved {lens['unresolved_title']!r}, "
                        f"refs excl decl {lens['refs_excl_decl']})"
                    )
                    out.append(
                        CheckResult(
                            case.name,
                            f"{label}{where} {field_} == {spec[key]!r}",
                            ok,
                            [] if ok else [actual],
                        )
                    )
    if "expect_contains" in spec and check.op == "hover":
        text = result["contents"] or ""
        ok = spec["expect_contains"] in text
        out.append(
            CheckResult(
                case.name,
                f"{label}{where} contains {spec['expect_contains']!r}",
                ok,
                [] if ok else [f"actual: {text!r}"],
            )
        )
    if "expect_labels" in spec and check.op == "completion":
        labels = {i["label"] for i in result["items"]}
        missing = [x for x in spec["expect_labels"] if x not in labels]
        out.append(
            CheckResult(
                case.name,
                f"{label}{where} labels {spec['expect_labels']}",
                not missing,
                [f"missing {missing}", f"actual: {sorted(labels)}"] if missing else [],
            )
        )
    if check.op == "diagnostics" and "expect_diagnostics" in spec:
        rows = result["diagnostics"]
        wanted = [parse_code_spec(code) for code in spec["expect_diagnostics"]]
        missing = [
            code for code in wanted if not any(code.matches(row) for row in rows)
        ]
        extra = [row for row in rows if not any(code.matches(row) for code in wanted)]
        detail = [f"missing {code} (1-based)" for code in missing]
        detail += [
            f"unexpected {row['code']}@{row['line1']}:{row['col1']} (1-based)"
            for row in extra
        ]
        out.append(
            CheckResult(
                case.name, f"{label} {result['publish']} publish", not detail, detail
            )
        )
    if "expect_count" in spec and check.op != "code-lens":
        ok = result.get("count") == spec["expect_count"]
        out.append(
            CheckResult(
                case.name,
                f"{label}{where} count == {spec['expect_count']}",
                ok,
                [] if ok else [f"actual: {result.get('count')}"],
            )
        )
    if not out:
        out.append(
            CheckResult(
                case.name, label, False, ["check has no expect_* key for this op"]
            )
        )
    return out


def _lens_at(lenses: list[dict], pos: dict | None, file: str) -> dict | None:
    if pos is None:
        return None
    for lens in lenses:
        if lens["file"] != file or lens["line0"] != pos["line0"]:
            continue
        if lens["col0"] <= pos["col0"] <= lens["end_col0"]:
            return lens
    return None


def run_case(
    case: Case,
    tcl_bin: Path,
    server_bin: Path | None,
    scan_timeout: float | None = None,
) -> list[CheckResult]:
    results: list[CheckResult] = []
    with tempfile.TemporaryDirectory(prefix=f"tcl-probe-{case.name}-") as tmp:
        root = Path(tmp)
        paths = []
        for name, text in case.files.items():
            p = root / name
            p.write_text(text, encoding="utf-8")
            paths.append(p)
        for dialect in case.dialects:
            if case.diag:
                try:
                    run = run_tcl_diag(
                        tcl_bin,
                        [str(root / case.main)]
                        if case.diag_main_only
                        else list(map(str, paths)),
                        dialect,
                        show_suppressed=True,
                        base=root,
                    )
                except ProbeError as exc:
                    results.append(
                        CheckResult(case.name, "tcl diag", False, [str(exc)], dialect)
                    )
                    continue
                for expect in case.diag:
                    if expect.dialects and dialect not in expect.dialects:
                        continue
                    results += evaluate_diag(case.name, dialect, expect, run.rows)
            want = (
                case.oracle.get(dialect)
                if isinstance(case.oracle, dict)
                else case.oracle
            )
            if want is not None:
                oracle = run_oracle(root / case.main, dialect, label=case.main)
                results.append(evaluate_oracle(case.name, want, oracle))
        if case.lsp:
            if server_bin is None:
                results.append(
                    CheckResult(case.name, "lsp", False, ["no tcl-lsp-server binary"])
                )
                return results
            try:
                with LspSession(root, server_bin, scan_timeout) as session:
                    uris = {}
                    for name in [n for n in case.files if n != case.main] + [case.main]:
                        uris[name] = session.open(root / name)
                    # Opening a file refreshes its index. Wait for each open
                    # document before querying navigation across the workspace.
                    if len(uris) > 1:
                        for uri in uris.values():
                            session.diagnostics_for(uri)
                    for check in case.lsp:
                        results += evaluate_lsp(case, check, session, uris)
            except ProbeError as exc:
                results.append(CheckResult(case.name, "lsp session", False, [str(exc)]))
    return results


# CLI


def _emit(payload: dict, as_json: bool, text: str) -> None:
    if as_json:
        print(json.dumps(payload, indent=2, sort_keys=False, ensure_ascii=False))
    else:
        print(text)


def cmd_diag(args: argparse.Namespace) -> int:
    if not args.files and not args.source:
        raise ProbeError("diag needs FILE... or --source CODE")
    for f in args.files:
        if not Path(f).exists():
            raise ProbeError(f"no such file: {f}")
    tcl_bin = find_tcl_bin(args.tcl_bin)
    info = binary_info(tcl_bin, newest_source())
    warnings = check_fresh([info], args.require_fresh)
    base = Path.cwd()
    dialects = args.dialect or ["auto"]
    runs = [
        run_tcl_diag(
            tcl_bin,
            args.files,
            d,
            sources=args.source,
            show_suppressed=args.show_suppressed,
            enable=args.enable,
            disable=args.disable,
            base=base,
        )
        for d in dialects
    ]
    all_rows = sorted((r for run in runs for r in run.rows), key=row_sort_key)
    shown = filter_rows(all_rows, args.code, args.severity)
    summary = []
    for run in runs:
        for entry in run.payload:
            file = display_path(entry["file"], base)
            mine = [r for r in run.rows if r["file"] == file]
            summary.append(
                {
                    "file": file,
                    "dialect": run.dialect,
                    "exit_code": run.exit_code,
                    "diagnostics": sum(1 for r in mine if not r["suppressed"]),
                    "suppressed": sum(1 for r in mine if r["suppressed"]),
                    "shown_after_filter": sum(
                        1
                        for r in shown
                        if r["file"] == file and r["dialect"] == run.dialect
                    ),
                }
            )
    summary.sort(key=lambda s: (s["file"], s["dialect"]))
    oracles: list[dict] = []
    if args.oracle:
        with tempfile.TemporaryDirectory(prefix="tcl-probe-inline-") as tmp:
            targets: list[tuple[str, Path]] = [
                (display_path(str(Path(f).resolve()), base), Path(f).resolve())
                for f in args.files
                if Path(f).is_file()
            ]
            for i, src in enumerate(args.source, 1):
                p = Path(tmp) / f"inline-{i}.tcl"
                p.write_text(src, encoding="utf-8")
                targets.append((f"<inline:{i}>", p))
            for run in runs:
                for label, path in targets:
                    o = run_oracle(path, run.dialect, label=label)
                    o["verdict"] = oracle_verdict(
                        o, [r for r in run.rows if r["file"] == label]
                    )
                    oracles.append(o)
        oracles.sort(key=lambda o: (o["file"], o["dialect"]))
    payload = {
        "tool": "tcl-probe diag",
        "binary": info,
        "warnings": warnings,
        "positions": POSITIONS_NOTE,
        "runs": [r.as_json() for r in runs],
        "filters": {"codes": args.code, "severities": args.severity},
        "diagnostics": shown,
        "summary": summary,
        "oracle": oracles,
    }
    lines = [describe_binary("binary", info), *warnings]
    lines += [f"run      {shlex.join(r.command)}  -> exit {r.exit_code}" for r in runs]
    lines.append(POSITIONS_NOTE)
    if args.code or args.severity:
        lines.append(
            f"filters  codes={args.code or 'any'} severities={args.severity or 'any'}"
        )
    lines.append("")
    lines.append(diag_table(shown) if shown else "(no rows match)")
    lines.append("")
    lines.append(
        render_table(
            ["FILE", "DIALECT", "RUN_EXIT", "DIAGNOSTICS", "SUPPRESSED", "SHOWN"],
            [
                [
                    s["file"],
                    s["dialect"],
                    s["exit_code"],
                    s["diagnostics"],
                    s["suppressed"],
                    s["shown_after_filter"],
                ]
                for s in summary
            ],
        )
    )
    lines.append(
        "(each count is from parsed JSON with the input present in the output; 0 is a real zero)"
    )
    if oracles:
        lines.append("")
        lines.append(
            render_table(
                [
                    "FILE",
                    "DIALECT",
                    "TCLSH",
                    "STATUS",
                    "ERR_LINE1",
                    "VERDICT",
                    "FIRST_LINE",
                ],
                [
                    [
                        o["file"],
                        o["dialect"],
                        Path(o["tclsh"]).name if o["tclsh"] else None,
                        o["status"],
                        o["error_line1"],
                        o["verdict"],
                        o["first_line"],
                    ]
                    for o in oracles
                ],
            )
        )
    _emit(payload, args.json, "\n".join(lines))
    return 0


def cmd_lsp(args: argparse.Namespace) -> int:
    if args.settle and args.op != "diagnostics":
        raise ProbeError("--settle requires lsp diagnostics")
    path = Path(args.file).resolve()
    if not path.is_file():
        raise ProbeError(f"no such file: {args.file}")
    if args.pos and len(args.pos) != 2:
        raise ProbeError("give a position as LINE0 COL0 (0-based) or --at NEEDLE")
    if args.pos and args.at:
        raise ProbeError("give LINE0 COL0 or --at, not both")
    if args.op == "rename" and not args.new_name:
        raise ProbeError("rename needs --new-name")
    server_bin = find_server_bin(args.server_bin)
    info = binary_info(server_bin, newest_source())
    warnings = check_fresh([info], args.require_fresh)
    server_dir = Path(args.server_dir).resolve() if args.server_dir else path.parent
    with LspSession(server_dir, server_bin, args.scan_timeout) as session:
        for extra in args.also_open:
            session.open(Path(extra).resolve())
        uri = session.open(path, args.language_id)
        text = session.texts[uri]
        pos: dict[str, Any] | None = None
        if args.at:
            pos = locate(text, args.at, args.nth, args.offset, session.encoding)
        elif args.pos:
            pos = {"line0": int(args.pos[0]), "col0": int(args.pos[1])}
        if pos is not None:
            pos["word"] = word_at(text, pos["line0"], pos["col0"], session.encoding)
        if args.op == "code-action":
            if pos is None:
                raise ProbeError(
                    "code-action needs a position: LINE0 COL0 or --at NEEDLE"
                )
            start = _tdpos(uri, pos)["position"]
            end = start
            if args.select:
                if not args.at:
                    raise ProbeError("--select needs --at NEEDLE")
                last = locate(text, args.at, args.nth, len(args.at), session.encoding)
                end = _tdpos(uri, last)["position"]
            if args.end is not None:
                if args.select:
                    raise ProbeError("give --select or --end, not both")
                end = dict(zip(("line", "character"), args.end, strict=True))
            result = op_code_action(
                session, uri, {"start": start, "end": end}, args.apply
            )
        else:
            result = run_lsp_op(
                session, args.op, uri, pos, args.new_name, settle=args.settle
            )
        encoding = session.encoding
    payload = {
        "tool": f"tcl-probe lsp {args.op}",
        "binary": info,
        "warnings": warnings,
        "server_dir": str(server_dir),
        "file": display_path(str(path), server_dir),
        "position_encoding": encoding,
        "position": pos,
        "result": result,
    }
    lines = [describe_binary("server", info), *warnings]
    lines.append(f"root     {server_dir}")
    lines.append(f"file     {payload['file']}  (positionEncoding {encoding})")
    if pos is not None:
        how = f"--at {pos['needle']!r} #{pos['nth']}" if "needle" in pos else "given"
        lines.append(
            f"position line0:col0 {pos['line0']}:{pos['col0']} (0-based, {how}; "
            f"1-based {pos['line0'] + 1}:{pos['col0'] + 1}) on {pos['word']!r}"
        )
    lines.append(render_lsp(args.op, result))
    _emit(payload, args.json, "\n".join(lines))
    return 1 if result.get("status") in ("LENS_REFS_DISAGREE",) and args.strict else 0


def cmd_cases(args: argparse.Namespace) -> int:
    cases = load_cases(Path(args.casefile))
    if args.only:
        selected = [
            c
            for c in cases
            if any(fnmatch.fnmatchcase(c.name, pat) for pat in args.only)
        ]
        if not selected:
            raise ProbeError(
                f"--only {args.only} matches none of {[c.name for c in cases]}"
            )
        cases = selected
    tcl_bin = find_tcl_bin(args.tcl_bin)
    source = newest_source()
    infos = [binary_info(tcl_bin, source)]
    server_bin = None
    if any(c.lsp for c in cases):
        server_bin = find_server_bin(args.server_bin)
        infos.append(binary_info(server_bin, source))
    warnings = check_fresh(infos, args.require_fresh)
    results: list[CheckResult] = []
    for case in cases:
        results += run_case(case, tcl_bin, server_bin, args.scan_timeout)
    failed = [r for r in results if not r.passed]
    summary = (
        f"summary: {len(results)} check(s) in {len(cases)} case(s): "
        f"{len(results) - len(failed)} passed, {len(failed)} failed"
    )
    payload = {
        "tool": "tcl-probe cases",
        "casefile": args.casefile,
        "binaries": infos,
        "warnings": warnings,
        "results": [r.as_json() for r in results],
        "passed": len(results) - len(failed),
        "failed": len(failed),
    }
    labels = ["binary", "server"]
    lines = [describe_binary(labels[i], info) for i, info in enumerate(infos)]
    lines += warnings
    lines.append(f"cases    {args.casefile}")
    lines.append("")
    lines += [r.render() for r in results]
    lines.append("")
    lines.append(summary)
    _emit(payload, args.json, "\n".join(lines))
    return 1 if failed else 0


def build_parser() -> argparse.ArgumentParser:
    common = argparse.ArgumentParser(add_help=False)
    common.add_argument("--json", action="store_true", help="machine-readable output")
    common.add_argument(
        "--require-fresh",
        action="store_true",
        help="fail (exit 2) when a source input is newer than the binary",
    )
    lsp_common = argparse.ArgumentParser(add_help=False)
    lsp_common.add_argument(
        "--server-bin", help="tcl-lsp-server to drive (default: newest under target/)"
    )
    lsp_common.add_argument(
        "--scan-timeout", type=float, default=None, help="workspace scan ceiling (s)"
    )

    parser = argparse.ArgumentParser(
        prog="tcl_probe.py",
        description="Deterministic probe of `tcl diag` and the Tcl LSP server.",
    )
    sub = parser.add_subparsers(dest="command", required=True)

    d = sub.add_parser("diag", parents=[common], help="normalised `tcl diag --json`")
    d.add_argument("files", nargs="*", metavar="FILE")
    d.add_argument(
        "--dialect", action="append", default=[], help="repeatable; one run each"
    )
    d.add_argument("--code", action="append", default=[], help="keep only these codes")
    d.add_argument("--severity", action="append", default=[], choices=SEVERITIES)
    d.add_argument("--show-suppressed", action="store_true")
    d.add_argument(
        "--oracle", action="store_true", help="also run each file under tclsh"
    )
    d.add_argument("--source", action="append", default=[], metavar="CODE")
    d.add_argument("--enable", action="append", default=[], metavar="CODE")
    d.add_argument("--disable", action="append", default=[], metavar="CODE")
    d.add_argument("--tcl-bin", help="tcl binary (default: newest under target/)")
    d.set_defaults(func=cmd_diag)

    lsp = sub.add_parser(
        "lsp", parents=[common, lsp_common], help="one LSP request, normalised"
    )
    lsp.add_argument("op", choices=(*LSP_OPS, "code-action"))
    lsp.add_argument("file")
    lsp.add_argument("pos", nargs="*", metavar="LINE0 COL0", help="0-based position")
    lsp.add_argument("--at", help="locate the position by this text (0-based result)")
    lsp.add_argument("--nth", type=int, default=1, help="1-based occurrence of --at")
    lsp.add_argument(
        "--offset", type=int, default=0, help="code points into the --at needle"
    )
    lsp.add_argument("--new-name", help="rename target")
    lsp.add_argument("--language-id", default="tcl", help="LSP didOpen language ID")
    lsp.add_argument(
        "--select", action="store_true", help="code-action: select the --at needle"
    )
    lsp.add_argument(
        "--end",
        nargs=2,
        type=int,
        metavar=("LINE0", "COL0"),
        help="code-action: end of selection (0-based)",
    )
    lsp.add_argument(
        "--apply",
        metavar="TITLE_PREFIX",
        help="code-action: preview the matching edit in memory",
    )
    lsp.add_argument(
        "--server-dir", help="workspace root (default: the file's directory)"
    )
    lsp.add_argument("--also-open", action="append", default=[], metavar="FILE")
    lsp.add_argument(
        "--strict", action="store_true", help="exit 1 when lens and references disagree"
    )
    lsp.add_argument(
        "--settle", action="store_true", help="wait for settled workspace diagnostics"
    )
    lsp.set_defaults(func=cmd_lsp)

    c = sub.add_parser(
        "cases", parents=[common, lsp_common], help="run a TOML case file"
    )
    c.add_argument("casefile")
    c.add_argument(
        "--only", action="append", default=[], metavar="NAME", help="case name or glob"
    )
    c.add_argument("--tcl-bin", help="tcl binary (default: newest under target/)")
    c.set_defaults(func=cmd_cases)
    return parser


def main(argv: Sequence[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    try:
        return args.func(args)
    except (ProbeError, RuntimeError) as exc:
        print(f"tcl-probe: error: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
