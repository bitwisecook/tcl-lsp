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

"""Record the non-gating Now-1 baseline for plan item 106a.

Run only on a benchmark runner, with release binaries. No latency or size
threshold is enforced. Missing interfaces and unbuilt artefacts remain explicit
unavailable rows; invalid or provisional answers never enter a percentile.
"""

from __future__ import annotations

import argparse
import json
import math
import os
import statistics
import subprocess
import tempfile
import time
from collections.abc import Callable
from pathlib import Path
from typing import Any

from bench import REPO_ROOT, host_info, initialize
from dialect_pair_bench import DialectClient, rss_kib, semantic_tokens
from interp_instructions import BENCHMARKS, engine_command, render

SCHEMA = 2
CASES = ("small", "large", "source", "tcllib", "engines")
ARTEFACTS = (
    "server.native",
    "server.wasm",
    "vsix",
    "jetbrains.zip",
    "web.bundle",
    "server.wasi",
)
OBSERVATION_LIMIT = 6
SMALL_AFTER_EDIT_ROW = "workspace.small.point_after_edit_ms"
TEXT_LIMIT = 240
WORKSPACE_METRICS = (
    "start_ms",
    "start_rss_kib",
    "cold_ms",
    "point_warm_ms",
    "collection_ms",
    "transform_ms",
    "point_after_edit_ms",
    "rss_per_10000_lines_kib",
    "restart_ms",
)
DEFERRED = {
    "binding.cold_10513_lines_ms": "Binding-only timing is not exposed; workspace cold timings include parsing and other analysis.",
    "binding.from_disk_ms": "The on-disk binding tier belongs to item 103 and is not exposed.",
    "summaries.per_10000_lines_ms": "Summary-only timing is not exposed; item 483 owns the summary framework.",
    "packs.warm_50_ms": "The 50-user-pack warm-load interface and fixture belong to item 416.",
    "engine.runtime": "No standalone runtime release runner supplied.",
}


def unavailable(reason: str) -> dict[str, Any]:
    return {"status": "unavailable", "reason": reason}


def provisional(value: Any) -> bool:
    if isinstance(value, dict):
        return (
            value.get("provisional") is True
            or value.get("kind") == "provisional"
            or any(provisional(v) for v in value.values())
        )
    return isinstance(value, list) and any(provisional(v) for v in value)


def distribution(samples: list[float]) -> dict[str, Any]:
    if not samples:
        raise ValueError("an empty sample set has no percentile")
    if any(not math.isfinite(value) or value < 0 for value in samples):
        raise ValueError("samples must be finite nonnegative durations")
    ordered = sorted(samples)
    return {
        "status": "measured",
        "samples": len(samples),
        "median_ms": statistics.median(samples),
        "p95_ms": ordered[math.ceil(len(ordered) * 0.95) - 1],
        "min_ms": ordered[0],
        "max_ms": ordered[-1],
    }


class InvalidNavigationResponse(ValueError):
    def __init__(self, reason: str, observation: dict[str, Any]) -> None:
        super().__init__(reason)
        self.observation = observation


class ScanTimeout(TimeoutError):
    def __init__(self, message: str, observation: dict[str, Any]) -> None:
        super().__init__(message)
        self.observation = observation


