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

import json
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import split_baseline as tool


def test_fixture_workspaces_have_stable_sizes_and_real_source_edges(
    tmp_path: Path,
) -> None:
    roots = tool.stage_workspaces(tmp_path)
    assert set(roots) == {"small", "large", "source"}
    assert len((roots["small"] / "main.tcl").read_text().splitlines()) == 6
    assert len((roots["large"] / "main.tcl").read_text().splitlines()) == 10_000
    assert "source [file join" in (roots["source"] / "main.tcl").read_text()
    assert "proc target" in (roots["source"] / "lib.tcl").read_text()


def test_percentile_is_nearest_rank_and_empty_data_is_not_zero() -> None:
    assert tool.distribution(list(range(1, 21)))["p95_ms"] == 19
    with pytest.raises(ValueError):
        tool.distribution([])
    with pytest.raises(ValueError):
        tool.distribution([float("nan")])


def test_provisional_and_missing_answers_never_become_fast_samples() -> None:
    rows = tool.Measurements()
    rows.observe("point", lambda: {"data": {"kind": "provisional"}}, bool, 2)
    assert rows.rows["point"]["status"] == "unavailable"
    assert rows.rows["point"]["accepted"] == 0
    assert "p95_ms" not in rows.rows["point"]
    rows.observe("missing", lambda: None, bool)
    assert rows.rows["missing"]["accepted"] == 0


def test_valid_samples_keep_payload_counts_and_invalid_samples_are_explicit() -> None:
    rows = tool.Measurements()
    answers = iter([[{"uri": "file:///a"}], None])
    rows.observe("point", lambda: next(answers), bool, 2)
    row = rows.rows["point"]
    assert row["status"] == "partial"
    assert row["accepted"] == 1
    assert row["result_counts"] == [1]
    assert len(row["excluded"]) == 1


def test_artefacts_are_measured_or_explicitly_unavailable(tmp_path: Path) -> None:
    server = tmp_path / "server"
    server.write_bytes(b"server")
    rows = tool.Measurements()
    tool.artefacts(rows, server, [])
    assert rows.rows["size.server.native.bytes"]["value"] == 6
    for key in tool.ARTEFACTS[1:]:
        assert rows.rows[f"size.{key}.bytes"]["status"] == "unavailable"
    assert rows.rows["summaries.per_10000_lines_ms"]["status"] == "unavailable"
    with pytest.raises(ValueError):
        tool.artefacts(rows, server, ["unknown=/tmp/file"])
    report = tool.markdown(
        {"revision": "fixture", "dialect": "tcl8.6", "rows": rows.rows}
    )
    assert "unavailable" in report
    assert json.dumps(rows.rows, allow_nan=False)


def test_position_selects_the_call_not_the_declaration() -> None:
    for files in tool.workspace_sources().values():
        text = files["main.tcl"]
        position = tool.location_for(text)
        assert text.splitlines()[position["line"]][position["character"] :].startswith(
            "target "
        )
        assert "[target " in text.splitlines()[position["line"]]


def test_readiness_requires_the_requested_complete_document_version(
    monkeypatch,
) -> None:
    uri = "file:///fixture.tcl"
    replies = iter(
        [
            [{"params": {"uri": uri, "version": 1}}],
            [{"params": {"uri": uri, "version": 2, "provisional": True}}],
            [{"params": {"uri": uri, "version": 2}}],
        ]
    )
    observed = []

    class Client:
        def collect_notifications(self, method, timeout):
            observed.append(method)
            return next(replies)

    monkeypatch.setattr(tool, "DialectClient", lambda *args: Client())
    monkeypatch.setattr(tool, "semantic_tokens", lambda *args: None)
    monkeypatch.setattr(tool.time, "sleep", lambda *args: None)
    session = tool.Session(Path("/server"), Path("/workspace"), "tcl8.6", 1)
    session.ready(uri, 2)
    assert observed == ["textDocument/publishDiagnostics"] * 3


