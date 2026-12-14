# Typed model, graph and archives

[Stack manual](README.md) · [Archive API](../rendered/rust-api/tcl_bigip_rest/archive/index.md) · [Python graph API](../rendered/python/graph.md)

The registry describes object kinds, properties and reference roles.
`tcl-bigip` owns the configuration parser, typed values and graph. Managed
reads project the fields required by a caller. Query, report, editor and
archive consumers can use the shared configuration model and references.

## Values and identities

| Concept | Use |
| --- | --- |
| Qualified name | Preserve partition and folder segments. `/Common/App/vs` and `/Tenant/App/vs` name different objects. |
| Endpoint | Address, optional route domain and optional port are separate. IPv4 can use colon ports, and IPv6 can use the native dot-port or a bracketed spelling. Preserve explicit zero, wildcard spelling and omitted fields. |
| Reference | Keep the source object, source property and recorded spelling. A linked pool view may contain no resolved target. |
| Identity | The managed `ObjectId` is authority, partition, kind and qualified path. It identifies plan operations. The registry design's generated rename-stable object identity is a separate concern from this API. |
| Dialect and evidence | Object kind, field, reference type, value constraints and native mutation spelling must be interpreted for the target version and driver. Registry coverage and appliance write qualification answer different questions. |

The expanded [registry contract](../../../docs/design/f5/bigip-registry-architecture.md#typed-values)
describes kinds, versioning, relationship edges, source ranges and the graph
identity design.

## Archive formats and provenance

SCF supplies configuration text. UCS supplies recognised configuration
members and can require a passphrase. The QKView reader accepts supported
gzip-tar layouts and projects configuration members, including partition
configuration. The reader records the file digest and member names.
Unsupported archive layouts, missing objects, duplicated identities and
unavailable projections require fresh evidence before a write decision.
Archive coverage here is configuration. Logs, statistics and capture
durations have separate inputs.

```python
from f5orchestrator import Graph

graph = Graph.from_scf("""
ltm pool /Common/App/backend {
    members { /Common/App/192.0.2.20:8443 { } }
}
ltm virtual /Common/App/checkout {
    destination /Common/App/[2001:db8::10%0]:any
    pool /Common/App/backend
}
""", authority="east")
virtual = graph.virtual_server("/Common/App/checkout")
assert virtual.destination.route_domain == 0
for link in graph.pool_links(virtual):
    print(link.parent.path, link.parent_prop, link.reference, link.target.path)
```

Use `Graph.from_archive(path, format="ucs", authority="east")` to load a
file-backed view with archive provenance. `VirtualServer.pool` raises
`UnresolvedReferenceError` when the configured default cannot be resolved.
Use `Graph.pool_link` to keep the unresolved relationship available for
diagnosis. `Graph.pools` returns distinct resolved pools across supported
relationships. [Pool links](../rendered/python/pool-link.md) · [Endpoint](../rendered/python/endpoint.md)

## Query, reporting and source fidelity

The CLI's query engine and report generator consume structured
configuration and relationship data. The editor can use source-aware
spans for object and reference navigation. The graph derived from an
archive identifies what was captured. It does not certify a live appliance's
state, synchronisation or certificate validity at a later time.
[Query internals](https://github.com/bitwisecook/f5q-rs/blob/e420c0309ccea88e27306dd19c5f026763c28aa188151491630d5ab72f764f6e/docs/design/f5/f5-query-engine-internals.md) · [Report renderer](https://github.com/bitwisecook/f5q-rs/blob/e420c0309ccea88e27306dd19c5f026763c28aa188151491630d5ab72f764f6e/docs/design/f5/f5-query-renderer-contract.md)
