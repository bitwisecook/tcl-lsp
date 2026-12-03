#!/usr/bin/env python3
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Capture and compare the diagnostics every surface reports.

A change to the type the diagnostic surfaces report through is verified by
output (docs/design/compiler/crate-split/05-tcl-model.md, *The golden-diff
check*). `capture` runs the corpus through the three surfaces and writes one
JSON line per (surface, verb, dialect, file):

- CLI: `tcl diag --json`, `tcl lint --json` and `tcl validate --json`, one
  process per verb and dialect over the whole corpus;
- MCP: the `analyze`, `validate`, `review` and `code_actions` tools (the last
  over each file's whole range), one `tcl-mcp` process per dialect;
- LSP: `textDocument/publishDiagnostics` after the deep pass, then
  `textDocument/codeAction` over the whole document with those diagnostics,
  one `tcl-lsp-server` per corpus root, driven in the foreground through
  `.claude/skills/lsp-client/lsp_client.py`.

Every file runs under its declared dialect (auto-detection, `auto` below);
`--dialects` adds forced profiles for the CLI and MCP captures. The
normalisation sorts object keys, sorts every list of objects that carry a
`code` by (start, end, code) with the whole entry as the final tie-break, and
writes paths relative to the repository root. Messages, severities, fix
texts, fix safety and data payloads are compared exactly.

`diff BASE HEAD` compares two captures line by line and fails on any line
that differs, unless the line is listed in `--allow` (one JSON line per
allowed difference, as `diff` prints it). The design's difference table is
empty, so the default allow list is too.

    python3 scripts/dev/diagnostic-goldens.py capture OUT
    python3 scripts/dev/diagnostic-goldens.py diff BASE HEAD [--allow FILE]
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

REPO = Path(__file__).resolve().parents[2]
CORPUS_ROOTS = (
    "docs/work/name-handling/handover/oo-dispatch-probe",
    "tests/fixtures",
)
CLI_VERBS = ("diag", "lint", "validate")
MCP_TOOLS = ("analyze", "validate", "review", "code_actions")
AUTO = "auto"
DEFAULT_EXTRA_DIALECTS = ("f5-irules", "jim", "tcl8.4")
CAPTURE_FILES = ("cli.jsonl", "mcp.jsonl", "lsp.jsonl")
DEEP_MARKER = "[timing] deep diagnostics"


def corpus_files(root: Path) -> list[Path]:
    """Every `.tcl` file under the corpus roots, sorted."""
    files: list[Path] = []
    for rel in CORPUS_ROOTS:
        files.extend(sorted((root / rel).rglob("*.tcl")))
    return files


def _position(entry: dict) -> tuple:
    """(start, end) of a diagnostic-shaped entry, whatever its surface."""
    rng = entry.get("range")
    if isinstance(rng, dict) and "start" in rng:
        start, end = rng.get("start", {}), rng.get("end", {})
        return (
            (start.get("line", -1), start.get("character", -1)),
            (end.get("line", -1), end.get("character", -1)),
        )
    start = (
        entry.get("line", entry.get("start_line", -1)),
        entry.get("column", entry.get("character", entry.get("start_character", -1))),
    )
    end = (
        entry.get("end_line", -1),
        entry.get("end_column", entry.get("end_character", -1)),
    )
    return (start, end)


def canonical(value: Any) -> str:
    """Key-sorted, compact JSON."""
    return json.dumps(value, sort_keys=True, ensure_ascii=False, separators=(",", ":"))


def normalise(value: Any, root: str) -> Any:
    """Sort keys and diagnostic lists; make repository paths relative."""
    if isinstance(value, dict):
        return {key: normalise(item, root) for key, item in value.items()}
    if isinstance(value, list):
        items = [normalise(item, root) for item in value]
        if items and all(isinstance(item, dict) and "code" in item for item in items):
            items.sort(
                key=lambda item: (
                    _position(item),
                    str(item.get("code")),
                    canonical(item),
                )
            )
        return items
    if isinstance(value, str):
        return value.replace(root + "/", "").replace(Path(root).as_uri() + "/", "")
    return value


def record(surface: str, verb: str, dialect: str, file: str, result: Any) -> str:
    return canonical(
        {
            "surface": surface,
            "verb": verb,
            "dialect": dialect,
            "file": file,
            "result": result,
        }
    )


def _split_by_file(payload: Any, root: str) -> dict[str, Any]:
    """One result per input file, from a CLI verb's whole-run JSON."""
    if isinstance(payload, list):
        return {
            entry.get("file", ""): {k: v for k, v in entry.items() if k != "file"}
            for entry in normalise(payload, root)
        }
    payload = normalise(payload, root)
    errors = payload.pop("errors", []) if isinstance(payload, dict) else []
    split: dict[str, Any] = {"": payload}
    for error in errors:
        split.setdefault(error.get("file", ""), []).append(error)
    return split


def capture_cli(
    tcl: str, files: list[Path], dialects: list[str], root: str
) -> list[str]:
    lines: list[str] = []
    for dialect in dialects:
        for verb in CLI_VERBS:
            argv = [tcl, verb, "--json"]
            if dialect != AUTO:
                argv += ["--dialect", dialect]
            argv += [str(path) for path in files]
            done = subprocess.run(
                argv, cwd=root, capture_output=True, text=True, check=False
            )
            try:
                payload = json.loads(done.stdout)
            except json.JSONDecodeError:
                payload = {"exit": done.returncode, "stdout": done.stdout}
            for file, result in sorted(_split_by_file(payload, root).items()):
                lines.append(record("cli", verb, dialect, file, result))
            lines.append(record("cli", verb, dialect, "", {"exit": done.returncode}))
            print(f"cli {verb} {dialect}: exit {done.returncode}", file=sys.stderr)
    return lines


class McpProcess:
    """One `tcl-mcp` over newline-delimited JSON-RPC on stdio."""

    def __init__(self, binary: str, root: str) -> None:
        self.process = subprocess.Popen(
            [binary],
            cwd=root,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            text=True,
        )
        self.next_id = 0
        self.request(
            "initialize",
            {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "diagnostic-goldens", "version": "1"},
            },
        )
        self.notify("notifications/initialized")

    def notify(self, method: str, params: dict | None = None) -> None:
        message: dict[str, Any] = {"jsonrpc": "2.0", "method": method}
        if params is not None:
            message["params"] = params
        assert self.process.stdin is not None
        self.process.stdin.write(json.dumps(message) + "\n")
        self.process.stdin.flush()

    def request(self, method: str, params: dict) -> Any:
        self.next_id += 1
        ident = self.next_id
        assert self.process.stdin is not None and self.process.stdout is not None
        self.process.stdin.write(
            json.dumps(
                {"jsonrpc": "2.0", "id": ident, "method": method, "params": params}
            )
            + "\n"
        )
        self.process.stdin.flush()
        while True:
            line = self.process.stdout.readline()
            if not line:
                raise RuntimeError(f"tcl-mcp closed during {method}")
            message = json.loads(line)
            if message.get("id") == ident:
                return message.get("result", {"error": message.get("error")})

    def tool(self, name: str, arguments: dict) -> Any:
        result = self.request("tools/call", {"name": name, "arguments": arguments})
        content = result.get("structuredContent")
        if content is not None:
            return {"isError": result.get("isError", False), "content": content}
        texts = []
        for part in result.get("content", []):
            text = part.get("text", "")
            try:
                texts.append(json.loads(text))
            except json.JSONDecodeError:
                texts.append(text)
        return {"isError": result.get("isError", False), "content": texts}

    def close(self) -> None:
        assert self.process.stdin is not None
        self.process.stdin.close()
        try:
            self.process.wait(timeout=10)
        except subprocess.TimeoutExpired:
            self.process.kill()
            self.process.wait()


