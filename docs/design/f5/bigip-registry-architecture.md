# BIG-IP object registry — architecture

This is the technical contract for the BIG-IP object registry — the single
source of truth `f5` uses for every TMSH object kind, every property, every
value type. The user-facing companion is
[`docs/kcs/features/kcs-feature-bigip-registry.md`](../../kcs/features/kcs-feature-bigip-registry.md).

## Overview

The registry tells the rest of the system how to:

- Classify a property's value shape.
- Project that value through the query DSL.
- Render it back to TMSH source.
- Enumerate the references it carries for the graph / LSP layers.

The user-facing payoff is consistent behaviour across `f5 grep`, `f5 query`,
`f5 explain`, `f5 rename`, document links, definition jump, references,
rename, and semantic tokens: every place that asks "what does this property
reference?" hits the same dispatch.

The catalogue is a compile-time static in `rust/tcl-registry/src/bigip/`;
the typed values it describes live in `rust/bigip-conf-tree/src/value/`.
The tree crate builds object graphs and links. `tcl-bigip` uses the schema for
tmsh emission, and `tcl-bigip-query` uses it for DSL projection.

## Object kind catalogue

Every object kind is a curated `BigipObjectSpec` entry under
`rust/tcl-registry/src/bigip/data/`, one module per TMSH module (`ltm.rs`,
`gtm.rs`, `net.rs`, `security.rs`, `sys.rs`, …). Hundreds of distinct kinds
across:

- **`ltm.*`** — pool, virtual, monitor (40+ types), profile (60+ types),
  node, rule, persistence, snatpool, policy, data-group, global-settings,
  classification, …
- **`gtm.*`** — pool, server, wideip, region, monitor, listener,
  prober-pool, distributed-app, …
- **`security.*`** — firewall policy / rule-list / port-list / address-list
  / schedule, NAT policy / source-translation, ip-intelligence, dos
  profile, log profile, ssh profile, …
- **`net.*`** — vlan, self, route, route-domain, tunnel, ipsec,
  rate-shaping, fdb, packet-filter, …
- **`sys.*`** — file ssl-cert / ssl-key, management-route, log-config-*,
  crypto-*, ntp / dns / snmp / global-settings, …
- **`apm.*`**, **`asm.*`**, **`auth.*`**, **`cm.*`**, **`pem.*`**,
  **`vcmp.*`**, **`cli.*`**, **`ilx.*`**, **`analytics.*`**, **`saas.*`**,
  **`wam.*`**, **`wom.*`**, **`api_protection.*`** — full coverage.

`BigipRegistry` (built once via `default_registry()`) owns the lookup
surface:

| Method | Answers |
|---|---|
| `get(kind)` | The spec for a canonical kind name (`"ltm_virtual"`). |
| `get_by_header(module, object_type)` / `kind_for_header` | Which kind a parsed stanza header names. |
| `candidate_registry_kinds_for_display(display_kind)` | Translate a display-form kind back to the registry's underscored keys. |
| `candidate_kinds_for_key` / `candidate_kinds_for_section_item` | Which kinds a nested key or section item could belong to. |
| `kind_names()` / `specs()` | Whole-catalogue enumeration, for audits and dumps. |

## Property model

Each property is a `BigipPropertySpec` — a plain `Copy` struct of static
slices, with `..BigipPropertySpec::DEFAULT` filling the unset fields:

| Field | Meaning |
|---|---|
| `name` | Property identifier as it appears in tmsh. |
| `value_type` | `ValueKind` — the collapsed value tag. |
| `shape_kind` | A richer kind when `value_type` collapses the scalar (an `Enum` of `disabled`/`enabled` carrying `shape_kind: Boolean`). |
| `in_sections` | Parent sections this property may appear in; empty means unconstrained. |
| `required` / `repeated` / `allow_none` | Create-time requirement, multiplicity, and whether the literal `none` clears the value. |
| `enum_values`, `min_value`, `max_value`, `pattern` | The permitted value space. |
| `references` | The object kinds this property may name — the outbound graph edges. |
| `default`, `description`, `usage_flags` | Documented default, prose, and lifecycle flags (`deprecated`, `read_only`, `not_synced`, …). |
| `list_operators` | The tmsh list operators the property accepts (`add` / `delete` / `modify` / `replace-all-with`). |
| `block` | Nested sub-properties for object-shaped blocks. |