def test_tcllib_is_never_claimed_when_source_is_missing() -> None:
    from argparse import Namespace

    rows = tool.Measurements()
    tool.run_tcllib(Namespace(tcllib=None), rows)
    assert rows.rows["tcllib.end_to_end_ms"]["status"] == "unavailable"


def test_unreached_workspace_rows_are_explicitly_unavailable() -> None:
    rows = tool.Measurements().rows
    for name in ("small", "large", "source"):
        for metric in tool.WORKSPACE_METRICS:
            row = rows[f"workspace.{name}.{metric}"]
            assert row["status"] == "unavailable"
            assert "p95_ms" not in row


def workspace_rows(tmp_path, case, *args):
    server = tmp_path / "server"
    server.touch()
    out = tmp_path / "results"
    assert (
        tool.main(
            [
                "--server",
                str(server),
                "--revision",
                "fixture",
                "--case",
                case,
                "--out",
                str(out),
                *args,
            ]
        )
        == 0
    )
    return json.loads((out / "baseline.json").read_text())["rows"]


def test_small_edit_phases_pair_with_accepted_navigation_samples(
    tmp_path, monkeypatch
) -> None:
    from types import SimpleNamespace

    clock = 0.0
    traffic: list[tuple[str, int]] = []

    def advance(seconds: float) -> None:
        nonlocal clock
        clock += seconds

    class Client:
        def __init__(self, server_dir, _launch_cmd, _dialect):
            self.server_dir = server_dir
            self.process = SimpleNamespace(pid=42)
            self.version = 0
            self.uri = ""
            self.tokens_requests = 0
            self.publication_polls = 0

        def start(self):
            pass

        def shutdown(self):
            pass

        def wait_for_workspace_scan(self, timeout):
            return "scan complete"

        def send_notification(self, method, params):
            document = params["textDocument"]
            self.version = document["version"]
            self.uri = document["uri"]
            self.tokens_requests = 0
            self.publication_polls = 0
            traffic.append((method, self.version))
            if method == "textDocument/didChange":
                assert params["contentChanges"][0]["text"].endswith(
                    f"# edit {self.version:08d}\n"
                )
                advance(self.version / 1000)

        def send_request(self, method, params, timeout):
            assert params["textDocument"]["uri"] == self.uri
            traffic.append((method, self.version))
            if method == "textDocument/semanticTokens/full":
                self.tokens_requests += 1
                advance((self.version + 1) / 1000)
                if self.version == 2 and self.tokens_requests == 1:
                    raise RuntimeError("-32801 ContentModified")
                return {"data": []}
            if method == "textDocument/definition":
                assert params["position"]["line"] == 4
                advance(2 * self.version / 1000)
                if self.version == 3:
                    return [{"uri": self.uri, "data": {"kind": "provisional"}}]
            return [] if method == "textDocument/formatting" else [{"uri": self.uri}]

        def collect_notifications(self, method, timeout):
            assert timeout == 0
            traffic.append((method, self.version))
            self.publication_polls += 1
            if self.version == 2 and self.publication_polls == 1:
                return [
                    {"params": {"uri": self.uri, "version": 1}},
                    {"params": {"uri": "file:///other.tcl", "version": 2}},
                    {"params": {"uri": self.uri, "version": 2, "provisional": True}},
                ]
            return [{"params": {"uri": self.uri, "version": self.version}}]

    monkeypatch.setattr(tool, "DialectClient", Client)
    monkeypatch.setattr(tool, "initialize", lambda *_: None)
    monkeypatch.setattr(tool, "rss_kib", lambda *_: {"VmRSS": 100})
    monkeypatch.setattr(tool.time, "perf_counter", lambda: clock)
    monkeypatch.setattr(tool.time, "monotonic", lambda: clock)
    monkeypatch.setattr(tool.time, "sleep", advance)

    plain = tmp_path / "plain"
    measured = tmp_path / "measured"
    plain.mkdir()
    measured.mkdir()
    original_rows = workspace_rows(plain, "small", "--samples", "3")
    original_traffic = traffic.copy()
    assert not (plain / "results" / "small-edit-phases.json").exists()
    traffic.clear()
    clock = 0.0
    observed_rows = workspace_rows(
        measured, "small", "--samples", "3", "--small-edit-phases"
    )
    assert traffic == original_traffic
    assert observed_rows == original_rows
    assert [entry for entry in traffic if entry[1] == 2] == [
        ("textDocument/didChange", 2),
        ("textDocument/semanticTokens/full", 2),
        ("textDocument/semanticTokens/full", 2),
        ("textDocument/publishDiagnostics", 2),
        ("textDocument/publishDiagnostics", 2),
        ("textDocument/definition", 2),
    ]

    report = json.loads((measured / "results" / "small-edit-phases.json").read_text())
    row = observed_rows[report["row"]]
    assert report["revision"] == "fixture"
    assert report["status"] == row["status"] == "partial"
    assert report["requested"] == row["requested"] == 3
    assert report["attempts"] == row["attempts"] == 3
    assert len(report["samples"]) == row["accepted"] == 2
    for sample, expected in zip(
        report["samples"], [(2, 2, 6, 10, 4, 22), (4, 4, 5, 0, 8, 17)], strict=True
    ):
        version, send, tokens, wait, definition, total = expected
        assert sample == pytest.approx(
            {
                "version": version,
                "notification_send_ms": send,
                "semantic_tokens_ms": tokens,
                "publication_wait_ms": wait,
                "definition_response_ms": definition,
                "total_ms": total,
            }
        )
    assert row["p95_ms"] == pytest.approx(
        max(sample["total_ms"] for sample in report["samples"])
    )


