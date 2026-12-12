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

"""Read-only BIG-IP graph views and an offline rollout fixture."""

import json

from ._native import (
    Endpoint,
    FixtureRollout,
    Graph,
    GraphObject,
    ManagedObjectId,
    Pool,
    PoolLink,
    PoolMember,
    PoolMonitorMode,
    PoolMonitorPolicy,
    RolloutMode,
    RolloutOutcome,
    TrafficWeights,
    UnresolvedReferenceError,
    VirtualServer,
    WriteReceipt,
    invoke_json,
)


def invoke(operation: str, input_data: object) -> dict[str, object]:
    """Execute a version 1 offline request and return its response envelope."""
    return json.loads(
        invoke_json(
            json.dumps({"version": 1, "operation": operation, "input": input_data})
        )
    )


__all__ = [
    "Endpoint",
    "FixtureRollout",
    "Graph",
    "GraphObject",
    "ManagedObjectId",
    "Pool",
    "PoolLink",
    "PoolMember",
    "PoolMonitorMode",
    "PoolMonitorPolicy",
    "RolloutMode",
    "RolloutOutcome",
    "TrafficWeights",
    "UnresolvedReferenceError",
    "VirtualServer",
    "WriteReceipt",
    "invoke",
]
