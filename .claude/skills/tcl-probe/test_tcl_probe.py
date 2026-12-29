# tcl-lsp — a language server and toolchain for Tcl
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Tests for the tcl-probe skill.

Unit tests cover normalisation, filtering, needle location, case evaluation
and the error paths with no binary at all. Integration tests drive the real
`tcl` / `tcl-lsp-server` under `target/` and skip when they are absent.
"""

from __future__ import annotations

import json
import os
import re
import stat
import sys
from pathlib import Path
from types import SimpleNamespace

import pytest

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import tcl_probe as tp

# Real `tcl diag --json` output (captured from target/debug/tcl) for a file
# with a warning, an error and a hint. The text format pads severity to seven
# columns (`error   E003`), which once made a regex scraper drop every error.
REAL_DIAG_JSON = """[
  {
    "file": "/work/oo.tcl",
    "diagnostics": [
      {
        "line": 6,
        "column": 4,
        "severity": "warning",
        "code": "W308",
        "message": "Unknown method 'nosuch' on class '::Foo'"
      },
      {
        "line": 7,
        "column": 1,
        "severity": "error",
        "code": "E003",
        "message": "Too many arguments for 'o m': expected at most 1, got 2"
      },
      {
        "line": 8,
        "column": 5,
        "severity": "hint",
        "code": "W211",
        "message": "Variable '\\u00fc' is set but never used"
      }
    ]
  }
]"""
REAL_DIAG_TEXT = """\
/work/oo.tcl:6:4: warning W308     Unknown method 'nosuch' on class '::Foo'
/work/oo.tcl:7:1: error   E003     Too many arguments for 'o m': expected at most 1, got 2
/work/oo.tcl:8:5: hint    W211     Variable 'ü' is set but never used
"""
SUPPRESSED_JSON = [
    {
        "file": "/work/a.tcl",
        "diagnostics": [],
        "suppressed": [
            {
                "line": 6,
                "column": 4,
                "severity": "warning",
                "code": "W308",
                "message": "Unknown method",
                "reason": "noqa",
            },
            {
                "line": None,
                "column": None,
                "severity": None,
                "producer": "optimiser",
                "codes": ["O101", "O102"],
                "message": "optimiser not run on this surface",
                "reason": "optimiser-off",
            },
        ],
    }
]


def _row(code, line1=1, col1=1, severity="warning", file="a.tcl", **kw):
    return tp.make_row(file, "tcl8.6", line1, col1, severity, code, "msg", **kw)


# Normalisation


def test_padded_severity_regression_error_is_kept():
    """The bug this skill exists for: an error-level item must survive."""
    scraped = re.findall(r".*?:(\d+):(\d+): (\w+) (\S+)\s+(.*)", REAL_DIAG_TEXT)
    # Only `warning` fills the 7-column pad; the old scraper lost E003 and W211.
    assert [s[3] for s in scraped] == ["W308"]
    rows = tp.normalise_diag(tp.parse_diag_json(REAL_DIAG_JSON), "tcl8.6")
    assert [(r["code"], r["severity"]) for r in rows] == [
        ("W308", "warning"),
        ("E003", "error"),
        ("W211", "hint"),
    ]
    assert tp.filter_rows(rows, severities=["error"])[0]["code"] == "E003"


def test_normalise_bases_are_explicit():
    rows = tp.normalise_diag(tp.parse_diag_json(REAL_DIAG_JSON), None)
    e003 = next(r for r in rows if r["code"] == "E003")
    assert (e003["line1"], e003["col1"], e003["line0"], e003["col0"]) == (7, 1, 6, 0)
    assert e003["dialect"] == "auto"
    assert e003["suppressed"] is False and e003["reason"] is None
    assert set(e003) >= {
        "file",
        "dialect",
        "line1",
        "col1",
        "line0",
        "col0",
        "severity",
        "code",
        "message",
        "suppressed",
        "reason",
    }


def test_normalise_relativises_and_sorts(tmp_path):
    payload = [
        {
            "file": str(tmp_path / "b.tcl"),
            "diagnostics": [
                {
                    "line": 2,
                    "column": 1,
                    "severity": "hint",
                    "code": "W1",
                    "message": "",
                }
            ],
        },
        {
            "file": str(tmp_path / "a.tcl"),
            "diagnostics": [
                {
                    "line": 9,
                    "column": 3,
                    "severity": "error",
                    "code": "E1",
                    "message": "",
                },
                {
                    "line": 1,
                    "column": 5,
                    "severity": "error",
                    "code": "E2",
                    "message": "",
                },
            ],
        },
    ]
    rows = tp.normalise_diag(payload, "tcl9.0", base=tmp_path)
    assert [(r["file"], r["line1"]) for r in rows] == [
        ("a.tcl", 1),
        ("a.tcl", 9),
        ("b.tcl", 2),
    ]


def test_normalise_suppressed_rows():
    rows = tp.normalise_diag(SUPPRESSED_JSON, "tcl8.6")
    gap, positioned = rows  # positionless sorts first
    assert gap["suppressed"] and gap["line1"] is None and gap["line0"] is None
    assert gap["codes"] == ["O101", "O102"] and gap["producer"] == "optimiser"
    assert positioned["reason"] == "noqa" and positioned["line0"] == 5


def test_filter_by_code_and_severity():
    rows = [
        _row("W308"),
        _row("E003", severity="error"),
        _row(None, None, None, None, suppressed=True, codes=["O101"]),
    ]
    assert [r["code"] for r in tp.filter_rows(rows, codes=["e003"])] == ["E003"]
    assert [r["code"] for r in tp.filter_rows(rows, severities=["warning"])] == ["W308"]
    assert tp.filter_rows(rows, codes=["O101"])[0]["codes"] == ["O101"]
    assert len(tp.filter_rows(rows)) == 3


# Parse errors


@pytest.mark.parametrize(
    ("text", "fragment"),
    [
        ("", "did not print valid JSON"),
        ("diagnostics=0", "did not print valid JSON"),
        ('{"file": "x"}', "expected a list"),
        ('[{"file": "x"}]', "no 'diagnostics' list"),
        (
            (
                '[{"file": "x", "diagnostics": [{"line": 1, "column": 1, '
                '"severity": "fatal", "code": "E1", "message": ""}]}]'
            ),
            "unknown severity",
        ),
        (
            (
                '[{"file": "x", "diagnostics": [{"line": 0, "column": 0, '
                '"severity": "error", "code": "E1", "message": ""}]}]'
            ),
            "not 1-based",
        ),
        (
            (
                '[{"file": "x", "diagnostics": [{"line": 1, "column": 1, '
                '"severity": "error", "message": ""}]}]'
            ),
            "'code'",
        ),
    ],
)
def test_parse_diag_json_fails_loudly(text, fragment):
    with pytest.raises(tp.ProbeError, match=re.escape(fragment)):
        tp.parse_diag_json(text)


def _fake_tcl(tmp_path: Path, body: str) -> Path:
    script = tmp_path / "fake-tcl"
    script.write_text(f"#!{sys.executable}\nimport sys, json\n{body}\n")
    script.chmod(script.stat().st_mode | stat.S_IEXEC)
    return script


def test_missing_binary(tmp_path):
    with pytest.raises(tp.ProbeError, match="cannot run"):
        tp.run_tcl_diag(tmp_path / "no-such-tcl", [], None, sources=["puts x"])
    with pytest.raises(tp.ProbeError, match="binary not found"):
        tp.find_tcl_bin(str(tmp_path / "no-such-tcl"))


def test_main_reports_missing_binary_exit_2(tmp_path, capsys):
    f = tmp_path / "a.tcl"
    f.write_text("puts hi\n")
    code = tp.main(["diag", str(f), "--tcl-bin", str(tmp_path / "nope")])
    assert code == 2
    assert "binary not found" in capsys.readouterr().err


def test_crash_without_json(tmp_path):
    fake = _fake_tcl(tmp_path, "sys.stderr.write('boom\\n'); sys.exit(2)")
    with pytest.raises(tp.ProbeError, match="exited 2: boom"):
        tp.run_tcl_diag(fake, [], None, sources=["puts x"])


def test_garbage_stdout(tmp_path):
    fake = _fake_tcl(tmp_path, "print('no diagnostics'); sys.exit(0)")
    with pytest.raises(tp.ProbeError, match="valid JSON"):
        tp.run_tcl_diag(fake, [], None, sources=["puts x"])


def test_exit_code_disagrees_with_json(tmp_path):
    payload = json.dumps(
        [
            {
                "file": "<inline:1>",
                "diagnostics": [
                    {
                        "line": 1,
                        "column": 1,
                        "severity": "error",
                        "code": "E003",
                        "message": "",
                    }
                ],
            }
        ]
    )
    fake = _fake_tcl(tmp_path, f"print({payload!r}); sys.exit(0)")
    with pytest.raises(tp.ProbeError, match="inconsistent"):
        tp.run_tcl_diag(fake, [], None, sources=["puts x"])


def test_input_missing_from_output(tmp_path):
    f = tmp_path / "a.tcl"
    f.write_text("puts hi\n")
    fake = _fake_tcl(tmp_path, "print('[]'); sys.exit(0)")
    with pytest.raises(tp.ProbeError, match="no entry for input"):
        tp.run_tcl_diag(fake, [str(f)], None)


def test_fake_binary_happy_path_builds_command(tmp_path):
    f = tmp_path / "a.tcl"
    f.write_text("puts hi\n")
    body = (
        "files = [a for a in sys.argv[1:] if a.endswith('.tcl')]\n"
        "print(json.dumps([{'file': p, 'diagnostics': []} for p in files]))"
    )
    run = tp.run_tcl_diag(
        _fake_tcl(tmp_path, body), [str(f)], "tcl9.0", show_suppressed=True
    )
    assert run.command[1:6] == [
        "diag",
        "--json",
        "--dialect",
        "tcl9.0",
        "--show-suppressed",
    ]
    assert run.exit_code == 0 and run.rows == []


def test_stale_binary_detected(tmp_path):
    binary = tmp_path / "tcl"
    binary.write_text("")
    info = tp.binary_info(binary, ("rust/x.rs", binary.stat().st_mtime + 10))
    assert info["stale"]
    assert tp.check_fresh([info], require_fresh=False)
    with pytest.raises(tp.ProbeError, match="older than"):
        tp.check_fresh([info], require_fresh=True)
    fresh = tp.binary_info(binary, ("rust/x.rs", binary.stat().st_mtime - 10))
    assert not fresh["stale"] and tp.check_fresh([fresh], True) == []


# Needles and positions


def test_locate_multiline_nth_offset():
    text = "proc a {} {}\nproc b {} {\n    a\n    a\n}\n"
    assert tp.locate(text, "a")["line0"] == 0  # the 'a' in "proc a"
    pos = tp.locate(text, "    a", nth=2, offset=4)
    assert (pos["line0"], pos["col0"], pos["occurrences"]) == (3, 4, 2)
    pos = tp.locate(text, "{\n    a", offset=6)
    assert (pos["line0"], pos["col0"]) == (2, 4)


def test_locate_errors():
    with pytest.raises(tp.ProbeError, match="occurs 1 time"):
        tp.locate("set x 1", "x", nth=2)
    with pytest.raises(tp.ProbeError, match="occurs 0 time"):
        tp.locate("set x 1", "nope")
    with pytest.raises(tp.ProbeError, match="outside needle"):
        tp.locate("set x 1", "x", offset=5)


def test_locate_utf16_columns():
    # U+1F600 is one code point but two UTF-16 code units (the LSP default).
    text = 'set e "\U0001f600"; $o zz\n'
    pos = tp.locate(text, "zz")
    assert pos["col0"] == text.index("zz") + 1
    assert tp.locate(text, "zz", encoding="utf-32")["col0"] == text.index("zz")
    assert tp.locate(text, "zz", encoding="utf-8")["col0"] == len(
        text[: text.index("zz")].encode()
    )
    # é and ü are BMP: one unit each.
    assert tp.locate("set é ü; x", "x")["col0"] == 9


def test_locate_crlf():
    pos = tp.locate("a\r\nb\r\nc", "c")
    assert (pos["line0"], pos["col0"]) == (2, 0)


def test_range_text_unicode_and_multiline():
    text = 'set e "\U0001f600"; $o zz\nnext line\n'
    col = tp.locate(text, "zz")["col0"]
    rng = {
        "start": {"line": 0, "character": col},
        "end": {"line": 0, "character": col + 2},
    }
    assert tp.range_text(text, rng) == "zz"
    rng = {"start": {"line": 0, "character": col}, "end": {"line": 1, "character": 4}}
    assert tp.range_text(text, rng) == "zz\nnext"


def test_word_at():
    assert tp.word_at("    my greet $who", 0, 8) == "greet"
    assert tp.word_at("::ns::cmd x", 0, 3) == "::ns::cmd"


def test_parse_needle_ref():
    files = ["a.tcl", "b.tcl"]
    assert tp.parse_needle_ref("b.tcl:my m#2+3", files, "a.tcl") == tp.NeedleRef(
        "b.tcl", "my m", 2, 3
    )
    # A colon that is not a case file name stays in the needle.
    assert tp.parse_needle_ref("::Foo::m", files, "a.tcl") == tp.NeedleRef(
        "a.tcl", "::Foo::m"
    )
    assert tp.parse_needle_ref(
        {"needle": "x", "nth": 2, "file": "b.tcl"}, files, "a.tcl"
    ) == tp.NeedleRef("b.tcl", "x", 2, 0)
    with pytest.raises(tp.ProbeError):
        tp.parse_needle_ref({"needle": "x", "file": "c.tcl"}, files, "a.tcl")


def test_parse_code_spec():
    assert tp.parse_code_spec("W308@4:4") == tp.CodeSpec("W308", 4, 4)
    assert tp.parse_code_spec("e003") == tp.CodeSpec("E003")
    assert tp.parse_code_spec("W1@7") == tp.CodeSpec("W1", 7)
    with pytest.raises(tp.ProbeError):
        tp.parse_code_spec("W308:4")


def test_parse_lens_count():
    assert tp.parse_lens_count("3 references") == 3
    assert tp.parse_lens_count("1 reference") == 1
    assert tp.parse_lens_count("Run test") is None
    assert tp.parse_lens_count(None) is None


def test_render_table_deterministic():
    table = tp.render_table(["A", "B", "C"], [["x", None, "tail  "], ["long", 2, "t"]])
    assert table.splitlines() == ["A     B  C", "x     -  tail", "long  2  t"]


# Case evaluation


def test_evaluate_diag_pass():
    rows = [_row("W308", 4, 4), _row("W211", 5, 1, "hint")]
    exp = tp.DiagExpect(codes=[tp.parse_code_spec("W308@4:4")], absent=["W307"])
    results = tp.evaluate_diag("c", "tcl8.6", exp, rows)
    assert [r.passed for r in results] == [True, True]


def test_evaluate_diag_fail_has_precise_diff():
    rows = [
        _row("W308", 4, 5),
        _row("E003", 6, 1, "error", suppressed=True, reason="noqa"),
    ]
    exp = tp.DiagExpect(
        codes=[tp.parse_code_spec("W308@4:4"), tp.parse_code_spec("E003")],
        only=True,
    )
    codes, only = tp.evaluate_diag("c", "tcl8.6", exp, rows)
    assert not codes.passed and only.passed
    text = "\n".join(codes.detail)
    assert "missing W308@4:4" in text
    assert "same code elsewhere: a.tcl:W308@4:5" in text
    assert "missing E003" in text and "suppressed: a.tcl:E003@6:1" in text
    assert "[suppressed: noqa]" in text


def test_evaluate_diag_none_and_only_fail():
    rows = [_row("W1"), _row("W2")]
    none = tp.evaluate_diag("c", "d", tp.DiagExpect(none=True), rows)[0]
    assert not none.passed and len(none.detail) == 2
    exp = tp.DiagExpect(codes=[tp.CodeSpec("W1")], only=True)
    _, only = tp.evaluate_diag("c", "d", exp, rows)
    assert not only.passed and "W2" in only.detail[0]


def test_evaluate_diag_multiset_and_file_scope():
    rows = [_row("E003", 1, 1, "error"), _row("E003", 2, 1, "error", file="b.tcl")]
    twice = tp.DiagExpect(codes=[tp.CodeSpec("E003"), tp.CodeSpec("E003")])
    assert tp.evaluate_diag("c", "d", twice, rows)[0].passed
    scoped = tp.DiagExpect(
        file="a.tcl", codes=[tp.CodeSpec("E003"), tp.CodeSpec("E003")]
    )
    assert not tp.evaluate_diag("c", "d", scoped, rows)[0].passed


def test_evaluate_suppressed():
    rows = tp.normalise_diag(SUPPRESSED_JSON, "tcl8.6", base=Path("/work"))
    exp = tp.DiagExpect(
        suppressed=[tp.parse_code_spec("W308@6:4"), tp.CodeSpec("O101")]
    )
    assert tp.evaluate_diag("c", "d", exp, rows)[0].passed


def _oracle(status, stderr=""):
    return {
        "file": "main.tcl",
        "dialect": "tcl8.6",
        "tclsh": "/x/tclsh8.6",
        "status": status,
        "exit_code": 0 if status == "ok" else 1,
        "first_line": None,
        "error_line1": None,
        "stdout": "",
        "stderr": stderr,
    }


def test_evaluate_oracle():
    err = _oracle("error", 'unknown method "nosuch": must be destroy\n')
    assert tp.evaluate_oracle("c", "error", err).passed
    assert tp.evaluate_oracle("c", 'unknown method "nosuch"', err).passed
    fail = tp.evaluate_oracle("c", "ok", err)
    assert not fail.passed and "stderr: unknown method" in "\n".join(fail.detail)
    assert not tp.evaluate_oracle("c", "wrong # args", err).passed
    assert tp.evaluate_oracle("c", "ok", _oracle("ok")).passed
    assert not tp.evaluate_oracle("c", "ok", _oracle("n/a")).passed


def test_oracle_verdict():
    err = {**_oracle("error"), "error_line1": 4}
    assert tp.oracle_verdict(err, []) == "RUNTIME_ERROR_NO_DIAG"
    assert tp.oracle_verdict(err, [_row("W308", 4, 4)]).startswith("AGREE")
    assert tp.oracle_verdict(_oracle("ok"), [_row("E003", severity="error")]) == (
        "DIAG_ERROR_RUNS_OK"
    )
    assert tp.oracle_verdict(_oracle("ok"), []) == "AGREE_CLEAN"
    hidden = _row("E003", severity="error", suppressed=True, reason="noqa")
    assert tp.oracle_verdict(err, [hidden]) == "RUNTIME_ERROR_NO_DIAG"


def test_oracle_binary_mapping():
    assert tp.oracle_binary("tk")[0] is None
    path, note = tp.oracle_binary("tcl8.6")
    assert (path is not None and path.name == "tclsh8.6") or "not found" in note


def test_parse_cases_validation():
    good = {
        "case": [
            {
                "name": "x",
                "files": {"a.tcl": "puts hi\n"},
                "diag": {"codes": ["W1@1:1"]},
                "lsp": [{"op": "references", "at": "puts", "expect": []}],
            }
        ]
    }
    (case,) = tp.parse_cases(good)
    assert case.main == "a.tcl" and case.dialects == ["tcl8.6"]
    assert case.diag[0].codes == [tp.CodeSpec("W1", 1, 1)]
    assert case.lsp[0].at == tp.NeedleRef("a.tcl", "puts")
    for bad, msg in [
        ({"case": []}, "no \\[\\[case\\]\\]"),
        ({"case": [{"name": "x", "files": {}}]}, "files"),
        ({"case": [{"name": "x", "files": {"a": ""}, "bogus": 1}]}, "unknown keys"),
        (
            {"case": [{"name": "x", "files": {"a": ""}, "lsp": {"op": "hover"}}]},
            "needs at",
        ),
        (
            {"case": [{"name": "x", "files": {"a": ""}, "diag": {"codes": ["x"]}}]},
            "bad code spec",
        ),
    ]:
        with pytest.raises(tp.ProbeError, match=msg):
            tp.parse_cases(bad)


def test_examples_parse():
    examples = sorted((HERE / "examples").glob("*.toml"))
    assert examples
    for path in examples:
        assert tp.load_cases(path)


# Integration (real binaries; skipped when absent)


def _binary(name):
    try:
        return tp.find_tcl_bin() if name == "tcl" else tp.find_server_bin()
    except tp.ProbeError:
        return None


TCL = _binary("tcl")
SERVER = _binary("tcl-lsp-server")
needs_tcl = pytest.mark.skipif(TCL is None, reason="no target/*/tcl binary")
needs_server = pytest.mark.skipif(
    TCL is None or SERVER is None, reason="no target/*/tcl-lsp-server binary"
)


@needs_tcl
def test_integration_real_error_level_kept():
    assert TCL is not None
    run = tp.run_tcl_diag(TCL, [], "tcl8.6", sources=["puts a b c d"])
    assert run.exit_code == 1
    errors = tp.filter_rows(run.rows, codes=["E003"], severities=["error"])
    assert len(errors) == 1
    assert (errors[0]["line1"], errors[0]["line0"]) == (1, 0)


@needs_tcl
def test_integration_clean_is_real_zero():
    assert TCL is not None
    run = tp.run_tcl_diag(TCL, [], "tcl8.6", sources=["set x 1\nputs $x\n"])
    assert run.exit_code == 0
    assert [e["file"] for e in run.payload] == ["<inline:1>"]


@needs_tcl
def test_integration_cli_columns_are_utf16(tmp_path):
    assert TCL is not None
    f = tmp_path / "u.tcl"
    text = 'set e "\U0001f600"\noo::class create C { method m {} {} }\nset o [C new]\n$o zz\n'
    f.write_text(text, encoding="utf-8")
    run = tp.run_tcl_diag(TCL, [str(f)], "tcl8.6", base=tmp_path)
    (w308,) = tp.filter_rows(run.rows, codes=["W308"])
    assert (w308["line1"], w308["col1"]) == (4, 4)


@needs_tcl
def test_integration_cases_diag_example():
    code = tp.main(
        ["cases", str(HERE / "examples" / "tcloo-diagnostics.toml"), "--json"]
    )
    assert code == 0


@needs_tcl
def test_integration_failing_case_exits_1(tmp_path, capsys):
    case = tmp_path / "c.toml"
    case.write_text(
        '[[case]]\nname = "wrong"\noracle = "ok"\n'
        '[case.files]\n"a.tcl" = "puts a b c d\\n"\n'
        '[[case.diag]]\ncodes = ["E003@1:1"]\n'
    )
    assert tp.main(["cases", str(case)]) == 1
    out = capsys.readouterr().out
    assert "FAIL  wrong [tcl8.6]  diag codes [E003@1:1]" in out
    assert "same code elsewhere: a.tcl:E003@1:10" in out
    assert "summary: " in out and "failed" in out


@needs_server
def test_integration_lsp_not_on_symbol_and_lens(tmp_path):
    assert SERVER is not None
    f = tmp_path / "oo.tcl"
    f.write_text(
        "oo::class create Foo {\n"
        "    method m {a} { return $a }\n"
        "    method go {} { my m 1 }\n"
        "}\n"
        "set o [Foo new]\n"
        "$o m 1\n"
    )
    with tp.LspSession(tmp_path, SERVER) as s:
        uri = s.open(f)
        text = s.texts[uri]
        blank = tp.op_references(s, uri, {"line0": 0, "col0": 30})
        assert blank["status"] == "NOT_ON_SYMBOL?" and blank["count"] == 0
        refs = tp.op_references(s, uri, tp.locate(text, "my m", offset=3))
        assert refs["status"] == "OK" and refs["declaration_included"] is True
        assert [(r["line0"], r["col0"], r["text"]) for r in refs["locations"]] == [
            (1, 11, "m"),
            (2, 22, "m"),
            (5, 3, "m"),
        ]
        lenses = tp.op_code_lens(s, uri)["lenses"]
        m = next(lens for lens in lenses if lens["text"] == "m")
        assert m["unresolved_title"] is None
        assert m["count"] == 2 and m["agree"] is True


@needs_server
def test_integration_lsp_missing_diagnostics_is_an_error(tmp_path):
    assert SERVER is not None
    with (
        tp.LspSession(tmp_path, SERVER) as s,
        pytest.raises(tp.ProbeError, match="not the same as no diagnostics"),
    ):
        s.diagnostics_for("file:///never/opened.tcl", timeout=0.5)


def test_newest_source_ignores_test_dirs(tmp_path, monkeypatch):
    crate = tmp_path / "rust" / "c"
    (crate / "src").mkdir(parents=True)
    (crate / "tests" / "golden").mkdir(parents=True)
    src = crate / "src" / "lib.rs"
    src.write_text("")
    snap = crate / "tests" / "golden" / "x.snap"
    snap.write_text("")
    later = src.stat().st_mtime + 100
    os.utime(snap, (later, later))
    monkeypatch.setattr(tp, "SOURCE_ROOTS", ["rust"])
    newest = tp.newest_source(tmp_path)
    assert newest is not None
    assert newest[0].endswith("lib.rs")


def test_settle_waits_for_later_workspace_publications(tmp_path, monkeypatch):
    clock = [0.0]
    app = (tmp_path / "app.tcl").as_uri()
    library = (tmp_path / "lib.tcl").as_uri()

    class Client:
        class Process:
            @staticmethod
            def poll():
                return None

        process = Process()

        def diagnostic_publications(self, uri=None):
            published = [
                {"uri": app, "version": 1, "diagnostics": [{"code": "W123"}]},
            ]
            if clock[0] >= 0.2:
                published.append({"uri": library, "version": 1, "diagnostics": []})
            if clock[0] >= 2.0:
                published.append(
                    {"uri": app, "version": 1, "diagnostics": [{"code": "E003"}]}
                )
            return [p for p in published if uri is None or p["uri"] == uri]

        def send_request(self, method, params, timeout=30.0):
            assert method == "workspace/executeCommand"
            assert params["command"] == "tcl-lsp.workspaceDiagnosticsIdle"
            assert timeout > 0
            return clock[0] >= 2.1

        def wait_for_diagnostics(self, uri, timeout=10.0, *, first=False):
            del timeout
            publications = self.diagnostic_publications(uri)
            return publications[0 if first else -1] if publications else None

        def get_log_messages(self):
            return [
                f"[timing] deep diagnostics 10ms (uri={p['uri']}, diags=1)"
                for p in self.diagnostic_publications()
            ]

    def tick(seconds):
        clock[0] += seconds

    monkeypatch.setattr(
        tp,
        "time",
        SimpleNamespace(monotonic=lambda: clock[0], sleep=tick),
        raising=False,
    )
    session = tp.LspSession(tmp_path, tmp_path / "server")
    session.client = Client()
    session.texts = {app: "helper 1 2\n", library: "proc helper {x} {}\n"}
    assert session.diagnostics_for(app)["diagnostics"] == [{"code": "W123"}]
    assert session.diagnostics_for(app, settle=True)["diagnostics"] == [
        {"code": "E003"}
    ]
    assert session.diagnostics_for(app)["diagnostics"] == [{"code": "W123"}]


def test_settle_reports_a_diagnostics_worker_that_panicked(tmp_path):
    app = (tmp_path / "app.tcl").as_uri()

    class Client:
        process = SimpleNamespace(poll=lambda: None)

        def get_stderr_lines(self):
            return []

        def diagnostic_publications(self, uri=None):
            return []

        def get_log_messages(self):
            return [f"[timing] deep diagnostics failed (uri={app})"]

    session = tp.LspSession(tmp_path, tmp_path / "server")
    session.client = Client()
    session.texts = {app: "set x 1\n"}
    with pytest.raises(tp.ProbeError, match=r"panicked on app\.tcl"):
        session.diagnostics_for(app, settle=True)


def test_apply_code_action_preserves_utf16_coordinates_and_crlf():
    uri = "file:///script.tcl"
    edits = [
        {
            "range": {
                "start": {"line": 0, "character": 0},
                "end": {"line": 0, "character": 0},
            },
            "newText": "set result hello\r\n",
        },
        {
            "range": {
                "start": {"line": 0, "character": 8},
                "end": {"line": 0, "character": 13},
            },
            "newText": "$result",
        },
    ]
    assert tp.apply_document_edit(
        'puts "😀hello"\r\n', uri, "utf-16", {"changes": {uri: edits}}
    ) == ('set result hello\r\nputs "😀$result"\r\n')
    edits[1]["range"]["start"]["character"] = 7
    with pytest.raises(tp.ProbeError, match="character boundary"):
        tp.apply_document_edit(
            'puts "😀hello"\r\n', uri, "utf-16", {"changes": {uri: edits}}
        )


def test_apply_code_action_rejects_a_workspace_edit_to_other_files():
    with pytest.raises(tp.ProbeError, match="exclusively edit"):
        tp.apply_document_edit(
            "", "file:///one.tcl", "utf-16", {"changes": {"file:///two.tcl": []}}
        )


@needs_server
def test_integration_code_action_previews_the_real_edit(tmp_path, capsys):
    source = tmp_path / "fixture.tcl"
    source.write_text("puts {hello}\n")
    assert (
        tp.main(
            [
                "lsp",
                "code-action",
                str(source),
                "--at",
                "{hello}",
                "--select",
                "--apply",
                "Extract into variable",
                "--language-id",
                "tcl9.0",
                "--json",
            ]
        )
        == 0
    )
    result = json.loads(capsys.readouterr().out)["result"]
    assert result["status"] == "APPLIED"
    assert result["transformed_source"] == "set result {hello}\nputs $result\n"
    assert source.read_text() == "puts {hello}\n"