def test_source_navigation_artifact_distinguishes_rejected_responses(
    tmp_path, monkeypatch
) -> None:
    from unittest.mock import Mock

    long_uri = "file:///" + "x" * 1000

    def location(uri, line=0, column=5):
        return {
            "uri": uri,
            "range": {
                "start": {"line": line, "character": column},
                "end": {"line": line, "character": column + 6},
            },
        }

    rejected = iter(
        [
            {"data": {"kind": "provisional"}},
            None,
            [],
            location(long_uri),
            [{"uri": long_uri, "range": "unknown"}],
            [location(long_uri)] * 100,
        ]
    )
    session = Mock()
    session.open.side_effect = lambda path: path.as_uri()

    def request(method, params):
        if method == "textDocument/definition":
            if session.client.send_notification.called:
                return [location(long_uri)]
            return next(rejected)
        if method == "textDocument/references":
            main = params["textDocument"]["uri"]
            return [
                location(main.rsplit("/", 1)[0] + "/lib.tcl"),
                location(main, 3, 12),
            ]
        assert method == "textDocument/formatting"
        return []

    session.request.side_effect = request
    session.memory.return_value = 1
    monkeypatch.setattr(tool, "Session", lambda *_: session)
    rows = workspace_rows(tmp_path, "source", "--samples", "6")
    assert [call.args[0].name for call in session.open.call_args_list] == ["main.tcl"]
    warm = rows["workspace.source.point_warm_ms"]
    assert warm["accepted"] == 0
    assert "p95_ms" not in warm
    failures = warm["failure_observations"]
    assert set(failures) == {
        "provisional response",
        "null response",
        "empty location array",
        "expected an array of locations",
        "malformed location",
        "locations do not match the source fixture",
    }
    assert failures["null response"]["shape"] == "NoneType"
    assert failures["empty location array"]["count"] == 0
    mismatch = failures["locations do not match the source fixture"]
    assert mismatch["count"] == 100
    assert len(mismatch["locations"]) == tool.OBSERVATION_LIMIT
    assert mismatch["locations"][0] == {
        "uri": long_uri[: tool.TEXT_LIMIT],
        "start": [0, 5],
        "end": [0, 11],
    }
    assert rows["workspace.source.collection_ms"]["accepted"] == 6
    after_edit = rows["workspace.source.point_after_edit_ms"]
    assert after_edit["accepted"] == 0
    assert after_edit["failure_observations"] == {
        "locations do not match the source fixture": {
            "shape": "list",
            "count": 1,
            "locations": mismatch["locations"][:1],
        }
    }


