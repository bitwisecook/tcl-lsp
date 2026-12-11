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

import json
import unittest
from ipaddress import IPv4Address, IPv6Address
from pathlib import Path

from f5orchestrator import (
    FixtureRollout,
    Graph,
    Pool,
    RolloutMode,
    UnresolvedReferenceError,
)

SCF = """\
ltm pool /Common/App/shared {
    members {
        /Common/App/192.0.2.20:8443 { }
        /Common/App/2001:db8::21%7.8443 { }
    }
}
ltm rule /Common/App/select {
    when CLIENT_ACCEPTED { pool /Common/App/shared }
}
ltm virtual /Common/App/vs {
    destination /Common/App/[2001:db8::10%0]:any
    pool /Common/App/shared
    rules { /Common/App/select }
}
ltm virtual /Common/missing {
    destination /Common/192.0.2.4
    pool /Common/not-in-snapshot
}
ltm virtual /Common/unset {
    destination /Common/192.0.2.5
}
"""


class GraphTests(unittest.TestCase):
    def test_native_addresses_and_pool_reference_sources(self):
        graph = Graph.from_scf(SCF, authority="east")
        vs = graph.virtual_server("/Common/App/vs")
        self.assertEqual(vs.destination.address, IPv6Address("2001:db8::10"))
        self.assertEqual(vs.destination.route_domain, 0)
        self.assertEqual(vs.destination.port, 0)
        self.assertEqual(vs.destination.port_spelling, "any")
        self.assertEqual(vs.destination.folder, "/Common/App")
        self.assertIsInstance(vs.pool, Pool)
        self.assertEqual(vs.pool.members[0].endpoint.address, IPv4Address("192.0.2.20"))
        self.assertEqual(
            vs.pool.members[1].endpoint.address, IPv6Address("2001:db8::21")
        )
        self.assertEqual(vs.pool.members[1].endpoint.route_domain, 7)
        self.assertEqual(vs.pool.members[1].endpoint.port, 8443)
        self.assertEqual(
            [pool.path for pool in graph.pools(vs)], ["/Common/App/shared"]
        )
        self.assertEqual(
            [
                (link.parent.path, link.parent_prop, link.target.path)
                for link in graph.pool_links(vs)
            ],
            [
                ("/Common/App/vs", "pool", "/Common/App/shared"),
                ("/Common/App/select", "source", "/Common/App/shared"),
            ],
        )
        self.assertEqual(graph.pool_link(vs).parent.authority, "east")

    def test_unresolved_unset_and_cross_snapshot_links(self):
        graph = Graph.from_scf(SCF)
        missing = graph.virtual_server("/Common/missing")
        self.assertEqual(missing.destination.address, IPv4Address("192.0.2.4"))
        self.assertIsNone(missing.destination.route_domain)
        self.assertIsNone(missing.destination.port)
        with self.assertRaises(UnresolvedReferenceError):
            _ = missing.pool
        link = graph.pool_link(missing)
        self.assertEqual(link.reference, "/Common/not-in-snapshot")
        self.assertIsNone(link.target)
        self.assertIsNone(graph.virtual_server("/Common/unset").pool)
        with self.assertRaisesRegex(ValueError, "another graph snapshot"):
            Graph.from_scf(SCF).pool_links(missing)


def fixture_rollout():
    root = Path(__file__).resolve().parents[3]
    manifest = json.loads(
        (root / "docs/design/f5/examples/checkout-two-site-release.json").read_text(
            encoding="utf-8"
        )
    )
    manifest["rollout"] = {"strategy": "blue_green"}
    return FixtureRollout.from_json(json.dumps(manifest))


class RolloutTests(unittest.TestCase):
    def test_promotion_and_explicit_rollback(self):
        rollout = fixture_rollout()
        self.assertEqual(rollout.weights("east").blue, 10_000)
        promoted = rollout.apply()
        self.assertEqual(promoted.mode, RolloutMode.Complete)
        self.assertIsNone(promoted.failure)
        self.assertEqual(rollout.weights("east").green, 10_000)
        self.assertEqual(rollout.weights("west").green, 10_000)

        restored = rollout.rollback()
        self.assertEqual(restored.mode, RolloutMode.RolledBack)
        self.assertEqual(restored.pending, [])
        self.assertEqual(rollout.weights("east").blue, 10_000)
        self.assertEqual(rollout.weights("west").blue, 10_000)
        self.assertEqual(
            [(row.object.authority, row.restoring) for row in rollout.writes],
            [("east", False), ("west", False), ("west", True), ("east", True)],
        )

    def test_west_rejection_restores_the_earlier_east_write(self):
        rollout = fixture_rollout()
        restored = rollout.apply(reject_site="west")
        self.assertEqual(restored.mode, RolloutMode.RolledBack)
        self.assertIn("fixture rejected the site promotion", restored.failure)
        self.assertEqual(restored.pending, [])
        self.assertEqual(rollout.weights("east").blue, 10_000)
        self.assertEqual(rollout.weights("west").blue, 10_000)
        self.assertEqual(
            [
                (row.object.authority, row.restoring, row.applied)
                for row in rollout.writes
            ],
            [
                ("east", False, True),
                ("west", False, False),
                ("east", True, True),
            ],
        )
