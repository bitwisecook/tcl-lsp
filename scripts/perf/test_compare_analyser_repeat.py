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

from __future__ import annotations

import hashlib
import json
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import compare_analyser_repeat as tool


@pytest.mark.parametrize(
    "outcome", ["matched", "diagnostics differ", "partial", "timeout", "wrong fixture"]
)
def test_repeat_comparison_artifact(tmp_path, monkeypatch, capsys, outcome):
    fixture = tmp_path / "fixture.tcl"
    text = b"# fixture\n" * 686 + b"set probe 1\n"
    sha = hashlib.sha256(text).hexdigest()
    fixture.write_bytes(
        text if outcome != "wrong fixture" else text.replace(b"1", b"2")
    )
    monkeypatch.setattr(tool, "FIXTURE_SHA256", sha)

    for side in ("baseline", "candidate"):
        artefacts = tmp_path / side
        artefacts.mkdir()
        candidate = side == "candidate"
        changed = candidate and outcome == "diagnostics differ"
        receipt = [
            "probe\twhole-file-analyser\ttcl9.0\t687\t20",
            f"diagnostic\tW210\t0\t10\t{changed}",
            "sample\tcold\t0\t5000000",
            "sample\trepeat\t1\t1000000",
        ]
        for sample in range(2, 20 if candidate and outcome == "partial" else 21):
            receipt.append(
                f"sample\trepeat\t{sample}\t{3000000 if candidate else 2000000}"
            )
        (artefacts / "repeat-samples.tsv").write_text("\n".join(receipt) + "\n")
        for marker in ("repeat-stage", "repeat-build", "repeat-measurement"):
            timed_out = (
                candidate and outcome == "timeout" and marker == "repeat-measurement"
            )
            (artefacts / f"{marker}-exit.txt").write_text(
                "124\n" if timed_out else "0\n"
            )

    monkeypatch.setattr(
        sys,
        "argv",
        [
            "compare_analyser_repeat.py",
            "--run",
            str(tmp_path),
            "--fixture",
            str(fixture),
            "--pair-id",
            "pair-fixture",
            "--harness-sha",
            "a" * 40,
            "--baseline-sha",
            "b" * 40,
            "--candidate-sha",
            "c" * 40,
        ],
    )
    assert tool.main() == 0
    comparison = json.loads((tmp_path / "repeat-comparison.json").read_text())
    assert comparison["pair_id"] == "pair-fixture"
    assert comparison["baseline_revision"] == "b" * 40
    assert comparison["candidate_revision"] == "c" * 40
    assert comparison["fixture"]["sha256"] == sha
    assert comparison["fixture"]["lines"] == 687
    if outcome == "matched":
        assert comparison["status"] == "compared"
        assert comparison["diagnostics_match"] is True
        assert comparison["rows"]["cold_ms"]["metrics"]["median_ms"]["delta"] == 0
        assert comparison["rows"]["repeat_ms"]["metrics"]["median_ms"]["delta"] == 1
        assert comparison["rows"]["repeat_ms"]["metrics"]["p95_ms"] == {
            "baseline": 2,
            "candidate": 3,
            "delta": 1,
            "delta_percent": 50,
        }
    else:
        assert comparison["status"] == "unavailable"
        assert "rows" not in comparison
        reasons = {
            "diagnostics differ": "public diagnostics differ",
            "partial": "incomplete analyser samples",
            "timeout": "candidate repeat-measurement exited 124",
            "wrong fixture": "fixture differs from the pinned splice",
        }
        assert reasons[outcome] in comparison["reason"]
        assert reasons[outcome] in capsys.readouterr().out
        if outcome == "timeout":
            assert comparison["exit_status"] == 124
        if outcome == "diagnostics differ":
            assert comparison["diagnostics_match"] is False
            assert comparison["diagnostic_counts"] == {"baseline": 1, "candidate": 1}
