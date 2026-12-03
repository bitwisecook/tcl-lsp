# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Tests for diagnostic-goldens.py's normalisation and diff contract."""

from __future__ import annotations

import importlib.util
import io
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path

SPEC = importlib.util.spec_from_file_location(
    "diagnostic_goldens", Path(__file__).with_name("diagnostic-goldens.py")
)
goldens = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = goldens
SPEC.loader.exec_module(goldens)

ROOT = "/work/repo"


def diagnostic(line: int, code: str, message: str = "m") -> dict:
    return {
        "line": line,
        "column": 1,
        "code": code,
        "severity": "warning",
        "message": message,
    }


def capture(directory: Path, results: dict[str, list[dict]]) -> Path:
    directory.mkdir(parents=True, exist_ok=True)
    lines = [
        goldens.record("cli", "diag", "auto", file, goldens.normalise(result, ROOT))
        for file, result in results.items()
    ]
    goldens.write_capture(directory / "cli.jsonl", lines)
    return directory


def run_diff(base: Path, head: Path, allow: Path | None = None) -> tuple[int, str]:
    argv = ["diff", str(base), str(head)]
    if allow is not None:
        argv += ["--allow", str(allow)]
    out = io.StringIO()
    with redirect_stdout(out), redirect_stderr(io.StringIO()):
        code = goldens.main(argv)
    return code, out.getvalue()


class NormaliseTests(unittest.TestCase):
    def test_diagnostics_sort_by_position_then_code(self) -> None:
        result = goldens.normalise(
            [diagnostic(3, "W100"), diagnostic(1, "W200"), diagnostic(1, "W100")], ROOT
        )
        self.assertEqual(
            [(d["line"], d["code"]) for d in result],
            [(1, "W100"), (1, "W200"), (3, "W100")],
        )

    def test_lsp_ranges_sort_by_start(self) -> None:
        def at(line: int) -> dict:
            point = {"line": line, "character": 0}
            return {"code": "W1", "range": {"start": point, "end": point}}

        result = goldens.normalise([at(5), at(2)], ROOT)
        self.assertEqual([d["range"]["start"]["line"] for d in result], [2, 5])

    def test_repository_paths_become_relative(self) -> None:
        self.assertEqual(
            goldens.normalise({"file": f"{ROOT}/tests/a.tcl"}, ROOT),
            {"file": "tests/a.tcl"},
        )

    def test_messages_are_kept_exactly(self) -> None:
        text = "  Leading space, trailing dot. "
        self.assertEqual(
            goldens.normalise(diagnostic(1, "W1", text), ROOT)["message"], text
        )


class DiffTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def test_identical_captures_pass(self) -> None:
        results = {"a.tcl": [diagnostic(1, "W100")]}
        base = capture(self.dir / "base", results)
        head = capture(self.dir / "head", results)
        self.assertEqual(run_diff(base, head), (0, ""))

    def test_order_within_a_file_does_not_matter(self) -> None:
        base = capture(
            self.dir / "base", {"a.tcl": [diagnostic(1, "W1"), diagnostic(2, "W2")]}
        )
        head = capture(
            self.dir / "head", {"a.tcl": [diagnostic(2, "W2"), diagnostic(1, "W1")]}
        )
        self.assertEqual(run_diff(base, head)[0], 0)

    def test_an_unlisted_difference_fails(self) -> None:
        base = capture(self.dir / "base", {"a.tcl": [diagnostic(1, "W100", "before")]})
        head = capture(self.dir / "head", {"a.tcl": [diagnostic(1, "W100", "after")]})
        code, out = run_diff(base, head)
        self.assertEqual(code, 1)
        self.assertEqual(len(out.splitlines()), 2)
        self.assertTrue(out.startswith("-"))

    def test_a_missing_file_fails(self) -> None:
        base = capture(self.dir / "base", {"a.tcl": [], "b.tcl": [diagnostic(1, "W1")]})
        head = capture(self.dir / "head", {"a.tcl": []})
        self.assertEqual(run_diff(base, head)[0], 1)

    def test_a_listed_difference_passes(self) -> None:
        base = capture(self.dir / "base", {"a.tcl": [diagnostic(1, "W100", "before")]})
        head = capture(self.dir / "head", {"a.tcl": [diagnostic(1, "W100", "after")]})
        _, out = run_diff(base, head)
        allow = self.dir / "allow.txt"
        allow.write_text(out, encoding="utf-8")
        self.assertEqual(run_diff(base, head, allow), (0, ""))

    def test_a_listed_line_does_not_cover_another(self) -> None:
        base = capture(
            self.dir / "base",
            {"a.tcl": [diagnostic(1, "W1", "x")], "b.tcl": [diagnostic(1, "W1", "x")]},
        )
        head = capture(
            self.dir / "head",
            {"a.tcl": [diagnostic(1, "W1", "y")], "b.tcl": [diagnostic(1, "W1", "y")]},
        )
        _, out = run_diff(base, head)
        allow = self.dir / "allow.txt"
        allow.write_text("\n".join(out.splitlines()[:2]) + "\n", encoding="utf-8")
        code, rest = run_diff(base, head, allow)
        self.assertEqual(code, 1)
        self.assertIn("b.tcl", rest)
        self.assertNotIn("a.tcl", rest)


if __name__ == "__main__":
    unittest.main()