def test_a_failed_scan_cannot_supply_editor_latency_samples(
    tmp_path, monkeypatch
) -> None:
    from types import SimpleNamespace
    from unittest.mock import Mock

    client = Mock(server_dir=str(tmp_path))
    client.process = SimpleNamespace(pid=123, poll=lambda: -15)
    client.last_request_method = "initialized"
    client.wait_for_workspace_scan.side_effect = TimeoutError("scan incomplete")
    client.get_log_messages.return_value = [f"log entry {index}" for index in range(25)]
    client.get_stderr_lines.return_value = ["x" * 1000] * 25
    monkeypatch.setattr(tool, "DialectClient", lambda *_: client)
    monkeypatch.setattr(tool, "initialize", lambda *_: None)
    monkeypatch.setattr(tool, "rss_kib", lambda _pid: {"VmRSS": 1234})
    rows = workspace_rows(tmp_path, "large", "--scan-timeout", "2")
    client.send_notification.assert_not_called()
    for metric in ("cold_ms", "restart_ms"):
        row = rows[f"workspace.large.{metric}"]
        assert row["status"] == "unavailable"
        assert row["accepted"] == 0
        assert "p95_ms" not in row
        assert row["failure_observations"]["scan incomplete"] == {
            "scan_timeout_s": 2,
            "process_present": True,
            "returncode": -15,
            "last_request": "initialized",
            "rss_kib": 1234,
            "log_tail": [f"log entry {i}" for i in range(19, 25)],
            "stderr_tail": ["x" * tool.TEXT_LIMIT] * tool.OBSERVATION_LIMIT,
        }
    for metric in (
        "point_warm_ms",
        "collection_ms",
        "transform_ms",
        "point_after_edit_ms",
    ):
        assert rows[f"workspace.large.{metric}"]["status"] == "unavailable"
        assert "p95_ms" not in rows[f"workspace.large.{metric}"]


def test_hard_timeout_stops_repeating_a_stalled_operation() -> None:
    attempts = []

    def stalled():
        attempts.append(True)
        raise TimeoutError("no complete response")

    rows = tool.Measurements()
    rows.observe("point", stalled, bool, 20)
    row = rows.rows["point"]
    assert len(attempts) == row["attempts"] == 1
    assert row["requested"] == 20
    assert row["accepted"] == 0
    assert "p95_ms" not in row


def write_case(root, case, revision="fixture", **changes):
    part = {
        "schema": tool.SCHEMA,
        "case": case,
        "revision": revision,
        "profile": "release",
        "dialect": "tcl8.6",
        "host": {"case": case},
        "configuration": {"samples": 20},
        "notes": [],
        "rows": tool.Measurements().rows,
    }
    part.update(changes)
    target = root / case
    target.mkdir()
    (target / "baseline.json").write_text(json.dumps(part))


def test_merge_preserves_case_ownership_and_marks_missing_cases(tmp_path):
    write_case(
        tmp_path,
        "small",
        rows={"workspace.small.cold_ms": {"status": "measured", "p95_ms": 7}},
    )
    write_case(tmp_path, "large")
    result = tool.merge_results(tmp_path, "fixture")
    assert result["rows"]["workspace.small.cold_ms"]["p95_ms"] == 7
    assert result["missing_cases"] == ["engines", "source", "tcllib"]
    assert result["hosts"] == {"small": {"case": "small"}, "large": {"case": "large"}}
    assert result["rows"]["workspace.source.cold_ms"]["status"] == "unavailable"
    assert result["rows"]["size.server.native.bytes"]["status"] == "unavailable"


