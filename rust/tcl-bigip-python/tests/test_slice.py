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

import hashlib
import io
import json
import tarfile
import tempfile
import unittest
from ipaddress import IPv4Address, IPv6Address
from pathlib import Path

from f5orchestrator import (
    FixtureRollout,
    Graph,
    Pool,
    PoolMonitorMode,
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

    def test_monitor_quorum_keeps_the_threshold_and_qualified_paths(self):
        graph = Graph.from_scf(
            SCF.replace(
                "ltm pool /Common/App/shared {",
                "ltm pool /Common/App/shared {\n"
                "    monitor min 1 of { /Common/tcp /Common/App/https }",
            )
        )
        monitor = graph.virtual_server("/Common/App/vs").pool.monitor_policy
        self.assertEqual(monitor.mode, PoolMonitorMode.AtLeast)
        self.assertEqual(monitor.minimum, 1)
        self.assertEqual(monitor.monitor_paths, ["/Common/tcp", "/Common/App/https"])
        original = Graph.from_scf(SCF).virtual_server("/Common/App/vs")
        self.assertIsNone(original.pool.monitor_policy)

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

    def test_graph_opens_local_formats_and_resolves_links_between_members(self):
        virtual = "ltm virtual /Tenant/App/vs {\n pool /Tenant/App/pool\n}\n"
        pool = "ltm pool /Tenant/App/pool {\n members { 192.0.2.21:443 { } }\n}\n"
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            scf = directory / "fixture.scf"
            scf.write_text(virtual + pool, encoding="utf-8")
            self.assertEqual(
                Graph.from_archive(scf, format="scf")
                .virtual_server("/Tenant/App/vs")
                .pool.path,
                "/Tenant/App/pool",
            )
            for archive_format in ("ucs", "qkview"):
                with self.subTest(format=archive_format):
                    archive = directory / f"fixture.{archive_format}"
                    with tarfile.open(archive, "w:gz") as package:
                        for path, text in (
                            ("config/bigip.conf", virtual),
                            ("config/partitions/Tenant/bigip.conf", pool),
                        ):
                            content = text.encode("utf-8")
                            member = tarfile.TarInfo(path)
                            member.size = len(content)
                            package.addfile(member, io.BytesIO(content))
                    graph = Graph.from_archive(archive, format=archive_format)
                    self.assertEqual(
                        graph.archive_sha256,
                        hashlib.sha256(archive.read_bytes()).hexdigest(),
                    )
                    self.assertEqual(
                        graph.archive_members,
                        ["config/bigip.conf", "config/partitions/Tenant/bigip.conf"],
                    )
                    pool_view = graph.virtual_server("/Tenant/App/vs").pool
                    self.assertEqual(
                        pool_view.members[0].endpoint.address, IPv4Address("192.0.2.21")
                    )


def fixture_rollout(*, canary=False):
    root = Path(__file__).resolve().parents[3]
    manifest = json.loads(
        (root / "docs/design/f5/examples/checkout-two-site-release.json").read_text(
            encoding="utf-8"
        )
    )
    if not canary:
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

    def test_failed_canary_promotion_restores_the_verified_canary(self):
        rollout = fixture_rollout(canary=True)
        self.assertEqual(rollout.stage_count, 2)
        self.assertEqual(rollout.apply().mode, RolloutMode.Complete)
        self.assertEqual(rollout.current_stage, 1)
        self.assertEqual(rollout.weights("east").green, 500)
        self.assertEqual(rollout.weights("west").green, 0)
        failed = rollout.apply(reject_site="west")
        self.assertEqual(rollout.current_stage, 2)
        self.assertEqual(failed.mode, RolloutMode.RolledBack)
        self.assertEqual(failed.pending, [])
        self.assertEqual(rollout.weights("east").green, 500)
        self.assertEqual(rollout.weights("west").green, 0)

    def test_failed_verification_restores_both_applied_sites(self):
        rollout = fixture_rollout()
        restored = rollout.apply(fail_verification_site="west")
        self.assertEqual(restored.mode, RolloutMode.RolledBack)
        self.assertIn("fixture could not verify the site", restored.failure)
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
                ("west", False, True),
                ("west", True, True),
                ("east", True, True),
            ],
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