class Measurements:
    def __init__(self, *, small_edit_phases: bool = False) -> None:
        self.small_edit_samples: list[dict[str, int | float]] | None = (
            [] if small_edit_phases else None
        )
        self.rows: dict[str, dict[str, Any]] = {
            **{key: unavailable(reason) for key, reason in DEFERRED.items()},
            **{
                f"workspace.{name}.{metric}": unavailable("Measurement not reached")
                for name in ("small", "large", "source")
                for metric in WORKSPACE_METRICS
            },
            "tcllib.end_to_end_ms": unavailable("Measurement not reached"),
            **{
                f"engine.tclvm.{source.stem}_ms": unavailable("Measurement not reached")
                for source in BENCHMARKS.glob("*.tcl")
            },
        }

    def observe(
        self,
        key: str,
        operation: Callable[[], Any],
        valid: Callable[[Any], bool],
        repeats: int = 1,
        *,
        on_accept: Callable[[float, float], None] | None = None,
    ) -> None:
        samples: list[float] = []
        counts: list[int] = []
        failures: list[str] = []
        observations: dict[str, dict[str, Any]] = {}
        attempts = 0
        for _ in range(repeats):
            attempts += 1
            start = time.perf_counter()
            try:
                value = operation()
                finished = time.perf_counter()
                if not valid(value) or provisional(value):
                    raise ValueError("provisional, missing or invalid response")
            except (
                RuntimeError,
                TimeoutError,
                ValueError,
                OSError,
                subprocess.SubprocessError,
            ) as error:
                failures.append(f"{type(error).__name__}: {error}")
                if (
                    isinstance(error, (InvalidNavigationResponse, ScanTimeout))
                    and len(observations) < OBSERVATION_LIMIT
                ):
                    observations.setdefault(str(error), error.observation)
                if isinstance(error, (TimeoutError, subprocess.TimeoutExpired)):
                    break
            else:
                samples.append((finished - start) * 1000)
                counts.append(len(value) if isinstance(value, (list, dict)) else 1)
                if on_accept is not None:
                    on_accept(start, finished)
        row = (
            distribution(samples)
            if samples
            else unavailable("No complete valid sample")
        )
        row.update(
            {
                "attempts": attempts,
                "requested": repeats,
                "accepted": len(samples),
                "result_counts": counts,
                "excluded": failures,
            }
        )
        if failures and samples:
            row["status"] = "partial"
        if observations:
            row["failure_observations"] = observations
        self.rows[key] = row


def workspace_sources() -> dict[str, dict[str, str]]:
    small = "proc target {value} {\nreturn $value\n}\nset input 7\nset output [target $input]\nputs $output\n"
    large = ["proc target {value} {", "return $value", "}"]
    for index in range(999):
        large.extend(
            [
                f"proc consumer_{index:04d} {{value}} {{",
                "set local $value",
                "set second $local",
                "set third $second",
                "set fourth $third",
                "set fifth $fourth",
                "set sixth $fifth",
                "set seventh $sixth",
                "return [target $seventh]",
                "}",
            ]
        )
    large.extend(["# stable workload padding"] * (10_000 - len(large) - 2))
    large.extend(["set input 7", "set output [target $input]"])
    return {
        "small": {"main.tcl": small},
        "large": {"main.tcl": "\n".join(large) + "\n"},
        "source": {
            "main.tcl": "source [file join [file dirname [info script]] lib.tcl]\nset input 7\nif {1} {\nset output [target $input]\n}\nputs $output\n",
            "lib.tcl": "proc target {value} {\nreturn $value\n}\n",
        },
    }


def stage_workspaces(root: Path) -> dict[str, Path]:
    result = {}
    for name, files in workspace_sources().items():
        directory = root / name
        directory.mkdir(parents=True)
        for filename, text in files.items():
            (directory / filename).write_text(text)
        result[name] = directory
    return result


class Session:
    def __init__(
        self,
        server: Path,
        root: Path,
        dialect: str,
        timeout: float,
        scan_timeout: float | None = None,
    ) -> None:
        self.client = DialectClient(str(root), [str(server)], dialect)
        self.timeout = timeout
        self.scan_timeout = scan_timeout if scan_timeout is not None else timeout

    def start(self) -> Any:
        self.client.start()
        initialize(self.client, Path(self.client.server_dir))
        return self.client.process is not None

    def scan(self) -> str:
        try:
            return self.client.wait_for_workspace_scan(timeout=self.scan_timeout)
        except TimeoutError as error:
            process = self.client.process
            raise ScanTimeout(
                str(error),
                {
                    "scan_timeout_s": self.scan_timeout,
                    "process_present": process is not None,
                    "returncode": process.poll() if process is not None else None,
                    "last_request": self.client.last_request_method,
                    "rss_kib": self.memory(),
                    "log_tail": [
                        line[:TEXT_LIMIT]
                        for line in self.client.get_log_messages()[-OBSERVATION_LIMIT:]
                    ],
                    "stderr_tail": [
                        line[:TEXT_LIMIT]
                        for line in self.client.get_stderr_lines()[-OBSERVATION_LIMIT:]
                    ],
                },
            ) from error

    def open(self, path: Path, version: int = 1, text: str | None = None) -> str:
        uri = path.resolve().as_uri()
        self.client.send_notification(
            "textDocument/didOpen",
            {
                "textDocument": {
                    "uri": uri,
                    "languageId": "tcl",
                    "version": version,
                    "text": text if text is not None else path.read_text(),
                }
            },
        )
        self.ready(uri, version)
        return uri

    def ready(
        self,
        uri: str,
        version: int,
        *,
        after_tokens: Callable[[], None] | None = None,
    ) -> None:
        semantic_tokens(self.client, uri, self.timeout)
        if after_tokens is not None:
            after_tokens()
        deadline = time.monotonic() + self.timeout
        while time.monotonic() < deadline:
            for notification in self.client.collect_notifications(
                "textDocument/publishDiagnostics", timeout=0
            ):
                params = notification.get("params", {})
                if (
                    params.get("uri") == uri
                    and params.get("version") == version
                    and not provisional(params)
                ):
                    return
            time.sleep(0.01)
        raise TimeoutError(f"no complete diagnostics for document version {version}")

    def request(self, method: str, params: dict[str, Any]) -> Any:
        return self.client.send_request(method, params, timeout=self.timeout)

    def memory(self) -> int | None:
        process = self.client.process
        return rss_kib(process.pid).get("VmRSS") if process else None

    def close(self) -> None:
        self.client.shutdown()


