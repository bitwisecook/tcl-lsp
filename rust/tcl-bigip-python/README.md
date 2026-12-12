# BIG-IP Python bindings

This PyO3 package exposes typed views of SCF, UCS and recognised QKView
snapshots and fixture-backed blue/green and canary rollouts. An immutable graph exposes virtual
destinations, default pools, typed pool members and resolved pool links
with their source object and property. IPv4 and IPv6 hosts are Python
`ipaddress` objects. Route domain and port stay on the endpoint. A pool's
`monitor_policy` carries its typed mode, qualified monitor paths and any
quorum threshold. A snapshot that omits the monitor expression yields
`None`.

Build and install into an active virtual environment with maturin from
the repository root.

```sh
maturin develop --manifest-path rust/tcl-bigip-python/Cargo.toml
python -m unittest discover -s rust/tcl-bigip-python/tests
```

```python
from pathlib import Path

from f5orchestrator import Graph

graph = Graph.from_scf(Path("bigip.scf").read_text(), authority="east")
virtual = graph.virtual_server("/Common/checkout")
print(virtual.destination.address)
for link in graph.pool_links(virtual):
    print(link.target, link.parent.path, link.parent_prop)
```

Use `Graph.from_archive(Path("east.ucs"), format="ucs", authority="east")`
to resolve references across archive configuration members. The accepted formats
are `scf`, `ucs` and `qkview`. An encrypted UCS accepts a `passphrase` keyword.
`archive_sha256` identifies the original archive bytes and `archive_members`
lists the container configuration members used to build the graph. A standalone
SCF has no container members.

The graph uses the Rust parser's resolved references. It exposes an
unresolved configured default pool explicitly. Graph coverage of indirect
links is limited to references the Rust snapshot graph can resolve.

```python
import json
from pathlib import Path

from f5orchestrator import FixtureRollout

release = json.loads(Path("docs/design/f5/examples/checkout-two-site-release.json").read_text())
release["rollout"] = {"strategy": "blue_green"}
rollout = FixtureRollout.from_json(json.dumps(release))
outcome = rollout.apply(reject_site="west")
print(outcome.mode, outcome.failure, rollout.weights("east").blue)
```

The fixture starts all-blue. It uses the Rust estate transaction to apply
and reverse traffic changes and keeps the state in memory. Omit
`reject_site` for a successful promotion, then call `rollback()` to
restore blue. Keep the example's original canary strategy to rehearse a
staged rollout. Each `apply()` advances one stage, and rollback restores
the allocation at the start of that stage. If west rejects promotion in
the example, east returns to 5% green and west stays at 0%. Pass
`fail_verification_site="west"` to rehearse successful writes followed by failed
verification and reverse-order compensation.

This package contains no live write entry point.