def _whole_range(source: str) -> dict[str, int]:
    lines = source.split("\n")
    return {
        "start_line": 0,
        "start_character": 0,
        "end_line": len(lines) - 1,
        "end_character": len(lines[-1]),
    }


def capture_mcp(
    mcp: str, files: list[Path], dialects: list[str], root: str
) -> list[str]:
    lines: list[str] = []
    for dialect in dialects:
        server = McpProcess(mcp, root)
        try:
            for path in files:
                source = path.read_text(encoding="utf-8", errors="surrogateescape")
                rel = str(path.relative_to(root))
                args: dict[str, Any] = {"source": source}
                if dialect != AUTO:
                    args["dialect"] = dialect
                for tool in MCP_TOOLS:
                    call = dict(args)
                    if tool == "code_actions":
                        call.update(_whole_range(source))
                    result = normalise(server.tool(tool, call), root)
                    lines.append(record("mcp", tool, dialect, rel, result))
        finally:
            server.close()
        print(f"mcp {dialect}: {len(files)} files", file=sys.stderr)
    return lines


def _load_lsp_client():
    sys.path.insert(0, str(REPO / ".claude" / "skills" / "lsp-client"))
    import lsp_client

    return lsp_client


def _wait_deep(client, uri: str, timeout: float) -> None:
    marker = f"uri={uri},"
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if any(
            DEEP_MARKER in message and marker in message
            for message in client.get_log_messages()
        ):
            return
        time.sleep(0.02)
    raise TimeoutError(f"no deep diagnostics for {uri}")