@pytest.mark.parametrize(
    "changes",
    [{"revision": "other"}, {"configuration": {"samples": 1}}, {"profile": "debug"}],
)
def test_merge_rejects_incomparable_runs(tmp_path, changes):
    write_case(tmp_path, "small")
    write_case(tmp_path, "large", **changes)
    with pytest.raises(
        ValueError, match="different revisions or benchmark configurations"
    ):
        tool.merge_results(tmp_path, "fixture")


def write_paired_result(root, revision, rows, **changes):
    root.mkdir()
    path = root / "baseline.json"
    result = {
        "schema": tool.SCHEMA,
        "case": "all",
        "revision": revision,
        "profile": "release",
        "dialect": "tcl8.6",
        "pair_id": "benchmark-job-123",
        "workload_id": "harness-and-corpus-digest",
        "host": {"cpu": "fixture CPU", "cores": 4, "mem_gb": 16, "load_1m": 0.1},
        "configuration": {
            "samples": 2,
            "engine_iterations": 5000,
            "request_timeout_s": 120,
            "workspace_scan_timeout_s": 600,
            "tcllib_timeout_s": 1800,
        },
        "rows": rows,
    }
    result.update(changes)
    path.write_text(json.dumps(result))
    return path


def test_measurement_records_pair_metadata_only_when_requested(tmp_path):
    server = tmp_path / "tcl-lsp-server"
    server.touch()
    args = ["--server", str(server), "--revision", "fixture", "--case", "engines"]
    paired = tmp_path / "paired"
    assert (
        tool.main(
            [
                *args,
                "--out",
                str(paired),
                "--pair-id",
                "benchmark-job-123",
                "--workload-id",
                "harness-and-corpus-digest",
            ]
        )
        == 0
    )
    result = json.loads((paired / "baseline.json").read_text())
    assert result["pair_id"] == "benchmark-job-123"
    assert result["workload_id"] == "harness-and-corpus-digest"
    unpaired = tmp_path / "unpaired"
    assert tool.main([*args, "--out", str(unpaired)]) == 0
    result = json.loads((unpaired / "baseline.json").read_text())
    assert "pair_id" not in result
    assert "workload_id" not in result