Two derived predicates carry contract weight:

- `is_list_valued()` is defined as `!list_operators.is_empty()`. A property
  is list-valued to the emitter *because* it declares operators, not
  because its `value_type` is `List` — so a `List` property that declares
  no operators is deliberately excluded from full-body list emission.
- `is_block()` is `!block.is_empty()`.

`ValueKind` is the canonical vocabulary: `String`, `Integer`, `Float`,
`Boolean`, `Enum`, `Reference`, `List`, `Block`, `IpAddress`, `Endpoint`,
`Object`, `Unknown`. `as_str()` gives each a stable wire tag
(`"ip-address"`, …) that the audit dumper and JSON output use.

## Reference edges

`ReferenceEdge` records `(from_kind, property) -> to_kinds`.
`reference_edges_from(kind)` iterates a kind's outbound edges and
`reference_targets(from_kind, property)` resolves one property's candidate
targets. This is the declarative half of the graph: it says which
properties *can* point somewhere, without saying how to parse the value.

## Typed values

The value types the registry's vocabulary describes are concrete Rust types
in `rust/bigip-conf-tree/src/value/`. Each round-trips to its canonical F5
spelling through `Display` and parses through `parse` / `try_parse`, so a
reconstructed object compares equal to the parsed one.

### Scalar foundations

- `Address` / `IPAddress` / `FQDN` (`address.rs`) — IPv4, IPv6, FQDN.
- `Network` / `Cidr` (`network.rs`) — CIDR with the `default` keyword and
  dotted-quad netmask round-trip.
- `Port` (`port.rs`), `PortSet` (`port_set.rs`) — single port and wildcards.
- `Partition` (`partition.rs`), `Folder` / `ObjectPath` (`folder.rs`) —
  path identity.
- `RouteDomain` (`route_domain.rs`), `IPRange` (`ip_range.rs`), the
  address-classification predicates (`ip_class.rs`).
- `BigipList` / `ListItem` / `ListItemValue` / `ListSyntax` /
  `SourceSpan` (`bigip_list.rs`) — the typed list, one `ListItem` per
  element, each carrying its own source span.

### Compound (per-property)

- `Destination` (`destination.rs`) — `ltm virtual` / pool-member
  destination (`[partition/]address[%route-domain][.|:port]`).
- `MonitorExpression` / `MonitorMode` (`monitor_expression.rs`) —
  pool / node / GTM monitor expression (`default` / `none` / a single
  monitor / `M1 and M2` / `min N of { … }`), with per-monitor source spans.
- `ProfileAttachment` / `PersistenceAttachment` (`attachments.rs`) —
  `ltm virtual.profiles` and `.persist` keyed-block items.
- `SnatMode` (`snat_mode.rs`) — the `source-address-translation` sum type
  (automap / snat-pool / none).
- `DataGroupRecord` (`data_group_record.rs`) — an
  `ltm data-group internal.records` entry.
- `GtmRegionMember` (`gtm_region_member.rs`) — a `gtm region.region-members`
  row.
- `CertKeyChain` (`cert_key_chain.rs`) — an
  `ltm profile {client,server}-ssl.cert-key-chain` entry.
- `FirewallRule` / `FirewallEndpoint` / `NatRule` (`firewall_rule.rs`) —
  a `security firewall rule-list.rules[]` body.
- The `ltm policy` rule / condition / action types (`policy.rs`).

## Target dialects and operation evidence

The object schema uses the existing BIG-IP version axis and the sparse
object and property version ranges in `tcl-registry::bigip`. A schema range
answers which fields the model can interpret. A native operation can have
its own narrower evidence, even when the field exists in the schema.

