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

import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import scan_budget as tool

BUDGET = tool.Budget(cpu_seconds=60.0, rss_gb=1.0, wall_seconds=120.0)


def test_cpu_seconds_reads_utime_and_stime_after_the_command_name():
    stat = "1234 (tcl lsp) S 1 2 3 4 5 6 7 8 9 10 300 200 0 0 20 0 1 0"
    assert tool.cpu_seconds(stat, 100) == pytest.approx(5.0)


def test_peak_rss_takes_the_high_water_mark():
    status = "Name:\ttcl-lsp-server\nVmHWM:\t 2097152 kB\nVmRSS:\t 1048576 kB\n"
    assert tool.peak_rss_kb(status) == 2097152


def test_a_settled_scan_within_budget_passes():
    sample = tool.Sample(
        cpu_seconds=59.0, peak_rss_kb=512 * 1024, wall_seconds=30.0, settled=True
    )
    assert tool.breaches(sample, BUDGET) == []


@pytest.mark.parametrize(
    ("sample", "expected"),
    [
        (tool.Sample(cpu_seconds=61.0, settled=True), "cpu 61.0s > 60.0s"),
        (
            tool.Sample(peak_rss_kb=2 * tool.GIB_KB, settled=True),
            "peak rss 2.00GB > 1.00GB",
        ),
        (tool.Sample(wall_seconds=121.0, settled=True), "wall 121.0s > 120.0s"),
        (tool.Sample(), "scan did not settle"),
        (tool.Sample(exit_code=-9), "server exited with -9"),
    ],
)
def test_each_breach_is_reported(sample, expected):
    assert expected in tool.breaches(sample, BUDGET)


def test_an_unbounded_scan_is_stopped_once_any_budget_is_certainly_exceeded():
    assert not tool.certainly_over(tool.Sample(cpu_seconds=60.0), BUDGET)
    assert tool.certainly_over(tool.Sample(peak_rss_kb=tool.GIB_KB + 1), BUDGET)


class FakeProcess:
    def __init__(self, exits_on_request: bool):
        self.exits_on_request = exits_on_request
        self.returncode = None
        self.killed = False

    def poll(self):
        return self.returncode

    def wait(self, timeout=None):
        if self.returncode is None:
            raise tool.subprocess.TimeoutExpired("server", timeout)
        return self.returncode

    def kill(self):
        self.killed = True
        self.returncode = -9


class FakeClient:
    def __init__(self, exits_on_request: bool):
        self.process = FakeProcess(exits_on_request)
        self.sent = []

    def send_request(self, method, params, timeout):
        self.sent.append(method)

    def send_notification(self, method):
        self.sent.append(method)
        if self.process.exits_on_request:
            self.process.returncode = 0


def test_a_settled_server_is_asked_to_exit():
    client = FakeClient(exits_on_request=True)
    tool.stop(client, settled=True, grace=1.0)
    assert client.sent == ["shutdown", "exit"]
    assert not client.process.killed


def test_an_unsettled_or_stuck_server_is_killed():
    unsettled = FakeClient(exits_on_request=True)
    tool.stop(unsettled, settled=False, grace=1.0)
    assert unsettled.sent == [] and unsettled.process.killed

    stuck = FakeClient(exits_on_request=False)
    tool.stop(stuck, settled=True, grace=1.0)
    assert stuck.process.killed