def location_for(text: str) -> dict[str, int]:
    offset = text.rindex("target ")
    return {
        "line": text.count("\n", 0, offset),
        "character": offset - text.rfind("\n", 0, offset) - 1,
    }


def lsp_position(value: Any) -> tuple[int, int] | None:
    if not isinstance(value, dict):
        return None
    line = value.get("line")
    column = value.get("character")
    if (
        type(line) is int
        and type(column) is int
        and all(0 <= number < 2**31 for number in (line, column))
    ):
        return line, column
    return None


def source_navigation(
    value: Any, expected: tuple[tuple[str, tuple[int, int]], ...]
) -> bool:
    """Validate the source fixture's public locations and describe rejected shapes."""
    entries = value[:OBSERVATION_LIMIT] if isinstance(value, list) else [value]
    locations = []
    for entry in entries:
        span = entry.get("range") if isinstance(entry, dict) else None
        uri = entry.get("uri") if isinstance(entry, dict) else None
        locations.append(
            (
                uri if isinstance(uri, str) else None,
                lsp_position(span.get("start")) if isinstance(span, dict) else None,
                lsp_position(span.get("end")) if isinstance(span, dict) else None,
            )
        )

    if provisional(value):
        reason = "provisional response"
    elif value is None:
        reason = "null response"
    elif not isinstance(value, list):
        reason = "expected an array of locations"
    elif not value:
        reason = "empty location array"
    elif any(
        uri is None or start is None or end is None or start > end
        for uri, start, end in locations
    ):
        reason = "malformed location"
    elif len(value) != len(expected) or not all(
        any(
            uri == wanted_uri
            and start is not None
            and end is not None
            and (start <= point < end or start == point == end)
            for uri, start, end in locations
        )
        for wanted_uri, point in expected
    ):
        reason = "locations do not match the source fixture"
    else:
        return True

    raise InvalidNavigationResponse(
        reason,
        {
            "shape": type(value).__name__,
            "count": len(value) if isinstance(value, list) else None,
            "locations": [
                {
                    "uri": uri[:TEXT_LIMIT] if uri is not None else None,
                    "start": start,
                    "end": end,
                }
                for uri, start, end in locations
            ],
        },
    )


