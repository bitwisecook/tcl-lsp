# BIG-IP Python bindings

[Manual index](../README.md) · [Source](../../../rust/tcl-bigip-python/docs/index.rst)

Build the PyO3 wheel with `maturin develop --manifest-path rust/tcl-bigip-python/Cargo.toml`. In that environment run `sphinx-build -b html rust/tcl-bigip-python/docs /tmp/bigip-python-manual`.

```python
from f5orchestrator import Graph, invoke

response = invoke("monitor_policy", "min 1 of { /Common/tcp /Common/https }")
graph = Graph.from_archive("east.ucs", format="ucs", authority="east")
print(graph.virtual_server("/Common/checkout").destination.address)
```

`invoke` runs in-process and returns a result or error envelope. The typed graph uses Python ipaddress values. FixtureRollout supports promotion and rollback entirely in memory. See the package README for the fixture example.

## `invoke(operation: str, input_data: object) -> dict[str, object]`

Execute a version 1 offline request and return its response envelope.

## `Graph`

`from_archive(path, *, format, authority=Ellipsis, passphrase=None)`

Open a supported archive and project its configuration members.

`from_scf(source, *, authority=Ellipsis)`

Build an immutable view of the supplied configuration text.

`pool_link(virtual_server)`

Inspect the configured default pool reference, including unresolved links.

`pool_links(virtual_server)`

Follow visible pool links through the virtual and its rules or policies.

`pools(virtual_server)`

Return distinct resolved pools, in first-link order.

## `FixtureRollout`

`apply(*, reject_site=None, fail_verification_site=None)`

Apply the current stage, advancing after a verified previous stage.

`from_json(manifest)`

Prepare a release over a simulated all-blue estate.

rollback()

Compensate the current stage and report any unresolved objects.

## Graph example

Run this setup before trying the graph object examples.

```python
from f5orchestrator import Graph

graph = Graph.from_scf("""
ltm pool /Common/backend {
    monitor min 1 of { /Common/tcp /Common/https }
    members { /Common/192.0.2.20:8443 { } }
}
ltm virtual /Common/checkout {
    destination /Common/[2001:db8::10%0]:any
    pool /Common/backend
}
""", authority="east")
vs = graph.virtual_server("/Common/checkout")
pool = graph.pool("/Common/backend")
assert vs.pool.path == pool.path
```

## API reference

- [`Endpoint`](python/endpoint.md)
- [`FixtureRollout`](python/fixture-rollout.md)
- [`Graph`](python/graph.md)
- [`GraphObject`](python/graph-object.md)
- [`ManagedObjectId`](python/managed-object-id.md)
- [`Pool`](python/pool.md)
- [`PoolLink`](python/pool-link.md)
- [`PoolMember`](python/pool-member.md)
- [`PoolMonitorMode`](python/pool-monitor-mode.md)
- [`PoolMonitorPolicy`](python/pool-monitor-policy.md)
- [`RolloutMode`](python/rollout-mode.md)
- [`RolloutOutcome`](python/rollout-outcome.md)
- [`TrafficWeights`](python/traffic-weights.md)
- [`UnresolvedReferenceError`](python/unresolved-reference-error.md)
- [`VirtualServer`](python/virtual-server.md)
- [`WriteReceipt`](python/write-receipt.md)
- [`invoke`](python/invoke.md)

See the [fixture walkthrough](../../../rust/tcl-bigip-python/README.md) for archive reads and staged promotion with compensation.
