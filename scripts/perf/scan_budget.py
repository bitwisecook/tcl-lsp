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

"""Cold workspace scan budget gate.

Starts a server on a workspace root, opens one document, and samples the
process until the scan has signalled and CPU has been idle for a while. The
run fails when CPU-seconds, peak RSS or wall time exceed their budgets, and
it stops the server as soon as a budget is certainly exceeded, so a
regression that grows without bound reports instead of exhausting the host.

    python3 scripts/perf/scan_budget.py --server target/ci/tcl-lsp-server \\
        --root tmp/tk9.0.4 --open tmp/tk9.0.4/library/text.tcl \\
        --max-cpu 90 --max-rss-gb 1.0 --max-wall 120
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import time
from dataclasses import asdict, dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / ".claude" / "skills" / "lsp-client"))

GIB_KB = 1024 * 1024


@dataclass(frozen=True)
class Budget:
    cpu_seconds: float
    rss_gb: float
    wall_seconds: float


@dataclass
class Sample:
    cpu_seconds: float = 0.0
    peak_rss_kb: int = 0
    wall_seconds: float = 0.0
    settled: bool = False
    exit_code: int | None = None
    stages: list[str] = field(default_factory=list)


def cpu_seconds(stat: str, ticks: int) -> float:
    """User plus system CPU from the text of /proc/<pid>/stat."""
    fields = stat.rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / ticks


def peak_rss_kb(status: str) -> int:
    """The larger of VmRSS and VmHWM from the text of /proc/<pid>/status."""
    peak = 0
    for line in status.splitlines():
        if line.startswith(("VmRSS:", "VmHWM:")):
            peak = max(peak, int(line.split()[1]))
    return peak


def breaches(sample: Sample, budget: Budget) -> list[str]:
    found = []
    if sample.exit_code is not None:
        found.append(f"server exited with {sample.exit_code}")
    elif not sample.settled:
        found.append("scan did not settle")
    if sample.cpu_seconds > budget.cpu_seconds:
        found.append(f"cpu {sample.cpu_seconds:.1f}s > {budget.cpu_seconds:.1f}s")
    rss_gb = sample.peak_rss_kb / GIB_KB
    if rss_gb > budget.rss_gb:
        found.append(f"peak rss {rss_gb:.2f}GB > {budget.rss_gb:.2f}GB")
    if sample.wall_seconds > budget.wall_seconds:
        found.append(f"wall {sample.wall_seconds:.1f}s > {budget.wall_seconds:.1f}s")
    return found


def certainly_over(sample: Sample, budget: Budget) -> bool:
    return (
        sample.cpu_seconds > budget.cpu_seconds
        or sample.peak_rss_kb > budget.rss_gb * GIB_KB
        or sample.wall_seconds > budget.wall_seconds
    )


def stop(client, settled: bool, grace: float) -> None:
    """Ask a settled server to exit so wrappers such as valgrind can report."""
    if settled and client.process.poll() is None:
        try:
            client.send_request("shutdown", {}, timeout=grace)
            client.send_notification("exit")
            client.process.wait(timeout=grace)
        except (OSError, RuntimeError, TimeoutError, subprocess.TimeoutExpired):
            pass
    if client.process.poll() is None:
        client.process.kill()
        client.process.wait()


def measure(
    server: str,
    root: str,
    document: str,
    budget: Budget,
    idle: float,
    grace: float = 10.0,
) -> Sample:
    import lsp_client as lc

    os.environ.setdefault("TCL_LSP_TRACE_WORKSPACE_SCAN", "1")
    ticks = os.sysconf("SC_CLK_TCK")
    client = lc.LspClient(root, [server])
    started = time.monotonic()
    client.start()
    pid = client.process.pid
    lc.initialize(client)
    lc.open_document(client, document)
    sample = Sample()
    signalled = False
    last_cpu = 0.0
    last_busy = time.monotonic()
    seen = 0
    try:
        while True:
            time.sleep(0.25)
            now = time.monotonic()
            if client.process.poll() is not None:
                sample.exit_code = client.process.returncode
                sample.wall_seconds = now - started
                return sample
            sample.cpu_seconds = cpu_seconds(
                Path(f"/proc/{pid}/stat").read_text(), ticks
            )
            sample.peak_rss_kb = max(
                sample.peak_rss_kb, peak_rss_kb(Path(f"/proc/{pid}/status").read_text())
            )
            lines = client.get_stderr_lines()
            sample.stages += [
                f"{line.strip()[:120]} cpu={sample.cpu_seconds:.1f}s "
                f"rss={sample.peak_rss_kb / GIB_KB:.2f}GB"
                for line in lines[seen:]
                if "[workspace_scan] scan." in line
            ]
            seen = len(lines)
            signalled = signalled or any(
                lc.WORKSPACE_SCAN_SIGNAL in message
                for message in client.get_log_messages()
            )
            if sample.cpu_seconds - last_cpu > 0.05:
                last_busy = now
            last_cpu = sample.cpu_seconds
            if signalled and now - last_busy >= idle:
                sample.settled = True
                sample.wall_seconds = last_busy - started
                return sample
            sample.wall_seconds = now - started
            if certainly_over(sample, budget):
                return sample
    finally:
        stop(client, sample.settled, grace)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--server", required=True, help="tcl-lsp-server binary")
    ap.add_argument("--root", required=True, help="workspace folder to scan")
    ap.add_argument(
        "--open", required=True, help="document opened to start the session"
    )
    ap.add_argument("--max-cpu", type=float, required=True, help="CPU-seconds budget")
    ap.add_argument("--max-rss-gb", type=float, required=True, help="peak RSS budget")
    ap.add_argument(
        "--max-wall", type=float, required=True, help="wall-clock budget to idle"
    )
    ap.add_argument(
        "--idle", type=float, default=6.0, help="idle seconds that end the scan"
    )
    ap.add_argument(
        "--grace", type=float, default=10.0, help="seconds to exit after shutdown"
    )
    ap.add_argument("--json", help="write the measurement here")
    args = ap.parse_args(argv)

    budget = Budget(args.max_cpu, args.max_rss_gb, args.max_wall)
    sample = measure(args.server, args.root, args.open, budget, args.idle, args.grace)
    for stage in sample.stages:
        print(f"  {stage}")
    failed = breaches(sample, budget)
    print(
        f"{args.root}: cpu={sample.cpu_seconds:.1f}s "
        f"peak_rss={sample.peak_rss_kb / GIB_KB:.2f}GB wall={sample.wall_seconds:.1f}s "
        f"{'FAIL ' + '; '.join(failed) if failed else 'ok'}"
    )
    if args.json:
        Path(args.json).write_text(
            json.dumps(
                {"root": args.root, "budget": asdict(budget), **asdict(sample)},
                indent=2,
            )
        )
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