def capture_lsp(
    server_bin: str, files: list[Path], root: str, timeout: float, scan_timeout: float
) -> list[str]:
    lsp_client = _load_lsp_client()
    lines: list[str] = []
    for corpus in CORPUS_ROOTS:
        corpus_dir = Path(root) / corpus
        members = [path for path in files if corpus_dir in path.parents]
        client = lsp_client.LspClient(str(corpus_dir), [server_bin])
        client.start()
        try:
            lsp_client.initialize(client)
            client.wait_for_workspace_scan(timeout=scan_timeout)
            for path in members:
                client.clear_timing()
                with client._lock:
                    client._notifications.clear()
                uri, content = lsp_client.open_document(client, str(path))
                _wait_deep(client, uri, timeout)
                published = client.wait_for_diagnostics(uri, timeout=timeout) or {}
                diagnostics = published.get("diagnostics", [])
                lines_of = content.split("\n")
                actions = client.send_request(
                    "textDocument/codeAction",
                    {
                        "textDocument": {"uri": uri},
                        "range": {
                            "start": {"line": 0, "character": 0},
                            "end": {
                                "line": len(lines_of) - 1,
                                "character": len(lines_of[-1]),
                            },
                        },
                        "context": {"diagnostics": diagnostics},
                    },
                    timeout=timeout,
                )
                client.send_notification(
                    "textDocument/didClose", {"textDocument": {"uri": uri}}
                )
                rel = str(path.relative_to(root))
                lines.append(
                    record(
                        "lsp",
                        "publishDiagnostics",
                        AUTO,
                        rel,
                        normalise(diagnostics, root),
                    )
                )
                lines.append(
                    record(
                        "lsp", "codeAction", AUTO, rel, normalise(actions or [], root)
                    )
                )
        finally:
            client.shutdown()
        print(f"lsp {corpus}: {len(members)} files", file=sys.stderr)
    return lines


def write_capture(path: Path, lines: list[str]) -> None:
    path.write_text("".join(line + "\n" for line in sorted(lines)), encoding="utf-8")


def cmd_capture(args: argparse.Namespace) -> int:
    root = str(REPO)
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    files = corpus_files(REPO)
    if args.limit:
        files = files[: args.limit]
    dialects = [AUTO, *args.dialects]
    surfaces = set(args.surfaces.split(","))
    target = Path(args.target_dir)
    if "cli" in surfaces:
        write_capture(
            out / "cli.jsonl", capture_cli(str(target / "tcl"), files, dialects, root)
        )
    if "mcp" in surfaces:
        write_capture(
            out / "mcp.jsonl",
            capture_mcp(str(target / "tcl-mcp"), files, dialects, root),
        )
    if "lsp" in surfaces:
        write_capture(
            out / "lsp.jsonl",
            capture_lsp(
                str(target / "tcl-lsp-server"),
                files,
                root,
                args.timeout,
                args.scan_timeout,
            ),
        )
    return 0


def _keyed(path: Path) -> dict[str, str]:
    keyed: dict[str, str] = {}
    if not path.exists():
        return keyed
    for line in path.read_text(encoding="utf-8").splitlines():
        entry = json.loads(line)
        key = canonical(
            [entry["surface"], entry["verb"], entry["dialect"], entry["file"]]
        )
        keyed[key] = line
    return keyed


def differences(base: Path, head: Path) -> list[str]:
    """Every capture line present on one side only, prefixed `-` or `+`."""
    out: list[str] = []
    for name in CAPTURE_FILES:
        before, after = _keyed(base / name), _keyed(head / name)
        for key in sorted(before.keys() | after.keys()):
            if before.get(key) == after.get(key):
                continue
            if key in before:
                out.append("-" + before[key])
            if key in after:
                out.append("+" + after[key])
    return out


def unlisted(found: list[str], allowed: set[str]) -> list[str]:
    """The differences the allow list does not name."""
    return [line for line in found if line not in allowed]


def cmd_diff(args: argparse.Namespace) -> int:
    allowed: set[str] = set()
    if args.allow:
        allowed = {
            line
            for line in Path(args.allow).read_text(encoding="utf-8").splitlines()
            if line
        }
    found = differences(Path(args.base), Path(args.head))
    bad = unlisted(found, allowed)
    for line in bad:
        print(line)
    counts = {name: len(_keyed(Path(args.head) / name)) for name in CAPTURE_FILES}
    print(
        f"{len(found)} differing lines, {len(bad)} unlisted; head lines {counts}",
        file=sys.stderr,
    )
    return 1 if bad else 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="command", required=True)
    capture = sub.add_parser("capture", help="run the corpus through every surface")
    capture.add_argument("out", help="directory for cli.jsonl, mcp.jsonl and lsp.jsonl")
    capture.add_argument(
        "--target-dir",
        default=os.path.join(
            os.environ.get("CARGO_TARGET_DIR", str(REPO / "target")), "debug"
        ),
        help="directory holding tcl, tcl-mcp and tcl-lsp-server",
    )
    capture.add_argument("--surfaces", default="cli,mcp,lsp")
    capture.add_argument(
        "--dialects",
        nargs="*",
        default=list(DEFAULT_EXTRA_DIALECTS),
        help="forced profiles added to auto-detection (CLI and MCP)",
    )
    capture.add_argument(
        "--limit", type=int, default=0, help="first N corpus files only"
    )
    capture.add_argument(
        "--timeout", type=float, default=120.0, help="LSP wait per file"
    )
    capture.add_argument(
        "--scan-timeout", type=float, default=1800.0, help="LSP workspace scan wait"
    )
    capture.set_defaults(func=cmd_capture)
    diff = sub.add_parser("diff", help="compare two captures")
    diff.add_argument("base")
    diff.add_argument("head")
    diff.add_argument("--allow", help="file of allowed difference lines")
    diff.set_defaults(func=cmd_diff)
    args = parser.parse_args(argv)
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main())