def run_workspace(
    args: argparse.Namespace, rows: Measurements, name: str, root: Path
) -> None:
    session = Session(args.server, root, args.dialect, args.timeout, args.scan_timeout)
    prefix = f"workspace.{name}"
    try:
        rows.observe(f"{prefix}.start_ms", session.start, bool)
        if rows.rows[f"{prefix}.start_ms"]["status"] != "measured":
            raise RuntimeError("Server initialisation did not complete")
        memory = session.memory()
        rows.rows[f"{prefix}.start_rss_kib"] = (
            {"status": "measured", "value": memory}
            if memory is not None
            else unavailable("RSS unavailable on this host")
        )
        rows.observe(f"{prefix}.cold_ms", session.scan, bool)
        if rows.rows[f"{prefix}.cold_ms"]["status"] != "measured":
            raise RuntimeError("Workspace scan did not complete")
        path = root / "main.tcl"
        text = path.read_text()
        uri = session.open(path)
        position = location_for(text)
        params = {"textDocument": {"uri": uri}, "position": position}
        declaration = ((root / "lib.tcl").resolve().as_uri(), (0, len("proc ")))
        use = (uri, (position["line"], position["character"]))

        def valid_navigation(value: Any, references: bool = False) -> bool:
            if name == "source":
                return source_navigation(
                    value, (declaration, use) if references else (declaration,)
                )
            return isinstance(value, list) and bool(value)

        rows.observe(
            f"{prefix}.point_warm_ms",
            lambda: session.request("textDocument/definition", params),
            valid_navigation,
            args.samples,
        )
        rows.observe(
            f"{prefix}.collection_ms",
            lambda: session.request(
                "textDocument/references",
                {**params, "context": {"includeDeclaration": True}},
            ),
            lambda value: valid_navigation(value, references=True),
            args.samples,
        )
        rows.observe(
            f"{prefix}.transform_ms",
            lambda: session.request(
                "textDocument/formatting",
                {
                    "textDocument": {"uri": uri},
                    "options": {"tabSize": 4, "insertSpaces": True},
                },
            ),
            lambda value: isinstance(value, list),
            args.samples,
        )
        version = 1
        phase_samples: list[dict[str, int | float]] | None = (
            [] if rows.small_edit_samples is not None and name == "small" else None
        )
        boundaries: list[float] = []

        def mark_boundary() -> None:
            boundaries.append(time.perf_counter())

        def edit_point() -> Any:
            nonlocal version
            version += 1
            change = {
                "textDocument": {"uri": uri, "version": version},
                "contentChanges": [{"text": text + f"# edit {version:08d}\n"}],
            }
            if phase_samples is not None:
                boundaries.clear()
                mark_boundary()
            session.client.send_notification("textDocument/didChange", change)
            if phase_samples is None:
                session.ready(uri, version)
            else:
                mark_boundary()
                session.ready(uri, version, after_tokens=mark_boundary)
                # Time the existing polling barrier. Publication can arrive while tokens run.
                mark_boundary()
            return session.request("textDocument/definition", params)

        def accept_edit_sample(start: float, finished: float) -> None:
            assert phase_samples is not None and len(boundaries) == 4
            sending, sent, tokens, ready = boundaries
            phase_samples.append(
                {
                    "version": version,
                    "notification_send_ms": (sent - sending) * 1000,
                    "semantic_tokens_ms": (tokens - sent) * 1000,
                    "publication_wait_ms": (ready - tokens) * 1000,
                    "definition_response_ms": (finished - ready) * 1000,
                    "total_ms": (finished - start) * 1000,
                }
            )

        rows.observe(
            f"{prefix}.point_after_edit_ms",
            edit_point,
            valid_navigation,
            args.samples,
            on_accept=accept_edit_sample if phase_samples is not None else None,
        )
        if phase_samples is not None:
            rows.small_edit_samples = phase_samples
        memory = session.memory()
        lines = sum(p.read_text().count("\n") for p in root.glob("*.tcl"))
        rows.rows[f"{prefix}.rss_per_10000_lines_kib"] = (
            {
                "status": "measured",
                "value": memory * 10_000 / lines,
                "rss_kib": memory,
                "lines": lines,
                "open_documents": 1,
            }
            if memory is not None
            else unavailable("RSS unavailable on this host")
        )
    except (RuntimeError, TimeoutError, ValueError, OSError) as error:
        rows.rows[f"{prefix}.completion"] = unavailable(
            f"{type(error).__name__}: {error}"
        )
    finally:
        session.close()
    restart = Session(args.server, root, args.dialect, args.timeout, args.scan_timeout)
    try:

        def ready_restart() -> bool:
            restart.start()
            restart.scan()
            return True

        rows.observe(f"{prefix}.restart_ms", ready_restart, bool)
    finally:
        restart.close()


