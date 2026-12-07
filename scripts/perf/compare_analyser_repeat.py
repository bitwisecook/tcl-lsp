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

"""Compare the paired 106a whole-file analyser receipts."""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
from typing import Any

from prepare_analyser_repeat import FIXTURE_REV, FIXTURE_SHA256
from split_baseline import compare_row, distribution, unavailable

DIALECT = "tcl9.0"
LINES = 687
REPEATS = 20
PHASES = ("repeat-stage", "repeat-build", "repeat-measurement")


def read_receipt(path: Path) -> tuple[list[str], list[float]]:
    header, *records = path.read_text().splitlines()
    fields = header.split("\t")
    if fields != [
        "probe",
        "whole-file-analyser",
        DIALECT,
        str(LINES),
        str(REPEATS),
    ]:
        raise ValueError("unexpected analyser receipt header")
    diagnostics = []
    samples = []
    for record in records:
        if record.startswith("diagnostic\t") and not samples:
            if len(record.split("\t")) != 5:
                raise ValueError("malformed public diagnostic row")
            diagnostics.append(record)
            continue
        kind = "repeat" if samples else "cold"
        field = record.split("\t")
        if field[:3] != ["sample", kind, str(len(samples))] or len(field) != 4:
            raise ValueError("malformed or out-of-order analyser sample")
        nanoseconds = int(field[-1])
        if nanoseconds < 1:
            raise ValueError("analyser sample duration must be positive")
        samples.append(nanoseconds / 1_000_000)
    if len(samples) != REPEATS + 1 or not diagnostics:
        raise ValueError("incomplete analyser samples or public diagnostic evidence")
    return diagnostics, samples


def metric(samples: list[float], diagnostic_count: int) -> dict[str, Any]:
    return {
        **distribution(samples),
        "requested": len(samples),
        "attempts": len(samples),
        "accepted": len(samples),
        "excluded": [],
        "result_counts": [diagnostic_count] * len(samples),
    }


def compare(run: Path, fixture: Path) -> dict[str, Any]:
    try:
        actual = fixture.read_bytes()
    except OSError:
        return unavailable("verified Overrides fixture is unavailable")
    if (
        actual.count(b"\n") != LINES
        or hashlib.sha256(actual).hexdigest() != FIXTURE_SHA256
    ):
        return unavailable("Overrides fixture differs from the pinned splice")

    receipts = []
    for side in ("baseline", "candidate"):
        artefacts = run / side
        for phase in PHASES:
            marker = artefacts / f"{phase}-exit.txt"
            if not marker.is_file():
                return unavailable(f"{side} {phase} exit status is missing")
            try:
                status = int(marker.read_text())
            except (OSError, ValueError):
                return unavailable(f"{side} {phase} exit status is unreadable")
            if status != 0:
                return {
                    **unavailable(f"{side} {phase} exited {status}"),
                    "side": side,
                    "phase": phase,
                    "exit_status": status,
                }
        try:
            receipts.append(read_receipt(artefacts / "repeat-samples.tsv"))
        except (OSError, ValueError, OverflowError) as error:
            return unavailable(f"{side} analyser receipt: {error}")

    (base_diagnostics, base_times), (new_diagnostics, new_times) = receipts
    diagnostic_counts = {
        "baseline": len(base_diagnostics),
        "candidate": len(new_diagnostics),
    }
    if base_diagnostics != new_diagnostics:
        return {
            **unavailable("baseline and candidate public diagnostics differ"),
            "diagnostics_match": False,
            "diagnostic_counts": diagnostic_counts,
        }
    count = len(base_diagnostics)
    return {
        "status": "compared",
        "diagnostics_match": True,
        "diagnostic_counts": diagnostic_counts,
        "rows": {
            name: compare_row(name, metric(base, count), metric(candidate, count))
            for name, base, candidate in (
                ("cold_ms", base_times[:1], new_times[:1]),
                ("repeat_ms", base_times[1:], new_times[1:]),
            )
        },
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--run", type=Path, required=True)
    parser.add_argument("--fixture", type=Path, required=True)
    parser.add_argument("--pair-id", required=True)
    parser.add_argument("--harness-sha", required=True)
    parser.add_argument("--baseline-sha", required=True)
    parser.add_argument("--candidate-sha", required=True)
    args = parser.parse_args()
    result = {
        "schema": 1,
        "profile": "release",
        "dialect": DIALECT,
        "pair_id": args.pair_id,
        "harness_revision": args.harness_sha,
        "baseline_revision": args.baseline_sha,
        "candidate_revision": args.candidate_sha,
        "fixture": {
            "upstream_revision": FIXTURE_REV,
            "sha256": FIXTURE_SHA256,
            "lines": LINES,
        },
        **compare(args.run, args.fixture),
    }
    (args.run / "repeat-comparison.json").write_text(
        json.dumps(result, indent=2, sort_keys=True, allow_nan=False) + "\n"
    )
    print(f"687-line analyser repeat: {result.get('reason', result['status'])}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