The same registry holds native operation observations under a canonical
object kind, optional property, and operation. The target dialect combines
the reported TMOS release and exact build with the driver and, for API
drivers, the requested API version. The model exposes this registry as
`tcl_bigip::schema`. Drivers use canonical keys and keep native routes,
commands, payloads and readback codecs at their boundary.

The initial table records REST replacement of a nonempty virtual server
`rules` list on 21.1.0.1 build 0.0.26. Clearing the list is a separate
operation. An unmatched target or operation stays marked *capture*.
Extend a row to other builds only with evidence for that coverage.
[Attachment transcript](bigip-21-rest-api-roles.md#step-1-fetch-and-attach) ·
[Probe matrix](bigip-irule-profiling-probe.md#qualify-object-mutations-in-icontrol-rest-and-tmsh)

## Managed object projections

The shared value model also describes object transitions and ordered collection
edits over typed values. The managed adapter lowers those edits into backend
operations with explicit inverse steps.
[Managed mutation planning](bigip-managed-adapter.md#planning-object-and-relationship-mutations)

Use the registry and generated BIG-IP model as the schema for appliance
observations, desired objects and restorable before-images. Each driver
decodes its native fields into the same typed projection. The wire reply
and unmodelled fields remain available with provenance. Unknown and
unreadable fields stay visible. Reject managed writes and reversible plans
when the required projection cannot be validated. This extends the
existing model and keeps property semantics in one owner.
[Managed adapter](bigip-managed-adapter.md)

| Value | Managed representation and constraints |
| --- | --- |
| Strings and numerics | Distinguish exact text, enums, booleans, signed and unsigned integers, and decimals with schema-defined scale or units. Preserve counters above the JSON safe-integer range and keep numeric constraints in the property descriptors. |
| Address and network | Reuse IPAddress, Network and Cidr for IPv4 and IPv6. Carry route-domain presence on scoped hosts and prefixes. Preserve an omitted route domain and an explicit zero through parsing and readback, and qualify any equivalence against the device's partition context. |
| Endpoints | Compose a host or prefix and optional route domain with a field-qualified port. Preserve the distinction between omitted, explicit numeric, wildcard and service-name ports. Reuse Destination where its native semantics fit. IPv6 punctuation stays at the codec boundary. |
| DNS names | Use the existing FQDN type with field-specific validation for absolute, wildcard and internationalised names. Keep the original spelling for display and use the qualified comparison rules for identity. |
| Object names | Use ObjectPath, Folder and Partition. Resolve relative names with the containing object's context and carry the resolved partition and folder path in identity. Retain native opaque IDs as a separate identity variant for resources that use them. |
| URLs | Introduce a URL value for URL-valued properties. Specify whether relative forms and particular schemes are permitted. Preserve the supplied text and apply normalisation only for a field that defines it. Management self-links remain driver input and are verified against the enrolled origin before use. |
| Scripts | Preserve exact source, context and digest for iRules, iApp implementation and presentation fields, and tmsh scripts. Keep Tcl, APL and tmsh script dialects explicit. Reuse their parser and analyser entry points for validation and source diagnostics. Preserve source ranges after decoding the containing property. |

The offline rollout projection uses Endpoint and PoolMember for virtual
destinations and pool members. Endpoint preserves explicit route-domain
and port presence and uses the same address parser as Destination.
Network currently drops the route-domain suffix, so scoped prefixes
still need qualification for managed equality. Generated object projections also still carry textual
fields such as virtual destinations. Migrate the property descriptors,
generated readers and writers together. Preserve compatible SCF and query
behaviour as each managed projection is adopted.
[Value types](https://github.com/bitwisecook/bigip-conf-tree-rs/blob/700c4157c3bf7dc7b7aa63dbc9beec34c23b006ca7340d1153519c61bba5c2b9/rust/bigip-conf-tree/src/value/mod.rs) ·
[Generated LTM model](https://github.com/bitwisecook/bigip-conf-tree-rs/blob/700c4157c3bf7dc7b7aa63dbc9beec34c23b006ca7340d1153519c61bba5c2b9/rust/bigip-conf-tree/src/model/gen/ltm.rs)

Start with the objects a rollout uses: pool members, virtual destinations,
FQDNs, references and traffic weights. Follow with typed iRule source and
the remaining script-bearing and URL-valued properties. Exercise tmsh and
REST round trips for the same objects, including nested folders, IPv6,
explicit and omitted route domains and ports, exact large numbers, script
digests and absent fields. Keep retention and compensation dependent on
field completeness. Offline rollout manifests carry other desired object
fields as JSON. The planner leaves those fields available for exact
comparison and rollback.
[Offline rollout model](bigip-application-rollouts.md#preview-an-offline-rollout)

## Native binding types

Every supported binding exposes the same managed object kinds and graph
semantics in types appropriate to its language. The object registry and
Rust value types own field identity, cardinality, validation and equality.
Generate public records, closed and extensible enums, exceptions or
results, and documentation from that schema where tooling permits. Where
a generator lacks a language idiom, add a thin conversion at the binding
boundary and reuse the Rust validation. Keep backend payloads available
through explicit diagnostics and serialize plans and receipts at the
transport boundary.

| Binding | Public representation |
| --- | --- |
| Rust | Kind-specific objects, typed IDs and references, value types, and enums for observation and resolution state. |
| Python | PyO3 classes with type stubs, enums, and standard-library values. Use `ipaddress.IPv4Address` and `IPv6Address` for hosts, and `IPv4Network` and `IPv6Network` for networks. Keep a BIG-IP route domain on the containing endpoint or scoped network. |
| Go | Named ID and scalar types, structs, typed slices, and tagged values with checked accessors for alternatives. Use `net/netip.Addr` and `Prefix` in the public Go facade. |
| C and C++ | Opaque kind-specific handles and tagged records in C. RAII wrappers, typed collections and variants in C++. |
| Java | Kind-specific classes or records, typed collections, and enums or sealed interfaces. Construct host addresses from bytes without DNS resolution. |
| Ruby and Tcl | Ruby exposes value and object classes. Tcl exposes commands for typed handles and lists of handles, with structured Tcl errors for invalid kinds and unresolved references. |
| JavaScript and TypeScript | Runtime-validated classes and values with generated TypeScript declarations for typed IDs, records and discriminated unions. Exact 64-bit counters use `bigint` in the public API. |
| Wasm components | WIT records, variants and resources with explicit ownership of graph and object handles. |

Preserve omitted, explicit zero, wildcard and service-name ports across
bindings. Do the same for omitted and explicit-zero route domains.
Exchange addresses as bytes and prefixes where the binding needs a
conversion. Carry BIG-IP route domains separately from any language's
IPv6 interface zone. Preserve exact integers and decimal scale. Keep
unavailable observations distinguishable from properties observed to be
absent, and retain the source spelling when the operation needs it.

## Typed graph navigation

A binding object is a view of a graph snapshot. Following a relationship
uses the snapshot's indexes and returns typed objects from that snapshot.
Refreshing appliance state is an explicit operation. Each graph edge
carries its source object, field or relationship, target kind, resolution
state and provenance. Ordered edges retain their position. Reverse edges
use the same records for impact checks and dependency traversal.

Object properties mirror configured fields and are read-only on a
snapshot. Changes go through explicit managed mutations. Derived
relationships and diagnostics use graph functions so bindings can
distinguish them from configurable fields.

- A virtual server's configured default pool is a single optional
  relationship. `my_vs.pool` yields a `Pool` when resolved and returns
  `None` in Python for a verified unset default. A configured link
  that cannot be resolved raises a structured resolution error.
  `graph.pool_link(my_vs)` inspects that direct link's resolution state
  and original reference.
- `graph.pool_links(my_vs)` yields typed link records, one per occurrence.
  Each record has a `target` when resolved, a `parent` object that
  contains the reference, and a `parent_prop` identifying the source
  property. For the default pool these are the virtual and its `pool`
  field. For a policy action or iRule reference they are the policy or
  iRule and the corresponding property. The starting virtual is the
  traversal root. The link also carries its resolution state and any
  available source range. Use a typed property path for nested fields
  and keep a script command's range separate from the script property.
- `graph.pools(my_vs)` is a convenience for distinct resolved `Pool`
  objects. Use `graph.pool_links(my_vs)` to inspect all occurrences,
  unresolved links and coverage. A pool selected dynamically stays
  visible as an unresolved relationship when its target cannot be
  established.
- Configured collection fields such as iRule attachments return typed
  collections in order. Graph functions can follow those field-specific
  edges and find reverse references such as the virtuals using a pool.

Keep durable generated object IDs separate from authority-qualified names
and compact internal graph slots. A verified rename updates the name
index while keeping the object ID. A peer created for a traffic cutover
has its own ID. Resolve a binding handle in the snapshot that issued it.
Use explicit stable-ID lookup to relate that object to a later snapshot.
Include authority and kind in lookup and resolution so identical names on
different devices remain distinct.

Keep graph data in the Rust owner and expose typed, bounded batches for
large traversals. Bindings can return lightweight views or materialise
a requested page. Lifetime and close semantics are explicit. Benchmark
cold graph construction, a one-object refresh, and reverse traversal
from a heavily shared object. Include binding conversion cost for bulk
queries and verify that ordinary property navigation uses indexed lookup.

The first PyO3 slice exposes this navigation for one SCF snapshot.
Virtual destinations and recognised pool member endpoints return native
Python address values. Pool link results expose resolved references and
the configured default even when unresolved. The current Rust graph
deduplicates equivalent edges and carries no source span for an
individual reference. Complete indirect coverage and occurrence-level
source ranges are future work.
[Python package](../../../rust/tcl-bigip-python/README.md)

### Binding conformance

Use shared fixtures to check that a virtual resolves to the same typed
pool through property access and bulk queries, and that a reverse lookup
returns the original virtual. Reference one pool from a virtual's default
field and an attached iRule. Check that the object query returns one pool
and the link query returns both occurrences with their own `parent` and
`parent_prop`. Cover an unset default, an unresolved
configured link, a partial archive, a rename, and duplicate qualified
names in distinct authorities. Round-trip IPv4, IPv6, scoped prefixes,
optional ports and route domains, and counters beyond JavaScript's exact
`number` range. Verify typed errors for incorrect object kinds and
unsupported values on the target release. Track generated surface drift
and make these checks a requirement for declaring a binding supported.
[Proposed Python navigation](bigip-rust-python-examples.md#typed-python-graph-navigation)

## Registry-first reference dispatch

`tcl_bigip::graph::pilot_references(module, object_type, property, raw)` is
the registry-first edge path. It returns `Some(refs)` for a property whose
reference extraction is modelled, and `None` for one that is not — in which
case `build_forward_edges` falls through to the unconditional legacy
passes. Adding a property to this dispatch is the unit of migration.

Each arm is a slim extractor over the raw property text rather than a full
typed-value materialisation, because the graph only consumes each
reference's `(target_kind, target_path)` pair. The modelled shapes:

| Shape | Properties |
|---|---|
| List of object refs | `ltm virtual.rules` / `.policies` / `.vlans`, `security firewall policy.rule-lists`, `security firewall address-list.address-lists` |
| Keyed-block whose key *is* the referenced path | `ltm virtual.profiles`, `ltm virtual.persist` |
| Monitor expression | `ltm pool` / `ltm node` / `gtm pool` / `gtm server` `.monitor` |
| SNAT mode | `ltm virtual.source-address-translation` |
| Keyed-block with refs in each body | `ltm profile {client,server}-ssl.cert-key-chain`, `security firewall rule-list.rules` |

Properties that are typed but reference-free — `destination`, data-group
records, GTM region members — deliberately return `None` and take the
legacy path, since they contribute no edges.

## Source-range fidelity

Every reference the dispatch emits carries the exact byte span where the
reference token lives in the source. The LSP layer consumes these for:

- **Document links** (`rust/tcl-bigip/src/links.rs`) — one `DocumentLink`
  per reference, scoped to the reference token rather than the surrounding
  property line. iRule bodies always emit a link (with a `None` target and
  a "no definition found" tooltip when it does not resolve); registry
  properties emit one only when the reference resolves.
- **Go to definition** — walks a block's properties through the registry
  and picks the reference whose span covers the cursor offset.
- **Semantic tokens** — emits an `object` token at every registry reference
  with a populated range.
- **References / rename** (`rust/tcl-bigip/src/refs.rs`) — resolves the
  `/Partition/Name` path-shaped token under the cursor and returns every
  identifier-bounded occurrence of it. Bare (non-`/`) tokens are not
  renameable BIG-IP paths, so a cursor on one yields nothing. Both are
  single-document providers; cross-file resolution awaits a workspace
  config index.

## Query DSL surface

`rust/tcl-bigip-query/src/projection.rs` turns a parsed `BigipConfig` into
a lazily-navigated tree of `Container`s: a synthetic `<root>` holds one
child per module, each module container one child per kind, each kind
container the objects projected as `ObjectRef`s. Objects only materialise
when navigated into, and the refs memoise on `Root.object_cache` keyed by
`(kind, full_path)`.

Each object's top-level scalar properties get a `field_slot` — the byte
range of the value half — so the edit-plan engine can rewrite a single
property in place, and a `stanza_slot` from the object's range so `--scf`
and auto output match the canonical layout.

A projected property exposes its structured fields directly:

```
.ltm.pool[].monitor.mode                # "default" | "single" | "all" | "min-of"
.ltm.pool[].monitor.monitors[]          # one path per referenced monitor
.ltm.pool[].monitor.minimum             # threshold for min-of

.ltm.virtual[].profiles[].context       # "clientside" | "serverside" | "all" | ""
.ltm.virtual[].profiles[] |             #   filter to client-side profiles
  select(.context == "clientside") |
  .name

.ltm.virtual[].persist[].default        # boolean flag
.ltm.virtual[].persist[] |              #   filter to the default persistence profile
  select(.default) | .name

.ltm.virtual[].destination.host         # typed Destination
.ltm.virtual[].destination.port         #   structured children

.ltm.policy[].rules[].actions[].pool    # a reference to the pool the action forwards to
```

PathRef-style accessors (`.profiles[].full-path`, `.monitor.full-path`)
continue to work in parallel via aliases on the structured types, so
existing queries keep their shape.

## tmsh emission

`rust/tcl-bigip/src/tmsh_emit.rs` renders objects back to `tmsh create` /
`tmsh modify` commands. The full-body modify form requires an explicit
operator on every list-valued field —

```
tmsh modify ltm virtual /Common/v { rules replace-all-with { /Common/r1 } }
```

— because `tmsh modify ltm virtual /Common/v { rules { /Common/r1 } }` is
rejected by the device. `list_field` emits `replace-all-with`
unconditionally, which is correct for every property the emitter currently
touches (pool members, data-group records, snatpool members, virtual
profiles / rules / persist): the registry declares that operator on all of
them.

## Extending the registry

Adding a new typed value:

1. Define the type in `rust/bigip-conf-tree/src/value/` with `Display` +
   `parse` / `try_parse`, and re-export it from `value/mod.rs`.
2. Give the property its `BigipPropertySpec` fields in the relevant
   `rust/tcl-registry/src/bigip/data/*.rs` file — at minimum `value_type`,
   plus `references` and `list_operators` where they apply.
3. Add a `ReferenceEdge` if the property names another kind.
4. Add an arm to `pilot_references` in `rust/tcl-bigip/src/graph.rs` so the
   graph, links, and definition layers see the edge.
5. Extend the projection in `rust/tcl-bigip-query/src/projection.rs` if the
   DSL should expose the structured fields.

The catalogue-wide invariants are guarded by
`rust/tcl-registry/tests/registry_sweep.rs`, which walks every property of
every kind and asserts the derived predicates agree with the underlying
slices, that an `Enum` kind enumerates values or declares a `shape_kind`,
and that no reference target or enum member is empty.