def run_tcllib(args: argparse.Namespace, rows: Measurements) -> None:
    if args.tcllib is None or not args.tcllib.is_dir():
        rows.rows["tcllib.end_to_end_ms"] = unavailable(
            "No verified Tcllib 2.0 source supplied"
        )
        return
    root = args.tcllib / "modules"
    if not root.is_dir():
        raise ValueError("Tcllib root must contain modules/")
    env = {**os.environ, "TCLLIB_2_0_DIR": str(args.tcllib.resolve())}
    env.pop("SKIP_TCLLIB", None)
    subprocess.run(
        [
            "bash",
            str(REPO_ROOT / "scripts/dev/ensure-test-deps.sh"),
            "--check",
            "--tcllib-only",
        ],
        env=env,
        check=True,
        timeout=30,
        capture_output=True,
        text=True,
    )
    files = sorted(root.rglob("*.tcl"))
    if not files:
        raise ValueError("Tcllib corpus is empty")
    session = Session(args.server, root, args.dialect, args.timeout, args.scan_timeout)
    session.scan_timeout = args.tcllib_timeout
    deadline = time.monotonic() + args.tcllib_timeout

    def analyse_all() -> list[str]:
        session.start()
        session.scan()
        completed = []
        for path in files:
            if time.monotonic() >= deadline:
                raise TimeoutError(
                    f"Tcllib analysis budget exhausted after {len(completed)}/{len(files)} files"
                )
            uri = session.open(path)
            completed.append(uri)
            session.client.send_notification(
                "textDocument/didClose", {"textDocument": {"uri": uri}}
            )
        return completed

    try:
        rows.observe(
            "tcllib.end_to_end_ms", analyse_all, lambda value: len(value) == len(files)
        )
        rows.rows["tcllib.end_to_end_ms"].update(
            {"release": "2.0", "files": len(files)}
        )
    finally:
        session.close()


def artefacts(rows: Measurements, server: Path, supplied: list[str]) -> None:
    paths = {"server.native": server}
    for item in supplied:
        key, separator, value = item.partition("=")
        if not separator or key not in ARTEFACTS:
            raise ValueError(f"artefact must be a known key=path: {item}")
        paths[key] = Path(value)
    for key in ARTEFACTS:
        path = paths.get(key)
        rows.rows[f"size.{key}.bytes"] = (
            {"status": "measured", "value": path.stat().st_size}
            if path and path.is_file()
            else unavailable(
                "Artefact not built on this runner; no size inferred from another revision"
            )
        )


def engine_rows(args: argparse.Namespace, rows: Measurements, temporary: Path) -> None:
    for name, binary in [("tclvm", args.vm), ("runtime", args.runtime)]:
        if binary is None:
            rows.rows[f"engine.{name}"] = unavailable(
                "Release engine runner not supplied"
            )
            continue
        for source in sorted(BENCHMARKS.glob("*.tcl")):
            script = temporary / source.name
            script.write_text(render(source.read_text(), args.iterations))

            command = engine_command(name, str(binary), script)
            command[1:1] = ["--tcl-version", "9.0"]
            argv = tuple(command)

            def execute(
                command: tuple[str, ...] = argv,
            ) -> subprocess.CompletedProcess[str]:
                env = dict(os.environ)
                env.pop("TCL_LIBRARY", None)
                return subprocess.run(
                    command,
                    capture_output=True,
                    text=True,
                    check=True,
                    timeout=args.timeout,
                    env=env,
                )

            rows.observe(
                f"engine.{name}.{source.stem}_ms",
                execute,
                lambda result: result.returncode == 0,
                3,
            )
    if args.runtime is not None:
        rows.rows.pop("engine.runtime", None)


def markdown(result: dict[str, Any]) -> str:
    lines = [
        "# Now-1 split baseline",
        "",
        f"Revision: `{result['revision']}`. Profile: `release`. Dialect: `{result['dialect']}`.",
        "",
        "| Measurement | Status | Value |",
        "|---|---|---|",
    ]
    for key, row in sorted(result["rows"].items()):
        value = (
            str(round(row["p95_ms"], 3)) + " ms p95"
            if "p95_ms" in row
            else str(row.get("value", row.get("reason", "")))
        )
        lines.append(f"| `{key}` | {row['status']} | {value.replace('|', '/')} |")
    return "\n".join(lines) + "\n"


def owns_row(case: str, key: str) -> bool:
    if case in ("small", "large", "source"):
        return key.startswith(f"workspace.{case}.")
    if case == "tcllib":
        return key.startswith("tcllib.")
    return not key.startswith(("workspace.", "tcllib."))