def test_compare_artifact_reports_deltas_only_for_complete_matching_rows(tmp_path):
    valid = {
        "status": "measured",
        "attempts": 2,
        "requested": 2,
        "accepted": 2,
        "samples": 2,
        "result_counts": [1, 1],
        "excluded": [],
        "min_ms": 8,
        "median_ms": 10,
        "p95_ms": 12,
        "max_ms": 12,
    }
    rss = {"status": "measured", "value": 20, "lines": 10000, "open_documents": 1}
    base_rows = {
        "workspace.small.point_warm_ms": valid,
        "workspace.source.point_warm_ms": valid,
        "workspace.source.transform_ms": valid,
        "workspace.small.transform_ms": valid,
        "workspace.small.point_after_edit_ms": valid,
        "workspace.small.cold_ms": valid,
        "workspace.large.rss_per_10000_lines_kib": rss,
        "workspace.small.rss_per_10000_lines_kib": {**rss, "lines": 6},
        "size.server.native.bytes": {"status": "measured", "value": 0},
        "test.unsupported": {"status": "measured", "value": 1},
    }
    next_rows = {
        **base_rows,
        "workspace.small.point_warm_ms": {**valid, "p95_ms": 15, "max_ms": 15},
        "workspace.source.point_warm_ms": {**valid, "result_counts": [1, 2]},
        "workspace.source.transform_ms": {**valid, "status": "partial"},
        "workspace.small.transform_ms": {**valid, "excluded": ["invalid response"]},
        "workspace.small.point_after_edit_ms": {**valid, "accepted": 1},
        "workspace.large.rss_per_10000_lines_kib": {**rss, "value": 18},
        "workspace.small.rss_per_10000_lines_kib": {**rss, "lines": 7},
        "size.server.native.bytes": {"status": "measured", "value": 2},
    }
    del next_rows["workspace.small.cold_ms"]
    baseline = write_paired_result(tmp_path / "baseline", "base-rev", base_rows)
    candidate = write_paired_result(
        tmp_path / "candidate",
        "next-rev",
        next_rows,
        host={"cpu": "fixture CPU", "cores": 4, "mem_gb": 16, "load_1m": 1.0},
    )
    out = tmp_path / "compare"
    assert (
        tool.main(["--compare", str(baseline), str(candidate), "--out", str(out)]) == 0
    )
    result = json.loads((out / "comparison.json").read_text())
    assert result["baseline_revision"] == "base-rev"
    assert result["candidate_revision"] == "next-rev"
    assert result["pair_id"] == "benchmark-job-123"
    assert result["workload_id"] == "harness-and-corpus-digest"
    rows = result["rows"]
    warm = rows["workspace.small.point_warm_ms"]
    assert warm["status"] == "compared"
    assert warm["unit"] == "ms"
    assert warm["result_counts"] == [1, 1]
    assert warm["metrics"]["p95_ms"] == {
        "baseline": 12,
        "candidate": 15,
        "delta": 3,
        "delta_percent": 25,
    }
    assert warm["metrics"]["median_ms"]["delta"] == 0
    memory = rows["workspace.large.rss_per_10000_lines_kib"]
    assert memory["unit"] == "KiB"
    assert memory["lines"] == 10000
    assert memory["metrics"]["value"]["delta_percent"] == -10
    size = rows["size.server.native.bytes"]
    assert size["unit"] == "bytes"
    assert size["metrics"]["value"] == {
        "baseline": 0,
        "candidate": 2,
        "delta": 2,
        "delta_percent": None,
    }
    for key, reason in {
        "workspace.source.point_warm_ms": "result counts differ",
        "workspace.source.transform_ms": "candidate row is partial",
        "workspace.small.transform_ms": "candidate row has rejected samples",
        "workspace.small.point_after_edit_ms": "incomplete or rejected samples",
        "workspace.small.cold_ms": "candidate row missing",
        "workspace.large.cold_ms": "baseline row missing",
        "workspace.small.rss_per_10000_lines_kib": "workspace sizes are incomplete or different",
        "test.unsupported": "unsupported measurement unit",
    }.items():
        assert rows[key]["status"] == "unavailable"
        assert reason in rows[key]["reason"]
        assert "metrics" not in rows[key]


@pytest.mark.parametrize(
    ("changes", "reason"),
    [
        ({"pair_id": None}, "requires pair_id"),
        ({"pair_id": "different-job"}, "differ in pair_id"),
        ({"workload_id": "different-corpus"}, "differ in workload_id"),
        ({"host": {"cpu": "fixture CPU", "cores": 8, "mem_gb": 16}}, "differ in host"),
        ({"configuration": {"samples": 20}}, "requires a complete configuration"),
        (
            {
                "configuration": {
                    "samples": 3,
                    "engine_iterations": 5000,
                    "request_timeout_s": 120,
                    "workspace_scan_timeout_s": 600,
                    "tcllib_timeout_s": 1800,
                },
            },
            "differ in configuration",
        ),
        ({"dialect": "tcl9.0"}, "differ in dialect"),
        ({"case": "source"}, "differ in case"),
        ({"profile": "debug"}, "current release schema"),
    ],
)
def test_compare_rejects_mismatched_metadata(tmp_path, capsys, changes, reason):
    baseline = write_paired_result(tmp_path / "baseline", "base-rev", {})
    candidate = write_paired_result(tmp_path / "candidate", "next-rev", {}, **changes)
    out = tmp_path / "compare"
    with pytest.raises(SystemExit) as error:
        tool.main(["--compare", str(baseline), str(candidate), "--out", str(out)])
    assert error.value.code == 2
    assert reason in capsys.readouterr().err
    assert not (out / "comparison.json").exists()