def write_result(out: Path, result: dict[str, Any]) -> None:
    out.mkdir(parents=True, exist_ok=True)
    (out / "baseline.json").write_text(
        json.dumps(result, indent=2, sort_keys=True, allow_nan=False) + "\n"
    )
    (out / "baseline.md").write_text(markdown(result))


def merge_results(root: Path, revision: str) -> dict[str, Any]:
    parts = [
        json.loads(path.read_text()) for path in sorted(root.rglob("baseline.json"))
    ]
    if not parts:
        raise ValueError("No case measurements available to combine")
    result = {
        key: parts[0][key]
        for key in ("schema", "profile", "dialect", "configuration", "notes")
    }
    result.update({"revision": revision, "case": "all", "hosts": {}, "rows": {}})
    seen: set[str] = set()
    for part in parts:
        case = part.get("case")
        if case not in CASES or case in seen:
            raise ValueError(f"Unknown or duplicate benchmark case: {case}")
        if part["revision"] != revision or any(
            part[key] != result[key]
            for key in ("schema", "profile", "dialect", "configuration")
        ):
            raise ValueError(
                "Cannot combine different revisions or benchmark configurations"
            )
        seen.add(case)
        result["hosts"][case] = part["host"]
        result["rows"].update(
            {key: row for key, row in part["rows"].items() if owns_row(case, key)}
        )
    missing = sorted(set(CASES) - seen)
    defaults = Measurements()
    for key in ARTEFACTS:
        defaults.rows[f"size.{key}.bytes"] = unavailable(
            "Benchmark case did not upload a result"
        )
    for source in BENCHMARKS.glob("*.tcl"):
        defaults.rows[f"engine.tclvm.{source.stem}_ms"] = unavailable(
            "Benchmark case did not upload a result"
        )
    for case in missing:
        for key in defaults.rows:
            if owns_row(case, key):
                result["rows"][key] = unavailable(
                    f"Case {case} did not upload a result"
                )
    result["missing_cases"] = missing
    return result


def complete_counts(row: dict[str, Any]) -> list[int] | None:
    requested = row.get("requested")
    counts = row.get("result_counts")
    if (
        type(requested) is not int
        or requested < 1
        or any(
            type(row.get(field)) is not int or row[field] != requested
            for field in ("attempts", "accepted", "samples")
        )
        or row.get("excluded") != []
        or row.get("failure_observations")
        or not isinstance(counts, list)
        or len(counts) != requested
        or any(type(count) is not int or count < 0 for count in counts)
    ):
        return None
    return counts


def nonnegative_number(value: Any) -> bool:
    try:
        return type(value) in (int, float) and value >= 0 and math.isfinite(value)
    except OverflowError:
        return False


def compare_row(key: str, baseline: Any, candidate: Any) -> dict[str, Any]:
    for side, row in (("baseline", baseline), ("candidate", candidate)):
        if not isinstance(row, dict):
            return unavailable(f"{side} row missing or malformed")
        if row.get("status") != "measured":
            return unavailable(f"{side} row is {row.get('status', 'unavailable')}")
        if row.get("excluded") or row.get("failure_observations"):
            return unavailable(f"{side} row has rejected samples")

    comparison: dict[str, Any] = {"status": "compared"}
    if key.endswith("_ms"):
        unit = "ms"
        fields = ("min_ms", "median_ms", "p95_ms", "max_ms")
        base_counts = complete_counts(baseline)
        candidate_counts = complete_counts(candidate)
        if base_counts is None or candidate_counts is None:
            return unavailable("incomplete or rejected samples")
        if base_counts != candidate_counts:
            return unavailable("result counts differ")
        comparison["result_counts"] = base_counts
    elif key.endswith("_kib"):
        unit = "KiB"
        fields = ("value",)
        if key.endswith(".rss_per_10000_lines_kib"):
            for field in ("lines", "open_documents"):
                value = baseline.get(field)
                other = candidate.get(field)
                if (
                    type(value) is not int
                    or type(other) is not int
                    or value < 1
                    or value != other
                ):
                    return unavailable(
                        "open workspace sizes are incomplete or different"
                    )
                comparison[field] = value
    elif key.startswith("size.") and key.endswith(".bytes"):
        unit = "bytes"
        fields = ("value",)
    else:
        return unavailable("unsupported measurement unit")

    metrics = {}
    for field in fields:
        base_value = baseline.get(field)
        candidate_value = candidate.get(field)
        if not nonnegative_number(base_value) or not nonnegative_number(
            candidate_value
        ):
            return unavailable(f"missing or invalid {field}")
        delta = candidate_value - base_value
        percent = delta / base_value * 100 if base_value else None
        metrics[field] = {
            "baseline": base_value,
            "candidate": candidate_value,
            "delta": delta,
            "delta_percent": percent
            if percent is not None and math.isfinite(percent)
            else None,
        }
    return {**comparison, "unit": unit, "metrics": metrics}


def compare_results(baseline: Any, candidate: Any) -> dict[str, Any]:
    metadata: dict[str, Any] = {}
    stable_host_fields = ("cpu", "cores", "mem_gb")
    configuration_fields = (
        "samples",
        "engine_iterations",
        "request_timeout_s",
        "workspace_scan_timeout_s",
        "tcllib_timeout_s",
    )
    for side, result in (("baseline", baseline), ("candidate", candidate)):
        if not isinstance(result, dict):
            raise TypeError(f"{side} result must be an object")
        if result.get("schema") != SCHEMA or result.get("profile") != "release":
            raise ValueError(f"{side} result must use the current release schema")
        for field in ("revision", "pair_id", "workload_id", "dialect"):
            value = result.get(field)
            if not isinstance(value, str) or not value.strip():
                raise ValueError(f"{side} result requires {field}")
        if result.get("case") not in ("all", *CASES):
            raise ValueError(f"{side} result has an unknown case")
        configuration = result.get("configuration")
        if not isinstance(configuration, dict) or any(
            not nonnegative_number(configuration.get(field))
            or configuration[field] == 0
            for field in configuration_fields
        ):
            raise ValueError(f"{side} result requires a complete configuration")
        if not isinstance(result.get("rows"), dict):
            raise TypeError(f"{side} result requires measurement rows")
        host = result.get("host")
        if not isinstance(host, dict) or any(
            field not in host for field in stable_host_fields
        ):
            raise ValueError(f"{side} result requires stable host fields")
        stable_host = {field: host[field] for field in stable_host_fields}
        current = {
            field: result[field]
            for field in (
                "pair_id",
                "workload_id",
                "profile",
                "case",
                "dialect",
                "configuration",
            )
        }
        current["host"] = stable_host
        if side == "baseline":
            metadata = current
        else:
            for field, value in current.items():
                if metadata[field] != value:
                    raise ValueError(f"baseline and candidate differ in {field}")

    case = metadata["case"]
    expected = set(Measurements().rows) - set(DEFERRED)
    expected.update(f"size.{key}.bytes" for key in ARTEFACTS)
    keys = set(baseline["rows"]) | set(candidate["rows"])
    keys.update(key for key in expected if case == "all" or owns_row(case, key))
    return {
        "schema": 1,
        **metadata,
        "baseline_revision": baseline["revision"],
        "candidate_revision": candidate["revision"],
        "rows": {
            key: compare_row(key, baseline["rows"].get(key), candidate["rows"].get(key))
            for key in sorted(keys)
        },
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    operation = parser.add_mutually_exclusive_group()
    operation.add_argument("--server", type=Path)
    operation.add_argument("--merge", type=Path)
    operation.add_argument(
        "--compare", type=Path, nargs=2, metavar=("BASELINE", "CANDIDATE")
    )
    parser.add_argument("--case", choices=("all", *CASES), default="all")
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--revision")
    parser.add_argument(
        "--pair-id", help="Unique ID shared by the two runs on a runner"
    )
    parser.add_argument(
        "--workload-id", help="Fixed harness and corpus identity for the pair"
    )
    parser.add_argument("--dialect", default="tcl8.6")
    parser.add_argument("--samples", type=int, default=20)
    parser.add_argument(
        "--small-edit-phases",
        action="store_true",
        help="Write small-edit-phases.json for accepted small after-edit samples",
    )
    parser.add_argument("--timeout", type=float, default=120)
    parser.add_argument("--scan-timeout", type=float, default=600)
    parser.add_argument("--tcllib-timeout", type=float, default=1800)
    parser.add_argument("--tcllib", type=Path)
    parser.add_argument("--vm", type=Path)
    parser.add_argument("--runtime", type=Path)
    parser.add_argument("--iterations", type=int, default=5000)
    parser.add_argument("--artefact", action="append", default=[])
    args = parser.parse_args(argv)
    if args.small_edit_phases and (
        args.merge or args.compare or args.case not in ("small", "all")
    ):
        parser.error("--small-edit-phases requires measuring the small workspace")
    if (args.pair_id is not None or args.workload_id is not None) and (
        args.merge
        or args.compare
        or not all(
            isinstance(value, str) and value.strip()
            for value in (args.pair_id, args.workload_id)
        )
    ):
        parser.error(
            "--pair-id and --workload-id must be nonempty and supplied together when measuring"
        )
    if args.compare:
        try:
            result = compare_results(
                *(json.loads(path.read_text()) for path in args.compare)
            )
            text = json.dumps(result, indent=2, sort_keys=True, allow_nan=False)
            args.out.mkdir(parents=True, exist_ok=True)
            (args.out / "comparison.json").write_text(text + "\n")
        except (OSError, TypeError, ValueError) as error:
            parser.error(str(error))
        return 0
    if args.revision is None:
        parser.error("--revision is required when measuring or merging")
    if (
        args.samples < 1
        or args.timeout <= 0
        or args.scan_timeout <= 0
        or args.tcllib_timeout <= 0
        or args.iterations < 1
    ):
        parser.error("sample counts, iterations and timeouts must be positive")
    if args.merge:
        write_result(args.out, merge_results(args.merge, args.revision))
        return 0
    if args.server is None:
        parser.error("--server is required when measuring")
    args.server = args.server.resolve(strict=True)
    args.vm = args.vm.resolve(strict=True) if args.vm else None
    args.runtime = args.runtime.resolve(strict=True) if args.runtime else None
    args.out.mkdir(parents=True, exist_ok=True)
    rows = Measurements(small_edit_phases=args.small_edit_phases)
    artefacts(rows, args.server, args.artefact)

    def save() -> None:
        result = {
            "schema": SCHEMA,
            "case": args.case,
            "revision": args.revision,
            "profile": "release",
            "dialect": args.dialect,
            "host": host_info(),
            "configuration": {
                "samples": args.samples,
                "engine_iterations": args.iterations,
                "request_timeout_s": args.timeout,
                "workspace_scan_timeout_s": args.scan_timeout,
                "tcllib_timeout_s": args.tcllib_timeout,
            },
            "notes": [
                "No budget gate; unavailable and excluded samples are explicit.",
                "After-edit latency includes readiness of versioned diagnostics before the definition response.",
                "Engine wall time includes process startup; Tcl release is 9.0 and TCL_LIBRARY is unset.",
            ],
            "rows": {
                key: row
                for key, row in rows.rows.items()
                if args.case == "all" or owns_row(args.case, key)
            },
        }
        if args.pair_id is not None:
            result.update({"pair_id": args.pair_id, "workload_id": args.workload_id})
        write_result(args.out, result)
        if rows.small_edit_samples is not None:
            row = rows.rows[SMALL_AFTER_EDIT_ROW]
            phases = {
                "revision": args.revision,
                "dialect": args.dialect,
                "row": SMALL_AFTER_EDIT_ROW,
                "status": row["status"],
                "requested": args.samples,
                "attempts": row.get("attempts", 0),
                "samples": rows.small_edit_samples,
            }
            if args.pair_id is not None:
                phases.update(
                    {"pair_id": args.pair_id, "workload_id": args.workload_id}
                )
            (args.out / "small-edit-phases.json").write_text(
                json.dumps(phases, indent=2, allow_nan=False) + "\n"
            )

    save()
    try:
        with tempfile.TemporaryDirectory(prefix="tcl-split-baseline-") as name:
            temporary = Path(name)
            for workspace, root in stage_workspaces(
                temporary / "editor-actions"
            ).items():
                if args.case not in ("all", workspace):
                    continue
                print(f"Measuring {workspace}", flush=True)
                run_workspace(args, rows, workspace, root)
                save()
            if args.case in ("all", "tcllib"):
                run_tcllib(args, rows)
                save()
            if args.case in ("all", "engines"):
                engine_rows(args, rows, temporary)
    finally:
        save()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
